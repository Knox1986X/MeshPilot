//! Network modules: mirrors, DNS, TCP stack, firewall, VPN, QoS, DPI bypass and
//! per-network profiles.

pub mod dns;
pub mod dpi_bypass;
pub mod firewall;
pub mod mirrors;
pub mod profiles;
pub mod qos;
pub mod stack;
pub mod vpn;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(mirrors::modules());
    all.extend(dns::modules());
    all.extend(stack::modules());
    all.extend(firewall::modules());
    all.extend(dpi_bypass::modules());
    all.extend(vpn::modules());
    all.extend(qos::modules());
    all.extend(profiles::modules());
    all
}
