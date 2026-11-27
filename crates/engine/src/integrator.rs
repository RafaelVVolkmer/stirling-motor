//! Fixed-step explicit midpoint integration with fuel-exhaustion events.
use crate::parameters::STEP;
use crate::{Engine, State};
use std::f64::consts::TAU;
impl Engine {
    /// Predict one midpoint step and wrap the displayed shaft angle into a revolution.
    pub(super) fn next_state(&self, dt: f64) -> State {
        let mid = self.s.advance(&self.derivative(&self.s), dt * 0.5);
        let mut next = self.s.advance(&self.derivative(&mid), dt);
        next.angle = next.angle.rem_euclid(TAU);
        next
    }

    /// Advance a clock tick of at most one second. Fractional steps carry over.
    pub fn advance(&mut self, seconds: f64) {
        self.advance_observing(seconds, |_| {});
    }
    /// Call the observer after every completed physical step in the supplied interval.
    pub fn advance_observing(&mut self, seconds: f64, mut after_step: impl FnMut(&Self)) {
        self.advance_until(seconds, |engine| {
            after_step(engine);
            false
        });
    }
    /// Integrate until the first accepted substep observed by `stop`, returning whether it fired.
    pub fn advance_until(&mut self, seconds: f64, mut stop: impl FnMut(&Self) -> bool) -> bool {
        if !seconds.is_finite() || seconds <= 0. {
            return false;
        }
        self.remainder += seconds.min(1.);
        let count = (self.remainder / STEP + 1e-10).floor() as usize;
        self.remainder -= count as f64 * STEP;
        for _ in 0..count {
            self.advance_step(STEP);
            if stop(self) {
                self.remainder = 0.;
                return true;
            }
        }
        false
    }

    /// Locate fuel exhaustion inside the step and integrate the unlit remainder.
    pub(crate) fn advance_step(&mut self, dt: f64) {
        let next = self.next_state(dt);
        if self.lit && next.wax <= 0. {
            let (mut lo, mut hi) = (0., dt);
            for _ in 0..32 {
                let mid = 0.5 * (lo + hi);
                if self.next_state(mid).wax > 0. {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            self.s = self.next_state(hi);
            self.s.wax = 0.;
            self.lit = false;
            self.s = self.next_state(dt - hi);
        } else {
            self.s = next;
        }
        if self.s.wick <= 400. {
            self.lit = false;
        }
    }
}
