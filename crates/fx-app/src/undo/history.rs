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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn entry(n: usize) -> UndoEntry {
        UndoEntry::CreatedFolder {
            path: PathBuf::from(format!("/f{n}")),
        }
    }

    #[test]
    fn only_the_newest_fifty_are_kept() {
        let mut history = History::default();
        for n in 0..CAPACITY + 5 {
            history.record(entry(n));
        }
        assert_eq!(history.undo.len(), CAPACITY);
        assert_eq!(history.undo.first(), Some(&entry(5)));
        assert_eq!(history.undo.last(), Some(&entry(CAPACITY + 4)));
    }

    #[test]
    fn a_replay_moves_its_result_to_the_other_stack_and_a_new_record_clears_redo() {
        let mut history = History::default();
        history.record(entry(1));
        let taken = history.begin(Direction::Undo).unwrap();
        assert_eq!(history.settle(taken.mirrored()), None);
        assert!(!history.can_undo() && history.can_redo());
        history.record(entry(2));
        assert!(!history.can_redo());
    }

    #[test]
    fn a_failed_replay_drops_the_entry() {
        let mut history = History::default();
        history.record(entry(1));
        history.begin(Direction::Undo).unwrap();
        assert_eq!(history.settle(None), None);
        assert!(!history.can_undo() && !history.can_redo());
    }
}
