//! The long-run report's rate over the run is the time the watch gained
//! over the time it was heard, read from the phase at each stretch's ends
//! (Norm 116 on #2093): never one straight line through the run, which
//! weights its middle most and its ends least and reads a rate that
//! settles early low, nor a mean of short slice fits, which a wheel's
//! timing cycle skews. Every other reading that hears 35 min or more gives its
//! rate the same way (Norm 263 on #3490).

use timegrapher_core::beats::Beat;
use timegrapher_core::breaks::Break;
use timegrapher_core::longrun::{self, LongReport};
use timegrapher_core::longterm::LongConfig;
use timegrapher_core::power_reserve;
use timegrapher_core::session;
use timegrapher_core::stream::BeatLog;
use timegrapher_core::timing;

const BPH: u32 = 28800;
const RUN_S: f64 = 2.0 * 3600.0;

/// +50 s/d at the start falling to about +5 s/d after two hours.
fn falling(t: f64) -> f64 {
    5.0 + 45.0 * (-t / 1200.0).exp()
}

/// A seeded scatter, uniform with the standard deviation given, seconds: a
/// plain LCG so the run is the same every time.
struct Scatter(u64, f64);

impl Scatter {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * self.1 * 12f64.sqrt()
    }
}

/// A synthetic run: its length, its rate at each true time (s/d), a timing
/// offset at each true time (s) and the stretch not heard.
struct Run<R, W> {
    run_s: f64,
    rate: R,
    wobble: W,
    jitter_s: f64,
    hole: Option<(f64, f64)>,
}

impl<R: Fn(f64) -> f64, W: Fn(f64) -> f64> Run<R, W> {
    /// Beats on true time, with a 0.1 ms beat error, the timing offset and
    /// the scatter; and the watch's true gain over the time heard, s/d.
    fn beats(&self) -> (Vec<Beat>, f64) {
        let nominal = 3600.0 / BPH as f64;
        let mut noise = Scatter(2093, self.jitter_s);
        let (mut t, mut k) = (0.0_f64, 0_i64);
        let (mut gained, mut heard) = (0.0, 0.0);
        let mut beats = Vec::new();
        while t < self.run_s {
            let dt = nominal / (1.0 + (self.rate)(t) / 86400.0);
            let inside = self.hole.is_some_and(|(a, b)| t >= a && t < b);
            if !inside {
                let side = if k % 2 == 0 { 0.5e-4 } else { -0.5e-4 };
                beats.push(Beat {
                    time: t + side + (self.wobble)(t) + noise.next(),
                    index: k,
                    quality: 1.0,
                });
                gained += nominal - dt;
                heard += dt;
            }
            t += dt;
            k += 1;
        }
        (beats, gained / heard * 86400.0)
    }
}

/// A function of true time, s.
type OfTime = fn(f64) -> f64;

fn falling_run(hole: Option<(f64, f64)>) -> Run<OfTime, OfTime> {
    Run {
        run_s: RUN_S,
        rate: falling,
        wobble: |_| 0.0,
        jitter_s: 12e-6,
        hole,
    }
}

fn log_of(beats: Vec<Beat>, duration_s: f64) -> BeatLog {
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s,
        bph: BPH,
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
    }
}

fn run_rate(r: &LongReport) -> f64 {
    r.rate_s_per_day().expect("a rate over the run")
}

/// The rate of the whole of `log` as every reading of a stretch gives it:
/// the Rate hover's whole take, `analyze` and a `session` row.
fn reading_rate(log: &BeatLog, breaks: &[Break]) -> f64 {
    let m = session::measure_masked(log, None, breaks, &[], 0.0, log.duration_s);
    m.rate_s_per_day.expect("a rate")
}

/// The run's jitter is how far single beats stray, the median within 10 s
/// windows as every reading gives it: within `long`'s slices, 90 s on 10 h,
/// a rate that swings counts as scatter (#3643, Norm 263 on #3638).
#[test]
fn a_long_runs_jitter_leaves_out_the_rates_drift() {
    let run_s = 10.0 * 3600.0;
    let run = |swing: f64| {
        let r = Run {
            run_s,
            rate: |t: f64| swing * (t * std::f64::consts::TAU / 3600.0).sin(),
            wobble: |_| 0.0,
            jitter_s: 50e-6,
            hole: None,
        };
        let log = log_of(r.beats().0, run_s);
        let long = longrun::analyse(&log, None, &LongConfig::default());
        assert_eq!(long.slice_s, 90.0);
        let jitter = long.overall.expect("a fit").jitter_us;
        let reading = session::measure_with_breaks(&log, None, &[], 0.0, run_s);
        assert_eq!(Some(jitter), reading.jitter_us);
        jitter
    };
    let (steady, swinging) = (run(0.0), run(20.0));
    assert!(
        swinging < 1.1 * steady,
        "{swinging:.0} µs with the rate swinging, {steady:.0} µs steady"
    );
}

