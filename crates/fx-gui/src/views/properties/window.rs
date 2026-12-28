//! One Properties window: tab strip, rows and footer.

use super::rows;
use crate::theme;
use crate::views::controls;
use crate::views::{CONTENT_PADDING, modal};
use eframe::egui::{
    Align, Align2, Area, CentralPanel, Context, Frame, Id, Key, Layout, Margin, Modifiers, Order,
    Panel, Popup, ScrollArea, Ui, ViewportBuilder, ViewportClass, ViewportId, vec2,
};
use egui_theme::widgets::Button;
use fx_app::{Properties, TabKind, t, tr};
use std::time::{Duration, Instant};

const SIZE: [f32; 2] = [480.0, 600.0];
const MIN_SIZE: [f32; 2] = [360.0, 320.0];
/// How long the "Copied" message stays.
const COPIED_FOR: Duration = Duration::from_millis(1800);
/// Keeps the message above the footer.
const MESSAGE_OFFSET: f32 = 56.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Ok,
    Cancel,
    Apply,
}

/// The footer buttons from left to right in the order of the platform.
pub(super) fn button_order(mac: bool) -> [Choice; 3] {
    if mac {
        [Choice::Cancel, Choice::Apply, Choice::Ok]
    } else {
        [Choice::Ok, Choice::Cancel, Choice::Apply]
    }
}

pub(super) struct Window {
    serial: u64,
    pub properties: Properties,
    pub tab: TabKind,
    /// What the last copy said, and when.
    copied: Option<(String, Instant)>,
}

impl Window {
    pub fn new(serial: u64, properties: Properties) -> Self {
        Self {
            serial,
            properties,
            tab: TabKind::General,
            copied: None,
        }
    }

    pub fn viewport_id(&self) -> ViewportId {
        ViewportId::from_hash_of(("properties", self.serial))
    }

    /// Draws the window. Returns true when it should be closed.
    pub fn show(&mut self, ctx: &Context) -> bool {
        let builder = ViewportBuilder::default()
            .with_title(self.properties.title())
            .with_inner_size(SIZE)
            .with_min_inner_size(MIN_SIZE);
        let mut close = false;
        ctx.show_viewport_immediate(self.viewport_id(), builder, |ui, class| {
            if class == ViewportClass::EmbeddedWindow {
                ui.set_min_size(MIN_SIZE.into());
            }
            close = self.frame(ui);
        });
        close
    }

    /// One frame of the window's content. Returns true when it should be closed.
    pub fn frame(&mut self, ui: &mut Ui) -> bool {
        let ctx = ui.ctx().clone();
        // Escape first closes an open list or answers the question, not the window.
        let busy_with_it = self.properties.confirmation().is_some() || Popup::is_any_open(&ctx);
        let dismissed = ctx.input(|i| i.viewport().close_requested())
            || !busy_with_it && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let style = ui.style().clone();
        let padded = |frame: Frame| frame.inner_margin(Margin::same(CONTENT_PADDING));
        Panel::top(Id::unique(("properties-tabs", self.serial)))
            .frame(padded(Frame::side_top_panel(&style)))
            .show(ui, |ui| self.tab_strip(ui));
        let cancelled = Panel::bottom(Id::unique(("properties-footer", self.serial)))
            .frame(padded(Frame::side_top_panel(&style)))
            .show(ui, |ui| self.footer(ui))
            .inner;
        CentralPanel::default()
            .frame(padded(Frame::central_panel(&style).fill(theme::bg())))
            .show(ui, |ui| self.body(ui));
        self.confirmation(&ctx);
        self.copied_message(&ctx);
        dismissed || cancelled || self.properties.should_close()
    }

    fn tab_strip(&mut self, ui: &mut Ui) {
        let kinds: Vec<TabKind> = self.properties.tabs().iter().map(|tab| tab.kind).collect();
        if !kinds.contains(&self.tab) {
            self.tab = TabKind::General;
        }
        let options: Vec<(TabKind, &str)> =
            kinds.into_iter().map(|kind| (kind, kind.label())).collect();
        controls::choice(ui, &mut self.tab, &options);
    }

