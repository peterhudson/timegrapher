//! Every string the Test Plan pane, its Test Plans cards and the status bar
//! show, whole (#3062 spec, pick 1A). Times of day are this computer's.

use chrono::{Local, TimeZone};

use super::until::{self, Fall, Judged, Steadiness, Until};
use super::{Plan, Read, RowState, Run, RunDownPositions, Step, Wind};
use crate::position_names::PositionNames;
use crate::session::Position;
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
    "Steps after a Cycle until it stops never start: the plan ends when the watch stops, or \
     goes on at the next Full Wind pause.";

/// The button that ends a pause: listen again from now.
pub const RESUME: &str = "Resume";

/// A step after a Cycle until it stops, on its plan's card and in the
/// Test Plan pane.
const NEVER_STARTS: &str = "Never starts: the plan ends when the watch stops";

/// The same with a Full Wind pause after it, where the plan goes on.
const STOPPED_BY_THEN: &str = "Never starts: the watch has stopped by then";

/// Start Plan's hover, greyed, on a station with no stand set up.
pub const NEEDS_STAND: &str = "A plan turns the watch: set up a stand on this station first";

/// Start Plan's hover, greyed, on a station whose stand isn't set up yet
/// ([`crate::stand::turn::Turner::unready`], #3107).
pub const STAND_NOT_SET_UP: &str =
    "A plan turns the watch: set up this station's stand first, in Settings > Stations";

/// The status bar's line when a position picked on the Current Position
/// card isn't turned to because the station's stand isn't set up yet
/// ([`crate::stand::turn::Turner::unready`], Hugh 195 on #3237).
pub const CARD_NOT_SET_UP: &str =
    "The stand didn't turn the watch: set it up first, in Settings > Stations";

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

/// Start Plan's hover, greyed, for a plan whose step `i` (from 0) has no
/// positions of its own yet ([`super::needs_positions`]).
pub fn needs_positions_hover(i: usize) -> String {
    format!(
        "Step {} needs its positions: choose them in Settings, Test Plans",
        i + 1
    )
}

/// That step's row in the Test Plan pane.
const NEEDS_POSITIONS: &str = "Needs its positions: choose them in Settings, Test Plans";

/// A 24 Hours After step `i`'s words where a Full Wind step has its
/// positions, on its card: those of the step it is set against.
pub fn positions_of_step(plan: &Plan, i: usize) -> Option<String> {
    let step = plan.steps.get(i).filter(|s| s.waits_for_wind());
    let full = step.and_then(|_| super::full_wind_step(plan, i))?;
    Some(format!("The positions of step {}", full + 1))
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

/// The plan stopping after a Positions Test or a Dynamic Poise that went
/// through every position and heard no regular beat in any (#3870).
pub fn nothing_heard_stopped() -> String {
    format!("{PLAN_STOPPED}\n{}", crate::test_marks::NOTHING_HEARD)
}

/// The plan stopping at step `i` (from 0), a Cycle that heard no beat
/// ([`crate::power_reserve::Heard::unheard`], #4687).
pub fn no_beat_stopped(i: usize) -> String {
    format!("{PLAN_STOPPED}\nNo beat was heard in step {}.", i + 1)
}

/// The plan stopping as step `i` (from 0) ended and its take couldn't be
/// saved (#3960).
pub fn take_not_saved_stopped(i: usize) -> String {
    format!(
        "{PLAN_STOPPED}\nStep {}'s take couldn't be saved. It is still on the Bench.",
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
        Step::Pause { .. } => "Pause",
    }
}

/// A Positions Test step's wind, as its card's menu gives it.
pub fn wind_name(wind: Wind) -> &'static str {
    match wind {
        Wind::FullWind => "Full Wind",
        Wind::DayAfter => "24 Hours After",
    }
}

