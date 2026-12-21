//! Performance modules: kernel knobs, CPU governor, memory, zram, boot, disks,
//! filesystems, cgroups, gaming and custom kernels.

pub mod boot;
pub mod cgroups;
pub mod cpu;
pub mod custom_kernel;
pub mod disk;
pub mod filesystem;
pub mod gaming;
pub mod kernel;
pub mod memory;
pub mod zram;

use crate::modules::traits::Module;

/// Every module of this category, in sidebar order.
pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(kernel::modules());
    all.extend(cpu::modules());
    all.extend(memory::modules());
    all.extend(zram::modules());
    all.extend(disk::modules());
    all.extend(filesystem::modules());
    all.extend(boot::modules());
    all.extend(cgroups::modules());
    all.extend(gaming::modules());
    all.extend(custom_kernel::modules());
    all
}
