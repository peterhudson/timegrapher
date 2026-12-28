//! Norm 242's acceptance for #3272 (issuecomment-7816763401): each rule
//! on synthetic whole visits, through [`next`], the one rule the runner
//! follows.

use super::super::*;
use super::*;
use crate::position_names::PositionNames;
use crate::power_reserve::cycle::Cycle;
use crate::power_reserve::{Heard, Pause, Visit};

const H: f64 = 3600.0;
/// 2026-12-09 09:00:00 UTC.
const T0: f64 = 1_796_806_800.0;
/// The silence the watch stopping is heard after, in hours.
const STOP_H: f64 = crate::power_reserve::STOP_AFTER_S / H;

fn utc(h: f64) -> String {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(T0 + h * H);
    crate::recorder::utc(t)
}

fn p(code: &str) -> Position {
    Position::parse(code).unwrap()
}

/// A run of `steps`, wound at the start, steps before `i` ended, step
/// `i` begun at `began_h` going through `positions`.
fn run_at(steps: Vec<Step>, i: usize, began_h: f64, positions: &[&str]) -> Run {
    let plan = Plan {
        name: "Conditions".into(),
        steps,
    };
    let mut run = Run::new("0123456789abcdef".into(), "w1", &plan, &utc(0.0), None).unwrap();
    for j in 0..i {
        run.begin(j, &utc(0.0), &[]).unwrap();
        run.end(j, &utc(began_h), None).unwrap();
    }
    let ps: Vec<Position> = positions.iter().map(|c| p(c)).collect();
    run.begin(i, &utc(began_h), &ps).unwrap();
    run
}

fn cycle(codes: &[&str], until: Until) -> Step {
    let positions = match codes {
        [one] => RunDownPositions::One((*one).into()),
        _ => RunDownPositions::Chosen(codes.iter().map(|c| (*c).into()).collect()),
    };
    Step::cycle(positions, until)
}

/// A whole visit of step `step` in `code`, `len_s` long from hour
/// `from_h`, at `amp` degrees and `rate` s/d.
fn read(step: usize, code: &str, from_h: f64, len_s: f64, amp: f64, rate: f64) -> Read {
    Read {
        step,
        position: p(code),
        visit_unix: T0 + from_h * H,
        from_unix: T0 + from_h * H,
        to_unix: T0 + from_h * H + len_s,
        amplitude_deg: Some(amp),
        rate_s_per_day: Some(rate),
        whole: true,
    }
}

/// One visit each, 5 min apart from hour `from_h`, in the codes given.
fn visits(step: usize, at: &[(&str, f64)], from_h: f64) -> Vec<Read> {
    at.iter()
        .enumerate()
        .map(|(k, (c, a))| read(step, c, from_h + k as f64 * 300.0 / H, 300.0, *a, 0.0))
        .collect()
}

const VERT: [&str; 4] = ["CU", "CD", "CL", "CR"];

#[test]
fn n1_four_verticals_end_the_cycle_at_or_under_190() {
    let until = Until::VerticalsAtOrUnder {
        deg: POISE_START_DEG,
    };
    let run = run_at(vec![cycle(&VERT, until)], 0, 1.0, &VERT);
    let now = T0 + 3.0 * H;
    let a = visits(
        0,
        &[("CU", 195.0), ("CD", 191.0), ("CL", 189.0), ("CR", 186.0)],
        2.0,
    );
    assert_eq!(next(&run, now, &a), Next::Running(0), "mean 190.25°");
    let b = visits(
        0,
        &[("CU", 192.0), ("CD", 191.0), ("CL", 189.0), ("CR", 187.0)],
        2.0,
    );
    assert_eq!(next(&run, now, &b), Next::End(0), "mean 189.75°");
    // The same visits read from another step don't end this one.
    let other: Vec<Read> = b.iter().map(|r| Read { step: 5, ..*r }).collect();
    assert_eq!(next(&run, now, &other), Next::Running(0));
}

#[test]
fn n2_one_position_reads_its_last_three_stretches() {
    let until = Until::VerticalsAtOrUnder { deg: 190.0 };
    let run = run_at(vec![cycle(&["CL"], until)], 0, 1.0, &["CL"]);
    let now = T0 + 3.0 * H;
    let at = |amps: [f64; 3]| -> Vec<Read> {
        // An older, higher stretch first: only the last three count.
        std::iter::once(read(0, "CL", 1.5, 300.0, 230.0, 0.0))
            .chain(visits(
                0,
                &[("CL", amps[0]), ("CL", amps[1]), ("CL", amps[2])],
                2.0,
            ))
            .collect()
    };
    assert_eq!(next(&run, now, &at([191.0, 190.0, 189.0])), Next::End(0));
    assert_eq!(
        next(&run, now, &at([191.0, 190.0, 190.0])),
        Next::Running(0)
    );
    // Two stretches only: not read yet.
    let two = visits(0, &[("CL", 150.0), ("CL", 150.0)], 2.0);
    assert_eq!(next(&run, now, &two), Next::Running(0));
}

#[test]
fn n3_two_verticals_read_two_visits_each_never_three_mixed() {
    let until = Until::VerticalsAtOrUnder { deg: 190.0 };
    let run = run_at(vec![cycle(&["CL", "CR"], until)], 0, 1.0, &["CL", "CR"]);
    let r = visits(
        0,
        &[("CL", 200.0), ("CR", 184.0), ("CL", 196.0), ("CR", 182.0)],
        2.0,
    );
    // (198 + 183) / 2 = 190.5°; the last three mixed would be 187.3°.
    assert_eq!(next(&run, T0 + 3.0 * H, &r), Next::Running(0));
    assert_eq!(until::mean_amplitude(&[p("CL"), p("CR")], &r), Some(190.5));
}

#[test]
fn n4_a_poise_due_under_150_is_skipped_and_at_150_runs() {
    let steps = vec![
        cycle(&VERT, Until::VerticalsAtOrUnder { deg: 190.0 }),
        Step::dynamic_poise(),
    ];
    let mut run = run_at(steps, 0, 1.0, &VERT);
    run.end(0, &utc(30.0), None).unwrap();
    let now = T0 + 30.0 * H;
    let at = |m: f64| {
        visits(
            0,
            &[("CU", m + 1.0), ("CD", m - 1.0), ("CL", m), ("CR", m)],
            29.0,
        )
    };
    assert_eq!(
        next(&run, now, &at(149.9)),
        Next::Skip {
            step: 1,
            mean_deg: 149.9
        }
    );
    assert_eq!(next(&run, now, &at(150.0)), Next::Start(1));
    // No vertical visit yet: no skip test.
    assert_eq!(next(&run, now, &[]), Next::Start(1));
    // A skipped step reads as such, and the plan goes on past it.
    run.skip(1, &utc(30.0), 149.9).unwrap();
    assert_eq!(
        row_state(&run, 1, now),
        Some(RowState::Skipped { mean_deg: 149.9 })
    );
    assert_eq!(
        words::row_state_utc(RowState::Skipped { mean_deg: 149.9 }),
        "Skipped: the verticals had fallen under 150°"
    );
    assert_eq!(next(&run, now, &[]), Next::Done);
}

/// A Positions Test at full wind, then a Cycle through DU CL CR until it
/// has fallen 40°, begun at 1 h.
fn fallen_run() -> Run {
    let steps = vec![
        Step::positions_test(Wind::FullWind),
        cycle(&["DU", "CL", "CR"], Until::FallenBy { deg: 40.0 }),
    ];
    run_at(steps, 1, 1.0, &["DU", "CL", "CR"])
}

#[test]
fn n5_fallen_by_reads_each_position_against_its_full_wind_visit() {
    let run = fallen_run();
    let now = T0 + 20.0 * H;
    let reference = visits(0, &[("DU", 300.0), ("CL", 270.0), ("CR", 265.0)], 0.1);
    let at = |du: f64, cl: f64, cr: f64| -> Vec<Read> {
        reference
            .iter()
            .copied()
            .chain(visits(1, &[("DU", du), ("CL", cl), ("CR", cr)], 19.0))
            .collect()
    };
    assert_eq!(next(&run, now, &at(260.0, 231.0, 225.0)), Next::Running(1));
    assert_eq!(next(&run, now, &at(260.0, 230.0, 225.0)), Next::End(1));
    // A reference that began 2.1 h after the wind is none: the row names
    // the position, and the step runs on.
    let late: Vec<Read> = std::iter::once(read(0, "DU", 2.1, 300.0, 300.0, 0.0))
        .chain(at(200.0, 200.0, 200.0).into_iter().skip(1))
        .collect();
    assert_eq!(next(&run, now, &late), Next::Running(1));
    assert_eq!(
        until::fall(&[p("DU"), p("CL"), p("CR")], &late, T0, now),
        until::Fall::NoReference(p("DU"))
    );
    assert_eq!(
        words::waiting(&run, 1, &late, now, PositionNames::Crown).as_deref(),
        Some("Step 2 waits: no full-wind reading in DU, so it runs until the watch stops")
    );
    assert_eq!(
        words::waiting(&run, 1, &at(260.0, 231.0, 225.0), now, PositionNames::Crown).as_deref(),
        Some("Step 2 waits: amplitude 40° below full wind, ends at 40°")
    );
}

/// Six positions at 5 min each from 1 h for `cycles` cycles, amplitude
/// falling `amp_per_h` from 280°, rate drifting `rate_per_h` from 0,
/// each position offset from the others.
fn six(cycles: usize, amp_per_h: f64, rate_per_h: f64) -> Vec<Read> {
    let codes = ["DU", "DD", "CD", "CL", "CU", "CR"];
    (0..cycles * 6)
        .map(|k| {
            let h = 1.0 + k as f64 * 300.0 / H;
            let off = (k % 6) as f64 * 7.0;
            read(
                0,
                codes[k % 6],
                h,
                300.0,
                280.0 - off - amp_per_h * (h - 1.0),
                rate_per_h * (h - 1.0) + off,
            )
        })
        .collect()
}

