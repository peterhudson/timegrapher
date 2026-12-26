//! The Steadiness panes, headless: where the pane goes when moved, the
//! breaks it stops at, and the series each pane keeps.

use super::tests::synthetic;
use super::*;
use timegrapher_core::heard_read::HeardRead;

#[test]
fn moving_steadiness_out_leaves_the_profile_showing() {
    let app = synthetic(40.0, 0.0);
    let mut tree = app.bench.panes_view.panes.clone();
    let steady = tree.tiles.find_pane(&Pane::SteadyReadings).unwrap();
    let sound = tree.tiles.find_pane(&Pane::Sound).unwrap();
    let tabs = tree.tiles.parent_of(steady).unwrap();
    // What a drag leaves behind: Steadiness active in the profile's
    // tab group but moved into a tab group of its own.
    if let Some(egui_tiles::Tile::Container(c)) = tree.tiles.get_mut(tabs) {
        c.remove_child(steady);
        if let egui_tiles::Container::Tabs(t) = c {
            t.active = Some(steady);
        }
    }
    let own = tree.tiles.insert_tab_tile(vec![steady]);
    let root = tree.root().unwrap();
    if let Some(egui_tiles::Tile::Container(c)) = tree.tiles.get_mut(root) {
        c.add_child(own);
    }
    repair_tabs(&mut tree);
    let Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(t))) = tree.tiles.get(tabs)
    else {
        panic!("the profile's tab group is gone");
    };
    assert_eq!(t.active, Some(sound));
}

#[test]
fn steadiness_stops_at_a_takes_breaks_with_their_gaps() {
    use timegrapher_core::breaks::Break;
    let log = BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 600.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: Vec::new(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: vec![200.0, 400.0],
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let cut = |audio_s, gap_s| Break { audio_s, gap_s };
    let breaks = |app: &TimegrapherApp| app.steady_log(log.clone(), &Default::default(), None).1;
    // Heard here: each jump, with no time.
    assert_eq!(breaks(&app), [cut(200.0, 0.0), cut(400.0, 0.0)]);
    // Opened: the take's own break keeps the 30 s its gap held, as
    // `series` reads it; the other jump has none.
    app.bench.take.take_breaks = Some(vec![cut(200.0, 30.0)]);
    assert_eq!(breaks(&app), [cut(200.0, 30.0), cut(400.0, 0.0)]);
}

/// A take with two stretches in crown right, the second settling from
/// 337 s to 377 s (ym42_CR_long's third file): the app reads them as one
/// run with the settling a hole in it (#1156).
fn two_entries_in_one_position() -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.show_log(
        super::masks_tests::long_log(0.25),
        "two entries".into(),
        vec![(0.0, Position::CrownRight), (337.0, Position::CrownRight)],
        vec![(0.0, 20.0), (337.0, 377.0)],
    );
    app
}

/// The steadiness tests and the distributions' readings leave a hole in
/// a run out and stop at both its ends, as `series` does, rather than
/// joining the run on either side of it (#1156).
#[test]
fn steadiness_leaves_a_hole_out_and_stops_at_its_ends() {
    use timegrapher_core::breaks::Break;
    let app = two_entries_in_one_position();
    let runs = app.current_runs();
    assert_eq!(runs.holes, [(337.0, 377.0)]);
    let log = steady::log_of(app.bench.recording.live.as_ref().unwrap()).unwrap();
    let (joined, breaks) = app.steady_log(log, &runs, None);
    // Joined from 20 s, the run's start: the hole is 317 s to 357 s.
    assert!(
        !joined
            .beats
            .iter()
            .any(|b| b.time > 317.0 && b.time < 357.0),
        "a beat in the hole is read"
    );
    for at in [317.0, 357.0] {
        assert!(
            breaks.contains(&Break {
                audio_s: at,
                gap_s: 0.0
            }),
            "no cut at {at}: {breaks:?}"
        );
    }
}

/// The distributions' 2 s values take no window in a hole in a run
/// (#1156).
#[test]
fn the_distributions_take_no_window_in_a_hole() {
    let app = two_entries_in_one_position();
    let windows = app.position_windows();
    assert!(!windows.is_empty());
    assert!(
        windows
            .iter()
            .all(|w| w.end_s <= 337.0 || w.start_s >= 377.0),
        "a window in the hole is counted"
    );
}

/// Each Steadiness pane's series come back next time, Rate alone for a
/// pane not set and for every series off, and the one choice an older
/// app kept for its single Steadiness pane given to every view, unless
/// that was all three, which older apps wrote whatever was chosen.
#[test]
fn each_steady_panes_series_are_kept() {
    use steady::View;
    let mut app = synthetic(5.0, 0.0);
    app.bench
        .panes_view
        .steady_series
        .insert(View::Fft, [false, true, false]);
    let s = app.settings();
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(s.clone());
    assert_eq!(
        back.bench.panes_view.steady_series[&View::Fft],
        [false, true, false]
    );
    assert_eq!(back.series_shown(View::Cycle), RATE_ONLY);
    let mut none = s;
    none.view.steady_shown = vec![(View::Fft, [false; 3])];
    back.apply_settings(none);
    assert_eq!(back.series_shown(View::Fft), RATE_ONLY);
    let mut all = app.settings();
    all.view.steady_shown.clear();
    all.view.steady_series = [true; 3];
    back.apply_settings(all);
    assert_eq!(back.series_shown(View::Cycle), RATE_ONLY);
    let mut older = app.settings();
    older.view.steady_shown.clear();
    older.view.steady_series = [true, false, false];
    back.apply_settings(older);
    for p in Pane::STEADY {
        assert_eq!(
            back.bench.panes_view.steady_series[&p.steady_view().unwrap()],
            [true, false, false]
        );
    }
}

