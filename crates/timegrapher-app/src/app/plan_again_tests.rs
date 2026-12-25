//! A plan's Positions Test or Dynamic Poise whose stand slips (#3855,
//! Norm 262's ruling): the stand turns back to that position and it is
//! measured again, whole and once, with nobody asked; a second slip there,
//! or a stand that can't be read, stops the plan with no figure for it.

use super::*;
use crate::app::stand_turn::tests::{open_fakes_with, Fault, SLIPPED};
use timegrapher_core::position_names::PositionNames;

/// `step` alone in a plan, begun on a stand with `faults`, 2 s of Settle
/// and 10 s measured in each position.
fn begun(tag: &str, step: Step, faults: &[Fault]) -> Bench {
    let plan = Plan {
        name: "Again".into(),
        steps: vec![step],
    };
    let mut b = bench(tag, &[plan]);
    b.app.position_names = PositionNames::HourDown;
    open_fakes_with(&b.log, faults);
    b.timings(2.0, 10.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    b
}

/// [`begun`], heard until the test ends.
fn run(tag: &str, step: Step, faults: &[Fault]) -> Bench {
    let mut b = begun(tag, step, faults);
    hear_test_end(&mut b);
    b
}

fn poise(tag: &str, faults: &[Fault]) -> Bench {
    run(tag, Step::dynamic_poise(), faults)
}

fn positions(tag: &str, faults: &[Fault]) -> Bench {
    run(tag, Step::positions_test(Wind::FullWind), faults)
}

fn test_of(b: &Bench) -> &guided::Test {
    b.app.bench.test.guided.as_ref().unwrap()
}

/// The plan's one step ended with its take kept, by itself.
fn done(b: &mut Bench) {
    b.until_within(T0 + 600.0, "the step ended", 120, |a| {
        (a.bench.test.plan_run.as_ref()).is_some_and(|r| r.run.steps[0].ended.is_some())
    });
    assert!(b.run().stopped.is_none(), "{:?}", b.app.message);
    assert_eq!(test_of(b).stand_notes().count(), 0, "a good figure");
}

fn stopped(b: &mut Bench) {
    b.until_within(T0 + 600.0, "the plan stopped", 120, |a| {
        (a.bench.test.plan_run.as_ref()).is_some_and(|r| r.run.stopped.is_some())
    });
}

fn row_lines(b: &Bench) -> Vec<String> {
    b.app.running_rows_at(T0).unwrap().rows[0].left_out.clone()
}

/// The turns the stand made, by core's codes.
fn turned(b: &Bench) -> Vec<String> {
    let turns = b.turns().into_iter();
    turns.map(|t| t["turn ".len()..].to_string()).collect()
}

fn codes(order: &[Position]) -> Vec<String> {
    order.iter().map(|p| p.core().code().into()).collect()
}

/// `order` with the stop at `i` turned to twice.
fn again_at(order: &[Position], i: usize) -> Vec<String> {
    let mut want = codes(order);
    want.insert(i, want[i].clone());
    want
}

const DD_AGAIN: &str = "Turned back to measure Dial Down again: the stand moved during it";

/// Knocked part way through the third of eight poise stops: the stand
/// turns back to it, and the test ends whole. Every figure is what its
/// sound reads with the first try masked, and the first try is in the take,
/// not used.
#[test]
fn a_poise_stop_knocked_once_is_measured_again() {
    let order = &guided::POISE_ORDER;
    let third = order[2].core().code();
    let mut b = poise("poise-once", &[Fault::Slip(leak(format!("ends {third}")))]);
    assert_eq!(turned(&b), again_at(order, 2));
    let test = test_of(&b);
    assert_eq!(test.stretches().len(), 8);
    let figures = |t: &guided::Test| -> Vec<_> {
        let of = |r: &timegrapher_core::session::Reading| {
            (r.label.clone(), r.duration_s, r.measured(), r.bph)
        };
        t.readings.as_ref().unwrap().iter().map(of).collect()
    };
    let read = figures(test);
    assert_eq!(read.len(), 8);
    assert!(read.iter().all(|r| r.2.is_some()), "{read:?}");
    // Its first try: ten seconds right after the second stop's turn, whole.
    let (second, third) = (test.stretches()[1], test.stretches()[2]);
    let not_used = |u: &&(f64, f64, &str)| {
        u.2 == guided::NOT_USED_POISE && u.0 > second.2 + 1.0 && u.1 <= third.1
    };
    let tries: Vec<_> = b.app.bench.test.guided_unused.iter().collect();
    let first = **tries.iter().find(|u| not_used(u)).unwrap_or_else(|| {
        panic!("{second:?} {third:?}: {tries:?}");
    });
    assert!(first.1 - first.0 >= 10.0, "{first:?}");
    let log = b.app.guided_log().unwrap();
    let mut masks = b.app.bench.take.masked.clone();
    masks.push((first.0, first.1));
    let test = b.app.bench.test.guided.as_mut().unwrap();
    test.finish(&log, None, &masks);
    assert_eq!(figures(test), read, "the first try masked");
    done(&mut b);
}

/// Knocked twice in the same position: the plan stops, saying so, that
/// position has no figure, and the one before it stays.
#[test]
fn a_position_knocked_twice_stops_the_plan_with_no_figure_there() {
    let slips = [Fault::Slip("ends CB"), Fault::Slip("ends CB")];
    let mut b = begun("twice", Step::positions_test(Wind::FullWind), &slips);
    let said = format!("{DD_AGAIN}. The plan goes on.");
    let turns_back = |b: &mut Bench| b.app.message.as_ref().is_some_and(|m| m.0 == said);
    assert!(
        hear_no_frames(&mut b, 300, turns_back),
        "{:?}",
        b.app.message
    );
    hear_test_end(&mut b);
    stopped(&mut b);
    assert_eq!(turned(&b), ["CH", "CB", "CB"]);
    let said = format!("The plan stopped\nThe stand moved during Dial Down: {SLIPPED}.");
    assert_eq!(b.app.message.as_ref().unwrap().0, said);
    assert_eq!(row_lines(&b), [DD_AGAIN]);
    let test = test_of(&b);
    let measured: Vec<_> = test.stretches().iter().map(|s| s.0).collect();
    assert_eq!(measured, [Position::DialUp]);
    assert_eq!(test.readings.as_ref().unwrap().len(), 1);
    assert_eq!(test.stand_notes().count(), 0);
}

/// One knock in each of two positions, one of them the last: both are
/// measured again and the plan finishes, its row naming both.
#[test]
fn a_knock_in_each_of_two_positions_finishes() {
    let last = guided::ORDER[5].core();
    let slips = [
        Fault::Slip("ends CB"),
        Fault::Slip(leak(format!("ends {}", last.code()))),
    ];
    let mut b = positions("two", &slips);
    let mut want = again_at(&guided::ORDER, 1);
    want.push(last.code().into());
    assert_eq!(turned(&b), want);
    assert_eq!(test_of(&b).stretches().len(), 6);
    let last = last.words_in(PositionNames::HourDown);
    let lines = [
        DD_AGAIN.to_string(),
        DD_AGAIN.replace("Dial Down", &last.to_string()),
    ];
    assert_eq!(row_lines(&b), lines);
    done(&mut b);
    assert_eq!(b.run().steps[0].left_out.len(), 2, "kept in the run");
}

/// Off its place as the reading starts is the same slip: back, and
/// measured, and a second one stops the plan.
#[test]
fn a_slip_as_a_reading_starts_turns_back_too() {
    let mut b = positions("starts", &[Fault::Slip("starts CB")]);
    assert_eq!(turned(&b), again_at(&guided::ORDER, 1));
    assert_eq!(test_of(&b).stretches().len(), 6);
    done(&mut b);
    let slips = [Fault::Slip("starts CB"), Fault::Slip("starts CB")];
    let mut b = positions("starts-twice", &slips);
    stopped(&mut b);
    assert_eq!(turned(&b).len(), 3);
    assert_eq!(test_of(&b).stretches().len(), 1);
}

/// A stand that can't be read as a position ends stops the plan at once,
/// and so does a turn back that fails, each saying which: no figure there.
#[test]
fn an_unread_stand_or_a_failed_turn_back_stops_the_plan() {
    let turn_fails = [Fault::Slip("ends CB"), Fault::Unread("turn CB")];
    for (tag, faults, turns, said) in [
        (
            "unread",
            &[Fault::Unread("ends CB")][..],
            2,
            "The stand couldn't be read: ",
        ),
        (
            "turn-fails",
            &turn_fails[..],
            3,
            "The stand couldn't turn the watch: ",
        ),
    ] {
        let mut b = positions(tag, faults);
        stopped(&mut b);
        assert_eq!(turned(&b).len(), turns, "{tag}");
        let message = &b.app.message.as_ref().unwrap().0;
        assert!(
            message.starts_with(&format!("The plan stopped\n{said}")),
            "{message}"
        );
        assert_eq!(test_of(&b).stretches().len(), 1, "{tag}");
    }
}

/// Text a [`Fault`] can name.
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}
