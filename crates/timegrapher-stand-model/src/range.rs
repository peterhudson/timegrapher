//! The operating range: the one decision of where the stand may stop and
//! which moves it may make, for the confirm check, the planner and park
//! alike (#3183; Norm 200 on #3183, 7667879601).
//!
//! The table, `operating_range.txt`, is built offline by the sweep
//! (`tests/sweep.rs`) with [`build`], and the sweep fails if the committed
//! table differs from what it finds. The app never solves to decide.
//!
//! **What is in range.** On the tilt-0 line, the states from 6 down out
//! each way to the last state before a real fault (a state that can't be
//! shown, a snap, a band, the tilt cable at full reach), moved in by
//! [`RANGE_MARGIN_DEG`]. A state there that fails the overshoot test is
//! *passable*: a move may pass through it, but never stop or turn back
//! there. Bands at the states the owner decided are measuring artefacts
//! ([`DECIDED_ARTEFACTS`]) don't end the range; the table marks them, so
//! the decision can be reversed in one place. A tilt line is in range at
//! a rotation that is a stop state, over the stop states around tilt 0.
//! The test plans' stops off the 2° grid are listed by name, each a stop
//! only where both its grid neighbours are passable. Anything not in the
//! table, or with a manual joint not set, is out of range.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::OnceLock;

use crate::cables::Tenths;
use crate::State;

/// The margin kept inside a real fault, degrees: one 2° grid step, the
/// same as the overshoot test's excursion, so a 2° overshoot from the end
/// of the range still stops short of the fault (Norm 200 on #3183).
pub const RANGE_MARGIN_DEG: f64 = 2.0;

/// The sweep's grid step on every line, degrees.
pub const GRID_DEG: f64 = 2.0;

/// Where the owner decided the controller-against-tilt-cable regions are
/// measuring artefacts (13 Dec 2026, 07:01 UTC, "Widen the range now for
/// 12/16"; recorded on #3183): rotations at tilt 0, tenths of a degree.
/// Remove a rotation here, and run the sweep, to reverse the decision.
pub const DECIDED_ARTEFACTS: [i32; 4] = [1880, 2240, 2340, 2360];

/// The owner's words for [`DECIDED_ARTEFACTS`].
pub const DECISION: &str =
    "https://github.com/peterhudson/timegrapher/issues/3183#issuecomment-7667867750";

/// The table the sweep writes.
pub const TABLE: &str = include_str!("operating_range.txt");

/// How a state in range may be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// A stop: a move may start, stop or turn back here.
    Stop,
    /// Passable only: a move may pass through, never stop or turn back.
    Pass,
}

/// One table entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub r#use: Use,
    /// In range only by the owner's decision ([`DECIDED_ARTEFACTS`]).
    pub decided: bool,
}

/// The parsed table: entries by (rotation, tilt) in tenths of a degree.
pub type Table = BTreeMap<(i32, i32), Entry>;

fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| parse(TABLE))
}

