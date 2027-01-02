//! Tests of the Positions Test and the Dynamic Poise test's guided runs.

use super::*;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::measure::Caveat;
use timegrapher_core::synth::{generate, SynthConfig};

/// A half and its full-wind test, recorded on one sound card.
pub(super) static ONE_CARD: Cards = [Some(CARD), Some(CARD)];
const CARD: InputId = InputId {
    id: None,
    port: None,
    name: String::new(),
};

/// What `readings` of two tests, recorded on it, were read on.
fn read_on(readings: [&[Reading]; 2], lifts: [Option<f64>; 2]) -> [ReadOn; 2] {
    [0, 1].map(|i| {
        let mut on = ReadOn::of(readings[i], lifts[i]);
        on.rates.iter_mut().for_each(|r| r.card = Some(CARD));
        on
    })
}

/// The table's figures are core's figure text (#510).
#[test]
fn the_tables_figures_are_cores() {
    assert_eq!(signed(Some(-0.04), 1), "0.0");
    assert_eq!(signed(Some(-1.26), 1), "\u{2212}1.3");
    assert_eq!(signed(Some(2.0), 1), "+2.0");
    assert_eq!(plain(Some(-0.004), 2), "0.00");
    assert_eq!(plain(Some(-0.3), 2), "\u{2212}0.30");
    assert_eq!(plain(None, 0), "—");
}

/// The 24 Hours After half offers the full-wind tests kept in the
/// watch's takes that began 12 to 36 hours ago, newest first, and no
/// other.
#[test]
fn the_full_wind_tests_offered_are_those_from_12_to_36_hours_ago() {
    // The words the hovers give, from the same window.
    assert_eq!(full_wind_ago(), "12 to 36 hours ago");
    let dir = std::env::temp_dir().join(format!("tg-full-wind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let now = 1_800_000_000.0;
    let keep = |name: &str, hours: f64, wind_h: Option<f64>| {
        let take = dir.join(name);
        std::fs::create_dir_all(&take).unwrap();
        let f = FullWind {
            wind_h,
            against: None,
            listened: false,
            engine: crate::guided::engine(),
            full_wind_unread: false,
            format: RESULTS_FORMAT.into(),
            began_utc: String::new(),
            began_unix: now - hours * 3600.0,
            watch: "W".into(),
            calibre: String::new(),
            bph: None,
            lift_angle_deg: None,
            settle_s: None,
            measure_s: None,
            positions: vec![KeptRow {
                position: "DU".into(),
                rate_s_per_day: Some(1.0),
                amplitude_deg: None,
                beat_error_ms: None,
                beat_error_source: None,
                ses: timegrapher_core::session::FigureSes::NONE,
                stand_notes: Vec::new(),
                masked: Vec::new(),
                correction: None,
                clock_corrected: None,
            }],
            stops: Vec::new(),
        };
        std::fs::write(take.join(RESULTS_FILE), f.to_json()).unwrap();
    };
    assert_eq!(full_winds_in(&dir, now), [], "no takes folder");
    keep("a", 40.0, None);
    keep("b", 6.0, None);
    assert_eq!(full_winds_in(&dir, now), [], "too old and too new");
    keep("c", 30.0, None);
    keep("d", 20.0, None);
    // A 24 hour half's results, though in the window, are never offered.
    keep("e", 25.0, Some(24.0));
    let found: Vec<f64> = full_winds_in(&dir, now)
        .iter()
        .map(|f| f.hours_ago(now))
        .collect();
    assert_eq!(found, [20.0, 30.0], "newest first");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each full-wind test offered says when it began and what it
/// measured, so one stopped early can be told from a whole one.
#[test]
fn a_full_wind_choice_says_when_and_what_it_measured() {
    let row = |p: &str| KeptRow {
        position: p.into(),
        rate_s_per_day: Some(1.0),
        amplitude_deg: None,
        beat_error_ms: None,
        beat_error_source: None,
        ses: timegrapher_core::session::FigureSes::NONE,
        stand_notes: Vec::new(),
        masked: Vec::new(),
        correction: None,
        clock_corrected: None,
    };
    let mut f = FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        format: RESULTS_FORMAT.into(),
        began_utc: "2026-10-27T18:58:04.120Z".into(),
        began_unix: 0.0,
        watch: "W".into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: vec![row("DU")],
        stops: Vec::new(),
    };
    assert_eq!(
        choice_text(&f, Default::default()),
        "2026-10-27 18:58 UTC · Dial Up only"
    );
    f.positions = ORDER.iter().map(|p| row(p.code())).collect();
    assert_eq!(
        choice_text(&f, Default::default()),
        "2026-10-27 18:58 UTC · 6 positions"
    );
}

/// A figure that rounds to zero reads 0.0, with no sign.
#[test]
fn a_zero_reads_without_a_sign() {
    assert_eq!(signed(Some(-0.01), 1), "0.0");
    assert_eq!(signed(Some(0.04), 1), "0.0");
    assert_eq!(signed(Some(-0.06), 1), "−0.1");
    assert_eq!(signed(Some(2.0), 1), "+2.0");
    assert_eq!(signed(None, 1), "—");
}

/// The pane drawn for `test` in `phase` with `live` figures: each
/// piece of text and where it is.
fn drawn(test: &Test, phase: Phase, live: Option<&FreeCell>) -> Vec<(String, egui::Rect)> {
    drawn_with(Some(test), Some(phase), None, live)
}

/// [`drawn`] for any test, or none with an opened take's `saved` results.
fn drawn_with(
    test: Option<&Test>,
    phase: Option<Phase>,
    saved: Option<&FullWind>,
    live: Option<&FreeCell>,
) -> Vec<(String, egui::Rect)> {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut found = Vec::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                pane(
                    ui,
                    test,
                    phase,
                    None,
                    saved.map(|s| (s, &ONE_CARD)),
                    None,
                    live,
                    20.0,
                    false,
                    None,
                    (
                        "Current Position",
                        false,
                        [true; 3],
                        false,
                        (List::Six, "Dial Up"),
                        None,
                    ),
                );
            });
        });
        found = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => {
                    Some((t.galley.text().to_string(), t.visual_bounding_rect()))
                }
                _ => None,
            })
            .collect();
    }
    found
}

/// The banner's buttons keep their places as the test moves on: Stop
/// never moves, and Restart stays where it was, so a click meant for
/// Stop as a position's measuring ends never lands on Restart. They
/// sit on one line at one height, each at the left of its slot.
#[test]
fn the_test_buttons_keep_their_places_from_phase_to_phase() {
    let mut test = Test::new().timed(20.0, 60.0);
    let rect = |found: &[(String, egui::Rect)], text: &str| {
        found
            .iter()
            .find(|(t, _)| t == text)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| panic!("{text}: {found:?}"))
    };
    let at = |found: &[(String, egui::Rect)], text: &str| rect(found, text).center().x;
    assert!(matches!(test.tick(0.0), Phase::Settling(_)));
    let ph = test.tick(5.0);
    let settling = drawn(&test, ph, None);
    let measuring_phase = test.tick(30.0);
    assert!(matches!(measuring_phase, Phase::Measuring(_)));
    let measuring = drawn(&test, measuring_phase, None);
    assert_eq!(test.tick(85.0), Phase::Turn);
    let turn = drawn(&test, Phase::Turn, None);
    // Stop Test is on the Listen card; the banner keeps the rest in
    // their places.
    for found in [&settling, &measuring, &turn] {
        assert!(!found.iter().any(|(t, _)| t == "Stop"), "{found:?}");
    }
    let restart = at(&measuring, "Restart DU Measurement");
    assert_eq!(at(&settling, "Restart DU Measurement"), restart);
    assert_eq!(at(&turn, "Restart DU Measurement"), restart);
    test.advance(86.0);
    test.pause(90.0);
    let ph = test.tick(91.0);
    let paused = drawn(&test, ph, None);
    at(&paused, "Resume");
    // One line: every button's words start at the same height (their
    // ink ends lower where a letter has a tail).
    let y = rect(&measuring, "Restart DU Measurement").top();
    for (found, text) in [
        (&measuring, "Pause"),
        (&turn, "Start DD Measurement"),
        (&turn, "Restart DU Measurement"),
        (&paused, "Resume"),
    ] {
        let top = rect(found, text).top();
        assert!((top - y).abs() < 0.5, "{text} at {top}, Restart at {y}");
    }
    // On the title's line, so the step's button is in reach in the
    // shortest pane: never under the progress bar.
    let title = rect(&turn, "Next: Dial Down (DD)");
    let start = rect(&turn, "Start DD Measurement");
    assert!(
        (start.center().y - title.center().y).abs() < 6.0,
        "{title:?} {start:?}"
    );
    // Pause is its own width at the left of the first slot, where
    // Start begins, not stretched across it: its words sit well short
    // of the slot's middle, where a stretched button would centre them.
    let pause = rect(&measuring, "Pause");
    let start = rect(&turn, "Start DD Measurement");
    assert!(
        pause.center().x < start.center().x - 20.0,
        "{pause:?} {start:?}"
    );
    assert!(pause.left() > start.left(), "{pause:?} {start:?}");
}

/// The guided table's headings never run into each other: each ends
/// before the next begins.
#[test]
fn the_guided_tables_headings_stand_apart() {
    let mut test = Test::new().timed(20.0, 60.0);
    test.tick(0.0);
    let ph = test.tick(30.0);
    let found = drawn(&test, ph, None);
    let heads = [
        "Position",
        "Rate",
        "From Average",
        "Amplitude",
        "Beat Error",
    ];
    let rects: Vec<egui::Rect> = heads
        .iter()
        .map(|h| {
            found
                .iter()
                .find(|(t, _)| t == h)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("{h}: {found:?}"))
        })
        .collect();
    for (i, w) in rects.windows(2).enumerate() {
        assert!(
            w[0].right() + 8.0 <= w[1].left(),
            "{} ends at {}, {} begins at {}",
            heads[i],
            w[0].right(),
            heads[i + 1],
            w[1].left()
        );
    }
    // Each unit under its name, never the comma form (Hugh, #1086).
    for (i, unit) in [(1, "s/d"), (2, "s/d"), (3, "°"), (4, "ms")] {
        let n = rects[i];
        let under = |r: &egui::Rect| r.top() >= n.bottom() - 1.0;
        let at_right = |r: &egui::Rect| (r.right() - n.right()).abs() < 2.0;
        let ok = found
            .iter()
            .any(|(t, r)| t == unit && under(r) && at_right(r));
        assert!(ok, "{} over {unit}: {found:?}", heads[i]);
    }
    assert!(!found
        .iter()
        .any(|(t, _)| t.contains(", s/d") || t.contains(", ms")));
}

/// The position being measured shows its figures so far, once it has
/// them; before then it says it is measuring.
#[test]
fn the_position_being_measured_shows_its_figures_so_far() {
    let mut test = Test::new().timed(20.0, 60.0);
    test.tick(0.0);
    let phase = test.tick(30.0);
    let words =
        |found: Vec<(String, egui::Rect)>| found.into_iter().map(|(t, _)| t).collect::<Vec<_>>();
    let before = words(drawn(&test, phase, None));
    assert!(before.iter().any(|t| t == "Measuring…"), "{before:?}");
    let live = FreeCell::Read(Some(-4.25), Some(281.4), Some(0.31));
    let after = words(drawn(&test, phase, Some(&live)));
    for want in ["−4.2", "281", "0.31"] {
        assert!(after.iter().any(|t| t == want), "{want}: {after:?}");
    }
    assert!(!after.iter().any(|t| t == "Measuring…"), "{after:?}");
    // Settling, there is nothing to show yet, whatever is passed.
    let mut test = Test::new().timed(20.0, 60.0);
    test.tick(0.0);
    let ph = test.tick(5.0);
    let settling = words(drawn(&test, ph, Some(&live)));
    assert!(settling.iter().any(|t| t == "Settling…"), "{settling:?}");
    assert!(!settling.iter().any(|t| t == "281"), "{settling:?}");
}

