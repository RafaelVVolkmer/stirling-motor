//! Deterministic solver-step traces for the independent equation oracles.
use std::f64::consts::FRAC_PI_2;
use std::io::{self, Write};
use stirling_engine::{Engine, PhysicalParameters, STEP};
use stirling_experiment::{Experiment, csv_header, csv_row};

fn trace(out: &mut impl Write, name: &str, engine: Engine, steps: usize) -> io::Result<()> {
    let mut run = Experiment::from_engine(engine);
    for i in 0..=steps {
        if i > 0 {
            run.advance(STEP);
        }
        let r = run.reading();
        let p = &r.sample.parameters;
        writeln!(
            out,
            "{name},{i},{},{},{},{},{},{},{},{},{},{}",
            p.central,
            p.burn_rate,
            r.state.wick,
            u8::from(r.lit),
            u8::from(r.sample.water_present),
            r.rates.matrix,
            r.rates.matrix_cold,
            r.sample.base_w,
            r.state.water,
            csv_row(&r),
        )?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "series,step,central [m],burn_limit [kg/s],wick [K],lit [1],filled [1],matrix_rate [K/s],matrix_cold_rate [K/s],base_input [W],jacket [K],{}",
        csv_header()
    )?;
    let mut warm = Engine::preheated();
    warm.kick();
    trace(&mut out, "warm", warm, 2400)?;

    let parameters = PhysicalParameters {
        gas_film: 74.,
        regenerator_ua: 0.,
        cap_radius: 0.009,
        initial_water: 312.,
        wool_mass: 0.0041,
        ..Default::default()
    };
    let mut cold = Engine::configured(parameters).unwrap();
    cold.position_shaft(FRAC_PI_2);
    cold.set_inlet(0.05);
    cold.set_load(0.12);
    let mut saved = cold.checkpoint();
    saved.state.omega = -21.;
    trace(
        &mut out,
        "reverse",
        Engine::resume(parameters, saved).unwrap(),
        160,
    )?;
    cold.set_water_present(false);
    cold.set_lit(false);
    trace(&mut out, "dry", cold, 32)?;

    // Static friction holds the shaft at bottom dead centre. The wet jacket
    // exchanges heat with both gas cells and the two matrix faces after extinction.
    let mut cooling = Engine::configured(PhysicalParameters {
        initial_water: 330.,
        initial_wax: 0.,
        bearing_dry: 0.001,
        regenerator_ua: 0.,
        ..Default::default()
    })
    .unwrap();
    cooling.set_inlet(0.);
    trace(&mut out, "cooling", cooling, 600)?;
    Ok(())
}
