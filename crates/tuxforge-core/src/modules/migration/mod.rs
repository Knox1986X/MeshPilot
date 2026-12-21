//! Migration modules: export/import a machine profile, snapshots, dotfiles and
//! dual-boot helpers.

pub mod distro_migrator;
pub mod dotfiles;
pub mod dualboot;
pub mod machine_cloner;
pub mod snapshot;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(distro_migrator::modules());
    all.extend(machine_cloner::modules());
    all.extend(snapshot::modules());
    all.extend(dotfiles::modules());
    all.extend(dualboot::modules());
    all
}
