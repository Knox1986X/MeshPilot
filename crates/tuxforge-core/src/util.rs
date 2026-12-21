//! Small filesystem and parsing helpers shared by every module.
//!
//! All paths are absolute paths *inside the detected root*. When the process runs
//! normally the root is `/`; the integration tests point it at a fixture tree via
//! `TUXFORGE_ROOT`, which lets them exercise real read/write/backup code without
//! privileges.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::{Error, Result, ROOT_ENV, STATE_DIR};

/// Maps absolute system paths onto the (possibly fake) root directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemPaths {
    root: PathBuf,
}

impl Default for SystemPaths {
    fn default() -> Self {
        Self::detect()
    }
}

impl SystemPaths {
    /// Honour `TUXFORGE_ROOT` when present, otherwise use the real root.
    pub fn detect() -> Self {
        match std::env::var_os(ROOT_ENV) {
            Some(root) if !root.is_empty() => Self::with_root(PathBuf::from(root)),
            _ => Self::with_root(PathBuf::from("/")),
        }
    }

    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// True when running against a test fixture instead of a live system.
    pub fn is_isolated(&self) -> bool {
        self.root != Path::new("/")
    }

    /// Turn `/etc/fstab` into `<root>/etc/fstab`.
    pub fn resolve(&self, absolute: impl AsRef<Path>) -> PathBuf {
        let absolute = absolute.as_ref();
        let mut out = self.root.clone();
        for component in absolute.components() {
            match component {
                Component::Normal(part) => out.push(part),
                Component::RootDir | Component::Prefix(_) | Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
            };
        }
        out
    }

    pub fn etc(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.resolve(Path::new("/etc").join(relative.as_ref()))
    }

    pub fn state_dir(&self) -> PathBuf {
        self.resolve(STATE_DIR)
    }

    pub fn backup_dir(&self) -> PathBuf {
        self.state_dir().join("backups")
    }

    /// Read a file, returning `None` when it does not exist or cannot be read.
    pub fn read(&self, absolute: impl AsRef<Path>) -> Option<String> {
        let path = self.resolve(absolute);
        std::fs::read_to_string(&path).ok()
    }

    pub fn read_required(&self, absolute: impl AsRef<Path>) -> Result<String> {
        let path = self.resolve(absolute);
        std::fs::read_to_string(&path).map_err(|e| Error::io(path, e))
    }

    pub fn read_trimmed(&self, absolute: impl AsRef<Path>) -> Option<String> {
        self.read(absolute).map(|s| s.trim().to_string())
    }

    pub fn exists(&self, absolute: impl AsRef<Path>) -> bool {
        self.resolve(absolute).exists()
    }

    pub fn write(&self, absolute: impl AsRef<Path>, contents: &str) -> Result<PathBuf> {
        let path = self.resolve(absolute);
        write_atomic(&path, contents)?;
        Ok(path)
    }

    /// List entries of a directory, returning absolute (unrooted) paths.
    pub fn list(&self, absolute: impl AsRef<Path>) -> Vec<String> {
        let base = absolute.as_ref().to_string_lossy().to_string();
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(self.resolve(absolute)) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                out.push(format!("{base}/{name}"));
            }
        }
        out.sort();
        out
    }
}

/// Write a file atomically: create the parent directory, write a sibling temp
/// file and rename it into place so a crash can never leave a half-written
/// configuration behind.
pub fn write_atomic(path: &Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    let tmp = path.with_extension("tuxforge-tmp");
    std::fs::write(&tmp, contents).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))?;
    Ok(())
}

/// `[ $? ]`-free existence probe for a program on `$PATH`.
pub fn program_exists(program: &str) -> bool {
    which(program).is_some()
}

/// Resolve a program name against `$PATH`.
pub fn which(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        let path = PathBuf::from(program);
        return path.is_file().then_some(path);
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Parse an `os-release` / `sysctl.conf` style `KEY=value` document.
pub fn parse_kv_document(contents: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = unquote(value.trim());
        if !key.is_empty() {
            map.insert(key.to_string(), value);
        }
    }
    map
}

/// Strip matching single or double quotes and resolve the common escapes.
pub fn unquote(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            let inner = &value[1..value.len() - 1];
            return inner.replace("\\\"", "\"").replace("\\'", "'");
        }
    }
    value.to_string()
}

/// Parse a sysctl-ish boolean (`1`, `y`, `on`, `true`).
pub fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "y" | "yes" | "on" | "true" | "enabled" | "active" => Some(true),
        "0" | "n" | "no" | "off" | "false" | "disabled" | "inactive" => Some(false),
        _ => None,
    }
}

/// Render bytes as a human readable string (`12.4 GiB`).
pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Sorted, de-duplicated list of installed `.conf` drop-ins for a directory.
pub fn drop_in_files(paths: &SystemPaths, directory: &str) -> Vec<String> {
    let mut files: Vec<String> = paths
        .list(directory)
        .into_iter()
        .filter(|p| p.ends_with(".conf") || p.ends_with(".network") || p.ends_with(".link"))
        .collect();
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_absolute_paths_below_root() {
        let paths = SystemPaths::with_root("/tmp/fakeroot");
        assert_eq!(
            paths.resolve("/etc/sysctl.d/90-x.conf"),
            PathBuf::from("/tmp/fakeroot/etc/sysctl.d/90-x.conf")
        );
    }

    #[test]
    fn real_root_is_a_noop() {
        let paths = SystemPaths::with_root("/");
        assert!(!paths.is_isolated());
        assert_eq!(paths.resolve("/etc/fstab"), PathBuf::from("/etc/fstab"));
    }

    #[test]
    fn parses_os_release_quoting() {
        let doc = "NAME=\"Pop!_OS\"\nID=pop\nID_LIKE=\"ubuntu debian\"\n# comment\nVERSION_ID=\"22.04\"\n";
        let map = parse_kv_document(doc);
        assert_eq!(map.get("NAME").unwrap(), "Pop!_OS");
        assert_eq!(map.get("ID_LIKE").unwrap(), "ubuntu debian");
        assert!(!map.contains_key("# comment"));
    }

    #[test]
    fn human_bytes_is_readable() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1024), "1.0 KiB");
        assert_eq!(human_bytes(16 * 1024 * 1024 * 1024), "16.0 GiB");
    }

    #[test]
    fn parses_booleans() {
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool("off"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }
}
