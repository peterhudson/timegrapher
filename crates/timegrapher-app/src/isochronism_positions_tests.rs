use super::*;

/// Ten positions, each a colour and marker no other has.
#[test]
fn no_two_of_ten_positions_look_alike() {
    for dark in [false, true] {
        let set = theme::palette(dark).position_series;
        let looks: Vec<_> = (0..MARKERS.len())
            .map(|i| (set[i % set.len()], MARKERS[i]))
            .collect();
        for (i, a) in looks.iter().enumerate() {
            for b in &looks[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }
}

/// The key wraps between entries, each whole on a line.
#[test]
fn the_key_wraps_between_entries() {
    assert_eq!(lines_for(&[], 10.0, 100.0), 1);
    assert_eq!(lines_for(&[40.0, 40.0], 10.0, 90.0), 1);
    assert_eq!(lines_for(&[40.0, 40.0], 10.0, 89.0), 2);
    assert_eq!(lines_for(&[40.0, 40.0, 40.0], 10.0, 90.0), 2);
    // One wider than the room still takes one line.
    assert_eq!(lines_for(&[200.0], 10.0, 90.0), 1);
}

/// A span over every one given; none with none.
#[test]
fn the_shared_span_covers_every_position() {
    assert_eq!(
        union([(200.0, 250.0), (180.0, 230.0)].into_iter()),
        Some((180.0, 250.0))
    );
    assert_eq!(union(std::iter::empty()), None);
}
