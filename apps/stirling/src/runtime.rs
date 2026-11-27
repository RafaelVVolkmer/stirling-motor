use crate::interaction::Polyline;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::rc::Rc;
use stirling_lesson::i18n::{decimal, message, tr};
use stirling_lesson::playback::*;
use stirling_scene::interaction::Interaction;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    Document, Element, Event, HtmlButtonElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent,
};

const NS: &str = "http://www.w3.org/2000/svg";

struct PartNodes {
    hit: Element,
    closed: Element,
    open: Element,
    label: Element,
    leader: Element,
}
struct SelectionNodes {
    group: Element,
    outline: Element,
    leader: Element,
    cd: Element,
    cd_zero: Element,
    cd_arc: Element,
    cd_radius: Element,
    cd_point: Element,
    cd_name: Element,
    cd_zero_name: Element,
}
struct Overlay {
    data: Interaction,
    nodes: BTreeMap<String, PartNodes>,
    selected: SelectionNodes,
    initialized: bool,
    previous_selection: Option<String>,
    previous_angle: Option<(f64, f64)>,
    cutaway: bool,
}

type FrameCallback = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
struct Runtime {
    state: PlayerState,
    document: Document,
    render: Box<dyn FnMut(RenderRequest) -> Result<(), JsValue>>,
    overlay: Overlay,
    dirty: bool,
    last_timestamp: Option<f64>,
    last_story: Option<(bool, Option<usize>)>,
    panel_width: i32,
    cutaway: bool,
    last_controls: Option<(PlaybackMode, bool, usize, bool, Option<usize>)>,
    frame_callback: Option<FrameCallback>,
    frame_pending: bool,
}

#[derive(Clone)]
pub(crate) struct UiHandle {
    runtime: Rc<RefCell<Runtime>>,
}

fn close_menu(document: &Document, menu: &str, toggle: &str) -> bool {
    let Ok(node) = el(document, menu) else {
        return false;
    };
    if node.get_attribute("open").is_none() {
        return false;
    }
    let _ = node.remove_attribute("open");
    if let Ok(summary) = el(document, toggle)
        && let Some(element) = summary.dyn_ref::<web_sys::HtmlElement>()
    {
        let _ = element.focus();
    }
    true
}
fn err(text: impl AsRef<str>) -> JsValue {
    JsValue::from_str(text.as_ref())
}
fn el(doc: &Document, id: &str) -> Result<Element, JsValue> {
    doc.get_element_by_id(id)
        .ok_or_else(|| err(format!("Elemento ausente: {id}")))
}
fn attr(node: &Element, key: &str, value: impl AsRef<str>) -> Result<(), JsValue> {
    node.set_attribute(key, value.as_ref())
}
fn svg(
    doc: &Document,
    tag: &str,
    attrs: &[(&str, String)],
    parent: &Element,
) -> Result<Element, JsValue> {
    let node = doc.create_element_ns(Some(NS), tag)?;
    for (key, value) in attrs {
        attr(&node, key, value)?;
    }
    parent.append_child(&node)?;
    Ok(node)
}
fn show(node: &Element, visible: bool) -> Result<(), JsValue> {
    if visible {
        node.remove_attribute("display")
    } else {
        attr(node, "display", "none")
    }
}
fn fmt_path(a: &[[f64; 2]], b: &[[f64; 2]], fraction: f64, closed: bool, tip_dy: f64) -> String {
    let mut text = String::with_capacity(a.len() * 22 + 3);
    for (i, p) in a.iter().enumerate() {
        let q = b.get(i).unwrap_or(p);
        let _ = write!(
            text,
            "{}{:0.3},{:0.3} ",
            if i == 0 { 'M' } else { 'L' },
            p[0] + (q[0] - p[0]) * fraction,
            p[1] + (q[1] - p[1]) * fraction + if i + 1 == a.len() { tip_dy } else { 0. }
        );
    }
    if closed {
        text.push('Z');
    }
    text
}
fn paths(a: &[Polyline], b: &[Polyline], fraction: f64, closed: Option<bool>) -> String {
    let mut result = String::new();
    for (i, path) in a.iter().enumerate() {
        if closed.is_none_or(|v| path.closed == v) {
            let next = b.get(i).map_or(path, |p| p);
            result.push_str(&fmt_path(
                &path.points,
                &next.points,
                fraction,
                path.closed,
                0.,
            ));
        }
    }
    result
}

fn exterior_visible(key: &str) -> bool {
    !matches!(key, "gas" | "displacer")
}
fn clip_part(node: &Element, key: &str, cutaway: bool) -> Result<(), JsValue> {
    match (cutaway, key) {
        (false, "wires" | "piston" | "cap" | "nylon") => {
            attr(node, "clip-path", "url(#red-window)")
        }
        (false, "candle") => attr(node, "clip-path", "url(#stand-openings)"),
        _ => node.remove_attribute("clip-path"),
    }
}

