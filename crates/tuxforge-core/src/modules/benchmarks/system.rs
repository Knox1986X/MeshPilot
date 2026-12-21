//! `bench_system` — CPU, memory and disk throughput in-process.

use std::time::Instant;

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::benchmarks::{BenchmarkKind, BenchmarkReport, Measurement};
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub struct SystemBenchModule {
    meta: ModuleMeta,
}

impl SystemBenchModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "bench_system",
                "CPU / RAM / disk benchmark",
                "Deterministic in-process benchmark: integer math, memory bandwidth and \
                 sequential disk throughput.",
                Category::Benchmarks,
                RiskLevel::Safe,
            )
            .explain(
                "A benchmark is only useful if you can repeat it. These three tests are \
                 deliberately boring — no GPU, no network, no threads racing on shared \
                 state — so the numbers are comparable between runs.",
            ),
        }
    }

    /// Integer workload; returns operations per second.
    pub fn cpu_ops(iterations: u64) -> f64 {
        let started = Instant::now();
        let mut accumulator: u64 = 0x1234_5678;
        for index in 0..iterations {
            accumulator = accumulator
                .wrapping_mul(6364136223846793005)
                .wrapping_add(index | 1);
            accumulator ^= accumulator >> 29;
        }
        let elapsed = started.elapsed().as_secs_f64().max(1e-9);
        std::hint::black_box(accumulator);
        iterations as f64 / elapsed
    }

    /// Memory copy bandwidth in GiB/s.
    pub fn memory_gib_per_second(size_mb: usize, passes: usize) -> f64 {
        let bytes = size_mb * 1024 * 1024;
        let source = vec![7u8; bytes];
        let mut destination = vec![0u8; bytes];
        let started = Instant::now();
        for _ in 0..passes {
            destination.copy_from_slice(&source);
            std::hint::black_box(&destination);
        }
        let elapsed = started.elapsed().as_secs_f64().max(1e-9);
        (bytes as f64 * passes as f64) / elapsed / (1024.0 * 1024.0 * 1024.0)
    }

    /// Sequential write+read throughput in MiB/s.
    pub fn disk_mib_per_second(dir: &std::path::Path, size_mb: usize) -> std::io::Result<f64> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("tuxforge-bench.tmp");
        let block = vec![0xA5u8; 1024 * 1024];
        let started = Instant::now();
        {
            use std::io::Write;
            let mut file = std::fs::File::create(&path)?;
            for _ in 0..size_mb {
                file.write_all(&block)?;
            }
            file.sync_all()?;
        }
        let write_seconds = started.elapsed().as_secs_f64().max(1e-9);

        let read_started = Instant::now();
        {
            use std::io::Read;
            let mut file = std::fs::File::open(&path)?;
            let mut buffer = vec![0u8; 1024 * 1024];
            while file.read(&mut buffer)? > 0 {
                std::hint::black_box(&buffer);
            }
        }
        let read_seconds = read_started.elapsed().as_secs_f64().max(1e-9);
        let _ = std::fs::remove_file(&path);

        Ok(((size_mb as f64 / read_seconds) + (size_mb as f64 / write_seconds)) / 2.0)
    }

    /// Run every measurement that makes sense in this environment.
    pub fn run(ctx: &SystemContext) -> BenchmarkReport {
        let mut report = BenchmarkReport::new(BenchmarkKind::Cpu, "manual")
            .machine(format!(
                "{} / {:.1} GiB",
                ctx.hardware.cpu.model,
                ctx.hardware.ram_gib()
            ));

        report = report.with(Measurement::throughput(
            "cpu.single_thread",
            Self::cpu_ops(4_000_000),
            "ops/s",
        ));
        report = report.with(Measurement::throughput(
            "memory.copy",
            Self::memory_gib_per_second(32, 8),
            "GiB/s",
        ));

        // Disk: write into the state dir so the test uses the real filesystem.
        let scratch = ctx.paths.resolve("/var/tmp");
        if let Ok(throughput) = Self::disk_mib_per_second(&scratch, 64) {
            report = report.with(Measurement::throughput("disk.sequential", throughput, "MiB/s"));
        } else {
            report = report.note("disk benchmark skipped: /var/tmp is not writable");
        }
        report
    }

    fn latest_summary(ctx: &SystemContext) -> Option<String> {
        let report = BenchmarkReport::latest(&ctx.paths, BenchmarkKind::Cpu)?;
        let cpu = report.get("cpu.single_thread")?.value;
        Some(format!("{cpu:.0} ops/s ({})", report.created_at))
    }
}

impl Default for SystemBenchModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for SystemBenchModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let mut result = ScanResult::new(100);
        result.details.insert(
            "last CPU run".into(),
            Self::latest_summary(ctx).unwrap_or_else(|| "never".into()),
        );
        let history = BenchmarkReport::history(&ctx.paths, BenchmarkKind::Cpu);
        result
            .details
            .insert("runs stored".into(), history.len().to_string());
        if history.len() >= 2 {
            let current = &history[0];
            let previous = &history[1];
            for (name, before, after, improvement) in current.compare(previous) {
                if let Some(improvement) = improvement {
                    result.findings.push(Finding::info(
                        format!("{name}: {improvement:+.1} % since the previous run"),
                        "Positive means faster (throughput) or lower latency.",
                        format!("{before:.1}"),
                        format!("{after:.1}"),
                    ));
                }
            }
        } else {
            result.findings.push(Finding::info(
                "not enough runs to compare",
                "Run the benchmark before and after an optimization to see the delta.",
                format!("{} run(s)", history.len()),
                "2 runs".to_string(),
            ));
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if dry_run {
            result
                .messages
                .push("would run the CPU, memory and disk benchmarks".into());
            return Ok(result);
        }
        let report = Self::run(ctx);
        let path = report.save(&ctx.paths, false)?;
        for measurement in &report.measurements {
            result.messages.push(format!(
                "{}: {:.1} {}",
                measurement.name, measurement.value, measurement.unit
            ));
        }
        result.changes.push(AppliedChange::new(
            ChangeKind::Command,
            "benchmark",
            format!("results saved to {path}"),
        ));
        Ok(result)
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(SystemBenchModule::new())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_benchmark_produces_a_positive_rate() {
        let ops = SystemBenchModule::cpu_ops(200_000);
        assert!(ops > 0.0);
    }

    #[test]
    fn memory_benchmark_returns_positive_bandwidth() {
        assert!(SystemBenchModule::memory_gib_per_second(4, 2) > 0.1);
    }

    #[test]
    fn disk_benchmark_writes_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let throughput = SystemBenchModule::disk_mib_per_second(dir.path(), 8).unwrap();
        assert!(throughput > 1.0);
        assert!(!dir.path().join("tuxforge-bench.tmp").exists());
    }
}
