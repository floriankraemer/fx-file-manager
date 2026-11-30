//! Files on the Windows clipboard: `CF_HDROP`, plus the "Preferred DropEffect" that tells Explorer's cut
//! from its copy.

use clipboard_win::options::NoClear;
use clipboard_win::{Clipboard, SysResult, raw};
use fx_app::{ClipboardFiles, SystemClipboard};

const EFFECT_FORMAT: &str = "Preferred DropEffect";
const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_MOVE: u32 = 2;
/// Other programs hold the clipboard open for short moments.
const ATTEMPTS: usize = 10;

pub struct OsFiles;

impl OsFiles {
    pub fn new() -> Self {
        Self
    }
}

impl SystemClipboard for OsFiles {
    fn read(&mut self) -> ClipboardFiles {
        read().unwrap_or_default()
    }

    fn write(&mut self, files: &ClipboardFiles) {
        if let Err(e) = write(files) {
            log::warn!("could not put files on the clipboard: {e}");
        }
    }

    fn clear(&mut self) {
        let cleared = Clipboard::new_attempts(ATTEMPTS).and_then(|_open| raw::empty());
        if let Err(e) = cleared {
            log::warn!("could not clear the clipboard: {e}");
        }
    }
}

fn read() -> SysResult<ClipboardFiles> {
    let _open = Clipboard::new_attempts(ATTEMPTS)?;
    let mut paths = Vec::new();
    raw::get_file_list_path(&mut paths)?;
    Ok(ClipboardFiles {
        paths,
        cut: is_cut(),
    })
}

fn is_cut() -> bool {
    let mut data = Vec::new();
    let found = raw::register_format(EFFECT_FORMAT)
        .is_some_and(|format| raw::get_vec(format.get(), &mut data).is_ok());
    let effect = data.first_chunk().map(|b| u32::from_le_bytes(*b));
    found && effect.is_some_and(|e| e & DROPEFFECT_MOVE != 0)
}

fn write(files: &ClipboardFiles) -> SysResult<()> {
    let names: Vec<_> = files.paths.iter().map(|p| p.to_string_lossy()).collect();
    let effect = if files.cut {
        DROPEFFECT_MOVE
    } else {
        DROPEFFECT_COPY
    };
    let _open = Clipboard::new_attempts(ATTEMPTS)?;
    raw::empty()?;
    raw::set_file_list_with(&names, NoClear)?;
    let Some(format) = raw::register_format(EFFECT_FORMAT) else {
        return Ok(());
    };
    raw::set_without_clear(format.get(), &effect.to_le_bytes())
}
