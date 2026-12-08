//! The two stacks behind undo and redo.

use super::{Direction, UndoEntry};
use std::time::SystemTime;

/// The most steps kept; the oldest is dropped first.
pub(crate) const CAPACITY: usize = 50;

/// One line of the history window: the operation in words and when it was first recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRow {
    pub label: String,
    pub at: SystemTime,
}

/// Both stacks, newest first, as the history window lists them.
/// Redo rows come first; the row next to the boundary is what redo does next.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UndoHistoryView {
    pub redo: Vec<HistoryRow>,
    pub undo: Vec<HistoryRow>,
}

#[derive(Clone)]
struct Recorded {
    entry: UndoEntry,
    at: SystemTime,
}

/// Entries still to replay in one direction; the next one starts when the job in flight finishes.
pub(crate) struct ReplayRun {
    pub(crate) direction: Direction,
    pub(crate) remaining: usize,
}

#[derive(Default)]
pub(crate) struct History {
    /// The multi-step replay under way, if any.
    pub(crate) run: Option<ReplayRun>,
    /// Why the last multi-step replay stopped early.
    pub(crate) failure: Option<String>,
    undo: Vec<Recorded>,
    redo: Vec<Recorded>,
    /// The direction and recording time of the one undo or redo job in flight, if it is one.
    replaying: Option<(Direction, SystemTime)>,
}

impl History {
    /// A new operation finished: it can be undone, and what was undone before can no longer be redone.
    pub(crate) fn record(&mut self, entry: UndoEntry) {
        self.redo.clear();
        let recorded = Recorded {
            entry,
            at: SystemTime::now(),
        };
        push_capped(&mut self.undo, recorded);
    }

    /// The entry that `begin` would take, left in place.
    pub(crate) fn peek(&self, direction: Direction) -> Option<&UndoEntry> {
        let stack = match direction {
            Direction::Undo => &self.undo,
            Direction::Redo => &self.redo,
        };
        stack.last().map(|recorded| &recorded.entry)
    }

    /// Takes the entry to replay and remembers where its counterpart belongs.
    pub(crate) fn begin(&mut self, direction: Direction) -> Option<UndoEntry> {
        let recorded = self.stack(direction).pop()?;
        self.replaying = Some((direction, recorded.at));
        Some(recorded.entry)
    }

    /// The entry a finished job returned: kept for the opposite action if the job was a replay,
    /// handed back to be recorded as a new operation otherwise.
    pub(crate) fn settle(&mut self, returned: Option<UndoEntry>) -> Option<UndoEntry> {
        let Some((direction, at)) = self.replaying.take() else {
            return returned;
        };
        if let Some(entry) = returned {
            push_capped(self.stack(opposite(direction)), Recorded { entry, at });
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
        self.undo.last().map(|r| r.entry.label())
    }

    pub(crate) fn redo_label(&self) -> Option<String> {
        self.redo.last().map(|recorded| recorded.entry.redo_label())
    }

    pub(crate) fn undo_len(&self) -> usize {
        self.undo.len()
    }

    pub(crate) fn redo_len(&self) -> usize {
        self.redo.len()
    }

    pub(crate) fn view(&self) -> UndoHistoryView {
        UndoHistoryView {
            redo: self.redo.iter().map(redo_row).collect(),
            undo: self.undo.iter().rev().map(undo_row).collect(),
        }
    }

    fn stack(&mut self, direction: Direction) -> &mut Vec<Recorded> {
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

fn undo_row(recorded: &Recorded) -> HistoryRow {
    HistoryRow {
        label: recorded.entry.label(),
        at: recorded.at,
    }
}

/// Labelled as redo will do it; an entry without a counterpart keeps its own label.
fn redo_row(recorded: &Recorded) -> HistoryRow {
    let shown = recorded.entry.mirrored();
    HistoryRow {
        label: shown.as_ref().unwrap_or(&recorded.entry).label(),
        at: recorded.at,
    }
}

fn push_capped(stack: &mut Vec<Recorded>, recorded: Recorded) {
    if stack.len() == CAPACITY {
        stack.remove(0);
    }
    stack.push(recorded);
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
        assert_eq!(history.undo.first().map(|r| &r.entry), Some(&entry(5)));
        assert_eq!(
            history.undo.last().map(|r| &r.entry),
            Some(&entry(CAPACITY + 4))
        );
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
