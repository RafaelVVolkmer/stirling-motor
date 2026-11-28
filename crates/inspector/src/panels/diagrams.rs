//! Geometry diagrams retain the model's phases and distinguish force references.
use super::graph::{number, trig_value};
use super::*;
fn arrow(out: &mut String, a: (f64, f64), b: (f64, f64), color: &str, width: f64) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = dx.hypot(dy);
    let (u, v) = if len < 1e-6 {
        (1., 0.)
    } else {
        (dx / len, dy / len)
    };
    write!(
        out,
        "<g display='{}'>",
        if len < 1e-6 { "none" } else { "inline" }
    )
    .unwrap();
    let size = 9.;
    line(out, a, b, color, width, 1.);
    write!(out,"<path d='M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}' fill='none' stroke='{color}' stroke-width='{width:.2}'/>",b.0-size*u+4.*v,b.1-size*v-4.*u,b.0,b.1,b.0-size*u-4.*v,b.1-size*v+4.*u).unwrap();
    out.push_str("</g>");
}
pub(super) fn wheels(out: &mut String, req: &RenderRequest, top: f64) -> f64 {
    let angle = req.angle_deg;
    let compact = req.compact;
    let h = if compact { 438. } else { 400. };
    text(
        out,
        24.,
        top + 25.,
        if compact { 24. } else { 18. },
        TEXT,
        tr("diagram.cranks"),
        true,
    );
    let phases = [angle, angle + 90., angle];
    for (i, phi) in phases.iter().enumerate() {
        let cx = 110. + i as f64 * 220.;
        let cy = top + 132.;
        let r = 69.;
        let t = phi.to_radians();
        let (s, c) = t.sin_cos();
        let color = if i == 1 { ORANGE } else { BLUE };
        write!(
            out,
            "<g data-crank-wheel='{}' data-phase='{phi:.6}'>",
            i + 1
        )
        .unwrap();
        circle(out, cx, cy, r, "none", BORDER, 1.5);
        write!(out,"<path d='M{} {} H{} M{} {} V{}' stroke='{BORDER}' stroke-dasharray='4 5' fill='none'/>",cx-r-10.,cy,cx+r+10.,cx,cy-r-10.,cy+r+10.).unwrap();
        let (px, py) = (cx + r * c, cy - r * s);
        line(out, (cx, cy), (px, py), color, 5., 1.);
        line(out, (cx, cy), (px, cy), RED, 2., 1.);
        line(out, (px, cy), (px, py), TEAL, 2., 1.);
        let tangent = trig_value("tan", *phi);
        let value = tangent.unwrap_or(0.);
        let y = cy - r * value.clamp(-1., 1.);
        write!(
            out,
            "<g display='{}'>",
            if tangent.is_some() { "inline" } else { "none" }
        )
        .unwrap();
        line(out, (cx + r, cy), (cx + r, y), YELLOW, 2., 1.);
        write!(
            out,
            "<g display='{}'>",
            if value.abs() > 1. { "inline" } else { "none" }
        )
        .unwrap();
        arrow(
            out,
            (cx + r, y + if value > 0. { 10. } else { -10. }),
            (cx + r, y),
            YELLOW,
            1.5,
        );
        out.push_str("</g></g>");
        let a = t.rem_euclid(TAU);
        let ar = r * 0.35;
        {
            write!(
                out,
                "<path d='M{} {} A{ar} {ar} 0 {} 0 {} {}' stroke='{color}' fill='none'/>",
                cx + ar,
                cy,
                if a > std::f64::consts::PI { 1 } else { 0 },
                cx + ar * a.cos(),
                cy - ar * a.sin()
            )
            .unwrap();
        }
        circle(out, cx, cy, 4., TEXT, "none", 0.);
        circle(out, px, py, 5., color, TEXT, 0.7);
        centered(
            out,
            cx,
            top + 226.,
            if compact { 23. } else { 18. },
            TEXT,
            &message("diagram.crank", &[&(i + 1).to_string()]),
        );
        centered(
            out,
            cx,
            top + 252.,
            if compact { 22. } else { 18. },
            color,
            &format!("φ{} = {}°", i + 1, number(*phi)),
        );
        for (j, (name, f, color)) in [
            ("sen", "sin", TEAL),
            ("cos", "cos", RED),
            ("tan", "tan", YELLOW),
        ]
        .iter()
        .enumerate()
        {
            let value = trig_value(f, *phi)
                .map(number)
                .unwrap_or_else(|| tr("diagram.undefined").into());
            centered(
                out,
                cx,
                top + 280. + j as f64 * 24.,
                if compact { 23. } else { 15. },
                color,
                &format!("{name} = {value}"),
            );
        }
        out.push_str("</g>");
    }
    let caption = tr("diagram.axes");
    if compact {
        write!(out, "<foreignObject x='24' y='{}' width='612' height='65' font-size='{}'><div xmlns='http://www.w3.org/1999/xhtml' class='wheel-caption' tabindex='0'>{}</div></foreignObject>", top + 341., reader_font(req), esc(caption)).unwrap();
        text(out, 24., top + 416., 23., MUTED, tr("diagram.phase"), false);
    } else {
        text(out, 24., top + 365., 13., MUTED, caption, false);
    }
    h
}
pub(super) fn torque(out: &mut String, tau: f64, angle: f64, top: f64, compact: bool) -> f64 {
    let height = if compact { 518. } else { 380. };
    text(
        out,
        24.,
        top + 28.,
        if compact { 24. } else { 18. },
        TEXT,
        tr("diagram.force"),
        true,
    );
    let (cx, cy, r) = (165., top + 176., 90.);
    let t = angle.to_radians();
    let (s, c) = t.sin_cos();
    let (px, py) = (cx + r * c, cy - r * s);
    write!(out,"<g data-torque-diagram='indicated'><path d='M{} {} H{} M{} {} V{}' stroke='{BORDER}' stroke-dasharray='5 6' fill='none'/>" ,cx-r-20.,cy,cx+r+20.,cx,cy-r-20.,cy+r+20.).unwrap();
    circle(out, cx, cy, r, "none", BORDER, 1.5);
    line(out, (cx, cy), (px, py), BLUE, 6., 1.);
    circle(out, cx, cy, 6., TEXT, "none", 0.);
    circle(out, px, py, 5., BLUE, "none", 0.);
    text(
        out,
        cx - 18.,
        cy + 26.,
        if compact { 23. } else { 16. },
        MUTED,
        tr("diagram.shaft"),
        false,
    );
    text(
        out,
        (cx + px) / 2. - 14.,
        (cy + py) / 2. - 12.,
        if compact { 24. } else { 20. },
        BLUE,
        "r",
        true,
    );
    {
        let sign = tau.signum();
        let dx = -s * sign;
        let dy = -c * sign;
        let scale = if tau.abs() > 1e-10 { 85. } else { 0. };
        arrow(out, (px, py), (px + scale * dx, py + scale * dy), TEAL, 3.);
        text(
            out,
            390.,
            top + 110.,
            if compact { 25. } else { 18. },
            TEAL,
            "Ft = τg/r",
            true,
        );
        text(
            out,
            390.,
            top + 144.,
            if compact { 24. } else { 16. },
            TEXT,
            &format!("τg = {} N·m", number(tau)),
            false,
        );
        text(
            out,
            if compact { 24. } else { 390. },
            top + if compact { 356. } else { 176. },
            if compact { 23. } else { 15. },
            MUTED,
            tr("diagram.tangential"),
            false,
        );
    }
    {
        write!(
            out,
            "<g display='{}'>",
            if tau.abs() > 1e-10 { "inline" } else { "none" }
        )
        .unwrap();
        let (start, end, sweep) = if tau > 0. {
            (220_f64, 320_f64, 0)
        } else {
            (320_f64, 220_f64, 1)
        };
        let ar = 119.;
        let point = |a: f64| {
            (
                cx + ar * a.to_radians().cos(),
                cy - ar * a.to_radians().sin(),
            )
        };
        let a = point(start);
        let b = point(end);
        write!(out,"<path d='M{} {} A{ar} {ar} 0 0 {sweep} {} {}' fill='none' stroke='{PURPLE}' stroke-width='3'/>",a.0,a.1,b.0,b.1).unwrap();
        let previous = point(end - if tau > 0. { 1. } else { -1. });
        arrow(out, previous, b, PURPLE, 3.);
        out.push_str("</g>");
    }
    text(out, 155., cy + 145., 21., PURPLE, "τ", true);
    text(
        out,
        if compact { 24. } else { 390. },
        top + if compact { 392. } else { 211. },
        if compact { 23. } else { 15. },
        MUTED,
        if tau > 1e-10 {
            tr("diagram.counterclockwise")
        } else if tau < -1e-10 {
            tr("diagram.clockwise")
        } else {
            tr("diagram.zero")
        },
        false,
    );
    let caption = tr("diagram.vector");
    for (i, row) in wrap(caption, if compact { 46 } else { 84 })
        .iter()
        .enumerate()
    {
        text(
            out,
            24.,
            top + height - if compact { 69. } else { 34. }
                + i as f64 * if compact { 30. } else { 18. },
            if compact { 23. } else { 13. },
            MUTED,
            row,
            false,
        );
    }
    out.push_str("</g>");
    height
}
