//! The shortcut rows of the Keyboard page: typed or recorded, with invalid and shared keys named.

use crate::command::{self, Command, Def, Shortcut};
use eframe::egui::{
    self, Align, Context, Event, Id, Key, Layout, Modifiers, RichText, TextEdit, Ui, vec2,
};
use egui_theme::icons::Icon;
use egui_theme::settings::rows::Row;
use egui_theme::theme::{self, CONTROL_HEIGHT, GAP};
use egui_theme::widgets::{Button, Kind};
use fx_app::{Settings, t, tr};
use std::collections::BTreeMap;

/// Wider than a plain field, for the buttons beside it.
const CONTROL_WIDTH: f32 = 320.0;
const BUTTONS: f32 = 3.0;

#[derive(Default)]
pub(super) struct Keys {
    /// Text typed into a field, by command id, while it differs from what is stored.
    typed: BTreeMap<&'static str, String>,
    /// The command whose next key combination is being captured.
    recording: Option<Command>,
}

/// A key combination pressed this frame: `Some(None)` for a bare Esc (cancel). The key events are consumed.
fn capture(ctx: &Context) -> Option<Option<Shortcut>> {
    ctx.input_mut(|i| {
        let (key, m) = i.events.iter().find_map(pressed_key)?;
        i.events.retain(|e| !matches!(e, Event::Key { .. }));
        if key == Key::Escape && !(m.ctrl || m.mac_cmd || m.shift || m.alt) {
            return Some(None);
        }
        let mut modifiers = Modifiers::NONE;
        modifiers.ctrl = m.ctrl;
        modifiers.mac_cmd = m.mac_cmd;
        modifiers.shift = m.shift;
        modifiers.alt = m.alt;
        Some(Some(Shortcut { modifiers, key }))
    })
}

/// The key and modifiers of a key press event.
fn pressed_key(e: &Event) -> Option<(Key, Modifiers)> {
    match e {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => Some((*key, *modifiers)),
        _ => None,
    }
}

/// The canonical form of a comma-separated list, or `None` if one entry cannot be read.
fn parse(text: &str) -> Option<Vec<String>> {
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| Shortcut::parse(part).map(|s| s.id()))
        .collect()
}

/// Stores `keys` for `def`, or nothing when they are its defaults.
fn store(draft: &mut Settings, def: &Def, keys: Vec<String>) {
    if keys == def.default_shortcuts() {
        draft.keymap.remove(def.id);
    } else {
        draft.keymap.insert(def.id.to_owned(), keys);
    }
}

