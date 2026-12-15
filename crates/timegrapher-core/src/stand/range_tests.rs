//! The planner's range checks (Norm 200 on #3183, 7667879601 and
//! 7668454528), with Ike 92's words (7668460191), whole.

use super::*;

fn at(rotation_deg: f64, tilt_deg: f64) -> Angles {
    Angles {
        tilt_deg,
        rotation_deg,
    }
}

const PLANNED: Mode = Mode::Planned;
const SET_UP: Mode = Mode::SetUpReturn { wind_known: true };

#[test]
fn moves_keep_to_the_range() {
    let level = [(Role::Tilt, 0.0)];
    assert_eq!(check(at(0.6, -0.3), &level, PLANNED), Ok(()));
    let through = [
        (Role::Tilt, 0.0),
        (Role::Rotation, 230.0),
        (Role::Tilt, 0.0),
    ];
    assert_eq!(check(at(210.0, 0.0), &through, PLANNED), Ok(()));
    let dial_up = [
        (Role::Tilt, 0.0),
        (Role::Rotation, 90.0),
        (Role::Tilt, 90.0),
    ];
    assert_eq!(check(at(0.0, 0.0), &dial_up, PLANNED), Ok(()));
    assert!(in_range(at(90.0, 90.0)) && !in_range(at(222.0, 0.0)));
}

#[test]
fn a_stop_at_222_is_refused_naming_the_nearest() {
    let to_222 = [(Role::Tilt, 0.0), (Role::Rotation, 222.0)];
    let e = check(at(210.0, 0.0), &to_222, PLANNED).unwrap_err();
    assert_eq!(e.code(), "typed_off_range");
    // +224° beside it is passable only, never a stop: the nearest is +220°.
    assert_eq!(e.nearest(), Some(at(220.0, 0.0)));
    assert_eq!(
        e.to_string(),
        "Rotation +222°, tilt 0° isn't checked\nNearest checked: rotation +220°, tilt 0°."
    );
}

/// Angles read as typed: 0° unsigned, the app's minus sign, and one
/// decimal when not whole, so a refused +238.4° never reads as +238°.
#[test]
fn angles_in_the_words_are_as_typed() {
    let e = off_range(at(238.4, -0.04));
    assert_eq!(
        e.to_string().lines().next(),
        Some("Rotation +238.4°, tilt 0° isn't checked")
    );
    let e = off_range(at(-202.5, 41.0));
    assert!(e
        .to_string()
        .starts_with("Rotation \u{2212}202.5°, tilt +41° isn't checked"));
}

/// Every refusal's first line fits the status bar, which shows line 1
/// alone and cuts it past 47 characters, at the widest angles (Hugh 172
/// on #3144, 7675718858).
#[test]
fn every_first_line_fits_the_status_bar() {
    let wide = at(-136.5, -90.5);
    let all = [
        RangeRefusal::OffRange,
        RangeRefusal::WindNotKnown,
        RangeRefusal::ReturnLeavesRange,
        RangeRefusal::PastRange,
        RangeRefusal::TypedOffRange {
            at: wide,
            nearest: Some(wide),
        },
    ];
    for r in all {
        let text = r.to_string();
        let first = text.lines().next().unwrap_or_default();
        assert!(first.chars().count() <= 47, "{first:?}");
    }
}

#[test]
fn a_tilt_off_the_swept_lines_is_refused_naming_the_nearest() {
    let steps = [
        (Role::Tilt, 0.0),
        (Role::Rotation, 60.0),
        (Role::Tilt, 40.0),
    ];
    let e = check(at(0.0, 0.0), &steps, PLANNED).unwrap_err();
    assert_eq!(e.code(), "typed_off_range");
    assert!(e
        .to_string()
        .starts_with("Rotation +60°, tilt +40° isn't checked\n"));
}

#[test]
fn off_the_table_a_planned_move_is_refused() {
    let e = check(at(60.0, 30.0), &[(Role::Tilt, 0.0)], PLANNED).unwrap_err();
    assert_eq!(e, RangeRefusal::OffRange);
    assert_eq!(e.code(), "off_range");
    assert_eq!(
        e.to_string(),
        "The stand isn't at a checked position\n\
         It won't move from here. Jog it back to a position in Set Up, then try again."
    );
}

#[test]
fn past_the_range_nothing_moves() {
    let e = check(at(300.0, 0.0), &[(Role::Rotation, 0.0)], SET_UP).unwrap_err();
    assert_eq!(e.code(), "past_range");
    assert_eq!(
        e.to_string(),
        "The stand is past the checked range\nJog it back to a position."
    );
}

#[test]
fn set_up_returns_level_then_straight_to_a_stop() {
    let back = [(Role::Tilt, 0.0), (Role::Rotation, 0.0), (Role::Tilt, 0.0)];
    assert_eq!(check(at(15.0, -15.0), &[(Role::Tilt, 0.0)], SET_UP), Ok(()));
    assert_eq!(check(at(15.0, -15.0), &back, SET_UP), Ok(()));
    let unknown = Mode::SetUpReturn { wind_known: false };
    let e = check(at(15.0, -15.0), &back, unknown).unwrap_err();
    assert_eq!(e.code(), "wind_not_known");
    assert_eq!(
        e.to_string(),
        "The rotation cable wind isn't known\n\
         The stand won't turn itself back. Jog it back to 6 down."
    );
    // A return that tilts somewhere other than level leaves the range.
    let e = check(at(15.0, -15.0), &[(Role::Tilt, 30.0)], SET_UP).unwrap_err();
    assert_eq!(e.code(), "return_leaves_range");
    assert_eq!(
        e.to_string(),
        "The way back leaves the checked range\nJog it back to a position."
    );
}

/// A tilt-only return to a rotation between a stop and a pass-only
/// state is refused: both grid neighbours must be stops (Vernon 308 on
/// #3144, 7676729753 item 3).
#[test]
fn a_tilt_only_return_beside_a_pass_only_state_is_refused() {
    let e = check(at(221.0, 30.0), &[(Role::Tilt, 0.0)], SET_UP).unwrap_err();
    assert_eq!(e.code(), "typed_off_range");
    assert_eq!(
        e.to_string(),
        "Rotation +221°, tilt 0° isn't checked\nNearest checked: rotation +220°, tilt 0°."
    );
}

/// A return whose rotation leg passes a state outside the table is
/// refused, though it ends at a stop (Vernon 308 on #3144, 7676729753
/// item 4).
#[test]
fn a_return_leg_through_a_state_off_the_table_is_refused() {
    let back = [(Role::Tilt, 0.0), (Role::Rotation, 0.0), (Role::Tilt, 0.0)];
    assert_eq!(
        check(at(239.5, 30.0), &back, SET_UP),
        Err(RangeRefusal::ReturnLeavesRange)
    );
}

/// A return whose tilt reads within the margin of level counts as level
/// already: off the table near +223°, it is refused for its place, not
/// its way (Vernon 308 on #3144, 7677511420 item 7).
#[test]
fn a_return_already_level_is_refused_for_its_place() {
    let e = check(at(223.0, 1.0), &[(Role::Tilt, 0.0)], SET_UP).unwrap_err();
    assert_eq!(e.code(), "typed_off_range");
    assert_eq!(
        e.to_string().lines().next(),
        Some("Rotation +223°, tilt 0° isn't checked")
    );
}
