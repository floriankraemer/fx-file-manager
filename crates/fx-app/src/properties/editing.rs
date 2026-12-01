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
        self.edit(|pending, _| pending.recursive = recursive);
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
        self.name_error().is_some() || self.pending.octal_is_invalid()
    }

    pub fn can_apply(&self) -> bool {
        let idle = !self.applying && !self.confirming;
        let changed = self.renamed_draft() || self.permission_change().is_some();
        idle && changed && !self.has_invalid_input()
    }

    /// Writes the changes in the background; a recursive one asks for confirmation first.
    /// Nothing happens without a valid change.
    pub fn apply(&mut self) {
        if !self.can_apply() {
            return;
        }
        let recursive = self.permission_change().is_some_and(|(_, c)| c.recursive);
        if recursive {
            self.confirming = true;
        } else {
            self.start();
        }
    }

    /// The question to answer before a recursive apply.
    pub fn confirmation(&self) -> Option<String> {
        if !self.confirming {
            return None;
        }
        Some(match self.paths.as_slice() {
            [only] => crate::tr("props.confirm_recursive", &[("name", &display_name(only))]),
            all => crate::tn("props.confirm_recursive_items", all.len() as u64, &[]),
        })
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
            self.pending = Pending::default();
            self.load();
        }
    }
}
