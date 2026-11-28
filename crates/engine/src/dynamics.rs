//! Instantaneous gas, combustion and thermal-mechanical balances.
use crate::parameters::{ATM, COLD_SKIN, CV_R, HOT_SKIN, NYLON_DAMPING, NYLON_K, PCI, R};
use crate::{Engine, Sample, State, combustion, gas, mechanism, thermal_network, volumes};
impl Engine {
    /// Evaluate the common gas pressure, the two cell temperatures and the actuator forces.
    pub(crate) fn sample_at(&self, s: &State) -> Sample {
        let link = self.params.linkage(s.angle);
        let (vh, vc) = volumes(&link, s.wool, &self.params);
        let pressure = s.energy / (CV_R * (vh + vc));
        let gas_hot = pressure * vh / (s.hot_moles * R);
        let gas_cold = pressure * vc / ((self.moles - s.hot_moles) * R);
        let extension = link.rope_floor - s.wool;
        let tension = if extension > 0. {
            (NYLON_K * extension + NYLON_DAMPING * (link.rope_dy * s.omega - s.wool_v)).max(0.)
        } else {
            0.
        };
        let flame = combustion::flame(s, self.lit, self.inlet_area, &self.params);
        let torque = (pressure - ATM) * self.params.membrane_area() * link.dy;
        Sample {
            water_present: self.water_present,
            parameters: self.params,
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
                self.params.gas_film * HOT_SKIN * (s.hot_wall - gas_hot),
                self.params.gas_film * COLD_SKIN * (s.cold_wall - gas_cold),
            ],
        }
    }

    /// Evaluate all right-hand sides at a single midpoint or initial state.
    pub(crate) fn derivative(&self, s: &State) -> State {
        self.rates_at(s, self.sample_at(s))
    }

    /// Evaluate the coupled balances using an observation at this same time level.
    pub(crate) fn rates_at(&self, s: &State, a: Sample) -> State {
        self.rates_on_branch(s, a, s.omega)
    }

    pub(crate) fn rates_on_branch(&self, s: &State, a: Sample, slip: f64) -> State {
        let l = a.link;
        let dvol = self.params.membrane_area() * l.dy * s.omega;
        let gas = gas::rates(s, &a, dvol);
        let temperatures = thermal_network::rates(s, &a);
        let (shaft_acceleration, wool_acceleration) =
            mechanism::accelerations(s, &a, self.load, slip);
        State {
            transfers: crate::Transfers::rates(s, &a, temperatures.rejected),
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
