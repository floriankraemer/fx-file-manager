use super::draft::{
    DraftError, DraftWarning, FormDraft, FormKind, ServerIcon, color_from_name, color_name,
    s3_fields,
};
use super::fixtures::{profile, sid};
use crate::tab_groups::GroupColor;
use fx_core::RemotePath;
use fx_remote::{FtpSecurity, S3Preset, ServerConfig, WebDavPreset};

fn ssh_form(host: &str) -> FormDraft {
    FormDraft {
        host: host.to_owned(),
        ..FormDraft::new(FormKind::Ssh)
    }
}

fn ftp_form() -> FormDraft {
    FormDraft {
        host: "ftp.example".to_owned(),
        user: "alex".to_owned(),
        ..FormDraft::new(FormKind::Ftp)
    }
}

fn s3_form(preset: S3Preset) -> FormDraft {
    FormDraft {
        s3_preset: preset,
        bucket: "photos".to_owned(),
        region: "eu-west-1".to_owned(),
        endpoint: "https://minio.example".to_owned(),
        account_id: "acc123".to_owned(),
        access_key_id: "AKIA".to_owned(),
        secret_access_key: "secret".to_owned(),
        ..FormDraft::new(FormKind::S3)
    }
}

fn drive_form() -> FormDraft {
    FormDraft {
        client_id: "id".to_owned(),
        client_secret: "shh".to_owned(),
        account_email: "me@example.com".to_owned(),
        ..FormDraft::new(FormKind::GoogleDrive)
    }
}

#[test]
fn ssh_needs_a_host_without_spaces_or_slashes() {
    assert_eq!(ssh_form("").to_config(), Err(DraftError::MissingHost));
    assert_eq!(ssh_form("a b").to_config(), Err(DraftError::InvalidHost));
    assert_eq!(ssh_form("a/b").to_config(), Err(DraftError::InvalidHost));
}

#[test]
fn ports_are_blank_or_one_to_65535() {
    for bad in ["0", "65536", "x", "-1"] {
        let form = FormDraft {
            port: bad.to_owned(),
            ..ssh_form("h")
        };
        assert_eq!(form.to_config(), Err(DraftError::InvalidPort), "{bad}");
    }
    let form = FormDraft {
        port: " 2222 ".to_owned(),
        ..ssh_form("alex@h")
    };
    assert_eq!(
        form.to_config(),
        Ok(ServerConfig::Ssh {
            host_or_alias: "alex@h".to_owned(),
            port: Some(2222)
        })
    );
}

#[test]
fn default_ports_follow_the_kind() {
    assert_eq!(ssh_form("h").default_port(), Some(22));
    assert_eq!(ftp_form().default_port(), Some(21));
    assert_eq!(FormDraft::new(FormKind::S3).default_port(), None);
}

#[test]
fn a_new_ftp_form_starts_on_the_explicit_tls_port() {
    assert_eq!(FormDraft::new(FormKind::Ftp).port, "21");
}

#[test]
fn switching_ftp_security_moves_a_default_or_blank_port_only() {
    let mut form = ftp_form();
    form.set_ftp_security(FtpSecurity::Implicit);
    assert_eq!(form.port, "990");
    form.port = "2121".to_owned();
    form.set_ftp_security(FtpSecurity::Plain);
    assert_eq!(form.port, "2121");
    form.port = " ".to_owned();
    form.set_ftp_security(FtpSecurity::Explicit);
    assert_eq!(form.port, "21");
}

#[test]
fn an_ftp_config_omits_the_default_port_and_needs_a_user_unless_anonymous() {
    let ServerConfig::Ftp { port, user, .. } = ftp_form().to_config().unwrap() else {
        panic!();
    };
    assert_eq!((port, user.as_str()), (None, "alex"));
    let custom = FormDraft {
        port: "2121".to_owned(),
        ..ftp_form()
    };
    let ServerConfig::Ftp { port, .. } = custom.to_config().unwrap() else {
        panic!();
    };
    assert_eq!(port, Some(2121));
    let nobody = FormDraft {
        user: String::new(),
        ..ftp_form()
    };
    assert_eq!(nobody.to_config(), Err(DraftError::MissingUser));
    let anonymous = FormDraft {
        anonymous: true,
        ..nobody
    };
    assert!(anonymous.to_config().is_ok());
}

