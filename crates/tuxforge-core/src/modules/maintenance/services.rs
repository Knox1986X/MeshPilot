//! `services` — bloat services that are usually installed but never needed.
//!
//! The module is deliberately conservative: a service is only reported (and only
//! disabled on request) when the `keep_if` condition in
//! `data/services_bloat.yaml` can be *proven* absent. Anything we cannot judge
//! stays enabled — a wrong "disable" is a broken desktop, a wrong "keep" is a
//! few megabytes of RAM.

use async_trait::async_trait;

use crate::data::{self, BloatService};
use crate::error::Result;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub struct ServicesModule {
    meta: ModuleMeta,
}

impl ServicesModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "services",
                "Bloat services",
                "Disables background services the machine does not need (printing, \
                 mDNS, telemetry, Bluetooth on desktops without an adapter).",
                Category::Maintenance,
                RiskLevel::Low,
            )
            .explain(
                "Every service in the list carries a `keep_if` condition. TuxForge only \
                 proposes a disable when that condition is provably false, and it never \
                 touches a unit that is not in data/services_bloat.yaml.",
            ),
        }
    }

    /// Units the module is willing to disable on this machine.
    pub fn candidates(ctx: &SystemContext) -> Vec<&'static BloatService> {
        data::services_bloat()
            .services
            .iter()
            .filter(|service| service.safe_to_disable && !must_keep(ctx, service))
            .collect()
    }

    async fn enabled_candidates(ctx: &SystemContext) -> Result<Vec<&'static BloatService>> {
        let mut enabled = Vec::new();
        for service in Self::candidates(ctx) {
            if ctx.unit_enabled(&service.name).await.unwrap_or(false) {
                enabled.push(service);
            }
        }
        Ok(enabled)
    }
}

impl Default for ServicesModule {
    fn default() -> Self {
        Self::new()
    }
}

/// True when the `keep_if` condition of a service still holds.
fn must_keep(ctx: &SystemContext, service: &BloatService) -> bool {
    match service.keep_if.as_str() {
        // Nothing to gain: the service is expected to stay on.
        "always" => true,
        // Printing only makes sense when a printer is configured.
        "no-printer" => printer_configured(ctx),
        "network-printer" => printer_configured(ctx),
        // Bluetooth is only worth keeping when the machine has an adapter.
        "has-bluetooth-hardware" => has_bluetooth(ctx),
        // Everything we cannot judge stays as it is.
        _ => true,
    }
}

fn printer_configured(ctx: &SystemContext) -> bool {
    let Some(contents) = ctx.paths.read("/etc/cups/printers.conf") else {
        return false;
    };
    contents.contains("<Printer ") || contents.contains("<DefaultPrinter ")
}

fn has_bluetooth(ctx: &SystemContext) -> bool {
    ctx.paths
        .list("/sys/class/bluetooth")
        .iter()
        .any(|entry| entry.rsplit('/').next().is_some_and(|name| name.starts_with("hci")))
}

#[async_trait]
impl Module for ServicesModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        if !ctx.distro.init.has_systemd() {
            return Ok(ScanResult::unsupported("systemd is not the init system"));
        }

        let mut result = ScanResult::new(100);
        let all = &data::services_bloat().services;
        if all.is_empty() {
            return Ok(ScanResult::unsupported("no service list available"));
        }

        let mut running = 0u32;
        let mut unneeded = 0u32;
        for service in all {
            let enabled = ctx.unit_enabled(&service.name).await.unwrap_or(false);
            let keep = must_keep(ctx, service);
            result.details.insert(
                service.name.clone(),
                if !enabled {
                    "disabled".to_string()
                } else if keep {
                    "enabled (needed)".to_string()
                } else {
                    "enabled (unused)".to_string()
                },
            );
            if !enabled {
                continue;
            }
            running += 1;
            if !keep && service.safe_to_disable {
                unneeded += 1;
                result.findings.push(
                    Finding::info(
                        format!("{} is running", service.name),
                        service.description.clone(),
                        "enabled".to_string(),
                        "disabled".to_string(),
                    )
                    .with_explain(service.reason.clone()),
                );
            }
        }

        result.score = if running == 0 {
            100
        } else {
            ((running - unneeded) * 100 / running) as u8
        };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        if !ctx.distro.init.has_systemd() {
            return Ok(result.with_message("systemd is not available"));
        }
        let targets = Self::enabled_candidates(ctx).await?;
        if targets.is_empty() {
            return Ok(result.with_message("no unused services found"));
        }
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "disabled services", &[])?;

        for service in targets {
            let command = ctx.systemctl("disable", &service.name).arg("--now");
            if let Err(err) = ctx.run_checked(self.meta.id, command).await {
                if !dry_run {
                    result.messages.push(format!("{}: {err}", service.name));
                    continue;
                }
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::Service,
                service.name.clone(),
                format!("disabled ({})", service.reason),
            ));
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, _backup_id: &str) -> Result<()> {
        for service in Self::candidates(ctx) {
            let _ = ctx
                .run(self.meta.id, ctx.systemctl("enable", &service.name).arg("--now"))
                .await;
        }
        Ok(())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(ServicesModule::new())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn every_entry_has_a_reason() {
        for service in &data::services_bloat().services {
            assert!(!service.name.is_empty(), "a service entry has no name");
            assert!(
                !service.reason.is_empty(),
                "{} has no reason",
                service.name
            );
            assert!(
                !service.keep_if.is_empty(),
                "{} has no keep_if condition",
                service.name
            );
        }
    }

    #[test]
    fn a_desktop_without_bluetooth_keeps_nothing_alive_for_it() {
        let (_dir, ctx) = testing::temp_system(testing::UBUNTU_OS_RELEASE);
        assert!(!has_bluetooth(&ctx), "a fixture root has no bluetooth adapter");
        assert!(!printer_configured(&ctx), "a fixture root has no printers");
        let candidates = ServicesModule::candidates(&ctx);
        assert!(
            candidates.iter().any(|service| service.name == "bluetooth"),
            "bluetooth should be a candidate without an adapter"
        );
        assert!(
            !candidates.iter().any(|service| service.keep_if == "always"),
            "'always' services must never be candidates"
        );
    }
}
