//! Which tabs a selection has and what is in them.

use super::edit::Pending;
use super::model::{Item, Tab, TabKind, note};
use super::sharing::{self, Sharing};
use super::subject::Subject;
use super::totals::Totals;
use super::{attributes, details, general, multi, permissions, security};
use fx_core::meta::{Failure, Identity};

/// What the tabs are built from.
pub(super) struct Content<'a> {
    pub subjects: &'a [Subject],
    pub totals: &'a [Totals],
    /// Why folders could not be counted.
    pub failures: &'a [Failure],
    /// The folders are counted.
    pub done: bool,
    pub identity: &'a Identity,
    pub pending: &'a Pending,
    pub sharing: Option<&'a Sharing>,
}

/// Tabs without content are left out, except General.
pub(super) fn build(content: &Content) -> Vec<Tab> {
    // Each is empty for entries of the other kind of system.
    let permissions = || {
        let mut items = permissions::items(content.subjects, content.identity, content.pending);
        items.extend(security::items(content.subjects, content.pending));
        items
    };
    let tabs = match content.subjects {
        [only] => single(only, content, permissions),
        subjects => vec![
            (
                TabKind::General,
                multi::general(
                    subjects,
                    content.totals,
                    content.done,
                    content.failures,
                    attributes::items(subjects, content.identity, content.pending),
                ),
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
    let mut general = general::items(subject, meta, totals, content.failures);
    general.extend(attributes::items(
        content.subjects,
        content.identity,
        content.pending,
    ));
    let shared = match subject.is_dir() {
        true => sharing::items(
            content.sharing,
            &sharing::View {
                subject,
                identity: content.identity,
                pending: content.pending,
            },
        ),
        false => Vec::new(),
    };
    vec![
        (TabKind::General, general),
        (TabKind::Permissions, permissions()),
        (TabKind::Sharing, shared),
        (TabKind::Details, details::items(meta)),
    ]
}
