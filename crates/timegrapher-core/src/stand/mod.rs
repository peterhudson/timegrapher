//! Motorised stands (#2808, spec #3030): a stand turns the watch on its
//! microphone through the test positions with two servos, a rotation
//! servo on the stand base and a tilt servo carried by it.
//!
//! [`geometry`] holds the one mapping between a servo's raw reading and
//! the stand's angles, the limits and the gap between them, and the moves
//! that stay inside the limits. No I/O happens here.

// The steps of the v1.3 stand series add the callers: S3a (controller and
// stand store), S3b (`timegrapher stand`) and S9a (the stand turns the
// watch in a test). Until they land, nothing outside this module's tests
// calls it, so its items are `pub(crate)` and dead code is allowed here.
// S3a and S3b make items `pub` as they call them and drop this allow.
#![cfg_attr(not(test), allow(dead_code))]

pub(crate) mod geometry;
