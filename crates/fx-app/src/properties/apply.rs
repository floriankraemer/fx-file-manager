//! The background side of Apply: the new name first, then the permissions.

use crate::ops::{Job, NoticeKind, Outcome, plain};
use fx_core::WalkControl;
use fx_core::meta::{
    ApplyReport, PermissionChange, WindowsChange, apply_permissions, apply_windows,
};
use std::path::PathBuf;

#[derive(Debug, Default)]
pub(super) struct Apply {
    pub rename: Option<(PathBuf, PathBuf)>,
    pub permissions: Option<(Vec<PathBuf>, PermissionChange)>,
    /// Attributes and access lists; only Windows entries have them.
    pub windows: Option<(Vec<PathBuf>, WindowsChange)>,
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
        // Only a single entry can be renamed, so its new path is the only target.
        let at = |targets| new_path.clone().map_or(targets, |path| vec![path]);
        if let Some((targets, change)) = self.permissions {
            applied.report(&apply_permissions(&at(targets), &change, control));
        }
        if let Some((targets, change)) = self.windows {
            applied.report(&apply_windows(&at(targets), &change, control));
        }
        applied
    }
}

impl Applied {
    fn report(&mut self, report: &ApplyReport) {
        self.error = self.error.take().or_else(|| failure(report));
        self.touched = true;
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
