//! Local LLM integration (the AI page). Off by default; every call is a no-op
//! when `ai.enabled` is false.

use serde::Serialize;
use tauri::State;

use tuxforge_core::modules::ai;

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct AiStatus {
    pub enabled: bool,
    pub reachable: bool,
    pub endpoint: String,
    pub model: String,
    pub patterns: usize,
}

#[tauri::command]
pub async fn ai_status(state: State<'_, AppState>) -> Result<AiStatus, String> {
    let ctx = state.context()?;
    Ok(AiStatus {
        enabled: ctx.config.ai.enabled,
        reachable: ai::probe_ollama(&ctx.config.ai).await,
        endpoint: ctx.config.ai.endpoint.clone(),
        model: ctx.config.ai.model.clone(),
        patterns: ai::KNOWN_PATTERNS.len(),
    })
}

#[tauri::command]
pub async fn ai_ask(state: State<'_, AppState>, prompt: String) -> Result<String, String> {
    let ctx = state.context()?;
    if prompt.trim().is_empty() {
        return Err("prompt is empty".into());
    }
    if prompt.len() > 8000 {
        return Err("prompt is too long (8000 characters max)".into());
    }
    ai::ask(&ctx.config.ai, prompt.trim())
        .await
        .map_err(|err| err.to_string())
}

#[derive(Debug, Clone, Serialize)]
pub struct JournalMatch {
    pub title: String,
    pub advice: String,
    pub line: String,
}

/// Deterministic log analysis — works without a model.
#[tauri::command]
pub async fn ai_report(state: State<'_, AppState>) -> Result<Vec<JournalMatch>, String> {
    let ctx = state.context()?;
    if !ctx.executor.program_exists("journalctl") {
        return Ok(Vec::new());
    }
    let output = ctx
        .executor
        .run(
            tuxforge_core::executor::Command::new("journalctl")
                .args(["-p", "err", "-b", "--no-pager", "-n", "200"])
                .describe("journalctl -p err -b"),
        )
        .await
        .map_err(|err| err.to_string())?;
    Ok(ai::match_patterns(&output.stdout)
        .into_iter()
        .map(|(title, advice, line)| JournalMatch { title, advice, line })
        .collect())
}
