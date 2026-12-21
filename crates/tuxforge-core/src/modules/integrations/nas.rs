//! `nas` — SMB/NFS client setup and discovered shares.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::PackageSetModule;
use crate::modules::traits::{
    ApplyResult, Category, Finding, Module, ModuleMeta, RiskLevel, ScanResult, Suggestion,
};
use crate::SystemContext;

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "nas",
            "NAS client",
            "SMB and NFS client tools plus Avahi so network shares are discoverable.",
            Category::Integrations,
            RiskLevel::Low,
        )
        .explain(
            "Most NAS boxes speak SMB and advertise over mDNS. With smbclient, nfs-common and \
             Avahi installed, file managers can browse them without manual configuration.",
        ),
        &["smbclient", "nfs_utils", "avahi"],
    )
}

pub struct NasProbe {
    meta: ModuleMeta,
}

impl NasProbe {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "nas_mounts",
                "Mounted shares",
                "Lists CIFS/NFS mounts from /proc/mounts.",
                Category::Integrations,
                RiskLevel::Safe,
            )
            .read_only(),
        }
    }
}

impl Default for NasProbe {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for NasProbe {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let mounts = ctx.paths.read("/proc/mounts").unwrap_or_default();
        let shares: Vec<&str> = mounts
            .lines()
            .filter(|line| {
                let fstype = line.split_whitespace().nth(2).unwrap_or_default();
                matches!(fstype, "cifs" | "smb3" | "nfs" | "nfs4")
            })
            .collect();

        let mut result = ScanResult::new(if shares.is_empty() { 70 } else { 100 });
        for share in &shares {
            let mut fields = share.split_whitespace();
            let device = fields.next().unwrap_or_default();
            let mountpoint = fields.next().unwrap_or_default();
            result
                .details
                .insert(device.to_string(), mountpoint.to_string());
        }
        if shares.is_empty() {
            result.findings.push(Finding::info(
                "no network shares mounted",
                "Nothing from your NAS is mounted right now.",
                "none",
                "SMB/NFS mount".to_string(),
            ));
            result.suggestions.push(
                Suggestion::new(
                    "mount-nas",
                    "Mount a share",
                    "Add an fstab entry with `credentials=` (mode 0600) instead of putting a \
                     password in the options field.",
                )
                .with_command("sudo mount -t cifs //nas.local/share /mnt/share -o credentials=/etc/cifs.cred"),
            );
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, _ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        Ok(ApplyResult::new(dry_run)
            .with_message("mounting shares needs credentials — follow the suggestion"))
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(NasProbe::new())]
}
