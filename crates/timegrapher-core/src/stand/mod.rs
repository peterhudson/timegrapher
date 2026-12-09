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
//! - [`turn`]: a station's stand turning the watch through a guided
//!   test, and the read-back that flags a reading it moved during.

// The steps of the v1.3 stand series add the callers outside this
// module: S3b (`timegrapher stand`), S5 and S7 (the app's stand rows and
// Set Up) and S9a (the stand turns the watch in a test). Until they land,
// only this module's tests call it, so its items are `pub(crate)` and
// dead code is allowed here. S3b makes items `pub` as it calls them and
// drops this allow.
#![cfg_attr(not(test), allow(dead_code))]

pub(crate) mod controller;
pub(crate) mod feetech;
pub(crate) mod geometry;
pub(crate) mod port;
pub(crate) mod store;
pub(crate) mod turn;