/// The entries of a table in [`TABLE`]'s form: lines `stop r t`, `pass r
/// t`, each optionally followed by `decided`, in tenths of a degree; `#`
/// starts a comment. A line in any other form is left out.
pub fn parse(text: &str) -> Table {
    let mut out = Table::new();
    for l in text.lines() {
        let l = l.split('#').next().unwrap_or("");
        let w: Vec<&str> = l.split_whitespace().collect();
        let r#use = match w.first() {
            Some(&"stop") => Use::Stop,
            Some(&"pass") => Use::Pass,
            _ => continue,
        };
        let decided = match w.get(3) {
            None => false,
            Some(&"decided") if w.len() == 4 => true,
            _ => continue,
        };
        if let (Some(Ok(r)), Some(Ok(t))) = (
            w.get(1).map(|x| x.parse::<i32>()),
            w.get(2).map(|x| x.parse::<i32>()),
        ) {
            out.insert((r, t), Entry { r#use, decided });
        }
    }
    out
}

/// `s` as table keys, if its joints are set and its angles lie on
/// tenths of a degree.
fn key(s: &State) -> Option<(i32, i32)> {
    if s.tube_joint_deg != 0.0 || s.cradle_joint_deg != 0.0 {
        return None;
    }
    let t = Tenths::of(s)?;
    let back = t.state();
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9;
    (near(back.rotation_deg, s.rotation_deg) && near(back.tilt_deg, s.tilt_deg))
        .then_some((t.rotation, t.tilt))
}

fn entry(s: &State) -> Option<Entry> {
    table().get(&key(s)?).copied()
}

fn is_stop(k: (i32, i32)) -> bool {
    table().get(&k).is_some_and(|e| e.r#use == Use::Stop)
}

/// Whether the stand may stop at `s`, and so be confirmed or parked
/// there: both manual joints set, and `s` a stop in the table; or, off
/// the 2° grid, on a swept line (tilt 0, or a tilt line in the table)
/// between two grid neighbours on that line that are both stops (Norm 200
/// on #3183, 7668454528 item 2).
pub fn in_operating_range(s: &State) -> bool {
    let Some((r, t)) = key(s) else {
        return false;
    };
    if let Some(e) = table().get(&(r, t)) {
        return e.r#use == Use::Stop;
    }
    let below = |x: i32| x.div_euclid(20) * 20;
    let on_grid = |x: i32| x.rem_euclid(20) == 0;
    match (on_grid(r), on_grid(t)) {
        // Along the tilt-0 line.
        (false, true) if t == 0 => is_stop((below(r), 0)) && is_stop((below(r) + 20, 0)),
        // Along a tilt line: its rotation is in the table at tilt 0 and
        // some tilt, so the line was swept.
        (true, false) => is_stop((r, below(t))) && is_stop((r, below(t) + 20)),
        _ => false,
    }
}

/// The range's ends on the tilt-0 line, degrees: the lowest and highest
/// rotation in the table at tilt 0.
pub fn rotation_span() -> Option<(f64, f64)> {
    let mut flat = table().keys().filter(|k| k.1 == 0).map(|k| k.0);
    let first = flat.next()?;
    let last = flat.next_back().unwrap_or(first);
    Some((f64::from(first) / 10.0, f64::from(last) / 10.0))
}

/// Whether a move may pass through `s`.
pub fn passable(s: &State) -> bool {
    entry(s).is_some()
}

/// The stop nearest `s` within `within_deg` on each servo, if any: where
/// a stand that reads a little off a stop (a servo's sag once limp) is
/// taken to be. Manual joints must be set.
pub fn nearest_stop(s: &State, within_deg: f64) -> Option<State> {
    if s.tube_joint_deg != 0.0
        || s.cradle_joint_deg != 0.0
        || within_deg.is_nan()
        || within_deg < 0.0
    {
        return None;
    }
    let (r, t) = (s.rotation_deg * 10.0, s.tilt_deg * 10.0);
    let w = within_deg * 10.0;
    let lo = libm::floor(r - w) as i32;
    let hi = libm::ceil(r + w) as i32;
    (table().range((lo, i32::MIN)..=(hi, i32::MAX)))
        .filter(|(_, e)| e.r#use == Use::Stop)
        .map(|(&(kr, kt), _)| (kr, kt, f64::from(kr) - r, f64::from(kt) - t))
        .filter(|&(_, _, dr, dt)| dr.abs() <= w + 1e-9 && dt.abs() <= w + 1e-9)
        .min_by(|a, b| (a.2 * a.2 + a.3 * a.3).total_cmp(&(b.2 * b.2 + b.3 * b.3)))
        .map(|(kr, kt, _, _)| State::servos(f64::from(kr) / 10.0, f64::from(kt) / 10.0))
}

/// Why a route is refused.
#[derive(Clone, Debug, PartialEq)]
pub enum RouteError {
    /// A route needs a start and an end.
    TooShort,
    /// A start, end or turn-back point that is not a stop.
    NotAStop(State),
    /// A leg that moves both servos at once.
    BothServos(State, State),
    /// A leg passes a state that is not in range.
    Leaves(State),
}

/// The 2° grid points a leg from `a` to `b` along one axis passes, ends
/// left out, and each off-grid end's grid neighbour on the far side.
fn crossed(a: i32, b: i32) -> Vec<i32> {
    let step = 20;
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let first = lo.div_euclid(step) * step + step;
    let last = (hi - 1).div_euclid(step) * step;
    let mut out: Vec<i32> = (first..=last).step_by(20).collect();
    // An off-grid end needs its neighbour on its own side too.
    for e in [a, b] {
        if e.rem_euclid(step) != 0 {
            out.push(e.div_euclid(step) * step);
            out.push(e.div_euclid(step) * step + step);
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether the stand may move through `points` in order, each leg moving
/// one servo: every point (the start, each turn-back, the end) is a stop,
/// and every grid state each leg passes is in range. A move that turns
/// back at a passable state such as (+222°, 0°) is refused; one that
/// passes straight through is allowed (Norm 200 on #3183, item 2).
pub fn route(points: &[State]) -> Result<(), RouteError> {
    if points.len() < 2 {
        return Err(RouteError::TooShort);
    }
    for p in points {
        if !in_operating_range(p) {
            return Err(RouteError::NotAStop(*p));
        }
    }
    for leg in points.windows(2) {
        let (a, b) = (leg[0], leg[1]);
        let (ka, kb) = (key(&a), key(&b));
        let (Some(ka), Some(kb)) = (ka, kb) else {
            return Err(RouteError::NotAStop(a));
        };
        let passed: Vec<(i32, i32)> = if ka.1 == kb.1 {
            crossed(ka.0, kb.0).into_iter().map(|r| (r, ka.1)).collect()
        } else if ka.0 == kb.0 {
            crossed(ka.1, kb.1).into_iter().map(|t| (ka.0, t)).collect()
        } else {
            return Err(RouteError::BothServos(a, b));
        };
        for (r, t) in passed {
            if !table().contains_key(&(r, t)) {
                return Err(RouteError::Leaves(State::servos(
                    f64::from(r) / 10.0,
                    f64::from(t) / 10.0,
                )));
            }
        }
    }
    Ok(())
}

/// One state as the sweep found it, for [`build`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swept {
    /// Rotation and tilt, tenths of a degree.
    pub rotation: i32,
    pub tilt: i32,
    /// It can't be shown, is sensitive, is reached by a snap, or its path
    /// took the tilt cable to full reach.
    pub fault: bool,
    /// It lies in a band (a neighbour's continuation reaches another
    /// word).
    pub band: bool,
    /// It passed the overshoot test in all four directions (false where
    /// the test didn't run).
    pub overshoot: bool,
}

impl Swept {
    /// At a rotation the owner decided is a measuring artefact.
    pub fn decided(&self) -> bool {
        self.tilt == 0 && DECIDED_ARTEFACTS.contains(&self.rotation)
    }

    /// No real fault: a band counts only where it isn't decided.
    pub fn ok(&self) -> bool {
        !self.fault && (!self.band || self.decided())
    }

    /// No real fault, and the overshoot test passed.
    pub fn stop(&self) -> bool {
        self.ok() && self.overshoot
    }
}

/// The span of `line` (in order) around index `from` over which `good`
/// holds, as indices (first, last), each moved in by the margin where a
/// state that fails `good` bounds it (not the line's end), then further
/// in to a state where `stop` holds.
fn span(
    line: &[Swept],
    from: usize,
    good: impl Fn(&Swept) -> bool,
    stop: impl Fn(&Swept) -> bool,
) -> Option<(usize, usize)> {
    if !line.get(from).is_some_and(&good) {
        return None;
    }
    let steps = libm::round(RANGE_MARGIN_DEG / GRID_DEG) as usize;
    let mut lo = from;
    while lo > 0 && good(&line[lo - 1]) {
        lo -= 1;
    }
    if lo > 0 {
        lo += steps;
    }
    let mut hi = from;
    while hi + 1 < line.len() && good(&line[hi + 1]) {
        hi += 1;
    }
    if hi + 1 < line.len() {
        hi = hi.checked_sub(steps)?;
    }
    while lo <= hi && !stop(&line[lo]) {
        lo += 1;
    }
    while hi >= lo && !stop(&line[hi]) {
        hi = hi.checked_sub(1)?;
    }
    (lo <= hi && lo <= from && from <= hi).then_some((lo, hi))
}

fn line_out(out: &mut Table, x: &Swept, r#use: Use) {
    let decided = x.decided() && x.band;
    out.insert((x.rotation, x.tilt), Entry { r#use, decided });
}

/// The table from the sweep's lines (each in order along its line, the
/// tilt-0 line the one with every tilt 0) and the test plans' stops off
/// the grid (`extra`).
pub fn build(lines: &[Vec<Swept>], extra: &[Swept]) -> Table {
    let mut out = Table::new();
    let Some(flat) = lines
        .iter()
        .find(|l| l.len() > 1 && l.iter().all(|x| x.tilt == 0))
    else {
        return out;
    };
    let Some(six) = flat.iter().position(|x| x.rotation == 0) else {
        return out;
    };
    let Some((lo, hi)) = span(flat, six, Swept::ok, Swept::stop) else {
        return out;
    };
    for x in &flat[lo..=hi] {
        line_out(&mut out, x, if x.stop() { Use::Stop } else { Use::Pass });
    }
    for l in lines.iter().filter(|l| l.iter().any(|x| x.tilt != 0)) {
        let Some(zero) = l.iter().position(|x| x.tilt == 0) else {
            continue;
        };
        let stop_here = out
            .get(&(l[zero].rotation, 0))
            .is_some_and(|e| e.r#use == Use::Stop);
        if !stop_here {
            continue;
        }
        if let Some((a, b)) = span(l, zero, |x| x.stop() && !x.band, Swept::stop) {
            for x in &l[a..=b] {
                line_out(&mut out, x, Use::Stop);
            }
        }
    }
    let (first, last) = (flat[lo].rotation, flat[hi].rotation);
    for x in extra {
        let near: Vec<i32> = crossed(x.rotation, x.rotation);
        let inside = x.tilt == 0 && first <= x.rotation && x.rotation <= last;
        // Both grid neighbours are stops, not only passable (Norm 200 on
        // #3183, 7667879601 item 4).
        let neighbours =
            (near.iter()).all(|r| out.get(&(*r, 0)).is_some_and(|e| e.r#use == Use::Stop));
        if inside && neighbours && x.stop() {
            line_out(&mut out, x, Use::Stop);
        }
    }
    out
}

/// A table in [`TABLE`]'s form, with a header saying what made it.
pub fn write(t: &Table) -> String {
    let mut out = String::from(
        "# The stand's operating range (#3183): written by the sweep\n\
         # (tests/sweep.rs), which fails if this file differs from what it\n\
         # finds. Tenths of a degree: use rotation tilt [decided].\n\
         # stop: a move may start, stop or turn back here. pass: a move may\n\
         # pass through, never stop or turn back. decided: in range only by\n\
         # the owner's decision that the band here is a measuring artefact,\n",
    );
    out.push_str("# ");
    out.push_str(DECISION);
    out.push('\n');
    for ((r, t), e) in t {
        let u = match e.r#use {
            Use::Stop => "stop",
            Use::Pass => "pass",
        };
        let _ = write!(out, "{u} {r} {t}");
        if e.decided {
            out.push_str(" decided");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(r: f64, t: f64) -> State {
        State::servos(r, t)
    }

    /// Norm 200's test for #3183 (7667879601), on the committed table.
    #[test]
    fn the_range_holds_its_ends_and_refuses_what_was_ruled_out() {
        for (r, t) in [(-136.0, 0.0), (238.0, 0.0), (0.0, 0.0)] {
            assert!(in_operating_range(&at(r, t)), "({r}°, {t}°) is out");
        }
        for r in [0.0, 90.0, 180.0] {
            for t in (-90..=90).step_by(2) {
                let s = at(r, f64::from(t));
                assert!(in_operating_range(&s), "({r}°, {t}°) is out");
            }
        }
        assert!(in_operating_range(&at(0.5, 0.0)) && in_operating_range(&at(90.0, 41.0)));
        for (r, t) in [
            (-138.0, 0.0),
            (240.0, 0.0),
            (222.0, 0.0),
            (221.0, 0.0),
            (60.0, 40.0),
        ] {
            assert!(!in_operating_range(&at(r, t)), "({r}°, {t}°) is in");
        }
        assert!(passable(&at(222.0, 0.0)));
        for t in (-90..=-58).chain(30..=90).step_by(2) {
            let s = at(340.0, f64::from(t));
            assert!(!in_operating_range(&s), "340° tilt {t}° is in range");
        }
        let tube = State {
            tube_joint_deg: 1.0,
            ..State::SIX_DOWN
        };
        assert!(!in_operating_range(&tube));
    }

    /// Every test plan's stop has a form in range: the Positions Test and
    /// the 8-, 12- and 16-stop Dynamic Poise (Ike 92 on #3183,
    /// 7667883863), dial up and dial down at +90°.
    #[test]
    fn every_test_plan_stop_is_in_range() {
        let forms = [
            -135.0, -120.0, -90.0, -45.0, 0.0, 22.5, 45.0, 67.5, 90.0, 112.5, 135.0, 157.5, 180.0,
            202.5, 210.0,
        ];
        for r in forms {
            assert!(in_operating_range(&at(r, 0.0)), "({r}°, 0°) is out");
        }
        for t in [90.0, -90.0] {
            assert!(in_operating_range(&at(90.0, t)), "(90°, {t}°) is out");
        }
    }

    /// A stand reading a little off a stop is taken to be at the nearest
    /// stop within the margin; past it, at none.
    #[test]
    fn a_reading_near_a_stop_is_taken_to_be_there() {
        let near = nearest_stop(&at(0.7, -0.4), RANGE_MARGIN_DEG);
        assert_eq!(near, Some(at(0.0, 0.0)));
        assert_eq!(nearest_stop(&at(221.5, 0.0), 1.0), None);
        assert_eq!(nearest_stop(&at(221.5, 0.0), 2.0), Some(at(220.0, 0.0)));
        assert_eq!(nearest_stop(&at(0.0, f64::NAN), 2.0), None);
        assert_eq!(nearest_stop(&at(300.0, 0.0), 2.0), None);
    }

    /// A route that turns back at (+222°, 0°) is refused, one that passes
    /// straight through is allowed; a leg moving both servos, or leaving
    /// the range, is refused.
    #[test]
    fn a_route_may_pass_222_but_not_turn_back_there() {
        assert_eq!(route(&[at(210.0, 0.0), at(230.0, 0.0)]), Ok(()));
        assert_eq!(route(&[at(230.0, 0.0), at(210.0, 0.0)]), Ok(()));
        assert_eq!(
            route(&[at(210.0, 0.0), at(222.0, 0.0), at(230.0, 0.0)]),
            Err(RouteError::NotAStop(at(222.0, 0.0)))
        );
        assert!(matches!(
            route(&[at(0.0, 0.0), at(90.0, 90.0)]),
            Err(RouteError::BothServos(..))
        ));
        assert_eq!(
            route(&[at(0.0, 0.0), at(90.0, 0.0), at(90.0, 90.0)]),
            Ok(())
        );
        assert_eq!(route(&[at(0.0, 0.0)]), Err(RouteError::TooShort));
    }

    fn sw(r: i32, t: i32) -> Swept {
        Swept {
            rotation: r,
            tilt: t,
            fault: false,
            band: false,
            overshoot: true,
        }
    }

    /// The build on a made-up sweep: the margin inside a fault, a
    /// passable overshoot failure, a decided band, a tilt line cut short,
    /// and an off-grid stop kept only with both neighbours stops.
    #[test]
    fn the_build_keeps_its_margin_and_marks_what_it_keeps() {
        // Tenths of a degree, on the 2° grid: -20° to +20° at tilt 0.
        let mut flat: Vec<Swept> = (-10..=10).map(|k| sw(20 * k, 0)).collect();
        flat[3].fault = true; // -14°: last good -12°, range starts at -10°
        flat[12].overshoot = false; // +4°: passable
        flat[16].band = true; // +12°, not decided: last good +10°, so +8°
        flat[14].overshoot = false; // +8° fails the overshoot test: +6°
        let mut tilt: Vec<Swept> = (-5..=5).map(|k| sw(0, 20 * k)).collect();
        tilt[8].fault = true; // tilt +6°: the tilt line ends at +2°
        let extra = [sw(-95, 0), sw(35, 0), sw(75, 0), sw(25, 20)];
        let t = build(&[flat, tilt], &extra);
        let flat_keys: Vec<i32> = t.keys().filter(|k| k.1 == 0).map(|k| k.0).collect();
        assert_eq!(flat_keys.first(), Some(&-100));
        assert_eq!(flat_keys.last(), Some(&60));
        assert_eq!(t[&(40, 0)].r#use, Use::Pass);
        assert!(!t.contains_key(&(80, 0)));
        assert!(!t.contains_key(&(0, 40)) && t.contains_key(&(0, 20)));
        assert!(
            t.contains_key(&(0, -100)),
            "a line's own end takes no margin"
        );
        assert!(t.contains_key(&(-95, 0)));
        assert!(!t.contains_key(&(35, 0)), "+4° beside it is passable only");
        assert!(!t.contains_key(&(75, 0)), "+8° is not in range");
        assert!(!t.contains_key(&(25, 20)), "off the tilt-0 line");
        let mut wide: Vec<Swept> = (-10..=130).map(|k| sw(20 * k, 0)).collect();
        wide[104].band = true; // +1880, decided: stays in range, marked
        let t = build(&[wide], &[]);
        assert_eq!(
            t[&(1880, 0)],
            Entry {
                r#use: Use::Stop,
                decided: true
            }
        );
        assert_eq!(parse(&write(&t)), t);
    }
}
