//! `ai_diagnostics` — heuristic log analysis, optionally explained by a local LLM.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::ai;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Severity,
};
use crate::SystemContext;

pub const REPORT: &str = "/var/log/tuxforge-ai-report.txt";

pub struct DiagnosticsModule {
    meta: ModuleMeta,
}

impl DiagnosticsModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "ai_diagnostics",
                "Log diagnostics",
                "Reads this boot's kernel errors, matches them against known patterns and \
                 can ask a local Ollama model to explain them in plain language.",
                Category::Ai,
                RiskLevel::Safe,
            )
            .explain(
                "The heuristics do the real work — they run offline and are deterministic. The \
                 LLM is only used to explain, and only if you enabled it; nothing leaves the \
                 machine.",
            ),
        }
    }

    async fn journal(ctx: &SystemContext) -> String {
        if ctx.dry_run || !ctx.executor.program_exists("journalctl") {
            return String::new();
        }
        ctx.executor
            .run(
                Command::new("journalctl")
                    .arg("-p")
                    .arg("err")
                    .arg("-b")
                    .arg("--no-pager")
                    .arg("-n")
                    .arg("200")
                    .describe("journalctl -p err -b")
                    .timeout_secs(30),
            )
            .await
            .map(|output| output.stdout)
            .unwrap_or_default()
    }
}

impl Default for DiagnosticsModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for DiagnosticsModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let log = Self::journal(ctx).await;
        let mut result = ScanResult::new(100);
        result
            .details
            .insert("journal lines".into(), log.lines().count().to_string());
        result.details.insert(
            "Ollama".into(),
            if ai::probe_ollama(&ctx.config.ai).await {
                format!("{} at {}", ctx.config.ai.model, ctx.config.ai.endpoint)
            } else {
                "not available".into()
            },
        );

        if log.is_empty() {
            result.findings.push(Finding::info(
                "no journal available",
                "journalctl did not return anything (dry run, container or no errors).",
                "empty",
                "readable journal".to_string(),
            ));
            return Ok(result);
        }

        let hits = ai::match_patterns(&log);
        for (title, advice, line) in &hits {
            result.findings.push(Finding::new(
                Severity::Warning,
                title.clone(),
                advice.clone(),
                line.clone(),
                "see the advice in the description".to_string(),
            ));
        }
        result.score = 100u8.saturating_sub((hits.len() * 15).min(90) as u8);
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let log = Self::journal(ctx).await;
        let hits = ai::match_patterns(&log);
        if hits.is_empty() {
            return Ok(result.with_message("no known error patterns in this boot's journal"));
        }

        let mut report = String::from("TuxForge log diagnostics\n========================\n\n");
        for (title, advice, line) in &hits {
            report.push_str(&format!("- {title}\n  advice: {advice}\n  line: {line}\n\n"));
        }

        if ctx.config.ai.enabled && !dry_run {
            let prompt = format!(
                "You are a Linux troubleshooting assistant. A user's kernel journal contains \
                 the errors below. Explain in at most 8 bullet points what is broken, in what \
                 order to fix it, and which commands to run. Be concise and concrete.\n\n{}",
                log.chars().take(6000).collect::<String>()
            );
            match ai::ask(&ctx.config.ai, &prompt).await {
                Ok(answer) => {
                    report.push_str("\nLLM analysis (");
                    report.push_str(&ctx.config.ai.model);
                    report.push_str(")\n--------------------\n");
                    report.push_str(&answer);
                    result
                        .messages
                        .push(format!("{} model answered", ctx.config.ai.model));
                }
                Err(err) => result
                    .messages
                    .push(format!("LLM unavailable: {err} (heuristics only)")),
            }
        } else if ctx.config.ai.enabled {
            result
                .messages
                .push("would ask the configured Ollama model".into());
        }

        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "diagnostics report", &[REPORT.to_string()])?;
        ctx.write_file_for(dry_run, self.meta.id, REPORT, &report)?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            REPORT,
            format!("{} patterns documented", hits.len()),
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(DiagnosticsModule::new())]
}
