//! Files on the macOS pasteboard. It has no notion of "cut": Finder decides between copy and move when
//! pasting, so a cut is only known to fx.

use arboard::Clipboard;
use fx_app::{ClipboardFiles, SystemClipboard};

pub struct OsFiles(Option<Clipboard>);

impl OsFiles {
    pub fn new() -> Self {
        Self(
            Clipboard::new()
                .inspect_err(|e| log::warn!("no system clipboard: {e}"))
                .ok(),
        )
    }
}

impl SystemClipboard for OsFiles {
    fn read(&mut self) -> ClipboardFiles {
        let paths = self.0.as_mut().and_then(|c| c.get().file_list().ok());
        ClipboardFiles {
            paths: paths.unwrap_or_default(),
            cut: false,
        }
    }

    fn write(&mut self, files: &ClipboardFiles) {
        let Some(clipboard) = &mut self.0 else {
            return;
        };
        if let Err(e) = clipboard.set().file_list(&files.paths) {
            log::warn!("could not put files on the clipboard: {e}");
        }
    }

    fn clear(&mut self) {
        let Some(clipboard) = &mut self.0 else {
            return;
        };
        if let Err(e) = clipboard.clear() {
            log::warn!("could not clear the clipboard: {e}");
        }
    }
}
