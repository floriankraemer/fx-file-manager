use super::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop,
    ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::{MODIFIERKEYS_FLAGS, SS_NOTIFY};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, mouse_event,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SetCursorPos, WINDOW_STYLE, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::{Ref, implement, w};

fn init_ole() {
    // SAFETY: the reserved argument is empty; each test thread initializes OLE for itself.
    unsafe { OleInitialize(None) }.unwrap();
}

fn four_files(dir: &Path) -> Vec<PathBuf> {
    let names = ["a.mp3", "b (Official Video).mp3", "Don't.mp3", "дім.mp3"];
    names
        .map(|name| {
            let path = dir.join(name);
            std::fs::write(&path, name).unwrap();
            path
        })
        .to_vec()
}

/// The files a program reads from the drop, as Explorer's own drags provide them.
fn dropped_files(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: `format` asks for a global handle, which stays valid until it is released below.
    unsafe {
        let mut medium = data.GetData(&format).unwrap();
        let drop = HDROP(medium.u.hGlobal.0);
        let files = (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|i| {
                let mut name = [0; 1024];
                let len = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                PathBuf::from(String::from_utf16(&name[..len]).unwrap())
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        files
    }
}

#[test]
fn several_files_are_offered_together() {
    init_ole();
    let dir = tempfile::tempdir().unwrap();
    let root = long_path(dir.path());
    let files = four_files(&root);
    assert_eq!(dropped_files(&data_object(&files).unwrap()), files);
}

/// The temporary folder may be given in its short 8.3 form, which the shell expands.
fn long_path(dir: &Path) -> PathBuf {
    let full = std::fs::canonicalize(dir).unwrap();
    PathBuf::from(full.to_str().unwrap().trim_start_matches(r"\\?\"))
}

/// Skipped where the administrative share is off or the user is no administrator.
#[test]
fn files_on_a_network_share_are_offered() {
    init_ole();
    let dir = tempfile::tempdir().unwrap();
    let root = long_path(dir.path());
    let share = root.to_str().unwrap().replacen(':', "$", 1);
    let share = PathBuf::from(format!(r"\\localhost\{share}"));
    if !share.is_dir() {
        return;
    }
    let files = four_files(&share);
    assert_eq!(dropped_files(&data_object(&files).unwrap()), files);
}

#[test]
fn a_file_that_vanished_is_an_error() {
    init_ole();
    let dir = tempfile::tempdir().unwrap();
    assert!(data_object(&[dir.path().join("gone.mp3")]).is_err());
}

type Received = Arc<Mutex<Option<(Vec<PathBuf>, DROPEFFECT)>>>;

#[implement(IDropTarget)]
struct Target(Received);

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        _data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.DragOver(MODIFIERKEYS_FLAGS(0), &POINTL::default(), effect)
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        _at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: OLE passes a valid pointer to the effects the source allows.
        unsafe { *effect &= DROPEFFECT_COPY };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        _at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: OLE passes a valid pointer to the effects the source allows.
        let allowed = unsafe { *effect };
        *self.0.lock().unwrap() = Some((dropped_files(data.ok()?), allowed));
        Ok(())
    }
}

fn mouse(action: MOUSE_EVENT_FLAGS, dx: i32) {
    // SAFETY: mouse_event takes its arguments by value.
    unsafe { mouse_event(action, dx, 0, 0, 0) };
}

/// Without `SS_NOTIFY` a static control lets the pointer through to the window behind it.
fn target_window() -> HWND {
    // SAFETY: the class is a system class and the strings are static.
    unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            w!("STATIC"),
            w!("fx drop target"),
            WS_POPUP | WS_VISIBLE | WINDOW_STYLE(SS_NOTIFY.0),
            100,
            100,
            300,
            300,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap()
}

/// Moves the pointer until the drag has surely begun, then lets go.
fn release_later() -> std::thread::JoinHandle<()> {
    std::thread::spawn(|| {
        for step in 0..20 {
            std::thread::sleep(Duration::from_millis(100));
            mouse(MOUSEEVENTF_MOVE, if step % 2 == 0 { 5 } else { -5 });
        }
        mouse(MOUSEEVENTF_LEFTUP, 0);
    })
}

#[test]
#[ignore = "takes over the mouse"]
fn system_drag_drops_all_files_as_a_copy() {
    init_ole();
    let dir = tempfile::tempdir().unwrap();
    let files = four_files(&long_path(dir.path()));
    let received = Received::default();
    let window = target_window();
    let target: IDropTarget = Target(received.clone()).into();
    // SAFETY: the window belongs to this thread and lives until it is destroyed below.
    unsafe {
        RegisterDragDrop(window, &target).unwrap();
        SetCursorPos(250, 250).unwrap();
    }
    assert!(
        !over_other_program(),
        "the target window is not under the pointer"
    );
    mouse(MOUSEEVENTF_LEFTDOWN, 0);
    let release = release_later();
    drag(&files).unwrap();
    release.join().unwrap();
    // SAFETY: as above.
    unsafe {
        RevokeDragDrop(window).unwrap();
        DestroyWindow(window).unwrap();
    }
    let got = received.lock().unwrap().take();
    assert_eq!(got, Some((files.clone(), DROPEFFECT_COPY)));
    assert!(files.iter().all(|file| file.exists()));
}
