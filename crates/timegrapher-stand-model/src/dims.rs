//! The model's numbers, millimetres: the owner's measured stand (Hugh 145's
//! table on #3030, rev 4, and the owner's later sign-offs), as the approved
//! model page has them. The parts are written at the build pose, 3 down,
//! with Y toward the user, and turned to +Y away once
//! ([`crate::geom::flip`]).

/// The U tube's radius.
pub const U_R: f64 = 7.5;
/// The U's legs: x ±LEG_X from the tips (y LEG_TIP toward the user).
pub const LEG_X: f64 = 48.5;
pub const LEG_TIP: f64 = 83.5;
/// The U's corner radius, at the tube's centre line.
pub const CORNER: f64 = 20.0;
/// Rubber feet under the U.
pub const FEET: f64 = 2.0;
/// The riser's radius, and its length above the back tube with the
/// owner's 44 mm spacer: the stack sits 0.57 taller than 98 in place, so
/// the horn is at the 154.7 the owner measured on 11 Dec.
pub const RISER_R: f64 = 7.0;
pub const RISER_L: f64 = 98.57;
/// Bracket seating and tolerances, calibrated to the owner's 110.13
/// (riser 54).
pub const FIT: f64 = 2.4;
/// The rotation axis above bracket A's top: h = R + 2 + S1_OUT.
pub const S1_OUT: f64 = 34.73;
/// The tilt axis, from the rotation servo toward the user.
pub const J2: f64 = 61.0;
/// The silver tube's axis, toward the user.
pub const TUBE_Y: f64 = 98.9;
/// The silver tube's manual joint (the seam) along the tube, estimated
/// from photos.
pub const SEAM: f64 = -16.0;
/// The cradle's axis, along X.
pub const CRADLE_X: f64 = -66.0;
/// The cradle above and below the tube's centre line.
pub const CRADLE_TOP: f64 = 52.0;
pub const CRADLE_BOTTOM: f64 = 46.0;
/// The cradle's flat, from its axis.
pub const FLAT: f64 = 14.0;
/// The flat at the tube's end, from its axis, where the pad sits.
pub const PAD_FLAT: f64 = 9.0;
/// The cutout in the cradle where the tube goes in.
pub const SLOT_W: f64 = 26.0;
/// The tube joint's sense: +1 turns the watch toward the user's left at 6
/// down (the owner's photos, 11 Dec).
pub const TUBE_SIGN: f64 = 1.0;
/// How far the crown stands out from the case: a 1 mm neck, then a fluted
/// head 3.2 long; the clamp touches its end.
pub const CROWN_OUT: f64 = 4.2;

/// Bracket A's seat: the riser's top.
pub fn r() -> f64 {
    FEET + 15.0 + RISER_L + FIT
}

/// The rotation axis's height above the desk.
pub fn h() -> f64 {
    r() + 2.0 + S1_OUT
}
