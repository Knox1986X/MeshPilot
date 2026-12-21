//! `scheduler` — periodic maintenance through systemd timers.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Module, ModuleMeta, RiskLevel, ScanResult,
};
use crate::SystemContext;

pub const TIMER: &str = "/etc/systemd/system/tuxforge-maintenance.timer";
pub const SERVICE: &str = "/etc/systemd/system/tuxforge-maintenance.service";

pub struct SchedulerModule {
    meta: ModuleMeta,
}

impl SchedulerModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "scheduler",
                "Maintenance schedule",
                "Runs a weekly maintenance pass (scan + cleanup + benchmark) through a \
                 systemd timer.",
                Category::Maintenance,
                RiskLevel::Low,
            )
            .explain(
                "A machine that is cleaned and scored weekly stays fast without anyone \
                 remembering to do it. The timer runs at low priority and only reports; \
                 destructive cleanup is opt-in through the config file.",
            ),
        }
    }

    fn service() -> String {
        managed_header("scheduler", "Weekly maintenance (TuxForge)")
            + "[Unit]\nDescription=TuxForge weekly maintenance\nAfter=network-online.target\n\n\
               [Service]\nType=oneshot\nNice=19\nIOSchedulingClass=idle\n\
               ExecStart=/usr/bin/tuxforge scan --json --quiet\n\
               ExecStart=/usr/bin/tuxforge benchmark --save --quiet\n"
    }

    fn timer() -> String {
        managed_header("scheduler", "Weekly maintenance timer (TuxForge)")
            + "[Unit]\nDescription=Run TuxForge maintenance weekly\n\n\
               [Timer]\nOnCalendar=weekly\nRandomizedDelaySec=2h\nPersistent=true\n\n\
               [Install]\nWantedBy=timers.target\n"
    }
}

impl Default for SchedulerModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for SchedulerModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let enabled = ctx
            .unit_enabled("tuxforge-maintenance.timer")
            .await
            .unwrap_or(false);
        let mut result = ScanResult::new(if enabled { 100 } else { 0 });
        result
            .details
            .insert("timer".into(), enabled.to_string());
        if !enabled {
            result.findings.push(crate::modules::traits::Finding::info(
                "no maintenance timer",
                "Nothing runs automatically — TuxForge only acts when you start it.",
                "none",
                "tuxforge-maintenance.timer",
            ));
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            "maintenance timer",
            &[TIMER.to_string(), SERVICE.to_string()],
        )?;
        ctx.write_file_for(dry_run, self.meta.id, SERVICE, &Self::service())?;
        ctx.write_file_for(dry_run, self.meta.id, TIMER, &Self::timer())?;
        if !dry_run {
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager"))
                .await;
            let _ = ctx
                .run_checked(
                    self.meta.id,
                    ctx.systemctl("enable", "tuxforge-maintenance.timer").arg("--now"),
                )
                .await;
        }
        result.changes.push(AppliedChange::new(
            ChangeKind::Service,
            "tuxforge-maintenance.timer",
            "weekly maintenance scheduled",
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        if !ctx.dry_run {
            let _ = ctx
                .run(
                    self.meta.id,
                    ctx.systemctl("disable", "tuxforge-maintenance.timer").arg("--now"),
                )
                .await;
        }
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(SchedulerModule::new())]
}
