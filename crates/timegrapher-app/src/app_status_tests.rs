//! The status bar, headless: notices never move the readings, the left
//! side stops short of them, a long take name ends in "…", and the take's
//! USB lines and clock log apart say so.

use super::tests::{queued_capture, save_failure_fixture, synthetic, themed};
use super::*;

#[test]
fn update_popup_keeps_download_in_place_and_opens_the_release() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let url = "https://example.org/releases/v1.0.1";
    app.updates.notice = Some(timegrapher_core::update::Release {
        version: "1.0.1".into(),
        url: url.into(),
        published_at: None,
        notes: String::new(),
    });
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 600.0));
    let mut frame = |events| {
        ctx.run(
            egui::RawInput {
                events,
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ctx| {
                egui::TopBottomPanel::bottom("status").show(ctx, |ui| app.status_bar(ui));
            },
        )
    };
    let text_rect = |out: &egui::FullOutput, text: &str| {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    let rect = t.visual_bounding_rect();
                    assert!(
                        shape.clip_rect.intersect(screen).contains_rect(rect),
                        "{text}: {rect:?}"
                    );
                    Some(rect)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {text}"))
    };
    let click = |pos| {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(pos), button(true), button(false)]
    };
    frame(vec![]);
    let link = text_rect(&frame(vec![]), "Open Timegrapher 1.0.1 Available…");
    frame(click(link.center()));
    // Let the popup measure itself and settle above the status bar.
    frame(vec![]);
    let out = frame(vec![]);
    let actions = |out: &egui::FullOutput| [text_rect(out, "Download"), text_rect(out, "Dismiss")];
    let start = actions(&out);
    for _ in 0..30 {
        assert_eq!(actions(&frame(vec![])), start);
    }
    let out = frame(click(start[0].center()));
    assert!(out.platform_output.commands.iter().any(|command| {
        matches!(command, egui::OutputCommand::OpenUrl(page) if page.url == url)
    }));
    assert!(app.updates.notice.is_none());
}

/// No banner ever pushes the window down: a crash last time, sound
/// kept from an earlier session, a newer release and an error are each
/// a word in the status bar, and the readings stay where they were.
/// The status bar repeats nothing the cards show and carries no links
/// the Help menu has.
#[test]
fn notices_sit_in_the_status_bar_and_never_move_the_readings() {
    let ctx = themed();
    let mut app = synthetic(15.0, 0.0);
    let draw = |app: &mut TimegrapherApp| {
        let mut found = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1440.0, 800.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            found.clear();
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    found.push((t.galley.text().to_string(), t.visual_bounding_rect()));
                }
            }
        }
        found
    };
    let top = |found: &[(String, egui::Rect)], text: &str| {
        found
            .iter()
            .find(|(t, _)| t == text)
            .map(|(_, r)| r.top())
            .unwrap_or_else(|| panic!("{text}: {found:?}"))
    };
    let before = draw(&mut app);
    let rate = top(&before, "Rate");
    for gone in ["Check for Updates…", "Report a Problem…", "DU dial up"] {
        assert!(!before.iter().any(|(t, _)| t == gone), "{gone}: {before:?}");
    }
    assert!(
        !before
            .iter()
            .any(|(t, _)| t.ends_with("beats per hour") || t.starts_with("Showing")),
        "{before:?}"
    );
    let crash = std::env::temp_dir().join(format!("tg-crash-{}.log", std::process::id()));
    std::fs::write(&crash, "panicked").unwrap();
    app.bench.keeping.crash = Some(crash.clone());
    app.message = Some(("The microphone couldn't be opened.".into(), true));
    let after = draw(&mut app);
    assert_eq!(top(&after, "Rate"), rate, "the readings didn't move");
    let bar = top(&after, "Closed Unexpectedly…");
    assert!(bar > 700.0, "in the status bar: {bar}");
    assert!(top(&after, "The microphone couldn't be opened.…") > 700.0);
    let _ = std::fs::remove_file(crash);
}

