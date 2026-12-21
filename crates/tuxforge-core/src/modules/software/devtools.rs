//! `devtools` — compilers, containers and editors.

use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn toolchain() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "devtools",
            "Developer toolchain",
            "Build tools, Python, Node.js, Rust, Docker, Compose and Neovim.",
            Category::Software,
            RiskLevel::Low,
        )
        .explain(
            "This is the 'I just installed Linux and need to work' set. Every entry is \
             mapped to the right package name for your distribution.",
        ),
        &[
            "build_tools",
            "git",
            "python",
            "nodejs",
            "rust",
            "docker",
            "docker_compose",
            "neovim",
            "tmux",
            "ripgrep",
        ],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(toolchain())]
}
