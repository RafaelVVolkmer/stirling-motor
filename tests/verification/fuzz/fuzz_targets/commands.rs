use stirling_engine as thermal;
#[path = "../calibration.rs"]
mod calibration;

/// Exercise bounded actuator commands from a cold or prepared state.
pub(super) fn check(commands: &[u8]) {
    // An explicit header leaves the original cold/preheated corpus usable.
    let (calibrated, commands) = match commands {
        [0xff, 0xca, fields @ ..] if fields.len() >= 5 => {
            let (parameters, commands) = fields.split_at(5);
            calibration::check(parameters);
            (Some(calibration::valid(parameters)), commands)
        }
        _ => (None, commands),
    };
    let selector = commands.first().copied().unwrap_or(0);
    let mut engine = if let Some(p) = calibrated {
        thermal::Engine::configured(p).unwrap()
    } else if selector & 0x80 != 0 {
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
    let mut saved = engine.checkpoint();
    for pair in commands.as_chunks::<2>().0.iter().take(48) {
        let level = f64::from(pair[1]) / 255.;
        match pair[0] {
            0xfa => engine.set_water_present(pair[1] % 2 == 0),
            0xfb => saved = engine.checkpoint(),
            0xfc => {
                let restored = thermal::Engine::resume(*engine.parameters(), saved).unwrap();
                assert_eq!(restored.state(), &saved.state);
                engine = restored;
            }
            0xfd => {
                let step = thermal::STEP;
                engine.advance([step.next_down(), step, step.next_up()][usize::from(pair[1]) % 3]);
            }
            opcode => match (opcode & 0x7f) % 6 {
                0 => engine.set_load(level),
                1 => engine.set_inlet(level),
                2 => engine.set_lit(pair[1] % 2 == 0),
                3 => engine.kick(),
                4 => engine.position_shaft(level * std::f64::consts::TAU),
                _ => engine.advance(level * 0.02),
            },
        }
        let state = engine.state();
        let sample = engine.sample();
        assert!(sample.pressure.is_finite() && sample.pressure > 0.);
        assert!(sample.vh > 0. && sample.vc > 0.);
        assert!(
            sample.tension >= 0. && state.hot_moles > 0. && state.hot_moles < engine.charge_mol()
        );
        assert!(state.wax >= 0. && engine.brake_power() >= 0.);
        let rates = engine.rates();
        let capacity =
            0.5 * thermal::MATRIX_CAPACITY * engine.parameters().wool_mass / thermal::WOOL_MASS;
        let wall: f64 = sample.gas_wall_w.iter().sum();
        let balance = rates.energy + capacity * (rates.matrix + rates.matrix_cold) + rates.work_j;
        assert!((balance - wall).abs() < 1e-9 + 1e-12 * wall.abs());
        assert!(rates.transfers.drag >= 0. && rates.transfers.bearing >= 0.);
        assert!(rates.transfers.nylon >= -1e-12 && rates.transfers.contact >= -1e-12);
    }
}
