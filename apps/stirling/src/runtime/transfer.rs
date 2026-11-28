//! Local trial files and the CSV observation window.
use super::*;
use stirling_experiment::{Calibration, Experiment};

pub(super) fn install(document: &Document, runtime: &Rc<RefCell<Runtime>>) -> Result<(), JsValue> {
    for id in ["export-csv", "export-trial"] {
        let anchor = el(document, id)?;
        let link = anchor.clone();
        let rt = runtime.clone();
        let mut previous = None;
        on(&anchor, "click", move |event| {
            let rt = rt.borrow();
            let run = &rt.state.experiment;
            let result = if id == "export-trial" {
                run.export_trial().map_err(err)
            } else {
                let mut csv = crate::experiment::csv_header();
                for reading in run.history().iter() {
                    csv.push('\n');
                    csv.push_str(&crate::experiment::csv_row(reading));
                }
                Ok(csv)
            }
            .and_then(|text| {
                web_sys::Blob::new_with_str_sequence(&js_sys::Array::of1(&text.into()))
            })
            .and_then(|blob| web_sys::Url::create_object_url_with_blob(&blob));
            match result {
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
    let input: HtmlInputElement = el(document, "import-trial")?.dyn_into()?;
    let picker = input.clone();
    let rt = runtime.clone();
    on(&input, "change", move |_| {
        let Some(file) = picker.files().and_then(|f| f.get(0)) else {
            return;
        };
        picker.set_disabled(true);
        let picker = picker.clone();
        let rt = rt.clone();
        js_sys::futures::spawn_local(async move {
            let result = async {
                let text = file.text().await?.as_string().ok_or("Invalid file text")?;
                let run = if let Ok(calibration) = serde_json::from_str::<Calibration>(&text) {
                    Experiment::calibrated(calibration)
                } else {
                    Experiment::import_trial(&text)
                }
                .map_err(err)?;
                let mut rt = rt.borrow_mut();
                el(&rt.document, "imported-option")?.remove_attribute("hidden")?;
                el(&rt.document, "start-condition")?
                    .dyn_into::<HtmlSelectElement>()?
                    .set_value("imported");
                rt.state.import_experiment(run);
                rt.last_timestamp = None;
                rt.last_controls = None;
                rt.invalidate();
                Ok::<(), JsValue>(())
            }
            .await;
            let message = if let Err(reason) = result {
                web_sys::console::warn_1(&reason);
                tr("error.import")
            } else {
                tr("settings.imported")
            };
            if let Ok(status) = el(&rt.borrow().document, "trial-status") {
                status.set_text_content(Some(message));
            }
            picker.set_value("");
            picker.set_disabled(false);
        });
    })
}
