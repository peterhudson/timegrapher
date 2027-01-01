//! Panes tucked away on the window's edges (#4802), driven through the
//! window as a hand would.

use super::*;
use crate::app::tests::synthetic;
use eframe::App as _;
use egui::{Event, PointerButton, Pos2};

/// The window, its clock moved on by hand.
struct Window {
    app: TimegrapherApp,
    ctx: egui::Context,
    size: Vec2,
    now: f64,
}

const DT: f64 = 0.05;

/// The app as it starts, but for the Notes pane's tab on the right.
fn none_tucked() -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.panes_view.tucks = Tucks::default();
    app
}

impl Window {
    fn new(app: TimegrapherApp, size: (f32, f32)) -> Window {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let size = size.into();
        let now = 1.0;
        let mut w = Window {
            app,
            ctx,
            size,
            now,
        };
        w.rest(0.3);
        w
    }

    fn at_start() -> Window {
        Window::new(none_tucked(), (1280.0, 820.0))
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.now += DT;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.now),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        app.raw_input_hook(&self.ctx, &mut input);
        self.ctx.run(input, |ctx| app.panels(ctx))
    }

    /// Let `s` seconds go by.
    fn rest(&mut self, s: f64) {
        for _ in 0..(s / DT).ceil() as usize {
            self.frame(Vec::new());
        }
    }

    fn move_to(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }]);
    }

    fn click(&mut self, p: Pos2) {
        self.move_to(p);
        self.button(p, true);
        self.button(p, false);
        self.frame(Vec::new());
    }

    /// Press at `from` and take it to `to`, still held.
    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.move_to(from);
        self.button(from, true);
        for i in 1..=6 {
            self.move_to(from + (to - from) * (i as f32 / 6.0));
        }
    }

    fn drag_drop(&mut self, from: Pos2, to: Pos2) {
        self.drag(from, to);
        self.button(to, false);
        self.frame(Vec::new());
    }

    /// The tucked `pane`'s tab, by where it was last drawn.
    fn tab(&self, pane: Pane) -> Pos2 {
        let id = egui::Id::new(("tucked tab", pane));
        self.ctx.read_response(id).expect("its tab").rect.center()
    }

    fn tile(&self, pane: Pane) -> Option<TileId> {
        self.app.bench.panes_view.panes.tiles.find_pane(&pane)
    }

    /// The tab of `pane` among the panes, and its –.
    fn pane_tab(&self, pane: Pane) -> (Rect, Rect) {
        let id = self.tile(pane).unwrap();
        let id = id.egui_id(egui::Id::new("panes"));
        let rect = |id| self.ctx.read_response(id).expect("on show").rect;
        (rect(id), rect(id.with("tuck")))
    }

    fn tuck_by_dash(&mut self, pane: Pane) {
        let dash = self.pane_tab(pane).1;
        self.click(dash.center());
    }

    fn tucked(&self) -> Vec<(Pane, Edge)> {
        let kept = self.app.bench.panes_view.tucks.kept();
        kept.iter().map(|t| (t.pane, t.edge)).collect()
    }

    fn out(&self) -> Option<Pane> {
        self.app.bench.panes_view.tucks.out.map(|o| o.pane)
    }

    fn held(&self) -> bool {
        self.app.bench.panes_view.tucks.out.is_some_and(|o| o.held)
    }

    /// Where the pane that is out was drawn.
    fn out_rect(&self) -> Rect {
        let under = egui::Id::new("tucked pane out");
        self.ctx.memory(|m| m.area_rect(under)).expect("a pane out")
    }

    /// Each pane's place among the panes, those on show.
    fn places(&self) -> Vec<(Pane, Rect)> {
        let tiles = &self.app.bench.panes_view.panes.tiles;
        let at = |p| Some((p, tiles.rect(tiles.find_pane(&p)?)?));
        Pane::ALL.into_iter().filter_map(at).collect()
    }

    /// The tucked panes whose tabs show.
    fn shown(&self) -> Vec<Pane> {
        let kept = self.app.bench.panes_view.tucks.kept();
        kept.iter().filter(|t| t.shown).map(|t| t.pane).collect()
    }

    /// The middle of the last words drawn that start with `words`: a menu
    /// or a tooltip is drawn after what it is over.
    fn text_at(&mut self, words: &str) -> Option<Pos2> {
        let out = self.frame(Vec::new());
        out.shapes.iter().rev().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with(words) => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
    }

    fn tuck(&mut self, pane: Pane, edge: Edge) {
        self.app.tuck(pane, edge);
        self.rest(0.2);
    }

    /// Clear of every tab and pane that comes out.
    fn off(&mut self) {
        self.move_to(Pos2::new(self.size.x / 2.0, 100.0));
    }
}

