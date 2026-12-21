//! Single error type used across the engine.

use std::path::PathBuf;

/// Convenient result alias: `Result<T, tuxforge_core::Error>`.
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("input/output error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("command failed ({program}, exit {status}): {stderr}")]
    Command {
        program: String,
        status: i32,
        stderr: String,
    },

    #[error("unsupported: {what} (distribution base: {base})")]
    Unsupported { base: String, what: String },

    #[error("module '{module}' cannot run here: {reason}")]
    Incompatible { module: String, reason: String },

    #[error("missing program '{0}' — install it first")]
    MissingProgram(String),

    #[error("could not parse {context}: {message}")]
    Parse { context: String, message: String },

    #[error("backup '{0}' was not found")]
    BackupNotFound(String),

    #[error("permission denied for {0} — TuxForge needs root for this action")]
    Permission(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("invalid configuration: {0}")]
    Config(String),

    #[error("refused to touch '{path}': {reason}")]
    UnsafePath { path: PathBuf, reason: String },

    #[error("{0}")]
    Other(String),
}

impl Error {
    /// Wrap an [`std::io::Error`] together with the path that caused it.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }

    pub fn parse(context: impl Into<String>, message: impl Into<String>) -> Self {
        Error::Parse {
            context: context.into(),
            message: message.into(),
        }
    }

    pub fn other(message: impl Into<String>) -> Self {
        Error::Other(message.into())
    }

    pub fn unsupported(base: impl Into<String>, what: impl Into<String>) -> Self {
        Error::Unsupported {
            base: base.into(),
            what: what.into(),
        }
    }

    /// True when the failure is caused by missing privileges, so the CLI can
    /// suggest `sudo` instead of printing a stack trace.
    pub fn is_permission_denied(&self) -> bool {
        match self {
            Error::Permission(_) => true,
            Error::Io { source, .. } => source.kind() == std::io::ErrorKind::PermissionDenied,
            _ => false,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(source: std::io::Error) -> Self {
        Error::Io {
            path: PathBuf::from("<unknown>"),
            source,
        }
    }
}

impl From<serde_yaml::Error> for Error {
    fn from(err: serde_yaml::Error) -> Self {
        Error::Parse {
            context: "yaml".into(),
            message: err.to_string(),
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Error::Parse {
            context: "json".into(),
            message: err.to_string(),
        }
    }
}

impl From<anyhow::Error> for Error {
    fn from(err: anyhow::Error) -> Self {
        Error::Other(format!("{err:#}"))
    }
}
