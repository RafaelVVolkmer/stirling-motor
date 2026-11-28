//! Exercise the production CanvasBackend on native Rust. The mocks count bridge
//! calls and retain curves/transforms; they do not claim to measure GPU paint.
extern crate self as wasm_bindgen;
extern crate self as web_sys;

use std::{cell::RefCell, rc::Rc};
pub use stirling_ranim::scene;
#[path = "../src/canvas.rs"]
mod canvas;

#[derive(Debug)]
pub struct JsValue;
impl JsValue {
    #[allow(
        clippy::should_implement_trait,
        reason = "Matches the wasm_bindgen::JsValue constructor used by CanvasBackend"
    )]
    pub fn from_str(_: &str) -> Self {
        Self
    }
}
pub trait JsCast {
    fn dyn_into<T: FromMock>(self) -> Result<T, JsValue>;
}
pub trait FromMock {
    fn from_mock(value: MockValue) -> Result<Self, JsValue>
    where
        Self: Sized;
}
pub enum MockValue {
    Canvas(HtmlCanvasElement),
    Context(CanvasRenderingContext2d),
}
impl JsCast for MockValue {
    fn dyn_into<T: FromMock>(self) -> Result<T, JsValue> {
        T::from_mock(self)
    }
}
impl FromMock for HtmlCanvasElement {
    fn from_mock(v: MockValue) -> Result<Self, JsValue> {
        if let MockValue::Canvas(v) = v {
            Ok(v)
        } else {
            Err(JsValue)
        }
    }
}
impl FromMock for CanvasRenderingContext2d {
    fn from_mock(v: MockValue) -> Result<Self, JsValue> {
        if let MockValue::Context(v) = v {
            Ok(v)
        } else {
            Err(JsValue)
        }
    }
}
#[derive(Clone, Default)]
pub struct HtmlCanvasElement {
    ctx: CanvasRenderingContext2d,
}
impl HtmlCanvasElement {
    pub fn set_width(&self, _: u32) {}
    pub fn set_height(&self, _: u32) {}
    pub fn get_context(&self, _: &str) -> Result<Option<MockValue>, JsValue> {
        Ok(Some(MockValue::Context(self.ctx.clone())))
    }
}
pub struct Window;
pub struct Document;
pub fn window() -> Option<Window> {
    Some(Window)
}
impl Window {
    pub fn document(&self) -> Option<Document> {
        Some(Document)
    }
}
impl Document {
    pub fn create_element(&self, tag: &str) -> Result<MockValue, JsValue> {
        assert_eq!(tag, "canvas");
        Ok(MockValue::Canvas(HtmlCanvasElement::default()))
    }
}
#[derive(Clone, Default)]
pub struct Path2d {
    points: Rc<RefCell<Vec<[f64; 2]>>>,
}
impl Path2d {
    pub fn new() -> Result<Self, JsValue> {
        COUNTS.with(|c| c.borrow_mut().paths += 1);
        Ok(Self::default())
    }
    pub fn move_to(&self, x: f64, y: f64) {
        self.points.borrow_mut().push([x, y]);
    }
    pub fn bezier_curve_to(&self, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) {
        assert!([a, b, c, d, e, f].iter().all(|v| v.is_finite()));
        self.points
            .borrow_mut()
            .extend_from_slice(&[[a, b], [c, d], [e, f]]);
    }
    pub fn close_path(&self) {}
}
#[derive(Clone)]
pub struct CanvasGradient;
impl CanvasGradient {
    pub fn add_color_stop(&self, t: f32, _: &str) -> Result<(), JsValue> {
        assert!((0.0..=1.).contains(&t));
        Ok(())
    }
}
#[derive(Clone, Default)]
pub struct CanvasRenderingContext2d {
    state: Rc<RefCell<ContextState>>,
}
#[derive(Default)]
struct ContextState {
    transform: [f64; 6],
    curves: Vec<Vec<[f64; 2]>>,
    opaque: bool,
    current: Vec<[f64; 2]>,
    has_cubic: bool,
}
#[derive(Default, Debug)]
struct Counts {
    paths: usize,
    gradients: usize,
    fills: usize,
    strokes: usize,
    copies: usize,
    backgrounds: usize,
    background_copies: usize,
}
thread_local! { static RECORD_CURVES: std::cell::Cell<bool> = const { std::cell::Cell::new(true) }; }
thread_local! { static COUNTS: RefCell<Counts> = RefCell::default(); }
impl CanvasRenderingContext2d {
    pub fn create_linear_gradient(&self, a: f64, b: f64, c: f64, d: f64) -> CanvasGradient {
        assert!([a, b, c, d].iter().all(|v| v.is_finite()));
        COUNTS.with(|c| c.borrow_mut().gradients += 1);
        CanvasGradient
    }
    pub fn set_transform(
        &self,
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        e: f64,
        f: f64,
    ) -> Result<(), JsValue> {
        assert!([a, b, c, d, e, f].iter().all(|v| v.is_finite()));
        self.state.borrow_mut().transform = [a, b, c, d, e, f];
        Ok(())
    }
    fn record(&self, path: &Path2d) {
        if !RECORD_CURVES.get() {
            return;
        }
        let mut state = self.state.borrow_mut();
        let [a, b, c, d, e, f] = state.transform;
        let curve = path
            .points
            .borrow()
            .iter()
            .map(|&[x, y]| [a * x + c * y + e, b * x + d * y + f])
            .collect();
        state.curves.push(curve);
    }
    pub fn fill_with_path_2d(&self, path: &Path2d) {
        COUNTS.with(|c| c.borrow_mut().fills += 1);
        self.record(path);
    }
    pub fn stroke_with_path(&self, path: &Path2d) {
        COUNTS.with(|c| c.borrow_mut().strokes += 1);
        self.record(path);
    }
    pub fn draw_image_with_html_canvas_element(
        &self,
        image: &HtmlCanvasElement,
        x: f64,
        y: f64,
    ) -> Result<(), JsValue> {
        COUNTS.with(|c| c.borrow_mut().copies += 1);
        let image = image.ctx.state.borrow();
        if image.opaque {
            COUNTS.with(|c| c.borrow_mut().background_copies += 1);
        }
        if !RECORD_CURVES.get() {
            return Ok(());
        }
        let mut state = self.state.borrow_mut();
        if image.opaque {
            state.curves.clear();
        }
        let [a, b, c, d, e, f] = state.transform;
        state.curves.extend(image.curves.iter().map(|curve| {
            curve
                .iter()
                .map(|p| {
                    [
                        a * (p[0] + x) + c * (p[1] + y) + e,
                        b * (p[0] + x) + d * (p[1] + y) + f,
                    ]
                })
                .collect()
        }));
        Ok(())
    }
    pub fn fill_rect(&self, _: f64, _: f64, _: f64, _: f64) {
        COUNTS.with(|c| c.borrow_mut().backgrounds += 1);
        self.state.borrow_mut().curves.clear();
        self.state.borrow_mut().opaque = true;
    }
    pub fn set_fill_style_str(&self, _: &str) {}
    pub fn set_stroke_style_str(&self, _: &str) {}
    pub fn set_fill_style_canvas_gradient(&self, _: &CanvasGradient) {}
    pub fn set_stroke_style_canvas_gradient(&self, _: &CanvasGradient) {}
    pub fn set_line_width(&self, _: f64) {}
    pub fn set_line_join(&self, _: &str) {}
    pub fn set_line_cap(&self, _: &str) {}
    pub fn set_text_align(&self, _: &str) {}
    pub fn set_font(&self, _: &str) {}
    pub fn begin_path(&self) {
        let mut s = self.state.borrow_mut();
        s.current.clear();
        s.has_cubic = false;
    }
    pub fn move_to(&self, x: f64, y: f64) {
        self.state.borrow_mut().current.push([x, y]);
    }
    pub fn bezier_curve_to(&self, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) {
        let mut s = self.state.borrow_mut();
        s.has_cubic = true;
        s.current.extend_from_slice(&[[a, b], [c, d], [e, f]]);
    }
    pub fn close_path(&self) {}
    pub fn line_to(&self, x: f64, y: f64) {
        self.state.borrow_mut().current.push([x, y]);
    }
    fn record_current(&self) {
        if !RECORD_CURVES.get() {
            return;
        }
        let path = Path2d {
            points: Rc::new(RefCell::new(self.state.borrow().current.clone())),
        };
        self.record(&path);
    }
    pub fn stroke(&self) {
        if self.state.borrow().has_cubic || self.state.borrow().current.is_empty() {
            COUNTS.with(|c| c.borrow_mut().strokes += 1);
            self.record_current();
        }
    }
    pub fn fill(&self) {
        COUNTS.with(|c| c.borrow_mut().fills += 1);
        self.record_current();
    }
    pub fn fill_text(&self, _: &str, _: f64, _: f64) -> Result<(), JsValue> {
        Ok(())
    }
}