/// The pointer resting on a tab brings its pane out, not before 0.3 s; it
/// goes back 0.4 s after the pointer leaves both, and the panes under it
/// never move.
#[test]
fn a_tab_rested_on_brings_its_pane_out_over_the_others() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    let under = w.places();
    w.move_to(w.tab(Pane::Scope));
    w.rest(0.2);
    assert_eq!(w.out(), None, "passing over it");
    w.rest(0.2);
    assert_eq!((w.out(), w.held()), (Some(Pane::Scope), false));
    w.rest(0.1);
    let out = w.out_rect();
    assert!(out.right() < w.tab(Pane::Scope).x);
    assert_eq!(w.places(), under);
    // Onto the pane: it stays.
    w.move_to(out.center());
    w.rest(1.0);
    assert_eq!(w.out(), Some(Pane::Scope));
    w.off();
    w.rest(0.25);
    assert_eq!(w.out(), Some(Pane::Scope), "a moment's grace");
    w.rest(0.3);
    assert_eq!(w.out(), None);
    assert_eq!(w.places(), under);
}

/// Whether one of the strip's own hovers shows.
fn hovers(w: &mut Window) -> bool {
    let texts = crate::app::tests::painted_text(&w.frame(Vec::new()));
    let ours = ["Rate (s/d)", "Amplitude (°)", "Rate: ", "Amplitude: "];
    texts.lines().any(|t| ours.iter().any(|s| t.starts_with(s)))
}

/// A chart under a pane that is out shows none of its hovers for a pointer
/// on that pane. With nothing over it, a hover stays for as long as the
/// pointer rests, its own tooltip no pane over it.
#[test]
fn nothing_under_a_pane_out_shows_its_hover() {
    let mut w = Window::new(synthetic(122.0, 5.0), (1280.0, 820.0));
    w.app.bench.panes_view.overlays = [true, true, false];
    for horizontal in [true, false] {
        w.app.bench.panes_view.strip.horizontal = horizontal;
        w.rest(0.5);
        let strip = (w.places().into_iter())
            .find(|p| p.0 == Pane::Strip)
            .unwrap()
            .1;
        let mut found = Vec::new();
        for i in 0..(strip.width() / 14.0) as usize {
            for j in 0..(strip.height() / 10.0) as usize {
                let p = strip.min + Vec2::new(7.0 + 14.0 * i as f32, 5.0 + 10.0 * j as f32);
                w.move_to(p);
                if hovers(&mut w) || hovers(&mut w) {
                    found.push(p);
                }
            }
        }
        assert!(!found.is_empty());
        for &p in found.iter().step_by(5) {
            w.move_to(p);
            w.frame(Vec::new());
            for i in 0..10 {
                assert!(hovers(&mut w), "{horizontal}, {p:?}, frame {i}");
            }
        }
        for edge in Edge::ALL {
            w.tuck(Pane::Scope, edge);
            w.app.tucks().kept[0].size = Some(700.0);
            w.click(w.tab(Pane::Scope));
            w.rest(0.3);
            let r = w.out_rect().shrink(8.0);
            for &p in found.iter().filter(|p| r.contains(**p)) {
                w.move_to(p);
                assert!(!hovers(&mut w), "{edge:?}, {p:?}");
            }
            w.app.put_back(Pane::Scope);
            w.rest(0.3);
        }
    }
}

