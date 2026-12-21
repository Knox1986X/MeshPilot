//! `cloud` — rclone for Google Drive / OneDrive / S3.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::PackageSetModule;
use crate::modules::traits::{
    ApplyResult, Category, Finding, Module, ModuleMeta, RiskLevel, ScanResult, Suggestion,
};
use crate::SystemContext;

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "cloud",
            "Cloud storage",
            "rclone — one binary for Google Drive, OneDrive, S3, Nextcloud and 70 other \
             providers, with a mount option.",
            Category::Integrations,
            RiskLevel::Low,
        )
        .explain(
            "rclone keeps every provider behind one CLI and can mount a remote as a normal \
             directory with `rclone mount`. TuxForge installs it and never touches your \
             credentials — `rclone config` stores them encrypted in your home.",
        ),
        &["rclone"],
    )
}

pub struct CloudProbe {
    meta: ModuleMeta,
}

impl CloudProbe {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "cloud_remotes",
                "Configured remotes",
                "Lists the rclone remotes you already configured.",
                Category::Integrations,
                RiskLevel::Safe,
            )
            .read_only(),
        }
    }
}

impl Default for CloudProbe {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for CloudProbe {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let config = std::env::var("HOME")
            .ok()
            .map(|home| format!("{home}/.config/rclone/rclone.conf"))
            .and_then(|path| ctx.paths.read(&path))
            .unwrap_or_default();
        let remotes: Vec<&str> = config
            .lines()
            .filter_map(|line| line.strip_prefix('['))
            .filter_map(|line| line.strip_suffix(']'))
            .collect();

        let mut result = ScanResult::new(if remotes.is_empty() { 70 } else { 100 });
        result
            .details
            .insert("remotes".into(), remotes.join(", "));
        if remotes.is_empty() {
            result.findings.push(Finding::info(
                "no cloud remotes configured",
                "Run `rclone config` to add Google Drive, OneDrive or S3.",
                "none",
                "at least one remote".to_string(),
            ));
            result.suggestions.push(
                Suggestion::new(
                    "rclone-config",
                    "Configure a remote",
                    "Interactive wizard; credentials stay in your home directory.",
                )
                .with_command("rclone config"),
            );
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, _ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        Ok(ApplyResult::new(dry_run).with_message("run `rclone config` to add a remote"))
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(CloudProbe::new())]
}
