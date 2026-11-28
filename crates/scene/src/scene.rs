//! Depth-sorted Bézier surfaces feed the WASM Canvas and native SVG renderers.
use std::fmt::Write;
use std::io::Read;
use std::sync::Arc;

use flate2::read::GzDecoder;
use serde::Deserialize;

mod gas_mist;
mod materials;
use crate::Pose;

pub type Point = [f64; 2];
pub type Color = [f64; 4];

#[derive(Clone, Debug)]
pub struct SurfaceTexture {
    pub axis: [Point; 2],
    pub colors: &'static [Color],
}

#[derive(Clone, Debug, Deserialize)]
pub struct Shape {
    /// Subpaths, in the original projected scene coordinates (16 × 9).
    pub p: Arc<Vec<Vec<Point>>>,
    pub f: Arc<Vec<Color>>,
    pub s: Arc<Vec<Color>>,
    pub w: f64,
    pub g: [Point; 2],
    pub z: f64,
    #[serde(skip)]
    pub texture: Option<Arc<SurfaceTexture>>,
    /// Rigid placement keeps the wool's immutable curves and materials shared.
    #[serde(skip)]
    pub offset_y: f64,
    #[serde(skip)]
    pub cacheable: bool,
    /// Unplaced pixel footprint, shared by rigid placements.
    #[serde(skip)]
    pub bounds: Option<[f64; 4]>,
}

/// Conservative pixel footprint: a cubic is contained by its control hull.
/// Round caps/joins fit within half the stroke width; two pixels cover AA.
pub fn shape_bounds(shape: &Shape) -> [f64; 4] {
    if let Some(mut b) = shape.bounds {
        b[1] -= 100. * shape.offset_y;
        b[3] -= 100. * shape.offset_y;
        return b;
    }
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let pad = shape.w * 0.5 + 2.;
    for p in shape.p.iter().flatten() {
        let x = 800. + 100. * p[0];
        let y = 360. - 100. * (p[1] + shape.offset_y);
        b[0] = b[0].min(x - pad);
        b[1] = b[1].min(y - pad);
        b[2] = b[2].max(x + pad);
        b[3] = b[3].max(y + pad);
    }
    b
}

fn pixel_cells(b: [f64; 4], cell: f64, cols: usize, rows: usize) -> impl Iterator<Item = usize> {
    let x0 = (b[0] / cell).floor().max(0.) as usize;
    let y0 = (b[1] / cell).floor().max(0.) as usize;
    let x1 = (b[2] / cell).floor().min((cols - 1) as f64);
    let y1 = (b[3] / cell).floor().min((rows - 1) as f64);
    let empty = !b.iter().all(|v| v.is_finite()) || x1 < 0. || y1 < 0. || x0 >= cols || y0 >= rows;
    let (xend, yend) = if empty {
        (x0, y0)
    } else {
        (x1 as usize + 1, y1 as usize + 1)
    };
    (y0..yend).flat_map(move |y| (x0..xend).map(move |x| y * cols + x))
}

/// Commute only disjoint paint operations. The last group touching each tile
/// is a barrier: a surface cannot move before anything sharing its footprint.
/// This joins static surfaces and wool fibers without changing visible depth.
fn coalesce_paint(shapes: Vec<Arc<Shape>>) -> Vec<Arc<Shape>> {
    use std::collections::HashMap;
    const COLS: usize = 200;
    const ROWS: usize = 88;
    let mut barrier = vec![None::<usize>; COLS * ROWS];
    let mut latest = HashMap::new();
    let mut groups: Vec<Vec<Arc<Shape>>> = Vec::new();
    for shape in shapes {
        let class = (shape.cacheable, shape.offset_y.to_bits());
        let bounds = shape_bounds(&shape);
        let candidate = latest.get(&class).copied().filter(|&group| {
            pixel_cells(bounds, 8., COLS, ROWS)
                .all(|i| barrier[i].is_none_or(|previous| previous <= group))
        });
        let group = candidate.unwrap_or_else(|| {
            groups.push(Vec::new());
            let index = groups.len() - 1;
            latest.insert(class, index);
            index
        });
        for i in pixel_cells(bounds, 8., COLS, ROWS) {
            barrier[i] = Some(group);
        }
        groups[group].push(shape);
    }
    groups.into_iter().flatten().collect()
}

