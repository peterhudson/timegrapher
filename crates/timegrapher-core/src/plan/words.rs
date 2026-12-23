//! Every string the Test Plan pane, its Test Plans cards and the status bar
//! show, whole (#3062 spec, pick 1A). Times of day are this computer's.

use chrono::{Local, TimeZone};

use super::until::{self, Fall, Judged, Steadiness, Until};
use super::{Plan, Read, RowState, Run, RunDownPositions, Step, Wind};
use crate::position_names::PositionNames;
use crate::session::Position;
use crate::stand::turn::Unready;
use crate::take_length::length_text;

/// The pane's line before a plan starts, under its title.
pub const BEFORE_START: &str =
    "Wind the watch fully, put it in the clamp, then Start Plan on the Listen card.";

/// The pane's line in place of [`BEFORE_START`] while another test runs on
/// its station: winding the watch would spoil it, and there is no Start
/// Plan to press (#3431).
pub const TEST_RUNNING: &str =
    "Another test is running on this station. Once it ends, New Test sets the plan up.";

/// The pane's line in place of [`BEFORE_START`] until New Test sets the
/// plan up: the Listen card has no Start Plan yet (#3431).
pub const BEFORE_NEW_TEST: &str = "New Test sets the plan up on a clear Bench.";

/// Start Plan's hover, greyed, with no plan picked (#3170).
pub const NEEDS_PLAN: &str = "Choose a plan first";

/// Start Plan's hover, greyed, with no watch picked: each step's take is
/// kept with a watch, and so is the run (Hugh 211 on #3530).
pub const NEEDS_WATCH: &str =
    "Pick the watch in Watches first: a plan keeps each step's take with it.";

/// The help's line on steps after a Cycle until it stops.
pub const AFTER_RUN_DOWN: &str =
    "Steps after a Cycle until it stops never start: the plan ends when the watch stops.";

/// A step after a Cycle until it stops, on its plan's card and in the
/// Test Plan pane.
const NEVER_STARTS: &str = "Never starts: the plan ends when the watch stops";

/// Start Plan's hover, greyed, on a station with no stand set up.
pub const NEEDS_STAND: &str = "A plan turns the watch: set up a stand on this station first";

/// Start Plan's hover, greyed, on a station whose stand isn't set up yet
/// (#3107).
pub const STAND_NOT_SET_UP: &str =
    "A plan turns the watch: set up this station's stand first, in Settings > Stations";

/// Start Plan's hover, greyed, on a station whose stand was set up by
/// Teach (#3107): a test doesn't turn to taught positions yet (guide
/// chapter 3c; Walter 199).
pub const STAND_TAUGHT: &str =
    "A plan turns the watch: a taught stand doesn't turn the watch in a test yet";

/// Start Plan's hover, greyed, for a station's stand that can't turn
/// the watch in a test, as
/// [`crate::stand::turn::Turner::unready`] says why.
pub fn unready_hover(why: Unready) -> &'static str {
    match why {
        Unready::NotSetUp => STAND_NOT_SET_UP,
        Unready::Taught => STAND_TAUGHT,
    }
}

/// The status bar's line when a position picked on the Current Position
/// card isn't turned to by the station's stand, as
/// [`crate::stand::turn::Turner::unready`] says why (Hugh 195 on #3237).
pub fn card_unready(why: Unready) -> &'static str {
    match why {
        Unready::NotSetUp => {
            "The stand didn't turn the watch: set it up first, in Settings > Stations"
        }
        Unready::Taught => {
            "The stand didn't turn the watch: a taught stand doesn't turn to positions yet"
        }
    }
}

/// The status bar's line when a position picked on the Current Position
/// card isn't turned to because the station's stand isn't connected
/// (Vernon 332 on #3237).
pub const CARD_NOT_CONNECTED: &str = "The stand didn't turn the watch: it isn't connected";

/// The status bar's line while the station's stand turns the watch to
/// the position named `name`, picked on the Current Position card (Hugh
/// 195 on #3237).
pub fn card_turning(name: &str) -> String {
    format!("The stand is turning the watch to {name}")
}

