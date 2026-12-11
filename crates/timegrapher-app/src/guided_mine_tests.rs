//! A Positions Test of My List (#3062, step A1c).

use super::tests::{six_readings, ten_readings};
use super::*;

/// My List's stops in its order, with a reading each as a test of them
/// would read them (#3062, step A1c).
fn my_list_test() -> (Vec<Stop>, Test) {
    let order = [Position::CrownUp, Position::DialUp, Position::Up7h30];
    let stops: Vec<Stop> = order.iter().map(|p| p.core().into()).collect();
    let mut t = Test::of_stops(&stops).expect("a list of named positions runs");
    let readings: Vec<Reading> = ten_readings()
        .into_iter()
        .take(3)
        .zip(order)
        .map(|(mut r, p)| {
            r.position = p.core();
            r.label = p.code().into();
            r
        })
        .collect();
    t.readings = Some(readings);
    (stops, t)
}

/// A test of My List runs its stops in its order, names itself by its
/// count when done, and keeps the stops with its results, so its 24 hour
/// half runs them again in that order and its kept table rows are its
/// own; none for no stops, or for typed angles until step A1d.
#[test]
fn a_my_list_test_runs_and_keeps_its_stops() {
    let (stops, t) = my_list_test();
    assert_eq!(t.list(), List::Mine);
    assert_eq!(
        t.order(),
        [Position::CrownUp, Position::DialUp, Position::Up7h30]
    );
    assert_eq!(t.stops(), stops);
    assert_eq!(turn_title(&t, 2), "All 3 stops measured");
    let one = Test::of_stops(&stops[..1]).unwrap();
    assert_eq!(turn_title(&one, 0), "The test's one stop measured");
    assert!(Test::of_stops(&[]).is_none());
    let mut typed = stops.clone();
    typed.push(Stop::typed("Wrist Out", 30.0, 90.0).unwrap());
    assert!(Test::of_stops(&typed).is_none());

    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
    };
    let full = t.kept(&about).expect("a Positions Test keeps its results");
    assert_eq!(full.stops, stops);
    assert_eq!(full.list(), List::Mine);
    let json = full.to_json();
    assert!(
        json.contains("\"stops\": [\n    \"3H\",\n    \"CH\",\n    \"7H30\"\n  ]"),
        "{json}"
    );
    let back: FullWind = serde_json::from_str(&json).unwrap();
    assert_eq!(back, full);
    assert_eq!(kept_table(&full).order, t.order());

    let half = Test::after(full.clone());
    assert_eq!(half.list(), List::Mine);
    assert_eq!(half.order(), t.order());
    assert!(half.full.is_some());
    let none = (false, false, false);
    assert_eq!(
        about_text_for(None, Some(&full), none, (List::Six, "Dial Up")),
        "Start Test runs the same stops again, in the same order, and sets them against these \
         results."
    );
    assert_eq!(
        about_text_for(None, None, none, (List::Mine, "Crown Up")),
        "New Test leads you through the stops of My List."
    );
    // Set up by New Test, it names the stop the test begins in (Walter
    // 204).
    assert_eq!(
        about_text_for(None, None, (true, false, true), (List::Mine, "Crown Up")),
        "Wind the watch, then press Start Test on the Listen card. It begins in Crown Up."
    );

    // The six and ten keep no stops, as every file before.
    let mut six = Test::of_list(List::Six);
    six.readings = Some(six_readings());
    let kept = six.kept(&about).unwrap();
    assert!(kept.stops.is_empty());
    assert!(!kept.to_json().contains("stops"));
    assert_eq!(Test::after(kept).list(), List::Six);
}

/// A results file whose `stops` this build can't read (a later build's
/// stop) still opens, its positions the list (Felix 49).
#[test]
fn a_later_builds_stops_leave_the_results_readable() {
    let (_, t) = my_list_test();
    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
    };
    let json = t.kept(&about).unwrap().to_json();
    let later = json.replace("\"7H30\"\n  ]", "\"7H30\",\n    {\"dial_deg\": 7.0}\n  ]");
    assert_ne!(later, json);
    let back: FullWind = serde_json::from_str(&later).unwrap();
    assert!(back.stops.is_empty());
    assert_eq!(back.positions.len(), 3);
}
