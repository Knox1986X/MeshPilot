//! `dns` — resolver benchmarking and DoT/DoH configuration.

use std::time::{Duration, Instant};

use async_trait::async_trait;
use tokio::net::UdpSocket;

use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const RESOLVED_CONF: &str = "/etc/systemd/resolved.conf.d/99-tuxforge-dns.conf";
pub const RESOLV_CONF: &str = "/etc/resolv.conf";

/// Build a minimal DNS query packet (A record, recursion desired).
pub fn build_query(id: u16, name: &str) -> Vec<u8> {
    let mut packet = Vec::with_capacity(32 + name.len());
    packet.extend_from_slice(&id.to_be_bytes());
    packet.extend_from_slice(&[0x01, 0x00]); // flags: RD
    packet.extend_from_slice(&[0x00, 0x01]); // questions: 1
    packet.extend_from_slice(&[0x00, 0x00]); // answers
    packet.extend_from_slice(&[0x00, 0x00]); // authority
    packet.extend_from_slice(&[0x00, 0x00]); // additional
    for label in name.split('.') {
        let label = label.trim();
        if label.is_empty() || label.len() > 63 {
            continue;
        }
        packet.push(label.len() as u8);
        packet.extend_from_slice(label.as_bytes());
    }
    packet.push(0);
    packet.extend_from_slice(&[0x00, 0x01]); // type A
    packet.extend_from_slice(&[0x00, 0x01]); // class IN
    packet
}

/// Round-trip time of one UDP DNS query, or `None` on timeout/error.
pub async fn measure(server: &str, name: &str, timeout: Duration) -> Option<Duration> {
    let bind_address = if server.contains(':') { "[::]:0" } else { "0.0.0.0:0" };
    let socket = UdpSocket::bind(bind_address).await.ok()?;
    socket.connect((server, 53)).await.ok()?;
    let query = build_query(0x5446, name);

    let started = Instant::now();
    socket.send(&query).await.ok()?;
    let mut buffer = [0u8; 1500];
    match tokio::time::timeout(timeout, socket.recv(&mut buffer)).await {
        Ok(Ok(received)) if received > 12 => Some(started.elapsed()),
        _ => None,
    }
}

/// Benchmark every resolver, fastest first. Servers that do not answer are dropped.
pub async fn benchmark(servers: &[String], name: &str) -> Vec<(String, Duration)> {
    let mut results = Vec::new();
    for server in servers {
        if let Some(rtt) = measure(server, name, Duration::from_millis(1200)).await {
            results.push((server.clone(), rtt));
        }
    }
    results.sort_by_key(|entry| entry.1);
    results
}

pub struct DnsModule {
    meta: ModuleMeta,
}

impl DnsModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "dns",
                "DNS resolver",
                "Benchmarks the configured resolvers, picks the fastest and can \
                 switch to encrypted DNS (DoT) through systemd-resolved.",
                Category::Network,
                RiskLevel::Low,
            )
            .explain(
                "Name resolution happens before every connection, so a slow resolver \
                 makes the whole desktop feel laggy. TuxForge measures real UDP query \
                 latency instead of trusting the provider's marketing, then configures \
                 the winner and optionally enables DNS-over-TLS.",
            ),
        }
    }

    fn configured_servers(ctx: &SystemContext) -> Vec<String> {
        let mut servers = Vec::new();
        if let Some(contents) = ctx.paths.read(RESOLV_CONF) {
            for line in contents.lines() {
                let line = line.trim();
                if let Some(server) = line.strip_prefix("nameserver") {
                    let server = server.trim();
                    if !server.is_empty() && !servers.contains(&server.to_string()) {
                        servers.push(server.to_string());
                    }
                }
            }
        }
        if servers.is_empty() {
            servers.push("127.0.0.53".into());
        }
        servers
    }

    fn render_resolved(&self, best: &str, encrypted: bool) -> String {
        let bootstrap = match best {
            "1.1.1.1" | "1.0.0.1" => "1.1.1.1#cloudflare-dns.com 1.0.0.1#cloudflare-dns.com",
            "9.9.9.9" => "9.9.9.9#dns.quad9.net",
            "8.8.8.8" | "8.8.4.4" => "8.8.8.8#dns.google 8.8.4.4#dns.google",
            _ => "",
        };
        let mut out = managed_header("dns", "DNS resolver (TuxForge)");
        out.push_str("[Resolve]\n");
        out.push_str(&format!("DNS={best}\n"));
        out.push_str("FallbackDNS=9.9.9.9\n");
        out.push_str("Cache=yes\n");
        out.push_str("DNSSEC=allow-downgrade\n");
        if encrypted && !bootstrap.is_empty() {
            out.push_str(&format!("DNSOverTLS=yes\nDomains=~.\nDNS={bootstrap}\n"));
        } else {
            out.push_str("DNSOverTLS=opportunistic\n");
        }
        out
    }

    fn can_reach_network(ctx: &SystemContext) -> bool {
        !ctx.dry_run && !ctx.paths.is_isolated()
    }
}