/// A step's settings, on the small line under its name, positions in
/// `names`: "Full Wind: 6 Positions" ("Full Wind" alone in a run made
/// before #3705, which doesn't say them), "24 Hours After", "8 Stops",
/// "Crown Left for 2 h", "Crown Left until 24 h after winding", "6
/// Positions until the verticals average 190°"; a Pause's "Full Wind ·
/// Note the dial time".
pub fn settings_line(step: &Step, names: PositionNames) -> String {
    match step {
        Step::PositionsTest {
            wind, positions, ..
        } => match positions {
            Some(p) => format!(
                "{}: {}",
                wind_name(*wind),
                super::picks::button(&p.picked(), names)
            ),
            None => wind_name(*wind).into(),
        },
        Step::DynamicPoise { .. } => format!("{} Stops", Position::UPRIGHT.len()),
        Step::Pause {
            full_wind, note, ..
        } => match (full_wind, note.trim()) {
            (true, "") => wind_name(Wind::FullWind).into(),
            (true, note) => format!("{} · {note}", wind_name(Wind::FullWind)),
            (false, "") => "Until Resume".into(),
            (false, note) => note.into(),
        },
        Step::Cycle {
            positions, until, ..
        } => {
            let ps = positions.positions(Position::CH);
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

/// The words after a Cycle's Until field, whose box holds the number with
/// its unit: "70°" "from full wind"; none for the others, whose menu says
/// it all ("until hours after winding", #4686).
pub fn until_after(until: Until) -> Option<&'static str> {
    match until {
        Until::FallenBy { .. } => Some("from full wind"),
        _ => None,
    }
}

/// A plan card's caption: "6 steps · ends when the watch stops", or
/// "3 steps · ends after step 3"; "Runs as 11 steps · ends after step 11"
/// where it runs as more than its rows ([`Plan::laid_out`]).
pub fn plan_caption(plan: &Plan) -> String {
    let laid = plan.laid_out();
    let n = laid.steps.len();
    let runs = if n == plan.steps.len() {
        ""
    } else {
        "Runs as "
    };
    let ends = match laid.never_starts(n) {
        true => "ends when the watch stops".to_string(),
        false => format!("ends after step {n}"),
    };
    format!("{runs}{} · {ends}", steps_count(n))
}

/// "1 step", "5 steps".
fn steps_count(n: usize) -> String {
    format!("{n} {}", if n == 1 { "step" } else { "steps" })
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

/// A Cycle's positions, as its settings line says them: the words of its
/// picker's button, "Dial Down, 4:30 Down" (#3779).
fn positions_line(positions: &RunDownPositions, names: PositionNames) -> String {
    match positions {
        RunDownPositions::Current => CURRENT_ONLY.into(),
        // In a run made before #3705.
        RunDownPositions::CycleList => "The Positions Test's List".into(),
        p => super::picks::button(&p.picked(), names),
    }
}

/// A run that stays in the position held now.
pub const CURRENT_ONLY: &str = "Current Position Only";

/// The Power Reserve picker's item above its boxes, naming `current`,
/// the position held now: "Current Position Only (CL)".
pub fn current_item(current: Position, names: PositionNames) -> String {
    format!("{CURRENT_ONLY} ({})", current.short_in(names))
}

/// The Edit Plan sheet's small line under a 24 Hours After step: with no
/// Full Wind Positions Test before it, [`NEEDS_FULL_WIND`] alone (Hugh
/// 160 on #3095); else where the steps before it push it past 24 h after
/// winding (Hugh 155 on #3076, #3429), "Starts 36 h or more after winding:
/// the steps before it last 36 h". None for every other step.
pub fn holds_line(plan: &Plan, i: usize) -> Option<String> {
    if plan.never_starts(i) {
        return Some(row_state(super::never_starts(plan, i)));
    }
    if super::needs_full_wind_before(plan, i) {
        return Some(NEEDS_FULL_WIND.into());
    }
    super::set_before_h(plan, i)
        .map(|h| format!("Starts {h} h or more after winding: the steps before it last {h} h"))
}

/// The lines under row `i` of `plan`'s card, of the steps it runs as
/// ([`Plan::laid_out`]): the first [`holds_line`] and the first
/// [`reference_line`] among them.
pub fn card_lines(plan: &Plan, i: usize, names: PositionNames) -> Vec<String> {
    let (laid, rows) = (plan.laid_out(), plan.runs_as(i));
    let holds = rows.iter().find_map(|&k| holds_line(&laid, k));
    let reference = (rows.iter()).find_map(|&k| reference_line(&laid, k, names));
    holds.into_iter().chain(reference).collect()
}

/// A Pause's menu on its plan's card: once, or before each position of the
/// Cycle after it.
pub fn pause_kind(each: bool) -> &'static str {
    match each {
        true => "Before Each Position",
        false => "Once",
    }
}

/// After the time on the row of a Cycle paused before each position: the
/// time is one position's.
pub const IN_EACH_POSITION: &str = "in each position";

/// The pane's title line before the start: "Morning Check · 5 steps".
pub fn plan_title(plan: &Plan) -> String {
    let steps = steps_count(plan.steps.len());
    format!("{} · {steps}", plan.name.trim())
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

/// What the plan says while it waits to start step `i` (from 0) and `what`,
/// the stand it turns the watch with (Hugh 216 on #3863) or its microphone
/// (#4245), isn't connected, for the pane and the status bar.
pub fn not_connected(what: &str, i: usize) -> String {
    format!("{what} isn't connected. Step {} needs it.", i + 1)
}

/// A step row's state, at its right: "Done 10:41 · 1:12:30", "12:05 of
/// 2:00:00", "3:12:05 so far", "Stopped 10:41 · 41:00", "Due 09:12 Fri,
/// 24 h after winding", "Due 24 h after winding", "After step 3", "After All Clear",
/// "Never starts: after a Run Down", "Not run".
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
        // Past its length, which leaves out the stand's turns, it is only
        // how long so far: never "2:48 of 2:30" (#3871).
        RowState::Now {
            elapsed_s,
            length_s: Some(l),
        } if elapsed_s.round() <= l.round() => {
            format!("{} of {}", length_text(elapsed_s), length_text(l))
        }
        RowState::Now { elapsed_s, .. } => format!("{} so far", length_text(elapsed_s)),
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
        RowState::NeedsPositions => NEEDS_POSITIONS.into(),
        RowState::NeedsFullWind => NEEDS_FULL_WIND.into(),
        RowState::AfterHolds { step, hours } => {
            format!("After step {step}, {hours} h or more after winding")
        }
        RowState::After(n) => format!("After step {n}"),
        RowState::AfterAllClear => "After All Clear".into(),
        RowState::NeverStarts => NEVER_STARTS.into(),
        RowState::StoppedByThen => STOPPED_BY_THEN.into(),
        RowState::PassedOver => "Skipped: the watch stopped".into(),
        RowState::Paused { for_s } => super::pause::paused_for(for_s),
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
                super::row_state(run, i, now_unix),
                Some(RowState::Done { .. })
            )
        })
        .count();
    let count = format!("{done} of {} done", steps_count(n));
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
/// Wind: 6 Positions): Done 08:52 · 22:00".
pub fn group_hover(run: &Run, now_unix: f64, names: PositionNames) -> String {
    group_hover_in(run, now_unix, names, &Local)
}

