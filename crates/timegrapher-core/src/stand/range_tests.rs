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
    let n = e.nearest().unwrap();
    assert!((n.rotation_deg - 222.0).abs() == 2.0 && n.tilt_deg == 0.0);
    assert_eq!(
        e.to_string(),
        format!(
            "Rotation +222°, tilt +0° isn't in the range the app has checked\n\
             Nearest checked: rotation {:+.0}°, tilt +0°.",
            n.rotation_deg
        )
    );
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
        .starts_with("Rotation +60°, tilt +40° isn't in the range the app has checked\n"));
}

#[test]
fn off_the_table_a_planned_move_is_refused() {
    let e = check(at(60.0, 30.0), &[(Role::Tilt, 0.0)], PLANNED).unwrap_err();
    assert_eq!(e, RangeRefusal::OffRange);
    assert_eq!(e.code(), "off_range");
    assert_eq!(
        e.to_string(),
        "The stand isn't at a position the app has checked, so it won't move\n\
         Jog it back to a position in Set Up, then try again."
    );
}

#[test]
fn past_the_range_nothing_moves() {
    let e = check(at(300.0, 0.0), &[(Role::Rotation, 0.0)], SET_UP).unwrap_err();
    assert_eq!(e.code(), "past_range");
    assert_eq!(
        e.to_string(),
        "The stand is past the range the app has checked\nJog it back to a position."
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
        "The rotation cable wind isn't known, so the stand won't turn itself back\n\
         Jog it back to 6 down."
    );
    // A return that tilts somewhere other than level leaves the range.
    let e = check(at(15.0, -15.0), &[(Role::Tilt, 30.0)], SET_UP).unwrap_err();
    assert_eq!(e.code(), "return_leaves_range");
    assert_eq!(
        e.to_string(),
        "The way back from here leaves the range the app has checked\nJog it back to a position."
    );
}
