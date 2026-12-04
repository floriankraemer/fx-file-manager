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
