//! Safe command execution.
//!
//! Rules that the whole engine relies on:
//!
//! * commands are built as `program` + `args` (never a shell string), so nothing
//!   can be word-split or injected;
//! * every command has a timeout, output is captured and logged;
//! * in dry-run mode nothing is executed, the runner returns a synthetic result
//!   that still records what *would* have run.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::process::Command as TokioCommand;

use crate::{Error, Result};

/// Default timeout for a single external command.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);

/// Description of a command to execute.
#[derive(Debug, Clone)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
    pub sudo: bool,
    pub description: String,
    pub timeout: Duration,
    pub stdin: Option<String>,
    pub env: Vec<(String, String)>,
}

impl Command {
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            sudo: false,
            description: String::new(),
            timeout: DEFAULT_TIMEOUT,
            stdin: None,
            env: Vec::new(),
        }
    }

    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    pub fn sudo(mut self, sudo: bool) -> Self {
        self.sudo = sudo;
        self
    }

    pub fn describe(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn timeout_secs(mut self, seconds: u64) -> Self {
        self.timeout = Duration::from_secs(seconds);
        self
    }

    pub fn stdin(mut self, input: impl Into<String>) -> Self {
        self.stdin = Some(input.into());
        self
    }

    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Human readable representation, used in dry-run output and logs.
    pub fn display(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.sudo {
            parts.push("sudo".into());
        }
        parts.push(self.program.clone());
        for arg in &self.args {
            if arg.contains(' ') {
                parts.push(format!("'{arg}'"));
            } else {
                parts.push(arg.clone());
            }
        }
        parts.join(" ")
    }

    pub fn description_or_display(&self) -> String {
        if self.description.is_empty() {
            self.display()
        } else {
            self.description.clone()
        }
    }
}

/// Captured result of a command.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommandOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
    /// True when the command was not executed because of dry-run mode.
    pub dry_run: bool,
    pub command: String,
}

impl CommandOutput {
    pub fn success(&self) -> bool {
        self.status == 0
    }

    pub fn succeeded(stdout: impl Into<String>) -> Self {
        Self {
            status: 0,
            stdout: stdout.into(),
            ..Default::default()
        }
    }

    pub fn failed(status: i32, stderr: impl Into<String>) -> Self {
        Self {
            status,
            stderr: stderr.into(),
            ..Default::default()
        }
    }
}

/// Abstraction over "run this command", so tests never touch the host.
#[async_trait]
pub trait Executor: Send + Sync + 'static {
    async fn run(&self, command: Command) -> Result<CommandOutput>;
    fn dry_run(&self) -> bool;
    fn program_exists(&self, program: &str) -> bool;

    /// Run and turn a non-zero exit code into an [`Error::Command`].
    async fn run_checked(&self, command: Command) -> Result<CommandOutput> {
        let display = command.display();
        let program = command.program.clone();
        let output = self.run(command).await?;
        if output.success() {
            Ok(output)
        } else {
            Err(Error::Command {
                program,
                status: output.status,
                stderr: if output.stderr.trim().is_empty() {
                    display
                } else {
                    output.stderr.trim().to_string()
                },
            })
        }
    }

    /// Convenience helper: does `program` respond to `--version`?
    async fn version_of(&self, program: &str) -> Result<String> {
        if !self.program_exists(program) {
            return Err(Error::MissingProgram(program.into()));
        }
        let output = self
            .run(
                Command::new(program)
                    .arg("--version")
                    .describe(format!("{program} --version"))
                    .timeout_secs(15),
            )
            .await?;
        Ok(output.stdout.lines().next().unwrap_or_default().trim().to_string())
    }
}

/// Executes commands on the host with `tokio::process`.
#[derive(Debug, Clone, Default)]
pub struct RealExecutor {
    dry_run: bool,
    /// When true `sudo` gets `-n` (fail instead of prompting — used by the GUI).
    noninteractive_sudo: bool,
}

impl RealExecutor {
    pub fn new(dry_run: bool) -> Self {
        Self {
            dry_run,
            noninteractive_sudo: std::env::var("TUXFORGE_SUDO_NONINTERACTIVE")
                .map(|value| value == "1")
                .unwrap_or(false),
        }
    }

    pub fn with_noninteractive_sudo(mut self, noninteractive: bool) -> Self {
        self.noninteractive_sudo = noninteractive;
        self
    }

    fn needs_sudo(&self, command: &Command) -> bool {
        command.sudo && nix::unistd::geteuid().as_raw() != 0
    }
}

