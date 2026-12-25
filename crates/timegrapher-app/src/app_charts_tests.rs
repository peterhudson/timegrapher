//! The Charts and Distributions panes, headless: what each plots and
//! where its values come from.

use super::tests::{painted_text, quiet_input, synthetic, synthetic_varying, themed};
use super::*;
use distributions::RateTwoS;

/// A trend reading's beat error as core reads one (`beat_error_signed`).
fn trend_beat_error(p: &TrendPoint) -> Option<f64> {
    p.beat_error().map(|(value, _)| value)
}

/// A reading's beat error is core's (`beat_error_signed`): from the
/// unlock where it was timed, else from the drop, so a stretch with only
/// a drop still charts.
#[test]
fn a_readings_beat_error_falls_back_to_the_drop() {
    let point = |unlock, drop| TrendPoint {
        t: 0.0,
        rate_s_per_day: None,
        amplitude_deg: None,
        amplitude_even_deg: None,
        amplitude_odd_deg: None,
        beat_error_unlock_ms: unlock,
        beat_error_ms: drop,
        rate_error_s_per_day: None,
        amplitude_error_deg: None,
        beat_error_unlock_error_ms: None,
        heard: true,
    };
    assert_eq!(trend_beat_error(&point(Some(-0.4), Some(0.5))), Some(-0.4));
    assert_eq!(trend_beat_error(&point(None, Some(0.5))), Some(0.5));
    assert_eq!(trend_beat_error(&point(None, None)), None);
}

/// The rate distribution's 2 s values are the rate over each 2 seconds
/// of beats, none across a break or into a masked stretch.
#[test]
fn rate_distribution_counts_two_second_stretches() {
    let mut app = synthetic(30.0, 12.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    live.set_breaks(vec![15.0]);
    let mut r = RateTwoS::default();
    r.refresh(live, &[(5.0, 7.5)]);
    assert!(r.values.len() >= 10, "{}", r.values.len());
    for &(a, v) in &r.values {
        let b = a + RateTwoS::STEP_S;
        assert!(!(a < 15.0 && 15.0 < b), "across the break at {a}");
        assert!(!(a < 7.5 && b > 5.0), "into the mask at {a}");
        assert!((v - 12.0).abs() < 20.0, "{v} s/d at {a}");
    }
    // Refreshing again adds nothing; a change of mask starts again.
    let n = r.values.len();
    r.refresh(live, &[(5.0, 7.5)]);
    assert_eq!(r.values.len(), n);
    r.refresh(live, &[]);
    assert!(r.values.len() > n);
    // The pane follows Values for rate too.
    app.bench.panes_view.hist_readings = false;
    // The app's fonts: the pane's title line is in its semibold.
    let ctx = themed();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.histogram(ui, SeriesKind::Rate));
    });
    assert!(!app.bench.panes_view.dist.rate_2s.values.is_empty());
}

/// The Charts and Distributions panes draw a plot for each reading
/// turned on, and its switches keep at least one on.
#[test]
fn the_charts_and_distributions_draw_the_readings_turned_on() {
    let mut app = synthetic(30.0, 20.0);
    for p in [Pane::Charts, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, true);
    }
    // Room for every plot: the strip, the profile and the Scope out of
    // the way.
    for p in [Pane::Strip, Pane::Sound, Pane::Scope] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    let ctx = themed();
    // Each pane in turn: they are tabs side by side, one on show.
    let draw = |app: &mut TimegrapherApp| {
        let mut all = String::new();
        for p in [Pane::Charts, Pane::Distributions] {
            for q in [Pane::Charts, Pane::Distributions] {
                set_pane_visible(&mut app.bench.panes_view.panes.tiles, q, q == p);
            }
            let mut text = String::new();
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1440.0, 1000.0),
                    )),
                    ..Default::default()
                };
                text = painted_text(&ctx.run(input, |ctx| app.panels(ctx)));
            }
            all.push_str(&text);
        }
        all
    };
    // At first only the rate: no amplitude or beat error plot in
    // either pane.
    assert_eq!(
        (
            app.bench.panes_view.chart_series,
            app.bench.panes_view.dist_series
        ),
        (RATE_ONLY, RATE_ONLY)
    );
    let one = draw(&mut app);
    assert!(one.contains("Rate"), "{one}");
    for t in ["From the Unlock", "From Tick"] {
        assert!(!one.contains(t), "{t}: {one}");
    }
    // A series' name on a line of its own: its plot's title, its axis or
    // its switch.
    let named = |text: &str, name: &str| text.lines().filter(|l| *l == name).count();
    // All three turned on.
    app.bench.panes_view.chart_series = [true; 3];
    app.bench.panes_view.dist_series = [true; 3];
    let text = draw(&mut app);
    for t in ["Charts", "Distributions", "s/d"] {
        assert!(text.contains(t), "{t}: {text}");
    }
    // Each pane names the two readings turned on over its plots: the
    // Charts on their axes, the Distributions in their title lines
    // (#1528).
    for name in ["Amplitude", "Beat Error"] {
        assert!(
            named(&text, name) >= named(&one, name) + 2,
            "{name}: {one}\n---\n{text}"
        );
    }
    // Rates in s/d, as everywhere else (#815).
    assert!(!text.contains("s/day"), "{text}");
    assert!(!text.contains("Match Strip"), "{text}");
    app.bench.panes_view.chart_series = RATE_ONLY;
    // The last one on stays on; another comes on beside it.
    steady::flip_series(&mut app.bench.panes_view.chart_series, 0);
    assert_eq!(app.bench.panes_view.chart_series, [true, false, false]);
    steady::flip_series(&mut app.bench.panes_view.chart_series, 2);
    assert_eq!(app.bench.panes_view.chart_series, [true, false, true]);
    steady::flip_series(&mut app.bench.panes_view.chart_series, 0);
    assert_eq!(app.bench.panes_view.chart_series, [false, false, true]);
}

/// No two words a Distributions plot draws lie on one another: the first
/// value along the bottom stays clear of the lowest share up the side.
#[test]
fn a_distributions_axis_labels_stay_apart() {
    // Readings spread across a second a day, as a watch's are: each 10 s
    // reading's rate steps to another level.
    let spread = |t: f64| -12.45 + 0.7 * (((t / 10.0) as usize * 7) % 30) as f64 / 29.0;
    let mut app = synthetic_varying(300.0, 12.0, spread);
    app.bench.panes_view.hist_readings = true;
    app.update_dist_readings(None);
    let ctx = themed();
    fn texts(shape: &egui::Shape, into: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => into.push((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    for w in [360.0, 700.0, 1400.0] {
        let mut all = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 260.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.histogram(ui, SeriesKind::Rate));
            });
            all.clear();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        }
        assert!(all.iter().any(|(t, _)| t.ends_with('%')), "{all:?}");
        assert!(all.iter().any(|(t, _)| t.ends_with("s/d")), "{all:?}");
        // None runs off the plot's right end either.
        for (t, r) in &all {
            assert!(r.right() <= w, "at {w}: {t:?} {r:?} runs off the pane");
        }
        for (i, (a, ra)) in all.iter().enumerate() {
            for (b, rb) in &all[i + 1..] {
                assert!(
                    !ra.shrink(0.5).intersects(rb.shrink(0.5)),
                    "at {w}: {a:?} {ra:?} lies on {b:?} {rb:?}"
                );
            }
        }
    }
}

