//! The operating system's own "Open with" application chooser.

use std::path::Path;
use std::thread::{self, JoinHandle};

/// Lets the user pick the application for `path` in the system's chooser and opens the file with it.
/// The chooser is modal and slow, so it runs on its own thread and the window stays live.
/// Cancelling is not an error. `on_unavailable` is called, from the chooser's thread, only when the system offers no chooser.
pub fn open_with_chooser(path: &Path, on_unavailable: impl FnOnce() + Send + 'static) {
    in_background(path, on_unavailable, choose_and_open);
}

fn in_background<F: FnOnce() + Send + 'static>(
    path: &Path,
    on_unavailable: F,
    choose: fn(&Path, F),
) -> JoinHandle<()> {
    let path = path.to_path_buf();
    thread::spawn(move || choose(&path, on_unavailable))
}

#[cfg(windows)]
fn choose_and_open(path: &Path, _on_unavailable: impl FnOnce()) {
    use std::os::windows::ffi::OsStrExt;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    show_open_with_dialog(&file);
}

/// Runs the modal "Open with" dialog for the NUL-terminated wide path `file` on the calling thread.
#[cfg(windows)]
fn show_open_with_dialog(file: &[u16]) {
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{
        OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SHOpenWithDialog,
    };
    let info = OPENASINFO {
        pcszFile: file.as_ptr(),
        pcszClass: std::ptr::null(),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
    };
    // SAFETY: shell dialogs need COM on the calling thread; `file` is NUL-terminated and outlives the call.
    unsafe {
        let com = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let hr = SHOpenWithDialog(std::ptr::null_mut(), &info);
        if hr < 0 {
            log::debug!("SHOpenWithDialog failed: HRESULT {hr:#x}");
        }
        if com >= 0 {
            CoUninitialize();
        }
    }
}

/// The desktop portal's `OpenFile` with `ask` shows the desktop's native chooser, in or out of a sandbox.
#[cfg(target_os = "linux")]
fn choose_and_open(path: &Path, on_unavailable: impl FnOnce()) {
    choose_through(path, on_unavailable, zbus::blocking::Connection::session);
}

#[cfg(target_os = "linux")]
fn choose_through(
    path: &Path,
    on_unavailable: impl FnOnce(),
    bus: impl FnOnce() -> zbus::Result<zbus::blocking::Connection>,
) {
    if let Err(err) = ask_portal(path, bus) {
        log::warn!("open-with portal failed for {}: {err}", path.display());
        on_unavailable();
    }
}

#[cfg(target_os = "linux")]
fn ask_portal(
    path: &Path,
    bus: impl FnOnce() -> zbus::Result<zbus::blocking::Connection>,
) -> zbus::Result<()> {
    use std::collections::HashMap;
    use zbus::zvariant::{Fd, Value};
    let file = std::fs::File::open(path)?;
    let options = HashMap::from([("ask", Value::from(true))]);
    bus()?.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.OpenURI"),
        "OpenFile",
        &("", Fd::from(&file), options),
    )?;
    Ok(())
}

/// macOS has no chooser command, so AppleScript's `choose application` picks the app and `open -a` runs it.
#[cfg(target_os = "macos")]
fn choose_and_open(path: &Path, _on_unavailable: impl FnOnce()) {
    use std::process::Command;
    let chosen = fx_core::system_program("osascript").and_then(|osascript| {
        Command::new(osascript)
            .args(["-e", "POSIX path of (choose application)"])
            .output()
    });
    let out = match chosen {
        Ok(out) if out.status.success() => out,
        Ok(out) => return log::debug!("no application chosen: {}", out.status),
        Err(err) => return log::warn!("cannot run osascript: {err}"),
    };
    let app = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let opened = fx_core::system_program("open")
        .and_then(|open| Command::new(open).arg("-a").arg(&app).arg(path).status());
    if let Err(err) = opened {
        log::warn!("open -a {app} {} failed: {err}", path.display());
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn choose_and_open(_path: &Path, on_unavailable: impl FnOnce()) {
    on_unavailable();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn the_chooser_runs_off_the_calling_thread_with_the_path() {
        let (tx, rx) = mpsc::channel();
        let done = move || tx.send(thread::current().id()).unwrap();
        in_background(Path::new("a.txt"), done, |path, done| {
            assert_eq!(path, Path::new("a.txt"));
            done();
        })
        .join()
        .unwrap();
        assert_ne!(rx.recv().unwrap(), thread::current().id());
    }
}

#[cfg(all(test, target_os = "linux"))]
mod portal_tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::{self, Sender};
    use zbus::blocking::Connection;
    use zbus::blocking::connection::Builder;
    use zbus::zvariant::{Fd, Value};

    struct FakePortal(Sender<bool>);

    #[zbus::interface(name = "org.freedesktop.portal.OpenURI")]
    impl FakePortal {
        fn open_file(&self, _parent: &str, _file: Fd<'_>, options: HashMap<String, Value<'_>>) {
            let _ = self.0.send(options.get("ask") == Some(&Value::from(true)));
        }
    }

    /// A client and a portal joined by a private socket pair; no bus is involved.
    fn private_portal(asked: Sender<bool>) -> (Connection, Connection) {
        let (client, server) = UnixStream::pair().unwrap();
        let serving = thread::spawn(move || {
            Builder::async_io_unix_stream(server)
                .server(zbus::Guid::generate())?
                .p2p()
                .serve_at("/org/freedesktop/portal/desktop", FakePortal(asked))?
                .build()
        });
        let client = Builder::async_io_unix_stream(client).p2p().build().unwrap();
        (client, serving.join().unwrap().unwrap())
    }

    fn unavailable_after(path: &Path, bus: impl FnOnce() -> zbus::Result<Connection>) -> bool {
        let called = Cell::new(false);
        choose_through(path, || called.set(true), bus);
        called.get()
    }

    #[test]
    fn the_portal_is_asked_to_show_its_chooser() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let (tx, rx) = mpsc::channel();
        let (client, _portal) = private_portal(tx);
        assert!(!unavailable_after(file.path(), || Ok(client)));
        assert_eq!(rx.try_recv(), Ok(true));
    }

    #[test]
    fn without_a_bus_or_a_readable_file_the_chooser_is_reported_unavailable() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let no_bus = || Err(zbus::Error::Unsupported);
        assert!(unavailable_after(file.path(), no_bus));
        assert!(unavailable_after(&file.path().join("missing"), no_bus));
    }
}
