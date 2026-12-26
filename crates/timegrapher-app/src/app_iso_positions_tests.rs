//! The Isochronism pane of a run-down turned through positions on a stand
//! (#3062 step A6): each position read from its own readings, through the
//! pane's own run and drawing.

use super::*;
use timegrapher_core::power_reserve::cycle::Cycle;
use timegrapher_core::session::Position as Core;

/// A take whose watch is heard for `seconds`, its amplitude falling from
/// 300° to 240° so each position's stretch spans steps of amplitude.
fn running_down(seconds: f64) -> TimegrapherApp {
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        duration_s: seconds,
        rate_s_per_day: 12.0,
        ..Default::default()
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(cfg.bph);
    app.reset_session(48000, "run-down".into());
    let samples = generate(&cfg, |t| 300.0 - 60.0 * t / seconds, |_| 0.0).samples;
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in samples.chunks(960) {
        live.push(b);
    }
    app.poll();
    app.refresh_trend();
    app
}

/// A run-down on the bench that turned from Crown Left to Dial Up at
/// `turn_s`, its visits as its cycle keeps them so far.
fn cycled(app: &mut TimegrapherApp, turn_s: f64) {
    let mut t = reserve::finished_run(3);
    t.results = None;
    let mut c = Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, 0.0).unwrap();
    c.turned(turn_s, turn_s + 3.0);
    t.cycle = Some(c);
    app.bench.test.reserve = Some(t);
}

