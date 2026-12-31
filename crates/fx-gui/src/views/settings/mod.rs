//! The settings window of the design system: every change applies at once.
//!
//! Every form group is declared once in [`SECTIONS`]; the Keyboard groups come from the command table.

mod context_menu;
mod form;
mod keyboard;
mod rows;

use crate::command::{COMMANDS, Def};
use eframe::egui::{self, Context, Ui, ViewportClass, ViewportCommand, ViewportId};
use egui_theme::icons::Icon;
use egui_theme::settings::{self, Catalog, Group, Page, Part, SettingsView, Texts};
use form::Form;
use fx_app::{Explorer, MenuEditor, Settings, t, tr};
use keyboard::Keys;
use rows::SECTIONS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    General,
    Appearance,
    Fonts,
    Listing,
    Behavior,
    Transfers,
    Search,
    Servers,
    Keyboard,
    ContextMenu,
}

const COMMAND: Icon = Icon::new(
    "command",
    include_str!("../../../../../third_party/lucide/command.svg"),
);
const LIST: Icon = Icon::new(
    "list",
    include_str!("../../../../../third_party/lucide/list.svg"),
);
const SERVER: Icon = Icon::new(
    "server",
    include_str!("../../../../../third_party/lucide/server.svg"),
);

/// Room a window embedded in the main one needs for the side bar and a page.
const EMBEDDED_SIZE: [f32; 2] = [900.0, 560.0];

impl Category {
    pub const ALL: [Category; 10] = [
        Category::General,
        Category::Appearance,
        Category::Fonts,
        Category::Listing,
        Category::Behavior,
        Category::Transfers,
        Category::Search,
        Category::Servers,
        Category::Keyboard,
        Category::ContextMenu,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::General => t("settings.cat.general"),
            Category::Appearance => t("settings.cat.appearance"),
            Category::Fonts => t("settings.cat.fonts"),
            Category::Listing => t("settings.cat.listing"),
            Category::Behavior => t("settings.cat.behavior"),
            Category::Transfers => t("settings.cat.transfers"),
            Category::Search => t("settings.cat.search"),
            Category::Servers => t("settings.cat.servers"),
            Category::Keyboard => t("settings.cat.keyboard"),
            Category::ContextMenu => t("settings.cat.context_menu"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Category::General => Icon::SETTINGS,
            Category::Appearance => Icon::PALETTE,
            Category::Fonts => Icon::TEXT,
            Category::Listing => LIST,
            Category::Behavior => Icon::ON_CLICK,
            Category::Transfers => Icon::COPY,
            Category::Search => Icon::SEARCH,
            Category::Servers => SERVER,
            Category::Keyboard => Icon::KEYBOARD,
            Category::ContextMenu => COMMAND,
        }
    }
}

pub struct State {
    view: SettingsView<Category>,
    /// The start folder as typed, which may differ from the stored path.
    start_text: String,
    keys: Keys,
    menu: MenuEditor,
    /// The user asked to open `settings.toml`.
    open_settings_file: bool,
    was_focused: bool,
    /// Rendered inside the main window (no native viewports available).
    embedded: bool,
    /// The user asked for the list of saved servers.
    manage_servers: bool,
}

impl State {
    pub fn new(saved: &Settings) -> Self {
        Self {
            view: SettingsView::new(Category::General),
            start_text: saved
                .start_folder
                .as_ref()
                .map_or_else(String::new, |p| p.display().to_string()),
            keys: Keys::default(),
            menu: MenuEditor::default(),
            open_settings_file: false,
            was_focused: false,
            embedded: false,
            manage_servers: false,
        }
    }

    /// Whether the saved servers were asked for since the last call.
    pub fn take_manage_servers(&mut self) -> bool {
        std::mem::take(&mut self.manage_servers)
    }

    /// Whether the settings window is shown inside the main window rather than as its own.
    pub fn embedded(&self) -> bool {
        self.embedded
    }
}

/// The groups of the Keyboard page: one per command group.
fn command_groups() -> impl Iterator<Item = &'static [Def]> {
    COMMANDS.chunk_by(|a, b| a.group == b.group)
}

/// What search looks at, per group: first the form sections, then the command groups.
fn group_terms() -> Vec<(Category, &'static str, Vec<&'static str>)> {
    let forms = SECTIONS.iter().map(|s| {
        let mut terms: Vec<&str> = s.rows.iter().map(|key| t(key)).collect();
        terms.extend_from_slice(s.words);
        (s.page, t(s.title), terms)
    });
    let commands = command_groups().map(|defs| {
        let terms = defs.iter().map(|d| t(d.title)).collect();
        (Category::Keyboard, t(defs[0].group), terms)
    });
    forms.chain(commands).collect()
}

