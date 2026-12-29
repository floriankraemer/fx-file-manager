//! The strategy interface of the preview pane: one loader per kind of preview, tried in order.

use super::Preview;
use std::fs::Metadata;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) struct Source<'a> {
    pub path: &'a Path,
    pub meta: Metadata,
}

impl Source<'_> {
    pub fn size(&self) -> u64 {
        self.meta.len()
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Cancel<'a> {
    current: &'a AtomicU64,
    generation: u64,
}

impl<'a> Cancel<'a> {
    pub fn new(current: &'a AtomicU64, generation: u64) -> Self {
        Self {
            current,
            generation,
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.current.load(Ordering::Relaxed) != self.generation
    }
}

#[derive(Debug)]
pub(crate) enum Outcome {
    Done(Preview),
    /// Not this loader's kind of file; the next one gets it.
    Pass,
    Cancelled,
}

pub(crate) trait PreviewLoader: Sync {
    fn load(&self, source: &Source, cancel: &Cancel) -> Outcome;
}
