//! Room for each pane: the least each one on show keeps when the panes
//! share a row or a column.

use super::*;

/// Give every pane on show at least [`MIN_PANE_H`] (or [`MIN_PANE_W`]
/// across), or the height `need` says its tab on show needs if more,
/// taken from the panes with room to spare, so opening a pane never
/// crushes the others into a sliver. Worked from the sizes of the last
/// frame; a window too small for them all shares its room in proportion.
/// A row or column whose divider was dragged keeps the drag, except that
/// the Paper Strip never goes under its least.
pub(super) fn keep_room(
    tiles: &mut Tiles<Pane>,
    need: impl Fn(Pane) -> Option<f32>,
    dragged: &std::collections::HashSet<TileId>,
) {
    let ids: Vec<TileId> = tiles.tile_ids().collect();
    for id in ids {
        let Some(rect) = tiles.rect(id) else { continue };
        let Some(line) = Line::of(tiles, id, rect) else {
            continue;
        };
        let mut least = line.leasts(tiles, &need);
        // A divider the user dragged stands where they left it, short of
        // the Paper Strip's least, which no drag takes it under (#1976).
        if dragged.contains(&id) {
            least.iter_mut().for_each(|l| l.all = l.strip);
        }
        share_out(tiles, id, &line, least);
    }
}

/// The least room a pane needs, or a row or column of them, and the part
/// of it that is the Paper Strip's, which is kept first.
#[derive(Clone, Copy)]
pub(super) struct Least {
    pub(super) all: f32,
    strip: f32,
}

/// A row or column of panes: those on show, which way it runs, and the
/// room between them all.
pub(super) struct Line {
    pub(super) shown: Vec<TileId>,
    pub(super) vertical: bool,
    pub(super) room: f32,
}

impl Line {
    /// The line `id` in `rect`; none where fewer than two of its panes show
    /// or there is no room.
    pub(super) fn of(tiles: &Tiles<Pane>, id: TileId, rect: egui::Rect) -> Option<Line> {
        let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(l))) = tiles.get(id)
        else {
            return None;
        };
        let shown: Vec<TileId> = l
            .children
            .iter()
            .copied()
            .filter(|&c| tiles.is_visible(c))
            .collect();
        let n = shown.len();
        let vertical = l.dir == LinearDir::Vertical;
        let room = if vertical {
            rect.height()
        } else {
            rect.width()
        };
        let room = room - gaps(n);
        (n >= 2 && room > 0.0).then_some(Line {
            shown,
            vertical,
            room,
        })
    }

    /// The least each of its panes needs along it, points.
    pub(super) fn leasts(
        &self,
        tiles: &Tiles<Pane>,
        need: &impl Fn(Pane) -> Option<f32>,
    ) -> Vec<Least> {
        let least = |&c: &TileId| Least::of(tiles, c, self.vertical, need);
        self.shown.iter().map(least).collect()
    }

    /// How long `child` of the line `id` is laid out, points.
    pub(super) fn size_of(&self, tiles: &Tiles<Pane>, id: TileId, child: TileId) -> Option<f32> {
        let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(l))) = tiles.get(id)
        else {
            return None;
        };
        let sizes = l.shares.split(&self.shown, self.room);
        let at = self.shown.iter().position(|&c| c == child)?;
        Some(sizes[at])
    }
}

/// Raise each pane of `line`, the tile `id`, to its `least` in points,
/// from those with room to spare.
pub(super) fn share_out(tiles: &mut Tiles<Pane>, id: TileId, line: &Line, mut least: Vec<Least>) {
    let (shown, room) = (&line.shown, line.room);
    squeeze_leasts(&mut least, room);
    let least: Vec<f32> = least.iter().map(|l| l.all / room).collect();
    let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(l))) = tiles.get_mut(id)
    else {
        return;
    };
    let share: Vec<f32> = shown.iter().map(|&c| l.shares[c]).collect();
    let total: f32 = share.iter().sum();
    let Some(fracs) = raised_shares(&share, &least) else {
        return;
    };
    for (&c, f) in shown.iter().zip(fracs) {
        l.shares.set_share(c, f * total);
    }
}

