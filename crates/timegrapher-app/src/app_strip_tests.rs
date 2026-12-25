//! The strip, headless: a steady watch's trace runs on through a gap,
//! as core reads its beats on true time; Fit, and dragging to look back.

use super::tests::{synthetic, themed};
use super::*;
use timegrapher_core::beats::Beat;
use timegrapher_core::breaks::{renumber, Break};

/// Four minutes of a steady watch at 28,800 bph with 0.3 ms beat error,
/// paused for half an hour and a fraction of a beat after two minutes:
/// its beats as core numbers them across the pause, and the pause.
#[expect(
    clippy::disallowed_methods,
    reason = "a test's take fixture, numbered as core numbers a take opened"
)]
fn paused_take() -> (BeatLog, Vec<Break>) {
    let (p, at, gap_s) = (0.125, 120.0, 1800.0371);
    let mut beats: Vec<Beat> = Vec::new();
    for k in 0.. {
        let t = k as f64 * p + if k % 2 == 0 { 3e-4 } else { -3e-4 };
        let audio = if t < at {
            t
        } else if t >= at + gap_s {
            t - gap_s
        } else {
            continue;
        };
        if audio > 240.0 {
            break;
        }
        let index = beats.last().map_or(0, |l| {
            l.index + ((audio - l.time) / p).round().max(1.0) as i64
        });
        beats.push(Beat {
            index,
            time: audio,
            quality: 1.0,
        });
    }
    let breaks = vec![Break { audio_s: at, gap_s }];
    renumber(&mut beats, &mut Vec::new(), &breaks, &[], 28800);
    let log = BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 240.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    (log, breaks)
}

/// A steady take paused for half an hour fits the narrowest strip, with
/// Auto-Centre off or on: on true time its beats after the pause lie on
/// the line of those before, where on audio seconds they stood 37 ms off.
#[test]
fn a_steady_take_runs_on_through_a_pause_on_the_strip() {
    for follow in [false, true] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.panes_view.follow = follow;
        let (log, breaks) = paused_take();
        app.put_take_breaks(Some(breaks.clone()), None);
        app.show_log(log, "paused".into(), vec![], vec![]);
        let half = app.bench.panes_view.strip.half_width_ms;
        assert!(half <= 1.0, "follow {follow}: ±{half} ms");
        let live = app.bench.recording.live.as_ref().unwrap();
        let anchor = app.bench.recording.anchor.unwrap();
        for b in live.beats() {
            let lead = anchor.lead_on_true(b, 0.125, &breaks, app.take_rate_clock());
            assert!(lead.abs() < half, "{} at {}: {lead}", b.index, b.time);
        }
    }
}

/// Fit stays on and keeps the whole session in view frame by frame;
/// zooming or panning the strip's time turns it off, its width doesn't.
#[test]
fn fit_follows_the_take_until_the_strip_is_zoomed_or_panned() {
    let mut app = synthetic(40.0, 0.0);
    app.fit_strip();
    // As if the session had grown since the last frame.
    app.bench.panes_view.strip.set_span(10.0);
    app.follow_fit();
    let end = app.take_span().unwrap().1;
    assert!((app.bench.panes_view.strip.span_s - end).abs() < 1e-9);
    app.apply_strip_input(
        StripInput {
            width_factor: 2.0,
            ..Default::default()
        },
        end,
    );
    assert!(
        app.bench.panes_view.strip_fit,
        "the width is not the strip's time"
    );
    app.apply_strip_input(
        StripInput {
            span_factor: 0.5,
            ..Default::default()
        },
        end,
    );
    assert!(!app.bench.panes_view.strip_fit);
    let zoomed = app.bench.panes_view.strip.span_s;
    app.follow_fit();
    assert_eq!(
        app.bench.panes_view.strip.span_s, zoomed,
        "off, it leaves the length alone"
    );
    app.fit_strip();
    app.apply_strip_input(
        StripInput {
            time_shift_s: -5.0,
            ..Default::default()
        },
        end,
    );
    assert!(!app.bench.panes_view.strip_fit);
}

/// Fit is one fixed switch: the strip's toolbar is as wide with it on
/// as off, so nothing after it moves.
#[test]
fn the_fit_switch_never_moves_the_strip_toolbar() {
    let mut app = synthetic(40.0, 0.0);
    let ctx = themed();
    let width = |app: &mut TimegrapherApp| {
        let mut w = 0.0;
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    w = ui
                        .horizontal(|ui| app.strip_settings(ui))
                        .response
                        .rect
                        .width();
                });
            });
        }
        w
    };
    app.bench.panes_view.strip_fit = false;
    let off = width(&mut app);
    app.fit_take();
    assert!(app.bench.panes_view.strip_fit, "an opened take is fitted");
    let on = width(&mut app);
    assert_eq!(off, on);
}

#[test]
fn dragging_the_strip_looks_back_and_returns() {
    let mut app = synthetic(40.0, 0.0);
    let latest = app.latest_s();
    let back = StripInput {
        time_shift_s: -5.0,
        ..Default::default()
    };
    app.apply_strip_input(back, app.strip_end_s());
    assert!((app.strip_end_s() - (latest - 5.0)).abs() < 1e-6);
    let forward = StripInput {
        time_shift_s: 20.0,
        ..Default::default()
    };
    app.apply_strip_input(forward, app.strip_end_s());
    assert_eq!(
        app.bench.panes_view.strip_end, None,
        "past the newest beat follows live again"
    );

    app.bench.panes_view.follow = true;
    let slide = StripInput {
        lead_shift_ms: 1.0,
        ..Default::default()
    };
    let before = app.bench.recording.anchor.unwrap().time;
    app.apply_strip_input(slide, app.strip_end_s());
    assert!((app.bench.recording.anchor.unwrap().time - before - 0.001).abs() < 1e-12);
    assert!(
        !app.bench.panes_view.follow,
        "sliding by hand ends auto-centring"
    );

    // Zoomed out within the 40 s take.
    app.bench.panes_view.strip.set_span(15.0);
    let zoom = StripInput {
        span_factor: 2.0,
        width_factor: 0.5,
        ..Default::default()
    };
    app.apply_strip_input(zoom, app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, 30.0);
    assert_eq!(app.bench.panes_view.strip.half_width_ms, 5.0);

    // Live, a zoom keeps the newest beat at the edge: the moment the
    // cards and the Profile show stays put.
    let end = app.strip_end_s();
    let zoom = StripInput {
        span_factor: 0.5,
        zoom_at: Some(end - 15.0),
        ..Default::default()
    };
    app.apply_strip_input(zoom, end);
    assert_eq!(app.bench.panes_view.strip.span_s, 15.0);
    assert_eq!(
        app.bench.panes_view.strip_end, None,
        "a zoom while live stays live"
    );

    // Looking back, a zoom about a time keeps that time where it was on
    // the strip.
    app.bench.panes_view.strip.set_span(30.0);
    app.apply_strip_input(back, app.strip_end_s());
    let end = app.strip_end_s();
    let at = end - 15.0;
    let zoom = StripInput {
        span_factor: 0.5,
        zoom_at: Some(at),
        ..Default::default()
    };
    app.apply_strip_input(zoom, end);
    assert_eq!(app.bench.panes_view.strip.span_s, 15.0);
    let now = app.bench.panes_view.strip_end.expect("looking back");
    assert!(((now - at) / 15.0 - 15.0 / 30.0).abs() < 1e-9, "{now}");
}

/// A zoom leaves the strip at a round length, never such as 3:01, and
/// the small steps a wheel turn plays out in still add up (#1068 item 3).
#[test]
fn a_zoom_leaves_a_round_length() {
    let mut app = synthetic(600.0, 0.0);
    app.bench.panes_view.strip.set_span(120.0);
    let step = StripInput {
        span_factor: 1.02,
        ..Default::default()
    };
    let mut seen = Vec::new();
    for _ in 0..20 {
        app.apply_strip_input(step, app.strip_end_s());
        let s = app.bench.panes_view.strip.span_s;
        assert_eq!(s % 60.0, 0.0, "{s}");
        seen.push(s);
    }
    assert_eq!(seen.last(), Some(&180.0), "{seen:?}");
    // Below 2 min, a 5 s step; below 10 s, whole seconds.
    app.bench.panes_view.strip.set_span(60.0);
    let zoom_in = |f: f64| StripInput {
        span_factor: f,
        ..Default::default()
    };
    app.apply_strip_input(zoom_in(0.93), app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, 55.0);
    app.bench.panes_view.strip.set_span(8.0);
    app.apply_strip_input(zoom_in(0.8), app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, 6.0);
    // Zoomed in far past the shortest length, a zoom back out starts
    // from it, not from where the zooms in were heading.
    for _ in 0..20 {
        app.apply_strip_input(zoom_in(0.5), app.strip_end_s());
    }
    assert_eq!(app.bench.panes_view.strip.span_s, StripView::MIN_SPAN_S);
    app.apply_strip_input(zoom_in(1.1), app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, 2.0);
    app.apply_strip_input(zoom_in(1.5), app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, 3.0);
    // Nor from below it when that still rounds to the shortest length.
    app.bench.panes_view.strip.set_span(2.0);
    app.apply_strip_input(zoom_in(0.76), app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, 2.0);
    app.apply_strip_input(zoom_in(1.3), app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, 3.0);
}