impl Overlay {
    fn new(doc: &Document, data: Interaction) -> Result<Self, JsValue> {
        if data.parts.len() != 14 || data.frames.len() < 2 {
            return Err(err("Mapa de peças incompleto"));
        }
        let root = el(doc, "engine-interaction")?;
        let defs = svg(doc, "defs", &[], &root)?;
        let window = fmt_path(&data.red_window, &[], 0., true, 0.);
        let lower_mask = data
            .exterior_parts
            .get("lower_shell")
            .map(|p| paths(&p.hit, &p.hit, 0., Some(true)))
            .unwrap_or_default();
        for (id, path) in [
            ("red-window", window),
            ("stand-openings", format!("M0 0H1600V900H0Z{lower_mask}")),
        ] {
            let clip = svg(doc, "clipPath", &[("id", id.into())], &defs)?;
            svg(
                doc,
                "path",
                &[("d", path), ("clip-rule", "evenodd".into())],
                &clip,
            )?;
        }
        let baseline = svg(doc, "g", &[("class", "baseline-labels".into())], &root)?;
        let hits = svg(doc, "g", &[("aria-hidden", "true".into())], &root)?;
        let group = svg(
            doc,
            "g",
            &[
                ("class", "selection-graphics".into()),
                ("aria-hidden", "true".into()),
            ],
            &root,
        )?;
        let outline = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#78a9ff".into()),
                ("stroke-width", "2.4".into()),
                ("stroke-linejoin", "round".into()),
            ],
            &group,
        )?;
        let leader = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#78a9ff".into()),
                ("stroke-width", "1.8".into()),
                ("marker-end", "url(#selected-arrow)".into()),
            ],
            &group,
        )?;
        let cd = svg(
            doc,
            "g",
            &[("data-cd-angle-overlay", "true".into())],
            &group,
        )?;
        let cd_zero = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#c6c6c6".into()),
                ("stroke-opacity", "0.55".into()),
                ("stroke-width", "1".into()),
                ("stroke-dasharray", "3 3".into()),
            ],
            &cd,
        )?;
        let cd_arc = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#78a9ff".into()),
                ("stroke-opacity", "0.7".into()),
                ("stroke-width", "1.5".into()),
            ],
            &cd,
        )?;
        let cd_radius = svg(
            doc,
            "path",
            &[
                ("fill", "none".into()),
                ("stroke", "#78a9ff".into()),
                ("stroke-width", "2".into()),
            ],
            &cd,
        )?;
        let cd_point = svg(
            doc,
            "circle",
            &[
                ("r", "3.8".into()),
                ("fill", "#78a9ff".into()),
                ("stroke", "#f4f4f4".into()),
                ("stroke-width", "0.8".into()),
            ],
            &cd,
        )?;
        let cd_name = svg(
            doc,
            "text",
            &[
                ("font-size", "12".into()),
                ("fill", "#78a9ff".into()),
                ("font-weight", "700".into()),
            ],
            &cd,
        )?;
        cd_name.set_text_content(Some("P"));
        let cd_zero_name = svg(
            doc,
            "text",
            &[("font-size", "10.5".into()), ("fill", "#c6c6c6".into())],
            &cd,
        )?;
        cd_zero_name.set_text_content(Some("0°"));
        show(&group, false)?;
        let labels = svg(doc, "g", &[], &root)?;
        let mut nodes = BTreeMap::new();
        let mut sorted = data.parts.clone();
        sorted.sort_by_key(|p| p.priority);
        for meta in &sorted {
            let hit = svg(
                doc,
                "g",
                &[
                    ("class", "component-hit".into()),
                    ("data-component", meta.key.clone()),
                ],
                &hits,
            )?;
            let closed = svg(
                doc,
                "path",
                &[
                    ("fill", "transparent".into()),
                    ("stroke", "none".into()),
                    ("fill-rule", "evenodd".into()),
                    ("pointer-events", "fill".into()),
                ],
                &hit,
            )?;
            let open = svg(
                doc,
                "path",
                &[
                    ("fill", "none".into()),
                    ("stroke", "transparent".into()),
                    ("stroke-width", meta.hit_width.to_string()),
                    ("stroke-linejoin", "round".into()),
                    ("stroke-linecap", "round".into()),
                    ("pointer-events", "stroke".into()),
                ],
                &hit,
            )?;
            let base_leader = svg(doc, "path", &[], &baseline)?;
            let label = svg(
                doc,
                "g",
                &[
                    ("class", "component-label-hit".into()),
                    ("data-component", meta.key.clone()),
                    ("tabindex", "0".into()),
                    ("role", "button".into()),
                    ("aria-pressed", "false".into()),
                ],
                &labels,
            )?;
            let b = meta.label_box;
            svg(
                doc,
                "rect",
                &[
                    ("x", (b[0] - 7.0).to_string()),
                    ("y", (b[1] - 6.0).to_string()),
                    ("width", (b[2] + 14.0).to_string()),
                    ("height", (b[3] + 12.0).to_string()),
                    ("fill", "transparent".into()),
                    ("stroke", "none".into()),
                    ("pointer-events", "all".into()),
                ],
                &label,
            )?;
            let text = svg(
                doc,
                "text",
                &[
                    ("x", meta.label_anchor[0].to_string()),
                    ("y", meta.label_anchor[1].to_string()),
                    ("font-size", meta.label_font_size.to_string()),
                    ("text-anchor", "middle".into()),
                    ("dominant-baseline", "central".into()),
                    ("pointer-events", "none".into()),
                ],
                &label,
            )?;
            attr(
                &text,
                "data-i18n",
                stirling_lesson::i18n::scene_key(&meta.key),
            )?;
            nodes.insert(
                meta.key.clone(),
                PartNodes {
                    hit,
                    closed,
                    open,
                    label,
                    leader: base_leader,
                },
            );
        }
        Ok(Self {
            data,
            nodes,
            selected: SelectionNodes {
                group,
                outline,
                leader,
                cd,
                cd_zero,
                cd_arc,
                cd_radius,
                cd_point,
                cd_name,
                cd_zero_name,
            },
            initialized: false,
            cutaway: true,
            previous_selection: None,
            previous_angle: None,
        })
    }

    fn update(
        &mut self,
        angle: f64,
        selected: Option<&str>,
        pose: crate::Pose,
        cutaway: bool,
    ) -> Result<(), JsValue> {
        let changed_view = self.cutaway != cutaway;
        let dy = pose.wool_offset;
        if !changed_view
            && self.previous_angle == Some((angle, dy))
            && self.previous_selection.as_deref() == selected
        {
            return Ok(());
        }
        let n = angle.rem_euclid(360.0) / 360.0 * (self.data.frames.len() - 1) as f64;
        let index = n.floor() as usize;
        let next = (index + 1).min(self.data.frames.len() - 1);
        let fraction = n - index as f64;
        // The steel wool is a procedural fiber mass. Its hit region and
        // highlighted edge come from that same geometry, not the old can.
        let mut wool_outline = crate::steel_wool::outline_pixels(angle);
        for p in &mut wool_outline {
            p[1] -= 100. * dy;
        }
        if wool_outline.len() < 3
            || wool_outline
                .iter()
                .any(|p| !p[0].is_finite() || !p[1].is_finite())
        {
            return Err(err("Contorno da palha de aço inválido"));
        }
        let wool_path = fmt_path(&wool_outline, &[], 0.0, true, 0.);
        for meta in &self.data.parts {
            let node = &self.nodes[&meta.key];
            let fa = self.data.part(index, &meta.key).unwrap();
            let fb = self.data.part(next, &meta.key).unwrap();
            let exterior = (!cutaway)
                .then(|| self.data.exterior_parts.get(&meta.key))
                .flatten();
            if changed_view || !self.initialized {
                show(&node.hit, cutaway || exterior_visible(&meta.key))?;
                show(
                    &node.leader,
                    cutaway || (exterior_visible(&meta.key) && meta.key != "candle"),
                )?;
                clip_part(&node.hit, &meta.key, cutaway)?;
            }
            if !meta.fixed || !self.initialized || changed_view {
                if let Some(surface) = exterior {
                    attr(
                        &node.closed,
                        "d",
                        paths(&surface.hit, &surface.hit, 0., Some(true)),
                    )?;
                    attr(&node.open, "d", "")?;
                } else if meta.key == "displacer" {
                    attr(&node.closed, "d", &wool_path)?;
                    attr(&node.open, "d", "")?;
                } else if meta.key == "nylon" {
                    let points =
                        |frame: &crate::interaction::PartFrame| -> Result<[[f64; 2]; 3], JsValue> {
                            frame
                                .hit
                                .first()
                                .and_then(|path| path.points.as_slice().try_into().ok())
                                .ok_or_else(|| err("Percurso do nylon inválido"))
                        };
                    let a = points(fa)?;
                    let b = points(fb)?;
                    let [pin, guide, eye] = std::array::from_fn(|i| {
                        std::array::from_fn(|j| a[i][j] + (b[i][j] - a[i][j]) * fraction)
                    });
                    let [_, c1, c2, end] = pose.nylon_curve(guide, eye, -100.);
                    let curve = format!(
                        "M{},{} L{},{} C{},{} {},{} {},{}",
                        pin[0],
                        pin[1],
                        guide[0],
                        guide[1],
                        c1[0],
                        c1[1],
                        c2[0],
                        c2[1],
                        end[0],
                        end[1]
                    );
                    attr(&node.open, "d", curve)?;
                } else {
                    attr(
                        &node.closed,
                        "d",
                        paths(&fa.hit, &fb.hit, fraction, Some(true)),
                    )?;
                    attr(
                        &node.open,
                        "d",
                        paths(&fa.hit, &fb.hit, fraction, Some(false)),
                    )?;
                }
                let tip_dy = if meta.key == "displacer" {
                    -100. * dy
                } else {
                    0.
                };
                attr(
                    &node.leader,
                    "d",
                    if let Some(surface) = exterior {
                        fmt_path(&surface.leader, &[], 0., false, 0.)
                    } else {
                        fmt_path(&fa.leader, &fb.leader, fraction, false, tip_dy)
                    },
                )?;
            }
            if self.previous_selection.as_deref() != selected || !self.initialized {
                attr(
                    &node.label,
                    "aria-pressed",
                    if selected == Some(meta.key.as_str()) {
                        "true"
                    } else {
                        "false"
                    },
                )?;
            }
        }
        if changed_view || !self.initialized || self.previous_selection.as_deref() != selected {
            show(
                &self.selected.group,
                selected.is_some_and(|k| cutaway || exterior_visible(k)),
            )?;
            if let Some(key) = selected {
                clip_part(&self.selected.outline, key, cutaway)?;
            }
            show(&self.selected.cd, selected == Some("flywheel"))?;
            show(&self.selected.leader, cutaway || selected != Some("candle"))?;
        }
        if let Some(key) = selected
            && let (Some(fa), Some(fb)) = (self.data.part(index, key), self.data.part(next, key))
        {
            if let Some(surface) = (!cutaway)
                .then(|| self.data.exterior_parts.get(key))
                .flatten()
            {
                attr(
                    &self.selected.outline,
                    "d",
                    paths(&surface.outline, &surface.outline, 0., None),
                )?;
            } else if key == "displacer" {
                attr(&self.selected.outline, "d", &wool_path)?;
            } else if key == "nylon" {
                attr(
                    &self.selected.outline,
                    "d",
                    self.nodes[key].open.get_attribute("d").unwrap_or_default(),
                )?;
            } else {
                attr(
                    &self.selected.outline,
                    "d",
                    paths(&fa.outline, &fb.outline, fraction, None),
                )?;
            }
            attr(
                &self.selected.leader,
                "d",
                self.nodes[key]
                    .leader
                    .get_attribute("d")
                    .unwrap_or_default(),
            )?;
            if key == "flywheel" {
                self.update_cd(&fa.outline, angle)?;
            }
        }
        self.previous_selection = selected.map(str::to_owned);
        self.previous_angle = Some((angle, dy));
        self.cutaway = cutaway;
        self.initialized = true;
        Ok(())
    }

    fn update_cd(&self, outline: &[Polyline], angle: f64) -> Result<(), JsValue> {
        let Some(circle) = outline.first() else {
            return Ok(());
        };
        if circle.points.len() < 4 {
            return Ok(());
        }
        let mut center = [0.0, 0.0];
        for p in &circle.points {
            center[0] += p[0] / circle.points.len() as f64;
            center[1] += p[1] / circle.points.len() as f64;
        }
        let uy = [
            circle.points[0][0] - center[0],
            circle.points[0][1] - center[1],
        ];
        let q = circle.points
            [(circle.points.len() as f64 / 4.0).round() as usize % circle.points.len()];
        let uz = [q[0] - center[0], q[1] - center[1]];
        let point = |degrees: f64, fraction: f64| {
            let a = degrees.to_radians();
            [
                center[0] + fraction * (-uy[0] * a.cos() + uz[0] * a.sin()),
                center[1] + fraction * (-uy[1] * a.cos() + uz[1] * a.sin()),
            ]
        };
        let tip = point(angle, 0.83);
        let zero = point(0.0, 0.83);
        attr(
            &self.selected.cd_radius,
            "d",
            fmt_path(&[point(angle, 0.23), tip], &[], 0.0, false, 0.),
        )?;
        attr(
            &self.selected.cd_zero,
            "d",
            fmt_path(&[point(0.0, 0.23), zero], &[], 0.0, false, 0.),
        )?;
        let steps = (angle / 4.0).ceil().max(2.0) as usize;
        let arc: Vec<_> = (0..=steps)
            .map(|i| point(angle * i as f64 / steps as f64, 0.48))
            .collect();
        attr(
            &self.selected.cd_arc,
            "d",
            if angle < 0.001 {
                String::new()
            } else {
                fmt_path(&arc, &[], 0.0, false, 0.)
            },
        )?;
        attr(&self.selected.cd_point, "cx", tip[0].to_string())?;
        attr(&self.selected.cd_point, "cy", tip[1].to_string())?;
        attr(&self.selected.cd_name, "x", (tip[0] + 8.0).to_string())?;
        attr(&self.selected.cd_name, "y", (tip[1] - 6.0).to_string())?;
        attr(
            &self.selected.cd_zero_name,
            "x",
            (zero[0] + 8.0).to_string(),
        )?;
        attr(
            &self.selected.cd_zero_name,
            "y",
            (zero[1] + 15.0).to_string(),
        )?;
        Ok(())
    }
}

