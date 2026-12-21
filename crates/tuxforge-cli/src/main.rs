//! `tuxforge` — universal Linux optimizer.
//!
//! Mode selection:
//!
//! * with a display server and no subcommand → launches the GUI (Tauri binary);
//! * `--tui` or no display server → the ratatui interface;
//! * any subcommand → non-interactive command line output.

mod cli;
mod render;
mod tui;

use std::io::Write;
use std::path::PathBuf;

use clap::Parser;
use tuxforge_core::backup::BackupRecord;
use tuxforge_core::config::Config;
use tuxforge_core::engine;
use tuxforge_core::executor::Executor;
use tuxforge_core::i18n::Locale;
use tuxforge_core::modules::benchmarks::system::SystemBenchModule;
use tuxforge_core::modules::benchmarks::{BenchmarkKind, BenchmarkReport};
use tuxforge_core::modules::drivers::DriverManager;
use tuxforge_core::modules::migration::distro_migrator::MachineBundle;
use tuxforge_core::modules::migration::snapshot::{Snapshot, SnapshotModule};
use tuxforge_core::modules::registry;
use tuxforge_core::modules::Module;
use tuxforge_core::profile::Profile;
use tuxforge_core::{SystemContext, VERSION};

use crate::cli::{Cli, Commands, OutputFormat, SnapshotAction};
use crate::render::*;

#[tokio::main]
async fn main() {
    let args = Cli::parse();
    let log = tuxforge_core::logging::init(args.verbose, args.quiet, true);
    if args.verbose {
        if let Some(path) = &log {
            eprintln!("{} {}", dim("log:"), path.display());
        }
    }

    let code = match run(args).await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("{} {err}", red("error:"));
            if err.to_string().contains("root") {
                eprintln!("{} try: sudo tuxforge ...", dim("hint:"));
            }
            2
        }
    };
    std::process::exit(code);
}

async fn run(args: Cli) -> tuxforge_core::Result<i32> {
    // `--remote` fans the same command out over SSH.
    if let Some(hosts) = args.remote.clone() {
        return run_remote(&args, &hosts).await;
    }

    let config = build_config(&args);
    let ctx = SystemContext::detect(config.clone(), args.dry_run, args.explain)?;

    match &args.command {
        None => {
            if args.tui || !has_display() {
                tui::run(ctx).await
            } else {
                println!("{} v{}", bold("TuxForge"), VERSION);
                println!(
                    "{} launch the desktop app with `npm run tauri dev`; this binary is the CLI.",
                    dim("note:")
                );
                println!("{} tuxforge scan   ·   tuxforge --tui", cyan("→"));
                Ok(0)
            }
        }
        Some(Commands::Tui) => tui::run(ctx).await,
        Some(Commands::Scan {
            module,
            findings_only,
        }) => scan(&ctx, &args, module, *findings_only).await,
        Some(Commands::Apply {
            profile,
            module,
            all,
            yes,
        }) => {
            let profile = profile.clone().or_else(|| args.profile.clone());
            apply(&ctx, &args, profile, module, *all, *yes).await
        }
        Some(Commands::Rollback {
            last,
            module,
            id,
            list,
        }) => rollback(&ctx, *last, module.clone(), id.clone(), *list),
        Some(Commands::Drivers {
            scan,
            install_recommended,
            problems,
        }) => drivers(&ctx, &args, *scan, *install_recommended, *problems).await,
        Some(Commands::Benchmark {
            before,
            after,
            full,
        }) => benchmark(&ctx, &args, *before, *after, *full).await,
        Some(Commands::Clean { journal_days }) => clean(&ctx, &args, *journal_days).await,
        Some(Commands::Export { file }) => export(&ctx, file),
        Some(Commands::Import { file }) => import(&ctx, file),
        Some(Commands::Info) => info(&ctx, &args),
        Some(Commands::Modules { category }) => modules(category.as_deref()),
        Some(Commands::Doctor) => doctor(&ctx, &args).await,
        Some(Commands::Config {
            show,
            write_defaults,
        }) => config_command(&config, *show, *write_defaults),
        Some(Commands::Snapshot { action }) => match action {
            SnapshotAction::Create { name } => snapshot_create(&ctx, name).await,
            SnapshotAction::List => snapshot_list(&ctx),
        },
        Some(Commands::Backups { prune }) => {
            if *prune {
                let removed = engine::prune_backups(&ctx)?;
                println!("{removed} old backup(s) removed");
            } else {
                backups_list(&ctx.backups.list());
            }
            Ok(0)
        }
    }
}

