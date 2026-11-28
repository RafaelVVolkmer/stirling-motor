use super::*;
pub(super) fn install(document: &Document, runtime: &Rc<RefCell<Runtime>>) {
    let callback: FrameCallback = Rc::new(RefCell::new(None));
    let frames_runtime = runtime.clone();
    let mut metrics = crate::browser_benchmark::Recorder::for_page(document);
    *callback.borrow_mut() = Some(Closure::<dyn FnMut(f64)>::new(move |now: f64| {
        let mut rt = frames_runtime.borrow_mut();
        let start = metrics.as_ref().map(|m| m.start_frame());
        rt.frame_pending = false;
        let dt = rt
            .last_timestamp
            .map_or(0.0, |last| (now - last).max(0.0) / 1000.0)
            .min(0.25);
        rt.last_timestamp = Some(now);
        if !rt.document.hidden() {
            let was_active = rt.state.mode != PlaybackMode::Paused;
            crate::browser_benchmark::measure(
                metrics.as_ref().map(|m| m.timer()),
                crate::browser_benchmark::Stage::Solver,
                || rt.state.advance(dt),
            );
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
}
