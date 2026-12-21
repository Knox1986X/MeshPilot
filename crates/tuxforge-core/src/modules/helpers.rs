//! Reusable module building blocks.
//!
//! Most optimizations follow one of five shapes: write sysctl drop-ins, install
//! packages, write a managed config file, toggle a systemd unit, or just probe
//! the system and report. Implementing those five once keeps every concrete
//! module small enough to audit — which matters, because these modules run as
//! root on somebody's only computer.

use std::collections::BTreeMap;

use async_trait::async_trait;

use crate::data;
use crate::error::Result;
use crate::modules::traits::{
    AppliedChange, ApplyResult, ChangeKind, Finding, Module, ModuleMeta, ModuleStatus, ScanResult,
    Severity, Suggestion,
};
use crate::SystemContext;

pub use crate::modules::traits::ModuleMeta;

/// `human_bytes` with a dash for "nothing here".
pub fn human_bytes_opt(bytes: u64) -> String {
    if bytes == 0 {
        "—".to_string()
    } else {
        crate::util::human_bytes(bytes)
    }
}

/// Read a live sysctl value (`vm.swappiness` → `/proc/sys/vm/swappiness`).
pub fn read_sysctl(ctx: &SystemContext, key: &str) -> Option<String> {
    let path = format!("/proc/sys/{}", key.replace('.', "/"));
    ctx.paths.read_trimmed(path)
}

pub(crate) fn normalise(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

// --------------------------------------------------------------------- sysctl

/// Applies one preset group from `data/sysctl_presets.yaml`.
pub struct SysctlModule {
    pub meta: ModuleMeta,
    pub group: &'static str,
    /// Per-profile overrides (`extra: {vm.max_map_count: 123}`).
    pub overrides: BTreeMap<String, String>,
}

impl SysctlModule {
    pub fn new(meta: ModuleMeta, group: &'static str) -> Self {
        Self {
            meta,
            group,
            overrides: BTreeMap::new(),
        }
    }

    pub fn with_overrides(mut self, overrides: BTreeMap<String, String>) -> Self {
        self.overrides = overrides;
        self
    }

    pub fn config_path(&self) -> String {
        format!("/etc/sysctl.d/90-tuxforge-{}.conf", self.meta.id)
    }

    /// Desired key/value pairs: group defaults merged with profile overrides.
    pub fn desired(&self) -> Vec<(String, String, Severity, String)> {
        let mut entries: Vec<(String, String, Severity, String)> = data::sysctl_presets()
            .group(self.group)
            .iter()
            .map(|entry| {
                (
                    entry.key.clone(),
                    entry.value.clone(),
                    entry.severity.into(),
                    entry.explain.clone(),
                )
            })
            .collect();
        for (key, value) in &self.overrides {
            match entries.iter_mut().find(|(existing, _, _, _)| existing == key) {
                Some(existing) => existing.1 = value.clone(),
                None => entries.push((
                    key.clone(),
                    value.clone(),
                    Severity::Info,
                    "Set by the active profile.".into(),
                )),
            }
        }
        entries
    }

    pub fn render(&self) -> String {
        let mut out = format!(
            "# Managed by TuxForge — do not edit by hand.\n# Roll back with: tuxforge rollback --module {}\n\n",
            self.meta.id
        );
        for (key, value, _, explain) in self.desired() {
            for line in explain.lines() {
                out.push_str("# ");
                out.push_str(line.trim());
                out.push('\n');
            }
            out.push_str(&format!("{key} = {value}\n\n"));
        }
        out
    }
}

#[async_trait]
impl Module for SysctlModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        if !self.is_compatible(ctx) {
            return Ok(ScanResult::unsupported(format!(
                "no sysctl preset for {}",
                ctx.distro.base
            )));
        }

        let mut result = ScanResult::new(0);
        let mut applicable = 0u32;
        let mut matched = 0u32;

        for (key, value, severity, explain) in self.desired() {
            let Some(live) = read_sysctl(ctx, &key) else {
                result
                    .details
                    .insert(key, "not available in this kernel".into());
                continue;
            };
            applicable += 1;
            result.details.insert(key.clone(), live.clone());
            if normalise(&live) == normalise(&value) {
                matched += 1;
            } else {
                let mut finding =
                    Finding::new(severity, format!("{key} = {live}"), explain, live, value);
                if ctx.explain {
                    finding = finding.with_explain(format!(
                        "TuxForge writes this to {}",
                        self.config_path()
                    ));
                }
                result.findings.push(finding);
            }
        }

        result.score = if applicable == 0 {
            100
        } else {
            (matched * 100 / applicable) as u8
        };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if !self.is_compatible(ctx) {
            return Ok(result.with_message(format!("{} is not supported here", self.meta.id)));
        }

        let path = self.config_path();
        let contents = self.render();
        let current = ctx.paths.read(&path).unwrap_or_default();
        if normalise(&current) == normalise(&contents) {
            return Ok(result.with_message("already applied"));
        }

        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            &format!("{} sysctl drop-in", self.meta.name),
            &[path.clone()],
        )?;
        ctx.write_file_for(dry_run, self.meta.id, &path, &contents)?;

        if !dry_run {
            ctx.run_checked(
                self.meta.id,
                crate::executor::Command::new("sysctl")
                    .arg("--system")
                    .sudo(true)
                    .describe("sysctl --system"),
            )
            .await?;
        }

        let applied = contents
            .lines()
            .filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty())
            .count();
        result.changes.push(
            AppliedChange::new(
                ChangeKind::Sysctl,
                path,
                format!("applied the '{}' sysctl preset", self.group),
            )
            .with_values("untuned", format!("{applied} tuned keys")),
        );
        if ctx.explain {
            result.messages.push(self.meta.explanation.to_string());
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if !ctx.dry_run && ctx.executor.program_exists("sysctl") {
            ctx.run_checked(
                self.meta.id,
                crate::executor::Command::new("sysctl")
                    .arg("--system")
                    .sudo(true)
                    .describe("sysctl --system (rollback)"),
            )
            .await?;
        }
        Ok(())
    }
}

