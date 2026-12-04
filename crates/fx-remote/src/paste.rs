//! Turns text the user pastes or types into a prefilled, unsaved server. Passwords in URLs are dropped.

use crate::profile::{FtpSecurity, S3Preset, ServerConfig, WebDavPreset};
use fx_core::RemotePath;

/// A server the Connect dialog can prefill; it becomes a profile once the user names and saves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerDraft {
    pub name: String,
    pub config: ServerConfig,
    pub starting_folder: RemotePath,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pasted {
    Server(ServerDraft),
    /// An SMB share has no provider: it opens as the local UNC path `\\server\share[\path]`.
    NetworkShare(String),
}

struct Url<'a> {
    scheme: String,
    user: Option<String>,
    host: &'a str,
    port: Option<u16>,
    path: &'a str,
}

pub fn parse_pasted(text: &str) -> Option<Pasted> {
    let text = text.trim();
    if let Some(share) = unc_share(text) {
        return Some(Pasted::NetworkShare(share));
    }
    let url = split_url(text)?;
    match url.scheme.as_str() {
        "sftp" | "ssh" => Some(Pasted::Server(ssh_draft(&url))),
        "ftp" | "ftps" | "ftpes" => Some(Pasted::Server(ftp_draft(&url))),
        "dav" | "davs" | "http" | "https" => Some(Pasted::Server(http_draft(&url))),
        "s3" => Some(Pasted::Server(s3_scheme_draft(&url))),
        "smb" => smb_share(&url).map(Pasted::NetworkShare),
        _ => None,
    }
}

/// `user@host` or `user@host:port` typed directly, without a scheme.
pub fn parse_user_at_host(text: &str) -> Option<ServerDraft> {
    let text = text.trim();
    let (user, host_port) = text.split_once('@')?;
    let valid =
        |part: &str| !part.is_empty() && !part.contains(char::is_whitespace) && !part.contains('/');
    if !valid(user) || !valid(host_port) {
        return None;
    }
    let (host, port) = split_host_port(host_port);
    Some(ServerDraft {
        name: host.to_owned(),
        config: ServerConfig::Ssh {
            host_or_alias: format!("{user}@{host}"),
            port,
        },
        starting_folder: RemotePath::root(),
    })
}

fn unc_share(text: &str) -> Option<String> {
    let rest = text.strip_prefix("\\\\")?;
    let mut parts = rest.split('\\').filter(|part| !part.is_empty());
    let (server, share) = (parts.next()?, parts.next()?);
    let tail: Vec<&str> = parts.collect();
    Some(unc(server, share, &tail))
}

fn smb_share(url: &Url) -> Option<String> {
    let mut parts = url.path.split('/').filter(|part| !part.is_empty());
    let share = parts.next()?;
    let tail: Vec<&str> = parts.collect();
    Some(unc(url.host, share, &tail))
}

fn unc(server: &str, share: &str, tail: &[&str]) -> String {
    let mut out = format!("\\\\{server}\\{share}");
    for part in tail {
        out.push('\\');
        out.push_str(part);
    }
    out
}

fn split_url(text: &str) -> Option<Url<'_>> {
    let (scheme, rest) = text.split_once("://")?;
    let (authority, path) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
    let (userinfo, host_port) = authority
        .rsplit_once('@')
        .map_or((None, authority), |(info, host)| (Some(info), host));
    let (host, port) = split_host_port(host_port);
    if host.is_empty() {
        return None;
    }
    // Everything after the first colon is a password and is discarded here.
    let user = userinfo
        .map(|info| info.split(':').next().unwrap_or(info))
        .filter(|user| !user.is_empty())
        .map(percent_decode);
    Some(Url {
        scheme: scheme.to_ascii_lowercase(),
        user,
        host,
        port,
        path,
    })
}

fn split_host_port(text: &str) -> (&str, Option<u16>) {
    if text.starts_with('[') {
        return match text.find(']') {
            Some(end) => (
                &text[..=end],
                text[end + 1..]
                    .strip_prefix(':')
                    .and_then(|p| p.parse().ok()),
            ),
            None => (text, None),
        };
    }
    match text.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => (host, port.parse().ok()),
        _ => (text, None),
    }
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[i], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn folder(path: &str) -> RemotePath {
    RemotePath::new(&percent_decode(path)).unwrap_or_else(|_| RemotePath::root())
}

fn ssh_draft(url: &Url) -> ServerDraft {
    let host_or_alias = match &url.user {
        Some(user) => format!("{user}@{}", url.host),
        None => url.host.to_owned(),
    };
    ServerDraft {
        name: url.host.to_owned(),
        config: ServerConfig::Ssh {
            host_or_alias,
            port: url.port,
        },
        starting_folder: folder(url.path),
    }
}

