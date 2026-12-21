//! `cleanup` — package caches, journal, old kernels and user caches.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::executor::Command;
use crate::modules::helpers::{human_bytes_opt, ratio_score};
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Severity,
};
use crate::SystemContext;

/// One cleanup target with a measured size.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupTarget {
    pub id: String,
    pub label: String,
    pub bytes: u64,
    pub detail: String,
    /// Safe to delete without losing anything the user cares about.
    pub safe: bool,
}

/// Recursively sum file sizes (bounded, so a huge cache cannot hang the scan).
pub fn directory_size(root: &std::path::Path, max_entries: usize) -> u64 {
    let mut total = 0u64;
    let walker = walkdir::WalkDir::new(root)
        .follow_links(false)
        .max_depth(6)
        .into_iter()
        .filter_map(|entry| entry.ok());
    for (seen, entry) in walker.enumerate() {
        if seen >= max_entries {
            break;
        }
        if let Ok(metadata) = entry.metadata() {
            if metadata.is_file() {
                total += metadata.len();
            }
        }
    }
    total
}

pub struct CleanupModule {
    meta: ModuleMeta,
    journal_days: u32,
    remove_old_kernels: bool,
}

impl CleanupModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "cleanup",
                "System cleanup",
                "Reclaims disk space from the package cache, the systemd journal, \
                 thumbnails and old kernels.",
                Category::Cleanliness,
                RiskLevel::Low,
            )
            .explain(
                "Every distribution keeps package archives and weeks of journal data \
                 'just in case'. On a 256 GB laptop that is often several gigabytes. \
                 TuxForge measures first, then deletes only what is safe.",
            ),
            journal_days: 14,
            remove_old_kernels: false,
        }
    }

    pub fn with_journal_days(mut self, days: u32) -> Self {
        self.journal_days = days;
        self
    }

    pub fn keep_old_kernels(mut self, keep: bool) -> Self {
        self.remove_old_kernels = !keep;
        self
    }

    /// Measure every target **without deleting anything**.
    pub async fn measure(&self, ctx: &SystemContext) -> Result<Vec<CleanupTarget>> {
        let mut targets = Vec::new();

        // Package caches, one entry per package manager.
        for (id, label, path) in [
            ("apt-cache", "APT package cache", "/var/cache/apt/archives"),
            ("dnf-cache", "DNF package cache", "/var/cache/dnf"),
            ("pacman-cache", "pacman package cache", "/var/cache/pacman/pkg"),
            ("zypper-cache", "zypper package cache", "/var/cache/zypp/packages"),
        ] {
            let bytes = directory_size(&ctx.paths.resolve(path), 20_000);
            if bytes > 0 {
                targets.push(CleanupTarget {
                    id: id.into(),
                    label: label.into(),
                    bytes,
                    detail: path.into(),
                    safe: true,
                });
            }
        }

        // systemd journal.
        if ctx.executor.program_exists("journalctl") && !ctx.dry_run {
            let output = ctx
                .executor
                .run(
                    Command::new("journalctl")
                        .arg("--disk-usage")
                        .describe("journalctl --disk-usage"),
                )
                .await?;
            let bytes = parse_journal_usage(&output.stdout);
            if bytes > 0 {
                targets.push(CleanupTarget {
                    id: "journal".into(),
                    label: "systemd journal".into(),
                    bytes,
                    detail: format!("keeping the last {} days", self.journal_days),
                    safe: true,
                });
            }
        }

        // User caches of the invoking user.
        if let Some(home) = std::env::var_os("HOME") {
            for (id, label, path) in [
                ("thumbnails", "Thumbnail cache", ".cache/thumbnails"),
                ("trash", "Trash", ".local/share/Trash"),
            ] {
                let dir = std::path::Path::new(&home).join(path);
                let bytes = directory_size(&dir, 20_000);
                if bytes > 0 {
                    targets.push(CleanupTarget {
                        id: id.into(),
                        label: label.into(),
                        bytes,
                        detail: dir.display().to_string(),
                        safe: true,
                    });
                }
            }
        }

        // Old kernels are reported, never removed automatically.
        let kernels = ctx.paths.list("/boot");
        let installed: Vec<&String> = kernels
            .iter()
            .filter(|path| {
                let name = path.rsplit('/').next().unwrap_or_default();
                name.starts_with("vmlinuz-") || name.starts_with("vmlinuz")
            })
            .collect();
        if installed.len() > 2 {
            targets.push(CleanupTarget {
                id: "kernels".into(),
                label: "Old kernels".into(),
                bytes: 0,
                detail: format!(
                    "{} kernels installed (running: {}). Remove them with your package \
                     manager — TuxForge never purges kernels.",
                    installed.len(),
                    ctx.distro.kernel
                ),
                safe: false,
            });
        }

        Ok(targets)
    }
}

impl Default for CleanupModule {
    fn default() -> Self {
        Self::new()
    }
}


/// `journalctl --disk-usage` prints e.g. `Archived and active journals take up 1.2G in the file system.`
pub fn parse_journal_usage(output: &str) -> u64 {
    // `Archived and active journals take up 1.4G in the file system.`
    for word in output.split_whitespace() {
        let number: String = word
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if number.is_empty() {
            continue;
        }
        let Ok(value) = number.parse::<f64>() else {
            continue;
        };
        let unit = word[number.len()..]
            .trim_end_matches('.')
            .to_ascii_uppercase();
        let multiplier = match unit.as_str() {
            "B" => 1.0,
            "K" | "KB" => 1024.0,
            "M" | "MB" => 1024.0 * 1024.0,
            "G" | "GB" => 1024.0 * 1024.0 * 1024.0,
            "T" | "TB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
            _ => continue,
        };
        return (value * multiplier) as u64;
    }
    0
}

