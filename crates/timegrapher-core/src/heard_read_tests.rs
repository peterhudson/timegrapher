use super::*;
use crate::scenarios::{beat_log, Scenario};
use crate::take_context::Stretches;

/// A steady watch's beats and 2 s windows over `secs`.
fn watch(secs: f64) -> BeatLog {
    let s = Scenario {
        name: "steady",
        summary: "",
        expect: "",
        finds: &[],
        duration_s: secs,
        rate: Box::new(|_| 5.0),
        amplitude: Box::new(|_| 270.0),
        beat_error: Box::new(|_| 0.4),
    };
    beat_log(&s, 7)
}

/// Each beat's number and time, to compare two logs by.
fn beats(log: &BeatLog) -> Vec<(i64, u64)> {
    log.beats
        .iter()
        .map(|b| (b.index, b.time.to_bits()))
        .collect()
}

/// Each 2 s window's ends, to compare two logs by.
fn windows(log: &BeatLog) -> Vec<(u64, u64)> {
    log.amplitude_windows
        .iter()
        .map(|w| (w.start_s.to_bits(), w.end_s.to_bits()))
        .collect()
}

/// `log`'s readings over time at `average_s`, read as an opened take's are.
fn trend(log: &BeatLog, average_s: f64) -> Vec<TrendReading> {
    let cfg = LiveConfig {
        max_beats: usize::MAX,
        ..Default::default()
    };
    reading_engine(log.clone(), cfg, Cuts::default(), None).trend(average_s)
}

/// `log`'s readings with every one said to hear the watch: the first
/// seconds' readings wait for 10 s heard and say none (#2014).
fn heard_throughout(log: &BeatLog) -> Vec<TrendReading> {
    let mut t = trend(log, AVERAGE_S);
    for p in &mut t {
        p.heard = true;
    }
    t
}

/// Every reading over `from..to` said to hear no watch.
fn unheard_over(trend: &mut [TrendReading], (from, to): (f64, f64)) {
    for p in trend.iter_mut().filter(|p| p.t > from && p.t <= to) {
        p.heard = false;
    }
}

const AVERAGE_S: f64 = 10.0;
const GAP: (f64, f64) = (300.0, 400.0);

/// A watch, then 100 s whose readings hear none, then the watch again,
/// read whole: no beat or 2 s window of the unheard stretch is read, a
/// break sits at each end of it, and no reading spans it (Norm's A3 on
/// #2480).
#[test]
fn a_stretch_no_reading_hears_a_watch_in_is_left_out_and_cut_at_both_ends() {
    let log = watch(700.0);
    let mut t = trend(&log, AVERAGE_S);
    assert!(
        t.iter().filter(|p| p.t > 20.0).all(|p| p.heard),
        "the watch is heard after its first seconds"
    );
    for p in &mut t {
        p.heard = true;
    }
    unheard_over(&mut t, GAP);
    let heard = Heard {
        trend: &t,
        average_s: AVERAGE_S,
        end_s: log.duration_s,
    };
    let unheard = heard.unheard();
    assert_eq!(unheard.len(), 1, "{unheard:?}");
    let (u, v) = unheard[0];
    assert!(
        (GAP.0 - 5.0..=GAP.0).contains(&u) && (GAP.1 - AVERAGE_S..GAP.1).contains(&v),
        "{u}..{v}"
    );
    let read = heard_read::<()>(log, Vec::new(), Vec::new(), None, Some(heard), None);
    assert_eq!(read.unheard, unheard);
    assert!(
        read.log.beats.iter().all(|b| b.time < u || b.time > v),
        "a beat of {u}..{v} is read"
    );
    assert!(
        read.log
            .amplitude_windows
            .iter()
            .all(|w| w.end_s <= u + 1e-9 || w.start_s >= v - 1e-9),
        "a 2 s window reaches into {u}..{v}"
    );
    let at = |x: f64| read.breaks.iter().any(|b| (b.audio_s - x).abs() < 1e-9);
    assert!(at(u) && at(v), "no break at both ends: {:?}", read.breaks);
    let (grids, _) = crate::steadiness::reading_grids(&read.log, None, &read.breaks, AVERAGE_S);
    let mut kept = 0;
    for g in &grids {
        for (i, y) in g.y.iter().enumerate().filter(|(_, y)| y.is_finite()) {
            let from = g.t0 + i as f64 * g.step;
            assert!(
                from + g.step <= u + 1e-6 || from >= v - 1e-6,
                "a reading over {from}..{} reaches into {u}..{v} ({y})",
                from + g.step
            );
            kept += 1;
        }
    }
    assert!(kept >= 3 * 50, "{kept} readings");
}

