use super::SearchAction;
use crate::action::Action;
use crate::theme;
use eframe::egui::{self, CursorIcon, Label, Layout, RichText, Sense, Ui};
use fx_app::{Explorer, SearchStatus, SearchView, format_elapsed, t, tn};
use std::time::{Duration, SystemTime};

/// Repaint rate while a search runs, so the live counts and the clock keep moving between batches.
const SEARCH_REPAINT: Duration = Duration::from_millis(100);

pub fn summary(ui: &mut Ui, explorer: &Explorer, search: &SearchView, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        if search.is_running() {
            ui.spinner();
            ui.ctx().request_repaint_after(SEARCH_REPAINT);
        }
        let (text, color) = match search.status() {
            SearchStatus::Running => (running_text(search).to_owned(), theme::dim()),
            SearchStatus::Complete => (t("search.complete").to_owned(), theme::accent()),
            SearchStatus::Stopped => (t("search.stopped").to_owned(), theme::dim()),
            SearchStatus::StoppedAtCap => (t("search.stopped_at_cap").to_owned(), theme::error()),
            SearchStatus::Failed(_) => (t("search.stopped").to_owned(), theme::error()),
        };
        ui.colored_label(color, text);
        ui.colored_label(theme::dim(), counts(search));
        notes(ui, explorer, search);
        if search.unreadable() > 0 {
            unreadable_link(ui, search, actions);
        }
        live_instead_link(ui, search, actions);
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.colored_label(theme::dim(), search.root().display().to_string());
        });
    });
}

fn counts(search: &SearchView) -> String {
    let mut parts = vec![
        tn("search.matches", search.matches() as u64, &[]),
        tn("search.folders", search.dirs_walked(), &[]),
        format_elapsed(search.elapsed()),
    ];
    parts.extend(search.engine().map(|e| e.describe(SystemTime::now())));
    parts.join(" · ")
}

/// Why the engine differs from the one chosen, and how many index hits were dropped as outdated.
fn notes(ui: &mut Ui, explorer: &Explorer, search: &SearchView) {
    if let Some(reason) = search.engine().and_then(|e| e.fallback.as_ref()) {
        ui.colored_label(theme::error(), explorer.fallback_text(reason));
    }
    if search.dropped_stale() > 0 {
        let text = tn("search.stale_dropped", search.dropped_stale(), &[]);
        ui.colored_label(theme::dim(), text);
    }
    if search.is_live_forced() {
        ui.colored_label(theme::dim(), t("search.live_forced"));
    }
}

fn running_text(search: &SearchView) -> &'static str {
    match search.on_network() {
        true => t("search.network_slow"),
        false => t("search.running"),
    }
}

/// Offered on results that came from an index, to run the same query on the live walk.
fn live_instead_link(ui: &mut Ui, search: &SearchView, actions: &mut Vec<Action>) {
    if search.engine().is_none_or(|engine| engine.live) {
        return;
    }
    let text = RichText::new(t("search.live_instead"))
        .color(theme::accent())
        .underline();
    let link = ui
        .add(Label::new(text).sense(Sense::click()))
        .on_hover_cursor(CursorIcon::PointingHand);
    if link.clicked() {
        actions.push(Action::Search(SearchAction::LiveInstead));
    }
}

/// The unreadable count as a link that opens the list of those folders.
fn unreadable_link(ui: &mut Ui, search: &SearchView, actions: &mut Vec<Action>) {
    let text = RichText::new(tn("search.unreadable", search.unreadable(), &[]))
        .color(theme::error())
        .underline();
    let link = ui
        .add(Label::new(text).sense(Sense::click()))
        .on_hover_cursor(CursorIcon::PointingHand);
    if link.clicked() {
        actions.push(Action::Search(SearchAction::ShowUnreadable));
    }
}
