//! The menus that list every watch, in a window too low for them all
//! (#4265): Move To, Keep in a Watch, a test's Keep in a Watch… and "+" ›
//! Open a Take.

use super::tests::{painted_text, themed};
use super::*;
use crate::watches::{TakeAction, TakesContext};

const WATCHES: usize = 60;
const LOW: Vec2 = Vec2::new(1280.0, 760.0);

fn name(i: usize) -> String {
    format!("Watch {i:02}")
}

/// `n` watches, as a menu is given them.
fn listed(n: usize) -> Vec<(String, String)> {
    (1..=n).map(|i| (format!("id {i}"), name(i))).collect()
}

/// A window `size` big with one thing drawn in it.
struct Window {
    ctx: egui::Context,
    time: f64,
    size: Vec2,
}

impl Window {
    fn new(size: Vec2) -> Self {
        let ctx = themed();
        Self {
            ctx,
            time: 0.0,
            size,
        }
    }

    /// Some frames, the first with `events`; what the last painted.
    fn pass(
        &mut self,
        draw: &mut dyn FnMut(&mut egui::Ui),
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut events = Some(events);
        let mut out = None;
        for _ in 0..8 {
            self.time += 0.1;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
                time: Some(self.time),
                events: events.take().unwrap_or_default(),
                ..Default::default()
            };
            out = Some(self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| draw(ui));
            }));
        }
        out.unwrap()
    }

    fn click(&mut self, draw: &mut dyn FnMut(&mut egui::Ui), at: egui::Pos2) -> egui::FullOutput {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        self.pass(draw, vec![egui::Event::PointerMoved(at)]);
        self.pass(draw, vec![button(true), button(false)])
    }

    /// The wheel turned far down, the pointer at `at`.
    fn wheel(&mut self, draw: &mut dyn FnMut(&mut egui::Ui), at: egui::Pos2) -> egui::FullOutput {
        self.pass(draw, vec![egui::Event::PointerMoved(at)]);
        let down = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -10_000.0),
            modifiers: Default::default(),
        };
        self.pass(draw, vec![down]);
        self.pass(draw, vec![])
    }

    /// Where `words` show whole: in the window, and not cut by the menu's
    /// edge.
    fn shown(&self, out: &egui::FullOutput, words: &str) -> Option<egui::Pos2> {
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, self.size);
        (out.shapes.iter()).rev().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                let at = t.galley.rect.translate(t.pos.to_vec2());
                let seen = c.clip_rect.intersect(window).expand(1.0);
                seen.contains_rect(at).then_some(at.center())
            }
            _ => None,
        })
    }

    /// Everywhere `words` are drawn, cut or not.
    fn drawn(out: &egui::FullOutput, words: &str) -> Vec<egui::Rect> {
        (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == words => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .collect()
    }

    /// The menu `opener` opens lists its watches from the first, not
    /// `last` (its last item); the wheel brings the last watch and `last`
    /// into view. Leaves it open there, and returns where `last` is.
    fn reaches(
        &mut self,
        draw: &mut dyn FnMut(&mut egui::Ui),
        opener: egui::Pos2,
        last: &str,
    ) -> egui::Pos2 {
        let out = self.click(draw, opener);
        let text = painted_text(&out);
        let first = (self.shown(&out, &name(1))).unwrap_or_else(|| panic!("first: {text}"));
        assert!(self.shown(&out, last).is_none(), "{last} fits: {text}");
        let out = self.wheel(draw, first);
        let text = painted_text(&out);
        assert!(self.shown(&out, &name(WATCHES)).is_some(), "{text}");
        assert!(self.shown(&out, &name(1)).is_none(), "{text}");
        (self.shown(&out, last)).unwrap_or_else(|| panic!("{last}: {text}"))
    }
}

