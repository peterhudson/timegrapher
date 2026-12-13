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
//! the first beat; the Power Reserve's run time counts from the first beat.
//! They are different quantities (Norm 175 on #3062, Q5).

pub mod store;
pub mod takes;
pub mod words;

use crate::full_wind::unix_of_utc;
use crate::library::Take;
use crate::session::Position;
use serde::{Deserialize, Serialize};

/// Hours from the wind at which a 24 Hours After step falls due, and a
/// Hold a Position step held until 24 h after winding ends (Norm 175 on
/// #3062, Q5): 24.0 h, timed from the wind.
pub(crate) const DUE_AFTER_WIND_H: f64 = 24.0;

/// Unix seconds [`DUE_AFTER_WIND_H`] after the wind at `wound_unix`: the
/// one rule for when a 24 Hours After step falls due and a hold until
/// 24 h after winding ends.
pub(crate) fn day_after_unix(wound_unix: f64) -> f64 {
    wound_unix + DUE_AFTER_WIND_H * 3600.0
}

/// How long a Hold a Position step may hold, hours, as the Edit Plan
/// sheet offers them, before "until 24 h after winding" (#3062 spec,
/// pick 1A: a set time, or until 24 h after winding).
pub const HOLD_FOR_H: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 12.0];

/// The Dynamic Poise step's stop counts, the first the default: 8 stops
/// 45° apart, 12 at 30°, 16 at 22.5° (#3062 spec, pick 3A).
pub const POISE_STOPS: [u8; 3] = [8, 12, 16];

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

/// Which positions a Run Down step runs in (#3062 spec, pick 2A).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RunDownPositions {
    /// The position the stand holds when the step starts, as today's
    /// Power Reserve Test.
    Current,
    /// DU DD CD CL CU CR, one visit each, round and round.
    CycleSix,
    /// The Positions Test's own list, round and round.
    CycleList,
    /// The positions the user chose, in their order, round and round:
    /// Witschi's codes ([`Position::code`]).
    Chosen(Vec<String>),
}

impl RunDownPositions {
    /// The positions a run-down goes through, in order, round and round:
    /// `current` alone for [`RunDownPositions::Current`], the six for
    /// [`RunDownPositions::CycleSix`], `list` (the Positions Test's own
    /// list) for [`RunDownPositions::CycleList`], and the chosen ones in
    /// their order. The one place a choice becomes positions, for the
    /// Power Reserve pane's Positions menu and a plan's Run Down step
    /// alike; a code that names no position is left out.
    pub fn positions(&self, current: Position, list: &[Position]) -> Vec<Position> {
        match self {
            RunDownPositions::Current => vec![current],
            RunDownPositions::CycleSix => Position::ALL.to_vec(),
            RunDownPositions::CycleList => list.to_vec(),
            RunDownPositions::Chosen(codes) => {
                codes.iter().filter_map(|c| Position::parse(c)).collect()
            }
        }
    }
}

/// One step of a plan. Settle and Each Position are the Positions Test's
/// own settings and are never copied into a plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Step {
    /// A Positions Test at full wind or 24 hours after.
    PositionsTest { wind: Wind },
    /// A Dynamic Poise test over `stops` upright stops ([`POISE_STOPS`]).
    DynamicPoise { stops: u8 },
    /// Hold `position` (Witschi's code) and listen, for `for_s` seconds,
    /// or, with none, until [`DUE_AFTER_WIND_H`] after the wind.
    HoldAPosition {
        position: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        for_s: Option<f64>,
    },
    /// Listen until the watch stops. Steps after it never start.
    RunDown { positions: RunDownPositions },
}

