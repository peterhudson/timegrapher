//! Opening the input for Listen off the window's frame (#2698).
//!
//! Core waits up to [`capture::START_WAIT_S`] for the sound system to start
//! an input's sound, and a sound server that never answers takes all of
//! it. On the frame, the window stopped for that long before it said why.
//! The input now opens on a thread of its own: the window draws on,
//! saying it is opening, with Listen not pressed again meanwhile, and the
//! frame that finds it open starts listening as before. Whatever waits on
//! the input (a test's start) goes ahead then, however the opening went.
//! Stopping before then lets the opening go: an input opened after that
//! is closed on its own thread.

use super::*;

/// What goes ahead once the input has opened, or failed to.
pub(in crate::app) type AfterOpen = Box<dyn FnOnce(&mut TimegrapherApp) + Send>;

/// The status line while the input opens.
pub(in crate::app) const OPENING_TEXT: &str = "Opening the microphone…";

/// What the input opens for.
pub(in crate::app) enum OpenFor {
    /// A new session, with the inputs' clock corrections as loaded.
    Start(clockstore::ClockStore),
    /// The paused session, carried on.
    Resume,
}

/// The input being opened, and what waits on it.
pub(in crate::app) struct Opening {
    /// The input asked for, as chosen when it began to open: the menu
    /// can change while it opens (Trevor 168 on #2726).
    device: Option<String>,
    away: inputs::OpenAway,
    open_for: OpenFor,
    then: Vec<AfterOpen>,
}

#[cfg(test)]
thread_local! {
    /// In a test on this thread, an input opened stays opening until the
    /// test answers it ([`TimegrapherApp::opened_with`]).
    pub(in crate::app) static HOLD_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PENDING: std::cell::RefCell<Option<std::sync::mpsc::Sender<Result<Capture, String>>>> =
        const { std::cell::RefCell::new(None) };
}

impl ClockTrack {
    /// The input timed, as the clock file and Resume tell inputs apart.
    pub(in crate::app) fn input(&self) -> clockstore::InputId {
        clockstore::InputId {
            id: self.id.clone(),
            port: self.port.clone(),
            name: self.device.clone(),
        }
    }

    /// Whether another make of microphone has its id among `devices` now
    /// (#4500).
    pub(in crate::app) fn replaced(&self, devices: &[capture::InputDevice]) -> bool {
        let now = devices.iter().find(|d| Some(&d.id) == self.id.as_ref());
        now.is_some_and(|d| {
            !self.input().same(&clockstore::InputId {
                id: Some(d.id.clone()),
                port: None,
                name: d.name.clone(),
            })
        })
    }
}

impl TimegrapherApp {
    /// Whether the input is being opened.
    pub(in crate::app) fn opening_input(&self) -> bool {
        self.bench.recording.opening_input.is_some()
    }

    /// Open the chosen input at `rate` (any when none) for `open_for`, off
    /// the frame. The status line says so while it opens.
    pub(in crate::app) fn open_input_for(&mut self, rate: Option<u32>, open_for: OpenFor) {
        // A take's own tab never listens, whichever way it was asked to.
        if self.refuse_mic() {
            return;
        }
        let query = self.mic_to_open(self.bench.station);
        let device = self.bench.recording.device.clone();
        #[cfg(test)]
        if HOLD_OPEN.with(std::cell::Cell::get) {
            let (tx, rx) = std::sync::mpsc::channel();
            PENDING.with(|p| *p.borrow_mut() = Some(tx));
            return self.put_opening(Opening {
                device,
                away: crate::away::Away::on(rx),
                open_for,
                then: Vec::new(),
            });
        }
        let away = inputs::open_away(query, rate);
        self.put_opening(Opening {
            device,
            away,
            open_for,
            then: Vec::new(),
        });
    }

    /// Wait on `opening`; take its answer now if it has one.
    pub(in crate::app) fn put_opening(&mut self, opening: Opening) {
        self.bench.recording.opening_input = Some(opening);
        self.take_opened();
        if self.opening_input() {
            self.info_msg(OPENING_TEXT.into());
        }
    }

