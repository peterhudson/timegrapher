//! The Pause step (#4789): how a plan with pauses is laid out, which wind
//! each step counts from (Norm 268's ruling), what a restart finds, and
//! the words.

use super::super::run_down;
use super::super::*;
use super::*;

const H: f64 = 3600.0;
/// 2026-12-09 09:00:00 UTC.
const T0: f64 = 1_796_806_800.0;
const CROWN: PositionNames = PositionNames::Crown;

fn at(h: f64) -> f64 {
    T0 + h * H
}

fn utc(h: f64) -> String {
    let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(at(h));
    crate::recorder::utc(t)
}

fn p(code: &str) -> Position {
    Position::parse(code).unwrap()
}

fn pause(full_wind: bool, each: bool, note: &str) -> Step {
    Step::Pause {
        full_wind,
        each,
        note: note.into(),
    }
}

/// A pause to wind the watch, and one that only waits.
fn wind() -> Step {
    pause(true, false, "")
}
fn wait() -> Step {
    pause(false, false, "")
}

fn hours(code: &str, h: f64) -> Step {
    Step::hold(code, Some(h * H))
}

fn plan(steps: Vec<Step>) -> Plan {
    Plan {
        name: "By Hand".into(),
        steps,
    }
}

fn run(steps: Vec<Step>) -> Run {
    let id = "0123456789abcdef".into();
    Run::new(id, "w1", &plan(steps), &utc(0.0), None).unwrap()
}

/// Step `i` of `r` run from hour `from` to hour `to`, its take kept.
fn ran(r: &mut Run, i: usize, from: f64, to: f64) {
    r.begin(i, &utc(from), &[]).unwrap();
    let take = format!("take {}", i + 1);
    let kept = (!r.plan.steps[i].is_pause()).then_some(take.as_str());
    r.end(i, &utc(to), kept).unwrap();
}

/// A whole visit of step `step` in `code`, 5 min from hour `h`.
fn read(step: usize, code: &str, h: f64, amp: f64) -> Read {
    Read {
        step,
        position: p(code),
        visit_unix: at(h),
        from_unix: at(h),
        to_unix: at(h) + 300.0,
        amplitude_deg: Some(amp),
        rate_s_per_day: Some(0.1),
        whole: true,
    }
}

/// Three visits in `code` from hour `h`, 5 min apart.
fn three(step: usize, code: &str, h: f64, amp: f64) -> Vec<Read> {
    (0..3)
        .map(|k| read(step, code, h + f64::from(k) / 12.0, amp))
        .collect()
}

fn six_by_hand(each_h: f64) -> Plan {
    plan(vec![
        pause(true, true, "Note the dial time"),
        Step::cycle(RunDownPositions::CycleSix, Until::ForH { h: each_h }),
    ])
}

/// Peter's six positions, a day each: 11 steps, in the order a stand turns
/// them, with no pause first, each held as any one position is.
#[test]
fn six_positions_run_as_eleven_steps_with_no_pause_first() {
    let kept = six_by_hand(24.0);
    let r = Run::new("0123456789abcdef".into(), "w1", &kept, &utc(0.0), None).unwrap();
    let steps = &r.plan.steps;
    assert_eq!((steps.len(), r.steps.len()), (11, 11));
    let held: Vec<Position> = (0..11).filter_map(|i| held_position(&r.plan, i)).collect();
    assert_eq!(held, Position::ALL);
    for (i, s) in steps.iter().enumerate() {
        match i % 2 {
            1 => assert_eq!(*s, pause(true, false, "Note the dial time"), "{i}"),
            _ => {
                assert_eq!(s.until(), Some(Until::ForH { h: 24.0 }), "{i}");
                assert_eq!(s.timings().1, HELD_STRETCH_S, "{i}");
            }
        }
    }
    // Laid out again it is the same: the run keeps the steps it began with.
    assert_eq!(r.plan.laid_out(), r.plan);
    assert_eq!(
        words::plan_caption(&kept),
        "Runs as 11 steps · ends after step 11"
    );
    // After another step, the first pause stays.
    let mut after = kept.clone();
    after.steps.insert(0, hours("DU", 1.0));
    assert_eq!(after.laid_out().steps.len(), 13);
    assert!(after.laid_out().steps[1].is_pause());
    assert_eq!(after.runs_as(1), [1, 3, 5, 7, 9, 11]);
}

