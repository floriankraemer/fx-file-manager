//! The scope bar above the preview and the tabs that filter it.

use super::widgets::dim;
use crate::views::controls::{self, choice};
use eframe::egui::Ui;
use fx_app::bulk_rename::{KindFilter, Order, PreviewTab, Session};
use fx_app::{t, tr};

pub(super) fn bar(ui: &mut Ui, session: &mut Session) {
    let mut scope = session.scope();
    ui.horizontal_wrapped(|ui| {
        controls::switch(
            ui,
            &mut scope.include_contents,
            t("bulk_rename.ui.include_contents"),
        );
        let filters = [
            (KindFilter::Files, t("bulk_rename.ui.filter_files")),
            (KindFilter::Folders, t("bulk_rename.ui.filter_folders")),
            (KindFilter::Both, t("bulk_rename.ui.filter_both")),
        ];
        choice(ui, &mut scope.filter, &filters);
        controls::switch(
            ui,
            &mut scope.restart_per_folder,
            t("bulk_rename.ui.restart_counter"),
        );
    });
    // A row of its own, so that the name stays centred beside its list in every language.
    ui.horizontal(|ui| {
        ui.label(dim(t("bulk_rename.ui.order")));
        order_combo(ui, &mut scope.order);
    });
    session.edit_scope(|current| *current = scope);
}

fn order_combo(ui: &mut Ui, order: &mut Order) {
    let options = [
        (Order::AsListed, t("bulk_rename.ui.order_listed")),
        (Order::Name, t("bulk_rename.ui.order_name")),
        (Order::Date, t("bulk_rename.ui.order_date")),
    ];
    let current = options
        .iter()
        .find(|(o, _)| o == order)
        .map_or("", |(_, label)| *label);
    crate::views::controls::combo("bulk-rename-order")
        .selected_text(current)
        .show_ui(ui, |ui| {
            for (option, label) in options {
                ui.selectable_value(order, option, label);
            }
        });
}

pub(super) fn tabs(ui: &mut Ui, tab: &mut PreviewTab, session: &Session) {
    let counts = session.counts();
    let entries = [
        (PreviewTab::All, "bulk_rename.ui.tab_all", counts.all),
        (
            PreviewTab::Changed,
            "bulk_rename.ui.tab_changed",
            counts.changed,
        ),
        (
            PreviewTab::Problems,
            "bulk_rename.ui.tab_problems",
            counts.problems,
        ),
    ];
    let labels = entries.map(|(entry, key, n)| (entry, tr(key, &[("n", &n.to_string())])));
    let options: Vec<(PreviewTab, &str)> = labels
        .iter()
        .map(|(entry, label)| (*entry, label.as_str()))
        .collect();
    ui.horizontal_wrapped(|ui| {
        choice(ui, tab, &options);
        progress(ui, session);
    });
}

fn progress(ui: &mut Ui, session: &Session) {
    let text = match (session.walking(), session.reading()) {
        (Some(found), _) => tr("bulk_rename.ui.walking", &[("n", &found.to_string())]),
        (None, Some((done, total))) => tr(
            "bulk_rename.ui.reading",
            &[("done", &done.to_string()), ("total", &total.to_string())],
        ),
        (None, None) if session.truncated() => truncated(session),
        (None, None) => return,
    };
    if session.walking().is_some() || session.reading().is_some() {
        controls::busy(ui);
    }
    ui.label(dim(&text));
}

fn truncated(session: &Session) -> String {
    tr(
        "bulk_rename.ui.truncated",
        &[("n", &session.items().len().to_string())],
    )
}
