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
// Compare the first write after a checkpoint with the same uninterrupted 2× run.
fn history_update_cost(checkpoint: bool) -> f64 {
    let mut run = stirling_experiment::Experiment::prepared();
    run.kick();
    for _ in 0..31 {
        run.advance(1.);
    }
    let mut times = Vec::new();
    for _ in 0..240 {
        let saved = checkpoint.then(|| run.checkpoint());
        let start = Instant::now();
        run.advance(2. / 60.);
        times.push(start.elapsed().as_secs_f64() * 1000.);
        black_box(saved);
    }
    percentile(&mut times, 0.95)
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
    let report = serde_json::json!({
        "environment":"native Rust CPU", "frames":480,
        "evaluate_p50_ms":percentile(&mut evaluate,0.5),"evaluate_p95_ms":percentile(&mut evaluate,0.95),
        "panel_p50_ms":percentile(&mut panel,0.5),"panel_p95_ms":percentile(&mut panel,0.95),
        "full_history_update_p95_ms":history_update_cost(false),
        "full_history_after_checkpoint_p95_ms":history_update_cost(true),
        "reading_bytes":std::mem::size_of::<stirling_experiment::Reading>()
    });
    println!("{report}");
}
