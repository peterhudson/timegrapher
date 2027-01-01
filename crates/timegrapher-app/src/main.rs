// No console window behind the app on Windows; messages go to the app log.
#![cfg_attr(windows, windows_subsystem = "windows")]

//! Desktop timegrapher: the live trace with rate, amplitude and beat error
//! from a microphone or a recording.
//!
//! All analysis is in `timegrapher-core`; this crate draws it.
//! `timegrapher-app --devices` lists the sound input devices as JSON
//! without a window. On Windows the app opens without a console window, so
//! that prints only when its output is redirected or piped. The
//! `timegrapher` CLI is the command-line tool.

mod after_save;
mod app;
mod applog;
mod awake;
mod away;
mod calibre_ui;
mod desktop;
mod export;
mod fact_box;
mod fields;
mod guide;
mod guided;
mod help;
mod hour_steps;
mod icons;
mod isochronism;
mod marks;
mod name_fonts;
mod paper_region;
mod photos;
mod pick;
mod position_lanes;
mod profiles;
mod pump;
mod report;
mod reserve;
mod scope;
mod session;
mod settings;
mod settings_file;
mod settings_together;
mod settings_window;
mod size_wait;
mod soak;
mod span;
mod sparkline;
mod steady;
mod strength;
mod strip;
mod take_note;
mod take_readings;
mod take_wind;
#[cfg(test)]
mod test_settings;
mod text_size;
mod tfmap;
mod theme;
mod update;
mod watches;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
Usage:
  timegrapher-app [FILE]            open the window with FILE analysed all at once
                                    (a recording, or a folder of segments as one)
  timegrapher-app --devices         list sound input devices as JSON";

struct Args {
    file: Option<PathBuf>,
    devices: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        file: None,
        devices: false,
    };
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--devices" => a.devices = true,
            // Analysing all at once is all the app does; the old flag still works.
            "--analyse" | "--analyze" => {}
            "-h" | "--help" => return Err(String::new()),
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s => a.file = Some(PathBuf::from(s)),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("{e}");
            }
            eprintln!("{USAGE}");
            return if e.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            };
        }
    };
    if args.devices {
        return match timegrapher_core::capture::list_formats() {
            Ok(d) => {
                println!("{}", serde_json::to_string_pretty(&d).expect("json"));
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }
    // Linux (glibc) gives each new thread a memory pool of its own, up to
    // eight for every core, and a pool keeps what its thread has let go:
    // finding a watch's beat on every core left 2 GB held on 20 of them
    // (#3722). Four are enough that the window and listening seldom wait
    // for one. Set before any thread starts.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: a plain setting of the C library's allocator.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 4);
    }
    // The log and crash records live beside the settings.
    // The settings folder `timegrapher report` collects logs from.
    applog::init(timegrapher_core::clockstore::config_dir());
    // The beats of each take opened are kept in the system's cache folder,
    // so it opens again in seconds (#726), except with
    // TIMEGRAPHER_NO_BEAT_CACHE set.
    timegrapher_core::beat_cache::set_dir(timegrapher_core::beat_cache::default_dir());
    let file = args.file.clone();
    // OpenGL first; where the graphics can't do OpenGL 2.0 (a virtual
    // machine or remote desktop without 3D, an old driver), wgpu, which on
    // Windows can draw with Direct3D 12's software renderer.
    let gl = match open_window(eframe::Renderer::Glow, file.clone()) {
        Closed::Quit => return ExitCode::SUCCESS,
        Closed::Broke(e) => return window_broke(&e),
        Closed::NeverDrew(e) => e,
    };
    applog::warn(&format!(
        "OpenGL didn't open the window ({gl}); trying wgpu"
    ));
    match open_window(eframe::Renderer::Wgpu, file) {
        Closed::Quit => ExitCode::SUCCESS,
        Closed::Broke(e) => window_broke(&e),
        Closed::NeverDrew(wgpu) => {
            window_failed(&format!("With OpenGL: {gl}\nWith wgpu: {wgpu}"));
            ExitCode::FAILURE
        }
    }
}

/// Set once the app has built a frame, so a window that closes before
/// showing anything counts as a failure, not a quit.
static FRAME_BUILT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Called each frame by the app.
pub fn frame_built() {
    if !FRAME_BUILT.swap(true, std::sync::atomic::Ordering::Relaxed) {
        applog::info("The window drew its first frame");
    }
}

/// How the window's run ended.
enum Closed {
    /// Quit after drawing.
    Quit,
    /// Couldn't open, or closed before drawing anything: worth another
    /// renderer.
    NeverDrew(String),
    /// Drew, then ended with an error.
    Broke(String),
}

