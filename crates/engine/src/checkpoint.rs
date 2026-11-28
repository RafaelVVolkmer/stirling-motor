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
    /// Whether the jacket contains its water charge.
    pub water_present: bool,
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
            water_present: self.water_present,
            inlet: self.inlet,
            load: self.load,
            remainder: self.remainder,
        }
    }
    /// Resume a physically admissible solver state using the supplied calibration.
    pub fn resume(p: PhysicalParameters, c: EngineCheckpoint) -> Result<Self, &'static str> {
        p.validate()?;
        let engine = Self {
            params: p,
            s: c.state,
            moles: c.moles,
            lit: c.lit,
            water_present: c.water_present,
            inlet: c.inlet,
            inlet_area: crate::combustion::free_area(c.inlet),
            load: c.load,
            remainder: c.remainder,
        };
        engine.validate_coordinates()?;
        // An individually valid charge, wall temperature and film coefficient can
        // still drive a gas cell outside the domain of the explicit midpoint step.
        let mut probe = engine.clone();
        probe.advance_step(STEP);
        probe
            .validate_coordinates()
            .map_err(|_| "Checkpoint leaves the solver domain on the next step")?;
        // Resolve each cell's wall/matrix film relaxation within a fixed step.
        // A very small charge can survive the probe yet amplify disturbances
        // on subsequent steps. C / G is the local thermal time scale in seconds.
        for (moles, area) in [
            (c.state.hot_moles, crate::HOT_SKIN),
            (c.moles - c.state.hot_moles, crate::COLD_SKIN),
        ] {
            let capacity = moles * crate::CV_R * crate::R;
            let conductance = crate::gas::MATRIX_FILM + p.gas_film * area;
            if capacity < STEP * conductance {
                return Err("Gas-cell thermal time scale is shorter than the solver step");
            }
        }
        Ok(engine)
    }

    fn validate_coordinates(&self) -> Result<(), &'static str> {
        let s = &self.s;
        if !(0. ..=TAU).contains(&s.angle)
            || !s.rotation.is_finite()
            || !s.elapsed.is_finite()
            || s.elapsed < 0.
            || s.elapsed + STEP == s.elapsed
            || !(0. ..=1.).contains(&self.inlet)
            || !(0. ..=0.0015).contains(&self.load)
            || !(-STEP * 1e-9..STEP).contains(&self.remainder)
            || !(0. ..=self.params.initial_wax).contains(&s.wax)
            || self.lit && (s.wax == 0. || self.inlet == 0.)
            || !(-0.005..=CHAMBER - WOOL_HEIGHT + 0.005).contains(&s.wool)
            || s.omega.abs() > 1000.
            || s.wool_v.abs() > 10.
            || !(0. ..self.moles).contains(&s.hot_moles)
            || s.hot_moles == 0.
            || ![
                s.omega,
                s.wool_v,
                s.work_j,
                s.indicated_j,
                s.transfers.handle,
                s.transfers.rejected,
            ]
            .iter()
            .all(|v| v.is_finite())
            || !s
                .cumulative_j()
                .into_iter()
                .all(|v| v.is_finite() && crate::state::nondecreasing(0., v))
        {
            return Err("Invalid solver checkpoint");
        }
        let a = self.sample();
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
        Ok(())
    }
}
