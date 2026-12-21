//! Scanning: the Dashboard, every category page and the score gauge.

use serde::Serialize;
use tauri::{Emitter, State};

use tuxforge_core::engine::{self, ScanSummary};
use tuxforge_core::modules::{Category, ModuleInfo};
use tuxforge_core::scoring::SystemScore;

use crate::commands::{events, Progress};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct CategoryInfo {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub weight: f32,
    pub modules: usize,
}

#[tauri::command]
pub fn list_modules(state: State<'_, AppState>) -> Result<Vec<ModuleInfo>, String> {
    let ctx = state.context()?;
    Ok(engine::catalog(&ctx))
}

#[tauri::command]
pub fn list_categories(state: State<'_, AppState>) -> Result<Vec<CategoryInfo>, String> {
    let ctx = state.context()?;
    let modules = engine::catalog(&ctx);
    Ok(Category::all()
        .iter()
        .map(|category| CategoryInfo {
            id: category.id().to_string(),
            label: category.label().to_string(),
            icon: category.icon().to_string(),
            weight: category.weight(),
            modules: modules
                .iter()
                .filter(|module| module.category == *category)
                .count(),
        })
        .filter(|category| category.modules > 0)
        .collect())
}

/// Scan everything, or only the requested ids. Emits progress events so the UI
/// can show a live list while the slower probes (SMART, mirrors) run.
#[tauri::command]
pub async fn scan_all(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    modules: Option<Vec<String>>,
) -> Result<ScanSummary, String> {
    let ctx = state.context()?;
    state.reset_cancel();
    let total = modules
        .as_ref()
        .map(|ids| ids.len())
        .unwrap_or_else(|| engine::catalog(&ctx).len());
    let _ = app.emit(events::SCAN_STARTED, Progress {
        step: 0,
        total,
        id: String::new(),
        label: "scanning".into(),
        percent: Some(0),
    });

    let summary = engine::scan_all(&ctx, modules.as_deref())
        .await
        .map_err(|err| err.to_string())?;

    for (index, module) in summary.modules.iter().enumerate() {
        let _ = app.emit(
            events::SCAN_PROGRESS,
            Progress {
                step: index + 1,
                total: summary.modules.len(),
                id: module.id.clone(),
                label: module.name.clone(),
                percent: Some(module.score),
            },
        );
    }
    let _ = app.emit(events::SCAN_FINISHED, summary.score.overall);
    Ok(summary)
}

#[tauri::command]
pub async fn scan_module(
    state: State<'_, AppState>,
    id: String,
) -> Result<engine::ModuleScan, String> {
    let ctx = state.context()?;
    engine::scan_module(&ctx, &id)
        .await
        .map_err(|err| err.to_string())
}

/// The score alone, for the compact header widget that refreshes often.
#[tauri::command]
pub async fn system_score(state: State<'_, AppState>) -> Result<SystemScore, String> {
    let ctx = state.context()?;
    let summary = engine::scan_all(&ctx, None)
        .await
        .map_err(|err| err.to_string())?;
    Ok(summary.score)
}
