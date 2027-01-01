use super::*;

/// A test holds the rate under which the watch was heard last
/// (`power_reserve::TestRate`): a first lock on noise gives way to the
/// watch, and a later lock on noise or no lock doesn't move it (#2496,
/// #1617, #1394; Trevor 101 on #2527).
#[test]
fn a_test_holds_the_rate_the_watch_is_heard_at() {
    // 32 s of clicks under a 72,000 lock, then the watch at 28,800.
    let mut b = beats(0.0, 32.0, 0.05);
    b.extend(beats(32.0, 732.0, 0.125));
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    let steps = [
        (Some(72_000), 30.0, 72_000),
        (Some(28_800), 100.0, 28_800),
        (None, 400.0, 28_800),
        (Some(72_000), 731.0, 28_800),
    ];
    for (lock, at, want) in steps {
        let upto = &b[..b.partition_point(|x| x.time <= at)];
        assert_eq!(t.hold_bph(upto, lock), Some(want), "at {at} s");
        assert_eq!(t.bph, Some(want), "at {at} s");
    }
    // The stop is told by the watch's own rate 8 s into it (Norm 262 on
    // #4081).
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    for (lock, at) in [(72_000, 30.0), (28_800, 40.0)] {
        t.hold_bph(&b[..b.partition_point(|x| x.time <= at)], Some(lock));
    }
    assert_eq!((t.bph, t.run_beat_s()), (Some(72_000), 0.125));
}

fn beats(from: f64, to: f64, step: f64) -> Vec<Beat> {
    let n = ((to - from) / step).round() as i64;
    (0..n)
        .map(|i| Beat {
            index: i,
            time: from + i as f64 * step,
            quality: 1.0,
        })
        .collect()
}

#[test]
fn a_run_ends_ten_minutes_after_the_last_beat_and_keeps_its_results() {
    let step = 0.125;
    // Beats before the test started don't count.
    let mut b = beats(0.0, 50.0, step);
    b.extend(beats(100.0, 4000.0, step));
    let mut t = Test::new(
        Position::CrownLeft,
        false,
        "2026-10-22T09:15:00Z".into(),
        90.0,
    );
    assert_eq!(t.update(&b, step, 4100.0), None);
    assert!(t.running());
    let last = 4000.0 - step;
    assert_eq!(t.update(&b, step, last + 600.0), Some(Ending::Stopped));
    assert!(!t.running());
    assert!((t.run_so_far_s() - (last - 100.0)).abs() < 1e-9);
    let r = t.finish(|s| s).unwrap();
    assert_eq!(r.position, "CL");
    assert!(!r.sound_kept);
    assert!((r.first_beat_s - 100.0).abs() < 1e-9);
    // Nothing moves once it has ended.
    assert_eq!(t.update(&b, step, 1e6), None);
}

/// Beats that keep no time, as a microphone's own clicks give after the
/// watch stops, end the test at the last beat in time (#4738).
#[test]
fn beats_that_keep_no_time_end_the_test() {
    let step = 0.125;
    let mut b = beats(0.0, 1050.0, step);
    for b in &mut b[2800..] {
        b.time += step * 0.4 * (((b.index * 37) % 64) as f64 / 64.0 - 0.5);
    }
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.over(&vec![1.0; 210].into());
    assert_eq!(t.update(&b, step, 1050.0), Some(Ending::Stopped));
    assert!((t.run_so_far_s() - 350.0).abs() < 5.0);
    // Its saved sound, read again, is never cut so.
    t.read_at(&b, Some(28_800), &[]);
    assert!(t.run_so_far_s() > 1049.0);
}

/// Noise louder than the watch was heard over may hide it, so its time counts
/// towards no stop, and a stop found once it goes says so (#4750).
#[test]
fn a_silence_under_noise_is_no_stop() {
    let step = 0.125;
    let b = beats(0.0, 400.0, step);
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    let floors = |to: usize| -> std::sync::Arc<Vec<f32>> {
        let fan = |i| if (80..240).contains(&i) { 3.0 } else { 1.0 };
        (0..to).map(fan).collect::<Vec<f32>>().into()
    };
    t.over(&floors(240));
    assert_eq!(t.update(&b, step, 1200.0), None);
    t.over(&floors(361));
    assert_eq!(t.update(&b, step, 1800.0), None);
    assert_eq!(t.update(&b, step, 1810.0), Some(Ending::StoppedUnderNoise));
    let r = t.finish(|s| s).unwrap().clone();
    assert_eq!(r.ending, Ending::StoppedUnderNoise);
    assert_eq!(
        r.ending_text(),
        "No beat heard, but noise may have hidden the watch for 13 min 25 s"
    );
    // Read again at a beat rate set since, it still says so.
    t.read_at(&b, Some(28_800), &[]);
    assert_eq!(t.finish(|s| s).unwrap().ending_text(), r.ending_text());
}

/// Noise over the watch taken for beats once it stopped: the test ends at the
/// watch's own last beat (#4776), its title counting no stop on the way
/// (#4777), and read again at another beat rate and back it says the same.
#[test]
fn beats_heard_in_noise_after_the_stop_are_not_the_watchs() {
    let step = 0.125;
    let mut b = beats(0.0, 400.0, step);
    for from in [440.0, 560.0] {
        let mut noise = beats(from, from + 60.0, step);
        for b in &mut noise {
            b.time += step * 0.4 * (((b.index * 37) % 64) as f64 / 64.0 - 0.5);
        }
        b.extend(noise);
    }
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    let fan = |i| if (80..123).contains(&i) { 3.0 } else { 1.0 };
    t.over(&(0..260).map(fan).collect::<Vec<f32>>().into());
    assert_eq!(t.update(&b, step, 1200.0), None);
    let ending = Some(Ending::StoppedUnderNoise);
    let said = |t: &mut Test| {
        let r = t.finish(|s| s).unwrap().clone();
        assert!((r.run_s - 400.0).abs() < 0.2, "{}", r.run_s);
        (r.ending_text(), run_title(t))
    };
    assert_eq!(t.update(&b, step, 1240.0), ending);
    let first = said(&mut t);
    assert_eq!(
        first.1,
        "Ran at least 6 min 39 s \u{b7} No beat heard, with noise"
    );
    t.read_at(&b, Some(36_000), &[]);
    t.read_at(&b, Some(28_800), &[]);
    assert_eq!(said(&mut t), first);
}

/// In a run a stand turns, a silence noise covers is no stop, but its visit
/// wasn't heard throughout: the next turn is due as the watch is back, and no
/// round takes the visit in, as it runs and from the file it keeps
/// (Vernon 424 and Norm 268 on #4777).
#[test]
fn a_visit_noise_hid_the_watch_in_is_not_whole() {
    use power_reserve::cycle::{Cycle, Next};
    use timegrapher_core::{plan::until, session::Position as Core};
    let step = 0.125;
    let mut b = beats(0.0, 820.0, step);
    b.extend(beats(1000.0, 1500.0, step));
    b.extend(beats(1800.0, 2500.0, step));
    let heard_to = |s: f64| &b[..b.partition_point(|b| b.time < s)];
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    let loud = |i| (164..199).contains(&i) || (300..359).contains(&i);
    let fan = |i| if loud(i) { 3.0 } else { 1.0 };
    t.over(&(0..520).map(fan).collect::<Vec<f32>>().into());
    let mut c = Cycle::start(&[Core::CH, Core::H9], 20.0, 600.0, 0.0).unwrap();
    c.turned(620.0, 623.0);
    t.update(heard_to(990.0), step, 990.0);
    assert_eq!(c.next(&t.heard, 990.0, step), Next::Held);
    t.update(heard_to(1012.0), step, 1012.0);
    assert_eq!(c.next(&t.heard, 1012.0, step), Next::Turn(Core::CH));
    c.turned(1012.0, 1015.0);
    // Held past its time, this one is as long as a whole visit.
    c.turned(1812.0, 1815.0);
    c.turned(2435.0, 2438.0);
    t.update(&b, step, 2500.0);
    let whole = |spans: Vec<until::Span>| spans.iter().map(|s| s.whole).collect::<Vec<_>>();
    let live = whole(t.heard.spans(c.visits(), 2, 600.0, 2500.0));
    assert_eq!(live, [true, false, false, true]);
    t.cycle = Some(c);
    t.stop();
    let kept = Results::from_json(&t.finish(|s| s).unwrap().to_json()).unwrap();
    assert_eq!(kept.pauses, []);
    let c = kept.cycle.unwrap();
    assert_eq!(c.pause_positions, []);
    let hidden = until::spans(&c.visits, 2, 600.0, &c.hidden, 2500.0);
    assert_eq!(whole(hidden), live);
}

/// #2502: the app writes a test's ending by core's one rule
/// (`power_reserve::confirmed`), so a stop the beats it keeps don't
/// show is written as not confirmed, and a real one as a stop.
#[test]
fn a_stop_the_kept_beats_dont_show_is_not_confirmed() {
    let step = 0.125;
    let b = beats(0.0, 1000.0, step);
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&b, step, 1000.0);
    t.ending = Some(Ending::Stopped);
    let r = t.finish(|s| s).unwrap();
    assert_eq!(r.ending, Ending::StopNotConfirmed);
    assert_eq!(t.ending, Some(Ending::StopNotConfirmed));
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    let last = 1000.0 - step;
    assert_eq!(t.update(&b, step, last + 600.0), Some(Ending::Stopped));
    assert_eq!(t.finish(|s| s).unwrap().ending, Ending::Stopped);
}

