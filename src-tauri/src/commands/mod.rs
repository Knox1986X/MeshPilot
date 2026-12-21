//! IPC commands. Each module mirrors one GUI page.

pub mod ai;
pub mod apply;
pub mod backups;
pub mod benchmarks;
pub mod drivers;
pub mod maintenance;
pub mod migration;
pub mod scan;
pub mod settings;
pub mod system;

use serde::Serialize;

/// Event names the frontend subscribes to.
pub mod events {
    pub const SCAN_STARTED: &str = "scan://started";
    pub const SCAN_PROGRESS: &str = "scan://progress";
    pub const SCAN_FINISHED: &str = "scan://finished";
    pub const APPLY_PROGRESS: &str = "apply://progress";
    pub const APPLY_FINISHED: &str = "apply://finished";
    pub const BENCHMARK_PROGRESS: &str = "benchmark://progress";
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub step: usize,
    pub total: usize,
    pub id: String,
    pub label: String,
    /// 0–100 when known (per module score or per-package progress).
    pub percent: Option<u8>,
}