// Depth dependencies are spatial. A fixed surface may join the background if
// no potentially earlier moving/retained surface touches its pixel footprint.
// Propagating retained footprints in depth order preserves translucent layers.
struct PaintGrid {
    depth: Vec<f64>,
}
impl PaintGrid {
    const CELL: f64 = 2.;
    const COLS: usize = 800;
    const ROWS: usize = 350;
    fn new() -> Self {
        Self {
            depth: vec![f64::INFINITY; Self::COLS * Self::ROWS],
        }
    }
    fn cells(b: [f64; 4]) -> impl Iterator<Item = usize> {
        let x0 = (b[0] / Self::CELL).floor().max(0.) as usize;
        let y0 = (b[1] / Self::CELL).floor().max(0.) as usize;
        let x1 = (b[2] / Self::CELL).floor().min((Self::COLS - 1) as f64);
        let y1 = (b[3] / Self::CELL).floor().min((Self::ROWS - 1) as f64);
        let empty = !b.iter().all(|v| v.is_finite())
            || x1 < 0.
            || y1 < 0.
            || x0 >= Self::COLS
            || y0 >= Self::ROWS;
        let (xend, yend) = if empty {
            (x0, y0)
        } else {
            (x1 as usize + 1, y1 as usize + 1)
        };
        (y0..yend).flat_map(move |y| (x0..xend).map(move |x| y * Self::COLS + x))
    }
    fn insert(&mut self, bounds: [f64; 4], depth: f64) {
        for i in Self::cells(bounds) {
            self.depth[i] = self.depth[i].min(depth);
        }
    }
    fn precedes(&self, bounds: [f64; 4], depth: f64) -> bool {
        Self::cells(bounds).any(|i| self.depth[i] <= depth)
    }
}

#[derive(Clone, Debug, Deserialize)]
struct ObjectTrack {
    id: String,
    samples: Vec<i32>,
    #[serde(skip)]
    background: bool,
}

#[derive(Debug, Deserialize)]
pub struct VectorAssets {
    angle_step: f64,
    objects: Vec<ObjectTrack>,
    shapes: Vec<Arc<Shape>>,
    #[serde(skip)]
    background: Arc<Vec<Arc<Shape>>>,
    #[serde(skip)]
    foreground: Vec<(usize, Arc<Shape>)>,
    #[serde(skip)]
    dry_background: Arc<Vec<Arc<Shape>>>,
    #[serde(skip)]
    dry_foreground: Vec<(usize, Arc<Shape>)>,
    #[serde(skip)]
    moving: Option<Vec<usize>>,
    #[serde(skip)]
    exterior: bool,
}

pub(crate) mod packed;
mod prediction;

fn unzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    GzDecoder::new(bytes)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    Ok(data)
}

impl VectorAssets {
    pub fn from_gzip(bytes: &[u8]) -> Result<Self, String> {
        let mut assets: Self = serde_json::from_slice(&unzip(bytes)?).map_err(|e| e.to_string())?;
        assets.validate()?;
        assets.prepare_background();
        Ok(assets)
    }

    pub fn bundled() -> Result<Self, String> {
        packed::vectors()
    }

    pub fn validate(&self) -> Result<(), String> {
        let intervals = 360.0 / self.angle_step;
        if !self.angle_step.is_finite()
            || self.angle_step <= 0.0
            || !intervals.is_finite()
            || !(1.0..=1_000_000.0).contains(&intervals)
            || (intervals - intervals.round()).abs() > 1e-8
        {
            return Err("Intervalo angular inválido.".into());
        }
        let n = intervals.round() as usize + 1;
        if self.objects.is_empty() || self.shapes.is_empty() {
            return Err("Ativos vetoriais vazios ou intervalo inválido.".into());
        }
        for track in &self.objects {
            if track.samples.len() != n
                || track
                    .samples
                    .iter()
                    .any(|&i| i < -1 || i as i64 >= self.shapes.len() as i64)
            {
                return Err(format!("Trilha vetorial inválida: {}", track.id));
            }
        }
        for shape in &self.shapes {
            if shape
                .p
                .iter()
                .any(|p| p.len() % 4 != 0 || p.iter().flatten().any(|v| !v.is_finite()))
                || !shape.z.is_finite()
                || !shape.w.is_finite()
                || shape.w < 0.0
                || shape.g.iter().flatten().any(|v| !v.is_finite())
                || shape.f.is_empty()
                || shape.s.is_empty()
                || shape
                    .f
                    .iter()
                    .chain(shape.s.iter())
                    .flatten()
                    .any(|v| !v.is_finite())
            {
                return Err("Uma superfície tem coordenadas ou material inválidos.".into());
            }
        }
        Ok(())
    }