/// A bump of the stand inside a position, masked: the position is read
/// without it, its rate comes back, the masked caveat says how much was
/// left out, and the masked seconds aren't counted as beats missing.
/// Masking after the test has finished reads it again.
#[test]
fn a_masked_bump_inside_a_position_is_left_out() {
    let each = SETTLE_S + MEASURE_S;
    // The first position, dial up, measures from 20 s to 80 s; the
    // bump knocks the beats about for 6 s from 45 s.
    let bump = (45.0, 51.0);
    let cfg = SynthConfig {
        duration_s: each * 6.0 + 1.0,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let audio = generate(
        &cfg,
        |_| 280.0,
        |t| {
            if t >= bump.0 && t < bump.1 {
                4000.0
            } else {
                3.0
            }
        },
    );
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let mut t = Test::new();
    t.tick(0.0);
    for i in 1..=6 {
        t.tick(each * i as f64);
        t.advance(each * i as f64);
    }
    let log = crate::steady::log_of(&live).expect("beat rate");
    t.finish(&log, None, &[]);
    let first = |t: &Test| t.readings.as_ref().unwrap()[0].measurement.clone();
    let bumped = first(&t).rate_s_per_day.unwrap();
    assert!((bumped - 3.0).abs() > 5.0, "the bump didn't show: {bumped}");

    let masked = [(bump.0 - 1.0, bump.1 + 1.0)];
    live.set_masked(&masked);
    let log = crate::steady::log_of(&live).expect("beat rate");
    t.reread(&log, None, &masked, f64::INFINITY);
    let m = first(&t);
    let rate = m.rate_s_per_day.unwrap();
    assert!((rate - 3.0).abs() < 1.0, "rate {rate}");
    assert!((m.masked_s - 8.0).abs() < 1e-9, "masked {}", m.masked_s);
    assert!(
        m.caveats
            .iter()
            .any(|c| matches!(c, Caveat::Masked { seconds } if (seconds - 8.0).abs() < 1e-9)),
        "{:?}",
        m.caveats
    );
    assert!(
        !m.caveats
            .iter()
            .any(|c| matches!(c, Caveat::BeatsMissing { .. })),
        "{:?}",
        m.caveats
    );
    // The other positions are as they were.
    let r = t.readings.as_ref().unwrap();
    assert_eq!(r.len(), 6);
    assert_eq!(r[1].measurement.masked_s, 0.0);
}

/// A jump in the beats inside a position (the sound lost its place by
/// 40 ms at 50 s): the position's rate is fitted on each side of it
/// and combined, as the whole take's is, not across it.
#[test]
fn a_jump_inside_a_position_is_cut() {
    let each = SETTLE_S + MEASURE_S;
    let duration = each * 6.0 + 1.0;
    let period = timegrapher_core::timing::period_s(0.125, 3.0);
    let log = BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: duration,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..)
            .map(|index| {
                let t = index as f64 * period;
                timegrapher_core::beats::Beat {
                    index,
                    time: t + if t >= 50.0 { 0.04 } else { 0.0 },
                    quality: 1.0,
                }
            })
            .take_while(|b| b.time < duration)
            .collect(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: vec![50.0],
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let mut t = Test::new();
    t.tick(0.0);
    for i in 1..=6 {
        t.tick(each * i as f64);
        t.advance(each * i as f64);
    }
    t.finish(&log, None, &[]);
    let m = &t.readings.as_ref().unwrap()[0].measurement;
    let rate = m.rate_s_per_day.unwrap();
    assert!((rate - 3.0).abs() < 0.5, "rate {rate}");
}

/// Six positions with their own rates, each held for one settle and
/// one measurement: the test reads each position's rate and the
/// largest difference between them.
#[test]
#[expect(
    clippy::cognitive_complexity,
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn six_positions_read_their_own_rates() {
    let each = SETTLE_S + MEASURE_S;
    let rates = [2.0, 4.0, -3.0, -1.0, 0.0, 6.0];
    let cfg = SynthConfig {
        duration_s: each * 6.0 + 1.0,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |t| rates[((t / each) as usize).min(5)]);
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let log = crate::steady::log_of(&live).expect("beat rate");
    let mut t = Test::new();
    t.tick(0.0);
    for i in 1..=6 {
        assert_eq!(t.tick(each * i as f64), Phase::Turn);
        // Each position is read as soon as it is measured.
        assert!(t.needs_reading());
        t.read_new(&log, None, &[], live.settled_s());
        assert_eq!(t.readings_so_far().len(), i);
        t.advance(each * i as f64);
    }
    let so_far = t.readings_so_far().to_vec();
    // A take's own clock log is still its clock when too unsure to correct
    // by: read on it, as they come or at the end, the rates aren't corrected
    // (Vernon 426 on #4884).
    let on = |text: Option<&str>, ppm: Option<f64>| {
        timegrapher_core::take::clock(text, 48_000, 2, None, ppm, log.duration_s).unwrap()
    };
    let few = "unix_s,frames\n0,0\n10,480000\n20,960000\n30,1440000\n";
    let unsure = on(Some(few), None);
    assert!(unsure.as_ref().unwrap().withheld.is_some());
    for (clock, corrected) in [(on(None, Some(20.0)), true), (unsure, false), (None, false)] {
        let clock = clock.as_ref();
        let says = |t: &Test| {
            t.read_on_each()[1]
                .rates
                .iter()
                .all(|r| r.corrected == Some(corrected))
        };
        t.read_new(&log, clock, &[], live.settled_s());
        assert!(says(&t), "{clock:?}");
        t.read_corrected = !corrected;
        t.finish(&log, clock, &[]);
        assert!(says(&t), "{clock:?}");
        t.readings = None;
    }
    t.finish(&log, None, &[]);
    let rates_of = |v: &[Reading]| -> Vec<Option<f64>> {
        v.iter().map(|r| r.measurement.rate_s_per_day).collect()
    };
    assert_eq!(rates_of(t.readings.as_deref().unwrap()), rates_of(&so_far));
    let readings = t.readings.as_ref().unwrap();
    assert_eq!(readings.len(), 6);
    for (r, want) in readings.iter().zip(rates) {
        let got = r.measurement.rate_s_per_day.unwrap();
        assert!((got - want).abs() < 1.0, "{}: {got} for {want}", r.label);
    }
    // The table's figures are session's: its D and mean X, its names.
    let tbl = table(readings, Kind::Positions);
    let report = session::evaluate(readings);
    let d = tbl.largest_difference.unwrap();
    assert!((d - report.states[0].d_rate.unwrap()).abs() < 1e-9);
    assert!((tbl.mean_rate.unwrap() - report.states[0].x.unwrap()).abs() < 1e-9);
    let dvh = tbl.dvh_rate.unwrap();
    assert!((dvh - report.states[0].dvh_rate.unwrap()).abs() < 1e-9);
    let dvh_a = tbl.dvh_amplitude.unwrap();
    assert!((dvh_a - report.states[0].dvh_amplitude.unwrap()).abs() < 1e-9);
    assert!((d - 9.0).abs() < 1.5, "D {d}");
    assert_eq!(tbl.rows[4].0, "Crown Up (CU, 3H)");
    let spread: f64 = tbl.rows.iter().filter_map(|r| r.2).sum();
    assert!(spread.abs() < 1e-9, "differences from the mean sum to zero");

    // Kept as the full-wind test, then the same watch 24 hours on,
    // 2 s/d faster in every position but crown right, 8 s/d faster
    // there, and 20° lower.
    let about = About {
        watch: "Test Watch".into(),
        calibre: "ETA 2824-2".into(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let full = t.kept(&about).unwrap();
    assert_eq!(full.positions.len(), 6);
    assert_eq!(full.positions[5].position, "CR");
    // Saved and read back as it was, with how it was read.
    let full = FullWind::from_json(&full.to_json()).unwrap();
    assert_eq!(full.calibre, "ETA 2824-2");
    assert_eq!(
        (full.bph, full.lift_angle_deg, full.settle_s, full.measure_s),
        (Some(28800), Some(52.0), Some(SETTLE_S), Some(MEASURE_S))
    );
    assert!(FullWind::from_json("{}").is_err());
    // A file saved before those were kept still reads.
    let mut old: serde_json::Value = serde_json::from_str(&full.to_json()).unwrap();
    for k in ["bph", "lift_angle_deg", "settle_s", "measure_s"] {
        old.as_object_mut().unwrap().remove(k);
    }
    let old = FullWind::from_json(&old.to_string()).unwrap();
    assert_eq!((old.bph, old.settle_s), (None, None));
    // The text saved and copied names the watch and its calibre first.
    let csv = export_text(&t, &about, ',');
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], "Watch,Test Watch");
    assert_eq!(lines[1], "Calibre,ETA 2824-2");
    assert_eq!(lines[2], "Beat Rate (bph),28800");
    assert_eq!(lines[3], "Lift Angle (°),52");
    assert!(lines[4].starts_with("Test Began (UTC),20"));
    assert!(csv.contains("\nPosition,Rate (s/d),"));
    let later: Vec<Reading> = readings
        .iter()
        .map(|r| {
            let mut r = r.clone();
            let m = &mut r.measurement;
            let up = if r.position == session::Position::H12 {
                8.0
            } else {
                2.0
            };
            m.rate_s_per_day = m.rate_s_per_day.map(|x| x + up);
            m.amplitude_deg = m.amplitude_deg.map(|x| x - 20.0);
            r
        })
        .collect();
    let c = comparison(
        &full,
        24.0,
        &later,
        &read_on([readings, &later], [full.lift_angle_deg; 2]),
    )
    .unwrap();
    assert_eq!(c.rows.len(), 6);
    for (p, v) in &c.rows {
        let label = position_label(*p);
        let up = if label.starts_with("Crown Right") {
            8.0
        } else {
            2.0
        };
        assert!((v[2].unwrap() - up).abs() < 1e-9, "{label}: {v:?}");
        assert!((v[5].unwrap() + 20.0).abs() < 1e-9, "{label}: {v:?}");
    }
    assert!((c.im.unwrap() - 2.0).abs() < 1e-9, "crown right left out");
    assert!(
        (c.ie.unwrap() - 3.0).abs() < 1e-9,
        "the mean of the changes"
    );
    let full_figs = kept_figures(&full);
    let later_figs = text_report::figures(&later);
    let on = |lifts| read_on([readings, &later], lifts);
    let against = |on| text_report::Earlier {
        figures: &full_figs,
        hours: WindHours::measured(24.0),
        on,
        picked: &session::Position::ALL,
    };
    let later_six = (&later_figs[..], &session::Position::ALL[..]);
    let one_lift = on([full.lift_angle_deg; 2]);
    let csv = csv_report::comparison(
        against(one_lift.each_ref()),
        later_six,
        Default::default(),
        ',',
    )
    .unwrap();
    assert!(csv.starts_with("Position,Rate at Full Wind (s/d),Rate at 24.0 h (s/d)"));
    assert!(
        c.amplitude_note(WindHours::measured(24.0)).is_none(),
        "one lift"
    );
    // Read at another lift, the amplitudes can't be set against each
    // other: no change, the rest as before, and the lifts said (#1884).
    let full_lift = full.lift_angle_deg.unwrap();
    // The test's own pair, as its table and its position lines both
    // take it (#1923).
    let mut test = Test::after(full.clone());
    test.lift_deg = Some(full_lift + 3.0);
    let lifts = test.read_on_each().map(|on| on.lift_deg);
    assert_eq!(lifts, [Some(full_lift), Some(full_lift + 3.0)]);
    let two_lifts = on(lifts);
    let other = comparison(&full, 24.0, &later, &two_lifts).unwrap();
    let six = timegrapher_core::session::Position::ALL;
    let lines = crate::position_lanes::lines(
        (&later_figs, &six),
        &[],
        (Some(24.0), Some(((&full_figs, &six), &two_lifts))),
        [true; 3],
    );
    assert!(lines[0].key.is_some(), "rate compared");
    assert!(
        lines[1].lanes.iter().all(|l| l.full_wind.is_none()),
        "amplitude not"
    );
    assert!(other.rows.iter().all(|(_, v)| v[5].is_none()));
    for ((_, x), (_, y)) in c.rows.iter().zip(&other.rows) {
        assert_eq!(x[..5], y[..5]);
    }
    assert_eq!((other.im, other.ie), (c.im, c.ie));
    let note = other.amplitude_note(WindHours::measured(24.0)).unwrap();
    assert!(
        note.contains("24.0 h"),
        "named as the heads name it: {note}"
    );
    assert!(
        csv_report::comparison(
            against(two_lifts.each_ref()),
            later_six,
            Default::default(),
            ','
        )
        .unwrap()
        .contains(&format!("\"{note}\"")),
        "{note}"
    );
    // A 24 hour half keeps its own rows, the hours since full wind and
    // the results it was set against, and reads back to the same
    // comparison from the file alone.
    let mut half = Test::after(full.clone());
    let h = half.wind_h().unwrap();
    assert!(h > 0.0);
    half.readings = Some(later.clone());
    let kept = half.kept(&about).unwrap();
    assert_eq!(
        (kept.wind_h, kept.against.as_deref()),
        (Some(h), Some(&full))
    );
    let saved = FullWind::from_json(&kept.to_json()).unwrap();
    assert_eq!(saved, kept);
    let run = comparison(&full, h, &later, &on([full.lift_angle_deg; 2])).unwrap();
    let again = saved_comparison((&saved, &ONE_CARD)).unwrap();
    assert_eq!(
        (again.hours, again.im, again.ie),
        (run.hours, run.im, run.ie)
    );
    assert_eq!(again.rows.len(), 6);
    for ((a, x), (b, y)) in run.rows.iter().zip(&again.rows) {
        assert_eq!(a, b);
        for (x, y) in x.iter().zip(y) {
            assert!((x.unwrap() - y.unwrap()).abs() < 1e-9, "{a}: {x:?} {y:?}");
        }
    }
    // A full-wind test's results have nothing to compare, and its file
    // carries neither key.
    assert!(saved_comparison((&full, &ONE_CARD)).is_none());
    assert!(!full.to_json().contains("wind_h"));
    // Its text carries the comparison and the hours since full wind.
    let csv = export_text(&half, &about, ',');
    assert!(csv.contains("Hours After Full Wind,"));
    assert!(csv.contains("Rate at Full Wind (s/d)"));
}

#[test]
fn the_test_settles_measures_and_waits_for_each_turn() {
    let mut t = Test::new();
    assert_eq!(t.tick(100.0), Phase::Settling(SETTLE_S));
    assert_eq!(t.tick(100.0 + SETTLE_S + 10.0), Phase::Measuring(10.0));
    let end = 100.0 + SETTLE_S + MEASURE_S;
    assert_eq!(t.tick(end), Phase::Turn);
    assert_eq!(t.measured_count(), 1);
    assert_eq!(t.next_position(), Some(Position::DialDown));
    // Measured again: the first stretch is dropped and made afresh.
    t.redo(end);
    assert_eq!(t.measured_count(), 0);
    assert_eq!(t.tick(end + SETTLE_S + MEASURE_S), Phase::Turn);
    assert_eq!(t.measured_count(), 1);
    for (i, &p) in ORDER.iter().enumerate().skip(1) {
        let now = 1000.0 * i as f64;
        assert_eq!(t.advance(now), Some(p));
        assert_eq!(t.tick(now + SETTLE_S + MEASURE_S), Phase::Turn);
    }
    assert_eq!(t.measured_count(), 6);
    assert_eq!(t.next_position(), None);
}

/// A test with its own times settles and measures for them.
#[test]
fn the_times_in_each_position_can_be_set() {
    let mut t = Test::new().timed(45.0, 120.0);
    assert_eq!(t.tick(0.0), Phase::Settling(45.0));
    assert_eq!(t.tick(50.0), Phase::Measuring(5.0));
    assert_eq!(t.tick(165.0), Phase::Turn);
    assert_eq!(t.stretches(), [(Position::DialUp, 45.0, 165.0)]);
    assert_eq!(
        t.unused(170.0),
        [(0.0, 45.0, SETTLING), (165.0, 170.0, NOT_USED)]
    );
}

/// Paused part way through measuring: what was measured is left out,
/// the pause is Not Used, and Resume settles and measures afresh.
#[test]
fn a_pause_starts_the_position_again_on_resume() {
    let (sm, m) = (SETTLE_S, MEASURE_S);
    let mut t = Test::new();
    t.tick(0.0);
    t.pause(sm + 10.0);
    assert_eq!(t.tick(500.0), Phase::Paused);
    assert!(t.measured(500.0).is_empty());
    assert_eq!(
        t.unused(100.0),
        [
            (0.0, sm, SETTLING),
            (sm, sm + 10.0, NOT_USED),
            (sm + 10.0, 100.0, NOT_USED)
        ]
    );
    t.resume(100.0);
    assert_eq!(t.tick(100.0), Phase::Settling(sm));
    assert_eq!(t.tick(100.0 + sm + m), Phase::Turn);
    assert_eq!(
        t.stretches(),
        [(Position::DialUp, 100.0 + sm, 100.0 + sm + m)]
    );
    assert_eq!(t.unused(100.0 + sm + m)[2], (sm + 10.0, 100.0, NOT_USED));
}

/// The time the test leaves out: each settling, the wait for the next
/// turn, a measurement started again, and a test stopped part way.
#[test]
fn the_unused_time_is_named() {
    let (sm, m) = (SETTLE_S, MEASURE_S);
    let mut t = Test::new();
    t.tick(0.0);
    assert_eq!(t.unused(5.0), [(0.0, 5.0, SETTLING)]);
    assert_eq!(t.unused(sm + 1.0), [(0.0, sm, SETTLING)]);
    // Measured, then 30 s turning the watch before the next start.
    let end = sm + m;
    t.tick(end);
    assert_eq!(
        t.unused(end + 30.0),
        [(0.0, sm, SETTLING), (end, end + 30.0, NOT_USED)]
    );
    t.advance(end + 30.0);
    let s2 = end + 30.0;
    // Knocked 10 s into measuring: that try is left out whole.
    t.redo(s2 + sm + 10.0);
    let s3 = s2 + sm + 10.0;
    let u = t.unused(s3 + 1.0);
    assert_eq!(
        &u[2..],
        [
            (s2, s2 + sm, SETTLING),
            (s2 + sm, s3, NOT_USED),
            (s3, s3 + 1.0, SETTLING)
        ]
    );
    // Stopped while measuring: none of it was used.
    t.stop(s3 + sm + 5.0);
    let u = t.unused(s3 + 100.0);
    assert_eq!(u.last(), Some(&(s3 + sm, s3 + sm + 5.0, NOT_USED)));
    assert_eq!(t.stretches().len(), 1);
}

/// Stopped while waiting to turn the watch, the position just measured
/// keeps its measured stretch: only the wait since is unused.
#[test]
fn a_stop_while_turning_keeps_the_measured_position() {
    let (sm, m) = (SETTLE_S, MEASURE_S);
    let mut t = Test::new();
    t.tick(0.0);
    let end = sm + m;
    assert_eq!(t.tick(end + 1.0), Phase::Turn);
    t.stop(end + 30.0);
    let u = t.unused(end + 40.0);
    assert_eq!(u, [(0.0, sm, SETTLING), (end, end + 30.0, NOT_USED)]);
    assert_eq!(t.stretches(), [(Position::DialUp, sm, end)]);
}

/// A test begun ten minutes into the sound: the time before it is
/// named, and the first position is measured from its own settle, the
/// stretch under way included as far as it has got.
#[test]
fn the_time_before_the_test_and_the_measuring_are_marked() {
    let (sm, m) = (SETTLE_S, MEASURE_S);
    let mut t = Test::new();
    t.tick(600.0);
    assert_eq!(t.unused(601.0)[0], (0.0, 600.0, BEFORE_TEST));
    assert!(t.measured(610.0).is_empty());
    assert_eq!(
        t.measured(600.0 + sm + 5.0),
        [(600.0 + sm, 600.0 + sm + 5.0)]
    );
    // Started again: Before Test stays where the test began.
    t.redo(600.0 + sm + 10.0);
    assert_eq!(t.unused(700.0)[0], (0.0, 600.0, BEFORE_TEST));
    let s = 600.0 + sm + 10.0;
    t.tick(s + sm + m);
    assert_eq!(t.measured(s + sm + m + 30.0), [(s + sm, s + sm + m)]);
}

#[test]
fn unknown_saved_sources_stay_visible_but_do_not_enter_the_table_mean() {
    let t = table_of(
        &[
            (
                session::Position::CH,
                Some(2.0),
                Some(280.0),
                Some(0.4),
                None,
                FigureSes::NONE,
            ),
            (
                session::Position::CB,
                Some(4.0),
                Some(260.0),
                Some(0.8),
                None,
                FigureSes::NONE,
            ),
        ],
        Vec::new(),
        Kind::Positions,
    );
    assert_eq!(t.rows[0].4, Some(0.4));
    assert_eq!(t.rows[1].4, Some(0.8));
    assert_eq!(t.mean_beat_error, None);
    assert_eq!(t.beat_error_difference, None);
    assert_eq!(t.mean_rate, Some(3.0));
    assert_eq!(t.mean_amplitude, Some(270.0));
    assert_eq!(
        t.notes,
        ["No Beat Error average: these readings have no recorded beat-error source."]
    );
}

#[test]
fn saved_beat_error_rows_keep_values_without_guessing_old_sources() {
    let old = r#"{"position":"DU","rate_s_per_day":1.0,"amplitude_deg":270.0,"beat_error_ms":0.8}"#;
    let mut row: KeptRow = serde_json::from_str(old).unwrap();
    assert_eq!(row.beat_error_ms, Some(0.8));
    assert_eq!(row.beat_error_source, None);
    assert_eq!(
        serde_json::to_value(&row).unwrap()["beat_error_source"],
        serde_json::Value::Null
    );
    row.beat_error_source = Some(session::BeatErrorSource::Drop);
    let saved = serde_json::to_string(&row).unwrap();
    assert_eq!(serde_json::from_str::<KeptRow>(&saved).unwrap(), row);
}

/// The table's means and differences are `session`'s: a position read
/// twice counts once, its readings averaged, as core
/// `session::sourced_indices` takes it.
#[test]
fn the_table_summary_is_the_session_values() {
    use session::Position as P;
    let figures: Vec<SourcedFigures> = vec![
        (
            P::CH,
            Some(10.0),
            Some(280.0),
            Some(0.2),
            Some(session::BeatErrorSource::Unlock),
            FigureSes::NONE,
        ),
        (
            P::CH,
            Some(20.0),
            Some(290.0),
            Some(0.4),
            Some(session::BeatErrorSource::Unlock),
            FigureSes::NONE,
        ),
        (
            P::H3,
            Some(0.0),
            Some(250.0),
            Some(0.1),
            Some(session::BeatErrorSource::Unlock),
            FigureSes::NONE,
        ),
    ];
    let t = table_of(&figures, Vec::new(), Kind::Positions);
    let ix = session::sourced_indices(None, &figures);
    // Dial Up averages to 15 s/d before the mean and the difference.
    assert_eq!(t.mean_rate, Some(7.5));
    assert_eq!(t.largest_difference, Some(15.0));
    // Dial Up's 285° and 0.3 ms against Crown Up's 250° and 0.1 ms.
    assert_eq!(t.largest_amplitude, Some(35.0));
    assert!((t.beat_error_difference.unwrap() - 0.2).abs() < 1e-9);
    assert_eq!(t.largest_amplitude, ix.d_amplitude);
    assert_eq!(t.beat_error_difference, ix.d_beat_error);
    assert_eq!(t.mean_rate, ix.x);
    assert_eq!(t.mean_amplitude, ix.amplitude_mean);
    assert_eq!(t.mean_beat_error, ix.beat_error_mean);
    assert_eq!(t.dvh_rate, ix.dvh_rate);
    assert_eq!(t.dvh_amplitude, ix.dvh_amplitude);
    assert_eq!(t.rows.len(), 3);
    assert_eq!(t.rows[0].2, Some(2.5));
}

#[test]
fn position_sources_live_in_cell_hovers_with_one_summary() {
    use session::{BeatErrorSource as S, Position as P};
    let t = table_of(
        &[
            (
                P::CH,
                Some(1.0),
                Some(270.0),
                Some(0.2),
                Some(S::Unlock),
                FigureSes::NONE,
            ),
            (
                P::CB,
                Some(2.0),
                Some(280.0),
                Some(0.8),
                Some(S::Drop),
                FigureSes::NONE,
            ),
            (
                P::H3,
                Some(3.0),
                Some(290.0),
                Some(0.4),
                Some(S::Unlock),
                FigureSes::NONE,
            ),
        ],
        Vec::new(),
        Kind::Positions,
    );
    assert_eq!(t.notes.len(), 1);
    assert_eq!(t.beat_error_hovers[0], "Beat Error from the Unlock");
    assert_eq!(t.beat_error_hovers[1], "Beat Error from the Drop");
    // Dimmed as the Power Reserve table dims it (#1076).
    assert_eq!(t.beat_error_dimmed, vec![false, true, false]);
    // The one note names the row left out, as the table names it, and the
    // Average's hover is its source, as the cells' are (Hugh on #2154).
    assert_eq!(
        t.notes[0],
        "The Beat Error figures across positions use only the 2 positions read from the unlock; \
         Dial Down (DD), read from the drop, is left out."
    );
    assert_eq!(t.beat_error_mean_hover, "Beat Error from the Unlock");
    assert!((t.mean_beat_error.unwrap() - 0.3).abs() < 1e-12);
}

/// Norm 138's case on #2887, under the app's table: the largest beat
/// error leaves the drop row out, and the note drawn under it says the
/// Beat Error figures across positions do, not only the average.
#[test]
fn the_note_under_the_largest_beat_error_covers_it() {
    use session::{BeatErrorSource as S, Position as P};
    let f = |p, be, s| {
        (
            p,
            Some(4.0),
            Some(285.0),
            Some(be),
            Some(s),
            FigureSes::NONE,
        )
    };
    let t = table_of(
        &[
            f(P::CH, 0.20, S::Unlock),
            f(P::H6, 0.70, S::Unlock),
            f(P::H3, 0.50, S::Unlock),
            f(P::CB, 0.90, S::Drop),
        ],
        Vec::new(),
        Kind::Positions,
    );
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| table_notes(ui, &t));
    });
    let tops: Vec<(String, f32)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(x) => Some((x.galley.text().to_string(), x.pos.y)),
            _ => None,
        })
        .collect();
    let top = |s: &str| {
        tops.iter()
            .find(|(t, _)| t == s)
            .map(|(_, y)| *y)
            .unwrap_or_else(|| panic!("{s} in {tops:?}"))
    };
    let largest = top("Largest beat error: 0.70 ms in Crown Left (CL, 6H).");
    let note = top(
        "The Beat Error figures across positions use only the 3 positions read from the \
         unlock; Dial Down (DD), read from the drop, is left out.",
    );
    assert!(largest < note, "{tops:?}");
}

