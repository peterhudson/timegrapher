//! Test plans (#3062): a named list of steps the app runs one after
//! another on a stand, unattended, after one full wind. A Positions Test
//! at full wind, a Dynamic Poise, a position held for a time, a
//! Positions Test 24 hours after winding, and a run-down to a stop is
//! one plan.
//!
//! - [`Plan`] and [`Step`]: what a plan is. Plans are kept app-wide in
//!   `plans.json` ([`store::PlanStore`]), so one plan runs on any watch.
//! - [`Run`]: one run of a plan on one watch, kept in that watch's folder
//!   ([`store::RUNS`]), naming each step's take; each of those takes names
//!   its run in its session file ([`PlanLink`]).
//! - [`next`]: the one rule for what the plan does next, given its run
//!   and the clock. It decides only: the app's guided test runs each step
//!   (its Settling, Measuring and Turn clock stays in the app), and tells
//!   the run when the step began and ended.
//! - [`words`]: every string the Test Plan pane, its sheet and the status
//!   bar show, whole.
//!
//! **Two origins.** A 24 Hours After step is due 24.0 h after the wind
//! (the run's wound moment, as [`crate::full_wind`] keeps it), never after
//! the first beat. A Power Reserve take's run time (`run_s`) counts from
//! its first beat; a plan Cycle's power reserve
//! ([`crate::power_reserve::Results::reserve_s`]) counts from the run's
//! wind (#3272, Norm 246, Hugh 199). They are different quantities (Norm
//! 175 on #3062, Q5). A Full Wind pause ended by Resume is a new wind
//! ([`pause`], #4789): each step counts from the latest before it.

pub mod pause;
pub mod picks;
pub mod run_down;
pub mod store;
pub mod takes;
pub mod until;
pub mod words;

pub use until::{
    Read, Until, FALLEN_BY_DEFAULT_DEG, FULL_WIND_REF_H, MIN_VISITS_READ, POISE_SKIP_UNDER_DEG,
    POISE_START_DEG, STEADY_AMPLITUDE_DEG_PER_H, STEADY_HALF_S, STEADY_RATE_PER_H,
};

use crate::full_wind::unix_of_utc;
use crate::library::Take;
use crate::session::Position;
use serde::{Deserialize, Serialize};
use std::iter::once;

/// Hours from the wind at which a 24 Hours After step falls due (Norm
/// 175 on #3062, Q5): 24.0 h, timed from the wind.
pub(crate) const DUE_AFTER_WIND_H: f64 = 24.0;

/// Unix seconds [`DUE_AFTER_WIND_H`] after the wind at `wound_unix`: the
/// one rule for when a 24 Hours After step falls due.
pub(crate) fn day_after_unix(wound_unix: f64) -> f64 {
    wound_unix + DUE_AFTER_WIND_H * 3600.0
}

/// The Positions Test step's two states of wind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wind {
    /// As soon as the step before it ends: at full wind when it is first.
    FullWind,
    /// Due [`DUE_AFTER_WIND_H`] after the wind.
    #[serde(rename = "24-hours-after")]
    DayAfter,
}

/// Which positions a Cycle step, or the Power Reserve pane's run, goes
/// through (#3062 spec, pick 2A; #3272).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunDownPositions {
    /// The position the stand holds when the run starts, as today's
    /// Power Reserve Test. A plan's Cycle names its position instead
    /// ([`RunDownPositions::One`]); a plan kept before #3272 may hold it.
    Current,
    /// One position, by Witschi's code ([`Position::code`]): the stand
    /// holds the watch there.
    One(String),
    /// DU DD CD CL CU CR, one visit each, round and round.
    CycleSix,
    /// The Positions Test's own list, round and round: kept before #3705,
    /// which gives a step its own positions ([`Plan::fill_positions`]); a
    /// run already made still says it.
    CycleList,
    /// The positions picked ([`picks::kept`]), in their order, round and
    /// round: Witschi's codes ([`Position::code`]).
    Chosen(Vec<String>),
}

impl RunDownPositions {
    /// The positions a run goes through, in order, round and round:
    /// `current` alone for [`RunDownPositions::Current`], the one named,
    /// the six for [`RunDownPositions::CycleSix`], and the chosen ones in
    /// their order. The one place a choice becomes positions, for the
    /// Positions Test's and the Power Reserve Test's pick and a plan's
    /// steps alike; a code that names no position is left out, and
    /// [`RunDownPositions::CycleList`] names none by itself.
    pub fn positions(&self, current: Position) -> Vec<Position> {
        match self {
            RunDownPositions::Current => vec![current],
            RunDownPositions::One(code) => Position::parse(code).into_iter().collect(),
            RunDownPositions::CycleSix => Position::ALL.to_vec(),
            RunDownPositions::CycleList => Vec::new(),
            RunDownPositions::Chosen(codes) => {
                codes.iter().filter_map(|c| Position::parse(c)).collect()
            }
        }
    }

    /// The positions picked: as [`RunDownPositions::positions`], none for
    /// the current position, which names none.
    pub fn picked(&self) -> Vec<Position> {
        match self {
            RunDownPositions::Current => Vec::new(),
            p => p.positions(Position::CH),
        }
    }

    fn check(&self) -> Result<(), String> {
        let parse = |p: &String| {
            Position::parse(p)
                .map(|_| ())
                .ok_or_else(|| format!("\"{p}\" is not a position"))
        };
        match self {
            RunDownPositions::One(p) => parse(p),
            RunDownPositions::Chosen(list) if list.is_empty() => {
                Err("a cycle goes through at least one position".into())
            }
            RunDownPositions::Chosen(list) => list.iter().try_for_each(parse),
            _ => Ok(()),
        }
    }
}

/// Each Position, seconds, where neither a plan step nor the user has
/// set another: how long a position, or a poise stop, is read after its
/// Settle ([`crate::take::SETTLE_S`]).
pub const EACH_POSITION_S: f64 = 60.0;

/// Seconds to a stretch of a Cycle held in one position, which its row
/// doesn't show ([`Step::as_run`]). "Under" and "has fallen" are read
/// on the last three stretches' mean, with no turns between them to space
/// them out: three of 60 s dip up to 6° under the hour's own mean by
/// chance, which ends a step falling 5° an hour over an hour early; three
/// of 5 min dip about 2° at most (Norm 263 on #3706).
pub(crate) const HELD_STRETCH_S: f64 = 300.0;

fn settle_default() -> f64 {
    crate::take::SETTLE_S
}

fn each_default() -> f64 {
    EACH_POSITION_S
}

