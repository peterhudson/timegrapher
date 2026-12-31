//! Running a test plan (#3062, A4): Start Plan on the Listen card starts
//! the plan set up on the Bench, and each frame the runner asks core what
//! comes next ([`plan::next`]) and does it: a Positions Test or a Dynamic
//! Poise through the bench's guided test, its stand turning the watch as
//! for any test (#3052); a 24 Hours After step waiting for its time; a
//! Cycle by the bench's Power Reserve Test, its stand turning the watch
//! through the step's positions (A5). Each step keeps its own take in
//! the watch, its session file naming the run ([`plan::PlanLink`]), and
//! the run file in the watch's folder notes when each step began and
//! ended and which take it kept ([`plan::store`]). Stop Plan… asks first;
//! stopping keeps every step's take.
//!
//! What a plan does next, when a step is due, every word and every row's
//! state are core's; this only runs the steps. The guided test's own
//! clock (Settling, Measuring, Turn) stays in the app, as for a test
//! started by hand.

use super::*;
pub(super) use crate::guided::utc_of;
use std::path::PathBuf;
use timegrapher_core::plan::{self, store, Next, Run, Step, Wind};
use timegrapher_core::power_reserve::{cycle, Ending};

/// The step a plan runs now, as the app runs it.
enum Doing {
    /// A Positions Test or a Dynamic Poise: the bench's guided test.
    Test { i: usize },
    /// A Cycle: the bench's Power Reserve Test, its stand turning the
    /// watch through the step's positions (A5).
    RunDown { i: usize },
}

impl Doing {
    fn step(&self) -> usize {
        match self {
            Doing::Test { i } | Doing::RunDown { i } => *i,
        }
    }
}

/// A plan running on a bench, from Start Plan until a new plan is set up:
/// its run as last written, where that is kept, and the step under way.
pub(super) struct Running {
    pub(super) run: Run,
    /// The run file, in the watch's `plan-runs/`.
    path: PathBuf,
    /// The watch's folder, and its name as the plan started
    /// ([`TimegrapherApp::plan_watch_name`]).
    watch_dir: PathBuf,
    watch: String,
    doing: Option<Doing>,
    /// Stop Plan pressed at this Unix second, the run not yet noting it:
    /// the step's take is still being kept.
    stopping: Option<f64>,
    /// Stop Plan… pressed on the Listen card, its question open.
    pub(super) stop_ask: bool,
    /// Why the plan stopped on its own (a stand, no pair), said once the
    /// stop is noted, after the take under way is saved, so the save's
    /// own words don't hide it.
    stop_why: Option<String>,
    /// That is a save that failed, which one that works puts right.
    stop_unsaved: bool,
    /// That reason once the stop is noted, for the pane to keep showing.
    stopped_why: Option<String>,
    /// The beat rate the last step to end listened at, as it was set (none:
    /// Auto), and the one its take's session file then gave: on Auto, a
    /// test's gives the rate it heard (#2375).
    listened_at: Option<(Option<u32>, Option<u32>)>,
    /// When the stop was last tried in the run's file, where it couldn't be
    /// written: stopped here alone, and tried again a minute on (#3867).
    stop_unwritten: Option<Instant>,
    /// The app's own Settle and Each Position while a step runs with the
    /// step's ([`Step::timings`]): put back when it ends, and what the
    /// settings keep meanwhile (#3272).
    app_timings: Option<(f64, f64)>,
    /// The Position card's own 6 | 10 while a step runs, which may put it
    /// at 10: kept and put back as those are (#3871).
    app_ten: Option<bool>,
    /// The visits the run's rules read, from the steps ended
    /// ([`plan::next`]'s `reads`, #3272).
    pub(super) reads: Vec<plan::until::Read>,
    /// The Cycle under way's.
    pub(super) live_reads: Option<super::plan_reads::LiveReads>,
    /// Continue pressed on the Cycle step until Continue under way.
    continued: Option<usize>,
    /// What the save of the last take that a step waits for holds (#3915).
    keeping: Option<session::Metadata>,
    /// The message saying why a change to a take that is not the plan's
    /// couldn't be saved, shown again as the next step listens (#4133).
    pub(super) not_kept: Option<(String, bool)>,
    /// What the pause under way still shows.
    pub(super) pause: super::plan_pause::Shown,
}

impl Running {
    /// `run`, kept at `path` in the folder `watch_dir` of the watch called
    /// `watch`, with no step under way.
    pub(super) fn new(run: Run, path: PathBuf, watch_dir: PathBuf, watch: String) -> Running {
        Running {
            run,
            path,
            watch_dir,
            watch,
            doing: None,
            stopping: None,
            stop_why: None,
            stop_unsaved: false,
            stopped_why: None,
            stop_unwritten: None,
            listened_at: None,
            app_timings: None,
            app_ten: None,
            reads: Vec::new(),
            live_reads: None,
            continued: None,
            keeping: None,
            not_kept: None,
            stop_ask: false,
            pause: Default::default(),
        }
    }

    /// Whether the plan runs at `now`: a step under way or still to
    /// come, Stop Plan not pressed.
    pub(super) fn runs_at(&self, now: f64) -> bool {
        self.stopping.is_none()
            && (self.doing.is_some() || plan::next(&self.run, now, &[]) != Next::Done)
    }

    /// The watch's folder the run's takes are kept in.
    pub(super) fn watch_dir(&self) -> &std::path::Path {
        &self.watch_dir
    }

    /// Why the plan stopped on its own, once noted; none for Stop Plan.
    pub(super) fn stopped_why(&self) -> Option<&str> {
        self.stopped_why.as_deref()
    }

    /// Move Watches… moved the folder `from` to `to`: the run file and
    /// the watch's folder are where the move put them.
    pub(super) fn moved(&mut self, from: &std::path::Path, to: &std::path::Path) {
        for p in [&mut self.path, &mut self.watch_dir] {
            if let Ok(rest) = p.strip_prefix(from) {
                *p = to.join(rest);
            }
        }
    }
}

/// Now, Unix seconds, as the runner's frames read it: in a test on this
/// thread, the test's clock where it set one ([`tests::CLOCK`]).
pub(super) fn plan_clock() -> f64 {
    #[cfg(test)]
    if let Some(t) = tests::CLOCK.with(std::cell::Cell::get) {
        return t;
    }
    guided::unix_now()
}

/// Why the plan stopped when its input went with no error of its own.
pub(super) const INPUT_LOST: &str = "The input stopped or didn't open.";

/// Why the plan stopped when another Watches folder was chosen.
const WATCH_GONE: &str = "Its watch isn't in the Watches folder now.";

/// Why the plan stopped when a change to the last take couldn't be saved.
const NOT_KEPT: &str = "The change to the last take couldn't be saved. It is still on the Bench.";

/// The plan stopping because its stand couldn't turn the watch or hold
/// it, `said` in a sentence, for every kind of step: the outcome on the
/// first line, which the status bar shows (Hugh 160 on #3095).
pub(super) fn stand_stopped(said: &str) -> String {
    format!("{}\n{}", plan::words::PLAN_STOPPED, said)
}

