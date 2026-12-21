//! `rootkit` — rkhunter / chkrootkit integration.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::helpers::ModuleMeta;
use crate::modules::traits::{
    ApplyResult, Category, Finding, Module, RiskLevel, ScanResult,
};
use crate::SystemContext;

pub const RKHUNTER_LOG: &str = "/var/log/rkhunter.log";

pub struct RootkitModule {
    meta: ModuleMeta,
}

impl RootkitModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "rootkit",
                "Rootkit scan",
                "Runs rkhunter and reports the warnings from its last run.",
                Category::Security,
                RiskLevel::Low,
            )
            .explain(
                "Rootkit scanners compare the system against known signatures and check \
                 file integrity. They produce false positives, so TuxForge reports \
                 warnings instead of acting on them.",
            ),
        }
    }
}

impl Default for RootkitModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for RootkitModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let installed = ctx.executor.program_exists("rkhunter");
        let mut result = ScanResult::new(0);
        result
            .details
            .insert("rkhunter".into(), installed.to_string());

        let log = ctx.paths.read(RKHUNTER_LOG).unwrap_or_default();
        let warnings: Vec<&str> = log
            .lines()
            .filter(|line| line.contains("[ Warning ]"))
            .take(10)
            .collect();
        result
            .details
            .insert("warnings".into(), warnings.len().to_string());

        if !installed {
            result.findings.push(Finding::info(
                "rkhunter is not installed",
                "No rootkit scanner is available.",
                "absent",
                "rkhunter installed",
            ));
            result.score = 40;
        } else if warnings.is_empty() {
            result.score = 100;
        } else {
            result.score = 50;
            for warning in &warnings {
                result.findings.push(Finding::warning(
                    "rkhunter warning",
                    warning.trim().to_string(),
                    "warning",
                    "clean",
                ));
            }
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if !ctx.executor.program_exists("rkhunter") {
            let packages = ctx.package_manager.resolve("rkhunter");
            if dry_run {
                result
                    .messages
                    .push(ctx.package_manager.install_preview(&packages));
                return Ok(result);
            }
            ctx.package_manager.install(&packages).await?;
            result.changes.push(crate::modules::traits::AppliedChange::new(
                crate::modules::traits::ChangeKind::Package,
                packages.join(" "),
                "installed rkhunter",
            ));
        }
        if dry_run {
            result.messages.push("would run: rkhunter --check --sk".into());
            return Ok(result);
        }
        let output = ctx
            .run(
                self.meta.id,
                Command::new("rkhunter")
                    .arg("--check")
                    .arg("--sk")
                    .arg("--nocolors")
                    .sudo(true)
                    .describe("rkhunter --check")
                    .timeout_secs(900),
            )
            .await?;
        let warnings = output
            .stdout
            .lines()
            .filter(|line| line.contains("Warning"))
            .count();
        result
            .messages
            .push(format!("rkhunter finished with {warnings} warning(s)"));
        result.changes.push(crate::modules::traits::AppliedChange::new(
            crate::modules::traits::ChangeKind::Command,
            "rkhunter --check",
            "rootkit scan completed",
        ));
        Ok(result)
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(RootkitModule::new())]
}
