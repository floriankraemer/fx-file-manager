//! What the user changed on the Permissions tab and has not applied yet. Differences from the selection are kept apart from
//! everything chosen.

use super::boxes::{force, record, state_of, toggle_bit};
use super::model::Tri;
use super::sharedraft::SharePending;
use super::winpending::WinPending;
use fx_core::meta::{ModeChange, PERMISSION_BITS, PermissionChange, octal, parse_octal};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pending {
    pub mode: ModeChange,
    pub group: Option<u32>,
    /// Every bit the user chose, also one the selection already has: what is inside may not.
    chosen_mode: ModeChange,
    chosen_group: Option<u32>,
    pub recursive: bool,
    pub windows: WinPending,
    pub share: SharePending,
    /// macOS file flags.
    pub flags: ModeChange,
    /// The octal field as typed; `None` while it follows the boxes.
    octal: Option<String>,
}

fn bits() -> impl Iterator<Item = u32> {
    (0..12).map(|shift| 1 << shift)
}

impl Pending {
    /// The box of `bit` as it would be after applying.
    pub fn state(&self, modes: &[u32], bit: u32) -> Tri {
        state_of(self.mode, modes, bit)
    }

    /// A click on a box.
    pub fn toggle(&mut self, modes: &[u32], bit: u32) {
        self.octal = None;
        let wanted = toggle_bit(&mut self.mode, modes, bit);
        record(&mut self.chosen_mode, bit, wanted);
    }

    /// A complete octal number sets all bits; anything else waits to be completed.
    pub fn type_octal(&mut self, modes: &[u32], text: &str) {
        self.octal = Some(text.to_owned());
        let Some(value) = parse_octal(text) else {
            return;
        };
        for bit in bits() {
            let wanted = if value & bit != 0 { Tri::On } else { Tri::Off };
            force(&mut self.mode, modes, bit, wanted);
            // Three digits do not speak about the special bits.
            let named = text.len() == 4 || bit < 0o1000;
            record(
                &mut self.chosen_mode,
                bit,
                if named { wanted } else { Tri::Mixed },
            );
        }
    }

    /// The text of the octal field; empty while the entries differ.
    pub fn octal_text(&self, modes: &[u32]) -> String {
        if let Some(typed) = &self.octal {
            return typed.clone();
        }
        if bits().any(|bit| self.state(modes, bit) == Tri::Mixed) {
            return String::new();
        }
        let mode = modes.first().copied().unwrap_or_default();
        octal(self.mode.apply(mode & PERMISSION_BITS))
    }

    pub fn octal_is_invalid(&self) -> bool {
        self.octal
            .as_deref()
            .is_some_and(|text| parse_octal(text).is_none())
    }

    /// Choosing the group every entry already has is no change.
    pub fn choose_group(&mut self, gids: &[u32], gid: u32) {
        let already = gids.iter().all(|&current| current == gid);
        self.group = (!already).then_some(gid);
        self.chosen_group = Some(gid);
    }

    /// What Apply writes. Only differences from the selection, unless the change reaches inside
    /// or moves entries to another group.
    pub fn permission_change(&self, recursive: bool) -> PermissionChange {
        let group = match recursive {
            true => self.chosen_group,
            false => self.group,
        };
        // A group change drops set-id bits that were not chosen, so those count then too.
        let mode = match recursive || group.is_some() {
            true => self.with_chosen(),
            false => self.mode,
        };
        PermissionChange {
            mode,
            group,
            recursive,
        }
    }

    fn with_chosen(&self) -> ModeChange {
        ModeChange {
            set: self.mode.set | self.chosen_mode.set,
            clear: self.mode.clear | self.chosen_mode.clear,
        }
    }

    /// Whether the selection itself would change.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.mode.is_empty() && self.group.is_none()
    }
}