/// One step of a plan (#3272). Every step keeps its own Settle and Each
/// Position (`settle_s`, `each_s`; a Dynamic Poise's `each_s` is its time
/// at each stop), copied from the app's when the step is added: a plan
/// never reads the app's settings while it runs.
///
/// A plan kept before #3272 loads its Hold a Position steps as a Cycle of
/// that one position, for their time or until 24 h after winding, and its
/// Run Down steps as a Cycle until the watch stops. Those steps kept no
/// Settle and Each Position: the app gives them its
/// own as it loads them ([`Plan::fill_timings`]), as they ran before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    deny_unknown_fields,
    from = "StepFile"
)]
pub enum Step {
    /// A Positions Test at full wind, through `positions`, or 24 hours
    /// after, through its Full Wind step's ([`full_wind_step`]), with none
    /// of its own. A Full Wind step kept before #3705 has none either:
    /// [`Plan::fill_positions`] gives a plan's its own.
    PositionsTest {
        wind: Wind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        positions: Option<RunDownPositions>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settle_s: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        each_s: Option<f64>,
    },
    /// A Dynamic Poise test over its eight upright stops
    /// ([`crate::stop::Stop::poise`]).
    DynamicPoise {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settle_s: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        each_s: Option<f64>,
    },
    /// Turn the watch through `positions`, round and round, listening,
    /// until `until`. `note` is what the plan shows while it waits for
    /// Continue ([`Until::Continue`]).
    Cycle {
        positions: RunDownPositions,
        until: Until,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        settle_s: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        each_s: Option<f64>,
    },
    /// The plan waits, recording nothing, until Resume, showing `note`
    /// (#4789). With `full_wind` the watch is wound then, and what comes
    /// after counts from that wind. With `each`, before a Cycle through
    /// several positions, it pauses before each of them
    /// ([`Plan::laid_out`]).
    Pause {
        #[serde(default)]
        full_wind: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        each: bool,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        note: String,
    },
}

/// A step as a plans file or a run file keeps it: today's kinds, and the
/// two kinds kept before #3272, which load as a Cycle.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum StepFile {
    PositionsTest {
        wind: Wind,
        #[serde(default)]
        positions: Option<RunDownPositions>,
        #[serde(default)]
        settle_s: Option<f64>,
        #[serde(default)]
        each_s: Option<f64>,
    },
    DynamicPoise {
        /// Kept by builds before #3284, which offered 12 and 16 stops: read
        /// and let go, so a plans file they wrote still opens. A step is
        /// always the eight stops now.
        #[serde(default, rename = "stops")]
        _stops: Option<u8>,
        #[serde(default)]
        settle_s: Option<f64>,
        #[serde(default)]
        each_s: Option<f64>,
    },
    Cycle {
        positions: RunDownPositions,
        until: Until,
        #[serde(default)]
        note: String,
        #[serde(default)]
        settle_s: Option<f64>,
        #[serde(default)]
        each_s: Option<f64>,
    },
    Pause {
        #[serde(default)]
        full_wind: bool,
        #[serde(default)]
        each: bool,
        #[serde(default)]
        note: String,
    },
    HoldAPosition {
        position: String,
        #[serde(default)]
        for_s: Option<f64>,
    },
    RunDown {
        positions: RunDownPositions,
    },
}

impl From<StepFile> for Step {
    fn from(f: StepFile) -> Step {
        match f {
            StepFile::PositionsTest {
                wind,
                positions,
                settle_s,
                each_s,
            } => Step::PositionsTest {
                wind,
                positions,
                settle_s,
                each_s,
            },
            StepFile::DynamicPoise {
                settle_s, each_s, ..
            } => Step::DynamicPoise { settle_s, each_s },
            StepFile::Cycle {
                positions,
                until,
                note,
                settle_s,
                each_s,
            } => Step::Cycle {
                positions,
                until,
                note,
                settle_s,
                each_s,
            },
            StepFile::Pause {
                full_wind,
                each,
                note,
            } => Step::Pause {
                full_wind,
                each,
                note,
            },
            StepFile::HoldAPosition { position, for_s } => {
                Step::hold(&position, for_s).without_timings()
            }
            StepFile::RunDown { positions } => {
                Step::cycle(positions, Until::Stops).without_timings()
            }
        }
    }
}

impl Step {
    /// A Positions Test at `wind`, through the six at full wind, with the
    /// default timings.
    pub fn positions_test(wind: Wind) -> Step {
        Step::PositionsTest {
            wind,
            positions: (wind == Wind::FullWind).then_some(RunDownPositions::CycleSix),
            settle_s: Some(settle_default()),
            each_s: Some(each_default()),
        }
    }

    /// A Dynamic Poise, with the default timings.
    pub fn dynamic_poise() -> Step {
        Step::DynamicPoise {
            settle_s: Some(settle_default()),
            each_s: Some(each_default()),
        }
    }

    /// A Cycle through `positions` until `until`, with no note and the
    /// default timings.
    pub fn cycle(positions: RunDownPositions, until: Until) -> Step {
        Step::Cycle {
            positions,
            until,
            note: String::new(),
            settle_s: Some(settle_default()),
            each_s: Some(each_default()),
        }
    }

    /// A Cycle of the one position `position` (Witschi's code) for `for_s`
    /// seconds, or, with none, until [`DUE_AFTER_WIND_H`] after the wind:
    /// what a Hold a Position step kept before #3272 is.
    pub fn hold(position: &str, for_s: Option<f64>) -> Step {
        let until = match for_s {
            Some(s) => Until::ForH { h: s / 3600.0 },
            None => Until::HoursAfterWind {
                h: DUE_AFTER_WIND_H,
            },
        };
        Step::cycle(RunDownPositions::One(position.to_string()), until)
    }

    /// The step's Settle and Each Position (a Dynamic Poise's time at
    /// each stop), seconds.
    pub fn timings(&self) -> (f64, f64) {
        let kept = match self {
            Step::PositionsTest {
                settle_s, each_s, ..
            }
            | Step::DynamicPoise {
                settle_s, each_s, ..
            }
            | Step::Cycle {
                settle_s, each_s, ..
            } => (*settle_s, *each_s),
            Step::Pause { .. } => (None, None),
        };
        (
            kept.0.unwrap_or_else(settle_default),
            kept.1.unwrap_or_else(each_default),
        )
    }

    /// Where the step keeps its Settle and Each Position; none for a
    /// Pause, which measures nothing.
    fn timings_mut(&mut self) -> Option<(&mut Option<f64>, &mut Option<f64>)> {
        match self {
            Step::PositionsTest {
                settle_s, each_s, ..
            }
            | Step::DynamicPoise {
                settle_s, each_s, ..
            }
            | Step::Cycle {
                settle_s, each_s, ..
            } => Some((settle_s, each_s)),
            Step::Pause { .. } => None,
        }
    }

    /// The positions the step keeps of its own: a Cycle's, a Full Wind
    /// Positions Test's.
    pub fn own_positions(&self) -> Option<&RunDownPositions> {
        match self {
            Step::Cycle { positions, .. } => Some(positions),
            Step::PositionsTest {
                wind: Wind::FullWind,
                positions,
                ..
            } => positions.as_ref(),
            _ => None,
        }
    }

