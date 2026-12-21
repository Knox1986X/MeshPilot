//! `cpu` — CPU frequency governor and energy-performance preference.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::{managed_header, ratio_score};
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const UNIT_PATH: &str = "/etc/systemd/system/tuxforge-cpu-governor.service";

/// Governors available on this machine, read from sysfs.
pub fn available_governors(ctx: &SystemContext) -> Vec<String> {
    ctx.paths
        .read_trimmed("/sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors")
        .map(|line| line.split_whitespace().map(|word| word.to_string()).collect())
        .unwrap_or_default()
}

pub struct CpuModule {
    meta: ModuleMeta,
    governor: String,
}

impl CpuModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "cpu",
                "CPU governor",
                "Selects the frequency governor that matches the machine: \
                 schedutil/ondemand for desktops and laptops, performance for gaming.",
                Category::Performance,
                RiskLevel::Low,
            )
            .explain(
                "The governor decides how quickly the CPU ramps up. 'powersave' on \
                 an old kernel means 'always minimum frequency', which feels sluggish; \
                 'performance' pins the maximum clock and drains laptops. TuxForge \
                 picks per machine and persists the choice with a tiny oneshot unit.",
            ),
            governor: String::new(),
        }
    }

    pub fn with_governor(mut self, governor: impl Into<String>) -> Self {
        self.governor = governor.into();
        self
    }

    /// The governor we would choose if the profile does not specify one.
    pub fn recommended(ctx: &SystemContext) -> String {
        let available = available_governors(ctx);
        let laptop = ctx.hardware.machine.is_laptop;
        let preferred: &[&str] = if laptop {
            &["schedutil", "ondemand", "conservative", "powersave"]
        } else {
            &["schedutil", "performance", "ondemand"]
        };
        preferred
            .iter()
            .find(|gov| available.is_empty() || available.iter().any(|a| a == *gov))
            .map(|gov| (*gov).to_string())
            .unwrap_or_else(|| "schedutil".to_string())
    }

    fn target(&self, ctx: &SystemContext) -> String {
        if !self.governor.is_empty() {
            return self.governor.clone();
        }
        Self::recommended(ctx)
    }

    fn unit_contents(governor: &str, epp: Option<&str>) -> String {
        let mut out = managed_header("cpu", "CPU governor (TuxForge)");
        out.push_str("[Unit]\nDescription=TuxForge CPU governor\nAfter=multi-user.target\n\n");
        out.push_str("[Service]\nType=oneshot\nRemainAfterExit=yes\n");
        out.push_str(&format!(
            "ExecStart=/bin/sh -c 'for f in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do echo {governor} > \"$f\"; done'\n"
        ));
        if let Some(epp) = epp {
            out.push_str(&format!(
                "ExecStart=/bin/sh -c 'for f in /sys/devices/system/cpu/cpu*/cpufreq/energy_performance_preference; do echo {epp} > \"$f\" 2>/dev/null || true; done'\n"
            ));
        }
        out.push_str("\n[Install]\nWantedBy=multi-user.target\n");
        out
    }

    fn cpu_nodes(ctx: &SystemContext) -> Vec<String> {
        ctx.paths
            .list("/sys/devices/system/cpu")
            .into_iter()
            .filter(|path| {
                path.rsplit('/')
                    .next()
                    .map(|name| {
                        name.strip_prefix("cpu")
                            .map(|n| n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty())
                            .unwrap_or(false)
                    })
                    .unwrap_or(false)
            })
            .collect()
    }
}

impl Default for CpuModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for CpuModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let current = ctx
            .hardware
            .cpu
            .governor
            .clone()
            .or_else(|| {
                ctx.paths
                    .read_trimmed("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
            })
            .unwrap_or_else(|| "unknown".into());
        let target = self.target(ctx);
        let available = available_governors(ctx);
        let driver = ctx.hardware.cpu.driver.clone().unwrap_or_else(|| "unknown".into());
        let epp = ctx
            .paths
            .read_trimmed("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference")
            .unwrap_or_default();

        let mut result = ScanResult::new(0);
        result.details.insert("governor".into(), current.clone());
        result.details.insert("recommended".into(), target.clone());
        result.details.insert("cpufreq driver".into(), driver);
        result.details.insert("available".into(), available.join(" "));
        if !epp.is_empty() {
            result.details.insert("energy preference".into(), epp);
        }

        if current != target {
            let severity = if current == "powersave" {
                crate::modules::traits::Severity::Warning
            } else {
                crate::modules::traits::Severity::Info
            };
            result.findings.push(Finding::new(
                severity,
                format!("governor is '{current}'"),
                "The selected governor does not match the machine profile.",
                current.clone(),
                target.clone(),
            ));
        }
        result.score = if current == target { 100 } else { ratio_score(1, 2) };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let governor = self.target(ctx);
        let epp = ctx
            .paths
            .read_trimmed("/sys/devices/system/cpu/cpu0/cpufreq/energy_performance_preference")
            .map(|_| {
                if ctx.hardware.machine.is_laptop {
                    "balance_power"
                } else {
                    "balance_performance"
                }
            });

        let mut backup_paths = vec![UNIT_PATH.to_string()];
        let nodes = Self::cpu_nodes(ctx);
        for node in &nodes {
            backup_paths.push(format!("{node}/cpufreq/scaling_governor"));
        }
        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            "CPU governor",
            &backup_paths,
        )?;

        // 1. Apply immediately through sysfs (the fixture root makes this testable).
        let mut applied_now = 0usize;
        for node in &nodes {
            let path = format!("{node}/cpufreq/scaling_governor");
            if ctx.paths.exists(&path) {
                if !dry_run {
                    if let Err(err) = ctx.paths.write(&path, &format!("{governor}\n")) {
                        tracing::warn!(
                            target: "tuxforge::apply",
                            "could not write {path}: {err}"
                        );
                        continue;
                    }
                }
                applied_now += 1;
            }
        }

        // 2. Persist across reboots.
        let unit = Self::unit_contents(&governor, epp.as_deref());
        ctx.write_file_for(dry_run, self.meta.id, UNIT_PATH, &unit)?;
        if !dry_run && ctx.executor.program_exists("systemctl") {
            let _ = ctx.run_checked(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager")).await;
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("enable", "tuxforge-cpu-governor.service").arg("--now"))
                .await;
        }

        result.changes.push(AppliedChange::new(
            ChangeKind::Sysctl,
            "cpufreq/scaling_governor",
            format!("governor set to {governor} on {applied_now} CPU(s)"),
        ));
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            UNIT_PATH,
            "persisted the governor with a oneshot systemd unit",
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if !ctx.dry_run && ctx.executor.program_exists("systemctl") {
            let _ = ctx
                .run(
                    self.meta.id,
                    ctx.systemctl("disable", "tuxforge-cpu-governor.service").arg("--now"),
                )
                .await;
            let _ = ctx
                .run(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager"))
                .await;
        }
        Ok(())
    }
}

pub fn module() -> CpuModule {
    CpuModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
