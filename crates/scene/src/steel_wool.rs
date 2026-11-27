//! A fixed-seed fibre bundle moves rigidly with the displacer.
use std::f64::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

use crate::scene::{Color, Point, Shape};
use stirling_engine::{CENTRAL, linkage};

const HEIGHT: f64 = 0.803_333_333_333_333_3;
const Y_PROJECT: f64 = 1.25 * 0.978_147_600_733_805_7;
const Y_DEPTH: f64 = 10.0 * 0.207_911_690_817_759_31;
type Vec3 = [f64; 3];

struct Wool {
    shapes: Vec<Shape>,
    outline: Vec<Point>,
}

static WOOL: OnceLock<Wool> = OnceLock::new();

/// Nominal top of the bundle at the eyelet and nylon endpoint.
fn top(angle_deg: f64) -> f64 {
    let angle = if angle_deg.is_finite() {
        angle_deg.rem_euclid(360.0)
    } else {
        0.0
    };
    let displacement = linkage(angle.to_radians()).rope_floor - linkage(1.5 * PI).rope_floor;
    -0.216_666_666_666_666_7 + 0.65 * displacement / (2. * CENTRAL)
}

/// Project relative to the chamber centre in x and the eyelet in y.
fn project([x, y, z]: Vec3) -> Point {
    [
        -4.15 + 1.25 * (0.848_048_096_156_426 * x - 0.529_919_264_233_204_9 * z),
        -0.18
            + 1.25
                * (-0.110_176_410_223_628_62 * x + 0.978_147_600_733_805_7 * y
                    - 0.176_319_113_566_664_27 * z),
    ]
}

fn depth([x, y, z]: Vec3) -> f64 {
    10.0 * (0.518_339_256_892_333 * x + 0.207_911_690_817_759_31 * y + 0.829_516_210_562_279_8 * z)
}

fn grey(value: u8, alpha: f64) -> Color {
    let v = value as f64 / 255.0;
    [v, v, v, alpha]
}

/// Generate repeatable fibre locations from a fixed local seed.
struct Rng(u64);
impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / ((1_u64 << 53) as f64)
    }
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }
}

/// Vary the rounded envelope radius with height and azimuth.
fn surface(v: f64, azimuth: f64, lift: f64) -> Vec3 {
    let v = v.clamp(0.002, 0.998);
    let envelope = (PI * v).sin().powf(0.61);
    let corrugation = 0.94
        + 0.048 * (5.0 * azimuth + 8.0 * v).sin()
        + 0.032 * (9.0 * azimuth - 11.0 * v).cos()
        + 0.018 * (17.0 * azimuth + 23.0 * v).sin();
    let r = (0.405 * envelope * corrugation + lift * envelope).clamp(0.0, 0.435);
    [
        0.019 * envelope * (7.0 * v).sin() + r * azimuth.sin(),
        -HEIGHT * v + 0.008 * envelope * (4.0 * azimuth + 13.0 * v).sin(),
        0.014 * envelope * (9.0 * v).sin() + r * azimuth.cos(),
    ]
}

/// Convert Catmull–Rom segments to cubic Béziers for smooth magnification.
fn cubic_path(points: &[Point], closed: bool) -> Vec<Point> {
    let n = points.len();
    if n < 2 {
        return Vec::new();
    }
    let mut path = Vec::with_capacity(if closed { n * 4 } else { (n - 1) * 4 });
    for i in 0..if closed { n } else { n - 1 } {
        let a = points[if i == 0 {
            if closed { n - 1 } else { 0 }
        } else {
            i - 1
        }];
        let b = points[i];
        let c = points[(i + 1) % n];
        let d = points[if i + 2 >= n {
            if closed { (i + 2) % n } else { n - 1 }
        } else {
            i + 2
        }];
        path.extend_from_slice(&[
            b,
            [b[0] + (c[0] - a[0]) / 6.0, b[1] + (c[1] - a[1]) / 6.0],
            [c[0] - (d[0] - b[0]) / 6.0, c[1] - (d[1] - b[1]) / 6.0],
            c,
        ]);
    }
    path
}

