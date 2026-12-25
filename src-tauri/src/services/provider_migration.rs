use crate::app_config::AppType;
use crate::deeplink::generate_provider_id;
use crate::error::AppError;
use crate::provider::Provider;
use crate::provider_migration::{
    build_target_provider, capabilities_for, detect_dynamic_reference, extract_claude_provider,
    url_warning_codes, ExtractedClaudeProvider, MigrationIssue, MigrationPlan, MigrationPlanStatus,
    MigrationProtocol, MigrationRequest, MigrationResult, MigrationTargetInput, ModelSelectionMode,
};
use crate::services::ProviderService;
use crate::store::AppState;
use std::str::FromStr;

struct PreparedTarget {
    plan: MigrationPlan,
    provider: Option<Provider>,
}

fn issue(code: &str, detail: Option<String>) -> MigrationIssue {
    MigrationIssue {
        code: code.to_string(),
        detail,
    }
}

fn parse_protocol(raw: &str) -> Option<MigrationProtocol> {
    match raw {
        "anthropic" => Some(MigrationProtocol::Anthropic),
        "openai_chat" => Some(MigrationProtocol::OpenAiChat),
        "openai_responses" => Some(MigrationProtocol::OpenAiResponses),
        "gemini_native" => Some(MigrationProtocol::GeminiNative),
        _ => None,
    }
}

fn safe_error(error: &AppError, secrets: &[String]) -> String {
    crate::redact_known_secrets_strict(&error.to_string(), secrets)
}

fn native_provider_exists(app: &AppType, id: &str) -> Result<bool, AppError> {
    match app {
        AppType::Pi => crate::pi_config::pi_provider_exists(id),
        AppType::Kimi => crate::kimi_config::provider_key_exists(id),
        AppType::Dsh => crate::dsh_config::provider_key_exists(id),
        AppType::Copilot => crate::copilot_config::provider_key_exists(id),
        AppType::Mcode => crate::mcode_config::provider_key_exists(id),
        AppType::Qoder => {
            let edition = crate::qoder_config::current_edition();
            Ok(crate::qoder_models::providers(edition)?.contains_key(id))
        }
        AppType::ZCode => Ok(crate::zcode_config::get_providers()?.contains_key(id)),
        _ => Ok(false),
    }
}

