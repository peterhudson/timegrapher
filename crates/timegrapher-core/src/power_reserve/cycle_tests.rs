use super::*;
use crate::beats::Beat;
use crate::power_reserve::{heard, STOP_AFTER_S};

/// One beat at 28,800 bph.
const BEAT_S: f64 = 0.125;
/// The visits these tests use: a 20 s Settle and 60 s Each Position.
const SETTLE: f64 = 20.0;
const EACH: f64 = 60.0;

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

fn six(at_s: f64) -> Cycle {
    Cycle::start(&Position::ALL, SETTLE, EACH, at_s).unwrap()
}

/// A visit is the Settle then Each Position; the turn to the next
/// position is due once both have run, while the watch is heard.
#[test]
fn a_turn_is_due_after_the_settle_and_each_position() {
    let c = six(0.0);
    let h = heard(&beats(&[(0.0, 79.9)]), BEAT_S);
    assert_eq!(c.next(&h, 79.9, BEAT_S), Next::Stay);
    let h = heard(&beats(&[(0.0, 80.0)]), BEAT_S);
    assert_eq!(c.next(&h, 80.0, BEAT_S), Next::Turn(Position::CB));
}

/// The cycle goes round the positions in their order, DU DD CD CL CU CR
/// and back to DU, and each visit is timed from its own arrival.
#[test]
fn the_cycle_goes_round_in_order() {
    let mut c = six(0.0);
    let mut at = 0.0;
    let mut order = Vec::new();
    for _ in 0..7 {
        let due = at + SETTLE + EACH;
        let h = heard(&beats(&[(0.0, due)]), BEAT_S);
        assert_eq!(c.next(&h, due - 1.0, BEAT_S), Next::Stay);
        let Next::Turn(p) = c.next(&h, due, BEAT_S) else {
            panic!("a turn is due at {due}");
        };
        order.push(p.common());
        c.turned(due, due + 3.0);
        at = due + 3.0;
    }
    assert_eq!(order, ["DD", "CD", "CL", "CU", "CR", "DU", "DD"]);
    assert_eq!(c.visits.len(), 8);
    assert_eq!(c.visits[1].from_s, 83.0);
    assert_eq!(c.visits[1].measure_from_s, 103.0);
    assert_eq!(c.visits[0].to_s, Some(80.0));
    // Round once and on: each position is named once, in visit order.
    let mut r = results(at, Ending::Stopped, &[]);
    c.keep(&mut r);
    assert_eq!(r.position, "DU DD CD CL CU CR");
}

/// Norm 175 Q4: a due turn starts only while the watch is heard, its last
/// beat no more than one and a half beats old. A watch gone quiet waits.
#[test]
fn a_due_turn_waits_while_the_watch_is_unheard() {
    let c = six(0.0);
    let h = heard(&beats(&[(0.0, 85.0)]), BEAT_S);
    assert_eq!(
        c.next(&h, 85.0 + 1.5 * BEAT_S, BEAT_S),
        Next::Turn(Position::CB)
    );
    assert_eq!(c.next(&h, 85.0 + 1.6 * BEAT_S, BEAT_S), Next::Unheard);
    assert_eq!(c.next(&h, 85.0 + 20.0, BEAT_S), Next::Unheard);
    // Nothing heard at all: no turn either.
    assert_eq!(c.next(&heard(&[], BEAT_S), 85.0, BEAT_S), Next::Unheard);
}

/// With one side heard alone the last beat is up to two beats old while
/// the watch runs, so its turn may start one beat later (#4134).
#[test]
fn a_due_turn_comes_while_one_side_is_heard() {
    let c = six(0.0);
    let mut one_side = beats(&[(0.0, 85.0)]);
    one_side.retain(|b| b.index % 2 == 0);
    let h = heard(&one_side, BEAT_S);
    let turn = Next::Turn(Position::CB);
    assert_eq!(c.next(&h, 85.0 + 2.4 * BEAT_S, BEAT_S), turn);
    assert_eq!(c.next(&h, 85.0 + 2.6 * BEAT_S, BEAT_S), Next::Unheard);
    // Both sides back: by the shorter limit again.
    let both = beats(&[(85.0, 87.0)]);
    one_side.extend(&both[1..]);
    let h = heard(&one_side, BEAT_S);
    assert_eq!(c.next(&h, 87.0 + 1.6 * BEAT_S, BEAT_S), Next::Unheard);
}

/// After [`PAUSE_S`] of silence the position is held, whether or not a
/// turn was due; fewer than [`super::super::RUN_BEATS`] beats back don't
/// end the hold.
#[test]
fn a_silence_of_the_pause_holds_the_position() {
    let c = six(0.0);
    let h = heard(&beats(&[(0.0, 30.0)]), BEAT_S);
    assert_eq!(c.next(&h, 30.0 + PAUSE_S - 0.1, BEAT_S), Next::Stay);
    assert_eq!(c.next(&h, 30.0 + PAUSE_S, BEAT_S), Next::Held);
    assert_eq!(c.next(&h, 200.0, BEAT_S), Next::Held);
    // Seven beats back are not the watch: still held.
    let h = heard(
        &beats(&[(0.0, 30.0), (200.0, 200.0 + 6.0 * BEAT_S)]),
        BEAT_S,
    );
    assert_eq!(c.next(&h, 200.0 + 6.0 * BEAT_S, BEAT_S), Next::Held);
}

