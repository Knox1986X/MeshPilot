//! `zram` — compressed swap in RAM (zram-generator / zram-tools).

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const GENERATOR_CONF: &str = "/etc/systemd/zram-generator.conf";

pub struct ZramModule {
    meta: ModuleMeta,
    percent: u8,
}

impl ZramModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "zram",
                "zram swap",
                "Creates a compressed swap device in RAM, which makes laptops with \
                 small SSDs much more responsive under memory pressure.",
                Category::Performance,
                RiskLevel::Medium,
            )
            .explain(
                "zram compresses swapped pages instead of writing them to disk, so \
                 swapping costs CPU time instead of SSD wear and I/O latency. \
                 TuxForge allocates 25–50 % of RAM depending on the machine type.",
            ),
            percent: 25,
        }
    }

    pub fn with_percent(mut self, percent: u8) -> Self {
        self.percent = percent.clamp(10, 100);
        self
    }

    pub fn render(&self, ctx: &SystemContext) -> String {
        let mut out = managed_header("zram", "zram swap (TuxForge)");
        out.push_str(&format!(
            "# {} of {:.1} GiB RAM\n",
            self.percent,
            ctx.hardware.ram_gib()
        ));
        out.push_str("[zram0]\n");
        out.push_str(&format!("zram-size = ram / {}\n", 100 / self.percent.max(1)));
        out.push_str("compression-algorithm = zstd\n");
        out.push_str("swap-priority = 100\n");
        out
    }
}

impl Default for ZramModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for ZramModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let devices = ctx.hardware.memory.zram_devices;
        let config_exists = ctx.paths.exists(GENERATOR_CONF)
            || ctx.paths.exists("/etc/systemd/zram-generator.conf.d/50-tuxforge.conf")
            || ctx.paths.exists("/etc/default/zramswap");
        let mut result = ScanResult::new(0);
        result.details.insert("zram devices".into(), devices.to_string());
        result
            .details
            .insert("config present".into(), config_exists.to_string());

        if devices == 0 {
            result.findings.push(Finding::warning(
                "zram is not active",
                "No /dev/zram* device exists, so swap traffic goes to disk.",
                "0 devices",
                format!("zram0 with {}% of RAM", self.percent),
            ));
        }
        if !config_exists {
            result.findings.push(Finding::info(
                "zram is not persistent",
                "zram exists only for this boot because no generator config was found.",
                "no config",
                GENERATOR_CONF.to_string(),
            ));
        }
        result.score = match (devices > 0, config_exists) {
            (true, true) => 100,
            (true, false) => 60,
            _ => 0,
        };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let contents = self.render(ctx);

        // zram-generator is a tiny daemon-less binary; install it when missing.
        let packages = ctx.package_manager.resolve("zram_tools");
        let mut installed_now = Vec::new();
        for package in &packages {
            if !ctx.package_manager.is_installed(package).await.unwrap_or(false) {
                installed_now.push(package.clone());
            }
        }

        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            "zram generator configuration",
            &[GENERATOR_CONF.to_string()],
        )?;

        if !installed_now.is_empty() {
            if dry_run {
                result
                    .messages
                    .push(format!("would install: {}", installed_now.join(" ")));
            } else {
                ctx.package_manager.install(&installed_now).await?;
                if let Some(id) = &result.backup_id {
                    ctx.backups.note_packages(id, &installed_now)?;
                }
            }
        }

        ctx.write_file_for(dry_run, self.meta.id, GENERATOR_CONF, &contents)?;
        if !dry_run {
            let _ = ctx
                .run_checked(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager"))
                .await;
        }
        result.requires_reboot = true;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            GENERATOR_CONF,
            format!("zram0 = {}% of RAM with zstd", self.percent),
        ));
        result
            .messages
            .push("a reboot (or 'systemctl start systemd-zram-setup@zram0.service') activates the device".into());
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if !ctx.dry_run {
            let _ = ctx
                .run(self.meta.id, ctx.systemctl("daemon-reload", "--no-pager"))
                .await;
        }
        Ok(())
    }
}

/// `zram` uses the profile percentage when one is given.
pub fn module_with_percent(percent: u8) -> ZramModule {
    ZramModule::new().with_percent(percent)
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(ZramModule::new())]
}
