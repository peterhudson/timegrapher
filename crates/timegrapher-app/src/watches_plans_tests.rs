//! A plan run's row in the Takes table (A8; Hugh 166 on #3062).

use super::*;
use std::collections::BTreeSet;
use timegrapher_core::plan::{store, Plan, Run, Step, Wind};

const RUN: &str = "0123456789abcdef";

/// A library with watch "W": takes "a" (step 1) and "b" (step 2) of a
/// three-step run of "Morning Check", and "c", no plan's. Its folder
/// goes with the guard.
struct Lib {
    root: PathBuf,
    lib: Library,
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn take(dir: &Path, started: &str, step: Option<u32>) {
    std::fs::create_dir_all(dir).unwrap();
    let mut toml = String::from("watch = \"W\"\nbph = 28800\n");
    if let Some(n) = step {
        toml += &format!("plan_run = {{ run = \"{RUN}\", step = {n} }}\n");
    }
    toml += "\n[[recording]]\nfile = \"take_part01-001.flac\"\nposition = \"DU\"\n";
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    std::fs::write(dir.join("take_part01-001.flac"), vec![0u8; 1000]).unwrap();
    std::fs::write(
        dir.join("session.json"),
        format!(r#"{{"started_utc":"{started}","duration_s":120.0}}"#),
    )
    .unwrap();
}

fn lib(tag: &str) -> Lib {
    lib_named(tag, "Morning Check")
}

/// [`lib`] with the plan named `name`.
fn lib_named(tag: &str, name: &str) -> Lib {
    let root = std::env::temp_dir().join(format!("otg-watches-plans-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut lib = Library::create(&root).unwrap();
    let dir = lib.add(&Watch::new("W")).unwrap();
    let takes = dir.join(timegrapher_core::library::TAKES);
    take(&takes.join("a"), "2026-12-11T08:00:00Z", Some(1));
    take(&takes.join("b"), "2026-12-11T08:30:00Z", Some(2));
    take(&takes.join("c"), "2026-12-10T08:00:00Z", None);
    let plan = Plan {
        name: name.into(),
        steps: vec![Step::positions_test(Wind::FullWind); 3],
    };
    let mut run = Run::new(RUN.into(), "w", &plan, "2026-12-11T08:00:00Z", None).unwrap();
    run.begin(0, "2026-12-11T08:00:00Z", &[]).unwrap();
    run.end(0, "2026-12-11T08:22:00Z", Some("a")).unwrap();
    run.begin(1, "2026-12-11T08:30:00Z", &[]).unwrap();
    run.end(1, "2026-12-11T08:52:00Z", Some("b")).unwrap();
    store::create_run(&dir, &run).unwrap();
    lib.scan();
    Lib { root, lib }
}

/// What the table shows: each painted text, and the action a frame gave.
struct Shown {
    texts: Vec<(String, egui::Rect)>,
    act: Option<TakeAction>,
}

impl Shown {
    fn has(&self, text: &str) -> bool {
        self.texts.iter().any(|(t, _)| t == text)
    }

    fn at(&self, text: &str) -> egui::Pos2 {
        let r = self.texts.iter().find(|(t, _)| t == text);
        r.unwrap_or_else(|| panic!("{text} not drawn: {:?}", self.texts))
            .1
            .center()
    }
}

/// The table for `e`, `cx`'s, drawn in a 1000-point window: a frame per
/// list of events, in one context.
struct Table {
    ctx: egui::Context,
    width: f32,
}

impl Table {
    fn new() -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        Table { ctx, width: 1000.0 }
    }

    fn frame(&self, e: &WatchEntry, cx: &TakesContext, events: Vec<egui::Event>) -> Shown {
        let mut act = None;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(self.width, 700.0),
            )),
            events,
            ..Default::default()
        };
        let out = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                act = takes_table(ui, e, cx, None);
            });
        });
        let texts = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
        Shown { texts, act }
    }

    /// A press and release at `at`, each in its frame after a move there:
    /// the action of the release.
    fn click(
        &self,
        e: &WatchEntry,
        cx: &TakesContext,
        at: egui::Pos2,
        button: egui::PointerButton,
    ) -> Option<TakeAction> {
        let ev = |pressed| egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(e, cx, vec![egui::Event::PointerMoved(at)]);
        self.frame(e, cx, vec![ev(true)]);
        self.frame(e, cx, vec![ev(false)]).act
    }
}

