//! Notices as the design system's toasts, shown bottom-right above the status bar.

use eframe::egui::Context;
use egui_theme::toast::{Level, Toast, Toasts};
use fx_app::{Notice, NoticeKind, t};

/// Height of the status bar, which the toasts stay clear of.
const STATUS_BAR: f32 = 40.0;

/// The toasts of the app. A notice starts its time when it is first shown.
#[derive(Default)]
pub struct Notices {
    pending: Vec<Notice>,
    toasts: Toasts<()>,
}

impl Notices {
    pub fn push(&mut self, notice: Notice) {
        self.pending.push(notice);
    }

    pub fn show(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        for notice in self.pending.drain(..) {
            let level = match notice.kind {
                NoticeKind::Info => Level::Info,
                NoticeKind::Error => Level::Error,
            };
            self.toasts.push(Toast::new(level, notice.text), now);
        }
        if !self.toasts.is_empty() {
            self.toasts.show(ctx, STATUS_BAR, t("transfer.dismiss"));
        }
    }
}
