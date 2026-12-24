//! The positions a step is given by tick boxes (#3705): the ten in one
//! fixed order, the four usual sets, and the picker's words. A plan's
//! steps, the Positions Test and the Power Reserve Test all pick this way.

use super::RunDownPositions;
use crate::position_names::PositionNames;
use crate::session::Position;

/// The ten positions in the order a stand turns a pick of them: the two
/// horizontals, then the uprights 45° apart, the way round the six go.
pub const ORDER: [Position; 10] = [
    Position::CH,
    Position::CB,
    Position::H9,
    Position::H7h30,
    Position::H6,
    Position::H4h30,
    Position::H3,
    Position::H1h30,
    Position::H12,
    Position::H10h30,
];

/// The hover on the last box ticked, greyed.
pub const LAST_STAYS: &str = "At least one position stays picked";
/// The button on a step with no positions of its own ([`needed`]).
pub const CHOOSE_POSITIONS: &str = "Choose Positions";
/// How many positions the button names before it gives their count.
const NAMED_MAX: usize = 4;

/// A usual set, one of the picker's four buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    DialUpDown,
    Verticals,
    Six,
    Ten,
}

impl Set {
    pub const ALL: [Set; 4] = [Set::DialUpDown, Set::Verticals, Set::Six, Set::Ten];

    /// Its button's words, and a step's that holds exactly it.
    pub fn name(self) -> &'static str {
        match self {
            Set::DialUpDown => "Dial Up/Down",
            Set::Verticals => "4 Verticals",
            Set::Six => "6 Positions",
            Set::Ten => "10 Positions",
        }
    }

    /// Its positions, in [`ORDER`].
    pub fn positions(self) -> Vec<Position> {
        let holds = |p: &Position| match self {
            Set::DialUpDown => p.top_deg().is_none(),
            Set::Verticals => p.top_deg().is_some() && Position::ALL.contains(p),
            Set::Six => Position::ALL.contains(p),
            Set::Ten => true,
        };
        ORDER.into_iter().filter(holds).collect()
    }

    /// The set `ps` ticks, in any order.
    pub fn of(ps: &[Position]) -> Option<Set> {
        Set::ALL.into_iter().find(|s| s.positions() == in_order(ps))
    }
}

/// `ps` in [`ORDER`], each once: what any change in the picker keeps.
pub fn in_order(ps: &[Position]) -> Vec<Position> {
    ORDER.into_iter().filter(|p| ps.contains(p)).collect()
}

/// `ps` with `p` ticked, or not, in [`ORDER`]; the last one stays.
pub fn ticked(ps: &[Position], p: Position, on: bool) -> Vec<Position> {
    let with: Vec<Position> = (ps.iter().copied().filter(|q| *q != p))
        .chain(on.then_some(p))
        .collect();
    in_order(if with.is_empty() { ps } else { &with })
}

/// `ps`, as given, as a step keeps them: one position as one named, the
/// six in their order as the six, any other as chosen. The six for none.
pub fn kept(ps: &[Position]) -> RunDownPositions {
    match ps {
        [] => RunDownPositions::CycleSix,
        [p] => RunDownPositions::One(p.code().to_string()),
        ps if *ps == Position::ALL => RunDownPositions::CycleSix,
        ps => RunDownPositions::Chosen(ps.iter().map(|p| p.code().to_string()).collect()),
    }
}

/// The picker's three rows of boxes in `names`: the horizontals, the four
/// uprights of the six, the four between them. Each upright row runs from
/// the lowest hour shown to the highest; Crown and Pendant, which show no
/// hour for the four, keep Hour Down's places.
pub fn rows(names: PositionNames) -> [Vec<Position>; 3] {
    // 12 is the highest hour shown, not the lowest.
    let hour = |p: &Position| {
        let turn = if names == PositionNames::HourUp {
            0.0
        } else {
            180.0
        };
        let shown = (p.top_deg().unwrap_or_default() + turn).rem_euclid(360.0);
        if shown == 0.0 {
            360
        } else {
            shown as u32
        }
    };
    let upright = |six: bool| {
        let mut ps: Vec<Position> = (ORDER.into_iter())
            .filter(|p| p.top_deg().is_some() && Position::ALL.contains(p) == six)
            .collect();
        ps.sort_by_key(hour);
        ps
    };
    [Set::DialUpDown.positions(), upright(true), upright(false)]
}

fn named(ps: &[Position], names: PositionNames) -> String {
    let shown: Vec<String> = ps.iter().map(|p| p.words_in(names)).collect();
    shown.join(", ")
}

/// The picker's button for `ps`: the set's name where they are one of the
/// four in [`ORDER`], else up to four names, else how many.
pub fn button(ps: &[Position], names: PositionNames) -> String {
    let set = Set::of(ps).filter(|s| s.positions() == ps);
    match (set, ps.len()) {
        (_, 0) => CHOOSE_POSITIONS.into(),
        (Some(s), _) => s.name().into(),
        (None, n) if n <= NAMED_MAX => named(ps, names),
        (None, n) => format!("{n} Positions"),
    }
}

/// The line under the boxes, and the button's hover: "In this order: Dial
/// Down, 4:30 Down". None for one position.
pub fn order_line(ps: &[Position], names: PositionNames) -> Option<String> {
    (ps.len() > 1).then(|| format!("In this order: {}", named(ps, names)))
}

/// The button's hover: the positions in order.
pub fn hover(ps: &[Position], names: PositionNames) -> String {
    order_line(ps, names).unwrap_or_else(|| named(ps, names))
}

#[cfg(test)]
#[path = "picks_tests.rs"]
mod tests;