/// The isochronism answer once one with each position's read (or with
/// none, as `want` says) comes.
fn read_until(app: &mut TimegrapherApp, ctx: &egui::Context, want: bool) {
    let start = std::time::Instant::now();
    loop {
        app.update_steady(ctx);
        let alone = app.bench.results.bg.isochronism.as_ref();
        if alone.is_some_and(|a| a.1.by_position.is_some() == want) {
            return;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(300),
            "never read with by_position {want}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The isochronism answer once one read for `n` visits comes.
fn read_until_visits(app: &mut TimegrapherApp, ctx: &egui::Context, n: usize) {
    let start = std::time::Instant::now();
    loop {
        app.update_steady(ctx);
        let alone = app.bench.results.bg.isochronism.as_ref();
        let read = alone.and_then(|a| a.1.by_position.as_ref());
        if read.is_some_and(|b| b.visits.len() == n) {
            return;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(300),
            "never read for {n} visits"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A take with no cycle reads one isochronism, as before; once its run's
/// visits are known it is read again, each position from its own visits
/// in the order first measured, and the pane draws them by position,
/// named in its key row, in both views.
#[test]
fn a_cycled_run_down_reads_and_draws_each_position() {
    let ctx = super::tests::themed();
    let mut app = running_down(400.0);
    read_until(&mut app, &ctx, false);
    assert!(app.iso_positions_shown().is_none());
    let before = app.bench.results.bg.isochronism.as_ref().unwrap().1.upto_s;

    // The run's visits come to light with nothing more heard (an opened
    // take's results read after its first answer): read again at once.
    cycled(&mut app, 200.0);
    app.update_steady(&ctx);
    assert!(
        app.bench.results.steady_job.is_some(),
        "not read again for the visits"
    );
    read_until(&mut app, &ctx, true);
    let read = app.iso_positions_shown().expect("each position's");
    let codes: Vec<&str> = read.iter().map(|p| p.position.as_str()).collect();
    assert_eq!(codes, ["CL", "DU"]);
    assert!(read.iter().all(|p| p.visits == 1));
    assert_eq!(
        app.bench.results.bg.isochronism.as_ref().unwrap().1.upto_s,
        before
    );

    // Another turn, with nothing more heard: read again at once.
    let cycle = app.bench.test.reserve.as_mut().unwrap().cycle.as_mut();
    cycle.unwrap().turned(300.0, 303.0);
    app.update_steady(&ctx);
    assert!(
        app.bench.results.steady_job.is_some(),
        "not read again for a new visit"
    );
    read_until_visits(&mut app, &ctx, 3);

    // A Steadiness pane shown: the whole tests read each position too.
    let start = std::time::Instant::now();
    while app.bench.results.steady.is_none() {
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(&ctx);
        assert!(start.elapsed().as_secs() < 300, "the tests never came");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let tests = &app.bench.results.steady.as_ref().unwrap().1;
    let codes: Vec<&str> = (tests
        .by_position
        .as_ref()
        .expect("the tests' by position")
        .read)
        .iter()
        .map(|p| p.position.as_str())
        .collect();
    assert_eq!(codes, ["CL", "DU"]);
    app.bench.results.bg.shown_pass[0] = None;

    for view in [isochronism::View::Curve, isochronism::View::Walk] {
        app.bench.panes_view.iso_view = view;
        let texts = drawn_texts(&mut app, &ctx);
        let has = |name: &str| texts.iter().any(|t| t.starts_with(name));
        assert!(has("Crown Left"), "{view:?}: {texts:?}");
        assert!(has("Dial Up"), "{view:?}: {texts:?}");
        let what = match view {
            isochronism::View::Curve => timegrapher_core::steady_views::ISO_BY_POSITION,
            isochronism::View::Walk => timegrapher_core::steady_views::ISO_WALK_BY_POSITION,
        };
        assert!(
            texts.iter().any(|t| t.ends_with(what)),
            "{view:?}: {texts:?}"
        );
    }

    // The run gone (a take with none opened): one isochronism again.
    app.bench.test.reserve = None;
    read_until(&mut app, &ctx, false);
    assert!(app.iso_positions_shown().is_none());
}

/// Each position's hours run from the take's first sound: an hour listed
/// before it is in none of them, as `timegrapher series` counts (#3926).
#[test]
fn a_run_downs_hours_run_from_the_takes_first_sound() {
    let ctx = super::tests::themed();
    let mut app = running_down(400.0);
    cycled(&mut app, 100.0);
    let cycle = app.bench.test.reserve.as_mut().unwrap().cycle.as_mut();
    let cycle = cycle.unwrap();
    cycle.turned(200.0, 203.0);
    cycle.turned(300.0, 303.0);
    app.bench.take.take_breaks = Some(vec![timegrapher_core::breaks::Break {
        audio_s: 0.0,
        gap_s: 3600.0,
    }]);
    read_until(&mut app, &ctx, true);
    let read = app.iso_positions_shown().expect("each position's");
    let at: Vec<f64> = (read.iter().filter_map(|p| p.walk.as_ref()))
        .flat_map(|w| w.points.iter().map(|p| p.t_s))
        .collect();
    assert!(!at.is_empty() && at.iter().all(|t| *t < 400.0), "{at:?}");
}

/// The words of every text the Isochronism pane draws in a frame.
fn drawn_texts(app: &mut TimegrapherApp, ctx: &egui::Context) -> Vec<String> {
    drawn(app, ctx).0
}

/// The words of every text the Isochronism pane draws in a frame, and
/// every colour it fills or strokes a shape with.
fn drawn(app: &mut TimegrapherApp, ctx: &egui::Context) -> (Vec<String>, Vec<egui::Color32>) {
    let mut out = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            )),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.isochronism_pane(ui));
        }));
    }
    let mut texts = Vec::new();
    let mut colours = Vec::new();
    fn flat(s: &egui::Shape, texts: &mut Vec<String>, colours: &mut Vec<egui::Color32>) {
        match s {
            egui::Shape::Text(t) => texts.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, texts, colours)),
            egui::Shape::Circle(c) => colours.push(c.fill),
            egui::Shape::Rect(r) => colours.push(r.fill),
            egui::Shape::Path(p) => colours.push(p.fill),
            egui::Shape::LineSegment { stroke, .. } => colours.push(stroke.color),
            egui::Shape::Mesh(m) => colours.extend(m.vertices.iter().map(|v| v.color)),
            _ => {}
        }
    }
    for c in &out.unwrap().shapes {
        flat(&c.shape, &mut texts, &mut colours);
    }
    (texts, colours)
}

