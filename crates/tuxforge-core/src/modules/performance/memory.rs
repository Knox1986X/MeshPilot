//! `memory` — hardware aware swappiness and cache pressure.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::{managed_header, normalise, read_sysctl, ratio_score};
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult,
};
use crate::SystemContext;

pub const CONFIG_PATH: &str = "/etc/sysctl.d/90-tuxforge-memory.conf";

pub struct MemoryModule {
    meta: ModuleMeta,
}

impl MemoryModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "memory",
                "Memory management",
                "Balances swappiness and cache pressure against the installed RAM \
                 and the presence of swap/zram.",
                Category::Performance,
                RiskLevel::Low,
            )
            .explain(
                "Swapping too eagerly is the single biggest cause of desktop \
                 stutter. TuxForge picks swappiness from the amount of RAM and \
                 whether you have swap or zram at all, instead of copying '10' \
                 from a blog post onto a 2 GB laptop.",
            ),
        }
    }

    /// Recommended swappiness for this machine.
    pub fn recommended_swappiness(ctx: &SystemContext) -> u8 {
        let ram_gib = ctx.hardware.ram_gib();
        let has_swap = ctx.hardware.memory.swap_total_kb > 0 || ctx.hardware.memory.zram_devices > 0;
        if !has_swap {
            return 10;
        }
        match ram_gib {
            r if r >= 16.0 => 10,
            r if r >= 8.0 => 20,
            r if r >= 4.0 => 40,
            _ => 60,
        }
    }

    fn render(&self, ctx: &SystemContext) -> String {
        let swappiness = Self::recommended_swappiness(ctx);
        // min_free_kbytes ≈ 1 % of RAM, clamped to a sane window.
        let min_free = ((ctx.hardware.memory.total_kb / 100) as u32).clamp(16_384, 262_144);
        let mut out = managed_header("memory", "Memory management (TuxForge)");
        out.push_str(&format!(
            "# RAM: {:.1} GiB, swap: {} KiB, zram devices: {}\n\n",
            ctx.hardware.ram_gib(),
            ctx.hardware.memory.swap_total_kb,
            ctx.hardware.memory.zram_devices
        ));
        out.push_str(&format!(
            "# Prefer keeping anonymous pages in RAM.\nvm.swappiness = {swappiness}\n\n"
        ));
        out.push_str(
            "# Keep dentry/inode caches while memory pressure is low.\nvm.vfs_cache_pressure = 50\n\n",
        );
        out.push_str(&format!(
            "# Emergency pool sized from RAM so allocation bursts do not stall.\nvm.min_free_kbytes = {min_free}\n\n"
        ));
        out.push_str("# Flush dirty pages in the background sooner.\nvm.dirty_ratio = 15\nvm.dirty_background_ratio = 5\n");
        out
    }
}

impl Default for MemoryModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for MemoryModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let desired = Self::recommended_swappiness(ctx);
        let live = read_sysctl(ctx, "vm.swappiness")
            .and_then(|value| value.trim().parse::<u8>().ok())
            .unwrap_or(60);
        let cache_pressure = read_sysctl(ctx, "vm.vfs_cache_pressure")
            .and_then(|value| value.trim().parse::<u32>().ok())
            .unwrap_or(100);

        let mut result = ScanResult::new(0);
        result.details.insert("vm.swappiness".into(), live.to_string());
        result
            .details
            .insert("vm.vfs_cache_pressure".into(), cache_pressure.to_string());
        result
            .details
            .insert("swap".into(), format!("{} KiB", ctx.hardware.memory.swap_total_kb));
        result.details.insert("ram".into(), format!("{:.1} GiB", ctx.hardware.ram_gib()));

        result.findings.push(Finding::info(
            format!("vm.swappiness = {live}"),
            format!(
                "With {:.1} GiB of RAM the recommended value is {desired}.",
                ctx.hardware.ram_gib()
            ),
            live.to_string(),
            desired.to_string(),
        ));
        if cache_pressure > 60 {
            result.findings.push(Finding::warning(
                "vm.vfs_cache_pressure is high",
                "The kernel reclaims dentry/inode caches aggressively, which causes \
                 repeated stat() calls to hit the disk.",
                cache_pressure.to_string(),
                "50".to_string(),
            ));
        }
        let good = (live as i16 - desired as i16).unsigned_abs() <= 10 && cache_pressure <= 60;
        result.score = if good { 100 } else { ratio_score(1, 2) };
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        let contents = self.render(ctx);
        if ctx
            .paths
            .read(CONFIG_PATH)
            .map(|current| normalise(&current) == normalise(&contents))
            .unwrap_or(false)
        {
            return Ok(result.with_message("already applied"));
        }
        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            "memory tuning",
            &[CONFIG_PATH.to_string()],
        )?;
        ctx.write_file_for(dry_run, self.meta.id, CONFIG_PATH, &contents)?;
        if !dry_run {
            ctx.run_checked(
                self.meta.id,
                crate::executor::Command::new("sysctl")
                    .arg("--system")
                    .sudo(true)
                    .describe("sysctl --system"),
            )
            .await?;
        }
        result.changes.push(AppliedChange::new(
            ChangeKind::Sysctl,
            CONFIG_PATH,
            format!(
                "swappiness {} → {}",
                read_sysctl(ctx, "vm.swappiness").unwrap_or_else(|| "?".into()),
                Self::recommended_swappiness(ctx)
            ),
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths)?;
        if !ctx.dry_run {
            let _ = ctx
                .run(
                    self.meta.id,
                    crate::executor::Command::new("sysctl")
                        .arg("--system")
                        .sudo(true),
                )
                .await;
        }
        Ok(())
    }
}

/// Convenience constructor used by the registry.
pub fn module() -> MemoryModule {
    MemoryModule::new()
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
