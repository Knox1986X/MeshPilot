//! Embedded data files.
//!
//! Everything under `data/` is compiled into the binary with `include_str!` so a
//! single downloaded file really is self-contained (no data directory to ship).
//! Parsed structures are memoised in a `OnceLock`; the YAML is validated by the
//! unit tests in this file, which means a typo breaks CI, not the user's system.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::package_manager::{PackageSpec, StringOrList};

pub const PACKAGE_MAP_YAML: &str = include_str!("../data/package_map.yaml");
pub const DRIVER_DATABASE_YAML: &str = include_str!("../data/driver_database.yaml");
pub const SYSCTL_PRESETS_YAML: &str = include_str!("../data/sysctl_presets.yaml");
pub const SERVICES_BLOAT_YAML: &str = include_str!("../data/services_bloat.yaml");
pub const HOSTS_BLOCKLIST: &str = include_str!("../data/hosts_blocklist.txt");

// --------------------------------------------------------------------- drivers

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriverKind {
    Proprietary,
    Opensource,
    Firmware,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Broken,
    Basic,
    Good,
    Best,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverEntry {
    #[serde(rename = "type")]
    pub kind: DriverKind,
    #[serde(default)]
    pub performance: Option<Tier>,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub packages: Option<BTreeMap<String, StringOrList>>,
    #[serde(default)]
    pub firmware: Option<BTreeMap<String, StringOrList>>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl DriverEntry {
    /// Resolve the package list for a package-map style key (`debian`, `arch`, …).
    pub fn packages_for(&self, base_key: &str) -> Vec<String> {
        resolve_mapping(self.packages.as_ref(), base_key)
    }

    pub fn firmware_for(&self, base_key: &str) -> Vec<String> {
        resolve_mapping(self.firmware.as_ref(), base_key)
    }
}

fn resolve_mapping(
    mapping: Option<&BTreeMap<String, StringOrList>>,
    base_key: &str,
) -> Vec<String> {
    let Some(mapping) = mapping else {
        return Vec::new();
    };
    // The YAML is keyed by package-manager family (`rhel`, `suse`), callers pass
    // `DistroBase::id()` (`fedora`, `suse`); accept both spellings.
    let aliases: &[&str] = match base_key {
        "fedora" => &["fedora", "rhel", "redhat", "dnf"],
        "debian" => &["debian", "ubuntu", "apt"],
        "arch" => &["arch", "archlinux", "pacman"],
        "suse" => &["suse", "opensuse", "zypper"],
        _ => &[],
    };
    for key in aliases.iter().copied().chain(std::iter::once(base_key)) {
        if let Some(value) = mapping.get(key) {
            return value.to_vec();
        }
    }
    mapping
        .get("all")
        .map(|value| value.to_vec())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceEntry {
    pub name: String,
    #[serde(default)]
    pub driver: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VendorEntry {
    pub name: String,
    pub vendor_id: String,
    #[serde(default)]
    pub default_driver: Option<String>,
    #[serde(default)]
    pub drivers: BTreeMap<String, DriverEntry>,
    #[serde(default)]
    pub devices: BTreeMap<String, DeviceEntry>,
}

impl VendorEntry {
    /// The driver we recommend for a specific device id, falling back to the
    /// vendor default.
    pub fn recommended_driver(&self, device_id: Option<&str>) -> Option<String> {
        device_id
            .and_then(|id| self.devices.get(id))
            .and_then(|device| device.driver.clone())
            .or_else(|| self.default_driver.clone())
            .or_else(|| self.drivers.keys().next().cloned())
    }

    pub fn device_name(&self, device_id: &str) -> Option<&str> {
        self.devices.get(device_id).map(|device| device.name.as_str())
    }
}

/// A device category (`gpu`, `wifi`, `bluetooth`, `audio`, `fingerprint`, …).
pub type DriverCategory = BTreeMap<String, VendorEntry>;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DriverDatabase {
    #[serde(default)]
    pub gpu: DriverCategory,
    #[serde(default)]
    pub wifi: DriverCategory,
    #[serde(default)]
    pub bluetooth: DriverCategory,
    #[serde(default)]
    pub audio: DriverCategory,
    #[serde(default)]
    pub fingerprint: DriverCategory,
    #[serde(default)]
    pub printer: DriverCategory,
    #[serde(default)]
    pub storage: DriverCategory,
}

impl DriverDatabase {
    pub fn category(&self, name: &str) -> Option<&DriverCategory> {
        match name {
            "gpu" | "display" => Some(&self.gpu),
            "wifi" | "network" => Some(&self.wifi),
            "bluetooth" => Some(&self.bluetooth),
            "audio" => Some(&self.audio),
            "fingerprint" => Some(&self.fingerprint),
            "printer" => Some(&self.printer),
            "storage" => Some(&self.storage),
            _ => None,
        }
    }

    pub fn category_names() -> &'static [&'static str] {
        &[
            "gpu",
            "wifi",
            "bluetooth",
            "audio",
            "fingerprint",
            "printer",
            "storage",
        ]
    }

    /// Find a vendor entry by vendor id inside a category (case-insensitive).
    pub fn lookup(&self, category: &str, vendor_id: &str) -> Option<&VendorEntry> {
        let category = self.category(category)?;
        category
            .values()
            .find(|entry| entry.vendor_id.eq_ignore_ascii_case(vendor_id))
    }

    pub fn vendor_count(&self) -> usize {
        self.gpu.len()
            + self.wifi.len()
            + self.bluetooth.len()
            + self.audio.len()
            + self.fingerprint.len()
            + self.printer.len()
            + self.storage.len()
    }
}

// ---------------------------------------------------------------------- sysctl

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DataSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysctlEntry {
    pub key: String,
    pub value: String,
    #[serde(default = "default_severity")]
    pub severity: DataSeverity,
    #[serde(default)]
    pub explain: String,
}

fn default_severity() -> DataSeverity {
    DataSeverity::Info
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SysctlPresets {
    #[serde(default)]
    pub presets: BTreeMap<String, Vec<SysctlEntry>>,
}

impl SysctlPresets {
    pub fn group(&self, name: &str) -> &[SysctlEntry] {
        self.presets.get(name).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn names(&self) -> Vec<&str> {
        self.presets.keys().map(|key| key.as_str()).collect()
    }
}

// -------------------------------------------------------------------- services

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BloatService {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub safe_to_disable: bool,
    #[serde(default)]
    pub keep_if: String,
    #[serde(default)]
    pub reason: String,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ServicesBloat {
    #[serde(default)]
    pub services: Vec<BloatService>,
}

// ------------------------------------------------------------------- accessors

macro_rules! cached {
    ($name:ident, $ty:ty, $raw:expr, $parse:expr) => {
        pub fn $name() -> &'static $ty {
            static CACHE: OnceLock<$ty> = OnceLock::new();
            CACHE.get_or_init(|| {
                $parse($raw).unwrap_or_else(|err| {
                    // The embedded data is validated by the tests; reaching this
                    // branch means a developer broke the shipped data file.
                    panic!("embedded data file is invalid: {err}");
                })
            })
        }
    };
}

cached!(driver_database, DriverDatabase, DRIVER_DATABASE_YAML, |raw: &str| {
    serde_yaml::from_str::<DriverDatabase>(raw).map_err(Error::from)
});

cached!(sysctl_presets, SysctlPresets, SYSCTL_PRESETS_YAML, |raw: &str| {
    serde_yaml::from_str::<SysctlPresets>(raw).map_err(Error::from)
});

cached!(services_bloat, ServicesBloat, SERVICES_BLOAT_YAML, |raw: &str| {
    serde_yaml::from_str::<ServicesBloat>(raw).map_err(Error::from)
});

/// The package map is handed out by value: callers mutate/consume it freely and
/// the YAML is parsed exactly once per process.
pub fn package_map() -> BTreeMap<String, PackageSpec> {
    static CACHE: OnceLock<BTreeMap<String, PackageSpec>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            serde_yaml::from_str::<BTreeMap<String, PackageSpec>>(PACKAGE_MAP_YAML)
                .expect("embedded package_map.yaml is invalid")
        })
        .clone()
}

/// Domains from the hosts blocklist, comments and blanks removed.
pub fn hosts_blocklist() -> Vec<&'static str> {
    HOSTS_BLOCKLIST
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// Look up a logical package key; returns an empty list when unknown.
pub fn packages_for(key: &str, base: crate::distro::DistroBase) -> Vec<String> {
    package_map()
        .get(key)
        .map(|spec| spec.for_base(base))
        .unwrap_or_default()
}

/// Convenience: is this logical key known?
pub fn has_package_key(key: &str) -> bool {
    package_map().contains_key(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::distro::DistroBase;

    #[test]
    fn driver_database_parses_and_has_expected_shape() {
        let db = driver_database();
        assert!(db.vendor_count() >= 10, "driver database looks empty");
        let nvidia = db.lookup("gpu", "10de").expect("nvidia entry");
        assert_eq!(nvidia.name, "NVIDIA Corporation");
        assert!(nvidia.drivers.contains_key("nvidia"));
        assert!(nvidia.drivers.contains_key("nouveau"));
        assert_eq!(
            nvidia.device_name("2786"),
            Some("GeForce RTX 4070"),
            "RTX 4070 must be in the database"
        );
        assert_eq!(
            nvidia.recommended_driver(Some("2786")),
            Some("nvidia".to_string())
        );
    }

    #[test]
    fn every_driver_resolves_packages_for_every_base() {
        let db = driver_database();
        for category in DriverDatabase::category_names() {
            let Some(entries) = db.category(category) else {
                continue;
            };
            for (vendor, entry) in entries {
                assert!(!entry.drivers.is_empty(), "{category}/{vendor} has no drivers");
                for (name, driver) in &entry.drivers {
                    // `Unknown` has no package manager, so an empty list is correct.
                    for base in DistroBase::all().iter().filter(|base| **base != DistroBase::Unknown) {
                        let packages = driver.packages_for(base.id());
                        assert!(
                            !packages.is_empty(),
                            "{category}/{vendor}/{name} has no packages for {base}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn sysctl_presets_cover_the_five_groups() {
        let presets = sysctl_presets();
        for group in ["performance", "network", "security", "memory", "filesystem"] {
            assert!(!presets.group(group).is_empty(), "missing preset group {group}");
        }
        for entry in presets.group("network") {
            assert!(entry.key.contains('.'), "sysctl key {} looks wrong", entry.key);
            assert!(!entry.explain.is_empty(), "{} has no explanation", entry.key);
        }
    }

    #[test]
    fn bloat_services_are_well_formed() {
        let bloat = services_bloat();
        assert!(bloat.services.len() >= 10);
        for service in &bloat.services {
            assert!(!service.name.trim().is_empty());
            assert!(!service.reason.is_empty(), "{} has no reason", service.name);
        }
    }

    #[test]
    fn hosts_blocklist_has_no_comments_or_blanks() {
        let entries = hosts_blocklist();
        assert!(entries.len() > 20);
        assert!(entries.iter().all(|entry| !entry.starts_with('#')));
        assert!(entries.contains(&"telemetry.mozilla.org"));
    }

    #[test]
    fn package_lookup_helpers_work() {
        assert!(has_package_key("nvidia_driver"));
        assert!(!has_package_key("definitely_not_a_package"));
        assert!(packages_for("definitely_not_a_package", DistroBase::Arch).is_empty());
        assert_eq!(packages_for("git", DistroBase::Arch), vec!["git".to_string()]);
    }
}
