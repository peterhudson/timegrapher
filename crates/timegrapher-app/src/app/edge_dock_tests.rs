//! A pane let go just inside an edge of the panes takes that side (#4803),
//! dragged through the window as a hand would.

use super::*;
use crate::app::{dock::drop_marks, edge_dock::band};
use egui_tiles::{Container, Tile};

/// The sizes the layout is looked at: wide, and the narrow windows.
const SIZES: [(f32, f32); 3] = [(2560.0, 1440.0), (1000.0, 700.0), (800.0, 600.0)];

impl Window {
    fn showing(size: (f32, f32), panes: &[Pane]) -> Window {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        for &p in panes {
            app.show_pane(p, true);
        }
        let mut w = Window::new(app, size);
        w.rest(0.3);
        w
    }

    /// All the panes' room.
    fn room(&self) -> Rect {
        let panes = &self.app.bench.panes_view.panes;
        panes.tiles.rect(panes.root().unwrap()).unwrap()
    }

    /// The tab row holding `pane`: its panes on show, and its place.
    fn row(&self, pane: Pane) -> (Vec<Pane>, Rect) {
        let tiles = &self.app.bench.panes_view.panes.tiles;
        let row = tiles.parent_of(self.tile(pane).unwrap()).unwrap();
        let Some(Tile::Container(Container::Tabs(t))) = tiles.get(row) else {
            panic!("{pane:?} is in no tab row");
        };
        let shown = t.children.iter().filter(|&&c| tiles.is_visible(c));
        let panes = shown.map(|c| *tiles.get_pane(c).expect("only panes in a tab row"));
        (panes.collect(), tiles.rect(row).unwrap())
    }

    /// Every tab row holds panes alone, and no pane is lost.
    fn is_whole(&self) -> bool {
        let panes = &self.app.bench.panes_view.panes;
        let only_panes = |t: &Tile<Pane>| match t {
            Tile::Container(Container::Tabs(t)) => {
                (t.children.iter()).all(|c| panes.tiles.get_pane(c).is_some())
            }
            _ => true,
        };
        panes.tiles.tiles().all(only_panes) && layout_is_whole(panes)
    }

    fn grab(&self, pane: Pane) -> Pos2 {
        self.pane_tab(pane).0.left_center() + Vec2::new(12.0, 0.0)
    }

    /// The one place marked for the drop.
    fn mark(&mut self) -> Option<Rect> {
        let fill = drop_marks(&self.ctx.style().visuals).1;
        let out = self.frame(Vec::new());
        let mut marks = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill == fill => Some(r.rect),
            _ => None,
        });
        let mark = marks.next();
        assert_eq!(marks.next(), None, "one mark");
        mark
    }

    /// `pane` dragged to `to` and let go: where it was marked to land.
    fn dock(&mut self, pane: Pane, to: Pos2) -> Option<Rect> {
        self.drag(self.grab(pane), to);
        let mark = self.mark();
        self.button(to, false);
        self.rest(0.5);
        mark
    }
}

fn near(a: Rect, b: Rect) -> bool {
    (a.min - b.min).length() < 1.5 && (a.max - b.max).length() < 1.5
}

/// `at` of the way along `edge`, `deep` points in from it, below any tab
/// row at the top.
fn along(room: Rect, edge: Edge, at: f32, deep: f32) -> Pos2 {
    let y = egui::lerp(room.top() + 60.0..=room.bottom() - 1.0, at);
    match edge {
        Edge::Left => pos2(room.left() + deep, y),
        Edge::Right => pos2(room.right() - deep, y),
        Edge::Bottom => pos2(
            egui::lerp(room.left() + 50.0..=room.right() - 50.0, at),
            room.bottom() - deep,
        ),
    }
}

/// Whether `p` is over a tab row.
fn over_a_row(w: &Window, p: Pos2) -> bool {
    Pane::ALL.into_iter().any(|pane| {
        let tiles = &w.app.bench.panes_view.panes.tiles;
        w.tile(pane).and_then(|id| tiles.rect(id)).is_some() && {
            let r = w.row(pane).1;
            r.contains(p) && p.y <= r.top() + TAB_BAR_H
        }
    })
}

