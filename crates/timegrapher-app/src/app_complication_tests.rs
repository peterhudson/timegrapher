//! The Complication Test and its pane (#1576): set up in the position the
//! card shows, led through Off, On, Off, and drawn with core's On less Off
//! and findings.

use super::tests::{queued_capture, synthetic_swinging, themed};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// The pane's words before a test lead with the button to press next:
/// New Test, then, once the test is set up, Start Test on the Listen card,
/// as the Positions Test's (#2184).
#[test]
fn the_intro_names_new_test_then_start_test() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let text = |app: &mut TimegrapherApp| {
        draw_at(app, Vec2::new(1280.0, 900.0))
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let before = text(&mut app);
    assert!(
        before.contains("New Test measures the watch in the position the card shows"),
        "{before}"
    );
    assert!(
        !before.contains("Start Test, on the Listen card"),
        "{before}"
    );
    // Another test set up is not this one: still New Test (Vernon 164).
    app.new_take(NewTake::Poise, false);
    let other = text(&mut app);
    assert!(
        other.contains("New Test measures the watch in the position the card shows"),
        "{other}"
    );
    app.new_take(NewTake::Complication, false);
    let set_up = text(&mut app);
    assert!(
        set_up.contains("Start Test, on the Listen card, measures the watch"),
        "{set_up}"
    );
}

/// The Watches view's Complication Test sets the take up on the Bench in
/// the card's position: its pane shows, and nothing starts until Start
/// Test.
#[test]
fn a_complication_test_is_set_up_in_the_cards_position() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.watches_view.view = View::Watches;
    app.set_position(Position::CrownUp);
    assert!(!pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::Complication
    ));
    app.new_take(NewTake::Complication, false);
    assert_eq!(app.watches_view.view, View::Bench);
    assert_eq!(app.ready_test(), Some(NewTake::Complication));
    assert!(pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::Complication
    ));
    assert_eq!(app.bench.take.position, Position::CrownUp, "the card stays");
    assert!(app.bench.test.guided.is_none() && !app.running());
    assert_eq!(NewTake::Complication.name(), "Complication Test");
}

/// The test's steps are Off, On, Off in the one position, named so on
/// its buttons and chips.
#[test]
fn the_steps_are_off_on_off_in_one_position() {
    let t = guided::Test::complication(Position::DialUp);
    assert_eq!(t.order(), [Position::DialUp; 3]);
    let codes: Vec<&str> = (0..3).map(|i| t.step_code(i)).collect();
    assert_eq!(codes, ["Off", "On", "Off"]);
    assert_eq!(t.step_name(1), "Complication On");
    assert!(
        t.kept(&guided::About::default()).is_none(),
        "no 24 hour half"
    );
}

/// Each stretch's length on a synthetic take, seconds, and when the run
/// starts.
const T0: f64 = 5.0;
const EACH: f64 = 62.0;
const SETTLE: f64 = 2.0;

