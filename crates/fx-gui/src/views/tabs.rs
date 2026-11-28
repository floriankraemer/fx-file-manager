use super::menu::bar_button;
use super::tab_drag::{self, DraggedTab, Strip};
use crate::command::{Command, tip};
use crate::theme;
use eframe::egui::{DragAndDrop, PointerButton, Rect, Response, Sense, Ui};
use fx_app::Explorer;

pub fn show(ui: &mut Ui, explorer: &mut Explorer) {
    let mut activate = None;
    let mut close = None;
    let mut add = false;
    let window = explorer.window();
    let mut tabs = Vec::new();
    let row = ui.horizontal(|ui| {
        let active = explorer.active_index();
        for (i, tab) in explorer.tabs().iter().enumerate() {
            let (resp, close_clicked) = tab_button(ui, tab.title(), i == active);
            if close_clicked {
                close = Some(i);
            }
            tabs.push(resp.rect);
            if resp.drag_started_by(PointerButton::Primary) {
                let dragged = DraggedTab {
                    tab: tab.id(),
                    from: window,
                };
                DragAndDrop::set_payload(ui.ctx(), dragged);
            }
            if resp.clicked() {
                activate = Some(i);
            }
            if resp.middle_clicked() {
                close = Some(i);
            }
        }
        if bar_button(ui, "+", true)
            .on_hover_text(tip("tip.new_tab", Command::NewTab))
            .clicked()
        {
            add = true;
        }
    });
    // The whole width of the panel takes a drop, not only the part the tabs cover.
    let rect = Rect::from_x_y_ranges(ui.max_rect().x_range(), row.response.rect.y_range());
    tab_drag::record_strip(ui.ctx(), Strip { rect, tabs });
    if add {
        explorer.new_tab(explorer.active().path().to_path_buf());
    }
    if let Some(i) = activate {
        explorer.set_active(i);
    }
    if let Some(i) = close {
        explorer.close_tab(i);
    }
}

/// One tab, clickable and draggable over its whole frame; returns its response and whether its close button was clicked.
fn tab_button(ui: &mut Ui, title: String, selected: bool) -> (Response, bool) {
    let inner = ui.scope_builder(
        egui::UiBuilder::new().sense(Sense::click_and_drag()),
        |ui| {
            tab_frame(selected)
                .show(ui, |ui| tab_contents(ui, title, selected))
                .inner
        },
    );
    (inner.response, inner.inner)
}

fn tab_frame(selected: bool) -> egui::Frame {
    egui::Frame::new()
        .fill(if selected {
            theme::bg()
        } else {
            theme::panel_hi()
        })
        .stroke(if selected {
            egui::Stroke::new(1.0, theme::accent())
        } else {
            egui::Stroke::NONE
        })
        .corner_radius(egui::CornerRadius {
            nw: 4,
            ne: 4,
            sw: 0,
            se: 0,
        })
        .inner_margin(egui::Margin {
            left: 12,
            right: 6,
            top: 4,
            bottom: 4,
        })
}

/// Title and close button; returns whether the close button was clicked.
fn tab_contents(ui: &mut Ui, title: String, selected: bool) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        // Not selectable: a selectable label senses clicks and would swallow the tab's own click.
        let title = egui::RichText::new(title).color(if selected {
            theme::accent()
        } else {
            theme::text()
        });
        ui.add(egui::Label::new(title).selectable(false));
        ui.scope(|ui| {
            ui.style_mut().spacing.button_padding = egui::vec2(4.0, 2.0);
            ui.add(egui::Button::new("×").frame_when_inactive(false))
        })
        .inner
        .on_hover_text(tip("tip.close_tab", Command::CloseTab))
        .clicked()
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::show;
    use egui::{PointerButton, Pos2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use fx_app::Explorer;
    use std::path::PathBuf;

    /// An explorer with tabs `a`, `b`, `c` (last one active) on real directories.
    fn explorer() -> Explorer {
        let root = std::env::temp_dir().join(format!("fx-gui-tabs-{}", std::process::id()));
        let dir = |name: &str| -> PathBuf {
            let path = root.join(name);
            std::fs::create_dir_all(&path).unwrap();
            path
        };
        let mut explorer = Explorer::new(dir("a"), || {});
        explorer.new_tab(dir("b"));
        explorer.new_tab(dir("c"));
        explorer
    }

    /// Renders the strip inside a top panel, as the app does.
    fn harness() -> Harness<'static, Explorer> {
        let mut harness = Harness::new_ui_state(
            |ui, explorer| {
                egui::Panel::top("tabs").show(ui, |ui| show(ui, explorer));
            },
            explorer(),
        );
        crate::theme::apply(&harness.ctx, &fx_app::Settings::default());
        harness.run();
        harness
    }

    /// Like a real user: move, wait, press, wait, release, each in its own frame.
    fn click_at(harness: &mut Harness<'_, Explorer>, pos: Pos2, button: PointerButton) {
        harness.hover_at(pos);
        harness.run();
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            });
            harness.run();
        }
    }

    fn center(harness: &Harness<'_, Explorer>, label: &str) -> Pos2 {
        harness.get_by_label(label).rect().center()
    }

    fn titles(explorer: &Explorer) -> Vec<String> {
        explorer.tabs().iter().map(|t| t.title()).collect()
    }

    #[test]
    fn dragging_a_tab_past_another_marks_the_gap_behind_it() {
        use crate::views::tab_drag;
        let mut harness = harness();
        let from = center(&harness, "a");
        let to = center(&harness, "+");
        harness.drag_at(from);
        harness.run();
        harness.hover_at(to);
        harness.run();
        let window = harness.state().window();
        let placed = tab_drag::placed(&harness.ctx, egui::ViewportId::ROOT, window);
        assert_eq!(tab_drag::target(&harness.ctx, &[placed]), Some((window, 3)));
    }

    #[test]
    fn close_button_closes_an_inactive_tab() {
        let mut harness = harness();
        let close = harness
            .get_all_by_label("×")
            .next()
            .unwrap()
            .rect()
            .center();
        click_at(&mut harness, close, PointerButton::Primary);
        assert_eq!(titles(harness.state()), ["b", "c"]);
        assert_eq!(harness.state().active_index(), 1);
    }

    #[test]
    fn close_button_closes_the_active_tab() {
        let mut harness = harness();
        let close = harness
            .get_all_by_label("×")
            .last()
            .unwrap()
            .rect()
            .center();
        click_at(&mut harness, close, PointerButton::Primary);
        assert_eq!(titles(harness.state()), ["a", "b"]);
    }

    #[test]
    fn clicking_a_title_selects_the_tab() {
        let mut harness = harness();
        let pos = center(&harness, "a");
        click_at(&mut harness, pos, PointerButton::Primary);
        assert_eq!(titles(harness.state()).len(), 3);
        assert_eq!(harness.state().active_index(), 0);
    }

    #[test]
    fn clicking_tab_padding_selects_the_tab() {
        let mut harness = harness();
        let pos = harness.get_by_label("a").rect().left_center() - egui::vec2(6.0, 0.0);
        click_at(&mut harness, pos, PointerButton::Primary);
        assert_eq!(harness.state().active_index(), 0);
    }

    #[test]
    fn middle_click_closes_the_tab() {
        let mut harness = harness();
        let pos = center(&harness, "a");
        click_at(&mut harness, pos, PointerButton::Middle);
        assert_eq!(titles(harness.state()), ["b", "c"]);
    }
}
