use stirling_engine as thermal;

/// Exercise bounded actuator commands from a cold or prepared state.
pub fn check(commands: &[u8]) {
    let selector = commands.first().copied().unwrap_or(0);
    let mut engine = if selector & 0x80 != 0 {
        thermal::Engine::preheated()
    } else {
        thermal::Engine::default()
    };
    // Start within a few accepted steps of events that short inputs cannot reach.
    let mut checkpoint = engine.checkpoint();
    match (selector >> 4) & 7 {
        1 => checkpoint.state.wax = engine.parameters().burn_rate * thermal::STEP * 0.6,
        2 => {
            checkpoint.state.wool = thermal::CHAMBER - thermal::WOOL_HEIGHT - 0.0001;
            checkpoint.state.wool_v = 0.6;
        }
        3 => {
            checkpoint.state.wool = engine.sample().link.rope_floor + 0.0001;
            checkpoint.state.wool_v = -0.2;
        }
        4 => checkpoint.state.omega = -0.0001,
        _ => {}
    }
    engine = thermal::Engine::resume(*engine.parameters(), checkpoint).unwrap();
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
