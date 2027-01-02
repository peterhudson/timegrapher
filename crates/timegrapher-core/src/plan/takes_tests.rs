//! The Takes list's rows: a plan run's takes under one row (A8, #3062).

use std::fs;
use std::path::{Path, PathBuf};

use super::super::store;
use super::super::words;
use super::super::{Plan, Run, Step, Wind};
use super::*;
use crate::library::{Library, Watch, TAKES};

const R1: &str = "0123456789abcdef";
const R2: &str = "fedcba9876543210";
/// A run named by a take, with no file in the watch's folder.
const GONE: &str = "00000000000000aa";
/// A run whose file can't be read.
const BAD: &str = "00000000000000bb";

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-plan-takes-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

fn plan(name: &str, n: usize) -> Plan {
    Plan {
        name: name.into(),
        steps: vec![Step::positions_test(Wind::FullWind); n],
    }
}

/// A take started at `started`, made by `link` (run, step) if given.
fn take(dir: &Path, started: &str, link: Option<(&str, u32)>) {
    fs::create_dir_all(dir).unwrap();
    let mut toml = String::from("watch = \"W\"\nbph = 28800\n");
    if let Some((run, step)) = link {
        toml += &format!("plan_run = {{ run = \"{run}\", step = {step} }}\n");
    }
    toml += "\n[[recording]]\nfile = \"take_part01-001.flac\"\nposition = \"DU\"\n";
    fs::write(dir.join("session.toml"), toml).unwrap();
    fs::write(dir.join("take_part01-001.flac"), vec![0u8; 1000]).unwrap();
    fs::write(
        dir.join("session.json"),
        format!(r#"{{"started_utc":"{started}","duration_s":120.0}}"#),
    )
    .unwrap();
}

fn run(id: &str, name: &str, n: usize) -> Run {
    Run::new(id.into(), "w", &plan(name, n), "2026-12-11T08:00:00Z", None).unwrap()
}

/// The rows as names: a take's folder name, or a run's plan name with
/// its takes' folder names.
fn named(e: &WatchEntry) -> Vec<String> {
    rows(e)
        .iter()
        .map(|r| match r {
            TakesRow::Take(i) => e.takes[*i].name.clone(),
            TakesRow::Plan(g) => {
                let takes: Vec<&str> = g.takes.iter().map(|i| e.takes[*i].name.as_str()).collect();
                format!("{} [{}]", g.run(e).plan.name, takes.join(", "))
            }
        })
        .collect()
}

/// A run's takes sit under one row, where its newest take would, in step
/// order; a take naming a run the watch lacks, or one whose file can't be
/// read, is listed on its own, never as an error (Felix 41 on #3068).
#[test]
fn a_runs_takes_go_under_one_row_and_a_missing_run_is_no_group() {
    let root = scratch("rows");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("W")).unwrap();
    let takes = dir.join(TAKES);
    take(&takes.join("a"), "2026-12-11T08:00:00Z", Some((R1, 1)));
    take(&takes.join("b"), "2026-12-11T08:30:00Z", None);
    take(&takes.join("c"), "2026-12-11T09:00:00Z", Some((R1, 3)));
    take(&takes.join("d"), "2026-12-11T08:40:00Z", Some((R1, 2)));
    take(&takes.join("e"), "2026-12-11T10:00:00Z", Some((GONE, 1)));
    take(&takes.join("f"), "2026-12-11T11:00:00Z", Some((BAD, 1)));
    take(&takes.join("g"), "2026-12-10T08:00:00Z", Some((R2, 1)));
    store::create_run(&dir, &run(R1, "Morning Check", 3)).unwrap();
    store::create_run(&dir, &run(R2, "Quick", 1)).unwrap();
    let runs = dir.join(store::RUNS);
    fs::write(runs.join(format!("{BAD}.json")), "{").unwrap();
    // A copy of a run under another name groups nothing twice.
    fs::copy(
        runs.join(format!("{R1}.json")),
        runs.join("aaaaaaaaaaaaaaaa.json"),
    )
    .unwrap();
    lib.scan();
    let e = lib.find("W").unwrap();
    assert_eq!(e.takes.len(), 7, "every take is still listed");
    assert_eq!(e.plan_runs.len(), 2, "{:?}", e.plan_runs);
    assert_eq!(
        named(e),
        ["f", "e", "Morning Check [a, d, c]", "b", "Quick [g]"]
    );
    // The link is read from the session file and kept in the cache.
    let c = e.takes.iter().find(|t| t.name == "c").unwrap();
    assert_eq!(c.plan_run.as_ref().map(|l| l.step), Some(3));
    let mut again = Library::open(&root).unwrap();
    again.scan();
    assert_eq!(named(again.find("W").unwrap()), named(e));
    fs::remove_dir_all(root).unwrap();
}

