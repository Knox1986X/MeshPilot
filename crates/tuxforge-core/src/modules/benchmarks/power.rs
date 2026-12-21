//! `bench_power` — power draw from Intel RAPL / battery discharge rate.

use std::time::Duration;

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::benchmarks::{BenchmarkKind, BenchmarkReport, Measurement};
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Module, ModuleMeta, RiskLevel, ScanResult,
};
use crate::SystemContext;

/// Microjoules consumed since boot, from the first RAPL package domain.
pub fn rapl_microjoules(ctx: &SystemContext) -> Option<u64> {
    ctx.paths
        .read_trimmed("/sys/class/powercap/intel-rapl:0/energy_uj")
        .and_then(|value| value.parse::<u64>().ok())
}

pub struct PowerBenchModule {
    meta: ModuleMeta,
}

impl PowerBenchModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "bench_power",
                "Power draw",
                "Samples RAPL energy counters (or the battery discharge rate) to report \
                 average watts.",
                Category::Benchmarks,
                RiskLevel::Safe,
            )
            .explain(
                "Two numbers matter for battery life: idle watts and load watts. RAPL gives \
                 the CPU package energy directly, which makes a power optimization \
                 measurable instead of a feeling.",
            ),
        }
    }
}

impl Default for PowerBenchModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for PowerBenchModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let available = rapl_microjoules(ctx).is_some() || ctx.hardware.battery.is_some();
        let mut result = ScanResult::new(if available { 100 } else { 70 });
        result
            .details
            .insert("RAPL".into(), rapl_microjoules(ctx).is_some().to_string());
        if let Some(battery) = &ctx.hardware.battery {
            result.details.insert(
                "battery".into(),
                format!("{} % ({})", battery.capacity_percent, battery.status),
            );
        }
        if let Some(report) = BenchmarkReport::latest(&ctx.paths, BenchmarkKind::Power) {
            for measurement in &report.measurements {
                result.details.insert(
                    measurement.name.clone(),
                    format!("{:.2} {}", measurement.value, measurement.unit),
                );
            }
        } else {
            result.findings.push(crate::modules::traits::Finding::info(
                "no power measurement yet",
                "Run the benchmark on battery to get a baseline.",
                "never",
                "one sample per state".to_string(),
            ));
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if dry_run {
            result
                .messages
                .push("would sample RAPL for 3 seconds".into());
            return Ok(result);
        }
        let Some(first) = rapl_microjoules(ctx) else {
            return Ok(result.with_message(
                "RAPL is not exposed on this CPU — power draw cannot be measured",
            ));
        };
        tokio::time::sleep(Duration::from_secs(3)).await;
        let Some(second) = rapl_microjoules(ctx) else {
            return Ok(result.with_message("RAPL counter disappeared"));
        };
        let joules = (second.saturating_sub(first)) as f64 / 1_000_000.0;
        let watts = joules / 3.0;

        let report = BenchmarkReport::new(BenchmarkKind::Power, "idle")
            .with(Measurement::latency("power.cpu_package", watts, "W"));
        let path = report.save(&ctx.paths, false)?;
        result
            .messages
            .push(format!("CPU package drew {watts:.2} W over 3 s"));
        result.changes.push(AppliedChange::new(
            ChangeKind::Command,
            "power",
            format!("saved to {path}"),
        ));
        Ok(result)
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(PowerBenchModule::new())]
}