/// The FFT pane's Timing changes only how rate is drawn, so it can be
/// used only while the pane draws rate: with Rate off it is greyed and a
/// click does nothing.
#[test]
fn the_fft_timing_switch_needs_rate_shown() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut app = synthetic(40.0, 0.0);
    app.reveal_pane(Pane::SteadyFft);
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1600.0, 1000.0),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.panels(ctx));
        theme::tools_drawn_at(&ctx)
            .into_iter()
            .find(|(k, _)| k == "FFT/Timing")
            .map(|(_, r)| r)
    };
    let click = |at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(at), button(true), button(false)]
    };
    for (series, flips) in [(RATE_ONLY, true), ([false, true, false], false)] {
        app.bench
            .panes_view
            .steady_series
            .insert(steady::View::Fft, series);
        app.bench.panes_view.fft_timing = false;
        pass(&mut app, Vec::new());
        let at = pass(&mut app, Vec::new()).expect("Timing drawn").center();
        pass(&mut app, click(at));
        pass(&mut app, Vec::new());
        assert_eq!(app.bench.panes_view.fft_timing, flips, "{series:?}");
    }
}

/// Outside a toolbar, as in the "…" menu, a dimmed switch still says
/// why in its hover, on its name and on the switch.
#[test]
fn a_dimmed_menu_switch_says_why_in_its_hover() {
    let ctx = super::tests::themed();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(300.0, 200.0));
    let why = "Turn Rate on to draw it as the beat timing's spectrum.";
    let mut on = false;
    let mut row = egui::Rect::NOTHING;
    // A second a frame, so a still pointer is past the hover's delay.
    let mut time = 0.0;
    let mut pass = |events: Vec<egui::Event>, on: &mut bool, row: &mut egui::Rect| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            time: Some(time),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let drawn = ui.scope(|ui| {
                    let clicked = theme::tool_switch_unless(
                        ui,
                        Icon::Stopwatch,
                        egui::Color32::WHITE,
                        "Timing",
                        on,
                        "The hint",
                        Some(why),
                    );
                    assert!(!clicked);
                });
                *row = drawn.response.rect;
            });
        });
        time += 1.0;
        super::tests::painted_text(&out)
    };
    for _ in 0..2 {
        pass(Vec::new(), &mut on, &mut row);
    }
    // The name at the row's left, then the switch at its right.
    for at in [
        egui::pos2(row.left() + 8.0, row.center().y),
        egui::pos2(row.right() - 8.0, row.center().y),
    ] {
        pass(vec![egui::Event::PointerMoved(at)], &mut on, &mut row);
        pass(Vec::new(), &mut on, &mut row);
        let hovered = pass(Vec::new(), &mut on, &mut row);
        assert!(hovered.contains(why), "{at:?}: {hovered}");
        assert!(!hovered.contains("The hint"), "{hovered}");
    }
    assert!(!on);
}

/// A switch in a pane's toolbar changes that pane only: Wheel Periods
/// clicked on FFT leaves Periods as it was, and each pane's own choice
/// comes back next time. Settings from before each pane kept its own
/// give every pane the one old choice.
#[test]
fn a_panes_wheel_periods_switch_changes_that_pane_only() {
    use steady::View;
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut app = synthetic(40.0, 0.0);
    app.reveal_pane(Pane::SteadyPeriods);
    app.reveal_pane(Pane::SteadyFft);
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1600.0, 1000.0),
            )),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.panels(ctx));
        theme::tools_drawn_at(&ctx)
            .into_iter()
            .find(|(k, _)| k == "FFT/Wheel Periods")
            .map(|(_, r)| r)
    };
    let (fft, periods) = (
        app.bench.panes_view.show_marks.wheels.on(View::Fft),
        app.bench.panes_view.show_marks.wheels.on(View::Periods),
    );
    pass(&mut app, Vec::new());
    let at = pass(&mut app, Vec::new())
        .expect("Wheel Periods drawn on FFT")
        .center();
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
    pass(&mut app, Vec::new());
    assert_eq!(app.bench.panes_view.show_marks.wheels.on(View::Fft), !fft);
    assert_eq!(
        app.bench.panes_view.show_marks.wheels.on(View::Periods),
        periods
    );
    // Only the pane switched is noted: Periods, drawn too, keeps the
    // default, as do the panes' Info and dB Scale.
    assert_eq!(
        app.bench.panes_view.show_marks.wheels.saved(),
        vec![(View::Fft, !fft)]
    );
    assert!(
        app.bench.panes_view.steady_info.saved().is_empty()
            && app.bench.panes_view.maps_db.saved().is_empty()
    );
    // Mesh is its own switch: Wheel Periods leaves it as it was (#1764).
    assert!(app.bench.panes_view.show_marks.meshes.saved().is_empty());
    let marks = &mut app.bench.panes_view.show_marks;
    marks.meshes.set(View::Stft, false);
    app.bench.panes_view.maps_db.set(View::Wavelet, true);
    app.bench.panes_view.steady_info.set(View::Cusum, true);

    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(app.settings());
    for (switch, on, off) in [
        (
            &back.bench.panes_view.show_marks.wheels,
            View::Periods,
            View::Fft,
        ),
        (&back.bench.panes_view.maps_db, View::Wavelet, View::Stft),
        (&back.bench.panes_view.steady_info, View::Cusum, View::Allan),
        (
            &back.bench.panes_view.show_marks.meshes,
            View::Wavelet,
            View::Stft,
        ),
    ] {
        assert!(switch.on(on) && !switch.on(off), "{switch:?}");
    }

    let mut older = app.settings();
    older.view.marks.show_wheels = false;
    older.view.marks.show_wheels_set.clear();
    back.apply_settings(older);
    for p in Pane::STEADY {
        assert!(
            !back
                .bench
                .panes_view
                .show_marks
                .wheels
                .on(p.steady_view().unwrap()),
            "{p:?}"
        );
    }
    // Settings kept before Mesh had a switch mark the meshes, as the app
    // did then, and keep their Wheel Periods as they were.
    let mut v = serde_json::to_value(app.settings()).unwrap();
    let kept = v.as_object_mut().unwrap();
    kept.remove("show_meshes");
    kept.remove("show_meshes_set");
    let s: crate::settings::Settings = serde_json::from_value(v).unwrap();
    assert!(s.view.marks.show_meshes && s.view.marks.show_meshes_set.is_empty());
    assert_eq!(s.view.marks.show_wheels_set, vec![(View::Fft, !fft)]);
}

