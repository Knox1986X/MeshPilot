//! `privacy` — telemetry blocklist and MAC address randomisation.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const HOSTS: &str = "/etc/hosts";
pub const BLOCK_START: &str = "# >>> TuxForge telemetry blocklist >>>";
pub const BLOCK_END: &str = "# <<< TuxForge telemetry blocklist <<<";
pub const NM_MAC: &str = "/etc/NetworkManager/conf.d/99-tuxforge-mac.conf";

/// Build the managed hosts block with every domain from `hosts_blocklist.txt`.
pub fn render_hosts_block() -> String {
    let mut block = String::from(BLOCK_START);
    block.push_str("\n# Removed on rollback — see `tuxforge rollback --module privacy`.\n");
    for domain in crate::data::hosts_blocklist() {
        block.push_str(&format!("0.0.0.0 {domain}\n"));
    }
    block.push_str(BLOCK_END);
    block.push('\n');
    block
}

/// Merge the managed block into an existing hosts file (idempotent).
pub fn merge_hosts(existing: &str) -> String {
    let mut kept = String::new();
    let mut inside = false;
    for line in existing.lines() {
        if line.trim() == BLOCK_START {
            inside = true;
            continue;
        }
        if line.trim() == BLOCK_END {
            inside = false;
            continue;
        }
        if !inside {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    while kept.ends_with("\n\n") {
        kept.pop();
    }
    if !kept.ends_with('\n') {
        kept.push('\n');
    }
    kept.push('\n');
    kept.push_str(&render_hosts_block());
    kept
}

pub struct PrivacyModule {
    meta: ModuleMeta,
}

impl PrivacyModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "privacy",
                "Privacy & telemetry",
                "Blocks ~30 telemetry, crash-reporting and ad domains through \
                 /etc/hosts and randomises the Wi-Fi MAC address.",
                Category::Security,
                RiskLevel::Low,
            )
            .explain(
                "Ubuntu, Fedora, GNOME, Mozilla and the big ad networks all get \
                 attention from a fresh install. The hosts file is the cheapest place to \
                 stop that: the names never resolve. The block is marked and reversible.",
            ),
        }
    }

    fn mac_conf() -> String {
        managed_header("privacy", "MAC address randomisation (TuxForge)")
            + "[device]\nwifi.scan-rand-mac-address=yes\n\n\
               [connection]\nwifi.cloned-mac-address=stable\nethernet.cloned-mac-address=stable\n"
    }
}

impl Default for PrivacyModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for PrivacyModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let hosts = ctx.paths.read(HOSTS).unwrap_or_default();
        let blocked = hosts
            .lines()
            .filter(|line| line.starts_with("0.0.0.0 "))
            .count();
        let mac_random = ctx.paths.exists(NM_MAC);
        let total = crate::data::hosts_blocklist().len();

        let mut result = ScanResult::new(0);
        result.details.insert("blocked domains".into(), format!("{blocked} / {total}"));
        result
            .details
            .insert("MAC randomisation".into(), mac_random.to_string());

        if blocked < total / 2 {
            result.findings.push(Finding::warning(
                "telemetry domains are not blocked",
                "Crash reporters and analytics endpoints are reachable.",
                format!("{blocked} blocked"),
                format!("{total} blocked"),
            ));
        }
        if !mac_random {
            result.findings.push(Finding::info(
                "MAC address is not randomised",
                "Networks can track this machine across visits by its hardware address.",
                "hardware MAC",
                "stable random MAC",
            ));
        }
        result.score = (blocked.min(total) * 70 / total.max(1) + if mac_random { 30 } else { 0 }) as u8;
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let hosts = ctx.paths.read(HOSTS).unwrap_or_default();
        let merged = merge_hosts(&hosts);

        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            "privacy hardening",
            &[HOSTS.to_string(), NM_MAC.to_string()],
        )?;
        ctx.write_file_for(dry_run, self.meta.id, HOSTS, &merged)?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            HOSTS,
            format!("{} domains blocked", crate::data::hosts_blocklist().len()),
        ));

        if ctx.executor.program_exists("NetworkManager") || ctx.paths.exists("/etc/NetworkManager") {
            ctx.write_file_for(dry_run, self.meta.id, NM_MAC, &Self::mac_conf())?;
            if !dry_run {
                let _ = ctx
                    .run_checked(self.meta.id, ctx.systemctl("reload", "NetworkManager"))
                    .await;
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::File,
                NM_MAC,
                "Wi-Fi MAC randomised per network (stable-per-SSID)",
            ));
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if !ctx.dry_run {
            let _ = ctx
                .run(self.meta.id, ctx.systemctl("reload", "NetworkManager"))
                .await;
        }
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(PrivacyModule::new())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_is_idempotent() {
        let original = "127.0.0.1 localhost\n";
        let once = merge_hosts(original);
        let twice = merge_hosts(&once);
        assert_eq!(once, twice, "merging twice must not duplicate the block");
        assert_eq!(once.matches(BLOCK_START).count(), 1);
        assert!(once.contains("0.0.0.0 telemetry.mozilla.org"));
        assert!(once.starts_with("127.0.0.1 localhost"));
    }

    #[test]
    fn existing_third_party_entries_survive() {
        let merged = merge_hosts("127.0.0.1 localhost\n10.0.0.5 nas.local\n");
        assert!(merged.contains("nas.local"));
    }
}
