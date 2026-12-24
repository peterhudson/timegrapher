//! Listening that carries on while the window isn't drawing.
//!
//! The desktop stops asking a hidden window to draw: a locked screen or a
//! covered window under Wayland, a minimised window on Windows, an app the
//! system has put to sleep on macOS. The window's frames are what save and
//! read the sound, so with no frames the sound piled up in memory, unsaved,
//! and the next frame froze the window while it caught up. A thread of its
//! own now does that work every few tenths of a second, whether the window
//! is drawing or not; the frames share the same app and read the sound
//! too while they draw. A file dialog waits until the frame has let the
//! app go ([`crate::pick`]), and a save copies the take on a thread of its
//! own, so neither holds this thread up. It moves each station's test and test
//! plan on too, whichever tab shows. It also holds the computer awake
//! while listening or running a plan, when Keep Awake is on.

use crate::app::TimegrapherApp;
use crate::applog;
use crate::awake::Awake;
use eframe::egui;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use timegrapher_core::stand::window::{self, Window};

/// How often the thread takes the sound that has come in.
const EVERY: Duration = Duration::from_millis(200);
/// How often the log notes that listening is still going.
const LOG_EVERY: Duration = Duration::from_secs(600);

/// The app, shared between the window's frames and the listening thread.
pub struct Shell {
    app: Arc<Mutex<TimegrapherApp>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// What a moving stand asks whether the window can hear Esc.
    window: &'static Window,
    /// Dropped last, after the app: on a Mac at quit, ends the process
    /// before eframe drops the window (#1071).
    _end: EndAfterApp,
}

/// See [`Shell`]'s last field.
struct EndAfterApp;

impl Drop for EndAfterApp {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        crate::app::mac_menu::end_process();
    }
}

impl Shell {
    pub fn new(app: TimegrapherApp) -> Self {
        let app = Arc::new(Mutex::new(app));
        let stop = Arc::new(AtomicBool::new(false));
        let spawned = {
            let (app, stop) = (app.clone(), stop.clone());
            std::thread::Builder::new()
                .name("listening".into())
                .spawn(move || {
                    // A crash in a bench's turn is caught there
                    // ([`TimegrapherApp::pump_bench`]); one outside it ends
                    // the thread, and the window takes the sound (#3755).
                    if catch_unwind(AssertUnwindSafe(|| run(&app, &stop))).is_err() {
                        lock(&app).pump_ended();
                    }
                })
        };
        let thread = match spawned {
            Ok(t) => Some(t),
            Err(e) => {
                applog::warn(&format!("the listening thread didn't start: {e}"));
                lock(&app).pump_fault = Some(format!("didn't start: {e}"));
                None
            }
        };
        Shell {
            app,
            stop,
            thread,
            // A test's own: its Esc holds no other test's stand.
            #[cfg(test)]
            window: Box::leak(Box::default()),
            #[cfg(not(test))]
            window: window::window(),
            _end: EndAfterApp,
        }
    }

    pub(crate) fn app(&self) -> MutexGuard<'_, TimegrapherApp> {
        lock(&self.app)
    }

    /// Build the frame with `build`, and gives how long it waited for the
    /// app. The window is busy until it ends, and an Esc heard for it is
    /// taken: its E-STOP ran in it.
    fn in_frame(&self, build: impl FnOnce(&mut TimegrapherApp)) -> Duration {
        self.window.frame_begins();
        let asked = Instant::now();
        let mut app = self.app();
        let waited = asked.elapsed();
        build(&mut app);
        drop(app);
        self.window.esc_taken();
        self.window.frame_ends();
        waited
    }

    fn finish(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.finish();
    }
}

std::thread_local! {
    /// The parts of the frame being built and their times, for the log.
    static PARTS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Run `f`, the part `name` of the frame being built, noting its time for
/// the frame log.
pub(crate) fn timed<R>(name: &str, f: impl FnOnce() -> R) -> R {
    let since = Instant::now();
    let r = f();
    part(name, since);
    r
}

/// Note the part `name` of the frame being built, begun at `since`, for
/// the frame log; nothing when it is off.
pub(crate) fn part(name: &str, since: Instant) {
    if frame_log() {
        let took = since.elapsed();
        PARTS.with(|p| p.borrow_mut().push(format!("{name} {took:?}")));
    }
}

/// Whether every frame's time goes in the log: with
/// `TIMEGRAPHER_FRAME_LOG` set, to see where a slow window spends it.
fn frame_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TIMEGRAPHER_FRAME_LOG").is_some())
}

/// Whether a thread waits for the app in [`lock`].
static WANTED: AtomicBool = AtomicBool::new(false);

/// The app, even if a panic on the other thread left the lock poisoned:
/// the window should still show what was kept and let it be saved.
pub(crate) fn lock(app: &Mutex<TimegrapherApp>) -> MutexGuard<'_, TimegrapherApp> {
    lock_saying(app, &WANTED)
}