/// A chart's scale fits its lines on its own, so neither Ctrl and the
/// wheel (a zoom) nor a drag up or down moves it: they would only be put
/// back, and the chart jittered.
#[test]
fn a_charts_scale_neither_zooms_nor_pans() {
    let mut app = synthetic(60.0, 20.0);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    for p in [Pane::Strip, Pane::Sound, Pane::Scope, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    let ctx = themed();
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 1000.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    let mut out = pass(&mut app, Vec::new());
    for _ in 0..3 {
        out = pass(&mut app, Vec::new());
    }
    // The pointer in the Rate chart, right of a scale label.
    let label = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "20.00 s/d" => Some(t.pos),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{}", painted_text(&out)));
    let at = label + Vec2::new(300.0, 0.0);
    // The scale's labels in the frames after `events`: the same in each,
    // so nothing jitters.
    let settle = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let mut text = painted_text(&pass(app, events));
        let mut each = Vec::new();
        for _ in 0..3 {
            each.push(text);
            text = painted_text(&pass(app, vec![egui::Event::PointerMoved(at)]));
        }
        each.push(text.clone());
        // The scale's labels, not the values box's "name: value" lines.
        let labels = |t: &str| -> Vec<String> {
            t.lines()
                .filter(|l| l.ends_with(" s/d") && !l.contains(": "))
                .map(String::from)
                .collect()
        };
        assert!(
            each.iter().all(|t| labels(t) == labels(&text)),
            "the scale moved and came back"
        );
        let scale: Vec<String> = text
            .lines()
            .filter(|l| l.ends_with(" s/d") && !l.contains(": "))
            .map(String::from)
            .collect();
        assert!(scale.len() > 2, "{text}");
        scale
    };
    let before = settle(&mut app, vec![egui::Event::PointerMoved(at)]);
    let zoomed = settle(&mut app, vec![egui::Event::Zoom(2.0)]);
    assert_eq!(zoomed, before, "Ctrl and the wheel left the scale");
    let press = |pressed, pos| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let below = at + Vec2::new(0.0, 80.0);
    pass(&mut app, vec![press(true, at)]);
    for k in 1..=8 {
        let p = at + Vec2::new(0.0, 10.0 * k as f32);
        pass(&mut app, vec![egui::Event::PointerMoved(p)]);
    }
    pass(&mut app, vec![press(false, below)]);
    let dragged = settle(&mut app, Vec::new());
    assert_eq!(dragged, before, "a drag up or down left the scale");
}

/// On the Charts, the wheel or a swipe pans time, and Cmd or Ctrl with
/// the wheel (a zoom) zooms it about the pointer (Play Head rule 10).
#[test]
fn the_charts_wheel_pans_time_and_a_zoom_zooms_it() {
    let mut app = synthetic(120.0, 20.0);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    for p in [Pane::Strip, Pane::Sound, Pane::Scope, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    let ctx = themed();
    let pass_held = |app: &mut TimegrapherApp, events: Vec<egui::Event>, modifiers| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 1000.0),
            )),
            events,
            modifiers,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    let pass = |app: &mut TimegrapherApp, events| pass_held(app, events, egui::Modifiers::NONE);
    let mut out = pass(&mut app, Vec::new());
    for _ in 0..3 {
        out = pass(&mut app, Vec::new());
    }
    let label = out
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "20.00 s/d" => Some(t.pos),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{}", painted_text(&out)));
    let at = label + Vec2::new(500.0, 0.0);
    // The time axis's labels a few frames after `events`, the keys a
    // wheel turn in them was made with held throughout, as a hand holds
    // them while the turn plays out.
    let look = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let held = events
            .iter()
            .find_map(|e| match e {
                egui::Event::MouseWheel { modifiers, .. } => Some(*modifiers),
                _ => None,
            })
            .unwrap_or_default();
        pass_held(app, events, held);
        let mut text = String::new();
        for _ in 0..4 {
            text = painted_text(&pass_held(app, vec![egui::Event::PointerMoved(at)], held));
        }
        text
    };
    let before = look(&mut app, vec![egui::Event::PointerMoved(at)]);
    let wheel = |dy: f32, modifiers| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: Vec2::new(0.0, dy),
        modifiers,
    };
    let span = |l: &[f64]| l[l.len() - 1] - l[0];
    // The whole session has nowhere to pan to.
    let whole = look(&mut app, vec![wheel(60.0, egui::Modifiers::NONE)]);
    assert_eq!(time_labels(&whole), time_labels(&before));
    // A zoom (Cmd or Ctrl and the wheel, or a pinch): a shorter time.
    let zoomed = look(&mut app, vec![egui::Event::Zoom(2.0)]);
    let (b, z) = (time_labels(&before), time_labels(&zoomed));
    assert!(span(&z) < span(&b) * 0.75, "{b:?} {z:?}");
    // Scrolled forward: later times, over the same length. A turn that
    // pans past a label's step (5 s) wherever the zoom left the chart.
    let panned = look(&mut app, vec![wheel(-200.0, egui::Modifiers::NONE)]);
    let p = time_labels(&panned);
    assert!(p[0] > z[0], "{z:?} {p:?}");
    assert!((span(&p) - span(&z)).abs() <= 10.0, "{z:?} {p:?}");
    // With Shift too, the same, back.
    let shifted = look(&mut app, vec![wheel(200.0, egui::Modifiers::SHIFT)]);
    assert!(time_labels(&shifted)[0] < p[0], "{p:?} {shifted:?}");
    // Alt and the wheel (the strip's width) does nothing here.
    let alt = egui::Modifiers {
        alt: true,
        ..Default::default()
    };
    // Once the Shift turn's smooth scroll has played out.
    look(&mut app, Vec::new());
    let settled = look(&mut app, Vec::new());
    let still = look(&mut app, vec![wheel(-60.0, alt)]);
    assert_eq!(time_labels(&still), time_labels(&settled));
    // Panned far past either end, the chart stops at the take's first or
    // last reading, its length kept.
    for dy in [-6000.0, 6000.0] {
        let end = time_labels(&look(&mut app, vec![wheel(dy, egui::Modifiers::NONE)]));
        assert!(end[0] >= 0.0 && end[end.len() - 1] <= 120.0, "{end:?}");
        assert!((span(&end) - span(&z)).abs() <= 10.0, "{z:?} {end:?}");
        look(&mut app, Vec::new());
        assert!(!app.bench.panes_view.charts_fit, "{end:?}");
    }
    // Zoomed out past the take, it shows the whole session again.
    let out = look(&mut app, vec![egui::Event::Zoom(0.1)]);
    assert_eq!(time_labels(&out), b);
    assert!(app.bench.panes_view.charts_fit);
    // The pane's one Fit, and no button on any chart (#1063).
    assert!(!out
        .lines()
        .any(|l| l == "Show Whole Session" || l == "Follow Live"));
}

