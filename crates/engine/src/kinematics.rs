//! Exact linkage geometry, force transmission and swept gas volumes.
use crate::Sample;
use crate::parameters::{
    AREA, ATM, AXLE, AXLE_MASS, CENTRAL, CHAMBER, CRANK, DISC_MASS, G, GAP, MEMBRANE_AREA,
    MOVING_MASS, ROD, WOOL_HEIGHT, WOOL_RADIUS, WOOL_VOID,
};
use std::f64::consts::PI;
/// Crank, rod and nylon geometry at a given shaft orientation.
#[derive(Debug, Clone, Copy)]
pub struct Linkage {
    /// Lateral crank pin coordinates in metres.
    pub pin: [f64; 2],
    /// Central crank pin coordinates in metres.
    pub center: [f64; 2],
    /// Membrane cap elevation in metres.
    pub membrane: f64,
    /// First derivative of membrane height with respect to shaft angle in m/rad.
    pub dy: f64,
    /// Second derivative of membrane height with respect to shaft angle in m/rad².
    pub ddy: f64,
    /// Displacer underside height with the nylon taut and unstretched, in metres.
    pub rope_floor: f64,
    /// Derivative of taut displacer height in m/rad.
    pub rope_dy: f64,
}

/// Return linkage coordinates in metres and their angular derivatives at shaft angle `a` in radians.
pub fn linkage(a: f64) -> Linkage {
    let (s, c) = a.sin_cos();
    let pin = [CRANK * s, AXLE - CRANK * c];
    let center = [CENTRAL * c, AXLE + CENTRAL * s];
    let root = (ROD * ROD - pin[0].powi(2)).sqrt();
    let membrane = pin[1] - root;
    let dy = CRANK * s + CRANK.powi(2) * s * c / root;
    let ddy = CRANK * c
        + CRANK.powi(2) * (c * c - s * s) / root
        + CRANK.powi(4) * (s * c).powi(2) / root.powi(3);
    let gap = center[1] - membrane;
    let upper = center[0].hypot(gap);
    let upper_dy = (center[0] * (-CENTRAL * s) + gap * (CENTRAL * c - dy)) / upper;
    // AB is routed through the moving guide. rope_floor is the minimum height of
    // the underside of the wool when the nylon has its unstretched length.
    let rope_floor = membrane + upper - AXLE + CENTRAL + GAP;
    Linkage {
        pin,
        center,
        membrane,
        dy,
        ddy,
        rope_floor,
        rope_dy: dy + upper_dy,
    }
}

/// Parallel rigid rods share the vertical load at the membrane equally.
/// Forces transmitted by the lateral rods and the shaft support.
#[derive(Clone, Copy, Debug)]
pub struct Reactions {
    /// Axial force in each of the two lateral rods in newtons.
    pub rod_axial_n: f64,
    /// Vertical bearing reaction in newtons.
    pub bearing_vertical_n: f64,
    /// Vertical membrane acceleration in m/s².
    pub membrane_acceleration: f64,
}
/// Return the diaphragm restoring force in newtons at the supplied height in metres.
pub fn elastic_force(height: f64) -> f64 {
    let deflection = height - CHAMBER - CRANK;
    14. * deflection + 1.2e5 * deflection.powi(3)
}
impl Sample {
    /// Resolve lateral rod loads at the supplied shaft speed and acceleration.
    pub fn reactions(&self, omega: f64, alpha: f64) -> Reactions {
        let l = self.link;
        let acc = l.ddy * omega.powi(2) + l.dy * alpha;
        let dy = l.center[1] - l.membrane;
        let cos_upper = dy / dy.hypot(l.center[0]);
        let rope_on_guide = self.tension * (cos_upper - 1.);
        let rod_y = MOVING_MASS * (acc + G) - (self.pressure - ATM) * MEMBRANE_AREA
            + elastic_force(l.membrane)
            - rope_on_guide;
        let cos_rod = (l.pin[1] - l.membrane) / ROD;
        Reactions {
            rod_axial_n: rod_y / (2. * cos_rod),
            bearing_vertical_n: (DISC_MASS + AXLE_MASS) * G + rod_y + self.tension * cos_upper,
            membrane_acceleration: acc,
        }
    }
}
/// Calculate the positive hot and cold cell volumes in cubic metres.
pub(crate) fn volumes(l: &Linkage, wool: f64) -> (f64, f64) {
    // Gas in the porous plug and annular clearance is split between the cells.
    let solid = (1. - WOOL_VOID) * PI * WOOL_RADIUS.powi(2) * WOOL_HEIGHT;
    let hot = AREA * (wool + 0.5 * WOOL_HEIGHT) - 0.5 * solid;
    let total = AREA * CHAMBER + MEMBRANE_AREA * (l.membrane - CHAMBER) - solid;
    (hot, total - hot)
}