/// The same take with every reading heard reads exactly as with no cut:
/// whole, and in positions joined on the runs (A3 on #2480).
#[test]
fn a_take_heard_throughout_reads_as_with_no_cut() {
    let log = watch(700.0);
    let t = heard_throughout(&log);
    let heard = Heard {
        trend: &t,
        average_s: AVERAGE_S,
        end_s: log.duration_s,
    };
    assert!(heard.unheard().is_empty());
    let whole = heard_read::<()>(log.clone(), Vec::new(), Vec::new(), None, Some(heard), None);
    assert_eq!(beats(&whole.log), beats(&log));
    assert_eq!(windows(&whole.log), windows(&log));
    assert!(whole.breaks.is_empty() && whole.masked.is_empty());
    let runs = Stretches {
        read: vec![(0.0, 300.0), (400.0, 700.0)],
        holes: vec![(150.0, 160.0)],
        at: vec![(), ()],
    };
    let read = heard_read(
        log.clone(),
        Vec::new(),
        Vec::new(),
        Some(&runs),
        Some(heard),
        None,
    );
    let (mut cut, mut breaks, mut masked) = (log, Vec::new(), Vec::new());
    crate::session::leave_out(&mut cut, &mut breaks, &mut masked, &runs.holes);
    let (joined, joined_breaks) = crate::joined::join(&cut, &runs.read, &breaks, None);
    assert_eq!(read.runs.as_deref(), Some(&runs.read[..]));
    assert_eq!(beats(&read.log), beats(&joined));
    assert_eq!(windows(&read.log), windows(&joined));
    assert_eq!(read.breaks, joined_breaks);
    assert_eq!(read.masked, masked);
}

/// In positions, a run's unheard stretch is cut on the take's time before
/// the join: the heard parts alone are joined, and none of its beats is.
#[test]
fn a_runs_unheard_stretch_is_cut_before_the_join() {
    let log = watch(700.0);
    let mut t = heard_throughout(&log);
    unheard_over(&mut t, GAP);
    let heard = Heard {
        trend: &t,
        average_s: AVERAGE_S,
        end_s: log.duration_s,
    };
    let (u, v) = heard.unheard()[0];
    let runs = Stretches {
        read: vec![(0.0, 700.0)],
        holes: Vec::new(),
        at: vec![()],
    };
    let read = heard_read(
        log.clone(),
        Vec::new(),
        Vec::new(),
        Some(&runs),
        Some(heard),
        None,
    );
    // The run keeps its time over the stretch: only changes of position
    // are joined (Norm on #2480).
    assert_eq!(read.runs, Some(vec![(0.0, 700.0)]));
    assert!((read.log.duration_s - log.duration_s).abs() < 1e-6);
    let heard_beats = log
        .beats
        .iter()
        .filter(|b| b.time < u || b.time >= v)
        .count();
    assert_eq!(read.log.beats.len(), heard_beats);
}

/// With no reading at all, nothing is known to hold a watch, so nothing
/// is read (#2183).
#[test]
fn with_no_reading_nothing_is_read() {
    let log = watch(100.0);
    let heard = Heard {
        trend: &[],
        average_s: AVERAGE_S,
        end_s: log.duration_s,
    };
    let read = heard_read::<()>(log, Vec::new(), Vec::new(), None, Some(heard), None);
    assert!(read.log.beats.is_empty() && read.log.amplitude_windows.is_empty());
}