/// Zooming the strip's time out stops at the take's length: past it is
/// only blank paper. A length already longer, typed in, is kept.
#[test]
fn zooming_out_stops_at_the_take() {
    let mut app = synthetic(40.0, 0.0);
    let latest = app.latest_s();
    app.bench.panes_view.strip.set_span(10.0);
    let out = StripInput {
        span_factor: 10.0,
        ..Default::default()
    };
    app.apply_strip_input(out, app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, latest);
    app.bench.panes_view.strip.set_span(100.0);
    app.apply_strip_input(out, app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, 100.0);
}

/// The Tick Tock Profile and the Scope follow the strip's newest edge:
/// panning back moves the moment the Profile shows, and says it in the
/// toolbar; a hover alone changes nothing; a double-click goes back to
/// the newest beats. Where no sound was kept, or the moment is masked,
/// one line says so in place of the plot.
#[test]
fn the_sound_panes_follow_the_strips_newest_edge() {
    let mut app = synthetic(40.0, 0.0);
    let heard = app.bench.recording.live.as_ref().unwrap().tick_profiles()[0]
        .clone()
        .unwrap();
    // A kept sound every 2 s, each told apart by its beats.
    let kept = |t: f64| {
        let p = TickProfile {
            beats: t as usize,
            ..heard.clone()
        };
        let span_s = 10.0;
        (
            t,
            scope_panes::Kept {
                span_s,
                sides: [Some(p), None],
            },
        )
    };
    app.bench.results.sound_history = (5..=20).map(|k| kept(2.0 * k as f64)).collect();
    let latest = app.latest_s();
    let beats_shown = |app: &mut TimegrapherApp| {
        let end = app.strip_end_s();
        let s = app.profiles_at(end);
        s.profiles[0].as_ref().map(|p| p.beats)
    };
    let newest = beats_shown(&mut app);
    assert_eq!(newest, Some(2 * (latest as usize / 2)));
    assert_eq!(app.sound_moment(), None);
    // A hover alone moves nothing.
    let hover = StripInput {
        hover_t: Some(15.0),
        ..Default::default()
    };
    app.apply_strip_input(hover, app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip_end, None);
    assert_eq!(beats_shown(&mut app), newest);
    // Panning back moves the Profile's window end with the strip.
    let back = StripInput {
        time_shift_s: -5.0,
        ..Default::default()
    };
    app.apply_strip_input(back, app.strip_end_s());
    let end = app.strip_end_s();
    assert!((end - (latest - 5.0)).abs() < 1e-6);
    assert_eq!(beats_shown(&mut app), Some(2 * (end as usize / 2)));
    let at = length_text(end);
    assert_eq!(app.sound_moment(), Some(format!("at {at}")));
    // Masked there: one line in place of the plot.
    app.bench.take.masked = vec![(end - 15.0, end + 1.0)];
    let s = app.profiles_at(end);
    assert_eq!(s.line, Some(format!("Masked at {at}")));
    app.bench.take.masked.clear();
    // Kept nowhere near: said, not filled from either side.
    app.bench.results.sound_history.retain(|h| h.0 > end + 2.0);
    let s = app.profiles_at(end);
    assert_eq!(s.line, Some(format!("No sound kept from {at}")));
    // A double-click goes back to the newest beats.
    let reset = StripInput {
        reset: true,
        ..Default::default()
    };
    app.apply_strip_input(reset, app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip_end, None);
    assert_eq!(app.sound_moment(), None);
    assert_eq!(beats_shown(&mut app), newest);
}

/// In an upright strip each overlay's axis is a row above it, its short
/// name over its unit (#1278), whose near end's number would sit under the
/// unit: the number is left out, and hovering the row gives the scale end
/// to end.
#[test]
fn hovering_an_overlay_axis_row_gives_its_range() {
    let ctx = themed();
    let mut app = synthetic(40.0, 5.0);
    app.bench.panes_view.overlays = [true, false, false];
    app.bench.panes_view.strip.horizontal = false;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 500.0));
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
        })
    };
    for _ in 0..3 {
        pass(&mut app, Vec::new());
    }
    let out = pass(&mut app, Vec::new());
    let drawn = super::tests::painted_text(&out);
    // The first switch in the settings is Amplitude: its short name, and
    // its unit on the line under it, never "Amp. (°)" on one line.
    let at = |words: &str| {
        out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
    };
    let name = at("Amp.").unwrap_or_else(|| panic!("{drawn}"));
    let unit = at("(°)").unwrap_or_else(|| panic!("{drawn}"));
    assert!(unit.top() >= name.bottom() - 1.0, "{name:?} {unit:?}");
    assert!((unit.left() - name.left()).abs() < 0.5, "one column");
    assert!(!drawn.contains("Amp. (°)"), "{drawn}");
    assert!(!drawn.contains("Amplitude: "), "no hover yet: {drawn}");
    // The row: under the key's line, across the middle of the strip.
    let over = egui::pos2(450.0, 30.0);
    pass(&mut app, vec![egui::Event::PointerMoved(over)]);
    let hovered = super::tests::painted_text(&pass(&mut app, Vec::new()));
    let line = hovered
        .lines()
        .find(|l| l.starts_with("Amplitude: "))
        .unwrap_or_else(|| panic!("{hovered}"));
    assert!(line.contains(" to ") && line.ends_with(" °"), "{line}");
}

/// Upright with two overlays on, each axis row is two lines: its short
/// name, then its unit with the numbers on the unit's line and none on
/// the name's; and the first row's unit ends above the second row's name
/// (#1278).
#[test]
fn upright_overlay_rows_put_their_numbers_on_the_units_line() {
    let ctx = themed();
    let mut app = synthetic(40.0, 5.0);
    app.bench.panes_view.overlays = [true, true, false];
    app.bench.panes_view.strip.horizontal = false;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 500.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
        }));
    }
    let out = out.unwrap();
    let texts: Vec<(String, egui::Rect)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                egui::Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => None,
        })
        .collect();
    // Each row: a unit "(…)" and the name in the same column just over it.
    let mut rows: Vec<(egui::Rect, egui::Rect)> = texts
        .iter()
        .filter(|t| t.0.starts_with('(') && t.0.ends_with(')'))
        .filter_map(|(_, unit)| {
            texts
                .iter()
                .find(|(_, n)| {
                    (n.left() - unit.left()).abs() < 0.5 && (n.bottom() - unit.top()).abs() < 1.0
                })
                .map(|(_, name)| (*name, *unit))
        })
        .collect();
    rows.sort_by(|a, b| a.0.top().total_cmp(&b.0.top()));
    assert_eq!(rows.len(), 2, "{texts:?}");
    for (name, unit) in &rows {
        let on = |line: &egui::Rect| {
            texts
                .iter()
                .filter(|(_, r)| {
                    r.left() > name.right() && (r.center().y - line.center().y).abs() < 1.0
                })
                .count()
        };
        assert!(on(unit) > 0, "numbers on the unit's line: {texts:?}");
        assert_eq!(on(name), 0, "none on the name's line: {texts:?}");
    }
    assert!(rows[0].1.bottom() <= rows[1].0.top() + 0.5, "{rows:?}");
}

