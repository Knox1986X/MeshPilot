//! `display` — refresh rate, VRR and Night Light.

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Finding, Module, RiskLevel, ScanResult};
use crate::SystemContext;

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "display",
            "Display",
            "Reports connected outputs and whether a high refresh rate or VRR mode is \
             available.",
            Category::Hardware,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "Many monitors run at 60 Hz until you pick the higher mode. TuxForge lists what \
             each output supports so you can set it in your desktop's display settings.",
        ),
        |ctx: &SystemContext| {
            let mut result = ScanResult::new(100);
            let mut outputs = 0usize;
            for entry in ctx.paths.list("/sys/class/drm") {
                let name = entry.rsplit('/').next().unwrap_or_default().to_string();
                if !name.contains('-') || name.contains("Writeback") {
                    continue;
                }
                let status = ctx
                    .paths
                    .read_trimmed(format!("{entry}/status"))
                    .unwrap_or_default();
                if status != "connected" {
                    continue;
                }
                outputs += 1;
                let modes = ctx
                    .paths
                    .read(format!("{entry}/modes"))
                    .unwrap_or_default();
                let best = modes.lines().next().unwrap_or("unknown").to_string();
                let vrr = ctx
                    .paths
                    .read_trimmed(format!("{entry}/vrr_capable"))
                    .unwrap_or_else(|| "0".into());
                result.details.insert(
                    name.clone(),
                    format!("{best} (VRR: {})", if vrr == "1" { "yes" } else { "no" }),
                );
                if best.contains("1920x1080") && best.ends_with("60.00") {
                    result.findings.push(Finding::info(
                        format!("{name} runs at 60 Hz"),
                        "The monitor may support a higher refresh rate.",
                        "60 Hz",
                        "highest available mode".to_string(),
                    ));
                }
            }
            if outputs == 0 {
                result.details.insert("outputs".into(), "none connected".into());
            }
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
