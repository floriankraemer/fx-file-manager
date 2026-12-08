//! The two stacks behind undo and redo.

use super::{Direction, UndoEntry};

/// The most steps kept; the oldest is dropped first.
pub(crate) const CAPACITY: usize = 50;

#[derive(Default)]
pub(crate) struct History {
    undo: Vec<UndoEntry>,
    redo: Vec<UndoEntry>,
    /// The direction of the one undo or redo job in flight, if it is one.
    replaying: Option<Direction>,
}

impl History {
    /// A new operation finished: it can be undone, and what was undone before can no longer be redone.
    pub(crate) fn record(&mut self, entry: UndoEntry) {
        self.redo.clear();
        push_capped(&mut self.undo, entry);
    }

    /// Takes the entry to replay and remembers where its counterpart belongs.
    pub(crate) fn begin(&mut self, direction: Direction) -> Option<UndoEntry> {
        let entry = self.stack(direction).pop()?;
        self.replaying = Some(direction);
        Some(entry)
    }

    /// The entry a finished job returned: kept for the opposite action if the job was a replay,
    /// handed back to be recorded as a new operation otherwise.
    pub(crate) fn settle(&mut self, returned: Option<UndoEntry>) -> Option<UndoEntry> {
        let Some(direction) = self.replaying.take() else {
            return returned;
        };
        if let Some(entry) = returned {
            push_capped(self.stack(opposite(direction)), entry);
        }
        None
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn undo_label(&self) -> Option<String> {
        self.undo.last().map(UndoEntry::label)
    }

    pub(crate) fn redo_label(&self) -> Option<String> {
        self.redo.last()?.mirrored().map(|entry| entry.label())
    }

    fn stack(&mut self, direction: Direction) -> &mut Vec<UndoEntry> {
        match direction {
            Direction::Undo => &mut self.undo,
            Direction::Redo => &mut self.redo,
        }
    }
}

fn opposite(direction: Direction) -> Direction {
    match direction {
        Direction::Undo => Direction::Redo,
        Direction::Redo => Direction::Undo,
    }
}

fn push_capped(stack: &mut Vec<UndoEntry>, entry: UndoEntry) {
    if stack.len() == CAPACITY {
        stack.remove(0);
    }
    stack.push(entry);
}
