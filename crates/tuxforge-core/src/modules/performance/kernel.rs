//! `kernel` — sysctl tuning for desktop responsiveness.

use crate::modules::helpers::{ModuleMeta, SysctlModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn module() -> SysctlModule {
    SysctlModule::new(
        ModuleMeta::new(
            "kernel",
            "Kernel tuning",
            "Swappiness, writeback, cache pressure and scheduler knobs from the \
             'performance' preset.",
            Category::Performance,
            RiskLevel::Low,
        )
        .explain(
            "These are the settings every Linux tuning guide starts with: keep \
             hot pages in RAM, flush dirty pages early and stop the NMI watchdog \
             from stealing cycles. Each value is written to its own drop-in in \
             /etc/sysctl.d, so rolling back is a file deletion.",
        ),
        "performance",
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