#[cfg_attr(test, test)]
pub fn real_backend_preserves_curves_and_reuses_background_paths_and_gradients() {
    let assets = scene::VectorAssets::bundled().unwrap();
    let surface = HtmlCanvasElement::default();
    let mut scale = 1.;
    let mut renderer = canvas::CanvasBackend::new(surface.clone(), scale).unwrap();
    for i in 0..120 {
        if i == 60 {
            scale = 1.75;
            renderer = canvas::CanvasBackend::new(surface.clone(), scale).unwrap();
        }
        let frame = assets.evaluate_pose(
            (i as f64 * std::f64::consts::E) % 360.,
            Some(stirling_ranim::Pose {
                water_present: !(30..90).contains(&i),
                wax_fraction: 0.9,
                flame_fraction: 1.4,
                wool_offset: 0.002,
                gas_temperatures: Some([315., 298.]),
                hot_charge_fraction: 0.48,
                hot_charge_rate: 0.15,
            }),
        );
        renderer.render(&frame).unwrap();
        let (raster_bytes, raster_entries) = renderer.raster_cache_usage();
        assert!(raster_bytes <= 32 * 1024 * 1024);
        assert!(raster_entries <= 2048);
        // Compare every rendered Bézier control point against the complete
        // scene, including rigid wool translation and flattened background.
        let mut expected = Vec::new();
        for shape in frame.all_shapes() {
            let mut curve = Vec::new();
            for p in shape.p.iter().filter(|p| !p.is_empty()) {
                curve.push([
                    800. + 100. * p[0][0],
                    360. - 100. * (p[0][1] + shape.offset_y),
                ]);
                for c in p.as_chunks::<4>().0 {
                    for v in &c[1..] {
                        curve.push([800. + 100. * v[0], 360. - 100. * (v[1] + shape.offset_y)]);
                    }
                }
            }
            if shape.f.iter().any(|c| c[3] > 0.0001) {
                expected.push(curve.clone());
            }
            if shape.w > 0. && shape.s.iter().any(|c| c[3] > 0.0001) {
                expected.push(curve.clone());
            }
            if shape.texture.is_some() {
                expected.push(curve);
            }
        }
        let output = surface.ctx.state.borrow();
        assert_eq!(expected.len(), output.curves.len());
        for (a, b) in expected.iter().zip(&output.curves) {
            assert_eq!(a.len(), b.len());
            assert!(
                a.iter()
                    .zip(b)
                    .all(|(a, b)| (scale * a[0] - b[0]).abs() < 1e-9
                        && (scale * a[1] - b[1]).abs() < 1e-9)
            );
        }
        drop(output);
        let (paths, gradients, draws) = COUNTS.with(|c| {
            let c = c.borrow();
            (c.paths, c.gradients, c.fills + c.strokes)
        });
        // Repeating a frame exercises warm raster/path caches independently of
        // newly exposed depth blocks as the wool moves through the can.
        renderer.render(&frame).unwrap();
        COUNTS.with(|c| {
            let c = c.borrow();
            assert_eq!(
                c.backgrounds,
                1 + i / 30,
                "only a change of jacket contents or resolution redraws the background"
            );
            assert!(
                c.paths - paths < 1100,
                "warm path cache: {}",
                c.paths - paths
            );
            assert!(c.gradients - gradients < 500, "warm gradient cache");
            assert!(
                c.fills + c.strokes - draws < expected.len() * 3 / 4,
                "raster blocks must eliminate at least a quarter of vector draws"
            );
        });
    }
    COUNTS.with(|c| assert!(c.borrow().copies > 120));
}