// ------------------------------------------------------------------- packages

/// Installs one or more logical package keys from `package_map.yaml`.
pub struct PackageSetModule {
    pub meta: ModuleMeta,
    pub keys: &'static [&'static str],
    pub requires_reboot: bool,
    /// Optional extra check: a file that proves the feature works.
    pub marker_path: Option<&'static str>,
}

impl PackageSetModule {
    pub fn new(meta: ModuleMeta, keys: &'static [&'static str]) -> Self {
        Self {
            meta,
            keys,
            requires_reboot: false,
            marker_path: None,
        }
    }

    pub fn with_reboot(mut self, requires_reboot: bool) -> Self {
        self.requires_reboot = requires_reboot;
        self
    }

    pub fn with_marker(mut self, path: &'static str) -> Self {
        self.marker_path = Some(path);
        self
    }

    /// Logical key → (resolved packages, any installed?).
    async fn survey(&self, ctx: &SystemContext) -> Result<Vec<(String, Vec<String>, bool)>> {
        let mut out = Vec::new();
        for key in self.keys {
            let packages = ctx.package_manager.resolve(key);
            let mut installed = false;
            for package in &packages {
                if ctx.package_manager.is_installed(package).await? {
                    installed = true;
                    break;
                }
            }
            out.push(((*key).to_string(), packages, installed));
        }
        Ok(out)
    }

    /// Missing packages, sorted and de-duplicated.
    async fn missing(&self, ctx: &SystemContext) -> Result<Vec<String>> {
        let mut missing: Vec<String> = Vec::new();
        for (_, packages, installed) in self.survey(ctx).await? {
            if !installed {
                missing.extend(packages);
            }
        }
        missing.sort();
        missing.dedup();
        Ok(missing)
    }
}

