//! Typed access to `data/driver_database.yaml` for the driver manager.

use serde::{Deserialize, Serialize};

use crate::data::{self, DriverEntry, Tier};
use crate::distro::DistroBase;

/// What kind of device this is — drives grouping on the Drivers page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceType {
    Gpu,
    Wifi,
    Bluetooth,
    Audio,
    Printer,
    Scanner,
    Webcam,
    Fingerprint,
    Touchpad,
    Thunderbolt,
    Network,
    Storage,
    Other,
}

impl DeviceType {
    pub fn id(&self) -> &'static str {
        match self {
            DeviceType::Gpu => "gpu",
            DeviceType::Wifi => "wifi",
            DeviceType::Bluetooth => "bluetooth",
            DeviceType::Audio => "audio",
            DeviceType::Printer => "printer",
            DeviceType::Scanner => "scanner",
            DeviceType::Webcam => "webcam",
            DeviceType::Fingerprint => "fingerprint",
            DeviceType::Touchpad => "touchpad",
            DeviceType::Thunderbolt => "thunderbolt",
            DeviceType::Network => "network",
            DeviceType::Storage => "storage",
            DeviceType::Other => "other",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            DeviceType::Gpu => "Graphics",
            DeviceType::Wifi => "Wi-Fi",
            DeviceType::Bluetooth => "Bluetooth",
            DeviceType::Audio => "Audio",
            DeviceType::Printer => "Printers",
            DeviceType::Scanner => "Scanners",
            DeviceType::Webcam => "Webcams",
            DeviceType::Fingerprint => "Fingerprint",
            DeviceType::Touchpad => "Touchpad",
            DeviceType::Thunderbolt => "Thunderbolt",
            DeviceType::Network => "Ethernet",
            DeviceType::Storage => "Storage",
            DeviceType::Other => "Other",
        }
    }

    /// Database category name, when this type has one.
    pub fn database_category(&self) -> Option<&'static str> {
        match self {
            DeviceType::Gpu => Some("gpu"),
            DeviceType::Wifi => Some("wifi"),
            DeviceType::Bluetooth => Some("bluetooth"),
            DeviceType::Audio => Some("audio"),
            DeviceType::Fingerprint => Some("fingerprint"),
            DeviceType::Printer => Some("printer"),
            DeviceType::Storage => Some("storage"),
            _ => None,
        }
    }

    pub fn all() -> &'static [DeviceType] {
        &[
            DeviceType::Gpu,
            DeviceType::Wifi,
            DeviceType::Bluetooth,
            DeviceType::Audio,
            DeviceType::Storage,
            DeviceType::Printer,
            DeviceType::Scanner,
            DeviceType::Webcam,
            DeviceType::Fingerprint,
            DeviceType::Touchpad,
            DeviceType::Thunderbolt,
            DeviceType::Network,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BusType {
    Pci,
    Usb,
    Platform,
}

impl BusType {
    pub fn id(&self) -> &'static str {
        match self {
            BusType::Pci => "pci",
            BusType::Usb => "usb",
            BusType::Platform => "platform",
        }
    }
}

/// A driver we know about, resolved for the running distribution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInfo {
    /// Database key, e.g. `nvidia`, `wl`, `amdgpu`.
    pub name: String,
    /// Kernel module name.
    pub module: String,
    pub driver_type: data::DriverKind,
    /// Packages to install on this distribution.
    pub packages: Vec<String>,
    /// Firmware packages, when the driver needs them.
    pub firmware: Vec<String>,
    pub version: Option<String>,
    pub features: Vec<String>,
    pub performance_tier: Tier,
    pub notes: Option<String>,
}

impl DriverInfo {
    pub fn from_entry(name: &str, entry: &DriverEntry, base: DistroBase) -> DriverInfo {
        DriverInfo {
            name: name.to_string(),
            module: name.replace('-', "_"),
            driver_type: entry.kind,
            packages: entry.packages_for(base.id()),
            firmware: entry.firmware_for(base.id()),
            version: None,
            features: entry.features.clone(),
            performance_tier: entry.performance.unwrap_or(Tier::Good),
            notes: entry.notes.clone(),
        }
    }

    pub fn is_proprietary(&self) -> bool {
        matches!(self.driver_type, data::DriverKind::Proprietary)
    }

    /// "vulkan, cuda, nvenc" for the device card.
    pub fn feature_list(&self) -> String {
        self.features.join(", ")
    }
}

