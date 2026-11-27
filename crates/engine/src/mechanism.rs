//! Shaft torque and independent displacer dynamics.
use crate::parameters::{
    BEARING_DRY, BEARING_VISCOUS, CHAMBER, G, INERTIA, MOVING_MASS, STEP, WOOL_HEIGHT, WOOL_MASS,
};
use crate::{Sample, State, elastic_force};
/// Return shaft and displacer accelerations after bearing drag and contact forces.
pub(super) fn accelerations(s: &State, a: &Sample, load: f64) -> (f64, f64) {
    let l = a.link;
    let elastic = elastic_force(l.membrane);
    let inertia = INERTIA + MOVING_MASS * l.dy.powi(2);
    let drive = a.torque
        - a.tension * l.rope_dy
        - (elastic + MOVING_MASS * G) * l.dy
        - MOVING_MASS * l.dy * l.ddy * s.omega.powi(2)
        - (BEARING_VISCOUS + load) * s.omega;
    let bearing = BEARING_DRY;
    // Static friction balances the drive at rest. Limit the impulse to the
    // momentum available over a step as a moving bearing comes to rest.
    let friction = (drive + inertia * s.omega / STEP).clamp(-bearing, bearing);
    let net = drive - friction;
    let upper_stop = CHAMBER - WOOL_HEIGHT;
    let contact = if s.wool < 0. {
        (-4000. * s.wool - 1.5 * s.wool_v).max(0.)
    } else if s.wool > upper_stop {
        (-4000. * (s.wool - upper_stop) - 1.5 * s.wool_v).min(0.)
    } else {
        0.
    };
    (
        net / inertia,
        (a.tension + contact - 0.022 * s.wool_v) / WOOL_MASS - G,
    )
}
