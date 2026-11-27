//! SI model of the coupled engine. The shaft and displacer evolve in physical time.
#![deny(missing_docs)]
use std::f64::consts::TAU;
mod combustion;
mod dynamics;
mod gas;
mod integrator;
mod kinematics;
mod mechanism;
mod parameters;
mod state;
mod thermal_network;
use kinematics::volumes;
pub use kinematics::{Linkage, Reactions, elastic_force, linkage};
pub use parameters::*;
pub use state::{Sample, State};
#[cfg(test)]
mod tests;
/// A closed gas charge, combustion controls and a fixed-step physical clock.
#[derive(Debug, Clone)]
pub struct Engine {
    s: State,
    moles: f64,
    lit: bool,
    inlet: f64,
    load: f64, // viscous brake, N m s/rad
    remainder: f64,
}

impl Default for Engine {
    /// Seal the cold chamber at ambient pressure with the displacer in static equilibrium.
    fn default() -> Self {
        let l = linkage(0.);
        let wool = l.rope_floor - WOOL_MASS * G / NYLON_K;
        let (vh, vc) = volumes(&l, wool);
        Self {
            s: State {
                angle: 0.,
                omega: 0.,
                wool,
                wool_v: 0.,
                indicated_j: 0.,
                brake_j: 0.,
                fuel_j: 0.,
                rotation: 0.,
                work_j: 0.,
                energy: CV_R * ATM * (vh + vc),
                hot_moles: ATM * vh / (R * AMBIENT),
                wick: IGNITED_WICK,
                plume: AMBIENT,
                stand: AMBIENT,
                hot_wall: AMBIENT,
                cold_wall: AMBIENT,
                water: AMBIENT,
                matrix: AMBIENT,
                matrix_cold: AMBIENT,
                wax: WAX_INITIAL,
                elapsed: 0.,
            },
            moles: ATM * (vh + vc) / (R * AMBIENT),
            lit: true,
            load: 0.,
            inlet: 1.,
            remainder: 0.,
        }
    }
}

impl Engine {
    /// Standard prepared run: heat the assembly, equalize the charge to the
    /// atmosphere at bottom dead centre, then seal. All further motion is free.
    pub fn preheated() -> Self {
        static PREPARED: std::sync::OnceLock<Engine> = std::sync::OnceLock::new();
        PREPARED
            .get_or_init(|| {
                let mut motor = Self::default();
                for _ in 0..100 {
                    motor.advance(1.);
                }
                motor.position_shaft(0.);
                let ratio = ATM / motor.sample().pressure;
                motor.moles *= ratio;
                motor.s.hot_moles *= ratio;
                motor.s.energy *= ratio;
                // Start the instrument clock and work integral at sealing.
                motor.s.elapsed = 0.;
                motor.s.indicated_j = 0.;
                motor.s.brake_j = 0.;
                motor.s.fuel_j = 0.;
                motor.s.rotation = 0.;
                motor.s.work_j = 0.;
                motor
            })
            .clone()
    }
    /// Quasistatic repositioning by the operator before releasing the shaft.
    /// Retain the sealed charge, the two gas temperatures, fuel and wall states.
    pub fn position_shaft(&mut self, radians: f64) {
        if !radians.is_finite() {
            return;
        }
        let prior = self.sample();
        self.s.angle = radians.rem_euclid(TAU);
        let k = linkage(self.s.angle);
        self.s.wool = k.rope_floor - WOOL_MASS * G / NYLON_K;
        self.s.wool_v = 0.;
        self.s.omega = 0.;
        let (vh, vc) = volumes(&k, self.s.wool);
        let pressure = self.moles * R / (vh / prior.gas_hot + vc / prior.gas_cold);
        self.s.hot_moles = pressure * vh / (R * prior.gas_hot);
        self.s.energy = CV_R * pressure * (vh + vc);
    }
    /// Return the discrete ignition state of the wick.
    pub fn is_lit(&self) -> bool {
        self.lit
    }
    /// Return the open fraction of the inlet, from zero to one.
    pub fn inlet_fraction(&self) -> f64 {
        self.inlet
    }
    /// Return the commanded viscous load as a fraction of full brake.
    pub fn brake_fraction(&self) -> f64 {
        self.load / 0.0015
    }
    /// Return the viscous brake coefficient in N·m·s/rad.
    pub fn brake_coefficient(&self) -> f64 {
        self.load
    }
    /// Return the instantaneous mechanical power absorbed by the brake in watts.
    pub fn brake_power(&self) -> f64 {
        self.load * self.s.omega.powi(2)
    }
    /// Return the sealed gas charge in moles.
    pub fn charge_mol(&self) -> f64 {
        self.moles
    }
    /// Evaluate the instantaneous time derivative of the continuous state.
    pub fn rates(&self) -> State {
        self.derivative(&self.s)
    }
    /// Evaluate pressure, temperatures, geometry and forces at the current time.
    pub fn sample(&self) -> Sample {
        self.sample_at(&self.s)
    }

    /// Return instantaneous observables and rates evaluated from the same state.
    pub fn sample_and_rates(&self) -> (Sample, State) {
        let sample = self.sample();
        (sample, self.rates_at(&self.s, sample))
    }
    /// Ignite a fueled, ventilated wick or extinguish it immediately.
    pub fn set_lit(&mut self, lit: bool) {
        let ignite = lit && self.s.wax > 0. && self.inlet > 0.;
        if ignite && !self.lit {
            self.s.wick = self.s.wick.max(IGNITED_WICK);
        }
        self.lit = ignite;
    }
    /// Apply one bounded positive impulse, freewheeling above the handle speed.
    pub fn kick(&mut self) {
        // Bounded positive hand impulse. The handle freewheels above its speed.
        self.s.omega += (95. - self.s.omega).clamp(0., 18.);
    }
    /// Clamp a finite inlet command to its travel and extinguish the flame at zero flow.
    pub fn set_inlet(&mut self, level: f64) {
        if level.is_finite() {
            self.inlet = level.clamp(0., 1.);
            if self.inlet == 0. {
                self.lit = false;
            }
        }
    }
    /// Convert a finite fractional brake setting to its viscous coefficient.
    pub fn set_load(&mut self, level: f64) {
        if level.is_finite() {
            self.load = 0.0015 * level.clamp(0., 1.);
        }
    }
    /// Clone an observed substep and discard time budget belonging to later substeps.
    pub fn at_step_boundary(&self) -> Self {
        let mut saved = self.clone();
        saved.remainder = 0.;
        saved
    }
    /// Borrow the current continuous state, including accumulated energy and rotation.
    pub fn state(&self) -> &State {
        &self.s
    }
}
