//! Reproducible property fuzzing without a service or additional dependency.
use stirling_ranim::player::{Manifest, PlaybackMode, PlayerState};

#[test]
fn one_hundred_thousand_mixed_player_operations_stay_finite_and_bounded() {
    let mut player = PlayerState::new(Manifest::bundled().unwrap());
    let mut seed = 0xd1b5_4a32_d192_ed03_u64;
    for _ in 0..100_000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let value = f64::from_bits(seed);
        match seed % 10 {
            0 => player.toggle_run(),
            1 => player.next(),
            2 => player.previous(),
            3 => player.reset(),
            4 => player.seek_progress(value),
            5 => player.advance(value),
            6 => {
                player.speed = [0.5, 1., 1.5, 0., -1., f64::NAN, f64::INFINITY, f64::MAX]
                    [(seed >> 8) as usize % 8]
            }
            7 => player.selected = Some("flywheel".into()),
            8 => player.advance((seed % 1000) as f64 / 60.),
            _ => player.selected = None,
        }
        let request = player.request();
        assert!(request.elapsed_seconds.is_finite());
        assert!(request.elapsed_seconds >= 0.);
        assert!((0.0..=360.0).contains(&request.angle_deg));
        assert!(request.chapter < player.manifest.chapters.len());
        if player.mode == PlaybackMode::Paused {
            let time = player.experiment.reading().state.elapsed;
            player.advance(1. / 60.);
            assert_eq!(time, player.experiment.reading().state.elapsed);
        }
    }
}

#[test]
fn playback_at_different_refresh_rates_has_the_same_phase() {
    let mut expected = None::<f64>;
    for hz in [30, 60, 90, 120, 144, 240] {
        let mut player = PlayerState::new(Manifest::bundled().unwrap());
        player.toggle_run();
        for _ in 0..hz * 3 {
            player.advance(1. / hz as f64);
        }
        assert!(
            (player.angle() - *expected.get_or_insert(player.angle())).abs() < 1e-8,
            "{hz} Hz"
        );
        assert!((player.experiment.reading().state.elapsed - 0.15).abs() < 1e-9);
    }
}

#[test]
fn run_pause_and_resume_from_every_stage_at_each_speed() {
    let manifest = Manifest::bundled().unwrap();
    for stage in 0..manifest.chapters.len() {
        for (lit, inlet, brake) in [(true, 1., 0.), (false, 1., 0.), (true, 0.4, 0.8)] {
            let mut expected = None;
            for speed in [1., 0.05, 0.1, 0.25, 0.5, 1.5, 2.] {
                let mut player = PlayerState::new(manifest.clone());
                assert!(player.seek_chapter(stage));
                player.experiment.light(lit);
                player.experiment.inlet(inlet);
                player.experiment.brake(brake);
                let start = player.experiment.reading().state.elapsed;
                player.speed = speed;
                player.toggle_run();
                let mut forward_degrees = 0.;
                let mut last = player.angle();
                let frames = (60. / speed).round() as usize;
                for second in 0..3 {
                    for _ in 0..frames {
                        player.advance(1. / 60.);
                        let angle = player.angle();
                        forward_degrees += (angle - last + 180.).rem_euclid(360.) - 180.;
                        last = angle;
                    }
                    if second == 0 {
                        player.toggle_run();
                        let elapsed = player.experiment.reading().state.elapsed;
                        player.advance(3.);
                        assert_eq!(player.angle(), last);
                        assert_eq!(player.experiment.reading().state.elapsed, elapsed);
                        player.toggle_run();
                    }
                }
                let r = player.experiment.reading();
                assert!((r.state.elapsed - start - 3.).abs() < 1e-9);
                assert!(r.sample.pressure > 0. && r.sample.pressure.is_finite());
                assert!(r.sample.vh > 0. && r.sample.vc > 0.);
                assert_eq!(r.sample.flame_w > 0., lit);
                if lit && brake == 0. {
                    assert!(
                        forward_degrees > 360.,
                        "partida na etapa {stage}, {speed}×: {forward_degrees}°"
                    );
                }
                // Playback speed and a pause must preserve the complete trajectory.
                let result = [forward_degrees, r.state.omega, r.state.energy, r.state.wax];
                let reference = expected.get_or_insert(result);
                for (actual, expected) in result.iter().zip(reference.iter()) {
                    assert!((actual - expected).abs() < 1e-8, "etapa {stage}, {speed}×");
                }
                player.reset();
                assert!(player.guided);
                assert_eq!(player.mode, PlaybackMode::Paused);
                assert_eq!(player.angle(), 0.);
                assert_eq!(player.experiment.reading().state.elapsed, 0.);
            }
        }
    }
}

