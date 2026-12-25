use crate::error::AppError;
use crate::provider::{AuthBindingSource, Provider, ProviderMeta};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

mod targets;
pub use targets::*;

pub const MIGRATION_TARGETS: [&str; 18] = [
    "claude-desktop",
    "codex",
    "gemini",
    "grokbuild",
    "opencode",
    "openclaw",
    "hermes",
    "pi",
    "mcode",
    "kimi",
    "dsh",
    "agy",
    "omp",
    "copilot",
    "workbuddy",
    "codebuddy",
    "zcode",
    "qoder",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MigrationProtocol {
    #[serde(rename = "anthropic")]
    Anthropic,
    #[serde(rename = "openai_chat")]
    OpenAiChat,
    #[serde(rename = "openai_responses")]
    OpenAiResponses,
    #[serde(rename = "gemini_native")]
    GeminiNative,
}

impl MigrationProtocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAiChat => "openai_chat",
            Self::OpenAiResponses => "openai_responses",
            Self::GeminiNative => "gemini_native",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelSelectionMode {
    Multiple,
    SinglePrimary,
    ClaudeRoles,
}

#[derive(Default)]
pub struct ClaudeModelRoles {
    pub primary: Option<String>,
    pub opus: Option<String>,
    pub sonnet: Option<String>,
    pub fable: Option<String>,
    pub haiku: Option<String>,
    pub small_fast: Option<String>,
    pub subagent: Option<String>,
}

pub struct ModelCandidate {
    pub id: String,
    pub display_name: Option<String>,
}

pub struct ExtractedClaudeProvider {
    pub name: String,
    pub website_url: Option<String>,
    pub icon: Option<String>,
    pub icon_color: Option<String>,
    pub notes: Option<String>,
    pub base_url: String,
    pub api_key: String,
    pub protocol: MigrationProtocol,
    pub is_full_url: bool,
    pub roles: ClaudeModelRoles,
    pub models: Vec<ModelCandidate>,
    pub has_unmigrated_extras: bool,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationTargetInput {
    pub app: String,
    pub protocol: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub models: Option<Vec<String>>,
    pub provider_key: Option<String>,
    pub add_to_live: Option<bool>,
    pub switch_after_add: Option<bool>,
    pub acknowledged_warnings: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationRequest {
    pub source_id: String,
    pub targets: Vec<MigrationTargetInput>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationIssue {
    pub code: String,
    pub detail: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MigrationPlanStatus {
    Ready,
    ReadyWithWarnings,
    Blocked,
    Unsupported,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationPlan {
    pub app: String,
    pub status: MigrationPlanStatus,
    pub protocols: Vec<MigrationProtocol>,
    pub protocol: Option<MigrationProtocol>,
    pub base_url: String,
    pub models: Vec<String>,
    pub model_mode: ModelSelectionMode,
    pub provider_id: Option<String>,
    pub warnings: Vec<String>,
    pub blocking_issues: Vec<MigrationIssue>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationResult {
    pub app: String,
    pub provider_id: Option<String>,
    pub created: bool,
    pub switched: bool,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

fn env_string(env: Option<&Value>, key: &str) -> Option<String> {
    env?.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn parse_source_protocol(meta: Option<&ProviderMeta>) -> Result<MigrationProtocol, AppError> {
    let raw = meta
        .and_then(|meta| meta.api_format.as_deref())
        .unwrap_or("anthropic");
    match raw {
        "anthropic" => Ok(MigrationProtocol::Anthropic),
        "openai_chat" => Ok(MigrationProtocol::OpenAiChat),
        "openai_responses" => Ok(MigrationProtocol::OpenAiResponses),
        "gemini_native" => Ok(MigrationProtocol::GeminiNative),
        other => Err(AppError::InvalidInput(format!(
            "Unsupported Claude source API format: {other}"
        ))),
    }
}

pub fn extract_claude_provider(provider: &Provider) -> Result<ExtractedClaudeProvider, AppError> {
    if provider.has_official_category() {
        return Err(AppError::InvalidInput(
            "Official Claude sign-in cards cannot be migrated as API providers".to_string(),
        ));
    }
    if provider
        .meta
        .as_ref()
        .and_then(|meta| meta.auth_binding.as_ref())
        .is_some_and(|binding| binding.source == AuthBindingSource::ManagedAccount)
        || provider.uses_managed_account_auth()
    {
        return Err(AppError::InvalidInput(
            "Managed-account provider cards cannot be migrated; use an API-key card".to_string(),
        ));
    }

    let env = provider.settings_config.get("env");
    let base_url = env_string(env, "ANTHROPIC_BASE_URL").ok_or_else(|| {
        AppError::InvalidInput("Claude provider is missing ANTHROPIC_BASE_URL".to_string())
    })?;
    let preferred_key = provider
        .meta
        .as_ref()
        .and_then(|meta| meta.api_key_field.as_deref())
        .unwrap_or("ANTHROPIC_AUTH_TOKEN");
    let api_key = env_string(env, preferred_key)
        .or_else(|| {
            let fallback = if preferred_key == "ANTHROPIC_API_KEY" {
                "ANTHROPIC_AUTH_TOKEN"
            } else {
                "ANTHROPIC_API_KEY"
            };
            env_string(env, fallback)
        })
        .ok_or_else(|| {
            AppError::InvalidInput("Claude provider is missing a usable API key".to_string())
        })?;

    let roles = ClaudeModelRoles {
        primary: env_string(env, "ANTHROPIC_MODEL"),
        opus: env_string(env, "ANTHROPIC_DEFAULT_OPUS_MODEL"),
        sonnet: env_string(env, "ANTHROPIC_DEFAULT_SONNET_MODEL"),
        fable: env_string(env, "ANTHROPIC_DEFAULT_FABLE_MODEL"),
        haiku: env_string(env, "ANTHROPIC_DEFAULT_HAIKU_MODEL"),
        small_fast: env_string(env, "ANTHROPIC_SMALL_FAST_MODEL"),
        subagent: env_string(env, "CLAUDE_CODE_SUBAGENT_MODEL"),
    };

    let role_values = [
        (roles.primary.clone(), None),
        (
            roles.opus.clone(),
            env_string(env, "ANTHROPIC_DEFAULT_OPUS_MODEL_NAME"),
        ),
        (
            roles.sonnet.clone(),
            env_string(env, "ANTHROPIC_DEFAULT_SONNET_MODEL_NAME"),
        ),
        (
            roles.fable.clone(),
            env_string(env, "ANTHROPIC_DEFAULT_FABLE_MODEL_NAME"),
        ),
        (
            roles.haiku.clone(),
            env_string(env, "ANTHROPIC_DEFAULT_HAIKU_MODEL_NAME"),
        ),
        (roles.small_fast.clone(), None),
        (roles.subagent.clone(), None),
    ];
    let mut seen = HashSet::new();
    let models = role_values
        .into_iter()
        .filter_map(|(id, display_name)| {
            let id = id?;
            seen.insert(id.clone())
                .then_some(ModelCandidate { id, display_name })
        })
        .collect();

    let has_unmigrated_extras = provider.meta.as_ref().is_some_and(|meta| {
        meta.usage_script.is_some()
            || meta.local_proxy_request_overrides.is_some()
            || meta.custom_user_agent.is_some()
            || meta.common_config_enabled == Some(true)
            || !meta.custom_endpoints.is_empty()
    });

    Ok(ExtractedClaudeProvider {
        name: provider.name.clone(),
        website_url: provider.website_url.clone(),
        icon: provider.icon.clone(),
        icon_color: provider.icon_color.clone(),
        notes: provider.notes.clone(),
        base_url,
        api_key,
        protocol: parse_source_protocol(provider.meta.as_ref())?,
        is_full_url: provider
            .meta
            .as_ref()
            .and_then(|meta| meta.is_full_url)
            .unwrap_or(false),
        roles,
        models,
        has_unmigrated_extras,
    })
}

pub fn normalize_model_ids(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && seen.insert(value.clone()))
        .collect()
}

pub fn detect_dynamic_reference(value: &str) -> Option<&'static str> {
    if value.trim_start().starts_with('!') {
        return Some("command");
    }
    if value.contains("{env:") {
        return Some("env_file");
    }
    if value.contains("{file:") {
        return Some("file");
    }
    if value.contains("${") {
        return Some("env");
    }
    for (index, ch) in value.char_indices() {
        if ch == '$'
            && value[index + 1..]
                .chars()
                .next()
                .is_some_and(|next| next == '_' || next.is_ascii_alphabetic())
        {
            return Some("env");
        }
    }
    None
}

pub fn chat_completions_url(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        Some(trimmed.to_string())
    } else if trimmed.ends_with("/v1") {
        Some(format!("{trimmed}/chat/completions"))
    } else {
        None
    }
}

pub fn url_warning_codes(
    source: &ExtractedClaudeProvider,
    _target_app: &str,
    protocol: MigrationProtocol,
    final_url: &str,
) -> Vec<&'static str> {
    let mut warnings = Vec::new();
    if source.has_unmigrated_extras {
        warnings.push("sourceExtrasNotMigrated");
    }
    if source.is_full_url && final_url == source.base_url {
        warnings.push("fullUrlNeedsReview");
    }
    let explicit_chat_endpoint = protocol == MigrationProtocol::OpenAiChat
        && final_url
            .trim_end_matches('/')
            .ends_with("/chat/completions");
    if protocol != source.protocol && !explicit_chat_endpoint {
        warnings.push("urlNeedsReview");
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{AuthBinding, AuthBindingSource, ProviderMeta};
    use serde_json::json;

    fn sample_provider() -> Provider {
        let mut provider = Provider::with_id(
            "source-id".to_string(),
            "Kimi Coding".to_string(),
            json!({
                "env": {
                    "ANTHROPIC_BASE_URL": "https://api.example.com/anthropic",
                    "ANTHROPIC_AUTH_TOKEN": "sk-test-secret",
                    "ANTHROPIC_MODEL": "primary-model",
                    "ANTHROPIC_DEFAULT_OPUS_MODEL": "opus-model",
                    "ANTHROPIC_DEFAULT_OPUS_MODEL_NAME": "Opus display",
                    "ANTHROPIC_DEFAULT_SONNET_MODEL": "sonnet-model",
                    "ANTHROPIC_DEFAULT_FABLE_MODEL": "fable-model",
                    "ANTHROPIC_DEFAULT_HAIKU_MODEL": "haiku-model",
                    "ANTHROPIC_SMALL_FAST_MODEL": "haiku-model",
                    "CLAUDE_CODE_SUBAGENT_MODEL": "subagent-model"
                }
            }),
            Some("https://example.com".to_string()),
        );
        provider.icon = Some("kimi".to_string());
        provider.icon_color = Some("#123456".to_string());
        provider.notes = Some("note".to_string());
        provider
    }

    #[test]
    fn extracts_connection_and_deduplicates_model_roles() {
        let extracted = extract_claude_provider(&sample_provider()).unwrap();

        assert_eq!(extracted.name, "Kimi Coding");
        assert_eq!(extracted.base_url, "https://api.example.com/anthropic");
        assert_eq!(extracted.api_key, "sk-test-secret");
        assert_eq!(extracted.protocol, MigrationProtocol::Anthropic);
        assert_eq!(extracted.roles.primary.as_deref(), Some("primary-model"));
        assert_eq!(extracted.roles.opus.as_deref(), Some("opus-model"));
        assert_eq!(extracted.roles.sonnet.as_deref(), Some("sonnet-model"));
        assert_eq!(extracted.roles.fable.as_deref(), Some("fable-model"));
        assert_eq!(extracted.roles.haiku.as_deref(), Some("haiku-model"));
        assert_eq!(extracted.roles.small_fast.as_deref(), Some("haiku-model"));
        assert_eq!(extracted.roles.subagent.as_deref(), Some("subagent-model"));

        let ids: Vec<&str> = extracted
            .models
            .iter()
            .map(|model| model.id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec![
                "primary-model",
                "opus-model",
                "sonnet-model",
                "fable-model",
                "haiku-model",
                "subagent-model"
            ]
        );
        assert_eq!(
            extracted.models[1].display_name.as_deref(),
            Some("Opus display")
        );
        assert_eq!(
            extracted.website_url.as_deref(),
            Some("https://example.com")
        );
        assert_eq!(extracted.icon.as_deref(), Some("kimi"));
        assert_eq!(extracted.icon_color.as_deref(), Some("#123456"));
        assert_eq!(extracted.notes.as_deref(), Some("note"));
    }

    #[test]
    fn honors_api_key_field_and_upstream_protocol() {
        let mut provider = sample_provider();
        provider.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"] = json!("");
        provider.settings_config["env"]["ANTHROPIC_API_KEY"] = json!("sk-api-key");
        provider.meta = Some(ProviderMeta {
            api_key_field: Some("ANTHROPIC_API_KEY".to_string()),
            api_format: Some("openai_chat".to_string()),
            ..Default::default()
        });

        let extracted = extract_claude_provider(&provider).unwrap();
        assert_eq!(extracted.api_key, "sk-api-key");
        assert_eq!(extracted.protocol, MigrationProtocol::OpenAiChat);
    }

    #[test]
    fn rejects_missing_credentials_and_managed_accounts() {
        let mut missing = sample_provider();
        missing.settings_config["env"]
            .as_object_mut()
            .unwrap()
            .remove("ANTHROPIC_AUTH_TOKEN");
        let error = extract_claude_provider(&missing).err().unwrap();
        assert!(error.to_string().to_lowercase().contains("api key"));
        assert!(!error.to_string().contains("sk-test-secret"));

        let mut managed = sample_provider();
        managed.meta = Some(ProviderMeta {
            auth_binding: Some(AuthBinding {
                source: AuthBindingSource::ManagedAccount,
                auth_provider: Some("github_copilot".to_string()),
                account_id: None,
            }),
            ..Default::default()
        });
        assert!(extract_claude_provider(&managed)
            .err()
            .unwrap()
            .to_string()
            .to_lowercase()
            .contains("managed"));

        let mut official = sample_provider();
        official.category = Some("official".to_string());
        assert!(extract_claude_provider(&official)
            .err()
            .unwrap()
            .to_string()
            .to_lowercase()
            .contains("official"));
    }

    #[test]
    fn detects_dynamic_reference_forms_without_executing_them() {
        for value in [
            "!echo hi",
            "  !echo hi",
            "${API_KEY}",
            "$API_KEY",
            "{env:API_KEY}",
            "{file:/tmp/key}",
        ] {
            assert!(
                detect_dynamic_reference(value).is_some(),
                "should reject {value}"
            );
        }

        assert!(detect_dynamic_reference("sk-test").is_none());
        assert!(detect_dynamic_reference("https://example.com/v1").is_none());
    }

    #[test]
    fn flags_only_uncertain_reused_urls_and_unmigrated_extras() {
        let mut source = extract_claude_provider(&sample_provider()).unwrap();
        source.base_url = "https://api.example.com/anthropic".to_string();

        assert!(url_warning_codes(
            &source,
            "pi",
            MigrationProtocol::Anthropic,
            &source.base_url,
        )
        .is_empty());

        for url in [
            "https://api.example.com/anthropic",
            "https://api.example.com/v1/messages",
            "https://api.example.com/responses",
        ] {
            source.base_url = url.to_string();
            let warnings =
                url_warning_codes(&source, "workbuddy", MigrationProtocol::OpenAiChat, url);
            assert!(
                warnings.contains(&"urlNeedsReview"),
                "missing warning for {url}"
            );
        }

        source.is_full_url = true;
        source.has_unmigrated_extras = true;
        let warnings = url_warning_codes(
            &source,
            "workbuddy",
            MigrationProtocol::OpenAiChat,
            &source.base_url,
        );
        assert!(warnings.contains(&"fullUrlNeedsReview"));
        assert!(warnings.contains(&"sourceExtrasNotMigrated"));
    }

    #[test]
    fn derives_only_unambiguous_chat_completions_urls() {
        assert_eq!(
            chat_completions_url("https://api.example.com/v1"),
            Some("https://api.example.com/v1/chat/completions".to_string())
        );
        assert_eq!(
            chat_completions_url("https://api.example.com/v1/chat/completions"),
            Some("https://api.example.com/v1/chat/completions".to_string())
        );
        assert_eq!(chat_completions_url("https://api.example.com/openai"), None);
    }
}
