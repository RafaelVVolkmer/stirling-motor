use super::*;
mod contracts;

fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} vs {b}");
}
#[test]
fn single_impulse_sustains_the_preheated_unloaded_run() {
    let mut e = Engine::preheated();
    let sealed = e.charge_mol();
    let fuel = e.state().wax;
    e.kick();
    let inertia = INERTIA + MOVING_MASS * e.sample().link.dy.powi(2);
    let impulse_energy = 0.5 * inertia * e.s.omega.powi(2);
    let mut indicated_work = 0.;
    let mut last_power = e.sample().torque * e.s.omega;
    // Count signed displacement in every integration step, including at wrap.
    for _ in 0..240 {
        let mut radians = 0.;
        e.advance_observing(1., |motor| {
            assert!(motor.state().omega > 0.);
            radians += motor.state().omega * STEP;
            let power = motor.sample().torque * motor.s.omega;
            indicated_work += 0.5 * (last_power + power) * STEP;
            last_power = power;
        });
        assert!(radians > TAU, "shaft failed to complete a revolution");
    }
    assert_eq!(e.charge_mol(), sealed);
    assert!(e.state().wax < fuel);
    assert!(indicated_work > impulse_energy);
    e.set_lit(false);
    e.set_load(1.);
    for _ in 0..60 {
        e.advance(1.);
    }
    assert!(e.state().omega.abs() < 0.1);
}

