//! Benchmarks: CPU/memory/disk throughput, boot time, app launch and power draw.
//!
//! Results are stored as JSON in `/var/lib/tuxforge/benchmarks`, which is how the
//! "before → after" comparison on the dashboard works.

pub mod app_launch;
pub mod boot_time;
pub mod power;
pub mod system;

use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::util::SystemPaths;

pub const BENCHMARK_DIR: &str = "/var/lib/tuxforge/benchmarks";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchmarkKind {
    Cpu,
    Memory,
    Disk,
    BootTime,
    AppLaunch,
    Power,
}

impl BenchmarkKind {
    pub fn id(&self) -> &'static str {
        match self {
            BenchmarkKind::Cpu => "cpu",
            BenchmarkKind::Memory => "memory",
            BenchmarkKind::Disk => "disk",
            BenchmarkKind::BootTime => "boot_time",
            BenchmarkKind::AppLaunch => "app_launch",
            BenchmarkKind::Power => "power",
        }
    }

    /// Human label for the benchmark page tabs.
    pub fn label(&self) -> &'static str {
        match self {
            BenchmarkKind::Cpu => "CPU",
            BenchmarkKind::Memory => "Memory",
            BenchmarkKind::Disk => "Disk",
            BenchmarkKind::BootTime => "Boot time",
            BenchmarkKind::AppLaunch => "App launch",
            BenchmarkKind::Power => "Power draw",
        }
    }

    pub fn all() -> &'static [BenchmarkKind] {
        &[
            BenchmarkKind::Cpu,
            BenchmarkKind::Memory,
            BenchmarkKind::Disk,
            BenchmarkKind::BootTime,
            BenchmarkKind::AppLaunch,
            BenchmarkKind::Power,
        ]
    }

    /// Parse the id used by the CLI and the IPC layer (`cpu`, `boot_time`, …).
    pub fn from_id(id: &str) -> Option<BenchmarkKind> {
        BenchmarkKind::all()
            .iter()
            .copied()
            .find(|kind| kind.id() == id)
    }
}

/// One measurement, e.g. `cpu.single_thread = 1240 ops/s`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Measurement {
    pub name: String,
    pub value: f64,
    pub unit: String,
    /// Higher is better (throughput) vs lower is better (latency).
    pub higher_is_better: bool,
}

impl Measurement {
    pub fn throughput(name: impl Into<String>, value: f64, unit: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value,
            unit: unit.into(),
            higher_is_better: true,
        }
    }

    pub fn latency(name: impl Into<String>, value: f64, unit: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value,
            unit: unit.into(),
            higher_is_better: false,
        }
    }

    /// Percentage improvement of `self` over `previous` (positive = better).
    pub fn improvement_over(&self, previous: &Measurement) -> Option<f64> {
        if previous.value.abs() < f64::EPSILON {
            return None;
        }
        let ratio = self.value / previous.value;
        Some(if self.higher_is_better {
            (ratio - 1.0) * 100.0
        } else {
            (1.0 - ratio) * 100.0
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkReport {
    pub kind: BenchmarkKind,
    pub created_at: String,
    pub label: String,
    pub measurements: Vec<Measurement>,
    pub machine: String,
    pub notes: Vec<String>,
}

impl BenchmarkReport {
    pub fn new(kind: BenchmarkKind, label: impl Into<String>) -> Self {
        Self {
            kind,
            created_at: chrono::Utc::now().to_rfc3339(),
            label: label.into(),
            measurements: Vec::new(),
            machine: String::new(),
            notes: Vec::new(),
        }
    }

    pub fn with(mut self, measurement: Measurement) -> Self {
        self.measurements.push(measurement);
        self
    }

    pub fn machine(mut self, machine: impl Into<String>) -> Self {
        self.machine = machine.into();
        self
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn get(&self, name: &str) -> Option<&Measurement> {
        self.measurements.iter().find(|m| m.name == name)
    }

    /// Compare against an older report of the same kind.
    pub fn compare(&self, previous: &BenchmarkReport) -> Vec<(String, f64, f64, Option<f64>)> {
        self.measurements
            .iter()
            .map(|current| {
                let before = previous.get(&current.name);
                (
                    current.name.clone(),
                    before.map(|m| m.value).unwrap_or(0.0),
                    current.value,
                    before.and_then(|m| current.improvement_over(m)),
                )
            })
            .collect()
    }

    /// Save into the benchmark directory; returns the file path.
    pub fn save(&self, paths: &SystemPaths, dry_run: bool) -> Result<String> {
        let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S").to_string();
        let path = format!("{BENCHMARK_DIR}/{}-{}.json", self.kind.id(), stamp);
        if !dry_run {
            crate::util::write_atomic(
                &paths.resolve(&path),
                &serde_json::to_string_pretty(self)?,
            )?;
        }
        Ok(path)
    }

    /// All stored reports of one kind, newest first.
    pub fn history(paths: &SystemPaths, kind: BenchmarkKind) -> Vec<BenchmarkReport> {
        let mut reports: Vec<BenchmarkReport> = paths
            .list(BENCHMARK_DIR)
            .into_iter()
            .filter(|path| {
                path.rsplit('/')
                    .next()
                    .map(|name| name.starts_with(kind.id()))
                    .unwrap_or(false)
            })
            .filter_map(|path| {
                let contents = paths.read(&path)?;
                serde_json::from_str(&contents).ok()
            })
            .collect();
        reports.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        reports
    }

    /// Last report of this kind, if any.
    pub fn latest(paths: &SystemPaths, kind: BenchmarkKind) -> Option<BenchmarkReport> {
        Self::history(paths, kind).into_iter().next()
    }
}

pub fn modules() -> Vec<Box<dyn crate::modules::traits::Module>> {
    let mut all: Vec<Box<dyn crate::modules::traits::Module>> = Vec::new();
    all.extend(system::modules());
    all.extend(boot_time::modules());
    all.extend(app_launch::modules());
    all.extend(power::modules());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn improvement_respects_direction() {
        let faster = Measurement::throughput("cpu", 120.0, "ops/s");
        let slower = Measurement::throughput("cpu", 100.0, "ops/s");
        let better = faster.improvement_over(&slower).expect("both measured");
        assert!((better - 20.0).abs() < 1e-9, "+20 % expected, got {better}");

        let lower_latency = Measurement::latency("ping", 10.0, "ms");
        let higher_latency = Measurement::latency("ping", 20.0, "ms");
        assert_eq!(lower_latency.improvement_over(&higher_latency), Some(50.0));
        let worse = slower.improvement_over(&faster).expect("both measured");
        assert!(
            (worse + 16.666_666_666_666_668).abs() < 1e-9,
            "-16.67 % expected, got {worse}"
        );
    }

    #[test]
    fn reports_round_trip_through_disk() {
        let dir = tempfile::tempdir().unwrap();
        let paths = SystemPaths::with_root(dir.path());
        let report = BenchmarkReport::new(BenchmarkKind::Cpu, "before")
            .with(Measurement::throughput("cpu.single", 1000.0, "ops/s"))
            .machine("test");
        let path = report.save(&paths, false).unwrap();
        assert!(paths.resolve(&path).exists());

        let history = BenchmarkReport::history(&paths, BenchmarkKind::Cpu);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].label, "before");
        assert!(BenchmarkReport::latest(&paths, BenchmarkKind::Disk).is_none());
    }
}