fn resolve_target(
    state: &AppState,
    source: &ExtractedClaudeProvider,
    input: &MigrationTargetInput,
) -> PreparedTarget {
    let capabilities = match capabilities_for(&input.app) {
        Some(capabilities) => capabilities,
        None => {
            return PreparedTarget {
                plan: MigrationPlan {
                    app: input.app.clone(),
                    status: MigrationPlanStatus::Unsupported,
                    protocols: Vec::new(),
                    protocol: None,
                    base_url: String::new(),
                    models: Vec::new(),
                    model_mode: ModelSelectionMode::SinglePrimary,
                    provider_id: None,
                    warnings: Vec::new(),
                    blocking_issues: vec![issue("unsupportedTarget", None)],
                },
                provider: None,
            };
        }
    };

    let app = match AppType::from_str(&input.app) {
        Ok(app) => app,
        Err(error) => {
            return PreparedTarget {
                plan: MigrationPlan {
                    app: input.app.clone(),
                    status: MigrationPlanStatus::Blocked,
                    protocols: capabilities.protocols.to_vec(),
                    protocol: None,
                    base_url: input.base_url.clone().unwrap_or_default(),
                    models: input.models.clone().unwrap_or_default(),
                    model_mode: capabilities.model_mode,
                    provider_id: None,
                    warnings: Vec::new(),
                    blocking_issues: vec![issue("invalidApp", Some(error.to_string()))],
                },
                provider: None,
            };
        }
    };

    let protocol = input
        .protocol
        .as_deref()
        .and_then(parse_protocol)
        .unwrap_or_else(|| {
            if capabilities.protocols.contains(&source.protocol) {
                source.protocol
            } else {
                capabilities.protocols[0]
            }
        });
    let base_url = input
        .base_url
        .clone()
        .unwrap_or_else(|| source.base_url.clone());
    let api_key = input
        .api_key
        .clone()
        .unwrap_or_else(|| source.api_key.clone());
    let models = input.models.clone().unwrap_or_else(|| {
        let mut defaults: Vec<String> =
            source.models.iter().map(|model| model.id.clone()).collect();
        if capabilities.model_mode != ModelSelectionMode::Multiple {
            defaults.truncate(1);
        }
        defaults
    });

    let mut warnings = url_warning_codes(source, &input.app, protocol, &base_url)
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    if matches!(app, AppType::Codex | AppType::GrokBuild)
        && protocol != MigrationProtocol::OpenAiResponses
    {
        warnings.push("existingProxyRequired".to_string());
    }
    warnings.sort();
    warnings.dedup();

    let mut blocking_issues = Vec::new();
    if input.protocol.is_some() && parse_protocol(input.protocol.as_deref().unwrap_or("")).is_none()
    {
        blocking_issues.push(issue("unsupportedProtocol", input.protocol.clone()));
    }
    if !capabilities.protocols.contains(&protocol) {
        blocking_issues.push(issue(
            "unsupportedProtocol",
            Some(protocol.as_str().to_string()),
        ));
    }
    if detect_dynamic_reference(&base_url).is_some() || detect_dynamic_reference(&api_key).is_some()
    {
        blocking_issues.push(issue("dynamicReferenceNotAllowed", None));
    }
    let valid_url = url::Url::parse(&base_url).is_ok_and(|url| {
        let http_with_host = matches!(url.scheme(), "http" | "https") && url.host_str().is_some();
        if app == AppType::Qoder {
            http_with_host
                && url.query().is_none()
                && url.fragment().is_none()
                && url.username().is_empty()
                && url.password().is_none()
        } else {
            http_with_host
        }
    });
    if !valid_url {
        let code = if app == AppType::Qoder {
            "qoderUrlNotAllowed"
        } else {
            "invalidBaseUrl"
        };
        blocking_issues.push(issue(code, None));
    }

    if models.is_empty() {
        blocking_issues.push(issue("modelRequired", None));
    }
    if capabilities.model_mode == ModelSelectionMode::SinglePrimary && models.len() > 1 {
        blocking_issues.push(issue("tooManyModels", None));
    }

    let provider_id = if app == AppType::Codebuddy {
        models.first().cloned()
    } else if let Some(id) = input.provider_key.clone() {
        Some(id)
    } else {
        match generate_provider_id(state, &app, &source.name) {
            Ok(id) => Some(id),
            Err(error) => {
                blocking_issues.push(issue(
                    "providerIdGenerationFailed",
                    Some(safe_error(&error, std::slice::from_ref(&api_key))),
                ));
                None
            }
        }
    };

    if let Some(id) = provider_id.as_deref() {
        match state.db.get_provider_by_id(id, &app) {
            Ok(Some(_)) => blocking_issues.push(issue("providerKeyExists", Some(id.to_string()))),
            Ok(None) => {}
            Err(error) => blocking_issues.push(issue(
                "providerLookupFailed",
                Some(safe_error(&error, std::slice::from_ref(&api_key))),
            )),
        }
        match native_provider_exists(&app, id) {
            Ok(true) => blocking_issues.push(issue("providerKeyExists", Some(id.to_string()))),
            Ok(false) => {}
            Err(error) => blocking_issues.push(issue(
                "nativeConfigUnreadable",
                Some(safe_error(&error, std::slice::from_ref(&api_key))),
            )),
        }
    }

    if app == AppType::WorkBuddy {
        match crate::workbuddy_config::model_owners() {
            Ok(owners) => {
                for model in &models {
                    if let Some(owner) = owners.iter().find(|entry| &entry.id == model) {
                        let detail = owner
                            .owner
                            .as_deref()
                            .map(|owner_id| format!("{model} ({owner_id})"))
                            .unwrap_or_else(|| model.clone());
                        blocking_issues.push(issue("modelIdConflict", Some(detail)));
                    }
                }
            }
            Err(error) => blocking_issues.push(issue(
                "nativeConfigUnreadable",
                Some(safe_error(&error, std::slice::from_ref(&api_key))),
            )),
        }
    }
    if app == AppType::Codebuddy {
        if let Some(model) = models.first() {
            match crate::codebuddy_config::provider_key_exists(model) {
                Ok(true) => blocking_issues.push(issue("modelIdConflict", Some(model.clone()))),
                Ok(false) => {}
                Err(error) => blocking_issues.push(issue(
                    "nativeConfigUnreadable",
                    Some(safe_error(&error, std::slice::from_ref(&api_key))),
                )),
            }
        }
    }

    let mut provider = None;
    if blocking_issues.is_empty() {
        if let Some(id) = provider_id.as_deref() {
            match build_target_provider(&app, source, id, protocol, &base_url, &api_key, &models) {
                Ok(candidate) => {
                    if let Err(error) =
                        ProviderService::validate_provider_settings(&app, &candidate)
                    {
                        blocking_issues.push(issue(
                            "targetValidationFailed",
                            Some(safe_error(&error, std::slice::from_ref(&api_key))),
                        ));
                    } else {
                        provider = Some(candidate);
                    }
                }
                Err(error) => blocking_issues.push(issue(
                    "targetBuildFailed",
                    Some(safe_error(&error, std::slice::from_ref(&api_key))),
                )),
            }
        }
    }

    let status = if blocking_issues.is_empty() {
        if warnings.is_empty() {
            MigrationPlanStatus::Ready
        } else {
            MigrationPlanStatus::ReadyWithWarnings
        }
    } else {
        MigrationPlanStatus::Blocked
    };
    let plan = MigrationPlan {
        app: input.app.clone(),
        status,
        protocols: capabilities.protocols.to_vec(),
        protocol: Some(protocol),
        base_url,
        models,
        model_mode: capabilities.model_mode,
        provider_id,
        warnings,
        blocking_issues,
    };
    PreparedTarget { plan, provider }
}