/// A Complication Test run through its three stretches on a synthetic
/// take whose amplitude drops 20° and rate 10 s/d while the complication
/// is on; with its capture folder and channel.
fn measured(name: &str) -> (TimegrapherApp, std::path::PathBuf, impl Sized) {
    let base =
        std::env::temp_dir().join(format!("tg-app-complication-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let on = |t: f64| (T0 + EACH..T0 + 2.0 * EACH).contains(&t);
    let amp = move |t: f64| if on(t) { 260.0 } else { 280.0 };
    let extra = move |t: f64| if on(t) { -10.0 } else { 0.0 };
    let mut app = synthetic_swinging(T0 + 3.0 * EACH + 5.0, 4.0, amp, extra);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &base);
    let mut test = guided::Test::complication(app.bench.take.position).timed(SETTLE, EACH - SETTLE);
    let mut t = T0;
    test.tick(t);
    for i in 0..3 {
        t += EACH;
        assert_eq!(test.tick(t), guided::Phase::Turn, "stretch {i}");
        if i < 2 {
            assert!(test.advance(t).is_some());
        }
    }
    app.bench.test.guided = Some(test);
    assert!(app.test_listening());
    let ctx = egui::Context::default();
    app.guided_tick(&ctx);
    (app, base, tx)
}

/// A run measures Off, On, Off and ends by itself. Core's On less Off
/// finds the drop the take was made with, and the Copy text gives the
/// table and the findings.
#[test]
fn a_complication_test_finds_the_drop_with_it_on() {
    use timegrapher_core::complication;
    use timegrapher_core::steadiness::SeriesKind;
    let (app, base, tx) = measured("run");
    assert!(!app.guided_running(), "ended after the third");
    let kept = app.complication_test().expect("the table stays");
    let readings = kept.readings.as_ref().unwrap();
    assert_eq!(readings.len(), 3);
    let of: Vec<_> = readings.iter().map(|r| r.complication).collect();
    assert_eq!(of, complication::ORDER.map(Some));
    let m: Vec<_> = readings.iter().map(|r| r.measurement.clone()).collect();
    let amp = complication::change(SeriesKind::Amplitude, &m).unwrap();
    assert!(
        (amp.on_less_off.value + 20.0).abs() < 3.0,
        "{:?}",
        amp.on_less_off
    );
    assert!(complication::differs(amp.on_less_off));
    let rate = complication::change(SeriesKind::Rate, &m).unwrap();
    assert!(
        (rate.on_less_off.value + 10.0).abs() < 1.5,
        "{:?}",
        rate.on_less_off
    );
    let text = guided::export_text(kept, &app.guided_about(), '\t');
    assert!(
        text.contains("Stretch\tAmplitude (°)\tRate (s/d)\tBeat Error (ms)"),
        "{text}"
    );
    assert!(
        text.contains("\nOff\t") && text.contains("\nOn\t"),
        "{text}"
    );
    assert!(text.contains("\nOn less Off\t−"), "{text}");
    assert!(
        text.contains("\nAmplitude: 20 ± 1° lower with the complication on\n"),
        "{text}"
    );
    // The synthetic take's rate has no ±, so it gets no verdict either
    // way: the figure, and why (Hugh).
    assert!(
        text.contains("\nRate: −10.0 s/d, no ± yet (too few readings)\n"),
        "{text}"
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// On Auto off every standard rate, the Copy text's Beat Rate line gives
/// the rate heard, not the standard rate it was read against (#3882). The
/// first stretch's reading is given the caveat such a watch's has.
#[test]
fn a_complication_test_copies_the_beat_rate_heard_off_every_standard() {
    use timegrapher_core::{measure::Caveat, timing::OffStandard};
    let (mut app, base, tx) = measured("off-standard");
    let about = app.guided_about();
    let beat_rate = |app: &TimegrapherApp| {
        let text = guided::export_text(app.complication_test().unwrap(), &about, '\t');
        let line = text.lines().find(|l| l.starts_with("Beat Rate (bph)\t"));
        line.unwrap_or_else(|| panic!("{text}")).to_string()
    };
    assert_eq!(beat_rate(&app), "Beat Rate (bph)\t28800");
    let readings = app.bench.test.guided.as_mut().unwrap().readings.as_mut();
    let first = &mut readings.unwrap()[0];
    assert_eq!(first.bph_set, None, "on Auto");
    first
        .measurement
        .caveats
        .push(Caveat::OffStandardRate(OffStandard {
            bph_measured: 17571.0,
            bph_measured_se: None,
            below: None,
            above: None,
        }));
    assert_eq!(beat_rate(&app), "Beat Rate (bph)\tAuto, 17571 bph heard");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Complication Test heard pass by pass, as the window hears a watch,
/// on a synthetic take whose rate wanders: its stretches `each` seconds
/// after `settle`, Off then On, and Stop Test pressed `stop_s` seconds in.
/// Each row's rate the first time it is read, each as it stands just
/// before Stop, each after, and when live's template built again took
/// over (#2510). With `mask_on_end`, the take's masks change on the first
/// pass after the Off's stretch ends while its beats are not yet final
/// there, and [`Heard::unread_on_mask`] says whether the Off was still
/// unread just after.
fn heard_then_stopped(settle: f64, each: f64, stop_s: f64, mask_on_end: bool) -> Heard {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!(
        "tg-app-complication-heard-{stop_s}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    let cfg = SynthConfig {
        duration_s: stop_s + 1.0,
        rate_s_per_day: 4.0,
        snr_db: 25.0,
        ..Default::default()
    };
    let wander = |t: f64| 6.0 * (t / 7.0).sin() + 4.0 * (t / 3.1).cos();
    let audio = generate(&cfg, |_| 280.0, wander);
    app.bench.session.listen();
    let tx = queued_capture(&mut app, &base);
    let test = guided::Test::complication(app.bench.take.position).timed(settle, each);
    app.bench.test.guided = Some(test);
    let ctx = egui::Context::default();
    let rates = |t: &guided::Test| -> Vec<Option<f64>> {
        let r = t.readings_so_far().iter();
        r.map(|r| r.measurement.rate_s_per_day).collect()
    };
    let (mut first, mut read_at) = (Vec::new(), Vec::new());
    let mut unread_on_mask = None;
    // A pass every half second, as the window's; every block while a
    // mask is still to change on the Off's end.
    for (k, b) in audio.samples.chunks(960).enumerate() {
        let live = app.bench.recording.live.as_mut().unwrap();
        live.push(b);
        let (now, settled) = (live.duration_s(), live.settled_s());
        if now >= stop_s {
            break;
        }
        let masking = mask_on_end && unread_on_mask.is_none();
        if k % 25 != 24 && !masking {
            continue;
        }
        app.guided_tick(&ctx);
        // The Off measured, not yet read.
        let t = app.bench.test.guided.as_ref().unwrap();
        let waiting = t.needs_reading() && t.readings_so_far().is_empty();
        let off_end = t
            .measured(now)
            .first()
            .map(|&(_, to)| to)
            .filter(|_| waiting);
        if masking && off_end.is_some_and(|to| now >= to && settled < to) {
            app.set_masked(vec![(1.0, 2.0)]);
            let t = app.bench.test.guided.as_ref().unwrap();
            unread_on_mask = Some(t.readings_so_far().is_empty());
        }
        let t = app.bench.test.guided.as_mut().unwrap();
        let so_far = rates(t);
        if so_far.len() > first.len() {
            first.push(so_far[first.len()]);
            read_at.push(now);
        }
        // Turned on as soon as the Off is read.
        if t.step == 0 && t.tick(now) == guided::Phase::Turn && !t.needs_reading() {
            t.advance(now);
        }
    }
    let before = rates(app.bench.test.guided.as_ref().unwrap());
    let switch = app
        .bench
        .recording
        .live
        .as_ref()
        .unwrap()
        .template_switch_s();
    app.stop_test();
    let after = rates(app.bench.test.guided.as_ref().unwrap());
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
    Heard {
        first,
        read_at,
        before,
        after,
        switch,
        unread_on_mask,
    }
}

struct Heard {
    first: Vec<Option<f64>>,
    read_at: Vec<f64>,
    before: Vec<Option<f64>>,
    after: Vec<Option<f64>>,
    switch: Option<f64>,
    unread_on_mask: Option<bool>,
}

/// Rates the same to far below their shown 0.1 s/d.
fn same(a: &[Option<f64>], b: &[Option<f64>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() < 1e-6,
            (a, b) => a == b,
        })
}

/// Each row is read once its beats are final to its stretch's end, not
/// as soon as the stretch is heard: Stop reads it to the same figure
/// (#2510, where On went from +3.8 to +3.7 s/d at Stop).
#[test]
fn a_row_read_as_heard_reads_the_same_at_stop() {
    let h = heard_then_stopped(5.0, 15.0, 46.0, false);
    assert_eq!(h.switch, None, "stopped before the template is built again");
    assert_eq!(h.first.len(), 2, "Off and On read");
    assert!(
        same(&h.first, &h.before),
        "{:?} then {:?}",
        h.first,
        h.before
    );
    assert!(
        same(&h.before, &h.after),
        "{:?} then {:?}",
        h.before,
        h.after
    );
}

/// A row read before live's template built again took over is read again
/// on the beats it times, so Stop changes nothing then either (#2510).
#[test]
fn rows_read_before_the_template_is_built_again_are_read_again() {
    let h = heard_then_stopped(5.0, 15.0, 70.0, false);
    let switch = h.switch.expect("the template built again");
    assert!(
        h.read_at.iter().all(|&t| t < switch),
        "{:?} {switch}",
        h.read_at
    );
    assert!(!same(&h.first, &h.before), "the switch moved a row");
    assert!(
        same(&h.before, &h.after),
        "{:?} then {:?}",
        h.before,
        h.after
    );
}

/// A mask changed just after a stretch ends, before its beats are final
/// there, leaves its row to be read once they are, as a pass does: the
/// row then reads as Stop reads it (#2510).
#[test]
fn a_mask_changed_as_a_stretch_ends_waits_for_its_beats() {
    let h = heard_then_stopped(5.0, 15.0, 46.0, true);
    assert_eq!(h.unread_on_mask, Some(true), "read on unfinished beats");
    assert_eq!(h.first.len(), 2, "Off and On read");
    assert!(same(&h.first, &h.after), "{:?} then {:?}", h.first, h.after);
}

/// The pane after a run: the table's On less Off row, the three plots'
/// titles with core's findings, amplitude first, and the track naming the
/// stretches. The titles are the names' last showing, after the table's
/// headings.
#[test]
fn the_pane_draws_the_table_and_three_plots_amplitude_first() {
    let (mut app, base, tx) = measured("pane");
    let drawn = draw_at(&mut app, Vec2::new(1280.0, 900.0));
    let texts: Vec<&str> = drawn.iter().map(|(t, _)| t.as_str()).collect();
    assert!(texts.contains(&"On less Off"), "{texts:?}");
    let title = |name: &str| {
        drawn
            .iter()
            .rfind(|(t, _)| t == name)
            .map(|(_, r)| r.top())
            .unwrap_or_else(|| panic!("{name} in {texts:?}"))
    };
    let (a, r, b) = (title("Amplitude"), title("Rate"), title("Beat Error"));
    assert!(a < r && r < b, "amplitude first: {a} {r} {b}");
    assert!(
        texts
            .iter()
            .any(|t| t.contains("lower with the complication on")),
        "{texts:?}"
    );
    assert_eq!(
        texts.iter().filter(|t| **t == "Off").count(),
        4,
        "{texts:?}"
    );
    info_says_a_co_axials_amplitude_is_an_estimate(&mut app);
    a_hovered_stretch_gives_its_figures_in_each_title(&mut app);
    a_plot_turned_off_gives_the_others_its_room(&mut app);
    every_plot_off_leaves_the_table(&mut app);
    a_short_pane_keeps_each_plot_readable(&mut app);
    a_take_opened_again_starts_at_the_top(&mut app);
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// The pane's Info says once that a co-axial's amplitudes are estimates,
/// and a lever's never (#4286).
fn info_says_a_co_axials_amplitude_is_an_estimate(app: &mut TimegrapherApp) {
    let said = timegrapher_core::measure::COAXIAL_ESTIMATE_LONG;
    app.bench.panes_view.complication_info = true;
    for times in [0, 1] {
        let drawn = draw_at(app, Vec2::new(1280.0, 900.0));
        assert_eq!(drawn.iter().filter(|(t, _)| t == said).count(), times);
        let test = app.bench.test.guided.as_mut().unwrap();
        for r in test.readings.as_mut().unwrap() {
            let caveat = timegrapher_core::measure::Caveat::CoaxialEstimate;
            r.measurement.caveats.push(caveat);
        }
    }
    app.bench.panes_view.complication_info = false;
    let test = app.bench.test.guided.as_mut().unwrap();
    for r in test.readings.as_mut().unwrap() {
        r.measurement.caveats.pop();
    }
}

/// #1729's hover: the On row hovered in the table puts On's figure, with
/// its ±, in each plot's title; the pointer over the plots near On's
/// middle does the same.
fn a_hovered_stretch_gives_its_figures_in_each_title(app: &mut TimegrapherApp) {
    let size = Vec2::new(1280.0, 900.0);
    let figures = |drawn: &[(String, egui::Rect)]| -> Vec<String> {
        drawn
            .iter()
            .filter(|(t, _)| t.starts_with("  "))
            .map(|(t, _)| t.trim().to_string())
            .collect()
    };
    let still = draw_at(app, size);
    assert!(figures(&still).is_empty(), "no hover, no figures");
    let on = still
        .iter()
        .find(|(t, _)| t == "On")
        .map(|(_, r)| *r)
        .expect("the On row");
    let by_row = figures(&draw_hovered(app, size, on.center()));
    assert_eq!(by_row.len(), 3, "{by_row:?}");
    // The pointer moved off the row to the pane's empty corner, off the
    // table and the plots: nothing stays hovered (Vernon 198 on #2959).
    let corner = egui::pos2(5.0, size.y - 5.0);
    let off = figures(&draw_along(
        app,
        size,
        &[on.center(), on.center(), corner, corner],
    ));
    assert!(off.is_empty(), "{off:?}");
    assert!(
        by_row[0].ends_with('°') && by_row[0].contains('±'),
        "{by_row:?}"
    );
    // On's middle on the plots: its name on the track, then down a plot.
    let track = still
        .iter()
        .filter(|(t, _)| t == "On")
        .map(|(_, r)| *r)
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .expect("the track's On");
    let amp = still
        .iter()
        .rfind(|(t, _)| t == "Amplitude")
        .map(|(_, r)| *r)
        .expect("the Amplitude plot");
    let by_plot = figures(&draw_hovered(
        app,
        size,
        egui::pos2(track.left() + 30.0, amp.bottom() + 40.0),
    ));
    assert_eq!(by_plot, by_row, "the same stretch from the plots");
}

/// The Beat Error switch off: its plot goes, and the two left are taller.
fn a_plot_turned_off_gives_the_others_its_room(app: &mut TimegrapherApp) {
    let size = Vec2::new(1280.0, 900.0);
    let gap = |drawn: &[(String, egui::Rect)]| {
        let top = |name: &str| {
            drawn
                .iter()
                .rfind(|(t, _)| t == name)
                .map(|(_, r)| r.top())
                .unwrap_or_else(|| panic!("{name}"))
        };
        top("Rate") - top("Amplitude")
    };
    let three = gap(&draw_at(app, size));
    app.bench.panes_view.complication_series = [true, true, false];
    let drawn = draw_at(app, size);
    let titles = drawn.iter().filter(|(t, _)| t == "Beat Error").count();
    assert_eq!(titles, 1, "the table's heading alone");
    assert!(gap(&drawn) > three + 20.0, "{three} then {}", gap(&drawn));
    app.bench.panes_view.complication_series = [true; 3];
}

/// Every switch off (#1852): no plot, track or time axis, the table
/// and its words left; on again, the plots come back.
fn every_plot_off_leaves_the_table(app: &mut TimegrapherApp) {
    let size = Vec2::new(1280.0, 900.0);
    let count = |drawn: &[(String, egui::Rect)], name: &str| {
        drawn.iter().filter(|(t, _)| t == name).count()
    };
    let three = draw_at(app, size);
    app.bench.panes_view.complication_series = [false; 3];
    let none = draw_at(app, size);
    for name in ["Amplitude", "Rate", "Beat Error"] {
        assert_eq!(count(&none, name), 1, "{name}: the table's heading alone");
    }
    assert!(
        count(&none, "Off") < count(&three, "Off"),
        "the track's names go"
    );
    assert!(none.iter().any(|(t, _)| t == "On less Off"), "{none:?}");
    app.bench.panes_view.complication_series = [true; 3];
}

/// At 1280×600 each plot keeps its least height, the column scrolling
/// instead, and no two of the plots' tick labels touch (Hugh on #1799).
fn a_short_pane_keeps_each_plot_readable(app: &mut TimegrapherApp) {
    let drawn = draw_at(app, Vec2::new(1280.0, 600.0));
    let top = |name: &str| {
        drawn
            .iter()
            .rfind(|(t, _)| t == name)
            .map(|(_, r)| r.top())
            .unwrap_or_else(|| panic!("{name}"))
    };
    let each = top("Rate") - top("Amplitude");
    assert!(each >= 120.0, "each plot {each} pt");
    let ticks: Vec<egui::Rect> = drawn
        .iter()
        .filter(|(t, r)| {
            r.left() > 400.0
                && t.replace('\u{2212}', "-")
                    .trim_start_matches('+')
                    .parse::<f64>()
                    .is_ok()
        })
        .map(|(_, r)| *r)
        .collect();
    assert!(ticks.len() >= 6, "{drawn:?}");
    for (i, a) in ticks.iter().enumerate() {
        for b in &ticks[i + 1..] {
            assert!(!a.intersects(*b), "tick labels touch: {a:?} {b:?}");
        }
    }
}

/// Scrolled down a short pane keeps its place frame to frame, and a take
/// opened, the same one again too, starts at the top (Hugh, #1801).
fn a_take_opened_again_starts_at_the_top(app: &mut TimegrapherApp) {
    let ctx = themed();
    let size = Vec2::new(1280.0, 400.0);
    // A second a frame, so the wheel's eased scroll ends within the frames.
    let clock = std::cell::Cell::new(0.0);
    let amplitude_top = |app: &mut TimegrapherApp, wheel: f32| {
        let mut top = 0.0;
        for frame in 0..4 {
            clock.set(clock.get() + 1.0);
            let mut events = vec![egui::Event::PointerMoved(egui::pos2(900.0, 200.0))];
            if frame == 1 && wheel != 0.0 {
                events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -wheel),
                    modifiers: Default::default(),
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                time: Some(clock.get()),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.pane_tools(ui, Pane::Complication);
                    app.complication_pane(ui);
                });
            });
            top = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    // The plot's title, not the table's heading.
                    egui::Shape::Text(t) if t.galley.text() == "Amplitude" && t.pos.x > 400.0 => {
                        Some(t.galley.rect.translate(t.pos.to_vec2()).top())
                    }
                    _ => None,
                })
                .fold(f32::NEG_INFINITY, f32::max);
        }
        top
    };
    let at_top = amplitude_top(app, 0.0);
    let scrolled = amplitude_top(app, 300.0);
    assert!(
        scrolled < at_top - 50.0,
        "scrolled: {at_top} then {scrolled}"
    );
    let kept = amplitude_top(app, 0.0);
    assert!(
        (kept - scrolled).abs() < 1.0,
        "kept: {scrolled} then {kept}"
    );
    app.bench.take.rev.new_take();
    let opened = amplitude_top(app, 0.0);
    assert!(
        (opened - at_top).abs() < 1.0,
        "opened: {at_top} then {opened}"
    );
}