    pub fn object_count(&self) -> usize {
        self.objects.len()
    }

    fn prepare_background(&mut self) {
        let mut treated = vec![false; self.shapes.len()];
        for track in &self.objects {
            for &i in &track.samples {
                if i >= 0 && !treated[i as usize] {
                    materials::prepare(&track.id, Arc::make_mut(&mut self.shapes[i as usize]));
                    treated[i as usize] = true;
                }
            }
        }
        self.plan_paint();
    }

    /// The intact shells use the original tracks, materials and projection.
    /// Only the missing sheets are loaded when the exterior is first requested.
    pub fn exterior_view(&self) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Exterior {
            added: Vec<(String, Shape)>,
            removed: std::collections::BTreeSet<String>,
        }
        let additions: Exterior =
            serde_json::from_slice(&unzip(include_bytes!("../assets/exterior.json.gz"))?)
                .map_err(|e| e.to_string())?;
        let count = self.objects[0].samples.len();
        let mut view = Self {
            angle_step: self.angle_step,
            objects: self
                .objects
                .iter()
                .filter(|o| !additions.removed.contains(&o.id))
                .cloned()
                .collect(),
            shapes: self.shapes.clone(),
            background: Arc::default(),
            foreground: Vec::new(),
            dry_background: Arc::default(),
            dry_foreground: Vec::new(),
            moving: None,
            exterior: true,
        };
        for t in &mut view.objects {
            t.background = false;
        }
        for (id, mut shape) in additions.added {
            materials::prepare(&id, &mut shape);
            let index = view.shapes.len() as i32;
            view.shapes.push(Arc::new(shape));
            view.objects.push(ObjectTrack {
                id,
                samples: vec![index; count],
                background: false,
            });
        }
        view.validate()?;
        view.plan_paint();
        Ok(view)
    }

    fn plan_paint(&mut self) {
        let mut grid = PaintGrid::new();
        // The moving wick, liquid wax surface and flame can all recede to the foot.
        for track in self.objects.iter().filter(|t| materials::actuated(&t.id)) {
            let Some(&i) = track.samples.iter().find(|&&i| i >= 0) else {
                continue;
            };
            let original = &self.shapes[i as usize];
            let mut b = shape_bounds(original);
            if track.id.starts_with("/25/") {
                b[3] += 50.;
            }
            grid.insert(b, original.z);
        }
        let bounds: Vec<_> = self.shapes.iter().map(|s| shape_bounds(s)).collect();
        for (shape, &bounds) in self.shapes.iter_mut().zip(&bounds) {
            if shape.bounds.is_none() {
                Arc::make_mut(shape).bounds = Some(bounds);
            }
        }
        for track in self
            .objects
            .iter()
            .filter(|t| !t.id.starts_with("/21/") && t.samples.windows(2).any(|s| s[0] != s[1]))
        {
            let mut envelope = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            let mut depth = f64::INFINITY;
            for &index in track.samples.iter().filter(|&&i| i >= 0) {
                let b = bounds[index as usize];
                envelope[0] = envelope[0].min(b[0]);
                envelope[1] = envelope[1].min(b[1]);
                envelope[2] = envelope[2].max(b[2]);
                envelope[3] = envelope[3].max(b[3]);
                depth = depth.min(self.shapes[index as usize].z);
            }
            if !self.exterior && (track.id.starts_with("/11/") || track.id.starts_with("/12/")) {
                // A slack nylon moves the wool independently of the angle samples.
                // Reserve the gas strip up to the chamber ends at its own depth.
                envelope[1] = envelope[1].min(280.);
                envelope[3] = envelope[3].max(539.);
            }
            grid.insert(envelope, depth);
        }
        if !self.exterior {
            gas_mist::reserve(&mut grid);
        }
        let (wool_bounds, wool_depth) = crate::steel_wool::motion_envelope();
        grid.insert(wool_bounds, wool_depth);
        let mut background = Vec::new();
        let mut dry_background = Vec::new();
        let mut moving = Vec::new();
        let mut fixed = Vec::new();
        self.foreground.clear();
        for (order, track) in self.objects.iter_mut().enumerate() {
            if track.id.starts_with("/21/") {
                continue;
            }
            let first = track.samples[0];
            if !materials::actuated(&track.id)
                && first >= 0
                && track.samples.iter().all(|&i| i == first)
            {
                let shape = &mut self.shapes[first as usize];
                if !shape.cacheable {
                    Arc::make_mut(shape).cacheable = true;
                }
                fixed.push((order, first as usize));
            } else if track.samples.iter().any(|&i| i >= 0) {
                moving.push(order);
            }
        }
        fixed.sort_by(|a, b| {
            self.shapes[a.1]
                .z
                .total_cmp(&self.shapes[b.1].z)
                .then(a.0.cmp(&b.0))
        });
        for (order, index) in fixed {
            let shape = &self.shapes[index];
            if grid.precedes(bounds[index], shape.z) {
                grid.insert(bounds[index], shape.z);
                self.foreground.push((order, shape.clone()));
            } else {
                self.objects[order].background = true;
                background.push(shape.clone());
                if !self.objects[order].id.starts_with("/15/") {
                    dry_background.push(shape.clone());
                }
            }
        }
        // Both backgrounds inherit the depth and track order of the fixed surfaces.
        self.dry_background = Arc::new(dry_background);
        self.background = Arc::new(background);
        self.foreground
            .sort_by(|a, b| a.1.z.total_cmp(&b.1.z).then(a.0.cmp(&b.0)));
        self.dry_foreground = self
            .foreground
            .iter()
            .filter(|(i, _)| !self.objects[*i].id.starts_with("/15/"))
            .cloned()
            .collect();
        self.moving = Some(moving);
    }

    pub fn evaluate(&self, degrees: f64) -> Frame {
        self.evaluate_pose(degrees, None)
    }
    pub fn evaluate_pose(&self, degrees: f64, pose: Option<Pose>) -> Frame {
        let degrees = if degrees.is_finite() {
            degrees.rem_euclid(360.0)
        } else {
            0.0
        };
        let position = degrees / self.angle_step;
        let i = (position.floor() as usize).min(self.objects[0].samples.len() - 2);
        let f = position - i as f64;
        let count = self.moving.as_ref().map_or(self.objects.len(), Vec::len);
        let mut moving = Vec::with_capacity(count + 1800);
        let mut gas_edges = GasEdges::default();
        for position in 0..count {
            let order = self
                .moving
                .as_ref()
                .map_or(position, |indices| indices[position]);
            let track = &self.objects[order];
            // Replace the imported wool shell while retaining the eyelet and nylon.
            if track.background || track.id.starts_with("/21/") {
                continue;
            }
            let a = track.samples[i];
            let b = track.samples[i + 1];
            let shape = match (a, b) {
                (-1, -1) => continue,
                (a, b) if a == b || f < 1e-8 => {
                    if a >= 0 {
                        self.shapes[a as usize].clone()
                    } else {
                        continue;
                    }
                }
                (a, b) if a >= 0 && b >= 0 => Arc::new(interpolate(
                    &self.shapes[a as usize],
                    &self.shapes[b as usize],
                    f,
                )),
                (a, b) => {
                    // Occlusion is a visibility event; do not morph unrelated surfaces.
                    let index = if f < 0.5 { a } else { b };
                    if index < 0 {
                        continue;
                    }
                    self.shapes[index as usize].clone()
                }
            };
            if self.exterior
                && matches!(track.id.split('/').nth(1), Some("11" | "12" | "33" | "34"))
            {
                continue;
            }
            let shape = if let Some(pose) = pose {
                let Some(shape) = materials::apply(&track.id, shape, pose) else {
                    continue;
                };
                shape
            } else {
                shape
            };
            let cell = if track.id.starts_with("/11/") {
                Some(0)
            } else if track.id.starts_with("/12/") {
                Some(1)
            } else {
                None
            };
            if let Some(cell) = cell
                && let Some(strip) = shape.p.first().filter(|strip| strip.len() == 16)
            {
                // Strips are authored from left to right. Join their outer edges
                // after applying the very same displacement used for painting.
                let edges = &mut gas_edges[cell];
                if edges.is_empty() {
                    edges.push([strip[0], strip[11]]);
                }
                edges.push([strip[3], strip[7]]);
            }
            moving.push((order, shape));
        }
        if !self.exterior {
            if let Some(p) = pose.filter(|p| p.gas_temperatures.is_some()) {
                moving.extend(
                    gas_mist::passages(
                        p.hot_charge_fraction,
                        p.hot_charge_rate,
                        crate::steel_wool::center_height(degrees, p.wool_offset),
                    )
                    .into_iter()
                    .enumerate()
                    .map(|(i, s)| (self.objects.len() + i, s)),
                );
            }
            moving.extend(
                crate::steel_wool::placed_shapes(degrees, pose.map_or(0., |p| p.wool_offset))
                    .into_iter()
                    .enumerate()
                    .map(|(i, shape)| (self.objects.len() + i, shape)),
            );
        }

        moving.sort_by(|a, b| a.1.z.total_cmp(&b.1.z).then(a.0.cmp(&b.0)));
        // The fixed surfaces are already ordered. Merge them with the smaller
        // moving list, preserving original track order at equal depths.
        let (background, foreground) = if pose.is_some_and(|p| !p.water_present) {
            (&self.dry_background, &self.dry_foreground)
        } else {
            (&self.background, &self.foreground)
        };
        let mut fixed = foreground.iter().peekable();
        let mut shapes = Vec::with_capacity(foreground.len() + moving.len());
        for (order, shape) in moving {
            while fixed
                .peek()
                .is_some_and(|&&(i, ref s)| s.z.total_cmp(&shape.z).then(i.cmp(&order)).is_le())
            {
                shapes.push(fixed.next().unwrap().1.clone());
            }
            shapes.push(shape);
        }
        shapes.extend(fixed.map(|(_, shape)| shape.clone()));
        let shapes = coalesce_paint(shapes);
        Frame {
            gas_edges,
            degrees,
            shapes: shapes.into(),
            background: background.clone(),
        }
    }
}

