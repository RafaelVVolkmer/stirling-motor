//! Time samples from the coupled engine. The renderer and plots share this state.
use crate::{History, cycle_meter::CycleMeter};
use std::{collections::VecDeque, rc::Rc};
#[path = "trial.rs"]
mod trial;
use stirling_engine::{Engine, Sample, State};
use trial::Preparation;
pub use trial::{Calibration, Command, Origin, Parameter, RecordedCommand};

/// Maximum number of observations retained by a running experiment.
pub const HISTORY_CAPACITY: usize = 3601;

#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub state: State,
    pub(crate) delta_energy: f64,
    pub(crate) interval_work: f64,
    pub(crate) cycle: CycleMeter,
    pub sample: Sample,
    pub rates: State,
    pub brake_coefficient: f64,
    pub brake_w: f64,
    pub inlet: f64,
    pub moles: f64,
    pub lit: bool,
    /// The operator applied a command at this instant in the recorded history.
    pub after_command: bool,
}
impl Reading {
    /// Boundary work of the most recently completed mechanical turn, in joules.
    pub fn last_lap_work(&self) -> Option<f64> {
        self.cycle.last.map(|lap| lap.work)
    }

    /// Liquid temperature in kelvin when the jacket contains water.
    pub fn water_temperature(&self) -> Option<f64> {
        self.sample.water_present.then_some(self.state.water)
    }

    /// Capture observables and derivatives from a single physical state.
    fn new(engine: &Engine, origin: &State, previous: Option<&Reading>) -> Self {
        let (sample, rates) = engine.sample_and_rates();
        let state = *engine.state();
        let mut reading = Self {
            state,
            delta_energy: state.energy - origin.energy,
            interval_work: state.work_j - origin.work_j,
            cycle: CycleMeter::default(),
            sample,
            rates,
            brake_coefficient: engine.brake_coefficient(),
            brake_w: engine.brake_power(),
            inlet: engine.inlet_fraction(),
            moles: engine.charge_mol(),
            lit: engine.is_lit(),
            after_command: false,
        };
        reading.cycle = previous.map_or_else(
            || CycleMeter::start(&reading),
            |last| last.cycle.observe(last, &reading),
        );
        reading
    }
}

