//! The whole-sphere Positions Test's positions (#3064): three fixed lists,
//! of 26, 50 and 100 positions spread evenly over the sphere, each with
//! the two orders its rounds visit them in. The lists are data, so every
//! test of 50 is of the same 50.
//!
//! The usual six are in every list, and all ten in the 26, as the named
//! positions they are. Every other one is a rotation and a tilt of the
//! stand, a [`Stop::Typed`] like any other, kept by its Hour Down name.
//!
//! A position is a point on the sphere by the side of the watch that
//! faces up in it ([`up_side`]).

use crate::position_names::{hour_words, top_half_hours, PositionNames};
use crate::session::Position;
use crate::stand::geometry::{ways, Angles};
use crate::stop::typed::Typed;
use crate::stop::Stop;

pub(crate) mod figures;
// The app and the report draw them in #3064's next steps; until then only
// the tests call them.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) mod pictures;
pub(crate) mod route;
pub mod table;
pub mod test;

pub use table::{Rows, SphereRow, SphereTable, Visit, WholeSphere};
pub use test::{left_words, SphereSize};

/// One row of a list.
enum Row {
    Named(Position),
    /// The stand's rotation and tilt, degrees.
    Leaning(f64, f64),
}

use Row::{Leaning, Named};

/// The positions of one whole-sphere test.
pub(crate) struct SphereList {
    /// The positions in the order round 1 visits them.
    first: &'static [Row],
    /// Round 2's order: each an index into `first`. At least half as many
    /// stops as positions lie between a position's two visits (math
    /// ruling on #3064: at least 15 minutes apart).
    second: &'static [usize],
}

impl SphereList {
    /// The stops in the order round 1 visits them.
    pub(crate) fn stops(&self) -> Vec<Stop> {
        self.first
            .iter()
            .map(|row| match row {
                Named(p) => Stop::Position(*p),
                Leaning(..) => {
                    let a = row.angles();
                    Stop::Typed {
                        name: leaning_words(a, PositionNames::HourDown),
                        tilt_deg: a.tilt_deg,
                        rotation_deg: a.rotation_deg,
                    }
                }
            })
            .collect()
    }

    /// Round 2's order, each an index into [`SphereList::stops`].
    #[cfg(test)]
    pub(crate) fn second_round(&self) -> &'static [usize] {
        self.second
    }

    /// Each position's share of the sphere, in [`SphereList::stops`]'
    /// order, adding up to 1: the part nearer it than any other position,
    /// its tile. Counted over [`GRID`] even points.
    #[cfg(test)]
    pub(crate) fn shares(&self) -> Vec<f64> {
        shares(&self.sides())
    }

    /// The side of the watch that faces up in each position
    /// ([`up_side`]), in [`SphereList::stops`]' order.
    pub(crate) fn sides(&self) -> Vec<[f64; 3]> {
        self.first.iter().map(|r| up_side(r.angles())).collect()
    }
}

impl Row {
    /// The angles that hold the watch there; a named position's are the
    /// stand's own, the best of its [`ways`].
    fn angles(&self) -> Angles {
        match *self {
            Named(p) => ways(p)[0],
            Leaning(rotation_deg, tilt_deg) => Angles {
                tilt_deg,
                rotation_deg,
            },
        }
    }
}

/// The side of the watch that faces up when the stand holds it at `a`: a
/// unit vector toward 3, toward 12 and out of the dial.
pub(crate) fn up_side(a: Angles) -> [f64; 3] {
    let (sin_r, cos_r) = a.rotation_deg.to_radians().sin_cos();
    let (sin_t, cos_t) = a.tilt_deg.to_radians().sin_cos();
    [-sin_r * cos_t, cos_r, sin_r * sin_t]
}

/// A leaning position in words in `names`: the hour to the nearest half,
/// then how far the dial leans from upright to the nearest degree, "1:30
/// Down, dial 22° up". The hour is the one on top in Hour Up and the one
/// at the bottom in the other three, as Crown and Pendant have no name for
/// these.
pub(crate) fn leaning_words(a: Angles, names: PositionNames) -> String {
    let [to_3, to_12, out] = up_side(a);
    let half = top_half_hours(to_3.atan2(to_12).to_degrees());
    let hour = match names {
        PositionNames::HourUp => hour_words(half, names),
        _ => hour_words(half, PositionNames::HourDown),
    };
    let lean = out.clamp(-1.0, 1.0).asin().to_degrees().round();
    if lean == 0.0 {
        return hour;
    }
    let way = if lean > 0.0 { "up" } else { "down" };
    format!("{hour}, dial {}° {way}", lean.abs())
}

/// What typed angles are called in `names`: their own name, or, where that
/// is the one a list gives its leaning position, that position's words.
pub(crate) fn typed_words(t: Typed, names: PositionNames) -> String {
    let (tilt_deg, rotation_deg) = t.angles();
    let a = Angles {
        tilt_deg,
        rotation_deg,
    };
    if t.name() == leaning_words(a, PositionNames::HourDown) {
        leaning_words(a, names)
    } else {
        t.name().to_string()
    }
}