/// The pane drawn with the pointer at `at`, a few frames so a hover in
/// the table reaches the plots.
fn draw_hovered(app: &mut TimegrapherApp, size: Vec2, at: egui::Pos2) -> Vec<(String, egui::Rect)> {
    draw_along(app, size, &[at; 4])
}

/// The pane drawn one frame for each place in `path`, the pointer moved
/// there, in one window; the last frame's texts.
fn draw_along(
    app: &mut TimegrapherApp,
    size: Vec2,
    path: &[egui::Pos2],
) -> Vec<(String, egui::Rect)> {
    texts_of(&shapes_along(&themed(), app, size, path))
}

/// Each text in `shapes` and where it is.
fn texts_of(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// [`draw_along`] in `ctx`: all the last frame drew.
fn shapes_along(
    ctx: &egui::Context,
    app: &mut TimegrapherApp,
    size: Vec2,
    path: &[egui::Pos2],
) -> Vec<egui::epaint::ClippedShape> {
    let mut drawn = Vec::new();
    for &at in path {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events: vec![egui::Event::PointerMoved(at)],
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, Pane::Complication);
                app.complication_pane(ui);
            });
        });
        if let Ok(d) = std::env::var("SHOT_DIR") {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let back = ctx.style().visuals.window_fill;
            let svg = crate::export::svg(&out.shapes, screen, back);
            std::fs::write(format!("{d}/complication-hover-{}.svg", at.y as i32), svg).unwrap();
        }
        drawn = out.shapes;
    }
    drawn
}

