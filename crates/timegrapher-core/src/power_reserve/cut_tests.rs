use super::*;
use crate::beats::Beat;
use crate::power_reserve::{heard, Heard, Pause, PAUSE_S, RUN_BEATS, STOP_AFTER_S};
use crate::stop::Stop;

/// One beat at 28,800 bph.
const BEAT_S: f64 = 0.125;
/// The cut: listening stopped after audio second 3,600 of the take, and
/// started again two hours of true time later.
const CUT_AT: f64 = 3600.0;
const GAP: f64 = 7200.0;
/// When the take started, UTC: its audio second 0.
const STARTED: &str = "2026-12-10T00:00:00Z";

/// Good beats every [`BEAT_S`] over each `(from, to)` stretch, seconds.
fn beats(stretches: &[(f64, f64)]) -> Vec<Beat> {
    let mut out = Vec::new();
    for &(from, to) in stretches {
        let n = ((to - from) / BEAT_S).round() as i64;
        let first = out.len() as i64;
        out.extend((0..=n).map(|i| Beat {
            index: first + i,
            time: from + i as f64 * BEAT_S,
            quality: 1.0,
        }));
    }
    out
}

fn cut() -> Break {
    Break {
        audio_s: CUT_AT,
        gap_s: GAP,
    }
}

/// The run `h` ended as `ending` in `position`, its run time on true
/// time through the cut, as [`super::super::of_test`] reads it.
fn run(h: &Heard, ending: Ending, position: &str) -> Results {
    let breaks = [cut()];
    Results::of(h, ending, STARTED, position, true, |s| {
        crate::clean::true_time(None, &breaks, s)
    })
    .unwrap()
}

/// A read-back at the restart of `position`, each servo moved `deg`.
fn read_back(position: Position, deg: f64) -> ReadBack {
    ReadBack {
        position: Stop::Position(position),
        tilt_moved_deg: Some(deg),
        rotation_moved_deg: Some(deg),
        off_plan_deg: Some(0.0),
    }
}

/// Resumed to sound, the run goes on: its reserve is first beat to last
/// on true time, the cut's two hours in it, and the cut is a break with
/// its reason, never a pause, though the beats were silent across it
/// for more than [`PAUSE_S`] of sound.
#[test]
fn resumed_to_sound_the_run_goes_on_and_the_cut_is_a_break() {
    let h = heard(
        &beats(&[(0.0, CUT_AT - 20.0), (CUT_AT + 20.0, 9000.0)]),
        BEAT_S,
    );
    assert_eq!(h.pauses.len(), 1, "40 s of silence over the cut: a pause");
    let r = run(&h, Ending::Stopped, "DU").cut(&[cut()], None, &[cut()], None);
    assert!(r.pauses.is_empty(), "{:?}", r.pauses);
    assert_eq!(
        r.breaks,
        [RunBreak {
            audio_s: CUT_AT,
            gap_s: GAP,
            reason: Reason::AppStopped,
        }]
    );
    assert_eq!(r.stopped_unheard, None);
    assert!((r.run_s - (9000.0 + GAP)).abs() < 1e-6, "{}", r.run_s);
    assert_eq!(r.run_words(), "4 h 30 min");
    assert_eq!(
        r.breaks[0].text(),
        "Not listened to for 2:00:00 while the app wasn't running"
    );
}

/// A pause away from the cut stays a pause, with its position.
#[test]
fn a_pause_away_from_the_cut_stays() {
    let h = heard(
        &beats(&[
            (0.0, 1000.0),
            (1060.0, CUT_AT - 1.0),
            (CUT_AT + 1.0, 5000.0),
        ]),
        BEAT_S,
    );
    let r = run(&h, Ending::Stopped, "DU").cut(&[cut()], None, &[cut()], None);
    assert_eq!(r.pauses.len(), 1);
    assert_eq!(r.pauses[0].from_s, 1000.0);
}