#[cfg(test)]
#[test]
fn sustained_playback_reuses_render_resources() {
    let start = std::time::Instant::now();
    playback_metrics(|| start.elapsed().as_secs_f64() * 1000.);
}

pub fn startup_metrics(mut now: impl FnMut() -> f64) -> serde_json::Value {
    use stirling_ranim::{
        interaction::Interaction,
        panels,
        player::{Manifest, PlayerState},
    };
    let start = now();
    let scene = scene::EngineScene::bundled().unwrap();
    let geometry = now();
    let interaction = Interaction::bundled().unwrap();
    let mapped = now();
    let player = PlayerState::new(Manifest::bundled().unwrap());
    let prepared = now();
    let request = player.request();
    let mut backend = canvas::CanvasBackend::new(HtmlCanvasElement::default(), 1.).unwrap();
    backend
        .render(&scene.physical_frame(
            request.angle_deg,
            stirling_ranim::Pose::from(&request.reading),
        ))
        .unwrap();
    std::hint::black_box(panels::inspector_svg(&request));
    std::hint::black_box(interaction);
    let drawn = now();
    COUNTS.with(|c| *c.borrow_mut() = Counts::default());
    serde_json::json!({"geometryMs":geometry-start, "interactionMs":mapped-geometry,
        "lessonMs":prepared-mapped, "firstFrameMs":drawn-prepared, "totalMs":drawn-start})
}

