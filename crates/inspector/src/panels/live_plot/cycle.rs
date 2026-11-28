//! The curve is sampled from the experiment. Its colors locate the shaft in
//! the four teaching sectors of the guide; the integrator imposes neither
//! constant temperature nor constant volume on those sectors.
use super::*;

use stirling_lesson::playback::IDEAL_PHASES;
const COLORS: [&str; 4] = ["#ff7eb6", BLUE, PURPLE, YELLOW];

fn sector(degrees: f64) -> usize {
    let angle = degrees.rem_euclid(360.);
    IDEAL_PHASES
        .iter()
        .rposition(|&(_, start)| angle >= start)
        .unwrap_or(0)
}

fn volume(r: &Reading) -> f64 {
    (r.sample.vh + r.sample.vc) * 1e6
}
fn pressure(r: &Reading) -> f64 {
    r.sample.pressure / 1000.
}

#[derive(Clone, Copy)]
struct Point {
    rotation: f64,
    x: f64,
    y: f64,
}
impl Point {
    fn new(r: &Reading, plot: &Plot) -> Self {
        let (x, y) = plot.position(volume(r), pressure(r));
        Self {
            rotation: r.state.rotation.to_degrees(),
            x,
            y,
        }
    }

    fn at(self, b: Self, rotation: f64) -> Self {
        let f = (rotation - self.rotation) / (b.rotation - self.rotation);
        Self {
            rotation,
            x: self.x + f * (b.x - self.x),
            y: self.y + f * (b.y - self.y),
        }
    }
}

#[derive(Default)]
struct Trace {
    paths: [String; 4],
    previous: Option<usize>,
}

impl Trace {
    fn segment(&mut self, a: Point, b: Point) {
        let phase = sector((a.rotation + b.rotation) / 2.);
        let path = &mut self.paths[phase];
        if self.previous != Some(phase) {
            write!(path, "M {:.2} {:.2} ", a.x, a.y).unwrap();
        }
        write!(path, "L {:.2} {:.2} ", b.x, b.y).unwrap();
        self.previous = Some(phase);
    }

    fn append(&mut self, a: Point, b: Point) {
        // Split a measured segment at every crossed sector boundary, including
        // a return across zero and reverse motion. Each path remains open.
        let forward = a.rotation < b.rotation;
        let mut from = a;
        while from.rotation != b.rotation {
            let turn = (from.rotation / 360.).floor() * 360.;
            let boundary = if forward {
                IDEAL_PHASES
                    .iter()
                    .map(|&(_, start)| turn + start)
                    .find(|&v| v > from.rotation)
                    .unwrap_or(turn + 360.)
            } else {
                IDEAL_PHASES
                    .iter()
                    .rev()
                    .map(|&(_, start)| turn + start)
                    .find(|&v| v < from.rotation)
                    .unwrap_or(turn - 360. + IDEAL_PHASES[3].1)
            };
            if (forward && boundary < b.rotation) || (!forward && boundary > b.rotation) {
                let next = a.at(b, boundary);
                self.segment(from, next);
                from = next;
            } else {
                break;
            }
        }
        self.segment(from, b);
    }
}

