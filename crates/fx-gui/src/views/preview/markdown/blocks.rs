use super::culling::{Culling, address};
use super::inline;
use crate::theme;
use eframe::egui::{self, Align, Checkbox, Grid, Label, Layout, RichText, ScrollArea};
use eframe::egui::{TextStyle, TextWrapMode, Ui, vec2};
use fx_app::preview::markdown::{Alignment, Block, Inline, ListItem};

pub(super) const BLOCK_GAP: f32 = 8.0;
const LIST_GAP: f32 = 4.0;
const CELL_GAP: f32 = 12.0;
const CODE_PADDING: i8 = 6;
const CODE_RADIUS: u8 = 4;

pub(super) fn show(culling: &mut Culling, ui: &mut Ui, blocks: &[Block]) {
    for block in blocks {
        culling.draw(ui, block, |culling, ui| one(culling, ui, block));
    }
}

fn one(culling: &mut Culling, ui: &mut Ui, block: &Block) {
    match block {
        Block::Heading { level, inlines } => inline::heading(ui, *level, inlines),
        Block::Paragraph(inlines) => inline::body(ui, inlines),
        Block::List { start, items } => list(culling, ui, *start, items),
        Block::Quote(inner) => {
            ui.indent(address(block), |ui| show(culling, ui, inner));
        }
        Block::Code { text } => code(ui, address(block), text),
        Block::Table {
            header,
            rows,
            alignments,
        } => {
            let table = Table {
                header,
                rows,
                alignments,
            };
            table.show(culling, ui, address(block));
        }
        Block::Rule => {
            ui.separator();
        }
    }
}

fn list(culling: &mut Culling, ui: &mut Ui, start: Option<u64>, items: &[ListItem]) {
    ui.spacing_mut().item_spacing.y = LIST_GAP;
    for (index, item) in items.iter().enumerate() {
        let number = start.map(|first| first.saturating_add(index as u64));
        culling.draw(ui, item, |culling, ui| {
            ui.horizontal_top(|ui| {
                marker(ui, number, item.task);
                ui.vertical(|ui| show(culling, ui, &item.blocks));
            });
        });
    }
}

/// A column of fixed width, so that the texts of a list line up.
fn marker(ui: &mut Ui, number: Option<u64>, task: Option<bool>) {
    let line = ui.text_style_height(&TextStyle::Body);
    let room = vec2(line * 1.5, line);
    ui.allocate_ui_with_layout(room, Layout::right_to_left(Align::Min), |ui| {
        ui.set_min_width(room.x);
        match (task, number) {
            (Some(mut checked), _) => {
                ui.add_enabled(false, Checkbox::without_text(&mut checked));
            }
            (None, Some(number)) => {
                ui.colored_label(theme::dim(), format!("{number}."));
            }
            (None, None) => {
                ui.colored_label(theme::dim(), "\u{2022}");
            }
        }
    });
}

fn code(ui: &mut Ui, id: usize, text: &str) {
    let frame = egui::Frame::new()
        .fill(theme::panel_hi())
        .inner_margin(CODE_PADDING)
        .corner_radius(CODE_RADIUS);
    frame.show(ui, |ui| {
        horizontal_scroll(id).show(ui, |ui| {
            let body = RichText::new(text.trim_end_matches('\n'))
                .monospace()
                .color(theme::text());
            ui.add(
                Label::new(body)
                    .wrap_mode(TextWrapMode::Extend)
                    .selectable(true),
            );
        });
    });
}

fn horizontal_scroll(id: usize) -> ScrollArea {
    ScrollArea::horizontal()
        .id_salt(id)
        .auto_shrink([false, true])
}

#[derive(Clone, Copy)]
struct Table<'a> {
    header: &'a [Vec<Inline>],
    rows: &'a [Vec<Vec<Inline>>],
    alignments: &'a [Alignment],
}

impl Table<'_> {
    fn show(self, culling: &mut Culling, ui: &mut Ui, id: usize) {
        let widths = self.column_widths(culling);
        horizontal_scroll(id).show(ui, |ui| {
            let grid = Grid::new(id)
                .striped(true)
                .spacing(vec2(CELL_GAP, LIST_GAP));
            grid.show(ui, |ui| self.cells(culling, ui, &widths));
        });
    }

    fn cells(self, culling: &mut Culling, ui: &mut Ui, widths: &[f32]) {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        self.row(culling, ui, self.header, widths, true);
        for row in self.rows {
            self.row(culling, ui, row, widths, false);
        }
    }

    /// The widest cell of each column, as far as cells have been measured.
    fn column_widths(self, culling: &Culling) -> Vec<f32> {
        let width = |column: usize| {
            std::iter::once(self.header)
                .chain(self.rows.iter().map(Vec::as_slice))
                .filter_map(|row| row.get(column))
                .map(|cell| culling.width_of(cell))
                .fold(0.0, f32::max)
        };
        (0..self.alignments.len()).map(width).collect()
    }

    fn row(
        self,
        culling: &mut Culling,
        ui: &mut Ui,
        cells: &[Vec<Inline>],
        widths: &[f32],
        header: bool,
    ) {
        for ((cell, alignment), width) in cells.iter().zip(self.alignments).zip(widths) {
            let free = (width - culling.width_of(cell)).max(0.0);
            let indent = match alignment {
                Alignment::Left => 0.0,
                Alignment::Center => free / 2.0,
                Alignment::Right => free,
            };
            ui.horizontal(|ui| {
                ui.add_space(indent);
                culling.draw(ui, cell, |_, ui| inline::cell(ui, cell, header));
            });
        }
        ui.end_row();
    }
}
