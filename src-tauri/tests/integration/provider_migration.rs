use cc_switch_lib::provider_migration::{
    MigrationPlanStatus, MigrationRequest, MigrationTargetInput,
};
use cc_switch_lib::provider_migration_service::{commit, preview};
use cc_switch_lib::{update_settings, AppSettings, AppType, Provider, WorkBuddyEdition};
use serde_json::{json, Value};
use std::fs;

use crate::support::{create_test_state, ensure_test_home, reset_test_fs, test_mutex};

fn source_provider(protocol: Option<&str>) -> Provider {
    let mut provider = Provider::with_id(
        "claude-src".to_string(),
        "Claude Source".to_string(),
        json!({
            "env": {
                "ANTHROPIC_BASE_URL": "https://api.example.com",
                "ANTHROPIC_AUTH_TOKEN": "sk-migration-secret",
                "ANTHROPIC_MODEL": "claude-sonnet-5"
            }
        }),
        None,
    );
    if let Some(protocol) = protocol {
        provider.meta = Some(cc_switch_lib::ProviderMeta {
            api_format: Some(protocol.to_string()),
            ..Default::default()
        });
    }
    provider
}

fn seed_source(state: &cc_switch_lib::AppState) -> Provider {
    let provider = source_provider(None);
    state.db.save_provider(&AppType::Claude, &provider).unwrap();
    provider
}

fn target(app: &str) -> MigrationTargetInput {
    MigrationTargetInput {
        app: app.to_string(),
        ..Default::default()
    }
}

fn request(targets: Vec<MigrationTargetInput>) -> MigrationRequest {
    MigrationRequest {
        source_id: "claude-src".to_string(),
        targets,
    }
}

fn result_for<'a>(
    results: &'a [cc_switch_lib::provider_migration::MigrationResult],
    app: &str,
) -> &'a cc_switch_lib::provider_migration::MigrationResult {
    results.iter().find(|result| result.app == app).unwrap()
}

