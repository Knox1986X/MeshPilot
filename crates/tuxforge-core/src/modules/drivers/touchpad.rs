//! `touchpad` — libinput gestures and tap-to-click.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const XORG_CONF: &str = "/etc/X11/xorg.conf.d/30-tuxforge-touchpad.conf";

pub fn render(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("touchpad", "Touchpad (TuxForge)") +
        "Section \"InputClass\"\n\
         \tIdentifier \"tuxforge touchpad\"\n\
         \tMatchIsTouchpad \"on\"\n\
         \tDriver \"libinput\"\n\
         \tOption \"Tapping\" \"on\"\n\
         \tOption \"NaturalScrolling\" \"on\"\n\
         \tOption \"ScrollMethod\" \"twofinger\"\n\
         \tOption \"DisableWhileTyping\" \"on\"\n\
         \tOption \"AccelProfile\" \"adaptive\"\n\
         EndSection\n"
}

pub fn module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "touchpad",
            "Touchpad",
            "Two-finger scrolling, tap-to-click, natural scrolling and no accidental \
             clicks while typing (X11/libinput).",
            Category::Hardware,
            RiskLevel::Low,
        )
        .explain(
            "libinput defaults favour a mouse. This drop-in turns a touchpad into \
             something that behaves like a MacBook trackpad; on Wayland the compositor \
             settings take precedence, which TuxForge reports instead of fighting.",
        ),
        XORG_CONF,
        render,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
