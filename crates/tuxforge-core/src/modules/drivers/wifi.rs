//! `wifi` — Wi-Fi chips, firmware and rfkill state.

use crate::modules::drivers::{DeviceType, DriverModule};
use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Module, RiskLevel, ScanResult};
use crate::SystemContext;

pub fn module() -> DriverModule {
    DriverModule::new(DeviceType::Wifi)
}

/// `rfkill` — a soft-blocked radio is the most common "my Wi-Fi is gone" cause.
pub fn rfkill() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "rfkill",
            "Radio kill switches",
            "Checks whether Wi-Fi or Bluetooth is soft-blocked by rfkill.",
            Category::Drivers,
            RiskLevel::Safe,
        )
        .read_only(),
        |ctx: &SystemContext| {
            let mut blocked = Vec::new();
            for entry in ctx.paths.list("/sys/class/rfkill") {
                let name = ctx
                    .paths
                    .read_trimmed(format!("{entry}/name"))
                    .unwrap_or_else(|| "unknown".into());
                let soft = ctx
                    .paths
                    .read_trimmed(format!("{entry}/soft"))
                    .unwrap_or_else(|| "0".into());
                let hard = ctx
                    .paths
                    .read_trimmed(format!("{entry}/hard"))
                    .unwrap_or_else(|| "0".into());
                if soft == "1" || hard == "1" {
                    blocked.push(format!("{name} ({})", if hard == "1" { "hard" } else { "soft" }));
                }
            }
            let mut result = ScanResult::new(if blocked.is_empty() { 100 } else { 30 });
            result.details.insert(
                "blocked".into(),
                if blocked.is_empty() {
                    "none".to_string()
                } else {
                    blocked.join(", ")
                },
            );
            if !blocked.is_empty() {
                result.findings.push(crate::modules::traits::Finding::warning(
                    "radio is blocked",
                    "rfkill has disabled the radio; no driver can fix that.",
                    blocked.join(", "),
                    "unblocked",
                ));
            }
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module()), Box::new(rfkill())]
}