/// Acceptance A (Norm 116 on #2093): one line through the run read
/// about +10.0 for a true +12.5.
#[test]
fn a_rate_that_falls_early_reads_its_gain_over_the_run() {
    let (beats, truth) = falling_run(None).beats();
    let r = longrun::analyse(&log_of(beats.clone(), RUN_S), None, &LongConfig::default());
    let rate = run_rate(&r);
    assert!(
        (rate - truth).abs() < 0.05,
        "rate over the run {rate:.3} s/d, true gain over the time {truth:.3} s/d"
    );
    // The ends are placed over `long`'s own slice, 18 s on 2 h.
    assert_eq!(r.slice_s, 18.0);
    assert_eq!(
        timing::rate_over_run(&beats, BPH, &[], r.slice_s),
        Some(rate)
    );
    let f = r.overall.expect("a fit");
    let period = timegrapher_core::timing::period_s(3600.0 / BPH as f64, rate);
    assert_eq!(f.period_s, period, "the period follows the rate");
    // One line read it about 2.5 s/d low (#3490).
    let fit = timing::fit_run(&beats, BPH, &[]).expect("a fit");
    assert_eq!(fit.period_s, period, "a reading's period follows it too");
    let reading = reading_rate(&log_of(beats, RUN_S), &[]);
    assert!((reading - truth).abs() < 0.05, "{reading} against {truth}");
    assert_eq!(reading, rate, "a reading and `long` give one rate");
}

/// A reading under 35 min keeps its fit, to the bit.
#[test]
fn a_reading_under_35_min_keeps_its_fit() {
    let mut run = falling_run(None);
    // 30 min by a sound card 100 ppm slow and by one 100 ppm fast.
    for (run_s, same) in [(1799.82, true), (1800.18, true), (2160.0, false)] {
        run.run_s = run_s;
        let (beats, _) = run.beats();
        let one_line = timing::fit(&beats, BPH).expect("a fit").rate_s_per_day;
        let reading = reading_rate(&log_of(beats, run.run_s), &[]);
        assert_eq!(reading == one_line, same, "{run_s} s: {reading} {one_line}");
    }
    // 34 min 55 s, a cut, and 9 s more: too short to read, so not heard.
    run.run_s = 2104.0;
    let (beats, _) = run.beats();
    let rate = |f: Option<timing::TimingFit>| f.expect("a fit").rate_s_per_day;
    assert_eq!(
        rate(timing::fit_run(&beats, BPH, &[2095.0])),
        rate(timing::fit_pieces(&beats, BPH, &[2095.0]))
    );
}

/// The gains of a Power Reserve run's hours add up to the run's
/// (Norm 263 on #3490).
#[test]
fn the_hours_of_a_run_add_up_to_its_gain() {
    let mut run = falling_run(None);
    run.run_s = 4.0 * 3600.0;
    let (beats, truth) = run.beats();
    let log = log_of(beats, run.run_s);
    let hours = power_reserve::hours(&log, None, &[], &[], 0.0, run.run_s);
    assert_eq!(hours.len(), 4);
    let rates = hours.iter().map(|h| h.rate_s_per_day.expect("a rate"));
    let mean = rates.sum::<f64>() / 4.0;
    let whole = reading_rate(&log, &[]);
    assert!((mean - whole).abs() < 0.05, "{mean} against {whole}");
    assert!((mean - truth).abs() < 0.05, "{mean} against {truth}");
}