/// A take moved to another watch keeps its link, but that watch has no
/// such run: it is listed there on its own, and the run's row keeps the
/// takes still in its own watch.
#[test]
fn a_take_moved_to_another_watch_is_listed_on_its_own_there() {
    let root = scratch("moved");
    let mut lib = Library::create(&root).unwrap();
    let from = lib.add(&Watch::new("From")).unwrap();
    let to = lib.add(&Watch::new("To")).unwrap();
    take(
        &from.join(TAKES).join("a"),
        "2026-12-11T08:00:00Z",
        Some((R1, 1)),
    );
    take(
        &to.join(TAKES).join("b"),
        "2026-12-11T09:00:00Z",
        Some((R1, 2)),
    );
    store::create_run(&from, &run(R1, "Morning Check", 2)).unwrap();
    lib.scan();
    assert_eq!(named(lib.find("From").unwrap()), ["Morning Check [a]"]);
    assert_eq!(named(lib.find("To").unwrap()), ["b"]);
    fs::remove_dir_all(root).unwrap();
}

/// Two takes of one step (none today; a take copied in could be) go in
/// the order they started.
#[test]
fn two_takes_of_one_step_go_in_the_order_they_started() {
    let root = scratch("same-step");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("W")).unwrap();
    let takes = dir.join(TAKES);
    take(&takes.join("late"), "2026-12-11T09:00:00Z", Some((R1, 1)));
    take(&takes.join("early"), "2026-12-11T08:00:00Z", Some((R1, 1)));
    take(&takes.join("two"), "2026-12-11T07:00:00Z", Some((R1, 2)));
    store::create_run(&dir, &run(R1, "Morning Check", 2)).unwrap();
    lib.scan();
    assert_eq!(
        named(lib.find("W").unwrap()),
        ["Morning Check [early, late, two]"]
    );
    fs::remove_dir_all(root).unwrap();
}

fn unix(utc: &str) -> f64 {
    crate::full_wind::unix_of_utc(utc).unwrap()
}

