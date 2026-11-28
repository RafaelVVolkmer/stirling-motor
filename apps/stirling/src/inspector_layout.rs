//! Browser geometry for the fixed chart reader and scrollable card lists.
use wasm_bindgen::JsValue;
use web_sys::{Document, Element};

fn element(doc: &Document, id: &str) -> Result<Element, JsValue> {
    doc.get_element_by_id(id)
        .ok_or_else(|| JsValue::from_str(id))
}

pub(crate) fn apply(doc: &Document, height: f64, detail: bool) -> Result<(), JsValue> {
    let viewport = element(doc, "formula-scroll")?;
    let bounds = viewport.get_bounding_client_rect();
    let natural = bounds.width() / 660.;
    let svg = element(doc, "scene-panel")?;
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
    svg.set_attribute("height", &end.to_string())?;
    svg.set_attribute("viewBox", &format!("0 0 660 {end}"))?;
    viewport.set_attribute(
        "data-layout",
        if detail && end * natural <= bounds.height() + 1. {
            "fixed"
        } else {
            "scroll"
        },
    )
}
