//! Fixed-step explicit midpoint integration with fuel-exhaustion events.
use crate::parameters::STEP;
use crate::{Engine, State};
use std::f64::consts::TAU;
impl Engine {
    // Keep the sliding direction fixed during a trial that brackets a stop.
    // A step starting at rest can stick or break away under the midpoint drive.
    fn midpoint(&self, start: &State, initial_rates: &State, dt: f64) -> State {
        let mid = start.advance(initial_rates, dt * 0.5);
        let slip = if start.omega == 0. {
            mid.omega
        } else {
            start.omega
        };
        let rates = self.rates_on_branch(&mid, self.sample_at(&mid), slip);
        let mut next = start.advance(&rates, dt);
        next.angle = next.angle.rem_euclid(TAU);
        next
    }

    pub(super) fn next_state(&self, dt: f64) -> State {
        // A bracket changes the trial duration, but each trial starts from
        // exactly the same state and therefore has the same initial rates.
        let initial_rates = self.derivative(&self.s);
        let next = self.midpoint(&self.s, &initial_rates, dt);
        if self.s.omega * next.omega >= 0. {
            return next;
        }
        let (mut lo, mut hi) = (0., dt);
        for _ in 0..32 {
            let t = (lo + hi) * 0.5;
            if self.midpoint(&self.s, &initial_rates, t).omega * self.s.omega > 0. {
                lo = t;
            } else {
                hi = t;
            }
        }
        let mut stopped = self.midpoint(&self.s, &initial_rates, hi);
        stopped.omega = 0.;
        self.midpoint(&stopped, &self.derivative(&stopped), dt - hi)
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
