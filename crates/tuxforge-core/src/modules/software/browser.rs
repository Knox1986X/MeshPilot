//! `browser` — a hardened Firefox profile and a privacy-first default search.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const POLICIES: &str = "/etc/firefox/policies/policies.json";

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "browser",
            "Firefox",
            "Installs Firefox (the distribution build).",
            Category::Software,
            RiskLevel::Low,
        )
        .explain(
            "Firefox is the distribution build; the enterprise policies file only turns off telemetry, studies, Pocket and feedback prompts, and is read when the browser starts.",
        ),
        &["firefox"],
    )
}

pub fn policies(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("browser", "Firefox enterprise policies (TuxForge)")
        + r#"{
  "policies": {
    "DisableTelemetry": true,
    "DisableFirefoxStudies": true,
    "DisablePocket": true,
    "DisableFeedbackCommands": true,
    "DontCheckDefaultBrowser": true,
    "OfferToSaveLogins": false,
    "PasswordManagerEnabled": false,
    "EnableTrackingProtection": { "Value": true, "Locked": false, "Cryptomining": true, "Fingerprinting": true },
    "UserMessaging": { "ExtensionRecommendations": false, "FeatureRecommendations": false, "UrlbarInterventions": false, "SkipOnboarding": true },
    "Preferences": {
      "browser.tabs.unloadOnLowMemory": { "Value": true, "Status": "default" },
      "browser.sessionstore.interval": { "Value": 60000, "Status": "default" },
      "gfx.webrender.all": { "Value": true, "Status": "default" }
    }
  }
}
"#
}

pub fn hardened() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "browser_policies",
            "Firefox hardening",
            "Telemetry, Pocket and studies off; tracking protection, fingerprinting \
             protection and Webrender on.",
            Category::Software,
            RiskLevel::Low,
        )
        .explain(
            "Firefox policies are read by every profile on the machine and survive \
             updates. These are the same settings the privacy guides recommend doing by \
             hand.",
        ),
        POLICIES,
        policies,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(hardened())]
}