/// A curve of `bins` (amplitude, median rate), as core reads one.
fn curve(bins: &[(f64, f64)]) -> timegrapher_core::steadiness::IsochronismCurve {
    use timegrapher_core::steadiness::{AmplitudeBin, IsochronismCurve};
    IsochronismCurve {
        step_s: 10.0,
        bin_deg: 2.0,
        bins: bins
            .iter()
            .map(|&(a, r)| AmplitudeBin {
                amplitude_deg: a,
                readings: 12,
                rate_s_per_day: r,
                rate_q25: r - 1.0,
                rate_q75: r + 1.0,
                from_h: 0.0,
                to_h: 1.0,
                from_wind_h: None,
                to_wind_h: None,
            })
            .collect(),
        amplitude_from_deg: bins.first().map_or(0.0, |b| b.0),
        amplitude_to_deg: bins.last().map_or(0.0, |b| b.0),
        s_per_day_per_deg: None,
        s_per_day_per_deg_se: None,
        rate_change_s_per_day: None,
        reliability: None,
        headline: String::new(),
    }
}

/// A walk through `points` (hours, amplitude, rate), a visit each.
fn walk(points: &[(f64, f64, f64)]) -> timegrapher_core::walk::IsochronismWalk {
    use timegrapher_core::walk::{IsochronismWalk, WalkPoint};
    IsochronismWalk {
        bin_s: 3600.0,
        points: points
            .iter()
            .map(|&(h, a, r)| WalkPoint {
                t_s: h * 3600.0,
                rate_s_per_day: r,
                amplitude_deg: a,
                readings: 12,
                amp_windows: 60,
                rate_slots: 12,
                amp_slots: 60,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// Each position is drawn in its own colour on one plot, in both views,
/// and named with its dots' count in the key row.
#[test]
fn each_position_is_drawn_in_its_own_colour() {
    use timegrapher_core::steadiness::PositionIsochronism;
    let ctx = super::tests::themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    // Shown only while the run is on the bench.
    cycled(&mut app, 200.0);
    let visits = app.reserve_visits().unwrap().to_vec();
    let read = vec![
        PositionIsochronism {
            position: "CL".into(),
            visits: 3,
            curve: Ok(curve(&[(290.0, 4.0), (292.0, 5.0), (294.0, 6.0)])),
            walk: Some(walk(&[
                (0.0, 294.0, 6.0),
                (1.0, 292.0, 5.0),
                (2.0, 290.0, 4.0),
            ])),
        },
        PositionIsochronism {
            position: "DU".into(),
            visits: 3,
            curve: Ok(curve(&[
                (286.0, -2.0),
                (288.0, -1.0),
                (290.0, 0.0),
                (292.0, 1.0),
            ])),
            walk: Some(walk(&[
                (0.5, 293.0, 1.0),
                (1.5, 291.0, 0.0),
                (2.5, 288.0, -1.0),
            ])),
        },
    ];
    app.bench.results.bg.isochronism = Some((
        app.bench.take.rev,
        steady::IsochronismAlone {
            isochronism: Err(timegrapher_core::steadiness::IsoShort::Short {
                readings: 0,
                full_steps: 0,
            }),
            walk: None,
            upto_s: 1.0,
            heard_s: f64::INFINITY,
            by_position: Some(steady::ByPosition { visits, read }),
        },
    ));
    let set = crate::theme::palette(ctx.style().visuals.dark_mode).position_series;
    let [first, second] = [set[0], set[1]];
    for (view, counts) in [
        (isochronism::View::Curve, ["Crown Left", "Dial Up"]),
        (isochronism::View::Walk, ["Crown Left", "Dial Up"]),
    ] {
        app.bench.panes_view.iso_view = view;
        let (texts, colours) = drawn(&mut app, &ctx);
        for c in counts {
            assert!(texts.iter().any(|t| t == c), "{view:?}: {texts:?}");
        }
        assert!(colours.contains(&first), "{view:?}: no first colour");
        assert!(colours.contains(&second), "{view:?}: no second colour");
    }
}

/// A take `seconds` long, its amplitude falling from 300° to 284°, in
/// `pieces` (each up to its second, at its rate in s/d, or the stand's
/// noise with no watch heard for `None`); at `turn_s`, the end of a
/// piece, the stand's first turn notes the move to Crown Left as the run
/// does (`reserve_turned`), so the session's position runs are joined.
fn stepped(seconds: f64, turn_s: f64, pieces: &[(f64, Option<f64>)]) -> TimegrapherApp {
    use timegrapher_core::synth::{generate, Sound, SynthConfig};
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let bph = SynthConfig::default().bph;
    app.bench.take.bph = Some(bph);
    // Before the run the watch was in a position it never visits.
    app.bench.take.position = Position::DialDown;
    app.reset_session(48000, "stepped".into());
    app.bench.session.listen();
    let amp = move |t: f64| 300.0 - 16.0 * t / seconds;
    let piece = |from: f64, to: f64, rate: Option<f64>| {
        let mut cfg = SynthConfig {
            duration_s: to - from,
            rate_s_per_day: rate.unwrap_or(0.0),
            ..Default::default()
        };
        if rate.is_none() {
            cfg.sounds = [Sound {
                gain: 0.0,
                ..cfg.sounds[0]
            }; 3];
        }
        generate(&cfg, move |t| amp(from + t), |_| 0.0).samples
    };
    let push = |app: &mut TimegrapherApp, samples: Vec<f32>| {
        let live = app.bench.recording.live.as_mut().unwrap();
        for b in samples.chunks(960) {
            live.push(b);
        }
    };
    let mut from = 0.0;
    for &(to, rate) in pieces {
        push(&mut app, piece(from, to, rate));
        if to == turn_s {
            app.set_position(Position::CrownLeft);
            app.bench.session.start_settle(turn_s);
        }
        from = to;
    }
    app.poll();
    app.refresh_trend();
    app
}

/// Each position reads only its own seconds of the take, on the take's
/// own time, even though the run's first turn noted a move and the
/// steadiness tests read the joined runs (Norm 207 on #3163): with
/// Crown Left at +12 s/d and Dial Up at +42 s/d, no bin of either holds
/// the other's rate, live and opened alike. Opened, the card names the
/// last visit's position (`reserve_cycle_card`), in which the take's
/// session holds no seconds: the run is still read, whole (Vernon 297).
/// Main only (Norm 263 on #3215).
#[test]
fn each_position_reads_only_its_own_seconds_of_the_take_on_main() {
    let ctx = super::tests::themed();
    let (seconds, turn_s, step_s) = (1200.0, 50.0, 600.0);
    let mut app = stepped(
        seconds,
        turn_s,
        &[
            (turn_s, Some(12.0)),
            (step_s, Some(12.0)),
            (seconds, Some(42.0)),
        ],
    );
    assert!(
        !app.bench.session.stretches().is_empty(),
        "the first turn noted no move"
    );
    for opened in [false, true] {
        let mut t = reserve::finished_run(3);
        let mut c = Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, turn_s).unwrap();
        c.turned(step_s, step_s + 3.0);
        if opened {
            // The run kept: its results' visits, read afresh; they win
            // over a cycle left with other turns.
            let mut r = t.results.take().unwrap();
            c.keep(&mut r);
            t.results = Some(r);
            let mut stale = Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, turn_s).unwrap();
            stale.turned(300.0, 303.0);
            t.cycle = Some(stale);
            app.bench.results.bg.isochronism = None;
            app.bench.results.steady = None;
        } else {
            t.results = None;
            t.cycle = Some(c);
        }
        app.bench.test.reserve = Some(t);
        if opened {
            app.reserve_cycle_card();
            assert_eq!(app.bench.take.position, Position::DialUp);
            // The session's own runs of Dial Up: none.
            let session = &app.bench.session;
            assert!(
                session.current_runs(Position::DialUp).read.is_empty(),
                "the session holds Dial Up"
            );
        }
        read_until(&mut app, &ctx, true);
        let read = app.iso_positions_shown().expect("each position's");
        let curve = |code: &str| {
            let p = read.iter().find(|p| p.position == code).expect(code);
            p.curve
                .as_ref()
                .unwrap_or_else(|e| panic!("{code}: {e:?}"))
                .clone()
        };
        for (code, rate) in [("CL", 12.0), ("DU", 42.0)] {
            let c = curve(code);
            for b in &c.bins {
                assert!(
                    (b.rate_s_per_day - rate).abs() < 3.0,
                    "opened {opened}: {code} at {}° reads {} s/d",
                    b.amplitude_deg,
                    b.rate_s_per_day
                );
            }
        }
        // Each curve ends where its visits do: Crown Left's lowest step
        // no lower than its amplitude at the turn, Dial Up reaching the
        // take's end.
        let at = |t: f64| 300.0 - 16.0 * t / seconds;
        let cl = curve("CL");
        let du = curve("DU");
        let lowest = cl.bins.first().unwrap().amplitude_deg;
        assert!(
            lowest >= at(step_s) - 1.0,
            "opened {opened}: CL down to {lowest}°"
        );
        let du_low = du.bins.first().unwrap().amplitude_deg;
        assert!(
            du_low <= at(seconds) + 2.0,
            "opened {opened}: DU only to {du_low}°"
        );
    }
}

/// A cycled run's Steadiness tests read what the run reads, never the
/// beats before its first Settle ran out nor a turn and its Settle (Norm
/// 207 on #3163): the watch at +30 s/d Dial Down before the stand's first
/// turn, in that Settle and in the next turn and its Settle, else at
/// +12 s/d. The tests' isochronism and walk hold none of the +30 s/d, and
/// "5 minutes of beats" counts only what is read.
#[test]
fn a_cycled_runs_steadiness_leaves_out_what_came_before_it() {
    let ctx = super::tests::themed();
    let (seconds, turn_s, step_s) = (900.0, 150.0, 600.0);
    // +30 s/d before the run, in its first Settle and in the second turn's.
    let mut app = stepped(
        seconds,
        turn_s,
        &[
            (turn_s, Some(30.0)),
            (turn_s + 20.0, Some(30.0)),
            (step_s, Some(12.0)),
            (step_s + 23.0, Some(30.0)),
            (seconds, Some(12.0)),
        ],
    );
    let mut t = reserve::finished_run(3);
    t.results = None;
    let mut c = Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, turn_s).unwrap();
    c.turned(step_s, step_s + 3.0);
    // Left out: up to the first Settle's end, and the turn and its Settle.
    let left = turn_s + 20.0 + 3.0 + 20.0;
    t.cycle = Some(c);
    app.bench.test.reserve = Some(t);
    let start = std::time::Instant::now();
    while app.bench.results.steady.is_none() {
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(&ctx);
        assert!(start.elapsed().as_secs() < 300, "the tests never came");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Read whole on the take's own time, though the first turn noted a
    // move: no position named, no joined clock (Vernon 297 on #3163).
    assert!(!app.bench.session.stretches().is_empty(), "no move noted");
    let heard_s = app.bench.results.steady.as_ref().unwrap().1.heard_s;
    assert_eq!(
        app.steady_status(),
        format!("Tested over {} of beats", length_text(heard_s))
    );
    let opts = app.steady_opts(steady::View::Readings);
    assert_eq!(opts.joined_in, None);
    assert!(opts.take_span.is_some(), "not on the take's span");
    let tests = &app.bench.results.steady.as_ref().unwrap().1;
    assert!(
        tests.heard_s <= seconds - left + 1.0,
        "counted {} s heard",
        tests.heard_s
    );
    let curve = tests.report.isochronism.as_ref().expect("the tests' curve");
    for b in &curve.bins {
        assert!(
            (b.rate_s_per_day - 12.0).abs() < 3.0,
            "the tests' curve at {}° reads {} s/d",
            b.amplitude_deg,
            b.rate_s_per_day
        );
    }
    let walk = tests.report.walk.as_ref().expect("the tests' walk");
    for p in &walk.points {
        assert!(
            (p.rate_s_per_day - 12.0).abs() < 3.0,
            "the tests' walk at {}° reads {} s/d",
            p.amplitude_deg,
            p.rate_s_per_day
        );
    }
}

/// Each position is read on the take's clock, and only while the watch
/// is heard (Vernon 297 on #3163): a sound card 100 ppm fast, the watch
/// at +12 s/d, stopping at 1400 s with the stand's noise after it. Each
/// position's rate is the true one, and Dial Up's curve ends at the
/// stop.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a sound card's known error stands in for a take's clock fit"
)]
fn each_position_is_read_on_the_takes_clock_while_heard() {
    let ctx = super::tests::themed();
    let (seconds, turn_s, step_s, stop_s) = (1600.0, 50.0, 700.0, 1400.0);
    let mut app = stepped(
        seconds,
        turn_s,
        &[(turn_s, Some(12.0)), (stop_s, Some(12.0)), (seconds, None)],
    );
    let fit = timegrapher_core::clock::ClockFit::fixed(100.0, seconds);
    let truth = 12.0 - fit.rate_error_s_per_day;
    assert!((truth - 12.0).abs() > 6.0, "the card's error is too small");
    app.bench.take.take_clock = Some(fit);
    let mut t = reserve::finished_run(3);
    t.results = None;
    let mut c = Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, turn_s).unwrap();
    c.turned(step_s, step_s + 3.0);
    t.cycle = Some(c);
    app.bench.test.reserve = Some(t);
    read_until(&mut app, &ctx, true);
    let read = app.iso_positions_shown().expect("each position's");
    for p in read {
        let c = p
            .curve
            .as_ref()
            .unwrap_or_else(|e| panic!("{}: {e:?}", p.position));
        for b in &c.bins {
            assert!(
                (b.rate_s_per_day - truth).abs() < 3.0,
                "{} at {}° reads {} s/d, not {truth}",
                p.position,
                b.amplitude_deg,
                b.rate_s_per_day
            );
        }
    }
    // Nothing of the noise after the stop: Dial Up's curve ends at the
    // watch's amplitude there.
    let du = read.iter().find(|p| p.position == "DU").unwrap();
    let low = du
        .curve
        .as_ref()
        .unwrap()
        .bins
        .first()
        .unwrap()
        .amplitude_deg;
    let at_stop = 300.0 - 16.0 * stop_s / seconds;
    assert!(low >= at_stop - 2.0, "DU read down to {low}°");
}