    /// The step going through `to`, where it keeps positions of its own.
    pub fn set_positions(&mut self, to: RunDownPositions) {
        match self {
            Step::Cycle { positions, .. } => *positions = to,
            Step::PositionsTest {
                wind: Wind::FullWind,
                positions,
                ..
            } => *positions = Some(to),
            _ => {}
        }
    }

    fn is_full_wind_test(&self) -> bool {
        matches!(
            self,
            Step::PositionsTest {
                wind: Wind::FullWind,
                ..
            }
        )
    }

    /// Whether the step is a Cycle held in one position throughout: its
    /// row shows no Settle or Each Position (#3706).
    pub fn one_position(&self) -> bool {
        let Step::Cycle { positions, .. } = self else {
            return false;
        };
        match positions {
            RunDownPositions::Current | RunDownPositions::One(_) => true,
            RunDownPositions::Chosen(codes) => codes.len() == 1,
            RunDownPositions::CycleSix | RunDownPositions::CycleList => false,
        }
    }

    /// The step as a run keeps it: held in one position, which shows no
    /// Settle or Each Position, with [`HELD_STRETCH_S`] and the take's own
    /// settle for them, so a time not shown never decides when it ends;
    /// else as it is (#3706). [`Run::new`] writes it, and everything after
    /// reads the run's: one made earlier keeps the times it ran with.
    fn as_run(&self) -> Step {
        if self.one_position() {
            self.clone().timed(crate::take::SETTLE_S, HELD_STRETCH_S)
        } else {
            self.clone()
        }
    }

    /// Whether the step keeps no Settle and Each Position of its own: one
    /// kept before #3272, which ran with the app's ([`Plan::fill_timings`];
    /// Felix 64 on #3281). Tests read it; the app only fills them.
    #[cfg(test)]
    pub(crate) fn untimed(&self) -> bool {
        (self.clone().timings_mut()).is_some_and(|(s, e)| s.is_none() || e.is_none())
    }

    /// The step with its Settle and Each Position `settle_s` and `each_s`.
    pub fn timed(mut self, settle_s: f64, each_s: f64) -> Step {
        if let Some((s, e)) = self.timings_mut() {
            (*s, *e) = (Some(settle_s), Some(each_s));
        }
        self
    }

    /// The step keeping no Settle and Each Position of its own, as a step
    /// kept before #3272 did.
    fn without_timings(mut self) -> Step {
        if let Some((s, e)) = self.timings_mut() {
            (*s, *e) = (None, None);
        }
        self
    }

    /// The step with `settle` and `each` where it keeps none of its own.
    fn fill_timings(&mut self, settle: f64, each: f64) {
        if let Some((s, e)) = self.timings_mut() {
            s.get_or_insert(settle);
            e.get_or_insert(each);
        }
    }

    /// A Cycle's Until; none for the other steps.
    pub fn until(&self) -> Option<Until> {
        match self {
            Step::Cycle { until, .. } => Some(*until),
            _ => None,
        }
    }

    /// Whether the step ends when the watch stops, so ends the plan: a
    /// Cycle until it stops.
    pub fn ends_on_stop(&self) -> bool {
        self.until() == Some(Until::Stops)
    }

    /// When the step falls due, Unix seconds, for a run wound at
    /// `wound_unix`: only a 24 Hours After step has a time of its own;
    /// every other step starts once the step before it ends.
    pub(crate) fn due_unix(&self, wound_unix: f64) -> Option<f64> {
        self.waits_for_wind().then_some(day_after_unix(wound_unix))
    }

    /// Whether the step waits for [`DUE_AFTER_WIND_H`] after the wind
    /// before it starts: a 24 Hours After step.
    fn waits_for_wind(&self) -> bool {
        matches!(
            self,
            Step::PositionsTest {
                wind: Wind::DayAfter,
                ..
            }
        )
    }

    /// When a Cycle begun at `began_unix` ends by the clock, Unix
    /// seconds: after its hours, or that many hours after the wind (at
    /// once, if that has passed). None for the other steps and Untils,
    /// which end when the watch's visits, the watch, the user or the
    /// app's test ends them.
    pub(crate) fn ends_unix(&self, began_unix: f64, wound_unix: f64) -> Option<f64> {
        match self.until()? {
            Until::ForH { h } => Some(began_unix + h * 3600.0),
            Until::HoursAfterWind { h } => Some((wound_unix + h * 3600.0).max(began_unix)),
            _ => None,
        }
    }

    fn check(&self) -> Result<(), String> {
        let (settle_s, each_s) = self.timings();
        if !(settle_s.is_finite() && settle_s >= 0.0) {
            return Err(format!("a settle of {settle_s} s"));
        }
        if !(each_s.is_finite() && each_s > 0.0) {
            return Err(format!(
                "{each_s} s in each position: a time over 0 is needed"
            ));
        }
        match self {
            Step::PositionsTest { positions, .. } => {
                positions.as_ref().map_or(Ok(()), RunDownPositions::check)
            }
            Step::DynamicPoise { .. } => Ok(()),
            Step::Pause { note, .. } => pause::check_note(note),
            Step::Cycle {
                positions, until, ..
            } => {
                positions.check()?;
                until.check()
            }
        }
    }
}

/// A test plan: its name, unique among the plans kept, and its steps in
/// order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub name: String,
    pub steps: Vec<Step>,
}

impl Plan {
    /// The plan with the app's Settle and Each Position, `settle_s` and
    /// `each_s`, on each step that keeps none of its own: a step kept
    /// before #3272 ran with the app's, so goes on doing so (Felix 64 on
    /// #3281).
    pub fn fill_timings(&mut self, settle_s: f64, each_s: f64) {
        for s in &mut self.steps {
            s.fill_timings(settle_s, each_s);
        }
    }

    /// The plan with `list`, the positions the Positions Test held when
    /// the plans were first opened by a build with #3705, on each step
    /// that went through that list; whether any did. A step then has its
    /// own positions, so a second time changes nothing. Typed angles,
    /// which no step goes to, are left out; the six where none is left.
    pub fn fill_positions(&mut self, list: &[Position]) -> bool {
        let named: Vec<Position> = (list.iter().copied()).filter(|p| !p.is_typed()).collect();
        let mut filled = false;
        for s in &mut self.steps {
            if goes_through_list(s) {
                s.set_positions(picks::kept(&named));
                filled = true;
            }
        }
        filled
    }

    /// Whether step `i` comes after a Cycle until it stops, with no Full
    /// Wind pause between, so never starts: the watch has stopped by then.
    /// For `i` past the last step, whether the plan ends so.
    pub(crate) fn never_starts(&self, i: usize) -> bool {
        let since = &self.steps[self.wind_from(i)..i.min(self.steps.len())];
        !self.steps.get(i).is_some_and(Step::is_full_wind_pause)
            && since.iter().any(Step::ends_on_stop)
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("a plan needs a name".into());
        }
        if self.steps.is_empty() {
            return Err(format!("plan \"{}\" has no steps", self.name));
        }
        self.steps.iter().enumerate().try_for_each(|(i, s)| {
            s.check()
                .map_err(|e| format!("{}, step {}: {e}", self.name, i + 1))
        })
    }
}

