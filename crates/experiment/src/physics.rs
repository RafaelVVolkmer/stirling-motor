//! Historical prescribed-angle reference for offline comparison with the V18 fixtures.
//! The sealed gas has two constant-temperature cells at common pressure. The nylon is taut,
//! and the two lateral rods move in phase. Distances are relative to the lateral crank radius.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt::{self, Write};

pub const GAS_CONSTANT: f64 = 8.314_462_618_153_24;
pub const NOMINAL_LOOP_SECONDS: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub hot_temperature_k: f64,
    pub cold_temperature_k: f64,
    pub mean_pressure_pa: f64,
    pub atmospheric_pressure_pa: f64,
    pub hot_clearance_cm3: f64,
    pub cold_clearance_cm3: f64,
    pub displacer_swept_cm3: f64,
    pub membrane_swept_cm3: f64,
    pub rod_length_radius_ratio: f64,
    pub central_lateral_radius_ratio: f64,
    pub phase_difference_rad: f64,
    pub illustrative_membrane_area_cm2: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hot_temperature_k: 450.0,
            cold_temperature_k: 300.0,
            mean_pressure_pa: 101_325.0,
            atmospheric_pressure_pa: 101_325.0,
            hot_clearance_cm3: 12.0,
            cold_clearance_cm3: 20.0,
            displacer_swept_cm3: 60.0,
            membrane_swept_cm3: 20.0,
            rod_length_radius_ratio: 8.0,
            central_lateral_radius_ratio: 13.0 / 6.0,
            phase_difference_rad: FRAC_PI_2,
            illustrative_membrane_area_cm2: 10.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelError(pub &'static str);

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for ModelError {}

impl Config {
    pub fn validate(&self) -> Result<(), ModelError> {
        for value in [
            self.hot_temperature_k,
            self.cold_temperature_k,
            self.mean_pressure_pa,
            self.atmospheric_pressure_pa,
            self.hot_clearance_cm3,
            self.cold_clearance_cm3,
            self.displacer_swept_cm3,
            self.membrane_swept_cm3,
            self.rod_length_radius_ratio,
            self.central_lateral_radius_ratio,
            self.illustrative_membrane_area_cm2,
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(ModelError(
                    "Os parâmetros físicos devem ser positivos e finitos.",
                ));
            }
        }
        // This API represents a tabletop, two-temperature air engine.
        // Bound ratios as well as absolute parameters to keep control-hull
        // arithmetic, derivatives and pressure calibration well conditioned.
        if !(1.0..=5_000.).contains(&self.cold_temperature_k)
            || !(1.0..=5_000.).contains(&self.hot_temperature_k)
            || ![self.mean_pressure_pa, self.atmospheric_pressure_pa]
                .iter()
                .all(|p| (1.0..=1e8).contains(p))
            || ![
                self.hot_clearance_cm3,
                self.cold_clearance_cm3,
                self.displacer_swept_cm3,
                self.membrane_swept_cm3,
                self.illustrative_membrane_area_cm2,
            ]
            .iter()
            .all(|v| (1e-6..=1e6).contains(v))
            || !(0.001..=100.).contains(&self.central_lateral_radius_ratio)
            || self.rod_length_radius_ratio > 1000.
        {
            return Err(ModelError("Parâmetro fora do domínio numérico da bancada."));
        }
        if !self.phase_difference_rad.is_finite() || self.phase_difference_rad.abs() > 1000. * TAU {
            return Err(ModelError("A defasagem deve ser finita."));
        }
        if self.hot_temperature_k <= self.cold_temperature_k {
            return Err(ModelError("É necessário T_quente > T_fria > 0 K."));
        }
        if self.rod_length_radius_ratio <= 1.0 + 2.0 * self.central_lateral_radius_ratio {
            return Err(ModelError(
                "É necessário L/r_m > 1 + 2 r_d/r_m para o percurso do nylon.",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Trend {
    Rising,
    Falling,
    Turning,
}

impl Trend {
    pub fn from_derivative(value: f64, tolerance: f64) -> Self {
        if value > tolerance {
            Self::Rising
        } else if value < -tolerance {
            Self::Falling
        } else {
            Self::Turning
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Rising => "↑",
            Self::Falling => "↓",
            Self::Turning => "↕",
        }
    }

    pub fn motion_label(self) -> &'static str {
        match self {
            Self::Rising => "sobe",
            Self::Falling => "desce",
            Self::Turning => "inverte",
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum GasFlow {
    ColdToHot,
    HotToCold,
    Reversing,
}

impl GasFlow {
    pub fn label(self) -> &'static str {
        match self {
            Self::ColdToHot => "fria → quente",
            Self::HotToCold => "quente → fria",
            Self::Reversing => "inversão do fluxo",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Kinematics {
    pub membrane: f64,
    pub membrane_derivative_rad: f64,
    pub membrane_second_derivative_rad2: f64,
    pub displacer: f64,
    pub displacer_derivative_rad: f64,
    pub displacer_second_derivative_rad2: f64,
    pub guide_y_r: f64,
    pub guide_y_derivative_r_rad: f64,
    pub central_pin_y_r: f64,
    pub central_pin_z_r: f64,
    pub nylon_upper_r: f64,
    pub nylon_reference_y_r: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct State {
    pub theta_rad: f64,
    pub theta_degrees: f64,
    pub membrane: f64,
    pub displacer: f64,
    pub membrane_derivative_rad: f64,
    pub displacer_derivative_rad: f64,
    pub pressure_pa: f64,
    pub pressure_derivative_pa_rad: f64,
    pub volume_cm3: f64,
    pub membrane_volume_cm3: f64,
    pub hot_volume_cm3: f64,
    pub cold_volume_cm3: f64,
    pub volume_derivative_cm3_rad: f64,
    pub hot_volume_derivative_cm3_rad: f64,
    pub cold_volume_derivative_cm3_rad: f64,
    pub temperature_effective_k: f64,
    pub temperature_effective_derivative_k_rad: f64,
    pub hot_moles: f64,
    pub cold_moles: f64,
    pub hot_mole_derivative_rad: f64,
    pub force_n: f64,
    pub torque_nm: f64,
    pub internal_energy_j: f64,
    pub internal_energy_derivative_j_rad: f64,
    pub work_derivative_j_rad: f64,
    pub net_heat_derivative_j_rad: f64,
    pub pressure_trend: Trend,
    pub volume_trend: Trend,
    pub temperature_trend: Trend,
    pub membrane_motion: Trend,
    pub displacer_motion: Trend,
    pub gas_flow: GasFlow,
}

impl State {
    /// Resolve aliases used by the original reference exporter.
    pub fn sp(&self) -> f64 {
        self.membrane
    }
    pub fn sd(&self) -> f64 {
        self.displacer
    }
    pub fn pressure_kpa(&self) -> f64 {
        self.pressure_pa / 1000.0
    }
}

/// Snapshot used by the reference geometry, markers and curves.
#[derive(Debug, Clone, Copy)]
pub struct SceneAnimationState {
    pub thermodynamics: State,
    pub mechanism: Kinematics,
    pub cd_angle_rad: f64,
    pub cd_y_radius: f64,
    pub cd_z_radius: f64,
    pub lateral_phase_rad: f64,
    pub central_phase_rad: f64,
    pub equivalent_time_s: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct MechanicalState {
    pub theta_rad: f64,
    pub phi1_rad: f64,
    pub phi2_rad: f64,
    pub phi3_rad: f64,
    pub delta_pressure_pa: f64,
    pub volume_derivative_m3_rad: f64,
    pub indicated_torque_nm: f64,
    pub illustrative_force_n: f64,
    pub prescribed_omega_rad_s: Option<f64>,
    pub prescribed_rpm: Option<f64>,
    pub membrane_velocity_stroke_s: Option<f64>,
    pub displacer_velocity_stroke_s: Option<f64>,
    pub indicated_power_w: Option<f64>,
    pub effective_stroke_m: Option<f64>,
    pub volume_conjugate_area_m2: Option<f64>,
    pub conjugate_force_n: Option<f64>,
    pub membrane_from_minimum_m: Option<f64>,
    pub membrane_derivative_m_rad: Option<f64>,
    pub membrane_velocity_m_s: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
pub struct CycleMetrics {
    pub n_mol: f64,
    pub pressure_min_pa: f64,
    pub pressure_max_pa: f64,
    pub pressure_mean_pa: f64,
    pub volume_min_cm3: f64,
    pub volume_max_cm3: f64,
    pub temperature_effective_min_k: f64,
    pub temperature_effective_max_k: f64,
    pub cycle_work_j: f64,
    /// Calculate the reversible temperature limit for this reference cycle.
    pub reversible_efficiency_limit: f64,
}

#[derive(Debug, Clone)]
pub struct Model {
    config: Config,
    n_mol: f64,
}

#[derive(Debug, Clone, Copy)]
struct Volumes {
    k: Kinematics,
    membrane: f64,
    hot: f64,
    cold: f64,
    total: f64,
    d_membrane: f64,
    d_hot: f64,
    d_cold: f64,
    d: f64,
    d_d: f64,
}

impl Default for Model {
    fn default() -> Self {
        Self::new(Config::default()).expect("Configuração padrão válida")
    }
}

impl Model {
    pub fn config(&self) -> Config {
        self.config
    }
    pub fn n_mol(&self) -> f64 {
        self.n_mol
    }
    /// Replace the whole calibrated model only after validation succeeds.
    pub fn reconfigure(&mut self, config: Config) -> Result<(), ModelError> {
        *self = Self::new(config)?;
        Ok(())
    }
    pub fn new(config: Config) -> Result<Self, ModelError> {
        config.validate()?;
        let mut result = Self { config, n_mol: 0.0 };
        let count = 4096;
        let mean_inverse_d = compensated_sum(
            (0..count).map(|i| 1.0 / result.volumes(TAU * i as f64 / count as f64).d),
        ) / count as f64;
        result.n_mol = config.mean_pressure_pa / (GAS_CONSTANT * mean_inverse_d);
        if !result.n_mol.is_finite() || result.n_mol <= 0. {
            return Err(ModelError("Falha na calibração de pressão."));
        }
        Ok(result)
    }

    pub fn kinematics(&self, theta: f64) -> Kinematics {
        assert!(theta.is_finite(), "Ângulo deve ser finito");
        let lambda = self.config.rod_length_radius_ratio;
        let rho = self.config.central_lateral_radius_ratio;
        let si = theta.sin();
        let co = theta.cos();
        let root = (lambda * lambda - si * si).sqrt();
        let membrane = ((-co - root + 1.0 + lambda) / 2.0).clamp(0., 1.);
        let dm = (si + si * co / root) / 2.0;
        let d2m = 0.5 * (co + (co * co - si * si) / root + si * si * co * co / root.powi(3));
        let ym = -lambda - 1.0 + 2.0 * membrane;
        let dym = 2.0 * dm;
        let ddym = 2.0 * d2m;
        let phi = theta + self.config.phase_difference_rad;
        let z = rho * phi.sin();
        let y = -rho * phi.cos();
        let dz = rho * phi.cos();
        let dy = rho * phi.sin();
        let ddz = -rho * phi.sin();
        let ddy = rho * phi.cos();
        let gap = y - ym;
        let dgap = dy - dym;
        let ddgap = ddy - ddym;
        let upper = (z * z + gap * gap).sqrt();
        let dupper = (z * dz + gap * dgap) / upper;
        let ddupper = (dz * dz + z * ddz + dgap * dgap + gap * ddgap - dupper * dupper) / upper;
        let reference = ym + upper;
        Kinematics {
            membrane,
            membrane_derivative_rad: dm,
            membrane_second_derivative_rad2: d2m,
            displacer: ((reference + rho) / (2.0 * rho)).clamp(0., 1.),
            displacer_derivative_rad: (dym + dupper) / (2.0 * rho),
            displacer_second_derivative_rad2: (ddym + ddupper) / (2.0 * rho),
            guide_y_r: ym,
            guide_y_derivative_r_rad: dym,
            central_pin_y_r: y,
            central_pin_z_r: z,
            nylon_upper_r: upper,
            nylon_reference_y_r: reference,
        }
    }

    fn volumes(&self, theta: f64) -> Volumes {
        let k = self.kinematics(theta);
        let c = self.config;
        let membrane = c.membrane_swept_cm3 * k.membrane;
        let d_membrane = c.membrane_swept_cm3 * k.membrane_derivative_rad;
        let hot = c.hot_clearance_cm3 + c.displacer_swept_cm3 * k.displacer;
        let d_hot = c.displacer_swept_cm3 * k.displacer_derivative_rad;
        let cold = c.cold_clearance_cm3 + c.displacer_swept_cm3 * (1.0 - k.displacer) + membrane;
        let d_cold = -d_hot + d_membrane;
        Volumes {
            k,
            membrane,
            hot,
            cold,
            total: hot + cold,
            d_membrane,
            d_hot,
            d_cold,
            d: 1e-6 * (hot / c.hot_temperature_k + cold / c.cold_temperature_k),
            d_d: 1e-6 * (d_hot / c.hot_temperature_k + d_cold / c.cold_temperature_k),
        }
    }

    /// Evaluate angular derivatives per radian, absolute pressure in Pa and volumes in cm³.
    pub fn state(&self, theta_rad: f64) -> State {
        assert!(theta_rad.is_finite(), "Ângulo deve ser finito");
        let theta = theta_rad.rem_euclid(TAU);
        let c = self.config;
        let v = self.volumes(theta);
        let p = self.n_mol * GAS_CONSTANT / v.d;
        let dp = -p * v.d_d / v.d;
        let total_m3 = v.total * 1e-6;
        let dtotal_m3 = v.d_membrane * 1e-6;
        let tef = p * total_m3 / (self.n_mol * GAS_CONSTANT);
        let dtef = (dp * total_m3 + p * dtotal_m3) / (self.n_mol * GAS_CONSTANT);
        let nq = p * v.hot * 1e-6 / (GAS_CONSTANT * c.hot_temperature_k);
        let nf = p * v.cold * 1e-6 / (GAS_CONSTANT * c.cold_temperature_k);
        let dnq = 1e-6 * (dp * v.hot + p * v.d_hot) / (GAS_CONSTANT * c.hot_temperature_k);
        let du = 2.5 * (dp * total_m3 + p * dtotal_m3);
        let dw = p * dtotal_m3;
        State {
            theta_rad: theta,
            theta_degrees: theta.to_degrees(),
            membrane: v.k.membrane,
            displacer: v.k.displacer,
            membrane_derivative_rad: v.k.membrane_derivative_rad,
            displacer_derivative_rad: v.k.displacer_derivative_rad,
            pressure_pa: p,
            pressure_derivative_pa_rad: dp,
            volume_cm3: v.total,
            membrane_volume_cm3: v.membrane,
            hot_volume_cm3: v.hot,
            cold_volume_cm3: v.cold,
            volume_derivative_cm3_rad: v.d_membrane,
            hot_volume_derivative_cm3_rad: v.d_hot,
            cold_volume_derivative_cm3_rad: v.d_cold,
            temperature_effective_k: tef,
            temperature_effective_derivative_k_rad: dtef,
            hot_moles: nq,
            cold_moles: nf,
            hot_mole_derivative_rad: dnq,
            force_n: (p - c.atmospheric_pressure_pa) * c.illustrative_membrane_area_cm2 * 1e-4,
            torque_nm: (p - c.atmospheric_pressure_pa) * dtotal_m3,
            internal_energy_j: 2.5 * p * total_m3,
            internal_energy_derivative_j_rad: du,
            work_derivative_j_rad: dw,
            net_heat_derivative_j_rad: du + dw,
            pressure_trend: Trend::from_derivative(dp, 1.0),
            volume_trend: Trend::from_derivative(v.d_membrane, 0.01),
            temperature_trend: Trend::from_derivative(dtef, 0.05),
            membrane_motion: Trend::from_derivative(v.k.membrane_derivative_rad, 0.002),
            displacer_motion: Trend::from_derivative(v.k.displacer_derivative_rad, 0.002),
            gas_flow: if dnq > 1e-8 {
                GasFlow::ColdToHot
            } else if dnq < -1e-8 {
                GasFlow::HotToCold
            } else {
                GasFlow::Reversing
            },
        }
    }

    pub fn scene_state(&self, theta: f64) -> SceneAnimationState {
        let state = self.state(theta);
        SceneAnimationState {
            thermodynamics: state,
            mechanism: self.kinematics(theta),
            cd_angle_rad: state.theta_rad,
            cd_y_radius: -theta.cos(),
            cd_z_radius: theta.sin(),
            lateral_phase_rad: state.theta_rad,
            central_phase_rad: (state.theta_rad + self.config.phase_difference_rad).rem_euclid(TAU),
            equivalent_time_s: state.theta_rad / TAU * NOMINAL_LOOP_SECONDS,
        }
    }

    pub fn mechanical_state(
        &self,
        theta: f64,
        omega_rad_s: Option<f64>,
        effective_stroke_m: Option<f64>,
    ) -> MechanicalState {
        assert!(omega_rad_s.is_none_or(f64::is_finite), "ω deve ser finito");
        assert!(
            effective_stroke_m.is_none_or(|v| v.is_finite() && v > 0.0),
            "O curso efetivo deve ser positivo e finito"
        );
        let s = self.state(theta);
        let dp = s.pressure_pa - self.config.atmospheric_pressure_pa;
        let swept = self.config.membrane_swept_cm3 * 1e-6;
        MechanicalState {
            theta_rad: s.theta_rad,
            phi1_rad: s.theta_rad,
            phi2_rad: (s.theta_rad + self.config.phase_difference_rad).rem_euclid(TAU),
            phi3_rad: s.theta_rad,
            delta_pressure_pa: dp,
            volume_derivative_m3_rad: s.volume_derivative_cm3_rad * 1e-6,
            indicated_torque_nm: s.torque_nm,
            illustrative_force_n: s.force_n,
            prescribed_omega_rad_s: omega_rad_s,
            prescribed_rpm: omega_rad_s.map(|w| w * 60.0 / TAU),
            membrane_velocity_stroke_s: omega_rad_s.map(|w| w * s.membrane_derivative_rad),
            displacer_velocity_stroke_s: omega_rad_s.map(|w| w * s.displacer_derivative_rad),
            indicated_power_w: omega_rad_s.map(|w| w * s.torque_nm),
            effective_stroke_m,
            volume_conjugate_area_m2: effective_stroke_m.map(|h| swept / h),
            conjugate_force_n: effective_stroke_m.map(|h| dp * swept / h),
            membrane_from_minimum_m: effective_stroke_m.map(|h| h * s.membrane),
            membrane_derivative_m_rad: effective_stroke_m.map(|h| h * s.membrane_derivative_rad),
            membrane_velocity_m_s: omega_rad_s
                .zip(effective_stroke_m)
                .map(|(w, h)| w * h * s.membrane_derivative_rad),
        }
    }

    pub fn cycle(&self, samples: usize) -> Vec<State> {
        assert!(samples >= 8, "Pelo menos 8 amostras são necessárias");
        (0..samples)
            .map(|i| self.state(TAU * i as f64 / samples as f64))
            .collect()
    }

    /// Integrate absolute boundary work over a periodic revolution.
    pub fn cycle_work_j(&self, samples: usize) -> f64 {
        let states = self.cycle(samples);
        TAU / samples as f64 * compensated_sum(states.iter().map(|s| s.work_derivative_j_rad))
    }

    pub fn cycle_metrics(&self, samples: usize) -> CycleMetrics {
        let states = self.cycle(samples);
        let min = |f: fn(&State) -> f64| states.iter().map(f).fold(f64::INFINITY, f64::min);
        let max = |f: fn(&State) -> f64| states.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
        CycleMetrics {
            n_mol: self.n_mol,
            pressure_min_pa: min(|s| s.pressure_pa),
            pressure_max_pa: max(|s| s.pressure_pa),
            pressure_mean_pa: compensated_sum(states.iter().map(|s| s.pressure_pa))
                / samples as f64,
            volume_min_cm3: min(|s| s.volume_cm3),
            volume_max_cm3: max(|s| s.volume_cm3),
            temperature_effective_min_k: min(|s| s.temperature_effective_k),
            temperature_effective_max_k: max(|s| s.temperature_effective_k),
            cycle_work_j: TAU / samples as f64
                * compensated_sum(states.iter().map(|s| s.work_derivative_j_rad)),
            reversible_efficiency_limit: 1.0
                - self.config.cold_temperature_k / self.config.hot_temperature_k,
        }
    }

    /// Return the nylon length under the reference geometry.
    pub fn nylon_total_in_crank_radius(&self) -> f64 {
        let c = self.config;
        1.0 + c.rod_length_radius_ratio
            + c.central_lateral_radius_ratio
            + 2.0 * c.central_lateral_radius_ratio * c.cold_clearance_cm3 / c.displacer_swept_cm3
    }
}
mod reference_series;
pub use reference_series::*;
fn compensated_sum(values: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut correction) = (0.0_f64, 0.0_f64);
    for value in values {
        let next = sum + value;
        correction += if sum.abs() >= value.abs() {
            (sum - next) + value
        } else {
            (value - next) + sum
        };
        sum = next;
    }
    sum + correction
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn close(actual: f64, expected: f64, absolute: f64, relative: f64) {
        assert!(
            (actual - expected).abs() <= absolute + relative * expected.abs(),
            "{actual:.16} != {expected:.16} (diff {})",
            (actual - expected).abs()
        );
    }

    #[test]
    fn failed_reconfiguration_preserves_charge_and_state() {
        let mut model = Model::default();
        let original = model.config();
        let charge = model.n_mol();
        for v in [f64::MAX, f64::MIN_POSITIVE, f64::NAN] {
            assert!(
                model
                    .reconfigure(Config {
                        hot_clearance_cm3: v,
                        ..original
                    })
                    .is_err()
            );
            assert_eq!(model.config(), original);
            assert_eq!(model.n_mol(), charge);
        }
        model
            .reconfigure(Config {
                mean_pressure_pa: original.mean_pressure_pa * 2.,
                ..original
            })
            .unwrap();
        assert!((model.n_mol() - 2. * charge).abs() < 1e-14);
    }
    #[test]
    fn calibrated_pressure_and_reference_cycle() {
        let model = Model::default();
        let metric = model.cycle_metrics(4096);
        close(model.n_mol, 0.0035135875571180313, 1e-16, 0.0);
        close(metric.pressure_mean_pa, 101325.0, 1e-8, 0.0);
        close(metric.pressure_min_pa, 86158.21958214692, 1e-8, 0.0);
        close(metric.pressure_max_pa, 119175.84642460507, 1e-8, 0.0);
        close(metric.volume_min_cm3, 92.0, 1e-12, 0.0);
        close(metric.volume_max_cm3, 112.0, 1e-12, 0.0);
        close(metric.cycle_work_j, 0.3607744917539946, 1e-12, 0.0);
        close(metric.reversible_efficiency_limit, 1.0 / 3.0, 1e-15, 0.0);
    }

    #[test]
    fn rigid_rods_and_taut_nylon_keep_physical_lengths() {
        let m = Model::default();
        let c = m.config;
        let length = c.rod_length_radius_ratio;
        let total = m.nylon_total_in_crank_radius();
        for i in 0..=720 {
            let theta = TAU * i as f64 / 720.0;
            let k = m.kinematics(theta);
            let rod = theta.sin().hypot(-theta.cos() - k.guide_y_r);
            close(rod, length, 3e-14, 0.0);
            let wool_attachment_y = k.nylon_reference_y_r - total;
            let upper = k.central_pin_z_r.hypot(k.central_pin_y_r - k.guide_y_r);
            let lower = k.guide_y_r - wool_attachment_y;
            close(upper + lower, total, 3e-14, 0.0);
            assert!(lower > 0.0);
            assert!(k.central_pin_y_r > k.guide_y_r);
            assert!(k.membrane >= -1e-14 && k.membrane <= 1.0 + 1e-14);
            assert!(k.displacer >= -1e-14 && k.displacer <= 1.0 + 1e-14);
        }
    }

    #[test]
    fn first_and_second_derivatives_match_finite_differences() {
        let m = Model::default();
        let h = 1e-5;
        for theta in [0.0, 0.123, 0.8, FRAC_PI_2, 1.8, 2.7, PI, 3.6, 4.9, 6.1] {
            let s = m.state(theta);
            let (a, b) = (m.state(theta - h), m.state(theta + h));
            for (analytic, lower, upper) in [
                (s.pressure_derivative_pa_rad, a.pressure_pa, b.pressure_pa),
                (s.volume_derivative_cm3_rad, a.volume_cm3, b.volume_cm3),
                (
                    s.temperature_effective_derivative_k_rad,
                    a.temperature_effective_k,
                    b.temperature_effective_k,
                ),
                (s.membrane_derivative_rad, a.membrane, b.membrane),
                (s.displacer_derivative_rad, a.displacer, b.displacer),
                (s.hot_mole_derivative_rad, a.hot_moles, b.hot_moles),
                (
                    s.hot_volume_derivative_cm3_rad,
                    a.hot_volume_cm3,
                    b.hot_volume_cm3,
                ),
                (
                    s.cold_volume_derivative_cm3_rad,
                    a.cold_volume_cm3,
                    b.cold_volume_cm3,
                ),
            ] {
                close(analytic, (upper - lower) / (2.0 * h), 2e-7, 2e-7);
            }
            let (k, ka, kb) = (
                m.kinematics(theta),
                m.kinematics(theta - h),
                m.kinematics(theta + h),
            );
            close(
                k.membrane_second_derivative_rad2,
                (kb.membrane_derivative_rad - ka.membrane_derivative_rad) / (2.0 * h),
                2e-8,
                0.0,
            );
            close(
                k.displacer_second_derivative_rad2,
                (kb.displacer_derivative_rad - ka.displacer_derivative_rad) / (2.0 * h),
                2e-8,
                0.0,
            );
        }
    }

    #[test]
    fn closed_gas_conserves_moles_and_common_pressure() {
        let m = Model::default();
        for s in m.cycle(360) {
            close(s.hot_moles + s.cold_moles, m.n_mol, 2e-18, 0.0);
            let pq =
                s.hot_moles * GAS_CONSTANT * m.config.hot_temperature_k / (s.hot_volume_cm3 * 1e-6);
            let pf = s.cold_moles * GAS_CONSTANT * m.config.cold_temperature_k
                / (s.cold_volume_cm3 * 1e-6);
            close(pq, pf, 6e-11, 0.0);
            close(s.pressure_pa, pq, 6e-11, 0.0);
            close(
                s.hot_volume_cm3 + s.cold_volume_cm3,
                s.volume_cm3,
                1e-12,
                0.0,
            );
            close(
                s.hot_volume_derivative_cm3_rad + s.cold_volume_derivative_cm3_rad,
                s.volume_derivative_cm3_rad,
                1e-12,
                0.0,
            );
            assert!(s.hot_volume_cm3 > 0.0 && s.cold_volume_cm3 > 0.0);
            assert!(s.temperature_effective_k > m.config.cold_temperature_k);
            assert!(s.temperature_effective_k < m.config.hot_temperature_k);
        }
    }

    #[test]
    fn cycle_closure_dead_centres_and_cd_phase() {
        let m = Model::default();
        for theta in [0.0, 0.721, 2.0, 4.0, -0.5] {
            let (a, b) = (m.state(theta), m.state(theta + TAU));
            close(a.pressure_pa, b.pressure_pa, 5e-10, 0.0);
            close(a.volume_cm3, b.volume_cm3, 1e-12, 0.0);
            close(a.membrane, b.membrane, 1e-13, 0.0);
            close(a.displacer, b.displacer, 1e-13, 0.0);
        }
        close(m.state(0.0).membrane, 0.0, 1e-14, 0.0);
        close(m.state(PI).membrane, 1.0, 1e-14, 0.0);
        close(m.state(FRAC_PI_2).displacer, 1.0, 1e-14, 0.0);
        close(m.state(3.0 * FRAC_PI_2).displacer, 0.0, 1e-14, 0.0);
        for theta in [FRAC_PI_2, 3.0 * FRAC_PI_2] {
            close(m.state(theta).displacer_derivative_rad, 0.0, 1e-14, 0.0);
        }
        for i in 0..360 {
            let a = m.scene_state((i as f64).to_radians());
            close(a.cd_angle_rad, a.lateral_phase_rad, 0.0, 0.0);
            close(
                a.cd_y_radius.powi(2) + a.cd_z_radius.powi(2),
                1.0,
                1e-14,
                0.0,
            );
            close(
                (a.central_phase_rad - a.lateral_phase_rad).rem_euclid(TAU),
                FRAC_PI_2,
                1e-14,
                0.0,
            );
        }
    }

    #[test]
    fn indicated_torque_matches_virtual_work_and_power() {
        let m = Model::default();
        let omega = TAU / 8.0;
        let stroke = 0.02;
        for s in m.cycle(360) {
            let mechanical = m.mechanical_state(s.theta_rad, Some(omega), Some(stroke));
            close(
                mechanical.conjugate_force_n.unwrap()
                    * mechanical.membrane_derivative_m_rad.unwrap(),
                s.torque_nm,
                1e-14,
                0.0,
            );
            close(
                mechanical.indicated_power_w.unwrap(),
                s.torque_nm * omega,
                1e-14,
                0.0,
            );
        }
        let no_scale = m.mechanical_state(1.0, None, None);
        assert!(no_scale.prescribed_omega_rad_s.is_none());
        assert!(no_scale.conjugate_force_n.is_none());
        assert!(no_scale.indicated_power_w.is_none());
    }

    #[test]
    fn cycle_energy_and_phase_reversal() {
        let m = Model::default();
        let states = m.cycle(4096);
        let scale = TAU / states.len() as f64;
        let du = scale * compensated_sum(states.iter().map(|s| s.internal_energy_derivative_j_rad));
        let q = scale * compensated_sum(states.iter().map(|s| s.net_heat_derivative_j_rad));
        close(du, 0.0, 1e-12, 0.0);
        close(q, m.cycle_work_j(4096), 1e-12, 0.0);
        let area = compensated_sum(states.iter().zip(states.iter().cycle().skip(1)).map(
            |(a, b)| 0.5 * (a.pressure_pa + b.pressure_pa) * (b.volume_cm3 - a.volume_cm3) * 1e-6,
        ));
        close(area, m.cycle_work_j(4096), 1e-6, 0.0);
        let zero = Model::new(Config {
            phase_difference_rad: 0.0,
            ..Config::default()
        })
        .unwrap();
        let reverse = Model::new(Config {
            phase_difference_rad: -FRAC_PI_2,
            ..Config::default()
        })
        .unwrap();
        close(zero.cycle_work_j(4096), 0.0, 1e-12, 0.0);
        close(
            reverse.cycle_work_j(4096),
            -m.cycle_work_j(4096),
            1e-12,
            0.0,
        );
    }

    #[test]
    fn all_63_graph_columns_match_all_361_python_reference_samples() {
        let m = Model::default();
        let data = m.graph_data(360, 8.0);
        assert_eq!(data.columns.len(), 63);
        assert_eq!(data.degrees.len(), 361);
        let reference = include_str!("../../../tests/fixtures/physics_v18_reference.csv");
        let mut lines = reference.lines();
        let headers: Vec<_> = lines.next().unwrap().split(',').collect();
        assert_eq!(headers.len(), 64);
        let mut count = 0;
        for (index, line) in lines.enumerate() {
            let fields: Vec<_> = line.split(',').collect();
            assert_eq!(fields.len(), 64);
            close(data.degrees[index], fields[0].parse().unwrap(), 1e-12, 0.0);
            for (name, expected) in headers[1..].iter().zip(fields[1..].iter()) {
                let value = data.columns[*name][index];
                if *expected == "null" {
                    assert!(value.is_none(), "{name} at {index}");
                } else {
                    let expected: f64 = expected.parse().unwrap();
                    let actual = value.unwrap();
                    assert!(
                        (actual - expected).abs() < 5.2e-11,
                        "{name} at {index}: {actual:.15} != {expected:.15}"
                    );
                }
            }
            count += 1;
        }
        assert_eq!(count, 361);
    }

    #[test]
    fn graph_conservation_and_undefined_tangent() {
        let data = Model::default().graph_data(360, 8.0);
        let get = |name: &str, i: usize| data.columns[name][i].unwrap();
        assert!(data.columns["tan_theta"][90].is_none());
        assert!(data.columns["tan_theta"][270].is_none());
        for i in 0..361 {
            close(
                get("hot_fraction", i) + get("cold_fraction", i),
                1.0,
                1e-14,
                0.0,
            );
            close(
                get("nylon_upper_fraction", i) + get("nylon_lower_fraction", i),
                1.0,
                1e-14,
                0.0,
            );
            close(
                get("heat_J", i),
                get("work_J", i) + get("delta_u_J", i),
                1e-14,
                0.0,
            );
            assert!(get("nylon_upper_fraction", i) > 0.0 && get("nylon_lower_fraction", i) > 0.0);
        }
        let serialized = data.to_json();
        assert!(!serialized.contains("NaN"));
        assert!(!serialized.contains("Infinity"));
        assert!(serialized.contains("\"columns\""));
    }

    #[test]
    fn invalid_physics_is_rejected() {
        for config in [
            Config {
                rod_length_radius_ratio: 1.0,
                ..Config::default()
            },
            Config {
                rod_length_radius_ratio: 5.0,
                ..Config::default()
            },
            Config {
                central_lateral_radius_ratio: 5.0,
                ..Config::default()
            },
            Config {
                hot_temperature_k: 299.0,
                ..Config::default()
            },
            Config {
                mean_pressure_pa: 0.0,
                ..Config::default()
            },
            Config {
                cold_temperature_k: f64::NAN,
                ..Config::default()
            },
            Config {
                membrane_swept_cm3: -1.0,
                ..Config::default()
            },
            Config {
                phase_difference_rad: f64::INFINITY,
                ..Config::default()
            },
        ] {
            assert!(Model::new(config).is_err());
        }
        assert!(std::panic::catch_unwind(|| Model::default().state(f64::NAN)).is_err());
        assert!(std::panic::catch_unwind(|| Model::default().cycle(7)).is_err());
    }
}