#[test]
fn n6_steady_compares_two_half_hour_windows() {
    let codes = ["DU", "DD", "CD", "CL", "CU", "CR"];
    let run = run_at(vec![cycle(&codes, Until::Steady)], 0, 1.0, &codes);
    let now = T0 + 5.0 * H;
    // Falling 8°/h, rate flat: met at the end of the second window, not
    // a visit before.
    assert_eq!(next(&run, now, &six(2, 8.0, 0.0)), Next::End(0));
    let short: Vec<Read> = six(2, 8.0, 0.0)[..11].to_vec();
    assert_eq!(next(&run, now, &short), Next::Running(0));
    assert_eq!(
        words::waiting(&run, 0, &short, now, PositionNames::Crown).as_deref(),
        Some("Step 1 waits: not Steady yet, 55 of 60 min")
    );
    // Rounds of six 6 min visits: one alone spans a half, so 66 min read
    // is still short of two (#3871).
    let long: Vec<Read> = (0..11)
        .map(|j| {
            let h = 1.0 + j as f64 * 0.1;
            read(0, codes[j % 6], h, 360.0, 280.0, 0.0)
        })
        .collect();
    assert_eq!(next(&run, now, &long), Next::Running(0));
    assert_eq!(
        words::waiting(&run, 0, &long, now, PositionNames::Crown).as_deref(),
        Some("Step 1 waits: not Steady yet, 66 min read, more rounds needed")
    );
    // Falling 12°/h: not met.
    assert_eq!(next(&run, now, &six(2, 12.0, 0.0)), Next::Running(0));
    assert_eq!(
        words::waiting(&run, 0, &six(2, 12.0, 0.0), now, PositionNames::Crown).as_deref(),
        Some("Step 1 waits: not Steady yet, amplitude \u{2212}12°/h, rate 0.0 s/d per hour")
    );
    // Rate drifting 3 s/d per hour, amplitude flat: not met.
    assert_eq!(next(&run, now, &six(2, 0.0, 3.0)), Next::Running(0));
    // A visit cut by a pause in the first window restarts the count.
    let mut paused = six(2, 8.0, 0.0);
    paused[2].whole = false;
    assert_eq!(next(&run, now, &paused), Next::Running(0));
    assert!(words::waiting(&run, 0, &paused, now, PositionNames::Crown)
        .unwrap()
        .starts_with("Step 1 waits: not Steady yet: restarted after a pause at 1.2 h"));
    // Three cycles after it, it is met again.
    paused.extend(six(4, 8.0, 0.0).into_iter().skip(12).map(|r| Read {
        from_unix: r.from_unix,
        ..r
    }));
    assert_eq!(next(&run, now, &paused), Next::End(0));
}

#[test]
fn n7_a_position_offset_is_no_fall_and_no_drift() {
    // CL 30° under DU, nothing changing in time.
    let flat: Vec<Read> = (0..24)
        .map(|k| {
            let (c, a) = if k % 2 == 0 {
                ("DU", 280.0)
            } else {
                ("CL", 250.0)
            };
            read(0, c, 0.1 + k as f64 * 300.0 / H, 300.0, a, 2.0)
        })
        .collect();
    let ps = [p("DU"), p("CL")];
    assert_eq!(
        until::fall(&ps, &flat, T0, T0 + 3.0 * H),
        until::Fall::By(0.0)
    );
    assert_eq!(
        until::steadiness(2, &flat),
        until::Steadiness::Drift {
            amplitude_per_h: 0.0,
            rate_per_h: 0.0
        }
    );
}

#[test]
fn a_cycle_ends_by_the_clock_and_a_stop_ends_the_plan() {
    let steps = vec![
        cycle(&["CL"], Until::ForH { h: 30.0 }),
        cycle(&VERT, Until::VerticalsAtOrUnder { deg: 190.0 }),
        Step::dynamic_poise(),
    ];
    let mut run = run_at(steps, 0, 0.0, &["CL"]);
    // Any number of hours, past 24.
    assert_eq!(next(&run, T0 + 29.9 * H, &[]), Next::Running(0));
    assert_eq!(next(&run, T0 + 30.0 * H, &[]), Next::End(0));
    run.end(0, &utc(30.0), None).unwrap();
    run.begin(1, &utc(30.0), &VERT.map(p)).unwrap();
    // The watch stops before the verticals reach the line: the plan ends,
    // and the row says why.
    // Its last beat at 41.2 h; the step ends after the 10 min silence.
    run.end_stopped(1, &utc(41.2 + STOP_H), &utc(41.2), None)
        .unwrap();
    assert_eq!(next(&run, T0 + 42.0 * H, &[]), Next::Done);
    let state = row_state(&run, 1, T0 + 42.0 * H).unwrap();
    assert_eq!(
        words::row_state_utc(state),
        "Stopped at 41.2 h, before the verticals averaged 190°"
    );
    assert_eq!(
        row_state(&run, 2, T0 + 42.0 * H),
        Some(RowState::NeverStarts)
    );
}

#[test]
fn whole_visits_are_cut_from_the_cycle_its_pauses_and_its_settle() {
    let v = |pos: &str, from: f64, to: Option<f64>| Visit {
        position: pos.into(),
        from_s: from,
        measure_from_s: from + 20.0,
        to_s: to,
        held: Vec::new(),
        left_out: None,
    };
    // Three positions: closed visits read from the end of their Settle;
    // one cut short by a lost turn, one with a pause in it, isn't whole;
    // the open one isn't read.
    let visits = [
        v("DU", 0.0, Some(320.0)),
        v("CL", 330.0, Some(500.0)),
        v("CR", 510.0, Some(830.0)),
        v("DU", 840.0, None),
    ];
    let pauses = [Pause {
        from_s: 600.0,
        to_s: 640.0,
    }];
    let s = until::spans(&visits, 3, 300.0, &pauses, 2000.0);
    // Each visit begins (visit_s) before its Settle.
    let got: Vec<(&str, f64, f64, f64, bool)> = s
        .iter()
        .map(|s| (s.position.as_str(), s.visit_s, s.from_s, s.to_s, s.whole))
        .collect();
    assert_eq!(
        got,
        [
            ("DU", 0.0, 20.0, 320.0, true),
            ("CL", 330.0, 350.0, 500.0, false),
            ("CR", 510.0, 530.0, 830.0, false)
        ]
    );
    // One position: its one visit's whole stretches after the Settle, the
    // first begun with the visit, each later one where it is read.
    let one = until::spans(&[v("CL", 0.0, None)], 1, 300.0, &pauses, 1000.0);
    let got: Vec<(f64, f64, bool)> = one.iter().map(|s| (s.visit_s, s.from_s, s.whole)).collect();
    assert_eq!(
        got,
        [
            (0.0, 20.0, true),
            (320.0, 320.0, false),
            (620.0, 620.0, false)
        ]
    );
}

/// A Cycle in one position, 20 s Settle and 60 s each, run to `end_s` a
/// second at a time as the app does, the E-STOP pressed and its settle over
/// at each of `held`, Set Up changing the stand in it where `true`: every
/// stretch, with the second it could first be read.
fn one_position_run(held: &[(f64, f64, bool)], end_s: u32) -> Vec<(u32, Span)> {
    let mut c = Cycle::start(&[p("CL")], 20.0, 60.0, 0.0).unwrap();
    let mut out: Vec<(u32, Span)> = Vec::new();
    for now in 0..=end_s {
        let t = f64::from(now);
        for &(from, to, set_up) in held {
            if t == from {
                c.hold(t);
                if set_up {
                    c.hold_whole();
                    out.clear();
                }
                // All Clear is pressed 20 s before its settle is over.
            } else if t == to - 20.0 {
                c.unhold(to);
            }
        }
        if c.read_due(t) {
            c.held_to(t);
        }
        let spans = Heard::default().spans(c.visits(), 1, 60.0, c.read_to(t));
        out.extend(spans[out.len()..].iter().map(|s| (now, s.clone())));
    }
    out
}

/// Norm 263 on #3408: a stretch the E-STOP held part of isn't whole, and the
/// next begins where the settle after the hold ends, read at its own end.
#[test]
fn a_held_stretch_is_not_whole_and_the_next_begins_at_its_settle() {
    let whole = |held: &[(f64, f64, bool)]| -> Vec<u32> {
        let run = one_position_run(held, 400);
        run.iter().filter(|r| r.1.whole).map(|r| r.0).collect()
    };
    assert_eq!(whole(&[])[..3], [80, 140, 200]);
    assert_eq!(whole(&[(50.0, 80.0, false)])[..3], [140, 200, 260]);
    assert_eq!(whole(&[(50.0, 75.0, false)])[..3], [135, 195, 255]);
    // Off the first stretches' grid.
    assert_eq!(whole(&[(50.0, 81.0, false)])[..3], [141, 201, 261]);
    let two = [(85.0, 110.0, false), (150.0, 180.0, false)];
    assert_eq!(whole(&two)[..3], [80, 240, 300]);
    // Set Up changed the stand: nothing before the hold is whole.
    assert_eq!(whole(&[(150.0, 180.0, true)]), [240, 300, 360]);
    // The held one says so, from the last stretch's end to its settle's.
    let at = |held: (f64, f64, bool)| -> Vec<(f64, f64, bool)> {
        let run = one_position_run(&[held], 200);
        let of = |s: &Span| (s.from_s, s.to_s, s.whole);
        run.iter().map(|r| of(&r.1)).collect()
    };
    let first = (20.0, 80.0, false);
    assert_eq!(at((50.0, 80.0, false))[..2], [first, (80.0, 140.0, true)]);
    // Held just as a stretch ended: that one stands, and the hold is its own.
    let kept = [
        (20.0, 80.0, true),
        (80.0, 110.0, false),
        (110.0, 170.0, true),
    ];
    assert_eq!(at((80.0, 110.0, false)), kept);
    // Still held, or its settle not over: nothing new is read.
    assert_eq!(at((85.0, 1000.0, false)), kept[..1]);
    assert_eq!(at((85.0, 210.0, false)), kept[..1]);
}