/// Resumed to silence, the run listens [`STOP_AFTER_S`] from the restart
/// before it ends, however long the watch was silent before the cut.
#[test]
fn resumed_to_silence_the_run_listens_its_stop_after_the_restart() {
    let h = heard(&beats(&[(0.0, CUT_AT - 300.0)]), BEAT_S);
    let restart = Some(CUT_AT);
    let later = |s: f64| CUT_AT + s;
    assert_eq!(h.ending(later(300.0), 0.0), Some(Ending::Stopped));
    assert_eq!(h.ending_since(later(300.0), 0.0, restart), None);
    assert_eq!(
        h.ending_since(later(STOP_AFTER_S - 1.0), 0.0, restart),
        None
    );
    assert_eq!(
        h.ending_since(later(STOP_AFTER_S), 0.0, restart),
        Some(Ending::Stopped)
    );
    // A run of beats after the restart rejoins the run, as ever.
    let back = heard(
        &beats(&[(0.0, CUT_AT - 300.0), (later(100.0), later(101.0))]),
        BEAT_S,
    );
    assert!(back.last_s > Some(CUT_AT));
    assert_eq!(back.ending_since(later(STOP_AFTER_S), 0.0, restart), None);
    // Fewer than [`RUN_BEATS`] good beats are no run: here one fewer.
    let few = (RUN_BEATS - 2) as f64 * BEAT_S;
    let click = heard(
        &beats(&[(0.0, CUT_AT - 300.0), (later(100.0), later(100.0) + few)]),
        BEAT_S,
    );
    assert_eq!(click.last_s, h.last_s);
}

/// Resumed to silence and then stopped, the watch stopped somewhere
/// between its last beat and the restart: the reserve is a range, from
/// the first beat to each, and the words say both.
#[test]
fn stopped_unheard_the_reserve_is_a_range() {
    let h = heard(&beats(&[(0.0, CUT_AT - 300.0)]), BEAT_S);
    let r = run(&h, Ending::Stopped, "DU").cut(&[cut()], None, &[cut()], None);
    let u = r.stopped_unheard.clone().expect("stopped unheard");
    assert_eq!(u.restart_s, CUT_AT);
    assert!((r.run_s - 3300.0).abs() < 1e-6);
    assert!((u.run_to_restart_s - (CUT_AT + GAP)).abs() < 1e-6);
    assert_eq!(r.run_words(), "between 55 min 00 s and 3 h 00 min");
    assert_eq!(
        u.stopped_text_in(&r, &chrono::Utc),
        "Stopped between 10 Dec 00:55 and 10 Dec 03:00"
    );
    assert_eq!(r.ran(), "Ran between 55 min 00 s and 3 h 00 min");
    assert!(
        r.sentence("DU").starts_with(
            "Power reserve between 55 min 00 s and 3 h 00 min in DU. Stopped between "
        ),
        "{}",
        r.sentence("DU")
    );
    // Stopped by hand, or still heard after the restart: no range.
    let by_hand = run(&h, Ending::ByHand, "DU").cut(&[cut()], None, &[cut()], None);
    assert_eq!(by_hand.stopped_unheard, None);
    let after = heard(&beats(&[(0.0, CUT_AT + 50.0)]), BEAT_S);
    let r = run(&after, Ending::Stopped, "DU").cut(&[cut()], None, &[cut()], None);
    assert_eq!(r.stopped_unheard, None);
}

/// The stop inside the break names a position only when the stand's
/// read-back at the restart agrees within 1° with the position it held
/// at the cut; with none, or one that moved, or of another position, none.
#[test]
fn a_stop_unheard_names_its_position_only_on_an_agreeing_read_back() {
    let h = heard(&beats(&[(0.0, CUT_AT - 300.0)]), BEAT_S);
    let stopped_in = |rb: Option<&ReadBack>| {
        run(&h, Ending::Stopped, "CL")
            .cut(&[cut()], None, &[cut()], rb)
            .stopped_unheard
            .unwrap()
            .stopped_in
    };
    assert_eq!(stopped_in(None), None);
    assert_eq!(
        stopped_in(Some(&read_back(Position::H6, 1.0))),
        Some("CL".into())
    );
    assert_eq!(stopped_in(Some(&read_back(Position::H6, 1.01))), None);
    assert_eq!(stopped_in(Some(&read_back(Position::H9, 0.0))), None);
    let outside = ReadBack {
        rotation_moved_deg: None,
        ..read_back(Position::H6, 0.0)
    };
    assert_eq!(stopped_in(Some(&outside)), None);
}