/// No note when every position is from one source, nor after the first
/// position (#2349); Dynamic Poise names a row as its table does.
#[test]
fn the_beat_error_note_shows_only_when_a_position_is_left_out() {
    use session::{BeatErrorSource as S, Position as P};
    let all = [
        (
            P::CH,
            Some(1.0),
            Some(270.0),
            Some(0.2),
            Some(S::Unlock),
            FigureSes::NONE,
        ),
        (
            P::H3,
            Some(3.0),
            Some(290.0),
            Some(0.4),
            Some(S::Unlock),
            FigureSes::NONE,
        ),
    ];
    assert!(table_of(&all, Vec::new(), Kind::Positions).notes.is_empty());
    let first = table_of(&all[..1], Vec::new(), Kind::Positions);
    assert!(first.notes.is_empty(), "{:?}", first.notes);
    assert_eq!(first.mean_beat_error, None);
    let poise = table_of(
        &[
            (
                P::H3,
                Some(1.0),
                Some(270.0),
                Some(0.2),
                Some(S::Unlock),
                FigureSes::NONE,
            ),
            (
                P::H9,
                Some(3.0),
                Some(290.0),
                Some(0.4),
                Some(S::Drop),
                FigureSes::NONE,
            ),
        ],
        Vec::new(),
        Kind::Poise,
    );
    assert_eq!(
        poise.notes,
        ["No Beat Error average: only Crown Up (3H) is read from the unlock."]
    );
    assert_eq!(poise.mean_beat_error, None);
}

/// The table's beat-error cells and key, as drawn: a beat error from
/// the drop in secondary ink, one from the unlock in text ink, and the
/// key above the table only when a row is dimmed (#1076).
#[test]
fn a_position_from_the_drop_is_drawn_grey_under_its_key() {
    use session::{BeatErrorSource as S, Position as P};
    let draw = |drop_source: S| {
        let t = table_of(
            &[
                (
                    P::CH,
                    Some(1.0),
                    Some(270.0),
                    Some(0.2),
                    Some(S::Unlock),
                    FigureSes::NONE,
                ),
                (
                    P::CB,
                    Some(2.0),
                    Some(280.0),
                    Some(0.8),
                    Some(drop_source),
                    FigureSes::NONE,
                ),
            ],
            Vec::new(),
            Kind::Positions,
        );
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut ink = (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT);
        let mut cells = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ink = (theme::pal(ui).text, theme::pal(ui).text_secondary);
                    table_grid(ui, ("positions", Kind::Positions), &t, None, None);
                });
            });
            cells = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => Some((
                        s.galley.text().to_string(),
                        s.galley.job.sections.first().map(|f| f.format.color),
                        s.pos.y,
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        (cells, ink)
    };
    let find = |cells: &[(String, Option<egui::Color32>, f32)], text: &str| {
        cells.iter().find(|c| c.0 == text).map(|c| (c.1, c.2))
    };
    let (cells, ink) = draw(S::Drop);
    assert_eq!(
        find(&cells, "0.80").map(|c| c.0),
        Some(Some(ink.1)),
        "{cells:?}"
    );
    assert_eq!(
        find(&cells, "0.20").map(|c| c.0),
        Some(Some(ink.0)),
        "{cells:?}"
    );
    let key = find(&cells, crate::reserve::DIM_KEY_TEXT).expect("key drawn");
    assert_eq!(key.0, Some(ink.1));
    let head = find(&cells, "Beat Error").expect("title drawn");
    assert!(key.1 < head.1, "{cells:?}");
    // Every row from the unlock: no grey cell, and no key.
    let (cells, ink) = draw(S::Unlock);
    assert_eq!(
        find(&cells, "0.80").map(|c| c.0),
        Some(Some(ink.0)),
        "{cells:?}"
    );
    assert!(
        find(&cells, crate::reserve::DIM_KEY_TEXT).is_none(),
        "{cells:?}"
    );
}

/// A table with no beat errors has none grey, so the line about them isn't
/// over it (#3773).
#[test]
fn a_table_with_no_beat_errors_has_none_grey() {
    use session::Position as P;
    let figures = [P::CH, P::CB].map(|p| (p, None, None, None, None, FigureSes::NONE));
    let t = table_of(&figures, Vec::new(), Kind::Positions);
    assert_eq!(t.beat_error_dimmed, [false; 2]);
}

/// The Dynamic Poise test's banner names each stop by the hour at the
/// top, says to turn the watch half way round, and its unused time is its
/// own.
#[test]
fn the_poise_banner_turns_the_watch_half_way_round_by_the_hour() {
    let mut t = Test::poise().timed(1.0, 2.0);
    assert_eq!(t.position(), Position::CrownDown);
    t.tick(0.0);
    assert_eq!(t.tick(3.5), Phase::Turn);
    let (title, detail, _) = phase_words(&t, Phase::Turn);
    // The code on the Restart button beside it, in the title (#2128).
    assert_eq!(title, "Done: Crown Down (9H, 1 of 8)");
    assert!(
        detail.starts_with(
            "Turn the watch half way round, to Crown Up (3H) at the top, then press Start 3H \
             Measurement."
        ),
        "{detail}"
    );
    assert!(t.unused(4.0).iter().any(|u| u.2 == NOT_USED_POISE));
    assert_eq!(t.advance(4.0), Some(Position::CrownUp));
    let phase = t.tick(4.5);
    let (title, _, _) = phase_words(&t, phase);
    assert_eq!(title, "Crown Up (3H, 2 of 8)");
    assert_eq!(Kind::Poise.code(Position::CrownLeft), "6H");
    assert_eq!(Kind::Positions.code(Position::CrownLeft), "CL");
}

/// All its stops measured, a Dynamic Poise test counts them (Hugh 171
/// on #3148).
#[test]
fn a_poise_test_counts_its_stops_when_all_are_measured() {
    let t = Test::poise();
    assert_eq!(turn_title(&t, 7), "All 8 positions measured");
}

/// Whether `s` holds an hour code's H: a digit beside an H, "1H30", "9H".
fn has_hour_h(s: &str) -> bool {
    s.as_bytes()
        .windows(2)
        .any(|w| (w[0].is_ascii_digit() && w[1] == b'H') || (w[0] == b'H' && w[1].is_ascii_digit()))
}

/// In Hour Down a Dynamic Poise test names its stops with no H, in its
/// titles, its turning words and its Start buttons; in Hour Up by its own
/// names, with no "at the top"; Crown as before (Hugh on #1994).
#[test]
fn a_poise_test_names_its_stops_as_chosen() {
    use crate::app::position::Names;
    let mut t = Test::poise().timed(1.0, 2.0);
    t.names = Names::HourDown;
    for i in 0..t.order().len() {
        let mut words = vec![t.step_name(i), t.step_code(i).to_string()];
        words.push(format!("Start {} Measurement", t.step_code(i)));
        for phase in [Phase::Settling(1.0), Phase::Measuring(1.0), Phase::Turn] {
            let (title, detail, _) = phase_words_at(&t, i, phase);
            words.extend([title, detail]);
        }
        for w in words {
            assert!(!has_hour_h(&w), "step {i}: {w}");
        }
    }
    // Before a half turn, then before a 45° one (#4359).
    let told = |t: &Test| [0, 1].map(|i| phase_words_at(t, i, Phase::Turn).1);
    assert_eq!(
        told(&t),
        [
            "Turn the watch half way round, to 9 Down, then press Start 9 Down Measurement. \
             Until then the strip marks it Not Used.",
            "Turn the watch 45°, to 7:30 Down, then press Start 7:30 Down Measurement. \
             Until then the strip marks it Not Used."
        ]
    );
    t.names = Names::HourUp;
    assert_eq!(
        told(&t),
        [
            "Turn the watch half way round, to 3 Up (3H), then press Start 3H Measurement. \
             Until then the strip marks it Not Used.",
            "Turn the watch 45°, to 1:30 Up (1H30), then press Start 1H30 Measurement. \
             Until then the strip marks it Not Used."
        ]
    );
    for names in [Names::Crown, Names::Pendant] {
        t.names = names;
        let [half, eighth] = told(&t);
        assert!(
            half.starts_with("Turn the watch half way round, to "),
            "{names:?} {half}"
        );
        assert!(
            half.ends_with(
                "(3H) at the top, then press Start 3H Measurement. Until then the strip marks it \
             Not Used."
            ),
            "{names:?} {half}"
        );
        assert_eq!(
            eighth,
            "Turn the watch 45°, to 1:30 Up (1H30) at the top, then press Start 1H30 \
             Measurement. Until then the strip marks it Not Used.",
            "{names:?}"
        );
    }
}

/// The pane with nothing yet, its Info open or shut: each piece of text.
fn drawn_empty(info: bool) -> Vec<String> {
    drawn_info(None, info)
}

/// [`drawn_empty`], over the results `saved` with an opened test's take.
fn drawn_info(saved: Option<&FullWind>, info: bool) -> Vec<String> {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut found = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 600.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let card = (
                    "Current Position",
                    info,
                    [true; 3],
                    false,
                    (List::Six, "Dial Up"),
                    None,
                );
                pane(
                    ui,
                    None,
                    None,
                    None,
                    saved.map(|s| (s, &ONE_CARD)),
                    None,
                    None,
                    20.0,
                    false,
                    None,
                    card,
                );
            });
        });
        found = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
    }
    found
}

/// The table's method notes are the Info panel's, drawn only with it
/// open; under the empty table, one line where the test starts (Hugh,
/// #1528).
#[test]
fn the_method_notes_are_in_info_and_the_empty_table_keeps_one_line() {
    let shut = drawn_empty(false);
    let open = drawn_empty(true);
    let lines = info_lines(20.0);
    assert!(
        lines[0].starts_with("Duration leaves out the first 20 s"),
        "{lines:?}"
    );
    for l in &lines {
        assert!(!shut.contains(l), "{l}: {shut:?}");
        assert!(open.contains(l), "{l}: {open:?}");
    }
    let start = "New Test leads you through the six positions.";
    assert!(shut.iter().any(|t| t == start), "{shut:?}");
    assert!(
        !shut.iter().any(|t| t.contains("It lets the watch settle")),
        "{shut:?}"
    );
}

/// The table of a test's saved results has no Duration, so Info has no
/// line on it, the take's sound read or not (#4369).
#[test]
fn info_has_no_duration_line_over_saved_results() {
    let (saved, _) = wound(0.0).unwrap();
    let drawn = drawn_info(Some(&saved), true);
    let lines = info_lines(20.0);
    assert!(drawn.iter().any(|t| t == "This Test"), "{drawn:?}");
    assert!(!drawn.contains(&lines[0]), "{drawn:?}");
    assert!(drawn.contains(&lines[1]), "{drawn:?}");
}

/// An opened 24 hour half's take shows the run again from its saved
/// results alone: its own table under the hours since full wind, and
/// the comparison with the full-wind results it was set against.
#[test]
fn an_opened_24_hour_half_shows_its_table_and_comparison() {
    let row = |position: &str, rate: f64, amp: f64| KeptRow {
        position: position.into(),
        rate_s_per_day: Some(rate),
        amplitude_deg: Some(amp),
        beat_error_ms: None,
        beat_error_source: None,
        ses: timegrapher_core::session::FigureSes::NONE,
        stand_notes: Vec::new(),
        masked: Vec::new(),
        correction: None,
        clock_corrected: Some(false),
    };
    let full = FullWind {
        format: RESULTS_FORMAT.into(),
        began_utc: "2026-11-12T08:00:00.000Z".into(),
        began_unix: 1_794_470_400.0,
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: Some(52.0),
        settle_s: None,
        measure_s: None,
        positions: vec![row("DU", 2.0, 300.0), row("CD", 6.0, 270.0)],
        wind_h: None,
        against: None,
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        stops: Vec::new(),
    };
    let later = FullWind {
        began_unix: full.began_unix + 24.5 * 3600.0,
        positions: vec![row("DU", 5.0, 260.0), row("CD", 12.0, 240.0)],
        wind_h: Some(24.5),
        against: Some(Box::new(full.clone())),
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        ..full.clone()
    };
    let c = saved_comparison((&later, &ONE_CARD)).unwrap();
    assert_eq!(c.rows.len(), 2);
    assert_eq!(c.rows[0].1[2], Some(3.0));
    assert_eq!(c.rows[1].1[5], Some(-30.0));
    let texts: Vec<String> = drawn_with(None, None, Some(&later), None)
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    for want in [
        "This Test, 24.5 h After Full Wind",
        "Full Wind Against 24.5 Hours",
        "Rate at 24.5 h",
    ] {
        assert!(texts.iter().any(|t| t == want), "{want} in {texts:?}");
    }
    assert!(!texts.iter().any(|t| t == "This Take"), "not read again");
}

/// Two saved halves' rates change as any two tests' do (Norm 268 on #4878),
/// by what their files keep: the pane and the text report say why there is no
/// change, the CSV has none, and results an older build kept, which don't say
/// whether their rates are corrected, have none.
#[test]
fn a_saved_half_says_why_its_rates_dont_change() {
    let readings = six_readings();
    let half = |corrected: [Option<bool>; 2]| {
        let mut test = Test::new();
        test.readings = Some(readings.clone());
        let about = About {
            bph: Some(28800),
            lift_angle_deg: 52.0,
            ..About::default()
        };
        let mut kept = corrected.map(|corrected| {
            let mut kept = test.kept(&about).unwrap();
            let rows = kept.positions.iter_mut();
            rows.for_each(|k| k.clock_corrected = corrected);
            kept
        });
        kept[1].wind_h = Some(24.0);
        let [full, later] = kept;
        FullWind {
            against: Some(Box::new(full)),
            ..later
        }
    };
    let no_cards = [None, None];
    let (yes, no) = (Some(true), Some(false));
    let one = "only one of the two tests.";
    let unknown = "it isn't known whether both rates are corrected";
    let card = "whether both tests were recorded on one sound card isn't known.";
    for (corrected, cards, why) in [
        ([yes, yes], &no_cards, None),
        ([no, no], &ONE_CARD, None),
        ([yes, no], &ONE_CARD, Some(one)),
        ([no, no], &no_cards, Some(card)),
        ([None, None], &ONE_CARD, Some(unknown)),
        ([None, yes], &ONE_CARD, Some(unknown)),
    ] {
        let s = half(corrected);
        let c = saved_comparison((&s, cards)).unwrap();
        assert_eq!(c.im.is_some(), why.is_none(), "{corrected:?}");
        assert!(c.rows.iter().all(|(_, v)| v[2].is_some() == why.is_none()));
        assert!(c.rows.iter().all(|(_, v)| v[5].is_some()));
        let text = saved_report_text((&s, cards), &About::default(), true, None);
        let csv = saved_export_text((&s, cards), &About::default(), ',');
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(
            text.matches("No rate change is given").count(),
            usize::from(why.is_some())
        );
        assert!(why.is_none_or(|w| text.contains(w)), "{text}");
        assert!(!csv.contains("No rate change"), "{csv}");
        assert_eq!(csv.contains("(Ie), s/d\",\n"), why.is_some(), "{csv}");
        // Drawn on one card.
        if cards[0].is_some() {
            let drawn = drawn_with(None, None, Some(&s), None);
            let said = drawn.iter().any(|t| t.0.contains("No rate change"));
            assert_eq!(said, why.is_some(), "{corrected:?}");
        }
    }
}

/// A saved half set to another beat rate than its full-wind test has no
/// change from it, of any kind, and says why (Norm 268 on #4878).
#[test]
fn a_saved_half_at_another_beat_rate_has_no_change() {
    let mut test = Test::new();
    test.readings = Some(six_readings());
    let kept = |bph| {
        let mut kept = test.kept(&About::default()).unwrap();
        kept.bph = Some(bph);
        let rows = kept.positions.iter_mut();
        rows.for_each(|k| k.clock_corrected = Some(true));
        kept
    };
    for (bph, changes) in [(28_800, true), (21_600, false)] {
        let s = FullWind {
            wind_h: Some(24.0),
            against: Some(Box::new(kept(28_800))),
            ..kept(bph)
        };
        let c = saved_comparison((&s, &ONE_CARD)).unwrap();
        for of in [2, 5] {
            assert!(c.rows.iter().all(|(_, v)| v[of].is_some() == changes));
        }
        let text = saved_report_text((&s, &ONE_CARD), &About::default(), true, None);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(text.contains("read at different beat rates"), !changes);
    }
}