/// Acceptance B: the 5 s with no sound is not counted, and no line or
/// count reaches across it.
#[test]
fn a_listed_break_leaves_the_gain_over_the_time_heard() {
    // Listening stops for 5 s at 40 min: the audio runs on from where it
    // stopped, so beats after the break sit 5 s earlier on its clock, and
    // the count after it is not the watch's own (as after a renumbering),
    // so only the cut keeps it from being read as time gained or lost.
    let (start, gap) = (2400.0, 5.0);
    let (beats, truth) = falling_run(Some((start, start + gap))).beats();
    let audio: Vec<Beat> = beats
        .into_iter()
        .map(|b| Beat {
            time: if b.time >= start {
                b.time - gap
            } else {
                b.time
            },
            index: if b.time >= start {
                b.index + 7
            } else {
                b.index
            },
            ..b
        })
        .collect();
    let breaks = [Break {
        audio_s: start,
        gap_s: gap,
    }];
    let log = log_of(audio, RUN_S - gap);
    let r = longrun::analyse_with_breaks(&log, None, &breaks, &LongConfig::default());
    let rate = run_rate(&r);
    assert!(
        (rate - truth).abs() < 0.05,
        "rate over the run {rate:.3} s/d, true gain over the time heard {truth:.3} s/d"
    );
    let reading = reading_rate(&log, &breaks);
    assert!((reading - truth).abs() < 0.05, "{reading} against {truth}");
    // Counted straight across the gap, the step in the count and the 5 s
    // missing from the audio would be read as rate.
    let across = timing::rate_over_run(&log.beats, BPH, &[], r.slice_s).expect("a rate");
    assert!((across - truth).abs() > 1.0, "{across} against {truth}");
}

/// Acceptance C: a 5 s timing cycle (the escape wheel, 0.335 ms peak to
/// peak) and a 60 s rate cycle (the fourth wheel, 12.5 s/d peak to
/// peak) on +6.0 s/d, at three phases. A mean of the 10 s slices' fits
/// sees the 5 s cycle at one phase in every slice and read 7.4, 6.4 and
/// 4.8.
#[test]
fn wheel_cycles_do_not_move_the_rate_over_the_run() {
    use std::f64::consts::TAU;
    for phase in [0.0, 1.3, 2.6] {
        let run = Run {
            run_s: 2400.0,
            rate: move |t: f64| 6.0 + 6.25 * (TAU * t / 60.0 + phase).sin(),
            wobble: move |t: f64| 0.1675e-3 * (TAU * t / 5.0 + phase).sin(),
            jitter_s: 50e-6,
            hole: None,
        };
        let (beats, _) = run.beats();
        let log = log_of(beats, run.run_s);
        let r = longrun::analyse(&log, None, &LongConfig::default());
        assert_eq!(r.slice_s, 10.0);
        let rate = run_rate(&r);
        assert!((rate - 6.0).abs() < 0.05, "phase {phase}: {rate:.3} s/d");
        let reading = reading_rate(&log, &[]);
        assert!(
            (reading - 6.0).abs() < 0.1,
            "phase {phase}: {reading:.3} s/d"
        );
    }
}

/// A steady watch reads the same as one line through the run.
#[test]
fn a_steady_rate_reads_as_one_line_does() {
    let run = Run {
        run_s: RUN_S,
        rate: |_| 6.0,
        wobble: |_| 0.0,
        jitter_s: 12e-6,
        hole: None,
    };
    let (beats, truth) = run.beats();
    let log = log_of(beats, RUN_S);
    let r = longrun::analyse(&log, None, &LongConfig::default());
    let one_line = timing::fit(&log.beats, BPH).expect("a fit");
    let rate = run_rate(&r);
    assert!((rate - truth).abs() < 0.05, "{rate} against {truth}");
    assert!(
        (rate - one_line.rate_s_per_day).abs() < 0.05,
        "{rate} against one line's {}",
        one_line.rate_s_per_day
    );
}

/// A run shorter than two slices gives its one fit's rate.
#[test]
fn a_short_stretch_gives_its_fit() {
    let run = Run {
        run_s: 15.0,
        rate: |_| 6.0,
        wobble: |_| 0.0,
        jitter_s: 12e-6,
        hole: None,
    };
    let (beats, _) = run.beats();
    let fit = timing::fit(&beats, BPH).expect("a fit");
    let rate = timing::rate_over_run(&beats, BPH, &[], 10.0).expect("a rate");
    assert!((rate - fit.rate_s_per_day).abs() < 1e-9, "{rate} {fit:?}");
}

/// A two hour run whose rate falls in each hour ([`falling`]) and whose
/// sides miss different beats: Tick a third of its own in the first 40 min,
/// Tock a third of its in the last, so one line through it takes part of
/// the changing rate for beat error.
/// Its beat error is `be_ms`, its scatter 200 µs.
fn uneven_run(be_ms: f64) -> Vec<Beat> {
    let mut run = falling_run(None);
    run.rate = |t| falling(t % 3600.0);
    run.jitter_s = 200e-6;
    let mut lost = Scatter(4650, 1.0);
    let (mut beats, _) = run.beats();
    beats.retain(|b| {
        let losing = if b.time < 2400.0 {
            Some(0)
        } else {
            (b.time >= 4800.0).then_some(1)
        };
        // A third of a uniform spread of standard deviation 1.
        lost.next() > -12f64.sqrt() / 6.0 || losing != Some(b.index % 2)
    });
    // The run's own is 0.1 ms.
    for b in &mut beats {
        let half = (be_ms - 0.1) / 2000.0;
        b.time += if b.index % 2 == 0 { half } else { -half };
    }
    beats
}

