//! Test helpers: build a [`SystemContext`] around a fixture directory.
//!
//! This module is compiled into the library (it is tiny and has no side effects
//! unless called) so that both the unit tests and `tests/integration` can use it.

use std::path::Path;
use std::sync::Arc;

use crate::backup::BackupStore;
use crate::config::Config;
use crate::distro::Distro;
use crate::executor::MockExecutor;
use crate::hardware::HardwareInfo;
use crate::i18n::{I18n, Locale};
use crate::package_manager;
use crate::util::SystemPaths;
use crate::SystemContext;

/// A realistic `os-release` used by the fixtures.
pub const FEDORA_OS_RELEASE: &str = "NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID=41\nPRETTY_NAME=\"Fedora Linux 41 (Workstation Edition)\"\n";
pub const ARCH_OS_RELEASE: &str = "NAME=\"Arch Linux\"\nID=arch\nPRETTY_NAME=\"Arch Linux\"\n";
pub const UBUNTU_OS_RELEASE: &str = "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Ubuntu 24.04 LTS\"\n";

/// Populate `root` with a minimal but valid system tree.
pub fn seed_fixture_root(root: &Path, os_release: &str) {
    let paths = SystemPaths::with_root(root);
    std::fs::create_dir_all(paths.resolve("/etc")).expect("create etc");
    std::fs::create_dir_all(paths.resolve("/proc/sys/vm")).expect("create proc/sys/vm");
    std::fs::create_dir_all(paths.resolve("/var/log")).expect("create var/log");
    std::fs::create_dir_all(paths.resolve("/sys/class")).expect("create sys/class");
    std::fs::write(paths.resolve("/etc/os-release"), os_release).expect("write os-release");
    let defaults = [
        ("/proc/sys/vm/swappiness", "60"),
        ("/proc/sys/vm/vfs_cache_pressure", "100"),
        ("/proc/sys/vm/dirty_ratio", "20"),
        ("/proc/sys/vm/dirty_background_ratio", "10"),
        ("/proc/sys/vm/max_map_count", "65530"),
        ("/proc/sys/vm/min_free_kbytes", "67584"),
        ("/proc/sys/vm/overcommit_memory", "0"),
        ("/proc/sys/kernel/osrelease", "6.11.0-tuxforge-test"),
        ("/proc/sys/net/ipv4/tcp_congestion_control", "cubic"),
        ("/proc/sys/net/core/default_qdisc", "pfifo_fast"),
        ("/proc/sys/kernel/yama/ptrace_scope", "0"),
        ("/proc/sys/kernel/dmesg_restrict", "0"),
        ("/proc/sys/kernel/kptr_restrict", "1"),
    ];
    for (path, value) in defaults {
        let full = paths.resolve(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).expect("create sysctl dir");
        }
        std::fs::write(full, format!("{value}\n")).expect("write sysctl value");
    }
    std::fs::write(
        paths.resolve("/etc/hosts"),
        "127.0.0.1 localhost\n::1 localhost\n",
    )
    .expect("write hosts");
}

/// Context backed by a [`MockExecutor`] (no real process is ever started).
pub fn context_at(root: &Path) -> SystemContext {
    context_with(root, Arc::new(MockExecutor::new(false)), Locale::En)
}

/// Context with a custom executor, for tests that need scripted command output.
pub fn context_with(
    root: &Path,
    executor: Arc<MockExecutor>,
    locale: Locale,
) -> SystemContext {
    let paths = SystemPaths::with_root(root);
    let distro = Distro::detect(&paths);
    let hardware = HardwareInfo::detect(&paths);
    let package_manager = package_manager::detect(distro.base, executor.clone(), &paths);
    SystemContext {
        paths: paths.clone(),
        distro,
        hardware,
        executor,
        package_manager,
        backups: BackupStore::from_paths(&paths, false),
        config: Config::default(),
        i18n: I18n::new(locale),
        dry_run: false,
        explain: false,
    }
}

/// Context that thinks it is a dry run.
pub fn dry_run_context_at(root: &Path) -> SystemContext {
    let mut ctx = context_at(root);
    ctx.dry_run = true;
    ctx.backups = BackupStore::from_paths(&ctx.paths, true);
    ctx
}

/// Seed a fixture tree in a fresh temporary directory.
pub fn temp_system(os_release: &str) -> (tempfile::TempDir, SystemContext) {
    let dir = tempfile::tempdir().expect("tempdir");
    seed_fixture_root(dir.path(), os_release);
    let ctx = context_at(dir.path());
    (dir, ctx)
}
