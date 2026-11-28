//! Export deterministic SVGs for visual review without a browser.
//! cargo run --release --example render_review -- temp/reports/review
use std::{fs, path::PathBuf, sync::Arc};
use stirling_engine::Engine;
use stirling_experiment::Experiment;
use stirling_ranim::{
    panels,
    player::{InspectorView, Manifest, PlayerState, RenderRequest},
    scene::{Frame, VectorAssets, frame_svg},
};

fn panel(request: &RenderRequest) -> (String, f64) {
    let (content, h) = panels::inspector_svg(request);
    let angles = request.inspector_view == InspectorView::Angles;
    let title = stirling_lesson::i18n::tr(
        &stirling_ranim::catalog::catalog()
            .part(request.selected.as_deref(), angles)
            .title,
    );
    let formulas = stirling_lesson::i18n::tr("inspector.formulas");
    let angles_label = stirling_lesson::i18n::tr("inspector.angles");
    let tab = if angles { 330 } else { 0 };
    let heading = format!(
        "<rect width='660' height='{}' fill='#161616'/><g fill='#f4f4f4' font-family='sans-serif'><text x='16' y='30' font-size='20'>{title}</text><path d='M12 44h636' stroke='#393939'/><text x='24' y='73' font-size='18'>{formulas}</text><text x='354' y='73' font-size='18'>{angles_label}</text><path d='M{tab} 86h330' stroke='#78a9ff' stroke-width='2'/></g>",
        h + 88.
    );
    (
        format!("{heading}<g transform='translate(0 88)'>{content}</g>"),
        h + 88.,
    )
}
fn label_overlay(angle: f64) -> String {
    let labels = stirling_ranim::interaction::Interaction::from_json(
        &stirling_ranim::scene::bundled_interaction().unwrap(),
    )
    .unwrap();
    let i = (angle.rem_euclid(360.) / 3.).round() as usize;
    let mut overlay = String::new();
    use std::fmt::Write;
    for meta in &labels.parts {
        let points = labels
            .part(i, &meta.key)
            .unwrap()
            .leader
            .iter()
            .map(|p| format!("{},{}", p[0], p[1]))
            .collect::<Vec<_>>()
            .join(" ");
        write!(&mut overlay,"<polyline points='{points}' stroke='#a8a8a8' stroke-width='0.85' fill='none'/><text x='{}' y='{}' font-size='{}' text-anchor='middle' dominant-baseline='central' fill='#f4f4f4'>{}</text>",meta.label_anchor[0],meta.label_anchor[1],meta.label_font_size,stirling_lesson::i18n::tr(&stirling_lesson::i18n::scene_key(&meta.key))).unwrap();
    }
    overlay
}

