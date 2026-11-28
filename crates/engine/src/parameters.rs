//! SI geometry, material properties, heat transfer and integration limits.
use std::f64::consts::{PI, TAU};
/// Ambient temperature in kelvin.
pub const AMBIENT: f64 = 295.15;
/// External atmospheric pressure in pascals.
pub const ATM: f64 = 101_325.;
/// Universal gas constant in J/(mol·K).
pub const R: f64 = 8.314_462_618;
/// Dimensionless ratio of molar constant-volume heat capacity to the gas constant.
pub const CV_R: f64 = 2.5;
pub(crate) const CP_R: f64 = CV_R + 1.;
/// Gravitational acceleration in m/s².
pub const G: f64 = 9.80665;
// Orthographic calibration from the CD outer track /23/14. The disc is
// vertical in the yz plane, drawn with vertical projection norm 0.99391.
/// Outer flywheel disc radius in metres.
pub const DISC: f64 = 0.060;
/// Metres per unit in the projected drawing plane.
pub const METRES_PER_PROJECTED_UNIT: f64 = 2. * DISC * 0.99391 / 2.79826;
/// Metres per vertical drawing unit after correcting for camera tilt.
pub const METRES_PER_VERTICAL_UNIT: f64 = METRES_PER_PROJECTED_UNIT / 0.97814760;
/// Metres per world-coordinate unit in the imported scene.
pub const METRES_PER_WORLD_UNIT: f64 = 1.25 * METRES_PER_PROJECTED_UNIT;
/// Inside radius of the working chamber in metres.
pub const BORE: f64 = 0.644 * METRES_PER_PROJECTED_UNIT - WALL;
/// Aluminium chamber wall thickness in metres.
pub const WALL: f64 = 0.00012;
/// Axial chamber height in metres.
pub const CHAMBER: f64 = (0.615 + 1.586) * METRES_PER_VERTICAL_UNIT;
/// Lateral crank radius in metres.
pub const CRANK: f64 = 0.15 * METRES_PER_WORLD_UNIT;
/// Central displacer crank radius in metres.
pub const CENTRAL: f64 = 0.325 * METRES_PER_WORLD_UNIT;
/// Lateral connecting rod length in metres.
pub const ROD: f64 = 8. * CRANK;
/// Shaft centre height above the chamber floor in metres.
pub const AXLE: f64 = CHAMBER + ROD + CRANK;
/// Axial length of the steel-wool displacer in metres.
pub const WOOL_HEIGHT: f64 = 0.8033333333333333 * METRES_PER_WORLD_UNIT;
/// Nominal displacer radius in metres.
pub const WOOL_RADIUS: f64 = 0.405 * METRES_PER_WORLD_UNIT;
// Nominal low-carbon steel substrate for the food tins and steel fibres.
pub(crate) const STEEL_DENSITY: f64 = 7850.;
pub(crate) const STEEL_CP: f64 = 490.;
pub(crate) const TIN_WALL: f64 = 0.00022; // estimated sheet thickness, m
/// Displacer mass in kilograms.
pub const WOOL_MASS: f64 = 0.0035;
pub(crate) const GAP: f64 = (1.586 - 0.18) * METRES_PER_VERTICAL_UNIT
    - 0.2166666666666667 * METRES_PER_WORLD_UNIT
    - WOOL_HEIGHT;
/// Inner flywheel disc radius in metres.
pub const HUB: f64 = 0.0075;
/// Flywheel disc mass in kilograms.
pub const DISC_MASS: f64 = 0.016;
pub(crate) const AXLE_MASS: f64 = 0.006;
/// Rotating inertia about the shaft in kg·m².
pub const INERTIA: f64 = DISC_MASS * (DISC * DISC + HUB * HUB) * 0.5 + 1.6e-6;
/// Translating mass carried by the membrane linkage in kilograms.
pub const MOVING_MASS: f64 = 0.003;
/// Cross-sectional area of the chamber in m².
pub const AREA: f64 = PI * BORE * BORE;
// Rolling-diaphragm approximation: the slack balloon transmits the central
// cap stroke over its projected footprint. Its effective radius is estimated
// from the cap in the original assembly and has not been measured.
/// Effective membrane cap radius in metres.
pub const CAP_RADIUS: f64 = 0.245 * METRES_PER_PROJECTED_UNIT;
/// Effective moving membrane area in m².
pub const MEMBRANE_AREA: f64 = PI * CAP_RADIUS * CAP_RADIUS;
/// Estimated gas-to-wall heat transfer coefficient in W/(m²·K).
pub const GAS_FILM_COEFFICIENT: f64 = 100.; // W/(m² K), effective, uncalibrated
pub(crate) const BEARING_VISCOUS: f64 = 4e-6; // N m s/rad
pub(crate) const BEARING_DRY: f64 = 6e-5; // N m
/// Hot-side area exchanging heat with the gas in m².
pub const HOT_SKIN: f64 = AREA + TAU * BORE * CHAMBER * 0.5;
/// Cold-side area exchanging heat with the gas in m².
pub const COLD_SKIN: f64 = TAU * BORE * CHAMBER * 0.5;
pub(crate) const AL_VOLUME_HEAT: f64 = 2700. * 900.;
/// Hot wall heat capacity in J/K.
pub const CAP_HOT: f64 = HOT_SKIN * WALL * AL_VOLUME_HEAT;
/// Cold wall heat capacity in J/K.
pub const CAP_COLD: f64 = COLD_SKIN * WALL * AL_VOLUME_HEAT;
pub(crate) const JACKET_RADIUS: f64 = 1.05 * METRES_PER_PROJECTED_UNIT;
pub(crate) const WATER_DEPTH: f64 = 0.53 * METRES_PER_VERTICAL_UNIT;
/// Water heat capacity in J/K.
pub const WATER_CAPACITY: f64 = PI
    * (JACKET_RADIUS * JACKET_RADIUS - (BORE + WALL) * (BORE + WALL))
    * WATER_DEPTH
    * 998.
    * 4180.;
