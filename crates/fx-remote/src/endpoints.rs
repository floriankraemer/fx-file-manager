//! Pure address building for the connection forms.

use crate::profile::{FtpSecurity, S3Preset};

pub fn ftp_default_port(security: FtpSecurity) -> u16 {
    match security {
        FtpSecurity::Implicit => 990,
        FtpSecurity::Explicit | FtpSecurity::Plain => 21,
    }
}

const DEFAULT_S3_REGION: &str = "us-east-1";

/// The S3 API endpoint for a preset, or `None` while a required field is still blank.
/// MinIO and Other use `custom` as typed, with a scheme added when it has none.
pub fn s3_endpoint(
    preset: S3Preset,
    region: &str,
    account_id: &str,
    custom: &str,
) -> Option<String> {
    let region = region.trim();
    let account_id = account_id.trim();
    match preset {
        S3Preset::Aws => {
            let region = if region.is_empty() {
                DEFAULT_S3_REGION
            } else {
                region
            };
            Some(format!("https://s3.{region}.amazonaws.com"))
        }
        S3Preset::R2 => (!account_id.is_empty())
            .then(|| format!("https://{account_id}.r2.cloudflarestorage.com")),
        S3Preset::B2 => {
            (!region.is_empty()).then(|| format!("https://s3.{region}.backblazeb2.com"))
        }
        S3Preset::MinIO | S3Preset::Other => with_scheme(custom),
    }
}

fn with_scheme(address: &str) -> Option<String> {
    let address = address.trim().trim_end_matches('/');
    if address.is_empty() {
        return None;
    }
    if address.contains("://") {
        return Some(address.to_owned());
    }
    Some(format!("https://{address}"))
}

/// The WebDAV address of a Nextcloud or ownCloud installation for one user.
pub fn nextcloud_webdav_address(installation: &str, user: &str) -> Option<String> {
    let user = user.trim();
    let base = with_scheme(installation)?;
    if user.is_empty() {
        return None;
    }
    Some(format!(
        "{base}/remote.php/dav/files/{}",
        percent_encode(user)
    ))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
