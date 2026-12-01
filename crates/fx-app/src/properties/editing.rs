//! Changing permissions and applying everything the user changed.

use super::apply::{Applied, Apply};
use super::edit::Pending;
use super::permissions::{self, Editable};
use super::{Message, Properties};
use crate::ops::display_name;
use fx_core::meta::PermissionChange;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

impl Properties {
    fn editable(&self) -> Option<Editable> {
        permissions::editable(self.subjects.as_deref()?, &self.identity)
    }

    pub fn applying(&self) -> bool {
        self.applying
    }

    /// Runs `change` if the permissions may be edited now, and redraws the tabs.
    fn edit(&mut self, change: impl FnOnce(&mut Pending, &Editable)) {
        if self.applying || self.confirming {
            return;
        }
        let Some(editable) = self.editable() else {
            return;
        };
        change(&mut self.pending, &editable);
        self.rebuild(self.totals());
    }

    /// A click on the box of a permission bit.
    pub fn toggle(&mut self, bit: u32) {
        self.edit(|pending, editable| pending.toggle(&editable.modes, bit));
    }

    pub fn type_octal(&mut self, text: &str) {
        self.edit(|pending, editable| pending.type_octal(&editable.modes, text));
    }

    /// Only the user's own groups are accepted.
    pub fn choose_group(&mut self, gid: u32) {
        if !self.identity.groups.iter().any(|(id, _)| *id == gid) {
            return;
        }
        self.edit(|pending, editable| pending.choose_group(&editable.gids, gid));
    }

    /// Whether the changes also go to everything inside folders.
    pub fn set_recursive(&mut self, recursive: bool) {
        let idle = !self.applying && !self.confirming;
        if idle && (self.editable().is_some() || self.security().is_some()) {
            self.pending.recursive = recursive;
            self.rebuild(self.totals());
        }
    }

    fn permission_change(&self) -> Option<(Vec<PathBuf>, PermissionChange)> {
        let editable = self.editable().filter(|_| !self.pending.is_empty())?;
        let change = PermissionChange {
            mode: self.pending.mode,
            group: self.pending.group,
            recursive: self.pending.recursive && editable.folders,
        };
        Some((editable.targets, change))
    }

    /// Something typed cannot be used.
    fn has_invalid_input(&self) -> bool {
        self.name_error().is_some() || self.pending.octal_is_invalid() || self.share_is_invalid()
    }

    pub fn can_apply(&self) -> bool {
        let idle = !self.applying && !self.confirming;
        let changed = self.renamed_draft()
            || self.permission_change().is_some()
            || self.windows_change().is_some()
            || self.flags_change().is_some()
            || self.share_job().is_some()
            || self.grant_change().is_some();
        idle && changed && !self.has_invalid_input()
    }

    /// Writes the changes in the background; a recursive one, or one that loosens permissions
    /// for a share, asks for confirmation first.
    /// Nothing happens without a valid change.
    pub fn apply(&mut self) {
        if !self.can_apply() {
            return;
        }
        self.cancel_lookup();
        if self.reaches_inside() || self.grant_change().is_some() {
            self.confirming = true;
        } else {
            self.start();
        }
    }

    /// The change also goes to what is inside folders.
    fn reaches_inside(&self) -> bool {
        self.permission_change().is_some_and(|(_, c)| c.recursive)
            || self
                .windows_change()
                .is_some_and(|(_, c)| c.replace_children)
    }

    /// The question to answer before the apply.
    pub fn confirmation(&self) -> Option<String> {
        if !self.confirming {
            return None;
        }
        let reach = self.reaches_inside().then(|| self.reach_question());
        let questions = [self.grant_question(), reach];
        Some(
            questions
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("\n\n"),
        )
    }

    fn reach_question(&self) -> String {
        let replace = self
            .windows_change()
            .is_some_and(|(_, c)| c.replace_children);
        let (one, many) = match replace {
            true => ("props.confirm_replace", "props.confirm_replace_items"),
            false => ("props.confirm_recursive", "props.confirm_recursive_items"),
        };
        match self.paths.as_slice() {
            [only] => crate::tr(one, &[("name", &display_name(only))]),
            all => crate::tn(many, all.len() as u64, &[]),
        }
    }

    pub fn confirm_recursive(&mut self) {
        if std::mem::take(&mut self.confirming) {
            self.start();
        }
    }

    /// Back to editing; nothing is written.
    pub fn cancel_recursive(&mut self) {
        self.confirming = false;
        self.close_after_apply = false;
    }

    /// The OK button: applies pending changes and closes once they succeeded.
    pub fn confirm(&mut self) {
        if self.applying {
            self.close_after_apply = true;
        } else if self.can_apply() {
            self.apply();
            self.close_after_apply = true;
        } else if !self.confirming {
            // Unusable input keeps the window open so it can be corrected.
            self.closing = !self.has_invalid_input();
        }
    }

    fn start(&mut self) {
        let rename = self.renamed_draft().then(|| {
            let from = self.paths[0].clone();
            let parent = from.parent().unwrap_or(Path::new(""));
            let to = parent.join(&self.name_draft);
            (from, to)
        });
        let job = Apply {
            rename,
            permissions: self.permission_change(),
            windows: self.windows_change(),
            flags: self.flags_change(),
            share: self.share_job(),
            grant: self.grant_change(),
        };
        self.applying = true;
        self.error = None;
        self.control_apply = Arc::default();
        let control = Arc::clone(&self.control_apply);
        let (tx, wake, generation) = (self.tx.clone(), Arc::clone(&self.wake), self.generation);
        thread::spawn(move || {
            let applied = job.run(&control);
            // A closed window has dropped the receiver and wants no answer.
            let _ = tx.send((generation, Message::Applied(Box::new(applied))));
            wake();
        });
    }

    pub(super) fn applied(&mut self, applied: Applied) {
        self.applying = false;
        let close = std::mem::take(&mut self.close_after_apply);
        self.closing = close && applied.error.is_none();
        self.error = applied.error;
        if let Some((to, outcome)) = applied.renamed {
            self.name_draft = display_name(&to);
            self.paths = vec![to];
            self.outcome = Some(outcome);
        }
        if applied.touched {
            let selected = self.pending.windows.selected.take();
            self.pending = Pending::default();
            self.pending.windows.selected = selected;
            self.load();
        }
    }
}
