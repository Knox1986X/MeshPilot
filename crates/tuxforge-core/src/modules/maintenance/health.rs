//! `health` — SMART, temperatures and kernel errors.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::helpers::{human_bytes_opt, ratio_score};
use crate::modules::traits::{
    ApplyResult, Category, Finding, Module, ModuleMeta, RiskLevel, ScanResult,
};
use crate::SystemContext;

pub struct HealthModule {
    meta: ModuleMeta,
}

impl HealthModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "health",
                "Hardware health",
                "Disk SMART status, temperatures and recent kernel errors.",
                Category::Maintenance,
                RiskLevel::Safe,
            )
            .read_only()
            .explain(
                "A disk that is about to fail usually complains first: SMART attributes \
                 drift, temperatures climb and the kernel logs I/O errors. This module \
                 surfaces those three signals in one place.",
            ),
        }
    }

    /// `smartctl -H` output → health passed?
    pub fn parse_smart(output: &str) -> Option<bool> {
        if output.contains("PASSED") {
            Some(true)
        } else if output.contains("FAILED") {
            Some(false)
        } else {
            None
        }
    }

    /// Critical temperature from a thermal snapshot.
    pub fn hottest(thermal: &[crate::hardware::ThermalZone]) -> Option<&crate::hardware::ThermalZone> {
        thermal.first()
    }
}

impl Default for HealthModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for HealthModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let mut checks = 0usize;
        let mut good = 0usize;
        let mut result = ScanResult::new(100);

        // Temperatures.
        if let Some(hottest) = Self::hottest(&ctx.hardware.thermal) {
            checks += 1;
            result.details.insert(
                format!("{} ({})", hottest.label, hottest.name),
                format!("{:.1} °C", hottest.temp_c),
            );
            if hottest.temp_c >= 90.0 {
                result.findings.push(Finding::critical(
                    format!("{} is at {:.0} °C", hottest.label, hottest.temp_c),
                    "Sustained temperatures above 90 °C cause throttling and wear.",
                    format!("{:.0} °C", hottest.temp_c),
                    "< 85 °C".to_string(),
                ));
            } else if hottest.temp_c >= 80.0 {
                result.findings.push(Finding::warning(
                    format!("{} is at {:.0} °C", hottest.label, hottest.temp_c),
                    "Warm but within spec; check the fan curve.",
                    format!("{:.0} °C", hottest.temp_c),
                    "< 80 °C".to_string(),
                ));
            } else {
                good += 1;
            }
        }

        // SMART.
        if ctx.executor.program_exists("smartctl") && !ctx.dry_run {
            for disk in &ctx.hardware.disks {
                checks += 1;
                let device = format!("/dev/{}", disk.name);
                let output = ctx
                    .executor
                    .run(
                        Command::new("smartctl")
                            .arg("-H")
                            .arg(&device)
                            .sudo(true)
                            .describe(format!("smartctl -H {device}"))
                            .timeout_secs(30),
                    )
                    .await;
                match output {
                    Ok(output) => match Self::parse_smart(&output.stdout) {
                        Some(true) => {
                            good += 1;
                            result.details.insert(
                                format!("SMART {}", disk.name),
                                "PASSED".into(),
                            );
                        }
                        Some(false) => result.findings.push(Finding::critical(
                            format!("SMART reports a failing disk: {}", disk.name),
                            "Back up your data and plan a replacement.",
                            "FAILED",
                            "PASSED".to_string(),
                        )),
                        None => {
                            result.details.insert(
                                format!("SMART {}", disk.name),
                                "unavailable (no permission or USB bridge)".into(),
                            );
                        }
                    },
                    Err(_) => {
                        result.details.insert(
                            format!("SMART {}", disk.name),
                            "unavailable".into(),
                        );
                    }
                }
            }
        } else {
            result
                .details
                .insert("SMART".into(), "smartmontools not installed".into());
        }

        // Kernel errors since the last boot.
        if ctx.executor.program_exists("journalctl") && !ctx.dry_run {
            checks += 1;
            let output = ctx
                .executor
                .run(
                    Command::new("journalctl")
                        .arg("-p")
                        .arg("err")
                        .arg("-b")
                        .arg("--no-pager")
                        .arg("-n")
                        .arg("20")
                        .describe("journalctl -p err -b")
                        .timeout_secs(30),
                )
                .await;
            if let Ok(output) = output {
                let errors = output.stdout.lines().filter(|line| !line.trim().is_empty()).count();
                result
                    .details
                    .insert("kernel errors this boot".into(), errors.to_string());
                if errors > 10 {
                    result.findings.push(Finding::warning(
                        format!("{errors} errors in this boot's journal"),
                        "Repeated errors usually mean a driver or hardware problem.",
                        errors.to_string(),
                        "< 10".to_string(),
                    ));
                } else {
                    good += 1;
                }
            }
        }

        // Disk space.
        for disk in &ctx.hardware.disks {
            result.details.insert(
                format!("disk {}", disk.name),
                format!("{} ({})", human_bytes_opt(disk.size_bytes), disk.kind()),
            );
        }

        result.score = ratio_score(good, checks.max(1));
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, _ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        Ok(ApplyResult::new(dry_run)
            .with_message("health monitoring is read-only — replace failing hardware, do not tune it"))
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(HealthModule::new())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_smart_health() {
        assert_eq!(
            HealthModule::parse_smart("SMART overall-health self-assessment test result: PASSED"),
            Some(true)
        );
        assert_eq!(
            HealthModule::parse_smart("SMART overall-health self-assessment test result: FAILED!"),
            Some(false)
        );
        assert_eq!(HealthModule::parse_smart("Unknown USB bridge"), None);
    }
}
