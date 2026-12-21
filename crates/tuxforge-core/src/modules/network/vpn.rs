//! `vpn` — WireGuard / OpenVPN discovery and one-click activation.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Suggestion,
};
use crate::SystemContext;

pub const WG_DIR: &str = "/etc/wireguard";

pub struct VpnModule {
    meta: ModuleMeta,
}

impl VpnModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "vpn",
                "VPN",
                "Finds WireGuard configurations in /etc/wireguard and enables the \
                 matching wg-quick unit. Never stores or prints private keys.",
                Category::Network,
                RiskLevel::Low,
            )
            .explain(
                "A WireGuard interface is one systemd unit away from being always-on. \
                 TuxForge only *uses* configurations you already created — it never \
                 generates keys or uploads anything, so your private keys stay where \
                 they are.",
            ),
        }
    }

    /// Interface names found in `/etc/wireguard` (without `.conf`).
    pub fn interfaces(ctx: &SystemContext) -> Vec<String> {
        ctx.paths
            .list(WG_DIR)
            .into_iter()
            .filter_map(|path| {
                let name = path.rsplit('/').next()?.to_string();
                name.strip_suffix(".conf").map(|iface| iface.to_string())
            })
            .collect()
    }

    /// True when a config contains something that looks like a private key.
    pub fn has_keypair(ctx: &SystemContext, iface: &str) -> Option<bool> {
        let contents = ctx.paths.read(format!("{WG_DIR}/{iface}.conf"))?;
        Some(contents.contains("PrivateKey"))
    }
}

impl Default for VpnModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for VpnModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let has_wg = ctx.executor.program_exists("wg") || ctx.executor.program_exists("wg-quick");
        let interfaces = Self::interfaces(ctx);
        let mut active = Vec::new();
        for iface in &interfaces {
            if ctx
                .unit_active(&format!("wg-quick@{iface}"))
                .await
                .unwrap_or(false)
            {
                active.push(iface.clone());
            }
        }

        let mut result = ScanResult::new(0);
        result.details.insert("wireguard".into(), has_wg.to_string());
        result
            .details
            .insert("configurations".into(), interfaces.join(", "));
        result.details.insert("active".into(), active.join(", "));

        if !has_wg {
            result.findings.push(Finding::info(
                "WireGuard tools are not installed",
                "Install the wireguard-tools package to use WireGuard.",
                "absent",
                "wireguard-tools",
            ));
        }
        for iface in &interfaces {
            if !active.contains(iface) {
                result.findings.push(Finding::warning(
                    format!("wg-quick@{iface} is not active"),
                    "A configuration exists but the interface is down.",
                    "down",
                    "active",
                ));
            }
        }
        if interfaces.is_empty() {
            result.suggestions.push(
                Suggestion::new(
                    "wg-create",
                    "Create a WireGuard configuration",
                    "Put a `wg0.conf` into /etc/wireguard with mode 0600, then re-run \
                     this module to enable it.",
                )
                .with_command("sudo install -m 600 wg0.conf /etc/wireguard/wg0.conf"),
            );
        }

        result.score = if !interfaces.is_empty() && active.len() == interfaces.len() {
            100
        } else if interfaces.is_empty() {
            80
        } else {
            50
        };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let interfaces = Self::interfaces(ctx);
        if interfaces.is_empty() {
            return Ok(result.with_message(
                "no WireGuard configuration found yet — this module never creates keys for you",
            ));
        }
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "wireguard interfaces", &[])?;

        for iface in &interfaces {
            if Self::has_keypair(ctx, iface) != Some(true) {
                result
                    .messages
                    .push(format!("{iface}: configuration has no PrivateKey — skipped"));
                continue;
            }
            let unit = format!("wg-quick@{iface}");
            if dry_run {
                result.messages.push(format!("would enable {unit}"));
            } else {
                ctx.run_checked(self.meta.id, ctx.systemctl("enable", &unit).arg("--now"))
                    .await?;
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::Service,
                unit,
                format!("WireGuard interface {iface} enabled at boot"),
            ));
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        for iface in Self::interfaces(ctx) {
            let _ = ctx
                .run(
                    self.meta.id,
                    ctx.systemctl("disable", &format!("wg-quick@{iface}")).arg("--now"),
                )
                .await;
        }
        Ok(())
    }
}

pub fn module() -> VpnModule {
    VpnModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
