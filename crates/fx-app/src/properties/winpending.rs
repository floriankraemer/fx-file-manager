//! What the user changed in the Windows boxes and has not applied yet.

use super::boxes::{next, toggle_bit};
use super::model::Tri;
use fx_core::meta::{Account, Dacl, DaclEdit, ModeChange, Right, Sid, plan};

/// The access list of one entry and whether the entry is a folder.
pub(super) type List<'a> = (&'a Dacl, bool);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WinPending {
    pub attributes: ModeChange,
    pub acl: Vec<DaclEdit>,
    /// The account whose boxes are shown.
    pub selected: Option<Sid>,
    /// Accounts the user added, with the names they resolved to.
    pub added: Vec<Account>,
}

/// On when every list gives `sid` the right after the edits, off when none does.
pub(super) fn right_state(
    lists: &[List],
    edits: &[DaclEdit],
    sid: &Sid,
    allow: bool,
    right: Right,
) -> Tri {
    let holds = |&(dacl, folder): &List| {
        let granted = plan(dacl, edits, folder).granted(sid, allow);
        right.is_in(granted.all(), allow)
    };
    match lists.iter().filter(|list| holds(list)).count() {
        0 => Tri::Off,
        n if n == lists.len() => Tri::On,
        _ => Tri::Mixed,
    }
}

impl WinPending {
    pub fn toggle_attribute(&mut self, values: &[u32], bit: u32) {
        toggle_bit(&mut self.attributes, values, bit);
    }

    /// An earlier click on the same box is forgotten, so clicking back leaves no change.
    pub fn toggle_right(&mut self, lists: &[List], sid: &Sid, allow: bool, right: Right) {
        let shown = right_state(lists, &self.acl, sid, allow, right);
        self.acl.retain(|edit| {
            !matches!(edit, DaclEdit::Grant { sid: s, allow: a, right: r, .. }
                if s == sid && *a == allow && *r == right)
        });
        let without = right_state(lists, &self.acl, sid, allow, right);
        let wanted = next(shown, without);
        if wanted == without || wanted == Tri::Mixed {
            return;
        }
        self.acl.push(DaclEdit::Grant {
            sid: sid.clone(),
            allow,
            right,
            on: wanted == Tri::On,
        });
    }

    pub fn add(&mut self, account: Account) {
        let sid = account.sid.clone();
        self.selected = Some(sid.clone());
        if !self.added.iter().any(|known| known.sid == sid) {
            self.added.push(account);
            self.acl.push(DaclEdit::Add(sid));
        }
    }

    pub fn remove(&mut self, sid: &Sid) {
        self.acl.retain(|edit| edit.sid() != sid);
        self.added.retain(|account| &account.sid != sid);
        self.acl.push(DaclEdit::Remove(sid.clone()));
        self.selected = None;
    }

    /// Whether any of `lists` would be written.
    pub fn changes_lists(&self, lists: &[List]) -> bool {
        lists
            .iter()
            .any(|&(dacl, folder)| plan(dacl, &self.acl, folder) != *dacl)
    }
}
