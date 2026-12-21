//! `boot` — where the boot time actually goes.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::traits::{
    ApplyResult, Category, Finding, Module, ModuleMeta, RiskLevel, ScanResult, Severity,
    Suggestion,
};
use crate::SystemContext;

pub struct BootModule {
    meta: ModuleMeta,
}

impl BootModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "boot",
                "Boot time",
                "Reads systemd-analyze and lists the units that delay startup.",
                Category::Performance,
                RiskLevel::Safe,
            )
            .read_only()
            .explain(
                "systemd-analyze blame is the fastest way to find the 20 seconds you \
                 are waiting for: usually NetworkManager-wait-online, a printer daemon \
                 or a stalled mount.",
            ),
        }
    }

    /// Parse `systemd-analyze blame` into (unit, seconds), slowest first.
    pub fn parse_blame(output: &str) -> Vec<(String, f64)> {
        let mut rows: Vec<(String, f64)> = output
            .lines()
            .filter_map(|line| {
                let mut parts = line.split_whitespace();
                let duration = parts.next()?;
                let unit = parts.next()?;
                Some((unit.to_string(), parse_systemd_duration(duration)?))
            })
            .collect();
        rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        rows
    }

    /// Parse `systemd-analyze` summary ("Startup finished in 2.1s (kernel) + ...").
    pub fn parse_total(output: &str) -> Option<f64> {
        let line = output.lines().next()?;
        // `Startup finished in 2.1s (kernel) + ... = 12.0s` — the part after `=`
        // is authoritative; summing the segments and the total would double it.
        if let Some((_, stated)) = line.split_once('=') {
            if let Some(seconds) = parse_systemd_duration(stated.trim()) {
                return Some(seconds);
            }
        }
        let mut total = 0.0;
        for token in line.split_whitespace() {
            if let Some(seconds) = parse_systemd_duration(token) {
                total += seconds;
            }
        }
        (total > 0.0).then_some(total)
    }
}

impl Default for BootModule {
    fn default() -> Self {
        Self::new()
    }
}


/// `1min 2.345s`, `2.345s`, `812ms` → seconds.
pub fn parse_systemd_duration(raw: &str) -> Option<f64> {
    let mut total = 0.0;
    let mut seen = false;
    for part in raw.split_whitespace() {
        if let Some(minutes) = part.strip_suffix("min") {
            total += minutes.parse::<f64>().ok()? * 60.0;
            seen = true;
        } else if let Some(seconds) = part.strip_suffix("ms") {
            total += seconds.parse::<f64>().ok()? / 1000.0;
            seen = true;
        } else if let Some(seconds) = part.strip_suffix('s') {
            total += seconds.parse::<f64>().ok()?;
            seen = true;
        }
    }
    seen.then_some(total)
}

#[async_trait]
impl Module for BootModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        if !ctx.distro.init.has_systemd() {
            return Ok(ScanResult::unsupported("systemd-analyze is not available"));
        }
        if ctx.dry_run || !ctx.executor.program_exists("systemd-analyze") {
            return Ok(ScanResult::new(100)
                .with_detail("boot", "systemd-analyze not available in this environment"));
        }

        let summary = ctx
            .executor
            .run(
                Command::new("systemd-analyze")
                    .describe("systemd-analyze")
                    .timeout_secs(30),
            )
            .await?;
        let blame = ctx
            .executor
            .run(
                Command::new("systemd-analyze")
                    .arg("blame")
                    .arg("--no-pager")
                    .describe("systemd-analyze blame")
                    .timeout_secs(60),
            )
            .await?;

        let total = Self::parse_total(&summary.stdout).unwrap_or(0.0);
        let rows = Self::parse_blame(&blame.stdout);
        let mut result = ScanResult::new(100);
        result
            .details
            .insert("total".into(), format!("{total:.1} s"));
        result.details.insert(
            "top unit".into(),
            rows.first()
                .map(|(unit, seconds)| format!("{unit} {seconds:.1}s"))
                .unwrap_or_else(|| "none".into()),
        );

        let mut score: i32 = 100;
        for (unit, seconds) in rows.iter().take(10) {
            if *seconds < 3.0 {
                continue;
            }
            let severity = if *seconds >= 15.0 {
                Severity::Warning
            } else {
                Severity::Info
            };
            score -= (*seconds as i32).min(25);
            result.findings.push(Finding::new(
                severity,
                format!("{unit} delays boot by {seconds:.1} s"),
                "A unit that waits for the network, a printer or a stalled mount.",
                format!("{seconds:.1} s"),
                "< 3 s".to_string(),
            ));
            result.suggestions.push(
                Suggestion::new(
                    format!("boot-{unit}"),
                    format!("Investigate {unit}"),
                    "Check 'systemctl status' and consider 'systemctl disable'. TuxForge \
                     never disables boot units automatically because the consequences \
                     depend on your setup.",
                )
                .with_command(format!("systemctl status {unit}"))
                .with_risk(RiskLevel::Medium),
            );
        }

        if total > 45.0 {
            score -= 10;
            result.findings.push(Finding::warning(
                format!("boot takes {total:.0} s"),
                "A desktop should reach the graphical target in well under 30 s.",
                format!("{total:.0} s"),
                "< 30 s".to_string(),
            ));
        }
        result.score = score.clamp(0, 100) as u8;
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, _ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        Ok(ApplyResult::new(dry_run)
            .with_message("boot analysis is read-only — disable slow units manually"))
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn module() -> BootModule {
    BootModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_systemd_durations() {
        assert_eq!(parse_systemd_duration("2.345s"), Some(2.345));
        assert_eq!(parse_systemd_duration("812ms"), Some(0.812));
        assert_eq!(parse_systemd_duration("1min 2.5s"), Some(62.5));
        assert_eq!(parse_systemd_duration("nonsense"), None);
    }

    #[test]
    fn parses_blame_output_sorted() {
        let output = "2.345s NetworkManager-wait-online.service\n 812ms cups.service\n12.1s snapd.service\n";
        let rows = BootModule::parse_blame(output);
        assert_eq!(rows[0].0, "snapd.service");
        assert!((rows[0].1 - 12.1).abs() < 1e-6);
        assert_eq!(rows.len(), 3);
    }

    #[test]
    fn parses_total_boot_time() {
        let output = "Startup finished in 2.1s (kernel) + 1.9s (initrd) + 8.0s (userspace) = 12.0s\n";
        assert_eq!(BootModule::parse_total(output), Some(12.0));
    }
}