/// Render the first inspector and instrument readings from the same paused lesson as the browser.
/// An optional SVG path also exports the source of the compact opening image.
fn opening(scene_path: Option<String>) {
    use stirling_lesson::i18n::{decimal, message, tr};
    let player = PlayerState::new(Manifest::bundled().unwrap());
    let request = player.request();
    let state = request.reading.state;
    let (panel, height) = panels::inspector_svg(&request);
    if let Some(path) = scene_path {
        let scene = VectorAssets::bundled().unwrap();
        let frame = scene.evaluate_pose(
            request.angle_deg,
            Some(stirling_ranim::Pose::from(&request.reading)),
        );
        let scene = frame_svg(&frame).replace(
            "</svg>",
            &format!(
                "<g font-family='DejaVu Sans'>{}</g></svg>",
                label_overlay(request.angle_deg)
            ),
        );
        fs::write(path, scene).unwrap();
    }
    let chapter = &player.manifest.chapters[request.chapter];
    let mut view = serde_json::json!({
        "panel": panel, "height": height, "chapter-count": message("stage.count", &[&(request.chapter + 1).to_string()]),
        "chapter-title": tr(&chapter.phase),
    });
    for (id, value) in [
        ("base", state.hot_wall),
        ("plume", state.plume),
        ("water", state.water),
    ] {
        view[format!("{id}-k")] = decimal(format!("{value:.3} K")).into();
        view[format!("{id}-c")] = decimal(format!("({:.2} °C)", value - 273.15)).into();
    }
    println!("{view}");
}
fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--opening") {
        opening(args.next());
        return;
    }
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
    enum Pose {
        Positioned(f64),
        Recorded(usize),
    }
    use Pose::{Positioned, Recorded};
    let output = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "temp/reports/review".into()),
    );
    fs::create_dir_all(&output).unwrap();
    let mut player = PlayerState::new(Manifest::bundled().unwrap());
    player.seek_chapter(1);
    for (key, part) in &stirling_ranim::catalog::catalog().parts {
        for formula in std::iter::once(None).chain((0..part.relations.len()).map(Some)) {
            player.selected = Some(key.clone());
            player.formula = formula;
            let (panel, height) = panel(&player.request());
            let name = formula.map_or_else(|| "list".into(), |i| i.to_string());
            let svg = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='660' height='{height}' viewBox='0 0 660 {height}'>{panel}</svg>"
            );
            fs::write(output.join(format!("formula-{key}-{name}.svg")), svg).unwrap();
        }
    }
    for (name, view, part, formula, pose, compact) in [
        (
            "angles-list",
            InspectorView::Angles,
            None,
            None,
            Positioned(35_f64.to_radians()),
            false,
        ),
        (
            "angles-2",
            InspectorView::Angles,
            None,
            Some(2),
            Positioned(FRAC_PI_4),
            false,
        ),
        (
            "angles-2-pole",
            InspectorView::Angles,
            None,
            Some(2),
            Positioned(FRAC_PI_2),
            false,
        ),
        (
            "angles-2-crossing",
            InspectorView::Angles,
            None,
            Some(2),
            Recorded(2),
            false,
        ),
        (
            "compact-angles-list",
            InspectorView::Angles,
            None,
            None,
            Positioned(35_f64.to_radians()),
            true,
        ),
        (
            "compact-crank-list",
            InspectorView::Formulas,
            Some("crank"),
            None,
            Recorded(1),
            true,
        ),
        (
            "compact-piston-0",
            InspectorView::Formulas,
            Some("piston"),
            Some(0),
            Recorded(2),
            true,
        ),
        (
            "compact-crank-0",
            InspectorView::Formulas,
            Some("crank"),
            Some(0),
            Recorded(1),
            true,
        ),
    ] {
        match pose {
            Positioned(radians) => {
                let mut engine = Engine::preheated();
                engine.position_shaft(radians);
                player.experiment = Experiment::from_engine(engine);
                player.guided = false;
            }
            Recorded(chapter) => assert!(player.seek_chapter(chapter)),
        }
        player.selected = part.map(str::to_owned);
        player.formula = formula;
        player.inspector_view = view;
        let mut req = player.request();
        req.compact = compact;
        req.panel_width = if compact { 390 } else { 660 };
        let (panel, height) = panel(&req);
        let width = if compact { 390. } else { 660. };
        let pixel_height = height * width / 660.;
        let svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{pixel_height}' viewBox='0 0 660 {height}'>{panel}</svg>"
        );
        fs::write(output.join(format!("{name}.svg")), svg).unwrap();
    }
    if std::env::args().any(|arg| arg == "--panels-only") {
        println!("SVGs de revisão em {}", output.display());
        return;
    }
    let assets = VectorAssets::bundled().unwrap();
    player.seek_chapter(10);
    player.selected = Some("gas".into());
    player.formula = None;
    player.inspector_view = InspectorView::Formulas;
    let reading = player.experiment.reading();
    let angle = player.angle();
    let overlay = label_overlay(angle);
    let (panel, panel_height) = panel(&player.request());
    let exterior = assets.exterior_view().unwrap();
    for (name, scene) in [
        ("montagem-em-corte", &assets),
        ("montagem-fechada", &exterior),
    ] {
        let frame = scene.evaluate_pose(angle, Some(stirling_ranim::Pose::from(&reading)));
        let mut sorted: Vec<_> = frame.all_shapes().cloned().collect();
        sorted.sort_by(|a, b| a.z.total_cmp(&b.z));
        let depth_frame = Frame {
            degrees: angle,
            background: Arc::default(),
            shapes: Arc::new(sorted),
        };
        fs::write(output.join(format!("{name}-motor.svg")), frame_svg(&frame)).unwrap();
        fs::write(
            output.join(format!("{name}-depth.svg")),
            frame_svg(&depth_frame),
        )
        .unwrap();
        let overlay = if name == "montagem-em-corte" {
            overlay.as_str()
        } else {
            ""
        };
        let svg = frame_svg(&frame).replace(
            "</svg>",
            &format!("<g font-family='DejaVu Sans'>{overlay}</g><svg x='922' y='90' width='660' height='700' viewBox='0 0 660 {panel_height}'>{panel}</svg></svg>"),
        );
        fs::write(output.join(format!("{name}.svg")), svg).unwrap();
    }
    for angle in [0., 45., 90., 180., 270., 359.9] {
        let frame = assets.evaluate(angle);
        fs::write(
            output.join(format!("engine-{angle}.svg")),
            frame_svg(&frame),
        )
        .unwrap();
        let mut depth_order: Vec<_> = frame.all_shapes().cloned().collect();
        depth_order.sort_by(|a, b| a.z.total_cmp(&b.z));
        let reference = Frame {
            degrees: angle,
            shapes: Arc::new(depth_order),
            background: Arc::default(),
        };
        fs::write(
            output.join(format!("engine-{angle}-depth.svg")),
            frame_svg(&reference),
        )
        .unwrap();
    }
    println!("SVGs de revisão em {}", output.display());
}