/// A hold starts Steady's count again (Norm 263 on #3408).
#[test]
fn a_hold_between_two_stretches_starts_steady_again() {
    let steady = |held: &[(f64, f64, bool)]| {
        let run = one_position_run(held, 3700);
        let reads: Vec<Read> = (run.iter())
            .map(|(_, s)| Read {
                whole: s.whole,
                ..read(0, "CL", s.from_s / H, s.to_s - s.from_s, 250.0, 1.0)
            })
            .collect();
        steadiness(1, &reads).steady()
    };
    assert!(steady(&[]));
    assert!(!steady(&[(1820.0, 1850.0, false)]));
}

/// The stand found moved after a hold: what was read in place before it
/// stays, and nothing after is read (Norm 263 on #3408).
#[test]
fn a_stand_moved_in_a_hold_keeps_what_was_read_before_it() {
    let mut c = Cycle::start(&[p("CL")], 20.0, 60.0, 0.0).unwrap();
    c.held_to(80.0);
    c.hold(90.0);
    c.unhold(120.0);
    assert_eq!(c.read_to(130.0), 80.0);
    c.leave_out(crate::power_reserve::LeftOut::Moved);
    c.lost(130.0);
    let spans = until::spans(c.visits(), 1, 60.0, &[], 500.0);
    let got: Vec<(f64, f64, bool)> = spans.iter().map(|s| (s.from_s, s.to_s, s.whole)).collect();
    assert_eq!(got, [(20.0, 80.0, true), (80.0, 130.0, false)]);
    // A visit that ended before a hold's settle did reads nothing of the hold.
    let mut c = Cycle::start(&[p("CL")], 20.0, 60.0, 0.0).unwrap();
    c.hold(90.0);
    c.unhold(120.0);
    c.lost(100.0);
    let spans = until::spans(c.visits(), 1, 60.0, &[], 500.0);
    let got: Vec<(f64, f64, bool)> = spans.iter().map(|s| (s.from_s, s.to_s, s.whole)).collect();
    assert_eq!(got, [(20.0, 80.0, true)]);
}

/// Through several positions a visit is whole when its Each Position was
/// measured, held time and lost sound left out (Norm 263 on #3408): one run
/// on for what it lost is, one ended early isn't.
#[test]
fn a_visit_is_whole_by_the_time_measured() {
    let whole = |to_s: f64, held: &[(f64, f64)], lost: &[(f64, f64)]| {
        let visit = Visit {
            position: "CL".into(),
            from_s: 0.0,
            measure_from_s: 20.0,
            to_s: Some(to_s),
            held: held.to_vec(),
            left_out: None,
        };
        let heard = Heard {
            lost: lost.to_vec(),
            ..Heard::default()
        };
        heard.spans(&[visit], 2, 60.0, to_s)[0].whole
    };
    let held = [(50.0, 80.0)];
    assert!(whole(110.0, &held, &[]) && !whole(109.0, &held, &[]));
    let lost = [(30.0, 70.0)];
    assert!(whole(120.0, &[], &lost) && !whole(119.0, &[], &lost));
    // Lost while held is taken off once: 30 s before the hold and 20 s in it.
    assert!(whole(130.0, &held, &lost) && !whole(129.0, &held, &lost));
    // Times that don't round, as moved onto the saved sound.
    assert!(whole(109.9995, &held, &[]) && !whole(109.998, &held, &[]));
}

/// Norm 262 on #3729: a stretch of one position that lost sound isn't
/// whole, as it ran its time with less measured; a visit the stand turned
/// from ran that much longer instead, and is. A pause is still no whole
/// visit in either.
#[test]
fn a_stretch_of_one_position_that_lost_sound_is_not_whole() {
    let heard = |lost: &[(f64, f64)]| Heard {
        lost: lost.to_vec(),
        ..Heard::default()
    };
    let v = |position: &str, from_s: f64, to_s: Option<f64>| Visit {
        position: position.into(),
        from_s,
        measure_from_s: from_s + 20.0,
        to_s,
        held: Vec::new(),
        left_out: None,
    };
    let whole = |h: &Heard, v: &[Visit], k: usize| -> Vec<bool> {
        let spans = h.spans(v, k, 300.0, 1000.0);
        spans.iter().map(|s| s.whole).collect()
    };
    let one = [v("CL", 0.0, None)];
    assert_eq!(whole(&heard(&[]), &one, 1), [true; 3]);
    // Lost in the Settle, then for one second of the second stretch.
    let lost = heard(&[(5.0, 15.0), (400.0, 401.0)]);
    assert_eq!(whole(&lost, &one, 1), [true, false, true]);
    let turned = [v("DU", 0.0, Some(440.0)), v("CL", 450.0, Some(770.0))];
    let mut lost = heard(&[(100.0, 220.0)]);
    assert_eq!(whole(&lost, &turned, 2), [true, true]);
    lost.pauses = vec![Pause {
        from_s: 500.0,
        to_s: 540.0,
    }];
    assert_eq!(whole(&lost, &turned, 2), [true, false]);
}

#[test]
fn needs_reference_names_a_position_no_step_visits_within_2_h() {
    let fallen = cycle(&["DU", "CU"], Until::FallenBy { deg: 70.0 });
    let plan = |steps: Vec<Step>| Plan {
        name: "x".into(),
        steps,
    };
    // A first Cycle visits its own positions at once.
    assert_eq!(needs_reference(&plan(vec![fallen.clone()]), 0), None);
    // After 30 h on CL, neither DU nor CU is visited in time.
    let late = plan(vec![
        cycle(&["CL"], Until::ForH { h: 30.0 }),
        fallen.clone(),
    ]);
    assert_eq!(needs_reference(&late, 1), Some(p("DU")));
    // A Positions Test at full wind covers its own DU, not CU (#3705).
    let mut full = Step::positions_test(Wind::FullWind);
    full.set_positions(picks::kept(&[p("DU"), p("CL"), p("CR")]));
    let test = plan(vec![
        full,
        cycle(&["CL"], Until::ForH { h: 30.0 }),
        fallen.clone(),
    ]);
    assert_eq!(needs_reference(&test, 2), Some(p("CU")));
    // A step of no known length before it: nothing is sure.
    let unknown = plan(vec![
        cycle(&["CL"], Until::Steady),
        cycle(&["DU"], Until::FallenBy { deg: 70.0 }),
    ]);
    assert_eq!(needs_reference(&unknown, 1), Some(p("DU")));
    // A Dynamic Poise step is timed as its eight stops: at 920 s each
    // they end at 7,360 s, past the 2 h, so DU is not visited in time
    // (timed as four, 3,680 s, it would be).
    let poise_first = plan(vec![
        Step::DynamicPoise {
            settle_s: Some(20.0),
            each_s: Some(900.0),
        },
        fallen.clone(),
    ]);
    assert_eq!(needs_reference(&poise_first, 1), Some(p("DU")));
    let short_poise = plan(vec![
        Step::DynamicPoise {
            settle_s: Some(20.0),
            each_s: Some(860.0),
        },
        fallen.clone(),
    ]);
    assert_eq!(needs_reference(&short_poise, 1), None);
    assert_eq!(
        words::needs_reference(p("DU"), PositionNames::Crown),
        "Needs a visit in DU within 2 h of the wind: add a step before it that visits DU."
    );
}

/// A Positions Test before the step is timed by its own positions, as the
/// row's hours are (Vernon 405 on #3469, #3705): at 1,320 s a position,
/// one alone ends in time for a visit in CU, six end at 7,920 s, past the
/// 2 h.
#[test]
fn a_reference_counts_a_tests_own_positions() {
    let plan = |test: &[Position]| {
        let mut full = Step::positions_test(Wind::FullWind).timed(20.0, 1300.0);
        full.set_positions(picks::kept(test));
        Plan {
            name: "x".into(),
            steps: vec![full, cycle(&["CU"], Until::FallenBy { deg: 70.0 })],
        }
    };
    let of = |test: &[Position]| needs_reference(&plan(test), 1);
    assert_eq!(of(&[p("DU")]), None);
    let five = [p("DU"), p("DD"), p("CD"), p("CL"), p("CR"), p("7H30")];
    assert_eq!(of(&five), Some(p("CU")));
}

/// A step kept at Current Position Only has no position of its own: the
/// plan can't start until one is picked, and nothing else is said of it.
/// A run made so keeps its words (#3705).
#[test]
fn a_step_kept_at_the_current_position_needs_its_positions() {
    let fallen = Step::cycle(RunDownPositions::Current, Until::FallenBy { deg: 70.0 });
    let mut plan = Plan {
        name: "x".into(),
        steps: vec![cycle(&["CL"], Until::ForH { h: 30.0 }), fallen],
    };
    assert_eq!(needs_positions(&plan), Some(1));
    assert_eq!(
        words::needs_positions_hover(1),
        "Step 2 needs its positions: choose them in Settings, Test Plans"
    );
    assert_eq!(row_before_start(&plan, 1), Some(RowState::NeedsPositions));
    assert_eq!(
        words::row_state(RowState::NeedsPositions),
        "Needs its positions: choose them in Settings, Test Plans"
    );
    assert_eq!(words::reference_line(&plan, 1, PositionNames::Crown), None);
    assert_eq!(
        words::settings_line(&plan.steps[1], PositionNames::Crown),
        "Current Position Only until it has fallen 70\u{b0}"
    );
    plan.steps[1].set_positions(picks::kept(&[p("DU")]));
    assert_eq!(needs_positions(&plan), None);
    assert_eq!(
        words::reference_line(&plan, 1, PositionNames::Crown),
        Some(words::needs_reference(p("DU"), PositionNames::Crown))
    );
    // A step still at the Positions Test's list can't start either (Felix
    // 89 on #3765).
    let mut full = Step::positions_test(Wind::FullWind);
    if let Step::PositionsTest { positions, .. } = &mut full {
        *positions = None;
    }
    let listed = Step::cycle(RunDownPositions::CycleList, Until::Stops);
    for s in [full, listed] {
        let kept = Plan {
            name: "x".into(),
            steps: vec![s],
        };
        assert_eq!(needs_positions(&kept), Some(0));
    }
    // Picking the position the step before it was in is one way out.
    plan.steps[1].set_positions(picks::kept(&[p("CL")]));
    assert_eq!(words::reference_line(&plan, 1, PositionNames::Crown), None);
}