/// The room between `n` panes side by side, or one above another.
fn gaps(n: usize) -> f32 {
    8.0 * (n as f32 - 1.0)
}

impl Least {
    /// The least of the tile `id`, its height if `vertical`, points. A line
    /// of panes needs all of theirs along it, and the most any needs across
    /// it.
    fn of(
        tiles: &Tiles<Pane>,
        id: TileId,
        vertical: bool,
        need: &impl Fn(Pane) -> Option<f32>,
    ) -> Least {
        use egui_tiles::{Container, Tile};
        let Some(Tile::Container(Container::Linear(l))) = tiles.get(id) else {
            return Self::of_tabs(tiles, id, vertical, need);
        };
        let shown = l.children.iter().filter(|&&c| tiles.is_visible(c));
        let each: Vec<Least> = shown.map(|&c| Self::of(tiles, c, vertical, need)).collect();
        let (all, strip) = (each.iter().map(|l| l.all), each.iter().map(|l| l.strip));
        if vertical != (l.dir == LinearDir::Vertical) {
            return Least {
                all: all.fold(0.0, f32::max),
                strip: strip.fold(0.0, f32::max),
            };
        }
        let gaps = gaps(each.len());
        let strip: f32 = strip.sum();
        Least {
            all: all.sum::<f32>() + gaps,
            // With the gaps, or its line couldn't give it its own.
            strip: if strip > 0.0 { strip + gaps } else { 0.0 },
        }
    }

    /// A tab row's: its panes may need more than the usual height, under its
    /// tab bar. The most any of its tabs needs, not the one on show, so
    /// changing tabs never moves the divider.
    fn of_tabs(
        tiles: &Tiles<Pane>,
        id: TileId,
        vertical: bool,
        need: &impl Fn(Pane) -> Option<f32>,
    ) -> Least {
        let tabs = (tiles.get_container(id)).map_or(vec![id], |c| c.children_vec());
        let shown = tabs.iter().filter(|&&c| tiles.is_visible(c));
        let all = match vertical {
            true => shown
                .filter_map(|c| need(*tiles.get_pane(c)?))
                .map(|h| h + TAB_BAR_H)
                .fold(MIN_PANE_H, f32::max),
            false => MIN_PANE_W,
        };
        let holds_strip = (tabs.iter()).any(|c| tiles.get_pane(c) == Some(&Pane::Strip));
        Least {
            all,
            strip: if holds_strip { all } else { 0.0 },
        }
    }
}

/// A window too small for every `least` in `room` keeps the Paper
/// Strip's least, and shares the rest out in proportion.
fn squeeze_leasts(least: &mut [Least], room: f32) {
    let sum: f32 = least.iter().map(|l| l.all).sum();
    if sum <= room {
        return;
    }
    let first: f32 = least.iter().map(|l| l.strip).sum();
    let fits = first < room && sum > first;
    for l in least {
        l.all = match fits {
            true => l.strip + (l.all - l.strip) * (room - first) / (sum - first),
            false => l.all * room / sum,
        };
    }
}

/// Each child's part of the room, from its `share` and its `least` as a
/// part of the room: raise the smallest to their least, then share the
/// rest out as before, until none of the rest falls under theirs. None
/// when none needed raising.
fn raised_shares(share: &[f32], least: &[f32]) -> Option<Vec<f32>> {
    let n = share.len();
    let mut small = vec![false; n];
    let rest_and_left = |small: &[bool]| {
        let rest: f32 = (0..n).filter(|&i| !small[i]).map(|i| share[i]).sum();
        let left = 1.0 - (0..n).filter(|&i| small[i]).map(|i| least[i]).sum::<f32>();
        (rest, left)
    };
    loop {
        let (rest, left) = rest_and_left(&small);
        let under: Vec<usize> = (0..n)
            .filter(|&i| !small[i] && share[i] / rest * left < least[i])
            .collect();
        if under.is_empty() {
            break;
        }
        for i in under {
            small[i] = true;
        }
    }
    if !small.contains(&true) {
        return None;
    }
    let (rest, left) = rest_and_left(&small);
    Some(
        (0..n)
            .map(|i| {
                if small[i] {
                    least[i]
                } else {
                    share[i] / rest * left
                }
            })
            .collect(),
    )
}
