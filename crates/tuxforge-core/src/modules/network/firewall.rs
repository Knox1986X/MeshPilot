//! `firewall` — ufw / firewalld / nftables detection and a safe default policy.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirewallBackend {
    Ufw,
    Firewalld,
    Nftables,
    None,
}

impl FirewallBackend {
    pub fn id(&self) -> &'static str {
        match self {
            FirewallBackend::Ufw => "ufw",
            FirewallBackend::Firewalld => "firewalld",
            FirewallBackend::Nftables => "nftables",
            FirewallBackend::None => "none",
        }
    }
}

pub fn detect_backend(ctx: &SystemContext) -> FirewallBackend {
    if ctx.executor.program_exists("ufw") {
        FirewallBackend::Ufw
    } else if ctx.executor.program_exists("firewall-cmd") {
        FirewallBackend::Firewalld
    } else if ctx.executor.program_exists("nft") {
        FirewallBackend::Nftables
    } else {
        FirewallBackend::None
    }
}

pub const NFT_TABLE: &str = "/etc/nftables.d/90-tuxforge.nft";

pub struct FirewallModule {
    meta: ModuleMeta,
}

impl FirewallModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "firewall",
                "Firewall",
                "Ensures exactly one packet filter is installed, enabled and set to \
                 deny incoming traffic while allowing SSH.",
                Category::Security,
                RiskLevel::Medium,
            )
            .explain(
                "A machine with no firewall accepts every connection on every port. \
                 TuxForge enables the firewall the distribution already ships, keeps \
                 incoming traffic closed and opens only SSH so you do not lock \
                 yourself out over the network.",
            ),
        }
    }

    fn nft_rules() -> String {
        managed_header("firewall", "nftables base ruleset (TuxForge)") +
            "table inet tuxforge {\n\
             \tchain input {\n\
             \t\ttype filter hook input priority 0; policy drop;\n\
             \t\tct state established,related accept\n\
             \t\tiif lo accept\n\
             \t\tip protocol icmp accept\n\
             \t\tip6 nexthdr icmpv6 accept\n\
             \t\ttcp dport 22 accept\n\
             \t}\n\
             \tchain forward {\n\
             \t\ttype filter hook forward priority 0; policy drop;\n\
             \t}\n\
             }\n"
    }
}

impl Default for FirewallModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for FirewallModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let backend = detect_backend(ctx);
        let mut result = ScanResult::new(0);
        result.details.insert("backend".into(), backend.id().into());
        if backend == FirewallBackend::None {
            result.findings.push(Finding::critical(
                "no firewall installed",
                "Nothing filters incoming connections.",
                "none",
                "ufw / firewalld / nftables",
            ));
            result.recompute_status();
            return Ok(result);
        }

        let active = match backend {
            FirewallBackend::Ufw => {
                if ctx.dry_run {
                    ctx.unit_active("ufw").await.unwrap_or(false)
                } else {
                    let output = ctx
                        .executor
                        .run(Command::new("ufw").arg("status").describe("ufw status"))
                        .await?;
                    output.stdout.to_ascii_lowercase().contains("status: active")
                }
            }
            FirewallBackend::Firewalld => ctx.unit_active("firewalld").await.unwrap_or(false),
            FirewallBackend::Nftables => ctx.paths.exists(NFT_TABLE) || ctx.unit_active("nftables").await.unwrap_or(false),
            FirewallBackend::None => false,
        };
        result.details.insert("active".into(), active.to_string());

        if !active {
            result.findings.push(Finding::critical(
                format!("{} is installed but inactive", backend.id()),
                "An inactive firewall accepts every incoming connection.",
                "inactive",
                "active",
            ));
        }
        result.score = if active { 100 } else { 20 };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let backend = detect_backend(ctx);
        let mut result = ApplyResult::new(dry_run);
        if backend == FirewallBackend::None {
            let packages = ctx.package_manager.resolve("ufw");
            if dry_run {
                result
                    .messages
                    .push(ctx.package_manager.install_preview(&packages));
                return Ok(result);
            }
            ctx.package_manager.install(&packages).await?;
            result.changes.push(AppliedChange::new(
                ChangeKind::Package,
                packages.join(" "),
                "installed ufw (no firewall was present)",
            ));
        }

        match detect_backend(ctx) {
            FirewallBackend::Ufw => {
                if !dry_run {
                    ctx.run_checked(
                        self.meta.id,
                        Command::new("ufw")
                            .arg("default")
                            .arg("deny")
                            .arg("incoming")
                            .sudo(true)
                            .describe("ufw default deny incoming"),
                    )
                    .await?;
                    ctx.run_checked(
                        self.meta.id,
                        Command::new("ufw")
                            .arg("default")
                            .arg("allow")
                            .arg("outgoing")
                            .sudo(true)
                            .describe("ufw default allow outgoing"),
                    )
                    .await?;
                    // Keep SSH open so `apply` over SSH cannot lock you out.
                    let _ = ctx
                        .run(
                            self.meta.id,
                            Command::new("ufw").arg("allow").arg("ssh").sudo(true),
                        )
                        .await;
                    ctx.run_checked(
                        self.meta.id,
                        Command::new("ufw")
                            .arg("--force")
                            .arg("enable")
                            .sudo(true)
                            .describe("ufw enable"),
                    )
                    .await?;
                }
                result.changes.push(AppliedChange::new(
                    ChangeKind::Service,
                    "ufw",
                    "deny incoming / allow outgoing, SSH allowed, firewall enabled",
                ));
            }
            FirewallBackend::Firewalld => {
                if !dry_run {
                    let _ = ctx
                        .run_checked(
                            self.meta.id,
                            ctx.systemctl("enable", "firewalld").arg("--now"),
                        )
                        .await;
                    let _ = ctx
                        .run(
                            self.meta.id,
                            Command::new("firewall-cmd")
                                .arg("--permanent")
                                .arg("--set-default-zone=public")
                                .sudo(true),
                        )
                        .await;
                    let _ = ctx
                        .run(
                            self.meta.id,
                            Command::new("firewall-cmd").arg("--reload").sudo(true),
                        )
                        .await;
                }
                result.changes.push(AppliedChange::new(
                    ChangeKind::Service,
                    "firewalld",
                    "public zone as default, service enabled",
                ));
            }
            FirewallBackend::Nftables | FirewallBackend::None => {
                result.backup_id = ctx.snapshot_for(
                    dry_run,
                    self.meta.id,
                    "nftables base ruleset",
                    &[NFT_TABLE.to_string()],
                )?;
                ctx.write_file_for(dry_run, self.meta.id, NFT_TABLE, &Self::nft_rules())?;
                if !dry_run {
                    let _ = ctx
                        .run_checked(self.meta.id, ctx.systemctl("enable", "nftables").arg("--now"))
                        .await;
                }
                result.changes.push(AppliedChange::new(
                    ChangeKind::File,
                    NFT_TABLE,
                    "base ruleset: drop incoming, allow established/lo/icmp/ssh",
                ));
            }
        }

        result.messages.push(
            "if you use other services (HTTP, Samba, RDP) open their ports manually".into(),
        );
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        let record = ctx.backups.get(backup_id)?;
        if !record.entries.is_empty() {
            ctx.backups.restore(backup_id, &ctx.paths)?;
        }
        if !ctx.dry_run {
            let _ = ctx
                .run(
                    self.meta.id,
                    Command::new("ufw").arg("disable").sudo(true),
                )
                .await;
        }
        Ok(())
    }
}

pub fn module() -> FirewallModule {
    FirewallModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
