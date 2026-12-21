//! `encryption` — LUKS, fscrypt and Secure Boot status.

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Finding, Module, RiskLevel, ScanResult};
use crate::SystemContext;

/// Read the `SecureBoot` UEFI variable (4 bytes: attributes, then 0/1).
pub fn secure_boot_enabled(ctx: &SystemContext) -> Option<bool> {
    if !ctx.paths.exists("/sys/firmware/efi") {
        return None;
    }
    for entry in ctx.paths.list("/sys/firmware/efi/efivars") {
        if !entry.contains("SecureBoot-") {
            continue;
        }
        if let Ok(bytes) = std::fs::read(ctx.paths.resolve(&entry)) {
            return bytes.get(4).map(|value| *value == 1);
        }
    }
    Some(false)
}

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "encryption",
            "Disk encryption",
            "Reports LUKS volumes, fscrypt directories and Secure Boot state.",
            Category::Security,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "Full-disk encryption protects your data when the laptop is stolen; Secure \
             Boot makes tampering with the bootloader harder. TuxForge reports what is \
             active — encrypting a live system is not something a tool should do behind \
             your back.",
        ),
        |ctx: &SystemContext| {
            let crypttab = ctx.paths.read("/etc/crypttab").unwrap_or_default();
            let luks_count = crypttab
                .lines()
                .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
                .count();
            let fscrypt = ctx.paths.exists("/sys/fs/fscrypt") || ctx.paths.exists("/etc/fscrypt.conf");
            let secure_boot = secure_boot_enabled(ctx);
            let uefi = ctx.paths.exists("/sys/firmware/efi");

            let mut result = ScanResult::new(0);
            result
                .details
                .insert("LUKS volumes".into(), luks_count.to_string());
            result.details.insert("fscrypt".into(), fscrypt.to_string());
            result.details.insert(
                "Secure Boot".into(),
                match secure_boot {
                    Some(true) => "enabled",
                    Some(false) => "disabled",
                    None => "legacy BIOS",
                }
                .to_string(),
            );

            if luks_count == 0 {
                result.findings.push(Finding::warning(
                    "no encrypted volume",
                    "Anyone with physical access can read the whole disk.",
                    "unencrypted",
                    "LUKS2 root volume",
                ));
            }
            match secure_boot {
                Some(false) if uefi => result.findings.push(Finding::warning(
                    "Secure Boot is disabled",
                    "An attacker with physical access can modify the bootloader.",
                    "disabled",
                    "enabled",
                )),
                Some(true) => {}
                _ => {}
            }
            let mut score = 0u16;
            if luks_count > 0 {
                score += 60;
            }
            if fscrypt {
                score += 10;
            }
            if secure_boot == Some(true) {
                score += 30;
            } else if secure_boot.is_none() {
                score += 15;
            }
            result.score = score.min(100) as u8;
            result.recompute_status();
            Ok(result)
        },
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
