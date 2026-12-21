//! `thermal` — thermal zones, throttling and fan curves.

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Finding, Module, RiskLevel, ScanResult, Suggestion};
use crate::SystemContext;

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "thermal",
            "Thermals",
            "Reads every thermal zone, flags throttling risk and suggests the right \
             daemon (thermald / power-profiles-daemon).",
            Category::Hardware,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "A laptop that gets hot does not fail — it silently drops to 800 MHz. Watching \
             the thermal zones is how you tell 'slow CPU' from 'slow because hot'.",
        ),
        |ctx: &SystemContext| {
            let zones = &ctx.hardware.thermal;
            let mut result = ScanResult::new(100);
            if zones.is_empty() {
                result
                    .details
                    .insert("zones".into(), "none exposed".into());
                result.score = 80;
                return Ok(result);
            }
            let mut good = 0usize;
            for zone in zones.iter().take(8) {
                result
                    .details
                    .insert(zone.label.clone(), format!("{:.1} °C", zone.temp_c));
                if zone.temp_c < 80.0 {
                    good += 1;
                } else {
                    result.findings.push(Finding::warning(
                        format!("{} at {:.0} °C", zone.label, zone.temp_c),
                        "Near the throttle point; the fan curve or paste may need attention.",
                        format!("{:.0} °C", zone.temp_c),
                        "< 80 °C".to_string(),
                    ));
                }
            }
            result.score = ((good * 100) / zones.len().min(8)).min(100) as u8;
            if ctx.hardware.machine.is_laptop {
                result.suggestions.push(
                    Suggestion::new(
                        "thermald",
                        "Install thermald",
                        "Intel's thermal daemon applies the vendor's cooling policy on \
                         laptops where the firmware does not.",
                    )
                    .with_command("tuxforge apply --module power"),
                );
            }
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
