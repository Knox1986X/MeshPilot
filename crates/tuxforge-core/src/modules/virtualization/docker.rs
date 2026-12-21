//! `docker` — container runtime and log rotation.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const DAEMON_JSON: &str = "/etc/docker/daemon.json";

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "docker",
            "Container runtime",
            "Docker Engine with Compose.",
            Category::Virtualization,
            RiskLevel::Low,
        )
        .explain(
            "Docker Engine and Compose come from the distribution repository. The daemon config only caps log growth at 10 MB times three unless you already set a data-root.",
        ),
        &["docker", "docker_compose"],
    )
}

pub fn daemon_config(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("docker_config", "Docker daemon (TuxForge)")
        + r#"{
  "log-driver": "json-file",
  "log-opts": { "max-size": "10m", "max-file": "3" },
  "data-root": "/var/lib/docker",
  "live-restore": true,
  "default-address-pools": [
    { "base": "172.31.0.0/16", "size": 24 }
  ]
}
"#
}

pub fn config() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "docker_config",
            "Docker daemon config",
            "Rotates container logs at 30 MB, enables live-restore and avoids the default \
             172.17 address pool conflicts.",
            Category::Virtualization,
            RiskLevel::Low,
        )
        .explain(
            "Docker logs are unbounded by default — a chatty container can fill a laptop's \
             disk in a day. The 172.17 pool also collides with many corporate VPNs, so \
             TuxForge moves it out of the way.",
        ),
        DAEMON_JSON,
        daemon_config,
    )
    .with_reload("docker")
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(config())]
}
