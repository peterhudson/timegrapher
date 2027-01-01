//! Several takes picked in the Watches view as files are, for one watch
//! report (#1866), through the app's own window.

use super::*;
use crate::app::plus_menu_tests::a_take;
use crate::app::tests::painted_text;
use crate::app::typed_fields_tests::Window;
use timegrapher_core::plan::{store, Plan, Run, Step, Wind};

const PLAN: &str = "Morning Check";
const RUN: &str = "0123456789abcdef";
const PICK_A_TAKE: &str = "Pick a take to see its note.";

/// The Watches view on a watch with, newest first, takes 5 and 4, a plan's
/// run of 3 and 2, and take 1; and another watch, "Other", with one take.
struct Takes {
    w: Window,
    base: PathBuf,
    takes: PathBuf,
    ids: [String; 2],
}

impl Drop for Takes {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn row(day: u32) -> String {
    format!("2026-12-{day:02} 09:00")
}

fn folder(day: u32) -> String {
    format!("2026-12-{day:02} 09.00 Dial Up")
}

impl Takes {
    fn new(tag: &str) -> Self {
        let base = std::env::temp_dir().join(format!("otg-picked-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Watches");
        let mut lib = library::Library::create(&root).unwrap();
        let other = lib.add(&library::Watch::new("Other")).unwrap();
        a_take(&other.join(library::TAKES).join(folder(9)));
        let dir = lib.add(&library::Watch::new("Pepsi")).unwrap();
        let ids = ["Pepsi", "Other"].map(|n| lib.find(n).unwrap().watch.id.clone());
        let takes = dir.join(library::TAKES);
        for day in 1..=5 {
            a_take(&takes.join(folder(day)));
        }
        let plan = Plan {
            name: PLAN.into(),
            steps: vec![Step::positions_test(Wind::FullWind); 2],
        };
        let at = |day: u32| format!("2026-12-{day:02}T09:00:00Z");
        let mut run = Run::new(RUN.into(), "w", &plan, &at(2), None).unwrap();
        for (i, day) in [(0, 2), (1, 3)] {
            run.begin(i, &at(day), &[]).unwrap();
            run.end(i, &at(day), Some(&folder(day))).unwrap();
            let file = takes
                .join(folder(day))
                .join(timegrapher_core::take::MANIFEST);
            let step = format!("plan_run = {{ run = \"{RUN}\", step = {} }}\n", i + 1);
            let session = std::fs::read_to_string(&file).unwrap();
            std::fs::write(&file, step + &session).unwrap();
        }
        store::create_run(&dir, &run).unwrap();
        drop(lib);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root));
        app.reports = report_cards::Reports::at(Some(base.join("reports.json")));
        app.watches_view.view = View::Watches;
        app.pick_watch(&ids[0]);
        let mut w = Window::new(app);
        w.wide = 1900.0;
        w.settle();
        Takes {
            w,
            base,
            takes,
            ids,
        }
    }

    /// A click on `words` with `held` down, long after the one before.
    fn click(&mut self, words: &str, held: egui::Modifiers) {
        for _ in 0..30 {
            self.w.frame(vec![]);
        }
        self.w.held = held;
        self.w.click_words(words);
        self.w.held = egui::Modifiers::NONE;
    }

    fn right_click(&mut self, words: &str) {
        let out = self.w.frame(vec![]);
        let at = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        });
        let at = at.unwrap_or_else(|| panic!("{words:?} isn't drawn"));
        self.w.frame(vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.w.frame(vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        self.w.settle();
    }

    /// The days of the takes picked, newest first, each once.
    fn days(&self) -> Vec<u32> {
        let e = self.w.app.open_group().unwrap();
        let rows = self.w.app.rows_picked(&e);
        let of = timegrapher_core::plan::takes::covered(&e, &rows).into_iter();
        let day = |i: usize| e.takes[i].name[8..10].parse().unwrap();
        of.map(day).collect()
    }

    fn lines(&mut self) -> Vec<String> {
        let out = self.w.frame(vec![]);
        painted_text(&out).lines().map(String::from).collect()
    }

    fn draws(&mut self, words: &str) -> bool {
        self.lines().iter().any(|l| l == words)
    }

    /// The menu's first words on a report, and the menu shut.
    fn report_item(&mut self) -> Option<String> {
        let lines = self.lines();
        self.w.key(egui::Key::Escape, egui::Modifiers::NONE);
        lines
            .into_iter()
            .find(|l| l.starts_with("Save Watch Report"))
    }
}

/// Ctrl-click adds a take to those picked or takes it out, Shift-click picks
/// every row from the last one clicked, both ways, and a click alone goes
/// back to one.
#[test]
fn takes_are_picked_as_files_are() {
    let mut t = Takes::new("keys");
    let (none, more) = (egui::Modifiers::NONE, egui::Modifiers::COMMAND);
    t.click(&row(5), none);
    assert_eq!(t.days(), [5]);
    t.click(&row(1), more);
    assert_eq!(t.days(), [5, 1]);
    t.click(&row(4), more);
    assert_eq!(t.days(), [5, 4, 1]);
    t.click(&row(5), more);
    assert_eq!(t.days(), [4, 1]);
    // From 4, the last clicked of those still picked, down over the plan's
    // row; and then, from 4 again, up.
    t.click(&row(1), egui::Modifiers::SHIFT);
    assert_eq!(t.days(), [4, 3, 2, 1]);
    t.click(&row(5), egui::Modifiers::SHIFT);
    assert_eq!(t.days(), [5, 4]);
    t.click(&row(1), none);
    assert_eq!(t.days(), [1]);
    t.click(&row(1), more);
    assert_eq!(t.days(), [0; 0]);
}