/// Beats back as a run of [`super::super::RUN_BEATS`] after a hold rejoin
/// the run, and the cycle turns on at once to the next position, even
/// with the visit not yet run out.
#[test]
fn beats_back_after_a_hold_turn_on_to_the_next_position() {
    let c = six(0.0);
    let back = 50.0 + 7.0 * BEAT_S;
    let h = heard(&beats(&[(0.0, 10.0), (50.0, back)]), BEAT_S);
    assert_eq!(h.pauses.len(), 1);
    assert_eq!(c.next(&h, back, BEAT_S), Next::Turn(Position::CB));
    // A pause that ended before this visit began doesn't.
    let mut c = six(0.0);
    c.turned(60.0, 63.0);
    let h = heard(&beats(&[(0.0, 10.0), (50.0, 70.0)]), BEAT_S);
    assert_eq!(c.next(&h, 70.0, BEAT_S), Next::Stay);
    // A second hold, in this visit, ends the same way: the latest pause
    // counts, not the first (Vernon 247 on #3066).
    let back = 110.0 + 7.0 * BEAT_S;
    let h = heard(&beats(&[(0.0, 10.0), (50.0, 70.0), (110.0, back)]), BEAT_S);
    assert_eq!(h.pauses.len(), 2);
    assert_eq!(c.next(&h, back, BEAT_S), Next::Turn(Position::H9));
}

/// A cycle of one position never turns: today's Power Reserve Test.
#[test]
fn one_position_never_turns() {
    let c = Cycle::start(&[Position::H6], SETTLE, EACH, 0.0).unwrap();
    let h = heard(&beats(&[(0.0, 500.0)]), BEAT_S);
    assert_eq!(c.next(&h, 500.0, BEAT_S), Next::Stay);
    // Its silence is still a hold (Vernon 247 on #3066).
    assert_eq!(c.next(&h, 500.0 + PAUSE_S, BEAT_S), Next::Held);
    assert!(Cycle::start(&[], SETTLE, EACH, 0.0).is_none());
}

/// Norm 193 on #3114: a turn to the position already held is no turn. A
/// list that ends where it begins, CL 4H30 DD CL, goes from its last CL
/// on to 4H30, never CL to CL with a fresh Settle; a list of one position
/// twice never turns.
#[test]
fn a_turn_to_the_position_held_is_skipped() {
    let list = [Position::H6, Position::H4h30, Position::CB, Position::H6];
    let mut c = Cycle::start(&list, SETTLE, EACH, 0.0).unwrap();
    let mut at = 0.0;
    let mut order = Vec::new();
    for _ in 0..5 {
        let due = at + SETTLE + EACH;
        let h = heard(&beats(&[(0.0, due)]), BEAT_S);
        let Next::Turn(p) = c.next(&h, due, BEAT_S) else {
            panic!("a turn is due at {due}");
        };
        order.push(p.common());
        c.turned(due, due + 3.0);
        at = due + 3.0;
    }
    assert_eq!(order, ["4H30", "DD", "CL", "4H30", "DD"]);
    assert!(c.visits.windows(2).all(|v| v[0].position != v[1].position));
    let twice = Cycle::start(&[Position::H6, Position::H6], SETTLE, EACH, 0.0).unwrap();
    let h = heard(&beats(&[(0.0, 500.0)]), BEAT_S);
    assert_eq!(twice.next(&h, 500.0, BEAT_S), Next::Stay);
}

/// A cycle with visits: DU from 0, a turn 80 to 83, DD from 83, a turn
/// 163 to 166, CD from 166 on.
fn three_visits() -> Cycle {
    let mut c = six(0.0);
    c.turned(80.0, 83.0);
    c.turned(163.0, 166.0);
    c
}

/// A run's results with its first and last beat, ending and pauses.
fn results(last_s: f64, ending: Ending, pauses: &[(f64, f64)]) -> Results {
    let mut h = heard(&beats(&[(0.0, 1.0)]), BEAT_S);
    h.last_s = Some(last_s);
    h.pauses = pauses
        .iter()
        .map(|&(from_s, to_s)| crate::power_reserve::Pause { from_s, to_s })
        .collect();
    Results::of(&h, ending, "2026-12-09T22:00:00Z", "DU", true, |s| s).unwrap()
}

/// The record names the position of every pause and of the stop, from
/// the visit holding its last beat; one inside a turn is named none.
#[test]
fn the_record_names_the_position_of_each_pause_and_the_stop() {
    let c = three_visits();
    let mut r = results(
        170.0,
        Ending::Stopped,
        &[(40.0, 75.0), (100.0, 140.0), (81.0, 120.0)],
    );
    c.keep(&mut r);
    let k = r.cycle.as_ref().unwrap();
    // It stopped in the third visit: `position` names the three it
    // stood in, the cycle names all six (Felix 39 on #3066).
    assert_eq!(r.position, "DU DD CD");
    assert_eq!(k.positions, ["DU", "DD", "CD", "CL", "CU", "CR"]);
    assert_eq!((k.settle_s, k.each_s), (SETTLE, EACH));
    assert_eq!(
        k.pause_positions,
        [Some("DU".to_string()), Some("DD".to_string()), None]
    );
    assert_eq!(k.stopped_in.as_deref(), Some("CD"));
    assert_eq!(k.visits.len(), 3);
    assert_eq!(k.visits[2].to_s, None);
    // Each visit's edges: its arrival is in it, the next turn's start
    // isn't.
    assert_eq!(c.position_at(83.0), Some("DD"));
    assert_eq!(c.position_at(162.9), Some("DD"));
    assert_eq!(c.position_at(163.0), None);
    assert_eq!(c.position_at(-1.0), None);
}

