//! The Steadiness views' tests: folds, joins, breaks and what each
//! view draws from a log.

/// A fold names a wheel only when the finding folded at is that
/// wheel's: a 46 s fold doesn't borrow the escape wheel of the beat
/// timing's 5.0 s line.
#[test]
fn a_fold_names_only_its_own_findings_wheel() {
    let escape = Some("escape wheel");
    assert_eq!(fold_wheel(&[(46.0, None), (5.0, escape)], 46.0), None);
    assert_eq!(fold_wheel(&[(5.0, escape)], 5.0), escape);
    assert_eq!(fold_wheel(&[(46.0, None), (46.2, escape)], 46.0), escape);
    assert_eq!(fold_wheel(&[], 46.0), None);
}

#[test]
fn a_spectrum_climbing_at_its_end_labels_its_own_peak_not_the_end() {
    // log10 period against log10 size: a hump at 60 s, then a climb
    // to the longest period that ends higher than the hump.
    let pts = [[1.0, 0.0], [1.78, 1.0], [2.2, 0.4], [3.0, 1.5], [3.3, 2.0]];
    assert_eq!(super::tallest_peak(&pts), Some([1.78, 1.0]));
    assert_eq!(
        super::tallest_peak(&[[1.0, 0.0], [2.0, 1.0], [3.0, 2.0]]),
        None
    );
}

/// A size core withheld for thin cover (NaN, #1638) leaves the FFT's line
/// open there: the runs either side are drawn apart, never bridged, and
/// no peak is read across the gap (Norm: masks cull, never fill).
#[test]
fn a_withheld_size_leaves_a_gap_in_the_spectrum() {
    let periods = [1000.0, 320.0, 100.0, 10.0, 5.0];
    let sizes = [1.0, f64::NAN, 2.0, 0.5, 1.0];
    let runs = super::log_runs(&periods, &sizes);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0], vec![[3.0, 0.0]]);
    assert_eq!(runs[1].len(), 3);
    assert!(runs.concat().iter().all(|q| q[0] != 320f64.log10()));
    // Unread sizes (0, infinite) are left out without opening a gap.
    assert_eq!(
        super::log_runs(&[10.0, 5.0, 4.0], &[1.0, 0.0, 2.0]).len(),
        1
    );
}

#[test]
fn the_cycle_columns_give_their_quartiles_and_the_line_its_swing() {
    let nan = f64::NAN;
    let f = super::Fold {
        period_s: 60.0,
        profile: vec![1.0, -1.0, nan],
        counts: vec![5, 5, 1],
        raster: vec![
            vec![0.0, -3.0, 9.0],
            vec![1.0, -2.0, nan],
            vec![2.0, -1.0, nan],
            vec![3.0, 0.0, nan],
            vec![4.0, 1.0, nan],
        ],
        t0: 0.0,
    };
    let c = steady_views::fold_columns(&f);
    assert_eq!(c[0], Some([1.0, 2.0, 3.0]));
    assert_eq!(c[1], Some([-2.0, -1.0, 0.0]));
    assert_eq!(c[2], None);
    assert_eq!(steady_views::fold_spread(&f, &c), Some((2.0, 2.0)));
}

use super::*;
use crate::theme::INFO_W;

/// The Periods scores in dB read down from 0 dB at the tallest, every
/// 10 dB to the floor, −30 dB.
#[test]
fn the_periods_db_scale_reads_down_from_0_db() {
    let marks = |lo, hi| -> Vec<f64> {
        db_grid(GridInput {
            bounds: (lo, hi),
            base_step_size: 1.0,
        })
        .into_iter()
        .map(|m| m.value)
        .collect()
    };
    assert_eq!(marks(-30.0, 4.5), [0.0, -10.0, -20.0, -30.0]);
    assert_eq!(db_label(0.0), "0 dB");
    assert_eq!(db_label(-10.0), "−10 dB");
}

/// A period axis is marked at times a watchmaker reads, in their own
/// units, not at 100 s and "17 min".
/// A spike that rises past the Periods line is kept whole, with the
/// point before it climbs and the point after it falls, so the line's
/// name keeps off both its edges; the noise under the line is left out
/// (#2789).
#[test]
fn a_spike_past_the_line_keeps_both_its_edges() {
    let pts = [
        [0.0, 0.5],
        [1.0, 0.2],
        [2.0, 3.0],
        [3.0, 4.0],
        [4.0, 0.1],
        [5.0, 0.4],
    ];
    assert_eq!(
        above(&pts, 1.0),
        vec![vec![[1.0, 0.2], [2.0, 3.0], [3.0, 4.0], [4.0, 0.1]]]
    );
    // A run still above at the end, and none from noise alone.
    assert_eq!(above(&pts[3..], 1.0), vec![vec![[3.0, 4.0], [4.0, 0.1]]]);
    assert_eq!(
        above(&[[0.0, 2.0], [1.0, 3.0]], 1.0),
        vec![vec![[0.0, 2.0], [1.0, 3.0]]]
    );
    assert!(above(&[[0.0, 0.5], [1.0, 0.9]], 1.0).is_empty());
}

#[test]
fn a_period_axis_is_marked_in_watchmakers_times() {
    let marks = period_grid(900.0)(GridInput {
        bounds: (4f64.log10(), 60_000f64.log10()),
        base_step_size: 0.001,
    });
    let labels: Vec<String> = marks.iter().map(|m| period_label(m.value)).collect();
    assert!(labels.contains(&"1 min".to_string()), "{labels:?}");
    assert!(labels.contains(&"1 h".to_string()), "{labels:?}");
    assert!(
        labels.iter().all(|l| !l.is_empty() && !l.contains("17")),
        "{labels:?}"
    );
    // Narrow, fewer marks, the main ones kept.
    let few = period_grid(200.0)(GridInput {
        bounds: (4f64.log10(), 60_000f64.log10()),
        base_step_size: 0.001,
    });
    assert!(few.len() < marks.len() && few.len() >= 3);
    assert_eq!(period_label(1000f64.log10()), "");
}
use timegrapher_core::beats::Beat;
use timegrapher_core::live::LiveConfig;
use timegrapher_core::synth::{generate, SynthConfig};

/// Ten minutes of a watch whose rate swings once a minute (a fourth
/// wheel fault), heard as the app hears it, and the checks drawn from
/// it: made once and shared, as each check of its own made and heard it
/// again, about 20 s apiece on Windows (#907).
#[test]
fn a_once_a_minute_swing_in_every_pane() {
    let cfg = SynthConfig {
        duration_s: 600.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(
        &cfg,
        |_| 270.0,
        |t| 20.0 * (std::f64::consts::TAU * t / 60.0).sin(),
    );
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let log = log_of(&live).expect("beat rate");
    let s = compute(&log, None);
    the_info_panel_holds_the_findings_and_the_plots_say_what_a_dot_is(&s);
    a_short_panes_info_scrolls_and_the_cycle_note_stays_in_its_column(&s);
    the_info_panel_opens_at_its_top(&s);
    the_readout_stays_clear_of_info_over_the_rows(&s);
    let named = compute(
        &log,
        Some(vec![Wheel {
            name: "fourth wheel".into(),
            period_s: 60.0,
        }]),
    );
    every_wheel_line_says_what_it_is(&named);
    the_fft_plots_share_one_period_axis(&log);
    a_row_without_a_plot_widens_no_fft_axis(compute(&log, None));
    // Readings Over Time names its two levels only where the tests found
    // two: the levels the finder fitted, taken as found.
    let mut flips = named;
    for c in &mut flips.report.series {
        if let Some(t) = c.two_state.as_mut().filter(|t| t.fitted) {
            t.two_levels = true;
        }
    }
    // And a busy spectrum, as a long take's (Walter 124 on #2793): noise
    // up to just under the dashed line all along it, and a spike past it
    // every few periods.
    for search in flips.searches.iter_mut().flatten() {
        let top = search.threshold;
        let n = search.score.len();
        for (k, v) in search.score.iter_mut().enumerate() {
            // Thick with spikes at the long periods, where the name goes.
            let spike = if k < n * 2 / 5 {
                k % 2 == 0
            } else {
                k % 9 == 0
            };
            *v = if spike {
                3.0 * top
            } else {
                top * (0.5 + 0.45 * ((k * 37 % 11) as f64 / 10.0))
            };
        }
    }
    // The CUSUM and the autocorrelation running through where the names
    // would go, just over their upper lines by their right ends: each
    // name keeps off its trace.
    for c in &mut flips.report.series {
        if let Some(cu) = c.cusum.as_mut() {
            let (n, band) = (cu.s.len(), cu.band);
            cu.s.iter_mut()
                .skip(n * 3 / 4)
                .for_each(|v| *v = band + 0.25);
        }
        if let Some(a) = c.autocorrelation.as_mut() {
            let (n, band) = (a.r.len(), a.band);
            a.r.iter_mut().skip(n * 3 / 4).for_each(|v| *v = band + 0.1);
        }
    }
    // The longest period, the plot's right end, scored on the line itself.
    for search in flips.searches.iter_mut().flatten() {
        if let Some(v) = search.score.first_mut() {
            *v = search.threshold;
        }
    }
    // A found period and a repeat where the names go, by their lines'
    // right ends: each note keeps off the name drawn before it.
    for (k, c) in flips.report.series.iter_mut().enumerate() {
        let last = flips.searches[k]
            .as_ref()
            .and_then(|x| x.period_s.first().copied());
        if let (Some(p), Some(at)) = (c.period.as_mut(), last) {
            p.period_s = at;
        }
        if let (Some(a), Some(m)) = (&c.autocorrelation, c.repeat_mark.as_mut()) {
            *m = [a.lag_s.last().copied().unwrap_or(m[0]) * 0.97, a.band];
        }
    }
    let mut quiet = compute(&log, None);
    for c in &mut quiet.report.series {
        if let Some(a) = c.autocorrelation.as_mut() {
            a.r.iter_mut().skip(1).for_each(|r| *r *= 0.25);
        }
        c.repeat_mark = None;
    }
    every_dashed_threshold_is_named_on_its_plot(&s, &quiet, &flips);
    the_levels_name_sits_on_the_upper_level_and_keeps_off_the_rest(&flips);
    a_once_a_minute_swing_reads_periodic_and_every_view_draws(&log, s);
}

/// Each dashed threshold says on its plot what it is, as the Allan plot's
/// dashed line does (#2789: Peter, 1 Dec 2026, the dashed lines were
/// drawn unnamed): by the line's right end where it has room, its plate
/// on no trace, on none of the dashed lines and on no other word, and
/// the notes drawn after it keeping off it (Trevor 197 on #2793).
fn every_dashed_threshold_is_named_on_its_plot(
    s: &Steadiness,
    quiet: &Steadiness,
    flips: &Steadiness,
) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let pal = theme::palette(ctx.style().visuals.dark_mode);
    let traces: Vec<Color32> = SERIES.iter().map(|&k| series_colour(k, pal)).collect();
    let dashes = strength::stroke(Strength::CallOut, pal).color;
    let cases = [
        (View::Readings, STATE_LEVELS),
        (View::Cusum, CUSUM_BAND),
        (View::Autocorrelation, AUTOCORRELATION_BAND),
        (View::Periods, PERIODS_THRESHOLD),
    ];
    // Each on the clean session, where its line has room by its right
    // end, and on the busy one, where the traces and notes crowd it.
    // Side by side in a wide short pane, each plot about 250 pt wide, the
    // longer names break onto two lines and may reach up from their
    // lines, on a take that correlates as a real one does (the swing's
    // autocorrelation fills its whole plot).
    let wide: &[(f32, f32)] = &[(900.0, 900.0), (1900.0, 900.0)];
    let narrow: &[(f32, f32)] = &[(900.0, 380.0)];
    let runs = cases
        .iter()
        .flat_map(|&(view, name)| {
            [
                (view, name, s, true, wide),
                (view, name, quiet, true, narrow),
                (view, name, flips, false, wide),
                (
                    view,
                    name,
                    flips,
                    false,
                    if view == View::Periods { narrow } else { &[] },
                ),
            ]
        })
        .filter(|&(view, _, _, clean, _)| !(clean && view == View::Readings));
    for (view, name, s, clean, sizes) in runs {
        let want = s
            .report
            .series
            .iter()
            .filter(|c| view != View::Readings || state_levels(c.two_state.as_ref()).is_some())
            .count();
        assert!(want > 0, "{view:?}: no plot to name it on");
        for &(w, h) in sizes {
            let drawn = drawn_plot(s, view, (w, h));
            let named: Vec<egui::Rect> = drawn
                .texts
                .iter()
                .filter(|(t, _)| one_line(t) == name)
                .map(|(_, r)| r.expand(crate::marks::NOTE_PAD))
                .collect();
            let at = format!("{view:?} {w}x{h}{}", if clean { "" } else { " busy" });
            assert_eq!(
                named.len(),
                want,
                "{at}: \"{name}\" on each plot, {:?}",
                drawn.texts
            );
            for r in &named {
                for (t, o) in drawn
                    .texts
                    .iter()
                    .filter(|(t, _)| one_line(t) != name && !t.is_empty())
                {
                    assert!(!r.intersects(*o), "{at}: \"{name}\" is on \"{t}\"");
                }
                for (c, pts) in &drawn.lines {
                    let what = if traces.contains(c) {
                        "a trace"
                    } else {
                        "a dashed line"
                    };
                    let on = (traces.contains(c) || *c == dashes) && crate::marks::crosses(*r, pts);
                    assert!(!on, "{at}: \"{name}\" is on {what}");
                }
                // Beside its line, its leader short, where a wide plot
                // leaves room along the line, crowded or not.
                if (w > 1000.0 && h > 500.0) || (!clean && view == View::Periods) {
                    for (c, pts) in &drawn.lines {
                        let leader = *c == pal.text_secondary
                            && pts.len() == 2
                            && pts.iter().any(|p| r.expand(1.0).contains(*p));
                        assert!(
                            !leader || pts[0].distance(pts[1]) <= crate::marks::LEADER_MAX + 1.0,
                            "{at}: \"{name}\" reaches far, {pts:?}"
                        );
                    }
                }
                // Crowded at its right end, it moves along the line only
                // as far as it must, still in the right half.
                if !clean && h > 500.0 {
                    assert!(
                        r.right() > 0.6 * w,
                        "{at}: \"{name}\" at {r:?}, far from the line's right end"
                    );
                }
                // By its line's right end, where the clean plots leave room.
                if clean && w > 1000.0 && h > 500.0 {
                    assert!(
                        r.right() > 0.8 * w,
                        "{at}: \"{name}\" at {r:?}, not the right end"
                    );
                }
            }
        }
    }
}