#[test]
fn stopped_by_hand_or_at_the_limit() {
    let step = 0.2;
    let b = beats(0.0, 1000.0, step);
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&b, step, 1000.0);
    t.stop();
    assert_eq!(t.finish(|s| s).unwrap().ending, Ending::ByHand);
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    let far = beats(power_reserve::LIMIT_S - 10.0, power_reserve::LIMIT_S, step);
    let all: Vec<Beat> = b.into_iter().chain(far).collect();
    assert_eq!(
        t.update(&all, step, power_reserve::LIMIT_S),
        Some(Ending::Limit)
    );
    assert_eq!(gb(bytes_needed(48_000)), "27.6 GB");
    // A 24-bit microphone's sound is kept at 16 bits too.
    assert_eq!(bytes_per_hour(48_000), 48_000 * 2 * 3600);
    assert!(free_bytes(&std::env::temp_dir()).is_some_and(|b| b > 0));
}

#[test]
fn the_results_copy_as_a_table() {
    let mut t = Test::new(Position::DialUp, true, "2026-10-22T16:15:00Z".into(), 0.0);
    t.update(&beats(0.0, 100.0, 0.2), 0.2, 100.0);
    t.stop();
    let mut r = t.finish(|s| s).unwrap().clone();
    r.hours = vec![power_reserve::Hour {
        hour: 0,
        start_s: None,
        mean_of: None,
        span_s: 99.8,
        rate_s_per_day: Some(4.25),
        amplitude_deg: Some(281.4),
        beat_error_ms: Some(-0.4),
        beat_error_source: None,
        rate_se: None,
        amplitude_se: None,
        beat_error_se: None,
        temperature_c: None,
        caveats: Vec::new(),
        read_s: 90.0,
        bph: Some(28_800),
    }];
    let text = results_text(&r, "Pepsi, 1972", ',');
    assert!(text.starts_with("Watch,\"Pepsi, 1972\"\n"), "{text}");
    assert!(
        text.contains("Ended,Stopped by hand while the watch still ran"),
        "{text}"
    );
    assert!(
        // Beat error as its size, as every text gives it, and where it
        // came from: empty, as none is recorded for this hour; then
        // its BE Angle, 0.40 ms at 281° on 28,800 bph, to two
        // significant figures.
        text.ends_with("0,100,4.2,281,0.40,,1.4,90\n")
            || text.ends_with("0,100,4.3,281,0.40,,1.4,90\n"),
        "{text}"
    );
    // A co-axial's hours say once that its amplitudes are estimates.
    let said = timegrapher_core::measure::COAXIAL_ESTIMATE_LONG;
    assert!(!text.contains(said), "{text}");
    let mut coaxial = r.clone();
    coaxial.hours[0].caveats = vec![timegrapher_core::measure::Caveat::CoaxialEstimate];
    coaxial.hours.push(coaxial.hours[0].clone());
    let text = results_text(&coaxial, "Pepsi", ',');
    assert_eq!(text.matches(said).count(), 1, "{text}");
    // Whole seconds, as the run's own words count them: 99.8 s is
    // "1 min 39 s", never a second over.
    assert_eq!(hour_label(&r.hours[0]), "0–0.1 h");
    assert_eq!(
        part_hour_hover(&r.hours[0]).map(|h| h.0).as_deref(),
        Some("A part hour: 1:39 past 0 h")
    );
    // A run ending 22 min into its 47th hour reads "46–46.4 h"; one
    // ending a minute short of 47 h is never "46–47.0 h".
    let mut part = r.hours[0].clone();
    part.hour = 46;
    for (span, label) in [
        (1320.0, "46–46.4 h"),
        (3540.0, "46–46.9 h"),
        (60.0, "46–46.1 h"),
    ] {
        part.span_s = span;
        assert_eq!(hour_label(&part), label);
    }
}

#[test]
fn a_watch_name_with_a_quote_or_a_tab_keeps_its_column() {
    // The table's fields are quoted by core `csv::field`, as the
    // Positions Test's are: a quote is doubled, and a tab is quoted
    // where tabs split the columns (the clipboard).
    let r = finished_run(1).results.unwrap();
    let csv = results_text(&r, "Dad's \"Pepsi\"", ',');
    assert!(csv.starts_with("Watch,\"Dad's \"\"Pepsi\"\"\"\n"), "{csv}");
    let tsv = results_text(&r, "Pepsi\t1972", '\t');
    assert!(tsv.starts_with("Watch\t\"Pepsi\t1972\"\n"), "{tsv}");
}

/// The run line's hover says only what is true of the take now: kept
/// with its sound, or with its beats and readings alone, never that a
/// sound was deleted, as Analysis Only saves none (#4713).
#[test]
fn the_run_lines_hover_says_how_the_take_is_kept() {
    let name = "2026-10-25 23.17 Power Reserve";
    assert_eq!(
        kept_words(name, false),
        "Kept as \"2026-10-25 23.17 Power Reserve\". Every pane reads it like any other take"
    );
    assert_eq!(
        kept_words(name, true),
        "Kept as \"2026-10-25 23.17 Power Reserve\", with its beats and readings only, \
         without sound. Every pane reads it like any other take"
    );
}

/// A run recorded with Analysis Only that the app stopped in says what is
/// kept of it: never that its sound is being deleted, as none was saved
/// (#3617).
#[test]
fn a_run_cut_short_with_analysis_only_says_what_is_kept() {
    use timegrapher_core::checkpoint;
    let take = std::env::temp_dir().join(format!("tg-reserve-cut-{}", std::process::id()));
    let mut t = finished_run(3);
    (t.keep_sound, t.saved) = (false, Some(take.clone()));
    let cut = |t: &Test| {
        let hours = t.results.as_ref().unwrap().hours.clone();
        let info = info_lines(t, "Pepsi", &hours).join(" ");
        assert!(!info.contains("deleted"), "{info}");
        assert_ne!(info.contains("Kept as"), info.contains("without sound"));
        info.contains("without sound")
    };
    std::fs::create_dir_all(take.join(checkpoint::DIR)).unwrap();
    assert!(!cut(&t), "no analysis there: not said to be without sound");
    std::fs::write(take.join(checkpoint::DIR).join(checkpoint::HEADER), "{}").unwrap();
    assert!(cut(&t));
    let _ = std::fs::remove_dir_all(&take);
}

/// The last hours of a run-down, heard but too irregular for a
/// regular beat, say so in the Rate column and every dash's hover,
/// not dashes alone (#1967, the v1.1 shakedown).
#[test]
fn an_hour_heard_with_no_regular_beat_says_so() {
    use timegrapher_core::measure::{Caveat, NoWatchReason, NO_WATCH_TITLE};
    let mut t = finished_run(3);
    if let Some(r) = t.results.as_mut() {
        let h = &mut r.hours[2];
        h.rate_s_per_day = None;
        h.amplitude_deg = None;
        h.beat_error_ms = None;
        h.caveats = vec![Caveat::NoWatch {
            reason: NoWatchReason::Scatter,
        }];
    }
    let hours = t.results.unwrap().hours;
    let rows = hour_rows(&hours);
    assert_ne!(rows[1][1].0, NO_WATCH_TITLE, "an hour read is read");
    let last = &rows[2];
    assert_eq!(last[1].0, NO_WATCH_TITLE);
    for c in &last[1..5] {
        let why = &c.1.as_ref().expect("a hover").0;
        assert!(why.starts_with("No regular beat found"), "{why}");
        assert!(why.contains("no rate, amplitude or beat error"), "{why}");
    }
    assert_ne!(last[5].0, "–", "its Read (%) stays");
}

/// A run's hours whose beat error came from the drop: in the table
/// that hour's beat error alone is dimmed and its hover says so, and
/// its CSV row alone says "drop"; figures are written by core's rule,
/// a rate that rounds to zero never "-0.0" (#1056).
#[test]
fn an_hour_from_the_drop_is_marked_and_says_so() {
    use timegrapher_core::session::BeatErrorSource;
    let mut t = finished_run(3);
    if let Some(r) = t.results.as_mut() {
        for h in &mut r.hours {
            h.beat_error_source = Some(BeatErrorSource::Unlock);
            h.rate_s_per_day = Some(-0.04);
        }
        r.hours[1].beat_error_source = Some(BeatErrorSource::Drop);
        r.hours[1].beat_error_ms = Some(-0.47);
    }
    let r = t.results.clone().unwrap();
    let csv = results_text(&r, "Pepsi", ',');
    let rows: Vec<&str> = csv
        .lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    assert_eq!(rows.len(), 3, "{csv}");
    assert!(rows[0].ends_with(",0.0,281,0.40,unlock,1.4,3500"), "{csv}");
    assert!(rows[1].ends_with(",0.0,281,0.47,drop,1.7,3500"), "{csv}");
    assert!(!csv.contains("-0.0"), "{csv}");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut ink = (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT);
    let mut cells = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ink = (theme::pal(ui).text, theme::pal(ui).text_secondary);
                pane(
                    ui,
                    Some(&t),
                    None,
                    ("Position", "Pepsi"),
                    true,
                    (false, [false; 4]),
                );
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
    let colour =
        |text: &str| -> Vec<_> { cells.iter().filter(|c| c.0 == text).map(|c| c.1).collect() };
    assert_eq!(colour("0.47"), vec![Some(ink.1)], "{cells:?}");
    assert_eq!(colour("0.40"), vec![Some(ink.0); 2], "{cells:?}");
    // The rate written as the app writes a rate: zero takes no sign.
    assert_eq!(colour("0.0").len(), 3, "{cells:?}");
    // The dimming's key is in the Info panel, not over the table
    // (#1528): drawn only with the panel open.
    let key = "Grey beat errors: from the drop, or source not recorded.";
    assert!(colour(key).is_empty(), "{cells:?}");
    let open = drawn_texts(&ctx, &t, true);
    assert_eq!(
        open.iter()
            .filter(|c| c.0 == key)
            .map(|c| c.1)
            .collect::<Vec<_>>(),
        vec![Some(ink.1)],
        "{open:?}"
    );
}