/// Let go anywhere along an edge, a pane takes that whole side: a third of
/// the room, no less than its least, just where the mark was. So does a
/// pane from a tab row and one alone in its row, at every size.
#[test]
fn a_pane_let_go_inside_an_edge_takes_that_side() {
    for size in SIZES {
        // Charts shares a tab row; the Paper Strip has its own.
        for pane in [Pane::Charts, Pane::Strip] {
            for edge in Edge::ALL {
                let mut landed = Vec::new();
                for (at, deep) in [
                    (0.0, 2.0),
                    (0.3, 38.0),
                    (0.5, 20.0),
                    (0.75, 5.0),
                    (1.0, 38.0),
                ] {
                    let mut w = Window::showing(size, &[Pane::Charts]);
                    let room = w.room();
                    let to = along(room, edge, at, deep);
                    if over_a_row(&w, to) {
                        continue;
                    }
                    let case = format!("{size:?}, {pane:?}, {edge:?}, {at}, {deep}");
                    let mark = w.dock(pane, to).expect("marked");
                    let r = w.row(pane).1;
                    assert!(near(mark, r), "{case}: marked {mark:?}, landed {r:?}");
                    assert_eq!(w.tucked(), [], "{case}");
                    assert_eq!(w.row(pane).0, [pane], "{case}: alone");
                    assert!(w.is_whole(), "{case}");
                    let (part, all) = match edge.at_side() {
                        true => (r.width(), room.width()),
                        false => (r.height(), room.height()),
                    };
                    assert!(near(edge.out(room, part), r), "{case}: {r:?}");
                    if edge.at_side() {
                        let third = (all / 3.0).max(MIN_PANE_W);
                        assert!((part - third).abs() < 1.5, "{case}: {part}");
                    } else if size.0 > 2000.0 {
                        assert!((part - all / 3.0).abs() < 1.5, "{case}: {part}");
                    }
                    landed.push(r);
                }
                assert!(landed.len() >= 3, "{size:?}, {edge:?}");
                assert!(landed.iter().all(|&r| near(r, landed[0])), "{landed:?}");
            }
        }
    }
}

/// Deeper in than the band, and along the top, egui_tiles finds the place
/// as before.
#[test]
fn past_the_band_a_drop_is_as_before() {
    let mut w = Window::showing((2560.0, 1440.0), &[Pane::Charts]);
    let (room, strip) = (w.room(), w.row(Pane::Strip).1);
    let to = pos2(room.right() - 60.0, strip.center().y);
    w.dock(Pane::Charts, to);
    let r = w.row(Pane::Charts).1;
    assert!(
        r.bottom() < room.bottom() - 100.0,
        "beside the strip: {r:?}"
    );
    // Nor over the cards above the panes.
    for p in [pos2(room.center().x, 1.0), pos2(5.0, 1.0), pos2(5.0, -5.0)] {
        let p = pos2(room.left() + p.x, room.top() + p.y);
        assert_eq!(
            band(p, room).is_some(),
            p.x < room.center().x && p.y > room.top()
        );
    }
}

/// A side taken already: the next pane goes outside it, and the panes there
/// keep their sizes to one another.
#[test]
fn a_second_pane_goes_outside_the_first() {
    for (edge, size) in Edge::ALL.into_iter().flat_map(|e| SIZES.map(|s| (e, s))) {
        let mut w = Window::showing(size, &[Pane::Charts, Pane::Distributions]);
        let to = |w: &Window| along(w.room(), edge, 0.5, 5.0);
        w.dock(Pane::Charts, to(&w));
        let mark = w.dock(Pane::Distributions, to(&w)).unwrap();
        let (first, second) = (w.row(Pane::Charts).1, w.row(Pane::Distributions).1);
        assert!(
            near(mark, second),
            "{size:?}, {edge:?}: {mark:?}, {second:?}"
        );
        assert!(edge.depth(second.center(), w.room()) < edge.depth(first.center(), w.room()));
        match edge.at_side() {
            true => assert!((first.height() - second.height()).abs() < 1.0),
            false => assert!((first.width() - second.width()).abs() < 1.0),
        }
        assert!(w.is_whole());
    }
}