/// The timings of `positions`' step in a new run, by its file, of a step
/// that keeps 45 s and 10 min.
fn run_file_timings(positions: RunDownPositions) -> (f64, f64) {
    let plan = Plan {
        name: "Kept".into(),
        steps: vec![Step::cycle(positions, Until::Steady).timed(45.0, 600.0)],
    };
    let run = Run::new("0123456789abcdef".into(), "w1", &plan, &utc(0.0), None).unwrap();
    assert_eq!(
        plan.steps[0].timings(),
        (45.0, 600.0),
        "the plan's are kept"
    );
    let text = serde_json::to_string(&run).unwrap();
    serde_json::from_str::<Run>(&text).unwrap().plan.steps[0].timings()
}

/// A Cycle held in one position, whose row shows no times, runs in 5 min
/// stretches after a 20 s settle and its run's file says so; through more,
/// or the Positions Test's list however short, with its own (Norm 263 on
/// #3706, acceptance 1, 4 and 5).
#[test]
fn a_step_held_in_one_position_runs_in_5_min_stretches() {
    let chosen = |c: &[&str]| RunDownPositions::Chosen(c.iter().map(|c| c.to_string()).collect());
    for p in [
        RunDownPositions::Current,
        RunDownPositions::One("CL".into()),
        chosen(&["CL"]),
    ] {
        assert_eq!(run_file_timings(p.clone()), (20.0, 300.0), "{p:?}");
    }
    for p in [
        RunDownPositions::CycleSix,
        RunDownPositions::CycleList,
        chosen(&["CL", "DU"]),
    ] {
        assert_eq!(run_file_timings(p.clone()), (45.0, 600.0), "{p:?}");
    }
    // A Positions Test's own too, and a step with none written keeps none.
    let plan = Plan {
        name: "Own".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind).timed(45.0, 600.0),
            Step::cycle(RunDownPositions::CycleList, Until::Steady).without_timings(),
        ],
    };
    let run = Run::new("0123456789abcdef".into(), "w1", &plan, &utc(0.0), None).unwrap();
    assert_eq!(run.plan, plan);
}

/// The one visit of a take held in Crown Left, still open.
fn open_visit(settle: f64) -> Visit {
    Visit {
        position: "CL".into(),
        from_s: 0.0,
        measure_from_s: settle,
        to_s: None,
        held: Vec::new(),
        left_out: None,
    }
}

/// "Until it is under" on a watch falling 5° an hour that wanders ±5°,
/// round in 3 min: held in one position it ends within 15 min of the true
/// crossing, wherever in the wander that falls (Norm 263 on #3706,
/// acceptance 2). At 3 min each way, the worst for three stretches of
/// 60 s, which end up to 38 min early, it is within 16.
#[test]
fn a_wander_doesnt_end_a_step_held_in_one_position_early() {
    const CROSS_H: f64 = 3.0;
    let until = Until::VerticalsAtOrUnder { deg: 190.0 };
    let each_way = |k: usize| if k < 12 { (180.0, 15.0) } else { (360.0, 16.0) };
    for phase in 0..24 {
        let (period_s, within_min) = each_way(phase);
        let run = run_at(vec![cycle(&["CL"], until)], 0, 0.0, &["CL"]);
        let (settle, each) = run.plan.steps[0].timings();
        let at = |t: f64| {
            let wander = std::f64::consts::TAU * (t / period_s + phase as f64 / 12.0);
            190.0 + 5.0 * (CROSS_H - t / H) + 5.0 * wander.sin()
        };
        let visit = open_visit(settle);
        let spans = until::spans(&[visit], 1, each, &[], 2.0 * CROSS_H * H);
        let mut reads = Vec::new();
        let ended = spans.iter().find_map(|s| {
            let secs = (s.to_s - s.from_s) as usize;
            let mean = (0..secs)
                .map(|k| at(s.from_s + k as f64 + 0.5))
                .sum::<f64>()
                / secs as f64;
            reads.push(read(0, "CL", s.from_s / H, s.to_s - s.from_s, mean, 0.0));
            (next(&run, T0 + s.to_s, &reads) == Next::End(0)).then_some(s.to_s / H)
        });
        let off_min = (ended.expect("it ends") - CROSS_H) * 60.0;
        assert!(
            off_min.abs() <= within_min,
            "phase {phase}: {off_min} min off"
        );
    }
}

/// A run made before #3706 in one position keeps the times in its file:
/// loaded again, its stretches are the 10 min ones it ran with, and it
/// ends on them as it did (Norm 263 on #3706, acceptance 3).
#[test]
fn an_older_run_in_one_position_keeps_the_times_it_ran_with() {
    let until = Until::VerticalsAtOrUnder { deg: 190.0 };
    let mut run = run_at(vec![cycle(&["CL"], until)], 0, 0.0, &["CL"]);
    run.plan.steps[0] = run.plan.steps[0].clone().timed(45.0, 600.0);
    let text = serde_json::to_string(&run).unwrap();
    let back: Run = serde_json::from_str(&text).unwrap();
    assert_eq!(back, run);
    let (settle, each) = back.plan.steps[0].timings();
    assert_eq!((settle, each), (45.0, 600.0));
    // Three stretches, falling through the line in the last: it ends at
    // the third's end, 30 min 45 s in, and not at the second's.
    let visit = open_visit(settle);
    let spans = until::spans(&[visit], 1, each, &[], 2000.0);
    let ends: Vec<f64> = spans.iter().map(|s| s.to_s).collect();
    assert_eq!(ends, [645.0, 1245.0, 1845.0]);
    let reads: Vec<Read> = (spans.iter().zip([195.0, 189.0, 180.0]))
        .map(|(s, a)| read(0, "CL", s.from_s / H, s.to_s - s.from_s, a, 0.0))
        .collect();
    assert_eq!(next(&back, T0 + 1245.0, &reads[..2]), Next::Running(0));
    assert_eq!(next(&back, T0 + 1845.0, &reads), Next::End(0));
}

#[test]
fn old_hold_and_run_down_steps_load_as_cycles() {
    let text = r#"{"name":"Old","steps":[
        {"kind":"positions-test","wind":"full-wind"},
        {"kind":"hold-a-position","position":"CL","for_s":7200},
        {"kind":"hold-a-position","position":"DU"},
        {"kind":"run-down","positions":"cycle-six"}]}"#;
    let plan: Plan = serde_json::from_str(text).unwrap();
    assert_eq!(
        plan.steps,
        [
            Step::PositionsTest {
                wind: Wind::FullWind,
                positions: None,
                settle_s: None,
                each_s: None,
            },
            cycle(&["CL"], Until::ForH { h: 2.0 }),
            cycle(&["DU"], Until::HoursAfterWind { h: 24.0 }),
            Step::cycle(RunDownPositions::CycleSix, Until::Stops),
        ]
        .map(Step::without_timings)
    );
    // Untimed, each reads core's until the app gives it its own.
    assert!(plan.steps.iter().all(Step::untimed));
    assert_eq!(
        plan.steps[0].timings(),
        (crate::take::SETTLE_S, EACH_POSITION_S)
    );
    // Written back in today's form, it reads the same.
    let again: Plan = serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap();
    assert_eq!(again, plan);
}

#[test]
fn a_cycle_keeps_its_until_its_note_and_its_timings_in_this_form() {
    let step = Step::Cycle {
        positions: RunDownPositions::CycleSix,
        until: Until::Continue,
        note: "Rewind it fully".into(),
        settle_s: Some(30.0),
        each_s: Some(600.0),
    };
    let text = serde_json::to_string(&step).unwrap();
    assert_eq!(
        text,
        r#"{"kind":"cycle","positions":"cycle-six","until":{"kind":"continue"},"note":"Rewind it fully","settle_s":30.0,"each_s":600.0}"#
    );
    let fallen = cycle(&["CL"], Until::FallenBy { deg: 70.0 });
    assert_eq!(
        serde_json::to_string(&fallen).unwrap(),
        r#"{"kind":"cycle","positions":{"one":"CL"},"until":{"kind":"fallen-by","deg":70.0},"settle_s":20.0,"each_s":60.0}"#
    );
    // An Until needs a number over 0, and each step a time in each
    // position over 0.
    let bad = |s: Step| {
        Plan {
            name: "x".into(),
            steps: vec![s],
        }
        .check()
        .is_err()
    };
    assert!(bad(cycle(&["CL"], Until::ForH { h: 0.0 })));
    assert!(bad(cycle(&["CL"], Until::FallenBy { deg: f64::NAN })));
    assert!(bad(Step::PositionsTest {
        wind: Wind::FullWind,
        positions: None,
        settle_s: Some(20.0),
        each_s: Some(0.0)
    }));
    assert!(bad(cycle(&["XX"], Until::Stops)));
}

#[test]
fn a_cycles_settings_line_says_its_positions_and_its_until() {
    let n = PositionNames::Crown;
    let line = |s: Step| words::settings_line(&s, n);
    assert_eq!(
        line(cycle(&["CL"], Until::ForH { h: 30.0 })),
        "Crown Left for 30 h"
    );
    assert_eq!(
        line(cycle(&["CL"], Until::VerticalsAtOrUnder { deg: 190.0 })),
        "Crown Left until it is under 190°"
    );
    assert_eq!(
        line(cycle(
            &["CL", "DU"],
            Until::VerticalsAtOrUnder { deg: 190.0 }
        )),
        "Crown Left, Dial Up until the verticals average 190°"
    );
    assert_eq!(
        line(Step::cycle(RunDownPositions::CycleSix, Until::Stops)),
        "6 Positions until it stops"
    );
    assert_eq!(
        line(cycle(&["DU", "CL"], Until::FallenBy { deg: 70.0 })),
        "Dial Up, Crown Left until it has fallen 70°"
    );
}