/// Readings Over Time's two levels are named on the upper one, and the
/// name keeps off both levels and each stretch's level (#2789, Trevor
/// 197 on #2793); with no two levels, nothing is named.
fn the_levels_name_sits_on_the_upper_level_and_keeps_off_the_rest(s: &Steadiness) {
    let mut c = s
        .report
        .series
        .iter()
        .find(|c| c.two_state.is_some())
        .expect("a two-state fit")
        .clone();
    let t = c.two_state.as_mut().expect("fit");
    (t.low, t.high, t.two_levels) = (1.0, 3.0, true);
    let stretch = |start_s, end_s, mean| timegrapher_core::steadiness::Segment {
        start_s,
        end_s,
        mean,
    };
    c.changes = Some(timegrapher_core::steadiness::Changes {
        block_s: 60.0,
        block_sigma: 0.1,
        long_run_sigma: 0.1,
        segments: vec![stretch(0.0, 300.0, 1.5), stretch(300.0, 600.0, 2.5)],
        explained: 0.9,
        p_value: 0.001,
        named: true,
        note: None,
    });
    let (upper, lines) = state_level_lines(&c, (0.0, 600.0)).expect("two levels");
    assert_eq!(upper, [[0.0, 3.0], [600.0, 3.0]], "on the upper level");
    for want in [
        vec![[0.0, 3.0], [600.0, 3.0]],
        vec![[0.0, 1.0], [600.0, 1.0]],
        vec![[0.0, 1.5], [300.0, 1.5]],
        vec![[300.0, 2.5], [600.0, 2.5]],
    ] {
        assert!(lines.contains(&want), "{want:?} not kept off: {lines:?}");
    }
    c.two_state.as_mut().expect("fit").two_levels = false;
    assert!(state_level_lines(&c, (0.0, 600.0)).is_none());
}

/// What a plot of `view` drew at `w` wide: its words and where, and its
/// lines, dashes and dots, each with its colour (screen).
struct Drawn {
    texts: Vec<(String, egui::Rect)>,
    lines: Vec<(Color32, Vec<egui::Pos2>)>,
    dots: Vec<(Color32, egui::Pos2)>,
}

/// `t` with any break between its words taken out.
fn one_line(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn drawn_plot(s: &Steadiness, view: View, (w, h): (f32, f32)) -> Drawn {
    fn flat(shape: &egui::Shape, into: &mut Drawn) {
        match shape {
            egui::Shape::Text(t) => into
                .texts
                .push((t.galley.text().trim().to_string(), t.visual_bounding_rect())),
            egui::Shape::Path(p) => {
                if let egui::epaint::ColorMode::Solid(c) = p.stroke.color {
                    into.lines.push((c, p.points.clone()));
                }
            }
            egui::Shape::LineSegment { points, stroke } => {
                into.lines.push((stroke.color, points.to_vec()));
            }
            egui::Shape::Circle(c) => into.dots.push((c.fill, c.center)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, into)),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut drawn = Drawn {
        texts: Vec::new(),
        lines: Vec::new(),
        dots: Vec::new(),
    };
    // Twice, as a note keeps the place it took last frame.
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw(ui, Some(s), "named", view, &[true; 3], Opts::default());
            });
        });
        drawn = Drawn {
            texts: Vec::new(),
            lines: Vec::new(),
            dots: Vec::new(),
        };
        out.shapes.iter().for_each(|c| flat(&c.shape, &mut drawn));
    }
    drawn
}

/// A 49 hour take's period search, hundreds of scores to a pixel, hands
/// over no more points than its plot can show, where it once drew every
/// score for every frame (#4275). Each half pixel still reaches its lowest
/// and highest score, a lone peak among them, and the period found is
/// marked at its own score, not a taller one's beside it.
#[test]
fn a_long_takes_periods_draw_what_the_plot_can_show() {
    let mut log = context_log();
    log.duration_s = 600.0;
    log.jumps.clear();
    log.beats = (0..4800)
        .map(|index| Beat {
            time: index as f64 * 0.125 + (index * 7 % 11) as f64 * 1e-5,
            index,
            quality: 1.0,
        })
        .collect();
    let mut s = compute(&log, None);
    assert!(steady_views::row_plotted(&s.report.series[0]));
    let n = 350_000;
    let mut score: Vec<f64> = (0..n)
        .map(|k| 1.0 + (k * 7919 % 1009) as f64 / 1009.0)
        .collect();
    // A lone peak where the scores are thickest, the period found beside
    // it, and another, lower, among the long periods.
    let (peak, found, slow) = (300_000, 300_001, 90);
    score[peak] = 40.0;
    score[found] = 30.0;
    score[slow] = 25.0;
    let search = s.searches[0].as_mut().expect("the rate's search");
    search.period_s = (0..n).map(|k| 700_000.0 / (k + 12) as f64).collect();
    search.score = score.clone();
    search.threshold = 6.0;
    let period_s = search.period_s.clone();
    s.period_span = steady_views::period_span(&s.searches);
    s.report.series[0].period = Some(timegrapher_core::steadiness::Period {
        period_s: period_s[found],
        significance: 30.0,
        beyond_simulated: false,
        explained: 0.2,
        peak_to_peak: 1.0,
        timing_peak_to_peak_ms: None,
        size: 1.0,
        size_unit: "s/d",
        wheel: None,
        other_periods_s: vec![],
        harmonic_of: None,
        other_harmonic_of: vec![],
        rate_s_per_day: 0.0,
    });

    // Drawn first in a narrow pane, then widened: what was kept for the
    // narrow plot is too coarse for the wide one.
    drawn_plot(&s, View::Periods, (120.0, 900.0));
    let wide = 900.0;
    let drawn = drawn_plot(&s, View::Periods, (wide, 900.0));
    let colour = drawn.dots.first().expect("the period found").0;
    let trace = drawn
        .lines
        .iter()
        .filter(|(c, _)| *c == colour)
        .map(|(_, pts)| pts)
        .max_by_key(|pts| pts.len())
        .expect("the scores' line");
    assert!(trace.len() < 8 * wide as usize, "{} points", trace.len());

    // Where the plot puts a score, from the ends of its line (its longest
    // period last) and its highest and lowest points, which are all kept.
    let ends = (trace[trace.len() - 1], trace[0]);
    let x_of = |k: usize| {
        let along = (period_s[k] / period_s[0]).ln() / (period_s[n - 1] / period_s[0]).ln();
        f64::from(ends.0.x) + along * f64::from(ends.1.x - ends.0.x)
    };
    let y = |a: f32, b: &egui::Pos2| (a.min(b.y), a.max(b.y));
    let (top, foot) = (
        trace.iter().fold(f32::MAX, |a, b| y(a, b).0),
        trace.iter().fold(f32::MIN, |a, b| y(a, b).1),
    );
    let y_of = |v: f64| f64::from(foot) + (v - 1.0) / 39.0 * f64::from(top - foot);
    let shown = |k: usize| {
        trace.iter().any(|p| {
            (f64::from(p.x) - x_of(k)).abs() < 0.05 && (f64::from(p.y) - y_of(score[k])).abs() < 0.1
        })
    };
    assert!(shown(peak) && shown(slow), "a peak lost its height");
    let mark = drawn.dots[0].1;
    assert!((f64::from(mark.y) - y_of(30.0)).abs() < 0.1, "{mark:?}");

    // Column by column, the line reaches as low and as high as every
    // score there.
    let column = |x: f64| (x - f64::from(ends.1.x)).floor().max(0.0) as usize;
    let mut range = vec![(f64::MAX, f64::MIN); wide as usize];
    let mut drew = range.clone();
    let put = |r: &mut (f64, f64), y: f64| *r = (r.0.min(y), r.1.max(y));
    for (k, v) in score.iter().enumerate() {
        put(&mut range[column(x_of(k))], y_of(*v));
    }
    // A line shows in the columns either side of the one it ends in.
    for p in trace {
        for by in [-0.5, 0.0, 0.5] {
            put(&mut drew[column(f64::from(p.x) + by)], f64::from(p.y));
        }
    }
    for (x, (r, d)) in range.iter().zip(&drew).enumerate() {
        if r.0 <= r.1 {
            assert!(
                d.0 <= r.0 + 0.1 && d.1 >= r.1 - 0.1,
                "column {x}: {d:?} drawn of {r:?}"
            );
        }
    }
}

/// The texts the FFT view paints with all three series shown, in a fresh
/// window drawn only as often as egui asks, and how many passes that took:
/// the first pass draws the rows at 64 pt and must ask again once a wider
/// label shows, or the rows stay apart until the pointer moves.
fn fft_texts(s: &Steadiness, fft_timing: bool) -> (Vec<(String, egui::Rect)>, usize) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    fft_texts_in(&ctx, s, fft_timing, &[true; 3])
}

/// [`fft_texts`] in window `ctx`, with the series `shown`.
fn fft_texts_in(
    ctx: &egui::Context,
    s: &Steadiness,
    fft_timing: bool,
    shown: &[bool; 3],
) -> (Vec<(String, egui::Rect)>, usize) {
    fn flat(shape: &egui::Shape, into: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => {
                into.push((t.galley.text().to_string(), t.visual_bounding_rect()))
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, into)),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    let mut passes = 0;
    while passes == 0 || ctx.has_requested_repaint() {
        assert!(passes < 5, "Timing {fft_timing}: still asking to redraw");
        passes += 1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let opts = Opts {
                    fft_timing,
                    ..Default::default()
                };
                draw(ui, Some(s), "", View::Fft, shown, opts);
            });
        });
        texts.clear();
        out.shapes.iter().for_each(|c| flat(&c.shape, &mut texts));
    }
    (texts, passes)
}

/// The FFT rows' value axis follows the labels drawn last pass, both
/// ways: with Beat Error, whose labels are the widest here, turned off,
/// the other rows' plots start further left, so "1 min" moves left on the
/// Rate plot.
fn the_fft_gutter_narrows_when_its_widest_row_goes(s: &Steadiness) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    // Where "1 min" is drawn on the `n`th plot shown.
    let at = |texts: &[(String, egui::Rect)], n: usize| {
        texts
            .iter()
            .filter(|t| t.0 == "1 min")
            .nth(n)
            .map(|t| t.1.center().x)
            .expect("1 min on the Rate plot")
    };
    let (all, _) = fft_texts_in(&ctx, s, false, &[true; 3]);
    let _ = fft_texts_in(&ctx, s, false, &[true, true, false]);
    let (two, _) = fft_texts_in(&ctx, s, false, &[true, true, false]);
    assert!(
        at(&two, 0) < at(&all, 0) - 5.0,
        "{} then {}",
        at(&all, 0),
        at(&two, 0)
    );
}

/// A series too short for its tests draws a note in place of its FFT
/// plot, so its spectrum widens no axis: the rate's plot alone, its swing
/// from 20 s, shows no 10 s label though the others' spectra reach under
/// it (Walter on #3013).
fn a_row_without_a_plot_widens_no_fft_axis(mut s: Steadiness) {
    for c in &mut s.report.series[1..] {
        c.autocorrelation = None;
    }
    let reach = steady_views::spectrum_span(&s.report.spectra, false).expect("span");
    assert!(10f64.powf(reach.0) < 10.0, "{reach:?}");
    let (texts, _) = fft_texts(&s, false);
    assert!(
        texts.iter().any(|t| t.0 == "1 min") && !texts.iter().any(|t| t.0 == "10 s"),
        "{:?}",
        texts.iter().map(|t| &t.0).collect::<Vec<_>>()
    );
}

