//! The curve is sampled from the experiment. Its colors locate the shaft in
//! the four teaching sectors of the guide; the integrator imposes neither
//! constant temperature nor constant volume on those sectors.
use super::*;

use stirling_lesson::playback::IDEAL_PHASES;
const COLORS: [&str; 4] = [RED, BLUE, PURPLE, YELLOW];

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
    left: BoxArea,
    title_y: f64,
    size: f64,
) -> f64 {
    let r = &req.reading;
    let data = &req.history;
    let (start, work) = pv_window(data);
    let samples = || data.range(start..);
    let plot = Plot {
        bounds: BoxArea {
            x: left.x + 328.,
            w: left.w + 7.,
            ..left
        },
        x: Scale::from_values(samples().map(volume), 0.035),
        y: Scale::from_values(samples().map(pressure), 0.05),
    };
    let active = sector(r.state.angle.to_degrees());
    let summary = esc(&message(
        "chart.summary",
        &[
            tr(IDEAL_PHASES[active].0),
            &graph::number(pressure(r)),
            &graph::number(volume(r)),
        ],
    ));
    write!(out, "<g data-cycle-chart='pv' role='img' aria-label='{summary}' data-phase='{active}' data-time='{}'>",r.state.elapsed).unwrap();
    text(out, 348., title_y, size + 1., TEXT, tr("chart.cycle"), true);
    text(
        out,
        348.,
        title_y + size + 4.,
        size,
        TEXT,
        &format!("p = {} kPa", graph::number(pressure(r))),
        false,
    );
    text(
        out,
        348.,
        title_y + 2. * (size + 4.),
        size,
        TEXT,
        &format!("V = {} cm³", graph::number(volume(r))),
        false,
    );
    plot.axes(out, size, tr("chart.volume"));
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

    let axis_label_bottom = left.y + left.h + 2. * size + 8.;
    let size = (13.9 * 660. / f64::from(req.panel_width.max(1))).clamp(13.5, 27.);
    let stacked = req.panel_width < 385;
    let legend_y = axis_label_bottom + size + if req.compact { 22. } else { 24. };
    out.push_str("<g data-cycle-legend='true'>");
    line(
        out,
        (20., legend_y - size - 9.),
        (641., legend_y - size - 9.),
        BORDER,
        1.,
        1.,
    );
    text(out, 20., legend_y, size, TEXT, tr("chart.phases"), true);
    let note = work
        .map(|w| message("chart.last", &[&graph::number(w)]))
        .unwrap_or_else(|| tr("chart.partial").into());
    let inline = size <= 22.5;
    let note_y = if inline {
        legend_y
    } else {
        legend_y + size + 4.
    };
    let note_x = if inline { 20. + size * 12.7 } else { 20. };
    write!(out, "<g data-lap-note='true'>").unwrap();
    text(out, note_x, note_y, size, MUTED, &note, false);
    out.push_str("</g>");
    let first_row = note_y + size + if req.compact { 7. } else { 12. };
    let row = if stacked { 2. * size + 7. } else { size + 7. };
    for (i, &(name, _)) in IDEAL_PHASES.iter().enumerate() {
        let name = tr(name);
        let color = COLORS[i];
        let x = if i % 2 == 0 { 20. } else { 344. };
        let y = first_row + row * (i / 2) as f64;
        let is_active = i == active;
        write!(
            out,
            "<g data-phase-label='{i}' data-current='{is_active}' aria-label='{}'>",
            esc(name)
        )
        .unwrap();
        circle(
            out,
            x + size * 0.56,
            y - size * 0.32,
            size * 0.57,
            if is_active { color } else { BG },
            color,
            1.6,
        );
        centered(
            out,
            x + size * 0.56,
            y + size * 0.035,
            size,
            if is_active { BG } else { color },
            &(i + 1).to_string(),
        );
        let ink = if is_active { color } else { MUTED };
        let label_x = x + size * 1.5;
        if stacked {
            let (process, condition) = name.split_once(' ').unwrap_or((name, ""));
            text(out, label_x, y, size, ink, process, is_active);
            text(out, label_x, y + size, size, ink, condition, false);
        } else {
            text(out, label_x, y, size, ink, name, is_active && size <= 21.);
        }
        out.push_str("</g>");
    }
    let end = first_row + row + if stacked { size } else { 0. };
    out.push_str("</g>");
    end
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
