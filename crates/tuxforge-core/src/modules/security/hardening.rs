//! `hardening` — sysctl hardening plus AppArmor status.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::SysctlModule;
use crate::modules::traits::{
    ApplyResult, Category, Finding, Module, ModuleMeta, RiskLevel, ScanResult, Severity,
};
use crate::SystemContext;

pub fn sysctl() -> SysctlModule {
    SysctlModule::new(
        ModuleMeta::new(
            "hardening",
            "Kernel hardening",
            "kptr_restrict, dmesg_restrict, ptrace_scope, protected hardlinks/symlinks, \
             unprivileged BPF and ASLR.",
            Category::Security,
            RiskLevel::Low,
        )
        .explain(
            "These are the sysctls every distribution security guide recommends. They \
             do not slow anything down measurably, but they close entire classes of \
             local privilege-escalation exploits.",
        ),
        "security",
    )
}

/// `apparmor` — mandatory access control status.
pub struct AppArmorModule {
    meta: ModuleMeta,
}

impl AppArmorModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "apparmor",
                "AppArmor",
                "Checks that AppArmor (or SELinux) is enforcing and that profiles are loaded.",
                Category::Security,
                RiskLevel::Low,
            )
            .explain(
                "Mandatory access control confines a compromised application to the files \
                 it is supposed to touch. Even 'complain' mode is better than nothing, and \
                 enforcing is what actually stops an exploit.",
            ),
        }
    }
}

impl Default for AppArmorModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for AppArmorModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let selinux = ctx.paths.exists("/sys/fs/selinux/enforce");
        let aa_state = ctx
            .paths
            .read_trimmed("/sys/module/apparmor/parameters/enabled")
            .unwrap_or_default();
        let profiles = ctx
            .paths
            .read("/sys/kernel/security/apparmor/profiles")
            .map(|contents| contents.lines().count())
            .unwrap_or(0);

        let mut result = ScanResult::new(0);
        result
            .details
            .insert("apparmor enabled".into(), aa_state.clone());
        result.details.insert("profiles".into(), profiles.to_string());
        result
            .details
            .insert("selinux".into(), selinux.to_string());

        if selinux {
            let enforcing = ctx
                .paths
                .read_trimmed("/sys/fs/selinux/enforce")
                .map(|value| value == "1")
                .unwrap_or(false);
            result.details.insert("selinux enforcing".into(), enforcing.to_string());
            result.score = if enforcing { 100 } else { 50 };
            if !enforcing {
                result.findings.push(Finding::new(
                    Severity::Warning,
                    "SELinux is permissive",
                    "Permissive mode logs violations but does not block them.",
                    "permissive",
                    "enforcing",
                ));
            }
        } else if aa_state == "Y" || aa_state == "1" {
            result.score = if profiles > 5 { 100 } else { 70 };
            if profiles <= 5 {
                result.findings.push(Finding::new(
                    Severity::Info,
                    "few AppArmor profiles loaded",
                    "Install the distribution's profile package to confine common daemons.",
                    format!("{profiles} profiles"),
                    "> 20 profiles".to_string(),
                ));
            }
        } else {
            result.findings.push(Finding::new(
                Severity::Warning,
                "no mandatory access control",
                "Neither AppArmor nor SELinux is active.",
                "none",
                "AppArmor enforcing",
            ));
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let packages = ctx.package_manager.resolve("apparmor");
        let mut result = ApplyResult::new(dry_run);
        if dry_run {
            result
                .messages
                .push(ctx.package_manager.install_preview(&packages));
            return Ok(result);
        }
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "apparmor", &[])?;
        if !packages.is_empty() {
            ctx.package_manager.install(&packages).await?;
            if let Some(id) = &result.backup_id {
                ctx.backups.note_packages(id, &packages)?;
            }
        }
        let _ = ctx
            .run_checked(self.meta.id, ctx.systemctl("enable", "apparmor").arg("--now"))
            .await;
        result.requires_reboot = true;
        result.messages.push(
            "AppArmor needs `apparmor=1 security=apparmor` on the kernel command line to \
             start automatically"
                .into(),
        );
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        let record = ctx.backups.get(backup_id)?;
        if !record.installed_packages.is_empty() {
            let _ = ctx.package_manager.remove(&record.installed_packages).await;
        }
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(sysctl()), Box::new(AppArmorModule::new())]
}
