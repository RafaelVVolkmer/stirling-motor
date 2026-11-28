//! Opt-in browser measurements for the performance page. Use the inner window's clock.
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use stirling_experiment::HISTORY_CAPACITY;
use stirling_lesson::i18n::{Language, decimal, message, tr};
use stirling_lesson::playback::DEFAULT_RUN_SPEED;
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Document, Element, HtmlElement, HtmlIFrameElement, Performance};

fn el(doc: &Document, id: &str) -> Result<Element, JsValue> {
    doc.get_element_by_id(id)
        .ok_or_else(|| JsValue::from_str(id))
}
#[derive(Clone, Copy)]
pub(crate) enum Stage {
    Solver,
    Canvas,
    Svg,
    Dom,
}
thread_local! { static COSTS: Cell<[f64;4]> = const { Cell::new([0.;4]) }; }

pub(crate) fn clock(doc: &Document) -> Option<Performance> {
    let win = doc.default_view()?;
    (win.location().search().ok()?.as_str() == "?benchmark")
        .then(|| win.performance())
        .flatten()
}
pub(crate) fn measure<T>(clock: Option<&Performance>, stage: Stage, f: impl FnOnce() -> T) -> T {
    let Some(clock) = clock else { return f() };
    let now = clock.now();
    let result = f();
    let elapsed = clock.now() - now;
    COSTS.with(|costs| {
        let mut frame = costs.get();
        frame[stage as usize] += elapsed;
        costs.set(frame);
    });
    result
}
pub(crate) struct Recorder {
    root: Element,
    perf: Performance,
    times: Vec<f64>,
    cpu: Vec<f64>,
    count: u64,
    stages: [Vec<f64>; 4],
}
impl Recorder {
    pub(crate) fn for_page(doc: &Document) -> Option<Self> {
        let win = doc.default_view()?;
        if win.location().search().ok()?.as_str() != "?benchmark" {
            return None;
        }
        Some(Self {
            root: doc.document_element()?,
            perf: win.performance()?,
            times: vec![],
            cpu: vec![],
            count: 0,
            stages: Default::default(),
        })
    }
    pub(crate) fn timer(&self) -> &Performance {
        &self.perf
    }
    pub(crate) fn now(&self) -> f64 {
        self.perf.now()
    }
    pub(crate) fn start_frame(&self) -> f64 {
        COSTS.with(|v| v.set([0.; 4]));
        self.now()
    }
    pub(crate) fn frame(&mut self, t: f64, start: f64) {
        self.count += 1;
        let cost = self.now() - start;
        let stages = COSTS.with(|v| v.replace([0.; 4]));
        let _ = self
            .root
            .set_attribute("data-callbacks", &self.count.to_string());
        if self.root.has_attribute("data-record") {
            self.times.push(t);
            self.cpu.push(cost);
            for (samples, cost) in self.stages.iter_mut().zip(stages) {
                samples.push(cost);
            }
        } else if self.times.len() > 1 {
            let intervals: Vec<_> = self.times.windows(2).map(|s| s[1] - s[0]).collect();
            let mut ordered = intervals.clone();
            ordered.sort_by(f64::total_cmp);
            self.cpu.sort_by(f64::total_cmp);
            let percentile =
                |values: &[f64], p: f64| values[((values.len() - 1) as f64 * p) as usize];
            let memory = wasm_bindgen::memory()
                .unchecked_into::<js_sys::WebAssembly::Memory>()
                .buffer();
            let bytes = js_sys::Reflect::get(&memory, &"byteLength".into())
                .ok()
                .and_then(|n| n.as_f64());
            let mut report = json!({"wasmLinearBytes":bytes,"callbacks":self.cpu.len(),"rafFps":1000.*intervals.len() as f64/intervals.iter().sum::<f64>(),
                "callbackP50Ms":percentile(&self.cpu,0.5),"callbackP95Ms":percentile(&self.cpu,0.95),"frameIntervalP95Ms":percentile(&ordered,0.95),
                "intervalsOver25Ms":intervals.iter().filter(|t|**t>25.).count()});
            for (name, samples) in ["solverP95Ms", "canvasP95Ms", "svgP95Ms", "domP95Ms"]
                .into_iter()
                .zip(&mut self.stages)
            {
                samples.sort_by(f64::total_cmp);
                report[name] = percentile(samples, 0.95).into();
                samples.clear();
            }
            let _ = self
                .root
                .set_attribute("data-measurement", &report.to_string());
            self.times.clear();
            self.cpu.clear();
        }
    }
}
fn activate(doc: &Document, selector: &str) -> Result<(), JsValue> {
    let node = doc
        .query_selector(selector)?
        .ok_or_else(|| JsValue::from_str(selector))?;
    let event = web_sys::Event::new("click")?;
    event.init_event_with_bubbles_and_cancelable("click", true, true);
    node.dispatch_event(&event)?;
    Ok(())
}
struct Run {
    index: usize,
    phase: u8,
    since: f64,
    rows: Vec<Value>,
    idle: String,
    history_at_start: usize,
}
fn poll(doc: &Document, run: &mut Run) -> Result<bool, JsValue> {
    let win = doc.default_view().unwrap();
    let now = win.performance().unwrap().now();
    if doc.hidden() {
        return Err("Measurement interrupted by a hidden tab".into());
    }
    let scenarios = [
        "benchmark.overview",
        "benchmark.chart",
        "benchmark.full_history",
    ];
    let scenario = scenarios[run.index % scenarios.len()];
    let full_history = scenario == "benchmark.full_history";
    let timeout = if full_history && run.phase == 4 {
        120_000.
    } else {
        25_000.
    };
    if now - run.since > timeout {
        return Err("Browser benchmark timed out".into());
    }
    let iframe = el(doc, "app")?.dyn_into::<HtmlIFrameElement>()?;
    let inner = iframe
        .content_document()
        .ok_or("Frame document unavailable")?;
    let root = inner
        .document_element()
        .ok_or("Frame has no document element")?;
    let width = if run.index < scenarios.len() {
        1280
    } else {
        390
    };
    let speed = if full_history { 2.0 } else { DEFAULT_RUN_SPEED };
    match run.phase {
        0 => {
            if inner
                .query_selector("#engine-interaction[data-time]")?
                .is_none()
            {
                return Ok(false);
            }
            iframe.set_width(&width.to_string());
            iframe.set_height(if width == 390 { "1200" } else { "900" });
            root.remove_attribute("data-record")?;
            activate(&inner, "#reset")?;
            // The iframe owns this select and has its own HTMLSelectElement constructor.
            let picker = el(&inner, "speed")?.unchecked_into::<web_sys::HtmlSelectElement>();
            picker.set_value(&speed.to_string());
            picker.dispatch_event(&web_sys::Event::new("change")?)?;
            el(doc, "status")?.set_text_content(Some(&message(
                "benchmark.measuring",
                &[tr(scenario), &width.to_string()],
            )));
        }
        1 => {
            if scenario != "benchmark.overview" {
                activate(&inner, "[data-component='gas'][role='button']")?;
            }
        }
        2 => {
            if scenario != "benchmark.overview" {
                activate(&inner, "[data-formula='0']")?;
            }
        }
        3 => {
            activate(&inner, "#run")?;
            activate(&inner, "#kick")?;
        }
        4 => {
            if now - run.since < 600. {
                return Ok(false);
            }
            let selector = if scenario == "benchmark.overview" {
                "#physics-panel[data-selected='overview'] [data-history-samples]"
            } else {
                "#physics-panel[data-selected='gas'][data-formula-view='0'] [data-history-samples]"
            };
            let Some(chart) = inner.query_selector(selector)? else {
                return Ok(false);
            };
            run.history_at_start = chart
                .get_attribute("data-history-samples")
                .and_then(|n| n.parse().ok())
                .ok_or("Missing chart history length")?;
            if full_history && run.history_at_start < HISTORY_CAPACITY {
                return Ok(false);
            }
            root.remove_attribute("data-measurement")?;
            root.set_attribute("data-record", "")?;
        }
        5 => {
            if now - run.since < 8200. {
                return Ok(false);
            }
            root.remove_attribute("data-record")?;
            activate(&inner, "#run")?;
        }
        6 => {
            let Some(raw) = root.get_attribute("data-measurement") else {
                return Ok(false);
            };
            let mut row: Value =
                serde_json::from_str(&raw).map_err(|e| JsValue::from_str(&e.to_string()))?;
            row["viewportWidth"] = width.into();
            row["scenario"] = scenario.trim_start_matches("benchmark.").into();
            row["playbackSpeed"] = speed.into();
            row["historySamplesAtStart"] = run.history_at_start.into();
            let table_row = doc.create_element("tr")?;
            for key in [
                "viewportWidth",
                "scenario",
                "rafFps",
                "callbackP50Ms",
                "callbackP95Ms",
                "intervalsOver25Ms",
            ] {
                let td = doc.create_element("td")?;
                let value = row[key]
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("{:.2}", row[key].as_f64().unwrap_or(0.)));
                if key == "scenario" {
                    td.set_attribute("data-i18n", scenario)?;
                    td.set_text_content(Some(tr(scenario)));
                } else {
                    td.set_attribute("data-number", &value)?;
                    td.set_text_content(Some(&decimal(value)));
                }
                table_row.append_child(&td)?;
            }
            doc.query_selector("#results tbody")?
                .unwrap()
                .append_child(&table_row)?;
            el(doc, "results")?.remove_attribute("hidden")?;
            run.rows.push(row);
            run.index += 1;
            if run.index < 2 * scenarios.len() {
                run.phase = 0;
                run.since = now;
                return Ok(false);
            }
            run.idle = root.get_attribute("data-callbacks").unwrap_or_default();
        }
        _ => {
            if now - run.since < 500. {
                return Ok(false);
            }
            if root.get_attribute("data-callbacks").as_ref() != Some(&run.idle) {
                return Err("Paused player requested a frame".into());
            }
            if el(&inner, "player-error")?
                .text_content()
                .is_some_and(|s| !s.is_empty())
            {
                return Err("The player reported an error".into());
            }
            let report = json!({"environment":win.navigator().user_agent()?,"measuredAt":js_sys::Date::new_0().to_iso_string().as_string(),"devicePixelRatio":win.device_pixel_ratio(),"pausedCallbacksIn500Ms":0,"rows":run.rows,"scope":"Visible browser RAF intervals and callback CPU time"});
            let link = el(doc, "download")?;
            if let Some(old) = link.get_attribute("href") {
                web_sys::Url::revoke_object_url(&old)?;
            }
            let items = js_sys::Array::of1(&report.to_string().into());
            let blob = web_sys::Blob::new_with_str_sequence(&items)?;
            link.set_attribute("href", &web_sys::Url::create_object_url_with_blob(&blob)?)?;
            link.set_attribute("download", "stirling-browser-performance.json")?;
            link.remove_attribute("hidden")?;
            el(doc, "status")?.set_attribute("data-i18n", "benchmark.complete")?;
            el(doc, "status")?.set_text_content(Some(tr("benchmark.complete")));
            return Ok(true);
        }
    }
    run.phase += 1;
    run.since = now;
    Ok(false)
}
pub(crate) fn mount(doc: Document) -> Result<(), JsValue> {
    let page = doc.clone();
    crate::localization::install(&doc, move || {
        let cells = page.query_selector_all("[data-number]")?;
        for i in 0..cells.length() {
            let td = cells.item(i).unwrap().unchecked_into::<Element>();
            td.set_text_content(Some(&decimal(td.get_attribute("data-number").unwrap())));
        }
        if let Some(input) = el(&page, "app")?
            .dyn_into::<HtmlIFrameElement>()?
            .content_document()
            .and_then(|inner| inner.get_element_by_id("language-picker"))
            .map(|e| e.unchecked_into::<web_sys::HtmlSelectElement>())
            && input.value() != Language::current().tag()
        {
            input.set_value(Language::current().tag());
            input.dispatch_event(&web_sys::Event::new("change")?)?;
        }
        Ok(())
    })?;
    let button = el(&doc, "start")?.dyn_into::<HtmlElement>()?;
    let state = Rc::new(RefCell::new(None::<Run>));
    let run = state.clone();
    let page = doc.clone();
    let start = Closure::<dyn FnMut()>::new(move || {
        let _ = el(&page, "status").unwrap().remove_attribute("data-i18n");
        let _ = el(&page, "language-picker")
            .unwrap()
            .set_attribute("disabled", "");
        let _ = el(&page, "start").unwrap().set_attribute("disabled", "");
        let _ = el(&page, "download").unwrap().set_attribute("hidden", "");
        page.query_selector("#results tbody")
            .unwrap()
            .unwrap()
            .set_inner_html("");
        *run.borrow_mut() = Some(Run {
            index: 0,
            phase: 0,
            since: page.default_view().unwrap().performance().unwrap().now(),
            rows: vec![],
            idle: String::new(),
            history_at_start: 0,
        });
    });
    button.remove_attribute("disabled")?;
    button.set_onclick(Some(start.as_ref().unchecked_ref()));
    start.forget();
    let timer = Closure::<dyn FnMut()>::new(move || {
        let mut state = state.borrow_mut();
        if let Some(run) = state.as_mut() {
            match poll(&doc, run) {
                Ok(false) => return,
                Ok(true) => {}
                Err(e) => {
                    web_sys::console::warn_1(&e);
                    let status = el(&doc, "status").unwrap();
                    let _ = status.set_attribute("data-i18n", "benchmark.failed");
                    status.set_text_content(Some(tr("benchmark.failed")));
                }
            }
            *state = None;
            let _ = el(&doc, "language-picker")
                .unwrap()
                .remove_attribute("disabled");
            let _ = el(&doc, "start").unwrap().remove_attribute("disabled");
        }
    });
    web_sys::window()
        .unwrap()
        .set_interval_with_callback_and_timeout_and_arguments_0(
            timer.as_ref().unchecked_ref(),
            100,
        )?;
    timer.forget();
    Ok(())
}
