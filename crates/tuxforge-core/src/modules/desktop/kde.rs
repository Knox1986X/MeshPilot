//! `kde` — KDE Plasma tweaks through kwriteconfig.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::helpers::ModuleMeta;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

/// (file, group, key, value, description)
pub const TWEAKS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "kdeglobals",
        "KDE",
        "AnimationDurationFactor",
        "0.5",
        "Halve Plasma animation durations — the single biggest perceived speed-up.",
    ),
    (
        "kwinrc",
        "Compositing",
        "LatencyPolicy",
        "Low",
        "Prioritise latency over compositor smoothness.",
    ),
    (
        "kwinrc",
        "Effect-blur",
        "BlurStrength",
        "6",
        "Softer blur costs less GPU time.",
    ),
    (
        "baloofilerc",
        "Basic Settings",
        "Indexing-Enabled",
        "false",
        "Baloo file indexing is the classic Plasma disk hog.",
    ),
];

pub struct KdeModule {
    meta: ModuleMeta,
}

impl KdeModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "kde",
                "KDE Plasma",
                "Animation speed, compositor latency, blur strength and Baloo \
                 indexing, applied through kwriteconfig.",
                Category::Desktop,
                RiskLevel::Low,
            )
            .without_root()
            .explain(
                "Plasma looks great with everything on. Turning the animation duration \
                 down and Baloo off is what makes it feel instant on a laptop.",
            ),
        }
    }

    pub fn applies(ctx: &SystemContext) -> bool {
        matches!(ctx.distro.desktop.as_deref(), Some("KDE") | Some("LXQt"))
    }
}

impl Default for KdeModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for KdeModule {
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
        let has_tool = ctx.executor.program_exists("kwriteconfig6")
            || ctx.executor.program_exists("kwriteconfig5");
        let baloo = ctx
            .executor
            .run(
                Command::new("balooctl6")
                    .arg("status")
                    .describe("balooctl6 status")
                    .timeout_secs(10),
            )
            .await
            .ok();

        let mut result = ScanResult::new(0);
        result
            .details
            .insert("kwriteconfig".into(), has_tool.to_string());
        result.details.insert(
            "baloo".into(),
            baloo
                .map(|out| out.stdout.trim().replace('\n', " "))
                .unwrap_or_else(|| "not installed".into()),
        );
        if !has_tool {
            result.findings.push(Finding::info(
                "KDE configuration tools not found",
                "Install plasma-workspace to tune Plasma from the CLI.",
                "absent",
                "kwriteconfig6",
            ));
            result.score = 70;
        } else {
            result.score = 60;
            result.findings.push(Finding::info(
                "Plasma defaults are tuned for looks",
                "Animation factor 1.0, blur enabled and Baloo indexing on.",
                "defaults",
                "0.5 / Low latency / no Baloo",
            ));
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if !Self::applies(ctx) {
            return Ok(result.with_message("no Plasma session detected"));
        }
        let tool = if ctx.executor.program_exists("kwriteconfig6") {
            "kwriteconfig6"
        } else {
            "kwriteconfig5"
        };
        for &(file, group, key, value, description) in TWEAKS {
            let command = Command::new(tool)
                .arg("--file")
                .arg(file)
                .arg("--group")
                .arg(group)
                .arg("--key")
                .arg(key)
                .arg(value)
                .describe(format!("{tool} {file} {group}/{key}={value}"));
            if dry_run {
                result.messages.push(command.display());
                continue;
            }
            if ctx.run(self.meta.id, command).await?.success() {
                result.changes.push(AppliedChange::new(
                    ChangeKind::Config,
                    format!("{file}:{group}/{key}"),
                    description.to_string(),
                ));
            }
        }
        result
            .messages
            .push("log out and back in for the Plasma changes to take effect".into());
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        let _ = ctx;
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(KdeModule::new())]
}
