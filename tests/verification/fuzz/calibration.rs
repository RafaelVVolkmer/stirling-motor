//! The varied fields are independent of the fixed rod and candle clearances.
use stirling_engine::{Engine, PhysicalParameters};

pub(super) fn valid(data: &[u8]) -> PhysicalParameters {
    let fraction = |index| f64::from(data.get(index).copied().unwrap_or(0u8)) / 255.;
    PhysicalParameters {
        wool_mass: 0.001 + fraction(0) * 0.008,
        gas_film: 1. + fraction(1) * 399.,
        regenerator_ua: fraction(2) * 2.,
        initial_water: 274. + fraction(3) * 94.,
        cap_radius: 0.001 + fraction(4) * 0.012,
        ..Default::default()
    }
}

pub(super) fn check(data: &[u8]) {
    let p = valid(data);
    let engine = Engine::configured(p).unwrap();
    let sample = engine.sample();
    assert!(sample.vh > 0. && sample.vc > 0.);
    assert!((sample.pressure - stirling_engine::ATM).abs() < 1e-8);
    let index = usize::from(data.first().copied().unwrap_or(0)) % p.entries().count();
    let (spec, _) = p.entries().nth(index).unwrap();
    for value in [
        spec.range.0.next_down(),
        spec.range.1.next_up(),
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ] {
        let mut invalid = p;
        invalid.set(spec.name, value).unwrap();
        assert!(Engine::configured(invalid).is_err());
    }
    let incompatible = PhysicalParameters {
        crank: 0.02,
        rod: 0.015,
        ..p
    };
    assert!(Engine::configured(incompatible).is_err());
}