/// Points the sphere is counted over for [`shares`]: about
/// 1000 to a tile of the 100. Each share is then within 1.3% of its
/// tile's true area, and an average over the sphere of rates spread
/// ±10 s/d moves by 0.02 s/d at the very worst.
const GRID: usize = 100_000;

/// The share of the sphere nearest each of `sides`, counted over a
/// Fibonacci spiral: equal steps in height, each turned by the golden
/// angle from the last.
fn shares(sides: &[[f64; 3]]) -> Vec<f64> {
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let mut count = vec![0u32; sides.len()];
    for i in 0..GRID {
        let z = 1.0 - (2 * i + 1) as f64 / GRID as f64;
        let r = (1.0 - z * z).sqrt();
        let (sin, cos) = (golden * i as f64).sin_cos();
        let point = [r * cos, r * sin, z];
        let nearest =
            (0..sides.len()).max_by(|&a, &b| dot(sides[a], point).total_cmp(&dot(sides[b], point)));
        if let Some(n) = nearest {
            count[n] += 1;
        }
    }
    count
        .into_iter()
        .map(|c| f64::from(c) / GRID as f64)
        .collect()
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The 26-position test.
pub(crate) const SPHERE_26: SphereList = SphereList {
    first: &[
        Named(Position::H12),
        Named(Position::H9),
        Leaning(-52.5, -71.5),
        Leaning(-38.3, 58.3),
        Leaning(-75.4, 51.0),
        Leaning(-109.0, 33.9),
        Named(Position::CB),
        Leaning(104.6, -51.0),
        Leaning(109.0, 33.9),
        Named(Position::H1h30),
        Leaning(52.5, -71.5),
        Named(Position::H6),
        Leaning(127.5, 71.5),
        Named(Position::H10h30),
        Leaning(71.0, -33.9),
        Leaning(-104.6, -51.0),
        Leaning(75.4, 51.0),
        Named(Position::CH),
        Named(Position::H4h30),
        Leaning(38.3, 58.3),
        Leaning(-127.5, 71.5),
        Leaning(-141.7, -58.3),
        Named(Position::H7h30),
        Named(Position::H3),
        Leaning(141.7, -58.3),
        Leaning(-71.0, -33.9),
    ],
    second: &[
        4, 2, 12, 11, 5, 3, 8, 6, 9, 10, 1, 7, 0, 22, 19, 17, 13, 20, 16, 18, 24, 15, 14, 25, 21,
        23,
    ],
};

/// The 50-position test.
pub(crate) const SPHERE_50: SphereList = SphereList {
    first: &[
        Named(Position::H12),
        Leaning(-78.1, -56.9),
        Leaning(31.5, -84.2),
        Leaning(56.3, -0.1),
        Leaning(96.1, 30.3),
        Leaning(-148.5, -5.6),
        Leaning(118.6, -6.3),
        Leaning(-127.2, -42.4),
        Leaning(66.8, 31.2),
        Leaning(74.1, -25.6),
        Leaning(-145.4, 51.8),
        Leaning(-56.5, 67.5),
        Leaning(-34.6, 38.4),
        Leaning(-85.3, 60.4),
        Leaning(-117.6, -9.9),
        Leaning(110.2, -64.9),
        Leaning(34.6, 33.2),
        Leaning(-105.8, -64.4),
        Leaning(-123.8, -89.7),
        Leaning(-66.0, 35.5),
        Named(Position::CH),
        Leaning(130.5, -39.5),
        Leaning(-30.0, -17.0),
        Leaning(-94.6, 29.6),
        Leaning(-113.9, 54.6),
        Leaning(-30.0, -87.9),
        Leaning(82.1, -56.6),
        Leaning(-61.4, -83.6),
        Leaning(150.0, -72.9),
        Named(Position::H3),
        Leaning(145.5, 56.9),
        Leaning(-122.8, 85.9),
        Leaning(113.3, 58.9),
        Leaning(125.0, 26.9),
        Leaning(-57.2, 4.2),
        Leaning(-69.7, -25.1),
        Named(Position::H9),
        Leaning(-97.9, -33.3),
        Leaning(62.5, -80.0),
        Leaning(150.0, -2.2),
        Leaning(-49.4, -50.5),
        Named(Position::H6),
        Leaning(29.4, -21.8),
        Leaning(-150.6, -67.9),
        Leaning(-123.5, 22.6),
        Leaning(52.7, -47.5),
        Leaning(84.1, 59.7),
        Leaning(55.1, 63.2),
        Leaning(101.9, -33.0),
        Named(Position::CB),
    ],
    second: &[
        8, 2, 16, 5, 24, 11, 20, 18, 9, 4, 7, 19, 21, 6, 23, 3, 22, 15, 12, 0, 1, 13, 10, 14, 17,
        40, 39, 29, 38, 26, 33, 28, 46, 48, 43, 42, 47, 36, 34, 27, 44, 45, 49, 37, 25, 31, 32, 41,
        30, 35,
    ],
};

/// The 100-position test.
pub(crate) const SPHERE_100: SphereList = SphereList {
    first: &[
        Named(Position::H12),
        Leaning(58.4, 59.2),
        Leaning(63.3, 35.6),
        Leaning(36.7, 74.2),
        Leaning(-56.8, 82.1),
        Leaning(20.3, 46.5),
        Leaning(101.8, -53.0),
        Leaning(-61.1, -31.9),
        Leaning(-117.8, 32.1),
        Leaning(-146.2, -11.1),
        Leaning(-76.0, 74.5),
        Leaning(101.2, 44.8),
        Leaning(-96.2, -33.6),
        Leaning(54.1, 13.6),
        Leaning(-84.5, -65.8),
        Leaning(22.2, -25.0),
        Leaning(-51.4, 12.3),
        Leaning(33.8, 11.1),
        Leaning(78.7, 53.5),
        Leaning(-40.7, 37.0),
        Leaning(81.5, -20.4),
        Leaning(-61.6, -57.9),
        Named(Position::CH),
        Leaning(83.8, 33.6),
        Leaning(56.2, 83.2),
        Leaning(-117.4, 57.5),
        Leaning(135.2, 74.4),
        Leaning(-137.5, -41.5),
        Leaning(118.4, 57.9),
        Leaning(41.9, -45.3),
        Leaning(62.2, -32.1),
        Named(Position::H9),
        Named(Position::H3),
        Leaning(110.0, 80.4),
        Leaning(24.8, -77.0),
        Leaning(118.9, 31.9),
        Leaning(66.3, -6.3),
        Leaning(-70.0, -80.4),
        Leaning(-23.6, -12.2),
        Leaning(46.4, -75.1),
        Leaning(-65.1, -7.0),
        Leaning(80.2, -44.4),
        Leaning(-22.5, -69.7),
        Leaning(97.5, -32.7),
        Leaning(-121.6, -59.2),
        Leaning(157.5, 69.7),
        Leaning(-143.3, -74.2),
        Leaning(142.1, -71.0),
        Leaning(159.5, -45.1),
        Leaning(-98.5, 20.4),
        Leaning(-44.8, -74.4),
        Leaning(75.6, 75.0),
        Leaning(46.0, -15.1),
        Leaning(-40.8, -44.2),
        Leaning(-73.7, 13.6),
        Leaning(156.4, 12.2),
        Leaning(99.0, 20.3),
        Leaning(117.9, -34.1),
        Leaning(-101.3, -53.5),
        Named(Position::H6),
        Leaning(-20.5, 45.1),
        Leaning(62.6, -57.5),
        Leaning(70.0, -80.5),
        Named(Position::CB),
        Leaning(128.6, -12.3),
        Leaning(-82.5, 32.7),
        Leaning(-134.0, 15.1),
        Leaning(-116.7, -35.6),
        Leaning(-133.6, 75.1),
        Leaning(-81.0, -20.3),
        Leaning(-104.8, -14.6),
        Leaning(-62.1, 34.1),
        Leaning(-95.5, 65.6),
        Leaning(-113.7, 6.3),
        Leaning(114.9, 7.0),
        Leaning(-155.2, 77.0),
        Leaning(95.5, 65.8),
        Leaning(-44.5, -13.9),
        Leaning(-99.8, 44.4),
        Leaning(84.5, -65.6),
        Leaning(-57.4, 57.5),
        Leaning(106.3, -13.6),
        Leaning(-123.8, -83.2),
        Leaning(135.5, 13.9),
        Leaning(123.2, -82.1),
        Leaning(-78.2, 53.0),
        Leaning(-159.7, -46.5),
        Leaning(-110.0, 80.5),
        Leaning(-125.9, -13.6),
        Leaning(42.5, 41.5),
        Leaning(75.2, 14.6),
        Leaning(-138.1, 45.3),
        Leaning(-104.4, -75.0),
        Leaning(-78.8, -44.8),
        Leaning(139.3, -37.0),
        Leaning(-37.9, 71.0),
        Leaning(122.6, -57.5),
        Leaning(139.2, 44.2),
        Leaning(104.0, -74.5),
        Leaning(-157.8, 25.0),
    ],
    second: &[
        1, 6, 48, 3, 11, 21, 40, 0, 38, 12, 26, 44, 23, 41, 15, 45, 5, 47, 4, 8, 25, 31, 14, 36,
        30, 49, 20, 19, 13, 39, 10, 27, 24, 43, 22, 28, 16, 18, 42, 46, 32, 37, 33, 17, 29, 34, 2,
        7, 9, 35, 91, 59, 69, 79, 77, 51, 98, 84, 92, 54, 81, 70, 97, 72, 56, 73, 74, 53, 61, 50,
        71, 60, 55, 90, 62, 95, 94, 88, 86, 67, 68, 76, 58, 57, 85, 99, 66, 64, 87, 93, 75, 82, 83,
        78, 63, 52, 65, 80, 96, 89,
    ],
};

#[cfg(test)]
#[path = "sphere_tests.rs"]
pub(crate) mod tests;