#[test]
fn the_status_bar_cuts_its_left_side_short_of_the_notices() {
    let ctx = themed();
    let (mut app, base) = save_failure_fixture("status-bar");
    let crash = base.join("crash.log");
    std::fs::write(&crash, "panicked").unwrap();
    app.bench.keeping.crash = Some(crash);
    // A passing message, which is cut short on the left, not a notice.
    app.message = Some((
        "Saved the take and its analysis into the watch's folder in the library".into(),
        false,
    ));
    // Listening to an input with a long name, whose words can be cut.
    app.bench.recording.source_label = "USB PnP Sound Device Analog Stereo Microphone Input".into();
    let _tx = queued_capture(&mut app, &base);
    // Every few pixels from 800 to 1000, where the passing message comes
    // and goes, and wide.
    for w in (800..=1000).step_by(4).map(|w| w as f32).chain([1280.0]) {
        let mut found = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 700.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            found.clear();
            for c in &out.shapes {
                if let egui::Shape::Text(t) = &c.shape {
                    let r = t.visual_bounding_rect().intersect(c.clip_rect);
                    if r.top() > 650.0 && r.is_positive() {
                        found.push((t.galley.text().to_string(), r));
                    }
                }
            }
        }
        // A bare "…" in the bar's small text, once the fonts are loaded.
        let small = egui::TextStyle::Small.resolve(&ctx.style());
        let bare = ctx.fonts_mut(|f| f.layout_no_wrap("…".into(), small, Color32::WHITE).size().x);
        let notices = ["Closed Unexpectedly…"];
        let edge = found
            .iter()
            .filter(|(t, _)| notices.contains(&t.as_str()))
            .map(|(_, r)| r.left())
            .fold(f32::INFINITY, f32::min);
        assert!(edge.is_finite(), "{w}: {found:?}");
        for (t, r) in found.iter().filter(|(t, _)| !notices.contains(&t.as_str())) {
            assert!(
                r.right() <= edge,
                "{w}: {t:?} {r:?} runs under the notices at {edge}"
            );
        }
        // Words with no room for any of them aren't drawn as a bare "…".
        assert!(
            !found
                .iter()
                .any(|(t, r)| t.starts_with('…') || r.width() <= bare + 1.0),
            "{w}: a bare \"…\" ({bare} px): {found:?}"
        );
        // The take's state and whether it is saved always show whole.
        for whole in ["Not saved", "Listening"] {
            assert!(
                found
                    .iter()
                    .any(|(t, _)| t == whole || t.ends_with(&format!("· {whole}"))),
                "{w}: {whole}: {found:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose name is wider than the status bar has room for beside a
/// notice ends its name in "…" and keeps its watch and state, drawn whole
/// and not clipped.
#[test]
fn a_long_take_name_ends_in_an_ellipsis() {
    let ctx = themed();
    let mut app = synthetic(15.0, 0.0);
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path =
        "a take with a name far wider than the status bar has room for at 800 by 600.wav".into();
    let crash = std::env::temp_dir().join(format!("tg-crash-name-{}.log", std::process::id()));
    std::fs::write(&crash, "panicked").unwrap();
    app.bench.keeping.crash = Some(crash.clone());
    let words = app.status_words();
    let (_, tail) = words.split_once(" · ").unwrap();
    let mut found = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(800.0, 600.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        found.clear();
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape {
                let r = t.visual_bounding_rect();
                if r.top() > 550.0 && t.galley.text().starts_with("a take with") {
                    found.push((t.galley.text().to_string(), r, r.intersect(c.clip_rect)));
                }
            }
        }
    }
    let [(text, whole, shown)] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert!(text.ends_with(&format!("… · {tail}")), "{text}");
    assert_eq!(whole, shown, "{text} is clipped");
    let _ = std::fs::remove_file(crash);
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn usb_lines_and_a_good_log_apart_say_so_in_the_status_bar() {
    // An exact log, an entry a minute for half an hour, the card
    // 20 ppm slow; USB lines 100 ppm off that, then within 5 ppm.
    let log: Vec<(f64, f64)> = (0..31)
        .map(|i| {
            let audio = f64::from(i) * 60.0;
            (audio, 1.7e9 + audio * (1.0 + 20e-6))
        })
        .collect();
    let rated = |usb: f64| {
        let mut fit = timegrapher_core::clock::ClockFit::for_rates(&log).unwrap();
        fit.rate_from_usb(usb);
        fit
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.clock_disagreement(), None, "no take open");
    app.put_take_clock(Some(rated(-120.0)), None);
    let (short, long) = app.clock_disagreement().expect("100 ppm apart");
    assert_eq!(short, "USB lines and clock log 100 ppm apart");
    assert!(
        long.contains("-120.0 ppm") && long.contains("-20.0 ± 0.1 ppm"),
        "{long}"
    );
    app.put_take_clock(Some(rated(-24.0)), None);
    assert_eq!(app.clock_disagreement(), None, "4 ppm apart");
}

/// The status bar's signal reads through core's one formatter, as
/// `doctor` does: rounded down to 0.1×, so 2.96 reads 2.9×, never 3×,
/// and a figure under the faint line never reads at it (#2358).
#[test]
fn the_signal_reads_as_doctor_reads_it() {
    use super::readouts::signal_label;
    use timegrapher_core::diagnose::signal_text;
    assert_eq!(signal_label(None), "signal —");
    assert_eq!(signal_label(Some(2.96)), "signal 2.9×");
    assert_eq!(signal_label(Some(2.3)), "signal 2.3×");
    assert_eq!(signal_label(Some(17.87)), "signal 17.8×");
    // The largest f32 under the faint line reads under it too.
    assert_eq!(signal_label(Some(2.999_999_8)), "signal 2.9×");
    for s in [0.5_f32, 2.96, 3.0, 12.34] {
        assert_eq!(
            signal_label(Some(s)),
            format!("signal {}", signal_text(f64::from(s)))
        );
    }
}

/// The bar paints [`signal_label`](super::readouts::signal_label) while
/// listening: the figure to 0.1× as `doctor` reads it, never the whole
/// × it once rounded to on its own (#2358, Trevor 108).
#[test]
fn the_status_bar_paints_the_signal_to_a_tenth() {
    use super::readouts::signal_label;
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-signal-tenth-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = synthetic(15.0, 0.0);
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running());
    let s = app.signal().expect("a signal figure");
    let out = ctx.run(super::tests::screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| app.status_facts(ui));
        });
    });
    let text = super::tests::painted_text(&out);
    let line = text
        .lines()
        .find(|l| l.starts_with("signal "))
        .unwrap_or_else(|| panic!("no signal fact: {text}"));
    assert_eq!(line, signal_label(Some(s)), "{text}");
    assert_ne!(line, format!("signal {s:.0}×"), "{text}");
    let _ = std::fs::remove_dir_all(&base);
}

