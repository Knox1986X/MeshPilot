//! `updates` — automatic security updates.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, UnitModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const APT_AUTO: &str = "/etc/apt/apt.conf.d/20auto-upgrades";
pub const DNF_AUTO: &str = "/etc/dnf/automatic.conf";

pub fn apt_config(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("updates", "Automatic security updates (TuxForge)")
        + "APT::Periodic::Update-Package-Lists \"1\";\n\
           APT::Periodic::Unattended-Upgrade \"1\";\n\
           APT::Periodic::AutocleanInterval \"7\";\n"
}

pub fn dnf_config(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("updates", "Automatic updates (TuxForge)")
        + "[commands]\nupgrade_type = security\napply_updates = yes\ndownload_updates = yes\n\n\
           [emitters]\nemit_via_motd = no\n"
}

pub fn apt() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "updates",
            "Automatic updates",
            "Enables unattended security upgrades so published fixes are installed \
             without manual work.",
            Category::Security,
            RiskLevel::Low,
        )
        .explain(
            "The gap between a CVE being published and a machine being patched is where \
             most real intrusions happen. Unattended upgrades closes that gap for \
             security updates only.",
        ),
        APT_AUTO,
        apt_config,
    )
}

pub fn dnf() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "updates_dnf",
            "Automatic updates (dnf)",
            "Configures dnf-automatic for security-only automatic updates.",
            Category::Security,
            RiskLevel::Low,
        )
        .explain(
            "dnf-automatic is configured to apply security updates only (upgrade_type=security) and never reboots on its own, so the desktop stays usable while patches land.",
        ),
        DNF_AUTO,
        dnf_config,
    )
}

pub fn timers() -> UnitModule {
    UnitModule::enable(
        ModuleMeta::new(
            "update_timers",
            "Update timers",
            "Enables the distribution's update timers (apt-daily, dnf-automatic, \
             zypper auto-update).",
            Category::Security,
            RiskLevel::Low,
        )
        .explain(
            "The distribution's own timers fetch and stage updates at low priority; they only install on their own when unattended-upgrades is configured that way.",
        ),
        &[
            "apt-daily.timer",
            "apt-daily-upgrade.timer",
            "dnf-automatic.timer",
            "unattended-upgrades.service",
        ],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(apt()), Box::new(dnf()), Box::new(timers())]
}