/// Only a run that stopped names a stop: one ended by hand or at the
/// limit doesn't, nor one whose last beat fell in a turn.
#[test]
fn only_a_stop_names_where_it_stopped() {
    let c = three_visits();
    for ending in [Ending::ByHand, Ending::Limit, Ending::StopNotConfirmed] {
        let mut r = results(170.0, ending, &[]);
        c.keep(&mut r);
        assert_eq!(r.cycle.unwrap().stopped_in, None, "{ending:?}");
    }
    let mut r = results(164.0, Ending::Stopped, &[]);
    c.keep(&mut r);
    assert_eq!(r.cycle.unwrap().stopped_in, None);
}

/// `power-reserve.json` keeps the cycle and reads it back; a run that
/// didn't cycle leaves it out, and a file written before it reads as
/// none (power-reserve/1, additive).
#[test]
fn the_cycle_is_kept_in_the_results_file() {
    let mut r = results(STOP_AFTER_S, Ending::Stopped, &[(40.0, 75.0)]);
    let plain = r.to_json();
    assert!(!plain.contains("cycle"), "{plain}");
    assert_eq!(Results::from_json(&plain).unwrap().cycle, None);
    three_visits().keep(&mut r);
    let back = Results::from_json(&r.to_json()).unwrap();
    assert_eq!(back, r);
    assert!(back.cycle.is_some());
}

/// A turn that fails part way ends the visit before it where the turn
/// began; the watch is then in no position the cycle names, so a stop
/// after it names none, and the visits kept say where each position was.
#[test]
fn a_lost_turn_ends_its_visit_and_names_no_position_after() {
    let mut c = six(0.0);
    assert_eq!(c.here(), Some("DU"));
    c.turned(80.0, 83.0);
    assert_eq!(c.here(), Some("DD"));
    c.lost(163.0);
    assert_eq!(c.here(), None);
    assert_eq!(c.position_at(100.0), Some("DD"));
    assert_eq!(c.position_at(170.0), None);
    let mut r = results(200.0, Ending::Stopped, &[]);
    c.keep(&mut r);
    let kept = r.cycle.unwrap();
    assert_eq!(kept.stopped_in, None, "stopped after the lost turn");
    assert_eq!(kept.visits[1].to_s, Some(163.0));
    assert_eq!(kept.visits.len(), 2);
}

/// Held in one position, its words give no time in it: it is held there
/// throughout (#3706).
#[test]
fn a_run_held_in_one_position_says_no_time_in_it() {
    use crate::position_names::PositionNames;
    let c = Cycle::start(&[Position::CH], 20.0, 60.0, 0.0).unwrap();
    let names = PositionNames::Crown;
    assert_eq!(c.text(names), "The stand holds the watch in DU.");
    let mut r = results(30.0, Ending::Stopped, &[]);
    c.keep(&mut r);
    assert_eq!(
        r.cycle.unwrap().text(names),
        "The stand held the watch in one position. The watch stopped in Dial Up (DU)."
    );
}

/// The cycle's words for the run's Info, whole, in the user's Position
/// Names (Hugh 167 on #3114): running, the positions it turns through,
/// as the Positions menu names them; ended, the visit and the position
/// the watch stopped in where the record names one.
#[test]
fn the_cycle_says_its_positions_visit_and_stop_whole() {
    use crate::position_names::PositionNames;
    let c = six(0.0);
    assert_eq!(
        c.text(PositionNames::Crown),
        "The stand turns the watch through DU, DD, CD, CL, CU, CR, 1 min in each after a 20 s settle."
    );
    assert_eq!(
        c.text(PositionNames::HourDown),
        "The stand turns the watch through DU, DD, 3 Down, 12 Down, 9 Down, 6 Down, 1 min in each after a 20 s settle."
    );
    let ended = "The stand turned the watch, 1 min in each position after a 20 s settle.";
    let mut r = results(30.0, Ending::Stopped, &[]);
    c.keep(&mut r);
    let kept = r.cycle.unwrap();
    assert_eq!(
        kept.text(PositionNames::Crown),
        format!("{ended} The watch stopped in Dial Up (DU).")
    );
    let mut r = results(30.0, Ending::ByHand, &[]);
    c.keep(&mut r);
    assert_eq!(r.cycle.unwrap().text(PositionNames::Crown), ended);
    assert_eq!(
        codes_in("DU DD CD CL", PositionNames::HourDown),
        "DU, DD, 3 Down, 12 Down"
    );
    assert_eq!(c.last_held(), "DU");
}

