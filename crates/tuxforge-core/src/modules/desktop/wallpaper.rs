//! `wallpaper` — a generated, low-distraction wallpaper set.

use async_trait::async_trait;

use crate::error::Result;
use crate::modules::helpers::managed_header;
use crate::modules::traits::{
    AppliedChange, ApplyResult, Category, ChangeKind, Finding, Module, ModuleMeta, RiskLevel,
    ScanResult, Suggestion,
};
use crate::SystemContext;

pub const WALLPAPER: &str = "/usr/share/backgrounds/tuxforge-gradient.svg";

/// A small SVG gradient — no binary assets in the repository.
pub fn gradient_svg() -> String {
    let _ = managed_header("wallpaper", "TuxForge wallpaper");
    String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- TuxForge wallpaper — generated, GPL-3.0. -->\n",
    ) + r##"
<svg xmlns="http://www.w3.org/2000/svg" width="3840" height="2160" viewBox="0 0 3840 2160">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#0b1220"/>
      <stop offset="55%" stop-color="#0f1b2d"/>
      <stop offset="100%" stop-color="#0a3b45"/>
    </linearGradient>
    <radialGradient id="glow" cx="0.22" cy="0.18" r="0.55">
      <stop offset="0%" stop-color="#06b6d4" stop-opacity="0.35"/>
      <stop offset="100%" stop-color="#06b6d4" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="3840" height="2160" fill="url(#bg)"/>
  <rect width="3840" height="2160" fill="url(#glow)"/>
  <g stroke="#22d3ee" stroke-opacity="0.10" stroke-width="2">
    <path d="M0 1620 L3840 1220"/>
    <path d="M0 1780 L3840 1380"/>
    <path d="M0 1940 L3840 1540"/>
  </g>
</svg>
"##
}

pub struct WallpaperModule {
    meta: ModuleMeta,
}

impl WallpaperModule {
    pub fn new() -> Self {
        Self {
            meta: ModuleMeta::new(
                "wallpaper",
                "Wallpaper",
                "Installs a matching dark gradient wallpaper and explains how to apply it \
                 for your desktop.",
                Category::Desktop,
                RiskLevel::Low,
            )
            .explain(
                "Bright wallpapers drive the compositor's blur effect and hurt OLED battery \
                 life. This gradient matches the TuxForge accent colour, so the desktop and \
                 the app look like one product.",
            ),
        }
    }
}

impl Default for WallpaperModule {
    fn default() -> Self {
        Self::new()
    }
}


#[async_trait]
impl Module for WallpaperModule {
    fn meta(&self) -> &ModuleMeta {
        &self.meta
    }

    async fn scan(&self, ctx: &SystemContext) -> Result<ScanResult> {
        let present = ctx.paths.exists(WALLPAPER);
        let mut result = ScanResult::new(if present { 100 } else { 0 });
        result
            .details
            .insert("wallpaper".into(), WALLPAPER.to_string());
        if !present {
            result.findings.push(Finding::info(
                "TuxForge wallpaper is not installed",
                "A dark gradient that matches the app.",
                "absent",
                WALLPAPER.to_string(),
            ));
            result.suggestions.push(
                Suggestion::new(
                    "set-wallpaper",
                    "Install the wallpaper",
                    "Then set it with your desktop's own settings tool.",
                )
                .with_command("gsettings set org.gnome.desktop.background picture-uri file:///usr/share/backgrounds/tuxforge-gradient.svg"),
            );
        }
        result.recompute_status();
        Ok(result)
    }

    async fn apply(&self, ctx: &SystemContext, dry_run: bool) -> Result<ApplyResult> {
        let mut result = ApplyResult::new(dry_run);
        result.backup_id = ctx.snapshot_for(
            dry_run,
            self.meta.id,
            "wallpaper",
            &[WALLPAPER.to_string()],
        )?;
        ctx.write_file_for(dry_run, self.meta.id, WALLPAPER, &gradient_svg())?;
        result.changes.push(AppliedChange::new(
            ChangeKind::File,
            WALLPAPER,
            "dark gradient wallpaper installed",
        ));
        Ok(result)
    }

    async fn rollback(&self, ctx: &SystemContext, backup_id: &str) -> Result<()> {
        ctx.backups.restore(backup_id, &ctx.paths).map(|_| ())
    }
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(WallpaperModule::new())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_is_valid_xml_shape() {
        let svg = gradient_svg();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
        assert!(svg.contains("#06b6d4"));
    }
}
