//! The stand's operating range (#3183; Norm 200 on #3183, 7667879601 and
//! 7668454528): every move the planner, park and `timegrapher stand move`
//! make is checked against the one table the stand model's sweep builds
//! offline, the same decision the model's confirm check uses. Nothing is
//! solved here. The refusals' words are Ike 92's (7668460191).

use timegrapher_stand_model::range as model;
use timegrapher_stand_model::State;

use super::geometry::{Angles, Role, Stand};
use super::turn::TurnError;
use crate::stop::Stop;

use super::controller::RANGE_MARGIN_DEG;
use super::turn::READBACK_DEG;

fn state(a: Angles) -> State {
    State::servos(a.rotation_deg, a.tilt_deg)
}

fn angles(s: &State) -> Angles {
    Angles {
        tilt_deg: s.tilt_deg,
        rotation_deg: s.rotation_deg,
    }
}

/// Whether the stand may stop at `a`.
pub(crate) fn in_range(a: Angles) -> bool {
    model::in_operating_range(&state(a))
}

/// How a move is checked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mode {
    /// A test's turn, park, or `timegrapher stand move`: from a stop only.
    Planned,
    /// Set Up's return after the person has jogged: it may start off the
    /// table, tilt to 0 and then turn straight to a stop at tilt 0, if
    /// the rotation cable wind is known (Norm 200, 7668454528 item 1).
    SetUpReturn { wind_known: bool },
}

impl Mode {
    /// A Set Up return needs the rotation cable wind before any move
    /// off the table, including a move to centre a seam.
    pub(super) fn return_wind(self) -> Result<(), RangeRefusal> {
        match self {
            Self::SetUpReturn { wind_known: false } => Err(RangeRefusal::WindNotKnown),
            _ => Ok(()),
        }
    }
}

/// Why a move is refused. Nothing moved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RangeRefusal {
    /// The stand reads more than [`RANGE_MARGIN_DEG`] from every stop,
    /// inside the range's ends.
    OffRange,
    /// Set Up's return, with the rotation cable wind not known.
    WindNotKnown,
    /// Set Up's return, its way leaving the range.
    ReturnLeavesRange,
    /// The stand reads past the range's ends.
    PastRange,
    /// A stop (typed, or a position's angles) that isn't in the range,
    /// and the nearest stop that is.
    TypedOffRange { at: Angles, nearest: Option<Angles> },
}

impl RangeRefusal {
    /// The CLI's `refused` key for this refusal.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            RangeRefusal::OffRange => "off_range",
            RangeRefusal::WindNotKnown => "wind_not_known",
            RangeRefusal::ReturnLeavesRange => "return_leaves_range",
            RangeRefusal::PastRange => "past_range",
            RangeRefusal::TypedOffRange { .. } => "typed_off_range",
        }
    }

    /// The nearest stop in range, where the refusal names one.
    pub(crate) fn nearest(&self) -> Option<Angles> {
        match self {
            RangeRefusal::TypedOffRange { nearest, .. } => *nearest,
            _ => None,
        }
    }
}

/// An angle in the refusals' words: signed with the app's minus sign,
/// 0° unsigned, whole degrees when whole and one decimal otherwise, so a
/// refused +238.4° never reads as the +238° the range holds (Hugh 172 on
/// #3144, 7675718858).
fn deg(x: f64) -> String {
    let tenths = (x * 10.0).round() / 10.0;
    let body = match tenths.fract() == 0.0 {
        true => format!("{:.0}", tenths.abs()),
        false => format!("{:.1}", tenths.abs()),
    };
    match tenths {
        t if t > 0.0 => format!("+{body}°"),
        t if t < 0.0 => format!("\u{2212}{body}°"),
        _ => "0°".to_string(),
    }
}

impl std::fmt::Display for RangeRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Line 1 stays within the status bar's 47 characters; line 2
        // says why and what to do (Hugh 172 on #3144, 7675718858).
        match self {
            RangeRefusal::OffRange => write!(
                f,
                "The stand isn't at a checked position\n\
                 It won't move from here. Jog it back to a position in Set Up, then try again."
            ),
            RangeRefusal::WindNotKnown => write!(
                f,
                "The rotation cable wind isn't known\n\
                 The stand won't turn itself back. Jog it back to 6 down."
            ),
            RangeRefusal::ReturnLeavesRange => write!(
                f,
                "The way back leaves the checked range\nJog it back to a position."
            ),
            RangeRefusal::PastRange => write!(
                f,
                "The stand is past the checked range\nJog it back to a position."
            ),
            RangeRefusal::TypedOffRange { at, nearest } => {
                write!(
                    f,
                    "Rotation {}, tilt {} isn't checked",
                    deg(at.rotation_deg),
                    deg(at.tilt_deg)
                )?;
                if let Some(n) = nearest {
                    write!(
                        f,
                        "\nNearest checked: rotation {}, tilt {}.",
                        deg(n.rotation_deg),
                        deg(n.tilt_deg)
                    )?;
                }
                Ok(())
            }
        }
    }
}