/// Before Each Position needs a Cycle through two or more next: anywhere
/// else the pause is Once, on the card and in a run.
#[test]
fn before_each_position_needs_a_cycle_of_two_next() {
    let two = Step::cycle(
        RunDownPositions::Chosen(vec!["CH".into(), "CB".into()]),
        Until::ForH { h: 1.0 },
    );
    let each = || pause(true, true, "");
    let settled = |steps: Vec<Step>| {
        let mut p = plan(steps);
        p.settle_pauses();
        p.steps[0] == each()
    };
    assert!(settled(vec![each(), two]));
    let others = [
        vec![each()],
        vec![each(), hours("CH", 1.0)],
        vec![each(), Step::dynamic_poise()],
        vec![each(), Step::positions_test(Wind::FullWind)],
        vec![each(), wind(), hours("CH", 1.0)],
    ];
    for steps in others {
        let laid = plan(steps.clone()).laid_out().steps;
        assert_eq!((laid.len(), &laid[0]), (steps.len(), &wind()));
        assert!(!settled(steps));
    }
}

/// Hours since the wind count from Resume after a Full Wind pause, and run
/// through one without; the pause itself is still on the wind before it.
#[test]
fn a_full_wind_pause_is_a_new_wind_and_another_is_not() {
    for (step, since_h) in [(wind(), 1.0), (wait(), 28.0)] {
        let mut r = run(vec![hours("DU", 24.0), step, hours("DD", 24.0)]);
        ran(&mut r, 0, 0.0, 24.0);
        r.begin(1, &utc(24.0), &[]).unwrap();
        assert_eq!(r.wind_h_at(at(26.0)), 26.0, "paused, not wound yet");
        r.resume(&utc(27.0)).unwrap();
        r.begin(2, &utc(27.0), &[]).unwrap();
        assert_eq!(r.wind_h_at(at(28.0)), since_h);
        assert_eq!(r.wound_for(0), at(0.0));
        // The step's own length runs from its start either way.
        assert_eq!(next(&r, at(50.9), &[]), Next::Running(2));
        assert_eq!(next(&r, at(51.0), &[]), Next::End(2));
    }
}

/// Stopped in a pause, the watch wasn't wound: nothing counts from it.
#[test]
fn a_pause_the_plan_was_stopped_in_is_no_wind() {
    let mut r = run(vec![hours("DU", 1.0), wind(), hours("DD", 1.0)]);
    ran(&mut r, 0, 0.0, 1.0);
    r.begin(1, &utc(1.0), &[]).unwrap();
    r.stop(&utc(3.0), None).unwrap();
    assert_eq!(r.wound_unix(), at(0.0));
    assert_eq!(r.paused(), None);
    assert!(r.resume(&utc(4.0)).is_err());
}

/// The computer's clock set back in a pause: hours count from Resume on
/// the clock as it is, and no visit from before the wind is let in, though
/// its time now reads as later.
#[test]
fn a_clock_set_back_in_a_pause_lets_no_old_visit_in() {
    let mut r = run(vec![
        hours("CR", 30.0),
        wind(),
        hours("CR", 1.0),
        Step::dynamic_poise(),
    ]);
    ran(&mut r, 0, 0.0, 30.0);
    r.begin(1, &utc(30.0), &[]).unwrap();
    // 26 h of pause and a clock 40 h back.
    assert_eq!(
        row_state(&r, 1, at(16.0)),
        Some(RowState::Paused { for_s: 0.0 })
    );
    r.resume(&utc(16.0)).unwrap();
    r.begin(2, &utc(16.0), &[]).unwrap();
    assert_eq!(r.wind_h_at(at(18.0)), 2.0);
    r.end(2, &utc(17.0), None).unwrap();
    // Read at hour 17 of the old clock, at 120 degrees.
    let old = three(0, "CR", 17.0, 120.0);
    assert_eq!(next(&r, at(17.0), &old), Next::Start(3));
}

