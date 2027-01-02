use super::*;
use timegrapher_core::plan::RunDownPositions;

/// The picker alone on `ps` in a window of `size`, its button near the
/// foot as a plan card's may be: each frame's texts, where each was drawn
/// and whether it was drawn whole.
struct Shown {
    ctx: egui::Context,
    size: egui::Vec2,
    ps: Vec<CorePosition>,
    names: position::Names,
    /// Drawn under the sets where given, as the Positions Test has it.
    sphere: Option<SphereRow>,
}

impl Shown {
    fn new(size: egui::Vec2, ps: &[CorePosition], names: position::Names) -> Shown {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let ps = ps.to_vec();
        Shown {
            ctx,
            size,
            ps,
            names,
            sphere: None,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Rect, bool)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        let out = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let shown = picks::button(&self.ps, self.names);
                let hover = picks::hover(&self.ps, self.names);
                let id = egui::Id::new("picker test");
                let of = (&self.ps[..], self.names);
                if let Some(ps) = picker(ui, id, (&shown, &hover), of, self.sphere.as_mut(), |_| {})
                {
                    self.ps = ps;
                }
            });
        });
        (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => {
                    let r = t.galley.rect.translate(t.pos.to_vec2());
                    let whole = !t.galley.elided && c.clip_rect.contains_rect(r.shrink(0.5));
                    Some((t.galley.text().to_string(), r, whole))
                }
                _ => None,
            })
            .collect()
    }

    /// A click on the last text drawn `words`, the popup's where the button
    /// says the same; the frame after it.
    fn click(&mut self, words: &str) -> Vec<(String, egui::Rect, bool)> {
        let texts = self.frame(vec![]);
        let at = (texts.iter().rev().find(|(t, ..)| t == words))
            .unwrap_or_else(|| panic!("{words:?} in {texts:?}"))
            .1
            .center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
            self.frame(vec![e]);
        }
        self.frame(vec![]);
        self.frame(vec![])
    }
}

/// Clicks: a tick takes effect at once and the popup stays open for the
/// next; a set's button ticks its positions; ticks in any order give the
/// one order; the last one ticked can't go (#3705).
#[test]
fn ticks_and_sets_pick_at_once_and_the_last_stays() {
    use CorePosition::{H10h30, CB, CH};
    let size = egui::vec2(800.0, 600.0);
    let mut s = Shown::new(size, &CorePosition::ALL, position::Names::HourDown);
    s.click("6 Positions");
    s.click("Dial Up/Down");
    assert_eq!(s.ps, [CH, CB]);
    s.click("Dial Up");
    assert_eq!(s.ps, [CB]);
    // The last: its box is greyed, so the click does nothing.
    s.click("Dial Down");
    assert_eq!(s.ps, [CB]);
    s.click("4:30 Down");
    assert_eq!(s.ps, [CB, H10h30]);
    let texts = s.click("Dial Up");
    assert_eq!(s.ps, [CH, CB, H10h30]);
    let order = "In this order: Dial Up, Dial Down, 4:30 Down";
    // Whole in the popup already open, which opened with none.
    assert!(
        texts.iter().any(|(t, _, whole)| t == order && *whole),
        "{texts:?}"
    );
    s.click("10 Positions");
    assert_eq!(s.ps, picks::ORDER);
    s.click("4 Verticals");
    assert_eq!(s.ps, Set::Verticals.positions());
}

/// The open picker is whole at every window the app is drawn for, in all
/// four Position Names, the ten ticked for its longest order line.
#[test]
fn the_open_picker_is_whole_in_every_window_and_every_name() {
    for size in [[800.0, 600.0], [1000.0, 700.0], [2560.0, 1440.0]] {
        for names in position::Names::ALL {
            let mut s = Shown::new(size.into(), &picks::ORDER, names);
            let texts = s.click("10 Positions");
            let words = (Set::ALL.iter().map(|s| s.name().to_string()))
                .chain(picks::ORDER.iter().map(|p| p.words_in(names)))
                .chain(picks::order_line(&picks::ORDER, names));
            for w in words {
                let (_, r, whole) = (texts.iter().rev().find(|(t, ..)| *t == w))
                    .unwrap_or_else(|| panic!("{size:?} {names:?}: no {w:?} in {texts:?}"));
                assert!(*whole, "{size:?} {names:?}: {w:?} cut at {r:?}");
                assert!(r.right() <= size[0] && r.bottom() <= size[1], "{w:?} {r:?}");
            }
        }
    }
}

/// What a click gives a step is what it is kept as.
#[test]
fn a_pick_is_kept_as_the_steps_own() {
    let size = egui::vec2(1000.0, 700.0);
    let mut s = Shown::new(size, &[CorePosition::CB], position::Names::HourDown);
    s.click("Dial Down");
    s.click("4:30 Down");
    let two = RunDownPositions::Chosen(vec!["CB".into(), "10H30".into()]);
    assert_eq!(picks::kept(&s.ps), two);
}

/// The whole-sphere row under the sets: a size clicked is picked, greyed
/// where the station has no stand; with one picked no box is ticked, and
/// its words, whole at every window, are in place of the order.
#[test]
fn the_whole_sphere_row_picks_a_size_where_there_is_a_stand() {
    for size in [[800.0, 600.0], [1000.0, 700.0], [2560.0, 1440.0]] {
        let mut s = Shown::new(size.into(), &CorePosition::ALL, position::Names::HourDown);
        let row = |can, size: Option<SphereSize>| SphereRow {
            can,
            size,
            words: size.map(|s| s.picked_words(SETTLE_S, EACH_POSITION_S)),
            picked: None,
        };
        s.sphere = Some(row(false, None));
        s.click("6 Positions");
        s.click("50 Positions");
        assert_eq!(s.sphere.as_ref().unwrap().picked, None, "no stand");
        s.sphere = Some(row(true, None));
        s.click("50 Positions");
        assert_eq!(s.sphere.as_ref().unwrap().picked, Some(SphereSize::P50));
        // Picked, as the app then draws it: no position ticked.
        s.sphere = Some(row(true, Some(SphereSize::P100)));
        s.ps = Vec::new();
        let texts = s.frame(vec![]);
        let words = SphereSize::P100.picked_words(SETTLE_S, EACH_POSITION_S);
        let drawn = texts.iter().find(|(t, ..)| *t == words);
        assert!(drawn.is_some_and(|d| d.2), "{size:?}: {texts:?}");
        assert!(!texts.iter().any(|(t, ..)| t.starts_with("In this order")));
        // A box ticked is a pick of its own.
        s.click("Dial Up");
        assert_eq!(s.ps, [CorePosition::CH]);
    }
}
