use crate::provider_migration::{MigrationPlan, MigrationRequest, MigrationResult};
use crate::services::provider_migration::{commit, preview};
use crate::store::AppState;
use tauri::Manager;

#[allow(non_snake_case)]
#[tauri::command]
pub async fn previewProviderMigration(
    app: tauri::AppHandle,
    request: MigrationRequest,
) -> Result<Vec<MigrationPlan>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app
            .try_state::<AppState>()
            .ok_or_else(|| "应用状态不可用".to_string())?;
        preview(state.inner(), &request).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("供应商迁移预检任务执行失败: {error}"))?
}

#[allow(non_snake_case)]
#[tauri::command]
pub async fn commitProviderMigration(
    app: tauri::AppHandle,
    request: MigrationRequest,
) -> Result<Vec<MigrationResult>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app
            .try_state::<AppState>()
            .ok_or_else(|| "应用状态不可用".to_string())?;
        commit(state.inner(), &request).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("供应商迁移提交任务执行失败: {error}"))?
}
