//! The "Compress…" dialog: name, format and level of a new archive.

use super::modal::{button_row, modal, name_field};
use crate::theme;
use eframe::egui::{self, Button, Context, Ui};
use fx_app::{ArchiveFormat, Explorer, Level, archive_file_name, t, tr, validate_name};
use std::path::{Path, PathBuf};

const FORMATS: [ArchiveFormat; 4] = [
    ArchiveFormat::Zip,
    ArchiveFormat::Tar,
    ArchiveFormat::TarGz,
    ArchiveFormat::TarZst,
];
const LEVELS: [Level; 4] = [Level::Store, Level::Fast, Level::Normal, Level::Best];

pub struct State {
    /// Pin what the user chose, so a reload behind the dialog cannot redirect it.
    paths: Vec<PathBuf>,
    /// Where the archive goes.
    folder: PathBuf,
    stem: String,
    format: ArchiveFormat,
    level: Level,
    fresh: bool,
}

impl State {
    /// For the selection; `None` without one or inside an archive.
    pub fn new(explorer: &Explorer) -> Option<Self> {
        let rows = explorer.active().selection();
        if rows.is_empty() || explorer.active_archive().is_some() {
            return None;
        }
        Some(Self {
            paths: paths(explorer, &rows),
            folder: explorer.active().path().to_path_buf(),
            stem: explorer.default_archive_stem(&rows),
            format: ArchiveFormat::Zip,
            level: Level::Normal,
            fresh: true,
        })
    }

    /// For a folder of the tree; the archive goes next to it. `None` for a root.
    pub fn for_path(path: &Path) -> Option<Self> {
        let folder = Explorer::archive_folder_of(path)?.to_path_buf();
        let stem = path.file_name()?.to_string_lossy().into_owned();
        Some(Self {
            paths: vec![path.to_path_buf()],
            folder,
            stem,
            format: ArchiveFormat::Zip,
            level: Level::Normal,
            fresh: true,
        })
    }

    /// Why the archive cannot be created under the typed name.
    fn problem(&self, explorer: &Explorer) -> Option<String> {
        if let Err(err) = validate_name(&self.stem) {
            return Some(err.to_string());
        }
        let name = archive_file_name(&self.stem, self.format);
        explorer
            .archive_name_taken_in(&self.folder, &name)
            .then(|| tr("notice.exists", &[("name", &name)]))
    }

    fn submit(&self, explorer: &mut Explorer) {
        let paths = self.paths.clone();
        explorer.compress(&self.folder, paths, &self.stem, self.format, self.level);
    }
}

fn paths(explorer: &Explorer, rows: &[usize]) -> Vec<PathBuf> {
    rows.iter()
        .filter_map(|&row| explorer.entry_path(row))
        .collect()
}

/// Draws the dialog. Returns true when it should be closed.
pub fn show(ctx: &Context, explorer: &mut Explorer, state: &mut State) -> bool {
    modal(ctx, "compress-dialog", |ui| {
        ui.heading(t("dialog.compress.title"));
        ui.add_space(6.0);
        let entered = fields(ui, state);
        let problem = state.problem(explorer);
        if let Some(message) = &problem {
            ui.colored_label(theme::error(), message);
        }
        buttons(ui, explorer, state, problem.is_none(), entered)
    })
}

/// Returns true when Enter was pressed in the name field.
fn fields(ui: &mut Ui, state: &mut State) -> bool {
    let label = ui.label(t("dialog.compress.name")).id;
    let entered = name_field(ui, &mut state.stem, &mut state.fresh, None, label);
    ui.add_space(6.0);
    egui::Grid::new("compress-options")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            format_row(ui, &mut state.format);
            level_row(ui, state.format, &mut state.level);
        });
    entered
}

fn format_row(ui: &mut Ui, format: &mut ArchiveFormat) {
    let label = ui.label(t("dialog.compress.format"));
    egui::ComboBox::from_id_salt("compress-format")
        .selected_text(format_text(*format))
        .show_ui(ui, |ui| {
            for choice in FORMATS {
                ui.selectable_value(format, choice, format_text(choice));
            }
        })
        .response
        .labelled_by(label.id);
    ui.end_row();
}

/// A plain tar is not compressed, so it has no level to choose.
fn level_row(ui: &mut Ui, format: ArchiveFormat, level: &mut Level) {
    let label = ui.label(t("dialog.compress.level"));
    ui.add_enabled_ui(format != ArchiveFormat::Tar, |ui| {
        egui::ComboBox::from_id_salt("compress-level")
            .selected_text(level_text(*level))
            .show_ui(ui, |ui| {
                for choice in LEVELS {
                    ui.selectable_value(level, choice, level_text(choice));
                }
            })
            .response
            .labelled_by(label.id);
    });
    ui.end_row();
}

fn format_text(format: ArchiveFormat) -> String {
    format!(".{}", format.extension())
}

fn level_text(level: Level) -> &'static str {
    t(match level {
        Level::Store => "dialog.compress.level_store",
        Level::Fast => "dialog.compress.level_fast",
        Level::Normal => "dialog.compress.level_normal",
        Level::Best => "dialog.compress.level_best",
    })
}

fn buttons(
    ui: &mut Ui,
    explorer: &mut Explorer,
    state: &State,
    valid: bool,
    entered: bool,
) -> bool {
    let mut close = false;
    button_row(ui, |ui| {
        let ok = ui.add_enabled(valid, Button::new(t("button.compress")));
        let cancel = ui.button(t("button.cancel"));
        let confirmed = valid && (ok.clicked() || entered);
        if confirmed {
            state.submit(explorer);
        }
        close = confirmed || cancel.clicked();
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn click_compress(explorer: &mut Explorer, stem: &str) -> bool {
        explorer.active_mut().select_all();
        let mut state = State::new(explorer).expect("a selection");
        state.stem = stem.to_owned();
        let mut closed = false;
        let mut harness = Harness::new_ui(|ui| closed |= show(ui.ctx(), explorer, &mut state));
        harness.run();
        harness
            .get_by_role_and_label(egui::Role::Button, t("button.compress"))
            .click();
        harness.run();
        drop(harness);
        closed
    }

    #[test]
    fn rows_that_shift_behind_the_dialog_do_not_change_what_is_compressed() {
        let (mut explorer, dir) = crate::test_support::archive_explorer("shift");
        let row = (0..2)
            .find(|&r| explorer.entry_path(r) == Some(dir.join("alpha.txt")))
            .unwrap();
        explorer.active_mut().click(row, false, false);
        let state = State::new(&explorer).expect("a selection");

        std::fs::write(dir.join("aaa.txt"), b"").unwrap();
        explorer.refresh();
        crate::test_support::wait_for(&mut explorer, |e| e.archive_name_taken("aaa.txt"));
        let state = State {
            stem: "pinned".to_owned(),
            ..state
        };
        state.submit(&mut explorer);
        crate::test_support::wait_for(&mut explorer, |e| e.archive_name_taken("pinned.zip"));
        explorer.navigate(dir.join("pinned.zip"));
        crate::test_support::wait_for(&mut explorer, |e| e.active_archive().is_some());
        assert_eq!(
            explorer.entry_path(0),
            Some(dir.join("pinned.zip/alpha.txt"))
        );
        assert_eq!(explorer.entry_path(1), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_existing_name_cannot_be_confirmed() {
        let (mut explorer, dir) = crate::test_support::archive_explorer("dialog");
        assert!(!click_compress(&mut explorer, "alpha"));
        assert!(click_compress(&mut explorer, "beta"));
        crate::test_support::wait_for(&mut explorer, |e| e.archive_name_taken("beta.zip"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
