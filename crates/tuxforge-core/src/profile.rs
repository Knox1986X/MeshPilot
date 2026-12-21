//! Profiles: named bundles of module settings (`profiles/*.yaml`).
//!
//! A profile only *selects* modules and passes options; it can never turn a
//! module into something it does not support. User profiles may `extends` a
//! built-in one, which is how people tune "gaming but with my kernel options".

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_yaml::Value;

use crate::error::{Error, Result};

/// One module entry inside a profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleSelection {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Everything else (`preset`, `governor`, `extra`, …) is module specific.
    #[serde(flatten)]
    pub settings: BTreeMap<String, Value>,
}

fn default_true() -> bool {
    true
}

impl ModuleSelection {
    pub fn setting(&self, key: &str) -> Option<&Value> {
        self.settings.get(key)
    }

    pub fn string(&self, key: &str) -> Option<&str> {
        self.settings.get(key).and_then(|value| value.as_str())
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        self.settings.get(key).and_then(|value| value.as_bool())
    }

    pub fn u64(&self, key: &str) -> Option<u64> {
        self.settings.get(key).and_then(|value| value.as_u64())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Name of a built-in profile this one builds on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(default)]
    pub modules: BTreeMap<String, ModuleSelection>,
}

impl Profile {
    /// Built-in profiles, compiled into the binary.
    pub fn builtin_names() -> &'static [&'static str] {
        &["desktop", "laptop", "gaming", "server", "old_hardware", "privacy"]
    }

    pub fn is_builtin(name: &str) -> bool {
        Self::builtin_names().contains(&name)
    }

    fn builtin_source(name: &str) -> Option<&'static str> {
        Some(match name {
            "desktop" => include_str!("../profiles/desktop.yaml"),
            "laptop" => include_str!("../profiles/laptop.yaml"),
            "gaming" => include_str!("../profiles/gaming.yaml"),
            "server" => include_str!("../profiles/server.yaml"),
            "old_hardware" => include_str!("../profiles/old_hardware.yaml"),
            "privacy" => include_str!("../profiles/privacy.yaml"),
            _ => return None,
        })
    }

    pub fn builtin(name: &str) -> Result<Profile> {
        let source = Self::builtin_source(name).ok_or_else(|| {
            Error::Config(format!(
                "unknown profile '{name}' (available: {})",
                Self::builtin_names().join(", ")
            ))
        })?;
        let profile: Profile = serde_yaml::from_str(source)?;
        profile.validate()?;
        Ok(profile)
    }

    /// Load a profile from a path, or by name when it matches a built-in.
    pub fn load(path_or_name: &str) -> Result<Profile> {
        let path = Path::new(path_or_name);
        if path.is_file() {
            let contents = std::fs::read_to_string(path)
                .map_err(|err| Error::io(path, err))?;
            let profile: Profile = serde_yaml::from_str(&contents).map_err(|err| {
                Error::parse(format!("profile {}", path.display()), err.to_string())
            })?;
            return profile.resolve();
        }
        Self::builtin(path_or_name)?.resolve()
    }

    /// Resolve a single level of `extends` (built-ins never extend anything).
    pub fn resolve(&self) -> Result<Profile> {
        let Some(parent_name) = self.extends.clone() else {
            self.validate()?;
            return Ok(self.clone());
        };
        let parent = Profile::builtin(&parent_name)?;
        let mut merged = parent;
        merged.name = self.name.clone();
        merged.description = if self.description.is_empty() {
            merged.description
        } else {
            self.description.clone()
        };
        merged.extends = None;
        for (module, selection) in &self.modules {
            merged.modules.insert(module.clone(), selection.clone());
        }
        merged.validate()?;
        Ok(merged)
    }

    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::Config("profile has no name".into()));
        }
        if self.modules.is_empty() {
            return Err(Error::Config(format!(
                "profile '{}' selects no modules",
                self.name
            )));
        }
        Ok(())
    }

    /// Module ids in a stable order.
    pub fn enabled_modules(&self) -> Vec<String> {
        self.modules
            .iter()
            .filter(|(_, selection)| selection.enabled)
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn selection(&self, module_id: &str) -> Option<&ModuleSelection> {
        self.modules.get(module_id)
    }

    pub fn is_enabled(&self, module_id: &str) -> bool {
        self.modules
            .get(module_id)
            .map(|selection| selection.enabled)
            .unwrap_or(false)
    }

    /// All built-ins, for the profile picker in the UI.
    pub fn all_builtin() -> Vec<Profile> {
        Self::builtin_names()
            .iter()
            .filter_map(|name| Profile::builtin(name).ok())
            .collect()
    }

    pub fn to_yaml(&self) -> String {
        serde_yaml::to_string(self).unwrap_or_default()
    }

    /// Export the profile to a YAML file (`tuxforge export`).
    pub fn export(&self, path: impl AsRef<Path>) -> Result<()> {
        crate::util::write_atomic(path.as_ref(), &self.to_yaml())
    }

    /// Directories scanned for user profiles, system first.
    pub fn user_dirs() -> &'static [&'static str] {
        &[PROFILE_SYSTEM_DIR, PROFILE_LOCAL_DIR]
    }

    /// Load a user profile through [`SystemPaths`], so the GUI and the CLI agree
    /// about where profiles live (and so tests can use a fixture root).
    pub fn load_from_paths(paths: &crate::util::SystemPaths, absolute: &str) -> Option<Profile> {
        let contents = paths.read_required(absolute)?;
        let profile: Profile = serde_yaml::from_str(&contents).ok()?;
        profile.resolve().ok()
    }
}

