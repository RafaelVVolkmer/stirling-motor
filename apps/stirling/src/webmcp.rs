//! WebMCP tools scoped to the mounted simulation document.
use crate::{catalog::catalog, runtime::UiHandle};
use js_sys::{Array, Function, Promise, Reflect, futures::future_to_promise};
use serde::Deserialize;
use serde_json::{Value, json};
use stirling_lesson::i18n::{Language, tr};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::Document;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    component: String,
    equation: usize,
}

/// Return a machine-readable snapshot in physical units.
fn snapshot(ui: &UiHandle) -> Value {
    let r = ui.snapshot();
    let s = r.reading;
    let group = r.equation_group();
    json!({"language":Language::current().tag(),"time_s":s.state.elapsed,"shaft_angle_deg":r.angle_deg,
    "angular_speed_rad_s":s.state.omega,"pressure_pa":s.sample.pressure,"volume_m3":s.sample.vh+s.sample.vc,
    "base_k":s.state.hot_wall,"flame_gases_k":s.state.plume,"water_present":s.sample.water_present,"water_k":s.water_temperature(),
    "recorded":r.guided,"cutaway":r.cutaway,"stage":r.chapter+1,"view":r.inspector_view.as_str(),"component":group,"highlighted_component":r.selected,"equation":r.formula})
}

/// Return discoverable component IDs and zero-based equation indices.
fn components() -> Value {
    let c = catalog();
    let list: Vec<_> = c
        .parts
        .iter()
        .map(|(id, part)| (id.as_str(), part))
        .chain(std::iter::once(("angles", &c.angle_relations)))
        .map(|(id, part)| {
            let equations: Vec<_> = part
                .relations
                .iter()
                .enumerate()
                .map(|(index, r)| {
                    json!({
                        "index": index,
                        "title": tr(&r.title),
                        "expression": r.expression.format(|q| q.symbol.to_owned()),
                        "effect": tr(&r.effect)
                    })
                })
                .collect();
            json!({"component": id, "title": tr(&part.title), "equations": equations})
        })
        .collect();
    json!(list)
}

/// Build the native descriptor and keep its callback alive while the browser owns it.
fn tool(
    context: &JsValue,
    register: &Function,
    name: &'static str,
    description: &str,
    properties: Value,
    required: &[&str],
    execute: impl Fn(JsValue) -> Result<Value, JsValue> + 'static,
) -> Result<JsValue, JsValue> {
    let descriptor = json!({
        "name": name, "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": required, "additionalProperties": false},
        "annotations": {"readOnlyHint": required.is_empty()}
    });
    let descriptor = js_sys::JSON::parse(&descriptor.to_string())?;
    let callback = Closure::<dyn Fn(JsValue) -> Promise>::new(move |args| {
        match execute(args).and_then(|data| js_sys::JSON::parse(&data.to_string())) {
            Ok(data) => Promise::resolve(&data),
            Err(error) => Promise::reject(&error),
        }
    });
    Reflect::set(&descriptor, &"execute".into(), &callback.into_js_value())?;
    register.call1(context, &descriptor)
}

/// Publish registration outcomes after both synchronous and asynchronous providers settle.
fn report(
    root: web_sys::Element,
    attempts: [(&'static str, Result<JsValue, JsValue>); 3],
) -> Promise {
    let registrations = Array::new();
    for (_, result) in &attempts {
        let registration = match result {
            Ok(value) => Promise::resolve(value),
            Err(reason) => Promise::reject(reason),
        };
        registrations.push(&registration);
    }
    let settled = Promise::all_settled(&registrations);
    future_to_promise(async move {
        let results = Array::from(&settled.await?);
        let mut registered = Vec::new();
        for ((name, _), result) in attempts.into_iter().zip(results.iter()) {
            if Reflect::get(&result, &"status".into())? == "fulfilled" {
                registered.push(name);
            } else {
                web_sys::console::warn_2(
                    &format!("WebMCP registration failed for {name}").into(),
                    &Reflect::get(&result, &"reason".into())?,
                );
            }
        }
        let status = match registered.len() {
            0 => "failed",
            3 => "ready",
            _ => "partial",
        };
        root.set_attribute("data-webmcp-tools", &registered.join(" "))?;
        root.set_attribute("data-webmcp-status", status)?;
        Ok(JsValue::UNDEFINED)
    })
}

/// Register each tool independently on the document API or the navigator preview.
pub(crate) fn register(doc: &Document, ui: UiHandle) -> Result<(), JsValue> {
    let root = doc.document_element().ok_or("Missing document element")?;
    let hosts = [
        JsValue::from(doc.clone()),
        JsValue::from(
            doc.default_view()
                .ok_or("Missing document window")?
                .navigator(),
        ),
    ];
    let Some((ctx, register)) = hosts.into_iter().find_map(|host| {
        let ctx = Reflect::get(&host, &"modelContext".into()).ok()?;
        let register = Reflect::get(&ctx, &"registerTool".into())
            .ok()?
            .dyn_into::<Function>()
            .ok()?;
        Some((ctx, register))
    }) else {
        root.set_attribute("data-webmcp-status", "unavailable")?;
        web_sys::console::info_1(&"WebMCP is unavailable on this page. For local Chrome testing, enable chrome://flags/#enable-webmcp-testing and relaunch Chrome.".into());
        return Ok(());
    };
    const READ: &str = "read_experiment";
    const LIST: &str = "list_equations";
    const SELECT: &str = "select_equation";
    let read = ui.clone();
    let read_result = tool(
        &ctx,
        &register,
        READ,
        "Read the current Stirling experiment, temperatures, shaft and inspector state in SI units.",
        json!({}),
        &[],
        move |_| Ok(snapshot(&read)),
    );
    let list_result = tool(
        &ctx,
        &register,
        LIST,
        "List component IDs and zero-based equation indices, with expressions, localized titles and explanations of when each relation applies.",
        json!({}),
        &[],
        |_| Ok(components()),
    );
    let select_result = tool(
        &ctx,
        &register,
        SELECT,
        "Open a component equation in the inspector without advancing the engine.",
        json!({"component":{"type":"string"},"equation":{"type":"integer","minimum":0}}),
        &["component", "equation"],
        move |input| {
            let text = js_sys::JSON::stringify(&input)?
                .as_string()
                .ok_or("Expected an object")?;
            let selection: Selection =
                serde_json::from_str(&text).map_err(|e| JsValue::from_str(&e.to_string()))?;
            ui.select_equation(&selection.component, selection.equation)?;
            Ok(snapshot(&ui))
        },
    );
    let ready = report(
        root,
        [
            (READ, read_result),
            (LIST, list_result),
            (SELECT, select_result),
        ],
    );
    if let Ok(wait) = Reflect::get(&ctx, &"waitForToolsUntil".into())?.dyn_into::<Function>()
        && let Err(reason) = wait.call1(&ctx, &ready)
    {
        web_sys::console::warn_2(&"WebMCP discovery delay unavailable".into(), &reason);
    }
    Ok(())
}
