//! `codecs` — multimedia codecs, VA-API and the PipeWire stack.

use crate::modules::helpers::{ModuleMeta, PackageSetModule};
use crate::modules::traits::{Category, Module, RiskLevel};

pub fn multimedia() -> PackageSetModule {
    PackageSetModule::new(
        ModuleMeta::new(
            "codecs",
            "Multimedia codecs",
            "H.264/H.265 decoders, restricted extras, VA-API hardware decoding and \
             PipeWire.",
            Category::Software,
            RiskLevel::Low,
        )
        .explain(
            "Without the 'bad' and 'ugly' GStreamer plugins half the web refuses to play. \
             VA-API moves decoding to the GPU, which can double laptop battery life while \
             watching video.",
        ),
        &["codecs", "vaapi", "pipewire"],
    )
}

pub fn modules() -> Vec<Box<dyn Module>> {
    vec![Box::new(multimedia())]
}