/// Where a take made by a plan's step belongs, kept in its session file:
/// the run's id ([`Run::id`]) and the step's number, from 1 as the pane
/// numbers them. The Takes list groups a run's takes by it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanLink {
    pub run: String,
    pub step: u32,
}

/// One step of a run: when it began and ended (UTC, as
/// [`crate::recorder::utc`] writes it), and its take's folder name under
/// the watch's `takes/`. A Cycle keeps the positions it went through, by
/// their common codes, as they were when it began; a step that ended
/// because the watch stopped says so, and a Dynamic Poise skipped keeps
/// the verticals' mean that skipped it (#3272).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepRun {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub watch_stopped: bool,
    /// The watch's last beat, UTC, where it stopped: the step itself
    /// ends the silence's wait later (Walter 250 on #3281).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_beat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_deg: Option<f64>,
    /// The visits a Cycle left out, in order: each position's common code
    /// and why (#3415). In a test, the measurements not used because the
    /// stand moved, each position measured again (#3855).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<(String, crate::power_reserve::LeftOut)>,
    /// What a Pause keeps for a launch that finds the plan paused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<pause::Kept>,
}

/// One run of a plan on one watch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub(crate) schema: String,
    /// Random, made when the run starts; its takes name it ([`PlanLink`]).
    pub(crate) id: String,
    /// The watch's id ([`crate::library::Watch::id`]).
    pub(crate) watch: String,
    /// The plan as it was when the run started, each step with the times
    /// it runs with: editing the plan later changes no run.
    pub plan: Plan,
    /// When Start Plan was pressed, UTC.
    pub(crate) started: String,
    /// When the watch was fully wound, UTC: the start, or the time the
    /// user gave (`wound_given`). Every step's hours since full wind, and
    /// a 24 Hours After step's due time, count from it.
    pub(crate) wound: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) wound_given: bool,
    /// One for each of the plan's steps, in order.
    pub steps: Vec<StepRun>,
    /// When Stop Plan ended the run, UTC; none while it runs or after it
    /// ran to its end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
    /// The stretches the E-STOP held the stand, oldest first ([`Held`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) held: Vec<Held>,
}

/// A stretch the E-STOP held the run's stand: from the press to the end
/// of the settle after All Clear, UTC; `to` none while still held. A step
/// for a time gets it back; the watch's own deadlines don't move (Norm
/// 245 on #3285).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Held {
    from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<String>,
}

/// What a plan does next ([`next`]). Steps are numbered from 0 here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    /// Start step `0` now.
    Start(usize),
    /// Step `step` is due at `at_unix` (24 h after winding, or once the
    /// stand is no longer held): wait.
    Wait { step: usize, at_unix: f64 },
    /// Step `0` is running; the app's test ends it.
    Running(usize),
    /// Step `0`, a Cycle, has met its Until: end it.
    End(usize),
    /// Step `step`, a Dynamic Poise, is due with the verticals' mean at
    /// `mean_deg`, under [`POISE_SKIP_UNDER_DEG`]: skip it
    /// ([`Run::skip`]).
    Skip { step: usize, mean_deg: f64 },
    /// Nothing more starts: every step has run, the run was stopped, or
    /// the watch stopped.
    Done,
}

impl Run {
    /// A run of `plan` on the watch `watch`, started at `started` (UTC)
    /// with the watch wound then, or at `wound` where the user gave it.
    pub fn new(
        id: String,
        watch: &str,
        plan: &Plan,
        started: &str,
        wound: Option<&str>,
    ) -> Result<Run, String> {
        let steps = plan.laid_out().steps;
        let run = Run {
            schema: store::RUN_SCHEMA.to_string(),
            id,
            watch: watch.to_string(),
            plan: Plan {
                name: plan.name.clone(),
                steps: steps.iter().map(Step::as_run).collect(),
            },
            started: started.to_string(),
            wound: wound.unwrap_or(started).to_string(),
            wound_given: wound.is_some(),
            steps: vec![StepRun::default(); steps.len()],
            stopped: None,
            held: Vec::new(),
        };
        run.check()?;
        Ok(run)
    }

    /// The run's id, as its takes name it ([`PlanLink::run`]).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// When Start Plan was pressed, UTC.
    pub fn started(&self) -> &str {
        &self.started
    }

    /// The latest wound moment, Unix seconds (checked readable on load):
    /// what the step under way or next counts from.
    pub fn wound_unix(&self) -> f64 {
        self.wound_for(self.steps.len())
    }

    /// Hours since the run's latest wind at `at_unix`, to a tenth, as a step's
    /// take records them: a 24 Hours After step's included, whatever its
    /// pair's start (Norm 175 Q5, Norm 190 on #3095).
    pub fn wind_h_at(&self, at_unix: f64) -> f64 {
        crate::full_wind::hours_since(self.wound_unix(), at_unix)
    }

    /// Whether a Full Wind test that began at `began_unix` can be a 24
    /// Hours After step's pair in this run: begun at or after its latest wind,
    /// so the watch was neither wound nor let down between (Norm 190).
    pub fn pairs_with(&self, began_unix: f64) -> bool {
        began_unix >= self.wound_unix()
    }

    /// When step `i` began, Unix seconds; none before it begins.
    pub fn began_unix(&self, i: usize) -> Option<f64> {
        self.steps.get(i)?.began.as_deref().and_then(unix_of_utc)
    }