/// Stopped inside the Settle after a turn, a run was read last to the
/// turn's start, a visit left out or never settled passed over; from the
/// Settle's end on, and where nothing was read, it says none (#3681).
#[test]
fn a_run_stopped_in_a_settle_was_read_last_before_the_turn() {
    let v = |from_s: f64, to_s: Option<f64>| Visit {
        position: "DU".into(),
        from_s,
        measure_from_s: from_s + SETTLE,
        to_s,
        held: Vec::new(),
        left_out: None,
    };
    let out = |mut v: Visit| {
        v.left_out = Some(LeftOut::Moved);
        v
    };
    let two = [v(50.0, Some(150.0)), v(155.0, None)];
    for (end_s, want) in [
        (155.3, Some(150.0)),
        (174.9, Some(150.0)),
        (175.0, None),
        (400.0, None),
    ] {
        assert_eq!(read_before_settle(&two, end_s), want, "{end_s}");
    }
    // The visit between them slipped, or was left inside its Settle.
    let (first, last) = (v(50.0, Some(150.0)), v(255.0, None));
    let slipped = [first.clone(), out(v(155.0, Some(250.0))), last.clone()];
    assert_eq!(read_before_settle(&slipped, 256.0), Some(150.0));
    let short = [first.clone(), v(235.0, Some(250.0)), last.clone()];
    assert_eq!(read_before_settle(&short, 256.0), Some(150.0));
    // The newest one slipped, the first still settling, and no visit.
    let newest = [first, out(last)];
    assert_eq!(read_before_settle(&newest, 256.0), None);
    assert_eq!(read_before_settle(&two[1..], 156.0), None);
    assert_eq!(read_before_settle(&[], 156.0), None);
}

/// A cycled run reads each visit after its Settle, and leaves out the
/// rest of the take: what came before the run, each turn and its Settle,
/// and anything after a lost turn (Norm 207 on #3163).
#[test]
fn a_cycled_run_reads_each_visit_after_its_settle_and_leaves_out_the_rest() {
    let v = |from_s: f64, to_s: Option<f64>| Visit {
        position: "DU".into(),
        from_s,
        measure_from_s: from_s + SETTLE,
        to_s,
        held: Vec::new(),
        left_out: None,
    };
    // On at 50 s, a turn from 150 s to 155 s, then on to the end.
    let visits = [v(50.0, Some(150.0)), v(155.0, None)];
    assert_eq!(measured(&visits, 400.0), [(70.0, 150.0), (175.0, 400.0)]);
    assert_eq!(left_out(&visits, 400.0), [(0.0, 70.0), (150.0, 175.0)]);
    // Lost on the second turn: the rest of the take is left out.
    let lost = [v(50.0, Some(150.0)), v(155.0, Some(300.0))];
    assert_eq!(
        left_out(&lost, 400.0),
        [(0.0, 70.0), (150.0, 175.0), (300.0, 400.0)]
    );
    // Before the first Settle has run out nothing is read.
    assert!(measured(&visits, 60.0).is_empty());
    assert_eq!(left_out(&visits, 60.0), [(0.0, 60.0)]);
}

/// Norm 245 point 4, test 4 (#3285): an E-STOP mid-visit. The visit's
/// counted time is still Each Position, the next turn comes the held
/// stretch's length later, and no position is named inside it.
#[test]
fn a_visit_held_by_the_e_stop_gets_its_time_back() {
    let (du, dd) = (Position::CH, Position::CB);
    let mut c = Cycle::start(&[du, dd], 10.0, 60.0, 0.0).unwrap();
    let heard = |now: f64| Heard {
        first_s: Some(0.0),
        last_s: Some(now),
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };
    // Held at 30 s, All Clear at 50 s, its settle to 60 s.
    c.hold(30.0);
    assert!(c.is_held());
    assert_eq!(c.next(&heard(90.0), 90.0, 0.2), Next::Stay, "held");
    c.unhold(60.0);
    assert!(!c.is_held());
    // 20 s counted before, 40 s owed after: the turn is due at 100 s,
    // not at 70 s.
    assert_eq!(c.next(&heard(99.9), 99.9, 0.2), Next::Stay);
    assert_eq!(c.next(&heard(100.1), 100.1, 0.2), Next::Turn(dd));
    let counted: f64 = measured(c.visits(), 100.0).iter().map(|(a, b)| b - a).sum();
    assert!((counted - 60.0).abs() < 1e-9, "{counted}");
    assert_eq!(measured(c.visits(), 100.0), [(10.0, 30.0), (60.0, 100.0)]);
    assert_eq!(c.position_at(45.0), None, "no position while held");
    assert_eq!(c.position_at(65.0), Some(du.common()));
    assert!(left_out(c.visits(), 100.0).contains(&(30.0, 60.0)));
}