/// An hour whose amplitude and beat error stand on under 60% of
/// their windows (core's coverage caveats, #1429, #1439): those two
/// alone are grey, the key says what grey means, and each hover is
/// core's caveat (the beat error's after its source).
#[test]
fn thin_figures_are_grey_and_keyed() {
    use timegrapher_core::confidence::Figure;
    use timegrapher_core::measure::Caveat;
    use timegrapher_core::session::BeatErrorSource;
    let mut t = finished_run(3);
    let caveat = |reading, windows_used| Caveat::ReadingWindows {
        reading,
        windows_used,
        windows_in_span: 1800,
    };
    let (amp, be) = (
        caveat(Figure::Amplitude, 400),
        caveat(Figure::BeatError, 445),
    );
    if let Some(r) = t.results.as_mut() {
        for h in &mut r.hours {
            h.beat_error_source = Some(BeatErrorSource::Unlock);
        }
        r.hours[2].amplitude_deg = Some(262.0);
        r.hours[2].beat_error_ms = Some(5.93);
        r.hours[2].caveats = vec![amp, be];
    }
    let r = t.results.as_ref().unwrap();
    assert_eq!(thin(&r.hours[0], Figure::Amplitude), None);
    assert_eq!(thin(&r.hours[0], Figure::BeatError), None);
    assert_eq!(thin(&r.hours[2], Figure::Amplitude), amp.long(None));
    assert_eq!(thin(&r.hours[2], Figure::BeatError), be.long(None));
    assert_eq!(hour_key_text(&r.hours).as_deref(), Some(THIN_KEY));
    // No figure, nothing grey.
    let mut none = r.hours[2].clone();
    none.amplitude_deg = None;
    none.beat_error_ms = None;
    assert_eq!(thin(&none, Figure::Amplitude), None);
    assert_eq!(thin(&none, Figure::BeatError), None);
    // An hour with no beat error and no source greys nothing, so the
    // key says nothing of beat errors (Norm on #1761).
    none.beat_error_source = None;
    none.caveats.clear();
    assert_eq!(hour_key_text(std::slice::from_ref(&none)), None);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut ink = (egui::Color32::TRANSPARENT, egui::Color32::TRANSPARENT);
    let mut cells = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ink = (theme::pal(ui).text, theme::pal(ui).text_secondary);
                pane(
                    ui,
                    Some(&t),
                    None,
                    ("Position", "Pepsi"),
                    true,
                    (false, [false; 4]),
                );
            });
        });
        cells = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.job.sections.first().map(|f| f.format.color),
                )),
                _ => None,
            })
            .collect::<Vec<_>>();
    }
    let colour =
        |text: &str| -> Vec<_> { cells.iter().filter(|c| c.0 == text).map(|c| c.1).collect() };
    assert_eq!(colour("262"), vec![Some(ink.1)], "{cells:?}");
    assert_eq!(colour("281"), vec![Some(ink.0); 2], "{cells:?}");
    assert_eq!(colour("5.93"), vec![Some(ink.1)], "{cells:?}");
    assert_eq!(colour("0.40"), vec![Some(ink.0); 2], "{cells:?}");
    // Its key is in the Info panel (#1528).
    assert!(colour(THIN_KEY).is_empty(), "{cells:?}");
    let open = drawn_texts(&ctx, &t, true);
    assert_eq!(
        open.iter()
            .filter(|c| c.0 == THIN_KEY)
            .map(|c| c.1)
            .collect::<Vec<_>>(),
        vec![Some(ink.1)],
        "{open:?}"
    );
}

/// The pane's Info says once that a co-axial's hours are estimates, and a
/// lever's never (#4286).
#[test]
fn info_says_a_co_axials_amplitude_is_an_estimate() {
    let said = timegrapher_core::measure::COAXIAL_ESTIMATE_LONG;
    let mut t = finished_run(3);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let times = |t: &Test| {
        let drawn = drawn_texts(&ctx, t, true);
        drawn.iter().filter(|(l, _)| l == said).count()
    };
    assert_eq!(times(&t), 0);
    for h in &mut t.results.as_mut().unwrap().hours {
        h.caveats = vec![timegrapher_core::measure::Caveat::CoaxialEstimate];
    }
    assert_eq!(times(&t), 1);
}

/// The texts the pane draws for `t` at 900 x 900, with the Info panel
/// open (`info`) or not, and each one's colour.
fn drawn_texts(ctx: &egui::Context, t: &Test, info: bool) -> Vec<(String, Option<egui::Color32>)> {
    let mut cells = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                pane(
                    ui,
                    Some(t),
                    None,
                    ("Position", "Pepsi"),
                    true,
                    (info, [true; 4]),
                );
            });
        });
        cells = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.job.sections.first().map(|f| f.format.color),
                )),
                _ => None,
            })
            .collect();
    }
    cells
}

/// A title's hover shows over its name as well as its unit: the whole
/// cell gives it (Hugh's ruling on #1592).
#[test]
fn a_titles_hover_shows_over_its_name_and_its_unit() {
    let t = finished_run(3);
    let hint = HOUR_COLUMNS[1].2;
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let frame = |at: Option<egui::Pos2>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 900.0),
            )),
            events: at.map(egui::Event::PointerMoved).into_iter().collect(),
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                pane(
                    ui,
                    Some(&t),
                    None,
                    ("Position", "Pepsi"),
                    true,
                    (false, [true; 4]),
                );
            });
        })
    };
    let texts = |out: &egui::FullOutput| -> Vec<(String, egui::Rect)> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.rect.translate(s.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect()
    };
    let mut out = frame(None);
    for _ in 0..2 {
        out = frame(None);
    }
    let drawn = texts(&out);
    // The table's Rate title and the s/d under it: the lowest of each,
    // as the cards over the table have a Rate too.
    let lowest = |name: &str| {
        drawn
            .iter()
            .filter(|t| t.0 == name)
            .map(|t| t.1)
            .max_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap_or_else(|| panic!("no {name}: {drawn:?}"))
    };
    let (name, unit) = (lowest("Rate"), lowest("s/d"));
    assert!(unit.top() >= name.bottom() - 1.0, "{name:?} {unit:?}");
    for at in [name.center(), unit.center()] {
        let mut out = frame(Some(at));
        for _ in 0..2 {
            out = frame(None);
        }
        assert!(
            texts(&out).iter().any(|t| t.0 == hint),
            "no hover at {at:?}"
        );
    }
}

/// The run line's parts in their homes (#1528): the run and its
/// ending in short in the title, a long take's source in a grey chip,
/// and the run in full, where it's kept, the pauses and the grey keys
/// in the Info panel, in that order, drawn only with it open.
#[test]
fn the_run_line_moves_into_its_homes() {
    let mut t = finished_run(2);
    assert_eq!(run_title(&t), "Ran 31 s \u{b7} Stopped by hand");
    if let Some(r) = t.results.as_mut() {
        r.source = power_reserve::Source::LongTake;
        r.hours[1].beat_error_source = Some(timegrapher_core::session::BeatErrorSource::Drop);
        r.pauses.push(power_reserve::Pause {
            from_s: 10.0,
            to_s: 20.0,
        });
    }
    assert_eq!(
        run_title(&t),
        "Ran 31 s \u{b7} Stopped by hand \u{b7} Restarted once"
    );
    let hours = t.results.as_ref().unwrap().hours.clone();
    let lines = info_lines(&t, "Pepsi", &hours);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with("Ran 31 s in "), "{lines:?}");
    assert!(lines[0].contains("Read from a long take"), "{lines:?}");
    assert!(
        lines[1].starts_with("Beats stopped and came back 1 time "),
        "{lines:?}"
    );
    assert_eq!(lines[2], DIM_KEY_TEXT);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let shut = drawn_texts(&ctx, &t, false);
    let has = |cells: &[(String, Option<egui::Color32>)], w: &str| cells.iter().any(|c| c.0 == w);
    let chip = power_reserve::Source::LongTake.chip().unwrap();
    assert!(has(&shut, &run_title(&t)) && has(&shut, chip), "{shut:?}");
    assert!(
        !shut.iter().any(|c| c.0.starts_with("Beats stopped")),
        "{shut:?}"
    );
    let open = drawn_texts(&ctx, &t, true);
    for l in &lines {
        assert!(has(&open, l), "{l}: {open:?}");
    }
}