/// The signal "?" says what the bar's figure does (#2545): noise alone
/// reads under `live::MIN_SNR`, a watch over it counts beats, and one
/// under it counts beats only where its timing over
/// `measure::SHORT_SPAN_S` looks like a watch's (#2696): at about 3× it
/// does, at about 1.6× no beat is counted at any reading. The real empty
/// stand is in `app_corpus_tests`.
#[test]
fn the_signal_help_holds_for_noise_and_the_floor() {
    use timegrapher_core::live::MIN_SNR;
    use timegrapher_core::synth::{generate, Rng, SynthConfig};
    let fs = 48_000;
    let mut rng = Rng::new(3);
    let noise: Vec<f32> = (0..fs * 20).map(|_| (0.05 * rng.normal()) as f32).collect();
    for (x, beats) in super::tests::signal_every(&noise, fs, 2) {
        assert!(x < MIN_SNR && beats == 0, "noise: {x}× {beats} beats");
    }
    let watch = |snr_db, duration_s, seed| {
        let cfg = SynthConfig {
            duration_s,
            snr_db,
            seed,
            ..Default::default()
        };
        generate(&cfg, |_| 270.0, |_| 0.0).samples
    };
    for seed in [1, 2] {
        // About 1.6×: no beat counted at any reading out to 60 s.
        let read = super::tests::signal_every(&watch(7.0, 60.0, seed), fs, 2);
        assert!(
            read.iter().all(|&(x, b)| x < MIN_SNR && b == 0),
            "seed {seed}: {read:?}"
        );
        // About 3.1×, under the floor but heard by its timing: beats
        // counted by 15 s.
        let read = super::tests::signal_every(&watch(14.0, 20.0, seed), fs, 15);
        assert!(
            read.iter().all(|&(x, _)| x < MIN_SNR),
            "seed {seed}: {read:?}"
        );
        assert!(read.iter().any(|&(_, b)| b > 0), "seed {seed}: {read:?}");
        // About 5.2×: beats counted by 15 s.
        let read = super::tests::signal_every(&watch(19.0, 20.0, seed), fs, 15);
        assert!(read.iter().any(|&(_, b)| b > 0), "seed {seed}: {read:?}");
    }
}

/// While the Watches list's takes are being read from their sound, which
/// Move Watches… waits for, the status bar says how many are left, and
/// the fact goes once they are read (#2637).
#[test]
fn the_status_bar_says_while_watches_takes_are_read() {
    let ctx = themed();
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let facts = |app: &TimegrapherApp| {
        let out = ctx.run(super::tests::screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| app.status_facts(ui));
            });
        });
        super::tests::painted_text(&out)
    };
    let fact = "Reading takes for the Watches list";
    assert!(!facts(&app).contains(fact), "nothing is being read");
    let take = std::env::temp_dir()
        .join("tg-watches-reading-fact")
        .join("t");
    app.watches_view.take_readings.set_now(Some(take));
    let text = facts(&app);
    let line = text.lines().find(|l| l.starts_with(fact));
    assert_eq!(
        line,
        Some("Reading takes for the Watches list: 1 left"),
        "{text}"
    );
    app.watches_view.take_readings.set_now(None);
    let text = facts(&app);
    assert!(!text.contains(fact), "{text}");
}

