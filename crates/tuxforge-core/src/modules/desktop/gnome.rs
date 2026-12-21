//! `gnome` — GNOME Shell tweaks through gsettings.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::helpers::ModuleMeta;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, RiskLevel,
    ScanResult, Severity,
};
use crate::SystemContext;

/// Safe gsettings we are confident about: (schema, key, value, description).
pub const TWEAKS: &[(&str, &str, &str, &str)] = &[
    (
        "org.gnome.desktop.interface",
        "clock-show-seconds",
        "false",
        "A seconds counter costs a repaint every second.",
    ),
    (
        "org.gnome.desktop.interface",
        "enable-animations",
        "false",
        "Disabling animations makes old hardware feel twice as fast.",
    ),
    (
        "org.gnome.desktop.peripherals.touchpad",
        "tap-to-click",
        "true",
        "Tap-to-click on by default.",
    ),
    (
        "org.gnome.desktop.interface",
        "color-scheme",
        "prefer-dark",
        "Dark theme reduces eye strain and battery use on OLED panels.",
    ),
    (
        "org.gnome.shell.extensions.dash-to-dock",
        "click-action",
        "minimize",
        "Clicking a running app minimises it instead of doing nothing.",
    ),
];

pub struct GnomeModule {
    meta: ModuleMeta,
}

impl GnomeModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "gnome",
                "GNOME Shell",
                "A handful of gsettings that make GNOME feel faster and more \
                 consistent, applied per user.",
                Category::Desktop,
                RiskLevel::Low,
            )
            .without_root()
            .explain(
                "GNOME's defaults favour the showcase, not the daily driver: animations \
                 on weak GPUs, seconds in the clock, no tap-to-click. These settings are \
                 per user and reversible with one command each.",
            ),
        }
    }

    /// Only touch GNOME sessions.
    pub fn applies(ctx: &SystemContext) -> bool {
        matches!(
            ctx.distro.desktop.as_deref(),
            Some("GNOME") | Some("Cinnamon") | Some("Budgie") | Some("Unity")
        )
    }
}

impl Default for GnomeModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for GnomeModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        if !Self::applies(ctx) {
            return Ok(ScanResult::unsupported(format!(
                "desktop is {}",
                ctx.distro.desktop.as_deref().unwrap_or("unknown")
            )));
        }
        let has_gsettings = ctx.executor.program_exists("gsettings");
        let mut result = ScanResult::new(0);
        result
            .details
            .insert("gsettings".into(), has_gsettings.to_string());

        if !has_gsettings {
            result.findings.push(Finding::new(
                Severity::Info,
                "gsettings is not available",
                "The GNOME libraries are not installed for this user.",
                "absent",
                "gsettings available",
            ));
            result.score = 70;
            result.recompute_status();
            return Ok(result);
        }

        let mut matching = 0usize;
        for &(schema, key, value, description) in TWEAKS {
            let output = ctx
                .executor
                .run(
                    Command::new("gsettings")
                        .arg("get")
                        .arg(schema)
                        .arg(key)
                        .describe(format!("gsettings get {schema} {key}"))
                        .timeout_secs(10),
                )
                .await?;
            let current = output.stdout.trim().to_string();
            result
                .details
                .insert(format!("{schema} {key}"), current.clone());
            if current == value {
                matching += 1;
            } else if !current.is_empty() {
                result.findings.push(Finding::info(
                    format!("{key} = {current}"),
                    description,
                    current,
                    value.to_string(),
                ));
            }
        }
        result.score = ((matching * 100) / TWEAKS.len()).min(100) as u8;
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if !Self::applies(ctx) || !ctx.executor.program_exists("gsettings") {
            return Ok(result.with_message("no GNOME session detected"));
        }
        for &(schema, key, value, description) in TWEAKS {
            if dry_run {
                result
                    .messages
                    .push(format!("gsettings set {schema} {key} {value}"));
                continue;
            }
            let output = ctx
                .run(
                    self.meta.id,
                    Command::new("gsettings")
                        .arg("set")
                        .arg(schema)
                        .arg(key)
                        .arg(value)
                        .describe(format!("gsettings set {schema} {key} {value}")),
                )
                .await?;
            if output.success() {
                result.changes.push(AppliedChange::new(
                    ChangeKind::Config,
                    format!("{schema} {key}"),
                    description.to_string(),
                ));
            } else {
                result
                    .messages
                    .push(format!("{schema} {key}: {}", output.stderr.trim()));
            }
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        for &(schema, key, _, _) in TWEAKS {
            let _ = ctx
                .run(
                    self.meta.id,
                    Command::new("gsettings")
                        .arg("reset")
                        .arg(schema)
                        .arg(key)
                        .describe(format!("gsettings reset {schema} {key}")),
                )
                .await;
        }
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(GnomeModule::new())]
}
