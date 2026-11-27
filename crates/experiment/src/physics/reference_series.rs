//! Angular series and CSV export for the reference experiment.
use super::*;
impl Model {
    /// Generate the 63 reference columns including both endpoints at the prescribed speed.
    pub fn graph_data(&self, intervals: usize, loop_seconds: f64) -> GraphData {
        assert!(intervals >= 8, "Pelo menos 8 intervalos são necessários");
        assert!(loop_seconds.is_finite() && loop_seconds > 0.0);
        let c = self.config;
        let omega = TAU / loop_seconds;
        let nylon_total = self.nylon_total_in_crank_radius();
        let stroke = c.membrane_swept_cm3 * 1e-6 / (c.illustrative_membrane_area_cm2 * 1e-4);
        let initial = self.state(0.0);
        let mut previous_dw = initial.work_derivative_j_rad;
        let mut previous_theta = 0.0;
        let mut work = 0.0;
        let mut output = GraphData {
            degrees: Vec::with_capacity(intervals + 1),
            columns: BTreeMap::new(),
            parameters: BTreeMap::new(),
        };
        for i in 0..=intervals {
            let theta = TAU * i as f64 / intervals as f64;
            let degree = theta.to_degrees();
            let s = self.state(theta);
            let k = self.kinematics(theta);
            if i > 0 {
                work += (previous_dw + s.work_derivative_j_rad) * 0.5 * (theta - previous_theta);
            }
            previous_dw = s.work_derivative_j_rad;
            previous_theta = theta;
            let delta_u = s.internal_energy_j - initial.internal_energy_j;
            let si = theta.sin();
            let co = theta.cos();
            let root = (c.rod_length_radius_ratio.powi(2) - si * si).sqrt();
            let phi = theta + c.phase_difference_rad;
            let gap = k.central_pin_y_r - k.guide_y_r;
            output.degrees.push(degree);
            let values = [
                ("theta_rad", theta),
                ("time_s", theta / TAU * loop_seconds),
                ("pressure_kpa", s.pressure_pa / 1000.0),
                (
                    "delta_p_kpa",
                    s.pressure_pa / 1000.0 - c.atmospheric_pressure_pa / 1000.0,
                ),
                ("force_N", s.force_n),
                ("torque_Nm", s.torque_nm),
                ("volume_cm3", s.volume_cm3),
                ("membrane", s.membrane),
                ("displacer", s.displacer),
                ("cd_projection", -co),
                ("central_projection", -phi.cos()),
                ("heat_rate_J_rad", s.net_heat_derivative_j_rad),
                ("heat_J", delta_u + work),
                ("work_J", work),
                ("delta_u_J", delta_u),
                ("temperature_effective_K", s.temperature_effective_k),
                ("hot_mole_fraction", s.hot_moles / self.n_mol),
                ("hot_fraction", s.hot_moles / self.n_mol),
                ("hot_mole_derivative_rad", s.hot_mole_derivative_rad),
                ("sin_theta", si),
                ("cos_theta", co),
                ("lateral_y_r", -co),
                ("lateral_z_r", si),
                ("central_y_r", -phi.cos()),
                ("central_z_r", phi.sin()),
                ("phi1_deg", degree),
                ("phi2_deg", degree + c.phase_difference_rad.to_degrees()),
                ("phi3_deg", degree),
                ("membrane_derivative_rad", s.membrane_derivative_rad),
                (
                    "membrane_second_derivative_rad2",
                    k.membrane_second_derivative_rad2,
                ),
                ("displacer_derivative_rad", s.displacer_derivative_rad),
                (
                    "displacer_second_derivative_rad2",
                    k.displacer_second_derivative_rad2,
                ),
                (
                    "membrane_velocity_stroke_s",
                    omega * s.membrane_derivative_rad,
                ),
                (
                    "membrane_acceleration_stroke_s2",
                    omega.powi(2) * k.membrane_second_derivative_rad2,
                ),
                (
                    "displacer_velocity_stroke_s",
                    omega * s.displacer_derivative_rad,
                ),
                (
                    "displacer_acceleration_stroke_s2",
                    omega.powi(2) * k.displacer_second_derivative_rad2,
                ),
                ("rod_angle_deg", si.atan2(root).to_degrees()),
                ("rod_direction_y", root / c.rod_length_radius_ratio),
                ("rod_direction_z", si / c.rod_length_radius_ratio),
                ("rod_length_fraction", 1.0),
                ("nylon_upper_fraction", k.nylon_upper_r / nylon_total),
                (
                    "nylon_lower_fraction",
                    (nylon_total - k.nylon_upper_r) / nylon_total,
                ),
                ("nylon_angle_deg", k.central_pin_z_r.atan2(gap).to_degrees()),
                ("nylon_direction_y", gap / k.nylon_upper_r),
                ("nylon_direction_z", k.central_pin_z_r / k.nylon_upper_r),
                ("hot_volume_cm3", s.hot_volume_cm3),
                ("cold_volume_cm3", s.cold_volume_cm3),
                ("cold_fraction", s.cold_moles / self.n_mol),
                (
                    "hot_fraction_derivative_rad",
                    s.hot_mole_derivative_rad / self.n_mol,
                ),
                ("volume_derivative_cm3_rad", s.volume_derivative_cm3_rad),
                (
                    "hot_volume_derivative_cm3_rad",
                    s.hot_volume_derivative_cm3_rad,
                ),
                (
                    "cold_volume_derivative_cm3_rad",
                    s.cold_volume_derivative_cm3_rad,
                ),
                ("cd_y_velocity_radius_s", omega * si),
                ("cd_y_acceleration_radius_s2", omega.powi(2) * co),
                ("cd_z_velocity_radius_s", omega * co),
                ("cd_z_acceleration_radius_s2", -omega.powi(2) * si),
                ("fixed_displacement", 0.0),
                ("fixed_velocity", 0.0),
                ("fixed_acceleration", 0.0),
                ("membrane_effective_m", stroke * s.membrane),
                ("d_membrane_m_rad", stroke * s.membrane_derivative_rad),
                ("power_indicated_W", omega * s.torque_nm),
            ];
            for (name, value) in values {
                output
                    .columns
                    .entry(name.into())
                    .or_default()
                    .push(Some(value));
            }
            output
                .columns
                .entry("tan_theta".into())
                .or_default()
                .push(if co.abs() < 1e-10 {
                    None
                } else {
                    Some(theta.tan())
                });
        }
        for (name, value) in [
            ("hot_temperature_K", c.hot_temperature_k),
            ("cold_temperature_K", c.cold_temperature_k),
            ("p_atm_pa", c.atmospheric_pressure_pa),
            (
                "illustrative_area_m2",
                c.illustrative_membrane_area_cm2 * 1e-4,
            ),
            ("illustrative_effective_stroke_m", stroke),
            ("lambda_rod", c.rod_length_radius_ratio),
            ("phase_difference_deg", c.phase_difference_rad.to_degrees()),
            ("radius_ratio", c.central_lateral_radius_ratio),
            ("nominal_loop_duration_s", loop_seconds),
            ("nominal_omega_rad_s", omega),
            ("nylon_total_in_crank_radius", nylon_total),
        ] {
            output.parameters.insert(name.into(), value);
        }
        output
    }
}