/// A watch wound after a long Cycle runs its Dynamic Poise, though it was
/// last read far down; not wound, the low visits still count.
#[test]
fn visits_before_the_wind_skip_no_dynamic_poise() {
    for (step, runs) in [(wind(), true), (wait(), false)] {
        let mut r = run(vec![hours("CR", 40.0), step, Step::dynamic_poise()]);
        ran(&mut r, 0, 0.0, 40.0);
        ran(&mut r, 1, 40.0, 41.0);
        let low = three(0, "CR", 39.0, 120.0);
        let want = match runs {
            true => Next::Start(2),
            false => Next::Skip {
                step: 2,
                mean_deg: 120.0,
            },
        };
        assert_eq!(next(&r, at(41.0), &low), want);
    }
}

/// "Until it has fallen" after a new wind takes neither its full-wind
/// figure nor "now" from before it.
#[test]
fn a_fall_is_read_on_its_own_wind_alone() {
    let fallen = Step::cycle(
        RunDownPositions::One("CR".into()),
        Until::FallenBy { deg: 70.0 },
    );
    let mut r = run(vec![hours("CR", 30.0), wind(), fallen]);
    ran(&mut r, 0, 0.0, 30.0);
    ran(&mut r, 1, 30.0, 31.0);
    r.begin(2, &utc(31.0), &[p("CR")]).unwrap();
    // 290 at full wind, 200 at the end of the last wind.
    let mut reads = [three(0, "CR", 0.1, 290.0), three(0, "CR", 29.0, 200.0)].concat();
    let says = |r: &Run, reads: &[Read], h: f64| words::waiting(r, 2, reads, at(h), CROWN);
    assert_eq!(next(&r, at(31.1), &reads), Next::Running(2));
    let unread = "Step 3 waits: no whole visit read yet, ends at 70° below full wind";
    assert_eq!(says(&r, &reads, 31.1).as_deref(), Some(unread));
    reads.extend(three(2, "CR", 31.1, 280.0));
    reads.extend(three(2, "CR", 50.0, 211.0));
    assert_eq!(next(&r, at(50.3), &reads), Next::Running(2));
    let by = "Step 3 waits: amplitude 69° below full wind, ends at 70°";
    assert_eq!(says(&r, &reads, 50.3).as_deref(), Some(by));
    reads.extend(three(2, "CR", 51.0, 209.0));
    assert_eq!(next(&r, at(51.3), &reads), Next::End(2));
}

/// 24 Hours After is due 24 h after the latest wind, and pairs only with a
/// Full Wind Positions Test since: with a Full Wind pause between, it
/// needs another, and the plan can't start.
#[test]
fn a_24_hours_after_step_counts_and_pairs_on_the_latest_wind() {
    let test = Step::positions_test;
    let paired = |between: Step| {
        let p = plan(vec![test(Wind::FullWind), between, test(Wind::DayAfter)]);
        full_wind_step(&p, 2)
    };
    assert_eq!(paired(wait()), Some(0));
    assert_eq!(paired(wind()), None);

    let steps = vec![
        test(Wind::FullWind),
        hours("DU", 30.0),
        wind(),
        test(Wind::FullWind),
        test(Wind::DayAfter),
    ];
    let mut r = run(steps);
    assert_eq!(first_unpaired(&r.plan), None);
    assert_eq!(full_wind_step(&r.plan, 4), Some(3));
    ran(&mut r, 0, 0.0, 0.1);
    ran(&mut r, 1, 0.1, 30.1);
    // Its wind is still to come: no time of day to give, though the 24 h
    // from the first wind are over.
    assert_eq!(row_state(&r, 4, at(30.1)), Some(RowState::DueAfterWind));
    assert!(!r.needs(&r.link(0)), "no step on its wind compares with it");
    ran(&mut r, 2, 30.1, 40.0);
    assert!(r.needs(&r.link(3)));
    ran(&mut r, 3, 40.0, 40.1);
    let due = at(64.0);
    assert_eq!(
        next(&r, at(41.0), &[]),
        Next::Wait {
            step: 4,
            at_unix: due
        }
    );
    assert_eq!(
        row_state(&r, 4, at(41.0)),
        Some(RowState::Due { at_unix: due })
    );
    assert_eq!(next(&r, due, &[]), Next::Start(4));
    assert!(r.pairs_with(at(40.0)) && !r.pairs_with(at(39.0)));
}

