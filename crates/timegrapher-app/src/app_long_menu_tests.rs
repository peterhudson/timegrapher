//! The menus that list every watch, in a window too low for them all
//! (#4265): Move To, Keep in a Watch, a test's Keep in a Watch… and "+" ›
//! Open a Take. And the lists that grow after they first opened (#4433).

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
pub(super) struct Window {
    ctx: egui::Context,
    time: f64,
    size: Vec2,
}

impl Window {
    pub(super) fn new(size: Vec2) -> Self {
        let ctx = themed();
        Self {
            ctx,
            time: 0.0,
            size,
        }
    }

    /// Some frames, the first with `events`; what the last painted.
    pub(super) fn pass(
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

    pub(super) fn click(
        &mut self,
        draw: &mut dyn FnMut(&mut egui::Ui),
        at: egui::Pos2,
    ) -> egui::FullOutput {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        self.pass(draw, vec![egui::Event::PointerMoved(at)]);
        self.pass(draw, vec![button(true), button(false)])
    }

    /// `key` pressed and let go.
    fn key(
        &mut self,
        draw: &mut dyn FnMut(&mut egui::Ui),
        key: egui::Key,
        modifiers: egui::Modifiers,
    ) -> egui::FullOutput {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        self.pass(draw, vec![event(true), event(false)])
    }

    /// `key` pressed: the keyboard is then on `words`, in view.
    fn lights(
        &mut self,
        draw: &mut dyn FnMut(&mut egui::Ui),
        key: egui::Key,
        modifiers: egui::Modifiers,
        words: &str,
    ) {
        let out = self.key(draw, key, modifiers);
        let at = self.shown(&out, words);
        let at = at.unwrap_or_else(|| panic!("{words}: {}", painted_text(&out)));
        let item = self.ctx.memory(|m| m.focused()).unwrap();
        let item = self.ctx.read_response(item).unwrap().rect;
        assert!(item.contains(at), "{words}: {item:?}");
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
    pub(super) fn shown(&self, out: &egui::FullOutput, words: &str) -> Option<egui::Pos2> {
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
        also: &[],
        on_show: None,
        held: None,
        writing: &[],
        readings: &Default::default(),
        plans_open: &watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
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

/// The item the keyboard moves to is always in view, by Shift+Tab, Tab and
/// the arrow keys, which never leave the list for the button behind it.
/// The wheel then still turns the list, and Return picks the item.
#[test]
fn a_low_menu_follows_the_keyboard() {
    let others = listed(WATCHES);
    let mut act = None;
    let mut draw = |ui: &mut egui::Ui| act = move_to(ui, &others).or(act.take());
    let mut w = Window::new(LOW);
    let out = w.pass(&mut draw, vec![]);
    let button = w.shown(&out, "Move To").unwrap();
    let out = w.click(&mut draw, button);
    let first = w.shown(&out, &name(1)).unwrap();
    let (tab, shift) = (egui::Key::Tab, egui::Modifiers::SHIFT);
    // The bar is the menu's last stop.
    w.key(&mut draw, tab, shift);
    w.lights(&mut draw, tab, shift, "Unsorted Takes");
    let none = egui::Modifiers::NONE;
    let (up, down) = (egui::Key::ArrowUp, egui::Key::ArrowDown);
    for (back, with, on_again) in [(tab, shift, tab), (up, none, down)] {
        for i in (1..=WATCHES).rev() {
            w.lights(&mut draw, back, with, &name(i));
        }
        for i in 2..=WATCHES {
            w.lights(&mut draw, on_again, none, &name(i));
        }
        w.lights(&mut draw, on_again, none, "Unsorted Takes");
    }
    // The arrow keys stop at both ends.
    w.lights(&mut draw, down, none, "Unsorted Takes");
    for i in (1..=WATCHES).rev() {
        w.lights(&mut draw, up, none, &name(i));
    }
    w.lights(&mut draw, up, none, &name(1));
    w.lights(&mut draw, tab, none, &name(2));
    let out = w.wheel(&mut draw, first);
    let text = painted_text(&out);
    assert!(w.shown(&out, "Unsorted Takes").is_some(), "{text}");
    w.key(&mut draw, egui::Key::Enter, egui::Modifiers::NONE);
    let to = PathBuf::from("/nowhere/a take");
    assert_eq!(act, Some(TakeAction::MoveTo(to, "id 2".into())));
}

/// An arrow key that comes into the list from outside it, here from its
/// bar, can land on a watch out of view: the list scrolls to that too.
#[test]
fn a_low_menu_follows_an_arrow_key_into_it() {
    let others = listed(WATCHES);
    let mut draw = |ui: &mut egui::Ui| {
        move_to(ui, &others);
    };
    let mut w = Window::new(LOW);
    let out = w.pass(&mut draw, vec![]);
    let button = w.shown(&out, "Move To").unwrap();
    let opened = w.click(&mut draw, button);
    w.key(&mut draw, egui::Key::Tab, egui::Modifiers::SHIFT);
    let out = w.key(&mut draw, egui::Key::ArrowDown, egui::Modifiers::NONE);
    let on = w.ctx.memory(|m| m.focused()).unwrap();
    let on = w.ctx.read_response(on).unwrap().rect;
    let watch = (1..=WATCHES)
        .map(name)
        .find(|n| w.shown(&out, n).is_some_and(|at| on.contains(at)));
    let watch = watch.unwrap_or_else(|| panic!("out of view: {on:?}"));
    assert!(w.shown(&opened, &watch).is_none(), "{watch} was in view");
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

/// A name longer than any the menu first opened with is whole in it the
/// next time, as a watch named later is, up to the widest a name runs
/// (#4845).
#[test]
fn a_menu_opened_before_a_longer_name_came_widens() {
    let later = "Omega Speedmaster Professional";
    let very = "A watch with a long name, ".repeat(4);
    for size in [LOW, Vec2::new(800.0, 700.0)] {
        let mut w = Window::new(size);
        let mut widths = Vec::new();
        for (names, whole) in [
            (vec!["Diver"], true),
            (vec!["Diver", later], true),
            (vec!["Diver", &very], false),
        ] {
            let others = names.iter().map(|n| (n.to_string(), n.to_string()));
            let others: Vec<_> = others.collect();
            let mut draw = |ui: &mut egui::Ui| {
                move_to(ui, &others);
            };
            let out = w.pass(&mut draw, vec![]);
            let button = w.shown(&out, "Move To").unwrap();
            let out = w.click(&mut draw, button);
            let last = names.last().unwrap();
            let (rect, cut) = (out.shapes.iter())
                .find_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == *last => {
                        let at = t.galley.rect.translate(t.pos.to_vec2());
                        let seen = c.clip_rect.expand(1.0).contains_rect(at);
                        Some((at, t.galley.elided || !seen))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{last}: {}", painted_text(&out)));
            assert_eq!(cut, !whole, "{size:?} {last}: {rect:?}");
            widths.push(rect.width());
            // The menu round it, now and some frames later.
            let menu = |out: &egui::FullOutput| {
                let shapes = out.shapes.iter().map(|c| &c.shape);
                let round = shapes.filter_map(|s| match s {
                    egui::Shape::Rect(r) if r.rect.contains_rect(rect) => Some(r.rect.width()),
                    _ => None,
                });
                let round = round.filter(|w| *w < size.x - 20.0);
                round.fold(0.0, f32::max)
            };
            let first = menu(&out);
            let later = menu(&w.pass(&mut draw, vec![]));
            assert!(first > rect.width() && later == first, "{first} {later}");
            w.click(&mut draw, size.to_pos2() - Vec2::splat(20.0));
        }
        assert!(widths[0] < 60.0 && widths[2] > 280.0, "{widths:?}");
        assert!(widths[2] <= theme::MENU_NAME_W + 1.0, "{widths:?}");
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

/// On a watch's page Move To's list is beside its take's menu, on the side
/// with room, never under it, from "…" and from a right click, though the
/// list is as tall as the window; and it still picks (#4445).
#[test]
fn a_move_to_as_tall_as_the_window_opens_beside_its_menu() {
    use egui::PointerButton::{Primary, Secondary};
    let base = std::env::temp_dir().join(format!("otg-long-beside-{}", std::process::id()));
    let mut app = collection(&base, &[]);
    let of = |app: &TimegrapherApp, i| {
        let library = app.library.as_ref().unwrap().as_ref().unwrap();
        library.find(&name(i)).unwrap().clone()
    };
    app.watches_view.view = View::Watches;
    app.pick_watch(&of(&app, 1).watch.id);
    let first = of(&app, 1);
    app.bench.keeping.take_picked = Some(first.take_dir(&first.takes[0]));
    let sizes = [(800.0, 1000.0), (1000.0, 700.5), (1600.0, 1000.0)];
    for (size, button) in sizes.iter().flat_map(|s| [(s, Primary), (s, Secondary)]) {
        let mut w = Window::new(Vec2::from(*size));
        let mut frames = |events: Vec<egui::Event>| {
            let mut events = Some(events);
            let mut out = None;
            for _ in 0..8 {
                w.time += 0.1;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, w.size)),
                    time: Some(w.time),
                    events: events.take().unwrap_or_default(),
                    ..Default::default()
                };
                out = Some(w.ctx.run(input, |ctx| {
                    app.panels(ctx);
                    theme::popups_above_dialogs(ctx);
                }));
            }
            out.unwrap()
        };
        let press = |pos, button| {
            [true, false].map(|pressed| egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            })
        };
        let at = |out: &egui::FullOutput, words: &str| {
            let all = Window::drawn(out, words);
            all.last()
                .unwrap_or_else(|| panic!("{size:?} {words}: {}", painted_text(out)))
                .center()
        };
        let out = frames(vec![]);
        let opener = match button {
            Primary => at(&out, "…"),
            _ => at(&out, "2026-12-27 09:00"),
        };
        frames(vec![egui::Event::PointerMoved(opener)]);
        let out = frames(press(opener, button).to_vec());
        let row = at(&out, "Move To");
        let arrow = Window::drawn(&out, "⏵").last().unwrap().right();
        let menu = Window::drawn(&out, "Delete…")[0].left()..=arrow;
        let out = frames(vec![egui::Event::PointerMoved(row)]);
        let listed: Vec<egui::Rect> = (2..=9)
            .map(|i| *Window::drawn(&out, &name(i)).last().unwrap())
            .collect();
        for n in &listed {
            assert!(
                n.right() < *menu.start() || n.left() > *menu.end(),
                "{size:?} {button:?}: {n:?} under {menu:?}"
            );
        }
        // The last picks a watch; the others close the menu.
        let picks = (*size, button) == (sizes[2], Secondary);
        let to = if picks {
            listed[3].center()
        } else {
            egui::pos2(1.0, 1.0)
        };
        frames(vec![egui::Event::PointerMoved(to)]);
        frames(press(to, Primary).to_vec());
    }
    assert_eq!([1, 5].map(|i| of(&app, i).takes.len()), [0, 2]);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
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
/// each with a take but those in `empty`.
fn collection(base: &Path, empty: &[usize]) -> TimegrapherApp {
    let _ = std::fs::remove_dir_all(base);
    let root = base.join("Watches");
    let mut lib = library::Library::create(&root).unwrap();
    for i in 1..=WATCHES {
        lib.add(&library::Watch::new(&name(i))).unwrap();
        if empty.contains(&i) {
            continue;
        }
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
    let mut app = collection(&base, &[]);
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
    let app = collection(&base, &[]);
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

/// In "+" › Open a Take the arrow keys pass over a watch with no takes,
/// which is greyed, and stop at the last that has one.
#[test]
fn the_arrow_keys_pass_over_a_watch_with_no_takes() {
    let base = std::env::temp_dir().join(format!("otg-long-empty-{}", std::process::id()));
    let app = collection(&base, &[30, WATCHES]);
    let mut draw = |ui: &mut egui::Ui| {
        app.take_menu(ui);
    };
    let mut w = Window::new(LOW);
    let out = w.pass(&mut draw, vec![]);
    let button = w.shown(&out, tabs::OPEN_A_TAKE).unwrap();
    w.click(&mut draw, button);
    let (tab, shift) = (egui::Key::Tab, egui::Modifiers::SHIFT);
    let none = egui::Modifiers::NONE;
    let (up, down) = (egui::Key::ArrowUp, egui::Key::ArrowDown);
    // The bar is the menu's last stop.
    w.key(&mut draw, tab, shift);
    let last = WATCHES - 1;
    w.lights(&mut draw, tab, shift, &name(last));
    w.lights(&mut draw, down, none, &name(last));
    for i in (31..last).rev() {
        w.lights(&mut draw, up, none, &name(i));
    }
    w.lights(&mut draw, up, none, &name(29));
    w.lights(&mut draw, down, none, &name(31));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The menu `opener` opens at 800 wide draws a watch of a very long name,
/// `long`, short enough to fit beside the menu it opens from.
fn cuts(draw: &mut dyn FnMut(&mut egui::Ui), opener: Option<&str>, long: &str) {
    let mut w = Window::new(Vec2::new(800.0, 700.0));
    let out = w.pass(draw, vec![]);
    let at = opener.map_or(egui::pos2(24.0, 24.0), |o| w.shown(&out, o).unwrap());
    let out = w.click(draw, at);
    let at = Window::drawn(&out, long);
    assert!(!at.is_empty(), "{opener:?}: {}", painted_text(&out));
    assert!(at.iter().all(|r| r.width() < 325.0), "{opener:?}: {at:?}");
}

/// So do a test's Keep in a Watch…, the Save icon's Keep in a Watch, and
/// "+" › Open a Take, for a watch with a take and one with none, and the
/// Watch lists of Open and Add to a Watch (#4434).
#[test]
fn every_menu_of_watches_cuts_a_very_long_name_short() {
    let long = |of: &str| format!("{of} with a long name, ").repeat(5);
    let base = std::env::temp_dir().join(format!("otg-long-names-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Watches");
    let mut lib = library::Library::create(&root).unwrap();
    let names = ["A watch", "An empty watch"].map(|n| long(n).trim().to_string());
    for n in &names {
        lib.add(&library::Watch::new(n)).unwrap();
    }
    let takes = lib.find(&names[0]).unwrap().dir.join(library::TAKES);
    super::plus_menu_tests::a_take(&takes.join("2026-12-01 09.00 Dial Up"));
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    for n in &names {
        let mut plus = |ui: &mut egui::Ui| {
            app.take_menu(ui);
        };
        cuts(&mut plus, Some(tabs::OPEN_A_TAKE), n);
    }
    assert!(app.quick_listen_ready(true));
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("unsaved"), app.info("", 48000, 16)).unwrap());
    cuts(&mut |ui| app.save_menu(ui, 32.0), None, &names[0]);
    let watches = [("id".to_string(), names[0].clone())];
    let (mut answer, mut new) = (None, false);
    let mut test =
        |ui: &mut egui::Ui| dialogs::test_keep_buttons(ui, &watches, &mut answer, &mut new);
    cuts(&mut test, Some("Keep in a Watch…"), &names[0]);
    // The dialogs' lists, before the watch is picked and once it is.
    let mut ask = open_ask();
    let mut add = watches::Ask::Add {
        from: "/nowhere/a take".into(),
        watch: None,
        keep_original: true,
    };
    for opener in ["Choose a Watch", &names[0]] {
        let mut open = |ui: &mut egui::Ui| {
            // As wide as the dialog.
            ui.allocate_ui(Vec2::new(420.0, 60.0), |ui| {
                dialogs::open_ask_watch(ui, &mut ask, &watches);
            });
        };
        cuts(&mut open, Some(opener), &names[0]);
        ask.watch = Some("id".into());
        let mut to_watch = |ui: &mut egui::Ui| {
            watches::ask_dialog(ui.ctx(), &mut add, &watches);
        };
        cuts(&mut to_watch, Some(opener), &names[0]);
        if let watches::Ask::Add { watch, .. } = &mut add {
            *watch = Some("id".into());
        }
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A very long name is cut short, so the menu fits beside the one it opens
/// from, and is whole in its hover; an ordinary one is whole as it is,
/// with no hover (#4434).
#[test]
fn a_very_long_name_is_cut_short_and_whole_in_its_hover() {
    let long = "A watch with a long name, ".repeat(5);
    let ordinary = "Seiko 5 SNK809 of my father's, 1998".to_string();
    let mut others = listed(1);
    others.push(("ordinary".into(), ordinary.clone()));
    others.push(("long".into(), long.clone()));
    let mut draw = |ui: &mut egui::Ui| {
        move_to(ui, &others);
    };
    let mut w = Window::new(Vec2::new(800.0, 700.0));
    let out = w.pass(&mut draw, vec![]);
    let button = w.shown(&out, "Move To").unwrap();
    let out = w.click(&mut draw, button);
    let font = egui::TextStyle::Button.resolve(&w.ctx.style());
    let whole = (w.ctx).fonts_mut(|f| {
        f.layout_no_wrap(ordinary.clone(), font, Color32::WHITE)
            .size()
            .x
    });
    assert!((230.0..300.0).contains(&whole), "{whole}");
    let at = Window::drawn(&out, &ordinary)[0].width();
    assert!((at - whole).abs() < 1.0, "{at} of {whole}");
    for (words, hovers) in [(&name(1), 0), (&ordinary, 0), (&long, 1)] {
        let at = Window::drawn(&out, words);
        assert_eq!(at.len(), 1, "{words}");
        // Under half the window: beside the menu it opens from, it fits.
        assert!(at[0].width() < 325.0, "{words}: {:?}", at[0]);
        let out = w.pass(&mut draw, vec![egui::Event::PointerMoved(at[0].center())]);
        assert_eq!(Window::drawn(&out, words).len(), 1 + hovers, "{words}");
    }
}

/// A list that opened short shows all it holds once it holds more: egui
/// keeps a menu to the height it first had (#4433). `draw` draws it with
/// few rows, then with more, the last of them `last`; `openers` are what
/// its closed box says at each.
fn grows(draw: &mut dyn FnMut(&mut egui::Ui, bool), openers: [&str; 2], last: &str) {
    let mut w = Window::new(Vec2::new(1280.0, 1000.0));
    for (opener, more) in openers.into_iter().zip([false, true]) {
        let mut draw = |ui: &mut egui::Ui| draw(ui, more);
        let out = w.pass(&mut draw, vec![]);
        let button = w.shown(&out, opener).unwrap();
        let out = w.click(&mut draw, button);
        let text = painted_text(&out);
        assert_eq!(w.shown(&out, last).is_some(), more, "{last}: {text}");
        w.key(&mut draw, egui::Key::Escape, egui::Modifiers::NONE);
    }
}

/// Compare With in Dynamic Poise, opened on a watch with no test, then on
/// one with several.
#[test]
fn compare_with_in_dynamic_poise_grows() {
    let base = std::env::temp_dir().join(format!("otg-long-poise-{}", std::process::id()));
    let mut app = collection(&base, &[2]);
    let ids: Vec<String> = [1, 2]
        .map(|i| {
            app.library
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .find(&name(i))
                .unwrap()
        })
        .map(|e| e.watch.id.clone())
        .to_vec();
    let takes = base.join("Watches").join(name(1)).join(library::TAKES);
    let mark = timegrapher_core::poise_test::Mark::new(None, None, &takes).text();
    let test = |day| format!("2026-10-0{day} 10.00");
    for day in 1..=6 {
        let dir = takes.join(test(day));
        super::plus_menu_tests::a_take(&dir);
        std::fs::write(dir.join(library::POISE_TEST_FILE), &mark).unwrap();
    }
    if let Ok(Some(l)) = &mut app.library {
        l.scan();
    }
    let mut on = None;
    let mut draw = |ui: &mut egui::Ui, more: bool| {
        if on.replace(more) != Some(more) {
            app.pick_watch(&ids[usize::from(!more)]);
        }
        app.poise_settings(ui);
    };
    grows(&mut draw, ["None"; 2], &test(1));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Compare With in a Positions Test.
#[test]
fn compare_with_in_a_positions_test_grows() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let tests: Vec<guided::FullWind> = (1..=6)
        .map(|day| guided::FullWind {
            began_utc: format!("2026-10-0{day}T10:00:00Z"),
            ..super::positions_tests::full_wind_named("W")
        })
        .collect();
    let last = guided::choice_text(&tests[5], app.position_names);
    let mut compare = |ui: &mut egui::Ui, more: bool| {
        app.bench.test.guided_choices = tests[..if more { 6 } else { 0 }].to_vec();
        app.compare_with(ui);
    };
    let none_then_some = ["None from 12 to 36 hours ago", "Pick a full-wind test"];
    grows(&mut compare, none_then_some, &last);
}

/// The Watch list of Add to a Watch.
#[test]
fn the_watches_to_add_to_grow() {
    let watches = |more| listed(if more { 6 } else { 1 });
    let mut add = watches::Ask::Add {
        from: "/nowhere/a take".into(),
        watch: None,
        keep_original: true,
    };
    let mut to_watch = |ui: &mut egui::Ui, more: bool| {
        watches::ask_dialog(ui.ctx(), &mut add, &watches(more));
    };
    grows(&mut to_watch, ["Choose a Watch"; 2], &name(6));
}

/// What Open asks of a recording, with no watch picked yet.
fn open_ask() -> OpenAsk {
    OpenAsk {
        path: "/nowhere/a recording.wav".into(),
        add: true,
        watch: None,
        new_watch: false,
        new_name: String::new(),
        has: OpenHas::default(),
        bph: None,
        bph_refused: None,
        lift: 52.0,
        lift_set: false,
        position: None,
        started: String::new(),
        error: None,
        keeping: false,
    }
}

/// The Watch list of Open Recording….
#[test]
fn the_watches_to_open_into_grow() {
    let watches = |more| listed(if more { 6 } else { 1 });
    let mut ask = open_ask();
    let mut to_open = |ui: &mut egui::Ui, more: bool| {
        dialogs::open_ask_watch(ui, &mut ask, &watches(more));
    };
    grows(&mut to_open, ["Choose a Watch"; 2], &name(6));
}

/// The Test Plan pane's Plan list, opened before the plans were made.
#[test]
fn the_plan_list_grows() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let plan = |i| timegrapher_core::plan::Plan {
        name: format!("Plan {i}"),
        steps: Vec::new(),
    };
    let mut draw = |ui: &mut egui::Ui, more: bool| {
        let plans = (1..=if more { 6 } else { 0 }).map(plan).collect();
        app.plans.kept.as_mut().unwrap().plans = plans;
        app.plan_tools(ui, "Test Plan");
    };
    grows(&mut draw, ["Choose a Plan", "Plan 1"], "Plan 6");
}
