//! Module registry and the `Module` contract.

pub mod ai;
pub mod benchmarks;
pub mod desktop;
pub mod drivers;
pub mod hardware;
pub mod helpers;
pub mod integrations;
pub mod maintenance;
pub mod migration;
pub mod network;
pub mod performance;
pub mod registry;
pub mod security;
pub mod software;
pub mod traits;
pub mod virtualization;

pub use traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleInfo, ModuleMeta,
    ModuleStatus, RiskLevel, ScanResult, Severity, Suggestion, ALL_BASES,
};