#[test]
fn only_a_named_login_sends_a_password() {
    let form = FormDraft {
        password: "pw".to_owned(),
        ..ftp_form()
    };
    assert_eq!(form.secrets().get("password"), Some("pw"));
    let anonymous = FormDraft {
        anonymous: true,
        ..form
    };
    assert!(anonymous.secrets().is_blank());
    assert!(ssh_form("h").secrets().is_blank());
}

#[test]
fn a_generic_webdav_address_must_be_http() {
    let mut form = FormDraft::new(FormKind::WebDav);
    form.user = "alex".to_owned();
    assert_eq!(form.to_config(), Err(DraftError::MissingAddress));
    form.address = "ftp://dav.example".to_owned();
    assert_eq!(form.to_config(), Err(DraftError::InvalidAddress));
    form.address = "https://dav.example/files".to_owned();
    assert!(form.to_config().is_ok());
}

#[test]
fn plain_transports_raise_warnings() {
    let plain_ftp = FormDraft {
        ftp_security: FtpSecurity::Plain,
        ..ftp_form()
    };
    assert_eq!(plain_ftp.warnings(), [DraftWarning::PlainFtp]);
    let plain_http = FormDraft {
        address: " HTTP://dav.example".to_owned(),
        ..FormDraft::new(FormKind::WebDav)
    };
    assert_eq!(plain_http.warnings(), [DraftWarning::PlainHttp]);
    assert!(ftp_form().warnings().is_empty());
}

#[test]
fn nextcloud_builds_its_dav_address_from_installation_and_user() {
    let form = FormDraft {
        dav_preset: WebDavPreset::Nextcloud,
        address: "https://cloud.example".to_owned(),
        user: "alex".to_owned(),
        ..FormDraft::new(FormKind::WebDav)
    };
    let ServerConfig::WebDav { address, .. } = form.to_config().unwrap() else {
        panic!();
    };
    assert_eq!(address, "https://cloud.example/remote.php/dav/files/alex");
    assert_eq!(form.generated_address(), Some(address));
    let nobody = FormDraft {
        user: String::new(),
        ..form
    };
    assert_eq!(nobody.to_config(), Err(DraftError::MissingUser));
    assert_eq!(nobody.generated_address(), None);
}

#[test]
fn a_saved_nextcloud_profile_splits_back_into_installation_and_user() {
    let saved = profile(
        "nc",
        ServerConfig::WebDav {
            preset: WebDavPreset::Nextcloud,
            address: "https://cloud.example/remote.php/dav/files/alex".to_owned(),
            user: String::new(),
            anonymous: false,
            root: String::new(),
        },
    );
    let form = FormDraft::from_profile(&saved);
    assert_eq!(form.address, "https://cloud.example");
    assert_eq!(form.user, "alex");
}

#[test]
fn s3_asks_only_for_the_fields_of_its_preset() {
    assert!(s3_fields(S3Preset::Aws).region && !s3_fields(S3Preset::Aws).endpoint);
    assert!(s3_fields(S3Preset::R2).account_id && !s3_fields(S3Preset::R2).region);
    assert!(s3_fields(S3Preset::B2).region);
    assert!(s3_fields(S3Preset::MinIO).endpoint && s3_fields(S3Preset::Other).endpoint);
}

#[test]
fn s3_drops_fields_its_preset_does_not_use() {
    let ServerConfig::S3 {
        region,
        endpoint,
        account_id,
        ..
    } = s3_form(S3Preset::R2).to_config().unwrap()
    else {
        panic!();
    };
    assert_eq!(
        (region.as_str(), endpoint.as_str(), account_id.as_str()),
        ("", "", "acc123")
    );
}

