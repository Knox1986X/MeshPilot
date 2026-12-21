//! TuxForge engine.
//!
//! This crate contains everything that is independent of the GUI: distribution
//! detection, the hardware inventory, the module registry, the backup store, the
//! scoring engine and the CLI-facing API. The Tauri application in `src-tauri/`
//! and the `tuxforge` CLI are thin front-ends on top of it.
//!
//! Layout note: the directory structure described in the design document as
//! `src-tauri/src/{core,modules,data,profiles}` lives here instead, as the crate
//! root of `tuxforge-core`. Keeping it GUI-independent is what makes the CLI and
//! the TUI usable on a headless server without GTK/WebKit installed.

pub mod backup;
pub mod config;
pub mod context;
pub mod data;
pub mod distro;
pub mod engine;
pub mod error;
pub mod executor;
pub mod hardware;
pub mod i18n;
pub mod logging;
pub mod modules;
pub mod package_manager;
pub mod profile;
pub mod scoring;
pub mod system;
pub mod testing;
pub mod util;

pub use context::SystemContext;
pub use error::{Error, Result};
pub use i18n::{I18n, Locale};

/// Version string, taken from the crate metadata.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// If `TUXFORGE_ROOT` is set, every path is resolved relative to it. This is how
/// the integration tests exercise destructive code paths without root and
/// without touching the host system.
pub const ROOT_ENV: &str = "TUXFORGE_ROOT";

/// Log file used by the CLI, the GUI and the systemd units.
pub const LOG_FILE: &str = "/var/log/tuxforge.log";

/// State directory (backups, benchmark history, snapshots).
pub const STATE_DIR: &str = "/var/lib/tuxforge";