fn group_hover_in<Tz: TimeZone>(run: &Run, now_unix: f64, names: PositionNames, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let mut lines = vec![
        format!("{TEST_PLAN} \"{}\"", run.plan.name.trim()),
        String::new(),
    ];
    for (i, step) in run.plan.steps.iter().enumerate() {
        let state = super::row_state(run, i, now_unix).unwrap_or(RowState::NotRun);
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

/// The visits step `i` of `run`, a Cycle, left out, one line each under
/// its row ([`crate::power_reserve::cycle::left_out_text`]), in `names`
/// (Hugh 211 on #3415); for a test, the positions its stand turned back to
/// ([`crate::power_reserve::cycle::turned_back_text`], #3855).
pub fn left_out_lines(run: &Run, i: usize, names: PositionNames) -> Vec<String> {
    use crate::power_reserve::cycle::{left_out_text, turned_back_text};
    let kept = run.steps.get(i).map_or(&[][..], |s| &s.left_out);
    let text = match run.plan.steps.get(i) {
        Some(Step::Cycle { .. }) => left_out_text,
        _ => turned_back_text,
    };
    (kept.iter()).map(|(p, why)| text(p, *why, names)).collect()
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

/// Why step `i` of `plan`, a Cycle until it has fallen, would have no
/// full-wind reference, if it wouldn't ([`super::needs_reference`]): its
/// row's caption, and Start Plan's hover.
pub fn reference_line(plan: &Plan, i: usize, names: PositionNames) -> Option<String> {
    super::needs_reference(plan, i).map(|p| needs_reference(p, names))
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
/// 190°", "Step 3 waits: Note the dial time". A position its visits give no
/// amplitude in is named: "Step 4 waits: no amplitude read in CR yet, Poise
/// starts at 190°" (#4689). None for a step whose Until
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
    let (wound, reads) = (run.wound_for(i), run.reads_since_wind(i, reads));
    let unread = |read: &[Position]| match until::no_amplitude_in(read, i, reads) {
        Some(p) => format!("no amplitude read in {} yet", p.short_in(names)),
        None => "no whole visit read yet".into(),
    };
    let what = match (u, until::judge(*u, &ps, i, reads, wound, now_unix)) {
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
                None => {
                    let unread = unread(&until::verticals_of(&ps));
                    format!("{unread}, {ends} {}°", num(*deg))
                }
            }
        }
        (Until::FallenBy { deg }, Some(Judged::Fallen(f))) => match f {
            Fall::By(x) => format!(
                "amplitude {:.0}° below full wind, ends at {}°",
                x.max(0.0),
                num(*deg)
            ),
            Fall::NotYet => format!("{}, ends at {}° below full wind", unread(&ps), num(*deg)),
            Fall::NoReference(p) => format!(
                "no full-wind reading in {}, so it runs until the watch stops",
                p.short_in(names)
            ),
        },
        (Until::Steady, Some(Judged::Steady(s))) => {
            match (s, until::no_amplitude_in(&ps, i, reads)) {
                (Steadiness::Short { .. }, Some(p)) => {
                    format!("not Steady yet, no amplitude read in {}", p.short_in(names))
                }
                _ => steady_words(s, run),
            }
        }
        _ => return None,
    };
    Some(format!("Step {} waits: {what}", i + 1))
}

/// Where a Cycle stands against Steady, in words: "not Steady yet, 12 of
/// 60 min", "not Steady yet, 64 min read, more rounds needed", "not Steady
/// yet: restarted after a pause at 31.4 h", "not steady yet, amplitude −14°/h, rate +0.6 s/d per hour".
fn steady_words(s: Steadiness, run: &Run) -> String {
    match s {
        Steadiness::Short {
            restarted_unix: Some(at),
            ..
        } => format!(
            "not Steady yet: restarted after a pause at {:.1} h",
            run.wind_h_at(at)
        ),
        // Two halves of whole rounds, each 30 min or more, can take longer
        // than the 60 (#3871).
        Steadiness::Short { read_s, .. } if read_s >= 2.0 * super::STEADY_HALF_S => format!(
            "not Steady yet, {:.0} min read, more rounds needed",
            (read_s / 60.0).floor()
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
    group_hover_in(run, now_unix, PositionNames::Crown, &chrono::Utc)
}

#[cfg(test)]
pub(super) fn row_state_utc(state: RowState) -> String {
    row_state_in(state, &chrono::Utc)
}

#[cfg(test)]
pub(super) fn running_title_utc(run: &Run, watch: &str) -> String {
    running_title_in(run, watch, &chrono::Utc)
}
