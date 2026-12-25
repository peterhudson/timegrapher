//! The computer's sound inputs, listed and opened through core's capture.
//!
//! The app's own tests never reach the computer's sound system. Listing
//! or opening an input asks ALSA on Linux, which loads its plugins, talks
//! to PipeWire, PulseAudio or JACK where they are installed, and opens the
//! cards themselves; a test can't say how any of them answers. On a CI
//! runner that is also a desktop, #2683's test, 7 s as a rule, ran for 35
//! minutes there until the job was cancelled. In tests the inputs are a
//! computer's with none: the list is empty, and opening one fails with
//! core's own error for that.

#[cfg(not(test))]
pub(in crate::app) use timegrapher_core::capture::{card_id, kept_id, list, open_input, usb_port};

use crate::away::Away;
use timegrapher_core::capture::Capture;
#[cfg(test)]
use timegrapher_core::capture::{self, InputDevice};

#[cfg(test)]
thread_local! {
    /// The inputs a test has plugged in.
    pub(in crate::app) static PLUGGED_IN: std::cell::RefCell<Vec<InputDevice>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// What was asked to open last.
    pub(in crate::app) static ASKED: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    /// Where a test has them plugged in: each its id and what core's
    /// `kept_id` makes of it.
    pub(in crate::app) static PORTS: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Where the input `id` is plugged in, by [`PORTS`].
#[cfg(test)]
pub(in crate::app) fn kept_id(id: &str) -> String {
    let port = PORTS.with_borrow(|p| p.iter().find(|(i, _)| i == id).map(|(_, k)| k.clone()));
    port.unwrap_or_else(|| id.to_string())
}

/// The USB port the input `id` is in, by [`PORTS`].
#[cfg(test)]
pub(in crate::app) fn usb_port(id: &str) -> Option<String> {
    Some(kept_id(id)).filter(|port| capture::kept_by_port(port))
}

/// The input plugged in at `kept`, by [`PORTS`].
#[cfg(test)]
pub(in crate::app) fn card_id(kept: &str) -> Option<String> {
    PORTS.with_borrow(|p| p.iter().find(|(_, k)| k == kept).map(|(i, _)| i.clone()))
}

/// The inputs [`PLUGGED_IN`]: none, unless a test says.
#[cfg(test)]
pub(in crate::app) fn list() -> Result<Vec<InputDevice>, String> {
    Ok(PLUGGED_IN.with_borrow(Clone::clone))
}

/// Nothing to open: core's error for `query` where there is no input.
#[cfg(test)]
pub(in crate::app) fn open_input(
    query: Option<&str>,
    _rate: Option<u32>,
) -> Result<Capture, String> {
    ASKED.set(query.map(str::to_string));
    Err(capture::no_input_error(query))
}

/// Open the input `query` at `rate` (as [`open_input`]) on a thread of
/// its own, so the window draws on while the sound system answers
/// (#2698). In tests it has answered already, as there.
pub(in crate::app) fn open_away(query: Option<String>, rate: Option<u32>) -> OpenAway {
    #[cfg(not(test))]
    return Away::run("open input", move || open_input(query.as_deref(), rate));
    #[cfg(test)]
    Away::answered(open_input(query.as_deref(), rate))
}

/// An input being opened: the input, or why it didn't open.
pub(in crate::app) type OpenAway = Away<Result<Capture, String>>;

#[cfg(test)]
mod tests {
    use crate::app::TimegrapherApp;

    /// Listen tried with an input named, and with none named, and the
    /// inputs listed: each as on a computer with no input, and on Linux
    /// without ALSA loading a plugin, which opening an input through the
    /// computer's sound system does wherever one is installed (#2683).
    #[test]
    fn a_test_never_reaches_the_sound_system() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        for device in [Some("no such input"), None] {
            app.bench.recording.devices_listed = true;
            app.bench.recording.device = device.map(str::to_string);
            app.message = None;
            app.start_microphone();
            assert!(!app.running(), "{device:?}");
            assert!(
                app.message.as_ref().is_some_and(|m| m.1),
                "{device:?}: {:?}",
                app.message
            );
        }
        app.rescan();
        assert!(app.bench.recording.devices.is_empty());
        #[cfg(target_os = "linux")]
        {
            let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
            assert!(!maps.contains("libasound_module_"), "an ALSA plugin loaded");
        }
    }
}
