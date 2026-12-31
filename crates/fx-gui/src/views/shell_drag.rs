//! Drags files out of fx into other Windows programs through the shell.

use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{IBindCtx, IDataObject};
use windows::Win32::System::Ole::{DROPEFFECT_COPY, IDropSource};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName,
};
use windows::core::{HSTRING, Result};
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint,
};

/// Drags `paths` with the pointer. Returns after the drop.
pub fn start(paths: &[PathBuf]) {
    if !dragging() {
        log::debug!("the mouse button is up and fx has no focus, so no drag starts");
        return;
    }
    if let Err(err) = drag(paths) {
        log::warn!("dragging {} files out failed: {err}", paths.len());
    }
}

/// True while the pointer is on a window of another program, also one that lies in front of fx.
pub fn over_other_program() -> bool {
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: GetCursorPos writes one POINT through the valid pointer it is given.
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return false;
    }
    // SAFETY: WindowFromPoint takes its argument by value and only reads window manager state.
    let window = unsafe { WindowFromPoint(point) };
    !window.is_null() && !is_ours(window)
}

/// A release that fx missed, because another program took the foreground, must not drop files there.
fn dragging() -> bool {
    // SAFETY: GetForegroundWindow takes no arguments and only reads window manager state.
    is_ours(unsafe { GetForegroundWindow() }) || button_held()
}

/// Reads the physical buttons, which the user may have swapped, so either one counts.
fn button_held() -> bool {
    [VK_LBUTTON, VK_RBUTTON]
        .into_iter()
        // SAFETY: GetAsyncKeyState only reads the state of the key it is given.
        .any(|key| unsafe { GetAsyncKeyState(i32::from(key)) } < 0)
}

fn is_ours(window: HWND) -> bool {
    let mut process = 0;
    // SAFETY: GetWindowThreadProcessId writes one u32 through the valid pointer it is given.
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    // SAFETY: GetCurrentProcessId takes no arguments.
    process == unsafe { GetCurrentProcessId() }
}

/// Only offers a copy, so no program can take the files away from their folder.
fn drag(paths: &[PathBuf]) -> Result<()> {
    let data = data_object(paths)?;
    // SAFETY: `data` outlives the call, and winit initialized OLE on this thread. Without a
    // source of our own the shell provides one, which also draws the files under the pointer.
    unsafe { SHDoDragDrop(None, &data, None::<&IDropSource>, DROPEFFECT_COPY) }?;
    Ok(())
}

fn data_object(paths: &[PathBuf]) -> Result<IDataObject> {
    let items = paths
        .iter()
        .map(|path| ItemId::parse(path))
        .collect::<Result<Vec<_>>>()?;
    let ids: Vec<_> = items.iter().map(|item| item.0.cast_const()).collect();
    // SAFETY: every id is valid until `items` is dropped, and the shell copies them.
    unsafe {
        SHCreateShellItemArrayFromIDLists(&ids)?.BindToHandler(None::<&IBindCtx>, &BHID_DataObject)
    }
}

struct ItemId(*mut ITEMIDLIST);

impl ItemId {
    /// Takes the path as fx shows it. The shell rejects the `\\?\` form that canonicalizing gives
    /// files on network drives.
    fn parse(path: &Path) -> Result<Self> {
        let mut id = std::ptr::null_mut();
        // SAFETY: the name is NUL-terminated and `id` is a valid place for the result.
        unsafe {
            SHParseDisplayName(&HSTRING::from(path), None::<&IBindCtx>, &mut id, 0, None)?;
        }
        Ok(Self(id))
    }
}

impl Drop for ItemId {
    fn drop(&mut self) {
        // SAFETY: the shell allocated the id in `parse`, and nothing else frees it.
        unsafe { ILFree(Some(self.0)) };
    }
}

#[cfg(test)]
mod tests;
