//! Takes back entries on a server through the file system of their connection.

use super::{Step, blamed, move_back, problem, recreate_folder, remove_folder, rename_back};
use crate::ops::remote_fs;
use crate::undo::UndoEntry;
use fx_core::FileSystem;
use std::path::Path;

pub(super) fn replay(entry: &UndoEntry, fs: &dyn FileSystem) -> Step {
    match entry {
        UndoEntry::Rename { from, to } => {
            rename_back(entry, from, to, |from, to| remote_fs::rename(fs, from, to))
        }
        UndoEntry::Moved { pairs } => move_back(entry, pairs, |from, to| restore(fs, from, to)),
        UndoEntry::CreatedFolder { path } => {
            remove_folder(entry, path, |path| remote_fs::remove_empty_dir(fs, path))
        }
        UndoEntry::RemovedFolder { path } => {
            recreate_folder(entry, path, |path| remote_fs::make_dir(fs, path))
        }
        _ => unsupported(),
    }
}

fn restore(fs: &dyn FileSystem, from: &Path, to: &Path) -> Result<(), String> {
    remote_fs::rename(fs, from, to).map_err(|err| problem(blamed(&err, from, to), &err))
}

fn unsupported() -> Step {
    Step {
        total: 1,
        first_problem: Some(crate::t("notice.server_unsupported").to_owned()),
        ..Step::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::servers::fixtures::FakeFs;
    use fx_core::Caps;

    #[test]
    fn trash_entries_cannot_be_taken_back_on_a_server() {
        let fs = FakeFs::new(Caps::LOCAL);
        let step = replay(&UndoEntry::Trashed { items: Vec::new() }, &*fs);
        assert_eq!((step.done, step.total), (0, 1));
        assert_eq!(
            step.first_problem.as_deref(),
            Some(crate::t("notice.server_unsupported"))
        );
    }
}
