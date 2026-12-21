# Distribution support

TuxForge never branches on a distribution *name*. It normalises everything into
four package-manager families, then asks the package map which package to install.

## Supported bases

| Base | Distributions | Package manager | Status |
| --- | --- | --- | --- |
| `debian` | Debian 11/12/13, Ubuntu 20.04–25.04, Linux Mint 21/22, Pop!_OS, Zorin OS, elementary, Kali, Raspbian | `apt-get` / `dpkg` | primary target, CI-tested |
| `fedora` | Fedora 39–42, RHEL 8/9/10, Rocky, AlmaLinux, CentOS Stream, Nobara | `dnf` | CI-tested |
| `arch` | Arch, Manjaro, EndeavourOS, CachyOS, Garuda, ArcoLinux | `pacman` | CI-tested |
| `suse` | openSUSE Leap 15.x, Tumbleweed, SLES, GeckoLinux | `zypper` | CI-tested |

Anything else is detected best-effort: `ID_LIKE` is walked (`ubuntu` → `debian`,
`rhel` → `fedora`, `archlinux` → `arch`), and when nothing matches TuxForge still
runs every read-only module and refuses to apply package changes with a clear
message instead of guessing.

## What detection reads

| Fact | Source |
| --- | --- |
| distribution, version, codename | `/etc/os-release` (`ID`, `ID_LIKE`, `VERSION_ID`, `VERSION_CODENAME`) |
| desktop environment | `XDG_CURRENT_DESKTOP`, then `desktop-file` heuristics |
| init system | `/run/systemd/system`, `/sbin/openrc`, `/run/runit` |
| kernel | `/proc/sys/kernel/osrelease` |
| container | `/run/.containerenv`, `/.dockerenv`, cgroup contents |
| virtual machine | DMI (`/sys/class/dmi/id/{product_name,sys_vendor}`), hypervisor CPU flags |
| CPU, RAM, swap, zram | `/proc/cpuinfo`, `/proc/meminfo`, `/sys/block/zram*` |
| disks, scheduler, rotation | `/sys/block/*/{queue/scheduler,queue/rotational,size}` |
| PCI/USB devices, drivers | `/sys/bus/{pci,usb}/devices/*` |
| thermals, battery, charge limit | `/sys/class/thermal`, `/sys/class/power_supply` |
| GPU | PCI class `0x0300`, driver symlink → amdgpu/i915/nouveau/nvidia |

There is no `lspci`, `lsusb`, `dmidecode` or `inxi` dependency: sysfs is readable
without root and is identical on every distribution.

## Special cases

- **Containers.** Applying is disabled (`ctx.distro.container`), scanning still
  works. TuxForge never writes inside a container's overlay.
- **Virtual machines.** Power, thermal and GPU modules report "unsupported" with
  the reason (the hypervisor owns the hardware). Guest tools are recommended instead.
- **Immutable systems** (Silverblue, openSUSE MicroOS, NixOS). Detection works,
  `sysctl`/package modules report unsupported and the UI explains why; configuration
  modules that write to `/etc` still work where the directory is writable.
- **No systemd.** Service and timer modules return `Unsupported`; everything that
  writes files works normally.
- **ARM boards** (Raspberry Pi, Pine64). Same code path; the package map resolves
  `raspi-config`-specific keys only on Debian-based images.

## Adding a distribution

1. If it uses one of the four package managers, only `data/package_map.yaml` may
   need a new branch for package names that differ.
2. If it is a new family, implement `PackageManager` for it in
   `crates/tuxforge-core/src/package_manager.rs` (six small methods) and add a
   `DistroBase` variant.
3. Add a fixture to `crates/tuxforge-core/src/testing.rs` and to
   `tests/fixtures/` so the matrix test covers it.
