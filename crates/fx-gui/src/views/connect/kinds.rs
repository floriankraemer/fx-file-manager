//! How each connection type is named and pictured.

use crate::views::icons::Glyph;
use fx_app::{FormKind, t};

pub fn title(kind: FormKind) -> &'static str {
    match kind {
        FormKind::Ssh => t("connect.kind.ssh"),
        FormKind::Ftp => t("connect.kind.ftp"),
        FormKind::GoogleDrive => t("connect.kind.drive"),
        FormKind::WebDav => t("connect.kind.webdav"),
        FormKind::S3 => t("connect.kind.s3"),
    }
}

pub fn subtitle(kind: FormKind) -> &'static str {
    match kind {
        FormKind::Ssh => t("connect.kind.ssh_sub"),
        FormKind::Ftp => t("connect.kind.ftp_sub"),
        FormKind::GoogleDrive => t("connect.kind.drive_sub"),
        FormKind::WebDav => t("connect.kind.webdav_sub"),
        FormKind::S3 => t("connect.kind.s3_sub"),
    }
}

pub fn glyph(kind: FormKind) -> Glyph {
    match kind {
        FormKind::Ssh => Glyph::Terminal,
        FormKind::Ftp => Glyph::Plug,
        FormKind::GoogleDrive => Glyph::Drive,
        FormKind::WebDav => Glyph::Cloud,
        FormKind::S3 => Glyph::Database,
    }
}
