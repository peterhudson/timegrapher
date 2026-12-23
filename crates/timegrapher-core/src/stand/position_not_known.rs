//! Every string shown while a servo stand's position isn't known, whole
//! (Hugh 211 on #3449). The reading cards' words are
//! [`crate::measure::Wait::PositionNotKnown`]'s.

/// In the position's place, on the Current Position card and the Stand
/// pane.
pub const PICKER: &str = "Not known";

/// The picker's hover, and Start Test's for a test that stays where the
/// card says.
pub const PICKER_HOVER: &str =
    "The stand's position isn't known until it turns. Pick a position to turn it there.";

/// Start Test's hover for a test that stays where the card says, where the
/// stand isn't set up, so it turns to no pick.
pub const BY_HAND: &str =
    "The watch's position isn't known. Pick where it is on the Current Position card.";

/// On the Stand pane, under the name, where a pick on the card turns the
/// stand: its drawing isn't shown until then.
pub const PANE: &str =
    "Pick a position on the Current Position card. The stand turns there and is drawn here.";

/// On the Stand pane, under the name, where the stand is still drawn at the
/// angles its servos last read: what a pick does.
pub const PICK_TURNS_IT: &str =
    "Pick a position on the Current Position card to turn the stand there.";

/// On the strip, over what was heard before it was known.
pub const STRIP: &str = "Position not known";