fn time_labels(text: &str) -> Vec<f64> {
    text.lines()
        .skip_while(|l| *l != "Charts")
        .filter_map(|l| {
            let (m, s) = l.split_once(':')?;
            Some(m.parse::<f64>().ok()? * 60.0 + s.parse::<f64>().ok()?)
        })
        .collect()
}

/// The values box writes a point as its card does (Walter's walk of
/// #1057, #1063): at the figure's place, with a ± or without (#1470); a
/// rate keeps its sign and a true minus.
#[test]
fn the_values_box_writes_figures_as_the_cards_do() {
    use super::charts::line_value;
    use timegrapher_core::figure_text::base_digits;
    let point = |t, amp, se| TrendPoint {
        t,
        rate_s_per_day: Some(-1.234),
        amplitude_deg: Some(amp),
        amplitude_even_deg: None,
        amplitude_odd_deg: None,
        beat_error_unlock_ms: None,
        beat_error_ms: None,
        rate_error_s_per_day: Some(0.04),
        amplitude_error_deg: se,
        beat_error_unlock_error_ms: None,
        heard: true,
    };
    let trend = [point(0.0, 269.46, Some(0.3)), point(10.0, 269.46, None)];
    let amp: Vec<[f64; 2]> = trend.iter().map(|p| [p.t, 269.46]).collect();
    let se: fn(&TrendPoint) -> Option<f64> = |p| p.amplitude_error_deg;
    let at = |x| line_value(&amp, se, (x, &trend), base_digits::AMPLITUDE, false);
    // At the amplitude's place, 1°, with a ± or without (#1470).
    assert_eq!(at(1.0).as_deref(), Some("269"));
    assert_eq!(at(9.0).as_deref(), Some("269"));
    let rate: Vec<[f64; 2]> = trend.iter().map(|p| [p.t, -1.234]).collect();
    let se: fn(&TrendPoint) -> Option<f64> = |p| p.rate_error_s_per_day;
    let r = line_value(&rate, se, (0.0, &trend), base_digits::RATE, true);
    assert_eq!(r.as_deref(), Some("\u{2212}1.2"));
}

/// The pointer over a chart reads every chart's lines in their lanes
/// (Hugh, #1063): no box over the plot or its time labels, the time once
/// in the lane of the chart under the pointer, and nothing once it
/// leaves.
#[test]
fn the_lanes_read_the_pointers_time_on_every_chart() {
    let mut app = synthetic(60.0, 20.0);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    for p in [Pane::Strip, Pane::Sound, Pane::Scope, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    app.bench.panes_view.chart_series = [true, true, false];
    let ctx = themed();
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 1000.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    let mut out = pass(&mut app, Vec::new());
    for _ in 0..3 {
        out = pass(&mut app, Vec::new());
    }
    // The Rate chart's name, the lowest "Rate" (the card's is above).
    let title = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Rate" => Some(t.pos),
            _ => None,
        })
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap_or_else(|| panic!("{}", painted_text(&out)));
    let at = title + Vec2::new(400.0, 60.0);
    for _ in 0..3 {
        out = pass(&mut app, vec![egui::Event::PointerMoved(at)]);
    }
    let text = painted_text(&out);
    let value = |unit: &str| {
        text.lines().any(|l| {
            l.ends_with(unit)
                && (l.starts_with('+') || l.starts_with('\u{2212}') || l.starts_with('2'))
        })
    };
    assert!(value(" s/d") && value("°"), "{text}");
    assert!(!text.contains("Scroll or drag"), "{text}");
    assert!(app.bench.panes_view.charts_over.is_some(), "{text}");
    for _ in 0..3 {
        out = pass(&mut app, vec![egui::Event::PointerGone]);
    }
    assert_eq!(app.bench.panes_view.charts_over, None);
    // The card's own figures stay; the lane's three amplitudes go.
    let degrees = |t: &str| t.lines().filter(|l| l.ends_with('°')).count();
    let gone = painted_text(&out);
    assert_eq!(degrees(&gone) + 3, degrees(&text), "{gone}");
}

/// Panned to the newest reading, the charts follow new ones at the length
/// they show, as the strip does; panned back, they stay put (Hugh,
/// #1070).
#[test]
fn the_charts_panned_to_the_newest_reading_follow_new_ones() {
    let mut app = synthetic(120.0, 20.0);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    for p in [Pane::Strip, Pane::Sound, Pane::Scope, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    let ctx = themed();
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 1000.0),
            )),
            events,
            ..Default::default()
        };
        painted_text(&ctx.run(input, |ctx| app.panels(ctx)))
    };
    let mut text = String::new();
    for _ in 0..4 {
        text = pass(&mut app, Vec::new());
    }
    assert!(text.lines().any(|l| l == "Charts"), "{text}");
    // The pointer well inside the Rate chart.
    let at = egui::pos2(720.0, 700.0);
    let look = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        pass(app, events);
        // Long enough for a wheel turn's smooth scroll to play out.
        let mut text = String::new();
        for _ in 0..40 {
            text = pass(app, vec![egui::Event::PointerMoved(at)]);
        }
        // The axis's labels, in order: not the lane's time at the pointer.
        let all = time_labels(&text);
        let n = 1 + all.windows(2).take_while(|w| w[1] > w[0]).count();
        all[..n].to_vec()
    };
    let wheel = |dy: f32| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: Vec2::new(0.0, dy),
        modifiers: egui::Modifiers::NONE,
    };
    look(&mut app, vec![egui::Event::PointerMoved(at)]);
    look(&mut app, vec![egui::Event::Zoom(3.0)]);
    let end = look(&mut app, vec![wheel(-6000.0)]);
    let span = |l: &[f64]| l[l.len() - 1] - l[0];
    assert!(end[end.len() - 1] > 90.0, "{end:?}");
    // A minute more heard, a reading a second, as listening adds them
    // (the take behind them unchanged, so nothing reads them again):
    // the charts move with it, the length kept. Listening, as only then
    // does a reading past the last beat run the take on (#2845).
    let base = std::env::temp_dir().join(format!("tg-charts-follow-{}", std::process::id()));
    let _tx = super::tests::queued_capture(&mut app, &base);
    let more = |app: &mut TimegrapherApp, s: usize| {
        for _ in 0..s {
            let mut p = *app.bench.results.trend.last().unwrap();
            p.t += 1.0;
            app.bench.results.trend.push(p);
        }
    };
    more(&mut app, 60);
    let later = look(&mut app, Vec::new());
    assert!(later[0] > end[0] + 30.0, "{end:?} {later:?}");
    assert!(
        (span(&later) - span(&end)).abs() <= 10.0,
        "{end:?} {later:?}"
    );
    // Panned back, more heard leaves them where they are.
    let back = look(&mut app, vec![wheel(600.0)]);
    assert!(back[0] < later[0], "{later:?} {back:?}");
    more(&mut app, 30);
    assert_eq!(look(&mut app, Vec::new()), back);
    let _ = std::fs::remove_dir_all(base);
}

