//! The Calibre card's Beat Rate as a field like Lift (#2224, Hugh 124 and
//! Norm 149 on #2223): a rate typed is read by core, refused never
//! clamped, and read at as a rate picked is.

use super::tests::themed;
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// Core's refusal, as the status bar gives it: 48 characters or fewer,
/// so it is never cut there (Hugh 124 on #2950).
const REFUSED: &str = "Beat rate: a whole number, 12000 to 72000 bph";

/// One frame of the bench 1920 wide, with `events`; the texts drawn.
fn frame(app: &mut TimegrapherApp, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<String> {
    app.bench.panes_view.readings_pinned = true;
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1920.0, 1000.0),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| app.panels(ctx));
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// `typed` typed into the Calibre card's Beat Rate field, then Return.
pub(super) fn type_rate(app: &mut TimegrapherApp, ctx: &egui::Context, typed: &str) {
    frame(app, ctx, vec![]);
    ctx.memory_mut(|m| m.request_focus(crate::fields::bph_field_id("bph")));
    frame(app, ctx, vec![]);
    frame(app, ctx, vec![]);
    let enter = [true, false].map(|pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    let mut events = vec![egui::Event::Text(typed.to_string())];
    events.extend(enter);
    frame(app, ctx, events);
    frame(app, ctx, vec![]);
}

/// A balance beating `sound` bph for `seconds`, heard after `typed` is
/// typed into the Beat Rate field on Auto (live: the typed rate seeds
/// the reading before any beat is heard).
fn heard_typed(sound: u32, typed: &str, seconds: f64) -> TimegrapherApp {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    type_rate(&mut app, &ctx, typed);
    let audio = generate(
        &SynthConfig {
            bph: sound,
            duration_s: seconds,
            rate_s_per_day: 0.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        live.push(b);
    }
    app.poll();
    app
}

/// A rate out of range, or not a whole number, is refused: the rate set
/// stays, the box shows it again, and the status bar says why in core's
/// words. A rate in range is taken, and the box reads it (Hugh 124).
#[test]
fn a_refused_rate_keeps_the_rate_and_says_why() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(18_000);
    app.reset_session(48000, "syn".into());
    assert!(REFUSED.chars().count() <= 48);
    assert_eq!(readouts::error_short(REFUSED), format!("{REFUSED}…"));
    for typed in ["11999", "72001", "17570.5", "abc", "80000"] {
        app.message = None;
        type_rate(&mut app, &ctx, typed);
        assert_eq!(app.bench.take.bph, Some(18_000), "{typed}");
        assert_eq!(app.message, Some((REFUSED.to_string(), true)), "{typed}");
        let texts = frame(&mut app, &ctx, vec![]);
        assert!(texts.iter().any(|t| t == "18000 bph"), "{typed}: {texts:?}");
        // The status bar shows the words whole, its "…" opening the
        // message (Hugh 124 on #2950).
        let shown = format!("{REFUSED}…");
        assert!(texts.contains(&shown), "{typed}: {texts:?}");
    }
    type_rate(&mut app, &ctx, "17570");
    assert_eq!(app.bench.take.bph, Some(17_570));
    let texts = frame(&mut app, &ctx, vec![]);
    assert!(texts.iter().any(|t| t == "17570 bph"), "{texts:?}");
}

/// A 17,570 balance read at 17,570 typed reads 0.0 s/d, at 17,571 −4.9
/// s/d, and its amplitude and beat error don't move (Norm 149 on #2223,
/// step 5 point 2).
#[test]
fn a_typed_rate_reads_the_balance_at_it() {
    let read = |typed: &str| {
        let app = heard_typed(17_570, typed, 60.0);
        assert_eq!(app.bench.take.bph, typed.parse().ok());
        app.card_reading().expect("a reading")
    };
    let at = read("17570");
    let off = read("17571");
    let s =
        |r: &LiveReading| timegrapher_core::figure_text::signed_text(r.rate_s_per_day.unwrap(), 1);
    assert_eq!(s(&at), "0.0", "{at:?}");
    assert_eq!(s(&off), "-4.9", "{off:?}");
    let a = |r: &LiveReading| {
        format!(
            "{:.0} {:.1}",
            r.amplitude_deg.unwrap(),
            r.beat_error_ms.unwrap()
        )
    };
    assert_eq!(a(&at), a(&off));
}

/// Live at 28,800, typed 17,570, then 28,800 typed back: the reading
/// from before comes back whole, at the standard rate (Norm 149, step 5
/// point 5).
#[test]
fn back_to_a_standard_rate_typed_reads_as_before() {
    let ctx = themed();
    let mut app = heard_typed(28_800, "28800", 30.0);
    let first = app.card_reading().expect("a reading");
    assert_eq!(first.bph_set, Some(28_800));
    type_rate(&mut app, &ctx, "17570");
    assert_eq!(app.bench.take.bph, Some(17_570));
    type_rate(&mut app, &ctx, "28800");
    app.poll();
    let again = app.card_reading().expect("a reading");
    assert_eq!(
        (
            again.bph_set,
            again.rate_s_per_day,
            again.amplitude_deg,
            again.beat_error_ms
        ),
        (
            first.bph_set,
            first.rate_s_per_day,
            first.amplitude_deg,
            first.beat_error_ms
        )
    );
}

/// A take of `sound` bph written with `session` (its `session.toml` top
/// lines), opened and read whole.
fn opened(sound: u32, session: &str, name: &str) -> (TimegrapherApp, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("tg-typed-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            bph: sound,
            duration_s: 30.0,
            rate_s_per_day: 0.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&base.join("take.wav"), &audio).unwrap();
    std::fs::write(
        base.join("session.toml"),
        format!("{session}[[recording]]\nfile = 'take.wav'\nposition = 'DU'\n"),
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.open_recording(&base, false);
    read_whole(&mut app);
    (app, base)
}

/// Wait for the take on show to be read whole.
fn read_whole(app: &mut TimegrapherApp) {
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
}

/// A take opened on Auto, set to its own rate typed, then Auto again:
/// the app reads an opened take whole again at each rate, so back on
/// Auto it gives its first reading exactly (Norm 149, step 5 point 4).
/// That re-read never reaches the live round trip #2452 broke; core's
/// `an_opened_take_set_to_its_rate_and_back_to_auto_keeps_its_beats`
/// proves that fix (Vernon 195 on #2950).
#[test]
fn an_opened_take_typed_its_rate_and_back_to_auto_reads_as_before() {
    let ctx = themed();
    let (mut app, base) = opened(28_800, "", "auto");
    let figures = |r: LiveReading| (r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms);
    let first = app.card_reading().expect("a reading");
    assert!(first.rate_s_per_day.is_some(), "{first:?}");
    assert_eq!(first.bph_set, None);
    type_rate(&mut app, &ctx, "28800");
    read_whole(&mut app);
    assert_eq!(app.bench.take.bph, Some(28_800));
    assert!(app.card_reading().and_then(|r| r.rate_s_per_day).is_some());
    app.change_bph(None);
    read_whole(&mut app);
    let again = app.card_reading().expect("a reading");
    assert_eq!(again.bph_set, None);
    assert_eq!(figures(again), figures(first));
    let _ = std::fs::remove_dir_all(&base);
}

/// A take saved at 17,570 typed reads the same when opened: 0.0 s/d,
/// at the rate set (Norm 149, step 5 point 6).
#[test]
fn a_take_at_a_typed_rate_opens_at_it() {
    let (app, base) = opened(17_570, "bph = 17570\n\n", "typed");
    assert_eq!(app.bench.take.bph, Some(17_570));
    let r = app.card_reading().expect("a reading");
    assert_eq!(r.bph_set, Some(17_570));
    let rate = timegrapher_core::figure_text::signed_text(r.rate_s_per_day.unwrap(), 1);
    assert_eq!(rate, "0.0", "{r:?}");
    let live = heard_typed(17_570, "17570", 30.0).card_reading().unwrap();
    let a = |r: &LiveReading| format!("{:.0}", r.amplitude_deg.unwrap());
    assert_eq!(a(&r), a(&live));
    let _ = std::fs::remove_dir_all(&base);
}

/// A Calibre card too narrow for the Beat Rate field: the rate heads the
/// Calibre menu, and a rate typed earlier heads its rates, ticked (Hugh
/// 124 on #2224; Vernon 195 on #2950).
#[test]
fn a_narrow_cards_menu_heads_with_the_rate_typed() {
    let ctx = themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(17_570);
    app.reset_session(48000, "syn".into());
    let at = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        app.bench.panes_view.readings_pinned = true;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(800.0, 1000.0),
            )),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let find = |texts: &[(String, egui::Rect)], words: &str| {
        texts
            .iter()
            .find(|t| t.0 == words)
            .map(|t| t.1)
            .unwrap_or_else(|| panic!("{words}: {texts:?}"))
    };
    let click = |p: egui::Pos2| {
        vec![
            egui::Event::PointerMoved(p),
            egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    };
    at(&mut app, vec![]);
    let texts = at(&mut app, vec![]);
    assert!(
        !texts.iter().any(|t| t.0 == "17570 bph"),
        "no Beat Rate field at 800: {texts:?}"
    );
    let calibre = find(&texts, "Not Set");
    at(&mut app, click(calibre.center()));
    at(&mut app, vec![]);
    let texts = at(&mut app, vec![]);
    let row = find(&texts, "Beat Rate: 17570 bph");
    let mut texts = Vec::new();
    for _ in 0..4 {
        texts = at(&mut app, vec![egui::Event::PointerMoved(row.center())]);
    }
    let typed = find(&texts, "✓ 17570 bph");
    let auto = find(&texts, "Auto: found from the beats");
    assert!(typed.top() < auto.top(), "first: {typed:?} {auto:?}");
    // One rate ticked: the one typed (the calibre list ticks Not Set).
    let rates = |t: &&(String, egui::Rect)| t.0.ends_with(" bph") || t.0.starts_with("✓ Auto");
    let ticked: Vec<_> = texts
        .iter()
        .filter(rates)
        .filter(|t| t.0.starts_with('✓'))
        .collect();
    assert_eq!(ticked.len(), 1, "{ticked:?}");
}

/// A balance off every standard rate heard on Auto for `seconds`: the
/// Beat Rate box's words then read "Auto … heard".
fn heard_on_auto(seconds: f64) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    let audio = generate(
        &SynthConfig {
            bph: 17_570,
            duration_s: seconds,
            rate_s_per_day: 0.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        live.push(b);
    }
    app.poll();
    app
}

/// The Calibre card's rate words in a controls row `w` wide.
fn rate_words_at(app: &TimegrapherApp, w: f32) -> Option<String> {
    let ctx = themed();
    let mut words = None;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.allocate_ui(Vec2::new(w, 30.0), |ui| {
                ui.set_max_width(w);
                words = app.rate_words_here(ui);
            });
        });
    });
    words
}