/// Before the start, set lengths and the positions sure to be read count
/// from 0 again after a Full Wind pause; a pause without one lasts nobody
/// knows how long, so nothing after it is sure to be a full-wind visit.
#[test]
fn before_the_start_a_full_wind_pause_counts_from_0_again() {
    let test = Step::positions_test;
    let after = |between: Step| {
        let p = plan(vec![
            hours("DU", 40.0),
            between,
            test(Wind::FullWind),
            test(Wind::DayAfter),
        ]);
        set_before_h(&p, 3)
    };
    assert_eq!(after(wind()), None);
    assert_eq!(after(wait()), Some(40), "the pause only adds to it");

    let fallen = || {
        Step::cycle(
            RunDownPositions::One("CH".into()),
            Until::FallenBy { deg: 70.0 },
        )
    };
    let lacks = |steps: Vec<Step>| {
        let last = steps.len() - 1;
        needs_reference(&plan(steps), last)
    };
    assert_eq!(lacks(vec![hours("CR", 40.0), wind(), fallen()]), None);
    assert_eq!(
        lacks(vec![hours("CR", 1.0), wait(), fallen()]),
        Some(p("CH"))
    );
    // Read near the wind before, which doesn't count for this one.
    let steps = vec![hours("CH", 1.0), wind(), hours("CR", 3.0), fallen()];
    assert_eq!(lacks(steps), Some(p("CH")));
    let steps = vec![hours("CH", 1.0), wait(), hours("CR", 3.0), fallen()];
    assert_eq!(lacks(steps), None);
}

/// The watch stops part way: the plan goes to the next Full Wind pause,
/// the steps between passed over, and the step after it runs to its end;
/// with no such pause it ends as before.
#[test]
fn a_stopped_watch_goes_to_the_next_full_wind_pause() {
    let steps = |last: Step| {
        vec![
            hours("DU", 60.0),
            wait(),
            Step::dynamic_poise(),
            last,
            hours("DD", 1.0),
        ]
    };
    let stopped = |last: Step| {
        let mut r = run(steps(last));
        r.begin(0, &utc(0.0), &[]).unwrap();
        r.end_stopped(0, &utc(41.2), &utc(41.0), Some("take 1"))
            .unwrap();
        r
    };
    let mut r = stopped(wind());
    assert!(r.watch_stopped());
    assert_eq!(next(&r, at(41.2), &[]), Next::Start(3));
    assert_eq!(row_state(&r, 2, at(41.2)), Some(RowState::StoppedByThen));
    r.begin(3, &utc(41.2), &[]).unwrap();
    let title = |r: &Run| says(r, at(41.2), CROWN, true).unwrap().title;
    assert_eq!(title(&r), "Paused After Step 1 of 5");
    for i in [1, 2] {
        assert_eq!(row_state(&r, i, at(42.0)), Some(RowState::PassedOver));
    }
    let row = |r: &Run, i: usize| words::row_state(row_state(r, i, at(42.0)).unwrap());
    assert_eq!(row(&r, 2), "Skipped: the watch stopped");
    r.resume(&utc(43.0)).unwrap();
    assert!(!r.watch_stopped(), "wound since");
    assert_eq!(next(&r, at(43.0), &[]), Next::Start(4));
    ran(&mut r, 4, 43.0, 44.0);
    assert_eq!(next(&r, at(44.0), &[]), Next::Done);
    // How far it got is on the wind it was on.
    assert_eq!(row(&r, 0), "Stopped at 41.0 h, before its 60 h were up");
    assert_eq!(words::group_tags(&r, false, at(44.0)), "");

    let r = stopped(wait());
    assert_eq!(next(&r, at(41.2), &[]), Next::Done);
    assert_eq!(row_state(&r, 3, at(41.2)), Some(RowState::NeverStarts));
}

