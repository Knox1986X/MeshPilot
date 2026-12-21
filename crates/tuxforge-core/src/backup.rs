//! Backup and rollback of every file TuxForge modifies.
//!
//! A backup is a directory in `/var/lib/tuxforge/backups/<id>` containing
//! `manifest.json` plus a `files/` tree with byte-exact copies of the original
//! files. Restoring puts the originals back (or deletes files that did not exist
//! before), which makes every module idempotent and reversible.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::util::SystemPaths;
use crate::{Error, Result};

/// One restorable file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntry {
    /// Absolute path on the live system (`/etc/fstab`).
    pub path: String,
    /// False when the file did not exist before the change.
    pub existed: bool,
    /// File name inside `<backup>/files/`, when `existed` is true.
    pub snapshot: Option<String>,
    pub mode: Option<u32>,
}

/// Manifest of a single backup "session" (one module apply, or a whole profile).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRecord {
    pub id: String,
    pub created_at: DateTime<Utc>,
    pub module_id: String,
    pub description: String,
    pub entries: Vec<BackupEntry>,
    /// Commands that were executed, for auditing and package rollback.
    pub commands: Vec<String>,
    /// Packages installed by the module, so rollback can remove them.
    pub installed_packages: Vec<String>,
    pub dry_run: bool,
}

impl BackupRecord {
    pub fn modified_paths(&self) -> Vec<String> {
        self.entries.iter().map(|entry| entry.path.clone()).collect()
    }

    pub fn file_count(&self) -> usize {
        self.entries.iter().filter(|entry| entry.existed).count()
    }
}

/// Filesystem-backed store for [`BackupRecord`]s.
#[derive(Debug, Clone)]
pub struct BackupStore {
    root: PathBuf,
    dry_run: bool,
}

impl BackupStore {
    pub fn new(root: impl Into<PathBuf>, dry_run: bool) -> Self {
        Self {
            root: root.into(),
            dry_run,
        }
    }

