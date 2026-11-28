//! Chronological traces. Values on either side of a singularity form separate segments.
use super::*;
use stirling_experiment::History;
use stirling_experiment::{Reading, quantities::Quantity};
// Keep the last complete lap and the current trace in view. A reversal at the
// zero mark must not accidentally discard the preceding pressure–volume path.
fn pv_window(data: &History) -> (usize, Option<f64>) {
    use std::f64::consts::{PI, TAU};
    let mut latest = None;
    for i in (1..data.len()).rev() {
        let a = &data[i - 1];
        let b = &data[i];
        let delta = b.state.angle - a.state.angle;
        if delta.abs() <= PI {
            continue;
        }
        let forward = delta < 0.;
        let span = if forward { delta + TAU } else { delta - TAU };
        let offset = if forward {
            TAU - a.state.angle
        } else {
            -a.state.angle
        };
        if span == 0. {
            continue;
        }
        let t = offset / span;
        // Interpolate accumulated work at the same shaft orientation on each
        // lap. Endpoint slopes are the boundary-work identity dW/dθ = p dV/dθ.
        let slope = |r: &Reading| {
            r.sample.pressure * r.sample.parameters.membrane_area() * r.sample.link.dy
        };
        let work = a.state.work_j
            + t * t * (3. - 2. * t) * (b.state.work_j - a.state.work_j)
            + span * t * (1. - t) * ((1. - t) * slope(a) - t * slope(b));
        if let Some((direction, end)) = latest {
            if direction == forward {
                return (i - 1, Some(end - work));
            }
            return (0, None);
        }
        latest = Some((forward, work));
    }
    if let (Some((true, work)), Some(first)) = (latest, data.front())
        && first.state.angle == 0.
        && first.state.rotation == 0.
    {
        return (0, Some(work - first.state.work_j));
    }
    (0, None)
}
#[derive(Clone, Copy)]
struct Scale {
    min: f64,
    max: f64,
}

impl Scale {
    fn from_values(values: impl Iterator<Item = f64>, padding: f64) -> Self {
        let (mut min, mut max) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
        if !min.is_finite() {
            (min, max) = (0., 1.);
        }
        let delta = if max == min {
            (min.abs() * 0.001).max(0.001)
        } else {
            padding * (max - min)
        };
        Self {
            min: min - delta,
            max: max + delta,
        }
    }

    fn fraction(self, value: f64) -> f64 {
        (value - self.min) / (self.max - self.min)
    }
}

struct Plot {
    bounds: BoxArea,
    x: Scale,
    y: Scale,
}

impl Plot {
    fn position(&self, x: f64, y: f64) -> (f64, f64) {
        let b = self.bounds;
        (
            b.x + b.w * self.x.fraction(x),
            b.y + b.h * (1. - self.y.fraction(y)),
        )
    }

    fn axes(&self, out: &mut String, size: f64, name: &str) {
        let b = self.bounds;
        for (value, y) in [
            (self.y.max, b.y),
            ((self.y.min + self.y.max) / 2., b.y + b.h / 2.),
            (self.y.min, b.y + b.h),
        ] {
            line(out, (b.x, y), (b.x + b.w, y), BORDER, 1., 1.);
            tick(out, b.x - 7., y + size * 0.3, size, "end", value);
        }
        let baseline = b.y + b.h + size + 5.;
        tick(out, b.x, baseline, size, "start", self.x.min);
        tick(
            out,
            b.x + b.w / 2.,
            baseline,
            size,
            "middle",
            (self.x.max + self.x.min) / 2.,
        );
        tick(out, b.x + b.w, baseline, size, "end", self.x.max);
        centered(out, b.x + b.w / 2., baseline + size + 3., size, MUTED, name);
    }
}

fn tick(out: &mut String, x: f64, y: f64, size: f64, anchor: &str, v: f64) {
    // Keep tick labels short on paired plots. The readout keeps its own precision.
    let label = if v.abs() < 1e-12 {
        "0".to_owned()
    } else if v.abs() >= 10000. || v.abs() < 0.01 {
        format!("{v:.0e}")
    } else {
        let decimals = (3. - v.abs().log10().floor()).clamp(0., 4.) as usize;
        let fixed = format!("{v:.decimals$}");
        if decimals == 0 {
            fixed
        } else {
            fixed
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        }
    };
    write!(out, "<text x='{x:.2}' y='{y:.2}' font-size='{size}' fill='{MUTED}' text-anchor='{anchor}'>{}</text>",decimal(label)).unwrap();
}