pub(super) fn draw(
    out: &mut String,
    req: &RenderRequest,
    bounds: BoxArea,
    (left, title_y, status_y): (f64, f64, f64),
    size: f64,
) -> f64 {
    let r = &req.reading;
    let data = &req.history;
    let (start, work) = pv_window(data);
    let samples = || data.range(start..);
    let plot = Plot {
        bounds,
        x: Scale::from_values(samples().map(volume), 0.035),
        y: Scale::from_values(samples().map(pressure), 0.05),
    };
    let active = sector(r.state.angle.to_degrees());
    let summary = message(
        "chart.summary",
        &[
            tr(IDEAL_PHASES[active].0),
            &graph::number(pressure(r)),
            &graph::number(volume(r)),
        ],
    );
    let summary = esc(&summary);
    write!(out, "<g data-cycle-chart='pv' role='img' aria-label='{summary}' data-phase='{active}' data-time='{}'>",r.state.elapsed).unwrap();
    text(out, left, title_y, size + 1., TEXT, tr("chart.cycle"), true);
    let note = work
        .map(|w| message("chart.last", &[&decimal(format!("{:.2}", w * 1000.))]))
        .unwrap_or_else(|| tr("chart.partial").into());
    out.push_str("<g data-lap-note='true'>");
    end_text(out, bounds.x + bounds.w, status_y, size * 0.91, &note);
    out.push_str("</g>");
    text(
        out,
        bounds.x,
        bounds.y - 16.,
        size * 0.92,
        MUTED,
        tr("chart.pressure_axis"),
        false,
    );
    plot.axes(out, size * 0.92, tr("chart.volume"));
    let mut trace = Trace::default();
    let mut previous = Point::new(&data[start], &plot);
    for sample in samples().skip(1) {
        let point = Point::new(sample, &plot);
        trace.append(previous, point);
        previous = point;
    }
    for (i, path) in trace.paths.iter().enumerate() {
        write!(out,"<path data-cycle-phase='{i}' d='{path}' fill='none' stroke='{}' stroke-width='3.4' stroke-linejoin='round' stroke-linecap='round'/>",COLORS[i]).unwrap();
    }
    let (x, y) = plot.position(volume(r), pressure(r));
    write!(out,"<circle data-cycle-marker='current' data-pressure-kpa='{}' data-volume-cm3='{}' cx='{x:.2}' cy='{y:.2}' r='5.5' fill='{}' stroke='{TEXT}' stroke-width='2'/>",pressure(r),volume(r),COLORS[active]).unwrap();
    out.push_str("</g>");

    let top = bounds.y + bounds.h + 2. * size + 36.;
    let shown = req.reference_phase.filter(|&i| i < 4).unwrap_or(active);
    out.push_str("<g data-cycle-legend='true'>");
    line(out, (20., top), (640., top), BORDER, 1., 1.);
    text(
        out,
        20.,
        top + size + 13.,
        size,
        MUTED,
        tr("chart.phases"),
        false,
    );
    let row_y = top + size + 27.;
    let h = (size * 2.6).max(44. * 660. / f64::from(req.panel_width.max(1)));
    for (i, &(name, _)) in IDEAL_PHASES.iter().enumerate() {
        let current = i == shown;
        let x = 20. + i as f64 * 156.;
        let color = COLORS[i];
        write!(out,"<g class='phase-choice' role='button' tabindex='0' data-phase-label='{i}' data-current='{current}' aria-pressed='{current}' aria-label='{}'>",esc(tr(name))).unwrap();
        rect(
            out,
            BoxArea {
                x,
                y: row_y,
                w: 150.,
                h,
            },
            if current { "#454545" } else { "#393939" },
            "none",
            0.,
        );
        line(
            out,
            (x, row_y + h - 1.),
            (x + 150., row_y + h - 1.),
            color,
            2.,
            if current { 1. } else { 0. },
        );
        circle(out, x + 68., row_y + h / 2., size * 0.24, color, "none", 0.);
        text(
            out,
            x + 78.,
            row_y + h / 2. + size * 0.34,
            size,
            TEXT,
            &(i + 1).to_string(),
            current,
        );
        out.push_str("</g>");
    }
    let title_y = row_y + h + size + 12.;
    text(
        out,
        20.,
        title_y,
        size * 1.18,
        TEXT,
        &format!("{}. {}", shown + 1, tr(IDEAL_PHASES[shown].0)),
        true,
    );
    let notes = [
        "phase.expansion.note",
        "phase.cooling.note",
        "phase.compression.note",
        "phase.heating.note",
    ];
    let chars = (615. / (size * 0.54)) as usize;
    let note = wrap(tr(notes[shown]), chars);
    let rows = notes
        .iter()
        .map(|key| wrap(tr(key), chars).len())
        .max()
        .unwrap();
    for i in 0..rows {
        text(
            out,
            20.,
            title_y + (i + 1) as f64 * size * 1.5,
            size,
            MUTED,
            note.get(i).map_or("", String::as_str),
            false,
        );
    }
    out.push_str("</g>");
    title_y + rows as f64 * size * 1.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use stirling_lesson::playback::Manifest;

    #[test]
    fn guide_stops_and_ideal_sectors_agree_in_both_directions() {
        let guide = Manifest::bundled().unwrap();
        for (i, chapter) in guide.chapters.iter().enumerate() {
            let phase = sector(chapter.angle);
            assert_eq!(phase, if chapter.angle == 360. { 0 } else { i / 3 });
            assert_eq!(sector(chapter.angle - 720.), phase);
        }
        let point = |degrees| Point {
            rotation: degrees,
            x: degrees,
            y: 0.,
        };
        let mut trace = Trace::default();
        trace.append(point(125.), point(-5.));
        trace.append(point(-5.), point(12.));
        assert_eq!(
            trace.paths[0],
            "M 120.00 0.00 L 0.00 0.00 M 0.00 0.00 L 12.00 0.00 "
        );
        assert_eq!(trace.paths[3], "M 0.00 0.00 L -5.00 0.00 L 0.00 0.00 ");
        assert!(trace.paths[2].is_empty());
    }
}