#[test]
fn waiting_words_before_any_visit_and_for_continue_read_as_sentences() {
    let n = PositionNames::Crown;
    let now = T0 + 3.0 * H;
    let steps = vec![
        cycle(&VERT, Until::VerticalsAtOrUnder { deg: 190.0 }),
        Step::dynamic_poise(),
    ];
    let run = run_at(steps, 0, 1.0, &VERT);
    assert_eq!(
        words::waiting(&run, 0, &[], now, n).as_deref(),
        Some("Step 1 waits: no whole visit read yet, Poise starts at 190°")
    );
    // A stopped run waits for nothing (Walter 251).
    let mut stopped = run.clone();
    stopped.stopped = Some("2026-12-10T12:00:00.000Z".into());
    assert_eq!(words::waiting(&stopped, 0, &[], now, n), None);
    let ends = run_at(
        vec![cycle(&VERT, Until::VerticalsAtOrUnder { deg: 190.0 })],
        0,
        1.0,
        &VERT,
    );
    assert_eq!(
        words::waiting(&ends, 0, &[], now, n).as_deref(),
        Some("Step 1 waits: no whole visit read yet, ends at 190°")
    );
    let fallen = fallen_run();
    assert_eq!(
        words::waiting(&fallen, 1, &[], T0 + 1.5 * H, n).as_deref(),
        Some("Step 2 waits: no whole visit read yet, ends at 40° below full wind")
    );
    let wait = |note: &str| {
        let step = Step::Cycle {
            positions: RunDownPositions::One("CL".into()),
            until: Until::Continue,
            note: note.into(),
            settle_s: Some(20.0),
            each_s: Some(60.0),
        };
        let run = run_at(vec![step], 0, 1.0, &["CL"]);
        words::waiting(&run, 0, &[], now, n)
    };
    assert_eq!(
        wait("").as_deref(),
        Some("Step 1 waits: press Continue to go on")
    );
    assert_eq!(
        wait("Rewind it fully").as_deref(),
        Some("Step 1 waits: Rewind it fully")
    );
}

/// #4689: a position heard too faintly for an amplitude is named as what
/// the step waits for, not "no whole visit read yet" or "more rounds
/// needed", and only while none was read in it.
#[test]
fn waiting_words_name_the_position_with_no_amplitude() {
    let n = PositionNames::Crown;
    let now = T0 + 9.0 * H;
    // Six positions round and round for 5 h, Crown Right a rate alone but
    // for `heard` visits.
    let faint = |heard: usize| {
        let mut r = six(10, 0.0, 0.0);
        let cr = r.iter_mut().filter(|r| r.position == p("CR"));
        cr.skip(heard).for_each(|r| r.amplitude_deg = None);
        r
    };
    let codes = ["DU", "DD", "CD", "CL", "CU", "CR"];
    let says = |until: Until, codes: &[&str], reads: &[Read]| {
        let run = run_at(vec![cycle(codes, until)], 0, 1.0, codes);
        assert_eq!(next(&run, now, reads), Next::Running(0));
        words::waiting(&run, 0, reads, now, n).unwrap()
    };
    let under = Until::VerticalsAtOrUnder { deg: 190.0 };
    assert_eq!(
        says(under, &codes, &faint(0)),
        "Step 1 waits: no amplitude read in CR yet, ends at 190°"
    );
    assert_eq!(
        says(Until::Steady, &codes, &faint(0)),
        "Step 1 waits: not Steady yet, no amplitude read in CR"
    );
    assert_eq!(
        says(under, &codes, &faint(1)),
        "Step 1 waits: the verticals average 256°, ends at 190°"
    );
    // Heard in one round, so not named, though the later ones gave none.
    let some = says(Until::Steady, &codes, &faint(1));
    assert!(some.ends_with("min read, more rounds needed"), "{some}");
    // Dial Up alone doesn't enter the verticals' mean, nor does a visit cut
    // short count: neither is named.
    for (code, whole) in [("DU", true), ("CR", false)] {
        let one = visits(0, &[(code, 0.0)], 0.1).into_iter().map(|r| Read {
            amplitude_deg: None,
            whole,
            ..r
        });
        assert_eq!(
            says(under, &codes, &one.collect::<Vec<_>>()),
            "Step 1 waits: no whole visit read yet, ends at 190°"
        );
    }
    let mut flat = faint(10);
    let du = flat.iter_mut().filter(|r| r.position == p("DU"));
    du.for_each(|r| r.amplitude_deg = None);
    assert_eq!(
        says(under, &codes, &flat),
        "Step 1 waits: the verticals average 256°, ends at 190°"
    );
    // Read in the Positions Test before it, but in none of this step's.
    let run = run_at(
        vec![
            Step::positions_test(Wind::FullWind),
            cycle(&["DU"], Until::FallenBy { deg: 40.0 }),
        ],
        1,
        1.0,
        &["DU"],
    );
    let mut reads = visits(0, &[("DU", 280.0)], 0.1);
    reads.extend(visits(1, &[("DU", 0.0); 4], 1.0).into_iter().map(|r| Read {
        amplitude_deg: None,
        ..r
    }));
    assert_eq!(
        words::waiting(&run, 1, &reads, now, n).as_deref(),
        Some("Step 2 waits: no amplitude read in DU yet, ends at 40° below full wind")
    );
}

/// Norm 268's ruling on #4687: with no beat since its run began, a plan's
/// Cycle is unheard after 10 min of sound listened to, or 60 s with its
/// time over; lost sound counts for neither, and one beat ends the rule.
#[test]
fn a_cycle_is_unheard_after_ten_minutes_with_no_first_beat() {
    let began = 30.0;
    let none = Heard::default();
    assert!(!none.unheard(began + 599.0, began, false));
    assert!(none.unheard(began + 600.0, began, false));
    assert!(!none.unheard(began + 59.0, began, true));
    assert!(none.unheard(began + 60.0, began, true));
    let lost = Heard {
        lost: vec![(100.0, 220.0)],
        ..Heard::default()
    };
    assert!(!lost.unheard(began + 719.0, began, false));
    assert!(lost.unheard(began + 720.0, began, false));
    let beat = Heard {
        first_s: Some(590.0),
        last_s: Some(595.0),
        ..Heard::default()
    };
    assert!(!beat.unheard(began + 9000.0, began, false));
    // Any other run waits on for its first beat.
    assert!(!none.stopped(began + 9000.0));
}

#[test]
fn a_skipped_poise_names_no_figure_to_contradict_its_line() {
    for mean_deg in [149.9, 149.6, 120.0] {
        assert_eq!(
            words::row_state_utc(RowState::Skipped { mean_deg }),
            "Skipped: the verticals had fallen under 150°"
        );
    }
}

#[test]
fn a_fall_with_no_reference_runs_until_the_watch_stops() {
    let mut run = fallen_run();
    // No full-wind visit at all: whatever the later visits read, the
    // Cycle never ends on them, however far they fall.
    let late = visits(1, &[("DU", 120.0), ("CL", 110.0), ("CR", 100.0)], 40.0);
    for h in [3.0, 41.0, 79.0] {
        assert_eq!(next(&run, T0 + h * H, &late), Next::Running(1), "{h} h");
    }
    // Only the watch stopping ends it, and the plan with it.
    // Its last beat at 41.2 h; the step ends after the 10 min silence.
    run.end_stopped(1, &utc(41.2 + STOP_H), &utc(41.2), None)
        .unwrap();
    assert_eq!(next(&run, T0 + 42.0 * H, &late), Next::Done);
    assert_eq!(
        words::row_state_utc(row_state(&run, 1, T0 + 42.0 * H).unwrap()),
        "Stopped at 41.2 h, before it had fallen 40°"
    );
}

#[test]
fn norm_244_a_one_position_fall_takes_the_full_wind_tests_one_visit() {
    // Positions Test at full wind, CL for 4 h, then DU until fallen 70°.
    let steps = vec![
        Step::positions_test(Wind::FullWind),
        cycle(&["CL"], Until::ForH { h: 4.0 }),
        cycle(&["DU"], Until::FallenBy { deg: 70.0 }),
    ];
    let run = run_at(steps, 2, 4.2, &["DU"]);
    assert_eq!(needs_reference(&run.plan, 2), None);
    let full = visits(0, &[("DU", 300.0), ("CL", 270.0), ("CR", 265.0)], 0.1);
    let now = |amp: f64| -> Vec<Read> {
        full.iter()
            .copied()
            .chain(visits(2, &[("DU", amp), ("DU", amp), ("DU", amp)], 20.0))
            .collect()
    };
    let at = T0 + 21.0 * H;
    assert_eq!(next(&run, at, &now(220.0)), Next::End(2), "fallen 80°");
    assert_eq!(next(&run, at, &now(231.0)), Next::Running(2), "fallen 69°");
    // Inside the 2 h, one visit of three is not yet a reference.
    assert_eq!(
        until::fall(&[p("DU")], &full, T0, T0 + 1.0 * H),
        until::Fall::NotYet
    );
}

#[test]
fn norm_244_the_poise_skip_reads_only_the_latest_steps_verticals() {
    let steps = vec![
        Step::positions_test(Wind::FullWind),
        cycle(&["CL", "CR"], Until::HoursAfterWind { h: 20.0 }),
        Step::dynamic_poise(),
    ];
    let mut run = run_at(steps, 1, 0.5, &["CL", "CR"]);
    run.end(1, &utc(20.0), None).unwrap();
    let full = visits(
        0,
        &[("CU", 280.0), ("CD", 280.0), ("CL", 280.0), ("CR", 280.0)],
        0.1,
    );
    let late = visits(
        1,
        &[("CL", 140.0), ("CR", 140.0), ("CL", 140.0), ("CR", 140.0)],
        19.5,
    );
    let reads: Vec<Read> = full.into_iter().chain(late).collect();
    assert_eq!(
        next(&run, T0 + 20.0 * H, &reads),
        Next::Skip {
            step: 2,
            mean_deg: 140.0
        }
    );
}

