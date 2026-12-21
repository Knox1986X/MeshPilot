# Module reference

Every optimisation TuxForge ships. The ids in the **id** column are what you pass to
`tuxforge apply --module <id>`, what profiles reference and what appears in backups.
`tuxforge modules` prints the same list from the compiled registry, so it can never
drift from this page.

Total: **~100 modules** in **17 categories** (generated from the module constructors in
`crates/tuxforge-core/src/modules`).

## Performance (7)

Kernel sysctls, CPU governor/EPP, zram, memory tuning, I/O scheduler, boot time analysis and gaming tuning. The first three are the ones that matter on most machines.

| id | module | risk | file |
| --- | --- | --- | --- |
| `boot` | Boot time | safe | `src/modules/performance/boot.rs` |
| `cgroups` | cgroup limits | low | `src/modules/performance/cgroups.rs` |
| `cpu` | CPU governor | low | `src/modules/performance/cpu.rs` |
| `custom_kernel` | Custom kernel | high | `src/modules/performance/custom_kernel.rs` |
| `kernel` | Kernel tuning | low | `src/modules/performance/kernel.rs` |
| `memory` | Memory management | low | `src/modules/performance/memory.rs` |
| `zram` | zram swap | medium | `src/modules/performance/zram.rs` |

## Drivers (6)

Device-level modules built on the sysfs scanner and `driver_database.yaml`: GPU switching, Wi-Fi, Bluetooth codecs, audio firmware, printing, scanners, webcams, fingerprints, touchpads and Thunderbolt.

| id | module | risk | file |
| --- | --- | --- | --- |
| `bt_codecs` | Bluetooth audio codecs | low | `src/modules/drivers/bluetooth.rs` |
| `fingerprint_pam` | Fingerprint login (PAM) | medium | `src/modules/drivers/fingerprint.rs` |
| `firmware` | Firmware updates | medium | `src/modules/drivers/firmware.rs` |
| `network_driver` | Ethernet firmware | low | `src/modules/drivers/network.rs` |
| `rfkill` | Radio kill switches | safe | `src/modules/drivers/wifi.rs` |
| `sof_firmware` | Sound Open Firmware | low | `src/modules/drivers/audio.rs` |

## Network (7)

TCP/IP stack (BBR + fq), DNS latency probing, distribution mirrors, Wi-Fi power saving, firewall rules and split tunnelling. Nothing here closes port 22.

| id | module | risk | file |
| --- | --- | --- | --- |
| `dns` | DNS resolver | low | `src/modules/network/dns.rs` |
| `dpi_bypass` | DPI bypass (zapret) | high | `src/modules/network/dpi_bypass.rs` |
| `mirrors` | Package mirrors | medium | `src/modules/network/mirrors.rs` |
| `profiles` | Network profiles | low | `src/modules/network/profiles.rs` |
| `qos` | Traffic shaping | medium | `src/modules/network/qos.rs` |
| `stack` | TCP/IP stack | low | `src/modules/network/stack.rs` |
| `vpn` | VPN | low | `src/modules/network/vpn.rs` |

## Security (15)

Firewall, sysctl hardening, AppArmor, auditd, browser sandbox profiles, disk-encryption reporting, open-port inventory, rootkit scanning, privacy (hosts blocklist) and PAM review.

| id | module | risk | file |
| --- | --- | --- | --- |
| `apparmor` | AppArmor | low | `src/modules/security/hardening.rs` |
| `audit` | Audit rules | low | `src/modules/security/audit.rs` |
| `auditd` | Audit daemon | low | `src/modules/security/audit.rs` |
| `encryption` | Disk encryption | safe | `src/modules/security/encryption.rs` |
| `firewall` | Firewall | medium | `src/modules/network/firewall.rs` |
| `hardening` | Kernel hardening | low | `src/modules/security/hardening.rs` |
| `ports` | Open ports | safe | `src/modules/security/ports.rs` |
| `privacy` | Privacy & telemetry | low | `src/modules/security/privacy.rs` |
| `rootkit` | Rootkit scan | low | `src/modules/security/rootkit.rs` |
| `sandbox` | Sandboxing | medium | `src/modules/security/sandbox.rs` |
| `sandbox_profile` | Browser sandbox profile | low | `src/modules/security/sandbox.rs` |
| `update_timers` | Update timers | low | `src/modules/maintenance/updates.rs` |
| `updates` | Automatic updates | low | `src/modules/maintenance/updates.rs` |
| `updates_dnf` | Automatic updates (dnf) | low | `src/modules/maintenance/updates.rs` |
| `vulnerability` | Security updates | low | `src/modules/security/vulnerability.rs` |