fn build_config(args: &Cli) -> Config {
    let mut config = match &args.config {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(contents) => Config::from_yaml(&contents).unwrap_or_default(),
            Err(err) => {
                eprintln!("{} cannot read {}: {err}", yellow("warning:"), path.display());
                Config::load(&tuxforge_core::util::SystemPaths::detect())
            }
        },
        None => Config::load(&tuxforge_core::util::SystemPaths::detect()),
    };
    if let Some(lang) = &args.lang {
        config.language = Locale::from_code(lang).or(config.language);
    }
    config.explain |= args.explain;
    if args.dry_run {
        config.dry_run_default = true;
    }
    config
}

fn has_display() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()
}

// ---------------------------------------------------------------- subcommands

async fn scan(
    ctx: &SystemContext,
    args: &Cli,
    module: &[String],
    findings_only: bool,
) -> tuxforge_core::Result<i32> {
    let only = if module.is_empty() {
        None
    } else {
        Some(module.to_vec())
    };
    let summary = engine::scan_all(ctx, only.as_deref()).await?;

    if matches!(args.format, OutputFormat::Json) {
        println!("{}", summary.to_json()?);
        return Ok(0);
    }

    println!("{} v{}  {}", bold("TuxForge"), VERSION, dim(&format!("({})", ctx.distro.summary())));
    println!(
        "{} {} · {} · {:.1} GiB RAM · {}",
        dim("hardware:"),
        ctx.hardware.cpu.model,
        ctx.hardware.cpu.governor.clone().unwrap_or_else(|| "no governor".into()),
        ctx.hardware.ram_gib(),
        ctx.hardware.gpu_summary()
    );
    if ctx.dry_run {
        println!("{}", yellow(ctx.i18n.t(tuxforge_core::i18n::Msg::DryRun)));
    }

    if !findings_only {
        print_score(&summary.score);
    }
    header("Findings");
    let with_findings: Vec<&tuxforge_core::modules::ModuleScan> = summary
        .modules
        .iter()
        .filter(|module| module.has_findings())
        .collect();
    print_findings(&with_findings, 40);

    let failed = summary.failures();
    if !failed.is_empty() {
        header("Modules that could not be scanned");
        for module in failed {
            println!(
                "  {} {}: {}",
                red("!"),
                module.id,
                module.error.clone().unwrap_or_default()
            );
        }
    }
    println!(
        "\n{} {} modules in {} ms",
        dim("Scanned"),
        summary.modules.len(),
        summary.duration_ms
    );
    Ok(0)
}

async fn apply(
    ctx: &SystemContext,
    args: &Cli,
    profile: Option<String>,
    module: &[String],
    all: bool,
    yes: bool,
) -> tuxforge_core::Result<i32> {
    let (ids, label) = if !module.is_empty() {
        (module.to_vec(), format!("{} module(s)", module.len()))
    } else if all {
        let ids = registry::ids().iter().map(|id| id.to_string()).collect();
        (ids, "every module".to_string())
    } else {
        let name = profile.unwrap_or_else(|| ctx.config.default_profile.clone());
        let profile = Profile::load(&name)?;
        (engine::profile_module_ids(&profile), format!("profile '{}'", profile.name))
    };

    let json = matches!(args.format, OutputFormat::Json);

    if ids.is_empty() {
        if json {
            println!("{{\"error\":\"no modules selected\"}}");
        } else {
            println!("{}", yellow(ctx.i18n.t(tuxforge_core::i18n::Msg::NoModulesSelected)));
        }
        return Ok(1);
    }
    if !json {
        println!("{} {label} → {} modules", bold("Applying"), ids.len());
    }

    if !args.dry_run && !yes && !confirm("Apply these changes?")? {
        if json {
            println!("{{\"error\":\"aborted\"}}");
        } else {
            println!("{}", dim("aborted"));
        }
        return Ok(1);
    }

    if args.explain && !json {
        header("Explanations");
        for id in &ids {
            if let Some(module) = registry::module_by_id(id) {
                if !module.explanation().is_empty() {
                    println!("  {} {}", cyan(module.id()), module.explanation());
                }
            }
        }
    }

    let summary = engine::apply_modules(ctx, &ids, args.dry_run).await?;

    if json {
        println!("{}", summary.to_json()?);
        return Ok(if summary.ok() { 0 } else { 1 });
    }

    header(if args.dry_run { "Planned changes" } else { "Applied changes" });
    for module in &summary.modules {
        if let Some(error) = &module.error {
            println!("  {} {:<20} {}", red("✗"), module.id, error);
            continue;
        }
        if module.skipped {
            let reason = module
                .result
                .messages
                .first()
                .cloned()
                .unwrap_or_else(|| "nothing to do".into());
            println!("  {} {:<20} {}", dim("·"), module.id, dim(&reason));
            continue;
        }
        for change in &module.result.changes {
            println!("  {} {:<20} {}", green("✓"), module.id, change.description);
            if let (Some(before), Some(after)) = (&change.before, &change.after) {
                println!("      {} {before} → {after}", dim(""));
            }
        }
        for message in &module.result.messages {
            for line in message.lines() {
                println!("      {}", dim(line));
            }
        }
    }

    println!(
        "\n{} applied · {} skipped · {} failed{}",
        green(&summary.applied.to_string()),
        summary.skipped,
        if summary.failed > 0 {
            red(&summary.failed.to_string())
        } else {
            summary.failed.to_string()
        },
        if summary.requires_reboot {
            format!(" · {}", yellow("reboot required"))
        } else {
            String::new()
        }
    );
    if !summary.backup_ids.is_empty() {
        println!(
            "{} {}",
            dim("backups:"),
            summary.backup_ids.join(", ")
        );
        println!("{} tuxforge rollback --last", dim("undo:"));
    }
    let _ = engine::prune_backups(ctx);
    Ok(if summary.ok() { 0 } else { 1 })
}

