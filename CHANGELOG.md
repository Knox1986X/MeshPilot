# Changelog

All notable changes to TuxForge. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [0.3.0] — 2026-12-21

The first release with a complete engine and a usable interface.

### Added
- Engine (`crates/tuxforge-core`): distribution/hardware detection, module
  registry, scoring, backups, package abstraction, logging, profiles.
- ~100 modules across performance, drivers, network, security, cleanliness,
  storage, power, maintenance, desktop, software, hardware, gaming, migration,
  integrations, virtualization, benchmarks and AI.
- Driver manager over sysfs with a vendor/device database (GPU, Wi-Fi, Bluetooth,
  audio, fingerprint, printer, scanner, webcam, touchpad, Thunderbolt).
- Benchmark suite: CPU, memory and disk in-process; boot time, app launch and RAPL
  power draw through dedicated collectors. Results stored as JSON and comparable
  before/after.
- Migration: machine bundle export/import, restore points, dotfiles repository,
  dual-boot clock fix.
- Local AI: deterministic journal diagnostics, baseline anomaly detection and an
  optional Ollama client (off by default).
- CLI (`tuxforge`) with scan/apply/rollback/drivers/benchmark/clean/export/import/
  doctor/modules/config/snapshot, `--format json`, `--dry-run`, `--explain`,
  `--remote` SSH fan-out.
- TUI (ratatui): module list, details, dry-run toggle, apply and rescan.
- Desktop app (Tauri v2 + SolidJS): 14 pages, score gauge, category breakdown,
  driver table, benchmark charts, settings, Russian/English i18n, dark theme.
- Documentation: architecture, module reference, distro support, safety model, CLI
  reference, profiles, building, troubleshooting.
- CI: format, clippy, tests, distribution matrix, frontend type check and build;
  bundling and release workflows.

### Fixed
- First real `cargo build` / `cargo clippy -D warnings` / `cargo test` pass on
  Ubuntu 22.04 and 24.04 (145 tests): duplicate `ModuleMeta` imports, an
  `Option`/`Result` mix-up in `SystemPaths::read`, `rollback()` signatures,
  `&&str` bindings from slice destructuring, a `display` binding that collided
  with `tracing::field::display`, and `new_without_default` across the module
  catalogue.
- Package maps now accept both spellings of the Red Hat family (`rhel`/`fedora`),
  `XDG_CURRENT_DESKTOP=ubuntu:GNOME` is normalised, and the package backend falls
  back to the distribution family when no binary is visible (fixtures, containers).
- `boot` sums the systemd total once; `cleanup` reads `1.4G` style journal sizes.
- Added the `services` module the built-in profiles referenced, and kept the
  high-risk GPU driver swap out of the default profiles.

### Notes
- The specification's `src-tauri/src/{core,modules,data,profiles}` lives in
  `crates/tuxforge-core` so the CLI and TUI stay free of GUI dependencies.
- `chart.js` is used for benchmark trends; the score gauge and category bars are
  plain SVG so they work without a canvas.

## [0.2.0] — unreleased
Internal: module tree, scoring weights, backup store.

## [0.1.0] — unreleased
Internal: workspace layout, detection spike.