/// Said after a card turn that failed while not listening: the card is
/// put back to `name`, where the watch was last known to be (Hugh 197 on
/// #3237).
pub fn card_back(name: &str) -> String {
    format!("The card is back at {name}.")
}

/// A 24 Hours After step's row and card line with no Full Wind
/// Positions Test before it (Hugh 160 on #3095).
pub const NEEDS_FULL_WIND: &str = "Needs a Full Wind Positions Test before it in the plan";

/// Start Plan's hover, greyed, for a plan whose step `i` (from 0)
/// [`super::needs_full_wind_before`].
pub fn needs_full_wind_hover(i: usize) -> String {
    format!(
        "Step {} needs a Full Wind Positions Test before it in the plan",
        i + 1
    )
}

/// An error's first line when a plan stops on its own: the outcome,
/// short, the reason on the line after it (Hugh 160 on #3095).
pub const PLAN_STOPPED: &str = "The plan stopped";

/// The plan stopping at a 24 Hours After step `i` (from 0) that has no
/// Full Wind test of this run with results to pair with.
pub fn no_pair_stopped(i: usize) -> String {
    format!(
        "{PLAN_STOPPED}\nStep {} has no Full Wind Positions Test from this run of the plan to \
         compare with.",
        i + 1
    )
}

/// The pane's title, and the status bar's first words.
pub const TEST_PLAN: &str = "Test Plan";

/// The "Stop the Test Plan?" sheet's button that ends the run.
pub const STOP_PLAN: &str = "Stop Plan";

/// A step kind's name, as a card's step menu and the pane's rows give
/// it, and the status bar's short name for the step.
pub fn step_name(step: &Step) -> &'static str {
    match step {
        Step::PositionsTest { .. } => "Positions Test",
        Step::DynamicPoise { .. } => "Dynamic Poise",
        Step::Cycle { .. } => "Cycle",
    }
}

/// A step's settings, on the small line under its name, positions in
/// `names`: "Full Wind", "24 Hours After", "8 Stops", "CL for 2 h",
/// "CL until 24 h after winding", "Cycle DU DD CD CL CU CR until it
/// stops", "Cycle DU DD CD CL CU CR until the verticals average 190°".
pub fn settings_line(step: &Step, names: PositionNames) -> String {
    match step {
        Step::PositionsTest {
            wind: Wind::FullWind,
            ..
        } => "Full Wind".into(),
        Step::PositionsTest {
            wind: Wind::DayAfter,
            ..
        } => "24 Hours After".into(),
        Step::DynamicPoise { .. } => format!("{} Stops", Position::UPRIGHT.len()),
        Step::Cycle {
            positions, until, ..
        } => {
            let ps = positions.positions(Position::CH, &[]);
            format!(
                "{} {}",
                positions_line(positions, names),
                until_phrase(*until, until::reads_verticals(&ps) || ps.is_empty())
            )
        }
    }
}

/// A Cycle's Until as its settings line ends: "for 2 h", "until 24 h
/// after winding", "until the verticals average 190°" (with no vertical
/// among its positions, `verticals` false: "until it is under 190°"),
/// "until it has fallen 70°", "until Steady", "until it stops", "until
/// Continue".
pub fn until_phrase(until: Until, verticals: bool) -> String {
    match until {
        Until::ForH { h } => format!("for {}", hold_length(h * 3600.0)),
        Until::HoursAfterWind { h } => format!("until {} h after winding", num(h)),
        Until::VerticalsAtOrUnder { deg } if verticals => {
            format!("until the verticals average {}°", num(deg))
        }
        Until::VerticalsAtOrUnder { deg } => format!("until it is under {}°", num(deg)),
        Until::FallenBy { deg } => format!("until it has fallen {}°", num(deg)),
        Until::Steady => "until Steady".into(),
        Until::Stops => "until it stops".into(),
        Until::Continue => "until Continue".into(),
    }
}

