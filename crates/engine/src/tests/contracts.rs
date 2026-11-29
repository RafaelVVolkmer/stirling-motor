use super::*;

#[test]
fn smooth_midpoint_has_second_order_global_error() {
    let mut engine = Engine::default();
    engine.kick();
    // Stay on the taut, forward-sliding branch over the entire interval.
    let run = |steps: usize| {
        let mut e = engine.clone();
        for _ in 0..steps {
            let dt = 0.001 / steps as f64;
            let mid = e.s.advance(&e.rates(), dt / 2.);
            for s in [mid, e.s] {
                let a = e.sample_at(&s);
                assert!(s.omega > 0. && a.tension > 0.);
                assert!(a.pressure > 0. && a.gas_hot > 0. && a.gas_cold > 0.);
            }
            e.advance_step(dt);
        }
        e.s.wool_v
    };
    let (a, b, c) = (run(8), run(16), run(32));
    let order = ((a - b).abs() / (b - c).abs()).log2();
    assert!((1.8..2.2).contains(&order), "observed order {order}");
}

#[test]
fn shaft_kinetic_energy_rate_equals_external_power() {
    for mass in [0.001, MOVING_MASS, 0.012] {
        let mut e = Engine::configured(PhysicalParameters {
            moving_mass: mass,
            ..Default::default()
        })
        .unwrap();
        e.set_load(0.3);
        for angle in [0.4, 2.3, 4.1] {
            e.position_shaft(angle);
            for speed in [-27., 12.] {
                e.s.omega = speed;
                let a = e.sample();
                let l = a.link;
                let d = e.rates();
                // Sum powers at their points of application in Cartesian coordinates.
                let membrane_v = l.dy * speed;
                let applied = (a.pressure - ATM) * e.params.membrane_area() * membrane_v
                    - (e.params.elastic_force(l.membrane) + mass * G) * membrane_v
                    - a.tension * l.rope_dy * speed
                    - d.transfers.bearing
                    - d.brake_j;
                let acceleration = l.ddy * speed.powi(2) + l.dy * d.omega;
                close(
                    e.params.inertia * speed * d.omega + mass * membrane_v * acceleration,
                    applied,
                    1e-11,
                );
            }
        }
    }
}

#[test]
fn regenerator_and_wall_films_on_both_flow_branches() {
    for ua in [0., 0.45, 2.] {
        let mut e = Engine::configured(PhysicalParameters {
            regenerator_ua: ua,
            wool_mass: 0.004,
            ..Default::default()
        })
        .unwrap();
        e.s.matrix += 24.;
        e.s.matrix_cold -= 12.;
        e.s.hot_wall += 30.;
        e.s.cold_wall -= 8.;
        for v in [-0.2, 0.2] {
            e.s.wool_v = v;
            let a = e.sample();
            let d = e.rates();
            let cp = (CV_R + 1.) * R;
            let capacity = 0.5 * e.params.wool_mass * STEEL_CP;
            let axial = 0.025 * (e.s.matrix - e.s.matrix_cold);
            let film_h = 0.035 * (e.s.matrix - a.gas_hot);
            let film_c = 0.035 * (e.s.matrix_cold - a.gas_cold);
            let adv_h = -capacity * d.matrix - film_h - axial;
            let adv_c = -capacity * d.matrix_cold - film_c + axial;
            assert!(d.hot_moles * v > 0.); // Fixed shaft, selected thermal states.
            let (donor, bed1, bed2, q1, q2) = if d.hot_moles > 0. {
                (a.gas_cold, e.s.matrix_cold, e.s.matrix, adv_c, adv_h)
            } else {
                (a.gas_hot, e.s.matrix, e.s.matrix_cold, adv_h, adv_c)
            };
            let mid = donor + q1 / (cp * d.hot_moles.abs());
            let out = mid + q2 / (cp * d.hot_moles.abs());
            for (inlet, bed, outlet) in [(donor, bed1, mid), (mid, bed2, out)] {
                assert!((inlet.min(bed) - 1e-10..=inlet.max(bed) + 1e-10).contains(&outlet));
                if ua == 0. {
                    close(outlet, inlet, 1e-10);
                }
            }
            close(
                d.energy + capacity * (d.matrix + d.matrix_cold),
                a.gas_wall_w.iter().sum(),
                1e-10,
            );
            for (q, wall, gas) in [
                (a.gas_wall_w[0], e.s.hot_wall, a.gas_hot),
                (a.gas_wall_w[1], e.s.cold_wall, a.gas_cold),
            ] {
                assert!(q * (1. / gas - 1. / wall) >= 0.);
            }
        }
    }
}

