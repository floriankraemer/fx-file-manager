//! Files on the X11 clipboard. "Cut" travels in the markers GNOME and KDE file managers use.

use super::uri_list;
use clipboard_rs::{Clipboard, ClipboardContent, ClipboardContext};
use fx_app::{ClipboardFiles, SystemClipboard};
use std::path::PathBuf;

const URI_LIST: &str = "text/uri-list";
/// `cut` or `copy`, then one URI per line.
const GNOME: &str = "x-special/gnome-copied-files";
/// `1` marks the URI list as cut.
const KDE_CUT: &str = "application/x-kde-cutselection";

/// Kept alive for the whole run: on X11 the copying program serves the data.
pub struct OsFiles(Option<ClipboardContext>);

impl OsFiles {
    pub fn new() -> Self {
        Self(
            ClipboardContext::new()
                .inspect_err(|e| log::warn!("no system clipboard: {e}"))
                .ok(),
        )
    }

    fn buffer(&self, format: &str) -> Vec<u8> {
        let data = self.0.as_ref().and_then(|c| c.get_buffer(format).ok());
        data.unwrap_or_default()
    }
}

impl SystemClipboard for OsFiles {
    fn read(&mut self) -> ClipboardFiles {
        parse(
            &self.buffer(URI_LIST),
            &self.buffer(GNOME),
            &self.buffer(KDE_CUT),
        )
    }

    fn write(&mut self, files: &ClipboardFiles) {
        let Some(clipboard) = &self.0 else {
            return;
        };
        let contents =
            formats(files).map(|(format, data)| ClipboardContent::Other(format.to_owned(), data));
        if let Err(e) = clipboard.set(contents.into()) {
            log::warn!("could not put files on the clipboard: {e}");
        }
    }

    fn clear(&mut self) {
        let Some(clipboard) = &self.0 else {
            return;
        };
        if let Err(e) = clipboard.clear() {
            log::warn!("could not clear the clipboard: {e}");
        }
    }
}

fn formats(files: &ClipboardFiles) -> [(&'static str, Vec<u8>); 3] {
    [
        (URI_LIST, uri_list::encode(&files.paths)),
        (GNOME, gnome(files)),
        (KDE_CUT, vec![if files.cut { b'1' } else { b'0' }]),
    ]
}

fn gnome(files: &ClipboardFiles) -> Vec<u8> {
    let mut lines = vec![if files.cut {
        b"cut".to_vec()
    } else {
        b"copy".to_vec()
    }];
    lines.extend(files.paths.iter().map(|p| uri_list::uri(p.as_os_str())));
    lines.join(&b'\n')
}

fn parse(list: &[u8], gnome: &[u8], kde_cut: &[u8]) -> ClipboardFiles {
    let mut paths: Vec<PathBuf> = uri_list::decode(list);
    if paths.is_empty() {
        paths = uri_list::decode(gnome);
    }
    let cut = gnome.starts_with(b"cut") || kde_cut.starts_with(b"1");
    ClipboardFiles { paths, cut }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(cut: bool) -> ClipboardFiles {
        ClipboardFiles {
            paths: vec![PathBuf::from("/a b"), PathBuf::from("/c")],
            cut,
        }
    }

    #[test]
    fn writes_the_markers_file_managers_read() {
        let [(_, list), (_, gnome), (_, kde)] = formats(&files(true));
        assert_eq!(list, b"file:///a%20b\r\nfile:///c\r\n");
        assert_eq!(gnome, b"cut\nfile:///a%20b\nfile:///c");
        assert_eq!(kde, b"1");
    }

    #[test]
    fn reads_a_cut_from_either_desktop() {
        let list = b"file:///a%20b\r\nfile:///c\r\n";
        assert_eq!(parse(list, b"", b"1"), files(true));
        assert_eq!(
            parse(b"", b"cut\nfile:///a%20b\nfile:///c", b""),
            files(true)
        );
        assert_eq!(parse(list, b"copy\nfile:///c", b""), files(false));
    }
}
