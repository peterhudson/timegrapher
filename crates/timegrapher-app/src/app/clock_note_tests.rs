//! The Rate card's chip on the microphone's clock (#3916).

use super::*;
use crate::app::readouts_tests::card_row;
use crate::app::tests::{opened_recording, painted_text, quiet_input, synthetic, themed};
use crate::app::whole_tests::stopped_listened;
use timegrapher_core::clock::{ClockFit, ClockTracker};
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::usbclock::{LiveClock, UsbClock, MAX_DURATION_S};

const NO_LINES: LiveClock = LiveClock::NoLines {
    over_s: MAX_DURATION_S,
};

/// A clock timed `ppm` fast over 20 minutes.
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn fixed(ppm: f64) -> ClockFit {
    ClockFit::fixed(ppm, 1200.0)
}

fn lines(ppm: f64) -> UsbClock {
    UsbClock {
        ppm,
        lines: 8,
        spread_ppm: 0.2,
    }
}

/// `app`'s bench listening on microphone `name`, its sound read for USB
/// lines as `usb` and `heard_s` of it timed as `fit`.
fn listens(
    app: &mut TimegrapherApp,
    (name, base): (&str, &Path),
    usb: Option<LiveClock>,
    (heard_s, fit): (f64, Option<ClockFit>),
) {
    app.bench.session.listen();
    let (capture, tx) = quiet_input(base);
    // Its sender kept, so the input never ends.
    std::mem::forget(tx);
    app.bench.recording.capture = Some(capture);
    if let Some(c) = usb {
        app.bench.recording.live_usb.as_mut().unwrap().measured(c);
    }
    let mut tracker = ClockTracker::new(48_000);
    tracker.push((heard_s * 48_000.0) as usize, std::time::UNIX_EPOCH);
    app.bench.recording.clock_track = Some(ClockTrack {
        device: name.into(),
        id: None,
        port: None,
        shown: name.into(),
        tracker,
        next_s: CLOCK_MEASURE_S,
        fit,
    });
}

/// The folder of the test `name`.
fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("tg-clock-note-{name}-{}", std::process::id()))
}

fn kept(ppm: f64) -> clockstore::DeviceClock {
    let fit = fixed(ppm);
    clockstore::DeviceClock::from_fit("A Mic", &fit, "2026-12-24T17:00:00Z".into(), "measure")
}