mod cycle;
mod time;

fn readings(out: &mut String, top: f64, req: &RenderRequest, size: f64) -> f64 {
    let r = &req.reading;
    let items = [
        ("chart.speed", r.state.omega, "rad/s"),
        ("chart.pressure", r.sample.pressure / 1000., "kPa"),
        (
            "chart.volume_value",
            (r.sample.vc + r.sample.vh) * 1e6,
            "cm³",
        ),
    ];
    let value_size = if req.compact {
        (size * 1.85).min(43.)
    } else {
        38.
    };
    let baseline = top + size + value_size + 10.;
    let end = baseline + size + 14.;
    out.push_str("<g data-readings='live'>");
    for (i, (label, value, unit)) in items.iter().enumerate() {
        let start = 20. + i as f64 * 620. / 3.;
        if i > 0 {
            line(out, (start, top), (start, end), BORDER, 1., 1.);
        }
        text(out, start + 10., top + size, size, MUTED, tr(label), false);
        let number = decimal(format!("{value:.2}"));
        math_fit_value(out, start + 10., baseline, value_size, &number);
        text(out, start + 10., end - 2., size, MUTED, unit, false);
    }
    out.push_str("</g>");
    end + 20.
}

fn math_fit_value(out: &mut String, x: f64, y: f64, size: f64, value: &str) {
    let fitted = size.min(185. / (value.chars().count() as f64 * 0.62));
    text(out, x, y, fitted, TEXT, value, true);
}

