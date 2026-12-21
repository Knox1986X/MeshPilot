//! `audio` — HDA/SOF firmware and the PipeWire stack.

use crate::modules::drivers::{DeviceType, DriverModule};
use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn module() -> DriverModule {
    DriverModule::new(DeviceType::Audio)
}

/// SOF firmware is what makes speakers work on most 2019+ Intel laptops.
pub fn sof() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "sof_firmware",
            "Sound Open Firmware",
            "Installs firmware-sof and the PipeWire/ALSA user-space stack.",
            Category::Drivers,
            RiskLevel::Low,
        )
        .explain(
            "Modern laptops route audio through a DSP that needs Sound Open Firmware. \
             Without it you get a 'dummy output' device — the hardware is fine, the \
             firmware is missing.",
        ),
        &["sof_firmware", "alsa_utils", "pipewire"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module()), Box::new(sof())]
}
