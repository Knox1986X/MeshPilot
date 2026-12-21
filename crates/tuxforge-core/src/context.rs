//! `SystemContext` — everything a module needs, injected.
//!
//! Modules never call `std::fs` on absolute paths nor spawn processes directly:
//! they go through the context, which carries the (possibly fake) root, the
//! executor, the package manager, the backup store and the config. That is what
//! makes the whole engine testable and dry-run safe.

use std::sync::Arc;

use crate::backup::{BackupRecord, BackupStore};
use crate::config::Config;
use crate::distro::Distro;
use crate::error::Result;
use crate::executor::{Command, CommandOutput, Executor, RealExecutor};
use crate::hardware::HardwareInfo;
use crate::i18n::{I18n, Locale, Msg};
use crate::package_manager::{self, PackageManager};
use crate::util::SystemPaths;

pub struct SystemContext {
    pub paths: SystemPaths,
    pub distro: Distro,
    pub hardware: HardwareInfo,
    pub executor: Arc<dyn Executor>,
    pub package_manager: Arc<dyn PackageManager>,
    pub backups: BackupStore,
    pub config: Config,
    pub i18n: I18n,
    /// Nothing is written and no command is executed when true.
    pub dry_run: bool,
    /// Adds explanations to findings and logs.
    pub explain: bool,
}

impl SystemContext {
    /// Detect everything from the live system (or from `TUXFORGE_ROOT`).
    pub fn detect(config: Config, dry_run: bool, explain: bool) -> Result<Self> {
        let executor = Arc::new(
            RealExecutor::new(dry_run).with_noninteractive_sudo(
                std::env::var("TUXFORGE_SUDO_NONINTERACTIVE").as_deref() == Ok("1"),
            ),
        );
        Self::with_executor(config, dry_run, explain, executor)
    }

    /// Build a context around a custom executor — used by tests and by the GUI
    /// (which needs non-interactive sudo).
    pub fn with_executor(
        config: Config,
        dry_run: bool,
        explain: bool,
        executor: Arc<dyn Executor>,
    ) -> Result<Self> {
        let paths = SystemPaths::detect();
        let distro = Distro::detect(&paths);
        let hardware = HardwareInfo::detect(&paths);
        let package_manager =
            package_manager::detect(distro.base, executor.clone(), &paths);
        let backups = BackupStore::from_paths(&paths, dry_run);
        let locale = config.language.unwrap_or_else(|| I18n::detect().locale());
        let i18n = I18n::new(locale);

        Ok(SystemContext {
            paths,
            distro,
            hardware,
            executor,
            package_manager,
            backups,
            config,
            i18n,
            dry_run,
            explain,
        })
    }

    /// Override the detected hardware/distro (integration tests).
    pub fn with_system(mut self, distro: Distro, hardware: HardwareInfo) -> Self {
        self.distro = distro;
        self.hardware = hardware;
        self
    }

    pub fn locale(&self) -> Locale {
        self.i18n.locale()
    }