fn texts() -> Texts<'static> {
    Texts {
        search: t("settings.search"),
        clear_search: t("settings.clear_search"),
        nothing_found: t("settings.none"),
        applies_at_once: t("settings.applies_at_once"),
        found: |page, group| {
            tr(
                "settings.search_group",
                &[("category", page), ("group", group)],
            )
        },
    }
}

/// Draws the window into `ui`, editing `draft`. Returns whether Esc asked to close it.
fn content(ui: &mut Ui, st: &mut State, draft: &mut Settings, explorer: &Explorer) -> bool {
    st.keys.finish_recording(ui.ctx(), draft);
    let terms = group_terms();
    let groups: Vec<Group<Category>> = terms
        .iter()
        .map(|(page, title, terms)| Group {
            page: *page,
            title,
            terms,
        })
        .collect();
    let pages = Category::ALL.map(|id| Page {
        id,
        name: id.label(),
        icon: id.icon(),
    });
    let catalog = Catalog {
        texts: texts(),
        pages: &pages,
        groups: &groups,
    };
    let current_folder = explorer.active().path().display().to_string();
    let mut form = Form {
        draft,
        explorer,
        menu: &mut st.menu,
        open_settings_file: &mut st.open_settings_file,
        start_text: &mut st.start_text,
        current_folder: &current_folder,
        manage_servers: &mut st.manage_servers,
    };
    let keys = &mut st.keys;
    let close = st.view.show(ui, &catalog, |ui, part| {
        draw(ui, part, &mut form, keys);
    });
    let keyboard_hidden = !st.view.is_searching() && st.view.page() != Category::Keyboard;
    if keyboard_hidden {
        st.keys.stop_recording();
    }
    close
}

fn draw(ui: &mut Ui, part: Part<Category>, form: &mut Form, keys: &mut Keys) {
    match part {
        Part::Header(Category::Keyboard) => keys.header(ui, form.draft),
        Part::Header(_) => {}
        Part::Group(index) => match SECTIONS.get(index) {
            Some(section) => (section.show)(ui, form),
            None => draw_commands(ui, index - SECTIONS.len(), form.draft, keys),
        },
    }
}

fn draw_commands(ui: &mut Ui, index: usize, draft: &mut Settings, keys: &mut Keys) {
    let Some(defs) = command_groups().nth(index) else {
        return;
    };
    for def in defs {
        keys.row(ui, def, draft);
    }
}

/// The settings window's id, for focusing it from the main window.
pub fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("settings")
}

/// Draws the settings window. Returns true when it should be closed.
pub fn show(ctx: &Context, explorer: &mut Explorer, st: &mut State) -> bool {
    let builder = settings::window(t("settings.title"));
    ctx.show_viewport_immediate(viewport_id(), builder, |ui, class| {
        window(ui, class, explorer, st)
    })
}

/// One frame of the settings viewport; changed settings are stored before it ends.
fn window(ui: &mut Ui, class: ViewportClass, explorer: &mut Explorer, st: &mut State) -> bool {
    st.embedded = class == ViewportClass::EmbeddedWindow;
    if st.embedded {
        ui.set_min_size(EMBEDDED_SIZE.into());
    }
    reload_on_focus(ui, explorer, st);
    let mut draft = explorer.settings().clone();
    let close = content(ui, st, &mut draft, explorer);
    if draft != *explorer.settings() {
        explorer.set_settings(draft);
        ui.ctx().request_repaint();
    }
    if std::mem::take(&mut st.open_settings_file) {
        explorer.open_settings_file();
    }
    close || ui.input(|i: &egui::InputState| i.viewport().close_requested())
}

/// Edits made to the files elsewhere must be read before the page writes over them.
fn reload_on_focus(ui: &Ui, explorer: &mut Explorer, st: &mut State) {
    let focused = ui.input(|i| i.focused);
    if focused && !st.was_focused {
        explorer.reload_context_menu_if_changed();
    }
    st.was_focused = focused;
}

/// Brings the settings window to the front.
pub fn focus(ctx: &Context) {
    ctx.send_viewport_cmd_to(viewport_id(), ViewportCommand::Focus);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_and_row_has_text() {
        for s in SECTIONS {
            for key in s.rows.iter().chain([&s.title]) {
                assert_ne!(t(key), *key, "missing text for {key}");
            }
        }
        for d in COMMANDS {
            assert_ne!(t(d.group), d.group, "missing text for {}", d.group);
        }
    }

    #[test]
    fn commands_are_ordered_by_group() {
        let mut seen: Vec<&str> = Vec::new();
        for defs in command_groups() {
            assert!(!seen.contains(&defs[0].group), "{} split", defs[0].group);
            seen.push(defs[0].group);
        }
    }

    #[test]
    fn every_category_has_groups() {
        for c in Category::ALL {
            assert!(group_terms().iter().any(|(page, ..)| *page == c), "{c:?}");
        }
    }
}