/// Upright, "Late" and "Early" sit on a line of their own under the ms
/// numbers, clear of the end ones (#1278: never "Late −60" or "+60Early").
#[test]
fn an_upright_strips_early_and_late_stand_clear_of_its_numbers() {
    let ctx = themed();
    let mut app = synthetic(40.0, 5.0);
    app.bench.panes_view.strip.horizontal = false;
    for width in [460.0, 900.0] {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 500.0));
        let mut out = None;
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
            }));
        }
        let out = out.unwrap();
        let texts: Vec<(String, egui::Rect)> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    egui::Rect::from_min_size(t.pos, t.galley.size()),
                )),
                _ => None,
            })
            .collect();
        let at = |w: &str| {
            texts
                .iter()
                .find(|t| t.0 == w)
                .unwrap_or_else(|| panic!("{w}: {texts:?}"))
                .1
        };
        // The ms numbers: signed, or 0, under the plot.
        let numbers: Vec<egui::Rect> = texts
            .iter()
            .filter(|t| t.0 == "0" || t.0.starts_with('+') || t.0.starts_with('−'))
            .map(|t| t.1)
            .filter(|r| r.top() > at("Late").top() - 30.0)
            .collect();
        assert!(!numbers.is_empty(), "{texts:?}");
        for word in ["Late", "Early"] {
            let w = at(word);
            // Inside the pane, never cut off at its foot.
            assert!(w.bottom() <= screen.bottom(), "{word} {w:?} in {screen:?}");
            for n in &numbers {
                assert!(w.top() >= n.bottom() - 1.0, "{word} {w:?} under {n:?}");
            }
            for (other, r) in texts.iter().filter(|t| t.0 != word) {
                assert!(
                    !w.expand(2.0).intersects(*r),
                    "{word} {w:?} runs into {other} {r:?}"
                );
            }
        }
    }
}

/// Lying across, an overlay's axis is a column right of the strip under
/// its short name, its unit on the line under that, and nothing at its
/// foot; hovering the name gives it in full. The column is as wide as
/// its widest text, narrower than the full name would need.
#[test]
fn an_overlay_axis_column_says_its_short_name_over_its_unit() {
    let ctx = themed();
    let mut app = synthetic(40.0, 5.0);
    app.bench.panes_view.overlays = [true, false, false];
    app.bench.panes_view.strip.horizontal = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 500.0));
    let pass = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
        })
    };
    for _ in 0..3 {
        pass(&mut app, Vec::new());
    }
    let out = pass(&mut app, Vec::new());
    let at = |words: &str| {
        out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
    };
    let name = at("Amp.").expect("the short name");
    let unit = at("(°)").expect("the unit");
    assert!(unit.top() >= name.bottom() - 1.0, "{name:?} {unit:?}");
    assert!((unit.left() - name.left()).abs() < 0.5, "one column");
    assert!(at("°").is_none(), "no unit at the foot");
    let drawn = super::tests::painted_text(&out);
    assert!(!drawn.contains("Amplitude"), "{drawn}");
    // The column ends at the pane's right, narrower than a 58 pt one.
    assert!(screen.right() - name.left() < 58.0, "{name:?}");
    pass(&mut app, vec![egui::Event::PointerMoved(name.center())]);
    let hovered = super::tests::painted_text(&pass(&mut app, Vec::new()));
    assert!(hovered.contains("Amplitude (°)"), "{hovered}");
}

/// Lying across with all three readings on, the overlay axes' columns
/// run left to right in the toolbar's order, each clear of the one before
/// (its name, unit and numbers), and the last ends inside the pane.
#[test]
fn overlay_axis_columns_lie_side_by_side() {
    let ctx = themed();
    let mut app = synthetic(40.0, 5.0);
    app.bench.panes_view.overlays = [true, true, true];
    app.bench.panes_view.strip.horizontal = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 500.0));
    let mut out = None;
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
        }));
    }
    let out = out.unwrap();
    let texts: Vec<(String, egui::Rect)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                egui::Rect::from_min_size(t.pos, t.galley.size()),
            )),
            _ => None,
        })
        .collect();
    let at = |words: &str| {
        texts
            .iter()
            .find(|(t, _)| t == words)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("{words}: {texts:?}"))
    };
    let names: Vec<egui::Rect> = ["Rate", "Amp.", "B.E. U"].map(at).to_vec();
    // Every text in a column starts at its name's left and ends before
    // the next column's.
    for (k, pair) in names.windows(2).enumerate() {
        let (this, next) = (pair[0], pair[1]);
        let widest = texts
            .iter()
            .filter(|(_, r)| r.left() >= this.left() - 0.5 && r.left() < next.left() - 0.5)
            .filter(|(_, r)| r.left() - this.left() < 10.0)
            .map(|(_, r)| r.right())
            .fold(this.right(), f32::max);
        assert!(
            widest < next.left(),
            "column {k} runs into the next: {texts:?}"
        );
    }
    let last = names[2];
    let widest = texts
        .iter()
        .filter(|(_, r)| r.left() >= last.left() - 0.5)
        .map(|(_, r)| r.right())
        .fold(last.right(), f32::max);
    assert!(widest <= screen.right(), "the last column leaves the pane");
}

/// A masked beat is drawn faint, under the hatching: 30% of its colour
/// over the strip's ground, opaque so crowded dots don't add up to full
/// strength, and painted before the hatching (#1068 item 2).
#[test]
fn masked_beats_are_faint_under_the_hatching() {
    let mut app = synthetic(40.0, 0.0);
    for p in [Pane::Sound, Pane::Scope, Pane::Charts, Pane::Distributions] {
        set_pane_visible(&mut app.bench.panes_view.panes.tiles, p, false);
    }
    app.mask(20.0, 30.0);
    let ctx = themed();
    let mut out = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1440.0, 900.0),
            )),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.unwrap();
    let vis = ctx.style().visuals.clone();
    let [tick, tock] = strip::side_colors(vis.dark_mode);
    let faint = [tick, tock].map(|c| vis.extreme_bg_color.lerp_to_gamma(c, 0.3));
    let dots: Vec<(usize, Color32)> = out
        .shapes
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match &c.shape {
            egui::Shape::Circle(d)
                if d.fill == tick || d.fill == tock || faint.contains(&d.fill) =>
            {
                Some((i, d.fill))
            }
            _ => None,
        })
        .collect();
    let first_full = dots
        .iter()
        .find(|(_, c)| !faint.contains(c))
        .expect("beats")
        .0;
    let masked: Vec<usize> = dots
        .iter()
        .filter(|(_, c)| faint.contains(c))
        .map(|d| d.0)
        .collect();
    assert!(!masked.is_empty(), "the masked beats are drawn");
    // Before the hatching and every other beat.
    let hatch = theme::palette(vis.dark_mode)
        .text_tertiary
        .gamma_multiply(theme::MASK_WASH);
    let first_line = out
        .shapes
        .iter()
        .position(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == hatch))
        .expect("the hatching");
    let last_masked = *masked.last().unwrap();
    assert!(last_masked < first_line && last_masked < first_full);
}

/// Stopped, the take's span ends at the watch's last beat, with none before
/// there is any: a heard reading whose window ends past that beat doesn't
/// run it on (#2845). With Fit on, the strip's newest edge is that end and
/// never past it (#1256).
#[test]
fn the_takes_span_ends_at_its_newest_beat_or_reading() {
    let empty = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(empty.take_span(), None);
    let mut app = synthetic(40.0, 0.0);
    let beat = app.latest_s();
    assert!(beat > 30.0, "{beat}");
    let reading = |t| TrendPoint {
        t,
        rate_s_per_day: Some(1.0),
        amplitude_deg: Some(280.0),
        amplitude_even_deg: None,
        amplitude_odd_deg: None,
        beat_error_unlock_ms: None,
        beat_error_ms: None,
        rate_error_s_per_day: None,
        amplitude_error_deg: None,
        beat_error_unlock_error_ms: None,
        heard: true,
    };
    app.bench.results.trend = vec![reading(beat - 10.0)];
    assert_eq!(app.take_span(), Some((0.0, beat)));
    app.bench.results.trend = vec![reading(beat - 10.0), reading(beat + 5.0)];
    assert_eq!(app.take_span(), Some((0.0, beat)));

    app.bench.panes_view.strip_fit = true;
    app.bench.panes_view.strip_end = None;
    assert_eq!(app.strip_end_s(), beat);
    app.bench.panes_view.strip_end = Some(1e9);
    assert_eq!(app.strip_end_s(), beat);
    app.bench.panes_view.strip_end = Some(12.0);
    assert_eq!(app.strip_end_s(), 12.0);
    app.bench.panes_view.strip_fit = false;
    app.bench.panes_view.strip_end = None;
    assert_eq!(app.strip_end_s(), beat);
}

