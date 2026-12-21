//! `sandbox` — firejail availability and a handful of safe profiles.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const FIREJAIL_CONF: &str = "/etc/firejail/tuxforge-browser.profile";

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "sandbox",
            "Sandboxing",
            "Installs firejail and bubblewrap for running untrusted applications with \
             reduced privileges.",
            Category::Security,
            RiskLevel::Medium,
        )
        .explain(
            "firejail wraps a program in its own namespace with a private home \
             directory, so a malicious PDF or a browser exploit cannot read your SSH \
             keys. bubblewrap is the same idea used by Flatpak.",
        ),
        &["firejail", "bubblewrap"],
    )
}

pub fn profile(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("sandbox", "Hardened browser profile (TuxForge)")
        + "# Use with: firejail --profile=tuxforge-browser firefox\n\
           private-dev\n\
           private-tmp\n\
           nosound\n\
           nodbus\n\
           caps.drop all\n\
           seccomp\n\
           netfilter\n\
           nonewprivs\n\
           noroot\n\
           protocol unix,inet,inet6\n\
           machine-id\n"
}

pub fn profile_module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "sandbox_profile",
            "Browser sandbox profile",
            "A firejail profile for browsers: private /dev, no D-Bus, no new privileges.",
            Category::Security,
            RiskLevel::Low,
        )
        .explain(
            "The firejail profile is a managed file used by the browsers it lists: private /dev, no session D-Bus, no new privileges. Any existing profile is backed up before the file is written.",
        ),
        FIREJAIL_CONF,
        profile,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(profile_module())]
}
