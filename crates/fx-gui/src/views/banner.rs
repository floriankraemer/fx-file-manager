//! A strip above the listing that names a problem and offers a way out: an unavailable device, a lost connection.

use super::icons::{self, Icon};
use crate::theme;
use eframe::egui::{Align, Frame, Layout, RichText, Sense, Stroke, Ui, vec2};
use egui_theme::theme::BOX_RADIUS;
use egui_theme::widgets::{Button, CONTENT_PADDING, Kind};
use fx_app::{Explorer, LoadState, Place, t, tr};
use fx_core::DeviceAction;

const ICON_SIZE: f32 = 16.0;

pub struct Banner<'a> {
    pub message: &'a str,
    pub note: &'a str,
    /// Button labels in reading order.
    pub buttons: &'a [&'a str],
    /// Index of the main action.
    pub primary: usize,
}

/// Draws the banner. Returns the index of the button that was pressed.
pub fn show(ui: &mut Ui, banner: &Banner<'_>) -> Option<usize> {
    let colors = egui_theme::theme::colors(ui.ctx());
    Frame::new()
        .fill(colors.panel)
        .stroke(Stroke::new(1.0, colors.border))
        .corner_radius(BOX_RADIUS)
        .inner_margin(CONTENT_PADDING)
        .show(ui, |ui| content(ui, banner))
        .inner
}

fn content(ui: &mut Ui, banner: &Banner<'_>) -> Option<usize> {
    ui.horizontal(|ui| {
        let (icon, _) = ui.allocate_exact_size(vec2(ICON_SIZE, ICON_SIZE), Sense::hover());
        let warning = egui_theme::theme::colors(ui.ctx()).warning;
        icons::glyph(ui, icon, Icon::WARNING, warning);
        let strong = ui.visuals().strong_text_color();
        ui.label(RichText::new(banner.message).color(strong));
        ui.colored_label(theme::dim(), banner.note);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            buttons(ui, banner)
        })
        .inner
    })
    .inner
}

/// Right-to-left lays the first widget out rightmost, so go backwards to keep reading order.
fn buttons(ui: &mut Ui, banner: &Banner<'_>) -> Option<usize> {
    let mut pressed = None;
    for (index, label) in banner.buttons.iter().enumerate().rev() {
        let kind = if index == banner.primary {
            Kind::Primary
        } else {
            Kind::Normal
        };
        if ui.add(Button::new(label).kind(kind)).clicked() {
            pressed = Some(index);
        }
    }
    pressed
}

/// Shown above a remote tab whose connection is lost or not made yet. Returns whether the rows are stale.
/// Details copies the diagnostics, Cancel leaves the navigation that did not connect, Reconnect tries again.
pub fn connection_lost(ui: &mut Ui, explorer: &mut Explorer) -> bool {
    let Some(lost) = explorer.connection_banner(explorer.active()) else {
        return false;
    };
    let buttons = [
        t("banner.details"),
        t("banner.cancel"),
        t("banner.reconnect"),
    ];
    let banner = Banner {
        message: &lost.message,
        note: &lost.note,
        buttons: &buttons,
        primary: 2,
    };
    match show(ui, &banner) {
        Some(0) => ui.ctx().copy_text(lost.diagnostics),
        Some(1) => explorer.cancel_remote_navigation(),
        Some(2) => explorer.reconnect_server(&lost.server),
        _ => {}
    }
    true
}

/// Shown when the active folder failed to list and lies on a removable, network or phone device.
/// Offers Reconnect where the OS has such an action for the device.
pub fn device_unavailable(ui: &mut Ui, explorer: &mut Explorer, places: &[Place]) {
    let tab = explorer.active();
    if !matches!(tab.state(), LoadState::Failed(_)) {
        return;
    }
    let Some(device) = Place::device_holding(places, tab.path()).cloned() else {
        return;
    };
    let reconnect = device.actions().contains(&DeviceAction::Reconnect);
    let message = tr("places.unavailable", &[("name", &device.label)]);
    let buttons: &[&str] = if reconnect {
        &[t("cmd.reconnect")]
    } else {
        &[]
    };
    let banner = Banner {
        message: &message,
        note: t("places.unavailable_note"),
        buttons,
        primary: 0,
    };
    if show(ui, &banner) == Some(0) {
        explorer.run_device_action(device, DeviceAction::Reconnect);
    }
}