/// Lift keeps the room for its value first, then the Beat Rate box takes
/// its longest words that fit: `Auto 17571 heard`, else `17571 heard`,
/// else the card's narrow form (Hugh 124 on #2952). Every other kind of
/// rate has one form: shown, or the narrow form (Hugh 132 on #2979).
#[test]
fn the_rate_box_steps_its_words_down_beside_the_lift() {
    let app = heard_on_auto(20.0);
    let full = app.bph_shown(app.auto_rate());
    assert!(
        full.starts_with("Auto ") && full.ends_with(" heard"),
        "{full}"
    );
    let short = full.trim_start_matches("Auto ").to_string();
    // The Calibre card's roomy controls row.
    let row = CALIBRE_ROOMY_W - 2.0 * 16.0;
    assert_eq!(rate_words_at(&app, 400.0), Some(full.clone()));
    assert_eq!(rate_words_at(&app, row), Some(short.clone()));
    assert_eq!(rate_words_at(&app, 150.0), None);
    // Every other kind of rate keeps its one form at every width it
    // shows, else the narrow form: never a bare figure (Hugh 132 on #2979).
    let found = heard_found(28_800);
    let kinds = [
        (TimegrapherApp::with_devices(Vec::new(), None), "Auto"),
        (found, "Auto 28800"),
        (set_to(18_000), "18000 bph"),
        (set_to(17_570), "17570 bph"),
    ];
    for (app, words) in kinds {
        assert_eq!(app.bph_shown(app.auto_rate()), words);
        for w in (150..=420).step_by(1).map(|w| w as f32) {
            let at = rate_words_at(&app, w);
            assert!(
                at.is_none() || at.as_deref() == Some(words),
                "{words} at {w}: {at:?}"
            );
        }
        assert_eq!(rate_words_at(&app, 400.0).as_deref(), Some(words));
    }
    // The heard rate's forms, in order, as the row narrows.
    let mut seen: Vec<Option<String>> = Vec::new();
    for w in (150..=420).rev().map(|w| w as f32) {
        let at = rate_words_at(&app, w);
        if seen.last() != Some(&at) {
            seen.push(at);
        }
    }
    assert_eq!(seen, [Some(full), Some(short), None]);
}

