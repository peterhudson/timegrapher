//! Motorised stands (#2808, spec #3030): a stand turns the watch on its
//! microphone through the test positions with two servos, a rotation
//! servo on the stand base and a tilt servo carried by it.
//!
//! - [`geometry`]: the one mapping between a servo's raw reading and the
//!   stand's angles, the limits and the gap between them, and the moves
//!   that stay inside the limits. No I/O.
//! - [`feetech`]: the Feetech STS servo protocol over a byte stream, and
//!   a simulated bus.
//! - [`port`]: the controllers on this computer (USB serial boards), and
//!   simulated ones with `OTG_SIM_STAND`.
//! - [`controller`]: one controller's servos, driven so that every move
//!   ends with the torque off and none crosses the encoder's seam.
//! - [`store`]: the stands set up on this computer, kept in the settings
//!   folder.
//! - [`bench`]: what `timegrapher stand` does with them.
//! - [`live`]: both servos as a turn's own checks read them, for the app.
//! - [`setup`]: Set Up's Which Motor, Match and Try It: which servo does
//!   what, jogs, the rest pose kept as both zeros, and the limits.
//! - [`find`]: Find, which free microphone hears a stand's wiggle, by a
//!   margin set from each microphone's own quiet sound.
//! - [`turn`]: a station's stand turning the watch through a guided
//!   test, and the read-back that flags a reading it moved during. The
//!   app's guided tests call it (S9b).
//! - [`window`]: a move holds while the app's window can't hear Esc.

// The steps of the v1.3 stand series add the callers outside this
// module. S3b's `timegrapher stand` calls [`bench`], the one public part;
// S5 and S7 (the app's stand rows and Set Up) and S9a (the stand turns
// the watch in a test) call the rest. Until they land, some items here
// (centring the seam, taught positions, the reach check) are called only
// by this module's tests, so dead code is allowed here; the last of those
// steps drops this allow.
#![cfg_attr(not(test), allow(dead_code))]

/// Under the name "Not known", where the stand is still drawn at the
/// angles its servos last read: what a pick does (Hugh 211 on #3449).
pub const PICK_TURNS_IT: &str =
    "Pick a position on the Current Position card to turn the stand there.";

/// What a stand turning to `to`, a position as the person sees it named,
/// says: "Turning to 6 Down…".
pub fn turning_to(to: &str) -> String {
    format!("Turning to {to}…")
}

pub mod bench;
pub(crate) mod controller;
pub(crate) mod feetech;
pub mod find;
pub mod find_run;
pub(crate) mod geometry;
pub mod live;
pub mod pairing;
pub(crate) mod port;
pub mod setup;
pub(crate) mod store;
pub mod turn;
pub mod window;
