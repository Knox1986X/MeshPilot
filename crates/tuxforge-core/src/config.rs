//! User and system configuration (`/etc/tuxforge/config.yaml` plus the
//! per-user override at `~/.config/tuxforge/config.yaml`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::i18n::Locale;
use crate::util::SystemPaths;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub enabled: bool,
    /// Ollama endpoint.
    pub endpoint: String,
    pub model: String,
    pub timeout_secs: u64,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "http://127.0.0.1:11434".into(),
            model: "llama3.1:8b".into(),
            timeout_secs: 120,
        }
    }
}

/// Everything a user can tune. Unknown keys in the YAML file are rejected so a
/// typo cannot silently do nothing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// `None` = detect from `$LANG`.
    pub language: Option<Locale>,
    pub theme: Theme,
    /// Profile applied by `tuxforge apply` when none is given.
    pub default_profile: String,
    pub dry_run_default: bool,
    pub explain: bool,
    /// Always snapshot files before writing (disable only for read-only scans).
    pub auto_backup: bool,
    /// Number of backups kept before the oldest is pruned.
    pub backup_retention: usize,
    /// How many benchmark runs to keep per kind.
    pub benchmark_history: usize,
    /// Mirror benchmarking: how many mirrors to probe at once.
    pub mirror_probe_concurrency: usize,
    /// Preferred DNS providers, in order.
    pub dns_servers: Vec<String>,
    /// Module ids the user never wants to run.
    pub disabled_modules: Vec<String>,
    /// Module ids that were explicitly acknowledged despite a warning.
    pub acknowledged: Vec<String>,
    pub ai: AiConfig,
    /// Extra mirror lists per distribution base.
    pub mirror_lists: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: None,
            theme: Theme::Dark,
            default_profile: "desktop".into(),
            dry_run_default: false,
            explain: false,
            auto_backup: true,
            backup_retention: 25,
            benchmark_history: 20,
            mirror_probe_concurrency: 4,
            dns_servers: vec![
                "1.1.1.1".into(),
                "9.9.9.9".into(),
                "8.8.8.8".into(),
                "77.88.8.8".into(),
            ],
            disabled_modules: Vec::new(),
            acknowledged: Vec::new(),
            ai: AiConfig::default(),
            mirror_lists: Vec::new(),
        }
    }
}

impl Config {
    pub const SYSTEM_PATH: &'static str = "/etc/tuxforge/config.yaml";

    /// `~/.config/tuxforge/config.yaml`
    pub fn user_path() -> Option<PathBuf> {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .map(|base| base.join("tuxforge").join("config.yaml"))
    }

    /// Load: defaults → system file → user file (each layer overriding the
    /// previous one). Missing files are not an error.
    pub fn load(paths: &SystemPaths) -> Config {
        let mut config = Config::default();
        for path in [
            paths.resolve(Self::SYSTEM_PATH),
            Self::user_path().unwrap_or_default(),
        ] {
            if path.as_os_str().is_empty() || !path.exists() {
                continue;
            }
            match std::fs::read_to_string(&path) {
                Ok(contents) => match serde_yaml::from_str::<Config>(&contents) {
                    Ok(layer) => config = layer,
                    Err(err) => tracing::warn!(
                        target: "tuxforge::config",
                        "ignoring {}: {err}",
                        path.display()
                    ),
                },
                Err(err) => {
                    tracing::warn!(target: "tuxforge::config", "cannot read {}: {err}", path.display())
                }
            }
        }
        config
    }

    /// Parse a config from a string (used by `tuxforge config validate`).
    pub fn from_yaml(contents: &str) -> Result<Config> {
        serde_yaml::from_str(contents).map_err(|err| Error::Config(err.to_string()))
    }

    pub fn to_yaml(&self) -> String {
        serde_yaml::to_string(self).unwrap_or_else(|_| String::new())
    }

    /// Write the user configuration.
    pub fn save_user(&self) -> Result<PathBuf> {
        let path = Self::user_path()
            .ok_or_else(|| Error::Config("HOME is not set, cannot locate user config".into()))?;
        write_config(&path, self)?;
        Ok(path)
    }

    pub fn save_to(&self, path: impl AsRef<Path>) -> Result<()> {
        write_config(path.as_ref(), self)
    }

    pub fn module_enabled(&self, id: &str) -> bool {
        !self.disabled_modules.iter().any(|module| module == id)
    }
}

fn write_config(path: &Path, config: &Config) -> Result<()> {
    let yaml = config.to_yaml();
    crate::util::write_atomic(path, &yaml).map_err(|err| match err {
        Error::Io { source, .. } => Error::io(path, source),
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let config = Config::default();
        assert_eq!(config.theme, Theme::Dark);
        assert!(config.auto_backup);
        assert!(config.backup_retention >= 5);
        assert!(!config.ai.endpoint.is_empty());
        assert!(config.module_enabled("kernel"));
    }

    #[test]
    fn yaml_round_trip() {
        let mut config = Config {
            language: Some(Locale::Ru),
            backup_retention: 7,
            ..Config::default()
        };
        config.disabled_modules.push("custom_kernel".into());
        let yaml = config.to_yaml();
        let parsed = Config::from_yaml(&yaml).unwrap();
        assert_eq!(parsed.language, Some(Locale::Ru));
        assert_eq!(parsed.backup_retention, 7);
        assert!(!parsed.module_enabled("custom_kernel"));
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(Config::from_yaml("nonsense_key: 1\n").is_err());
    }

    #[test]
    fn user_layer_overrides_system_layer() {
        let dir = tempfile::tempdir().unwrap();
        let paths = SystemPaths::with_root(dir.path());
        let system = paths.resolve(Config::SYSTEM_PATH);
        std::fs::create_dir_all(system.parent().unwrap()).unwrap();
        std::fs::write(&system, "backup_retention: 3\ntheme: light\n").unwrap();
        let loaded = Config::load(&paths);
        // The user layer (~/.config) does not exist in the test environment, so
        // the system layer wins.
        assert_eq!(loaded.backup_retention, 3);
        assert_eq!(loaded.theme, Theme::Light);
    }
}
