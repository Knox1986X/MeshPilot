//! `ports` — listening sockets from `/proc/net`, without `ss`/`netstat`.

use serde::{Deserialize, Serialize};

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Finding, Module, RiskLevel, ScanResult, Severity, Suggestion};
use crate::SystemContext;

/// Ports that are dangerous to expose on a workstation.
const RISKY_PORTS: &[(u16, &str)] = &[
    (21, "FTP — unencrypted file transfer"),
    (23, "Telnet — unencrypted shell"),
    (111, "rpcbind — NFS portmapper"),
    (445, "SMB — Samba file sharing"),
    (3306, "MySQL/MariaDB"),
    (5432, "PostgreSQL"),
    (6379, "Redis — usually unauthenticated"),
    (11211, "memcached — amplification vector"),
    (27017, "MongoDB"),
    (5900, "VNC — often unauthenticated"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListeningSocket {
    pub protocol: String,
    pub address: String,
    pub port: u16,
    pub uid: Option<u32>,
}

/// Parse one `/proc/net/tcp`-style file. State `0A` means LISTEN.
pub fn parse_proc_net(contents: &str, protocol: &str) -> Vec<ListeningSocket> {
    let mut sockets = Vec::new();
    for line in contents.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() < 8 {
            continue;
        }
        if fields[3] != "0A" {
            continue;
        }
        let Some((address_hex, port_hex)) = fields[1].split_once(':') else {
            continue;
        };
        let Ok(port) = u16::from_str_radix(port_hex, 16) else {
            continue;
        };
        // IPv4 addresses are little-endian 32-bit hex; IPv6 is 4 groups of 4 bytes.
        let address = if address_hex.len() == 8 {
            let bytes = (0..4)
                .filter_map(|index| {
                    u8::from_str_radix(&address_hex[index * 2..index * 2 + 2], 16).ok()
                })
                .collect::<Vec<u8>>();
            if bytes.len() == 4 {
                format!("{}.{}.{}.{}", bytes[3], bytes[2], bytes[1], bytes[0])
            } else {
                address_hex.to_string()
            }
        } else {
            "::".to_string()
        };
        sockets.push(ListeningSocket {
            protocol: protocol.to_string(),
            address,
            port,
            uid: fields.get(7).and_then(|uid| uid.parse().ok()),
        });
    }
    sockets
}

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "ports",
            "Open ports",
            "Lists every listening socket and flags the ones that should not be \
             exposed on a workstation.",
            Category::Security,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "A listening socket is reachable by anyone who can route to the machine. \
             Redis, memcached and VNC are the classics that end up open by accident.",
        ),
        |ctx: &SystemContext| scan_ports(ctx),
    )
}

pub fn scan_ports(ctx: &SystemContext) -> crate::Result<ScanResult> {
    let mut sockets = Vec::new();
    for (file, protocol) in [
        ("/proc/net/tcp", "tcp"),
        ("/proc/net/tcp6", "tcp6"),
        ("/proc/net/udp", "udp"),
        ("/proc/net/udp6", "udp6"),
    ] {
        if let Some(contents) = ctx.paths.read(file) {
            sockets.extend(parse_proc_net(&contents, protocol));
        }
    }

    let mut result = ScanResult::new(100);
    result
        .details
        .insert("listening sockets".into(), sockets.len().to_string());

    let mut risky = 0;
    for socket in &sockets {
        let public = !(socket.address.starts_with("127.")
            || socket.address == "::1"
            || socket.address == "::");
        if let Some((_, reason)) = RISKY_PORTS.iter().find(|(port, _)| *port == socket.port) {
            risky += 1;
            result.findings.push(Finding::new(
                if public { Severity::Critical } else { Severity::Warning },
                format!("{}:{} — {}", socket.protocol, socket.port, reason),
                if public {
                    "Listening on a non-loopback address."
                } else {
                    "Listening on loopback only, which is much less dangerous."
                },
                format!("{}:{}", socket.address, socket.port),
                "not listening".to_string(),
            ));
            result.suggestions.push(
                Suggestion::new(
                    format!("port-{}-{}", socket.protocol, socket.port),
                    format!("Close port {}", socket.port),
                    "Disable the service or bind it to 127.0.0.1.",
                )
                .with_command(format!("sudo ss -ltnp | grep :{}", socket.port))
                .with_risk(RiskLevel::Medium),
            );
        }
    }

    result.score = 100u8.saturating_sub((risky * 20).min(90) as u8);
    result.recompute_status();
    Ok(result)
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 12345\n   1: 0100007F:1538 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 12346\n   2: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 12347\n   3: 0100007F:B4A2 0100007F:0016 01 00000000:00000000 00:00000000 00000000  1000        0 12348\n";

    #[test]
    fn parses_listening_sockets_only() {
        let sockets = parse_proc_net(SAMPLE, "tcp");
        assert_eq!(sockets.len(), 3, "established connections are ignored");
        assert_eq!(sockets[0].port, 22);
        assert_eq!(sockets[0].address, "0.0.0.0");
        assert_eq!(sockets[1].port, 5432);
        assert_eq!(sockets[1].address, "127.0.0.1");
        assert_eq!(sockets[0].uid, Some(0));
    }

    #[test]
    fn risky_ports_are_scored_down() {
        let (_dir, ctx) = crate::testing::temp_system(crate::testing::UBUNTU_OS_RELEASE);
        std::fs::create_dir_all(ctx.paths.resolve("/proc/net")).unwrap();
        std::fs::write(ctx.paths.resolve("/proc/net/tcp"), SAMPLE).unwrap();
        let result = scan_ports(&ctx).unwrap();
        assert!(result.score < 100);
        assert!(result.findings.iter().any(|f| f.title.contains("5432")));
    }
}