/// A live take on Auto locked on a standard rate `bph`.
fn heard_found(bph: u32) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    let audio = generate(
        &SynthConfig {
            bph,
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        live.push(b);
    }
    app.poll();
    app
}

/// An app with the beat rate set to `bph`.
fn set_to(bph: u32) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(bph);
    app
}

/// On the Bench at 1920, the Calibre card shows the lift's value and the
/// rate's short words side by side, neither cut; at 800 the rate heads
/// the Calibre menu in full (Hugh 124 on #2952).
#[test]
fn the_lift_keeps_its_value_beside_a_rate_heard() {
    let ctx = themed();
    let mut app = heard_on_auto(20.0);
    let full = app.bph_shown(app.auto_rate());
    let short = full.trim_start_matches("Auto ").to_string();
    let texts = |app: &mut TimegrapherApp, w: f32, events: Vec<egui::Event>| {
        app.bench.panes_view.readings_pinned = true;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 1000.0),
            )),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| app.panels(ctx));
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let find = |t: &[(String, egui::Rect)], words: &str| {
        t.iter()
            .find(|x| x.0 == words)
            .map(|x| x.1)
            .unwrap_or_else(|| panic!("{words}: {t:?}"))
    };
    texts(&mut app, 1920.0, vec![]);
    let t = texts(&mut app, 1920.0, vec![]);
    let lift = find(&t, "52°");
    let rate = find(&t, &short);
    assert!(!t.iter().any(|x| x.0 == full), "{t:?}");
    let label = find(&t, "Lift");
    // One row: the lift's value, then the rate's words.
    assert!(
        (lift.center().y - rate.center().y).abs() < 1.0,
        "{lift:?} {rate:?}"
    );
    assert!(
        label.right() < lift.left() && lift.right() < rate.left(),
        "{label:?} {lift:?} {rate:?}"
    );
    // The rate's words end short of its ▾: the row starts 10 left of
    // "Lift" and is the roomy card's, the ▾ its last 24.
    let arrow = label.left() - 10.0 + CALIBRE_ROOMY_W - 2.0 * 16.0 - 24.0;
    assert!(rate.right() <= arrow, "{rate:?} ends past {arrow}");
    // At 800 the card is narrow: Lift keeps the row, the rate heads the
    // Calibre menu.
    texts(&mut app, 800.0, vec![]);
    let t = texts(&mut app, 800.0, vec![]);
    find(&t, "52°");
    assert!(!t.iter().any(|x| x.0 == short), "{t:?}");
    let at = find(&t, "Not Set").center();
    let click = vec![
        egui::Event::PointerMoved(at),
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ];
    texts(&mut app, 800.0, click);
    texts(&mut app, 800.0, vec![]);
    let t = texts(&mut app, 800.0, vec![]);
    find(&t, &format!("Beat Rate: Auto, {short}"));
}

