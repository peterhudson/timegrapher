//! The stand's operating range (#3183; Norm 200 on #3183, 7667879601):
//! every move the planner, park and `timegrapher stand move` make is
//! checked against the one table the stand model's sweep builds offline,
//! the same decision the model's confirm check uses. Nothing is solved
//! here.

use timegrapher_stand_model::range as model;
use timegrapher_stand_model::State;

use super::geometry::{Angles, Role};

/// The margin the range keeps inside a real cable fault, degrees: a
/// stand resting within it of a stop is at that stop (Norm 200 on #3182,
/// 7667824045, and on #3183).
pub(crate) const RANGE_MARGIN_DEG: f64 = model::RANGE_MARGIN_DEG;

fn state(a: Angles) -> State {
    State::servos(a.rotation_deg, a.tilt_deg)
}

/// Whether the stand may stop at `a`.
pub(crate) fn in_range(a: Angles) -> bool {
    model::in_operating_range(&state(a))
}

/// Why a move is refused: the stand isn't at a stop of the range, a stop
/// isn't in it, or the way leaves it. Nothing moved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RangeRefusal {
    /// The stand reads more than [`RANGE_MARGIN_DEG`] from every stop.
    NotAtAStop(Angles),
    /// A stop or turn-back point of the move isn't a stop of the range.
    NotAStop(Angles),
    /// The way passes a state outside the range.
    Leaves(Angles),
}

impl std::fmt::Display for RangeRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let at = |a: &Angles| format!("rotation {:+.1}°, tilt {:+.1}°", a.rotation_deg, a.tilt_deg);
        match self {
            RangeRefusal::NotAtAStop(a) => write!(
                f,
                "the stand reads {}, outside its operating range: jog it back to a position",
                at(a)
            ),
            RangeRefusal::NotAStop(a) => write!(
                f,
                "{} is not a stop in the stand's operating range: the cables aren't known to \
                 hold there",
                at(a)
            ),
            RangeRefusal::Leaves(a) => write!(
                f,
                "the way passes {}, outside the stand's operating range",
                at(a)
            ),
        }
    }
}

fn angles(s: &State) -> Angles {
    Angles {
        tilt_deg: s.tilt_deg,
        rotation_deg: s.rotation_deg,
    }
}

/// Whether the stand, reading `from`, may make `steps` in order (each a
/// servo and the angle it goes to): from the stop nearest `from` within
/// [`RANGE_MARGIN_DEG`], every point where a servo stops is a stop of the
/// range and every state passed is in it.
pub(crate) fn check(from: Angles, steps: &[(Role, f64)]) -> Result<(), RangeRefusal> {
    let start = model::nearest_stop(&state(from), RANGE_MARGIN_DEG)
        .ok_or(RangeRefusal::NotAtAStop(from))?;
    let mut points = vec![start];
    let mut now = start;
    for &(role, deg) in steps {
        let mut next = now;
        match role {
            Role::Tilt => next.tilt_deg = deg,
            Role::Rotation => next.rotation_deg = deg,
        }
        // A servo already within the margin of its angle isn't moved.
        let moved = (next.tilt_deg - now.tilt_deg).abs() > RANGE_MARGIN_DEG
            || (next.rotation_deg - now.rotation_deg).abs() > RANGE_MARGIN_DEG;
        if moved {
            points.push(next);
            now = next;
        }
    }
    if points.len() < 2 {
        return Ok(());
    }
    model::route(&points).map_err(|e| match e {
        model::RouteError::NotAStop(s) | model::RouteError::BothServos(s, _) => {
            RangeRefusal::NotAStop(angles(&s))
        }
        model::RouteError::Leaves(s) => RangeRefusal::Leaves(angles(&s)),
        model::RouteError::TooShort => RangeRefusal::NotAStop(angles(&start)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(rotation_deg: f64, tilt_deg: f64) -> Angles {
        Angles {
            tilt_deg,
            rotation_deg,
        }
    }

    /// The planner's checks (Norm 200 on #3183): +222° is passed but never
    /// a stop; a stand reading off a stop by a servo's sag is at it; one
    /// off the range moves nowhere.
    #[test]
    fn moves_keep_to_the_range() {
        let level = [(Role::Tilt, 0.0)];
        assert_eq!(check(at(0.6, -0.3), &level), Ok(()));
        let through = [
            (Role::Tilt, 0.0),
            (Role::Rotation, 230.0),
            (Role::Tilt, 0.0),
        ];
        assert_eq!(check(at(210.0, 0.0), &through), Ok(()));
        let to_222 = [(Role::Tilt, 0.0), (Role::Rotation, 222.0)];
        assert_eq!(
            check(at(210.0, 0.0), &to_222),
            Err(RangeRefusal::NotAStop(at(222.0, 0.0)))
        );
        let past_end = [(Role::Rotation, 300.0)];
        assert!(check(at(0.0, 0.0), &past_end).is_err());
        assert_eq!(
            check(at(300.0, 0.0), &level),
            Err(RangeRefusal::NotAtAStop(at(300.0, 0.0)))
        );
        let dial_up = [
            (Role::Tilt, 0.0),
            (Role::Rotation, 90.0),
            (Role::Tilt, 90.0),
        ];
        assert_eq!(check(at(0.0, 0.0), &dial_up), Ok(()));
        assert!(in_range(at(90.0, 90.0)) && !in_range(at(222.0, 0.0)));
    }
}