/// With all three FFT plots shown, a period sits at one x on each, as
/// on the Periods plots (#3013): each period label the plots share is
/// drawn at the same x on all three, with the rate drawn either way. The
/// beat error's sizes are made tiny here, so its value labels ("0.00005
/// ms") are far wider than the others'.
fn the_fft_plots_share_one_period_axis(log: &BeatLog) {
    let mut s = compute(log, None);
    for sp in &mut s.report.spectra {
        if sp.series == "beat_error" {
            sp.amplitude.iter_mut().for_each(|a| *a *= 1e-4);
        }
    }
    the_fft_gutter_narrows_when_its_widest_row_goes(&s);
    for fft_timing in [false, true] {
        let (texts, passes) = fft_texts(&s, fft_timing);
        // The period labels: those under a plot, one per plot.
        let periods: Vec<&String> = texts
            .iter()
            .map(|t| &t.0)
            .filter(|t| period_ticks::TICKS.iter().any(|k| k.label == t.as_str()))
            .collect();
        let mut shared = 0;
        for label in periods
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>()
        {
            let xs: Vec<f32> = texts
                .iter()
                .filter(|t| &t.0 == label)
                .map(|t| t.1.center().x)
                .collect();
            if xs.len() != 3 {
                continue;
            }
            shared += 1;
            let (lo, hi) = xs
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
            assert!(
                hi - lo < 0.5,
                "Timing {fft_timing}: {label} drawn at {xs:?}"
            );
        }
        assert!(shared >= 2, "Timing {fft_timing}: {periods:?}");
        assert!(
            passes > 1,
            "Timing {fft_timing}: never redrawn at the wider gutter"
        );
        // The axis is core's span for the way the rate is drawn: with
        // Timing the rate's lines from 2 s show on all three plots, and
        // without it none starts under the swing's span.
        let (lo, _) =
            steady_views::spectrum_span(steady_views::plotted_spectra(&s.report), fft_timing)
                .expect("span");
        let fives = texts.iter().filter(|t| t.0 == "5 s").count();
        if fft_timing {
            assert!(10f64.powf(lo) < 4.0, "{lo}");
            assert_eq!(fives, 3, "Timing on: 5 s on every plot");
        } else {
            assert!(10f64.powf(lo) > 5.0, "{lo}");
            assert_eq!(fives, 0, "Timing off: no 5 s");
        }
    }
}

/// Pointing at a wheel's name shows that line's hover and no other, in
/// a tall pane and in a short one where the names take two rows: each
/// name's box once reached over its neighbour's, and both showed (#1986).
fn every_wheel_line_says_what_it_is(s: &Steadiness) {
    fn texts(shape: &egui::Shape, into: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => {
                into.push((t.galley.text().to_string(), t.visual_bounding_rect()))
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    let cases = [
        (View::Periods, 700.0, [true, false, false]),
        (View::Periods, 700.0, [true, true, true]),
        (View::Periods, 300.0, [true, true, true]),
        (View::Fft, 300.0, [true, true, true]),
    ];
    for (view, h, series) in cases {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut clock = 0.0;
        let mut frame = |at: Option<egui::Pos2>| {
            clock += 1.0;
            let time = clock;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(900.0, h),
                )),
                events: at.map(egui::Event::PointerMoved).into_iter().collect(),
                time: Some(time),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let opts = Opts {
                        wheels: true,
                        meshes: true,
                        ..Default::default()
                    };
                    draw(ui, Some(s), "", view, &series, opts);
                });
            });
            let mut all = Vec::new();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
            all
        };
        let mut still = Vec::new();
        for _ in 0..3 {
            still = frame(None);
        }
        // Every wheel's and mesh's name, so the names other lines run
        // through (the escape wheel's 5 s line through a mesh's) are in.
        let names: Vec<(String, egui::Rect)> = still
            .iter()
            .filter(|t| t.0.ends_with("Wheel") || t.0.contains("Wheel ×") || t.0.ends_with("Mesh"))
            // Not a peak's label ("60 s, Fourth Wheel"), which has no hover.
            .filter(|t| !t.0.contains(", "))
            .cloned()
            .collect();
        assert!(!names.is_empty(), "{view:?} {h}: no wheel named");
        for (name, at) in names {
            let mut shown = Vec::new();
            frame(Some(at.center()));
            for _ in 0..3 {
                shown = frame(None);
            }
            let added: Vec<String> = shown
                .into_iter()
                .map(|t| t.0)
                .filter(|t| !still.iter().any(|s| &s.0 == t))
                .collect();
            // A wheel's hover starts with its name; a mesh's with its
            // period and what it is. Either way, only the one.
            let own = format!("{name}: ");
            assert!(
                added.len() == 1 && (name.ends_with("Mesh") || added[0].starts_with(&own)),
                "{view:?} {h} {series:?}: {name} shows {added:?}"
            );
        }
    }
}

/// Each Steadiness view's "?" is its own (#1986): nine different texts,
/// each with its Controls heading once, the maps ending with the Map
/// bullet and the rest with the Series one, then Info; and only Readings,
/// the view of dots, says what a rate dot is.
#[test]
fn each_view_has_its_own_help() {
    let texts: Vec<Vec<&str>> = View::ALL
        .iter()
        .map(|&v| crate::help::steadiness(v))
        .collect();
    for (v, t) in View::ALL.iter().zip(&texts) {
        let controls = t.iter().filter(|l| **l == "## Controls").count();
        assert_eq!(controls, 1, "{v:?}");
        let maps = matches!(v, View::Stft | View::Wavelet);
        let n = t.len();
        let series = t[n - 2].starts_with("- Series:");
        let map = t[n - 2].starts_with("- Map:");
        assert!(if maps { map } else { series }, "{v:?}: {}", t[n - 2]);
        assert_eq!(
            t.iter()
                .filter(|l| l.starts_with("- Series:") || l.starts_with("- Map:"))
                .count(),
            1,
            "{v:?}"
        );
        assert!(t[n - 1].starts_with("- Info"), "{v:?}");
        let dot = t.iter().any(|l| l.contains("A rate dot"));
        assert_eq!(dot, *v == View::Readings, "{v:?}");
    }
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i + 1..] {
            assert_ne!(a, b);
        }
    }
}

/// The plots carry only their titles and a key saying what a dot is;
/// the Info panel holds the view's description, each series' finding
/// whole and its statistics, which say what they counted, and what was
/// tested: beside the plots in a wide pane, over them in a narrow one.
fn the_info_panel_holds_the_findings_and_the_plots_say_what_a_dot_is(s: &Steadiness) {
    let rate = s.report.series[0].headline.clone();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    fn texts(shape: &egui::Shape, into: &mut Vec<(String, f32)>) {
        match shape {
            egui::Shape::Text(t) => into.push((t.galley.text().to_string(), t.pos.x)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    let drawn = |w: f32, info: bool| {
        let mut all = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 700.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let opts = Opts {
                        info,
                        take_span: None,
                        joined_in: None,
                        ..Default::default()
                    };
                    draw(
                        ui,
                        Some(s),
                        "Tested over 10:00 of beats",
                        View::Readings,
                        &[true, true, false],
                        opts,
                    );
                });
            });
            all.clear();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        }
        all
    };
    let has = |all: &[(String, f32)], t: &str| all.iter().any(|(s, _)| s.contains(t));
    let closed = drawn(900.0, false);
    assert!(has(&closed, "10 s readings ("), "{closed:?}");
    assert!(has(&closed, "2 s windows ("), "{closed:?}");
    for gone in [
        rate.as_str(),
        "Tested on",
        "Tested over",
        "Every reading in time order",
    ] {
        assert!(!has(&closed, gone), "{gone}");
    }
    let open = drawn(900.0, true);
    for t in [
        rate.as_str(),
        "Tested on ",
        "Tested over 10:00 of beats",
        "Every reading in time order",
        "Readings",
    ] {
        assert!(has(&open, t), "{t}: {open:?}");
    }
    // Beside the plots: the panel's words start in its third.
    let x = open
        .iter()
        .find(|(s, _)| s.contains("Tested on "))
        .unwrap()
        .1;
    assert!(x >= 900.0 - INFO_W - 16.0, "{x}");
    assert!(!has(&open, "…"), "{open:?}");
    // Narrow: over the plots, the same words.
    let narrow = drawn(500.0, true);
    assert!(has(&narrow, rate.as_str()) && has(&narrow, "Tested on "));
}

/// In a pane too narrow for Info beside the rows, with Info open and the
/// pointer on a Readings Over Time row, no readout text ends past Info's
/// left edge, and the value is still shown; with Info shut the same
/// readout reaches past that edge, so the check bites (Trevor on #1582).
/// The pane is 432 wide, so Info starts about 120 from its left: past
/// the hovered row's value alone (about 100) and short of its time and
/// value together (about 137). The pointer is just left of that edge.
fn the_readout_stays_clear_of_info_over_the_rows(s: &Steadiness) {
    // Each text drawn, with where it starts and ends, and Info's left
    // edge as the pane works it out: in a fresh context each time, as a
    // pointer one call left behind would still hover in the next.
    let drawn = |at: Option<egui::Pos2>, info: bool| {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut all = Vec::new();
        let mut left = None;
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(432.0, 700.0),
                )),
                events: at.map(egui::Event::PointerMoved).into_iter().collect(),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    left = theme::info_over_left(ui.available_rect_before_wrap(), true);
                    let opts = Opts {
                        info,
                        ..Default::default()
                    };
                    draw(ui, Some(s), "", View::Readings, &[true, true, false], opts);
                });
            });
            fn texts(shape: &egui::Shape, into: &mut Vec<(String, f32, f32)>) {
                match shape {
                    egui::Shape::Text(t) => {
                        let r = t.visual_bounding_rect();
                        into.push((t.galley.text().to_string(), r.left(), r.right()));
                    }
                    egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
                    _ => {}
                }
            }
            all.clear();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        }
        (
            all,
            left.expect("432 is too narrow for Info beside the rows"),
        )
    };
    // The readout: what the pointer on a row adds to the pane.
    let readout = |at: egui::Pos2, info: bool| {
        let (still, _) = drawn(None, info);
        let (all, left) = drawn(Some(at), info);
        let still: Vec<String> = still.into_iter().map(|t| t.0).collect();
        let added: Vec<_> = all.into_iter().filter(|t| !still.contains(&t.0)).collect();
        (added, left)
    };
    // Just left of where Info would start, on a row whose readout
    // writes the time: the pointer's own row.
    let x = drawn(None, false).1 - 8.0;
    let at = (2..28)
        .map(|i| egui::pos2(x, i as f32 * 25.0))
        .find(|&at| readout(at, false).0.iter().any(|t| t.0.contains(':')))
        .unwrap_or_else(|| {
            let (all, left) = drawn(Some(egui::pos2(x, 200.0)), false);
            panic!("no point on a Readings row (Info from {left}): {all:?}")
        });
    let (shut, left) = readout(at, false);
    assert!(shut.iter().any(|t| t.2 > left), "{left}: {shut:?}");
    let (open, left) = readout(at, true);
    assert!(!open.is_empty(), "the value stays");
    for (text, _, end) in &open {
        assert!(*end <= left, "{text} ends at {end}, past Info at {left}");
    }
}

/// A series with too few readings says so once, in its row, not again
/// in the open Info panel.
#[test]
fn too_few_readings_is_said_once() {
    let cfg = SynthConfig {
        duration_s: 60.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 270.0, |_| 0.0);
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let s = compute(&log_of(&live).expect("beat rate"), None);
    let few: Vec<String> = s
        .report
        .series
        .iter()
        .filter(|c| c.autocorrelation.is_none())
        .map(|c| c.headline.clone())
        .collect();
    assert!(!few.is_empty(), "a minute leaves a series too few readings");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    fn texts(shape: &egui::Shape, into: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => into.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, 700.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let opts = Opts {
                    info: true,
                    take_span: None,
                    joined_in: None,
                    ..Default::default()
                };
                draw(
                    ui,
                    Some(&s),
                    "Tested over 1:00 of beats",
                    View::Readings,
                    &[true, true, true],
                    opts,
                );
            });
        });
        all.clear();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
    }
    for h in &few {
        let n = all.iter().filter(|t| t.contains(h.as_str())).count();
        assert_eq!(n, 1, "{h}: {all:?}");
    }
}

