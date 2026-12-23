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
    lib_of(tag, name, Step::positions_test(Wind::FullWind))
}

/// [`lib_named`] with each of the plan's three steps `step`.
fn lib_of(tag: &str, name: &str, step: Step) -> Lib {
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
        steps: vec![step; 3],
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
    /// Why nothing can be opened, if the Bench is busy.
    busy: Option<String>,
}

impl Table {
    fn new() -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        Table {
            ctx,
            width: 1000.0,
            busy: None,
        }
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
                act = takes_table(ui, e, cx, self.busy.as_deref());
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
        writing: &[],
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
/// A click picks it and shows its takes (#3437); shown, they go under it
/// in step order, each tagged with its step.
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
            pick: Some(run_file(e))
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

/// The file the run's row is picked by.
fn run_file(e: &WatchEntry) -> PathBuf {
    store::run_path(&e.dir, RUN).unwrap()
}

/// What a click on the run's row gives when it picks it.
fn picks(e: &WatchEntry) -> Option<TakeAction> {
    Some(TakeAction::ShowPlan {
        run: RUN.into(),
        pick: Some(run_file(e)),
    })
}

/// A click on the run's row picks it, even open, a take under it picked
/// before let go; a click on it picked hides its takes and drops the
/// pick. A run holding the take on the Bench, or the one recording, stays
/// open, and a click picks it; picked, a click does nothing. A
/// right-click does nothing (Hugh 166, Hugh 213 on #3437).
#[test]
fn a_click_picks_the_run_and_a_second_hides_its_takes() {
    let l = lib("close");
    let e = l.lib.find("W").unwrap();
    let readings = TakeReadings::default();
    let open: BTreeSet<String> = [RUN.to_string()].into();
    let none = BTreeSet::new();
    let a = e.take_dir(e.takes.iter().find(|t| t.name == "a").unwrap());
    let file = run_file(e);
    // (A new window for each click: two in one would make a double click.)
    let click = |c: &TakesContext| {
        let t = Table::new();
        let at = t.frame(e, c, Vec::new()).at("Morning Check");
        t.click(e, c, at, egui::PointerButton::Primary)
    };
    // A take under it picked from outside the list: shown open, and a
    // click picks the run in its place.
    let mut picked = cx(e, &none, &readings);
    picked.picked = Some(&a);
    let shown = Table::new().frame(e, &picked, Vec::new());
    assert!(shown.has("Step 1"), "a picked take's run shows it");
    assert_eq!(click(&picked), picks(e));
    // Open with nothing picked: picked, and still open.
    let mut plain = cx(e, &open, &readings);
    assert_eq!(click(&plain), picks(e));
    // Picked: hidden, the pick dropped.
    plain.picked = Some(&file);
    assert_eq!(
        click(&plain),
        Some(TakeAction::ShowPlan {
            run: RUN.into(),
            pick: None
        })
    );
    // On show, held or recording: open, a click picks it and never hides.
    for which in 0..3 {
        let now = [Recording::on_show(&a)];
        let mut kept = cx(e, &none, &readings);
        match which {
            0 => kept.on_show = Some(&a),
            1 => kept.held = Some(&a),
            _ => kept.writing = &now,
        }
        let shown = Table::new().frame(e, &kept, Vec::new());
        let tag = ["Step 1 · On Show", "Step 1 · On Show", "Step 1 · Recording"][which];
        assert!(shown.has(tag), "{which}: open, {:?}", shown.texts);
        assert_eq!(click(&kept), picks(e), "{which}");
        kept.picked = Some(&file);
        assert_eq!(click(&kept), None, "{which}");
    }
    // A right-click on the run's row: nothing.
    let t = Table::new();
    let closed = cx(e, &none, &readings);
    let at = t.frame(e, &closed, Vec::new()).at("Morning Check");
    assert_eq!(
        t.click(e, &closed, at, egui::PointerButton::Secondary),
        None
    );
}

/// Two Cycles, each with a take: the run opens.
fn two_cycles(tag: &str) -> Lib {
    let cycle = Step::cycle(
        timegrapher_core::plan::RunDownPositions::CycleSix,
        timegrapher_core::plan::Until::Stops,
    );
    lib_of(tag, "Morning Check", cycle)
}

/// Why the Takes title row's Open is greyed, and what a double click on
/// the run's row does: on a run that can be opened, both open it, its row
/// picked; else each reason in its order, and the double click is the
/// first click alone (Hugh 213 on #3437).
#[test]
fn a_picked_run_opens_or_says_why_not() {
    const BUSY: &str = "Stop the take on the Bench first.";
    let readings = TakeReadings::default();
    let none = BTreeSet::new();
    let running = [RUN.to_string()];
    let cycles = two_cycles("opens");
    let tests = lib("tests-only");
    let check = |l: &Lib, runs: bool, busy: Option<&str>, why: Option<&str>| {
        let e = l.lib.find("W").unwrap();
        let file = run_file(e);
        let mut c = cx(e, &none, &readings);
        if runs {
            c.plans_running = &running;
        }
        assert!(plans::picked_run(e, &c).is_none());
        // The first click of two picks it; the second opens it, or not.
        let mut t = Table::new();
        t.busy = busy.map(str::to_string);
        let at = t.frame(e, &c, Vec::new()).at("Morning Check");
        assert_eq!(t.click(e, &c, at, egui::PointerButton::Primary), picks(e));
        c.picked = Some(&file);
        let g = plans::picked_run(e, &c).expect("the run picked");
        assert!(picked_take(e, &c).is_none(), "one pick at a time");
        assert_eq!(plans::run_why(e, &g, &c, busy), why);
        let opens = why.is_none().then(|| TakeAction::OpenRun {
            run: RUN.into(),
            pick: Some(file.clone()),
        });
        assert_eq!(t.click(e, &c, at, egui::PointerButton::Primary), opens);
    };
    check(&cycles, false, None, None);
    check(&cycles, false, Some(BUSY), Some(BUSY));
    check(&cycles, true, Some(BUSY), Some(plans::STILL_RUNNING));
    check(&tests, false, Some(BUSY), Some(plans::TOO_FEW_CYCLES));
    check(&tests, true, None, Some(plans::STILL_RUNNING));
}

/// The title row's Open on a picked run opens the run, its hover saying
/// what it gives; on one of tests alone it is greyed, its hover saying why;
/// "…" stays greyed.
#[test]
fn the_title_rows_open_opens_the_picked_run() {
    title_row(&two_cycles("title"), None);
    title_row(&lib("title-tests"), Some(plans::TOO_FEW_CYCLES));
}

/// The title row over `l`'s takes, their run picked: Open greyed for `why`,
/// or opening it.
fn title_row(l: &Lib, why: Option<&str>) {
    let e = l.lib.find("W").unwrap();
    let (readings, none) = (TakeReadings::default(), BTreeSet::new());
    let file = run_file(e);
    let mut c = cx(e, &none, &readings);
    c.picked = Some(&file);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let frame = |events: Vec<egui::Event>| {
        let mut act = None;
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                act = ui.horizontal(|ui| takes_buttons(ui, e, &c, None)).inner;
            });
        });
        let texts: Vec<String> = (out.shapes.iter())
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_string()),
                _ => None,
            })
            .collect();
        let at = |word: &str| {
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == word => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
        };
        (act, at("Open"), at("…"), texts)
    };
    let (_, open, more, _) = frame(Vec::new());
    let press = |at: egui::Pos2| {
        let ev = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![ev(true)]);
        frame(vec![ev(false)]).0
    };
    frame(vec![egui::Event::PointerMoved(open.unwrap())]);
    let mut hover = Vec::new();
    for _ in 0..4 {
        hover = frame(Vec::new()).3;
    }
    let says = why.unwrap_or(timegrapher_core::plan::run_down::OPEN_RUN_DOWN_HINT);
    assert!(hover.iter().any(|t| t == says), "{hover:?}");
    assert_eq!(press(more.unwrap()), None);
    assert!(!egui::Popup::is_any_open(&ctx), "no menu on a run");
    let opens = why.is_none().then(|| TakeAction::OpenRun {
        run: RUN.into(),
        pick: Some(file.clone()),
    });
    assert_eq!(press(open.unwrap()), opens);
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
    // still open, its takes shown (Walter 202), and a click picks it and
    // never hides them (Hugh 213 on #3437).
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
    assert_eq!(t.click(e, &c, row, egui::PointerButton::Primary), picks(e));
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
    let now = [Recording::on_show(&a)];
    let mut recording = cx(e, &none, &readings);
    recording.writing = &now;
    assert_eq!(plans::plan_cells(e, &g, &recording)[6], "—");
    assert!(!Table::new().frame(e, &recording, Vec::new()).has(&total));
    // Two stations recording, another watch's take first (#3479).
    let other = Recording::on_show(std::path::Path::new("/nowhere/takes/x"));
    let both = [other, Recording::on_show(&a)];
    recording.writing = &both;
    assert_eq!(plans::plan_cells(e, &g, &recording)[6], "—");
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
        "- A test plan's takes sit under one row with its start time, name and steps done: click \
         it to show or hide them. With that row picked, Open reads an ended plan's Cycle takes as \
         one run-down."
    ));
}