#[test]
fn migration_is_source_read_only_and_uses_safe_activation_defaults() {
    let _guard = test_mutex().lock().unwrap();
    reset_test_fs();
    let state = create_test_state().unwrap();
    seed_source(&state);

    let claude_dir = ensure_test_home().join(".claude");
    fs::create_dir_all(&claude_dir).unwrap();
    let live_path = claude_dir.join("settings.json");
    fs::write(&live_path, r#"{"env":{"ANTHROPIC_MODEL":"live-original"}}"#).unwrap();
    let live_before = fs::read_to_string(&live_path).unwrap();
    let db_before = serde_json::to_value(
        state
            .db
            .get_provider_by_id("claude-src", &AppType::Claude)
            .unwrap()
            .unwrap(),
    )
    .unwrap();

    let pi_dir = ensure_test_home().join(".pi/agent");
    fs::create_dir_all(&pi_dir).unwrap();
    fs::write(
        pi_dir.join("settings.json"),
        r#"{"defaultProvider":"old-provider","defaultModel":"old-model"}"#,
    )
    .unwrap();

    let mut codex = target("codex");
    codex.protocol = Some("openai_responses".to_string());
    codex.acknowledged_warnings = vec!["urlNeedsReview".to_string()];
    let results = commit(&state, &request(vec![target("pi"), codex])).unwrap();
    assert!(
        results.iter().all(|result| result.error.is_none()),
        "{results:?}"
    );

    let pi_config: Value =
        serde_json::from_str(&fs::read_to_string(pi_dir.join("models.json")).unwrap()).unwrap();
    let providers = pi_config["providers"].as_object().unwrap();
    assert!(providers.values().any(|provider| {
        provider["baseUrl"] == "https://api.example.com"
            && provider["models"][0]["id"] == "claude-sonnet-5"
    }));
    let pi_settings: Value =
        serde_json::from_str(&fs::read_to_string(pi_dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(pi_settings["defaultProvider"], "old-provider");
    assert_eq!(pi_settings["defaultModel"], "old-model");

    assert!(state
        .db
        .get_current_provider(&AppType::Codex)
        .unwrap()
        .is_none());
    assert!(!ensure_test_home().join(".codex/config.toml").exists());

    let db_after = serde_json::to_value(
        state
            .db
            .get_provider_by_id("claude-src", &AppType::Claude)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(db_before, db_after);
    assert_eq!(live_before, fs::read_to_string(&live_path).unwrap());
}

#[test]
fn workbuddy_and_codebuddy_model_conflicts_block_without_overwriting() {
    let _guard = test_mutex().lock().unwrap();
    reset_test_fs();
    let state = create_test_state().unwrap();
    seed_source(&state);
    update_settings(AppSettings {
        workbuddy_edition: Some(WorkBuddyEdition::Cn),
        ..Default::default()
    })
    .unwrap();

    let workbuddy_dir = ensure_test_home().join(".workbuddy");
    fs::create_dir_all(&workbuddy_dir).unwrap();
    let workbuddy_path = workbuddy_dir.join("models.json");
    let original = r#"{"models":[{"id":"claude-sonnet-5","url":"https://other.example.com/v1/chat/completions"}]}"#;
    fs::write(&workbuddy_path, original).unwrap();

    let mut workbuddy = target("workbuddy");
    workbuddy.base_url = Some("https://api.example.com/v1/chat/completions".to_string());
    let plans = preview(&state, &request(vec![workbuddy])).unwrap();
    assert_eq!(plans[0].status, MigrationPlanStatus::Blocked);
    assert!(plans[0]
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "modelIdConflict"));

    let mut codebuddy = target("codebuddy");
    codebuddy.base_url = Some("https://api.example.com/v1/chat/completions".to_string());
    let codebuddy_dir = ensure_test_home().join(".codebuddy");
    fs::create_dir_all(&codebuddy_dir).unwrap();
    fs::write(
        codebuddy_dir.join("models.json"),
        r#"{"models":[{"id":"claude-sonnet-5","url":"https://other.example.com/v1/chat/completions"}]}"#,
    )
    .unwrap();
    let plans = preview(&state, &request(vec![codebuddy])).unwrap();
    assert!(plans[0]
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "modelIdConflict"));

    commit(
        &state,
        &request(vec![target("workbuddy"), target("codebuddy")]),
    )
    .unwrap();
    assert_eq!(original, fs::read_to_string(&workbuddy_path).unwrap());
}

#[test]
fn one_invalid_target_does_not_stop_other_targets() {
    let _guard = test_mutex().lock().unwrap();
    reset_test_fs();
    let state = create_test_state().unwrap();
    seed_source(&state);

    let mut invalid = target("workbuddy");
    invalid.base_url = Some("not a valid url".to_string());
    let results = commit(&state, &request(vec![target("pi"), invalid])).unwrap();

    assert!(result_for(&results, "pi").created);
    let failed = result_for(&results, "workbuddy");
    assert!(failed.error.is_some());
    assert!(!failed.created);
}

#[test]
fn uncertain_url_requires_explicit_warning_acknowledgement() {
    let _guard = test_mutex().lock().unwrap();
    reset_test_fs();
    let state = create_test_state().unwrap();
    seed_source(&state);

    let mut workbuddy = target("workbuddy");
    workbuddy.base_url = Some("https://api.example.com/anthropic".to_string());
    let plans = preview(&state, &request(vec![workbuddy.clone()])).unwrap();
    assert!(plans[0]
        .warnings
        .iter()
        .any(|code| code == "urlNeedsReview"));

    let results = commit(&state, &request(vec![workbuddy.clone()])).unwrap();
    assert!(result_for(&results, "workbuddy")
        .error
        .as_deref()
        .unwrap_or_default()
        .contains("warningsNotAcknowledged"));

    workbuddy.acknowledged_warnings = plans[0].warnings.clone();
    let results = commit(&state, &request(vec![workbuddy])).unwrap();
    assert!(result_for(&results, "workbuddy").error.is_none());
}

#[test]
fn single_primary_preview_defaults_to_first_model() {
    let _guard = test_mutex().lock().unwrap();
    reset_test_fs();
    let state = create_test_state().unwrap();
    let mut source = source_provider(None);
    source.settings_config["env"]["ANTHROPIC_DEFAULT_OPUS_MODEL"] = json!("claude-opus-5");
    state.db.save_provider(&AppType::Claude, &source).unwrap();

    for app in ["codex", "codebuddy"] {
        let plans = preview(&state, &request(vec![target(app)])).unwrap();
        assert_eq!(
            plans[0].models,
            vec!["claude-sonnet-5".to_string()],
            "{app}"
        );
        assert!(
            !plans[0]
                .blocking_issues
                .iter()
                .any(|issue| issue.code == "tooManyModels"),
            "{app}: {:?}",
            plans[0].blocking_issues
        );
    }
}

#[test]
fn additive_switch_request_is_reported_instead_of_ignored() {
    let _guard = test_mutex().lock().unwrap();
    reset_test_fs();
    let state = create_test_state().unwrap();
    seed_source(&state);

    let mut pi = target("pi");
    pi.switch_after_add = Some(true);
    let results = commit(&state, &request(vec![pi])).unwrap();
    let result = result_for(&results, "pi");
    assert!(result.created);
    assert!(!result.switched);
    assert!(
        result
            .warnings
            .iter()
            .any(|code| code == "switchOnlyForSingleActiveApps"),
        "{result:?}"
    );
}

#[test]
fn codex_switches_only_when_opted_in() {
    let _guard = test_mutex().lock().unwrap();
    reset_test_fs();
    let state = create_test_state().unwrap();
    let provider = source_provider(Some("openai_responses"));
    state.db.save_provider(&AppType::Claude, &provider).unwrap();

    let mut codex = target("codex");
    codex.switch_after_add = Some(true);
    let results = commit(&state, &request(vec![codex])).unwrap();
    let result = result_for(&results, "codex");
    assert!(result.created, "{result:?}");
    assert!(result.switched);
    assert_eq!(
        state
            .db
            .get_current_provider(&AppType::Codex)
            .unwrap()
            .as_deref(),
        result.provider_id.as_deref()
    );
    assert!(ensure_test_home().join(".codex/config.toml").exists());
}