/// A new lift reads an opened take's Complication stretches again
/// (#1645): each amplitude the pane shows scales with it.
fn a_new_lift_rereads_it(again: &mut TimegrapherApp) {
    // Its toolbar's Series switches and Copy are for the opened take's
    // test (Walter on #1799).
    assert!(
        again.complication_shown().is_some(),
        "the opened take's test"
    );
    let amps = |app: &TimegrapherApp| -> Vec<f64> {
        let kept = app
            .bench
            .test
            .complication_saved
            .as_ref()
            .expect("its test");
        kept.readings
            .as_ref()
            .expect("read")
            .iter()
            .map(|r| r.measurement.amplitude_deg.unwrap())
            .collect()
    };
    let was = amps(again);
    let k = 60.0 / again.bench.take.lift_deg;
    again.set_lift(60.0);
    draw_at(again, Vec2::new(1280.0, 900.0));
    let now = amps(again);
    assert_eq!(now.len(), was.len());
    for (a, b) in was.iter().zip(&now) {
        assert!((b - a * k).abs() < 0.05, "{a} then {b}");
    }
}

/// The test's stretches as read.
fn measurements(test: &guided::Test) -> Vec<timegrapher_core::session::Measurement> {
    let read = test.readings.as_ref().unwrap().iter();
    read.map(|r| r.measurement.clone()).collect()
}

