//! Distribution, hardware and log commands.

use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use tuxforge_core::config::Config;
use tuxforge_core::system::{DistroSummary, HardwareSummary};
use tuxforge_core::SystemContext;

use crate::state::{detect, AppState};

#[derive(Debug, Clone, Serialize)]
pub struct SystemInfo {
    pub version: String,
    pub distro: DistroSummary,
    pub hardware: HardwareSummary,
    pub suggested_profile: String,
    pub is_root: bool,
    pub dry_run: bool,
    pub locale: String,
    pub theme: String,
    pub score: Option<u8>,
}

#[tauri::command]
pub fn get_version() -> String {
    tuxforge_core::VERSION.to_string()
}

#[tauri::command]
pub async fn get_system_info(state: State<'_, AppState>) -> Result<SystemInfo, String> {
    let ctx = state.context()?;
    Ok(info_for(&ctx))
}

fn info_for(ctx: &SystemContext) -> SystemInfo {
    let hardware = HardwareSummary::from(&ctx.hardware);
    SystemInfo {
        version: tuxforge_core::VERSION.to_string(),
        distro: DistroSummary::from(&ctx.distro),
        suggested_profile: hardware.suggested_profile().to_string(),
        is_root: ctx.is_root(),
        dry_run: ctx.dry_run,
        locale: ctx.i18n.locale().code().to_string(),
        theme: format!("{:?}", ctx.config.theme).to_lowercase(),
        hardware,
        score: None,
    }
}

/// Re-detect after a settings change or when the user asks for a refresh.
#[tauri::command]
pub async fn refresh_system(state: State<'_, AppState>) -> Result<SystemInfo, String> {
    let config = state
        .context()
        .map(|ctx| ctx.config.clone())
        .unwrap_or_else(|_| Config::load(&tuxforge_core::util::SystemPaths::detect()));
    let ctx = detect(config).map_err(|err| err.to_string())?;
    let info = info_for(&ctx);
    state.replace(Arc::new(ctx));
    Ok(info)
}

/// Tail of `/var/log/tuxforge.log`, for the Settings → Logs panel.
#[tauri::command]
pub async fn log_tail(state: State<'_, AppState>, lines: Option<usize>) -> Result<String, String> {
    let ctx = state.context()?;
    let contents = ctx
        .paths
        .read(tuxforge_core::LOG_FILE)
        .ok_or_else(|| format!("{} does not exist yet", tuxforge_core::LOG_FILE))?;
    let lines = lines.unwrap_or(200);
    let all: Vec<&str> = contents.lines().collect();
    Ok(all[all.len().saturating_sub(lines)..].join("\n"))
}
