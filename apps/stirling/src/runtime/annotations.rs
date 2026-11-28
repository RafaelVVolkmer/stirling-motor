//! Screen annotations share one SVG above the engine and the inspector.
use super::*;
use std::fmt::Write;
use web_sys::PointerEvent;

const SVG: &str = "http://www.w3.org/2000/svg";
type Point = (f64, f64);

#[derive(Clone, Copy)]
enum Tool {
    Pen,
    Circle,
    Square,
    Line,
    Arrow,
}

struct Stroke {
    pointer: i32,
    tool: Tool,
    path: Element,
    start: Point,
    last: Point,
    freehand: String,
}

impl Stroke {
    fn update(&mut self, point: Point) -> Result<(), JsValue> {
        let (x, y) = self.start;
        let (u, v) = point;
        let (dx, dy) = (u - x, v - y);
        let line = || format!("M{x:.2} {y:.2} L{u:.2} {v:.2}");
        let geometry = match self.tool {
            Tool::Pen => {
                if point != self.last {
                    write!(self.freehand, " L{u:.2} {v:.2}").unwrap();
                }
                self.last = point;
                return self.path.set_attribute("d", &self.freehand);
            }
            Tool::Line => line(),
            Tool::Arrow => {
                let length = dx.hypot(dy);
                if length < 1. {
                    line()
                } else {
                    let head = 12_f64.min(length * 0.4);
                    let (a, b) = (head * dx / length, head * dy / length);
                    let (lx, ly) = (u - a + b * 0.5, v - b - a * 0.5);
                    let (rx, ry) = (u - a - b * 0.5, v - b + a * 0.5);
                    format!(
                        "{} M{lx:.2} {ly:.2} L{u:.2} {v:.2} L{rx:.2} {ry:.2}",
                        line()
                    )
                }
            }
            Tool::Circle | Tool::Square => {
                let size = dx.abs().max(dy.abs());
                let (w, h) = (size.copysign(dx), size.copysign(dy));
                if matches!(self.tool, Tool::Square) {
                    format!("M{x:.2} {y:.2} h{w:.2} v{h:.2} h{:.2} Z", -w)
                } else {
                    let r = size * 0.5;
                    let (left, mid) = (x.min(x + w), y + h * 0.5);
                    format!(
                        "M{left:.2} {mid:.2} a{r:.2} {r:.2} 0 1 0 {size:.2} 0 a{r:.2} {r:.2} 0 1 0 {:.2} 0 Z",
                        -size
                    )
                }
            }
        };
        self.last = point;
        self.path.set_attribute("d", &geometry)
    }
}

pub(super) struct Drawing {
    layer: Element,
    palette: Element,
    toggle: Element,
    undo: HtmlButtonElement,
    clear: HtmlButtonElement,
    extent: Option<Point>,
    stroke: Option<Stroke>,
    tool: Tool,
    ink: String,
}

impl Drawing {
    fn active(&self) -> bool {
        self.layer.has_attribute("data-active")
    }

    fn cancel_stroke(&mut self) {
        if let Some(stroke) = self.stroke.take() {
            stroke.path.remove();
            let _ = self.layer.release_pointer_capture(stroke.pointer);
        }
    }

    fn set_active(&mut self, active: bool) -> Result<(), JsValue> {
        self.cancel_stroke();
        self.toggle
            .set_attribute("aria-pressed", if active { "true" } else { "false" })?;
        if active {
            self.layer.set_attribute("data-active", "")?;
            self.palette.remove_attribute("hidden")
        } else {
            self.layer.remove_attribute("data-active")?;
            self.palette.set_attribute("hidden", "")
        }
    }

    fn point(&mut self, event: &PointerEvent) -> Result<Point, JsValue> {
        let bounds = self.layer.get_bounding_client_rect();
        let (width, height) = (bounds.width(), bounds.height());
        // Keep circles round across viewport and fullscreen changes. Invert
        // the SVG's default xMidYMid meet transform for subsequent gestures.
        let (w, h) = if let Some(extent) = self.extent {
            extent
        } else {
            if width <= 0. || height <= 0. {
                return Err(err("Empty drawing viewport"));
            }
            self.layer
                .set_attribute("viewBox", &format!("0 0 {width} {height}"))?;
            self.extent = Some((width, height));
            (width, height)
        };
        let scale = (width / w).min(height / h);
        Ok((
            (f64::from(event.client_x()) - bounds.left() - (width - w * scale) / 2.) / scale,
            (f64::from(event.client_y()) - bounds.top() - (height - h * scale) / 2.) / scale,
        ))
    }

