//! Debian/Ubuntu, Fedora/RHEL, Arch and openSUSE package-manager abstraction.
//!
//! Package *names* are never hard-coded in modules: modules ask for a logical key
//! (`nvidia_driver`, `tlp`, `build_tools`) and the `package_map.yaml` data file
//! resolves it for the detected base. That is what makes one binary work on every
//! distribution.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::data;
use crate::distro::DistroBase;
use crate::executor::{Command, CommandOutput, Executor};
use crate::util::SystemPaths;
use crate::{Error, Result};

/// One package-map entry: a logical name mapped onto per-distro package lists.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PackageSpec {
    #[serde(default)]
    pub debian: Option<StringOrList>,
    #[serde(default)]
    pub arch: Option<StringOrList>,
    #[serde(default)]
    pub rhel: Option<StringOrList>,
    #[serde(default)]
    pub suse: Option<StringOrList>,
    #[serde(default)]
    pub all: Option<StringOrList>,
    /// Optional human readable note shown in the UI.
    #[serde(default)]
    pub note: Option<String>,
}

/// YAML allows both `key: pkg` and `key: [pkg-a, pkg-b]`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StringOrList {
    One(String),
    Many(Vec<String>),
}

impl StringOrList {
    pub fn to_vec(&self) -> Vec<String> {
        match self {
            StringOrList::One(value) => value
                .split_whitespace()
                .map(|part| part.to_string())
                .collect(),
            StringOrList::Many(values) => values.clone(),
        }
    }
}

impl PackageSpec {
    pub fn for_base(&self, base: DistroBase) -> Vec<String> {
        let specific = match base {
            DistroBase::Debian => &self.debian,
            DistroBase::Arch => &self.arch,
            DistroBase::Fedora => &self.rhel,
            DistroBase::Suse => &self.suse,
            DistroBase::Unknown => &None,
        };
        specific
            .as_ref()
            .or(self.all.as_ref())
            .map(|value| value.to_vec())
            .unwrap_or_default()
    }
}

/// Which backend a [`PackageManager`] uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Apt,
    Dnf,
    Pacman,
    Zypper,
    /// Read-only mode: no package manager found (containers, weird distros).
    None,
}

impl Backend {
    pub fn id(&self) -> &'static str {
        match self {
            Backend::Apt => "apt",
            Backend::Dnf => "dnf",
            Backend::Pacman => "pacman",
            Backend::Zypper => "zypper",
            Backend::None => "none",
        }
    }
}

#[async_trait]
pub trait PackageManager: Send + Sync {
    fn base(&self) -> DistroBase;
    fn backend(&self) -> Backend;

    /// Resolve a logical key from `package_map.yaml` for this distribution.
    fn resolve(&self, key: &str) -> Vec<String>;

    /// Human readable install command, for dry-run plans.
    fn install_preview(&self, packages: &[String]) -> String;

    fn remove_preview(&self, packages: &[String]) -> String;

    async fn is_installed(&self, package: &str) -> Result<bool>;

    async fn install(&self, packages: &[String]) -> Result<CommandOutput>;

    async fn remove(&self, packages: &[String]) -> Result<CommandOutput>;

    async fn refresh(&self) -> Result<CommandOutput>;

    /// Number of pending updates (used by the maintenance modules).
    async fn upgradable_count(&self) -> Result<usize>;
}

/// A package manager driven by the `package_map.yaml` data file and the
/// [`Executor`], so it is trivially mockable.
pub struct SystemPackageManager {
    base: DistroBase,
    backend: Backend,
    map: BTreeMap<String, PackageSpec>,
    executor: Arc<dyn Executor>,
    paths: SystemPaths,
}

impl SystemPackageManager {
    pub fn new(
        base: DistroBase,
        backend: Backend,
        map: BTreeMap<String, PackageSpec>,
        executor: Arc<dyn Executor>,
        paths: SystemPaths,
    ) -> Self {
        Self {
            base,
            backend,
            map,
            executor,
            paths,
        }
    }