/// The Steadiness panes' wait counts the beats heard, never the silence
/// (#2183): readings that hear no watch say none is heard, however long
/// the sound; a watch heard from part way counts from there.
#[test]
fn the_steadiness_wait_counts_beats_not_sound() {
    let mut app = synthetic(40.0, 5.0);
    let heard = app.steady_wait();
    assert!(heard.ends_with(" heard so far."), "{heard}");
    assert!(!heard.contains("none"), "{heard}");
    assert!(!heard.contains("0:00"), "{heard}");
    // No reading at this Average Over covers the watch whole yet while the
    // cards read it (Walter on #2449): no count, rather than "none".
    for p in &mut app.bench.results.trend {
        p.heard = false;
    }
    assert_eq!(
        app.steady_wait(),
        "Needs 5 minutes of beats in one position."
    );
    // Silence: none heard.
    assert_eq!(
        super::tests::silent(19).steady_wait(),
        "Needs 5 minutes of beats in one position; none heard so far."
    );
    // Heard from 20 s on: 10 s before that reading, to the end.
    for p in &mut app.bench.results.trend {
        p.heard = p.t >= 20.0;
    }
    let end = app.bench.recording.live.as_ref().unwrap().duration_s();
    let from = app
        .bench
        .results
        .trend
        .iter()
        .find(|p| p.heard)
        .map(|p| p.t - app.bench.take.average_s)
        .unwrap();
    assert_eq!(
        app.steady_wait(),
        format!(
            "Needs 5 minutes of beats in one position; {} heard so far.",
            length_text(end - from)
        )
    );
}

/// At a long Average Over no reading covers a whole one of the watch for
/// its first minute, and each says no watch is heard (`TrendReading::of`):
/// the waits say what is missing, not that no watch is heard, while the
/// cards read it (Walter and Vernon on #2449).
#[test]
fn a_watch_not_yet_a_whole_average_over_is_not_none_heard() {
    let mut app = synthetic(40.0, 5.0);
    app.bench.take.average_s = 60.0;
    let trend = app.bench.recording.live.as_ref().unwrap().trend(60.0);
    assert!(trend.iter().all(|p| !p.heard));
    app.bench.results.trend = trend;
    app.bench.results.trend_key = app.trend_now();
    assert!(app.cards_unheard().is_none(), "the cards read the watch");
    assert_eq!(
        app.steady_wait(),
        "Needs 5 minutes of beats in one position."
    );
    let line = app.charts_waiting().expect("no chart yet");
    assert!(!line.contains("No watch heard"), "{line}");
    assert_eq!(
        line,
        "No reading in this take covers a whole 1 min Average Over of the watch: a \
         shorter Average Over charts it."
    );
}

/// The beats heard in the position now, as the steadiness panes count them.
fn heard_here(app: &TimegrapherApp) -> f64 {
    timegrapher_core::live::heard_seconds(
        &app.bench.results.trend,
        app.bench.take.average_s,
        &app.current_runs().read,
        app.bench.recording.live.as_ref().unwrap().duration_s(),
    )
}

/// The tests start on 5 minutes of beats heard, the wait's own count, not
/// on 5 minutes of sound (Vernon on #2449, #2451): a locked watch with
/// 330 s of sound whose first minute no reading hears waits; heard whole,
/// it starts them. 320 s of silence never does.
#[test]
fn the_steadiness_tests_start_on_beats_heard_not_sound() {
    let ctx = egui::Context::default();
    let mut app = synthetic(330.0, 12.0);
    app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
    for p in &mut app.bench.results.trend {
        p.heard = p.t > 60.0;
    }
    assert!(heard_here(&app) < steady::MIN_S);
    for _ in 0..3 {
        app.update_steady(&ctx);
    }
    assert!(
        app.bench.results.steady_job.is_none(),
        "5 min of sound, under 5 min heard: no tests"
    );
    for p in &mut app.bench.results.trend {
        p.heard = true;
    }
    assert!(heard_here(&app) >= steady::MIN_S);
    app.update_steady(&ctx);
    assert!(
        app.bench.results.steady_job.is_some(),
        "5 min heard: the tests start"
    );
    let mut app = super::tests::silent(320);
    app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
    for _ in 0..3 {
        app.update_steady(&ctx);
    }
    assert!(app.bench.results.steady_job.is_none());
    assert!(app.bench.results.steady.is_none());
    assert_eq!(
        app.steady_wait(),
        "Needs 5 minutes of beats in one position; none heard so far."
    );
}

/// "So far" counts the position the watch is in now, not the whole take
/// (Vernon on #2449): 40 s Dial Up, then Dial Down.
#[test]
fn the_steadiness_wait_counts_only_the_position_now() {
    let mut app = synthetic(40.0, 0.0);
    app.bench.session.listen();
    app.bench.session.set_state(session::State::Paused {
        since: std::time::Instant::now(),
    });
    let moved = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.set_position(Position::DialDown);
    app.bench.session.start_settle(moved);
    let cfg = timegrapher_core::synth::SynthConfig {
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = timegrapher_core::synth::generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        live.push(b);
    }
    let end = live.duration_s();
    // Read again on the move, as the window does.
    app.rebuild_trend();
    let count = |spans: &[(f64, f64)]| {
        timegrapher_core::live::heard_seconds(
            &app.bench.results.trend,
            app.bench.take.average_s,
            spans,
            end,
        )
    };
    let whole = count(&[(0.0, f64::INFINITY)]);
    let here = count(&app.current_runs().read);
    assert!(here > 0.0 && here < whole - 30.0, "{here} of {whole}");
    assert_eq!(
        app.steady_wait(),
        format!(
            "Needs 5 minutes of beats in one position; {} heard so far.",
            length_text(here)
        )
    );
}

