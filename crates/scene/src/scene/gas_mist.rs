//! Qualitative cutaway flow. Hot-cell inventory integrates the signed molar
//! flux, so the tracers can reverse and replay without a separate animation clock.
use super::{Color, Point, Shape};
use std::sync::Arc;

const CLEAR: Color = [0.; 4];
// Keep tracers inside the stamped floor and below the moving membrane.
const LOWER: f64 = -1.586 + 0.09;
const UPPER: f64 = 0.615 - 0.21;
const TRACERS: usize = 8;

const TRAVEL_PER_FRACTION: f64 = 2.4;
const CHAMBER_RADIUS: f64 = 0.575;
// The wool is porous out to roughly 0.52 projected units at its waist.
const FIBRE_RADIUS: f64 = 0.49;

fn tracer_height(seed: f64, hot_fraction: f64) -> f64 {
    // Positive transfer to the lower (hot) cell carries both streams down.
    (seed - TRAVEL_PER_FRACTION * hot_fraction).rem_euclid(1.)
}

fn shape(
    path: Vec<Point>,
    axis: [Point; 2],
    fill: Vec<Color>,
    stroke: Vec<Color>,
    width: f64,
    z: f64,
) -> Arc<Shape> {
    Arc::new(Shape {
        p: vec![path].into(),
        f: fill.into(),
        s: stroke.into(),
        g: axis,
        w: width,
        z,
        cacheable: false,
        bounds: None,
        offset_y: 0.,
        texture: None,
    })
}

fn project(radius: f64, angle: f64, height: f64) -> (Point, f64) {
    let (s, c) = angle.to_radians().sin_cos();
    let (tilt, level) = 12_f64.to_radians().sin_cos();
    (
        [-4.15 + radius * c, height - radius * s * tilt],
        8. * (height * tilt / level + radius * s * level),
    )
}

// The annular passage opens out at either end of the porous wool. The height
// of a tracer follows signed gas transfer. The wool only bends its path.
const SEGMENTS: usize = 8;
const TRACER_WIDTH: f64 = 3.3;
const JITTER: f64 = 2.5;

#[derive(Clone, Copy)]
struct Passage {
    chamber_angle: f64,
    wool_angle: f64,
}

const PASSAGES: [Passage; 2] = [
    Passage {
        chamber_angle: 127.,
        wool_angle: 153.,
    },
    Passage {
        chamber_angle: 95.,
        wool_angle: 72.,
    },
];

impl Passage {
    fn center(self, t: f64, wool_height: f64, offset: f64) -> (Point, f64) {
        let h = LOWER + (UPPER - LOWER) * t;
        let waist = crate::studio::lobe(h - wool_height, 0.53);
        project(
            CHAMBER_RADIUS + waist * (FIBRE_RADIUS - CHAMBER_RADIUS),
            self.chamber_angle + waist * (self.wool_angle - self.chamber_angle) + offset,
            h,
        )
    }

    fn tracer(self, t: f64, speed: f64, seed: f64, wool_height: f64) -> Arc<Shape> {
        // The taper trails the measured flow and collapses to a dot at rest.
        let tail =
            (t - (speed * (0.028 + 0.012 * (31. * seed).sin())).clamp(-0.046, 0.046)).clamp(0., 1.);
        let point = |u| {
            self.center(
                u,
                wool_height,
                JITTER * (std::f64::consts::TAU * (1.25 * u + 3.7 * seed)).sin(),
            )
        };
        let (head, z) = point(t);
        let mut curve = [0., 1. / 3., 2. / 3., 1.].map(|f| point(tail + f * (t - tail)).0);
        if (t - tail).abs() < 0.002 {
            curve[0][1] -= 0.004;
        }
        let fade = (12. * t.min(1. - t)).min(1.);
        shape(
            curve.to_vec(),
            [curve[0], head],
            vec![CLEAR],
            vec![
                [0.62, 0.28, 0.99, 0.18 * fade],
                [0.86, 0.59, 1., 0.73 * fade],
                [0.98, 0.86, 1., 0.98 * fade],
            ],
            TRACER_WIDTH,
            z + 0.02,
        )
    }
}

/// Reserve the swept footprint at the local depth so fixed sheets can still
/// be flattened behind the animated gas. The tail can reach an adjacent slab.
pub(super) fn reserve(grid: &mut super::PaintGrid) {
    let step = (UPPER - LOWER) / SEGMENTS as f64;
    for lane in PASSAGES {
        let lo = lane.chamber_angle.min(lane.wool_angle) - JITTER;
        let hi = lane.chamber_angle.max(lane.wool_angle) + JITTER;
        for i in 0..SEGMENTS {
            let h = LOWER + i as f64 * step;
            let left = project(CHAMBER_RADIUS, hi, h).0[0].min(project(FIBRE_RADIUS, hi, h).0[0]);
            let right = project(CHAMBER_RADIUS, lo, h).0[0].max(project(FIBRE_RADIUS, lo, h).0[0]);
            let tilt = 12_f64.to_radians().sin();
            let min_y = h - CHAMBER_RADIUS * tilt;
            let min_sin = lo.to_radians().sin().min(hi.to_radians().sin());
            let max_y = h + step - FIBRE_RADIUS * tilt * min_sin;
            let depth = project(FIBRE_RADIUS, lo, h - step)
                .1
                .min(project(FIBRE_RADIUS, hi, h - step).1);
            grid.insert(
                [
                    800. + 100. * left - 4.,
                    360. - 100. * max_y - 4.,
                    800. + 100. * right + 4.,
                    360. - 100. * min_y + 4.,
                ],
                depth,
            );
        }
    }
}