/// The strip lying across and the charts share one left gutter, fitted to
/// the widest value label rather than a fixed 76 pt, so their time axes
/// still line up (#1225).
#[test]
fn the_strip_and_the_charts_share_a_fitted_gutter() {
    let mut app = synthetic(120.0, 20.0);
    app.bench.panes_view.strip.horizontal = true;
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Strip, true);
    for p in [Pane::Sound, Pane::Scope, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    let ctx = themed();
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 1000.0),
            )),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.unwrap();
    let texts: Vec<(String, egui::Rect)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => {
                Some((t.galley.text().to_string(), c.shape.visual_bounding_rect()))
            }
            _ => None,
        })
        .collect();
    let early = texts
        .iter()
        .find(|(t, _)| t == "Early")
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{}", painted_text(&out)));
    // The rate chart's value labels, in its gutter: the leftmost "s/d".
    let rate = texts
        .iter()
        .filter(|(t, _)| t.ends_with(" s/d"))
        .map(|(_, r)| *r)
        .min_by(|a, b| a.right().total_cmp(&b.right()))
        .unwrap_or_else(|| panic!("{}", painted_text(&out)));
    // Each pane's plot starts where its labels end: the strip's 4 pt on,
    // the charts' 6 pt.
    assert!(
        (early.right() + 4.0 - (rate.right() + 6.0)).abs() < 1.0,
        "{early:?} {rate:?}"
    );
    let gutter = theme::time_gutter(&ctx);
    assert!(gutter < 76.0, "{gutter}");
    let widest = texts
        .iter()
        .filter(|(t, r)| t.ends_with(" s/d") && (r.right() - rate.right()).abs() < 0.5)
        .map(|(_, r)| r.width())
        .fold(0.0, f32::max);
    assert!(gutter >= widest, "{gutter} {widest}");
    // A wide label once keeps the gutter wide, until a take is started
    // or opened (Hugh on #1239).
    let wide = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(200.0, 10.0));
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        theme::note_gutter_label(ctx, wide)
    });
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    assert!(theme::time_gutter(&ctx) > 200.0);
    app.reset_session(48000, "Next".into());
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.panels(ctx));
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    assert!(
        theme::time_gutter(&ctx) < 76.0,
        "{}",
        theme::time_gutter(&ctx)
    );
}

/// A take opened after one whose labels widened the gutter fits it
/// afresh: File > Open as well as Listen (Walter's HOLD on #1239).
#[test]
fn a_take_opened_after_a_wide_one_fits_the_gutter_afresh() {
    let base = std::env::temp_dir().join(format!("tg-app-gutter-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = timegrapher_core::synth::generate(
        &timegrapher_core::synth::SynthConfig {
            duration_s: 60.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let wav = base.join("narrow.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    let mut app = synthetic(120.0, 20.0);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    let ctx = themed();
    let frame = |app: &mut TimegrapherApp| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 1000.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.panels(ctx));
    };
    // The wide take on show, its labels drawn.
    frame(&mut app);
    let wide = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(200.0, 10.0));
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        theme::note_gutter_label(ctx, wide)
    });
    frame(&mut app);
    assert!(theme::time_gutter(&ctx) > 200.0);
    // Opened as File > Open does.
    app.open_recording(&wav, false);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        // What is drawn while it opens: wide labels, as the take before's.
        frame(&mut app);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            theme::note_gutter_label(ctx, wide)
        });
        app.poll();
    }
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
    for _ in 0..3 {
        frame(&mut app);
    }
    let gutter = theme::time_gutter(&ctx);
    assert!(gutter < 76.0, "{gutter}");
    let _ = std::fs::remove_dir_all(&base);
}

/// The stacked charts share one time axis, the take's: two whose first
/// readings differ still put 0:00 at the same place (Hugh, #1252).
#[test]
fn stacked_charts_put_the_takes_start_at_one_place() {
    let mut app = synthetic(60.0, 20.0);
    // The strip across, showing the whole session as the charts do.
    app.bench.panes_view.strip.horizontal = true;
    app.bench.panes_view.strip_fit = true;
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Strip, true);
    for p in [Pane::Sound, Pane::Scope, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    // The rate read from 20 s on, the amplitude from the start.
    for p in app.bench.results.trend.iter_mut().filter(|p| p.t < 20.0) {
        p.rate_s_per_day = None;
    }
    assert!(app
        .bench
        .results
        .trend
        .iter()
        .any(|p| p.t < 20.0 && p.amplitude_deg.is_some()));
    app.bench.panes_view.chart_series = [true, true, false];
    let ctx = themed();
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 1000.0),
            )),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.unwrap();
    // Each time label's middle: the strip's and each chart's.
    let at = |label: &str| -> Vec<f32> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(c.shape.visual_bounding_rect().center().x)
                }
                _ => None,
            })
            .collect()
    };
    let starts = at("0:00");
    assert_eq!(starts.len(), 2, "one 0:00 on each chart: {starts:?}");
    assert!((starts[0] - starts[1]).abs() < 0.5, "{starts:?}");
    // The strip's time axis starts where theirs does (Hugh, #1252): its
    // 0:00, a label step before its 0:10, over the charts'. (Its plot
    // ends at the newest beat, theirs at the newest reading, so the two
    // scales may differ by a fraction of a second at the far end.)
    let (tens, twenties) = (at("0:10"), at("0:20"));
    assert_eq!(tens.len(), 3, "the strip and each chart: {tens:?}");
    let strip_start = tens[0] - (twenties[0] - tens[0]);
    assert!(
        (strip_start - starts[0]).abs() < 1.5,
        "{strip_start} {starts:?}"
    );
}

/// Readings Over Time lies in the time panes' one gutter and over the
/// take's whole time, from its start, whatever the width of each chart's
/// value labels (Hugh, #1252).
#[test]
fn readings_over_time_charts_share_one_gutter() {
    // Steadiness reads a take of five minutes or more.
    let mut app = synthetic(310.0, 20.0);
    app.bench.panes_view.strip.horizontal = true;
    app.bench.panes_view.strip_fit = true;
    app.bench
        .panes_view
        .steady_series
        .insert(steady::View::Readings, [true, true, true]);
    for p in [Pane::Strip, Pane::SteadyReadings] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, true);
    }
    for p in [Pane::Charts, Pane::Sound, Pane::Scope, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    let ctx = themed();
    let pass = |app: &mut TimegrapherApp| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 1400.0),
            )),
            ..Default::default()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    // Read here rather than on its own thread.
    let log = steady::log_of(app.bench.recording.live.as_ref().unwrap()).unwrap();
    app.bench.results.steady = Some((app.bench.take.rev, steady::compute(&log, None)));
    let mut out = pass(&mut app);
    for _ in 0..3 {
        out = pass(&mut app);
    }
    let at = |label: &str| -> Vec<f32> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == label => {
                    Some(c.shape.visual_bounding_rect().center().x)
                }
                _ => None,
            })
            .collect()
    };
    // A minute in, on the strip and on each of Readings Over Time's
    // charts, at one x: one gutter, one time span (the strip ends at the
    // newest beat, a fraction of a second before the newest reading).
    // Its three charts side by side, each in a column of one width: each
    // 0:00 as far into its column as the next, whatever the width of its
    // value labels (19.94 s/d against 279.1°), and at the plot's start.
    let starts = at("0:00");
    assert_eq!(starts.len(), 3, "the three charts: {starts:?}");
    let (a, b) = (starts[1] - starts[0], starts[2] - starts[1]);
    assert!((a - b).abs() < 1.0, "{starts:?}");
}