/// Which chip shows in each case of the spec on #3916, with its shorter
/// form.
#[test]
fn the_clock_note_shows_only_while_a_clock_is_unknown() {
    let base = folder("cases");
    let timed = |ppm| Some(fixed(ppm));
    let mut loose = fixed(20.0);
    loose.ppm_sd = 0.8;
    let implausible = LiveClock::Implausible {
        clock: lines(151.1),
        over_s: MAX_DURATION_S,
    };
    let measured = LiveClock::Measured {
        clock: lines(19.3),
        over_s: MAX_DURATION_S,
    };
    let share = |s: &str| Some((MEASURING, s.to_string()));
    let ready = Some((READY, "Keep".to_string()));
    let cases = [
        ("lines not read yet", None, 360.0, None, None, None),
        ("no lines", Some(NO_LINES), 360.0, None, None, share("30%")),
        (
            "lines not used",
            Some(implausible),
            40.0,
            None,
            None,
            share("3%"),
        ),
        ("lines used", Some(measured), 360.0, None, None, None),
        (
            "20 minutes, too loose",
            Some(NO_LINES),
            1260.0,
            Some(loose),
            None,
            share("99%"),
        ),
        ("timed", Some(NO_LINES), 1260.0, timed(115.9), None, ready),
        (
            "one kept, 34 ppm from the timing",
            Some(NO_LINES),
            1260.0,
            timed(20.0),
            Some(kept(-14.0)),
            None,
        ),
    ];
    for (case, usb, heard_s, fit, clock, want) in cases {
        let mut app = synthetic(12.0, 5.0);
        listens(&mut app, ("A Mic", &base), usb, (heard_s, fit));
        app.bench.recording.clock = clock;
        let got = app.clock_note().map(|n| (n.title(), n.short()));
        assert_eq!(got, want, "{case}");
        app.bench.recording.capture = None;
        app.bench.session.pause(12.0).unwrap().unwrap();
        assert!(app.clock_note().is_none(), "{case}, stopped");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// The timed clock's words: how far off a rate is, and which way.
#[test]
fn a_timed_clocks_words_say_which_way_rates_are_off() {
    let words = |ppm| ready_words(&fixed(ppm));
    let fast = words(115.9);
    assert!(
        fast.starts_with(
            "This microphone's clock runs 115.9 ppm fast, so every rate reads 10.0 s/d low."
        ),
        "{fast}"
    );
    let slow = words(-20.0);
    assert!(
        slow.contains("20.0 ppm slow, so every rate reads 1.7 s/d high."),
        "{slow}"
    );
    let none = words(0.3);
    assert!(none.contains("0.3 ppm fast, too little"), "{none}");
}

/// Beside another limit, that limit's words come first while timing, and
/// the clock's once it is ready to keep; on the trend row a clock being
/// timed alone is a bare chip.
#[test]
fn the_clock_note_is_counted_with_the_cards_limits() {
    let limits = [("9 s of beats".to_string(), "Few beats.".to_string())];
    let note = |state| ClockNote {
        state,
        keep: Cell::new(false),
    };
    let timing = note(State::Measuring {
        heard_s: 360.0,
        needed_s: 1200.0,
        lines: None,
    });
    let ready = note(State::Ready(String::new()));
    let words = |limits: &[(String, String)], clock, trend, room: usize| {
        let clock = Some(clock);
        CardChip { limits, clock }.words(trend, |w| w.len() <= room)
    };
    assert_eq!(words(&[], &timing, false, 99), MEASURING);
    assert_eq!(words(&[], &timing, false, 8), "30%");
    assert_eq!(words(&[], &timing, true, 99), "");
    assert_eq!(words(&limits, &timing, false, 99), "9 s of Beats +1");
    assert_eq!(words(&limits, &timing, false, 8), "2 limits");
    assert_eq!(words(&limits, &ready, false, 99), format!("{READY} +1"));
    assert_eq!(words(&limits, &ready, false, 8), "Keep");
    assert_eq!(words(&[], &ready, true, 0), "Keep");
}

/// In the window at each width the chip is inside the Rate card, clear of
/// the next card, and says a whole form of its words or none.
#[test]
fn the_clock_chip_fits_the_rate_card_at_every_width() {
    let base = folder("widths");
    let ctx = themed();
    for (fit, long, short) in [
        (None, MEASURING, "30%"),
        (Some(fixed(115.9)), READY, "Keep"),
    ] {
        let mut app = synthetic(40.0, 5.0);
        app.bench.panes_view.readings_pinned = true;
        listens(&mut app, ("A Mic", &base), Some(NO_LINES), (360.0, fit));
        for (w, want) in [
            (2560.0, Some(long)),
            (1920.0, Some(long)),
            (1600.0, Some(short)),
            (1100.0, Some(short)),
            (1000.0, (short == "Keep").then_some(short)),
            (800.0, (short == "Keep").then_some(short)),
        ] {
            let (row, text) = card_row(&mut app, &ctx, w, None);
            let said = text.lines().find(|l| [long, short].contains(l));
            assert_eq!(said, want, "{w}: {text}");
            let next = row.captions[1].1.left();
            let rate = row.captions[0].1.left();
            let chips = (row.chips.iter()).filter(|c| c.left() >= rate && c.right() < next);
            assert_eq!(chips.count(), 1, "{w}: {:?}", row.chips);
        }
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Stopped, or opened from a file, a rate on the card's own clock says so
/// in its hover, and no chip does; corrected by a kept clock it doesn't.
#[test]
fn a_stopped_or_opened_take_says_in_its_hover_that_the_clock_is_unknown() {
    let base = folder("stopped");
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 40.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let words = |app: &TimegrapherApp| {
        let r = app.shown_on_cards().expect("a reading");
        app.with_clock_words(r.rate_s_per_day, &r.caveats, String::new())
    };
    let unknown = "clock hasn't been measured";
    let stopped = stopped_listened(&base, &audio, |_| {});
    assert!(stopped.clock_note().is_none());
    // Its own clock log, too short to measure the card, says so already.
    let said = words(&stopped);
    assert!(said.contains("stays on the sound card's clock"), "{said}");
    assert!(!said.contains(unknown), "{said}");
    let mut opened = opened_recording(&base, "opened.wav", 40.0);
    assert!(opened.clock_note().is_none());
    assert!(words(&opened).contains(unknown), "{}", words(&opened));
    opened.put_take_clock(Some(fixed(20.0)), None);
    assert!(!words(&opened).contains(unknown));
    let mut heard = synthetic(40.0, 5.0);
    listens(&mut heard, ("A Mic", &base), Some(NO_LINES), (40.0, None));
    assert!(
        !words(&heard).contains(unknown),
        "the chip says it while listening"
    );
    // Stopped and not read yet, the wait for its USB lines says it.
    let unread = synthetic(12.0, 5.0);
    let said = words(&unread);
    assert!(said.contains("For now this rate is on"), "{said}");
    assert!(!said.contains(unknown), "{said}");
    let _ = std::fs::remove_dir_all(base);
}

/// A click on the chip opens its popup, and Keep there keeps this tab's
/// microphone's clock, not another station's. Run in a child process with
/// its own config folder, so no real clock store is touched.
#[test]
fn keep_in_the_popup_keeps_this_stations_clock() {
    const MARKER: &str = "TIMEGRAPHER_CLOCK_NOTE_KEEP_TEST_CHILD";
    if std::env::var_os(MARKER).is_none() {
        let root = folder("keep-config");
        std::fs::create_dir_all(&root).unwrap();
        let name = "keep_in_the_popup_keeps_this_stations_clock";
        let module = module_path!().split_once("::").unwrap().1;
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{module}::{name}"), "--nocapture"])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{out}\n{err}");
        assert!(out.contains("1 passed"));
        return;
    }
    let base = folder("keep");
    let ctx = themed();
    // Off every standard rate: a limit that stays on the card after Keep.
    let mut app = synthetic(40.0, -2174.4);
    app.bench.panes_view.readings_pinned = true;
    let fit = |ppm| (1260.0, Some(fixed(ppm)));
    listens(&mut app, ("A Mic", &base), Some(NO_LINES), fit(115.9));
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.with_bench(1, |a| {
        a.reset_session(48_000, "other".into());
        listens(a, ("B Mic", &base), Some(NO_LINES), fit(20.0));
    });
    let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(2560.0, 1440.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    let at = |out: &egui::FullOutput, words: &str| {
        let mut texts = out.shapes.iter().filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).center())
            }
            _ => None,
        });
        texts.next_back()
    };
    let click = |app: &mut TimegrapherApp, pos: egui::Pos2| {
        let _ = frame(app, vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            let button = egui::PointerButton::Primary;
            let modifiers = Default::default();
            let e = egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers,
            };
            let _ = frame(app, vec![e]);
        }
        let _ = frame(app, vec![]);
        frame(app, vec![])
    };
    for _ in 0..3 {
        let _ = frame(&mut app, vec![]);
    }
    let out = frame(&mut app, vec![]);
    let chip = at(&out, &format!("{READY} +1")).unwrap_or_else(|| panic!("{}", painted_text(&out)));
    let out = click(&mut app, chip);
    assert!(
        app.bench.recording.clock.is_none(),
        "the chip keeps nothing"
    );
    let keep = at(&out, "Keep").unwrap_or_else(|| panic!("{}", painted_text(&out)));
    let out = click(&mut app, keep);
    let ppm = |c: &Option<clockstore::DeviceClock>| c.as_ref().map(|c| c.ppm);
    assert_eq!(ppm(&app.bench.recording.clock), Some(115.9));
    assert!(!painted_text(&out).contains(READY), "the note is gone");
    assert!(!egui::Popup::is_any_open(&ctx), "Keep closes the popup");
    let store = clockstore::ClockStore::load().expect("readable");
    let names: Vec<&str> = store.devices.iter().map(|d| d.device.as_str()).collect();
    assert_eq!(names, ["A Mic"]);
    app.with_bench(1, |a| assert!(a.bench.recording.clock.is_none()));
    let _ = std::fs::remove_dir_all(base);
}

