//! Distribution, desktop environment and init system detection.
//!
//! Detection is driven by `/etc/os-release`, which every distribution in the
//! supported matrix ships (FHS / systemd standard). The result is a
//! [`DistroBase`] — the only thing modules really care about, because it selects
//! the package manager and the package names.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::util::{parse_kv_document, SystemPaths};

/// Package-manager family. `Unknown` keeps TuxForge usable (read-only scans) on
/// distributions we have never heard of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DistroBase {
    Debian,
    Fedora,
    Arch,
    Suse,
    Unknown,
}

impl DistroBase {
    pub fn id(&self) -> &'static str {
        match self {
            DistroBase::Debian => "debian",
            DistroBase::Fedora => "fedora",
            DistroBase::Arch => "arch",
            DistroBase::Suse => "suse",
            DistroBase::Unknown => "generic",
        }
    }

    /// Map an `ID` / `ID_LIKE` token (or a package manager name) to a base.
    pub fn from_token(token: &str) -> DistroBase {
        match token.trim().to_ascii_lowercase().as_str() {
            "debian" | "ubuntu" | "linuxmint" | "mint" | "pop" | "zorin" | "elementary"
            | "kali" | "raspbian" | "neon" | "deepin" | "devuan" | "mx" | "lmde" | "apt"
            | "nixos-like" => DistroBase::Debian,
            "fedora" | "rhel" | "centos" | "rocky" | "almalinux" | "ol" | "nobara"
            | "amzn" | "dnf" | "yum" => DistroBase::Fedora,
            "arch" | "archlinux" | "manjaro" | "endeavouros" | "garuda" | "cachyos"
            | "artix" | "arcolinux" | "pacman" => DistroBase::Arch,
            "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" | "suse" | "sles"
            | "sled" | "zypper" => DistroBase::Suse,
            _ => DistroBase::Unknown,
        }
    }

    pub fn all() -> &'static [DistroBase] {
        &[
            DistroBase::Debian,
            DistroBase::Fedora,
            DistroBase::Arch,
            DistroBase::Suse,
        ]
    }
}

impl fmt::Display for DistroBase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

/// Init system — decides how services and timers are managed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InitSystem {
    Systemd,
    OpenRc,
    Runit,
    Unknown,
}

impl InitSystem {
    pub fn id(&self) -> &'static str {
        match self {
            InitSystem::Systemd => "systemd",
            InitSystem::OpenRc => "openrc",
            InitSystem::Runit => "runit",
            InitSystem::Unknown => "unknown",
        }
    }

    /// True when `systemctl` can be used for service and timer management.
    pub fn has_systemd(&self) -> bool {
        matches!(self, InitSystem::Systemd)
    }
}

/// Everything we know about the distribution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Distro {
    /// `ID` from os-release, e.g. `pop`, `manjaro`, `rocky`.
    pub id: String,
    /// Pretty name, e.g. `Pop!_OS 22.04 LTS`.
    pub name: String,
    /// Raw `ID_LIKE` tokens.
    pub id_like: Vec<String>,
    pub version_id: String,
    pub version_codename: String,
    pub base: DistroBase,
    pub desktop: Option<String>,
    pub init: InitSystem,
    /// True when the kernel reports a container (docker/podman/lxc).
    pub container: bool,
    /// Kernel release string from `/proc/sys/kernel/osrelease`.
    pub kernel: String,
    pub architecture: String,
}

impl Distro {
    /// Detect from the live system (or from the fixture root).
    pub fn detect(paths: &SystemPaths) -> Distro {
        let os_release = paths
            .read("/etc/os-release")
            .or_else(|| paths.read("/usr/lib/os-release"))
            .unwrap_or_default();
        let desktop = detect_desktop(paths);
        let mut distro = Self::from_os_release(&os_release, desktop);
        distro.init = detect_init(paths);
        distro.container = detect_container(paths);
        distro.kernel = paths
            .read_trimmed("/proc/sys/kernel/osrelease")
            .unwrap_or_else(|| "unknown".into());
        distro.architecture = std::env::consts::ARCH.to_string();
        distro
    }

    /// Pure parser, used by [`Distro::detect`] and by the unit tests.
    pub fn from_os_release(contents: &str, desktop: Option<String>) -> Distro {
        let map = parse_kv_document(contents);
        let get = |key: &str| map.get(key).cloned().unwrap_or_default();

        let id = get("ID").to_ascii_lowercase();
        let id_like: Vec<String> = get("ID_LIKE")
            .split_whitespace()
            .map(|token| token.to_ascii_lowercase())
            .collect();

        // Prefer our own ID, then the ID_LIKE chain (Ubuntu also lists "debian").
        let mut base = DistroBase::from_token(&id);
        if base == DistroBase::Unknown {
            for token in &id_like {
                base = DistroBase::from_token(token);
                if base != DistroBase::Unknown {
                    break;
                }
            }
        }

        let name = match get("PRETTY_NAME") {
            name if !name.is_empty() => name,
            _ => get("NAME"),
        };

        Distro {
            id: if id.is_empty() { "unknown".into() } else { id },
            name: if name.is_empty() {
                "Unknown Linux".into()
            } else {
                name
            },
            id_like,
            version_id: get("VERSION_ID"),
            version_codename: get("VERSION_CODENAME"),
            base,
            desktop,
            init: InitSystem::Unknown,
            container: false,
            kernel: "unknown".into(),
            architecture: std::env::consts::ARCH.to_string(),
        }
    }

    /// A compact one-line summary for logs and the CLI header.
    pub fn summary(&self) -> String {
        format!(
            "{} ({}, base: {}, DE: {}, init: {})",
            self.name,
            self.id,
            self.base,
            self.desktop.as_deref().unwrap_or("none"),
            self.init.id()
        )
    }