/// A pane out on a hover stays while it is sized, though the pointer goes
/// past the size it can have.
#[test]
fn a_pane_being_sized_stays_out() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    w.move_to(w.tab(Pane::Scope));
    w.rest(0.5);
    let r = w.out_rect();
    let from = pos2(r.left() + 1.0, r.center().y);
    w.drag(from, pos2(2.0, from.y));
    w.rest(1.0);
    assert_eq!((w.out(), w.held()), (Some(Pane::Scope), false));
}

/// It stays, too, while the pointer rests on its tab.
#[test]
fn a_pane_stays_out_while_its_tab_is_rested_on() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    w.move_to(w.tab(Pane::Scope));
    w.rest(0.5);
    for i in 0..40 {
        w.frame(Vec::new());
        assert_eq!(w.out(), Some(Pane::Scope), "frame {i}");
    }
}

/// A pane just tucked doesn't come out by its new tab landing under the
/// pointer that let it go.
#[test]
fn a_tab_landing_under_the_pointer_stays_in() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    let lands = w.tab(Pane::Scope);
    w.app.put_back(Pane::Scope);
    w.rest(0.2);
    // In a maximized window the pointer stops at the very edge.
    for in_from_edge in [5.0, 3.0, 1.0, 0.5] {
        let from = w.pane_tab(Pane::Scope).0.left_center() + Vec2::new(20.0, 0.0);
        w.drag_drop(from, pos2(w.size.x - in_from_edge, lands.y));
        assert_eq!(w.tucked(), [(Pane::Scope, Edge::Right)]);
        w.rest(1.0);
        assert_eq!(w.out(), None, "{in_from_edge} pt in");
        w.app.put_back(Pane::Scope);
        w.rest(0.2);
    }
}

/// A tucked pane's icon, and its item in the folded Analysis menu, are lit
/// as for one among the others: pressed, they hide its tab.
#[test]
fn a_tucked_panes_icon_hides_its_tab() {
    let mut w = Window::new(none_tucked(), (1000.0, 700.0));
    w.ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    w.tuck(Pane::Scope, Edge::Right);
    w.tuck(Pane::Charts, Edge::Right);
    let icon = (0..100)
        .map(|i| pos2(300.0 + 6.0 * i as f32, 22.0))
        .find(|&p| {
            w.move_to(p);
            w.frame(Vec::new());
            w.text_at("Scope: ").is_some()
        });
    w.click(icon.expect("the Scope's icon"));
    assert_eq!(w.shown(), [Pane::Charts]);
    let menu = w.text_at("Analysis").expect("folded");
    w.click(menu);
    w.rest(0.2);
    let item = w.text_at("Charts").expect("its item");
    w.click(item);
    assert_eq!(w.shown(), []);
}

/// A row makes room for a pane that opens a run in it, but not for one
/// tucked away, which has left it.
#[test]
fn a_tucked_panes_row_keeps_its_height() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    let was = w.places();
    let grow = |w: &mut Window, pane| {
        grow_row(&mut w.app.bench.panes_view.panes.tiles, pane, 600.0);
        w.rest(0.3);
        w.places()
    };
    assert_eq!(grow(&mut w, Pane::Scope), was);
    assert_ne!(grow(&mut w, Pane::Sound), was);
}

/// A click holds the pane out while the pointer works elsewhere; a second
/// puts it away, and it doesn't come out again under the same pointer.
#[test]
fn a_click_holds_a_pane_out_and_another_puts_it_away() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Left);
    w.tuck(Pane::Sound, Edge::Left);
    w.click(w.tab(Pane::Scope));
    assert!(w.held());
    w.off();
    w.rest(2.0);
    assert_eq!(w.out(), Some(Pane::Scope));
    // Another tab rested on doesn't take its place; one clicked does.
    w.move_to(w.tab(Pane::Sound));
    w.rest(1.0);
    assert_eq!(w.out(), Some(Pane::Scope));
    w.click(w.tab(Pane::Sound));
    assert_eq!(w.out(), Some(Pane::Sound));
    w.click(w.tab(Pane::Sound));
    assert_eq!(w.out(), None);
    w.rest(1.0);
    assert_eq!(w.out(), None, "still under the pointer");
    w.off();
    w.move_to(w.tab(Pane::Sound));
    w.rest(0.5);
    assert_eq!(w.out(), Some(Pane::Sound), "rested on afresh");
}

