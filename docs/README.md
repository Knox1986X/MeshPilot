# TuxForge documentation

TuxForge is one binary that detects a Linux machine, scores it from 0 to 100 and
applies reversible optimisations for it. It runs as a desktop app (Tauri + SolidJS),
as a terminal UI and as a plain CLI — all three drive the same Rust engine.

| Document | What it answers |
| --- | --- |
| [architecture.md](architecture.md) | How the workspace is split, why the engine is a library, how a scan flows end to end. |
| [modules.md](modules.md) | Every module: id, category, what it writes, risk level. |
| [distros.md](distros.md) | Supported distributions, detection rules, container and VM handling. |
| [safety.md](safety.md) | Backups, rollback, dry-run, risk levels and the "never do this" list. |
| [cli.md](cli.md) | Command reference with examples, exit codes and remote mode. |
| [profiles.md](profiles.md) | Built-in profiles, `extends`, and exporting a profile from another machine. |
| [building.md](building.md) | Toolchain, packaging, cross-compilation, how to run without a display. |
| [troubleshooting.md](troubleshooting.md) | When the app does not start, when a module fails, how to read the log. |

## The one-sentence version

> TuxForge finds what is suboptimal on *this* machine, explains why it matters,
> changes it only after a backup, and lets you undo it with one command.

## Design rules

1. **Nothing is applied blind.** Every scan finds, describes and recommends;
   applying is a separate, explicit step.
2. **Every write is backed up.** Files are copied to `/var/lib/tuxforge/backups`,
   commands and installed packages are recorded, and `tuxforge rollback` restores
   the previous state.
3. **No distribution-specific guesswork.** Package names, service names and file
   locations come from data files (`crates/tuxforge-core/data/*.yaml`), so a new
   distribution is a data change, not a code change.
4. **The GUI is not privileged.** The Tauri layer is a thin adapter; if a feature
   works in the GUI it works in the CLI, and vice versa.