/// A Cycle's Until menu (Hugh 199 on #3272): each kind in order, `None`
/// where a separator goes, each item the Until it picks (keeping `now`'s
/// number where it is of the same kind) and its words. With no vertical
/// among its positions (`verticals` false) the verticals item reads
/// "until it is under…".
pub fn until_items(now: Until, verticals: bool) -> Vec<Option<(Until, &'static str)>> {
    let item = |u: Until| {
        let words = match u {
            Until::ForH { .. } => "for a time\u{2026}",
            Until::HoursAfterWind { .. } => "until hours after winding\u{2026}",
            Until::VerticalsAtOrUnder { .. } if verticals => "until the verticals average\u{2026}",
            Until::VerticalsAtOrUnder { .. } => "until it is under\u{2026}",
            Until::FallenBy { .. } => "until it has fallen\u{2026}",
            Until::Steady => "until Steady",
            Until::Stops => "until it stops",
            Until::Continue => "until Continue\u{2026}",
        };
        let picks = if u.same_kind(now) { now } else { u };
        Some((picks, words))
    };
    let k = Until::KINDS;
    vec![
        item(k[0]),
        item(k[1]),
        None,
        item(k[2]),
        item(k[3]),
        item(k[4]),
        None,
        item(k[5]),
        item(k[6]),
    ]
}

/// What a Cycle's Until menu shows when closed: its kind, without the
/// number its field beside it holds ("until the verticals average", "for
/// a time", "until it stops").
pub fn until_kind(until: Until, verticals: bool) -> &'static str {
    let (_, words) = until_items(until, verticals)
        .into_iter()
        .flatten()
        .find(|(u, _)| u.same_kind(until))
        .unwrap_or((until, ""));
    words.trim_end_matches('\u{2026}')
}

/// The unit after a Cycle's Until field: "h", "h after winding", "°",
/// "° from full wind"; none for an Until with no number.
pub fn until_unit(until: Until) -> Option<&'static str> {
    match until {
        Until::ForH { .. } => Some("h"),
        Until::HoursAfterWind { .. } => Some("h after winding"),
        Until::VerticalsAtOrUnder { .. } => Some("°"),
        Until::FallenBy { .. } => Some("° from full wind"),
        Until::Steady | Until::Stops | Until::Continue => None,
    }
}

/// A plan card's caption: "6 steps · ends when the watch stops", or
/// "3 steps · ends after step 3".
pub fn plan_caption(plan: &Plan) -> String {
    let n = plan.steps.len();
    let steps = if n == 1 { "step" } else { "steps" };
    let ends = match plan.steps.iter().position(Step::ends_on_stop) {
        Some(_) => "ends when the watch stops".to_string(),
        None => format!("ends after step {n}"),
    };
    format!("{n} {steps} · {ends}")
}

/// A plan New Plan makes is called this (then "New Plan 2"…).
pub const NEW_PLAN_NAME: &str = "New Plan";

/// What Duplicate calls a copy of the plan `name`: "Morning Check copy"
/// (then "Morning Check copy 2"…).
pub fn copy_name(name: &str) -> String {
    format!("{} copy", name.trim())
}

/// Delete Plan…'s question, once: what goes and what stays.
pub fn delete_question(name: &str) -> String {
    format!(
        "Delete the plan \"{}\"? Runs already made keep their own copy of it.",
        name.trim()
    )
}

/// A number as a field shows it: whole as "190", else to a tenth.
fn num(x: f64) -> String {
    if x.fract() == 0.0 {
        format!("{x:.0}")
    } else {
        format!("{x:.1}")
    }
}

/// How long a Hold a Position step holds: a whole number of hours as
/// "2 h", like the "24 h" beside it (Hugh 155 on #3074); any other
/// length as [`length_text`] gives it.
fn hold_length(s: f64) -> String {
    let h = s / 3600.0;
    if h >= 1.0 && h.fract() == 0.0 {
        format!("{h} h")
    } else {
        length_text(s)
    }
}

/// A Cycle's positions, as its settings line and the Power Reserve
/// pane's Positions menu say them: "CL", "Cycle DU DD CD CL CU CR".
pub fn positions_line(positions: &RunDownPositions, names: PositionNames) -> String {
    let cycle = |codes: Vec<String>| format!("Cycle {}", codes.join(" "));
    match positions {
        RunDownPositions::Current => "Current Position Only".into(),
        RunDownPositions::One(code) => {
            Position::parse(code).map_or_else(|| code.clone(), |p| p.short_in(names))
        }
        RunDownPositions::CycleSix => {
            cycle(Position::ALL.iter().map(|p| p.short_in(names)).collect())
        }
        RunDownPositions::CycleList => "Cycle the Positions Test's List".into(),
        RunDownPositions::Chosen(list) => cycle(
            list.iter()
                .map(|c| Position::parse(c).map_or_else(|| c.clone(), |p| p.short_in(names)))
                .collect(),
        ),
    }
}

