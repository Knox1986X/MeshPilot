//! TuxForge desktop backend.
//!
//! The GUI is a thin shell: every optimisation lives in `tuxforge-core`, which is
//! also what the CLI and the TUI use. That keeps the three frontends honest — a
//! change can never work in the GUI but fail on a headless server.
//!
//! Two design rules matter for the UI:
//!
//! 1. Long operations (scan, benchmark, package install) are `async` commands and
//!    emit progress events instead of blocking the window.
//! 2. Everything that writes to the system takes an explicit `dry_run` flag, so
//!    the preview button and the real "apply" button run the same code.

pub mod commands;
pub mod state;

use std::sync::Arc;

use tauri::Manager;

use crate::state::AppState;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let handle = app.handle().clone();
            // Load the config and detect the system once at startup; commands
            // refresh it on demand (`refresh_system`).
            let state = match tuxforge_core::SystemContext::detect(
                tuxforge_core::config::Config::load(&tuxforge_core::util::SystemPaths::detect()),
                false,
                false,
            ) {
                Ok(ctx) => AppState::new(Arc::new(ctx)),
                Err(err) => {
                    tracing::error!("system detection failed: {err}");
                    AppState::unavailable(err.to_string())
                }
            };
            handle.manage(state);
            tracing::info!("TuxForge {} backend ready", tuxforge_core::VERSION);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::get_system_info,
            commands::system::get_version,
            commands::system::refresh_system,
            commands::system::log_tail,
            commands::scan::list_modules,
            commands::scan::list_categories,
            commands::scan::scan_all,
            commands::scan::scan_module,
            commands::scan::system_score,
            commands::apply::preview,
            commands::apply::apply_modules,
            commands::apply::apply_profile,
            commands::apply::list_profiles,
            commands::backups::list_backups,
            commands::backups::rollback,
            commands::backups::prune_backups,
            commands::drivers::scan_devices,
            commands::drivers::install_recommended,
            commands::drivers::install_driver,
            commands::drivers::firmware_updates,
            commands::benchmarks::run_benchmark,
            commands::benchmarks::benchmark_history,
            commands::benchmarks::compare_benchmarks,
            commands::maintenance::reclaimable_space,
            commands::maintenance::clean_system,
            commands::migration::export_machine,
            commands::migration::import_machine,
            commands::migration::list_snapshots,
            commands::migration::create_snapshot,
            commands::ai::ai_status,
            commands::ai::ai_ask,
            commands::ai::ai_report,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::reset_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TuxForge");
}
