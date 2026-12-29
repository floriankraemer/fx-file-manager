//! Runs of mixed styles as one layout job; links are widgets of their own between those jobs.

use crate::theme;
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontFamily, FontId, Hyperlink, Label, Stroke, TextStyle};
use eframe::egui::{TextWrapMode, Ui};
use fx_app::preview::markdown::{Inline, Span};

/// Sizes of the six heading levels relative to the body text.
const HEADING_SCALE: [f32; 6] = [1.6, 1.4, 1.25, 1.15, 1.05, 1.0];

#[derive(Clone, Copy)]
struct Base {
    size: f32,
    /// Headings stand out as a whole, the way bold runs do.
    strong: bool,
}

pub(super) fn body(ui: &mut Ui, inlines: &[Inline]) {
    show(ui, inlines, base(ui, 1.0, false));
}

pub(super) fn cell(ui: &mut Ui, inlines: &[Inline], header: bool) {
    show(ui, inlines, base(ui, 1.0, header));
}

pub(super) fn heading(ui: &mut Ui, level: u8, inlines: &[Inline]) {
    let index = usize::from(level.saturating_sub(1)).min(HEADING_SCALE.len() - 1);
    show(ui, inlines, base(ui, HEADING_SCALE[index], true));
}

fn base(ui: &Ui, scale: f32, strong: bool) -> Base {
    let size = TextStyle::Body.resolve(ui.style()).size * scale;
    Base { size, strong }
}

fn show(ui: &mut Ui, inlines: &[Inline], base: Base) {
    if inlines.iter().all(|i| link(i).is_none()) {
        ui.add(Label::new(job(ui, inlines, base)).selectable(true));
        return;
    }
    let row = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for run in inlines.chunk_by(|a, b| link(a) == link(b)) {
            run_widget(ui, run, base);
        }
    };
    if ui.wrap_mode() == TextWrapMode::Extend {
        ui.horizontal(row);
    } else {
        ui.horizontal_wrapped(row);
    }
}

fn run_widget(ui: &mut Ui, run: &[Inline], base: Base) {
    let text = job(ui, run, base);
    match run.first().and_then(link) {
        Some(url) => ui.add(Hyperlink::from_label_and_url(text, url)),
        None => ui.add(Label::new(text).selectable(true)),
    };
}

fn link(inline: &Inline) -> Option<&str> {
    match inline {
        Inline::Text(span) => span.link.as_deref(),
        Inline::Break => None,
    }
}

fn job(ui: &Ui, inlines: &[Inline], base: Base) -> LayoutJob {
    let mut job = LayoutJob::default();
    for inline in inlines {
        match inline {
            Inline::Text(span) => job.append(&span.text, 0.0, format(ui, span, base)),
            Inline::Break => job.append("\n", 0.0, format(ui, &Span::default(), base)),
        }
    }
    job
}

fn format(ui: &Ui, span: &Span, base: Base) -> TextFormat {
    let family = if span.code {
        FontFamily::Monospace
    } else {
        FontFamily::Proportional
    };
    // egui has no bold face here, so weight is shown by the stronger text color.
    let color = if span.bold || base.strong {
        ui.visuals().strong_text_color()
    } else {
        theme::text()
    };
    // A link widget paints placeholder text in the link color.
    let (color, line_color) = match span.link {
        Some(_) => (Color32::PLACEHOLDER, ui.visuals().hyperlink_color),
        None => (color, color),
    };
    let mut format = TextFormat {
        font_id: FontId::new(base.size, family),
        color,
        italics: span.italic,
        ..TextFormat::default()
    };
    if span.strike {
        format.strikethrough = Stroke::new(1.0, line_color);
    }
    if span.code {
        format.background = theme::panel_hi();
    }
    format
}