fn load_source(
    state: &AppState,
    request: &MigrationRequest,
) -> Result<ExtractedClaudeProvider, AppError> {
    let provider = state
        .db
        .get_provider_by_id(&request.source_id, &AppType::Claude)?
        .ok_or_else(|| {
            AppError::InvalidInput(format!(
                "Claude provider '{}' does not exist",
                request.source_id
            ))
        })?;
    extract_claude_provider(&provider)
}

pub fn preview(
    state: &AppState,
    request: &MigrationRequest,
) -> Result<Vec<MigrationPlan>, AppError> {
    let source = load_source(state, request)?;
    Ok(request
        .targets
        .iter()
        .map(|input| resolve_target(state, &source, input).plan)
        .collect())
}

pub fn commit(
    state: &AppState,
    request: &MigrationRequest,
) -> Result<Vec<MigrationResult>, AppError> {
    let source = load_source(state, request)?;
    let secrets = vec![source.api_key.clone()];
    let mut results = Vec::new();

    for input in &request.targets {
        let prepared = resolve_target(state, &source, input);
        let app = input.app.clone();
        let provider_id = prepared.plan.provider_id.clone();
        let mut warnings = prepared.plan.warnings.clone();

        let failure = prepared.plan.blocking_issues.first().map(|blocker| {
            format!(
                "{}: {}",
                blocker.code,
                blocker
                    .detail
                    .as_deref()
                    .unwrap_or("target cannot be migrated")
            )
        });
        if let Some(error) = failure {
            results.push(MigrationResult {
                app,
                provider_id,
                created: false,
                switched: false,
                warnings,
                error: Some(error),
            });
            continue;
        }
        let missing_ack = warnings
            .iter()
            .find(|code| !input.acknowledged_warnings.contains(code));
        if let Some(code) = missing_ack.cloned() {
            results.push(MigrationResult {
                app,
                provider_id,
                created: false,
                switched: false,
                warnings,
                error: Some(format!("warningsNotAcknowledged: {code}")),
            });
            continue;
        }

        let Some(provider) = prepared.provider else {
            results.push(MigrationResult {
                app,
                provider_id,
                created: false,
                switched: false,
                warnings,
                error: Some("targetBuildFailed: no provider was generated".to_string()),
            });
            continue;
        };
        let Ok(app_type) = AppType::from_str(&app) else {
            results.push(MigrationResult {
                app,
                provider_id,
                created: false,
                switched: false,
                warnings,
                error: Some("invalidApp".to_string()),
            });
            continue;
        };
        let id = provider.id.clone();
        let additive = app_type.spec().additive;
        let add_to_live = input.add_to_live.unwrap_or(true);
        let add_result = if additive {
            ProviderService::add(state, app_type.clone(), provider, add_to_live)
        } else {
            ProviderService::add_without_switching(state, app_type.clone(), provider)
        };

        if let Err(error) = add_result {
            results.push(MigrationResult {
                app,
                provider_id,
                created: false,
                switched: false,
                warnings,
                error: Some(safe_error(&error, &secrets)),
            });
            continue;
        }

        let mut switched = false;
        let mut switch_error = None;
        if additive {
            if input.switch_after_add.unwrap_or(false) {
                warnings.push("switchOnlyForSingleActiveApps".to_string());
            }
        } else if input.switch_after_add.unwrap_or(false) {
            match ProviderService::switch(state, app_type, &id) {
                Ok(_) => switched = true,
                Err(error) => switch_error = Some(safe_error(&error, &secrets)),
            }
        }
        results.push(MigrationResult {
            app,
            provider_id,
            created: true,
            switched,
            warnings,
            error: switch_error.map(|error| format!("provider created but switch failed: {error}")),
        });
    }

    Ok(results)
}