/// A plan's row is all its takes, and one of them picked with it is counted
/// once. The menu is then the one item, with that many takes, and with
/// several rows picked Open is greyed and no take's note is shown.
#[test]
fn a_plans_row_is_its_takes_each_once() {
    let mut t = Takes::new("plan");
    let more = egui::Modifiers::COMMAND;
    t.click(PLAN, egui::Modifiers::NONE);
    assert_eq!(t.days(), [3, 2]);
    t.click(&row(3), more);
    assert_eq!(t.days(), [3, 2]);
    t.click(&row(5), more);
    assert_eq!(t.days(), [5, 3, 2]);
    assert!(t.draws(PICK_A_TAKE));
    // A click goes back to that row, as on a take's.
    t.click(PLAN, egui::Modifiers::NONE);
    assert_eq!(t.days(), [3, 2]);
    t.click(&row(5), more);
    t.right_click(PLAN);
    assert_eq!(t.days(), [5, 3, 2]);
    assert!(!t.draws("Delete…"), "a menu of one item");
    let item = t.report_item();
    assert_eq!(item.as_deref(), Some("Save Watch Report of 3 Takes"));
}

/// A right-click on a row picked keeps the picks; on any other it picks that
/// row alone, whose menu is a take's.
#[test]
fn a_right_click_off_the_picks_picks_that_row_alone() {
    let mut t = Takes::new("right");
    t.click(&row(5), egui::Modifiers::NONE);
    t.click(&row(4), egui::Modifiers::COMMAND);
    t.right_click(&row(5));
    assert_eq!(t.days(), [5, 4]);
    let item = t.report_item();
    assert_eq!(item.as_deref(), Some("Save Watch Report of 2 Takes"));
    t.right_click(&row(1));
    assert_eq!(t.days(), [1]);
    assert!(t.draws("Delete…"));
    assert_eq!(t.report_item().as_deref(), Some("Save Watch Report"));
    // A plan's row off the picks: its takes alone.
    t.right_click(PLAN);
    assert_eq!(t.days(), [3, 2]);
    let item = t.report_item();
    assert_eq!(item.as_deref(), Some("Save Watch Report of 2 Takes"));
}

/// Another watch clears the picks, and coming back doesn't bring them.
#[test]
fn another_watch_clears_the_picks() {
    let mut t = Takes::new("other");
    t.click(&row(5), egui::Modifiers::NONE);
    t.click(&row(4), egui::Modifiers::COMMAND);
    for id in [1, 0] {
        let id = t.ids[id].clone();
        t.w.app.pick_watch(&id);
        t.w.settle();
        assert_eq!(t.days(), [0; 0]);
    }
}

/// A right-click on a watch in the list gives the report of all its takes,
/// another watch's too, and picks nothing.
#[test]
fn a_watchs_menu_is_of_all_its_takes() {
    let mut t = Takes::new("watch");
    t.right_click("Pepsi");
    let item = t.report_item();
    assert_eq!(item.as_deref(), Some("Save Watch Report of 5 Takes"));
    t.right_click("Other");
    assert_eq!(t.report_item().as_deref(), Some("Save Watch Report"));
    let shown = t.w.app.open_group().unwrap().watch.id;
    assert_eq!(shown, t.ids[0]);
}

/// The report saved is core's of the takes picked, with those left out
/// counted, and while it is made none of its takes can be moved or deleted.
#[test]
fn the_takes_picked_are_saved_as_one_report() {
    let mut t = Takes::new("saved");
    let to = t.base.join("report.pdf");
    let of = crate::watches::ReportOf {
        takes: [5, 1].map(|d| t.takes.join(folder(d))).to_vec(),
        left_out: 1,
    };
    let app = &mut t.w.app;
    let report = app.reports.kept.as_ref().unwrap().reports[0].clone();
    app.start_watch_report(of.clone(), to.clone(), report.clone());
    for take in &of.takes {
        assert!(app.report_reading_under(take), "{take:?}");
    }
    let began = Instant::now();
    while !app.watches_view.reports.is_empty() {
        assert!(began.elapsed().as_secs() < 300, "never made");
        std::thread::sleep(Duration::from_millis(10));
        app.make_watch_reports();
    }
    let filed = app.watch_filed(&of.takes[0]).unwrap();
    let kept = app.reports.kept.as_ref().unwrap();
    let about = timegrapher_core::watch_report::About {
        watch: Some(&filed.watch),
        photos: &[],
        take_photos: &[],
        report: &report,
        shop: &kept.shop,
        logo: app.reports.logo_path(),
        paper: app.reports.region,
        names: app.position_names,
        read: &crate::photos::for_report,
    };
    let core = |left| timegrapher_core::watch_report::report(&of.takes, left, &about).unwrap();
    let pdf = std::fs::read(&to).unwrap();
    assert!(pdf == core(1).pdf, "not the takes picked");
    assert!(pdf != core(0).pdf, "the one left out isn't counted");
}