#[test]
fn steady_counts_a_round_with_a_position_twice_as_its_visits() {
    let codes = ["DU", "CL", "DU", "CR"];
    let run = run_at(vec![cycle(&codes, Until::Steady)], 0, 1.0, &codes);
    // Four 8 min visits a round, flat: two rounds of 32 min each read.
    let reads: Vec<Read> = (0..8)
        .map(|k| {
            read(
                0,
                codes[k % 4],
                1.0 + k as f64 * 480.0 / H,
                480.0,
                250.0,
                1.0,
            )
        })
        .collect();
    assert_eq!(next(&run, T0 + 3.0 * H, &reads), Next::End(0));
    assert_eq!(next(&run, T0 + 3.0 * H, &reads[..7]), Next::Running(0));
}

// Vernon 356 on #3281: each of these kills a mutant the cases above let
// live.

#[test]
fn a_visit_cut_short_never_counts_toward_the_verticals_mean() {
    let until = Until::VerticalsAtOrUnder { deg: 190.0 };
    let run = run_at(vec![cycle(&VERT, until)], 0, 1.0, &VERT);
    let now = T0 + 3.0 * H;
    let mut reads = visits(
        0,
        &[("CU", 195.0), ("CD", 195.0), ("CL", 195.0), ("CR", 195.0)],
        2.0,
    );
    assert_eq!(next(&run, now, &reads), Next::Running(0));
    // CL again, cut by a pause at 150°: the mean stays 195°.
    reads.push(Read {
        whole: false,
        ..read(0, "CL", 2.4, 300.0, 150.0, 0.0)
    });
    assert_eq!(next(&run, now, &reads), Next::Running(0));
}

#[test]
fn a_visit_cut_short_never_counts_toward_the_poise_skip() {
    let steps = vec![
        cycle(&["CL", "CR"], Until::HoursAfterWind { h: 20.0 }),
        Step::dynamic_poise(),
    ];
    let mut run = run_at(steps, 0, 0.5, &["CL", "CR"]);
    run.end(0, &utc(20.0), None).unwrap();
    let mut reads = visits(
        0,
        &[("CL", 200.0), ("CR", 200.0), ("CL", 200.0), ("CR", 200.0)],
        19.0,
    );
    // The latest visit of each, cut short, at 80°: not read.
    for r in visits(0, &[("CL", 80.0), ("CR", 80.0)], 19.4) {
        reads.push(Read { whole: false, ..r });
    }
    assert_eq!(next(&run, T0 + 20.0 * H, &reads), Next::Start(1));
    // A later step whose verticals were all cut short read none: the
    // latest step that read a whole one decides (here 140°, skipped).
    let low: Vec<Read> = visits(0, &[("CL", 140.0), ("CR", 140.0)], 19.0)
        .into_iter()
        .chain(
            visits(3, &[("CL", 250.0), ("CR", 250.0)], 19.5)
                .into_iter()
                .map(|r| Read { whole: false, ..r }),
        )
        .collect();
    assert_eq!(
        next(&run, T0 + 20.0 * H, &low),
        Next::Skip {
            step: 1,
            mean_deg: 140.0
        }
    );
}

#[test]
fn only_a_dynamic_poise_is_skipped() {
    let steps = vec![
        cycle(&VERT, Until::HoursAfterWind { h: 20.0 }),
        cycle(&["DU"], Until::ForH { h: 1.0 }),
    ];
    let mut run = run_at(steps, 0, 0.5, &VERT);
    run.end(0, &utc(20.0), None).unwrap();
    let low = visits(
        0,
        &[("CU", 140.0), ("CD", 140.0), ("CL", 140.0), ("CR", 140.0)],
        19.5,
    );
    assert_eq!(next(&run, T0 + 20.0 * H, &low), Next::Start(1));
}

#[test]
fn a_cycle_with_one_vertical_reads_only_that_vertical() {
    let until = Until::VerticalsAtOrUnder { deg: 190.0 };
    let run = run_at(vec![cycle(&["DU", "CL"], until)], 0, 1.0, &["DU", "CL"]);
    let reads = visits(
        0,
        &[
            ("DU", 250.0),
            ("CL", 185.0),
            ("DU", 250.0),
            ("CL", 185.0),
            ("CL", 185.0),
        ],
        2.0,
    );
    assert_eq!(next(&run, T0 + 3.0 * H, &reads), Next::End(0));
}

#[test]
fn steady_needs_two_windows_of_half_an_hour_each() {
    let codes = ["DU", "CL"];
    let run = run_at(vec![cycle(&codes, Until::Steady)], 0, 1.0, &codes);
    // Two positions at 5 min each: a round is 10 min, flat.
    let rounds = |n: usize| -> Vec<Read> {
        (0..2 * n)
            .map(|k| {
                read(
                    0,
                    codes[k % 2],
                    1.0 + k as f64 * 300.0 / H,
                    300.0,
                    250.0,
                    1.0,
                )
            })
            .collect()
    };
    let now = T0 + 5.0 * H;
    assert_eq!(next(&run, now, &rounds(2)), Next::Running(0));
    assert_eq!(next(&run, now, &rounds(5)), Next::Running(0));
    // The latest 3 rounds (30 min) and the 3 before them.
    assert_eq!(next(&run, now, &rounds(6)), Next::End(0));
}

/// Two positions at 15 min each from hour 1, exact in binary: the first
/// round at `a` degrees and 0 s/d, the second at `b` and `rate` s/d.
fn two_rounds(a: f64, b: f64, rate: f64) -> Vec<Read> {
    (0..4)
        .map(|k| {
            let at = T0 + H + k as f64 * 900.0;
            let (amp, r) = if k < 2 { (a, 0.0) } else { (b, rate) };
            Read {
                visit_unix: at,
                from_unix: at,
                to_unix: at + 900.0,
                ..read(0, ["DU", "CL"][k % 2], 0.0, 0.0, amp, r)
            }
        })
        .collect()
}

#[test]
fn steady_takes_a_drift_exactly_at_either_line() {
    let codes = ["DU", "CL"];
    let run = run_at(vec![cycle(&codes, Until::Steady)], 0, 1.0, &codes);
    let now = T0 + 3.0 * H;
    // Half an hour apart: 5° is 10°/h, 1 s/d is 2 s/d per hour.
    assert_eq!(
        next(&run, now, &two_rounds(250.0, 245.0, 0.0)),
        Next::End(0)
    );
    assert_eq!(
        next(&run, now, &two_rounds(250.0, 250.0, 1.0)),
        Next::End(0)
    );
    // Just past either: not Steady.
    assert_eq!(
        next(&run, now, &two_rounds(250.0, 244.5, 0.0)),
        Next::Running(0)
    );
    assert_eq!(
        next(&run, now, &two_rounds(250.0, 250.0, 1.5)),
        Next::Running(0)
    );
}

#[test]
fn the_editor_and_the_fall_time_a_reference_by_the_visits_start() {
    // CL for 2 h, then DU CL until fallen 70°: DU's first visit begins at
    // exactly 2 h, its Settle after that.
    let steps = vec![
        cycle(&["CL"], Until::ForH { h: 2.0 }),
        cycle(&["DU", "CL"], Until::FallenBy { deg: 70.0 }),
    ];
    let run = run_at(steps, 1, 2.0, &["DU", "CL"]);
    assert_eq!(needs_reference(&run.plan, 1), None);
    let settled = |r: Read| Read {
        from_unix: r.visit_unix + 20.0,
        ..r
    };
    let reads: Vec<Read> = [
        read(0, "CL", 0.5, 300.0, 280.0, 0.0),
        read(0, "CL", 1.0, 300.0, 280.0, 0.0),
        read(1, "DU", 2.0, 300.0, 300.0, 0.0),
    ]
    .into_iter()
    .chain(visits(
        1,
        &[("DU", 220.0), ("CL", 200.0), ("DU", 220.0), ("CL", 200.0)],
        20.0,
    ))
    .map(settled)
    .collect();
    assert_eq!(
        next(&run, T0 + 21.0 * H, &reads),
        Next::End(1),
        "fallen 80°"
    );
}

#[test]
fn old_steps_take_the_apps_timings_and_a_steps_own_are_kept() {
    // Felix 64 on #3281: v1.2 ran a plan with the app's own Settle and
    // Each Position.
    let text = r#"{"name":"Old","steps":[
        {"kind":"hold-a-position","position":"CL","for_s":7200},
        {"kind":"positions-test","wind":"full-wind"},
        {"kind":"dynamic-poise","stops":8,"settle_s":10,"each_s":30}]}"#;
    let mut plan: Plan = serde_json::from_str(text).unwrap();
    assert_eq!(plan.steps.iter().filter(|s| s.untimed()).count(), 2);
    plan.fill_timings(25.0, 90.0);
    let got: Vec<(f64, f64)> = plan.steps.iter().map(Step::timings).collect();
    assert_eq!(got, [(25.0, 90.0), (25.0, 90.0), (10.0, 30.0)]);
    assert!(!plan.steps.iter().any(Step::untimed));
    // Kept, they keep them; filling again changes nothing.
    let again: Plan = serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap();
    assert_eq!(again, plan);
    plan.fill_timings(5.0, 5.0);
    assert_eq!(plan.steps[0].timings(), (25.0, 90.0));
}