#[async_trait]
impl Module for CleanupModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let targets = self.measure(ctx).await?;
        let total: u64 = targets.iter().map(|target| target.bytes).sum();
        let mut result = ScanResult::new(0);
        result
            .details
            .insert("reclaimable".into(), human_bytes_opt(total));
        for target in &targets {
            result
                .details
                .insert(target.label.clone(), human_bytes_opt(target.bytes));
        }

        if total > 1024 * 1024 * 1024 {
            result.findings.push(Finding::new(
                Severity::Warning,
                format!("{} can be reclaimed", human_bytes_opt(total)),
                "Package caches and journals grow without bound.",
                human_bytes_opt(total),
                "< 500 MiB".to_string(),
            ));
        } else if total > 200 * 1024 * 1024 {
            result.findings.push(Finding::info(
                format!("{} of cache", human_bytes_opt(total)),
                "Nothing critical, but the space is doing nothing useful.",
                human_bytes_opt(total),
                "< 200 MiB".to_string(),
            ));
        }

        // 100 = nothing to clean, 0 = 5 GiB or more to reclaim.
        let gigabytes = total as f64 / (1024.0 * 1024.0 * 1024.0);
        result.score = ratio_score(
            (5.0_f64 - gigabytes).max(0.0).round() as usize,
            5,
        );
        result.details.insert("targets".into(), targets.len().to_string());
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let targets = self.measure(ctx).await?;
        if dry_run {
            for target in &targets {
                result.messages.push(format!(
                    "would clean {} ({})",
                    target.label,
                    human_bytes_opt(target.bytes)
                ));
            }
            return Ok(result);
        }

        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "cleanup", &[])?;

        // 1. Journal.
        if ctx.executor.program_exists("journalctl") {
            let command = Command::new("journalctl")
                .arg("--vacuum-time")
                .arg(format!("{}d", self.journal_days))
                .sudo(true)
                .describe("journalctl --vacuum-time")
                .timeout_secs(300);
            if let Err(err) = ctx.run_checked(self.meta.id, command).await {
                result.messages.push(format!("journal vacuum failed: {err}"));
            } else {
                result.changes.push(AppliedChange::new(
                    ChangeKind::Command,
                    "journalctl --vacuum-time",
                    format!("journal trimmed to {} days", self.journal_days),
                ));
            }
        }

        // 2. Package cache.
        let cache_command = match ctx.package_manager.backend() {
            crate::package_manager::Backend::Apt => Some(Command::new("apt-get").arg("clean")),
            crate::package_manager::Backend::Dnf => Some(Command::new("dnf").arg("clean").arg("all")),
            crate::package_manager::Backend::Pacman => {
                Some(Command::new("pacman").arg("-Sc").arg("--noconfirm"))
            }
            crate::package_manager::Backend::Zypper => {
                Some(Command::new("zypper").arg("clean").arg("--all"))
            }
            crate::package_manager::Backend::None => None,
        };
        if let Some(command) = cache_command {
            let command = command.sudo(true).describe("package cache clean").timeout_secs(600);
            if let Err(err) = ctx.run_checked(self.meta.id, command).await {
                result.messages.push(format!("cache clean failed: {err}"));
            } else {
                result.changes.push(AppliedChange::new(
                    ChangeKind::Command,
                    "package cache",
                    "package archives removed",
                ));
            }
        }

        // 3. User caches (only the current user's, never root's).
        if let Some(home) = std::env::var_os("HOME") {
            for (label, path) in [
                ("thumbnails", ".cache/thumbnails"),
                ("trash", ".local/share/Trash/files"),
            ] {
                let dir = std::path::Path::new(&home).join(path);
                if dir.exists() {
                    let bytes = directory_size(&dir, 20_000);
                    if std::fs::remove_dir_all(&dir).is_ok() {
                        result.changes.push(AppliedChange::new(
                            ChangeKind::File,
                            dir.display().to_string(),
                            format!("{label} removed ({})", human_bytes_opt(bytes)),
                        ));
                    }
                }
            }
        }

        if self.remove_old_kernels {
            result.messages.push(
                "old kernels were left untouched: removing them needs your package \
                 manager's purge command"
                    .into(),
            );
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        // Cleaning is not reversible, but nothing was modified in place either.
        let _ = ctx;
        Ok(())
    }
}

pub fn module() -> CleanupModule {
    CleanupModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_journal_disk_usage() {
        assert_eq!(
            parse_journal_usage("Archived and active journals take up 1.4G in the file system."),
            (1.4 * 1024.0 * 1024.0 * 1024.0) as u64
        );
        assert_eq!(parse_journal_usage("Journals take up 512M."), 536_870_912);
        assert_eq!(parse_journal_usage("garbage"), 0);
    }

    #[test]
    fn directory_size_is_bounded_and_accurate() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a"), vec![0u8; 1000]).unwrap();
        std::fs::create_dir_all(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub/b"), vec![0u8; 500]).unwrap();
        assert_eq!(directory_size(dir.path(), 100), 1500);
    }
}