#[test]
fn physical_crossings_record_the_whole_experiment_and_resume_without_an_impulse() {
    use stirling_ranim::{experiment::csv_row, thermal::STEP};
    let mut p = PlayerState::new(Manifest::bundled().unwrap());
    let mut live = p.clone();
    live.speed = 1.;
    for index in 1..12 {
        live.next();
        while live.mode == PlaybackMode::Stepping {
            live.advance(0.05);
        }
        assert!(p.seek_chapter(index));
        let recorded = p.request();
        let reached = live.request();
        let target = p.manifest.chapters[index].angle.to_radians();
        assert!((target..target + 0.025).contains(&recorded.reading.state.rotation));
        assert_eq!(csv_row(&recorded.reading), csv_row(&reached.reading));
        assert_eq!(
            stirling_scene::Pose::from(&recorded.reading),
            stirling_scene::Pose::from(&reached.reading)
        );
        assert_eq!(
            recorded.elapsed_seconds,
            recorded.history.back().unwrap().state.elapsed
        );
        let mut branch = p.clone();
        branch.speed = 1.;
        branch.toggle_run();
        assert_eq!(
            csv_row(&branch.request().reading),
            csv_row(&recorded.reading)
        );
        branch.advance(STEP);
        assert_eq!(
            csv_row(&branch.request().reading),
            csv_row(&p.experiment.following())
        );
    }
}

#[test]
fn checkpoint_restores_controls_remainder_and_samples_after_history_rolls_over() {
    use stirling_ranim::{
        experiment::{Experiment, csv_row},
        thermal::STEP,
    };
    let mut run = Experiment::prepared();
    run.kick();
    run.brake(0.18);
    run.inlet(0.65);
    run.advance(25.4 * STEP);
    let mark = run.checkpoint();
    let mut original = run.clone();
    run.light(false);
    run.brake(1.);
    for _ in 0..32 {
        run.advance(1.);
    }
    run.restore(&mark);
    for dt in [0.61 * STEP, 37.4 * STEP, 0.3] {
        run.advance(dt);
        original.advance(dt);
        assert_eq!(csv_row(&run.reading()), csv_row(&original.reading()));
        assert_eq!(
            run.history().iter().map(csv_row).collect::<Vec<_>>(),
            original.history().iter().map(csv_row).collect::<Vec<_>>()
        );
    }
}

#[test]
fn unreached_event_preserves_the_unassisted_cold_trajectory() {
    use stirling_ranim::{
        experiment::{Experiment, csv_row},
        player::Initial,
    };
    let mut player = PlayerState::new(Manifest::bundled().unwrap());
    player.initial = Initial::Cold;
    player.reset();
    player.speed = 2.;
    let mut reference = Experiment::default();
    player.next();
    while player.mode == PlaybackMode::Stepping {
        player.advance(0.1);
    }
    let state = player.request();
    assert!(player.missed_event);
    assert!((state.elapsed_seconds - 3.).abs() < 0.001);
    reference.advance_events(1., |_, _, _| false);
    reference.advance(1.);
    reference.advance(1.);
    reference.advance(state.elapsed_seconds - 3. + 1e-12);
    assert_eq!(csv_row(&state.reading), csv_row(&reference.reading()));
}

