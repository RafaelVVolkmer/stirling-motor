use stirling_engine as thermal;

/// Exercise bounded actuator commands from a cold or prepared state.
pub fn check(commands: &[u8]) {
    // The high bit selects the thermal state without consuming a command.
    let mut engine = if commands.first().is_some_and(|byte| byte & 0x80 != 0) {
        thermal::Engine::preheated()
    } else {
        thermal::Engine::default()
    };
    for pair in commands.chunks_exact(2).take(48) {
        let level = f64::from(pair[1]) / 255.;
        match (pair[0] & 0x7f) % 6 {
            0 => engine.set_load(level),
            1 => engine.set_inlet(level),
            2 => engine.set_lit(pair[1] % 2 == 0),
            3 => engine.kick(),
            4 => engine.position_shaft(level * std::f64::consts::TAU),
            _ => engine.advance(level * 0.02),
        }
        let state = engine.state();
        let sample = engine.sample();
        assert!(sample.pressure.is_finite() && sample.pressure > 0.);
        assert!(sample.vh > 0. && sample.vc > 0.);
        assert!(
            sample.tension >= 0. && state.hot_moles > 0. && state.hot_moles < engine.charge_mol()
        );
        assert!(state.wax >= 0. && engine.brake_power() >= 0.);
    }
}
