//! `dpi_bypass` — zapret-based DPI circumvention.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const ZAPRET_CONF: &str = "/etc/tuxforge/zapret.conf";
pub const ZAPRET_UNIT: &str = "/etc/systemd/system/tuxforge-zapret.service";

pub struct DpiBypassModule {
    meta: ModuleMeta,
}

impl DpiBypassModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "dpi_bypass",
                "DPI bypass (zapret)",
                "Detects zapret/nfqws, installs it when the distribution packages it \
                 and writes a conservative configuration.",
                Category::Network,
                RiskLevel::High,
            )
            .explain(
                "Some ISPs inspect TLS handshakes and throttle or block sites. zapret \
                 splits and re-fragments the first packets just enough to defeat that \
                 inspection while keeping the connection standards compliant. It is \
                 installed as its own service, so disabling it restores plain \
                 networking instantly.",
            ),
        }
    }

    fn configured(ctx: &SystemContext) -> bool {
        ctx.paths.exists(ZAPRET_CONF) && ctx.paths.exists("/usr/bin/nfqws")
    }

    fn configuration() -> String {
        managed_header("dpi_bypass", "zapret / nfqws configuration (TuxForge)") +
            "# Conservative defaults: split TLS ClientHello at the SNI, desync with\n\
             # a first-segment split and a 2-packet window. Tune per ISP if needed.\n\
             NFQWS_ARGS=\"--dpi-desync=fake,split2 --dpi-desync-ttl=3 --dpi-desync-fooling=md5sig --dpi-desync-split-pos=sniext+1\"\n\
             QUEUE_NUM=200\n\
             INTERFACE=auto\n"
    }

    fn unit(exec: &str) -> String {
        managed_header("dpi_bypass", "zapret service (TuxForge)") +
            &format!(
                "[Unit]\nDescription=TuxForge DPI bypass (zapret)\nAfter=network-online.target\nWants=network-online.target\n\n\
                 [Service]\nType=simple\nEnvironmentFile={ZAPRET_CONF}\nExecStart={exec} --qnum=${{QUEUE_NUM}} $NFQWS_ARGS\nRestart=on-failure\n\n\
                 [Install]\nWantedBy=multi-user.target\n"
            )
    }
}

#[async_trait]
impl Module for DpiBypassModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let nfqws = ctx.executor.program_exists("nfqws");
        let unit_active = ctx.unit_active("tuxforge-zapret").await.unwrap_or(false);
        let mut result = ScanResult::new(0);
        result.details.insert("nfqws".into(), nfqws.to_string());
        result
            .details
            .insert("service active".into(), unit_active.to_string());

        if !nfqws {
            result.findings.push(Finding::info(
                "zapret is not installed",
                "Only relevant if your ISP interferes with traffic.",
                "absent",
                "nfqws installed",
            ));
        } else if !unit_active {
            result.findings.push(Finding::warning(
                "zapret is installed but not running",
                "The service must be active for the bypass to apply.",
                "inactive",
                "active",
            ));
        }
        result.score = match (nfqws, unit_active) {
            (true, true) => 100,
            (true, false) => 40,
            _ => 70,
        };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let packages = ctx.package_manager.resolve("zapret");
        let mut to_install = Vec::new();
        for package in &packages {
            if !ctx.package_manager.is_installed(package).await.unwrap_or(false) {
                to_install.push(package.clone());
            }
        }

        if ctx.executor.program_exists("nfqws") || !to_install.is_empty() {
            result.backup_id = ctx.snapshot_for(
                dry_run,
                self.meta.id,
                "zapret configuration",
                &[ZAPRET_CONF.to_string(), ZAPRET_UNIT.to_string()],
            )?;
            if !to_install.is_empty() && !dry_run {
                ctx.package_manager.install(&to_install).await?;
                if let Some(id) = &result.backup_id {
                    ctx.backups.note_packages(id, &to_install)?;
                }
            }
            ctx.write_file_for(dry_run, self.meta.id, ZAPRET_CONF, &Self::configuration())?;
            ctx.write_file_for(dry_run, self.meta.id, ZAPRET_UNIT, &Self::unit("/usr/bin/nfqws"))?;
            if !dry_run {
                let _ = ctx
                    .run_checked(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager"))
                    .await;
                let _ = ctx
                    .run_checked(self.meta.id, ctx.systemctl("enable", "tuxforge-zapret").arg("--now"))
                    .await;
            }
            result.changes.push(AppliedChange::new(
                ChangeKind::File,
                ZAPRET_CONF,
                "zapret configuration written",
            ));
            result.changes.push(AppliedChange::new(
                ChangeKind::Service,
                "tuxforge-zapret.service",
                "service enabled",
            ));
        } else {
            result.messages.push(
                "zapret is not packaged for this distribution. Build it from source:\n  git clone --depth 1 https://github.com/bol-van/zapret\n  cd zapret && ./install_bin.sh\n  then re-run: tuxforge apply --module dpi_bypass"
                    .into(),
            );
            result.messages.push(
                "TuxForge never compiles code from the network as root without asking.".into(),
            );
        }
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        if !ctx.dry_run {
            let _ = ctx
                .run(
                    self.meta.id,
                    ctx.systemctl("disable", "tuxforge-zapret").arg("--now"),
                )
                .await;
        }
        ctx.backups.restore(backup_id, &ctx.paths)?;
        Ok(())
    }
}

pub fn module() -> DpiBypassModule {
    DpiBypassModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
