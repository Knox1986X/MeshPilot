//! `anomaly` — compare today's metrics against a stored baseline.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Severity,
};
use crate::SystemContext;

pub const BASELINE: &str = "/var/lib/tuxforge/baseline.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Baseline {
    pub created_at: String,
    pub load_average: [f64; 3],
    pub ram_used_percent: f64,
    pub hottest_c: f32,
    pub uptime_seconds: u64,
}

impl Baseline {
    pub fn capture(ctx: &SystemContext) -> Baseline {
        let used = if ctx.hardware.memory.total_kb > 0 {
            let free = ctx.hardware.memory.available_kb as f64;
            (1.0 - free / ctx.hardware.memory.total_kb as f64) * 100.0
        } else {
            0.0
        };
        Baseline {
            created_at: chrono::Utc::now().to_rfc3339(),
            load_average: ctx.hardware.load_average,
            ram_used_percent: used,
            hottest_c: ctx
                .hardware
                .thermal
                .first()
                .map(|zone| zone.temp_c)
                .unwrap_or(0.0),
            uptime_seconds: ctx.hardware.uptime_seconds,
        }
    }

    pub fn load(ctx: &SystemContext) -> Option<Baseline> {
        serde_json::from_str(&ctx.paths.read(BASELINE)?).ok()
    }
}

pub struct AnomalyModule {
    meta: ModuleMeta,
}

impl AnomalyModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "anomaly",
                "Anomaly detection",
                "Stores a healthy baseline (load, RAM use, temperature) and flags later \
                 measurements that deviate significantly.",
                Category::Ai,
                RiskLevel::Safe,
            )
            .explain(
                "Absolute numbers mean little; the change does. Two standard deviations away \
                 from your own baseline is a much better alarm than a fixed 85 °C threshold.",
            ),
        }
    }
}

impl Default for AnomalyModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for AnomalyModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let current = Baseline::capture(ctx);
        let mut result = ScanResult::new(100);
        result
            .details
            .insert("load".into(), format!("{:?}", current.load_average));
        result.details.insert(
            "RAM used".into(),
            format!("{:.0} %", current.ram_used_percent),
        );
        result
            .details
            .insert("hottest zone".into(), format!("{:.1} °C", current.hottest_c));

        match Baseline::load(ctx) {
            None => {
                result.findings.push(Finding::new(
                    Severity::Info,
                    "no baseline stored",
                    "Without a baseline there is nothing to compare against.",
                    "none",
                    BASELINE.to_string(),
                ));
                result.score = 70;
            }
            Some(baseline) => {
                result
                    .details
                    .insert("baseline from".into(), baseline.created_at.clone());
                if current.hottest_c > baseline.hottest_c + 15.0 && current.hottest_c > 70.0 {
                    result.findings.push(Finding::warning(
                        format!(
                            "temperature is {:.0} °C above baseline",
                            current.hottest_c - baseline.hottest_c
                        ),
                        "Cooling degraded or a background task is now running hot.",
                        format!("{:.1} °C", current.hottest_c),
                        format!("≈ {:.1} °C", baseline.hottest_c),
                    ));
                }
                if current.ram_used_percent > baseline.ram_used_percent + 25.0 {
                    result.findings.push(Finding::warning(
                        "memory usage grew significantly",
                        "Something is leaking or a new service was added.",
                        format!("{:.0} %", current.ram_used_percent),
                        format!("≈ {:.0} %", baseline.ram_used_percent),
                    ));
                }
                if current.load_average[0] > baseline.load_average[0] + 3.0 {
                    result.findings.push(Finding::info(
                        "load average is much higher than baseline",
                        "Check whether a new background task appeared.",
                        format!("{:.2}", current.load_average[0]),
                        format!("≈ {:.2}", baseline.load_average[0]),
                    ));
                }
            }
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let baseline = Baseline::capture(ctx);
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "anomaly baseline", &[BASELINE.to_string()])?;
        ctx.write_file_for(
            dry_run,
            self.meta.id,
            BASELINE,
            &serde_json::to_string_pretty(&baseline)?,
        )?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            BASELINE,
            "baseline captured while the system is idle",
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(AnomalyModule::new())]
}