    /// An input opening for the paused session, answered when the test
    /// sends.
    #[cfg(test)]
    pub(in crate::app) fn resume_opening(
        &mut self,
    ) -> std::sync::mpsc::Sender<Result<Capture, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.put_opening(Opening {
            device: None,
            away: crate::away::Away::on(rx),
            open_for: OpenFor::Resume,
            then: Vec::new(),
        });
        tx
    }

    /// The input held opening by [`HOLD_OPEN`], answered now with
    /// `capture` in place of the device's: what the test sends is what it
    /// hears (#3062, A4).
    #[cfg(test)]
    pub(in crate::app) fn opened_with(&mut self, capture: Capture) {
        if let Some(tx) = PENDING.with(|p| p.borrow_mut().take()) {
            let _ = tx.send(Ok(capture));
        }
        self.take_opened();
    }

    /// The input held opening by [`HOLD_OPEN`], answered now with the
    /// error `e`, as a device unplugged or busy answers (Vernon 265 on
    /// #3095).
    #[cfg(test)]
    pub(in crate::app) fn open_failed_with(&mut self, e: &str) {
        if let Some(tx) = PENDING.with(|p| p.borrow_mut().take()) {
            let _ = tx.send(Err(e.to_string()));
        }
        self.take_opened();
    }

    /// Do `then` once the input has opened or failed to: now when none is
    /// opening.
    pub(in crate::app) fn when_opened(&mut self, then: impl FnOnce(&mut Self) + Send + 'static) {
        match self.bench.recording.opening_input.as_mut() {
            Some(o) => o.then.push(Box::new(then)),
            None => then(self),
        }
    }

    /// The microphone menu, `w` wide (its name cut in the `middle` where
    /// it can't show whole), opening a pick made while an input opens.
    pub(in crate::app) fn input_menu(&mut self, ui: &mut egui::Ui, w: f32, middle: bool) {
        let before = self.bench.recording.device.clone();
        self.device_menu(ui, w, middle);
        if self.bench.recording.device != before {
            self.open_the_pick();
        }
    }

    /// The sample rate the paused session was heard at, which a Resume
    /// opens the input at and must find again.
    pub(in crate::app) fn paused_rate(&self) -> Option<u32> {
        self.bench.recording.live.as_ref().map(|l| l.sample_rate())
    }

    /// Another input picked in the microphone menu while one opens: let
    /// that opening go and open the pick instead, for what the first was
    /// opening for, with what waited on it (#2733). Otherwise the first
    /// input's failure would show under the pick, and the pick go untried.
    pub(in crate::app) fn open_the_pick(&mut self) {
        if self.opening_input() && self.mic_unpicked().is_some() {
            self.stop_opening();
            self.refuse_mic();
            return;
        }
        let picked = self.bench.recording.device.clone();
        let Some(o) = self
            .bench
            .recording
            .opening_input
            .take_if(|o| o.device != picked)
        else {
            return;
        };
        applog::info("another input picked while one opened: that opening was let go");
        // A resume opens at the paused session's sample rate, as it did.
        let rate = match o.open_for {
            OpenFor::Start(_) => None,
            OpenFor::Resume => self.paused_rate(),
        };
        let query = self.mic_to_open(self.bench.station);
        self.put_opening(Opening {
            away: inputs::open_away(query, rate),
            device: self.bench.recording.device.clone(),
            open_for: o.open_for,
            then: o.then,
        });
    }

    /// The input opening, once it has answered: listening starts or
    /// carries on, or the status line says why not; then what waited on
    /// it goes ahead. Each frame, from `poll`.
    pub(in crate::app) fn take_opened(&mut self) {
        let opening = &self.bench.recording.opening_input;
        let Some(answer) = opening.as_ref().and_then(|o| o.away.answer()) else {
            return;
        };
        let Some(o) = self.bench.recording.opening_input.take() else {
            return;
        };
        self.bench.test.ready_while_opening = None;
        if self.message.as_ref().is_some_and(|m| m.0 == OPENING_TEXT) {
            self.message = None;
        }
        match (answer.and_then(|r| r), o.open_for) {
            (Ok(c), OpenFor::Start(clocks)) => self.started(c, o.device.as_deref(), &clocks),
            (Ok(c), OpenFor::Resume) => self.resumed(c, o.device.as_deref()),
            (Err(e), _) => self.input_failed(&e),
        }
        for then in o.then {
            then(self);
        }
    }

    /// Stop pressed while the input opens: let the opening go, and set up
    /// again the test whose Start Test waited on it, as before the press
    /// (#2735).
    pub(in crate::app) fn stop_opening(&mut self) {
        let ready = self.bench.test.ready_while_opening.take();
        self.drop_opening();
        if ready.is_some() {
            self.bench.test.test_ready = ready;
        }
    }

    /// Let go of the input being opened, and of what waits on it.
    pub(in crate::app) fn drop_opening(&mut self) {
        self.bench.test.ready_while_opening = None;
        if self.bench.recording.opening_input.take().is_some() {
            if self.message.as_ref().is_some_and(|m| m.0 == OPENING_TEXT) {
                self.message = None;
            }
            applog::info("the input opening was let go");
        }
    }

    /// Whether an input listed, other than `input`, has its name: then a
    /// clock kept by that name alone can't be told to be its (#2406).
    pub(in crate::app) fn has_twin(&self, input: &clockstore::InputId) -> bool {
        let devices = &self.devices;
        capture::has_twin(devices, input.id.as_deref(), &input.name)
    }

    /// How the microphone menu names `c`, opened as its choice `device`;
    /// the input's own name when the menu doesn't list it.
    fn device_label(&self, c: &Capture, device: Option<&str>) -> String {
        capture::choices(&self.devices)
            .into_iter()
            .find(|ch| Some(ch.id.as_str()) == device)
            .map_or_else(|| c.label.clone(), |ch| ch.label)
    }

    /// A new session listening to `c`, just opened as `device`, its clock
    /// corrected from `clocks`.
    fn started(&mut self, c: Capture, device: Option<&str>, clocks: &clockstore::ClockStore) {
        let label = self.device_label(&c, device);
        applog::info(&format!(
            "microphone opened: {label}, {} Hz, {}-bit",
            c.sample_rate, c.bits
        ));
        self.no_marks_yet();
        // Read through the input's Reduce USB Whine as Listen starts, for
        // the whole take (Norm on #3015, Q4).
        let key = match &c.device_id {
            Some(id) => self.switch_key(id),
            None => self.whine_key(),
        };
        self.bench.take.usb_whine = match self.whine_on(&key) {
            true => timegrapher_core::whine::UsbWhine::V2,
            false => timegrapher_core::whine::UsbWhine::Off,
        };
        self.reset_session(c.sample_rate, heard_from(&label, &c));
        self.bench.recording.input_opened();
        self.bench.session.listen();
        let input = clockstore::InputId {
            id: c.device_id.clone(),
            port: c.device_id.as_deref().and_then(inputs::usb_port),
            name: c.label.clone(),
        };
        let twin = self.has_twin(&input);
        let kept = clocks.for_input(&input, twin);
        if kept == clockstore::Kept::Ambiguous {
            applog::warn(&clockstore::unused_text(&input, twin));
        }
        self.put_input_clock(kept.clock().cloned());
        self.bench.recording.timed_as = self.bench.recording.device.clone();
        self.bench.recording.clock_track = Some(ClockTrack {
            device: c.label.clone(),
            id: c.device_id.clone(),
            port: input.port.clone(),
            shown: label.clone(),
            tracker: timegrapher_core::clock::ClockTracker::new(c.sample_rate)
                .of_input(c.device_id.as_deref()),
            next_s: timegrapher_core::usbclock::TIMED_FROM_S,
            fit: None,
        });
        if let Some(why) = self.watch_only_read() {
            self.info_msg(format!("The watch can't keep this take: {why}"));
        }
        self.take_starts();
        // Every session is kept as it goes, so it can be saved at any
        // point; it is thrown away with a new session unless saved.
        let info = self.info(&c.label, c.sample_rate, c.bits);
        match Recorder::start(&scratch_dir(), info) {
            Ok(mut r) => {
                r.keep_saved_hours_in_copy(); // #2040
                r.set_typed_temperature_c(self.typed_temperature_c());
                r.log_temperature(self.temperature_sensor());
                if let Err(e) = r
                    .on_endpoint(c.device_id.clone(), twin)
                    .and_then(|()| r.on_usb_port(input.port))
                {
                    self.session_write_failed(&e);
                }
                self.bench.session.recorder = Some(r);
            }
            Err(e) => self.error(format!(
                "Can't keep the sound for saving later: {e}. The readings still work."
            )),
        }
        self.bench.recording.input_fault = None;
        // Heard from the new input on, when the icon is on.
        self.bench.recording.hearing.let_go();
        self.bench.recording.capture = Some(c);
        self.apply_agc();
        self.apply_whine_to_hearing();
    }

    /// The paused session carried on with `c`, just opened as `device`.
    fn resumed(&mut self, c: Capture, device: Option<&str>) {
        let mut shown = self.device_label(&c, device);
        let input = clockstore::InputId {
            id: c.device_id.clone(),
            port: None,
            name: c.label.clone(),
        };
        let mut refused = self.resume_refusal(&input, &shown, c.sample_rate);
        // Swapped or moved since the inputs were listed, perhaps: listed
        // again, each is known by the name it has now (#4500).
        if let Some(devices) = refused.as_ref().and_then(|_| inputs::list().ok()) {
            self.follow_inputs(devices);
            shown = self.device_label(&c, self.bench.recording.device.as_deref());
            refused = self.resume_refusal(&input, &shown, c.sample_rate);
        }
        if let Some(why) = refused {
            return self.error(why);
        }
        let paused = match self.bench.session.resume(&c.label) {
            Ok(p) => p,
            Err(e) => return self.error(e.to_string()),
        };
        if let Some(l) = self.bench.recording.live.as_mut() {
            let had = !l.beats().is_empty();
            l.skip(paused);
            let let_go = had && l.beats().is_empty();
            self.bench.session.resumed_at(l.duration_s());
            if let_go {
                // They were the stopped sound's, read again (#3692).
                self.bench.recording.anchor = None;
                self.clear_trends();
            }
        }
        // A settling begun at Resume is left out, too.
        self.mask_engine();
        self.bench.recording.input_opened();
        // Its card may have another name since the pause (#4160).
        self.bench.recording.source_label = heard_from(&shown, &c);
        self.bench.panes_view.strip_end = None;
        self.message_past();
        applog::info(&format!("microphone resumed at {} Hz", c.sample_rate));
        self.bench.recording.input_fault = None;
        self.bench.recording.hearing.let_go();
        self.bench.recording.capture = Some(c);
        self.apply_agc();
        self.apply_whine_to_hearing();
    }
}

