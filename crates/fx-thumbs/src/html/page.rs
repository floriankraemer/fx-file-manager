//! The document handed to the browser: the page inside a sandboxed frame under a restrictive policy.

use super::{HEIGHT, WIDTH};
use std::fmt::Write;
use std::path::{MAIN_SEPARATOR, Path};

/// The content security policy and the sandbox keep a previewed file from running scripts or reaching
/// the network; the frame inherits the policy because its document comes from `srcdoc`.
pub(super) fn wrapper_document(html: &str, base_dir: &Path, local_files: bool) -> String {
    let file = if local_files { " file:" } else { "" };
    let base = if local_files {
        base_element(base_dir)
    } else {
        String::new()
    };
    format!(
        "<!doctype html><meta charset=utf-8>\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; \
         style-src 'unsafe-inline'{file}; img-src data:{file}; font-src data:{file}\">{base}\
         <style>html,body{{margin:0;background:#fff}}\
         iframe{{border:0;display:block;width:{WIDTH}px;height:{HEIGHT}px}}</style>\
         <iframe sandbox=\"allow-same-origin\" srcdoc=\"{}\"></iframe>",
        escape_attribute(html)
    )
}

fn base_element(dir: &Path) -> String {
    let url = file_url(dir);
    let slash = if url.ends_with('/') { "" } else { "/" };
    format!("<base href=\"{url}{slash}\">")
}

fn escape_attribute(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The `file:` URL of an absolute path; everything that could end the URL or an attribute is encoded.
pub(super) fn file_url(path: &Path) -> String {
    let mut url = String::from("file:///");
    let bytes = path.as_os_str().as_encoded_bytes().iter();
    let separator = |b: &u8| *b == b'/' || *b == MAIN_SEPARATOR as u8;
    for &byte in bytes.skip_while(|b| separator(b)) {
        push_url_byte(&mut url, byte, separator(&byte));
    }
    url
}

fn push_url_byte(url: &mut String, byte: u8, separator: bool) {
    if separator {
        url.push('/');
    } else if byte.is_ascii_alphanumeric() || b"-._~:".contains(&byte) {
        url.push(char::from(byte));
    } else {
        // Writing to a String cannot fail.
        let _ = write!(url, "%{byte:02X}");
    }
}