#[test]
fn vertical_reactions_close_the_moving_assembly_balance() {
    let mut e = Engine::default();
    e.kick();
    for _ in 0..100 {
        e.advance(0.005);
        let a = e.sample();
        let acc = e.rates().omega;
        let loads = a.reactions(e.state().omega, acc);
        let expected = (DISC_MASS + AXLE_MASS + MOVING_MASS) * G
            + MOVING_MASS * loads.membrane_acceleration
            - (a.pressure - ATM) * MEMBRANE_AREA
            + elastic_force(a.link.membrane)
            + a.tension;
        close(loads.bearing_vertical_n, expected, 1e-11);
    }
}
#[test]
fn rod_lengths_and_volume_jacobian_agree_with_geometry() {
    close(linkage(0.).membrane, CHAMBER, 1e-14);
    for i in 0..360 {
        let theta = (i as f64).to_radians();
        let l = linkage(theta);
        close(l.pin[0].hypot(l.pin[1] - l.membrane), ROD, 1e-14);
        let volume = |a| {
            let k = linkage(a);
            let (h, c) = volumes(&k, k.rope_floor, &PhysicalParameters::default());
            h + c
        };
        close(
            (volume(theta + 1e-5) - volume(theta - 1e-5)) / 2e-5,
            MEMBRANE_AREA * l.dy,
            1e-13,
        );
        close(
            (linkage(theta + 1e-5).rope_floor - linkage(theta - 1e-5).rope_floor) / 2e-5,
            l.rope_dy,
            1e-10,
        );
    }
}
#[test]
fn slack_nylon_never_pushes_the_displacer_and_contacts_push_inward() {
    let e = Engine::default();
    let mut s = e.s;
    s.wool += 0.003;
    close(e.sample_at(&s).tension, 0., 1e-14);
    close(e.derivative(&s).wool_v, -G, 1e-10);
    // The line is closing at positive relative speed, but damping only acts once taut.
    s.wool_v = -0.077;
    assert_eq!(e.sample_at(&s).tension, 0.);
    s.wool = linkage(s.angle).rope_floor;
    assert_eq!(e.sample_at(&s).tension, 0.);
    s.wool -= 0.001;
    close(
        e.sample_at(&s).tension,
        NYLON_K * 0.001 + NYLON_DAMPING * 0.077,
        1e-12,
    );
    s.wool_v = 0.;
    s.wool = -0.001;
    assert!(e.derivative(&s).wool_v > 0.);
    s.wool = CHAMBER - WOOL_HEIGHT + 0.001;
    assert!(e.derivative(&s).wool_v < 0.);
}
#[test]
fn heating_reaches_both_walls_water_and_matrix_and_consumes_wax() {
    let mut e = Engine::default();
    for _ in 0..60 {
        e.advance(1.);
    }
    let a = e.sample();
    assert!(e.s.plume > e.s.stand && e.s.stand > e.s.hot_wall && e.s.hot_wall > a.gas_hot);
    assert!(
        a.gas_hot > e.s.matrix
            && e.s.matrix > a.gas_cold
            && a.gas_cold > e.s.water
            && e.s.water > AMBIENT
    );
    close(e.s.wax, WAX_INITIAL - 60. * BURN, 1e-10);
    let fuel = e.s.wax;
    e.set_lit(false);
    for _ in 0..10 {
        e.advance(1.);
    }
    close(e.s.wax, fuel, 1e-15);
    assert!(e.s.hot_wall < 353.5 && e.sample().flame_w == 0.);
}
#[test]
fn gas_energy_mole_transfer_and_common_pressure_close() {
    let mut e = Engine::default();
    for _ in 0..15 {
        e.advance(1.);
    }
    e.kick();
    for _ in 0..500 {
        e.advance(1. / 600.);
        let s = e.s;
        let a = e.sample_at(&s);
        let d = e.derivative(&s);
        assert!(s.hot_moles > 0. && s.hot_moles < e.moles && a.vh > 0. && a.vc > 0.);
        close(
            a.pressure,
            a.gas_cold * (e.moles - s.hot_moles) * R / a.vc,
            1e-8,
        );
        let work = a.pressure * MEMBRANE_AREA * a.link.dy * s.omega;
        close(
            d.energy + 0.5 * MATRIX_CAPACITY * (d.matrix + d.matrix_cold) + work,
            a.gas_wall_w.iter().sum(),
            1e-10,
        );
        let h = 1e-8;
        let future = e.sample_at(&s.advance(&d, h));
        let du = (CV_R * future.pressure * future.vh - CV_R * a.pressure * a.vh) / h;
        // The donor chamber loses unmodified donor enthalpy. Check that
        // chamber independently of the two matrix outlet temperatures.
        if d.hot_moles < 0. {
            close(
                du,
                a.gas_wall_w[0] + 0.035 * (s.matrix - a.gas_hot) - a.pressure * AREA * s.wool_v
                    + CP_R * R * a.gas_hot * d.hot_moles,
                2e-4,
            );
        } else {
            let du_cold = (CV_R * future.pressure * future.vc - CV_R * a.pressure * a.vc) / h;
            let dvc = MEMBRANE_AREA * a.link.dy * s.omega - AREA * s.wool_v;
            close(
                du_cold,
                a.gas_wall_w[1] + 0.035 * (s.matrix_cold - a.gas_cold)
                    - a.pressure * dvc
                    - CP_R * R * a.gas_cold * d.hot_moles,
                2e-4,
            );
        }
    }
}
#[test]
fn whole_thermal_network_accounts_for_exhaust_radiation_and_boundary_work() {
    let mut e = Engine::default();
    for _ in 0..20 {
        e.advance(1.);
    }
    e.kick();
    e.set_inlet(0.25);
    e.advance(0.08);
    let s = e.s;
    let a = e.sample();
    let d = e.derivative(&s);
    let stored = d.energy
        + 0.5 * MATRIX_CAPACITY * (d.matrix + d.matrix_cold)
        + BATH_CAPACITY * d.water
        + CAP_COLD * d.cold_wall
        + CAP_HOT * d.hot_wall
        + STAND_CAPACITY * d.stand
        + PLUME_CAP * d.plume
        + WICK_CAP * d.wick;
    let surface_loss = |area: f64, h: f64, t: f64| {
        area * (h * (t - AMBIENT) + 0.35 * 5.670374419e-8 * (t.powi(4) - AMBIENT.powi(4)))
    };
    let loss = a.air_flow * 1005. * (s.plume - AMBIENT)
        + 0.15 * (s.water - AMBIENT)
        + 0.0045 * (s.wick - AMBIENT)
        - d.wax * FUEL_ENTHALPY
        + RADIANT_FRACTION * a.flame_w
        - (a.base_w - a.plume_base)
        + surface_loss(STAND_SKIN, 9., s.stand)
        + surface_loss(HOT_SKIN, 8., s.hot_wall);
    let boundary_work = a.pressure * MEMBRANE_AREA * a.link.dy * s.omega;
    close(stored + loss + boundary_work, a.flame_w, 1e-9);
}