    fn pointer(&mut self, event: &PointerEvent) -> Result<(), JsValue> {
        if !self.active() {
            return Ok(());
        }
        let id = event.pointer_id();
        let kind = event.type_();
        if kind == "pointerdown" {
            if self.stroke.is_some() || event.button() != 0 {
                return Ok(());
            }
            let start = self.point(event)?;
            let path = self
                .layer
                .owner_document()
                .unwrap()
                .create_element_ns(Some(SVG), "path")?;
            path.set_attribute("stroke", &self.ink)?;
            path.set_attribute("vector-effect", "non-scaling-stroke")?;
            self.layer.set_pointer_capture(id)?;
            self.layer.append_child(&path)?;
            self.stroke = Some(Stroke {
                pointer: id,
                tool: self.tool,
                path,
                start,
                last: start,
                freehand: format!("M{:.2} {:.2} l0.01 0", start.0, start.1),
            });
        }
        if !self.stroke.as_ref().is_some_and(|s| s.pointer == id) {
            return Ok(());
        }
        if matches!(kind.as_str(), "pointercancel" | "lostpointercapture") {
            self.cancel_stroke();
        } else {
            event.prevent_default();
            let point = self.point(event)?;
            let stroke = self.stroke.as_mut().unwrap();
            stroke.update(point)?;
            if kind == "pointerup" {
                if stroke.start == point && !matches!(stroke.tool, Tool::Pen) {
                    stroke.path.remove();
                }
                self.stroke = None;
                self.buttons();
            }
        }
        Ok(())
    }

    fn buttons(&self) {
        let empty = self.layer.last_element_child().is_none();
        self.undo.set_disabled(empty);
        self.clear.set_disabled(empty);
    }

    fn erase(&mut self, all: bool) {
        self.cancel_stroke();
        if all {
            self.layer.set_text_content(None);
        } else if let Some(last) = self.layer.last_element_child() {
            last.remove();
        }
        if self.layer.last_element_child().is_none() {
            self.extent = None;
        }
        self.buttons();
    }

    pub(super) fn key(&mut self, event: &KeyboardEvent) -> bool {
        if !self.active() {
            return false;
        }
        if event.key() == "Escape" {
            event.prevent_default();
            let _ = self.set_active(false);
            let _ = self.toggle.unchecked_ref::<web_sys::HtmlElement>().focus();
        } else if (event.ctrl_key() || event.meta_key()) && event.key().eq_ignore_ascii_case("z") {
            event.prevent_default();
            self.erase(false);
        }
        true
    }
}

pub(super) fn install(document: &Document) -> Result<Rc<RefCell<Drawing>>, JsValue> {
    let layer = el(document, "draw-layer")?;
    let palette = el(document, "draw-palette")?;
    let toggle = el(document, "draw-toggle")?;
    let drawing = Rc::new(RefCell::new(Drawing {
        layer: layer.clone(),
        palette: palette.clone(),
        toggle: toggle.clone(),
        undo: el(document, "draw-undo")?.dyn_into()?,
        clear: el(document, "draw-clear")?.dyn_into()?,
        extent: None,
        stroke: None,
        tool: Tool::Pen,
        ink: palette
            .query_selector("[data-ink][aria-pressed='true']")?
            .unwrap()
            .get_attribute("data-ink")
            .unwrap(),
    }));
    let state = drawing.clone();
    let page = document.clone();
    on(&toggle, "click", move |_| {
        let mut state = state.borrow_mut();
        let active = !state.active();
        for id in ["cycle-menu", "settings-menu", "export-menu"] {
            if let Ok(menu) = el(&page, id) {
                let _ = menu.remove_attribute("open");
            }
        }
        let _ = state.set_active(active);
    })?;
    for id in [
        "cycle-toggle",
        "settings-toggle",
        "export-toggle",
        "import-toggle",
    ] {
        let state = drawing.clone();
        on(&el(document, id)?, "click", move |_| {
            let _ = state.borrow_mut().set_active(false);
        })?;
    }
    for name in [
        "pointerdown",
        "pointermove",
        "pointerup",
        "pointercancel",
        "lostpointercapture",
    ] {
        let state = drawing.clone();
        on(&layer, name, move |event| {
            if let Some(pointer) = event.dyn_ref::<PointerEvent>()
                && let Err(error) = state.borrow_mut().pointer(pointer)
            {
                web_sys::console::warn_1(&error);
            }
        })?;
    }
    let state = drawing.clone();
    on(&palette.clone(), "click", move |event| {
        let Some(button) = event
            .target()
            .and_then(|e| e.dyn_into::<Element>().ok())
            .and_then(|e| e.closest("button").ok().flatten())
        else {
            return;
        };
        let mut state = state.borrow_mut();
        let marker = if let Some(tool) = button.get_attribute("data-tool") {
            state.tool = match tool.as_str() {
                "pen" => Tool::Pen,
                "circle" => Tool::Circle,
                "rect" => Tool::Square,
                "line" => Tool::Line,
                "arrow" => Tool::Arrow,
                _ => return,
            };
            "data-tool"
        } else if let Some(ink) = button.get_attribute("data-ink") {
            state.ink = ink;
            "data-ink"
        } else {
            match button.id().as_str() {
                "draw-undo" => state.erase(false),
                "draw-clear" => state.erase(true),
                _ => {}
            }
            return;
        };
        if let Ok(Some(old)) = palette.query_selector(&format!("[{marker}][aria-pressed='true']")) {
            let _ = old.set_attribute("aria-pressed", "false");
        }
        let _ = button.set_attribute("aria-pressed", "true");
    })?;
    Ok(drawing)
}
