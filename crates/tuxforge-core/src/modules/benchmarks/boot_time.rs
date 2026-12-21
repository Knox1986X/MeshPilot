//! `boot_time` — track boot time over weeks.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::benchmarks::{BenchmarkKind, BenchmarkReport, Measurement};
use crate::modules::traits::{ChangeKind, 
    AppliedChange, ApplyResult, Category, Module, ModuleMeta, RiskLevel, ScanResult,
};
use crate::SystemContext;

pub struct BootTimeModule {
    meta: ModuleMeta,
}

impl BootTimeModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "boot_time",
                "Boot time tracking",
                "Records how long the last boot took and keeps a history so a slow-down is \
                 visible immediately.",
                Category::Benchmarks,
                RiskLevel::Safe,
            )
            .explain(
                "Boot time drifts: a new service here, a firmware update there. Recording it \
                 weekly turns 'my machine got slower' into a graph with a start date.",
            ),
        }
    }
}

impl Default for BootTimeModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for BootTimeModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let mut result = ScanResult::new(100);
        let history = BenchmarkReport::history(&ctx.paths, BenchmarkKind::BootTime);
        result
            .details
            .insert("runs stored".into(), history.len().to_string());
        if let Some(latest) = history.first() {
            for measurement in &latest.measurements {
                result.details.insert(
                    measurement.name.clone(),
                    format!("{:.2} {}", measurement.value, measurement.unit),
                );
            }
            result
                .details
                .insert("measured".into(), latest.created_at.clone());
        } else {
            result.findings.push(crate::modules::traits::Finding::info(
                "no boot measurement yet",
                "Run the benchmark to start tracking.",
                "never",
                "one measurement per week".to_string(),
            ));
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if dry_run || !ctx.executor.program_exists("systemd-analyze") {
            result
                .messages
                .push("would run: systemd-analyze --no-pager".into());
            return Ok(result);
        }
        let output = ctx
            .run(
                self.meta.id,
                Command::new("systemd-analyze")
                    .arg("--no-pager")
                    .describe("systemd-analyze")
                    .timeout_secs(30),
            )
            .await?;
        let Some(seconds) = crate::modules::performance::boot::BootModule::parse_total(&output.stdout)
        else {
            return Ok(result.with_message("could not parse systemd-analyze output"));
        };
        let report = BenchmarkReport::new(BenchmarkKind::BootTime, "boot")
            .machine(ctx.distro.kernel.clone())
            .with(Measurement::latency("boot.total", seconds, "s"));
        let path = report.save(&ctx.paths, false)?;
        result.messages.push(format!("boot took {seconds:.2} s"));
        result.changes.push(AppliedChange::new(
            ChangeKind::Command,
            "boot time",
            format!("saved to {path}"),
        ));
        Ok(result)
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(BootTimeModule::new())]
}
