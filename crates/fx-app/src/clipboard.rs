//! The file clipboard behind copy, cut and paste, shared with other programs through the system clipboard.

use std::path::PathBuf;

/// Files on a clipboard, and whether pasting moves them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardFiles {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

/// The file list of the operating system's clipboard; the UI provides it.
pub trait SystemClipboard {
    /// The files on the clipboard; empty when it holds something else.
    fn read(&mut self) -> ClipboardFiles;
    fn write(&mut self, files: &ClipboardFiles);
    fn clear(&mut self);
}

struct Copied {
    files: ClipboardFiles,
    /// What the system clipboard read back right after the write. Backends rewrite paths and some cannot
    /// carry "cut", so this, not `files`, tells whether it still holds our copy.
    published: ClipboardFiles,
}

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
    pub fn set(&mut self, files: ClipboardFiles, share: bool) {
        self.publish(&files, share);
        let published = self.system_files();
        self.own = Some(Copied { files, published });
        self.has_files = true;
    }

    fn publish(&mut self, files: &ClipboardFiles, share: bool) {
        let Some(system) = &mut self.system else {
            return;
        };
        if !share {
            return system.clear();
        }
        system.write(files);
    }

    pub fn contents(&mut self) -> Option<ClipboardFiles> {
        let current = self.system_files();
        if let Some(own) = self.own.as_ref().filter(|own| own.published == current) {
            return Some(own.files.clone());
        }
        self.own = None;
        (!current.paths.is_empty()).then_some(current)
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

    fn system_files(&mut self) -> ClipboardFiles {
        self.system.as_mut().map(|s| s.read()).unwrap_or_default()
    }
}
