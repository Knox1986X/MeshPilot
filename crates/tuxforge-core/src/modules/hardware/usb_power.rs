//! `usb_power` — USB autosuspend for battery life.

use crate::modules::helpers::{ConfigFileModule, ModuleMeta};
use crate::modules::traits::{Category, Module, RiskLevel};

pub const UDEV_RULE: &str = "/etc/udev/rules.d/50-tuxforge-usb-autosuspend.rules";

pub fn render(_ctx: &crate::SystemContext) -> String {
    crate::modules::helpers::managed_header("usb_power", "USB autosuspend (TuxForge)")
        + "# Let the kernel suspend idle USB devices after 2 s.\n\
           ACTION==\"add\", SUBSYSTEM==\"usb\", TEST==\"power/control\", ATTR{power/control}=\"auto\"\n\
           ACTION==\"add\", SUBSYSTEM==\"usb\", TEST==\"power/autosuspend_delay_ms\", ATTR{power/autosuspend_delay_ms}=\"2000\"\n\
           \n\
           # Never suspend input devices or hubs — that causes missed keystrokes.\n\
           ACTION==\"add\", SUBSYSTEM==\"usb\", ATTR{bInterfaceClass}==\"03\", ATTR{power/control}=\"on\"\n\
           ACTION==\"add\", SUBSYSTEM==\"usb\", ATTR{bDeviceClass}==\"09\", ATTR{power/control}=\"on\"\n"
}

pub fn module() -> ConfigFileModule {
    ConfigFileModule::new(
        ModuleMeta::new(
            "usb_power",
            "USB autosuspend",
            "Powers down idle USB devices after two seconds, except mice, keyboards and \
             hubs.",
            Category::Power,
            RiskLevel::Low,
        )
        .explain(
            "An idle USB device can cost 1–2 W. Autosuspend saves that on battery, but \
             blanket-enabling it is why people get missed keystrokes — hence the explicit \
             exceptions for input devices.",
        ),
        UDEV_RULE,
        render,
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(module())]
}
