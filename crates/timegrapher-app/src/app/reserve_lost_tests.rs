//! A cycled run whose app loses sound (#3729, Norm 262): the visit runs
//! later by what was lost, and the loss is no stop of the watch.

use super::*;

/// A visit of 5 s of Settle and 20 s measured that loses 40 s of sound
/// part way turns once it has measured its 20 s, and the next one, losing
/// more than the ten minutes that end a run, does the same: no stop is
/// listed and the run goes on.
#[test]
fn a_visit_that_loses_sound_is_still_measured_whole() {
    let chosen = ["DU", "DD"].map(String::from).to_vec();
    let cycle = Step::cycle(
        RunDownPositions::Chosen(chosen),
        plan::Until::ForH { h: 5.0 },
    );
    let plan = Plan {
        name: "Lost".into(),
        steps: vec![cycle.timed(5.0, 20.0)],
    };
    let mut b = bench("lost-sound", &[plan]);
    b.app.start_plan_at(T0);
    b.until(T0, "the run began", |a| a.reserve_running());
    hear_run(&mut b, 15, 0, T0);
    for (heard_s, lost_s) in [(15, 40), (43, 700)] {
        let tx = b.input.as_ref().unwrap();
        tx.send(Event::Lost(48_000 * lost_s)).unwrap();
        hear_run_on(&mut b, heard_s, 28, 0, T0 + 100.0);
    }
    let live = b.app.bench.recording.live.as_ref().unwrap();
    assert_eq!(live.lost(), [(15.0, 55.0), (83.0, 783.0)]);
    let visits = b.app.reserve_visits().unwrap();
    let codes: Vec<_> = visits.iter().map(|v| v.position.as_str()).collect();
    assert_eq!(codes, ["DU", "DD", "DU"]);
    // Read every two seconds, so a turn starts within two of its due.
    for (v, lost_s) in visits.iter().zip([40.0, 700.0]) {
        let heard_s = v.to_s.unwrap() - v.measure_from_s - lost_s;
        assert!((20.0..=23.0).contains(&heard_s), "{heard_s} s in {v:?}");
    }
    let t = b.app.bench.test.reserve.as_ref().unwrap();
    assert!(t.running() && t.heard.pauses.is_empty(), "{:?}", t.heard);
}
