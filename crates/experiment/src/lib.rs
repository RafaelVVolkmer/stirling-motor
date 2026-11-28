//! Experiment commands, physical observations, replay, and tabular export.
mod checkpoint_format;
mod cycle_meter;
mod experiment;
/// The nominal warm-up is fully determined by the solver and regenerated with it.
fn prepared_engine() -> stirling_engine::Engine {
    use std::sync::OnceLock;
    use stirling_engine::Engine;
    static PREPARED: OnceLock<Engine> = OnceLock::new();
    PREPARED
        .get_or_init(|| {
            let saved: checkpoint_format::SavedEngine =
                serde_json::from_slice(include_bytes!(concat!(env!("OUT_DIR"), "/prepared.json")))
                    .unwrap();
            Engine::resume(Default::default(), saved.0).expect("valid built-in preparation")
        })
        .clone()
}

mod history;
pub use experiment::*;
pub use history::History;
#[cfg(not(target_arch = "wasm32"))]
pub mod physics;
pub mod quantities;
