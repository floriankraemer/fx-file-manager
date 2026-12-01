//! The Properties windows: one native window per selection, none of them blocks the file windows.

mod rows;
mod sharing;
mod widgets;
mod window;

use eframe::egui::{Context, ViewportCommand};
use fx_app::Explorer;
use std::path::PathBuf;
use std::time::Duration;
use window::Window;

/// Folder totals grow without waking the UI, so they are sampled.
const REFRESH: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct Windows {
    open: Vec<Window>,
    next_serial: u64,
}

impl Windows {
    /// Opens a window for `paths`, or focuses the one that already shows them.
    pub fn open(&mut self, ctx: &Context, explorer: &mut Explorer, paths: Vec<PathBuf>) {
        if let Some(window) = self.open.iter().find(|w| w.properties.shows(&paths)) {
            ctx.send_viewport_cmd_to(window.viewport_id(), ViewportCommand::Focus);
            return;
        }
        if let Some(properties) = explorer.open_properties(paths) {
            self.next_serial += 1;
            self.open.push(Window::new(self.next_serial, properties));
        }
    }

    /// Takes in what the background work of every window delivered.
    pub fn poll(&mut self, ctx: &Context, explorer: &mut Explorer) {
        for window in &mut self.open {
            explorer.settle_properties(&mut window.properties);
        }
        if self.open.iter().any(|w| w.properties.busy()) {
            ctx.request_repaint_after(REFRESH);
        }
    }

    /// Draws every window and drops the closed ones, which cancels their work.
    pub fn show(&mut self, ctx: &Context) {
        self.open.retain_mut(|window| !window.show(ctx));
    }
}

#[cfg(test)]
mod tests;