/// A tab hears the pointer up to the window's very edge.
#[test]
fn a_tab_is_reached_at_the_windows_very_edge() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    w.tuck(Pane::Sound, Edge::Left);
    let edges = [
        (Pane::Scope, pos2(w.size.x - 0.5, w.tab(Pane::Scope).y)),
        (Pane::Sound, pos2(0.5, w.tab(Pane::Sound).y)),
    ];
    for (pane, at) in edges {
        w.move_to(at);
        w.rest(0.4);
        assert_eq!((w.out(), w.held()), (Some(pane), false));
        w.click(at);
        assert!(w.held());
        w.click(at);
        w.off();
        w.rest(0.6);
    }
}

/// A drag over the panes that passes over a tab opens nothing.
#[test]
fn a_drag_over_a_tab_opens_nothing() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    let tab = w.tab(Pane::Scope);
    w.drag(tab - Vec2::new(300.0, 0.0), tab);
    w.rest(1.0);
    assert_eq!(w.out(), None);
    w.button(tab, false);
    // Nor does one that began on it.
    w.off();
    w.move_to(tab);
    w.button(tab, true);
    w.rest(1.0);
    assert_eq!(w.out(), None);
}

/// The – tucks a pane at the edge nearest it: one across the whole width,
/// and one behind another tab, at the bottom, and one at a side there. The
/// pin puts each back where it was.
#[test]
fn the_dash_tucks_to_the_nearest_edge_and_the_pin_puts_back() {
    let mut w = Window::at_start();
    for pane in [Pane::Strip, Pane::Scope] {
        let (places, tab) = (w.places(), w.pane_tab(pane).0);
        w.tuck_by_dash(pane);
        assert_eq!(w.tucked(), [(pane, Edge::Bottom)]);
        assert!(w.places().iter().all(|(p, _)| *p != pane));
        w.click(w.tab(pane));
        w.rest(0.2);
        let out = w.out_rect();
        // The pin, at the top right.
        w.click(out.right_top() + Vec2::new(-19.0, 14.0));
        assert_eq!((w.tucked(), w.out()), (vec![], None));
        w.rest(0.2);
        assert_eq!(w.pane_tab(pane).0, tab);
        let back = w.places();
        assert!(back.iter().any(|(p, _)| *p == pane), "in front: {back:?}");
        // The Scope comes to the front of its tabs; the rows are as they
        // were.
        let rects = |p: &[(Pane, Rect)]| p.iter().map(|(_, r)| *r).collect::<Vec<_>>();
        assert_eq!(rects(&back).len(), rects(&places).len());
        for r in rects(&back) {
            assert!(rects(&places).contains(&r), "{r:?} in {places:?}");
        }
    }
    // Side by side.
    w.app.relayout(false);
    w.rest(0.2);
    w.tuck_by_dash(Pane::Strip);
    w.app.put_back(Pane::Strip);
    w.rest(0.2);
    w.tuck_by_dash(Pane::Sound);
    assert_eq!(w.tucked(), [(Pane::Sound, Edge::Right)]);
}

#[test]
fn the_nearest_edge() {
    let room = Rect::from_min_max(pos2(12.0, 200.0), pos2(1012.0, 700.0));
    let near = |x: [f32; 2], y: [f32; 2]| {
        Edge::nearest(Rect::from_x_y_ranges(x[0]..=x[1], y[0]..=y[1]), room)
    };
    assert_eq!(near([12.0, 1012.0], [200.0, 400.0]), Edge::Bottom);
    assert_eq!(near([12.0, 500.0], [200.0, 700.0]), Edge::Left);
    assert_eq!(near([508.0, 1012.0], [408.0, 700.0]), Edge::Right);
    assert_eq!(near([300.0, 700.0], [408.0, 700.0]), Edge::Bottom);
    assert_eq!(near([200.0, 900.0], [200.0, 300.0]), Edge::Right);
}