#[derive(Debug, Clone)]
pub struct GraphData {
    pub degrees: Vec<f64>,
    pub columns: BTreeMap<String, Vec<Option<f64>>>,
    pub parameters: BTreeMap<String, f64>,
}

impl GraphData {
    pub fn column(&self, name: &str) -> Option<&[Option<f64>]> {
        self.columns.get(name).map(Vec::as_slice)
    }

    /// Write the historical JSON schema with ten decimal places for curve samples.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"degrees\":[");
        for (i, degree) in self.degrees.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write!(out, "{degree:.17}").unwrap();
        }
        out.push_str("],\"columns\":{");
        for (i, (name, values)) in self.columns.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write!(out, "\"{name}\":[").unwrap();
            for (j, value) in values.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                match value {
                    Some(v) if v.is_finite() => write!(out, "{v:.10}").unwrap(),
                    _ => out.push_str("null"),
                }
            }
            out.push(']');
        }
        out.push_str("},\"parameters\":{");
        for (i, (name, value)) in self.parameters.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            write!(out, "\"{name}\":{value:.17}").unwrap();
        }
        out.push_str("},\"derived_curve_notice\":\"Velocidades e acelerações são derivadas geométricas na volta de referência, não dinâmica integrada. As curvas em curso/s e curso/s² são normalizadas pelo curso. Frações dos trechos do nylon somam um; não estimam a tração.\",\"notice\":\"Grandezas ilustrativas do modelo; rotação prescrita. O torque da pressão não é o torque resultante Iα.\"}");
        out
    }
}