const SHELL: &str = include_str!("../web/fragments/player.html");

impl Runtime {
    fn schedule_frame(&mut self) {
        if self.frame_pending || self.document.hidden() {
            return;
        }
        if let Some(callback) = &self.frame_callback
            && let Some(callback) = callback.borrow().as_ref()
        {
            self.frame_pending = web_sys::window()
                .unwrap()
                .request_animation_frame(callback.as_ref().unchecked_ref())
                .is_ok();
        }
    }

    fn invalidate(&mut self) {
        self.dirty = true;
        self.schedule_frame();
    }

    fn announce(&self, message: &str) {
        if let Ok(node) = el(&self.document, "announcer") {
            node.set_text_content(Some(message));
        }
    }

    fn render(&mut self) -> Result<(), JsValue> {
        let mut request = self.state.request();
        request.panel_width = self.panel_width;
        request.compact = self.panel_width < 620;
        request.cutaway = self.cutaway;
        self.overlay.update(
            request.angle_deg,
            request.selected.as_deref(),
            crate::Pose::from(&request.reading),
            request.cutaway,
        )?;
        let root = el(&self.document, "engine-interaction")?;
        attr(
            &root,
            "data-view",
            if request.cutaway {
                "cutaway"
            } else {
                "exterior"
            },
        )?;
        attr(&root, "data-angle", format!("{:0.4}", request.angle_deg))?;
        let reading = request.reading;
        attr(&root, "data-time", reading.state.elapsed.to_string())?;
        for (kelvin_id, celsius_id, kelvin) in [
            ("base-k", "base-c", reading.state.hot_wall),
            ("plume-k", "plume-c", reading.state.plume),
            ("water-k", "water-c", reading.state.water),
        ] {
            for (id, formatted) in [
                (kelvin_id, format!("{kelvin:.3} K")),
                (celsius_id, format!("({:.2} °C)", kelvin - 273.15)),
            ] {
                let node = el(&self.document, id)?;
                let value = decimal(formatted);
                if node.text_content().as_deref() != Some(&value) {
                    node.set_text_content(Some(&value));
                }
            }
        }
        let lit = reading.sample.flame_w > 0.;
        let light = el(&self.document, "light")?;
        light
            .clone()
            .dyn_into::<HtmlButtonElement>()?
            .set_disabled(!lit && (reading.inlet == 0. || reading.state.wax <= 0.));
        let label = if lit {
            tr("settings.extinguish")
        } else {
            tr("settings.light")
        };
        if light.text_content().as_deref() != Some(label) {
            light.set_text_content(Some(label));
        }
        for (id, value) in [
            ("brake", self.state.experiment.brake_fraction()),
            ("air", reading.inlet),
        ] {
            let input = el(&self.document, id)?.dyn_into::<HtmlInputElement>()?;
            let value = (100. * value).round().to_string();
            if input.value() != value {
                input.set_value(&value);
            }
        }
        let status = el(&self.document, "event-status")?;
        if self.state.missed_event {
            status.remove_attribute("hidden")?;
        } else {
            attr(&status, "hidden", "")?;
        }
        let displayed_time = reading.state.elapsed;
        let time = format!(
            "{} · {displayed_time:.3} s",
            if request.guided {
                tr("stage.recording")
            } else {
                tr("stage.run")
            }
        );
        el(&self.document, "time-display")?.set_text_content(Some(&decimal(time)));
        let controls_key = (
            request.mode,
            request.guided,
            request.chapter,
            self.state.can_previous(),
            self.state.next_stop(),
        );
        if self.last_controls != Some(controls_key) {
            let panel = el(&self.document, "lesson-panel")?;
            let state = match request.mode {
                PlaybackMode::Paused => "paused",
                PlaybackMode::Running => "playing",
                PlaybackMode::Stepping => "stepping",
            };
            attr(&panel, "data-state", state)?;
            let run = el(&self.document, "run-label")?;
            run.set_text_content(Some(if request.mode != PlaybackMode::Paused {
                tr("transport.pause")
            } else {
                tr("transport.run")
            }));
            let step: HtmlButtonElement = el(&self.document, "step")?.dyn_into()?;
            let next = self.state.next_stop();
            attr(
                &el(&self.document, "run")?,
                "aria-pressed",
                if request.mode != PlaybackMode::Paused {
                    "true"
                } else {
                    "false"
                },
            )?;
            attr(
                &el(&self.document, "run-symbol")?,
                "d",
                if request.mode != PlaybackMode::Paused {
                    "M3 2h4v12H3Zm6 0h4v12H9Z"
                } else {
                    "M4 2.5v11l9-5.5Z"
                },
            )?;
            step.set_disabled(request.mode == PlaybackMode::Stepping || next.is_none());
            if let Some(index) = next {
                step.set_attribute(
                    "aria-label",
                    &message(
                        "stage.advance",
                        &[tr(&self.state.manifest.chapters[index].title)],
                    ),
                )?;
            }
            let previous: HtmlButtonElement = el(&self.document, "previous")?.dyn_into()?;
            previous.set_disabled(!self.state.can_previous());
            let timeline: HtmlInputElement = el(&self.document, "position")?.dyn_into()?;
            timeline.set_max(
                &self
                    .state
                    .manifest
                    .chapters
                    .len()
                    .saturating_sub(1)
                    .to_string(),
            );
            timeline.set_attribute(
                "aria-valuetext",
                &message(
                    "stage.position",
                    &[
                        &(request.chapter + 1).to_string(),
                        &self.state.manifest.chapters.len().to_string(),
                        tr(&self.state.manifest.chapters[request.chapter].title),
                    ],
                ),
            )?;
            el(&self.document, "state-label")?.set_text_content(Some(match request.mode {
                PlaybackMode::Running => tr("state.playing"),
                PlaybackMode::Stepping => tr("state.stepping"),
                PlaybackMode::Paused => tr("state.paused"),
            }));
            self.last_controls = Some(controls_key);
        }
        if let Some(key) = request.selected.as_ref() {
            attr(&root, "data-selected", key)?;
        } else {
            root.remove_attribute("data-selected")?;
        }
        let timeline: HtmlInputElement = el(&self.document, "position")?.dyn_into()?;
        timeline.set_value(&self.state.progress_position().to_string());
        let chapter = &self.state.manifest.chapters[request.chapter];
        let show_steps = request.guided
            || el(&self.document, "cycle-menu")?
                .get_attribute("open")
                .is_some();
        let story_key = (request.guided, show_steps.then_some(request.chapter));
        if Some(story_key) != self.last_story {
            el(&self.document, "chapter-title")?.set_text_content(Some(if request.guided {
                tr(&chapter.phase)
            } else {
                tr("stage.run")
            }));
            el(&self.document, "chapter-count")?.set_text_content(Some(&if request.guided {
                message("stage.count", &[&(request.chapter + 1).to_string()])
            } else {
                String::new()
            }));
            attr(
                &el(&self.document, "cycle-toggle")?,
                "title",
                if request.guided {
                    message(
                        "stage.choose",
                        &[&chapter.angle.to_string(), tr(&chapter.title)],
                    )
                } else {
                    String::from(tr("transport.choose"))
                },
            )?;
            el(&self.document, "chapter-explanation")?.set_text_content(Some(&format!(
                "{}° · {}. {}",
                chapter.angle,
                tr(&chapter.title),
                tr(&chapter.explanation)
            )));
            for i in 0..self.state.manifest.chapters.len() {
                let button = el(&self.document, &format!("stage-{i}"))?;
                attr(
                    &button,
                    "class",
                    if i == request.chapter {
                        "stage-stop current"
                    } else if i < request.chapter {
                        "stage-stop complete"
                    } else {
                        "stage-stop"
                    },
                )?;
                if i == request.chapter {
                    attr(&button, "aria-current", "step")?;
                } else {
                    button.remove_attribute("aria-current")?;
                }
            }
            self.last_story = Some(story_key);
        }
        (self.render)(request)?;
        self.dirty = false;
        Ok(())
    }

