//! Integrations: phone, cloud storage and NAS.

pub mod cloud;
pub mod nas;
pub mod phone;

use crate::modules::traits::Module;

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(phone::modules());
    all.extend(cloud::modules());
    all.extend(nas::modules());
    all
}