#[test]
fn brake_removes_shaft_power_and_is_passive_in_both_directions() {
    let mut e = Engine::default();
    for omega in [-20., 20.] {
        e.s.omega = omega;
        e.set_load(0.);
        let unloaded = e.derivative(&e.s).omega;
        e.set_load(1.);
        let loaded = e.derivative(&e.s).omega;
        let inertia = INERTIA + MOVING_MASS * linkage(e.s.angle).dy.powi(2);
        close(
            (unloaded - loaded) * inertia * omega,
            e.load * omega.powi(2),
            1e-12,
        );
        assert!(e.load * omega.powi(2) > 0.);
    }
}
#[test]
fn ventilation_and_end_of_fuel_limit_the_flame() {
    let mut e = Engine::default();
    let power = e.sample().flame_w;
    e.set_inlet(0.08);
    assert!(e.sample().flame_w < 0.3 * power);
    e.set_inlet(0.);
    e.set_lit(true);
    assert_eq!(e.sample().flame_w, 0.);
    e.set_inlet(1.);
    e.set_lit(true);
    e.s.wax = BURN * STEP * 0.6;
    e.advance(0.1);
    assert_eq!(e.s.wax, 0.);
    e.set_lit(true);
    assert!(!e.lit);
}
#[test]
fn fixed_steps_and_controls_are_stable_at_different_display_rates() {
    let simulate = |hz| {
        let mut e = Engine::default();
        e.kick();
        e.kick();
        for _ in 0..hz * 3 {
            e.advance(1. / hz as f64);
        }
        e.s
    };
    let a = simulate(30);
    for hz in [60, 90, 144, 240] {
        let b = simulate(hz);
        close(a.angle, b.angle, 1e-10);
        close(a.hot_wall, b.hot_wall, 1e-10);
        close(a.wool, b.wool, 1e-12);
    }
}
#[test]
fn refined_steps_agree_on_preheated_cycles_and_cooling_under_brake() {
    let run = |substeps: usize| {
        let mut e = Engine::preheated();
        e.kick();
        let dt = STEP / substeps as f64;
        let mut turns = 0.;
        let mut last_crossing_work = 0.;
        let mut completed_turns = 0;
        let mut last_cycle_work = 0.;
        for _ in 0..30 * 2400 * substeps {
            let before = e.s;
            e.advance_step(dt);
            assert!(e.s.omega > 0.);
            let angle = (e.s.angle - before.angle).rem_euclid(TAU);
            turns += angle / TAU;
            if e.s.angle < before.angle {
                let fraction = (TAU - before.angle) / angle;
                let work = before.work_j + fraction * (e.s.work_j - before.work_j);
                last_cycle_work = work - last_crossing_work;
                last_crossing_work = work;
                completed_turns += 1;
            }
        }
        let rpm = turns * 2.; // 30 s of signed rotation
        let running_wall = e.s.hot_wall;
        e.set_lit(false);
        e.set_load(1.);
        for _ in 0..30 * 2400 * substeps {
            e.advance_step(dt);
        }
        assert!(completed_turns > 0);
        let mean_work = last_crossing_work / f64::from(completed_turns);
        println!(
            "STEP/{substeps}: {rpm:.3} rpm, {mean_work:.7} J/turn, {last_cycle_work:.7} J last turn"
        );
        (
            rpm,
            mean_work,
            running_wall,
            e.s.hot_wall,
            e.s.water,
            e.s.omega,
        )
    };
    let reference = run(4);
    assert!(reference.0 > 60. && reference.1 > 0.);
    for result in [run(1), run(2)] {
        close(result.0, reference.0, reference.0 * 0.02);
        close(result.1, reference.1, reference.1 * 0.01);
        close(result.2, reference.2, 0.1);
        close(result.3, reference.3, 0.1);
        close(result.4, reference.4, 0.1);
        close(result.5, reference.5, 0.02);
    }
}