/// Move To, over `others`, in a take's menu.
fn move_to(ui: &mut egui::Ui, others: &[(String, String)]) -> Option<TakeAction> {
    let cx = TakesContext {
        others,
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        on_show: None,
        held: None,
        writing: &[],
        readings: &Default::default(),
        plans_open: &watches::NO_PLANS_OPEN,
        plans_running: &[],
        now_unix: 0.0,
    };
    watches::move_menu(ui, Path::new("/nowhere/a take"), &cx, None)
}

/// Move To scrolls to every watch and Unsorted Takes, picks there, and
/// starts from its first watch when it opens again.
#[test]
fn move_to_reaches_every_watch_in_a_low_window() {
    let others = listed(WATCHES);
    let mut act = None;
    let mut draw = |ui: &mut egui::Ui| act = move_to(ui, &others).or(act.take());
    let mut w = Window::new(LOW);
    let out = w.pass(&mut draw, vec![]);
    let button = w.shown(&out, "Move To").unwrap();
    for _ in 0..2 {
        let last = w.reaches(&mut draw, button, "Unsorted Takes");
        w.click(&mut draw, last);
    }
    let to = PathBuf::from("/nowhere/a take");
    assert_eq!(act, Some(TakeAction::MoveTo(to, String::new())));
}

/// A menu whose watches fit the window shows them all, though it first
/// opened with fewer: egui keeps a menu to the height it first had.
#[test]
fn a_menu_opened_before_a_watch_was_added_grows() {
    let mut w = Window::new(Vec2::new(1280.0, 1000.0));
    for n in [2, 3, 20, 30] {
        let others = listed(n);
        let mut draw = |ui: &mut egui::Ui| {
            move_to(ui, &others);
        };
        let out = w.pass(&mut draw, vec![]);
        let button = w.shown(&out, "Move To").unwrap();
        let out = w.click(&mut draw, button);
        for words in [&name(1), &name(n), "Unsorted Takes"] {
            assert!(
                w.shown(&out, words).is_some(),
                "{n}: {words} in {}",
                painted_text(&out)
            );
        }
        w.click(&mut draw, egui::pos2(1200.0, 900.0));
    }
}

/// A long name stays on its one line, as a short one does.
#[test]
fn a_long_name_stays_on_one_line() {
    let long = "A watch with a long name, ".repeat(4);
    let mut others = listed(1);
    others.push(("long".into(), long.clone()));
    let mut draw = |ui: &mut egui::Ui| {
        move_to(ui, &others);
    };
    let mut w = Window::new(LOW);
    let out = w.pass(&mut draw, vec![]);
    let button = w.shown(&out, "Move To").unwrap();
    let out = w.click(&mut draw, button);
    let [short, long] = [&name(1), &long].map(|n| Window::drawn(&out, n)[0].height());
    assert_eq!(long, short);
}

/// A menu with more below shows its bar at rest, the pointer elsewhere, as
/// wide as egui's solid one; a menu that fits has none.
#[test]
fn a_menu_with_more_below_shows_its_bar_at_rest() {
    let bar = egui::style::ScrollStyle::solid().bar_width;
    for (n, bars) in [(3, false), (WATCHES, true)] {
        let others = listed(n);
        let mut draw = |ui: &mut egui::Ui| {
            move_to(ui, &others);
        };
        let mut w = Window::new(LOW);
        let out = w.pass(&mut draw, vec![]);
        let button = w.shown(&out, "Move To").unwrap();
        let out = w.click(&mut draw, button);
        let handles = (out.shapes.iter()).filter(|c| match &c.shape {
            egui::Shape::Rect(r) => {
                r.fill.a() > 0 && (r.rect.width() - bar).abs() < 0.1 && r.rect.height() > 50.0
            }
            _ => false,
        });
        assert_eq!(handles.count() > 0, bars, "{n} watches");
    }
}