fn cx<'a>(
    e: &'a WatchEntry,
    open: &'a BTreeSet<String>,
    readings: &'a TakeReadings,
) -> TakesContext<'a> {
    let _ = e;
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
        plans_open: open,
        plans_running: &[],
        now_unix: timegrapher_core::full_wind::unix_of_utc("2026-12-11T09:00:00Z").unwrap(),
        list_n: 6,
    }
}

fn started(utc: &str) -> String {
    timegrapher_core::library::date_time_text(utc).unwrap()
}

/// The Position column is in the names Position Names picks, as the strip
/// is (#3462).
#[test]
fn the_position_column_is_in_the_names_picked() {
    let l = lib("names");
    let e = l.lib.find("W").unwrap();
    let readings = TakeReadings::default();
    let none = BTreeSet::new();
    let t = Table::new();
    let cx = cx(e, &none, &readings);
    assert!(t.frame(e, &cx, Vec::new()).has("DU"));
    crate::app::position::set_names(&t.ctx, Names::HourUp);
    let shown = t.frame(e, &cx, Vec::new());
    assert!(shown.has("CH") && !shown.has("DU"), "{:?}", shown.texts);
}

/// Closed, the run is one row: ⏵ and when it started, its tags, the
/// plan's name whole in Position, dim dashes for its figures and its
/// takes' size; its takes are hidden, the take of no plan shown as ever.
/// A click opens it; open, its takes go under it in step order, each
/// tagged with its step.
#[test]
fn a_runs_takes_sit_under_one_row_that_a_click_shows() {
    let l = lib("rows");
    let e = l.lib.find("W").unwrap();
    let readings = TakeReadings::default();
    let none = BTreeSet::new();
    let t = Table::new();
    let shown = t.frame(e, &cx(e, &none, &readings), Vec::new());
    let row = format!("⏵ {}", started("2026-12-11T08:00:00Z"));
    assert!(shown.has(&row), "{:?}", shown.texts);
    assert!(shown.has("2 of 3 steps done"));
    assert!(shown.has("Morning Check"));
    assert!(shown.has(&size_text(
        e.takes
            .iter()
            .filter(|t| t.name != "c")
            .map(|t| t.bytes)
            .sum()
    )));
    assert!(shown.has(&started("2026-12-10T08:00:00Z")), "c on its own");
    assert!(!shown.has(&started("2026-12-11T08:30:00Z")), "b hidden");
    assert!(!shown.has("Step 1"));
    let act = t.click(
        e,
        &cx(e, &none, &readings),
        shown.at("Morning Check"),
        egui::PointerButton::Primary,
    );
    assert_eq!(
        act,
        Some(TakeAction::ShowPlan {
            run: RUN.into(),
            open: true,
            drop_pick: false
        })
    );
    let open: BTreeSet<String> = [RUN.to_string()].into();
    let shown = t.frame(e, &cx(e, &open, &readings), Vec::new());
    assert!(shown.has(&format!("⏷ {}", started("2026-12-11T08:00:00Z"))));
    let y = |text: &str| shown.at(text).y;
    let (a, b) = (
        started("2026-12-11T08:00:00Z"),
        started("2026-12-11T08:30:00Z"),
    );
    assert!(shown.has(&a) && shown.has(&b), "{:?}", shown.texts);
    assert!(
        y("Morning Check") < y(&a) && y(&a) < y(&b),
        "step order under the row"
    );
    assert!(shown.has("Step 1") && shown.has("Step 2"));
    // Indented: the takes' dates start further in than the run's.
    assert!(shown.at(&a).x > shown.at(&started("2026-12-10T08:00:00Z")).x);
}

