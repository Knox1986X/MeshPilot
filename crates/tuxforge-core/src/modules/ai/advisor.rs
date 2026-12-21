//! `advisor` — hardware-aware recommendations that are not a generic checklist.

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Finding, Module, RiskLevel, ScanResult, Suggestion};
use crate::SystemContext;

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "advisor",
            "Advisor",
            "Turns the detected hardware into a short list of changes that will actually \
             matter on this machine.",
            Category::Ai,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "A 32 GB desktop and a 4 GB laptop need opposite settings. The advisor only \
             recommends what the hardware inventory justifies — no copy-pasted checklist.",
        ),
        |ctx: &SystemContext| {
            let hw = &ctx.hardware;
            let mut result = ScanResult::new(100);
            let mut suggestions = Vec::new();

            if hw.machine.is_laptop {
                suggestions.push(
                    Suggestion::new(
                        "laptop-power",
                        "Use the laptop profile",
                        "TLP, zram and a charge threshold make much more difference on a \
                         notebook than any sysctl.",
                    )
                    .with_command("tuxforge apply --profile laptop"),
                );
            }
            if hw.ram_gib() < 8.0 && hw.memory.zram_devices == 0 {
                suggestions.push(
                    Suggestion::new(
                        "zram-for-low-ram",
                        "Enable zram",
                        "With less than 8 GiB, compressed swap in RAM is the single biggest \
                         responsiveness win.",
                    )
                    .with_command("tuxforge apply --module zram"),
                );
            }
            if hw.cpu.logical_cores >= 8 && hw.cpu.governor.as_deref() == Some("powersave") {
                suggestions.push(
                    Suggestion::new(
                        "governor",
                        "Change the CPU governor",
                        "'powersave' on a desktop pins the CPU at its minimum frequency.",
                    )
                    .with_command("tuxforge apply --module cpu"),
                );
            }
            if hw.has_ssd() && !ctx.paths.exists("/etc/udev/rules.d/60-tuxforge-io-scheduler.rules")
            {
                suggestions.push(
                    Suggestion::new(
                        "io-scheduler",
                        "Set the I/O scheduler",
                        "SSDs work best without queue reordering; the desktop stays responsive \
                         during large copies.",
                    )
                    .with_command("tuxforge apply --module disk"),
                );
            }
            if hw.pci.iter().any(|device| {
                device.is_gpu() && device.driver.as_deref() == Some("nouveau")
            }) {
                result.findings.push(Finding::warning(
                    "NVIDIA GPU on nouveau",
                    "The open-source driver cannot reclock modern cards, so games and CUDA \
                     run at a fraction of the hardware's speed.",
                    "nouveau",
                    "nvidia",
                ));
            }
            if hw.machine.is_vm {
                result.findings.push(Finding::info(
                    "running inside a virtual machine",
                    "Power, thermal and GPU modules are disabled on virtual machines because \
                     the hypervisor owns the hardware.",
                    "VM",
                    "bare metal",
                ));
            }

            for suggestion in suggestions {
                result = result.with_suggestion(suggestion.clone());
                result = result.with_detail("recommendation", suggestion.title);
            }
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