/// The only pane on show stays as it was, and nothing is marked.
#[test]
fn the_only_pane_on_show_stays() {
    for edge in Edge::ALL {
        let mut w = Window::at_start();
        for p in Pane::ALL {
            w.app.show_pane(p, p == Pane::Strip);
        }
        w.rest(0.3);
        let was = format!("{:?}", w.app.bench.panes_view.panes.tiles);
        let to = along(w.room(), edge, 0.5, 5.0);
        assert_eq!(w.dock(Pane::Strip, to), None);
        assert_eq!(format!("{:?}", w.app.bench.panes_view.panes.tiles), was);
        assert_eq!(w.tucked(), []);
    }
}

/// Over a tab row at the window's side the row wins: first at the left,
/// last at the right, where the row's tabs don't reach. On the edge itself
/// the pane is tucked.
#[test]
fn a_tab_row_at_the_side_takes_the_tab() {
    for size in SIZES {
        let row_at = |w: &Window, right: bool| {
            let r = w.row(Pane::Strip).1;
            let x = if right {
                r.right() - 5.0
            } else {
                r.left() + 5.0
            };
            pos2(x, r.top() + TAB_BAR_H / 2.0)
        };
        let mut w = Window::showing(size, &[Pane::Charts]);
        let mark = w.dock(Pane::Charts, row_at(&w, false)).unwrap();
        assert!(mark.height() <= TAB_BAR_H, "{mark:?}");
        assert_eq!(w.row(Pane::Strip).0, [Pane::Charts, Pane::Strip]);
        // Last, from the same row, and shown.
        let last = w.pane_tab(Pane::Strip).0;
        let mark = w.dock(Pane::Charts, row_at(&w, true)).unwrap();
        assert_eq!(w.row(Pane::Strip).0, [Pane::Strip, Pane::Charts]);
        assert!(
            (mark.left() - last.right()).abs() < 1.5,
            "{mark:?}, {last:?}"
        );
        assert!(w.places().iter().any(|p| p.0 == Pane::Charts));
        assert!(w.is_whole());
        // Let go where it was taken hold of, it stays.
        let at = w.grab(Pane::Strip);
        w.dock(Pane::Strip, at + Vec2::new(8.0, 0.0));
        assert_eq!(w.row(Pane::Strip).0, [Pane::Strip, Pane::Charts]);
        // Past the panes: tucked.
        let past = pos2(w.size.x - 3.0, w.room().center().y);
        w.dock(Pane::Charts, past);
        assert_eq!(w.tucked(), [(Pane::Charts, Edge::Right)]);
    }
}

/// A hidden tab of the row takes no room in the mark: past the last tab on
/// show is where the pane lands.
#[test]
fn a_hidden_tab_leaves_no_gap_in_the_rows_mark() {
    let mut w = Window::showing((1280.0, 820.0), &[Pane::Charts, Pane::Distributions]);
    let end = |w: &Window| {
        let r = w.row(Pane::Strip).1;
        pos2(r.right() - 5.0, r.top() + TAB_BAR_H / 2.0)
    };
    w.dock(Pane::Distributions, end(&w));
    assert_eq!(w.row(Pane::Strip).0, [Pane::Strip, Pane::Distributions]);
    w.app.show_pane(Pane::Distributions, false);
    w.rest(0.3);
    let last = w.pane_tab(Pane::Strip).0;
    let mark = w.dock(Pane::Charts, end(&w)).unwrap();
    assert!(
        (mark.left() - last.right()).abs() < 1.5,
        "{mark:?}, {last:?}"
    );
    assert_eq!(w.row(Pane::Strip).0, [Pane::Strip, Pane::Charts]);
}