    /// Detect the backend for a base by looking for its binary.
    pub fn detect_backend(base: DistroBase, executor: &dyn Executor) -> Backend {
        let candidates: &[(&str, Backend)] = match base {
            DistroBase::Debian => &[("apt-get", Backend::Apt)],
            DistroBase::Fedora => &[("dnf", Backend::Dnf), ("yum", Backend::Dnf)],
            DistroBase::Arch => &[("pacman", Backend::Pacman)],
            DistroBase::Suse => &[("zypper", Backend::Zypper)],
            DistroBase::Unknown => &[
                ("apt-get", Backend::Apt),
                ("dnf", Backend::Dnf),
                ("pacman", Backend::Pacman),
                ("zypper", Backend::Zypper),
            ],
        };
        for (program, backend) in candidates {
            if executor.program_exists(program) {
                return *backend;
            }
        }
        // No binary visible (fixture root, minimal container): the distribution
        // family still implies its package manager.
        match base {
            DistroBase::Debian => Backend::Apt,
            DistroBase::Fedora => Backend::Dnf,
            DistroBase::Arch => Backend::Pacman,
            DistroBase::Suse => Backend::Zypper,
            DistroBase::Unknown => Backend::None,
        }
    }

    pub fn package_map(&self) -> &BTreeMap<String, PackageSpec> {
        &self.map
    }
}

#[async_trait]
impl PackageManager for SystemPackageManager {
    fn base(&self) -> DistroBase {
        self.base
    }

    fn backend(&self) -> Backend {
        self.backend
    }

    fn resolve(&self, key: &str) -> Vec<String> {
        self.map
            .get(key)
            .map(|spec| spec.for_base(self.base))
            .unwrap_or_default()
    }

    fn install_preview(&self, packages: &[String]) -> String {
        if packages.is_empty() {
            return "<nothing>".into();
        }
        let packages = packages.join(" ");
        match self.backend {
            Backend::Apt => format!("sudo apt-get install -y {packages}"),
            Backend::Dnf => format!("sudo dnf install -y {packages}"),
            Backend::Pacman => format!("sudo pacman -S --needed --noconfirm {packages}"),
            Backend::Zypper => format!("sudo zypper --non-interactive install {packages}"),
            Backend::None => format!("<no package manager> {packages}"),
        }
    }

    fn remove_preview(&self, packages: &[String]) -> String {
        let packages = packages.join(" ");
        match self.backend {
            Backend::Apt => format!("sudo apt-get remove -y {packages}"),
            Backend::Dnf => format!("sudo dnf remove -y {packages}"),
            Backend::Pacman => format!("sudo pacman -R --noconfirm {packages}"),
            Backend::Zypper => format!("sudo zypper --non-interactive remove {packages}"),
            Backend::None => format!("<no package manager> {packages}"),
        }
    }

    async fn is_installed(&self, package: &str) -> Result<bool> {
        if package.is_empty() {
            return Ok(false);
        }
        let command = match self.backend {
            Backend::Apt => Command::new("dpkg-query")
                .arg("-W")
                .arg("-f=${Status}")
                .arg(package)
                .describe(format!("dpkg-query -W {package}")),
            Backend::Dnf => {
                Command::new("rpm").arg("-q").arg(package).describe(format!("rpm -q {package}"))
            }
            Backend::Pacman => Command::new("pacman")
                .arg("-Qq")
                .arg(package)
                .describe(format!("pacman -Qq {package}")),
            Backend::Zypper => Command::new("rpm")
                .arg("-q")
                .arg(package)
                .describe(format!("rpm -q {package}")),
            Backend::None => return Ok(false),
        };

        // Dry-run cannot ask dpkg, so fall back to a filesystem heuristic for the
        // most common cases (this keeps `--dry-run` output useful).
        if self.executor.dry_run() {
            return Ok(self.paths.exists(format!("/usr/bin/{package}"))
                || self.paths.exists(format!("/usr/lib/{package}")));
        }

        let output = self.executor.run(command).await?;
        if !output.success() {
            return Ok(false);
        }
        Ok(match self.backend {
            Backend::Apt => output.stdout.contains("install ok installed"),
            _ => true,
        })
    }

