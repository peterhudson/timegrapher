use super::*;
use crate::session::Position;

/// The times are the plan's on #3064: 11 s a move beside the 80 s in each
/// position.
#[test]
fn the_menu_says_how_long_each_size_takes() {
    let about = |size: SphereSize| {
        let words = size.picked_words(20.0, 60.0);
        let (_, time) = words.split_once("About ").unwrap();
        time.split_once(',').unwrap().0.to_string()
    };
    assert_eq!(
        SphereSize::ALL.map(about),
        ["1 h 20 min", "2 h 30 min", "5 h"]
    );
    assert_eq!(
        SphereSize::P50.picked_words(20.0, 300.0),
        "50 positions spread evenly over the sphere, the usual six among them. The stand visits \
         each one twice, in two different orders. About 9 h 10 min, a little longer where two \
         visits differ."
    );
    assert_eq!(SphereSize::P26.name(), "26 Positions");
}

#[test]
fn a_running_test_says_its_round_and_its_time_left() {
    let place = |step| SphereSize::P50.place_words(step, 104);
    assert_eq!(
        [0, 21, 49, 50, 99, 100, 103].map(place),
        [
            "Round 1: 1 of 50",
            "Round 1: 22 of 50",
            "Round 1: 50 of 50",
            "Round 2: 1 of 50",
            "Round 2: 50 of 50",
            "Third visits: 1 of 4",
            "Third visits: 4 of 4",
        ]
    );
    let left = |left_s, visits| left_words(left_s, visits, 20.0, 60.0);
    assert_eq!(left(42.0, 78), "About 2 h left");
    assert_eq!(left(42.0, 20), "About 30 min left");
    assert_eq!(left(0.0, 39), "About 1 h left");
    assert_eq!(left(42.0, 2), "About 4 min left");
    assert_eq!(left(5.0, 0), "About 1 min left");
}

#[test]
fn a_size_is_kept_as_its_number() {
    for size in SphereSize::ALL {
        let text = serde_json::to_string(&size).unwrap();
        assert_eq!(text, size.positions().to_string());
        assert_eq!(serde_json::from_str::<SphereSize>(&text).unwrap(), size);
    }
    assert!(serde_json::from_str::<SphereSize>("30").is_err());
}

/// Every stop is a key of its own, so a test's positions can be told apart
/// by it, and the rounds go to each twice.
#[test]
fn each_position_is_one_key_the_rounds_visit_twice() {
    for size in SphereSize::ALL {
        let keys = size.keys();
        assert_eq!(keys.len(), size.positions());
        let visits =
            |stops: Vec<Stop>, p: Position| stops.iter().filter(|s| s.key() == Some(p)).count();
        for &p in &keys {
            assert_eq!(visits(size.stops(), p), 1);
            assert_eq!(visits(size.move_through(), p), 1);
            assert_eq!(visits(size.two_rounds(), p), 2);
        }
    }
}
