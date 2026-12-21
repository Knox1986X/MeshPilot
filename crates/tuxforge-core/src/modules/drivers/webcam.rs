//! `webcam` — UVC webcams and v4l2 tooling.

use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn tools() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "webcam",
            "Webcam support",
            "v4l-utils and libcamera for UVC and MIPI cameras.",
            Category::Hardware,
            RiskLevel::Low,
        )
        .explain(
            "Almost every USB webcam is UVC class, so the kernel driver is already \
             there; the user-space tools are what you need to set exposure, format and \
             verify the camera works.",
        ),
        &["v4l_utils"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(tools())]
}
