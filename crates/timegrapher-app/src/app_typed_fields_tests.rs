//! What is typed in a field, however the field is left (#4477): through
//! the app's own window, the mouse pressed and let go in frames of their
//! own, as a hand does, or in one, as a tap or a slow frame does.

use super::tests::{screen, themed};
use super::*;
use crate::settings_window::Tab;

/// The whole window, a frame at a time.
pub(super) struct Window {
    pub(super) app: TimegrapherApp,
    pub(super) ctx: egui::Context,
    /// A click comes in one frame.
    pub(super) tap: bool,
    /// How wide the window is, pt.
    pub(super) wide: f32,
    /// The keys held down.
    pub(super) held: egui::Modifiers,
}

/// `photo` picked in the dialog asked for, once `meanwhile` is done with it
/// open.
pub(super) fn picked(
    app: &mut TimegrapherApp,
    photo: PathBuf,
    meanwhile: impl FnOnce(&mut TimegrapherApp),
) {
    let none = TimegrapherApp::with_devices(Vec::new(), None);
    let held = std::sync::Mutex::new(std::mem::replace(app, none));
    assert!(crate::pick::answer(&held, |_, _| {
        meanwhile(&mut held.lock().unwrap());
        vec![photo]
    }));
    *app = held.into_inner().unwrap();
}

impl Window {
    pub(super) fn new(app: TimegrapherApp) -> Self {
        let mut w = Self {
            app,
            ctx: themed(),
            tap: false,
            wide: 1280.0,
            held: egui::Modifiers::NONE,
        };
        w.app.setup_sheet = false;
        w.app.setup_tried = true;
        w.settle();
        w
    }

    pub(super) fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    pub(super) fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut input = egui::RawInput {
            events,
            modifiers: self.held,
            ..screen()
        };
        let window = input.screen_rect.as_mut().unwrap();
        window.set_width(self.wide);
        eframe::App::raw_input_hook(&mut self.app, &self.ctx, &mut input);
        let mut frame = eframe::Frame::_new_kittest();
        self.ctx.run(input, |ctx| {
            eframe::App::update(&mut self.app, ctx, &mut frame)
        })
    }

    pub(super) fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.frame(vec![]);
    }

    pub(super) fn click(&mut self, at: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
        let [press, release] = button(at);
        if self.tap {
            self.frame(vec![press, release]);
        } else {
            self.frame(vec![press]);
            self.frame(vec![release]);
        }
        self.frame(vec![]);
        self.frame(vec![]);
    }

    /// The text fields in view, down the window: none behind a sheet.
    pub(super) fn fields(&mut self) -> Vec<(egui::Id, egui::Rect)> {
        self.frame(vec![]);
        let mut all: Vec<_> = self.ctx.viewport(|v| {
            let widgets = &v.prev_pass.widgets;
            (widgets.layers().flat_map(|(_, w)| w))
                .filter(|w| w.interact_rect.is_positive() && w.sense.senses_click())
                .map(|w| (w.id, w.interact_rect, w.layer_id))
                .collect()
        });
        all.retain(|(id, at, layer)| {
            egui::TextEdit::load_state(&self.ctx, *id).is_some()
                && self.ctx.layer_id_at(at.center()) == Some(*layer)
        });
        all.sort_by_key(|(_, at, _)| ((at.center().y / 8.0) as i32, at.left() as i32));
        all.into_iter().map(|(id, at, _)| (id, at)).collect()
    }

    /// The text field `i` shows.
    pub(super) fn shows(&mut self, i: usize) -> String {
        let Some(&(_, at)) = self.fields().get(i) else {
            return "gone".into();
        };
        let out = self.frame(vec![]);
        let texts = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if at.contains(t.visual_bounding_rect().center()) => {
                Some(t.galley.text().to_string())
            }
            _ => None,
        });
        texts.collect::<Vec<_>>().join("|")
    }

    /// The mouse clicked in field `i`.
    pub(super) fn click_field(&mut self, i: usize) {
        let at = self.fields()[i].1;
        self.click(at.left_center() + egui::vec2(6.0, 0.0));
    }

    /// The mouse clicked on `words`, the first drawn.
    pub(super) fn click_words(&mut self, words: &str) {
        let out = self.frame(vec![]);
        let at = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        });
        self.click(at.unwrap_or_else(|| panic!("{words:?} isn't drawn")));
    }

    /// The mouse clicked on the tab named `name`, after the menus.
    pub(super) fn click_tab(&mut self, name: &str) {
        let out = self.frame(vec![]);
        let at = out.shapes.iter().rev().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == name && t.pos.y < 36.0 => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        });
        self.click(at.unwrap_or_else(|| panic!("{name:?} has no tab")));
    }

    /// `typed` typed over all of field `i`, the mouse put in it first.
    pub(super) fn type_in(&mut self, i: usize, typed: &str) {
        self.click_field(i);
        self.key(egui::Key::A, egui::Modifiers::COMMAND);
        self.frame(vec![egui::Event::Text(typed.into())]);
        self.frame(vec![]);
    }
}

