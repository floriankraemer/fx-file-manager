//! The file clipboard behind copy, cut and paste, shared with other programs through the system clipboard.

use std::path::PathBuf;

/// The file list of the operating system's clipboard; the UI provides it.
pub trait SystemClipboard {
    /// The files on the clipboard; empty when it holds something else.
    fn files(&mut self) -> Vec<PathBuf>;
    fn set_files(&mut self, files: &[PathBuf]);
    fn clear(&mut self);
}

struct Copied {
    paths: Vec<PathBuf>,
    /// What the system clipboard read back right after the write. Backends rewrite paths (symlinks are
    /// resolved, unreadable names dropped), so this, not `paths`, tells whether it still holds our copy.
    published: Vec<PathBuf>,
    cut: bool,
}

/// What a paste does: the files and whether to move them.
pub(crate) struct Pasteable {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

/// Only fx knows about "cut": other programs see a cut as a copy, and their cuts paste as copies.
#[derive(Default)]
pub(crate) struct FileClipboard {
    system: Option<Box<dyn SystemClipboard>>,
    own: Option<Copied>,
    has_files: bool,
}

impl FileClipboard {
    pub fn connect(&mut self, system: Box<dyn SystemClipboard>) {
        self.system = Some(system);
        self.refresh();
    }

    /// Without `share` the system clipboard is emptied, so other programs do not paste older files.
    pub fn set(&mut self, paths: Vec<PathBuf>, cut: bool, share: bool) {
        self.publish(&paths, share);
        let published = self.system_files();
        self.own = Some(Copied {
            paths,
            published,
            cut,
        });
        self.has_files = true;
    }

    fn publish(&mut self, paths: &[PathBuf], share: bool) {
        let Some(system) = &mut self.system else {
            return;
        };
        if !share {
            return system.clear();
        }
        system.set_files(paths);
    }

    pub fn contents(&mut self) -> Option<Pasteable> {
        let current = self.system_files();
        if let Some(own) = self.own.as_ref().filter(|own| own.published == current) {
            return Some(Pasteable {
                paths: own.paths.clone(),
                cut: own.cut,
            });
        }
        self.own = None;
        (!current.is_empty()).then_some(Pasteable {
            paths: current,
            cut: false,
        })
    }

    /// Empties the clipboard after its files were moved away.
    pub fn spend(&mut self) {
        if let Some(system) = &mut self.system {
            system.clear();
        }
        self.own = None;
        self.has_files = false;
    }

    /// Asking the system is too slow for every frame, so the answer is cached until the next refresh.
    pub fn refresh(&mut self) {
        self.has_files = self.contents().is_some();
    }

    pub fn has_files(&self) -> bool {
        self.has_files
    }

    fn system_files(&mut self) -> Vec<PathBuf> {
        self.system.as_mut().map(|s| s.files()).unwrap_or_default()
    }
}