/// In a short pane the Info panel scrolls inside it rather than running
/// off its bottom, and Cycle's note sits above each plot, inside its
/// column, clear of the panel.
fn a_short_panes_info_scrolls_and_the_cycle_note_stays_in_its_column(s: &Steadiness) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let (w, h) = (1440.0, 300.0);
    let mut out = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let opts = Opts {
                    info: true,
                    take_span: None,
                    joined_in: None,
                    ..Default::default()
                };
                draw(
                    ui,
                    Some(s),
                    "Tested over 10:00 of beats",
                    View::Cycle,
                    &[true, true, true],
                    opts,
                );
            });
        }));
    }
    let out = out.unwrap();
    let mut texts = Vec::new();
    for c in &out.shapes {
        if let egui::Shape::Text(t) = &c.shape {
            let r = t.galley.rect.translate(t.pos.to_vec2());
            texts.push((t.galley.text().to_string(), r, c.clip_rect));
        }
    }
    // The pane's inner edge is 8 pt in from the window's.
    let panel_left = w - 8.0 - INFO_W;
    // The panel's words are clipped at the pane's foot: below it they
    // scroll.
    let panel: Vec<_> = texts.iter().filter(|t| t.1.left() >= panel_left).collect();
    assert!(
        panel.iter().any(|t| t.0.contains("Tested on ")),
        "{texts:?}"
    );
    assert!(panel.iter().all(|t| t.2.bottom() <= h), "{panel:?}");
    let notes: Vec<_> = texts.iter().filter(|t| t.0.contains("cycles")).collect();
    assert!(!notes.is_empty(), "{texts:?}");
    for n in notes {
        assert!(n.1.left() >= 0.0 && n.1.right() < panel_left, "{n:?}");
    }
    // No axis label runs past the line before the panel.
    let line = panel_left - 12.0 / 2.0;
    for t in texts.iter().filter(|t| t.1.left() < panel_left) {
        assert!(t.1.right() <= line, "{t:?}");
    }
    // The plots take the room left under their notes.
    let axis: Vec<_> = texts.iter().filter(|t| t.0.ends_with(" s/d")).collect();
    assert!(!axis.is_empty(), "{texts:?}");
    assert!(axis.iter().all(|t| t.1.bottom() <= h), "{axis:?}");
}

/// Each view's Info panel opens at its top, with its heading in view:
/// one scrolled down and closed, or another view's, does not open
/// scrolled.
fn the_info_panel_opens_at_its_top(s: &Steadiness) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let (w, h) = (1440.0, 300.0);
    let panel_left = w - 8.0 - INFO_W;
    let at = egui::pos2(w - INFO_W / 2.0, h / 2.0);
    // One pass: the panel's heading, if in view, with `wheel` scrolling
    // the panel, or no pane at all.
    let pass = |view: Option<View>, wheel: bool| {
        let mut events = vec![egui::Event::PointerMoved(at)];
        if wheel {
            events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -400.0),
                modifiers: Default::default(),
            });
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(view) = view {
                    let opts = Opts {
                        info: true,
                        take_span: None,
                        joined_in: None,
                        ..Default::default()
                    };
                    draw(ui, Some(s), "", view, &[true, true, true], opts);
                }
            });
        });
        let label = view.map(View::label).unwrap_or_default();
        out.shapes.iter().any(|c| match &c.shape {
            egui::Shape::Text(t) => {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                t.galley.text() == label && r.left() >= panel_left && r.top() >= c.clip_rect.top()
            }
            _ => false,
        })
    };
    assert!(pass(Some(View::Cycle), false), "opens at its top");
    for _ in 0..20 {
        pass(Some(View::Cycle), true);
    }
    assert!(
        !pass(Some(View::Cycle), false),
        "scrolled, the heading is out of view"
    );
    // Another view's panel opens at its top.
    assert!(pass(Some(View::Readings), false));
    // Closed and opened again: at its top.
    pass(None, false);
    assert!(pass(Some(View::Cycle), false));
}

#[test]
fn fft_renderer_paints_input_availability_in_both_rate_displays() {
    // Constructed beat/grid fixtures only: this tests presentation, not
    // acquisition, audio detection or a new spectral estimator.
    let mut state = compute(&context_log(), None);
    let c = steadiness::check_series(
        SeriesKind::Rate,
        Grid {
            t0: 0.0,
            step: 10.0,
            y: (0..40).map(|i| (i as f64).sin()).collect(),
        },
        None,
        None,
        None,
        &[],
        &Config::default(),
    );
    assert!(
        c.autocorrelation.is_some(),
        "exercise the actual FFT renderer"
    );
    state.report.series[0] = c;
    let ctx = egui::Context::default();
    theme::install(&ctx);
    for missing in [false, true] {
        let grid = Grid {
            t0: 0.0,
            step: 1.0,
            y: (0..256)
                .map(|i| {
                    if missing && i % 2 != 0 {
                        f64::NAN
                    } else {
                        (std::f64::consts::TAU * i as f64 / 64.0).sin()
                    }
                })
                .collect(),
        };
        state.report.spectra =
            vec![
                timegrapher_core::spectrum::amplitude_spectrum(&grid, "rate", "ms", 1.0, 600)
                    .unwrap(),
            ];
        for (fft_timing, info) in [(false, false), (true, false), (false, true), (true, true)] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(900.0, 700.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    draw(
                        ui,
                        Some(&state),
                        "FFT support fixture",
                        View::Fft,
                        &[true, false, false],
                        Opts {
                            fft_timing,
                            info,
                            ..Default::default()
                        },
                    );
                });
            });
            let text = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            // Off the plot, in the Info panel only (#1528).
            assert_eq!(
                text.contains(if missing {
                    "128 of 256 grid samples available"
                } else {
                    "256 of 256 grid samples available"
                }),
                info,
                "{text}"
            );
            assert_eq!(
                text.contains(
                    "each size is a sine and a constant fitted together to the samples present"
                ),
                missing && info
            );
        }
    }
}

/// Wheel Periods marks the calibre's wheels in their own colour, named
/// beside their lines, or one minute and one hour when no wheel is
/// known; off, it marks neither.
#[test]
fn wheel_periods_marks_the_wheels_in_their_colour_or_the_reference_periods() {
    let mut state = compute(
        &context_log(),
        Some(vec![Wheel {
            name: "fourth wheel".into(),
            period_s: 60.0,
        }]),
    );
    state.report.series[0] = steadiness::check_series(
        SeriesKind::Rate,
        Grid {
            t0: 0.0,
            step: 10.0,
            y: (0..40).map(|i| (i as f64).sin()).collect(),
        },
        None,
        None,
        None,
        &[],
        &Config::default(),
    );
    let grid = Grid {
        t0: 0.0,
        step: 1.0,
        y: (0..256)
            .map(|i| (std::f64::consts::TAU * i as f64 / 64.0).sin())
            .collect(),
    };
    state.report.spectra =
        vec![
            timegrapher_core::spectrum::amplitude_spectrum(&grid, "rate", "ms", 1.0, 600).unwrap(),
        ];
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let wheel = theme::palette(ctx.style().visuals.dark_mode).callout;
    let drawn = |state: &Steadiness, wheels: bool| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, 700.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw(
                    ui,
                    Some(state),
                    "",
                    View::Fft,
                    &[true, false, false],
                    Opts {
                        wheels,
                        ..Default::default()
                    },
                );
            });
        });
        let texts: Vec<(String, Color32)> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.fallback_color)),
                _ => None,
            })
            .collect();
        (texts, format!("{:?}", out.shapes))
    };
    let named =
        |texts: &[(String, Color32)], name: &str| texts.iter().filter(|(t, _)| t == name).count();
    // The wheel's grey is the call-out grey, which the plot's other
    // call-outs use too: the wheel's line and name add to what is drawn
    // in it.
    let in_wheel = |shapes: &str| shapes.matches(&format!("{wheel:?}")).count();
    let (on, shapes_on) = drawn(&state, true);
    assert_eq!(named(&on, "Fourth Wheel"), 1, "{on:?}");
    let (off, shapes_off) = drawn(&state, false);
    assert_eq!(named(&off, "Fourth Wheel"), 0, "{off:?}");
    assert!(
        in_wheel(&shapes_on) > in_wheel(&shapes_off),
        "the wheel's line and name in its colour"
    );
    // No wheel known: one minute marked, beside the axis's own "1 min".
    state.wheels.clear();
    let (on, _) = drawn(&state, true);
    let (off, _) = drawn(&state, false);
    assert_eq!(named(&on, "1 min"), named(&off, "1 min") + 1, "{on:?}");
}

/// The Readings view dashes a series' two levels only where every
/// two-level test holds: a fit the tests turned down draws nothing.
#[test]
fn the_two_levels_are_dashed_only_when_the_tests_hold() {
    use timegrapher_core::twostate::{find, Params, Sample};
    let samples: Vec<Sample> = (0..200)
        .map(|i| Sample {
            start_s: i as f64 * 10.0,
            end_s: (i + 1) as f64 * 10.0,
            value: if (i / 10) % 2 == 0 { 1.0 } else { 3.0 } + (i % 3) as f64 * 0.01,
            ..Default::default()
        })
        .collect();
    let mut ts = find(&samples, &Params::default());
    ts.two_levels = true;
    assert_eq!(state_levels(Some(&ts)), Some([ts.low, ts.high]));
    ts.two_levels = false;
    assert_eq!(state_levels(Some(&ts)), None);
    assert_eq!(state_levels(None), None);
}

/// A take whose own clock corrects its rate is drawn on it: Readings
/// Over Time's rate dots move by the correction, as the tests' median
/// does, so the plot and the cards give one rate.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn a_takes_clock_corrects_the_readings_drawn() {
    let mut log = context_log();
    log.duration_s = 900.0;
    log.jumps.clear();
    log.clipped_beats.clear();
    // 2 s/d fast on the card's clock.
    let beat = timegrapher_core::synth::period(0.125, 2.0);
    log.beats = (0..7200)
        .map(|index| timegrapher_core::beats::Beat {
            time: index as f64 * beat,
            index,
            quality: 1.0,
        })
        .collect();
    let median = |s: &Steadiness| {
        let mut y: Vec<f64> = s.grids[0]
            .y
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect();
        y.sort_by(f64::total_cmp);
        y[y.len() / 2]
    };
    let heard = compute(&log, None);
    let fit = timegrapher_core::clock::ClockFit::fixed(20.0, log.duration_s);
    let clocked = compute_with(
        &log,
        &reading_breaks(Vec::new(), &log),
        None,
        Some(&fit),
        true,
        &Config::default(),
        &std::sync::atomic::AtomicU8::new(0),
    );
    let shift = timegrapher_core::clock::rate_error_s_per_day(20.0);
    let moved = median(&clocked) - median(&heard);
    assert!((moved.abs() - shift.abs()).abs() < 0.05, "{moved} {shift}");
    let tested = clocked.report.series[0].median.expect("a median");
    assert!((tested - median(&clocked)).abs() < 0.05, "{tested}");
}

// Known beat records only: these controls do not run the detector.
fn context_log() -> BeatLog {
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 120.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..960)
            .map(|index| timegrapher_core::beats::Beat {
                time: index as f64 * 0.125 + if index >= 480 { 0.03 } else { 0.0 },
                index,
                quality: if index % 13 == 0 { 0.2 } else { 1.0 },
            })
            .collect(),
        amplitude_windows: Vec::new(),
        clipped_beats: vec![1.0, 12.0, 41.0, 61.0, 80.0],
        clipped_samples: 17,
        jumps: vec![60.03],
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    }
}

#[test]
fn an_opened_take_keeps_the_sides_it_named_by_count() {
    // Sides named by the beat count alone at the jump: the log the
    // readings come from says so, as session's does, and its whole
    // take carries core's caveat.
    let mut log = context_log();
    log.by_count = vec![60.03];
    let live = LiveAnalyzer::from_log(log, LiveConfig::default());
    let derived = log_of(&live).expect("log");
    assert_eq!(derived.by_count, vec![60.03]);
    let m = timegrapher_core::session::measure(&derived, None, 0.0, 120.0);
    assert!(
        m.caveats.iter().any(|c| matches!(
            c,
            timegrapher_core::measure::Caveat::SidesByCount { count: 1 }
        )),
        "{:?}",
        m.caveats
    );
}

#[test]
fn an_opened_take_keeps_its_lock_template_caveat() {
    // A file whose first chunk was read with the short template (#1503):
    // the log the readings come from says so, as session's does, and its
    // whole take carries core's caveat (#2536).
    let mut log = context_log();
    log.lock_template_kept = true;
    let live = LiveAnalyzer::from_log(log, LiveConfig::default());
    let derived = log_of(&live).expect("log");
    assert!(derived.lock_template_kept);
    let m = timegrapher_core::session::measure(&derived, None, 0.0, 120.0);
    assert!(
        m.caveats
            .contains(&timegrapher_core::measure::Caveat::LockTemplateKept),
        "{:?}",
        m.caveats
    );
    // One read without it carries none.
    let plain = LiveAnalyzer::from_log(context_log(), LiveConfig::default());
    assert!(!log_of(&plain).expect("log").lock_template_kept);
}

#[test]
fn derived_log_keeps_known_cuts_and_beat_quality() {
    let log = context_log();
    let original: Vec<_> = log
        .beats
        .iter()
        .map(|b| (b.time, b.index, b.quality))
        .collect();
    let mut live = LiveAnalyzer::from_log(log, LiveConfig::default());
    live.set_breaks(vec![40.0, 70.0]);
    let derived = log_of(&live).unwrap();
    assert_eq!(derived.jumps, [40.0, 60.03, 70.0]);
    assert_eq!(
        derived
            .beats
            .iter()
            .map(|b| (b.time, b.index, b.quality))
            .collect::<Vec<_>>(),
        original
    );
    assert_eq!(derived.clipped_beats, live.clipped_beats());
    assert_eq!(derived.duration_s, live.duration_s());
    assert_eq!(derived.clipped_samples, 0, "not counted live, unchanged");
}