impl Step {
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
                wind: Wind::DayAfter
            }
        )
    }

    /// When a Hold a Position step begun at `began_unix` ends, Unix
    /// seconds: after its time, or [`DUE_AFTER_WIND_H`] after the wind
    /// (at once, if that has passed). None for the other steps, which end
    /// when the app's test ends them.
    pub(crate) fn hold_ends_unix(&self, began_unix: f64, wound_unix: f64) -> Option<f64> {
        match self {
            Step::HoldAPosition { for_s: Some(s), .. } => Some(began_unix + s),
            Step::HoldAPosition { for_s: None, .. } => {
                Some(day_after_unix(wound_unix).max(began_unix))
            }
            _ => None,
        }
    }

    /// The position a Hold a Position step holds.
    pub fn held(&self) -> Option<Position> {
        match self {
            Step::HoldAPosition { position, .. } => Position::parse(position),
            _ => None,
        }
    }

    fn check(&self) -> Result<(), String> {
        match self {
            Step::PositionsTest { .. } => Ok(()),
            Step::DynamicPoise { stops } if POISE_STOPS.contains(stops) => Ok(()),
            Step::DynamicPoise { stops } => Err(format!("{stops} poise stops: 8, 12 or 16")),
            Step::HoldAPosition { position, for_s } => {
                Position::parse(position)
                    .ok_or_else(|| format!("\"{position}\" is not a position"))?;
                match for_s {
                    Some(s) if !(s.is_finite() && *s > 0.0) => {
                        Err(format!("hold for {s} s: a time over 0 is needed"))
                    }
                    _ => Ok(()),
                }
            }
            Step::RunDown {
                positions: RunDownPositions::Chosen(list),
            } => {
                if list.is_empty() {
                    return Err("a run-down cycles at least one position".into());
                }
                list.iter().try_for_each(|p| {
                    Position::parse(p)
                        .map(|_| ())
                        .ok_or_else(|| format!("\"{p}\" is not a position"))
                })
            }
            Step::RunDown { .. } => Ok(()),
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
    /// Whether step `i` comes after a Run Down, so never starts: a
    /// run-down ends when the watch stops.
    pub(crate) fn never_starts(&self, i: usize) -> bool {
        self.steps
            .iter()
            .take(i)
            .any(|s| matches!(s, Step::RunDown { .. }))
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
/// the watch's `takes/`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepRun {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub began: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub take: Option<String>,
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
    /// The plan as it was when the run started: editing the plan later
    /// changes no run.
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
    /// Each time the app stopped while the run ran (the computer lost
    /// power, or the app was closed) and the run was resumed after, in
    /// order ([`Run::resume`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) cuts: Vec<Cut>,
}

/// The app stopped while a run ran, at `at`, and Resume took the run up
/// again at `resumed` (both UTC). Steps due in between start at the
/// resume, with their true hours since full wind (Norm 175 on #3062, Q5
/// and Q7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Cut {
    pub(crate) at: String,
    pub(crate) resumed: String,
}

/// What a plan does next ([`next`]). Steps are numbered from 0 here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Next {
    /// Start step `0` now.
    Start(usize),
    /// Step `step` is due at `at_unix` (24 h after winding): wait.
    Wait { step: usize, at_unix: f64 },
    /// Step `0` is running; the app's test ends it.
    Running(usize),
    /// Step `0`, a Hold a Position, has held its time: end it.
    End(usize),
    /// Nothing more starts: every step has run, the run was stopped, or
    /// the rest come after a Run Down.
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
        let run = Run {
            schema: store::RUN_SCHEMA.to_string(),
            id,
            watch: watch.to_string(),
            plan: plan.clone(),
            started: started.to_string(),
            wound: wound.unwrap_or(started).to_string(),
            wound_given: wound.is_some(),
            steps: vec![StepRun::default(); plan.steps.len()],
            stopped: None,
            cuts: Vec::new(),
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

    /// The wound moment, Unix seconds (checked readable on load).
    pub fn wound_unix(&self) -> f64 {
        unix_of_utc(&self.wound).unwrap_or(f64::NAN)
    }

    /// Hours since the run's wind at `at_unix`, to a tenth, as a step's
    /// take records them: a 24 Hours After step's included, whatever its
    /// pair's start (Norm 175 Q5, Norm 190 on #3095).
    pub fn wind_h_at(&self, at_unix: f64) -> f64 {
        crate::full_wind::hours_since(self.wound_unix(), at_unix)
    }

    /// Whether a Full Wind test that began at `began_unix` can be a 24
    /// Hours After step's pair in this run: begun at or after its wind,
    /// so the watch was neither wound nor let down between (Norm 190).
    pub fn pairs_with(&self, began_unix: f64) -> bool {
        began_unix >= self.wound_unix()
    }

    /// When step `i` began, Unix seconds; none before it begins.
    pub fn began_unix(&self, i: usize) -> Option<f64> {
        self.steps.get(i)?.began.as_deref().and_then(unix_of_utc)
    }

    /// When step `i` last started, Unix seconds: when it began, or, where
    /// the app stopped while it was under way, the last resume after
    /// that, from which the app measures it again in a new take. A guided
    /// test measured again at a resume counts its hours since full wind
    /// from there (Norm 175 on #3062, Q5 and Q7); a hold's time still
    /// counts from when it began. None before it begins.
    pub fn restarted_unix(&self, i: usize) -> Option<f64> {
        let began = self.began_unix(i)?;
        let ended = self.steps[i].ended.as_deref().and_then(unix_of_utc);
        let resumed = self
            .cuts
            .iter()
            .filter_map(|c| Some((unix_of_utc(&c.at)?, unix_of_utc(&c.resumed)?)))
            .filter(|&(at, resumed)| at >= began && ended.is_none_or(|e| e >= resumed))
            .map(|(_, resumed)| resumed)
            .fold(began, f64::max);
        Some(resumed)
    }

    /// The latest time the run notes, Unix seconds: its start, a step
    /// beginning or ending, a resume.
    fn last_noted_unix(&self) -> f64 {
        [&self.started, &self.wound]
            .into_iter()
            .chain(
                self.steps
                    .iter()
                    .flat_map(|s| s.began.iter().chain(s.ended.iter())),
            )
            .chain(self.cuts.iter().flat_map(|c| [&c.at, &c.resumed]))
            .filter_map(|t| unix_of_utc(t))
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// Step `i` began at `at` (UTC).
    pub fn begin(&mut self, i: usize, at: &str) -> Result<(), String> {
        let s = self.step_mut(i)?;
        if s.began.is_some() {
            return Err(format!("step {} has already begun", i + 1));
        }
        s.began = Some(at.to_string());
        Ok(())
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

    /// Stop Plan at `at` (UTC): nothing more starts. The step running, if
    /// any, keeps the take it was making (`take`, its folder name), and
    /// reads as stopped, not done (Hugh 152 on #3068).
    pub fn stop(&mut self, at: &str, take: Option<&str>) -> Result<(), String> {
        if self.stopped.is_some() {
            return Err("the plan was stopped".into());
        }
        unix_of_utc(at).ok_or_else(|| format!("\"{at}\" is not a UTC time"))?;
        if let Some(s) = self
            .steps
            .iter_mut()
            .find(|s| s.began.is_some() && s.ended.is_none())
        {
            s.take = take.map(str::to_string);
        }
        self.stopped = Some(at.to_string());
        self.check()
    }

    /// Resume: the app stopped at `at` with the run not done, and the
    /// user took it up again at `resumed` (both UTC). Refused after Stop
    /// Plan, for a cut before the run started or the last resume, and for
    /// a resume before its cut.
    pub fn resume(&mut self, at: &str, resumed: &str) -> Result<(), String> {
        if self.stopped.is_some() {
            return Err("the plan was stopped".into());
        }
        self.cuts.push(Cut {
            at: at.to_string(),
            resumed: resumed.to_string(),
        });
        let checked = self.check();
        if checked.is_err() {
            self.cuts.pop();
        }
        checked
    }

    /// The link step `i`'s take keeps in its session file.
    pub fn link(&self, i: usize) -> PlanLink {
        PlanLink {
            run: self.id.clone(),
            step: u32::try_from(i + 1).unwrap_or(u32::MAX),
        }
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
                self.steps
                    .iter()
                    .flat_map(|s| s.began.iter().chain(s.ended.iter())),
            )
            .chain(self.cuts.iter().flat_map(|c| [&c.at, &c.resumed]));
        for t in times {
            unix_of_utc(t).ok_or_else(|| format!("\"{t}\" is not a UTC time"))?;
        }
        // Wound after the start, no step's take would have hours since
        // full wind (Norm 179 on #3068).
        if unix_of_utc(&self.wound) > unix_of_utc(&self.started) {
            return Err("wound after the plan started".into());
        }
        self.check_cuts()
    }

    /// Each cut after the start and the resume before it, and each resume
    /// at or after its cut.
    fn check_cuts(&self) -> Result<(), String> {
        let mut after = unix_of_utc(&self.started);
        for c in &self.cuts {
            let (at, resumed) = (unix_of_utc(&c.at), unix_of_utc(&c.resumed));
            if at < after {
                return Err(format!("stopped at {} before the run went on", c.at));
            }
            if resumed < at {
                return Err(format!("resumed at {} before it stopped", c.resumed));
            }
            after = resumed;
        }
        Ok(())
    }
}

/// The step a run was at when the app stopped (numbered from 0), as the
/// next launch finds it at `now_unix`: the step running, ending or due
/// next, whichever [`next`] gives. None for a run that is done or was
/// stopped, which has nothing to resume.
pub(crate) fn cut_step(run: &Run, now_unix: f64) -> Option<usize> {
    match next(run, now_unix) {
        Next::Start(i) | Next::Running(i) | Next::End(i) | Next::Wait { step: i, .. } => Some(i),
        Next::Done => None,
    }
}

/// A run the app stopped in while it ran, as the next launch finds it
/// ([`interrupted`]): the launch prompt's step and time, and the take the
/// step under way was making.
#[derive(Clone, Debug, PartialEq)]
pub struct Interrupted {
    /// The step to resume, from 0 ([`cut_step`]).
    pub step: usize,
    /// The cut, Unix seconds: when the app was last known to run the
    /// plan, the latest time the run notes or the end of the sound a take
    /// of the run holds, whichever is later. Never the launch's time: the
    /// prompt's "<when>", and the time Resume and Stop Plan note for the
    /// cut (Norm 182 on #3072). While no take was being made (a step
    /// waiting for its time), the app may have run on after it, unheard.
    pub at_unix: f64,
    /// The folder name, under the watch's `takes/`, of the take step
    /// `step` was making at the cut, where the watch keeps one naming the
    /// run and the step, begun since the step last started: the newest.
    /// A Run Down continues its original take after a cut, so it can
    /// predate the latest resume.
    /// Stop Plan notes it as the step's take, as it does in a running app.
    pub take: Option<String>,
}

/// The cut to ask about at launch. Read just the selected Run Down's
/// checkpoint, leaving the library cache and its audio lengths unchanged.
/// If the app stopped again before saving new sound, the resume itself
/// is still the latest known point. Older takes keep the estimate.
pub fn interrupted_in(
    run: &Run,
    watch: &crate::library::WatchEntry,
    now_unix: f64,
) -> Option<Interrupted> {
    let mut cut = interrupted(run, &watch.takes, now_unix)?;
    if matches!(run.plan.steps[cut.step], Step::RunDown { .. }) {
        let take = watch
            .takes
            .iter()
            .find(|t| Some(&t.name) == cut.take.as_ref());
        let captured = take.and_then(|t| {
            crate::recorder::last_capture(
                &watch.take_dir(t),
                &run.link(cut.step),
                t.started_utc.as_deref()?,
            )
        });
        if let Some(at) = captured {
            cut.at_unix = run.last_noted_unix().max(at);
        }
    }
    Some(cut)
}

/// Whether `run`, one of a watch's whose takes are `takes`, was left
/// running when the app stopped, as a launch at `now_unix` finds it: a
/// step under way, ending or due ([`cut_step`]), and nothing running it
/// now. None for a run that is done or was stopped.
pub fn interrupted(run: &Run, takes: &[Take], now_unix: f64) -> Option<Interrupted> {
    let step = cut_step(run, now_unix)?;
    let linked = |t: &&Take| t.plan_run.as_ref().is_some_and(|l| l.run == run.id);
    let start = |t: &Take| t.started_utc.as_deref().and_then(unix_of_utc);
    let heard_to = takes
        .iter()
        .filter(linked)
        .filter_map(|t| Some(start(t)? + t.duration_s.unwrap_or(0.0)))
        .fold(f64::NEG_INFINITY, f64::max);
    let under_way = run.steps[step].began.is_some() && run.steps[step].ended.is_none();
    // A Run Down alone carries on in the same take across each cut.
    // Re-measured steps still need a take made since the last resume.
    let since = match run.plan.steps[step] {
        Step::RunDown { .. } => run.began_unix(step),
        _ => run.restarted_unix(step),
    }
    .unwrap_or(f64::INFINITY);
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

/// What the plan does next, for its run `run` at `now_unix`: the one
/// rule the runner follows. Steps run in their order; a 24 Hours After
/// step waits for its due time; a Hold a Position step ends when its
/// time is up; a step after a Run Down never starts; Stop Plan ends it.
pub fn next(run: &Run, now_unix: f64) -> Next {
    if run.stopped.is_some() {
        return Next::Done;
    }
    let wound = run.wound_unix();
    let Some(i) = run.steps.iter().position(|s| s.ended.is_none()) else {
        return Next::Done;
    };
    if run.plan.never_starts(i) {
        return Next::Done;
    }
    let step = &run.plan.steps[i];
    match run.steps[i].began.as_deref().and_then(unix_of_utc) {
        Some(began) => match step.hold_ends_unix(began, wound) {
            Some(end) if now_unix >= end => Next::End(i),
            _ => Next::Running(i),
        },
        None => match step.due_unix(wound) {
            Some(at) if now_unix < at => Next::Wait {
                step: i,
                at_unix: at,
            },
            _ => Next::Start(i),
        },
    }
}

/// Where step `i` of `run` stands at `now_unix`, as its row in the Test
/// Plan pane says it ([`words::row_state`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowState {
    /// Ended at `ended_unix`, after `length_s`.
    Done { ended_unix: f64, length_s: f64 },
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
    /// A 24 Hours After step that the holds before it push past its due
    /// time: it starts after step `step` (numbered from 1), `hours` or
    /// more after winding ([`set_hold_before_h`]; Hugh 155 on #3076).
    AfterHolds { step: usize, hours: u32 },
    /// A 24 Hours After step with no Full Wind Positions Test before it
    /// to pair with ([`needs_full_wind_before`]): the plan can't start.
    NeedsFullWind,
    /// Starts after step `0` (numbered from 1) ends.
    After(usize),
    /// Comes after a Run Down: never starts.
    NeverStarts,
    /// Never began: Stop Plan ended the run first.
    NotRun,
}

/// Step `i`'s [`RowState`] in `run` at `now_unix`; none for a first step
/// not yet begun (the runner starts it at once). After Stop Plan nothing
/// counts on: the running step reads stopped, the rest not run (Hugh 152
/// on #3068). A due time already past reads as after the step before,
/// which is when it starts.
pub fn row_state(run: &Run, i: usize, now_unix: f64) -> Option<RowState> {
    let (step, rec) = (run.plan.steps.get(i)?, run.steps.get(i)?);
    let began = rec.began.as_deref().and_then(unix_of_utc);
    let ended = rec.ended.as_deref().and_then(unix_of_utc);
    let stopped = run.stopped.as_deref().and_then(unix_of_utc);
    let wound = run.wound_unix();
    match (began, ended, stopped) {
        (Some(b), Some(e), _) => Some(RowState::Done {
            ended_unix: e,
            length_s: e - b,
        }),
        (Some(b), None, Some(s)) => Some(RowState::Stopped {
            stopped_unix: s,
            length_s: (s - b).max(0.0),
        }),
        (Some(b), None, None) => Some(RowState::Now {
            elapsed_s: (now_unix - b).max(0.0),
            length_s: step.hold_ends_unix(b, wound).map(|e| e - b),
        }),
        (None, _, Some(_)) => Some(RowState::NotRun),
        _ if run.plan.never_starts(i) => Some(RowState::NeverStarts),
        _ if needs_full_wind_before(&run.plan, i) => Some(RowState::NeedsFullWind),
        _ if set_hold_before_h(&run.plan, i).is_some() => after_holds(&run.plan, i),
        _ => match step.due_unix(wound) {
            Some(at_unix) if at_unix > now_unix => Some(RowState::Due { at_unix }),
            _ => i.checked_sub(1).map(|_| RowState::After(i)),
        },
    }
}

/// Step `i`'s [`RowState`] in `plan` before it starts, as the Test Plan
/// pane lists it: none for the first step; a 24 Hours After step due
/// after the wind; a step after a Run Down never starts; any other after
/// the step before it.
pub fn row_before_start(plan: &Plan, i: usize) -> Option<RowState> {
    let step = plan.steps.get(i)?;
    if plan.never_starts(i) {
        Some(RowState::NeverStarts)
    } else if needs_full_wind_before(plan, i) {
        Some(RowState::NeedsFullWind)
    } else if set_hold_before_h(plan, i).is_some() {
        after_holds(plan, i)
    } else if step.waits_for_wind() {
        Some(RowState::DueAfterWind)
    } else {
        i.checked_sub(1).map(|_| RowState::After(i))
    }
}

/// Seconds the Hold a Position steps before step `i` hold by their set
/// time: a hold until 24 h after winding adds nothing (Hugh 155 on #3076,
/// with Norm 184).
pub(crate) fn set_hold_before_s(plan: &Plan, i: usize) -> f64 {
    plan.steps
        .iter()
        .take(i)
        .filter_map(|s| match s {
            Step::HoldAPosition { for_s, .. } => *for_s,
            _ => None,
        })
        .sum()
}

/// For a 24 Hours After step `i` whose holds before it last more than
/// [`DUE_AFTER_WIND_H`] by their set times, those hours, whole and rounded
/// down: the step can start that many hours or more after winding, since
/// the steps of no set length (tests, run-downs) only add to it (Hugh 155
/// on #3076). None for any other step, and at 24 h of holds or less.
pub fn set_hold_before_h(plan: &Plan, i: usize) -> Option<u32> {
    let waits = plan.steps.get(i).is_some_and(Step::waits_for_wind);
    let s = set_hold_before_s(plan, i);
    (waits && s > DUE_AFTER_WIND_H * 3600.0).then(|| (s / 3600.0).floor() as u32)
}

/// Whether step `i` of `plan` is a 24 Hours After step with no Full Wind
/// Positions Test before it in the plan: its only pair is this run's own
/// Full Wind test, never one from before the run's wind (Norm 175 Q5,
/// Norm 190 and Hugh 160 on #3095). Such a plan may be saved, never
/// started.
pub fn needs_full_wind_before(plan: &Plan, i: usize) -> bool {
    let full = Step::PositionsTest {
        wind: Wind::FullWind,
    };
    plan.steps.get(i).is_some_and(Step::waits_for_wind) && !plan.steps[..i].contains(&full)
}

/// The first step of `plan` that [`needs_full_wind_before`], from 0; none
/// where every 24 Hours After step has its pair before it.
pub fn first_unpaired(plan: &Plan) -> Option<usize> {
    (0..plan.steps.len()).find(|&i| needs_full_wind_before(plan, i))
}

/// [`RowState::AfterHolds`] for step `i` of `plan`, where
/// [`set_hold_before_h`] gives its hours.
fn after_holds(plan: &Plan, i: usize) -> Option<RowState> {
    Some(RowState::AfterHolds {
        step: i,
        hours: set_hold_before_h(plan, i)?,
    })
}

#[cfg(test)]
#[path = "plan/plan_tests.rs"]
mod tests;
