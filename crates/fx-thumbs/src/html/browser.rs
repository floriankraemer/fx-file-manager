//! Finding an installed browser and telling it to take a screenshot. No process is started to look.

use super::{HEIGHT, WIDTH};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::{env, fs, io};
use tempfile::TempDir;

pub(super) const SCREENSHOT: &str = "page.png";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    Chromium,
    Firefox,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Browser {
    pub path: PathBuf,
    pub family: Family,
}

/// A second line of defence behind the content security policy, e.g. against DNS prefetch and preconnect:
/// every connection goes to a closed port. Disabling JavaScript here would make the screenshot hang.
const FIREFOX_PREFS: &str = r#"user_pref("network.proxy.type", 1);
user_pref("network.proxy.http", "127.0.0.1");
user_pref("network.proxy.http_port", 1);
user_pref("network.proxy.ssl", "127.0.0.1");
user_pref("network.proxy.ssl_port", 1);
user_pref("network.proxy.allow_hijacking_localhost", true);
user_pref("network.proxy.no_proxies_on", "");
"#;

pub(super) fn find() -> Option<Browser> {
    candidates().into_iter().find(|b| b.path.is_file())
}

/// Where a browser may be on this system, the preferred first.
fn candidates() -> Vec<Browser> {
    let home = env::home_dir().unwrap_or_default();
    if cfg!(target_os = "linux") {
        linux_candidates(&env::var_os("PATH").unwrap_or_default())
    } else if cfg!(windows) {
        windows_candidates(&|name| env::var_os(name))
    } else if cfg!(target_os = "macos") {
        macos_candidates(&[PathBuf::from("/Applications"), home.join("Applications")])
    } else {
        Vec::new()
    }
}

fn at(dirs: &[PathBuf], relative: &str, family: Family) -> impl Iterator<Item = Browser> {
    dirs.iter()
        .filter(|dir| dir.is_absolute())
        .map(move |dir| Browser {
            path: relative
                .split('/')
                .fold(dir.clone(), |p, part| p.join(part)),
            family,
        })
}

fn linux_candidates(path: &OsStr) -> Vec<Browser> {
    use Family::{Chromium, Firefox};
    let dirs: Vec<PathBuf> = env::split_paths(path).collect();
    [
        ("google-chrome-stable", Chromium),
        ("google-chrome", Chromium),
        ("chromium", Chromium),
        ("chromium-browser", Chromium),
        ("microsoft-edge-stable", Chromium),
        ("microsoft-edge", Chromium),
        ("brave-browser", Chromium),
        ("firefox", Firefox),
        ("firefox-esr", Firefox),
    ]
    .into_iter()
    .flat_map(|(name, family)| at(&dirs, name, family))
    .collect()
}

fn windows_candidates(var: &dyn Fn(&str) -> Option<OsString>) -> Vec<Browser> {
    let dirs = |names: &[&str]| -> Vec<PathBuf> {
        names
            .iter()
            .filter_map(|n| var(n))
            .map(PathBuf::from)
            .collect()
    };
    let programs = dirs(&["ProgramFiles(x86)", "ProgramFiles"]);
    let chrome = dirs(&["ProgramFiles(x86)", "ProgramFiles", "LocalAppData"]);
    at(
        &programs,
        "Microsoft/Edge/Application/msedge.exe",
        Family::Chromium,
    )
    .chain(at(
        &chrome,
        "Google/Chrome/Application/chrome.exe",
        Family::Chromium,
    ))
    .chain(at(
        &programs,
        "Mozilla Firefox/firefox.exe",
        Family::Firefox,
    ))
    .collect()
}

fn macos_candidates(dirs: &[PathBuf]) -> Vec<Browser> {
    use Family::{Chromium, Firefox};
    [
        ("Google Chrome.app/Contents/MacOS/Google Chrome", Chromium),
        ("Microsoft Edge.app/Contents/MacOS/Microsoft Edge", Chromium),
        ("Chromium.app/Contents/MacOS/Chromium", Chromium),
        ("Brave Browser.app/Contents/MacOS/Brave Browser", Chromium),
        ("Firefox.app/Contents/MacOS/firefox", Firefox),
    ]
    .into_iter()
    .flat_map(|(app, family)| at(dirs, app, family))
    .collect()
}

/// Snap-packaged browsers have a private `/tmp`; this folder is shared with them.
fn snap_dir(browser: &Path, home: &Path) -> Option<PathBuf> {
    let snap = match browser.file_name()?.to_str()? {
        "chromium" | "chromium-browser" => "chromium",
        "firefox" | "firefox-esr" => "firefox",
        _ => return None,
    };
    Some(home.join("snap").join(snap).join("common")).filter(|dir| dir.is_dir())
}

impl Browser {
    /// A fresh directory the browser can read and write, removed when dropped.
    pub(super) fn scratch_dir(&self) -> io::Result<TempDir> {
        let snap = env::home_dir()
            .filter(|_| cfg!(target_os = "linux"))
            .and_then(|home| snap_dir(&self.path, &home));
        let root = snap.unwrap_or_else(env::temp_dir);
        tempfile::Builder::new().prefix("fx-html-").tempdir_in(root)
    }

    /// A profile of its own keeps the user's running browser and settings out of it.
    pub(super) fn prepare_profile(&self, dir: &Path) -> io::Result<()> {
        let profile = dir.join("profile");
        fs::create_dir(&profile)?;
        match self.family {
            Family::Chromium => Ok(()),
            Family::Firefox => fs::write(profile.join("user.js"), FIREFOX_PREFS),
        }
    }

    /// The command line for a screenshot of `url` into [`SCREENSHOT`] in `dir`.
    pub(super) fn arguments(&self, dir: &Path, url: &str) -> Vec<OsString> {
        let joined = |flag: &str, value: PathBuf| {
            let mut argument = OsString::from(flag);
            argument.push(value);
            argument
        };
        let size = format!("--window-size={WIDTH},{HEIGHT}").into();
        let profile = dir.join("profile");
        let screenshot = dir.join(SCREENSHOT);
        match self.family {
            Family::Chromium => vec![
                "--headless".into(),
                "--no-first-run".into(),
                "--no-default-browser-check".into(),
                "--disable-extensions".into(),
                "--disable-background-networking".into(),
                "--hide-scrollbars".into(),
                size,
                "--host-resolver-rules=MAP * ~NOTFOUND".into(),
                joined("--user-data-dir=", profile),
                joined("--screenshot=", screenshot),
                url.into(),
            ],
            Family::Firefox => vec![
                "--headless".into(),
                "--no-remote".into(),
                "--profile".into(),
                profile.into(),
                size,
                "--screenshot".into(),
                screenshot.into(),
                url.into(),
            ],
        }
    }
}