/// The title as a pane `w` wide draws it: how many lines, and whether it
/// is cut short.
fn title_drawn(t: &Test, w: f32) -> (usize, bool) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut found = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w, 900.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let words = ("Position", "Pepsi");
                pane(ui, Some(t), None, words, true, (false, [true; 4]));
            });
        });
        found = out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(s) if s.galley.text() == run_title(t) => {
                Some((s.galley.rows.len(), s.galley.elided))
            }
            _ => None,
        });
    }
    found.expect("the title drawn")
}

/// An ended run's title is whole in a narrow pane, on a second line: how
/// it ended is not cut off a later plan step's (Walter 297 on #4107).
/// While it runs it keeps to one line, so nothing under it moves.
#[test]
fn an_ended_runs_title_is_whole_in_a_narrow_pane() {
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.wind_s = 200.0;
    assert_eq!(title_drawn(&t, 160.0), (1, true), "running");
    let mut t = finished_run(2);
    let r = t.results.as_mut().unwrap();
    (r.wind_s, r.ending) = (200.0, power_reserve::Ending::PlanEnded);
    assert!(run_title(&t).contains(" from the wind \u{b7} Ended by its test plan"));
    assert_eq!(title_drawn(&t, 260.0), (2, false), "ended");
    assert_eq!(title_drawn(&t, 900.0), (1, false), "ended, wide");
}

/// A plan Cycle's run so far counts from the plan's wind, as its
/// results will, so its title doesn't jump as it ends (Hugh 199 on
/// #3291); a test outside a plan reads its own run, as before.
#[test]
fn a_plan_cycles_running_title_counts_from_the_wind() {
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    let beats: Vec<Beat> = (0..160)
        .map(|i| Beat {
            index: i,
            time: i as f64 * 0.2,
            quality: 1.0,
        })
        .collect();
    t.update(&beats, 0.2, 32.0);
    let own = run_title(&t);
    assert!(own.starts_with("32 s \u{b7} Running"), "{own}");
    // The Info line under it says what the title counts (Vernon 361).
    let info = info_lines(&t, "", &[]);
    assert_eq!(
        info[0],
        "Running in Dial Up (DU). The run so far, from the first beat heard to now."
    );
    t.wind_s = 24.0 * 3600.0;
    let from_wind = run_title(&t);
    assert!(
        from_wind.starts_with("24 h 00 min from the wind \u{b7} Running"),
        "{from_wind}"
    );
    let info = info_lines(&t, "", &[]);
    assert_eq!(
        info[0],
        "Running in Dial Up (DU). The power reserve so far, from the plan's full wind to now."
    );
    // Once ended, its title gives the power reserve from the wind too,
    // the figure its results keep (Vernon 361 on #3291).
    t.ending = Some(Ending::Stopped);
    let mut r = Results::of(&t.heard, Ending::Stopped, "", "DU", false, |s| s).unwrap();
    t.results = Some(r.clone());
    let own = run_title(&t);
    assert!(own.starts_with("Ran 31 s"), "{own}");
    let info = info_lines(&t, "", &[]);
    assert!(info[0].ends_with(power_reserve::RUN_MEASURED), "{info:?}");
    r.wind_s = 24.0 * 3600.0;
    t.results = Some(r);
    let from_wind = run_title(&t);
    assert!(
        from_wind.starts_with("Ran 24 h 00 min from the wind \u{b7} "),
        "{from_wind}"
    );
    // And its Info line says the figure is from the plan's wind.
    let info = info_lines(&t, "", &[]);
    assert!(
        info[0].ends_with(
            "The power reserve is from the plan's full wind to the last beat heard, in \
             true time."
        ),
        "{info:?}"
    );
}

/// A running run's title says how the beats stand: waiting for the
/// first, running, or no beat for core's pause or longer, with the
/// restarts so far; and its Info says when the run will end only
/// once the beats have gone quiet (Trevor's review of #1538).
#[test]
fn a_running_runs_title_and_info_follow_the_beats() {
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    assert!(t.running());
    assert!(
        run_title(&t).ends_with(" \u{b7} Waiting for the first beats"),
        "{}",
        run_title(&t)
    );
    let beats: Vec<Beat> = (0..160)
        .map(|i| Beat {
            index: i,
            time: i as f64 * 0.2,
            quality: 1.0,
        })
        .collect();
    t.update(&beats, 0.2, 32.0);
    assert!(t.running());
    let steady = run_title(&t);
    assert!(steady.ends_with(" \u{b7} Running"), "{steady}");
    let ends = format!(
        "The run ends after {} min with no beat.",
        power_reserve::STOP_AFTER_S / 60.0
    );
    let info = info_lines(&t, "", &[]);
    assert!(!info[0].contains(&ends), "{info:?}");
    // Quiet for the pause and more, short of the stop.
    t.now_s = 31.8 + power_reserve::PAUSE_S + 60.0;
    assert!(t.running());
    let quiet = run_title(&t);
    assert!(quiet.contains(" \u{b7} No beat for "), "{quiet}");
    let info = info_lines(&t, "", &[]);
    assert!(
        info[0].starts_with("Running in ") && info[0].ends_with(&ends),
        "{info:?}"
    );
    // Just short of the pause: still running.
    t.now_s = 31.8 + power_reserve::PAUSE_S - 1.0;
    assert!(
        run_title(&t).ends_with(" \u{b7} Running"),
        "{}",
        run_title(&t)
    );
    assert!(!info_lines(&t, "", &[])[0].contains(&ends));
    // A restart shows while it runs.
    t.heard.pauses.push(power_reserve::Pause {
        from_s: 10.0,
        to_s: 20.0,
    });
    assert!(
        run_title(&t).ends_with(" \u{b7} Running \u{b7} Restarted once"),
        "{}",
        run_title(&t)
    );
}

/// A saved run's Info says where its take is kept, in the watch or
/// in Unsorted, after the run and before the pauses and the keys; and
/// each chart is titled with its series, over it (Hugh, #1528).
#[test]
fn a_saved_runs_info_says_where_it_is_kept() {
    let mut t = finished_run(2);
    t.saved = Some(PathBuf::from("/takes/2026-11-13 08.00 Power Reserve"));
    t.results
        .as_mut()
        .unwrap()
        .pauses
        .push(power_reserve::Pause {
            from_s: 10.0,
            to_s: 20.0,
        });
    let hours = t.results.as_ref().unwrap().hours.clone();
    let lines = info_lines(&t, "Pepsi", &hours);
    // The run, where it's kept, the pauses, then the grey key: these
    // hours' beat errors have no recorded source.
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[3], DIM_KEY_TEXT);
    assert_eq!(
        lines[1],
        "Kept in Pepsi. Kept as \"2026-11-13 08.00 Power Reserve\". Every pane reads it \
         like any other take."
    );
    assert!(lines[2].starts_with("Beats stopped"), "{lines:?}");
    assert!(info_lines(&t, "", &hours)[1].starts_with("Kept in Unsorted. "));
    t.saving = true;
    assert_eq!(
        info_lines(&t, "Pepsi", &hours)[1],
        "Saving the take\u{2026}"
    );
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let drawn = drawn_texts(&ctx, &finished_run(3), false);
    // Each name twice: over its chart and over its column.
    for name in ["Rate", "Amplitude"] {
        assert_eq!(drawn.iter().filter(|c| c.0 == name).count(), 2, "{drawn:?}");
    }
}

/// An hour whose times can't belong to a real hour shows a dash in
/// Read (%), and the dash's hover says why (Walter's walk of #1084).
#[test]
fn a_dashed_share_says_why_on_hover() {
    let mut t = finished_run(2);
    if let Some(r) = t.results.as_mut() {
        r.hours[1].read_s = 3700.0;
    }
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let mut texts = Vec::new();
    let mut events = Vec::new();
    for pass in 0..5 {
        let out = ctx.run(
            egui::RawInput {
                events: std::mem::take(&mut events),
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    hour_grid(ui, (&t.results.as_ref().unwrap().hours, None), None);
                });
            },
        );
        texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.rect.translate(s.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect::<Vec<_>>();
        if pass == 1 {
            let dash = texts.iter().filter(|t| t.0 == "–").map(|t| t.1);
            let dash = dash.max_by(|a, b| a.left().total_cmp(&b.left()));
            events.push(egui::Event::PointerMoved(dash.expect("dash").center()));
        }
    }
    assert!(texts.iter().any(|t| t.0 == NO_READ_SHARE), "{texts:?}");
}

