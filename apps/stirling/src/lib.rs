//! Composition root for the Stirling classroom application and its native tools.
pub use stirling_engine as thermal;
pub use stirling_experiment as experiment;
#[cfg(not(target_arch = "wasm32"))]
pub use stirling_experiment::physics;
pub use stirling_experiment::quantities;
pub use stirling_inspector::panels;
pub use stirling_lesson::catalog;
pub use stirling_lesson::playback as player;
pub use stirling_scene::{Pose, interaction, scene, steel_wool};
#[cfg(target_arch = "wasm32")]
mod application;
#[cfg(any(target_arch = "wasm32", test))]
mod svg_panel;
#[cfg(target_arch = "wasm32")]
pub use application::start;
#[cfg(target_arch = "wasm32")]
mod browser_benchmark;
#[cfg(target_arch = "wasm32")]
mod canvas;
#[cfg(target_arch = "wasm32")]
mod inspector_layout;
#[cfg(target_arch = "wasm32")]
mod runtime;

#[cfg(target_arch = "wasm32")]
mod localization;
#[cfg(target_arch = "wasm32")]
mod webmcp;
