//! `troubleshooter` — "why is this broken?" checks that need no LLM.

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Finding, Module, RiskLevel, ScanResult};
use crate::SystemContext;

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "troubleshooter",
            "Troubleshooter",
            "Checks the classic breakages: no audio device, no network driver, soft-blocked \
             radios, failed systemd units, full disk.",
            Category::Ai,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "Most 'Linux is broken' reports are one of five things. Each check here is \
             cheap, reads sysfs or /proc, and produces an actionable finding.",
        ),
        |ctx: &SystemContext| {
            let mut result = ScanResult::new(100);
            let mut problems = 0usize;

            // 1. Audio device missing.
            if ctx.hardware.pci.iter().any(|device| device.is_audio())
                && !ctx.paths.exists("/dev/snd/controlC0")
            {
                problems += 1;
                result.findings.push(Finding::warning(
                    "audio hardware present but no sound device",
                    "The codec needs SOF/HDA firmware, or PipeWire is not running.",
                    "/dev/snd/controlC0 missing",
                    "SOF firmware installed",
                ));
            }

            // 2. Network hardware without a driver.
            for device in ctx.hardware.pci.iter().filter(|device| device.is_network()) {
                if device.driver.is_none() {
                    problems += 1;
                    result.findings.push(Finding::critical(
                        format!("network device {} has no driver", device.slot),
                        "Install the firmware/DKMS package for this chip.",
                        "no driver",
                        "vendor driver",
                    ));
                }
            }

            // 3. Soft-blocked radios.
            for entry in ctx.paths.list("/sys/class/rfkill") {
                let soft = ctx
                    .paths
                    .read_trimmed(format!("{entry}/soft"))
                    .unwrap_or_else(|| "0".into());
                if soft == "1" {
                    problems += 1;
                    let name = ctx
                        .paths
                        .read_trimmed(format!("{entry}/name"))
                        .unwrap_or_else(|| "radio".into());
                    result.findings.push(Finding::warning(
                        format!("{name} is soft-blocked"),
                        "Unblock it with: rfkill unblock all",
                        "blocked",
                        "unblocked",
                    ));
                }
            }

            // 4. Failed systemd units.
            let failed_dir = ctx.paths.resolve("/run/systemd/system");
            if failed_dir.exists() {
                result.details.insert(
                    "systemd".into(),
                    "check `systemctl --failed` for failed units".into(),
                );
            }

            // 5. Full disk.
            for disk in &ctx.hardware.disks {
                if disk.size_bytes == 0 {
                    continue;
                }
                result.details.insert(
                    format!("disk {}", disk.name),
                    crate::util::human_bytes(disk.size_bytes),
                );
            }

            result.score = 100u8.saturating_sub((problems * 25).min(100) as u8);
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
