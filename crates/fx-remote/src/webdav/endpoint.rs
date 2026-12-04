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

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(address: &str, root: &str) -> Endpoint {
        Endpoint::parse(address, root).unwrap()
    }

    fn path(text: &str) -> RemotePath {
        RemotePath::new(text).unwrap()
    }

    #[test]
    fn urls_are_anchored_below_the_address_path() {
        let e = endpoint("https://h:8443/dav", "");
        assert_eq!(e.url(&RemotePath::root(), true), "https://h:8443/dav/");
        assert_eq!(
            e.url(&path("/a/b.txt"), false),
            "https://h:8443/dav/a/b.txt"
        );
        assert_eq!(e.url(&path("/a"), true), "https://h:8443/dav/a/");
    }

    #[test]
    fn the_root_folder_is_appended_to_the_base() {
        let e = endpoint("https://h/dav", "/sub/dir");
        assert_eq!(e.url(&path("/x"), false), "https://h/dav/sub/dir/x");
    }

    #[test]
    fn the_server_root_url_ends_with_a_slash_even_for_files() {
        assert_eq!(
            endpoint("https://h", "").url(&RemotePath::root(), false),
            "https://h/"
        );
    }

    #[test]
    fn segments_are_percent_encoded() {
        let e = endpoint("https://h", "");
        assert_eq!(
            e.url(&path("/a b/ü#?%/x"), false),
            "https://h/a%20b/%C3%BC%23%3F%25/x"
        );
        assert_eq!(e.url(&path("/keep-._~"), false), "https://h/keep-._~");
    }

    #[test]
    fn an_address_without_scheme_defaults_to_https() {
        assert_eq!(
            endpoint(" h:8080/x ", "").url(&RemotePath::root(), true),
            "https://h:8080/x/"
        );
    }

    #[test]
    fn encoded_address_segments_are_not_encoded_twice() {
        assert_eq!(
            endpoint("https://h/my%20dav", "").url(&RemotePath::root(), true),
            "https://h/my%20dav/"
        );
    }

    #[test]
    fn bad_addresses_and_roots_are_rejected() {
        for address in ["ftp://h/x", "https://", "http://[::"] {
            assert!(Endpoint::parse(address, "").is_err(), "{address}");
        }
        assert!(Endpoint::parse("https://h", "a\u{1}b").is_err());
    }

    #[test]
    fn hrefs_map_back_to_provider_paths() {
        let e = endpoint("https://h/dav", "");
        assert_eq!(e.path_of("/dav/a%20b/c.txt"), Some(path("/a b/c.txt")));
        assert_eq!(e.path_of("https://h/dav/folder/"), Some(path("/folder")));
        assert_eq!(e.path_of("http://other/dav/x"), Some(path("/x")));
        assert_eq!(e.path_of("/dav/"), Some(RemotePath::root()));
        assert_eq!(e.path_of("/dav"), Some(RemotePath::root()));
        assert_eq!(e.path_of("/dav/x?y=1#z"), Some(path("/x")));
    }

    #[test]
    fn hrefs_outside_the_root_are_ignored() {
        let e = endpoint("https://h/dav", "/sub");
        assert_eq!(e.path_of("/dav/other/x"), None);
        assert_eq!(e.path_of("/elsewhere"), None);
        assert_eq!(e.path_of("/dav"), None);
        assert_eq!(e.path_of("/dav/sub/x"), Some(path("/x")));
    }

    #[test]
    fn hrefs_cannot_climb_out_of_the_root() {
        let e = endpoint("https://h/dav", "/sub");
        assert_eq!(e.path_of("/dav/sub/%2e%2e/%2E%2E/etc"), None);
        assert_eq!(e.path_of("/dav/sub/../../etc"), None);
    }

    #[test]
    fn url_and_path_of_round_trip_awkward_names() {
        let e = endpoint("https://h/dav", "/sub");
        for name in ["/a b", "/ü/ö", "/100%/x y", "/a+b/#c"] {
            let url = e.url(&path(name), false);
            assert_eq!(e.path_of(&url), Some(path(name)), "{name}");
        }
    }
}
