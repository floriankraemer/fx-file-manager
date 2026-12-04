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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ftp_default_port_follows_security() {
        assert_eq!(ftp_default_port(FtpSecurity::Implicit), 990);
        assert_eq!(ftp_default_port(FtpSecurity::Explicit), 21);
        assert_eq!(ftp_default_port(FtpSecurity::Plain), 21);
    }

    #[test]
    fn aws_endpoint_defaults_the_region() {
        assert_eq!(
            s3_endpoint(S3Preset::Aws, "", "", "").unwrap(),
            "https://s3.us-east-1.amazonaws.com"
        );
        assert_eq!(
            s3_endpoint(S3Preset::Aws, " eu-west-3 ", "", "").unwrap(),
            "https://s3.eu-west-3.amazonaws.com"
        );
    }

    #[test]
    fn r2_endpoint_needs_an_account_id() {
        assert_eq!(s3_endpoint(S3Preset::R2, "", "", ""), None);
        assert_eq!(s3_endpoint(S3Preset::R2, "", "  ", ""), None);
        assert_eq!(
            s3_endpoint(S3Preset::R2, "", " abc ", "").unwrap(),
            "https://abc.r2.cloudflarestorage.com"
        );
    }

    #[test]
    fn b2_endpoint_needs_a_region() {
        assert_eq!(s3_endpoint(S3Preset::B2, "", "", ""), None);
        assert_eq!(
            s3_endpoint(S3Preset::B2, "us-west-002", "", "").unwrap(),
            "https://s3.us-west-002.backblazeb2.com"
        );
    }

    #[test]
    fn custom_endpoints_get_a_scheme_and_lose_trailing_slashes() {
        for preset in [S3Preset::MinIO, S3Preset::Other] {
            assert_eq!(s3_endpoint(preset, "", "", ""), None);
            assert_eq!(s3_endpoint(preset, "", "", "  ").as_deref(), None);
            assert_eq!(
                s3_endpoint(preset, "", "", "minio.lan:9000/").unwrap(),
                "https://minio.lan:9000"
            );
            assert_eq!(
                s3_endpoint(preset, "", "", "http://minio.lan:9000//").unwrap(),
                "http://minio.lan:9000"
            );
        }
    }

    #[test]
    fn nextcloud_address_is_built_from_installation_and_user() {
        assert_eq!(
            nextcloud_webdav_address("cloud.example.com", "me").unwrap(),
            "https://cloud.example.com/remote.php/dav/files/me"
        );
        assert_eq!(
            nextcloud_webdav_address("http://lan/nc/", " me ").unwrap(),
            "http://lan/nc/remote.php/dav/files/me"
        );
    }

    #[test]
    fn nextcloud_user_is_percent_encoded() {
        assert_eq!(
            nextcloud_webdav_address("h", "a b@c/é~x").unwrap(),
            "https://h/remote.php/dav/files/a%20b%40c%2F%C3%A9~x"
        );
    }

    #[test]
    fn nextcloud_address_needs_installation_and_user() {
        assert_eq!(nextcloud_webdav_address("", "me"), None);
        assert_eq!(nextcloud_webdav_address("h", "  "), None);
    }
}
