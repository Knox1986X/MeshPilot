//! `sane` — flatbed/document scanner support (SANE).

use crate::modules::drivers::{DeviceType, DriverModule};
use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn backends() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "sane",
            "Scanner backends",
            "SANE backends plus the udev rules that give your user access to the device.",
            Category::Hardware,
            RiskLevel::Low,
        )
        .explain(
            "Many multifunction printers scan fine with plain sane-backends; the udev \
             rules in the package are what allow a normal user to open /dev/usb/scanner.",
        ),
        &["sane"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(DriverModule::new(DeviceType::Scanner)),
        Box::new(backends()),
    ]
}
