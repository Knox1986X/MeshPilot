//! `shell` — zsh, Starship and modern CLI replacements.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const STARSHIP_DEFAULT: &str = "/etc/skel/.config/starship.toml";

pub fn tools() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "shell",
            "Modern shell tools",
            "zsh, Starship, fzf, bat, eza and ripgrep as system-wide defaults.",
            Category::Software,
            RiskLevel::Low,
        )
        .explain(
            "These six packages change the daily experience more than any kernel tweak: \
             fuzzy history, syntax-highlighted cat, a git-aware prompt and a faster find.",
        ),
        &["zsh", "starship", "fzf", "bat", "eza", "ripgrep"],
    )
}

pub fn starship(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("shell_config", "Starship prompt (TuxForge)")
        + "add_newline = false\n\
           format = \"$directory$git_branch$git_status$rust$nodejs$python$character\"\n\
           \n\
           [character]\nsuccess_symbol = \"[❯](bold cyan)\"\nerror_symbol = \"[❯](bold red)\"\n\
           \n\
           [directory]\ntruncation_length = 4\nstyle = \"bold cyan\"\n"
}

pub fn starship_config() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "shell_config",
            "Prompt",
            "A Starship prompt with a cyan accent that matches the TuxForge theme.",
            Category::Software,
            RiskLevel::Low,
        )
        .explain(
            "Starship is a standalone binary and the config is a managed preset; an existing starship.toml is backed up before it is replaced.",
        ),
        STARSHIP_DEFAULT,
        starship,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(tools()), Box::new(starship_config())]
}
