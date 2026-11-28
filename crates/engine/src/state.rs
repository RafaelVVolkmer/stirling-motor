//! Continuous mechanical and thermal state and derived observables.
use super::Linkage;
/// Continuous solver coordinates and accumulated energy transfers in SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    /// Integrated heat and mechanical transfers in joules.
    pub transfers: crate::Transfers,
    /// Wrapped shaft orientation in radians.
    pub angle: f64,
    /// Shaft angular velocity in rad/s.
    pub omega: f64,
    /// Displacer underside height above the chamber floor in metres.
    pub wool: f64,
    /// Displacer vertical velocity in m/s.
    pub wool_v: f64,
    /// Internal energy of the combined gas charge in joules.
    pub energy: f64,
    /// Accumulated absolute-pressure boundary work by the gas in joules.
    pub work_j: f64,
    /// Accumulated gauge-pressure work at the moving boundary in joules.
    pub indicated_j: f64,
    /// Accumulated mechanical energy dissipated in the brake in joules.
    pub brake_j: f64,
    /// Accumulated chemical energy consumed in joules.
    pub fuel_j: f64,
    /// Unwrapped signed angular displacement in radians.
    pub rotation: f64,
    /// Gas quantity in the hot control volume in moles.
    pub hot_moles: f64,
    /// Effective wick temperature in kelvin.
    pub wick: f64,
    /// Combustion plume temperature in kelvin.
    pub plume: f64,
    /// Support can temperature in kelvin.
    pub stand: f64,
    /// Hot chamber wall temperature in kelvin.
    pub hot_wall: f64,
    /// Cold chamber wall temperature in kelvin.
    pub cold_wall: f64,
    /// Steel jacket temperature in kelvin, shared with the liquid when filled.
    pub water: f64,
    /// Hot regenerator face temperature in kelvin.
    pub matrix: f64, // hot face of the porous displacer
    /// Cold regenerator face temperature in kelvin.
    pub matrix_cold: f64,
    /// Remaining wax mass in kilograms.
    pub wax: f64,
    /// Time since the experiment origin in seconds.
    pub elapsed: f64,
}

impl State {
    pub(crate) fn cumulative_j(&self) -> [f64; 7] {
        let t = self.transfers;
        [
            self.brake_j,
            self.fuel_j,
            t.ignition,
            t.bearing,
            t.nylon,
            t.contact,
            t.drag,
        ]
    }

    /// Check irreversible transfers and remaining fuel between two recorded states.
    pub fn counters_follow(&self, earlier: &Self) -> bool {
        self.cumulative_j()
            .into_iter()
            .zip(earlier.cumulative_j())
            .all(|(now, before)| nondecreasing(before, now))
            && nondecreasing(self.wax, earlier.wax)
    }

    /// Apply a scaled time derivative to each continuous coordinate and accumulator.
    pub(crate) fn advance(&self, d: &Self, dt: f64) -> Self {
        Self {
            transfers: self.transfers.advance(d.transfers, dt),
            angle: self.angle + dt * d.angle,
            omega: self.omega + dt * d.omega,
            wool: self.wool + dt * d.wool,
            wool_v: self.wool_v + dt * d.wool_v,
            indicated_j: self.indicated_j + dt * d.indicated_j,
            brake_j: self.brake_j + dt * d.brake_j,
            fuel_j: self.fuel_j + dt * d.fuel_j,
            rotation: self.rotation + dt * d.rotation,
            work_j: self.work_j + dt * d.work_j,
            energy: self.energy + dt * d.energy,
            hot_moles: self.hot_moles + dt * d.hot_moles,
            wick: self.wick + dt * d.wick,
            plume: self.plume + dt * d.plume,
            stand: self.stand + dt * d.stand,
            hot_wall: self.hot_wall + dt * d.hot_wall,
            cold_wall: self.cold_wall + dt * d.cold_wall,
            water: self.water + dt * d.water,
            matrix: self.matrix + dt * d.matrix,
            matrix_cold: self.matrix_cold + dt * d.matrix_cold,
            wax: self.wax + dt * d.wax,
            elapsed: self.elapsed + dt * d.elapsed,
        }
    }
}

// Allow roundoff near zero and at the scale of the accumulated quantity.
pub(crate) fn nondecreasing(before: f64, now: f64) -> bool {
    now >= before - 32. * f64::EPSILON * before.abs().max(1.)
}

/// Instantaneous thermodynamic and mechanical observables evaluated at one state.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Whether the cooling jacket contains water.
    pub water_present: bool,
    /// Physical inputs used to interpret this observation.
    pub parameters: crate::PhysicalParameters,
    /// Instantaneous linkage geometry.
    pub link: Linkage,
    /// Common absolute gas pressure in pascals.
    pub pressure: f64,
    /// Hot cell gas temperature in kelvin.
    pub gas_hot: f64,
    /// Cold cell gas temperature in kelvin.
    pub gas_cold: f64,
    /// Hot cell volume in m³.
    pub vh: f64,
    /// Cold cell volume in m³.
    pub vc: f64,
    /// Tensile nylon force in newtons.
    pub tension: f64,
    /// Combustion heat release in watts.
    pub flame_w: f64,
    /// Flame height above the wax in metres.
    pub flame_height: f64,
    /// Remaining solid wax height in metres.
    pub wax_height: f64,
    /// Net heat flow from flame and plume to the base in watts.
    pub base_w: f64,
    pub(crate) plume_base: f64,
    /// Ventilating air mass flow in kg/s.
    pub air_flow: f64,
    /// Gas torque relative to atmospheric pressure in N·m.
    pub torque: f64,
    /// Hot and cold wall-to-gas heat rates in watts, in that order.
    pub gas_wall_w: [f64; 2],
}
