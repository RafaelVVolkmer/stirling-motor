//! Energy transfers integrated on the same accepted substeps as the physical state.
use crate::{Engine, Sample, State, parameters::*};

/// Integrated energy supplied or dissipated since the experiment origin, in joules.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Transfers {
    /// Work introduced at the handle (signed).
    pub handle: f64,
    /// Heat introduced by relighting the wick.
    pub ignition: f64,
    /// Dry and viscous shaft bearing losses.
    pub bearing: f64,
    /// Unilateral nylon damping loss.
    pub nylon: f64,
    /// End-stop damping loss.
    pub contact: f64,
    /// Displacer viscous drag loss.
    pub drag: f64,
    /// Net energy rejected to the surroundings, including exhaust and drained water.
    pub rejected: f64,
}
impl Transfers {
    pub(crate) fn advance(self, d: Self, dt: f64) -> Self {
        Self {
            handle: self.handle + dt * d.handle,
            ignition: self.ignition + dt * d.ignition,
            bearing: self.bearing + dt * d.bearing,
            nylon: self.nylon + dt * d.nylon,
            contact: self.contact + dt * d.contact,
            drag: self.drag + dt * d.drag,
            rejected: self.rejected + dt * d.rejected,
        }
    }
    pub(crate) fn rates(s: &State, a: &Sample, rejected: f64) -> Self {
        let extension = (a.link.rope_floor - s.wool).max(0.);
        let relative_speed = a.link.rope_dy * s.omega - s.wool_v;
        let (stop_deflection, contact) = crate::mechanism::contact(s);
        Self {
            bearing: a.parameters.bearing_dry * s.omega.abs()
                + a.parameters.bearing_viscous * s.omega.powi(2),
            nylon: (a.tension - NYLON_K * extension) * relative_speed,
            contact: -(contact + 4000. * stop_deflection) * s.wool_v,
            drag: 0.022 * s.wool_v.powi(2),
            rejected,
            ..Self::default()
        }
    }
}
/// Instantaneous stored energy, in joules with a common temperature and height reference.
#[derive(Clone, Copy, Debug)]
pub struct Storage {
    /// Gas and lumped thermal bodies.
    pub thermal: f64,
    /// Shaft and translating membrane kinetic energy.
    pub shaft: f64,
    /// Displacer kinetic energy.
    pub displacer: f64,
    /// Loaded membrane elastic potential.
    pub membrane: f64,
    /// Nylon extension energy.
    pub nylon: f64,
    /// Stop compression energy.
    pub contact: f64,
    /// Gravitational potential of moving masses.
    pub gravity: f64,
}
impl Storage {
    /// Total thermal and mechanical storage in joules.
    pub fn total(self) -> f64 {
        self.thermal
            + self.shaft
            + self.displacer
            + self.membrane
            + self.nylon
            + self.contact
            + self.gravity
    }
}
impl Engine {
    /// Evaluate integrable energy stores independently of accumulated work.
    pub fn storage(&self) -> Storage {
        let s = self.state();
        let l = self.params.linkage(s.angle);
        let x = l.membrane - CHAMBER - self.params.crank;
        let p = self.parameters();
        Storage {
            thermal: s.energy
                + WICK_CAP * (s.wick - AMBIENT)
                + PLUME_CAP * (s.plume - AMBIENT)
                + STAND_CAPACITY * (s.stand - AMBIENT)
                + p.hot_capacity * (s.hot_wall - AMBIENT)
                + CAP_COLD * (s.cold_wall - AMBIENT)
                + bath_capacity(self.water_present) * (s.water - AMBIENT)
                + 0.5
                    * (p.wool_mass * STEEL_CP)
                    * ((s.matrix - AMBIENT) + (s.matrix_cold - AMBIENT)),
            shaft: 0.5 * (p.inertia + p.moving_mass * l.dy.powi(2)) * s.omega.powi(2),
            displacer: 0.5 * p.wool_mass * s.wool_v.powi(2),
            membrane: p.membrane_preload * x
                + 0.5 * p.membrane_linear * x * x
                + 0.25 * p.membrane_cubic * x.powi(4),
            nylon: 0.5 * NYLON_K * (l.rope_floor - s.wool).max(0.).powi(2),
            contact: 2000. * crate::mechanism::contact(s).0.powi(2),
            gravity: G * (p.wool_mass * s.wool + p.moving_mass * l.membrane),
        }
    }
}