/// The drop's beat error of the whole of `log`, signed, as a reading gives
/// it and as `long` does, and whether each says it is a size.
fn drop_beat_errors(log: &BeatLog, breaks: &[Break]) -> [(f64, bool); 2] {
    let size = timegrapher_core::measure::Caveat::BeatErrorAsSize;
    let m = session::measure_masked(log, None, breaks, &[], 0.0, log.duration_s);
    let r = longrun::analyse_with_breaks(log, None, breaks, &LongConfig::default());
    let long = r.overall.expect("a fit").beat_error_ms;
    [
        (
            m.beat_error_ms.expect("a reading's"),
            m.caveats.contains(&size),
        ),
        (long.expect("long's"), r.caveats.contains(&size)),
    ]
}

/// The drop's beat error of a long run is read slice by slice, not about
/// one line (Norm 268 on #4650). With none it reads none: its slices' signs
/// are kept, as their sizes would add up their scatter.
#[test]
fn a_changing_rate_is_not_read_as_beat_error() {
    for be_ms in [0.4, -0.4, 0.0] {
        let log = log_of(uneven_run(be_ms), RUN_S);
        let line = timing::beat_error_ms(&log.beats).expect("one line's");
        assert!((line - be_ms).abs() > 0.3, "one line reads {line}");
        for (be, size) in drop_beat_errors(&log, &[]) {
            assert!((be - be_ms).abs() < 0.01, "{be}, not {be_ms}");
            assert!(!size);
        }
    }
}

/// Two stretches of a long run whose sides change places at a break are
/// combined as sizes, their signs read slice by slice too: one line gives
/// both stretches one sign.
#[test]
fn sides_that_change_places_in_a_long_run_give_a_size() {
    let at = 3600.0;
    let breaks = [Break {
        audio_s: at,
        gap_s: 0.0,
    }];
    for swap in [false, true] {
        let mut beats = uneven_run(0.4);
        if swap {
            beats
                .iter_mut()
                .filter(|b| b.time >= at)
                .for_each(|b| b.index += 1);
        }
        let k = beats.partition_point(|b| b.time < at);
        let signs =
            [&beats[..k], &beats[k..]].map(|p| timing::beat_error_ms(p).expect("one line's") > 0.0);
        assert_eq!(signs[0] != signs[1], !swap, "one line's signs are wrong");
        for (be, size) in drop_beat_errors(&log_of(beats, RUN_S), &breaks) {
            assert!((be - 0.4).abs() < 0.01, "{be}");
            assert_eq!(size, swap);
        }
    }
}

/// A slice that hardly hears one side gives no beat error: for 20 min two
/// Tocks in three are missed and noise 2 ms late stands for the third.
#[test]
fn a_part_of_a_long_run_with_one_side_unheard_is_left_out() {
    let mut beats = uneven_run(0.4);
    beats.retain(|b| b.time >= 1200.0 || b.index % 2 == 0 || b.index % 6 == 1);
    for b in beats.iter_mut().filter(|b| b.time < 1200.0) {
        b.time += if b.index % 2 == 0 { 0.0 } else { 0.002 };
    }
    for (be, _) in drop_beat_errors(&log_of(beats, RUN_S), &[]) {
        assert!((be - 0.4).abs() < 0.01, "{be}");
    }
}

/// Where no slice hears both sides, but the stretch does, the stretch's one
/// line gives the beat error: the sides fade in turn, a slice each.
#[test]
fn a_long_run_with_no_slice_to_read_keeps_its_lines_beat_error() {
    let mut run = falling_run(None);
    run.rate = |_| 6.0;
    let (mut beats, _) = run.beats();
    // The slices are of one length: as many of 18 s as the beats hold.
    let span = beats[beats.len() - 1].time - beats[0].time;
    let beats_from = beats[0].time;
    let slice_s = span / (span / timing::slice_s(RUN_S)).floor();
    beats.retain(|b| {
        let faint = ((b.time - beats_from) / slice_s) as i64 % 2;
        b.index % 2 != faint || b.index % 4 < 2
    });
    let line = timing::beat_error_ms(&beats).expect("one line's");
    for (be, _) in drop_beat_errors(&log_of(beats, RUN_S), &[]) {
        assert_eq!(be, line);
        assert!((be - 0.1).abs() < 0.01, "{be}");
    }
}