/// While a run turned through positions is on the bench, the Steadiness
/// wait counts every position's measured seconds, and says so; any
/// other take still waits for beats in one position (Hugh 181 on #3163).
#[test]
fn a_cycled_runs_steadiness_wait_counts_after_each_settle() {
    let mut app = running_down(90.0);
    let one = app.steady_wait();
    assert!(
        one.starts_with("Needs 5 minutes of beats in one position"),
        "{one}"
    );
    cycled(&mut app, 200.0);
    let heard = app.heard_in_position();
    assert!(heard > 0.0, "nothing heard after the Settle");
    assert_eq!(
        app.steady_wait(),
        format!(
            "Needs 5 minutes of beats, counted after each Settle; {} heard so far.",
            length_text(heard)
        )
    );
    let mut silent = super::tests::silent(19);
    cycled(&mut silent, 200.0);
    assert_eq!(
        silent.steady_wait(),
        "Needs 5 minutes of beats, counted after each Settle; none heard so far."
    );
}

/// Distributions names the one position it counts when the take has
/// positions; a run turned through positions counts every position's
/// readings, so it names none (Hugh 181 on #3167).
#[test]
fn a_cycled_runs_distributions_name_no_one_position() {
    let rate = SeriesKind::Rate;
    let mut app = super::tests::silent(19);
    app.bench.session.listen();
    app.set_position(Position::CrownLeft);
    assert!(!app.bench.session.stretches().is_empty(), "no move noted");
    assert_eq!(app.dist_title(rate), "Rate \u{b7} Crown Left only");
    cycled(&mut app, 200.0);
    assert_eq!(app.dist_title(rate), "Rate");
}

