//! Calibratable properties of the teaching assembly, expressed in SI units.
use crate::parameters::*;

/// One entry in the default calibration, including its admissible model range.
#[derive(Clone, Copy, Debug)]
pub struct ParameterSpec {
    /// Stable machine-readable name.
    pub name: &'static str,
    /// SI unit used in the solver and trial files.
    pub unit: &'static str,
    /// Provenance of the nominal value.
    pub origin: &'static str,
    /// Inclusive range for this assembly and integration step.
    pub range: (f64, f64),
}

macro_rules! parameters {
    ($(($name:ident, $unit:literal, $default:expr, $origin:literal, $min:expr, $max:expr)),+ $(,)?) => {
        /// Physical inputs copied into the engine when a trial starts.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct PhysicalParameters {
            $(#[doc = concat!(stringify!($name), " in ", $unit, ".")]
              pub $name: f64,)+
        }
        impl Default for PhysicalParameters {
            fn default() -> Self { Self { $($name: $default,)+ } }
        }
        impl PhysicalParameters {
            /// Enumerate the active values and their definitions in file order.
            pub fn entries(&self) -> impl Iterator<Item = (ParameterSpec, f64)> {
                [$( (ParameterSpec { name: stringify!($name), unit: $unit,
                    origin: $origin, range: ($min, $max) }, self.$name), )+].into_iter()
            }
            /// Set a named input while assembling a calibration.
            pub fn set(&mut self, name: &str, value: f64) -> Result<(), &'static str> {
                match name { $(stringify!($name) => self.$name = value,)+ _ => return Err("Unknown physical parameter") }
                Ok(())
            }
        }
    }
}
parameters![
    (crank, "m", CRANK, "drawing", 0.002, 0.02),
    (central, "m", CENTRAL, "drawing", 0.002, 0.025),
    (rod, "m", ROD, "drawing", 0.015, 0.10),
    (moving_mass, "kg", MOVING_MASS, "estimate", 0.001, 0.012),
    (wool_mass, "kg", WOOL_MASS, "estimate", 0.001, 0.01),
    (initial_water, "K", AMBIENT, "estimate", 274., 368.),
    (cap_radius, "m", CAP_RADIUS, "drawing", 0.001, BORE),
    (
        inertia,
        "kg·m²",
        INERTIA,
        "estimate",
        0.2 * INERTIA,
        5. * INERTIA
    ),
    (membrane_linear, "N/m", 14., "estimate", 0., 100.),
    (membrane_cubic, "N/m³", 1.2e5, "estimate", 0., 1e6),
    (membrane_preload, "N", 0., "estimate", -0.3, 0.3),
    (bearing_dry, "N·m", BEARING_DRY, "estimate", 0., 0.001),
    (
        bearing_viscous,
        "N·m·s/rad",
        BEARING_VISCOUS,
        "estimate",
        0.,
        0.0002
    ),
    (
        gas_film,
        "W/(m²·K)",
        GAS_FILM_COEFFICIENT,
        "estimate",
        1.,
        400.
    ),
    (regenerator_ua, "W/K", 0.45, "estimate", 0., 2.),
    (
        hot_capacity,
        "J/K",
        CAP_HOT,
        "drawing",
        CAP_HOT * 0.25,
        CAP_HOT * 4.
    ),
    (burn_rate, "kg/s", BURN, "literature", 0.1 * BURN, 3. * BURN),
    (wax_density, "kg/m³", WAX_DENSITY, "estimate", 700., 1000.),
    (
        initial_wax,
        "kg",
        WAX_INITIAL,
        "drawing",
        0.,
        2. * WAX_INITIAL
    ),
];

impl PhysicalParameters {
    /// Reject nonfinite, out-of-domain or geometrically incompatible inputs.
    pub fn validate(&self) -> Result<(), &'static str> {
        for (spec, value) in self.entries() {
            if !(spec.range.0..=spec.range.1).contains(&value) {
                return Err(spec.name);
            }
        }
        // Keep the upper pin above the guide and the taut displacer inside the
        // chamber for every angle. hypot(z,gap) - gap is bounded by |z|.
        if self.rod <= self.crank.hypot(self.crank + self.central)
            || GAP + (1. + std::f64::consts::SQRT_2) * self.central + WOOL_HEIGHT >= CHAMBER
        {
            return Err("Linkage exceeds the available travel");
        }
        if self.initial_wax / (self.wax_density * std::f64::consts::PI * CANDLE_RADIUS.powi(2))
            >= -CANDLE_FOOT
        {
            return Err("Candle reaches the chamber floor");
        }
        Ok(())
    }
    /// Effective boundary-work area in square metres.
    pub fn membrane_area(&self) -> f64 {
        std::f64::consts::PI * self.cap_radius * self.cap_radius
    }
    /// Membrane restoring force including preload.
    pub fn elastic_force(&self, height: f64) -> f64 {
        let x = height - CHAMBER - self.crank;
        self.membrane_preload + self.membrane_linear * x + self.membrane_cubic * x.powi(3)
    }
}
