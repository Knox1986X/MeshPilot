//! `printer` — CUPS, Avahi and vendor drivers.

use crate::modules::helpers::{ModuleMeta, PackageSetModule, UnitModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn stack() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "printer",
            "Printing (CUPS)",
            "CUPS, the full driver collection and Avahi for network printers.",
            Category::Hardware,
            RiskLevel::Low,
        )
        .explain(
            "cups is the print spooler; printer-driver-all pulls in the drivers for \
             most vendors, and Avahi finds printers that advertise themselves over mDNS.",
        ),
        &["cups", "avahi"],
    )
}

pub fn service() -> UnitModule {
    UnitModule::enable(
        ModuleMeta::new(
            "printing",
            "Print services",
            "Enables cups and avahi-daemon at boot.",
            Category::Hardware,
            RiskLevel::Low,
        )
        .explain(
            "cups is the print spooler and avahi-daemon is what makes a network printer discoverable after a restart. Both ship with the distro and can be disabled again with tuxforge rollback.",
        ),
        &["cups", "avahi-daemon"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(stack()), Box::new(service())]
}
