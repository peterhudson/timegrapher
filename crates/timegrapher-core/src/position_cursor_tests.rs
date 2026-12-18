use super::*;

/// The order at 6 and at 10, as Hugh 200's spec lists it: Dial up, Dial
/// down, then round the dial from 6 down (12 at the top): 6, 9, 12 and 3
/// down, the 45° stops between them at 10.
#[test]
fn the_cursor_goes_dial_up_dial_down_then_round_from_6_down() {
    use Position as P;
    assert_eq!(order(false), [P::CH, P::CB, P::H12, P::H3, P::H6, P::H9]);
    assert_eq!(
        order(true),
        [
            P::CH,
            P::CB,
            P::H12,
            P::H1h30,
            P::H3,
            P::H4h30,
            P::H6,
            P::H7h30,
            P::H9,
            P::H10h30
        ]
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
