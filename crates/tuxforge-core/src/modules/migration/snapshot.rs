//! `snapshot` — named restore points built on top of the backup store.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::modules::helpers::ModuleMeta;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, RiskLevel,
    ScanResult, Suggestion,
};
use crate::SystemContext;

pub const SNAPSHOT_DIR: &str = "/var/lib/tuxforge/snapshots";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub name: String,
    pub created_at: String,
    pub backups: Vec<String>,
    pub description: String,
}

pub struct SnapshotModule {
    meta: ModuleMeta,
    /// Optional restore-point name; defaults to a timestamp.
    name: Option<String>,
}

impl SnapshotModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "snapshot",
                "Snapshots",
                "Groups the current backups into a named restore point you can return to \
                 later.",
                Category::Migration,
                RiskLevel::Low,
            )
            .explain(
                "Backups are per module; snapshots are per moment. 'before-gaming-tuning' or \
                 'stable-2026-01' is much easier to reason about than twenty timestamps.",
            ),
            name: None,
        }
    }

    /// Name the restore point explicitly (`tuxforge snapshot create before-gaming`).
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn list(ctx: &SystemContext) -> Vec<Snapshot> {
        ctx.paths
            .list(SNAPSHOT_DIR)
            .into_iter()
            .filter(|path| path.ends_with(".json"))
            .filter_map(|path| {
                serde_json::from_str::<Snapshot>(&ctx.paths.read(&path)?).ok()
            })
            .collect()
    }
}

impl Default for SnapshotModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for SnapshotModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let snapshots = Self::list(ctx);
        let backups = ctx.backups.list().len();
        let mut result = ScanResult::new(if snapshots.is_empty() { 50 } else { 100 });
        result
            .details
            .insert("snapshots".into(), snapshots.len().to_string());
        result.details.insert("backups".into(), backups.to_string());
        if snapshots.is_empty() {
            result.findings.push(Finding::info(
                "no named snapshot",
                "Backups exist but are not grouped into a restore point.",
                "none",
                "at least one snapshot".to_string(),
            ));
            result.suggestions.push(
                Suggestion::new(
                    "create-snapshot",
                    "Create a snapshot",
                    "Name the current state before your next big change.",
                )
                .with_command("tuxforge snapshot create before-gaming"),
            );
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let backups: Vec<String> = ctx.backups.list().into_iter().map(|b| b.id).collect();
        let name = self
            .name
            .clone()
            .unwrap_or_else(|| chrono::Utc::now().format("snapshot-%Y%m%d-%H%M%S").to_string());
        let snapshot = Snapshot {
            created_at: chrono::Utc::now().to_rfc3339(),
            name: name.clone(),
            backups,
            description: format!("restore point '{name}' created by TuxForge"),
        };
        let path = format!("{SNAPSHOT_DIR}/{name}.json");
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "snapshot", std::slice::from_ref(&path))?;
        ctx.write_file_for(dry_run, self.meta.id, &path, &serde_json::to_string_pretty(&snapshot)?)?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            path,
            "restore point created",
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(SnapshotModule::new())]
}