/// Still paper has nothing to fit: Fit leaves the Length alone while the
/// paper is still, and its newest edge is the latest beat, as with Fit
/// off. Moving the paper again brings Fit back as it was.
#[test]
fn fit_waits_while_the_paper_is_still() {
    let mut app = synthetic(40.0, 0.0);
    app.fit_strip();
    app.bench.panes_view.strip.still = true;
    app.bench.panes_view.strip.set_span(10.0);
    app.follow_fit();
    assert_eq!(
        app.bench.panes_view.strip.span_s, 10.0,
        "the Length is the lap"
    );
    assert!(!app.strip_fitted());
    app.bench.panes_view.strip_fit = false;
    app.fit_strip();
    assert!(
        !app.bench.panes_view.strip_fit,
        "Fit can't be turned on over still paper"
    );
    app.bench.panes_view.strip_fit = true;
    app.bench.panes_view.strip.still = false;
    app.follow_fit();
    let end = app.take_span().unwrap().1;
    assert!(
        (app.bench.panes_view.strip.span_s - end).abs() < 1e-9,
        "moving, Fit fits again"
    );
}

/// An opened take starts with Rate Line and Parallel Guides off: they
/// follow the newest seconds' rate, a dying watch's −2174 s/d over a 67 h
/// take (#1968). Either can be turned on for the take. Listening brings
/// back the live choices, and those are what the app keeps.
#[test]
fn an_opened_take_starts_with_the_rate_line_and_guides_off() {
    let mut app = synthetic(40.0, 0.0);
    (
        app.bench.panes_view.rate_line,
        app.bench.panes_view.rate_guides,
    ) = (true, true);
    app.fit_take();
    assert_eq!(
        (
            app.bench.panes_view.rate_line,
            app.bench.panes_view.rate_guides
        ),
        (false, false)
    );
    assert!(app.strip_rate_line().is_none(), "nothing to draw them from");
    app.bench.panes_view.rate_guides = true;
    assert_eq!(
        (
            app.settings().view.rate_line,
            app.settings().view.rate_guides
        ),
        (true, true)
    );
    // A second fit of the same take keeps the live choices.
    app.fit_take();
    app.restore_live_strip();
    assert_eq!(
        (
            app.bench.panes_view.rate_line,
            app.bench.panes_view.rate_guides
        ),
        (true, true)
    );

    (
        app.bench.panes_view.rate_line,
        app.bench.panes_view.rate_guides,
    ) = (false, true);
    app.fit_take();
    app.restore_live_strip();
    assert_eq!(
        (
            app.bench.panes_view.rate_line,
            app.bench.panes_view.rate_guides
        ),
        (false, true)
    );
}

/// Time of Day on the microphone: the breaks the recorder keeps move the
/// clock on, so a time after a gap in the sound reads later by the gap.
#[test]
fn time_of_day_on_the_microphone_counts_the_recorders_breaks() {
    let base = std::env::temp_dir().join(format!("tg-app-strip-clock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    app.bench.panes_view.strip.clock = true;
    let mut r = Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap();
    let now = std::time::SystemTime::now();
    let block = |at| timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 10],
        at,
    };
    r.write(&block(now)).unwrap();
    // 100 s of sound lost between the two blocks.
    r.sound_lost(100.0);
    r.write(&block(now + std::time::Duration::from_secs(110)))
        .unwrap();
    app.bench.session.recorder = Some(r);
    let w = app
        .strip_wall(&egui::Context::default())
        .expect("a recording has a start");
    let across = w.unix_at(15.0) - w.unix_at(5.0);
    assert!(
        (across - 110.0).abs() < 1e-6,
        "{across} s from 0:05 to 0:15"
    );
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// Where the strip draws its dots, the pane drawn at one size.
fn dots_drawn(app: &mut TimegrapherApp) -> Vec<egui::Pos2> {
    let ctx = themed();
    let out = ctx.run(super::tests::screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
    });
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Circle(d) => Some(d.center),
            _ => None,
        })
        .collect()
}

/// `samples` pushed straight to the engine, which then waits for its
/// template built again: the beats never move by chance.
fn push(app: &mut TimegrapherApp, samples: &[f32]) {
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in samples.chunks(960) {
        live.push(b);
    }
}

