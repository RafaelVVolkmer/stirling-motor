//! The presentation state, controls, accessibility, and part selection in Rust.
//!
//! `mount` creates the DOM, owns the experiment state and calls the
//! supplied renderer on animation frames or immediately after an interaction.

use serde::Deserialize;
use std::{collections::VecDeque, rc::Rc as Shared};
use stirling_experiment::{Experiment, History, Reading};

/// Start angles of the four ideal teaching sectors in the twelve-stop guide.
pub const IDEAL_PHASES: [(&str, f64); 4] = [
    ("phase.isothermal_expansion", 0.),
    ("phase.isochoric_cooling", 120.),
    ("phase.isothermal_compression", 210.),
    ("phase.isochoric_heating", 300.),
];

pub const DEFAULT_RUN_SPEED: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackMode {
    Paused,
    Running,
    Stepping,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InspectorView {
    #[default]
    Formulas,
    Angles,
}
impl InspectorView {
    /// Return the stable mode identifier used by the interface.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Formulas => "formulas",
            Self::Angles => "angles",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RenderRequest {
    pub cutaway: bool,
    pub history_revision: u64,
    pub history: Shared<History>,
    pub reading: Reading,
    pub angle_deg: f64,
    pub chapter: usize,
    pub selected: Option<String>,
    pub formula: Option<usize>,
    pub inspector_view: InspectorView,
    pub formula_expanded: bool,
    pub reference_phase: Option<usize>,
    pub compact: bool,
    pub panel_width: i32,
    pub elapsed_seconds: f64,
    pub mode: PlaybackMode,
    pub guided: bool,
}

impl RenderRequest {
    /// Equation group currently shown by the inspector.
    pub fn equation_group(&self) -> Option<&str> {
        match self.inspector_view {
            InspectorView::Angles => Some("angles"),
            InspectorView::Formulas => self.selected.as_deref(),
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
pub struct Chapter {
    pub id: String,
    pub phase: String,
    pub title: String,
    pub explanation: String,
    pub angle: f64,
    pub part: String,
    pub formula: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub title: String,
    pub chapters: Vec<Chapter>,
}

impl Manifest {
    /// Decode the guided stages shipped with the application.
    pub fn bundled() -> Result<Self, serde_json::Error> {
        serde_json::from_str(include_str!("../content/manifest.json"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Initial {
    Recording,
    Imported,
    Cold,
    Prepared,
}

#[derive(Clone, Debug)]
pub struct PlayerState {
    pub experiment: Experiment,
    pub manifest: Manifest,
    pub mode: PlaybackMode,
    pub guided: bool,
    pub speed: f64,
    pub selected: Option<String>,
    pub formula: Option<usize>,
    pub inspector_view: InspectorView,
    pub initial: Initial,
    pub missed_event: bool,
    chapter_selection: bool,
    stage: usize,
    imported: Option<Experiment>,
    recording: Shared<Vec<Experiment>>,
    marks: VecDeque<(usize, stirling_experiment::Checkpoint)>,
    target: Option<(usize, f64, f64)>,
}
impl PlayerState {
    /// Initialize playback and its first checkpoint for this lesson.
    pub fn new(manifest: Manifest) -> Self {
        let mut run = Experiment::prepared();
        run.kick(); // Explicitly part of the recorded initial condition.
        let mut recording = vec![run.clone()];
        for chapter in manifest.chapters.iter().skip(1) {
            let reached = run.advance_with_checkpoints(1., |engine, _| {
                engine.state().rotation >= chapter.angle.to_radians()
            });
            assert!(
                reached,
                "o registro padrão precisa alcançar a etapa {}",
                chapter.angle
            );
            recording.push(run.clone());
        }
        Self {
            experiment: recording[0].clone(),
            imported: None,
            recording: Shared::new(recording),
            manifest,
            mode: PlaybackMode::Paused,
            guided: true,
            initial: Initial::Recording,
            stage: 0,
            marks: VecDeque::new(),
            target: None,
            missed_event: false,
            speed: DEFAULT_RUN_SPEED,
            selected: None,
            formula: None,
            inspector_view: InspectorView::Formulas,
            chapter_selection: true,
        }
    }
    /// Read the shaft angle at the currently selected physical instant.
    pub fn angle(&self) -> f64 {
        self.experiment.angle()
    }
    /// Leave the guided card selection when the user chooses an inspector control.
    pub fn clear_chapter_selection(&mut self) {
        self.chapter_selection = false;
    }

    /// Return the index of the selected guided observation.
    pub fn chapter(&self) -> usize {
        self.stage
    }
    /// Capture the selected observation and history for both presentation adapters.
    pub fn request(&self) -> RenderRequest {
        let history = self.experiment.history_view();
        let reading = *history.back().expect("histórico inicial");
        RenderRequest {
            cutaway: true,
            angle_deg: reading.state.angle.to_degrees(),
            history_revision: self.experiment.revision,
            history,
            reading,
            chapter: self.stage,
            selected: self.selected.clone(),
            formula: self.formula,
            inspector_view: self.inspector_view,
            formula_expanded: false,
            reference_phase: None,
            compact: false,
            panel_width: 660,
            elapsed_seconds: reading.state.elapsed,
            mode: self.mode,
            guided: self.guided,
        }
    }
    /// Select a catalog entry and keep the previous physical highlight on the angles tab.
    pub fn select_equation(&mut self, group: &str, index: usize) -> Result<(), &'static str> {
        let catalog = crate::catalog::catalog();
        let angles = group == "angles";
        let part = if angles {
            &catalog.angle_relations
        } else {
            catalog.parts.get(group).ok_or("Unknown component")?
        };
        if index >= part.relations.len() {
            return Err("Equation index out of range");
        }
        self.clear_chapter_selection();
        if angles {
            self.inspector_view = InspectorView::Angles;
        } else {
            self.inspector_view = InspectorView::Formulas;
            self.selected = Some(group.to_owned());
        }
        self.formula = Some(index);
        Ok(())
    }
    /// Return the next reachable lesson index, if one remains.
    pub fn next_stop(&self) -> Option<usize> {
        if self.guided {
            (self.stage + 1 < self.recording.len()).then_some(self.stage + 1)
        } else {
            Some(
                self.manifest
                    .chapters
                    .iter()
                    .position(|c| c.angle > self.angle() + 1e-8)
                    .unwrap_or(self.recording.len() - 1),
            )
        }
    }
    /// Select the component and formula associated with this stage.
    fn reveal(&mut self) {
        if self.selected.is_none() || self.chapter_selection {
            let chapter = &self.manifest.chapters[self.stage];
            self.selected = Some(chapter.part.clone());
            self.formula = Some(chapter.formula);
            self.inspector_view = InspectorView::Formulas;
            self.chapter_selection = true;
        }
    }
    /// Discard future guided checkpoints when the current run changes.
    pub fn branch(&mut self) {
        if self.guided || self.marks.is_empty() {
            self.marks.clear();
            self.marks
                .push_back((self.stage, self.experiment.checkpoint()));
        }
        if self.mode == PlaybackMode::Stepping {
            self.mode = PlaybackMode::Paused;
            self.target = None;
        }
        self.guided = false;
        self.missed_event = false;
    }
    /// Pause or resume physical time from the selected experiment state.
    pub fn toggle_run(&mut self) {
        self.target = None;
        if self.mode == PlaybackMode::Paused {
            self.branch();
            self.mode = PlaybackMode::Running;
        } else {
            self.mode = PlaybackMode::Paused;
        }
    }
    /// Seek the next guided crossing or request integration toward it.
    pub fn next(&mut self) {
        if self.mode == PlaybackMode::Stepping {
            return;
        }
        if let Some(i) = self.next_stop() {
            let r = self.experiment.reading();
            let target = r.state.rotation
                + (self.manifest.chapters[i].angle.to_radians() - r.state.angle)
                    .rem_euclid(std::f64::consts::TAU);
            self.target = Some((i, target, r.state.elapsed + 3.));
            self.missed_event = false;
            self.mode = PlaybackMode::Stepping;
        }
    }
    /// Report whether a previous recorded observation is available.
    pub fn can_previous(&self) -> bool {
        if self.guided {
            self.experiment.reading().state.elapsed > 0.
        } else {
            let now = self.experiment.reading().state.elapsed;
            self.marks.iter().any(|(_, m)| m.time() < now)
        }
    }
    /// Restore the preceding recorded observation.
    pub fn previous(&mut self) {
        if self.guided {
            let _ = self.seek_chapter(self.stage.saturating_sub(1));
            return;
        }
        let now = self.experiment.reading().state.elapsed;
        if let Some(i) = self.marks.iter().rposition(|(_, m)| m.time() < now) {
            self.marks.truncate(i + 1);
            let (stage, mark) = self.marks.back().unwrap();
            self.experiment.restore(mark);
            self.stage = *stage;
            self.mode = PlaybackMode::Paused;
            self.target = None;
            self.missed_event = false;
            self.reveal();
        }
    }
    /// Install a validated trial as a paused, resettable experiment.
    pub fn import_experiment(&mut self, run: Experiment) {
        self.imported = Some(run);
        self.initial = Initial::Imported;
        self.reset();
    }
    /// Restore the lesson to its initial physical conditions.
    pub fn reset(&mut self) {
        self.experiment = match self.initial {
            Initial::Imported => self.imported.clone().unwrap_or_default(),
            Initial::Cold => Experiment::default(),
            Initial::Prepared => Experiment::prepared(),
            Initial::Recording => self.recording[0].clone(),
        };
        self.guided = self.initial == Initial::Recording;
        self.stage = 0;
        self.mode = PlaybackMode::Paused;
        self.target = None;
        self.marks.clear();
        if self.initial == Initial::Imported {
            let state = self.experiment.reading().state;
            let chapters = &self.manifest.chapters;
            self.stage = chapters
                .partition_point(|c| c.angle.to_radians() <= state.angle)
                .saturating_sub(1);
            if self.stage == 0 && state.rotation >= std::f64::consts::TAU {
                self.stage = chapters.len() - 1;
            }
            self.marks
                .push_back((self.stage, self.experiment.checkpoint()));
        }
        self.missed_event = false;
        self.selected = None;
        self.formula = None;
        self.chapter_selection = true;
        self.inspector_view = InspectorView::Formulas;
    }
    /// Select a recorded observation or begin seeking a future crossing.
    pub fn seek_chapter(&mut self, i: usize) -> bool {
        let Some(mark) = self.recording.get(i) else {
            return false;
        };
        self.experiment = mark.clone();
        self.stage = i;
        self.guided = true;
        self.mode = PlaybackMode::Paused;
        self.marks.clear();
        self.target = None;
        self.missed_event = false;
        self.reveal();
        true
    }
    /// Translate a progress-bar position into a guided observation.
    pub fn seek_progress(&mut self, value: f64) {
        let i = if value.is_finite() {
            value.round().clamp(0., (self.recording.len() - 1) as f64) as usize
        } else {
            0
        };
        self.seek_chapter(i);
    }
    /// Return the current location on the guided progress bar.
    pub fn progress_position(&self) -> f64 {
        self.stage as f64
    }
    /// Scale elapsed playback time and advance the selected physical run.
    pub fn advance(&mut self, seconds: f64) {
        if self.mode == PlaybackMode::Paused || !seconds.is_finite() || !self.speed.is_finite() {
            return;
        }
        let dt = seconds.clamp(0., 1.) * self.speed.clamp(0., 2.);
        self.advance_physical(dt.min(1.));
        if dt > 1. && self.mode != PlaybackMode::Paused {
            self.advance_physical(dt - 1.);
        }
    }

    /// Integrate toward a stage crossing and capture the solver at the event.
    fn advance_physical(&mut self, dt: f64) {
        let target = self.target;
        let chapters = &self.manifest.chapters;
        let mut prior = self.experiment.reading().state.angle;
        let mut stage = self.stage;
        let mut arrived = false;
        let mut timed_out = false;
        self.experiment
            .advance_with_checkpoints(dt, |engine, checkpoint| {
                let state = engine.state();
                let angle = state.angle;
                // Observational landmarks are forward crossings, including the seam at 2π.
                if state.omega > 0. {
                    let index = if angle < prior {
                        Some(chapters.len() - 1)
                    } else {
                        let next = if stage == chapters.len() - 1 {
                            1
                        } else {
                            stage + 1
                        };
                        let at = chapters[next].angle.to_radians();
                        (prior < at && angle >= at).then_some(next)
                    };
                    if let Some(i) = index {
                        stage = i;
                        if !self.guided {
                            self.marks.push_back((i, checkpoint()));
                            while self.marks.len() > 13 {
                                self.marks.pop_front();
                            }
                        }
                    }
                }
                prior = angle;
                if let Some((_, rotation, deadline)) = target {
                    arrived = state.rotation >= rotation - 1e-12;
                    timed_out = !arrived && state.elapsed >= deadline;
                }
                arrived || timed_out
            });
        self.stage = stage;
        if arrived {
            self.stage = target.unwrap().0;
            self.reveal();
        }
        if arrived || timed_out {
            self.mode = PlaybackMode::Paused;
            self.target = None;
            self.missed_event = timed_out;
        }
    }
}

#[test]
fn every_equation_round_trips_while_angles_retain_the_last_highlight() {
    let mut player = PlayerState::new(Manifest::bundled().unwrap());
    let catalog = crate::catalog::catalog();
    for (group, part) in catalog
        .parts
        .iter()
        .map(|(k, p)| (k.as_str(), p))
        .chain(std::iter::once(("angles", &catalog.angle_relations)))
    {
        if group == "angles" {
            player.select_equation("gas", 0).unwrap();
        }
        for index in 0..part.relations.len() {
            player.select_equation(group, index).unwrap();
            let r = player.request();
            assert_eq!(r.equation_group(), Some(group));
            assert_eq!(r.formula, Some(index));
            if group == "angles" {
                assert_eq!(r.selected.as_deref(), Some("gas"));
            }
        }
        assert!(player.select_equation(group, part.relations.len()).is_err());
    }
}
