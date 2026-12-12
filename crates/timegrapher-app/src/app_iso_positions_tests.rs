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
            by_position: Some(read),
        },
    ));
    let set = crate::theme::palette(ctx.style().visuals.dark_mode).position_series;
    let [first, second] = [set[0], set[1]];
    for (view, counts) in [
        (isochronism::View::Curve, ["Crown Left (3)", "Dial Up (4)"]),
        (isochronism::View::Walk, ["Crown Left (3)", "Dial Up (3)"]),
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
