//! `login_screen` — GDM / SDDM / LightDM tweaks.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const SDDM_CONF: &str = "/etc/sddm.conf.d/99-tuxforge.conf";

pub fn render(ctx: &crate::SystemContext) -> String {
    let session = match ctx.distro.desktop.as_deref() {
        Some("KDE") => "plasma",
        Some("GNOME") => "gnome",
        Some("XFCE") => "xfce",
        _ => "default",
    };
    crate::modules::helpers::managed_header("login_screen", "Display manager (TuxForge)")
        + &format!(
            "[General]\nNumlock=on\nHaltCommand=/usr/bin/systemctl poweroff\n\n\
             [Theme]\nCurrent=breeze\nCursorTheme=breeze_cursors\n\n\
             [Users]\nDefaultSession={session}\n"
        )
}

pub fn module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "login_screen",
            "Login screen",
            "Numlock on at the login screen and a sane default session (SDDM).",
            Category::Desktop,
            RiskLevel::Low,
        )
        .explain(
            "Nobody wants to press NumLock before typing a password. SDDM is the only \
             display manager with a stable config format TuxForge can manage safely; GDM \
             is configured through dconf and left alone.",
        ),
        SDDM_CONF,
        render,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
