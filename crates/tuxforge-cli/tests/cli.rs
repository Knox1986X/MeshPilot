//! End-to-end CLI tests: build the real binary, run it against a fixture root.
//!
//! Nothing here touches the host system — `TUXFORGE_ROOT` points at a temporary
//! directory and every command uses `--dry-run` where it could write.

use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_tuxforge");

fn fixture(os_release: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let etc = dir.path().join("etc");
    std::fs::create_dir_all(&etc).unwrap();
    std::fs::write(etc.join("os-release"), os_release).unwrap();
    std::fs::create_dir_all(dir.path().join("proc/sys/vm")).unwrap();
    std::fs::create_dir_all(dir.path().join("proc/sys/kernel")).unwrap();
    std::fs::write(dir.path().join("proc/sys/vm/swappiness"), "60\n").unwrap();
    std::fs::write(dir.path().join("proc/sys/kernel/osrelease"), "6.11.0-test\n").unwrap();
    std::fs::write(dir.path().join("etc/hostname"), "testbox\n").unwrap();
    dir
}

fn run(root: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(BIN)
        .args(args)
        .env("TUXFORGE_ROOT", root)
        .env("NO_COLOR", "1")
        .env("TUXFORGE_ASSUME_YES", "1")
        .env("TUXFORGE_LOG", "off")
        .output()
        .expect("failed to run tuxforge");
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).to_string(),
        String::from_utf8_lossy(&output.stderr).to_string(),
    )
}

const UBUNTU: &str = "NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\nVERSION_ID=\"24.04\"\nPRETTY_NAME=\"Ubuntu 24.04 LTS\"\n";
const FEDORA: &str = "NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID=41\nPRETTY_NAME=\"Fedora Linux 41\"\n";
const ARCH: &str = "NAME=\"Arch Linux\"\nID=arch\nPRETTY_NAME=\"Arch Linux\"\n";

#[test]
fn version_and_help_work_without_a_system() {
    let dir = fixture(UBUNTU);
    let (code, stdout, _) = run(dir.path(), &["--version"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("tuxforge"));

    let (code, stdout, _) = run(dir.path(), &["--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("scan"));
    assert!(stdout.contains("rollback"));
    assert!(stdout.contains("benchmark"));
}

#[test]
fn info_reports_the_detected_distribution() {
    let dir = fixture(FEDORA);
    let (code, stdout, stderr) = run(dir.path(), &["info", "--format", "json"]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(json["distro"]["base"], "fedora");
    assert_eq!(json["distro"]["id"], "fedora");
    assert!(json["hardware"]["cpu_model"].is_string());
}

#[test]
fn scan_returns_a_score_and_module_list() {
    for (name, os_release) in [("ubuntu", UBUNTU), ("fedora", FEDORA), ("arch", ARCH)] {
        let dir = fixture(os_release);
        let (code, stdout, stderr) = run(dir.path(), &["scan", "--format", "json"]);
        assert_eq!(code, 0, "{name} stderr: {stderr}");
        let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
        let score = json["score"]["overall"].as_u64().unwrap();
        assert!(score <= 100, "{name} score {score}");
        let modules = json["modules"].as_array().unwrap();
        assert!(modules.len() > 40, "{name} scanned {} modules", modules.len());
        assert_eq!(json["dry_run"], false);
    }
}

#[test]
fn modules_lists_every_category() {
    let dir = fixture(ARCH);
    let (code, stdout, _) = run(dir.path(), &["modules"]);
    assert_eq!(code, 0);
    for category in ["performance", "security", "drivers", "benchmarks", "ai"] {
        assert!(stdout.contains(category), "missing category {category}");
    }
    assert!(stdout.contains("kernel"));
    assert!(stdout.contains("zram"));
}

#[test]
fn dry_run_apply_writes_nothing() {
    let dir = fixture(UBUNTU);
    let (code, stdout, stderr) = run(
        dir.path(),
        &["apply", "--module", "kernel", "--dry-run", "--yes", "--format", "json"],
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(json["dry_run"], true);
    assert_eq!(json["failed"], 0);
    assert!(
        !dir.path().join("etc/sysctl.d/90-tuxforge-kernel.conf").exists(),
        "dry run wrote a file"
    );
}

#[test]
fn unknown_module_is_a_reported_failure_not_a_panic() {
    let dir = fixture(UBUNTU);
    let (code, stdout, _) = run(
        dir.path(),
        &["apply", "--module", "definitely_not_a_module", "--dry-run", "--yes", "--format", "json"],
    );
    assert_eq!(code, 1);
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(json["failed"], 1);
    assert!(json["modules"][0]["error"]
        .as_str()
        .unwrap_or_default()
        .contains("unknown module"));
}

#[test]
fn rollback_list_is_safe_and_empty_on_a_fresh_system() {
    let dir = fixture(UBUNTU);
    let (code, stdout, _) = run(dir.path(), &["rollback", "--list"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("no backups") || stdout.contains("Backups"));
}

#[test]
fn config_show_prints_valid_yaml() {
    let dir = fixture(UBUNTU);
    let (code, stdout, stderr) = run(dir.path(), &["config", "--show"]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("default_profile"));
    assert!(stdout.contains("backup_retention"));
    let parsed: serde_yaml::Value = serde_yaml::from_str(&stdout).expect("valid yaml");
    assert!(parsed.get("ai").is_some());
}

#[test]
fn explain_adds_the_why_text() {
    let dir = fixture(UBUNTU);
    let (code, stdout, _) = run(
        dir.path(),
        &["apply", "--module", "kernel", "--dry-run", "--yes", "--explain"],
    );
    assert_eq!(code, 0);
    assert!(!stdout.trim().is_empty());
}

#[test]
fn export_writes_a_machine_bundle() {
    let dir = fixture(UBUNTU);
    let target: PathBuf = dir.path().join("bundle.yaml");
    let (code, _, stderr) = run(dir.path(), &["export", target.to_str().unwrap()]);
    assert_eq!(code, 0, "stderr: {stderr}");
    let contents = std::fs::read_to_string(&target).expect("bundle written");
    assert!(contents.contains("format: 1"));
    assert!(contents.contains("distro_base: debian"));
}

#[test]
fn invalid_arguments_exit_with_two() {
    let dir = fixture(UBUNTU);
    let (code, _, _) = run(dir.path(), &["apply", "--module"]);
    assert_eq!(code, 2, "clap should reject a flag without a value");
}