fn rollback(
    ctx: &SystemContext,
    last: bool,
    module: Option<String>,
    id: Option<String>,
    list: bool,
) -> tuxforge_core::Result<i32> {
    if list {
        backups_list(&ctx.backups.list());
        return Ok(0);
    }
    let target = if let Some(id) = id {
        id
    } else if let Some(module) = module {
        module
    } else if last {
        "last".to_string()
    } else {
        match ctx.backups.last() {
            Some(record) => record.id,
            None => {
                println!("{}", yellow("no backups yet — nothing to roll back"));
                return Ok(1);
            }
        }
    };

    let restored = engine::rollback(ctx, &target)?;
    println!(
        "{} restored {} path(s) from {}",
        green("✓"),
        restored.len(),
        target
    );
    for path in restored {
        println!("  {}", dim(&path));
    }
    Ok(0)
}

async fn drivers(
    ctx: &SystemContext,
    args: &Cli,
    _scan: bool,
    install_recommended: bool,
    problems: bool,
) -> tuxforge_core::Result<i32> {
    let mut manager = DriverManager::new();
    let devices = manager.scan_all(ctx)?;

    if matches!(args.format, OutputFormat::Json) {
        println!("{}", serde_json::to_string_pretty(&devices)?);
        return Ok(0);
    }

    header("Devices");
    let shown: Vec<_> = devices
        .iter()
        .filter(|device| !problems || device.needs_attention())
        .collect();
    if shown.is_empty() {
        println!("  {}", green("Every detected device already has the right driver."));
    }
    for device in &shown {
        let badge = match device.status {
            tuxforge_core::modules::drivers::DriverStatus::Optimal => green("✅ optimal"),
            tuxforge_core::modules::drivers::DriverStatus::Suboptimal => yellow("⚠️  suboptimal"),
            tuxforge_core::modules::drivers::DriverStatus::Missing => red("❌ missing"),
            tuxforge_core::modules::drivers::DriverStatus::Unknown => dim("? unknown"),
        };
        println!(
            "  {} {} {}",
            badge,
            bold(&format!("{} {}", device.vendor_name, device.device_name)),
            dim(&format!("[{} {}]", device.bus.id(), device.pci_id()))
        );
        println!(
            "      current: {}   recommended: {}",
            device
                .current_driver
                .as_ref()
                .map(|driver| driver.module.clone())
                .unwrap_or_else(|| "none".into()),
            device
                .recommended_driver
                .as_ref()
                .map(|driver| format!("{} ({})", driver.name, driver.packages.join(", ")))
                .unwrap_or_else(|| "unknown".into())
        );
        if let Some(driver) = &device.recommended_driver {
            if let Some(notes) = &driver.notes {
                println!("      {}", dim(notes));
            }
        }
    }

    if install_recommended {
        if !args.dry_run && !confirm("Install the recommended drivers?")? {
            return Ok(1);
        }
        let mut failures = 0usize;
        for device in manager.attention() {
            let Some(driver) = device.recommended_driver.clone() else {
                continue;
            };
            let result = match &device.current_driver {
                Some(current) => {
                    manager
                        .switch_driver(device, current, &driver, ctx, args.dry_run)
                        .await?
                }
                None => manager.install_driver(device, &driver, ctx, args.dry_run).await?,
            };
            for change in &result.changes {
                println!("  {} {}", green("✓"), change.description);
            }
            for message in &result.messages {
                println!("  {}", dim(&message.lines().next().unwrap_or_default()));
            }
            if result.changes.is_empty() {
                failures += 1;
            }
        }
        if failures > 0 {
            return Ok(1);
        }
    }
    Ok(0)
}

