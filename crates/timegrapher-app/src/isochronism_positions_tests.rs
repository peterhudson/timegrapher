use super::*;
use timegrapher_core::steadiness::PositionIsochronism;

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

/// One position's reading with a walk through `points` (hours,
/// amplitude, rate, thin), a visit each.
fn read_with(points: &[(f64, f64, f64, bool)]) -> PositionIsochronism {
    use timegrapher_core::walk::{IsochronismWalk, WalkPoint};
    PositionIsochronism {
        position: "DU".into(),
        visits: points.len(),
        curve: Err(timegrapher_core::steadiness::IsoShort::Short {
            readings: 0,
            full_steps: 0,
        }),
        walk: Some(IsochronismWalk {
            bin_s: 3600.0,
            points: points
                .iter()
                .map(|&(h, a, r, thin)| WalkPoint {
                    t_s: h * 3600.0,
                    rate_s_per_day: r,
                    amplitude_deg: a,
                    readings: 12,
                    amp_windows: 60,
                    rate_slots: 12,
                    amp_slots: 60,
                    thin,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
    }
}

fn row(read: &PositionIsochronism) -> PositionRow<'_> {
    PositionRow {
        name: "Dial Up".into(),
        read,
        walk: read
            .walk
            .as_ref()
            .and_then(timegrapher_core::steady_views::walk_view),
    }
}

/// The Walk's key says what a faded dot is when any position has one,
/// and nothing of it when none has; and counts the dots off the plot
/// against its axes, nothing when all are on it (Hugh 181).
#[test]
fn the_walk_key_names_thin_and_off_scale_dots() {
    let full = read_with(&[
        (0.0, 260.0, 2.0, false),
        (1.0, 250.0, 1.0, false),
        (2.0, 240.0, 0.0, false),
    ]);
    let thin = read_with(&[
        (0.0, 260.0, 2.0, false),
        (1.0, 250.0, 1.0, true),
        (2.0, 240.0, 0.0, false),
    ]);
    let wide = Some(((200.0, 300.0), (-10.0, 10.0)));
    let narrow = Some(((245.0, 300.0), (-10.0, 10.0)));
    assert_eq!(walk_notes(&[row(&full)], wide), Notes::default());
    assert_eq!(
        walk_notes(&[row(&full), row(&thin)], wide).thin,
        Some(walk_thin_key())
    );
    // One dot of each walk, at 240°, is left of 245°.
    let off = walk_notes(&[row(&full), row(&thin)], narrow).off;
    assert!(
        off.as_deref().is_some_and(|t| t.ends_with(": 2")),
        "{off:?}"
    );
    assert_eq!(walk_notes(&[row(&full), row(&thin)], wide).off, None);
    // In the key row after the positions, the thin key with its markers.
    let notes = walk_notes(&[row(&thin)], narrow);
    let keyed = entries(&[row(&thin)], true, notes);
    assert_eq!(keyed[0], Entry::Position(0, "Dial Up".into()));
    assert_eq!(keyed[1], Entry::Thin(walk_thin_key()));
    assert!(
        matches!(&keyed[2], Entry::Words(t) if t.ends_with(": 1")),
        "{keyed:?}"
    );
    // The Curve's key has no notes.
    assert_eq!(entries(&[row(&thin)], false, Notes::default()).len(), 1);
}
