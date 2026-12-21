//! `xfce` — XFCE compositor and window-manager tweaks.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const XFWM: &str = "/etc/xdg/xfce4/xfconf/xfce-perchannel-xml/xfwm4.xml";

pub fn render(_ctx: &crate::SystemContext) -> String {
    let header = crate::modules::helpers::managed_header("xfce", "XFCE window manager (TuxForge)");
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&header);
    out.push_str(
        "<channel name=\"xfwm4\" version=\"1.0\">\n\
         \t<property name=\"use_compositing\" type=\"bool\" value=\"true\"/>\n\
         \t<property name=\"box_move\" type=\"bool\" value=\"false\"/>\n\
         \t<property name=\"box_resize\" type=\"bool\" value=\"false\"/>\n\
         \t<property name=\"cycle_preview\" type=\"bool\" value=\"false\"/>\n\
         \t<property name=\"snap_to_border\" type=\"bool\" value=\"true\"/>\n\
         \t<property name=\"snap_to_window\" type=\"bool\" value=\"true\"/>\n\
         \t<property name=\"double_click_action\" type=\"string\" value=\"maximize\"/>\n\
         </channel>\n",
    );
    out
}

pub fn module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "xfce",
            "XFCE window manager",
            "Compositing on (vsync), window snapping and double-click to maximise.",
            Category::Desktop,
            RiskLevel::Low,
        )
        .explain(
            "XFCE defaults to no snapping and no double-click maximise, which makes it \
             feel like 2011. Compositing on means tear-free video on most GPUs.",
        ),
        XFWM,
        render,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
