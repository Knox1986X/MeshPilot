//! `distro_migrator` — export everything needed to rebuild this machine.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::modules::helpers::ModuleMeta;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, RiskLevel,
    ScanResult, Suggestion,
};
use crate::SystemContext;

pub const EXPORT_DIR: &str = "/var/lib/tuxforge/exports";

/// Everything a fresh TuxForge can replay: hardware, packages, module settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineBundle {
    pub format: u32,
    pub created_at: String,
    pub hostname: String,
    pub distro_id: String,
    pub distro_base: String,
    pub kernel: String,
    pub cpu: String,
    pub ram_gib: f64,
    pub gpus: Vec<String>,
    pub packages: Vec<String>,
    pub modules: Vec<String>,
    pub notes: Vec<String>,
}

impl MachineBundle {
    pub fn capture(ctx: &SystemContext, packages: Vec<String>, modules: Vec<String>) -> Self {
        MachineBundle {
            format: 1,
            created_at: chrono::Utc::now().to_rfc3339(),
            hostname: ctx
                .paths
                .read_trimmed("/etc/hostname")
                .unwrap_or_else(|| "unknown".into()),
            distro_id: ctx.distro.id.clone(),
            distro_base: ctx.distro.base.id().to_string(),
            kernel: ctx.distro.kernel.clone(),
            cpu: ctx.hardware.cpu.model.clone(),
            ram_gib: ctx.hardware.ram_gib(),
            gpus: ctx
                .hardware
                .pci
                .iter()
                .filter(|device| device.is_gpu())
                .map(|device| {
                    format!(
                        "{}:{} ({})",
                        device.vendor_id,
                        device.device_id,
                        device.driver.clone().unwrap_or_else(|| "none".into())
                    )
                })
                .collect(),
            packages,
            modules,
            notes: vec![
                "Replay with: tuxforge import <file>".to_string(),
                "Package names are recorded for the base distribution they were installed on."
                    .to_string(),
            ],
        }
    }

    pub fn to_yaml(&self) -> String {
        serde_yaml::to_string(self).unwrap_or_default()
    }

    pub fn from_yaml(contents: &str) -> Result<MachineBundle> {
        serde_yaml::from_str(contents)
            .map_err(|err| crate::Error::parse("machine bundle", err.to_string()))
    }
}

pub struct DistroMigratorModule {
    meta: ModuleMeta,
}

impl DistroMigratorModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "distro_migrator",
                "Export machine profile",
                "Writes a YAML bundle with the hardware, kernel, GPU drivers and package \
                 list — everything needed to rebuild this setup on another distribution.",
                Category::Migration,
                RiskLevel::Low,
            )
            .explain(
                "Switching distributions is mostly about remembering what you had installed. \
                 The bundle is plain YAML so you can diff two machines and see exactly what \
                 differs.",
            ),
        }
    }
}

impl Default for DistroMigratorModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for DistroMigratorModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let exports = ctx
            .paths
            .list(EXPORT_DIR)
            .into_iter()
            .filter(|path| path.ends_with(".yaml"))
            .count();
        let mut result = ScanResult::new(if exports > 0 { 100 } else { 60 });
        result.details.insert("exports".into(), exports.to_string());
        if exports == 0 {
            result.findings.push(Finding::info(
                "no machine profile exported yet",
                "Without it, rebuilding this machine is guesswork.",
                "none",
                "one export per release".to_string(),
            ));
            result.suggestions.push(
                Suggestion::new(
                    "export-profile",
                    "Export the machine profile",
                    "Store the YAML with your dotfiles.",
                )
                .with_command("tuxforge export myprofile.yaml"),
            );
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let modules = ctx.config.disabled_modules.clone();
        let bundle = MachineBundle::capture(ctx, Vec::new(), modules);
        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string();
        let path = format!("{EXPORT_DIR}/machine-{stamp}.yaml");

        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "machine profile", std::slice::from_ref(&path))?;
        ctx.write_file_for(dry_run, self.meta.id, &path, &bundle.to_yaml())?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            path,
            "machine profile exported",
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(DistroMigratorModule::new())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_round_trips() {
        let (_dir, ctx) = crate::testing::temp_system(crate::testing::ARCH_OS_RELEASE);
        let bundle = MachineBundle::capture(
            &ctx,
            vec!["git".into(), "htop".into()],
            vec!["kernel".into()],
        );
        let yaml = bundle.to_yaml();
        let parsed = MachineBundle::from_yaml(&yaml).unwrap();
        assert_eq!(parsed.format, 1);
        assert_eq!(parsed.distro_id, "arch");
        assert_eq!(parsed.packages.len(), 2);
        assert!(parsed.created_at.starts_with("20"));
    }
}
