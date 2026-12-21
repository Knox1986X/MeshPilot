//! Backups and rollback.

use serde::Serialize;
use tauri::State;

use tuxforge_core::backup::BackupRecord;
use tuxforge_core::engine;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct BackupInfo {
    pub id: String,
    pub module_id: String,
    pub reason: String,
    pub created_at: String,
    pub files: usize,
    pub modified_paths: Vec<String>,
}

impl From<&BackupRecord> for BackupInfo {
    fn from(record: &BackupRecord) -> Self {
        Self {
            id: record.id.clone(),
            module_id: record.module_id.clone(),
            reason: record.description.clone(),
            created_at: record.created_at.to_rfc3339(),
            files: record.file_count(),
            modified_paths: record.modified_paths(),
        }
    }
}

#[tauri::command]
pub fn list_backups(state: State<'_, AppState>) -> Result<Vec<BackupInfo>, String> {
    let ctx = state.context()?;
    Ok(ctx.backups.list().iter().map(BackupInfo::from).collect())
}

/// `target` accepts a backup id, a module id or `last`.
#[tauri::command]
pub fn rollback(state: State<'_, AppState>, target: String) -> Result<Vec<String>, String> {
    let ctx = state.context()?;
    if ctx.dry_run {
        return Err("rollback is not available in dry-run mode".into());
    }
    engine::rollback(&ctx, &target).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn prune_backups(state: State<'_, AppState>) -> Result<usize, String> {
    let ctx = state.context()?;
    engine::prune_backups(&ctx).map_err(|err| err.to_string())
}
