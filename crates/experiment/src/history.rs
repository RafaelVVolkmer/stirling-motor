//! Bounded snapshots share complete blocks. Only the writable tail is copied after a checkpoint.
use crate::{HISTORY_CAPACITY, Reading};
use std::{
    cell::OnceCell,
    collections::VecDeque,
    ops::{Deref, Index, RangeFrom},
    rc::Rc,
};

const BLOCK: usize = 64;
#[derive(Debug, Default)]
pub struct History {
    blocks: VecDeque<Rc<Vec<Reading>>>,
    offset: usize,
    len: usize,
    contiguous: OnceCell<Rc<VecDeque<Reading>>>,
}
impl Clone for History {
    fn clone(&self) -> Self {
        Self {
            blocks: self.blocks.clone(),
            offset: self.offset,
            len: self.len,
            contiguous: OnceCell::new(),
        }
    }
}
impl History {
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Reading> {
        self.blocks.iter().enumerate().flat_map(|(i, block)| {
            let offset = if i == 0 { self.offset } else { 0 };
            block[offset..].iter()
        })
    }
    pub fn range(&self, range: RangeFrom<usize>) -> impl Iterator<Item = &Reading> {
        let start = range.start + self.offset;
        self.blocks
            .iter()
            .skip(start / BLOCK)
            .enumerate()
            .flat_map(move |(i, block)| block[if i == 0 { start % BLOCK } else { 0 }..].iter())
    }
    pub fn front(&self) -> Option<&Reading> {
        self.blocks.front().map(|block| &block[self.offset])
    }
    pub fn back(&self) -> Option<&Reading> {
        self.blocks.back().and_then(|block| block.last())
    }
    pub(crate) fn contiguous(&self) -> &Rc<VecDeque<Reading>> {
        self.contiguous
            .get_or_init(|| Rc::new(self.iter().copied().collect()))
    }
    pub(crate) fn push(&mut self, r: Reading) {
        self.contiguous.take();
        if self
            .back()
            .is_some_and(|last| last.state.elapsed == r.state.elapsed)
        {
            self.pop_back();
        }
        if self.blocks.back().is_none_or(|tail| tail.len() == BLOCK) {
            self.blocks.push_back(Rc::new(Vec::with_capacity(BLOCK)));
        }
        Rc::make_mut(self.blocks.back_mut().unwrap()).push(r);
        self.len += 1;
        if self.len > HISTORY_CAPACITY {
            self.len -= 1;
            self.offset += 1;
            if self.offset == BLOCK {
                self.blocks.pop_front();
                self.offset = 0;
            }
        }
    }
    pub(crate) fn pop_back(&mut self) {
        self.contiguous.take();
        if let Some(tail) = self.blocks.back_mut() {
            Rc::make_mut(tail).pop();
            self.len -= 1;
            if self.len == 0 {
                self.blocks.clear();
                self.offset = 0;
            } else if tail.is_empty() {
                self.blocks.pop_back();
            }
        }
    }
}
impl Index<usize> for History {
    type Output = Reading;
    fn index(&self, index: usize) -> &Reading {
        let at = index + self.offset;
        &self.blocks[at / BLOCK][at % BLOCK]
    }
}
impl FromIterator<Reading> for History {
    fn from_iter<T: IntoIterator<Item = Reading>>(iter: T) -> Self {
        let mut data = Self::default();
        for r in iter {
            data.push(r);
        }
        data
    }
}
impl Deref for History {
    type Target = VecDeque<Reading>;
    fn deref(&self) -> &Self::Target {
        self.contiguous()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Experiment;

    #[test]
    fn wrapped_blocks_preserve_range_order_and_held_snapshots() {
        let mut history = History::default();
        let mut sample = Experiment::default().reading();
        let count = 2 * HISTORY_CAPACITY + 17;
        for t in 0..count {
            sample.state.elapsed = t as f64;
            history.push(sample);
        }
        let oldest = count - HISTORY_CAPACITY;
        let saved = history.clone();
        history.pop_back();
        sample.state.elapsed = count as f64;
        history.push(sample);
        assert_eq!(saved.back().unwrap().state.elapsed, (count - 1) as f64);
        assert_eq!(history.back().unwrap().state.elapsed, count as f64);
        for start in [
            0,
            1,
            BLOCK - 1,
            BLOCK,
            HISTORY_CAPACITY - 1,
            HISTORY_CAPACITY,
        ] {
            let observed = saved.range(start..).map(|r| r.state.elapsed as usize);
            assert!(observed.eq(oldest + start..count));
        }
        assert_eq!(saved[BLOCK].state.elapsed, (oldest + BLOCK) as f64);
    }
}
