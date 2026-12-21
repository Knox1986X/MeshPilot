//! `vm` — guest detection and guest-tool installation.

use crate::SystemContext;
use crate::modules::helpers::{ModuleMeta, PackageSetModule, ProbeModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn guest_tools() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "vm",
            "Guest tools",
            "qemu-guest-agent and spice-vdagent: clipboard sharing, dynamic resolution \
             and graceful shutdown for virtual machines.",
            Category::Virtualization,
            RiskLevel::Low,
        )
        .explain(
            "A Linux guest without the guest agent cannot shut down cleanly and does not \
             resize its screen. These packages are tiny and only installed when a hypervisor \
             is detected.",
        ),
        &["guest_tools"],
    )
}

pub fn detection() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "vm_detect",
            "Virtualisation detection",
            "Reports whether TuxForge is running inside a VM and which hypervisor.",
            Category::Virtualization,
            RiskLevel::Safe,
        )
        .read_only(),
        |ctx: &SystemContext| {
            let machine = &ctx.hardware.machine;
            let mut result = crate::modules::traits::ScanResult::new(100);
            result.details.insert("virtual machine".into(), machine.is_vm.to_string());
            result.details.insert(
                "hypervisor".into(),
                machine
                    .vm_kind
                    .clone()
                    .unwrap_or_else(|| "bare metal".into()),
            );
            result
                .details
                .insert("product".into(), machine.product.clone());
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(guest_tools()), Box::new(detection())]
}