/// A cycled run: the position named is the visit the stand held at the
/// cut, the cycle's own stop position follows the same rule, and a pause
/// holding the cut is dropped with its position.
#[test]
fn a_cycled_run_names_the_visit_held_at_the_cut() {
    let mut c = cycle::Cycle::start(&Position::ALL, 20.0, 60.0, 0.0).unwrap();
    c.turned(80.0, 83.0); // to DD, held through the cut
    let h = Heard {
        first_s: Some(0.0),
        last_s: Some(CUT_AT - 10.0),
        pauses: vec![Pause {
            from_s: 40.0,
            to_s: 40.0 + PAUSE_S,
        }],
    };
    let mut r = run(&h, Ending::Stopped, "");
    c.keep(&mut r);
    assert_eq!(r.cycle.as_ref().unwrap().stopped_in.as_deref(), Some("DD"));
    let r = r.cut(
        &[cut()],
        None,
        &[cut()],
        Some(&read_back(Position::CB, 0.5)),
    );
    let u = r.stopped_unheard.as_ref().unwrap();
    assert_eq!(u.stopped_in.as_deref(), Some("DD"));
    assert_eq!(r.cycle.as_ref().unwrap().stopped_in.as_deref(), Some("DD"));
    // Unread at the restart, neither names a position.
    let mut r = run(&h, Ending::Stopped, "");
    c.keep(&mut r);
    let r = r.cut(&[cut()], None, &[cut()], None);
    assert_eq!(r.cycle.as_ref().unwrap().stopped_in, None);
    // A pause holding the cut goes with its position; one before stays.
    let h = Heard {
        pauses: vec![
            Pause {
                from_s: 40.0,
                to_s: 40.0 + PAUSE_S,
            },
            Pause {
                from_s: CUT_AT - 10.0,
                to_s: CUT_AT + 30.0,
            },
        ],
        last_s: Some(5000.0),
        ..h
    };
    let mut r = run(&h, Ending::ByHand, "");
    c.keep(&mut r);
    assert_eq!(r.cycle.as_ref().unwrap().pause_positions.len(), 2);
    let r = r.cut(&[cut()], None, &[cut()], None);
    assert_eq!(r.pauses.len(), 1);
    assert_eq!(r.pauses[0].from_s, 40.0);
    assert_eq!(
        r.cycle.as_ref().unwrap().pause_positions,
        [Some("DU".to_string())]
    );
}

/// The breaks and the range are kept in `power-reserve.json` and read
/// back; a file without them reads as before, and one without breaks
/// writes neither key.
#[test]
fn breaks_and_the_range_are_kept_and_read_back() {
    let h = heard(&beats(&[(0.0, CUT_AT - 300.0)]), BEAT_S);
    let r = run(&h, Ending::Stopped, "CL").cut(
        &[cut()],
        None,
        &[cut()],
        Some(&read_back(Position::H6, 0.0)),
    );
    let json = r.to_json();
    assert!(json.contains("\"reason\": \"app_stopped\""), "{json}");
    assert_eq!(Results::from_json(&json).unwrap(), r);
    let plain = run(&h, Ending::Stopped, "CL");
    let json = plain.to_json();
    assert!(!json.contains("breaks") && !json.contains("stopped_unheard"));
    assert_eq!(Results::from_json(&json).unwrap(), plain);
}

/// [`super::super::of_test`] keeps true time through a break the clock
/// log doesn't show, as the hours do: the run time holds its gap.
#[test]
fn a_tests_run_time_holds_a_breaks_gap() {
    let b = beats(&[(0.0, CUT_AT - 1.0), (CUT_AT + 1.0, 5000.0)]);
    let log = crate::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        sample_rate: 48_000,
        duration_s: 5000.0,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: b,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: vec![],
    };
    let r = super::super::of_test(
        &log,
        &log,
        None,
        &[cut()],
        Ending::ByHand,
        STARTED,
        "DU",
        true,
    )
    .unwrap();
    assert!((r.run_s - (5000.0 + GAP)).abs() < 1e-6, "{}", r.run_s);
}

