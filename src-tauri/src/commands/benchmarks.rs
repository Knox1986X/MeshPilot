//! Benchmark runs and before/after comparison.

use serde::Serialize;
use tauri::State;

use tuxforge_core::modules::benchmarks::system::SystemBenchModule;
use tuxforge_core::modules::benchmarks::{BenchmarkKind, BenchmarkReport};

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct BenchmarkSummary {
    pub report: BenchmarkReport,
    /// `(name, before, after, improvement %)` when a previous run exists.
    pub comparison: Vec<(String, f64, f64, Option<f64>)>,
}

#[tauri::command]
pub async fn run_benchmark(
    state: State<'_, AppState>,
    kind: Option<String>,
    label: Option<String>,
) -> Result<BenchmarkSummary, String> {
    let ctx = state.context()?;
    let kind_id = kind.unwrap_or_else(|| "cpu".to_string());
    let kind = BenchmarkKind::from_id(&kind_id)
        .ok_or_else(|| format!("unknown benchmark '{kind_id}'"))?;
    let previous = BenchmarkReport::latest(&ctx.paths, kind);

    let mut report = match kind {
        BenchmarkKind::Cpu | BenchmarkKind::Memory | BenchmarkKind::Disk => {
            SystemBenchModule::run(&ctx)
        }
        _ => {
            // Boot time / app launch / power live in their own modules; running
            // them through the registry keeps the CLI and the GUI identical.
            let id = match kind {
                BenchmarkKind::BootTime => "boot_time",
                BenchmarkKind::AppLaunch => "app_launch",
                _ => "power_bench",
            };
            if let Some(module) = tuxforge_core::modules::registry::module_by_id(id) {
                let _ = module.apply(&ctx, false).await;
            }
            let mut report = BenchmarkReport::new(kind, label.clone().unwrap_or_else(|| "manual".into()));
            if let Some(latest) = BenchmarkReport::latest(&ctx.paths, kind) {
                report.measurements = latest.measurements.clone();
            }
            report = report.machine(ctx.hardware.cpu.model.clone());
            let comparison = previous
                .as_ref()
                .map(|previous| report.compare(previous))
                .unwrap_or_default();
            return Ok(BenchmarkSummary { comparison, report });
        }
    };
    report.label = label.unwrap_or_else(|| "manual".into());
    let comparison = previous
        .as_ref()
        .map(|previous| report.compare(previous))
        .unwrap_or_default();
    report
        .save(&ctx.paths, ctx.dry_run)
        .map_err(|err| err.to_string())?;
    Ok(BenchmarkSummary { report, comparison })
}

#[tauri::command]
pub fn benchmark_history(
    state: State<'_, AppState>,
    kind: String,
) -> Result<Vec<BenchmarkReport>, String> {
    let ctx = state.context()?;
    let kind = BenchmarkKind::from_id(&kind)
        .ok_or_else(|| format!("unknown benchmark '{kind}'"))?;
    Ok(BenchmarkReport::history(&ctx.paths, kind))
}

/// One `(metric, before, after, delta)` row for the comparison table.
pub type ComparisonRow = (String, f64, f64, Option<f64>);

#[tauri::command]
pub fn compare_benchmarks(
    state: State<'_, AppState>,
    kind: String,
    before_index: Option<usize>,
    after_index: Option<usize>,
) -> Result<Vec<ComparisonRow>, String> {
    let ctx = state.context()?;
    let kind = BenchmarkKind::from_id(&kind)
        .ok_or_else(|| format!("unknown benchmark '{kind}'"))?;
    let history = BenchmarkReport::history(&ctx.paths, kind);
    let before = history
        .get(before_index.unwrap_or(history.len().saturating_sub(2)))
        .ok_or_else(|| "not enough benchmark runs to compare".to_string())?;
    let after = history
        .get(after_index.unwrap_or(history.len().saturating_sub(1)))
        .ok_or_else(|| "not enough benchmark runs to compare".to_string())?;
    Ok(after.compare(before))
}
