//! `app_launch` — time how long a cold process spawn takes.

use std::time::Instant;

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::benchmarks::{BenchmarkKind, BenchmarkReport, Measurement};
use crate::modules::traits::{ChangeKind, 
    AppliedChange, ApplyResult, Category, Module, ModuleMeta, RiskLevel, ScanResult,
};
use crate::SystemContext;

/// Applications we time. They are all read-only `--version` calls.
pub const TARGETS: &[(&str, &[&str])] = &[
    ("bash", &["-c", "true"]),
    ("git", &["--version"]),
    ("python3", &["--version"]),
    ("firefox", &["--version"]),
    ("libreoffice", &["--version"]),
];

pub struct AppLaunchModule {
    meta: ModuleMeta,
}

impl AppLaunchModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "app_launch",
                "App launch time",
                "Measures how long the first process spawn of common applications takes.",
                Category::Benchmarks,
                RiskLevel::Safe,
            )
            .explain(
                "Page cache, preload and CPU frequency all show up here. A first launch of 400 \
                 ms instead of 120 ms usually means the binary is being read from a cold disk.",
            ),
        }
    }
}

impl Default for AppLaunchModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for AppLaunchModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let mut result = ScanResult::new(100);
        let latest = BenchmarkReport::latest(&ctx.paths, BenchmarkKind::AppLaunch);
        match latest {
            Some(report) => {
                for measurement in &report.measurements {
                    result.details.insert(
                        measurement.name.clone(),
                        format!("{:.0} {}", measurement.value, measurement.unit),
                    );
                }
                result
                    .details
                    .insert("measured".into(), report.created_at.clone());
            }
            None => {
                result.findings.push(crate::modules::traits::Finding::info(
                    "no launch measurements",
                    "Run the benchmark while the system is idle.",
                    "never",
                    "a baseline run".to_string(),
                ));
            }
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if dry_run {
            result
                .messages
                .push("would time the configured applications".into());
            return Ok(result);
        }
        let mut report = BenchmarkReport::new(BenchmarkKind::AppLaunch, "launch");
        for (program, args) in TARGETS {
            if !ctx.executor.program_exists(program) {
                continue;
            }
            let started = Instant::now();
            let output = ctx
                .run(
                    self.meta.id,
                    Command::new(*program)
                        .args(args.iter().copied())
                        .describe(format!("{program} --version"))
                        .timeout_secs(30),
                )
                .await;
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            if output.map(|output| output.success()).unwrap_or(false) {
                report = report.with(Measurement::latency(
                    format!("launch.{program}"),
                    elapsed_ms,
                    "ms",
                ));
            }
        }
        if report.measurements.is_empty() {
            return Ok(result.with_message("none of the benchmark applications are installed"));
        }
        let path = report.save(&ctx.paths, false)?;
        for measurement in &report.measurements {
            result
                .messages
                .push(format!("{}: {:.0} ms", measurement.name, measurement.value));
        }
        result.changes.push(AppliedChange::new(
            ChangeKind::Command,
            "app launch",
            format!("saved to {path}"),
        ));
        Ok(result)
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(AppLaunchModule::new())]
}