## Cleanliness (1)

Package cache, journal size and leftover files. Reports bytes reclaimed before deleting anything, and never touches root's caches.

| id | module | risk | file |
| --- | --- | --- | --- |
| `cleanup` | System cleanup | low | `src/modules/maintenance/cleanup.rs` |

## Storage (4)

SMART health and wear, TRIM, filesystem mount options and snapshots of `/etc`.

| id | module | risk | file |
| --- | --- | --- | --- |
| `disk` | Disk I/O & TRIM | low | `src/modules/performance/disk.rs` |
| `filesystem` | Filesystem options | medium | `src/modules/performance/filesystem.rs` |
| `storage_health` | SMART monitoring | low | `src/modules/hardware/storage_health.rs` |
| `storage_smart` | Disk wear | safe | `src/modules/hardware/storage_health.rs` |

## Power (3)

TLP packages, the generated TLP profile with a charge threshold, and battery health reporting.

| id | module | risk | file |
| --- | --- | --- | --- |
| `power` | Charge threshold | low | `src/modules/hardware/power.rs` |
| `tlp` | TLP packages | medium | `src/modules/hardware/power.rs` |
| `usb_power` | USB autosuspend | low | `src/modules/hardware/usb_power.rs` |

## Maintenance (4)

System updates, unattended-upgrades, unit health, bloat services and the self-healing baseline.

| id | module | risk | file |
| --- | --- | --- | --- |
| `health` | Hardware health | safe | `src/modules/maintenance/health.rs` |
| `scheduler` | Maintenance schedule | low | `src/modules/maintenance/scheduler.rs` |
| `self_heal` | Self-healing | medium | `src/modules/maintenance/self_heal.rs` |
| `services` | Bloat services | low | `src/modules/maintenance/services.rs` |

## Desktop (10)

GNOME/KDE/XFCE tweaks, font rendering, themes, keybindings (read-only), login screen and wallpaper. Per-user: no root, rollback through `gsettings reset`.

| id | module | risk | file |
| --- | --- | --- | --- |
| `font_rendering` | Font rendering | low | `src/modules/desktop/fonts.rs` |
| `fonts` | Fonts | low | `src/modules/desktop/fonts.rs` |
| `gnome` | GNOME Shell | low | `src/modules/desktop/gnome.rs` |
| `kde` | KDE Plasma | low | `src/modules/desktop/kde.rs` |
| `keybindings` | Keyboard shortcuts | safe | `src/modules/desktop/keybindings.rs` |
| `login_screen` | Login screen | low | `src/modules/desktop/login_screen.rs` |
| `theme_gtk` | GTK theme | low | `src/modules/desktop/themes.rs` |
| `themes` | Theme assets | low | `src/modules/desktop/themes.rs` |
| `wallpaper` | Wallpaper | low | `src/modules/desktop/wallpaper.rs` |
| `xfce` | XFCE window manager | low | `src/modules/desktop/xfce.rs` |

## Software (8)

Base packages, Flatpak, codecs, browser policy, modern shell tools and the developer toolchain.

| id | module | risk | file |
| --- | --- | --- | --- |
| `browser` | Firefox | low | `src/modules/software/browser.rs` |
| `browser_policies` | Firefox hardening | low | `src/modules/software/browser.rs` |
| `codecs` | Multimedia codecs | low | `src/modules/software/codecs.rs` |
| `devtools` | Developer toolchain | low | `src/modules/software/devtools.rs` |
| `ecosystems` | Flatpak | low | `src/modules/software/ecosystems.rs` |
| `packages` | Base packages | low | `src/modules/software/packages.rs` |
| `shell` | Modern shell tools | low | `src/modules/software/shell.rs` |
| `shell_config` | Prompt | low | `src/modules/software/shell.rs` |

## Hardware (10)

Power profiles, thermal monitoring, display modes and VRR, input devices, USB autosuspend and storage health.

| id | module | risk | file |
| --- | --- | --- | --- |
| `boltd` | Thunderbolt daemon | low | `src/modules/drivers/thunderbolt.rs` |
| `display` | Display | safe | `src/modules/hardware/display.rs` |
| `input` | Input devices | safe | `src/modules/hardware/input.rs` |
| `printer` | Printing (CUPS) | low | `src/modules/drivers/printer.rs` |
| `printing` | Print services | low | `src/modules/drivers/printer.rs` |
| `sane` | Scanner backends | low | `src/modules/drivers/sane.rs` |
| `thermal` | Thermals | safe | `src/modules/hardware/thermal.rs` |
| `thunderbolt` | Thunderbolt | medium | `src/modules/drivers/thunderbolt.rs` |
| `touchpad` | Touchpad | low | `src/modules/drivers/touchpad.rs` |
| `webcam` | Webcam support | low | `src/modules/drivers/webcam.rs` |

