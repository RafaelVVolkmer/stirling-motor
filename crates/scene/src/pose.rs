//! Project a physical observation into the authored camera coordinate system.
use stirling_engine::{CENTRAL, METRES_PER_VERTICAL_UNIT};
use stirling_experiment::{Experiment, Reading};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub wool_offset: f64, // vertical displacement in original scene coordinates
    pub water_present: bool,
    pub wax_fraction: f64,
    pub flame_fraction: f64,
    /// Fraction of the sealed charge in the lower, hot cell.
    pub hot_charge_fraction: f64,
    /// Signed change of the hot fraction per physical second.
    pub hot_charge_rate: f64,
    pub gas_temperatures: Option<[f64; 2]>,
}
impl Default for Pose {
    /// Use the neutral authored pose before an experiment is selected.
    fn default() -> Self {
        Self {
            wool_offset: 0.,
            water_present: true,
            wax_fraction: 1.,
            flame_fraction: 1.,
            hot_charge_fraction: 0.5,
            hot_charge_rate: 0.,
            gas_temperatures: None,
        }
    }
}
impl Pose {
    /// Lower nylon segment, in scene coordinates or projected SVG pixels.
    /// The signed scale converts upward scene motion to the target y axis.
    pub fn nylon_curve(self, guide: [f64; 2], eye: [f64; 2], y_scale: f64) -> [[f64; 2]; 4] {
        let lift = self.wool_offset * y_scale;
        let sag =
            0.5 * (self.wool_offset.max(0.) * y_scale.abs() * (eye[1] - guide[1]).abs()).sqrt();
        let point = |fraction: f64| {
            [
                guide[0] + fraction * (eye[0] - guide[0]) + sag,
                guide[1] + fraction * (eye[1] + lift - guide[1]),
            ]
        };
        [
            guide,
            point(1. / 3.),
            point(2. / 3.),
            [eye[0], eye[1] + lift],
        ]
    }
    pub(crate) fn reference() -> Self {
        static INITIAL: std::sync::OnceLock<Pose> = std::sync::OnceLock::new();
        *INITIAL.get_or_init(|| {
            let mut pose = Self::from(&Experiment::default().reading());
            pose.wool_offset = 0.;
            pose.gas_temperatures = None;
            pose
        })
    }
}
impl From<&Reading> for Pose {
    /// Project a selected physical reading into the authored scene coordinates.
    fn from(reading: &Reading) -> Self {
        Pose {
            wool_offset: (reading.state.wool
                - stirling_engine::linkage(reading.state.angle).rope_floor)
                / (2. * CENTRAL)
                * 0.65
                * 1.25
                * 0.9781476007338057,
            water_present: reading.sample.water_present,
            wax_fraction: (reading.sample.wax_height / (0.50 * METRES_PER_VERTICAL_UNIT))
                .clamp(0., 1.),
            flame_fraction: reading.sample.flame_height / (0.3627 * METRES_PER_VERTICAL_UNIT),
            hot_charge_fraction: reading.state.hot_moles / reading.moles,
            hot_charge_rate: reading.rates.hot_moles / reading.moles,
            gas_temperatures: Some([reading.sample.gas_hot, reading.sample.gas_cold]),
        }
    }
}