/// Combined heat capacity of both regenerator halves in J/K.
pub const MATRIX_CAPACITY: f64 = WOOL_MASS * STEEL_CP;
// The immersed steel jacket and water share a temperature in this lumped model.
pub(crate) const JACKET_SKIN: f64 = TAU * JACKET_RADIUS * WATER_DEPTH
    + PI * (JACKET_RADIUS * JACKET_RADIUS - (BORE + WALL) * (BORE + WALL));
/// Heat capacity of the empty steel jacket in J/K.
pub const JACKET_CAPACITY: f64 = JACKET_SKIN * TIN_WALL * STEEL_DENSITY * STEEL_CP;
/// Combined water and jacket heat capacity in J/K.
pub const BATH_CAPACITY: f64 = WATER_CAPACITY + JACKET_CAPACITY;
/// Heat capacity of the jacket and its current contents in J/K.
pub fn bath_capacity(water_present: bool) -> f64 {
    if water_present {
        BATH_CAPACITY
    } else {
        JACKET_CAPACITY
    }
}
/// Return the outer radius of the water jacket in metres.
pub fn jacket_radius() -> f64 {
    JACKET_RADIUS
}
/// Support can radius in metres.
pub const STAND_RADIUS: f64 = 1.187 * METRES_PER_PROJECTED_UNIT;
/// Number of ventilation holes in each bank.
pub const VENTS: usize = 12;
/// Radius of each vent in metres.
pub const VENT_RADIUS: f64 = 0.003;
pub(crate) const STAND_SKIN: f64 = TAU * STAND_RADIUS * (2.623 * METRES_PER_VERTICAL_UNIT)
    - 2. * VENTS as f64 * PI * VENT_RADIUS * VENT_RADIUS;
/// Steel support heat capacity in J/K.
pub const STAND_CAPACITY: f64 = STAND_SKIN * TIN_WALL * STEEL_DENSITY * STEEL_CP;
/// Candle radius in metres.
pub const CANDLE_RADIUS: f64 = 0.0105;
/// Initial wax mass in kilograms.
pub const WAX_INITIAL: f64 =
    PI * CANDLE_RADIUS * CANDLE_RADIUS * WAX_DENSITY * 0.50 * METRES_PER_VERTICAL_UNIT;
/// Candle foot elevation relative to the chamber floor in metres.
pub const CANDLE_FOOT: f64 = -(2.6363 - 1.586) * METRES_PER_VERTICAL_UNIT;
/// Wax density in kg/m³.
pub const WAX_DENSITY: f64 = 890.;
pub(crate) const BURN: f64 = 0.000105 / 60.; // kg/s, Hamins et al., 21 mm candle
/// Lower heating value of the wax in J/kg.
pub const PCI: f64 = 43.3e6;
pub(crate) const WICK_CAP: f64 = 0.045; // J/K, effective wick + superficial wax
pub(crate) const IGNITED_WICK: f64 = 520.;
pub(crate) const PLUME_CAP: f64 = 1.19 * PI * STAND_RADIUS * STAND_RADIUS * (-CANDLE_FOOT) * 1005.;
pub(crate) const WICK_FRACTION: f64 = 0.032;
pub(crate) const RADIANT_FRACTION: f64 = 0.17;
pub(crate) const FUEL_ENTHALPY: f64 = 5.5e5; // sensible heating, fusion and evaporation per kg
/// Production integration interval in seconds.
pub const STEP: f64 = 1. / 2400.;
/// Effective axial nylon stiffness in N/m.
pub const NYLON_K: f64 = 1400.; // axial stiffness EA/L
/// Axial damping of the taut nylon in N·s/m.
pub const NYLON_DAMPING: f64 = 0.15;
