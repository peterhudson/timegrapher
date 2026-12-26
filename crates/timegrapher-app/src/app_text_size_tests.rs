//! Ctrl and + (Cmd on a Mac) make everything larger, and nothing goes off
//! the window for it (#4454): the text stops growing where the window
//! would hold less than the app is laid out for.

use super::tabs_tests::{fits, row_of};
use super::tests::themed;
use super::*;

/// The app in a window `size` pixels large, on a screen of one pixel a
/// point, drawn through the app's own update as eframe calls it.
struct Window {
    app: TimegrapherApp,
    ctx: egui::Context,
    size: Vec2,
}

impl Window {
    fn new(size: (f32, f32)) -> Self {
        Window {
            app: TimegrapherApp::with_devices(Vec::new(), None),
            ctx: themed(),
            size: size.into(),
        }
    }

    /// One frame with `key` pressed with Ctrl.
    fn frame(&mut self, key: Option<egui::Key>) -> egui::FullOutput {
        let modifiers = egui::Modifiers::COMMAND;
        let events = key.map(|key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        });
        let mut frame = eframe::Frame::_new_kittest();
        let input = egui::RawInput {
            // A minimised window has no size, and eframe gives none.
            screen_rect: (self.size != Vec2::ZERO)
                .then(|| egui::Rect::from_min_size(egui::Pos2::ZERO, self.size / self.text())),
            modifiers: key.map_or_else(Default::default, |_| modifiers),
            events: events.into_iter().collect(),
            ..Default::default()
        };
        let app = &mut self.app;
        self.ctx
            .run(input, |ctx| eframe::App::update(app, ctx, &mut frame))
    }

    /// The frame once the layout has settled.
    fn settled(&mut self) -> egui::FullOutput {
        for _ in 0..4 {
            self.frame(None);
        }
        self.frame(None)
    }

    /// Whether the window holds `text`, whole.
    fn holds(&self, out: &egui::FullOutput, text: &str) -> bool {
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, self.size / self.text());
        painted(out)
            .iter()
            .any(|(t, r)| t == text && window.contains_rect(*r))
    }

    /// The text's size against the usual.
    fn text(&self) -> f32 {
        self.ctx.zoom_factor()
    }

    /// Every control on the top row and the last readings card are in the
    /// window.
    fn holds_its_controls(&mut self) {
        let out = self.settled();
        fits(&row_of(&out.shapes), self.size.x / self.text());
        assert!(
            self.holds(&out, "Beat Error"),
            "the Beat Error card is off a window {:?} at {}",
            self.size,
            self.text()
        );
    }
}

/// Every text painted, with where it sits.
fn painted(out: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// Each press of Ctrl and + leaves every control in the window, and is
/// taken while the window has the room, by its width and its height. The
/// presses that did nothing aren't counted: the first Ctrl and - after
/// them goes a step down, and Ctrl and 0 to the usual size.
#[test]
fn larger_text_leaves_every_control_in_the_window() {
    for (size, most) in [
        ((800.0, 600.0), 1.0),
        ((880.0, 660.0), 1.1),
        ((1000.0, 600.0), 1.0),
        ((1000.0, 750.0), 1.2),
        ((2560.0, 1440.0), 2.0),
    ] {
        let mut win = Window::new(size);
        win.holds_its_controls();
        for step in 1..=10u8 {
            win.frame(Some(egui::Key::Plus));
            // Read as the next frame is drawn: not even that one shows a
            // size the window has no room for.
            win.frame(None);
            let asked = 1.0 + f32::from(step) / 10.0;
            assert_eq!(win.text(), asked.min(most), "{size:?}, press {step}");
            win.holds_its_controls();
        }
        win.frame(Some(egui::Key::Minus));
        win.settled();
        assert!((win.text() - (most - 0.1)).abs() < 0.001, "{size:?}");
        win.frame(Some(egui::Key::Num0));
        win.settled();
        assert_eq!(win.text(), 1.0, "{size:?}");
    }
}

/// A window made narrower or shorter takes the text down with it to what
/// it still has room for, and never under the usual size.
#[test]
fn a_window_made_smaller_takes_larger_text_down() {
    let mut win = Window::new((2560.0, 1440.0));
    for _ in 0..8 {
        win.frame(Some(egui::Key::Equals));
    }
    win.settled();
    assert_eq!(win.text(), 1.8);
    for (size, text) in [
        ((1000.0, 1440.0), 1.2),
        ((1000.0, 660.0), 1.1),
        ((800.0, 600.0), 1.0),
        ((700.0, 500.0), 1.0),
    ] {
        win.size = size.into();
        win.settled();
        assert_eq!(win.text(), text, "{size:?}");
    }
}

/// Minimised and brought back, the window keeps the size chosen.
#[test]
fn a_minimised_window_keeps_its_text() {
    let mut win = Window::new((2560.0, 1440.0));
    for _ in 0..8 {
        win.frame(Some(egui::Key::Plus));
    }
    for size in [Vec2::ZERO, Vec2::new(2560.0, 1440.0)] {
        win.size = size;
        win.settled();
        assert_eq!(win.text(), 1.8, "{size:?}");
    }
}

/// Smaller text is left as it is: it takes less room, not more.
#[test]
fn smaller_text_is_left_alone() {
    let mut win = Window::new((800.0, 600.0));
    for _ in 0..3 {
        win.frame(Some(egui::Key::Minus));
    }
    win.settled();
    assert_eq!(win.text(), 0.7);
    win.frame(Some(egui::Key::Plus));
    win.settled();
    assert_eq!(win.text(), 0.8);
}