    /// The latest time the run notes, Unix seconds: its start, a step
    /// beginning or ending.
    fn last_noted_unix(&self) -> f64 {
        [&self.started, &self.wound]
            .into_iter()
            .chain(
                self.steps
                    .iter()
                    .flat_map(|s| s.began.iter().chain(s.ended.iter())),
            )
            .filter_map(|t| unix_of_utc(t))
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// Step `i` began at `at` (UTC), going through `positions` (a
    /// Cycle's, as [`RunDownPositions::positions`] gave them then; none
    /// for the other steps).
    pub fn begin(&mut self, i: usize, at: &str, positions: &[Position]) -> Result<(), String> {
        let s = self.step_mut(i)?;
        if s.began.is_some() {
            return Err(format!("step {} has already begun", i + 1));
        }
        s.began = Some(at.to_string());
        s.positions = positions.iter().map(|p| p.common().to_string()).collect();
        Ok(())
    }

    /// The positions step `i` went through, as it kept them when it
    /// began.
    pub fn positions(&self, i: usize) -> Vec<Position> {
        self.steps.get(i).map_or_else(Vec::new, |s| {
            s.positions
                .iter()
                .filter_map(|c| Position::parse(c))
                .collect()
        })
    }

    /// Step `i` ended at `at` (UTC) because the watch stopped, its last
    /// beat at `last_beat` (UTC), its take kept as `take`: nothing more
    /// starts (#3272).
    pub fn end_stopped(
        &mut self,
        i: usize,
        at: &str,
        last_beat: &str,
        take: Option<&str>,
    ) -> Result<(), String> {
        self.end(i, at, take)?;
        self.steps[i].watch_stopped = true;
        self.steps[i].last_beat = Some(last_beat.to_string());
        Ok(())
    }

    /// Step `i` under way left out its visit in `position` (a common
    /// code) for `why`: a Cycle's (#3415), or a test's first measurement
    /// there (#3855).
    pub fn leave_out(
        &mut self,
        i: usize,
        position: &str,
        why: crate::power_reserve::LeftOut,
    ) -> Result<(), String> {
        self.step_mut(i)?.left_out.push((position.into(), why));
        Ok(())
    }

    /// Step `i`, a Dynamic Poise due at `at` (UTC), skipped: the
    /// verticals averaged `mean_deg` ([`Next::Skip`]).
    pub fn skip(&mut self, i: usize, at: &str, mean_deg: f64) -> Result<(), String> {
        let s = self.step_mut(i)?;
        if s.began.is_some() {
            return Err(format!("step {} has already begun", i + 1));
        }
        s.began = Some(at.to_string());
        s.ended = Some(at.to_string());
        s.skipped_deg = Some(mean_deg);
        Ok(())
    }

    /// The E-STOP held the stand at `at` (UTC). Pressed again while held,
    /// or before the settle after All Clear is over, it is the same
    /// stretch, counted once (Norm 245 on #3285).
    pub fn hold(&mut self, at: &str) {
        let now = unix_of_utc(at);
        match self.held.last_mut() {
            Some(h) if h.to.is_none() => {}
            Some(h) if h.to.as_deref().and_then(unix_of_utc) > now => h.to = None,
            _ => self.held.push(Held {
                from: at.to_string(),
                to: None,
            }),
        }
    }

    /// All Clear: the stretch held ends at `to` (UTC), the end of the
    /// settle after it.
    pub fn unhold(&mut self, to: &str) {
        if let Some(h) = self.held.last_mut().filter(|h| h.to.is_none()) {
            h.to = Some(to.to_string());
        }
    }

    /// Held while Set Up changed the stand's set-up (Norm 258 on #3348):
    /// step `i`, when it runs for a time, measures its whole time again
    /// after the settle. The stretch held now starts back where the step
    /// began, taking in any held before it in the step. When it began,
    /// Unix seconds; None for any other step, whose clock is the
    /// watch's.
    pub fn hold_whole(&mut self, i: usize) -> Option<f64> {
        let began = self.steps.get(i)?.began.clone()?;
        let began_unix = unix_of_utc(&began)?;
        let timed = matches!(
            self.plan.steps.get(i).and_then(Step::until),
            Some(Until::ForH { .. })
        );
        let open = self.held.last().filter(|h| h.to.is_none())?;
        if !timed || unix_of_utc(&open.from)? <= began_unix {
            return None;
        }
        self.held
            .retain(|h| h.to.is_none() || unix_of_utc(&h.from).is_none_or(|f| f < began_unix));
        if let Some(h) = self.held.last_mut() {
            h.from = began;
        }
        Some(began_unix)
    }

    /// Whether the E-STOP holds the stand, All Clear not yet pressed.
    pub fn holding(&self) -> bool {
        self.held.last().is_some_and(|h| h.to.is_none())
    }

    /// The stretches held, Unix seconds; one still held runs to `now_unix`.
    fn held_spans(&self, now_unix: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.held.iter().filter_map(move |h| {
            let to = h.to.as_deref().map_or(Some(now_unix), unix_of_utc)?;
            Some((unix_of_utc(&h.from)?, to))
        })
    }

    /// Step `i`'s time owed at `now_unix`, seconds: the time held since it
    /// began, for a step that runs for a time; none for any other, whose
    /// clock is the watch's (Norm 245 on #3285).
    fn owed_s(&self, i: usize, now_unix: f64) -> f64 {
        let (Some(began), Some(Until::ForH { .. })) = (
            self.began_unix(i),
            self.plan.steps.get(i).and_then(Step::until),
        ) else {
            return 0.0;
        };
        self.held_spans(now_unix)
            .map(|(a, b)| (b.min(now_unix) - a.max(began)).max(0.0))
            .sum()
    }

    /// When the stretch held at `now_unix` is over: the end of its settle,
    /// or `now_unix` while still held. None when not held.
    fn held_until(&self, now_unix: f64) -> Option<f64> {
        let (_, to) = self.held_spans(now_unix).last()?;
        (self.holding() || now_unix < to).then_some(to)
    }

    /// Whether a step of the run ended because the watch stopped, and it
    /// hasn't been wound since.
    pub fn watch_stopped(&self) -> bool {
        let from = self.wind_from(self.steps.len());
        self.steps[from..].iter().any(|s| s.watch_stopped)
    }

    /// Step `i` ended at `at` (UTC), its take kept as `take` (the folder
    /// name under the watch's `takes/`; none where it kept no sound).
    pub fn end(&mut self, i: usize, at: &str, take: Option<&str>) -> Result<(), String> {
        let s = self.step_mut(i)?;
        if s.began.is_none() || s.ended.is_some() {
            return Err(format!("step {} is not running", i + 1));
        }
        s.ended = Some(at.to_string());
        s.take = take.map(str::to_string);
        Ok(())
    }

    /// The step under way, from 0: begun and not ended. One the plan was
    /// stopped in stays it.
    pub fn under_way(&self) -> Option<usize> {
        (self.steps.iter()).position(|s| s.began.is_some() && s.ended.is_none())
    }

    /// Stop Plan at `at` (UTC): nothing more starts. The step running, if
    /// any, keeps the take it was making (`take`, its folder name), and
    /// reads as stopped, not done (Hugh 152 on #3068).
    pub fn stop(&mut self, at: &str, take: Option<&str>) -> Result<(), String> {
        if self.stopped.is_some() {
            return Err("the plan was stopped".into());
        }
        unix_of_utc(at).ok_or_else(|| format!("\"{at}\" is not a UTC time"))?;
        if let Some(i) = self.under_way() {
            self.steps[i].take = take.map(str::to_string);
        }
        self.stopped = Some(at.to_string());
        self.check()
    }

    /// The link step `i`'s take keeps in its session file.
    pub fn link(&self, i: usize) -> PlanLink {
        PlanLink {
            run: self.id.clone(),
            step: u32::try_from(i + 1).unwrap_or(u32::MAX),
        }
    }

    /// Whether a step to come needs the take `made` by one of its steps: a
    /// 24 Hours After not yet ended, a Full Wind test's before it on the
    /// same wind (#4242).
    pub fn needs(&self, made: &PlanLink) -> bool {
        let steps = self.plan.steps.iter().zip(&self.steps);
        let mut from_it = steps.skip((made.step as usize).saturating_sub(1));
        made.run == self.id
            && from_it.next().is_some_and(|(s, _)| s.is_full_wind_test())
            && (from_it.take_while(|(s, _)| !s.is_full_wind_pause()))
                .any(|(s, ran)| s.waits_for_wind() && ran.ended.is_none())
    }

    /// Whether the take in the folder `dir` is step `i`'s: its session file
    /// names the run and the step ([`Self::link`]). Its folder's name alone
    /// may be another watch's take, begun in the same minute and filed here
    /// since (#3932).
    pub fn made(&self, i: usize, dir: &std::path::Path) -> Result<bool, String> {
        let take = crate::take_path::take_of(dir)?;
        Ok(take.is_some_and(|(m, _)| m.plan_run == Some(self.link(i))))
    }

    fn step_mut(&mut self, i: usize) -> Result<&mut StepRun, String> {
        if self.stopped.is_some() {
            return Err("the plan was stopped".into());
        }
        let n = self.steps.len();
        self.steps
            .get_mut(i)
            .ok_or_else(|| format!("step {} of {n}", i + 1))
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        if self.schema != store::RUN_SCHEMA {
            return Err(format!(
                "schema \"{}\", expected \"{}\"",
                self.schema,
                store::RUN_SCHEMA
            ));
        }
        if !store::is_run_id(&self.id) {
            return Err(format!("\"{}\" is not a plan run's id", self.id));
        }
        self.plan.check()?;
        if self.steps.len() != self.plan.steps.len() {
            return Err("one record is needed for each step".into());
        }
        let times = [&self.started, &self.wound]
            .into_iter()
            .chain(self.stopped.iter())
            .chain(
                self.held
                    .iter()
                    .flat_map(|h| once(&h.from).chain(h.to.iter())),
            )
            .chain(
                self.steps
                    .iter()
                    .flat_map(|s| s.began.iter().chain(s.ended.iter())),
            );
        for t in times {
            unix_of_utc(t).ok_or_else(|| format!("\"{t}\" is not a UTC time"))?;
        }
        // Wound after the start, no step's take would have hours since
        // full wind (Norm 179 on #3068).
        if unix_of_utc(&self.wound) > unix_of_utc(&self.started) {
            return Err("wound after the plan started".into());
        }
        Ok(())
    }
}

/// The step a run was at when the app stopped (numbered from 0), as the
/// next launch finds it at `now_unix`: the step running, ending or due
/// next, whichever [`next`] gives. None for a run that is done or was
/// stopped.
pub(crate) fn cut_step(run: &Run, now_unix: f64) -> Option<usize> {
    next(run, now_unix, &[]).step()
}

impl Next {
    /// The step it is about, from 0; none for [`Next::Done`].
    pub fn step(self) -> Option<usize> {
        match self {
            Next::Start(i)
            | Next::Running(i)
            | Next::End(i)
            | Next::Wait { step: i, .. }
            | Next::Skip { step: i, .. } => Some(i),
            Next::Done => None,
        }
    }
}

/// A run the app stopped in while it ran (the computer lost power, or
/// the app was closed or crashed), as the next launch finds it
/// ([`interrupted`]): how far it got. There is no Resume (#3198): the
/// launch ends the run here, as Stop Plan would have, so it opens as
/// saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Interrupted {
    /// The step it reached, from 0 ([`cut_step`]).
    pub step: usize,
    /// When it stopped, Unix seconds: when the app was last known to run
    /// the plan, the latest time the run notes or the end of the sound a
    /// take of the run holds, whichever is later. Never the launch's time
    /// (Norm 182 on #3072). While no take was being made (a step waiting
    /// for its time), the app may have run on after it, unheard.
    pub at_unix: f64,
    /// The folder name, under the watch's `takes/`, of the take step
    /// `step` was making when it stopped, where the watch keeps one
    /// naming the run and the step, begun since the step began: the
    /// newest. Kept as the step's take, as Stop Plan keeps it.
    pub take: Option<String>,
}