fn strand(
    shapes: &mut Vec<Shape>,
    all_points: &mut Vec<Point>,
    points: &[Vec3],
    width: f64,
    shade: u8,
    glint: bool,
) {
    let projected: Vec<Point> = points.iter().copied().map(project).collect();
    all_points.extend_from_slice(&projected);
    // Short depth-sorted segments let the shell occlude individual fibres.
    let z = points.iter().copied().map(depth).sum::<f64>() / points.len() as f64;
    let path = cubic_path(&projected, false);
    let g = [projected[0], projected[projected.len() - 1]];
    // A broad reflection on the upper left gives the bundle volume while
    // individual fibres retain their own brightness and occlude one another.
    let midpoint = points[points.len() / 2];
    let nx = (project(midpoint)[0] + 4.15) / 0.52;
    let ny = 1. + 2. * midpoint[1] / HEIGHT;
    let light = (0.68 - 0.37 * nx + 0.28 * ny).clamp(0.30, 1.);
    let shade = (f64::from(shade) * light) as u8;
    shapes.push(Shape {
        p: vec![path.clone()].into(),
        f: vec![grey(0, 0.0)].into(),
        s: vec![grey(27, 0.62)].into(),
        w: width + 0.26,
        g,
        z: z + 0.015,
        texture: None,
        offset_y: 0.0,
        cacheable: true,
        bounds: None,
    });
    shapes.push(Shape {
        p: vec![path].into(),
        f: vec![grey(0, 0.0)].into(),
        s: vec![
            grey(shade.saturating_sub(34), 0.87),
            grey(shade, 0.98),
            grey(shade.saturating_sub(45), 0.82),
        ]
        .into(),
        w: width,
        g,
        z: z + 0.025,
        texture: None,
        offset_y: 0.0,
        cacheable: true,
        bounds: None,
    });
    if glint && projected.len() > 5 {
        let first = projected.len() / 3;
        let last = (first + 4).min(projected.len());
        shapes.push(Shape {
            p: vec![cubic_path(&projected[first..last], false)].into(),
            f: vec![grey(0, 0.0)].into(),
            s: vec![grey(shade.saturating_add(40), 0.74)].into(),
            w: width * 0.40,
            g,
            z: z + 0.03,
            texture: None,
            offset_y: 0.0,
            cacheable: true,
            bounds: None,
        });
    }
}

