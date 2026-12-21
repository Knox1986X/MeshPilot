//! Security modules: hardening, privacy, encryption, CVEs, rootkits, ports, audit
//! and sandboxing.

pub mod audit;
pub mod encryption;
pub mod hardening;
pub mod ports;
pub mod privacy;
pub mod rootkit;
pub mod sandbox;
pub mod vulnerability;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(hardening::modules());
    all.extend(privacy::modules());
    all.extend(encryption::modules());
    all.extend(vulnerability::modules());
    all.extend(ports::modules());
    all.extend(rootkit::modules());
    all.extend(audit::modules());
    all.extend(sandbox::modules());
    all
}
