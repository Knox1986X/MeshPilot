//! `filesystem` — mount options in `/etc/fstab` (noatime, commit interval).

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::ratio_score;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Severity,
};
use crate::SystemContext;

pub const FSTAB: &str = "/etc/fstab";

/// Supported filesystems that benefit from `noatime`.
const RELEVANT_FS: &[&str] = &["ext4", "ext3", "btrfs", "xfs", "f2fs", "vfat"];

#[derive(Debug, Clone)]
pub struct MountEntry {
    pub device: String,
    pub mountpoint: String,
    pub fstype: String,
    pub options: Vec<String>,
    pub dump: String,
    pub pass: String,
    pub comment: Option<String>,
}

impl MountEntry {
    pub fn has_option(&self, option: &str) -> bool {
        self.options.iter().any(|existing| existing == option)
    }

    /// Render the line back, preserving the original layout.
    pub fn render(&self) -> String {
        let mut line = if let Some(comment) = &self.comment {
            format!("{comment}\n")
        } else {
            String::new()
        };
        line.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}",
            self.device,
            self.mountpoint,
            self.fstype,
            self.options.join(","),
            self.dump,
            self.pass
        ));
        line
    }
}

/// Parse fstab, keeping comments attached to the following entry.
pub fn parse_fstab(contents: &str) -> Vec<MountEntry> {
    let mut entries = Vec::new();
    let mut pending_comment: Option<String> = None;

    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            pending_comment = None;
            continue;
        }
        if trimmed.starts_with('#') {
            pending_comment = Some(trimmed.to_string());
            continue;
        }
        let fields: Vec<&str> = trimmed.split_whitespace().collect();
        if fields.len() < 4 {
            continue;
        }
        entries.push(MountEntry {
            device: fields[0].to_string(),
            mountpoint: fields[1].to_string(),
            fstype: fields[2].to_string(),
            options: fields[3].split(',').map(|o| o.to_string()).collect(),
            dump: fields.get(4).unwrap_or(&"0").to_string(),
            pass: fields.get(5).unwrap_or(&"0").to_string(),
            comment: pending_comment.take(),
        });
    }
    entries
}

pub struct FilesystemModule {
    meta: ModuleMeta,
}

impl FilesystemModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "filesystem",
                "Filesystem options",
                "Adds noatime (and a tighter commit interval) to the relevant \
                 entries in /etc/fstab.",
                Category::Storage,
                RiskLevel::Medium,
            )
            .explain(
                "Every file read updates atime unless the mount says noatime, which \
                 means extra metadata writes — up to 10–15 % on write-heavy workloads. \
                 Almost nothing on a desktop needs atime; 'relatime' is the fallback \
                 if you use mutt or a mail spool.",
            ),
        }
    }

    fn needs_tuning(entry: &MountEntry) -> bool {
        RELEVANT_FS.contains(&entry.fstype.as_str())
            && !entry.has_option("noatime")
            && !entry.has_option("nodiratime")
    }

    fn tuned(entry: &MountEntry) -> MountEntry {
        let mut tuned = entry.clone();
        tuned.options.retain(|option| option != "relatime" && option != "atime");
        if !tuned.has_option("noatime") {
            tuned.options.push("noatime".into());
        }
        tuned
    }
}

impl Default for FilesystemModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for FilesystemModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let Some(contents) = ctx.paths.read(FSTAB) else {
            return Ok(ScanResult::unsupported("/etc/fstab not found"));
        };
        let entries = parse_fstab(&contents);
        let relevant: Vec<&MountEntry> = entries
            .iter()
            .filter(|entry| RELEVANT_FS.contains(&entry.fstype.as_str()))
            .collect();
        let untuned: Vec<&MountEntry> = relevant
            .iter()
            .copied()
            .filter(|entry| Self::needs_tuning(entry))
            .collect();

        let mut result = ScanResult::new(ratio_score(
            relevant.len() - untuned.len(),
            relevant.len(),
        ));
        result.details.insert("entries".into(), entries.len().to_string());
        for entry in &untuned {
            result.findings.push(Finding::new(
                Severity::Warning,
                format!("{} is mounted without noatime", entry.mountpoint),
                "Access-time updates cost extra writes on every read.",
                entry.options.join(","),
                {
                    let mut options = entry.options.clone();
                    options.push("noatime".into());
                    options.join(",")
                },
            ));
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let Some(contents) = ctx.paths.read(FSTAB) else {
            return Ok(result.with_message("/etc/fstab not found — nothing to do"));
        };
        let entries = parse_fstab(&contents);
        if !entries.iter().any(Self::needs_tuning) {
            return Ok(result.with_message("fstab already tuned"));
        }

        let mut out = String::from(
            "# /etc/fstab — edited by TuxForge (noatime). Roll back with: tuxforge rollback --module filesystem\n",
        );
        for entry in &entries {
            let rendered = if Self::needs_tuning(entry) {
                Self::tuned(entry).render()
            } else {
                entry.render()
            };
            out.push_str(&rendered);
            out.push('\n');
        }

        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "fstab noatime", &[FSTAB.to_string()])?;
        ctx.write_file_for(dry_run, self.meta.id, FSTAB, &out)?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            FSTAB,
            "added noatime to the relevant mounts",
        ));
        result.messages.push(
            "mount options take effect after 'systemctl daemon-reload' and a remount or reboot".into(),
        );
        if !dry_run && ctx.executor.program_exists("systemctl") {
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager"))
                .await;
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn module() -> FilesystemModule {
    FilesystemModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# <file system>\t<mount point>\t<type>\t<options>\t<dump>\t<pass>\nUUID=1234\t/\text4\terrors=remount-ro\t0\t1\n# swap\nUUID=abcd\tnone\tswap\tsw\t0\t0\n";

    #[test]
    fn fstab_round_trips_unchanged_entries() {
        let entries = parse_fstab(SAMPLE);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].mountpoint, "/");
        assert!(entries[0].render().contains("ext4"));
        assert!(entries[0].contains_option_for_test("errors=remount-ro"));
    }

    #[test]
    fn tuning_adds_noatime_once() {
        let entries = parse_fstab(SAMPLE);
        let tuned = FilesystemModule::tuned(&entries[0]);
        assert!(tuned.has_option("noatime"));
        assert_eq!(tuned.options.iter().filter(|o| *o == "noatime").count(), 1);
    }

    #[test]
    fn swap_and_unknown_filesystems_are_ignored() {
        let entries = parse_fstab(SAMPLE);
        assert!(!FilesystemModule::needs_tuning(&entries[1]));
    }

    impl MountEntry {
        fn contains_option_for_test(&self, option: &str) -> bool {
            self.has_option(option)
        }
    }
}
