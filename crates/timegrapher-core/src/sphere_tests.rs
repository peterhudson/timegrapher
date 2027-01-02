use super::*;
use std::collections::HashSet;

pub(crate) const LISTS: [&SphereList; 3] = [&SPHERE_26, &SPHERE_50, &SPHERE_100];

/// The usual six are in every list and all ten in the 26, as named
/// positions; no two positions of a list share a name in any setting.
#[test]
fn each_list_has_the_usual_positions_and_no_name_twice() {
    for (list, n) in LISTS.into_iter().zip([26, 50, 100]) {
        let stops = list.stops();
        assert_eq!(stops.len(), n);
        let usual = if n == 26 { 10 } else { 6 };
        assert!(Position::TEN[..usual]
            .iter()
            .all(|p| stops.iter().any(|s| s == p)));
        assert_eq!(
            stops.iter().filter(|s| s.position().is_some()).count(),
            usual
        );
        for names in PositionNames::ALL {
            let all: HashSet<String> = list
                .first
                .iter()
                .map(|row| match row {
                    Named(p) => p.words_in(names),
                    row => leaning_words(row.angles(), names),
                })
                .collect();
            assert_eq!(all.len(), n, "{names:?}");
        }
    }
}

/// Names as the plan on #3064 gives them: the hour on top in Hour Up, the
/// hour down in the other three, and no lean where it rounds to none.
#[test]
fn a_leaning_position_is_named_by_its_hour_and_lean() {
    let words = |rotation_deg, tilt_deg, names| {
        leaning_words(
            Angles {
                tilt_deg,
                rotation_deg,
            },
            names,
        )
    };
    use PositionNames::{Crown, HourDown, HourUp, Pendant};
    for names in [Crown, HourDown, Pendant] {
        assert_eq!(words(125.0, 26.9, names), "1:30 Down, dial 22° up");
    }
    assert_eq!(words(125.0, 26.9, HourUp), "7:30 Up, dial 22° up");
    assert_eq!(words(-122.8, 85.9, HourDown), "12 Down, dial 57° down");
    assert_eq!(words(-30.0, -87.9, HourDown), "6 Down, dial 30° up");
    assert_eq!(words(56.3, -0.1, HourDown), "4 Down");
}

/// A take writes a leaning position by its name and angles; read back, it
/// is the same position.
#[test]
fn a_leaning_position_reads_back_from_a_take() {
    for stop in LISTS.iter().flat_map(|l| l.stops()) {
        let key = stop.key().unwrap();
        assert_eq!(Position::parse(key.code()), Some(key));
        assert_eq!(Stop::from(key), stop);
    }
}

/// Round 2 visits every position once, with at least half as many stops as
/// positions between a position's two visits.
#[test]
fn the_second_round_has_every_position_half_a_round_later() {
    for list in LISTS {
        let n = list.first.len();
        let second = list.second_round();
        assert_eq!(second.len(), n);
        assert_eq!(second.iter().collect::<HashSet<_>>().len(), n);
        for (at, &row) in second.iter().enumerate() {
            assert!(n + at - row > n / 2, "row {row} of {n}");
        }
    }
}

/// The positions are spread evenly: the distance to the nearest neighbour,
/// degrees, and the tiles' shares against an even one, as their areas
/// worked out exactly outside this code give them.
#[test]
fn the_positions_are_spread_evenly() {
    for (list, near, share) in [
        (&SPHERE_26, [38.0, 41.0], [0.88, 1.07]),
        (&SPHERE_50, [28.0, 30.0], [0.94, 1.10]),
        (&SPHERE_100, [20.0, 22.0], [0.91, 1.13]),
    ] {
        let sides: Vec<_> = list.first.iter().map(|r| up_side(r.angles())).collect();
        let nearest: Vec<f64> = (0..sides.len())
            .map(|i| {
                let closest = (0..sides.len())
                    .filter(|&j| j != i)
                    .map(|j| dot(sides[i], sides[j]))
                    .fold(-1.0, f64::max);
                closest.acos().to_degrees()
            })
            .collect();
        assert_eq!(ends(&nearest).map(f64::round), near);
        let shares = list.shares();
        assert!((shares.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        let even: Vec<f64> = shares.iter().map(|s| s * sides.len() as f64).collect();
        for (got, want) in ends(&even).into_iter().zip(share) {
            assert!((got - want).abs() < 0.01, "{got} for {want}");
        }
    }
}

fn ends(v: &[f64]) -> [f64; 2] {
    [
        v.iter().copied().fold(f64::INFINITY, f64::min),
        v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    ]
}

/// Tiles of uneven, known size: of dial up, 12 up and 6 up, dial up's is
/// the quarter of the sphere between the two planes halfway to the others,
/// and those have three eighths each.
#[test]
fn a_tiles_share_is_its_part_of_the_sphere() {
    let got = shares(&[[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]]);
    for (got, want) in got.into_iter().zip([0.25, 0.375, 0.375]) {
        assert!((got - want).abs() < 1e-3, "{got} for {want}");
    }
}
