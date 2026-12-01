//! Changing Windows attributes and access lists.

use super::edit::Pending;
use super::security::{self, Editable};
use super::{Press, Properties, attributes, native};
use crate::ops::plain;
use fx_core::meta::{Right, Sid, WindowsChange, unblock};
use std::path::PathBuf;

impl Properties {
    fn idle(&self) -> bool {
        !self.applying && !self.confirming
    }

    pub(super) fn security(&self) -> Option<Editable> {
        security::editable(self.subjects.as_deref()?)
    }

    /// Runs `change` while editing is possible, and redraws the tabs.
    fn edit_windows(&mut self, change: impl FnOnce(&mut Pending)) {
        if self.idle() {
            change(&mut self.pending);
            self.rebuild(self.totals());
        }
    }

    /// A click on an attribute box.
    pub fn toggle_attribute(&mut self, bit: u32) {
        let values = self.subjects.as_deref().and_then(attributes::values);
        let Some(values) = values.filter(|_| attributes::may_set(bit)) else {
            return;
        };
        self.edit_windows(|pending| pending.windows.toggle_attribute(&values, bit));
    }

    fn selected_account(&self) -> Option<Sid> {
        security::selected(self.subjects.as_deref()?, &self.pending)
    }

    /// Shows the boxes of another account; also possible when nothing can be changed.
    pub fn select_account(&mut self, sid: &Sid) {
        self.pending.windows.selected = Some(sid.clone());
        self.rebuild(self.totals());
    }

    /// A click on an allow or deny box of the shown account.
    pub fn toggle_right(&mut self, right: Right, allow: bool) {
        let (Some(editable), Some(sid)) = (self.security(), self.selected_account()) else {
            return;
        };
        self.edit_windows(|pending| {
            let lists = editable.lists();
            pending.windows.toggle_right(&lists, &sid, allow, right);
        });
    }

    /// The text of the field that names an account to add.
    pub fn account_draft(&mut self) -> &mut String {
        &mut self.account_draft
    }

    pub fn account_error(&self) -> Option<&str> {
        self.account_error.as_deref()
    }

    /// Looks the typed name up and adds the account.
    // ponytail: looked up on the UI thread; move to a worker if slow domain controllers freeze it.
    pub fn add_account(&mut self) {
        let name = self.account_draft.trim().to_owned();
        if name.is_empty() || !self.idle() || self.security().is_none() {
            return;
        }
        match (self.lookup)(&name) {
            Ok(account) => {
                self.account_draft.clear();
                self.account_error = None;
                self.edit_windows(|pending| pending.windows.add(account));
            }
            Err(error) => {
                let args = [("name", name.as_str()), ("error", &plain(&error))];
                self.account_error = Some(crate::tr("props.sec.unknown_account", &args));
            }
        }
    }

    pub fn press(&mut self, press: Press) {
        match press {
            Press::Remove => self.remove_account(),
            Press::Advanced => self.show_native_security(),
            Press::Unblock => self.unblock(),
        }
    }

    fn remove_account(&mut self) {
        let (Some(_), Some(sid)) = (self.security(), self.selected_account()) else {
            return;
        };
        self.edit_windows(|pending| pending.windows.remove(&sid));
    }

    fn show_native_security(&mut self) {
        if let Err(error) = native::show_security(&self.paths[0]) {
            let args = [("error", plain(&error))];
            let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
            self.error = Some(crate::tr("props.sec.advanced_failed", &args));
        }
    }

    /// Takes effect at once, like in Windows, and reads the entry again.
    fn unblock(&mut self) {
        if !self.idle() || self.paths.len() != 1 {
            return;
        }
        match unblock(&self.paths[0]) {
            Ok(()) => {
                self.error = None;
                self.load();
            }
            Err(error) => {
                let text = plain(&error);
                self.error = Some(crate::tr("props.unblock_failed", &[("error", &text)]));
            }
        }
    }

    /// What Apply has to write on Windows; `None` when nothing would change.
    pub(super) fn windows_change(&self) -> Option<(Vec<PathBuf>, WindowsChange)> {
        let subjects = self.subjects.as_deref()?;
        let security = self.security();
        let pending = &self.pending.windows;
        let lists_change = security
            .as_ref()
            .is_some_and(|s| pending.changes_lists(&s.lists()));
        let change = WindowsChange {
            attributes: pending.attributes,
            acl: match lists_change {
                true => pending.acl.clone(),
                false => Vec::new(),
            },
            replace_children: self.pending.recursive && security.is_some_and(|s| s.folders),
        };
        let targets = subjects.iter().filter(|s| s.meta.is_ok());
        let targets = targets.map(|s| s.path.clone()).collect();
        (!change.is_empty()).then_some((targets, change))
    }
}