    fn report_error(&mut self, error: JsValue) {
        web_sys::console::error_1(&error);
        self.state.mode = PlaybackMode::Paused;
        self.dirty = false;
        if let Ok(node) = el(&self.document, "player-error") {
            let _ = node.remove_attribute("hidden");
            node.set_text_content(Some(tr("error.update")));
        }
    }
}

impl UiHandle {
    /// Read exactly the experiment and selection used to render the player.
    pub(crate) fn snapshot(&self) -> RenderRequest {
        let rt = self.runtime.borrow();
        let mut request = rt.state.request();
        request.cutaway = rt.cutaway;
        request
    }

    /// Select a validated lesson entry using the same state as keyboard input.
    pub(crate) fn select_equation(&self, key: &str, index: usize) -> Result<(), JsValue> {
        let catalog = crate::catalog::catalog();
        let angles = key == "angles";
        let part = if angles {
            Some(&catalog.angle_relations)
        } else {
            catalog.parts.get(key)
        }
        .ok_or("Unknown component")?;
        if index >= part.relations.len() {
            return Err("Equation index out of range".into());
        }
        let mut rt = self.runtime.borrow_mut();
        rt.state.clear_chapter_selection();
        rt.state.inspector_view = if angles {
            InspectorView::Angles
        } else {
            InspectorView::Formulas
        };
        if !angles {
            rt.state.selected = Some(key.to_owned());
        }
        rt.state.formula = Some(index);
        rt.invalidate();
        rt.render()
    }

