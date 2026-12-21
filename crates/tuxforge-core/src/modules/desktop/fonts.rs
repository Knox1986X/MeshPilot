//! `fonts` — Inter, JetBrains Mono and a fontconfig stack that looks sharp.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const FONTCONF: &str = "/etc/fonts/conf.d/99-tuxforge-rendering.conf";

pub fn packages() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "fonts",
            "Fonts",
            "Inter for the UI, JetBrains Mono for code and Noto Color Emoji, so nothing \
             falls back to a bitmap font.",
            Category::Desktop,
            RiskLevel::Low,
        )
        .explain(
            "Inter and JetBrains Mono come from official distro packages and Noto Color Emoji stops emoji from falling back to monochrome bitmaps; the fontconfig file only adds fallbacks, it never removes yours.",
        ),
        &["fonts"],
    )
}

pub fn rendering(_ctx: &crate::SystemContext) -> String {
    let header = crate::modules::helpers::managed_header("fonts", "Font rendering (TuxForge)");
    let mut out = String::from("<?xml version=\"1.0\"?>\n");
    out.push_str(&header);
    out.push_str(
        "<!DOCTYPE fontconfig SYSTEM \"fonts.dtd\">\n\
         <fontconfig>\n\
         \t<match target=\"font\">\n\
         \t\t<edit name=\"antialias\" mode=\"assign\"><bool>true</bool></edit>\n\
         \t\t<edit name=\"hinting\" mode=\"assign\"><const>hintslight</const></edit>\n\
         \t\t<edit name=\"rgba\" mode=\"assign\"><const>rgb</const></edit>\n\
         \t\t<edit name=\"lcdfilter\" mode=\"assign\"><const>lcddefault</const></edit>\n\
         \t</match>\n\
         \t<alias><family>sans-serif</family><prefer><family>Inter</family></prefer></alias>\n\
         \t<alias><family>monospace</family><prefer><family>JetBrains Mono</family></prefer></alias>\n\
         </fontconfig>\n",
    );
    out
}

pub fn rendering_module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "font_rendering",
            "Font rendering",
            "Subpixel RGB antialiasing with slight hinting, Inter as the default UI \
             font.",
            Category::Desktop,
            RiskLevel::Low,
        )
        .explain(
            "Default fontconfig on many distributions uses grayscale antialiasing on LCD \
             panels, which looks blurry. hintslight + rgb is what macOS and Windows do.",
        ),
        FONTCONF,
        rendering,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(packages()), Box::new(rendering_module())]
}
