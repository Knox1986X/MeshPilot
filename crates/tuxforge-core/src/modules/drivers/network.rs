//! `network_driver` — Ethernet adapters and firmware.

use crate::distro::DistroBase;
use crate::modules::drivers::{DeviceType, DriverModule};
use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn firmware() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "network_driver",
            "Ethernet firmware",
            "linux-firmware and the wireless regulatory database.",
            Category::Drivers,
            RiskLevel::Low,
        )
        .on_bases(&[DistroBase::Debian, DistroBase::Fedora, DistroBase::Arch, DistroBase::Suse]),
        &["linux_firmware", "iw"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(DriverModule::new(DeviceType::Network)),
        Box::new(firmware()),
    ]
}