#[test]
fn the_until_menu_offers_each_kind_in_order_keeping_the_number() {
    let now = Until::FallenBy { deg: 80.0 };
    let items = words::until_items(now, true);
    let got: Vec<&str> = items.iter().map(|i| i.map_or("—", |(_, w)| w)).collect();
    assert_eq!(
        got,
        [
            "for a time…",
            "until hours after winding…",
            "—",
            "until the verticals average…",
            "until it has fallen…",
            "until Steady",
            "—",
            "until it stops",
            "until Continue…"
        ]
    );
    // The picked kind keeps its number; another starts at its default.
    assert_eq!(items[4].unwrap().0, now);
    assert_eq!(
        items[3].unwrap().0,
        Until::VerticalsAtOrUnder {
            deg: POISE_START_DEG
        }
    );
    assert_eq!(
        words::until_items(now, false)[3].unwrap().1,
        "until it is under…"
    );
    assert_eq!(words::until_kind(now, true), "until it has fallen");
    assert_eq!(words::until_after(now), Some("from full wind"));
    assert_eq!(now.with_value(65.0), Until::FallenBy { deg: 65.0 });
    assert_eq!(now.value_range(), Some(1.0..=360.0));
    assert_eq!(
        Until::HoursAfterWind { h: 24.0 }.value_range(),
        Some(0.1..=1000.0)
    );
    // A step runs as long as a Power Reserve Test may (#3632).
    let for_h = Until::ForH { h: 200.0 };
    assert_eq!(for_h.value_range(), Some(0.1..=80.0));
    assert_eq!(for_h.check(), Ok(()), "a plan kept with more still opens");
    assert_eq!(Until::Continue.value_range(), None);
    let plan = |steps| Plan {
        name: "P".into(),
        steps,
    };
    assert_eq!(
        words::plan_caption(&plan(vec![
            Step::positions_test(Wind::FullWind),
            cycle(&["DU"], Until::Stops)
        ])),
        "2 steps · ends when the watch stops"
    );
    // A step placed after it is marked on the card, whatever it is (#3462).
    let after = plan(vec![
        Step::positions_test(Wind::FullWind),
        cycle(&["DU"], Until::Stops),
        Step::dynamic_poise(),
        Step::positions_test(Wind::DayAfter),
    ]);
    let line = |i| words::holds_line(&after, i);
    assert_eq!((line(0), line(1)), (None, None));
    for i in [2, 3] {
        assert_eq!(
            line(i).as_deref(),
            Some("Never starts: the plan ends when the watch stops")
        );
    }
    assert_eq!(
        words::plan_caption(&plan(vec![Step::dynamic_poise()])),
        "1 step · ends after step 1"
    );
}

/// The beats of a watch at 18,000 bph heard for `hours`, its rate
/// drifting `drift` s/d an hour from 5 s/d, its timing swinging 0.1 ms
/// every 47 s and its amplitude falling 2° an hour from 280°, read at a
/// lift angle of `lift_deg`, with `masked` left out as the app does.
fn heard(hours: f64, drift: f64, lift_deg: f64, masked: &[(f64, f64)]) -> BeatLog {
    let long = hours * H;
    let beats = (0..(long * 5.0) as i64)
        .map(|i| {
            let t = i as f64 * 0.2;
            let gained = (5.0 * t + drift / H * t * t / 2.0) / 86_400.0;
            crate::beats::Beat {
                index: i,
                time: t - gained + 1e-4 * (std::f64::consts::TAU * t / 47.0).sin(),
                quality: 1.0,
            }
        })
        .collect();
    let amplitude_windows = (0..(long / 2.0) as usize)
        .map(|k| {
            let start_s = k as f64 * 2.0;
            let deg = (280.0 - 2.0 * start_s / H) * lift_deg / 52.0;
            crate::amplitude::AmplitudeWindow {
                start_s,
                end_s: start_s + 2.0,
                even_deg: Some(deg),
                odd_deg: Some(deg),
                beat_error_ms: None,
                beat_error_unlock_ms: None,
                even_unlock_ms: None,
                odd_unlock_ms: None,
                even_drop_ms: None,
                odd_drop_ms: None,
                extra: None,
                sound_1: [f32::NAN; 2],
            }
        })
        .collect();
    let mut log = BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s: long,
        bph: 18_000,
        lift_deg,
        escapement: Default::default(),
        beats,
        amplitude_windows,
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: vec![],
        sound_answers: Vec::new(),
    };
    crate::session::mask_log(&mut log, masked);
    log
}

/// `n` visits in Dial Up, `each_s` seconds each, one after another.
fn closed(n: usize, each_s: f64) -> Vec<Span> {
    (0..n)
        .map(|i| Span {
            position: "CH".into(),
            visit_s: i as f64 * each_s,
            from_s: i as f64 * each_s,
            to_s: (i + 1) as f64 * each_s,
            whole: true,
        })
        .collect()
}

fn read_from(lift_deg: f64, breaks: &[f64], masked: &[(f64, f64)]) -> ReadFrom {
    let at = |&audio_s: &f64| Break {
        audio_s,
        gap_s: 0.0,
    };
    ReadFrom {
        bph: 18_000,
        lift_deg,
        breaks: breaks.iter().map(at).collect(),
        masked: masked.to_vec(),
        ..Default::default()
    }
}

/// A visit that closes costs one measurement, the 10th or the 1,000th
/// (#3407), and the figures kept are those of a full re-read, to the
/// bit, after each change that reaches them; one that reaches none
/// measures nothing, and doesn't read the log (Norm 263 on #3407).
#[test]
fn a_closed_visit_is_measured_once_and_reads_as_a_full_re_read() {
    let spans = closed(1_000, 20.0);
    let full = |from: &ReadFrom| -> Vec<Figures> {
        let log = heard(5.6, 1.0, from.lift_deg, &from.masked);
        spans.iter().map(|s| figures(&log, from, s)).collect()
    };
    let figs = |k: &Kept| k.visits().iter().map(|(_, f)| *f).collect::<Vec<_>>();

    let from = read_from(52.0, &[], &[]);
    let log = heard(5.6, 1.0, 52.0, &[]);
    let mut kept = Kept::default();
    let mut close = |n: usize| {
        // Heard to a second past the visit's end, as while listening.
        let to = spans[n - 1].to_s;
        kept.read(&spans[..n], to, from.clone(), || {
            let mut so_far = log.clone();
            so_far.beats.retain(|b| b.time < to + 1.0);
            so_far.amplitude_windows.retain(|w| w.end_s < to + 1.0);
            so_far.duration_s = to + 1.0;
            Some(so_far)
        })
    };
    for n in 1..=12 {
        assert_eq!(close(n), 1, "visit {n} closed");
    }
    assert_eq!(close(999), 987);
    assert_eq!(close(1_000), 1, "the 1,000th closed");
    let first = figs(&kept);
    assert!(first.iter().all(|f| f.0.is_some() && f.1.is_some()));
    assert_eq!(first, full(&from));

    let mut change = |what: &str, from: ReadFrom, measured: usize| {
        let before = figs(&kept);
        let log = || {
            assert!(measured > 0, "{what}: the log read for nothing");
            Some(heard(5.6, 1.0, from.lift_deg, &from.masked))
        };
        let n = kept.read(&spans, 20_160.0, from.clone(), log);
        assert_eq!(n, measured, "{what}");
        assert_eq!(figs(&kept), full(&from), "{what}");
        assert_eq!(figs(&kept) != before, measured > 0, "{what}");
    };
    let old = (205.0, 211.0);
    let late = (20_050.0, 20_060.0);
    change("nothing changed", from.clone(), 0);
    change("a mask after every visit", read_from(52.0, &[], &[late]), 0);
    let masks = [old, late];
    change("a mask in visit 11", read_from(52.0, &[], &masks), 990);
    change(
        "a break in visit 501",
        read_from(52.0, &[10_009.0], &masks),
        500,
    );
    change(
        "another lift angle",
        read_from(50.0, &[10_009.0], &masks),
        1_000,
    );
    change("the masks undone", read_from(50.0, &[10_009.0], &[]), 990);
}

/// A break or a mask that starts just as a visit ends is no part of it:
/// that visit and those before it are kept, to the bit what a full
/// re-read gives (Vernon 405 on #3600).
#[test]
fn a_cut_where_a_visit_ends_leaves_it_kept() {
    // Of a length at which one cut more turns the last bit of some rates.
    let spans = closed(12, 88.0);
    for n in 1..12 {
        let end = spans[n - 1].to_s;
        for (what, breaks, masks) in [
            ("break", vec![end], vec![]),
            ("mask", vec![], vec![(end, end + 6.0)]),
        ] {
            let mut kept = Kept::default();
            let whole = read_from(52.0, &[], &[]);
            kept.read(&spans, 1056.0, whole, || Some(heard(0.3, 1.0, 52.0, &[])));
            let from = read_from(52.0, &breaks, &masks);
            let log = heard(0.3, 1.0, 52.0, &masks);
            let again = kept.read(&spans, 1056.0, from.clone(), || Some(log.clone()));
            assert_eq!(again, 12 - n, "a {what} at {end} s");
            for (span, f) in kept.visits() {
                assert_eq!(
                    *f,
                    figures(&log, &from, span),
                    "a {what} at {end} s: {span:?}"
                );
            }
        }
    }
}