/// A Cycle row's positions menu item on a plan card, in `names`: the
/// row's kind already says Cycle, so this doesn't (Hugh 199 on #3287):
/// "DU DD CD CL CU CR", "The Positions Test's List", "Current Position
/// Only", one position, or the set chosen.
pub fn cycle_positions(positions: &RunDownPositions, names: PositionNames) -> String {
    let line = positions_line(positions, names);
    match positions {
        RunDownPositions::CycleList => "The Positions Test's List".into(),
        RunDownPositions::CycleSix | RunDownPositions::Chosen(_) => {
            line.trim_start_matches("Cycle ").to_string()
        }
        RunDownPositions::Current | RunDownPositions::One(_) => line,
    }
}

/// The Power Reserve pane's Positions menu's last item: it opens the
/// Choose Positions sheet (#3062 spec, pick 2A).
pub const CHOOSE_POSITIONS: &str = "Choose Positions\u{2026}";

/// A Positions menu item on the Power Reserve pane, positions in `names`
/// (#3062 spec, pick 2A): "Current Position Only (CL)", naming `current`,
/// the position held now; else as a Run Down step's settings line says
/// it ("Cycle DU DD CD CL CU CR", "Cycle the Positions Test's List").
pub fn run_down_item(
    positions: &RunDownPositions,
    current: Position,
    names: PositionNames,
) -> String {
    match positions {
        RunDownPositions::Current => format!(
            "{} ({})",
            positions_line(positions, names),
            current.short_in(names)
        ),
        _ => positions_line(positions, names),
    }
}

/// The Edit Plan sheet's small line under a 24 Hours After step: with no
/// Full Wind Positions Test before it, [`NEEDS_FULL_WIND`] alone (Hugh
/// 160 on #3095); else where the steps before it push it past 24 h after
/// winding (Hugh 155 on #3076, #3429), "Starts 36 h or more after winding:
/// the steps before it last 36 h". `list_n` is how many stops the
/// Positions Test's list has. None for every other step.
pub fn holds_line(plan: &Plan, i: usize, list_n: usize) -> Option<String> {
    if plan.never_starts(i) {
        return Some(NEVER_STARTS.into());
    }
    if super::needs_full_wind_before(plan, i) {
        return Some(NEEDS_FULL_WIND.into());
    }
    super::set_before_h(plan, i, list_n)
        .map(|h| format!("Starts {h} h or more after winding: the steps before it last {h} h"))
}

/// The pane's title line before the start: "Morning Check · 5 steps".
pub fn plan_title(plan: &Plan) -> String {
    let n = plan.steps.len();
    let steps = if n == 1 { "step" } else { "steps" };
    format!("{} · {n} {steps}", plan.name.trim())
}

/// The pane's title line while `run` runs on the watch `watch`: "Morning
/// Check · Explorer · started 09:12, wound fully", or "wound at 08:55"
/// where the user gave the time.
pub fn running_title(run: &Run, watch: &str) -> String {
    running_title_in(run, watch, &Local)
}

fn running_title_in<Tz: TimeZone>(run: &Run, watch: &str, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let at = |utc: &str| {
        crate::full_wind::unix_of_utc(utc).map_or_else(String::new, |u| clock(u, "%H:%M", tz))
    };
    let wound = if run.wound_given {
        format!("wound at {}", at(&run.wound))
    } else {
        "wound fully".to_string()
    };
    format!(
        "{} · {watch} · started {}, {wound}",
        run.plan.name.trim(),
        at(&run.started)
    )
}

