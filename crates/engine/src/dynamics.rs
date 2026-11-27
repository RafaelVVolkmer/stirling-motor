//! Instantaneous gas, combustion and thermal-mechanical balances.
use crate::parameters::{
    ATM, COLD_SKIN, CV_R, GAS_FILM_COEFFICIENT, HOT_SKIN, MEMBRANE_AREA, NYLON_DAMPING, NYLON_K,
    PCI, R,
};
use crate::{Engine, Sample, State, combustion, gas, linkage, mechanism, thermal_network, volumes};
impl Engine {
    /// Evaluate the common gas pressure, the two cell temperatures and the actuator forces.
    pub(crate) fn sample_at(&self, s: &State) -> Sample {
        let link = linkage(s.angle);
        let (vh, vc) = volumes(&link, s.wool);
        let pressure = s.energy / (CV_R * (vh + vc));
        let gas_hot = pressure * vh / (s.hot_moles * R);
        let gas_cold = pressure * vc / ((self.moles - s.hot_moles) * R);
        let extension = link.rope_floor - s.wool;
        let tension = if extension > 0. {
            (NYLON_K * extension + NYLON_DAMPING * (link.rope_dy * s.omega - s.wool_v)).max(0.)
        } else {
            0.
        };
        let flame = combustion::flame(s, self.lit, self.inlet);
        let torque = (pressure - ATM) * MEMBRANE_AREA * link.dy;
        Sample {
            link,
            pressure,
            gas_hot,
            gas_cold,
            vh,
            vc,
            tension,
            flame_w: flame.flame_w,
            flame_height: flame.flame_height,
            wax_height: flame.wax_height,
            base_w: flame.base_w,
            plume_base: flame.plume_base,
            air_flow: flame.air_flow,
            torque,
            gas_wall_w: [
                GAS_FILM_COEFFICIENT * HOT_SKIN * (s.hot_wall - gas_hot),
                GAS_FILM_COEFFICIENT * COLD_SKIN * (s.cold_wall - gas_cold),
            ],
        }
    }

    /// Evaluate all right-hand sides at a single midpoint or initial state.
    pub(crate) fn derivative(&self, s: &State) -> State {
        self.rates_at(s, self.sample_at(s))
    }

    /// Evaluate the coupled balances using an observation at this same time level.
    pub(crate) fn rates_at(&self, s: &State, a: Sample) -> State {
        let l = a.link;
        let dvol = MEMBRANE_AREA * l.dy * s.omega;
        let gas = gas::rates(s, &a, dvol);
        let temperatures = thermal_network::rates(s, &a);
        let (shaft_acceleration, wool_acceleration) = mechanism::accelerations(s, &a, self.load);
        State {
            angle: s.omega,
            omega: shaft_acceleration,
            wool: s.wool_v,
            wool_v: wool_acceleration,
            indicated_j: a.torque * s.omega,
            brake_j: self.load * s.omega.powi(2),
            fuel_j: a.flame_w / 0.97,
            rotation: s.omega,
            work_j: a.pressure * dvol,
            energy: gas.energy,
            hot_moles: gas.hot_moles,
            matrix: gas.matrix,
            matrix_cold: gas.matrix_cold,
            wick: temperatures.wick,
            plume: temperatures.plume,
            stand: temperatures.stand,
            hot_wall: temperatures.hot_wall,
            cold_wall: temperatures.cold_wall,
            water: temperatures.water,
            wax: -a.flame_w / (PCI * 0.97),
            elapsed: 1.,
        }
    }
}