/// A break with a gap inside an unheard stretch of a run keeps the time
/// its gap held: the run is left as it is, the stretch cut out as a mask
/// is, and its joined length is the run's (Norm on #2480).
#[test]
fn a_gap_inside_an_unheard_stretch_keeps_its_time() {
    let log = watch(700.0);
    let mut t = heard_throughout(&log);
    unheard_over(&mut t, GAP);
    let heard = Heard {
        trend: &t,
        average_s: AVERAGE_S,
        end_s: log.duration_s,
    };
    let gap = Break {
        audio_s: 350.0,
        gap_s: 1283.0,
    };
    let runs = Stretches {
        read: vec![(0.0, 700.0)],
        holes: Vec::new(),
        at: vec![()],
    };
    let read = heard_read(
        log.clone(),
        vec![gap],
        Vec::new(),
        Some(&runs),
        Some(heard),
        None,
    );
    let (whole, _) = crate::joined::join(&log, &runs.read, &[gap], None);
    assert!(
        (read.log.duration_s - whole.duration_s).abs() < 1e-6,
        "{} against the run's {}",
        read.log.duration_s,
        whole.duration_s
    );
    assert!(
        read.breaks
            .iter()
            .any(|b| (b.audio_s - gap.audio_s).abs() < 1e-6 && b.gap_s == gap.gap_s),
        "the gap's time is lost: {:?}",
        read.breaks
    );
}

/// A run that ends, or begins, in a stretch no reading hears a watch in
/// is read from its first heard instant to its last: what is joined is
/// trimmed at both ends (Norm's amendment on #2480).
#[test]
fn a_run_is_trimmed_to_its_first_and_last_heard_instant() {
    let log = watch(700.0);
    let mut t = heard_throughout(&log);
    unheard_over(&mut t, (250.0, 350.0));
    unheard_over(&mut t, (400.0, 500.0));
    let heard = Heard {
        trend: &t,
        average_s: AVERAGE_S,
        end_s: log.duration_s,
    };
    let unheard = heard.unheard();
    assert_eq!(unheard.len(), 2, "{unheard:?}");
    let (ends, begins) = (unheard[0].0, unheard[1].1);
    assert!(ends < 300.0 && begins > 450.0, "{unheard:?}");
    let runs = Stretches {
        read: vec![(0.0, 300.0), (450.0, 700.0)],
        holes: Vec::new(),
        at: vec![(), ()],
    };
    let read = heard_read(log, Vec::new(), Vec::new(), Some(&runs), Some(heard), None);
    assert_eq!(read.runs, Some(vec![(0.0, ends), (begins, 700.0)]));
}

/// A hole in a run and a stretch no reading hears a watch in are both
/// left out: neither one's beats is read (#2480).
#[test]
fn a_runs_hole_and_an_unheard_stretch_are_both_left_out() {
    let log = watch(700.0);
    let mut t = heard_throughout(&log);
    unheard_over(&mut t, GAP);
    let heard = Heard {
        trend: &t,
        average_s: AVERAGE_S,
        end_s: log.duration_s,
    };
    let (u, v) = heard.unheard()[0];
    let hole = (150.0, 160.0);
    let runs = Stretches {
        read: vec![(0.0, 700.0)],
        holes: vec![hole],
        at: vec![()],
    };
    let read = heard_read(
        log.clone(),
        Vec::new(),
        Vec::new(),
        Some(&runs),
        Some(heard),
        None,
    );
    for (a, b) in [hole, (u, v)] {
        assert!(
            read.masked
                .iter()
                .any(|m| m.0 <= a + 1e-9 && m.1 >= b - 1e-9),
            "{a}..{b} is not left out: {:?}",
            read.masked
        );
    }
    let outside = |x: f64, (a, b): (f64, f64)| x < a || x >= b;
    let kept = log
        .beats
        .iter()
        .filter(|b| outside(b.time, hole) && outside(b.time, (u, v)))
        .count();
    assert_eq!(read.log.beats.len(), kept);
}

