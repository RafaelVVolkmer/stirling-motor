//! The standard recorded release, exported with the same observables as the browser.
use std::io::{self, Write};
use stirling_ranim::experiment::{Experiment, csv_header, csv_row};
fn main() -> io::Result<()> {
    let mut run = Experiment::prepared();
    run.kick();
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "{}", csv_header())?;
    for _ in 0..=8000 {
        writeln!(out, "{}", csv_row(&run.reading()))?;
        run.advance(0.01);
    }
    Ok(())
}