    fn body(&mut self, ui: &mut Ui) {
        if let Some(error) = self.properties.error() {
            rows::note(ui, error, true);
        }
        if self.properties.applying() {
            controls::busy(ui);
        }
        let Some(tab) = self.properties.tabs().iter().find(|t| t.kind == self.tab) else {
            controls::busy(ui);
            return;
        };
        let items = tab.items.clone();
        let scroll = ScrollArea::vertical()
            .id_salt(("properties-rows", self.serial, self.tab.label()))
            .auto_shrink([false, false]);
        let copied = scroll
            .show(ui, |ui| rows::show(ui, &items, &mut self.properties))
            .inner;
        if let Some(value) = copied {
            let message = tr("props.copied", &[("value", &value)]);
            self.copy(ui.ctx(), value, message);
        }
    }

    /// Asks before a change reaches everything inside folders.
    fn confirmation(&mut self, ctx: &Context) {
        let Some(question) = self.properties.confirmation() else {
            return;
        };
        let mut yes = false;
        let mut no = false;
        let id = format!("properties-confirm-{}", self.serial);
        let dismissed = modal::modal(ctx, &id, |ui| {
            ui.add(eframe::egui::Label::new(question).wrap());
            modal::button_row(ui, |ui| {
                yes = ui.add(controls::primary(t("button.apply"))).clicked();
                let cancel = ui.add(Button::new(t("button.cancel")));
                modal::default_focus(ui, &cancel);
                no = cancel.clicked();
            });
            false
        });
        if yes {
            self.properties.confirm_recursive();
        } else if no || dismissed {
            self.properties.cancel_recursive();
        }
    }

    fn copy(&mut self, ctx: &Context, text: String, message: String) {
        ctx.copy_text(text);
        self.copied = Some((message, Instant::now()));
    }

    /// Returns true when Cancel was clicked.
    fn footer(&mut self, ui: &mut Ui) -> bool {
        let mut cancelled = false;
        ui.horizontal(|ui| {
            if ui.add(Button::new(t("props.copy_all"))).clicked() {
                let text = self.properties.copy_all();
                self.copy(ui.ctx(), text, t("props.copied_all").to_owned());
            }
            cancelled = self.choices(ui);
        });
        cancelled
    }

    /// OK, Cancel and Apply at the right end. Returns true when Cancel was clicked.
    fn choices(&mut self, ui: &mut Ui) -> bool {
        let order = button_order(cfg!(target_os = "macos")).into_iter().rev();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clicked: Vec<bool> = order.map(|choice| self.button(ui, choice)).collect();
            clicked.contains(&true)
        })
        .inner
    }

    /// Returns true when the button closes the window at once.
    fn button(&mut self, ui: &mut Ui, choice: Choice) -> bool {
        match choice {
            Choice::Ok => {
                if ui.add(controls::primary(t("button.ok"))).clicked() {
                    self.properties.confirm();
                }
                false
            }
            Choice::Cancel => ui.add(Button::new(t("button.cancel"))).clicked(),
            Choice::Apply => {
                let apply = Button::new(t("button.apply"));
                if ui.add_enabled(self.properties.can_apply(), apply).clicked() {
                    self.properties.apply();
                }
                false
            }
        }
    }

    fn copied_message(&mut self, ctx: &Context) {
        let Some((message, since)) = &self.copied else {
            return;
        };
        let remaining = COPIED_FOR.saturating_sub(since.elapsed());
        if remaining.is_zero() {
            self.copied = None;
            return;
        }
        ctx.request_repaint_after(remaining);
        Area::new(Id::unique(("properties-copied", self.serial)))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -MESSAGE_OFFSET))
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .inner_margin(Margin::symmetric(CONTENT_PADDING, 8))
                    .show(ui, |ui| {
                        ui.set_max_width(ui.ctx().content_rect().width() - 48.0);
                        ui.add(eframe::egui::Label::new(message).wrap());
                    });
            });
    }
}