/// A pane's tab let go on an edge is tucked there, its place among the
/// panes kept; a tab let go on another edge moves there; one let go
/// anywhere else stays.
#[test]
fn a_tab_dragged_to_an_edge_is_tucked_there() {
    let mut w = Window::at_start();
    let places = w.places();
    let (left, right) = (Pos2::new(5.0, 500.0), Pos2::new(1275.0, 500.0));
    let from = w.pane_tab(Pane::Strip).0.left_center() + Vec2::new(20.0, 0.0);
    w.drag_drop(from, left);
    assert_eq!(w.tucked(), [(Pane::Strip, Edge::Left)]);
    let k = &mut w.app.bench.panes_view.tucks.kept[0];
    k.size = Some(333.0);
    w.drag_drop(w.tab(Pane::Strip), right);
    assert_eq!(w.tucked(), [(Pane::Strip, Edge::Right)]);
    let size = |w: &Window| w.app.bench.panes_view.tucks.kept[0].size;
    assert_eq!(size(&w), Some(333.0), "a width at either side");
    w.drag_drop(w.tab(Pane::Strip), Pos2::new(640.0, 500.0));
    assert_eq!(w.tucked(), [(Pane::Strip, Edge::Right)]);
    w.drag_drop(w.tab(Pane::Strip), Pos2::new(640.0, 815.0));
    assert_eq!(w.tucked(), [(Pane::Strip, Edge::Bottom)]);
    assert_eq!(size(&w), None, "no height from a width");
    assert_eq!(w.out(), None, "a drag is no click");
    w.app.put_back(Pane::Strip);
    w.rest(0.2);
    assert_eq!(w.places(), places);
}

/// A tab dragged on past the window tucks at the edge it went past.
#[test]
fn a_tab_let_go_past_the_window_is_tucked() {
    let past = [
        (Edge::Left, pos2(-60.0, 500.0)),
        (Edge::Right, pos2(1340.0, 500.0)),
        (Edge::Bottom, pos2(640.0, 900.0)),
    ];
    for (edge, to) in past {
        let mut w = Window::at_start();
        let from = w.pane_tab(Pane::Strip).0.left_center() + Vec2::new(20.0, 0.0);
        w.drag(from, to);
        // Systems say the pointer left the window as it is dragged out.
        w.frame(vec![Event::PointerGone]);
        w.button(to, false);
        w.frame(Vec::new());
        assert_eq!(w.tucked(), [(Pane::Strip, edge)]);
    }
}

