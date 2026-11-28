use super::*;
pub(super) fn install(document: &Document, runtime: &Rc<RefCell<Runtime>>) -> Result<(), JsValue> {
    for id in ["kick", "light", "water-toggle", "brake", "air"] {
        let runtime = runtime.clone();
        on(
            &el(document, id)?,
            if matches!(id, "air" | "brake") {
                "input"
            } else {
                "click"
            },
            move |event| {
                let mut rt = runtime.borrow_mut();
                let input = event
                    .target()
                    .and_then(|n| n.dyn_into::<HtmlInputElement>().ok());
                rt.state.branch();
                match id {
                    "light" => {
                        let on = rt.state.experiment.reading().lit;
                        rt.state.experiment.light(!on);
                    }
                    "water-toggle" => {
                        let present = rt.state.experiment.reading().sample.water_present;
                        rt.state.experiment.water(!present);
                    }
                    "kick" => {
                        rt.state.experiment.kick();
                        rt.state.mode = PlaybackMode::Running;
                        rt.last_timestamp = None;
                    }
                    "brake" | "air" => {
                        if let Some(value) = input.and_then(|i| i.value().parse::<f64>().ok()) {
                            if id == "brake" {
                                rt.state.experiment.brake(value / 100.);
                            } else {
                                rt.state.experiment.inlet(value / 100.);
                            }
                        }
                    }
                    _ => {}
                }
                rt.invalidate();
            },
        )?;
    }
    for (id, action) in [("run", 0), ("step", 1), ("previous", 2), ("reset", 3)] {
        let runtime = runtime.clone();
        on(&el(document, id)?, "click", move |_| {
            let mut rt = runtime.borrow_mut();
            match action {
                0 => rt.state.toggle_run(),
                1 => rt.state.next(),
                2 => rt.state.previous(),
                _ => rt.state.reset(),
            };
            rt.invalidate();
            rt.last_timestamp = None;
            rt.announce(match action {
                0 => tr("state.changed"),
                1 => tr("state.advancing"),
                2 => tr("state.previous"),
                _ => tr("state.reset"),
            });
        })?;
    }
    Ok(())
}