/// Whether `run`, one of a watch's whose takes are `takes`, was left
/// running when the app stopped, as a launch at `now_unix` finds it: a
/// step under way, ending or due ([`cut_step`]), and nothing running it
/// now. None for a run that is done or was stopped, and for one paused
/// ([`Run::paused`]), which comes back paused (#4789).
pub fn interrupted(run: &Run, takes: &[Take], now_unix: f64) -> Option<Interrupted> {
    if run.paused().is_some() {
        return None;
    }
    let step = cut_step(run, now_unix)?;
    let linked = |t: &&Take| t.plan_run.as_ref().is_some_and(|l| l.run == run.id);
    let start = |t: &Take| t.started_utc.as_deref().and_then(unix_of_utc);
    let heard_to = takes
        .iter()
        .filter(linked)
        .filter_map(|t| Some(start(t)? + t.duration_s.unwrap_or(0.0)))
        .fold(f64::NEG_INFINITY, f64::max);
    let began = run.began_unix(step);
    let under_way = began.is_some() && run.steps[step].ended.is_none();
    let since = began.unwrap_or(f64::INFINITY);
    let take = takes
        .iter()
        .filter(linked)
        .filter(|t| t.plan_run.as_ref().is_some_and(|l| *l == run.link(step)))
        .filter_map(|t| Some((start(t)?, t)))
        .filter(|&(at, _)| under_way && at >= since)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, t)| t.name.clone());
    Some(Interrupted {
        step,
        at_unix: run.last_noted_unix().max(heard_to),
        take,
    })
}

/// What the plan does next, for its run `run` at `now_unix`, with the
/// watch's whole visits `reads` so far (oldest first; [`Read`]): the one
/// rule the runner follows. Steps run in their order; a 24 Hours After
/// step waits for its due time; a Dynamic Poise due with the verticals
/// under [`POISE_SKIP_UNDER_DEG`] is skipped; a Cycle ends when its Until
/// is met, by the clock or by its visits ([`until::judge`]); nothing
/// starts after the watch stopped or after a Cycle until it stops, but
/// the next Full Wind pause; Stop Plan ends it. A Cycle until Continue, or
/// until it stops, is ended by the runner, and so is a Pause.
pub fn next(run: &Run, now_unix: f64, reads: &[Read]) -> Next {
    let Some(i) = run.current().filter(|_| run.stopped.is_none()) else {
        return Next::Done;
    };
    let (wound, reads) = (run.wound_for(i), run.reads_since_wind(i, reads));
    let step = &run.plan.steps[i];
    let began = run.steps[i].began.as_deref().and_then(unix_of_utc);
    // Held, nothing ends but by the watch stopping, which the runner
    // hears, and nothing starts until the settle after All Clear is over
    // (Norm 245 on #3285).
    if began.is_some() && run.holding() {
        return Next::Running(i);
    }
    if let (None, Some(at_unix)) = (began, run.held_until(now_unix)) {
        return Next::Wait { step: i, at_unix };
    }
    match began {
        Some(began) => {
            let owed = run.owed_s(i, now_unix);
            let timed = (step.ends_unix(began, wound)).is_some_and(|e| now_unix >= e + owed);
            let read = step
                .until()
                .and_then(|u| until::judge(u, &run.positions(i), i, reads, wound, now_unix));
            if timed || read == Some(until::Judged::Met) {
                Next::End(i)
            } else {
                Next::Running(i)
            }
        }
        None => match step.due_unix(wound) {
            Some(at) if now_unix < at => Next::Wait {
                step: i,
                at_unix: at,
            },
            _ => match (step, until::poise_skip(reads)) {
                (Step::DynamicPoise { .. }, Some(mean_deg)) => Next::Skip { step: i, mean_deg },
                _ => Next::Start(i),
            },
        },
    }
}