/// A reading of any length reads the drop's beat error slice by slice (Norm
/// 268 on #4828): half an hour whole, and 1000 s heard at each end of the two
/// hours, where one line through each stretch misses it.
#[test]
fn a_changing_rate_is_not_read_as_beat_error_in_a_short_reading() {
    let beats = uneven_run(0.4);
    let mut half_hour = beats.clone();
    half_hour.retain(|b| b.time < 1800.0);
    let mut ends = beats;
    ends.retain(|b| b.time < 1000.0 || b.time >= RUN_S - 1000.0);
    let gap = Break {
        audio_s: 1000.0,
        gap_s: RUN_S - 2000.0,
    };
    for (beats, duration_s, breaks, missed_ms) in [
        (half_hour, 1800.0, &[] as &[Break], 0.1),
        (ends, RUN_S, &[gap], 0.04),
    ] {
        let k = beats.partition_point(|b| breaks.is_empty() || b.time < 1000.0);
        let lines: Vec<_> = [&beats[..k], &beats[k..]]
            .into_iter()
            .filter_map(|p| Some((timing::beat_error_ms(p)?, p.len() as f64)))
            .collect();
        let line = timing::signed_across(&lines).expect("one line's");
        assert!((line - 0.4).abs() > missed_ms, "one line reads {line}");
        for (be, size) in drop_beat_errors(&log_of(beats, duration_s), breaks) {
            assert!((be - 0.4).abs() < 0.01, "{be}");
            assert!(!size);
        }
    }
}

/// A reading that hears one side alone gives no beat error from the drop,
/// however many slices it has: noise stands for half of Tock's beats, 2 ms
/// late, and by chance some slices hold enough of it to pass for both sides
/// heard (#4828).
#[test]
fn a_side_unheard_through_a_reading_gives_no_beat_error() {
    let (mut beats, _) = falling_run(None).beats();
    let mut found = Scatter(4828, 1.0);
    beats.retain(|b| found.next() > 0.0 || b.index % 2 == 0);
    beats
        .iter_mut()
        .filter(|b| b.index % 2 != 0)
        .for_each(|b| b.time += 0.002);
    for heard_s in [300.0, 1800.0, 2400.0, RUN_S] {
        let heard = &beats[..beats.partition_point(|b| b.time < heard_s)];
        let fit = timing::fit_pieces(heard, BPH, &[]).expect("its rate");
        assert_eq!(fit.beat_error_ms, None, "{heard_s} s");
    }
}

/// A slice counts by the beats it used: with half of both sides' beats
/// missed in the hour that reads 0.4 ms, the hour that reads 0.8 counts
/// twice.
#[test]
fn a_slice_counts_by_its_beats() {
    let mut run = falling_run(None);
    run.rate = |_| 6.0;
    let (mut beats, _) = run.beats();
    beats.retain(|b| b.time >= 3600.0 || b.index % 4 < 2);
    for b in &mut beats {
        let be_ms = if b.time < 3600.0 { 0.4 } else { 0.8 };
        let half = (be_ms - 0.1) / 2000.0;
        b.time += if b.index % 2 == 0 { half } else { -half };
    }
    let be = timing::fit_pieces(&beats, BPH, &[])
        .unwrap()
        .beat_error_ms
        .unwrap();
    assert!((be - 2.0 / 3.0).abs() < 0.01, "{be}");
}

/// A stretch counts by the beats its slices used: the hour that reads 0.4
/// ms hears one side alone in its second half, so the hour that reads 0.8
/// counts twice.
#[test]
fn a_stretch_counts_by_the_beats_its_slices_used() {
    let mut run = falling_run(None);
    run.rate = |_| 6.0;
    let (mut beats, _) = run.beats();
    beats.retain(|b| !(1800.0..3600.0).contains(&b.time) || b.index % 2 == 0 || b.index % 6 == 1);
    for b in &mut beats {
        let be_ms = if b.time < 3600.0 { 0.4 } else { 0.8 };
        let half = (be_ms - 0.1) / 2000.0;
        b.time += if b.index % 2 == 0 { half } else { -half };
    }
    let be = timing::fit_pieces(&beats, BPH, &[3600.0])
        .unwrap()
        .beat_error_ms
        .unwrap();
    assert!((be - 2.0 / 3.0).abs() < 0.01, "{be}");
}