/// `/etc/tuxforge/profiles` — system-wide exported profiles.
pub const PROFILE_SYSTEM_DIR: &str = "/etc/tuxforge/profiles";
/// `/var/lib/tuxforge/profiles` — profiles written by `tuxforge export`.
pub const PROFILE_LOCAL_DIR: &str = "/var/lib/tuxforge/profiles";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_profile_parses() {
        for name in Profile::builtin_names() {
            let profile = Profile::builtin(name).unwrap_or_else(|err| {
                panic!("built-in profile {name} failed to parse: {err}")
            });
            assert!(!profile.enabled_modules().is_empty(), "{name} enables nothing");
            assert!(!profile.description.is_empty(), "{name} has no description");
        }
    }

    #[test]
    fn unknown_profile_is_an_error() {
        let err = Profile::builtin("does-not-exist").unwrap_err();
        assert!(err.to_string().contains("unknown profile"));
    }

    #[test]
    fn profiles_set_meaningful_options() {
        let gaming = Profile::builtin("gaming").unwrap();
        assert!(gaming.is_enabled("cpu"));
        assert_eq!(
            gaming.selection("cpu").and_then(|s| s.string("governor")),
            Some("performance")
        );
        let laptop = Profile::builtin("laptop").unwrap();
        assert!(laptop.is_enabled("zram"));
        let server = Profile::builtin("server").unwrap();
        assert!(server.is_enabled("firewall"));
    }

    #[test]
    fn extends_merges_over_the_parent_and_overrides_it() {
        let yaml = "name: My Gaming\nextends: gaming\ndescription: tuned\nmodules:\n  kernel:\n    enabled: true\n    preset: network\n  fonts:\n    enabled: true\n";
        let profile: Profile = serde_yaml::from_str(yaml).unwrap();
        let resolved = profile.resolve().unwrap();
        assert_eq!(resolved.name, "My Gaming");
        assert_eq!(resolved.extends, None);
        // Inherited module…
        assert!(resolved.is_enabled("gaming"));
        // …overridden module…
        assert_eq!(
            resolved.selection("kernel").and_then(|s| s.string("preset")),
            Some("network")
        );
        // …and a brand new one.
        assert!(resolved.is_enabled("fonts"));
    }

    #[test]
    fn export_and_reload_round_trips() {
        let profile = Profile::builtin("privacy").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("privacy.yaml");
        profile.export(&path).unwrap();
        let reloaded = Profile::load(path.to_str().unwrap()).unwrap();
        assert_eq!(reloaded.name, profile.name);
        assert_eq!(reloaded.enabled_modules(), profile.enabled_modules());
    }

    #[test]
    fn empty_profiles_are_rejected() {
        let profile: Profile = serde_yaml::from_str("name: broken\n").unwrap();
        assert!(profile.validate().is_err());
    }
}
