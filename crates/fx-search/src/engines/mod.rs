//! Every compiled-in engine, one module each.

pub mod everything;
#[cfg(unix)]
pub mod plocate;
#[cfg(unix)]
pub mod spotlight;
#[cfg(any(unix, windows))]
mod subprocess;
pub mod walk;
pub mod windows_search;

use crate::engine::SearchEngine;

/// The external engines of this OS, best first; the registry appends the walk.
pub fn platform_engines() -> Vec<Box<dyn SearchEngine>> {
    platform()
}

#[cfg(windows)]
fn platform() -> Vec<Box<dyn SearchEngine>> {
    vec![
        Box::new(everything::EverythingEngine),
        Box::new(windows_search::WindowsSearchEngine),
    ]
}

#[cfg(target_os = "macos")]
fn platform() -> Vec<Box<dyn SearchEngine>> {
    vec![Box::new(spotlight::SpotlightEngine)]
}

#[cfg(target_os = "linux")]
fn platform() -> Vec<Box<dyn SearchEngine>> {
    vec![Box::new(plocate::PlocateEngine::new())]
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn platform() -> Vec<Box<dyn SearchEngine>> {
    Vec::new()
}
