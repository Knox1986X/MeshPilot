//! The `Module` contract every optimization implements.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::distro::DistroBase;
use crate::{Result, SystemContext};

/// All bases TuxForge claims to support.
pub const ALL_BASES: &[DistroBase] = &[
    DistroBase::Debian,
    DistroBase::Fedora,
    DistroBase::Arch,
    DistroBase::Suse,
];

/// Sidebar categories / scoring buckets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Performance,
    Security,
    Cleanliness,
    Network,
    Storage,
    Power,
    Drivers,
    Desktop,
    Software,
    Hardware,
    Maintenance,
    Migration,
    Gaming,
    Benchmarks,
    Ai,
    Integrations,
    Virtualization,
}

impl Category {
    pub fn id(&self) -> &'static str {
        match self {
            Category::Performance => "performance",
            Category::Security => "security",
            Category::Cleanliness => "cleanliness",
            Category::Network => "network",
            Category::Storage => "storage",
            Category::Power => "power",
            Category::Drivers => "drivers",
            Category::Desktop => "desktop",
            Category::Software => "software",
            Category::Hardware => "hardware",
            Category::Maintenance => "maintenance",
            Category::Migration => "migration",
            Category::Gaming => "gaming",
            Category::Benchmarks => "benchmarks",
            Category::Ai => "ai",
            Category::Integrations => "integrations",
            Category::Virtualization => "virtualization",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Category::Performance => "Performance",
            Category::Security => "Security",
            Category::Cleanliness => "Cleanliness",
            Category::Network => "Network",
            Category::Storage => "Storage",
            Category::Power => "Power",
            Category::Drivers => "Drivers",
            Category::Desktop => "Desktop",
            Category::Software => "Software",
            Category::Hardware => "Hardware",
            Category::Maintenance => "Maintenance",
            Category::Migration => "Migration",
            Category::Gaming => "Gaming",
            Category::Benchmarks => "Benchmarks",
            Category::Ai => "AI",
            Category::Integrations => "Integrations",
            Category::Virtualization => "Virtualization",
        }
    }

    /// Lucide icon name used by the frontend.
    pub fn icon(&self) -> &'static str {
        match self {
            Category::Performance => "gauge",
            Category::Security => "shield",
            Category::Cleanliness => "broom",
            Category::Network => "wifi",
            Category::Storage => "hard-drive",
            Category::Power => "battery-charging",
            Category::Drivers => "cpu",
            Category::Desktop => "monitor",
            Category::Software => "package",
            Category::Hardware => "microchip",
            Category::Maintenance => "wrench",
            Category::Migration => "arrow-right-left",
            Category::Gaming => "gamepad-2",
            Category::Benchmarks => "timer",
            Category::Ai => "sparkles",
            Category::Integrations => "plug",
            Category::Virtualization => "box",
        }
    }

    /// Weight inside the overall 0–100 score (normalised over the present ones).
    pub fn weight(&self) -> f32 {
        match self {
            Category::Performance => 1.5,
            Category::Security => 1.5,
            Category::Cleanliness => 1.0,
            Category::Network => 1.0,
            Category::Storage => 1.0,
            Category::Power => 0.8,
            Category::Drivers => 1.2,
            Category::Desktop => 0.5,
            Category::Software => 0.5,
            Category::Hardware => 0.7,
            Category::Maintenance => 0.8,
            Category::Migration | Category::Benchmarks | Category::Ai | Category::Integrations
            | Category::Virtualization | Category::Gaming => 0.0,
        }
    }

    pub fn all() -> &'static [Category] {
        &[
            Category::Performance,
            Category::Security,
            Category::Cleanliness,
            Category::Network,
            Category::Storage,
            Category::Power,
            Category::Drivers,
            Category::Desktop,
            Category::Software,
            Category::Hardware,
            Category::Maintenance,
            Category::Migration,
            Category::Gaming,
            Category::Benchmarks,
            Category::Ai,
            Category::Integrations,
            Category::Virtualization,
        ]
    }

    pub fn from_id(id: &str) -> Option<Category> {
        Category::all().iter().copied().find(|c| c.id() == id)
    }
}

/// Scan verdict for one module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleStatus {
    Optimal,
    CanImprove,
    Problem,
    Unsupported,
}

