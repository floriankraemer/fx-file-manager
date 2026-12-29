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
    installed(candidates())
}

fn installed(candidates: Vec<Browser>) -> Option<Browser> {
    candidates.into_iter().find(|b| b.path.is_file())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }

    fn browser(family: Family) -> Browser {
        Browser {
            path: PathBuf::from("browser"),
            family,
        }
    }

    fn arguments(family: Family) -> Vec<String> {
        browser(family)
            .arguments(Path::new("work"), "file:///page.html")
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn has(arguments: &[String], wanted: &str) -> bool {
        arguments.iter().any(|a| a == wanted)
    }

    #[test]
    fn the_preferred_installed_browser_wins() {
        let (first, second) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        touch(&first.path().join("firefox"));
        touch(&second.path().join("chromium"));
        let path = env::join_paths([first.path(), second.path()]).unwrap();
        let found = installed(linux_candidates(&path)).unwrap();
        assert_eq!(found.path, second.path().join("chromium"));
        assert_eq!(found.family, Family::Chromium);
    }

    #[test]
    fn nothing_installed_finds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(installed(linux_candidates(dir.path().as_os_str())), None);
    }

    #[test]
    fn relative_path_entries_are_ignored() {
        let path = env::join_paths(["", ".", "bin"]).unwrap();
        assert!(linux_candidates(&path).is_empty());
    }

    #[test]
    fn windows_prefers_edge_then_chrome_then_firefox() {
        let dir = tempfile::tempdir().unwrap();
        let var = |name: &str| (name == "ProgramFiles").then(|| dir.path().into());
        let firefox = dir.path().join("Mozilla Firefox/firefox.exe");
        let chrome = dir.path().join("Google/Chrome/Application/chrome.exe");
        let edge = dir.path().join("Microsoft/Edge/Application/msedge.exe");
        for expected in [firefox, chrome, edge] {
            touch(&expected);
            assert_eq!(installed(windows_candidates(&var)).unwrap().path, expected);
        }
    }

    #[test]
    fn macos_looks_inside_the_application_bundles() {
        let dir = tempfile::tempdir().unwrap();
        let firefox = dir.path().join("Firefox.app/Contents/MacOS/firefox");
        touch(&firefox);
        let found = installed(macos_candidates(&[dir.path().into()])).unwrap();
        assert_eq!((found.path, found.family), (firefox, Family::Firefox));
    }

    #[test]
    fn chromium_runs_headless_offline_with_its_own_profile() {
        let args = arguments(Family::Chromium);
        assert!(has(&args, "--headless"));
        assert!(has(&args, "--host-resolver-rules=MAP * ~NOTFOUND"));
        assert!(has(&args, "--window-size=1024,3000"));
        let profile = Path::new("work").join("profile");
        assert!(has(
            &args,
            &format!("--user-data-dir={}", profile.display())
        ));
        assert_eq!(args.last().unwrap(), "file:///page.html");
    }

    #[test]
    fn firefox_runs_headless_apart_from_the_running_one() {
        let args = arguments(Family::Firefox);
        for wanted in ["--headless", "--no-remote", "--profile", "--screenshot"] {
            assert!(has(&args, wanted), "{wanted} missing");
        }
        assert_eq!(args.last().unwrap(), "file:///page.html");
    }

    #[test]
    fn only_firefox_needs_a_prefs_file() {
        for (family, expected) in [(Family::Firefox, true), (Family::Chromium, false)] {
            let dir = tempfile::tempdir().unwrap();
            browser(family).prepare_profile(dir.path()).unwrap();
            let prefs = fs::read_to_string(dir.path().join("profile/user.js"));
            assert_eq!(prefs.is_ok_and(|p| p == FIREFOX_PREFS), expected);
        }
    }

    #[test]
    fn snap_browsers_use_their_shared_folder_when_it_exists() {
        let home = tempfile::tempdir().unwrap();
        let chromium = Path::new("/usr/bin/chromium-browser");
        assert_eq!(snap_dir(chromium, home.path()), None);
        let shared = home.path().join("snap/chromium/common");
        fs::create_dir_all(&shared).unwrap();
        assert_eq!(snap_dir(chromium, home.path()), Some(shared));
        assert_eq!(
            snap_dir(Path::new("/usr/bin/google-chrome"), home.path()),
            None
        );
    }
}
