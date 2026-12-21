//! Cleanup (the Maintenance page).

use tauri::State;

use tuxforge_core::modules::maintenance::cleanup::{CleanupModule, CleanupTarget};
use tuxforge_core::modules::Module;

use crate::state::AppState;

#[tauri::command]
pub async fn reclaimable_space(state: State<'_, AppState>) -> Result<Vec<CleanupTarget>, String> {
    let ctx = state.context()?;
    let module = CleanupModule::new();
    module.measure(&ctx).await.map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn clean_system(
    state: State<'_, AppState>,
    dry_run: Option<bool>,
) -> Result<Vec<String>, String> {
    let ctx = state.context()?;
    let dry_run = dry_run.unwrap_or(ctx.config.dry_run_default);
    let module = CleanupModule::new();
    let result = module.apply(&ctx, dry_run).await.map_err(|err| err.to_string())?;
    let mut messages: Vec<String> = result
        .changes
        .into_iter()
        .map(|change| change.description)
        .collect();
    messages.extend(result.messages);
    Ok(messages)
}