/// A whole row let go on another's bar at the side joins it, each of its
/// panes a tab, in order: first at the left, last at the right.
#[test]
fn a_whole_row_joins_the_row_at_the_side() {
    for right in [false, true] {
        let mut w = Window::showing((1280.0, 820.0), &[Pane::Charts]);
        let (mut all, row) = w.row(Pane::Charts);
        let onto = w.row(Pane::Strip).1;
        let x = if right {
            onto.right() - 5.0
        } else {
            onto.left() + 5.0
        };
        let from = pos2(row.right() - 60.0, row.top() + 12.0);
        w.drag_drop(from, pos2(x, onto.top() + 12.0));
        w.rest(0.5);
        all.insert(if right { 0 } else { all.len() }, Pane::Strip);
        assert_eq!(w.row(Pane::Strip).0, all);
        assert!(w.is_whole());
    }
}

/// With tabs tucked at an edge, its band is inside them.
#[test]
fn the_band_is_inside_the_tucked_tabs() {
    let mut w = Window::showing((1280.0, 820.0), &[Pane::Charts]);
    w.tuck(Pane::Scope, Edge::Right);
    let room = w.room();
    let to = pos2(room.right() - 2.0, room.center().y);
    let mark = w.dock(Pane::Charts, to).unwrap();
    assert_eq!(w.tucked(), [(Pane::Scope, Edge::Right)]);
    assert!(near(mark, w.row(Pane::Charts).1));
    assert_eq!(mark.right(), room.right());
}