/// After a run, its charts above the table in a narrow pane take half
/// its height, never less than their least, and nothing is cut at its
/// foot: the hours' table ends inside the pane.
#[test]
fn a_finished_runs_charts_take_the_panes_height() {
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
    t.stop();
    t.finish(|s| s).unwrap();
    if let Some(r) = t.results.as_mut() {
        r.hours = (0..3)
            .map(|h| power_reserve::Hour {
                hour: h,
                start_s: None,
                mean_of: None,
                span_s: 3600.0,
                rate_s_per_day: Some(6.5),
                amplitude_deg: Some(281.0),
                beat_error_ms: Some(0.4),
                beat_error_source: None,
                rate_se: None,
                amplitude_se: None,
                beat_error_se: None,
                temperature_c: None,
                caveats: Vec::new(),
                read_s: 3500.0,
                bph: Some(28_800),
            })
            .collect();
    }
    let ctx = egui::Context::default();
    theme::install(&ctx);
    // Each "0 h" axis label's height, and the foot of the last text.
    let drawn = |h: f32| {
        let mut texts = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, h),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    pane(
                        ui,
                        Some(&t),
                        None,
                        ("Position", "Pepsi"),
                        true,
                        (false, [true; 4]),
                    );
                });
            });
            // What shows: each text inside its clip.
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => {
                        let r = t.galley.rect.translate(t.pos.to_vec2());
                        c.clip_rect
                            .intersects(r)
                            .then(|| (t.galley.text().to_string(), r))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        let zero: Vec<f32> = texts
            .iter()
            .filter(|t| t.0 == "0 h")
            .map(|t| t.1.bottom())
            .collect();
        // The hours' axis, once, under the bottom chart.
        assert_eq!(zero.len(), 1, "{texts:?}");
        // Nothing drawn starts below the pane: what doesn't fit is in
        // the table, which scrolls.
        assert!(texts.iter().all(|t| t.1.top() < h), "{texts:?}");
        let last = texts.iter().find(|t| t.0 == "2–3 h").map(|t| t.1.bottom());
        // The stack's top: the first chart's title row; the pane's
        // margin, the run line's inset.
        let top = texts
            .iter()
            .filter(|t| t.0 == "Rate")
            .map(|t| t.1.top())
            .fold(f32::INFINITY, f32::min);
        let margin = texts
            .iter()
            .find(|t| t.0.starts_with("Ran "))
            .map_or(0.0, |t| t.1.left());
        (zero[0] - top, h - margin - top, last)
    };
    // Too narrow for the charts beside the table: above it, at least
    // half the pane (Hugh on #1761), the hours' axis at the stack's
    // foot, within a point.
    let least = hour_steps::read_h(3);
    let (short, room, _) = drawn(380.0);
    assert!((short - least).abs() <= 1.0, "{short} {least} {room}");
    let (tall, room, last) = drawn(760.0);
    assert!(room / 2.0 > least, "{room} {least}");
    assert!((tall - room / 2.0).abs() <= 1.0, "{tall} {room}");
    // Room enough: the whole table shows.
    assert!(last.is_some_and(|b| b <= 760.0), "{last:?}");
}

/// A finished run in a short pane scrolls, by the wheel, to its
/// Amplitude chart and its last hour, and opens again at its top; in a
/// pane with room, its one hour's row shows whole.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn a_short_panes_run_scrolls_to_its_last_hour_and_opens_at_its_top() {
    let run = |hours: u32| {
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
        t.stop();
        t.finish(|s| s).unwrap();
        if let Some(r) = t.results.as_mut() {
            r.hours = (0..hours)
                .map(|h| power_reserve::Hour {
                    hour: h,
                    start_s: None,
                    mean_of: None,
                    span_s: 3600.0,
                    rate_s_per_day: Some(6.5),
                    amplitude_deg: Some(281.0),
                    beat_error_ms: Some(0.4),
                    beat_error_source: None,
                    rate_se: None,
                    amplitude_se: None,
                    beat_error_se: None,
                    temperature_c: None,
                    caveats: Vec::new(),
                    read_s: 3500.0,
                    bph: Some(28_800),
                })
                .collect();
        }
        t
    };
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let (w, h) = (600.0, 240.0);
    let pass = |t: Option<&Test>, h: f32, wheel: bool| {
        let at = egui::pos2(w / 2.0, h / 2.0);
        let mut events = vec![egui::Event::PointerMoved(at)];
        if wheel {
            events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -300.0),
                modifiers: Default::default(),
            });
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w, h),
            )),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(t) = t {
                    pane(
                        ui,
                        Some(t),
                        None,
                        ("Position", "Pepsi"),
                        true,
                        (false, [true; 4]),
                    );
                }
            });
        });
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => {
                    let r = s.galley.rect.translate(s.pos.to_vec2());
                    c.clip_rect
                        .contains_rect(r)
                        .then(|| (s.galley.text().to_string(), r))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let t = run(5);
    let shown = |texts: &[(String, egui::Rect)], what: &str| texts.iter().any(|t| t.0 == what);
    // The Rate chart's title row, its unit on the line under it over
    // the value axis, left of the name, at the top of what scrolls;
    // the table's titles put the unit under the name.
    let rate_scale = |texts: &[(String, egui::Rect)]| {
        texts.iter().filter(|t| t.0 == "Rate").any(|name| {
            texts.iter().any(|u| {
                u.0 == "s/d"
                    && (u.1.top() - name.1.bottom()).abs() < 4.0
                    && u.1.right() <= name.1.left()
            })
        })
    };
    let mut texts = pass(Some(&t), h, false);
    texts = pass(Some(&t), h, false).into_iter().chain(texts).collect();
    assert!(rate_scale(&texts), "the top first: {texts:?}");
    assert!(
        texts
            .iter()
            .any(|t| t.0.starts_with("Ran ") && t.0.contains(" s · ")),
        "one line of the result: {texts:?}"
    );
    assert!(!shown(&texts, "4–5 h"), "{texts:?}");
    for _ in 0..12 {
        texts = pass(Some(&t), h, true);
    }
    assert!(
        shown(&texts, "4–5 h"),
        "the last hour, scrolled to: {texts:?}"
    );
    // A pane with under 64 points left under its line: the last hour
    // still scrolls whole into it.
    let low = 84.0;
    let mut texts = Vec::new();
    for _ in 0..30 {
        texts = pass(Some(&t), low, true);
    }
    let row = texts.iter().find(|t| t.0 == "4–5 h");
    assert!(
        row.is_some_and(|r| r.1.bottom() <= low),
        "{row:?} {texts:?}"
    );
    for _ in 0..60 {
        pass(Some(&t), h, false);
    }
    // The wheel's glide spent, away a pass and back: at the top again.
    for _ in 0..60 {
        pass(Some(&t), h, false);
    }
    assert!(!rate_scale(&pass(Some(&t), h, false)));
    pass(None, h, false);
    pass(Some(&t), h, false);
    let texts = pass(Some(&t), h, false);
    assert!(rate_scale(&texts), "{texts:?}");
    // Room for it all: the one hour's row whole, nothing to scroll.
    let one = run(1);
    pass(Some(&one), 520.0, false);
    let texts = pass(Some(&one), 520.0, false);
    let row = texts
        .iter()
        .find(|t| t.0 == "0–1 h")
        .unwrap_or_else(|| panic!("{texts:?}"));
    assert!(row.1.bottom() <= 520.0, "{row:?}");
    // Its unit in the column's title (Hugh's table rules).
    assert!(
        shown(&texts, "Amplitude") && shown(&texts, "°"),
        "{texts:?}"
    );
    assert!(shown(&texts, "280") || shown(&texts, "281"), "{texts:?}");
}

/// Every chart off (#1852): the table of hours and the line stand
/// alone, no chart drawn, and the pane asks no room for charts.
#[test]
fn every_chart_off_leaves_the_table_and_line() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let t = finished_run(5);
    let texts = |shown: Shown| {
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    pane(ui, Some(&t), None, ("Position", ""), true, (false, shown));
                });
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        texts
    };
    let rates = |t: &[String]| t.iter().filter(|s| *s == "Rate").count();
    let all = texts([true; 4]);
    let none = texts([false; 4]);
    assert!(
        rates(&all) >= 2,
        "the table's heading and the chart's: {all:?}"
    );
    assert_eq!(rates(&none), 1, "the table's heading alone: {none:?}");
    assert!(none.iter().any(|s| s == "0–1 h"), "{none:?}");
    // All off, the room asked is the table's alone, under the charts'.
    let (charts, table) = (least_h(Some(&t), [true; 4]), least_h(Some(&t), [false; 4]));
    assert!(
        table.is_some_and(|table| charts.is_some_and(|c| table < c)),
        "{charts:?} {table:?}"
    );
}

/// The pane holds no more height than it shows: one line before a run,
/// and one line while it runs until its first hours are measured.
#[test]
fn the_pane_holds_no_more_than_it_shows() {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let height = |t: Option<&Test>, free: Option<(u64, u64)>| {
        let mut h = 0.0;
        let mut texts = Vec::new();
        for _ in 0..2 {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let top = ui.cursor().top();
                    pane(ui, t, free, ("Position", ""), true, (false, [true; 4]));
                    h = ui.cursor().top() - top - ui.spacing().item_spacing.y;
                });
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        (h, texts)
    };
    // Ready: the toolbar's 28 points and one line in 64.
    let (h, texts) = height(None, Some((500_000_000_000, 100_000_000_000)));
    assert!(h <= 64.0 - 28.0, "{h}");
    assert_eq!(
        texts,
        ["Wind fully, set the position on the Position card, then press Start Test."]
    );
    // Running, before its first hours are measured: one line of run
    // time and state, with the toolbar, in 64.
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
    assert!(t.running());
    let (h, texts) = height(Some(&t), None);
    assert!(h <= 64.0 - 28.0, "{h}");
    assert_eq!(texts.len(), 1, "{texts:?}");
    assert!(texts[0].starts_with("32 s · "), "{texts:?}");
    // Ended with no hours yet: its one line.
    t.stop();
    t.finish(|s| s);
    let (h, texts) = height(Some(&t), None);
    assert!(h <= 64.0 - 28.0, "{h} {texts:?}");
    assert!(texts[0].starts_with("Ran "), "{texts:?}");
}