/// The strip and a time pane under it put a late time at one x, not
/// only 0:00: both end their axes at the take's one end. Charts and
/// Readings Over Time each, under the strip (Walter and Trevor on #1256).
#[test]
fn time_panes_under_the_strip_put_a_late_time_at_one_place() {
    // The tests last read the take a minute short of its end, as while
    // listening they read again only every so often: Readings Over Time
    // still ends where the strip does, at the take's end. That shorter
    // take is the same for each pane, so it is heard once (#2442).
    let short = synthetic(310.0, 20.0);
    let log = steady::log_of(short.bench.recording.live.as_ref().unwrap()).unwrap();
    for pane in [Pane::Charts, Pane::SteadyReadings] {
        let mut app = synthetic(370.0, 20.0);
        app.bench.panes_view.strip.horizontal = true;
        app.bench.panes_view.strip_fit = true;
        app.bench.panes_view.chart_series = [true, false, false];
        app.bench
            .panes_view
            .steady_series
            .insert(steady::View::Readings, [true, false, false]);
        for p in [Pane::Strip, pane] {
            set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, true);
        }
        for p in [
            Pane::Charts,
            Pane::SteadyReadings,
            Pane::Sound,
            Pane::Scope,
            Pane::Distributions,
        ] {
            if p != pane {
                set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
            }
        }
        let ctx = themed();
        let pass = |app: &mut TimegrapherApp| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1440.0, 1400.0),
                )),
                ..Default::default()
            };
            ctx.run(input, |ctx| app.panels(ctx))
        };
        app.bench.results.steady = Some((app.bench.take.rev, steady::compute(&log, None)));
        let mut out = pass(&mut app);
        for _ in 0..3 {
            out = pass(&mut app);
        }
        let at = |label: &str| -> Vec<f32> {
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(c.shape.visual_bounding_rect().center().x)
                    }
                    _ => None,
                })
                .collect()
        };
        for label in ["1:00", "4:00", "6:00"] {
            let xs = at(label);
            assert_eq!(xs.len(), 2, "{pane:?} {label}, on it and the strip: {xs:?}");
            assert!((xs[0] - xs[1]).abs() < 1.0, "{pane:?} {label}: {xs:?}");
        }
    }
}

/// Readings Over Time ends at the take's end on its own clock; joined, at
/// the end of what the tests read, even past the last window, and never
/// short of that window (Trevor on #1256).
#[test]
fn readings_over_time_ends_where_its_clock_does() {
    let app = synthetic(310.0, 20.0);
    let log = steady::log_of(app.bench.recording.live.as_ref().unwrap()).unwrap();
    let mut s = steady::compute(&log, None);
    let joined = steady::Opts::default();
    s.upto_s = 0.0;
    let windows = steady::readings_end(&s, joined);
    assert!(windows > 200.0, "{windows}");
    s.upto_s = windows + 60.0;
    assert_eq!(steady::readings_end(&s, joined), windows + 60.0);
    let own = steady::Opts {
        take_span: Some((0.0, 370.0)),
        ..joined
    };
    assert_eq!(steady::readings_end(&s, own), 370.0);
}

/// With a position marked, Readings Over Time reads that position's
/// stretches joined end to end, on a clock of their own: its axis says
/// whose time it is, and none says so on the take's own (Hugh on #1256).
#[test]
fn joined_readings_over_time_says_whose_time_it_is() {
    for joined in [false, true] {
        let mut app = synthetic(310.0, 20.0);
        app.bench.panes_view.strip.horizontal = true;
        app.bench
            .panes_view
            .steady_series
            .insert(steady::View::Readings, [true, false, false]);
        for p in [Pane::Strip, Pane::SteadyReadings] {
            set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, true);
        }
        for p in [Pane::Charts, Pane::Sound, Pane::Scope, Pane::Distributions] {
            set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
        }
        if joined {
            app.bench.take.brush = Some(Position::DialDown);
            let end = app.latest_s();
            app.paint_position(0.0, end);
        }
        let log = steady::log_of(app.bench.recording.live.as_ref().unwrap()).unwrap();
        app.bench.results.steady = Some((app.bench.take.rev, steady::compute(&log, None)));
        let ctx = themed();
        let mut out = None;
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1440.0, 1400.0),
                )),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| app.panels(ctx)));
        }
        let titled =
            out.unwrap().shapes.iter().any(
                |c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "Time in DD"),
            );
        assert_eq!(
            titled,
            joined,
            "joined {joined}: {:?}",
            app.bench.session.stretches()
        );
    }
}

/// Joined, Readings Over Time keeps its own span and width: neither the
/// take's span nor the strip's width, which would line a clock of its
/// own up with the take's (Trevor on #1256).
#[test]
fn joined_readings_over_time_keeps_its_own_span_and_width() {
    let mut app = synthetic(60.0, 0.0);
    let take = app.steady_opts(steady::View::Readings);
    assert_eq!(take.take_span, app.take_span());
    assert!(take.take_span.is_some() && take.joined_in.is_none());
    app.bench.take.brush = Some(Position::DialDown);
    let end = app.latest_s();
    app.paint_position(0.0, end);
    let joined = app.steady_opts(steady::View::Readings);
    assert_eq!((joined.take_span, joined.joined_in), (None, Some("DD")));
    // Under the strip lying across, only the take's clock takes its width.
    let ctx = themed();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        crate::theme::note_time_span(ctx, egui::Rangef::new(100.0, 900.0));
        let left = 100.0 - crate::theme::time_gutter(ctx);
        assert_eq!(steady::readings_width(ctx, left, take), Some(900.0 - left));
        assert_eq!(steady::readings_width(ctx, left, joined), None);
    });
}

