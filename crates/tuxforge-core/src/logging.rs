//! `tracing` initialisation: pretty terminal output plus `/var/log/tuxforge.log`.
//!
//! Every action the engine performs is logged. When the log file is not writable
//! (no root yet, or a container), TuxForge silently falls back to stderr only
//! instead of failing to start.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};

use tracing_subscriber::filter::EnvFilter;
use tracing_subscriber::fmt;

use crate::util::SystemPaths;
use crate::LOG_FILE;

static INIT: Once = Once::new();

struct FileSink(Arc<Mutex<std::fs::File>>);

impl Write for FileSink {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self.0.lock() {
            Ok(mut file) => file.write(buf),
            Err(_) => Ok(buf.len()),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self.0.lock() {
            Ok(mut file) => file.flush(),
            Err(_) => Ok(()),
        }
    }
}

/// Resolve the log file path, honouring the fixture root.
pub fn log_path(paths: &SystemPaths) -> PathBuf {
    paths.resolve(LOG_FILE)
}

/// Initialise logging. Safe to call more than once — subsequent calls are no-ops.
///
/// * `verbose` — `debug` level for everything.
/// * `quiet` — warnings and errors only.
/// * `with_file` — also write to the log file (CLI yes, GUI no: the GUI streams
///   logs through events instead).
pub fn init(verbose: bool, quiet: bool, with_file: bool) -> Option<PathBuf> {
    let level = if verbose {
        "debug"
    } else if quiet {
        "warn"
    } else {
        "info"
    };
    let filter = EnvFilter::try_from_env("TUXFORGE_LOG")
        .unwrap_or_else(|_| EnvFilter::new(format!("tuxforge={level},{level}")));

    let mut file_path = None;
    let mut installed = false;

    INIT.call_once(|| {
        if with_file {
            let path = log_path(&SystemPaths::detect());
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let sink: Arc<Mutex<std::fs::File>> = Arc::new(Mutex::new(file));
                let writer = {
                    let sink = sink.clone();
                    move || FileSink(sink.clone())
                };
                let subscriber = fmt()
                    .with_env_filter(filter.clone())
                    .with_writer(writer)
                    .with_ansi(false)
                    .with_target(true);
                let _ = tracing::subscriber::set_global_default(subscriber.finish());
                file_path = Some(path);
                installed = true;
            }
        }

        if !installed {
            let subscriber = fmt()
                .with_env_filter(filter)
                .with_writer(std::io::stderr)
                .with_target(false);
            let _ = tracing::subscriber::set_global_default(subscriber.finish());
        }
    });

    file_path
}

/// Path of the log file for display in the UI ("open log").
pub fn default_log_path() -> PathBuf {
    log_path(&SystemPaths::detect())
}

/// Best-effort rotation: keep the log under ~8 MiB.
pub fn rotate_if_large(path: &Path, max_bytes: u64) {
    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    if metadata.len() <= max_bytes {
        return;
    }
    let rotated = path.with_extension("log.1");
    let _ = std::fs::rename(path, &rotated);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_path_is_below_the_root() {
        let paths = SystemPaths::with_root("/tmp/tuxforge-test-root");
        assert_eq!(
            log_path(&paths),
            PathBuf::from("/tmp/tuxforge-test-root/var/log/tuxforge.log")
        );
    }

    #[test]
    fn init_is_idempotent() {
        init(false, false, false);
        init(true, false, false);
    }
}
