//! Driver detection and installation (the Drivers page).

use serde::Serialize;
use tauri::State;

use tuxforge_core::modules::drivers::{DriverInfo, DriverManager, DriverStatus, FirmwareUpdate, HardwareDevice};

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct DeviceView {
    pub key: String,
    pub device_type: String,
    pub vendor: String,
    pub name: String,
    pub bus: String,
    pub address: String,
    pub pci_id: String,
    pub current_driver: Option<String>,
    pub recommended_driver: Option<String>,
    pub status: DriverStatus,
    pub needs_attention: bool,
    pub packages: Vec<String>,
    pub notes: Option<String>,
}

fn view(device: &HardwareDevice) -> DeviceView {
    DeviceView {
        key: device.id(),
        device_type: device.device_type.id().to_string(),
        vendor: device.vendor_name.clone(),
        name: device.device_name.clone(),
        bus: device.bus.id().to_string(),
        address: device.address.clone(),
        pci_id: device.pci_id(),
        current_driver: device.current_driver.as_ref().map(|driver| driver.name.clone()),
        recommended_driver: device.recommended_driver.as_ref().map(|driver| driver.name.clone()),
        status: device.status,
        needs_attention: device.needs_attention(),
        packages: device
            .recommended_driver
            .as_ref()
            .map(|driver| driver.packages.clone())
            .unwrap_or_default(),
        notes: device.recommended_driver.as_ref().and_then(|driver| driver.notes.clone()),
    }
}

#[tauri::command]
pub async fn scan_devices(state: State<'_, AppState>) -> Result<Vec<DeviceView>, String> {
    let ctx = state.context()?;
    let mut manager = DriverManager::new();
    let devices = manager.scan_all(&ctx).map_err(|err| err.to_string())?;
    Ok(devices.iter().map(view).collect())
}

#[tauri::command]
pub async fn install_recommended(
    state: State<'_, AppState>,
    dry_run: Option<bool>,
) -> Result<Vec<String>, String> {
    let ctx = state.context()?;
    let dry_run = dry_run.unwrap_or(ctx.config.dry_run_default);
    let mut manager = DriverManager::new();
    manager.scan_all(&ctx).map_err(|err| err.to_string())?;

    let mut messages = Vec::new();
    for device in manager.attention() {
        let Some(recommended) = device.recommended_driver.clone() else {
            continue;
        };
        let result = match device.current_driver.clone() {
            Some(current) if current.module != recommended.module => {
                manager
                    .switch_driver(device, &current, &recommended, &ctx, dry_run)
                    .await
            }
            Some(_) => manager.install_driver(device, &recommended, &ctx, dry_run).await,
            None => manager.install_driver(device, &recommended, &ctx, dry_run).await,
        }
        .map_err(|err| err.to_string())?;
        messages.extend(result.messages);
        for change in result.changes {
            messages.push(format!("{}: {}", device.device_name, change.description));
        }
    }
    if messages.is_empty() {
        messages.push("every device already has its recommended driver".into());
    }
    Ok(messages)
}

#[tauri::command]
pub async fn install_driver(
    state: State<'_, AppState>,
    key: String,
    dry_run: Option<bool>,
) -> Result<Vec<String>, String> {
    let ctx = state.context()?;
    let dry_run = dry_run.unwrap_or(ctx.config.dry_run_default);
    let mut manager = DriverManager::new();
    let devices = manager.scan_all(&ctx).map_err(|err| err.to_string())?;
    let device = devices
        .iter()
        .find(|device| device.id() == key)
        .ok_or_else(|| format!("unknown device '{key}'"))?
        .clone();
    let driver: DriverInfo = device
        .recommended_driver
        .clone()
        .ok_or_else(|| format!("no known driver for {}", device.device_name))?;
    let result = manager
        .install_driver(&device, &driver, &ctx, dry_run)
        .await
        .map_err(|err| err.to_string())?;
    let mut messages = result.messages;
    messages.extend(result.changes.into_iter().map(|change| change.description));
    Ok(messages)
}

/// Read-only: which firmware updates fwupd knows about. Never installs anything.
#[tauri::command]
pub async fn firmware_updates(state: State<'_, AppState>) -> Result<Vec<FirmwareUpdate>, String> {
    let ctx = state.context()?;
    let manager = DriverManager::new();
    manager.update_firmware(&ctx).await.map_err(|err| err.to_string())
}