    pub fn t(&self, message: Msg) -> &'static str {
        self.i18n.t(message)
    }

    pub fn is_root(&self) -> bool {
        nix::unistd::geteuid().as_raw() == 0
    }

    /// Root is required unless we are only previewing.
    pub fn require_root(&self) -> Result<()> {
        if self.is_root() || self.dry_run {
            Ok(())
        } else {
            Err(crate::Error::Permission("root privileges".into()))
        }
    }

    /// Snapshot the files a module is about to modify. Returns the backup id.
    /*
     * A module calls this once, with every path it may touch, *before* writing
     * anything. In dry-run mode a manifest is still built in memory so the UI can
     * show what would be restored.
     */
    pub fn snapshot(
        &self,
        module_id: &str,
        description: &str,
        paths: &[String],
    ) -> Result<Option<String>> {
        self.snapshot_for(self.dry_run, module_id, description, paths)
    }

    /// Same as [`SystemContext::snapshot`], but the caller decides whether this
    /// is a dry run (the `apply(dry_run)` argument wins over the context flag).
    pub fn snapshot_for(
        &self,
        dry_run: bool,
        module_id: &str,
        description: &str,
        paths: &[String],
    ) -> Result<Option<String>> {
        let store = if dry_run || self.dry_run {
            crate::backup::BackupStore::new(self.backups.root(), true)
        } else {
            self.backups.clone()
        };
        let record: BackupRecord = store.create(module_id, description, &self.paths, paths)?;
        Ok(Some(record.id))
    }

    /// Write a managed configuration file. Honours dry-run mode.
    pub fn write_file(&self, module_id: &str, path: &str, contents: &str) -> Result<()> {
        self.write_file_for(self.dry_run, module_id, path, contents)
    }

    /// Same as [`SystemContext::write_file`] with an explicit dry-run override.
    pub fn write_file_for(
        &self,
        dry_run: bool,
        module_id: &str,
        path: &str,
        contents: &str,
    ) -> Result<()> {
        if dry_run || self.dry_run {
            tracing::info!(
                target: "tuxforge::apply",
                "[{}] would write {} ({} bytes)",
                module_id,
                path,
                contents.len()
            );
            return Ok(());
        }
        self.paths.write(path, contents)?;
        tracing::info!(target: "tuxforge::apply", "[{module_id}] wrote {path}");
        Ok(())
    }

    /// Run a command through the executor, logging it under the module id.
    pub async fn run(&self, module_id: &str, command: Command) -> Result<CommandOutput> {
        tracing::info!(
            target: "tuxforge::apply",
            "[{module_id}] {}",
            command.display()
        );
        self.executor.run(command).await
    }

    /// Run a command and treat a non-zero exit code as an error.
    pub async fn run_checked(&self, module_id: &str, command: Command) -> Result<CommandOutput> {
        let display = command.display();
        let output = self.run(module_id, command).await?;
        if output.success() {
            Ok(output)
        } else {
            Err(crate::Error::Command {
                program: display,
                status: output.status,
                stderr: output.stderr.trim().to_string(),
            })
        }
    }

    /// Explain a decision (`--explain` mode) and always log it at debug level.
    pub fn explain(&self, module_id: &str, text: &str) {
        if self.explain {
            tracing::info!(target: "tuxforge::explain", "[{module_id}] {text}");
        } else {
            tracing::debug!(target: "tuxforge::explain", "[{module_id}] {text}");
        }
    }

    /// Package names for a logical key, for display purposes.
    pub fn packages(&self, key: &str) -> Vec<String> {
        self.package_manager.resolve(key)
    }

    /// `true` when a systemd unit is enabled — used by several modules and by the
    /// services page.
    pub async fn unit_enabled(&self, unit: &str) -> Result<bool> {
        if !self.executor.program_exists("systemctl") {
            return Ok(false);
        }
        let output = self
            .executor
            .run(
                Command::new("systemctl")
                    .arg("is-enabled")
                    .arg(unit)
                    .describe(format!("systemctl is-enabled {unit}"))
                    .timeout_secs(15),
            )
            .await?;
        Ok(output.success() && output.stdout.trim() == "enabled")
    }

    /// `true` when a systemd unit is currently active.
    pub async fn unit_active(&self, unit: &str) -> Result<bool> {
        if !self.executor.program_exists("systemctl") {
            return Ok(false);
        }
        let output = self
            .executor
            .run(
                Command::new("systemctl")
                    .arg("is-active")
                    .arg(unit)
                    .describe(format!("systemctl is-active {unit}"))
                    .timeout_secs(15),
            )
            .await?;
        Ok(output.success() && output.stdout.trim() == "active")
    }

    /// Convenience wrapper with a consistent description.
    pub fn systemctl(&self, verb: &str, unit: &str) -> Command {
        Command::new("systemctl")
            .arg(verb)
            .arg(unit)
            .sudo(true)
            .describe(format!("systemctl {verb} {unit}"))
    }
}
