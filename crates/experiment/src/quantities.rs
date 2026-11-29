//! Observables of one physical reading, in the units used by the inspector and CSV.
use crate::Reading;
use std::f64::consts::{FRAC_PI_2, PI};
use stirling_engine::*;

#[derive(Debug)]
pub struct Quantity {
    pub key: &'static str,
    pub symbol: &'static str,
    pub label_key: &'static str,
    pub unit: &'static str,
    evaluate: fn(&Reading) -> f64,
}
impl Quantity {
    /// A completed-turn measurement held until the next turn.
    pub fn per_lap(&self) -> bool {
        matches!(
            self.key,
            "lap_work" | "lap_efficiency" | "lap_hot" | "lap_cold" | "lap_storage"
        )
    }

    pub fn value(&self, r: &Reading) -> Option<f64> {
        let value = (self.evaluate)(r);
        value.is_finite().then_some(value)
    }
    /// Physical-time slope. Composite observables without an explicit derivative
    /// use the change over one accepted integrator step (never a display frame).
    pub fn slope(&self, r: &Reading, following: &Reading) -> Option<f64> {
        let value = self.value(r)?;
        let omega = r.state.omega;
        let (sin, cos) = r.state.angle.sin_cos();
        let volume_rate = r.sample.parameters.membrane_area() * r.sample.link.dy * omega;
        let slope = match self.key {
            "angle" | "rotation" | "phase" => omega,
            "degrees" => omega.to_degrees(),
            "sin" => cos * omega,
            "cos" => -sin * omega,
            "tan" => omega / cos.powi(2),
            "cot" => -omega / sin.powi(2),
            "sec" => omega * sin / cos.powi(2),
            "csc" => -omega * cos / sin.powi(2),
            "identity" => 0.,
            "omega" => r.rates.omega,
            "height" | "stroke" => r.sample.link.dy * omega,
            "velocity" => r.sample.link.ddy * omega.powi(2) + r.sample.link.dy * r.rates.omega,
            "volume" => volume_rate,
            "pressure" | "delta_p" => {
                (r.rates.energy / CV_R - r.sample.pressure * volume_rate)
                    / (r.sample.vh + r.sample.vc)
            }
            "work" => r.rates.work_j,
            "indicated" => r.rates.indicated_j,
            "brake_work" => r.rates.brake_j,
            "fuel_energy" => r.rates.fuel_j,
            "wool" => r.state.wool_v,
            "wool_v" => r.rates.wool_v,
            "hot_mol" => r.rates.hot_moles,
            "cold_mol" => -r.rates.hot_moles,
            "water" => r.rates.water,
            "hot_wall" => r.rates.hot_wall,
            "plume" => r.rates.plume,
            "cold_wall" => r.rates.cold_wall,
            "energy" => r.rates.energy,
            "wax" => r.rates.wax,
            _ => (self.value(following)? - value) / STEP,
        };
        slope.is_finite().then_some(slope)
    }
}
fn ratio(a: f64, b: f64) -> f64 {
    if b.abs() < 1e-12 { f64::NAN } else { a / b }
}
macro_rules! quantities {
    ($(($key:literal, $symbol:literal, $unit:literal, $value:expr)),+ $(,)?) => {
        pub static ALL: &[Quantity] = &[$(Quantity { key:$key, symbol:$symbol, label_key:concat!("quantity.", $key), unit:$unit, evaluate:$value }),+];
    }
}
quantities![
    ("time", "t", "s", |r| r.state.elapsed),
    ("angle", "θ", "rad", |r| r.state.angle),
    ("rotation", "Θ", "rad", |r| r.state.rotation),
    ("omega", "ω", "rad/s", |r| r.state.omega),
    ("alpha", "α", "rad/s²", |r| r.rates.omega),
    ("phase", "φ₂", "rad", |r| r.state.angle + FRAC_PI_2),
    ("sin", "sen θ", "1", |r| r.state.angle.sin()),
    ("cos", "cos θ", "1", |r| r.state.angle.cos()),
    ("tan", "tan θ", "1", |r| ratio(
        r.state.angle.sin(),
        r.state.angle.cos()
    )),
    ("cot", "cot θ", "1", |r| ratio(
        r.state.angle.cos(),
        r.state.angle.sin()
    )),
    ("sec", "sec θ", "1", |r| ratio(1., r.state.angle.cos())),
    ("csc", "cossec θ", "1", |r| ratio(1., r.state.angle.sin())),
    ("identity", "s² + c²", "1", |r| r
        .state
        .angle
        .sin()
        .powi(2)
        + r.state.angle.cos().powi(2)),
    ("degrees", "θ°", "°", |r| r.state.angle.to_degrees()),
    ("radius", "r", "m", |r| r.sample.parameters.crank),
    ("rod", "L", "m", |r| r.sample.parameters.rod),
    ("pinz", "z", "m", |r| r.sample.link.pin[0]),
    ("piny", "yₚ", "m", |r| r.sample.link.pin[1]),
    ("incline", "γ", "rad", |r| (r.sample.link.pin[0]
        / r.sample.parameters.rod)
        .asin()),
    ("height", "y", "m", |r| r.sample.link.membrane),
    ("stroke", "Δy", "m", |r| r.sample.link.membrane - CHAMBER),
    ("bottom", "y₀", "m", |_| CHAMBER),
    ("dy", "y′", "m/rad", |r| r.sample.link.dy),
    ("ddy", "y″", "m/rad²", |r| r.sample.link.ddy),
    ("velocity", "vₘ", "m/s", |r| r.sample.link.dy
        * r.state.omega),
    ("accel", "aₘ", "m/s²", |r| r
        .sample
        .reactions(r.state.omega, r.rates.omega)
        .membrane_acceleration),
    ("geom_acc", "aθ", "m/s²", |r| r.sample.link.ddy
        * r.state.omega.powi(2)),
    ("shaft_acc", "aα", "m/s²", |r| r.sample.link.dy
        * r.rates.omega),
    ("moving_mass", "mₘ", "kg", |r| r
        .sample
        .parameters
        .moving_mass),
    ("moving_force", "ΣFₘ", "N", |r| r
        .sample
        .parameters
        .moving_mass
        * r.sample
            .reactions(r.state.omega, r.rates.omega)
            .membrane_acceleration),
    ("rodforce", "S", "N", |r| r
        .sample
        .reactions(r.state.omega, r.rates.omega)
        .rod_axial_n),
    ("rody", "Sᵧ", "N", |r| r
        .sample
        .reactions(r.state.omega, r.rates.omega)
        .rod_axial_n
        * (r.sample.link.pin[1] - r.sample.link.membrane)
        / r.sample.parameters.rod),
    ("bearing", "Rᵧ", "N", |r| r
        .sample
        .reactions(r.state.omega, r.rates.omega)
        .bearing_vertical_n),
    ("bearing_opposite", "Fᵧ", "N", |r| -r
        .sample
        .reactions(r.state.omega, r.rates.omega)
        .bearing_vertical_n),
    ("disc", "R", "m", |_| DISC),
    ("inertia", "I", "kg·m²", |r| {
        r.sample.parameters.inertia
    }),
    ("inertia_eq", "Iₑ", "kg·m²", |r| r
        .sample
        .parameters
        .inertia
        + r.sample.parameters.moving_mass
            * r.sample.link.dy.powi(2)),
    ("kinetic", "Eᵣ", "J", |r| 0.5
        * r.sample.parameters.inertia
        * r.state.omega.powi(2)),
    ("rim", "vₜ", "m/s", |r| DISC * r.state.omega),
    ("rim_acc", "aₜ", "m/s²", |r| DISC * r.rates.omega),
    ("torque", "τg", "N·m", |r| r.sample.torque),
    ("power", "Pg", "W", |r| r.sample.torque * r.state.omega),
    ("force", "Fg", "N", |r| (r.sample.pressure - ATM)
        * r.sample.parameters.membrane_area()),
    ("area", "Aₑ", "m²", |r| {
        r.sample.parameters.membrane_area()
    }),
    ("capradius", "rₑ", "m", |r| {
        r.sample.parameters.cap_radius
    }),
    ("pressure", "p", "Pa", |r| r.sample.pressure),
    ("atm", "pₐ", "Pa", |_| ATM),
    ("delta_p", "Δp", "Pa", |r| r.sample.pressure - ATM),
    ("gas_r", "Rᵤ", "J/(mol·K)", |_| R),
    ("moles", "n", "mol", |r| r.moles),
    ("hot_mol", "nq", "mol", |r| r.state.hot_moles),
    ("cold_mol", "nf", "mol", |r| r.moles - r.state.hot_moles),
    ("hot_gas", "Tq", "K", |r| r.sample.gas_hot),
    ("cold_gas", "Tf", "K", |r| r.sample.gas_cold),
    ("vh", "Vq", "m³", |r| r.sample.vh),
    ("vc", "Vf", "m³", |r| r.sample.vc),
    ("volume", "V", "m³", |r| r.sample.vh + r.sample.vc),
    ("flow_volume", "V̇", "m³/s", |r| r
        .sample
        .parameters
        .membrane_area()
        * r.sample.link.dy
        * r.state.omega),
    ("energy", "U", "J", |r| r.state.energy),
    ("energy_rate", "U̇", "W", |r| r.rates.energy),
    ("gas_heat", "Q̇g", "W", |r| r.rates.energy + r.rates.work_j),
    ("boundary_power", "pV̇", "W", |r| r.rates.work_j),
    ("work", "Wf", "J", |r| r.state.work_j),
    ("indicated", "Wg", "J", |r| r.state.indicated_j),
    ("brake_work", "Wb", "J", |r| r.state.brake_j),
    ("fuel_energy", "Ec", "J", |r| r.state.fuel_j),
    ("efficiency", "ηb", "%", |r| 100.
        * ratio(r.state.brake_j, r.state.fuel_j)),
    ("brake_power", "Pb", "W", |r| r.brake_w),
    ("brake_coeff", "b", "N·m·s/rad", |r| r.brake_coefficient),
    ("floor", "yₙ", "m", |r| r.sample.link.rope_floor),
    ("wool", "yd", "m", |r| r.state.wool),
    ("wool_v", "vd", "m/s", |r| r.state.wool_v),
    ("wool_a", "ad", "m/s²", |r| r.rates.wool_v),
    ("extension", "ε", "m", |r| (r.sample.link.rope_floor
        - r.state.wool)
        .max(0.)),
    ("rel_v", "vᵣ", "m/s", |r| r.sample.link.rope_dy
        * r.state.omega
        - r.state.wool_v),
    ("stiffness", "kₙ", "N/m", |_| NYLON_K),
    ("damping", "cₙ", "N·s/m", |_| NYLON_DAMPING),
    ("tension", "T", "N", |r| r.sample.tension),
    ("wool_mass", "md", "kg", |r| r.sample.parameters.wool_mass),
    ("wool_force", "ΣFd", "N", |r| r.sample.parameters.wool_mass
        * r.rates.wool_v),
    ("wool_ke", "Ed", "J", |r| 0.5
        * r.sample.parameters.wool_mass
        * r.state.wool_v.powi(2)),
    ("matrix", "Trq", "K", |r| r.state.matrix),
    ("matrix_cold", "Trf", "K", |r| r.state.matrix_cold),
    ("matrix_delta", "ΔTr", "K", |r| r.state.matrix
        - r.state.matrix_cold),
    ("hot_wall", "Tb", "K", |r| r.state.hot_wall),
    ("cold_wall", "Tp", "K", |r| r.state.cold_wall),
    ("water", "Ta", "K", |r| r
        .water_temperature()
        .unwrap_or(f64::NAN)),
    ("ambient", "T₀", "K", |_| AMBIENT),
    ("water_cap", "Ca", "J/K", |r| if r.sample.water_present {
        WATER_CAPACITY
    } else {
        0.
    }),
    ("bath_cap", "Cb", "J/K", |r| bath_capacity(
        r.sample.water_present
    )),
    ("water_rate", "Ṫa", "K/s", |r| if r.sample.water_present {
        r.rates.water
    } else {
        f64::NAN
    }),
    ("water_heat", "Qa", "J", |r| if r.sample.water_present {
        WATER_CAPACITY * (r.state.water - AMBIENT)
    } else {
        0.
    }),
    ("bath_power", "Q̇b", "W", |r| if r.sample.water_present {
        BATH_CAPACITY * r.rates.water
    } else {
        f64::NAN
    }),
    ("water_in", "Q̇p", "W", |r| if r.sample.water_present {
        320. * COLD_SKIN * (r.state.cold_wall - r.state.water)
    } else {
        0.
    }),
    ("cold_surface", "Af", "m²", |_| COLD_SKIN),
    ("hot_surface", "Aq", "m²", |_| HOT_SKIN),
    ("film", "h", "W/(m²·K)", |r| r.sample.parameters.gas_film),
    ("hot_resistance", "Rq", "K/W", |r| 1.
        / (r.sample.parameters.gas_film * HOT_SKIN)),
    ("hot_heat", "Q̇q", "W", |r| r.sample.gas_wall_w[0]),
    ("cold_heat", "Q̇f", "W", |r| r.sample.gas_wall_w[1]),
    ("hot_capacity", "Cq", "J/K", |r| r
        .sample
        .parameters
        .hot_capacity),
    ("hot_rate", "Ṫb", "K/s", |r| r.rates.hot_wall),
    ("hot_net", "U̇b", "W", |r| r.sample.parameters.hot_capacity
        * r.rates.hot_wall),
    ("base_power", "Q̇base", "W", |r| r.sample.base_w),
    ("burn", "ṁc", "kg/s", |r| -r.rates.wax),
    ("pci", "PCI", "J/kg", |_| PCI),
    ("flame", "Pch", "W", |r| r.sample.flame_w),
    ("chemical", "Pc", "W", |r| -r.rates.wax * PCI),
    ("wax", "mc", "kg", |r| r.state.wax),
    ("wax_height", "hc", "m", |r| r.sample.wax_height),
    ("wax_density", "ρc", "kg/m³", |r| {
        r.sample.parameters.wax_density
    }),
    ("candle_radius", "rc", "m", |_| { CANDLE_RADIUS }),
    ("stand", "Tl", "K", |r| r.state.stand),
    ("stand_rate", "Ṫl", "K/s", |r| r.rates.stand),
    ("stand_capacity", "Cl", "J/K", |_| STAND_CAPACITY),
    ("stand_power", "U̇l", "W", |r| STAND_CAPACITY
        * r.rates.stand),
    ("inlet", "u", "1", |r| r.inlet),
    ("vents", "N", "1", |_| VENTS as f64),
    ("vent_radius", "rf", "m", |_| { VENT_RADIUS }),
    ("vent_area", "Ae", "m²", |r| r.inlet
        * VENTS as f64
        * PI
        * VENT_RADIUS.powi(2)),
    ("air", "ṁar", "kg/s", |r| r.sample.air_flow),
    ("oxygen", "ṁO₂", "kg/s", |r| r.sample.air_flow * 0.232),
    ("zero", "v₀", "m/s", |_| 0.),
    ("plume", "Tpl", "K", |r| r.state.plume),
    ("axle_height", "yₑ", "m", |r| r
        .sample
        .parameters
        .axle_height()),
    ("face_force", "F", "N", |r| r.sample.pressure
        * r.sample.parameters.membrane_area()),
    ("pressure_volume", "pV", "J", |r| r.sample.pressure
        * (r.sample.vh + r.sample.vc)),
    ("mean_gas", "T", "K", |r| (r.state.hot_moles
        * r.sample.gas_hot
        + (r.moles - r.state.hot_moles) * r.sample.gas_cold)
        / r.moles),
    ("delta_energy", "ΔU", "J", |r| r.delta_energy),
    ("interval_work", "W", "J", |r| r.interval_work),
    ("net_heat", "Q", "J", |r| r.delta_energy + r.interval_work),
    ("lap_work", "W", "J", |r| r
        .last_lap_work()
        .unwrap_or(f64::NAN)),
    ("lap_hot", "Qq", "J", |r| r
        .cycle
        .last
        .map_or(f64::NAN, |lap| lap.hot)),
    ("lap_cold", "Qf", "J", |r| r
        .cycle
        .last
        .map_or(f64::NAN, |lap| lap.hot
            - lap.work
            - lap.storage_change)),
    ("lap_efficiency", "η", "1", |r| r
        .cycle
        .last
        .filter(|lap| lap.hot > 0.)
        .map_or(f64::NAN, |lap| lap.work / lap.hot)),
    ("carnot", "ηᵢ", "1", |r| {
        if r.state.hot_wall >= r.state.cold_wall {
            1. - r.state.cold_wall / r.state.hot_wall
        } else {
            f64::NAN
        }
    }),
    ("lap_storage", "ΔE", "J", |r| r
        .cycle
        .last
        .map_or(f64::NAN, |lap| lap.storage_change)),
];
pub fn get(key: &str) -> Option<&'static Quantity> {
    ALL.iter().find(|q| q.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::experiment::Experiment;

    #[test]
    fn angles_and_partial_efficiencies_use_their_declared_domains() {
        let mut r = Experiment::default().reading();
        r.state.angle = FRAC_PI_2;
        assert_eq!(get("degrees").unwrap().value(&r), Some(90.));
        assert_eq!(get("sec").unwrap().value(&r), None);
        assert_eq!(get("tan").unwrap().value(&r), None);
        r.state.hot_wall = 400.;
        r.state.cold_wall = 300.;
        assert_eq!(get("carnot").unwrap().value(&r), Some(0.25));
        r.state.hot_wall = 275.;
        assert_eq!(get("carnot").unwrap().value(&r), None);
        for heat in [-1., 0., 1e-15, 1.] {
            r.cycle.last = Some(crate::cycle_meter::Lap {
                hot: heat,
                work: 0.5,
                storage_change: 0.125,
            });
            let efficiency = get("lap_efficiency").unwrap().value(&r);
            assert_eq!(efficiency, (heat > 0.).then(|| 0.5 / heat));
        }
    }

    #[test]
    fn physical_derivatives_at_dead_centre_and_domains_of_ratios() {
        let mut run = Experiment::prepared();
        run.kick();
        let reading = run.reading();
        let following = run.following();
        assert_eq!(get("volume").unwrap().slope(&reading, &following), Some(0.));
        assert_eq!(get("cos").unwrap().slope(&reading, &following), Some(0.));
        assert_eq!(
            get("tan").unwrap().slope(&reading, &following),
            Some(reading.state.omega)
        );
        assert_eq!(get("cot").unwrap().value(&reading), None);
        assert_eq!(get("efficiency").unwrap().value(&reading), None);
        run.brake(0.4);
        run.advance(0.12);
        let e = run.reading();
        assert!(e.state.brake_j > 0. && e.state.fuel_j > 0.);
        assert_eq!(
            get("efficiency").unwrap().value(&e),
            Some(100. * (e.state.brake_j / e.state.fuel_j))
        );
        let volume_change = MEMBRANE_AREA * (e.sample.link.membrane - reading.sample.link.membrane);
        assert!((e.state.work_j - e.state.indicated_j - ATM * volume_change).abs() < 0.0001);
    }
}
