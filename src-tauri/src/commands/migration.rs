//! Export / import and restore points.

use tauri::State;

use tuxforge_core::modules::migration::distro_migrator::MachineBundle;
use tuxforge_core::modules::migration::snapshot::{Snapshot, SnapshotModule};
use tuxforge_core::modules::Module;

use crate::state::AppState;

#[tauri::command]
pub async fn export_machine(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let ctx = state.context()?;
    let bundle = MachineBundle::capture(
        &ctx,
        Vec::new(),
        ctx.config.disabled_modules.clone(),
    );
    let yaml = bundle.to_yaml();
    let target = ctx.paths.resolve(&path);
    tuxforge_core::util::write_atomic(&target, &yaml).map_err(|err| err.to_string())?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub fn import_machine(state: State<'_, AppState>, path: String) -> Result<MachineBundle, String> {
    let ctx = state.context()?;
    let contents = ctx
        .paths
        .read(&path)
        .ok_or_else(|| format!("{path} does not exist"))?;
    MachineBundle::from_yaml(&contents).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn list_snapshots(state: State<'_, AppState>) -> Result<Vec<Snapshot>, String> {
    let ctx = state.context()?;
    Ok(SnapshotModule::list(&ctx))
}

#[tauri::command]
pub async fn create_snapshot(
    state: State<'_, AppState>,
    name: String,
) -> Result<Vec<String>, String> {
    let ctx = state.context()?;
    let module = SnapshotModule::new().with_name(name);
    let result = module
        .apply(&ctx, ctx.dry_run)
        .await
        .map_err(|err| err.to_string())?;
    Ok(result.changes.into_iter().map(|change| change.target).collect())
}