/// A click on the chip shows the Rate card's other limits, why USB lines
/// read are not used and how far the timing has got, one popup for all.
#[test]
fn the_popup_says_the_limits_the_lines_and_the_time_heard() {
    let base = folder("popup");
    let ctx = themed();
    let mut app = synthetic(12.0, 5.0);
    app.bench.panes_view.readings_pinned = true;
    let clock = lines(151.1);
    let timing = timegrapher_core::clock::Timing {
        ppm: 9.3,
        ppm_sd: 0.5,
        points: 300,
        span_s: 300.0,
    };
    let not_used = clock.not_used_text(Some(&timing)).expect("not used");
    let usb = LiveClock::Implausible {
        clock,
        over_s: MAX_DURATION_S,
    };
    listens(&mut app, ("A Mic", &base), Some(usb), (360.0, None));
    let heard = app.bench.recording.live_usb.as_mut().unwrap();
    heard.timed(timing);
    let note = app.clock_note().expect("a note");
    let limits = [("9 s of beats".to_string(), "Few beats.".to_string())];
    let shown = |pointer: &[egui::Event]| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(800.0, 600.0),
            )),
            events: pointer.to_vec(),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let clock = Some(&note);
                CardChip {
                    limits: &limits,
                    clock,
                }
                .draw(ui, "Chip", "Rate", 200.0);
            });
        });
        painted_text(&out)
    };
    let pos = egui::pos2(20.0, 16.0);
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = shown(&[]);
    let _ = shown(&[egui::Event::PointerMoved(pos)]);
    let _ = shown(&[button(true)]);
    let _ = shown(&[button(false)]);
    let _ = shown(&[]);
    let text = shown(&[]);
    for want in ["Few beats.", MEASURING, &not_used, "6 min of 20 min heard"] {
        assert!(text.contains(want), "{want}: {text}");
    }
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(base);
}

