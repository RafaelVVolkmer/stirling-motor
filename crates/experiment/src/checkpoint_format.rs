//! The checkpoint representation shared by the trial file and the nominal warm start.
use serde::{Deserialize, Serialize};
use stirling_engine::{EngineCheckpoint, State, Transfers};

// Trials recorded before the jacket was removable always contain water.
pub(crate) fn filled_jacket() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "Transfers")]
struct TransferFields {
    handle: f64,
    ignition: f64,
    bearing: f64,
    nylon: f64,
    contact: f64,
    drag: f64,
    rejected: f64,
}
#[derive(Serialize, Deserialize)]
#[serde(remote = "State")]
pub(crate) struct Coordinates {
    #[serde(with = "TransferFields")]
    transfers: Transfers,
    angle: f64,
    omega: f64,
    wool: f64,
    wool_v: f64,
    energy: f64,
    work_j: f64,
    indicated_j: f64,
    brake_j: f64,
    fuel_j: f64,
    rotation: f64,
    hot_moles: f64,
    wick: f64,
    plume: f64,
    stand: f64,
    hot_wall: f64,
    cold_wall: f64,
    water: f64,
    matrix: f64,
    matrix_cold: f64,
    wax: f64,
    elapsed: f64,
}
#[derive(Serialize, Deserialize)]
#[serde(remote = "EngineCheckpoint")]
pub(crate) struct Solver {
    #[serde(with = "Coordinates")]
    state: State,
    moles: f64,
    lit: bool,
    #[serde(default = "filled_jacket")]
    water_present: bool,
    inlet: f64,
    load: f64,
    remainder: f64,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct SavedEngine(#[serde(with = "Solver")] pub(crate) EngineCheckpoint);