    pub fn is_debian_like(&self) -> bool {
        self.base == DistroBase::Debian
    }
}

fn detect_desktop(paths: &SystemPaths) -> Option<String> {
    for key in ["XDG_CURRENT_DESKTOP", "DESKTOP_SESSION", "GDMSESSION"] {
        if let Ok(value) = std::env::var(key) {
            if let Some(first) = value.split(':').find(|part| !part.trim().is_empty()) {
                return Some(normalize_desktop(first));
            }
        }
    }
    // Fall back to probing for installed sessions (works from a TTY / SSH).
    if paths.exists("/usr/share/xsessions/plasma.desktop") {
        return Some("KDE".into());
    }
    if paths.exists("/usr/share/xsessions/gnome.desktop")
        || paths.exists("/usr/share/xsessions/gnome-xorg.desktop")
    {
        return Some("GNOME".into());
    }
    for (marker, name) in [
        ("/usr/share/xsessions/xfce.desktop", "XFCE"),
        ("/usr/share/xsessions/cinnamon.desktop", "Cinnamon"),
        ("/usr/share/xsessions/mate.desktop", "MATE"),
        ("/usr/share/xsessions/sway.desktop", "Sway"),
        ("/usr/share/xsessions/i3.desktop", "i3"),
        ("/usr/share/xsessions/budgie.desktop", "Budgie"),
    ] {
        if paths.exists(marker) {
            return Some(name.into());
        }
    }
    None
}

fn normalize_desktop(raw: &str) -> String {
    // `XDG_CURRENT_DESKTOP` looks like `ubuntu:GNOME` or `KDE`; the last segment
    // names the actual shell.
    let raw = raw.rsplit(':').next().unwrap_or(raw).trim();
    let lower = raw.trim().to_ascii_lowercase();
    match lower.as_str() {
        "gnome" | "ubuntu" | "pop" | "unity" => "GNOME".into(),
        "kde" | "plasma" | "plasmawayland" => "KDE".into(),
        "xfce" => "XFCE".into(),
        "cinnamon" | "x-cinnamon" => "Cinnamon".into(),
        "mate" => "MATE".into(),
        "lxqt" => "LXQt".into(),
        "lxde" => "LXDE".into(),
        "sway" => "Sway".into(),
        "i3" => "i3".into(),
        "hyprland" => "Hyprland".into(),
        "budgie" => "Budgie".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => "unknown".into(),
            }
        }
    }
}

fn detect_init(paths: &SystemPaths) -> InitSystem {
    if paths.exists("/run/systemd/system") || paths.exists("/usr/lib/systemd/systemd") {
        return InitSystem::Systemd;
    }
    if paths.exists("/sbin/openrc") || paths.exists("/usr/sbin/openrc") {
        return InitSystem::OpenRc;
    }
    if paths.exists("/etc/runit") || paths.exists("/sbin/runit") {
        return InitSystem::Runit;
    }
    InitSystem::Unknown
}

fn detect_container(paths: &SystemPaths) -> bool {
    if paths.exists("/.dockerenv") || paths.exists("/run/.containerenv") {
        return true;
    }
    paths
        .read("/proc/1/cgroup")
        .map(|cgroup| {
            ["docker", "podman", "lxc", "kubepods"]
                .iter()
                .any(|needle| cgroup.contains(needle))
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(doc: &str) -> Distro {
        Distro::from_os_release(doc, None)
    }

    #[test]
    fn ubuntu_maps_to_debian_base() {
        let d = parse("ID=ubuntu\nID_LIKE=debian\nPRETTY_NAME=\"Ubuntu 24.04 LTS\"\nVERSION_ID=\"24.04\"\n");
        assert_eq!(d.base, DistroBase::Debian);
        assert_eq!(d.name, "Ubuntu 24.04 LTS");
    }

    #[test]
    fn pop_os_is_detected_through_id_like_only() {
        let d = parse("ID=pop\nID_LIKE=\"ubuntu debian\"\nNAME=\"Pop!_OS\"\n");
        assert_eq!(d.base, DistroBase::Debian);
        assert_eq!(d.id_like, vec!["ubuntu", "debian"]);
    }

    #[test]
    fn arch_and_manjaro_share_a_base() {
        assert_eq!(parse("ID=arch\n").base, DistroBase::Arch);
        assert_eq!(parse("ID=manjaro\nID_LIKE=arch\n").base, DistroBase::Arch);
        assert_eq!(
            parse("ID=endeavouros\nID_LIKE=arch\n").base,
            DistroBase::Arch
        );
    }

    #[test]
    fn rpm_family_is_grouped() {
        for id in ["fedora", "rocky", "almalinux", "centos", "rhel"] {
            let d = parse(&format!("ID={id}\n"));
            assert_eq!(d.base, DistroBase::Fedora, "{id}");
        }
        assert_eq!(parse("ID=opensuse-tumbleweed\n").base, DistroBase::Suse);
    }

    #[test]
    fn unknown_distro_does_not_panic() {
        let d = parse("ID=weirdos\nNAME=\"Weird OS\"\n");
        assert_eq!(d.base, DistroBase::Unknown);
        assert_eq!(d.name, "Weird OS");
        assert!(d.summary().contains("Weird OS"));
    }

    #[test]
    fn desktop_names_are_normalised() {
        assert_eq!(normalize_desktop("plasma"), "KDE");
        assert_eq!(normalize_desktop("ubuntu:GNOME"), "GNOME");
        assert_eq!(normalize_desktop("xfce"), "XFCE");
    }
}
