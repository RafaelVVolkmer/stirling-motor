//! Portable solver coordinates. The experiment layer owns the file format.
use crate::{AMBIENT, CHAMBER, Engine, PhysicalParameters, STEP, State, WOOL_HEIGHT};
use std::f64::consts::TAU;

/// Complete physical and discrete state needed for bit-exact continuation.
#[derive(Clone, Copy, Debug)]
pub struct EngineCheckpoint {
    /// Current continuous coordinates and energy counters.
    pub state: State,
    /// Sealed gas amount in mol.
    pub moles: f64,
    /// Discrete wick ignition state.
    pub lit: bool,
    /// Vent travel in [0, 1].
    pub inlet: f64,
    /// Viscous brake coefficient in N·m·s/rad.
    pub load: f64,
    /// Unspent integration budget in seconds.
    pub remainder: f64,
}
impl Engine {
    /// Capture the solver at the exact current clock phase.
    pub fn checkpoint(&self) -> EngineCheckpoint {
        EngineCheckpoint {
            state: self.s,
            moles: self.moles,
            lit: self.lit,
            inlet: self.inlet,
            load: self.load,
            remainder: self.remainder,
        }
    }
    /// Resume a physically admissible solver state using the supplied calibration.
    pub fn resume(p: PhysicalParameters, c: EngineCheckpoint) -> Result<Self, &'static str> {
        p.validate()?;
        let s = c.state;
        if !(0. ..=TAU).contains(&s.angle)
            || !s.rotation.is_finite()
            || !s.elapsed.is_finite()
            || s.elapsed < 0.
            || !(0. ..=1.).contains(&c.inlet)
            || !(0. ..=0.0015).contains(&c.load)
            || !(-STEP * 1e-9..STEP).contains(&c.remainder)
            || !(0. ..=p.initial_wax).contains(&s.wax)
            || c.lit && (s.wax == 0. || c.inlet == 0.)
            || !(-0.005..=CHAMBER - WOOL_HEIGHT + 0.005).contains(&s.wool)
            || s.omega.abs() > 1000.
            || s.wool_v.abs() > 10.
            || !(0. ..c.moles).contains(&s.hot_moles)
            || s.hot_moles == 0.
            || ![
                s.omega,
                s.wool_v,
                s.work_j,
                s.indicated_j,
                s.brake_j,
                s.fuel_j,
                s.transfers.handle,
                s.transfers.ignition,
                s.transfers.bearing,
                s.transfers.nylon,
                s.transfers.contact,
                s.transfers.drag,
                s.transfers.rejected,
            ]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("Invalid solver checkpoint");
        }
        let engine = Self {
            params: p,
            s,
            moles: c.moles,
            lit: c.lit,
            inlet: c.inlet,
            load: c.load,
            remainder: c.remainder,
        };
        let a = engine.sample();
        if ![
            s.wick,
            s.stand,
            s.plume,
            s.cold_wall,
            s.hot_wall,
            s.water,
            s.matrix,
            s.matrix_cold,
            a.gas_hot,
            a.gas_cold,
        ]
        .iter()
        .all(|v| (0.25 * AMBIENT..=4000.).contains(v))
            || !(1000. ..=2e6).contains(&a.pressure)
            || !(a.vh > 0. && a.vc > 0.)
        {
            return Err("Invalid thermodynamic checkpoint");
        }
        Ok(engine)
    }
}
