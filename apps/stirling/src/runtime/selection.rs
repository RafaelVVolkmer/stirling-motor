use super::*;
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
        let mut rt = self.runtime.borrow_mut();
        rt.state.select_equation(key, index)?;
        rt.invalidate();
        rt.render()
    }

    pub(super) fn open_guide_chart(&self, group: &str, quantity: &str) -> Result<(), JsValue> {
        let index = crate::catalog::catalog()
            .parts
            .get(group)
            .and_then(|part| part.relations.iter().position(|r| r.result.key == quantity))
            .ok_or("Unknown guide equation")?;
        let doc = self.runtime.borrow().document.clone();
        close_menu(&doc, "cycle-menu", "cycle-toggle");
        self.select_equation(group, index)?;
        if let Some(card) = doc.query_selector("#scene-panel [data-disclosure]")? {
            card.dyn_into::<web_sys::SvgElement>()?.focus()?;
        }
        Ok(())
    }
}