/// The Beat Rate box's hover names a rate heard off every standard rate
/// as the take reads it, since the box may drop "Auto" (Hugh 124 on
/// #2952); "nearest standard rate" stays for a rate found (Walter 169 on
/// #2979).
#[test]
fn the_rate_boxs_hover_names_the_rate_heard() {
    let app = heard_on_auto(20.0);
    let hint = app.bph_hint();
    let read = app.read_on_auto_words().expect("on Auto");
    assert!(read.contains("17570 bph heard"), "{read}");
    assert!(hint.starts_with(&read), "{hint}");
    assert!(
        hint.contains("Type a rate, or pick one with ⏷, to set it."),
        "{hint}"
    );
    assert!(!hint.contains("nearest standard rate"), "{hint}");
    let found = heard_found(28_800).bph_hint();
    assert!(found.contains("nearest standard rate"), "{found}");
}

/// The beat rates in the title's menu, their box hidden for width: the
/// hover never tells the user to type in the box or press its ⏷ (#2983).
#[test]
fn the_title_menus_rates_hover_names_no_hidden_box() {
    for (mut app, starts) in [
        (
            TimegrapherApp::with_devices(Vec::new(), None),
            "Beats per hour: Auto finds it",
        ),
        (heard_found(28_800), "Beats per hour: Auto, found"),
        (heard_on_auto(20.0), "This take is read on Auto"),
        (set_to(21_600), "Beats per hour, set here"),
    ] {
        let ctx = themed();
        let mut hover = None;
        for t in 0..12 {
            let input = egui::RawInput {
                time: Some(f64::from(t) * 0.25),
                // Moved once, then still: a hover waits for that.
                events: (t == 1)
                    .then(|| egui::Event::PointerMoved(egui::pos2(30.0, 16.0)))
                    .into_iter()
                    .collect(),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.watch_line_menu(ui, true));
            });
            hover = super::tests::painted_text(&out)
                .lines()
                .find(|l| l.starts_with(starts))
                .map(str::to_string)
                .or(hover);
        }
        let hover = hover.unwrap_or_else(|| panic!("no hover: {starts}"));
        assert!(!hover.contains('⏷'), "{hover}");
        assert!(
            hover.ends_with("Pick a rate below, or widen the window to type one."),
            "{hover}"
        );
    }
}

