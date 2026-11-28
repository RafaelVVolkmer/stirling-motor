use crate::{canvas::CanvasBackend, catalog::catalog, panels, player, scene::EngineScene};
use std::cell::RefCell;
use std::rc::Rc;
use stirling_lesson::i18n::{Language, tr};
use wasm_bindgen::{JsCast, JsValue, prelude::wasm_bindgen};
use web_sys::HtmlCanvasElement;

/// Mount the classroom app or the performance view when a browser document exists.
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    console_error_panic_hook::set_once();
    // A non-browser WASM host can exercise the model and recording renderer.
    let Some(window) = web_sys::window() else {
        return Ok(());
    };
    let page = window.document().ok_or("Browser document unavailable")?;
    crate::localization::restore();
    if page.get_element_by_id("benchmark-page").is_some() {
        return crate::browser_benchmark::mount(page);
    }
    let scene = EngineScene::bundled().map_err(|e| JsValue::from_str(&e))?;
    let interaction =
        crate::interaction::Interaction::bundled().map_err(|e| JsValue::from_str(&e))?;
    let backend = Rc::new(RefCell::new(None::<CanvasBackend>));
    let copy = backend.clone();
    let mut exterior = None;
    let mut previous_scene = None;
    let mut previous_panel = None;
    let mut previous_language = Language::current();
    let mut previous_selection = None::<(Option<String>, Option<usize>, player::InspectorView)>;
    let mut panel_renderer = None;
    let mut list_scroll = 0;
    let mut previous_layout = None;
    let mut previous_height = 0.;
    let document = web_sys::window().unwrap().document().unwrap();
    use crate::browser_benchmark::{Stage, clock, measure};
    let timer = clock(&document);
    let handle = crate::runtime::mount(
        move |request, scale| {
            let mut backend = copy.borrow_mut();
            if backend.as_ref().is_none_or(|b| b.scale != scale) {
                let canvas: HtmlCanvasElement = document
                    .get_element_by_id("scene-canvas")
                    .unwrap()
                    .dyn_into()?;
                *backend = Some(CanvasBackend::new(canvas, scale)?);
            }
            let pose = stirling_scene::Pose::from(&request.reading);
            let scene_key = (request.angle_deg, pose, request.cutaway, scale);
            if previous_scene != Some(scene_key) {
                measure(timer.as_ref(), Stage::Canvas, || {
                    let frame = if request.cutaway {
                        scene.physical_frame(request.angle_deg, pose)
                    } else {
                        if exterior.is_none() {
                            exterior =
                                Some(scene.exterior_view().map_err(|e| JsValue::from_str(&e))?);
                        }
                        exterior
                            .as_ref()
                            .unwrap()
                            .evaluate_pose(request.angle_deg, Some(pose))
                    };
                    backend.as_mut().unwrap().render(&frame)
                })?;
                previous_scene = Some(scene_key);
            }
            if previous_language != Language::current() {
                previous_selection = None;
                previous_panel = None;
                previous_language = Language::current();
            }
            let selection = (
                request.selected.clone(),
                request.formula,
                request.inspector_view,
            );
            let panel_state = (
                selection.clone(),
                request.panel_width,
                request.history_revision,
                request.elapsed_seconds.to_bits(),
                request.guided,
                document
                    .get_element_by_id("formula-scroll")
                    .unwrap()
                    .client_height(),
            );
            if previous_panel.as_ref() != Some(&panel_state) {
                let panel = panel_renderer.get_or_insert_with(|| {
                    crate::svg_panel::SvgPanel::new(
                        document.get_element_by_id("scene-panel").unwrap(),
                    )
                });
                let (markup, height) = measure(timer.as_ref(), Stage::Svg, || {
                    panels::inspector_svg(&request)
                });
                let root = document.get_element_by_id("scene-panel").unwrap();
                let inspector_had_focus = document
                    .active_element()
                    .is_some_and(|item| item.closest("#scene-panel").ok().flatten().is_some());
                let viewport = document.get_element_by_id("formula-scroll").unwrap();
                if previous_selection.as_ref() != Some(&selection)
                    && viewport.has_attribute("data-opening")
                {
                    if let Some(ghost) = viewport.query_selector(".departing-equations")? {
                        ghost.remove();
                    }
                    viewport.remove_attribute("data-opening")?;
                }
                let opening = previous_selection.as_ref().is_some_and(|p| {
                    p.0 == selection.0
                        && p.2 == selection.2
                        && p.1.is_none()
                        && selection.1.is_some()
                });
                let returning = previous_selection.as_ref().is_some_and(|p| {
                    p.0 == selection.0
                        && p.2 == selection.2
                        && p.1.is_some()
                        && selection.1.is_none()
                });
                let origin = if opening {
                    list_scroll = viewport.scroll_top();
                    crate::inspector_layout::capture(&document, selection.1)?
                } else {
                    None
                };
                if height != previous_height {
                    root.set_attribute("height", &height.to_string())?;
                    root.set_attribute("viewBox", &format!("0 0 660 {height}"))?;
                    previous_height = height;
                }
                measure(timer.as_ref(), Stage::Dom, || panel.update(markup))?;
                let detail = selection.2 != player::InspectorView::Angles
                    && (selection.0.is_none() || selection.1.is_some());
                let layout = (
                    detail,
                    height.to_bits(),
                    request.panel_width,
                    viewport.client_height(),
                    selection.clone(),
                );
                if previous_layout.as_ref() != Some(&layout) {
                    crate::inspector_layout::apply(&document, height, detail)?;
                    previous_layout = Some(layout);
                }
                if let Some((ghost, offset)) = origin {
                    crate::inspector_layout::animate(&document, ghost, offset)?;
                }
                if previous_selection.as_ref() != Some(&selection) {
                    let angles = request.inspector_view == player::InspectorView::Angles;
                    document
                        .get_element_by_id("inspector")
                        .unwrap()
                        .set_attribute("data-view", request.inspector_view.as_str())?;
                    document
                        .get_element_by_id("component-picker")
                        .unwrap()
                        .dyn_into::<web_sys::HtmlSelectElement>()?
                        .set_value(request.selected.as_deref().unwrap_or(""));
                    let overview = request.selected.is_none() && !angles;
                    let back = document.get_element_by_id("inspector-back").unwrap();
                    if overview {
                        back.set_attribute("hidden", "")?;
                    } else {
                        back.remove_attribute("hidden")?;
                    }
                    let part = catalog().part(request.selected.as_deref(), angles);
                    document
                        .get_element_by_id("component-title")
                        .unwrap()
                        .set_text_content(Some(if overview {
                            tr("inspector.overview")
                        } else {
                            tr(&part.title)
                        }));
                    document
                        .get_element_by_id("legend-content")
                        .unwrap()
                        .set_inner_html(&if overview {
                            panels::overview_legend()
                        } else {
                            panels::legend_html(part, request.formula)
                        });
                    let scroll = document.get_element_by_id("formula-scroll").unwrap();
                    scroll.set_scroll_top(if returning { list_scroll } else { 0 });
                    for id in ["formulas", "angles"] {
                        let tab_id = format!("tab-{id}");
                        let tab = document.get_element_by_id(&tab_id).unwrap();
                        let active = request.inspector_view.as_str() == id;
                        tab.set_attribute("aria-selected", if active { "true" } else { "false" })?;
                        tab.set_attribute("tabindex", if active { "0" } else { "-1" })?;
                        if active {
                            scroll.set_attribute("aria-labelledby", &tab_id)?;
                        }
                    }
                    if let Some(previous) = &previous_selection
                        && inspector_had_focus
                        && previous.0 == request.selected
                        && previous.2 == request.inspector_view
                        && previous.1 != request.formula
                    {
                        let focus = if request.formula.is_some() {
                            "all".into()
                        } else {
                            previous.1.unwrap_or(0).to_string()
                        };
                        if let Some(node) =
                            root.query_selector(&format!("[data-formula='{focus}']"))?
                        {
                            let _ = node.dyn_into::<web_sys::SvgElement>()?.focus();
                        }
                    }
                    previous_selection = Some(selection);
                }
                previous_panel = Some(panel_state);
            }
            Ok(())
        },
        interaction,
    )?;
    crate::webmcp::register(&page, handle)
}