#[test]
fn s3_reports_the_missing_part_of_the_endpoint_per_preset() {
    let blank = |preset| FormDraft {
        region: String::new(),
        endpoint: String::new(),
        account_id: String::new(),
        ..s3_form(preset)
    };
    assert_eq!(
        blank(S3Preset::R2).to_config(),
        Err(DraftError::MissingAccountId)
    );
    assert_eq!(
        blank(S3Preset::B2).to_config(),
        Err(DraftError::MissingRegion)
    );
    assert_eq!(
        blank(S3Preset::MinIO).to_config(),
        Err(DraftError::MissingEndpoint)
    );
}

#[test]
fn s3_needs_bucket_and_access_key_and_trims_the_prefix() {
    let no_bucket = FormDraft {
        bucket: " ".to_owned(),
        ..s3_form(S3Preset::Aws)
    };
    assert_eq!(no_bucket.to_config(), Err(DraftError::MissingBucket));
    let no_key = FormDraft {
        access_key_id: String::new(),
        ..s3_form(S3Preset::Aws)
    };
    assert_eq!(no_key.to_config(), Err(DraftError::MissingAccessKey));
    let prefixed = FormDraft {
        prefix: " /a/b/ ".to_owned(),
        ..s3_form(S3Preset::Aws)
    };
    let ServerConfig::S3 { prefix, .. } = prefixed.to_config().unwrap() else {
        panic!();
    };
    assert_eq!(prefix, "a/b");
}

#[test]
fn a_new_s3_server_needs_its_secrets_but_an_edit_keeps_the_stored_ones() {
    let no_secret = FormDraft {
        secret_access_key: String::new(),
        ..s3_form(S3Preset::Aws)
    };
    assert_eq!(no_secret.validate(), Err(DraftError::MissingSecretKey));
    let no_token = FormDraft {
        temporary: true,
        ..s3_form(S3Preset::Aws)
    };
    assert_eq!(no_token.validate(), Err(DraftError::MissingSessionToken));
    let editing = FormDraft {
        editing: Some(sid("photos")),
        ..no_secret
    };
    assert_eq!(editing.validate(), Ok(()));
}

#[test]
fn s3_secrets_include_the_session_token_only_when_temporary() {
    let permanent = s3_form(S3Preset::Aws);
    assert_eq!(permanent.secrets().get("secret_access_key"), Some("secret"));
    assert_eq!(permanent.secrets().get("session_token"), None);
    let temporary = FormDraft {
        temporary: true,
        session_token: "tok".to_owned(),
        ..permanent
    };
    assert_eq!(temporary.secrets().get("session_token"), Some("tok"));
}

#[test]
fn google_drive_needs_a_client_and_always_starts_in_my_drive() {
    assert_eq!(
        FormDraft::new(FormKind::GoogleDrive).to_config(),
        Err(DraftError::MissingClientId)
    );
    let mut form = drive_form();
    form.client_secret.clear();
    assert_eq!(form.validate(), Err(DraftError::MissingClientSecret));
    assert_eq!(drive_form().folder().unwrap().as_str(), "/My Drive");
    assert_eq!(drive_form().secrets().get("client_secret"), Some("shh"));
}

#[test]
fn the_starting_folder_defaults_to_the_root_and_rejects_bad_paths() {
    assert!(ssh_form("h").folder().unwrap().is_root());
    let bad = FormDraft {
        starting_folder: "a\u{0}b".to_owned(),
        ..ssh_form("h")
    };
    assert_eq!(bad.folder(), Err(DraftError::InvalidFolder));
}

#[test]
fn a_home_relative_folder_is_shown_with_its_tilde() {
    let folder = RemotePath::new("/~/projects").unwrap();
    let draft = fx_remote::ServerDraft {
        name: "n".to_owned(),
        config: ServerConfig::Ssh {
            host_or_alias: "h".to_owned(),
            port: None,
        },
        starting_folder: folder.clone(),
    };
    let form = FormDraft::from_server_draft(draft);
    assert_eq!(form.starting_folder, "~/projects");
    assert_eq!(form.folder().unwrap(), folder);
}