/// On the narrowest card Keep takes the trend's place, and a clock still
/// being timed leaves the trend where it is.
#[test]
fn keep_takes_the_trends_place_on_a_narrow_card() {
    let base = folder("trend");
    let ctx = themed();
    for (fit, trend) in [(None, true), (Some(fixed(115.9)), false)] {
        let mut app = synthetic(40.0, 5.0);
        app.bench.panes_view.readings_pinned = true;
        listens(&mut app, ("A Mic", &base), Some(NO_LINES), (360.0, fit));
        let mut out = None;
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(800.0, 800.0),
                )),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| app.panels(ctx)));
        }
        let out = out.unwrap();
        let rate = theme::LIGHT.trace_rate;
        let ends = out.shapes.iter().filter(|c| {
            matches!(&c.shape, egui::Shape::Circle(e)
                if e.radius == 2.5 && e.center.y < 160.0
                    && [rate, theme::DARK.trace_rate].contains(&e.fill))
        });
        assert_eq!(ends.count() > 0, trend, "{trend}");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// On Windows a microphone's clock shows only as a block more now and then,
/// so its timing says it needs 70 minutes, not 20 (#4769).
#[test]
fn a_windows_microphone_is_timed_for_longer() {
    let base = folder("paced");
    for (id, needed_s, short) in [
        ("alsa:hw:CARD=Mic,DEV=0", 1200.0, "50%"),
        ("wasapi:{0.0.1.00000000}.{a}", 4200.0, "14%"),
    ] {
        let mut app = synthetic(12.0, 5.0);
        listens(&mut app, ("A Mic", &base), Some(NO_LINES), (600.0, None));
        let t = app.bench.recording.clock_track.as_mut().unwrap();
        t.id = Some(id.into());
        t.restart(48_000);
        t.push(600 * 48_000, std::time::UNIX_EPOCH);
        assert_eq!(app.clock_timing().unwrap().needed_s, needed_s, "{id}");
        assert_eq!(app.clock_note().unwrap().short(), short, "{id}");

        // And from the moment the input opens, not only after a restart.
        use crate::app::recording::opening::HOLD_OPEN;
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        HOLD_OPEN.with(|h| h.set(true));
        app.start_microphone();
        HOLD_OPEN.with(|h| h.set(false));
        let (mut capture, _tx) = quiet_input(&base);
        capture.device_id = Some(id.into());
        app.opened_with(capture);
        assert!(app.running(), "{:?}", app.message);
        let opened = app.bench.recording.clock_track.as_ref().unwrap();
        assert_eq!(opened.tracker.needed_s(), needed_s, "{id}, just opened");
        app.stop();
    }
    let _ = std::fs::remove_dir_all(base);
}
