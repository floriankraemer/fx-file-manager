//! What the user changed on the Permissions tab and has not applied yet. Only differences are kept.

use super::model::Tri;
use fx_core::meta::{ModeChange, PERMISSION_BITS, octal, parse_octal};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pending {
    pub mode: ModeChange,
    pub group: Option<u32>,
    pub recursive: bool,
    /// The octal field as typed; `None` while it follows the boxes.
    octal: Option<String>,
}

/// On when every mode has the bit, off when none has.
pub(super) fn shared_bit(modes: &[u32], bit: u32) -> Tri {
    let set = modes.iter().filter(|&&mode| mode & bit != 0).count();
    match set {
        0 => Tri::Off,
        n if n == modes.len() => Tri::On,
        _ => Tri::Mixed,
    }
}

fn bits() -> impl Iterator<Item = u32> {
    (0..12).map(|shift| 1 << shift)
}

impl Pending {
    /// The box of `bit` as it would be after applying.
    pub fn state(&self, modes: &[u32], bit: u32) -> Tri {
        if self.mode.set & bit != 0 {
            Tri::On
        } else if self.mode.clear & bit != 0 {
            Tri::Off
        } else {
            shared_bit(modes, bit)
        }
    }

    /// A click on a box. One that started mixed goes on, off and back to "leave as it is".
    pub fn toggle(&mut self, modes: &[u32], bit: u32) {
        let next = match self.state(modes, bit) {
            Tri::Mixed => Tri::On,
            Tri::On => Tri::Off,
            Tri::Off if shared_bit(modes, bit) == Tri::Mixed => Tri::Mixed,
            Tri::Off => Tri::On,
        };
        self.octal = None;
        self.force(modes, bit, next);
    }

    fn force(&mut self, modes: &[u32], bit: u32, wanted: Tri) {
        self.mode.set &= !bit;
        self.mode.clear &= !bit;
        if wanted == shared_bit(modes, bit) {
            return;
        }
        match wanted {
            Tri::On => self.mode.set |= bit,
            Tri::Off => self.mode.clear |= bit,
            Tri::Mixed => {}
        }
    }

    /// A complete octal number sets all bits; anything else waits to be completed.
    pub fn type_octal(&mut self, modes: &[u32], text: &str) {
        self.octal = Some(text.to_owned());
        let Some(value) = parse_octal(text) else {
            return;
        };
        for bit in bits() {
            let wanted = if value & bit != 0 { Tri::On } else { Tri::Off };
            self.force(modes, bit, wanted);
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
    }

    /// Whether there is anything to write.
    pub fn is_empty(&self) -> bool {
        self.mode.is_empty() && self.group.is_none()
    }
}
