//! The attribute boxes of Windows entries and the flag boxes of macOS entries on the General tab.

use super::Properties;
use super::boxes::{state_of, toggle_bit};
use super::edit::Pending;
use super::model::{Check, Item, heading, note};
use super::subject::Subject;
use fx_core::meta::{
    ATTRIBUTE_ARCHIVE, ATTRIBUTE_HIDDEN, ATTRIBUTE_NOT_INDEXED, ATTRIBUTE_READONLY,
    ATTRIBUTE_SYSTEM, EntryMeta, FLAG_HIDDEN, FLAG_LOCKED, Identity, ModeChange,
};
use std::path::PathBuf;

/// "System" marks operating system files and is only shown.
const ATTRIBUTES: [(&str, u32, bool); 5] = [
    ("props.attr.readonly", ATTRIBUTE_READONLY, true),
    ("props.attr.hidden", ATTRIBUTE_HIDDEN, true),
    ("props.attr.system", ATTRIBUTE_SYSTEM, false),
    ("props.attr.archive", ATTRIBUTE_ARCHIVE, true),
    ("props.attr.not_indexed", ATTRIBUTE_NOT_INDEXED, true),
];

const FLAGS: [(&str, u32, bool); 2] = [
    ("props.flag.locked", FLAG_LOCKED, true),
    ("props.attr.hidden", FLAG_HIDDEN, true),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    Windows,
    Mac,
}

impl System {
    fn boxes(self) -> &'static [(&'static str, u32, bool)] {
        match self {
            Self::Windows => &ATTRIBUTES,
            Self::Mac => &FLAGS,
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Windows => "props.attributes",
            Self::Mac => "props.flags",
        }
    }

    fn value(self, meta: &EntryMeta) -> Option<u32> {
        match self {
            Self::Windows => meta.windows.as_ref().map(|w| w.attributes),
            Self::Mac => meta.mac.as_ref().map(|m| m.flags),
        }
    }

    fn change(self, pending: &Pending) -> ModeChange {
        match self {
            Self::Windows => pending.windows.attributes,
            Self::Mac => pending.flags,
        }
    }

    fn change_mut(self, pending: &mut Pending) -> &mut ModeChange {
        match self {
            Self::Windows => &mut pending.windows.attributes,
            Self::Mac => &mut pending.flags,
        }
    }
}

fn metas(subjects: &[Subject]) -> impl Iterator<Item = &EntryMeta> {
    subjects.iter().filter_map(|s| s.meta.as_ref().ok())
}

/// The bits of the readable entries; `None` unless there are some and all are of one system.
fn values(subjects: &[Subject]) -> Option<(System, Vec<u32>)> {
    [System::Windows, System::Mac]
        .into_iter()
        .find_map(|system| {
            let values: Option<Vec<u32>> = metas(subjects).map(|m| system.value(m)).collect();
            let values = values.filter(|values| !values.is_empty())?;
            Some((system, values))
        })
}

/// macOS lets only the owner change flags; Windows reports a refusal when applying.
fn may_edit(system: System, subjects: &[Subject], identity: &Identity) -> bool {
    let mut owners = metas(subjects).filter_map(|m| m.unix.as_ref());
    system == System::Windows || owners.all(|unix| identity.may_change(unix.uid))
}

pub(super) fn items(subjects: &[Subject], identity: &Identity, pending: &Pending) -> Vec<Item> {
    let Some((system, values)) = values(subjects) else {
        return Vec::new();
    };
    let editable = may_edit(system, subjects, identity);
    let checks = system.boxes().iter().map(|&(key, bit, settable)| {
        let state = state_of(system.change(pending), &values, bit);
        let name = crate::t(key).to_owned();
        (name, Check { bit, state }, settable && editable)
    });
    let label = crate::t(system.heading()).to_owned();
    let mut items = vec![heading(system.heading())];
    if !editable {
        let reason = crate::t("props.flags_not_owner").to_owned();
        items.push(note(reason, false));
    }
    items.push(Item::Attributes {
        label,
        checks: checks.collect(),
    });
    items
}

impl Properties {
    /// A click on an attribute or flag box.
    pub fn toggle_attribute(&mut self, bit: u32) {
        if !self.idle() {
            return;
        }
        let Some(subjects) = self.subjects.as_deref() else {
            return;
        };
        let Some((system, values)) = values(subjects) else {
            return;
        };
        let settable = system.boxes().iter().any(|&(_, b, set)| b == bit && set);
        if !settable || !may_edit(system, subjects, &self.identity) {
            return;
        }
        toggle_bit(system.change_mut(&mut self.pending), &values, bit);
        self.rebuild(self.totals());
    }

    /// The macOS flags Apply has to write; `None` when nothing would change.
    pub(super) fn flags_change(&self) -> Option<(Vec<PathBuf>, ModeChange)> {
        let change = self.pending.flags;
        let readable = self.subjects.as_deref()?.iter().filter(|s| s.meta.is_ok());
        let targets = readable.map(|s| s.path.clone()).collect();
        (!change.is_empty()).then_some((targets, change))
    }
}
