//! A cycled run whose stand slips (#3415, the owner's pick): the visit it
//! slipped in is left out and said, and the stand turns on; a second slip
//! in a row, or a stand that can't be read, stops it, and stops the plan
//! unless its step runs until the watch stops (Hugh 211).

use super::*;
use crate::app::stand_turn::tests::{
    open_fakes_asking_again, open_fakes_failing_once, open_fakes_holding_with, open_fakes_with,
    Fault, SLIPPED,
};
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::power_reserve::LeftOut;

/// A plan of one Cycle through Dial Up, Dial Down and 3 Down, `until`.
fn cycle(until: plan::Until) -> Plan {
    let chosen = ["DU", "DD", "CD"].map(String::from).to_vec();
    Plan {
        name: "Slip".into(),
        steps: vec![Step::cycle(RunDownPositions::Chosen(chosen), until)],
    }
}

/// `plan` run for `ticks_s` on a stand with `faults`, each visit 5 s of
/// Settle and 20 s measured.
fn run(tag: &str, plan: Plan, faults: &[Fault], ticks_s: usize) -> Bench {
    let mut b = bench(tag, &[plan]);
    b.app.position_names = PositionNames::HourDown;
    open_fakes_with(&b.log, faults);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.run_held_for(5.0, 20.0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear(&mut b, ticks_s);
    b
}

/// The watch heard for `ticks_s` more, or until the plan stops listening.
fn hear(b: &mut Bench, ticks_s: usize) {
    for _ in 0..ticks_s {
        if !b.app.running() {
            return;
        }
        hear_run(b, 1, 0, T0);
    }
}

fn stopped(b: &mut Bench) {
    b.until_within(T0 + 600.0, "the run kept its take", 120, |a| {
        (a.bench.test.plan_run.as_ref()).is_some_and(|r| r.run.stopped.is_some())
    });
}

fn message(b: &Bench) -> &str {
    b.app.message.as_ref().map_or("", |m| m.0.as_str())
}

/// The lines under the plan's one row.
fn row_lines(b: &Bench) -> Vec<String> {
    b.app.running_rows_at(T0).unwrap().rows[0].left_out.clone()
}

const HOURS: plan::Until = plan::Until::ForH { h: 5.0 };
const DD_MOVED: &str = "Left out a Dial Down visit: the stand moved during it";

/// The stand slips during the Dial Down visit: the visit is left out, the
/// status bar and the step's row say so, the next turn is made with
/// nobody asked, and the results keep the visit and why.
#[test]
fn a_slip_in_a_visit_leaves_it_out_and_the_run_goes_on() {
    let mut b = run("slip", cycle(HOURS), &[Fault::Slip("ends CB")], 68);
    assert_eq!(
        message(&b),
        format!("{DD_MOVED}. The run goes on."),
        "{:?}",
        b.log.lock().unwrap()
    );
    assert_eq!(row_lines(&b), [DD_MOVED]);
    assert!(b.app.plan_running_at(T0) && b.app.reserve_running());
    assert_eq!(
        *b.log.lock().unwrap(),
        [
            "turn CH",
            "starts CH",
            "ends CH",
            "turn CB",
            "starts CB",
            "ends CB",
            "turn 9H",
            "starts 9H"
        ],
        "read back before each turn"
    );
    assert_eq!(b.app.shown_position().core(), CorePosition::H9);
    // The Paper Strip names no position over it (Norm 262 on #3523).
    let track = b.app.reserve_cycle_track().unwrap();
    let named: Vec<_> = track.iter().map(|t| t.2.core()).collect();
    assert_eq!(named, [CorePosition::CH, CorePosition::H9]);
    b.app.stop_plan_at(T0 + 600.0);
    stopped(&mut b);
    // Kept with the step, and in the run's results.
    assert_eq!(row_lines(&b), [DD_MOVED]);
    assert_eq!(b.run().steps[0].left_out, [("DD".into(), LeftOut::Moved)]);
    let r = run_down_results(&b, 0);
    assert_eq!(r.position, "DU CD");
    let visits = r.cycle.unwrap().visits;
    let why: Vec<_> = visits.iter().map(|v| v.left_out).collect();
    assert_eq!(why, [None, Some(LeftOut::Moved), None]);
}

/// A crash after a slip opens with that visit still left out, and in no row
/// of the positions table (#3483 joined with #3415): the run so far is
/// written with why.
#[test]
fn a_crash_after_a_slip_leaves_the_visit_out() {
    let mut b = run("slip-crash", cycle(HOURS), &[Fault::Slip("ends CB")], 72);
    b.app.wait_for_so_far();
    b.app.keep_cycle_so_far();
    b.app.wait_for_so_far();
    let visits = b.app.reserve_visits().unwrap().to_vec();
    let why: Vec<_> = visits.iter().map(|v| v.left_out).collect();
    assert_eq!(why, [None, Some(LeftOut::Moved), None]);
    let rec = b.app.bench.session.recorder.as_mut().unwrap();
    rec.flush().unwrap();
    let kept = rec.dir().to_path_buf();
    // A save copies that file, and writes none of its own over it.
    let files = b.app.results_files().unwrap();
    assert!(files.iter().all(|(n, _)| *n != core_reserve::FILE));
    let app = opened_after_a_crash(&kept, &b.base.join("crashed"));
    assert_eq!(app.reserve_visits(), Some(&visits[..]));
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.results.as_ref().unwrap().position, "DU CD");
    let table = app.free_table(&egui::Context::default()).unwrap();
    let row = |p: CorePosition| {
        let label = guided::position_label(p);
        (table.rows.iter().find(|r| r.0 == label)).map_or(0.0, |r| r.1)
    };
    assert!(row(CorePosition::CH) > 15.0 && row(CorePosition::H9) > 0.0);
    assert_eq!(row(CorePosition::CB), 0.0, "left out");
}

/// Slipped by the time its Settle ends: nothing of the visit is measured,
/// and the stand turns on at once.
#[test]
fn a_slip_in_a_settle_leaves_the_visit_out_at_once() {
    let b = run("settle", cycle(HOURS), &[Fault::Slip("starts CB")], 45);
    assert_eq!(row_lines(&b), [DD_MOVED]);
    let turned = b.turns();
    assert_eq!(turned.len(), 3, "{turned:?}");
    let visits = b.app.reserve_visits().unwrap();
    let dd = visits[1].to_s.unwrap() - visits[1].from_s;
    assert!(dd < 12.0, "on at once, not after 25 s: {dd}");
    assert!(!b.log.lock().unwrap().contains(&"ends CB".to_string()));
}

/// A turn that misses Dial Down leaves that visit out and goes on to the
/// position after it.
#[test]
fn a_turn_that_misses_goes_on_to_the_next_position() {
    let b = run("miss", cycle(HOURS), &[Fault::Slip("turn CB")], 40);
    assert_eq!(message(&b), format!("{DD_MOVED}. The run goes on."));
    assert_eq!(
        b.turns(),
        [
            turn(Position::DialUp),
            turn(Position::DialDown),
            format!("turn {}", CorePosition::H9.code())
        ]
    );
    assert!(b.app.reserve_running());
}

/// From a turn that missed to the end of the Settle after the next one, the
/// watch is settling, and nothing there is read (#3484): the stand left the
/// position before and is in none yet.
#[test]
fn a_turn_that_misses_settles_until_the_next_position_has() {
    let mut b = run("miss-settles", cycle(HOURS), &[Fault::Slip("turn CB")], 20);
    let missed = |b: &Bench| {
        let v = b.app.reserve_visits().unwrap();
        (v.len() == 2).then(|| (v[0].to_s.unwrap(), v[1].to_s))
    };
    let mut from = None;
    for _ in 0..30 {
        hear(&mut b, 1);
        if let Some((left, ended)) = missed(&b) {
            assert_eq!(ended, Some(left), "the visit it missed");
            let masked = b.app.bench.recording.live.as_ref().unwrap().masked();
            assert!(masked.contains(&(left, f64::MAX)), "{left}: {masked:?}");
            from = Some(left);
        }
    }
    let from = from.expect("seen between the turns");
    let to = b.app.reserve_visits().unwrap()[2].measure_from_s;
    let masked = b.app.bench.recording.live.as_ref().unwrap().masked();
    assert!(masked.contains(&(from, to)), "{from} to {to}: {masked:?}");
}

/// Two slips in a row stop a Cycle that runs for a time, and its plan: a
/// visit, then the turn after it. The row keeps both visits left out.
#[test]
fn a_slip_then_a_failed_turn_stops_the_plan() {
    let slip = [Fault::Slip("ends CB"), Fault::Slip("turn 9H")];
    let mut b = run("two", cycle(HOURS), &slip, 70);
    stopped(&mut b);
    assert_eq!(b.turns().len(), 3, "turned no more");
    let why = format!("The plan stopped\nThe stand couldn't turn the watch: {SLIPPED}.");
    assert_eq!(message(&b), why);
    assert_eq!(row_lines(&b), [DD_MOVED]);
    assert!(!b.app.reserve_running(), "nothing listens in no position");
}

/// A stand that can't be read stops the plan at once, the visit left out.
#[test]
fn a_stand_that_cant_be_read_stops_the_plan() {
    let mut b = run("unread", cycle(HOURS), &[Fault::Unread("ends CB")], 70);
    stopped(&mut b);
    assert_eq!(b.turns().len(), 2);
    assert_eq!(
        row_lines(&b),
        ["Left out a Dial Down visit: the stand couldn't be read"]
    );
    assert!(message(&b).starts_with("The plan stopped\nThe stand couldn't be read: "));
}

