//! How the watch faces the watchmaker in each test position, and how it
//! is turned from one position to the next: what a guided test's step
//! drawing shows (#2672, Hugh's spec amendment, section 8). One answer
//! for the app's drawing and any agent surface, so no surface works out a
//! face, a crown's side or a turn for itself.
//!
//! Upright, the watch is seen from the dial, turned so the hour named is
//! at the top. Lying, it is seen from above: the dial for dial up, the
//! case back for dial down. Angles are degrees clockwise from the top of
//! the drawing.

use crate::session::Position;

/// Which side of the watch faces the watchmaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Face {
    Dial,
    Back,
}

/// How the watch is seen in one position.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Pose {
    /// The side facing the watchmaker.
    pub face: Face,
    /// The hour at the top, degrees clockwise from 12H on the dial;
    /// `None` lying flat.
    pub top_deg: Option<f64>,
    /// The hour at the top as the stand names it, "9H" or "10H30"
    /// ([`Position::code`], from [`crate::session::HOUR_CODES`]); `None`
    /// lying flat.
    pub top_code: Option<&'static str>,
    /// Where the crown is on the drawing, degrees clockwise from its top:
    /// 0 above, 90 right, 180 below, 270 left. Lying flat, the top of the
    /// drawing is the side away from the watchmaker.
    pub crown_deg: f64,
}

/// The crown's place on the dial: 3H, 90° clockwise from 12H.
const CROWN_ON_DIAL_DEG: f64 = 90.0;

/// How `p` is seen. Dial up shows the dial with the crown on the right;
/// dial down the back, which mirrors it, so the crown is on the left.
/// Upright, the dial-up view turned so the hour at the top is up: the
/// crown moves round by the same angle.
pub fn pose(p: Position) -> Pose {
    match p.top_deg() {
        Some(top) => Pose {
            face: Face::Dial,
            top_deg: Some(top),
            top_code: Some(p.code()),
            crown_deg: (CROWN_ON_DIAL_DEG - top).rem_euclid(360.0),
        },
        None => {
            let face = if p == Position::CB {
                Face::Back
            } else {
                Face::Dial
            };
            Pose {
                face,
                top_deg: None,
                top_code: None,
                crown_deg: match face {
                    Face::Dial => CROWN_ON_DIAL_DEG,
                    Face::Back => (360.0 - CROWN_ON_DIAL_DEG).rem_euclid(360.0),
                },
            }
        }
    }
}

/// How the watch is moved from one position to the next.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Turn {
    /// Lying flat, turned over onto its other side.
    TurnOver,
    /// From lying flat to standing.
    StandUp,
    /// From standing to lying flat.
    LayFlat,
    /// Standing, turned in its own plane as seen from the dial: degrees,
    /// clockwise positive, the shorter way round (180 for a half turn).
    Rotate { deg: f64 },
}

/// A half turn, degrees: the same place either way round.
const HALF_TURN_DEG: f64 = 180.0;

/// The move from `from` to `to`; `None` when they are the same.
pub fn turn(from: Position, to: Position) -> Option<Turn> {
    if from == to {
        return None;
    }
    match (from.top_deg(), to.top_deg()) {
        (None, None) => Some(Turn::TurnOver),
        (None, Some(_)) => Some(Turn::StandUp),
        (Some(_), None) => Some(Turn::LayFlat),
        // The hour `to` names sits (to − from) clockwise of the top; the
        // watch turns the other way to bring it up.
        (Some(a), Some(b)) => {
            let d = (a - b).rem_euclid(360.0);
            Some(Turn::Rotate {
                deg: if d > HALF_TURN_DEG { d - 360.0 } else { d },
            })
        }
    }
}

