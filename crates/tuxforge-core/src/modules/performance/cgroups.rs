//! `cgroups` — resource ceilings for user sessions (v2 slices).

use crate::modules::helpers::{ConfigFileModule, ModuleMeta};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const SLICE_CONF: &str = "/etc/systemd/system/user.slice.d/50-tuxforge.conf";

pub fn render(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("cgroups", "User slice limits (TuxForge)") +
        "[Slice]\n\
         # Leave headroom so a single runaway app cannot freeze the desktop.\n\
         MemoryHigh=85%\n\
         MemoryMax=95%\n\
         # Give interactive sessions a scheduling advantage over background work.\n\
         CPUWeight=200\n\
         IOWeight=200\n\
         TasksMax=infinity\n"
}

pub fn module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "cgroups",
            "cgroup limits",
            "Caps the user session slice so one memory-hungry process cannot make \
             the whole desktop unresponsive.",
            Category::Performance,
            RiskLevel::Low,
        )
        .explain(
            "With cgroup v2 a MemoryHigh limit makes the kernel throttle allocation \
             and reclaim early instead of letting the OOM killer freeze the session. \
             85 % is high enough that a normal workload never notices.",
        ),
        SLICE_CONF,
        render,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