/// A test listening goes by the clock its figures were read on, and by the
/// input it listens to (#4878): uncorrected, its rates compare with a full-wind
/// test's that aren't either, on that input; corrected, with one that is.
#[test]
fn a_listening_halfs_rates_compare_by_the_clock_it_is_read_on() {
    let readings = six_readings();
    let mut t = Test::new();
    t.readings = Some(readings.clone());
    let mut full = t.kept(&About::default()).unwrap();
    let why = |full: &FullWind, corrected: bool, cards: &Cards| {
        let mut half = Test::after(full.clone());
        half.cards = cards.clone();
        half.read_corrected = corrected;
        half.readings = Some(readings.clone());
        let c = comparison(full, 24.0, &readings, &half.read_on_each()).unwrap();
        (c.why.iter().map(|w| w.0))
            .filter(|w| !matches!(w, session::NoChange::Lifts(_)))
            .collect::<Vec<_>>()
    };
    use session::NoChange::{CardNotKnown, OneCorrected};
    let set = |full: &mut FullWind, corrected: bool| {
        let rows = full.positions.iter_mut();
        rows.for_each(|k| k.clock_corrected = Some(corrected));
    };
    set(&mut full, false);
    assert_eq!(why(&full, false, &ONE_CARD), []);
    assert_eq!(why(&full, false, &[Some(CARD), None]), [CardNotKnown]);
    assert_eq!(why(&full, true, &ONE_CARD), [OneCorrected]);
    set(&mut full, true);
    assert_eq!(why(&full, true, &[None, None]), []);
    assert_eq!(why(&full, false, &ONE_CARD), [OneCorrected]);
}

/// The pane's charts, as it runs and opened again, draw the full-wind rate
/// beside this test's only where the table under them gives a change (Norm
/// 268 on #4890), by the clock and the sound card each test was read on.
#[test]
fn a_halfs_charts_draw_the_full_wind_rates_its_table_compares() {
    let about = About {
        lift_angle_deg: 52.0,
        ..About::default()
    };
    let mut first = Test::new();
    first.readings = Some(six_readings());
    let mut full = first.kept(&about).unwrap();
    for (i, k) in full.positions.iter_mut().enumerate() {
        k.clock_corrected = Some(i == 0);
    }
    let n = six_readings().len();
    for (cards, want) in [(ONE_CARD.clone(), n - 1), ([Some(CARD), None], 0)] {
        let mut half = Test::after(full.clone());
        half.lift_deg = Some(52.0);
        half.cards = cards.clone();
        half.readings = Some(six_readings());
        let mut saved = half.kept(&about).unwrap();
        for k in &mut saved.positions {
            k.clock_corrected = Some(false);
        }
        let running = Body {
            test: Some(&half),
            phase: Some(Phase::Finished),
            earlier: None,
            saved: None,
            cards: None,
            free: None,
            marks: None,
            live: None,
            watch: true,
            note: None,
            card: "",
            ready: false,
            list: List::Six,
            first: "",
            temperature: None,
        };
        let opened = Body {
            test: None,
            phase: None,
            saved: Some(&saved),
            cards: Some(&cards),
            ..running
        };
        let table = comparison(&full, 24.0, half.readings_so_far(), &half.read_on_each());
        let tables = [table, saved_comparison((&saved, &cards))];
        for (body, table) in [running, opened].iter().zip(tables) {
            let given: Vec<_> = (table.unwrap().rows.iter())
                .filter(|(_, v)| v[2].is_some())
                .map(|(p, _)| p.common())
                .collect();
            assert_eq!(given.len(), want);
            let [rate, amplitude, _] = &body.lines([true; 3])[..] else {
                panic!("three charts");
            };
            let drawn = |line: &timegrapher_core::position_line::PositionLine| {
                let of = line.lanes.iter().filter(|l| l.full_wind.is_some());
                of.map(|l| l.position).collect::<Vec<_>>()
            };
            let mut rates = drawn(rate);
            rates.sort_by_key(|p| given.iter().position(|g| g == p));
            assert_eq!(rates, given);
            assert_eq!(drawn(amplitude).len(), n, "the amplitudes compare");
        }
    }
}

/// Over an opened 24 hour half, whose tables have rows, the pane shows
/// no line for an empty table (Hugh, #1552).
#[test]
fn an_opened_24_hour_half_shows_no_empty_table_line() {
    let row = |position: &str| KeptRow {
        position: position.into(),
        rate_s_per_day: Some(2.0),
        amplitude_deg: Some(280.0),
        beat_error_ms: None,
        beat_error_source: None,
        ses: timegrapher_core::session::FigureSes::NONE,
        stand_notes: Vec::new(),
        masked: Vec::new(),
        correction: None,
        clock_corrected: None,
    };
    let full = FullWind {
        format: RESULTS_FORMAT.into(),
        began_utc: "2026-11-12T08:00:00.000Z".into(),
        began_unix: 1_794_470_400.0,
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: Some(52.0),
        settle_s: None,
        measure_s: None,
        positions: vec![row("DU")],
        wind_h: None,
        against: None,
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        stops: Vec::new(),
    };
    let later = FullWind {
        wind_h: Some(24.5),
        against: Some(Box::new(full.clone())),
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        ..full
    };
    let texts: Vec<String> = drawn_with(None, None, Some(&later), None)
        .into_iter()
        .map(|(t, _)| t)
        .collect();
    let start = "New Test leads you through the six positions.";
    assert!(
        texts.iter().any(|t| t.starts_with("This Test")),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|t| t == start), "{texts:?}");
}

/// A test like `t` ended whole, every stop read with a rate or none and
/// an amplitude or none.
pub(crate) fn whole(t: Test, rate: Option<f64>, amplitude: Option<f64>) -> Test {
    let mut t = unread(t);
    let mut m = six_readings().remove(0).measurement;
    m.rate_s_per_day = rate;
    m.amplitude_deg = amplitude;
    let n = t.order().len();
    assert!(t.finish_saved(vec![(2.0, 28_800, m); n]));
    t
}

/// A kept rate says whether it was corrected for the card's clock, once it
/// is the saved take's: the listening's doesn't say (for #4878).
#[test]
fn only_the_saved_takes_rates_say_whether_their_clock_was_corrected() {
    let mut t = whole(Test::new(), Some(4.0), None);
    let said = |t: &Test| t.kept(&About::default()).unwrap().positions[0].clock_corrected;
    assert_eq!(said(&t), Some(false));
    t.readings.as_mut().unwrap()[0].measurement.clock_applied =
        Some(timegrapher_core::take::ClockApplied {
            from: timegrapher_core::take::ClockFrom::Log,
            ppm: 50.0,
            sd: None,
        });
    assert_eq!(said(&t), Some(true));
    t.saved_read = SavedRead::Pending;
    assert_eq!(said(&t), None);
}

/// A position the saved take has no reading of keeps a row with no
/// figures, at the beat rate the others were read at and the one set now;
/// one with any figure heard while listening is never kept as the saved
/// take's, and the note says why in core's words, not that the take lists
/// other stretches, which one with fewer does (#4209).
#[test]
fn a_position_with_no_saved_reading_keeps_no_listened_figure() {
    let mut read: Vec<SavedEntry> = (six_readings().into_iter())
        .map(|r| Ok((30.0, 21_600, r.measurement)))
        .collect();
    let short = "5 s measured after settling, 10 s needed";
    read[0] = Err(short.into());
    let blank = || {
        let mut t = whole(Test::new(), None, None);
        let m = &mut t.readings.as_mut().unwrap()[0].measurement;
        (m.beat_error_ms, m.beat_error_unlock_ms) = (None, None);
        t
    };
    type Figure = fn(&mut Measurement);
    let figures: [Figure; 4] = [
        |m| m.rate_s_per_day = Some(4.0),
        |m| m.amplitude_deg = Some(280.0),
        |m| m.beat_error_ms = Some(0.2),
        |m| m.beat_error_unlock_ms = Some(0.2),
    ];
    for (i, figure) in figures.into_iter().enumerate() {
        let mut heard = blank();
        figure(&mut heard.readings.as_mut().unwrap()[0].measurement);
        let was = format!("{:?}", heard.readings);
        assert_eq!(heard.take_saved(read.clone()), Err(short.into()), "{i}");
        assert_eq!(format!("{:?}", heard.readings), was, "{i}: unchanged");
    }
    let mut unread = blank();
    let fewer = unread.take_saved(read[..5].to_vec()).unwrap_err();
    assert!(fewer.contains("other stretches"), "{fewer}");
    unread.bph_set = Some(21_600);
    assert_ne!(unread.readings_so_far()[0].bph_set, unread.bph_set);
    assert_eq!(unread.take_saved(read), Ok(()));
    let rows = unread.readings_so_far();
    assert_eq!((rows[0].bph_set, rows[0].bph), (Some(21_600), 21_600));
    assert!(!has_figure(&rows[0].measurement));
    let rates = rows[1..].iter().map(|r| r.measurement.rate_s_per_day);
    assert!(rates.clone().all(|r| r.is_some()), "{rows:?}");
}

/// Once a test's saved take is read, a position it left out says why in
/// core's words for that, once, under the table and in what is copied and
/// saved, as it does opened again (#4323).
#[test]
fn a_position_left_out_says_why_as_it_does_opened_again() {
    let mut read: Vec<SavedEntry> = (six_readings().into_iter())
        .map(|r| Ok((30.0, 21_600, r.measurement)))
        .collect();
    read[1] = Err("5 s measured after settling, 10 s needed".into());
    let mut t = whole(Test::new(), None, None);
    let m = &mut t.readings.as_mut().unwrap()[1].measurement;
    m.rate_s_per_day = None;
    m.amplitude_deg = None;
    (m.beat_error_ms, m.beat_error_unlock_ms) = (None, None);
    m.awaiting = true;
    m.caveats = vec![Caveat::ShortSpan { span_s: 5.0 }];
    let waiting = timegrapher_core::measure::waiting_text();
    let line = "Dial Down (DD): 5 s measured after settling, 10 s needed";
    let written = |t: &Test| {
        let about = About::default();
        let text = report_text(t, &about, true, None).unwrap();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let shown = test_rows(t).notes.join("\n");
        [export_text(t, &about, ','), text, shown]
    };
    for file in written(&t) {
        assert!(file.contains(&waiting) && !file.contains(line), "{file}");
    }
    assert_eq!(t.take_saved(read), Ok(()));
    for file in written(&t) {
        assert_eq!(file.matches(line).count(), 1, "{file}");
        assert!(!file.contains(&waiting), "{file}");
    }
}

/// A test like `t` ended whole, with no beat to read its stops by.
pub(super) fn unread(t: Test) -> Test {
    let mut t = t.timed(1.0, 2.0);
    for i in 0..t.order().len() {
        t.tick(4.0 * i as f64);
        assert_eq!(t.tick(4.0 * i as f64 + 3.5), Phase::Turn);
        t.advance(4.0 * i as f64 + 4.0);
    }
    t.end_unread();
    t
}

/// A test ended whole heard nothing only with neither a rate nor an
/// amplitude in any position (#3870). With no reading at all it says so
/// over its table, in its own kind's words; readings each say why they
/// have no figure.
#[test]
fn a_test_heard_nothing_only_with_no_rate_and_no_amplitude() {
    assert!(whole(Test::new(), None, None).heard_nothing());
    assert!(!whole(Test::new(), Some(3.0), None).heard_nothing());
    assert!(!whole(Test::new(), None, Some(280.0)).heard_nothing());
    assert_eq!(whole(Test::new(), None, None).saved_read_note(), None);
    let on = Test::complication(Position::DialUp);
    for (t, line) in [
        (Test::new(), "No regular beat was heard in any position."),
        (Test::poise(), "No regular beat was heard in any position."),
        (on, "No regular beat was heard."),
    ] {
        assert_eq!(unread(t).saved_read_note().as_deref(), Some(line));
    }
}

/// Six positions, 10 s each, read from one synthetic watch.
pub(super) fn six_readings() -> Vec<Reading> {
    let cfg = SynthConfig {
        duration_s: 61.0,
        rate_s_per_day: 3.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let log = crate::steady::log_of(&live).expect("beat rate");
    ORDER
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let from = 10.0 * i as f64;
            Reading {
                label: p.code().into(),
                position: p.core(),
                wind_h: None,
                date: None,
                notes: None,
                duration_s: 10.0,
                bph: 28800,
                bph_set: Some(28800),
                bph_set_from: None,
                run: None,
                complication: None,
                measurement: session::measure(&log, None, from, from + 10.0),
                cycles: Vec::new(),
                shape: None,
                reference: None,
                temperature: None,
            }
        })
        .collect()
}