/// A reading's hours run from the take's first sound (Norm on #3823): a
/// run from 90 s in, after a pause of an hour at 30 s, starts 3690 s in,
/// on a clock or not, and a gap listed at second 0 is before the take. A
/// take read whole wants nothing added but that gap's time off.
#[test]
fn hours_run_from_the_takes_first_sound() {
    let log = watch(700.0);
    let breaks = [(0.0, 7200.0), (30.0, 3600.0)].map(|(audio_s, gap_s)| Break { audio_s, gap_s });
    let run = Stretches {
        read: vec![(90.0, 700.0)],
        holes: Vec::new(),
        at: vec![()],
    };
    let clock = ClockFit::fixed(-100.0, 700.0);
    for (clock, sound) in [(None, 90.0), (Some(&clock), 90.0 * 1.0001)] {
        let b = breaks.to_vec();
        let read = heard_read(log.clone(), b, Vec::new(), Some(&run), None, clock);
        let [(at, add)] = read.time_out[..] else {
            panic!("{:?}", read.time_out);
        };
        assert!(
            at.abs() < 1e-9 && (add - 3600.0 - sound).abs() < 1e-6,
            "{add}"
        );
    }
    let whole = |breaks: &[Break]| {
        heard_read::<()>(log.clone(), breaks.to_vec(), Vec::new(), None, None, None).time_out
    };
    assert_eq!(whole(&breaks[1..]), []);
    assert_eq!(whole(&breaks), [(7200.0, -7200.0)]);
}

/// Hours count the time left out between a take's stretches (Norm on
/// #3823): 40 min, 40 min left out and 40 min more, begun 2 h after full
/// wind, end 4 h after it, and a pause of an hour inside the time left out
/// makes it 5 h.
#[test]
fn a_joined_takes_hours_count_the_time_left_out() {
    let log = watch(7200.0);
    let runs = Stretches {
        read: vec![(0.0, 2400.0), (4800.0, 7200.0)],
        holes: Vec::new(),
        at: vec![(), ()],
    };
    let pause = Break {
        audio_s: 3000.0,
        gap_s: 3600.0,
    };
    for (breaks, end_h) in [(vec![], 4.0), (vec![pause], 5.0)] {
        let read = heard_read(log.clone(), breaks, Vec::new(), Some(&runs), None, None);
        assert_eq!(read.unread_s, JOIN_S);
        let cfg = crate::steadiness::Config {
            wind_h: Some(2.0),
            time_out: read.time_out,
            ..Default::default()
        };
        let (_, walk) = crate::steadiness::isochronism_alone(&read.log, None, &read.breaks, &cfg);
        let points = walk.expect("a walk").points;
        let at = |i: usize| points[i].wind_h.unwrap();
        // A point is the middle of its 5 min.
        assert!((at(0) - 2.0).abs() < 0.1, "{}", at(0));
        let last = at(points.len() - 1);
        assert!((last - end_h).abs() < 0.1, "{last} for {end_h}");
        assert!((points[points.len() - 1].t_s / 3600.0 + 2.0 - last).abs() < 1e-9);
    }
}

/// A pause counts as no beats missed whether it is only listed or the
/// clock log shows it, in the sound read or in a stretch masked by hand,
/// in a take read whole, in one run or two (Norm on #3913).
#[test]
fn a_pause_is_no_beats_missed_on_a_clock_or_not() {
    let log = watch(1200.0);
    let pauses = [300.0, 900.0].map(|audio_s| Break {
        audio_s,
        gap_s: 600.0,
    });
    let mut shown = ClockFit::fixed(0.0, 1200.0);
    shown.breaks = pauses.to_vec();
    let share = |read: Vec<(f64, f64)>, clock: Option<&ClockFit>| {
        let on_clock = !read.is_empty();
        let runs = Stretches {
            at: vec![(); read.len()],
            read,
            holes: Vec::new(),
        };
        let (mut log, mut breaks, mut masked) = (log.clone(), pauses.to_vec(), Vec::new());
        crate::session::leave_out(&mut log, &mut breaks, &mut masked, &[(850.0, 950.0)]);
        let r = heard_read(
            log,
            pauses.to_vec(),
            masked,
            on_clock.then_some(&runs),
            None,
            clock,
        );
        let cfg = crate::longterm::LongConfig {
            unread_s: r.unread_s,
            ..Default::default()
        };
        crate::longrun::read_take(&r.log, clock, &r.breaks, on_clock, None, &cfg).clean_fraction
    };
    for runs in [
        vec![],
        vec![(20.0, 1200.0)],
        vec![(20.0, 500.0), (700.0, 1200.0)],
    ] {
        let (listed, on_clock) = (share(runs.clone(), None), share(runs, Some(&shown)));
        assert!(listed > 0.99, "{listed}");
        assert!((listed - on_clock).abs() < 1e-3, "{listed} {on_clock}");
    }
}