    pub(crate) fn redraw(&self) -> Result<(), JsValue> {
        let mut runtime = self.runtime.borrow_mut();
        runtime.dirty = true;
        runtime.render()
    }
}

fn on<F>(node: &Element, name: &str, callback: F) -> Result<(), JsValue>
where
    F: FnMut(Event) + 'static,
{
    let listener = Closure::<dyn FnMut(Event)>::new(callback);
    node.add_event_listener_with_callback(name, listener.as_ref().unchecked_ref())?;
    listener.forget();
    Ok(())
}

pub(crate) fn mount<F>(render: F, interaction: Interaction) -> Result<UiHandle, JsValue>
where
    F: FnMut(RenderRequest) -> Result<(), JsValue> + 'static,
{
    let window = web_sys::window().ok_or_else(|| err("Janela indisponível"))?;
    let document = window
        .document()
        .ok_or_else(|| err("Documento indisponível"))?;
    document.set_title(tr("page.title"));
    let host = match document.get_element_by_id("stirling-player") {
        Some(host) => host,
        None => {
            let host = document.create_element("main")?;
            attr(&host, "id", "stirling-player")?;
            document
                .body()
                .ok_or_else(|| err("Documento sem body"))?
                .append_child(&host)?;
            host
        }
    };
    attr(&host, "class", "page")?;
    host.set_inner_html(SHELL);
    let manifest = Manifest::bundled().map_err(|e| err(e.to_string()))?;
    attr(
        &el(&document, "lesson-title")?,
        "data-i18n",
        &manifest.title,
    )?;
    let overlay = Overlay::new(&document, interaction)?;
    let state = PlayerState::new(manifest);
    el(&document, "speed")?
        .dyn_into::<HtmlSelectElement>()?
        .set_value(&state.speed.to_string());
    let runtime = Rc::new(RefCell::new(Runtime {
        state,
        document: document.clone(),
        render: Box::new(render),
        overlay,
        dirty: true,
        last_timestamp: None,
        last_story: None,
        panel_width: el(&document, "formula-scroll")?.client_width(),
        cutaway: true,
        last_controls: None,
        frame_callback: None,
        frame_pending: false,
    }));
    {
        let rt = runtime.clone();
        let input: HtmlInputElement = el(&document, "cutaway")?.dyn_into()?;
        let checkbox = input.clone();
        on(&input, "change", move |_| {
            let mut runtime = rt.borrow_mut();
            runtime.cutaway = checkbox.checked();
            runtime.invalidate();
        })?;
    }
    {
        let runtime = runtime.clone();
        on(&el(&document, "cycle-menu")?, "toggle", move |_| {
            runtime.borrow_mut().invalidate()
        })?;
    }
    {
        let rt = runtime.clone();
        on(&el(&document, "inspector-back")?, "click", move |event| {
            event.stop_propagation();
            let mut rt = rt.borrow_mut();
            rt.state.clear_chapter_selection();
            rt.state.selected = None;
            rt.state.formula = None;
            rt.state.inspector_view = InspectorView::Formulas;
            rt.invalidate();
            rt.announce(tr("inspector.overview"));
            if let Ok(tab) = el(&rt.document, "tab-formulas")
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().map_err(Into::into))
            {
                let _ = tab.focus();
            }
        })?;
    }
    {
        let picker = el(&document, "component-picker")?;
        for part in &runtime.borrow().overlay.data.parts {
            let option = document.create_element("option")?;
            attr(&option, "value", &part.key)?;
            attr(
                &option,
                "data-i18n",
                &crate::catalog::catalog().part(Some(&part.key), false).title,
            )?;
            picker.append_child(&option)?;
        }
        let rt = runtime.clone();
        on(&picker, "change", move |event| {
            if let Some(input) = event
                .target()
                .and_then(|n| n.dyn_into::<HtmlSelectElement>().ok())
            {
                let mut rt = rt.borrow_mut();
                rt.state.clear_chapter_selection();
                rt.state.selected = Some(input.value()).filter(|key| !key.is_empty());
                rt.state.formula = None;
                rt.invalidate();
            }
        })?;
    }
    for (index, &(name, _)) in IDEAL_PHASES.iter().enumerate() {
        attr(
            &el(&document, &format!("phase-name-{index}"))?,
            "data-i18n",
            name,
        )?;
    }
    for (index, chapter) in runtime.borrow().state.manifest.chapters.iter().enumerate() {
        let li = document.create_element("li")?;
        let button = document.create_element("button")?;
        attr(&button, "id", format!("stage-{index}"))?;
        attr(&button, "type", "button")?;
        attr(&button, "class", "stage-stop")?;
        let dot = document.create_element("span")?;
        attr(&dot, "class", "stage-dot")?;
        dot.set_text_content(Some(&(index + 1).to_string()));
        button.append_child(&dot)?;
        let angle = document.create_element("small")?;
        angle.set_text_content(Some(&format!("{}°", chapter.angle)));
        button.append_child(&angle)?;
        let copy = runtime.clone();
        on(&button, "click", move |_| {
            let mut rt = copy.borrow_mut();
            rt.state.seek_chapter(index);
            close_menu(&rt.document, "cycle-menu", "cycle-toggle");
            rt.last_timestamp = None;
            rt.invalidate();
            rt.announce(&format!(
                "{}. {}",
                tr(&rt.state.manifest.chapters[index].phase),
                tr(&rt.state.manifest.chapters[index].title)
            ));
        })?;
        li.append_child(&button)?;
        el(&document, &format!("phase-{}", index / 3))?.append_child(&li)?;
    }
    for (toggle, modal) in [
        ("legend-toggle", "symbol-dialog"),
        ("diagram-toggle", "diagram-dialog"),
    ] {
        let doc = document.clone();
        on(&el(&document, toggle)?, "click", move |event| {
            event.stop_propagation();
            if let Ok(dialog) = el(&doc, modal).and_then(|e| {
                e.dyn_into::<web_sys::HtmlDialogElement>()
                    .map_err(Into::into)
            }) {
                let _ = dialog.show_modal();
            }
        })?;
        let doc = document.clone();
        on(&el(&document, modal)?, "close", move |_| {
            if let Some(button) = doc
                .get_element_by_id(toggle)
                .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = button.focus();
            }
        })?;
    }
    {
        let rt = runtime.clone();
        on(&el(&document, "start-condition")?, "change", move |event| {
            if let Some(input) = event
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
            {
                let mut rt = rt.borrow_mut();
                rt.state.initial = match input.value().as_str() {
                    "cold" => Initial::Cold,
                    "prepared" => Initial::Prepared,
                    _ => Initial::Recording,
                };
                rt.state.reset();
                rt.last_timestamp = None;
                rt.invalidate();
            }
        })?;
    }
    {
        let rt = runtime.clone();
        let anchor = el(&document, "export-csv")?;
        let link = anchor.clone();
        let mut previous = None::<String>;
        on(&anchor, "click", move |event| {
            let rt = rt.borrow();
            let mut csv = crate::experiment::csv_header();
            for reading in rt.state.experiment.history().iter() {
                csv.push('\n');
                csv.push_str(&crate::experiment::csv_row(reading));
            }
            let data = js_sys::Array::of1(&JsValue::from_str(&csv));
            match web_sys::Blob::new_with_str_sequence(&data)
                .and_then(|blob| web_sys::Url::create_object_url_with_blob(&blob))
            {
                Ok(url) => {
                    if let Some(old) = previous.replace(url.clone()) {
                        let _ = web_sys::Url::revoke_object_url(&old);
                    }
                    let _ = attr(&link, "href", &url);
                }
                Err(_) => {
                    event.prevent_default();
                    rt.announce(tr("error.export"));
                }
            }
        })?;
    }
    for id in ["kick", "light", "brake", "air"] {
        let runtime = runtime.clone();
        on(
            &el(&document, id)?,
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
                        let on = rt.state.experiment.reading().sample.flame_w > 0.;
                        rt.state.experiment.light(!on);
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
        on(&el(&document, id)?, "click", move |_| {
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
    {
        let runtime = runtime.clone();
        on(&el(&document, "position")?, "input", move |event| {
            if let Some(input) = event
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
            {
                let mut rt = runtime.borrow_mut();
                rt.state.seek_progress(input.value_as_number());
                rt.invalidate();
                rt.last_timestamp = None;
            }
        })?;
    }
    {
        let runtime = runtime.clone();
        on(&el(&document, "speed")?, "change", move |event| {
            if let Some(input) = event
                .target()
                .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
                && let Ok(value) = input.value().parse::<f64>()
            {
                let mut rt = runtime.borrow_mut();
                rt.state.speed = value.clamp(DEFAULT_RUN_SPEED, 2.0);
                rt.invalidate();
            }
        })?;
    }
    {
        let document = document.clone();
        on(&el(&document, "fullscreen")?, "click", move |_| {
            if document.fullscreen_element().is_some() {
                document.exit_fullscreen();
            } else if let Ok(panel) = el(&document, "lesson-panel") {
                let _ = panel.request_fullscreen();
            }
        })?;
    }
    {
        let runtime = runtime.clone();
        on(&el(&document, "scene-screen")?, "click", move |event| {
            let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let mut rt = runtime.borrow_mut();
            for id in ["cycle-menu", "settings-menu"] {
                if let Ok(menu) = el(&rt.document, id) {
                    let _ = menu.remove_attribute("open");
                }
            }
            rt.state.clear_chapter_selection();
            if target
                .closest("[data-clear-selection]")
                .ok()
                .flatten()
                .is_some()
            {
                rt.state.selected = None;
                rt.state.formula = None;
            } else if let Some(tab) = target.closest("[data-panel-tab]").ok().flatten() {
                rt.state.inspector_view =
                    if tab.get_attribute("data-panel-tab").as_deref() == Some("angles") {
                        InspectorView::Angles
                    } else {
                        InspectorView::Formulas
                    };
                rt.state.formula = None;
            } else if let Some(formula) = target.closest("[data-formula]").ok().flatten() {
                rt.state.formula = formula
                    .get_attribute("data-formula")
                    .and_then(|s| s.parse().ok());
                rt.announce(if rt.state.formula.is_some() {
                    tr("state.chart")
                } else {
                    tr("state.list")
                });
            } else if let Some(part) = target.closest("[data-component]").ok().flatten() {
                rt.state.selected = part.get_attribute("data-component");
                rt.state.inspector_view = InspectorView::Formulas;
                rt.state.formula = None;
                rt.announce(tr("state.selected"));
            } else if target.closest("#inspector").ok().flatten().is_none() {
                rt.state.selected = None;
                rt.state.formula = None;
                rt.announce(tr("state.overview"));
            }
            rt.invalidate();
        })?;
    }
    {
        let runtime = runtime.clone();
        let listener = Closure::<dyn FnMut(KeyboardEvent)>::new(move |event: KeyboardEvent| {
            if ["symbol-dialog", "diagram-dialog"].iter().any(|id| {
                el(&runtime.borrow().document, id)
                    .ok()
                    .is_some_and(|e| e.get_attribute("open").is_some())
            }) {
                return;
            }
            let target = event.target().and_then(|t| t.dyn_into::<Element>().ok());
            if event.key() == "Escape" {
                event.prevent_default();
                let mut rt = runtime.borrow_mut();
                for (menu, toggle) in [
                    ("cycle-menu", "cycle-toggle"),
                    ("settings-menu", "settings-toggle"),
                ] {
                    if close_menu(&rt.document, menu, toggle) {
                        return;
                    }
                }
                rt.state.clear_chapter_selection();
                let was_formula = rt.state.formula.take().is_some();
                if !was_formula {
                    if rt.state.inspector_view == InspectorView::Angles {
                        rt.state.inspector_view = InspectorView::Formulas;
                    } else {
                        rt.state.selected = None;
                    }
                }
                rt.invalidate();
                rt.announce(if was_formula {
                    tr("state.list")
                } else {
                    tr("state.overview")
                });
                return;
            }
            if let Some(target) = target.as_ref() {
                if let Some(tab) = target.closest("[data-panel-tab]").ok().flatten()
                    && matches!(
                        event.key().as_str(),
                        "Enter" | " " | "ArrowLeft" | "ArrowRight"
                    )
                {
                    event.prevent_default();
                    let mut rt = runtime.borrow_mut();
                    rt.state.clear_chapter_selection();
                    rt.state.inspector_view =
                        if matches!(event.key().as_str(), "ArrowLeft" | "ArrowRight") {
                            if rt.state.inspector_view == InspectorView::Angles {
                                InspectorView::Formulas
                            } else {
                                InspectorView::Angles
                            }
                        } else if tab.get_attribute("data-panel-tab").as_deref() == Some("angles") {
                            InspectorView::Angles
                        } else {
                            InspectorView::Formulas
                        };
                    rt.state.formula = None;
                    if let Some(tab) = rt
                        .document
                        .get_element_by_id(&format!("tab-{}", rt.state.inspector_view.as_str()))
                        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        let _ = tab.focus();
                    }
                    rt.invalidate();
                    return;
                }
                if let Some(formula) = target.closest("[data-formula]").ok().flatten()
                    && (event.key() == "Enter" || event.key() == " ")
                {
                    event.prevent_default();
                    let mut rt = runtime.borrow_mut();
                    rt.state.clear_chapter_selection();
                    rt.state.formula = formula
                        .get_attribute("data-formula")
                        .and_then(|s| s.parse().ok());
                    rt.invalidate();
                    rt.announce(tr("state.formula"));
                    return;
                }
                if let Some(part) = target.closest("[data-component]").ok().flatten()
                    && (event.key() == "Enter" || event.key() == " ")
                {
                    event.prevent_default();
                    let mut rt = runtime.borrow_mut();
                    rt.state.clear_chapter_selection();
                    rt.state.selected = part.get_attribute("data-component");
                    rt.state.inspector_view = InspectorView::Formulas;
                    rt.state.formula = None;
                    rt.invalidate();
                    return;
                }
                if target
                    .closest("input,select,textarea,button,summary,a,[contenteditable='true'],#formula-scroll[data-layout='scroll']")
                    .ok()
                    .flatten()
                    .is_some()
                {
                    return;
                }
            }
            if event.repeat() {
                return;
            }
            let mut rt = runtime.borrow_mut();
            match event.key().as_str() {
                " " => rt.state.toggle_run(),
                "ArrowRight" => rt.state.next(),
                "ArrowLeft" => rt.state.previous(),
                "Home" => rt.state.reset(),
                _ => return,
            };
            event.prevent_default();
            rt.invalidate();
            rt.last_timestamp = None;
        });
        document.add_event_listener_with_callback("keydown", listener.as_ref().unchecked_ref())?;
        listener.forget();
    }
    {
        let runtime = runtime.clone();
        let listener = Closure::<dyn FnMut(Event)>::new(move |_| {
            let mut rt = runtime.borrow_mut();
            rt.last_timestamp = None;
            rt.invalidate();
        });
        document.add_event_listener_with_callback(
            "visibilitychange",
            listener.as_ref().unchecked_ref(),
        )?;
        listener.forget();
    }
    {
        let copy = runtime.clone();
        let listener = Closure::<dyn FnMut(Event)>::new(move |_| {
            let mut rt = copy.borrow_mut();
            let width = rt
                .document
                .get_element_by_id("formula-scroll")
                .map_or(660, |panel| panel.client_width());
            rt.panel_width = width;
            rt.invalidate();
        });
        window.add_event_listener_with_callback("resize", listener.as_ref().unchecked_ref())?;
        listener.forget();
    }
    let callback: FrameCallback = Rc::new(RefCell::new(None));
    let frames_runtime = runtime.clone();
    let mut metrics = crate::browser_benchmark::Recorder::for_page(&document);
    *callback.borrow_mut() = Some(Closure::<dyn FnMut(f64)>::new(move |now: f64| {
        let mut rt = frames_runtime.borrow_mut();
        let start = metrics.as_ref().map(|m| m.now());
        rt.frame_pending = false;
        let dt = rt
            .last_timestamp
            .map_or(0.0, |last| (now - last).max(0.0) / 1000.0)
            .min(0.25);
        rt.last_timestamp = Some(now);
        if !rt.document.hidden() {
            let was_active = rt.state.mode != PlaybackMode::Paused;
            rt.state.advance(dt);
            if (rt.dirty || was_active)
                && let Err(error) = rt.render()
            {
                rt.report_error(error);
            }
        }
        if let (Some(m), Some(start)) = (&mut metrics, start) {
            m.frame(now, start);
        }
        if rt.state.mode != PlaybackMode::Paused || rt.dirty {
            rt.schedule_frame();
        }
    }));
    runtime.borrow_mut().frame_callback = Some(callback);
    let local = runtime.clone();
    crate::localization::install(&document, move || {
        let mut rt = local.borrow_mut();
        rt.last_controls = None;
        rt.last_story = None;
        for (index, chapter) in rt.state.manifest.chapters.iter().enumerate() {
            let button = el(&rt.document, &format!("stage-{index}"))?;
            let title = tr(&chapter.title);
            attr(&button, "title", format!("{}° · {title}", chapter.angle))?;
            attr(
                &button,
                "aria-label",
                message(
                    "stage.button",
                    &[&(index + 1).to_string(), &chapter.angle.to_string(), title],
                ),
            )?;
        }
        for nodes in rt.overlay.nodes.values() {
            let text = nodes.label.query_selector("text")?.unwrap();
            attr(
                &nodes.label,
                "aria-label",
                message(
                    "scene.highlight",
                    &[&text.text_content().unwrap_or_default()],
                ),
            )?;
            if let Ok(bounds) = text
                .dyn_ref::<web_sys::SvgGraphicsElement>()
                .unwrap()
                .get_b_box()
            {
                let rect = nodes.label.query_selector("rect")?.unwrap();
                if bounds.width() > 0. {
                    attr(&rect, "x", (bounds.x() - 7.).to_string())?;
                    attr(&rect, "width", (bounds.width() + 14.).to_string())?;
                }
            }
        }
        let speed = el(&rt.document, "speed")?;
        let options = speed.query_selector_all("option")?;
        for i in 0..options.length() {
            let option = options.item(i).unwrap().unchecked_into::<Element>();
            option.set_text_content(Some(&format!(
                "{}×",
                decimal(option.get_attribute("value").unwrap())
            )));
        }
        el(&rt.document, "announcer")?.set_text_content(None);
        rt.invalidate();
        rt.render()
    })?;
    let handle = UiHandle { runtime };
    handle.redraw()?;
    Ok(handle)
}