/// The mouse pressed at `pos`, and let go.
fn button(pos: egui::Pos2) -> [egui::Event; 2] {
    [true, false].map(|pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    })
}

/// The window with Settings open at `tab`.
fn settings(tab: Tab) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.open_settings(tab);
    app
}

/// Settings › Calibres on a calibre of the user's own, "Mine".
fn on_mine() -> Window {
    let mut app = settings(Tab::Calibres);
    app.cal.adopt("Mine", &[("escape".into(), 6.0)]);
    app.cal.open_manager("Mine");
    Window::new(app)
}

/// Settings › Test Plans, two plans in it, kept in `dir`.
fn on_plans(dir: &Path) -> Window {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let mut app = settings(Tab::TestPlans);
    let kept = Some(dir.join("plans.json"));
    app.plans = test_plan_pane::Plans::at(kept, (20.0, 60.0), Vec::new());
    app.new_plan_pressed();
    app.new_plan_pressed();
    Window::new(app)
}

/// The form for a new watch.
fn on_form() -> Window {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.watches_view.view = View::Watches;
    app.open_new_watch_form();
    Window::new(app)
}

/// The Bench of two stations, the Positions Test's fields on show.
fn on_bench() -> Window {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.stations.push(crate::settings::Station::named(2));
    app.show_pane(Pane::PositionsTest, true);
    Window::new(app)
}

/// `typed` is typed in field `i` of the window `open` makes, and the field
/// left by `leave`: it shows what it shows after Return.
fn kept_as_by_return(
    open: &dyn Fn() -> Window,
    (i, typed): (usize, &str),
    how: &str,
    leave: impl Fn(&mut Window),
) {
    let [by_return, left] = [true, false].map(|by_return| {
        let mut w = open();
        let was = w.shows(i);
        w.type_in(i, typed);
        match by_return {
            true => w.key(egui::Key::Enter, egui::Modifiers::NONE),
            false => leave(&mut w),
        }
        w.settle();
        let now = w.shows(i);
        assert!(!by_return || now != was, "{typed:?} isn't taken: {was:?}");
        now
    });
    assert_eq!(left, by_return, "field {i}, left by {how}");
}

/// Each of `typed` in its field, left by a click in the field before it
/// and in every one after it, and by Tab and Shift+Tab.
fn kept_between_fields(open: &dyn Fn() -> Window, typed: &[(usize, &str)]) {
    let n = open().fields().len();
    for &(i, text) in typed {
        for to in (i.saturating_sub(1)..n).filter(|&to| to != i) {
            let how = format!("a click in field {to}");
            kept_as_by_return(open, (i, text), &how, |w| {
                w.click_field(to);
                // A new calibre name draws the wheels' fields afresh, so one of
                // them clicked isn't in hand. Any other field is.
                if text != "Bench 7" || to < 5 {
                    let on = w.ctx.memory(|m| m.focused());
                    assert_eq!(on, Some(w.fields()[to].0), "{text:?} in {i}, {how}");
                }
            });
        }
        for shift in [egui::Modifiers::NONE, egui::Modifiers::SHIFT] {
            let how = format!("Tab, {shift:?}");
            kept_as_by_return(open, (i, text), &how, |w| w.key(egui::Key::Tab, shift));
        }
    }
}

/// Settings: a calibre's name, maker, beat rate, lift angle and a wheel's
/// period, and a plan's name and times. A click in a later field lost
/// what was typed: egui gives the keyboard on as the mouse is pressed.
#[test]
fn a_field_in_settings_keeps_what_was_typed() {
    let mine = [
        (1, "Bench 7"),
        (2, "La Joux"),
        (3, "20000"),
        (4, "44"),
        (5, "7"),
    ];
    kept_between_fields(&on_mine, &mine);
    let dir = std::env::temp_dir().join(format!("otg-typed-plans-{}", std::process::id()));
    let plans = || on_plans(&dir);
    kept_between_fields(&plans, &[(0, "Evening"), (1, "44 s"), (2, "44 s")]);
    let _ = std::fs::remove_dir_all(&dir);
    // Another page picked: the field isn't drawn as the click lands.
    kept_as_by_return(&on_mine, (2, "La Joux"), "another page", |w| {
        w.click_words("General");
        w.app.open_settings(Tab::Calibres);
    });
}

/// The watch form's Beat Rate, and the Bench's Lift, Beat Rate, Width,
/// Length, Settle and Each Position.
#[test]
fn a_field_on_the_bench_and_in_the_watch_form_keeps_what_was_typed() {
    kept_between_fields(&on_form, &[(1, "20000")]);
    let bench = [
        (0, "44"),
        (1, "20000"),
        (2, "44"),
        (3, "44 s"),
        (4, "44 s"),
        (5, "44 s"),
    ];
    kept_between_fields(&on_bench, &bench);
    for tab in ["Watches", "Station 2"] {
        kept_as_by_return(&on_bench, (0, "44"), tab, |w| {
            w.click_tab(tab);
            w.app.tab_pressed(tabs::TabPress::Bench(0));
        });
    }
}