impl TimegrapherApp {
    /// Why Start Plan can't start the plan set up, if it can't.
    /// The Test Plan pane says the same under the plan's title (#3530).
    /// In this order (Hugh 160 on #3095, Hugh 175 on #3129, Hugh 211 on
    /// #3530): no plan picked (#3170); the library only read, its reason as
    /// the hover (#3162); no stand to turn the watch, where a step has to
    /// ([`plan::pause::needs_stand`]); a step with no positions of its own
    /// yet (#3705); a 24 Hours After step with no Full Wind Positions Test
    /// before it to pair with; a fall with no full-wind visit before it;
    /// the stand not set up, as a test begun on it would refuse it
    /// (#3107); no watch picked. Steps are numbered as they run
    /// ([`plan::Plan::laid_out`]).
    pub(super) fn start_plan_why_not(&self) -> Option<String> {
        let Some(p) = self.plan_picked() else {
            return Some(plan::words::NEEDS_PLAN.into());
        };
        let p = &p.laid_out();
        // A copy that only reads the library (another copy holds its lock)
        // writes no run into it (Felix 52, #3162).
        if let Ok(Some(l)) = &self.library {
            if let Some(why) = &l.read_only {
                return Some(why.clone());
            }
        }
        let stand = self.station().stand.as_ref();
        if stand.is_none() && plan::pause::needs_stand(p) {
            return Some(plan::words::NEEDS_STAND.into());
        }
        if let Some(i) = plan::needs_positions(p) {
            return Some(plan::words::needs_positions_hover(i));
        }
        if let Some(i) = plan::first_unpaired(p) {
            return Some(plan::words::needs_full_wind_hover(i));
        }
        // A fall with no full-wind visit before it, as its card says
        // (Hugh 199 on #3272).
        let names = self.position_names;
        let lacking = (0..p.steps.len()).find_map(|i| plan::words::reference_line(p, i, names));
        if lacking.is_some() {
            return lacking;
        }
        if stand.is_some_and(stand_turn::unready) {
            return Some(plan::words::STAND_NOT_SET_UP.into());
        }
        if self.open_watch().is_none() {
            return Some(plan::words::NEEDS_WATCH.into());
        }
        None
    }

    /// Start Plan: the plan set up starts now on the watch picked, wound
    /// fully now, and its first step begins.
    pub(super) fn start_plan(&mut self) {
        self.start_plan_at(plan_clock());
    }

    /// [`Self::start_plan`] at `now`, Unix seconds.
    pub(super) fn start_plan_at(&mut self, now: f64) {
        self.plans_follow_timings();
        if self.ready_test() != Some(NewTake::TestPlan) || self.start_plan_why_not().is_some() {
            return;
        }
        let (Some(p), Some(w)) = (self.plan_picked().cloned(), self.open_watch().cloned()) else {
            return;
        };
        // Not into a library being moved: asked again once it is.
        if self.moving_refuses(&w.dir) {
            return;
        }
        let at = utc_of(now);
        let made = Run::new(store::new_run_id(), &w.watch.id, &p, &at, None).and_then(|run| {
            let path = store::create_run(&w.dir, &run)?;
            Ok((run, path))
        });
        let (run, path) = match made {
            Ok(r) => r,
            Err(e) => return self.error(format!("Couldn't start the plan: {e}")),
        };
        applog::info(&format!("test plan \"{}\" started", p.name.trim()));
        self.bench.test.test_ready = None;
        // The before-start line asks for a full wind: the watch is wound
        // now, and every step's take counts its hours from here.
        self.set_watch_wound(Some(now));
        let running = Running::new(run, path, w.dir.clone(), w.watch.name.clone());
        self.bench.test.plan_run = Some(running);
        // Started while the E-STOP holds the stand: the run opens held,
        // and its first step waits for All Clear (Walter 269 on #3324).
        if self.held_here() {
            self.plan_hold(now);
        }
        self.plan_tick_at(now);
    }

    /// Whether a plan runs on this bench: started, not stopped, with a
    /// step to come or under way.
    pub(super) fn plan_running(&self) -> bool {
        self.plan_running_at(plan_clock())
    }

    pub(super) fn plan_running_at(&self, now: f64) -> bool {
        self.bench.plan_running_at(now)
    }

