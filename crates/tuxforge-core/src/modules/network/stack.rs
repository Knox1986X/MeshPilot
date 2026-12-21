//! `stack` — TCP/IP stack tuning (BBR, Fast Open, buffers, MTU probing).

use crate::modules::helpers::{ModuleMeta, SysctlModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn module() -> SysctlModule {
    SysctlModule::new(
        ModuleMeta::new(
            "stack",
            "TCP/IP stack",
            "Enables BBR with fq, TCP Fast Open, larger buffers and MTU probing.",
            Category::Network,
            RiskLevel::Low,
        )
        .explain(
            "BBR does not rely on loss as a congestion signal, so downloads stay fast \
             on Wi-Fi and long-distance links. fq keeps latency low while the link is \
             saturated, TCP Fast Open removes a round-trip, and MTU probing fixes the \
             classic 'some sites hang' black-hole problem.",
        ),
        "network",
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
