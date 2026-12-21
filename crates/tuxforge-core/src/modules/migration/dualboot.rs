//! `dualboot` — bootloader entries and Windows time sync.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const CLOCK_RULE: &str = "/etc/udev/rules.d/90-tuxforge-windows-clock.rules";

/// Windows stores local time in the RTC; Linux stores UTC. This makes Linux follow
/// the hardware clock so both systems show the right time.
pub fn render(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("dualboot", "Dual-boot clock fix (TuxForge)")
        + "# Use local time in the RTC, like Windows does.\n\
           ACTION==\"add\", SUBSYSTEM==\"rtc\", ATTR{name}==\"rtc0\", SYMLINK+=\"rtc\", RUN+=\"/usr/bin/timedatectl set-local-rtc 1 --adjust-system-clock\"\n"
}

pub fn module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "dualboot",
            "Dual-boot clock",
            "Stops the clock jumping two hours when switching between Linux and Windows.",
            Category::Migration,
            RiskLevel::Low,
        )
        .explain(
            "Windows writes local time to the RTC, Linux writes UTC. Boot the other system and \
             the clock is off by your timezone. Making the RTC local-time is the least \
             invasive fix, and it is fully reversible.",
        ),
        CLOCK_RULE,
        render,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