/// Both ends of a masked stretch are cuts, so no 10-second reading
/// downstream reaches across one or takes in a ragged edge beside one.
#[test]
fn a_masked_stretch_is_cut_at_both_ends() {
    let mut live = LiveAnalyzer::from_log(context_log(), LiveConfig::default());
    live.set_masked(&[(20.0, 33.5)]);
    let derived = log_of(&live).unwrap();
    assert_eq!(derived.jumps, [20.0, 33.5, 60.03]);
    assert!(derived
        .beats
        .iter()
        .all(|b| !(20.0..33.5).contains(&b.time)));
}

/// A take's break inside a joined span keeps the time its gap held,
/// on the joined times; the joins themselves hold none.
#[test]
fn a_join_keeps_the_gaps_of_the_breaks_inside_its_spans() {
    use timegrapher_core::breaks::Break;
    let mut log = context_log();
    log.jumps = vec![60.03];
    let cut = |audio_s, gap_s| Break { audio_s, gap_s };
    // One stretch after a 10 s settle, and a second after a move.
    let (joined, cuts) = join(
        &log,
        &[(10.0, 70.0), (80.0, 110.0)],
        &[cut(60.03, 30.0)],
        None,
    );
    assert_eq!(cuts.len(), 2, "{cuts:?}");
    assert!(
        (cuts[0].audio_s - 50.03).abs() < 1e-9 && cuts[0].gap_s == 30.0,
        "{cuts:?}"
    );
    assert_eq!(cuts[1].gap_s, 0.0, "{cuts:?}");
    assert!(joined.jumps.contains(&cuts[1].audio_s), "{cuts:?}");
}

/// A break exactly where a span starts adds nothing: the join there
/// already cuts, with no time, and the first span starts unbroken.
#[test]
fn a_break_at_a_spans_start_adds_no_cut() {
    use timegrapher_core::breaks::Break;
    let log = context_log();
    let cut = |audio_s, gap_s| Break { audio_s, gap_s };
    let (_, cuts) = join(
        &log,
        &[(10.0, 70.0), (80.0, 110.0)],
        &[cut(10.0, 30.0), cut(80.0, 30.0)],
        None,
    );
    assert!(
        cuts.iter().all(|c| c.gap_s == 0.0 && c.audio_s > 0.0),
        "{cuts:?}"
    );
}

#[test]
fn derived_join_transports_cuts_and_existing_sample_context() {
    let mut log = context_log();
    log.jumps = vec![5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 60.03, 80.0, 110.0];
    let spans = [(10.0, 20.0), (30.01, 30.02), (40.0, 80.0)];
    let joined = join(&log, &spans, &[], None).0;
    // The empty middle span adds neither a join nor a cut. The second
    // retained span starts at15 (ten seconds plus the existing5s gap).
    assert_eq!(joined.jumps, [0.0, 5.0, 15.0, 35.03]);
    assert_eq!(joined.duration_s, 55.0);
    assert_eq!(joined.clipped_beats, [2.0, 16.0, 36.0]);
    assert_eq!(joined.clipped_samples, 17, "existing whole-log counter");
    let kept: Vec<_> = log
        .beats
        .iter()
        .filter(|b| (10.0..20.0).contains(&b.time) || (40.0..80.0).contains(&b.time))
        .collect();
    assert_eq!(joined.beats.len(), kept.len());
    for (out, input) in joined.beats.iter().zip(kept) {
        assert_eq!(out.quality, input.quality);
        assert_eq!(
            out.time,
            input.time - if input.time < 20.0 { 10.0 } else { 25.0 }
        );
    }
    assert!(joined.beats.windows(2).all(|b| b[0].index < b[1].index));
}

#[test]
fn derived_join_keeps_amplitude_sides_on_the_renumbered_beats() {
    use timegrapher_core::amplitude::AmplitudeWindow;
    // A join never renames a side (#1146): stretches that start on a Tick
    // or on a Tock keep every window's sides and signs as they were.
    for (start, second_start, expected_swaps) in
        [(0.0, 40.0, [false, false]), (0.125, 40.125, [false, false])]
    {
        let end = start + 10.0;
        let mut log = context_log();
        let window = |a, b| AmplitudeWindow {
            start_s: a,
            end_s: b,
            even_deg: Some(260.0),
            odd_deg: Some(280.0),
            beat_error_ms: Some(0.4),
            beat_error_unlock_ms: Some(-0.2),
            even_unlock_ms: Some(-3.0),
            odd_unlock_ms: Some(-4.0),
            even_drop_ms: Some(0.1),
            odd_drop_ms: Some(0.5),
            extra: None,
            sound_1: [f32::NAN; 2],
        };
        log.amplitude_windows = vec![
            window(start - 1.0, start + 1.0),
            window(start + 2.0, start + 4.0),
            window(end - 1.0, end + 1.0),
            window(42.0, 44.0),
        ];
        let joined = join(
            &log,
            &[(start, end), (second_start, second_start + 10.0)],
            &[],
            None,
        )
        .0;
        assert_eq!(
            joined.amplitude_windows.len(),
            2,
            "only fully contained windows"
        );
        for (((a, b), w), expected_swap) in [(start, end), (second_start, second_start + 10.0)]
            .into_iter()
            .zip(&joined.amplitude_windows)
            .zip(expected_swaps)
        {
            let input_first = log.beats.iter().find(|x| x.time >= a).unwrap();
            let offset = if a == start {
                start
            } else {
                second_start - 15.0
            };
            let output_first = joined
                .beats
                .iter()
                .find(|x| x.time == input_first.time - offset)
                .unwrap();
            let swapped = (input_first.index - output_first.index) % 2 != 0;
            assert_eq!(
                swapped, expected_swap,
                "explicit first/later parity coverage"
            );
            assert_eq!(w.even_deg, Some(if expected_swap { 280.0 } else { 260.0 }));
            assert_eq!(
                w.beat_error_ms,
                Some(if expected_swap { -0.4 } else { 0.4 })
            );
            let mut expected = log
                .amplitude_windows
                .iter()
                .find(|w| w.start_s >= a && w.end_s <= b)
                .unwrap()
                .clone();
            expected.start_s -= offset;
            expected.end_s -= offset;
            if swapped {
                expected.swap_sides();
            }
            assert_eq!(
                serde_json::to_value(w).unwrap(),
                serde_json::to_value(&expected).unwrap()
            );
            assert_eq!(w.mean(), Some(270.0));
        }
    }
}

/// A rate reading over a dropout with no listed break is left out of
/// the views, as the tests leave it out.
#[test]
fn views_leave_out_a_rate_reading_over_a_dropout() {
    let period = timegrapher_core::timing::period_s(0.125, 10.0);
    let beats: Vec<Beat> = (0..1600)
        .map(|index| Beat {
            index,
            time: index as f64 * period,
            quality: 1.0,
        })
        // Nothing heard over the 2 s stretch from 34 s, inside the 10 s
        // reading from 30 s.
        .filter(|b| !(33.9..36.1).contains(&b.time))
        .collect();
    let log = BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 200.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let at = |g: &Grid, t: f64| g.y[((t - g.t0) / g.step).floor() as usize];
    let raw = steady_views::grids_with_breaks(&log, 10.0, &[]);
    assert!(at(&raw[0], 34.5).is_nan(), "the core grids leave it out");
    let s = compute(&log, None);
    assert!(at(&s.grids[0], 34.5).is_nan());
    assert!(at(&s.grids[0], 54.5).is_finite());
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test checking the derived view against core's piecewise fit"
)]
fn derived_compute_uses_existing_piecewise_analysis() {
    let mut log = context_log();
    // Unequal rates ensure whole-history weighting cannot be replaced by
    // a latest-piece fit. Keep the existing phase step and beat qualities.
    for b in &mut log.beats {
        let rate = if b.index < 480 { 10.0 } else { -20.0 };
        let local = if b.index < 480 {
            b.index
        } else {
            b.index - 480
        };
        b.time = if b.index < 480 { 0.0 } else { 60.03 }
            + local as f64 * timegrapher_core::timing::period_s(0.125, rate);
    }
    let lc = LongConfig {
        wheels: default_wheels(log.bph),
        ..Default::default()
    };
    let breaks = [timegrapher_core::breaks::Break {
        audio_s: 60.03,
        gap_s: 0.0,
    }];
    let long = longrun::analyse_with_breaks(&log, None, &breaks, &lc);
    let expected = steadiness::check(&log, None, &long, &lc, &Config::default());
    let actual = compute(&log, None);
    assert_eq!(
        serde_json::to_value(&actual.report).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    let cuts = timegrapher_core::clean::Cuts::new(None, &breaks, &[]).piece_cuts();
    let whole = timegrapher_core::timing::fit_pieces(&log.beats, log.bph, &cuts).unwrap();
    assert!((whole.rate_s_per_day + 5.0).abs() < 0.1);
    // The run's rate is the time gained over the time heard, over the same
    // pieces (#2093): about -5.0 too, never the latest piece's -20.
    let run = long.overall.as_ref().unwrap().rate_s_per_day;
    let fit_cuts = timegrapher_core::clean::Cuts::new(None, &breaks, &[]).fit_cuts(&log.beats);
    assert_eq!(
        Some(run),
        timegrapher_core::timing::rate_over_run(&log.beats, log.bph, &fit_cuts, long.slice_s)
    );
    assert!((run + 5.0).abs() < 0.1, "{run}");
    assert!((run + 20.0).abs() > 10.0, "not latest piece");
    assert_eq!(
        actual.grids[0].y.len(),
        steady_views::grids_with_breaks(&log, 10.0, &breaks)[0]
            .y
            .len()
    );
}

#[test]
fn the_beat_error_view_gives_sizes_where_its_sign_turns() {
    use timegrapher_core::amplitude::AmplitudeWindow;
    // `after` ms of beat error after the jump at 60.03 s, 0.6 ms before.
    let log_with = |after: f64| {
        let mut log = context_log();
        for b in &mut log.beats {
            let be = if b.index < 480 { 0.6 } else { after };
            let half = be / 2000.0;
            b.time += if b.index % 2 == 1 { half } else { -half };
        }
        log.amplitude_windows = (0..60)
            .map(|i| {
                let a = i as f64 * 2.0;
                AmplitudeWindow {
                    start_s: a,
                    end_s: a + 2.0,
                    even_deg: Some(270.0),
                    odd_deg: Some(270.0),
                    beat_error_ms: Some(if a < 60.0 { 0.6 } else { after }),
                    beat_error_unlock_ms: Some(if a < 60.0 { 0.6 } else { after }),
                    even_unlock_ms: None,
                    odd_unlock_ms: None,
                    even_drop_ms: None,
                    odd_drop_ms: None,
                    extra: None,
                    sound_1: [f32::NAN; 2],
                }
            })
            .collect();
        log
    };
    let finite = |s: &Steadiness| -> Vec<f64> {
        s.grids[2]
            .y
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect()
    };
    let turned = compute(&log_with(-0.4), None);
    let be = finite(&turned);
    assert!(be.iter().all(|&v| v > 0.0), "{be:?}");
    assert!(be.iter().any(|&v| (v - 0.4).abs() < 1e-9), "{be:?}");
    // Where the beats' sign agrees either side, the readings keep theirs.
    let mut agree = log_with(0.4);
    for w in &mut agree.amplitude_windows {
        w.beat_error_unlock_ms = w.beat_error_unlock_ms.map(|v| -v);
    }
    let both_slow = compute(&agree, None);
    assert!(finite(&both_slow).iter().any(|&v| v < 0.0));
}

/// Each Cycle note gives one size (Norm, #1984): the rate's own cycle
/// its size peak to peak, the amplitude off its own cycle the search's
/// sine size at a search line, and elsewhere the swing, noise and all.
fn each_cycle_note_gives_one_size(s: &Steadiness) {
    let note = |i: usize| {
        let f = s.folds[i].as_ref().expect("a fold");
        let c = &s.report.series[i];
        (
            cycle_label(s, i, c, f, &steady_views::fold_columns(f)),
            c,
            f.period_s,
        )
    };
    let (rate_note, c, _) = note(0);
    let size = c.cycle_size_text().expect("the cycle's size");
    assert!(
        rate_note.contains(&format!("\n{size} peak to peak; ")),
        "{rate_note}"
    );
    let (amp_note, c, at) = note(1);
    match c.search_line_size_text(at) {
        Some(t) => assert!(
            amp_note.contains(&format!("\n{t} sine peak to peak; ")),
            "{amp_note}"
        ),
        None => assert!(amp_note.contains(", its noise included; "), "{amp_note}"),
    }
}

/// A watch whose rate swings once a minute (a fourth wheel fault) is
/// found periodic, and every view draws.
fn a_once_a_minute_swing_reads_periodic_and_every_view_draws(log: &BeatLog, s: Steadiness) {
    let rate = &s.report.series[0];
    assert!(rate.cycle.is_some(), "{}", rate.headline);
    assert!(s.folds[0].is_some());
    assert_eq!(s.fold_from[0], FoldFrom::Own);
    // The steady amplitude still has a Cycle chart, folded at the
    // rate's cycle (or a wheel's turn if the rate's didn't fit).
    assert!(s.folds[1].is_some());
    assert_ne!(s.fold_from[1], FoldFrom::Own);
    each_cycle_note_gives_one_size(&s);

    // A picked calibre's train names the cycle instead.
    let named = compute(
        log,
        Some(vec![Wheel {
            name: "seconds wheel".into(),
            period_s: 60.0,
        }]),
    );
    let wheel = named.report.series[0]
        .cycle
        .as_ref()
        .and_then(|c| c.wheel.clone())
        .or_else(|| {
            named.report.series[0]
                .period
                .as_ref()
                .and_then(|p| p.wheel.clone())
        });
    assert_eq!(wheel.as_deref(), Some("seconds wheel"));

    let ctx = egui::Context::default();
    theme::install(&ctx);
    for v in View::ALL {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, 700.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut shown = [true, false, true];
                series_switches(ui, &mut shown);
                draw(ui, Some(&s), "test", v, &shown, Opts::default());
            });
        });
        assert!(!out.shapes.is_empty());
    }

    // The map panes draw a map the core gives, with its key, and
    // say what they need when it gives none.
    let drawn = |s: &Steadiness, v: View| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, 700.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                draw(
                    ui,
                    Some(s),
                    "maps",
                    v,
                    &[true, false, false],
                    Opts::default(),
                );
            });
        });
        fn texts(shape: &egui::Shape, into: &mut String) {
            match shape {
                egui::Shape::Text(t) => into.push_str(&format!("{}\n", t.galley.text())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
                _ => {}
            }
        }
        let mut all = String::new();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        all
    };
    let mut s = s;
    // Not read yet (no STFT or Wavelet pane was shown): no note that it
    // can't be (#1830).
    s.maps = None;
    assert!(!drawn(&s, View::Stft).contains("needs"));
    s.maps = Some(Vec::new());
    assert!(drawn(&s, View::Stft).contains("The STFT Map needs"));
    let nan = f64::NAN;
    for method in ["stft", "sst"] {
        s.maps
            .get_or_insert_default()
            .push(timegrapher_core::timefreq::TimeFrequency {
                series: "rate",
                method,
                unit: "ms",
                step_s: 10.0,
                window_s: None,
                hop_s: Some(300.0),
                period_s: vec![600.0, 120.0, 30.0],
                t_s: vec![600.0, 900.0],
                values: vec![vec![0.1, 0.4, nan], vec![0.2, 0.3, 0.1]],
            });
    }
    for v in [View::Stft, View::Wavelet] {
        let t = drawn(&s, v);
        assert!(t.contains("not read") && !t.contains("needs"), "{v:?}: {t}");
    }
}

