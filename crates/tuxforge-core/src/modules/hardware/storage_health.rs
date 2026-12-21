//! `storage_health` — SMART, wear levelling and SSD lifetime.

use crate::SystemContext;
use crate::modules::helpers::{ModuleMeta, ProbeModule, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn tools() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "storage_health",
            "SMART monitoring",
            "Installs smartmontools and enables the SMART daemon for early failure \
             warnings.",
            Category::Storage,
            RiskLevel::Low,
        )
        .explain(
            "SMART predicts most disk failures weeks in advance. smartd mails you (or logs) \
             when an attribute leaves its safe range.",
        ),
        &["smartmontools"],
    )
}

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "storage_smart",
            "Disk wear",
            "Reports the SSD wear level and power-on hours.",
            Category::Storage,
            RiskLevel::Safe,
        )
        .read_only(),
        |ctx: &SystemContext| {
            let mut result = crate::modules::traits::ScanResult::new(100);
            for disk in &ctx.hardware.disks {
                let media_wear = ctx
                    .paths
                    .read_trimmed(format!("/sys/block/{}/device/health", disk.name));
                result.details.insert(
                    disk.name.clone(),
                    format!(
                        "{} — {} — {}",
                        disk.model,
                        crate::util::human_bytes(disk.size_bytes),
                        media_wear.unwrap_or_else(|| "wear level not exposed".into())
                    ),
                );
            }
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(tools()), Box::new(module())]
}
