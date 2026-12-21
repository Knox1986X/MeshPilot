//! `packages` — the base CLI toolkit every Linux machine wants.

use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn basics() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "packages",
            "Base packages",
            "git, curl and htop — the three tools you miss first on a fresh install.",
            Category::Software,
            RiskLevel::Low,
        )
        .explain(
            "Nothing clever here: a fresh install usually lacks git (dotfiles), curl \
             (install scripts) and htop (finding the process that eats your CPU).",
        ),
        &["git", "curl", "htop"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(basics())]
}