/// A watch silent for [`STOP_AFTER_S`] or more at the cut was heard to
/// stop before it: the stop is known, so no range (Hugh 153, Norm 182).
#[test]
fn a_stop_heard_before_the_cut_is_no_range() {
    let h = heard(&beats(&[(0.0, CUT_AT - STOP_AFTER_S - 1.0)]), BEAT_S);
    let r = run(&h, Ending::Stopped, "DU").cut(&[cut()], None, &[cut()], None);
    assert_eq!(r.stopped_unheard, None);
    assert!(
        r.ending_text().starts_with("No beat heard since "),
        "{}",
        r.ending_text()
    );
    assert!(!r.run_words().starts_with("between"));
    // Exactly `STOP_AFTER_S` of silence before the cut is a heard stop.
    let h = heard(&beats(&[(0.0, CUT_AT - STOP_AFTER_S)]), BEAT_S);
    assert_eq!(h.last_s, Some(CUT_AT - STOP_AFTER_S));
    let r = run(&h, Ending::Stopped, "DU").cut(&[cut()], None, &[cut()], None);
    assert_eq!(r.stopped_unheard, None);
    // Just under it, the stop may have come in the break: a range.
    let h = heard(&beats(&[(0.0, CUT_AT - STOP_AFTER_S + 1.0)]), BEAT_S);
    let r = run(&h, Ending::Stopped, "DU").cut(&[cut()], None, &[cut()], None);
    assert!(r.stopped_unheard.is_some());
}

/// A cycled run's visit that holds a cut is split there: the first part
/// ends at the cut, the second, of the same position, is measured from
/// the restart (nothing turned, so no new Settle). Visits away from it
/// stay as they were (Norm 180 on #3071).
#[test]
fn a_visit_holding_a_cut_is_split_there() {
    let mut c = cycle::Cycle::start(&Position::ALL, 20.0, 60.0, 0.0).unwrap();
    c.turned(80.0, 83.0); // to DD at 83, held through the cut
    let h = heard(&beats(&[(0.0, 5000.0)]), BEAT_S);
    let mut r = run(&h, Ending::ByHand, "");
    c.keep(&mut r);
    let r = r.cut(&[cut()], None, &[cut()], None);
    let v = &r.cycle.as_ref().unwrap().visits;
    assert_eq!(v.len(), 3, "{v:?}");
    assert_eq!((v[0].position.as_str(), v[0].to_s), ("DU", Some(80.0)));
    assert_eq!(
        (
            v[1].position.as_str(),
            v[1].from_s,
            v[1].measure_from_s,
            v[1].to_s
        ),
        ("DD", 83.0, 103.0, Some(CUT_AT))
    );
    assert_eq!(
        (
            v[2].position.as_str(),
            v[2].from_s,
            v[2].measure_from_s,
            v[2].to_s
        ),
        ("DD", CUT_AT, CUT_AT, None)
    );
    // A cut inside a Settle leaves the first part nothing to measure.
    let c = cycle::Cycle::start(&Position::ALL, 20.0, 60.0, CUT_AT - 5.0).unwrap();
    let mut r = run(&h, Ending::ByHand, "");
    c.keep(&mut r);
    let r = r.cut(&[cut()], None, &[cut()], None);
    let v = &r.cycle.as_ref().unwrap().visits;
    assert_eq!((v[0].measure_from_s, v[0].to_s), (CUT_AT, Some(CUT_AT)));
    assert_eq!(v[1].measure_from_s, CUT_AT);
}

/// Cuts given out of order are taken in order: the restart is the first
/// after the last beat (Vernon 252). A negative gap (the computer's clock
/// set back across the cut) is kept as none, in the run and its file.
#[test]
fn cuts_are_taken_in_order_and_a_negative_gap_is_none() {
    let later = Break {
        audio_s: CUT_AT + 100.0,
        gap_s: GAP,
    };
    let breaks = [cut(), later];
    let h = heard(&beats(&[(0.0, CUT_AT - 300.0)]), BEAT_S);
    let r = run(&h, Ending::Stopped, "DU").cut(&[later, cut()], None, &breaks, None);
    assert_eq!(r.breaks[0].audio_s, CUT_AT);
    assert_eq!(r.stopped_unheard.as_ref().unwrap().restart_s, CUT_AT);
    let back = Break {
        audio_s: CUT_AT,
        gap_s: -5.0,
    };
    let r = run(&h, Ending::Stopped, "DU").cut(&[back], None, &[back], None);
    assert_eq!(r.breaks[0].gap_s, 0.0);
    assert!(r.to_json().contains("\"gap_s\": 0.0"), "{}", r.to_json());
    assert_eq!(
        r.breaks[0].text(),
        "Not listened to while the app wasn't running"
    );
}
