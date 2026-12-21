//! `fingerprint` — libfprint + PAM integration.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::drivers::{DeviceType, DriverModule};
use crate::modules::helpers::ratio_score;
use crate::modules::traits::{
    ApplyResult, Category, Finding, Module, ModuleMeta, RiskLevel, ScanResult, Suggestion,
};
use crate::SystemContext;

/// PAM files that need `pam_fprintd.so` for login or sudo.
const PAM_FILES: &[&str] = &["/etc/pam.d/system-auth", "/etc/pam.d/sudo", "/etc/pam.d/gdm-password", "/etc/pam.d/sddm"];

pub struct PamIntegrationModule {
    meta: ModuleMeta,
}

impl PamIntegrationModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "fingerprint_pam",
                "Fingerprint login (PAM)",
                "Checks whether fprintd is installed and whether the PAM stack can \
                 actually use the sensor for login or sudo.",
                Category::Drivers,
                RiskLevel::Medium,
            )
            .explain(
                "A working sensor is useless until PAM asks fprintd for a fingerprint. \
                 TuxForge reports which PAM service files are wired up and explains the \
                 one-line change instead of editing PAM for you — a broken PAM stack can \
                 lock you out of your own machine.",
            ),
        }
    }
}

impl Default for PamIntegrationModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for PamIntegrationModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let fprintd = ctx.executor.program_exists("fprintd-enroll")
            || ctx.executor.program_exists("fprintd-list")
            || ctx.paths.exists("/usr/lib/fprintd");
        let enrolled = ctx
            .paths
            .read("/var/lib/fprint/storage/version")
            .is_some()
            || !ctx.paths.list("/var/lib/fprint").is_empty();
        let mut wired = Vec::new();
        for file in PAM_FILES {
            if ctx
                .paths
                .read(file)
                .map(|contents| contents.contains("pam_fprintd"))
                .unwrap_or(false)
            {
                wired.push((*file).to_string());
            }
        }

        let mut result = ScanResult::new(0);
        result.details.insert("fprintd".into(), fprintd.to_string());
        result
            .details
            .insert("enrolled fingerprints".into(), enrolled.to_string());
        result.details.insert(
            "pam".into(),
            if wired.is_empty() {
                "not wired".into()
            } else {
                wired.join(", ")
            },
        );

        if !fprintd {
            result.findings.push(Finding::info(
                "fprintd is not installed",
                "Install libfprint/fprintd to use the fingerprint reader.",
                "absent",
                "installed",
            ));
        } else if !enrolled {
            result.findings.push(Finding::info(
                "no fingerprint enrolled",
                "Run `fprintd-enroll` once to register a finger.",
                "none",
                "at least one finger",
            ));
            result.suggestions.push(
                Suggestion::new(
                    "fprintd-enroll",
                    "Enrol a fingerprint",
                    "fprintd-enroll asks for your password and stores the template in \
                     /var/lib/fprint.",
                )
                .with_command("fprintd-enroll"),
            );
        } else if wired.is_empty() {
            result.findings.push(Finding::warning(
                "PAM does not use fprintd",
                "Add `auth sufficient pam_fprintd.so` to /etc/pam.d/system-auth (or the \
                 relevant service file) to log in with your finger.",
                "not wired",
                "pam_fprintd.so in the auth stack",
            ));
        }

        let good = fprintd as usize + enrolled as usize + (!wired.is_empty()) as usize;
        result.score = ratio_score(good, 3);
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, _ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        Ok(ApplyResult::new(dry_run)
            .with_message("PAM changes are intentionally manual — run `fprintd-enroll` and edit /etc/pam.d yourself"))
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(DriverModule::new(DeviceType::Fingerprint)),
        Box::new(PamIntegrationModule::new()),
    ]
}
