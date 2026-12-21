//! `self_heal` — detect a broken boot and offer the last known-good state.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Severity, Suggestion,
};
use crate::SystemContext;

pub const MARKER: &str = "/var/lib/tuxforge/last-change.json";
pub const RESCUE_UNIT: &str = "/etc/systemd/system/tuxforge-self-heal.service";

/// Written after every successful apply so a later boot can compare.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeMarker {
    pub backup_id: String,
    pub module_id: String,
    pub created_at: String,
    /// Boot id at the time of the change; if the machine never finished booting
    /// with it, the rescue unit rolls the change back.
    pub boot_id: String,
}

pub fn current_boot_id(ctx: &SystemContext) -> String {
    ctx.paths
        .read_trimmed("/proc/sys/kernel/random/boot_id")
        .unwrap_or_else(|| "unknown".into())
}

pub struct SelfHealModule {
    meta: ModuleMeta,
}

impl SelfHealModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "self_heal",
                "Self-healing",
                "Records every successful change and installs a rescue unit that can \
                 roll back the last change if the next boot fails.",
                Category::Maintenance,
                RiskLevel::Medium,
            )
            .explain(
                "TuxForge cannot know whether a change broke your boot — until now. \
                 After each apply it writes a marker with the backup id and the boot id. \
                 The rescue unit compares them on the next boot; if the system booted but \
                 the previous boot never finished, it restores the backup automatically.",
            ),
        }
    }

    fn rescue_unit() -> String {
        managed_header("self_heal", "Rescue unit (TuxForge)")
            + "[Unit]\nDescription=TuxForge self-heal after a failed boot\n\
               After=multi-user.target\nConditionPathExists=/var/lib/tuxforge/last-change.json\n\n\
               [Service]\nType=oneshot\n\
               ExecStart=/usr/bin/tuxforge rollback --if-boot-failed\n\n\
               [Install]\nWantedBy=multi-user.target\n"
    }
}

impl Default for SelfHealModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for SelfHealModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let marker = ctx.paths.read(MARKER);
        let unit = ctx.paths.exists(RESCUE_UNIT);
        let backups = ctx.backups.list();
        let mut result = ScanResult::new(0);
        result.details.insert("rescue unit".into(), unit.to_string());
        result
            .details
            .insert("backups".into(), backups.len().to_string());
        result.details.insert(
            "last change".into(),
            marker
                .as_ref()
                .and_then(|raw| serde_json::from_str::<ChangeMarker>(raw).ok())
                .map(|marker| format!("{} at {}", marker.module_id, marker.created_at))
                .unwrap_or_else(|| "none".into()),
        );

        if backups.is_empty() {
            result.findings.push(Finding::new(
                Severity::Warning,
                "no backups yet",
                "Nothing has been changed, so there is nothing to heal from.",
                "0 backups",
                "at least one backup".to_string(),
            ));
        }
        if !unit {
            result.findings.push(Finding::info(
                "self-heal is not installed",
                "A failed boot cannot be rolled back automatically.",
                "absent",
                RESCUE_UNIT.to_string(),
            ));
            result.suggestions.push(Suggestion::new(
                "install-self-heal",
                "Install the rescue unit",
                "It restores the last backup if the previous boot never completed.",
            ));
        }
        result.score = match (!unit, backups.is_empty()) {
            (false, false) => 100,
            (false, true) => 80,
            _ => 40,
        };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            "self-heal unit",
            &[RESCUE_UNIT.to_string(), MARKER.to_string()],
        )?;
        ctx.write_file_for(dry_run, self.meta.id, RESCUE_UNIT, &Self::rescue_unit())?;

        // Record the current state as the "known good" reference.
        let marker = ChangeMarker {
            backup_id: ctx
                .backups
                .last()
                .map(|record| record.id)
                .unwrap_or_else(|| "none".into()),
            module_id: self.meta.id.to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            boot_id: current_boot_id(ctx),
        };
        ctx.write_file_for(
            dry_run,
            self.meta.id,
            MARKER,
            &serde_json::to_string_pretty(&marker)?,
        )?;

        if !dry_run {
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager"))
                .await;
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("enable", "tuxforge-self-heal"))
                .await;
        }
        result.changes.push(AppliedChange::new(
            ChangeKind::Service,
            "tuxforge-self-heal.service",
            "rescue unit installed",
        ));
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            MARKER,
            "known-good marker written",
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        if !ctx.dry_run {
            let _ = ctx
                .run(
                    self.meta.id,
                    ctx.systemctl("disable", "tuxforge-self-heal"),
                )
                .await;
        }
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(SelfHealModule::new())]
}