/// Keep This Test?'s Keep in a Watch… scrolls to New Watch….
#[test]
fn a_tests_keep_in_a_watch_reaches_every_watch() {
    let watches = listed(WATCHES);
    let (mut answer, mut new) = (None, false);
    let mut draw =
        |ui: &mut egui::Ui| dialogs::test_keep_buttons(ui, &watches, &mut answer, &mut new);
    let mut w = Window::new(LOW);
    let out = w.pass(&mut draw, vec![]);
    let button = w.shown(&out, "Keep in a Watch…").unwrap();
    let last = w.reaches(&mut draw, button, "New Watch…");
    w.click(&mut draw, last);
    assert!(new);
}

/// An app whose Watches folder, in `base`, holds [`WATCHES`] watches,
/// each with a take.
fn collection(base: &Path) -> TimegrapherApp {
    let _ = std::fs::remove_dir_all(base);
    let root = base.join("Watches");
    let mut lib = library::Library::create(&root).unwrap();
    for i in 1..=WATCHES {
        lib.add(&library::Watch::new(&name(i))).unwrap();
        // The first watch's is the newest: every menu lists it first.
        let day = format!("2026-{:02}-{:02}", 12 - i / 28, 28 - i % 28);
        let takes = lib.find(&name(i)).unwrap().dir.join(library::TAKES);
        super::plus_menu_tests::a_take(&takes.join(format!("{day} 09.00 Dial Up")));
    }
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app
}

/// The Save icon's Keep in a Watch scrolls to every watch, and to Save in
/// a Folder…, its last item.
#[test]
fn keep_in_a_watch_reaches_every_watch() {
    let base = std::env::temp_dir().join(format!("otg-long-keep-{}", std::process::id()));
    let mut app = collection(&base);
    assert!(app.quick_listen_ready(true));
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("unsaved"), app.info("", 48000, 16)).unwrap());
    let mut draw = |ui: &mut egui::Ui| app.save_menu(ui, 32.0);
    let mut w = Window::new(LOW);
    w.pass(&mut draw, vec![]);
    w.reaches(&mut draw, egui::pos2(24.0, 24.0), "Save in a Folder…");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// "+" › Open a Take scrolls to every watch and Unsorted Takes. A watch
/// reached so, whole or cut by the menu's top or bottom edge, opens its
/// takes beside the list, not over it.
#[test]
fn open_a_take_reaches_every_watch() {
    let base = std::env::temp_dir().join(format!("otg-long-open-{}", std::process::id()));
    let app = collection(&base);
    let mut draw = |ui: &mut egui::Ui| {
        app.take_menu(ui);
    };
    let mut w = Window::new(LOW);
    let out = w.pass(&mut draw, vec![]);
    let button = w.shown(&out, tabs::OPEN_A_TAKE).unwrap();
    w.reaches(&mut draw, button, tabs::UNSORTED_TAKES);
    let up = |by| egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: Vec2::new(0.0, by),
        modifiers: Default::default(),
    };
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, LOW);
    let mut cut = [0, 0];
    // A few points at a time, so rows are cut in many places.
    for _ in 0..20 {
        let out = w.pass(&mut draw, vec![up(5.0)]);
        let rows: Vec<egui::Rect> = (1..=WATCHES)
            .flat_map(|i| Window::drawn(&out, &name(i)))
            .filter(|r| window.intersects(*r))
            .collect();
        let whole = rows
            .iter()
            .filter(|r| window.shrink(16.0).contains_rect(**r));
        let whole = whole.copied().next().unwrap();
        for (edge, y) in [(0, 8.5), (1, LOW.y - 8.5)] {
            let at = egui::pos2(whole.center().x, y);
            // Off the row before, then on this one.
            w.pass(&mut draw, vec![egui::Event::PointerMoved(whole.center())]);
            let out = w.pass(&mut draw, vec![egui::Event::PointerMoved(at)]);
            let Some(all) = Window::drawn(&out, tabs::SHOW_ALL).pop() else {
                continue;
            };
            cut[edge] += 1;
            assert!(
                all.left() > whole.right(),
                "over the list: {all:?} {whole:?}"
            );
        }
    }
    assert!(cut.iter().all(|&n| n > 5), "{cut:?}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}
