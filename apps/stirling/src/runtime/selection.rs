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
}