/// A slow watch's Distributions facts box gives its figures with a true
/// minus (#1416), in rows on the plot rather than a line above it
/// (#1528).
#[test]
fn the_distributions_facts_give_negative_figures_a_true_minus() {
    let spread = |t: f64| 0.7 * (((t / 10.0) as usize * 7) % 30) as f64 / 29.0;
    let mut app = synthetic_varying(300.0, -12.0, spread);
    app.update_dist_readings(None);
    let ctx = themed();
    fn texts(shape: &egui::Shape, into: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => into.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1400.0, 300.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.histogram(ui, SeriesKind::Rate));
        });
        all.clear();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
    }
    // The title line, then the box's names and values; no summary line.
    assert!(all.iter().any(|t| t == "Rate"), "{all:?}");
    for name in ["Readings", "Median", "Middle 80%"] {
        assert!(all.iter().any(|t| t == name), "{name}: {all:?}");
    }
    assert!(!all.iter().any(|t| t.contains(" · median ")), "{all:?}");
    let median = all
        .iter()
        .find(|t| t.starts_with('\u{2212}') && t.ends_with(" s/d") && !t.contains(" to "))
        .unwrap_or_else(|| panic!("{all:?}"));
    assert!(!median.contains('-'), "{median}");
    let middle = all
        .iter()
        .find(|t| t.contains(" to "))
        .unwrap_or_else(|| panic!("{all:?}"));
    assert!(middle.starts_with('\u{2212}'), "{middle}");
    assert!(middle.contains(" to \u{2212}"), "{middle}");
    assert!(!middle.contains(" -"), "{middle}");
}

/// A watch running slow puts the Charts' rate scale and the
/// Distributions' axis below zero, and every number there carries a true
/// minus, not a hyphen (#1402).
#[test]
fn negative_axis_numbers_carry_a_true_minus() {
    let spread = |t: f64| 0.7 * (((t / 10.0) as usize * 7) % 30) as f64 / 29.0;
    let mut app = synthetic_varying(300.0, -12.0, spread);
    app.bench.panes_view.hist_readings = true;
    app.update_dist_readings(None);
    let ctx = themed();
    fn texts(shape: &egui::Shape, into: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => into.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    type Pane = fn(&mut TimegrapherApp, &mut egui::Ui);
    let panes: [(&str, Pane); 2] = [
        ("Charts", |app, ui| app.charts_pane(ui)),
        ("Distributions", |app, ui| {
            app.histogram(ui, SeriesKind::Rate)
        }),
    ];
    for (name, pane) in panes {
        let mut all = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(900.0, 400.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| pane(&mut app, ui));
            });
            all.clear();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        }
        let minus = all.iter().filter(|t| t.starts_with('\u{2212}')).count();
        assert!(minus >= 2, "{name}: {all:?}");
        let hyphen = all
            .iter()
            .find(|t| t.starts_with('-') && t[1..].starts_with(|c: char| c.is_ascii_digit()));
        assert!(hyphen.is_none(), "{name}: {hyphen:?} in {all:?}");
    }
}

/// The Charts pane's last chart keeps its time labels inside the pane,
/// with all three charts on, at the guide figure's size and shorter
/// (#1436): `stacked` counts each gap's layout spacing (#1528).
#[test]
fn the_last_charts_time_labels_stay_inside_the_pane() {
    let mut app = synthetic(300.0, 5.0);
    app.bench.panes_view.chart_series = [true; 3];
    let ctx = themed();
    fn bottoms(shape: &egui::Shape, into: &mut Vec<(f32, String)>) {
        match shape {
            egui::Shape::Text(t) => into.push((
                shape.visual_bounding_rect().bottom(),
                t.galley.text().to_string(),
            )),
            egui::Shape::Vec(v) => v.iter().for_each(|s| bottoms(s, into)),
            _ => {}
        }
    }
    for (w, h) in [
        (1800.0, 1000.0),
        (900.0, 450.0),
        (1280.0, 700.0),
        (900.0, 300.0),
    ] {
        let (mut texts, mut inner) = (Vec::new(), 0.0);
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    inner = ui.max_rect().bottom();
                    app.charts_pane(ui);
                });
            });
            texts.clear();
            out.shapes
                .iter()
                .for_each(|c| bottoms(&c.shape, &mut texts));
        }
        assert_eq!(app.bench.panes_view.charts_drawn, [true; 3], "{w}x{h}");
        let lowest = texts.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        // The lowest text is a time label, and it ends inside the pane.
        assert!(lowest.1.contains(':'), "{w}x{h}: lowest text {lowest:?}");
        assert!(lowest.0 <= inner + 0.5, "{w}x{h}: {lowest:?} below {inner}");
    }
}

/// No scales with nothing behind them (#1973): before anything is open,
/// while a take opens and before a take's first reading, the Charts pane
/// draws one line in place of its charts, and no "0:00.0" or "0.0°".
#[test]
fn the_charts_draw_no_scales_before_there_is_a_reading() {
    let ctx = themed();
    let draw = |app: &mut TimegrapherApp| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1280.0, 700.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.charts_pane(ui));
        });
        painted_text(&out)
    };
    let scales = |text: &str| text.contains("0:00") || text.contains('°') || text.contains("s/d");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let text = draw(&mut app);
    assert!(
        text.contains("Listen to a watch or open a recording"),
        "{text}"
    );
    assert!(!scales(&text), "{text}");
    // Opening a take.
    let (_tx, rx) = std::sync::mpsc::channel();
    app.bench.recording.batch = Some(Batch {
        rx,
        progress: Default::default(),
        cancel: Default::default(),
        duration_s: None,
        label: String::new(),
        started: Instant::now(),
        files: 14,
        first: String::new(),
        last: String::new(),
        stretches: Vec::new(),
        settles: Vec::new(),
        order_note: None,
    });
    let text = draw(&mut app);
    assert!(text.contains("Opening the take"), "{text}");
    assert!(!scales(&text), "{text}");
    // A take with no reading yet, then with its readings.
    let mut app = synthetic(60.0, 20.0);
    let trend = std::mem::take(&mut app.bench.results.trend);
    let text = draw(&mut app);
    assert!(text.contains("begin with the first reading"), "{text}");
    assert!(!scales(&text), "{text}");
    app.bench.results.trend = trend.clone();
    let text = draw(&mut app);
    assert!(app.charts_waiting().is_none());
    assert!(scales(&text), "{text}");
}