/// A visit's amplitude can be judged again after it closes: listening
/// withholds a side with a faint first sound only once its 47 s chunk
/// closes, and the figures kept are then what a full read gives, at every
/// close and at the end (Norm 263 on #3600). Few visits are measured
/// again.
#[test]
fn a_visit_kept_follows_its_amplitude_judged_again() {
    use crate::live::{LiveAnalyzer, LiveConfig};
    use crate::synth::{generate, SynthConfig};
    let seg = |duration_s: f64, unlock: f64, deg: f64| {
        let mut c = SynthConfig {
            duration_s,
            ..Default::default()
        };
        c.sounds[0].gain *= unlock;
        generate(&c, |_| deg, |_| 0.0).samples
    };
    // Four seconds in the middle of a chunk with the unlock faint, the
    // amplitude heard there far off the rest.
    let mut samples = seg(104.0, 1.0, 270.0);
    samples.extend(seg(4.0, 0.3, 230.0));
    samples.extend(seg(132.0, 1.0, 270.0));
    let mut live = LiveAnalyzer::new(48_000, LiveConfig::default());
    let log = |live: &LiveAnalyzer| BeatLog {
        duration_s: live.duration_s(),
        bph: 28_800,
        beats: live.beats().to_vec(),
        amplitude_windows: live.amplitude_windows().to_vec(),
        ..heard(0.0, 0.0, 52.0, &[])
    };
    let from = |live: &LiveAnalyzer| ReadFrom {
        past_gen: live.past_gen(),
        bph: 28_800,
        ..read_from(52.0, &[], &[])
    };
    let spans = closed(11, 20.0);
    let mut kept = Kept::default();
    let (mut early, mut again): (Vec<Figures>, usize) = (Vec::new(), 0);
    for chunk in samples.chunks(48_000) {
        live.push(chunk);
        let n = spans.partition_point(|s| s.to_s <= live.duration_s());
        let (had, was) = (kept.visits().len(), kept.from.past_gen);
        let log = || Some(log(&live));
        let read = kept.read(&spans[..n], live.final_s(), from(&live), log);
        if read == 0 {
            continue;
        }
        let whole = log().unwrap();
        for (span, f) in kept.visits() {
            assert_eq!(*f, figures(&whole, &from(&live), span), "{span:?}");
        }
        early.extend(kept.visits()[early.len()..].iter().map(|v| v.1));
        if was == live.past_gen() {
            again += read - (kept.visits().len() - had);
        }
    }
    let whole = log(&live);
    let end: Vec<Figures> = kept.visits().iter().map(|v| v.1).collect();
    let full = |s: &Span| figures(&whole, &from(&live), s);
    assert_eq!(end, spans.iter().map(full).collect::<Vec<_>>());
    assert_ne!(end[5].0, early[5].0, "its faint window was withheld late");
    assert!((1..=4).contains(&again), "{again} visits measured again");
}

/// A window long over can be left out too, as a co-axial's sides are
/// judged against the take so far: its visit alone is measured again.
#[test]
fn a_window_left_out_hours_later_has_its_visit_measured_again() {
    let spans = closed(100, 20.0);
    let from = read_from(52.0, &[], &[]);
    let mut log = heard(0.6, 1.0, 52.0, &[]);
    let mut kept = Kept::default();
    let first = kept.read(&spans[..99], 1980.0, from.clone(), || Some(log.clone()));
    assert_eq!(first, 99);
    let before = kept.visits()[2].1;
    let w = &mut log.amplitude_windows[21];
    (w.even_deg, w.odd_deg) = (None, None);
    let then = kept.read(&spans, 2000.0, from.clone(), || Some(log.clone()));
    assert_eq!(then, 2);
    assert_ne!(kept.visits()[2].1, before);
    for (span, f) in kept.visits() {
        assert_eq!(*f, figures(&log, &from, span), "{span:?}");
    }
}

/// A visit whose last beats are still to come waits for them.
#[test]
fn a_visit_not_settled_yet_is_not_measured() {
    let spans = closed(3, 20.0);
    let from = read_from(52.0, &[], &[]);
    let mut kept = Kept::default();
    let mut read = |settled_s: f64| {
        let log = || Some(heard(0.1, 1.0, 52.0, &[]));
        kept.read(&spans, settled_s, from.clone(), log)
    };
    assert_eq!(read(59.9), 2, "the third ends at 60 s");
    assert_eq!(read(59.9), 0);
    assert_eq!(read(60.0), 1);
}

/// Visits kept as they close read as Steady at a drift of 1 s/d an hour
/// and not at 3, with the limit at [`STEADY_RATE_PER_H`].
#[test]
fn a_rate_drift_is_told_from_the_visits_kept() {
    for (drift, steady) in [(1.0, true), (3.0, false)] {
        let log = heard(1.5, drift, 52.0, &[]);
        let spans = closed(90, 60.0);
        let mut kept = Kept::default();
        for n in 1..=spans.len() {
            let from = read_from(52.0, &[], &[]);
            kept.read(&spans[..n], spans[n - 1].to_s, from, || Some(log.clone()));
        }
        let reads: Vec<Read> = (kept.visits().iter())
            .map(|(s, (amplitude_deg, rate_s_per_day))| Read {
                amplitude_deg: *amplitude_deg,
                rate_s_per_day: *rate_s_per_day,
                ..read(0, "CH", s.from_s / H, 60.0, 0.0, 0.0)
            })
            .collect();
        let s = steadiness(1, &reads);
        assert!(
            matches!(s, Steadiness::Drift { rate_per_h, .. } if (rate_per_h - drift).abs() < 0.1),
            "{drift}: {s:?}"
        );
        assert_eq!(s.steady(), steady, "{drift}: {s:?}");
    }
}

/// The beats heard so far read again (live's first chunk, about a minute
/// in) have every visit measured again; the sound going on has none.
#[test]
fn beats_read_again_have_the_visits_measured_again() {
    let spans = closed(3, 20.0);
    let mut kept = Kept::default();
    let mut read = |past_gen: u64| {
        let from = ReadFrom {
            past_gen,
            ..read_from(52.0, &[], &[])
        };
        let log = || Some(heard(0.1, 1.0, 52.0, &[]));
        kept.read(&spans, 60.0, from, log)
    };
    assert_eq!((read(1), read(1), read(2)), (3, 0, 3));
}

/// Only the sound since a lock read again (#3644): the visits that ended
/// before it are kept, unless the beats changed otherwise besides.
#[test]
fn a_lock_read_again_keeps_the_visits_before_it() {
    let spans = closed(3, 20.0);
    let mut kept = Kept::default();
    let mut read = |past_gen: u64, past_since: (u64, u64, f64)| {
        let from = ReadFrom {
            past_gen,
            past_since,
            ..read_from(52.0, &[], &[])
        };
        let log = || Some(heard(0.1, 1.0, 52.0, &[]));
        kept.read(&spans, 60.0, from, log)
    };
    let from_s = spans[1].to_s;
    assert_eq!(read(1, (0, 0, 0.0)), 3);
    assert_eq!(read(2, (1, 2, from_s)), 1);
    assert_eq!(read(2, (1, 2, from_s)), 0);
    assert_eq!(read(4, (2, 3, from_s)), 3);
}

/// Norm 262 on #3415: a visit left out is never whole, so the means pass
/// over it and Steady starts again; one position's closed visit still
/// reads as its stretches.
#[test]
fn a_visit_left_out_is_read_by_no_until() {
    let v = |pos: &str, from: f64, to: f64, left_out| Visit {
        position: pos.into(),
        from_s: from,
        measure_from_s: from + 20.0,
        to_s: Some(to),
        held: Vec::new(),
        left_out,
    };
    let moved = Some(crate::power_reserve::LeftOut::Moved);
    let visits = [
        v("CL", 0.0, 320.0, None),
        v("CR", 330.0, 650.0, moved),
        // Its turn missed: no length at all.
        v("CL", 650.0, 650.0, moved),
        v("CR", 660.0, 980.0, None),
    ];
    let whole = |s: &[until::Span]| s.iter().map(|s| s.whole).collect::<Vec<_>>();
    let s = until::spans(&visits, 2, 300.0, &[], 2000.0);
    assert_eq!(whole(&s), [true, false, false, true]);
    // 150° in the slipped visit would meet 190°; the whole ones don't.
    let reads: Vec<Read> = (s.iter())
        .map(|s| Read {
            step: 0,
            position: p(&s.position),
            visit_unix: s.visit_s,
            from_unix: s.from_s,
            to_unix: s.to_s,
            amplitude_deg: Some(if s.whole { 200.0 } else { 150.0 }),
            rate_s_per_day: Some(0.0),
            whole: s.whole,
        })
        .collect();
    let judged = |reads: &[Read]| {
        let at = Until::VerticalsAtOrUnder { deg: 190.0 };
        until::judge(at, &[p("CL"), p("CR")], 0, reads, 0.0, 3000.0)
    };
    let twice = [&reads[..], &reads[..]].concat();
    assert_eq!(judged(&twice), Some(until::Judged::Mean(Some(200.0))));
    let kept: Vec<Read> = reads.iter().map(|r| Read { whole: true, ..*r }).collect();
    assert_eq!(
        judged(&[&kept[..], &kept[..]].concat()),
        Some(until::Judged::Met),
        "read, it would have ended the step"
    );
    let one = [v("CL", 0.0, 650.0, None), v("CL", 650.0, 700.0, moved)];
    let s = until::spans(&one, 1, 300.0, &[], 2000.0);
    assert_eq!(whole(&s), [true, true, false]);
}

/// A turn that missed its position leaves a visit of no length, and that
/// has no figures: a poise due under an amplitude never reads it.
#[test]
fn a_visit_of_no_length_has_no_figures() {
    use crate::scenarios::{beat_log, Scenario};
    let log = beat_log(
        &Scenario {
            name: "steady",
            summary: "",
            expect: "",
            finds: &[],
            duration_s: 120.0,
            rate: Box::new(|_| 5.0),
            amplitude: Box::new(|_| 270.0),
            beat_error: Box::new(|_| 0.4),
        },
        7,
    );
    let read = |from_s: f64, to_s: f64| {
        let span = until::Span {
            position: "CL".into(),
            visit_s: from_s,
            from_s,
            to_s,
            whole: false,
        };
        until::figures(&log, &ReadFrom::default(), &span)
    };
    let (amplitude, rate) = read(30.0, 90.0);
    assert!(amplitude.is_some() && rate.is_some());
    // On a window's edge, inside one, and settling past its end.
    for (from, to) in [(60.0, 60.0), (61.0, 61.0), (80.0, 60.0)] {
        assert_eq!(read(from, to), (None, None), "{from} to {to}");
    }
}
