//! A pane let go just inside the left, right or bottom edge of the panes
//! takes that whole side (#4803), but over a tab row it joins the row.
//! Elsewhere egui_tiles finds its place, and past the edge it is tucked
//! ([`super::tucked`]).

use super::pane_room::{child_leasts, share_out, strip_row, Line};
use super::tucked::Edge;
use super::*;
use egui_tiles::{Container, Tile};

/// How far in from an edge of the panes a pane let go takes that side,
/// points.
const BAND: f32 = 40.0;
/// The part of the panes' width (at the bottom, of their height) it takes.
const PART: f32 = 1.0 / 3.0;
/// The mark between two tabs one would land between, as egui_tiles draws it.
const BETWEEN: f32 = 6.0;

/// Where a drag let go now would land.
pub(super) struct Landing {
    pub(super) tree: Tree<Pane>,
    /// The place to mark; none where nothing would change.
    pub(super) mark: Option<egui::Rect>,
    /// The line of panes it joined at a side.
    pub(super) line: Option<TileId>,
}

/// Where `dragged`, let go at `p`, lands among the panes in `room`; none
/// where egui_tiles is to find its place. `tab` is where a tab was last
/// drawn, and `need` the height a pane says it needs.
pub(super) fn landing(
    tree: &Tree<Pane>,
    dragged: TileId,
    p: egui::Pos2,
    room: egui::Rect,
    tab: impl Fn(TileId) -> Option<egui::Rect>,
    need: impl Fn(Pane) -> Option<f32>,
) -> Option<Landing> {
    let edge = band(p, room)?;
    match row_under(&tree.tiles, p) {
        Some((row, bar)) => Some(into_row(tree, dragged, p, (row, bar), tab)),
        None => Some(at_side(tree, dragged, edge, room, need)),
    }
}

/// The edge of `room` whose band `p` is in: a side at any height, before
/// the bottom.
pub(super) fn band(p: egui::Pos2, room: egui::Rect) -> Option<Edge> {
    let near = |e: &Edge| e.depth(p, room) < BAND;
    let inside = room.contains(p);
    Edge::ALL.into_iter().find(near).filter(|_| inside)
}

/// The tab row on show under `p`, and its bar.
fn row_under(tiles: &Tiles<Pane>, p: egui::Pos2) -> Option<(TileId, egui::Rect)> {
    tiles.iter().find_map(|(&id, tile)| {
        let Tile::Container(Container::Tabs(_)) = tile else {
            return None;
        };
        let rect = tiles.rect(id).filter(|_| tiles.is_visible(id))?;
        let bar = rect.split_top_bottom_at_y(rect.top() + TAB_BAR_H).0;
        bar.contains(p).then_some((id, bar))
    })
}

fn unchanged(tree: &Tree<Pane>) -> Landing {
    Landing {
        tree: tree.clone(),
        mark: None,
        line: None,
    }
}

/// `dragged` put in the tab row `row`, whose bar is `bar`: before the first
/// tab whose middle is past `p`, or last.
fn into_row(
    tree: &Tree<Pane>,
    dragged: TileId,
    p: egui::Pos2,
    (row, bar): (TileId, egui::Rect),
    tab: impl Fn(TileId) -> Option<egui::Rect>,
) -> Landing {
    let mut land = unchanged(tree);
    if row == dragged {
        return land;
    }
    take_from_parent(&mut land.tree.tiles, dragged);
    let Some(Tile::Container(Container::Tabs(tabs))) = tree.tiles.get(row) else {
        return land;
    };
    let others = tabs.children.iter().filter(|&&c| c != dragged);
    let drawn: Vec<Option<egui::Rect>> = others
        .map(|&c| tab(c).filter(|_| tree.tiles.is_visible(c)))
        .collect();
    let next = (drawn.iter()).position(|r| r.is_some_and(|r| r.center().x > p.x));
    if let Some(Tile::Container(Container::Tabs(tabs))) = land.tree.tiles.get_mut(row) {
        tabs.children.insert(next.unwrap_or(drawn.len()), dragged);
        tabs.active = Some(dragged);
    }
    sync_containers(&mut land.tree.tiles);
    let mut mark = bar;
    if let Some(r) = next.and_then(|i| drawn[i]) {
        mark = egui::Rect::from_center_size(r.left_center(), Vec2::new(BETWEEN, bar.height()));
    } else {
        let wide = tab(dragged).map_or(MIN_PANE_W, |r| r.width());
        let last = drawn.iter().flatten().map(|r| r.right());
        mark.min.x = last.fold(bar.left(), f32::max);
        mark.max.x = mark.min.x + wide;
    }
    land.mark = Some(mark.intersect(bar));
    land
}

/// `dragged` along the whole of `edge`, outside every other pane.
fn at_side(
    tree: &Tree<Pane>,
    dragged: TileId,
    edge: Edge,
    room: egui::Rect,
    need: impl Fn(Pane) -> Option<f32>,
) -> Landing {
    let mut land = unchanged(tree);
    let t = &mut land.tree;
    take_from_parent(&mut t.tiles, dragged);
    sync_containers(&mut t.tiles);
    // The containers it left empty, or with one row alone, go first.
    t.simplify(&dock::TIDY);
    let Some(rest) = t.root().filter(|&r| t.tiles.is_visible(r)) else {
        // The only pane on show stays as it was.
        return unchanged(tree);
    };
    let new = match t.tiles.get(dragged) {
        Some(Tile::Pane(_)) => t.tiles.insert_tab_tile(vec![dragged]),
        _ => dragged,
    };
    let dir = match edge.at_side() {
        true => LinearDir::Horizontal,
        false => LinearDir::Vertical,
    };
    let in_line = |tile: Option<&Tile<Pane>>| matches!(tile, Some(Tile::Container(Container::Linear(l))) if l.dir == dir);
    let line = match in_line(t.tiles.get(rest)) {
        true => rest,
        false => {
            let line = Linear::new(dir, vec![rest]);
            t.tiles.insert_container(line)
        }
    };
    t.root = Some(line);
    if let Some(Tile::Container(Container::Linear(l))) = t.tiles.get_mut(line) {
        let at = if edge == Edge::Left {
            0
        } else {
            l.children.len()
        };
        l.children.insert(at, new);
        // Raised to its least, below: exactly its part.
        l.shares.set_share(new, 0.0);
    }
    if let Some(in_room) = Line::of(&t.tiles, line, room) {
        let mut least = child_leasts(&t.tiles, &in_room.shown, in_room.vertical, &need);
        let i = in_room.shown.iter().position(|&c| c == new).unwrap_or(0);
        let whole = match in_room.vertical {
            true => room.height(),
            false => room.width(),
        };
        let others = least.iter().sum::<f32>() - least[i];
        // Its part, unless the others need more than that leaves them.
        least[i] = least[i].max((whole * PART).min(in_room.room - others));
        let strip = strip_row(&t.tiles);
        share_out(&mut t.tiles, line, &in_room, &strip, least);
        land.mark = (in_room.size_of(&t.tiles, line, new)).map(|size| edge.out(room, size));
    }
    land.line = Some(line);
    land
}

fn take_from_parent(tiles: &mut Tiles<Pane>, id: TileId) {
    let parent = tiles.parent_of(id).and_then(|p| tiles.get_mut(p));
    if let Some(Tile::Container(c)) = parent {
        c.retain(|child| child != id);
    }
}