fn ftp_draft(url: &Url) -> ServerDraft {
    let security = match url.scheme.as_str() {
        "ftps" => FtpSecurity::Implicit,
        _ => FtpSecurity::Explicit,
    };
    let user = url.user.clone().unwrap_or_default();
    ServerDraft {
        name: url.host.to_owned(),
        config: ServerConfig::Ftp {
            host: url.host.to_owned(),
            port: url.port,
            security,
            anonymous: user.is_empty() || user == "anonymous",
            user,
            root: String::new(),
        },
        starting_folder: RemotePath::root(),
    }
    .with_folder(url.path)
}

impl ServerDraft {
    fn with_folder(mut self, path: &str) -> Self {
        self.starting_folder = folder(path);
        self
    }
}

fn http_draft(url: &Url) -> ServerDraft {
    if let Some(draft) = s3_https_draft(url) {
        return draft;
    }
    let tls = matches!(url.scheme.as_str(), "https" | "davs");
    let address = http_address(url, tls);
    let preset = if url.path.contains("/remote.php/") {
        WebDavPreset::Nextcloud
    } else {
        WebDavPreset::Generic
    };
    let user = url.user.clone().unwrap_or_default();
    ServerDraft {
        name: url.host.to_owned(),
        config: ServerConfig::WebDav {
            preset,
            address,
            anonymous: user.is_empty(),
            user,
            root: String::new(),
        },
        starting_folder: RemotePath::root(),
    }
}

fn http_address(url: &Url, tls: bool) -> String {
    let scheme = if tls { "https" } else { "http" };
    let port = url.port.map(|p| format!(":{p}")).unwrap_or_default();
    format!(
        "{scheme}://{}{port}{}",
        url.host,
        url.path.trim_end_matches('/')
    )
}

fn s3_scheme_draft(url: &Url) -> ServerDraft {
    s3_draft(S3Preset::Aws, url.host, "", "", url.path)
}

fn s3_draft(
    preset: S3Preset,
    bucket: &str,
    region: &str,
    account_id: &str,
    key: &str,
) -> ServerDraft {
    ServerDraft {
        name: bucket.to_owned(),
        config: ServerConfig::S3 {
            preset,
            bucket: bucket.to_owned(),
            region: region.to_owned(),
            endpoint: String::new(),
            account_id: account_id.to_owned(),
            access_key_id: String::new(),
            temporary: false,
            prefix: key.trim_matches('/').to_owned(),
        },
        starting_folder: RemotePath::root(),
    }
}

/// Virtual-hosted (`bucket.s3.region.amazonaws.com`) and path-style (`s3.region.amazonaws.com/bucket`) URLs.
fn s3_https_draft(url: &Url) -> Option<ServerDraft> {
    let labels: Vec<&str> = url.host.split('.').collect();
    let (preset, host_labels) = match labels.as_slice() {
        [.., "amazonaws", "com"] => (S3Preset::Aws, &labels[..labels.len() - 2]),
        [.., "backblazeb2", "com"] => (S3Preset::B2, &labels[..labels.len() - 2]),
        [account, "r2", "cloudflarestorage", "com"] => return r2_draft(account, url.path),
        _ => return None,
    };
    let (bucket, region, key) = split_s3_host(host_labels, url.path)?;
    Some(s3_draft(preset, &bucket, &region, "", key))
}

fn r2_draft(account: &str, path: &str) -> Option<ServerDraft> {
    let path = path.trim_start_matches('/');
    let (bucket, key) = path.split_once('/').unwrap_or((path, ""));
    (!bucket.is_empty()).then(|| s3_draft(S3Preset::R2, bucket, "", account, key))
}