impl ModuleStatus {
    pub fn id(&self) -> &'static str {
        match self {
            ModuleStatus::Optimal => "optimal",
            ModuleStatus::CanImprove => "can_improve",
            ModuleStatus::Problem => "problem",
            ModuleStatus::Unsupported => "unsupported",
        }
    }

    pub fn from_score(score: u8) -> ModuleStatus {
        match score {
            90..=100 => ModuleStatus::Optimal,
            60..=89 => ModuleStatus::CanImprove,
            _ => ModuleStatus::Problem,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Info,
    Warning,
    Critical,
}

impl Severity {
    pub fn id(&self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Critical => "critical",
        }
    }
}

impl From<crate::data::DataSeverity> for Severity {
    fn from(value: crate::data::DataSeverity) -> Self {
        match value {
            crate::data::DataSeverity::Info => Severity::Info,
            crate::data::DataSeverity::Warning => Severity::Warning,
            crate::data::DataSeverity::Critical => Severity::Critical,
        }
    }
}

/// How dangerous a change is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    /// Pure information, nothing is changed.
    Safe,
    Low,
    Medium,
    High,
}

impl RiskLevel {
    pub fn id(&self) -> &'static str {
        match self {
            RiskLevel::Safe => "safe",
            RiskLevel::Low => "low",
            RiskLevel::Medium => "medium",
            RiskLevel::High => "high",
        }
    }
}

/// A concrete problem found on the system.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub severity: Severity,
    pub title: String,
    pub description: String,
    pub current_value: String,
    pub recommended_value: String,
    /// Filled in `--explain` mode (why this matters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<String>,
}

impl Finding {
    pub fn new(
        severity: Severity,
        title: impl Into<String>,
        description: impl Into<String>,
        current_value: impl Into<String>,
        recommended_value: impl Into<String>,
    ) -> Finding {
        Finding {
            severity,
            title: title.into(),
            description: description.into(),
            current_value: current_value.into(),
            recommended_value: recommended_value.into(),
            explain: None,
        }
    }

    pub fn info(
        title: impl Into<String>,
        description: impl Into<String>,
        current: impl Into<String>,
        recommended: impl Into<String>,
    ) -> Finding {
        Finding::new(Severity::Info, title, description, current, recommended)
    }

    pub fn warning(
        title: impl Into<String>,
        description: impl Into<String>,
        current: impl Into<String>,
        recommended: impl Into<String>,
    ) -> Finding {
        Finding::new(Severity::Warning, title, description, current, recommended)
    }

    pub fn critical(
        title: impl Into<String>,
        description: impl Into<String>,
        current: impl Into<String>,
        recommended: impl Into<String>,
    ) -> Finding {
        Finding::new(Severity::Critical, title, description, current, recommended)
    }

    pub fn with_explain(mut self, explain: impl Into<String>) -> Finding {
        self.explain = Some(explain.into());
        self
    }
}

/// An actionable recommendation that is *not* applied automatically.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: String,
    pub title: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub risk: RiskLevel,
}

impl Suggestion {
    pub fn new(id: impl Into<String>, title: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: description.into(),
            command: None,
            risk: RiskLevel::Low,
        }
    }

    pub fn with_command(mut self, command: impl Into<String>) -> Self {
        self.command = Some(command.into());
        self
    }

    pub fn with_risk(mut self, risk: RiskLevel) -> Self {
        self.risk = risk;
        self
    }
}

/// Result of `Module::scan`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanResult {
    pub status: ModuleStatus,
    /// 0–100 for this module.
    pub score: u8,
    pub findings: Vec<Finding>,
    pub suggestions: Vec<Suggestion>,
    /// Free-form key/value pairs shown in the module card ("governor: powersave").
    pub details: BTreeMap<String, String>,
}

impl Default for ScanResult {
    fn default() -> Self {
        Self {
            status: ModuleStatus::Optimal,
            score: 100,
            findings: Vec::new(),
            suggestions: Vec::new(),
            details: BTreeMap::new(),
        }
    }
}

impl ScanResult {
    pub fn new(score: u8) -> Self {
        Self {
            status: ModuleStatus::from_score(score),
            score: score.min(100),
            ..Default::default()
        }
    }

