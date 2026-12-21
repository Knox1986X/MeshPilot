# TuxForge

**Universal Linux optimizer.** One binary that detects your distribution, hardware
and desktop, scores the system from 0 to 100, and applies reversible optimizations —
with a GUI, a TUI and a scriptable CLI on top of the same Rust engine.

```
   ┌─ score ──────────────────────────────────────────────────────────┐
   │  66/100   grade B      Ubuntu 24.04 · GNOME · Ryzen 7 PRO 5850U  │
   │  performance 54 · security 59 · power 35 · drivers 86 · …        │
   └──────────────────────────────────────────────────────────────────┘
   ✓ every write backed up     ✓ dry-run by default     ✓ rollback in one command
```

## Why another "optimizer"?

Most Linux tweak scripts assume one distribution, one desktop and one kernel, write
files without telling you, and have no way back. TuxForge is built the other way
around:

| | Typical script | TuxForge |
| --- | --- | --- |
| Distributions | one | Debian/Ubuntu/Mint/Pop!/Zorin, Fedora/RHEL/Rocky, Arch/Manjaro/EndeavourOS, openSUSE |
| Package names | hard-coded | resolved per base from `data/package_map.yaml` |
| Preview | none | full dry-run producing the exact change list |
| Undo | none | snapshot before every write, `tuxforge rollback --last` |
| Interface | bash | Tauri GUI, ratatui TUI, CLI with `--format json` |
| Explanation | comments | a "why this matters" paragraph per module, `--explain` |

## Features

- **~100 modules** in 17 categories: kernel/memory/zram/CPU/I-O, drivers, network
  stack, DNS and mirrors, firewall and hardening, desktop tweaks, packages and
  codecs, hardware health, gaming, cleanup, migration, benchmarks and local AI
  diagnostics.
- **Driver manager** built on sysfs: every PCI/USB device with the driver in use,
  the recommended one and the package that provides it (open-source vs proprietary,
  with a compatibility database).
- **Score 0–100** with a weighted per-category breakdown, so "improving the number"
  means something specific.
- **Backups and rollback** for every change, including installed packages and
  executed commands.
- **Benchmarks** before and after: CPU, memory, disk, boot time, app launch, power
  draw, stored as JSON in `/var/lib/tuxforge/benchmarks`.
- **Russian and English** interface, auto-detected from `$LANG`, switchable at runtime.
- **Works headless**: `tuxforge scan` on a server needs no display, no webview, no GTK.

## Install

```bash
# Debian / Ubuntu / Mint / Pop!_OS / Zorin
sudo apt install ./tuxforge_0.3.0_amd64.deb

# Fedora / RHEL / Rocky / AlmaLinux
sudo dnf install ./tuxforge-0.3.0-1.x86_64.rpm

# any distribution — portable
chmod +x TuxForge_0.3.0_amd64.AppImage && ./TuxForge_0.3.0_amd64.AppImage

# CLI only (servers, containers, rescue systems)
sudo install -Dm755 tuxforge /usr/local/bin/tuxforge
```

Or build from source: see [docs/building.md](docs/building.md).

## Quick start

```bash
tuxforge scan                     # read-only: score, findings, suggestions
tuxforge info                     # detected distribution and hardware
tuxforge apply --profile laptop --dry-run   # exactly what would change
sudo tuxforge apply --profile laptop --yes  # do it (every file is backed up)
sudo tuxforge rollback --last     # undo
```

Profiles: `desktop`, `laptop`, `gaming`, `server`, `old_hardware`, `privacy` — or
write your own in YAML ([docs/profiles.md](docs/profiles.md)).

```bash
tuxforge drivers --problems       # devices on a suboptimal driver
tuxforge benchmark --before       # measure, apply, then:
tuxforge benchmark --after        # see the delta
tuxforge clean                    # measure caches, then ask
tuxforge doctor                   # diagnose the classic breakages
tuxforge --tui                    # terminal UI
tuxforge --remote admin@srv1,admin@srv2 --profile server apply --dry-run
```

## Screens

The desktop app has a page per concern — Dashboard, Performance, Drivers, Network,
Security, Desktop, Software, Hardware, Gaming, Maintenance, Migration, Benchmarks,
AI and Settings — with a dark theme by default (light available), a cyan accent
(`#06b6d4`), Inter for text and JetBrains Mono for values.

Run the interface in a browser without a backend:

```bash
npm install && npm run dev   # http://localhost:1420 — simulated data, same UI
```

## How it works

```
SolidJS UI  →  Tauri commands  →  tuxforge-core (engine)
                                    ├── distro detection   (/etc/os-release)
                                    ├── hardware inventory (/sys, /proc)
                                    ├── modules (scan → apply → rollback)
                                    ├── package manager    (apt/dnf/pacman/zypper)
                                    └── backups + scoring
```

The engine is a plain Rust library, which is why the CLI and the GUI can never
disagree. Details: [docs/architecture.md](docs/architecture.md).

## Safety

- Scanning never changes anything; applying is a separate, explicit step.
- Every file is copied to `/var/lib/tuxforge/backups` before it is written, with the
  commands and packages recorded for rollback.
- Dry-run is available for every operation, and is what the GUI preview button uses.
- TuxForge never closes SSH when enabling the firewall, never reads or prints
  credentials, never purges old kernels and never builds a kernel as root.
- Everything is logged to `/var/log/tuxforge.log`.

Full model, including what TuxForge refuses to do: [docs/safety.md](docs/safety.md).

## Documentation

| | |
| --- | --- |
| [docs/architecture.md](docs/architecture.md) | workspace layout, module contract, scan/apply flow |
| [docs/modules.md](docs/modules.md) | every module with id, risk and file |
| [docs/distros.md](docs/distros.md) | supported distributions and detection rules |
| [docs/safety.md](docs/safety.md) | backups, rollback, dry-run, risk levels |
| [docs/cli.md](docs/cli.md) | command reference and exit codes |
| [docs/profiles.md](docs/profiles.md) | profiles and machine migration |
| [docs/building.md](docs/building.md) | toolchain, packaging, cross-compilation |
| [docs/troubleshooting.md](docs/troubleshooting.md) | when something does not work |

## Development

```bash
make install-deps   # Tauri + GTK + WebKitGTK for your distribution
make dev            # app with hot reload
make test           # cargo test + tsc + vite build
make lint           # rustfmt --check, clippy -D warnings, tsc
make cli            # just the tuxforge binary
```

Tests never touch the host: `SystemContext` is built over a temporary root with a
mock executor, and the distribution matrix runs twelve real `os-release` fixtures.

Contributions: [CONTRIBUTING.md](CONTRIBUTING.md). Security: [SECURITY.md](SECURITY.md).

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

TuxForge changes system configuration, which is exactly the kind of software that
should stay open: you must be able to read what it does to your machine before you
run it as root.
