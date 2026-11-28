mod overlay;
pub(crate) use overlay::Overlay;
mod annotations;
mod clock;
mod controls;
mod probe;
mod selection;
mod transfer;
use std::cell::RefCell;
use std::rc::Rc;
use stirling_lesson::i18n::{decimal, message, tr};
use stirling_lesson::playback::*;
use stirling_scene::interaction::Interaction;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{
    Document, Element, Event, HtmlButtonElement, HtmlInputElement, HtmlSelectElement, KeyboardEvent,
};

type FrameCallback = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
type RenderScene = dyn FnMut(RenderRequest, f64, &mut Overlay) -> Result<(), JsValue>;

struct Runtime {
    state: PlayerState,
    document: Document,
    render: Box<RenderScene>,
    overlay: Overlay,
    dirty: bool,
    last_timestamp: Option<f64>,
    last_story: Option<(bool, usize)>,
    panel_width: i32,
    reader_selection: Option<(Option<String>, Option<usize>, InspectorView)>,
    formula_expanded: bool,
    reference_phase: Option<usize>,
    probe: Option<f64>,
    scene_scale: f64,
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

    fn activate_reader(&mut self, target: &Element) -> bool {
        if target.closest("[data-disclosure]").ok().flatten().is_some() {
            self.formula_expanded = !self.formula_expanded;
        } else if let Some(phase) = target.closest("[data-phase-label]").ok().flatten() {
            self.reference_phase = phase
                .get_attribute("data-phase-label")
                .and_then(|s| s.parse().ok());
            if let Some(name) = phase.get_attribute("aria-label") {
                self.announce(&name);
            }
        } else if let Some(formula) = target.closest("[data-formula]").ok().flatten() {
            self.state.clear_chapter_selection();
            self.state.formula = formula
                .get_attribute("data-formula")
                .and_then(|s| s.parse().ok());
            self.announce(tr("state.chart"));
        } else {
            return false;
        }
        self.invalidate();
        true
    }

    fn announce(&self, message: &str) {
        if let Ok(node) = el(&self.document, "announcer") {
            node.set_text_content(Some(message));
        }
    }

