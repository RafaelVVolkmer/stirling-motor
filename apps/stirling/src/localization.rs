//! Bind localized text to existing DOM nodes while retaining focus and playback.
use stirling_lesson::i18n::{Language, tr};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use web_sys::{Document, HtmlSelectElement};

const PREFERENCE: &str = "stirling.language";

/// Restore an explicit choice. The classroom default is Brazilian Portuguese.
pub(crate) fn restore() {
    let saved = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(PREFERENCE).ok().flatten());
    saved
        .as_deref()
        .and_then(Language::parse)
        .unwrap_or_default()
        .activate();
}

/// Apply plain XML text to its declared DOM text or attribute destination.
fn apply(doc: &Document) -> Result<(), JsValue> {
    if let Some(code) = doc.get_element_by_id("locale-code") {
        code.set_text_content(Some(&Language::current().tag().to_ascii_uppercase()));
    }
    doc.document_element()
        .unwrap()
        .set_attribute("lang", Language::current().tag())?;
    for (marker, attribute) in [
        ("data-i18n", None),
        ("data-i18n-title", Some("title")),
        ("data-i18n-content", Some("content")),
        ("data-i18n-aria-label", Some("aria-label")),
    ] {
        let nodes = doc.query_selector_all(&format!("[{marker}]"))?;
        for index in 0..nodes.length() {
            let el = nodes
                .item(index)
                .unwrap()
                .unchecked_into::<web_sys::Element>();
            let value = tr(&el.get_attribute(marker).unwrap());
            if let Some(name) = attribute {
                el.set_attribute(name, value)?;
            } else {
                el.set_text_content(Some(value));
            }
        }
    }
    Ok(())
}

/// Attach the native select and refresh the currently mounted view in place.
pub(crate) fn install(
    doc: &Document,
    mut refresh: impl FnMut() -> Result<(), JsValue> + 'static,
) -> Result<(), JsValue> {
    let picker: HtmlSelectElement = doc
        .get_element_by_id("language-picker")
        .unwrap()
        .dyn_into()?;
    apply(doc)?;
    picker.set_value(Language::current().tag());
    refresh()?;
    let input = picker.clone();
    let page = doc.clone();
    let callback = Closure::<dyn FnMut() -> Result<(), JsValue>>::new(move || {
        if let Some(language) = Language::parse(&input.value()) {
            language.activate();
            if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten())
            {
                let _ = storage.set_item(PREFERENCE, language.tag());
            }
            apply(&page)?;
            refresh()?;
        }
        Ok(())
    });
    picker.add_event_listener_with_callback("change", callback.as_ref().unchecked_ref())?;
    callback.forget();
    Ok(())
}
