//! Configuration round-trip.

use std::sync::Arc;

use serde::Serialize;
use tauri::State;

use tuxforge_core::config::Config;

use crate::state::{detect, AppState};

#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub config: Config,
    pub user_path: Option<String>,
    pub system_path: String,
    pub defaults: Config,
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    let ctx = state.context()?;
    Ok(Settings {
        config: ctx.config.clone(),
        user_path: Config::user_path().map(|path| path.display().to_string()),
        system_path: Config::SYSTEM_PATH.to_string(),
        defaults: Config::default(),
    })
}

/// Persist to `~/.config/tuxforge/config.yaml` and re-detect so the change takes
/// effect immediately (theme, language, disabled modules).
#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    config: Config,
) -> Result<Settings, String> {
    let path = config.save_user().map_err(|err| err.to_string())?;
    let ctx = detect(config).map_err(|err| err.to_string())?;
    let settings = Settings {
        config: ctx.config.clone(),
        user_path: Some(path.display().to_string()),
        system_path: Config::SYSTEM_PATH.to_string(),
        defaults: Config::default(),
    };
    state.replace(Arc::new(ctx));
    Ok(settings)
}

#[tauri::command]
pub async fn reset_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    if let Some(path) = Config::user_path() {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|err| err.to_string())?;
        }
    }
    let config = Config::load(&tuxforge_core::util::SystemPaths::detect());
    let ctx = detect(config).map_err(|err| err.to_string())?;
    let settings = Settings {
        config: ctx.config.clone(),
        user_path: Config::user_path().map(|path| path.display().to_string()),
        system_path: Config::SYSTEM_PATH.to_string(),
        defaults: Config::default(),
    };
    state.replace(Arc::new(ctx));
    Ok(settings)
}
