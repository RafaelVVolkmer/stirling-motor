//! Qualitative cutaway flow. Hot-cell inventory integrates the signed molar
//! flux, so the tracers can reverse and replay without a separate animation clock.
use super::{Color, Point, Shape};
use std::sync::{Arc, OnceLock};

const CLEAR: Color = [0.; 4];
// Keep tracers inside the stamped floor and below the moving membrane.
const LOWER: f64 = -1.586 + 0.09;
const UPPER: f64 = 0.615 - 0.21;
const TRACERS: usize = 8;

// The two passages lie just inside the side edges of the removed front sector.
const LANES: [f64; 2] = [158., 71.];
const RADIUS: f64 = 0.575;

fn tracer_height(seed: f64, hot_fraction: f64) -> f64 {
    // Positive transfer to the lower (hot) cell carries both streams down.
    (seed - 2.4 * hot_fraction).rem_euclid(1.)
}

fn shape(
    path: Vec<Point>,
    axis: [Point; 2],
    fill: Vec<Color>,
    stroke: Color,
    width: f64,
    z: f64,
) -> Arc<Shape> {
    Arc::new(Shape {
        p: vec![path].into(),
        f: fill.into(),
        s: vec![stroke].into(),
        g: axis,
        w: width,
        z,
        cacheable: false,
        bounds: None,
        offset_y: 0.,
        texture: None,
    })
}

fn project(angle: f64, height: f64) -> (Point, f64) {
    let (s, c) = angle.to_radians().sin_cos();
    let (tilt, level) = 12_f64.to_radians().sin_cos();
    (
        [-4.15 + RADIUS * c, height - RADIUS * s * tilt],
        8. * (height * tilt / level + RADIUS * s * level),
    )
}

/// Reserve only the glass-free side passages at their actual camera depths.
pub(super) fn reserve(grid: &mut super::PaintGrid) {
    // The mist stays fixed. Only the small tracer dabs travel in depth.
    for s in wisps() {
        grid.insert(super::shape_bounds(s), s.z);
    }
    for &angle in &LANES {
        for i in 0..16 {
            let height = |j| LOWER + (UPPER - LOWER) * j as f64 / 16.;
            let a = project(angle - 4., height(i));
            let b = project(angle + 4., height(i + 1));
            let lower = project(angle + 4., height(i));
            let upper = project(angle - 4., height(i + 1));
            let corners = [a, b, lower, upper];
            let mut bounds = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            let mut z = f64::INFINITY;
            for (p, depth) in corners {
                let x = 800. + 100. * p[0];
                let y = 360. - 100. * p[1];
                bounds[0] = bounds[0].min(x - 4.);
                bounds[1] = bounds[1].min(y - 6.);
                bounds[2] = bounds[2].max(x + 4.);
                bounds[3] = bounds[3].max(y + 4.);
                z = z.min(depth);
            }
            grid.insert(bounds, z);
        }
    }
}

fn wisps() -> &'static [Arc<Shape>; 2] {
    static WISPS: OnceLock<[Arc<Shape>; 2]> = OnceLock::new();
    WISPS.get_or_init(|| {
        LANES.map(|angle| {
            let (foot, _) = project(angle, LOWER);
            let (head, _) = project(angle, UPPER);
            let (mid, depth) = project(angle, (LOWER + UPPER) / 2.);
            let width = 0.067;
            let path = vec![
                foot,
                [mid[0] - width, foot[1] + 0.20],
                [mid[0] - width, head[1] - 0.29],
                head,
                head,
                [mid[0] + width, head[1] - 0.19],
                [mid[0] + width, foot[1] + 0.32],
                foot,
            ];
            shape(
                path,
                [[mid[0] - width, mid[1]], [mid[0] + width, mid[1]]],
                vec![
                    [0.56, 0.32, 0.92, 0.],
                    [0.64, 0.38, 0.91, 0.22],
                    [0.56, 0.32, 0.92, 0.],
                ],
                CLEAR,
                0.,
                depth,
            )
        })
    })
}

pub(super) fn passages(hot_fraction: f64) -> Vec<Arc<Shape>> {
    let mut shapes = Vec::with_capacity(LANES.len() * (TRACERS + 1));
    shapes.extend(wisps().iter().cloned());
    for (lane, &angle) in LANES.iter().enumerate() {
        for i in 0..TRACERS {
            let seed = (i as f64 + 0.37 * lane as f64) / TRACERS as f64;
            let t = tracer_height(seed, hot_fraction);
            let h = LOWER + (UPPER - LOWER) * t;
            let bend = (std::f64::consts::TAU * (1.3 * t + 3.7 * seed)).sin();
            let (p, z) = project(angle + 4. * bend, h);
            // Feather the wrap at the ends of the illustrated passage.
            let fade = (10. * t.min(1. - t)).min(1.);
            let q = [p[0] + 0.003 * bend, p[1] + 0.019];
            shapes.push(shape(
                vec![p, p, q, q],
                [p, q],
                vec![CLEAR],
                [0.82, 0.65, 1., 0.84 * fade],
                1.8,
                z + 0.02,
            ));
        }
    }
    shapes
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_tracers_are_visible_only_in_the_open_chamber() {
        let scene = super::super::VectorAssets::bundled().unwrap();
        let run = stirling_experiment::Experiment::prepared();
        let pose = crate::Pose::from(&run.reading());
        let count = |view: &super::super::VectorAssets| {
            view.evaluate_pose(run.angle(), Some(pose))
                .all_shapes()
                .filter(|s| s.s[0][..3] == [0.82, 0.65, 1.] && s.w == 1.8)
                .count()
        };
        assert_eq!(count(&scene), LANES.len() * TRACERS);
        assert_eq!(count(&scene.exterior_view().unwrap()), 0);
    }
    #[test]
    fn transfer_to_the_hot_cell_descends_and_reverses_at_both_edges() {
        for seed in [0.30, 0.68] {
            let first = tracer_height(seed, 0.48);
            assert!(tracer_height(seed, 0.49) < first);
            assert!(tracer_height(seed, 0.47) > first);
        }
        let a = passages(0.48);
        let b = passages(0.48);
        assert!(a.iter().zip(b).all(|(s, t)| s.p == t.p && s.s == t.s));
    }
}