/// A Complication Test saved with its take and the take opened again in
/// a fresh app (#1620): the session file says which stretch is Off and
/// which On, the stretches are read again from the sound, and the pane
/// shows the table and core's On less Off as at the end of the run.
#[test]
fn a_saved_complication_take_opened_again_shows_its_results() {
    use timegrapher_core::complication;
    use timegrapher_core::steadiness::SeriesKind;
    let base =
        std::env::temp_dir().join(format!("tg-app-complication-reopen-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let on = |t: f64| (T0 + EACH..T0 + 2.0 * EACH).contains(&t);
    let amp = move |t: f64| if on(t) { 260.0 } else { 280.0 };
    let extra = move |t: f64| if on(t) { -10.0 } else { 0.0 };
    let mut app = synthetic_swinging(0.0, 4.0, |_| 280.0, |_| 0.0);
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let cfg = SynthConfig {
        duration_s: T0 + 3.0 * EACH + 5.0,
        rate_s_per_day: 4.0,
        ..Default::default()
    };
    let audio = generate(&cfg, amp, extra);
    // A second at a time, each stamped, so the clock log can be read.
    for (k, s) in audio.samples.chunks(48_000).enumerate() {
        let block = timegrapher_core::capture::Block {
            samples: s.to_vec(),
            at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + k as u64),
        };
        let recorder = app.bench.session.recorder.as_mut().unwrap();
        recorder.write(&block).unwrap();
        app.bench.recording.live.as_mut().unwrap().push(s);
    }
    app.bench
        .recording
        .live
        .as_mut()
        .unwrap()
        .read_as_file_now();
    let tx = queued_capture(&mut app, &base);
    let mut test = guided::Test::complication(app.bench.take.position).timed(SETTLE, EACH - SETTLE);
    let mut t = T0;
    test.tick(t);
    for i in 0..3 {
        t += EACH;
        assert_eq!(test.tick(t), guided::Phase::Turn, "stretch {i}");
        if i < 2 {
            assert!(test.advance(t).is_some());
        }
    }
    app.bench.test.guided = Some(test);
    app.guided_tick(&egui::Context::default());
    let before = app.complication_test().expect("finished");
    // Copy on the test itself keeps the test's own start.
    let copied = app.complication_export(&egui::Context::default(), '\t');
    let began = format!("\nTest Began (UTC)\t{}\n", before.began_utc());
    assert!(copied.is_some_and(|t| t.contains(&began)), "{began:?}");
    let first = measurements(before);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    drop(tx);
    let text = std::fs::read_to_string(saved.join(MANIFEST)).unwrap();
    assert_eq!(text.matches("complication = \"off\"").count(), 2, "{text}");
    assert_eq!(text.matches("complication = \"on\"").count(), 1, "{text}");

    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&saved);
    let clock = Instant::now();
    while again.bench.recording.batch.is_some() && clock.elapsed().as_secs() < 300 {
        again.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(again.bench.recording.live.is_some(), "{:?}", again.message);
    assert!(again.bench.test.guided.is_none(), "no test on the Bench");
    each_stretch_is_the_takes_own(&mut again);
    copy_gives_the_takes_own_times(&mut again, &saved);
    let drawn = draw_at(&mut again, Vec2::new(1280.0, 900.0));
    let texts: Vec<&str> = drawn.iter().map(|(t, _)| t.as_str()).collect();
    assert!(texts.contains(&"On less Off"), "{texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.contains("lower with the complication on")),
        "{texts:?}"
    );
    // The same stretches read the same way as at the end of the run.
    let kept = again.bench.test.complication_saved.as_ref();
    let back = measurements(kept.expect("its test"));
    for q in [SeriesKind::Amplitude, SeriesKind::Rate] {
        let (a, b) = (
            complication::change(q, &first).unwrap().on_less_off.value,
            complication::change(q, &back).unwrap().on_less_off.value,
        );
        assert!((a - b).abs() < 0.05, "{q:?}: {a} then {b}");
    }
    session_finds_the_same(&again, &saved, &back);
    a_new_lift_rereads_it(&mut again);
    a_test_stopped_early_shows_what_it_measured(&saved, &back);
    let _ = std::fs::remove_dir_all(&base);
}

/// The same take as a test stopped before its last Off, then before its On,
/// saves it: opened again, its rows are the stretches it measured, and
/// there is no On less Off (Walter 303 on #4181).
fn a_test_stopped_early_shows_what_it_measured(
    take: &std::path::Path,
    whole: &[timegrapher_core::session::Measurement],
) {
    let (mut m, _) = read_manifest(take).unwrap().unwrap();
    for names in [&["Off", "On"][..], &["Off"]] {
        m.recordings.truncate(names.len());
        std::fs::write(take.join(MANIFEST), toml::to_string_pretty(&m).unwrap()).unwrap();
        let mut app = super::tests::reopened(take);
        let texts: Vec<String> = draw_at(&mut app, Vec2::new(1280.0, 900.0))
            .into_iter()
            .map(|(t, _)| t)
            .collect();
        let shown = app.complication_shown().expect("its rows");
        let figures = |m: &[timegrapher_core::session::Measurement]| -> Vec<_> {
            let of = |m: &timegrapher_core::session::Measurement| {
                (m.rate_s_per_day, m.amplitude_deg, m.beat_error_ms)
            };
            m.iter().map(of).collect()
        };
        let read = figures(&measurements(shown));
        assert_eq!(read, figures(&whole[..names.len()]), "{names:?}");
        for name in names {
            assert!(texts.iter().any(|t| t == name), "{name}: {texts:?}");
        }
        assert!(
            !texts.iter().any(|t| t.contains("with the complication on")),
            "{texts:?}"
        );
        let copied = app.complication_export(&egui::Context::default(), '\t');
        let copied = copied.expect("something to copy");
        assert!(!copied.contains("On less Off"), "{copied}");
    }
}

/// `session` reads each stretch by its entry, and from those the pane's
/// words, ± included (Norm 263 on #3945).
fn session_finds_the_same(
    app: &TimegrapherApp,
    take: &std::path::Path,
    pane: &[timegrapher_core::session::Measurement],
) {
    use timegrapher_core::complication;
    let (m, _) = read_manifest(take).unwrap().unwrap();
    let read: Vec<_> = timegrapher_core::take_context::measure_entries(
        take,
        &m,
        &app.entry_settings(&m),
        timegrapher_core::take::usb,
        |first| timegrapher_core::take::correction_for(&m, first, None, None),
        |_, _| {},
    )
    .into_iter()
    .map(|r| r.unwrap().measurement)
    .collect();
    for q in complication::SHOWN {
        let words =
            |m| complication::finding_text(q, complication::change(q, m).unwrap().on_less_off);
        assert_eq!(words(&read), words(pane), "{q:?}");
    }
}

/// The app set to measure 30 s, the take measured 60 s a stretch: on an
/// opened take, Each Stretch gives the take's, its stretches one by one,
/// not the time in its one position (Walter on #1843).
fn each_stretch_is_the_takes_own(again: &mut TimegrapherApp) {
    let was = again.bench.test.guided_measure_s;
    again.bench.test.guided_measure_s = 30.0;
    let drawn = draw_at(again, Vec2::new(1280.0, 900.0));
    let texts: Vec<&str> = drawn.iter().map(|(t, _)| t.as_str()).collect();
    let each = texts.iter().position(|t| *t == "Each Stretch");
    assert_eq!(
        each.and_then(|i| texts.get(i + 1)),
        Some(&"1 min"),
        "{texts:?}"
    );
    again.bench.test.guided_measure_s = was;
}

/// Copy on an opened take's test gives when it began and its settling and
/// measuring times as the take kept them, not the time it was opened and
/// the app's settings; one that kept no marks leaves out what it doesn't
/// say (#3904).
fn copy_gives_the_takes_own_times(again: &mut TimegrapherApp, take: &std::path::Path) {
    let ctx = egui::Context::default();
    // As the app opens a take.
    again.bench.recording.input = Input::File;
    again.bench.keeping.opened_path = take.display().to_string();
    let start = timegrapher_core::library::started_utc_in(take).unwrap();
    let start = timegrapher_core::full_wind::unix_of_utc(&start).unwrap();
    let began = guided::utc_of(start + T0);
    let test = again.complication_shown().unwrap();
    assert_eq!(test.began_s().map(f64::round), Some(T0), "the plots' start");
    // Its bars and the axis's end are drawn by these, not by the app's.
    assert!((test.settle_s - SETTLE).abs() < 0.1, "{}", test.settle_s);
    let each = test.measure_s;
    assert!((each - (EACH - SETTLE)).abs() < 0.1, "{each}");
    let text = again.complication_export(&ctx, '\t').unwrap();
    for line in [
        format!("\nTest Began (UTC)\t{began}\n"),
        format!("\nSettling (s)\t{SETTLE:.0}\n"),
        format!("\nMeasured (s)\t{:.0}\n", EACH - SETTLE),
    ] {
        assert!(text.contains(&line), "{line:?} in {text}");
    }
    // Settlings of different lengths have no one length to give.
    let settling = |u: &&mut (f64, f64, &str)| u.2 == guided::SETTLING;
    let unused = &mut again.bench.test.guided_unused;
    unused.iter_mut().find(settling).unwrap().1 += 3.0;
    let text = again.complication_export(&ctx, '\t').unwrap();
    assert!(!text.contains("Settling"), "{text}");
    assert!(text.contains("\nMeasured (s)\t"), "{text}");
    let unused = &mut again.bench.test.guided_unused;
    unused.iter_mut().find(settling).unwrap().1 -= 3.0;
    let test = &mut again.bench.test;
    let unused = std::mem::take(&mut test.guided_unused);
    let measured = std::mem::take(&mut test.guided_measured);
    let text = again.complication_export(&ctx, '\t').unwrap();
    assert!(!text.contains("Test Began"), "{text}");
    assert!(!text.contains("Settling"), "{text}");
    assert!(text.contains("\nMeasured (s)\t"), "{text}");
    let test = &mut again.bench.test;
    (test.guided_unused, test.guided_measured) = (unused, measured);
}

/// Between stretches the banner says to turn the complication on, and
/// its button starts the On measurement.
#[test]
fn the_banner_says_to_turn_the_complication_on() {
    let mut app = synthetic_swinging(30.0, 0.0, |_| 280.0, |_| 0.0);
    let mut test = guided::Test::complication(app.bench.take.position).timed(1.0, 5.0);
    test.tick(0.0);
    assert_eq!(test.tick(10.0), guided::Phase::Turn);
    app.bench.test.guided = Some(test);
    let drawn = draw_at(&mut app, Vec2::new(1280.0, 900.0));
    let texts: Vec<&str> = drawn.iter().map(|(t, _)| t.as_str()).collect();
    assert!(texts.contains(&"Turn the complication on"), "{texts:?}");
    assert!(texts.contains(&"Start On Measurement"), "{texts:?}");
    // Its line under the title is a sentence of its own (#2003).
    assert!(
        texts.contains(
            &"When it's on, press Start On Measurement. Until then the strip reads Not Used for \
              Complication Test."
        ),
        "{texts:?}"
    );
}

/// The pane drawn twice at `size`: each text and where it is.
fn draw_at(app: &mut TimegrapherApp, size: Vec2) -> Vec<(String, egui::Rect)> {
    let ctx = themed();
    let mut drawn = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.pane_tools(ui, Pane::Complication);
                app.complication_pane(ui);
            });
        });
        drawn = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
    }
    drawn
}