/// The status bar while step `i` (from 0) of `run` runs on the watch
/// `watch`: "Test Plan · Explorer · Morning Check, step 2 of 5, Dynamic
/// Poise".
pub fn status_bar(run: &Run, watch: &str, i: usize) -> String {
    let short = run.plan.steps.get(i).map_or("", step_name);
    format!(
        "{TEST_PLAN} · {watch} · {}, step {} of {}, {short}",
        run.plan.name.trim(),
        i + 1,
        run.plan.steps.len()
    )
}

/// A step row's state, at its right: "Done 10:41 · 1:12:30", "12:05 of
/// 2:00:00", "3:12:05 so far", "Stopped 10:41 · 41:00", "Due 09:12 Fri,
/// 24 h after winding", "Due 24 h after winding", "After step 3", "Never starts: after a Run
/// Down", "Not run".
pub fn row_state(state: RowState) -> String {
    row_state_in(state, &Local)
}

fn row_state_in<Tz: TimeZone>(state: RowState, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    match state {
        RowState::Done {
            ended_unix,
            length_s,
        } => format!(
            "Done {} · {}",
            clock(ended_unix, "%H:%M", tz),
            length_text(length_s)
        ),
        RowState::Now {
            elapsed_s,
            length_s: Some(l),
        } => format!("{} of {}", length_text(elapsed_s), length_text(l)),
        RowState::Now {
            elapsed_s,
            length_s: None,
        } => format!("{} so far", length_text(elapsed_s)),
        RowState::Stopped {
            stopped_unix,
            length_s,
        } => format!(
            "Stopped {} · {}",
            clock(stopped_unix, "%H:%M", tz),
            length_text(length_s)
        ),
        RowState::Due { at_unix } => {
            format!("Due {}, 24 h after winding", clock(at_unix, "%H:%M %a", tz))
        }
        RowState::DueAfterWind => "Due 24 h after winding".into(),
        RowState::NeedsFullWind => NEEDS_FULL_WIND.into(),
        RowState::AfterHolds { step, hours } => {
            format!("After step {step}, {hours} h or more after winding")
        }
        RowState::After(n) => format!("After step {n}"),
        RowState::NeverStarts => NEVER_STARTS.into(),
        RowState::Skipped { .. } => format!(
            "Skipped: the verticals had fallen under {}°",
            num(super::POISE_SKIP_UNDER_DEG)
        ),
        RowState::WatchStopped { wind_h, until } => {
            format!("Stopped at {wind_h:.1} h, {}", before(until))
        }
        RowState::NotRun => "Not run".into(),
    }
}

/// The Takes list's words after a plan run's date, small and grey (A8,
/// Hugh 166 on #3062): "Running · 2 of 5 steps done" while a bench runs
/// it (`running`), "Stopped · 2 of 5 steps done" after Stop Plan,
/// nothing once it finished, else "2 of 5 steps done" (a run the app
/// stopped in, seen from a copy that only reads the library). Only steps whose state is Done count.
pub fn group_tags(run: &Run, running: bool, now_unix: f64) -> String {
    let n = run.steps.len();
    let done = (0..n)
        .filter(|&i| {
            matches!(
                // The list only places steps still to come.
                super::row_state(run, i, now_unix, 0),
                Some(RowState::Done { .. })
            )
        })
        .count();
    let count = format!(
        "{done} of {n} {} done",
        if n == 1 { "step" } else { "steps" }
    );
    if running {
        format!("Running · {count}")
    } else if run.stopped.is_some() {
        format!("Stopped · {count}")
    } else if super::next(run, now_unix, &[]) == super::Next::Done {
        String::new()
    } else {
        count
    }
}

/// The Takes list's hover on a plan run's row: the plan, quoted, then
/// one line per step in the pane's own words ([`settings_line`] in
/// `names`, [`row_state`] at `now_unix`): "Step 1, Positions Test (Full
/// Wind): Done 08:52 · 22:00". `list_n` is how many stops the Positions
/// Test's list has.
pub fn group_hover(run: &Run, now_unix: f64, names: PositionNames, list_n: usize) -> String {
    group_hover_in(run, now_unix, names, list_n, &Local)
}

