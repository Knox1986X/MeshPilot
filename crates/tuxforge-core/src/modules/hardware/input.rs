//! `input` — mice, keyboards and the input stack.

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Module, RiskLevel, ScanResult};
use crate::SystemContext;

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "input",
            "Input devices",
            "Lists input devices and whether libinput is driving them.",
            Category::Hardware,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "Two drivers fighting over one touchpad is a classic cause of jumping cursors. \
             libinput should be the only one.",
        ),
        |ctx: &SystemContext| {
            let mut result = ScanResult::new(100);
            let mut count = 0usize;
            for entry in ctx.paths.list("/sys/class/input") {
                let name = entry.rsplit('/').next().unwrap_or_default();
                if !name.starts_with("event") {
                    continue;
                }
                count += 1;
                let device = ctx
                    .paths
                    .read_trimmed(format!("{entry}/device/name"))
                    .unwrap_or_else(|| "unknown".into());
                result.details.insert(name.to_string(), device);
            }
            result
                .details
                .insert("event devices".into(), count.to_string());
            let libinput = ctx.executor.program_exists("libinput");
            result
                .details
                .insert("libinput".into(), libinput.to_string());
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
