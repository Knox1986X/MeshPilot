//! Driver manager: detect every device, decide whether its driver is right and
//! install the recommended one.

pub mod audio;
pub mod bluetooth;
pub mod database;
pub mod firmware;
pub mod fingerprint;
pub mod gpu;
pub mod network;
pub mod printer;
pub mod sane;
pub mod scanner;
pub mod thunderbolt;
pub mod touchpad;
pub mod webcam;
pub mod wifi;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::executor::Command;
use crate::modules::helpers::{managed_header, ratio_score};
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Suggestion,
};

pub use database::{BusType, DeviceType, DriverInfo};
pub use scanner::{scan_devices, DriverStatus, HardwareDevice};

use crate::SystemContext;

/// A pending firmware update reported by fwupd.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirmwareUpdate {
    pub device: String,
    pub current_version: String,
    pub available_version: String,
    pub vendor: String,
    pub requires_reboot: bool,
}

/// The manager from the design document.
#[derive(Debug, Default)]
pub struct DriverManager {
    devices: Vec<HardwareDevice>,
}

impl DriverManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Scan PCI + USB and store the result.
    pub fn scan_all(&mut self, ctx: &SystemContext) -> Result<Vec<HardwareDevice>> {
        self.devices = scan_devices(ctx);
        Ok(self.devices.clone())
    }

    pub fn devices(&self) -> &[HardwareDevice] {
        &self.devices
    }

    pub fn by_type(&self, device_type: DeviceType) -> Vec<&HardwareDevice> {
        self.devices
            .iter()
            .filter(|device| device.device_type == device_type)
            .collect()
    }

    /// Devices that need action, worst first.
    pub fn attention(&self) -> Vec<&HardwareDevice> {
        let mut devices: Vec<&HardwareDevice> = self
            .devices
            .iter()
            .filter(|device| device.needs_attention())
            .collect();
        devices.sort_by_key(|device| device.status.score());
        devices
    }

    /// Install `driver` for `device` (packages + firmware, then a module reload).
    pub async fn install_driver(
        &self,
        device: &HardwareDevice,
        driver: &DriverInfo,
        ctx: &SystemContext,
        dry_run: bool,
    ) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let mut packages = driver.packages.clone();
        packages.extend(driver.firmware.clone());
        packages.sort();
        packages.dedup();

        if packages.is_empty() {
            return Ok(result.with_message(format!(
                "{} has no package for {} — nothing to install",
                driver.name, ctx.distro.base
            )));
        }
        if dry_run {
            result
                .messages
                .push(ctx.package_manager.install_preview(&packages));
            return Ok(result);
        }

        let output = ctx.package_manager.install(&packages).await?;
        if !output.success() {
            return Err(crate::Error::Command {
                program: ctx.package_manager.install_preview(&packages),
                status: output.status,
                stderr: output.stderr.trim().to_string(),
            });
        }
        if let Some(id) = &result.backup_id {
            ctx.backups.note_packages(id, &packages)?;
        }
        result.changes.push(AppliedChange::new(
            ChangeKind::Package,
            packages.join(" "),
            format!(
                "{} for {} {}",
                driver.name, device.vendor_name, device.device_name
            ),
        ));
        result.requires_reboot = true;
        Ok(result)
    }

    /// Switch from one driver to another: blacklist the old module, unload it and
    /// install the new one.
    pub async fn switch_driver(
        &self,
        device: &HardwareDevice,
        from: &DriverInfo,
        to: &DriverInfo,
        ctx: &SystemContext,
        dry_run: bool,
    ) -> Result<ApplyResult> {
        let mut result = self.install_driver(device, to, ctx, dry_run).await?;
        if from.module != to.module {
            let blacklist = format!("/etc/modprobe.d/tuxforge-blacklist-{}.conf", from.module);
            let contents = managed_header(
                "drivers",
                &format!("Blacklist {} (replaced by {})", from.module, to.name),
            ) + &format!("blacklist {}\ninstall {} /bin/false\n", from.module, from.module);
            result.backup_id = ctx.snapshot_for(
                dry_run,
                "drivers",
                "module blacklist",
                std::slice::from_ref(&blacklist),
            )?;
            ctx.write_file_for(dry_run, "drivers", &blacklist, &contents)?;
            if !dry_run && ctx.executor.program_exists("modprobe") {
                let _ = ctx
                    .run(
                        "drivers",
                        Command::new("modprobe").arg("-r").arg(&from.module).sudo(true),
                    )
                    .await;
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::File,
                blacklist,
                format!("blacklisted {} in favour of {}", from.module, to.name),
            ));
        }
        result.messages.push(format!(
            "{} {} now uses {} — reboot to make it the active driver",
            device.vendor_name, device.device_name, to.name
        ));
        Ok(result)
    }

    /// Ask fwupd which firmware updates are pending.
    pub async fn update_firmware(&self, ctx: &SystemContext) -> Result<Vec<FirmwareUpdate>> {
        if !ctx.executor.program_exists("fwupdmgr") || ctx.dry_run {
            return Ok(Vec::new());
        }
        let output = ctx
            .executor
            .run(
                Command::new("fwupdmgr")
                    .arg("get-updates")
                    .arg("--json")
                    .describe("fwupdmgr get-updates")
                    .timeout_secs(120),
            )
            .await?;
        if !output.success() {
            return Ok(Vec::new());
        }
        Ok(parse_fwupd_json(&output.stdout))
    }
}