async fn benchmark(
    ctx: &SystemContext,
    args: &Cli,
    before: bool,
    after: bool,
    full: bool,
) -> tuxforge_core::Result<i32> {
    let label = if before {
        "before"
    } else if after {
        "after"
    } else {
        "manual"
    };
    let json = matches!(args.format, OutputFormat::Json);
    if !json {
        println!("{} {} …", bold("Benchmarking"), label);
    }

    let previous = BenchmarkReport::latest(&ctx.paths, BenchmarkKind::Cpu);
    let mut report = SystemBenchModule::run(ctx);
    report.label = label.to_string();

    if full {
        // Boot time and app launch are collected by their own modules.
        for id in ["boot_time", "app_launch"] {
            if let Some(module) = registry::module_by_id(id) {
                let _ = module.apply(ctx, false).await;
            }
        }
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        if !args.dry_run {
            report.save(&ctx.paths, false)?;
        }
        return Ok(0);
    }

    header("Results");
    for measurement in &report.measurements {
        println!(
            "  {:<18} {:>10.1} {}",
            measurement.name, measurement.value, measurement.unit
        );
    }
    if let Some(previous) = previous {
        header(format!("Compared with {}", previous.created_at).as_str());
        for (name, before_value, after_value, improvement) in report.compare(&previous) {
            match improvement {
                Some(improvement) if improvement >= 0.0 => println!(
                    "  {:<18} {before_value:>8.1} → {after_value:>8.1}  {}",
                    name,
                    green(&format!("{improvement:+.1} %"))
                ),
                Some(improvement) => println!(
                    "  {:<18} {before_value:>8.1} → {after_value:>8.1}  {}",
                    name,
                    red(&format!("{improvement:+.1} %"))
                ),
                None => {}
            }
        }
    }
    if !args.dry_run {
        let path = report.save(&ctx.paths, false)?;
        println!("\n{} {path}", dim("saved:"));
    }
    Ok(0)
}

async fn clean(ctx: &SystemContext, args: &Cli, journal_days: u32) -> tuxforge_core::Result<i32> {
    use tuxforge_core::modules::maintenance::cleanup::CleanupModule;
    let module = CleanupModule::new().with_journal_days(journal_days);
    let targets = module.measure(ctx).await?;
    let total: u64 = targets.iter().map(|target| target.bytes).sum();

    header("Reclaimable space");
    for target in &targets {
        println!(
            "  {:<24} {:>10}  {}",
            target.label,
            kilobyte_label(target.bytes),
            dim(&target.detail)
        );
    }
    println!("  {:<24} {:>10}", bold("total"), bold(&kilobyte_label(total)));

    if args.dry_run {
        println!("\n{}", yellow(ctx.i18n.t(tuxforge_core::i18n::Msg::DryRun)));
        return Ok(0);
    }
    if !confirm("Delete these caches?")? {
        return Ok(1);
    }
    let result = tuxforge_core::modules::Module::apply(&module, ctx, false).await?;
    for change in &result.changes {
        println!("  {} {}", green("✓"), change.description);
    }
    for message in &result.messages {
        println!("  {}", dim(message));
    }
    Ok(0)
}

fn export(ctx: &SystemContext, file: &PathBuf) -> tuxforge_core::Result<i32> {
    let bundle = MachineBundle::capture(ctx, Vec::new(), ctx.config.disabled_modules.clone());
    std::fs::write(file, bundle.to_yaml())
        .map_err(|err| tuxforge_core::Error::io(file.as_path(), err))?;
    println!("{} {}", green("✓"), file.display());
    Ok(0)
}

