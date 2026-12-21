//! `thunderbolt` — bolt daemon and device authorisation.

use crate::modules::helpers::{ModuleMeta, PackageSetModule, UnitModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "thunderbolt",
            "Thunderbolt",
            "Installs bolt and enables device authorisation so DMA attacks are blocked.",
            Category::Hardware,
            RiskLevel::Medium,
        )
        .explain(
            "boltd implements the kernel's Thunderbolt security levels: new devices are \
             not authorised until you approve them, which protects against DMA attacks \
             from a plugged-in device.",
        ),
        &["bolt"],
    )
}

pub fn service() -> UnitModule {
    UnitModule::enable(
        ModuleMeta::new(
            "boltd",
            "Thunderbolt daemon",
            "Enables boltd at boot.",
            Category::Hardware,
            RiskLevel::Low,
        )
        .explain(
            "boltd implements the kernel's Thunderbolt authorisation levels; without it the controller keeps the firmware default, so enabling the daemon is what actually asks you before a new device gets DMA access.",
        ),
        &["boltd"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(service())]
}