fn stored_text(draft: &Settings, def: &Def) -> String {
    command::shortcuts(def.command, &draft.keymap)
        .iter()
        .map(Shortcut::display)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The other commands that have one of these shortcuts.
fn shared(draft: &Settings, def: &Def) -> Option<String> {
    let others: Vec<&str> = command::conflicts(def.command, &draft.keymap)
        .into_iter()
        .map(|c| t(c.def().title))
        .collect();
    (!others.is_empty()).then(|| tr("settings.keyboard_also", &[("others", &others.join(", "))]))
}

fn icon_button(ui: &mut Ui, icon: Icon, key: &'static str, enabled: bool, on: bool) -> bool {
    let button = Button::icon_only(icon, t(key))
        .kind(Kind::Ghost)
        .selected(on);
    ui.add_enabled(enabled, button).clicked()
}

impl Keys {
    pub(super) fn stop_recording(&mut self) {
        self.recording = None;
    }

    /// Stores the key combination pressed while recording; Esc only stops the recording.
    pub(super) fn finish_recording(&mut self, ctx: &Context, draft: &mut Settings) {
        let Some(command) = self.recording else {
            return;
        };
        let Some(captured) = capture(ctx) else {
            return;
        };
        if let Some(shortcut) = captured {
            store(draft, command.def(), vec![shortcut.id()]);
            self.typed.remove(command.def().id);
        }
        self.recording = None;
    }

    /// What stays above the rows: where shortcuts are stored, and the way back to all defaults.
    pub(super) fn header(&mut self, ui: &mut Ui, draft: &mut Settings) {
        // Never wider than the window, or the rows below are pushed out of it.
        ui.set_max_width(ui.available_width().min(egui_theme::settings::PAGE_WIDTH));
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("settings.keyboard_note")).small().weak());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.reset_all(ui, draft);
            });
        });
        ui.separator();
    }

    fn reset_all(&mut self, ui: &mut Ui, draft: &mut Settings) {
        let reset = Button::new(t("settings.keyboard_reset_all")).icon(Icon::REVERT);
        if ui.add_enabled(!draft.keymap.is_empty(), reset).clicked() {
            draft.keymap.clear();
            self.typed.clear();
        }
    }

    pub(super) fn row(&mut self, ui: &mut Ui, def: &Def, draft: &mut Settings) {
        let invalid = self.typed.get(def.id).is_some_and(|s| parse(s).is_none());
        let error = if invalid {
            Some(t("settings.keyboard_invalid").to_owned())
        } else {
            shared(draft, def)
        };
        let row = Row::new(t(def.title)).error(error.as_deref());
        row.show(ui, CONTROL_WIDTH, |ui, name| {
            let size = vec2(CONTROL_WIDTH.min(ui.available_width()), CONTROL_HEIGHT);
            let layout = Layout::left_to_right(Align::Center);
            ui.allocate_ui_with_layout(size, layout, |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                self.field(ui, name, def, draft, error.is_some());
                self.buttons(ui, def, draft);
            });
        });
    }

    fn field(&mut self, ui: &mut Ui, name: Id, def: &Def, draft: &mut Settings, wrong: bool) {
        let width = ui.available_width() - BUTTONS * (CONTROL_HEIGHT + GAP);
        let recording = self.recording == Some(def.command);
        let mut text = match self.typed.get(def.id) {
            _ if recording => String::new(),
            Some(typed) => typed.clone(),
            None => stored_text(draft, def),
        };
        let hint = if recording {
            t("settings.keyboard_press")
        } else {
            t("settings.keyboard_none")
        };
        let response = ui
            .scope(|ui| {
                if wrong {
                    let tone = theme::colors(ui.ctx()).error;
                    ui.visuals_mut().widgets.inactive.bg_stroke.color = tone;
                }
                let field = TextEdit::singleline(&mut text)
                    .hint_text(hint)
                    .interactive(!recording)
                    .desired_width(width)
                    .min_size(vec2(width, CONTROL_HEIGHT))
                    .align(egui::Align2::LEFT_CENTER);
                ui.add(field).labelled_by(name)
            })
            .inner;
        if response.changed() {
            self.edit(def, draft, text);
        } else if response.lost_focus() {
            self.typed
                .retain(|id, s| *id != def.id || parse(s).is_none());
        }
    }

    /// Keeps the last readable shortcut until the typed one is readable too.
    fn edit(&mut self, def: &Def, draft: &mut Settings, text: String) {
        if let Some(keys) = parse(&text) {
            store(draft, def, keys);
        }
        self.typed.insert(def.id, text);
    }

    fn buttons(&mut self, ui: &mut Ui, def: &Def, draft: &mut Settings) {
        let recording = self.recording == Some(def.command);
        let record = "settings.keyboard_record";
        if icon_button(ui, Icon::KEYBOARD, record, true, recording) {
            self.recording = (!recording).then_some(def.command);
        }
        let has_keys = !command::shortcuts(def.command, &draft.keymap).is_empty();
        if icon_button(ui, Icon::CANCEL, "settings.keyboard_clear", has_keys, false) {
            store(draft, def, Vec::new());
            self.typed.remove(def.id);
        }
        let changed = draft.keymap.contains_key(def.id);
        if icon_button(ui, Icon::REVERT, "settings.keyboard_reset", changed, false) {
            draft.keymap.remove(def.id);
            self.typed.remove(def.id);
        }
    }
}