#[derive(Clone, Debug)]
pub struct Experiment {
    origin: Rc<Engine>,
    preparation: Preparation,
    calibration: Rc<Calibration>,
    commands: Rc<Vec<RecordedCommand>>,
    engine: Engine,
    transient_tail: bool,
    pub revision: u64,
    steps_until_sample: u8,
    history: Rc<History>,
}
// A restored or newly prepared run may have the same elapsed time as another.
/// Issue a new thread-local history revision for render invalidation.
fn next_revision() -> u64 {
    thread_local! { static LAST: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }
    LAST.with(|last| {
        let value = last.get().wrapping_add(1);
        last.set(value);
        value
    })
}
impl Default for Experiment {
    /// Begin a cold run with its initial reading at time zero.
    fn default() -> Self {
        let mut run = Self::from_engine(Engine::default());
        run.preparation = Preparation::Cold;
        run
    }
}
impl Experiment {
    /// Initialize the sampling clock and anchor history at the supplied engine state.
    pub fn from_engine(engine: Engine) -> Self {
        let history = Rc::new(
            [Reading::new(&engine, engine.state(), None)]
                .into_iter()
                .collect(),
        );
        Self {
            origin: Rc::new(engine.clone()),
            preparation: Preparation::Checkpoint,
            calibration: Rc::new(Calibration::new(engine.parameters())),
            commands: Rc::default(),
            engine,
            transient_tail: false,
            history,
            revision: next_revision(),
            steps_until_sample: 20,
        }
    }
}
impl Experiment {
    /// Return the live state and its instantaneous observables.
    pub fn reading(&self) -> Reading {
        Reading::new(&self.engine, self.origin.state(), self.history.back())
    }
    /// Share the current snapshot of the bounded observation history.
    pub fn history(&self) -> Rc<VecDeque<Reading>> {
        self.history.contiguous().clone()
    }
    pub fn history_view(&self) -> Rc<History> {
        self.history.clone()
    }
    /// Return the current shaft angle in degrees.
    pub fn angle(&self) -> f64 {
        self.engine.state().angle.to_degrees()
    }
    /// Begin a run from the reproducible preheated engine state.
    pub fn prepared() -> Self {
        let mut run = Self::from_engine(crate::prepared_engine());
        run.preparation = Preparation::Preheated;
        run
    }
    /// Sample one step ahead on an independent clone for local trend estimation.
    pub fn following(&self) -> Reading {
        let mut probe = self.clone();
        probe.advance(stirling_engine::STEP);
        probe.reading()
    }
    /// Replace the current-time reading after an operator command.
    fn record(&mut self, command: Command) {
        Rc::make_mut(&mut self.commands).push(RecordedCommand {
            time_s: self.engine.state().elapsed,
            command,
        });
        self.transient_tail = false;
        self.revision = next_revision();
        let mut r = self.reading();
        r.after_command = true;
        Rc::make_mut(&mut self.history).push(r);
    }
    /// Apply one handle impulse and record the resulting state.
    pub fn kick(&mut self) {
        self.engine.kick();
        self.record(Command::Kick);
    }
    /// Set the ignition command and capture its immediate effects.
    pub fn light(&mut self, lit: bool) {
        self.engine.set_lit(lit);
        self.record(Command::Light(lit));
    }
    /// Fill or drain the cooling jacket and retain the action in the trial.
    pub fn water(&mut self, present: bool) {
        self.engine.set_water_present(present);
        self.record(Command::Water(present));
    }
    /// Read the load as a fraction of full brake.
    pub fn brake_fraction(&self) -> f64 {
        self.engine.brake_fraction()
    }
    /// Set the viscous brake and update the current reading.
    pub fn brake(&mut self, level: f64) {
        self.engine.set_load(level);
        self.record(Command::Brake(self.engine.brake_fraction()));
    }
    /// Set the inlet aperture and update the current reading.
    pub fn inlet(&mut self, level: f64) {
        self.engine.set_inlet(level);
        self.record(Command::Inlet(self.engine.inlet_fraction()));
    }
    /// Advance both the solver and its physical-time sampling clock.
    pub fn advance(&mut self, dt: f64) {
        self.advance_sampled(dt, |_, _, _| false);
    }
    /// Observe each accepted physical substep, including the sampling phase.
    pub fn advance_events(
        &mut self,
        dt: f64,
        mut observe: impl FnMut(&Engine, u8, &Rc<VecDeque<Reading>>) -> bool,
    ) -> bool {
        self.advance_sampled(dt, |e, phase, history| {
            observe(e, phase, history.contiguous())
        })
    }
    /// Supply an exact checkpoint on demand when an observer detects a crossing.
    pub fn advance_with_checkpoints(
        &mut self,
        dt: f64,
        mut observe: impl FnMut(&Engine, &dyn Fn() -> Checkpoint) -> bool,
    ) -> bool {
        let journal = (
            self.preparation,
            self.origin.clone(),
            self.calibration.clone(),
            self.commands.clone(),
        );
        self.advance_sampled(dt, |engine, phase, history| {
            observe(engine, &|| Checkpoint {
                journal: Some(journal.clone()),
                engine: engine.at_step_boundary(),
                history: history.clone(),
                until_sample: phase,
                transient: phase != 20,
            })
        })
    }
    fn advance_sampled(
        &mut self,
        dt: f64,
        mut observe: impl FnMut(&Engine, u8, &Rc<History>) -> bool,
    ) -> bool {
        let before = self.engine.state().elapsed;
        let stopped = self.engine.advance_until(dt, |engine| {
            if self.transient_tail {
                Rc::make_mut(&mut self.history).pop_back();
                self.transient_tail = false;
            }
            self.steps_until_sample -= 1;
            if self.steps_until_sample == 0 {
                let r = Reading::new(engine, self.origin.state(), self.history.back());
                Rc::make_mut(&mut self.history).push(r);
                self.steps_until_sample = 20;
            }
            observe(engine, self.steps_until_sample, &self.history)
        });
        if self.engine.state().elapsed != before {
            self.revision = next_revision();
            if self.steps_until_sample != 20 {
                let r = self.reading();
                Rc::make_mut(&mut self.history).push(r);
                self.transient_tail = true;
            }
        }
        stopped
    }
    /// Capture the solver, command settings, fractional step and sampled history.
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            journal: Some((
                self.preparation,
                self.origin.clone(),
                self.calibration.clone(),
                self.commands.clone(),
            )),
            engine: self.engine.clone(),
            history: self.history.clone(),
            until_sample: self.steps_until_sample,
            transient: self.transient_tail,
        }
    }
    /// Resume the saved sampling schedule and publish a fresh revision for observers.
    pub fn restore(&mut self, mark: &Checkpoint) {
        if let Some((preparation, origin, calibration, commands)) = &mark.journal {
            self.preparation = *preparation;
            self.origin = origin.clone();
            self.calibration = calibration.clone();
            self.commands = commands.clone();
        } else {
            Rc::make_mut(&mut self.commands).retain(|entry| entry.time_s < mark.time());
        }
        self.engine = mark.engine.clone();
        self.steps_until_sample = mark.until_sample;
        self.transient_tail = mark.transient;
        self.history = mark.history.clone();
        if self
            .history
            .back()
            .is_none_or(|r| r.state.elapsed != self.engine.state().elapsed)
        {
            let r = self.reading();
            Rc::make_mut(&mut self.history).push(r);
        }
        self.revision = next_revision();
    }
}
type Journal = (
    Preparation,
    Rc<Engine>,
    Rc<Calibration>,
    Rc<Vec<RecordedCommand>>,
);
#[derive(Clone, Debug)]
pub struct Checkpoint {
    journal: Option<Journal>,
    engine: Engine,
    history: Rc<History>,
    until_sample: u8,
    transient: bool,
}
impl Checkpoint {
    /// Capture an exact substep crossing with its pending sampling interval.
    pub fn at_event(engine: &Engine, until_sample: u8, history: &Rc<VecDeque<Reading>>) -> Self {
        Self {
            journal: None,
            engine: engine.at_step_boundary(),
            history: Rc::new(history.iter().copied().collect()),
            until_sample,
            transient: until_sample != 20,
        }
    }
    /// Return the physical time of the saved crossing in seconds.
    pub fn time(&self) -> f64 {
        self.engine.state().elapsed
    }
}
/// Emit observable names and SI units in catalog order.
pub fn csv_header() -> String {
    crate::quantities::ALL
        .iter()
        .map(|q| format!("{} [{}]", q.key, q.unit))
        .collect::<Vec<_>>()
        .join(",")
}
/// Serialize a reading in header order, leaving undefined quantities empty.
pub fn csv_row(r: &Reading) -> String {
    crate::quantities::ALL
        .iter()
        .map(|q| q.value(r).map(|v| v.to_string()).unwrap_or_default())
        .collect::<Vec<_>>()
        .join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::Model;
    #[test]
    fn an_operator_can_heat_pause_and_extinguish_the_same_experiment() {
        let mut run = Experiment::default();

        assert_eq!(run.reading().state.omega, 0.);
        let sealed = run.reading().moles;
        run.advance(0.25);
        let old_history = run.history();
        assert_eq!(old_history.len(), 31);
        run.inlet(0.);
        assert_eq!(run.reading().sample.flame_w, 0.);
        assert_eq!(run.reading().sample.flame_height, 0.);
        run.inlet(1.);
        run.light(true);
        run.kick();
        for _ in 0..31 {
            run.advance(1.);
        }
        let snapshot = run.reading();
        assert!(snapshot.state.wax < old_history[0].state.wax);
        assert!(snapshot.state.hot_wall > old_history[0].state.hot_wall);
        assert_eq!(snapshot.moles, sealed);
        let data = run.history();
        assert_eq!(data.len(), 3601);
        assert!(
            data.iter()
                .zip(data.iter().skip(1))
                .all(|(a, b)| b.state.elapsed > a.state.elapsed)
        );
        assert_eq!(old_history.len(), 31);
        assert_eq!(data.back().unwrap().state.elapsed, snapshot.state.elapsed);
    }
    #[test]
    fn drawn_strokes_have_the_same_scale_and_phase_as_the_physical_mechanism() {
        use stirling_engine::*;
        let reference = Model::default();
        let minimum = linkage(0.).membrane;
        let rope_min = linkage(1.5 * std::f64::consts::PI).rope_floor;
        for degree in 0..=360 {
            let a = (degree as f64).to_radians();
            let k = reference.kinematics(a);
            let l = linkage(a);
            assert!((k.membrane * 2. * CRANK - (l.membrane - minimum)).abs() < 1e-14);
            assert!((k.displacer * 2. * CENTRAL - (l.rope_floor - rope_min)).abs() < 1e-14);
            assert!(l.rope_floor > 0. && l.rope_floor + WOOL_HEIGHT < CHAMBER);
        }
    }
}
