//! `cargo run --locked --release --example benchmark`
//! Native CPU benchmark; use browser tooling separately for frame/paint timing.
use std::{hint::black_box, time::Instant};
use stirling_ranim::{
    panels,
    player::{Manifest, PlayerState},
    scene::EngineScene,
};

fn percentile(times: &mut [f64], p: f64) -> f64 {
    times.sort_by(f64::total_cmp);
    times[((times.len() - 1) as f64 * p) as usize]
}
fn main() {
    let scene = EngineScene::bundled().unwrap();
    let mut player = PlayerState::new(Manifest::bundled().unwrap());
    player.toggle_run();
    for _ in 0..30 {
        player.advance(1. / 60.);
        let request = player.request();
        black_box(scene.physical_frame(
            request.angle_deg,
            stirling_scene::Pose::from(&request.reading),
        ));
        black_box(panels::inspector_svg(&request));
    }
    let mut evaluate = Vec::new();
    let mut panel = Vec::new();
    for i in 0..480 {
        player.advance(1. / 60.);
        player.selected = Some(if i % 2 == 0 { "gas" } else { "flywheel" }.into());
        let req = player.request();
        let start = Instant::now();
        black_box(scene.physical_frame(req.angle_deg, stirling_scene::Pose::from(&req.reading)));
        evaluate.push(start.elapsed().as_secs_f64() * 1000.);
        let start = Instant::now();
        black_box(panels::inspector_svg(&req));
        panel.push(start.elapsed().as_secs_f64() * 1000.);
    }
    println!(
        "{{\"environment\":\"native Rust CPU; no browser paint\",\"frames\":480,\"evaluate_p50_ms\":{},\"evaluate_p95_ms\":{},\"panel_p50_ms\":{},\"panel_p95_ms\":{}}}",
        percentile(&mut evaluate, 0.5),
        percentile(&mut evaluate, 0.95),
        percentile(&mut panel, 0.5),
        percentile(&mut panel, 0.95)
    );
}