/// The lag a once-a-minute swing repeats at is noted beside its dot
/// on a plot of room, and is the dot's hover only on a short one, as
/// every point note is.
#[test]
fn a_repeats_note_is_hover_only_on_a_short_plot() {
    // Twenty minutes of beats whose timing swings once a minute.
    let beats = (0..9600)
        .map(|index| {
            let t = index as f64 * 0.125;
            timegrapher_core::beats::Beat {
                time: t + 0.002 * (std::f64::consts::TAU * t / 60.0).sin(),
                index,
                quality: 1.0,
            }
        })
        .collect();
    let log = BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 1200.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let s = compute(&log, None);
    let a = s.report.series[0].autocorrelation.as_ref().expect("acf");
    assert!(a.repeat_lag_s.is_some(), "no repeat found");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let drawn = |h: f32| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, h),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let opts = Opts::default();
                draw(
                    ui,
                    Some(&s),
                    "repeats",
                    View::Autocorrelation,
                    &[true, false, false],
                    opts,
                );
            });
        });
        fn texts(shape: &egui::Shape, into: &mut String) {
            match shape {
                egui::Shape::Text(t) => into.push_str(&format!("{}\n", t.galley.text())),
                egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
                _ => {}
            }
        }
        let mut all = String::new();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        all
    };
    assert!(drawn(500.0).contains("repeats at"));
    assert!(!drawn(150.0).contains("repeats at"));

    // Short is the plot's own height inside its x axis: given 110 pt,
    // the plot is under 100 pt and its note is hover only; given 130,
    // it isn't.
    let short_in = |h: f32| {
        let mut short = None;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, 900.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.allocate_ui(Vec2::new(400.0, h), |ui| {
                    ui.set_max_height(h);
                    short = Some(note_short(ui, &None, ("short", h as u32)));
                });
            });
        });
        short.unwrap()
    };
    assert!(short_in(110.0));
    assert!(!short_in(130.0));
}

/// Two wild readings among a hundred steady ones don't set the scale.
#[test]
fn a_few_wild_readings_leave_the_scale_alone() {
    let mut pts: Vec<[f64; 2]> = (0..116)
        .map(|i| [i as f64, 10.0 + (i % 7) as f64 * 0.5])
        .collect();
    pts[60][1] = 1200.0;
    pts[62][1] = 1140.0;
    // The scale the Readings view draws them on, one reading a point.
    let spread = |pts: &[[f64; 2]]| {
        steady_views::readings_range(&Grid {
            t0: 0.0,
            step: 1.0,
            y: pts.iter().map(|p| p[1]).collect(),
        })
    };
    let (lo, hi) = spread(&pts).unwrap();
    assert!(lo > 8.0 && hi < 16.0, "{lo} to {hi}");
    // Two states, a third of the readings each way, keep both.
    let two: Vec<[f64; 2]> = (0..90)
        .map(|i| [i as f64, if i % 3 == 0 { 30.0 } else { 10.0 }])
        .collect();
    let (lo, hi) = spread(&two).unwrap();
    assert!(lo < 10.0 && hi > 30.0, "{lo} to {hi}");
}

/// A wheel's line is a full call-out; a ×2 or a reference period is a
/// fainter one, in the same grey.
#[test]
fn a_wheels_twice_and_a_reference_are_fainter_call_outs() {
    let line = |turn| WheelLine {
        x: 1.0,
        turn,
        name: String::new(),
        side: String::new(),
        hover: String::new(),
    };
    assert_eq!(line(Turn::Wheel).width(), crate::strength::CALL_OUT_W);
    assert_eq!(line(Turn::Twice).width(), 1.0);
    assert_eq!(line(Turn::Reference).width(), 1.0);
    let pal = &theme::DARK;
    assert_eq!(line(Turn::Twice).ink(pal), line(Turn::Wheel).ink(pal));
}

/// A calibre's meshes are marked after its wheels, faint and named by
/// their pinion (#1472); one at a wheel's or a ×2's period is left to that
/// line, and with the marks off there are none.
#[test]
fn meshes_are_marked_faintly_unless_a_wheel_marks_their_period() {
    let w = |name: &str, period_s: f64| Wheel {
        name: name.into(),
        period_s,
    };
    let wheels = [w("fourth wheel", 60.0)];
    let mesh = |name: &str, period_s: f64| timegrapher_core::train::MeshLine {
        name: name.into(),
        wheel: String::new(),
        period_s,
        about: format!("about the {name}"),
    };
    let meshes = [
        mesh("fourth pinion", 60.0 / 9.0),
        mesh("third pinion", 600.0 / 13.0),
        mesh("centre pinion", 30.2),
    ];
    let marks = Marks {
        wheels: &wheels,
        meshes: &meshes,
        wheels_on: true,
        meshes_on: true,
    };
    let lines = wheel_lines(Some(marks), (0.0, 5.0));
    let got: Vec<(&str, &str, bool)> = lines
        .iter()
        .map(|l| (l.name.as_str(), l.side.as_str(), l.turn == Turn::Mesh))
        .collect();
    assert_eq!(
        got,
        [
            ("Fourth Wheel", "Fourth\nWheel", false),
            ("Fourth Wheel ×2", "Fourth\nWheel\n×2", false),
            ("Fourth Pinion Mesh", "Fourth\nPinion\nMesh", true),
            ("Third Pinion Mesh", "Third\nPinion\nMesh", true),
        ]
    );
    let line = &lines[2];
    assert_eq!(line.rank(), Rank::Faint);
    assert_eq!(line.width(), 1.0);
    // Core says what it is (`train::Mesh::line`).
    assert_eq!(line.hover, "Fourth Pinion Mesh: about the fourth pinion.");
    assert_eq!(
        timegrapher_core::steady_views::mesh_short("centre pinion"),
        "Centre Mesh"
    );
    assert!(wheel_lines(None, (0.0, 5.0)).is_empty());
    // Each switch alone (#1764): Mesh off leaves the wheels; Wheel
    // Periods off leaves the meshes, with no reference periods in place
    // of the wheels. The centre pinion's mesh, within 3% of the ×2 at
    // 30 s, is unmarked while that line shows and marked with its own name
    // once Wheel Periods is off (Hugh's ruling, Trevor on #1774).
    let names = |m: Marks<'_>| -> Vec<String> {
        wheel_lines(Some(m), (0.0, 5.0))
            .into_iter()
            .map(|l| l.name)
            .collect()
    };
    let no_meshes = Marks {
        meshes_on: false,
        ..marks
    };
    assert_eq!(names(no_meshes), ["Fourth Wheel", "Fourth Wheel ×2"]);
    let no_wheels = Marks {
        wheels_on: false,
        ..marks
    };
    assert_eq!(
        names(no_wheels),
        [
            "Fourth Pinion Mesh",
            "Third Pinion Mesh",
            "Centre Pinion Mesh"
        ]
    );
    assert!(!names(marks).contains(&"Centre Pinion Mesh".to_string()));
}

/// A trend or a split of levels the headline leaves out says why, in
/// core's words, as `series` and the MCP view do (#954, #971); one it
/// names says nothing more.
#[test]
fn the_stats_line_says_why_a_trend_or_split_is_left_out() {
    use timegrapher_core::steadiness::{Changes, Segment, Trend};
    let mut c = steadiness::check_series(
        SeriesKind::Rate,
        Grid {
            t0: 0.0,
            step: 10.0,
            y: (0..40).map(|i| (i as f64).sin()).collect(),
        },
        None,
        None,
        None,
        &[],
        &Config::default(),
    );
    let dropped = "not significant after Holm's correction (p 0.031 alone)";
    c.trend = Some(Trend {
        per_hour: 0.42,
        explained: 0.1,
        curve_explained: 0.1,
        start: 0.0,
        end: 0.0,
        turn: None,
        p_value: 0.031,
        significant: false,
        named: false,
        note: Some(dropped.into()),
    });
    let small = "under the 20% a level change needs";
    let seg = |a: f64| Segment {
        start_s: a,
        end_s: a + 100.0,
        mean: a,
    };
    c.changes = Some(Changes {
        block_s: 60.0,
        block_sigma: 1.0,
        long_run_sigma: 1.0,
        segments: vec![seg(0.0), seg(100.0), seg(200.0)],
        explained: 0.1,
        p_value: 0.5,
        named: false,
        note: Some(small.into()),
    });
    let line = stats_line(&c);
    assert!(
        line.contains(&format!("trend +0.42 s/d/h, {dropped}")),
        "{line}"
    );
    assert!(
        line.contains(&format!("3 stretches of one level, {small}")),
        "{line}"
    );
    // Named, with one stretch: no note, no stretches.
    if let Some(t) = c.trend.as_mut() {
        t.named = true;
        t.note = None;
    }
    if let Some(ch) = c.changes.as_mut() {
        ch.segments.truncate(1);
    }
    let line = stats_line(&c);
    assert!(
        line.contains("trend +0.42 s/d/h ·") || line.ends_with("trend +0.42 s/d/h"),
        "{line}"
    );
    assert!(!line.contains("stretches"), "{line}");
}

/// The amplitude's statistics say degrees as its sentence does, "°", not
/// core's unit name "deg".
#[test]
fn the_amplitude_stats_line_says_degrees() {
    let c = steadiness::check_series(
        SeriesKind::Amplitude,
        Grid {
            t0: 0.0,
            step: 10.0,
            y: (0..40).map(|i| 270.0 + (i as f64).sin()).collect(),
        },
        None,
        None,
        None,
        &[],
        &Config::default(),
    );
    let line = stats_line(&c);
    assert!(line.contains("median 270°"), "{line}");
    // Its ± from one reading to the next is at 1°, rounded up, as core's
    // headline writes it (Walter's ±5.8° beside ±6°, #1470).
    let st = c.short_term_sd.expect("a short-term SD");
    let pm = format!("±{}° reading to reading", st.ceil().max(1.0));
    assert!(line.contains(&pm), "{line}");
    assert!(line.contains("° ·"), "{line}");
    assert!(!line.contains("deg"), "{line}");
    assert!(!line.contains(" °"), "{line}");
}