fn import(_ctx: &SystemContext, file: &PathBuf) -> tuxforge_core::Result<i32> {
    let contents =
        std::fs::read_to_string(file).map_err(|err| tuxforge_core::Error::io(file.as_path(), err))?;
    let bundle = MachineBundle::from_yaml(&contents)?;
    header("Imported profile");
    println!("  source      {}", bundle.distro_id);
    println!("  kernel      {}", bundle.kernel);
    println!("  cpu         {}", bundle.cpu);
    println!("  ram         {:.1} GiB", bundle.ram_gib);
    println!("  gpus        {}", if bundle.gpus.is_empty() { "—".to_string() } else { bundle.gpus.join(", ") });
    println!("  packages    {}", bundle.packages.len());
    println!("  created     {}", bundle.created_at);
    println!(
        "\n{} imported profiles are advisory: run `tuxforge apply --profile <name>` to apply \
         settings, and install packages manually after checking them.",
        dim("note:")
    );
    Ok(0)
}

fn info(ctx: &SystemContext, args: &Cli) -> tuxforge_core::Result<i32> {
    let distro = tuxforge_core::system::DistroSummary::from(&ctx.distro);
    let hardware = tuxforge_core::system::HardwareSummary::from(&ctx.hardware);

    if matches!(args.format, OutputFormat::Json) {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "version": VERSION,
                "distro": distro,
                "hardware": hardware,
                "suggested_profile": hardware.suggested_profile(),
            }))?
        );
        return Ok(0);
    }

    header("Distribution");
    println!("  {:<14} {}", "name", distro.name);
    println!("  {:<14} {} ({})", "id / base", distro.id, distro.base);
    println!("  {:<14} {}", "version", format!("{} {}", distro.version_id, distro.codename));
    println!("  {:<14} {}", "desktop", distro.desktop.clone().unwrap_or_else(|| "none".into()));
    println!("  {:<14} {}", "init", distro.init);
    println!("  {:<14} {}", "kernel", distro.kernel);
    println!("  {:<14} {}", "architecture", distro.architecture);
    if distro.container {
        println!("  {:<14} {}", "container", yellow("yes"));
    }

    header("Hardware");
    println!("  {:<14} {}", "cpu", hardware.cpu_model);
    println!(
        "  {:<14} {} cores / {} threads @ {} MHz",
        "cpu topology", hardware.physical_cores, hardware.logical_cores, hardware.max_mhz
    );
    println!("  {:<14} {}", "governor", hardware.governor.clone().unwrap_or_else(|| "—".into()));
    println!("  {:<14} {:.1} GiB (swap {:.1} GiB)", "memory", hardware.ram_gib, hardware.swap_gib);
    println!("  {:<14} {}", "gpu", hardware.gpu);
    for disk in &hardware.disks {
        println!(
            "  {:<14} {} {} — {:.0} GB",
            "disk", disk.name, disk.kind, disk.size_gb
        );
    }
    println!(
        "  {:<14} {}",
        "machine",
        format!(
            "{} {} ({})",
            hardware.vendor,
            hardware.product,
            if hardware.is_laptop { "laptop" } else { "desktop" }
        )
    );
    if let Some(battery) = hardware.battery_percent {
        println!("  {:<14} {} %", "battery", battery);
    }
    if let Some(temp) = hardware.hottest_c {
        println!("  {:<14} {:.1} °C", "hottest zone", temp);
    }
    println!(
        "  {:<14} {} pci / {} usb",
        "devices", hardware.pci_devices, hardware.usb_devices
    );
    println!(
        "  {:<14} {}",
        "suggested",
        cyan(&format!("--profile {}", hardware.suggested_profile()))
    );
    Ok(0)
}

fn modules(category: Option<&str>) -> tuxforge_core::Result<i32> {
    header("Modules");
    for (cat, entries) in registry::catalog() {
        if let Some(filter) = category {
            if cat.id() != filter {
                continue;
            }
        }
        println!("\n  {} {}", bold(cat.label()), dim(&format!("({})", cat.id())));
        for (id, name) in entries {
            println!("    {:<24} {}", id, name);
        }
    }
    Ok(0)
}

