//! Two common-pressure control volumes exchange enthalpy through the regenerator.
use crate::parameters::{AREA, CP_R, R, STEEL_CP};
use crate::{Sample, State};
/// Effective heat conductance between each gas cell and its half of the matrix (W/K).
pub(super) const MATRIX_FILM: f64 = 0.035;
pub(super) struct GasRates {
    pub(super) energy: f64,
    pub(super) hot_moles: f64,
    pub(super) matrix: f64,
    pub(super) matrix_cold: f64,
}
/// Apply the open-cell first laws and both regenerator heat balances.
pub(super) fn rates(s: &State, a: &Sample, dvol: f64) -> GasRates {
    let dvh = AREA * s.wool_v;
    let reg_hot = MATRIX_FILM * (s.matrix - a.gas_hot);
    let reg_cold = MATRIX_FILM * (s.matrix_cold - a.gas_cold);
    let qh = a.gas_wall_w[0] + reg_hot;
    let qc = a.gas_wall_w[1] + reg_cold;
    let volume = a.vh + a.vc;
    let hot_fraction = a.vh / volume;
    // Eliminate dp/dt between the two open-cell first laws. The sign of
    // this enthalpy flux sets the donor even if the shaft is stationary.
    let flux = hot_fraction * (qh + qc - CP_R * a.pressure * dvol) + CP_R * a.pressure * dvh - qh;
    let to_hot = flux >= 0.;
    let (donor, first, second, weight) = if to_hot {
        (a.gas_cold, s.matrix_cold, s.matrix, 1. - hot_fraction)
    } else {
        (a.gas_hot, s.matrix, s.matrix_cold, hot_fraction)
    };
    // Two idealised finite-capacity fibre beds in series. Use the uncorrected
    // capacity rate to estimate local NTU and close the pressure equation
    // with the resulting outlet enthalpy. UA is estimated per half-bed.
    let cap_estimate = flux.abs() / donor;
    let effectiveness = if cap_estimate > 0. {
        -(-a.parameters.regenerator_ua / cap_estimate).exp_m1()
    } else {
        1.
    };
    let middle = donor + effectiveness * (first - donor);
    let outlet = middle + effectiveness * (second - middle);
    let mole_flow = flux / (CP_R * R * (donor + weight * (outlet - donor)));
    let flow_capacity = CP_R * R * mole_flow.abs();
    let (q_first, q_second) = (
        flow_capacity * (middle - donor),
        flow_capacity * (outlet - middle),
    );
    let (from_hot_face, from_cold_face) = if to_hot {
        (q_second, q_first)
    } else {
        (q_first, q_second)
    };
    let axial_matrix = 0.025 * (s.matrix - s.matrix_cold);
    GasRates {
        energy: qh + qc + q_first + q_second - a.pressure * dvol,
        hot_moles: mole_flow,
        matrix: (-reg_hot - from_hot_face - axial_matrix)
            / (0.5 * (a.parameters.wool_mass * STEEL_CP)),
        matrix_cold: (-reg_cold - from_cold_face + axial_matrix)
            / (0.5 * (a.parameters.wool_mass * STEEL_CP)),
    }
}