#[test]
fn contact_reengagement_and_burnout_agree_across_step_sizes() {
    let run = |substeps| {
        let mut e = Engine::default();
        let stop = CHAMBER - WOOL_HEIGHT;
        e.s.wool = stop - 0.0001;
        e.s.wool_v = 0.6;
        e.s.wax = BURN * 0.0063;
        let dt = STEP / f64::from(substeps);
        let mut peak_contact: f64 = 0.;
        let mut taut_at = None;
        let mut dark_at = None;
        assert_eq!(e.sample().tension, 0.);
        for _ in 0..480 * substeps {
            e.advance_step(dt);
            peak_contact = peak_contact.max(e.s.wool - stop);
            if e.sample().tension > 0. {
                taut_at.get_or_insert(e.s.elapsed);
            }
            if !e.lit {
                dark_at.get_or_insert(e.s.elapsed);
            }
        }
        assert_eq!(e.s.wax, 0.);
        assert!(peak_contact > 0.);
        (peak_contact, taut_at.unwrap(), dark_at.unwrap())
    };
    let reference = run(4);
    for result in [run(1), run(2)] {
        close(result.0, reference.0, 0.00005); // 0.05 mm of stop penetration
        close(result.1, reference.1, 0.002);
        close(result.2, reference.2, STEP + 1e-10);
    }
}

#[test]
fn increasingly_small_steps_converge_in_free_motion() {
    let run = |n| {
        let mut e = Engine::default();
        e.kick();
        for _ in 0..n {
            e.s = e.next_state(0.012 / n as f64);
        }
        e.s
    };
    let coarse = run(30);
    let fine = run(60);
    let reference = run(480);
    assert!((fine.angle - reference.angle).abs() < (coarse.angle - reference.angle).abs() * 0.6);
    close(fine.omega, reference.omega, 0.005);
}

#[test]
fn dry_friction_is_passive_at_rest_and_through_reversal() {
    let simulate = |substeps: usize, bearing: f64, initial_speed: f64| {
        let mut e = Engine::default();
        e.params.bearing_dry = bearing;
        e.position_shaft(0.);
        e.set_lit(false);
        e.set_load(1.);
        e.s.omega = initial_speed;
        let mut reversed = false;
        let mut stuck = false;
        for _ in 0..120 * substeps {
            let mut free = e.clone();
            free.params.bearing_dry = 0.;
            let inertia = e.params.inertia + MOVING_MASS * e.sample().link.dy.powi(2);
            let torque = (free.rates().omega - e.rates().omega) * inertia;
            assert!(torque * e.s.omega >= -1e-16 && torque.abs() <= bearing + 1e-14);
            let loss = e.s.transfers.bearing;
            e.advance_step(STEP / substeps as f64);
            assert!(e.s.transfers.bearing >= loss);
            reversed |= e.s.omega * initial_speed < 0.;
            stuck |= e.s.omega == 0.;
        }
        (e.s.rotation, e.s.omega, reversed, stuck)
    };
    for (bearing, speed, reversal) in [(BEARING_DRY, 0.0001, true), (0.001, 0.0001, false)] {
        let reference = simulate(8, bearing, speed);
        assert!(
            if reversal { reference.2 } else { reference.3 },
            "bearing={bearing} outcome={reference:?}"
        );
        for n in [1, 2, 4] {
            let result = simulate(n, bearing, speed);
            close(result.0, reference.0, 2e-6);
            close(result.1, reference.1, 0.001);
        }
    }
}