/// The Charts pane's words where it has nothing to draw, in place of an
/// empty scale (#2183): readings that hear no watch, readings short of a
/// whole Average Over, and charts turned on with no figure yet.
#[test]
fn the_charts_say_why_they_are_empty() {
    let ctx = themed();
    let draw = |app: &mut TimegrapherApp| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1280.0, 700.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.charts_pane(ui));
        });
        painted_text(&out)
    };
    let scales = |text: &str| text.contains("0:00") || text.contains('°') || text.contains("s/d");
    let mut app = synthetic(60.0, 20.0);
    let trend = app.bench.results.trend.clone();
    // Readings that hear no watch, as of silence: words, not an empty
    // "0 s/d" scale, listening and stopped alike (#2183).
    let silent: Vec<TrendPoint> = trend
        .iter()
        .map(|p| TrendPoint {
            t: p.t,
            rate_s_per_day: None,
            amplitude_deg: None,
            amplitude_even_deg: None,
            amplitude_odd_deg: None,
            beat_error_unlock_ms: None,
            beat_error_ms: None,
            rate_error_s_per_day: None,
            amplitude_error_deg: None,
            beat_error_unlock_error_ms: None,
            heard: false,
        })
        .collect();
    // Here the cards read the watch, so it is a reading short of a whole
    // Average Over, as at 1 min a minute after the watch arrives (Walter
    // on #2449), not none heard.
    app.bench.results.trend = silent;
    let text = draw(&mut app);
    assert!(text.contains("covers a whole"), "{text}");
    assert!(!text.contains("No watch heard"), "{text}");
    assert!(!scales(&text), "{text}");
    // True silence: none heard, as the cards say; stopped, then listening.
    let mut quiet = super::tests::silent(15);
    assert!(quiet.cards_unheard().is_some());
    let text = draw(&mut quiet);
    assert!(
        text.contains("No watch heard in this take: no reading has a figure to chart."),
        "{text}"
    );
    assert!(!scales(&text), "{text}");
    let base = std::env::temp_dir().join(format!("tg-charts-quiet-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let _tx = super::tests::queued_capture(&mut quiet, &base);
    assert!(quiet.running());
    let text = draw(&mut quiet);
    assert!(
        text.contains("No watch heard yet: the charts begin when one is heard."),
        "{text}"
    );
    assert!(!scales(&text), "{text}");
    let _ = std::fs::remove_dir_all(&base);
    // Beat Error alone turned on, with no beat error read yet: what the
    // charts wait for, not an empty scale.
    let mut no_be = trend.clone();
    for p in &mut no_be {
        (p.beat_error_ms, p.beat_error_unlock_ms) = (None, None);
    }
    app.bench.results.trend = no_be;
    app.bench.panes_view.chart_series = [false, false, true];
    let text = draw(&mut app);
    assert!(
        text.contains("No reading in this take has a figure for the charts turned on."),
        "{text}"
    );
    assert!(!scales(&text), "{text}");
}

/// A reading alone, as between two gaps or a long Average Over's first,
/// is drawn as a dot: egui_plot draws a line of one point 0.9 pt across,
/// so the chart stood empty beside a card with a rate (#2183).
#[test]
fn a_reading_alone_is_a_dot() {
    let ctx = themed();
    let mut app = synthetic(60.0, 20.0);
    let one = app
        .bench
        .results
        .trend
        .iter()
        .rev()
        .find(|p| p.rate_s_per_day.is_some() && p.t <= app.paper_latest_s())
        .cloned()
        .expect("a reading");
    app.bench.results.trend = vec![one];
    let dots = |app: &mut TimegrapherApp| {
        let mut n = 0;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1280.0, 700.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.charts_pane(ui));
            });
            n = out
                .shapes
                .iter()
                .filter(|c| matches!(&c.shape, egui::Shape::Circle(d) if d.radius >= 2.0))
                .count();
        }
        n
    };
    assert!(app.charts_waiting().is_none());
    assert_eq!(dots(&mut app), 1);
}

/// Rate and amplitude every half second for `hours`, wandering, with an odd
/// reading now and then.
fn long_run(like: TrendPoint, hours: u32) -> Vec<TrendPoint> {
    (1..=hours * 7200)
        .map(|i| {
            let odd = if i % 19_973 == 0 { 30.0 } else { 0.0 };
            let wander = f64::from(i * 7919 % 1009) / 1009.0;
            TrendPoint {
                t: f64::from(i) * 0.5,
                rate_s_per_day: Some(5.0 + wander + odd),
                amplitude_deg: Some(280.0 + 4.0 * wander - odd),
                amplitude_even_deg: Some(281.0 + 4.0 * wander),
                amplitude_odd_deg: (i % 9 != 0).then_some(279.0 + 4.0 * wander),
                ..like
            }
        })
        .collect()
}

/// A chart of 65 hours hands over little more than one of 30 minutes, zoomed
/// in or not, and keeps what it worked out while nothing it rests on
/// changes: gone through whole for every frame, two days of readings left
/// the window well behind the mouse. Zoomed to seconds it hands over those
/// alone: the dashes of the rest took all the memory there was (#4264).
#[test]
fn a_chart_of_65_hours_draws_little_more_than_one_of_30_minutes() {
    let mut app = synthetic(40.0, 5.0);
    let like = *app.bench.results.trend.last().expect("a reading");
    let px = 2400.0;
    let kind = SeriesKind::Rate;
    let draw = |app: &mut TimegrapherApp, hours: f64| {
        let lines = charts::chart_lines(kind, 10.0, &theme::DARK).0;
        app.bench.recording.live = None;
        app.chart_drawn(kind, &lines, Some((0.0, hours * 3600.0)), px)
    };
    let show = |app: &mut TimegrapherApp, from: f64, to: f64| {
        app.bench.results.chart_kept[0]
            .as_mut()
            .expect("kept")
            .shown = (from, to);
    };
    let points = |d: &charts::ChartDrawn| -> Vec<[f64; 2]> { d.runs[0].concat() };
    app.put_trend(long_run(like, 65));
    let whole = draw(&mut app, 65.0);
    assert!(whole.crowded);
    let all = points(&whole);
    assert!(all.len() <= 2400 * 16, "{}", all.len());
    let odd = all.iter().filter(|p| p[1] > 30.0).count();
    assert_eq!(odd, 65 * 7200 / 19_973);
    let again = draw(&mut app, 65.0);
    assert!(std::sync::Arc::ptr_eq(&whole, &again));
    // Zoomed to 30 minutes, those are drawn whole on the same scale, with
    // room to pan in and no more.
    let zoom = (3600.0 * 20.0, 3600.0 * 20.5);
    show(&mut app, zoom.0, zoom.1);
    let near = draw(&mut app, 65.0);
    assert!(!near.crowded);
    assert_eq!(near.y_range, whole.y_range);
    let shown = |p: &&[f64; 2]| p[0] >= zoom.0 && p[0] <= zoom.1;
    assert_eq!(points(&near).iter().filter(shown).count(), 3601);
    assert!(points(&near).len() <= 2 * 3601 + 6);
    // To ten seconds.
    show(&mut app, zoom.0, zoom.0 + 10.0);
    assert!(points(&draw(&mut app, 65.0)).len() <= 47);
    // Read again: worked out again.
    app.put_trend(long_run(like, 64));
    let read = draw(&mut app, 65.0);
    assert!(!std::sync::Arc::ptr_eq(&near, &read));
    // Half an hour is drawn whole.
    app.put_trend(long_run(like, 1).into_iter().take(3600).collect());
    show(&mut app, 0.0, 1800.0);
    assert_eq!(points(&draw(&mut app, 0.5)).len(), 3600);
}

