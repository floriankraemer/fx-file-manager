//! The strip under the preview: full paths and metadata of the focused row.

use super::widgets::dim;
use crate::theme;
use crate::views::CONTENT_PADDING;
use eframe::egui::{Frame, Ui};
use egui_theme::theme::BOX_RADIUS;
use fx_app::bulk_rename::{Meta, Session, Stamp};
use fx_app::t;

pub(super) fn show(ui: &mut Ui, session: &Session, focused: Option<usize>) {
    Frame::new()
        .fill(theme::panel_hi())
        .corner_radius(BOX_RADIUS)
        .inner_margin(CONTENT_PADDING)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            match focused.and_then(|i| session.plan().items.get(i)) {
                Some(item) => row(ui, session, item),
                None => {
                    ui.label(dim(t("bulk_rename.ui.detail_hint")));
                }
            }
        });
}

fn row(ui: &mut Ui, session: &Session, item: &fx_app::bulk_rename::PlanItem) {
    let renamed = item.from.with_file_name(&item.to_name);
    path_line(
        ui,
        "bulk_rename.ui.detail_current",
        &item.from.display().to_string(),
    );
    path_line(
        ui,
        "bulk_rename.ui.detail_new",
        &renamed.display().to_string(),
    );
    let Some(meta) = session.meta(&item.from) else {
        return;
    };
    let values = meta_values(meta);
    if !values.is_empty() {
        ui.label(dim(&values.join("   ")));
    }
}

fn path_line(ui: &mut Ui, key: &'static str, path: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(dim(t(key)));
        ui.label(path);
    });
}

fn meta_values(meta: &Meta) -> Vec<String> {
    let stamps = [
        ("{modified}", meta.modified),
        ("{created}", meta.created),
        ("{exif.date}", meta.exif_date),
    ];
    let texts = [
        ("{exif.camera}", meta.camera.as_deref()),
        ("{id3.artist}", meta.artist.as_deref()),
        ("{id3.album}", meta.album.as_deref()),
        ("{id3.title}", meta.title.as_deref()),
    ];
    let numbers = [
        ("{id3.track}", meta.track.map(i64::from)),
        ("{id3.year}", meta.year.map(i64::from)),
    ];
    let mut values = Vec::new();
    values.extend(
        stamps
            .iter()
            .filter_map(|(k, v)| Some(format!("{k} {}", stamp(v.as_ref()?)))),
    );
    values.extend(
        texts
            .iter()
            .filter_map(|(k, v)| Some(format!("{k} {}", (*v)?))),
    );
    values.extend(
        numbers
            .iter()
            .filter_map(|(k, v)| Some(format!("{k} {}", (*v)?))),
    );
    values
}

fn stamp(s: &Stamp) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        s.year, s.month, s.day, s.hour, s.minute, s.second
    )
}
