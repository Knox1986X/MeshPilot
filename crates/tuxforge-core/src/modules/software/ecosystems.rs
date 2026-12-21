//! `ecosystems` — Flatpak with Flathub, and Snap awareness.

use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn flatpak() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "ecosystems",
            "Flatpak",
            "Installs Flatpak and points it at Flathub, the largest sandboxed app store.",
            Category::Software,
            RiskLevel::Low,
        )
        .explain(
            "Flatpak ships apps with their own runtimes, so a distribution upgrade never \
             breaks them. Flathub is the upstream remote every guide assumes.",
        ),
        &["flatpak"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(flatpak())]
}