/// A Cycle until it stops needn't be a plan's last step: a Full Wind pause
/// after it goes on.
#[test]
fn a_full_wind_pause_goes_on_after_a_cycle_until_it_stops() {
    let ends = |steps: Vec<Step>| words::plan_caption(&plan(steps));
    let down = || Step::cycle(RunDownPositions::CycleSix, Until::Stops);
    let steps = vec![down(), Step::dynamic_poise(), wind(), hours("DU", 1.0)];
    let p = plan(steps.clone());
    let row = |i| row_before_start(&p, i);
    assert_eq!(row(1), Some(RowState::StoppedByThen));
    assert_eq!(
        (row(2), row(3)),
        (Some(RowState::After(2)), Some(RowState::After(3)))
    );
    assert_eq!(ends(steps), "4 steps · ends after step 4");
    let steps = vec![down(), wait(), hours("DU", 1.0)];
    assert_eq!(ends(steps), "3 steps · ends when the watch stops");
}

/// Open Run-Down joins the Cycles of one wind: the latest with two takes
/// or more, naming those left out. With one a wind it isn't offered; with
/// pauses that don't wind, all six are one run-down.
#[test]
fn the_run_down_joins_the_cycles_of_one_wind() {
    let one = || hours("DU", 1.0);
    let done = |steps: Vec<Step>| {
        let mut r = run(steps);
        for i in 0..r.steps.len() {
            ran(&mut r, i, i as f64, i as f64 + 1.0);
        }
        r
    };
    let read = |r: &Run| -> Vec<usize> {
        let read = run_down::read_steps(&r.plan, r);
        read.into_iter().map(|(i, _)| i).collect()
    };
    let left = |r: &Run| {
        let read = run_down::read_steps(&r.plan, r);
        run_down::other_wind_words(&r.plan, r, &read)
    };
    let mut r = done(vec![one(), wind(), one(), one(), wind(), one(), one()]);
    assert_eq!(read(&r), [5, 6]);
    let earlier = "Steps 1, 3, 4 are left out: they ran on an earlier wind.";
    assert_eq!(left(&r).as_deref(), Some(earlier));
    // The last one's take wasn't kept: the wind before has two.
    r.steps[6].take = None;
    assert_eq!(read(&r), [2, 3]);
    let another = "Steps 1, 6 are left out: they ran on another wind.";
    assert_eq!(left(&r).as_deref(), Some(another));
    // Its time from the wind is from its own.
    assert_eq!(run_down::run_s(&r, 3, None), Some(2.0 * H));

    let each = |full_wind: bool| {
        let six = Step::cycle(RunDownPositions::CycleSix, Until::ForH { h: 1.0 });
        done(vec![pause(full_wind, true, ""), six])
    };
    let r = each(true);
    assert!(!run_down::offered(&r.plan, &r));
    let r = each(false);
    assert!(run_down::offered(&r.plan, &r));
    assert_eq!(read(&r), [0, 2, 4, 6, 8, 10]);
    assert_eq!(left(&r), None);
}

/// A run left paused is not one the app stopped in; one left in any other
/// step still is (#3198).
#[test]
fn a_run_left_paused_is_not_cut_short() {
    let mut r = run(vec![hours("DU", 1.0), wind(), hours("DD", 1.0)]);
    r.begin(0, &utc(0.0), &[]).unwrap();
    assert_eq!(interrupted(&r, &[], at(90.0)).map(|i| i.step), Some(0));
    r.end(0, &utc(1.0), None).unwrap();
    r.begin(1, &utc(1.0), &[]).unwrap();
    assert_eq!(interrupted(&r, &[], at(90.0)), None);
    r.resume(&utc(90.0)).unwrap();
    assert_eq!(interrupted(&r, &[], at(90.0)).map(|i| i.step), Some(2));
}

