//! The Rust recording adapter runs as WebAssembly with deterministic physical time.
use stirling_ranim::{
    catalog::catalog,
    panels,
    player::{Manifest, PlayerState},
};
use wasm_bindgen::prelude::*;

/// Exercise the compiled recording adapter, guided stops and every catalog formula.
#[wasm_bindgen]
pub fn verify() {
    let clock = js_sys::Reflect::get(&js_sys::global(), &"performance".into())
        .unwrap()
        .unchecked_into::<web_sys::Performance>();
    let startup = recording_canvas::startup_metrics(|| clock.now());
    recording_canvas::real_backend_preserves_curves_and_reuses_background_paths_and_gradients();
    let mut report = recording_canvas::playback_metrics(|| clock.now());
    report["startup"] = startup;
    let mut player = PlayerState::new(Manifest::bundled().unwrap());
    let mut visited = 0;
    assert_eq!(catalog().parts.len(), 14);
    for (id, part) in &catalog().parts {
        player.selected = Some(id.clone());
        for i in 0..part.relations.len() {
            player.formula = Some(i);
            let (svg, _) = panels::inspector_svg(&player.request());
            assert!(svg.contains("data-experiment-chart="));
            assert!(svg.contains("data-cycle-chart="));
            visited += 1;
        }
    }
    assert_eq!(visited, 74);
    for (i, angle) in [
        0., 45., 90., 120., 150., 180., 210., 240., 270., 300., 330., 360.,
    ]
    .iter()
    .enumerate()
    {
        player.seek_chapter(i);
        assert!((player.angle() - angle).rem_euclid(360.) < 1.);
    }
    player.reset();
    let initial = player.request().reading.state.elapsed;
    player.toggle_run();
    for _ in 0..480 {
        player.advance(1. / 60.);
    }
    let end = player.request().reading.state.elapsed;
    assert!((end - initial - 0.4).abs() < 0.009);
    player.toggle_run();
    player.advance(1.);
    assert_eq!(player.request().reading.state.elapsed, end);
    let memory = wasm_bindgen::memory()
        .unchecked_into::<js_sys::WebAssembly::Memory>()
        .buffer();
    report["wasmLinearBytes"] = js_sys::Reflect::get(&memory, &"byteLength".into())
        .unwrap()
        .as_f64()
        .unwrap()
        .into();
    web_sys::console::log_1(&report.to_string().into());
}