pub(super) fn draw(out: &mut String, top: f64, req: &RenderRequest, result: &Quantity) -> f64 {
    let angular_displacement = result.key == "rotation";
    let q = if angular_displacement {
        stirling_experiment::quantities::get("omega").unwrap()
    } else {
        result
    };
    let data = &req.history;
    let r = &req.reading;
    let size = reader_font(req);
    let stacked = req.panel_width < 560;
    let half = if stacked { 620. } else { 300. };
    let chart_y = readings(out, top, req, size);
    line(out, (20., chart_y), (640., chart_y), BORDER, 1., 1.);
    let title_y = chart_y + size + 26.;
    let label = tr(q.label_key);
    let rows = wrap(label, (half / (size * 0.65)) as usize);
    let two_lines = stacked || rows.len() > 1 || label.chars().count() > 19 || size > 15.;
    let status_y = if two_lines {
        title_y + rows.len() as f64 * (size + 5.)
    } else {
        title_y
    };
    let axis_y = status_y + size + 31.;
    let pad = size * 4.6;
    let bounds = BoxArea {
        x: 20. + pad,
        y: axis_y + 16.,
        w: half - pad - 8.,
        h: if stacked { 185. + size * 2. } else { 190. },
    };
    let pressure = q.key == "pressure";
    let unit = if pressure { "kPa" } else { q.unit };
    let value = |r: &Reading| {
        if pressure {
            Some(r.sample.pressure / 1000.)
        } else {
            q.value(r)
        }
    };
    let current = value(r);
    let display = current
        .map(graph::number)
        .unwrap_or_else(|| tr("chart.undefined").into());
    write!(
        out,
        "<g data-chart='trajectory' data-time='{}' data-history-samples='{}'>",
        r.state.elapsed,
        data.len()
    )
    .unwrap();
    let summary = message("chart.series", &[label, &display, unit]);
    write!(out,"<g role='group' aria-label='{}' data-experiment-chart='time' data-quantity='{}' data-unit='{}' data-time='{}'>",esc(&summary),q.key,esc(unit),r.state.elapsed).unwrap();
    for (i, row) in rows.iter().enumerate() {
        text(
            out,
            20.,
            title_y + i as f64 * (size + 5.),
            size + 1.,
            TEXT,
            row,
            true,
        );
    }
    end_text(
        out,
        20. + half,
        status_y,
        size * 0.91,
        &message(
            "chart.elapsed",
            &[&decimal(format!("{:.2}", r.state.elapsed))],
        ),
    );
    let axis = if matches!(q.key, "omega" | "pressure" | "volume") {
        format!("{} ({unit})", q.symbol)
    } else {
        format!("{} = {display} {unit}", q.symbol)
    };
    text(out, bounds.x, axis_y, size * 0.92, MUTED, &axis, false);
    if angular_displacement {
        let rotation = r.state.rotation;
        write!(out, "<g data-result='rotation' data-value='{rotation}'>").unwrap();
        end_text(
            out,
            bounds.x + bounds.w,
            axis_y,
            size * 0.91,
            &format!("Δθ = {}", sample_label(rotation, "rad")),
        );
        out.push_str("</g>");
    }
    let first = data.front().unwrap().state.elapsed;
    let plot = Plot {
        bounds,
        x: Scale {
            min: first,
            max: if r.state.elapsed == first {
                first + 0.1
            } else {
                r.state.elapsed
            },
        },
        y: Scale::from_values(data.iter().filter_map(value), 0.05),
    };
    plot.axes(out, size * 0.92, tr("chart.time"));
    let path = time::path(&plot, data, q.key, value);
    let (x, y) = plot.position(r.state.elapsed, current.unwrap_or(plot.y.min));
    write!(out,"<path d='{path}' stroke='{TEAL}' fill='none' stroke-width='2.2'/><circle data-live-marker='current' data-value='{}' cx='{x:.2}' cy='{y:.2}' r='3' fill='{TEAL}' display='{}'/>",current.map(|v|v.to_string()).unwrap_or_default(),if current.is_some(){"inline"}else{"none"}).unwrap();
    write!(out,"<rect data-probe='{}' role='slider' tabindex='0' aria-label='{}' aria-valuemin='0' aria-valuemax='{}' aria-valuenow='{}' aria-valuetext='{}' data-x-min='{}' data-x-max='{}' data-y-min='{}' data-y-max='{}' x='{}' y='{}' width='{}' height='{}' fill='transparent'/>",q.key,esc(&message("chart.explore",&[label])),data.len()-1,data.len()-1,esc(&summary),plot.x.min,plot.x.max,plot.y.min,plot.y.max,bounds.x,bounds.y,bounds.w,bounds.h).unwrap();
    out.push_str("</g>");
    let bottom = bounds.y + bounds.h + size * 2. + 16.;
    let (right, delta) = if stacked {
        (20., bottom + 28. - title_y)
    } else {
        (342., 0.)
    };
    if !stacked {
        line(out, (330., title_y - size), (330., bottom), BORDER, 1., 1.);
    }
    let pv = BoxArea {
        x: right + pad,
        y: bounds.y + delta,
        ..bounds
    };
    let mut end = cycle::draw(
        out,
        req,
        pv,
        (right, title_y + delta, status_y + delta),
        size,
    );
    if req.inspector_view == InspectorView::Formulas
        && req.selected.as_deref() == Some("gas")
        && req.formula != Some(3)
    {
        end += size + 10.;
        text(
            out,
            20.,
            end,
            size,
            MUTED,
            &decimal(format!(
                "Tq = {:.2} K    Tf = {:.2} K",
                r.sample.gas_hot, r.sample.gas_cold
            )),
            false,
        );
    }
    out.push_str("</g>");
    write!(out,"<g id='sample-probe' visibility='hidden' pointer-events='none' aria-hidden='true'><path stroke='{MUTED}' stroke-dasharray='3 3'/><circle r='3.6' fill='{TEAL}'/><rect fill='{TEXT}'/><text font-size='{size}' fill='{BG}'/></g>").unwrap();
    end - top + 16.
}
#[cfg(test)]
mod tests {
    use super::*;
    use stirling_lesson::playback::{Manifest, PlayerState};

    #[test]
    fn first_mechanical_return_uses_measured_work_and_keeps_the_pv_path_open() {
        let mut player = PlayerState::new(Manifest::bundled().unwrap());
        assert_eq!(pv_window(&player.request().history), (0, None));
        player.seek_chapter(11);
        let req = player.request();
        let (start, work) = pv_window(&req.history);
        assert_eq!(start, 0);
        let end = req.history.back().unwrap();
        let first = req.history.front().unwrap();
        assert!(end.state.hot_wall != first.state.hot_wall);
        // Work between equal volumes has the same pressure-gauge correction at both ends.
        assert!((work.unwrap() - end.state.indicated_j).abs() < 2e-4);
        assert!(req.angle_deg < 1.);
        let mut svg = String::new();
        draw(
            &mut svg,
            0.,
            &req,
            stirling_experiment::quantities::get("work").unwrap(),
        );
        for i in 0..4 {
            let (_, path_and_attrs) = svg
                .split_once(&format!("data-cycle-phase='{i}' d='"))
                .unwrap();
            let (curve, _) = path_and_attrs.split_once('\'').unwrap();
            assert!(curve.starts_with('M') && curve.contains('L') && !curve.contains('Z'));
        }
    }
}