    pub fn optimal(score: u8) -> Self {
        Self::new(score)
    }

    pub fn unsupported(reason: impl Into<String>) -> Self {
        Self {
            status: ModuleStatus::Unsupported,
            score: 100,
            details: BTreeMap::from([("unsupported".to_string(), reason.into())]),
            ..Default::default()
        }
    }

    pub fn with_finding(mut self, finding: Finding) -> Self {
        self.findings.push(finding);
        self.recompute_status();
        self
    }

    pub fn with_findings(mut self, findings: impl IntoIterator<Item = Finding>) -> Self {
        self.findings.extend(findings);
        self.recompute_status();
        self
    }

    pub fn with_suggestion(mut self, suggestion: Suggestion) -> Self {
        self.suggestions.push(suggestion);
        self
    }

    pub fn with_detail(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.details.insert(key.into(), value.into());
        self
    }

    /// A critical finding forces `Problem` even when the score looks fine.
    pub fn recompute_status(&mut self) {
        self.status = if self
            .findings
            .iter()
            .any(|finding| finding.severity == Severity::Critical)
        {
            ModuleStatus::Problem
        } else {
            ModuleStatus::from_score(self.score)
        };
    }

    pub fn worst_severity(&self) -> Option<Severity> {
        self.findings.iter().map(|f| f.severity).max()
    }
}

/// What kind of change was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    File,
    Sysctl,
    Package,
    Service,
    Kernel,
    Command,
    /// Per-user desktop setting (gsettings, kwriteconfig, …).
    Config,
}

/// A single applied change, shown in the UI log and written to the log file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppliedChange {
    pub kind: ChangeKind,
    /// File path, package name, unit name or command.
    pub target: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
}

impl AppliedChange {
    pub fn new(
        kind: ChangeKind,
        target: impl Into<String>,
        description: impl Into<String>,
    ) -> AppliedChange {
        Self {
            kind,
            target: target.into(),
            description: description.into(),
            before: None,
            after: None,
        }
    }

    pub fn with_values(mut self, before: impl Into<String>, after: impl Into<String>) -> Self {
        self.before = Some(before.into());
        self.after = Some(after.into());
        self
    }
}

/// Result of `Module::apply`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ApplyResult {
    pub changes: Vec<AppliedChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_id: Option<String>,
    pub requires_reboot: bool,
    pub messages: Vec<String>,
    pub dry_run: bool,
}

impl ApplyResult {
    pub fn new(dry_run: bool) -> Self {
        Self {
            dry_run,
            ..Default::default()
        }
    }

    pub fn with_change(mut self, change: AppliedChange) -> Self {
        self.changes.push(change);
        self
    }

    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.messages.push(message.into());
        self
    }

    pub fn with_backup(mut self, backup_id: Option<String>) -> Self {
        self.backup_id = backup_id;
        self
    }

    pub fn needs_reboot(mut self, requires: bool) -> Self {
        self.requires_reboot = requires;
        self
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn summary(&self) -> String {
        if self.dry_run {
            format!("dry-run: {} planned change(s)", self.changes.len())
        } else {
            format!("{} change(s) applied", self.changes.len())
        }
    }
}

/// Static metadata every module carries. Keeping it in one struct (instead of a
/// dozen `fn meta_*` methods per module) means concrete modules only implement
/// [`Module::meta`] plus the three async operations.
#[derive(Debug, Clone, Copy)]
pub struct ModuleMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: Category,
    pub risk: RiskLevel,
    pub bases: &'static [DistroBase],
    pub requires_root: bool,
    pub explanation: &'static str,
    /// False for read-only probes (benchmarks, AI, diagnostics).
    pub can_apply: bool,
}

impl ModuleMeta {
    pub const fn new(
        id: &'static str,
        name: &'static str,
        description: &'static str,
        category: Category,
        risk: RiskLevel,
    ) -> Self {
        Self {
            id,
            name,
            description,
            category,
            risk,
            bases: ALL_BASES,
            requires_root: true,
            explanation: "",
            can_apply: true,
        }
    }

    /// Probe-style module: never writes, never needs root.
    pub const fn read_only(mut self) -> Self {
        self.can_apply = false;
        self.requires_root = false;
        self
    }