/// While a run goes on, its hours show as they come: a row for each,
/// the hour in progress read like a finished run's last, and a chart
/// point for each whole hour only; before its first whole hour, the
/// table alone.
#[test]
fn a_running_test_shows_its_hours_so_far() {
    let hour = |h: u32, span_s: f64| power_reserve::Hour {
        hour: h,
        start_s: None,
        mean_of: None,
        span_s,
        rate_s_per_day: Some(6.5),
        amplitude_deg: Some(281.0),
        beat_error_ms: Some(0.4),
        beat_error_source: None,
        rate_se: None,
        amplitude_se: None,
        beat_error_se: None,
        temperature_c: None,
        caveats: Vec::new(),
        read_s: span_s - 100.0,
        bph: Some(28_800),
    };
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
    assert!(t.running());
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let texts = |t: &Test| {
        let mut texts = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(700.0, 700.0),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    pane(
                        ui,
                        Some(t),
                        None,
                        ("Position", "Pepsi"),
                        true,
                        (false, [true; 4]),
                    );
                });
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        texts
    };
    // The first hour filling: its row, no chart yet.
    t.so_far = vec![hour(0, 1588.0)];
    let shown = texts(&t);
    assert!(shown.iter().any(|s| s == "0–0.4 h"), "{shown:?}");
    assert!(!shown.iter().any(|s| s == "0 h"), "no chart: {shown:?}");
    // Two whole hours and the third filling: three rows, and the
    // charts reach the second hour's point only.
    t.so_far = vec![hour(0, 3600.0), hour(1, 3600.0), hour(2, 1588.0)];
    let shown = texts(&t);
    for row in ["0–1 h", "1–2 h", "2–2.4 h"] {
        assert!(shown.iter().any(|s| s == row), "{row}: {shown:?}");
    }
    assert_eq!(shown.iter().filter(|s| *s == "0 h").count(), 1, "{shown:?}");
    assert!(!shown.iter().any(|s| s == "3 h"), "{shown:?}");
    assert!(shown[0].starts_with("32 s · "), "{shown:?}");
}

/// A run stopped before its first whole hour (#1961): the table alone,
/// no chart on a scale of its one figure; a kind no hour has a figure
/// of draws no chart; and the pane asks room for its table's row,
/// which shows whole in it (#1962), running or ended.
#[test]
fn a_run_without_a_whole_hour_shows_its_table_whole_and_no_chart() {
    let part = |amplitude: Option<f64>, span_s: f64| power_reserve::Hour {
        hour: 0,
        start_s: None,
        mean_of: None,
        span_s,
        rate_s_per_day: Some(-165.2),
        amplitude_deg: amplitude,
        beat_error_ms: Some(2.45),
        beat_error_source: None,
        rate_se: None,
        amplitude_se: None,
        beat_error_se: None,
        temperature_c: None,
        caveats: Vec::new(),
        read_s: span_s - 10.0,
        bph: Some(28_800),
    };
    let ctx = egui::Context::default();
    theme::install(&ctx);
    // The texts drawn whole in a pane `h` under the toolbar.
    let texts = |t: &Test, h: f32| {
        let mut texts = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, h),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        pane(
                            ui,
                            Some(t),
                            None,
                            ("Position", ""),
                            true,
                            (false, [true; 4]),
                        );
                    });
            });
            texts = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(s) => {
                        let r = s.galley.rect.translate(s.pos.to_vec2());
                        (c.clip_rect.contains_rect(r) && r.bottom() <= h)
                            .then(|| s.galley.text().to_string())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        texts
    };
    // Running, 1:28 into its first hour.
    let mut live = Test::new(Position::DialUp, true, String::new(), 0.0);
    live.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
    live.so_far = vec![part(Some(281.0), 88.0)];
    // Ended at 2 min, no amplitude read.
    let mut ended = Test::new(Position::DialUp, true, String::new(), 0.0);
    ended.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
    ended.stop();
    ended.finish(|s| s).unwrap();
    if let Some(r) = ended.results.as_mut() {
        r.hours = vec![part(None, 120.0)];
    }
    for (t, row) in [(&live, "0–0.1 h"), (&ended, "0–0.1 h")] {
        let least = least_h(Some(t), [true; 4]).expect("room for its row");
        let shown = texts(t, least);
        assert!(
            shown.iter().any(|s| s == row),
            "{row} whole in {least}: {shown:?}"
        );
        assert!(!shown.iter().any(|s| s == "0 h"), "no chart: {shown:?}");
    }
    // Whole hours with no amplitude: the Rate and Beat Error charts,
    // no Amplitude chart; its name once, the table's title.
    let mut gap = finished_run(3);
    if let Some(r) = gap.results.as_mut() {
        for h in &mut r.hours {
            h.amplitude_deg = None;
        }
        let kinds = charted_kinds(&r.hours, [true; 4]);
        assert_eq!(kinds, [SeriesKind::Rate, SeriesKind::BeatError]);
    }
    let shown = texts(&gap, 900.0);
    assert_eq!(
        shown.iter().filter(|s| *s == "Amplitude").count(),
        1,
        "{shown:?}"
    );
    assert!(
        shown.iter().filter(|s| *s == "Rate").count() >= 2,
        "{shown:?}"
    );
}

/// The room the pane grows to as a run ends, opens or first shows
/// (Walter on #2019): the charts' only where it draws one, else its
/// line and table alone, nothing empty under them.
#[test]
fn the_pane_grows_for_charts_only_where_it_draws_one() {
    let table_alone = |h: &[power_reserve::Hour]| run_h(h, false, [false; 4]);
    let mut run = finished_run(3);
    let hours = &mut run.results.as_mut().expect("run").hours;
    assert!(run_h(hours, false, [true; 4]) > table_alone(hours));
    // No amplitude read: the Amplitude chart alone draws nothing.
    for h in hours.iter_mut() {
        h.amplitude_deg = None;
    }
    assert_eq!(
        run_h(hours, false, [false, true, false, false]),
        table_alone(hours)
    );
    // Ended inside its first hour, or running in it: no chart.
    hours.truncate(1);
    hours[0].span_s = 120.0;
    assert!(!hours[0].whole());
    assert_eq!(run_h(hours, false, [true; 4]), table_alone(hours));
    assert_eq!(run_h(hours, true, [true; 4]), table_alone(hours));
}

/// A run of half a minute charts 0 h to 1 h, each hour named once,
/// none "-0 h".
#[test]
fn a_short_runs_chart_names_each_hour_once() {
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
    t.stop();
    let mut r = t.finish(|s| s).unwrap().clone();
    r.hours = vec![power_reserve::Hour {
        hour: 0,
        start_s: None,
        mean_of: None,
        span_s: 32.0,
        rate_s_per_day: Some(7.0),
        amplitude_deg: Some(281.0),
        beat_error_ms: Some(0.4),
        beat_error_source: None,
        rate_se: None,
        amplitude_se: None,
        beat_error_se: None,
        temperature_c: None,
        caveats: Vec::new(),
        read_s: 30.0,
        bph: Some(28_800),
    }];
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut texts = Vec::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| charts(ui, &r.hours, 330.0, None));
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect::<Vec<_>>();
    }
    let hours: Vec<_> = texts.iter().filter(|t| t.ends_with(" h")).collect();
    assert!(!hours.is_empty(), "{texts:?}");
    assert!(texts.iter().all(|t| !t.starts_with("-0")), "{texts:?}");
    // Three charts on one hour axis, named under the bottom one only
    // (#1729): 0 h and 1 h once each.
    for h in ["0 h", "1 h"] {
        assert_eq!(hours.iter().filter(|t| **t == h).count(), 1, "{texts:?}");
    }
    assert_eq!(hours.len(), 2, "{texts:?}");
}

/// The charts of `hours`, all three, stacked `h` tall from the top of
/// `ui`, the hour `hover` marked.
fn charts(ui: &mut egui::Ui, hours: &[power_reserve::Hour], h: f32, hover: Option<usize>) {
    let spans: Vec<(f64, f64)> = hours
        .iter()
        .map(|h| (f64::from(h.hour), f64::from(h.hour) + h.span_s / 3600.0))
        .collect();
    let made = reserve_charts(hours, [true; 4], true);
    let refs: Vec<&hour_steps::Chart> = made.iter().collect();
    let rect = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(ui.max_rect().width(), h));
    hour_steps::stack(ui, rect, &refs, &spans, hover, |i| {
        axis_words(&hours[i], None)
    });
}