/// Half a minute of a 21,600 watch heard on Auto.
fn heard_on_auto() -> TimegrapherApp {
    use timegrapher_core::synth::{generate, SynthConfig};
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    let live = app.bench.recording.live.as_ref().unwrap();
    let beat = scope_panes::beat_s_at(live, 0.0);
    assert_eq!(beat, 0.125, "28,800's until a rate is known");
    let cfg = SynthConfig {
        bph: 21_600,
        duration_s: 30.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    push(&mut app, &generate(&cfg, |_| 280.0, |_| 0.0).samples);
    app.poll();
    let bph = app.bench.recording.live.as_ref().unwrap().bph();
    assert_eq!(bph, Some(21_600));
    app
}

/// The watch lifted: the stand alone, its noise faint, until Auto lets the
/// beat rate go.
fn lift(app: &mut TimegrapherApp) {
    let mut x = 1_u32;
    let quiet = |_| {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (f64::from(x) / f64::from(u32::MAX) - 0.5) as f32 * 1e-4
    };
    let quiet: Vec<f32> = (0..48000 * 12).map(quiet).collect();
    push(app, &quiet);
    let bph = app.bench.recording.live.as_ref().unwrap().bph();
    assert_eq!(bph, None, "Auto let the rate go");
}

/// A 21,600 watch heard on Auto, then lifted: once core lets its beat rate
/// go, what was heard is drawn where it was, not at 28,800's spacing, and
/// Centre still works (#3810).
#[test]
fn a_take_keeps_its_strip_once_auto_lets_its_rate_go() {
    let mut app = heard_on_auto();
    app.bench.panes_view.follow = false;
    app.bench.panes_view.strip_fit = false;
    app.bench.panes_view.strip.set_span(15.0);
    app.bench.panes_view.strip_end = Some(25.0);
    app.centre();
    let anchor = |app: &TimegrapherApp| app.bench.recording.anchor.map(|a| (a.index, a.time));
    let centred = anchor(&app).expect("centred");
    let drawn = dots_drawn(&mut app);
    assert!(drawn.len() > 80, "{} dots", drawn.len());

    lift(&mut app);
    let after = dots_drawn(&mut app);
    assert_eq!(after.len(), drawn.len());
    // Within what the beats read again move by.
    let moved = after.iter().zip(&drawn).map(|(a, b)| a.distance(*b));
    let moved = moved.fold(0.0, f32::max);
    assert!(moved < 1.0, "a dot moved {moved} px");
    app.bench.recording.anchor = None;
    app.centre();
    let again = anchor(&app).expect("Centre does nothing");
    assert_eq!(again.0, centred.0);
    assert!((again.1 - centred.1).abs() < 1e-4, "{again:?} {centred:?}");
}

/// The 2 s rates of the Distributions pane stand once Auto has let the
/// beat rate go, and the strip cleared of its centre line then gets one
/// again (#3836).
#[test]
fn the_rates_and_the_centre_line_stand_once_auto_lets_the_rate_go() {
    let mut app = heard_on_auto();
    app.refresh_trend();
    app.refresh_rate_2s();
    let rates = app.bench.panes_view.dist.rate_2s.values.clone();
    assert!(rates.len() > 10, "{} rates", rates.len());
    lift(&mut app);
    app.refresh_rate_2s();
    let kept = &app.bench.panes_view.dist.rate_2s.values;
    assert!(
        kept.len() >= rates.len(),
        "{} of {}",
        kept.len(),
        rates.len()
    );
    app.bench.recording.anchor = None;
    app.poll();
    assert!(app.bench.recording.anchor.is_some(), "no centre line");
}

/// What is read again once Auto has let the beat rate go still has the
/// watch heard: the Distributions readings at another Average Over, and
/// the whole take's figures (#3919).
#[test]
fn readings_read_again_once_auto_lets_the_rate_go_stand() {
    let mut app = heard_on_auto();
    let rate = |app: &TimegrapherApp| app.whole_take().and_then(|w| w.m.rate_s_per_day);
    let before = rate(&app).expect("a rate");
    lift(&mut app);
    app.bench.take.average_s = 12.0;
    app.refresh_trend();
    app.update_dist_readings(None);
    let read = app.bench.results.dist_readings.as_ref().expect("readings");
    let rates = &read.got.0[0].y;
    assert_eq!(rates.len(), 2, "{rates:?}");
    assert!(rates.iter().all(|r| (r - 5.0).abs() < 0.05), "{rates:?}");
    let after = rate(&app).expect("a rate once let go");
    assert!((after - before).abs() < 0.05, "{after} {before}");
}

/// The Positions Test table keeps the position the watch was heard in, once
/// it is lifted to turn it over and Auto lets its beat rate go (#3919).
#[test]
fn the_positions_table_stands_once_auto_lets_the_rate_go() {
    let mut app = heard_on_auto();
    app.bench.session.listen();
    app.set_position(Position::DialDown);
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    lift(&mut app);
    let t = app.free_table(&egui::Context::default()).expect("a table");
    let row = t
        .rows
        .iter()
        .find(|r| r.0 == "Dial Up (DU)")
        .expect("a row");
    let guided::FreeCell::Read(Some(rate), ..) = row.2 else {
        panic!("{t:?}");
    };
    assert!((rate - 5.0).abs() < 0.05, "{rate}");
}

/// Time of Day on the microphone after a pause: the take's seconds already
/// run on through it, so the clock counts it once (#3812).
#[test]
fn time_of_day_on_the_microphone_counts_a_pause_once() {
    let base = std::env::temp_dir().join(format!("otg-strip-pause-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    app.bench.panes_view.strip.clock = true;
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let ten = vec![0.0_f32; 48000 * 10];
    let tx = super::tests::queued_capture(&mut app, &base);
    hear(&mut app, &tx, &ten, 2000);
    app.pause();
    app.bench.session.resume("test").unwrap();
    // A minute's pause, as Resume moves the take's clock on.
    let live = app.bench.recording.live.as_mut().unwrap();
    live.skip(60.0);
    app.bench.session.resumed_at(live.duration_s());
    let tx = super::tests::queued_capture(&mut app, &base);
    hear(&mut app, &tx, &ten, 72_000);
    assert_eq!(
        app.bench.session.recorder.as_ref().unwrap().breaks().len(),
        1
    );
    let w = app.strip_wall(&egui::Context::default()).unwrap();
    for t in [5.0, 40.0, 71.0, 79.0] {
        let read = w.unix_at(t) - w.unix_at(0.0);
        assert!((read - t).abs() < 0.01, "{read} s at the take's {t}");
    }
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// Time of Day with no recording: no clock, so the strip shows the
/// take's time alone rather than counting from now.
#[test]
fn time_of_day_without_a_recording_has_no_clock() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    app.bench.panes_view.strip.clock = true;
    assert!(app.bench.session.recorder.is_none());
    assert!(app.strip_wall(&egui::Context::default()).is_none());
}

/// Time of Day on one segment of a take opened alone: its second 0 isn't
/// the take's start, so no clock; the whole take opened has one.
#[test]
fn time_of_day_on_a_segment_opened_alone_has_no_clock() {
    use timegrapher_core::breaks::Unlisted;
    let take = std::env::temp_dir().join(format!("tg-app-strip-segment-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&take);
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(take.join(timegrapher_core::take::MANIFEST), "").unwrap();
    std::fs::write(
        take.join("session.json"),
        r#"{"started_utc": "2026-11-20T14:32:17.5Z"}"#,
    )
    .unwrap();
    for (unlisted, clock) in [(None, true), (Some(Unlisted::NotTheTake), false)] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.panes_view.strip.clock = true;
        app.bench.recording.input = Input::File;
        app.bench.keeping.opened_path = take.display().to_string();
        app.put_take_breaks(Some(Vec::new()), unlisted);
        let wall = app.strip_wall(&egui::Context::default());
        assert_eq!(wall.is_some(), clock, "{unlisted:?}: {wall:?}");
    }
    let _ = std::fs::remove_dir_all(&take);
}

/// Time of Day on an older take with session.json and no session.toml
/// (#2558): its start is read from session.json, whether the take is
/// opened as its folder or as its one sound file.
#[test]
fn time_of_day_reads_the_start_of_a_take_without_a_session_file() {
    let take = std::env::temp_dir().join(format!("tg-app-strip-older-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&take);
    std::fs::create_dir_all(&take).unwrap();
    std::fs::write(
        take.join("session.json"),
        r#"{"started_utc": "2026-10-27T21:19:00Z"}"#,
    )
    .unwrap();
    assert!(!take.join(timegrapher_core::take::MANIFEST).exists());
    let began = timegrapher_core::full_wind::unix_of_utc("2026-10-27T21:19:00Z").unwrap();
    for opened in [take.clone(), take.join("recording.flac")] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.panes_view.strip.clock = true;
        app.bench.recording.input = Input::File;
        app.bench.keeping.opened_path = opened.display().to_string();
        app.put_take_breaks(Some(Vec::new()), None);
        let wall = app
            .strip_wall(&egui::Context::default())
            .unwrap_or_else(|| panic!("{}: a start", opened.display()));
        assert!((wall.unix_at(0.0) - began).abs() < 1e-6, "{wall:?}");
    }
    let _ = std::fs::remove_dir_all(&take);
}

/// Time of Day's hover, in full: on for a take whose start isn't known it
/// says only the take's own time shows; off, or with a start, what the
/// switch does (Hugh on #2170).
#[test]
fn time_of_day_says_when_the_takes_start_is_not_known() {
    let ctx = egui::Context::default();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    let does = "Write the time of day on this computer's clock under the strip's time labels, \
                and beside the cursor's time";
    assert_eq!(app.strip_time_of_day_hint(&ctx), does);
    app.bench.panes_view.strip.clock = true;
    assert!(app.bench.session.recorder.is_none());
    assert_eq!(
        app.strip_time_of_day_hint(&ctx),
        "On. This take's start time isn't known, so only its own time shows"
    );
    let base = std::env::temp_dir().join(format!("tg-app-strip-hint-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    assert_eq!(app.strip_time_of_day_hint(&ctx), does);
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// Sends `samples` to the app as a microphone does, in 20 ms blocks
/// stamped from `from_ms`, and takes them all in.
fn hear(
    app: &mut TimegrapherApp,
    tx: &std::sync::mpsc::Sender<Event>,
    samples: &[f32],
    from_ms: u64,
) {
    let blocks = samples.chunks(960).count();
    for (k, b) in samples.chunks(960).enumerate() {
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: b.to_vec(),
            at: std::time::UNIX_EPOCH + std::time::Duration::from_millis(from_ms + 20 * k as u64),
        }))
        .unwrap();
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    let mut taken = 0;
    while taken < blocks {
        taken += app.poll_for(std::time::Duration::from_millis(500));
        assert!(
            std::time::Instant::now() < deadline,
            "took {taken} of {blocks} blocks"
        );
    }
}

/// The watch taken off the stand mid take (#2125, #2335; Hugh, Walter and
/// Vernon on #2373). While it beats, its newest beat is at the paper's
/// edge, within a beat. Once the beats stop, the paper moves on with the
/// sound the engine has finished with, and the strip says the cards'
/// wait; looking back and coming forward again go by that edge, not the
/// last beat. Once stopped, the strip ends where the cards' readings do,
/// at the watch's last beat.
#[test]
fn the_strip_moves_on_when_the_stand_goes_silent() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-strip-silent-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "silent".into());
    let tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 40.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 270.0, |_| 0.0);
    hear(&mut app, &tx, &audio.samples, 2000);
    let live = |app: &TimegrapherApp| {
        let l = app.bench.recording.live.as_ref().unwrap();
        (l.settled_s(), l.duration_s())
    };
    let end = app.strip_end_s();
    let beat = 3600.0 / 28800.0;
    let last_beat = app.latest_s();
    assert!(
        end >= last_beat && end - last_beat < beat,
        "beating, the newest beat at {last_beat} is at the edge {end}"
    );
    hear(&mut app, &tx, &vec![0.0; 48000 * 15], 42_000);
    let later = app.strip_end_s();
    let (settled, heard) = live(&app);
    assert!(app.latest_s() < last_beat + 1.0, "no beat in the silence");
    assert_eq!(later, settled, "the paper moved on to {later}");
    assert!(later > last_beat + 10.0 && later <= heard, "{later}");
    // Fit's end moves on with the paper, not only with new readings.
    let trend = std::mem::take(&mut app.bench.results.trend);
    let span = app.take_span().expect("a span").1;
    assert_eq!(span, settled, "Fit's end moves on with the paper");
    app.bench.results.trend = trend;
    let wait = timegrapher_core::measure::Wait::NoBeats.title();
    let note = app.strip_note_shown(false, &[], false, later);
    assert_eq!(
        note,
        Some(format!("{wait}.")),
        "the strip says the cards' wait"
    );
    assert!(!app.strip_looking_back(later), "at the edge, live");
    // Back 3 s, still after the last beat: looking back, and saying so.
    let back = StripInput {
        time_shift_s: -3.0,
        ..Default::default()
    };
    app.apply_strip_input(back, later);
    assert_eq!(app.bench.panes_view.strip_end, Some(later - 3.0));
    assert!(app.strip_looking_back(app.strip_end_s()));
    // Zoomed in about a time after the last beat: still looking back.
    let zoom = StripInput {
        span_factor: 0.5,
        zoom_at: Some(later - 4.0),
        ..Default::default()
    };
    app.apply_strip_input(zoom, later - 3.0);
    let at = app.bench.panes_view.strip_end.expect("still looking back");
    assert!(at > last_beat && at < later, "{at}");
    // Forward past the edge: live again.
    let forward = StripInput {
        time_shift_s: 10.0,
        ..Default::default()
    };
    app.apply_strip_input(forward, app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip_end, None);
    // Zoomed out live, the strip stops at the paper's newest moment.
    app.bench.panes_view.strip_fit = false;
    app.bench.panes_view.strip.set_span(10.0);
    let out = StripInput {
        span_factor: 100.0,
        ..Default::default()
    };
    app.apply_strip_input(out, app.strip_end_s());
    assert_eq!(app.bench.panes_view.strip.span_s, settled);
    app.stop();
    let cards = timegrapher_core::beats::last_watch_beat_s(
        app.bench.recording.live.as_ref().unwrap().beats(),
    );
    assert_eq!(
        Some(app.strip_end_s()),
        cards,
        "stopped, the strip ends where the cards read"
    );
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// Silence only, as a silent start before the stand is heard: stopped,
/// the strip ends with the sound, as no watch's beat ends it (#2335).
#[test]
fn stopped_on_silence_the_strip_ends_with_the_sound() {
    let base = std::env::temp_dir().join(format!("tg-strip-noise-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "noise".into());
    let tx = super::tests::queued_capture(&mut app, &base);
    hear(&mut app, &tx, &vec![0.0; 48000 * 15], 2000);
    app.stop();
    let heard = app.bench.recording.live.as_ref().unwrap().duration_s();
    assert_eq!(app.strip_end_s(), heard);
    // No watch heard: Fit ends with the sound, and the hover is the
    // field's alone (Hugh on #2740).
    let plain = app.strip_length_hint();
    app.fit_strip();
    assert!(app.strip_fitted());
    assert_eq!(app.strip_length_hint(), plain);
    assert!(!plain.contains(super::paper_strip::FITTED_SHORT));
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A run-down, stopped: the watch beats 40 s, then the stand is silent
/// 35 s more (Norm on #2351, acceptance 4). The take's length is its sound,
/// 1:15, on the Listen card and the strip's Listen hover alike, one call;
/// Fit's span ends at the watch's last beat, short of it, and the Length
/// field's hover says so.
#[test]
fn a_run_downs_length_is_its_sound_and_fit_ends_at_the_last_beat() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-strip-rundown-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "rundown".into());
    let tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 40.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 270.0, |_| 0.0);
    hear(&mut app, &tx, &audio.samples, 2000);
    hear(&mut app, &tx, &vec![0.0; 48000 * 35], 42_000);
    // Listening and Fitted, the hover is the field's alone.
    app.bench.panes_view.strip_fit = false;
    let plain = app.strip_length_hint();
    app.fit_strip();
    assert_eq!(app.strip_length_hint(), plain);
    app.stop();
    let heard = app.bench.recording.live.as_ref().unwrap().duration_s();
    assert!((heard - 75.0).abs() < 1e-9, "{heard}");
    assert_eq!(app.take_length_text(), "1:15");
    assert_eq!(
        app.take_length_text(),
        timegrapher_core::take_length::length_text(heard)
    );
    let last = timegrapher_core::beats::last_watch_beat_s(
        app.bench.recording.live.as_ref().unwrap().beats(),
    )
    .expect("the watch's beats");
    assert!(last < heard - 30.0, "the watch stopped at {last}");
    app.fit_strip();
    assert!(app.strip_fitted());
    assert_eq!(
        app.take_span(),
        Some((0.0, last)),
        "Fit ends at the last beat"
    );
    assert_eq!(app.strip_end_s(), last);
    assert_eq!(app.bench.panes_view.strip.span_s, last);
    assert_eq!(
        app.strip_length_hint(),
        format!("{plain}\n\n{}", super::paper_strip::FITTED_SHORT)
    );
    // Unfitted, the hover is the field's alone.
    app.bench.panes_view.strip_fit = false;
    assert_eq!(app.strip_length_hint(), plain);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A watch that beats to the end of the take, stopped and Fitted: Fit ends
/// at its last beat, a fraction of a second before the sound's end (which
/// can round a second apart), and no sound ran on after the watch, so the
/// Length hover is the field's alone (Hugh on #2740).
#[test]
fn a_watch_beating_to_the_end_fits_with_the_plain_length_hover() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-strip-to-end-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "to end".into());
    let tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 40.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 270.0, |_| 0.0);
    hear(&mut app, &tx, &audio.samples, 2000);
    app.stop();
    let plain = app.strip_length_hint();
    app.fit_strip();
    assert!(app.strip_fitted());
    assert!(app.take_span().is_some());
    assert_eq!(app.strip_length_hint(), plain);
    assert!(!plain.contains(super::paper_strip::FITTED_SHORT));
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A take opened that ends inside the wait after a dropout (#2731, Walter
/// 135 on #2831): noise in place of the watch from 30 to 33 s, then the
/// watch to 37 s. The readings at its end rest on too short a fit to give
/// figures, but they still hear the watch, so its trend counts them as
/// heard, as it did before the rule, and no figure is shown there. Where
/// the strip ends is core's last watch beat (#2845), which no reading moves.
#[test]
fn a_take_opened_inside_the_wait_after_a_dropout_still_hears_the_watch() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        duration_s: 37.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 270.0, |_| 0.0);
    let fs = audio.sample_rate as f64;
    let n = audio.samples.len() as f64;
    let rms = (audio
        .samples
        .iter()
        .map(|x| f64::from(*x).powi(2))
        .sum::<f64>()
        / n)
        .sqrt();
    let mut x: u64 = 7;
    for s in &mut audio.samples[(30.0 * fs) as usize..(33.0 * fs) as usize] {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *s = (1.5 * rms * ((x >> 33) as f64 / (1u64 << 31) as f64 - 0.5)) as f32;
    }
    let log = timegrapher_core::stream::analyze_samples(
        &audio.samples,
        audio.sample_rate,
        &timegrapher_core::stream::StreamConfig::default(),
    );
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.show_log(log, "dropout".into(), vec![], vec![]);
    let last = app.bench.results.trend.last().expect("a trend");
    assert!(last.t > 36.5, "the trend ends at {}", last.t);
    assert!(last.heard && last.rate_s_per_day.is_none(), "{last:?}");
}

/// A run-down, stopped and its charts read again over the whole take, as
/// the window reads them on its next frame: the readings up to a window
/// past the last beat still hold the watch's beats and are heard, and
/// Fit still ends at the watch's last beat, where the cards' readings
/// end (#2845). Read again here, not left to how far listening got
/// before Stop, so every runner reads the same run.
#[test]
fn a_run_down_read_again_fits_to_its_last_beat() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-strip-reread-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "rundown again".into());
    let tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 40.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 270.0, |_| 0.0);
    hear(&mut app, &tx, &audio.samples, 2000);
    hear(&mut app, &tx, &vec![0.0; 48000 * 35], 42_000);
    app.stop();
    app.rebuild_trend();
    let last = timegrapher_core::beats::last_watch_beat_s(
        app.bench.recording.live.as_ref().unwrap().beats(),
    )
    .expect("the watch's beats");
    let heard_after = app
        .bench
        .results
        .trend
        .iter()
        .filter(|p| p.heard && p.t > last)
        .count();
    assert!(heard_after > 0, "a heard reading past {last}");
    app.fit_strip();
    assert!(app.strip_fitted());
    assert_eq!(
        app.take_span(),
        Some((0.0, last)),
        "Fit ends at the last beat"
    );
    assert_eq!(app.strip_end_s(), last);
    drop(tx);
    let _ = std::fs::remove_dir_all(base);
}

