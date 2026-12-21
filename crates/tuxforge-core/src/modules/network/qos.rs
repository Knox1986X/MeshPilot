//! `qos` — traffic shaping so downloads do not ruin latency.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const QOS_UNIT: &str = "/etc/systemd/system/tuxforge-qos.service";

pub struct QosModule {
    meta: ModuleMeta,
}

impl QosModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "qos",
                "Traffic shaping",
                "Applies fq_codel/Cake style queueing on the default interface so a big \
                 download does not add 200 ms of latency to everything else.",
                Category::Network,
                RiskLevel::Medium,
            )
            .explain(
                "Bufferbloat is why a game lags while a Steam download runs. CoDel-based \
                 queueing drops the minimum number of packets needed to keep the queue \
                 short, which keeps latency low without hurting throughput.",
            ),
        }
    }

    fn default_interface(ctx: &SystemContext) -> Option<String> {
        let route = ctx.paths.read("/proc/net/route")?;
        route.lines().skip(1).find_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            // destination 00000000 == default route
            (fields.len() > 1 && fields[1] == "00000000").then(|| fields[0].to_string())
        })
    }

    fn unit(interface: &str) -> String {
        managed_header("qos", "Latency-friendly queueing (TuxForge)") +
            &format!(
                "[Unit]\nDescription=TuxForge traffic shaping on {interface}\nAfter=network-online.target\nWants=network-online.target\n\n\
                 [Service]\nType=oneshot\nRemainAfterExit=yes\n\
                 ExecStart=/sbin/tc qdisc replace dev {interface} root fq_codel\n\
                 ExecStop=/sbin/tc qdisc del dev {interface} root\n\n\
                 [Install]\nWantedBy=multi-user.target\n"
            )
    }
}

impl Default for QosModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for QosModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let interface = Self::default_interface(ctx);
        let mut result = ScanResult::new(0);
        result.details.insert(
            "interface".into(),
            interface.clone().unwrap_or_else(|| "unknown".into()),
        );
        result
            .details
            .insert("tc".into(), ctx.executor.program_exists("tc").to_string());
        result
            .details
            .insert("unit".into(), ctx.paths.exists(QOS_UNIT).to_string());

        match &interface {
            None => result.findings.push(Finding::info(
                "no default route",
                "Traffic shaping needs an interface with a default route.",
                "none",
                "wlan0/eth0",
            )),
            Some(interface) => {
                let current = ctx
                    .paths
                    .read_trimmed(format!("/sys/class/net/{interface}/qdisc"))
                    .unwrap_or_default();
                result.details.insert("qdisc".into(), current);
                if !ctx.paths.exists(QOS_UNIT) {
                    result.findings.push(Finding::info(
                        "no traffic shaping configured",
                        "Downloads can add hundreds of milliseconds of latency.",
                        "default pfifo_fast",
                        "fq_codel root qdisc",
                    ));
                }
            }
        }
        result.score = if ctx.paths.exists(QOS_UNIT) { 100 } else { 50 };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let Some(interface) = Self::default_interface(ctx) else {
            return Ok(result.with_message("no default route — nothing to shape"));
        };
        result.backup_id =
            ctx.snapshot_for(dry_run, self.meta.id, "traffic shaping unit", &[QOS_UNIT.to_string()])?;
        ctx.write_file_for(dry_run, self.meta.id, QOS_UNIT, &Self::unit(&interface))?;
        if !dry_run {
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager"))
                .await;
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("enable", "tuxforge-qos").arg("--now"))
                .await;
        }
        result.changes.push(AppliedChange::new(
            ChangeKind::Service,
            "tuxforge-qos.service",
            format!("fq_codel root qdisc on {interface}"),
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        if !ctx.dry_run {
            let _ = ctx
                .run(
                    self.meta.id,
                    ctx.systemctl("disable", "tuxforge-qos").arg("--now"),
                )
                .await;
        }
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn module() -> QosModule {
    QosModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
