//! Lumped thermal capacities of the candle, plume, housing and water bath.
use crate::parameters::{
    AMBIENT, BORE, CAP_COLD, CHAMBER, COLD_SKIN, FUEL_ENTHALPY, HOT_SKIN, PCI, PLUME_CAP,
    RADIANT_FRACTION, STAND_CAPACITY, STAND_SKIN, WALL, WICK_CAP, WICK_FRACTION, bath_capacity,
};
use crate::{Sample, State};
use std::f64::consts::TAU;
pub(super) struct Temperatures {
    pub(super) rejected: f64,
    pub(super) wick: f64,
    pub(super) plume: f64,
    pub(super) stand: f64,
    pub(super) hot_wall: f64,
    pub(super) cold_wall: f64,
    pub(super) water: f64,
}
/// Return temperature rates in kelvin per second at the supplied state.
pub(super) fn rates(s: &State, a: &Sample) -> Temperatures {
    // Axial conduction through the cylindrical aluminium wall, k A / L.
    let bridge = 185. * TAU * BORE * WALL / (CHAMBER * 0.5) * (s.hot_wall - s.cold_wall);
    let stand_base = 0.09 * (s.stand - s.hot_wall);
    let stand_in = 10. * STAND_SKIN * (s.plume - s.stand);
    let stand_out = STAND_SKIN
        * (9. * (s.stand - AMBIENT) + 0.35 * 5.670374419e-8 * (s.stand.powi(4) - AMBIENT.powi(4)));
    let film = if a.water_present { 320. } else { 8. };
    let jacket_in = film * COLD_SKIN * (s.cold_wall - s.water);
    let lost_hot = HOT_SKIN
        * (8. * (s.hot_wall - AMBIENT)
            + 0.35 * 5.670374419e-8 * (s.hot_wall.powi(4) - AMBIENT.powi(4)));
    Temperatures {
        rejected: stand_out
            + lost_hot
            + 0.15 * (s.water - AMBIENT)
            + 0.0045 * (s.wick - AMBIENT)
            + a.air_flow * 1005. * (s.plume - AMBIENT)
            + a.flame_w / (0.97 * PCI) * FUEL_ENTHALPY
            + RADIANT_FRACTION * a.flame_w
            - (a.base_w - a.plume_base)
            + (a.flame_w / 0.97 - a.flame_w),
        wick: (a.flame_w * WICK_FRACTION
            - a.flame_w / (PCI * 0.97) * FUEL_ENTHALPY
            - 0.0045 * (s.wick - AMBIENT))
            / WICK_CAP,
        plume: ((1. - WICK_FRACTION - RADIANT_FRACTION) * a.flame_w
            - stand_in
            - a.plume_base
            - a.air_flow * 1005. * (s.plume - AMBIENT))
            / PLUME_CAP,
        stand: (stand_in - stand_out - stand_base) / STAND_CAPACITY,
        hot_wall: (a.base_w + stand_base - bridge - lost_hot - a.gas_wall_w[0])
            / a.parameters.hot_capacity,
        cold_wall: (bridge - jacket_in - a.gas_wall_w[1]) / CAP_COLD,
        water: (jacket_in - 0.15 * (s.water - AMBIENT)) / bath_capacity(a.water_present),
    }
}
