//! Export a simulated series or compare an exported command recipe with a measured run.
use std::{
    error::Error,
    fs,
    io::{self, Write},
    path::Path,
};
use stirling_engine::PhysicalParameters;
use stirling_ranim::experiment::{Calibration, Experiment, csv_header, csv_row};

const HEADER: &str = "time_s,rpm,base_k,water_k,wax_kg";

fn compare(
    trial: &Path,
    measurements: &Path,
    calibration: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let run = Experiment::trial_for_comparison(&fs::read_to_string(trial)?)?;
    let data = fs::read_to_string(measurements)?;
    let mut rows = data.lines();
    if rows.next() != Some(HEADER) {
        return Err(format!("Expected {HEADER}").into());
    }
    let mut times = Vec::new();
    let mut observed = Vec::new();
    for row in rows {
        let fields: Vec<_> = row.split(',').map(str::trim).collect();
        if fields.len() != 5 {
            return Err("Expected five measurement columns".into());
        }
        times.push(fields[0].parse()?);
        let mut values = [None; 4];
        for (slot, field) in values.iter_mut().zip(&fields[1..]) {
            if !field.is_empty() {
                let n: f64 = field.parse()?;
                if !n.is_finite() {
                    return Err("Nonfinite measurement".into());
                }
                *slot = Some(n);
            }
        }
        if values.iter().all(Option::is_none) {
            return Err("Empty observation".into());
        }
        observed.push(values);
    }
    if times.is_empty() {
        return Err("No measurements".into());
    }
    let mut sums = [0.; 4];
    let mut counts = [0; 4];
    let readings = match calibration {
        Some(file) => {
            run.replay_calibrated(&serde_json::from_str(&fs::read_to_string(file)?)?, &times)?
        }
        None => run.replay_at(&times)?,
    };
    for (reading, row) in readings.iter().zip(observed) {
        let s = reading.state;
        if row[2].is_some() && !reading.sample.water_present {
            return Err(
                format!("Water measurement with an empty jacket at {} s", s.elapsed).into(),
            );
        }
        let simulated = [
            s.omega * 60. / std::f64::consts::TAU,
            s.hot_wall,
            s.water,
            s.wax,
        ];
        for (i, measured) in row.iter().enumerate() {
            if let Some(value) = measured {
                sums[i] += (simulated[i] - value).powi(2);
                counts[i] += 1;
            }
        }
    }
    println!("quantity,samples,rmse");
    for (i, name) in HEADER.split(',').skip(1).enumerate() {
        if counts[i] > 0 {
            println!(
                "{name},{},{}",
                counts[i],
                (sums[i] / f64::from(counts[i])).sqrt()
            );
        }
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (export, args) = match args.split_first() {
        Some((flag, rest)) if flag == "--export-trial" => (true, rest),
        _ => (false, args.as_slice()),
    };
    let mut run = match args {
        [mode] if mode == "--default-calibration" => {
            println!(
                "{}",
                serde_json::to_string_pretty(&Calibration::new(&PhysicalParameters::default()))?
            );
            return Ok(());
        }
        [mode, trial] if mode == "--verify-trial" => {
            Experiment::verify_trial(&fs::read_to_string(trial)?)?;
            println!("Command replay matches the recorded observations, final controls and sampling phase.");
            return Ok(());
        }
        [mode, trial, measurements] if mode == "--compare" => {
            return compare(trial.as_ref(), measurements.as_ref(), None);
        }
        [mode, trial, measurements, calibration] if mode == "--compare" => {
            return compare(trial.as_ref(), measurements.as_ref(), Some(calibration));
        }
        [mode, file] if mode == "--calibration" => {
            Experiment::calibrated(serde_json::from_str(&fs::read_to_string(file)?)?)?
        }
        [] => Experiment::prepared(),
        _ => return Err(
            "Expected --default-calibration, --calibration FILE, --verify-trial TRIAL or --compare TRIAL MEASUREMENTS"
                .into(),
        ),
    };
    run.kick();
    if export {
        for _ in 0..80 {
            run.advance(1.);
        }
        println!("{}", run.export_trial()?);
        return Ok(());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "{}", csv_header())?;
    for _ in 0..=8000 {
        writeln!(out, "{}", csv_row(&run.reading()))?;
        run.advance(0.01);
    }
    Ok(())
}