#[test]
fn calibration_rejects_invalid_combinations_and_changes_observations() {
    let mut p = PhysicalParameters {
        cap_radius: BORE * 1.1,
        ..PhysicalParameters::default()
    };
    assert!(Engine::configured(p).is_err());
    p.cap_radius = CAP_RADIUS * 0.8;
    p.hot_capacity = 0.;
    assert!(Engine::configured(p).is_err());
    p.hot_capacity = CAP_HOT;
    p.bearing_dry = f64::NAN;
    assert!(Engine::configured(p).is_err());
    p.bearing_dry = 0.;
    let mut e = Engine::configured(p).unwrap();
    e.position_shaft(1.);
    assert_eq!(*e.parameters(), p);
    assert_eq!(
        e.sample().torque,
        (e.sample().pressure - ATM) * p.membrane_area() * e.sample().link.dy
    );
}
#[test]
fn resume_rejects_a_charge_that_leaves_the_thermal_domain_in_one_step() {
    let params = PhysicalParameters {
        gas_film: 400.,
        ..PhysicalParameters::default()
    };
    let mut motor = Engine::configured(params).unwrap();
    let ratio = 1001. / motor.sample().pressure;
    motor.s.energy *= ratio;
    motor.s.hot_moles *= ratio;
    motor.moles *= ratio;
    motor.s.hot_wall = 4000.;
    motor.s.cold_wall = 4000.;
    let checkpoint = motor.checkpoint();
    assert!((1000. ..1002.).contains(&motor.sample().pressure));
    motor.advance(STEP);
    assert!(motor.s.energy < 0. || motor.sample().gas_hot < 0. || motor.sample().gas_cold < 0.);
    assert_eq!(
        Engine::resume(params, checkpoint).unwrap_err(),
        "Checkpoint leaves the solver domain on the next step"
    );
}

#[test]
fn resume_rejects_a_thin_charge_that_survives_the_first_step() {
    let params = PhysicalParameters {
        gas_film: 400.,
        ..PhysicalParameters::default()
    };
    let mut engine = Engine::configured(params).unwrap();
    engine.s.hot_wall = 1000.;
    engine.s.cold_wall = 1000.;
    assert!(Engine::resume(params, engine.checkpoint()).is_ok());
    let ratio = 1001. / engine.sample().pressure;
    engine.s.energy *= ratio;
    engine.s.hot_moles *= ratio;
    engine.moles *= ratio;
    let checkpoint = engine.checkpoint();
    engine.advance(STEP);
    assert!(engine.sample().gas_cold > 0.);
    assert_eq!(
        Engine::resume(params, checkpoint).unwrap_err(),
        "Gas-cell thermal time scale is shorter than the solver step"
    );
}

#[test]
fn the_empty_jacket_and_ambient_refill_conserve_thermal_energy() {
    let mut engine = Engine::preheated();
    let wet = engine.checkpoint();
    let storage = engine.storage().thermal;
    let carried = WATER_CAPACITY * (wet.state.water - AMBIENT);
    engine.set_water_present(false);
    assert_eq!(engine.state().water, wet.state.water);
    assert!((storage - engine.storage().thermal - carried).abs() < 1e-9);
    assert_eq!(
        engine.state().transfers.rejected,
        wet.state.transfers.rejected + carried
    );
    let empty = *engine.state();
    engine.set_water_present(false);
    assert_eq!(empty, *engine.state());
    let mut filled = Engine::resume(*engine.parameters(), wet).unwrap();
    engine.advance(0.1);
    filled.advance(0.1);
    assert_ne!(engine.state().cold_wall, filled.state().cold_wall);
    let before_fill = engine.storage().thermal;
    let jacket = engine.state().water;
    engine.set_water_present(true);
    assert!((engine.storage().thermal - before_fill).abs() < 1e-9);
    assert!((engine.state().water - AMBIENT).abs() < (jacket - AMBIENT).abs());
    let refilled = *engine.state();
    engine.set_water_present(true);
    assert_eq!(refilled, *engine.state());
}
