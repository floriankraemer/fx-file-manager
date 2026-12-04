use super::banner::{
    BannerInput, connection_banner, format_age, profile_identity, provider_label, status_text,
};
use super::fixtures::{profile, remote_at, ssh};
use super::{ConnectionState, RemoteDeletePrompt, remote_delete_prompt};
use crate::Caps;
use fx_core::ProviderKind;
use fx_remote::{FtpSecurity, S3Preset, ServerConfig, WebDavPreset};
use std::time::Duration;

fn secs(n: u64) -> Duration {
    Duration::from_secs(n)
}

#[test]
fn ages_pick_the_largest_unit_and_the_plural_form() {
    assert_eq!(format_age(secs(0)), "a moment ago");
    assert_eq!(format_age(secs(59)), "a moment ago");
    assert_eq!(format_age(secs(60)), "1 minute ago");
    assert_eq!(format_age(secs(150)), "2 minutes ago");
    assert_eq!(format_age(secs(3_600)), "1 hour ago");
    assert_eq!(format_age(secs(7_300)), "2 hours ago");
    assert_eq!(format_age(secs(86_400)), "1 day ago");
    assert_eq!(format_age(secs(4 * 86_400)), "4 days ago");
}

#[test]
fn every_provider_has_a_label() {
    assert_eq!(provider_label(ProviderKind::Sftp), "SFTP");
    assert_eq!(provider_label(ProviderKind::GoogleDrive), "Google Drive");
    assert_eq!(
        provider_label(ProviderKind::Portable),
        "Windows Portable Devices"
    );
}

#[test]
fn the_identity_names_who_is_connected() {
    let ftp = |user: &str, anonymous| {
        profile(
            "f",
            ServerConfig::Ftp {
                host: "ftp.example".to_owned(),
                port: None,
                security: FtpSecurity::Explicit,
                user: user.to_owned(),
                anonymous,
                root: String::new(),
            },
        )
    };
    assert_eq!(profile_identity(&ssh("a")), "a.example");
    assert_eq!(profile_identity(&ftp("alex", false)), "alex@ftp.example");
    assert_eq!(profile_identity(&ftp("alex", true)), "ftp.example");
    assert_eq!(profile_identity(&ftp("", false)), "ftp.example");
    let dav = profile(
        "d",
        ServerConfig::WebDav {
            preset: WebDavPreset::Generic,
            address: "https://dav.example/x".to_owned(),
            user: "u".to_owned(),
            anonymous: false,
            root: String::new(),
        },
    );
    assert_eq!(profile_identity(&dav), "u@dav.example/x");
    let s3 = profile(
        "s",
        ServerConfig::S3 {
            preset: S3Preset::Aws,
            bucket: "bk".to_owned(),
            region: String::new(),
            endpoint: String::new(),
            account_id: String::new(),
            access_key_id: String::new(),
            temporary: false,
            prefix: String::new(),
        },
    );
    assert_eq!(profile_identity(&s3), "bk");
    let drive = profile(
        "g",
        ServerConfig::GoogleDrive {
            account_email: "me@example.com".to_owned(),
            client_id: String::new(),
        },
    );
    assert_eq!(profile_identity(&drive), "me@example.com");
}

#[test]
fn the_status_shows_the_identity_only_while_live() {
    let live = status_text(
        ProviderKind::Sftp,
        "alex@host",
        &ConnectionState::Live,
        Some(secs(500)),
    );
    assert_eq!(live, "SFTP · alex@host");
    let lost = status_text(
        ProviderKind::Sftp,
        "alex@host",
        &ConnectionState::Lost("x".to_owned()),
        Some(secs(150)),
    );
    assert_eq!(lost, "SFTP · connection lost · listing from 2 minutes ago");
    let idle = status_text(ProviderKind::Ftp, "h", &ConnectionState::Disconnected, None);
    assert_eq!(idle, "FTP · disconnected");
    let connecting = status_text(ProviderKind::S3, "b", &ConnectionState::Connecting, None);
    assert_eq!(connecting, "S3 · connecting");
}

#[test]
fn no_banner_while_live_or_connecting() {
    let location = remote_at("a", "/srv");
    for state in [ConnectionState::Live, ConnectionState::Connecting] {
        let input = BannerInput {
            name: "A",
            location: &location,
            state: &state,
            listing_age: None,
        };
        assert!(connection_banner(&input).is_none());
    }
}

#[test]
fn a_lost_connection_banner_explains_and_carries_diagnostics() {
    let location = remote_at("a", "/srv");
    let state = ConnectionState::Lost("timed out".to_owned());
    let input = BannerInput {
        name: "Studio",
        location: &location,
        state: &state,
        listing_age: Some(secs(120)),
    };
    let banner = connection_banner(&input).unwrap();
    assert_eq!(banner.message, "Connection to Studio lost.");
    assert_eq!(
        banner.note,
        "Showing the listing from 2 minutes ago; changes are disabled. timed out"
    );
    assert_eq!(banner.server, location.server);
    for line in [
        "server: Studio (a)",
        "protocol: SFTP",
        "location: sftp://a/srv",
        "reason: timed out",
    ] {
        assert!(
            banner.diagnostics.contains(line),
            "{line}\n{}",
            banner.diagnostics
        );
    }
}

#[test]
fn a_disconnected_banner_has_no_reason() {
    let location = remote_at("a", "/");
    let state = ConnectionState::Disconnected;
    let input = BannerInput {
        name: "Studio",
        location: &location,
        state: &state,
        listing_age: None,
    };
    let banner = connection_banner(&input).unwrap();
    assert_eq!(banner.message, "Studio is disconnected.");
    assert_eq!(banner.note, "");
    assert!(banner.diagnostics.contains("reason: none"));
}

#[test]
fn deleting_without_a_trash_is_permanent_and_warns() {
    let prompt = remote_delete_prompt(
        Caps {
            trash: false,
            ..Caps::LOCAL
        },
        "NAS",
        2,
    );
    assert!(prompt.permanent);
    assert_eq!(prompt.title, "Delete 2 items permanently?");
    assert_eq!(prompt.confirm, crate::t("button.delete_permanently"));
    assert_eq!(
        prompt.warning.as_deref(),
        Some("NAS has no trash. These items cannot be recovered.")
    );
}

#[test]
fn deleting_with_a_trash_is_recoverable() {
    let prompt: RemoteDeletePrompt = remote_delete_prompt(
        Caps {
            trash: true,
            ..Caps::LOCAL
        },
        "Drive",
        1,
    );
    assert!(!prompt.permanent);
    assert!(prompt.warning.is_none());
    assert_eq!(prompt.title, "Move 1 item to Drive trash?");
    assert_eq!(prompt.confirm, "Move to Drive trash");
}
