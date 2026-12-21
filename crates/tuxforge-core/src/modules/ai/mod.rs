//! AI-assisted diagnostics.
//!
//! Everything here degrades gracefully: without Ollama the modules still run their
//! deterministic heuristics and simply say so. Nothing is ever sent anywhere
//! without `ai.enabled = true` in the config.

pub mod advisor;
pub mod anomaly;
pub mod diagnostics;
pub mod troubleshooter;

use serde::{Deserialize, Serialize};

use crate::config::AiConfig;
use crate::error::Result;

/// Minimal Ollama client (`POST /api/generate`, non-streaming).
pub async fn ask(ai: &AiConfig, prompt: &str) -> Result<String> {
    #[derive(Serialize)]
    struct Request<'a> {
        model: &'a str,
        prompt: &'a str,
        stream: bool,
        options: Options,
    }

    #[derive(Serialize)]
    struct Options {
        temperature: f32,
        num_predict: u32,
    }

    #[derive(Deserialize)]
    struct Response {
        response: String,
    }

    if !ai.enabled {
        return Err(crate::Error::Config(
            "AI diagnostics are disabled (set `ai.enabled: true` in the config)".into(),
        ));
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(ai.timeout_secs))
        .build()
        .map_err(|err| crate::Error::Network(err.to_string()))?;
    let url = format!("{}/api/generate", ai.endpoint.trim_end_matches('/'));
    let response = client
        .post(&url)
        .json(&Request {
            model: &ai.model,
            prompt,
            stream: false,
            options: Options {
                temperature: 0.2,
                num_predict: 600,
            },
        })
        .send()
        .await
        .map_err(|err| crate::Error::Network(format!("{url}: {err}")))?;

    if !response.status().is_success() {
        return Err(crate::Error::Network(format!(
            "{url} returned HTTP {}",
            response.status()
        )));
    }
    let parsed: Response = response
        .json()
        .await
        .map_err(|err| crate::Error::Network(err.to_string()))?;
    Ok(parsed.response)
}

/// Is a local Ollama reachable?
pub async fn probe_ollama(ai: &AiConfig) -> bool {
    if !ai.enabled {
        return false;
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
    else {
        return false;
    };
    let url = format!("{}/api/tags", ai.endpoint.trim_end_matches('/'));
    client
        .get(url)
        .send()
        .await
        .map(|response| response.status().is_success())
        .unwrap_or(false)
}

/// Known kernel log patterns and what they usually mean.
pub const KNOWN_PATTERNS: &[(&str, &str, &str)] = &[
    (
        "AER:",
        "PCIe bus errors",
        "A failing cable, dock or card. Check `lspci -vv` and reseat the device.",
    ),
    (
        "nouveau",
        "NVIDIA card on the open-source driver",
        "Expected with nouveau; install the proprietary driver for CUDA/gaming.",
    ),
    (
        "amdgpu: ring gfx timeout",
        "AMD GPU hang",
        "Usually a Mesa or firmware bug — update Mesa and linux-firmware first.",
    ),
    (
        "iwlwifi",
        "Intel Wi-Fi firmware problem",
        "Install firmware-iwlwifi/linux-firmware and reboot.",
    ),
    (
        "Out of memory",
        "The OOM killer fired",
        "A process was killed because RAM ran out. Enable zram or add swap.",
    ),
    (
        "I/O error",
        "Disk I/O error",
        "Check the SMART status of that disk — this is often the first sign of failure.",
    ),
    (
        "Bluetooth: hci0: Failed",
        "Bluetooth controller did not start",
        "Missing firmware or a soft rfkill block.",
    ),
    (
        "failed to load module",
        "A kernel module is missing",
        "Usually a DKMS module that did not rebuild after a kernel update.",
    ),
];

/// Match journal lines against [`KNOWN_PATTERNS`].
pub fn match_patterns(log: &str) -> Vec<(String, String, String)> {
    let mut hits = Vec::new();
    for (needle, title, advice) in KNOWN_PATTERNS {
        if let Some(line) = log.lines().find(|line| line.contains(needle)) {
            hits.push((
                (*title).to_string(),
                (*advice).to_string(),
                line.trim().chars().take(200).collect(),
            ));
        }
    }
    hits
}

pub fn modules() -> Vec<Box<dyn crate::modules::traits::Module>> {
    let mut all: Vec<Box<dyn crate::modules::traits::Module>> = Vec::new();
    all.extend(diagnostics::modules());
    all.extend(anomaly::modules());
    all.extend(advisor::modules());
    all.extend(troubleshooter::modules());
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_realistic_journal_lines() {
        let log = "Dec 21 10:00:01 host kernel: iwlwifi 0000:00:14.3: Failed to load firmware\n\
                   Dec 21 10:00:05 host kernel: Out of memory: Killed process 4242 (firefox)\n\
                   Dec 21 10:00:09 host kernel: random irrelevant message\n";
        let hits = match_patterns(log);
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().any(|(title, _, _)| title.contains("Intel Wi-Fi")));
        assert!(hits.iter().any(|(title, _, _)| title.contains("OOM")));
    }

    #[tokio::test]
    async fn disabled_ai_never_calls_the_network() {
        let ai = AiConfig::default();
        let err = ask(&ai, "hello").await.unwrap_err();
        assert!(err.to_string().contains("disabled"));
        assert!(!probe_ollama(&ai).await);
    }
}
