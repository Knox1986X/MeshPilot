//! `bluetooth` — BlueZ plus aptX/LDAC codecs through PipeWire.

use crate::modules::drivers::{DeviceType, DriverModule};
use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn module() -> DriverModule {
    DriverModule::new(DeviceType::Bluetooth)
}

pub fn codecs() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "bt_codecs",
            "Bluetooth audio codecs",
            "BlueZ, the PipeWire Bluetooth SPA plugin and the free aptX/LDAC codecs.",
            Category::Drivers,
            RiskLevel::Low,
        )
        .explain(
            "Out of the box BlueZ only offers SBC, which sounds flat. Installing the \
             PipeWire codec support unlocks AAC, aptX, aptX HD and LDAC for headsets \
             that support them.",
        ),
        &["bluez", "bluez_utils", "pipewire_codecs"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module()), Box::new(codecs())]
}