/// The window's name to the desktop, and of the folder eframe keeps its
/// file in.
const APP_ID: &str = "timegrapher";

/// What the first try at a window found of the settings, for the second:
/// by then the file it couldn't read is moved aside.
static SETTINGS_SAID: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Run the window with `renderer` until it closes.
fn open_window(renderer: eframe::Renderer, file: Option<PathBuf>) -> Closed {
    // On a Mac the menus go in the menu bar at the top of the screen.
    #[cfg(target_os = "macos")]
    app::mac_menu::want();
    let options = eframe::NativeOptions {
        renderer,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Open Timegrapher")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size(text_size::LEAST)
            .with_icon(icon())
            // The name a Wayland desktop finds the app's menu entry and
            // icon by (see `desktop`).
            .with_app_id(APP_ID),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Timegrapher",
        options,
        Box::new(move |cc| {
            applog::info(&format!("Drawing with {}", graphics(cc)));
            theme::install(&cc.egui_ctx);
            text_size::set_least_window(&cc.egui_ctx);
            let eframes = eframe::storage_dir(APP_ID).map(|d| d.join("app.ron"));
            let mut kept =
                settings_file::open(cc.storage, settings_file::path(), eframes.as_deref());
            if let Ok(mut said) = SETTINGS_SAID.lock() {
                kept.said = kept.said.or_else(|| said.take());
                said.clone_from(&kept.said);
            }
            if let Some(s) = &kept.settings {
                cc.egui_ctx.set_theme(s.theme);
            }
            let app = app::TimegrapherApp::opened(file, kept);
            app.start_sensor(&cc.egui_ctx);
            Ok(Box::new(pump::Shell::new(app)))
        }),
    );
    let built = FRAME_BUILT.load(std::sync::atomic::Ordering::Relaxed);
    match result {
        Err(e) if !built => Closed::NeverDrew(e.to_string()),
        Err(e) => Closed::Broke(e.to_string()),
        Ok(()) if !built => Closed::NeverDrew("the window closed before drawing anything".into()),
        Ok(()) => {
            applog::info("The window closed");
            Closed::Quit
        }
    }
}

/// What the window draws with, for the log: the OpenGL version and
/// renderer, or the wgpu adapter.
fn graphics(cc: &eframe::CreationContext) -> String {
    if let Some(gl) = &cc.gl {
        use eframe::glow::HasContext;
        // SAFETY: the context is current while the app is created.
        let (version, renderer) = unsafe {
            (
                gl.get_parameter_string(eframe::glow::VERSION),
                gl.get_parameter_string(eframe::glow::RENDERER),
            )
        };
        return format!("OpenGL {version} on {renderer}");
    }
    if let Some(w) = &cc.wgpu_render_state {
        let i = w.adapter.get_info();
        return format!("wgpu {:?} on {} ({:?})", i.backend, i.name, i.device_type);
    }
    "an unknown renderer".into()
}

/// The window couldn't open with either renderer.
fn window_failed(reason: &str) {
    applog::error(&format!("The window couldn't open: {reason}"));
    tell(
        reason,
        &format!(
            "Open Timegrapher couldn't open its window.\n\n{reason}\n\nThe window needs the \
             computer's graphics to draw with OpenGL 2.0 or newer, or with Direct3D 12, \
             Metal or Vulkan. A virtual machine or remote desktop without 3D graphics, or \
             a missing graphics driver, may offer neither. The command line tool, \
             timegrapher, works without a window."
        ),
    );
}

/// The window drew, then ended with an error.
fn window_broke(reason: &str) -> ExitCode {
    applog::error(&format!("The window closed with an error: {reason}"));
    tell(
        reason,
        &format!("Open Timegrapher's window closed with an error.\n\n{reason}"),
    );
    ExitCode::FAILURE
}

/// Say why the app is ending. A Windows app has nowhere to print, so the
/// reason is also in the log and, on Windows and macOS, a message box.
fn tell(reason: &str, text: &str) {
    eprintln!("{reason}");
    let log = applog::dir()
        .map(|d| d.join("logs").join("timegrapher.log"))
        .map(|p| format!("\n\nThis is also written in the log, {}.", p.display()))
        .unwrap_or_default();
    let text = format!("{text}{log}");
    #[cfg(any(windows, target_os = "macos"))]
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Open Timegrapher")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = text;
}

/// The app's icon: the brand's own file, which the release packages use too.
const ICON: &[u8] = include_bytes!("../../../brand/logo/png/app-icon-512.png");

/// The window's icon.
fn icon() -> eframe::egui::IconData {
    eframe::icon_data::from_png_bytes(ICON).unwrap_or_default()
}