/// Whole hours at these rates, the rest of each the same.
fn whole_hours(rates: &[f64]) -> Vec<power_reserve::Hour> {
    (0u32..)
        .zip(rates)
        .map(|(h, &rate)| power_reserve::Hour {
            hour: h,
            start_s: None,
            mean_of: None,
            span_s: 3600.0,
            rate_s_per_day: Some(rate),
            amplitude_deg: Some(281.0),
            beat_error_ms: Some(0.4),
            beat_error_source: None,
            rate_se: None,
            amplitude_se: None,
            beat_error_se: None,
            temperature_c: None,
            caveats: Vec::new(),
            read_s: 3500.0,
            bph: Some(28_800),
        })
        .collect()
}

/// A running test's whole hours are kept as the rest are measured again,
/// unless it is read at another lift angle or escapement, or with other
/// masks, by then: one reading says what they all were read at (#4344).
#[test]
fn whole_hours_so_far_are_kept_only_at_what_they_were_read_at() {
    use timegrapher_core::escapement::Escapement;
    let at = |lift_deg, escapement| power_reserve::ReadAt {
        lift_deg,
        escapement,
        masked: Vec::new(),
    };
    let lever = at(52.0, Escapement::default());
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.so_far = whole_hours(&[4.5, 2.5]);
    t.so_far_at = Some(lever.clone());
    assert_eq!(t.settled_at(&lever), 2);
    assert_eq!(t.settled_at(&at(44.0, Escapement::default())), 0);
    assert_eq!(t.settled_at(&at(52.0, Escapement::CoAxial)), 0);
    let masked = power_reserve::ReadAt {
        masked: vec![(20.0, 30.0)],
        ..lever.clone()
    };
    assert_eq!(t.settled_at(&masked), 0);
    t.settled = Some(1);
    assert_eq!(t.settled_at(&lever), 1);
    assert_eq!(t.settled_at(&at(44.0, Escapement::default())), 0);
}

/// One hour hovered in the table or the charts is the same hour in
/// both: its row outlined, its figures in the charts' title rows, and
/// the hours under the bottom chart naming it (#1729).
#[test]
fn a_hovered_hour_shows_in_the_table_and_the_charts() {
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&beats(0.0, 32.0, 0.2), 0.2, 32.0);
    t.stop();
    t.finish(|s| s).unwrap();
    if let Some(r) = t.results.as_mut() {
        r.hours = whole_hours(&[4.5, 2.5, -1.5]);
    }
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 700.0));
    let run = |at: Option<egui::Pos2>| {
        let mut out = None;
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: at.map(egui::Event::PointerMoved).into_iter().collect(),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    pane(
                        ui,
                        Some(&t),
                        None,
                        ("Position", "Pepsi"),
                        true,
                        (false, [true; 4]),
                    );
                });
            }));
        }
        out.unwrap()
    };
    let texts = |out: &egui::FullOutput| -> Vec<(String, egui::Rect)> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect()
    };
    let at = |texts: &[(String, egui::Rect)], what: &str| {
        texts
            .iter()
            .find(|t| t.0 == what)
            .unwrap_or_else(|| panic!("{what}: {texts:?}"))
            .1
    };
    // The rows outlined: unfilled rects round a row's label.
    let outlined = |out: &egui::FullOutput, label: egui::Rect| {
        out.shapes.iter().any(|c| match &c.shape {
            egui::Shape::Rect(r) => {
                r.fill == egui::Color32::TRANSPARENT
                    && r.stroke.width > 0.0
                    && r.rect.contains_rect(label)
                    && r.rect.height() < 40.0
            }
            _ => false,
        })
    };
    let still = run(None);
    let shown = texts(&still);
    let row = at(&shown, "1–2 h");
    assert!(!outlined(&still, row), "{shown:?}");
    // Over the second hour's row.
    let out = run(Some(row.center()));
    let shown = texts(&out);
    assert!(outlined(&out, at(&shown, "1–2 h")), "{shown:?}");
    for want in ["+2.5 s/d", "281°", "0.40 ms", "1–2 h · read 97%"] {
        assert!(shown.iter().any(|t| t.0 == want), "{want}: {shown:?}");
    }
    // Over the third hour in the Rate chart: its row outlined.
    let (two, rate) = (at(&shown, "2 h"), at(&shown, "Rate"));
    let x = two.center().x + 20.0;
    let charts_rate = shown
        .iter()
        .filter(|t| t.0 == "Rate")
        .map(|t| t.1)
        .max_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap_or(rate);
    let out = run(Some(egui::pos2(x, charts_rate.bottom() + 30.0)));
    let shown = texts(&out);
    assert!(outlined(&out, at(&shown, "2–3 h")), "{shown:?}");
    assert!(!outlined(&out, at(&shown, "1–2 h")), "{shown:?}");
    assert!(shown.iter().any(|t| t.0 == "−1.5 s/d"), "{shown:?}");
    // No hour label shows half hidden behind the hovered hour's words.
    let words = at(&shown, "2–3 h · read 97%");
    let crowded: Vec<_> = shown
        .iter()
        .filter(|t| t.0.ends_with(" h") && t.1.intersects(words.expand(2.0)))
        .collect();
    assert!(crowded.is_empty(), "{crowded:?}");
}

/// An 8.5 h run's charts start their plots at the same x, though the
/// rate's labels are wider than the amplitude's and the last part hour
/// has a rate but no amplitude; the hovered hour's value is in each
/// title row with its unit, and the hours under the bottom chart name
/// it with its Read % (#1729).
#[test]
fn the_two_charts_put_each_hour_at_the_same_x() {
    let rate = [3.2, 2.1, 1.4, 0.6, -0.8, -12.3, -44.1, -96.8, -150.5];
    let hours: Vec<_> = (0..9u32)
        .map(|h| power_reserve::Hour {
            hour: h,
            start_s: None,
            mean_of: None,
            span_s: if h == 8 { 1800.0 } else { 3600.0 },
            rate_s_per_day: Some(rate[h as usize]),
            amplitude_deg: (h < 8).then(|| 292.0 - 9.0 * f64::from(h)),
            beat_error_ms: Some(0.4),
            beat_error_source: None,
            rate_se: None,
            amplitude_se: None,
            beat_error_se: None,
            temperature_c: None,
            caveats: Vec::new(),
            read_s: 3500.0,
            bph: Some(28_800),
        })
        .collect();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut texts = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 600.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| charts(ui, &hours, 500.0, Some(5)));
        });
        texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()).left(),
                )),
                _ => None,
            })
            .collect::<Vec<_>>();
    }
    let left = |name: &str| {
        texts
            .iter()
            .find(|t| t.0 == name)
            .unwrap_or_else(|| panic!("{name}: {texts:?}"))
            .1
    };
    let rate = left("Rate");
    for name in ["Amplitude", "Beat Error"] {
        assert!((left(name) - rate).abs() < 0.5, "{name}: {texts:?}");
    }
    for want in ["−12.3 s/d", "247°", "0.40 ms", "5–6 h · read 97%"] {
        assert!(texts.iter().any(|t| t.0 == want), "{want}: {texts:?}");
    }
}

/// An hour with too little temperature logged is a gap in its chart and a
/// dash in its row, which says why; a run with none logged has the charts and
/// columns it always had (#739).
#[test]
fn a_gap_in_the_temperature_breaks_its_chart_and_dashes_its_row() {
    let mut t = finished_run(5);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let drawn = |t: &Test| -> Vec<String> {
        let cells = drawn_texts(&ctx, t, false).into_iter();
        cells.map(|c| c.0).collect()
    };
    let none = t.results.clone().unwrap().hours;
    assert_eq!(reserve_charts(&none, [true; 4], true).len(), 3);
    assert_eq!(hour_columns(&none), HOUR_COLUMNS);
    assert!(labelled_rows((&none, None)).iter().all(|r| r.len() == 6));
    assert!(!drawn(&t).iter().any(|s| s.contains("Temp")));
    for h in &mut t.results.as_mut().unwrap().hours {
        h.temperature_c = (h.hour != 2).then(|| 22.5 + 0.1 * f64::from(h.hour));
    }
    let hours = &t.results.as_ref().unwrap().hours;
    let made = reserve_charts(hours, [false, false, false, true], true);
    assert_eq!(made.len(), 1);
    assert_eq!((made[0].title(), made[0].unit), ("Temperature", "°C"));
    let steps: Vec<Option<&str>> = (made[0].steps.iter())
        .map(|s| s.as_ref().map(|s| &s.hover[..]))
        .collect();
    let at = ["22.5 °C", "22.6 °C", "", "22.8 °C", "22.9 °C"];
    assert_eq!(steps, at.map(|s| Some(s).filter(|s| !s.is_empty())));
    let [lo, hi, _] = made[0].axis.unwrap();
    assert!(hi - lo >= 2.0 && lo <= 22.5 && hi >= 22.9, "{lo} {hi}");
    assert_eq!(reserve_charts(hours, [true; 4], true).len(), 4);
    assert_eq!(
        reserve_charts(hours, [true, true, true, false], true).len(),
        3
    );
    // Before Read, the last.
    let names: Vec<&str> = hour_columns(hours).iter().map(|c| c.0).collect();
    assert_eq!(names[5..], ["Temp.", "Read"]);
    let rows = labelled_rows((hours, None));
    assert_eq!(rows[1][5], ("22.6".to_string(), None));
    let why = Some((warmth::TOO_LITTLE.to_string(), false));
    assert_eq!(rows[2][5], ("–".to_string(), why));
    let texts = drawn(&t);
    for s in ["Temperature", "Temp.", "22.6"] {
        assert!(texts.iter().any(|t| t == s), "{s}: {texts:?}");
    }
}