/// Where step `i` of `run` stands at `now_unix`, as its row in the Test
/// Plan pane says it ([`words::row_state`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowState {
    /// Ended at `ended_unix`, after `length_s`.
    Done { ended_unix: f64, length_s: f64 },
    /// A Cycle that the watch stopping ended `wind_h` hours after the
    /// wind, before its Until (`until`) was met (#3272).
    WatchStopped { wind_h: f64, until: Until },
    /// A Pause under way, for `for_s` so far.
    Paused { for_s: f64 },
    /// Passed over: the watch stopped, and the plan went on to the next
    /// Full Wind pause.
    PassedOver,
    /// A Dynamic Poise skipped: the verticals averaged `mean_deg`.
    Skipped { mean_deg: f64 },
    /// Running for `elapsed_s` of `length_s`, where its length is known
    /// (a Hold a Position step's): the app gives a test step's.
    Now {
        elapsed_s: f64,
        length_s: Option<f64>,
    },
    /// Was running when Stop Plan ended the run at `stopped_unix`, after
    /// `length_s`.
    Stopped { stopped_unix: f64, length_s: f64 },
    /// Due at `at_unix`, 24 h after winding, still to come.
    Due { at_unix: f64 },
    /// Due 24 h after winding, before the plan starts, so before the
    /// wind's time is known.
    DueAfterWind,
    /// A 24 Hours After step that the steps before it push past its due
    /// time: it starts after step `step` (numbered from 1), `hours` or
    /// more after winding ([`set_before_h`]; Hugh 155 on #3076).
    AfterHolds { step: usize, hours: u32 },
    /// A step with no positions of its own ([`needs_positions`]): the plan
    /// can't start.
    NeedsPositions,
    /// A 24 Hours After step with no Full Wind Positions Test before it
    /// to pair with ([`needs_full_wind_before`]): the plan can't start.
    NeedsFullWind,
    /// Starts after step `0` (numbered from 1) ends.
    After(usize),
    /// Would start now, but the E-STOP holds the stand (#3871).
    AfterAllClear,
    /// Comes after a Cycle until it stops, or the watch stopped first:
    /// never starts.
    NeverStarts,
    /// As [`RowState::NeverStarts`], but a Full Wind pause after it goes on
    /// with the plan.
    StoppedByThen,
    /// Never began: Stop Plan ended the run first.
    NotRun,
}

/// Step `i`'s [`RowState`] in `run` at `now_unix`; none for a first step
/// not yet begun (the runner starts it at once, unless the E-STOP holds
/// the stand). After Stop Plan nothing counts on: the running step reads
/// stopped, the rest not run (Hugh 152 on #3068). A due time already past
/// reads as after the step before, which is when it starts.
pub fn row_state(run: &Run, i: usize, now_unix: f64) -> Option<RowState> {
    let (step, rec) = (run.plan.steps.get(i)?, run.steps.get(i)?);
    let began = rec.began.as_deref().and_then(unix_of_utc);
    let ended = rec.ended.as_deref().and_then(unix_of_utc);
    let stopped = run.stopped.as_deref().and_then(unix_of_utc);
    let wound = run.wound_for(i);
    match (began, ended, stopped) {
        _ if rec.skipped_deg.is_some() => rec
            .skipped_deg
            .map(|mean_deg| RowState::Skipped { mean_deg }),
        (Some(_), Some(e), _) if rec.watch_stopped && !step.ends_on_stop() => {
            let last = rec.last_beat.as_deref().and_then(unix_of_utc);
            step.until().map(|until| RowState::WatchStopped {
                wind_h: crate::full_wind::hours_since(wound, last.unwrap_or(e)),
                until,
            })
        }
        (Some(b), Some(e), _) => Some(RowState::Done {
            ended_unix: e,
            // Never under 0, where the computer's clock was set back in it.
            length_s: (e - b).max(0.0),
        }),
        (Some(b), None, Some(s)) => Some(RowState::Stopped {
            stopped_unix: s,
            length_s: (s - b).max(0.0),
        }),
        (Some(b), None, None) if step.is_pause() => Some(RowState::Paused {
            for_s: (now_unix - b).max(0.0),
        }),
        (Some(b), None, None) => Some(RowState::Now {
            elapsed_s: (now_unix - b - run.owed_s(i, now_unix)).max(0.0),
            length_s: step.ends_unix(b, wound).map(|e| e - b),
        }),
        _ if run.passed_over(i) => Some(RowState::PassedOver),
        (None, _, Some(_)) => Some(RowState::NotRun),
        _ if run.stopped_before(i) || run.plan.never_starts(i) => Some(never_starts(&run.plan, i)),
        _ if needs_full_wind_before(&run.plan, i) => Some(RowState::NeedsFullWind),
        _ if set_before_h(&run.plan, i).is_some() => after_holds(&run.plan, i),
        _ => match step.due_unix(wound) {
            // Its wind is still to come.
            Some(_) if run.plan.wind_from(i) > run.wind_from(i) => Some(RowState::DueAfterWind),
            Some(at_unix) if at_unix > now_unix => Some(RowState::Due { at_unix }),
            _ if run.holding() && run.steps[..i].iter().all(|s| s.ended.is_some()) => {
                Some(RowState::AfterAllClear)
            }
            _ => i.checked_sub(1).map(|_| RowState::After(i)),
        },
    }
}

/// Step `i`'s [`RowState`] in `plan` before it starts, as the Test Plan
/// pane lists it: none for the first step; a step with no positions yet
/// says so; a 24 Hours After step due after the wind; a step after a Run
/// Down never starts; any other after the step before it.
pub fn row_before_start(plan: &Plan, i: usize) -> Option<RowState> {
    let step = plan.steps.get(i)?;
    if no_positions(step) {
        Some(RowState::NeedsPositions)
    } else if plan.never_starts(i) {
        Some(never_starts(plan, i))
    } else if needs_full_wind_before(plan, i) {
        Some(RowState::NeedsFullWind)
    } else if set_before_h(plan, i).is_some() {
        after_holds(plan, i)
    } else if step.waits_for_wind() {
        Some(RowState::DueAfterWind)
    } else {
        i.checked_sub(1).map(|_| RowState::After(i))
    }
}