/// The watch page's New Take offers every take, each with its own
/// caption (#1634): the Complication Test's says off, on, off, and the
/// Power Reserve Test is still offered. The tests that were there keep
/// their order; the Complication Test comes last.
#[test]
fn new_take_offers_every_take_with_its_own_caption() {
    let order: Vec<NewTake> = NEW_TAKES.iter().map(|t| t.0).collect();
    assert_eq!(
        order,
        [
            NewTake::Listen,
            NewTake::Positions,
            NewTake::Poise,
            NewTake::PowerReserve,
            NewTake::Complication,
            NewTake::TestPlan
        ]
    );
    let caption = |k: NewTake| NEW_TAKES.iter().find(|t| t.0 == k).map(|t| t.3);
    assert_eq!(
        caption(NewTake::Complication),
        Some("Off, on, then off again")
    );
    assert_eq!(
        caption(NewTake::PowerReserve),
        Some("From full wind to a stop")
    );
    assert_eq!(
        caption(NewTake::TestPlan),
        Some("Several tests, one after another")
    );
    let names: Vec<(&str, &str, &str)> = NEW_TAKES.iter().map(|t| (t.1, t.2, t.3)).collect();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            watches::new_take_buttons(ui, &names, None);
        });
    });
    let drawn = format!("{:?}", out.shapes);
    for (name, _, caption) in &names {
        assert!(drawn.contains(name), "{name}");
        assert!(drawn.contains(caption), "{caption}");
    }
}

/// Which of New Take's buttons a click on `name` presses, with the page
/// `width` wide.
fn new_take_pressed(width: f32, name: &str) -> Option<usize> {
    let names: Vec<(&str, &str, &str)> = NEW_TAKES.iter().map(|t| (t.1, t.2, t.3)).collect();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 600.0));
    let mut pressed = None;
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let spacing = ui.spacing().item_spacing;
                pressed = pressed.or(watches::new_take_buttons(ui, &names, None));
                assert_eq!(ui.spacing().item_spacing, spacing, "the page's own spacing");
            });
        })
    };
    let out = frame(Vec::new());
    let at = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == name => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .expect("the button is drawn");
    let click = |down| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: down,
        modifiers: egui::Modifiers::NONE,
    };
    frame(vec![egui::Event::PointerMoved(at)]);
    frame(vec![click(true)]);
    frame(vec![click(false)]);
    pressed
}

/// A click on New Take's last button starts the last take, whether the
/// five sit in one row or wrap (#1634), and New Take leaves the page's
/// spacing as it found it.
#[test]
fn new_takes_last_button_starts_the_last_take_in_one_row_or_more() {
    let last = NEW_TAKES.len() - 1;
    for width in [1400.0, 420.0] {
        assert_eq!(
            new_take_pressed(width, NEW_TAKES[last].1),
            Some(last),
            "{width}"
        );
    }
    assert_eq!(new_take_pressed(420.0, NEW_TAKES[1].1), Some(1));
}