/// `app`, with `wanted` set while this thread waits for it.
fn lock_saying<'a, T>(app: &'a Mutex<T>, wanted: &AtomicBool) -> MutexGuard<'a, T> {
    wanted.store(true, Ordering::SeqCst);
    let a = app.lock().unwrap_or_else(|e| e.into_inner());
    wanted.store(false, Ordering::SeqCst);
    a
}

/// The listening thread's hold on the app, shared fairly with the window.
/// With a backlog the thread wants the app again as soon as it lets it go,
/// and the lock is not a queue: left to it, the window waited many turns,
/// seconds at a time, and a listening that always gave way fell behind for
/// good beside a slow window. So the listening keeps the app over as many
/// turns as fit in the time the window last held it up, and lets it go
/// after each when it was not held up.
struct Turns<'a, T> {
    app: &'a Mutex<T>,
    wanted: &'a AtomicBool,
    held: Option<MutexGuard<'a, T>>,
    /// Until when the app is kept.
    until: Instant,
}

impl<'a, T> Turns<'a, T> {
    fn new(app: &'a Mutex<T>, wanted: &'a AtomicBool) -> Self {
        Turns {
            app,
            wanted,
            held: None,
            until: Instant::now(),
        }
    }

    /// The app for the next turn.
    fn next(&mut self) -> &mut T {
        if Instant::now() >= self.until {
            self.end();
        }
        self.held.get_or_insert_with(|| {
            let asked = Instant::now();
            while self.wanted.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            let a = self.app.lock().unwrap_or_else(|e| e.into_inner());
            self.until = Instant::now() + asked.elapsed();
            a
        })
    }

    /// Let the app go.
    fn end(&mut self) {
        self.held = None;
    }
}

fn run(app: &Mutex<TimegrapherApp>, stop: &AtomicBool) {
    let mut log_at = Instant::now();
    let mut blocks = 0usize;
    let mut behind = false;
    let mut awake = Awake::default();
    let mut soak = crate::soak::Soak::start();
    let mut turns = Turns::new(app, &WANTED);
    while !stop.load(Ordering::Relaxed) {
        // Straight on while there is a backlog, letting the window in
        // between ([`Turns`]); otherwise a short rest.
        if !behind {
            std::thread::sleep(EVERY);
        }
        let started = Instant::now();
        let fault = awake.fault();
        // One bench at a time, letting the window in between: a bench
        // whose turn runs long (its beat template built again, about 47 s
        // in) holds the window up for its own turn only, never for every
        // bench's at once (#3035).
        let mut taken = 0;
        let mut bench = 0;
        while let Some(t) = turns.next().pump_bench(bench) {
            taken += t;
            bench += 1;
        }
        let (listening, heard, want_awake) = {
            let a = turns.next();
            a.awake_fault = fault;
            (a.any_running(), a.heard_s(), a.any_wants_awake())
        };
        awake.hold(want_awake);
        if let Some(s) = soak.as_mut().filter(|s| s.due(Instant::now())) {
            turns.end();
            s.tick(app, Instant::now());
        }
        behind = taken > 0 && started.elapsed() >= crate::app::PUMP_BUDGET;
        if !behind {
            turns.end();
        }
        blocks += taken;
        if !listening {
            log_at = Instant::now();
            blocks = 0;
        } else if log_at.elapsed() >= LOG_EVERY {
            applog::info(&format!(
                "still listening: {heard:.0} s heard, {blocks} blocks of sound taken in the last {} min",
                LOG_EVERY.as_secs() / 60
            ));
            log_at = Instant::now();
            blocks = 0;
        }
    }
}

