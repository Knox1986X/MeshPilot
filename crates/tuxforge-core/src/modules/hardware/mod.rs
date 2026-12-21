//! Hardware modules: thermals, power, displays, input, USB power and storage
//! health.

pub mod display;
pub mod input;
pub mod power;
pub mod storage_health;
pub mod thermal;
pub mod usb_power;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(thermal::modules());
    all.extend(power::modules());
    all.extend(display::modules());
    all.extend(input::modules());
    all.extend(usb_power::modules());
    all.extend(storage_health::modules());
    all
}
