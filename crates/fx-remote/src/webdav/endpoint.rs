//! Mapping between provider paths and WebDAV URLs.

use fx_core::RemotePath;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use reqwest::Url;

const SEGMENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The server root a connection is anchored at: scheme and authority plus the folder segments below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Endpoint {
    origin: String,
    base: Vec<String>,
}

impl Endpoint {
    pub fn parse(address: &str, root: &str) -> Result<Self, String> {
        let url = Url::parse(&with_default_scheme(address))
            .map_err(|e| format!("invalid address: {e}"))?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err("the address must be an http:// or https:// URL".to_owned());
        }
        let mut base = decoded_segments(url.path());
        base.extend(root_segments(root)?);
        Ok(Self {
            origin: url.origin().ascii_serialization(),
            base,
        })
    }

    /// The URL of `path`; collections get a trailing slash.
    pub fn url(&self, path: &RemotePath, collection: bool) -> String {
        let mut url = self.origin.clone();
        for segment in self
            .base
            .iter()
            .map(String::as_str)
            .chain(path.components())
        {
            url.push('/');
            url.extend(utf8_percent_encode(segment, SEGMENT));
        }
        if collection || url == self.origin {
            url.push('/');
        }
        url
    }

    /// The provider path a server `href` (absolute URL or absolute path) names, or `None` when it lies outside the root.
    pub fn path_of(&self, href: &str) -> Option<RemotePath> {
        let segments = decoded_segments(href_path(href));
        let rest = segments.strip_prefix(self.base.as_slice())?;
        if rest.is_empty() {
            return Some(RemotePath::root());
        }
        RemotePath::new(&rest.join("/")).ok()
    }
}

fn with_default_scheme(address: &str) -> String {
    let address = address.trim();
    if address.contains("://") {
        return address.to_owned();
    }
    format!("https://{address}")
}

fn root_segments(root: &str) -> Result<Vec<String>, String> {
    if root.trim().is_empty() {
        return Ok(Vec::new());
    }
    let path = RemotePath::new(root.trim()).map_err(|e| format!("invalid folder: {e}"))?;
    Ok(path.components().map(str::to_owned).collect())
}

fn href_path(href: &str) -> &str {
    let without_origin = match href.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("", |at| &rest[at..]),
        None => href,
    };
    without_origin
        .split(['?', '#'])
        .next()
        .unwrap_or(without_origin)
}

fn decoded_segments(path: &str) -> Vec<String> {
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .map(|segment| percent_decode_str(segment).decode_utf8_lossy().into_owned())
        .collect()
}
