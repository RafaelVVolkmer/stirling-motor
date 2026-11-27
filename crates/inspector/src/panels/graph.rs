//! Number formatting and angular functions used in the physical inspector.
pub(super) fn number(v: f64) -> String {
    let v = if v.abs() < 1e-12 { 0. } else { v };
    if v != 0. && v.abs() < 1e-4 {
        return super::decimal(format!("{v:.3e}"));
    }
    let precision = if v != 0. && v.abs() < 0.01 { 6 } else { 3 };
    let mut s = format!("{v:.precision$}");
    while s.contains('.') && s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    super::decimal(s)
}
pub(super) fn trig_value(function: &str, angle: f64) -> Option<f64> {
    let t = angle.to_radians();
    let (s, c) = t.sin_cos();
    let value = match function {
        "sin" => s,
        "cos" => c,
        "tan" if c.abs() > 1e-10 => s / c,
        "cot" if s.abs() > 1e-10 => c / s,
        "sec" if c.abs() > 1e-10 => 1. / c,
        "csc" if s.abs() > 1e-10 => 1. / s,
        "identity" => s * s + c * c,
        "angle" => t,
        "torque" => -s,
        _ => return None,
    };
    value.is_finite().then_some(value)
}