/// New Take's names and captions are whole at every width (#1634): at
/// the app's narrowest, 800, the watch's side has the window to itself
/// and New Take's six go three and three; at 1000, beside the list,
/// three and three; at 1280 too, six being too many for one row there
/// (A8). A side too narrow for a third of "Power Reserve Test" goes two
/// to a row, never cutting it.
#[test]
fn new_take_rows_keep_every_name_and_caption_whole() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let names = super::new_take::new_take_names();
    // The window less its margins and the scroll bar's room; from
    // WATCHES_SIDE_BY_SIDE on, less the list and its gap too.
    let side = |window: f32| {
        let inside = window - 2.0 * 12.0 - 16.0 - 8.0;
        if window - 2.0 * 12.0 >= WATCHES_SIDE_BY_SIDE {
            inside - WATCH_LIST_W - 17.0
        } else {
            inside
        }
    };
    let tiles = |side: f32| move |n: usize| (side - (n as f32 - 1.0) * 10.0) / n as f32;
    let row = |ui: &egui::Ui, window: f32| watches::new_take_row(ui, &names, tiles(side(window)));
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            // All six whole in one row at 2560 (Hugh 166, #3062).
            assert_eq!(row(ui, 2560.0), 6, "2560");
            assert_eq!(row(ui, 1280.0), 3, "1280");
            assert_eq!(row(ui, 1000.0), 3, "1000");
            assert_eq!(row(ui, 800.0), 3, "800");
            // A side too narrow for a third: two to a row.
            assert_eq!(watches::new_take_row(ui, &names, tiles(450.0)), 2, "450");
            assert!(!watches::new_take_fits(ui, &names, tiles(450.0)(3)));
        });
    });
}

/// Stop Test… names what it keeps as the test names it: the Complication
/// Test's stretches by name, with no comparison until the last Off is
/// measured; the Positions Test and Dynamic Poise keep "positions"
/// (#2384).
#[test]
fn stop_test_names_the_stretches_kept() {
    use super::positions_test::kept_so_far;
    // A test led through its first `n` steps, each measured.
    let measured = |mut t: guided::Test, n: usize| {
        let mut now = 0.0;
        t = t.timed(1.0, 2.0);
        t.tick(now);
        for i in 0..n {
            now += 3.0;
            assert_eq!(t.tick(now), guided::Phase::Turn, "step {i}");
            let _ = t.advance(now);
        }
        t
    };
    let c = |n| measured(guided::Test::complication(Position::DialUp), n);
    let last = " On less Off is worked out only once the last Off is measured.";
    assert_eq!(
        kept_so_far(&c(0), ""),
        format!("The take so far is kept, with no stretch measured yet.{last}")
    );
    assert_eq!(
        kept_so_far(&c(1), " in YM"),
        format!("The 1 stretch measured so far (Off) is kept in YM.{last}")
    );
    assert_eq!(
        kept_so_far(&c(2), " in YM"),
        format!("The 2 stretches measured so far (Off, On) are kept in YM.{last}")
    );
    assert_eq!(
        kept_so_far(&c(3), ""),
        "The 3 stretches measured so far (Off, On, Off) are kept."
    );
    let fresh: [fn() -> guided::Test; 2] = [guided::Test::new, guided::Test::poise];
    for fresh in fresh {
        let kind = fresh().kind;
        assert_eq!(
            kept_so_far(&measured(fresh(), 0), " in YM"),
            "The take so far is kept in YM, with no position measured yet.",
            "{kind:?}"
        );
        assert_eq!(
            kept_so_far(&measured(fresh(), 1), " in YM"),
            "The 1 position measured so far is kept in YM.",
            "{kind:?}"
        );
        assert_eq!(
            kept_so_far(&measured(fresh(), 2), " in YM"),
            "The 2 positions measured so far are kept in YM.",
            "{kind:?}"
        );
    }
}

/// New Test in any of the four test panes shows the readings, where the
/// Listen card's Start Test is, when View has them hidden (#2383).
#[test]
fn new_test_shows_the_start_test_it_names() {
    for kind in [
        NewTake::Positions,
        NewTake::Poise,
        NewTake::Complication,
        NewTake::PowerReserve,
    ] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.panes_view.show_readings = false;
        app.new_take(kind, false);
        assert_eq!(app.ready_test(), Some(kind));
        assert!(app.bench.panes_view.show_readings, "{kind:?}");
    }
}