/// How far to look for the nearest stop to name, degrees.
const NEAREST_WITHIN_DEG: f64 = 360.0;

/// The refusal of a stop `at` off the range, naming the nearest stop.
pub(crate) fn off_range(at: Angles) -> RangeRefusal {
    RangeRefusal::TypedOffRange {
        at,
        nearest: model::nearest_stop(&state(at), NEAREST_WITHIN_DEG).map(|s| angles(&s)),
    }
}

/// The points where a servo stops, from `start`: each step that moves a
/// servo more than [`RANGE_MARGIN_DEG`] adds one.
fn points(start: State, steps: &[(Role, f64)]) -> Vec<State> {
    let mut out = vec![start];
    let mut now = start;
    for &(role, deg) in steps {
        let mut next = now;
        match role {
            Role::Tilt => next.tilt_deg = deg,
            Role::Rotation => next.rotation_deg = deg,
        }
        let moved = (next.tilt_deg - now.tilt_deg).abs() > RANGE_MARGIN_DEG
            || (next.rotation_deg - now.rotation_deg).abs() > RANGE_MARGIN_DEG;
        if moved {
            out.push(next);
            now = next;
        }
    }
    out
}

/// Set Up's return from `from`, off the table: a tilt to 0, then one
/// rotation leg at tilt 0 to a stop, every state on the way at tilt 0 in
/// range, the tilt leg's rotation included (condition b).
fn set_up_return(from: Angles, steps: &[(Role, f64)]) -> Result<(), RangeRefusal> {
    let level = State::servos(from.rotation_deg, 0.0);
    let mut pts = points(state(from), steps);
    if (from.tilt_deg).abs() <= RANGE_MARGIN_DEG {
        pts[0] = level;
    }
    let after_tilt = match pts.get(1) {
        Some(p) if pts[0] != level && *p == level => 1,
        _ if pts[0] == level => 0,
        _ => return Err(RangeRefusal::ReturnLeavesRange),
    };
    let rest = &pts[after_tilt..];
    if rest.len() > 2 || rest.iter().any(|p| p.tilt_deg != 0.0) {
        return Err(RangeRefusal::ReturnLeavesRange);
    }
    let end = *rest.last().unwrap_or(&level);
    // A tilt-only return stops at the rotation the stand reads, which a
    // servo's counts put off the table's tenths: its two grid neighbours
    // at tilt 0 must be stops.
    let stops = match end == level {
        true => {
            let below = (level.rotation_deg / 2.0).floor() * 2.0;
            [below, below + 2.0]
                .iter()
                .all(|r| model::in_operating_range(&State::servos(*r, 0.0)))
        }
        false => model::in_operating_range(&end),
    };
    if !stops {
        return Err(off_range(angles(&end)));
    }
    // Every 2° state from the tilt leg's rotation to the stop, and the
    // grid states either side of an off-grid start, is in range.
    let (a, b) = (level.rotation_deg, end.rotation_deg);
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let first = (lo / 2.0).floor() as i32;
    let last = (hi / 2.0).ceil() as i32;
    let leaves = (first..=last).any(|k| !model::passable(&State::servos(f64::from(k) * 2.0, 0.0)));
    if leaves {
        return Err(RangeRefusal::ReturnLeavesRange);
    }
    Ok(())
}

/// Whether the stand, reading `from`, may make `steps` in order (each a
/// servo and the angle it goes to). From the stop nearest `from` within
/// [`RANGE_MARGIN_DEG`]: every point where a servo stops is a stop of the
/// range, and every state passed is in it. Off the table, only Set Up's
/// return may move ([`Mode::SetUpReturn`]).
pub(crate) fn check(from: Angles, steps: &[(Role, f64)], mode: Mode) -> Result<(), RangeRefusal> {
    let Some(start) = model::nearest_stop(&state(from), RANGE_MARGIN_DEG) else {
        let inside = model::rotation_span().is_some_and(|(lo, hi)| {
            (lo - RANGE_MARGIN_DEG..=hi + RANGE_MARGIN_DEG).contains(&from.rotation_deg)
        });
        return match mode {
            _ if !inside => Err(RangeRefusal::PastRange),
            Mode::Planned => Err(RangeRefusal::OffRange),
            Mode::SetUpReturn { .. } => {
                mode.return_wind()?;
                set_up_return(from, steps)
            }
        };
    };
    let pts = points(start, steps);
    if pts.len() < 2 {
        return Ok(());
    }
    model::route(&pts).map_err(|e| match e {
        model::RouteError::NotAStop(s)
        | model::RouteError::BothServos(s, _)
        | model::RouteError::Leaves(s) => off_range(angles(&s)),
        model::RouteError::TooShort => RangeRefusal::OffRange,
    })
}