/// Distributions on a run turned through positions counts every visit
/// after its Settle under the title "Rate": live, and just after Stop
/// moves the card to the last visit's position, the same readings
/// (Walter 217, Hugh 183 on #3179); none from a turn or its Settle
/// (#3180).
#[test]
fn a_stopped_cycled_runs_distributions_count_every_visit() {
    let rate = SeriesKind::Rate;
    let (seconds, turn_s, step_s) = (600.0, 50.0, 300.0);
    let mut app = stepped(
        seconds,
        turn_s,
        &[(turn_s, Some(12.0)), (seconds, Some(12.0))],
    );
    let mut t = reserve::finished_run(3);
    t.results = None;
    let mut c = Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, turn_s).unwrap();
    c.turned(step_s, step_s + 3.0);
    t.cycle = Some(c);
    app.bench.test.reserve = Some(t);
    let pal = crate::theme::palette(false);
    let count = |app: &mut TimegrapherApp| {
        app.update_dist_readings(None);
        app.hist_values(rate, false, pal).0.len()
    };
    // The 2 s values, as the pane reads them (Vernon 304).
    let twos = |app: &mut TimegrapherApp| {
        app.refresh_rate_2s();
        app.hist_values(rate, true, pal).0.len()
    };
    let live = count(&mut app);
    let live_2s = twos(&mut app);
    assert_eq!(app.dist_title(rate), "Rate");
    // The readings of the measured visits, every Average Over: two
    // visits, at most one part-filled reading lost from each (Norm 210).
    let measured = (step_s - (turn_s + 20.0)) + (seconds - (step_s + 23.0));
    let most = (measured / app.bench.take.average_s).ceil() as usize;
    assert!(
        live + 2 >= most && live <= most,
        "{live} readings of at most {most}"
    );
    // Two visits, at most two 2 s windows lost at each end (Vernon 304).
    let most_2s = (measured / 2.0).ceil() as usize;
    assert!(
        live_2s + 2 * 2 >= most_2s && live_2s <= most_2s,
        "{live_2s} 2 s values of at most {most_2s}"
    );
    // Stopped: the card names the last visit's position, as
    // `reserve_stand_ends` sets it.
    app.bench.take.position = Position::DialUp;
    assert_eq!(app.dist_title(rate), "Rate");
    assert_eq!(count(&mut app), live);
    assert_eq!(twos(&mut app), live_2s, "2 s values, stopped");
    // Kept and opened: the pane first reads the take before the run's
    // results come to light, then the kept visits, and counts what it
    // counted live (Walter 217).
    // Opened in the position the session names, which spans every visit.
    app.bench.test.reserve = None;
    app.bench.take.position = Position::CrownLeft;
    let whole = count(&mut app);
    assert!(whole > live, "{whole} before its visits, {live} live");
    let mut t = reserve::finished_run(3);
    let mut c = Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, turn_s).unwrap();
    c.turned(step_s, step_s + 3.0);
    let mut r = t.results.take().unwrap();
    c.keep(&mut r);
    t.results = Some(r);
    t.cycle = None;
    app.bench.test.reserve = Some(t);
    assert_eq!(app.dist_title(rate), "Rate");
    assert_eq!(count(&mut app), live, "opened; {whole} before its visits");
    assert_eq!(twos(&mut app), live_2s, "2 s values, opened");
}