/// A session heard here of `pieces` one after another, each silence
/// (`false`) or the synthetic watch (`true`) for its seconds, the trend
/// read as it goes, then stopped. Each watch piece is the same watch, so
/// its beats are the same however much silence comes before.
fn heard_in_pieces(pieces: &[(bool, f64)]) -> TimegrapherApp {
    heard_in_pieces_at(None, pieces)
}

/// [`heard_in_pieces`] with the beat rate set to `bph`, or on Auto with
/// none: on Auto, silence at the end lets the rate go (#1394).
fn heard_in_pieces_at(bph: Option<u32>, pieces: &[(bool, f64)]) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = bph;
    app.reset_session(48000, "pieces".into());
    push_pieces(&mut app, pieces);
    app
}

/// Push `pieces` (as [`heard_in_pieces`]) onto `app`'s session.
///
/// A reading is asked for at each pass only while the charts' run of
/// readings is current, where it is kept. Otherwise the run is read again
/// once at the end, which replaces the readings of each pass: asked for,
/// each read everything heard again as a file (#2442).
fn push_pieces(app: &mut TimegrapherApp, pieces: &[(bool, f64)]) {
    use timegrapher_core::synth::{generate, SynthConfig};
    let each_pass = app.trend_current();
    for &(watch, seconds) in pieces {
        let samples = if watch {
            let cfg = SynthConfig {
                duration_s: seconds,
                rate_s_per_day: 12.0,
                ..Default::default()
            };
            // Read about 280.3°, clear of a rounding edge, so a beat
            // or two the engine takes to find the watch again after
            // silence does not move the figure shown.
            generate(&cfg, |_| 280.8, |_| 0.0).samples
        } else {
            vec![0.0_f32; (seconds * 48000.0) as usize]
        };
        let live = app.bench.recording.live.as_mut().unwrap();
        for b in samples.chunks(960) {
            if live.push(b) && each_pass {
                let r = live.reading(app.bench.take.average_s);
                app.bench.results.trend.push(TrendPoint::of(r.time_s, &r));
            }
        }
    }
    app.poll();
    assert!(each_pass || !app.trend_current(), "read again below");
    app.refresh_trend();
}

