//! Command line definitions.
//!
//! The CLI is the primary interface on servers, in containers and over SSH; the
//! GUI calls the same engine. `tuxforge --help` is generated from these structs.

use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum OutputFormat {
    /// Human readable (default).
    Text,
    Json,
}

#[derive(Debug, Parser)]
#[command(
    name = "tuxforge",
    version,
    about = "TuxForge — universal Linux optimizer",
    long_about = "TuxForge detects your distribution, hardware and desktop, then proposes \
                  and applies safe, reversible optimizations.\n\n\
                  Every change is backed up first and can be rolled back with \
                  `tuxforge rollback`.",
    after_help = "EXAMPLES:\n  \
        sudo tuxforge scan\n  \
        sudo tuxforge apply --profile gaming --dry-run\n  \
        sudo tuxforge apply --profile laptop --yes\n  \
        sudo tuxforge drivers --install-recommended\n  \
        sudo tuxforge benchmark --save\n  \
        sudo tuxforge rollback --last\n  \
        tuxforge export myprofile.yaml\n  \
        tuxforge --remote user@server1,user@server2 --profile server"
)]
pub struct Cli {
    /// Force the CLI even when a graphical session is available.
    #[arg(long, global = true)]
    pub cli: bool,

    /// Launch the terminal UI (ratatui).
    #[arg(long, global = true)]
    pub tui: bool,

    /// Machine readable output.
    #[arg(long, global = true, value_enum, default_value = "text")]
    pub format: OutputFormat,

    /// Interface language (en, ru). Defaults to $LANG.
    #[arg(long, global = true)]
    pub lang: Option<String>,

    /// Show what would happen without changing anything.
    #[arg(long, global = true)]
    pub dry_run: bool,

    /// Explain every change in human language.
    #[arg(long, global = true)]
    pub explain: bool,

    /// Only warnings and errors.
    #[arg(long, global = true)]
    pub quiet: bool,

    /// Debug logging.
    #[arg(long, global = true)]
    pub verbose: bool,

    /// Alternate configuration file.
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// Profile to apply (also accepted before the subcommand).
    #[arg(long, global = true, value_name = "NAME")]
    pub profile: Option<String>,

    /// Run the same command on remote hosts over SSH (comma separated).
    #[arg(long, global = true, value_name = "USER@HOST,...")]
    pub remote: Option<String>,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Scan the system and print the score with findings.
    Scan {
        /// Limit the scan to specific module ids.
        #[arg(long = "module", value_name = "ID")]
        module: Vec<String>,

        /// Skip the score breakdown, only print findings.
        #[arg(long)]
        findings_only: bool,
    },

    /// Apply a profile, a list of modules, or everything.
    Apply {
        /// Built-in or file based profile (desktop, laptop, gaming, server, …).
        #[arg(long, value_name = "NAME")]
        profile: Option<String>,

        /// Apply specific modules (repeatable).
        #[arg(long = "module", value_name = "ID")]
        module: Vec<String>,

        /// Apply every module that supports this system.
        #[arg(long)]
        all: bool,

        /// Do not ask for confirmation.
        #[arg(long, short = 'y')]
        yes: bool,
    },

    /// Restore a backup.
    Rollback {
        /// Restore the most recent backup.
        #[arg(long)]
        last: bool,

        /// Restore the last backup of a module.
        #[arg(long, value_name = "ID")]
        module: Option<String>,

        /// Restore a specific backup id.
        #[arg(long, value_name = "ID")]
        id: Option<String>,

        /// Only list available backups.
        #[arg(long)]
        list: bool,
    },

    /// Inspect devices and their drivers.
    Drivers {
        /// Scan devices (default when no other flag is given).
        #[arg(long)]
        scan: bool,

        /// Install the recommended driver for every suboptimal/missing device.
        #[arg(long)]
        install_recommended: bool,

        /// Only show devices that need attention.
        #[arg(long)]
        problems: bool,
    },

    /// Run benchmarks (CPU, memory, disk, boot, power).
    Benchmark {
        /// Label the run as "before".
        #[arg(long)]
        before: bool,

        /// Label the run as "after" and compare with the previous run.
        #[arg(long)]
        after: bool,

        /// Include boot time and app launch measurements.
        #[arg(long)]
        full: bool,
    },

    /// Reclaim disk space (package cache, journal, thumbnails).
    Clean {
        /// Journal retention in days.
        #[arg(long, default_value_t = 14)]
        journal_days: u32,
    },

    /// Write a portable profile with the machine's packages and hardware.
    Export {
        /// Destination file (YAML).
        file: PathBuf,
    },

    /// Import a profile exported on another machine.
    Import {
        /// Source file (YAML).
        file: PathBuf,
    },

    /// Print distribution, hardware and score information.
    Info,

    /// List every module with its category and risk level.
    Modules {
        /// Filter by category id.
        #[arg(long)]
        category: Option<String>,
    },

    /// Diagnose common problems (journal, drivers, services).
    Doctor,

    /// Show or edit the configuration file.
    Config {
        /// Print the effective configuration as YAML.
        #[arg(long)]
        show: bool,

        /// Write the current defaults to ~/.config/tuxforge/config.yaml.
        #[arg(long)]
        write_defaults: bool,
    },

    /// Create a named restore point or list existing ones.
    Snapshot {
        #[command(subcommand)]
        action: SnapshotAction,
    },

    /// Manage the backup store.
    Backups {
        /// Delete all but the newest N backups.
        #[arg(long)]
        prune: bool,
    },

    /// Launch the terminal UI (same as --tui).
    Tui,
}

#[derive(Debug, Subcommand)]
pub enum SnapshotAction {
    /// Create a snapshot from the current backups.
    Create {
        #[arg(default_value = "manual")]
        name: String,
    },
    /// List snapshots.
    List,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_the_documented_examples() {
        let cli = Cli::try_parse_from(["tuxforge", "scan"]).unwrap();
        assert!(matches!(cli.command, Some(Commands::Scan { .. })));

        let cli = Cli::try_parse_from([
            "tuxforge",
            "apply",
            "--profile",
            "gaming",
            "--dry-run",
            "--yes",
        ])
        .unwrap();
        assert!(cli.dry_run);
        match cli.command {
            Some(Commands::Apply { profile, yes, .. }) => {
                assert_eq!(profile.as_deref(), Some("gaming"));
                assert!(yes);
            }
            other => panic!("unexpected command {other:?}"),
        }
    }

    #[test]
    fn modules_are_repeatable() {
        let cli = Cli::try_parse_from([
            "tuxforge",
            "apply",
            "--module",
            "kernel",
            "--module",
            "zram",
        ])
        .unwrap();
        match cli.command {
            Some(Commands::Apply { module, .. }) => {
                assert_eq!(module, vec!["kernel".to_string(), "zram".to_string()])
            }
            other => panic!("unexpected command {other:?}"),
        }
    }

    #[test]
    fn json_format_is_global() {
        let cli = Cli::try_parse_from(["tuxforge", "info", "--format", "json"]).unwrap();
        assert!(matches!(cli.format, OutputFormat::Json));
    }

    #[test]
    fn remote_flag_is_accepted() {
        let cli = Cli::try_parse_from([
            "tuxforge",
            "--remote",
            "user@a,user@b",
            "--profile",
            "server",
            "apply",
        ])
        .unwrap();
        assert_eq!(cli.remote.as_deref(), Some("user@a,user@b"));
        assert_eq!(cli.profile.as_deref(), Some("server"));
    }
}