    fn render(&mut self) -> Result<(), JsValue> {
        let mut request = self.state.request();
        let selection = (
            request.selected.clone(),
            request.formula,
            request.inspector_view,
        );
        if self.reader_selection.as_ref() != Some(&selection) {
            self.formula_expanded = false;
            self.reference_phase = None;
            if self.probe.take().is_some() {
                probe::update(self)?;
            }
            self.reader_selection = Some(selection);
        }
        request.formula_expanded = self.formula_expanded;
        request.reference_phase = self.reference_phase;
        request.panel_width = self.panel_width;
        request.compact = self.panel_width < 620;
        request.cutaway = self.cutaway;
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
            ("base-k", "base-c", Some(reading.state.hot_wall)),
            ("plume-k", "plume-c", Some(reading.state.plume)),
            ("water-k", "water-c", reading.water_temperature()),
        ] {
            let (k, c) = match kelvin {
                Some(t) => (
                    decimal(format!("{t:.2} K")),
                    decimal(format!("{:.2} °C", t - 273.15)),
                ),
                None => (String::new(), tr("temperature.no_water").to_owned()),
            };
            for (id, value) in [(kelvin_id, k), (celsius_id, c)] {
                let node = el(&self.document, id)?;
                if node.text_content().as_deref() != Some(&value) {
                    node.set_text_content(Some(&value));
                }
            }
        }
        let lit = reading.lit;
        let light = el(&self.document, "light")?;
        light
            .clone()
            .dyn_into::<HtmlButtonElement>()?
            .set_disabled(!lit && (reading.inlet == 0. || reading.state.wax <= 0.));
        for (button, key) in [
            (
                light,
                if lit {
                    "settings.extinguish"
                } else {
                    "settings.light"
                },
            ),
            (
                el(&self.document, "water-toggle")?,
                if reading.sample.water_present {
                    "settings.drain"
                } else {
                    "settings.fill"
                },
            ),
        ] {
            let label = tr(key);
            if button.text_content().as_deref() != Some(label) {
                button.set_text_content(Some(label));
            }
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
        let story_key = (request.guided, request.chapter);
        if Some(story_key) != self.last_story {
            el(&self.document, "chapter-count")?.set_text_content(Some(&message(
                "stage.count",
                &[&(request.chapter + 1).to_string()],
            )));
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
        (self.render)(request, self.scene_scale, &mut self.overlay)?;
        if self.probe.is_some() {
            probe::update(self)?;
        }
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

fn on<F>(node: &Element, name: &str, callback: F) -> Result<(), JsValue>
where
    F: FnMut(Event) + 'static,
{
    let listener = Closure::<dyn FnMut(Event)>::new(callback);
    node.add_event_listener_with_callback(name, listener.as_ref().unchecked_ref())?;
    listener.forget();
    Ok(())
}

fn scene_scale(canvas: &Element, window: &web_sys::Window) -> f64 {
    // Quarter-size steps avoid rebuilding every raster for a one-pixel resize.
    let physical_width = canvas.get_bounding_client_rect().width() * window.device_pixel_ratio();
    ((physical_width / 1600. * 4.).ceil() / 4.).clamp(0.5, 2.)
}

// Moving a paused window between screens can change DPR without resizing it.
fn watch_density(window: web_sys::Window, canvas: Element, runtime: Rc<RefCell<Runtime>>) {
    let resolution = format!("(resolution: {}dppx)", window.device_pixel_ratio());
    let Ok(Some(query)) = window.match_media(&resolution) else {
        return;
    };
    let current = query.clone();
    let changed = Closure::once_into_js(move || {
        current.set_onchange(None);
        {
            let mut rt = runtime.borrow_mut();
            rt.scene_scale = scene_scale(&canvas, &window);
            rt.invalidate();
        }
        watch_density(window, canvas, runtime);
    });
    query.set_onchange(Some(changed.unchecked_ref()));
}

pub(crate) fn mount<F>(render: F, interaction: Interaction) -> Result<UiHandle, JsValue>
where
    F: FnMut(RenderRequest, f64, &mut Overlay) -> Result<(), JsValue> + 'static,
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
    if host
        .query_selector("#lesson-panel[data-shell='6']")?
        .is_none()
    {
        // A cached Pages document can load the current module through its
        // recovery URL. Its embedded stylesheet belongs to the previous shell.
        if host.query_selector("#lesson-panel")?.is_some()
            && let Some(head) = document.query_selector("head")?
        {
            let link = document.create_element("link")?;
            attr(&link, "rel", "stylesheet")?;
            attr(&link, "href", "./assets/css/player.css?shell=6")?;
            head.append_child(&link)?;
        }
        host.set_inner_html(SHELL);
    }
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
        reader_selection: None,
        formula_expanded: false,
        reference_phase: None,
        probe: None,
        panel_width: el(&document, "formula-scroll")?.client_width(),
        scene_scale: scene_scale(&el(&document, "scene-canvas")?, &window),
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
            if rt.state.formula.take().is_some() {
                rt.invalidate();
                rt.announce(tr("state.list"));
                return;
            }
            rt.state.selected = None;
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
        ("theory-toggle", "theory-dialog"),
    ] {
        let dialog = el(&document, modal)?.dyn_into::<web_sys::HtmlDialogElement>()?;
        let open = dialog.clone();
        on(&el(&document, toggle)?, "click", move |event| {
            event.stop_propagation();
            open.set_return_value("");
            let _ = open.show_modal();
        })?;
        let doc = document.clone();
        let handle = UiHandle {
            runtime: runtime.clone(),
        };
        let closed = dialog.clone();
        on(&dialog, "close", move |_| {
            if modal == "theory-dialog"
                && let Some((group, quantity)) = closed.return_value().split_once('/')
            {
                if let Err(error) = handle.open_guide_chart(group, quantity) {
                    handle.runtime.borrow_mut().report_error(error);
                }
                return;
            }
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
                    "imported" => Initial::Imported,
                    _ => Initial::Recording,
                };
                rt.state.reset();
                rt.last_timestamp = None;
                rt.invalidate();
            }
        })?;
    }
    let drawing = annotations::install(&document)?;
    transfer::install(&document, &runtime)?;
    controls::install(&document, &runtime)?;
    probe::install(&document, &runtime)?;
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
        let runtime = runtime.clone();
        on(&el(&document, "scene-screen")?, "click", move |event| {
            let Some(target) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            if target
                .closest(".cutaway-option, [data-probe]")
                .ok()
                .flatten()
                .is_some()
            {
                return;
            }
            let mut rt = runtime.borrow_mut();
            for id in ["cycle-menu", "settings-menu", "export-menu"] {
                if let Ok(menu) = el(&rt.document, id) {
                    let _ = menu.remove_attribute("open");
                }
            }
            if rt.activate_reader(&target) {
                return;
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
            if ["symbol-dialog", "diagram-dialog", "theory-dialog"]
                .iter()
                .any(|id| {
                    el(&runtime.borrow().document, id)
                        .ok()
                        .is_some_and(|e| e.get_attribute("open").is_some())
                })
            {
                return;
            }
            if drawing.borrow_mut().key(&event) {
                return;
            }
            let target = event.target().and_then(|t| t.dyn_into::<Element>().ok());
            if event.key() == "Escape" {
                event.prevent_default();
                let mut rt = runtime.borrow_mut();
                for (menu, toggle) in [
                    ("cycle-menu", "cycle-toggle"),
                    ("settings-menu", "settings-toggle"),
                    ("export-menu", "export-toggle"),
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
                if matches!(event.key().as_str(), "Enter" | " ")
                    && runtime.borrow_mut().activate_reader(target)
                {
                    event.prevent_default();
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
                    .closest("[data-probe],input,select,textarea,button,summary,a,[contenteditable='true'],#formula-scroll[data-layout='scroll']")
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
        let canvas = el(&document, "scene-canvas")?;
        watch_density(window.clone(), canvas.clone(), copy.clone());
        let viewport = window.clone();
        let listener = Closure::<dyn FnMut(Event)>::new(move |_| {
            let mut rt = copy.borrow_mut();
            let width = rt
                .document
                .get_element_by_id("formula-scroll")
                .map_or(660, |panel| panel.client_width());
            rt.panel_width = width;
            rt.scene_scale = scene_scale(&canvas, &viewport);
            rt.invalidate();
        });
        window.add_event_listener_with_callback("resize", listener.as_ref().unchecked_ref())?;
        listener.forget();
    }
    clock::install(&document, &runtime);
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
        rt.overlay.localize()?;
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
        rt.render()
    })?;
    Ok(UiHandle { runtime })
}
