//! `phone` — KDE Connect / GSConnect.

use crate::modules::helpers::{ModuleMeta, PackageSetModule, UnitModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "phone",
            "Phone integration",
            "KDE Connect (or GSConnect on GNOME) for notifications, clipboard and file \
             transfer between phone and desktop.",
            Category::Integrations,
            RiskLevel::Low,
        )
        .explain(
            "KDE Connect pairs over the local network with an explicit confirmation on both \
             devices; it needs Avahi/mDNS to find the phone, which is why the daemon is part \
             of this module.",
        ),
        &["kdeconnect", "avahi"],
    )
}

pub fn firewall_hint() -> UnitModule {
    UnitModule::enable(
        ModuleMeta::new(
            "phone_port",
            "KDE Connect firewall helper",
            "Ensures avahi-daemon is running so devices can be discovered.",
            Category::Integrations,
            RiskLevel::Low,
        )
        .explain(
            "KDE Connect finds phones over mDNS, which only answers while avahi-daemon is running. No extra firewall port is opened beyond the mDNS one.",
        ),
        &["avahi-daemon"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(firewall_hint())]
}