pub fn playback_metrics(mut now: impl FnMut() -> f64) -> serde_json::Value {
    use stirling_ranim::player::{Manifest, PlayerState};
    let scene = scene::EngineScene::bundled().unwrap();
    let mut player = PlayerState::new(Manifest::bundled().unwrap());
    let mut backend = canvas::CanvasBackend::new(HtmlCanvasElement::default(), 1.).unwrap();
    player.toggle_run();
    RECORD_CURVES.set(false);
    let mut elapsed = Vec::with_capacity(480);
    for i in 0..540 {
        let start = now();
        player.advance(1. / 60.);
        let state = player.request();
        if i == 60 {
            COUNTS.with(|c| *c.borrow_mut() = Counts::default());
        }
        backend
            .render(
                &scene.physical_frame(state.angle_deg, stirling_ranim::Pose::from(&state.reading)),
            )
            .unwrap();
        if i >= 60 {
            elapsed.push(now() - start);
        }
    }
    RECORD_CURVES.set(true);
    elapsed.sort_by(f64::total_cmp);
    COUNTS.with(|c| {
        let calls = c.borrow();
        assert_eq!(calls.backgrounds, 0);
        assert_eq!(calls.background_copies, 480);
        assert!(calls.copies > 480);
        assert!(calls.fills + calls.strokes < 480 * 4000, "{} fills and {} strokes in 480 frames", calls.fills, calls.strokes);
        assert!(calls.paths < 480 * 50);
        serde_json::json!({"scope":"Headless player and recording Canvas in WebAssembly","frames":elapsed.len(),
            "playbackSeconds":8,"simulatedSeconds":0.4,"frameCpuP50Ms":elapsed[239],"frameCpuP95Ms":elapsed[455],
            "backgroundCopies":calls.background_copies,"rasterCopies":calls.copies,"paths":calls.paths,
            "fills":calls.fills,"strokes":calls.strokes,"gradients":calls.gradients})
    })
}
