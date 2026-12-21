//! `machine_cloner` — copy a TuxForge setup onto a second PC.

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Module, RiskLevel, ScanResult};
use crate::SystemContext;

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "machine_cloner",
            "Clone to another machine",
            "Compares this machine's bundle with an imported one and lists what would \
             have to change for the target hardware.",
            Category::Migration,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "Copying a profile between machines fails when the GPU or the display server \
             differs. TuxForge compares the two bundles first and only replays the modules \
             that make sense on the target.",
        ),
        |ctx: &SystemContext| {
            let exports = ctx
                .paths
                .list("/var/lib/tuxforge/exports")
                .into_iter()
                .filter(|path| path.ends_with(".yaml"))
                .collect::<Vec<_>>();
            let mut result = ScanResult::new(if exports.is_empty() { 60 } else { 100 });
            result
                .details
                .insert("available bundles".into(), exports.len().to_string());
            result.details.insert(
                "this machine".into(),
                format!(
                    "{} / {} / {:.1} GiB RAM",
                    ctx.distro.name,
                    ctx.hardware.cpu.model,
                    ctx.hardware.ram_gib()
                ),
            );
            if exports.is_empty() {
                result.findings.push(crate::modules::traits::Finding::info(
                    "no bundles to clone from",
                    "Export a profile on the source machine first.",
                    "none",
                    "machine-*.yaml",
                ));
            }
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
