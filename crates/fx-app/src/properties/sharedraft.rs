//! What the user wants of a Samba share, compared with what it is. Pure.

use crate::ops::display_name;
use fx_core::meta::share::samba::{self, Access, Problem, Samba, Settings};
use std::path::Path;

pub(super) const ACCESS: [(Access, &str); 3] = [
    (Access::Read, "props.share.read_only"),
    (Access::Full, "props.share.full"),
    (Access::Deny, "props.share.denied"),
];

/// Group and others get these, as the accounts of a share reach the folder through either.
const READ_BITS: u32 = 0o055;
const FULL_BITS: u32 = 0o077;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Draft {
    pub shared: bool,
    pub settings: Settings,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SharePending {
    /// `None` while nothing was touched.
    pub draft: Option<Draft>,
    pub selected: Option<String>,
    /// Also grant the folder permissions the accounts need.
    pub grant: bool,
}

/// The share as it is, or what sharing the folder would start with.
fn baseline(path: &Path, samba: &Samba) -> Draft {
    match &samba.share {
        Some(share) => Draft {
            shared: true,
            settings: share.settings.clone(),
        },
        None => Draft {
            shared: false,
            settings: Settings {
                name: samba::suggested_name(&display_name(path)),
                comment: String::new(),
                access: vec![("Everyone".to_owned(), Access::Read)],
                guest: false,
            },
        },
    }
}

pub(super) fn draft(path: &Path, samba: &Samba, pending: &SharePending) -> Draft {
    let touched = pending.draft.clone();
    touched.unwrap_or_else(|| baseline(path, samba))
}

/// The chosen account, else the first.
pub(super) fn selected<'a>(
    draft: &'a Draft,
    pending: &SharePending,
) -> Option<&'a (String, Access)> {
    let access = &draft.settings.access;
    let chosen = pending.selected.as_ref();
    let found = chosen.and_then(|name| access.iter().find(|(user, _)| user == name));
    found.or(access.first())
}

/// The name of the existing share and what it shall become; `None` when nothing would change.
pub(super) fn change(
    path: &Path,
    samba: &Samba,
    pending: &SharePending,
) -> Option<(Option<String>, Option<Settings>)> {
    let wanted = pending.draft.as_ref()?;
    let unchanged = *wanted == baseline(path, samba);
    let still_off = !wanted.shared && samba.share.is_none();
    if unchanged || still_off {
        return None;
    }
    let current = samba.share.as_ref().map(|s| s.settings.name.clone());
    Some((current, wanted.shared.then(|| wanted.settings.clone())))
}

/// Why the changed share cannot be written.
pub(super) fn problem(path: &Path, samba: &Samba, pending: &SharePending) -> Option<Problem> {
    let (current, wanted) = change(path, samba, pending)?;
    let wanted = wanted?;
    if let Err(problem) = samba::check(&wanted) {
        return Some(problem);
    }
    samba::name_taken(&samba.all, &wanted.name, path, current.as_deref())
        .then_some(Problem::NameTaken)
}

pub(super) fn needed_bits(access: &[(String, Access)]) -> u32 {
    let has = |level| access.iter().any(|(_, a)| *a == level);
    match (has(Access::Full), has(Access::Read)) {
        (true, _) => FULL_BITS,
        (false, true) => READ_BITS,
        (false, false) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fx_core::meta::share::samba::Status;

    #[test]
    fn only_a_draft_that_differs_and_does_something_is_written() {
        let path = Path::new("/srv/site");
        let samba = Samba {
            status: Status::Ready,
            share: None,
            all: Vec::new(),
            guests_allowed: false,
            running: None,
        };
        let mut pending = SharePending {
            draft: Some(baseline(path, &samba)),
            ..SharePending::default()
        };
        assert_eq!(change(path, &samba, &pending), None, "unchanged");
        let draft = pending.draft.as_mut().unwrap();
        draft.settings.comment = "typed".into();
        assert_eq!(change(path, &samba, &pending), None, "still not shared");
        pending.draft.as_mut().unwrap().shared = true;
        let (current, wanted) = change(path, &samba, &pending).unwrap();
        assert_eq!(current, None);
        assert_eq!(wanted.unwrap().comment, "typed");
    }
}