/// The readings plot draws level lines only where the words name the
/// levels; stretches the level test turns down draw none (#1112).
#[test]
fn level_lines_are_drawn_only_where_the_words_name_them() {
    use timegrapher_core::steadiness::{Changes, Segment};
    let mut c = steadiness::check_series(
        SeriesKind::BeatError,
        Grid {
            t0: 0.0,
            step: 10.0,
            y: (0..40).map(|i| 0.37 + 0.01 * (i as f64).sin()).collect(),
        },
        None,
        None,
        None,
        &[],
        &Config::default(),
    );
    let seg = |a: f64, mean: f64| Segment {
        start_s: a,
        end_s: a + 100.0,
        mean,
    };
    c.changes = Some(Changes {
        block_s: 60.0,
        block_sigma: 1.0,
        long_run_sigma: 1.0,
        segments: vec![seg(0.0, 0.35), seg(100.0, 0.39), seg(200.0, 0.37)],
        explained: 0.1,
        p_value: 0.5,
        named: false,
        note: Some("under the 20% a level change needs".into()),
    });
    assert!(level_lines(&c).is_empty());
    assert!(stats_line(&c).contains("3 stretches of one level"));
    c.changes.as_mut().unwrap().named = true;
    assert_eq!(
        level_lines(&c),
        [
            [[0.0, 0.35], [100.0, 0.35]],
            [[100.0, 0.39], [200.0, 0.39]],
            [[200.0, 0.37], [300.0, 0.37]],
        ]
    );
    c.changes.as_mut().unwrap().segments.truncate(1);
    assert!(level_lines(&c).is_empty(), "one stretch is no level change");
}

/// Axis numbers on screen carry a true minus, as the design guide asks
/// where numbers line up (#1402); zero never reads "−0".
#[test]
fn axis_numbers_on_screen_carry_a_true_minus() {
    assert_eq!(value_text(SeriesKind::Rate, -2.0, 1.0), "\u{2212}2 s/d");
    assert_eq!(
        value_text(SeriesKind::BeatError, -0.25, 0.05),
        "\u{2212}0.25 ms"
    );
    assert_eq!(value_text(SeriesKind::Amplitude, 4.0, 1.0), "4°");
    assert_eq!(plain(-0.5, 0.5), "\u{2212}0.5");
    assert_eq!(plain(-0.0, 0.5), "0.0");
}

/// The Allan plot names its dashed line only where it is a line: with one
/// point there is none, and the caption would cover the least scatter's
/// label (#1560).
#[test]
fn a_one_point_independence_line_has_no_caption() {
    assert_eq!(independent_caption_at(&[]), None);
    assert_eq!(independent_caption_at(&[[1.0, 0.5]]), None);
    assert_eq!(
        independent_caption_at(&[[1.0, 0.5], [2.0, 0.2]]),
        Some([2.0, 0.2])
    );
}

/// Readings Over Time's readout writes the time on its axis, and whose
/// time it is while a position's stretches are joined end to end, as
/// the axis title does (#1277).
#[test]
fn the_readings_readout_says_whose_time_it_is() {
    assert_eq!(readout_time(252.0, None), "4:12");
    assert_eq!(readout_time(252.0, Some("DD")), "4:12 in DD");
    assert_eq!(readout_time(3725.0, None), "1:02:05");
}

/// A reading alone between two masks as long as each other: the pointer on
/// its dot reads it on Readings Over Time, and in either mask reads nothing,
/// where it read the nearest reading all through both (#4478).
#[test]
fn readings_over_time_reads_nothing_in_a_mask() {
    // Fifteen minutes, a reading 10 pt long: read over its own time.
    reads_alone_and_not_beside(900, &[0.0, 1.4, 4.5], &[10.0, 20.0, 50.0, 90.0]);
    // Three hours, a reading under a point long: read over its dot.
    reads_alone_and_not_beside(10_800, &[0.0, 1.0], &[3.0, 4.0]);
}

/// A take of `take_s` with a reading alone between two masks reads it with
/// the pointer each of `on` pt to either side of its dot, and nothing at
/// each of `beside`.
fn reads_alone_and_not_beside(take_s: i64, on: &[f32], beside: &[f32]) {
    let beat = |index: i64| timegrapher_core::beats::Beat {
        index,
        time: index as f64 * 0.125,
        quality: 1.0,
    };
    let log = BeatLog {
        duration_s: take_s as f64,
        beats: (0..take_s * 8).map(beat).collect(),
        clipped_beats: Vec::new(),
        jumps: Vec::new(),
        ..context_log()
    };
    let mut live = LiveAnalyzer::from_log(log, LiveConfig::default());
    live.set_masked(&[(300.0, 400.0), (410.0, 510.0)]);
    let s = compute(&log_of(&live).expect("log"), None);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let pass = |at: egui::Pos2| {
        let mut out = egui::FullOutput::default();
        for _ in 0..3 {
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 400.0));
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(at)],
                ..Default::default()
            };
            out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let rate = [true, false, false];
                    draw(ui, Some(&s), "", View::Readings, &rate, Opts::default());
                });
            });
        }
        out.shapes
    };
    let mut dots: Vec<egui::Pos2> = (pass(egui::pos2(1.0, 1.0)).iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Circle(d) if d.radius == READING_R => Some(d.center),
            _ => None,
        })
        .collect();
    dots.sort_by(|a, b| a.x.total_cmp(&b.x));
    let steps: Vec<f32> = dots.windows(2).map(|w| w[1].x - w[0].x).collect();
    let step = steps[0];
    let long = |i: usize| steps[i] > 5.0 * step;
    let alone = (1..steps.len()).find(|&i| long(i - 1) && long(i));
    let alone = alone.unwrap_or_else(|| panic!("no dot alone: {steps:?}"));
    let figures = |at: egui::Pos2| {
        let texts = pass(at).into_iter().filter_map(|c| match c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        });
        texts.filter(|t| t.ends_with(" s/d")).count()
    };
    let none = figures(egui::pos2(1.0, 1.0));
    let read = |i: usize, off: f32| figures(dots[i] + Vec2::new(off, 0.0)) > none;
    for (offs, reads) in [(on, true), (beside, false)] {
        for off in offs.iter().flat_map(|&o| [o, -o]) {
            assert_eq!(read(alone, off), reads, "{off} from it");
        }
    }
    // Between two readings with none missing, the nearer is read.
    assert!(read(0, 0.48 * step) && read(0, 0.52 * step));
}

/// While Info is drawn over the rows, a row's readout stops at Info's
/// left edge; with Info shut or beside the rows the row's own edge is
/// the limit (#1580).
#[test]
fn the_readout_stops_at_infos_left_edge_while_info_is_over_the_rows() {
    let narrow = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(540.0, 400.0));
    let wide = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 400.0));
    let left = theme::info_over_left(narrow, true).expect("over the rows");
    assert_eq!(left, 540.0 - INFO_W - 4.0);
    assert_eq!(theme::info_over_left(narrow, false), None);
    assert_eq!(theme::info_over_left(wide, true), None);
    assert_eq!(readout_right(532.0, Some(left)), left);
    assert_eq!(readout_right(532.0, None), 532.0);
}

/// A short row drops the readout's range first, then "mean of 8", then
/// the time, and the value only when it doesn't fit alone; nothing it
/// draws runs past its right edge (Hugh on #1580).
#[test]
fn a_short_readout_keeps_the_value_longest() {
    let s = |t: &str| t.to_string();
    let band = vec![s("157°"), s("mean of 8"), s("150 to 162")];
    let time = Some(s("2:07:06"));
    assert_eq!(
        readout_choices(time.clone(), &band),
        vec![
            (time.clone(), Some(s("157°, mean of 8, 150 to 162"))),
            (time.clone(), Some(s("157°, mean of 8"))),
            (time.clone(), Some(s("157°"))),
            (None, Some(s("157°"))),
        ]
    );
    assert_eq!(
        readout_choices(None, &[s("157°")]),
        vec![(None, Some(s("157°")))]
    );
    assert_eq!(
        readout_choices(time.clone(), &[]),
        vec![(time.clone(), None)]
    );

    let ctx = egui::Context::default();
    theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 400.0));
    let title = egui::Rect::from_min_size(egui::pos2(8.0, 8.0), Vec2::new(100.0, 14.0));
    // The readout's parts as drawn with the row's right edge at `right`.
    let drawn = |right: f32| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let parts = (time.clone(), band.clone());
                paint_readout(ui, (title, right), parts, Color32::RED);
            });
        });
        let mut parts = Vec::new();
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape {
                let r = t.visual_bounding_rect().right();
                assert!(r <= right, "{right}: {} ends at {r}", t.galley.text());
                parts.push(t.galley.text().to_string());
            }
        }
        parts
    };
    let mut seen: Vec<Vec<String>> = Vec::new();
    for right in (0..200).map(|i| title.right() + i as f32 * 3.0) {
        let parts = drawn(right);
        if seen.last() != Some(&parts) {
            seen.push(parts);
        }
    }
    let want: Vec<Vec<String>> = vec![
        vec![],
        vec![s("157°")],
        vec![s("2:07:06"), s("157°")],
        vec![s("2:07:06"), s("157°, mean of 8")],
        vec![s("2:07:06"), s("157°, mean of 8, 150 to 162")],
    ];
    assert_eq!(seen, want);
}

/// The Allan points resting on fewer differences than core judges by are
/// drawn hollow, the rest filled; the least scatter is on a filled one,
/// though a hollow one further along lies lower (Norm on #1985).
#[test]
fn allan_points_on_too_few_differences_are_hollow() {
    use timegrapher_core::steadiness::{
        Allan, ALLAN_HOLLOW_NOTE, ALLAN_JUDGED_DIFFERENCES as JUDGED,
    };
    let pairs = vec![200, 60, 20, JUDGED, JUDGED - 1, 3];
    let a = Allan {
        tau_s: vec![10.0, 20.0, 40.0, 80.0, 160.0, 320.0],
        deviation: vec![1.0, 0.8, 0.6, 0.5, 0.3, 0.1],
        white: vec![1.0; 6],
        judged: pairs.iter().map(|&n| n >= JUDGED).collect(),
        pairs,
        slope_short: None,
        best_tau_s: Some(80.0),
        best_deviation: Some(0.5),
        max_excess: 1.0,
        hollow_note: Some(ALLAN_HOLLOW_NOTE),
    };
    let (judged, hollow) = allan_judged(&a);
    assert_eq!(judged.len(), 4);
    assert_eq!(
        hollow,
        vec![
            [160f64.log10(), 0.3f64.log10()],
            [320f64.log10(), 0.1f64.log10()]
        ]
    );
    let best = [80f64.log10(), 0.5f64.log10()];
    assert!(judged.contains(&best) && !hollow.contains(&best));
}

/// A session whose rate has an Allan deviation running above the
/// independent line, its last point, on too few differences, just over
/// the line's end.
fn allan_session() -> Steadiness {
    allan_session_from(7)
}

/// [`allan_session`] with the points from `first` on hollow, on too few
/// differences, and the least scatter just before them: the earlier
/// `first`, the more room around the hollow note (4 leaves it mid-plot).
fn allan_session_from(first: usize) -> Steadiness {
    use timegrapher_core::steadiness::{
        Allan, ALLAN_HOLLOW_NOTE, ALLAN_JUDGED_DIFFERENCES as JUDGED,
    };
    let beats = (0..9600)
        .map(|index| Beat {
            time: index as f64 * 0.125 + 0.0005 * ((index * 7919) % 13) as f64 / 13.0,
            index,
            quality: 1.0,
        })
        .collect();
    let log = BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 1200.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let mut s = compute(&log, None);
    // The deviation runs above the independent line, its last point, on
    // too few differences, just over the line's end. The trace falls to
    // it from above left, so the note's first clear place off the trace
    // alone is below left, on the dashed line's name: only keeping off
    // that name moves it (Trevor on #2012).
    let tau: Vec<f64> = (0..8).map(|i| 10.0 * 2f64.powi(i)).collect();
    let white: Vec<f64> = tau.iter().map(|t| 1.0 / (t / 10.0).sqrt()).collect();
    let deviation: Vec<f64> = white
        .iter()
        .enumerate()
        .map(|(i, w)| if i < first { w * 1.3 } else { w * 1.1 })
        .collect();
    let pairs: Vec<usize> = (0..8)
        .map(|i| if i < first { 4000 >> i } else { JUDGED - 1 })
        .collect();
    s.report.series[0].allan = Some(Allan {
        judged: pairs.iter().map(|&n| n >= JUDGED).collect(),
        best_tau_s: Some(tau[first - 1]),
        best_deviation: Some(deviation[first - 1]),
        tau_s: tau,
        deviation,
        white,
        pairs,
        slope_short: None,
        max_excess: 1.05,
        hollow_note: Some(ALLAN_HOLLOW_NOTE),
    });
    s
}

/// The hollow points' note keeps clear of the dashed line's name and of
/// the least scatter's, where the first hollow point sits by them
/// (Walter on #2012: it was drawn over "if the readings were
/// independent").
#[test]
fn the_hollow_note_keeps_clear_of_the_allan_plots_other_labels() {
    use timegrapher_core::steadiness::ALLAN_HOLLOW_NOTE;
    // The hollow points from the sixth on: at the plot's foot by the
    // line's end (`allan_session`) the note has no place within a short
    // leader that crosses no line, so it is its point's hover there
    // (Walter 50 on #2359); here it has room, by the other two labels.
    let s = allan_session_from(5);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    fn texts(shape: &egui::Shape, into: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => {
                into.push((t.galley.text().trim().to_string(), t.visual_bounding_rect()))
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    for w in [700.0, 900.0, 1400.0, 1900.0] {
        let mut all = Vec::new();
        // Twice, as a note keeps the place it took last frame.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 500.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let shown = [true, false, false];
                    draw(ui, Some(&s), "hollow", View::Allan, &shown, Opts::default());
                });
            });
            all.clear();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        }
        let at = |want: &str| {
            all.iter()
                .find(|(t, _)| t.starts_with(want))
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{w}: no \"{want}\" in {all:?}"))
        };
        let note = at(ALLAN_HOLLOW_NOTE);
        for other in ["if the readings were independent", "least scatter at"] {
            assert!(
                !note.intersects(at(other)),
                "{w}: the note is on \"{other}\""
            );
        }
    }
}

