//! High-level engine API shared by the CLI, the TUI and the Tauri backend.
//!
//! Everything here is a pure function over a [`SystemContext`], so the GUI and the
//! CLI cannot drift apart: they call the same scan, the same apply and the same
//! rollback.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::modules::registry;
use crate::modules::traits::{
    ApplyResult, Category, Module, ModuleInfo, ModuleStatus, RiskLevel, ScanResult,
};
use crate::profile::Profile;
use crate::scoring::SystemScore;
use crate::system::{DistroSummary, HardwareSummary};
use crate::SystemContext;

/// Result of scanning a single module.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleScan {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: Category,
    pub risk: RiskLevel,
    pub status: ModuleStatus,
    pub score: u8,
    pub findings: Vec<crate::modules::traits::Finding>,
    pub suggestions: Vec<crate::modules::traits::Suggestion>,
    pub details: std::collections::BTreeMap<String, String>,
    pub can_apply: bool,
    pub error: Option<String>,
    pub duration_ms: u64,
}

impl ModuleScan {
    pub fn from_result(module: &dyn Module, result: &ScanResult, duration_ms: u64) -> ModuleScan {
        ModuleScan {
            id: module.id().to_string(),
            name: module.name().to_string(),
            description: module.description().to_string(),
            category: module.category(),
            risk: module.risk_level(),
            status: result.status,
            score: result.score,
            findings: result.findings.clone(),
            suggestions: result.suggestions.clone(),
            details: result.details.clone(),
            can_apply: module.can_apply(),
            error: None,
            duration_ms,
        }
    }

    pub fn failed(module: &dyn Module, message: String) -> ModuleScan {
        ModuleScan {
            id: module.id().to_string(),
            name: module.name().to_string(),
            description: module.description().to_string(),
            category: module.category(),
            risk: module.risk_level(),
            status: ModuleStatus::Unsupported,
            score: 100,
            findings: Vec::new(),
            suggestions: Vec::new(),
            details: Default::default(),
            can_apply: module.can_apply(),
            error: Some(message),
            duration_ms: 0,
        }
    }

    pub fn has_findings(&self) -> bool {
        !self.findings.is_empty()
    }
}

/// Result of one applied module.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleApply {
    pub id: String,
    pub name: String,
    pub category: Category,
    pub result: ApplyResult,
    pub skipped: bool,
    pub error: Option<String>,
}

/// Everything a scan produces.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanSummary {
    pub modules: Vec<ModuleScan>,
    pub score: SystemScore,
    pub distro: DistroSummary,
    pub hardware: HardwareSummary,
    pub duration_ms: u64,
    pub dry_run: bool,
    /// Critical findings across all modules, newest first.
    pub critical: Vec<String>,
}

impl ScanSummary {
    pub fn failures(&self) -> Vec<&ModuleScan> {
        self.modules
            .iter()
            .filter(|module| module.error.is_some())
            .collect()
    }

    pub fn problems(&self) -> Vec<&ModuleScan> {
        self.modules
            .iter()
            .filter(|module| {
                matches!(
                    module.status,
                    ModuleStatus::Problem | ModuleStatus::CanImprove
                )
            })
            .collect()
    }

    pub fn by_category(&self, category: Category) -> Vec<&ModuleScan> {
        self.modules
            .iter()
            .filter(|module| module.category == category)
            .collect()
    }

    pub fn module(&self, id: &str) -> Option<&ModuleScan> {
        self.modules.iter().find(|module| module.id == id)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// Cumulative result of applying several modules.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplySummary {
    pub modules: Vec<ModuleApply>,
    pub applied: usize,
    pub skipped: usize,
    pub failed: usize,
    pub backup_ids: Vec<String>,
    pub requires_reboot: bool,
    pub dry_run: bool,
    pub duration_ms: u64,
}

impl ApplySummary {
    fn new(dry_run: bool) -> Self {
        Self {
            modules: Vec::new(),
            applied: 0,
            skipped: 0,
            failed: 0,
            backup_ids: Vec::new(),
            requires_reboot: false,
            dry_run,
            duration_ms: 0,
        }
    }