/// What a pause without a wind keeps answers every rule as the visits all
/// did: the fall's full-wind figure and its "now", and a Dynamic Poise's
/// skip. Before a new wind nothing is kept.
#[test]
fn a_restart_in_a_pause_judges_as_no_restart_does() {
    let steps = |then: Step| vec![hours("CR", 30.0), hours("CL", 1.0), wait(), then];
    let fallen = || {
        Step::cycle(
            RunDownPositions::Chosen(vec!["CR".into(), "CL".into()]),
            Until::FallenBy { deg: 100.0 },
        )
    };
    // CR every 5 min over 30 h, falling 6 degrees an hour, then CL.
    let mut reads: Vec<Read> = (0..360)
        .map(|k| f64::from(k) / 12.0)
        .map(|h| read(0, "CR", h, 300.0 - 6.0 * h))
        .collect();
    reads.extend(three(1, "CL", 1.5, 290.0));
    reads.extend(three(1, "CL", 30.1, 130.0));
    reads.push(Read {
        whole: false,
        ..read(1, "CL", 30.8, 20.0)
    });
    let paused = |then: Step| {
        let mut r = run(steps(then));
        ran(&mut r, 0, 0.0, 30.0);
        ran(&mut r, 1, 30.0, 31.0);
        r.begin(2, &utc(31.0), &[]).unwrap();
        r.keep_paused(2, 0, "Bench", &reads);
        // Through the file, as a restart reads it.
        let file = serde_json::to_string(&r).unwrap();
        serde_json::from_str::<Run>(&file).unwrap()
    };
    let mut r = paused(fallen());
    let kept = r.steps[2].paused.clone().unwrap().reads;
    assert!(
        kept.len() < 40 && kept.iter().all(|k| k.whole),
        "{}",
        kept.len()
    );
    r.resume(&utc(40.0)).unwrap();
    assert_eq!(r.steps[2].paused, None);
    r.begin(3, &utc(40.0), &[p("CR"), p("CL")]).unwrap();
    let ps = r.positions(3);
    let judged = |reads: &[Read]| until::fall(&ps, reads, r.wound_for(3), at(40.0));
    assert_eq!(judged(&kept), judged(&reads));
    assert!(matches!(judged(&kept), until::Fall::By(x) if x > 100.0));
    assert_eq!(next(&r, at(40.0), &kept), Next::End(3));

    let mut r = paused(Step::dynamic_poise());
    let kept = r.steps[2].paused.clone().unwrap().reads;
    r.resume(&utc(40.0)).unwrap();
    let skip = next(&r, at(40.0), &reads);
    assert!(matches!(skip, Next::Skip { step: 3, .. }), "{skip:?}");
    assert_eq!(next(&r, at(40.0), &kept), skip);

    let mut r = run(vec![hours("CR", 30.0), wind(), fallen()]);
    ran(&mut r, 0, 0.0, 30.0);
    r.begin(1, &utc(30.0), &[]).unwrap();
    r.keep_paused(1, 0, "Bench", &reads);
    assert_eq!(r.steps[1].paused.as_ref().unwrap().reads, []);
}