    /// Standard store under `<state>/backups`.
    pub fn from_paths(paths: &SystemPaths, dry_run: bool) -> Self {
        Self::new(paths.backup_dir(), dry_run)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn record_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    fn manifest_path(&self, id: &str) -> PathBuf {
        self.record_dir(id).join("manifest.json")
    }

    /// Create a backup for `paths` (absolute live paths) and return its manifest.
    ///
    /// In dry-run mode the manifest is still returned (so the UI can show the
    /// plan) but nothing is written to disk.
    pub fn create(
        &self,
        module_id: &str,
        description: &str,
        system_paths: &SystemPaths,
        paths: &[String],
    ) -> Result<BackupRecord> {
        let id = self.next_id(module_id);
        let mut entries = Vec::new();

        for path in paths {
            let live = system_paths.resolve(path);
            match std::fs::read(&live) {
                Ok(bytes) => {
                    let file_name = sanitize(path);
                    if !self.dry_run {
                        let dir = self.record_dir(&id).join("files");
                        std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
                        let target = dir.join(&file_name);
                        std::fs::write(&target, &bytes)
                            .map_err(|e| Error::io(&target, e))?;
                    }
                    let mode = std::fs::metadata(&live)
                        .ok()
                        .map(|meta| meta.permissions().mode());
                    entries.push(BackupEntry {
                        path: path.clone(),
                        existed: true,
                        snapshot: Some(file_name),
                        mode,
                    });
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    entries.push(BackupEntry {
                        path: path.clone(),
                        existed: false,
                        snapshot: None,
                        mode: None,
                    });
                }
                Err(err) => return Err(Error::io(&live, err)),
            }
        }

        let record = BackupRecord {
            id,
            created_at: Utc::now(),
            module_id: module_id.to_string(),
            description: description.to_string(),
            entries,
            commands: Vec::new(),
            installed_packages: Vec::new(),
            dry_run: self.dry_run,
        };

        if !self.dry_run {
            self.persist(&record)?;
        }
        tracing::info!(
            target: "tuxforge::backup",
            "{} backup {} for {} ({} files)",
            if self.dry_run { "dry-run" } else { "created" },
            record.id,
            record.module_id,
            record.file_count()
        );
        Ok(record)
    }

    /// Append a command to the manifest of an existing backup.
    pub fn note_command(&self, id: &str, command: &str) -> Result<()> {
        if self.dry_run {
            return Ok(());
        }
        let mut record = self.get(id)?;
        record.commands.push(command.to_string());
        self.persist(&record)
    }

    /// Append installed packages (so rollback can remove them).
    pub fn note_packages(&self, id: &str, packages: &[String]) -> Result<()> {
        if self.dry_run {
            return Ok(());
        }
        let mut record = self.get(id)?;
        for package in packages {
            if !record.installed_packages.contains(package) {
                record.installed_packages.push(package.clone());
            }
        }
        self.persist(&record)
    }

    pub fn persist(&self, record: &BackupRecord) -> Result<()> {
        let path = self.manifest_path(&record.id);
        let json = serde_json::to_string_pretty(record)?;
        crate::util::write_atomic(&path, &json)
    }

    pub fn get(&self, id: &str) -> Result<BackupRecord> {
        let path = self.manifest_path(id);
        let contents = std::fs::read_to_string(&path)
            .map_err(|_| Error::BackupNotFound(id.to_string()))?;
        Ok(serde_json::from_str(&contents)?)
    }

    /// All backups, newest first.
    pub fn list(&self) -> Vec<BackupRecord> {
        let mut records: Vec<BackupRecord> = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return records;
        };
        for entry in entries.flatten() {
            let manifest = entry.path().join("manifest.json");
            if let Ok(contents) = std::fs::read_to_string(&manifest) {
                if let Ok(record) = serde_json::from_str::<BackupRecord>(&contents) {
                    records.push(record);
                }
            }
        }
        records.sort_by_key(|record| std::cmp::Reverse(record.created_at));
        records
    }

    pub fn last(&self) -> Option<BackupRecord> {
        self.list().into_iter().next()
    }

    /// Restore a backup. Returns the list of paths that were touched.
    pub fn restore(&self, id: &str, system_paths: &SystemPaths) -> Result<Vec<String>> {
        let record = self.get(id)?;
        let mut touched = Vec::new();

        for entry in &record.entries {
            let live = system_paths.resolve(&entry.path);
            if entry.existed {
                let Some(snapshot) = &entry.snapshot else {
                    continue;
                };
                let source = self.record_dir(id).join("files").join(snapshot);
                let bytes = std::fs::read(&source).map_err(|e| Error::io(&source, e))?;
                // Restore bytes, not text: a few managed files (wallpapers, policy
                // JSON with UTF-8 BOMs) must come back exactly as they were.
                if let Some(parent) = live.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
                }
                std::fs::write(&live, &bytes).map_err(|e| Error::io(&live, e))?;
                if let Some(mode) = entry.mode {
                    let _ = std::fs::set_permissions(
                        &live,
                        std::fs::Permissions::from_mode(mode),
                    );
                }
            } else if live.exists() {
                std::fs::remove_file(&live).map_err(|e| Error::io(&live, e))?;
            }
            touched.push(entry.path.clone());
        }

