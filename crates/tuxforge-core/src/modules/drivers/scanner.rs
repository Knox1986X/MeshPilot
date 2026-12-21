//! Device scanner: sysfs → [`HardwareDevice`] with a driver verdict.
//!
//! Pure functions over the [`SystemContext`] inventory: no `lspci`, no `lsusb`,
//! no modalias lookups. Everything comes from `/sys/bus/{pci,usb}/devices`, which
//! is present on every distribution and also inside containers.

use serde::{Deserialize, Serialize};

use crate::data::Tier;
use crate::hardware::{PciDevice, UsbDevice};
use crate::modules::drivers::database::{BusType, DeviceType, DriverInfo, VendorMatch};
use crate::SystemContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DriverStatus {
    /// The recommended driver is loaded.
    Optimal,
    /// A driver is loaded, but a better one exists.
    Suboptimal,
    /// No driver bound at all (or only a firmware package missing).
    Missing,
    Unknown,
}

impl DriverStatus {
    pub fn id(&self) -> &'static str {
        match self {
            DriverStatus::Optimal => "optimal",
            DriverStatus::Suboptimal => "suboptimal",
            DriverStatus::Missing => "missing",
            DriverStatus::Unknown => "unknown",
        }
    }

    /// 0–100 contribution of one device to the driver score.
    pub fn score(&self) -> u8 {
        match self {
            DriverStatus::Optimal => 100,
            DriverStatus::Suboptimal => 55,
            DriverStatus::Missing => 10,
            DriverStatus::Unknown => 80,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareDevice {
    pub device_type: DeviceType,
    pub vendor_id: String,
    pub device_id: String,
    pub vendor_name: String,
    pub device_name: String,
    pub bus: BusType,
    /// sysfs slot or USB path, for de-duplication in the UI.
    pub address: String,
    pub current_driver: Option<DriverInfo>,
    pub recommended_driver: Option<DriverInfo>,
    pub available_drivers: Vec<DriverInfo>,
    pub status: DriverStatus,
}

impl HardwareDevice {
    pub fn id(&self) -> String {
        format!("{}:{}:{}", self.bus.id(), self.vendor_id, self.device_id)
    }

    pub fn pci_id(&self) -> String {
        format!("{}:{}", self.vendor_id, self.device_id)
    }

    pub fn needs_attention(&self) -> bool {
        matches!(
            self.status,
            DriverStatus::Suboptimal | DriverStatus::Missing
        )
    }

    pub fn is_better(&self) -> bool {
        match (&self.current_driver, &self.recommended_driver) {
            (Some(current), Some(recommended)) => recommended.performance_tier > current.performance_tier,
            _ => false,
        }
    }
}

/// Which [`DeviceType`] a PCI class code maps to, before the database is consulted.
pub fn device_type_for_pci(device: &PciDevice) -> DeviceType {
    if device.is_gpu() {
        return DeviceType::Gpu;
    }
    if device.is_bluetooth() {
        return DeviceType::Bluetooth;
    }
    if device.is_network() {
        // 0x0280 is "network controller / wireless"; everything else is wired.
        return if device.class.starts_with("0x0280") {
            DeviceType::Wifi
        } else {
            DeviceType::Network
        };
    }
    if device.is_audio() {
        return DeviceType::Audio;
    }
    if device.class.starts_with("0x01") {
        return DeviceType::Storage;
    }
    DeviceType::Other
}

/// Everything we could work out about one device's driver situation.
struct Verdict {
    current: Option<DriverInfo>,
    recommended: Option<DriverInfo>,
    alternatives: Vec<DriverInfo>,
    status: DriverStatus,
    vendor_name: Option<String>,
    device_name: Option<String>,
}

/// Consult the database and compare it with the module sysfs says is bound.
fn verdict(
    device_type: DeviceType,
    vendor_id: &str,
    device_id: &str,
    current_module: Option<&str>,
    ctx: &SystemContext,
) -> Verdict {
    let bare = Verdict {
        current: current_module.map(|module| DriverInfo {
            name: module.to_string(),
            module: module.to_string(),
            driver_type: crate::data::DriverKind::Opensource,
            packages: Vec::new(),
            firmware: Vec::new(),
            version: None,
            features: Vec::new(),
            performance_tier: Tier::Good,
            notes: None,
        }),
        recommended: None,
        alternatives: Vec::new(),
        status: DriverStatus::Unknown,
        vendor_name: None,
        device_name: None,
    };

    let Some(category) = device_type.database_category() else {
        return bare;
    };
    let Some(matched) =
        VendorMatch::recommend_for(category, &device_type.id(), vendor_id, device_id, ctx.distro.base)
    else {
        // Not in the database: we still know whether *a* driver is bound.
        let mut verdict = bare;
        verdict.status = if verdict.current.is_some() {
            DriverStatus::Unknown
        } else {
            DriverStatus::Missing
        };
        return verdict;
    };

    let current = bare.current.clone();
    let recommended = matched.recommended.clone();
    let status = match (&current, &recommended) {
        (None, Some(_)) => DriverStatus::Missing,
        (Some(current), Some(recommended)) => {
            if current.module == recommended.module
                || current.module == recommended.name.replace('-', "_")
            {
                DriverStatus::Optimal
            } else {
                DriverStatus::Suboptimal
            }
        }
        (Some(_), None) => DriverStatus::Unknown,
        (None, None) => DriverStatus::Missing,
    };

    Verdict {
        current,
        recommended,
        alternatives: matched.alternatives,
        status,
        vendor_name: Some(matched.vendor_name),
        device_name: matched.device_name,
    }
}

/// Friendly vendor name from the database, falling back to `pci.ids` and finally
/// to the raw id.
fn vendor_label(ctx: &SystemContext, vendor_id: &str, hint: Option<String>) -> String {
    if let Some(name) = hint {
        return name;
    }
    let database = crate::data::driver_database();
    let known = database
        .gpu
        .values()
        .chain(database.wifi.values())
        .chain(database.bluetooth.values())
        .chain(database.audio.values())
        .chain(database.fingerprint.values())
        .chain(database.printer.values())
        .chain(database.storage.values())
        .find(|entry| entry.vendor_id.eq_ignore_ascii_case(vendor_id))
        .map(|entry| entry.name.clone());
    if let Some(name) = known {
        return name;
    }
    ctx.paths
        .read("/usr/share/hwdata/pci.ids")
        .and_then(|ids| {
            ids.lines()
                .find(|line| line.starts_with(vendor_id))
                .map(|line| line[vendor_id.len()..].trim().to_string())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("Vendor {vendor_id}"))
}

/// Scan every PCI and USB device and decide whether its driver is right.
pub fn scan_devices(ctx: &SystemContext) -> Vec<HardwareDevice> {
    let mut devices: Vec<HardwareDevice> = Vec::new();

    for pci in &ctx.hardware.pci {
        let mut device_type = device_type_for_pci(pci);
        if device_type == DeviceType::Other {
            continue;
        }
        // Refine: a "network" device whose vendor is in the Wi-Fi database is Wi-Fi.
        if device_type == DeviceType::Network {
            if let Some(database) = crate::data::driver_database().category("wifi") {
                if database
                    .values()
                    .any(|entry| entry.vendor_id.eq_ignore_ascii_case(&pci.vendor_id))
                {
                    device_type = DeviceType::Wifi;
                }
            }
        }

        let verdict = verdict(
            device_type,
            &pci.vendor_id,
            &pci.device_id,
            pci.driver.as_deref(),
            ctx,
        );
        let vendor_name = vendor_label(ctx, &pci.vendor_id, verdict.vendor_name);
        let device_name = verdict.device_name.unwrap_or_else(|| {
            format!("{} [{}:{}]", pci.class_name, pci.vendor_id, pci.device_id)
        });

        devices.push(HardwareDevice {
            device_type,
            vendor_id: pci.vendor_id.clone(),
            device_id: pci.device_id.clone(),
            vendor_name,
            device_name,
            bus: BusType::Pci,
            address: pci.slot.clone(),
            current_driver: verdict.current,
            recommended_driver: verdict.recommended,
            available_drivers: verdict.alternatives,
            status: verdict.status,
        });
    }

    for usb in &ctx.hardware.usb {
        let device_type = device_type_for_usb(usb);
        if device_type == DeviceType::Other {
            continue;
        }
        let verdict = verdict(
            device_type,
            &usb.vendor_id,
            &usb.product_id,
            usb.driver.as_deref(),
            ctx,
        );
        let vendor_name = if usb.manufacturer.is_empty() {
            vendor_label(ctx, &usb.vendor_id, verdict.vendor_name)
        } else {
            usb.manufacturer.clone()
        };
        let device_name = if usb.product.is_empty() {
            verdict
                .device_name
                .unwrap_or_else(|| format!("{} [{}:{}]", device_type.label(), usb.vendor_id, usb.product_id))
        } else {
            usb.product.clone()
        };

        devices.push(HardwareDevice {
            device_type,
            vendor_id: usb.vendor_id.clone(),
            device_id: usb.product_id.clone(),
            vendor_name,
            device_name,
            bus: BusType::Usb,
            address: format!("usb{}-{}", usb.bus, usb.device),
            current_driver: verdict.current,
            recommended_driver: verdict.recommended,
            available_drivers: verdict.alternatives,
            status: verdict.status,
        });
    }

    // De-duplicate: identical devices on the same bus are shown once.
    devices.sort_by(|a, b| (a.device_type, &a.address).cmp(&(b.device_type, &b.address)));
    devices.dedup_by(|a, b| a.id() == b.id() && a.bus == b.bus && a.address == b.address);
    devices
}

fn device_type_for_usb(device: &UsbDevice) -> DeviceType {
    let database = crate::data::driver_database();
    let matches = |category: &str| {
        database
            .category(category)
            .map(|entries| {
                entries
                    .values()
                    .any(|entry| entry.vendor_id.eq_ignore_ascii_case(&device.vendor_id))
            })
            .unwrap_or(false)
    };
    if matches("bluetooth") {
        DeviceType::Bluetooth
    } else if matches("wifi") {
        DeviceType::Wifi
    } else if matches("fingerprint") {
        DeviceType::Fingerprint
    } else if matches("printer") {
        DeviceType::Printer
    } else {
        DeviceType::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::drivers::database::DeviceType;
    use crate::testing;
    use std::path::Path;

    fn seed_gpu(root: &Path, vendor: &str, device: &str, driver: Option<&str>) {
        let slot = format!("{}/sys/bus/pci/devices/0000:01:00.0", root.display());
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(format!("{slot}/vendor"), format!("0x{vendor}\n")).unwrap();
        std::fs::write(format!("{slot}/device"), format!("0x{device}\n")).unwrap();
        std::fs::write(format!("{slot}/class"), "0x030000\n").unwrap();
        if let Some(driver) = driver {
            let module_dir = format!("{}/sys/bus/pci/drivers/{driver}", root.display());
            std::fs::create_dir_all(&module_dir).unwrap();
            std::os::unix::fs::symlink(&module_dir, format!("{slot}/driver")).unwrap();
        }
    }

    #[tokio::test]
    async fn nvidia_with_nouveau_is_suboptimal() {
        let dir = tempfile::tempdir().unwrap();
        testing::seed_fixture_root(dir.path(), testing::UBUNTU_OS_RELEASE);
        seed_gpu(dir.path(), "10de", "2786", Some("nouveau"));
        let ctx = testing::context_at(dir.path());

        let devices = scan_devices(&ctx);
        let gpu = devices
            .iter()
            .find(|device| device.device_type == DeviceType::Gpu)
            .expect("gpu detected");
        assert_eq!(gpu.status, DriverStatus::Suboptimal);
        assert_eq!(gpu.current_driver.as_ref().unwrap().module, "nouveau");
        assert!(gpu.is_better());
        let recommended = gpu.recommended_driver.as_ref().unwrap();
        assert_eq!(recommended.name, "nvidia");
        assert!(recommended.packages.contains(&"nvidia-driver".to_string()));
    }

    #[tokio::test]
    async fn nvidia_with_nvidia_is_optimal() {
        let dir = tempfile::tempdir().unwrap();
        testing::seed_fixture_root(dir.path(), testing::ARCH_OS_RELEASE);
        seed_gpu(dir.path(), "10de", "2786", Some("nvidia"));
        let ctx = testing::context_at(dir.path());
        let gpu = scan_devices(&ctx)
            .into_iter()
            .find(|device| device.device_type == DeviceType::Gpu)
            .unwrap();
        assert_eq!(gpu.status, DriverStatus::Optimal);
        assert!(!gpu.needs_attention());
    }

    #[tokio::test]
    async fn missing_driver_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        testing::seed_fixture_root(dir.path(), testing::FEDORA_OS_RELEASE);
        seed_gpu(dir.path(), "8086", "46a6", None);
        let ctx = testing::context_at(dir.path());
        let gpu = scan_devices(&ctx).into_iter().next().unwrap();
        assert_eq!(gpu.status, DriverStatus::Missing);
        assert_eq!(gpu.recommended_driver.as_ref().unwrap().name, "i915");
    }
}