/// Each text drawn on the Bench `w` wide, after two frames: its words,
/// where it is drawn and the clip it is drawn in.
fn bench_texts(app: &mut TimegrapherApp, w: f32) -> Vec<(String, egui::Rect, egui::Rect)> {
    let ctx = themed();
    let mut out = None;
    for _ in 0..2 {
        app.bench.panes_view.readings_pinned = true;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(w, 1000.0),
            )),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    out.expect("drawn")
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
                c.clip_rect,
            )),
            _ => None,
        })
        .collect()
}

/// A calibre that sets the beat rate, on a card too narrow for both: the
/// lift's value is drawn whole and the rate leaves the row, as before
/// (Vernon 205 on #2979). Wide, both show.
#[test]
fn a_calibres_rate_never_cuts_the_lift() {
    for code in ["2824-2", "3861"] {
        let c = timegrapher_core::calibres::find(code).expect("in the table");
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.set_calibre(c.calibre.clone());
        let lift = show_degrees(app.bench.take.lift_deg);
        let rate = format!(
            "{} bph",
            app.cal.bph(&app.bench.take.calibre).expect("its rate")
        );
        let wide = bench_texts(&mut app, 1920.0);
        let at = |t: &[(String, egui::Rect, egui::Rect)], words: &str| {
            t.iter()
                .find(|x| x.0 == words)
                .cloned()
                .unwrap_or_else(|| panic!("{code}: {words}"))
        };
        let whole = at(&wide, &lift).1.width();
        at(&wide, &rate);
        let narrow = bench_texts(&mut app, 800.0);
        let (_, value, clip) = at(&narrow, &lift);
        assert!(value.width() >= whole - 0.5, "{code}: {value:?} {whole}");
        assert!(clip.contains_rect(value), "{code}: {value:?} in {clip:?}");
        let label = at(&narrow, "Lift").1;
        assert!(
            !narrow
                .iter()
                .any(|x| x.0 == rate && x.1.top() < label.bottom() && x.1.bottom() > label.top()),
            "{code}: the rate in the lift's row"
        );
    }
}

