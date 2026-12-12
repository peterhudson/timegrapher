//! The Isochronism pane's words for a run-down turned through positions on
//! a stand (#3062): one curve and one walk for each position, told apart
//! by a key row, never by words on the plot (#1507), and no figure that
//! compares the positions.

use super::{iso_missing, iso_title};
use crate::steadiness::PositionIsochronism;

/// The title line's words after [`super::ISO_TITLE`] in the Curve view.
pub const ISO_BY_POSITION: &str = "one curve for each position";

/// The title line's words after [`super::ISO_TITLE`] in the Walk view.
pub const ISO_WALK_BY_POSITION: &str = "one walk for each position, a dot for each visit";

/// What the pane shows, at the top of "i", for a run-down turned through
/// positions.
pub const ISO_POSITIONS_ABOUT: &str =
    "The run-down turned through positions on the stand. Each position's rate in each step \
     of amplitude is read from its own readings, after each Settle, never joined to another \
     position's. The curves together on one amplitude axis are the comparison: no figure \
     compares the positions.";

/// The Walk view's line on what a dot is, in "i".
pub const ISO_POSITIONS_WALK: &str =
    "In the Walk, each dot is the median rate and amplitude of one visit to a position, and a \
     position's dots are joined in the order of its visits.";

/// The pane's note while no position has been measured yet.
pub const ISO_POSITIONS_NONE: &str = "No position measured yet: each is read after its Settle.";

/// A position's name in the key row, or, when nothing of it is `drawn`
/// in the view, that it has no curve or walk yet. Its visits are in "i"
/// ([`iso_position_info`]), not here (Hugh 181).
pub fn iso_position_key(name: &str, drawn: bool, walk: bool) -> String {
    match (drawn, walk) {
        (true, _) => name.to_string(),
        (false, false) => format!("{name}: no curve yet"),
        (false, true) => format!("{name}: no walk yet"),
    }
}

/// A position's paragraph in "i": its visits, then its curve's finding
/// ([`iso_title`]), or why it has no curve ([`iso_missing`]).
pub fn iso_position_info(name: &str, p: &PositionIsochronism) -> String {
    let visits = match p.visits {
        1 => "1 visit".to_string(),
        n => format!("{n} visits"),
    };
    let read = match &p.curve {
        Ok(c) => iso_title(c),
        Err(s) => iso_missing(*s),
    };
    format!("{name}, {visits}: {read}")
}

/// A dot's hover with the position it belongs to first.
pub fn iso_position_hover(name: &str, hover: &str) -> String {
    format!("{name} · {hover}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steadiness::IsoShort;

    #[test]
    fn a_position_with_no_curve_says_so_in_the_key_and_why_in_info() {
        assert_eq!(iso_position_key("Dial Up", true, false), "Dial Up");
        assert_eq!(iso_position_key("Dial Up", true, true), "Dial Up");
        assert_eq!(
            iso_position_key("Dial Up", false, false),
            "Dial Up: no curve yet"
        );
        assert_eq!(
            iso_position_key("Dial Up", false, true),
            "Dial Up: no walk yet"
        );
        let short = PositionIsochronism {
            position: "DU".into(),
            visits: 1,
            curve: Err(IsoShort::Short {
                readings: 0,
                full_steps: 0,
            }),
            walk: None,
        };
        assert_eq!(
            iso_position_info("Dial Up", &short),
            format!(
                "Dial Up, 1 visit: {}",
                iso_missing(IsoShort::Short {
                    readings: 0,
                    full_steps: 0,
                })
            )
        );
        let two = PositionIsochronism { visits: 2, ..short };
        assert!(iso_position_info("Dial Up", &two).starts_with("Dial Up, 2 visits: "));
    }
}
