//! Candle, ventilation and heat incident on the chamber base.
use crate::State;
use crate::parameters::{
    AMBIENT, AREA, BORE, CANDLE_FOOT, CANDLE_RADIUS, G, PCI, RADIANT_FRACTION, VENT_RADIUS, VENTS,
};
use std::f64::consts::PI;
pub(super) struct Flame {
    pub(super) flame_w: f64,
    pub(super) flame_height: f64,
    pub(super) wax_height: f64,
    pub(super) base_w: f64,
    pub(super) plume_base: f64,
    pub(super) air_flow: f64,
}
/// The two equal banks of vents act in series. Their effective area changes
/// only when the operator moves the inlet.
pub(super) fn free_area(inlet: f64) -> f64 {
    let vent_area = (VENTS as f64) * PI * VENT_RADIUS.powi(2);
    vent_area * inlet / (1. + inlet.powi(2)).sqrt()
}

/// Evaluate oxygen-limited heat release, flame geometry and transfer to the base.
pub(super) fn flame(
    s: &State,
    lit: bool,
    free_area: f64,
    params: &crate::PhysicalParameters,
) -> Flame {
    // Effective inlet speed combines entrainment in still air with the draft
    // of the warm support can.
    let draft =
        (0.16_f64.powi(2) + 2. * G * (-CANDLE_FOOT) * (1. - AMBIENT / s.plume).max(0.)).sqrt();
    let air_flow = 0.62 * free_area * draft * 1.19;
    let burn_rate = if lit {
        (params.burn_rate * ((s.wick - 400.) / 120.).clamp(0., 1.)).min(air_flow * 0.232 / 3.46)
    } else {
        0.
    };
    let flame_w = burn_rate * PCI * 0.97;
    let wax_height = s.wax.max(0.) / (params.wax_density * PI * CANDLE_RADIUS.powi(2));
    let free_flame = if burn_rate == params.burn_rate {
        0.042
    } else if burn_rate == 0. {
        0.
    } else {
        0.042 * (burn_rate / params.burn_rate).powf(0.4)
    };
    let distance = -(CANDLE_FOOT + wax_height);
    // Finite circular receiver, effective point-source coupling at the flame centroid.
    let flame_height = free_flame.min(distance.max(0.));
    let from_source = distance - 0.5 * flame_height;
    let capture = 1. - from_source / from_source.hypot(BORE);
    let radiation = 0.5 * capture * 0.65 * RADIANT_FRACTION * flame_w;
    let plume_base = 30. * AREA * (s.plume - s.hot_wall);
    let base_w = radiation + plume_base;
    Flame {
        flame_w,
        flame_height,
        wax_height,
        base_w,
        plume_base,
        air_flow,
    }
}