impl Default for DnsModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for DnsModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let servers = Self::configured_servers(ctx);
        let resolved = ctx.unit_active("systemd-resolved").await.unwrap_or(false);
        let encrypted = ctx
            .paths
            .read(RESOLVED_CONF)
            .map(|conf| conf.contains("DNSOverTLS=yes"))
            .unwrap_or(false);
        let has_dropin = ctx.paths.exists(RESOLVED_CONF);

        let mut result = ScanResult::new(0);
        result.details.insert("resolvers".into(), servers.join(", "));
        result
            .details
            .insert("systemd-resolved".into(), resolved.to_string());
        result
            .details
            .insert("encrypted".into(), encrypted.to_string());
        result
            .details
            .insert("tuxforge drop-in".into(), has_dropin.to_string());

        let local_only = servers.iter().all(|server| {
            server.starts_with("127.") || server.starts_with("::1") || server == "localhost"
        });
        if local_only && !resolved {
            result.findings.push(Finding::warning(
                "resolver is not configured",
                "/etc/resolv.conf only points at a stub resolver that is not running.",
                servers.join(", "),
                "a reachable upstream resolver",
            ));
        }
        if ctx.config.ai.enabled && !encrypted {
            result.findings.push(Finding::info(
                "DNS is not encrypted",
                "Plain DNS can be read and modified by the network.",
                "plain UDP/53",
                "DNS-over-TLS",
            ));
        }

        let mut score = 60;
        if resolved || !local_only {
            score += 20;
        }
        if encrypted {
            score += 20;
        }
        if has_dropin {
            score += 10;
        }
        result.score = score.min(100);
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let candidates = if ctx.config.dns_servers.is_empty() {
            vec!["1.1.1.1".to_string(), "9.9.9.9".to_string()]
        } else {
            ctx.config.dns_servers.clone()
        };

        let mut ranked: Vec<(String, Duration)> = Vec::new();
        if Self::can_reach_network(ctx) {
            ranked = benchmark(&candidates, "tuxforge.probe").await;
        }
        let best = ranked
            .first()
            .map(|(server, _)| server.clone())
            .unwrap_or_else(|| candidates.first().cloned().unwrap_or_else(|| "1.1.1.1".into()));

        for (server, rtt) in &ranked {
            result
                .messages
                .push(format!("{server}: {:.1} ms", rtt.as_secs_f64() * 1000.0));
        }
        if ranked.is_empty() {
            result
                .messages
                .push("benchmark skipped (dry run or no network) — using the first configured resolver".into());
        }

        let encrypted = true;
        let resolved_active = ctx.unit_active("systemd-resolved").await.unwrap_or(false);
        if resolved_active {
            let contents = self.render_resolved(&best, encrypted);
            result.backup_id = ctx.snapshot_for(
                dry_run,
                self.meta.id,
                "systemd-resolved configuration",
                &[RESOLVED_CONF.to_string()],
            )?;
            ctx.write_file_for(dry_run, self.meta.id, RESOLVED_CONF, &contents)?;
            if !dry_run {
                let _ = ctx
                    .run_checked(self.meta.id, ctx.systemctl("restart", "systemd-resolved"))
                    .await;
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::File,
                RESOLVED_CONF,
                format!("resolver {best} with DoT"),
            ));
        } else {
            let contents = managed_header("dns", "resolver (TuxForge)") +
                &format!("nameserver {best}\nnameserver 9.9.9.9\noptions edns0 trust-ad\n");
            result.backup_id = ctx.snapshot_for(
                dry_run,
                self.meta.id,
                "resolv.conf",
                &[RESOLV_CONF.to_string()],
            )?;
            ctx.write_file_for(dry_run, self.meta.id, RESOLV_CONF, &contents)?;
            result.changes.push(AppliedChange::new(
                ChangeKind::File,
                RESOLV_CONF,
                format!("resolver {best}"),
            ));
            result.messages.push(
                "systemd-resolved is not active; a NetworkManager connection may overwrite /etc/resolv.conf".into(),
            );
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if !ctx.dry_run && ctx.unit_active("systemd-resolved").await.unwrap_or(false) {
            let _ = ctx
                .run(self.meta.id, ctx.systemctl("restart", "systemd-resolved"))
                .await;
        }
        Ok(())
    }
}

pub fn module() -> DnsModule {
    DnsModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_valid_dns_query() {
        let packet = build_query(0x1234, "example.com");
        assert_eq!(&packet[0..2], &[0x12, 0x34]);
        assert_eq!(packet[2], 0x01); // recursion desired
        assert_eq!(&packet[4..6], &[0x00, 0x01]); // one question
        assert_eq!(packet[12], 7); // "example"
        assert_eq!(packet[20], 3); // "com"
        assert_eq!(*packet.last().unwrap(), 1);
        assert!(packet.len() > 22);
    }

    #[test]
    fn resolved_template_has_dot_and_dns() {
        let module = module();
        let rendered = module.render_resolved("1.1.1.1", true);
        assert!(rendered.contains("DNS=1.1.1.1"));
        assert!(rendered.contains("DNSOverTLS=yes"));
        assert!(rendered.contains("Cache=yes"));
        assert!(rendered.contains("Managed by TuxForge"));
    }

    #[test]
    fn unencrypted_template_is_opportunistic() {
        let module = module();
        let rendered = module.render_resolved("9.9.9.9", false);
        assert!(rendered.contains("DNSOverTLS=opportunistic"));
    }
}