/// A watch back after a dropout, the take stopped a few seconds later:
/// the return is too short a run for core's last-beat rule, and no reading
/// over it need be heard yet, but four good beats in a row are the watch,
/// so the strip, Fit on or off, runs on past the dropout to the return's
/// last good beat, not back to the beat before it (#2861, Norm on #2869).
/// A stop before live finds the watch again leaves it at that beat.
#[test]
fn a_return_after_a_dropout_stays_on_the_fitted_strip() {
    use timegrapher_core::synth::{generate, SynthConfig};
    // (dropout, stopped at, the return heard as good beats)
    for (gap, end_s, back) in [
        (3, 37.0, true),
        (3, 41.0, true),
        (5, 40.0, true),
        (5, 44.0, true),
        (8, 42.0, false),
        (8, 46.0, true),
        (8, 50.0, true),
    ] {
        let base = std::env::temp_dir().join(format!("tg-strip-return-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&base);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48000, "return".into());
        let tx = super::tests::queued_capture(&mut app, &base);
        let cfg = SynthConfig {
            duration_s: end_s,
            rate_s_per_day: 5.0,
            ..Default::default()
        };
        let mut samples = generate(&cfg, |_| 270.0, |_| 0.0).samples;
        // The empty stand's hiss from 30 s: the watch off the stand.
        let mut empty = SynthConfig {
            duration_s: f64::from(gap),
            seed: 7,
            ..Default::default()
        };
        empty.sounds.iter_mut().for_each(|s| s.gain = 0.0);
        let hiss = generate(&empty, |_| 270.0, |_| 0.0).samples;
        samples[30 * 48000..(30 + gap as usize) * 48000].copy_from_slice(&hiss);
        hear(&mut app, &tx, &samples, 2000);
        app.stop();
        app.rebuild_trend();
        let beats = app.bench.recording.live.as_ref().unwrap().beats();
        let case = format!("{gap} s dropout, stopped at {end_s}");
        let before = timegrapher_core::beats::last_watch_beat_s(beats).expect("the first run");
        assert!(before < 30.5, "{case}: core's last beat {before}");
        let newest_good = beats.iter().rev().find(|b| b.is_good()).expect("good").time;
        app.fit_strip();
        let (_, end) = app.take_span().expect("a span");
        if back {
            assert!(end > f64::from(30 + gap), "{case}: Fit ends at {end}");
            assert_eq!(end, newest_good, "{case}");
        } else {
            assert_eq!(end, before, "{case}");
        }
        assert_eq!(app.strip_end_s(), end);
        // Fit off, the strip ends at the same beat (Norm 131 on #2869).
        app.bench.panes_view.strip_fit = false;
        app.bench.panes_view.strip_end = None;
        assert_eq!(app.strip_end_s(), end, "{case}: Fit off");
        drop(tx);
        let _ = std::fs::remove_dir_all(base);
    }
}

/// A take just stopped ends its strip where its file opened ends it, once
/// its Stop read is done, and not at the live engine's last beat, which
/// leaves the last part-second to a pass that never comes (#3390). Paused
/// for a minute part way: the pause, which the file's sound leaves out,
/// is on the stopped strip.
#[test]
fn a_stopped_strip_ends_where_its_file_opened_does() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        duration_s: 20.3,
        ..Default::default()
    };
    let once = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let pause_s = 60.0;
    let base = std::env::temp_dir().join(format!("otg-strip-end-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "strip end".into());
    app.bench.session.listen();
    let info = app.info("strip end", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    hear(&mut app, &tx, &once, 3000);
    let at = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.bench.session.pause(at).unwrap().unwrap();
    app.bench.session.resume("test").unwrap();
    let live = app.bench.recording.live.as_mut().unwrap();
    live.skip(pause_s);
    let resumed = live.duration_s();
    app.bench.session.resumed_at(resumed);
    hear(&mut app, &tx, &once, 23_300);
    // The charts' run is read as the window reads it: on live until the
    // Stop read is in.
    let ctx = super::tests::themed();
    let read_run = |app: &mut TimegrapherApp| {
        let start = std::time::Instant::now();
        while !app.trend_current() {
            app.refresh_trend_shown(&ctx);
            assert!(start.elapsed().as_secs() < 120, "never read");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    app.stop();
    read_run(&mut app);
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(t.elapsed().as_secs() < 120, "the Stop read is under way");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.stopped_take().is_some(), "read whole");
    let mut file = TimegrapherApp::with_devices(Vec::new(), None);
    file.bench.recording.input = Input::File;
    file.start_batch(&base.join("live"));
    while file.bench.recording.batch.is_some() {
        assert!(t.elapsed().as_secs() < 240, "still opening");
        file.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
    let (stopped, opened) = (app.strip_end_s(), file.strip_end_s());
    let live = app.latest_s();
    assert!(live < stopped - 0.1, "live ends early: {live} {stopped}");
    assert!(
        (stopped - pause_s - opened).abs() < 1e-6,
        "stopped {stopped}, opened {opened}"
    );
    for fit in [false, true] {
        app.bench.panes_view.strip_fit = fit;
        assert_eq!(app.take_span(), Some((0.0, stopped)));
        assert_eq!(app.strip_end_s(), stopped);
    }
    // The strip's lines read the stopped take too, in the session's time:
    // each reading its file gives, none in the pause (#3693).
    read_run(&mut app);
    file.refresh_trend();
    let run = |a: &TimegrapherApp| -> Vec<_> {
        (a.bench.results.trend.iter())
            .map(|p| (p.t, p.amplitude_deg, p.rate_s_per_day))
            .collect()
    };
    let (run, of_file) = (run(&app), run(&file));
    assert_eq!(run.len(), of_file.len());
    assert!(run.iter().any(|p| p.0 > resumed && p.1.is_some()));
    let paused = resumed - pause_s;
    for (p, f) in run.iter().zip(&of_file) {
        let t = if f.0 > paused { f.0 + pause_s } else { f.0 };
        assert!((p.0 - t).abs() < 1e-6, "{p:?} is {f:?}");
        assert_eq!((p.1, p.2), (f.1, f.2), "at {} s", p.0);
    }
    // And those worked out for a window alone.
    app.bench.results.trend.clear();
    let (own, _) = app.strip_trend(0.0, stopped, 10.0);
    let average_s = app.bench.take.average_s;
    assert_eq!(average_s, 10.0);
    assert!(own
        .iter()
        .any(|p| p.t > resumed && p.amplitude_deg.is_some()));
    for p in &own {
        assert!(p.t <= paused + 1e-6 || p.t > resumed, "in the pause: {p:?}");
        let r = app.reading_at_time(p.t).expect("a reading");
        assert_eq!(*p, TrendPoint::of(p.t, &r));
    }
    // Listening again, they are live's again.
    read_run(&mut app);
    app.bench.session.resume("test").unwrap();
    app.poll_stop_read();
    assert!(!app.trend_current(), "the stopped take's run is kept");
}

/// Two watches at two beat rates in one listen: once stopped, the take is
/// read at one rate, and where the cards then hear no watch the strip's
/// lines have no figures either, live's own there let go (#3693).
#[test]
fn a_stopped_strips_lines_read_as_the_cards() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let watch = |bph, duration_s| {
        let cfg = SynthConfig {
            bph,
            duration_s,
            ..Default::default()
        };
        generate(&cfg, |_| 280.0, |_| 0.0)
    };
    let mut sound = watch(28_800, 45.0);
    sound.samples.extend(vec![0.0; 3 * 48_000]);
    sound.samples.extend(watch(21_600, 75.0).samples);
    let base = std::env::temp_dir().join(format!("tg-strip-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = super::whole_tests::stopped_listened(&base, &sound, |_| {});
    let live = app.bench.recording.live.as_ref().unwrap();
    let average_s = app.bench.take.average_s;
    let of_live = live.trend(average_s);
    app.refresh_trend();
    let run = app.bench.results.trend.clone();
    let _ = std::fs::remove_dir_all(&base);
    let mut let_go = 0;
    for p in &run {
        let r = app.reading_at_time(p.t).expect("a reading");
        assert_eq!(*p, TrendPoint::of(p.t, &r));
        let near = (of_live.iter()).min_by(|a, b| (a.t - p.t).abs().total_cmp(&(b.t - p.t).abs()));
        let_go += usize::from(
            p.amplitude_deg.is_none() && near.is_some_and(|l| l.amplitude_deg.is_some()),
        );
    }
    assert!(let_go > 5, "live read a watch there: {let_go}");
}

/// In a take's first minute a reading's time is the end of the newest read
/// as a file, the same until the next lands: kept once, so the amplitude
/// line is not cut into dashes at each one given twice (#3683).
#[test]
fn no_reading_heard_is_kept_twice_at_one_time() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-strip-once-{}", std::process::id()));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48_000, "watch".into());
    let tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 24.0,
        ..Default::default()
    };
    let sound = generate(&cfg, |_| 270.0, |_| 0.0).samples;
    for second in sound.chunks(48_000) {
        for samples in second.chunks(960) {
            tx.send(Event::Audio(Block {
                samples: samples.to_vec(),
                at: std::time::SystemTime::now(),
            }))
            .unwrap();
        }
        app.poll();
    }
    let live = app.bench.recording.live.as_ref().unwrap();
    assert!(live.reads_as_file(), "still in its first minute");
    let times: Vec<f64> = app.bench.results.trend.iter().map(|p| p.t).collect();
    assert!(times.len() > 2, "{times:?}");
    assert!(times.windows(2).all(|w| w[0] < w[1]), "{times:?}");
    let _ = std::fs::remove_dir_all(base);
}

/// In a take's first minute each read as a file reads the whole of it
/// afresh, its figures some degrees off the read before: the charts' run is
/// the newest read's own, never points of several, which drew the lines
/// jagged (Walter on #3718).
#[test]
fn a_first_minutes_lines_are_the_newest_reads_own() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-strip-reads-{}", std::process::id()));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48_000, "watch".into());
    let tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 20.0,
        ..Default::default()
    };
    let sound = generate(&cfg, |t| 270.0 + 10.0 * (t / 3.0).sin(), |_| 0.0).samples;
    let ctx = super::tests::themed();
    let mut shown = Vec::new();
    for half in sound.chunks(24_000) {
        for samples in half.chunks(960) {
            tx.send(Event::Audio(Block {
                samples: samples.to_vec(),
                at: std::time::SystemTime::now(),
            }))
            .unwrap();
        }
        app.poll();
        // Nothing is added beside a read's run.
        if !shown.is_empty() {
            assert_eq!(app.bench.results.trend, shown);
        }
        let start = std::time::Instant::now();
        let live = app.bench.recording.live.as_mut().unwrap();
        while live.read_as_file_to() < Some(live.duration_s()) {
            assert!(start.elapsed().as_secs() < 120, "never read as a file");
            std::thread::sleep(std::time::Duration::from_millis(2));
            live.push_without_waiting(&[]);
        }
        app.refresh_trend_shown(&ctx);
        while app.bench.results.bg.trend.is_some() {
            assert!(start.elapsed().as_secs() < 120, "never read");
            std::thread::sleep(std::time::Duration::from_millis(2));
            app.refresh_trend_shown(&ctx);
        }
        // It is read once for each read, not on every frame.
        app.refresh_trend_shown(&ctx);
        assert!(app.bench.results.bg.trend.is_none(), "read again");
        let live = app.bench.recording.live.as_ref().unwrap();
        assert!(live.reads_as_file(), "still in its first minute");
        shown = live.figures().unwrap().trend(app.bench.take.average_s);
        assert_eq!(app.bench.results.trend, shown);
    }
    assert!(shown.iter().any(|p| p.amplitude_deg.is_some()), "{shown:?}");
    let _ = std::fs::remove_dir_all(base);
}

/// Another position picked while listening, its Settle longer than Average
/// Over: the lines over the strip have no figures in the Settle (#3740),
/// and start again once Average Over is heard after it.
#[test]
fn a_position_picked_while_listening_has_no_line_in_its_settle() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-strip-settle-{}", std::process::id()));
    let mut app = synthetic(30.0, 5.0);
    app.bench.session.listen();
    app.bench.session.set_settle_s(20.0);
    let tx = super::tests::queued_capture(&mut app, &base);
    let cfg = SynthConfig {
        duration_s: 35.0,
        ..Default::default()
    };
    let sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let picked = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.set_position(Position::DialDown);
    let settle = app.bench.session.settles()[0];
    assert_eq!(settle, (picked, picked + 20.0));
    for upto in [19, 35] {
        let from = if upto == 19 { 0 } else { 19 * 48_000 };
        hear(
            &mut app,
            &tx,
            &sound[from..upto * 48_000],
            3000 + from as u64 / 48,
        );
        // Not on how far the read in the background has got.
        let live = app.bench.recording.live.as_mut().unwrap();
        live.read_as_file_now();
        let to = live.duration_s();
        app.rebuild_trend();
        let run = app.bench.results.trend.clone();
        app.bench.results.trend.clear();
        let (own, _) = app.strip_trend(0.0, to, 10.0);
        for (what, line) in [("the run", run), ("the window's own", own)] {
            let figures = |a: f64, b: f64| {
                (line.iter()).any(|p| p.t > a && p.t <= b && p.amplitude_deg.is_some())
            };
            assert!(figures(0.0, picked), "{what} before the pick");
            assert!(!figures(settle.0, settle.1), "{what} in the Settle");
            assert_eq!(figures(settle.1, to), upto == 35, "{what} after it");
        }
    }
    let _ = std::fs::remove_dir_all(base);
}

/// 65 hours of readings give the strip's lines no more points than it can
/// show, worked out once and kept while nothing they rest on changes: gone
/// through whole for every frame, they left the window well behind the
/// mouse (#4240). A strip that can show them all has them all.
#[test]
fn days_of_readings_are_thinned_once_for_the_strip() {
    let mut app = synthetic(40.0, 5.0);
    app.bench.panes_view.overlays = [true, true, false];
    let like = *app.bench.results.trend.last().unwrap();
    let hours_65 = 65.0 * 3600.0;
    let run = |spike: f64| -> Vec<TrendPoint> {
        (0..468_000)
            .map(|i| TrendPoint {
                t: f64::from(i) * 0.5,
                rate_s_per_day: Some(if i == 300_001 { spike } else { 5.0 }),
                amplitude_deg: Some(280.0),
                ..like
            })
            .collect()
    };
    app.put_trend(run(90.0));
    let window = (-5.0, hours_65);
    let (lines, thinned) = app.strip_lines(window, 900.0, &theme::DARK);
    assert!(thinned);
    assert_eq!(lines.len(), 2);
    for l in lines.iter() {
        assert!(l.points.len() <= 900 * 8, "{} {}", l.name, l.points.len());
    }
    let spikes = |l: &strip::Overlay| l.points.iter().filter(|p| p[1] == 90.0).count();
    assert_eq!(spikes(&lines[0]), 1);
    let (again, _) = app.strip_lines(window, 900.0, &theme::DARK);
    assert!(std::sync::Arc::ptr_eq(&lines, &again));
    // Read again, or other lines asked for: worked out again.
    app.put_trend(run(5.0));
    let (read, _) = app.strip_lines(window, 900.0, &theme::DARK);
    assert_eq!(spikes(&read[0]), 0);
    app.bench.panes_view.overlays = [true, false, false];
    let (one, _) = app.strip_lines(window, 900.0, &theme::DARK);
    assert_eq!(one.len(), 1);
    // A half hour of it.
    let (short, thinned) = app.strip_lines((3600.0, 5400.0), 900.0, &theme::DARK);
    assert!(!thinned);
    assert_eq!(short[0].points.len(), 3601);
}

/// A stopped take's thinned lines are those of the time shown, not kept from
/// a little before it as while listening.
#[test]
fn a_stopped_takes_thinned_lines_follow_the_strip() {
    let mut app = synthetic(40.0, 5.0);
    app.bench.panes_view.overlays = [true, false, false];
    let like = *app.bench.results.trend.last().unwrap();
    let run = (0..400_000).map(|i| TrendPoint {
        t: f64::from(i) * 0.5,
        amplitude_deg: Some(280.0),
        ..like
    });
    app.put_trend(run.collect());
    let (at, _) = app.strip_lines((0.0, 180_000.0), 900.0, &theme::DARK);
    let (on, thinned) = app.strip_lines((0.0, 180_010.0), 900.0, &theme::DARK);
    assert!(thinned && !std::sync::Arc::ptr_eq(&at, &on));
}
