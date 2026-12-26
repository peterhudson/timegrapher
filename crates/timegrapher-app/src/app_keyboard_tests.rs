//! Tab through the app's own window: where the keyboard goes.

use super::tests::{screen, themed};
use super::*;

/// The whole window, a frame at a time.
struct Keys {
    app: TimegrapherApp,
    ctx: egui::Context,
}

impl Keys {
    fn new(app: TimegrapherApp) -> Self {
        let mut keys = Self { app, ctx: themed() };
        for _ in 0..3 {
            keys.frame(vec![]);
        }
        keys
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput { events, ..screen() };
        let mut frame = eframe::Frame::_new_kittest();
        self.ctx.run(input, |ctx| {
            eframe::App::update(&mut self.app, ctx, &mut frame)
        })
    }

    /// `key` pressed and let go, and the frame after it.
    fn press(&mut self, key: egui::Key) -> egui::FullOutput {
        for pressed in [true, false] {
            self.frame(vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        self.frame(vec![])
    }

    /// The pointer pressed and let go at `at`, each in its own frame.
    fn click(&mut self, at: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(at)]);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
    }

    /// Where `words` are drawn, the lowest of them.
    fn at(&mut self, words: &str) -> egui::Pos2 {
        let out = self.frame(vec![]);
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == words => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or_else(|| panic!("{words:?} isn't drawn"))
    }
}

/// A new custom calibre is named, and Tab goes on to Maker, Beat Rate and
/// Lift Angle: what is typed is each one's. The name just kept is in the
/// fields' ids, so the field Tab had gone to was no longer there (#4456).
#[test]
fn from_a_calibres_new_name_tab_goes_on_to_maker() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    (app.setup_sheet, app.setup_tried) = (false, true);
    app.open_settings(Tab::Calibres);
    let mut keys = Keys::new(app);
    let new = keys.at("New Custom Calibre…");
    keys.click(new);
    let given = keys.app.cal.user.custom[0].name.clone();
    let name = keys.at(&given);
    keys.click(name);
    for (typed, then) in [
        ("Bench ", egui::Key::Tab),
        ("La Joux", egui::Key::Tab),
        ("28800", egui::Key::Tab),
        ("50", egui::Key::Enter),
    ] {
        keys.frame(vec![egui::Event::Text(typed.into())]);
        keys.press(then);
    }
    let kept = &keys.app.cal.user.custom[0];
    assert!(kept.name.contains("Bench"), "{:?}", kept.name);
    let got = (kept.maker.as_deref(), kept.bph, kept.lift_angle_deg);
    assert_eq!(got, (Some("La Joux"), Some(28800), Some(50.0)));
}

/// The rings one frame drew, each cut where it is cut.
fn rings(out: &egui::FullOutput) -> Vec<egui::Rect> {
    let accent = theme::palette(false).accent;
    (out.shapes.iter())
        .filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.stroke == egui::Stroke::new(1.5_f32, accent) => {
                Some(r.rect.intersect(s.clip_rect))
            }
            _ => None,
        })
        .collect()
}

/// A listening bench, light.
fn listening(name: &str) -> (Keys, PathBuf, impl Sized) {
    let dir = std::env::temp_dir().join(format!("otg-keyboard-{name}-{}", std::process::id()));
    let mut app = super::tests::synthetic(20.0, 0.0);
    (app.setup_sheet, app.setup_tried) = (false, true);
    app.bench.session.listen();
    let tx = super::tests::queued_capture(&mut app, &dir);
    let mut keys = Keys::new(app);
    keys.ctx.set_theme(egui::Theme::Light);
    keys.frame(vec![]);
    (keys, dir, tx)
}