/// Save as Text… writes core's report of the test (#1508): the watch
/// and how it was read, its Date from the take's name, the table as
/// core writes it, and in the 24 hour half the full-wind test beside
/// it. The lift angle is left out only when it is the default and the
/// calibre's name gives it (Hugh on #1705).
#[test]
fn the_text_report_is_cores() {
    let about = About {
        watch: "Test Watch".into(),
        calibre: "ETA 2824-2".into(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let readings = six_readings();
    let mut t = Test::new();
    t.readings = Some(readings.clone());
    let text = report_text(&t, &about, true, Some("2026-11-13 19.17")).unwrap();
    let header = text_report::Header {
        watch: Some("Test Watch".into()),
        date: Some("2026-11-13 19:17".into()),
        calibre: Some("ETA 2824-2".into()),
        bph: Some(28800),
        lift_angle_deg: Some(52.0),
        settle_s: Some(t.settle_s),
        measure_s: Some(t.measure_s),
        names: Default::default(),
        unread: Vec::new(),
    };
    assert_eq!(text, text_report::positions(&header, &readings, None));
    assert!(text.contains("Date        2026-11-13 19:17\n"), "{text}");
    let named = About {
        calibre: "Test 2824 (52°)".into(),
        ..about.clone()
    };
    let unset = report_text(&t, &named, false, None).unwrap();
    assert!(
        !unset.contains("Lift Angle") && !unset.contains("Date"),
        "{unset}"
    );
    // A calibre whose name doesn't give the lift: the lift is in the
    // heading, as it is in the CSV.
    let unnamed = report_text(&t, &about, false, None).unwrap();
    assert!(unnamed.contains("Lift Angle  52°\n"), "{unnamed}");
    // The 24 hour half carries the full-wind test beside it.
    let mut half = Test::after(t.kept(&about).unwrap());
    half.readings = Some(readings);
    let text = report_text(&half, &about, true, None).unwrap();
    assert!(text.contains("Against the Full-Wind Test"), "{text}");
}

/// A test's results name the build that read them, and a half set against
/// another build's says the two versions can differ (#4859).
#[test]
fn a_half_set_against_another_builds_results_says_so() {
    let mut t = Test::new();
    t.readings = Some(six_readings());
    let full = t.kept(&About::default()).unwrap();
    assert!(full.engine.is_some());
    assert_eq!(full.engine, engine(), "as its file says");
    for (by, said) in [(engine(), false), (None, true)] {
        let mut half = Test::after(FullWind {
            engine: by,
            ..full.clone()
        });
        half.readings = Some(six_readings());
        let texts = drawn(&half, Phase::Finished, None);
        assert!(texts
            .iter()
            .any(|(t, _)| t.starts_with("Full Wind Against")));
        let drawn = texts.iter().any(|(t, _)| t == session::TWO_VERSIONS);
        assert_eq!(drawn, said);
    }
}

/// An opened 24 hour half's saved results are saved and copied as the
/// pane shows them (#1706): the CSV holds the pane's table and the
/// full-wind test against it, as the test's own export did, and the text
/// report is the test's own down to its notes, which a saved test can't
/// give the sound's conditions for. The watch and how it was read come
/// from the results, not the pane.
#[test]
fn an_opened_24_hour_halfs_results_are_saved_as_the_pane_shows_them() {
    let about = About {
        watch: "Test Watch".into(),
        calibre: "ETA 2824-2".into(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let readings = six_readings();
    let mut t = Test::new();
    t.readings = Some(readings.clone());
    let mut half = Test::after(t.kept(&about).unwrap());
    half.readings = Some(readings);
    half.cards = ONE_CARD.clone();
    // Read at the lift in use, as the app's every read sets it (#1884).
    half.lift_deg = Some(about.lift_angle_deg);
    let s = half.kept(&about).unwrap();
    assert!(s.against.is_some() && s.wind_h.is_some(), "{s:?}");
    let pane = About::default();
    let csv = saved_export_text((&s, &ONE_CARD), &pane, ',');
    // The heading as the test's own export gave it, then the pane's table
    // and the comparison under it.
    let live = export_text(&half, &about, ',');
    let heading = |t: &str| t.split("\n\n").next().unwrap_or_default().to_string();
    assert_eq!(heading(&csv), heading(&live));
    assert!(csv.contains("Settling (s),20\n"), "{csv}");
    // The table of the saved rows, then the full-wind test as the saved
    // results give it, as core writes them.
    let full = kept_figures(s.against.as_deref().unwrap());
    let rows = kept_figures(&s);
    let on = saved_on((&s, &ONE_CARD));
    let e = text_report::Earlier {
        figures: &full,
        hours: WindHours::measured(s.wind_h.unwrap()),
        on: on.each_ref(),
        picked: &session::Position::ALL,
    };
    assert_eq!(
        csv,
        csv_report::positions(
            &csv_report::Head {
                watch: about.watch.clone(),
                calibre: about.calibre.clone(),
                bph: about.bph,
                lift_angle_deg: Some(about.lift_angle_deg),
                began_utc: Some(s.began_utc.clone()),
                full_wind: Some((full_began(&s), s.wind_h.unwrap())),
                settle_s: s.settle_s,
                measure_s: s.measure_s,
                names: about.names,
                unread: Vec::new(),
                temperature: Default::default(),
            },
            &rows,
            &[],
            Some(e),
            &csv_report::order_of(&rows),
            ','
        )
    );
    assert!(
        saved_comparison((&s, &ONE_CARD)).is_some(),
        "the full-wind test against it"
    );
    assert!(
        csv.ends_with(&format!(
            "\n\n{}",
            csv_report::comparison(e, (&rows, &session::Position::ALL), Default::default(), ',')
                .unwrap()
        )),
        "{csv}"
    );
    let take = Some("2026-11-13 19.17");
    let text = saved_report_text((&s, &ONE_CARD), &pane, true, take);
    let live = report_text(&half, &about, true, take).unwrap();
    let before_notes = |t: &str| t.split("\nNotes\n").next().unwrap_or_default().to_string();
    assert_eq!(before_notes(&text), before_notes(&live));
    // The hours to a tenth, as the pane and the CSV give them.
    let h = format!("{:.1} h", s.wind_h.unwrap());
    let against = format!("Against the Full-Wind Test, {h} after winding\n");
    assert!(text.contains(&against), "{text}");
    assert!(csv.contains(&format!("Rate at {h} (s/d)")), "{csv}");
    assert!(text.contains("Watch       Test Watch\n"), "{text}");
}

/// A saved test keeps each reading's ±s, so opened again it writes the
/// ±s it was shown with (Norm 157 on #2995): the saved rows carry the
/// readings' own (`FigureSes::of`), under the JSON's names, and survive a
/// save and a read; the report of the opened half gives the live one's
/// "± " cells. A save from before has none, and reads with no ±.
#[test]
fn a_saved_half_keeps_its_readings_pms() {
    let about = About {
        watch: "Test Watch".into(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        ..About::default()
    };
    let readings = six_readings();
    let mut t = Test::new();
    t.readings = Some(readings.clone());
    let s = t.kept(&about).unwrap();
    for (k, r) in s.positions.iter().zip(&readings) {
        assert_eq!(k.ses, FigureSes::of(&r.measurement), "{}", k.position);
    }
    assert!(
        s.positions.iter().any(|k| k.ses.amplitude.is_some()),
        "the readings have a ± to keep: {:?}",
        s.positions
    );
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("\"amplitude_se_deg\":"), "{json}");
    let back: FullWind = serde_json::from_str(&json).unwrap();
    assert_eq!(back.positions, s.positions);
    let text = saved_report_text((&back, &ONE_CARD), &About::default(), true, None);
    let live = report_text(&t, &about, true, None).unwrap();
    // The table: the block under the heading that opens with its header.
    let table = |t: &str| {
        t.split("\n\n")
            .find(|b| b.starts_with("Position "))
            .unwrap_or_default()
            .to_string()
    };
    assert!(table(&text).contains(" ± "), "{text}");
    assert_eq!(table(&text), table(&live));
    let old = r#"{"position":"DU","rate_s_per_day":1.0,"amplitude_deg":270.0,"beat_error_ms":0.8,"beat_error_source":"unlock"}"#;
    let row: KeptRow = serde_json::from_str(old).unwrap();
    assert_eq!(row.ses, FigureSes::NONE);
}

/// When the full-wind test a saved 24 hour half was set against began.
fn full_began(s: &FullWind) -> String {
    s.against.as_deref().unwrap().began_utc.clone()
}

/// Save as Text… on the Dynamic Poise pane writes core's poise report
/// (#1509): the table in the pane's order and the fit in full, never the
/// Positions Test's report of the same readings.
#[test]
fn the_poise_text_report_is_cores() {
    let about = About {
        watch: "Test Watch".into(),
        calibre: "ETA 2824-2".into(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let readings = six_readings();
    let mut t = Test::poise();
    t.readings = Some(readings.clone());
    let text = report_text(&t, &about, true, Some("2026-11-13 19.17")).unwrap();
    let header = text_report::Header {
        watch: Some("Test Watch".into()),
        date: Some("2026-11-13 19:17".into()),
        calibre: Some("ETA 2824-2".into()),
        bph: Some(28800),
        lift_angle_deg: Some(52.0),
        settle_s: Some(t.settle_s),
        measure_s: Some(t.measure_s),
        names: Default::default(),
        unread: Vec::new(),
    };
    assert_eq!(text, text_report::poise(&header, &readings));
    assert_ne!(text, text_report::positions(&header, &readings, None));
}

/// Eight stops read in the order a Dynamic Poise test runs them list round
/// the dial in the pane's table, the text report and the CSV (#4359), each
/// figure on its own stop's row, as the same stops read round the dial do.
#[test]
fn a_poise_tests_rows_go_round_the_dial_whatever_order_it_ran() {
    let from = &six_readings()[0];
    let read = |order: &[Position]| -> Vec<Reading> {
        let of = |p: &Position| {
            let mut r = from.clone();
            (r.position, r.label) = (p.core(), p.code().into());
            r.measurement.rate_s_per_day = p.core().top_deg();
            r
        };
        order.iter().map(of).collect()
    };
    let about = About::default();
    let shown = |readings: Vec<Reading>| {
        let mut t = Test::poise();
        t.readings = Some(readings);
        let rows = test_rows(&t);
        let slots = table_slots_over(&rows.rows, Kind::Poise, &rows.order);
        let slots: Vec<(Option<f64>, Option<Position>)> = slots
            .into_iter()
            .map(|(i, p)| (i.and_then(|i| rows.rows[i].1), p))
            .collect();
        let text = report_text(&t, &about, true, None).unwrap();
        let csv = export_text(&t, &about, ',');
        // Each test begins as it is made here, a moment apart.
        let csv: String = csv
            .split_inclusive('\n')
            .filter(|l| !l.starts_with("Test Began"))
            .collect();
        (slots, text, csv)
    };
    let run = shown(read(&POISE_ORDER));
    assert_ne!(&POISE_ORDER[..], Kind::Poise.rows());
    let rates = run.0.iter().map(|(rate, p)| (*rate, p.unwrap().core()));
    let round = session::Position::UPRIGHT.map(|p| (p.top_deg(), p));
    assert_eq!(rates.collect::<Vec<_>>(), round);
    for text in [&run.1, &run.2] {
        let at = |p: &Position| {
            let label = Kind::Poise.row_label(p.core());
            text.find(&label)
                .unwrap_or_else(|| panic!("{label}: {text}"))
        };
        let at: Vec<usize> = Kind::Poise.rows().iter().map(at).collect();
        assert!(at.is_sorted(), "{at:?} {text}");
    }
    // The notes below the table each name their stop, and stay in the order
    // it ran; nothing else tells the two apart.
    let round = shown(read(Kind::Poise.rows()));
    assert_eq!(run.0, round.0);
    let is_note = |l: &&str| l.ends_with("9.6 s of beats");
    for (run, round) in [(&run.1, &round.1), (&run.2, &round.2)] {
        let (mut notes, rest): (Vec<_>, Vec<_>) = run.lines().partition(is_note);
        let (mut of_round, rest_of_round): (Vec<_>, Vec<_>) = round.lines().partition(is_note);
        assert_eq!(rest, rest_of_round);
        notes.sort_unstable();
        of_round.sort_unstable();
        assert_eq!((notes.len(), notes), (8, of_round));
    }
}

/// A saved Dynamic Poise test opened again has no test on the Bench:
/// Save as Text… writes core's poise report of the stops the pane shows,
/// with no Settle or Each Position, as `timegrapher session` does (#1509).
#[test]
fn a_reopened_poise_take_reports_as_the_cli_does() {
    let about = About {
        watch: "Test Watch".into(),
        calibre: "ETA 2824-2".into(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let readings = six_readings();
    let text = kept_report_text(
        &readings,
        Kind::Poise,
        &about,
        true,
        Some("2026-11-13 19.17"),
    )
    .unwrap();
    let header = text_report::Header {
        watch: Some("Test Watch".into()),
        date: Some("2026-11-13 19:17".into()),
        calibre: Some("ETA 2824-2".into()),
        bph: Some(28800),
        lift_angle_deg: Some(52.0),
        settle_s: None,
        measure_s: None,
        names: Default::default(),
        unread: Vec::new(),
    };
    assert_eq!(text, text_report::poise(&header, &readings));
}

/// A Dynamic Poise table of a Quick Listen read in some stops, out of the
/// stand's order: each stop is listed once, in its fixed stand slot, read
/// or unread, never in the order read (#1855; Peter's 41 mm Datejust,
/// 2026-11-18: CD, CL, CU, 1H30 and CR read, then 1H30 and CR listed
/// again unread and 7H30 and 4H30 lost; Hugh and Trevor on #1964).
#[test]
fn a_table_of_some_stops_lists_each_stop_once() {
    // Read out of the stand's order.
    let read = [
        Position::CrownRight,
        Position::CrownDown,
        Position::Up1h30,
        Position::CrownLeft,
        Position::CrownUp,
    ];
    let rows: Vec<Row> = read
        .iter()
        .map(|p| {
            (
                Kind::Poise.row_label(p.core()),
                Some(1.0),
                None,
                Some(200.0),
                None,
            )
        })
        .collect();
    let slots = table_slots(&rows, Kind::Poise);
    let shown: Vec<(Option<usize>, Position)> = slots
        .iter()
        .map(|&(i, p)| (i, p.expect("a stop")))
        .collect();
    assert_eq!(
        shown,
        [
            (Some(1), Position::CrownDown),
            (None, Position::Up7h30),
            (Some(3), Position::CrownLeft),
            (None, Position::Up4h30),
            (Some(4), Position::CrownUp),
            (Some(2), Position::Up1h30),
            (Some(0), Position::CrownRight),
            (None, Position::Up10h30),
        ]
    );
    // Every stop read in the table's order: its rows alone, in order.
    let all: Vec<Row> = Kind::Poise
        .rows()
        .iter()
        .map(|p| (Kind::Poise.row_label(p.core()), Some(1.0), None, None, None))
        .collect();
    let slots = table_slots(&all, Kind::Poise);
    assert_eq!(slots.len(), 8);
    assert!(slots.iter().enumerate().all(|(i, s)| s.0 == Some(i)));
    // The Positions Test's tables keep their rows' own order, so a
    // kept Full Wind table reads across This Take's (#1853), and list
    // each position once all the same.
    let six: Vec<Row> = [Position::CrownLeft, Position::DialUp]
        .iter()
        .map(|p| (position_label(p.core()), Some(1.0), None, None, None))
        .collect();
    let slots = table_slots(&six, Kind::Positions);
    assert_eq!(slots.len(), 6);
    assert_eq!(slots[0], (Some(0), Some(Position::CrownLeft)));
    assert_eq!(slots[1], (Some(1), Some(Position::DialUp)));
    assert!(slots[2..].iter().all(|s| s.0.is_none()));
}

/// A Dynamic Poise stop marked under 10 s shows in its own slot as the
/// Positions table shows it: its name in normal ink, its duration and
/// "Under 10 s", not as a stop still to come (Walter and Hugh on #1964).
#[test]
fn a_poise_stop_under_10_s_says_so_in_its_slot() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let cl = Kind::Poise.row_label(session::Position::parse("CL").expect("CL"));
    // Wide, and tight beside the picture: its words never run back over
    // its duration (Walter on #1964: "7 sUnder 10 s" at 1000 px).
    for w in [1400.0, 950.0, 600.0] {
        let mut cells = Vec::new();
        let mut ink = egui::Color32::TRANSPARENT;
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(w, 600.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ink = theme::pal(ui).text;
                    let mut t = table(&[], Kind::Poise);
                    t.durations = vec![0.0];
                    t.short = vec![(cl.clone(), 6.0)];
                    table_grid(ui, ("poise", Kind::Poise), &t, None, None);
                });
            });
            cells = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => Some((
                        s.galley.text().to_string(),
                        s.galley.job.sections.first().map(|f| f.format.color),
                        s.galley.rect.translate(s.pos.to_vec2()),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        let at = |text: &str| cells.iter().find(|c| c.0 == text).cloned();
        let name = at(&cl).expect("its row");
        assert_eq!(name.1, Some(ink), "normal ink");
        let under = at(UNDER_10_S).expect("Under 10 s");
        let dur = at("6 s").expect("its duration");
        let y = name.2.center().y;
        assert!((under.2.center().y - y).abs() < 1.0 && (dur.2.center().y - y).abs() < 1.0);
        assert!(under.2.left() > dur.2.right(), "{w}: {dur:?} {under:?}");
    }
}

/// No word in the step panel is ever cut, at any step of any of the three
/// tests: the title whole on one line, the buttons under it where it won't
/// fit beside them, and what happens next wrapped (Hugh on #1955, the v1.1
/// shakedown: "Turn the watch to Crown ..." beside the comparison plot).
/// The panel is ~600 pt beside the plot in a wide window, and the pane's
/// width in a narrow one.
#[test]
fn no_word_in_the_step_panel_is_ever_cut() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let tests = [
        Test::new(),
        Test::poise(),
        Test::complication(Position::DialUp),
    ];
    for mut test in tests.map(|t| t.timed(10.0, 30.0)) {
        for step in 0..test.order().len() {
            test.step = step;
            let phases = [
                Phase::Settling(5.0),
                Phase::Measuring(10.0),
                Phase::Paused,
                Phase::Turn,
            ];
            for (phase, w) in phases
                .into_iter()
                .flat_map(|p| [560.0, 1000.0, 1280.0, 1920.0, 2560.0].map(move |w| (p, w)))
            {
                let mut title = String::new();
                let mut texts = Vec::new();
                for _ in 0..2 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(w, 400.0),
                        )),
                        ..Default::default()
                    };
                    let out = ctx.run(input, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            title = phase_words(&test, phase).0;
                            banner(ui, &test, phase, None);
                        });
                    });
                    texts = out
                        .shapes
                        .iter()
                        .filter_map(|c| match &c.shape {
                            egui::Shape::Text(s) => Some((
                                s.galley.text().to_string(),
                                s.galley.elided,
                                s.galley.rows.len(),
                            )),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                }
                let at = format!("{:?} step {step} {phase:?} at {w}", test.kind);
                for (t, elided, _) in &texts {
                    assert!(!elided, "{at}: cut: {t}");
                }
                let shown = texts.iter().find(|t| t.0 == title);
                assert_eq!(
                    shown.map(|t| t.2),
                    Some(1),
                    "{at}: {title} whole on one line: {texts:?}"
                );
            }
        }
    }
}

/// Set up by New Test, the pane says the next step, Start Test, not how
/// to set the test up; and no line ends in an ellipsis and a full stop
/// (#1959).
#[test]
fn the_pane_says_the_next_step_once_set_up() {
    let set_up = about_text(None, None, (true, false, true));
    assert!(
        set_up.contains("press Start Test on the Listen card"),
        "{set_up}"
    );
    assert!(!set_up.contains("New Test"), "{set_up}");
    assert!(about_text(None, None, (true, false, false)).contains("New Test"));
    let mut test = Test::new();
    test.readings = Some(six_readings());
    let keep = about_text(Some(&test), None, (false, false, false));
    assert!(!keep.is_empty());
    assert!(!keep.contains("\u{2026}."), "{keep}");
}

/// Two rows, one with no rate: no Average yet, so no From Average, by the
/// one rule the plots' average line uses too (#1959, Vernon on #2013).
#[test]
fn one_rated_row_of_two_has_no_average() {
    use timegrapher_core::session::Position as P;
    let figures = [
        (
            P::CH,
            Some(2.0),
            Some(280.0),
            Some(0.2),
            None,
            FigureSes::NONE,
        ),
        (P::CB, None, Some(270.0), None, None, FigureSes::NONE),
    ];
    let t = table_of(&figures, Vec::new(), Kind::Positions);
    assert!(!session::has_mean(t.rows.iter().map(|r| r.1)));
    assert!(t.rows.iter().all(|r| r.2.is_none()), "{:?}", t.rows);
    let both = [
        figures[0],
        (
            P::CB,
            Some(4.0),
            Some(270.0),
            Some(0.1),
            None,
            FigureSes::NONE,
        ),
    ];
    let t = table_of(&both, Vec::new(), Kind::Positions);
    assert!(t.rows.iter().all(|r| r.2.is_some()), "{:?}", t.rows);
}

/// Two rows with no rate still have an average amplitude, so the row is
/// there with no rate in it, and no From Average (#3598).
#[test]
fn two_rows_with_no_rate_average_their_amplitudes() {
    use timegrapher_core::session::Position as P;
    let at = |p, amp| (p, None, Some(amp), None, None, FigureSes::NONE);
    let figures = [at(P::CH, 280.0), at(P::CB, 270.0)];
    let t = table_of(&figures, Vec::new(), Kind::Positions);
    assert_eq!(t.average_row(), Some([None, Some(275.0), None]));
    assert!(t.rows.iter().all(|r| r.2.is_none()), "{:?}", t.rows);
    let t = table_of(&figures[..1], Vec::new(), Kind::Positions);
    assert_eq!(t.average_row(), None);
}

/// The step panel counts a settle down in the same whole seconds as the
/// reading cards' "Settling, N s": one settle, one count (#2044).
#[test]
fn the_step_panel_and_the_cards_count_the_settle_alike() {
    use timegrapher_core::measure::Wait;
    let t = Test::new().timed(30.0, 60.0);
    for left in [29.6, 14.4, 14.5, 1.0, 0.3] {
        let (_, detail, _) = phase_words(&t, Phase::Settling(left));
        let cards = Wait::Settling { left_s: left }.title();
        let n = cards.trim_start_matches("Settling, ");
        assert_eq!(detail, format!("Letting the watch settle, {n}"), "{left}");
    }
}

/// Every guided test's pane says its saved take is being analysed again,
/// the Complication Test's too (#1958, Gus 8 on #2067), once, at its top
/// (Hugh 5).
#[test]
fn every_tests_table_says_its_saved_take_is_analysed_again() {
    for mut t in [
        Test::new(),
        Test::poise(),
        Test::complication(Position::DialUp),
    ] {
        t.saved_read = SavedRead::Reading;
        let texts = drawn_with(Some(&t), None, None, None);
        assert!(
            texts
                .iter()
                .any(|(s, _)| s == "Analysing the saved take: these figures may change."),
            "{:?}: {texts:?}",
            t.kind
        );
    }
}

/// A test stopped before any position was measured says so over its
/// empty table, whatever came of reading its saved take again, never that
/// the take couldn't be analysed again: nothing went wrong (#2147). One
/// with a position measured still says where its figures come from.
#[test]
fn a_test_stopped_with_nothing_measured_says_so_not_a_fault() {
    let failed = SavedRead::Failed(
        "its session file lists other stretches than the test measured".to_string(),
    );
    let states = [
        SavedRead::NotRead,
        SavedRead::Pending,
        SavedRead::Reading,
        failed.clone(),
    ];
    for (mut t, line) in [
        (
            Test::new(),
            "The test was stopped before any position was measured.",
        ),
        (
            Test::poise(),
            "The test was stopped before any position was measured.",
        ),
        (
            Test::complication(Position::DialUp),
            "The test was stopped before anything was measured.",
        ),
    ] {
        t.tick(0.0);
        t.stop(3.0);
        t.end_unread();
        for state in &states {
            t.saved_read = state.clone();
            assert_eq!(t.saved_read_note().as_deref(), Some(line), "{state:?}");
            let texts = drawn_with(Some(&t), None, None, None);
            assert!(texts.iter().any(|(s, _)| s == line), "{state:?}: {texts:?}");
            assert!(
                !texts.iter().any(|(s, _)| s.contains("analysed again")),
                "{state:?}: {texts:?}"
            );
        }
    }
    // A position measured: a failed read again is still said, and the
    // stopped line isn't.
    let mut t = Test::new().timed(1.0, 2.0);
    t.tick(0.0);
    assert_eq!(t.tick(3.0), Phase::Turn);
    t.stop(4.0);
    t.end_unread();
    t.saved_read = failed;
    let note = t.saved_read_note().expect("a note");
    assert!(note.contains("couldn't be analysed again"), "{note}");
    // Not finished: no line.
    let mut t = Test::new();
    t.tick(0.0);
    t.saved_read = SavedRead::Reading;
    assert!(t
        .saved_read_note()
        .is_some_and(|n| n.starts_with("Analysing")));
}

