//! Every string the Test Plan pane, its Edit Plan sheet and the status bar
//! show, whole (#3062 spec, pick 1A). Times of day are this computer's.

use chrono::{Local, TimeZone};

use super::{Plan, RowState, Run, RunDownPositions, Step, Wind};
use crate::position_names::PositionNames;
use crate::session::Position;
use crate::stand::turn::Unready;
use crate::take_length::length_text;

/// The pane's line before a plan starts, under its title.
pub const BEFORE_START: &str =
    "Wind the watch fully, put it in the clamp, then Start Plan on the Listen card.";

/// The Edit Plan sheet's foot line.
pub const AFTER_RUN_DOWN: &str =
    "Steps after a Run Down never start: it ends when the watch stops.";

/// Edit Steps…'s hover while a plan runs.
pub const NOT_WHILE_RUNNING: &str = "Not while the plan runs";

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

/// A 24 Hours After step's row and sheet line with no Full Wind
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

/// The launch prompt's buttons after a power cut ([`interrupted_prompt`]):
/// take the run up again, or end it as Stop Plan does.
pub const RESUME: &str = "Resume";

/// The launch prompt's third button: the run file is left as it is, and
/// the next launch asks again (Hugh 171 on #3160).
pub const NOT_NOW: &str = "Not Now";
/// Its hover.
pub const NOT_NOW_HOVER: &str = "Leave the plan as it is and ask again at the next launch";
pub const STOP_PLAN: &str = "Stop Plan";

/// The prompt at the next launch for a run the app stopped in (#3062
/// spec, "Power cut"; Hugh 153, Hugh 171 on #3160): "Test Plan "Morning
/// Check" on Bench Watch was interrupted at step 2 of 5 because the app
/// wasn't running. The plan was still running at 03:00 on 10 Dec." Step
/// `i` (from 0) is [`super::cut_step`]'s, `watch` the watch's name, and
/// `at_unix` a time the plan was still running ([`super::Interrupted`]),
/// on this computer's clock: it may have run on a while after it. The
/// reason is worded once, in [`crate::power_reserve::cut::Reason`].
pub fn interrupted_prompt(run: &Run, watch: &str, i: usize, at_unix: f64) -> String {
    interrupted_prompt_in(run, watch, i, at_unix, &Local)
}

fn interrupted_prompt_in<Tz: TimeZone>(
    run: &Run,
    watch: &str,
    i: usize,
    at_unix: f64,
    tz: &Tz,
) -> String
where
    Tz::Offset: std::fmt::Display,
{
    format!(
        "{TEST_PLAN} \"{}\" on {} was interrupted at step {} of {} because {}. The plan was \
         still running at {}.",
        run.plan.name.trim(),
        watch.trim(),
        i + 1,
        run.plan.steps.len(),
        crate::power_reserve::cut::Reason::AppStopped.text(),
        clock(at_unix, "%H:%M on %-d %b", tz),
    )
}

/// The launch prompt's line under its question, and Resume's hover, when
/// this computer's clock reads earlier than the prompt's time (Hugh 171), so the run can't be resumed
/// ([`super::Run::resume`] refuses it; Felix 42 on #3072): Resume is
/// greyed, and Stop Plan keeps the run file as it was until pressed.
pub const CLOCK_BEHIND: &str =
    "This computer's clock reads earlier than the time above, so the plan can't be resumed. \
     Stop Plan keeps every take made so far.";

/// Resume's hover, greyed, for a run the app stopped in during a Run
/// Down: carrying the run-down on in its own take is #3062 step A7b.
pub const RESUME_RUN_DOWN_NOT_YET: &str =
    "Not yet: a Run Down can't carry on after the app stopped. Stop Plan keeps its take.";

/// Resume's hover, greyed, on the launch prompt while the station picked
/// already runs a plan, or listens to a take other than the launch's
/// Quick Listen: resuming there would stop it (code review on #3160).
pub const STATION_BUSY: &str =
    "This station is already running a plan, listening or reading a take. \
     Not Now asks again at the next launch.";