/// Tab round a listening bench: whatever it goes to has the ring, Stop, the
/// gear and the "?" too, but for a field, which has its cursor. With the
/// mouse there is none (#4455).
#[test]
fn whatever_tab_goes_to_on_the_bench_has_the_ring() {
    let (mut keys, dir, _tx) = listening("bench");
    // Stop is an icon, under the Listen card's name.
    let card = keys.at("Listen");
    let mut on = Vec::new();
    for _ in 0..80 {
        let out = keys.press(egui::Key::Tab);
        let Some(id) = keys.ctx.memory(|m| m.focused()) else {
            continue;
        };
        let at = keys.ctx.read_response(id).unwrap().rect;
        let rings = rings(&out);
        if egui::TextEdit::load_state(&keys.ctx, id).is_some() {
            assert!(rings.is_empty(), "a field at {at:?}: {rings:?}");
            continue;
        }
        let [ring] = rings[..] else {
            panic!("{at:?} has {rings:?}");
        };
        let round = at.expand(2.5).intersect(keys.ctx.content_rect());
        assert!(round.expand(0.1).contains_rect(ring), "{at:?}: {ring:?}");
        // The pane tabs are cut by half a point, their ring is not.
        assert!(
            ring.expand(0.1).contains_rect(round),
            "whole: {at:?}: {ring:?}"
        );
        if on.is_empty() {
            // Not in a pane's picture, cut from the window's.
            keys.app.start_export(Pane::Strip, dir.join("Strip.png"));
            assert!(self::rings(&keys.frame(vec![])).is_empty());
            keys.app.bench.panes_view.export = None;
        }
        on.push(at);
    }
    let stop = |r: &egui::Rect| {
        r.size() == Vec2::splat(LISTEN_BUTTON) && (r.left() - card.x).abs() < LISTEN_BUTTON
    };
    assert!(on.iter().any(stop), "Stop: {on:?}");
    let small = on.iter().filter(|r| r.width() <= 26.0).count();
    assert!(small > 5, "the icons and the ?s: {on:?}");
    // A press anywhere else takes the keyboard, and the ring, away.
    keys.click(card);
    assert!(rings(&keys.frame(vec![])).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// A question's blue button, too: the ring is outside it, so its own
/// colour doesn't hide it, and never on a button behind (#4455).
#[test]
fn a_questions_blue_button_shows_the_ring_outside_it() {
    let (mut keys, dir, _tx) = listening("question");
    keys.press(egui::Key::Tab);
    keys.app.bench.take.remove_masks_asked = true;
    keys.frame(vec![]);
    let out = keys.frame(vec![]);
    assert!(rings(&out).is_empty(), "nothing behind it, nor as it opens");
    let blue = keys.at("Remove All Masks");
    let mut seen = false;
    for _ in 0..6 {
        let out = keys.press(egui::Key::Tab);
        let on = keys.ctx.memory(|m| m.focused()).unwrap();
        let at = keys.ctx.read_response(on).unwrap().rect;
        if at.contains(blue) {
            let ring = rings(&out)[0];
            assert!(ring.contains_rect(at.expand(2.4)), "{ring:?} on {at:?}");
            // Over the question, not under it.
            let accent = theme::palette(false).accent;
            let last = |is: &dyn Fn(&egui::Shape) -> bool| {
                out.shapes.iter().rposition(|s| is(&s.shape)).unwrap()
            };
            let words = last(
                &|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Remove All Masks"),
            );
            let ring = last(
                &|s| matches!(s, egui::Shape::Rect(r) if r.stroke == egui::Stroke::new(1.5_f32, accent)),
            );
            assert!(ring > words, "the ring is under the question");
            seen = true;
        }
    }
    assert!(seen, "Tab reaches it");
    let _ = std::fs::remove_dir_all(dir);
}

/// In a list scrolled part way the ring stays inside the list, and goes
/// when what it is on is scrolled out of it.
#[test]
fn the_ring_stays_inside_a_scrolled_list() {
    let ctx = themed();
    ctx.set_theme(egui::Theme::Light);
    let list = egui::Rect::from_min_size(egui::pos2(20.0, 100.0), Vec2::new(200.0, 100.0));
    let mut third = None;
    let mut frame = |down: f32| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(screen(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
                    theme::scroll(egui::ScrollArea::vertical())
                        .vertical_scroll_offset(down)
                        .show(&mut ui, |ui| {
                            for i in 0..20 {
                                let (_, r) = ui.allocate_exact_size(
                                    Vec2::new(150.0, 30.0),
                                    egui::Sense::click(),
                                );
                                if i == 2 && third.is_none() {
                                    r.request_focus();
                                    third = Some(r.id);
                                }
                            }
                        });
                });
                theme::focus_ring(ctx);
            }));
        }
        rings(&out.unwrap())
    };
    assert_eq!(frame(0.0).len(), 1);
    let part = frame(85.0);
    assert!(
        part.len() == 1 && part[0].top() >= list.top() - 3.0,
        "{part:?}"
    );
    assert!(frame(300.0).iter().all(|r| !r.is_positive()));
}
