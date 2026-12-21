# Architecture

## Workspace layout

```
.
├── crates/
│   ├── tuxforge-core/        # the engine: detection, modules, scoring, backups
│   │   ├── src/
│   │   │   ├── lib.rs        # public API, VERSION, log path
│   │   │   ├── distro.rs     # /etc/os-release → Distro + DistroBase
│   │   │   ├── hardware.rs   # sysfs/procfs → CPU, RAM, disks, PCI, USB, battery
│   │   │   ├── context.rs    # SystemContext: everything a module may touch
│   │   │   ├── executor.rs   # command runner (dry-run aware, recorded)
│   │   │   ├── backup.rs     # snapshot store + rollback
│   │   │   ├── package_manager.rs # apt/dnf/pacman/zypper behind one trait
│   │   │   ├── scoring.rs    # module scores → category scores → 0–100
│   │   │   ├── engine.rs     # scan_all / apply_modules / rollback / profiles
│   │   │   ├── system.rs     # flat, serialisable summaries for IPC/CLI
│   │   │   └── modules/      # 13 categories, 100 modules
│   │   ├── data/             # package map, driver DB, sysctl presets, service list
│   │   └── profiles/         # desktop, laptop, gaming, server, old_hardware, privacy
│   └── tuxforge-cli/         # `tuxforge` binary: CLI + ratatui TUI
├── src-tauri/                # Tauri v2 shell: commands, state, bundle config
└── src/                      # SolidJS + Tailwind frontend (Vite root)
```

The specification's `src-tauri/src/{core,modules,data,profiles}` lives in
`crates/tuxforge-core` instead. Reason: the CLI and the TUI must work on machines
with no webview and no GTK, and a library crate is the only way to share the engine
without dragging Tauri in. `src-tauri` therefore contains nothing but IPC glue.

## Layers

```
┌──────────────────────────────────────────────────────────────┐
│ src/ (SolidJS)      pages → components → lib/api.ts          │
├──────────────────────────────────────────────────────────────┤
│ src-tauri/          #[tauri::command] fns → engine::*        │
├──────────────────────────────────────────────────────────────┤
│ tuxforge-core       engine → modules → ctx.{paths,executor,  │
│                     package_manager,backups,hardware,distro} │
├──────────────────────────────────────────────────────────────┤
│ Linux               /etc/os-release, /sys, /proc, systemctl, │
│                     apt/dnf/pacman/zypper                    │
└──────────────────────────────────────────────────────────────┘
```

## The module contract

Every optimisation implements the same trait:

```rust
#[async_trait]
pub trait Module: Send + Sync {
    fn meta(&self) -> &ModuleMeta;
    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult>;
    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult>;
    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()>;
}
```

`ModuleMeta` carries everything static: id, human name, description, category,
risk level, supported distribution bases, whether root is needed, whether the
module is read-only, and a one-paragraph "why this matters" explanation.

Four helper types cover the common shapes, which is why most modules are 40 lines
instead of 200:

| Helper | Use |
| --- | --- |
| `SysctlModule` | Read/write a group from `sysctl_presets.yaml` into `/etc/sysctl.d`. |
| `PackageSetModule` | Install a set of package-map keys, idempotent, rollback via package removal. |
| `ConfigFileModule` | Managed file with a TuxForge header, optional unit reload. |
| `UnitModule` | Enable/disable a systemd unit. |
| `ProbeModule` | Read-only scan returning a closure's findings. |

Modules that need real logic (GPU switching, firewall rules, snapshots, RDP,
benchmarks) implement the trait directly.

## Scan flow

1. `SystemContext::detect()` reads the distribution, hardware, config and builds
   the package manager for the detected base. Paths are resolved through
   `SystemPaths`, which prefixes `$TUXFORGE_ROOT` — that is how tests run against
   a temp directory instead of the host.
2. `engine::scan_all()` walks `modules::registry::all_modules()`, skipping disabled
   modules and calling `scan()` on each. A failing module becomes a `ModuleScan`
   with `error: Some(...)`; it never aborts the scan.
3. `SystemScore::compute()` averages module scores per category and weights them
   (performance and security 1.5, maintenance 0.8, informational categories 0.0).
4. The result is serialised once (`ScanSummary`) and reused by the CLI, the TUI
   and the GUI. Pages never re-scan by themselves.

## Apply flow

1. The caller picks module ids (or a profile, which expands to ids).
2. `apply_modules()` checks, per module: it exists, it is applicable, it is
   compatible with the base, and root is available when required.
3. `apply()` writes through `ctx.write_file_for()` and runs commands through
   `ctx.run()`. Both are dry-run aware: in a dry run nothing is written, no
   command is executed and the change list is still produced.
4. Each write is preceded by a snapshot. The backup id is returned in
   `ApplyResult` and shown in the UI.
5. `prune_backups()` keeps the newest `backup_retention` entries.

## Events and progress

The Tauri layer emits `scan://started`, `scan://progress`, `scan://finished`,
`apply://progress` and `benchmark://progress`. The frontend uses them to animate
the scan instead of freezing on a slow probe (SMART, mirror latency, RPKI).

## Testing without a Linux host

`crates/tuxforge-core/src/testing.rs` builds a `SystemContext` over a temporary
directory: `os-release`, `cpuinfo`, `meminfo`, `sys/class/...` fixtures and a mock
executor. Every module is therefore testable on macOS or on CI containers without
touching the host.
