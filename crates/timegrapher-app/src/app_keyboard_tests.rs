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
