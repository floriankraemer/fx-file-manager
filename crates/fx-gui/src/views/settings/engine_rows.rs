//! The search engine options: whether indexes may answer, which engine, and how old an index may be.

use super::note::note;
use super::{CHECK_INDENT, COMBO_WIDTH};
use eframe::egui::{self, Ui};
use fx_app::{EngineInfo, SearchSettings, t};

/// Upper bound of the index age field: 30 days.
const MAX_INDEX_AGE_MINUTES: u64 = 43_200;
const AUTO: &str = "auto";

pub(super) fn use_indexes_row(ui: &mut Ui, search: &mut SearchSettings, label: &str) {
    ui.checkbox(&mut search.use_indexes, label);
    note(ui, t("settings.search_use_indexes_note"), CHECK_INDENT);
}

pub(super) fn engine_row(ui: &mut Ui, search: &mut SearchSettings, engines: &[EngineInfo]) {
    ui.add_enabled_ui(search.use_indexes, |ui| {
        engine_combo(ui, &mut search.engine, engines);
        note(ui, t("settings.search_engine_note"), 0.0);
    });
}

pub(super) fn max_index_age_row(ui: &mut Ui, search: &mut SearchSettings) {
    ui.add_enabled_ui(search.use_indexes, |ui| {
        let age = &mut search.max_index_age;
        ui.add(egui::DragValue::new(age).range(1..=MAX_INDEX_AGE_MINUTES));
        note(ui, t("settings.search_max_index_age_note"), 0.0);
    });
}

fn engine_combo(ui: &mut Ui, engine: &mut String, infos: &[EngineInfo]) {
    egui::ComboBox::from_id_salt("search-engine")
        .width(COMBO_WIDTH)
        .selected_text(selected_text(engine, infos))
        .show_ui(ui, |ui| {
            ui.selectable_value(engine, AUTO.to_owned(), t("settings.search_engine_auto"));
            for info in infos {
                let option = ui.selectable_value(engine, info.id.to_owned(), option_text(info));
                if let Some(reason) = info.unavailable_reason() {
                    option.on_hover_text(reason);
                }
            }
        });
}

/// An id no engine of this build has, such as one saved by another OS, still shows as it is stored.
fn selected_text(engine: &str, infos: &[EngineInfo]) -> String {
    if engine == AUTO {
        return t("settings.search_engine_auto").to_owned();
    }
    match infos.iter().find(|info| info.id == engine) {
        Some(info) => option_text(info),
        None => engine.to_owned(),
    }
}

/// The engine's name, with what the probe found unless the engine is the live walk, which always works.
fn option_text(info: &EngineInfo) -> String {
    let name = t(info.name_key);
    match info.state_key().filter(|_| !info.live) {
        Some(state) => format!("{name} ({})", t(state)),
        None => name.to_owned(),
    }
}