pub(super) fn passages(
    hot_fraction: f64,
    hot_fraction_rate: f64,
    wool_height: f64,
) -> Vec<Arc<Shape>> {
    let mut shapes = Vec::with_capacity(PASSAGES.len() * TRACERS);
    for (side, passage) in PASSAGES.iter().enumerate() {
        for i in 0..TRACERS {
            let seed =
                (i as f64 + 0.37 * side as f64 + 0.19 * (2.7 * i as f64).sin()) / TRACERS as f64;
            shapes.push(passage.tracer(
                tracer_height(seed, hot_fraction),
                -TRAVEL_PER_FRACTION * hot_fraction_rate,
                seed,
                wool_height,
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
                .filter(|s| {
                    s.w == TRACER_WIDTH && s.s.last().is_some_and(|c| c[..3] == [0.98, 0.86, 1.])
                })
                .count()
        };
        assert_eq!(count(&scene), PASSAGES.len() * TRACERS);
        assert_eq!(count(&scene.exterior_view().unwrap()), 0);
    }
    #[test]
    fn cutaway_keeps_air_particles_and_draws_only_strokes_for_transfer() {
        let scene = super::super::VectorAssets::bundled().unwrap();
        let run = stirling_experiment::Experiment::prepared();
        let pose = crate::Pose::from(&run.reading());
        for (view, expected) in [(&scene, 12), (&scene.exterior_view().unwrap(), 0)] {
            let frame = view.evaluate_pose(run.angle(), Some(pose));
            for color in [[1., 0.51373, 0.53725], [0.2, 0.69412, 1.]] {
                assert_eq!(
                    frame
                        .all_shapes()
                        .filter(|s| s.f.len() == 1 && s.f[0][..3] == color && s.f[0][3] > 0.85)
                        .count(),
                    expected
                );
            }
        }
        assert!(
            passages(0.5, 0.2, -0.5)
                .iter()
                .all(|s| s.f.iter().all(|c| c[3] == 0.))
        );
    }
    #[test]
    fn gas_boundaries_follow_the_rendered_strips_when_the_wool_moves_independently() {
        let scene = super::super::VectorAssets::bundled().unwrap();
        let pose = crate::Pose::from(&stirling_experiment::Experiment::prepared().reading());
        for angle in [0., 82.5, 181., 357.5] {
            let initial = scene.evaluate_pose(angle, Some(pose));
            let lift = 0.19;
            let moved = scene.evaluate_pose(
                angle,
                Some(crate::Pose {
                    wool_offset: pose.wool_offset + lift,
                    ..pose
                }),
            );
            for (cell, rgb) in [[1., 0.24, 0.20], [0.18, 0.56, 1.]].into_iter().enumerate() {
                let edges = &moved.gas_edges[cell];
                let strips: Vec<_> = moved
                    .all_shapes()
                    .filter(|s| s.f.len() == 4 && s.f[0][..3] == rgb)
                    .collect();
                assert_eq!(edges.len(), 15);
                assert_eq!(strips.len(), edges.len() - 1);
                for pair in edges.windows(2) {
                    assert!(strips.iter().any(|s| {
                        let p = &s.p[0];
                        pair == [[p[0], p[11]], [p[3], p[7]]]
                    }));
                }
                for (before, after) in initial.gas_edges[cell].iter().zip(edges) {
                    assert_eq!(after[cell], before[cell]);
                    assert!((after[1 - cell][1] - before[1 - cell][1] - lift).abs() < 1e-12);
                }
            }
        }
    }
    #[test]
    fn tracer_tails_flip_with_flow_and_stay_short_at_rest() {
        for passage in PASSAGES {
            let tail = |speed| {
                let s = passage.tracer(0.5, speed, 0.3, -0.55);
                s.g[1][1] - s.g[0][1]
            };
            assert!(tail(1.) > 0.025 && tail(-1.) < -0.025 && tail(0.).abs() < 0.01);
        }
    }
    #[test]
    fn transfer_to_the_hot_cell_descends_and_reverses_at_both_edges() {
        for seed in [0.30, 0.68] {
            let first = tracer_height(seed, 0.48);
            assert!(tracer_height(seed, 0.49) < first);
            assert!(tracer_height(seed, 0.47) > first);
        }
        let a = passages(0.48, 0.25, -0.5);
        let b = passages(0.48, 0.25, -0.5);
        assert!(a.iter().zip(b).all(|(s, t)| s.p == t.p && s.s == t.s));
    }
}
