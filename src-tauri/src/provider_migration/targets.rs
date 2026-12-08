use super::{ExtractedClaudeProvider, MigrationProtocol, ModelSelectionMode};
use crate::deeplink::{build_provider_from_request, DeepLinkImportRequest};
use crate::error::AppError;
use crate::provider::Provider;
use crate::AppType;
use serde_json::{json, Value};
use MigrationProtocol::{Anthropic, GeminiNative, OpenAiChat, OpenAiResponses};

const ACRG: &[MigrationProtocol] = &[Anthropic, OpenAiChat, OpenAiResponses, GeminiNative];
const ACR: &[MigrationProtocol] = &[Anthropic, OpenAiChat, OpenAiResponses];
const CG: &[MigrationProtocol] = &[OpenAiChat, GeminiNative];
const C: &[MigrationProtocol] = &[OpenAiChat];

#[derive(Clone, Copy, Debug)]
pub struct TargetCapabilities {
    pub app: &'static str,
    pub protocols: &'static [MigrationProtocol],
    pub model_mode: ModelSelectionMode,
}

const CAPABILITIES: &[TargetCapabilities] = &[
    TargetCapabilities {
        app: "claude-desktop",
        protocols: ACRG,
        model_mode: ModelSelectionMode::ClaudeRoles,
    },
    TargetCapabilities {
        app: "codex",
        protocols: ACR,
        model_mode: ModelSelectionMode::SinglePrimary,
    },
    TargetCapabilities {
        app: "gemini",
        protocols: &[GeminiNative],
        model_mode: ModelSelectionMode::SinglePrimary,
    },
    TargetCapabilities {
        app: "grokbuild",
        protocols: ACR,
        model_mode: ModelSelectionMode::SinglePrimary,
    },
    TargetCapabilities {
        app: "opencode",
        protocols: ACRG,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "openclaw",
        protocols: ACRG,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "hermes",
        protocols: ACR,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "pi",
        protocols: ACRG,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "mcode",
        protocols: ACR,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "kimi",
        protocols: ACRG,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "dsh",
        protocols: ACR,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "agy",
        protocols: CG,
        model_mode: ModelSelectionMode::SinglePrimary,
    },
    TargetCapabilities {
        app: "omp",
        protocols: ACRG,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "copilot",
        protocols: ACR,
        model_mode: ModelSelectionMode::SinglePrimary,
    },
    TargetCapabilities {
        app: "workbuddy",
        protocols: C,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "codebuddy",
        protocols: C,
        model_mode: ModelSelectionMode::SinglePrimary,
    },
    TargetCapabilities {
        app: "zcode",
        protocols: ACR,
        model_mode: ModelSelectionMode::Multiple,
    },
    TargetCapabilities {
        app: "qoder",
        protocols: ACR,
        model_mode: ModelSelectionMode::Multiple,
    },
];

pub fn capabilities_for(app: &str) -> Option<&'static TargetCapabilities> {
    CAPABILITIES.iter().find(|target| target.app == app)
}

pub fn build_target_provider(
    app: &AppType,
    source: &ExtractedClaudeProvider,
    provider_id: &str,
    protocol: MigrationProtocol,
    base_url: &str,
    api_key: &str,
    models: &[String],
) -> Result<Provider, AppError> {
    let models = super::normalize_model_ids(models.iter().cloned());
    if models.is_empty() {
        return Err(AppError::InvalidInput(
            "At least one model is required".to_string(),
        ));
    }
    let capabilities = capabilities_for(app.as_str()).ok_or_else(|| {
        AppError::InvalidInput(format!("Unsupported migration target: {}", app.as_str()))
    })?;
    if capabilities.model_mode == ModelSelectionMode::SinglePrimary && models.len() != 1 {
        return Err(AppError::InvalidInput(
            "The single-model migration builder requires exactly one model".to_string(),
        ));
    }
    if capabilities.model_mode != ModelSelectionMode::Multiple || models.len() == 1 {
        return build_one_model(
            app,
            source,
            provider_id,
            protocol,
            base_url,
            api_key,
            &models[0],
        );
    }

    let mut provider = build_one_model(
        app,
        source,
        provider_id,
        protocol,
        base_url,
        api_key,
        &models[0],
    )?;
    for model in &models[1..] {
        let extra = build_one_model(app, source, provider_id, protocol, base_url, api_key, model)?;
        merge_model_sections(
            &mut provider.settings_config["models"],
            &extra.settings_config["models"],
        );
    }
    if *app == AppType::Kimi {
        crate::deeplink::namespace_kimi_models(&mut provider.settings_config, provider_id);
    }
    Ok(provider)
}