/// How step `i` of `plan`, which the watch stops before, reads.
fn never_starts(plan: &Plan, i: usize) -> RowState {
    match plan.full_wind_pause_from(i) {
        Some(_) => RowState::StoppedByThen,
        None => RowState::NeverStarts,
    }
}

/// When step `i` of `plan`, begun `at` seconds after the wind, ends as
/// planned, on the same clock: a test after its stops times its Settle and
/// Each Position, a Cycle after its hours or at its hours after the wind.
/// The stand's turns aren't counted. A Full Wind pause ends at 0, the new
/// wind. None for a Cycle that its visits, the watch or the user ends, and
/// for any other pause.
fn planned_end_s(plan: &Plan, i: usize, at: f64) -> Option<f64> {
    let s = &plan.steps[i];
    let (settle, each) = s.timings();
    let stops = |n: usize| n as f64 * (settle + each);
    match s {
        Step::PositionsTest { .. } => {
            let from = at.max(s.due_unix(0.0).unwrap_or(0.0));
            Some(from + stops(test_positions(plan, i).len()))
        }
        Step::DynamicPoise { .. } => Some(at + stops(Position::UPRIGHT.len())),
        Step::Cycle { .. } => s.ends_unix(at, 0.0),
        Step::Pause { full_wind, .. } => full_wind.then_some(0.0),
    }
}

/// The positions step `i` of `plan`, a Positions Test, goes through: its
/// own, or its Full Wind step's 24 hours after. The six where a run made
/// before #3705 doesn't say.
fn test_positions(plan: &Plan, i: usize) -> Vec<Position> {
    let own = if plan.steps[i].waits_for_wind() {
        full_wind_step(plan, i)
    } else {
        Some(i)
    };
    own.and_then(|j| plan.steps[j].own_positions())
        .map_or_else(|| Position::ALL.to_vec(), RunDownPositions::picked)
}

/// Seconds after its wind at which the steps before step `i` have ended
/// at the soonest, by their set lengths ([`planned_end_s`]): a Cycle of no
/// set length adds nothing (Hugh 155 on #3076, with Norm 184; the tests'
/// lengths, #3429).
fn set_before_s(plan: &Plan, i: usize) -> f64 {
    (0..i.min(plan.steps.len())).fold(0.0, |at, j| planned_end_s(plan, j, at).unwrap_or(at))
}

/// For a 24 Hours After step `i` that the steps before it push past
/// [`DUE_AFTER_WIND_H`] by their set lengths, the hours they end after
/// winding, whole and rounded down: the step can start that many hours or
/// more after winding, since the steps of no set length and the stand's
/// turns only add to it (Hugh 155 on #3076, #3429). None for any other
/// step, and at 24 h or less.
pub fn set_before_h(plan: &Plan, i: usize) -> Option<u32> {
    let waits = plan.steps.get(i).is_some_and(Step::waits_for_wind);
    let s = set_before_s(plan, i);
    (waits && s > DUE_AFTER_WIND_H * 3600.0).then(|| (s / 3600.0).floor() as u32)
}

/// Whether step `i` of `plan` is a 24 Hours After step with no Full Wind
/// Positions Test before it in the plan: its only pair is this run's own
/// Full Wind test, never one from before the run's wind (Norm 175 Q5,
/// Norm 190 and Hugh 160 on #3095). Such a plan may be saved, never
/// started.
pub fn needs_full_wind_before(plan: &Plan, i: usize) -> bool {
    plan.steps.get(i).is_some_and(Step::waits_for_wind) && full_wind_step(plan, i).is_none()
}

/// The Full Wind Positions Test a 24 Hours After step `i` of `plan` is
/// set against, from 0: the last before it on the same wind.
pub fn full_wind_step(plan: &Plan, i: usize) -> Option<usize> {
    let from = plan.wind_from(i);
    let before = plan.steps.get(from..i)?;
    before
        .iter()
        .rposition(Step::is_full_wind_test)
        .map(|k| from + k)
}

/// Whether `s`, kept before #3705, goes through the Positions Test's list,
/// which [`Plan::fill_positions`] gives it.
fn goes_through_list(s: &Step) -> bool {
    match s.own_positions() {
        None => s.is_full_wind_test(),
        Some(p) => *p == RunDownPositions::CycleList,
    }
}

/// Whether `s` has no positions of its own to go through: a Cycle kept
/// at Current Position Only before #3705, since a plan names its own, or a
/// step still at the Positions Test's list.
fn no_positions(s: &Step) -> bool {
    s.own_positions() == Some(&RunDownPositions::Current) || goes_through_list(s)
}

/// The first step of `plan`, from 0, with no positions of its own yet:
/// the plan can't start until they are picked.
pub fn needs_positions(plan: &Plan) -> Option<usize> {
    plan.steps.iter().position(no_positions)
}

/// For a Cycle `i` of `plan` until it has fallen from full wind, the
/// first of its positions that no step up to it is sure to visit within
/// [`FULL_WIND_REF_H`] of the wind, so that would have no full-wind
/// reference (Norm 242 and Hugh 199 on #3272). A visit is sure when every
/// step before it has a known length: a test's positions or stops times
/// its Settle and Each Position, a Cycle's hours, or its hours after the
/// wind. A visit counts from its start, before its Settle, as
/// [`until::fall`] times it. None for every other step, and for one with
/// no positions yet.
pub fn needs_reference(plan: &Plan, i: usize) -> Option<Position> {
    let step = plan.steps.get(i)?;
    if !matches!(step.until(), Some(Until::FallenBy { .. })) {
        return None;
    }
    let limit = FULL_WIND_REF_H * 3600.0;
    let mut sure: Vec<Position> = Vec::new();
    let mut at = 0.0;
    for (j, s) in plan.steps[..=i].iter().enumerate() {
        let (settle, each) = s.timings();
        let visits = s.own_positions().map_or_else(Vec::new, |p| p.picked());
        for (q, p) in until::distinct(&visits).into_iter().enumerate() {
            if at + q as f64 * (settle + each) <= limit {
                sure.push(p);
            }
        }
        if s.is_full_wind_pause() {
            sure.clear();
        }
        at = planned_end_s(plan, j, at).unwrap_or(f64::INFINITY);
    }
    (step.own_positions()?.picked().into_iter()).find(|p| !sure.contains(p))
}

/// The first step of `plan` that [`needs_full_wind_before`], from 0; none
/// where every 24 Hours After step has its pair before it.
pub fn first_unpaired(plan: &Plan) -> Option<usize> {
    (0..plan.steps.len()).find(|&i| needs_full_wind_before(plan, i))
}

/// [`RowState::AfterHolds`] for step `i` of `plan`, where
/// [`set_before_h`] gives its hours.
fn after_holds(plan: &Plan, i: usize) -> Option<RowState> {
    Some(RowState::AfterHolds {
        step: i,
        hours: set_before_h(plan, i)?,
    })
}

#[cfg(test)]
#[path = "plan/plan_tests.rs"]
mod tests;
