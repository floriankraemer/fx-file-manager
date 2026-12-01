//! Changing Windows attributes and access lists.

use super::edit::Pending;
use super::security::{self, Editable};
use super::{Message, Press, Properties, native};
use crate::ops::plain;
use fx_core::meta::{Account, Right, Sid, WindowsChange, remove_quarantine, unblock};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

impl Properties {
    pub(super) fn idle(&self) -> bool {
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

    pub fn looking_up(&self) -> bool {
        self.looking
    }

    /// Looks the typed name up in the background, as a domain controller may be slow, then adds
    /// the account.
    pub fn add_account(&mut self) {
        let name = self.account_draft.trim().to_owned();
        if name.is_empty() || !self.idle() || self.security().is_none() {
            return;
        }
        self.cancel_lookup();
        self.looking = true;
        self.account_error = None;
        let (request, lookup, generation) = (self.lookups, self.lookup, self.generation);
        let (tx, wake) = (self.tx.clone(), Arc::clone(&self.wake));
        thread::spawn(move || {
            let found = lookup(&name);
            // A closed window has dropped the receiver and wants no answer.
            let _ = tx.send((generation, Message::Looked(request, name, found)));
            wake();
        });
    }

    /// Whatever is still being looked up is no longer wanted.
    pub(super) fn cancel_lookup(&mut self) {
        self.lookups += 1;
        self.looking = false;
    }

    /// Returns false for an answer nobody waits for.
    pub(super) fn looked_up(
        &mut self,
        request: u64,
        name: &str,
        found: io::Result<Account>,
    ) -> bool {
        if !self.looking || request != self.lookups {
            return false;
        }
        self.looking = false;
        match found {
            Ok(account) => {
                // Something typed meanwhile stays.
                if self.account_draft.trim() == name {
                    self.account_draft.clear();
                }
                self.edit_windows(|pending| pending.windows.add(account));
            }
            Err(error) => {
                let args = [("name", name), ("error", &plain(&error))];
                self.account_error = Some(crate::tr("props.sec.unknown_account", &args));
            }
        }
        true
    }

    pub fn press(&mut self, press: Press) {
        match press {
            Press::Remove => self.remove_account(),
            Press::Advanced => self.show_native_security(),
            Press::RemoveMember => self.remove_member(),
            Press::SharingDialog => self.show_sharing_dialog(),
            Press::NetworkCenter => self.open_system(
                "control.exe",
                &["/name", "Microsoft.NetworkAndSharingCenter"],
            ),
            Press::SharingSettings => self.open_system(
                "open",
                &["x-apple.systempreferences:com.apple.Sharing-Settings.extension"],
            ),
            Press::Unblock => self.remove_mark(unblock, "props.unblock_failed"),
            Press::RemoveQuarantine => {
                self.remove_mark(remove_quarantine, "props.remove_quarantine_failed");
            }
        }
    }

    fn remove_account(&mut self) {
        let (Some(_), Some(sid)) = (self.security(), self.selected_account()) else {
            return;
        };
        self.edit_windows(|pending| pending.windows.remove(&sid));
    }

    fn show_native_security(&mut self) {
        let title = crate::t("props.tab.security");
        if let Err(error) = native::show_page(&self.paths[0], title) {
            let args = [("error", plain(&error))];
            let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
            self.error = Some(crate::tr("props.sec.advanced_failed", &args));
        }
    }

    /// Removes a download mark at once, as the systems do, and reads the entry again.
    fn remove_mark(&mut self, remove: fn(&Path) -> io::Result<()>, failed: &'static str) {
        if !self.idle() || self.paths.len() != 1 {
            return;
        }
        match remove(&self.paths[0]) {
            Ok(()) => {
                self.error = None;
                self.load();
            }
            Err(error) => {
                let text = plain(&error);
                self.error = Some(crate::tr(failed, &[("error", &text)]));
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