/// Slipped in two visits in a row: the plan stops, saying the stand moved,
/// not that a turn failed, and the card names where the stand last turned
/// the watch, not a position from before it (Walter 294 on #3523).
#[test]
fn two_visits_slipped_in_a_row_name_where_the_stand_is() {
    let slips = [Fault::Slip("ends CB"), Fault::Slip("ends 9H")];
    let mut b = run("twice", cycle(HOURS), &slips, 95);
    stopped(&mut b);
    let why = format!("The plan stopped\nThe stand moved during a visit: {SLIPPED}.");
    assert_eq!(message(&b), why);
    let cd = "Left out a 3 Down visit: the stand moved during it";
    assert_eq!(row_lines(&b), [DD_MOVED, cd]);
    assert_eq!(b.app.shown_position().core(), CorePosition::H9);
    let r = run_down_results(&b, 0);
    assert_eq!(r.position, "DU");
    // The plan stopped it, not a hand (#3318).
    assert_eq!(r.ending, core_reserve::Ending::PlanEnded);
}

/// A Cycle for a time whose second turn fails outright: the plan stops,
/// and nothing listens in no named position (Hugh 211, ruling 3).
#[test]
fn a_timed_cycle_whose_turn_fails_stops_the_plan() {
    let mut b = bench("timed-fails", &[cycle(HOURS)]);
    open_fakes_failing_at(&b.log, CorePosition::CB);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear(&mut b, 40);
    stopped(&mut b);
    assert!(message(&b).starts_with("The plan stopped\nThe stand couldn't turn the watch: "));
    assert!(!b.app.reserve_running());
    // The visit before the turn held to its end, so it is kept.
    let visits = run_down_results(&b, 0).cycle.unwrap().visits;
    assert_eq!(visits.len(), 1);
    assert!(visits[0].counts());
}

/// A Dynamic Poise step whose stand can't reach a stop stops the plan: the
/// card's own 6 is back, though it shows ten positions while the watch is
/// at the 45° stop the stand left it at, and six once another is picked
/// (Walter 297 on #4107).
#[test]
fn a_poise_steps_failed_turn_puts_the_cards_6_back() {
    let poise = super::super::plan_cards::kinds((5.0, 20.0))
        .into_iter()
        .find(|s| matches!(s, Step::DynamicPoise { .. }))
        .unwrap();
    let plan = Plan {
        name: "Poise".into(),
        steps: vec![poise],
    };
    let mut b = bench("poise-fails", &[plan]);
    open_fakes_failing_at(&b.log, Position::CrownLeft.core());
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    assert!(b.app.bench.test.ten_positions, "at 10 for its stops");
    for _ in 0..200 {
        if !b.app.running() {
            break;
        }
        hear_run(&mut b, 1, 0, T0);
        b.app.guided_follow();
        b.app.follow_stand();
    }
    stopped(&mut b);
    assert!(message(&b).starts_with("The plan stopped\nThe stand couldn't turn the watch: "));
    assert!(!b.app.bench.test.ten_positions, "its own 6 is back");
    assert!(!b.app.settings().ten_positions);
    assert_eq!(b.app.shown_position(), Position::Up7h30);
    assert!(b.app.card_ten(), "a place for the 45° stop it shows");
    b.app.pick_position(Position::DialUp);
    assert!(!b.app.card_ten(), "six again");
}

/// Until the watch stops, two slips in a row end the turns but not the
/// run: its running time stays true (Hugh 211, ruling 1).
#[test]
fn a_run_down_that_slips_twice_goes_on_unturned() {
    let slip = [Fault::Slip("ends CB"), Fault::Slip("turn 9H")];
    let b = run("until-stops", cycle(plan::Until::Stops), &slip, 65);
    assert!(b.app.reserve_running() && b.app.plan_running_at(T0));
    assert!(message(&b).starts_with("The stand stopped turning the watch\n"));
    assert_eq!(b.turns().len(), 3);
    assert_eq!(row_lines(&b), [DD_MOVED]);
}

/// A turn fails and the run listens on: the card names no position over
/// what is heard since, not the one the turn left (#3761).
#[test]
fn a_run_whose_turn_failed_names_no_position() {
    let mut b = bench("unnamed", &[cycle(plan::Until::Stops)]);
    open_fakes_failing_at(&b.log, CorePosition::CB);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear(&mut b, 15);
    assert!(!b.app.names_no_position(), "held in Dial Up");
    hear(&mut b, 30);
    assert!(message(&b).starts_with("The stand stopped turning the watch\n"));
    assert!(b.app.reserve_running(), "goes on unturned");
    let words = timegrapher_core::stand::position_not_known::PICKER;
    assert_eq!(b.app.known_position_name(), words);
    // The run over, the card's position is the person's to say again.
    b.app.stop_plan_at(T0 + 600.0);
    b.until(T0 + 600.0, "the run ended", |a| !a.reserve_running());
    assert!(!b.app.names_no_position());
}

/// The input lost once the stand has stopped turning still stops the
/// plan, saying so (Paul 71 on #3469 and #3415).
#[test]
fn an_input_lost_after_the_stand_stopped_stops_the_plan() {
    let slip = [Fault::Slip("ends CB"), Fault::Slip("turn 9H")];
    let mut b = run("then-lost", cycle(plan::Until::Stops), &slip, 65);
    assert!(b.app.reserve_running(), "goes on unturned");
    let input = b.input.as_ref().unwrap();
    input
        .send(Event::Error("microphone unplugged".into()))
        .unwrap();
    b.app.poll();
    stopped(&mut b);
    let said = message(&b);
    assert!(said.starts_with(INPUT_WENT), "{said}");
    assert!(said.contains("microphone unplugged"), "{said}");
}

/// The last visit is read back too, whatever ends it: slipped, it is left
/// out, and the run's time stays (Norm 262, point 3).
#[test]
fn the_last_visit_is_read_back_as_the_run_ends() {
    let mut b = run("last", cycle(HOURS), &[Fault::Slip("ends CB")], 40);
    assert!(row_lines(&b).is_empty(), "still held, as far as it knows");
    b.app.stop_plan_at(T0 + 600.0);
    stopped(&mut b);
    assert_eq!(row_lines(&b), [DD_MOVED]);
    let r = run_down_results(&b, 0);
    assert!(r.last_beat_s > 38.0, "{}", r.last_beat_s);
    assert_eq!(r.position, "DU");
    assert_eq!(r.cycle.unwrap().visits[1].left_out, Some(LeftOut::Moved));
}