/// A step kind's name, as the sheet's step menu and the pane's rows give
/// it, and the status bar's short name for the step.
pub fn step_name(step: &Step) -> &'static str {
    match step {
        Step::PositionsTest { .. } => "Positions Test",
        Step::DynamicPoise { .. } => "Dynamic Poise",
        Step::HoldAPosition { .. } => "Hold a Position",
        Step::RunDown { .. } => "Run Down",
    }
}

/// A step's settings, on the small line under its name, positions in
/// `names`: "Full Wind", "24 Hours After", "12 Stops", "CL for 2:00:00",
/// "CL until 24 h after winding", "Cycle DU DD CD CL CU CR".
pub fn settings_line(step: &Step, names: PositionNames) -> String {
    let short =
        |code: &str| Position::parse(code).map_or_else(|| code.to_string(), |p| p.short_in(names));
    match step {
        Step::PositionsTest {
            wind: Wind::FullWind,
        } => "Full Wind".into(),
        Step::PositionsTest {
            wind: Wind::DayAfter,
        } => "24 Hours After".into(),
        Step::DynamicPoise { stops } => format!("{stops} Stops"),
        Step::HoldAPosition {
            position,
            for_s: Some(s),
        } => format!("{} for {}", short(position), hold_length(*s)),
        Step::HoldAPosition {
            position,
            for_s: None,
        } => format!("{} until 24 h after winding", short(position)),
        Step::RunDown { positions } => run_down_line(positions, names),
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

/// A Run Down step's positions, as its settings line and the Power
/// Reserve pane's Positions menu say them.
fn run_down_line(positions: &RunDownPositions, names: PositionNames) -> String {
    let cycle = |codes: Vec<String>| format!("Cycle {}", codes.join(" "));
    match positions {
        RunDownPositions::Current => "Current Position Only".into(),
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
            run_down_line(positions, names),
            current.short_in(names)
        ),
        _ => run_down_line(positions, names),
    }
}

/// The Edit Plan sheet's small line under a 24 Hours After step: with no
/// Full Wind Positions Test before it, [`NEEDS_FULL_WIND`] alone (Hugh
/// 160 on #3095); else where the holds before it push it past 24 h after
/// winding (Hugh 155 on #3076), "Starts 36 h or more after winding: the
/// holds before it last 36 h". None for every other step.
pub fn holds_line(plan: &Plan, i: usize) -> Option<String> {
    if super::needs_full_wind_before(plan, i) {
        return Some(NEEDS_FULL_WIND.into());
    }
    super::set_hold_before_h(plan, i)
        .map(|h| format!("Starts {h} h or more after winding: the holds before it last {h} h"))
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
        RowState::NeverStarts => "Never starts: after a Run Down".into(),
        RowState::NotRun => "Not run".into(),
    }
}

/// The Takes list's words after a plan run's date, small and grey (A8,
/// Hugh 166 on #3062): "Running · 2 of 5 steps done" while a bench runs
/// it (`running`), "Stopped · 2 of 5 steps done" after Stop Plan,
/// nothing once it finished, else "2 of 5 steps done" (the app stopped
/// part way). Only steps whose state is Done count.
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
    let count = format!(
        "{done} of {n} {} done",
        if n == 1 { "step" } else { "steps" }
    );
    if running {
        format!("Running · {count}")
    } else if run.stopped.is_some() {
        format!("Stopped · {count}")
    } else if super::next(run, now_unix) == super::Next::Done {
        String::new()
    } else {
        count
    }
}

/// The Takes list's hover on a plan run's row: the plan, quoted, then
/// one line per step in the pane's own words ([`settings_line`] in
/// `names`, [`row_state`] at `now_unix`): "Step 1, Positions Test (Full
/// Wind): Done 08:52 · 22:00".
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

#[cfg(test)]
pub(super) fn interrupted_prompt_utc(run: &Run, watch: &str, i: usize, at_unix: f64) -> String {
    interrupted_prompt_in(run, watch, i, at_unix, &chrono::Utc)
}