fn group_hover_in<Tz: TimeZone>(
    run: &Run,
    now_unix: f64,
    names: PositionNames,
    list_n: usize,
    tz: &Tz,
) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let mut lines = vec![
        format!("{TEST_PLAN} \"{}\"", run.plan.name.trim()),
        String::new(),
    ];
    for (i, step) in run.plan.steps.iter().enumerate() {
        let state = super::row_state(run, i, now_unix, list_n).unwrap_or(RowState::NotRun);
        lines.push(format!(
            "Step {}, {} ({}): {}",
            i + 1,
            step_name(step),
            settings_line(step, names),
            row_state_in(state, tz)
        ));
    }
    lines.join("\n")
}

/// The visits step `i` of `run` left out, one line each under its row
/// ([`crate::power_reserve::cycle::left_out_text`]), in `names` (Hugh 211
/// on #3415).
pub fn left_out_lines(run: &Run, i: usize, names: PositionNames) -> Vec<String> {
    let kept = run.steps.get(i).map_or(&[][..], |s| &s.left_out);
    (kept.iter())
        .map(|(p, why)| crate::power_reserve::cycle::left_out_text(p, *why, names))
        .collect()
}

/// Why a Cycle the watch stopped hadn't ended: "before the verticals
/// averaged 190°" (Hugh 199 on #3272).
fn before(until: Until) -> String {
    match until {
        Until::ForH { h } => format!("before its {} were up", hold_length(h * 3600.0)),
        Until::HoursAfterWind { h } => format!("before {} h after winding", num(h)),
        Until::VerticalsAtOrUnder { deg } => format!("before the verticals averaged {}°", num(deg)),
        Until::FallenBy { deg } => format!("before it had fallen {}°", num(deg)),
        Until::Steady => "before it was Steady".into(),
        Until::Continue => "before Continue was pressed".into(),
        Until::Stops => "when the watch stopped".into(),
    }
}

/// A Cycle `i` of `plan` with no step sure to visit `p` within 2 h of the
/// wind, the position in `names` (Hugh 199 on #3272); [`reference_line`]
/// says when.
pub fn needs_reference(p: Position, names: PositionNames) -> String {
    let p = p.short_in(names);
    format!("Needs a visit in {p} within 2 h of the wind: add a step before it that visits {p}.")
}

/// [`needs_reference`] at the current position, which a plan can't name
/// before it runs (#3476).
pub const NEEDS_EARLY_START: &str =
    "A Cycle at Current Position Only has to start within 2 h of the wind to read its fall: \
     move it up, or pick its position.";

/// Why step `i` of `plan`, a Cycle until it has fallen, would have no
/// full-wind reference, if it wouldn't ([`super::needs_reference`]): its
/// row's caption, and Start Plan's hover.
pub fn reference_line(
    plan: &Plan,
    i: usize,
    list: &[Position],
    list_n: usize,
    names: PositionNames,
) -> Option<String> {
    let p = super::needs_reference(plan, i, list, list_n)?;
    let current = matches!(
        plan.steps[i],
        Step::Cycle {
            positions: RunDownPositions::Current,
            ..
        }
    );
    Some(if current {
        NEEDS_EARLY_START.into()
    } else {
        needs_reference(p, names)
    })
}

/// The Continue line while step `i` (from 0) waits for Continue: its
/// note, or, with none, what to do.
pub fn continue_line(note: &str) -> String {
    let n = note.trim();
    if n.is_empty() {
        "press Continue to go on".into()
    } else {
        n.to_string()
    }
}

