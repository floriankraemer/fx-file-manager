//! Which tabs a selection has and what is in them.

use super::edit::Pending;
use super::model::{Item, Tab, TabKind, note};
use super::subject::Subject;
use super::totals::Totals;
use super::{details, general, multi, permissions};
use fx_core::meta::Identity;

/// What the tabs are built from.
pub(super) struct Content<'a> {
    pub subjects: &'a [Subject],
    pub totals: &'a [Totals],
    /// The folders are counted.
    pub done: bool,
    pub identity: &'a Identity,
    pub pending: &'a Pending,
}

/// Tabs without content are left out, except General.
pub(super) fn build(content: &Content) -> Vec<Tab> {
    let permissions = || permissions::items(content.subjects, content.identity, content.pending);
    let tabs = match content.subjects {
        [only] => single(only, content, permissions),
        subjects => vec![
            (
                TabKind::General,
                multi::general(subjects, content.totals, content.done),
            ),
            (TabKind::Permissions, permissions()),
        ],
    };
    tabs.into_iter()
        .filter(|(kind, items)| *kind == TabKind::General || !items.is_empty())
        .map(|(kind, items)| Tab { kind, items })
        .collect()
}

fn single(
    subject: &Subject,
    content: &Content,
    permissions: impl FnOnce() -> Vec<Item>,
) -> Vec<(TabKind, Vec<Item>)> {
    let meta = match &subject.meta {
        Ok(meta) => meta,
        Err(error) => {
            let text = crate::tr("props.cannot_read", &[("error", error)]);
            return vec![(TabKind::General, vec![note(text, true)])];
        }
    };
    let totals = content.totals.first().copied().unwrap_or_default();
    vec![
        (TabKind::General, general::items(subject, meta, totals)),
        (TabKind::Permissions, permissions()),
        (TabKind::Details, details::items(meta)),
    ]
}