#[test]
fn signed_water_events_close_above_and_below_ambient() {
    for initial_water in [274., AMBIENT, 368.] {
        let mut e = Engine::configured(PhysicalParameters {
            initial_water,
            ..Default::default()
        })
        .unwrap();
        let stored = e.storage().thermal;
        e.set_water_present(false);
        let carried = WATER_CAPACITY * (initial_water - AMBIENT);
        close(e.state().transfers.rejected, carried, 1e-10);
        close(e.storage().thermal + carried, stored, 1e-9);
        let empty = e.storage().thermal;
        e.set_water_present(true);
        close(
            e.state().water,
            (JACKET_CAPACITY * initial_water + WATER_CAPACITY * AMBIENT) / BATH_CAPACITY,
            1e-10,
        );
        close(e.storage().thermal, empty, 1e-9);
    }
}

#[test]
fn combustion_air_and_heat_sources_match_independent_limits() {
    for inlet in [0., 0.03, 0.6, 1.] {
        let mut e = Engine::default();
        e.set_inlet(inlet);
        for wick in [390., 460., 520.] {
            for plume in [AMBIENT, AMBIENT + 60.] {
                e.s.wick = wick;
                e.s.plume = plume;
                let a = e.sample();
                let bank = VENTS as f64 * std::f64::consts::PI * VENT_RADIUS.powi(2);
                let opening = if inlet == 0. {
                    0.
                } else {
                    1. / (bank.recip().powi(2) + (inlet * bank).recip().powi(2)).sqrt()
                };
                let buoyancy = 2. * G * CANDLE_FOOT.abs() * (plume - AMBIENT) / plume;
                let air = opening * 0.62 * 1.19 * 0.16_f64.hypot(buoyancy.sqrt());
                close(a.air_flow, air, 1e-16);
                let burn = (0.232 * air / 3.46)
                    .min(e.params.burn_rate * ((wick - 400.) / 120.).clamp(0., 1.));
                let flame = 0.97 * PCI * burn;
                close(a.flame_w, flame, 1e-11);
                let gap = -CANDLE_FOOT - a.wax_height;
                let height = (0.042 * (burn / e.params.burn_rate).powf(0.4)).min(gap);
                close(a.flame_height, height, 1e-14);
                // Fraction of isotropic emission in a cone subtended by the base.
                let half_angle = BORE.atan2(gap - height / 2.);
                let captured = (half_angle / 2.).sin().powi(2);
                close(
                    a.base_w,
                    30. * AREA * (plume - e.s.hot_wall)
                        + captured * 0.65 * RADIANT_FRACTION * flame,
                    1e-10,
                );
            }
        }
    }
}

#[test]
fn individual_losses_and_control_jumps_have_the_expected_energy() {
    let mut e = Engine::default();
    e.s.angle = 0.67;
    for speed in [-7., 0., 12., 100.] {
        e.s.omega = speed;
        let before = e.storage().shaft;
        let handle = e.s.transfers.handle;
        e.kick();
        close(
            e.storage().shaft - before,
            e.s.transfers.handle - handle,
            1e-12,
        );
    }
    e.set_lit(false);
    e.s.wick = AMBIENT;
    let before = e.storage().thermal;
    e.set_lit(true);
    close(e.storage().thermal - before, e.s.transfers.ignition, 1e-10);
    let l = e.sample().link;
    for position in [
        -0.001,
        l.rope_floor - 0.001,
        l.rope_floor + 0.001,
        CHAMBER - WOOL_HEIGHT + 0.001,
    ] {
        for velocity in [-0.9, 0., 0.9] {
            e.s.wool = position;
            e.s.wool_v = velocity;
            let losses = e.rates().transfers;
            let (x, stop) = mechanism::contact(&e.s);
            let slip = l.rope_dy * e.s.omega - velocity;
            for (stored_rate, applied, loss) in [
                (
                    NYLON_K * (l.rope_floor - position).max(0.) * slip,
                    -e.sample().tension * slip,
                    losses.nylon,
                ),
                (4000. * x * velocity, stop * velocity, losses.contact),
                (0., -0.022 * velocity.powi(2), losses.drag),
            ] {
                assert!(loss >= -1e-12);
                close(stored_rate + applied + loss, 0., 1e-11);
            }
        }
    }
}