/// The rate heard's short words are drawn whole inside their box, short
/// of the ▾: the box has no right margin of its own (Vernon 205 on
/// #2979).
#[test]
fn the_rate_heards_words_are_drawn_whole() {
    let mut app = heard_on_auto(20.0);
    let short = app
        .bph_shown(app.auto_rate())
        .trim_start_matches("Auto ")
        .to_string();
    let t = bench_texts(&mut app, 1920.0);
    let (_, words, clip) = t
        .iter()
        .find(|x| x.0 == short)
        .cloned()
        .unwrap_or_else(|| panic!("{short}: {t:?}"));
    assert!(clip.contains_rect(words), "{words:?} in {clip:?}");
}

/// Open's question over an outside take that names no beat rate, Add to a
/// Watch with only the rate left to give.
fn asked_for_a_rate(base: &Path) -> TimegrapherApp {
    let _ = std::fs::remove_dir_all(base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Alpha")).unwrap();
    let alpha = lib.find("Alpha").unwrap().watch.id.clone();
    drop(lib);
    let take = base.join("outside");
    std::fs::create_dir_all(&take).unwrap();
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 20.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&take.join("take.wav"), &audio).unwrap();
    std::fs::write(
        take.join(MANIFEST),
        "[[recording]]\nfile = 'take.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&alpha);
    app.open_picked(take);
    let a = app.bench.keeping.open_ask.as_mut().expect("asked");
    a.started = "2026-10-22 14:30".into();
    assert!(a.add);
    app
}

/// A frame of the question with `events`: its texts, each with where it is.
fn question(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Rect)> {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1000.0, 800.0),
        )),
        events,
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| app.open_ask_dialog(ctx));
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
            _ => None,
        })
        .collect()
}

/// `typed` in the question's Beat Rate, still being typed.
fn type_in_question(app: &mut TimegrapherApp, ctx: &egui::Context, typed: &str) {
    question(app, ctx, vec![]);
    ctx.memory_mut(|m| m.request_focus(crate::fields::bph_field_id("open bph")));
    question(app, ctx, vec![]);
    question(app, ctx, vec![]);
    question(app, ctx, vec![egui::Event::Text(typed.to_string())]);
}

fn enter() -> Vec<egui::Event> {
    let key = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    vec![key(true), key(false)]
}

/// A click on the words `words` of the question, as a mouse makes it: the
/// press and the release each in a frame of its own.
fn click_question(app: &mut TimegrapherApp, ctx: &egui::Context, words: &str) {
    let texts = question(app, ctx, vec![]);
    let at = texts.iter().find(|t| t.0 == words).expect(words).1.center();
    question(app, ctx, vec![egui::Event::PointerMoved(at)]);
    for pressed in [true, false] {
        let press = egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        question(app, ctx, vec![press]);
    }
}

