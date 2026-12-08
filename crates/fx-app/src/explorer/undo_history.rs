//! The undo history window: reading both stacks and replaying several entries, one job at a time.

use super::Explorer;
use crate::ops::NoticeKind;
use crate::undo::{Direction, UndoHistoryView};

/// Entries still to replay in one direction; the next one starts when the job in flight finishes.
pub(super) struct ReplayRun {
    direction: Direction,
    remaining: usize,
}

impl Explorer {
    /// Both stacks, newest first, for the history window.
    pub fn undo_history(&self) -> UndoHistoryView {
        self.history.view()
    }

    /// Why the last multi-step undo or redo stopped early, until the next one starts.
    pub fn undo_failure(&self) -> Option<&str> {
        self.undo_failure.as_deref()
    }

    /// Undoes every entry from the newest down to and including row `index` of `undo_history().undo`.
    pub fn undo_to(&mut self, index: usize) {
        if index < self.history.undo_len() {
            self.start_run(Direction::Undo, index + 1);
        }
    }

    /// Redoes every entry from the next one up to and including row `index` of `undo_history().redo`.
    pub fn redo_to(&mut self, index: usize) {
        if index < self.history.redo_len() {
            self.start_run(Direction::Redo, self.history.redo_len() - index);
        }
    }

    fn start_run(&mut self, direction: Direction, steps: usize) {
        if self.busy() {
            return self.notify(NoticeKind::Error, crate::t("notice.busy"));
        }
        self.undo_failure = None;
        self.replay_run = Some(ReplayRun {
            direction,
            remaining: steps,
        });
        self.next_run_step();
    }

    fn next_run_step(&mut self) {
        let Some(run) = self.replay_run.as_mut() else {
            return;
        };
        if run.remaining == 0 {
            self.replay_run = None;
            return;
        }
        run.remaining -= 1;
        let direction = run.direction;
        self.replay(direction);
        if !self.job_in_flight {
            self.replay_run = None;
        }
    }

    /// Called after every finished job: goes on with the run, or ends it at the first failure.
    /// Notices of steps before the last one are dropped, so one run shows one message.
    pub(super) fn after_job(&mut self, failure: Option<String>) {
        let Some(run) = &self.replay_run else {
            return;
        };
        if failure.is_some() {
            self.undo_failure = failure;
            self.replay_run = None;
            return;
        }
        if run.remaining > 0 {
            self.notices.pop_back();
        }
        self.next_run_step();
    }
}
