//! `audit` — auditd with a small, useful rule set.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const RULES: &str = "/etc/audit/rules.d/99-tuxforge.rules";

pub fn rules(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("audit", "auditd rules (TuxForge)") +
        "# Identity and privilege changes\n\
         -w /etc/passwd -p wa -k identity\n\
         -w /etc/shadow -p wa -k identity\n\
         -w /etc/sudoers -p wa -k privilege\n\
         -w /etc/sudoers.d/ -p wa -k privilege\n\
         \n\
         # Kernel module loading (rootkit indicator)\n\
         -w /sbin/insmod -p x -k modules\n\
         -w /sbin/rmmod -p x -k modules\n\
         -w /sbin/modprobe -p x -k modules\n\
         -a always,exit -F arch=b64 -S init_module -S delete_module -k modules\n\
         \n\
         # SSH configuration\n\
         -w /etc/ssh/sshd_config -p wa -k sshd\n\
         \n\
         # Time changes can hide an intrusion\n\
         -a always,exit -F arch=b64 -S adjtimex -S settimeofday -k time-change\n"
}

pub fn rules_module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "audit",
            "Audit rules",
            "Watches identity files, sudoers, module loading, SSH config and time \
             changes.",
            Category::Security,
            RiskLevel::Low,
        )
        .explain(
            "auditd records who changed what. These rules cover the events that matter \
             for detecting privilege escalation without flooding the log.",
        ),
        RULES,
        rules,
    )
    .with_reload("auditd")
}

pub fn daemon() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "auditd",
            "Audit daemon",
            "Installs auditd and augenrules.",
            Category::Security,
            RiskLevel::Low,
        )
        .explain(
            "auditd records privileged operations and the packaged ruleset is left untouched; only the daemon is installed and enabled, so you keep a log of who changed what.",
        ),
        &["auditd"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(rules_module()), Box::new(daemon())]
}
