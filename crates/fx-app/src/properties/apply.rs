//! The background side of Apply: the new name first, then the permissions.

use crate::ops::{Job, NoticeKind, Outcome, plain};
use fx_core::WalkControl;
use fx_core::meta::{ApplyReport, PermissionChange, apply_permissions};
use std::path::PathBuf;

#[derive(Debug, Default)]
pub(super) struct Apply {
    pub rename: Option<(PathBuf, PathBuf)>,
    pub permissions: Option<(Vec<PathBuf>, PermissionChange)>,
}

#[derive(Default)]
pub(super) struct Applied {
    /// The new path and what the listings have to follow.
    pub renamed: Option<(PathBuf, Outcome)>,
    /// Something on disk may differ now, so it has to be read again.
    pub touched: bool,
    pub error: Option<String>,
}

impl Apply {
    /// A failed rename stops everything: the permissions stay pending.
    pub fn run(self, control: &WalkControl) -> Applied {
        let mut applied = Applied::default();
        let mut new_path = None;
        if let Some((from, to)) = self.rename {
            let outcome = Job::Rename {
                from,
                to: to.clone(),
            }
            .run();
            if outcome.notice.kind == NoticeKind::Error {
                applied.error = Some(outcome.notice.text);
                return applied;
            }
            new_path = Some(to.clone());
            applied.renamed = Some((to, outcome));
            applied.touched = true;
        }
        if let Some((targets, change)) = self.permissions {
            // Only a single entry can be renamed, so its new path is the only target.
            let targets = new_path.map_or(targets, |path| vec![path]);
            applied.error = failure(&apply_permissions(&targets, &change, control));
            applied.touched = true;
        }
        applied
    }
}

/// How much was changed and what was not.
fn failure(report: &ApplyReport) -> Option<String> {
    let (path, error) = report.first_failure.as_ref()?;
    let changed = crate::tn("props.items", report.changed, &[]);
    let args = [
        ("changed", changed.as_str()),
        ("error", &plain(error)),
        ("path", &path.display().to_string()),
    ];
    Some(crate::tn("props.apply_failed", report.failed, &args))
}
