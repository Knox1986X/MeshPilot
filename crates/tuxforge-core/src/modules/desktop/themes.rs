//! `themes` — opinionated look-and-feel presets.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const GTK_CONF: &str = "/etc/gtk-3.0/settings.ini";

/// Available presets (`minimal`, `macos`, `win11`, `cyberpunk`).
pub fn preset_names() -> &'static [&'static str] {
    &["minimal", "macos", "win11", "cyberpunk"]
}

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "themes",
            "Theme assets",
            "Papirus icons and Kvantum so KDE and GTK apps stop looking mismatched.",
            Category::Desktop,
            RiskLevel::Low,
        )
        .explain(
            "Papirus and Kvantum are asset packages only. The GTK and Qt presets apply to applications that follow the desktop theme, so nothing is patched inside an app.",
        ),
        &["papirus_icons", "kvantum"],
    )
}

pub fn gtk(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("themes", "GTK look (TuxForge) preset = minimal")
        + "[Settings]\ngtk-theme-name=Adwaita-dark\n\
           gtk-icon-theme-name=Papirus-Dark\n\
           gtk-font-name=Inter 10\n\
           gtk-application-prefer-dark-theme=1\n\
           gtk-enable-animations=0\n"
}

pub fn gtk_module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "theme_gtk",
            "GTK theme",
            "Adwaita-dark with Papirus icons and Inter at 10pt, animations off.",
            Category::Desktop,
            RiskLevel::Low,
        )
        .explain(
            "The 'minimal' preset: one dark theme everywhere, consistent icons and a UI \
             font that was designed for screens. No ricing, no surprises.",
        ),
        GTK_CONF,
        gtk,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(gtk_module())]
}
