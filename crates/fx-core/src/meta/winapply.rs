//! Applying attribute and access list changes to Windows entries, over an injectable [`WindowsStore`].

use super::{ApplyReport, Dacl, DaclEdit, ModeChange, plan};
use crate::walk::WalkControl;
use std::any::Any;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowsChange {
    /// File attribute bits.
    pub attributes: ModeChange,
    pub acl: Vec<DaclEdit>,
    /// Everything inside folders loses its own entries and inherits again.
    pub replace_children: bool,
}

impl WindowsChange {
    pub fn is_empty(&self) -> bool {
        self.attributes.is_empty() && self.acl.is_empty() && !self.replace_children
    }
}

/// The system calls behind a change. Implementations act on the entry itself.
pub trait WindowsStore {
    fn attributes(&self, path: &Path) -> io::Result<u32>;
    fn set_attributes(&self, path: &Path, attributes: u32) -> io::Result<()>;
    /// The access list (`None` when there is none, so everyone has access) and whether
    /// it refuses inheritance.
    fn dacl(&self, path: &Path) -> io::Result<(Option<Dacl>, bool)>;
    /// Writes the list of the entry itself; refuses an entry that stands in for another one.
    fn set_dacl(&self, path: &Path, dacl: &Dacl, protected: bool) -> io::Result<()>;
    /// Holds the folder in place while the result lives: neither it nor a folder above it can be
    /// swapped for a link. Fails when `folder` is not a real folder any more.
    fn pin(&self, folder: &Path) -> io::Result<Box<dyn Any>>;
}

/// A folder being worked through, held in place until everything below it is done.
struct Level {
    _pin: Box<dyn Any>,
    folders: Vec<PathBuf>,
}

/// Applies `change` to `paths`, collecting failures instead of stopping at them.
pub fn apply_windows_with(
    store: &dyn WindowsStore,
    paths: &[PathBuf],
    change: &WindowsChange,
    control: &WalkControl,
) -> ApplyReport {
    let mut run = Run {
        store,
        change,
        control,
        report: ApplyReport::default(),
    };
    for path in paths {
        if control.is_cancelled() {
            break;
        }
        run.selected(path);
    }
    run.report
}

struct Run<'a> {
    store: &'a dyn WindowsStore,
    change: &'a WindowsChange,
    control: &'a WalkControl,
    report: ApplyReport,
}

impl Run<'_> {
    fn selected(&mut self, path: &Path) {
        let result = fs::symlink_metadata(path).and_then(|meta| {
            let kind = meta.file_type();
            let attributes = self.attributes(path)?;
            let acl = self.acl(path, kind.is_symlink(), kind.is_dir())?;
            Ok((attributes || acl, kind.is_dir()))
        });
        let (changed, folder) = match result {
            Ok(done) => done,
            Err(error) => return self.report.fail(path.to_path_buf(), error),
        };
        self.report.changed += u64::from(changed);
        if self.change.replace_children && folder {
            self.replace_inside(path);
        }
    }

    fn attributes(&self, path: &Path) -> io::Result<bool> {
        let change = self.change.attributes;
        if change.is_empty() {
            return Ok(false);
        }
        let now = self.store.attributes(path)?;
        let wanted = (now | change.set) & !change.clear;
        if wanted == now {
            return Ok(false);
        }
        self.store.set_attributes(path, wanted).map(|()| true)
    }

    /// A link is refused: writing its list would reach for the target.
    fn acl(&self, path: &Path, link: bool, folder: bool) -> io::Result<bool> {
        if self.change.acl.is_empty() {
            return Ok(false);
        }
        if link {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let (Some(now), protected) = self.store.dacl(path)? else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let wanted = plan(&now, &self.change.acl, folder);
        if wanted == now {
            return Ok(false);
        }
        self.store.set_dacl(path, &wanted, protected).map(|()| true)
    }

    /// Refuses a folder that hands nothing down, which would lock everyone out of its content.
    fn replace_inside(&mut self, folder: &Path) {
        match self.store.dacl(folder) {
            Ok((Some(dacl), _)) if dacl.hands_down_access() => self.reset_below(folder),
            Ok(_) => {
                let error = io::ErrorKind::InvalidInput.into();
                self.report.fail(folder.to_path_buf(), error);
            }
            Err(error) => self.report.fail(folder.to_path_buf(), error),
        }
    }

    /// Parents come before their content, so each inherits from an already reset folder.
    /// Links are neither changed nor followed. Depth first, so that every folder above the one
    /// at work stays pinned.
    fn reset_below(&mut self, root: &Path) {
        let mut open = Vec::new();
        self.enter(root.to_path_buf(), &mut open);
        while let Some(level) = open.last_mut() {
            match level.folders.pop() {
                Some(folder) => self.enter(folder, &mut open),
                None => drop(open.pop()),
            }
        }
    }

    /// Resets what is in `folder` and queues the folders among it.
    fn enter(&mut self, folder: PathBuf, open: &mut Vec<Level>) {
        let listed = self.store.pin(&folder).and_then(|pin| {
            let entries = fs::read_dir(&folder)?.collect::<io::Result<Vec<_>>>()?;
            Ok((pin, entries))
        });
        match listed {
            Ok((pin, children)) => open.push(Level {
                _pin: pin,
                folders: self.reset_all(&children),
            }),
            Err(error) => self.report.fail(folder, error),
        }
    }

    /// Returns the folders among `children`.
    fn reset_all(&mut self, children: &[fs::DirEntry]) -> Vec<PathBuf> {
        let mut folders = Vec::new();
        for child in children {
            if self.control.is_cancelled() {
                return Vec::new();
            }
            let path = child.path();
            match self.reset(&path) {
                Ok(true) => folders.push(path),
                Ok(false) => {}
                Err(error) => self.report.fail(path, error),
            }
        }
        folders
    }

    /// Returns true for a folder to enter. A folder that refuses the reset is still entered.
    fn reset(&mut self, path: &Path) -> io::Result<bool> {
        let kind = fs::symlink_metadata(path)?.file_type();
        if kind.is_symlink() {
            return Ok(false);
        }
        match self.store.set_dacl(path, &Dacl::default(), false) {
            Ok(()) => self.report.changed += 1,
            Err(error) => self.report.fail(path.to_path_buf(), error),
        }
        Ok(kind.is_dir())
    }
}

#[cfg(test)]
mod tests;