fn cross(o: Point, a: Point, b: Point) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    let mut lower = Vec::<Point>::new();
    for &p in &points {
        while lower.len() > 1 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper = Vec::<Point>::new();
    for &p in points.iter().rev() {
        while upper.len() > 1 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn build() -> Wool {
    let mut rng = Rng(0x5aee_1f1b_2026_1126);
    let mut shapes = Vec::with_capacity(1200);
    let mut all_points = Vec::with_capacity(9000);

    // Inset the irregular shadow to preserve dark gaps between the outer fibres.
    let mut surface_points = Vec::new();
    for i in 0..50 {
        for j in 0..72 {
            surface_points.push(project(surface(
                (i as f64 + 0.5) / 50.0,
                j as f64 * TAU / 72.0,
                -0.008,
            )));
        }
    }
    let envelope = hull(surface_points);
    let center = project([0.0, -HEIGHT * 0.5, 0.0]);
    let mut shadow = Vec::new();
    for (i, p) in envelope.iter().enumerate() {
        let scale = 0.945 + 0.018 * (i as f64 * 1.97).sin();
        shadow.push([
            center[0] + scale * (p[0] - center[0]),
            center[1] + scale * (p[1] - center[1]),
        ]);
    }
    shapes.push(Shape {
        p: vec![cubic_path(&shadow, true)].into(),
        f: vec![grey(46, 0.97), grey(72, 0.98), grey(29, 0.98)].into(),
        s: vec![grey(0, 0.0)].into(),
        w: 0.0,
        g: [
            [center[0] - 0.38, center[1] + 0.22],
            [center[0] + 0.38, center[1] - 0.22],
        ],
        z: depth([0.0, -HEIGHT * 0.5, -0.05]),
        texture: None,
        offset_y: 0.0,
        cacheable: true,
        bounds: None,
    });

    // Overlap differently oriented locks on the visible hemisphere and rim.
    const SHADES: [u8; 7] = [111, 141, 168, 198, 141, 168, 224];
    for i in 0..620 {
        let v = rng.between(0.025, 0.975);
        let azimuth = if i < 510 {
            rng.between(-1.12, 2.17)
        } else {
            rng.between(-PI, PI)
        };
        let span_v = rng.between(0.028, 0.12);
        let span_a = rng.between(0.10, 0.46);
        let phase = rng.between(0.0, TAU);
        let turns = rng.between(0.65, 1.55);
        let slant = rng.between(-0.95, 0.95);
        let lift = rng.between(-0.018, 0.016);
        let width = rng.between(0.34, 0.72);
        let mut points = Vec::with_capacity(16);
        for j in 0..16 {
            let t = j as f64 / 15.0;
            let q = phase + t * TAU * turns;
            let u =
                v + span_v * (q.sin() + slant * (2.0 * t - 1.0)) + 0.006 * (3.1 * q + phase).sin();
            let a = azimuth + span_a * (q.cos() + 0.55 * (t - 0.5)) + 0.025 * (2.7 * q).sin();
            points.push(surface(u, a, lift + 0.003 * (2.0 * q).sin()));
        }
        strand(
            &mut shapes,
            &mut all_points,
            &points,
            width,
            (f64::from(SHADES[i % SHADES.len()]) * (0.79 + 0.28 * (azimuth + 0.48).cos().max(0.)))
                .min(249.) as u8,
            i % 5 == 0,
        );
    }

    // Fold longer fibres over the tuft in short depth-sorted segments.
    for i in 0..82 {
        let start_v = rng.between(0.08, 0.92);
        let start_a = rng.between(-1.05, 2.05);
        let drift = rng.between(-0.28, 0.28);
        let bend = rng.between(-0.75, 0.75);
        let phase = rng.between(0.0, TAU);
        let mut points = Vec::with_capacity(15);
        for j in 0..15 {
            let t = j as f64 / 14.0;
            points.push(surface(
                start_v + drift * (t - 0.5) + 0.023 * (t * TAU * 1.8 + phase).sin(),
                start_a + bend * (t - 0.5) + 0.12 * (t * TAU + phase).sin(),
                0.014 + 0.006 * (t * PI).sin(),
            ));
        }
        strand(
            &mut shapes,
            &mut all_points,
            &points,
            rng.between(0.31, 0.55),
            SHADES[(i + 3) % SHADES.len()],
            i % 7 == 0,
        );
    }

    // Keep the frayed edge inside the chamber clearance.
    for i in 0..70 {
        let v = rng.between(0.025, 0.975);
        let a = if i % 2 == 0 { -1.01 } else { 2.13 } + rng.between(-0.18, 0.18);
        let phase = rng.between(0.0, TAU);
        let mut points = Vec::new();
        for j in 0..11 {
            let t = j as f64 / 10.0;
            points.push(surface(
                v + 0.027 * (t * TAU + phase).sin(),
                a + 0.12 * (t * TAU).cos(),
                0.018 + 0.012 * (t * PI).sin(),
            ));
        }
        strand(
            &mut shapes,
            &mut all_points,
            &points,
            0.35,
            SHADES[(i + 2) % SHADES.len()],
            false,
        );
    }

    // Anchor the upper fibres around the eyelet.
    for i in 0..18 {
        let a = i as f64 * TAU / 18.0;
        let mut points = Vec::new();
        for j in 0..9 {
            let t = j as f64 / 8.0;
            let mut p = surface(0.005 + 0.045 * t, a + 0.4 * (PI * t).sin(), 0.0);
            if j == 0 {
                p = [0.009 * a.sin(), -0.001, 0.009 * a.cos()];
            }
            points.push(p);
        }
        strand(&mut shapes, &mut all_points, &points, 0.40, 168, i % 4 == 0);
    }

    let outline = hull(all_points);
    for shape in &mut shapes {
        shape.bounds = Some(crate::scene::shape_bounds(shape));
    }
    Wool { shapes, outline }
}

pub fn shapes(angle_deg: f64) -> Vec<Arc<Shape>> {
    placed_shapes(angle_deg, 0.)
}
pub(crate) fn placed_shapes(angle_deg: f64, extra: f64) -> Vec<Arc<Shape>> {
    let wool = WOOL.get_or_init(build);
    let dy = top(angle_deg) + extra / Y_PROJECT;
    let sy = Y_PROJECT * dy;
    wool.shapes
        .iter()
        .map(|template| {
            let mut shape = template.clone();
            shape.offset_y = sy;
            shape.z += Y_DEPTH * dy;
            Arc::new(shape)
        })
        .collect()
}

/// Conservative envelope of the entire rigid stroke, including Bézier controls.
/// The normalized displacer remains in [0, 1], so this covers intermediate angles.
pub(crate) fn motion_envelope() -> ([f64; 4], f64) {
    let wool = WOOL.get_or_init(build);
    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut minimum = f64::INFINITY;
    let low = -0.31;
    let high = 0.72;
    for shape in &wool.shapes {
        minimum = minimum.min(shape.z + Y_DEPTH * low);
        let pad = shape.w * 0.5 + 2.;
        for p in shape.p.iter().flatten() {
            bounds[0] = bounds[0].min(800. + 100. * p[0] - pad);
            bounds[1] = bounds[1].min(360. - 100. * (p[1] + Y_PROJECT * high) - pad);
            bounds[2] = bounds[2].max(800. + 100. * p[0] + pad);
            bounds[3] = bounds[3].max(360. - 100. * (p[1] + Y_PROJECT * low) + pad);
        }
    }
    (bounds, minimum)
}

/// Displacer is normalized to [0, 1]; this bound is valid for every angle.
pub fn minimum_depth() -> f64 {
    WOOL.get_or_init(build)
        .shapes
        .iter()
        .map(|s| s.z)
        .fold(f64::INFINITY, f64::min)
        + Y_DEPTH * -0.216_666_666_666_666_7
        - 1e-9
}

/// Return the hit and highlight outline in uncropped 1600 × 900 SVG coordinates.
pub fn outline_pixels(angle_deg: f64) -> Vec<Point> {
    let sy = Y_PROJECT * top(angle_deg);
    WOOL.get_or_init(build)
        .outline
        .iter()
        .map(|p| [800.0 + 100.0 * p[0], 450.0 - 100.0 * (p[1] + sy)])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fuzz_rigid_motion_keeps_geometry_materials_and_depth_bound() {
        let reference = shapes(0.);
        let minimum = minimum_depth();
        let mut seed = 0x9e37_79b9_u64;
        for _ in 0..360 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let angle = (seed % 36_000) as f64 / 100.;
            let frame = shapes(angle);
            assert_eq!(frame.len(), reference.len());
            for (a, b) in reference.iter().zip(&frame) {
                assert!(Arc::ptr_eq(&a.p, &b.p));
                assert!(Arc::ptr_eq(&a.f, &b.f));
                assert!(Arc::ptr_eq(&a.s, &b.s));
                assert!(b.cacheable);
                assert!(b.z >= minimum);
                assert!(b.offset_y.is_finite());
            }
        }
        for angle in [360., f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let frame = shapes(angle);
            assert_eq!(frame[0].offset_y, reference[0].offset_y);
        }
    }
}
