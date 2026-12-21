//! Virtualisation: guest detection and container runtimes.

pub mod docker;
pub mod vm;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(vm::modules());
    all.extend(docker::modules());
    all
}