/// A cycled run's Info, whole, in the user's Position Names (Hugh 167
/// on #3114): waiting for the stand's first turn, it says where the
/// run begins; running, where the stand holds the watch and the
/// positions it turns through as the Positions menu names them; after
/// a turn lost part way, no named position.
#[test]
fn a_cycled_runs_info_names_its_positions_as_the_menu_does() {
    use timegrapher_core::power_reserve::cycle::Cycle;
    use timegrapher_core::session::Position as Core;
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.first_turn = Some(Position::CrownLeft);
    assert_eq!(
        info_lines_in(&t, "", &[], PositionNames::HourDown)[0],
        "Waiting for the stand to turn the watch to 12 Down: the run begins there."
    );
    t.first_turn = None;
    t.cycle = Cycle::start(&Core::ALL, 20.0, 60.0, 0.0);
    let lines = info_lines_in(&t, "", &[], PositionNames::HourDown);
    assert!(
        lines[0].starts_with("Running in Dial Up (DU). "),
        "{}",
        lines[0]
    );
    assert_eq!(
        lines[1],
        "The stand turns the watch through DU, DD, 3 Down, 12 Down, 9 Down, 6 Down, 1 min in each after a 20 s \
         settle."
    );
    t.cycle.as_mut().unwrap().lost(30.0);
    assert!(info_lines_in(&t, "", &[], PositionNames::Crown)[0]
        .starts_with("Running in no named position, where the stand stopped turning it. "));
    // Ended, as kept and opened: the run in the positions visited,
    // then the cycle and where the watch stopped (Vernon 274).
    let mut ended = finished_run(3);
    let mut r = ended.results.take().unwrap();
    let mut c = Cycle::start(&[Core::CH, Core::H9], 20.0, 60.0, 0.0).unwrap();
    c.turned(80.0, 83.0);
    r.ending = Ending::Stopped;
    r.last_beat_s = 100.0;
    c.keep(&mut r);
    ended.results = Some(r);
    let lines = info_lines_in(&ended, "", &[], PositionNames::HourDown);
    assert_eq!(
        lines[0],
        "Power reserve 31 s in DU, 3 Down. No beat heard for 10 min. The run is from the first \
         beat heard to the last, in true time."
    );
    assert_eq!(
        lines[1],
        "The stand turned the watch, 1 min in each position after a 20 s settle. The watch \
         stopped in 3 Down."
    );
}

/// A run shown by round (#4637): the table names each round's time and the
/// part round between them, its hover says why it is all dashes, a round
/// that couldn't be read says so on its Read, and while the run goes on the
/// charts reach the last whole round, past the part one.
#[test]
fn a_run_by_round_names_its_rounds_and_its_part_round() {
    use power_reserve::rounds::MeanOf;
    let row = |start_h: f64, span_h: f64, rounds: usize, read: bool| power_reserve::Hour {
        hour: start_h as u32,
        start_s: Some(3600.0 * start_h),
        mean_of: Some(MeanOf {
            positions: 6,
            rounds,
        }),
        span_s: 3600.0 * span_h,
        rate_s_per_day: read.then_some(14.4),
        amplitude_deg: read.then_some(251.0),
        beat_error_ms: read.then_some(0.16),
        beat_error_source: Some(timegrapher_core::session::BeatErrorSource::Unlock),
        rate_se: None,
        amplitude_se: None,
        beat_error_se: None,
        temperature_c: None,
        caveats: Vec::new(),
        read_s: if read { 7200.0 } else { 0.0 },
        bph: Some(28_800),
    };
    let hours = [
        row(0.0, 2.1, 1, true),
        row(2.1, 0.7, 0, false),
        row(2.8, 2.1, 1, false),
        row(4.9, 2.1, 1, true),
        row(7.0, 0.02, 0, false),
    ];
    let rows = hour_rows(&hours);
    let named: Vec<&str> = rows.iter().map(|r| r[0].0.as_str()).collect();
    let said = [
        "0.0–2.1 h",
        "2.1–2.8 h · part round",
        "2.8–4.9 h",
        "4.9–7.0 h",
        "7.0–7.1 h · part round",
    ];
    assert_eq!(named, said);
    let part = "Only part of a round, so no mean of 6 positions.";
    assert_eq!(rows[1][0].1, Some((part.to_string(), false)));
    assert_eq!(rows[0][0].1, None);
    let read: Vec<&str> = rows.iter().map(|r| r[5].0.as_str()).collect();
    assert_eq!(read, ["95", "–", "–", "95", "–"]);
    assert_eq!(rows[1][5].1, Some((part.to_string(), false)));
    let unread = "A position couldn't be read, so no mean of 6 positions.";
    assert_eq!(rows[2][5].1, Some((unread.to_string(), false)));
    assert_eq!(rows[2][0].1, rows[2][5].1);
    assert_eq!(axis_words(&hours[1], None), "2.1–2.8 h · part round");
    let from: Vec<f64> = hours_at(&hours).iter().map(|s| s.0).collect();
    assert_eq!(from, [0.0, 2.1, 2.8, 4.9, 7.0]);
    assert_eq!(axis_words(&hours[0], None), "0.0–2.1 h · read 95%");
    assert_eq!(
        (charted_hours(&hours, true), charted_hours(&hours, false)),
        (4, 5)
    );
    let chart = &reserve_charts(&hours, [true, false, false, false], false)[0];
    let drawn: Vec<bool> = chart.steps.iter().map(Option::is_some).collect();
    assert_eq!(drawn, [true, false, false, true, false]);
    // Over a run-down's own words, these hovers stay.
    let words: Vec<String> = (0..5).map(|i| format!("row {i}")).collect();
    let placed = labelled_rows((&hours, Some(&words)));
    assert_eq!(placed[2][0].1, rows[2][0].1);
    assert_eq!(
        placed[1][0],
        ("row 1".to_string(), Some((part.to_string(), false)))
    );
}

/// `duration_s` of nothing heard.
fn silent_log(duration_s: f64) -> timegrapher_core::stream::BeatLog {
    timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: Vec::new(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    }
}

/// Visits left out as the stand slips never lose or repeat a row of the
/// running table, by round or by the hour (Vernon 420 on #4644): read once a
/// minute, it is what reading the whole run gives. Its Info says what the
/// rows are.
#[test]
fn a_visit_left_out_keeps_the_running_rows_whole() {
    use power_reserve::cycle::Cycle;
    use timegrapher_core::session::Position as Core;
    let six = ["DU", "DD", "CD", "CL", "CU", "CR"].map(|p| Core::parse(p).unwrap());
    // Each Position, how long it runs, the visits left out, and the start
    // of what Info says.
    let runs = [
        (580.0, 9000.0, &[6, 13][..], "Each row is one whole round"),
        (700.0, 11_000.0, &[6, 13], "Each row is one whole round"),
        (60.0, 10_800.0, &[99], "Each hour is the mean"),
    ];
    for (each_s, end_s, slips, says) in runs {
        let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
        t.heard.first_s = Some(0.0);
        t.cycle = Cycle::start(&six, 20.0, each_s, 0.0);
        let mut turn_s = 20.0 + each_s;
        let mut visit = 0;
        let mut now = 0.0;
        while now < end_s {
            now += 60.0;
            let c = t.cycle.as_mut().unwrap();
            if now >= turn_s {
                c.turned(turn_s, turn_s);
                turn_s += 20.0 + each_s;
                visit += 1;
            }
            // Seen a minute into the visit, once the round before is read.
            let here = c.visits().last().unwrap();
            if slips.contains(&visit) && here.counts() && now >= here.from_s + 60.0 {
                let (_, from) = c.leave_out(power_reserve::LeftOut::Moved).unwrap();
                t.visit_left_out(from);
            }
            let log = silent_log(now);
            let sound = power_reserve::Sound {
                log: &log,
                clock: None,
                breaks: &[],
                masked: &[],
                lost: &[],
                temperature: &Default::default(),
            };
            let at = power_reserve::ReadAt {
                lift_deg: 52.0,
                escapement: Default::default(),
                masked: Vec::new(),
            };
            let c = t.cycle.as_ref().unwrap();
            let rounds = c.rounds(&[]).unwrap();
            let read = |from| {
                power_reserve::hours_of_run(&sound, (0.0, now), from, c.visits(), Some(&rounds))
            };
            let kept = t.settled_at(&at);
            let (fresh, whole) = (read(kept), read(0));
            let settled = rounds.settled(&sound, 0.0);
            t.hours_read(kept, fresh, Some(settled), at);
            assert_eq!(t.so_far, whole, "{each_s} s each, at {now} s");
        }
        assert!(t.so_far.len() > 2);
        let info = info_lines_in(&t, "", &[], PositionNames::Crown);
        assert!(info.iter().any(|l| l.starts_with(says)), "{info:?}");
    }
}
