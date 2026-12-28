use super::search;
use crate::action::Action;
use crate::theme;
use eframe::egui::{Layout, Ui};
use egui_theme::widgets;
use fx_app::{Explorer, LoadState, format_millis, format_size, tn, tr};
use fx_core::EntryKind;

const BUSY_SIZE: f32 = 16.0;

pub fn show(ui: &mut Ui, explorer: &Explorer, actions: &mut Vec<Action>) {
    // A line of text, not a row of controls: the bar is as high as its content plus padding.
    ui.spacing_mut().interact_size.y = BUSY_SIZE;
    if let Some(search) = explorer.search() {
        return search::status(ui, search, actions);
    }
    let tab = explorer.active();
    let remote = explorer.remote_status(tab);
    let LoadState::Loaded(view) = tab.state() else {
        ui.horizontal(|ui| {
            ui.colored_label(theme::dim(), remote.as_deref().unwrap_or(" "));
            if explorer.busy() {
                widgets::busy(ui, BUSY_SIZE);
            }
        });
        return;
    };
    ui.horizontal(|ui| {
        let counts = [
            (view.files, "status.files"),
            (view.dirs, "status.dirs"),
            (view.symlinks, "status.links"),
            (view.others, "status.misc"),
        ]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|&(n, key)| tn(key, n as u64, &[]))
        .collect::<Vec<_>>()
        .join(" · ");
        let summary = tr(
            "status.summary",
            &[
                ("items", &tn("status.items", tab.order().len() as u64, &[])),
                ("counts", &counts),
                ("size", &format_size(view.total_file_bytes)),
                ("storage", &view.storage.to_string()),
                ("time", &format_millis(view.elapsed)),
            ],
        );
        let text = remote.map_or(summary.clone(), |remote| format!("{summary} · {remote}"));
        ui.colored_label(theme::dim(), text);
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if explorer.busy() {
                widgets::busy(ui, BUSY_SIZE);
            }
            let selected = tab
                .selected()
                .and_then(|row| tab.order().get(row))
                .map(|&i| &view.listing.entries[i as usize]);
            if let Some(entry) = selected {
                let name = view.listing.name(entry).to_string_lossy();
                let text = match (entry.kind, entry.size) {
                    (EntryKind::File, Some(size)) => format!("{name} · {}", format_size(size)),
                    _ => name.into_owned(),
                };
                ui.colored_label(theme::accent_text(), text);
            }
        });
    });
}