/// A rate off the standard ones is typed where Open asks for it, and the
/// take opens at it, by Return or by the button (#2951).
#[test]
fn a_rate_typed_in_opens_question_opens_the_take_at_it() {
    for clicked in [false, true] {
        let base =
            std::env::temp_dir().join(format!("otg-open-typed-{clicked}-{}", std::process::id()));
        let mut app = asked_for_a_rate(&base);
        let ctx = themed();
        question(&mut app, &ctx, vec![]);
        let texts = question(&mut app, &ctx, vec![]);
        assert!(texts.iter().any(|t| t.0 == "Choose a Beat Rate"));
        type_in_question(&mut app, &ctx, "17570");
        if clicked {
            click_question(&mut app, &ctx, "Add and Open");
        } else {
            question(&mut app, &ctx, enter());
        }
        assert!(app.bench.keeping.open_ask.is_none(), "{:?}", app.message);
        let t = Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
        }
        assert_eq!(app.bench.take.bph, Some(17_570));
        let take = app.take_on_show().expect("opened");
        let (m, _) = read_manifest(&take).unwrap().unwrap();
        assert_eq!(m.bph, Some(17_570));
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// After a rate refused, a good one typed takes one click on the button
/// to open: its red line goes as the rate is typed, not at the press,
/// which would move the button from under the mouse.
#[test]
fn after_a_rate_refused_a_good_one_opens_in_one_click() {
    let base = std::env::temp_dir().join(format!("otg-open-again-{}", std::process::id()));
    let mut app = asked_for_a_rate(&base);
    let ctx = themed();
    type_in_question(&mut app, &ctx, "11999");
    question(&mut app, &ctx, enter());
    let texts = question(&mut app, &ctx, vec![]);
    assert!(texts.iter().any(|t| t.0 == REFUSED), "{texts:?}");
    type_in_question(&mut app, &ctx, "17570");
    click_question(&mut app, &ctx, "Add and Open");
    assert!(app.bench.keeping.open_ask.is_none(), "opened");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A rate core refuses is refused there too, never clamped: the question
/// stays open, saying why, and can't go on at the rate before it. Its ▾
/// offers no Auto, as a rate has to be given.
#[test]
fn a_rate_refused_in_opens_question_leaves_it_open() {
    let base = std::env::temp_dir().join(format!("otg-open-refused-{}", std::process::id()));
    let mut app = asked_for_a_rate(&base);
    let ctx = themed();
    for before in [None, Some(18_000)] {
        for clicked in [false, true] {
            let a = app.bench.keeping.open_ask.as_mut().unwrap();
            (a.bph, a.bph_refused) = (before, None);
            type_in_question(&mut app, &ctx, "11999");
            if clicked {
                click_question(&mut app, &ctx, "Add and Open");
            } else {
                question(&mut app, &ctx, enter());
            }
            let texts = question(&mut app, &ctx, vec![]);
            let a = app.bench.keeping.open_ask.as_ref().expect("still asked");
            assert_eq!(a.bph, None);
            assert!(texts.iter().any(|t| t.0 == REFUSED), "{texts:?}");
            assert!(texts.iter().any(|t| t.0 == "Choose a Beat Rate"));
        }
    }
    // A rate taken after it says no more of it.
    type_in_question(&mut app, &ctx, "17570");
    app.bench.keeping.open_ask.as_mut().unwrap().started.clear();
    question(&mut app, &ctx, enter());
    let texts = question(&mut app, &ctx, vec![]);
    assert!(texts.iter().any(|t| t.0 == "17570 bph"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.0 == REFUSED), "{texts:?}");
    // The ▾ at the field's right end.
    let field = texts.iter().find(|t| t.0 == "17570 bph").unwrap().1;
    let title = texts.iter().find(|t| t.0.starts_with("Open \"")).unwrap().1;
    let right = title.left() + 440.0 - 12.0;
    for (n, pressed) in [true, false].into_iter().enumerate() {
        let pos = egui::pos2(right, field.center().y);
        let press = egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let moved = (n == 0).then_some(egui::Event::PointerMoved(pos));
        question(&mut app, &ctx, moved.into_iter().chain([press]).collect());
    }
    question(&mut app, &ctx, vec![]);
    let texts = question(&mut app, &ctx, vec![]);
    assert!(texts.iter().any(|t| t.0.contains("28800 bph")), "{texts:?}");
    assert!(!texts.iter().any(|t| t.0.contains("Auto")), "{texts:?}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}