/// Which plans run by hand: every step in one position, with a pause
/// wherever it changes.
#[test]
fn a_plan_by_hand_never_has_to_turn_the_watch() {
    let by_hand = |steps: Vec<Step>| !needs_stand(&plan(steps));
    let six = || Step::cycle(RunDownPositions::CycleSix, Until::Stops);
    assert!(by_hand(six_by_hand(24.0).steps));
    assert!(by_hand(vec![hours("DU", 1.0)]));
    assert!(
        by_hand(vec![hours("DU", 1.0), hours("CH", 2.0)]),
        "one place"
    );
    assert!(by_hand(vec![hours("DU", 1.0), wait(), hours("DD", 1.0)]));
    assert!(!by_hand(vec![hours("DU", 1.0), hours("DD", 1.0)]));
    assert!(!by_hand(vec![six()]));
    assert!(!by_hand(vec![wind(), six()]), "one pause, six positions");
    assert!(!by_hand(vec![wait(), Step::dynamic_poise()]));
    assert!(!by_hand(vec![Step::positions_test(Wind::FullWind)]));

    let line = |steps: Vec<Step>, names| before_start_by_hand(&plan(steps), names);
    assert_eq!(
        line(six_by_hand(24.0).steps, CROWN),
        "Wind the watch fully, put it in Dial Up, then Start Plan on the Listen card."
    );
    let up = line(vec![wind(), hours("CR", 1.0)], PositionNames::HourUp);
    assert!(!up.contains("Crown") && up.contains("Up,"), "{up}");
}

/// The words on the sheet, the pane, the status bar and the row.
#[test]
fn a_paused_plan_says_what_to_do_and_what_resume_starts() {
    let mut r = Run::new(
        "0123456789abcdef".into(),
        "w1",
        &six_by_hand(24.0),
        &utc(0.0),
        None,
    )
    .unwrap();
    assert_eq!(says(&r, at(1.0), CROWN, true), None);
    ran(&mut r, 0, 0.0, 24.0);
    r.begin(1, &utc(24.0), &[]).unwrap();
    let s = says(&r, at(27.2), CROWN, true).unwrap();
    assert_eq!(
        s,
        Says {
            title: "Paused After Step 1 of 11".into(),
            todo: vec![
                "Wind the watch fully.".into(),
                "Put it in Dial Down.".into(),
                "Note the dial time".into()
            ],
            starts: "Resume starts step 3: Dial Down for 24 h.".into(),
            so_far: "Paused for 3 h 12 min. Nothing is recorded until Resume.".into(),
        }
    );
    let line = "Paused. Wind the watch fully. Put it in Dial Down. Note the dial time";
    assert_eq!(s.line(), line);
    // A stand puts it there itself.
    let todo = says(&r, at(27.2), CROWN, false).unwrap().todo;
    assert_eq!(todo, ["Wind the watch fully.", "Note the dial time"]);
    let state = row_state(&r, 1, at(27.2)).unwrap();
    assert_eq!(words::row_state(state), "Paused for 3 h 12 min");
    let small = words::settings_line(&r.plan.steps[1], CROWN);
    assert_eq!(small, "Full Wind · Note the dial time");

    let mut r = run(vec![wait(), Step::positions_test(Wind::FullWind), wait()]);
    r.begin(0, &utc(0.0), &[]).unwrap();
    let s = says(&r, at(0.0), CROWN, true).unwrap();
    assert_eq!(s.title, "Paused at Step 1 of 3");
    let starts = "Resume starts step 2: Positions Test (Full Wind: 6 Positions).";
    assert_eq!((s.starts.as_str(), s.line().as_str()), (starts, "Paused."));
    r.end(0, &utc(0.0), None).unwrap();
    ran(&mut r, 1, 0.0, 0.2);
    r.begin(2, &utc(0.2), &[]).unwrap();
    let s = says(&r, at(0.3), CROWN, true).unwrap();
    assert_eq!(s.starts, "Resume ends the plan.");
}

/// A message of 200 characters on one line is kept; a longer one, or one
/// of two lines, is refused. The file says a pause plainly, and one with
/// nothing set reads.
#[test]
fn a_pauses_message_is_one_line_of_200_characters() {
    let kept = |note: &str| plan(vec![pause(false, false, note)]).check().is_ok();
    assert!(kept("") && kept(&"é".repeat(200)));
    assert!(!kept(&"é".repeat(201)) && !kept("one\ntwo"));
    let file = serde_json::to_string(&Step::pause()).unwrap();
    assert_eq!(file, r#"{"kind":"pause","full_wind":true}"#);
    let bare: Step = serde_json::from_str(r#"{"kind":"pause"}"#).unwrap();
    assert_eq!(bare, wait());
}