/// How far a standing watch is turned from `from` to `to`, for a sentence
/// telling a person to turn it: "half way round", or "45°". None where the
/// move isn't a turn in the watch's own plane.
pub fn how_far(from: Position, to: Position) -> Option<String> {
    match turn(from, to)? {
        Turn::Rotate { deg } if deg == HALF_TURN_DEG => Some("half way round".into()),
        Turn::Rotate { deg } => Some(format!("{}°", deg.abs())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each of the ten positions: the face seen, the hour at the top and
    /// the crown's side on the drawing. The six of the Positions Test and
    /// the eight of the Dynamic Poise test are all among them.
    #[test]
    fn each_position_shows_its_face_its_top_hour_and_its_crown() {
        let want: [(Position, Face, Option<&str>, f64); 10] = [
            (Position::CH, Face::Dial, None, 90.0),
            (Position::CB, Face::Back, None, 270.0),
            (Position::H9, Face::Dial, Some("9H"), 180.0),
            (Position::H6, Face::Dial, Some("6H"), 270.0),
            (Position::H3, Face::Dial, Some("3H"), 0.0),
            (Position::H12, Face::Dial, Some("12H"), 90.0),
            (Position::H1h30, Face::Dial, Some("1H30"), 45.0),
            (Position::H4h30, Face::Dial, Some("4H30"), 315.0),
            (Position::H7h30, Face::Dial, Some("7H30"), 225.0),
            (Position::H10h30, Face::Dial, Some("10H30"), 135.0),
        ];
        for (p, face, top, crown) in want {
            let got = pose(p);
            assert_eq!(got.face, face, "{p:?}");
            assert_eq!(got.top_code, top, "{p:?}");
            assert_eq!(got.top_code.is_some(), got.top_deg.is_some(), "{p:?}");
            assert_eq!(got.crown_deg, crown, "{p:?}");
        }
    }

    /// The common names say where the crown is: crown up is at the top
    /// of the drawing, crown down at the bottom, left and right at their
    /// sides.
    #[test]
    fn the_crown_names_match_the_drawing() {
        for (p, deg) in [
            (Position::H3, 0.0),
            (Position::H12, 90.0),
            (Position::H9, 180.0),
            (Position::H6, 270.0),
        ] {
            assert_eq!(pose(p).crown_deg, deg, "{}", p.name());
        }
    }

    /// Seen from the back the crown is at 9H, where the balance drawing's
    /// case puts it ([`crate::poise_correction::crown_back_deg`]).
    #[test]
    fn dial_down_puts_the_crown_where_the_back_view_does() {
        assert_eq!(
            pose(Position::CB).crown_deg,
            crate::poise_correction::crown_back_deg()
        );
    }

    /// The eight upright stops round the dial, 9H first, are each 45°
    /// clockwise from the last, seen from the dial.
    #[test]
    fn the_upright_stops_each_turn_45_clockwise() {
        for w in Position::UPRIGHT.windows(2) {
            assert_eq!(
                turn(w[0], w[1]),
                Some(Turn::Rotate { deg: 45.0 }),
                "{:?}",
                w
            );
        }
    }

    /// A turn is told as its angle, either way round, a half turn as one;
    /// a watch turned over or stood up isn't turned so far.
    #[test]
    fn a_turn_is_told_as_its_angle_or_half_way_round() {
        let told = |a, b| how_far(a, b);
        let half = Some("half way round".to_string());
        assert_eq!(told(Position::H9, Position::H3), half);
        assert_eq!(told(Position::H3, Position::H9), half);
        assert_eq!(told(Position::H3, Position::H1h30).as_deref(), Some("45°"));
        assert_eq!(told(Position::H1h30, Position::H3).as_deref(), Some("45°"));
        assert_eq!(told(Position::H9, Position::H6).as_deref(), Some("90°"));
        assert_eq!(told(Position::CH, Position::H9), None);
        assert_eq!(told(Position::H9, Position::H9), None);
    }

    /// The Positions Test's order: over, up, then a quarter turn
    /// clockwise each time.
    #[test]
    fn the_positions_test_turns_over_stands_up_then_turns_clockwise() {
        let order = [
            Position::CH,
            Position::CB,
            Position::H9,
            Position::H6,
            Position::H3,
            Position::H12,
        ];
        let turns: Vec<Option<Turn>> = order.windows(2).map(|w| turn(w[0], w[1])).collect();
        assert_eq!(
            turns,
            [
                Some(Turn::TurnOver),
                Some(Turn::StandUp),
                Some(Turn::Rotate { deg: 90.0 }),
                Some(Turn::Rotate { deg: 90.0 }),
                Some(Turn::Rotate { deg: 90.0 }),
            ]
        );
        assert_eq!(turn(Position::H3, Position::H3), None);
        assert_eq!(turn(Position::H3, Position::CH), Some(Turn::LayFlat));
        // The shorter way round, either way.
        assert_eq!(
            turn(Position::H12, Position::H3),
            Some(Turn::Rotate { deg: -90.0 })
        );
        assert_eq!(
            turn(Position::H12, Position::H6),
            Some(Turn::Rotate { deg: 180.0 })
        );
    }

    /// Turning by the move's angle brings the next hour to the top: the
    /// crown moves round by the same angle.
    #[test]
    fn a_turn_moves_the_crown_by_its_angle() {
        for a in Position::UPRIGHT {
            for b in Position::UPRIGHT {
                let Some(Turn::Rotate { deg }) = turn(a, b) else {
                    assert_eq!(a, b);
                    continue;
                };
                assert_eq!(
                    (pose(a).crown_deg + deg).rem_euclid(360.0),
                    pose(b).crown_deg,
                    "{a:?} to {b:?}"
                );
            }
        }
    }
}