#[async_trait]
impl Module for PackageSetModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        if !self.is_compatible(ctx) {
            return Ok(ScanResult::unsupported(format!("not for {}", ctx.distro.base)));
        }
        let survey = self.survey(ctx).await?;
        let installed = survey.iter().filter(|(_, _, ok)| *ok).count();
        let mut result = ScanResult::new(ratio_score(installed, survey.len()));

        for (key, packages, ok) in &survey {
            if packages.is_empty() {
                result
                    .details
                    .insert(key.clone(), "no package mapped for this distro".into());
                continue;
            }
            result.details.insert(key.clone(), packages.join(", "));
            if !*ok {
                result.findings.push(Finding::warning(
                    format!("{key} is not installed"),
                    self.meta.description,
                    "missing".to_string(),
                    ctx.package_manager.install_preview(packages),
                ));
            }
        }
        if let Some(marker) = self.marker_path {
            result
                .details
                .insert("feature available".into(), ctx.paths.exists(marker).to_string());
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let to_install = self.missing(ctx).await?;
        if to_install.is_empty() {
            return Ok(result.with_message("all packages already installed"));
        }

        let plan = ctx.package_manager.install_preview(&to_install);
        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            &format!("{} package installation", self.meta.name),
            &[],
        )?;

        if dry_run {
            result.messages.push(format!("would run: {plan}"));
        } else {
            let output = ctx.package_manager.install(&to_install).await?;
            if !output.success() {
                return Err(crate::Error::Command {
                    program: plan,
                    status: output.status,
                    stderr: output.stderr.trim().to_string(),
                });
            }
            if let Some(id) = &result.backup_id {
                ctx.backups.note_packages(id, &to_install)?;
                ctx.backups.note_command(id, &plan)?;
            }
        }

        result.requires_reboot = self.requires_reboot;
        result.changes.push(AppliedChange::new(
            ChangeKind::Package,
            to_install.join(" "),
            format!("installed packages for {}", self.meta.name),
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        let record = ctx.backups.get(backup_id)?;
        if record.installed_packages.is_empty() {
            return Ok(());
        }
        let output = ctx
            .package_manager
            .remove(&record.installed_packages)
            .await?;
        if !output.success() && !ctx.dry_run {
            tracing::warn!(
                target: "tuxforge::rollback",
                "removing packages failed: {}",
                output.stderr.trim()
            );
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- config file

/// Writes a fully managed configuration file.
pub struct ConfigFileModule {
    pub meta: ModuleMeta,
    pub path: &'static str,
    pub render: fn(&SystemContext) -> String,
    pub requires_reboot: bool,
    /// Optional systemd unit to reload after writing.
    pub reload_unit: Option<&'static str>,
}

impl ConfigFileModule {
    pub fn new(
        meta: ModuleMeta,
        path: &'static str,
        render: fn(&SystemContext) -> String,
    ) -> Self {
        Self {
            meta,
            path,
            render,
            requires_reboot: false,
            reload_unit: None,
        }
    }

    pub fn with_reload(mut self, unit: &'static str) -> Self {
        self.reload_unit = Some(unit);
        self
    }

    pub fn with_reboot(mut self) -> Self {
        self.requires_reboot = true;
        self
    }

    fn effective_lines(contents: &str) -> usize {
        contents
            .lines()
            .filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty())
            .count()
    }
}

#[async_trait]
impl Module for ConfigFileModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let desired = (self.render)(ctx);
        let expected = Self::effective_lines(&desired);
        let mut result = ScanResult::new(100);
        result.details.insert("path".into(), self.path.to_string());

        match ctx.paths.read(self.path) {
            None => {
                result = ScanResult::new(0).with_finding(Finding::warning(
                    format!("{} does not exist", self.path),
                    self.meta.description,
                    "absent".to_string(),
                    "managed file".to_string(),
                ));
            }
            Some(current) => {
                let present = Self::effective_lines(&current);
                result.details.insert("settings".into(), present.to_string());
                if normalise(&current) != normalise(&desired) {
                    let score = ratio_score(present.min(expected), expected.max(1));
                    result = ScanResult::new(score).with_finding(Finding::info(
                        format!("{} is not fully tuned", self.path),
                        self.meta.description,
                        format!("{present} settings"),
                        format!("{expected} settings"),
                    ));
                }
            }
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let contents = (self.render)(ctx);
        let mut result = ApplyResult::new(dry_run);
        let current = ctx.paths.read(self.path).unwrap_or_default();
        if normalise(&current) == normalise(&contents) {
            return Ok(result.with_message("configuration already up to date"));
        }

        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            &format!("{} configuration", self.meta.name),
            &[self.path.to_string()],
        )?;
        ctx.write_file_for(dry_run, self.meta.id, self.path, &contents)?;

        if let Some(unit) = self.reload_unit {
            if !dry_run && ctx.executor.program_exists("systemctl") {
                let _ = ctx
                    .run_checked(self.meta.id, ctx.systemctl("try-reload-or-restart", unit))
                    .await;
            }
        }

        result.requires_reboot = self.requires_reboot;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            self.path,
            format!("wrote {}", self.meta.name),
        ));
        if ctx.explain {
            result.messages.push(self.meta.explanation.to_string());
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if let (Some(unit), false) = (self.reload_unit, ctx.dry_run) {
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("try-reload-or-restart", unit))
                .await;
        }
        Ok(())
    }
}

// -------------------------------------------------------------------- systemd

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitAction {
    Enable,
    Disable,
}

/// Enables or disables a set of systemd units (services or timers).
pub struct UnitModule {
    pub meta: ModuleMeta,
    pub units: &'static [&'static str],
    pub action: UnitAction,
}

