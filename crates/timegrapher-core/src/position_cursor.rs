//! The position cursor (#3286, Hugh 200's spec, issuecomment-7824886448):
//! Cmd + arrows on macOS, Ctrl + arrows elsewhere, step a cursor over the
//! positions in [`order`]; [`FLASH_S`] after the last step the picker
//! flashes, and at [`SET_S`] the pick is set. Enter sets it at once.

use crate::session::Position;

/// Seconds after the cursor's last step at which the picker flashes:
/// the pick is about to be set (the owner's pick, 17 Dec 2026).
pub const FLASH_S: f64 = 1.0;

/// Seconds after the cursor's last step at which its pick is set.
pub const SET_S: f64 = 1.5;

/// The cursor's order: Dial up, Dial down, then the upright positions
/// round the dial the way the stand turns, from 6 down: 6, 9, 12 and
/// 3 down, or with `ten` the 45° stops between them too.
pub fn order(ten: bool) -> Vec<Position> {
    let mut upright: Vec<Position> = if ten {
        Position::UPRIGHT.to_vec()
    } else {
        Position::ALL[2..].to_vec()
    };
    upright.sort_by(|a, b| {
        let top = |p: &Position| p.top_deg().unwrap_or(0.0);
        top(a).total_cmp(&top(b))
    });
    [Position::CH, Position::CB]
        .into_iter()
        .chain(upright)
        .collect()
}

/// Where one step from `from` lands, `forward` or back, in [`order`] at
/// six or `ten`, wrapping at either end. From a position not in it
/// (typed angles), forward is the first and back the last.
pub fn step(ten: bool, from: Position, forward: bool) -> Position {
    let order = order(ten);
    let n = order.len();
    let next = match order.iter().position(|p| *p == from) {
        Some(i) if forward => (i + 1) % n,
        Some(i) => (i + n - 1) % n,
        None if forward => 0,
        None => n - 1,
    };
    order[next]
}

#[cfg(test)]
#[path = "position_cursor_tests.rs"]
mod tests;
