//! Reduce each time band to its endpoints and extrema, in acquisition order.
use super::{History, Plot, Reading};
use std::{
    f64::consts::{FRAC_PI_2, PI, TAU},
    fmt::Write,
};

const TIME_BANDS: usize = 200;

fn sector(key: &str, rotation: f64) -> f64 {
    match key {
        "tan" | "sec" => ((rotation + FRAC_PI_2) / PI).floor(),
        "cot" | "csc" => (rotation / PI).floor(),
        "angle" | "degrees" | "phase" => (rotation / TAU).floor(),
        _ => 0.,
    }
}

#[derive(Clone, Copy)]
struct Point {
    time: f64,
    value: f64,
    sector: f64,
    band: usize,
    after_command: bool,
}

pub(super) fn path(
    plot: &Plot,
    data: &History,
    q: &stirling_experiment::quantities::Quantity,
    value: impl Fn(&Reading) -> Option<f64>,
) -> String {
    let mut points = data
        .iter()
        .enumerate()
        .map(|(i, reading)| {
            let time = reading.state.elapsed;
            Some(Point {
                time,
                value: value(reading)?,
                sector: sector(q.key, reading.state.rotation),
                band: if data.len() <= 4 * TIME_BANDS {
                    i
                } else {
                    ((plot.x.fraction(time) * TIME_BANDS as f64) as usize).min(TIME_BANDS - 1)
                },
                after_command: reading.after_command,
            })
        })
        .peekable();
    let mut path = String::new();
    let mut previous_sector = None;
    while let Some(point) = points.next() {
        let Some(first) = point else {
            previous_sector = None;
            continue;
        };
        let (mut min, mut max, mut last) = (first, first, first);
        while let Some(Some(p)) = points.next_if(|next| {
            next.is_some_and(|p| {
                p.band == first.band && p.sector == first.sector && !p.after_command
            })
        }) {
            if p.value < min.value {
                min = p;
            }
            if p.value > max.value {
                max = p;
            }
            last = p;
        }
        let extrema = if min.time <= max.time {
            [min, max]
        } else {
            [max, min]
        };
        let mut command = if previous_sector == Some(first.sector) {
            'L'
        } else {
            'M'
        };
        let mut previous_time = None;
        for p in [first, extrema[0], extrema[1], last] {
            if previous_time != Some(p.time) {
                let (x, y) = plot.position(p.time, p.value);
                if q.per_lap() && command == 'L' {
                    write!(path, "H {x:.2} V {y:.2} ").unwrap();
                } else {
                    write!(path, "{command} {x:.2} {y:.2} ").unwrap();
                }
                previous_time = Some(p.time);
                command = 'L';
            }
        }
        previous_sector = Some(first.sector);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::{BoxArea, live_plot::Scale};
    use std::collections::VecDeque;
    use stirling_experiment::{Experiment, HISTORY_CAPACITY, quantities};

    fn history() -> VecDeque<Reading> {
        let reading = Experiment::default().reading();
        (0..HISTORY_CAPACITY)
            .map(|i| {
                let mut r = reading;
                r.state.elapsed = i as f64;
                r
            })
            .collect()
    }

    fn trace(data: &VecDeque<Reading>, key: &str) -> String {
        let end = data.back().unwrap().state.elapsed;
        let plot = Plot {
            bounds: BoxArea {
                x: 0.,
                y: 0.,
                w: end,
                h: 20.,
            },
            x: Scale { min: 0., max: end },
            y: Scale {
                min: -10.,
                max: 10.,
            },
        };
        let q = quantities::get(key).unwrap();
        path(&plot, &data.iter().copied().collect(), q, |r| q.value(r))
    }

    #[test]
    fn narrow_peaks_and_troughs_survive_at_every_offset_in_a_time_band() {
        let mut data = history();
        for i in 0..18 {
            data[i].state.omega = 10.;
            data[i + 1].state.omega = -10.;
            let path = trace(&data, "omega");
            assert!(path.starts_with("M 0.00 "));
            assert!(path.ends_with("L 3600.00 10.00 "));
            assert!(path.contains(&format!("{i}.00 0.00 L {}.00 20.00 ", i + 1)));
            assert!(path.split_whitespace().count() / 3 <= 800);
            data[i].state.omega = 0.;
            data[i + 1].state.omega = 0.;
        }
    }

    #[test]
    fn a_command_inside_a_flat_band_preserves_both_adjacent_observations() {
        let mut run = Experiment::default();
        run.advance(0.066);
        run.kick();
        for _ in 0..29 {
            run.advance(1.);
        }
        // The constant radius makes the command invisible to extrema selection.
        let path = trace(&run.history(), "radius");
        assert!(path.contains("L 0.06 9.99 L 0.07 9.99 "));
    }

    #[test]
    fn sampled_and_crossed_poles_split_even_a_single_band() {
        let mut data = history();
        for (i, angle) in [(2, FRAC_PI_2), (4, PI), (5, PI)] {
            data[i].state.angle = angle;
            data[i].state.rotation = angle;
        }
        let path = trace(&data, "tan");
        assert!(path.starts_with(
            "M 0.00 10.00 L 1.00 10.00 M 3.00 10.00 M 4.00 10.00 L 5.00 10.00 M 6.00 10.00 "
        ));
        assert_eq!(path.matches('M').count(), 4);
    }
}