/// An opened take with no clock log, of a watch losing amplitude steadily
/// and 20° lower with the complication on, paused 4 minutes before On: its
/// On less Off counts the pause, as `session`'s does (#4391). Where On's
/// unlock isn't heard, every row and On less Off are the drop's (#4392).
#[test]
fn an_opened_test_counts_a_pause_and_keeps_to_one_beat_error() {
    use timegrapher_core::complication;
    use timegrapher_core::session::BeatErrorSource::Drop;
    use timegrapher_core::steadiness::SeriesKind;
    let base =
        std::env::temp_dir().join(format!("tg-app-complication-pause-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let real = |t: f64| if t < 62.0 { t } else { t + 240.0 };
    let on = |t: f64| (62.0..127.0).contains(&t);
    let cfg = SynthConfig {
        duration_s: 190.0,
        ..Default::default()
    };
    let amp = |t: f64| 290.0 - real(t) / 10.0 - if on(t) { 20.0 } else { 0.0 };
    let sound = generate(&cfg, amp, |_| 0.0);
    timegrapher_core::audio::write_wav(&base.join("audio-001.wav"), &sound).unwrap();
    let about = serde_json::json!({"sample_rate": 48_000, "segments": ["audio-001.wav"],
        "breaks": [{"frame": 62 * 48_000, "audio_s": 62.0, "gap_s": 240.0}]});
    std::fs::write(base.join("session.json"), about.to_string()).unwrap();
    let mut text = "bph = 28800\nlift = 52\n".to_string();
    for (of, from, to) in [("off", 0, 60), ("on", 65, 125), ("off", 130, 190)] {
        text += &format!(
            "[[recording]]\nfile = \".\"\nposition = \"DU\"\nsettle_s = 0.0\n\
             start_s = {from}.0\nend_s = {to}.0\ncomplication = \"{of}\"\n"
        );
    }
    std::fs::write(base.join(MANIFEST), text).unwrap();

    let mut app = super::tests::reopened(&base);
    let _ = draw_at(&mut app, Vec2::new(1280.0, 900.0));
    let read = measurements(app.complication_shown().expect("its rows"));
    let d = complication::change(SeriesKind::Amplitude, &read).unwrap();
    assert!((d.on_less_off.value + 20.0).abs() < 1.0, "{d:?}");
    session_finds_the_same(&app, &base, &read);
    the_offs_line_ends_at_the_ring(&mut app);

    let test = app.bench.test.complication_saved.as_mut().unwrap();
    let rows = test.readings.as_mut().unwrap();
    for r in rows.iter_mut() {
        r.measurement.beat_error_ms = Some(1.43);
    }
    let on = &mut rows[1].measurement;
    (on.beat_error_unlock_ms, on.beat_error_source) = (None, Some(Drop));
    let copied = app
        .complication_export(&egui::Context::default(), '\t')
        .expect("a table");
    for row in ["Off", "On"] {
        let of = |l: &&str| l.starts_with(&format!("{row}\t"));
        assert!(copied.lines().any(|l| of(&l)), "{copied}");
        for l in copied.lines().filter(of) {
            assert!(l.ends_with("\t1.43"), "{copied}");
        }
    }
    let drawn = draw_at(&mut app, Vec2::new(1280.0, 900.0));
    let texts: Vec<&str> = drawn.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(
        texts.iter().filter(|t| **t == "1.43").count(),
        3,
        "{texts:?}"
    );
    // The first Off hovered at its beat error: the plot's title and the
    // cell's own words give the drop's, though its unlock was heard.
    let ctx = themed();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let cell = drawn.iter().find(|(t, _)| t == "1.43").unwrap().1.center();
    let hovered = shapes_along(&ctx, &mut app, Vec2::new(1280.0, 900.0), &[cell; 4]);
    let texts: Vec<String> = texts_of(&hovered).into_iter().map(|(t, _)| t).collect();
    for said in ["  1.43 ms", "Beat Error from the Drop"] {
        assert!(texts.iter().any(|t| t == said), "{said}: {texts:?}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// In each plot the dashes from the first Off lead to the ring, where On
/// would sit, a pause before On and all.
fn the_offs_line_ends_at_the_ring(app: &mut TimegrapherApp) {
    let ctx = themed();
    let quiet = theme::palette(ctx.style().visuals.dark_mode).text_secondary;
    let corner = egui::pos2(5.0, 895.0);
    let drawn = shapes_along(&ctx, app, Vec2::new(1280.0, 900.0), &[corner; 2]);
    let of = |s: &egui::Stroke| s.color == quiet;
    let rings: Vec<egui::Pos2> = (drawn.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Circle(c) if of(&c.stroke) => Some(c.center),
            _ => None,
        })
        .collect();
    assert_eq!(rings.len(), 4, "a ring in each plot, then the key's");
    for &ring in &rings[..3] {
        // No more than a gap between the last dash and the ring.
        let nearest = (drawn.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::LineSegment { points, stroke } if of(stroke) => Some(points[1]),
                _ => None,
            })
            .filter(|end| end.x <= ring.x)
            .map(|end| end.distance(ring))
            .fold(f32::INFINITY, f32::min);
        assert!(nearest < 5.0, "{nearest} from the ring at {ring:?}");
    }
}

/// A Complication Test's take in `base`, kept as a finished one is: three
/// stretches of 20 s on 5 s settles, and 0.4 s of sound after the last.
fn kept_test(base: &std::path::Path) {
    let _ = std::fs::remove_dir_all(base);
    std::fs::create_dir_all(base).unwrap();
    let cfg = SynthConfig {
        duration_s: 75.4,
        ..Default::default()
    };
    let sound = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&base.join("audio-001.wav"), &sound).unwrap();
    let mut text = "bph = 28800\nlift = 52\n".to_string();
    for (of, from) in [("off", 5), ("on", 30), ("off", 55)] {
        text += &format!(
            "[[recording]]\nfile = \".\"\nposition = \"DU\"\nsettle_s = 0.0\n\
             start_s = {from}.0\nend_s = {}.0\ncomplication = \"{of}\"\n",
            from + 20
        );
    }
    std::fs::write(base.join(MANIFEST), text).unwrap();
}

/// The last stretch masked but for a sliver, up to its end and into the
/// 0.4 s after it: the cards and the status bar's chip never say no beats
/// were heard, however few are left; with enough left to read, they do
/// not say Masked (#4420).
#[test]
fn a_last_stretch_masked_to_a_sliver_says_masked() {
    let base = std::env::temp_dir().join(format!("tg-app-4420-{}", std::process::id()));
    kept_test(&base);
    let mut app = super::tests::reopened(&base);
    let masked = timegrapher_core::measure::Wait::Masked.title();
    for average in [10.0, 30.0] {
        app.bench.take.average_s = average;
        for to in [74.3, 74.4, 74.6, 74.8, 74.95, 75.0, 75.2, 75.39] {
            app.set_masked(vec![(54.0, to)]);
            assert!(app.whole_take().is_some());
            let says = app.cards_unheard().map(|w| w.0);
            assert_eq!(says.as_ref(), Some(&masked), "{to} over {average} s");
            let chip = app.status_limits();
            assert!(chip.iter().all(|l| !l.0.contains("0 s of")), "{chip:?}");
        }
        // From the first beats left enough to read, back to 2 s of them.
        for tenths in 730..=742 {
            app.set_masked(vec![(54.0, f64::from(tenths) / 10.0)]);
            assert!(app.whole_take().is_some());
            let says = app.cards_unheard().map(|w| w.0);
            let heard = timegrapher_core::measure::Wait::NoBeatsHeard.title();
            assert!(says.is_some() && says != Some(heard), "{tenths}");
            assert!(says.as_ref() != Some(&masked), "{tenths}");
        }
        // The strip moved back to just after a mask.
        app.set_masked(vec![(35.0, 40.0)]);
        app.bench.panes_view.strip_end = Some(40.3);
        let says = app.cards_unheard().map(|w| w.0);
        assert_eq!(says.as_ref(), Some(&masked), "moved back, {average} s");
        let chip = app.status_limits();
        assert!(chip.iter().all(|l| !l.0.contains("0 s of")), "{chip:?}");
        app.bench.panes_view.strip_end = None;
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// An opened test's Each Stretch, and Measured in its copied text, follow
/// the masks at once, as an opened Positions Test's Each Position: less
/// what is masked, and with no length for a stretch masked under the 10 s
/// a reading needs (#4419).
#[test]
fn an_opened_tests_each_stretch_follows_its_masks() {
    let base = std::env::temp_dir().join(format!("tg-app-4419-each-{}", std::process::id()));
    kept_test(&base);
    let mut app = super::tests::reopened(&base);
    let ctx = egui::Context::default();
    for (masks, each, measured) in [
        (vec![], "20 s", Some("20")),
        (vec![(3.0, 9.0)], "16 to 20 s", None),
        (vec![(3.0, 9.0), (29.0, 46.0)], "16 to 20 s", None),
        (
            vec![(3.0, 9.0), (40.0, 44.0), (50.0, 59.0)],
            "16 s",
            Some("16"),
        ),
    ] {
        app.set_masked(masks.clone());
        let said = app.recorded_lengths(&ctx, guided::Kind::Complication);
        assert_eq!(said.as_deref(), Some(each), "{masks:?}");
        let _ = draw_at(&mut app, Vec2::new(1280.0, 900.0));
        let text = app.complication_export(&ctx, '\t').expect("a table");
        let line = text.lines().find_map(|l| l.strip_prefix("Measured (s)\t"));
        assert_eq!(line, measured, "{masks:?}: {text}");
    }
    let _ = std::fs::remove_dir_all(&base);
}
