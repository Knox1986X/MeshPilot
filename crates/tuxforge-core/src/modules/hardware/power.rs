//! `power` — TLP / auto-cpufreq and battery charge thresholds.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::{managed_header, PackageSetModule};
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const TLP_CONF: &str = "/etc/tlp.d/99-tuxforge.conf";

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "tlp",
            "TLP packages",
            "TLP with a battery-first profile: charge threshold, Wi-Fi power saving and \
             USB autosuspend.",
            Category::Power,
            RiskLevel::Medium,
        )
        .explain(
            "TLP applies vendor power profiles without a desktop daemon fighting it. On a \
             ThinkPad or Framework, limiting the charge to 80 % roughly doubles the battery's \
             service life.",
        ),
        &["tlp", "tlp_rdw", "thermald"],
    )
}

pub fn tlp_conf(ctx: &SystemContext) -> String {
    let threshold = if ctx.hardware.machine.is_laptop { 80 } else { 100 };
    managed_header("power", "TLP configuration (TuxForge)")
        + &format!(
            "TLP_ENABLE=1\nTLP_DEFAULT_MODE=BAT\n\n\
             # Stop charging at {threshold} % to slow down wear.\n\
             START_CHARGE_THRESH_BAT0=75\nSTOP_CHARGE_THRESH_BAT0={threshold}\n\n\
             # Runtime power management for PCIe devices.\n\
             RUNTIME_PM_ON_BAT=auto\n\
             # Wi-Fi: power saving on battery, off on AC.\n\
             WIFI_PWR_ON_BAT=on\nWIFI_PWR_ON_AC=off\n\
             # Disable the card reader and Bluetooth on battery if unused.\n\
             DEVICES_TO_DISABLE_ON_BAT_NOT_IN_USE=\"bluetooth\"\n"
        )
}

pub struct PowerModule {
    meta: ModuleMeta,
}

impl PowerModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "power",
                "Charge threshold",
                "Checks whether the battery charge limit and TLP are active.",
                Category::Power,
                RiskLevel::Low,
            )
            .explain(
                "Lithium batteries age fastest at 100 % state of charge. Firmware-level \
                 thresholds are the only reliable way to stop that; TLP sets them.",
            ),
        }
    }
}

impl Default for PowerModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for PowerModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let Some(battery) = ctx.hardware.battery.clone() else {
            return Ok(ScanResult::unsupported("no battery — desktop machine"));
        };
        let tlp_active = ctx.unit_active("tlp").await.unwrap_or(false);
        let threshold = battery.charge_threshold;
        let mut result = ScanResult::new(0);
        result
            .details
            .insert("battery".into(), format!("{} %", battery.capacity_percent));
        result.details.insert("status".into(), battery.status.clone());
        result.details.insert("tlp".into(), tlp_active.to_string());
        result.details.insert(
            "charge threshold".into(),
            threshold
                .map(|value| format!("{value} %"))
                .unwrap_or_else(|| "not exposed".into()),
        );

        if !tlp_active {
            result.findings.push(Finding::warning(
                "TLP is not running",
                "No power management daemon is tuning the battery on this machine.",
                "inactive",
                "tlp active",
            ));
        }
        match threshold {
            Some(value) if value > 85 => result.findings.push(Finding::warning(
                format!("charge limit is {value} %"),
                "Charging to 100 % all the time ages the battery faster.",
                format!("{value} %"),
                "80 %".to_string(),
            )),
            None => result.findings.push(Finding::info(
                "charge threshold is not exposed",
                "This firmware does not report a charge limit; TLP may still be able to \
                 set one.",
                "unknown",
                "80 %".to_string(),
            )),
            _ => {}
        }

        let mut score = 30;
        if tlp_active {
            score += 45;
        }
        if threshold.map(|value| value <= 85).unwrap_or(false) {
            score += 25;
        }
        result.score = score;
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if ctx.hardware.battery.is_none() {
            return Ok(result.with_message("no battery — nothing to tune"));
        }
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "TLP configuration", &[TLP_CONF.to_string()])?;
        ctx.write_file_for(dry_run, self.meta.id, TLP_CONF, &tlp_conf(ctx))?;

        if !dry_run && !ctx.executor.program_exists("tlp") {
            let packages = ctx.package_manager.resolve("tlp");
            let _ = ctx.package_manager.install(&packages).await;
            if let Some(id) = &result.backup_id {
                ctx.backups.note_packages(id, &packages)?;
            }
        }
        if !dry_run {
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("enable", "tlp").arg("--now"))
                .await;
        }
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            TLP_CONF,
            "charge threshold 80 %, Wi-Fi power saving on battery",
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if !ctx.dry_run {
            let _ = ctx
                .run(self.meta.id, ctx.systemctl("restart", "tlp"))
                .await;
        }
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(PowerModule::new())]
}