/// What the status bar says is listened to: `c`, which the microphone
/// menu names `label`.
fn heard_from(label: &str, c: &Capture) -> String {
    format!("{label} at {} Hz, {}-bit", c.sample_rate, c.bits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::quiet_input;
    use crate::away::Away;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::Arc;

    type Answer = Result<Capture, String>;

    /// An app whose input is opening for a new session, answered when the
    /// test sends.
    fn opening_app() -> (TimegrapherApp, Sender<Answer>) {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (tx, rx) = channel();
        app.put_opening(Opening {
            device: None,
            away: Away::on(rx),
            open_for: OpenFor::Start(clockstore::ClockStore::default()),
            then: Vec::new(),
        });
        (app, tx)
    }

    fn base(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("otg-opening-{name}-{}", std::process::id()))
    }

    /// Frames go on while the sound system hasn't answered: the status
    /// line says the input is opening, Listen can't start a second one,
    /// and the frame that finds it open starts listening.
    #[test]
    fn the_window_draws_on_while_the_input_opens() {
        let (mut app, tx) = opening_app();
        for _ in 0..3 {
            app.poll();
            assert!(app.opening_input() && !app.running());
            assert_eq!(app.message, Some((OPENING_TEXT.to_string(), false)));
        }
        // Listen pressed again meanwhile opens nothing more.
        app.start_microphone();
        assert!(app.opening_input());
        assert_eq!(
            app.repaint_every(),
            Some(std::time::Duration::from_millis(100))
        );
        let dir = base("draws-on");
        let (c, _audio) = quiet_input(&dir);
        tx.send(Ok(c)).unwrap();
        app.poll();
        assert!(!app.opening_input());
        assert!(
            app.running() && app.bench.session.mic(),
            "{:?}",
            app.message
        );
        assert_eq!(app.message, None, "the opening line goes once open");
        app.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An input that doesn't open says why, as on the frame before.
    #[test]
    fn an_input_that_fails_to_open_says_why() {
        let (mut app, tx) = opening_app();
        tx.send(Err(capture::START_TEXT.to_string())).unwrap();
        app.poll();
        assert!(!app.opening_input() && !app.running());
        let (m, error) = app.message.clone().unwrap();
        assert!(error && m.starts_with("Can't open the input."), "{m}");
        assert!(app.bench.recording.input_fault.is_some());
    }

    /// A test started while the input opens begins once it is open, and
    /// not when it fails.
    #[test]
    fn a_test_waits_on_the_input_opening() {
        let (mut app, tx) = opening_app();
        app.start_guided(None);
        assert!(
            app.bench.test.guided.is_none(),
            "not before the input opens"
        );
        let dir = base("test-waits");
        let (c, _audio) = quiet_input(&dir);
        tx.send(Ok(c)).unwrap();
        app.poll();
        assert!(app.running());
        assert!(app.bench.test.guided.is_some(), "{:?}", app.message);
        app.stop();
        let _ = std::fs::remove_dir_all(dir);

        let (mut app, tx) = opening_app();
        app.start_guided(None);
        tx.send(Err("no".into())).unwrap();
        app.poll();
        assert!(app.bench.test.guided.is_none());
    }

    /// Where this copy can only read the watches, Listen on one says why
    /// its take isn't saved, and so does "Not saved" on hover (#3844). With
    /// no watch picked there is none to save it in, so neither does.
    #[test]
    fn a_watch_that_can_only_be_read_says_why_its_take_is_not_saved() {
        let dir = base("only-read");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.join("Timegrapher Data");
        let mut lib = library::Library::create(&root).unwrap();
        lib.add(&library::Watch::new("Reverso")).unwrap();
        let id = lib.find("Reverso").unwrap().watch.id.clone();
        // `lib`, the other copy, still holds the watches.
        for picked in [true, false] {
            let (mut app, tx) = opening_app();
            app.use_library(Some(root.clone()));
            if picked {
                app.pick_watch(&id);
            }
            let Ok(Some(read)) = &app.library else {
                panic!("the watches are read")
            };
            let why = read.read_only.clone().expect("held by the other copy");
            let (c, _audio) = quiet_input(&dir);
            tx.send(Ok(c)).unwrap();
            app.poll();
            assert!(app.running());
            let said = app.message.as_ref().map(|m| m.0.clone());
            let line = format!("The watch can't keep this take: {why}");
            assert_eq!(said, picked.then_some(line));
            let r = app.bench.session.recorder.as_ref().unwrap();
            let (text, _, hover) = app.recording_state(r, &theme::LIGHT);
            assert_eq!(text, "Not saved");
            assert_eq!(hover.starts_with(&why), picked, "{hover}");
            assert!(hover.contains("The session's sound is kept as it goes"));
            app.stop();
        }
        drop(lib);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A test that begins the take at its first stop saves that stop as
    /// the take's first position, not where the card was when Start Test
    /// was pressed, and notes no move at the start (#3122).
    #[test]
    fn a_test_begun_with_its_take_saves_its_first_stop_as_first_position() {
        let (mut app, tx) = opening_app();
        app.bench.take.position = Position::CrownUp;
        app.start_guided(None);
        let dir = base("first-stop");
        let (c, _audio) = quiet_input(&dir);
        tx.send(Ok(c)).unwrap();
        app.poll();
        assert!(app.bench.test.guided.is_some(), "{:?}", app.message);
        let first = guided::ORDER[0];
        assert_ne!(first, Position::CrownUp);
        assert_eq!(app.bench.take.position, first);
        let r = app.bench.session.recorder.as_ref().unwrap();
        assert_eq!(r.first_position(), first.code());
        assert!(r.notes().is_empty(), "{:?}", r.notes());
        let kept = timegrapher_core::recorder::recorded_setup(r.dir()).unwrap();
        assert_eq!(kept.first_position.as_deref(), Some(first.code()));
        assert!(kept.moves.is_empty(), "{:?}", kept.moves);
        app.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Stop while the input opens lets it go: what waited on it never
    /// goes ahead, and an input opened after is not taken.
    #[test]
    fn stopping_lets_the_opening_go() {
        let (mut app, tx) = opening_app();
        let ran = Arc::new(AtomicBool::new(false));
        let seen = ran.clone();
        app.when_opened(move |_| seen.store(true, Ordering::SeqCst));
        app.stop();
        assert!(!app.opening_input());
        assert_eq!(app.message, None, "the opening line goes with it");
        let dir = base("stopped");
        let (c, _audio) = quiet_input(&dir);
        assert!(tx.send(Ok(c)).is_err(), "nothing waits for it");
        app.poll();
        assert!(!app.running());
        assert!(!ran.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Listen's one button, as drawn, clicked.
    fn click_listen(app: &mut TimegrapherApp) {
        let ctx = crate::app::tests::themed();
        let at = egui::pos2(8.0 + LISTEN_BUTTON / 2.0, 8.0 + LISTEN_BUTTON / 2.0);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let frames = [
            Vec::new(),
            Vec::new(),
            vec![egui::Event::PointerMoved(at), button(true), button(false)],
        ];
        for events in frames {
            let input = egui::RawInput {
                events,
                ..crate::app::tests::screen()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.listen_buttons(ui, false));
            });
        }
    }

    /// However long the input takes to open, Listen's button is Stop, and
    /// pressing it lets the opening go: what waited on it never goes
    /// ahead, and Listen is offered again (#2735).
    #[test]
    fn stop_lets_an_opening_go_however_long_it_takes() {
        let (mut app, tx) = opening_app();
        let ran = Arc::new(AtomicBool::new(false));
        let seen = ran.clone();
        app.when_opened(move |_| seen.store(true, Ordering::SeqCst));
        let ctx = crate::app::tests::themed();
        let at = egui::pos2(8.0 + LISTEN_BUTTON / 2.0, 8.0 + LISTEN_BUTTON / 2.0);
        let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..crate::app::tests::screen()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.listen_buttons(ui, false));
            });
            crate::app::tests::painted_text(&out)
        };
        for _ in 0..2 {
            pass(&mut app, Vec::new());
        }
        assert!(app.opening_input());
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        pass(
            &mut app,
            vec![egui::Event::PointerMoved(at), button(true), button(false)],
        );
        assert!(!app.opening_input(), "Stop let the opening go");
        assert_eq!(app.message, None, "the opening line goes with it");
        let dir = base("stop-button");
        let (c, _audio) = quiet_input(&dir);
        assert!(tx.send(Ok(c)).is_err(), "nothing waits for it");
        app.poll();
        assert!(!app.running());
        assert!(!ran.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Stop while a test's Start Test waits on the input opening sets the
    /// test up again: Start Test is offered once more, as before the
    /// press (#2735, Hugh 95).
    #[test]
    fn stop_while_a_tests_opening_sets_the_test_up_again() {
        for kind in [NewTake::Positions, NewTake::Poise] {
            let (mut app, tx) = opening_app();
            app.bench.test.test_ready = Some(kind);
            app.start_ready_test();
            assert_eq!(app.bench.test.test_ready, None, "{kind:?} started");
            assert!(app.opening_input());
            // Stop, as drawn while the input opens (Trevor 187).
            click_listen(&mut app);
            assert!(!app.opening_input());
            assert!(tx.send(Err("late".into())).is_err(), "let go");
            assert_eq!(app.ready_test(), Some(kind));
        }
        // Once the opening has answered, a later Stop sets nothing up.
        let (mut app, tx) = opening_app();
        app.bench.test.test_ready = Some(NewTake::Positions);
        app.start_ready_test();
        tx.send(Err("no".into())).unwrap();
        app.poll();
        assert_eq!(app.bench.test.ready_while_opening, None);
        // Nor once the opening was let go another way (File > Open): a
        // later Listen's Stop brings no test back (Trevor 187).
        let (mut app, _tx) = opening_app();
        app.bench.test.test_ready = Some(NewTake::Positions);
        app.start_ready_test();
        app.drop_opening();
        let (_tx2, rx) = channel::<Answer>();
        app.put_opening(Opening {
            device: None,
            away: Away::on(rx),
            open_for: OpenFor::Start(clockstore::ClockStore::default()),
            then: Vec::new(),
        });
        click_listen(&mut app);
        assert!(!app.opening_input());
        assert_eq!(app.bench.test.test_ready, None, "no test comes back");
    }

    /// The session on show can't be kept as its analysis while the next
    /// session's input opens: once open, the new session takes its sound
    /// away from under the read (Felix 136 on #2726).
    #[test]
    fn the_session_shown_is_not_kept_while_the_next_opens() {
        let dir = base("keep");
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48000, "test".into());
        app.bench.session.listen();
        let info = app.info("test", 48000, 16);
        app.bench.session.recorder = Some(Recorder::start(&dir.join("live"), info).unwrap());
        assert!(app.can_save_analysis());
        let (tx, rx) = channel();
        app.put_opening(Opening {
            device: None,
            away: Away::on(rx),
            open_for: OpenFor::Start(clockstore::ClockStore::default()),
            then: Vec::new(),
        });
        assert!(!app.can_save_analysis());
        tx.send(Err("no".into())).unwrap();
        app.poll();
        assert!(app.can_save_analysis(), "the session stays when it fails");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A session is named for the input it opened, not for one picked in
    /// the menu while it opened (Trevor 168 on #2726).
    #[test]
    fn a_session_is_named_for_the_input_it_opened() {
        let device = |id: &str, name: &str| InputDevice {
            id: id.into(),
            name: name.into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut app = TimegrapherApp::with_devices(
            vec![device("a", "Input A"), device("b", "Input B")],
            None,
        );
        app.bench.recording.device = Some("a".into());
        let (tx, rx) = channel();
        app.put_opening(Opening {
            device: app.bench.recording.device.clone(),
            away: Away::on(rx),
            open_for: OpenFor::Start(clockstore::ClockStore::default()),
            then: Vec::new(),
        });
        app.bench.recording.device = Some("b".into());
        let dir = base("named");
        let (c, _audio) = quiet_input(&dir);
        tx.send(Ok(c)).unwrap();
        app.poll();
        assert!(app.running(), "{:?}", app.message);
        let shown = &app.bench.recording.clock_track.as_ref().unwrap().shown;
        assert_eq!(shown, "Input A");
        app.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Listen reads the take through the input's Reduce USB Whine as it
    /// starts (#3015): the readings use it, and session.toml says so; an
    /// input without it set is read as it came.
    #[test]
    fn listen_reads_through_the_inputs_usb_whine_choice() {
        use timegrapher_core::whine::UsbWhine;
        for (on, want) in [(true, UsbWhine::V2), (false, UsbWhine::Off)] {
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            app.bench.recording.device = Some("b".into());
            if on {
                app.usb_whine_on = vec!["b".into()];
            }
            let (tx, rx) = channel();
            app.put_opening(Opening {
                device: app.bench.recording.device.clone(),
                away: Away::on(rx),
                open_for: OpenFor::Start(clockstore::ClockStore::default()),
                then: Vec::new(),
            });
            let dir = base(&format!("whine-{on}"));
            let (c, _audio) = quiet_input(&dir);
            tx.send(Ok(c)).unwrap();
            app.poll();
            assert!(app.running(), "{:?}", app.message);
            assert_eq!(app.bench.take.usb_whine, want);
            assert_eq!(app.open_inputs(&[], &[]).usb_whine, want);
            assert_eq!(
                app.take_manifest().usb_whine,
                on.then_some(UsbWhine::V2),
                "session.toml"
            );
            // Switched the other way mid-take: heard at once, but the take
            // reads and is saved as Listen set it (Norm 161 on #3028).
            app.usb_whine_on = if on { Vec::new() } else { vec!["b".into()] };
            app.apply_whine_to_hearing();
            assert_eq!(app.open_inputs(&[], &[]).usb_whine, want);
            assert_eq!(app.take_manifest().usb_whine, on.then_some(UsbWhine::V2));
            app.stop();
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Listen with Reduce USB Whine off still finds the whine for the
    /// headphones (Walter 179, Hugh 143 on #3028): after the first 10 s
    /// block that shows the lines, the reading names their r, so the
    /// switch turned on mid-take is heard; the take reads as it came.
    #[test]
    fn listen_with_the_switch_off_finds_the_whine_for_the_headphones() {
        use timegrapher_core::capture::{Block, Event};
        use timegrapher_core::synth::{generate, SynthConfig};
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (tx, rx) = channel();
        app.put_opening(Opening {
            device: None,
            away: Away::on(rx),
            open_for: OpenFor::Start(clockstore::ClockStore::default()),
            then: Vec::new(),
        });
        let dir = base("whine-found");
        let (c, audio) = quiet_input(&dir);
        tx.send(Ok(c)).unwrap();
        app.poll();
        assert!(app.running(), "{:?}", app.message);
        assert!(app.bench.take.usb_whine.is_off());
        let cfg = SynthConfig {
            duration_s: 12.0,
            bph: 28_800,
            ..Default::default()
        };
        let mut x = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f64 / 48_000.0;
            *v += (1..=8)
                .map(|k| 0.002 * (std::f64::consts::TAU * 1000.0 * k as f64 * t).sin())
                .sum::<f64>() as f32;
        }
        let live = |app: &TimegrapherApp| app.bench.recording.live.as_ref().unwrap().whine_ratio();
        for (k, samples) in x.chunks(4800).enumerate() {
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(100 * k as u64);
            let samples = samples.to_vec();
            audio.send(Event::Audio(Block { samples, at })).unwrap();
            while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
            if k < 99 {
                assert_eq!(live(&app), None, "block {k}");
            }
        }
        let r = live(&app).expect("found after the first 10 s");
        assert!((r - 1.0).abs() < 1e-6, "r {r}");
        app.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Asks that would open the input again, or set up another take, are
    /// refused while it opens: a Resume asked twice (a test's Start during
    /// a Resume opening) and a new take (Trevor 168 on #2726).
    #[test]
    fn nothing_opens_or_sets_up_another_take_while_the_input_opens() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let (_tx, rx) = channel::<Answer>();
        app.put_opening(Opening {
            device: None,
            away: Away::on(rx),
            open_for: OpenFor::Resume,
            then: Vec::new(),
        });
        app.resume_microphone();
        assert!(app.opening_input(), "{:?}", app.message);
        assert_eq!(app.message, Some((OPENING_TEXT.to_string(), false)));
        app.new_take(NewTake::Positions, true);
        assert_eq!(app.bench.test.test_ready, None, "no take set up");
        assert!(app.opening_input());
    }

    /// New Session while the input opens lets that opening go and opens
    /// the input again for the new session, as it does while listening.
    #[test]
    fn a_new_session_while_the_input_opens_opens_it_again() {
        let (mut app, tx) = opening_app();
        app.new_session();
        assert!(tx.send(Err("late".into())).is_err(), "the first let go");
        // Opened again: in tests, as on a computer with no input.
        assert!(
            app.bench.recording.input_fault.is_some(),
            "{:?}",
            app.message
        );
    }

    /// Two inputs listed, "a" opening for a new session, answered when
    /// the test sends.
    fn opening_a() -> (TimegrapherApp, Sender<Answer>) {
        let device = |id: &str| InputDevice {
            id: id.into(),
            name: format!("Input {id}"),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut app = TimegrapherApp::with_devices(vec![device("a"), device("b")], None);
        app.bench.recording.device = Some("a".into());
        let (tx, rx) = channel();
        app.put_opening(Opening {
            device: app.bench.recording.device.clone(),
            away: Away::on(rx),
            open_for: OpenFor::Start(clockstore::ClockStore::default()),
            then: Vec::new(),
        });
        (app, tx)
    }

    /// Another input picked while one opens is opened instead, and what
    /// waited on the first waits on it: the first's failure never shows
    /// under the pick (#2733). The same input picked again opens nothing
    /// more.
    #[test]
    fn another_input_picked_while_one_opens_is_opened_instead() {
        let (mut app, tx) = opening_a();
        let ran = Arc::new(AtomicBool::new(false));
        let seen = ran.clone();
        app.when_opened(move |_| seen.store(true, Ordering::SeqCst));
        app.open_the_pick();
        assert!(app.opening_input(), "the same input: still opening");
        assert!(!ran.load(Ordering::SeqCst));
        app.bench.recording.device = Some("b".into());
        app.open_the_pick();
        assert!(tx.send(Err("a hangs".into())).is_err(), "the first let go");
        // Opened: in tests, as on a computer with no such input.
        assert!(!app.opening_input());
        assert!(ran.load(Ordering::SeqCst), "what waited went ahead");
        let (m, error) = app.message.clone().unwrap();
        assert!(error && m.contains("'b'"), "the pick was tried: {m}");
    }

    /// Rescan picked in the microphone menu `draw` draws while "a"
    /// opens: in tests the list comes back empty, so the pick moves off
    /// "a", and that pick, made in the menu, lets "a" go (#2733). Rescan
    /// is the menu's last item (#3240).
    fn rescan_while_a_opens(draw: impl Fn(&mut TimegrapherApp, &egui::Context)) {
        let (mut app, tx) = opening_a();
        let ran = Arc::new(AtomicBool::new(false));
        let seen = ran.clone();
        app.when_opened(move |_| seen.store(true, Ordering::SeqCst));
        let ctx = crate::app::tests::themed();
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(crate::app::tests::screen(), |ctx| draw(&mut app, ctx)));
        }
        let at = |out: &egui::FullOutput, words: &str| {
            (out.shapes.iter())
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == words => {
                        Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                    }
                    _ => None,
                })
                .next_back()
                .unwrap_or_else(|| panic!("{words} drawn"))
        };
        assert!(app.opening_input());
        let click = |app: &mut TimegrapherApp, at: egui::Pos2| {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            let input = egui::RawInput {
                events: vec![egui::Event::PointerMoved(at), button(true), button(false)],
                ..crate::app::tests::screen()
            };
            let _ = ctx.run(input, |ctx| draw(app, ctx));
            ctx.run(crate::app::tests::screen(), |ctx| draw(app, ctx))
        };
        let menu = at(out.as_ref().unwrap(), &app.picked_label());
        let open = click(&mut app, menu);
        click(&mut app, at(&open, "Rescan"));
        assert_eq!(app.bench.recording.device, None, "the pick moved");
        assert!(tx.send(Err("a hangs".into())).is_err(), "\"a\" let go");
        assert!(!app.opening_input());
        assert!(ran.load(Ordering::SeqCst), "what waited went ahead");
    }

    /// A pick in Settings > Stations while an input opens is opened.
    #[test]
    fn a_pick_in_settings_while_one_opens_is_opened() {
        rescan_while_a_opens(|app, ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
        });
    }

    /// A pick in Set Up the Microphone while an input opens is opened.
    #[test]
    fn a_pick_in_the_sheet_while_one_opens_is_opened() {
        rescan_while_a_opens(|app, ctx| {
            app.setup_sheet = true;
            app.setup_tried = true;
            app.setup_sheet_dialog(ctx);
        });
    }

    /// Words drawn by `draw`'s third frame.
    fn drawn(
        app: &mut TimegrapherApp,
        draw: impl Fn(&mut TimegrapherApp, &egui::Context),
    ) -> String {
        let ctx = crate::app::tests::themed();
        let mut out = None;
        for _ in 0..3 {
            out = Some(ctx.run(crate::app::tests::screen(), |ctx| draw(app, ctx)));
        }
        crate::app::tests::painted_text(&out.unwrap())
    }

    /// While the input opens, Set Up the Microphone says so, in the main
    /// window's words, not "Not listening." (#2734); and the Microphone
    /// row in Settings says so, not an earlier input's failure (#2733).
    #[test]
    fn the_sheet_and_the_microphone_row_say_the_input_is_opening() {
        let (mut app, _tx) = opening_a();
        app.setup_sheet = true;
        app.setup_tried = true;
        let sheet = drawn(&mut app, |app, ctx| app.setup_sheet_dialog(ctx));
        assert!(sheet.contains(OPENING_TEXT), "{sheet}");
        assert!(!sheet.contains("Not listening."), "{sheet}");
        app.setup_sheet = false;
        let fault = "Can't open the input. An earlier input failed.";
        app.bench.recording.input_fault = Some(fault.into());
        let row = |app: &mut TimegrapherApp, ctx: &egui::Context| {
            egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
        };
        // The failure is one short line on the card, its whole words in
        // the hover (Hugh 197 on #3246).
        // No cause of its own: the lead sentence.
        let short = super::super::station_card::fault_face(fault);
        assert_eq!(short, "Can't open the input.");
        let short = short.as_str();
        let page = drawn(&mut app, row);
        assert!(
            page.contains(OPENING_TEXT) && !page.contains(short),
            "{page}"
        );
        app.drop_opening();
        let page = drawn(&mut app, row);
        assert!(
            page.contains(short),
            "the failure again once let go: {page}"
        );
    }

    /// With nothing opening, what waits on the input goes ahead at once.
    #[test]
    fn with_nothing_opening_what_waits_goes_ahead_now() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let ran = Arc::new(AtomicBool::new(false));
        let seen = ran.clone();
        app.when_opened(move |_| seen.store(true, Ordering::SeqCst));
        assert!(ran.load(Ordering::SeqCst));
    }

    fn track_input(id: &str) -> clockstore::InputId {
        clockstore::InputId {
            id: Some(id.into()),
            port: None,
            name: "USB Audio".into(),
        }
    }

    /// The input with endpoint `id` opened for a new session with `store`
    /// the clocks kept, the only input of its name listed.
    fn twin_opened_alone(
        store: clockstore::ClockStore,
        id: &str,
        dir: &std::path::Path,
    ) -> TimegrapherApp {
        opened_among(store, id, dir, &[id])
    }

    /// Two inputs of one name listed, `store` the clocks kept, and the
    /// input with endpoint `id` opened for a new session.
    fn twin_opened(
        store: clockstore::ClockStore,
        id: &str,
        dir: &std::path::Path,
    ) -> TimegrapherApp {
        opened_among(store, id, dir, &["alsa:hw:A", "alsa:hw:B"])
    }

    /// Inputs named "USB Audio" with endpoints `ids` listed, `store` the
    /// clocks kept, and the one with endpoint `id` opened.
    fn opened_among(
        store: clockstore::ClockStore,
        id: &str,
        dir: &std::path::Path,
        ids: &[&str],
    ) -> TimegrapherApp {
        let twin = |id: &str| capture::InputDevice {
            id: id.into(),
            name: "USB Audio".into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut app = TimegrapherApp::with_devices(ids.iter().map(|i| twin(i)).collect(), None);
        let (tx, rx) = channel();
        let (mut c, _audio) = quiet_input(dir);
        c.label = "USB Audio".into();
        c.device_id = Some(id.into());
        tx.send(Ok(c)).unwrap();
        // Taken at once, with no frame run: one after a start slower than
        // the 3 s an input is given would end it as silent (#4798).
        app.put_opening(Opening {
            device: Some(id.into()),
            away: Away::on(rx),
            open_for: OpenFor::Start(store),
            then: Vec::new(),
        });
        assert!(app.running(), "{:?}", app.message);
        app
    }

    /// Two alike whose cards swapped names since their clocks were timed:
    /// each is corrected by the one timed in its own USB port, its take
    /// names the port, and Keep leaves the other's as it was (#4164).
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "a timed clock for Keep, with no take to read it from"
    )]
    fn a_clock_stays_with_its_microphone_when_names_swap() {
        let dir = base("clock-ports");
        let port = |n: u8| format!("alsa:usb:1-{n},DEV=0");
        let id = |n: u8| format!("alsa:hw:CARD={n},DEV=0");
        let kept = |p: u8, c: u8, ppm: f64| clockstore::DeviceClock {
            device: "USB Audio".into(),
            id: Some(id(c)),
            port: Some(port(p)),
            ppm,
            ppm_sd: Some(0.2),
            span_s: 1200.0,
            measured_utc: "2026-12-25T00:00:00Z".into(),
            source: "measure".into(),
        };
        let mut store = clockstore::ClockStore::default();
        store.keep(kept(1, 2, 20.0), true);
        store.keep(kept(2, 1, -30.0), true);
        inputs::PORTS.set(vec![(id(1), port(1)), (id(2), port(2))]);
        for (n, ppm, other) in [(1, 20.0, -30.0), (2, -30.0, 20.0)] {
            let (one, two) = (id(1), id(2));
            let mut app = opened_among(store.clone(), &id(n), &dir, &[&one, &two]);
            assert_eq!(app.bench.recording.clock.as_ref().map(|c| c.ppm), Some(ppm));
            let r = app.bench.session.recorder.as_ref().unwrap();
            let rec = r.dir().join(timegrapher_core::take::RECORD);
            let json: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(rec).unwrap()).unwrap();
            assert_eq!(json["device_port"], port(n));
            assert_eq!(json["device_twin"], true);
            let t = app.bench.recording.clock_track.as_mut().unwrap();
            t.fit = Some(timegrapher_core::clock::ClockFit::fixed(5.0, 1200.0));
            let keep = app.clock_to_keep().unwrap();
            assert_eq!(keep.port, Some(port(n)));
            let mut after = store.clone();
            app.keep_in(&mut after, keep);
            let mut left: Vec<f64> = after.devices.iter().map(|d| d.ppm).collect();
            left.sort_by(f64::total_cmp);
            let mut want = [5.0, other];
            want.sort_by(f64::total_cmp);
            assert_eq!(left, want);
            app.stop();
        }
        // The second timed first, with the name the first has now: Keep on
        // the first adds its own.
        let mut store = clockstore::ClockStore::default();
        store.keep(kept(2, 1, -30.0), true);
        let (one, two) = (id(1), id(2));
        let mut app = opened_among(store.clone(), &id(1), &dir, &[&one, &two]);
        assert_eq!(app.bench.recording.clock, None);
        let t = app.bench.recording.clock_track.as_mut().unwrap();
        t.fit = Some(timegrapher_core::clock::ClockFit::fixed(5.0, 1200.0));
        let keep = app.clock_to_keep().unwrap();
        app.keep_in(&mut store, keep);
        assert_eq!(store.devices.len(), 2);
        app.stop();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Of two inputs of one name, each listened to is corrected by its own
    /// kept clock, timed as itself, and its take names its endpoint; a
    /// clock kept by the name alone corrects neither, since which one it
    /// was measured on isn't known (#2406).
    #[test]
    #[expect(
        clippy::disallowed_methods,
        reason = "a timed clock for Keep, with no take to read it from"
    )]
    fn twins_of_one_name_each_take_their_own_clock() {
        let dir = base("twins");
        let kept = |ppm: f64, id: Option<&str>| clockstore::DeviceClock {
            device: "USB Audio".into(),
            id: id.map(String::from),
            port: None,
            ppm,
            ppm_sd: Some(0.2),
            span_s: 1200.0,
            measured_utc: "2026-11-30T00:00:00Z".into(),
            source: "measure".into(),
        };
        let mut store = clockstore::ClockStore::default();
        store.set(kept(20.0, Some("alsa:hw:A")));
        store.set(kept(-30.0, Some("alsa:hw:B")));
        for (id, ppm) in [("alsa:hw:A", 20.0), ("alsa:hw:B", -30.0)] {
            let mut app = twin_opened(store.clone(), id, &dir);
            assert_eq!(app.bench.recording.clock.as_ref().map(|c| c.ppm), Some(ppm));
            let track = app.bench.recording.clock_track.as_ref().unwrap();
            assert_eq!(track.id.as_deref(), Some(id));
            let rec = app
                .bench
                .session
                .recorder
                .as_ref()
                .unwrap()
                .dir()
                .join(timegrapher_core::take::RECORD);
            let json: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(rec).unwrap()).unwrap();
            assert_eq!(json["device_id"], serde_json::json!(id));
            assert_eq!(json["device"], serde_json::json!("USB Audio"));
            assert_eq!(
                json["device_twin"],
                serde_json::json!(true),
                "a twin listed"
            );
            // Keep stores the clock timed for this endpoint, not the name.
            let t = app.bench.recording.clock_track.as_mut().unwrap();
            t.fit = Some(timegrapher_core::clock::ClockFit::fixed(5.0, 1200.0));
            let keep = app.clock_to_keep().unwrap();
            assert_eq!(keep.input(), track_input(id));
            app.stop();
        }
        // One input of the name listed: the take names no twin.
        let mut store_one = store.clone();
        store_one.set(kept(1.0, Some("alsa:hw:A")));
        let app = twin_opened_alone(store_one, "alsa:hw:A", &dir);
        let rec = app
            .bench
            .session
            .recorder
            .as_ref()
            .unwrap()
            .dir()
            .join(timegrapher_core::take::RECORD);
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(rec).unwrap()).unwrap();
        assert!(json.get("device_twin").is_none(), "{json}");
        let mut app = app;
        app.stop();
        let mut by_name = clockstore::ClockStore::default();
        by_name.set(kept(20.0, None));
        let mut app = twin_opened(by_name.clone(), "alsa:hw:B", &dir);
        assert!(app.bench.recording.clock.is_none(), "not the twin's clock");
        app.kept_clocks = Ok(by_name);
        // Its station's card says why none is used (#3240).
        let why = app.station_kept(0).unwrap_err();
        assert!(why.contains("more than one input has that name"), "{why}");
        app.stop();
        // With no twin listed, the clock kept by name is the input's own.
        app.devices.retain(|d| d.id == "alsa:hw:B");
        let kept = app.station_kept(0).unwrap();
        assert_eq!(kept.map(|c| c.ppm), Some(20.0));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A paused session carries on only with the input it was listening to:
    /// another input's clock correction and clock measurement aren't its.
    #[test]
    fn resuming_on_another_input_is_refused() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.live = Some(LiveAnalyzer::new(48_000, LiveConfig::default()));
        app.bench.recording.clock_track = Some(ClockTrack {
            device: "Mic A".into(),
            id: None,
            port: None,
            shown: "Mic A (default)".into(),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: CLOCK_MEASURE_S,
            fit: None,
        });
        let input = |id: Option<&str>, name: &str| clockstore::InputId {
            id: id.map(String::from),
            port: None,
            name: name.into(),
        };
        // Compared by the input's name, named as the microphone menu shows it.
        let a = input(None, "Mic A");
        assert_eq!(app.resume_refusal(&a, "Mic A (direct)", 48_000), None);
        let why = app
            .resume_refusal(&input(None, "Mic B"), "Mic B (direct)", 48_000)
            .expect("another input refused");
        assert!(
            why.contains("Mic A (default)") && why.contains("Mic B (direct)"),
            "{why}"
        );
        assert!(app.resume_refusal(&a, "Mic A", 44_100).is_some());
    }

    /// Two inputs of one name are told apart by their endpoint ids: a
    /// session paused on one carries on with it, and not with its twin,
    /// whose clock is another (#2406).
    #[test]
    fn resuming_on_a_twin_of_the_same_name_is_refused() {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.live = Some(LiveAnalyzer::new(48_000, LiveConfig::default()));
        app.bench.recording.clock_track = Some(ClockTrack {
            device: "USB Audio".into(),
            id: Some("alsa:hw:CARD=Device,DEV=0".into()),
            port: None,
            shown: "USB Audio (Device, direct)".into(),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: CLOCK_MEASURE_S,
            fit: None,
        });
        let input = |id: &str| clockstore::InputId {
            id: Some(id.into()),
            port: None,
            name: "USB Audio".into(),
        };
        let same = input("alsa:hw:CARD=Device,DEV=0");
        assert_eq!(
            app.resume_refusal(&same, "USB Audio (Device, direct)", 48_000),
            None
        );
        let why = app
            .resume_refusal(
                &input("alsa:hw:CARD=Device_1,DEV=0"),
                "USB Audio (Device_1, direct)",
                48_000,
            )
            .expect("the twin refused");
        assert!(why.contains("USB Audio (Device_1, direct)"), "{why}");
        // Where the menu names both alike (macOS, Windows), the refusal
        // says which by "another" and "this one".
        app.bench.recording.clock_track.as_mut().unwrap().shown = "USB Audio".into();
        assert_eq!(
            app.resume_refusal(&input("wasapi:2"), "USB Audio", 48_000)
                .as_deref(),
            Some(
                "This session was listening to another input named USB Audio, and its sound is \
                 timed by that input's clock, so it can't carry on with this one. Choose the \
                 other USB Audio to carry on, or press New Session to start again with this one."
            )
        );
    }

    /// Where kept clocks share an input's name, Settings names each row
    /// as the microphone menu names its input; one not listed by its id,
    /// one kept by name alone as such. ALSA's other ids for one card
    /// aren't twins (#2406).
    #[test]
    fn kept_clocks_of_twins_are_named_as_the_menu_names_them() {
        let usb = "USB Audio Device, USB Audio";
        let dev = |id: &str| capture::InputDevice {
            id: id.into(),
            name: usb.into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut app = TimegrapherApp::with_devices(
            vec![
                dev("alsa:hw:CARD=Device,DEV=0"),
                dev("alsa:hw:CARD=1,DEV=0"),
                dev("alsa:plughw:CARD=Device,DEV=0"),
            ],
            None,
        );
        let one = clockstore::InputId {
            id: Some("alsa:hw:CARD=Device,DEV=0".into()),
            port: None,
            name: usb.into(),
        };
        assert!(!app.has_twin(&one), "one card under several ids");
        app.devices.push(dev("alsa:hw:CARD=Device_1,DEV=0"));
        assert!(app.has_twin(&one));
        let kept = |id: Option<&str>| clockstore::DeviceClock {
            device: usb.into(),
            id: id.map(String::from),
            port: None,
            ppm: 1.0,
            ppm_sd: None,
            span_s: 0.0,
            measured_utc: "2026-11-30T00:00:00Z".into(),
            source: "measure".into(),
        };
        let mut store = clockstore::ClockStore::default();
        store.set(kept(Some("alsa:hw:CARD=Device,DEV=0")));
        store.set(kept(Some("alsa:hw:CARD=Device_1,DEV=0")));
        store.set(kept(Some("alsa:hw:CARD=Device_2,DEV=0")));
        store.set(kept(None));
        app.kept_clocks = Ok(store);
        assert_eq!(
            app.kept_row_names(),
            [
                "USB Audio Device, USB Audio (Device, direct)",
                "USB Audio Device, USB Audio (Device_1, direct)",
                "USB Audio Device, USB Audio (alsa:hw:CARD=Device_2,DEV=0)",
                "USB Audio Device, USB Audio (by name)",
            ]
        );
        // Forget asks about the row by the name it shows (Walter 108).
        let twin = app.kept_clocks.as_ref().unwrap().devices[1].clone();
        assert_eq!(
            app.kept_row_name(&twin),
            "USB Audio Device, USB Audio (Device_1, direct)"
        );
        app.forget_ask = Some(twin);
        // Open as Settings is, without reading the store from disk again.
        app.settings_tab = Some(crate::settings_window::Tab::Stations);
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
        let out = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
        let asked = out.shapes.iter().any(|s| match &s.shape {
            egui::Shape::Text(t) => t.galley.text().starts_with(
                "Forget the clock kept for \"USB Audio Device, USB Audio (Device_1, direct)\", ",
            ),
            _ => false,
        });
        assert!(asked, "the question names the row as shown");
    }

    /// With twins A and B each kept and A listening, Station 1's card
    /// shows A's clock, not B's, and Forget on B's leaves A's correction
    /// in use; Forget on A's drops it (#2406, #3240). Run in a child process for
    /// its own settings folder.
    #[test]
    fn settings_tell_the_listening_twin_from_the_other() {
        const MARKER: &str = "TIMEGRAPHER_TWIN_FORGET_TEST_CHILD";
        let kept = |id: &str, ppm: f64| clockstore::DeviceClock {
            device: "USB Audio".into(),
            id: Some(id.into()),
            port: None,
            ppm,
            ppm_sd: Some(0.2),
            span_s: 1200.0,
            measured_utc: "2026-11-30T00:00:00Z".into(),
            source: "measure".into(),
        };
        let (a, b) = (kept("alsa:hw:A", 20.0), kept("alsa:hw:B", -30.0));
        if std::env::var_os(MARKER).is_none() {
            let root = base("twin-forget");
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let mut store = clockstore::ClockStore::default();
            store.set(a.clone());
            store.set(b.clone());
            store.save_to(&root.join("clocks.json")).unwrap();
            let test = module_path!().split_once("::").unwrap().1;
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    &format!("{test}::settings_tell_the_listening_twin_from_the_other"),
                    "--nocapture",
                ])
                .env(MARKER, "1")
                .env("TIMEGRAPHER_CONFIG_DIR", &root)
                .output()
                .unwrap();
            let out = String::from_utf8_lossy(&output.stdout);
            let err = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success() && out.contains("1 passed"),
                "{out}\n{err}"
            );
            let left = clockstore::ClockStore::load_from(&root.join("clocks.json")).unwrap();
            assert!(left.devices.is_empty());
            let _ = std::fs::remove_dir_all(root);
            return;
        }
        let twin = |id: &str| capture::InputDevice {
            id: id.into(),
            name: "USB Audio".into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut app =
            TimegrapherApp::with_devices(vec![twin("alsa:hw:A"), twin("alsa:hw:B")], None);
        app.bench.recording.clock_track = Some(ClockTrack {
            device: "USB Audio".into(),
            id: Some("alsa:hw:A".into()),
            port: None,
            shown: "USB Audio".into(),
            tracker: timegrapher_core::clock::ClockTracker::new(48_000),
            next_s: CLOCK_MEASURE_S,
            fit: None,
        });
        app.bench.recording.clock = Some(a.clone());
        app.open_settings(crate::settings_window::Tab::Stations);
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
        let out = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
        let text: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        // Station 1's card shows A's clock, the one listening; B's is
        // under the cards, its list shut (#3240).
        assert!(
            text.iter().any(|t| t.starts_with("20.0 ppm fast,")),
            "{text:?}"
        );
        assert!(
            !text.iter().any(|t| t.starts_with("30.0 ppm slow,")),
            "{text:?}"
        );
        assert!(
            text.iter()
                .any(|t| t == "Kept clock of 1 other microphone ›"),
            "{text:?}"
        );
        app.forget_clock(&b);
        assert_eq!(
            app.bench.recording.clock.as_ref().map(|c| c.ppm),
            Some(20.0)
        );
        app.forget_clock(&a);
        assert!(app.bench.recording.clock.is_none());
    }

    /// Twins have the menu's names in Settings while they are listed and
    /// their ids when they aren't, a kept clock whose name isn't shared
    /// keeps its plain name, and Forget on one twin's row asks with that
    /// twin's own figures (#2406).
    #[test]
    fn rows_and_forget_of_twins_labelled_alike() {
        let input = |id: &str, name: &str| capture::InputDevice {
            id: id.into(),
            name: name.into(),
            manufacturer: None,
            is_default: false,
            default_config: None,
            supported: Vec::new(),
        };
        let mut app = TimegrapherApp::with_devices(
            vec![
                input("wasapi:1", "USB Audio"),
                input("wasapi:2", "USB Audio"),
            ],
            None,
        );
        let kept = |id: &str, name: &str, ppm: f64, day: &str| clockstore::DeviceClock {
            device: name.into(),
            id: Some(id.into()),
            port: None,
            ppm,
            ppm_sd: Some(0.2),
            span_s: 1200.0,
            measured_utc: format!("2026-11-{day}T00:00:00Z"),
            source: "measure".into(),
        };
        let (a, b) = (
            kept("wasapi:1", "USB Audio", 20.0, "28"),
            kept("wasapi:2", "USB Audio", -30.0, "29"),
        );
        let mut store = clockstore::ClockStore::default();
        store.set(a.clone());
        store.set(b.clone());
        store.set(kept("alsa:hw:CARD=Solo,DEV=0", "Solo Mic", 5.0, "27"));
        app.kept_clocks = Ok(store);
        // As the menu tells them apart (#4176).
        assert_eq!(
            app.kept_row_names(),
            ["USB Audio (1)", "USB Audio (2)", "Solo Mic"]
        );
        // Unplugged, by their whole ids. A name no other kept clock has
        // stays plain where the menu labels its input otherwise.
        app.devices = vec![input("alsa:hw:CARD=Solo,DEV=0", "Solo Mic")];
        assert_eq!(
            app.kept_row_names(),
            ["USB Audio (wasapi:1)", "USB Audio (wasapi:2)", "Solo Mic"]
        );
        app.forget_ask = Some(b.clone());
        app.settings_tab = Some(crate::settings_window::Tab::Stations);
        let ctx = egui::Context::default();
        crate::theme::install(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
        let out = ctx.run(egui::RawInput::default(), |ctx| app.settings_window(ctx));
        let question = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("Forget the clock") => {
                Some(t.galley.text().to_string())
            }
            _ => None,
        });
        let words =
            |c: &clockstore::DeviceClock| timegrapher_core::clock::ppm_words(c.ppm, c.ppm_sd);
        let question = question.expect("Forget asks");
        assert!(
            question.starts_with("Forget the clock kept for \"USB Audio (wasapi:2)\", ")
                && question.contains(&words(&b))
                && !question.contains(&words(&a)),
            "{question}"
        );
    }

    /// The figures go on after Continue: the reads as a file the pause
    /// held while it took in the queue (#2813) never freeze them. From
    /// Continue the figures are live's own (`LiveAnalyzer::skip` ends the
    /// reads as a file), and they read past the sound heard at the pause.
    #[test]
    fn the_figures_go_on_after_continue() {
        use crate::app::tests::{queued_capture, save_failure_fixture};
        use std::time::{Duration, UNIX_EPOCH};
        use timegrapher_core::synth::{generate, SynthConfig};
        let (mut app, dir) = save_failure_fixture("continue-reads");
        let watch = generate(
            &SynthConfig {
                duration_s: 40.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let blocks: Vec<_> = (watch.samples.chunks(960).enumerate())
            .map(|(k, c)| timegrapher_core::capture::Block {
                samples: c.to_vec(),
                at: UNIX_EPOCH + Duration::from_millis(2000 + 20 * k as u64),
            })
            .collect();
        let mut blocks = blocks.into_iter();
        // 10 s heard, then 5 s queued and taken in at the pause.
        let tx = queued_capture(&mut app, &dir);
        for b in blocks.by_ref().take(500) {
            tx.send(Event::Audio(b)).unwrap();
        }
        while app.poll_for(Duration::from_secs(60)) > 0 {}
        for b in blocks.by_ref().take(250) {
            tx.send(Event::Audio(b)).unwrap();
        }
        app.pause();
        let live = |a: &TimegrapherApp| a.bench.recording.live.clone().unwrap();
        let average_s = app.bench.take.average_s;
        let paused = live(&app).read_as_file_to().expect("read at the pause");
        assert_eq!(live(&app).reading(average_s).time_s, paused);
        // Continue: the input opens again for the paused session.
        let (answer, rx) = channel::<Answer>();
        app.put_opening(Opening {
            device: None,
            away: Away::on(rx),
            open_for: OpenFor::Resume,
            then: Vec::new(),
        });
        let (c, audio) = quiet_input(&dir.join("again"));
        answer.send(Ok(c)).unwrap();
        app.poll();
        assert!(app.running(), "{:?}", app.message);
        assert!(!live(&app).reads_as_file(), "live's own from Continue");
        // The rest heard in its own time, a second at a go, until the
        // figures are 5 s past the pause.
        let mut read_to = paused;
        for _ in 0..25 {
            for b in blocks.by_ref().take(50) {
                audio.send(Event::Audio(b)).unwrap();
            }
            while app.poll_for(Duration::from_secs(60)) > 0 {}
            std::thread::sleep(Duration::from_millis(200));
            read_to = live(&app).reading(average_s).time_s;
            if read_to > paused + 5.0 {
                break;
            }
        }
        drop(app);
        drop(audio);
        drop(tx);
        let _ = std::fs::remove_dir_all(dir);
        assert!(
            read_to > paused + 5.0,
            "figures at {read_to:.1} s, {paused:.1} s at the pause"
        );
    }
}
