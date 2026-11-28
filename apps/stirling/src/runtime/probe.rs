//! Inspect a measured sample without moving the engine or rebuilding its charts.
use super::*;

fn region(event: &Event) -> Option<Element> {
    event
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .closest("[data-probe]")
        .ok()?
}

fn number(node: &Element, name: &str) -> f64 {
    node.get_attribute(name)
        .and_then(|s| s.parse().ok())
        .unwrap_or_default()
}

pub(super) fn update(rt: &Runtime) -> Result<(), JsValue> {
    let Some(cursor) = rt.document.get_element_by_id("sample-probe") else {
        return Ok(());
    };
    let Some(target_time) = rt.probe else {
        return attr(&cursor, "visibility", "hidden");
    };
    let area = rt.document.query_selector("[data-probe]")?.unwrap();
    let history = rt.state.experiment.history_view();
    let (mut lo, mut hi) = (0, history.len() - 1);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if history[mid].state.elapsed < target_time {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    let mut i = lo;
    if i > 0
        && (history[i].state.elapsed - target_time).abs()
            > (history[i - 1].state.elapsed - target_time).abs()
    {
        i -= 1;
    }
    let r = &history[i];
    let key = area.get_attribute("data-probe").unwrap();
    let quantity = crate::quantities::get(&key).unwrap();
    let unit = if key == "pressure" {
        "kPa"
    } else {
        quantity.unit
    };
    let value = quantity
        .value(r)
        .map(|v| if key == "pressure" { v / 1000. } else { v });
    let min = number(&area, "data-x-min");
    let x = number(&area, "x")
        + number(&area, "width") * (r.state.elapsed - min) / (number(&area, "data-x-max") - min);
    let top = number(&area, "y");
    let h = number(&area, "height");
    let max = number(&area, "data-y-max");
    let y = top + h * (max - value.unwrap_or(max)) / (max - number(&area, "data-y-min"));
    let label = value.map_or_else(
        || tr("chart.undefined").into(),
        |v| crate::panels::sample_label(v, unit),
    );
    let label = format!("{} s · {label}", decimal(format!("{:.2}", r.state.elapsed)));
    attr(&area, "aria-valuenow", i.to_string())?;
    attr(&area, "aria-valuetext", &label)?;
    let line = cursor.query_selector("path")?.unwrap();
    attr(&line, "d", format!("M{x} {top}v{h}"))?;
    let dot = cursor.query_selector("circle")?.unwrap();
    attr(&dot, "cx", x.to_string())?;
    attr(&dot, "cy", y.to_string())?;
    attr(
        &dot,
        "display",
        if value.is_some() { "inline" } else { "none" },
    )?;
    let text = cursor.query_selector("text")?.unwrap();
    text.set_text_content(Some(&label));
    let size = number(&text, "font-size");
    let w = text
        .dyn_ref::<web_sys::SvgGraphicsElement>()
        .and_then(|e| e.get_b_box().ok())
        .map(|b| f64::from(b.width()))
        .filter(|w| *w > 0.)
        .unwrap_or_else(|| size * 0.58 * label.chars().count() as f64)
        + 18.;
    let left = (x + 9.).min(650. - w).max(4.);
    let y = (y - size * 2.5).max(top);
    let box_ = cursor.query_selector("rect")?.unwrap();
    for (key, v) in [("x", left), ("y", y), ("width", w), ("height", size * 2.)] {
        attr(&box_, key, v.to_string())?;
    }
    attr(&text, "x", (left + 9.).to_string())?;
    attr(&text, "y", (y + size * 1.32).to_string())?;
    attr(&cursor, "visibility", "visible")
}

pub(super) fn install(doc: &Document, runtime: &Rc<RefCell<Runtime>>) -> Result<(), JsValue> {
    let viewport = el(doc, "formula-scroll")?;
    for name in [
        "pointermove",
        "click",
        "focusin",
        "focusout",
        "pointerout",
        "keydown",
    ] {
        let rt = runtime.clone();
        on(&viewport, name, move |event| {
            let Some(area) = region(&event) else { return };
            let Ok(mut rt) = rt.try_borrow_mut() else {
                return;
            };
            let first = number(&area, "data-x-min");
            let last = number(&area, "data-x-max");
            rt.probe = match name {
                "pointerout" | "focusout" => None,
                "focusin" => Some(last),
                "keydown" => {
                    let Some(key) = event.dyn_ref::<KeyboardEvent>() else {
                        return;
                    };
                    let data = rt.state.experiment.history_view();
                    let i = (number(&area, "aria-valuenow") as usize).min(data.len() - 1);
                    let next = match key.key().as_str() {
                        "ArrowRight" | "ArrowUp" => Some((i + 1).min(data.len() - 1)),
                        "ArrowLeft" | "ArrowDown" => Some(i.saturating_sub(1)),
                        "Home" => Some(0),
                        "End" => Some(data.len() - 1),
                        "Escape" if rt.probe.is_some() => None,
                        _ => return,
                    };
                    event.prevent_default();
                    event.stop_propagation();
                    next.map(|i| data[i].state.elapsed)
                }
                _ => {
                    let Some(mouse) = event.dyn_ref::<web_sys::MouseEvent>() else {
                        return;
                    };
                    let rect = area.get_bounding_client_rect();
                    if rect.width() <= 0. {
                        return;
                    }
                    let f =
                        ((f64::from(mouse.client_x()) - rect.left()) / rect.width()).clamp(0., 1.);
                    Some(first + f * (last - first))
                }
            };
            if let Err(error) = update(&rt) {
                rt.report_error(error);
            }
        })?;
    }
    Ok(())
}