/// Export… in a pane out on a hover saves it, though the pane went back
/// while its file was named.
#[test]
fn a_pane_gone_back_comes_out_to_be_saved() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    w.move_to(w.tab(Pane::Scope));
    w.rest(0.5);
    w.frame(vec![Event::PointerGone]);
    w.rest(1.0);
    assert_eq!(w.out(), None);
    let dir = std::env::temp_dir().join(format!("otg-tucked-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("tucked.svg");
    w.app.export_to(Pane::Scope, file.clone());
    w.rest(0.3);
    assert!(file.exists());
    w.rest(0.5);
    assert_eq!(w.out(), None, "back again once saved");
    // A picture waits for the screen: the pane stays for it.
    w.app.export_to(Pane::Scope, dir.join("tucked.png"));
    w.rest(1.0);
    assert_eq!(w.out(), Some(Pane::Scope));
    let _ = std::fs::remove_dir_all(dir);
}

/// A tab let go just inside the panes' edge docks there, as before.
#[test]
fn a_tab_let_go_inside_the_edge_docks() {
    let mut w = Window::at_start();
    let from = w.pane_tab(Pane::Scope).0.left_center() + Vec2::new(20.0, 0.0);
    w.drag_drop(from, pos2(1280.0 - BENCH_MARGIN - 5.0, 330.0));
    w.rest(0.2);
    assert_eq!(w.tucked(), []);
    let at = |w: &Window, pane| w.places().into_iter().find(|p| p.0 == pane).unwrap().1;
    assert!(at(&w, Pane::Scope).left() > at(&w, Pane::Strip).right());
}

/// Esc is the E-STOP's alone: a pane held out stays out, and one dragged to
/// an edge is let go of where it was.
#[test]
fn esc_neither_closes_nor_tucks_a_pane() {
    let esc = |pressed| Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    w.click(w.tab(Pane::Scope));
    w.frame(vec![esc(true)]);
    w.frame(vec![esc(false)]);
    w.rest(0.5);
    assert_eq!((w.out(), w.held()), (Some(Pane::Scope), true));
    w.click(w.tab(Pane::Scope));
    let from = w.pane_tab(Pane::Strip).0.left_center() + Vec2::new(20.0, 0.0);
    for from in [from, w.tab(Pane::Scope)] {
        w.drag(from, Pos2::new(5.0, 500.0));
        w.frame(vec![esc(true)]);
        w.frame(vec![esc(false)]);
        assert_eq!(w.tucked(), [(Pane::Scope, Edge::Right)]);
        w.button(Pos2::new(5.0, 500.0), false);
        w.rest(0.1);
    }
}

/// A tucked pane counts as shown: its icon and its View item hide its tab
/// and bring it back, not the pane among the others.
#[test]
fn a_tucked_pane_is_hidden_and_shown_as_a_tab() {
    use menus::MenuCommand;
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    let scope = MenuCommand::Pane(Pane::Scope);
    assert!(w.app.menu_checked(scope));
    w.click(w.tab(Pane::Scope));
    let ctx = w.ctx.clone();
    w.app.run_menu_command(&ctx, scope);
    assert!(!w.app.menu_checked(scope));
    assert_eq!(w.out(), None);
    w.rest(0.1);
    let full = w.app.bench.panes_view.tucks.room(Rect::EVERYTHING);
    assert_eq!(full, Rect::EVERYTHING, "no strip for no tab");
    w.app.run_menu_command(&ctx, scope);
    w.rest(0.1);
    assert!(w.app.menu_checked(scope));
    assert_eq!(
        (w.tucked(), w.out()),
        (vec![(Pane::Scope, Edge::Right)], None)
    );
    assert!(w.places().iter().all(|(p, _)| *p != Pane::Scope));
    w.app.run_menu_command(&ctx, MenuCommand::ResetPanes);
    assert_eq!(w.tucked(), [(Pane::Notes, Edge::Right)], "as at the start");
    assert!(pane_visible(
        &w.app.bench.panes_view.panes.tiles,
        Pane::Scope
    ));
}

/// A drag of a pane's inner edge sizes it, no less than a pane's least and
/// never over all the others; it comes out at that size after a restart,
/// each station's own.
#[test]
fn a_pane_out_keeps_the_size_it_is_dragged_to() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Right);
    w.click(w.tab(Pane::Scope));
    w.rest(0.2);
    let first = w.out_rect();
    let room = w.app.bench.panes_view.tucks.room(Rect::from_min_max(
        pos2(BENCH_MARGIN, first.top()),
        pos2(1280.0 - BENCH_MARGIN, 700.0),
    ));
    assert!(
        (first.width() - 0.4 * room.width()).abs() < 1.0,
        "{first:?}"
    );
    let to = |w: &mut Window, x: f32| {
        let r = w.out_rect();
        w.drag_drop(r.left_center(), pos2(x, r.center().y));
        w.rest(0.1);
        assert!((w.out_rect().right() - first.right()).abs() < 1.0);
        w.out_rect().width()
    };
    assert!((to(&mut w, 1279.0) - MIN_PANE_W).abs() < 1.0);
    assert!(to(&mut w, 0.0) < room.width() - 30.0);
    let wide = to(&mut w, first.right() - 600.0);
    assert!((wide - 600.0).abs() < 2.0, "{wide}");
    let kept = w.app.settings();
    let kept = serde_json::to_string(&kept).unwrap();
    let kept: Settings = serde_json::from_str(&kept).unwrap();
    let mut app = none_tucked();
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.bench.panes_view.restore(kept.view);
    let mut w = Window::new(app, (1280.0, 820.0));
    w.click(w.tab(Pane::Scope));
    w.rest(0.2);
    assert!((w.out_rect().width() - wide).abs() < 1.0);
    let other = w.app.with_bench(1, |a| a.bench.panes_view.tucks.kept());
    assert_eq!(other, Some(vec![]));
}