/// fwupd speaks JSON when asked; parse defensively because the schema drifts.
pub fn parse_fwupd_json(raw: &str) -> Vec<FirmwareUpdate> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    let Some(devices) = value.get("Devices").and_then(|devices| devices.as_array()) else {
        return Vec::new();
    };
    devices
        .iter()
        .filter_map(|device| {
            let name = device
                .get("Name")
                .or_else(|| device.get("DeviceName"))
                .and_then(|v| v.as_str())?
                .to_string();
            let current = device
                .get("Version")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string();
            let available = device
                .get("Releases")
                .and_then(|releases| releases.as_array())
                .and_then(|releases| releases.first())
                .and_then(|release| release.get("Version"))
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string();
            Some(FirmwareUpdate {
                device: name,
                current_version: current,
                available_version: available,
                vendor: device
                    .get("Vendor")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string(),
                requires_reboot: true,
            })
        })
        .collect()
}

/// One module per device category, plus installation of the recommended driver.
pub struct DriverModule {
    meta: ModuleMeta,
    device_type: DeviceType,
}

impl DriverModule {
    pub fn new(device_type: DeviceType) -> Self {
        let (name, description, risk) = match device_type {
            DeviceType::Gpu => (
                "Graphics drivers",
                "Detects NVIDIA / AMD / Intel GPUs and recommends the right driver \
                 (proprietary vs Mesa), including Vulkan and 32-bit game libraries.",
                RiskLevel::High,
            ),
            DeviceType::Wifi => (
                "Wi-Fi drivers",
                "Finds Broadcom / Realtek / MediaTek / Intel Wi-Fi chips and the \
                 firmware or DKMS module they need.",
                RiskLevel::Medium,
            ),
            DeviceType::Bluetooth => (
                "Bluetooth",
                "BlueZ stack, controller firmware and audio codecs (SBC, AAC, aptX, LDAC).",
                RiskLevel::Low,
            ),
            DeviceType::Audio => (
                "Audio",
                "HDA/SOF firmware and the PipeWire stack for laptops with newer codecs.",
                RiskLevel::Low,
            ),
            DeviceType::Fingerprint => (
                "Fingerprint reader",
                "libfprint/fprintd support and PAM integration for login and sudo.",
                RiskLevel::Medium,
            ),
            DeviceType::Printer => (
                "Printers",
                "CUPS, Avahi and vendor drivers for HP / Brother / Canon printers.",
                RiskLevel::Low,
            ),
            DeviceType::Scanner => (
                "Scanners",
                "SANE backends and device permissions.",
                RiskLevel::Low,
            ),
            DeviceType::Webcam => (
                "Webcams",
                "UVC/v4l2 support and firmware.",
                RiskLevel::Low,
            ),
            DeviceType::Touchpad => (
                "Touchpad",
                "libinput gestures and tap-to-click.",
                RiskLevel::Low,
            ),
            DeviceType::Thunderbolt => (
                "Thunderbolt",
                "bolt daemon and device authorisation.",
                RiskLevel::Low,
            ),
            DeviceType::Network => (
                "Ethernet",
                "Network adapter firmware and driver checks.",
                RiskLevel::Low,
            ),
            _ => (
                "Storage",
                "NVMe/SATA controller drivers and SMART support.",
                RiskLevel::Low,
            ),
        };
        Self {
            meta: ModuleMeta::new(
                device_type.id(),
                name,
                description,
                Category::Drivers,
                risk,
            )
            .explain(
                "The kernel already contains most drivers; what is usually missing is \
                 firmware or a vendor DKMS module. TuxForge maps the PCI/USB ids it \
                 reads from sysfs onto a curated database and installs exactly the \
                 packages your distribution calls them.",
            ),
            device_type,
        }
    }
}