/// The pointer jumps to a banner button and clicks it, as a mouse moved
/// quickly does: the pane doesn't take the click for a flick of the
/// table and coast on by itself, so the banner's title and its next
/// button stay in view as the table grows (#2113, the v1.1 shakedown).
#[test]
fn a_click_on_the_banner_never_scrolls_the_pane() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let all = six_readings();
    let mut test = Test::new().timed(2.0, 4.0);
    let (plot, mut button) = (egui::pos2(1090.0, 90.0), None::<egui::Pos2>);
    let mut now = 0.0;
    // Pressed, then released a frame later.
    let mut press = None::<f64>;
    while test.step < 4 {
        let phase = test.tick(now);
        let mut events = Vec::new();
        let ev = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        match (phase, press, button) {
            (Phase::Turn, None, Some(b)) => {
                test.done = all[..=test.step].to_vec();
                events.extend([egui::Event::PointerMoved(b), ev(b, true)]);
                press = Some(now);
            }
            (_, Some(_), Some(b)) => {
                events.extend([ev(b, false), egui::Event::PointerMoved(plot)]);
                press = None;
            }
            _ => events.push(egui::Event::PointerMoved(plot)),
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(2560.0, 470.0),
            )),
            time: Some(now),
            events,
            ..Default::default()
        };
        let mut action = None;
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let card = (
                    "Current Position",
                    false,
                    [true; 3],
                    false,
                    (List::Six, "Dial Up"),
                    None,
                );
                action = pane(
                    ui,
                    Some(&test),
                    Some(phase),
                    None,
                    None,
                    None,
                    None,
                    2.0,
                    false,
                    None,
                    card,
                );
            });
        });
        let at = |words: &str| {
            out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(s) if s.galley.text() == words => Some(s.pos),
                _ => None,
            })
        };
        let title = phase_words(&test, phase).0;
        let shown = at(&title);
        assert!(
            shown.is_some_and(|p| p.y >= 0.0),
            "step {} {phase:?} at {now} s: {title} out of view",
            test.step
        );
        button = (phase == Phase::Turn)
            .then(|| {
                at(&format!(
                    "Start {} Measurement",
                    test.step_code(test.step + 1)
                ))
            })
            .flatten()
            .map(|p| p + Vec2::new(10.0, 6.0));
        if action == Some(Action::Next) {
            test.advance(now);
        }
        now += 0.5;
    }
}

/// The banner is held above what scrolls: with the table wheeled to its
/// end, and on a pane so narrow that the charts go over the table, what
/// the test waits for and its next Start are in view, where they were
/// before the wheel (#2153, #2180). A pane too short for the banner and
/// some of the table scrolls it away, so the table can be read (Walter 297
/// on #4122).
#[test]
fn the_banner_stays_in_view_however_far_the_pane_is_scrolled() {
    let sizes = [(2560.0, 400.0), (1000.0, 400.0), (760.0, 520.0)];
    let short = [(1000.0, 230.0), (560.0, 220.0)];
    let all = (sizes.map(|s| (s, true)).into_iter()).chain(short.map(|s| (s, false)));
    for ((w, h), held) in all {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut test = Test::new().timed(2.0, 4.0);
        test.tick(0.0);
        let phase = test.tick(10.0);
        assert_eq!(phase, Phase::Turn);
        test.done = six_readings()[..1].to_vec();
        let start = format!("Start {} Measurement", test.step_code(1));
        let title = phase_words(&test, phase).0;
        let frame = |wheel: f32, now: f64| {
            let at = egui::pos2(100.0, h - 40.0);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h))),
                time: Some(now),
                events: vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: Vec2::new(0.0, wheel),
                        modifiers: Default::default(),
                    },
                ],
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let first = (List::Six, "Dial Up");
                    let card = ("Current Position", false, [true; 3], false, first, None);
                    let test = (Some(&test), Some(phase));
                    let none = (None, None, None, None);
                    pane(
                        ui, test.0, test.1, none.0, none.1, none.2, none.3, 2.0, false, None, card,
                    );
                });
            });
            let y = |words: &str| {
                out.shapes.iter().find_map(|c| match &c.shape {
                    egui::Shape::Text(s) if s.galley.text() == words => {
                        let r = s.galley.rect.translate(s.pos.to_vec2());
                        c.clip_rect.contains_rect(r).then_some(r.top())
                    }
                    _ => None,
                })
            };
            (y(&title), y(&start), y("This Test"))
        };
        let mut now = 10.0;
        let mut before = frame(0.0, now);
        for _ in 0..3 {
            now += 0.1;
            before = frame(0.0, now);
        }
        assert!(before.0.is_some(), "{w}: {before:?}");
        assert!(!held || before.1.is_some(), "{w}: {before:?}");
        let mut after = before;
        for _ in 0..20 {
            now += 0.1;
            after = frame(-400.0, now);
        }
        let banner = (after.0, after.1);
        if held {
            assert_ne!(after.2, before.2, "{w}: the pane scrolled");
            assert_eq!(banner, (before.0, before.1), "{w} by {h}");
        } else {
            assert_eq!(banner, (None, None), "{w} by {h}: still in view");
        }
    }
}

/// A Positions Test of a watch beating 17,570 bph on Auto (#2253): its
/// lock is off every standard rate, so no position reads a rate in s/d
/// and each names the caveat `off_standard_rate`, as `session` reads the
/// saved take's positions; set to 18,000, each reads its rate.
#[test]
fn an_off_standard_watch_on_auto_reads_no_position_rate() {
    use timegrapher_core::measure::off_standard;
    let each = SETTLE_S + MEASURE_S;
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: each * 6.0 + 1.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let stream = timegrapher_core::stream::StreamConfig::default();
    let log = timegrapher_core::stream::analyze_samples(&audio.samples, 48_000, &stream);
    for bph_set in [None, Some(18_000)] {
        let mut t = Test::new();
        t.bph_set = bph_set;
        t.tick(0.0);
        for i in 1..=6 {
            t.tick(each * i as f64);
            t.advance(each * i as f64);
        }
        t.finish(&log, None, &[]);
        let readings = t.readings.as_ref().expect("readings");
        assert_eq!(readings.len(), 6);
        for r in readings {
            let m = &r.measurement;
            let off = off_standard(&m.caveats).is_some();
            assert_eq!(
                m.rate_s_per_day.is_none(),
                bph_set.is_none(),
                "{bph_set:?}: {m:?}"
            );
            assert_eq!(off, bph_set.is_none(), "{bph_set:?}: {:?}", m.caveats);
            assert!(m.amplitude_deg.is_some(), "{m:?}");
        }
    }
}

/// Every scroll area in the app is made through `theme::scroll`, the one
/// place that turns egui's drag-to-scroll off, and none sets its own
/// scroll source (#2146: #2113's fix had reached the Positions Test pane
/// alone).
#[test]
fn every_scroll_area_is_made_through_the_one_place() {
    use std::path::Path;
    let mut dirs = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    let mut seen = 0;
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                dirs.push(p);
                continue;
            }
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            // Any path to it: `egui::ScrollArea::`, a `containers::`
            // path, or a `use` of the type.
            let areas = text.matches("ScrollArea::").count();
            let through = text.matches("scroll(egui::ScrollArea::").count();
            assert_eq!(
                areas, through,
                "{name}: a scroll area not made by theme::scroll"
            );
            if name != "theme.rs" {
                assert!(
                    !text.contains("scroll_source("),
                    "{name} sets a scroll source"
                );
            }
            seen += areas;
        }
    }
    assert!(seen > 10, "{seen} scroll areas found");
}

/// The one place makes every scroll area scroll by the wheel and its bar
/// alone, never by dragging its contents: the setting #2113's test shows
/// keeps a fast click from coasting the Positions Test pane (#2146).
/// egui keeps the setting private, so it is read from the area's debug
/// text.
#[test]
fn the_one_place_turns_drag_to_scroll_off() {
    let source = |area: &egui::ScrollArea| {
        let text = format!("{area:?}");
        let at = text.find("scroll_source").expect("a scroll source");
        text[at..].split('}').next().unwrap_or_default().to_string()
    };
    for area in [
        egui::ScrollArea::vertical(),
        egui::ScrollArea::horizontal(),
        egui::ScrollArea::both(),
    ] {
        // egui's own default drags.
        assert!(source(&area).contains("drag: true"), "{}", source(&area));
        let ours = source(&theme::scroll(area));
        assert!(ours.contains("drag: false"), "{ours}");
        assert!(ours.contains("scroll_bar: true"), "{ours}");
        assert!(ours.contains("mouse_wheel: true"), "{ours}");
    }
}

