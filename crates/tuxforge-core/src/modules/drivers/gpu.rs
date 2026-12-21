//! `gpu` — NVIDIA / AMD / Intel graphics driver selection.

use crate::modules::drivers::{DeviceType, DriverModule};
use crate::modules::traits::Module;

pub fn module() -> DriverModule {
    DriverModule::new(DeviceType::Gpu)
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
