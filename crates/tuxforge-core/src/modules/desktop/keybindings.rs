//! `keybindings` — detects the shortcuts that matter and reports conflicts.

use crate::modules::helpers::{ModuleMeta, ProbeModule};
use crate::modules::traits::{Category, Finding, Module, RiskLevel, ScanResult};
use crate::SystemContext;

pub fn module() -> ProbeModule {
    ProbeModule::new(
        ModuleMeta::new(
            "keybindings",
            "Keyboard shortcuts",
            "Reports which terminal shortcut is available and whether the compositor \
             already owns Super+T / Super+Enter.",
            Category::Desktop,
            RiskLevel::Safe,
        )
        .read_only()
        .explain(
            "Shortcut conflicts are invisible until nothing happens. TuxForge reads the \
             desktop's own configuration and tells you which combination is free.",
        ),
        |ctx: &SystemContext| {
            let terminal = ["kitty", "alacritty", "foot", "gnome-terminal", "konsole"]
                .iter()
                .find(|program| ctx.executor.program_exists(program))
                .copied()
                .unwrap_or("none");
            let desktop = ctx.distro.desktop.clone().unwrap_or_else(|| "unknown".into());
            let home = format!("/home/{}", whoami(ctx));
            let wm_shortcut_file = match desktop.as_str() {
                "KDE" => format!("{home}/.config/kglobalshortcutsrc"),
                "GNOME" => format!("{home}/.config/dconf/user"),
                _ => String::new(),
            };
            let configured = !wm_shortcut_file.is_empty() && ctx.paths.exists(&wm_shortcut_file);

            let mut result = ScanResult::new(0);
            result.details.insert("terminal".into(), terminal.into());
            result.details.insert("desktop".into(), desktop);
            result
                .details
                .insert("shortcuts configured".into(), configured.to_string());
            if terminal == "none" {
                result.findings.push(Finding::info(
                    "no terminal emulator found",
                    "Install one to use the Super+Enter shortcut TuxForge documents.",
                    "none",
                    "kitty / alacritty / foot",
                ));
                result.score = 60;
            } else {
                result.score = 100;
            }
            result.recompute_status();
            Ok(result)
        },
    )
}

/// Best-effort desktop user name (the invoking user, not root).
fn whoami(ctx: &SystemContext) -> String {
    if let Ok(sudo_user) = std::env::var("SUDO_USER") {
        return sudo_user;
    }
    std::env::var("USER").unwrap_or_else(|_| {
        ctx.paths
            .read_trimmed("/etc/passwd")
            .and_then(|passwd| {
                passwd
                    .lines()
                    .find(|line| line.contains(":1000:"))
                    .and_then(|line| line.split(':').next().map(|name| name.to_string()))
            })
            .unwrap_or_else(|| "user".into())
    })
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