/// `host_labels` is the host without its provider domain: `[bucket..., "s3", region?]`.
fn split_s3_host<'a>(host_labels: &[&str], path: &'a str) -> Option<(String, String, &'a str)> {
    let s3_at = host_labels.iter().position(|label| *label == "s3")?;
    let region = host_labels
        .get(s3_at + 1)
        .copied()
        .unwrap_or_default()
        .to_owned();
    if s3_at > 0 {
        return Some((host_labels[..s3_at].join("."), region, path));
    }
    let path_trimmed = path.trim_start_matches('/');
    let (bucket, key) = path_trimmed.split_once('/').unwrap_or((path_trimmed, ""));
    (!bucket.is_empty()).then(|| (bucket.to_owned(), region, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(text: &str) -> ServerDraft {
        match parse_pasted(text) {
            Some(Pasted::Server(draft)) => draft,
            other => panic!("expected a server for {text:?}, got {other:?}"),
        }
    }

    fn ssh(host_or_alias: &str, port: Option<u16>) -> ServerConfig {
        ServerConfig::Ssh {
            host_or_alias: host_or_alias.to_owned(),
            port,
        }
    }

    fn path(text: &str) -> RemotePath {
        RemotePath::new(text).unwrap()
    }

    #[test]
    fn sftp_url_keeps_user_port_and_folder_and_drops_the_password() {
        let draft = server("sftp://me:secret@example.com:2222/home/me");
        assert_eq!(draft.config, ssh("me@example.com", Some(2222)));
        assert_eq!(draft.name, "example.com");
        assert_eq!(draft.starting_folder, path("/home/me"));
        assert!(!format!("{draft:?}").contains("secret"));
    }

    #[test]
    fn ssh_url_without_user_uses_the_bare_host() {
        assert_eq!(server("ssh://box.local").config, ssh("box.local", None));
    }

    #[test]
    fn user_name_is_percent_decoded() {
        let draft = server("sftp://me%40corp@host");
        assert_eq!(draft.config, ssh("me@corp@host", None));
    }

    #[test]
    fn folder_is_percent_decoded() {
        assert_eq!(
            server("sftp://host/My%20Docs/a%2Fb").starting_folder,
            path("/My Docs/a/b")
        );
    }

    #[test]
    fn bracketed_ipv6_host_keeps_its_port() {
        let draft = server("sftp://[::1]:2200/x");
        assert_eq!(draft.config, ssh("[::1]", Some(2200)));
    }

    #[test]
    fn surrounding_whitespace_and_scheme_case_are_ignored() {
        assert_eq!(server("  SFTP://host  ").config, ssh("host", None));
    }

    #[test]
    fn ftp_schemes_pick_the_security_mode() {
        let security = |text: &str| match server(text).config {
            ServerConfig::Ftp { security, .. } => security,
            other => panic!("not ftp: {other:?}"),
        };
        assert_eq!(security("ftp://h"), FtpSecurity::Explicit);
        assert_eq!(security("ftpes://h"), FtpSecurity::Explicit);
        assert_eq!(security("ftps://h"), FtpSecurity::Implicit);
    }

    #[test]
    fn ftp_without_user_or_with_anonymous_is_anonymous() {
        for (text, expected_user) in [("ftp://h", ""), ("ftp://anonymous@h", "anonymous")] {
            let ServerConfig::Ftp {
                anonymous, user, ..
            } = server(text).config
            else {
                panic!("not ftp");
            };
            assert_eq!((anonymous, user.as_str()), (true, expected_user));
        }
    }

    #[test]
    fn ftp_named_user_is_not_anonymous() {
        let draft = server("ftp://bob:pw@h:2121/pub");
        assert_eq!(
            draft.config,
            ServerConfig::Ftp {
                host: "h".to_owned(),
                port: Some(2121),
                security: FtpSecurity::Explicit,
                user: "bob".to_owned(),
                anonymous: false,
                root: String::new(),
            }
        );
        assert_eq!(draft.starting_folder, path("/pub"));
    }

    #[test]
    fn dav_schemes_map_to_http_and_https() {
        let address = |text: &str| match server(text).config {
            ServerConfig::WebDav { address, .. } => address,
            other => panic!("not webdav: {other:?}"),
        };
        assert_eq!(address("dav://h:8080/files/"), "http://h:8080/files");
        assert_eq!(address("davs://h/files"), "https://h/files");
        assert_eq!(address("http://h"), "http://h");
        assert_eq!(address("https://h/x/y/"), "https://h/x/y");
    }

    #[test]
    fn nextcloud_path_selects_the_nextcloud_preset() {
        let draft = server("https://cloud.example.com/remote.php/dav/files/me");
        let ServerConfig::WebDav { preset, .. } = draft.config else {
            panic!("not webdav");
        };
        assert_eq!(preset, WebDavPreset::Nextcloud);
    }

    #[test]
    fn webdav_user_is_kept_and_password_dropped() {
        let draft = server("https://me:pw@h/dav");
        let ServerConfig::WebDav {
            user,
            anonymous,
            address,
            ..
        } = draft.config
        else {
            panic!("not webdav");
        };
        assert_eq!((user.as_str(), anonymous), ("me", false));
        assert_eq!(address, "https://h/dav");
    }

    #[test]
    fn webdav_without_user_is_anonymous() {
        let ServerConfig::WebDav {
            anonymous, preset, ..
        } = server("https://h/dav").config
        else {
            panic!("not webdav");
        };
        assert!(anonymous);
        assert_eq!(preset, WebDavPreset::Generic);
    }

    fn s3(text: &str) -> (S3Preset, String, String, String, String) {
        match server(text).config {
            ServerConfig::S3 {
                preset,
                bucket,
                region,
                account_id,
                prefix,
                ..
            } => (preset, bucket, region, account_id, prefix),
            other => panic!("not s3: {other:?}"),
        }
    }

    fn expected(
        preset: S3Preset,
        bucket: &str,
        region: &str,
        account: &str,
        prefix: &str,
    ) -> (S3Preset, String, String, String, String) {
        (
            preset,
            bucket.to_owned(),
            region.to_owned(),
            account.to_owned(),
            prefix.to_owned(),
        )
    }

    #[test]
    fn s3_scheme_names_bucket_and_prefix() {
        assert_eq!(
            s3("s3://my-bucket/photos/2024/"),
            expected(S3Preset::Aws, "my-bucket", "", "", "photos/2024")
        );
    }

    #[test]
    fn aws_virtual_hosted_url() {
        assert_eq!(
            s3("https://my-bucket.s3.eu-west-1.amazonaws.com/photos/"),
            expected(S3Preset::Aws, "my-bucket", "eu-west-1", "", "photos")
        );
    }

    #[test]
    fn aws_virtual_hosted_url_without_region() {
        assert_eq!(
            s3("https://my-bucket.s3.amazonaws.com/"),
            expected(S3Preset::Aws, "my-bucket", "", "", "")
        );
    }

    #[test]
    fn aws_virtual_hosted_url_keeps_dots_in_the_bucket() {
        assert_eq!(
            s3("https://a.b.c.s3.us-east-2.amazonaws.com/k"),
            expected(S3Preset::Aws, "a.b.c", "us-east-2", "", "k")
        );
    }

    #[test]
    fn aws_path_style_url() {
        assert_eq!(
            s3("https://s3.eu-west-1.amazonaws.com/my-bucket/a/b"),
            expected(S3Preset::Aws, "my-bucket", "eu-west-1", "", "a/b")
        );
        assert_eq!(
            s3("https://s3.amazonaws.com/my-bucket"),
            expected(S3Preset::Aws, "my-bucket", "", "", "")
        );
    }

    #[test]
    fn backblaze_url() {
        assert_eq!(
            s3("https://s3.us-west-002.backblazeb2.com/bkt/dir"),
            expected(S3Preset::B2, "bkt", "us-west-002", "", "dir")
        );
    }

    #[test]
    fn r2_url_carries_the_account_id() {
        assert_eq!(
            s3("https://acct123.r2.cloudflarestorage.com/bkt/dir/x"),
            expected(S3Preset::R2, "bkt", "", "acct123", "dir/x")
        );
    }

    #[test]
    fn s3_path_style_url_without_bucket_is_not_an_s3_draft() {
        assert!(matches!(
            server("https://s3.amazonaws.com/").config,
            ServerConfig::WebDav { .. }
        ));
    }

    #[test]
    fn unc_path_is_a_network_share() {
        assert_eq!(
            parse_pasted(r"\\srv\share\a\b"),
            Some(Pasted::NetworkShare(r"\\srv\share\a\b".to_owned()))
        );
        assert_eq!(
            parse_pasted(r"\\srv\\share\"),
            Some(Pasted::NetworkShare(r"\\srv\share".to_owned()))
        );
    }

    #[test]
    fn unc_path_without_share_is_rejected() {
        assert_eq!(parse_pasted(r"\\srv"), None);
        assert_eq!(parse_pasted(r"\\"), None);
    }

    #[test]
    fn smb_url_is_a_network_share_and_drops_credentials() {
        assert_eq!(
            parse_pasted("smb://user:pw@nas/media/films"),
            Some(Pasted::NetworkShare(r"\\nas\media\films".to_owned()))
        );
    }

    #[test]
    fn smb_url_without_share_is_rejected() {
        assert_eq!(parse_pasted("smb://nas"), None);
        assert_eq!(parse_pasted("smb://nas/"), None);
    }

    #[test]
    fn unknown_scheme_plain_text_and_empty_host_are_rejected() {
        for text in [
            "gopher://h",
            "just text",
            "",
            "sftp://",
            "sftp://user@/x",
            "://h",
        ] {
            assert_eq!(parse_pasted(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_folder_that_escapes_the_root_never_leaves_it() {
        let draft = server("sftp://h/../../etc");
        assert_eq!(draft.starting_folder, RemotePath::root());
    }

    #[test]
    fn user_at_host_splits_user_host_and_port() {
        let draft = parse_user_at_host("me@host").unwrap();
        assert_eq!(draft.config, ssh("me@host", None));
        assert_eq!(draft.name, "host");
        assert_eq!(draft.starting_folder, RemotePath::root());
        assert_eq!(
            parse_user_at_host(" me@host:2200 ").unwrap().config,
            ssh("me@host", Some(2200))
        );
        assert_eq!(
            parse_user_at_host("me@[::1]:22").unwrap().config,
            ssh("me@[::1]", Some(22))
        );
    }

    #[test]
    fn user_at_host_rejects_malformed_text() {
        for text in [
            "host",
            "me@",
            "@host",
            "me@ho st",
            "a/b@host",
            "me@host/dir",
            "me @host",
        ] {
            assert!(parse_user_at_host(text).is_none(), "{text:?}");
        }
    }
}
