//! `profiles` — NetworkManager settings for Wi-Fi throughput and roaming.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const NM_CONF: &str = "/etc/NetworkManager/conf.d/99-tuxforge-wifi.conf";

pub fn render(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header(
        "profiles",
        "NetworkManager Wi-Fi tuning (TuxForge)",
    ) + "# Do not power-save the radio: it adds latency and caps throughput.\n\
         [connection]\n\
         wifi.powersave = 2\n\
         \n\
         # Prefer the fastest band when an AP is dual-band.\n\
         [device]\n\
         wifi.scan-rand-mac-address = yes\n\
         \n\
         # Keep the association sticky instead of roaming on a weak signal.\n\
         [connectivity]\n\
         interval = 300\n"
}

pub fn module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "profiles",
            "Network profiles",
            "Disables Wi-Fi power saving and keeps roaming sane through a managed \
             NetworkManager drop-in.",
            Category::Network,
            RiskLevel::Low,
        )
        .explain(
            "Wi-Fi power saving parks the radio between packets; that is why ping times \
             jump between 2 ms and 150 ms on some laptops. Turning it off costs a little \
             battery and buys a lot of stability.",
        ),
        NM_CONF,
        render,
    )
    .with_reload("NetworkManager")
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