    pub const fn without_root(mut self) -> Self {
        self.requires_root = false;
        self
    }

    pub const fn on_bases(mut self, bases: &'static [DistroBase]) -> Self {
        self.bases = bases;
        self
    }

    pub const fn explain(mut self, text: &'static str) -> Self {
        self.explanation = text;
        self
    }
}

/// The contract from the design document: scan → apply → rollback, plus the
/// metadata the GUI needs to render a card.
///
/// The descriptive accessors have defaults so that a module only has to provide
/// [`Module::meta`], [`Module::scan`], [`Module::apply`] and
/// [`Module::rollback`].
#[async_trait]
pub trait Module: Send + Sync {
    fn meta(&self) -> &ModuleMeta;

    /// Stable identifier (`"kernel"`, `"zram"`, `"gpu"`). Used by profiles,
    /// backups and the frontend translations.
    fn id(&self) -> &'static str {
        self.meta().id
    }

    fn name(&self) -> &str {
        self.meta().name
    }

    fn description(&self) -> &str {
        self.meta().description
    }

    fn category(&self) -> Category {
        self.meta().category
    }

    fn supported_bases(&self) -> &[DistroBase] {
        self.meta().bases
    }

    fn risk_level(&self) -> RiskLevel {
        self.meta().risk
    }

    fn requires_root(&self) -> bool {
        self.meta().requires_root
    }

    /// Shown by `--explain` and the GUI "why?" popover.
    fn explanation(&self) -> &str {
        self.meta().explanation
    }

    /// False for modules that can never be applied (benchmarks, AI, probes).
    fn can_apply(&self) -> bool {
        self.meta().can_apply
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult>;
    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult>;
    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()>;

    fn is_compatible(&self, ctx: &SystemContext) -> bool {
        self.supported_bases().contains(&ctx.distro.base)
    }

    /// Metadata projection used by the GUI/IPC.
    fn info(&self, ctx: &SystemContext) -> ModuleInfo {
        ModuleInfo {
            id: self.id().to_string(),
            name: self.name().to_string(),
            description: self.description().to_string(),
            category: self.category(),
            risk: self.risk_level(),
            requires_root: self.requires_root(),
            can_apply: self.can_apply(),
            compatible: self.is_compatible(ctx),
            supported_bases: self
                .supported_bases()
                .iter()
                .map(|base| base.id().to_string())
                .collect(),
            explanation: self.explanation().to_string(),
        }
    }
}

/// Static description of a module, used to render lists without scanning.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: Category,
    pub risk: RiskLevel,
    pub requires_root: bool,
    pub can_apply: bool,
    pub compatible: bool,
    pub supported_bases: Vec<String>,
    #[serde(default)]
    pub explanation: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_ids_round_trip() {
        for category in Category::all() {
            assert_eq!(Category::from_id(category.id()), Some(*category));
            assert!(!category.icon().is_empty());
            assert!(!category.label().is_empty());
        }
    }

    #[test]
    fn status_is_derived_from_score() {
        assert_eq!(ModuleStatus::from_score(100), ModuleStatus::Optimal);
        assert_eq!(ModuleStatus::from_score(90), ModuleStatus::Optimal);
        assert_eq!(ModuleStatus::from_score(75), ModuleStatus::CanImprove);
        assert_eq!(ModuleStatus::from_score(10), ModuleStatus::Problem);
    }

    #[test]
    fn critical_findings_force_problem_status() {
        let result = ScanResult::new(95)
            .with_finding(Finding::critical("nouveau in use", "no reclocking", "nouveau", "nvidia"));
        assert_eq!(result.status, ModuleStatus::Problem);
        assert_eq!(result.worst_severity(), Some(Severity::Critical));
    }

    #[test]
    fn unsupported_scan_keeps_the_reason() {
        let result = ScanResult::unsupported("no systemd");
        assert_eq!(result.status, ModuleStatus::Unsupported);
        assert_eq!(result.details["unsupported"], "no systemd");
    }

    #[test]
    fn apply_result_summarises_changes() {
        let result = ApplyResult::new(true)
            .with_change(AppliedChange::new(ChangeKind::Sysctl, "vm.swappiness", "tune"));
        assert!(result.summary().contains("dry-run"));
        assert!(!result.is_empty());
    }
}