/// A lock near the edge of a standard rate's reach is judged on the sound
/// card's clock, as `session` judges it, whatever clock the runs are
/// joined on (#4012).
#[test]
fn a_joined_lock_is_judged_on_the_cards_own_clock() {
    let steady = |rate: f64| {
        let s = Scenario {
            name: "steady",
            summary: "",
            expect: "",
            finds: &[],
            duration_s: 300.0,
            rate: Box::new(move |_| rate),
            amplitude: Box::new(|_| 270.0),
            beat_error: Box::new(|_| 0.4),
        };
        beat_log(&s, 7)
    };
    // The card's 80 ppm is 6.9 s/d: over the reach, and back under it.
    for (rate, ppm, off) in [(997.0, 80.0, false), (1003.0, -80.0, true)] {
        let log = steady(rate);
        assert_eq!(crate::analysis::lock_off_standard(None, &log), off);
        for clock in [None, Some(ClockFit::fixed(ppm, 300.0))] {
            let runs = Stretches {
                at: vec![()],
                read: vec![(20.0, 300.0)],
                holes: Vec::new(),
            };
            let (none, masked) = (Vec::new(), Vec::new());
            let r = heard_read(log.clone(), none, masked, Some(&runs), None, clock.as_ref());
            let cfg = crate::longterm::LongConfig {
                lock_rate: (r.before_join.as_ref()).and_then(crate::analysis::lock_rate_of),
                ..Default::default()
            };
            let of =
                |cfg| crate::longrun::read_take(&r.log, clock.as_ref(), &r.breaks, true, None, cfg);
            assert_eq!(of(&cfg).rate_withheld(), off, "{rate} s/d, {clock:?}");
        }
    }
}

/// Noise before the watch isn't heard, however long it passes for a watch:
/// here every reading of its 200 s does. A run that opens on its watch keeps
/// every reading (#4523).
#[test]
fn noise_heard_before_the_watch_is_unheard_however_long() {
    let mut log = watch(700.0);
    let heard_from = |log: &BeatLog, spans: &[(f64, f64)]| {
        let mut t = heard_throughout(log);
        unhear_lead(&mut t, log, None, &[], &[], spans);
        crate::live::heard_spans(&t, AVERAGE_S, &[(0.0, 700.0)], 700.0)
    };
    let whole = [(0.0, 700.0)];
    assert_eq!(heard_from(&log, &whole), heard_from(&log, &[]));
    for (i, b) in log.beats.iter_mut().enumerate() {
        if b.time < 200.0 {
            b.time += 0.02 * ((i * 7919 % 101) as f64 / 101.0 - 0.5);
        }
    }
    let heard = heard_from(&log, &whole);
    assert_eq!(heard.len(), 1, "{heard:?}");
    // The start is found on 10 s windows, and the first reading kept covers 10 s.
    assert!((180.0..=200.0).contains(&heard[0].0), "{heard:?}");
    // The second run opens on the watch: only the first run's noise goes.
    let runs = [(0.0, 300.0), (300.0, 700.0)];
    assert_eq!(heard_from(&log, &runs), heard);
}

/// A stretch masked soon after a run's start is no noise before the watch:
/// the seconds heard before it stay (#4623).
#[test]
fn a_mask_near_the_start_of_a_run_is_no_lead() {
    let mut log = watch(300.0);
    let mask = (14.0, 60.0);
    log.beats.retain(|b| b.time < mask.0 || b.time > mask.1);
    let whole = [(0.0, 300.0)];
    let of = |masked: &[(f64, f64)]| leads(&log, None, &[], masked, &whole);
    assert_eq!(of(&[mask]), vec![]);
    assert_eq!(of(&[]).len(), 1, "without it the gap reads as noise");
}
