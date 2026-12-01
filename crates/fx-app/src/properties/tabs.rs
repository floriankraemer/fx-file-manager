//! Which tabs a selection has and what is in them.

use super::model::{Item, Tab, TabKind, note};
use super::subject::Subject;
use super::totals::Totals;
use super::{details, general, multi, permissions};

/// Tabs without content are left out, except General.
pub(super) fn build(subjects: &[Subject], totals: &[Totals], done: bool) -> Vec<Tab> {
    let tabs = match subjects {
        [only] => single(only, totals.first().copied().unwrap_or_default(), done),
        _ => vec![
            (TabKind::General, multi::general(subjects, totals, done)),
            (TabKind::Permissions, multi::permissions(subjects)),
        ],
    };
    tabs.into_iter()
        .filter(|(kind, items)| *kind == TabKind::General || !items.is_empty())
        .map(|(kind, items)| Tab { kind, items })
        .collect()
}

fn single(subject: &Subject, totals: Totals, done: bool) -> Vec<(TabKind, Vec<Item>)> {
    let meta = match &subject.meta {
        Ok(meta) => meta,
        Err(error) => {
            let text = crate::tr("props.cannot_read", &[("error", error)]);
            return vec![(TabKind::General, vec![note(text, true)])];
        }
    };
    let totals = Totals { done, ..totals };
    vec![
        (TabKind::General, general::items(subject, meta, totals)),
        (TabKind::Permissions, permissions::items(meta)),
        (TabKind::Details, details::items(meta)),
    ]
}
