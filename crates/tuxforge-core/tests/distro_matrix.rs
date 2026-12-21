//! Distribution matrix: the same engine, twelve real `os-release` files.
//!
//! These tests are the reason a new distribution is a data change: if detection or
//! the package map regresses for Mint, Rocky or Tumbleweed, this fails.

use tuxforge_core::distro::DistroBase;
use tuxforge_core::engine;
use tuxforge_core::modules::registry;
use tuxforge_core::package_manager::{Backend, PackageManager};
use tuxforge_core::testing;

struct Case {
    name: &'static str,
    os_release: &'static str,
    base: DistroBase,
    backend: Backend,
}

macro_rules! case {
    ($name:literal, $file:literal, $base:expr, $backend:expr) => {
        Case {
            name: $name,
            os_release: include_str!(concat!("../../../tests/fixtures/", $file)),
            base: $base,
            backend: $backend,
        }
    };
}

fn cases() -> Vec<Case> {
    vec![
        case!("ubuntu-24.04", "ubuntu-24.04", DistroBase::Debian, Backend::Apt),
        case!("debian-12", "debian-12", DistroBase::Debian, Backend::Apt),
        case!("linuxmint-22", "linuxmint-22", DistroBase::Debian, Backend::Apt),
        case!("popos-24.04", "popos-24.04", DistroBase::Debian, Backend::Apt),
        case!("zorin-17", "zorin-17", DistroBase::Debian, Backend::Apt),
        case!("fedora-41", "fedora-41", DistroBase::Fedora, Backend::Dnf),
        case!("rocky-9", "rocky-9", DistroBase::Fedora, Backend::Dnf),
        case!("arch", "arch", DistroBase::Arch, Backend::Pacman),
        case!("endeavouros", "endeavouros", DistroBase::Arch, Backend::Pacman),
        case!("manjaro", "manjaro", DistroBase::Arch, Backend::Pacman),
        case!("opensuse-leap-15", "opensuse-leap-15", DistroBase::Suse, Backend::Zypper),
        case!(
            "opensuse-tumbleweed",
            "opensuse-tumbleweed",
            DistroBase::Suse,
            Backend::Zypper
        ),
    ]
}

#[test]
fn every_supported_distribution_detects_its_base() {
    for case in cases() {
        let (_dir, ctx) = testing::temp_system(case.os_release);
        assert_eq!(
            ctx.distro.base, case.base,
            "{} detected as {:?}",
            case.name, ctx.distro.base
        );
        assert_eq!(
            ctx.package_manager.backend(),
            case.backend,
            "{} uses the wrong package backend",
            case.name
        );
        assert!(!ctx.distro.name.is_empty(), "{} has no name", case.name);
        assert_eq!(
            ctx.distro.kernel, "6.11.0-tuxforge-test",
            "{} kernel detection",
            case.name
        );
    }
}

#[tokio::test]
async fn every_distribution_produces_a_score() {
    for case in cases() {
        let (_dir, ctx) = testing::temp_system(case.os_release);
        let summary = engine::scan_all(&ctx, None)
            .await
            .unwrap_or_else(|err| panic!("{} scan failed: {err}", case.name));
        assert!(
            summary.modules.len() > 40,
            "{} only scanned {} modules",
            case.name,
            summary.modules.len()
        );
        assert!(
            summary.score.overall <= 100,
            "{} produced an impossible score",
            case.name
        );
        assert!(
            summary.distro.base == case.base.id(),
            "{} summary base mismatch",
            case.name
        );
    }
}

#[tokio::test]
async fn modules_are_compatible_or_explicitly_unsupported() {
    for case in cases() {
        let (_dir, ctx) = testing::temp_system(case.os_release);
        for module in registry::all_modules() {
            if !module.is_compatible(&ctx) {
                continue;
            }
            let result = module
                .scan(&ctx)
                .await
                .unwrap_or_else(|err| panic!("{} / {} failed: {err}", case.name, module.id()));
            assert!(
                result.score <= 100,
                "{} / {} returned score {}",
                case.name,
                module.id(),
                result.score
            );
            assert!(
                !result.status.id().is_empty(),
                "{} / {} has no status",
                case.name,
                module.id()
            );
        }
    }
}

#[test]
fn package_keys_resolve_on_every_base() {
    let keys = ["git", "curl", "htop", "zram", "tlp", "codecs", "vulkan", "fonts"];
    for case in cases() {
        let (_dir, ctx) = testing::temp_system(case.os_release);
        for key in keys {
            let resolved = ctx.package_manager.resolve(key);
            assert!(
                !resolved.is_empty(),
                "{} does not resolve package key '{key}'",
                case.name
            );
        }
    }
}

#[tokio::test]
async fn dry_run_never_writes() {
    for case in cases() {
        let (dir, ctx) = testing::temp_system(case.os_release);
        let mut context = ctx;
        context.dry_run = true;
        let ids = vec!["kernel".to_string(), "zram".to_string(), "dns".to_string()];
        let summary = engine::apply_modules(&context, &ids, true).await.unwrap();
        assert_eq!(summary.failed, 0, "{} had failures", case.name);
        assert!(
            !dir.path().join("etc/sysctl.d/90-tuxforge-kernel.conf").exists(),
            "{} wrote a file during a dry run",
            case.name
        );
    }
}

#[test]
fn profiles_only_reference_real_modules() {
    let known = registry::ids();
    for name in tuxforge_core::profile::Profile::builtin_names() {
        let profile = tuxforge_core::profile::Profile::builtin(name).unwrap();
        for id in profile.enabled_modules() {
            assert!(
                known.contains(&id.as_str()),
                "profile '{name}' references unknown module '{id}'"
            );
        }
    }
}

#[test]
fn high_risk_modules_are_not_in_default_profiles() {
    let risky: Vec<&str> = registry::all_modules()
        .iter()
        .filter(|module| module.risk_level() == tuxforge_core::modules::RiskLevel::High)
        .map(|module| module.id())
        .collect();
    assert!(!risky.is_empty(), "expected at least one high-risk module");
    for name in tuxforge_core::profile::Profile::builtin_names() {
        let profile = tuxforge_core::profile::Profile::builtin(name).unwrap();
        for id in profile.enabled_modules() {
            assert!(
                !risky.contains(&id.as_str()),
                "profile '{name}' enables high-risk module '{id}'"
            );
        }
    }
}