/// Closing a run holding the picked take drops the pick; a run holding
/// the take on the Bench, or the one recording, stays open and a click
/// does nothing; a right-click and a double click each do one thing at
/// most (Hugh 166).
#[test]
fn closing_drops_the_pick_and_the_take_on_show_keeps_its_run_open() {
    let l = lib("close");
    let e = l.lib.find("W").unwrap();
    let readings = TakeReadings::default();
    let open: BTreeSet<String> = [RUN.to_string()].into();
    let none = BTreeSet::new();
    let a = e.take_dir(e.takes.iter().find(|t| t.name == "a").unwrap());
    let t = Table::new();
    // Picked: shown open even though not opened, and a click closes it
    // dropping the pick.
    let mut picked = cx(e, &none, &readings);
    picked.picked = Some(&a);
    let shown = t.frame(e, &picked, Vec::new());
    assert!(shown.has("Step 1"), "a picked take's run shows it");
    let act = t.click(
        e,
        &picked,
        shown.at("Morning Check"),
        egui::PointerButton::Primary,
    );
    assert_eq!(
        act,
        Some(TakeAction::ShowPlan {
            run: RUN.into(),
            open: false,
            drop_pick: true
        })
    );
    // Open with nothing picked: closing keeps no pick to drop. (A new
    // window each time: two clicks in one would make a double click.)
    let t = Table::new();
    let plain = cx(e, &open, &readings);
    let shown = t.frame(e, &plain, Vec::new());
    let act = t.click(
        e,
        &plain,
        shown.at("Morning Check"),
        egui::PointerButton::Primary,
    );
    assert_eq!(
        act,
        Some(TakeAction::ShowPlan {
            run: RUN.into(),
            open: false,
            drop_pick: false
        })
    );
    // On show, held or recording: open, and a click does nothing.
    for which in 0..3 {
        let t = Table::new();
        let mut kept = cx(e, &none, &readings);
        match which {
            0 => kept.on_show = Some(&a),
            1 => kept.held = Some(&a),
            _ => kept.writing = Some(&a),
        }
        let shown = t.frame(e, &kept, Vec::new());
        let tag = ["Step 1 · On Show", "Step 1 · On Show", "Step 1 · Recording"][which];
        assert!(shown.has(tag), "{which}: open, {:?}", shown.texts);
        let at = shown.at("Morning Check");
        assert_eq!(
            t.click(e, &kept, at, egui::PointerButton::Primary),
            None,
            "{which}"
        );
    }
    // A right-click on the run's row: nothing.
    let t = Table::new();
    let closed = cx(e, &none, &readings);
    let shown = t.frame(e, &closed, Vec::new());
    let at = shown.at("Morning Check");
    assert_eq!(
        t.click(e, &closed, at, egui::PointerButton::Secondary),
        None
    );
    // A double click: the first click opens, the second does nothing.
    let t = Table::new();
    t.frame(e, &closed, Vec::new());
    let first = t.click(e, &closed, at, egui::PointerButton::Primary);
    assert!(matches!(
        first,
        Some(TakeAction::ShowPlan { open: true, .. })
    ));
    assert_eq!(t.click(e, &closed, at, egui::PointerButton::Primary), None);
}

/// Running on a bench, the run's row says so.
#[test]
fn a_run_a_bench_runs_says_running() {
    let l = lib("running");
    let e = l.lib.find("W").unwrap();
    let readings = TakeReadings::default();
    let none = BTreeSet::new();
    let running = [RUN.to_string()];
    let mut c = cx(e, &none, &readings);
    c.plans_running = &running;
    let shown = Table::new().frame(e, &c, Vec::new());
    assert!(
        shown.has("Running · 2 of 3 steps done"),
        "{:?}",
        shown.texts
    );
    // Between steps, nothing recording or on show while the stand turns:
    // still open, its takes shown, and a click does nothing (Walter 202).
    let g = plans::groups(e).next().unwrap();
    assert!(plans::kept_open(e, &g, &c));
    assert!(shown.has(&format!("⏷ {}", started("2026-12-11T08:00:00Z"))));
    assert!(
        shown.has("Step 1") && shown.has("Step 2"),
        "{:?}",
        shown.texts
    );
    let t = Table::new();
    let row = t.frame(e, &c, Vec::new()).at("Running · 2 of 3 steps done");
    assert_eq!(t.click(e, &c, row, egui::PointerButton::Primary), None);
}

