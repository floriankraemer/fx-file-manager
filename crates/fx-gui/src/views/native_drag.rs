//! Drags files out of fx into other programs on macOS.

use drag::{DragItem, Image, Options};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::NSApplication;
use raw_window_handle::{
    AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle,
};
use std::path::PathBuf;
use std::ptr::NonNull;

const PREVIEW: &[u8] = include_bytes!("../../../../assets/drag-icon.png");

/// The window the drag leaves from: whichever fx window has focus, since a drag only starts under the pointer.
struct Source(RawWindowHandle);

impl HasWindowHandle for Source {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: the handle was just read from the focused window, which outlives this call.
        Ok(unsafe { WindowHandle::borrow_raw(self.0) })
    }
}

/// Starts dragging `paths`. Returns at once.
pub fn start(paths: Vec<PathBuf>) {
    let Some(handle) = focused_window() else {
        log::debug!("no fx window has focus, so no drag starts");
        return;
    };
    let result = drag::start_drag(
        &Source(handle),
        DragItem::Files(paths),
        Image::Raw(PREVIEW.to_vec()),
        |_, _| {},
        Options::default(),
    );
    if let Err(err) = result {
        log::warn!("starting the drag failed: {err}");
    }
}

fn focused_window() -> Option<RawWindowHandle> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let view = app.keyWindow()?.contentView()?;
    let view = NonNull::new(Retained::as_ptr(&view) as *mut _)?;
    Some(RawWindowHandle::AppKit(AppKitWindowHandle::new(view)))
}