/// The steadiness tests' answer once it comes, as a Steadiness pane shown
/// asks for it.
fn tested(app: &mut TimegrapherApp, ctx: &egui::Context) -> f64 {
    let start = std::time::Instant::now();
    loop {
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(ctx);
        if let Some((_, s)) = &app.bench.results.steady {
            return s.heard_s;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(300),
            "the steadiness tests never came"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Each series' figures as the panes write them: the readings it was
/// tested on, its median, SD and reading-to-reading ±, at their shown
/// figures (the first parts of its statistics line).
fn figures(app: &TimegrapherApp) -> Vec<String> {
    let s = &app.bench.results.steady.as_ref().unwrap().1;
    s.report
        .series
        .iter()
        .map(|c| {
            let line = c.stats_line();
            line.split(" · ").take(4).collect::<Vec<_>>().join(" · ")
        })
        .collect()
}

/// 3 minutes of silence, then the watch (Norm on #2451): the tests start
/// on 5 minutes of the watch heard, not of sound; "Tested over" counts the
/// watch heard, never the silence; and their figures are those of the
/// same watch heard alone.
#[test]
fn three_minutes_of_silence_then_the_watch_is_tested_on_the_watch() {
    let ctx = egui::Context::default();
    // The three takes are built side by side (most of the test's time),
    // and come back in this order.
    let pieces: [&[(bool, f64)]; 3] = [
        &[(false, 180.0), (true, 250.0)],
        &[(false, 180.0), (true, 330.0)],
        &[(true, 330.0)],
    ];
    let [mut app, mut longer, mut alone]: [TimegrapherApp; 3] =
        timegrapher_core::cores::on_every_core(&pieces, |p| heard_in_pieces(p))
            .try_into()
            .unwrap_or_else(|_| unreachable!());
    for _ in 0..3 {
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(&ctx);
    }
    assert!(
        app.bench.results.steady_job.is_none(),
        "7:10 of sound, under 5 min heard: no tests"
    );
    let app = &mut longer;
    let heard = app.heard_in_position();
    assert!((steady::MIN_S..=330.0).contains(&heard), "{heard}");
    // Both takes' tests run at once, each on a thread of its own.
    let (over, _) =
        timegrapher_core::cores::both(|| tested(app, &ctx), || tested(&mut alone, &ctx));
    assert_eq!(over, heard);
    assert_eq!(
        app.steady_status(),
        format!("Tested over {} of beats", length_text(heard))
    );
    assert_eq!(figures(app), figures(&alone));
}

/// The watch, 2 minutes of silence, the watch (Norm on #2451): the silence
/// is a cut at both ends in what the tests read, no beat or window of it
/// is read, and "Tested over" counts only the watch.
#[test]
fn silence_between_two_stretches_of_the_watch_is_a_cut() {
    let ctx = egui::Context::default();
    let mut app = heard_in_pieces(&[(true, 200.0), (false, 120.0), (true, 200.0)]);
    let runs = app.heard_runs();
    assert_eq!(runs.read.len(), 2, "{:?}", runs.read);
    // Heard to the last reading that heard the watch, and from the look
    // back of the first that hears it again.
    let (gap_a, gap_b) = (runs.read[0].1, runs.read[1].0);
    let reach = app.bench.take.average_s;
    assert!((200.0..=200.0 + reach).contains(&gap_a), "{gap_a}");
    assert!((320.0 - reach..=320.0 + reach).contains(&gap_b), "{gap_b}");
    let HeardRead { log, breaks, .. } = app.steady_read(&runs, None).unwrap();
    assert!(!log.beats.iter().any(|b| b.time > gap_a && b.time < gap_b));
    assert!(log
        .amplitude_windows
        .iter()
        .all(|w| w.end_s <= gap_a || w.start_s >= gap_b));
    for at in [gap_a, gap_b] {
        assert!(
            breaks.iter().any(|b| (b.audio_s - at).abs() < 1e-9),
            "no cut at {at}: {breaks:?}"
        );
    }
    let over = tested(&mut app, &ctx);
    let heard: f64 = runs.read.iter().map(|(a, b)| b - a).sum();
    assert_eq!(over, heard);
    assert!(over < 400.0, "{over}");
    let report = &app.bench.results.steady.as_ref().unwrap().1.report;
    for at in [gap_a, gap_b] {
        assert!(
            report.breaks.iter().any(|b| (b.audio_s - at).abs() < 1e-9),
            "the report has no cut at {at}: {:?}",
            report.breaks
        );
    }
}

/// 60 s of a 28,800 watch at 270 degrees, 20 s of silence and 60 s of a
/// 21,600 one at 200, heard in one session on Auto, with its sound.
fn swapped() -> (TimegrapherApp, Vec<f32>) {
    use timegrapher_core::synth::{generate, SynthConfig};
    let watch = |bph, rate_s_per_day, deg: f64| {
        let cfg = SynthConfig {
            bph,
            rate_s_per_day,
            duration_s: 60.0,
            ..Default::default()
        };
        generate(&cfg, |_| deg, |_| 0.0).samples
    };
    let sound = [
        watch(28_800, 43.0, 270.0),
        vec![0.0; 48000 * 20],
        watch(21_600, 4.0, 200.0),
    ]
    .concat();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "swapped".into());
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in sound.chunks(4800) {
        live.push(b);
    }
    assert_eq!(live.bph(), Some(21_600));
    app.poll();
    app.refresh_trend();
    (app, sound)
}

/// With the view moved back on to the first of two watches (#3450), the
/// Scope's One Beat, and the amplitude in the Tick Tock Profile worked out
/// from the recording, are at its own beat rate, not the one held now.
#[test]
fn the_sound_panes_moved_back_read_the_first_watch_at_its_own_rate() {
    let (mut app, samples) = swapped();
    let path = std::env::temp_dir().join(format!("tg-app-swapped-{}.wav", std::process::id()));
    let audio = timegrapher_core::audio::Audio {
        sample_rate: 48000,
        samples,
    };
    timegrapher_core::audio::write_wav(&path, &audio).unwrap();
    app.bench.recording.input = Input::File;
    app.bench.recording.file_path = path.to_string_lossy().into_owned();
    app.bench.results.sound_history.clear();
    for (at, bph, deg) in [(40.0, 28_800u32, 270.0), (130.0, 21_600, 200.0)] {
        app.bench.panes_view.strip_end = Some(at);
        let live = app.bench.recording.live.as_ref().unwrap();
        assert_eq!(
            scope_panes::beat_s_at(live, at),
            3600.0 / f64::from(bph),
            "{at} s"
        );
        let t = Instant::now();
        let tick = loop {
            assert!(t.elapsed().as_secs() < 120, "no profile at {at} s");
            if let Some(p) = &app.profiles_at(at).profiles[0] {
                break p.amplitude_deg;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!((tick.unwrap() - deg).abs() < 5.0, "{at} s: {tick:?}");
    }
    let _ = std::fs::remove_file(&path);
}

/// Two watches at different beat rates in one Quick Listen (#3450): what
/// reads all that is heard at once (Steadiness, the Distributions, the
/// table by position) reads only the second, at whose rate it is numbered.
#[test]
fn a_first_watch_at_another_beat_rate_is_left_out_of_what_reads_it_all() {
    let (mut app, _) = swapped();
    let second = 75.0;
    let runs = app.heard_runs();
    assert!(!runs.read.is_empty(), "the second is heard");
    assert!(runs.read.iter().all(|r| r.0 > second), "{:?}", runs.read);
    let log = app.steady_read(&runs, None).unwrap().log;
    assert!(log.beats.iter().all(|b| b.time > second));
    let live = app.bench.recording.live.as_ref().unwrap();
    let log = steady::log_of(live).unwrap();
    assert!(!log.beats.is_empty() && log.beats.iter().all(|b| b.time > second));
    let (_, masked) = app.heard_as_read();
    assert!(
        masked.iter().any(|m| m.0 == 0.0 && m.1 > second),
        "{masked:?}"
    );
    // Every rate in the Distributions is the second's, at both sizes.
    let pal = crate::theme::palette(false);
    app.update_dist_readings(None);
    app.refresh_rate_2s();
    for fine in [false, true] {
        let (rates, ..) = app.hist_values(SeriesKind::Rate, fine, pal);
        assert!(!rates.is_empty(), "2 s: {fine}");
        assert!(rates.iter().all(|r| r.abs() < 40.0), "{fine}: {rates:?}");
    }
    // Its amplitudes too, and a plot is worked out again when what it
    // leaves out changes.
    let (degs, ..) = app.hist_values(SeriesKind::Amplitude, true, pal);
    assert!(!degs.is_empty() && degs.iter().all(|a| (a - 200.0).abs() < 10.0));
    let left_out = app.plot_key(SeriesKind::Amplitude, true).unheard;
    assert!(left_out.iter().any(|m| m.0 == 0.0 && m.1 > second));
}

/// Silence after an answer reads nothing again: the tests step on beats
/// heard, not sound (Norm on #2451). The reading just after the watch
/// stops still hears it over its look back, so a little silence may read
/// them once more; after that, more silence reads nothing. A new Average
/// Over reads them again, since what is left out as unheard rests on it.
#[test]
fn silence_after_an_answer_reads_nothing_again_a_new_average_over_does() {
    let ctx = egui::Context::default();
    let bph = timegrapher_core::synth::SynthConfig::default().bph;
    let mut app = heard_in_pieces_at(Some(bph), &[(true, 330.0), (false, 30.0)]);
    let over = tested(&mut app, &ctx);
    assert!(over < 330.0 + app.bench.take.average_s, "{over}");
    push_pieces(&mut app, &[(false, 90.0)]);
    assert_eq!(app.heard_in_position(), over);
    for _ in 0..3 {
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(&ctx);
    }
    assert!(app.bench.results.steady_job.is_none(), "silence read again");
    assert_eq!(
        app.bench.results.steady.as_ref().map(|s| s.1.heard_s),
        Some(over)
    );
    app.bench.take.average_s *= 2.0;
    app.update_steady(&ctx);
    assert!(
        app.bench.results.steady.is_none(),
        "the answer read at the old Average Over is kept"
    );
}

/// A new Average Over drops the answer, a run under way and an isochronism
/// read alone, and starts none on the readings still at the old one: what
/// is heard rests on them. Once they are read again a run starts, and it
/// counts what is heard at the new Average Over (Vernon on #2477).
#[test]
fn a_new_average_over_waits_for_its_own_readings() {
    let ctx = egui::Context::default();
    let bph = timegrapher_core::synth::SynthConfig::default().bph;
    let mut app = heard_in_pieces_at(Some(bph), &[(false, 180.0), (true, 330.0)]);
    tested(&mut app, &ctx);
    // A run under way, and an isochronism read alone, at this one.
    app.bench.results.steady = None;
    app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
    app.update_steady(&ctx);
    assert!(app.bench.results.steady_job.is_some(), "no run started");
    app.bench.results.bg.isochronism = Some((
        app.bench.take.rev,
        steady::IsochronismAlone {
            isochronism: Err(timegrapher_core::steadiness::IsoShort::Short {
                readings: 0,
                full_steps: 0,
            }),
            walk: None,
            upto_s: 1.0,
            heard_s: 1.0,
            by_position: None,
        },
    ));
    app.bench.take.average_s *= 2.0;
    app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
    app.update_steady(&ctx);
    assert!(
        app.bench.results.steady_job.is_none(),
        "a run on old readings"
    );
    assert!(app.bench.results.steady.is_none());
    assert!(app.bench.results.bg.isochronism.is_none());
    assert_eq!(
        app.steady_wait(),
        "Needs 5 minutes of beats in one position."
    );
    // The readings at the new Average Over.
    app.refresh_trend();
    assert!(app.trend_current());
    let over = tested(&mut app, &ctx);
    assert_eq!(over, app.heard_in_position());
}

/// A new Average Over that leaves out of a take what the old one did
/// keeps the steadiness answer, to the bit, and reads nothing again: a
/// watch heard from its first second to its last is heard whole at 10 s and
/// at 1 min (#2980). The answer is put aside while the readings at the new
/// one are read, as any new Average Over's is (Vernon on #2477).
#[test]
fn a_new_average_over_that_hears_the_same_keeps_the_answer() {
    let ctx = egui::Context::default();
    let bph = timegrapher_core::synth::SynthConfig::default().bph;
    let mut app = heard_in_pieces_at(Some(bph), &[(true, 330.0)]);
    let over = tested(&mut app, &ctx);
    let before = figures(&app);
    let key = app.heard_key();
    app.bench.take.average_s = 60.0;
    app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
    app.update_steady(&ctx);
    assert!(app.bench.results.steady.is_none(), "shown on old readings");
    assert!(app.bench.results.steady_job.is_none());
    app.refresh_trend();
    assert!(app.trend_current());
    assert_eq!(app.heard_key(), key, "the same left out at 1 min");
    for _ in 0..3 {
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(&ctx);
    }
    assert!(
        app.bench.results.steady_job.is_none(),
        "read again for nothing"
    );
    assert_eq!(
        app.bench.results.steady.as_ref().map(|s| s.1.heard_s),
        Some(over),
        "the answer kept"
    );
    assert_eq!(figures(&app), before);
}

/// A new Average Over that moves what is left out as unheard drops the
/// answer and reads the tests again (Norm on #2451, #2980): here the
/// readings at 1 min hear no watch for 100 s that those at 10 s
/// did, as a longer Average Over can over a noisy stretch.
#[test]
fn a_new_average_over_that_hears_otherwise_reads_again() {
    let ctx = egui::Context::default();
    let bph = timegrapher_core::synth::SynthConfig::default().bph;
    let mut app = heard_in_pieces_at(Some(bph), &[(true, 420.0)]);
    tested(&mut app, &ctx);
    let key = app.heard_key();
    app.bench.take.average_s = 60.0;
    app.update_steady(&ctx);
    app.refresh_trend();
    for p in &mut app.bench.results.trend {
        p.heard &= !(100.0..200.0).contains(&p.t);
    }
    assert_ne!(app.heard_key(), key, "the same left out at 1 min");
    app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
    app.update_steady(&ctx);
    assert!(app.bench.results.steady.is_none(), "the old answer kept");
    assert!(app.bench.results.steady_job.is_some(), "not read again");
    let over = tested(&mut app, &ctx);
    assert_eq!(over, app.heard_in_position());
}

/// Two new Average Overs before the readings are read again keep what
/// the first put aside: the answer comes back once the readings at the
/// last one leave out what it was read leaving out, and nothing is read
/// again (Vernon 207 on #2982).
#[test]
fn two_new_average_overs_before_the_readings_keep_the_answer() {
    let ctx = egui::Context::default();
    let bph = timegrapher_core::synth::SynthConfig::default().bph;
    let mut app = heard_in_pieces_at(Some(bph), &[(true, 330.0)]);
    let over = tested(&mut app, &ctx);
    let key = app.heard_key();
    for average in [60.0, 120.0] {
        app.bench.take.average_s = average;
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(&ctx);
        assert!(app.bench.results.steady.is_none(), "shown on old readings");
    }
    app.refresh_trend();
    assert_eq!(app.heard_key(), key, "the same left out at 2 min");
    for _ in 0..3 {
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(&ctx);
    }
    assert!(
        app.bench.results.steady_job.is_none(),
        "read again for nothing"
    );
    assert_eq!(
        app.bench.results.steady.as_ref().map(|s| s.1.heard_s),
        Some(over),
        "the answer kept"
    );
}

/// The isochronism read alone, with only an Isochronism pane asking,
/// once read: the beats heard it counted.
fn isochronism_read(app: &mut TimegrapherApp, ctx: &egui::Context) -> f64 {
    let start = std::time::Instant::now();
    loop {
        app.update_steady(ctx);
        if let Some((_, i)) = &app.bench.results.bg.isochronism {
            return i.heard_s;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(300),
            "the isochronism was never read"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The isochronism read alone is kept on a new Average Over that leaves
/// out what the old one did, and dropped and read again on one that
/// leaves out otherwise, as the tests' answer is (Vernon 207 on #2982).
#[test]
fn the_isochronism_alone_is_kept_only_where_the_same_is_left_out() {
    let ctx = egui::Context::default();
    let bph = timegrapher_core::synth::SynthConfig::default().bph;
    let mut app = heard_in_pieces_at(Some(bph), &[(true, 330.0)]);
    let over = isochronism_read(&mut app, &ctx);
    let key = app.heard_key();
    app.bench.take.average_s = 60.0;
    app.update_steady(&ctx);
    assert!(
        app.bench.results.bg.isochronism.is_none(),
        "shown on old readings"
    );
    app.refresh_trend();
    assert_eq!(app.heard_key(), key, "the same left out at 1 min");
    for _ in 0..3 {
        app.update_steady(&ctx);
    }
    assert!(
        app.bench.results.steady_job.is_none(),
        "read again for nothing"
    );
    assert_eq!(
        app.bench
            .results
            .bg
            .isochronism
            .as_ref()
            .map(|i| i.1.heard_s),
        Some(over),
        "the isochronism kept"
    );

    let mut app = heard_in_pieces_at(Some(bph), &[(true, 420.0)]);
    isochronism_read(&mut app, &ctx);
    let key = app.heard_key();
    app.bench.take.average_s = 60.0;
    app.update_steady(&ctx);
    app.refresh_trend();
    for p in &mut app.bench.results.trend {
        p.heard &= !(100.0..200.0).contains(&p.t);
    }
    assert_ne!(app.heard_key(), key, "the same left out at 1 min");
    app.update_steady(&ctx);
    assert!(
        app.bench.results.bg.isochronism.is_none(),
        "the old one kept"
    );
    assert!(app.bench.results.steady_job.is_some(), "not read again");
    let over = isochronism_read(&mut app, &ctx);
    assert_eq!(over, app.heard_in_position());
}

/// The isochronism read alone, with only an Isochronism pane asking,
/// counts the beats heard, and the next read steps on them (#2451). Main only (Norm 263 on #3215).
#[test]
fn the_isochronism_alone_counts_beats_heard_on_main() {
    let ctx = egui::Context::default();
    let mut app = heard_in_pieces(&[(false, 180.0), (true, 330.0)]);
    let start = std::time::Instant::now();
    while app.bench.results.bg.isochronism.is_none() {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(300),
            "never read"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.update_steady(&ctx);
    }
    assert!(app.bench.results.steady.is_none());
    let heard = app.heard_in_position();
    let alone = &app.bench.results.bg.isochronism.as_ref().unwrap().1;
    assert_eq!(alone.heard_s, heard);
    assert!(alone.upto_s > heard + 60.0, "{}", alone.upto_s);
    assert_eq!(app.steady_upto(steady::Need::Isochronism), Some(heard));
}

/// With a position marked, the watch, 2 minutes of silence and the watch
/// again are joined as two heard stretches: no silence time in the joined
/// log, and a cut at the join (Vernon on #2477).
#[test]
fn a_position_joins_only_its_heard_stretches() {
    use timegrapher_core::joined::JOIN_S;
    let mut app = heard_in_pieces(&[(true, 200.0), (false, 120.0), (true, 200.0)]);
    let now = app.bench.take.position;
    app.bench.session.load(&[(0.0, now)], &[]);
    assert!(!app.bench.session.stretches().is_empty());
    let runs = app.heard_runs();
    assert_eq!(runs.read.len(), 2, "{:?}", runs.read);
    let lens: Vec<f64> = runs.read.iter().map(|(a, b)| b - a).collect();
    let HeardRead { log, breaks, .. } = app.steady_read(&runs, None).unwrap();
    assert!(
        (log.duration_s - (lens[0] + lens[1] + JOIN_S)).abs() < 1e-6,
        "{} {lens:?}",
        log.duration_s
    );
    let join = lens[0] + JOIN_S;
    assert!(
        breaks.iter().any(|b| (b.audio_s - join).abs() < 1e-6),
        "no cut at the join {join}: {breaks:?}"
    );
}

/// A take of Dial Up, Crown Left and Dial Up again counts the hours of its
/// last Dial Up from the take's start, not along the Dial Up read: in the
/// Isochronism pane and in the Steadiness tests alike (#3926).
#[test]
fn hours_of_a_position_heard_twice_run_from_the_takes_start() {
    let ctx = egui::Context::default();
    let mut app = heard_in_pieces(&[(true, 960.0)]);
    let marked = [
        (0.0, Position::DialUp),
        (330.0, Position::CrownLeft),
        (600.0, Position::DialUp),
    ];
    app.bench.session.load(&marked, &[]);
    app.bench.take.position = Position::DialUp;
    isochronism_read(&mut app, &ctx);
    tested(&mut app, &ctx);
    let alone = app.bench.results.bg.isochronism.as_ref().unwrap();
    let tests = app.bench.results.steady.as_ref().unwrap();
    for walk in [&alone.1.walk, &tests.1.report.walk] {
        let at: Vec<f64> = (walk.as_ref().unwrap().points.iter())
            .map(|p| p.t_s)
            .collect();
        assert!(at.len() >= 2 && at[0] < 330.0, "{at:?}");
        // Past the 690 s of Dial Up read.
        assert!((700.0..960.0).contains(at.last().unwrap()), "{at:?}");
    }
}

/// What the steadiness tests are doing shows in the pane's toolbar, in the
/// room its controls leave, so neither the plots nor the controls move
/// while they run, in a Steadiness pane and in Isochronism, wide or so
/// narrow its controls fold (Hugh 101 on #2790; Peter, 1 Dec 2026: the
/// line at the pane's top pushed everything in it down).
#[test]
fn the_tests_running_moves_no_plot_and_no_control() {
    let ctx = super::tests::themed();
    let mut app = synthetic(400.0, 6.0);
    let log = steady::log_of(app.bench.recording.live.as_ref().unwrap()).unwrap();
    let mut answer = steady::compute(&log, None);
    // Read over every beat heard, so none starts again on its own.
    answer.heard_s = f64::INFINITY;
    app.bench.results.steady = Some((app.bench.take.rev, answer));
    // A run that never answers: its sender kept, so it stays under way.
    let (held, rx) = std::sync::mpsc::channel();
    let mut rx = Some(rx);
    let working = format!("{}…", steady::stage_text(0));
    for pane in [Pane::SteadyCusum, Pane::Isochronism] {
        for w in [1400.0, 420.0, 300.0] {
            let mut draw = |app: &mut TimegrapherApp, running: bool| {
                if running {
                    let rx = rx.take().unwrap_or_else(|| {
                        let job = app.bench.results.steady_job.take().expect("the run kept");
                        job.rx
                    });
                    let rev = app.bench.take.rev;
                    app.bench.results.steady_job = Some(results::SteadyJob { rev, rx });
                } else if let Some(job) = app.bench.results.steady_job.take() {
                    rx = Some(job.rx);
                }
                let mut out = None;
                // Thrice, as a toolbar folds on last frame's widths.
                for _ in 0..3 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(w, 700.0),
                        )),
                        ..Default::default()
                    };
                    out = Some(ctx.run(input, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            app.pane_tools(ui, pane);
                            ui.add_space(4.0);
                            match pane.steady_view() {
                                Some(view) => app.steady_pane(ui, view),
                                None => app.isochronism_pane(ui),
                            }
                        });
                    }));
                }
                assert_eq!(
                    app.bench.results.steady_job.is_some(),
                    running,
                    "{} at {w}: the run as set",
                    pane.title()
                );
                let mut texts = Vec::new();
                fn flat(s: &egui::Shape, into: &mut Vec<Placed>) {
                    match s {
                        egui::Shape::Text(t) => {
                            into.push((t.galley.text().into(), t.visual_bounding_rect()));
                        }
                        egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, into)),
                        _ => {}
                    }
                }
                for c in &out.unwrap().shapes {
                    flat(&c.shape, &mut texts);
                }
                (texts, theme::tools_drawn_at(&ctx))
            };
            let (idle, idle_tools) = draw(&mut app, false);
            let (busy, busy_tools) = draw(&mut app, true);
            let at = format!("{} at {w}", pane.title());
            assert_eq!(idle_tools, busy_tools, "{at}: a control moved or folded");
            for t in &idle {
                assert!(busy.contains(t), "{at}: {t:?} moved while the tests ran");
            }
            the_note_sits_in_the_toolbar_row(&at, (pane, w), (&idle, &busy), &busy_tools, &working);
        }
    }
    drop(held);
}

