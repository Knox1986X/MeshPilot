//! Hardware inventory built from `/proc`, `/sys` and DMI — no external tools.
//!
//! Parsing sysfs directly (instead of shelling out to `lscpu`/`lsblk`) keeps the
//! scan fast, works in containers, and makes it testable against a fixture tree.

use serde::{Deserialize, Serialize};

use crate::util::{parse_kv_document, SystemPaths};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CpuInfo {
    pub model: String,
    pub vendor: String,
    pub physical_cores: u32,
    pub logical_cores: u32,
    pub min_mhz: u32,
    pub max_mhz: u32,
    pub governor: Option<String>,
    pub driver: Option<String>,
    /// A few interesting CPU flags (`avx2`, `vmx`, `hypervisor`, …).
    pub flags: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryInfo {
    pub total_kb: u64,
    pub available_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub zram_devices: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiskInfo {
    /// Kernel name without `/dev/`, e.g. `nvme0n1`.
    pub name: String,
    pub model: String,
    pub size_bytes: u64,
    pub rotational: bool,
    pub removable: bool,
    pub scheduler: Option<String>,
    pub transport: Option<String>,
}

impl DiskInfo {
    pub fn is_ssd(&self) -> bool {
        !self.rotational
    }

    pub fn kind(&self) -> &'static str {
        if self.rotational {
            "hdd"
        } else if self.name.starts_with("nvme") {
            "nvme"
        } else {
            "ssd"
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MachineInfo {
    pub vendor: String,
    pub product: String,
    pub version: String,
    pub board: String,
    pub bios_version: String,
    pub chassis_type: Option<u32>,
    pub is_laptop: bool,
    pub is_vm: bool,
    pub vm_kind: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThermalZone {
    pub name: String,
    pub label: String,
    pub temp_c: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatteryInfo {
    pub name: String,
    pub capacity_percent: u8,
    pub status: String,
    pub cycle_count: Option<u32>,
    pub charge_threshold: Option<u8>,
}

/// A PCI function as exposed by sysfs — used by the driver manager too.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PciDevice {
    pub slot: String,
    /// Vendor id without the `0x` prefix, e.g. `10de`.
    pub vendor_id: String,
    /// Device id without the `0x` prefix, e.g. `2786`.
    pub device_id: String,
    pub class: String,
    pub class_name: String,
    pub driver: Option<String>,
    pub modalias: Option<String>,
}

impl PciDevice {
    pub fn is_gpu(&self) -> bool {
        self.class.starts_with("0x03") || self.class_name == "display"
    }

    pub fn is_network(&self) -> bool {
        self.class.starts_with("0x02")
    }

    pub fn is_audio(&self) -> bool {
        self.class.starts_with("0x0403") || self.class.starts_with("0x0401")
    }

    pub fn is_bluetooth(&self) -> bool {
        self.class.starts_with("0x0d")
    }
}

/// A USB device as exposed by sysfs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UsbDevice {
    pub bus: String,
    pub device: String,
    pub vendor_id: String,
    pub product_id: String,
    pub product: String,
    pub manufacturer: String,
    pub driver: Option<String>,
}

/// Complete hardware snapshot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HardwareInfo {
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub disks: Vec<DiskInfo>,
    pub machine: MachineInfo,
    pub thermal: Vec<ThermalZone>,
    pub battery: Option<BatteryInfo>,
    pub pci: Vec<PciDevice>,
    pub usb: Vec<UsbDevice>,
    pub uptime_seconds: u64,
    pub load_average: [f64; 3],
}

impl HardwareInfo {
    pub fn detect(paths: &SystemPaths) -> HardwareInfo {
        let cpu = detect_cpu(paths);
        let memory = detect_memory(paths);
        let disks = detect_disks(paths);
        let machine = detect_machine(paths);
        let thermal = detect_thermal(paths);
        let battery = detect_battery(paths);
        let pci = pci_devices(paths);
        let usb = usb_devices(paths);
        let uptime_seconds = paths
            .read_trimmed("/proc/uptime")
            .and_then(|line| line.split_whitespace().next().map(|s| s.to_string()))
            .and_then(|s| s.parse::<f64>().ok())
            .map(|secs| secs as u64)
            .unwrap_or(0);
        let load = sysinfo::System::load_average();

        HardwareInfo {
            cpu,
            memory,
            disks,
            machine,
            thermal,
            battery,
            pci,
            usb,
            uptime_seconds,
            load_average: [load.one, load.five, load.fifteen],
        }
    }

    /// Primary GPU description for the dashboard ("NVIDIA GA104 [GeForce RTX 3070]").
    pub fn gpu_summary(&self) -> String {
        let gpus: Vec<String> = self
            .pci
            .iter()
            .filter(|device| device.is_gpu())
            .map(|device| {
                format!(
                    "{} [{}:{}] {}",
                    device.driver.clone().unwrap_or_else(|| "no driver".into()),
                    device.vendor_id,
                    device.device_id,
                    device.class_name
                )
            })
            .collect();
        if gpus.is_empty() {
            "unknown".into()
        } else {
            gpus.join(", ")
        }
    }

    pub fn has_ssd(&self) -> bool {
        self.disks.iter().any(|disk| disk.is_ssd())
    }

    pub fn ram_gib(&self) -> f64 {
        self.memory.total_kb as f64 / 1024.0 / 1024.0
    }

    /// Devices are grouped by use case so the drivers page can render sections.
    pub fn device_count(&self) -> usize {
        self.pci.len() + self.usb.len()
    }
}

fn read_first(paths: &SystemPaths, path: &str) -> Option<String> {
    paths.read_trimmed(path).filter(|s| !s.is_empty())
}

fn detect_cpu(paths: &SystemPaths) -> CpuInfo {
    let cpuinfo = paths.read("/proc/cpuinfo").unwrap_or_default();
    let mut cpu = CpuInfo::default();
    let mut physical_ids: Vec<String> = Vec::new();
    let mut core_ids: Vec<(String, String)> = Vec::new();

    for line in cpuinfo.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "model name" | "Model" | "cpu model" if cpu.model.is_empty() => {
                cpu.model = value.to_string()
            }
            "vendor_id" | "CPU implementer" if cpu.vendor.is_empty() => {
                cpu.vendor = value.to_string()
            }
            "cpu MHz" => {
                let mhz = value.parse::<f32>().unwrap_or(0.0) as u32;
                cpu.max_mhz = cpu.max_mhz.max(mhz);
                if cpu.min_mhz == 0 || mhz < cpu.min_mhz {
                    cpu.min_mhz = mhz;
                }
            }
            "physical id" => {
                if !physical_ids.iter().any(|id| id == value) {
                    physical_ids.push(value.to_string());
                }
            }
            "core id" => {
                let socket = physical_ids.last().cloned().unwrap_or_else(|| "0".into());
                let pair = (socket, value.to_string());
                if !core_ids.contains(&pair) {
                    core_ids.push(pair);
                }
            }
            "flags" | "Features" => {
                cpu.flags = value
                    .split_whitespace()
                    .filter(|flag| {
                        ["avx2", "avx512f", "vmx", "svm", "hypervisor", "lm", "aes"]
                            .contains(flag)
                    })
                    .map(|flag| flag.to_string())
                    .collect();
            }
            _ => {}
        }
    }

    cpu.logical_cores = cpuinfo
        .lines()
        .filter(|line| line.starts_with("processor"))
        .count()
        .max(1) as u32;
    cpu.physical_cores = if core_ids.is_empty() {
        std::cmp::max(physical_ids.len(), 1) as u32 * cpu.logical_cores
    } else {
        core_ids.len() as u32
    };
    if cpu.model.is_empty() {
        cpu.model = "Unknown CPU".into();
    }

    // cpufreq: driver + governor of the first policy.
    cpu.driver = read_first(paths, "/sys/devices/system/cpu/cpu0/cpufreq/scaling_driver");
    cpu.governor = read_first(paths, "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor");
    if let Some(max) = read_first(paths, "/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_max_freq")
        .and_then(|v| v.parse::<u32>().ok())
    {
        cpu.max_mhz = max / 1000;
    }
    if let Some(min) = read_first(paths, "/sys/devices/system/cpu/cpu0/cpufreq/cpuinfo_min_freq")
        .and_then(|v| v.parse::<u32>().ok())
    {
        cpu.min_mhz = min / 1000;
    }
    cpu
}

fn detect_memory(paths: &SystemPaths) -> MemoryInfo {
    let meminfo = paths.read("/proc/meminfo").unwrap_or_default();
    let map = parse_kv_document(&meminfo.replace(':', "="));
    let get = |key: &str| {
        map.get(key)
            .and_then(|raw| {
                raw.split_whitespace()
                    .next()
                    .and_then(|n| n.parse::<u64>().ok())
            })
            .unwrap_or(0)
    };
    MemoryInfo {
        total_kb: get("MemTotal"),
        available_kb: get("MemAvailable"),
        swap_total_kb: get("SwapTotal"),
        swap_free_kb: get("SwapFree"),
        zram_devices: paths
            .list("/sys/block")
            .iter()
            .filter(|path| {
                path.rsplit('/')
                    .next()
                    .map(|name| name.starts_with("zram"))
                    .unwrap_or(false)
            })
            .count() as u32,
    }
}

fn detect_disks(paths: &SystemPaths) -> Vec<DiskInfo> {
    let mut disks = Vec::new();
    for entry in paths.list("/sys/block") {
        let name = entry.rsplit('/').next().unwrap_or_default().to_string();
        if name.is_empty()
            || name.starts_with("loop")
            || name.starts_with("zram")
            || name.starts_with("dm-")
            || name.starts_with("sr")
            || name.starts_with("ram")
        {
            continue;
        }
        let read = |suffix: &str| read_first(paths, &format!("{entry}/{suffix}"));
        let sectors = read("size")
            .and_then(|raw| raw.parse::<u64>().ok())
            .unwrap_or(0);
        let removable = read("removable")
            .map(|raw| raw == "1")
            .unwrap_or(false);
        disks.push(DiskInfo {
            model: read("device/model").unwrap_or_else(|| name.clone()),
            size_bytes: sectors * 512,
            rotational: read("queue/rotational").map(|v| v == "1").unwrap_or(true),
            removable,
            scheduler: read("queue/scheduler"),
            transport: read("device/transport"),
            name,
        });
    }
    disks.retain(|disk| !disk.removable);
    disks.sort_by_key(|disk| std::cmp::Reverse(disk.size_bytes));
    disks
}

fn detect_machine(paths: &SystemPaths) -> MachineInfo {
    let read = |path: &str| read_first(paths, path).unwrap_or_default();
    let chassis_type = read("/sys/class/dmi/id/chassis_type").parse::<u32>().ok();
    let product = read("/sys/class/dmi/id/product_name");
    let vm_kind = detect_vm(paths, &product);
    let is_laptop = matches!(chassis_type, Some(8..=11) | Some(14) | Some(30..=32))
        || paths
            .list("/sys/class/power_supply")
            .iter()
            .any(|path| path.contains("BAT"));
    MachineInfo {
        vendor: read("/sys/class/dmi/id/sys_vendor"),
        product: product.clone(),
        version: read("/sys/class/dmi/id/product_version"),
        board: read("/sys/class/dmi/id/board_name"),
        bios_version: read("/sys/class/dmi/id/bios_version"),
        chassis_type,
        is_laptop,
        is_vm: vm_kind.is_some(),
        vm_kind,
    }
}

fn detect_vm(paths: &SystemPaths, product: &str) -> Option<String> {
    let cpuinfo = paths.read("/proc/cpuinfo").unwrap_or_default();
    let haystack = format!(
        "{} {}",
        product.to_ascii_lowercase(),
        paths
            .read("/sys/class/dmi/id/sys_vendor")
            .unwrap_or_default()
            .to_ascii_lowercase()
    );
    for (needle, name) in [
        ("kvm", "kvm"),
        ("qemu", "qemu"),
        ("vmware", "vmware"),
        ("virtualbox", "virtualbox"),
        ("innotek", "virtualbox"),
        ("hyper-v", "hyperv"),
        ("microsoft corporation", "hyperv"),
        ("parallels", "parallels"),
        ("xen", "xen"),
        ("bochs", "bochs"),
    ] {
        if haystack.contains(needle) {
            return Some(name.into());
        }
    }
    if cpuinfo.to_ascii_lowercase().contains("hypervisor") {
        return Some("unknown-hypervisor".into());
    }
    None
}

fn detect_thermal(paths: &SystemPaths) -> Vec<ThermalZone> {
    let mut zones = Vec::new();
    for entry in paths.list("/sys/class/thermal") {
        let name = entry.rsplit('/').next().unwrap_or_default().to_string();
        if !name.starts_with("thermal_zone") {
            continue;
        }
        let temp = read_first(paths, &format!("{entry}/temp"))
            .and_then(|raw| raw.parse::<f32>().ok())
            .map(|milli| milli / 1000.0)
            .unwrap_or(0.0);
        if temp <= 0.0 || temp > 150.0 {
            continue;
        }
        zones.push(ThermalZone {
            label: read_first(paths, &format!("{entry}/type")).unwrap_or_else(|| name.clone()),
            name,
            temp_c: temp,
        });
    }
    zones.sort_by(|a, b| b.temp_c.partial_cmp(&a.temp_c).unwrap_or(std::cmp::Ordering::Equal));
    zones
}

fn detect_battery(paths: &SystemPaths) -> Option<BatteryInfo> {
    for entry in paths.list("/sys/class/power_supply") {
        let name = entry.rsplit('/').next().unwrap_or_default().to_string();
        if !name.starts_with("BAT") {
            continue;
        }
        let read = |suffix: &str| read_first(paths, &format!("{entry}/{suffix}"));
        let capacity = read("capacity")
            .and_then(|raw| raw.parse::<u8>().ok())
            .unwrap_or(0);
        let threshold = [
            "charge_control_end_threshold",
            "charge_stop_threshold",
            "charge_control_limit_max",
        ]
        .iter()
        .find_map(|suffix| read(suffix).and_then(|raw| raw.parse::<u8>().ok()));
        return Some(BatteryInfo {
            name,
            capacity_percent: capacity,
            status: read("status").unwrap_or_else(|| "Unknown".into()),
            cycle_count: read("cycle_count").and_then(|raw| raw.parse::<u32>().ok()),
            charge_threshold: threshold,
        });
    }
    None
}

/// Enumerate PCI functions from `/sys/bus/pci/devices`.
pub fn pci_devices(paths: &SystemPaths) -> Vec<PciDevice> {
    let mut devices = Vec::new();
    for entry in paths.list("/sys/bus/pci/devices") {
        let slot = entry.rsplit('/').next().unwrap_or_default().to_string();
        let read = |suffix: &str| read_first(paths, &format!("{entry}/{suffix}"));
        let (Some(vendor), Some(device), Some(class)) =
            (read("vendor"), read("device"), read("class"))
        else {
            continue;
        };
        let driver = std::fs::read_link(paths.resolve(format!("{entry}/driver")))
            .ok()
            .and_then(|target| {
                target
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
            });
        devices.push(PciDevice {
            slot,
            vendor_id: strip_hex(&vendor),
            device_id: strip_hex(&device),
            class_name: classify_pci(&class),
            class,
            driver,
            modalias: read("modalias"),
        });
    }
    devices.sort_by(|a, b| a.slot.cmp(&b.slot));
    devices
}

/// Enumerate USB devices from `/sys/bus/usb/devices`.
pub fn usb_devices(paths: &SystemPaths) -> Vec<UsbDevice> {
    let mut devices = Vec::new();
    for entry in paths.list("/sys/bus/usb/devices") {
        let node = entry.rsplit('/').next().unwrap_or_default().to_string();
        if node.starts_with("usb") && !node.contains(':') {
            continue;
        }
        let read = |suffix: &str| read_first(paths, &format!("{entry}/{suffix}"));
        let (Some(vendor_id), Some(product_id)) = (read("idVendor"), read("idProduct")) else {
            continue;
        };
        let driver = std::fs::read_link(paths.resolve(format!("{entry}/driver")))
            .ok()
            .and_then(|target| {
                target
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
            });
        let (bus, device) = match node.split_once('-') {
            Some((bus, device)) => (bus.to_string(), device.to_string()),
            None => (node.clone(), String::new()),
        };
        devices.push(UsbDevice {
            bus,
            device,
            vendor_id: vendor_id.to_lowercase(),
            product_id: product_id.to_lowercase(),
            product: read("product").unwrap_or_default(),
            manufacturer: read("manufacturer").unwrap_or_default(),
            driver,
        });
    }
    devices.sort_by(|a, b| (&a.bus, &a.device).cmp(&(&b.bus, &b.device)));
    devices
}

fn strip_hex(value: &str) -> String {
    value
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .to_ascii_lowercase()
}

/// Map a PCI class code to a coarse human readable category.
pub fn classify_pci(class: &str) -> String {
    let numeric = u32::from_str_radix(strip_hex(class).as_str(), 16).unwrap_or(0);
    let base = numeric >> 16;
    match base {
        0x01 => "storage",
        0x02 => "network",
        0x03 => "display",
        0x04 => "multimedia",
        0x05 => "memory",
        0x06 => "bridge",
        0x07 => "serial",
        0x08 => "system",
        0x09 => "input",
        0x0a => "docking",
        0x0b => "processor",
        0x0c => "serial-bus",
        0x0d => "wireless",
        0x0e => "intelligent-io",
        0x0f => "satellite",
        0x10 => "encryption",
        0x11 => "signal-processing",
        0x12 => "processing-accelerator",
        _ => "unknown",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pci_classes_are_classified() {
        assert_eq!(classify_pci("0x030000"), "display");
        assert_eq!(classify_pci("0x028000"), "network");
        assert_eq!(classify_pci("0x0d1100"), "wireless");
    }

    #[test]
    fn strips_hex_prefixes() {
        assert_eq!(strip_hex("0x10DE"), "10de");
        assert_eq!(strip_hex("8086"), "8086");
    }

    #[test]
    fn ssd_detection_uses_rotational_flag() {
        let nvme = DiskInfo {
            name: "nvme0n1".into(),
            rotational: false,
            ..Default::default()
        };
        assert!(nvme.is_ssd());
        assert_eq!(nvme.kind(), "nvme");
        let hdd = DiskInfo {
            rotational: true,
            ..Default::default()
        };
        assert!(!hdd.is_ssd());
        assert_eq!(hdd.kind(), "hdd");
    }

    #[test]
    fn detects_hardware_from_a_fixture_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = SystemPaths::with_root(dir.path());
        std::fs::create_dir_all(root.resolve("/proc")).unwrap();
        std::fs::write(
            root.resolve("/proc/cpuinfo"),
            "processor\t: 0\nvendor_id\t: GenuineIntel\nmodel name\t: Intel(R) Core(TM) i7-8650U\ncpu MHz\t: 1900.000\nflags\t\t: fpu vmx avx2 lm\n\nprocessor\t: 1\nvendor_id\t: GenuineIntel\nmodel name\t: Intel(R) Core(TM) i7-8650U\ncpu MHz\t: 2100.000\n\n",
        )
        .unwrap();
        std::fs::write(
            root.resolve("/proc/meminfo"),
            "MemTotal:       16384000 kB\nMemAvailable:    8192000 kB\nSwapTotal:       2097152 kB\nSwapFree:        2097152 kB\n",
        )
        .unwrap();
        let hw = HardwareInfo::detect(&root);
        assert_eq!(hw.cpu.logical_cores, 2);
        assert!(hw.cpu.model.contains("i7-8650U"));
        assert_eq!(hw.cpu.max_mhz, 2100);
        assert_eq!(hw.memory.total_kb, 16_384_000);
        assert!(hw.cpu.flags.contains(&"avx2".to_string()));
        assert!((hw.ram_gib() - 15.625).abs() < 0.01);
    }
}