    async fn install(&self, packages: &[String]) -> Result<CommandOutput> {
        if packages.is_empty() {
            return Ok(CommandOutput::succeeded("nothing to install"));
        }
        if self.backend == Backend::None {
            return Err(Error::unsupported(
                self.base.to_string(),
                "no supported package manager found",
            ));
        }
        let command = match self.backend {
            Backend::Apt => Command::new("apt-get")
                .arg("install")
                .arg("-y")
                .arg("--no-install-recommends")
                .args(packages.iter().cloned()),
            Backend::Dnf => Command::new("dnf")
                .arg("install")
                .arg("-y")
                .args(packages.iter().cloned()),
            Backend::Pacman => Command::new("pacman")
                .arg("-S")
                .arg("--needed")
                .arg("--noconfirm")
                .args(packages.iter().cloned()),
            Backend::Zypper => Command::new("zypper")
                .arg("--non-interactive")
                .arg("install")
                .args(packages.iter().cloned()),
            Backend::None => unreachable!(),
        };
        self.executor
            .run(command.sudo(true).describe(self.install_preview(packages)).timeout_secs(1800))
            .await
    }

    async fn remove(&self, packages: &[String]) -> Result<CommandOutput> {
        if packages.is_empty() || self.backend == Backend::None {
            return Ok(CommandOutput::succeeded("nothing to remove"));
        }
        let command = match self.backend {
            Backend::Apt => Command::new("apt-get").arg("remove").arg("-y"),
            Backend::Dnf => Command::new("dnf").arg("remove").arg("-y"),
            Backend::Pacman => Command::new("pacman").arg("-R").arg("--noconfirm"),
            Backend::Zypper => Command::new("zypper").arg("--non-interactive").arg("remove"),
            Backend::None => unreachable!(),
        };
        self.executor
            .run(command.args(packages.iter().cloned()).sudo(true))
            .await
    }

    async fn refresh(&self) -> Result<CommandOutput> {
        let command = match self.backend {
            Backend::Apt => Command::new("apt-get").arg("update"),
            Backend::Dnf => Command::new("dnf").arg("makecache"),
            Backend::Pacman => Command::new("pacman").arg("-Sy"),
            Backend::Zypper => Command::new("zypper").arg("refresh"),
            Backend::None => return Ok(CommandOutput::succeeded("no package manager")),
        };
        self.executor.run(command.sudo(true).timeout_secs(900)).await
    }

    async fn upgradable_count(&self) -> Result<usize> {
        if self.executor.dry_run() || self.backend == Backend::None {
            return Ok(0);
        }
        let command = match self.backend {
            Backend::Apt => Command::new("apt-get").arg("--just-print").arg("upgrade"),
            Backend::Dnf => Command::new("dnf").arg("list").arg("--upgrades"),
            Backend::Pacman => Command::new("pacman").arg("-Qu"),
            Backend::Zypper => Command::new("zypper").arg("list-updates"),
            Backend::None => return Ok(0),
        };
        let output = self.executor.run(command).await?;
        Ok(output
            .stdout
            .lines()
            .filter(|line| line.contains("Inst ") || line.contains('.') || line.contains(' '))
            .count()
            .saturating_sub(if self.backend == Backend::Apt { 1 } else { 2 })
            .min(999))
    }
}

/// Build the package manager for a detected base.
pub fn detect(base: DistroBase, executor: Arc<dyn Executor>, paths: &SystemPaths) -> Arc<dyn PackageManager> {
    let backend = SystemPackageManager::detect_backend(base, executor.as_ref());
    let map = data::package_map();
    Arc::new(SystemPackageManager::new(
        base,
        backend,
        map,
        executor,
        paths.clone(),
    ))
}

