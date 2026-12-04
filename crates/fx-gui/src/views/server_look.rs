//! How a server looks wherever it is listed: its colour and its icon.

use super::icons::Glyph;
use crate::theme;
use eframe::egui::Color32;
use fx_app::{ServerIcon, color_from_name};
use fx_core::ProviderKind;

/// The colour a profile stores by name; `None` when it has none or the name is unknown.
pub fn color(name: Option<&str>) -> Option<Color32> {
    name.and_then(color_from_name).map(theme::group_color)
}

/// The icon the user picked for the server, else the one of its protocol.
pub fn glyph(kind: ProviderKind, icon: Option<&str>) -> Glyph {
    match icon.and_then(ServerIcon::from_name) {
        Some(ServerIcon::Server) => Glyph::Server,
        Some(ServerIcon::Cloud) => Glyph::Cloud,
        Some(ServerIcon::Database) => Glyph::Database,
        Some(ServerIcon::Globe) => Glyph::Globe,
        None => protocol_glyph(kind),
    }
}

fn protocol_glyph(kind: ProviderKind) -> Glyph {
    match kind {
        ProviderKind::Sftp => Glyph::Terminal,
        ProviderKind::Ftp => Glyph::Plug,
        ProviderKind::WebDav => Glyph::Cloud,
        ProviderKind::S3 => Glyph::Database,
        ProviderKind::GoogleDrive => Glyph::Drive,
        ProviderKind::Portable => Glyph::Network,
    }
}