#[test]
fn the_display_name_is_typed_or_derived() {
    let named = FormDraft {
        name: "  Studio ".to_owned(),
        ..ssh_form("h")
    };
    assert_eq!(named.display_name(), "Studio");
    assert_eq!(
        ssh_form("alex@host.example:2222").display_name(),
        "host.example"
    );
    assert_eq!(ftp_form().display_name(), "ftp.example");
    let dav = FormDraft {
        address: "https://dav.example/x".to_owned(),
        ..FormDraft::new(FormKind::WebDav)
    };
    assert_eq!(dav.display_name(), "dav.example");
    assert_eq!(s3_form(S3Preset::Aws).display_name(), "photos");
    assert_eq!(drive_form().display_name(), "me@example.com");
    assert_eq!(FormDraft::new(FormKind::Ssh).display_name(), "sftp");
}

#[test]
fn every_kind_survives_profile_to_form_to_profile() {
    let profiles = [
        profile(
            "ssh",
            ServerConfig::Ssh {
                host_or_alias: "h".to_owned(),
                port: Some(2200),
            },
        ),
        profile(
            "ftp",
            ServerConfig::Ftp {
                host: "f".to_owned(),
                port: None,
                security: FtpSecurity::Implicit,
                user: "u".to_owned(),
                anonymous: false,
                root: "/pub".to_owned(),
            },
        ),
        profile(
            "dav",
            ServerConfig::WebDav {
                preset: WebDavPreset::Generic,
                address: "https://d.example/x".to_owned(),
                user: "u".to_owned(),
                anonymous: false,
                root: String::new(),
            },
        ),
        profile(
            "s3",
            ServerConfig::S3 {
                preset: S3Preset::MinIO,
                bucket: "b".to_owned(),
                region: "us-east-1".to_owned(),
                endpoint: "https://m.example".to_owned(),
                account_id: String::new(),
                access_key_id: "k".to_owned(),
                temporary: true,
                prefix: "p".to_owned(),
            },
        ),
        drive_profile(),
    ];
    for original in profiles {
        let form = FormDraft::from_profile(&original);
        assert_eq!(form.editing, Some(original.id.clone()));
        assert_eq!(form.to_profile(original.id.clone()).unwrap(), original);
    }
}

fn drive_profile() -> fx_remote::ServerProfile {
    let mut drive = profile(
        "drive",
        ServerConfig::GoogleDrive {
            account_email: "me@example.com".to_owned(),
            client_id: "cid".to_owned(),
        },
    );
    drive.starting_folder = RemotePath::new("/My Drive").unwrap();
    drive
}

#[test]
fn colour_and_icon_names_round_trip_and_unknown_ones_are_dropped() {
    for color in GroupColor::ALL {
        assert_eq!(color_from_name(color_name(color)), Some(color));
    }
    for icon in ServerIcon::ALL {
        assert_eq!(ServerIcon::from_name(icon.name()), Some(icon));
    }
    let mut saved = profile(
        "a",
        ServerConfig::Ssh {
            host_or_alias: "h".to_owned(),
            port: None,
        },
    );
    saved.color = Some("mauve".to_owned());
    saved.icon = Some("rocket".to_owned());
    let form = FormDraft::from_profile(&saved);
    assert_eq!((form.color, form.icon), (None, None));
    let styled = FormDraft {
        color: Some(GroupColor::Red),
        icon: Some(ServerIcon::Cloud),
        ..ssh_form("h")
    };
    let made = styled.to_profile(sid("x")).unwrap();
    assert_eq!(made.color.as_deref(), Some("red"));
    assert_eq!(made.icon.as_deref(), Some("cloud"));
}

#[test]
fn every_error_has_its_own_catalog_key() {
    use DraftError::*;
    let all = [
        MissingHost,
        InvalidHost,
        InvalidPort,
        MissingUser,
        MissingAddress,
        InvalidAddress,
        MissingBucket,
        MissingRegion,
        MissingAccountId,
        MissingEndpoint,
        MissingAccessKey,
        MissingSecretKey,
        MissingSessionToken,
        MissingClientId,
        MissingClientSecret,
        InvalidFolder,
    ];
    let keys: std::collections::HashSet<_> = all.iter().map(|e| crate::t(e.key())).collect();
    assert_eq!(keys.len(), all.len());
    for key in all.iter().map(|e| e.key()) {
        assert_ne!(crate::t(key), key, "{key} is not in the catalog");
    }
}
