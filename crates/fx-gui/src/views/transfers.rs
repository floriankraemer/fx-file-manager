//! Transfer panel above the status bar: one row per copy/move with progress, ETA, pause/resume/cancel,
//! the disk-full prompt and the error report of finished transfers.

use super::controls;
use crate::theme;
use eframe::egui::{Align, Label, Layout, RichText, ScrollArea, TextStyle, Ui, vec2};
use egui_theme::widgets::Button;
use fx_app::{Explorer, TransferInfo, TransferState, format_size, t, tn, tr};
use fx_core::CopyError;
use std::collections::HashSet;
use std::time::Duration;

/// Room for the percentage beside a progress bar.
const PERCENT_WIDTH: f32 = 48.0;
const PERCENT_HEIGHT: f32 = 16.0;
/// Error rows shown before the list scrolls.
const REPORT_HEIGHT: f32 = 140.0;

/// Which finished transfers have their error report expanded.
#[derive(Default)]
pub struct State {
    expanded: HashSet<u64>,
}

/// Share of the transfer that is done: by bytes once their total is final, else by files.
fn fraction(bytes: (u64, u64), files: (u64, u64), bytes_complete: bool) -> f32 {
    let (done, total) = if bytes_complete && bytes.1 > 0 {
        bytes
    } else {
        files
    };
    if total == 0 {
        return 0.0;
    }
    (done as f32 / total as f32).clamp(0.0, 1.0)
}

/// `1:05` or `1:02:03`.
pub fn format_eta(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// `120 of at least 400 files · 1.2 GB of 3.4 GB · 85 MB/s · 0:42 left`
pub fn progress_text(info: &TransferInfo) -> String {
    let Some(s) = &info.snapshot else {
        return String::new();
    };
    let files = if s.walk_complete {
        "transfer.files"
    } else {
        "transfer.files_at_least"
    };
    let bytes = if s.bytes_complete {
        "transfer.bytes"
    } else {
        "transfer.bytes_at_least"
    };
    let (done, total) = (s.files_done.to_string(), s.files_total.to_string());
    let mut parts = vec![
        tr(files, &[("done", &done), ("total", &total)]),
        tr(
            bytes,
            &[
                ("done", &format_size(s.bytes_done)),
                ("total", &format_size(s.bytes_total)),
            ],
        ),
    ];
    if info.rate >= 1.0 {
        parts.push(tr(
            "transfer.rate",
            &[("rate", &format_size(info.rate as u64))],
        ));
    }
    if let Some(eta) = info.eta {
        parts.push(tr("transfer.left", &[("time", &format_eta(eta))]));
    }
    parts.join(" · ")
}

pub fn show(ui: &mut Ui, explorer: &mut Explorer, st: &mut State) {
    for info in explorer.transfers() {
        ui.add_space(2.0);
        row(ui, explorer, st, &info);
    }
    ui.add_space(2.0);
}

fn row(ui: &mut Ui, explorer: &mut Explorer, st: &mut State, info: &TransferInfo) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(&info.label).strong().color(theme::text()));
        let status = match info.state {
            TransferState::Queued => Some((t("transfer.waiting"), theme::dim())),
            TransferState::Paused => Some((t("transfer.paused"), theme::dim())),
            TransferState::DiskFull => Some((t("transfer.disk_full"), theme::error())),
            TransferState::Running | TransferState::Finished => None,
        };
        if let Some((text, color)) = status {
            ui.colored_label(color, text);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            buttons(ui, explorer, st, info)
        });
    });
    // The lines under the buttons are text, not controls.
    ui.spacing_mut().interact_size.y = PERCENT_HEIGHT;
    if let Some(s) = &info.snapshot {
        let done = fraction(
            (s.bytes_done, s.bytes_total),
            (s.files_done, s.files_total),
            s.bytes_complete,
        );
        progress_row(ui, done);
        ui.horizontal(|ui| {
            ui.colored_label(theme::dim(), progress_text(info));
            if let Some(current) = &s.current {
                ui.colored_label(theme::dim(), format!("· {}", current.display()));
            }
        });
    }
    if let Some(summary) = &info.summary {
        let errors = summary.error_count();
        let mut parts = Vec::new();
        if summary.cancelled {
            parts.push(tn("transfer.cancelled_after", summary.files, &[]));
        } else if errors > 0 {
            parts.push(tn("transfer.finished_errors", errors as u64, &[]));
        }
        if !summary.kept_sources.is_empty() {
            parts.push(tn("transfer.kept", summary.kept_sources.len() as u64, &[]));
        }
        let color = if errors > 0 {
            theme::error()
        } else {
            theme::dim()
        };
        ui.colored_label(color, parts.join(" · "));
    }
    if st.expanded.contains(&info.id) {
        report(ui, info);
    }
}

/// The bar with the percentage in words beside it.
fn progress_row(ui: &mut Ui, done: f32) {
    let text = tr(
        "transfer.percent",
        &[("value", &format!("{:.0}", done * 100.0))],
    );
    ui.horizontal(|ui| {
        let width = ui.available_width() - PERCENT_WIDTH;
        let size = vec2(width, controls::PROGRESS_HEIGHT);
        ui.allocate_ui(size, |ui| controls::progress(ui, done));
        ui.label(text);
    });
}