        tracing::info!(
            target: "tuxforge::backup",
            "restored backup {id} ({} paths)",
            touched.len()
        );
        Ok(touched)
    }

    /// Keep the newest `keep` backups and delete the rest. Returns how many were
    /// removed.
    pub fn prune(&self, keep: usize) -> Result<usize> {
        let records = self.list();
        if records.len() <= keep {
            return Ok(0);
        }
        let mut removed = 0;
        for record in records.into_iter().skip(keep) {
            let dir = self.record_dir(&record.id);
            if std::fs::remove_dir_all(&dir).is_ok() {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Timestamp-sortable, human readable identifier.
    fn next_id(&self, module_id: &str) -> String {
        let stamp = Utc::now().format("%Y%m%dT%H%M%S%.3f").to_string();
        let stamp = stamp.replace('.', "");
        let slug: String = module_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let mut candidate = format!("{stamp}-{slug}");
        let mut counter = 1;
        while self.record_dir(&candidate).exists() {
            candidate = format!("{stamp}-{slug}-{counter}");
            counter += 1;
        }
        candidate
    }
}

/// Flatten `/etc/sysctl.d/90-x.conf` into a safe file name.
fn sanitize(path: &str) -> String {
    let trimmed = path.trim_start_matches('/');
    if trimmed.is_empty() {
        return "root".into();
    }
    trimmed
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, SystemPaths, BackupStore) {
        let dir = tempfile::tempdir().unwrap();
        let paths = SystemPaths::with_root(dir.path());
        let store = BackupStore::from_paths(&paths, false);
        std::fs::create_dir_all(paths.resolve("/etc")).unwrap();
        (dir, paths, store)
    }

    #[test]
    fn backs_up_and_restores_a_file() {
        let (_dir, paths, store) = fixture();
        std::fs::write(paths.resolve("/etc/fstab"), "UUID=1 / ext4 defaults 0 1\n").unwrap();

        let record = store
            .create("filesystem", "fstab noatime", &paths, &["/etc/fstab".to_string()])
            .unwrap();
        assert_eq!(record.file_count(), 1);

        std::fs::write(paths.resolve("/etc/fstab"), "UUID=1 / ext4 noatime 0 1\n").unwrap();
        let touched = store.restore(&record.id, &paths).unwrap();
        assert_eq!(touched, vec!["/etc/fstab".to_string()]);
        let restored = std::fs::read_to_string(paths.resolve("/etc/fstab")).unwrap();
        assert_eq!(restored, "UUID=1 / ext4 defaults 0 1\n");
    }

    #[test]
    fn files_that_did_not_exist_are_deleted_on_restore() {
        let (_dir, paths, store) = fixture();
        let record = store
            .create(
                "kernel",
                "new sysctl drop-in",
                &paths,
                &["/etc/sysctl.d/90-tuxforge-kernel.conf".to_string()],
            )
            .unwrap();
        assert_eq!(record.file_count(), 0);
        assert!(!record.entries[0].existed);

        std::fs::create_dir_all(paths.resolve("/etc/sysctl.d")).unwrap();
        std::fs::write(
            paths.resolve("/etc/sysctl.d/90-tuxforge-kernel.conf"),
            "vm.swappiness=10\n",
        )
        .unwrap();
        store.restore(&record.id, &paths).unwrap();
        assert!(!paths.resolve("/etc/sysctl.d/90-tuxforge-kernel.conf").exists());
    }

    #[test]
    fn list_is_newest_first_and_prune_keeps_the_tail() {
        let (_dir, paths, store) = fixture();
        for module in ["a", "b", "c"] {
            store
                .create(module, "test", &paths, &["/etc/fstab".to_string()])
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let records = store.list();
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].module_id, "c");
        let removed = store.prune(2).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(store.list().len(), 2);
        assert!(store.last().is_some());
    }

    #[test]
    fn missing_backup_is_reported() {
        let (_dir, _paths, store) = fixture();
        let err = store.get("does-not-exist").unwrap_err();
        assert!(matches!(err, Error::BackupNotFound(_)));
    }

    #[test]
    fn dry_run_writes_nothing() {
        let (_dir, paths, _store) = fixture();
        let store = BackupStore::from_paths(&paths, true);
        let record = store
            .create("kernel", "dry", &paths, &["/etc/fstab".to_string()])
            .unwrap();
        assert!(record.dry_run);
        assert!(store.list().is_empty());
    }
}