impl UnitModule {
    pub fn enable(meta: ModuleMeta, units: &'static [&'static str]) -> Self {
        Self {
            meta,
            units,
            action: UnitAction::Enable,
        }
    }

    pub fn disable(meta: ModuleMeta, units: &'static [&'static str]) -> Self {
        Self {
            meta,
            units,
            action: UnitAction::Disable,
        }
    }
}

#[async_trait]
impl Module for UnitModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        if !ctx.distro.init.has_systemd() {
            return Ok(ScanResult::unsupported("systemd is not the init system"));
        }
        let mut result = ScanResult::new(100);
        let mut wrong = 0u32;
        let want = self.action == UnitAction::Enable;

        for unit in self.units {
            let enabled = ctx.unit_enabled(unit).await.unwrap_or(false);
            result.details.insert(
                (*unit).to_string(),
                if enabled { "enabled" } else { "disabled" }.into(),
            );
            if enabled != want {
                wrong += 1;
                let (current, recommended) = if want {
                    ("disabled", "enabled")
                } else {
                    ("enabled", "disabled")
                };
                result.findings.push(Finding::info(
                    format!("{unit} is {current}"),
                    self.meta.description,
                    current.to_string(),
                    recommended.to_string(),
                ));
            }
        }
        result.score = ratio_score(self.units.len().saturating_sub(wrong as usize), self.units.len());
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if !ctx.distro.init.has_systemd() {
            return Ok(result.with_message("systemd is not available"));
        }
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, &format!("{} units", self.meta.name), &[])?;

        for unit in self.units {
            let verb = match self.action {
                UnitAction::Enable => "enable",
                UnitAction::Disable => "disable",
            };
            let command = ctx.systemctl(verb, unit).arg("--now");
            if let Err(err) = ctx.run_checked(self.meta.id, command).await {
                if !dry_run {
                    result.messages.push(format!("{unit}: {err}"));
                    continue;
                }
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::Service,
                (*unit).to_string(),
                match self.action {
                    UnitAction::Enable => "enabled",
                    UnitAction::Disable => "disabled",
                },
            ));
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        let verb = match self.action {
            UnitAction::Enable => "disable",
            UnitAction::Disable => "enable",
        };
        for unit in self.units {
            let _ = ctx.run(self.meta.id, ctx.systemctl(verb, unit).arg("--now")).await;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------- probe

type ProbeFn = Box<dyn Fn(&SystemContext) -> Result<ScanResult> + Send + Sync>;

/// Read-only module: reports findings, never changes anything.
pub struct ProbeModule {
    pub meta: ModuleMeta,
    probe: ProbeFn,
}

impl ProbeModule {
    pub fn new<F>(meta: ModuleMeta, probe: F) -> Self
    where
        F: Fn(&SystemContext) -> Result<ScanResult> + Send + Sync + 'static,
    {
        Self {
            meta: meta.read_only(),
            probe: Box::new(probe),
        }
    }
}

#[async_trait]
impl Module for ProbeModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        (self.probe)(ctx)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let scan = (self.probe)(ctx)?;
        Ok(ApplyResult::new(dry_run)
            .with_message("read-only module — follow the suggestions manually")
            .with_message(format!("current status: {}", scan.status.id())))
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

// -------------------------------------------------------------------- helpers

/// Percentage of `total` items that are already correct (100 when empty).
pub fn ratio_score(correct: usize, total: usize) -> u8 {
    if total == 0 {
        100
    } else {
        ((correct * 100) / total).min(100) as u8
    }
}

/// Convenience for modules that simply do not apply to a distribution.
pub fn unsupported_status(ctx: &SystemContext, what: &str) -> ScanResult {
    ScanResult::unsupported(format!("{what} ({})", ctx.distro.base))
}

/// Status for a scan with no findings but a non-perfect score.
pub fn status_for(score: u8) -> ModuleStatus {
    ModuleStatus::from_score(score)
}

/// Render a `# comment` header used by every managed file.
pub fn managed_header(module: &str, title: &str) -> String {
    format!(
        "# {title}\n# Managed by TuxForge ({module}). Roll back with: tuxforge rollback --module {module}\n\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::traits::{Category, RiskLevel};
    use crate::testing;

    fn kernel_module() -> SysctlModule {
        SysctlModule::new(
            ModuleMeta::new(
                "kernel",
                "Kernel tuning",
                "sysctl preset",
                Category::Performance,
                RiskLevel::Low,
            )
            .explain("Tuned sysctls reduce stutter and latency."),
            "performance",
        )
    }

    #[tokio::test]
    async fn sysctl_scan_reports_mismatches() {
        let (_dir, ctx) = testing::temp_system(testing::FEDORA_OS_RELEASE);
        let result = kernel_module().scan(&ctx).await.unwrap();
        assert!(result.score < 100);
        assert!(result.findings.iter().any(|f| f.title.contains("vm.swappiness")));
        assert_eq!(result.details.get("vm.swappiness").map(String::as_str), Some("60"));
        assert!(result.details.contains_key("kernel.nmi_watchdog"));
    }

    #[tokio::test]
    async fn sysctl_apply_is_idempotent_and_dry_run_safe() {
        let (dir, ctx) = testing::temp_system(testing::FEDORA_OS_RELEASE);
        let module = kernel_module();
        let path = dir.path().join("etc/sysctl.d/90-tuxforge-kernel.conf");

        let dry = module.apply(&ctx, true).await.unwrap();
        assert!(dry.dry_run);
        assert!(!path.exists(), "dry run must not write");

        let applied = module.apply(&ctx, false).await.unwrap();
        assert_eq!(applied.changes.len(), 1);
        let contents = std::fs::read_to_string(&path).unwrap();
        assert!(contents.contains("vm.swappiness = 10"));
        assert!(contents.contains("Managed by TuxForge"));

        let second = module.apply(&ctx, false).await.unwrap();
        assert!(second.is_empty(), "second apply must be a no-op");
    }

    #[tokio::test]
    async fn sysctl_rollback_removes_the_drop_in() {
        let (dir, ctx) = testing::temp_system(testing::FEDORA_OS_RELEASE);
        let module = kernel_module();
        let applied = module.apply(&ctx, false).await.unwrap();
        let id = applied.backup_id.expect("backup id");
        module.rollback(&ctx, &id).await.unwrap();
        assert!(!dir
            .path()
            .join("etc/sysctl.d/90-tuxforge-kernel.conf")
            .exists());
    }

    #[tokio::test]
    async fn config_file_modules_write_and_restore() {
        let (dir, ctx) = testing::temp_system(testing::UBUNTU_OS_RELEASE);
        let module = ConfigFileModule::new(
            ModuleMeta::new(
                "demo",
                "Demo",
                "demo module",
                Category::Performance,
                RiskLevel::Low,
            ),
            "/etc/demo.conf",
            |_ctx| "# demo\nkey = value\n".to_string(),
        );
        let scan = module.scan(&ctx).await.unwrap();
        assert_eq!(scan.score, 0);
        let applied = module.apply(&ctx, false).await.unwrap();
        let path = dir.path().join("etc/demo.conf");
        assert!(std::fs::read_to_string(&path).unwrap().contains("key = value"));
        module.rollback(&ctx, applied.backup_id.as_deref().unwrap()).await.unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn render_contains_every_desired_key() {
        let module = kernel_module();
        let rendered = module.render();
        for (key, value, _, _) in module.desired() {
            assert!(rendered.contains(&format!("{key} = {value}")), "{key} missing");
        }
        let mut extra = BTreeMap::new();
        extra.insert("vm.max_map_count".to_string(), "1048576".to_string());
        let with_overrides = module.with_overrides(extra);
        assert!(with_overrides.render().contains("vm.max_map_count = 1048576"));
    }

    #[tokio::test]
    async fn probe_modules_never_write() {
        let (dir, ctx) = testing::temp_system(testing::ARCH_OS_RELEASE);
        let probe = ProbeModule::new(
            ModuleMeta::new(
                "probe",
                "Probe",
                "read only",
                Category::Maintenance,
                RiskLevel::Safe,
            ),
            |ctx: &SystemContext| {
                let found = ctx.paths.exists("/etc/os-release");
                Ok(ScanResult::new(if found { 100 } else { 0 })
                    .with_detail("os-release", found.to_string()))
            },
        );
        assert!(!probe.can_apply());
        assert_eq!(probe.scan(&ctx).await.unwrap().score, 100);
        assert!(probe.apply(&ctx, false).await.unwrap().changes.is_empty());
        assert!(!dir.path().join("etc/never.conf").exists());
    }

    #[test]
    fn ratio_score_never_exceeds_100() {
        assert_eq!(ratio_score(0, 0), 100);
        assert_eq!(ratio_score(1, 2), 50);
        assert_eq!(ratio_score(9, 2), 100);
    }
}