/// The run's row's tags say whether it runs or was stopped and how many
/// steps are done, and nothing once it finished; its hover gives each
/// step in the pane's own words (Hugh 166 on #3062).
#[test]
fn a_runs_row_says_how_far_it_got() {
    let now = unix("2026-12-11T09:30:00Z");
    let mut r = run(R1, "Morning Check ", 3);
    r.begin(0, "2026-12-11T08:00:00Z", &[]).unwrap();
    r.end(0, "2026-12-11T08:22:00Z", Some("a")).unwrap();
    r.begin(1, "2026-12-11T09:00:00Z", &[]).unwrap();
    assert_eq!(
        words::group_tags(&r, true, now),
        "Running · 1 of 3 steps done"
    );
    // The app stopped part way (A7 words the prompt).
    assert_eq!(words::group_tags(&r, false, now), "1 of 3 steps done");
    assert_eq!(
        words::group_hover_utc(&r, now),
        "Test Plan \"Morning Check\"\n\n\
         Step 1, Positions Test (Full Wind: 6 Positions): Done 08:22 · 22:00\n\
         Step 2, Positions Test (Full Wind: 6 Positions): 30:00 so far\n\
         Step 3, Positions Test (Full Wind: 6 Positions): After step 2"
    );
    r.stop("2026-12-11T09:10:00Z", Some("b")).unwrap();
    assert_eq!(
        words::group_tags(&r, false, now),
        "Stopped · 1 of 3 steps done"
    );
    assert_eq!(
        words::group_hover_utc(&r, now),
        "Test Plan \"Morning Check\"\n\n\
         Step 1, Positions Test (Full Wind: 6 Positions): Done 08:22 · 22:00\n\
         Step 2, Positions Test (Full Wind: 6 Positions): Stopped 09:10 · 10:00\n\
         Step 3, Positions Test (Full Wind: 6 Positions): Not run"
    );
    let mut one = run(R2, "Quick", 1);
    one.begin(0, "2026-12-11T08:00:00Z", &[]).unwrap();
    assert_eq!(words::group_tags(&one, false, now), "0 of 1 step done");
    one.end(0, "2026-12-11T08:41:00Z", Some("a")).unwrap();
    assert_eq!(words::group_tags(&one, false, now), "", "finished");
    assert_eq!(words::step_tag(2), "Step 2");
}

/// A finished plan whose steps after a Run Down never started shows no
/// tag: it isn't "1 of 2 steps done" for ever.
#[test]
fn a_finished_plan_with_steps_after_a_run_down_shows_no_tag() {
    let now = unix("2026-12-13T09:00:00Z");
    let p = Plan {
        name: "Down".into(),
        steps: vec![
            Step::cycle(
                super::super::RunDownPositions::Current,
                super::super::Until::Stops,
            ),
            Step::positions_test(Wind::FullWind),
        ],
    };
    let mut r = Run::new(R1.into(), "w", &p, "2026-12-11T08:00:00Z", None).unwrap();
    r.begin(0, "2026-12-11T08:00:00Z", &[]).unwrap();
    r.end(0, "2026-12-12T22:00:00Z", Some("a")).unwrap();
    assert_eq!(words::group_tags(&r, false, now), "");
}

/// A plan's row covers all its takes, and with one of them picked too each
/// is still covered once; the takes come newest first, in whatever order
/// they were picked, and a folder no longer there is no take.
#[test]
fn rows_picked_cover_each_take_once_newest_first() {
    let root = scratch("covered");
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("W")).unwrap();
    let takes = dir.join(TAKES);
    take(&takes.join("a"), "2026-12-11T08:00:00Z", Some((R1, 1)));
    take(&takes.join("b"), "2026-12-11T08:30:00Z", None);
    take(&takes.join("c"), "2026-12-11T09:00:00Z", Some((R1, 2)));
    take(&takes.join("d"), "2026-12-11T10:00:00Z", None);
    store::create_run(&dir, &run(R1, "Morning Check", 2)).unwrap();
    drop(lib);
    let lib = Library::open(&root).unwrap();
    let e = &lib.watches[0];
    let names = |picked: &[PathBuf]| -> Vec<&str> {
        let of = covered(e, picked).into_iter();
        of.map(|i| e.takes[i].name.as_str()).collect()
    };
    let at = |name: &str| e.take_dir(e.takes.iter().find(|t| t.name == name).unwrap());
    let plan = store::run_path(&e.dir, R1).unwrap();
    assert!(names(&[]).is_empty());
    assert_eq!(names(&[at("b"), at("d")]), ["d", "b"]);
    assert_eq!(names(std::slice::from_ref(&plan)), ["c", "a"]);
    assert_eq!(
        names(&[at("a"), plan, at("b"), takes.join("x")]),
        ["c", "b", "a"]
    );
    let _ = fs::remove_dir_all(&root);
}