/// While a step records, the run's Size is a dim "—", as that take's own
/// row; once it stops, the total of its takes (Hugh 166 on #3113).
#[test]
fn a_runs_size_is_a_dash_while_a_step_records() {
    let l = lib("size");
    let e = l.lib.find("W").unwrap();
    let readings = TakeReadings::default();
    let none = BTreeSet::new();
    let a = e.take_dir(e.takes.iter().find(|t| t.name == "a").unwrap());
    let g = plans::groups(e).next().unwrap();
    let total = size_text(
        e.takes
            .iter()
            .filter(|t| t.name != "c")
            .map(|t| t.bytes)
            .sum(),
    );
    let stopped = cx(e, &none, &readings);
    assert_eq!(plans::plan_cells(e, &g, &stopped)[6], total);
    assert!(Table::new().frame(e, &stopped, Vec::new()).has(&total));
    let mut recording = cx(e, &none, &readings);
    recording.writing = Some(&a);
    assert_eq!(plans::plan_cells(e, &g, &recording)[6], "—");
    assert!(!Table::new().frame(e, &recording, Vec::new()).has(&total));
}

/// A long plan name beside long tags, in the Takes table of a 1000-point
/// window with the watch list showing (655 points): the name wraps only
/// between words, never inside one, and the date stays whole; the tags
/// give way (Walter 202 on #3113).
#[test]
fn a_long_name_wraps_between_words_when_the_tags_are_long() {
    const NAME: &str = "Service Check After Regulation and Cleaning";
    let l = lib_named("long", NAME);
    let e = l.lib.find("W").unwrap();
    let readings = TakeReadings::default();
    let none = BTreeSet::new();
    let running = [RUN.to_string()];
    let mut c = cx(e, &none, &readings);
    c.plans_running = &running;
    let mut t = Table::new();
    t.width = 655.0;
    let out = t.ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(t.width, 700.0),
            )),
            ..Default::default()
        },
        |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                takes_table(ui, e, &c, None);
            });
        },
    );
    let name = (out.shapes.iter())
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == NAME => Some(t.galley.clone()),
            _ => None,
        })
        .expect("the name drawn");
    let lines: Vec<String> = (name.rows.iter())
        .map(|r| r.glyphs.iter().map(|g| g.chr).collect::<String>())
        .map(|l| l.trim().to_string())
        .collect();
    assert!(lines.len() > 1, "wrapped: {lines:?}");
    for line in &lines {
        for word in line.split_whitespace() {
            assert!(NAME.split(' ').any(|w| w == word), "{word} cut: {lines:?}");
        }
    }
    let shown = t.frame(e, &c, Vec::new());
    assert!(
        shown.has(&format!("⏷ {}", started("2026-12-11T08:00:00Z")))
            || shown.has(&format!("⏵ {}", started("2026-12-11T08:00:00Z"))),
        "date whole: {:?}",
        shown.texts
    );
}

/// The Watches "?" names Test Plan and how a plan's takes are listed
/// (Hugh 166).
#[test]
fn the_help_names_test_plan_and_its_grouped_takes() {
    let help = HELP.join("\n");
    assert!(help.contains(
        "- Pick a watch, then Listen, Positions Test, Dynamic Poise Test, Power Reserve Test or \
         Complication Test: each is a new take on the microphone, saved into the watch when it \
         stops.\n- Test Plan runs a saved plan's steps one after another on a stand, each step \
         its own take."
    ));
    assert!(help.contains(
        "- A test plan's takes are grouped under one row: when it started, the plan's name and \
         how many steps are done. Click the row to show or hide them."
    ));
}
