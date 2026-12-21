//! `disk` — I/O scheduler, TRIM and SSD hygiene.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::{managed_header, ratio_score};
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const UDEV_RULE: &str = "/etc/udev/rules.d/60-tuxforge-io-scheduler.rules";

pub struct DiskModule {
    meta: ModuleMeta,
    scheduler: &'static str,
}

impl DiskModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "disk",
                "Disk I/O & TRIM",
                "Sets the right I/O scheduler per device type and enables the weekly \
                 fstrim timer on SSDs.",
                Category::Storage,
                RiskLevel::Low,
            )
            .explain(
                "NVMe and modern SSDs work best with 'none' (no queue reordering), \
                 SATA SSDs with mq-deadline and spinning disks with bfq so the desktop \
                 stays responsive during big copies. SSDs also need TRIM; the timer is \
                 safer than mounting with 'discard'.",
            ),
            scheduler: "none",
        }
    }

    pub fn with_scheduler(mut self, scheduler: &'static str) -> Self {
        self.scheduler = scheduler;
        self
    }

    fn rule_contents(&self) -> String {
        let mut out = managed_header("disk", "I/O scheduler per device class (TuxForge)");
        out.push_str(&format!(
            "# NVMe / SSD\nACTION==\"add|change\", KERNEL==\"nvme*\", ATTR{{queue/scheduler}}=\"{}\"\n",
            if self.scheduler == "none" { "none" } else { self.scheduler }
        ));
        out.push_str("# SATA/eMMC SSD\nACTION==\"add|change\", KERNEL==\"sd*\", ATTR{queue/rotational}==\"0\", ATTR{queue/scheduler}=\"mq-deadline\"\n");
        out.push_str("# Spinning disks: keep the desktop responsive\nACTION==\"add|change\", KERNEL==\"sd*\", ATTR{queue/rotational}==\"1\", ATTR{queue/scheduler}=\"bfq\"\n");
        out
    }
}

impl Default for DiskModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for DiskModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let mut result = ScanResult::new(0);
        let mut checks = 0usize;
        let mut good = 0usize;

        for disk in &ctx.hardware.disks {
            checks += 1;
            let current = disk.scheduler.clone().unwrap_or_default();
            // sysfs prints the whole list with the active one in brackets.
            let active = current
                .split_whitespace()
                .find(|entry| entry.starts_with('['))
                .map(|entry| entry.trim_matches(|c| c == '[' || c == ']').to_string())
                .unwrap_or_else(|| current.clone());
            let expected = if disk.rotational { "bfq" } else { self.scheduler };
            result.details.insert(
                format!("{} ({})", disk.name, disk.kind()),
                format!("{active} / {} GB", disk.size_bytes / 1_000_000_000),
            );
            if active.is_empty() || active == expected {
                good += 1;
            } else {
                result.findings.push(Finding::info(
                    format!("{} uses the '{}' scheduler", disk.name, active),
                    format!("A {} device performs best with '{}'.", disk.kind(), expected),
                    active,
                    expected.to_string(),
                ));
            }
        }

        let ssd = ctx.hardware.disks.iter().find(|disk| disk.is_ssd());
        let trim_enabled = ctx.unit_enabled("fstrim.timer").await.unwrap_or(false)
            || ctx
                .paths
                .read("/etc/fstab")
                .map(|fstab| fstab.contains("discard"))
                .unwrap_or(false);
        if ssd.is_some() {
            checks += 1;
            if trim_enabled {
                good += 1;
            } else {
                result.findings.push(Finding::critical(
                    "SSD TRIM is not enabled",
                    "Without periodic TRIM an SSD slows down as free blocks pile up.",
                    "disabled",
                    "fstrim.timer enabled",
                ));
            }
            result.details.insert("trim".into(), trim_enabled.to_string());
        }

        result.score = ratio_score(good, checks);
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let mut paths = vec![UDEV_RULE.to_string()];
        if ctx.hardware.has_ssd() {
            paths.push("/etc/fstab".to_string());
        }
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "disk I/O scheduler", &paths)?;

        ctx.write_file_for(dry_run, self.meta.id, UDEV_RULE, &self.rule_contents())?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            UDEV_RULE,
            "I/O scheduler rules for NVMe / SSD / HDD",
        ));

        if !dry_run && ctx.executor.program_exists("udevadm") {
            let _ = ctx
                .run_checked(
                    self.meta.id,
                    crate::executor::Command::new("udevadm")
                        .arg("control")
                        .arg("--reload")
                        .sudo(true),
                )
                .await;
        }

        if ctx.hardware.has_ssd() {
            if !dry_run && ctx.executor.program_exists("systemctl") {
                let _ = ctx
                    .run_checked(self.meta.id, ctx.systemctl("enable", "fstrim.timer").arg("--now"))
                    .await;
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::Service,
                "fstrim.timer",
                "weekly TRIM enabled for the SSD",
            ));
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if !ctx.dry_run && ctx.executor.program_exists("udevadm") {
            let _ = ctx
                .run(
                    self.meta.id,
                    crate::executor::Command::new("udevadm")
                        .arg("control")
                        .arg("--reload")
                        .sudo(true),
                )
                .await;
        }
        Ok(())
    }
}

pub fn module() -> DiskModule {
    DiskModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