#[async_trait]
impl Executor for RealExecutor {
    async fn run(&self, command: Command) -> Result<CommandOutput> {
        // Named `rendered`, not `display`: inside `tracing!` the identifier
        // `display` resolves to `tracing::field::display`, not the local.
        let rendered = command.display();

        if self.dry_run {
            tracing::info!(target: "tuxforge::executor", "dry-run: {}", rendered);
            return Ok(CommandOutput {
                status: 0,
                stdout: format!("[dry-run] {rendered}"),
                dry_run: true,
                command: rendered,
                ..Default::default()
            });
        }

        let use_sudo = self.needs_sudo(&command);
        let mut process = if use_sudo {
            let mut process = TokioCommand::new("sudo");
            if self.noninteractive_sudo {
                process.arg("-n");
            }
            process.arg(&command.program);
            process
        } else {
            TokioCommand::new(&command.program)
        };

        process
            .args(&command.args)
            .stdin(if command.stdin.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        for (key, value) in &command.env {
            process.env(key, value);
        }
        process.env("LC_ALL", "C");

        tracing::debug!(target: "tuxforge::executor", "run: {}", rendered);

        let mut child = process.spawn().map_err(|source| {
            if source.kind() == std::io::ErrorKind::NotFound {
                Error::MissingProgram(command.program.clone())
            } else {
                Error::io(command.program.clone(), source)
            }
        })?;

        if let Some(input) = &command.stdin {
            if let Some(mut stdin) = child.stdin.take() {
                stdin
                    .write_all(input.as_bytes())
                    .await
                    .map_err(|e| Error::io("stdin", e))?;
            }
        }

        let output = match tokio::time::timeout(command.timeout, child.wait_with_output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(source)) => return Err(Error::io(command.program.clone(), source)),
            Err(_) => {
                return Err(Error::Command {
                    program: command.program.clone(),
                    status: -1,
                    stderr: format!(
                        "timed out after {}s: {}",
                        command.timeout.as_secs(),
                        rendered
                    ),
                })
            }
        };

        let result = CommandOutput {
            status: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            dry_run: false,
            command: rendered,
        };
        if !result.success() {
            tracing::warn!(
                target: "tuxforge::executor",
                "{} failed ({}): {}",
                result.command,
                result.status,
                result.stderr.trim()
            );
        }
        Ok(result)
    }

    fn dry_run(&self) -> bool {
        self.dry_run
    }

    fn program_exists(&self, program: &str) -> bool {
        crate::util::program_exists(program)
    }
}

/// Executor used by tests: records every command and replays canned output.
#[derive(Default)]
pub struct MockExecutor {
    dry_run: bool,
    commands: Arc<Mutex<Vec<Command>>>,
    responses: Arc<Mutex<HashMap<String, CommandOutput>>>,
    programs: Arc<Mutex<Vec<String>>>,
}

impl MockExecutor {
    pub fn new(dry_run: bool) -> Self {
        Self {
            dry_run,
            ..Default::default()
        }
    }

    /// Pretend that these programs are installed.
    pub fn with_programs(self, programs: &[&str]) -> Self {
        self.programs
            .lock()
            .expect("mock lock")
            .extend(programs.iter().map(|p| p.to_string()));
        self
    }

    /// Script the output for a program (matched on `program`).
    pub fn with_response(self, program: &str, output: CommandOutput) -> Self {
        self.responses
            .lock()
            .expect("mock lock")
            .insert(program.to_string(), output);
        self
    }

    pub fn executed(&self) -> Vec<String> {
        self.commands
            .lock()
            .expect("mock lock")
            .iter()
            .map(|command| command.display())
            .collect()
    }

    pub fn executed_count(&self) -> usize {
        self.commands.lock().expect("mock lock").len()
    }
}

#[async_trait]
impl Executor for MockExecutor {
    async fn run(&self, command: Command) -> Result<CommandOutput> {
        let display = command.display();
        self.commands.lock().expect("mock lock").push(command.clone());
        if self.dry_run {
            return Ok(CommandOutput {
                stdout: format!("[dry-run] {display}"),
                dry_run: true,
                command: display,
                ..Default::default()
            });
        }
        let scripted = self
            .responses
            .lock()
            .expect("mock lock")
            .get(&command.program)
            .cloned();
        Ok(scripted.unwrap_or(CommandOutput {
            status: 0,
            command: display,
            ..Default::default()
        }))
    }

    fn dry_run(&self) -> bool {
        self.dry_run
    }

    fn program_exists(&self, program: &str) -> bool {
        self.programs
            .lock()
            .expect("mock lock")
            .iter()
            .any(|known| known == program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_includes_sudo_and_quotes_spaces() {
        let command = Command::new("sysctl")
            .arg("-w")
            .arg("vm.swappiness=10")
            .sudo(true);
        assert_eq!(command.display(), "sudo sysctl -w vm.swappiness=10");

        let quoted = Command::new("sh").arg("-c").arg("echo hello world");
        assert!(quoted.display().contains("'echo hello world'"));
    }

    #[tokio::test]
    async fn dry_run_executor_executes_nothing() {
        let executor = RealExecutor::new(true);
        let output = executor
            .run(Command::new("false").describe("should not run"))
            .await
            .unwrap();
        assert!(output.dry_run);
        assert!(output.success());
        assert!(output.stdout.contains("[dry-run]"));
    }

    #[tokio::test]
    async fn mock_executor_records_and_replays() {
        let executor = MockExecutor::new(false)
            .with_programs(&["systemctl"])
            .with_response("systemctl", CommandOutput::failed(3, "inactive"));
        let output = executor
            .run(Command::new("systemctl").arg("is-active").arg("tlp"))
            .await
            .unwrap();
        assert_eq!(output.status, 3);
        assert!(executor.program_exists("systemctl"));
        assert!(!executor.program_exists("apt"));
        assert_eq!(executor.executed(), vec!["systemctl is-active tlp"]);
    }

    #[tokio::test]
    async fn checked_run_maps_failures_to_errors() {
        let executor = MockExecutor::new(false)
            .with_response("apt-get", CommandOutput::failed(100, "E: broken"));
        let err = executor
            .run_checked(Command::new("apt-get").arg("install").arg("-y").arg("foo"))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Command { status: 100, .. }));
    }
}
