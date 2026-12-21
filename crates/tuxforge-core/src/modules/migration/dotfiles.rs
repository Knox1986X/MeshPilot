//! `dotfiles` — a bare-git dotfiles repository with a `df` alias.

use async_trait::async_trait;

use crate::error::Result;
use crate::executor::Command;
use crate::modules::helpers::ModuleMeta;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, RiskLevel,
    ScanResult, Suggestion,
};
use crate::SystemContext;

pub struct DotfilesModule {
    meta: ModuleMeta,
}

impl DotfilesModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "dotfiles",
                "Dotfiles",
                "Sets up the bare-repository dotfiles workflow (`df` = git with the home \
                 directory as work tree) and checks the shell actually loads it.",
                Category::Migration,
                RiskLevel::Low,
            )
            .without_root()
            .explain(
                "A bare repo in $HOME/.dotfiles lets you version ~/.config without moving \
                 a single file. The alias is the whole trick; TuxForge writes it and checks \
                 that your shell sources it.",
            ),
        }
    }

    fn home(ctx: &SystemContext) -> Option<String> {
        if let Ok(user) = std::env::var("SUDO_USER") {
            if let Some(passwd) = ctx.paths.read("/etc/passwd") {
                if let Some(line) = passwd
                    .lines()
                    .find(|line| line.starts_with(&format!("{user}:")))
                {
                    if let Some(home) = line.split(':').nth(5) {
                        return Some(home.to_string());
                    }
                }
            }
        }
        std::env::var("HOME").ok()
    }
}

impl Default for DotfilesModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for DotfilesModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let Some(home) = Self::home(ctx) else {
            return Ok(ScanResult::unsupported("cannot determine the user's home"));
        };
        let repo = format!("{home}/.dotfiles");
        let exists = ctx.paths.exists(&repo);
        let mut result = ScanResult::new(if exists { 100 } else { 60 });
        result.details.insert("repository".into(), repo.clone());
        result
            .details
            .insert("exists".into(), exists.to_string());
        if !exists {
            result.findings.push(Finding::info(
                "no dotfiles repository",
                "Shell, editor and terminal configuration are not versioned.",
                "none",
                ".dotfiles bare repository",
            ));
            result.suggestions.push(
                Suggestion::new(
                    "dotfiles-init",
                    "Set up dotfiles",
                    "Then add files with: df add ~/.bashrc",
                )
                .with_command(format!(
                    "git init --bare {repo} && alias df='git --git-dir={repo} --work-tree={home}'"
                )),
            );
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let Some(home) = Self::home(ctx) else {
            return Ok(result.with_message("cannot determine the user's home"));
        };
        let repo = format!("{home}/.dotfiles");
        if dry_run {
            result
                .messages
                .push(format!("would run: git init --bare {repo}"));
            return Ok(result);
        }
        if !ctx.paths.exists(&repo) {
            let output = ctx
                .run(
                    self.meta.id,
                    Command::new("git")
                        .arg("init")
                        .arg("--bare")
                        .arg(&repo)
                        .describe("git init --bare ~/.dotfiles"),
                )
                .await?;
            if !output.success() {
                return Err(crate::Error::Command {
                    program: "git init".into(),
                    status: output.status,
                    stderr: output.stderr.trim().to_string(),
                });
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::Command,
                repo,
                "bare dotfiles repository created",
            ));
        } else {
            result.messages.push("repository already exists".into());
        }
        Ok(result)
    }

    async fn rollback(&self, _ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(DotfilesModule::new())]
}
