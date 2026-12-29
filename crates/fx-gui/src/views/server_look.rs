//! How a server looks wherever it is listed: its colour and its icon.

use super::icons::{Icon, lucide};
use crate::theme;
use eframe::egui::Color32;
use fx_app::{ServerIcon, color_from_name};
use fx_core::ProviderKind;

/// The colour a profile stores by name; `None` when it has none or the name is unknown.
pub fn color(name: Option<&str>) -> Option<Color32> {
    name.and_then(color_from_name).map(theme::group_color)
}

/// The icon the user picked for the server, else the one of its protocol.
pub fn glyph(kind: ProviderKind, icon: Option<&str>) -> Icon {
    match icon.and_then(ServerIcon::from_name) {
        Some(ServerIcon::Server) => lucide::SERVER,
        Some(ServerIcon::Cloud) => lucide::CLOUD,
        Some(ServerIcon::Database) => lucide::DATABASE,
        Some(ServerIcon::Globe) => lucide::GLOBE,
        None => protocol_glyph(kind),
    }
}

fn protocol_glyph(kind: ProviderKind) -> Icon {
    match kind {
        ProviderKind::Sftp => lucide::TERMINAL,
        ProviderKind::Ftp => lucide::PLUG,
        ProviderKind::WebDav => lucide::CLOUD,
        ProviderKind::S3 => lucide::DATABASE,
        ProviderKind::GoogleDrive => lucide::DRIVE,
        ProviderKind::Portable => lucide::NETWORK,
    }
}