## Gaming (2)

Mesa/Vulkan stack and the gaming profile (GameMode, MangoHud, shader cache, controller support).

| id | module | risk | file |
| --- | --- | --- | --- |
| `gaming` | Gaming stack | low | `src/modules/performance/gaming.rs` |
| `gaming_env` | Gaming environment | low | `src/modules/performance/gaming.rs` |

## Migration (5)

Machine bundle export/import, cloner probe, restore points, dotfiles repository and the dual-boot clock fix.

| id | module | risk | file |
| --- | --- | --- | --- |
| `distro_migrator` | Export machine profile | low | `src/modules/migration/distro_migrator.rs` |
| `dotfiles` | Dotfiles | low | `src/modules/migration/dotfiles.rs` |
| `dualboot` | Dual-boot clock | low | `src/modules/migration/dualboot.rs` |
| `machine_cloner` | Clone to another machine | safe | `src/modules/migration/machine_cloner.rs` |
| `snapshot` | Snapshots | low | `src/modules/migration/snapshot.rs` |

## Integrations (6)

Phone (KDE Connect), cloud remotes (rclone) and NAS mounts (SMB/NFS). Credentials are never read or written.

| id | module | risk | file |
| --- | --- | --- | --- |
| `cloud` | Cloud storage | low | `src/modules/integrations/cloud.rs` |
| `cloud_remotes` | Configured remotes | safe | `src/modules/integrations/cloud.rs` |
| `nas` | NAS client | low | `src/modules/integrations/nas.rs` |
| `nas_mounts` | Mounted shares | safe | `src/modules/integrations/nas.rs` |
| `phone` | Phone integration | low | `src/modules/integrations/phone.rs` |
| `phone_port` | KDE Connect firewall helper | low | `src/modules/integrations/phone.rs` |

## Virtualization (4)

Guest detection with the right guest tools, and Docker with daemon log rotation.

| id | module | risk | file |
| --- | --- | --- | --- |
| `docker` | Container runtime | low | `src/modules/virtualization/docker.rs` |
| `docker_config` | Docker daemon config | low | `src/modules/virtualization/docker.rs` |
| `vm` | Guest tools | low | `src/modules/virtualization/vm.rs` |
| `vm_detect` | Virtualisation detection | safe | `src/modules/virtualization/vm.rs` |

## Benchmarks (4)

CPU, memory and disk throughput in-process; boot time, app launch and power draw through their own collectors. Results are JSON in `/var/lib/tuxforge/benchmarks`.

| id | module | risk | file |
| --- | --- | --- | --- |
| `app_launch` | App launch time | safe | `src/modules/benchmarks/app_launch.rs` |
| `bench_power` | Power draw | safe | `src/modules/benchmarks/power.rs` |
| `bench_system` | CPU / RAM / disk benchmark | safe | `src/modules/benchmarks/system.rs` |
| `boot_time` | Boot time tracking | safe | `src/modules/benchmarks/boot_time.rs` |

## Ai (4)

Deterministic log diagnostics, anomaly detection against a stored baseline, hardware-aware advice and a troubleshooter. A local Ollama model is optional and off by default.

| id | module | risk | file |
| --- | --- | --- | --- |
| `advisor` | Advisor | safe | `src/modules/ai/advisor.rs` |
| `ai_diagnostics` | Log diagnostics | safe | `src/modules/ai/diagnostics.rs` |
| `anomaly` | Anomaly detection | safe | `src/modules/ai/anomaly.rs` |
| `troubleshooter` | Troubleshooter | safe | `src/modules/ai/troubleshooter.rs` |

## Risk levels

| level | meaning | examples |
| --- | --- | --- |
| safe | reads only, or writes a report | benchmarks, health probes, AI diagnostics |
| low | writes a managed file that is easy to undo | sysctl, fonts, packages |
| medium | installs kernel modules, touches drivers or power | GPU driver switch, TLP |
| high | changes boot behaviour; always needs explicit confirmation | custom kernel, PAM |

Every level is backed up the same way. Risk only changes how loudly the UI asks.