/// What Show the Record shows and Make a Report… copies has this
/// computer's home folder taken out: the issue it is pasted into is
/// public (#3411).
#[test]
fn a_crash_record_is_shown_and_copied_without_the_home_folder() {
    let mut here = timegrapher_core::redact::Redactor::from_env();
    let home = here.home.pop().expect("a home folder");
    assert!(home.len() > 1, "{home}");
    let crash = std::env::temp_dir().join(format!("tg-crash-home-{}.txt", std::process::id()));
    std::fs::write(&crash, format!("couldn't read {home}/Takes/a.flac")).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.keeping.crash = Some(crash.clone());
    app.bench.keeping.crash_shown = true;
    let ctx = themed();
    let mut at = egui::Pos2::ZERO;
    let mut copied = None;
    let mut hint = false;
    for frame in 0..10 {
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let events = match frame {
            3 => vec![egui::Event::PointerMoved(at)],
            9 => vec![press(true), press(false)],
            _ => Vec::new(),
        };
        let input = egui::RawInput {
            time: Some(f64::from(frame)),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.crash_notice(ui));
        });
        let texts: Vec<_> = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()).center(),
                )),
                _ => None,
            })
            .collect();
        if frame == 2 {
            let shown = |w: &str| texts.iter().find(|t| t.0.contains(w));
            assert!(shown("~/Takes/a.flac").is_some(), "{texts:?}");
            assert!(shown(&home).is_none(), "{texts:?}");
            at = shown("Make a Report…").expect("the button").1;
        }
        hint |= texts.iter().any(|t| {
            t.0 == "Copy the crash record, without your user and computer names, and open a new \
                    bug report on GitHub to paste it into. Bug reports are public: read it before \
                    you submit it."
        });
        copied = copied.or_else(|| {
            (out.platform_output.commands.iter()).find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t.clone()),
                _ => None,
            })
        });
    }
    assert!(hint, "Make a Report…'s hover");
    assert_eq!(copied.as_deref(), Some("couldn't read ~/Takes/a.flac"));
    assert!(app.bench.keeping.crash.is_none(), "not offered again");
    let _ = std::fs::remove_file(crash.with_extension("seen.txt"));
}

/// Show the Record opens the crash record under the notice's buttons,
/// which still work: pressed there, Hide the Record hides it (#3595).
#[test]
fn a_crash_record_shown_leaves_the_buttons_clear() {
    let crash = std::env::temp_dir().join(format!("tg-crash-clear-{}.txt", std::process::id()));
    let lines: Vec<String> = (0..60).map(|i| format!("record line {i}")).collect();
    std::fs::write(&crash, lines.join("\n")).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.keeping.crash = Some(crash.clone());
    let ctx = themed();
    let mut time = 0.0;
    // A few frames, the first pressing `at`: the words drawn in the last,
    // each with the part of it that shows.
    let mut draw = |app: &mut TimegrapherApp, at: Option<egui::Pos2>| {
        let mut found: Vec<(String, egui::Rect)> = Vec::new();
        for frame in 0..4 {
            time += 0.5;
            let mut events = Vec::new();
            if let (Some(pos), 0) = (at, frame) {
                events.push(egui::Event::PointerMoved(pos));
                events.extend([true, false].map(|pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }));
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280.0, 800.0),
                )),
                time: Some(time),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.panels(ctx));
            found = (out.shapes.iter())
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_string(),
                        t.visual_bounding_rect().intersect(c.clip_rect),
                    )),
                    _ => None,
                })
                .collect();
        }
        found
    };
    let at = |found: &[(String, egui::Rect)], text: &str| {
        (found.iter().find(|(t, _)| t.starts_with(text)))
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("{text}: {found:?}"))
    };
    let bar = at(&draw(&mut app, None), "Closed Unexpectedly…").center();
    let notice = draw(&mut app, Some(bar));
    let shown = draw(&mut app, Some(at(&notice, "Show the Record").center()));
    let record = at(&shown, "record line 0");
    assert!(record.height() > 100.0, "{record:?}");
    let hide = at(&shown, "Hide the Record");
    for button in ["Dismiss", "Hide the Record", "Make a Report…"] {
        let b = at(&shown, button);
        assert!(b.bottom() < record.top(), "{button} {b:?} on {record:?}");
    }
    let hidden = draw(&mut app, Some(hide.center()));
    assert!(!hidden.iter().any(|(t, _)| t.starts_with("record line")));
    at(&hidden, "Show the Record");
    let _ = std::fs::remove_file(crash);
}
