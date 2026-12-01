//! The attribute boxes of Windows entries on the General tab.

use super::boxes::state_of;
use super::edit::Pending;
use super::model::{Check, Item, heading};
use super::subject::Subject;
use fx_core::meta::{
    ATTRIBUTE_ARCHIVE, ATTRIBUTE_HIDDEN, ATTRIBUTE_NOT_INDEXED, ATTRIBUTE_READONLY,
    ATTRIBUTE_SYSTEM,
};

/// "System" marks operating system files and is only shown.
const ATTRIBUTES: [(&str, u32, bool); 5] = [
    ("props.attr.readonly", ATTRIBUTE_READONLY, true),
    ("props.attr.hidden", ATTRIBUTE_HIDDEN, true),
    ("props.attr.system", ATTRIBUTE_SYSTEM, false),
    ("props.attr.archive", ATTRIBUTE_ARCHIVE, true),
    ("props.attr.not_indexed", ATTRIBUTE_NOT_INDEXED, true),
];

/// The attributes of the readable entries; `None` unless there are some and all have them.
pub(super) fn values(subjects: &[Subject]) -> Option<Vec<u32>> {
    let metas = subjects.iter().filter_map(|s| s.meta.as_ref().ok());
    let values: Option<Vec<u32>> = metas
        .map(|meta| meta.windows.as_ref().map(|w| w.attributes))
        .collect();
    values.filter(|values| !values.is_empty())
}

/// Only the attributes a user may set.
pub(super) fn may_set(bit: u32) -> bool {
    ATTRIBUTES
        .iter()
        .any(|&(_, b, enabled)| b == bit && enabled)
}

pub(super) fn items(subjects: &[Subject], pending: &Pending) -> Vec<Item> {
    let Some(values) = values(subjects) else {
        return Vec::new();
    };
    let checks = ATTRIBUTES.map(|(key, bit, enabled)| {
        let state = state_of(pending.windows.attributes, &values, bit);
        (crate::t(key).to_owned(), Check { bit, state }, enabled)
    });
    vec![
        heading("props.attributes"),
        Item::Attributes {
            checks: checks.to_vec(),
        },
    ]
}
