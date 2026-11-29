//! Versioned calibration and experiment files. Derived observations are rebuilt from the solver.
use super::*;
use crate::checkpoint_format::{Coordinates, Solver, filled_jacket};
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
    Water(bool),
    Brake(f64),
    Inlet(f64),
}
impl Command {
    fn apply(self, engine: &mut Engine) {
        match self {
            Self::Kick => engine.kick(),
            Self::Water(present) => engine.set_water_present(present),
            Self::Light(lit) => engine.set_lit(lit),
            Self::Inlet(level) => engine.set_inlet(level),
            Self::Brake(level) => engine.set_load(level),
        }
    }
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
    #[serde(default = "filled_jacket")]
    water_present: bool,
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
    // A bounded history may begin partway through a lap, after its anchor was evicted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_cycle: Option<CycleMeter>,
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
    /// Physical parameters and their original units, uncertainty and provenance.
    pub fn calibration(&self) -> &Calibration {
        &self.calibration
    }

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
    fn replay_from(&self, engine: Engine, times: &[f64]) -> Result<Vec<Reading>, String> {
        use stirling_engine::STEP;
        let mut commands = self.commands.iter().peekable();
        let origin = engine.state().elapsed;
        let end = self.engine.state().elapsed;
        let tick = |time: f64| ((time - origin) / STEP).round() as u64;
        let ticks_per_second = (1. / STEP).round() as u64;
        let mut previous_time = 0.;
        let mut current_tick = 0;
        let mut result = Vec::with_capacity(times.len());
        let mut replay = Self::from_engine(engine);
        let mut advance_to = |engine: &mut Experiment, target_tick: u64| {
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
                advance_to(&mut replay, tick(entry.time_s));
                entry.command.apply(&mut replay.engine);
                replay.record(entry.command);
            }
            advance_to(&mut replay, target_tick);
            result.push(replay.reading());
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
            first_cycle: self
                .history
                .front()
                .filter(|r| r.state.elapsed > self.origin.state().elapsed)
                .map(|r| r.cycle),
            readings: self
                .history
                .iter()
                .map(|r| Observation {
                    state: r.state,
                    lit: r.lit,
                    water_present: r.sample.water_present,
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
        let file: Trial = serde_json::from_str(input).map_err(|e| e.to_string())?;
        if file.build != env!("TRIAL_BUILD") {
            return Err("Incompatible solver build".into());
        }
        Self::load_trial(file)
    }
    /// Check same-build observations before comparison, preserving cross-build replay.
    pub fn trial_for_comparison(input: &str) -> Result<Self, String> {
        let file: Trial = serde_json::from_str(input).map_err(|e| e.to_string())?;
        let same_build = file.build == env!("TRIAL_BUILD");
        let seed = file.first_cycle;
        let run = Self::load_trial(file)?;
        if same_build {
            run.verify_recipe(seed)?;
        }
        Ok(run)
    }
    /// Reproduce the recorded states with the current solver, including trials from another build.
    pub fn verify_trial(input: &str) -> Result<(), String> {
        let file: Trial = serde_json::from_str(input).map_err(|e| e.to_string())?;
        let seed = file.first_cycle;
        Self::load_trial(file)?.verify_recipe(seed)
    }
    fn verify_recipe(&self, seed: Option<CycleMeter>) -> Result<(), String> {
        if let Some(seed) = seed {
            let first = self.history.front().unwrap();
            if self.replay_at(&[first.state.elapsed])?[0].cycle != seed {
                return Err("Command replay differs from the initial cycle measurement".into());
            }
        }
        let mut engine = self.origin.at_step_boundary();
        let mut phase = 20;
        // File timestamps come from accepted solver steps. Decimal measurement
        // times in replay_at may be rounded, but journal timestamps must match.
        let mut advance_to = |engine: &mut Engine, time| -> Result<(), String> {
            while engine.state().elapsed < time {
                engine.advance_until(1., |e| {
                    phase = if phase == 1 { 20 } else { phase - 1 };
                    e.state().elapsed >= time
                });
            }
            if engine.state().elapsed != time {
                return Err(format!("No matching solver step at {time} s"));
            }
            Ok(())
        };
        let mut commands = self.commands.iter().peekable();
        for reading in self.history.iter() {
            let time = reading.state.elapsed;
            let mut after_command = false;
            while let Some(entry) = commands.next_if(|c| c.time_s <= time) {
                advance_to(&mut engine, entry.time_s)?;
                entry.command.apply(&mut engine);
                after_command = entry.time_s == time;
            }
            advance_to(&mut engine, time)?;
            if *engine.state() != reading.state
                || engine.is_lit() != reading.lit
                || engine.water_present() != reading.sample.water_present
                || engine.inlet_fraction() != reading.inlet
                || engine.brake_coefficient() != reading.brake_coefficient
                || after_command != reading.after_command
            {
                return Err(format!(
                    "Command replay differs from the recorded state at {time} s"
                ));
            }
        }
        let last = self.history.back().unwrap();
        if phase != self.steps_until_sample
            || self.transient_tail != (phase != 20 && !last.after_command)
        {
            return Err("Command replay differs from the recorded sampling phase".into());
        }
        Ok(())
    }
    fn load_trial(file: Trial) -> Result<Self, String> {
        if file.version != 1 {
            return Err("Incompatible trial version".into());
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
        let mut previous = file.initial.state;
        for entry in file.readings {
            let time = entry.state.elapsed;
            if !(from..=to).contains(&time)
                || history
                    .back()
                    .is_some_and(|r: &Reading| r.state.elapsed >= time)
            {
                return Err("Invalid reading time".into());
            }
            if !entry.state.counters_follow(&previous) {
                return Err(format!(
                    "Irreversible energy or fuel counter runs backwards at {time} s"
                ));
            }
            previous = entry.state;
            let frame = Engine::resume(
                p,
                EngineCheckpoint {
                    state: entry.state,
                    lit: entry.lit,
                    water_present: entry.water_present,
                    inlet: entry.inlet,
                    load: entry.load,
                    ..file.checkpoint
                },
            )?;
            let mut r = Reading::new(&frame, origin.state(), history.back());
            if history.is_empty()
                && time > from
                && let Some(seed) = file.first_cycle
            {
                r.cycle = seed;
            }
            r.after_command = entry.after_command;
            history.push_back(r);
        }
        let tail = history.back_mut().unwrap();
        if tail.state != *engine.state()
            || tail.lit != engine.is_lit()
            || tail.sample.water_present != engine.water_present()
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
    fn draining_and_refilling_the_jacket_survive_checkpoint_and_replay() {
        let mut run = Experiment::prepared();
        run.advance(0.05);
        run.water(false);
        run.advance(0.1);
        let file = run.export_trial().unwrap();
        Experiment::verify_trial(&file).unwrap();
        let mut resumed = Experiment::import_trial(&file).unwrap();
        let dry = resumed.reading();
        assert!(!dry.sample.water_present);
        assert_eq!(crate::quantities::get("water").unwrap().value(&dry), None);
        let column = crate::quantities::ALL
            .iter()
            .position(|q| q.key == "water")
            .unwrap();
        assert_eq!(csv_row(&dry).split(',').nth(column), Some(""));
        for experiment in [&mut resumed, &mut run] {
            experiment.water(true);
            experiment.advance(0.02);
        }
        assert_eq!(resumed.reading().state, run.reading().state);
        assert!(resumed.reading().sample.water_present);
        Experiment::verify_trial(&resumed.export_trial().unwrap()).unwrap();
        let mut edited: Value = serde_json::from_str(&file).unwrap();
        edited["commands"] = json!([]);
        assert!(Experiment::verify_trial(&edited.to_string()).is_err());
    }

    #[test]
    fn older_trials_with_implicit_water_can_still_be_compared() {
        let mut run = Experiment::default();
        run.advance(0.02);
        let mut file: Value = serde_json::from_str(&run.export_trial().unwrap()).unwrap();
        for key in ["initial", "checkpoint"] {
            file[key].as_object_mut().unwrap().remove("water_present");
        }
        for reading in file["readings"].as_array_mut().unwrap() {
            reading.as_object_mut().unwrap().remove("water_present");
        }
        file["build"] = json!("older-build");
        Experiment::verify_trial(&file.to_string()).unwrap();
    }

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
        Experiment::verify_trial(&file).unwrap();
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
    fn verification_rejects_missing_commands_and_edited_observations() {
        let mut run = Experiment::default();
        run.kick();
        run.brake(0.4);
        run.advance(0.1 + 0.3 * STEP);
        let valid = run.export_trial().unwrap();
        Experiment::verify_trial(&valid).unwrap();
        let mut file: Trial = serde_json::from_str(&valid).unwrap();
        file.commands.clear();
        let changed = serde_json::to_string(&file).unwrap();
        assert!(Experiment::import_trial(&changed).is_ok());
        assert!(Experiment::verify_trial(&changed).is_err());
        assert!(Experiment::trial_for_comparison(&changed).is_err());

        let mut file: Trial = serde_json::from_str(&valid).unwrap();
        file.readings[1].state.omega += 0.1;
        assert!(Experiment::verify_trial(&serde_json::to_string(&file).unwrap()).is_err());
        file.build = "other-solver".into();
        let cross_build = serde_json::to_string(&file).unwrap();
        assert!(Experiment::trial_for_comparison(&cross_build).is_ok());
        assert!(Experiment::verify_trial(&cross_build).is_err());
    }

    #[test]
    fn import_checks_counter_signs_and_progression_but_accepts_signed_work() {
        let mut run = Experiment::default();
        run.kick();
        run.brake(0.6);
        run.advance(0.1);
        let valid = run.export_trial().unwrap();
        for value in [-1., 0.] {
            let mut file: Trial = serde_json::from_str(&valid).unwrap();
            file.checkpoint.state.brake_j = value;
            file.readings.last_mut().unwrap().state.brake_j = value;
            assert!(Experiment::import_trial(&serde_json::to_string(&file).unwrap()).is_err());
        }
        let mut file: Trial = serde_json::from_str(&valid).unwrap();
        for s in std::iter::once(&mut file.initial.state)
            .chain(file.readings.iter_mut().map(|r| &mut r.state))
            .chain(std::iter::once(&mut file.checkpoint.state))
        {
            s.work_j -= 10.;
            s.indicated_j -= 10.;
            s.transfers.handle -= 10.;
            s.transfers.rejected -= 10.;
        }
        assert!(Experiment::import_trial(&serde_json::to_string(&file).unwrap()).is_ok());
    }

    #[test]
    fn integrated_energy_closes_after_kick_braking_and_extinction() {
        let mut run = Experiment::default();
        let start = run.reading().sample;
        run.kick();
        run.brake(0.5);
        run.advance(1.);
        run.light(false);
        run.advance(1.);
        let e = run.energy_report();
        let end = run.reading().sample;
        let atmospheric = stirling_engine::ATM * ((end.vh - start.vh) + (end.vc - start.vc));
        assert!((e["atmospheric_work"].as_f64().unwrap() - atmospheric).abs() < 1e-5);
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