/// Where `stand` holds the watch at `stop`, any stop, if it can turn
/// there (Norm 200 on #3144, 7676648348 item 1): its angles placed in
/// the limits give or take whole turns, as the turn places them, the
/// rotation first, then the tilt, and that place a stop of the range.
/// The one check of a stop: a turn, `Turner::reaches`, Set Up's reach
/// lines and the check before Start all call it. A named position the
/// limits miss is refused as a turn to it is; typed angles off the range
/// as typed ([`RangeRefusal::TypedOffRange`]); a position or dial stop
/// the limits place off the range names the place in range that would
/// hold it ([`TurnError::StopOff`]).
pub(crate) fn stop_ok(stand: &Stand, stop: &Stop) -> Result<Angles, TurnError> {
    let to = super::turn::target(stand, stop)?;
    let mut placed = [0.0; 2];
    for (k, (role, deg)) in [(Role::Rotation, to.rotation_deg), (Role::Tilt, to.tilt_deg)]
        .into_iter()
        .enumerate()
    {
        let limits = stand.axis(role).limits();
        placed[k] = limits
            .place(deg)
            .ok_or_else(|| super::turn::beyond(stop, role, deg, limits))?;
    }
    let at = Angles {
        rotation_deg: placed[0],
        tilt_deg: placed[1],
    };
    match (in_range(at), stop) {
        (true, _) => Ok(at),
        (false, Stop::Typed { .. }) => Err(TurnError::Range(off_range(at))),
        (false, _) => Err(TurnError::StopOff {
            stop: stop.clone(),
            placed: at,
            hold: hold(at),
        }),
    }
}

/// The place that would hold a stop placed off the range at `at`: its
/// rotation a whole turn either way, at the same tilt, that is a stop of
/// the range, the smaller angle first; none when neither is (Norm 200 on
/// #3144, 7676648348 item 2).
pub(crate) fn hold(at: Angles) -> Option<Angles> {
    let mut forms = [at.rotation_deg - 360.0, at.rotation_deg + 360.0];
    forms.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    forms
        .into_iter()
        .map(|rotation_deg| Angles {
            rotation_deg,
            tilt_deg: at.tilt_deg,
        })
        .find(|a| in_range(*a))
}

/// Whether a turn moves the rotation: it travels more than
/// [`READBACK_DEG`] to get where it goes. The turn (`ordered_move`) and
/// the check before Start both ask this.
pub(crate) fn rotation_turns(travel_deg: f64) -> bool {
    travel_deg > READBACK_DEG
}

/// The steps a turn to `to` makes, in the one order a stand moves (Norm
/// 166 on #3030): with the rotation turning, the tilt to 0, the
/// rotation, then the tilt; else the tilt alone. `ordered_move` and the
/// check before Start both build their steps here (Norm 200 on #3144,
/// 7677382311 item 1).
pub(crate) fn steps(rotation_turns: bool, to: Angles) -> Vec<(Role, f64)> {
    let mut out = Vec::new();
    if rotation_turns {
        out.push((Role::Tilt, 0.0));
        out.push((Role::Rotation, to.rotation_deg));
    }
    out.push((Role::Tilt, to.tilt_deg));
    out
}

/// Why a test can't start on `stand` with `stops` in its order (Norm
/// 200 on #3144, 7676648348 item 3, 7677382311 item 2): each stop
/// through [`stop_ok`], every refusal counted, and each turn from one
/// stop to the next through the turn's own [`check`]. The stops refused,
/// in order; or, with none, the first stop whose way there leaves the
/// range.
pub(crate) fn order_refusal(stand: &Stand, stops: &[Stop]) -> Result<(), OrderRefused> {
    let mut refused = Vec::new();
    let mut way = None;
    let mut from: Option<Angles> = None;
    for stop in stops {
        match stop_ok(stand, stop) {
            Ok(at) => {
                if let Some(f) = from {
                    let turns = rotation_turns((at.rotation_deg - f.rotation_deg).abs());
                    if way.is_none() && check(f, &steps(turns, at), Mode::Planned).is_err() {
                        way = Some(stop.clone());
                    }
                }
                from = Some(at);
            }
            Err(e) => {
                refused.push(e);
                from = None;
            }
        }
    }
    match (refused.is_empty(), way) {
        (false, _) => Err(OrderRefused::Stops(refused)),
        (true, Some(stop)) => Err(OrderRefused::Way(stop)),
        (true, None) => Ok(()),
    }
}

/// Why a test's order is refused before it starts.
#[derive(Debug)]
pub(crate) enum OrderRefused {
    /// Stops the stand can't turn to, each refusal as a turn to it would
    /// give it, in the test's order.
    Stops(Vec<TurnError>),
    /// The first stop whose way there leaves the range.
    Way(Stop),
}

/// An angle as the refusals give it ([`deg`]), for the words elsewhere.
pub(crate) fn deg_words(x: f64) -> String {
    deg(x)
}

#[cfg(test)]
#[path = "range_tests.rs"]
mod tests;