/// The Bench's Lift and Beat Rate while it listens.
#[test]
fn a_field_on_a_listening_bench_keeps_what_was_typed() {
    let dir = std::env::temp_dir().join(format!("otg-typed-live-{}", std::process::id()));
    let kept = std::cell::RefCell::new(Vec::new());
    let live = || {
        let mut app = super::tests::synthetic(20.0, 0.0);
        app.bench.session.listen();
        kept.borrow_mut()
            .push(super::tests::queued_capture(&mut app, &dir));
        let w = Window::new(app);
        assert!(w.app.bench.recording.capture.is_some());
        w
    };
    for (i, typed) in [(0, "44"), (1, "20000")] {
        kept_as_by_return(&live, (i, typed), "a click in the next field", |w| {
            w.click_field(i + 1);
        });
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Typed on one station, then another station's tab clicked: it is the
/// first station's, and the other keeps its own. So with a tap, which put it
/// on the other (Walter 307).
#[test]
fn what_is_typed_on_one_station_never_reaches_another() {
    for tap in [false, true] {
        let mut w = on_bench();
        w.tap = tap;
        let own = w.app.bench.take.lift_deg;
        w.type_in(0, "44");
        w.click_tab("Station 2");
        assert_eq!(w.app.shown_at, 1, "tap {tap}");
        assert_eq!(w.app.bench.take.lift_deg, own, "Station 2's, tap {tap}");
        w.app.tab_pressed(tabs::TabPress::Bench(0));
        assert_eq!(w.app.bench.take.lift_deg, 44.0, "Station 1's, tap {tap}");
    }
}

/// A button clicked straight from a field does what it says, with what was
/// typed: a plan named, then duplicated, is both. So with a tap.
#[test]
fn a_button_clicked_from_a_field_has_what_was_typed() {
    let dir = std::env::temp_dir().join(format!("otg-typed-copy-{}", std::process::id()));
    for tap in [false, true] {
        let mut w = on_plans(&dir);
        w.tap = tap;
        w.type_in(0, "Evening");
        w.click_words("Duplicate");
        let names: Vec<_> = w.app.plans.list().iter().map(|p| &p.name).collect();
        assert_eq!(
            names,
            ["Evening", "Evening copy", "New Plan 2"],
            "tap {tap}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A frame so slow that the typing and a click in the next field both come
/// in it: the text is kept, and the field clicked has the keyboard.
#[test]
fn typing_and_a_click_in_one_slow_frame_are_both_done() {
    let dir = std::env::temp_dir().join(format!("otg-typed-slow-{}", std::process::id()));
    let mut w = on_plans(&dir);
    let to = w.fields()[1].1.left_center() + egui::vec2(6.0, 0.0);
    w.click_field(0);
    w.key(egui::Key::A, egui::Modifiers::COMMAND);
    let [press, release] = button(to);
    let typed = egui::Event::Text("Evening".into());
    let moved = egui::Event::PointerMoved(to);
    w.frame(vec![typed, moved, press, release]);
    w.settle();
    assert_eq!(w.app.plans.list()[0].name, "Evening");
    assert_eq!(w.ctx.memory(|m| m.focused()), Some(w.fields()[1].0));
    let _ = std::fs::remove_dir_all(dir);
}

/// Esc with a click before it in the same frame: nothing of the click waits
/// to be done after the E-STOP.
#[test]
fn nothing_clicked_before_an_e_stop_waits_until_after_it() {
    let mut w = on_bench();
    w.type_in(0, "44");
    let [press, release] = button(egui::pos2(600.0, 400.0));
    let esc = egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut hook = |events| {
        let mut raw = egui::RawInput { events, ..screen() };
        eframe::App::raw_input_hook(&mut w.app, &w.ctx, &mut raw);
        raw.events
    };
    let both = vec![press.clone(), release.clone()];
    let mut with_esc = both.clone();
    with_esc.push(esc.clone());
    assert_eq!(hook(with_esc), both, "the click goes with Esc's frame");
    assert_eq!(hook(vec![]), [], "none is left");
    // A release kept back goes with the Esc after it, and before a move of
    // the mouse after it (Vernon 421).
    let moved = egui::Event::PointerMoved(egui::pos2(900.0, 400.0));
    for (next, given) in [
        (esc, vec![release.clone()]),
        (moved.clone(), vec![release, moved]),
    ] {
        assert_eq!(hook(both.clone()), std::slice::from_ref(&press));
        assert_eq!(hook(vec![next]), given);
        assert_eq!(hook(vec![]), []);
    }
}