/// The values under the pointer are read from every reading, not from those
/// a thinned chart draws, as they were from the whole line.
#[test]
fn the_values_under_the_pointer_are_every_readings() {
    let app = synthetic(40.0, 5.0);
    let like = *app.bench.results.trend.last().expect("a reading");
    let mut trend = long_run(like, 2);
    // A stretch with no reading.
    trend.retain(|p| !(3000.0..3060.0).contains(&p.t));
    for l in charts::chart_lines(SeriesKind::Amplitude, 10.0, &theme::DARK).0 {
        let whole: Vec<_> = (trend.iter())
            .filter_map(|p| (l.of)(p).map(|v| [p.t, v]))
            .collect();
        for i in 0..14_500 {
            let x = f64::from(i) * 0.51 - 3.0;
            let near = charts::around(&trend, x, l.of);
            assert_eq!(value_at(&near, x), value_at(&whole, x), "{} at {x}", l.name);
        }
    }
}

/// Every pixel of two days on a chart shows the lowest and the highest of
/// its readings, a dashed line's too: its dashes are left out where they
/// would hide one.
#[test]
fn every_pixel_of_a_long_chart_reaches_its_readings() {
    let mut app = synthetic(40.0, 5.0);
    let like = *app.bench.results.trend.last().expect("a reading");
    app.put_trend(long_run(like, 49));
    let (px, span) = (1200.0, 49.0 * 3600.0);
    let lines = charts::chart_lines(SeriesKind::Amplitude, 10.0, &theme::DARK).0;
    let long = app.chart_drawn(SeriesKind::Amplitude, &lines, Some((0.0, span)), px);
    assert!(long.crowded);
    let reach = |pts: &mut dyn Iterator<Item = [f64; 2]>| {
        let mut reach = vec![(f64::INFINITY, f64::NEG_INFINITY); 1201];
        for [t, v] in pts {
            let r = &mut reach[(t / span * px) as usize];
            *r = (r.0.min(v), r.1.max(v));
        }
        reach
    };
    for (l, runs) in lines.iter().zip(&long.runs) {
        let trend = &app.bench.results.trend;
        let mut whole = trend.iter().filter_map(|p| (l.of)(p).map(|v| [p.t, v]));
        let drawn = reach(&mut runs.iter().flatten().copied());
        for (at, w) in reach(&mut whole).into_iter().enumerate() {
            // A column of time may lie over two pixels, its lowest reading
            // in either.
            let near = &drawn[at.saturating_sub(1)..(at + 2).min(drawn.len())];
            let low = near.iter().fold(f64::INFINITY, |a, d| a.min(d.0));
            let high = near.iter().fold(f64::NEG_INFINITY, |a, d| a.max(d.1));
            assert!(low <= w.0 && high >= w.1, "{} {at}: {w:?}", l.name);
        }
    }
    // Painted solid, not in dashes, each a shape of its own.
    let out = themed().run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            egui_plot::Plot::new("long").show(ui, |p| {
                charts::draw_chart(p, (&lines, &long), None, (false, false), false)
            })
        });
    });
    let (mut dashes, mut colours) = (0, Vec::new());
    for c in &out.shapes {
        match &c.shape {
            egui::Shape::LineSegment { stroke, .. }
                if lines.iter().any(|l| l.color == stroke.color) =>
            {
                dashes += 1;
            }
            egui::Shape::Path(p) if p.points.len() > 1000 => {
                if let egui::epaint::ColorMode::Solid(c) = p.stroke.color {
                    colours.push(c);
                }
            }
            _ => {}
        }
    }
    assert_eq!(dashes, 0);
    // Tock, Tick and the average over them, each told from the others.
    let pal = &theme::DARK;
    assert_eq!(colours, [pal.tock, pal.tick, pal.trace_amplitude]);
    // And so are their marks in the key, the picture's of Export… too.
    let key = app.drawn_key([false, true, false], pal);
    let marks: Vec<_> = key.into_iter().map(|(_, c, under)| (c, under)).collect();
    let solid = [pal.trace_amplitude, pal.tick, pal.tock].map(|c| (c, None));
    assert_eq!(marks, solid);
}

/// The charts zoom in to two seconds and no further, as the strip does:
/// their readings are half a second apart, and nothing shows between them.
#[test]
fn the_charts_zoom_in_no_further_than_the_strip() {
    let mut app = synthetic(60.0, 20.0);
    set_pane_visible(&mut app.bench.panes_view.panes.tiles, Pane::Charts, true);
    for p in [Pane::Strip, Pane::Sound, Pane::Scope, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    let ctx = themed();
    let mut pass = |events: Vec<egui::Event>| {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1440.0, 1000.0));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.panels(ctx));
        let kept = app.bench.results.chart_kept.iter().flatten().next();
        kept.map_or(0.0, |k| k.shown.1 - k.shown.0)
    };
    let at = egui::Event::PointerMoved(egui::pos2(700.0, 600.0));
    for _ in 0..4 {
        pass(vec![at.clone()]);
    }
    let whole = pass(Vec::new());
    assert!(whole > 50.0, "{whole}");
    for _ in 0..4 {
        pass(vec![at.clone(), egui::Event::Zoom(50.0)]);
    }
    let near = pass(vec![at]);
    assert!((near - 2.0).abs() < 1e-6, "{near}");
}

/// What a chart draws is worked out again when its readings are read again,
/// though at the same times; and as new ones come in while listening, once
/// they have moved it far enough to see. Stopped, it always draws them all
/// (Vernon 418 on #4305).
#[test]
fn a_charts_lines_stand_only_while_its_readings_do() {
    let base = std::env::temp_dir().join(format!("tg-4264-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let mut app = synthetic(40.0, 5.0);
    let like = *app.bench.results.trend.last().expect("a reading");
    let run = long_run(like, 65);
    let last = *run.last().expect("a reading");
    let draw = |app: &mut TimegrapherApp| {
        let lines = charts::chart_lines(SeriesKind::Rate, 10.0, &theme::DARK).0;
        let take = (0.0, last.t + 100.0);
        app.chart_drawn(SeriesKind::Rate, &lines, Some(take), 2400.0)
    };
    let same = std::sync::Arc::ptr_eq;
    let add = |app: &mut TimegrapherApp, after: f64| {
        let t = last.t + after;
        app.bench.results.trend.push(TrendPoint { t, ..last });
    };
    app.put_trend(run.clone());
    let first = draw(&mut app);
    let mut other = run;
    for p in &mut other {
        p.rate_s_per_day = Some(9.0);
    }
    app.put_trend(other);
    let read = draw(&mut app);
    assert!(!same(&first, &read));
    assert_eq!(read.runs[0][0][0][1], 9.0);
    add(&mut app, 0.5);
    let stopped = draw(&mut app);
    assert!(!same(&read, &stopped));
    // Listening, a quarter of a pixel is some 24 s.
    let (capture, _tx) = quiet_input(&base);
    app.bench.recording.capture = Some(capture);
    add(&mut app, 10.0);
    assert!(same(&stopped, &draw(&mut app)));
    add(&mut app, 30.0);
    let on = draw(&mut app);
    assert!(!same(&stopped, &on));
    app.bench.results.trend.pop();
    assert!(!same(&on, &draw(&mut app)));
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}