#[async_trait]
impl Module for DriverModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let devices = scan_devices(ctx)
            .into_iter()
            .filter(|device| device.device_type == self.device_type)
            .collect::<Vec<_>>();

        if devices.is_empty() {
            return Ok(ScanResult::new(100)
                .with_detail("devices", "none detected on this machine"));
        }

        let mut result = ScanResult::new(0);
        let mut score_sum = 0u32;
        for device in &devices {
            score_sum += device.status.score() as u32;
            result.details.insert(
                format!("{} {}", device.vendor_name, device.device_name),
                format!(
                    "{} → {}",
                    device
                        .current_driver
                        .as_ref()
                        .map(|driver| driver.module.clone())
                        .unwrap_or_else(|| "no driver".into()),
                    device
                        .recommended_driver
                        .as_ref()
                        .map(|driver| driver.name.clone())
                        .unwrap_or_else(|| "unknown".into())
                ),
            );

            match device.status {
                DriverStatus::Suboptimal => {
                    let current = device
                        .current_driver
                        .as_ref()
                        .map(|driver| driver.module.clone())
                        .unwrap_or_else(|| "?".into());
                    let recommended = device
                        .recommended_driver
                        .as_ref()
                        .map(|driver| driver.name.clone())
                        .unwrap_or_else(|| "?".into());
                    result.findings.push(Finding::warning(
                        format!("{} uses {current}", device.device_name),
                        format!(
                            "The open-source module is loaded, but {} gives better \
                             performance and features for this chip.",
                            recommended
                        ),
                        current,
                        recommended,
                    ));
                }
                DriverStatus::Missing => {
                    result.findings.push(Finding::critical(
                        format!("{} has no driver", device.device_name),
                        "The device is present but no kernel module is bound to it.",
                        "none",
                        device
                            .recommended_driver
                            .as_ref()
                            .map(|driver| driver.name.clone())
                            .unwrap_or_else(|| "vendor driver".into()),
                    ));
                }
                _ => {}
            }

            if let Some(recommended) = &device.recommended_driver {
                result.suggestions.push(
                    Suggestion::new(
                        format!("driver-{}", device.id()),
                        format!("Install {}", recommended.name),
                        format!(
                            "{} — packages: {}",
                            recommended.notes.clone().unwrap_or_default(),
                            recommended.packages.join(", ")
                        ),
                    )
                    .with_command(ctx.package_manager.install_preview(&recommended.packages))
                    .with_risk(self.meta.risk),
                );
            }
        }

        result.score = ratio_score(score_sum as usize, devices.len() * 100);
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut manager = DriverManager::new();
        manager.scan_all(ctx)?;
        let mut result = ApplyResult::new(dry_run);

        let targets: Vec<HardwareDevice> = manager
            .by_type(self.device_type)
            .into_iter()
            .filter(|device| device.needs_attention() && device.recommended_driver.is_some())
            .cloned()
            .collect();

        if targets.is_empty() {
            return Ok(result.with_message("every device in this category already has the right driver"));
        }

        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            &format!("{} drivers", self.meta.name),
            &[],
        )?;

        // NVIDIA needs nouveau blacklisted, otherwise both modules fight.
        if self.device_type == DeviceType::Gpu {
            let needs_nvidia = targets.iter().any(|device| {
                device
                    .recommended_driver
                    .as_ref()
                    .map(|driver| driver.name == "nvidia")
                    .unwrap_or(false)
            });
            if needs_nvidia {
                let path = "/etc/modprobe.d/tuxforge-nvidia.conf";
                let contents = managed_header("gpu", "NVIDIA tweaks (TuxForge)")
                    + "blacklist nouveau\noptions nouveau modeset=0\n# Enable Coolbits for fan/clock control in nvidia-settings\noptions nvidia NVreg_UsePageAttributeTable=1\n";
                ctx.write_file_for(dry_run, self.meta.id, path, &contents)?;
                result.changes.push(AppliedChange::new(
                    ChangeKind::File,
                    path,
                    "nouveau blacklisted, PAT enabled for the NVIDIA module",
                ));
            }
        }

        for device in &targets {
            let Some(recommended) = device.recommended_driver.clone() else {
                continue;
            };
            let installed = match &device.current_driver {
                Some(current) => {
                    manager
                        .switch_driver(device, current, &recommended, ctx, dry_run)
                        .await?
                }
                None => {
                    manager
                        .install_driver(device, &recommended, ctx, dry_run)
                        .await?
                }
            };
            result.changes.extend(installed.changes);
            result.messages.extend(installed.messages);
            if installed.requires_reboot {
                result.requires_reboot = true;
            }
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        let record = ctx.backups.get(backup_id)?;
        if !record.installed_packages.is_empty() {
            let _ = ctx.package_manager.remove(&record.installed_packages).await;
        }
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = Vec::new();
    all.extend(gpu::modules());
    all.extend(wifi::modules());
    all.extend(bluetooth::modules());
    all.extend(audio::modules());
    all.extend(fingerprint::modules());
    all.extend(printer::modules());
    all.extend(sane::modules());
    all.extend(webcam::modules());
    all.extend(touchpad::modules());
    all.extend(thunderbolt::modules());
    all.extend(network::modules());
    all.extend(firmware::modules());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fwupd_json_is_parsed_defensively() {
        let raw = r#"{
            "Devices": [
                {"Name": "UEFI dbx", "Version": "217", "Vendor": "Lenovo",
                 "Releases": [{"Version": "229"}]},
                {"Name": "SSD", "Version": "1.0", "Vendor": "Samsung"}
            ]
        }"#;
        let updates = parse_fwupd_json(raw);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].available_version, "229");
        assert_eq!(updates[1].available_version, "unknown");
        assert!(parse_fwupd_json("not json").is_empty());
        assert!(parse_fwupd_json("{}").is_empty());
    }

    #[test]
    fn module_ids_are_unique_and_stable() {
        let all = modules();
        let mut ids: Vec<&str> = all.iter().map(|module| module.id()).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "duplicate module id in drivers");
        assert!(ids.contains(&"gpu"));
        assert!(ids.contains(&"wifi"));
        assert!(ids.contains(&"firmware"));
    }
}
