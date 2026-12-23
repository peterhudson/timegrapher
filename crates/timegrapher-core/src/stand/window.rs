//! Whether the app's window can hear Esc, for a stand part way through a
//! move (#3536).
//!
//! An Esc heard ([`Window::esc_heard`]) takes a moving servo's torque off
//! at once, though the app may be busy for seconds before the E-STOP runs;
//! the move ends once it has ([`Window::esc_taken`]), so nothing takes it
//! for a failed turn.
//!
//! The desktop gives a window its keys only between its frames, so an Esc
//! pressed while one is built, or waits for the app, isn't heard yet. A
//! servo under way holds where it is, its torque on, once the window has
//! been [`UNANSWERED`] long in a frame, and then goes on.
//!
//! What is counted is the app's own part of a frame: from the input
//! coming in to the end of the app's drawing. The painting after it isn't,
//! as a hidden window can wait there for as long as it is hidden.
//!
//! A window no frame is asked of (hidden, or the screen locked) isn't
//! being waited for: nothing holds. Nor does the command line, which has
//! no window.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// How long the window may take over one frame before a moving stand holds.
/// Above the slowest ordinary redraw known, 0.4 s for a long take on a
/// Raspberry Pi, or turns would stop and start at every one.
pub const UNANSWERED: Duration = Duration::from_millis(750);

/// The longest the app waits, as it quits, for a stand on its way to stop
/// and its torque to go off (#3587): past this it closes all the same.
pub const QUIT_WAIT: Duration = Duration::from_secs(3);

/// Whether the window is in a frame, and whether an Esc waits in it.
#[derive(Debug, Default)]
pub struct Window {
    /// When the frame under way began, in ms since [`now_ms`]'s start and
    /// one more; 0 between frames.
    since: AtomicU64,
    /// An Esc was heard, and the E-STOP hasn't run yet.
    esc: AtomicBool,
    /// How long a servo has held in the frame under way, in ms, for the log.
    held: AtomicU64,
}

/// The app's window.
pub fn window() -> &'static Window {
    static THE: OnceLock<Window> = OnceLock::new();
    THE.get_or_init(Window::default)
}

fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

impl Window {
    /// A frame begins, or goes on: the window hears no key until
    /// [`Self::frame_ends`].
    pub fn frame_begins(&self) {
        // It fails where the frame began before: it goes on from then.
        let _ = (self.since).compare_exchange(0, now_ms() + 1, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// The window can hear keys again.
    pub fn frame_ends(&self) {
        self.since.store(0, Ordering::SeqCst);
    }

    /// An Esc was heard: whatever moves stops, its torque off, and nothing
    /// starts until [`Self::esc_taken`].
    pub fn esc_heard(&self) {
        self.esc.store(true, Ordering::SeqCst);
    }

    /// The E-STOP for the Esc heard has run.
    pub fn esc_taken(&self) {
        self.esc.store(false, Ordering::SeqCst);
    }

    /// A servo has held for `d` so far.
    pub(crate) fn note_held(&self, d: Duration) {
        let ms = u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
        self.held.fetch_max(ms, Ordering::SeqCst);
    }

    /// How long a servo held since this was last asked, for the log.
    pub fn take_held(&self) -> Option<Duration> {
        let ms = self.held.swap(0, Ordering::SeqCst);
        (ms > 0).then(|| Duration::from_millis(ms))
    }

    /// Whether an Esc heard still waits for the E-STOP.
    pub fn esc_waits(&self) -> bool {
        self.esc.load(Ordering::SeqCst)
    }

    /// Whether a servo under way holds where it is, the window
    /// [`UNANSWERED`] long in one frame.
    pub fn unanswered(&self) -> bool {
        let since = self.since.load(Ordering::SeqCst);
        since != 0 && Duration::from_millis((now_ms() + 1).saturating_sub(since)) >= UNANSWERED
    }
}
