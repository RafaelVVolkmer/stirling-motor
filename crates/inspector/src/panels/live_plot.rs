//! Chronological traces. Values on either side of a singularity form separate segments.
use super::*;
use std::collections::VecDeque;
use stirling_engine::MEMBRANE_AREA;
use stirling_experiment::{Reading, quantities::Quantity};
// Keep the last complete lap and the current trace in view. A reversal at the
// zero mark must not accidentally discard the preceding pressure–volume path.
fn pv_window(data: &VecDeque<Reading>) -> (usize, Option<f64>) {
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
        let slope = |r: &Reading| r.sample.pressure * MEMBRANE_AREA * r.sample.link.dy;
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
        for (value, y) in [(self.y.max, b.y), (self.y.min, b.y + b.h)] {
            line(out, (b.x, y), (b.x + b.w, y), BORDER, 1., 1.);
            tick(out, b.x - 7., y + size * 0.3, size, "end", value);
        }
        let baseline = b.y + b.h + size + 5.;
        tick(out, b.x, baseline, size, "start", self.x.min);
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

pub(super) fn draw(out: &mut String, top: f64, req: &RenderRequest, q: &Quantity) -> f64 {
    let data = &req.history;
    let r = &req.reading;
    let compact = req.compact;
    let size = if compact {
        (14. * 660. / f64::from(req.panel_width.max(1))).clamp(18., 28.)
    } else {
        16.
    };
    let text_height = size + 4.;
    let title = wrap(
        tr(q.label_key),
        if compact {
            (292. / (size * 0.64)) as usize
        } else {
            27
        },
    );
    let overview = req.inspector_view == InspectorView::Formulas && req.selected.is_none();
    let title_y = top + 22. + text_height + if overview { 10. } else { 5. };
    let value_y = title_y + text_height * title.len() as f64;
    let graph_top = value_y.max(title_y + 2. * text_height) + size + 5.;
    let pad = if compact { 122. } else { 75. };
    let bounds = BoxArea {
        x: pad,
        y: graph_top,
        w: 308. - pad,
        h: if compact { 82. } else { 116. },
    };
    let label = if req.guided {
        tr("chart.recorded")
    } else {
        tr("chart.free")
    };
    write!(
        out,
        "<g data-chart='trajectory' data-time='{}' data-history-samples='{}'>",
        r.state.elapsed,
        data.len()
    )
    .unwrap();
    text(
        out,
        20.,
        top + 22.,
        size,
        MUTED,
        &format!("{label} · {} s", graph::number(r.state.elapsed)),
        false,
    );
    if overview {
        line(out, (20., top + 31.), (641., top + 31.), BORDER, 1., 1.);
    }
    line(
        out,
        (330., title_y - size),
        (330., graph_top + bounds.h + 2. * size + 8.),
        BORDER,
        1.,
        0.8,
    );

    let pressure = q.key == "pressure";
    let unit = if pressure { "kPa" } else { q.unit };
    let value = |r: &Reading| {
        if pressure {
            Some(r.sample.pressure / 1000.)
        } else {
            q.value(r)
        }
    };
    let summary = esc(&message(
        "chart.series",
        &[
            tr(q.label_key),
            &value(r)
                .map(graph::number)
                .unwrap_or_else(|| tr("chart.undefined").into()),
            unit,
        ],
    ));
    write!(
        out,
        "<g role='img' aria-label='{summary}' data-experiment-chart='time' data-quantity='{}' data-unit='{}' data-time='{}'>",
        q.key,
        esc(unit),
        r.state.elapsed
    )
    .unwrap();
    for (i, row) in title.iter().enumerate() {
        text(
            out,
            20.,
            title_y + i as f64 * text_height,
            size + 1.,
            TEXT,
            row,
            true,
        );
    }
    let current = value(r);
    let display = current
        .map(graph::number)
        .unwrap_or_else(|| tr("chart.undefined").into());
    text(
        out,
        20.,
        value_y,
        size,
        TEAL,
        &format!("{display} {unit}"),
        false,
    );
    let first_time = data.front().unwrap().state.elapsed;
    let plot = Plot {
        bounds,
        x: Scale {
            min: first_time,
            max: if r.state.elapsed == first_time {
                first_time + 0.1
            } else {
                r.state.elapsed
            },
        },
        y: Scale::from_values(data.iter().filter_map(value), 0.05),
    };
    plot.axes(out, size, tr("chart.time"));
    let mut path = String::new();
    let mut open = false;
    let stride = data.len().div_ceil(800);
    let mut previous_sector = None;
    for (i, sample) in data.iter().enumerate() {
        let rotation = sample.state.rotation;
        let sector = match q.key {
            "tan" | "sec" => {
                ((rotation + std::f64::consts::FRAC_PI_2) / std::f64::consts::PI).floor()
            }
            "cot" | "csc" => (rotation / std::f64::consts::PI).floor(),
            "angle" | "degrees" | "phase" => (rotation / TAU).floor(),
            _ => 0.,
        };
        if previous_sector != Some(sector) {
            open = false;
        }
        previous_sector = Some(sector);
        let Some(y) = value(sample) else {
            open = false;
            continue;
        };
        if i % stride != 0 && i + 1 != data.len() {
            continue;
        }
        let (x, y) = plot.position(sample.state.elapsed, y);
        write!(path, "{} {x:.2} {y:.2} ", if open { "L" } else { "M" }).unwrap();
        open = true;
    }
    let (x, y) = plot.position(r.state.elapsed, current.unwrap_or(plot.y.min));
    write!(out,"<path d='{path}' stroke='{TEAL}' fill='none' stroke-width='2.4'/><circle data-live-marker='current' data-value='{}' cx='{x:.2}' cy='{y:.2}' r='4.5' fill='{TEAL}' display='{}'/></g>",current.map(|v|v.to_string()).unwrap_or_default(),if current.is_some(){"inline"}else{"none"}).unwrap();
    let mut height = cycle::draw(out, req, bounds, title_y, size);
    if req.inspector_view == InspectorView::Formulas
        && req.selected.as_deref() == Some("gas")
        && req.formula != Some(3)
    {
        height += text_height;
        text(
            out,
            20.,
            height,
            size,
            MUTED,
            &decimal(format!(
                "Tq = {:.2} K    Tf = {:.2} K",
                r.sample.gas_hot, r.sample.gas_cold
            )),
            false,
        );
    }
    if !overview {
        line(
            out,
            (20., height + 15.),
            (641., height + 15.),
            BORDER,
            1.,
            1.,
        );
    }
    out.push_str("</g>");
    height - top + if compact { 20. } else { 27. }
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