/// Up from the bottom, the height is dragged.
#[test]
fn a_pane_at_the_bottom_is_dragged_by_its_top_edge() {
    let mut w = Window::at_start();
    w.tuck(Pane::Scope, Edge::Bottom);
    w.click(w.tab(Pane::Scope));
    w.rest(0.2);
    let was = w.out_rect();
    w.drag_drop(was.center_top(), was.center_top() - Vec2::new(0.0, 60.0));
    w.rest(0.1);
    let now = w.out_rect();
    assert!(
        (now.height() - was.height() - 60.0).abs() < 2.0,
        "{was:?} {now:?}"
    );
    assert!((now.bottom() - was.bottom()).abs() < 1.0);
}

/// A menu opened from a pane out on a hover keeps it out, and so does a
/// field in it with a half-typed value, until the field is left.
#[test]
fn a_menu_or_a_typed_field_keeps_a_pane_out() {
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut w = Window::new(app, (2560.0, 1440.0));
    w.tuck(Pane::PositionsTest, Edge::Left);
    // Wide enough that none of its toolbar folds away.
    w.app.tucks().kept[0].size = Some(1500.0);
    let come_out = |w: &mut Window| {
        w.off();
        w.rest(0.6);
        w.move_to(w.tab(Pane::PositionsTest));
        w.rest(0.5);
        assert_eq!((w.out(), w.held()), (Some(Pane::PositionsTest), false));
    };
    come_out(&mut w);
    let menu = egui::Id::new("a menu");
    egui::Popup::open_id(&w.ctx, menu);
    w.off();
    for _ in 0..20 {
        egui::Popup::open_id(&w.ctx, menu);
        w.frame(Vec::new());
    }
    assert_eq!(w.out(), Some(Pane::PositionsTest));
    egui::Popup::close_id(&w.ctx, menu);
    w.rest(0.6);
    assert_eq!(w.out(), None);
    // Its Settle's field: a click starts typing in it.
    come_out(&mut w);
    let r = w.out_rect();
    let settle = crate::fields::duration(w.app.bench.session.settle_len());
    let out = w.frame(Vec::new());
    let at = (out.shapes.iter()).find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == settle && r.contains(t.pos) => {
            Some(t.visual_bounding_rect().center())
        }
        _ => None,
    });
    w.click(at.expect("Settle's field"));
    assert!(w.ctx.wants_keyboard_input());
    w.off();
    w.rest(2.0);
    assert_eq!(w.out(), Some(Pane::PositionsTest));
    let elsewhere = Pos2::new(w.size.x / 2.0, 100.0);
    w.click(elsewhere);
    w.rest(0.6);
    assert_eq!(w.out(), None);
}

/// A tucked pane is not drawn until it is out, so it does no work: a long
/// take's run isn't read for a tucked Power Reserve.
#[test]
fn a_tucked_pane_does_no_work_until_it_is_out() {
    let mut w = Window::new(synthetic(122.0, 5.0), (1280.0, 820.0));
    w.app.show_pane(Pane::PowerReserve, true);
    w.tuck(Pane::PowerReserve, Edge::Right);
    let shown = |w: &mut Window| {
        w.app.bench.panes_view.results_rects[1] = None;
        w.rest(0.2);
        w.app.bench.panes_view.results_rects[1].is_some()
    };
    assert!(!shown(&mut w));
    assert!(!w.app.bench.panes_view.draws(Pane::PowerReserve));
    w.click(w.tab(Pane::PowerReserve));
    assert!(shown(&mut w));
    assert!(w.app.bench.panes_view.draws(Pane::PowerReserve));
}