/// Each note's leader on a plot (`all` its shapes, `lines` its plotted
/// lines) is short and crosses no other leader and no plotted line
/// (Walter 50 on #2359: two leaders of 230 px ran side by side across the
/// dashed line).
fn leaders_short_and_clear(
    all: &[egui::Shape],
    lines: &[[egui::Pos2; 2]],
    pal: &theme::Palette,
    (w, h): (f32, f32),
) {
    let leaders: Vec<[egui::Pos2; 2]> = all
        .iter()
        .filter_map(|s| match s {
            egui::Shape::LineSegment { points, stroke }
                if stroke.width == 1.0 && stroke.color == pal.text_secondary =>
            {
                Some(*points)
            }
            _ => None,
        })
        .collect();
    for l in &leaders {
        let long = l[0].distance(l[1]);
        assert!(
            long <= crate::marks::LEADER_MAX,
            "{w}x{h}: a leader {long} long"
        );
        for o in lines.iter().filter(|o| *o != l) {
            assert!(
                !crate::marks::segments_cross(*l, *o),
                "{w}x{h}: leader {l:?} crosses {o:?}"
            );
        }
    }
}

/// The Allan plot's labels sit where neither the deviation's line nor the
/// dashed independent line runs through their words (#2129: on two
/// takes of the v1.1 shakedown the dashed line struck through "least
/// scatter at 3 min: 0.02 ms" and "if the readings were independent").
#[test]
fn no_line_runs_through_the_allan_plots_labels() {
    let s = allan_session();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    // Every shape, flat, in the order drawn.
    fn flat(shape: &egui::Shape, into: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, into)),
            s => into.push(s.clone()),
        }
    }
    for (w, h) in [
        (700.0, 500.0),
        (900.0, 300.0),
        (1400.0, 500.0),
        (1900.0, 700.0),
        // A third of 1920x1080 and of 2560x1440, as with all three series
        // shown (Walter 50 on #2359).
        (1920.0, 330.0),
        (2560.0, 450.0),
    ] {
        let mut all = Vec::new();
        // Twice, as a note keeps the place it took last frame.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let shown = [true, false, false];
                    draw(ui, Some(&s), "allan", View::Allan, &shown, Opts::default());
                });
            });
            all.clear();
            out.shapes.iter().for_each(|c| flat(&c.shape, &mut all));
        }
        // The plotted lines: every run of segments that is neither across
        // nor down (the grid and the axes are).
        let sloped = |a: egui::Pos2, b: egui::Pos2| a.x != b.x && a.y != b.y;
        let mut lines: Vec<[egui::Pos2; 2]> = Vec::new();
        for s in &all {
            match s {
                egui::Shape::LineSegment { points, .. } if sloped(points[0], points[1]) => {
                    lines.push(*points);
                }
                egui::Shape::Path(p) => lines.extend(
                    p.points
                        .windows(2)
                        .filter(|q| sloped(q[0], q[1]))
                        .map(|q| [q[0], q[1]]),
                ),
                _ => {}
            }
        }
        leaders_short_and_clear(
            &all,
            &lines,
            theme::palette(ctx.style().visuals.dark_mode),
            (w, h),
        );
        let mut seen = 0;
        for s in &all {
            let egui::Shape::Text(t) = s else { continue };
            let text = t.galley.text().trim();
            if !(text.starts_with("least scatter at") || text == "if the readings were independent")
            {
                continue;
            }
            seen += 1;
            // The dashed line's name in the dashed line's quieter grey,
            // as on main; the least scatter in the text's.
            let pal = theme::palette(ctx.style().visuals.dark_mode);
            let want = if text.starts_with("least") {
                pal.text
            } else {
                pal.text_secondary
            };
            let colour = t.galley.job.sections.first().map(|s| s.format.color);
            assert_eq!(colour, Some(want), "{w}x{h}: \"{text}\"'s colour");
            let r = t.visual_bounding_rect();
            for l in &lines {
                assert!(
                    !crate::marks::crosses(r, l),
                    "{w}x{h}: a line {l:?} runs through \"{text}\" at {r:?}"
                );
            }
        }
        let names: Vec<String> = all
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(seen, 2, "{w}x{h}: both labels drawn {names:?}");
    }
}

/// The Autocorrelation plot's scale stops at a correlation of 1: the
/// room above it, kept for the Ljung–Box note, has no grid line or label
/// (#2129: its labels ran 1.05 to 1.35).
#[test]
fn the_autocorrelation_scale_stops_at_one() {
    for (lo, step) in [(-0.3, 0.05), (-0.25, 0.1), (-1.0, 0.25), (-0.2, 0.01)] {
        let marks = correlation_grid(1.0)(GridInput {
            bounds: (lo, 1.35),
            base_step_size: step,
        });
        let top = marks.iter().map(|m| m.value).fold(f64::MIN, f64::max);
        assert!(top <= 1.0 + 1e-9, "{lo}, {step}: a mark at {top}");
        assert!(
            top >= 1.0 - step - 1e-9,
            "{lo}, {step}: none near 1, top {top}"
        );
    }
}

/// The Autocorrelation plot itself labels nothing in the room above its
/// highest correlation (#2129): the plot is held to `correlation_grid`,
/// not only the helper.
#[test]
fn the_autocorrelation_plot_labels_nothing_above_one() {
    let s = allan_session();
    let a = s.report.series[0].autocorrelation.as_ref().expect("acf");
    // The highest correlation drawn: 1 at lag 0, or a little over where
    // core's estimate passes it at a long lag.
    let top =
        a.r.iter()
            .copied()
            .filter(|r| r.is_finite())
            .fold(1.0, f64::max);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    fn texts(shape: &egui::Shape, into: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => into.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    for h in [300.0, 500.0, 900.0] {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, h),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let shown = [true, false, false];
                draw(
                    ui,
                    Some(&s),
                    "acf",
                    View::Autocorrelation,
                    &shown,
                    Opts::default(),
                );
            });
        });
        let mut all = Vec::new();
        out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        let numbers: Vec<f64> = all
            .iter()
            .filter_map(|t| t.replace('\u{2212}', "-").parse::<f64>().ok())
            .collect();
        assert!(
            numbers.iter().any(|&v| (v - 1.0).abs() < 1e-9),
            "{h}: no 1 in {all:?}"
        );
        // Nothing a step (at most 0.05 here) past it: the room kept for
        // the Ljung–Box note, up to 1.35, is unlabelled.
        assert!(
            numbers.iter().all(|&v| v <= top + 0.05 + 1e-9),
            "{h}: {all:?}"
        );
    }
}

/// A plot's notes keep off each other's plates: two notes side by side,
/// the second's first place on the first's plate but clear of its
/// leader, so only keeping off the plate moves it (the #2012 rule, now
/// in `plot_notes`).
#[test]
fn plot_notes_keep_off_each_others_plates() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let frame = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(400.0, 300.0));
    let t = egui_plot::PlotTransform::new(
        frame,
        egui_plot::PlotBounds::from_min_max([0.0, 0.0], [400.0, 300.0]),
        egui::Vec2b::new(false, false),
    );
    let fill = ctx.style().visuals.extreme_bg_color.gamma_multiply(0.8);
    let out = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let c = theme::pal(ui).text;
            let note = |at: [f64; 2], text: &str, name| PlotNote {
                at: vec![at],
                text: text.to_string(),
                colour: c,
                name,
                short: false,
            };
            let notes = [
                Some(note([200.0, 150.0], "the first note here", "a")),
                Some(note([230.0, 150.0], "the second note", "b")),
            ];
            plot_notes(ui, &t, &notes, Vec::new(), egui::Id::new("notes"));
        });
    });
    let plates: Vec<egui::Rect> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill == fill => Some(r.rect),
            _ => None,
        })
        .collect();
    assert_eq!(plates.len(), 2, "{plates:?}");
    assert!(!plates[0].intersects(plates[1]), "{plates:?}");
}

/// On a short Allan plot (under 100 pt) the least scatter and the dashed
/// line's name still take a plate where one is clear, whole; only the
/// hollow note is its point's hover there (Hugh 28 on #2129's fix).
#[test]
fn a_short_allan_plot_still_shows_its_figure_and_its_lines_name() {
    use timegrapher_core::steadiness::ALLAN_HOLLOW_NOTE;
    // The hollow points mid-plot, so the hollow note has room by them
    // and is hover only for the short rule (Vernon 57 on #2359).
    let s = allan_session_from(4);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    fn texts(shape: &egui::Shape, into: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => into.push(t.galley.text().trim().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, into)),
            _ => {}
        }
    }
    let drawn = |pane_h: f32| {
        let mut all = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1900.0, 900.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.allocate_ui(Vec2::new(1880.0, pane_h), |ui| {
                        ui.set_max_height(pane_h);
                        let shown = [true, false, false];
                        draw(ui, Some(&s), "short", View::Allan, &shown, Opts::default());
                    });
                });
            });
            all.clear();
            out.shapes.iter().for_each(|c| texts(&c.shape, &mut all));
        }
        all
    };
    // Tall, the hollow note finds its plate by its point.
    let tall = drawn(500.0);
    assert!(tall.iter().any(|t| t == ALLAN_HOLLOW_NOTE), "{tall:?}");
    // Short: a pane of 130 pt leaves the plot under 100 inside its axis.
    let all = drawn(130.0);
    let least = all.iter().find(|t| t.starts_with("least scatter at"));
    let least = least.unwrap_or_else(|| panic!("no least scatter in {all:?}"));
    assert!(least.contains(':'), "{least}: not whole");
    assert!(
        all.iter().any(|t| t == "if the readings were independent"),
        "{all:?}"
    );
    assert!(!all.iter().any(|t| t == ALLAN_HOLLOW_NOTE), "{all:?}");
}

/// A CUSUM's time axis over two hours starts at one "0:00": the plot's
/// margin left of the first sound reaches past -5:00, where a grid line
/// was labelled "0:00" as well (#3493).
#[test]
fn a_cusums_time_axis_says_0_00_once() {
    let mut s = allan_session();
    let mut plots = 0;
    for cu in s.report.series.iter_mut().filter_map(|c| c.cusum.as_mut()) {
        plots += 1;
        let n = cu.t_s.len();
        for (k, t) in cu.t_s.iter_mut().enumerate() {
            *t = 7200.0 * k as f64 / (n - 1) as f64;
        }
    }
    let drawn = drawn_plot(&s, View::Cusum, (2560.0, 1300.0));
    let marks = |want: &str| drawn.texts.iter().filter(|(t, _)| t == want).count();
    assert!(plots > 0, "no CUSUM to draw");
    assert_eq!(
        (marks("0:00"), marks("5:00")),
        (plots, plots),
        "{:?}",
        drawn.texts
    );
}

/// The least scatter's label gives its averaging time to the second, as
/// `series` does: 320 s, where the axis marks 5 min (#3493).
#[test]
fn the_least_scatter_names_its_own_averaging_time() {
    let drawn = drawn_plot(&allan_session_from(6), View::Allan, (1900.0, 900.0));
    let least = |t: &str| t.starts_with("least scatter at 5 min 20 s: ");
    assert!(
        drawn.texts.iter().any(|(t, _)| least(t)),
        "{:?}",
        drawn.texts
    );
}

/// With the upper of Readings Over Time's two levels near the top of the
/// scale, under the key, the level's name keeps off the key (#3493).
#[test]
fn the_two_levels_name_keeps_off_the_key() {
    let mut s = allan_session();
    let g = &s.grids[0];
    let (lo, hi) = steady_views::readings_range(g).expect("a range");
    let key = steady_views::readings_key(g.step, g.y.iter().filter(|v| v.is_finite()).count());
    // From the plot's top down, past where the name clears the key.
    for down in 1..=8 {
        let level = hi - 0.04 * f64::from(down) * (hi - lo);
        let two = s.report.series[0].two_state.as_mut();
        let t = two.expect("a two-state fit");
        (t.low, t.high, t.two_levels) = (lo, level, true);
        let drawn = drawn_plot(&s, View::Readings, (1400.0, 900.0));
        let at = |want: &str| {
            let found = drawn.texts.iter().find(|(t, _)| one_line(t) == want);
            found.unwrap_or_else(|| panic!("{down}: no \"{want}\" in {:?}", drawn.texts))
        };
        let name = at(STATE_LEVELS).1.expand(crate::marks::NOTE_PAD);
        assert!(
            !name.intersects(at(&key).1),
            "{down}: the name is on the key"
        );
    }
}