async fn doctor(ctx: &SystemContext, args: &Cli) -> tuxforge_core::Result<i32> {
    let ids: Vec<String> = ["troubleshooter", "ai_diagnostics", "ports", "health", "rfkill"]
        .iter()
        .map(|id| id.to_string())
        .collect();
    let summary = engine::scan_all(ctx, Some(&ids)).await?;
    if matches!(args.format, OutputFormat::Json) {
        println!("{}", summary.to_json()?);
        return Ok(0);
    }
    header("Doctor");
    let with_findings: Vec<_> = summary
        .modules
        .iter()
        .filter(|module| module.has_findings())
        .collect();
    print_findings(&with_findings, 30);
    Ok(0)
}

fn config_command(
    config: &Config,
    show: bool,
    write_defaults: bool,
) -> tuxforge_core::Result<i32> {
    if write_defaults {
        let path = config.save_user()?;
        println!("{} {}", green("✓"), path.display());
        return Ok(0);
    }
    if !show {
        let user = Config::user_path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "—".into());
        println!("{} {}", dim("user config:  "), user);
        println!("{} {}", dim("system config:"), Config::SYSTEM_PATH);
        return Ok(0);
    }
    println!("{}", config.to_yaml());
    Ok(0)
}

async fn snapshot_create(ctx: &SystemContext, name: &str) -> tuxforge_core::Result<i32> {
    let module = SnapshotModule::new().with_name(name);
    let result = tuxforge_core::modules::Module::apply(&module, ctx, ctx.dry_run).await?;
    for change in &result.changes {
        println!("{} {}", green("✓"), change.target);
    }
    Ok(0)
}

fn snapshot_list(ctx: &SystemContext) -> tuxforge_core::Result<i32> {
    let snapshots = SnapshotModule::list(ctx);
    if snapshots.is_empty() {
        println!("{}", dim("no snapshots yet"));
        return Ok(0);
    }
    header("Snapshots");
    for Snapshot {
        name,
        created_at,
        backups,
        ..
    } in snapshots
    {
        println!("  {:<32} {} backups  {}", name, backups.len(), dim(&created_at));
    }
    Ok(0)
}

fn backups_list(records: &[BackupRecord]) {
    if records.is_empty() {
        println!("{}", dim("no backups yet"));
        return;
    }
    header("Backups");
    println!("  {:<38} {:<18} {:>5}  {}", bold("ID"), bold("MODULE"), bold("FILES"), bold("WHEN"));
    for record in records {
        println!(
            "  {:<38} {:<18} {:>5}  {}",
            record.id,
            record.module_id,
            record.file_count(),
            dim(&record.created_at.to_rfc3339())
        );
    }
}

fn confirm(question: &str) -> tuxforge_core::Result<bool> {
    if matches!(std::env::var("TUXFORGE_ASSUME_YES").as_deref(), Ok("1")) {
        return Ok(true);
    }
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() {
        println!(
            "{}",
            yellow("stdin is not a terminal — pass --yes to confirm non-interactively")
        );
        return Ok(false);
    }
    print!("{} [y/N] ", bold(question));
    std::io::stdout().flush().ok();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).ok();
    Ok(matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes"))
}

// --------------------------------------------------------------------- remote

async fn run_remote(args: &Cli, hosts: &str) -> tuxforge_core::Result<i32> {
    let ctx = SystemContext::detect(build_config(args), true, args.explain)?;
    let forwarded: Vec<String> = std::env::args()
        .skip(1)
        .filter(|arg| !arg.starts_with("--remote"))
        .filter(|arg| !hosts.split(',').any(|host| host == arg))
        .collect();
    let command = format!(
        "tuxforge {} --format {} {}",
        forwarded.join(" "),
        if matches!(args.format, OutputFormat::Json) {
            "json"
        } else {
            "text"
        },
        if args.dry_run { "--dry-run" } else { "" }
    );

    let mut failures = 0;
    for host in hosts.split(',').map(|host| host.trim()).filter(|host| !host.is_empty()) {
        header(&format!("{host}"));
        let output = ctx
            .executor
            .run(
                tuxforge_core::executor::Command::new("ssh")
                    .arg(host)
                    .arg(&command)
                    .describe(format!("ssh {host} {command}"))
                    .timeout_secs(1800),
            )
            .await?;
        print!("{}", output.stdout);
        if !output.success() {
            eprintln!("{} {}", red("failed:"), output.stderr.trim());
            failures += 1;
        }
    }
    Ok(if failures == 0 { 0 } else { 1 })
}
