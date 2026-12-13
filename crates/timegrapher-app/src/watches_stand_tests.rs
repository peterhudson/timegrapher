//! A take holding a reading a motorised stand flagged says so in the
//! Takes list without a hover: its row's tags, a closed plan run's, and
//! a Dynamic Poise take's hover (#3053, Hugh 186).

use super::*;
use timegrapher_core::plan::takes::PlanGroup;
use timegrapher_core::plan::{Plan, PlanLink, Run, Step, Wind};

const NOTE: &str = "Dial Down (DD): the stand moved 2.5° while this position was measured, \
                    more than the 1° a reading allows.";

/// A take kept as its analysis alone, its notes `notes`.
fn take(name: &str, stand_notes: Vec<String>) -> Take {
    Take {
        name: name.into(),
        bytes: 0,
        audio: false,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: None,
        positions: Vec::new(),
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes,
    }
}

fn entry(takes: Vec<Take>, plan_runs: Vec<Run>) -> WatchEntry {
    WatchEntry {
        dir: "/nowhere/Pepsi".into(),
        watch: timegrapher_core::library::Watch::new("Pepsi"),
        takes,
        photos: Vec::new(),
        plan_runs,
    }
}

fn cx(readings: &TakeReadings) -> TakesContext<'_> {
    TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        on_show: None,
        held: None,
        writing: None,
        readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        now_unix: 0.0,
    }
}

/// A take whose session file kept a stand's note is tagged Stand Fault
/// after its other tags, the whole string; the same take with none has
/// no such tag.
#[test]
fn a_take_with_a_flagged_reading_is_tagged_stand_fault() {
    let readings = TakeReadings::default();
    let t = take("flagged", vec![NOTE.into()]);
    let e = entry(vec![t.clone()], Vec::new());
    assert_eq!(
        take_tags(&e, &t, &cx(&readings)),
        "Analysis Only · Stand Fault"
    );
    let clean = take("clean", Vec::new());
    let e = entry(vec![clean.clone()], Vec::new());
    assert_eq!(take_tags(&e, &clean, &cx(&readings)), "Analysis Only");
}

/// A Dynamic Poise take's hover gives the stand's notes its take kept,
/// after its Beat Error lines; one with none gives none.
#[test]
fn a_flagged_dynamic_poise_takes_hover_gives_the_note() {
    let base = std::env::temp_dir().join(format!("otg-stand-poise-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let e = entry(
        vec![
            take("flagged", vec![NOTE.into()]),
            take("clean", Vec::new()),
        ],
        Vec::new(),
    );
    let e = WatchEntry {
        dir: base.clone(),
        ..e
    };
    let readings = TakeReadings::default();
    let hover = |t: &Take| {
        let dir = e.take_dir(t);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(timegrapher_core::library::POISE_TEST_FILE), "{}").unwrap();
        take_hover(t, &cx(&readings), &dir, None, None)
    };
    let h = hover(&e.takes[0]);
    assert!(h.contains(&format!("\n\n{NOTE}")), "{h}");
    assert!(!hover(&e.takes[1]).contains("the stand moved"));
    let _ = std::fs::remove_dir_all(&base);
}

/// A closed plan run's row hides its takes, so one flagged take tags
/// the run Stand Fault; with none flagged, it has no such tag.
#[test]
fn a_closed_plan_run_with_a_flagged_take_is_tagged() {
    let plan = Plan {
        name: "Check".into(),
        steps: vec![Step::PositionsTest {
            wind: Wind::FullWind,
        }],
    };
    let run = Run::new(
        "0123456789abcdef".into(),
        "Pepsi",
        &plan,
        "2026-12-13T10:00:00.000Z",
        None,
    )
    .unwrap();
    let linked = |notes: Vec<String>| Take {
        plan_run: Some(PlanLink {
            run: "0123456789abcdef".into(),
            step: 0,
        }),
        ..take("step", notes)
    };
    let readings = TakeReadings::default();
    let g = PlanGroup {
        run: 0,
        takes: vec![0],
    };
    let tags = |t: Take| {
        let e = entry(vec![t], vec![run.clone()]);
        plans::started_parts(&e, &g, &cx(&readings)).1
    };
    let flagged = tags(linked(vec![NOTE.into()]));
    assert!(flagged.ends_with(STAND_FAULT), "{flagged}");
    assert!(!tags(linked(Vec::new())).contains(STAND_FAULT));
}