/// Norm 258 section 2 on #3348: held while Set Up changed the stand's
/// set-up, the visit measures its whole Each Position again from the end
/// of the settle, and nothing of it before the hold is measured or named.
#[test]
fn a_visit_held_while_set_up_changed_the_stand_measures_it_all_again() {
    let (du, dd) = (Position::CH, Position::CB);
    let mut c = Cycle::start(&[du, dd], 10.0, 60.0, 0.0).unwrap();
    let heard = |now: f64| Heard {
        first_s: Some(0.0),
        last_s: Some(now),
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };
    c.hold(30.0);
    assert_eq!(c.hold_whole(), Some(10.0));
    c.unhold(60.0);
    // 60 s counted from the settle's end: the turn is due at 120 s.
    assert_eq!(c.next(&heard(119.9), 119.9, 0.2), Next::Stay);
    assert_eq!(c.next(&heard(120.1), 120.1, 0.2), Next::Turn(dd));
    assert_eq!(measured(c.visits(), 120.0), [(60.0, 120.0)]);
    assert_eq!(c.position_at(20.0), None, "nothing before the hold named");
    // An E-STOP in the visit first (20 s, settled to 30 s), then a Set Up
    // at 40 s that changed the stand, settled to 70 s: the earlier hold
    // folds in, and the visit measures 60 s from 70 s (Vernon 388).
    let mut c = Cycle::start(&[du, dd], 10.0, 60.0, 0.0).unwrap();
    c.hold(20.0);
    c.unhold(30.0);
    c.hold(40.0);
    assert_eq!(c.hold_whole(), Some(10.0));
    c.unhold(70.0);
    assert_eq!(measured(c.visits(), 100.0), [(70.0, 100.0)]);
    assert_eq!(c.next(&heard(125.0), 125.0, 0.2), Next::Stay);
    assert_eq!(c.next(&heard(130.1), 130.1, 0.2), Next::Turn(dd));
    // Held in its settle, nothing was measured: nothing changes.
    let mut c = Cycle::start(&[du, dd], 10.0, 60.0, 0.0).unwrap();
    c.hold(5.0);
    assert_eq!(c.hold_whole(), None);
    // Not held: nothing.
    let mut c = Cycle::start(&[du, dd], 10.0, 60.0, 0.0).unwrap();
    assert_eq!(c.hold_whole(), None);
}

/// Vernon 362 on #3292: an E-STOP during a turn lands on the visit left,
/// which ends at the turn's start: the turn isn't measured.
#[test]
fn an_e_stop_during_a_turn_measures_nothing_of_the_turn() {
    let mut c = Cycle::start(&[Position::CH, Position::CB], 10.0, 60.0, 0.0).unwrap();
    c.hold(72.0);
    c.unhold(90.0);
    c.turned(70.0, 95.0);
    assert_eq!(measured(c.visits(), 200.0), [(10.0, 70.0), (105.0, 200.0)]);
}

