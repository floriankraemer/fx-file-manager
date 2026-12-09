//! fx-gui: egui presentation layer over `fx-app`. Renders state and forwards input; holds no logic.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod action;
mod app;
mod clipboard;
mod command;
#[cfg(test)]
mod test_support;
mod theme;
mod views;

use std::path::PathBuf;

fn main() -> eframe::Result {
    prefer_x11();
    log_startup(fx_app::logging::init());
    let launch = parse_launch();
    let settings = fx_app::Settings::load();
    let primary = match single_instance(&launch, &settings) {
        Instance::Exit => return Ok(()),
        Instance::Primary(primary) => Some(primary),
        Instance::None => None,
    };
    let start = launch.folder;
    let fallback = fx_app::start_dir(None, &settings);
    let state = fx_app::State::load();
    let size = state
        .root_window_size()
        .map_or(app::DEFAULT_WINDOW_SIZE, |[w, h]| [w as f32, h as f32]);
    std::thread::spawn(fx_app::sweep_open_temp_dirs);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_title("fx")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png"))
                    .expect("embedded app icon is a valid PNG"),
            ),
        // Otherwise Ctrl+C/X/V never reach the keymap; see `clipboard::TextShortcuts`.
        clipboard_shortcuts: false,
        ..Default::default()
    };
    eframe::run_native(
        "fx",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::App::new(
                cc, start, fallback, settings, state, primary,
            )))
        }),
    )
}

/// Unknown options end the launch: a typo must not silently open the wrong place.
fn parse_launch() -> fx_app::Launch {
    fx_app::Launch::parse(std::env::args_os().skip(1)).unwrap_or_else(|e| {
        log::error!("{e}");
        eprintln!(
            "fx-gui: {e}\nusage: fx-gui [--single-instance | --multi-instance] [--] [FOLDER]"
        );
        std::process::exit(2)
    })
}

enum Instance {
    /// Another process took over this launch.
    Exit,
    Primary(fx_app::Primary),
    /// Single-instance mode is off or unavailable.
    None,
}

fn single_instance(launch: &fx_app::Launch, settings: &fx_app::Settings) -> Instance {
    if !launch.single_instance_enabled(settings.single_instance) {
        return Instance::None;
    }
    // A relative folder means something else in the process that receives it.
    let folder = launch
        .folder
        .as_deref()
        .map(|f| std::path::absolute(f).unwrap_or(f.to_path_buf()));
    match fx_app::start_instance(folder.as_deref()) {
        fx_app::InstanceRole::Primary(primary) => Instance::Primary(primary),
        fx_app::InstanceRole::Forwarded => Instance::Exit,
        fx_app::InstanceRole::Standalone => Instance::None,
    }
}

fn log_startup(log_file: Option<PathBuf>) {
    log::info!(
        "fx {} ({}, built {}) on {} {}, log file {}",
        env!("CARGO_PKG_VERSION"),
        env!("FX_GIT_HASH"),
        env!("FX_BUILD_DATE"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        log_file
            .as_deref()
            .map_or("unavailable".into(), |p| p.display().to_string()),
    );
}

/// Dragging files out of fx to other programs is implemented for X11 only, so Linux sessions that
/// offer both Wayland and X11 run fx through X11.
#[cfg(all(unix, not(target_os = "macos")))]
fn prefer_x11() {
    if std::env::var_os("DISPLAY").is_some() {
        // SAFETY: runs first in `main`, before any other thread exists.
        unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn prefer_x11() {}