/// A text drawn, and where.
type Placed = (String, egui::Rect);

/// What a run added to a pane `at` its width: a note, in the toolbar's
/// row, clear of its controls and 12 pt short of the "i"; the full words
/// where wide, the time alone where CUSUM's row is full (Hugh 107 and
/// Trevor 207 on #2806).
fn the_note_sits_in_the_toolbar_row(
    at: &str,
    (pane, w): (Pane, f32),
    (idle, busy): (&[Placed], &[Placed]),
    busy_tools: &[(String, egui::Rect)],
    working: &str,
) {
    let note: Vec<&Placed> = busy.iter().filter(|t| !idle.contains(t)).collect();
    assert!(!note.is_empty(), "{at}: no note while the tests ran");
    let top = busy_tools
        .iter()
        .map(|(_, r)| r.top())
        .fold(f32::INFINITY, f32::min);
    let foot = busy_tools
        .iter()
        .map(|(_, r)| r.bottom())
        .fold(0.0, f32::max);
    // Clear of every control, and the ruling's 12 pt short of the "i",
    // which stands 56 pt in from the row's right end, at the most the
    // pane's width.
    let clear = 12.0;
    for (t, r) in &note {
        assert!(
            r.center().y >= top && r.center().y <= foot,
            "{at}: {t:?} at {r:?}, not in the toolbar's row"
        );
        for (name, c) in busy_tools {
            assert!(!r.intersects(*c), "{at}: {t:?} at {r:?} is on {name}");
        }
        assert!(
            r.right() <= w - 56.0 - clear,
            "{at}: {t:?} at {r:?}, not {clear} pt clear of the \"i\""
        );
    }
    if w > 1000.0 {
        assert!(
            note.iter().any(|(t, _)| t.starts_with(working)),
            "{at}: no \"{working}\" in {note:?}"
        );
    }
    if w < 500.0 && pane == Pane::SteadyCusum {
        assert!(
            note.iter()
                .all(|(t, _)| t.chars().all(|c| c.is_ascii_digit() || c == ':')),
            "{at}: {note:?}, not the time alone"
        );
    }
}
