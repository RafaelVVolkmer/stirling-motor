//! Shaft torque and independent displacer dynamics.
use crate::parameters::{CHAMBER, G, WOOL_HEIGHT};
use crate::{Sample, State};
/// Return shaft and displacer accelerations after bearing drag and contact forces.
pub(super) fn accelerations(s: &State, a: &Sample, load: f64, slip: f64) -> (f64, f64) {
    let l = a.link;
    let elastic = a.parameters.elastic_force(l.membrane);
    let inertia = a.parameters.inertia + a.parameters.moving_mass * l.dy.powi(2);
    let drive = a.torque
        - a.tension * l.rope_dy
        - (elastic + a.parameters.moving_mass * G) * l.dy
        - a.parameters.moving_mass * l.dy * l.ddy * s.omega.powi(2)
        - (a.parameters.bearing_viscous + load) * s.omega;
    let bearing = a.parameters.bearing_dry;
    let friction = if slip == 0. {
        drive.clamp(-bearing, bearing)
    } else {
        bearing.copysign(slip)
    };
    let net = drive - friction;
    let (_, contact) = contact(s);
    (
        net / inertia,
        (a.tension + contact - 0.022 * s.wool_v) / a.parameters.wool_mass - G,
    )
}

pub(super) fn contact(s: &State) -> (f64, f64) {
    let upper_stop = CHAMBER - WOOL_HEIGHT;
    if s.wool < 0. {
        (s.wool, (-4000. * s.wool - 1.5 * s.wool_v).max(0.))
    } else if s.wool > upper_stop {
        let x = s.wool - upper_stop;
        (x, (-4000. * x - 1.5 * s.wool_v).min(0.))
    } else {
        (0., 0.)
    }
}
