//! The background side of Apply: unlocking first, then the new name, the permissions and locking.

use crate::ops::{Job, NoticeKind, Outcome, plain};
use fx_core::WalkControl;
use fx_core::meta::share::Runner;
use fx_core::meta::share::samba::{self, Error, Settings};
use fx_core::meta::{
    ApplyReport, ModeChange, PermissionChange, WindowsChange, apply_flags, apply_permissions,
    apply_windows,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Debug, Default)]
pub(super) struct Apply {
    pub rename: Option<(PathBuf, PathBuf)>,
    pub permissions: Option<(Vec<PathBuf>, PermissionChange)>,
    /// Attributes and access lists; only Windows entries have them.
    pub windows: Option<(Vec<PathBuf>, WindowsChange)>,
    /// macOS file flags.
    pub flags: Option<(Vec<PathBuf>, ModeChange)>,
    pub share: Option<ShareJob>,
    /// Folder permissions that go with the share.
    pub grant: Option<(PathBuf, ModeChange)>,
}

#[derive(Debug)]
pub(super) struct ShareJob {
    pub commands: Arc<dyn Runner>,
    pub path: PathBuf,
    /// The name of the share the folder has now.
    pub current: Option<String>,
    /// `None` stops sharing.
    pub wanted: Option<Settings>,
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
    /// A locked entry refuses every other change, so flags are cleared first and set last.
    /// A failed rename stops everything: the rest stays pending.
    pub fn run(self, control: &WalkControl) -> Applied {
        let mut applied = Applied::default();
        let (targets, flags) = self.flags.unwrap_or_default();
        let (unlock, lock) = in_steps(flags);
        applied.flags(&targets, unlock, control);
        let mut new_path = None;
        if let Some((from, to)) = self.rename {
            if !applied.rename(from, to.clone()) {
                return applied;
            }
            new_path = Some(to);
        }
        // Only a single entry can be renamed, so its new path is the only target.
        let at = |targets| new_path.clone().map_or(targets, |path| vec![path]);
        if let Some((targets, change)) = self.permissions {
            applied.report(&apply_permissions(&at(targets), &change, control));
        }
        if let Some((targets, change)) = self.windows {
            applied.report(&apply_windows(&at(targets), &change, control));
        }
        let shared = self
            .share
            .is_none_or(|job| applied.share(&job, new_path.as_deref().unwrap_or(&job.path)));
        // Permissions are only loosened for a share that exists.
        if let Some((path, mode)) = self.grant.filter(|_| shared) {
            let change = PermissionChange {
                mode,
                group: None,
                recursive: false,
            };
            applied.report(&apply_permissions(&at(vec![path]), &change, control));
        }
        applied.flags(&at(targets), lock, control);
        applied
    }
}

/// What to clear before and what to set after the other changes.
fn in_steps(flags: ModeChange) -> (ModeChange, ModeChange) {
    let clear = ModeChange {
        set: 0,
        clear: flags.clear,
    };
    let set = ModeChange {
        set: flags.set,
        clear: 0,
    };
    (clear, set)
}

impl Applied {
    /// Returns false when the entry kept its name.
    fn rename(&mut self, from: PathBuf, to: PathBuf) -> bool {
        let outcome = Job::Rename {
            from,
            to: to.clone(),
        }
        .run();
        if outcome.notice.kind == NoticeKind::Error {
            self.error = Some(outcome.notice.text);
            return false;
        }
        self.renamed = Some((to, outcome));
        self.touched = true;
        true
    }

    fn flags(&mut self, targets: &[PathBuf], change: ModeChange, control: &WalkControl) {
        if !change.is_empty() {
            self.report(&apply_flags(targets, change, control));
        }
    }

    /// Returns false when the share was not written.
    fn share(&mut self, job: &ShareJob, path: &Path) -> bool {
        let result = samba::apply(
            job.commands.as_ref(),
            path,
            job.current.as_deref(),
            job.wanted.as_ref(),
        );
        let Err(failure) = result else {
            self.touched = true;
            return true;
        };
        self.touched |= failure.changed;
        let reason = match failure.error {
            Error::Command(message) => message,
            Error::Io(error) => plain(&error),
            Error::Problem(_) => crate::t("props.share.changed_meanwhile").to_owned(),
        };
        let message = crate::tr("props.share.failed", &[("error", &reason)]);
        self.error.get_or_insert(message);
        false
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use fx_core::meta::share::CommandOutput;
    use fx_core::meta::share::samba::Access;
    use std::io;

    /// Knows one share, "old", of `/srv/a`; the `net usershare` subcommand named here fails.
    #[derive(Debug)]
    struct Failing(&'static str);

    impl Runner for Failing {
        fn run(&self, _program: &str, args: &[&str]) -> io::Result<CommandOutput> {
            let stdout = "[old]\npath=/srv/a\nusershare_acl=Everyone:R,\nguest_ok=n\n";
            Ok(CommandOutput {
                ok: args.get(1) != Some(&self.0),
                stdout: stdout.to_owned(),
                stderr: String::new(),
            })
        }
    }

    #[test]
    fn only_a_share_that_was_partly_written_is_read_again() {
        for (fails, touched) in [("add", false), ("delete", true)] {
            let job = ShareJob {
                commands: Arc::new(Failing(fails)),
                path: "/srv/a".into(),
                current: Some("old".into()),
                wanted: Some(Settings {
                    name: "new".into(),
                    comment: String::new(),
                    access: vec![("Everyone".into(), Access::Read)],
                    guest: false,
                }),
            };
            let mut applied = Applied::default();
            assert!(!applied.share(&job, &job.path));
            assert_eq!(applied.touched, touched, "{fails}");
            assert!(applied.error.is_some());
        }
    }

    #[test]
    fn flags_are_cleared_before_and_set_after_the_other_changes() {
        let (clear, set) = in_steps(ModeChange { set: 1, clear: 2 });
        assert_eq!((clear.set, clear.clear), (0, 2));
        assert_eq!((set.set, set.clear), (1, 0));
    }
}