/// What step `i` (from 0) of `run`, running, waits for at `now_unix`,
/// read from the watch's whole visits `reads` (oldest first), for the
/// pane and the status bar (Hugh 199 on #3272): "Step 2 waits: amplitude
/// 41° below full wind, ends at 70°", "Step 4 waits: not Steady yet, 12
/// of 60 min", "Step 4 waits: the verticals average 196°, Poise starts at
/// 190°", "Step 3 waits: Note the dial time". None for a step whose Until
/// is the clock's or the watch stopping, and for one not running.
pub fn waiting(
    run: &Run,
    i: usize,
    reads: &[Read],
    now_unix: f64,
    names: PositionNames,
) -> Option<String> {
    let step = run.plan.steps.get(i)?;
    let rec = run.steps.get(i)?;
    // A stopped run waits for nothing (Walter 251 on #3287).
    if rec.began.is_none() || rec.ended.is_some() || run.stopped.is_some() {
        return None;
    }
    let Step::Cycle { until: u, note, .. } = step else {
        return None;
    };
    let ps = run.positions(i);
    let what = match (
        u,
        until::judge(*u, &ps, i, reads, run.wound_unix(), now_unix),
    ) {
        (Until::Continue, _) => continue_line(note),
        (Until::VerticalsAtOrUnder { deg }, Some(Judged::Mean(m))) => {
            let who = if until::reads_verticals(&ps) {
                "the verticals average"
            } else {
                "amplitude averages"
            };
            let poise = matches!(run.plan.steps.get(i + 1), Some(Step::DynamicPoise { .. }));
            let ends = if poise { "Poise starts at" } else { "ends at" };
            match m {
                Some(m) => format!("{who} {m:.0}°, {ends} {}°", num(*deg)),
                None => format!("no whole visit read yet, {ends} {}°", num(*deg)),
            }
        }
        (Until::FallenBy { deg }, Some(Judged::Fallen(f))) => match f {
            Fall::By(x) => format!(
                "amplitude {:.0}° below full wind, ends at {}°",
                x.max(0.0),
                num(*deg)
            ),
            Fall::NotYet => format!(
                "no whole visit read yet, ends at {}° below full wind",
                num(*deg)
            ),
            Fall::NoReference(p) => format!(
                "no full-wind reading in {}, so it runs until the watch stops",
                p.short_in(names)
            ),
        },
        (Until::Steady, Some(Judged::Steady(s))) => steady_words(s, run),
        _ => return None,
    };
    Some(format!("Step {} waits: {what}", i + 1))
}

/// Where a Cycle stands against Steady, in words: "not Steady yet, 12 of
/// 60 min", "not Steady yet: restarted after a pause at 31.4 h", "not
/// steady yet, amplitude −14°/h, rate +0.6 s/d per hour".
fn steady_words(s: Steadiness, run: &Run) -> String {
    match s {
        Steadiness::Short {
            restarted_unix: Some(at),
            ..
        } => format!(
            "not Steady yet: restarted after a pause at {:.1} h",
            run.wind_h_at(at)
        ),
        Steadiness::Short { read_s, .. } => format!(
            "not Steady yet, {:.0} of {:.0} min",
            (read_s / 60.0).floor(),
            2.0 * super::STEADY_HALF_S / 60.0
        ),
        Steadiness::Drift {
            amplitude_per_h,
            rate_per_h,
        } => format!(
            "not Steady yet, amplitude {}°/h, rate {} s/d per hour",
            signed(amplitude_per_h, 0),
            signed(rate_per_h, 1)
        ),
    }
}

/// `x` to `dp` decimals with its sign, a minus as "−".
fn signed(x: f64, dp: usize) -> String {
    let t = format!("{:.*}", dp, x.abs());
    let zero = t.chars().all(|c| c == '0' || c == '.');
    match (x < 0.0, zero) {
        (_, true) => t,
        (true, _) => format!("\u{2212}{t}"),
        (false, _) => format!("+{t}"),
    }
}

/// A plan's take's first tag in the Takes list: "Step 2".
pub fn step_tag(step: u32) -> String {
    format!("Step {step}")
}

/// Unix second `unix` on this computer's clock in `fmt`, rounded to the
/// second as every time of day is ([`crate::time_of_day::local_in`]).
fn clock<Tz: TimeZone>(unix: f64, fmt: &str, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    crate::time_of_day::local_in(unix, tz).map_or_else(String::new, |t| t.format(fmt).to_string())
}

#[cfg(test)]
pub(super) fn group_hover_utc(run: &Run, now_unix: f64) -> String {
    group_hover_in(run, now_unix, PositionNames::Crown, 6, &chrono::Utc)
}

#[cfg(test)]
pub(super) fn row_state_utc(state: RowState) -> String {
    row_state_in(state, &chrono::Utc)
}

#[cfg(test)]
pub(super) fn running_title_utc(run: &Run, watch: &str) -> String {
    running_title_in(run, watch, &chrono::Utc)
}
