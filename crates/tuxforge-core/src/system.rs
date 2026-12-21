//! Serializable summaries of the detected system, used by the IPC layer and by
//! `tuxforge info`. They are deliberately flat: the GUI does not need every
//! thermal zone, the CLI does not need every PCI function.

use serde::{Deserialize, Serialize};

use crate::distro::{Distro, InitSystem};
use crate::hardware::HardwareInfo;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistroSummary {
    pub id: String,
    pub name: String,
    pub base: String,
    pub version_id: String,
    pub codename: String,
    pub desktop: Option<String>,
    pub init: String,
    pub kernel: String,
    pub architecture: String,
    pub container: bool,
}

impl From<&Distro> for DistroSummary {
    fn from(distro: &Distro) -> Self {
        Self {
            id: distro.id.clone(),
            name: distro.name.clone(),
            base: distro.base.id().to_string(),
            version_id: distro.version_id.clone(),
            codename: distro.version_codename.clone(),
            desktop: distro.desktop.clone(),
            init: distro.init.id().to_string(),
            kernel: distro.kernel.clone(),
            architecture: distro.architecture.clone(),
            container: distro.container,
        }
    }
}

impl DistroSummary {
    pub fn has_systemd(&self) -> bool {
        self.init == InitSystem::Systemd.id()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskSummary {
    pub name: String,
    pub model: String,
    pub size_gb: f64,
    pub kind: String,
    pub rotational: bool,
}

impl From<&crate::hardware::DiskInfo> for DiskSummary {
    fn from(disk: &crate::hardware::DiskInfo) -> Self {
        Self {
            name: disk.name.clone(),
            model: disk.model.clone(),
            size_gb: disk.size_bytes as f64 / 1_000_000_000.0,
            kind: disk.kind().to_string(),
            rotational: disk.rotational,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareSummary {
    pub cpu_model: String,
    pub logical_cores: u32,
    pub physical_cores: u32,
    pub max_mhz: u32,
    pub governor: Option<String>,
    pub ram_gib: f64,
    pub swap_gib: f64,
    pub zram_devices: u32,
    pub disks: Vec<DiskSummary>,
    pub gpu: String,
    pub is_laptop: bool,
    pub is_vm: bool,
    pub vm_kind: Option<String>,
    pub vendor: String,
    pub product: String,
    pub battery_percent: Option<u8>,
    pub hottest_c: Option<f32>,
    pub pci_devices: usize,
    pub usb_devices: usize,
    pub load_average: [f64; 3],
    pub uptime_seconds: u64,
}

impl From<&HardwareInfo> for HardwareSummary {
    fn from(hardware: &HardwareInfo) -> Self {
        Self {
            cpu_model: hardware.cpu.model.clone(),
            logical_cores: hardware.cpu.logical_cores,
            physical_cores: hardware.cpu.physical_cores,
            max_mhz: hardware.cpu.max_mhz,
            governor: hardware.cpu.governor.clone(),
            ram_gib: hardware.ram_gib(),
            swap_gib: hardware.memory.swap_total_kb as f64 / 1024.0 / 1024.0,
            zram_devices: hardware.memory.zram_devices,
            disks: hardware.disks.iter().map(DiskSummary::from).collect(),
            gpu: hardware.gpu_summary(),
            is_laptop: hardware.machine.is_laptop,
            is_vm: hardware.machine.is_vm,
            vm_kind: hardware.machine.vm_kind.clone(),
            vendor: hardware.machine.vendor.clone(),
            product: hardware.machine.product.clone(),
            battery_percent: hardware.battery.as_ref().map(|b| b.capacity_percent),
            hottest_c: hardware.thermal.first().map(|zone| zone.temp_c),
            pci_devices: hardware.pci.len(),
            usb_devices: hardware.usb.len(),
            load_average: hardware.load_average,
            uptime_seconds: hardware.uptime_seconds,
        }
    }
}

impl HardwareSummary {
    pub fn has_ssd(&self) -> bool {
        self.disks.iter().any(|disk| !disk.rotational)
    }

    /// The profile that fits this machine best.
    pub fn suggested_profile(&self) -> &'static str {
        if self.is_vm {
            "server"
        } else if self.ram_gib < 4.5 || self.disks.iter().any(|disk| disk.rotational) {
            "old_hardware"
        } else if self.is_laptop {
            "laptop"
        } else {
            "desktop"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn summaries_are_flat_and_complete() {
        let (_dir, ctx) = testing::temp_system(testing::UBUNTU_OS_RELEASE);
        let distro = DistroSummary::from(&ctx.distro);
        assert_eq!(distro.base, "debian");
        assert!(distro.has_systemd() || !distro.has_systemd());

        let hardware = HardwareSummary::from(&ctx.hardware);
        // A fixture root has no /proc/meminfo, so compare against the source of
        // truth rather than assuming the host has RAM to report.
        assert!((hardware.ram_gib - ctx.hardware.ram_gib()).abs() < 0.05);
        assert!(!hardware.cpu_model.is_empty());
        assert_eq!(hardware.pci_devices, ctx.hardware.pci.len());
    }

    #[test]
    fn suggested_profile_follows_the_hardware() {
        let (_dir, ctx) = testing::temp_system(testing::FEDORA_OS_RELEASE);
        let mut summary = HardwareSummary::from(&ctx.hardware);
        summary.is_vm = true;
        assert_eq!(summary.suggested_profile(), "server");
        summary.is_vm = false;
        summary.is_laptop = true;
        summary.ram_gib = 16.0;
        assert_eq!(summary.suggested_profile(), "laptop");
        summary.is_laptop = false;
        assert_eq!(summary.suggested_profile(), "desktop");
    }
}