/// Norm 262 on #3415: a visit the stand moved in gives nothing. It is cut
/// out as a mask is, a pause or a stop in it is in no position, and
/// `position` leaves out a position with no other visit; the record keeps
/// the visit, its times and why. The next turn is due at once.
#[test]
fn a_visit_left_out_gives_nothing_and_the_cycle_turns_on() {
    let mut c = six(0.0);
    c.turned(80.0, 83.0);
    let h = heard(&beats(&[(0.0, 104.0)]), BEAT_S);
    assert_eq!(c.next(&h, 104.0, BEAT_S), Next::Stay);
    assert_eq!(c.leave_out(LeftOut::Moved), Some(("DD", 83.0)));
    assert!(!c.settled(104.0), "never read again");
    assert_eq!(c.last_held(), "DD", "nearest there, though it slipped");
    assert_eq!(c.next(&h, 104.0, BEAT_S), Next::Turn(Position::H9));
    c.turned(104.0, 107.0);
    assert_eq!(measured(c.visits(), 150.0), [(20.0, 80.0), (127.0, 150.0)]);
    assert_eq!(
        left_out(c.visits(), 150.0),
        [(0.0, 20.0), (80.0, 127.0)],
        "cut out, never joined"
    );
    assert_eq!(unread_visits(c.visits(), 150.0), [(83.0, 104.0)]);
    let mut r = results(100.0, Ending::Stopped, &[(90.0, 130.0), (110.0, 145.0)]);
    c.keep(&mut r);
    assert_eq!(r.position, "DU CD");
    let k = r.cycle.as_ref().unwrap();
    assert_eq!(k.pause_positions, [None, Some("CD".to_string())]);
    assert_eq!(k.stopped_in, None);
    let v = &k.visits[1];
    assert_eq!((v.from_s, v.to_s), (83.0, Some(104.0)));
    assert_eq!(v.left_out, Some(LeftOut::Moved));
    assert!(k
        .text(PositionNames::HourDown)
        .ends_with(" Left out a Dial Down visit: the stand moved during it."));
    // Kept, and read back; a visit that held writes nothing new.
    let text = serde_json::to_string(&k.visits).unwrap();
    assert_eq!(text.matches("left_out").count(), 1, "{text}");
    assert!(text.contains(r#""left_out":"moved""#), "{text}");
    assert_eq!(serde_json::from_str::<Vec<Visit>>(&text).unwrap(), k.visits);
}

/// A turn that missed its position begins no visit to measure: the visit
/// before it stays, and the next turn is to the position after.
#[test]
fn a_missed_turn_leaves_out_its_visit_and_goes_to_the_next_position() {
    let mut c = six(0.0);
    c.missed(80.0);
    assert_eq!(c.last_held(), "DU");
    let h = heard(&beats(&[(0.0, 84.0)]), BEAT_S);
    assert_eq!(c.next(&h, 84.0, BEAT_S), Next::Turn(Position::H9));
    c.turned(84.0, 87.0);
    let kept: Vec<_> = (c.visits().iter())
        .map(|v| (v.position.as_str(), v.from_s, v.to_s, v.counts()))
        .collect();
    assert_eq!(
        kept,
        [
            ("DU", 0.0, Some(80.0), true),
            ("DD", 80.0, Some(80.0), false),
            ("CD", 87.0, None, true)
        ]
    );
    assert!(unread_visits(c.visits(), 90.0).is_empty(), "nothing heard");
}

/// The words, by Hugh 211 on #3415.
#[test]
fn a_visit_left_out_is_said_in_the_users_names() {
    let down = PositionNames::HourDown;
    assert_eq!(
        left_out_text("DD", LeftOut::Moved, down),
        "Left out a Dial Down visit: the stand moved during it"
    );
    assert_eq!(
        left_out_text("CD", LeftOut::NotRead, down),
        "Left out a 3 Down visit: the stand couldn't be read"
    );
    assert_eq!(
        goes_on_text("DD", LeftOut::Moved, down),
        "Left out a Dial Down visit: the stand moved during it. The run goes on."
    );
}

/// The stand is read as a visit's Settle ends, and after a hold's settle.
#[test]
fn a_visit_is_read_once_it_has_settled() {
    let mut c = six(0.0);
    assert!(!c.settled(19.9) && !c.measuring(19.9));
    assert!(c.settled(20.0) && c.measuring(20.1));
    assert!(!c.read_due(80.0), "a turn is to come");
    c.hold(30.0);
    assert!(!c.settled(40.0));
    c.unhold(60.0);
    assert!(!c.settled(59.0));
    assert!(c.settled(60.0));
}

/// Norm 262 on #3415, point 8: in one position the stand is read at the
/// end of each Each Position. A slip in the third leaves out only what
/// came since the last good read, and the stand turns back.
#[test]
fn one_position_keeps_what_came_before_its_last_good_read() {
    let mut c = Cycle::start(&[Position::H9], SETTLE, EACH, 0.0).unwrap();
    assert!(!c.read_due(79.0));
    assert_eq!(c.read_to(79.0), 0.0, "nothing read before its own read");
    assert!(c.read_due(80.0));
    c.held_to(81.0);
    assert!(!c.read_due(139.0));
    assert!(c.read_due(140.0));
    c.held_to(141.0);
    assert_eq!(c.read_to(190.0), 141.0);
    let h = heard(&beats(&[(0.0, 201.0)]), BEAT_S);
    assert_eq!(c.next(&h, 201.0, BEAT_S), Next::Stay);
    assert_eq!(c.leave_out(LeftOut::Moved), Some(("CD", 141.0)));
    assert_eq!(c.next(&h, 201.0, BEAT_S), Next::Turn(Position::H9));
    c.turned(201.0, 204.0);
    assert_eq!(measured(c.visits(), 230.0), [(20.0, 141.0), (224.0, 230.0)]);
    assert_eq!(unread_visits(c.visits(), 230.0), [(141.0, 201.0)]);
    assert_eq!(
        c.next(&h, 201.0, BEAT_S),
        Next::Stay,
        "back there, it stays"
    );
    // The new visit is read from its own start.
    assert!(!c.read_due(283.0) && c.read_due(284.0));
}

/// Every visit left out: the run is in no position, and its sentence says
/// so rather than leave the name blank (Felix 80 on #3523).
#[test]
fn a_run_with_every_visit_left_out_names_no_position() {
    let mut c = six(0.0);
    c.leave_out(LeftOut::NotRead);
    let mut r = results(17.0, Ending::ByHand, &[]);
    c.keep(&mut r);
    assert_eq!(r.position, "");
    let said = r.sentence(&codes_in(&r.position, PositionNames::HourDown));
    assert!(said.contains(" in no named position. "), "{said}");
}

/// A list that names a position twice, next to each other or at its two
/// ends: the turn asked for before the slip was read is the turn after it
/// too, and the next visit is kept in the position the stand was sent to
/// (Vernon 415 on #3523).
#[test]
fn a_slip_in_a_position_listed_twice_keeps_the_turn_asked_for() {
    let (du, dd) = (Position::CH, Position::CB);
    for (list, turns) in [
        ([du, dd, du], 2),
        ([du, dd, dd], 1),
        ([du, du, dd], 0),
        ([du, du, dd], 1),
    ] {
        let mut c = Cycle::start(&list, 10.0, 60.0, 0.0).unwrap();
        for k in 1..=turns {
            let at = 75.0 * f64::from(k);
            c.turned(at - 5.0, at);
        }
        let t = 75.0 * f64::from(turns) + 70.0;
        let h = heard(&beats(&[(0.0, t)]), BEAT_S);
        let asked = c.next(&h, t, BEAT_S);
        c.leave_out(LeftOut::Moved);
        assert_eq!(c.next(&h, t, BEAT_S), asked, "{list:?} after {turns}");
        c.turned(t, t + 5.0);
        let kept = Position::parse(&c.visits().last().unwrap().position);
        assert_eq!(kept.map(Next::Turn), Some(asked), "{list:?} after {turns}");
    }
}

/// [`measured_in`] gives [`measured`]'s own stretches, each under its
/// visit's position: a position come round to twice has both, one held by
/// the E-STOP its two parts, and the visit under way runs to the end asked.
#[test]
fn each_measured_stretch_is_in_its_visits_position() {
    let (du, dd) = (Position::CH, Position::CB);
    let mut c = Cycle::start(&[du, dd], 10.0, 60.0, 0.0).unwrap();
    c.turned(70.0, 73.0);
    c.hold(100.0);
    c.unhold(120.0);
    c.turned(163.0, 166.0);
    let read = measured_in(c.visits(), 200.0);
    assert_eq!(
        read,
        [
            (du, 10.0, 70.0),
            (dd, 83.0, 100.0),
            (dd, 120.0, 163.0),
            (du, 176.0, 200.0)
        ]
    );
    let spans: Vec<(f64, f64)> = read.iter().map(|&(_, a, b)| (a, b)).collect();
    assert_eq!(spans, measured(c.visits(), 200.0));
}

/// A visit ended in its Settle when nothing of it was measured: left, or
/// stopped in, before the Settle ran out, its Settle after an E-STOP
/// counted too. One under way hasn't ended.
#[test]
fn a_visit_with_nothing_measured_ended_in_its_settle() {
    let (du, dd) = (Position::CH, Position::CB);
    let mut c = Cycle::start(&[du, dd], 10.0, 60.0, 0.0).unwrap();
    c.turned(6.0, 9.0);
    assert_eq!(ended_in_settle(c.visits(), None), [(du, 0.0, 6.0)]);
    let stopped = |c: &Cycle, at: f64| ended_in_settle(c.visits(), Some(at));
    assert_eq!(stopped(&c, 19.0), [(du, 0.0, 6.0), (dd, 9.0, 19.0)]);
    assert_eq!(stopped(&c, 19.5), [(du, 0.0, 6.0)]);
    // Held at 12 s, All Clear at 20 s, settled at 30 s.
    c.hold(12.0);
    c.unhold(30.0);
    assert_eq!(stopped(&c, 25.0), [(du, 0.0, 6.0), (dd, 9.0, 25.0)]);
    assert_eq!(stopped(&c, 31.0), [(du, 0.0, 6.0)]);
}

/// A run that ends while the E-STOP holds it keeps its visit to where the
/// hold began: nothing held is measured, and a pause or a stop in it is in
/// no position. One ended mid-turn keeps the turn's start.
#[test]
fn a_run_ended_while_held_keeps_its_visit_to_the_hold() {
    let mut c = Cycle::start(&[Position::CH, Position::CB], 10.0, 60.0, 0.0).unwrap();
    c.hold(30.0);
    let kept = |c: &Cycle, last_beat_s: f64| {
        let pauses = [(20.0, 24.0), (35.0, 45.0)];
        let mut r = results(last_beat_s, Ending::Stopped, &pauses);
        c.keep(&mut r);
        r.cycle.unwrap()
    };
    let k = kept(&c, 50.0);
    assert_eq!(k.pause_positions, [Some("DU".to_string()), None]);
    assert_eq!(measured(&k.visits, 60.0), [(10.0, 30.0)]);
    assert_eq!(k.stopped_in, None);
    assert_eq!(kept(&c, 25.0).stopped_in.as_deref(), Some("DU"));
    c.lost(28.0);
    assert_eq!(measured(&kept(&c, 25.0).visits, 60.0), [(10.0, 28.0)]);
}

/// A visit left out is in no table of the take's positions: it has no
/// stretch, though its Settle ran out, and isn't said to have ended in its
/// Settle, though it did (#3483 joined with #3415).
#[test]
fn a_visit_left_out_is_in_no_table_of_positions() {
    let (du, dd) = (Position::CH, Position::CB);
    let mut c = Cycle::start(&[du, dd], 10.0, 60.0, 0.0).unwrap();
    c.leave_out(LeftOut::Moved);
    c.turned(70.0, 73.0);
    c.turned(143.0, 146.0);
    c.leave_out(LeftOut::NotRead);
    c.turned(150.0, 153.0);
    assert_eq!(
        measured_in(c.visits(), 200.0),
        [(dd, 83.0, 143.0), (dd, 163.0, 200.0)]
    );
    assert!(ended_in_settle(c.visits(), Some(200.0)).is_empty());
}

/// What a cycled run's cards don't read (#3484): the first turn, each
/// turn with the Settle after it, and a visit left sooner to its end. A
/// turn that failed is kept from its start to one Settle after the stand
/// stopped, and a run kept before that was reads back without one.
#[test]
fn a_cycled_runs_settlings_are_its_turns_with_their_settles() {
    let mut c = six(2.0);
    c.turned(82.0, 85.0);
    c.turned(95.0, 98.0);
    let want = [(0.0, 22.0), (82.0, 95.0), (95.0, 118.0)];
    assert_eq!(settlings(c.visits()), want);
    assert_eq!(c.lost_s(), None);
    c.lost(178.0);
    c.lost_at(181.0);
    let mut r = results(300.0, Ending::ByHand, &[]);
    c.keep(&mut r);
    let k = r.cycle.unwrap();
    assert_eq!(k.lost_s, Some((178.0, 201.0)));
    assert_eq!(settlings(&k.visits), want);
    let mut old = serde_json::to_value(&k).unwrap();
    old.as_object_mut().unwrap().remove("lost_s");
    assert_eq!(serde_json::from_value::<Cycled>(old).unwrap().lost_s, None);
}

/// A turn that missed settles on into the next one: the watch is in no
/// visit from its start until that one arrives (#3484).
#[test]
fn a_missed_turn_and_the_next_are_one_settling() {
    let mut c = six(0.0);
    assert_eq!(c.away(), None);
    c.missed(80.0);
    assert_eq!(c.away(), Some(80.0));
    c.turned(84.0, 87.0);
    assert_eq!(c.away(), None);
    assert_eq!(settlings(c.visits()), [(0.0, 20.0), (80.0, 107.0)]);
}

/// The beats of `stretches` read on a clock with `lost` in it.
fn heard_with_lost(stretches: &[(f64, f64)], lost: &[(f64, f64)]) -> Heard {
    let mut hearing = crate::power_reserve::Hearing::default();
    hearing.without(lost);
    hearing.update(&beats(stretches), BEAT_S)
}

/// The first whole second from `from` on at which `c` turns, its watch
/// heard throughout but for `lost`, as the app asks it.
fn turns_at(c: &Cycle, from: f64, lost: (f64, f64)) -> f64 {
    let mut hearing = crate::power_reserve::Hearing::default();
    let all = beats(&[(from - 200.0, lost.0), (lost.1, lost.1 + 200.0)]);
    (0..8000)
        .map(|k| from + f64::from(k))
        // Lost sound comes in no time at all: nothing is asked inside it.
        .filter(|t| *t <= lost.0 || *t >= lost.1)
        .find(|&t| {
            hearing.without(&[lost][..usize::from(t >= lost.1)]);
            let upto = all.partition_point(|b| b.time <= t);
            matches!(
                c.next(&hearing.update(&all[..upto], BEAT_S), t, BEAT_S),
                Next::Turn(_)
            )
        })
        .expect("a turn")
}

/// Norm 262's known answers on #3729: lost seconds are neither silence nor
/// measured, so the visit runs later by those lost after its Settle, and
/// the Settle counts them.
#[test]
fn a_visit_that_lost_sound_runs_later_by_what_it_lost() {
    // 10 s measured before the loss and 50 s after.
    assert_eq!(turns_at(&six(1000.0), 1000.0, (1030.0, 1150.0)), 1200.0);
    // Lost before the visit and into its Settle: nothing of it measured.
    assert_eq!(turns_at(&six(1000.0), 1000.0, (900.0, 1010.0)), 1080.0);
    // Lost over the end of the Settle: from the sound's return.
    assert_eq!(turns_at(&six(1000.0), 1000.0, (1010.0, 1100.0)), 1160.0);
    // From one second to past the ten minutes that end a run.
    for lost in [1.0, 29.0, 30.0, 60.0, 600.0, 7200.0] {
        let turned = turns_at(&six(1000.0), 1000.0, (1030.0, 1030.0 + lost));
        assert_eq!(turned, 1080.0 + lost, "{lost} s");
    }
}

/// Norm 262's known answers on #3729: a pause is 30 s or more of silence
/// listened to, its lost seconds left out, and one heard turns on at once.
#[test]
fn only_silence_listened_to_is_a_pause() {
    let read = |back: f64, lost: &[(f64, f64)]| {
        let last = back + 7.0 * BEAT_S;
        let h = heard_with_lost(&[(900.0, 1030.0), (back, last)], lost);
        (h.pauses.len(), six(1000.0).next(&h, last, BEAT_S))
    };
    let turn = Next::Turn(Position::CB);
    assert_eq!(read(1070.0, &[]), (1, turn), "40 s heard silent");
    // 20 s heard silent and 20 s lost.
    assert_eq!(read(1070.0, &[(1050.0, 1070.0)]), (0, Next::Stay));
    // 25 s heard silent, 120 s lost, 10 s heard silent.
    assert_eq!(read(1185.0, &[(1055.0, 1175.0)]), (1, turn));
    // Lost in pieces, they add up: 24 s heard silent of 40.
    let pieces = [(1035.0, 1045.0), (1050.0, 1056.0)];
    assert_eq!(read(1070.0, &pieces), (0, Next::Stay));
}

/// Held after 30 s of silence listened to, not of time; and a due turn
/// still waits until the watch is heard after sound was lost (#3729).
#[test]
fn a_loss_neither_holds_a_visit_nor_lets_it_turn_unheard() {
    let lost = [(1085.0, 1700.0)];
    let h = heard_with_lost(&[(900.0, 1085.0)], &lost);
    let c = six(1000.0);
    assert_eq!(c.next(&h, 1700.0, BEAT_S), Next::Unheard);
    assert_eq!(c.next(&h, 1729.0, BEAT_S), Next::Unheard);
    assert_eq!(c.next(&h, 1730.0, BEAT_S), Next::Held);
    // The run goes on: ten minutes with no beat are listened to first.
    assert_eq!(h.silent_s(1730.0), Some(30.0));
    assert_eq!(h.ending(1700.0 + STOP_AFTER_S - 1.0, 0.0), None);
    let ended = h.ending(1700.0 + STOP_AFTER_S, 0.0);
    assert_eq!(ended, Some(Ending::Stopped));
}
