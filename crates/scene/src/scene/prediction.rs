//! Predict each scalar from its value at the preceding angle and the displacement
//! of the previous point along the same axis. Rigid translation then costs zeros.
pub(crate) const SCALE: f64 = 100_000.;
#[derive(Default)]
pub(crate) struct Prediction {
    slots: Vec<i32>,
    cursor: usize,
    displacement: [i32; 2],
}
impl Prediction {
    pub(crate) fn begin_track(&mut self) {
        self.slots.clear();
        self.begin_sample();
    }
    pub(crate) fn begin_sample(&mut self) {
        self.cursor = 0;
        self.displacement = [0; 2];
    }
    pub(crate) fn next(&mut self) -> (&mut i32, &mut i32) {
        if self.cursor == self.slots.len() {
            self.slots.push(0);
        }
        let slot = &mut self.slots[self.cursor];
        let displacement = &mut self.displacement[self.cursor % 2];
        self.cursor += 1;
        (slot, displacement)
    }
}
