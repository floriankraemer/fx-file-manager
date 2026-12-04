//! Rows, hints, segmented controls and boxes shared by the connection forms.

use crate::theme;
use crate::views::icons::{self, Glyph};
use crate::views::modal::entered;
use crate::views::tabs::editor::swatch;
use eframe::egui::{
    self, Align, Button, ComboBox, Context, Frame, Id, Label, Layout, Response, RichText, Sense,
    Stroke, TextEdit, Ui, vec2,
};
use fx_app::{FormDraft, GroupColor, ServerIcon, t};

/// Width of the label column; a control's hint lines up under the control.
pub const LABEL_WIDTH: f32 = 130.0;
pub const ROW_GAP: f32 = 8.0;
const NARROW: f32 = 110.0;
const NOTICE_ICON: f32 = 16.0;

fn submit_flag() -> Id {
    Id::unique("connect-form-submit")
}

/// Whether Enter was pressed in a text field since the last call.
pub fn take_submit(ctx: &Context) -> bool {
    ctx.data_mut(|data| data.remove_temp::<bool>(submit_flag()))
        .unwrap_or(false)
}

/// A label on the left and the control the closure adds on the right.
pub fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.horizontal(|ui| {
        let height = ui.spacing().interact_size.y;
        let label = ui
            .allocate_ui_with_layout(
                vec2(LABEL_WIDTH, height),
                Layout::left_to_right(Align::Center),
                |ui| ui.label(label).id,
            )
            .inner;
        add(ui).labelled_by(label)
    })
    .inner
}

/// A control under the label column.
pub fn indented(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.horizontal(|ui| {
        ui.add_space(LABEL_WIDTH + ui.spacing().item_spacing.x);
        add(ui)
    })
    .inner
}

pub struct TextField<'a> {
    label: &'a str,
    placeholder: &'a str,
    password: bool,
    narrow: bool,
}

impl<'a> TextField<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            placeholder: "",
            password: false,
            narrow: false,
        }
    }

    pub fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }

    pub fn password(mut self) -> Self {
        self.password = true;
        self
    }

    pub fn narrow(mut self) -> Self {
        self.narrow = true;
        self
    }
}

pub fn text_row(ui: &mut Ui, field: &TextField<'_>, text: &mut String) -> Response {
    row(ui, field.label, |ui| {
        let width = if field.narrow {
            NARROW
        } else {
            ui.available_width()
        };
        let edit = TextEdit::singleline(text)
            .password(field.password)
            .hint_text(field.placeholder)
            .desired_width(width);
        let response = ui.add(edit);
        if entered(ui, &response) {
            ui.ctx()
                .data_mut(|data| data.insert_temp(submit_flag(), true));
        }
        response
    })
}

/// The button of the main action: outlined in the accent colour.
pub fn primary(label: &str) -> Button<'_> {
    Button::new(label).stroke(Stroke::new(1.0, theme::accent()))
}

pub fn check_row(ui: &mut Ui, text: &str, value: &mut bool) -> Response {
    indented(ui, |ui| ui.checkbox(value, text))
}

pub fn hint(ui: &mut Ui, text: &str) {
    indented(ui, |ui| {
        ui.add(Label::new(RichText::new(text).small().color(theme::dim())).wrap())
    });
}

/// A read-only value in the control column.
pub fn value_row(ui: &mut Ui, label: &str, value: &str) -> Response {
    row(ui, label, |ui| {
        ui.add(Label::new(RichText::new(value).color(theme::dim())).truncate())
    })
}

/// Choices side by side. Returns true when another one was picked.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let mut changed = false;
    row(ui, label, |ui| {
        ui.horizontal(|ui| {
            for (option, text) in options {
                changed |= ui.selectable_value(value, *option, *text).changed();
            }
        })
        .response
    });
    changed
}

pub fn section(ui: &mut Ui, id: &str, title: &str, open: bool, add: impl FnOnce(&mut Ui)) {
    egui::CollapsingHeader::new(title)
        .id_salt(id)
        .default_open(open)
        .show(ui, add);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Warning,
}

/// A bordered box with a message; a warning carries the warning icon.
pub fn notice(ui: &mut Ui, tone: Tone, text: &str) {
    let border = match tone {
        Tone::Info => theme::border(),
        Tone::Warning => theme::error(),
    };
    Frame::new()
        .stroke(Stroke::new(1.0, border))
        .corner_radius(6)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                if tone == Tone::Warning {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(NOTICE_ICON, NOTICE_ICON), Sense::hover());
                    icons::glyph(ui, rect, Glyph::Warning, theme::error());
                }
                ui.add(Label::new(RichText::new(text).color(theme::dim())).wrap());
            });
        });
}

pub fn color_row(ui: &mut Ui, color: &mut Option<GroupColor>) {
    let current = *color;
    let mut picked = None;
    row(ui, t("connect.colour"), |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            picked = swatches(ui, current);
        })
        .response
    });
    if let Some(candidate) = picked {
        *color = (current != Some(candidate)).then_some(candidate);
    }
}

/// The colours in a row; returns the one clicked.
fn swatches(ui: &mut Ui, current: Option<GroupColor>) -> Option<GroupColor> {
    GroupColor::ALL.into_iter().fold(None, |picked, candidate| {
        let clicked = swatch(ui, candidate, current == Some(candidate));
        clicked.then_some(candidate).or(picked)
    })
}

fn icon_label(icon: Option<ServerIcon>) -> &'static str {
    icon.map_or(t("connect.icon.default"), |icon| t(icon.label_key()))
}

pub fn icon_row(ui: &mut Ui, icon: &mut Option<ServerIcon>) {
    row(ui, t("connect.icon_label"), |ui| {
        ComboBox::from_id_salt("connect-icon")
            .selected_text(icon_label(*icon))
            .show_ui(ui, |ui| {
                ui.selectable_value(icon, None, icon_label(None));
                for choice in ServerIcon::ALL {
                    ui.selectable_value(icon, Some(choice), icon_label(Some(choice)));
                }
            })
            .response
    });
}

/// Name, colour and icon: how the server looks in the sidebar.
pub fn appearance(ui: &mut Ui, draft: &mut FormDraft) {
    let derived = draft.display_name();
    let name = TextField::new(t("connect.name")).placeholder(&derived);
    text_row(ui, &name, &mut draft.name);
    color_row(ui, &mut draft.color);
    icon_row(ui, &mut draft.icon);
}

/// A note about where secrets are kept, under a password field.
pub fn secret_hint(ui: &mut Ui, editing: bool) {
    let key = if editing {
        "connect.secret_hint_edit"
    } else {
        "connect.secret_hint"
    };
    hint(ui, t(key));
}