/// The database entry that matched a vendor id, plus the recommended driver.
#[derive(Debug, Clone)]
pub struct VendorMatch {
    pub category: &'static str,
    pub vendor_name: String,
    pub vendor_key: String,
    pub device_name: Option<String>,
    pub recommended: Option<DriverInfo>,
    pub alternatives: Vec<DriverInfo>,
}

impl VendorMatch {
    pub fn recommend_for(
        category: &str,
        vendor_key: &str,
        vendor_id: &str,
        device_id: &str,
        base: DistroBase,
    ) -> Option<VendorMatch> {
        let database = data::driver_database();
        let vendors = database.category(category)?;
        // Match on the PCI/USB vendor id first, then on the semantic key
        // (`nvidia`, `broadcom`, …) which is what profiles and docs use.
        let (vendor_key, entry) = vendors
            .iter()
            .find(|(_, entry)| entry.vendor_id.eq_ignore_ascii_case(vendor_id))
            .or_else(|| vendors.get_key_value(vendor_key))?;

        let device_name = entry.device_name(device_id).map(|name| name.to_string());
        let recommended_name = entry.recommended_driver(Some(device_id))?;
        let recommended = entry
            .drivers
            .get(&recommended_name)
            .map(|driver| DriverInfo::from_entry(&recommended_name, driver, base));

        let mut alternatives: Vec<DriverInfo> = entry
            .drivers
            .iter()
            .filter(|(name, _)| **name != recommended_name)
            .map(|(name, driver)| DriverInfo::from_entry(name, driver, base))
            .collect();
        alternatives.sort_by_key(|driver| std::cmp::Reverse(driver.performance_tier));

        Some(VendorMatch {
            category: match category {
                "gpu" => "gpu",
                "wifi" => "wifi",
                "bluetooth" => "bluetooth",
                "audio" => "audio",
                "fingerprint" => "fingerprint",
                "printer" => "printer",
                "storage" => "storage",
                _ => "other",
            },
            vendor_name: entry.name.clone(),
            vendor_key: vendor_key.clone(),
            device_name,
            recommended,
            alternatives,
        })
    }

    /// Human readable device label ("NVIDIA Corporation GeForce RTX 4070").
    pub fn label(&self, fallback: &str) -> String {
        match &self.device_name {
            Some(name) => format!("{} {}", self.vendor_name, name),
            None => format!("{} {}", self.vendor_name, fallback),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_devices_match_the_database() {
        let matched = VendorMatch::recommend_for("gpu", "nvidia", "10de", "2786", DistroBase::Arch)
            .expect("nvidia 2786 must be known");
        assert_eq!(matched.vendor_name, "NVIDIA Corporation");
        assert_eq!(matched.device_name.as_deref(), Some("GeForce RTX 4070"));
        let recommended = matched.recommended.expect("recommendation");
        assert_eq!(recommended.name, "nvidia");
        assert!(recommended.packages.contains(&"nvidia".to_string()));
        assert!(recommended.features.contains(&"cuda".to_string()));
        assert!(!matched.alternatives.is_empty());
    }

    #[test]
    fn unknown_vendor_and_unknown_device_are_handled() {
        assert!(VendorMatch::recommend_for("gpu", "x", "ffff", "0000", DistroBase::Debian).is_none());
        // Known vendor, unknown device: fall back to the vendor default driver.
        let matched =
            VendorMatch::recommend_for("gpu", "amd", "1002", "ffff", DistroBase::Debian)
                .expect("vendor default");
        assert_eq!(matched.recommended.unwrap().name, "amdgpu");
        assert!(matched.device_name.is_none());
    }

    #[test]
    fn driver_packages_are_resolved_per_distribution() {
        let debian = VendorMatch::recommend_for("wifi", "broadcom", "14e4", "4365", DistroBase::Debian)
            .unwrap()
            .recommended
            .unwrap();
        assert_eq!(debian.packages, vec!["broadcom-sta-dkms".to_string()]);
        assert!(debian.is_proprietary());
        let arch = VendorMatch::recommend_for("wifi", "broadcom", "14e4", "4365", DistroBase::Arch)
            .unwrap()
            .recommended
            .unwrap();
        assert_eq!(arch.packages, vec!["broadcom-wl-dkms".to_string()]);
    }

    #[test]
    fn device_type_categories_are_consistent() {
        for device_type in DeviceType::all() {
            if let Some(category) = device_type.database_category() {
                assert!(data::driver_database().category(category).is_some(), "{category}");
            }
            assert!(!device_type.label().is_empty());
        }
    }
}
