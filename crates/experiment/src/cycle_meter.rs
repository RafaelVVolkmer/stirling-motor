//! Work and wall heat between successive passages through the same shaft orientation.
use crate::Reading;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use stirling_engine::{AMBIENT, MATRIX_CAPACITY, WOOL_MASS};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Lap {
    pub work: f64,
    pub hot: f64,
    pub storage_change: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
struct Crossing {
    rotation: f64,
    work: f64,
    stored: f64,
}

fn stored(r: &Reading) -> f64 {
    let capacity = MATRIX_CAPACITY * (r.sample.parameters.wool_mass / WOOL_MASS);
    r.state.energy + capacity * 0.5 * ((r.state.matrix - AMBIENT) + (r.state.matrix_cold - AMBIENT))
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub(crate) struct CycleMeter {
    // The last zero crossing anchors the work and thermal energy differences.
    anchor: Option<Crossing>,
    // Signed heat from the hot wall since the anchor, in joules.
    heat: f64,
    pub last: Option<Lap>,
}

impl CycleMeter {
    pub(crate) fn start(r: &Reading) -> Self {
        Self {
            anchor: (r.state.angle == 0.).then(|| Crossing {
                rotation: r.state.rotation,
                work: r.state.work_j,
                stored: stored(r),
            }),
            ..Self::default()
        }
    }

    pub(crate) fn observe(mut self, a: &Reading, b: &Reading) -> Self {
        let dt = b.state.elapsed - a.state.elapsed;
        if dt == 0. {
            return self;
        }
        let from = a.sample.gas_wall_w[0];
        let to = b.sample.gas_wall_w[0];
        let travel = b.state.rotation - a.state.rotation;
        if travel.abs() >= TAU {
            // More than one zero crossing may lie between these two observations.
            return Self::start(b);
        }
        let delta = b.state.angle - a.state.angle;
        if (travel > 0. && delta < 0.) || (travel < 0. && delta > 0.) {
            let (span, offset) = if travel > 0. {
                (delta + TAU, TAU - a.state.angle)
            } else {
                (delta - TAU, -a.state.angle)
            };
            let t = if offset == 0. {
                0.
            } else {
                (offset / span).clamp(0., 1.)
            };
            let rotation = a.state.rotation + offset;
            // Hermite interpolation in angle. At each endpoint dW/dθ = p dV/dθ.
            let slope = |r: &Reading| {
                r.sample.pressure * r.sample.parameters.membrane_area() * r.sample.link.dy
            };
            let work = a.state.work_j
                + t * t * (3. - 2. * t) * (b.state.work_j - a.state.work_j)
                + span * t * (1. - t) * ((1. - t) * slope(a) - t * slope(b));
            let at = from + t * (to - from);
            let energy = stored(a) + t * (stored(b) - stored(a));
            if let Some(start) = self.anchor
                && (rotation - start.rotation).abs() > PI
            {
                self.last = Some(Lap {
                    work: work - start.work,
                    hot: self.heat + 0.5 * dt * t * (from + at),
                    storage_change: energy - start.stored,
                });
            }
            self.anchor = Some(Crossing {
                rotation,
                work,
                stored: energy,
            });
            self.heat = 0.5 * dt * (1. - t) * (at + to);
        } else if self.anchor.is_some() {
            self.heat += 0.5 * dt * (from + to);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Experiment, quantities::get};
    use stirling_engine::{ATM, Engine, PhysicalParameters, R, STEP};

    #[test]
    fn plotted_lap_matches_a_solver_step_heat_and_work_reference() {
        let mut engine = Engine::preheated();
        engine.kick();
        let mut run = Experiment::from_engine(engine.clone());
        let initial = run.reading();
        assert!(initial.cycle.last.is_none());
        let mut flux = initial.sample.gas_wall_w;
        let mut rotation = initial.state.rotation;
        let mut work = initial.state.work_j;
        let mut heat = [0.; 2];
        let mut reference_work = 0.;
        let crossed = engine.advance_until(1., |engine| {
            let s = engine.state();
            let incoming = engine.sample().gas_wall_w;
            let end = s.rotation >= TAU;
            let f = if end {
                (TAU - rotation) / (s.rotation - rotation)
            } else {
                1.
            };
            for i in 0..2 {
                heat[i] += STEP * f * (flux[i] + 0.5 * f * (incoming[i] - flux[i]));
            }
            reference_work = work + f * (s.work_j - work) - initial.state.work_j;
            rotation = s.rotation;
            work = s.work_j;
            flux = incoming;
            end
        });
        assert!(crossed);
        run.advance(engine.state().elapsed);
        let r = run.reading();
        let lap = r.cycle.last.unwrap();
        for (observed, reference) in [
            (lap.hot, heat[0]),
            (get("lap_cold").unwrap().value(&r).unwrap(), -heat[1]),
        ] {
            assert!(
                (observed - reference).abs() < 0.005 * reference.abs(),
                "{observed} vs {reference}"
            );
        }
        assert!((lap.work - reference_work).abs() < 1e-5);
        let value = |key| get(key).unwrap().value(&r).unwrap();
        assert_eq!(value("lap_efficiency"), lap.work / lap.hot);
        assert!((value("pressure_volume") - r.moles * R * value("mean_gas")).abs() < 1e-12);
        assert!((value("face_force") - value("force") - ATM * value("area")).abs() < 1e-12);
        assert!(
            (value("net_heat") - value("interval_work") - (r.state.energy - initial.state.energy))
                .abs()
                < 1e-12
        );
        assert_eq!(value("carnot"), 1. - r.state.cold_wall / r.state.hot_wall);
        let mut invalid = r;
        invalid.cycle.last.as_mut().unwrap().hot = 0.;
        assert_eq!(get("lap_efficiency").unwrap().value(&invalid), None);
        invalid.state.hot_wall = invalid.state.cold_wall;
        assert_eq!(get("carnot").unwrap().value(&invalid), Some(0.));
    }

    #[test]
    fn elliptical_pv_path_has_signed_analytic_lap_work() {
        // The samples specify an analytic antiderivative of p dV. Crossings
        // lie between samples in both directions, with no initial zero anchor.
        let seed = Experiment::default().reading();
        for direction in [-1., 1.] {
            let (a, b, p0) = (1.3e-5, 1400., 101325.);
            let reading = |i: usize| {
                let mut r = seed;
                let t = i as f64 * 0.027;
                let theta = 0.38 + direction * t;
                let (sin, cos) = theta.sin_cos();
                r.state.elapsed = t;
                r.state.rotation = theta;
                r.state.angle = theta.rem_euclid(TAU);
                r.sample.pressure = p0 + b * cos;
                r.sample.link.dy = a * cos / r.sample.parameters.membrane_area();
                r.state.work_j = a * (p0 * sin + b * (theta / 2. + (2. * theta).sin() / 4.));
                r.sample.gas_wall_w[0] = 2.;
                r.state.energy = 30. + t * 0.1;
                r
            };
            let mut prev = reading(0);
            let mut meter = CycleMeter::start(&prev);
            for i in 1..550 {
                let next = reading(i);
                meter = meter.observe(&prev, &next);
                prev = next;
            }
            let lap = meter.last.unwrap();
            assert!((lap.work - direction * PI * a * b).abs() < 1e-8);
            assert!((lap.hot - 2. * TAU).abs() < 1e-12);
            assert!((lap.storage_change - 0.1 * TAU).abs() < 1e-12);
        }
    }

    #[test]
    fn rocking_across_zero_never_completes_a_turn() {
        let mut previous = Experiment::default().reading();
        let mut meter = previous.cycle;
        for rotation in [0.1_f64, -0.15, 0.2, -0.1] {
            let mut next = previous;
            next.state.elapsed += 0.01;
            next.state.rotation = rotation;
            next.state.angle = rotation.rem_euclid(TAU);
            meter = meter.observe(&previous, &next);
            previous = next;
            assert!(meter.last.is_none());
        }
        for rotation in [-2., -4., -6.4] {
            let mut next = previous;
            next.state.elapsed += 0.01;
            next.state.rotation = rotation;
            next.state.angle = rotation.rem_euclid(TAU);
            meter = meter.observe(&previous, &next);
            previous = next;
        }
        assert!(meter.last.is_some());
    }

    #[test]
    fn rolling_history_retains_lap_measurements_on_import_and_branch() {
        let mut run = Experiment::prepared();
        run.kick();
        for _ in 0..32 {
            run.advance(1.);
        }
        let file = run.export_trial().unwrap();
        Experiment::verify_trial(&file).unwrap();
        let mut copy = Experiment::import_trial(&file).unwrap();
        assert!(run.history_view().front().unwrap().state.elapsed > 0.);
        for (r, other) in run.history_view().iter().zip(copy.history_view().iter()) {
            assert_eq!(other.cycle, r.cycle);
        }
        let mark = run.checkpoint();
        run.advance(0.123);
        copy.advance(0.123);
        assert_eq!(run.reading().cycle, copy.reading().cycle);
        run.restore(&mark);
        run.advance(0.123);
        assert_eq!(run.reading().cycle, copy.reading().cycle);
    }

    #[test]
    fn both_orientations_use_the_same_wall_heat_and_work_interval() {
        let p = PhysicalParameters {
            wool_mass: 0.0041,
            gas_film: 75.,
            regenerator_ua: 0.2,
            ..Default::default()
        };
        let hot = Engine::preheated_with(p).unwrap();
        for direction in [-1., 1.] {
            let mut mark = hot.checkpoint();
            mark.state.omega = direction * 44.;
            let mut engine = Engine::resume(p, mark).unwrap();
            let mut previous = engine.sample();
            let mut run = Experiment::from_engine(engine.clone());
            let mut angle = 0.;
            let mut heat = [0.; 2];
            let mut pv = 0.;
            assert!(engine.advance_until(1., |e| {
                let current = e.sample();
                let turn = e.state().rotation;
                let reached = direction * turn >= TAU;
                let f = if reached {
                    (direction * TAU - angle) / (turn - angle)
                } else {
                    1.
                };
                for (i, total) in heat.iter_mut().enumerate() {
                    *total += STEP
                        * f
                        * (previous.gas_wall_w[i]
                            + f * (current.gas_wall_w[i] - previous.gas_wall_w[i]) / 2.);
                }
                let dv = (current.vh - previous.vh) + (current.vc - previous.vc);
                pv +=
                    f * dv * (previous.pressure + f * (current.pressure - previous.pressure) / 2.);
                previous = current;
                angle = turn;
                reached
            }));
            run.advance(engine.state().elapsed);
            let r = run.reading();
            let lap = r.cycle.last.unwrap();
            assert!((lap.work - pv).abs() < 5e-5, "{direction}: {lap:?} vs {pv}");
            for (q, wall) in [
                (lap.hot, heat[0]),
                (get("lap_cold").unwrap().value(&r).unwrap(), -heat[1]),
            ] {
                assert!(
                    (q - wall).abs() < 0.001 + 0.01 * wall.abs(),
                    "{direction}: {q} vs {wall}"
                );
            }
        }
    }
}
