//! Browser geometry for the fixed chart reader and scrollable card lists.
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element, SvgElement};

fn element(doc: &Document, id: &str) -> Result<Element, JsValue> {
    doc.get_element_by_id(id)
        .ok_or_else(|| JsValue::from_str(id))
}

pub(crate) fn apply(doc: &Document, height: f64, detail: bool) -> Result<(), JsValue> {
    let viewport = element(doc, "formula-scroll")?;
    viewport.set_attribute("data-layout", if detail { "fixed" } else { "scroll" })?;
    let bounds = viewport.get_bounding_client_rect();
    let natural = bounds.width() / 660.;
    if natural <= 0. || bounds.height() <= 0. {
        return Ok(());
    }
    let svg: SvgElement = element(doc, "scene-panel")?.dyn_into()?;
    let diagram = svg.query_selector("#torque-illustration")?;
    let separate = detail && height * natural > bounds.height() + 1. && diagram.is_some();
    let toggle = element(doc, "diagram-toggle")?;
    let end = if separate {
        toggle.remove_attribute("hidden")?;
        let top = diagram
            .and_then(|d| d.get_attribute("data-top"))
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(height);
        element(doc, "diagram-view")?
            .set_attribute("viewBox", &format!("0 {top} 660 {}", height - top))?;
        top
    } else {
        toggle.set_attribute("hidden", "")?;
        height
    };
    let style = svg.style();
    if detail {
        let scale = natural.min(bounds.height() / end);
        style.set_property(
            "transform",
            &format!(
                "translateX({}px) scale({})",
                (bounds.width() - scale * 660.) / 2.,
                scale / natural
            ),
        )?;
    } else {
        style.remove_property("transform")?;
    }
    if separate {
        style.set_property(
            "clip-path",
            &format!("inset(0 0 {}px 0)", (height - end) * natural),
        )?;
    } else {
        style.remove_property("clip-path")?;
    }
    Ok(())
}

// Keep the visible siblings in place while the selected card moves into the reader.
pub(crate) fn capture(
    doc: &Document,
    index: Option<usize>,
) -> Result<Option<(Element, f64)>, JsValue> {
    let Some(index) = index else { return Ok(None) };
    if web_sys::window()
        .unwrap()
        .match_media("(prefers-reduced-motion: reduce)")?
        .is_some_and(|m| m.matches())
    {
        return Ok(None);
    }
    let root = element(doc, "scene-panel")?;
    let Some(card) = root.query_selector(&format!("[data-formula='{index}']"))? else {
        return Ok(None);
    };
    let viewport = element(doc, "formula-scroll")?;
    let bounds = viewport.get_bounding_client_rect();
    let ghost = root.clone_node_with_deep(true)?.dyn_into::<Element>()?;
    ghost.remove_attribute("id")?;
    ghost.set_attribute("aria-hidden", "true")?;
    ghost.set_attribute("inert", "")?;
    ghost.set_attribute("class", "departing-equations")?;
    ghost.set_attribute(
        "style",
        &format!(
            "top:{}px;height:{}px",
            -viewport.scroll_top(),
            root.get_bounding_client_rect().height()
        ),
    )?;
    if let Some(selected) = ghost.query_selector(&format!("[data-formula='{index}']"))? {
        selected.remove();
    }
    for node in ghost.query_selector_all("[data-formula]")?.values() {
        let row = node?.dyn_into::<Element>()?;
        for attr in ["data-formula", "role", "tabindex", "aria-label"] {
            row.remove_attribute(attr)?;
        }
    }
    for node in ghost.query_selector_all("[id]")?.values() {
        node?.dyn_into::<Element>()?.remove_attribute("id")?;
    }
    Ok(Some((
        ghost,
        card.get_bounding_client_rect().top() - bounds.top(),
    )))
}

pub(crate) fn animate(doc: &Document, ghost: Element, offset: f64) -> Result<(), JsValue> {
    let viewport = element(doc, "formula-scroll")?;
    let card = element(doc, "scene-panel")?.query_selector("[data-formula='all']")?;
    let Some(card) = card else { return Ok(()) };
    let scale = element(doc, "scene-panel")?
        .get_bounding_client_rect()
        .width()
        / 660.;
    if scale <= 0. {
        return Ok(());
    }
    let delta = (offset + viewport.get_bounding_client_rect().top()
        - card.get_bounding_client_rect().top())
        / scale;
    viewport
        .dyn_ref::<web_sys::HtmlElement>()
        .unwrap()
        .style()
        .set_property("--card-offset", &format!("{delta}px"))?;
    viewport.append_child(&ghost)?;
    viewport.set_attribute("data-opening", "true")?;
    let cleanup = wasm_bindgen::closure::Closure::once_into_js(move || {
        ghost.remove();
        if viewport
            .query_selector(".departing-equations")
            .ok()
            .flatten()
            .is_none()
        {
            let _ = viewport.remove_attribute("data-opening");
        }
    });
    web_sys::window()
        .unwrap()
        .set_timeout_with_callback_and_timeout_and_arguments_0(cleanup.unchecked_ref(), 400)?;
    Ok(())
}