#[test]
fn isolated_regenerator_matches_exponential_beds_and_zero_flow() {
    let mut e = Engine::default();
    let mut a = e.sample();
    a.gas_hot = AMBIENT;
    a.gas_cold = AMBIENT;
    a.gas_wall_w = [0.; 2];
    let zero = gas::rates(&e.s, &a, 0.);
    assert_eq!(
        [zero.hot_moles, zero.energy, zero.matrix, zero.matrix_cold],
        [0.; 4]
    );
    e.s.matrix += 30.;
    e.s.matrix_cold -= 10.;
    let bed_capacity = 0.5 * e.params.wool_mass * STEEL_CP;
    let axial = 0.025 * (e.s.matrix - e.s.matrix_cold);
    // Offset conductive film heat at each wall. The only demand for
    // enthalpy transfer now comes from displacer volume sweeping at fixed p.
    let films = [
        0.035 * (e.s.matrix - AMBIENT),
        0.035 * (e.s.matrix_cold - AMBIENT),
    ];
    a.gas_wall_w = [-films[0], -films[1]];
    for v in [-0.2, 0.2] {
        e.s.wool_v = v;
        for ua in [0., 0.45, 2.] {
            a.parameters.regenerator_ua = ua;
            let result = gas::rates(&e.s, &a, 0.);
            let capacity_rate = (CV_R + 1.) * a.pressure * AREA * v.abs() / AMBIENT;
            let attenuation = (-ua / capacity_rate).exp();
            let bed = [e.s.matrix, e.s.matrix_cold];
            let q = [
                -bed_capacity * result.matrix - films[0] - axial,
                -bed_capacity * result.matrix_cold - films[1] + axial,
            ];
            let mut inlet = AMBIENT;
            for face in if v > 0. { [1, 0] } else { [0, 1] } {
                let expected = bed[face] + (inlet - bed[face]) * attenuation;
                let outlet = inlet + q[face] / ((CV_R + 1.) * R * result.hot_moles.abs());
                close(outlet, expected, 1e-10);
                inlet = outlet;
            }
        }
    }
}

#[test]
fn jacket_wall_balances_close_in_both_fill_modes() {
    for temperature in [274., 368.] {
        let mut e = Engine::configured(PhysicalParameters {
            initial_water: temperature,
            ..Default::default()
        })
        .unwrap();
        e.s.hot_wall += 27.;
        e.s.cold_wall += 6.;
        for present in [true, false] {
            e.set_water_present(present);
            let a = e.sample();
            let d = e.rates();
            let conductance = if present { 320. } else { 8. } * COLD_SKIN;
            let jacket = conductance * (e.s.cold_wall - e.s.water);
            let axial =
                185. * (TAU * BORE * WALL) / (CHAMBER / 2.) * (e.s.hot_wall - e.s.cold_wall);
            close(
                CAP_COLD * d.cold_wall + jacket + a.gas_wall_w[1],
                axial,
                1e-10,
            );
            let capacity = JACKET_CAPACITY + if present { WATER_CAPACITY } else { 0. };
            close(
                capacity * d.water + 0.15 * (e.s.water - AMBIENT),
                jacket,
                1e-10,
            );
        }
    }
}

#[test]
fn elastic_force_matches_the_gradient_of_stored_energy() {
    let mut e = Engine::configured(PhysicalParameters {
        membrane_preload: -0.13,
        membrane_cubic: 4.2e5,
        ..Default::default()
    })
    .unwrap();
    for angle in [0.4, 1.3, 2.4, 4.6] {
        e.position_shaft(angle);
        let l = e.sample().link;
        let h = 1e-5;
        e.s.angle = angle + h;
        let high = e.storage().membrane;
        e.s.angle = angle - h;
        let low = e.storage().membrane;
        close(
            (high - low) / (2. * h),
            e.params.elastic_force(l.membrane) * l.dy,
            1e-11,
        );
    }
}

#[test]
fn sealing_reposition_and_charge_scaling_match_the_isothermal_law() {
    let mut e = Engine::default();
    let n = e.charge_mol();
    for angle in [0., 1., 2.5, 5.] {
        e.position_shaft(angle);
        let sample = e.sample();
        close(
            sample.pressure,
            n * R * AMBIENT / (sample.vh + sample.vc),
            1e-8,
        );
        close(sample.gas_hot, AMBIENT, 1e-10);
        close(sample.gas_cold, AMBIENT, 1e-10);
        let mut double = e.clone();
        double.moles *= 2.;
        double.s.hot_moles *= 2.;
        double.s.energy *= 2.;
        let a = double.sample();
        close(a.pressure, 2. * sample.pressure, 1e-8);
        close(a.gas_hot, sample.gas_hot, 1e-10);
        close(a.gas_cold, sample.gas_cold, 1e-10);
        assert_eq!(e.charge_mol(), n);
    }
}
