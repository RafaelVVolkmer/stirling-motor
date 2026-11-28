//! Versioned calibration and experiment files. Derived observations are rebuilt from the solver.
use super::*;
use crate::checkpoint_format::{Coordinates, Solver};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use stirling_engine::{EngineCheckpoint, PhysicalParameters, Storage};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Preparation {
    Cold,
    Preheated,
    Checkpoint,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Kick,
    Light(bool),
    Brake(f64),
    Inlet(f64),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecordedCommand {
    pub time_s: f64,
    pub command: Command,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Drawing,
    Literature,
    Estimate,
    Measurement,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
    pub value: f64,
    pub unit: String,
    pub origin: Origin,
    pub uncertainty: Option<f64>,
    /// Optional drawing, publication or measurement file identifying the evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Calibration {
    pub id: String,
    pub parameters: BTreeMap<String, Parameter>,
}
impl Calibration {
    pub fn new(p: &PhysicalParameters) -> Self {
        Self {
            id: if *p == PhysicalParameters::default() {
                "nominal-v1"
            } else {
                "custom"
            }
            .into(),
            parameters: p
                .entries()
                .zip(PhysicalParameters::default().entries())
                .map(|((spec, value), (_, nominal))| {
                    (
                        spec.name.into(),
                        Parameter {
                            value,
                            unit: spec.unit.into(),
                            origin: if value != nominal {
                                Origin::Estimate
                            } else {
                                match spec.origin {
                                    "drawing" => Origin::Drawing,
                                    "literature" => Origin::Literature,
                                    _ => Origin::Estimate,
                                }
                            },
                            uncertainty: None,
                            reference: None,
                        },
                    )
                })
                .collect(),
        }
    }
    pub fn physical(&self) -> Result<PhysicalParameters, String> {
        let mut p = PhysicalParameters::default();
        if self.id.trim().is_empty() || self.parameters.len() != p.entries().count() {
            return Err("Incomplete calibration".into());
        }
        for (spec, _) in PhysicalParameters::default().entries() {
            let entry = self.parameters.get(spec.name).ok_or(spec.name)?;
            if entry.unit != spec.unit
                || entry.uncertainty.is_some_and(|v| !v.is_finite() || v < 0.)
            {
                return Err(format!("Invalid unit or uncertainty: {}", spec.name));
            }
            p.set(spec.name, entry.value)?;
        }
        p.validate()?;
        Ok(p)
    }
}

#[derive(Serialize, Deserialize)]
struct Observation {
    #[serde(with = "Coordinates")]
    state: State,
    lit: bool,
    inlet: f64,
    load: f64,
    after_command: bool,
}
#[derive(Serialize, Deserialize)]
struct Trial {
    version: u32,
    build: String,
    commit: String,
    calibration: Calibration,
    #[serde(with = "Solver")]
    initial: EngineCheckpoint,
    preparation: Preparation,
    #[serde(with = "Solver")]
    checkpoint: EngineCheckpoint,
    steps_until_sample: u8,
    transient_tail: bool,
    commands: Vec<RecordedCommand>,
    coordinate_units: BTreeMap<String, String>,
    readings: Vec<Observation>,
    energy_j: Value,
}
fn units() -> BTreeMap<String, String> {
    [
        ("rad", "angle rotation"),
        ("rad/s", "omega"),
        ("m", "wool"),
        ("m/s", "wool_v"),
        ("J", "energy work_j indicated_j brake_j fuel_j transfers.*"),
        ("mol", "hot_moles moles"),
        (
            "K",
            "wick plume stand hot_wall cold_wall water matrix matrix_cold",
        ),
        ("kg", "wax"),
        ("s", "elapsed remainder time_s"),
        ("N·m·s/rad", "load"),
        ("1", "inlet"),
    ]
    .into_iter()
    .flat_map(|(unit, keys)| {
        keys.split_whitespace()
            .map(move |k| (k.into(), unit.into()))
    })
    .collect()
}
impl Experiment {
    pub fn calibrated(calibration: Calibration) -> Result<Self, String> {
        let mut run = Self::from_engine(Engine::configured(calibration.physical()?)?);
        run.calibration = Rc::new(calibration);
        run.preparation = Preparation::Cold;
        Ok(run)
    }
    /// Re-run the command recipe and sample the nearest accepted step at each requested time.
    pub fn replay_at(&self, times: &[f64]) -> Result<Vec<Reading>, String> {
        self.replay_from(self.origin.at_step_boundary(), times)
    }
    /// Apply a different calibration to the same preparation, actuator sequence and timestamps.
    pub fn replay_calibrated(
        &self,
        calibration: &Calibration,
        times: &[f64],
    ) -> Result<Vec<Reading>, String> {
        let p = calibration.physical()?;
        let initial = match self.preparation {
            Preparation::Cold => Engine::configured(p)?,
            Preparation::Preheated if p == PhysicalParameters::default() => {
                crate::prepared_engine()
            }
            Preparation::Preheated => Engine::preheated_with(p)?,
            Preparation::Checkpoint => {
                return Err("A custom initial checkpoint requires its original calibration".into());
            }
        };
        self.replay_from(initial, times)
    }
    fn replay_from(&self, mut engine: Engine, times: &[f64]) -> Result<Vec<Reading>, String> {
        use stirling_engine::STEP;
        let mut commands = self.commands.iter().peekable();
        let origin = engine.state().elapsed;
        let end = self.engine.state().elapsed;
        let tick = |time: f64| ((time - origin) / STEP).round() as u64;
        let ticks_per_second = (1. / STEP).round() as u64;
        let mut previous_time = 0.;
        let mut current_tick = 0;
        let mut result = Vec::with_capacity(times.len());
        let mut advance_to = |engine: &mut Engine, target_tick: u64| {
            let ticks = target_tick - current_tick;
            for _ in 0..ticks / ticks_per_second {
                engine.advance(1.);
            }
            engine.advance((ticks % ticks_per_second) as f64 * STEP);
            current_tick = target_tick;
        };
        for &time in times {
            if !(previous_time..=end + 0.5 * STEP).contains(&time) || time < origin - 0.5 * STEP {
                return Err("Measurement times must be ordered and inside the trial".into());
            }
            let target_tick = tick(time).min(tick(end));
            while let Some(entry) = commands.next_if(|entry| tick(entry.time_s) <= target_tick) {
                advance_to(&mut engine, tick(entry.time_s));
                match entry.command {
                    Command::Kick => engine.kick(),
                    Command::Light(lit) => engine.set_lit(lit),
                    Command::Inlet(level) => engine.set_inlet(level),
                    Command::Brake(level) => engine.set_load(level),
                }
            }
            advance_to(&mut engine, target_tick);
            result.push(Reading::new(&engine));
            previous_time = time;
        }
        Ok(result)
    }
    /// Changes in storage and transfers from the initial condition, all in joules.
    pub fn energy_report(&self) -> Value {
        let start = self.origin.state();
        let end = self.engine.state();
        let a = self.origin.storage();
        let b = self.engine.storage();
        let t = start.transfers;
        let u = end.transfers;
        let fuel = end.fuel_j - start.fuel_j;
        let handle = u.handle - t.handle;
        let ignition = u.ignition - t.ignition;
        let bearing = u.bearing - t.bearing;
        let nylon = u.nylon - t.nylon;
        let contact = u.contact - t.contact;
        let drag = u.drag - t.drag;
        let rejected = u.rejected - t.rejected;
        let brake = end.brake_j - start.brake_j;
        let atmosphere = (end.work_j - start.work_j) - (end.indicated_j - start.indicated_j);
        let Storage {
            thermal,
            shaft,
            displacer,
            membrane,
            nylon: rope,
            contact: stop,
            gravity,
        } = b;
        json!({"thermal":thermal-a.thermal,"shaft_kinetic":shaft-a.shaft,"displacer_kinetic":displacer-a.displacer,
            "membrane_elastic":membrane-a.membrane,"nylon_elastic":rope-a.nylon,"stop_elastic":stop-a.contact,"gravity":gravity-a.gravity,
            "fuel":fuel,"handle":handle,"ignition":ignition,"bearing_loss":bearing,"nylon_loss":nylon,"contact_loss":contact,
            "displacer_drag":drag,"rejected_heat":rejected,"brake":brake,"atmospheric_work":atmosphere,
            "residual":fuel+handle+ignition-(b.total()-a.total())-bearing-nylon-contact-drag-rejected-brake-atmosphere})
    }
    pub fn export_trial(&self) -> Result<String, String> {
        serde_json::to_string(&Trial {
            version: 1,
            build: env!("TRIAL_BUILD").into(),
            commit: env!("TRIAL_COMMIT").into(),
            calibration: (*self.calibration).clone(),
            initial: self.origin.checkpoint(),
            preparation: self.preparation,
            checkpoint: self.engine.checkpoint(),
            steps_until_sample: self.steps_until_sample,
            transient_tail: self.transient_tail,
            commands: (*self.commands).clone(),
            coordinate_units: units(),
            readings: self
                .history
                .iter()
                .map(|r| Observation {
                    state: r.state,
                    lit: r.lit,
                    inlet: r.inlet,
                    load: r.brake_coefficient,
                    after_command: r.after_command,
                })
                .collect(),
            energy_j: self.energy_report(),
        })
        .map_err(|e| e.to_string())
    }
    pub fn import_trial(input: &str) -> Result<Self, String> {
        Self::load_trial(input, true)
    }
    /// Read the measurements and command recipe for a cross-build comparison.
    pub fn trial_for_comparison(input: &str) -> Result<Self, String> {
        Self::load_trial(input, false)
    }
    fn load_trial(input: &str, require_same_build: bool) -> Result<Self, String> {
        let file: Trial = serde_json::from_str(input).map_err(|e| e.to_string())?;
        if file.version != 1 || require_same_build && file.build != env!("TRIAL_BUILD") {
            return Err("Incompatible trial version or solver build".into());
        }
        let p = file.calibration.physical()?;
        let origin = Engine::resume(p, file.initial)?;
        let engine = Engine::resume(p, file.checkpoint)?;
        let from = origin.state().elapsed;
        let to = engine.state().elapsed;
        if file.coordinate_units != units()
            || from > to
            || file.initial.moles != file.checkpoint.moles
            || !(1..=20).contains(&file.steps_until_sample)
            || file.transient_tail && file.steps_until_sample == 20
            || !(1..=HISTORY_CAPACITY).contains(&file.readings.len())
        {
            return Err("Invalid sampling history".into());
        }
        let mut last = from;
        for entry in &file.commands {
            if !(last..=to).contains(&entry.time_s)
                || matches!(entry.command,Command::Brake(v)|Command::Inlet(v) if !(0. ..=1.).contains(&v))
            {
                return Err("Invalid command history".into());
            }
            last = entry.time_s;
        }
        let mut history = VecDeque::new();
        for entry in file.readings {
            let time = entry.state.elapsed;
            if !(from..=to).contains(&time)
                || history
                    .back()
                    .is_some_and(|r: &Reading| r.state.elapsed >= time)
            {
                return Err("Invalid reading time".into());
            }
            let frame = Engine::resume(
                p,
                EngineCheckpoint {
                    state: entry.state,
                    lit: entry.lit,
                    inlet: entry.inlet,
                    load: entry.load,
                    ..file.checkpoint
                },
            )?;
            let mut r = Reading::new(&frame);
            r.after_command = entry.after_command;
            history.push_back(r);
        }
        let tail = history.back_mut().unwrap();
        if tail.state != *engine.state()
            || tail.lit != engine.is_lit()
            || tail.inlet != engine.inlet_fraction()
            || tail.brake_coefficient != engine.brake_coefficient()
        {
            return Err("Last reading differs from the checkpoint".into());
        }
        Ok(Self {
            engine,
            origin: Rc::new(origin),
            preparation: file.preparation,
            calibration: Rc::new(file.calibration),
            commands: Rc::new(file.commands),
            transient_tail: file.transient_tail,
            steps_until_sample: file.steps_until_sample,
            revision: next_revision(),
            history: Rc::new(history.into_iter().collect()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stirling_engine::STEP;

    #[test]
    fn bundled_warm_start_equals_a_fresh_nominal_preparation() {
        let stored = crate::prepared_engine();
        let calculated = Engine::preheated_with(PhysicalParameters::default()).unwrap();
        let encode = |engine: Engine| {
            serde_json::to_vec(&crate::checkpoint_format::SavedEngine(engine.checkpoint())).unwrap()
        };
        assert_eq!(encode(stored), encode(calculated));
    }

    #[test]
    fn trial_restores_full_window_commands_and_fractional_clock() {
        let mut run = Experiment::prepared();
        run.kick();
        for _ in 0..31 {
            run.advance(1.);
        }
        run.advance(0.35 * STEP);
        run.light(false);
        let mark = run.checkpoint();
        run.inlet(0.5);
        run.restore(&mark);
        run.brake(0.25);
        let file = run.export_trial().unwrap();
        let mut copy = Experiment::import_trial(&file).unwrap();
        assert_eq!(copy.history().len(), HISTORY_CAPACITY);
        assert_eq!(copy.commands.len(), 3);
        assert_eq!(
            copy.replay_at(&[copy.reading().state.elapsed]).unwrap()[0].state,
            copy.reading().state
        );
        assert_eq!(copy.export_trial().unwrap(), file);
        for dt in [0.7 * STEP, 0.49, 0.5 * STEP] {
            run.advance(dt);
            copy.advance(dt);
            assert_eq!(copy.reading().state, run.reading().state);
        }
        let invalid = file.replace("\"version\":1", "\"version\":999");
        assert!(Experiment::import_trial(&invalid).is_err());
    }
    #[test]
    fn integrated_energy_closes_after_kick_braking_and_extinction() {
        let mut run = Experiment::default();
        run.kick();
        run.brake(0.5);
        run.advance(1.);
        run.light(false);
        run.advance(1.);
        let e = run.energy_report();
        assert!(e["handle"].as_f64().unwrap() > 0.);
        assert!(e["brake"].as_f64().unwrap() > 0.);
        for key in [
            "bearing_loss",
            "contact_loss",
            "nylon_loss",
            "displacer_drag",
        ] {
            assert!(e[key].as_f64().unwrap() >= 0.);
        }
        assert!(e["residual"].as_f64().unwrap().abs() < 0.0001, "{e}");
    }

    #[test]
    fn replay_matches_decimal_measurement_times_to_the_nearest_command_step() {
        let mut run = Experiment::default();
        let mut expected = Vec::new();
        for _ in 0..8 {
            run.advance(1.);
            run.kick();
            expected.push(run.reading().state);
        }
        let times: Vec<_> = (1..=8).map(f64::from).collect();
        let actual = run.replay_at(&times).unwrap();
        for (reading, state) in actual.iter().zip(expected) {
            assert_eq!(reading.state, state);
        }
        assert!(run.replay_at(&[8. + STEP]).is_err());
        assert!(run.replay_at(&[2., 1.]).is_err());
    }
}