    /// Why a test's pane can't set a New Test up: a plan runs, between its
    /// steps too, and its takes are its own (#3487); or the Bench listens
    /// to a take of its own ([`Self::holds_the_bench`], #3730).
    pub(super) fn new_test_why_not(&self) -> Option<&'static str> {
        if self.plan_running() {
            return Some("A test plan is running: Stop Plan… on the Listen card ends it.");
        }
        self.watches_busy().filter(|_| self.holds_the_bench())
    }

    /// The runs some bench runs at `now`, by id: the Takes table says
    /// Running on their rows (A8).
    pub(super) fn plans_running(&self, now: f64) -> Vec<String> {
        (self.benches())
            .filter_map(|b| b.test.plan_run.as_ref())
            .filter(|r| r.runs_at(now))
            .map(|r| r.run.id().to_string())
            .collect()
    }

    /// At launch: every run kept in the library's watches that the app
    /// stopped in (the computer lost power, or the app was closed or
    /// crashed) ends where it got to, as Stop Plan would have ended it
    /// ([`plan::interrupted`]). There is no Resume (#3198): the run opens
    /// as saved, its takes kept, its rows saying the step it reached and
    /// when it stopped.
    pub(super) fn stop_cut_short_plans(&mut self) {
        self.stop_cut_short_plans_at(plan_clock());
    }

    /// [`Self::stop_cut_short_plans`] at `now`, Unix seconds. A run some
    /// bench runs now is not one. A copy of the app that only reads the
    /// library (another copy holds its lock, and may be running the plan)
    /// touches none: the next launch that holds the lock ends them (Felix
    /// 52).
    pub(super) fn stop_cut_short_plans_at(&mut self, now: f64) {
        let running = self.plans_running(now);
        let Ok(Some(l)) = &self.library else {
            return;
        };
        if l.read_only.is_some() {
            return;
        }
        let cut: Vec<(PathBuf, Run, plan::Interrupted)> = (l.watches.iter())
            .flat_map(|e| {
                (e.plan_runs.iter())
                    .filter(|r| !running.iter().any(|id| id == r.id()))
                    .filter_map(|r| {
                        Some((
                            e.dir.clone(),
                            r.clone(),
                            plan::interrupted(r, &e.takes, now)?,
                        ))
                    })
            })
            .collect();
        if cut.is_empty() {
            return;
        }
        for (dir, run, found) in cut {
            if self.moving_refuses(&dir) {
                continue;
            }
            let at = utc_of(found.at_unix);
            let ended = store::run_path(&dir, run.id())
                .and_then(|p| store::update_run(&p, |r| r.stop(&at, found.take.as_deref())));
            match ended {
                Ok(_) => applog::info(&format!(
                    "test plan \"{}\" ended at step {} after the app stopped",
                    run.plan.name.trim(),
                    found.step + 1
                )),
                Err(e) => self.error(format!("Couldn't note that the plan stopped\n{e}")),
            }
        }
        self.scan_library();
    }

    /// The step the plan running is at (from 0): the one under way, else
    /// the one it waits for.
    pub(super) fn plan_step(&self) -> Option<usize> {
        let r = self.bench.test.plan_run.as_ref()?;
        if let Some(d) = &r.doing {
            return Some(d.step());
        }
        plan::next(&r.run, plan_clock(), &r.reads).step()
    }

    /// Whether the plan running on this bench waits for its next step's
    /// time, with none under way.
    pub(super) fn plan_awaits_step(&self) -> bool {
        let r = self.bench.test.plan_run.as_ref();
        r.is_some_and(|r| r.doing.is_none() && r.runs_at(plan_clock()))
    }

    /// Follow the plan running on this bench, shown or not: each frame,
    /// and from the listening thread, so a step due while the window
    /// isn't drawn still starts (#3424).
    pub(super) fn plan_tick(&mut self) {
        self.plan_tick_at(plan_clock());
    }

    /// [`Self::plan_tick`] at `now`, Unix seconds.
    pub(super) fn plan_tick_at(&mut self, now: f64) {
        if self.bench.test.plan_run.is_none() {
            return;
        }
        // While Move Watches… moves its watch, the run waits: nothing
        // is written to its file and no step starts or ends until it is
        // where the move put it (Felix 46 on #3095).
        if self
            .bench
            .test
            .plan_run
            .as_ref()
            .is_some_and(|r| self.moving_holds(&r.path))
        {
            return;
        }
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        if r.stopping.is_some() {
            return self.finish_stop();
        }
        if r.stop_unwritten
            .is_some_and(|t| t.elapsed() >= STREAM_RETRY)
        {
            self.write_stop_again();
        }
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        match r.doing.take() {
            Some(Doing::Test { i }) => self.follow_plan_test(i, now),
            Some(Doing::RunDown { i }) => self.follow_plan_run_down(i, now),
            None => match plan::next(&r.run, now, &r.reads) {
                Next::Start(_) if self.keeps_last_take(now) => {}
                Next::Start(i) => self.begin_plan_step(i, now),
                Next::Skip { step, mean_deg } => self.skip_plan_step(step, mean_deg, now),
                _ => {}
            },
        }
    }

    /// The guided test of step `i`: ended, its take kept, the step ends.
    fn follow_plan_test(&mut self, i: usize, now: f64) {
        self.plan_wind_h(i);
        let begun = self.bench.test.guided.is_some();
        // The input didn't open for the test (unplugged, busy), or went
        // part way: nothing more is heard, so the plan stops saying why
        // (Vernon 265 on #3095, #3421), the take so far kept. Before its
        // stand, which stops too once nothing listens.
        let went = (self.bench.test.guided.as_ref()).is_some_and(|t| !t.ended_whole())
            && self.plan_input_fault().is_some();
        if (!begun || went) && self.plan_input_lost() {
            if begun {
                self.plan_doing(Doing::Test { i });
            }
            return self.stop_plan_because(now, self.input_stopped());
        }
        // The stand stopped part way (a limit, the encoder's seam, its
        // controller gone): the test would wait for a hand, but nobody is
        // watching a plan, so it stops saying why, as a hold's does
        // (Walter 196 on #3095). The take so far is kept.
        let fault = (self.bench.test.guided.as_ref())
            .filter(|g| g.readings.is_none())
            .and_then(|g| {
                let why = g.stand_fault.as_deref()?;
                Some(match g.stand_fell {
                    Some(fell) => {
                        let at = g.position().core().file_code();
                        cycle::position_fault_text(at, fell, why, self.position_names)
                    }
                    None => reserve_cycle::couldnt_turn(why),
                })
            });
        if let Some(said) = fault {
            self.plan_doing(Doing::Test { i });
            return self.stop_plan_because(now, stand_stopped(&said));
        }
        let ended = begun && !self.guided_running() && !self.running() && !self.plan_saving();
        // No regular beat in any position: the watch stopped or isn't
        // heard, and a later step would hear no more (#3870).
        let nothing = (self.bench.test.guided.as_ref()).is_some_and(guided::Test::heard_nothing);
        if ended && nothing {
            self.plan_doing(Doing::Test { i });
            self.stop_plan_because(now, plan::words::nothing_heard_stopped());
        } else if ended {
            self.end_plan_step(i, now);
        } else if let Some(r) = self.bench.test.plan_run.as_mut() {
            r.doing = Some(Doing::Test { i });
        }
    }

    /// Step `i`, a Cycle run as the Power Reserve Test: ended when core
    /// says its Until is met, or when the watch stopped (or by Stop Plan),
    /// its take kept. A Cycle not until it stops that the watch stopping
    /// ended ends the plan, its row saying so. Its input or recording
    /// failing, or the time limit reached with its Until not met, stops
    /// the plan saying why, its take kept (#3421). The stand failing to
    /// turn the watch to the first position stops the plan saying why, as
    /// for any step; failing part way, a Cycle until it stops goes on where
    /// it stopped, and any other stops the plan (Hugh 211 on #3415). One
    /// whose time is up while its stand still waits to be told it matches
    /// its drawing never began, so it stops the plan too (#3869). So does
    /// one that heard no beat, by core's rule (`Heard::unheard`, #4687),
    /// unless Continue ends it: somebody is there.
    fn follow_plan_run_down(&mut self, i: usize, now: f64) {
        let reads = self.plan_reads(now);
        let (over, continued) = (self.bench.test.plan_run.as_ref()).map_or((false, false), |r| {
            let over = plan::next(&r.run, now, &reads) == Next::End(i);
            (over, r.continued == Some(i))
        });
        let met = over || continued;
        let unheard = (self.bench.test.reserve.as_ref()).is_some_and(|t| t.unheard(over));
        if met && self.reserve_running() {
            // What is noted here is noted in this step.
            self.plan_doing(Doing::RunDown { i });
            if self.reserve_first_asks() {
                let said = reserve_cycle::couldnt_turn(stand_turn::NOT_ANSWERED);
                return self.stop_plan_because(now, stand_stopped(&said));
            }
            // A turn under way finishes first: cut, nobody would know where
            // the stand is, and the next step would ask (#3869). What the
            // stand has answered by now is taken in.
            if let Some(heard) = self.heard_now() {
                self.reserve_stand_follow(heard);
            }
            if self.reserve_running() && !self.reserve_turning() {
                // Its time over with no sound at all: no take is kept, so it
                // isn't done but its input at fault (Walter 297 on #3861).
                if self.nothing_heard() && self.input_quiet() {
                    self.input_silent();
                } else if unheard && !continued {
                    return self.stop_plan_because(now, plan::words::no_beat_stopped(i));
                } else {
                    self.plan_ends_reserve();
                }
            }
        } else if unheard {
            self.plan_doing(Doing::RunDown { i });
            return self.stop_plan_because(now, plan::words::no_beat_stopped(i));
        }
        let t = self.bench.test.reserve.as_ref();
        let never_turned = t.is_some_and(|t| t.cycle.is_none());
        let stops = never_turned || self.plan_stops_with_its_stand();
        if let Some(said) = (self.bench.test.reserve_fault.clone()).filter(|_| stops) {
            self.plan_doing(Doing::RunDown { i });
            return self.stop_plan_because(now, stand_stopped(&said));
        }
        let begun = t.is_some();
        if !begun && self.plan_input_lost() {
            return self.stop_plan_because(now, self.input_stopped());
        }
        let ended = begun && !self.reserve_running() && !self.running() && !self.plan_saving();
        let ending = (self.bench.test.reserve.as_ref()).and_then(|t| t.ending);
        let cut_short = match ending {
            Some(Ending::InputFailed | Ending::RecordingFailed) => Some(self.input_stopped()),
            Some(e @ (Ending::Limit | Ending::StopNotConfirmed)) if !met => {
                let run = t.and_then(|t| t.results.as_ref());
                let said = run.map_or_else(|| e.text_after(None), |r| r.ending_text());
                Some(format!("{}\n{said}.", plan::words::PLAN_STOPPED))
            }
            _ => None,
        };
        let stopped = !met && ending.is_some_and(Ending::found_stopped);
        if let Some(why) = cut_short.filter(|_| ended) {
            self.plan_doing(Doing::RunDown { i });
            self.stop_plan_because(now, why);
        } else if ended {
            // The watch's last beat, as long before now as the audio since
            // it (Walter 250 on #3281).
            let last_beat = (self.bench.test.reserve.as_ref())
                .filter(|_| stopped)
                .map(|t| now - (t.now_s - t.heard.last_s.unwrap_or(t.now_s)).max(0.0));
            self.end_plan_step_as(i, now, last_beat);
        } else {
            self.plan_doing(Doing::RunDown { i });
        }
    }

    /// The step this bench's plan has under way: begun, not ended (its take
    /// kept).
    pub(super) fn plan_step_under_way(&self) -> Option<usize> {
        let r = self.bench.test.plan_run.as_ref()?;
        if r.run.stopped.is_some() {
            return None;
        }
        r.run.under_way()
    }

    /// Whether the plan stops once its stand can turn its Cycle no more:
    /// one that isn't until the watch stops measures named positions, so
    /// it never listens in none (Hugh 211 on #3415). False with no plan.
    pub(super) fn plan_stops_with_its_stand(&self) -> bool {
        let step = self.plan_step_under_way().and_then(|i| {
            let r = self.bench.test.plan_run.as_ref()?;
            r.run.plan.steps.get(i)
        });
        step.is_some_and(|s| !s.ends_on_stop())
    }

    /// The step under way left out its visit in `position`, or a test's
    /// measurement there, for `why`: noted in the run, for the step's row
    /// (#3415, #3855).
    pub(super) fn plan_leaves_out(
        &mut self,
        position: &str,
        why: timegrapher_core::power_reserve::LeftOut,
    ) {
        let Some(i) = self.plan_step_under_way() else {
            return;
        };
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        match store::update_run(&r.path, |run| run.leave_out(i, position, why)) {
            Ok(run) => r.run = run,
            Err(e) => self.error(format!("Couldn't note the plan's step {}: {e}", i + 1)),
        }
    }

    /// A plan's Cycle counts its power reserve from the wind Start Plan
    /// set (#3272): the true seconds from that wind to the test's first
    /// beat, on the run's own times (its step's start, then its take's
    /// clock from there to the beat, the first turn and any E-STOP in it
    /// included, #3853). 0 outside a plan, where the test began at full
    /// wind.
    pub(super) fn plan_wind_s(&self) -> f64 {
        let (Some(r), Some(t)) = (
            self.bench.test.plan_run.as_ref(),
            self.bench.test.reserve.as_ref(),
        ) else {
            return 0.0;
        };
        let (Some(began), Some(first)) = (
            r.doing.as_ref().and_then(|d| r.run.began_unix(d.step())),
            t.heard.first_s,
        ) else {
            return 0.0;
        };
        let to_true = self.to_true();
        let wind_s = began - r.run.wound_unix() + to_true(first) - to_true(0.0);
        if wind_s.is_finite() {
            wind_s.max(0.0)
        } else {
            0.0
        }
    }

    /// A 24 Hours After step `i`'s test records its hours from the run's
    /// wind to when the step began, not from its pair's start (Norm 175
    /// Q5, Norm 190 on #3095): one rule, core's.
    fn plan_wind_h(&mut self, i: usize) {
        let Some(r) = self.bench.test.plan_run.as_ref() else {
            return;
        };
        let Some(h) = r.run.began_unix(i).map(|b| r.run.wind_h_at(b)) else {
            return;
        };
        if let Some((_, wind_h)) = self
            .bench
            .test
            .guided
            .as_mut()
            .and_then(|g| g.full.as_mut())
        {
            *wind_h = h;
        }
    }

    /// Whether nothing listens for the step under way and nothing will:
    /// no take running, no input opening, no Microphone question open (a
    /// question waits for a hand, it hasn't failed).
    fn plan_input_lost(&self) -> bool {
        !self.running()
            && !self.opening_input()
            && self.confirm != Some(Confirm::Microphone)
            && self.bench.test.guided_after_ask.is_none()
    }

    /// The plan stopping because its input didn't open or went: why, on
    /// the line after the outcome, from the input's own fault (its open
    /// failing, else the recording's), never the status bar's last
    /// message, which may be about something else (Hugh 160 on #3095).
    pub(super) fn input_stopped(&self) -> String {
        let why = self.plan_input_fault().unwrap_or_else(|| INPUT_LOST.into());
        format!("{}\n{why}", plan::words::PLAN_STOPPED)
    }

    /// The input's own fault, else the recording's.
    fn plan_input_fault(&self) -> Option<String> {
        (self.bench.recording.input_fault.clone())
            .or_else(|| (self.bench.session.recording_fault()).map(|f| f.description()))
    }

    /// Whether a save is still being written, or asks wait on one: a
    /// step's take is noted only once it is kept, its sound or its
    /// analysis alone (#3875). Says nothing, unlike [`Self::saving_busy`],
    /// since it is asked each frame.
    pub(super) fn plan_saving(&self) -> bool {
        !self.bench.keeping.after_save.is_empty()
            || self.bench.keeping.saving.is_some()
            || self.kept_writing()
    }

    /// The watch the run on bench `b` was started on, by id, in the library
    /// open now.
    pub(super) fn plan_watch(&self, b: &bench::Bench) -> Option<String> {
        let own = self.plan_watch_entry(b.test.plan_run.as_ref()?)?;
        Some(own.watch.id.clone())
    }

    fn plan_watch_entry(&self, r: &Running) -> Option<&library::WatchEntry> {
        let Ok(Some(l)) = &self.library else {
            return None;
        };
        l.watches.iter().find(|e| e.dir == r.watch_dir)
    }

    /// What run `r`'s watch is called now: it may have been renamed since
    /// the start (#3871). As it was then, out of another library.
    pub(super) fn plan_watch_name<'a>(&'a self, r: &'a Running) -> &'a str {
        self.plan_watch_entry(r).map_or(&r.watch, |e| &e.watch.name)
    }

    /// A new take for step `i`: the take before is kept already, so the
    /// Bench is cleared for it, and its session file names the run. It is
    /// the run's own watch's, though a take of another watch was opened
    /// while the plan waited (#3642).
    fn plan_take(&mut self, i: usize) {
        if let Some(id) = self.plan_watch(&self.bench) {
            self.watches_view
                .pick_behind(watches_view::Picked::watch(id));
        }
        self.take_setup();
        if let Some(bph) = self.plan_bph(i) {
            self.put_bph(bph);
        }
        self.bench.test.guided = None;
        self.bench.test.test_ready = None;
        let link = self.bench.test.plan_run.as_ref().map(|r| r.run.link(i));
        self.bench.take.plan_link = link;
    }

    /// The beat rate step `i` listens at (`None` in it: Auto): the one the
    /// step before it did, or one picked on that step's take since, not one
    /// the watch was given, on an older take's Calibre card say (#4243).
    /// `None` with no take before it.
    fn plan_bph(&self, i: usize) -> Option<Option<u32>> {
        let kept = self.plan_kept_bph(i)?;
        let ended = self.bench.test.plan_run.as_ref()?.listened_at;
        Some(ended.map_or(kept, |(set, then)| if then == kept { set } else { kept }))
    }

    /// The beat rate the session file of the run's last take before step `i`
    /// gives now; `None` with no such take.
    fn plan_kept_bph(&self, i: usize) -> Option<Option<u32>> {
        let r = self.bench.test.plan_run.as_ref()?;
        let takes = r.watch_dir.join(library::TAKES);
        (0..i).rev().find_map(|j| {
            let take = takes.join(r.run.steps[j].take.as_deref()?);
            let (m, _) = read_manifest(&take).ok()??;
            (m.plan_run == Some(r.run.link(j))).then_some(m.bph)
        })
    }

    /// Whether the next step waits for the take on the bench to be saved,
    /// as Save does: a change made to it since (its lift, its masks) would
    /// go without a word, and nobody may be there to ask (#3915). One that
    /// can't be saved to a take of this plan stops it, and stays on the
    /// bench. A test saved so is read again first
    /// ([`Self::read_test_again`]): the next half is set against that.
    /// Another take in the Watches folder is saved where it can be, and
    /// nothing is written to a recording that is no take there (Felix 91
    /// on #3966).
    fn keeps_last_take(&mut self, now: f64) -> bool {
        let r = self.bench.test.plan_run.as_ref();
        let kept = r.is_some_and(|r| r.keeping.is_some());
        if self.plan_saving() || kept && self.bench.results.bg.test_read.is_some() {
            return true;
        }
        let Some(of_plan) = self.last_take_of_plan() else {
            return false;
        };
        if self.marks_unsaved() {
            self.save_marks();
        }
        let change = self.metadata_unsaved().then(|| self.save_metadata());
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return false;
        };
        let tried = std::mem::replace(&mut r.keeping, change.clone());
        let failed = change.is_some() && change == tried;
        let lost = failed || self.marks_unsaved();
        let r = self.bench.test.plan_run.as_mut();
        if let Some(r) = r.filter(|_| lost && !of_plan) {
            // Let go of by the next step, so why is said again there; the
            // next save that works is another take's (#4133).
            r.not_kept = self.message.clone().filter(|(_, error)| *error);
            self.bench.keeping.save_said = None;
            if failed {
                r.keeping = None;
                return false;
            }
        }
        if of_plan && lost {
            self.stop_plan_unsaved(now, format!("{}\n{NOT_KEPT}", plan::words::PLAN_STOPPED));
            return true;
        }
        if change.is_some() {
            self.save_again();
        }
        change.is_some()
    }

    /// Whether the take on the bench is one this plan's steps made, in the
    /// plan's own watch; `None` for a recording that is no take in the
    /// Watches folder.
    fn last_take_of_plan(&self) -> Option<bool> {
        let dir = match self.bench.session.saved_to() {
            Some(saved) => saved.to_path_buf(),
            None => compare_take::folder_of(Path::new(&self.bench.keeping.opened_path))?,
        };
        let dir = library::resolved(&dir);
        if !dir.starts_with(library::resolved(&self.watches_root()?)) {
            return None;
        }
        let r = self.bench.test.plan_run.as_ref()?;
        let takes = library::resolved(&r.watch_dir.join(library::TAKES));
        let of_plan = (r.run.steps.iter().filter_map(|s| s.take.as_ref()))
            .any(|name| dir == takes.join(name));
        (of_plan || library::is_take_folder(&dir)).then_some(of_plan)
    }

    /// Step `i` begins at `now`: noted in the run, then run.
    fn begin_plan_step(&mut self, i: usize, now: f64) {
        // Another Watches folder was chosen while the plan waited: its
        // take would go into no watch of the run's (#3642).
        if self.plan_watch(&self.bench).is_none() {
            return self
                .stop_plan_because(now, format!("{}\n{WATCH_GONE}", plan::words::PLAN_STOPPED));
        }
        let steps = (self.bench.test.plan_run.as_ref()).map(|r| &r.run.plan.steps);
        if steps.is_some_and(|s| s[i].is_pause()) {
            return self.begin_plan_pause(i, now);
        }
        let at = utc_of(now);
        let positions = self.plan_cycle_positions(i);
        // A Cycle until hours after winding that have passed is over as it
        // begins: no turn, no take, on to the next step (#3482).
        let passed = |run: &Run| {
            let began = run.began_unix(i).unwrap_or(now);
            plan::next(run, began, &[]) == Next::End(i)
        };
        self.note_plan_step(i, now, |_, run| {
            run.begin(i, &at, &positions)?;
            if passed(run) {
                run.end(i, &at, None)?;
            }
            Ok(())
        });
        let run = self.bench.test.plan_run.as_ref().map(|r| &r.run);
        let Some(r) = run.filter(|r| r.steps[i].began.is_some() && r.stopped.is_none()) else {
            return;
        };
        let step = r.plan.steps[i].clone();
        let over = r.steps[i].ended.is_some();
        self.scan_library();
        applog::info(&format!(
            "test plan: step {} {}, {}",
            i + 1,
            if over { "is over already" } else { "begins" },
            plan::words::step_name(&step)
        ));
        if !over {
            self.run_plan_step(i, step, now);
        }
    }

    /// `change` to step `i` noted in the run's file at `now`; the plan stops
    /// where it can't be.
    pub(super) fn note_plan_step(
        &mut self,
        i: usize,
        now: f64,
        change: impl FnOnce(&Running, &mut Run) -> Result<(), String>,
    ) {
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        match store::update_run(&r.path, |run| change(r, run)) {
            Ok(run) => r.run = run,
            Err(e) => self.stop_plan_unnoted(i, now, &e),
        }
    }

    /// The positions step `i`, a Cycle, goes through: its own (core's
    /// [`plan::RunDownPositions::positions`]); none for the other steps.
    fn plan_cycle_positions(&self, i: usize) -> Vec<timegrapher_core::session::Position> {
        let Some(Step::Cycle { positions, .. }) =
            (self.bench.test.plan_run.as_ref()).and_then(|r| r.run.plan.steps.get(i))
        else {
            return Vec::new();
        };
        self.reserve_cycle_positions(positions)
    }

    /// The app's Settle and Each Position: what a step added to a plan
    /// copies, and the settings keep; the app's own while a step runs
    /// with its own (#3272).
    pub(super) fn plan_timings(&self) -> (f64, f64) {
        (self.bench.test.plan_run.as_ref())
            .and_then(|r| r.app_timings)
            .unwrap_or((
                self.bench.session.settle_len(),
                self.bench.test.guided_measure_s,
            ))
    }

    /// Step `step` about to run: the bench reads its Settle and Each
    /// Position, the app's kept to put back, with the card's 6 | 10. A plan
    /// never reads the app's while it runs (Hugh 199's spec).
    fn step_timings_on(&mut self, step: &Step) {
        let (app, ten) = (self.plan_timings(), self.own_ten());
        if let Some(r) = self.bench.test.plan_run.as_mut() {
            r.app_timings = Some(app);
            r.app_ten = Some(ten);
        }
        let (settle_s, each_s) = step.timings();
        self.set_positions_times(settle_s, each_s);
    }

    /// The card's 6 | 10 as the user has it, what the settings keep: a
    /// plan's step under way may have the card at 10 for its own stops.
    pub(super) fn own_ten(&self) -> bool {
        (self.bench.test.plan_run.as_ref())
            .and_then(|r| r.app_ten)
            .unwrap_or(self.bench.test.ten_positions)
    }

    /// The user's own press on 6 | 10, kept past a step under way.
    pub(super) fn set_own_ten(&mut self, ten: bool) {
        self.bench.test.ten_positions = ten;
        if let Some(own) = (self.bench.test.plan_run.as_mut()).and_then(|r| r.app_ten.as_mut()) {
            *own = ten;
        }
    }

    /// The step over: the app's own Settle and Each Position back, and the
    /// card's 6 | 10.
    pub(super) fn step_timings_off(&mut self) {
        self.bench.test.ten_positions = self.own_ten();
        if let Some(r) = self.bench.test.plan_run.as_mut() {
            r.app_ten = None;
        }
        let app = (self.bench.test.plan_run.as_mut()).and_then(|r| r.app_timings.take());
        if let Some((settle_s, each_s)) = app {
            self.set_positions_times(settle_s, each_s);
        }
    }

    /// Step `i`, a Dynamic Poise due with the verticals at `mean_deg`,
    /// under core's line: skipped, noted in the run (#3272).
    fn skip_plan_step(&mut self, i: usize, mean_deg: f64, now: f64) {
        let at = utc_of(now);
        self.note_plan_step(i, now, |_, run| run.skip(i, &at, mean_deg));
        self.scan_library();
    }

    /// Run step `i`, `step`, noted in the run as begun. A Cycle, of one
    /// position too, runs as the Power Reserve Test does, its stand turning
    /// the watch through its positions and read back in each (#3525). With
    /// no stand the step is in the one position the watch was put in by
    /// hand (#4789).
    fn run_plan_step(&mut self, i: usize, step: Step, now: f64) {
        self.step_timings_on(&step);
        match step {
            // A Pause runs nothing ([`Self::begin_plan_pause`]).
            Step::Pause { .. } => {}
            Step::PositionsTest { wind, .. } => {
                let half = match wind {
                    Wind::FullWind => None,
                    Wind::DayAfter => match self.plan_full_wind(i) {
                        Some(f) => Some(f),
                        None => return self.plan_lacks_full_wind(i, now),
                    },
                };
                self.plan_take(i);
                let (dir, half) = half.unzip();
                self.start_guided(half);
                if let Some(dir) = dir {
                    self.when_opened(|a| a.compare_with_results(dir, compare_take::Results::Plan));
                }
                self.plan_doing(Doing::Test { i });
            }
            Step::DynamicPoise { .. } => {
                self.plan_take(i);
                self.start_poise();
                self.plan_doing(Doing::Test { i });
            }
            Step::Cycle { positions, .. } => {
                self.plan_take(i);
                let held = (self.bench.test.plan_run.as_ref())
                    .and_then(|r| plan::pause::held_position(&r.run.plan, i));
                let by_hand = held.filter(|_| self.plan_by_hand());
                if let Some(p) = by_hand.and_then(Position::of_core) {
                    self.bench.take.position = p;
                }
                // Read each frame, so gone before its input opens (#3851).
                self.bench.test.reserve_fault = None;
                self.bench.test.reserve = None;
                self.bench.test.reserve_plan_positions = Some(positions);
                self.plan_doing(Doing::RunDown { i });
                self.start_reserve_asked(true);
            }
        }
    }

    fn plan_doing(&mut self, d: Doing) {
        if let Some(r) = self.bench.test.plan_run.as_mut() {
            r.doing = Some(d);
        }
    }

    /// The full-wind test a 24 Hours After step `i` is set against: the
    /// run's own last Full Wind Positions Test before it on its wind
    /// ([`plan::full_wind_step`]'s rule), its results kept. Never a test from before
    /// the wind (Norm 175 Q5, Norm 190 on #3095), nor another run's take of
    /// the same name ([`plan::Run::made`], #3946). With its take's folder.
    fn plan_full_wind(&self, i: usize) -> Option<(PathBuf, guided::FullWind)> {
        let r = self.bench.test.plan_run.as_ref()?;
        let takes = r.watch_dir.join(library::TAKES);
        r.run
            .full_wind_steps(i)
            .filter_map(|j| Some((j, takes.join(r.run.steps[j].take.as_deref()?))))
            .filter(|(j, take)| r.run.made(*j, take).unwrap_or(false))
            .find_map(|(_, take)| {
                let full = results_again::kept(&take).ok()?;
                Some((take, full))
            })
            .filter(|(_, f)| r.run.pairs_with(f.began_unix))
    }

    /// A 24 Hours After step `i` with no full-wind test of this run to set
    /// it against: the plan stops, saying so (Hugh 160 on #3095).
    fn plan_lacks_full_wind(&mut self, i: usize, now: f64) {
        self.stop_plan_because(now, plan::words::no_pair_stopped(i));
    }

    /// The folder name, under the watch's `takes/`, of the take the step
    /// under way keeps: where it is saved, while it is there (#3960).
    fn plan_take_name(&self) -> Option<String> {
        let dir = (self.bench.session.saved_to()).filter(|d| d.is_dir())?;
        Some(dir.file_name()?.to_string_lossy().into_owned())
    }

    /// Whether the step just ended has its take whole in its folder: the
    /// save that ended it can fail (#3960). One that heard nothing has no
    /// take to save.
    fn step_take_kept(&self) -> bool {
        let heard = (self.bench.session.recorder.as_ref()).is_some_and(|r| r.duration_s() > 0.0);
        !heard || self.plan_take_name().is_some() && !self.take_lags() && self.unsaved_s() <= 0.0
    }

    /// The E-STOP holds this bench's stand at `now`: the plan's held
    /// stretch opens, kept in its run (Norm 245 on #3285).
    pub(super) fn plan_hold(&mut self, now: f64) {
        let at = utc_of(now);
        self.note_plan_held(|run| run.hold(&at));
    }

    /// Set Up changed the held stand's set-up (Norm 258 on #3348): a step
    /// that runs for a time measures it all again, its held stretch from
    /// where it began. That second in the take's sound, `now` heard.
    pub(super) fn plan_hold_whole(&mut self, now: f64) -> Option<f64> {
        let i = self.plan_step()?;
        let clock = plan_clock();
        let mut began = None;
        if self.bench.test.plan_run.as_ref()?.run.holding() {
            self.note_plan_held(|run| began = run.hold_whole(i));
        }
        began.map(|b| (now - (clock - b)).max(0.0))
    }

    /// All Clear at `now`: the plan's held stretch ends after `settle_s`.
    pub(super) fn plan_unhold(&mut self, now: f64, settle_s: f64) {
        let to = utc_of(now + settle_s);
        self.note_plan_held(|run| run.unhold(&to));
    }

    fn note_plan_held(&mut self, change: impl FnOnce(&mut Run)) {
        // A run that has stopped is held no more: its file may not know of
        // the stop yet, and read here it would run on (#3867).
        let Some(r) = (self.bench.test.plan_run.as_mut()).filter(|r| r.run.stopped.is_none())
        else {
            return;
        };
        match store::update_run(&r.path, |run| {
            change(run);
            Ok(())
        }) {
            Ok(run) => r.run = run,
            Err(e) => self.error(format!("Couldn't note the E-STOP in the plan\n{e}")),
        }
    }

    /// Step `i` ended at `now`: noted in the run, its take kept, or the
    /// plan stopped where its take couldn't be saved, so nothing begins
    /// over it.
    fn end_plan_step(&mut self, i: usize, now: f64) {
        self.end_plan_step_as(i, now, None);
    }

    /// [`Self::end_plan_step`], ended because the watch stopped where
    /// `last_beat` (unix seconds) gives its last beat.
    fn end_plan_step_as(&mut self, i: usize, now: f64, last_beat: Option<f64>) {
        if !self.step_take_kept() {
            let why = plan::words::take_not_saved_stopped(i);
            return self.stop_plan_unsaved(now, why);
        }
        self.keep_step_reads(i, now);
        let take = self.plan_take_name();
        let set = self.bench.take.bph;
        self.step_timings_off();
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        r.doing = None;
        let at = utc_of(now);
        let noted = store::update_run(&r.path, |run| match last_beat {
            Some(b) => run.end_stopped(i, &at, &utc_of(b), take.as_deref()),
            None => run.end(i, &at, take.as_deref()),
        });
        match noted {
            Ok(run) => {
                r.run = run;
                let kept = self.plan_kept_bph(i + 1);
                if let Some(r) = self.bench.test.plan_run.as_mut() {
                    r.listened_at = kept.map(|kept| (set, kept));
                }
                // The Takes list's copy of the run keeps up (Vernon 273).
                self.scan_library();
            }
            Err(e) => self.stop_plan_unnoted(i, now, &e),
        }
    }

    /// Stop Plan: the step under way ends where it is, its take kept, and
    /// nothing more starts.
    pub(super) fn stop_plan(&mut self) {
        self.stop_plan_at(plan_clock());
    }

    /// [`Self::stop_plan`] at `now`: what was under way stops now, and the
    /// run notes the stop once the step's take is kept
    /// ([`Self::finish_stop`]), naming that take.
    pub(super) fn stop_plan_at(&mut self, now: f64) {
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        r.stop_ask = false;
        if r.stopping.is_some() || r.run.stopped.is_some() {
            return;
        }
        r.stopping = Some(now);
        let by_hand = r.stop_why.is_none();
        let doing = r.doing.take();
        // A Run Down step's choice that no run took (its input never
        // opened) goes with the plan, so a run started by hand later turns
        // as the pane's menu says (Felix 48 on #3114).
        self.bench.test.reserve_plan_positions = None;
        if self.plan_take_under_way_in(doing.as_ref()) {
            match doing {
                Some(Doing::Test { .. }) => self.stop_test(),
                _ if self.reserve_running() && !by_hand => self.plan_ends_reserve(),
                _ => self.stop_listening(),
            }
        } else if doing.is_some() {
            // Its input still opening would start the step's test with no
            // plan behind it (#3851).
            self.drop_opening();
        }
        // A stand still turning stops where it is, torque off, as `doing`
        // goes.
        applog::info("test plan stopped");
        self.finish_stop();
    }

    /// Stop Plan noted in the run once the take under way is kept.
    pub(super) fn finish_stop(&mut self) {
        let moving =
            (self.bench.test.plan_run.as_ref()).is_some_and(|r| self.moving_holds(&r.path));
        if self.running() || self.plan_saving() || moving {
            return;
        }
        let Some(now) = (self.bench.test.plan_run.as_mut()).and_then(|r| r.stopping.take()) else {
            return;
        };
        self.step_timings_off();
        let take = self.stopped_steps_take();
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        let at = utc_of(now);
        let why = r.stop_why.take();
        r.stopped_why.clone_from(&why);
        match store::update_run(&r.path, |run| run.stop(&at, take.as_deref())) {
            Ok(run) => r.run = run,
            Err(e) => {
                // Stopped here all the same, so no step starts and Quit
                // closes (#3664); its file is written once it can be, or
                // the next launch ends the run in it, but for one stopped in
                // a pause, which that launch brings back paused.
                let _ = r.run.stop(&at, take.as_deref());
                r.stop_unwritten = Some(Instant::now());
                let unnoted = format!("Couldn't note that the plan stopped: {e}");
                return match why {
                    Some(why) => self.say_plan_stopped(format!("{why}\n{unnoted}")),
                    None => self.error(unnoted),
                };
            }
        }
        // The Takes list's copy of the run keeps up (Vernon 273).
        self.scan_library();
        if let Some(why) = why {
            self.say_plan_stopped(why);
        }
    }

    /// Why the plan stopped, in the status bar: its take's save, or its
    /// test read again, is said under it (#4158). A save that failed goes
    /// once one works.
    fn say_plan_stopped(&mut self, why: String) {
        if (self.bench.test.plan_run.as_ref()).is_some_and(|r| r.stop_unsaved) {
            self.error(why);
        } else {
            self.stand_error(why);
        }
    }

    /// The take of the step under way as its plan stops. Only one the step
    /// made is its: a step stopped before its take began (its stand
    /// turning, or no pair) keeps none, not the step before's.
    fn stopped_steps_take(&self) -> Option<String> {
        let run = &self.bench.test.plan_run.as_ref()?.run;
        let i = run.under_way()?;
        let link = self.bench.take.plan_link.as_ref();
        self.plan_take_name().filter(|_| link == Some(&run.link(i)))
    }

    /// The stop a run's file couldn't take, written now if it can be:
    /// where it stopped, naming the step's take, saved since or not
    /// (#3867). Nothing where the file says the run stopped already.
    pub(super) fn write_stop_again(&mut self) {
        // Never into a folder being left (Felix 89), as in the tick.
        if (self.bench.test.plan_run.as_ref()).is_some_and(|r| self.moving_holds(&r.path)) {
            return;
        }
        let take = self.stopped_steps_take();
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        let Some(at) = (r.run.stopped.clone()).filter(|_| r.stop_unwritten.is_some()) else {
            return;
        };
        let known = (r.run.under_way()).and_then(|i| r.run.steps[i].take.clone());
        let take = take.or(known);
        let written = store::update_run(&r.path, |run| match run.stopped {
            Some(_) => Ok(()),
            None => run.stop(&at, take.as_deref()),
        });
        match written {
            Ok(run) => {
                r.run = run;
                r.stop_unwritten = None;
                self.scan_library();
            }
            Err(e) => {
                r.stop_unwritten = Some(Instant::now());
                applog::info(&format!("the plan's stop still can't be noted: {e}"));
            }
        }
    }

    /// How long until the stop is tried again, for the window to draw then
    /// on its own.
    pub(super) fn stop_retry_in(&self) -> Option<Duration> {
        let at = self.bench.test.plan_run.as_ref()?.stop_unwritten?;
        Some(STREAM_RETRY.saturating_sub(at.elapsed()))
    }

    /// The plan stops on its own at `now`, `why` said once the stop is
    /// noted ([`Self::finish_stop`]).
    fn stop_plan_because(&mut self, now: f64, why: String) {
        if let Some(r) = self.bench.test.plan_run.as_mut() {
            r.stop_why.get_or_insert(why);
        }
        self.stop_plan_at(now);
    }

    /// [`Self::stop_plan_because`] a take, or a change to it, couldn't be
    /// saved.
    fn stop_plan_unsaved(&mut self, now: f64, why: String) {
        if let Some(r) = (self.bench.test.plan_run.as_mut()).filter(|r| r.stop_why.is_none()) {
            r.stop_unsaved = true;
        }
        self.stop_plan_because(now, why);
    }

    /// The plan stops as its file couldn't be told of step `i`, `e` why.
    fn stop_plan_unnoted(&mut self, i: usize, now: f64, e: &str) {
        // Why alone: the pane has no room for the file's whole path.
        let file = (self.bench.test.plan_run.as_ref()).map(|r| format!("{}: ", r.path.display()));
        let e = file.and_then(|f| e.strip_prefix(&f)).unwrap_or(e);
        let why = format!("Couldn't note the plan's step {}: {e}", i + 1);
        self.stop_plan_because(now, format!("{}\n{why}", plan::words::PLAN_STOPPED));
    }

    /// Whether a step's take is being made now: a guided test under way,
    /// or a hold listening, its stand done. Stop Plan stops it, and its
    /// question says so; otherwise the plan only waits (for a step's due
    /// time, or the stand turning), and nothing is being recorded.
    pub(super) fn plan_take_under_way(&self) -> bool {
        let doing = self
            .bench
            .test
            .plan_run
            .as_ref()
            .and_then(|r| r.doing.as_ref());
        self.plan_take_under_way_in(doing)
    }

    fn plan_take_under_way_in(&self, doing: Option<&Doing>) -> bool {
        match doing {
            Some(Doing::Test { .. }) => self.guided_running(),
            Some(Doing::RunDown { .. }) => self.reserve_running(),
            _ => false,
        }
    }

    /// Stop Plan…'s body and its default button, by whether a take is
    /// being made now (Hugh 160 on #3095): none is before any sound came.
    pub(super) fn stop_plan_words(&self) -> (&'static str, &'static str) {
        if self.plan_take_under_way() && !self.nothing_heard() {
            (STOP_PLAN_BODY, "Keep Measuring")
        } else {
            (STOP_PLAN_WAITING_BODY, "Keep Waiting")
        }
    }

    /// The question Stop Plan… on the Listen card asks once: Keep
    /// Measuring, the default, or Stop Plan, keeping every step's take.
    pub(super) fn stop_plan_dialog(&mut self, ctx: &egui::Context) {
        if !self
            .bench
            .test
            .plan_run
            .as_ref()
            .is_some_and(|r| r.stop_ask)
        {
            return;
        }
        let (body, keep) = self.stop_plan_words();
        let mut choice = None;
        theme::sheet(egui::Id::new("stop plan")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(RichText::new(STOP_PLAN_TITLE).font(theme::semibold(15.0)));
            ui.add_space(4.0);
            ui.label(body);
            ui.add_space(8.0);
            choice = theme::dialog_buttons(
                ui,
                &[
                    DialogButton::new(Role::Default, keep, ""),
                    DialogButton::new(Role::Destructive, plan::words::STOP_PLAN, ""),
                ],
            );
        });
        match choice {
            Some(0) => {
                if let Some(r) = self.bench.test.plan_run.as_mut() {
                    r.stop_ask = false;
                }
            }
            Some(_) => self.stop_plan(),
            None => {}
        }
    }

    /// The window's close asked for while a plan or a guided test runs on
    /// any station: the app closing ends it, so Stop Plan…'s or Stop
    /// Test…'s question comes first, on that station (#3664, #4457).
    /// A plan paused is asked nothing: it comes back paused.
    /// Stopped, and its take kept, the close goes on, to the next station's
    /// question if one runs there too; kept, it is called off. A test that
    /// Quit asks about for its sound isn't asked about twice. Returns
    /// whether the close waits.
    pub(super) fn quit_asks_about_tests(&mut self, ctx: &egui::Context) -> bool {
        let now = plan_clock();
        let find = |is: &dyn Fn(&Running) -> bool| {
            let run = |i: usize| self.bench_at(i).test.plan_run.as_ref();
            (0..self.bench_count()).find(|&i| run(i).is_some_and(is))
        };
        let stopping = find(&|r| r.stopping.is_some()).is_some();
        // One paused comes back paused (#4789).
        let ends = |r: &Running| r.runs_at(now) && r.run.paused().is_none();
        let plan = find(&ends);
        if ctx.input(|i| i.viewport().close_requested()) {
            let tests = |a: &mut Self| a.test_listening() && !a.quit_loses();
            let test = match stopping || plan.is_some() || self.may_close {
                true => None,
                false => (0..self.bench_count()).find(|&i| self.with_bench(i, tests) == Some(true)),
            };
            if !stopping && plan.is_none() && test.is_none() {
                return false;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.quit_stops_test = true;
            if let Some(i) = plan.or(test) {
                self.show_bench(i);
                self.watches_view.view = View::Bench;
                match self.bench.test.plan_run.as_mut().filter(|_| plan.is_some()) {
                    Some(r) => r.stop_ask = true,
                    None => self.bench.test.stop_test_ask = true,
                }
            }
        } else if self.quit_stops_test && !stopping {
            let plan = self.bench.test.plan_run.as_ref();
            let runs = plan.is_some_and(ends);
            let asks = runs && plan.is_some_and(|r| r.stop_ask) || self.bench.test.stop_test_ask;
            if !asks {
                self.quit_stops_test = false;
                // Once what the stop saves is written.
                self.bench.keeping.close_after_save = !runs && !self.test_listening();
            }
        }
        self.quit_stops_test
    }

    /// The status bar's words while a plan runs: core's, naming the step,
    /// then what it waits for, or what to do while it is paused.
    pub(super) fn plan_status(&self) -> Option<String> {
        let i = self.plan_step()?;
        let r = self.bench.test.plan_run.as_ref()?;
        let status = plan::words::status_bar(&r.run, self.plan_watch_name(r), i);
        let paused = self.plan_paused().map(|s| s.line());
        let waits = self.plan_waits().map(|(waits, _)| waits);
        let parts = [Some(status), waits, paused];
        Some(parts.into_iter().flatten().collect::<Vec<_>>().join(" · "))
    }

    /// That the stand the plan's next step turns the watch with isn't
    /// connected, while the plan waits to start it (#3863). Every step a
    /// plan can start with turns the station's stand.
    pub(super) fn plan_stand_gone(&self) -> Option<String> {
        let id = self.station().stand.as_ref()?;
        if !self.plan_awaits_step() || !self.stands_known() || self.found_stand(id).is_some() {
            return None;
        }
        let stand = self.stand_called(self.bench.station);
        Some(plan::words::not_connected(&stand, self.plan_next_step()?))
    }

    /// What the Cycle step under way waits for, in core's words ("Step 2
    /// waits: the verticals average 196°, Poise starts at 190°"), and
    /// whether it waits for Continue; between steps, that the next one's
    /// stand or microphone isn't connected.
    pub(super) fn plan_waits(&self) -> Option<(String, bool)> {
        if let Some(gone) = self.plan_needs_gone() {
            return Some((gone, false));
        }
        let r = self.bench.test.plan_run.as_ref()?;
        let i = r.run.under_way()?;
        let live = r.live_reads.as_ref().map(|l| l.reads.as_slice());
        let reads: Vec<_> = r.reads.iter().chain(live.unwrap_or(&[])).copied().collect();
        let names = self.position_names;
        let words = plan::words::waiting(&r.run, i, &reads, plan_clock(), names)?;
        let waits = r.run.plan.steps[i].until() == Some(plan::Until::Continue);
        Some((words, waits && r.continued != Some(i)))
    }

    /// Continue: the Cycle step until Continue under way ends, and the
    /// plan goes on.
    pub(super) fn plan_continue(&mut self) {
        let Some(r) = self.bench.test.plan_run.as_mut() else {
            return;
        };
        let i = r.run.under_way();
        let waits = i.and_then(|i| r.run.plan.steps[i].until()) == Some(plan::Until::Continue);
        if waits {
            r.continued = i;
        }
    }

    /// Step `i`'s length where the app knows it before it ends: a guided
    /// test's, its positions times its Settle and Each Position. Core
    /// gives a hold's ([`plan::RowState::Now`]).
    pub(super) fn plan_test_length_s(&self, i: usize) -> Option<f64> {
        let doing = self.bench.test.plan_run.as_ref()?.doing.as_ref()?;
        let t = self.bench.test.guided.as_ref()?;
        matches!(doing, Doing::Test { i: d } if *d == i)
            .then(|| t.order().len() as f64 * (t.settle_s + t.measure_s))
    }
}

/// Stop Plan…'s question.
const STOP_PLAN_TITLE: &str = "Stop the Test Plan?";
const STOP_PLAN_BODY: &str =
    "The step under way ends now and its take is kept, with every take before it. No more \
     steps start.";
/// Its body while no take is being made: the plan waits for a step's
/// time, or for the stand to turn the watch.
const STOP_PLAN_WAITING_BODY: &str =
    "No take is being made now. No more steps start, and every take made so far is kept.";

#[cfg(test)]
#[path = "plan_run_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
#[path = "plan_cut_short_tests.rs"]
mod cut_short_tests;