/// A take stopped 0.3 s after a turn, or inside the Settle after it,
/// opened: the cards' figures are the last position's, and the Rate card
/// says "Before the Settle", on a cycled run (#3681) as on a take moved by
/// hand.
#[test]
fn an_opened_take_stopped_after_a_turn_says_its_figures_are_from_before() {
    use timegrapher_core::synth::{generate, SynthConfig};
    // Dial Up at 290°, then Crown Left at 250°.
    for (cycled, seconds, moved, amplitude) in [
        (true, 103.3, Some(100.0), 290.0),
        (true, 115.0, Some(100.0), 290.0),
        (true, 150.0, None, 250.0),
        (false, 115.0, Some(100.0), 290.0),
        (false, 150.0, None, 250.0),
    ] {
        let dir = std::env::temp_dir().join(format!(
            "otg-before-the-move-{cycled}-{seconds}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = SynthConfig {
            duration_s: seconds,
            ..Default::default()
        };
        let audio = generate(&cfg, |t| if t < 103.0 { 290.0 } else { 250.0 }, |_| 0.0);
        let wav = dir.join("run.wav");
        timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
        if cycled {
            // A turn at 100 s, arrived at 103 s, 20 s to settle.
            let mut t = reserve::finished_run(1);
            let mut c = Cycle::start(&[Core::CH, Core::H6], 20.0, 60.0, 0.0).unwrap();
            c.turned(100.0, 103.0);
            let mut r = t.results.take().unwrap();
            c.keep(&mut r);
            timegrapher_core::power_reserve::write(&dir, &r).unwrap();
        }
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.start_batch(&wav);
        let start = std::time::Instant::now();
        while app.bench.recording.batch.is_some() && start.elapsed().as_secs() < 300 {
            app.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !cycled {
            let stretches = [(0.0, Position::DialUp), (100.0, Position::CrownLeft)];
            app.bench.session.load(&stretches, &[(100.0, 123.0)]);
            app.positions_moved(Position::CrownLeft);
        }
        let what = format!("cycled {cycled}, {seconds} s");
        assert_eq!(app.stopped_in_settle(), moved, "{what}");
        // The sound panes end there with the cards (#4186).
        assert_eq!(
            app.sound_end_s(),
            moved.map_or(app.strip_end_s(), f64::next_down),
            "{what}"
        );
        assert_eq!(app.shown_position(), Position::CrownLeft, "{what}");
        let r = app.card_reading().expect("figures");
        let a = r.amplitude_deg.unwrap_or_else(|| panic!("{what}: none"));
        assert!((a - amplitude).abs() < 3.0, "{what}: {a}°");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A kept cycled run opened from its folder, as the app opens a take,
/// with no position marked in its session: Distributions counts only its
/// measured visits, as it did live (Walter 217 on #3179).
#[test]
fn an_opened_cycled_runs_distributions_count_its_measured_visits() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let dir = std::env::temp_dir().join(format!("tg-opened-cycle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let seconds = 300.0;
    let cfg = SynthConfig {
        duration_s: seconds,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |t| 290.0 - 10.0 * t / seconds, |_| 0.0);
    let wav = dir.join("run.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    // Dial Up from the start, a turn at 100 s, Dial Down from 103 s.
    let mut t = reserve::finished_run(1);
    let mut c = Cycle::start(&[Core::CH, Core::H6], 20.0, 60.0, 0.0).unwrap();
    c.turned(100.0, 103.0);
    let mut r = t.results.take().unwrap();
    c.keep(&mut r);
    timegrapher_core::power_reserve::write(&dir, &r).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(&wav);
    let start = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && start.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    app.refresh_trend();
    assert!(app.reserve_visits().is_some(), "the run's visits");
    assert!(
        app.bench.session.stretches().is_empty(),
        "no position marked"
    );
    let rate = SeriesKind::Rate;
    assert_eq!(app.dist_title(rate), "Rate");
    app.update_dist_readings(None);
    let n = app
        .hist_values(rate, false, crate::theme::palette(false))
        .0
        .len();
    let measured = (100.0 - 20.0) + (seconds - 123.0);
    let most = (measured / app.bench.take.average_s).ceil() as usize;
    // Two measured visits, at most one part-filled reading lost from
    // each (Norm 210); one visit alone would fall far short.
    assert!(n + 2 >= most && n <= most, "{n} readings of at most {most}");
    app.refresh_rate_2s();
    let n = app
        .hist_values(rate, true, crate::theme::palette(false))
        .0
        .len();
    let most = (measured / 2.0).ceil() as usize;
    assert!(
        n + 2 * 2 >= most && n <= most,
        "{n} 2 s values of at most {most}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