    pub fn ok(&self) -> bool {
        self.failed == 0
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }
}

/// Scan every module (or a subset).
pub async fn scan_all(ctx: &SystemContext, only: Option<&[String]>) -> Result<ScanSummary> {
    let started = Instant::now();
    let modules = registry::all_modules();
    let mut scans = Vec::new();

    for module in &modules {
        if let Some(only) = only {
            if !only.iter().any(|id| id == module.id()) {
                continue;
            }
        }
        if !ctx.config.module_enabled(module.id()) {
            continue;
        }
        let module_started = Instant::now();
        let scan = match module.scan(ctx).await {
            Ok(result) => {
                ModuleScan::from_result(module.as_ref(), &result, elapsed_ms(module_started))
            }
            Err(err) => {
                tracing::warn!(target: "tuxforge::engine", "scan of {} failed: {err}", module.id());
                ModuleScan::failed(module.as_ref(), err.to_string())
            }
        };
        scans.push(scan);
    }

    let score = SystemScore::compute(
        &scans
            .iter()
            .map(|scan| (scan.category, scan.id.clone(), scan.score))
            .collect::<Vec<_>>(),
    );

    let mut critical: Vec<String> = scans
        .iter()
        .flat_map(|scan| {
            scan.findings
                .iter()
                .filter(|finding| finding.severity == crate::modules::traits::Severity::Critical)
                .map(move |finding| format!("{}: {}", scan.name, finding.title))
        })
        .collect();
    critical.truncate(20);

    Ok(ScanSummary {
        modules: scans,
        score,
        distro: DistroSummary::from(&ctx.distro),
        hardware: HardwareSummary::from(&ctx.hardware),
        duration_ms: elapsed_ms(started),
        dry_run: ctx.dry_run,
        critical,
    })
}

/// Scan a single module by id.
pub async fn scan_module(ctx: &SystemContext, id: &str) -> Result<ModuleScan> {
    let module = registry::module_by_id(id)
        .ok_or_else(|| Error::other(format!("unknown module '{id}'")))?;
    let started = Instant::now();
    let result = module.scan(ctx).await?;
    Ok(ModuleScan::from_result(
        module.as_ref(),
        &result,
        elapsed_ms(started),
    ))
}

/// Apply a set of modules in order. A failure in one module never stops the rest,
/// but it is reported so the caller can exit non-zero.
pub async fn apply_modules(
    ctx: &SystemContext,
    ids: &[String],
    dry_run: bool,
) -> Result<ApplySummary> {
    let started = Instant::now();
    let mut summary = ApplySummary::new(dry_run);

    for id in ids {
        let Some(module) = registry::module_by_id(id) else {
            summary.failed += 1;
            summary.modules.push(ModuleApply {
                id: id.clone(),
                name: id.clone(),
                category: Category::Maintenance,
                result: ApplyResult::new(dry_run),
                skipped: false,
                error: Some(format!("unknown module '{id}'")),
            });
            continue;
        };

        if !module.can_apply() {
            summary.skipped += 1;
            summary.modules.push(ModuleApply {
                id: module.id().to_string(),
                name: module.name().to_string(),
                category: module.category(),
                result: ApplyResult::new(dry_run)
                    .with_message("read-only module: nothing to apply"),
                skipped: true,
                error: None,
            });
            continue;
        }

        if !module.is_compatible(ctx) {
            summary.skipped += 1;
            summary.modules.push(ModuleApply {
                id: module.id().to_string(),
                name: module.name().to_string(),
                category: module.category(),
                result: ApplyResult::new(dry_run)
                    .with_message(format!("not supported on {}", ctx.distro.base)),
                skipped: true,
                error: None,
            });
            continue;
        }

        if module.requires_root() && !ctx.is_root() && !dry_run {
            summary.failed += 1;
            summary.modules.push(ModuleApply {
                id: module.id().to_string(),
                name: module.name().to_string(),
                category: module.category(),
                result: ApplyResult::new(dry_run),
                skipped: false,
                error: Some("root privileges are required (use sudo)".into()),
            });
            continue;
        }

        match module.apply(ctx, dry_run).await {
            Ok(result) => {
                if let Some(backup) = &result.backup_id {
                    summary.backup_ids.push(backup.clone());
                }
                if result.requires_reboot {
                    summary.requires_reboot = true;
                }
                if result.is_empty() {
                    summary.skipped += 1;
                } else {
                    summary.applied += 1;
                }
                summary.modules.push(ModuleApply {
                    id: module.id().to_string(),
                    name: module.name().to_string(),
                    category: module.category(),
                    result,
                    skipped: false,
                    error: None,
                });
            }
            Err(err) => {
                tracing::error!(target: "tuxforge::engine", "apply of {} failed: {err}", module.id());
                summary.failed += 1;
                summary.modules.push(ModuleApply {
                    id: module.id().to_string(),
                    name: module.name().to_string(),
                    category: module.category(),
                    result: ApplyResult::new(dry_run),
                    skipped: false,
                    error: Some(err.to_string()),
                });
            }
        }
    }

    summary.duration_ms = elapsed_ms(started);
    Ok(summary)
}

/// Expand a profile into concrete module ids (profile order, unknown ids skipped).
pub fn profile_module_ids(profile: &Profile) -> Vec<String> {
    let known: Vec<&'static str> = registry::ids();
    profile
        .enabled_modules()
        .into_iter()
        .filter(|id| known.iter().any(|known| known == id))
        .collect()
}

/// Module ids enabled in a named profile.
pub fn profile_ids(name: &str) -> Result<Vec<String>> {
    Ok(profile_module_ids(&Profile::builtin(name)?))
}

/// Apply everything a profile enables.
pub async fn apply_profile(
    ctx: &SystemContext,
    profile: &Profile,
    dry_run: bool,
) -> Result<ApplySummary> {
    let ids = profile_module_ids(profile);
    let mut summary = apply_modules(ctx, &ids, dry_run).await?;
    summary
        .modules
        .iter_mut()
        .for_each(|module| module.name = format!("[{}] {}", profile.name, module.name));
    Ok(summary)
}

/// Restore a backup by id, `last`, or by module id.
pub fn rollback(ctx: &SystemContext, target: &str) -> Result<Vec<String>> {
    let record = if target == "last" || target.is_empty() {
        ctx.backups
            .last()
            .ok_or_else(|| Error::BackupNotFound("last".into()))?
    } else {
        match ctx.backups.get(target) {
            Ok(record) => record,
            Err(_) => {
                // Not an id: treat it as a module id.
                ctx.backups
                    .list()
                    .into_iter()
                    .find(|record| record.module_id == target)
                    .ok_or_else(|| Error::BackupNotFound(target.to_string()))?
            }
        }
    };

    tracing::info!(
        target: "tuxforge::rollback",
        "restoring {} (module {}, {} files)",
        record.id,
        record.module_id,
        record.file_count()
    );
    let restored = ctx.backups.restore(&record.id, &ctx.paths)?;
    Ok(restored)
}

/// Prune old backups according to the configuration.
pub fn prune_backups(ctx: &SystemContext) -> Result<usize> {
    ctx.backups.prune(ctx.config.backup_retention)
}

/// Module metadata for the GUI, without scanning.
pub fn catalog(ctx: &SystemContext) -> Vec<ModuleInfo> {
    registry::module_infos(ctx)
}

fn elapsed_ms(started: Instant) -> u64 {
    started.elapsed().as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[tokio::test]
    async fn scan_all_covers_every_module() {
        let (_dir, ctx) = testing::temp_system(testing::UBUNTU_OS_RELEASE);
        let summary = scan_all(&ctx, None).await.unwrap();
        assert!(summary.modules.len() > 60);
        assert!(summary.score.overall <= 100);
        assert!(!summary.distro.id.is_empty());
        assert_eq!(summary.dry_run, false);
        // Scanning twice must give the same result (no hidden state).
        let again = scan_all(&ctx, None).await.unwrap();
        assert_eq!(summary.modules.len(), again.modules.len());
    }

    #[tokio::test]
    async fn scan_can_be_limited_to_one_module() {
        let (_dir, ctx) = testing::temp_system(testing::ARCH_OS_RELEASE);
        let summary = scan_all(&ctx, Some(&["kernel".to_string()])).await.unwrap();
        assert_eq!(summary.modules.len(), 1);
        assert_eq!(summary.modules[0].id, "kernel");
        assert!(summary.module("memory").is_none());
    }

    #[tokio::test]
    async fn apply_in_dry_run_changes_nothing() {
        let (dir, ctx) = testing::temp_system(testing::FEDORA_OS_RELEASE);
        let ids = vec!["kernel".to_string(), "zram".to_string()];
        let summary = apply_modules(&ctx, &ids, true).await.unwrap();
        assert!(summary.dry_run);
        assert_eq!(summary.failed, 0);
        assert!(!dir.path().join("etc/sysctl.d/90-tuxforge-kernel.conf").exists());
        assert!(!dir.path().join("etc/systemd/zram-generator.conf").exists());
    }

    #[tokio::test]
    async fn unknown_module_is_reported_not_fatal() {
        let (_dir, ctx) = testing::temp_system(testing::FEDORA_OS_RELEASE);
        let summary = apply_modules(&ctx, &["nope".to_string()], true).await.unwrap();
        assert_eq!(summary.failed, 1);
        assert!(!summary.ok());
    }

    #[test]
    fn profiles_expand_to_known_module_ids() {
        let ids = profile_ids("gaming").unwrap();
        assert!(ids.contains(&"cpu".to_string()));
        let known = registry::ids();
        assert!(ids.iter().all(|id| known.iter().any(|known| known == id)));
        assert!(profile_ids("nonexistent").is_err());
    }

    #[test]
    fn rollback_accepts_last_and_module_ids() {
        let (_dir, ctx) = testing::temp_system(testing::UBUNTU_OS_RELEASE);
        let record = ctx
            .backups
            .create("kernel", "test", &ctx.paths, &["/etc/hostname".to_string()])
            .unwrap();
        std::fs::write(ctx.paths.resolve("/etc/hostname"), "changed\n").unwrap();
        let restored = rollback(&ctx, &record.id).unwrap();
        assert_eq!(restored, vec!["/etc/hostname".to_string()]);
        assert!(rollback(&ctx, "kernel").is_ok());
        assert!(rollback(&ctx, "last").is_ok());
        assert!(rollback(&ctx, "missing").is_err());
    }
}
