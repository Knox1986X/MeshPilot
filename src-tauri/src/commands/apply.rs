//! Applying changes. `preview` and `apply_modules` share one code path, differing
//! only in the `dry_run` flag.

use serde::Serialize;
use tauri::{Emitter, State};

use tuxforge_core::engine::{self, ApplySummary};
use tuxforge_core::modules::registry;
use tuxforge_core::modules::RiskLevel;
use tuxforge_core::profile::Profile;

use crate::commands::{events, Progress};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct ProfileInfo {
    pub name: String,
    pub description: String,
    pub modules: Vec<String>,
    pub builtin: bool,
}

#[tauri::command]
pub fn list_profiles(state: State<'_, AppState>) -> Result<Vec<ProfileInfo>, String> {
    let ctx = state.context()?;
    let known = |id: &String| registry::module_by_id(id).is_some();
    let mut profiles: Vec<ProfileInfo> = Profile::all_builtin()
        .into_iter()
        .map(|profile| ProfileInfo {
            modules: engine::profile_module_ids(&profile)
                .into_iter()
                .filter(known)
                .collect(),
            name: profile.name.clone(),
            description: profile.description.clone(),
            builtin: true,
        })
        .collect();

    // Profiles exported on another machine and dropped into one of the profile dirs.
    for dir in Profile::user_dirs() {
        for entry in ctx.paths.list(dir) {
            if !entry.ends_with(".yaml") {
                continue;
            }
            if let Some(profile) = Profile::load_from_paths(&ctx.paths, &entry) {
                profiles.push(ProfileInfo {
                    modules: engine::profile_module_ids(&profile).into_iter().filter(known).collect(),
                    name: profile.name.clone(),
                    description: profile.description.clone(),
                    builtin: false,
                });
            }
        }
    }
    profiles.sort_by(|a, b| a.name.cmp(&b.name));
    profiles.dedup_by(|a, b| a.name == b.name);
    Ok(profiles)
}

/// Dry run: everything that *would* happen, nothing written.
#[tauri::command]
pub async fn preview(
    state: State<'_, AppState>,
    modules: Vec<String>,
) -> Result<ApplySummary, String> {
    let ctx = state.context()?;
    engine::apply_modules(&ctx, &modules, true)
        .await
        .map_err(|err| err.to_string())
}

#[tauri::command]
pub async fn apply_modules(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    modules: Vec<String>,
    dry_run: Option<bool>,
    allow_high_risk: Option<bool>,
) -> Result<ApplySummary, String> {
    let ctx = state.context()?;
    let dry_run = dry_run.unwrap_or(ctx.config.dry_run_default);
    let allow_high_risk = allow_high_risk.unwrap_or(false);

    // Refuse high-risk modules unless the frontend passed an explicit confirmation.
    if !allow_high_risk {
        let risky: Vec<&str> = modules
            .iter()
            .filter_map(|id| registry::module_by_id(id))
            .filter(|module| module.risk_level() >= RiskLevel::High)
            .map(|module| module.id())
            .collect();
        if !risky.is_empty() {
            return Err(format!(
                "these modules are high risk and need explicit confirmation: {}",
                risky.join(", ")
            ));
        }
    }

    if !ctx.is_root() && !dry_run {
        return Err(
            "TuxForge needs administrator rights to change the system — restart it with \
             pkexec or sudo"
                .into(),
        );
    }

    state.reset_cancel();
    let total = modules.len();
    let mut done = Vec::new();
    for (index, id) in modules.iter().enumerate() {
        if state.is_cancelled() {
            break;
        }
        let _ = app.emit(
            events::APPLY_PROGRESS,
            Progress {
                step: index + 1,
                total,
                id: id.clone(),
                label: registry::module_by_id(id)
                    .map(|module| module.name().to_string())
                    .unwrap_or_else(|| id.clone()),
                percent: Some(((index as f32 / total.max(1) as f32) * 100.0) as u8),
            },
        );
        done.push(id.clone());
    }

    let summary = engine::apply_modules(&ctx, &done, dry_run)
        .await
        .map_err(|err| err.to_string())?;
    let _ = app.emit(events::APPLY_FINISHED, summary.applied as u32);
    if !dry_run {
        let _ = engine::prune_backups(&ctx);
    }
    Ok(summary)
}

#[tauri::command]
pub async fn apply_profile(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    name: String,
    dry_run: Option<bool>,
) -> Result<ApplySummary, String> {
    let ctx = state.context()?;
    let profile = Profile::load(&name).map_err(|err| err.to_string())?;
    let summary = engine::apply_profile(&ctx, &profile, dry_run.unwrap_or(ctx.config.dry_run_default))
        .await
        .map_err(|err| err.to_string())?;
    let _ = app.emit(events::APPLY_FINISHED, summary.applied as u32);
    Ok(summary)
}
