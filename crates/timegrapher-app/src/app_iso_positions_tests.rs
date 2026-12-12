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
            by_position: Some(steady::ByPosition {
                visits: Vec::new(),
                read,
            }),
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

/// A take heard for `seconds`, its amplitude falling from 300° to 284°,
/// at +12 s/d until `step_s` then +42 s/d; at `turn_s` the stand's first
/// turn notes the move to Crown Left as the run does
/// (`reserve_turned`), so the session's position runs are joined.
fn stepped(seconds: f64, step_s: f64, turn_s: f64) -> TimegrapherApp {
    use timegrapher_core::synth::{generate, SynthConfig};
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let bph = SynthConfig::default().bph;
    app.bench.take.bph = Some(bph);
    // Before the run the watch was in a position it never visits.
    app.bench.take.position = Position::DialDown;
    app.reset_session(48000, "stepped".into());
    app.bench.session.listen();
    let amp = move |t: f64| 300.0 - 16.0 * t / seconds;
    let piece = |from: f64, to: f64, rate: f64| {
        let cfg = SynthConfig {
            duration_s: to - from,
            rate_s_per_day: rate,
            ..Default::default()
        };
        generate(&cfg, move |t| amp(from + t), |_| 0.0).samples
    };
    let push = |app: &mut TimegrapherApp, samples: Vec<f32>| {
        let live = app.bench.recording.live.as_mut().unwrap();
        for b in samples.chunks(960) {
            live.push(b);
        }
    };
    push(&mut app, piece(0.0, turn_s, 12.0));
    app.set_position(Position::CrownLeft);
    app.bench.session.start_settle(turn_s);
    push(&mut app, piece(turn_s, step_s, 12.0));
    push(&mut app, piece(step_s, seconds, 42.0));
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
#[test]
fn each_position_reads_only_its_own_seconds_of_the_take() {
    let ctx = super::tests::themed();
    let (seconds, turn_s, step_s) = (1200.0, 50.0, 600.0);
    let mut app = stepped(seconds, step_s, turn_s);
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
            assert!(
                app.current_runs().read.is_empty(),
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
