//! Software modules: base packages, ecosystem managers, dev tools, codecs,
//! browsers and shell ergonomics.

pub mod browser;
pub mod codecs;
pub mod devtools;
pub mod ecosystems;
pub mod packages;
pub mod shell;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(packages::modules());
    all.extend(ecosystems::modules());
    all.extend(devtools::modules());
    all.extend(codecs::modules());
    all.extend(browser::modules());
    all.extend(shell::modules());
    all
}