fn button(ui: &mut Ui, label: &str) -> bool {
    ui.add(Button::new(label)).clicked()
}

fn buttons(ui: &mut Ui, explorer: &mut Explorer, st: &mut State, info: &TransferInfo) {
    match info.state {
        TransferState::Finished => {
            if button(ui, t("transfer.dismiss")) {
                st.expanded.remove(&info.id);
                explorer.dismiss_transfer(info.id);
            }
        }
        TransferState::DiskFull => {
            if button(ui, t("button.cancel")) {
                explorer.cancel_transfer(info.id);
            }
            if button(ui, t("transfer.skip_full")) {
                explorer.skip_disk_full(info.id);
            }
            if ui.add(controls::primary(t("transfer.retry"))).clicked() {
                explorer.resume_transfer(info.id);
            }
        }
        TransferState::Queued | TransferState::Running | TransferState::Paused => {
            if button(ui, t("button.cancel")) {
                explorer.cancel_transfer(info.id);
            }
            if info.state == TransferState::Paused {
                if button(ui, t("transfer.resume")) {
                    explorer.resume_transfer(info.id);
                }
            } else if info.state == TransferState::Running && button(ui, t("transfer.pause")) {
                explorer.pause_transfer(info.id);
            }
        }
    }
    if !info.errors.is_empty() {
        let open = st.expanded.contains(&info.id);
        let key = if open {
            "transfer.hide_problems"
        } else {
            "transfer.show_problems"
        };
        let label = tn(key, info.errors.len() as u64, &[]);
        if button(ui, &label) && !st.expanded.remove(&info.id) {
            st.expanded.insert(info.id);
        }
    }
}

/// The per-item report, with a button that copies it as text for a bug report or a retry list.
/// Only the visible rows are formatted and laid out, so a report of 100k lines costs nothing extra.
fn report(ui: &mut Ui, info: &TransferInfo) {
    let row_height = ui.text_style_height(&TextStyle::Body);
    ScrollArea::vertical()
        .id_salt(("transfer-report", info.id))
        .max_height(REPORT_HEIGHT)
        .auto_shrink([false, true])
        .show_rows(ui, row_height, info.errors.len(), |ui, rows| {
            for e in &info.errors[rows] {
                report_row(ui, e);
            }
        });
    if button(ui, t("transfer.copy_report")) {
        ui.ctx().copy_text(report_text(&info.errors));
    }
    ui.separator();
}

/// One line of fixed height; a longer one is elided and shown in full on hover.
fn report_row(ui: &mut Ui, e: &CopyError) {
    let color = if e.warning {
        theme::dim()
    } else {
        theme::error()
    };
    ui.add(Label::new(RichText::new(report_line(e)).color(color)).truncate());
}

fn report_line(e: &CopyError) -> String {
    let tag = t(if e.warning {
        "transfer.warning"
    } else {
        "transfer.error"
    });
    format!("{tag}: {e}")
}

fn report_text(errors: &[CopyError]) -> String {
    let lines: Vec<String> = errors.iter().map(report_line).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn fraction_ignores_a_partial_byte_total() {
        assert_eq!(fraction((100, 100), (25, 100), false), 0.25);
        assert_eq!(fraction((50, 100), (0, 3), true), 0.5);
        assert_eq!(fraction((0, 0), (1, 4), true), 0.25);
        assert_eq!(fraction((0, 0), (0, 0), false), 0.0);
    }

    fn finished_with(errors: usize) -> TransferInfo {
        let errors = (0..errors)
            .map(|i| CopyError {
                path: format!("f{i}").into(),
                op: fx_core::ErrorOp::Copy,
                kind: std::io::ErrorKind::PermissionDenied,
                os_code: None,
                message: "denied".into(),
                warning: false,
            })
            .collect();
        TransferInfo {
            id: 0,
            label: String::new(),
            state: TransferState::Finished,
            snapshot: None,
            rate: 0.0,
            eta: None,
            conflict: None,
            errors: std::sync::Arc::new(errors),
            summary: None,
        }
    }

    #[test]
    fn only_visible_report_rows_are_laid_out_and_all_are_copied() {
        let info = finished_with(10_000);
        assert_eq!(report_text(&info.errors).lines().count(), 10_000);
        let harness = Harness::new_ui_state(|ui, info| report(ui, info), info);
        let row = |i: usize| format!("{}: f{i}: could not copy: denied", t("transfer.error"));
        assert!(harness.query_by_label(&row(0)).is_some());
        assert!(harness.query_by_label(&row(9_999)).is_none());
    }

    #[test]
    fn eta_formats_minutes_and_hours() {
        assert_eq!(format_eta(Duration::from_secs(65)), "1:05");
        assert_eq!(format_eta(Duration::from_secs(3723)), "1:02:03");
        assert_eq!(format_eta(Duration::ZERO), "0:00");
    }
}