/// Read-only package manager for scans that must never touch anything.
pub struct NullPackageManager {
    base: DistroBase,
    map: BTreeMap<String, PackageSpec>,
}

impl NullPackageManager {
    pub fn new(base: DistroBase) -> Self {
        Self {
            base,
            map: data::package_map(),
        }
    }
}

#[async_trait]
impl PackageManager for NullPackageManager {
    fn base(&self) -> DistroBase {
        self.base
    }
    fn backend(&self) -> Backend {
        Backend::None
    }
    fn resolve(&self, key: &str) -> Vec<String> {
        self.map
            .get(key)
            .map(|spec| spec.for_base(self.base))
            .unwrap_or_default()
    }
    fn install_preview(&self, packages: &[String]) -> String {
        format!("(read-only) install {}", packages.join(" "))
    }
    fn remove_preview(&self, packages: &[String]) -> String {
        format!("(read-only) remove {}", packages.join(" "))
    }
    async fn is_installed(&self, _package: &str) -> Result<bool> {
        Ok(false)
    }
    async fn install(&self, _packages: &[String]) -> Result<CommandOutput> {
        Err(Error::Other("package manager is read-only".into()))
    }
    async fn remove(&self, _packages: &[String]) -> Result<CommandOutput> {
        Err(Error::Other("package manager is read-only".into()))
    }
    async fn refresh(&self) -> Result<CommandOutput> {
        Ok(CommandOutput::succeeded("read-only"))
    }
    async fn upgradable_count(&self) -> Result<usize> {
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executor::MockExecutor;

    #[test]
    fn package_names_resolve_per_base() {
        let map = data::package_map();
        let nvidia = map.get("nvidia_driver").expect("nvidia_driver in map");
        assert!(nvidia.for_base(DistroBase::Debian).iter().any(|p| p.contains("nvidia")));
        assert!(nvidia.for_base(DistroBase::Arch).iter().any(|p| p == "nvidia"));
        assert!(!nvidia.for_base(DistroBase::Fedora).is_empty());
    }

    #[test]
    fn every_map_entry_covers_all_four_bases() {
        for (key, spec) in data::package_map() {
            for base in DistroBase::all() {
                assert!(
                    !spec.for_base(*base).is_empty(),
                    "package map key '{key}' has no package for {base}"
                );
            }
        }
    }

    #[test]
    fn install_preview_matches_the_backend() {
        let executor = Arc::new(MockExecutor::new(false));
        let paths = SystemPaths::with_root("/");
        let pm = SystemPackageManager::new(
            DistroBase::Debian,
            Backend::Apt,
            data::package_map(),
            executor,
            paths,
        );
        assert_eq!(
            pm.install_preview(&["tlp".to_string()]),
            "sudo apt-get install -y tlp"
        );
    }

    #[tokio::test]
    async fn apt_installed_state_is_parsed() {
        let executor = Arc::new(
            MockExecutor::new(false).with_response(
                "dpkg-query",
                CommandOutput::succeeded("install ok installed"),
            ),
        );
        let pm = SystemPackageManager::new(
            DistroBase::Debian,
            Backend::Apt,
            data::package_map(),
            executor.clone(),
            SystemPaths::with_root("/"),
        );
        assert!(pm.is_installed("tlp").await.unwrap());
    }

    #[tokio::test]
    async fn missing_package_is_not_installed() {
        let executor = Arc::new(
            MockExecutor::new(false)
                .with_response("dpkg-query", CommandOutput::failed(1, "no packages found")),
        );
        let pm = SystemPackageManager::new(
            DistroBase::Debian,
            Backend::Apt,
            data::package_map(),
            executor,
            SystemPaths::with_root("/"),
        );
        assert!(!pm.is_installed("zram-tools").await.unwrap());
    }
}