#[test]
fn reading_panel_and_csv_agree_on_every_quantity_including_undefined_values() {
    use stirling_ranim::{
        catalog::catalog,
        experiment::{csv_header, csv_row},
        panels::inspector_svg,
        quantities::ALL,
    };
    let mut player = PlayerState::new(Manifest::bundled().unwrap());
    for stage in [0, 2, 11] {
        player.seek_chapter(stage);
        let read = player.request().reading;
        let csv = csv_row(&read);
        assert_eq!(csv_header().split(',').count(), ALL.len());
        let fields = csv.split(',').collect::<Vec<_>>();
        for (key, part) in &catalog().parts {
            player.selected = Some(key.clone());
            for (i, relation) in part.relations.iter().enumerate() {
                player.formula = Some(i);
                let req = player.request();
                let (svg, _) = inspector_svg(&req);
                let col = ALL
                    .iter()
                    .position(|q| q.key == relation.result.key)
                    .unwrap();
                let displayed = if relation.result.key == "pressure" {
                    (fields[col].parse::<f64>().unwrap() / 1000.).to_string()
                } else {
                    fields[col].to_owned()
                };
                if relation.result.key == "rotation" {
                    assert!(
                        svg.contains(&format!("data-result='rotation' data-value='{displayed}'"))
                    );
                    assert!(svg.contains("data-quantity='omega'"));
                    assert!(svg.contains(&format!(
                        "data-live-marker='current' data-value='{}'",
                        read.state.omega
                    )));
                } else {
                    assert!(svg.contains(&format!(
                        "data-live-marker='current' data-value='{displayed}'"
                    )));
                }
                assert!(
                    svg.find("data-carbon-icon='chevron--down'").unwrap()
                        < svg.find("data-chart=").unwrap()
                );
                assert!(svg.contains(&format!("data-time='{}'", read.state.elapsed)));
                assert_eq!(
                    stirling_scene::Pose::from(&req.reading),
                    stirling_scene::Pose::from(&read)
                );
            }
        }
    }
}

#[test]
fn imported_trial_recovers_stage_marks_across_reset_and_the_seam() {
    use stirling_ranim::experiment::Experiment;
    let mut direct = PlayerState::new(Manifest::bundled().unwrap());
    direct.seek_chapter(4);
    let mut imported = direct.clone();
    let file = direct.experiment.export_trial().unwrap();
    imported.import_experiment(Experiment::import_trial(&file).unwrap());
    assert!((150.0..151.).contains(&imported.angle()));
    for player in [&mut direct, &mut imported] {
        player.speed = 1.;
        player.toggle_run();
        for _ in 0..1000 {
            if player.angle() >= 250. {
                break;
            }
            player.advance(0.001);
        }
        assert!((250.0..252.).contains(&player.angle()));
        assert_eq!(player.chapter(), 7);
        player.previous();
        assert!((240.0..241.).contains(&player.angle()));
    }
    assert_eq!(
        direct.experiment.reading().state,
        imported.experiment.reading().state
    );
    imported.reset();
    assert_eq!(imported.chapter(), 4);
    assert!((150.0..151.).contains(&imported.angle()));
    assert!(!imported.can_previous());
    imported.next();
    imported.advance(1.);
    assert_eq!(imported.chapter(), 5);
    imported.previous();
    assert_eq!(imported.chapter(), 4);

    direct.seek_chapter(10);
    imported.import_experiment(
        Experiment::import_trial(&direct.experiment.export_trial().unwrap()).unwrap(),
    );
    for stage in [11, 1, 2] {
        imported.next();
        imported.advance(1.);
        assert_eq!(imported.chapter(), stage);
    }
    imported.previous();
    assert!((45.0..46.).contains(&imported.angle()));
    imported.previous();
    assert_eq!(imported.chapter(), 11);
    assert!(imported.angle() < 1.);
}
