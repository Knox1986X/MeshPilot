//! `gaming` — GameMode, MangoHud, Steam and Proton helpers.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const ENV_CONF: &str = "/etc/environment.d/90-tuxforge-gaming.conf";

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "gaming",
            "Gaming stack",
            "GameMode (CPU governor switching per game), MangoHud (FPS overlay) and \
             Steam.",
            Category::Gaming,
            RiskLevel::Low,
        )
        .explain(
            "GameMode switches the governor to performance and adjusts the scheduler \
             while a game runs, then restores everything afterwards. MangoHud gives \
             you frame times; Steam ships the Proton compatibility layer.",
        ),
        &["gamemode", "mangohud", "steam"],
    )
}

pub fn render_env(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("gaming_env", "Gaming environment (TuxForge)") +
        "# Enable the MangoHud overlay for all Vulkan/OpenGL games.\n\
         MANGOHUD=1\n\
         # Reduce stutter from shader compilation.\n\
         DXVK_ASYNC=1\n\
         # Let GameMode manage the CPU governor.\n\
         # gamemoderun %command%   ← prefix a Steam launch option with this\n"
}

pub fn env() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "gaming_env",
            "Gaming environment",
            "Sets MANGOHUD and DXVK variables for all user sessions via \
             environment.d.",
            Category::Gaming,
            RiskLevel::Low,
        )
        .explain(
            "environment.d variables are read at the next login and live in a single managed file, so removing it undoes the change without touching running sessions.",
        ),
        ENV_CONF,
        render_env,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(env())]
}
