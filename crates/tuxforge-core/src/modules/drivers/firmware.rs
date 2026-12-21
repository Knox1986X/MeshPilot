//! `firmware` — fwupd based firmware updates (BIOS, SSD, docks, dbx).

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::drivers::DriverManager;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Suggestion,
};
use crate::SystemContext;

pub struct FirmwareModule {
    meta: ModuleMeta,
}

impl FirmwareModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "firmware",
                "Firmware updates",
                "Uses fwupd to find firmware updates for the mainboard, SSD, dock and \
                 the UEFI revocation list.",
                Category::Drivers,
                RiskLevel::Medium,
            )
            .explain(
                "Firmware carries security fixes too (the UEFI dbx list, SSD firmware, \
                 dock firmware). fwupd knows how to update them from the vendor's own \
                 catalog, and TuxForge only *installs* what fwupd reports — no \
                 third-party binaries.",
            ),
        }
    }
}

impl Default for FirmwareModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for FirmwareModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let fwupd = ctx.executor.program_exists("fwupdmgr");
        let mut result = ScanResult::new(0);
        result.details.insert("fwupd".into(), fwupd.to_string());
        if !fwupd {
            result.findings.push(Finding::info(
                "fwupd is not installed",
                "Firmware updates are unavailable without fwupd.",
                "absent",
                "fwupd installed",
            ));
            result.recompute_status();
            return Ok(result);
        }

        let updates = DriverManager::new().update_firmware(ctx).await?;
        result
            .details
            .insert("pending".into(), updates.len().to_string());
        for update in &updates {
            result.findings.push(Finding::warning(
                format!("{} has a firmware update", update.device),
                format!(
                    "{} → {} (vendor: {}).",
                    update.current_version, update.available_version, update.vendor
                ),
                update.current_version.clone(),
                update.available_version.clone(),
            ));
            result.suggestions.push(
                Suggestion::new(
                    format!("fw-{}", update.device),
                    format!("Update firmware of {}", update.device),
                    "Firmware updates should be applied while plugged in.",
                )
                .with_command("sudo fwupdmgr update")
                .with_risk(RiskLevel::Medium),
            );
        }
        result.score = if updates.is_empty() { 100 } else { 60 };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if !ctx.executor.program_exists("fwupdmgr") {
            let packages = ctx.package_manager.resolve("fwupd");
            if dry_run {
                result
                    .messages
                    .push(ctx.package_manager.install_preview(&packages));
                return Ok(result);
            }
            ctx.package_manager.install(&packages).await?;
            result.changes.push(AppliedChange::new(
                ChangeKind::Package,
                packages.join(" "),
                "installed fwupd",
            ));
        }

        if dry_run {
            result
                .messages
                .push("would run: fwupdmgr refresh --force && fwupdmgr update -y".into());
            return Ok(result);
        }

        let _ = ctx
            .run(
                self.meta.id,
                Command::new("fwupdmgr")
                    .arg("refresh")
                    .arg("--force")
                    .sudo(true)
                    .describe("fwupdmgr refresh")
                    .timeout_secs(180),
            )
            .await;
        let output = ctx
            .run(
                self.meta.id,
                Command::new("fwupdmgr")
                    .arg("get-updates")
                    .sudo(true)
                    .describe("fwupdmgr get-updates")
                    .timeout_secs(180),
            )
            .await?;
        result.messages.push(output.stdout.trim().to_string());
        result.messages.push(
            "install the listed updates with `sudo fwupdmgr update` — TuxForge does not \
             flash firmware unattended"
                .into(),
        );
        if !output.stdout.is_empty() {
            result.changes.push(AppliedChange::new(
                ChangeKind::Command,
                "fwupdmgr get-updates",
                "firmware catalog refreshed",
            ));
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        if !ctx.dry_run {
            let _ = ctx
                .run(
                    self.meta.id,
                    Command::new("fwupdmgr")
                        .arg("clear-results")
                        .sudo(true)
                        .describe("fwupdmgr clear-results"),
                )
                .await;
        }
        Ok(())
    }
}

pub fn module() -> FirmwareModule {
    FirmwareModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