/// Esc lets go of a pane over the band: it stays where it was.
#[test]
fn esc_over_the_band_leaves_the_panes() {
    let mut w = Window::showing((1280.0, 820.0), &[Pane::Charts]);
    let was = w.places();
    let to = along(w.room(), Edge::Right, 0.5, 5.0);
    w.drag(w.grab(Pane::Charts), to);
    assert!(w.mark().is_some());
    w.frame(vec![Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    w.button(to, false);
    w.rest(0.3);
    assert_eq!(w.places(), was);
}

/// Where a third would take the others under their least, it takes what
/// they can spare.
#[test]
fn the_others_keep_their_least() {
    let added = [Pane::Charts, Pane::Distributions, Pane::Isochronism];
    let mut w = Window::showing((1060.0, 700.0), &added);
    for pane in added {
        let mark = w.dock(pane, along(w.room(), Edge::Right, 0.5, 5.0));
        assert!(near(mark.unwrap(), w.row(pane).1), "{pane:?}");
    }
    for (pane, _) in w.places() {
        let wide = w.row(pane).1.width();
        assert!(wide > MIN_PANE_W - 1.0, "{pane:?}: {wide}");
    }
    assert!(w.row(Pane::Isochronism).1.width() < w.room().width() / 3.0 - 10.0);
}

/// A column of panes inside a row counts for all of its panes when another
/// joins: along the bottom of a short window the Paper Strip keeps its
/// least before the others, as it does with no row round it (Walter 305 on
/// #4821).
#[test]
fn the_strip_keeps_its_least_inside_a_row() {
    for (size, hide) in [
        ((800.0, 600.0), true),
        ((800.0, 600.0), false),
        ((1000.0, 700.0), true),
        ((1000.0, 900.0), false),
    ] {
        let mut app = synthetic(122.0, 5.0);
        app.show_pane(Pane::Charts, true);
        let mut w = Window::new(app, size);
        w.dock(Pane::Scope, along(w.room(), Edge::Right, 0.5, 5.0));
        w.app.show_pane(Pane::Scope, !hide);
        w.rest(0.3);
        let mark = w.dock(Pane::Charts, along(w.room(), Edge::Bottom, 0.4, 5.0));
        assert!(near(mark.unwrap(), w.row(Pane::Charts).1));
        let least = |p: Pane| least(&w, p);
        let tall = |p: Pane| w.row(p).1.height();
        let case = format!("{size:?}, {hide}");
        assert!(tall(Pane::Strip) > least(Pane::Strip) - 1.0, "{case}");
        let all = [Pane::Strip, Pane::Sound, Pane::Charts];
        if all.map(least).iter().sum::<f32>() + 16.0 <= w.room().height() {
            for p in all {
                assert!(tall(p) > least(p) - 1.0, "{case}: {p:?}, {}", tall(p));
            }
        }
    }
}

/// A row inside a column inside a row: what each needs adds up both ways.
/// All start as slivers in a window with just enough width for the three
/// side by side.
#[test]
fn leasts_add_up_both_ways() {
    let mut w = Window::new(synthetic(122.0, 5.0), (800.0, 600.0));
    let mut tiles = egui_tiles::Tiles::default();
    let mut row = |p: Pane| {
        let pane = tiles.insert_pane(p);
        tiles.insert_tab_tile(vec![pane])
    };
    let [strip, sound, charts, scope] =
        [Pane::Strip, Pane::Sound, Pane::Charts, Pane::Scope].map(&mut row);
    let inner = tiles.insert_horizontal_tile(vec![strip, sound]);
    let column = tiles.insert_vertical_tile(vec![inner, charts]);
    let root = tiles.insert_horizontal_tile(vec![column, scope]);
    for (line, sliver) in [(inner, sound), (column, inner), (root, column)] {
        if let Some(Tile::Container(Container::Linear(l))) = tiles.get_mut(line) {
            l.shares.set_share(sliver, 0.01);
        }
    }
    w.app.bench.panes_view.panes = egui_tiles::Tree::new("panes", root, tiles);
    w.rest(0.5);
    for p in [Pane::Strip, Pane::Sound, Pane::Scope] {
        let wide = w.row(p).1.width();
        assert!(wide > MIN_PANE_W - 1.0, "{p:?}: {wide}");
    }
    let (tall, need) = (w.row(Pane::Strip).1.height(), least(&w, Pane::Strip));
    assert!(tall > need - 1.0, "{tall} of {need}");
}

/// The Paper Strip over the Tick Tock Profile, beside Scope, all over
/// `below`, in a window of `size`; with a take on show.
fn strip_in_a_nested_column(size: (f32, f32), below: &[Pane]) -> Window {
    let mut w = Window::new(synthetic(122.0, 5.0), size);
    let mut tiles = egui_tiles::Tiles::default();
    let mut row = |p: Pane| {
        let pane = tiles.insert_pane(p);
        tiles.insert_tab_tile(vec![pane])
    };
    let [strip, sound, scope] = [Pane::Strip, Pane::Sound, Pane::Scope].map(&mut row);
    let below: Vec<_> = below.iter().map(|&p| row(p)).collect();
    let column = tiles.insert_vertical_tile(vec![strip, sound]);
    let beside = tiles.insert_horizontal_tile(vec![column, scope]);
    let root = tiles.insert_vertical_tile([vec![beside], below].concat());
    w.app.bench.panes_view.panes = egui_tiles::Tree::new("panes", root, tiles);
    w.rest(0.5);
    w
}

/// What `p` needs, its tab bar with it.
fn least(w: &Window, p: Pane) -> f32 {
    let need = &w.app.bench.panes_view.pane_need;
    need.get(&p).map_or(0.0, |h| h + TAB_BAR_H).max(MIN_PANE_H)
}

/// The Paper Strip's part is kept first from outside its column too, where
/// a share in proportion would leave the column too little for it.
#[test]
fn the_strip_is_kept_first_through_the_lines_round_it() {
    let w = strip_in_a_nested_column((800.0, 600.0), &[Pane::Charts, Pane::Distributions]);
    let (tall, need) = (w.row(Pane::Strip).1.height(), least(&w, Pane::Strip));
    assert!(tall > need - 1.0, "{tall} of {need}");
}

/// A hidden pane of a column inside a row asks for no room there.
#[test]
fn a_hidden_pane_in_a_nested_column_takes_no_room() {
    let mut w = strip_in_a_nested_column((800.0, 640.0), &[Pane::Charts]);
    w.app.show_pane(Pane::Sound, false);
    w.rest(0.5);
    for p in [Pane::Strip, Pane::Charts] {
        let (tall, need) = (w.row(p).1.height(), least(&w, p));
        assert!(tall > need - 1.0, "{p:?}: {tall} of {need}");
    }
}

/// A row that takes the place of the one a pane left is a line of its own:
/// the pane joins it, and still lands on its mark.
#[test]
fn a_pane_that_leaves_one_row_joins_its_panes() {
    let mut w = Window::showing((1000.0, 700.0), &[Pane::Charts]);
    let r = w.row(Pane::Sound).1;
    w.dock(Pane::Charts, pos2(r.right() - 60.0, r.center().y));
    assert_eq!(w.row(Pane::Charts).1.top(), w.row(Pane::Sound).1.top());
    let mark = w.dock(Pane::Strip, along(w.room(), Edge::Right, 0.5, 5.0));
    let r = w.row(Pane::Strip).1;
    assert!(near(mark.unwrap(), r), "{mark:?}, {r:?}");
    assert!(w.is_whole());
}

/// The last pane on show out of a row that also holds hidden panes leaves
/// no empty row behind, nor room for one in its mark.
#[test]
fn a_row_of_hidden_panes_leaves_no_gap() {
    let mut w = Window::at_start();
    w.app.show_pane(Pane::Scope, false);
    w.rest(0.3);
    assert_eq!(w.row(Pane::Sound).0, [Pane::Sound]);
    let mark = w.dock(Pane::Sound, along(w.room(), Edge::Bottom, 0.5, 5.0));
    let (strip, sound) = (w.row(Pane::Strip).1, w.row(Pane::Sound).1);
    assert!(near(mark.unwrap(), sound), "{mark:?}, {sound:?}");
    let gap = sound.top() - strip.bottom();
    assert!((gap - 8.0).abs() < 1.0, "{strip:?}, {sound:?}");
}

/// A row of panes whose dividers were dragged shares its room out afresh
/// for a pane that joins it at the side: none is left under its least.
#[test]
fn a_dragged_row_makes_room_for_the_pane_that_joins() {
    let mut w = Window::showing((1000.0, 700.0), &[Pane::Charts, Pane::Distributions]);
    let to = |w: &Window| along(w.room(), Edge::Right, 0.5, 5.0);
    w.dock(Pane::Charts, to(&w));
    // The divider beside Charts, dragged to make it wide.
    let line = pos2(w.row(Pane::Charts).1.left() - 4.0, w.room().center().y);
    w.drag_drop(line, line - Vec2::new(300.0, 0.0));
    w.rest(0.3);
    assert!(w.row(Pane::Charts).1.width() > 600.0);
    let mark = w.dock(Pane::Distributions, to(&w)).unwrap();
    assert!(near(mark, w.row(Pane::Distributions).1));
    for (pane, _) in w.places() {
        let wide = w.row(pane).1.width();
        assert!(wide > MIN_PANE_W - 1.0, "{pane:?}: {wide}");
    }
}

/// A whole tab row, dragged by the empty part of its bar, takes a side as
/// one pane does.
#[test]
fn a_whole_row_takes_a_side() {
    let mut w = Window::showing((1280.0, 820.0), &[Pane::Charts]);
    let (held, row) = w.row(Pane::Charts);
    // Let go on its own bar, it stays.
    let from = pos2(row.right() - 12.0, row.top() + 12.0);
    w.drag_drop(from, from - Vec2::new(9.0, 0.0));
    w.rest(0.3);
    assert_eq!(w.row(Pane::Charts), (held.clone(), row));
    let to = along(w.room(), Edge::Left, 0.4, 5.0);
    w.drag(from, to);
    let mark = w.mark().unwrap();
    w.button(to, false);
    w.rest(0.5);
    assert_eq!(w.row(Pane::Charts).0, held);
    assert!(near(mark, w.row(Pane::Charts).1));
    assert!(w.is_whole());
}