pub fn bundled_interaction() -> Result<Vec<u8>, String> {
    unzip(include_bytes!("../assets/interaction.json.gz"))
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn mix_point(a: Point, b: Point, t: f64) -> Point {
    [mix(a[0], b[0], t), mix(a[1], b[1], t)]
}

fn interpolate(a: &Shape, b: &Shape, t: f64) -> Shape {
    // Number of control points occasionally changes at clipping boundaries.
    // A discrete geometric cut is preserved; different paths are never morphed.
    if a.p.len() != b.p.len() || a.p.iter().zip(b.p.iter()).any(|(a, b)| a.len() != b.len()) {
        return if t < 0.5 { a.clone() } else { b.clone() };
    }
    let blend_colors = |a: &Arc<Vec<Color>>, b: &Arc<Vec<Color>>| -> Arc<Vec<Color>> {
        if a == b {
            return a.clone();
        }
        if a.len() != b.len() {
            return if t < 0.5 { a.clone() } else { b.clone() };
        }
        a.iter()
            .zip(b.iter())
            .map(|(a, b)| std::array::from_fn(|i| mix(a[i], b[i], t)))
            .collect::<Vec<_>>()
            .into()
    };
    Shape {
        p: Arc::new(
            a.p.iter()
                .zip(b.p.iter())
                .map(|(a, b)| a.iter().zip(b).map(|(&a, &b)| mix_point(a, b, t)).collect())
                .collect(),
        ),
        f: blend_colors(&a.f, &b.f),
        s: blend_colors(&a.s, &b.s),
        w: mix(a.w, b.w, t),
        g: [mix_point(a.g[0], b.g[0], t), mix_point(a.g[1], b.g[1], t)],
        z: mix(a.z, b.z, t),
        texture: a.texture.clone(),
        offset_y: 0.0,
        cacheable: false,
        bounds: match (a.bounds, b.bounds) {
            (Some(a), Some(b)) => Some(std::array::from_fn(|i| mix(a[i], b[i], t))),
            _ => None,
        },
    }
}

/// Lower and upper endpoints of each projected gas-strip boundary, hot cell first.
pub type GasEdges = [Vec<[Point; 2]>; 2];

#[derive(Clone, Debug)]
pub struct Frame {
    pub gas_edges: GasEdges,
    pub degrees: f64,
    pub shapes: Arc<Vec<Arc<Shape>>>,
    pub background: Arc<Vec<Arc<Shape>>>,
}

impl Frame {
    pub fn all_shapes(&self) -> impl Iterator<Item = &Arc<Shape>> {
        self.background.iter().chain(self.shapes.iter())
    }
}

#[cfg(feature = "ranim")]
mod timeline;
#[cfg(feature = "ranim")]
pub use timeline::EngineScene;
#[cfg(not(feature = "ranim"))]
pub struct EngineScene(VectorAssets);
#[cfg(not(feature = "ranim"))]
impl EngineScene {
    pub fn new(assets: VectorAssets) -> Self {
        Self(assets)
    }
    pub fn bundled() -> Result<Self, String> {
        Ok(Self(VectorAssets::bundled()?))
    }
    pub fn frame(&self, angle: f64) -> Frame {
        self.0.evaluate_pose(angle, Some(Pose::reference()))
    }
    pub fn exterior_view(&self) -> Result<VectorAssets, String> {
        self.0.exterior_view()
    }
    pub fn physical_frame(&self, angle: f64, pose: crate::Pose) -> Frame {
        self.0.evaluate_pose(angle, Some(pose))
    }
}
pub fn css_color(c: Color) -> String {
    format!(
        "rgba({},{},{},{:.5})",
        (c[0].clamp(0., 1.) * 255.).round() as u8,
        (c[1].clamp(0., 1.) * 255.).round() as u8,
        (c[2].clamp(0., 1.) * 255.).round() as u8,
        c[3].clamp(0., 1.)
    )
}

pub fn path_data(shape: &Shape) -> String {
    let mut out = String::new();
    for p in shape.p.iter() {
        if p.is_empty() {
            continue;
        }
        write!(out, "M{:.5},{:.5}", p[0][0], p[0][1]).unwrap();
        for c in p.as_chunks::<4>().0 {
            write!(
                out,
                "C{:.5},{:.5} {:.5},{:.5} {:.5},{:.5}",
                c[1][0], c[1][1], c[2][0], c[2][1], c[3][0], c[3][1]
            )
            .unwrap();
        }
        if (p[0][0] - p.last().unwrap()[0]).abs() + (p[0][1] - p.last().unwrap()[1]).abs() < 1e-6 {
            out.push('Z');
        }
    }
    out
}

pub fn frame_svg(frame: &Frame) -> String {
    let mut defs = String::new();
    let mut paths = String::new();
    for (i, shape) in frame.all_shapes().enumerate() {
        let mut paint = |colors: &[Color], axis: [Point; 2], suffix: &str| -> String {
            if colors.len() == 1 {
                return css_color(colors[0]);
            }
            let id = format!("g{i}{suffix}");
            write!(defs,"<linearGradient id='{id}' gradientUnits='userSpaceOnUse' x1='{}' y1='{}' x2='{}' y2='{}'>",axis[0][0],axis[0][1],axis[1][0],axis[1][1]).unwrap();
            for (j, &c) in colors.iter().enumerate() {
                write!(
                    defs,
                    "<stop offset='{}' stop-color='rgb({},{},{})' stop-opacity='{}'/>",
                    j as f64 / (colors.len() - 1) as f64,
                    (c[0] * 255.).round(),
                    (c[1] * 255.).round(),
                    (c[2] * 255.).round(),
                    c[3]
                )
                .unwrap();
            }
            defs.push_str("</linearGradient>");
            format!("url(#{id})")
        };
        let fill = paint(&shape.f, shape.g, "f");
        let stroke = paint(&shape.s, shape.g, "s");
        let path = path_data(shape);
        write!(paths,"<path transform=\"translate(0 {})\" d=\"{}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"{}\" stroke-linejoin=\"round\"/>",shape.offset_y,path,shape.w*0.01).unwrap();
        if let Some(texture) = &shape.texture {
            let finish = paint(texture.colors, texture.axis, "t");
            write!(
                paths,
                "<path transform='translate(0 {})' d='{path}' fill='{finish}'/>",
                shape.offset_y
            )
            .unwrap();
        }
    }
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='1600' height='700' viewBox='0 90 1600 700'><rect x='0' y='90' width='1600' height='700' fill='#161616'/><defs>{defs}</defs><g transform='translate(800 450) scale(100 -100)'>{paths}</g></svg>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removing_water_hides_only_the_water_surfaces_in_both_views() {
        let cut = VectorAssets::bundled().unwrap();
        let exterior = cut.exterior_view().unwrap();
        for view in [&cut, &exterior] {
            let wet = view.evaluate_pose(0., Some(Pose::default()));
            let dry = view.evaluate_pose(
                0.,
                Some(Pose {
                    water_present: false,
                    ..Pose::default()
                }),
            );
            let water_count = view
                .objects
                .iter()
                .filter(|t| t.id.starts_with("/15/") && t.samples[0] >= 0)
                .count();
            assert!(water_count > 0);
            assert_eq!(
                wet.all_shapes().count(),
                dry.all_shapes().count() + water_count
            );
            let plane = view
                .objects
                .iter()
                .find(|t| t.id.starts_with("/15/") && t.samples[0] >= 0)
                .unwrap();
            let surface = &view.shapes[plane.samples[0] as usize];
            assert!(wet.all_shapes().any(|s| Arc::ptr_eq(s, surface)));
            assert!(!dry.all_shapes().any(|s| Arc::ptr_eq(s, surface)));
        }
    }

    #[test]
    fn compiled_tracks_and_surfaces_match_the_source_at_every_sample() {
        let source =
            VectorAssets::from_gzip(include_bytes!("../assets/motor.vectors.json.gz")).unwrap();
        let packed = VectorAssets::bundled().unwrap();
        assert_eq!(source.angle_step, packed.angle_step);
        assert_eq!(source.objects.len(), packed.objects.len());
        for (a, b) in source.objects.iter().zip(&packed.objects) {
            assert_eq!((&a.id, &a.samples), (&b.id, &b.samples));
        }
        assert_eq!(source.shapes.len(), packed.shapes.len());
        for (a, b) in source.shapes.iter().zip(&packed.shapes) {
            assert_eq!(a.p, b.p);
            assert_eq!(a.f, b.f);
            assert_eq!(a.s, b.s);
            assert_eq!(a.g, b.g);
            assert_eq!((a.w, a.z, a.bounds), (b.w, b.z, b.bounds));
        }
    }
    #[test]
    fn assets_and_ranim_timeline_close_a_cycle() {
        let assets = VectorAssets::bundled().unwrap();
        assert!(assets.object_count() > 1000);
        let scene = EngineScene::new(assets);
        #[cfg(feature = "ranim")]
        assert_eq!(scene.ranim_scene().total_secs(), 8.);
        let a = scene.frame(0.);
        let b = scene.frame(360.);
        assert_eq!(frame_svg(&a), frame_svg(&b));
        assert_ne!(frame_svg(&a), frame_svg(&scene.frame(90.)));
        for angle in [0., 1.5, 45., 89.9, 90., 180., 270., 359.9] {
            let frame = scene.frame(angle);
            let mut depth = vec![f64::NEG_INFINITY; PaintGrid::COLS * PaintGrid::ROWS];
            for shape in frame.all_shapes() {
                for cell in PaintGrid::cells(shape_bounds(shape)) {
                    assert!(depth[cell] <= shape.z);
                    depth[cell] = shape.z;
                }
            }
            assert!(
                frame
                    .shapes
                    .iter()
                    .all(|s| s.p.iter().flatten().flatten().all(|v| v.is_finite()))
            );
        }
    }

    #[test]
    fn upper_shell_and_green_seat_share_both_sides_of_each_contact_arc() {
        let assets = VectorAssets::bundled().unwrap();
        let face = |id: String| {
            let track = assets.objects.iter().find(|t| t.id == id).unwrap();
            assert!(track.samples.iter().all(|i| *i == track.samples[0]));
            &assets.shapes[track.samples[0] as usize].p[0]
        };
        for i in 0..38 {
            let skirt = face(format!("/5/68/{i}"));
            let inside = face(format!("/13/seat/{i}/inside"));
            let outside = face(format!("/13/seat/{i}/outside"));
            assert_eq!(skirt[..4], inside[..4]);
            assert!(skirt[..4].iter().eq(outside[8..12].iter().rev()));
        }
    }

    #[test]
    fn cached_background_preserves_overlapping_depth_order_and_all_materials() {
        let mut assets = VectorAssets::bundled().unwrap();
        // A removable jacket can cover the former fixed backdrop. Validate
        // retention of at least half the fixed tracks in either view.
        let fixed = assets
            .objects
            .iter()
            .filter(|t| t.samples[0] >= 0 && t.samples.iter().all(|i| *i == t.samples[0]))
            .count();
        assert!(
            assets.background.len() * 2 > fixed,
            "{} of {fixed} fixed surfaces",
            assets.background.len()
        );
        let mut seed = 0x89ab_cdef_u64;
        for _ in 0..128 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let angle = (seed % 3_600_000) as f64 / 10_000.;
            let frame = assets.evaluate_pose(
                angle,
                Some(Pose {
                    wax_fraction: (seed % 101) as f64 / 100.,
                    flame_fraction: (seed % 3) as f64 / 2.,
                    wool_offset: 0.,
                    ..Pose::default()
                }),
            );
            // Disjoint surfaces may commute. Every potentially shared pixel
            // must still see nondecreasing depth, including all wool poses.
            let mut depth = vec![f64::NEG_INFINITY; PaintGrid::COLS * PaintGrid::ROWS];
            for shape in frame.all_shapes() {
                for cell in PaintGrid::cells(shape_bounds(shape)) {
                    assert!(
                        depth[cell] <= shape.z,
                        "depth inversion at {angle}°, cell {cell}"
                    );
                    depth[cell] = shape.z;
                }
            }
        }
        let optimized = assets.evaluate(37.25);
        let shared = optimized.clone();
        assert!(Arc::ptr_eq(&optimized.shapes, &shared.shapes));
        for track in &mut assets.objects {
            track.background = false;
        }
        assets.background = Arc::new(Vec::new());
        assets.foreground.clear();
        assets.moving = None;
        let reference = assets.evaluate(37.25);
        assert_eq!(optimized.all_shapes().count(), reference.shapes.len());
        let signature = |shape: &Arc<Shape>| {
            let mut values = vec![shape.p.len() as u64];
            for path in shape.p.iter() {
                values.push(path.len() as u64);
                values.extend(path.iter().flatten().map(|v| v.to_bits()));
            }
            values.push(shape.f.len() as u64);
            values.extend(shape.f.iter().flatten().map(|v| v.to_bits()));
            values.push(shape.s.len() as u64);
            values.extend(shape.s.iter().flatten().map(|v| v.to_bits()));
            values.extend(shape.g.iter().flatten().map(|v| v.to_bits()));
            values.extend([
                shape.z.to_bits(),
                shape.w.to_bits(),
                shape.offset_y.to_bits(),
            ]);
            values
        };
        let mut a: Vec<_> = optimized.all_shapes().map(signature).collect();
        let mut b: Vec<_> = reference.shapes.iter().map(signature).collect();
        a.sort();
        b.sort();
        assert_eq!(
            a, b,
            "all curves, materials and placements must be retained exactly"
        );
    }

    #[test]
    fn rejects_invalid_intervals_materials_and_indices_without_panicking() {
        let mut assets = VectorAssets {
            angle_step: 360.,
            objects: vec![ObjectTrack {
                id: "test".into(),
                samples: vec![0, 0],
                background: false,
            }],
            shapes: vec![Arc::new(Shape {
                p: vec![vec![[0., 0.]; 4]].into(),
                f: vec![[1.; 4]].into(),
                s: vec![[0.; 4]].into(),
                w: 1.,
                g: [[0.; 2]; 2],
                z: 0.,
                offset_y: 0.,
                texture: None,
                cacheable: false,
                bounds: None,
            })],
            background: Arc::default(),
            foreground: Vec::new(),
            dry_background: Arc::default(),
            dry_foreground: Vec::new(),
            moving: None,
            exterior: false,
        };
        assert!(assets.validate().is_ok());
        for step in [
            0.,
            -1.,
            f64::NAN,
            f64::INFINITY,
            f64::MIN_POSITIVE,
            7.,
            361.,
        ] {
            assets.angle_step = step;
            assert!(assets.validate().is_err(), "{step}");
        }
        assets.angle_step = 360.;
        assets.objects[0].samples[1] = 1;
        assert!(assets.validate().is_err());
        assets.objects[0].samples[1] = 0;
        Arc::make_mut(&mut assets.shapes[0]).g[0][0] = f64::NAN;
        assert!(assets.validate().is_err());
    }
}