impl eframe::App for Shell {
    /// The app's own hook: Esc is taken out for the E-STOP before egui
    /// reads it (#3285).
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Before the app is waited for: a moving stand's torque goes off
        // from here, and the E-STOP runs in this frame's update (#3536).
        if crate::app::e_stop::esc_in(raw_input) {
            self.window.esc_heard();
        }
        // Until update ends: egui calls the two in one.
        self.window.frame_begins();
        eframe::App::raw_input_hook(&mut *self.app(), ctx, raw_input);
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let asked = Instant::now();
        let waited = self.in_frame(|app| app.update(ctx, frame));
        if let Some(held) = self.window.take_held() {
            applog::info(&format!(
                "a stand held part way through a turn for {:.1} s: the window didn't answer",
                held.as_secs_f64()
            ));
        }
        crate::soak::frame(asked.elapsed());
        if frame_log() {
            let parts: Vec<String> = PARTS.with(|p| p.borrow_mut().drain(..).collect());
            applog::info(&format!(
                "frame: waited {waited:?} for the app, built in {:?}: {}",
                asked.elapsed() - waited,
                parts.join(", ")
            ));
        }
        if crate::pick::answer(&self.app, crate::pick::show) {
            ctx.request_repaint();
        }
    }

    /// eframe asks for it before it hands over the frame's input, so it
    /// waits for no one: an Esc in that input would wait too (Walter 297
    /// on #3599).
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        crate::theme::behind_panels(visuals)
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.window.frame_begins();
        self.app().save(storage);
        self.window.frame_ends();
    }

    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        #[cfg(target_os = "macos")]
        crate::app::mac_menu::before_close();
        self.finish();
        self.app().on_exit(gl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    const TURN: Duration = Duration::from_millis(20);

    /// Runs `window` beside a listening thread with a backlog that never
    /// ends, whose turns take [`TURN`] each: it is given the app, the flag
    /// that says it waits and the turns so far.
    fn beside_a_backlog(window: impl FnOnce(&Mutex<()>, &AtomicBool, &AtomicUsize)) {
        let (app, wanted) = (Mutex::new(()), AtomicBool::new(false));
        let (stop, turns) = (AtomicBool::new(false), AtomicUsize::new(0));
        std::thread::scope(|s| {
            s.spawn(|| {
                let mut ours = Turns::new(&app, &wanted);
                while !stop.load(Ordering::SeqCst) {
                    ours.next();
                    turns.fetch_add(1, Ordering::SeqCst);
                    std::thread::sleep(TURN);
                }
            });
            window(&app, &wanted, &turns);
            stop.store(true, Ordering::SeqCst);
        });
    }

    /// With a backlog, the listening thread takes the app again as soon as
    /// it lets it go. A window quick with it gets it after the turn under
    /// way, not after the backlog.
    #[test]
    fn a_waiting_window_gets_the_app_after_the_turn_under_way() {
        let mut most = 0;
        beside_a_backlog(|app, wanted, turns| {
            for _ in 0..10 {
                std::thread::sleep(TURN * 3 / 2);
                let asked = turns.load(Ordering::SeqCst);
                drop(lock_saying(app, wanted));
                most = most.max(turns.load(Ordering::SeqCst) - asked);
            }
        });
        assert!(most <= 2, "the window waited {most} turns");
    }

    /// A slow window that wants the app all the time and holds it for ten
    /// turns' length: the listening keeps it about as long after each, not
    /// a turn or two, so no station falls behind for the window's sake.
    /// Both sides are timed, as a busy computer sleeps past what was asked.
    #[test]
    fn a_slow_window_leaves_the_listening_as_long_as_it_took() {
        let (mut held, mut away) = (Duration::ZERO, Duration::ZERO);
        beside_a_backlog(|app, wanted, _| {
            let mut a = lock_saying(app, wanted);
            for _ in 0..4 {
                let got = Instant::now();
                std::thread::sleep(TURN * 10);
                held += got.elapsed();
                drop(a);
                let left = Instant::now();
                // The window paints the frame without the app.
                std::thread::sleep(TURN / 4);
                a = lock_saying(app, wanted);
                away += left.elapsed();
            }
        });
        assert!(
            away >= held / 2,
            "the listening had the app {away:?} beside the window's {held:?}"
        );
    }

    /// #3536: the app busy elsewhere for seconds. An Esc is told to the
    /// stands as the window's thread hears it, before it has the app; and
    /// a frame that waits too long for the app is told too. Neither
    /// outlasts the frame. The calls are eframe's, in its order: the
    /// clear colour comes before the input (Walter 297 on #3599).
    #[test]
    fn esc_reaches_the_stands_while_the_app_is_held() {
        let mut shell = Shell::new(TimegrapherApp::with_devices(Vec::new(), None));
        let window = shell.window;
        let app = Arc::clone(&shell.app);
        let mut raw = egui::RawInput::default();
        raw.events.push(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        let held = lock(&app);
        std::thread::scope(|s| {
            s.spawn(|| {
                let ctx = egui::Context::default();
                eframe::App::clear_color(&shell, &ctx.style().visuals);
                eframe::App::raw_input_hook(&mut shell, &ctx, &mut raw);
            });
            let began = Instant::now();
            while !window.esc_waits() {
                assert!(began.elapsed() < Duration::from_millis(200), "Esc waits");
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(window::UNANSWERED + Duration::from_millis(100));
            assert!(window.unanswered(), "a window waiting for the app");
            drop(held);
        });
        assert!(window.unanswered(), "one frame, to the end of update");
        assert!(window.esc_waits(), "until the frame's E-STOP has run");
        shell.in_frame(|_| {
            assert!(window.unanswered(), "still the same frame");
            assert!(window.esc_waits(), "its E-STOP runs in here");
        });
        assert!(!window.unanswered(), "the window answers");
        assert!(!window.esc_waits(), "stands can move again after All Clear");
        // A frame with no input: it is the window's too.
        shell.in_frame(|_| {
            std::thread::sleep(window::UNANSWERED + Duration::from_millis(20));
            assert!(window.unanswered());
        });
    }
}