fn merge_model_sections(target: &mut Value, extra: &Value) {
    match (target, extra) {
        (Value::Array(target_rows), Value::Array(extra_rows)) => {
            for row in extra_rows {
                let identity = row
                    .get("id")
                    .or_else(|| row.get("model"))
                    .and_then(Value::as_str);
                let duplicate = identity.is_some_and(|id| {
                    target_rows.iter().any(|existing| {
                        existing
                            .get("id")
                            .or_else(|| existing.get("model"))
                            .and_then(Value::as_str)
                            == Some(id)
                    })
                });
                if !duplicate {
                    target_rows.push(row.clone());
                }
            }
        }
        (Value::Object(target_map), Value::Object(extra_map)) => {
            for (key, value) in extra_map {
                target_map
                    .entry(key.clone())
                    .or_insert_with(|| value.clone());
            }
        }
        _ => {}
    }
}

fn build_one_model(
    app: &AppType,
    source: &ExtractedClaudeProvider,
    provider_id: &str,
    protocol: MigrationProtocol,
    base_url: &str,
    api_key: &str,
    model: &str,
) -> Result<Provider, AppError> {
    if *app == AppType::Codebuddy {
        if provider_id != model {
            return Err(AppError::InvalidInput(
                "CodeBuddy provider id must equal its model id".to_string(),
            ));
        }
        let mut provider = Provider::with_id(
            provider_id.to_string(),
            source.name.clone(),
            json!({
                "vendor": source.name,
                "url": base_url,
                "apiKey": api_key,
                "supportsToolCall": true
            }),
            source.website_url.clone(),
        );
        provider.icon = source.icon.clone();
        provider.icon_color = source.icon_color.clone();
        provider.notes = source.notes.clone();
        return Ok(provider);
    }

    let mut request = DeepLinkImportRequest {
        resource: "provider".to_string(),
        app: Some(app.as_str().to_string()),
        name: Some(source.name.clone()),
        homepage: source.website_url.clone(),
        endpoint: Some(base_url.to_string()),
        api_key: Some(api_key.to_string()),
        icon: source.icon.clone(),
        model: Some(model.to_string()),
        notes: source.notes.clone(),
        api_format: Some(protocol.as_str().to_string()),
        ..Default::default()
    };
    if *app == AppType::ClaudeDesktop {
        request.opus_model = source.roles.opus.clone();
        request.sonnet_model = source.roles.sonnet.clone();
        request.haiku_model = source.roles.haiku.clone();
    }
    let mut provider = build_provider_from_request(app, &request)?;
    if *app == AppType::ClaudeDesktop {
        if let Some(fable) = source.roles.fable.as_deref() {
            if let Some(env) = provider
                .settings_config
                .get_mut("env")
                .and_then(Value::as_object_mut)
            {
                env.insert("ANTHROPIC_DEFAULT_FABLE_MODEL".to_string(), json!(fable));
            }
        }
    }
    provider.id = provider_id.to_string();
    provider.icon_color = source.icon_color.clone();
    provider.sort_index = None;
    provider.created_at = None;
    provider.in_failover_queue = false;
    Ok(provider)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::Provider;
    use crate::provider_migration::{extract_claude_provider, MIGRATION_TARGETS};
    use serde_json::json;

    fn source() -> crate::provider_migration::ExtractedClaudeProvider {
        let mut provider = Provider::with_id(
            "source".to_string(),
            "Example Vendor".to_string(),
            json!({
                "env": {
                    "ANTHROPIC_BASE_URL": "https://api.example.com/v1",
                    "ANTHROPIC_AUTH_TOKEN": "sk-test",
                    "ANTHROPIC_MODEL": "test-model"
                }
            }),
            Some("https://example.com".to_string()),
        );
        provider.icon = Some("example".to_string());
        provider.icon_color = Some("#abcdef".to_string());
        provider.notes = Some("source note".to_string());
        extract_claude_provider(&provider).unwrap()
    }

    const MULTIPLE: &[&str] = &[
        "opencode",
        "openclaw",
        "hermes",
        "pi",
        "mcode",
        "kimi",
        "dsh",
        "omp",
        "workbuddy",
        "zcode",
        "qoder",
    ];
    const SINGLE: &[&str] = &[
        "codex",
        "gemini",
        "grokbuild",
        "agy",
        "copilot",
        "codebuddy",
    ];

    #[test]
    fn every_supported_target_has_capabilities_and_matches_the_registry() {
        assert_eq!(MIGRATION_TARGETS.len(), 18);
        for app in MIGRATION_TARGETS {
            let capabilities =
                capabilities_for(app).unwrap_or_else(|| panic!("missing capabilities for {app}"));
            assert_eq!(capabilities.app, app);
            assert!(!capabilities.protocols.is_empty(), "{app} needs a protocol");
        }

        assert!(capabilities_for(AppType::Claude.as_str()).is_none());
        assert!(capabilities_for("not-an-app").is_none());
    }

    #[test]
    fn protocol_restrictions_match_native_application_support() {
        let chat_only = ["workbuddy", "codebuddy"];
        for app in chat_only {
            let capabilities = capabilities_for(app).unwrap();
            assert_eq!(capabilities.protocols, &[MigrationProtocol::OpenAiChat]);
        }

        assert_eq!(
            capabilities_for("gemini").unwrap().protocols,
            &[MigrationProtocol::GeminiNative]
        );
        assert_eq!(
            capabilities_for("pi").unwrap().protocols,
            &[
                MigrationProtocol::Anthropic,
                MigrationProtocol::OpenAiChat,
                MigrationProtocol::OpenAiResponses,
                MigrationProtocol::GeminiNative,
            ]
        );
    }

    #[test]
    fn model_selection_mode_is_declared_for_every_target() {
        for app in MULTIPLE {
            assert_eq!(
                capabilities_for(app).unwrap().model_mode,
                ModelSelectionMode::Multiple,
                "{app}"
            );
        }
        for app in SINGLE {
            assert_eq!(
                capabilities_for(app).unwrap().model_mode,
                ModelSelectionMode::SinglePrimary,
                "{app}"
            );
        }
        assert_eq!(
            capabilities_for("claude-desktop").unwrap().model_mode,
            ModelSelectionMode::ClaudeRoles
        );
    }

    #[test]
    fn every_target_builds_a_provider_from_one_model() {
        let source = source();
        for app_id in MIGRATION_TARGETS {
            let app: AppType = app_id.parse().unwrap();
            let capabilities = capabilities_for(app_id).unwrap();
            let protocol = capabilities.protocols[0];
            let base_url = if matches!(app_id, "workbuddy" | "codebuddy") {
                "https://api.example.com/v1/chat/completions"
            } else {
                "https://api.example.com/v1"
            };
            let provider_id = if app_id == "codebuddy" {
                "test-model"
            } else {
                "migrated-id"
            };

            let provider = build_target_provider(
                &app,
                &source,
                provider_id,
                protocol,
                base_url,
                "sk-test",
                &["test-model".to_string()],
            )
            .unwrap_or_else(|error| panic!("{app_id} failed: {error}"));

            assert_eq!(provider.id, provider_id, "{app_id}");
            assert_eq!(provider.name, "Example Vendor", "{app_id}");
            assert_eq!(provider.website_url.as_deref(), Some("https://example.com"));
            assert_eq!(provider.icon.as_deref(), Some("example"));
            assert_eq!(provider.icon_color.as_deref(), Some("#abcdef"));
            assert_eq!(provider.notes.as_deref(), Some("source note"));
            assert!(provider.settings_config.is_object(), "{app_id}");
            assert!(provider.category.is_none(), "{app_id}");
            assert!(!provider.in_failover_queue, "{app_id}");
            if let Some(meta) = provider.meta {
                assert!(meta.usage_script.is_none(), "{app_id}");
                assert!(meta.auth_binding.is_none(), "{app_id}");
            }
        }
    }

    #[test]
    fn codebuddy_uses_the_model_id_as_card_id_and_flat_connection_fields() {
        let source = source();
        let app: AppType = "codebuddy".parse().unwrap();
        let provider = build_target_provider(
            &app,
            &source,
            "test-model",
            MigrationProtocol::OpenAiChat,
            "https://api.example.com/v1/chat/completions",
            "sk-test",
            &["test-model".to_string()],
        )
        .unwrap();

        assert_eq!(provider.id, "test-model");
        assert_eq!(
            provider.settings_config,
            json!({
                "vendor": "Example Vendor",
                "url": "https://api.example.com/v1/chat/completions",
                "apiKey": "sk-test",
                "supportsToolCall": true
            })
        );
    }

    fn configured_model_ids(app_id: &str, provider: &Provider) -> Vec<String> {
        let models = &provider.settings_config["models"];
        if let Some(array) = models.as_array() {
            array
                .iter()
                .map(|entry| {
                    entry["id"]
                        .as_str()
                        .or_else(|| entry["model"].as_str())
                        .unwrap_or_default()
                        .to_string()
                })
                .collect()
        } else if let Some(object) = models.as_object() {
            object.keys().cloned().collect()
        } else {
            panic!("{app_id} has no recognizable models section");
        }
    }

    #[test]
    fn multi_model_targets_merge_models_without_duplicates() {
        let source = source();
        let requested = vec!["m1".to_string(), "m2".to_string(), "m1".to_string()];

        for app_id in MULTIPLE {
            let app: AppType = app_id.parse().unwrap();
            let protocol = capabilities_for(app_id).unwrap().protocols[0];
            let provider = build_target_provider(
                &app,
                &source,
                "migrated-id",
                protocol,
                "https://api.example.com/v1",
                "sk-test",
                &requested,
            )
            .unwrap_or_else(|error| panic!("{app_id} failed: {error}"));

            let mut ids = configured_model_ids(app_id, &provider);
            ids.sort();
            if *app_id == "kimi" {
                assert_eq!(ids, vec!["migrated-id/m1", "migrated-id/m2"]);
            } else {
                assert_eq!(ids, vec!["m1", "m2"], "{app_id}");
            }
            if *app_id == "qoder" {
                assert_eq!(provider.settings_config["model"], "m1");
            }
        }
    }

    #[test]
    fn single_primary_targets_reject_multi_model_input() {
        let source = source();
        let app: AppType = "codex".parse().unwrap();
        let error = build_target_provider(
            &app,
            &source,
            "migrated-id",
            MigrationProtocol::OpenAiResponses,
            "https://api.example.com/v1",
            "sk-test",
            &["m1".to_string(), "m2".to_string()],
        )
        .err()
        .unwrap();
        assert!(error
            .to_string()
            .to_lowercase()
            .contains("exactly one model"));
    }

    #[test]
    fn claude_desktop_maps_each_source_model_role() {
        let mut source = source();
        source.roles = crate::provider_migration::ClaudeModelRoles {
            primary: Some("claude-sonnet-5".to_string()),
            opus: Some("claude-opus-5".to_string()),
            sonnet: Some("claude-sonnet-5".to_string()),
            fable: Some("claude-fable-5".to_string()),
            haiku: Some("claude-haiku-4-5".to_string()),
            small_fast: None,
            subagent: None,
        };
        let app: AppType = "claude-desktop".parse().unwrap();
        let provider = build_target_provider(
            &app,
            &source,
            "migrated-id",
            MigrationProtocol::Anthropic,
            "https://api.example.com",
            "sk-test",
            &["claude-sonnet-5".to_string()],
        )
        .unwrap();
        let env = &provider.settings_config["env"];
        assert_eq!(env["ANTHROPIC_MODEL"], "claude-sonnet-5");
        assert_eq!(env["ANTHROPIC_DEFAULT_OPUS_MODEL"], "claude-opus-5");
        assert_eq!(env["ANTHROPIC_DEFAULT_SONNET_MODEL"], "claude-sonnet-5");
        assert_eq!(env["ANTHROPIC_DEFAULT_FABLE_MODEL"], "claude-fable-5");
        assert_eq!(env["ANTHROPIC_DEFAULT_HAIKU_MODEL"], "claude-haiku-4-5");
    }

    #[test]
    fn claude_desktop_non_claude_names_generate_valid_routes() {
        let mut source = source();
        source.roles.primary = Some("custom-model".to_string());
        source.roles.opus = Some("custom-opus".to_string());
        source.roles.sonnet = Some("custom-sonnet".to_string());
        source.roles.haiku = Some("custom-haiku".to_string());
        let app: AppType = "claude-desktop".parse().unwrap();
        let provider = build_target_provider(
            &app,
            &source,
            "migrated-id",
            MigrationProtocol::Anthropic,
            "https://api.example.com",
            "sk-test",
            &["custom-model".to_string()],
        )
        .unwrap();

        let meta = provider.meta.as_ref().unwrap();
        assert!(!meta.claude_desktop_model_routes.is_empty());
        crate::claude_desktop_config::validate_provider(&provider).unwrap();
    }
}
