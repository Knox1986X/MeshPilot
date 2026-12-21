//! Maintenance modules: cleanup, updates, health, timers and self-healing.

pub mod cleanup;
pub mod health;
pub mod scheduler;
pub mod self_heal;
pub mod services;
pub mod updates;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(cleanup::modules());
    all.extend(updates::modules());
    all.extend(health::modules());
    all.extend(scheduler::modules());
    all.extend(self_heal::modules());
    all.extend(services::modules());
    all
}