/// A switch of live's template rereads the rows once, not on every pass
/// after it (#2510).
#[test]
fn a_template_switch_rereads_the_rows_once() {
    let cfg = SynthConfig {
        duration_s: 14.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let log = crate::steady::log_of(&live).expect("beat rate");
    let mut t = Test::new().timed(1.0, 10.0);
    t.tick(0.0);
    assert_eq!(t.tick(11.0), Phase::Turn);
    assert!(!t.read_after(None), "no switch yet");
    assert!(t.read_after(Some(5.0)), "a switch since");
    t.read_on(&log, None, &[], live.settled_s(), Some(5.0));
    assert_eq!(t.readings_so_far().len(), 1);
    assert!(!t.read_after(Some(5.0)), "read after it once");
}

/// A full-wind test's results to set a test's wind against, read
/// `wind_h` hours ago.
fn wound(wind_h: f64) -> Option<(FullWind, f64)> {
    let full = FullWind {
        wind_h: None,
        against: None,
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        format: RESULTS_FORMAT.into(),
        began_utc: String::new(),
        began_unix: 0.0,
        watch: "W".into(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: Vec::new(),
        stops: Vec::new(),
    };
    Some((full, wind_h))
}

/// Each test names a position with the code on its own buttons, in the
/// title beside them, with wind and without (Hugh 102 on #2128): Dynamic
/// Poise by the hour, the Positions Test by DU … CR, and the
/// Complication Test by its name alone.
#[test]
fn a_step_title_carries_the_code_on_its_buttons() {
    let mut poise = Test::poise();
    assert_eq!(step_title_at(&poise, 0), "Crown Down (9H, 1 of 8)");
    assert_eq!(turn_title(&poise, 0), "Done: Crown Down (9H, 1 of 8)");
    poise.full = wound(24.1);
    assert_eq!(
        step_title_at(&poise, 0),
        "Crown Down (9H, 1 of 8, 24.1 h After Full Wind)"
    );
    assert_eq!(
        turn_title(&poise, 1),
        "Done: Crown Up (3H, 2 of 8, 24.1 h After Full Wind)"
    );
    let six = Test::new();
    let cu = six.order().iter().position(|p| *p == Position::CrownUp);
    let cu = cu.expect("crown up");
    assert_eq!(
        step_title_at(&six, cu),
        format!("Crown Up (CU, {} of 6)", cu + 1)
    );
    let c = Test::complication(Position::DialUp);
    assert_eq!(step_title_at(&c, 1), "Complication On (2 of 3)");
}

/// The Dynamic Poise table, Copy and CSV name a stop as the pane does,
/// by the hour with no common code, and call the mean Average (#2128).
#[test]
fn the_poise_table_names_its_stops_by_the_hour_and_its_mean_average() {
    assert_eq!(
        Kind::Poise.row_label(session::Position::H9),
        "Crown Down (9H)"
    );
    assert_eq!(
        Kind::Positions.row_label(session::Position::H3),
        "Crown Up (CU, 3H)"
    );
    // The six's upright four, read from one synthetic watch.
    let readings: Vec<Reading> = six_readings()
        .into_iter()
        .filter(|r| r.position.is_vertical())
        .collect();
    let t = table(&readings, Kind::Poise);
    let crown_down = t.rows.iter().find(|r| r.0 == "Crown Down (9H)");
    assert!(crown_down.is_some(), "{:?}", t.rows);
    let csv = kept_rows_text(&readings, Kind::Poise, &About::default(), ',');
    assert!(
        csv.contains(
            "\nPosition,Rate (s/d),Rate Standard Error (s/d),From Average (s/d),Amplitude (°),"
        ),
        "{csv}"
    );
    assert!(csv.contains("\nCrown Down (9H),"), "{csv}");
    assert!(csv.contains("\nAverage,"), "{csv}");
    assert!(!csv.contains("(CD") && !csv.contains("Mean"), "{csv}");
}

/// The Dynamic Poise pane's Copy says why a rate is blank, as the
/// pane's Info does: of a test on the Bench and of an opened take (#4580).
#[test]
fn the_poise_copy_says_why_a_rate_is_blank() {
    let mut readings: Vec<Reading> = six_readings()
        .into_iter()
        .filter(|r| r.position.is_vertical())
        .collect();
    // Its 9.8 s of beats would say the reason instead.
    for r in &mut readings {
        r.measurement.caveats.clear();
    }
    readings[0].measurement.watch_heard = false;
    readings[1].measurement.beats_fitted = 0;
    let notes = table(&readings, Kind::Poise).notes;
    assert_eq!(notes.len(), 2, "{notes:?}");
    let mut t = Test::poise();
    t.readings = Some(readings.clone());
    let about = About::default();
    for copied in [
        export_text(&t, &about, '\t'),
        kept_rows_text(&readings, Kind::Poise, &about, '\t'),
    ] {
        for n in &notes {
            assert_eq!(
                copied.lines().filter(|l| l == n).count(),
                1,
                "{n}: {copied}"
            );
        }
    }
}

/// The live counter writes its total as the Each Position field does
/// (#1960, #2128): "1 min", never "60 s", and seconds below a minute.
#[test]
fn the_measuring_counter_writes_its_total_as_the_field_does() {
    let t = Test::poise().timed(20.0, 60.0);
    assert_eq!(
        phase_words(&t, Phase::Measuring(12.0)).1,
        "Measuring, 12 s of 1 min"
    );
    let t = Test::poise().timed(20.0, 45.0);
    assert_eq!(
        phase_words(&t, Phase::Measuring(12.0)).1,
        "Measuring, 12 s of 45 s"
    );
}

/// A condition note names its stop as its table does (#2128): by the
/// hour in Dynamic Poise, with both codes in the Positions Test.
#[test]
fn a_condition_note_names_its_stop_as_its_table_does() {
    let mut readings = six_readings();
    for r in &mut readings {
        r.measurement.clipped_beats = 10;
        r.measurement.clipped_fraction = 0.1;
    }
    let poise = table(&readings, Kind::Poise).notes;
    let note = "Crown Down (9H): clipping on 10% of beats";
    assert!(poise.iter().any(|n| n == note), "{poise:?}");
    assert!(!poise.iter().any(|n| n.contains("(CD")), "{poise:?}");
    let six = table(&readings, Kind::Positions).notes;
    let note = "Crown Down (CD, 9H): clipping on 10% of beats";
    assert!(six.iter().any(|n| n == note), "{six:?}");
}

/// The Start button's hover and the footer write Settle and Each
/// Position as their fields do, at a minute and under (#1960, #2128).
#[test]
fn the_start_hover_and_footer_write_each_length_as_its_field_does() {
    let t = Test::poise().timed(60.0, 60.0);
    assert_eq!(
        t.start_hint(1),
        "Press once the watch is crown up: it settles for 1 min, then Crown Up is measured \
         for 1 min"
    );
    assert!(
        t.footer_text()
            .starts_with("Each position settles 1 min and is measured for 1 min. Beat"),
        "{}",
        t.footer_text()
    );
    // The button on turning from the first names the next position, its
    // hover too.
    assert_eq!(
        t.start_button(),
        ("Start 3H Measurement".to_string(), t.start_hint(1))
    );
    let t = Test::poise().timed(20.0, 45.0);
    assert_eq!(
        t.start_hint(1),
        "Press once the watch is crown up: it settles for 20 s, then Crown Up is measured \
         for 45 s"
    );
    assert!(t
        .footer_text()
        .starts_with("Each position settles 20 s and is measured for 45 s. Beat"));
    // It asks for no save: a test is kept by itself or asked about (#3505).
    assert!(!t.footer_text().contains("Save"), "{}", t.footer_text());
}

/// The Positions Test's table writes each figure's ± after it where core
/// gives the reading one (core `figure_with_pm`, #2085), and the figure
/// alone where it gives none; From Average keeps no ±.
#[test]
fn the_positions_table_writes_each_figures_pm() {
    // A short settle, so the synthetic watch is quicker to hear; each
    // position measured for the default time, which reads a rate ±.
    let (settle, measure) = (10.0, MEASURE_S);
    let each = settle + measure;
    let rates = [2.0, 4.0, -3.0, -1.0, 0.0, 6.0];
    let cfg = SynthConfig {
        duration_s: each * 6.0 + 1.0,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |t| rates[((t / each) as usize).min(5)]);
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let log = crate::steady::log_of(&live).expect("beat rate");
    let mut t = Test::new().timed(settle, measure);
    t.tick(0.0);
    for i in 1..=6 {
        assert_eq!(t.tick(each * i as f64), Phase::Turn);
        t.read_new(&log, None, &[], live.settled_s());
        t.advance(each * i as f64);
    }
    t.finish(&log, None, &[]);
    let texts: Vec<String> = drawn(&t, Phase::Finished, None)
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    let readings = t.readings.as_ref().unwrap();
    let mut with = 0;
    for r in readings {
        let m = &r.measurement;
        let se = FigureSes::of(m);
        for (cell, pm) in [
            (with_pm(m.rate_s_per_day, se.rate, RATE, true), se.rate),
            (
                with_pm(m.amplitude_deg, se.amplitude, AMPLITUDE, false),
                se.amplitude,
            ),
            (
                with_pm(m.beat_error(), se.beat_error, BEAT_ERROR, false),
                se.beat_error,
            ),
        ] {
            assert!(texts.contains(&cell), "{}: {cell} in {texts:?}", r.label);
            assert_eq!(cell.contains(" ± "), pm.is_some(), "{cell}");
            with += usize::from(pm.is_some());
        }
    }
    assert_eq!(with, 18, "every figure of the six has its ±");
    one_fact_in_the_table_and_the_csv(&t, &texts);
}

/// One fact, one place (Hugh 123 and Norm 146 on #2851): each Rate,
/// Amplitude and Beat Error cell the table draws is the CSV's figure at
/// the same place, the table's sign and true minus aside, and the text
/// after its "±" is the CSV's standard error cell, empty where the table
/// shows none. Copy (tabs) is read, so no field is quoted.
fn one_fact_in_the_table_and_the_csv(t: &Test, texts: &[String]) {
    let copy = export_text(t, &About::default(), '\t');
    let readings = t.readings.as_ref().unwrap();
    for r in readings {
        let m = &r.measurement;
        let se = FigureSes::of(m);
        let label = position_label(r.position);
        let row: Vec<&str> = copy
            .lines()
            .find(|l| l.starts_with(&format!("{label}\t")))
            .unwrap_or_else(|| panic!("{label} in {copy}"))
            .split('\t')
            .collect();
        for (cell, (fig, err)) in [
            (with_pm(m.rate_s_per_day, se.rate, RATE, true), (1, 2)),
            (
                with_pm(m.amplitude_deg, se.amplitude, AMPLITUDE, false),
                (4, 5),
            ),
            (
                with_pm(m.beat_error(), se.beat_error, BEAT_ERROR, false),
                (6, 7),
            ),
        ] {
            assert!(texts.contains(&cell), "{cell} drawn");
            let (figure, pm) = cell.split_once(" ± ").unwrap_or((cell.as_str(), ""));
            let plain = figure.replace('−', "-");
            assert_eq!(plain.trim_start_matches('+'), row[fig], "{cell}: {row:?}");
            assert_eq!(pm, row[err], "{cell}: {row:?}");
        }
    }
}

/// Under the Positions Test's table, the largest beat error with its ±
/// and the position it was read in (#2886, core
/// `StateIndices::beat_error_max_words`): the position whose Beat Error
/// cell reads largest, with that cell's own ± (Norm 138 on #2885).
#[test]
fn the_positions_table_names_its_largest_beat_error() {
    let (settle, measure) = (10.0, MEASURE_S);
    let each = settle + measure;
    // The beat error grows through the take, so each position reads its
    // own and the largest is not the first.
    let cfg = SynthConfig {
        duration_s: each * 6.0 + 1.0,
        rate_s_per_day: 0.0,
        beat_error_ms: 0.2,
        beat_error_drift_ms_per_s: 0.4 / (each * 6.0),
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let log = crate::steady::log_of(&live).expect("beat rate");
    let mut t = Test::new().timed(settle, measure);
    t.tick(0.0);
    for i in 1..=6 {
        assert_eq!(t.tick(each * i as f64), Phase::Turn);
        t.read_new(&log, None, &[], live.settled_s());
        t.advance(each * i as f64);
    }
    t.finish(&log, None, &[]);
    let texts: Vec<String> = drawn(&t, Phase::Finished, None)
        .into_iter()
        .map(|(s, _)| s)
        .collect();
    let readings = t.readings.as_ref().unwrap();
    assert_eq!(readings.len(), 6);
    let largest = readings
        .iter()
        .max_by(|a, b| {
            let be = |r: &Reading| r.measurement.beat_error().unwrap_or(f64::NAN);
            be(a).total_cmp(&be(b))
        })
        .unwrap();
    assert_ne!(largest.position, readings[0].position);
    let m = &largest.measurement;
    let se = FigureSes::of(m).beat_error;
    assert!(se.is_some(), "the largest's reading has a ±");
    let line = format!(
        "Largest beat error: {} ms in {}.",
        with_pm(m.beat_error(), se, BEAT_ERROR, false),
        Kind::Positions.row_label(largest.position)
    );
    assert!(texts.contains(&line), "{line} in {texts:?}");
}

/// A cell's ± is core's, rounded up at the figure's place (#1576); no ±,
/// the figure alone; no figure, a dash.
#[test]
fn a_cells_pm_is_cores_rounded_up() {
    assert_eq!(
        with_pm(Some(-1.26), Some(0.21), RATE, true),
        "\u{2212}1.3 ± 0.3"
    );
    assert_eq!(with_pm(Some(2.0), None, RATE, true), "+2.0");
    assert_eq!(with_pm(Some(281.4), Some(0.3), AMPLITUDE, false), "281 ± 1");
    assert_eq!(
        with_pm(Some(0.3), Some(0.011), BEAT_ERROR, false),
        "0.30 ± 0.02"
    );
    assert_eq!(with_pm(None, Some(0.2), RATE, true), "—");
}

/// Save as CSV… names its file as Save as Text… does, with `.csv` (Hugh
/// 110 on #2851): the watch, the test and when it was saved; with no
/// watch, the test and the time alone.
#[test]
fn the_csv_is_named_as_the_text_report_is() {
    let stamp = "2026-12-02 17.26";
    assert_eq!(
        save_name(Kind::Positions, "Owner's Watch", stamp),
        "Owner's Watch Positions Test 2026-12-02 17.26"
    );
    assert_eq!(
        save_name(Kind::Positions, "  ", stamp),
        "Positions Test 2026-12-02 17.26"
    );
    let (txt, csv) = (
        save_file_name(Kind::Positions, "Test Watch", None, "txt"),
        save_file_name(Kind::Positions, "Test Watch", None, "csv"),
    );
    assert!(csv.starts_with("Test Watch Positions Test 20"), "{csv}");
    assert!(
        csv.ends_with(".csv") && txt.ends_with(".txt"),
        "{csv} {txt}"
    );
    assert!(txt.starts_with("Test Watch Positions Test 20"), "{txt}");
    // An opened test's is its take's own start, however late it is saved
    // (#3908).
    assert_eq!(
        save_file_name(
            Kind::Positions,
            "Test Watch",
            Some("2026-12-24 14.49 Dial Up"),
            "csv"
        ),
        "Test Watch Positions Test 2026-12-24 14.49.csv"
    );
}

/// A test run through all six, ended as the app ends it on the sixth
/// (`advance` past it, then read), at 100 s a position.
fn ended_whole(settle: f64, measure: f64) -> Test {
    let mut t = Test::new().timed(settle, measure);
    t.tick(0.0);
    for i in 1..=ORDER.len() {
        let at = 100.0 * i as f64;
        assert_eq!(t.tick(at - 1.0), Phase::Turn, "position {i}");
        t.advance(at);
    }
    t.end_unread();
    t
}

/// A finished test read again (a new lift angle, a mask, a moved position)
/// waits for nothing: the app must not work out its beats on every frame
/// (#3535). Its last position measured again, the others are read afresh.
#[test]
fn a_finished_test_read_again_waits_for_nothing() {
    let mut t = ended_whole(20.0, 60.0);
    assert!(!t.needs_reading());
    let period = timegrapher_core::timing::period_s(0.125, 3.0);
    let beat = |index| timegrapher_core::beats::Beat {
        index,
        time: index as f64 * period,
        quality: 1.0,
    };
    let log = BeatLog {
        other_rates: Vec::new(),
        lock_template_kept: false,
        rate_guessed: false,
        sample_rate: 48000,
        duration_s: 800.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..6400).map(beat).collect(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    t.finish(&log, None, &[]);
    t.reread(&log, None, &[], f64::INFINITY);
    assert_eq!(t.readings_so_far().len(), 6);
    assert!(!t.needs_reading(), "read on every frame");
    assert!(t.measure_last_again(700.0));
    assert!(t.needs_reading());
    t.read_on(&log, None, &[], f64::INFINITY, None);
    assert_eq!(t.readings_so_far().len(), 5);
    assert!(!t.needs_reading());
}

/// A plan's test ended whole has let its stand go, so its last position
/// measured again ends without a read-back (#3855).
#[test]
fn a_plans_last_position_measured_again_ends() {
    let mut t = ended_whole(20.0, 60.0);
    t.unattended = true;
    assert!(t.measure_last_again(700.0));
    assert_eq!(t.tick(730.0), Phase::Measuring(10.0));
    assert_eq!(t.tick(780.0), Phase::Turn);
}

/// Ended whole, the last position is measured again in the take carried
/// on (#3012): its stretch and the time since the end are Not Used, it
/// settles and measures afresh in Crown Right, and the test ends again
/// with six, the last the new one. One stopped part way, or whose take
/// can't carry on, offers none.
#[test]
fn a_finished_test_measures_its_last_position_again() {
    let (settle, measure) = (20.0, 60.0);
    let mut t = ended_whole(settle, measure);
    assert_eq!(t.tick(650.0), Phase::Finished);
    assert_eq!(t.last_again(), None, "only while the take can carry on");
    t.take_carries_on = true;
    assert_eq!(t.last_again(), Some(5));
    let last = t.stretches()[5];
    assert_eq!(last, (Position::CrownRight, 520.0, 580.0));
    // As the app leaves it, waiting to read its saved take again (#1958).
    t.saved_read = SavedRead::Pending;
    assert!(t.measure_last_again(700.0));
    assert_eq!(
        t.saved_read,
        SavedRead::NotRead,
        "no read of the saved take while it runs"
    );
    assert_eq!(t.last_again(), None, "running again");
    assert!(t.readings.is_none());
    assert_eq!(t.step, 5);
    assert_eq!(t.position(), Position::CrownRight);
    assert_eq!(t.stretches().len(), 5);
    let unused = t.unused(700.0);
    for gone in [(520.0, 580.0, NOT_USED), (600.0, 700.0, NOT_USED)] {
        assert!(unused.contains(&gone), "{gone:?} in {unused:?}");
    }
    assert_eq!(t.tick(710.0), Phase::Settling(10.0));
    assert_eq!(t.tick(730.0), Phase::Measuring(10.0));
    assert_eq!(t.tick(780.0), Phase::Turn);
    assert_eq!(t.next_position(), None);
    t.advance(781.0);
    t.end_unread();
    assert_eq!(t.tick(790.0), Phase::Finished);
    assert_eq!(t.stretches().len(), 6);
    assert_eq!(t.stretches()[5], (Position::CrownRight, 720.0, 780.0));
    // Stopped part way: nothing to measure again, nothing changed.
    let mut stopped = Test::new().timed(settle, measure);
    stopped.tick(0.0);
    stopped.tick(99.0);
    stopped.stop(100.0);
    stopped.end_unread();
    stopped.take_carries_on = true;
    assert_eq!(stopped.last_again(), None);
    assert!(!stopped.measure_last_again(200.0));
    assert!(stopped.readings.is_some());
}

/// The finished test's banner stays while its take can carry on, with
/// Restart for the last position in Restart's own place, so it never
/// moves from where it was as the last position was measured (#3012).
/// Otherwise the finished test shows no banner, as before.
#[test]
fn a_finished_test_keeps_restart_for_its_last_position_in_its_place() {
    let mut t = Test::new().timed(20.0, 60.0);
    t.tick(0.0);
    assert!(matches!(t.tick(30.0), Phase::Measuring(_)));
    let restart_x = |found: &[(String, egui::Rect)], text: &str| {
        found
            .iter()
            .find(|(s, _)| s == text)
            .map(|(_, r)| r.left())
            .unwrap_or_else(|| panic!("{text}: {found:?}"))
    };
    let first = restart_x(
        &drawn(&t, Phase::Measuring(10.0), None),
        "Restart DU Measurement",
    );
    let mut t = ended_whole(20.0, 60.0);
    let done = drawn(&t, Phase::Finished, None);
    assert!(
        !done.iter().any(|(s, _)| s.starts_with("Restart")),
        "{done:?}"
    );
    t.take_carries_on = true;
    let done = drawn(&t, Phase::Finished, None);
    assert!(
        done.iter().any(|(s, _)| s == "Positions Test done"),
        "{done:?}"
    );
    assert_eq!(restart_x(&done, "Restart CR Measurement"), first);
    // Never blank while it waits: what pressing it is for (Hugh 139).
    let again = "To measure Crown Right again, put the watch back crown right and press \
                 Restart CR Measurement.";
    assert!(done.iter().any(|(s, _)| s == again), "{done:?}");
    // The last measured, waiting to be read: Restart is there too.
    let mut t = ended_whole(20.0, 60.0);
    t.take_carries_on = true;
    assert!(t.measure_last_again(700.0));
    assert_eq!(t.tick(781.0), Phase::Turn);
    let turn = drawn(&t, Phase::Turn, None);
    assert_eq!(restart_x(&turn, "Restart CR Measurement"), first);
}

/// Restart on a finished test is the Positions Test's and the Dynamic
/// Poise test's (#3012); a Complication Test ended whole offers none.
#[test]
fn only_the_position_tests_measure_their_last_again() {
    let whole = |mut t: Test| {
        t.tick(0.0);
        let n = t.order().len();
        for i in 1..=n {
            let at = 100.0 * i as f64;
            assert_eq!(t.tick(at - 1.0), Phase::Turn);
            t.advance(at);
        }
        t.end_unread();
        t.take_carries_on = true;
        t
    };
    let poise = whole(Test::poise().timed(20.0, 60.0));
    assert_eq!(poise.last_again(), Some(POISE_ORDER.len() - 1));
    let complication = whole(Test::complication(Position::DialUp).timed(20.0, 60.0));
    assert_eq!(complication.last_again(), None);
}

/// Measured again (#3012), the last position's stand note goes with
/// the reading it spoke of; the notes before it stay.
#[test]
fn measuring_the_last_again_forgets_its_stand_note() {
    let mut t = ended_whole(20.0, 60.0);
    t.note_stand(4, "CL moved".into());
    t.note_stand(5, "CR moved".into());
    assert_eq!(t.stand_notes().count(), 2);
    t.take_carries_on = true;
    assert!(t.measure_last_again(700.0));
    assert_eq!(t.stand_notes().collect::<Vec<_>>(), ["CL moved"]);
}

/// The app's six and ten are core's, in its one order (#3705), and a test
/// of positions picked is Six or Ten only where it is exactly that; a 24
/// hour half runs the list its full-wind test ran.
#[test]
fn a_test_is_named_for_the_positions_it_holds() {
    use timegrapher_core::plan::picks;
    let core = |ps: &[Position]| ps.iter().map(|p| p.core()).collect::<Vec<_>>();
    assert_eq!(core(&ORDER), picks::Set::Six.positions());
    assert_eq!(core(&TEN_ORDER), picks::ORDER);
    assert_eq!(&TEN_ORDER[2..], Kind::Poise.rows());
    let two = [Position::DialDown, Position::Up10h30];
    let mut turned = ORDER;
    turned.reverse();
    for (ps, list) in [
        (&ORDER[..], List::Six),
        (&TEN_ORDER, List::Ten),
        (&two, List::Picked),
        (&ORDER[..1], List::Picked),
        (&turned, List::Picked),
    ] {
        let t = Test::of_positions(&core(ps));
        assert_eq!((t.list, t.order()), (list, ps));
        assert_eq!(List::of(ps), list);
    }
    assert_eq!(List::holding(ORDER), List::Six);
    assert_eq!(List::holding([Position::CrownUp]), List::Six);
    let half = [Position::DialUp, Position::Up1h30];
    assert_eq!(List::holding(half), List::Ten);
}

/// A test of Ten leads the watch through its ten stops, in order, each
/// a stop of its named position, and is done after the tenth.
#[test]
fn a_test_of_ten_runs_its_ten_stops() {
    let mut t = Test::of_list(List::Ten);
    assert_eq!(t.order(), TEN_ORDER);
    let want: Vec<Stop> = TEN_ORDER.iter().map(|p| p.core().into()).collect();
    assert_eq!(t.stops(), want);
    assert_eq!(t.this_stop(), &want[0]);
    assert_eq!(t.tick(100.0), Phase::Settling(SETTLE_S));
    assert_eq!(t.tick(100.0 + SETTLE_S + MEASURE_S), Phase::Turn);
    for (i, &p) in TEN_ORDER.iter().enumerate().skip(1) {
        let now = 1000.0 * i as f64;
        assert_eq!(t.advance(now), Some(p));
        assert_eq!(t.position(), p);
        assert_eq!(t.this_stop(), &want[i]);
        assert_eq!(t.next_stop(), want.get(i + 1));
        assert_eq!(t.tick(now + SETTLE_S + MEASURE_S), Phase::Turn);
    }
    assert_eq!(t.measured_count(), 10);
    assert_eq!(t.next_position(), None);
    assert_eq!(t.advance(20000.0), None);
}

/// Ten synthetic readings in Ten's order, each 10 s of one watch, the
/// later ones running faster.
pub(super) fn ten_readings() -> Vec<Reading> {
    let mut six = six_readings();
    let more: Vec<Reading> = six.iter().take(4).cloned().collect();
    six.extend(more);
    six.iter_mut()
        .zip(TEN_ORDER)
        .enumerate()
        .map(|(i, (r, p))| {
            r.position = p.core();
            r.label = p.code().into();
            r.measurement.rate_s_per_day = r.measurement.rate_s_per_day.map(|v| v + i as f64);
            r.clone()
        })
        .collect()
}

/// A Ten test's table: a row for each stop in the test's order, its
/// Average and Largest Difference core's over the ten stops read
/// (`list_figures`), its row named for that count; the six's table keeps
/// its figures and its row's name (#3062, step A1b).
#[test]
fn a_ten_tests_table_is_over_its_ten_stops() {
    let readings = ten_readings();
    let t = table_in(&readings, Kind::Positions, &TEN_ORDER);
    assert_eq!(t.order, TEN_ORDER);
    assert_eq!(t.rows.len(), 10);
    let list: Vec<Stop> = TEN_ORDER.iter().map(|p| p.core().into()).collect();
    let read: Vec<stop::table::StopFigures> = text_report::figures(&readings)
        .into_iter()
        .map(|(p, r, a, b, s, e)| (Some(p), r, a, b, s, e))
        .collect();
    let f = stop::table::list_figures(&list, &read);
    assert_eq!(f.rate.stops, 10);
    assert_eq!(t.mean_rate, f.rate.mean);
    assert_eq!(t.largest_difference, f.rate.largest_difference);
    assert_eq!(t.mean_amplitude, f.amplitude.mean);
    assert_eq!(t.largest_amplitude, f.amplitude.largest_difference);
    assert_eq!(t.dvh_rate, f.groups.dvh_rate);
    assert_eq!(t.largest_label, "Largest Difference over 10 stops");
    // The 45° stops are in the Average: it is not the six's.
    let six = table(&readings[..6], Kind::Positions);
    assert_ne!(t.mean_rate, six.mean_rate);
    assert_eq!(six.largest_label, "Largest Difference");
    assert_eq!(six.order, ORDER);
    // Each row in its slot, in the test's order, all ten read.
    let slots = table_slots_over(&t.rows, Kind::Positions, &t.order);
    let placed: Vec<Option<Position>> = slots.iter().map(|s| s.1).collect();
    assert_eq!(placed, TEN_ORDER.map(Some));
    assert!(slots.iter().all(|s| s.0.is_some()));
}

/// A test of Ten kept for its 24 hour half: the half runs Ten too, and
/// the kept table is over the ten.
#[test]
fn a_24_hour_half_runs_the_list_of_its_full_wind_test() {
    let mut t = Test::of_list(List::Ten);
    t.readings = Some(ten_readings());
    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let full = t.kept(&about).expect("a Positions Test keeps its results");
    assert_eq!(full.positions.len(), 10);
    assert_eq!(full.positions[3].position, "7H30");
    let kept = kept_table(&full);
    assert_eq!(kept.order, TEN_ORDER);
    assert_eq!(kept.largest_label, "Largest Difference over 10 stops");
    let half = Test::after(full.clone());
    assert_eq!(half.order(), TEN_ORDER);
    // The six kept: the half runs the six.
    let mut six = full;
    six.positions
        .retain(|k| ORDER.iter().any(|p| p.code() == k.position));
    assert_eq!(six.positions.len(), 6);
    assert_eq!(Test::after(six.clone()).order(), ORDER);
    assert_eq!(kept_table(&six).largest_label, "Largest Difference");
}

/// A Ten test's figures are the same on every surface: the pane, Copy
/// Report and the CSV give its ten rows, Average, largest difference,
/// vertical less horizontal and row name from one core rule
/// (`stop::table::positions_figures`, Norm 189 on #3091).
#[test]
fn a_ten_tests_pane_report_and_csv_agree() {
    let mut test = Test::of_list(List::Ten);
    test.readings = Some(ten_readings());
    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let pane = table_in(test.readings_so_far(), Kind::Positions, test.order());
    let report = report_text(&test, &about, false, None).expect("a Positions Test reports");
    let csv = export_text(&test, &about, ',');
    // The pane: the ten, the 45° stops in the Average (about +7.5, the
    // six's about +6.5), out of vertical less horizontal (about
    // (5 + 7 + 9 + 11) / 4 less (3 + 4) / 2 = +4.5).
    assert_eq!(pane.rows.len(), 10);
    assert_eq!(pane.largest_label, "Largest Difference over 10 stops");
    let [mean, ld, dvh] =
        [pane.mean_rate, pane.largest_difference, pane.dvh_rate].map(|v| v.expect("all ten read"));
    assert!(
        (mean - 7.5).abs() < 0.05 && (dvh - 4.5).abs() < 0.05,
        "{mean} {dvh}"
    );
    // Every row in both.
    for p in TEN_ORDER {
        let label = p.core().label_in(Default::default());
        assert!(report.contains(&label) && csv.contains(&label), "{label}");
    }
    // The same figures and row name in both.
    let line = |text: &str, start: &str| {
        text.lines()
            .find(|l| l.starts_with(start))
            .unwrap_or_default()
            .to_string()
    };
    let one = |v: f64| format!("{v:.1}");
    assert!(
        line(&report, "Average").contains(&format!("+{}", one(mean))),
        "{report}"
    );
    assert!(line(&report, "Largest Difference over 10 stops").contains(&one(ld)));
    assert!(line(&report, "Vertical less horizontal rate").contains(&format!("+{}", one(dvh))));
    assert!(csv.contains(&format!("\nAverage,{},", one(mean))), "{csv}");
    assert!(csv.contains(&format!("\nLargest Difference over 10 stops,{},", one(ld))));
    assert!(csv.contains(&format!(
        "\nVertical less horizontal rate (s/d),{}\n",
        one(dvh)
    )));
}

/// With nothing set up, the pane names the list the next test runs: the
/// menu's, or the loaded full-wind results' (Walter 195 on #3091).
#[test]
fn the_pane_names_the_list_the_next_test_runs() {
    let none = (false, false, false);
    assert_eq!(
        about_text_for(None, None, none, (List::Ten, "Dial Up")),
        "New Test leads you through the ten positions."
    );
    assert_eq!(
        about_text_for(None, None, none, (List::Six, "Dial Up")),
        "New Test leads you through the six positions."
    );
    let mut t = Test::of_list(List::Ten);
    t.readings = Some(ten_readings());
    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let full = t.kept(&about).expect("a Positions Test keeps its results");
    assert_eq!(
        about_text_for(None, Some(&full), none, (List::Six, "Dial Up")),
        "Start Test runs the ten positions again and sets them against these results."
    );
}

/// The last step's title names the test's own list (Hugh 159 on #3091).
#[test]
fn the_last_step_names_the_tests_list() {
    for (list, want) in [
        (List::Six, "All six positions measured"),
        (List::Ten, "All ten positions measured"),
    ] {
        let t = Test::of_list(list);
        let last = t.order().len() - 1;
        assert_eq!(turn_title(&t, last), want);
    }
}

/// A My List test's charts draw its table's Average (Norm 203 on #3150):
/// a list of DU, 3 Down and 1:30 Down (Hour Down; a 45° stop). The
/// Rate chart's Average line is the table's Average, and no Vertical or
/// Horizontal line is drawn, the list holding neither group whole.
#[test]
fn a_my_list_tests_charts_draw_its_tables_average() {
    use session::Position as P;
    let lists = [vec![P::CH, P::H9, P::H7h30]];
    for list in lists {
        let stops: Vec<Stop> = list.iter().map(|&p| p.into()).collect();
        let mut test = Test::of_stops(&stops).expect("a list of positions runs");
        let readings: Vec<Reading> = six_readings()
            .into_iter()
            .zip(&list)
            .enumerate()
            .map(|(i, (mut r, &p))| {
                r.position = p;
                r.label = p.code().into();
                let shift = [-60.0, -85.0, -50.0, -72.0][i];
                r.measurement.rate_s_per_day = r.measurement.rate_s_per_day.map(|v| v + shift);
                r
            })
            .collect();
        test.readings = Some(readings);
        let table = table_in(test.readings_so_far(), Kind::Positions, test.order());
        let body = Body {
            test: Some(&test),
            phase: Some(Phase::Finished),
            earlier: None,
            saved: None,
            cards: None,
            free: None,
            marks: None,
            live: None,
            watch: true,
            note: None,
            card: "",
            ready: false,
            list: List::Picked,
            first: "",
            temperature: None,
        };
        let lines = body.lines([true; 3]);
        let rate = &lines[0];
        let avg: Vec<(&str, f64)> = rate.averages.iter().map(|a| (a.name, a.value)).collect();
        let mean = table.mean_rate.expect("the table's Average");
        assert_eq!(avg, [("Average", mean)], "{list:?}");
        let six_mean =
            session::sourced_indices(None, &text_report::figures(test.readings_so_far()))
                .x
                .expect("two of the six read");
        assert!(
            (mean - six_mean).abs() > 1.0,
            "the list's own Average: {list:?}"
        );
        assert_eq!(rate.lanes.len(), list.len(), "{list:?}");
    }
}

/// An opened 24 hour half of a My List test draws its saved table's
/// Average (Norm 203 on #3150), through the pane's saved arm (Vernon
/// 292's mutant M10 on #3151): DU, 3 Down and 1:30 Down, no group whole, so the
/// Average alone, over all three.
#[test]
fn an_opened_my_list_halfs_charts_draw_its_tables_average() {
    use session::Position as P;
    let list = [P::CH, P::H9, P::H7h30];
    let stops: Vec<Stop> = list.iter().map(|&p| p.into()).collect();
    let read = |shift: f64| -> Vec<Reading> {
        six_readings()
            .into_iter()
            .zip(&list)
            .enumerate()
            .map(|(i, (mut r, &p))| {
                r.position = p;
                r.label = p.code().into();
                let off = [-60.0, -85.0, -50.0][i] + shift;
                r.measurement.rate_s_per_day = r.measurement.rate_s_per_day.map(|v| v + off);
                r
            })
            .collect()
    };
    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
        unread: Vec::new(),
        temperature: Default::default(),
    };
    let mut full = Test::of_stops(&stops).expect("a list of positions runs");
    full.readings = Some(read(0.0));
    let mut half = Test::after(full.kept(&about).expect("kept"));
    half.readings = Some(read(-4.0));
    let saved = half.kept(&about).expect("the half kept");
    assert!(saved.against.is_some(), "a 24 hour half");
    let mean = kept_table(&saved).mean_rate.expect("the table's Average");
    let body = Body {
        test: None,
        phase: None,
        earlier: None,
        saved: Some(&saved),
        cards: None,
        free: None,
        marks: None,
        live: None,
        watch: true,
        note: None,
        card: "",
        ready: false,
        list: List::Picked,
        first: "",
        temperature: None,
    };
    let lines = body.lines([true; 3]);
    let avg: Vec<(&str, f64)> = lines[0]
        .averages
        .iter()
        .map(|a| (a.name, a.value))
        .collect();
    assert_eq!(avg, [("Average", mean)]);
    let figs = kept_figures(&saved);
    let of_three = figs.iter().filter_map(|f| f.1).sum::<f64>() / 3.0;
    assert!((mean - of_three).abs() < 1e-9, "over all three: {mean}");
}

/// A reading the stand flagged stays flagged in the test's saved results
/// (#3053, Felix 60): its row keeps core's note, the others none; read
/// back, the saved table shows it, and so does the Full Wind table of the
/// 24 hour half set against it. A file saved before reads with none.
#[test]
fn a_flagged_reading_stays_flagged_in_its_saved_results_and_the_24_hour_half() {
    let (settle, measure) = (2.0, 20.0);
    let each = settle + measure;
    let cfg = SynthConfig {
        duration_s: each * 6.0 + 1.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut live = LiveAnalyzer::new(48000, LiveConfig::default());
    for b in audio.samples.chunks(4800) {
        live.push(b);
    }
    let log = crate::steady::log_of(&live).expect("beat rate");
    let note = "Dial Down (DD): the stand moved 2.5° while this position was measured, \
                more than the 1° a reading allows.";
    let mut t = Test::new().timed(settle, measure);
    t.tick(0.0);
    for i in 1..=6 {
        assert_eq!(t.tick(each * i as f64), Phase::Turn);
        t.read_new(&log, None, &[], live.settled_s());
        t.advance(each * i as f64);
        if i == 2 {
            t.note_stand(
                1,
                Fault::Moved {
                    deg: 2.5,
                    allowed_deg: 1.0,
                },
            );
        }
    }
    t.finish(&log, None, &[]);
    let about = About {
        watch: "Test Watch".into(),
        ..About::default()
    };
    let full = t.kept(&about).unwrap();
    let kept: Vec<usize> = (full.positions.iter().map(|k| k.stand_notes.len())).collect();
    assert_eq!(kept, [0, 1, 0, 0, 0, 0]);
    let text = full.to_json();
    assert_eq!(text.matches("\"stand_notes\"").count(), 1, "{text}");
    let full = FullWind::from_json(&text).unwrap();
    assert!(kept_table(&full).notes.iter().any(|n| n == note));
    // The 24 hour half's Full Wind table, set against it, says so too.
    let later = Test::after(full.clone());
    let against = &later.full.as_ref().unwrap().0;
    let order: Vec<session::Position> = later.order().iter().map(|p| p.core()).collect();
    assert!(kept_table_in(against, &order)
        .notes
        .iter()
        .any(|n| n == note));
    // A file saved before #3191 keeps the finished words, and one saved
    // before the note was kept reads with none.
    let mut older: serde_json::Value = serde_json::from_str(&text).unwrap();
    let row = older["positions"][1].as_object_mut().unwrap();
    row.remove("stand_notes");
    row.insert("stand_note".into(), "DD moved".into());
    let older = FullWind::from_json(&older.to_string()).unwrap();
    assert_eq!(kept_notes(&older), ["DD moved"]);
    let mut old: serde_json::Value = serde_json::from_str(&text).unwrap();
    for row in old["positions"].as_array_mut().unwrap() {
        row.as_object_mut().unwrap().remove("stand_notes");
    }
    let old = FullWind::from_json(&old.to_string()).unwrap();
    assert!(kept_notes(&old).is_empty());
}

/// Norm 249 on #3292 (ruling test 9): a second E-STOP inside All
/// Clear's settle is one held stretch, owed once. Settle 10 s, Measure
/// 60 s: measuring from 10 s, held 30 to 60 s, held again 55 to 80 s.
#[test]
fn a_second_e_stop_in_all_clears_settle_is_owed_once() {
    let mut t = Test::new().timed(10.0, 60.0);
    assert_eq!(t.tick(0.0), Phase::Settling(10.0));
    assert_eq!(t.tick(30.0), Phase::Measuring(20.0));
    t.hold(30.0);
    t.unhold(60.0);
    t.hold(55.0);
    t.unhold(80.0);
    assert_eq!(t.tick(80.0), Phase::Measuring(20.0), "the time left kept");
    assert!(matches!(t.tick(119.9), Phase::Measuring(_)));
    assert_eq!(t.tick(120.1), Phase::Turn);
    assert_eq!(t.stretches()[0].1..t.stretches()[0].2, 10.0..120.0);
}

/// Norm 249 on #3292: held while settling, the test measures from the
/// end of All Clear's settle, its own settle cut short not owed again,
/// as a cycled visit's. Settle 20 s: held 5 s in, All Clear at 30 s.
#[test]
fn a_test_held_while_settling_measures_from_all_clears_settle() {
    let mut t = Test::new().timed(20.0, 60.0);
    assert_eq!(t.tick(0.0), Phase::Settling(20.0));
    t.hold(5.0);
    assert_eq!(t.tick(20.0), Phase::Held);
    t.unhold(50.0);
    assert_eq!(t.tick(40.0), Phase::Settling(10.0));
    assert_eq!(t.tick(50.0), Phase::Measuring(0.0));
    assert_eq!(t.tick(70.0), Phase::Measuring(20.0));
    assert_eq!(t.tick(110.1), Phase::Turn);
}

/// Vernon 362 on #3292: held, no settle counts down, and a stop lets the
/// hold go.
#[test]
fn a_held_test_counts_no_settle_and_a_stop_lets_it_go() {
    let mut t = Test::new().timed(20.0, 60.0);
    t.tick(0.0);
    t.hold(5.0);
    assert_eq!(t.settling_left(15.0), None);
    let mut t = Test::new().timed(20.0, 60.0);
    t.tick(0.0);
    t.tick(30.0);
    t.hold(35.0);
    t.stop(50.0);
    assert!(!t.is_held());
}

/// Vernon 388 on #3351: an E-STOP part way through a position, All Clear
/// settled, then a Set Up that changed the stand in the same position.
/// The earlier hold folds into the restart: the position measures its
/// whole 60 s from the second settle's end, nothing before it counted.
/// Settle 10 s: measuring from 10 s, held 20 to 30 s, then Set Up at 40 s
/// settled to 70 s.
#[test]
fn an_e_stop_then_a_changed_set_up_measures_the_position_whole_from_the_last_settle() {
    let mut t = Test::new().timed(10.0, 60.0);
    assert_eq!(t.tick(0.0), Phase::Settling(10.0));
    assert_eq!(t.tick(20.0), Phase::Measuring(10.0));
    t.hold(20.0);
    t.unhold(30.0);
    assert_eq!(t.tick(40.0), Phase::Measuring(20.0));
    t.hold(40.0);
    assert_eq!(t.hold_whole(), Some(10.0));
    t.unhold(70.0);
    assert_eq!(
        t.tick(70.0),
        Phase::Measuring(0.0),
        "nothing kept from before"
    );
    assert!(matches!(t.tick(129.9), Phase::Measuring(_)));
    assert_eq!(t.tick(130.1), Phase::Turn);
    assert_eq!(t.stretches()[0].1..t.stretches()[0].2, 10.0..130.0);
}

/// A Complication Test opened with its take is drawn by the take's own
/// times, never the app's: its start, settling and stretch, with no
/// settling where the take kept no marks (#3904).
#[test]
fn a_saved_complication_test_has_the_takes_own_times() {
    let spans = [(15.0, 35.0), (45.0, 65.0), (75.0, 95.0)];
    let times = |marks| {
        let t = Test::saved_complication(Position::DialUp, &spans, marks).unwrap();
        (t.began_s(), t.settle_s, t.measure_s)
    };
    assert_eq!(times((Some(2.0), Some(5.0))), (Some(2.0), 5.0, 20.0));
    assert_eq!(times((None, None)), (Some(15.0), 0.0, 20.0));
}

/// A plan's position waits for the stand's read-back once measured: until
/// it comes the test doesn't move on or end, and stopped meanwhile that
/// position has no figure (#3855). One by hand waits for nothing.
#[test]
fn a_plans_position_stands_only_once_read_back() {
    let measured = |unattended: bool| {
        let mut t = Test::new().timed(0.5, 2.0);
        t.unattended = unattended;
        t.tick(0.0);
        (t.tick(2.6), t)
    };
    assert_eq!(measured(false).0, Phase::Turn);
    let (phase, mut t) = measured(true);
    assert_eq!(phase, Phase::Moving);
    assert_eq!(t.tick(2.7), Phase::Moving);
    t.read_back();
    assert_eq!(t.tick(2.8), Phase::Turn);
    t.stop(2.9);
    assert_eq!(t.stretches().len(), 1);
    let mut t = measured(true).1;
    t.stop(2.7);
    assert_eq!(t.stretches().len(), 0, "never read back");
    let not_used = t.unused(2.7).into_iter().find(|u| u.2 == NOT_USED);
    assert_eq!(not_used, Some((0.5, 2.7, NOT_USED)));
    // Turning back to it reads as a turn, not as the person's Pause.
    for (unattended, turning) in [(true, Phase::Moving), (false, Phase::Paused)] {
        let mut t = measured(unattended).1;
        t.pause(2.7);
        assert_eq!(t.tick(2.8), Phase::Paused);
        t.stand_moving = true;
        assert_eq!(t.tick(2.9), turning);
    }
}