/// A press that brings a pane forward holds a tucked one out.
#[test]
fn a_pane_brought_forward_is_held_out() {
    let mut w = Window::at_start();
    w.tuck(Pane::PositionsTest, Edge::Right);
    w.app.show_pane(Pane::PositionsTest, false);
    w.app.new_take(NewTake::Positions, true);
    assert_eq!((w.out(), w.held()), (Some(Pane::PositionsTest), true));
}

/// The names step down to icons where an edge is too short for them, and
/// every tab stays on its edge however many there are.
#[test]
fn tabs_step_down_to_icons_and_stay_on_their_edge() {
    let mut w = Window::new(
        TimegrapherApp::with_devices(Vec::new(), None),
        (800.0, 600.0),
    );
    let named = |w: &mut Window| {
        let out = w.frame(Vec::new());
        let texts = crate::app::tests::painted_text(&out);
        texts.lines().any(|t| t == "Scope")
    };
    w.tuck(Pane::Scope, Edge::Right);
    assert!(named(&mut w));
    for pane in Pane::ALL.into_iter().filter(|p| *p != Pane::Watch) {
        w.tuck(pane, Edge::Right);
    }
    let rects: Vec<Rect> = (w.tucked().iter())
        .map(|(p, _)| egui::Id::new(("tucked tab", *p)))
        .map(|id| w.ctx.read_response(id).unwrap().rect)
        .collect();
    assert!(rects.len() > 15);
    for (a, b) in rects.iter().zip(&rects[1..]) {
        assert!(b.top() > a.bottom());
    }
    let bottom = rects.last().unwrap().bottom();
    assert!(bottom <= 600.0 - BENCH_MARGIN, "{bottom}");
    let texts = crate::app::tests::painted_text(&w.frame(Vec::new()));
    assert!(texts.contains(ALL_TUCKED), "{texts:?}");
}

/// With tabs only at a side, the Tick Tock Profile still has room to draw
/// at the least window.
#[test]
fn side_tabs_leave_the_profile_room_at_800_by_600() {
    let mut w = Window::new(synthetic(122.0, 5.0), (800.0, 600.0));
    w.tuck(Pane::Scope, Edge::Right);
    w.rest(0.3);
    assert!(!w.app.bench.panes_view.panes_short.contains(&Pane::Sound));
}

#[path = "edge_dock_tests.rs"]
mod edge_dock;

/// Notes starts tucked on the right: at the first start, after Reset
/// Panes, and in a layout from a build without it, whose own tucked panes
/// stay (#4832). Put away since, it stays away.
#[test]
fn notes_starts_tucked_on_the_right() {
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut w = Window::new(app, (1000.0, 700.0));
    assert_eq!(w.tucked(), [(Pane::Notes, Edge::Right)]);
    assert!(w.tab(Pane::Notes).x > 960.0);
    w.click(w.tab(Pane::Notes));
    w.rest(0.2);
    assert_eq!(w.out(), Some(Pane::Notes));
    w.app.show_pane(Pane::Notes, false);
    let restored = |view: crate::settings::PaneSettings| {
        let mut v = pane_view::PaneView::default();
        v.restore(view);
        let kept = v.tucks.kept();
        (kept.iter().map(|t| (t.pane, t.shown))).collect::<Vec<_>>()
    };
    assert_eq!(restored(w.app.settings().view), [(Pane::Notes, false)]);
    // From before it: Scope tucked, and no Notes anywhere.
    let mut old = none_tucked();
    old.tuck(Pane::Scope, Edge::Bottom);
    let mut view = old.settings().view;
    let tree = view.panes.as_mut().unwrap();
    let notes = tree.tiles.find_pane(&Pane::Notes).unwrap();
    tree.remove_recursively(notes);
    assert_eq!(restored(view), [(Pane::Scope, true), (Pane::Notes, true)]);
    // A layout with Notes docked that says nothing of the edges keeps it.
    let mut docked = none_tucked();
    docked.show_pane(Pane::Notes, true);
    let mut json = serde_json::to_value(docked.settings()).unwrap();
    json.as_object_mut()
        .unwrap()
        .remove("panes_tucked")
        .unwrap();
    let kept: Settings = serde_json::from_value(json).unwrap();
    assert_eq!(restored(kept.view), []);
}