/// One position until the watch stops: read at the end of each Each
/// Position. A slip keeps what came before the last good read, and the
/// stand turns back (Norm 262, point 8).
#[test]
fn one_position_turns_back_after_a_slip() {
    let one = Plan {
        name: "One".into(),
        steps: vec![Step::cycle(
            RunDownPositions::Chosen(vec!["DD".into()]),
            plan::Until::Stops,
        )],
    };
    let mut b = bench("one", &[one]);
    b.app.position_names = PositionNames::HourDown;
    b.timings(5.0, 20.0);
    let faults = [
        Fault::None("ends CB"),
        Fault::None("ends CB"),
        Fault::Slip("ends CB"),
    ];
    open_fakes_with(&b.log, &faults);
    b.app.start_plan_at(T0);
    b.run_held_for(5.0, 20.0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear(&mut b, 55);
    let read = |b: &Bench| {
        let log = b.log.lock().unwrap();
        log.iter().filter(|l| *l == "ends CB").count()
    };
    assert_eq!(read(&b), 2, "{:?}", b.log.lock().unwrap());
    assert_eq!(b.turns(), [turn(Position::DialDown)]);
    hear(&mut b, 25);
    assert_eq!(
        b.turns(),
        [turn(Position::DialDown), turn(Position::DialDown)]
    );
    assert_eq!(row_lines(&b), [DD_MOVED]);
    let visits = b.app.reserve_visits().unwrap();
    let kept: Vec<bool> = visits.iter().map(|v| v.counts()).collect();
    assert_eq!(kept, [true, false, true]);
    let good = visits[0].to_s.unwrap();
    assert!((45.0..52.0).contains(&good), "two stretches kept: {good}");
}

/// What the stand was asked, in order, but for a hold's reads of its angles.
fn asked(b: &Bench) -> Vec<String> {
    let log = b.log.lock().unwrap();
    log.iter().filter(|l| *l != "read").cloned().collect()
}

/// Set Up that changed the stand part way through a visit starts the visit
/// afresh: turned back, it is read again as its new Settle ends, then at
/// its end (Norm 262, point 9).
#[test]
fn a_visit_set_up_changed_is_read_again_after_its_new_settle() {
    let mut b = run("set-up", cycle(HOURS), &[], 15);
    assert_eq!(asked(&b), ["turn CH", "starts CH"]);
    let ctx = set_up_at(&mut b, T0 + 15.0);
    crate::app::set_up_hold::tests::set_up_kept(&b.app);
    set_up_closed_at(&mut b, &ctx, T0 + 20.0);
    hear(&mut b, 28);
    assert_eq!(
        asked(&b),
        [
            "turn CH",
            "starts CH",
            "turn CH",
            "starts CH",
            "ends CH",
            "turn CB"
        ]
    );
    assert!(row_lines(&b).is_empty());
}

/// An E-STOP that moved nothing needs no read of its own: the visit is
/// read at its end, and counts (Norm 262, point 9).
#[test]
fn a_visit_the_e_stop_held_is_read_at_its_end() {
    let mut b = run("e-stop", cycle(HOURS), &[], 15);
    e_stop_at(&mut b, T0 + 15.0);
    hear(&mut b, 5);
    all_clear_at(&mut b, T0 + 20.0);
    assert_eq!(asked(&b), ["turn CH", "starts CH"]);
    hear(&mut b, 22);
    assert_eq!(asked(&b), ["turn CH", "starts CH", "ends CH", "turn CB"]);
    assert!(row_lines(&b).is_empty());
}

/// A visit left out that the plan's file can't take is said, not covered
/// by "The run goes on." (Felix 80 on #3523).
#[test]
fn a_visit_that_cant_be_noted_in_the_plan_is_said() {
    let mut b = run("noted", cycle(HOURS), &[Fault::Slip("ends CB")], 40);
    let path = b.app.bench.test.plan_run.as_ref().unwrap().path.clone();
    std::fs::write(&path, "{").unwrap();
    hear(&mut b, 28);
    let said = message(&b);
    assert!(
        said.starts_with("Couldn't note the plan's step 1: "),
        "{said}"
    );
    assert!(b.app.reserve_running(), "the run goes on");
}

/// The run's hours read nothing of a visit left out, and the hours so far
/// that did are dropped, to be measured again (Norm 262 on #3415). How
/// much less is read shows held in one position: a cycle of several reads
/// only whole rounds, and this run is too short for one (#3430).
#[test]
fn the_hours_are_measured_again_without_a_visit_left_out() {
    let run_of = |tag: &str, plan: Plan, faults: &[Fault], read: Option<&str>| {
        let mut b = run(tag, plan, faults, 40);
        let so_far = |b: &mut Bench| -> usize {
            let t = b.app.bench.test.reserve.as_mut().unwrap();
            t.so_far.iter().filter(|h| h.whole()).count()
        };
        if let Some(json) = read {
            let at = b.app.reserve_reads_on().read_at();
            let t = b.app.bench.test.reserve.as_mut().unwrap();
            t.so_far = vec![serde_json::from_str(json).unwrap()];
            t.so_far_at = Some(at);
        }
        hear(&mut b, 28);
        let whole = so_far(&mut b);
        b.app.stop_plan_at(T0 + 600.0);
        stopped(&mut b);
        (whole, run_down_results(&b, 0).hours[0].read_s)
    };
    // An hour read whole before the slip in it was known.
    let hour = r#"{"hour":0,"span_s":3600.0,"read_s":3600.0}"#;
    let slip = [Fault::Slip("ends CB")];
    assert_eq!(run_of("whole-held", cycle(HOURS), &[], Some(hour)).0, 1);
    assert_eq!(run_of("whole-slip", cycle(HOURS), &slip, Some(hour)).0, 0);
    let hold = || Plan {
        name: "Hold".into(),
        steps: vec![Step::hold("DD", Some(5.0 * H))],
    };
    // The slip is in its second 20 s.
    let slip = [Fault::None("ends CB"), Fault::Slip("ends CB")];
    let held = run_of("read-held", hold(), &[], None).1;
    let slipped = run_of("read-slip", hold(), &slip, None).1;
    assert!(
        slipped > 0.0 && held - slipped > 15.0,
        "{slipped} s of {held} s"
    );
}

/// Hours being read in the background as a visit is left out hold it still:
/// they are let go, never shown (#4681).
#[test]
fn hours_being_read_as_a_visit_is_left_out_are_let_go() {
    let mut b = run("reading-slip", cycle(HOURS), &[Fault::Slip("ends CB")], 40);
    let at = b.app.reserve_reads_on().read_at();
    let (done, wait) = std::sync::mpsc::channel();
    let read = std::thread::spawn(move || wait.recv().unwrap());
    b.app.bench.test.reserve_reading = Some((at, read));
    hear(&mut b, 28);
    assert!(message(&b).ends_with("The run goes on."), "{}", message(&b));
    assert!(b.app.bench.test.reserve_reading.is_none());
    done.send((Vec::new(), None)).unwrap();
}

/// A step held in one position for a time reads the servos back at the end
/// of each Each Position too (#3525): after a slip it leaves out the time
/// since the last good read and turns back, and the second in a row stops
/// the plan (Hugh 211).
#[test]
fn a_step_held_for_a_time_notices_a_slip() {
    let hold = || Plan {
        name: "Hold".into(),
        steps: vec![Step::hold("DD", Some(5.0 * H))],
    };
    let slip = |then: &[Fault]| [&[Fault::None("ends CB"), Fault::Slip("ends CB")], then].concat();
    let mut b = run("held", hold(), &slip(&[]), 60);
    assert_eq!(b.turns(), vec![turn(Position::DialDown); 2], "turned back");
    assert_eq!(row_lines(&b), [DD_MOVED]);
    assert_eq!(message(&b), format!("{DD_MOVED}. The run goes on."));
    let kept: Vec<bool> = (b.app.reserve_visits().unwrap().iter())
        .map(|v| v.counts())
        .collect();
    assert_eq!(kept, [true, false, true]);
    // Its time is still up by the clock, its take kept.
    b.until_within(T0 + 5.0 * H, "the step ended", 120, |a| {
        let r = a.bench.test.plan_run.as_ref().unwrap();
        r.run.steps[0].take.is_some()
    });

    let mut b = run("held-twice", hold(), &slip(&[Fault::Slip("turn CB")]), 60);
    stopped(&mut b);
    assert_eq!(row_lines(&b), [DD_MOVED]);
}

/// Distributions reads the run again once a visit is left out, before
/// the next one begins: until then it would show the slipped visit's
/// readings (Vernon 415 on #3523).
#[test]
fn a_visit_left_out_is_read_again_for_distributions() {
    let mut b = run("key", cycle(HOURS), &[], 28);
    b.app.stop_plan_at(T0 + 600.0);
    stopped(&mut b);
    let held = b.app.dist_key();
    assert!(b.app.dist_key() == held, "nothing changed");
    let results = b.app.bench.test.reserve.as_mut().unwrap().results.as_mut();
    let visits = &mut results.unwrap().cycle.as_mut().unwrap().visits;
    visits[0].left_out = Some(LeftOut::Moved);
    assert!(b.app.dist_key() != held, "the visit was left out");
}

/// Held at one position while Set Up changes its stand, the visit starts
/// again, so the plan reads none of what it read in it before (Norm 263
/// on #3600): until the stand's next read in place there is nothing to
/// read.
#[test]
fn a_visit_set_up_changed_leaves_no_reads_from_before() {
    let one = Plan {
        name: "One".into(),
        steps: vec![Step::cycle(
            RunDownPositions::Chosen(vec!["DD".into()]),
            HOURS,
        )],
    };
    let mut b = run("set-up-reads", one, &[], 55);
    let figures = |b: &mut Bench| -> Vec<bool> {
        let reads = b.app.plan_reads(T0 + 55.0);
        reads.iter().map(|r| r.amplitude_deg.is_some()).collect()
    };
    assert_eq!(figures(&mut b), [true, true]);
    let ctx = set_up_at(&mut b, T0 + 55.0);
    crate::app::set_up_hold::tests::set_up_kept(&b.app);
    set_up_closed_at(&mut b, &ctx, T0 + 60.0);
    assert!(figures(&mut b).is_empty(), "read from sound left out");
    hear(&mut b, 62);
    let again = figures(&mut b);
    assert_eq!(again.last(), Some(&true), "read in place again: {again:?}");
}

/// Stopped while the stand, back from Set Up, still asks whether it
/// matches its drawing: its thread ends with the visit's end read never
/// made, which counts as a stand that couldn't be read (Norm 262, point 3).
#[test]
fn an_end_read_never_answered_leaves_the_visit_out() {
    let mut b = bench("no-answer", &[cycle(HOURS)]);
    b.app.position_names = PositionNames::HourDown;
    open_fakes_asking_again(&b.log);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear(&mut b, 15);
    let ctx = set_up_at(&mut b, T0 + 15.0);
    CLOCK.with(|c| c.set(Some(T0 + 20.0)));
    b.app.stands.setup = None;
    b.app.set_up_hold_follow(&ctx);
    b.app.stop_plan_at(T0 + 21.0);
    stopped(&mut b);
    assert_eq!(asked(&b), ["turn CH", "starts CH"], "no read at its end");
    assert_eq!(
        row_lines(&b),
        ["Left out a Dial Up visit: the stand couldn't be read"]
    );
}

/// A step's Until reads one position only as far as the stand was last
/// read in place: a stretch run but not yet read back isn't in its reads
/// (Vernon 415 on #3523).
#[test]
fn a_stretch_not_yet_read_back_is_not_in_the_reads() {
    let one = Plan {
        name: "One".into(),
        steps: vec![Step::cycle(
            RunDownPositions::Chosen(vec!["DD".into()]),
            plan::Until::Continue,
        )],
    };
    let mut b = run("not-read-back", one, &[], 55);
    assert_eq!(b.app.plan_reads(T0 + 55.0).len(), 2);
    b.app.bench.test.reserve.as_mut().unwrap().now_s += 20.0;
    assert_eq!(b.app.plan_reads(T0 + 75.0).len(), 2, "a third, unread");
}

/// Follow the stand until it is at its first position, before any sound: a
/// busy machine can hear 32 s of it stamped before the stand arrived, and
/// the visit would then begin after them.
fn first_visit_begins(b: &mut Bench) {
    crate::app::e_stop::tests::wait("no first visit", || {
        b.app.reserve_follow();
        b.app.reserve_visits().is_some_and(|v| v.len() == 1)
    });
}

/// Follow the stand until it notes its second turn, asked for once its own
/// thread has answered the first visit's end read: late, on a busy
/// computer (#4739).
fn second_turn_noted(b: &mut Bench) {
    crate::app::e_stop::tests::wait("no second turn", || {
        b.app.reserve_follow();
        b.turns().len() >= 2
    });
}

/// Wait until the stand, let go on its second turn, is there.
fn arrived(b: &mut Bench) {
    let id = b.app.station().stand.clone().unwrap();
    let motion = b.app.stand_motion(&id);
    crate::app::e_stop::tests::wait("never there", || !motion.turning());
}

/// A listening that runs behind hears the position before for a while
/// after the stand arrives: the next visit starts only once the sound up
/// to the arrival is taken in, so none of it goes under the new position.
/// Until then the stand turns, for the app.
#[test]
fn a_visit_never_starts_in_sound_from_before_its_turn() {
    use crate::app::stand_turn::tests::open_fakes_holding;
    use std::sync::atomic::{AtomicBool, Ordering};
    const TICKS: usize = 32;
    const BEHIND: usize = 15;
    const AFTER: usize = 300;
    let release = std::sync::Arc::new(AtomicBool::new(false));
    let mut b = bench("behind", &[cycle(HOURS)]);
    open_fakes_holding(&b.log, CorePosition::CB, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    first_visit_begins(&mut b);
    // The sound's own clock is the computer's, as a microphone's is.
    let second = std::time::Duration::from_secs(1);
    b.clock = std::time::SystemTime::now() - second * (TICKS + BEHIND) as u32;
    for k in 0..TICKS {
        hear_run_on(&mut b, k, 1, 0, T0);
    }
    second_turn_noted(&mut b);
    assert_eq!(b.turns(), ["turn CH", "turn CB"]);
    // 15 s heard at Dial Up, waiting to be taken in as the stand arrives,
    // and the sound after them.
    let tx = b.input.clone().unwrap();
    for k in 0..BEHIND + AFTER {
        let block = timegrapher_core::capture::Block {
            samples: vec![0.0; 48_000],
            at: b.clock + second * (TICKS + k) as u32,
        };
        tx.send(Event::Audio(block)).unwrap();
    }
    release.store(true, Ordering::SeqCst);
    arrived(&mut b);
    // The second of the take's sound the stand arrived in.
    let there = b.clock.elapsed().unwrap().as_secs_f64();
    assert!(there < (TICKS + BEHIND + AFTER) as f64 - 3.0, "{there}");
    let turning = |b: &mut Bench| {
        let id = b.app.station().stand.clone().unwrap();
        b.app.stand_motion(&id).moving()
    };
    let visits = |b: &Bench| b.app.reserve_visits().unwrap().len();
    // One block a turn of the listening thread, as on a slow computer.
    while b.app.heard_s() < there - 2.0 {
        b.app.poll_for(std::time::Duration::ZERO);
        b.app.reserve_follow();
        assert_eq!(visits(&b), 1, "arrived at {} s heard", b.app.heard_s());
        assert!(turning(&mut b));
        assert_eq!(
            b.app.position_sub_line().as_deref(),
            Some("Arrived, catching up")
        );
    }
    for _ in 0..5 {
        b.app.poll_for(std::time::Duration::ZERO);
        b.app.reserve_follow();
    }
    assert_eq!(visits(&b), 2);
    let from = b.app.reserve_visits().unwrap()[1].from_s;
    assert!(
        (there - 1.0..there + 3.0).contains(&from),
        "from {from}, arrived at {there}"
    );
    assert!(!turning(&mut b));
}

/// The stand arrives while the input has stalled: the visit begins once
/// the sound is back, and is measured a whole Settle later, never at the
/// last second heard before the stall (Norm 262 on #3710).
#[test]
fn a_visit_arrived_at_in_a_stall_begins_once_the_sound_is_back() {
    arrives_in_a_stall("stalled", false);
}

/// The same where the computer froze: the last second before the stall
/// and the first after it are taken in at once.
#[test]
fn a_visit_arrived_at_while_the_computer_froze_begins_once_the_sound_is_back() {
    arrives_in_a_stall("froze", true);
}

fn arrives_in_a_stall(tag: &str, froze: bool) {
    use crate::app::stand_turn::tests::open_fakes_holding;
    use std::sync::atomic::{AtomicBool, Ordering};
    const TICKS: usize = 32;
    const STALL: usize = 30;
    let release = std::sync::Arc::new(AtomicBool::new(false));
    let mut b = bench(tag, &[cycle(HOURS)]);
    open_fakes_holding(&b.log, CorePosition::CB, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    first_visit_begins(&mut b);
    // The sound's own clock is the computer's, as a microphone's is.
    b.clock = std::time::SystemTime::now() - std::time::Duration::from_secs(TICKS as u64);
    for k in 0..TICKS {
        hear_run_on(&mut b, k, 1, 0, T0);
    }
    second_turn_noted(&mut b);
    assert_eq!(b.turns(), ["turn CH", "turn CB"]);
    release.store(true, Ordering::SeqCst);
    arrived(&mut b);
    let visits = |b: &Bench| b.app.reserve_visits().unwrap().to_vec();
    for _ in 0..10 {
        b.app.poll_for(std::time::Duration::ZERO);
        b.app.reserve_follow();
    }
    assert_eq!(visits(&b).len(), 1, "arrived in the stall");
    // Core's gap rule holds the first seconds back until it knows the gap.
    let tx = b.input.clone().unwrap();
    let clock = b.clock;
    let send = |k: usize| {
        let block = timegrapher_core::capture::Block {
            samples: vec![0.0; 48_000],
            at: clock + std::time::Duration::from_secs(k as u64),
        };
        tx.send(Event::Audio(block)).unwrap();
    };
    if froze {
        send(TICKS);
    }
    for k in 0..15 {
        send(TICKS + STALL + k);
        b.app.poll_for(std::time::Duration::from_secs(5));
        b.app.reserve_follow();
    }
    let v = visits(&b);
    assert_eq!(v.len(), 2);
    let back = (TICKS + STALL) as f64;
    assert!(v[1].from_s >= back, "from {}, back at {back}", v[1].from_s);
    assert_eq!(v[1].measure_from_s, v[1].from_s + 5.0);
}

/// #3851: a plan stopped for its stand, at No to the drawing question or
/// at a turn that failed, says nothing in the next Start Plan, whose Cycle
/// runs: its frames before the input has opened stop nothing.
#[test]
fn a_plan_started_after_a_stand_stop_runs() {
    for (tag, no) in [("again-no", true), ("again-failed", false)] {
        let mut b = bench(tag, &[cycle(HOURS)]);
        match no {
            true => open_fakes_unconfirmed(&b.log),
            false => open_fakes_failing_at(&b.log, CorePosition::CH),
        }
        b.app.start_plan_at(T0);
        b.until(T0, "the run began", |a| a.reserve_running());
        if no {
            hear_run(&mut b, 1, 0, T0);
            wait_asks(&mut b);
            b.app.asking_stand().unwrap().confirm(false);
        }
        // Until the plan stops, however long its stand takes.
        hear(&mut b, 200);
        stopped(&mut b);
        let r = b.app.bench.test.plan_run.as_ref().unwrap();
        assert!(r.stopped_why().is_some(), "{tag}: it says why");

        open_fakes(&b.log);
        b.log.lock().unwrap().clear();
        b.app.new_take(NewTake::TestPlan, false);
        b.app.start_plan_at(T0 + H);
        assert!(b.app.opening_input(), "{tag}: {}", message(&b));
        for _ in 0..3 {
            b.app.poll();
            b.app.plan_tick_at(T0 + H);
        }
        assert_eq!(b.run().stopped, None, "{tag}: {}", message(&b));
        b.until(T0 + H, "the next run began", |a| a.reserve_running());
        hear_run(&mut b, 3, 0, T0 + H);
        assert!(b.app.plan_running_at(T0 + H), "{tag}: {}", message(&b));
        // Its thread takes the turn up in its own time.
        let log = Arc::clone(&b.log);
        b.until(T0 + H, "it turned", |_| !log.lock().unwrap().is_empty());
        assert_eq!(b.turns().first(), Some(&turn(Position::DialUp)), "{tag}");
    }
}

/// #3851: Stop Plan while a step's input opens lets it go, so no test
/// begins with no plan behind it, whichever kind the step is.
#[test]
fn a_plan_stopped_while_its_input_opens_leaves_nothing_listening() {
    let steps = [
        ("opening-cycle", cycle(HOURS).steps.remove(0)),
        ("opening-test", Step::positions_test(plan::Wind::FullWind)),
        ("opening-poise", Step::dynamic_poise()),
    ];
    for (tag, step) in steps {
        let name = tag.to_string();
        let mut b = bench(
            tag,
            &[Plan {
                name,
                steps: vec![step],
            }],
        );
        b.app.start_plan_at(T0);
        assert!(b.app.opening_input(), "{tag}");
        b.app.stop_plan_at(T0 + 1.0);
        assert!(!b.app.opening_input(), "{tag}: let go");
        let (capture, _tx) = quiet_input(&b.base.join("late"));
        b.app.opened_with(capture);
        for _ in 0..3 {
            b.app.poll();
            b.app.plan_tick_at(T0 + 1.0);
        }
        assert!(!b.app.running(), "{tag}: nothing listens");
        assert!(b.app.bench.test.reserve.is_none(), "{tag}");
        assert!(b.app.bench.test.guided.is_none(), "{tag}");
        assert!(b.run().stopped.is_some(), "{tag}");
        assert!(b.turns().is_empty(), "{tag}");
    }
}

/// Past the end of [`up`]'s first step.
const LATE: f64 = T0 + 1.5 * H;

/// A plan of a Cycle for an hour, then `next`, heard for `ticks_s`, its
/// stand's turn to `at` arriving once the flag given is set; then an hour
/// and a half on, two seconds more heard.
fn up(tag: &str, next: Step, at: CorePosition, ticks_s: usize) -> (Bench, Arc<AtomicBool>) {
    let release = Arc::new(AtomicBool::new(false));
    let b = up_on(tag, next, ticks_s, Some(at), |log| {
        open_fakes_holding(log, at, &release)
    });
    (b, release)
}

/// [`up`] on the stands `open` opens, the hour up once the stand turns to
/// `at`, or asks its question with none.
fn up_on(
    tag: &str,
    next: Step,
    ticks_s: usize,
    at: Option<CorePosition>,
    open: impl Fn(&Log),
) -> Bench {
    let mut plan = cycle(plan::Until::ForH { h: 1.0 });
    plan.steps.push(next);
    let mut b = bench(tag, &[plan]);
    known(&mut b);
    open(&b.log);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, ticks_s, 0, T0);
    match at {
        Some(at) => {
            // A stand slow to answer turns later in the sound.
            let (log, to) = (Arc::clone(&b.log), format!("turn {}", at.code()));
            hear_on(&mut b, "turning", |_| {
                log.lock().unwrap().last() == Some(&to)
            });
        }
        None => wait_asks(&mut b),
    }
    hear_late(&mut b, 2);
    b
}

/// The station's stand is listed, set up, so the app follows where it is.
fn known(b: &mut Bench) {
    b.app.stands.lister = |ids| {
        (ids.iter())
            .map(crate::app::card_turn::tests::found)
            .collect()
    };
    b.app.list_stands();
}

/// `secs` heard once the first step's time is up, or until its run ends.
fn hear_late(b: &mut Bench, secs: usize) {
    for _ in 0..secs {
        if !b.app.reserve_running() {
            return;
        }
        let heard = b.app.heard_s().round() as usize;
        hear_run_on(b, heard, 1, 0, LATE);
    }
}

/// #3869: a Cycle whose time is up while the stand turns, on its first
/// turn or a later one, ends once the turn has arrived, so the stand is
/// where its files say and the next step, of any kind, turns it unasked.
#[test]
fn a_cycle_whose_time_is_up_finishes_its_turn_first() {
    let nexts = [
        ("cycle", cycle(HOURS).steps.remove(0)),
        ("test", Step::positions_test(plan::Wind::FullWind)),
        ("poise", Step::dynamic_poise()),
    ];
    for (kind, next) in nexts {
        for (at, heard_s, turns) in [(CorePosition::CH, 8, 1), (CorePosition::CB, 40, 2)] {
            let tag = format!("time-up-{kind}-{turns}");
            let (mut b, release) = up(&tag, next.clone(), at, heard_s);
            assert_eq!(b.turns().len(), turns, "{tag}");
            assert!(b.app.reserve_running(), "{tag}: the turn isn't cut");
            assert!(b.run().steps[0].ended.is_none(), "{tag}");
            release.store(true, Ordering::Relaxed);
            hear_late(&mut b, 200);
            assert!(!b.app.reserve_running(), "{tag}: then it ends");
            assert!(!b.app.stand_lost(), "{tag}: the stand is known");
            assert_eq!(b.app.shown_position().core(), at, "{tag}");
            // The first turn's sound is of no position, in the take too.
            let first = b.app.bench.take.masked.first().copied();
            assert!(first.is_some_and(|m| m.0 == 0.0 && m.1 > 0.0), "{tag}");
            b.until_within(LATE, "the next step's stand turned", 60, |a| {
                let r = a.bench.test.plan_run.as_ref().unwrap();
                r.run.steps[1].began.is_some() && a.running()
            });
            let log = Arc::clone(&b.log);
            b.until(LATE, "it turned", |_| {
                let log = log.lock().unwrap();
                log.iter().filter(|l| l.starts_with("turn ")).count() > turns
            });
            assert!(b.app.asking_stand().is_none(), "{tag}: nobody is asked");
            assert!(b.run().steps[0].ended.is_some(), "{tag}");
        }
    }
}

/// #3869: a turn that fails once the step's time is up stops the plan,
/// saying why, as it does before.
#[test]
fn a_turn_that_fails_after_the_time_is_up_stops_the_plan() {
    let release = Arc::new(AtomicBool::new(false));
    let next = cycle(HOURS).steps.remove(0);
    let mut b = up_on("late-fails", next, 40, Some(CorePosition::CB), |log| {
        open_fakes_failing_once(log, CorePosition::CB, &release)
    });
    assert!(b.app.reserve_running(), "still turning");
    release.store(true, Ordering::Relaxed);
    hear_late(&mut b, 200);
    stopped(&mut b);
    let why = b.app.bench.test.plan_run.as_ref().unwrap().stopped_why();
    assert!(why.is_some_and(|w| w.contains("tilt servo")), "{why:?}");
    assert!(b.run().steps[1].began.is_none(), "no step more");
}

/// #3869: the E-STOP pressed while a step whose time is up finishes its
/// turn stops the turn; the step waits, and All Clear finishes it.
#[test]
fn the_e_stop_stops_a_turn_the_time_ran_out_in() {
    let release = Arc::new(AtomicBool::new(false));
    let next = cycle(HOURS).steps.remove(0);
    let mut b = up_on("late-e-stop", next, 40, Some(CorePosition::CB), |log| {
        open_fakes_holding_with(log, CorePosition::CB, &release, Fault::Unread("turn CB"))
    });
    e_stop_at(&mut b, LATE + 3.0);
    release.store(true, Ordering::Relaxed);
    hear_late(&mut b, 5);
    let cb = |b: &Bench| {
        let log = b.log.lock().unwrap();
        log.iter().filter(|l| *l == "turn CB").count()
    };
    assert_eq!(cb(&b), 1, "nothing turns while held");
    assert!(b.app.reserve_running() && b.run().holding(), "it waits");
    all_clear_at(&mut b, LATE + 10.0);
    // Stopped part way, the stand asks first (#3285); the step waits.
    crate::app::e_stop::tests::wait("the stand never asked", || {
        hear_late(&mut b, 1);
        b.app.asking_stand().is_some()
    });
    assert!(b.app.reserve_running(), "it waits for the answer");
    b.app.asking_stand().unwrap().confirm(true);
    hear_late(&mut b, 200);
    assert_eq!(cb(&b), 2, "the turn is finished");
    assert!(!b.app.reserve_running(), "then the step ends");
    b.until_within(LATE, "the step is done", 60, |a| {
        (a.bench.test.plan_run.as_ref()).is_some_and(|r| r.run.steps[0].ended.is_some())
    });
}

/// #3869, Vernon 412: heard as the listening thread hears it, the plan
/// looked at before the run is read, a step that waited for its turn keeps
/// the hours its run counts from the wind, and notes a visit its stand
/// slipped out of meanwhile.
#[test]
fn a_step_that_waited_for_its_turn_keeps_its_wind_and_its_visits() {
    for (tag, slips) in [("late-wind", false), ("late-slip", true)] {
        let release = Arc::new(AtomicBool::new(false));
        let next = cycle(HOURS).steps.remove(0);
        let mut b = up_on(tag, next, 40, Some(CorePosition::CB), |log| match slips {
            false => open_fakes_holding(log, CorePosition::CB, &release),
            true => {
                let slip = Fault::Slip("turn CB");
                open_fakes_holding_with(log, CorePosition::CB, &release, slip);
            }
        });
        let wind_s = |b: &Bench| b.app.bench.test.reserve.as_ref().map(|t| t.wind_s);
        let held = wind_s(&b).unwrap();
        assert!(held > 0.0, "{tag}");
        CLOCK.with(|c| c.set(Some(LATE)));
        release.store(true, Ordering::Relaxed);
        let tx = b.input.clone().unwrap();
        for _ in 0..200 {
            if !b.app.reserve_running() {
                break;
            }
            let heard = b.app.heard_s();
            let at = b.clock + std::time::Duration::from_secs(heard.round() as u64);
            let samples = vec![0.0; 48_000];
            tx.send(Event::Audio(timegrapher_core::capture::Block {
                samples,
                at,
            }))
            .unwrap();
            crate::app::e_stop::tests::wait("not taken in", || {
                b.app.pump();
                b.app.heard_s() >= heard + 0.9 || !b.app.reserve_running()
            });
        }
        assert!(!b.app.reserve_running(), "{tag}: it ends");
        b.until_within(LATE, "the step is done", 60, |a| {
            (a.bench.test.plan_run.as_ref()).is_some_and(|r| r.run.steps[0].ended.is_some())
        });
        assert_eq!(run_down_results(&b, 0).wind_s, held, "{tag}");
        let left = &b.run().steps[0].left_out;
        match slips {
            false => assert_eq!(*left, []),
            true => assert_eq!(*left, [("DD".into(), LeftOut::Moved)]),
        }
    }
}

/// The first step's take names no position, here and opened again, and no
/// figure is read in it.
fn in_no_position(b: &Bench, tag: &str) {
    let (opened, dir) = opened_again(b);
    for (a, when) in [(&b.app, "kept"), (&opened, "opened")] {
        let end = a.latest_s();
        let masked = &a.bench.take.masked;
        assert!(
            masked.iter().any(|m| m.0 <= 0.0 && m.1 >= end - 0.1),
            "{tag} {when}: {masked:?} of {end}"
        );
        let rate = a.card_reading().and_then(|r| r.rate_s_per_day);
        assert_eq!(rate, None, "{tag} {when}");
        assert!(a.strip_tracks().0.is_empty(), "{tag} {when}");
    }
    assert!(opened.names_no_position(), "{tag}");
    let name = dir.file_name().unwrap().to_string_lossy().into_owned();
    assert!(!name.contains("Dial Up"), "{tag}: {name}");
}

/// #3869: a step whose time runs out while its stand still asks whether it
/// matches its drawing never began: it is not done, the plan stops saying
/// why, and its take names no position.
#[test]
fn a_question_nobody_answered_stops_the_plan() {
    let mut b = up_on(
        "unanswered",
        cycle(HOURS).steps.remove(0),
        20,
        None,
        open_fakes_unconfirmed,
    );
    stopped(&mut b);
    let why = b.app.bench.test.plan_run.as_ref().unwrap().stopped_why();
    assert!(
        why.is_some_and(|w| w.contains("nobody said whether it matches its drawing")),
        "{why:?}"
    );
    assert!(b.run().steps[1].began.is_none(), "no step more");
    assert!(b.turns().is_empty());
    in_no_position(&b, "unanswered");
}

/// #3869: a run stopped by hand on its first turn is kept in no position.
#[test]
fn a_run_stopped_on_its_first_turn_names_no_position() {
    let mut b = bench("first-turn-cut", &[cycle(HOURS)]);
    let release = Arc::new(AtomicBool::new(false));
    open_fakes_holding(&b.log, CorePosition::CH, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, 20, 0, T0);
    release.store(true, Ordering::Relaxed);
    b.app.stop_plan_at(T0 + 600.0);
    stopped(&mut b);
    in_no_position(&b, "cut");
}

/// The run's takes as a crash now leaves them, opened: in its watch, and
/// kept beside it while that has sound a save hasn't moved to the watch.
fn crashed(b: &mut Bench, tag: &str) -> Vec<(TimegrapherApp, String)> {
    let take = take_as_live(&mut b.app);
    let rec = b.app.bench.session.recorder.as_mut().unwrap();
    rec.flush().unwrap();
    let kept = rec.dir().to_path_buf();
    let sound = |dir: &PathBuf| {
        let files = std::fs::read_dir(dir).unwrap().flatten();
        let name = |e: std::fs::DirEntry| e.file_name().to_string_lossy().into_owned();
        files.map(name).any(|n| n.starts_with("audio-"))
    };
    [(take, "in its watch"), (kept, "kept beside it")]
        .into_iter()
        .filter(|(from, which)| *which == "in its watch" || sound(from))
        .map(|(from, which)| {
            let to = b.base.join(format!("{tag} {which}"));
            (opened_after_a_crash(&from, &to), format!("{tag} {which}"))
        })
        .collect()
}

/// `app`, a run's take opened, is in no position, no figure read in it.
fn nowhere(app: &TimegrapherApp, which: &str) {
    assert!(app.names_no_position(), "{which}");
    let rate = app.card_reading().and_then(|r| r.rate_s_per_day);
    assert_eq!(rate, None, "{which}");
    assert!(app.strip_tracks().0.is_empty(), "{which}");
}

/// The position the running take's own session file has the watch in.
fn position_noted(b: &Bench) -> String {
    let dir = b.app.bench.session.recorder.as_ref().unwrap().dir();
    let text = std::fs::read_to_string(dir.join("session.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["position"].as_str().unwrap().to_string()
}

/// A run 30 s on whose stand still turns to its first position once
/// `release` is set, or still asks its question with none.
fn not_there(tag: &str, release: Option<&Arc<AtomicBool>>) -> Bench {
    let next = cycle(HOURS).steps.remove(0);
    match release {
        Some(r) => up_on(tag, next, 30, Some(CorePosition::CH), |log| {
            open_fakes_holding(log, CorePosition::CH, r)
        }),
        None => up_on(tag, next, 30, None, open_fakes_unconfirmed),
    }
}

/// #3876, Felix 89: a crash before the run's stand first arrives, still
/// turning or still asking, leaves takes in no position; one after it
/// leaves the time before masked.
#[test]
fn a_crash_before_the_stand_first_arrives_leaves_no_position() {
    let mut b = not_there("crash-asking", None);
    assert_eq!(position_noted(&b), "", "asking");
    for (app, which) in crashed(&mut b, "asking") {
        nowhere(&app, &which);
    }
    let release = Arc::new(AtomicBool::new(false));
    let mut b = not_there("crash-turning", Some(&release));
    assert_eq!(position_noted(&b), "", "turning");
    for (app, which) in crashed(&mut b, "turning") {
        nowhere(&app, &which);
    }
    release.store(true, Ordering::Relaxed);
    hear_on(&mut b, "never in Dial Up", |a| {
        a.reserve_visits()
            .is_some_and(|v| v.len() == 1 && a.heard_s() > v[0].measure_from_s + 12.0)
    });
    let began = b.app.bench.test.reserve.as_ref().unwrap().began_s;
    let visits = b.app.reserve_visits().unwrap().to_vec();
    assert_eq!(position_noted(&b), "DU", "arrived");
    for (app, which) in crashed(&mut b, "arrived") {
        assert!(!app.names_no_position(), "{which}");
        assert_eq!(app.reserve_visits(), Some(&visits[..]), "{which}");
        if which.ends_with("in its watch") {
            let first = app.bench.take.masked.first().copied().unwrap();
            assert!(
                first.0 <= 0.0 && (first.1 - began).abs() < 1.5,
                "{which}: {first:?} of {began}"
            );
        }
    }
}

/// The Analysis Only run's take as a crash leaves it once its parts hold
/// `to_s` seconds, opened. Heard on until they do, as a part waits for the
/// sound after it where the reading's threads are slow; and until they are
/// copied whole, as they are written on a thread of their own (#4780). No
/// faster than 5 s of sound a second, for a slow disk to keep up.
fn crashed_analysis(b: &mut Bench, tag: &str, to_s: f64) -> TimegrapherApp {
    let rec = b.app.bench.session.recorder.as_ref().unwrap();
    let (from, to) = (rec.dir().to_path_buf(), b.base.join(tag));
    hear_on(b, "no part kept and copied", |_| {
        let kept = timegrapher_core::checkpoint::length_s(&from).is_ok_and(|s| s >= to_s)
            && crate::app::unsaved::copy_tree(&from, &to).is_ok();
        if !kept {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        kept
    });
    opened_in_place(&to)
}

/// #3890, Felix 89 and Vernon 412: so does one of a run kept as its
/// analysis alone, still turning or still asking when it is cut off, long
/// after it began; and one after it arrives names it, the time before
/// masked.
#[test]
fn an_analysis_only_run_cut_off_before_its_stand_arrives_leaves_no_position() {
    for asks in [true, false] {
        let mut b = bench(&format!("analysis-crash-{asks}"), &[cycle(HOURS)]);
        known(&mut b);
        let release = Arc::new(AtomicBool::new(false));
        match asks {
            true => open_fakes_unconfirmed(&b.log),
            false => open_fakes_holding(&b.log, CorePosition::CH, &release),
        }
        b.timings(5.0, 20.0);
        b.app.bench.test.reserve_keep_sound = false;
        crate::app::kept_analysis::EVERY_S.with(|e| e.set(Some(20.0)));
        b.app.start_plan_at(T0);
        b.until(T0, "the run began", |a| a.reserve_running());
        crate::app::kept_analysis::EVERY_S.with(|e| e.set(None));
        hear_run(&mut b, 130, 0, T0);
        assert!(b.app.kept_running(), "no sound written");
        // The mask on the disk runs ahead of what is heard.
        let rec = b.app.bench.session.recorder.as_ref().unwrap();
        let (m, _) = read_manifest(rec.dir()).unwrap().unwrap();
        let (to, heard) = (m.recordings[0].masked[0][1], b.app.heard_now().unwrap());
        assert!(to >= heard, "masked to {to} of {heard}");
        nowhere(&crashed_analysis(&mut b, "before", 40.0), "before");
        if asks {
            continue;
        }
        release.store(true, Ordering::Relaxed);
        hear_on(&mut b, "never in Dial Up", |a| a.reserve_visits().is_some());
        let heard = b.app.heard_s().round() as usize;
        hear_run_on(&mut b, heard, 130, 0, T0);
        let began = b.app.bench.test.reserve.as_ref().unwrap().began_s;
        let app = crashed_analysis(&mut b, "after", began + 20.0);
        assert!(!app.names_no_position());
        let dir = b.base.join("after");
        let m = read_manifest(&dir).unwrap().unwrap().0;
        assert_eq!(m.recordings[0].position.as_deref(), Some("DU"));
        assert_eq!(app.reserve_visits().unwrap()[0].position, "DU");
        let first = app.bench.take.masked.first().copied().unwrap();
        assert!(
            first.0 <= 0.0 && (first.1 - began).abs() < 1.5,
            "{first:?} of {began}"
        );
    }
}

/// #3876, Felix 89: a run that ended as it should is read a position at a
/// time by core, so by the CLI and MCP, wherever the card had the watch.
#[test]
fn a_run_that_ended_is_read_a_position_at_a_time() {
    for card in [Position::DialUp, Position::CrownUp] {
        let mut b = bench(&format!("ended-{}", card.code()), &[cycle(HOURS)]);
        b.app.bench.take.position = card;
        b.timings(5.0, 20.0);
        b.app.start_plan_at(T0);
        b.until(T0, "the run began", |a| a.reserve_running());
        hear_on(&mut b, "never in its third position", |a| {
            a.reserve_visits()
                .is_some_and(|v| v.len() == 3 && a.heard_s() > v[2].measure_from_s + 12.0)
        });
        b.app.stop_plan_at(T0 + 600.0);
        stopped(&mut b);
        let take = b.app.bench.session.saved_to().unwrap().to_path_buf();
        let (m, _) = read_manifest(&take).unwrap().unwrap();
        let run = timegrapher_core::take::cycled_run(&take, &m);
        let run = run.unwrap().expect("read as a cycled run");
        assert_eq!(run.position, "DU DD CD", "{card:?}");
    }
}

/// #3876, Felix 89: so does a quit that ends no run, as Cmd+Q on macOS or
/// one on a station not on show.
#[test]
fn a_quit_before_the_stand_first_arrives_leaves_no_position() {
    let release = Arc::new(AtomicBool::new(false));
    for (tag, held) in [("quit-turning", Some(&release)), ("quit-asking", None)] {
        let mut b = not_there(tag, held);
        b.app.wait_for_save();
        let take = b.app.bench.session.saved_to().unwrap().to_path_buf();
        // The stand is let go as it is told to stop.
        release.store(true, Ordering::Relaxed);
        eframe::App::on_exit(&mut b.app, None);
        nowhere(&opened_after_a_crash(&take, &b.base.join("quit")), tag);
    }
}

/// #3869, Vernon 412: Continue pressed as the stand turns the watch back
/// after Set Up lets that turn finish first too.
#[test]
fn a_step_continued_as_its_stand_turns_back_finishes_the_turn() {
    let mut b = bench("late-back", &[cycle(plan::Until::Continue)]);
    let release = Arc::new(AtomicBool::new(true));
    open_fakes_holding(&b.log, CorePosition::CH, &release);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, 12, 0, T0);
    hear_on(&mut b, "never there", |a| {
        a.reserve_visits().is_some_and(|v| !v.is_empty())
    });
    release.store(false, Ordering::Relaxed);
    let ctx = set_up_at(&mut b, T0 + 60.0);
    b.log.lock().unwrap().clear();
    b.app.stands.setup = None;
    crate::app::e_stop::tests::wait("never turned back", || {
        b.app.set_up_hold_follow(&ctx);
        b.turns().last() == Some(&turn(Position::DialUp))
    });
    b.app.plan_continue();
    for _ in 0..5 {
        b.app.plan_tick_at(T0 + 61.0);
        assert!(b.app.reserve_running(), "the turn back isn't cut");
    }
    release.store(true, Ordering::Relaxed);
    crate::app::e_stop::tests::wait("never resumed", || {
        b.app.set_up_hold_follow(&ctx);
        b.app.stands.hold.is_none()
    });
    hear_late(&mut b, 5);
    assert!(!b.app.reserve_running(), "then the step ends");
}

/// Another station added, Remove Station pressed on the one `b` shows.
fn remove_pressed(b: &mut Bench) {
    b.app.add_station();
    b.app.station_tabs_settled();
    let mut stations = 0..b.app.stations.len();
    let i = stations.find(|&i| b.app.bench.listens_for(i)).unwrap();
    b.app.remove_station_asked(i);
}

/// The words of the question on screen, its button `press` pressed.
fn answered(b: &mut Bench, press: &str) -> String {
    assert_eq!(b.app.confirm, Some(Confirm::CloseBench), "asked");
    // While the sound so far is written the sheet says that, then asks.
    crate::app::e_stop::tests::wait("the save never ended", || {
        b.app.poll_saving();
        b.app.bench.keeping.saving.is_none()
    });
    let ctx = crate::app::tests::themed();
    let mut draw = |events: Vec<egui::Event>| {
        let screen = egui::RawInput {
            events,
            ..crate::app::tests::screen()
        };
        ctx.run(screen, |ctx| b.app.confirm_dialog(ctx))
    };
    // A sheet sizes itself on its first frame and draws on the next.
    let _ = draw(Vec::new());
    let out = draw(Vec::new());
    let at = (out.shapes.iter())
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == press => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no {press}"));
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = draw(vec![
        egui::Event::PointerMoved(at),
        button(true),
        button(false),
    ]);
    crate::app::tests::painted_text(&out)
}

/// The run's file, as it is on the disk.
fn run_file(b: &Bench) -> PathBuf {
    b.app.bench.test.plan_run.as_ref().unwrap().path.clone()
}

/// A plan whose Full Wind test is done, waiting for the one 24 h after.
fn waiting(tag: &str) -> Bench {
    let plan = Plan {
        name: "Waits".into(),
        steps: vec![
            Step::positions_test(Wind::FullWind),
            Step::positions_test(Wind::DayAfter),
        ],
    };
    let mut b = bench(tag, &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    hear_run(&mut b, 12, 0, T0);
    b.end_test(0, T0 + 600.0);
    assert!(!b.app.running() && b.app.plan_running());
    b
}

/// #3862, Shane 13: Remove Station asks first while a plan waits between
/// its steps, and says the plan ends. Cancel leaves it running; removed,
/// its run is noted as stopped.
#[test]
fn remove_station_asks_before_it_ends_a_waiting_plan() {
    let mut b = waiting("remove-waiting");
    let run = run_file(&b);
    remove_pressed(&mut b);
    let said = answered(&mut b, "Cancel");
    assert!(said.contains("Stop the test plan and remove"), "{said}");
    assert!(said.contains("Its test plan ends"), "{said}");
    assert!(b.app.plan_running() && b.app.confirm.is_none());
    assert_eq!(b.app.stations.len(), 2, "kept");
    b.app.remove_station_asked(0);
    answered(&mut b, "Stop and Remove");
    assert_eq!((b.app.stations.len(), b.app.bench_count()), (1, 1));
    let run = store::load_run(&run).unwrap();
    assert!(run.stopped.is_some(), "noted");
    assert!(run.steps[0].take.is_some() && run.steps[1].began.is_none());
}

/// #3862, Felix 89 and Vernon 412: removed while a step listens, the
/// question names the plan too, and its run is noted as stopped with the
/// step's take.
#[test]
fn a_station_removed_while_its_plan_listens_notes_the_take() {
    let mut b = bench("remove-listening", &[cycle(HOURS)]);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, 12, 0, T0);
    let run = run_file(&b);
    remove_pressed(&mut b);
    let said = answered(&mut b, "Stop and Remove");
    assert!(said.contains("Stop listening and remove"), "{said}");
    assert!(said.contains("Its test plan ends"), "{said}");
    assert_eq!(b.app.stations.len(), 1);
    let run = store::load_run(&run).unwrap();
    assert!(run.stopped.is_some(), "noted");
    assert!(run.steps[0].take.is_some(), "its take");
}

/// #3862, Vernon 412: with a change to the last take not saved, the
/// question offers Save and says the plan ends; saved, it asks before it ends
/// the plan, which may have moved on by then.
#[test]
fn remove_station_still_offers_to_save_in_a_plan() {
    let mut b = waiting("remove-unsaved");
    b.app.set_masked(vec![(1.0, 2.0)]);
    assert!(b.app.line_pick_asks(), "a change to save");
    let run = run_file(&b);
    remove_pressed(&mut b);
    let said = answered(&mut b, "Save…");
    assert!(said.contains("Its test plan ends"), "{said}");
    b.until(T0 + 660.0, "saved", |a| a.bench.keeping.saving.is_none());
    assert!(!b.app.line_pick_asks(), "saved");
    let said = answered(&mut b, "Stop and Remove");
    assert!(said.contains("is running a test plan"), "{said}");
    assert_eq!(b.app.stations.len(), 1);
    assert!(store::load_run(&run).unwrap().stopped.is_some());
}

/// #3862, Shane 13: a plan that has finished is not marked stopped as its
/// station goes.
#[test]
fn a_finished_plan_stays_finished_as_its_station_goes() {
    let mut b = bench("remove-finished", &[cycle(plan::Until::ForH { h: 1.0 })]);
    b.timings(5.0, 20.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, 12, 0, T0);
    b.until_within(LATE, "the plan is done", 60, |a| !a.plan_running());
    let run = run_file(&b);
    remove_pressed(&mut b);
    assert_eq!((b.app.confirm.clone(), b.app.stations.len()), (None, 1));
    let run = store::load_run(&run).unwrap();
    assert!(run.stopped.is_none() && run.steps[0].ended.is_some());
}

/// A Cycle keeping its analysis alone, 12 windows heard: its bench going,
/// by Remove Station or a quit, first waits for its take to be written, so
/// the run is noted as stopped with that take (Felix 89 on #3875).
#[test]
fn an_analysis_only_step_is_written_before_its_bench_goes() {
    for quit in [false, true] {
        let mut b = bench(&format!("analysis-goes-{quit}"), &[cycle(HOURS)]);
        b.timings(5.0, 20.0);
        b.app.bench.test.reserve_keep_sound = false;
        b.app.start_plan_at(T0);
        b.until(T0, "the run began", |a| a.reserve_running());
        hear_run(&mut b, 12, 0, T0);
        assert!(b.app.kept_running(), "no sound written");
        let run = run_file(&b);
        if quit {
            b.app.stop_plan_at(T0 + 60.0);
            b.app.bench_exit(true);
        } else {
            remove_pressed(&mut b);
            answered(&mut b, "Stop and Remove");
            assert_eq!(b.app.stations.len(), 1);
        }
        let run = store::load_run(&run).unwrap();
        assert!(run.stopped.is_some(), "noted, quit {quit}");
        let take = run.steps[0].take.as_ref().expect("its take");
        let dir = b.watch_dir.join(library::TAKES).join(take);
        assert!(timegrapher_core::analysis_take::is_analysis_only(&dir));
    }
}

/// A 24-hour test of two halves, waiting for the second, its first half's
/// lift changed and not saved. With it, that take's folder and the lift.
fn lift_changed(tag: &str) -> (Bench, PathBuf, f64) {
    let steps = [Wind::FullWind, Wind::DayAfter].map(Step::positions_test);
    let plan = Plan {
        name: "Day".into(),
        steps: steps.to_vec(),
    };
    let mut b = bench(tag, &[plan]);
    b.timings(2.0, 10.0);
    b.app.start_plan_at(T0);
    b.until(T0, "the test began", |a| a.guided_running());
    hear_test_end(&mut b);
    b.until_within(T0 + 600.0, "the first half is kept", 60, |a| {
        a.plan_step_under_way().is_none()
    });
    let take = b.run().steps[0].take.clone().unwrap();
    let take = b.watch_dir.join(library::TAKES).join(take);
    let lift = b.app.bench.take.lift_deg + 1.0;
    // As the Calibre card's field does.
    b.app.set_lift(lift);
    b.app.save_card_to_watch();
    assert!(b.app.metadata_unsaved(), "a change to save");
    (b, take, lift)
}

/// #3915, Shane 13: a lift changed while the plan waits is saved with the
/// step's take as the next step starts, so both halves of a 24-hour test
/// are read with the same one.
#[test]
fn a_change_to_the_last_take_is_saved_as_the_next_step_starts() {
    let (mut b, take, lift) = lift_changed("kept-before");
    b.until(T0 + 24.5 * H, "the second half began", |a| {
        a.guided_running()
    });
    let kept = read_manifest(&take).unwrap().expect("its session file").0;
    assert_eq!(kept.lift, Some(lift), "{}", message(&b));
    assert_eq!(b.app.bench.take.lift_deg, lift);
    let half = b.app.bench.test.guided.as_ref().unwrap();
    let (full, _) = half.full.as_ref().unwrap();
    assert_eq!(
        full.lift_angle_deg,
        Some(lift),
        "what the second half is set against"
    );
}

/// #3915: where the change can't be saved, the plan stops and says so, and
/// the change stays on the bench to save by hand.
#[test]
fn a_change_to_the_last_take_that_cant_be_saved_stops_the_plan() {
    let (mut b, take, lift) = lift_changed("not-kept");
    // Its session file can't be written: a folder is in its place. (Windows
    // moves no folder with a file open in it, as the take's read again.)
    std::fs::remove_file(take.join(MANIFEST)).unwrap();
    std::fs::create_dir(take.join(MANIFEST)).unwrap();
    b.until(T0 + 24.5 * H, "the plan stopped", |a| !a.plan_running());
    assert!(message(&b).contains("couldn't be saved"), "{}", message(&b));
    let run = b.run();
    assert!(run.stopped.is_some() && run.steps[1].began.is_none());
    assert_eq!(b.app.bench.take.lift_deg, lift);
    assert!(b.app.metadata_unsaved(), "still there to save");
    // A save that works then puts that right.
    b.app.done_msg("Saved it".into());
    assert_eq!(b.app.message, Some(("Saved it".into(), false)));
}

/// #3915: a save still being written as the plan looks again is no save that
/// failed: the step waits for it, then starts (Vernon 407 on #3966).
#[test]
fn a_step_waits_for_a_slow_save_of_the_last_take() {
    let (mut b, take, lift) = lift_changed("slow-save");
    // The read the change began is over, so only the save is waited for.
    b.until_within(T0 + H, "read at the new lift", 60, |a| {
        a.bench.results.bg.test_read.is_none()
    });
    let due = T0 + 24.5 * H;
    CLOCK.with(|c| c.set(Some(due)));
    b.app.plan_tick_at(due);
    let saving = &mut b.app.bench.keeping.saving;
    let mut s = saving.take().expect("the change being saved");
    let (go, held) = std::sync::mpsc::channel::<()>();
    let write = s.thread;
    s.thread = std::thread::spawn(move || {
        let _ = held.recv();
        write.join().unwrap()
    });
    *saving = Some(s);
    for _ in 0..3 {
        b.app.poll();
        b.app.plan_tick_at(due);
        let r = b.app.bench.test.plan_run.as_ref().unwrap();
        assert!(r.stopping.is_none(), "stops: {:?}", r.stop_why);
        assert_eq!(r.run.steps[1].began, None, "still being saved");
    }
    drop(go);
    b.until(due, "the second half began", |a| a.guided_running());
    let kept = read_manifest(&take).unwrap().expect("its session file").0;
    assert_eq!(kept.lift, Some(lift));
}

/// A change saved so, the step waits too while the test is read again from
/// its sound as saved, so the next half is set against those figures
/// (#3915).
#[test]
fn a_step_waits_for_a_test_read_again_as_it_was_saved() {
    let mut b = waiting_a_day("change-read-again");
    let first = b.run().steps[0].take.clone().unwrap();
    let saved = b.app.save_metadata();
    b.app.bench.test.plan_run.as_mut().unwrap().keeping = Some(saved);
    b.app
        .test_read_of(&b.watch_dir.join(library::TAKES).join(first));
    b.app.plan_tick_at(T0 + 24.0 * H);
    assert_eq!(b.run().steps[1].began, None, "still being read");
    b.app.bench.results.bg.test_read = None;
    b.app.plan_tick_at(T0 + 24.0 * H);
    assert!(b.run().steps[1].began.is_some());
}

/// The recording at `path`, opened on the plan's tab while it waits, as
/// sound found unsaved is, and masked.
fn masked_in_the_wait(b: &mut Bench, path: &Path) {
    b.app.open_recording(path, true);
    b.until(T0 + H, "opened", |a| a.bench.recording.batch.is_none());
    b.app.put_masked(vec![(2.0, 4.0)]);
    assert!(b.app.marks_unsaved());
}

/// The second half falls due, and is run.
fn second_half_runs(b: &mut Bench) {
    let due = T0 + 24.0 * H;
    CLOCK.with(|c| c.set(Some(due)));
    end_day_after(b, 0, due);
}

const SOUND: &str = "take_part01-001.wav";
const LISTED: &str = "[[recording]]\nfile = \"take_part01-001.wav\"\nposition = \"dial-up\"\n";

/// A take made in `dir`, not the plan's.
fn another_take(b: &mut Bench, dir: &Path) {
    drop(crate::app::tests::opened_recording(dir, SOUND, 10.0));
    std::fs::write(dir.join(MANIFEST), LISTED).unwrap();
    b.app.scan_library();
}

/// Masks changed on another take opened while the plan waits are saved to
/// it before the next step begins (#3915).
#[test]
fn masks_not_saved_are_kept_before_the_next_step() {
    let mut b = waiting_a_day("masks-kept");
    let old = b.watch_dir.join(library::TAKES).join("old one");
    another_take(&mut b, &old);
    masked_in_the_wait(&mut b, &old);
    second_half_runs(&mut b);
    let (m, _) = read_manifest(&old).unwrap().expect("a take");
    assert_eq!(m.recordings[0].masked, [[2.0, 4.0]]);
}

/// Where they can't be saved the next step runs all the same, as the take
/// isn't the plan's (Felix 91 on #3966): nor is another watch's of the same
/// name, both started in one minute (Vernon 407).
#[test]
fn masks_that_cant_be_saved_to_another_take_stop_no_plan() {
    for same_name in [false, true] {
        let mut b = waiting_a_day(&format!("masks-other-take-{same_name}"));
        let old = if same_name {
            let name = b.run().steps[0].take.clone().unwrap();
            let other = b.watch_dir.with_file_name("another-watch");
            other.join(library::TAKES).join(name)
        } else {
            b.watch_dir.join(library::TAKES).join("old one")
        };
        another_take(&mut b, &old);
        masked_in_the_wait(&mut b, &old);
        std::fs::write(old.join(MANIFEST), "not = [a session file").unwrap();
        b.until(T0 + 24.0 * H, "the second half began", |a| {
            a.guided_running()
        });
        let said = message(&b);
        assert!(said.contains("masked stretches"), "{said} (#4133)");
        second_half_runs(&mut b);
        assert!(b.run().stopped.is_none(), "same name {same_name}");
    }
}

/// Nor does a change to its settings that can't be saved, as when the take
/// was moved to another watch: tried once, then the next step starts
/// (Vernon 407 on #3966).
#[test]
fn a_change_that_cant_be_saved_to_another_take_stops_no_plan() {
    let (mut b, take, _) = lift_changed("other-not-kept");
    let other = b.watch_dir.with_file_name("another-watch");
    let moved = other.join(library::TAKES).join(take.file_name().unwrap());
    std::fs::create_dir_all(&moved).unwrap();
    for f in std::fs::read_dir(&take).unwrap().flatten() {
        std::fs::copy(f.path(), moved.join(f.file_name())).unwrap();
    }
    b.app.take_moved(&take, &moved);
    assert!(b.app.metadata_unsaved());
    // Its session file can't be written: a folder is in its place.
    std::fs::remove_file(moved.join(MANIFEST)).unwrap();
    std::fs::create_dir(moved.join(MANIFEST)).unwrap();
    // Seen before the plan looks again, as the next step's start clears it.
    let due = T0 + 24.5 * H;
    CLOCK.with(|c| c.set(Some(due)));
    b.app.plan_tick_at(due);
    assert!(
        b.app.bench.keeping.saving.is_some(),
        "the change being saved"
    );
    b.app.wait_for_save();
    let said = message(&b).to_string();
    assert!(said.starts_with("Saving the recording failed"), "{said}");
    b.until(due, "the second half began", |a| a.guided_running());
    assert_eq!(message(&b), said, "still to be read (#4133)");
    assert!(b.run().stopped.is_none());
}

/// What couldn't be saved is still said once the next step's first sound
/// is saved, which is another take's (#4133).
#[test]
fn what_couldnt_be_saved_outlives_the_next_takes_save() {
    let (mut b, take, _) = lift_changed("other-save-after");
    let other = b.watch_dir.with_file_name("another-watch");
    let moved = other.join(library::TAKES).join(take.file_name().unwrap());
    std::fs::create_dir_all(&moved).unwrap();
    for f in std::fs::read_dir(&take).unwrap().flatten() {
        std::fs::copy(f.path(), moved.join(f.file_name())).unwrap();
    }
    b.app.take_moved(&take, &moved);
    std::fs::remove_file(moved.join(MANIFEST)).unwrap();
    std::fs::create_dir(moved.join(MANIFEST)).unwrap();
    b.until(T0 + 24.5 * H, "the second half began", |a| {
        a.guided_running()
    });
    assert!(
        message(&b).starts_with("Saving the recording failed"),
        "{}",
        message(&b)
    );
    hear_on(&mut b, "its take is saved into", |a| {
        a.heard_s() > 8.0
            && a.bench.session.saved_to().is_some()
            && a.bench.keeping.saving.is_none()
    });
    b.app.wait_for_save();
    assert!(
        message(&b).starts_with("Saving the recording failed"),
        "{}",
        message(&b)
    );
}

/// Masks on a recording that is no take in the Watches folder: nothing is
/// written beside it, and the next step runs, whatever its folder holds
/// (Felix 91 on #3966).
#[test]
fn masks_on_no_take_in_watches_write_nothing_and_stop_no_plan() {
    for (place, inside, others, take) in [
        ("alone", false, false, false),
        ("with another recording", false, true, false),
        ("a take outside Watches", false, false, true),
        ("no take in Watches", true, false, false),
    ] {
        let mut b = waiting_a_day(&format!("masks-{}", place.replace(' ', "-")));
        let base = if inside { &b.watch_dir } else { &b.base };
        let own = base.join("my own");
        drop(crate::app::tests::opened_recording(&own, SOUND, 10.0));
        if others {
            std::fs::copy(own.join(SOUND), own.join("other.wav")).unwrap();
        }
        if take {
            std::fs::write(own.join(MANIFEST), LISTED).unwrap();
        }
        masked_in_the_wait(&mut b, &own.join(SOUND));
        second_half_runs(&mut b);
        let file = std::fs::read_to_string(own.join(MANIFEST)).ok();
        assert_eq!(file.as_deref(), take.then_some(LISTED), "{place}");
        assert!(b.run().stopped.is_none(), "{place}");
    }
}
