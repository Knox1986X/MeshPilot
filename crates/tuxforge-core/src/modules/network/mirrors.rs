//! `mirrors` — latency benchmarking and switching to the fastest mirror.

use std::time::{Duration, Instant};

use async_trait::async_trait;

use crate::distro::DistroBase;
use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const PACMAN_MIRRORLIST: &str = "/etc/pacman.d/mirrorlist";
pub const APT_MIRROR_LIST: &str = "/etc/apt/sources.list.d/tuxforge-mirror.list";

/// A small, curated mirror set per base. TuxForge probes these instead of
/// downloading a mirror list, so a scan works even with a broken resolver.
pub fn candidates(base: DistroBase) -> Vec<&'static str> {
    match base {
        DistroBase::Arch => vec![
            "https://geo.mirror.pkgbuild.com",
            "https://mirror.rackspace.com/archlinux",
            "https://mirrors.kernel.org/archlinux",
            "https://mirror.funami.tech/archlinux",
        ],
        DistroBase::Debian => vec![
            "http://deb.debian.org/debian",
            "https://mirrors.edge.kernel.org/debian",
            "https://debian.mirror.iphh.net/debian",
            "https://mirror.nl.datapacket.com/debian",
        ],
        DistroBase::Fedora => vec![
            "https://download.fedoraproject.org/pub/fedora/linux",
            "https://mirrors.kernel.org/fedora",
            "https://ftp.fau.de/fedora",
        ],
        DistroBase::Suse => vec![
            "https://download.opensuse.org",
            "https://ftp.fau.de/opensuse",
            "https://mirror.nl.leaseweb.net/opensuse",
        ],
        DistroBase::Unknown => Vec::new(),
    }
}

/// Measure the HTTP latency of a mirror (first byte of a HEAD request).
pub async fn probe(client: &reqwest::Client, url: &str) -> Option<Duration> {
    let started = Instant::now();
    let response = client.head(url).send().await.ok()?;
    if response.status().is_success() || response.status().is_redirection() {
        Some(started.elapsed())
    } else {
        None
    }
}

pub struct MirrorsModule {
    meta: ModuleMeta,
}

impl MirrorsModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "mirrors",
                "Package mirrors",
                "Probes the distribution's mirrors, picks the fastest reachable one \
                 and writes it to the package manager configuration.",
                Category::Network,
                RiskLevel::Medium,
            )
            .explain(
                "Your package manager downloads from the first mirror in its list. If \
                 that mirror is on another continent every update crawls. TuxForge \
                 measures a few well-known mirrors and puts the fastest first.",
            ),
        }
    }

    fn target_file(base: DistroBase) -> Option<&'static str> {
        match base {
            DistroBase::Arch => Some(PACMAN_MIRRORLIST),
            DistroBase::Debian => Some(APT_MIRROR_LIST),
            _ => None,
        }
    }

    fn render(&self, base: DistroBase, best: &str, codename: &str) -> String {
        let mut out = managed_header("mirrors", "Package mirrors (TuxForge)");
        match base {
            DistroBase::Arch => {
                out.push_str(&format!("# probed by tuxforge\nServer = {best}/$repo/os/$arch\n"));
            }
            DistroBase::Debian => {
                let codename = if codename.is_empty() { "stable" } else { codename };
                out.push_str(&format!(
                    "deb {best} {codename} main contrib non-free non-free-firmware\n\
                     deb {best} {codename}-updates main contrib non-free non-free-firmware\n\
                     deb {best}-security {codename}-security main contrib non-free non-free-firmware\n"
                ));
            }
            _ => out.push_str("# no managed mirror list for this distribution\n"),
        }
        out
    }
}

impl Default for MirrorsModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for MirrorsModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let base = ctx.distro.base;
        let candidates = candidates(base);
        let mut result = ScanResult::new(0);
        result
            .details
            .insert("candidates".into(), candidates.len().to_string());

        if candidates.is_empty() {
            return Ok(ScanResult::unsupported("no mirror list for this distribution"));
        }

        match base {
            DistroBase::Arch => {
                if let Some(list) = ctx.paths.read(PACMAN_MIRRORLIST) {
                    let first = list
                        .lines()
                        .find(|line| line.trim_start().starts_with("Server"))
                        .map(|line| line.trim().to_string())
                        .unwrap_or_default();
                    result.details.insert("current".into(), first.clone());
                    if first.contains("tuxforge") {
                        result.score = 100;
                    } else if first.is_empty() {
                        result.findings.push(Finding::critical(
                            "mirrorlist is empty",
                            "pacman has no mirror to download from.",
                            "empty",
                            "a probed mirror",
                        ));
                    } else {
                        result.score = 60;
                        result.findings.push(Finding::info(
                            "mirror was never benchmarked",
                            "The first entry decides your download speed.",
                            first,
                            "fastest probed mirror",
                        ));
                    }
                } else {
                    result.findings.push(Finding::warning(
                        "mirrorlist is missing",
                        "pacman cannot install anything without a mirror.",
                        "absent",
                        PACMAN_MIRRORLIST.to_string(),
                    ));
                }
            }
            _ => {
                result.score = 60;
                result.details.insert(
                    "managed".into(),
                    ctx.paths.exists(APT_MIRROR_LIST).to_string(),
                );
                if ctx.paths.exists(APT_MIRROR_LIST) {
                    result.score = 100;
                }
            }
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let base = ctx.distro.base;
        let Some(path) = Self::target_file(base) else {
            return Ok(result.with_message(format!(
                "mirror switching is not implemented for {base} — use your distribution's tooling"
            )));
        };

        let candidates = candidates(base);
        let mut ranked: Vec<(&str, Duration)> = Vec::new();
        if !dry_run && !ctx.paths.is_isolated() {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(6))
                .user_agent(concat!("TuxForge/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|err| crate::Error::Network(err.to_string()))?;
            for url in &candidates {
                if let Some(latency) = probe(&client, url).await {
                    ranked.push((url, latency));
                }
            }
            ranked.sort_by_key(|entry| entry.1);
        }
        let best = ranked
            .first()
            .map(|(url, _)| *url)
            .unwrap_or(candidates.first().copied().unwrap_or("https://mirror.invalid"));

        for (url, latency) in &ranked {
            result
                .messages
                .push(format!("{url}: {:.0} ms", latency.as_millis()));
        }
        if ranked.is_empty() {
            result
                .messages
                .push("benchmark skipped (dry run or offline) — keeping the first candidate".into());
        }

        let contents = self.render(base, best, &ctx.distro.version_codename);
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "package mirrors", &[path.to_string()])?;
        ctx.write_file_for(dry_run, self.meta.id, path, &contents)?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            path,
            format!("mirror set to {best}"),
        ));
        result.messages.push(match base {
            DistroBase::Debian => "run `apt-get update` to refresh the index".into(),
            DistroBase::Arch => "run `pacman -Syy` to refresh the database".into(),
            _ => String::new(),
        });
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn module() -> MirrorsModule {
    MirrorsModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
