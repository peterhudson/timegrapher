use super::*;
use crate::position_names::PositionNames;

fn codes(ps: &[Position]) -> Vec<String> {
    ps.iter()
        .map(|p| p.short_in(PositionNames::HourDown))
        .collect()
}

/// The order at 6 and at 10, as Hugh 200's spec lists it: Dial up, Dial
/// down, then round the dial from 6 down.
#[test]
fn the_cursor_goes_dial_up_dial_down_then_round_from_6_down() {
    assert_eq!(codes(&order(false)), ["DU", "DD", "6D", "9D", "12D", "3D"]);
    assert_eq!(
        codes(&order(true)),
        ["DU", "DD", "6D", "7:30D", "9D", "10:30D", "12D", "1:30D", "3D", "4:30D"]
    );
}

/// Forward steps through the whole order and wraps to the first; back
/// goes the other way and wraps to the last.
#[test]
fn a_step_wraps_at_either_end() {
    for ten in [false, true] {
        let order = order(ten);
        let mut at = order[0];
        for want in order.iter().skip(1).chain(order.first()) {
            at = step(ten, at, true);
            assert_eq!(at, *want);
        }
        assert_eq!(step(ten, order[0], false), *order.last().unwrap());
        assert_eq!(step(ten, order[1], false), order[0]);
    }
}

/// Typed angles are in no order: forward is Dial up, back the last.
#[test]
fn from_typed_angles_a_step_starts_at_an_end() {
    let typed = crate::stop::Stop::typed("Wrist Out", 30.0, 90.0)
        .unwrap()
        .key()
        .unwrap();
    assert_eq!(step(false, typed, true), Position::CH);
    assert_eq!(step(false, typed, false), Position::H9);
}
