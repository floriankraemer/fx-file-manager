//! The operating system's clipboard: file lists for `fx-app`, and the text shortcuts of text fields.

use arboard::Clipboard;
use eframe::egui::{self, Context, Event, Key, Modifiers, Plugin, RawInput};
use fx_app::SystemClipboard;
use std::path::PathBuf;

/// Kept alive for the whole run: on X11 the copying program serves the data.
pub struct OsFiles(Option<Clipboard>);

impl OsFiles {
    pub fn new() -> Self {
        let clipboard = Clipboard::new();
        Self(
            clipboard
                .inspect_err(|e| log::warn!("no system clipboard: {e}"))
                .ok(),
        )
    }
}

impl SystemClipboard for OsFiles {
    fn files(&mut self) -> Vec<PathBuf> {
        let list = self.0.as_mut().and_then(|c| c.get().file_list().ok());
        list.unwrap_or_default()
    }

    fn set_files(&mut self, files: &[PathBuf]) {
        let Some(clipboard) = &mut self.0 else {
            return;
        };
        if let Err(e) = clipboard.set().file_list(files) {
            log::warn!("could not put files on the clipboard: {e}");
        }
    }

    fn clear(&mut self) {
        let Some(clipboard) = &mut self.0 else {
            return;
        };
        if let Err(e) = clipboard.clear() {
            log::warn!("could not clear the clipboard: {e}");
        }
    }
}

/// egui's own translation of Ctrl+C/X/V swallows the key presses, so the keymap never saw them, and it is
/// switched off in `main`. This adds the events text fields listen for next to the untouched key presses.
pub struct TextShortcuts {
    pub read_text: fn() -> Option<String>,
}

pub fn system_text() -> Option<String> {
    let text = Clipboard::new().and_then(|mut c| c.get_text()).ok()?;
    Some(text.replace("\r\n", "\n")).filter(|t| !t.is_empty())
}

impl Plugin for TextShortcuts {
    fn debug_name(&self) -> &'static str {
        "text_shortcuts"
    }

    fn input_hook(&mut self, _ctx: &Context, input: &mut RawInput) {
        let events = std::mem::take(&mut input.events);
        for event in events {
            let extra = self.clipboard_event(&event);
            input.events.push(event);
            input.events.extend(extra);
        }
    }
}

impl TextShortcuts {
    fn clipboard_event(&self, event: &Event) -> Option<Event> {
        let &egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            return None;
        };
        if is_shortcut(modifiers, key, Key::C, Key::Copy) {
            return Some(Event::Copy);
        }
        if is_shortcut(modifiers, key, Key::X, Key::Cut) {
            return Some(Event::Cut);
        }
        if is_shortcut(modifiers, key, Key::V, Key::Paste) {
            return (self.read_text)().map(Event::Paste);
        }
        windows_insert(modifiers, key, self.read_text)
    }
}

fn is_shortcut(modifiers: Modifiers, key: Key, letter: Key, dedicated: Key) -> bool {
    key == dedicated || (key == letter && modifiers.command_only())
}

fn windows_insert(
    modifiers: Modifiers,
    key: Key,
    read_text: fn() -> Option<String>,
) -> Option<Event> {
    if !cfg!(windows) || key != Key::Insert {
        return None;
    }
    if modifiers.ctrl {
        return Some(Event::Copy);
    }
    modifiers.shift.then(read_text).flatten().map(Event::Paste)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;

    fn field() -> Harness<'static, String> {
        let harness = Harness::new_ui_state(
            |ui, text: &mut String| {
                let label = ui.label("field").id;
                ui.text_edit_singleline(text)
                    .labelled_by(label)
                    .request_focus();
            },
            String::new(),
        );
        harness.ctx.add_plugin(TextShortcuts {
            read_text: || Some("pasted".to_owned()),
        });
        harness
    }

    #[test]
    fn text_fields_still_paste() {
        let mut harness = field();
        harness.run();
        harness.key_press_modifiers(Modifiers::COMMAND, Key::V);
        harness.run();
        assert_eq!(harness.state(), "pasted");
    }

    #[test]
    fn the_key_press_survives_for_the_keymap() {
        let mut input = RawInput {
            events: vec![Event::Key {
                key: Key::C,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            ..RawInput::default()
        };
        let mut plugin = TextShortcuts { read_text: || None };
        plugin.input_hook(&Context::default(), &mut input);
        assert!(matches!(input.events[..], [Event::Key { .. }, Event::Copy]));
    }
}
