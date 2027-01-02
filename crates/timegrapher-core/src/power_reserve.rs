//! The Power Reserve Test: the watch wound fully and left in one position
//! until it stops. This finds where it stopped and how long it ran, and
//! keeps the run's results in `power-reserve.json` beside the take's
//! standard files (its presence makes the take a Power Reserve take).
//!
//! A beat counts as heard when it matches the beat's sound well (quality
//! over 0.4, as the timing grid takes beats) and sits in a run of at
//! least [`RUN_BEATS`] such beats, each within one and a half beats of
//! the last, or each two beats after it ([`SIDE_STEP_OFF`]: one side heard
//! alone), so a lone click in a quiet room is not taken for the watch.
//! The run ends at the last beat heard before [`STOP_AFTER_S`] with none;
//! beats that come back sooner join the run, and each such silence of
//! [`PAUSE_S`] or more is listed as a stop on the way, but for one the
//! watch ran on through ([`ran_on`]). While a test listens, runs that go on
//! for [`STOP_AFTER_S`] with none in time end it too. Run time is the
//! true time from the first beat heard to the last, through the take's
//! clock correction.

use crate::beats::Beat;
use crate::measure::{RATE_WINDOW_S, RATE_WINDOW_STEP_S};
use crate::steadiness::SeriesKind;
use crate::temperature::log::Log;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use warmth::with_temperature;

pub mod cycle;
mod in_time;
mod ran_on;
pub mod rounds;
mod times;
pub mod warmth;
pub use times::Times;

/// The results file's name, in the take's folder.
pub const FILE: &str = "power-reserve.json";
/// Its schema, for readers.
pub const SCHEMA: &str = "power-reserve/1";
/// Seconds without a beat heard that end the run.
pub const STOP_AFTER_S: f64 = 600.0;
/// The longest a test runs, seconds, for a watch that never seems to stop.
pub const LIMIT_S: f64 = 80.0 * 3600.0;
/// Seconds without a beat heard, inside the run, listed as a stop, unless
/// the watch ran on through them ([`ran_on`]).
pub const PAUSE_S: f64 = 30.0;
/// Good beats in a row for them to count as the watch.
pub const RUN_BEATS: usize = 8;
/// The most beats from one good beat to the next inside a run: the gap
/// [`Hearing`] joins beats with, and the age of the last beat a cycled
/// run's turn may start after ([`cycle`]).
pub const RUN_GAP_BEATS: f64 = 1.5;
/// The most a good beat may be off two beats after the last, in beats, in
/// a run of one side heard alone (Norm 269 on #4134). A watch's side comes
/// back to the same place each time. Speech and knocks do not: a wide gap
/// joined them into runs, and a stopped watch's test went on (#4081).
const SIDE_STEP_OFF: f64 = 0.02;
/// Seconds of the newest beats a [`Hearing`] reads again each time: more
/// than the [`crate::live::LiveConfig::window_s`] of sound the analyzer
/// times its beats again in.
const RETIMED_S: f64 = 30.0;
/// The beat rate a test reads its beats at before one is heard, bph.
pub const UNHEARD_BPH: u32 = 18_000;
/// The least run, seconds of true time from the first beat heard to the
/// last, for a take that isn't a Power Reserve Test to have its run read
/// as one ([`from_long_take`]).
pub const LONG_TAKE_S: f64 = 6.0 * 3600.0;
/// Seconds of sound between readings of a run's hours while it is still
/// being heard: a running test's hours so far, and a long take's run so
/// far while listening.
pub const READ_AGAIN_S: f64 = 60.0;

/// The Power Reserve Test's name, as its pane is headed on every surface.
pub const TEST_TITLE: &str = "Power Reserve";
/// The hours table's first column: its name and what it holds.
pub const HOURS_COLUMN: (&str, &str) = ("Hours", "Hours since the first beat heard");
/// The hours table's last column: its name, unit and what it holds.
pub const READ_COLUMN: (&str, &str, &str) = (
    "Read",
    "%",
    "How much of the row's time its whole 10 s readings cover",
);

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// No beat was heard for [`STOP_AFTER_S`] after the last.
    Stopped,
    /// No beat was heard for [`STOP_AFTER_S`] after the last, less the time
    /// louder sound may have hidden the watch ([`Heard::covered`]): it may
    /// have run on under it, so the run is at least as long as heard (#4750).
    StoppedUnderNoise,
    /// A person stopped the test.
    ByHand,
    /// The test plan it was a step of ended it before the watch stopped:
    /// its Until was met, or the plan stopped on its own (#3318). Stop
    /// Plan is [`Ending::ByHand`].
    PlanEnded,
    /// The stand couldn't turn the watch back after Set Up, so the test
    /// ended: the run is at least as long as heard, never a stop of the
    /// watch (#3738).
    TurnBackFailed,
    /// The test reached [`LIMIT_S`].
    Limit,
    /// The take ended before the watch stopped: one that wasn't a Power
    /// Reserve Test ([`from_long_take`]), or a recording a test was made
    /// from.
    TakeEnded,
    /// A take that isn't a Power Reserve Test, read while still being
    /// heard, with no stop found yet ([`STOP_AFTER_S`] of silence not yet
    /// passed; [`Results::still_listening`]): the run so far.
    Listening,
    /// The recording failed (a full disk, say), or the app stopped before
    /// it was saved (#3871): the run is at least as long as heard, never a
    /// stop of the watch.
    RecordingFailed,
    /// The input failed (a microphone unplugged, or no sound arriving):
    /// the run is at least as long as heard, never a stop of the watch
    /// (#1882).
    InputFailed,
    /// The live check found a stop that the test's saved sound doesn't
    /// show ([`confirmed`], #2502): the run is at least as long as heard,
    /// never a stop of the watch.
    StopNotConfirmed,
}

impl Ending {
    /// How a run whose watch was heard up to its end ended, as a sentence
    /// without its full stop, the same on every surface: "No beat heard for
    /// 10 min", "Stopped by hand while the watch still ran", "Reached the
    /// 80 h limit while the watch still ran". A stopped watch and a pickup
    /// that slipped sound the same, so a run no beat ended says only what
    /// was heard (#1895); where the last beat's time is known,
    /// [`Ending::text_since`] gives it.
    pub fn text(self) -> String {
        let ended = self.ended();
        match self {
            Ending::Stopped | Ending::StoppedUnderNoise | Ending::Listening => ended,
            _ => format!("{ended} while the watch still ran"),
        }
    }

    /// [`Ending::text`] of a run with no beat heard for the last `silent_s`
    /// seconds listened to ([`Results::silent_s`]): from [`PAUSE_S`] on, the
    /// same silence as a stop on the way, it says how long and not that the
    /// watch still ran (Norm 268 on #4513). Not known, it says neither.
    pub fn text_after(self, silent_s: Option<f64>) -> String {
        match (self, silent_s) {
            (Ending::Stopped | Ending::StoppedUnderNoise | Ending::Listening, _) => self.text(),
            (_, None) => self.ended(),
            (_, Some(s)) if s >= PAUSE_S => {
                let (ended, silent) = (self.ended(), run_text(s));
                format!("{ended}, with no beat heard for the last {silent}")
            }
            _ => self.text(),
        }
    }

    /// Whether the watch was found stopped, noise over it before or not.
    pub fn found_stopped(self) -> bool {
        matches!(self, Ending::Stopped | Ending::StoppedUnderNoise)
    }

    /// What ended the run, saying nothing of whether the watch still ran.
    fn ended(self) -> String {
        match self {
            Ending::Stopped => format!("No beat heard for {} min", STOP_AFTER_S / 60.0),
            Ending::StoppedUnderNoise => under_noise(None, None),
            Ending::ByHand => "Stopped by hand".to_string(),
            Ending::PlanEnded => "Ended by its test plan".to_string(),
            Ending::TurnBackFailed => {
                "The stand couldn't turn the watch back, so the test ended".to_string()
            }
            Ending::Limit => format!("Reached the {} limit", limit_text()),
            Ending::TakeEnded => "The take ended".to_string(),
            Ending::Listening => "Still listening, no stop found yet".to_string(),
            Ending::RecordingFailed => "The recording was cut off".to_string(),
            Ending::InputFailed => "The sound input failed".to_string(),
            Ending::StopNotConfirmed => "Ended early".to_string(),
        }
    }

    /// [`Ending::text`], with a run no beat ended naming when its last
    /// beat was heard, `last_beat` as [`last_beat_words`] gives it: "No
    /// beat heard since 17 Nov 22:42".
    pub fn text_since(self, last_beat: Option<&str>) -> String {
        match (self, last_beat) {
            (Ending::Stopped, Some(t)) => format!("No beat heard since {t}"),
            _ => self.text(),
        }
    }

    /// How the run ended in a word or two, as a plot's title gives it
    /// after the run time ([`title`]), capitalised as each part of a
    /// status line is (#2003): "No beat heard".
    pub fn short(self) -> String {
        match self {
            Ending::Stopped => "No beat heard".to_string(),
            Ending::StoppedUnderNoise => "No beat heard, with noise".to_string(),
            Ending::ByHand => "Stopped by hand".to_string(),
            Ending::PlanEnded => "Ended by its test plan".to_string(),
            Ending::TurnBackFailed => "Stand couldn't turn back".to_string(),
            Ending::Limit => format!("Reached the {} limit", limit_text()),
            Ending::TakeEnded => "Take ended".to_string(),
            Ending::Listening => "Still listening".to_string(),
            Ending::RecordingFailed => "Recording cut off".to_string(),
            Ending::InputFailed => "Input failed".to_string(),
            Ending::StopNotConfirmed => "Ended early".to_string(),
        }
    }
}

/// How a run ended with noise over the watch after it was last in time, its
/// last beat heard at `last_beat` where known, and the noise `noise_s` long:
/// "No beat heard since 17 Nov 22:42, but noise may have hidden the watch for
/// 13 min 00 s".
fn under_noise(last_beat: Option<&str>, noise_s: Option<f64>) -> String {
    let since = last_beat.map_or_else(String::new, |t| format!(" since {t}"));
    let hidden = noise_s.map_or_else(String::new, |s| format!(" for {}", run_text(s)));
    format!("No beat heard{since}, but noise may have hidden the watch{hidden}")
}

/// Where a run's results came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A Power Reserve Test, kept in its take's [`FILE`].
    #[default]
    Test,
    /// Read from a long take that wasn't one ([`from_long_take`]); never
    /// kept in a file.
    LongTake,
}

impl Source {
    /// Whether the results are a Power Reserve Test's.
    pub fn is_test(&self) -> bool {
        *self == Source::Test
    }

    /// What the results are read from, as words say it, the same on
    /// every surface: none for a test, whose pane and file say so.
    pub fn text(self) -> Option<&'static str> {
        match self {
            Source::Test => None,
            Source::LongTake => Some("Read from a long take, not a Power Reserve Test"),
        }
    }

    /// [`Source::text`] in short, for a chip under a title (#1528).
    pub fn chip(self) -> Option<&'static str> {
        match self {
            Source::Test => None,
            Source::LongTake => Some("From a long take, not a Power Reserve Test"),
        }
    }
}

/// An ended run in one line, as the Power Reserve pane's title gives it
/// (#1528): "Ran 9 h 46 min · No beat heard", then how many times the beats
/// stopped and came back on the way, when they did ("· Restarted 2
/// times"). The run sentence ([`sentence`]) says it in full.
pub fn title(run_s: f64, ending: Ending, source: Source, restarts: usize) -> String {
    let mut line = format!(
        "Ran {} \u{b7} {}",
        run_words(run_s, ending, source),
        ending.short()
    );
    if restarts > 0 {
        line += &format!(" \u{b7} {}", restarted_text(restarts));
    }
    line
}

/// A run's title `line`, saying that its time counts from the plan's full
/// wind where it does (`wind_s` over 0), as the hours under it count from
/// the step's own start (#3871): "1 h 29 min from the wind · Running".
pub fn from_wind(line: String, wind_s: f64) -> String {
    match wind_s > 0.0 {
        true => line.replacen(" \u{b7} ", " from the wind \u{b7} ", 1),
        false => line,
    }
}

/// How many times the beats stopped and came back on the way, in a few
/// words: "Restarted 2 times".
pub fn restarted_text(restarts: usize) -> String {
    let times = if restarts == 1 {
        "once".to_string()
    } else {
        format!("{restarts} times")
    };
    format!("Restarted {times}")
}

/// The longest run, as words say it: "80 h".
pub fn limit_text() -> String {
    format!("{} h", LIMIT_S / 3600.0)
}

/// A silence inside the run, after which the beats came back.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pause {
    /// The last beat before it, audio seconds.
    pub from_s: f64,
    /// The first beat after it, audio seconds.
    pub to_s: f64,
}

/// One visit of a cycled run ([`cycle`]): the stand held the watch in
/// `position` from `from_s` (its arrival) to `to_s` (the next turn's
/// start; `None` for the last), measured from `measure_from_s`, after its
/// Settle, except where the E-STOP held it (`held`). Audio seconds of the
/// take.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Visit {
    pub position: String,
    pub from_s: f64,
    pub measure_from_s: f64,
    pub to_s: Option<f64>,
    /// Each stretch the E-STOP held the visit, to the end of the settle
    /// after All Clear (#3285): measured as nothing, in no position, and
    /// owed back to the visit (Norm 245).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<(f64, f64)>,
    /// Why the visit is left out: nothing of it is measured, and it names
    /// no position (#3415). None for a visit the stand held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<LeftOut>,
}

impl Visit {
    /// Whether the visit is read: not left out (#3415). The one rule for
    /// every reader of visits.
    pub fn counts(&self) -> bool {
        self.left_out.is_none()
    }
}

/// Why a cycled run leaves a visit out: both servos must read in place as
/// its Settle ends and again as it ends (Norm 262 on #3415).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftOut {
    /// The stand was found off the position: at either read, or as the
    /// turn to it ended.
    Moved,
    /// The stand couldn't be read, so it may have moved.
    NotRead,
}

/// Where the beats heard so far put the run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Heard {
    /// The first and last beats heard, audio seconds; `None` before any.
    pub first_s: Option<f64>,
    pub last_s: Option<f64>,
    /// Whether the last run is one side's alone, two beats apart (#4134).
    pub one_side: bool,
    /// Silences of [`PAUSE_S`] or more inside the run, less those the watch
    /// ran on through ([`ran_on`]) and the time it may have been hidden in
    /// ([`Heard::covered`]).
    pub pauses: Vec<Pause>,
    /// Each stretch not listened to, start and end, audio seconds, oldest
    /// first, so no silence (Norm 262 on #3729): the clock with no sound in
    /// it ([`crate::live::LiveAnalyzer::lost`]; none in a saved take, whose
    /// audio leaves them out), and in a take read as a run, what was masked
    /// by hand (#4379).
    pub lost: Vec<(f64, f64)>,
    /// Each stretch while a test listens so much louder than while the watch
    /// was last in time before it that it may hide the watch: a silence that
    /// counts neither towards a stop (Norm 268 on #4750) nor as one on the
    /// way (#4777). None in saved sound, but as listening told them
    /// ([`Hearing::as_listened`]).
    pub covered: Vec<(f64, f64)>,
    /// The last beat that isn't the noise's own, while a test listens: the
    /// last in time, or the last after it of a run outside
    /// [`Heard::covered`] and the 5 s after each stretch. A test stopped
    /// under noise ends there ([`Heard::end`], Norm 268 on #4776).
    pub clear_s: Option<f64>,
    /// The silences noise covers, which would be among the `pauses`
    /// without it, and the time from the end of a run stopped under noise
    /// to the noise's last beat: no visit of a stand's these fall in was
    /// heard throughout ([`Heard::broken`]).
    pub hidden: Vec<Pause>,
}

impl Heard {
    /// Whether the watch has stopped by `now_s` (audio seconds): no beat
    /// heard for [`STOP_AFTER_S`] since the last. Never before a first.
    pub fn stopped(&self, now_s: f64) -> bool {
        self.stopped_after(now_s, STOP_AFTER_S, None)
    }

    /// [`Heard::stopped`] with the silence `after_s` (seconds) given: the
    /// one rule, which a listening take's Stop With No Beat passes its
    /// own length to (#1934). No beat heard for `after_s` of sound
    /// listened to since the last; never before a first. Listening that
    /// last started again at `listened_from_s` (audio seconds: a Resume,
    /// or the input back after the computer slept), later than the last
    /// beat, counts its silence from there: the audio clock moves on by a
    /// pause, which wasn't listened to (Norm 145 on #2942). A Power
    /// Reserve Test passes none: its lost sound is left out by itself.
    pub fn stopped_after(&self, now_s: f64, after_s: f64, listened_from_s: Option<f64>) -> bool {
        self.last_s.is_some_and(|l| {
            let from = listened_from_s.map_or(l, |r| r.max(l));
            self.counted_s(from, now_s) >= after_s
        })
    }

    /// The seconds from `from_s` to `to_s` that count towards a stop: those
    /// listened to, less those the watch may have been hidden in.
    fn counted_s(&self, from_s: f64, to_s: f64) -> f64 {
        if self.covered.is_empty() {
            return self.listened_s(from_s, to_s);
        }
        let out = crate::session::with_holes(&self.lost, &self.covered);
        without_s(&out, from_s, to_s)
    }

    /// The seconds of sound listened to from `from_s` to `to_s`: those
    /// between, less those lost ([`Heard::lost`]). The one count of a
    /// silence, for a pause, a position held and the stop (Norm 262 on
    /// #3729).
    pub(crate) fn listened_s(&self, from_s: f64, to_s: f64) -> f64 {
        without_s(&self.lost, from_s, to_s)
    }

    /// How a test that began at `began_s` has ended by `now_s` (audio
    /// seconds), while it is listening: the watch stopped, or the test
    /// reached [`LIMIT_S`]; `None` while it runs. A test ended before
    /// either is ended by hand ([`Ending::ByHand`]).
    pub fn ending(&self, now_s: f64, began_s: f64) -> Option<Ending> {
        if self.stopped(now_s) {
            Some(match self.noise_s() >= PAUSE_S {
                true => Ending::StoppedUnderNoise,
                false => Ending::Stopped,
            })
        } else if now_s - began_s >= LIMIT_S {
            Some(Ending::Limit)
        } else {
            None
        }
    }

    /// Seconds of sound that may hide the watch ([`Heard::covered`]) since
    /// the last beat that isn't the noise's own ([`Heard::clear_s`]).
    pub fn noise_s(&self) -> f64 {
        let from = self.clear_s.or(self.last_s).unwrap_or(0.0);
        let since = self.covered.iter().filter(|c| c.1 > from);
        since.map(|&(a, b)| self.listened_s(a.max(from), b)).sum()
    }

    /// End the run as its test `ending` does: found stopped under noise, at
    /// the last beat that isn't the noise's own (Norm 268 on #4776).
    pub fn end(&mut self, ending: Ending) {
        if ending != Ending::StoppedUnderNoise {
            return;
        }
        let was = self.last_s;
        self.cut(self.clear_s);
        if let (Some(from_s), Some(to_s)) = (self.last_s, was) {
            if from_s < to_s {
                self.hidden.push(Pause { from_s, to_s });
            }
        }
    }

    /// End the run at its beat at `last_s`, the stops after it gone.
    fn cut(&mut self, last_s: Option<f64>) {
        self.last_s = last_s;
        for silences in [&mut self.pauses, &mut self.hidden] {
            silences.retain(|p| last_s.is_some_and(|t| p.to_s <= t));
        }
    }

    /// Hide the watch in the stretches `covered`: no silence with less than
    /// [`PAUSE_S`] outside them is a stop on the way (Norm 268 on #4777).
    fn hide(&mut self, covered: Vec<(f64, f64)>) {
        self.covered = covered;
        let pauses = std::mem::take(&mut self.pauses).into_iter();
        (self.pauses, self.hidden) =
            pauses.partition(|p| self.counted_s(p.from_s, p.to_s) >= PAUSE_S);
    }

    /// The run's silences, those noise covers too.
    pub fn silences(&self) -> Vec<Pause> {
        [&self.pauses[..], &self.hidden].concat()
    }

    /// Whether one of [`Self::silences`] fell between `a` and `b`.
    pub fn broken(&self, a: f64, b: f64) -> bool {
        let mut silences = self.pauses.iter().chain(&self.hidden);
        silences.any(|p| p.from_s < b && p.to_s > a)
    }

    /// Seconds of sound listened to since the last beat heard, at `now_s`.
    pub fn silent_s(&self, now_s: f64) -> Option<f64> {
        self.last_s.map(|l| self.listened_s(l, now_s).max(0.0))
    }
}

/// The seconds from `from_s` to `to_s` outside the stretches `out`.
fn without_s(out: &[(f64, f64)], from_s: f64, to_s: f64) -> f64 {
    let out = out.iter().map(|&(a, b)| b.min(to_s) - a.max(from_s));
    to_s - from_s - out.filter(|s| *s > 0.0).sum::<f64>()
}

/// `clear_s`, a beat of the watch's own, or the last beat after it of a run
/// of `beats` outside the stretches `covered` and the 5 s after each.
fn clear_after(beats: &[Beat], beat_s: f64, clear_s: f64, covered: &[(f64, f64)]) -> f64 {
    let at = |s: f64| beats.partition_point(|b| b.time < s);
    let (mut clear, mut from) = (clear_s, clear_s - RATE_WINDOW_S);
    let noise = covered.iter().filter(|c| c.1 > clear_s);
    for &(a, b) in noise.chain([&(f64::INFINITY, f64::INFINITY)]) {
        let run = heard(&beats[at(from)..at(a.max(from))], beat_s).last_s;
        clear = run.map_or(clear, |t| t.max(clear));
        // A window half in the noise is no louder, so none tells of the
        // noise's last seconds.
        from = b + RATE_WINDOW_STEP_S;
    }
    clear
}

/// The ending a test's results are written with (#2502): `live`, the
/// ending its live check decided, unless that is a stop the test's saved
/// reading contradicts. `saved` is the saved reading's own run ([`heard`]
/// over its beats at the rate it read the take at, which the live check's
/// lock doesn't set, so a lock on noise can't mislead both; #2496), and
/// `end_s` the end of its sound, audio seconds. A stop stands while the
/// saved run shows at least [`STOP_AFTER_S`] with no beat before the end,
/// as a real stop's silence does. A saved run whose last beat is nearer
/// the end is the watch heard still running, so the stop becomes
/// [`Ending::StopNotConfirmed`]. Only a beat heard contradicts a stop: a
/// saved reading that hears no run at all leaves it as it was. A backstop
/// to the test's rate rule ([`TestRate`]), not instead of it (Norm on
/// #2527).
pub fn confirmed(live: Ending, saved: &Heard, end_s: f64) -> Ending {
    let ran_on = saved.last_s.is_some() && !saved.stopped(end_s);
    match live {
        Ending::Stopped | Ending::StoppedUnderNoise if ran_on => Ending::StopNotConfirmed,
        e => e,
    }
}

/// A Power Reserve Test's results from its saved take (#2543), ended
/// `live` as its live check decided. `at_rate` is the take read at the
/// test's rate ([`TestRate`], as the live check holds it), and `own` the
/// same take read at the rate it picks for itself. The run (first and last
/// beat, pauses; its beats joined at `run_bph`, [`TestRate::run_bph`], else
/// at the test's rate) and each hour ([`hours`], on the take's `clock` and
/// `breaks`) are read from `at_rate`, as the live check and the app read
/// them; the
/// ending is `live` checked against `own` ([`confirmed`]), the
/// independent backstop that must not share the live check's rate (Norm
/// on #2543). Its silence at the end runs from the later of the two
/// readings' last beats, so none the take's own hears is called silence
/// (Norm 268 on #4513). `listened` is what the live check heard: the noise it
/// told is no stop on the way here either, and a run stopped under it ends
/// where it ended there ([`Hearing::as_listened`]), unless `own` hears the
/// watch again outside it. `None` when no watch was heard at the test's rate
/// ([`Results::of_a_watch`]).
#[allow(clippy::too_many_arguments)]
pub fn of_test(
    at_rate: &crate::stream::BeatLog,
    run_bph: Option<u32>,
    own: &crate::stream::BeatLog,
    clock: Option<&crate::clock::ClockFit>,
    breaks: &[crate::breaks::Break],
    live: Ending,
    listened: &Heard,
    started_utc: &str,
    position: &str,
    sound_kept: bool,
) -> Option<Results> {
    let own_beat_s = beat_s(Some(own.bph));
    let mut saved = heard(&own.beats, own_beat_s);
    // The noise's own beats contradict no stop (Norm 268 on #4776).
    if let (Ending::StoppedUnderNoise, Some(clear_s)) = (live, listened.clear_s) {
        let clear_s = clear_after(&own.beats, own_beat_s, clear_s, &listened.covered);
        saved.last_s = saved.last_s.map(|t| t.min(clear_s));
    }
    let ending = confirmed(live, &saved, own.duration_s);
    let run_beat_s = beat_s(run_bph.or(Some(at_rate.bph)));
    let run = Hearing::default().as_listened(&at_rate.beats, run_beat_s, listened, Some(ending));
    // True time through the take's breaks too: the one rule hours use.
    let mut r = Results::of(&run, ending, started_utc, position, sound_kept, |s| {
        crate::clean::true_time(clock, breaks, s)
    })?;
    r.times = Some(Times::Sound);
    r.noise_s = (ending == Ending::StoppedUnderNoise).then(|| run.noise_s());
    let silent = [&run, &saved].map(|h| h.silent_s(own.duration_s));
    r.silent_s = silent.into_iter().flatten().reduce(f64::min);
    r.read_hours(&Sound {
        log: at_rate,
        clock,
        breaks,
        masked: &[],
        lost: &[],
        // `timegrapher record`, whose tests these are, logs none.
        temperature: &Log::default(),
    });
    r.of_a_watch()
}

/// The length of one beat, seconds, at the beat rate heard (`bph`), or
/// at [`UNHEARD_BPH`] before one is: what [`heard`] takes.
pub fn beat_s(bph: Option<u32>) -> f64 {
    3600.0 / f64::from(bph.unwrap_or(UNHEARD_BPH).max(1))
}

/// How a Power Reserve Test picks the beat rate it reads its beats at
/// (#2496): a movement's rate doesn't change while it runs down (Norm,
/// #1397), but Auto's lock can be on noise, at the start (handling, #1617)
/// or later (a relock, #2496). Two questions, each with its own rate, both
/// the rate given, else the first lock, until a new lock takes over:
///
/// - *At what rate does it beat?* The hours are read at the rate all the
///   beats so far come nearest to one beat apart at (#4074, #4081).
///   Another watch put on in the test, heard for longer than the first,
///   can take the rate over so: no one rate is right for such a test
///   (Norm 262 on #4074).
/// - *Is it still beating?* The runs, which the stop is told by, are read
///   at the rate under which the watch was heard last: a new lock's where
///   the beats read at it have a later latest run than at the rate held,
///   or as late a one and come nearer to one beat apart
///   ([`Self::run_bph`], #4081). Read at a wrong rate, a watch's own beats
///   make no runs, and an old run ends the test as stopped. A watch that
///   loses one side makes runs at its own rate still ([`SIDE_STEP_OFF`]).
///
/// With no lock (Auto let go after a stop, #1394) both rates stay. It
/// reads the beats at each rate as they come in, each only once (#1892).
#[derive(Debug, Clone, Default)]
pub struct TestRate {
    /// The rate the runs are read at, where it isn't the hours'.
    run: Option<u32>,
    /// The beats read at each rate in use.
    read: Vec<(Option<u32>, Hearing)>,
    /// What [`Hearing::over`] takes.
    floors: Arc<Vec<f32>>,
}

impl TestRate {
    /// [`Hearing::over`] for the beats read at every rate.
    pub fn over(&mut self, floors: &Arc<Vec<f32>>) {
        self.floors = floors.clone();
    }

    /// The rate `held` (the one the test's hours are read at, `None`
    /// before it has one) after the beats heard so far in `beats` (in time
    /// order), with Auto locked at `lock` now; and the beats heard, at the
    /// rate the runs are read at ([`Self::run_bph`]).
    pub fn hold(
        &mut self,
        held: &mut Option<u32>,
        lock: Option<u32>,
        beats: &[Beat],
    ) -> (Option<u32>, Heard) {
        if held.is_none() {
            *held = lock;
        }
        let mut run = self.run.or(*held);
        let mut at_run = self.at(run, beats);
        if lock.is_some() && (lock != *held || lock != run) {
            let at_lock = self.at(lock, beats);
            if at_lock.off < self.at(*held, beats).off {
                *held = lock;
            }
            let (to_lock, to_run) = (at_lock.closed.last_s, at_run.closed.last_s);
            if to_lock > to_run || to_lock == to_run && at_lock.off < at_run.off {
                (run, at_run) = (lock, at_lock);
            }
        }
        self.run = run;
        self.read.retain(|r| [*held, run, lock].contains(&r.0));
        (*held, at_run.closed)
    }

    /// The rate the runs are read at: what the stop is told by, and a
    /// run's first and last beats. `None` before there is one.
    pub fn run_bph(&self) -> Option<u32> {
        self.run
    }

    /// All of `beats` read at `bph`, listening.
    fn at(&mut self, bph: Option<u32>, beats: &[Beat]) -> Hearing {
        let i = self.read.iter().position(|r| r.0 == bph);
        let i = i.unwrap_or_else(|| {
            self.read.push((bph, Hearing::default()));
            self.read.len() - 1
        });
        let read = &mut self.read[i].1;
        read.over(&self.floors);
        read.listened(beats, beat_s(bph))
    }
}

/// The beats heard in `beats` (in time order) at `beat_s` seconds a beat.
pub fn heard(beats: &[Beat], beat_s: f64) -> Heard {
    Hearing::default().update(beats, beat_s)
}

/// [`heard`] carried on as the beats come in: each update reads only the
/// beats after the last one it settled on, so it costs no more ten hours
/// into a run than ten seconds in (#1892). It settles on no beat of the
/// newest [`RETIMED_S`], which the analyzer may still put elsewhere: those
/// are read each time. It checks three things only, and reads all the
/// beats again when any has changed: the first beat's time (the oldest
/// dropped, the take read again), the time of the last beat it settled
/// on, still as many beats in (a lock let go drops beats, #3672), and the
/// beat rate. Beats moved between those two, none added or dropped, go
/// unseen.
#[derive(Debug, Clone, Default)]
pub struct Hearing {
    beat_s: f64,
    /// The times of the first beat and the last beat settled on.
    first: Option<f64>,
    last: Option<f64>,
    /// How many beats are settled on.
    settled: usize,
    /// The runs closed so far.
    closed: Heard,
    /// The run still open: its first and last good beats, and how many.
    run: Option<(f64, f64, usize)>,
    /// Whether the open run is one side's, its beats two beats apart
    /// ([`SIDE_STEP_OFF`]), and not one apart.
    one_side: bool,
    /// How far the good beats are from one beat after the one before, in
    /// beats, added up: one that starts a run counts as a whole beat.
    off: f64,
    /// Whether the beats have kept time, while a test listens.
    looked: in_time::Looked,
    /// How loud the sound is ([`Self::over`]).
    floors: Arc<Vec<f32>>,
}

impl Hearing {
    /// Read the beats on a clock with no sound in the stretches `lost`
    /// ([`Heard::lost`]): the next [`Self::update`] counts none of them as
    /// silence. One is told before a beat after it is read.
    pub fn without(&mut self, lost: &[(f64, f64)]) {
        self.closed.lost = lost.to_vec();
    }

    /// The sound the beats are heard over, as
    /// [`crate::live::LiveAnalyzer::floors`] gives it: what
    /// [`Self::listening`] tells noise by. With none, nothing is noise.
    pub fn over(&mut self, floors: &Arc<Vec<f32>>) {
        self.floors = floors.clone();
    }

    /// What the beats heard in `beats` (in time order) at `beat_s` seconds
    /// a beat put the run at, as [`heard`] reads it.
    pub fn update(&mut self, beats: &[Beat], beat_s: f64) -> Heard {
        self.carried(beats, beat_s).closed
    }

    /// [`Self::update`] while a test listens: a run that is noise by now
    /// ([`in_time`]) ends at the last beat in time, and louder sound since
    /// is told ([`Heard::covered`]). A saved take's run is never read so
    /// (Norm 268 on #4738).
    pub fn listening(&mut self, beats: &[Beat], beat_s: f64) -> Heard {
        self.listened(beats, beat_s).closed
    }

    /// [`Self::listening`], all it holds with every beat read. Only beats
    /// settled on are asked whether they are in time.
    fn listened(&mut self, beats: &[Beat], beat_s: f64) -> Hearing {
        let mut out = self.carried(beats, beat_s);
        let to = beats.last().map_or(0.0, |b| b.time) - RETIMED_S;
        self.looked.on(beats, beat_s, to, &self.floors);
        let covered = self.looked.covered(&self.floors, out.closed.last_s);
        out.closed.hide(covered);
        let left = self.looked.left(|a, b| out.closed.counted_s(a, b));
        if left.is_some() {
            out.closed.cut(left);
        }
        out.closed.clear_s = self.clear_s(beats, beat_s, &out.closed);
        out
    }

    /// [`Heard::clear_s`] of the run `closed`.
    fn clear_s(&self, beats: &[Beat], beat_s: f64, closed: &Heard) -> Option<f64> {
        let last = closed.last_s?;
        let Some(noise_to) = closed.covered.last().map(|c| c.1) else {
            return Some(last);
        };
        // The newest beats too, which stay the newest once the watch stops.
        let newest = beats.last().map_or(0.0, |b| b.time);
        let mut looked = self.looked.clone();
        looked.on(beats, beat_s, newest + RATE_WINDOW_STEP_S, &self.floors);
        let Some(in_time) = looked.last_s().filter(|t| *t < last.min(noise_to)) else {
            return Some(last);
        };
        Some(clear_after(beats, beat_s, in_time, &closed.covered).min(last))
    }

    /// [`Self::update`] for a test's run read again from its saved sound,
    /// ended as `ended`, with what listening told of it, `listened`: the
    /// noise, and under noise no beat past the run's end ([`Heard::end`]).
    pub fn as_listened(
        &mut self,
        beats: &[Beat],
        beat_s: f64,
        listened: &Heard,
        ended: Option<Ending>,
    ) -> Heard {
        let under_noise = ended == Some(Ending::StoppedUnderNoise);
        let end = listened.clear_s.filter(|_| under_noise);
        // The same beat, wherever either reading puts it.
        let to = end.map_or(beats.len(), |t| {
            beats.partition_point(|b| b.time < t + beat_s / 2.0)
        });
        let mut out = self.update(&beats[..to], beat_s);
        out.hide(listened.covered.clone());
        let mut told = listened.hidden.clone();
        told.retain(|t| {
            !out.hidden
                .iter()
                .any(|p| p.from_s < t.to_s && p.to_s > t.from_s)
        });
        out.hidden.extend(told);
        out.clear_s = listened.clear_s;
        out
    }

    /// [`Self::update`], all it holds with every beat read.
    fn carried(&mut self, beats: &[Beat], beat_s: f64) -> Hearing {
        let time = |b: &Beat| b.time;
        let last = self.settled.checked_sub(1).and_then(|i| beats.get(i));
        let kept = self.beat_s == beat_s
            && (self.settled == 0
                || beats.first().map(time) == self.first && last.map(time) == self.last);
        if !kept {
            *self = Hearing {
                beat_s,
                closed: Heard {
                    lost: std::mem::take(&mut self.closed.lost),
                    ..Heard::default()
                },
                floors: std::mem::take(&mut self.floors),
                ..Hearing::default()
            };
        }
        let newest = beats.last().map_or(0.0, |b| b.time);
        let to = beats.partition_point(|b| b.time < newest - RETIMED_S);
        let to = to.max(self.settled);
        self.read(&beats[self.settled..to]);
        let mut out = self.clone();
        out.read(&beats[to..]);
        close(out.run, out.one_side, &mut out.closed);
        (out.closed.pauses).retain(|p| !ran_on::ran_on(beats, p, beat_s));
        out
    }

    /// Carry the runs on through `beats`, the next ones in time order.
    fn read(&mut self, beats: &[Beat]) {
        self.settled += beats.len();
        for b in beats {
            self.first.get_or_insert(b.time);
            self.last = Some(b.time);
            if !b.is_good() {
                continue;
            }
            let step = (self.run).map_or(f64::INFINITY, |r| (b.time - r.1) / self.beat_s);
            let next = step <= RUN_GAP_BEATS;
            let one_side = (step - 2.0).abs() <= SIDE_STEP_OFF;
            self.off += if next { (step - 1.0).abs() } else { 1.0 };
            self.run = match self.run {
                Some((a, _, n)) if (next || one_side) && (n == 1 || one_side == self.one_side) => {
                    Some((a, b.time, n + 1))
                }
                // A step of the other kind: the last beat starts the next run.
                Some((_, l, _)) if next || one_side => {
                    close(self.run, self.one_side, &mut self.closed);
                    Some((l, b.time, 2))
                }
                open => {
                    close(open, self.one_side, &mut self.closed);
                    Some((b.time, b.time, 1))
                }
            };
            self.one_side = one_side;
        }
    }
}

/// A run of good beats, its first and last and how many, and whether it
/// is one side's alone, ended: heard if
/// it is [`RUN_BEATS`] long or more, after a pause if [`PAUSE_S`] or more
/// of sound was listened to since the last run heard.
fn close(run: Option<(f64, f64, usize)>, one_side: bool, out: &mut Heard) {
    let Some((a, b, _)) = run.filter(|r| r.2 >= RUN_BEATS) else {
        return;
    };
    if let Some(l) = out.last_s {
        if out.listened_s(l, a) >= PAUSE_S {
            out.pauses.push(Pause { from_s: l, to_s: a });
        }
    }
    out.first_s.get_or_insert(a);
    out.last_s = Some(b);
    out.one_side = one_side;
}

/// Values v1.2.1 doesn't know, each beside what [`FILE`] keeps in its place:
/// v1.2.1 and before refuse the whole file over one (Felix 91 on #4115,
/// #4368). They pass over the key that names it, and read the nearest thing
/// they do know. A quote inside a name is escaped in JSON, so no name holds
/// any of these.
const KEPT_AS: [(&str, &str); 6] = [
    (r#""reason": "rate_guessed""#, r#""rate_guessed": true"#),
    (
        r#""reason": "every_second_beat""#,
        r#""every_second_beat": true"#,
    ),
    // To v1.2.1: "The amplitude was read from 0 of 1800 windows".
    (
        r#""code": "unlock_too_faint""#,
        r#""unlock_too_faint": true, "code": "reading_windows", "reading": "amplitude", "windows_used": 0"#,
    ),
    // "The take ended while the watch still ran".
    (
        r#""ending": "plan_ended""#,
        r#""plan_ended": true, "ending": "take_ended""#,
    ),
    // "Ended early while the watch still ran", a run of at least its length.
    (
        r#""ending": "turn_back_failed""#,
        r#""turn_back_failed": true, "ending": "stop_not_confirmed""#,
    ),
    // The same.
    (
        r#""ending": "stopped_under_noise""#,
        r#""stopped_under_noise": true, "ending": "stop_not_confirmed""#,
    ),
];

/// One hour of the run (or its last part hour), as read from the beats; in
/// a run whose rounds are longer than an hour, one whole round, or the part
/// round outside any ([`rounds`], #4637).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hour {
    /// Hours since the first beat heard at its start (0, 1, 2, ...).
    /// A round's row counts the whole hours before its `start_s`.
    pub hour: u32,
    /// Where a round's row starts, true seconds since the first beat heard;
    /// left out of an hour's, which starts on its `hour`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_s: Option<f64>,
    /// Its length, seconds of true time: 3600 but for the last hour, or a
    /// round's own.
    pub span_s: f64,
    /// In a run turned through several positions, what it is the mean of;
    /// left out of any other, and of a row with a figure kept before #4637.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mean_of: Option<rounds::MeanOf>,
    pub rate_s_per_day: Option<f64>,
    pub amplitude_deg: Option<f64>,
    /// Signed, Tick less Tock, as the take's readings give it
    /// ([`crate::session::beat_error_signed`]).
    pub beat_error_ms: Option<f64>,
    /// Source of the selected beat error; absent in older saved readings.
    #[serde(default)]
    pub beat_error_source: Option<crate::session::BeatErrorSource>,
    /// Each figure's ±, its standard error in the figure's own unit, as
    /// the hour's measurement gives it ([`crate::confidence`], the one ±
    /// every reading carries; #1729). None where the figure has none, and
    /// in results saved before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_se: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amplitude_se: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat_error_se: Option<f64>,
    /// The mean temperature logged in it, °C to a tenth (#739); left out
    /// where too little of it was logged ([`crate::temperature::log`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_c: Option<f64>,
    /// Factual conditions carried from the core measurement.
    #[serde(default)]
    pub caveats: Vec<crate::measure::Caveat>,
    /// Seconds of it read, out of `span_s`; says nothing where a mean of
    /// several positions has no figure ([`Hour::read_share`]).
    pub read_s: f64,
    /// The beat rate it was read at, for its BE Angle; absent in older
    /// saved results.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bph: Option<u32>,
}

impl Hour {
    /// Whether a watch is heard in it: it is read, holds 10 s of beats or
    /// more, enough to judge, and they come regularly, if only every second
    /// one: a watch heard on one side alone, or read at twice its beat rate
    /// (Norm 268 on #4549).
    fn of_a_watch(&self) -> bool {
        use crate::measure::Caveat::{NoWatch, ShortSpan};
        let read = self.read_s > 0.0 || !self.caveats.is_empty();
        let not = |c: &crate::measure::Caveat| match c {
            NoWatch { reason } => !reason.beats_were_regular(),
            _ => matches!(c, ShortSpan { .. }),
        };
        read && !self.caveats.iter().any(not)
    }

    /// Its beat error as an angle ([`crate::be_angle`]), from its own
    /// amplitude and beat error at the balance's own period, from its
    /// beat rate and rate, as the table writes them (no ±). None without
    /// an amplitude, a beat error or a beat rate.
    pub fn be_angle(&self) -> Option<crate::be_angle::Angle> {
        crate::be_angle::Angle::at(
            (self.amplitude_deg?, None),
            (self.beat_error_ms?, None),
            crate::be_angle::beat_period_of(self.bph, self.rate_s_per_day, &self.caveats)?,
        )
    }

    /// The caveat saying its `figure` stands on under the share of its
    /// windows the readings need (#1429, #1439): the figure is drawn grey
    /// and the caveat is its hover, on every surface. None where it has no
    /// such figure or it isn't thin.
    pub fn thin(&self, figure: crate::confidence::Figure) -> Option<&crate::measure::Caveat> {
        use crate::confidence::Figure;
        match figure {
            Figure::Amplitude => self.amplitude_deg?,
            Figure::BeatError => self.beat_error_ms?,
            Figure::Rate => self.rate_s_per_day?,
        };
        self.caveats.iter().find(|c| {
            matches!(c, crate::measure::Caveat::ReadingWindows { reading, .. } if *reading == figure)
        })
    }

    /// A whole hour, not the run's last part: its span is 3600 s, within
    /// a second for the sums that make it. Of a round's row, a whole round.
    pub fn whole(&self) -> bool {
        match self.start_s {
            Some(_) => !self.part_round(),
            None => self.span_s >= 3599.0,
        }
    }

    /// Whether it reached its end, but for the last bits of the sums that
    /// make its span. A running test's newest hour read in its last second is
    /// [`Hour::whole`] to the eye, and kept from then on would stay short.
    pub fn full(&self) -> bool {
        self.span_s >= 3600.0 - 1e-6
    }

    /// How much of the hour its whole 10 s readings cover, 0 to 1, or
    /// none when its figures can't be an hour's: no length, a negative
    /// read, or more read than the hour and a second's slack. [`hours`]
    /// never writes those, but a `power-reserve.json` from elsewhere might,
    /// and a made-up 100% or 0% would read as measured (Norm, #1084). None
    /// too for a mean of several positions with no figure, which may have
    /// been heard throughout (#4637).
    pub fn read_share(&self) -> Option<f64> {
        (!self.no_mean()
            && self.span_s > 0.0
            && self.read_s >= 0.0
            && self.read_s <= self.span_s + 1.0)
            .then(|| (self.read_s / self.span_s).min(1.0))
    }

    /// Its figure for `kind` as its chart and table draw it, the beat
    /// error as a size; None where it has none.
    pub fn value(&self, kind: SeriesKind) -> Option<f64> {
        match kind {
            SeriesKind::Rate => self.rate_s_per_day,
            SeriesKind::Amplitude => self.amplitude_deg,
            SeriesKind::BeatError => self.beat_error_ms.map(f64::abs),
        }
        .filter(|v| v.is_finite())
    }

    /// The ± of its figure for `kind`, the one its table cell prints;
    /// None where the figure has none or is withheld.
    pub fn se(&self, kind: SeriesKind) -> Option<f64> {
        self.value(kind)?;
        match kind {
            SeriesKind::Rate => self.rate_se,
            SeriesKind::Amplitude => self.amplitude_se,
            SeriesKind::BeatError => self.beat_error_se,
        }
        .filter(|v| v.is_finite())
    }

    /// Its figure for `kind` with its ± and unit, as a chart's hover over
    /// the hour writes it: "−1.5 ± 0.3 s/d", "280 ± 2°". None where it has
    /// no figure.
    pub fn hover_text(&self, kind: SeriesKind) -> Option<String> {
        let v = self.value(kind)?;
        let (gap, unit) = crate::steadiness::unit_after(kind.unit());
        let figure = crate::figure_text::figure_with_pm(
            v,
            self.se(kind),
            kind.digits(),
            kind == SeriesKind::Rate,
        );
        Some(crate::figure_text::true_minus(&format!(
            "{figure}{gap}{unit}"
        )))
    }

    /// Its ± band for `kind`, low and high: the table's ± either side of
    /// the figure, a beat error's floored at 0, as no beat error is below
    /// it (Norm on #1761).
    pub fn band(&self, kind: SeriesKind) -> Option<(f64, f64)> {
        let v = self.value(kind)?;
        let e = self.se(kind)?;
        let lo = match kind {
            SeriesKind::BeatError => (v - e).max(0.0),
            _ => v - e,
        };
        Some((lo, v + e))
    }

    /// Whether its figure for `kind` is drawn grey, in its table cell and
    /// on its chart, on every surface (Norm on #1761): thin (#1429), or a
    /// beat error not taken from the unlock (#1076). The grey beat error
    /// always comes with [`GREY_BEAT_ERROR_KEY`].
    pub fn grey(&self, kind: SeriesKind) -> bool {
        self.thin(figure_of(kind)).is_some()
            || (kind == SeriesKind::BeatError && self.beat_error_off_unlock())
    }

    /// Whether its beat error is from elsewhere than the unlock: the drop,
    /// or a source not recorded (#1076).
    pub fn beat_error_off_unlock(&self) -> bool {
        crate::session::BeatErrorSource::greyed(self.beat_error_ms, self.beat_error_source)
    }
}

/// The key every surface shows wherever a beat error is grey for its
/// source (#1076; Norm on #1761: grey with no key would read as thin).
pub const GREY_BEAT_ERROR_KEY: &str = crate::grey_beat_error_key!();

/// The confidence figure a chart of `kind` shows.
fn figure_of(kind: SeriesKind) -> crate::confidence::Figure {
    use crate::confidence::Figure;
    match kind {
        SeriesKind::Rate => Figure::Rate,
        SeriesKind::Amplitude => Figure::Amplitude,
        SeriesKind::BeatError => Figure::BeatError,
    }
}

/// The side of a chart's scale an hour's figure lies off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OffSide {
    Below,
    Above,
}

/// The scale of a run's chart of one measure, on every surface.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartScale {
    /// Its value axis, [lo, hi, step].
    pub axis: [f64; 3],
    /// For each hour, the side of the axis its figure lies off, if it
    /// does.
    pub off: Vec<Option<OffSide>>,
    /// Whether its hours are rounds ([`Hour::start_s`]).
    rounds: bool,
}

impl ChartScale {
    /// How many hours, or rounds, are off the scale, in the words the Distributions
    /// pane names its outliers in; None when none are.
    pub fn off_words(&self) -> Option<String> {
        let n = self.off.iter().flatten().count();
        let unit = match (self.rounds, n) {
            (false, _) => "h",
            (true, 1) => "round",
            (true, _) => "rounds",
        };
        (n > 0).then(|| format!("{}: {n} {unit}", crate::distribution::FACT_OFF))
    }
}

/// The scale of a run's chart of `kind` (#4520). With `hide_outliers`,
/// the axis is that of the hours whose figures are joined to the body of
/// the run's ([`crate::dsp::joined_range`], the Distributions pane's rule),
/// and an hour it leaves out is off the scale where its figure lies past
/// the axis. Otherwise, or with no spread between the figures' quartiles,
/// every hour is on the scale. None for no figures.
pub fn chart_scale(hours: &[Hour], kind: SeriesKind, hide_outliers: bool) -> Option<ChartScale> {
    let mut v: Vec<f64> = hours.iter().filter_map(|h| h.value(kind)).collect();
    v.sort_by(f64::total_cmp);
    let (from, to) = hide_outliers
        .then(|| crate::dsp::joined_range(&v))
        .flatten()
        .unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
    let joined = |h: &Hour| h.value(kind).is_some_and(|v| (from..=to).contains(&v));
    let axis = chart_axis(hours.iter().filter(|h| joined(h)), kind)?;
    let [lo, hi, _] = axis;
    let off = |h: &Hour| match h.value(kind)? {
        v if v < from && v < lo => Some(OffSide::Below),
        v if v > to && v > hi => Some(OffSide::Above),
        _ => None,
    };
    Some(ChartScale {
        axis,
        off: hours.iter().map(off).collect(),
        rounds: hours.iter().any(|h| h.start_s.is_some()),
    })
}

/// Whether hiding outliers changes the chart of `kind`: some hour lies far
/// off the rest ([`chart_scale`]).
pub fn has_outliers(hours: &[Hour], kind: SeriesKind) -> bool {
    chart_scale(hours, kind, true) != chart_scale(hours, kind, false)
}

/// The value axis of a run's chart of `kind`, [lo, hi, step], on every
/// surface (#1729): [`crate::position_line::value_axis`] over each hour's
/// figure and its ± band (Norm on #1761: the band is the table's ±, a
/// beat error's floored at 0), so no band is cut. Zero is taken in only
/// when the scale already comes within one step of it, so an hourly swing
/// of a few s/d is never flattened (Hugh on #1761). None for no figures.
fn chart_axis<'a>(hours: impl IntoIterator<Item = &'a Hour>, kind: SeriesKind) -> Option<[f64; 3]> {
    // Each figure and its band; a withheld figure adds nothing.
    let values: Vec<f64> = hours
        .into_iter()
        .filter_map(|h| Some((h.value(kind)?, h.band(kind))))
        .flat_map(|(v, band)| {
            let (lo, hi) = band.unwrap_or((v, v));
            [lo, v, hi]
        })
        .collect();
    let [lo, hi, step] = crate::position_line::value_axis(kind, &values)?;
    // The figures and their bands within a step of zero: out to it. Never
    // for amplitude, whose axis never reaches 0 (Norm on #1761).
    if kind == SeriesKind::Amplitude {
        return Some([lo, hi, step]);
    }
    let least = values.iter().copied().fold(f64::INFINITY, f64::min);
    let most = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // Figures more than a step from zero, all one side: the axis starts no
    // nearer zero than halfway to the nearest of them, on the step's grid
    // and at least a step out, and spans the least span or out to the
    // farthest figure. So zero is never forced by the least span (#1953
    // under Hugh's #1761 rule), and as the figures move the axis moves the
    // same way, never back (Norm on #2013). Figures within a step of zero
    // take it in, as before.
    let span = crate::position_line::least_span(kind);
    let grid = |v: f64| (v / step).ceil() * step;
    let off = |near: f64| ((near / 2.0 / step).floor() * step).max(step);
    let (lo, hi) = if least > step && off(least) > lo {
        (off(least), grid(off(least) + span).max(grid(most)))
    } else if most < -step && -off(-most) < hi {
        (-grid(off(-most) + span).max(grid(-least)), -off(-most))
    } else if lo < 0.0 && least >= 0.0 && least <= step {
        (0.0, hi.max(grid(span)))
    } else if hi > 0.0 && most <= 0.0 && -most <= step {
        (lo.min(-grid(span)), 0.0)
    } else {
        (lo, hi)
    };
    let lo = if lo.is_sign_positive() && least <= step {
        0.0
    } else {
        lo
    };
    let hi = if hi.is_sign_negative() && -most <= step {
        0.0
    } else {
        hi
    };
    Some([lo, hi, step])
}

/// What is said of a test with no run ([`of_test`]): noise alone, a watch
/// read at another beat rate than its own, or one heard too short a time.
pub const NO_RUN: &str = "No power reserve run: the sound couldn't be read as a watch's";

/// [`title`] of a test ended with no run (#4561): "No run · Stopped by hand".
pub fn no_run_title(ending: Ending) -> String {
    format!("No run \u{b7} {}", ending.short())
}

/// [`sentence`] of a test ended with no run (#4561): [`NO_RUN`], then how it
/// ended. A watch may have been heard, at another beat rate than the test's.
pub fn no_run_sentence(ending: Ending) -> String {
    format!("{NO_RUN}. {}.", ending.text_after(None))
}

/// What a test's run is measured from, as the pane says it under the run.
pub const RUN_MEASURED: &str = "The run is from the first beat heard to the last, in true time.";

/// What a running test's run so far is measured from, as the pane says
/// it under the run: the first beat heard, or for a plan Cycle
/// (`wind_s` above 0), the plan's full wind, as its title counts it
/// ([`reserve_s`], #3272).
pub fn measured_so_far(wind_s: f64) -> &'static str {
    if wind_s > 0.0 {
        "The power reserve so far, from the plan's full wind to now."
    } else {
        "The run so far, from the first beat heard to now."
    }
}

/// The Power Reserve results kept in the take folder `dir`: none where
/// it holds no [`FILE`]; a file there that can't be read or parsed is an
/// error in words, as opening the take says it (Felix 66 on #3295). The
/// one reader of a take's file: a run kept before #3735 is moved onto the
/// take's sound here ([`Results::times`]). A run turned through several
/// positions, an hour of its sound gone from its start or middle, is an error too:
/// its visits count from the whole take's start (#4254).
pub fn read_in(dir: &std::path::Path) -> Result<Option<Results>, String> {
    let why =
        |e: &dyn std::fmt::Display| format!("This take's Power Reserve results can't be read: {e}");
    match std::fs::read_to_string(dir.join(FILE)) {
        Ok(text) => Results::from_json(&text)
            .and_then(|r| r.on_its_sound(dir))
            .and_then(|r| {
                match r.mean_over().is_some() && crate::recorder::sound_gone_at_s(dir).is_some() {
                    true => Err(crate::recorder::SOUND_GONE.into()),
                    false => Ok(Some(r.with_read_at(dir).begun_as_said(dir))),
                }
            })
            .map_err(|e| why(&e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(why(&e)),
    }
}

/// [`read_in`], its hours read again from the take's beats where the file
/// keeps them from before #3430 ([`Results::hours_left_out`]), or where the
/// take is read at another lift angle, for another escapement or with other
/// masks now ([`Results::to_read_again`]), or where its clock is known only
/// since ([`Results::clock_since`]), nothing written into the take. A take
/// that can't be opened leaves them out, and so does one with sound gone
/// from before its last hour ([`Results::to_read_again`]).
pub fn read_whole(dir: &std::path::Path) -> Result<Option<Results>, String> {
    let mut results = read_in(dir)?;
    if let Some(r) = results.as_mut() {
        let m = crate::library::manifest_of(dir).ok();
        let mut own = m.as_ref().and_then(|m| ReadAt::own(m).ok());
        if let Some(own) = own.as_mut() {
            let run = crate::plan::run_down::manifest_of_run(dir, &r.started_utc);
            own.masked =
                run.map_or_else(|_| Vec::new(), |m| crate::take_context::masks_of(dir, &m));
        }
        // A run `timegrapher record` kept is in a folder of its own inside.
        let inside = m.iter().flat_map(|m| &m.recordings);
        let mut takes = inside
            .filter(|e| e.date.as_deref() == Some(&r.started_utc))
            .map(|e| dir.join(&e.file));
        let off = |d: &std::path::Path| crate::recorder::sound_gone_at_s(d).is_some();
        let off = off(dir) || takes.any(|d| off(&d));
        let due = r.to_read_again(own.as_ref(), off);
        if due || (r.on_card_clock() && !off) {
            if let Ok((_, ctx, log)) = crate::plan::run_down::whole_run(dir, &r.started_utc) {
                if due || r.clock_since(ctx.clock.as_ref()) {
                    r.read_hours_in(&ctx, &log);
                }
            }
        }
    }
    Ok(results)
}

/// What is said of hours that would have to be read again, with sound gone
/// from before the take's last hour (#4254).
pub const HOURS_OFF_SOUND: &str =
    "Some of the take's sound is gone, so its hours can't be read again. They are left out.";

/// What a run's hours rest on beside its sound: the lift angle and the
/// escapement they were read for, both of which a move to another watch can
/// change (#4289), and the stretches masked by hand, which a save of the
/// opened take changes in its session file alone (#4342).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadAt {
    pub lift_deg: f64,
    pub escapement: crate::escapement::Escapement,
    /// Seconds of the take, as the run's own times are; left out for none,
    /// as in a file kept before it said.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masked: Vec<(f64, f64)>,
}

/// How far apart two ends of a mask may be and still be one, seconds: a
/// mask laid over several sound files is put together from their lengths.
const MASK_EDGE_S: f64 = 1e-3;

impl ReadAt {
    /// What the take of session file `m` is read at for its own figures
    /// ([`crate::library::own_settings`]), but for its masks.
    fn own(m: &crate::session::Manifest) -> Result<ReadAt, String> {
        let now = crate::library::own_settings(m)?.stream.analysis.amplitude;
        Ok(ReadAt {
            lift_deg: now.lift_deg,
            escapement: now.escapement,
            masked: Vec::new(),
        })
    }

    /// What the take in `dir` was read at as its `session.json` was last
    /// saved, which a move to another watch leaves as it was; none without
    /// that file, as in a folder `timegrapher record` was given.
    fn recorded(dir: &std::path::Path) -> Option<ReadAt> {
        let was = crate::recorder::recorded_setup(dir)?;
        let m = crate::session::Manifest {
            calibre: was.calibre,
            escapement: was.escapement,
            ..Default::default()
        };
        Some(ReadAt {
            lift_deg: was.lift_deg?,
            ..ReadAt::own(&m).ok()?
        })
    }
}

/// [`Results::read_at`], none where it isn't one this version knows.
fn read_at_or_none<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<ReadAt>, D::Error> {
    serde_json::Value::deserialize(d).map(|v| serde_json::from_value(v).ok())
}

/// Whether `v` is 0, so [`Results::wind_s`] is left out of the file.
fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// A run's results, as `power-reserve.json` keeps them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Results {
    pub schema: String,
    /// When the test started, UTC, RFC 3339.
    pub started_utc: String,
    /// The one position it ran in: DU, DD, CU, CD, CL or CR. A cycled
    /// run (`cycle`) names every position it was visited in, each once in
    /// the order first visited, joined by spaces.
    pub position: String,
    /// Whether the take kept its sound or its analysis only.
    pub sound_kept: bool,
    pub ending: Ending,
    /// The first and last beats heard, audio seconds of the take.
    pub first_beat_s: f64,
    pub last_beat_s: f64,
    /// True time from the first beat heard to the last, seconds.
    pub run_s: f64,
    /// Seconds of sound listened to after the last beat heard
    /// ([`Heard::silent_s`]), as [`Ending::text_after`] says them; left out
    /// where not known, as in a file kept before #4513.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silent_s: Option<f64>,
    /// Seconds of noise that may have hidden the watch since it was last in
    /// time ([`Heard::noise_s`]), for a run ended
    /// [`Ending::StoppedUnderNoise`]; left out for any other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_s: Option<f64>,
    /// True time from the watch's full wind to the first beat heard,
    /// seconds: a plan's Cycle begun after the wind Start Plan set counts
    /// its power reserve from that wind ([`Results::reserve_s`], #3272).
    /// 0 for a test begun at full wind, and in results saved before it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wind_s: f64,
    /// Hours after winding the test began, as its take's session file gives
    /// them ([`Results::begun_at`]): its run is then no power reserve
    /// (#4516). Left out at full wind, where the wind wasn't given, and
    /// where `wind_s` counts the run from the wind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind_h: Option<f64>,
    /// Silences inside the run after which the beats came back.
    #[serde(default)]
    pub pauses: Vec<Pause>,
    /// The run hour by hour; empty until the take's bins are read.
    #[serde(default)]
    pub hours: Vec<Hour>,
    /// What its `hours` were read at (#4289); left out where not known, and
    /// for a long take's, read as its readings are. One a later version
    /// wrote that can't be read here counts as not known.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "read_at_or_none"
    )]
    pub read_at: Option<ReadAt>,
    /// What the results are read from; left out for a test.
    #[serde(default, skip_serializing_if = "Source::is_test")]
    pub source: Source,
    /// A run whose cycle goes through several positions on a stand: its visits and
    /// where each pause and the stop fell ([`cycle`]); left out otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycle: Option<cycle::Cycled>,
    /// How a run turned through several positions had its `hours` read
    /// ([`rounds`]); left out for any other run, and absent in one kept
    /// before #3430, whose hours are not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours_read: Option<rounds::HoursRead>,
    /// The clock its times are on, absent in a file kept before #3735
    /// ([`Times`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub times: Option<Times>,
}

impl Results {
    /// The results of a run whose beats were `heard`, ended as `ending`,
    /// with `to_true` mapping audio seconds to true seconds (the take's
    /// clock fit, or the audio seconds as they are). `None` when no beat
    /// was heard.
    pub fn of(
        heard: &Heard,
        ending: Ending,
        started_utc: &str,
        position: &str,
        sound_kept: bool,
        to_true: impl Fn(f64) -> f64,
    ) -> Option<Results> {
        let (a, b) = (heard.first_s?, heard.last_s?);
        Some(Results {
            schema: SCHEMA.into(),
            started_utc: started_utc.into(),
            position: position.into(),
            sound_kept,
            ending,
            first_beat_s: a,
            last_beat_s: b,
            run_s: to_true(b) - to_true(a),
            silent_s: None,
            noise_s: None,
            wind_s: 0.0,
            wind_h: None,
            pauses: heard.pauses.clone(),
            hours: Vec::new(),
            read_at: None,
            source: Source::Test,
            cycle: None,
            hours_read: None,
            times: None,
        })
    }

    /// These results where a watch was heard: one of its hours at least is
    /// read as a watch's ([`Hour::of_a_watch`]), which keeps the whole run,
    /// up to its last beat. Else the beats are noise's and there is no run
    /// (Norm 268 on #4512).
    fn of_a_watch(self) -> Option<Results> {
        self.hours.iter().any(Hour::of_a_watch).then_some(self)
    }

    /// The text of [`FILE`], readable to v1.2.1 ([`KEPT_AS`]).
    pub fn to_json(&self) -> String {
        let text = serde_json::to_string_pretty(self).expect("results serialise") + "\n";
        (KEPT_AS.iter()).fold(text, |text, (ours, kept)| text.replace(ours, kept))
    }

    /// The results `text` keeps. The hours of a run turned through several
    /// positions kept before they were read over whole rounds are left
    /// out ([`Results::hours_left_out`]).
    pub fn from_json(text: &str) -> Result<Results, String> {
        let ours = (KEPT_AS.iter()).fold(text.to_string(), |text, (ours, kept)| {
            text.replace(kept, ours)
        });
        let mut r: Results =
            serde_json::from_str(&ours).map_err(|e| format!("Couldn't read {FILE}: {e}"))?;
        if r.schema != SCHEMA {
            return Err(format!("{FILE} is {}, not {SCHEMA}", r.schema));
        }
        r.follow_rounds();
        if r.hours_left_out() {
            r.hours.clear();
        }
        Ok(r)
    }

    /// How many positions each of its hours is the mean of; none for a run
    /// in one position.
    pub fn mean_over(&self) -> Option<usize> {
        self.cycle.as_ref()?.several()
    }

    /// Whether its kept hours mix its positions, or cut its rounds by the
    /// hour (#4637), so they are left out until the take's beats are read
    /// again ([`Results::read_hours`]).
    pub fn hours_left_out(&self) -> bool {
        self.mean_over().is_some() && self.hours_read.is_none()
    }

    /// Why its hours are left out, in words; none where they aren't.
    pub fn left_out_words(&self) -> Option<&'static str> {
        if self.hours_left_out() {
            let by_round = self.cycle.as_ref().is_some_and(cycle::Cycled::by_round);
            return Some(if by_round {
                rounds::OLD_ROUNDS
            } else {
                rounds::OLD_HOURS
            });
        }
        (self.hours.is_empty() && self.read_at.is_some()).then_some(HOURS_OFF_SOUND)
    }

    /// What its hours are, in words: why they are left out, or for a run
    /// turned through several positions, the mean of them.
    pub fn hours_words(&self) -> Option<String> {
        let left_out = self.left_out_words().map(String::from);
        left_out.or_else(|| self.cycle.as_ref()?.hours_words())
    }

    /// With the wind `wind_h` its take's session file gives it, as
    /// [`Results::wind_h`] keeps it: a test not begun at full wind, to the
    /// tenth of an hour a state of wind is told by.
    pub fn begun_at(mut self, wind_h: Option<f64>) -> Results {
        let counts = self.source.is_test() && self.wind_s <= 0.0;
        self.wind_h = wind_h.filter(|h| counts && crate::full_wind::tenths(*h) > 0.0);
        self
    }

    /// Where its run began, where that isn't full wind: "from 24 h after
    /// winding", or a long take's start.
    fn began(&self) -> Option<String> {
        match (self.source, self.wind_h) {
            (Source::LongTake, _) => Some("from the take's start".into()),
            (Source::Test, h) => h.map(|h| format!("from {}", crate::reading_text::wind_words(h))),
        }
    }

    /// With what its hours were read at, for a file kept before it said
    /// ([`ReadAt::recorded`]).
    fn with_read_at(mut self, dir: &std::path::Path) -> Results {
        if self.read_at.is_none() && !self.hours.is_empty() {
            self.read_at = ReadAt::recorded(dir);
        }
        self
    }

    /// [`Results::begun_at`] the wind the session file in `dir` gives the
    /// run now; as kept where there is none to read.
    fn begun_as_said(self, dir: &std::path::Path) -> Results {
        match crate::plan::run_down::manifest_of_run(dir, &self.started_utc) {
            Ok(m) => self.begun_at(crate::full_wind::take_wind_h(&m)),
            Err(_) => self,
        }
    }

    /// The stretches `masked` leaves out of its run, cleaned: one outside it
    /// changes none of its hours.
    fn masks_in_run(&self, masked: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let (first, last) = (self.first_beat_s, self.last_beat_s);
        let in_run = masked.iter().map(|&(a, b)| [a.max(first), b.min(last)]);
        let mut out = crate::session::masked_spans(&in_run.collect::<Vec<_>>());
        out.retain(|(a, b)| b - a > MASK_EDGE_S);
        out
    }

    /// Whether hours read at `at` are those read at `now`.
    pub fn reads_same(&self, at: &ReadAt, now: &ReadAt) -> bool {
        let (was, is) = (
            self.masks_in_run(&at.masked),
            self.masks_in_run(&now.masked),
        );
        let near = |a: f64, b: f64| (a - b).abs() <= MASK_EDGE_S;
        (at.lift_deg, at.escapement) == (now.lift_deg, now.escapement)
            && was.len() == is.len()
            && (was.iter().zip(&is)).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1))
    }

    /// Whether its hours are to be read again from its take
    /// ([`Self::read_hours`]), read at `now` where that is known and not what
    /// they were read at; they are left out until then. Where nothing says
    /// what they were read at they stand, but with a mask in the run now
    /// they are read again, as none may have been then. Never where the
    /// take's times are `off` its sound ([`crate::recorder::sound_gone_at_s`]):
    /// each hour would be read on another's sound (#4254). They stay left
    /// out, and `read_at` still says what they were read at, which is how
    /// [`Self::left_out_words`] knows.
    pub fn to_read_again(&mut self, now: Option<&ReadAt>, off: bool) -> bool {
        let other = now.is_some_and(|now| match &self.read_at {
            Some(at) => !self.reads_same(at, now),
            None => !off && !self.hours.is_empty() && !self.masks_in_run(&now.masked).is_empty(),
        });
        if other {
            self.hours.clear();
            self.read_at = self.read_at.take().filter(|_| off);
        }
        (other || self.hours_left_out()) && !off
    }

    /// Whether its hours were read on the sound card's own clock, no other
    /// being known then: a short test's, saved before its take's clock log
    /// was read (#4534).
    pub fn on_card_clock(&self) -> bool {
        let unknown = |h: &Hour| h.caveats.contains(&crate::measure::Caveat::ClockUnknown);
        self.hours.iter().any(unknown)
    }

    /// Whether they were, and its take's `clock` corrects rates now: they are
    /// to be read again, to be on the clock the take's readings are.
    pub(crate) fn clock_since(&self, clock: Option<&crate::clock::ClockFit>) -> bool {
        self.on_card_clock() && clock.is_some_and(crate::clock::ClockFit::corrects)
    }

    /// Leave its hours, read at `was`, out for good.
    pub fn leave_out(&mut self, was: ReadAt) {
        self.hours.clear();
        self.read_at = Some(was);
    }

    /// Read its hours from the take's `sound` ([`hours_of_run`]).
    pub fn read_hours(&mut self, sound: &Sound) {
        let run = (self.first_beat_s, self.last_beat_s);
        let rounds = self.cycle.as_ref().and_then(|c| c.rounds(&self.pauses));
        let visits = self.cycle.as_ref().map_or(&[][..], |c| &c.visits);
        let hours = hours_of_run(sound, run, 0, visits, rounds.as_ref());
        self.keep_hours(hours);
        self.read_at = (!self.hours.is_empty()).then_some(ReadAt {
            lift_deg: sound.log.lift_deg,
            escapement: sound.log.escapement,
            masked: sound.masked.to_vec(),
        });
    }

    /// Its hours, `hours` as [`hours_of_run`] read them, marked with how
    /// ([`Self::hours_read`]).
    pub fn keep_hours(&mut self, hours: Vec<Hour>) {
        self.hours = hours;
        self.hours_read = (self.mean_over()).map(|_| rounds::HoursRead::WholeRounds);
    }

    /// [`Self::read_hours`] from its take, opened whole: cut where the
    /// app cuts it.
    pub(crate) fn read_hours_in(
        &mut self,
        ctx: &crate::take_context::TakeContext,
        log: &crate::stream::BeatLog,
    ) {
        self.read_hours(&Sound {
            log,
            clock: ctx.clock.as_ref(),
            breaks: &crate::breaks::with_jumps(ctx.breaks.clone(), &log.jumps),
            masked: &ctx.masked,
            lost: &[],
            temperature: &ctx.temperature,
        });
    }
}

/// The run from audio second `first_s` to `last_s` of `log`, hour by
/// hour of true time from the first beat (the last hour as long as is
/// left): hour `k` is true seconds `3600 k` to `3600 (k + 1)` on from the
/// first beat's true time, wherever a pause or a card running fast or
/// slow puts it in the sound (#642). Each hour's ends are taken back to
/// the sound's seconds ([`crate::clean::Cuts::audio_time`]) only to pick
/// the sound it holds; an hour wholly inside a pause holds none, so it
/// reads nothing and has no figures. Each hour
/// is measured as `timegrapher session` measures a stretch, its two levels
/// aside ([`crate::session::measure_masked`], with the take's `clock`,
/// `breaks` and `masked` stretches), and `read_s` counts its whole 10 s bins
/// ([`crate::clean::Cuts::bins`]), so a mostly cut hour says how little
/// of it was read.
pub fn hours(
    log: &crate::stream::BeatLog,
    clock: Option<&crate::clock::ClockFit>,
    breaks: &[crate::breaks::Break],
    masked: &[(f64, f64)],
    first_s: f64,
    last_s: f64,
) -> Vec<Hour> {
    hours_from(log, clock, breaks, masked, first_s, last_s, 0)
}

/// [`hours`] from hour `from` on (counted from 0 at the first beat), on
/// the same grid of true hours: the hours before it are not measured, so
/// a chart that keeps its whole hours measures only the rest again.
pub fn hours_from(
    log: &crate::stream::BeatLog,
    clock: Option<&crate::clock::ClockFit>,
    breaks: &[crate::breaks::Break],
    masked: &[(f64, f64)],
    first_s: f64,
    last_s: f64,
    from: u32,
) -> Vec<Hour> {
    let sound = Sound {
        log,
        clock,
        breaks,
        masked,
        lost: &[],
        temperature: &Log::default(),
    };
    hours_on(&sound, (first_s, last_s), from)
}

/// [`hours_from`] of the take's `sound`.
fn hours_on(sound: &Sound, (first_s, last_s): (f64, f64), from: u32) -> Vec<Hour> {
    let (log, clock, breaks) = (sound.log, sound.clock, sound.breaks);
    let (masked, lost) = (sound.masked, sound.lost);
    let cuts = crate::clean::Cuts::new(clock, breaks, masked);
    let on_true = cuts.beats(&log.beats);
    let t_end = cuts.true_time(last_s);
    let grid = grid(&cuts, first_s, last_s, from);
    let hours = crate::cores::on_every_core(&grid, |&(hour, ta, tb)| {
        let a = if hour == 0 {
            first_s
        } else {
            cuts.audio_time(ta, first_s, last_s)
        };
        let b = if tb < t_end {
            cuts.audio_time(tb, first_s, last_s)
        } else {
            last_s
        };
        let n = ((tb - ta) / 10.0).floor() as usize;
        let read_s = cuts
            .bins(&on_true, ta, 10.0, n, 2.0)
            .iter()
            .filter(|x| x.whole)
            .count() as f64
            * 10.0;
        let m = (b > a).then(|| {
            crate::session::measure_hour((log, clock, breaks), (masked, lost), (a, b), &[])
        });
        Hour {
            hour,
            start_s: None,
            span_s: tb - ta,
            mean_of: None,
            rate_s_per_day: m.as_ref().and_then(|m| m.rate_s_per_day),
            amplitude_deg: m.as_ref().and_then(|m| m.amplitude_deg),
            beat_error_ms: m.as_ref().and_then(|m| m.beat_error_signed()),
            beat_error_source: m.as_ref().and_then(|m| m.beat_error_source),
            rate_se: se(m.as_ref(), |c| c.rate.se),
            amplitude_se: se(m.as_ref(), |c| c.amplitude.se),
            beat_error_se: se(m.as_ref(), |c| c.beat_error.se),
            temperature_c: None,
            caveats: m.as_ref().map(|m| m.caveats.clone()).unwrap_or_default(),
            read_s,
            bph: Some(log.bph),
        }
    });
    with_temperature(hours, sound, &cuts, (first_s, last_s))
}

/// The run's true hours from `from` on: each its number and its ends on
/// true time, the last as long as is left.
fn grid(cuts: &crate::clean::Cuts, first_s: f64, last_s: f64, from: u32) -> Vec<(u32, f64, f64)> {
    let t0 = cuts.true_time(first_s);
    let t_end = cuts.true_time(last_s);
    (from..)
        .map(|hour| (hour, t0 + 3600.0 * f64::from(hour)))
        // A microsecond's slack, so the sums that make the grid don't
        // leave an hour of nothing at the end.
        .take_while(|&(_, ta)| ta < t_end - 1e-6)
        .map(|(hour, ta)| (hour, ta, (ta + 3600.0).min(t_end)))
        .collect()
}

/// What a run's hours are read from: its beats, its clock, its breaks, the
/// stretches masked by hand, those of its clock with no sound in them
/// ([`Heard::lost`]), and the temperature logged over it.
#[derive(Clone, Copy)]
pub struct Sound<'a> {
    pub log: &'a crate::stream::BeatLog,
    pub clock: Option<&'a crate::clock::ClockFit>,
    pub breaks: &'a [crate::breaks::Break],
    pub masked: &'a [(f64, f64)],
    pub lost: &'a [(f64, f64)],
    pub temperature: &'a Log,
}

/// A test's hours from hour `from` on, its first and last beats at `run`:
/// a run turned through several positions over its whole `rounds`
/// ([`rounds`]), any other as [`hours_from`] reads it, less those of its
/// `visits` left out (Norm 262 on #3415). The one way a running chart, an
/// ended run and an old run read again get their hours.
pub fn hours_of_run(
    sound: &Sound,
    run: (f64, f64),
    from: u32,
    visits: &[Visit],
    rounds: Option<&rounds::Rounds>,
) -> Vec<Hour> {
    if let Some(r) = rounds {
        return rounds::hours(sound, run, from, r);
    }
    let unread = cycle::unread_visits(visits, sound.log.duration_s);
    let masked = &crate::session::with_holes(sound.masked, &unread);
    hours_on(&Sound { masked, ..*sound }, run, from)
}

/// One figure's ± from an hour's measurement, None where it has none.
fn se(
    m: Option<&crate::session::Measurement>,
    pick: impl Fn(&crate::confidence::Confidence) -> Option<f64>,
) -> Option<f64> {
    m.and_then(|m| m.confidence.as_ref()).and_then(pick)
}

/// The run of a take that wasn't a Power Reserve Test, read as one: its
/// beats heard ([`heard`], at the take's beat rate), the run from the
/// first to the last on `clock`, ended [`Ending::Stopped`] when the take
/// goes on [`STOP_AFTER_S`] past the last beat, else
/// [`Ending::TakeEnded`], and hour by hour ([`hours`]). `sound` is masked
/// by hand alone, those beats out of its log; `settlings` are what the
/// hours leave out besides, whose beats are the run's still (#1233).
/// `positions` are the ones the take lists. `None` for a take in more than one position (its hours would
/// mix them), with no watch heard ([`Results::of_a_watch`]), or whose run is shorter than
/// [`LONG_TAKE_S`]. The take's start is not known to be at full wind, so
/// the results say where they came from ([`Source::LongTake`]).
pub fn from_long_take(
    sound: &Sound,
    settlings: &[(f64, f64)],
    positions: &[&str],
    started_utc: &str,
    sound_kept: bool,
) -> Option<Results> {
    let mut r = long_run_of(sound, positions, started_utc, sound_kept)?;
    r.hours = run_hours(sound, settlings, &r, 0);
    r.of_a_watch()
}

/// [`from_long_take`] of a take heard here, so with its sound, `before` its
/// reading a little earlier on the same breaks and masks and the same clock, one fit and not one made again for the longer take: its
/// settled hours are kept, and only the rest measured, the last of them
/// with a beat error among the rest. None is kept where that one's beat
/// error reads otherwise now: Tick and Tock can change names hours into a
/// take. Nor where the first beat or the beat rate has changed, which that
/// beat error need not show: each hour is placed from the one and carries
/// the other. Reading every hour again each minute cost more the longer
/// the take (#3494).
pub fn from_long_take_so_far(
    sound: &Sound,
    settlings: &[(f64, f64)],
    positions: &[&str],
    before: Option<&Results>,
) -> Option<Results> {
    // Joined, as a mask can lie over lost sound.
    let unheard = crate::session::with_holes(sound.masked, sound.lost);
    let listened = Sound {
        masked: &unheard,
        ..*sound
    };
    let mut r = long_run_of(&listened, positions, "", true)?;
    r.hours = before
        .filter(|b| b.first_beat_s == r.first_beat_s)
        .filter(|b| b.hours.iter().all(|h| h.bph == Some(sound.log.bph)))
        .map_or_else(Vec::new, Results::settled_hours);
    let known = r.hours.iter().rposition(|h| h.beat_error_ms.is_some());
    let again = known.and_then(|i| r.hours.drain(i..).next());
    let mut rest = run_hours(sound, settlings, &r, r.hours.len() as u32);
    let beat_error = |h: Option<&Hour>| h.and_then(|h| h.beat_error_ms);
    if again.is_some() && beat_error(again.as_ref()) != beat_error(rest.first()) {
        r.hours.clear();
        rest = run_hours(sound, settlings, &r, 0);
    }
    r.hours.extend(rest);
    r.of_a_watch()
}

/// The run of a Power Reserve Test kept as its analysis alone whose save
/// never finished, read from its parts (2c of #1514), as
/// [`from_long_take`] reads a take but for a test of any length: ended
/// [`Ending::Stopped`] when the parts go on [`STOP_AFTER_S`] past the last
/// beat, by the rule a test stops by, else [`Ending::RecordingFailed`],
/// at least as long as heard, never a stop of the watch (Norm).
pub fn from_parts(
    sound: &Sound,
    settlings: &[(f64, f64)],
    positions: &[&str],
    started_utc: &str,
) -> Option<Results> {
    let unstopped = Ending::RecordingFailed;
    let mut r = run_of(sound, positions, started_utc, false, unstopped)?;
    r.hours = run_hours(sound, settlings, &r, 0);
    r.of_a_watch()
}

/// The hours of the run `r` from hour `from` on ([`hours_from`]), its
/// `settlings` left out as a mask is (#1233).
fn run_hours(sound: &Sound, settlings: &[(f64, f64)], r: &Results, from: u32) -> Vec<Hour> {
    let masked = &crate::session::with_holes(sound.masked, settlings);
    let run = (r.first_beat_s, r.last_beat_s);
    hours_on(&Sound { masked, ..*sound }, run, from)
}

/// The run of the take in the folder `take` read whole, as every surface
/// reads it: one kept as its parts alone, its save never finished, as the
/// test it was ([`from_parts`]); else, and with no folder (a take heard
/// here), as a long take ([`from_long_take`]).
pub fn of_take(
    take: Option<&std::path::Path>,
    sound: &Sound,
    settlings: &[(f64, f64)],
    positions: &[&str],
    sound_kept: bool,
) -> Option<Results> {
    match take.is_some_and(crate::checkpoint::only) {
        true => from_parts(sound, settlings, positions, ""),
        false => from_long_take(sound, settlings, positions, "", sound_kept),
    }
}

/// The run of [`from_long_take`], without its hours.
fn long_run_of(
    sound: &Sound,
    positions: &[&str],
    started_utc: &str,
    sound_kept: bool,
) -> Option<Results> {
    let ended = Ending::TakeEnded;
    let mut r = run_of(sound, positions, started_utc, sound_kept, ended)?;
    r.source = Source::LongTake;
    (r.run_s >= LONG_TAKE_S).then_some(r)
}

/// The one position of a run whose take lists `positions`, empty where it
/// lists none; none, and no run, where they differ.
pub fn one_position<'a>(positions: &[&'a str]) -> Option<&'a str> {
    match positions.split_first() {
        None => Some(""),
        Some((p, rest)) => rest.iter().all(|q| q == p).then_some(p),
    }
}

/// The run of [`from_long_take`] and [`from_parts`] on `clock`, without
/// its hours, ended `unstopped` when the watch was still heard at the
/// log's end. What is masked in `sound` is no silence ([`Heard::lost`]):
/// its beats are out of the log (Norm 262 on #4379).
fn run_of(
    sound: &Sound,
    positions: &[&str],
    started_utc: &str,
    sound_kept: bool,
    unstopped: Ending,
) -> Option<Results> {
    let position = one_position(positions)?;
    let log = sound.log;
    let mut hearing = Hearing::default();
    hearing.without(sound.masked);
    let heard = hearing.update(&log.beats, beat_s(Some(log.bph)));
    let ending = if heard.stopped(log.duration_s) {
        Ending::Stopped
    } else {
        unstopped
    };
    let mut r = Results::of(&heard, ending, started_utc, position, sound_kept, |s| {
        crate::clean::true_time(sound.clock, sound.breaks, s)
    })?;
    r.silent_s = heard.silent_s(log.duration_s);
    Some(r)
}

/// A run time in words ([`run_text`] of `run_s`), "at least" for a long
/// take that ended, or is still being heard, before the watch stopped, or
/// a run whose recording or input failed: "41 h 12 min", "at least 65 h 03 min".
pub fn run_words(run_s: f64, ending: Ending, source: Source) -> String {
    let run = run_text(run_s);
    if (source == Source::LongTake && matches!(ending, Ending::TakeEnded | Ending::Listening))
        || matches!(
            ending,
            Ending::RecordingFailed
                | Ending::InputFailed
                | Ending::TurnBackFailed
                | Ending::StopNotConfirmed
                | Ending::StoppedUnderNoise
        )
    {
        format!("at least {run}")
    } else {
        run
    }
}

/// A run in sentences, `silent_s` as [`Ending::text_after`] takes it,
/// `position` as the surface names it and `last_beat` when its last beat
/// was heard ([`last_beat_words`]), the
/// same on every surface: "Power reserve 41 h 12 min in DU. No beat heard
/// since 17 Nov 22:42." for a test. A long take, not known to start fully
/// wound, has its run named a run from the take's start, never a power
/// reserve, and says where it came from.
pub fn sentence(
    run_s: f64,
    ending: Ending,
    silent_s: Option<f64>,
    source: Source,
    position: &str,
    last_beat: Option<&str>,
) -> String {
    worded(
        &run_words(run_s, ending, source),
        &ended_text(ending, silent_s, last_beat),
        source,
        position,
        None,
    )
}

/// How a run ended: when its last beat was heard for one no beat ended
/// ([`Ending::text_since`]), else [`Ending::text_after`].
fn ended_text(ending: Ending, silent_s: Option<f64>, last_beat: Option<&str>) -> String {
    match ending {
        Ending::Stopped => ending.text_since(last_beat),
        Ending::StoppedUnderNoise => under_noise(last_beat, None),
        _ => ending.text_after(silent_s),
    }
}

/// [`sentence`] from the run and its ending already in words, a test's not
/// begun at full wind naming where it `began` ([`Results::began`]) and never
/// a power reserve. A run whose every visit was left out has no `position`
/// to name (#3415).
fn worded(run: &str, ended: &str, source: Source, position: &str, began: Option<&str>) -> String {
    let position = match position {
        "" => "no named position",
        p => p,
    };
    match (source.text(), began) {
        (None, None) => format!("Power reserve {run} in {position}. {ended}."),
        (None, Some(began)) => format!("Ran {run} in {position}, {began}. {ended}."),
        (Some(from), _) => {
            format!("Ran {run} in {position} from the take's start. {ended}. {from}.")
        }
    }
}

/// Stop With No Beat's least and most, whole minutes (#1934). No less
/// than [`STOP_AFTER_S`]: a take of [`LONG_TAKE_S`] or more is read as a
/// run ([`from_long_take`]), whose end says "No beat heard" only when its
/// sound goes on [`STOP_AFTER_S`] past the last beat, so a shorter stop
/// would have it say the take ended, not that no beat was heard. No more
/// than an hour: past that, the setting records the silence it is there
/// to stop.
pub const NO_BEAT_STOP_MIN: std::ops::RangeInclusive<u32> =
    (STOP_AFTER_S as u32 / 60)..=NO_BEAT_STOP_MOST_MIN;
/// The most minutes Stop With No Beat can be set to.
const NO_BEAT_STOP_MOST_MIN: u32 = 60;
/// Stop With No Beat's minutes as it starts: the Power Reserve Test's
/// own [`STOP_AFTER_S`], never a second typed-in figure.
pub const NO_BEAT_STOP_DEFAULT_MIN: u32 = STOP_AFTER_S as u32 / 60;

/// `min`, the minutes asked of Stop With No Beat, kept within
/// [`NO_BEAT_STOP_MIN`].
pub fn no_beat_stop_min(min: u32) -> u32 {
    min.clamp(*NO_BEAT_STOP_MIN.start(), *NO_BEAT_STOP_MIN.end())
}

/// What a listening take says as Stop With No Beat stops it (#1934),
/// with `last_beat` when its last beat was heard ([`ago_words`]): the
/// Power Reserve Test's own ending words ([`Ending::text_since`]).
/// "Stopped listening. No beat heard since 4 Dec 22:42." `after_min`
/// names the silence when the last beat's time can't be said.
pub fn no_beat_stop_text(last_beat: Option<&str>, after_min: u32) -> String {
    let ended = match last_beat {
        Some(_) => Ending::Stopped.text_since(last_beat),
        None => format!("No beat heard for {after_min} min"),
    };
    format!("Stopped listening. {ended}.")
}

/// The minute `ago_s` seconds before `now_unix` (Unix seconds), in this
/// computer's time zone, as [`last_beat_words`] says a last beat's time:
/// "4 Dec 22:42". For a take still listening, whose last beat was heard
/// `ago_s` of its sound ago.
pub fn ago_words(now_unix: f64, ago_s: f64) -> Option<String> {
    minute_words(now_unix - ago_s, &chrono::Local)
}

/// When a run's last beat was heard, in this computer's time zone, as a
/// run no beat ended names it ([`Ending::text_since`]): "17 Nov 22:42".
/// The run's take started at `started_utc` (its audio second 0), its
/// first beat `first_beat_s` audio seconds on, and its last `run_s` true
/// seconds after that. `None` when the start can't be read.
pub fn last_beat_words(started_utc: &str, first_beat_s: f64, run_s: f64) -> Option<String> {
    last_beat_in(started_utc, first_beat_s, run_s, &chrono::Local)
}

/// [`last_beat_words`] in the time zone `tz`.
fn last_beat_in<Tz: chrono::TimeZone>(
    started_utc: &str,
    first_beat_s: f64,
    run_s: f64,
    tz: &Tz,
) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let unix = crate::full_wind::unix_of_utc(started_utc)? + first_beat_s + run_s;
    minute_words(unix, tz)
}

/// Unix seconds `unix` in the time zone `tz`, to the minute: "17 Nov
/// 22:42".
fn minute_words<Tz: chrono::TimeZone>(unix: f64, tz: &Tz) -> Option<String>
where
    Tz::Offset: std::fmt::Display,
{
    let t = chrono::DateTime::from_timestamp(unix.floor() as i64, 0)?;
    Some(t.with_timezone(tz).format("%-d %b %H:%M").to_string())
}

/// The power reserve, seconds: from the full wind to the last beat (or
/// to now, while it runs), the run `run_s` and the time before its first
/// beat, `wind_s` (0 for a test begun at full wind; #3272).
pub fn reserve_s(wind_s: f64, run_s: f64) -> f64 {
    wind_s + run_s
}

impl Results {
    /// [`reserve_s`] of this run ([`Results::wind_s`]).
    pub fn reserve_s(&self) -> f64 {
        reserve_s(self.wind_s, self.run_s)
    }

    /// What the run is measured from, as the pane says it under the run:
    /// the first beat heard, or a plan's full wind (#3272).
    pub fn measured(&self) -> &'static str {
        if self.wind_s > 0.0 {
            "The power reserve is from the plan's full wind to the last beat heard, in true time."
        } else {
            RUN_MEASURED
        }
    }

    /// [`run_words`] of this run, from the full wind
    /// ([`Results::reserve_s`]).
    pub fn run_words(&self) -> String {
        run_words(self.reserve_s(), self.ending, self.source)
    }

    /// What the run time is, as a table's row names it: "Power reserve"
    /// for a test; "Ran from 24 h after winding" for one not begun at full
    /// wind; for a long take, not known to start fully wound, "Ran from the
    /// take's start".
    pub fn run_label(&self) -> String {
        self.began()
            .map_or_else(|| "Power reserve".into(), |b| format!("Ran {b}"))
    }

    /// The run as a line begins: "Ran 41 h 12 min" for a test begun at full
    /// wind, "Ran 1 min 59 s from 24 h after winding" for one that wasn't,
    /// "Ran at least 65 h 03 min from the take's start" for a long take.
    pub fn ran(&self) -> String {
        let began = self.began().map_or_else(String::new, |b| format!(" {b}"));
        format!("Ran {}{began}", self.run_words())
    }

    /// The run and how it ended, with no position: "Power reserve 41 h 12
    /// min. No beat heard since 17 Nov 22:42.", or [`Results::ran`] where
    /// it is no power reserve.
    pub fn line(&self) -> String {
        let run = match self.began() {
            None => format!("Power reserve {}", self.run_words()),
            Some(_) => self.ran(),
        };
        format!("{run}. {}.", self.ending_text())
    }

    /// [`last_beat_words`] of this run.
    pub fn last_beat_words(&self) -> Option<String> {
        last_beat_words(&self.started_utc, self.first_beat_s, self.run_s)
    }

    /// How this run ended, with the time of its last beat where no beat
    /// ended it, or how long none was heard ([`Results::silent_s`]).
    pub fn ending_text(&self) -> String {
        let last_beat = self.last_beat_words();
        match self.ending {
            Ending::StoppedUnderNoise => under_noise(last_beat.as_deref(), self.noise_s),
            e => ended_text(e, self.silent_s, last_beat.as_deref()),
        }
    }

    /// [`sentence`] of this run.
    pub fn sentence(&self, position: &str) -> String {
        worded(
            &self.run_words(),
            &self.ending_text(),
            self.source,
            position,
            self.began().as_deref(),
        )
    }

    /// The whole hours nothing heard later moves: an hour with few values
    /// borrows from the hour after it for its ± (`BORROW_LOOK_S` in
    /// `session_windows`), so those followed by a whole hour and
    /// [`READ_AGAIN_S`] more.
    fn settled_hours(&self) -> Vec<Hour> {
        let ran_on = self.hours.last().map_or(0.0, |h| h.span_s);
        let open = if ran_on < READ_AGAIN_S { 3 } else { 2 };
        self.hours[..self.hours.len().saturating_sub(open)].to_vec()
    }

    /// A long take's run read while the take is still being heard: one
    /// with no stop found by its last sound ([`Ending::TakeEnded`])
    /// is a run so far ([`Ending::Listening`]), since the take hasn't
    /// ended. A stop already found stands.
    pub fn still_listening(mut self) -> Results {
        if self.ending == Ending::TakeEnded {
            self.ending = Ending::Listening;
        }
        self
    }
}

/// A run in brief, as a take's listing gives it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub run_s: f64,
    /// [`Results::wind_s`]: the power reserve is `wind_s + run_s`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wind_s: f64,
    pub ending: Ending,
    /// [`Results::silent_s`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silent_s: Option<f64>,
    pub position: String,
}

impl Results {
    pub fn summary(&self) -> Summary {
        Summary {
            run_s: self.run_s,
            wind_s: self.wind_s,
            ending: self.ending,
            silent_s: self.silent_s,
            position: self.position.clone(),
        }
    }
}

/// Write `r` into the take `dir` as [`FILE`], through a temporary file
/// and a rename, so a reader never sees half of it.
pub fn write(dir: &std::path::Path, r: &Results) -> std::io::Result<()> {
    // A name of its own for each write, so two at once never share one
    // (#2654).
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = dir.join(format!(".{FILE}.{}-{n}.part", std::process::id()));
    let wrote = std::fs::write(&tmp, r.to_json())
        .and_then(|()| crate::recorder::rename_settled(&tmp, &dir.join(FILE)));
    // A failed write leaves no temporary file behind (Felix on #2660).
    if wrote.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    wrote
}

/// That the beats stopped and came back `n` times in a run, and what such a
/// pause is; none for none.
pub fn pauses_text(n: usize) -> Option<String> {
    (n > 0).then(|| {
        format!(
            "Beats stopped and came back {n} time{} on the way. Silences of {PAUSE_S:.0} s or \
             more inside the run, after which the beats came back: a watch near the end can \
             stop and start again with a knock.",
            crate::measure::plural(n)
        )
    })
}

/// The note that a co-axial's amplitudes are estimates, where any of
/// `hours` is one's.
pub fn estimate_note(hours: &[Hour]) -> Option<&'static str> {
    crate::measure::coaxial_estimate_note(hours.iter().flat_map(|h| &h.caveats))
}

/// The whole seconds a run time counts, so every place that gives it
/// agrees with its words and none reads a second over.
pub fn whole_s(s: f64) -> f64 {
    s.max(0.0).floor()
}

/// A run time in words: hours and minutes from an hour ("46 h 12 min"),
/// minutes and seconds under it ("1 min 52 s"), seconds under a minute
/// ("13 s"), so a short run never reads a minute short.
pub fn run_text(s: f64) -> String {
    let s = whole_s(s);
    if s < 60.0 {
        format!("{} s", s as u64)
    } else if s < 3600.0 {
        let s = s as u64;
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        let m = (s / 60.0).floor() as i64;
        format!("{} h {:02} min", m / 60, m % 60)
    }
}

#[cfg(test)]
mod title_tests {
    use super::*;

    /// The title gives the run and its ending in short, and the restarts
    /// only when there were any (#1528).
    #[test]
    fn the_title_gives_the_run_and_its_ending_in_short() {
        let s = 9.0 * 3600.0 + 46.0 * 60.0;
        assert_eq!(
            title(s, Ending::Stopped, Source::Test, 0),
            "Ran 9 h 46 min \u{b7} No beat heard"
        );
        assert_eq!(
            title(s, Ending::Stopped, Source::LongTake, 2),
            "Ran 9 h 46 min \u{b7} No beat heard \u{b7} Restarted 2 times"
        );
        assert!(title(s, Ending::TakeEnded, Source::LongTake, 1)
            .starts_with("Ran at least 9 h 46 min \u{b7} Take ended \u{b7} Restarted once"));
        assert_eq!(
            Ending::Limit.short(),
            format!("Reached the {} limit", limit_text())
        );
        assert_eq!(Source::Test.chip(), None);
        assert!(Source::LongTake.chip().is_some());
    }

    /// A plan's Cycle begun after the wind counts its power reserve from
    /// the wind, says so, and keeps it in its file; a test begun at full
    /// wind writes no `wind_s` and reads as before (#3272).
    #[test]
    fn a_run_begun_after_the_wind_counts_its_reserve_from_it() {
        let heard = Heard {
            first_s: Some(10.0),
            last_s: Some(10.0 + 18.0 * 3600.0),
            ..Heard::default()
        };
        let mut r = Results::of(&heard, Ending::Stopped, "", "DU", false, |s| s).unwrap();
        assert_eq!(r.measured(), RUN_MEASURED);
        assert!(!r.to_json().contains("wind_s"), "left out at 0");
        r.wind_s = 23.2 * 3600.0;
        assert_eq!(r.run_words(), "41 h 12 min");
        assert_eq!(r.summary().wind_s, r.wind_s);
        assert!(r.measured().contains("plan's full wind"));
        let back = Results::from_json(&r.to_json()).unwrap();
        assert_eq!(back.reserve_s(), r.reserve_s());
    }

    /// A test begun hours after winding is named by what was heard and from
    /// when, never a power reserve; one at full wind, to the tenth of an
    /// hour, or a plan's Cycle counted from the wind, reads as before
    /// (#4516).
    #[test]
    fn a_run_not_begun_at_full_wind_is_no_power_reserve() {
        let heard = Heard {
            first_s: Some(0.2),
            last_s: Some(119.9),
            ..Heard::default()
        };
        let mut r = Results::of(&heard, Ending::ByHand, "", "DU", false, |s| s).unwrap();
        // Heard to its end, so it says that the watch still ran (#4513).
        r.silent_s = Some(0.0);
        let ended = "Stopped by hand while the watch still ran.";
        let late = r.clone().begun_at(Some(24.0));
        assert_eq!(
            late.sentence("DU"),
            format!("Ran 1 min 59 s in DU, from 24 h after winding. {ended}")
        );
        assert_eq!(
            late.line(),
            format!("Ran 1 min 59 s from 24 h after winding. {ended}")
        );
        assert_eq!(late.run_label(), "Ran from 24 h after winding");
        assert_eq!(Results::from_json(&late.to_json()).unwrap(), late);
        let mut cycle = r.clone();
        cycle.wind_s = 86_400.0;
        for (r, wind_h) in [
            (r.clone(), None),
            (r.clone(), Some(0.0)),
            (r.clone(), Some(0.04)),
            (late, Some(0.0)),
            (cycle, Some(24.0)),
        ] {
            let r = r.begun_at(wind_h);
            assert_eq!(r.wind_h, None);
            assert!(!r.to_json().contains("wind_h"), "left out");
            assert!(r.sentence("DU").starts_with("Power reserve "), "{wind_h:?}");
            assert!(r.line().starts_with("Power reserve "), "{wind_h:?}");
            assert_eq!(r.run_label(), "Power reserve");
        }
    }
}

#[cfg(test)]
mod chart_tests {
    use super::*;

    fn hour(rate: f64, se: Option<f64>) -> Hour {
        Hour {
            hour: 0,
            start_s: None,
            mean_of: None,
            span_s: 3600.0,
            rate_s_per_day: Some(rate),
            amplitude_deg: Some(280.0),
            beat_error_ms: Some(-0.4),
            beat_error_source: Some(crate::session::BeatErrorSource::Unlock),
            rate_se: se,
            amplitude_se: None,
            beat_error_se: Some(0.6),
            temperature_c: None,
            caveats: Vec::new(),
            read_s: 3500.0,
            bph: Some(28_800),
        }
    }

    /// The axis holds every band, never forces zero, and takes zero in
    /// only from within a step of it (Hugh on #1761); a beat error's
    /// floors at zero (Norm).
    #[test]
    fn a_runs_chart_axis_holds_its_bands_and_meets_zero_only_near_it() {
        let far = [hour(3.0, Some(0.5)), hour(7.0, None)];
        let [lo, hi, step] = chart_axis(&far, SeriesKind::Rate).unwrap();
        assert!(lo <= 2.5 && hi >= 7.0, "{lo} {hi}");
        assert!(lo > 0.0, "zero not forced: {lo} {hi} {step}");
        let near = [hour(0.6, None), hour(4.0, None)];
        let [lo, _, _] = chart_axis(&near, SeriesKind::Rate).unwrap();
        assert_eq!(lo, 0.0);
        let [lo, _, _] = chart_axis(&far, SeriesKind::BeatError).unwrap();
        assert_eq!(lo, 0.0, "a size's band floors at zero");
        assert!(chart_axis(&[], SeriesKind::Rate).is_none());
        // |−0.4| ± 0.6: the band from 0, not −0.2.
        assert_eq!(far[0].band(SeriesKind::BeatError), Some((0.0, 1.0)));
        // Amplitude never out to zero, however near it comes.
        let mut low = [hour(1.0, None), hour(1.0, None)];
        low[0].amplitude_deg = Some(20.0);
        low[1].amplitude_deg = Some(40.0);
        let [lo, _, _] = chart_axis(&low, SeriesKind::Amplitude).unwrap();
        assert!(lo > 0.0, "{lo}");
    }

    /// The hours of a run at these rates, its last ones' beat errors
    /// `be`, the rest's 0.4 ms.
    fn run(rates: &[f64], be: &[f64]) -> Vec<Hour> {
        let mut hours: Vec<Hour> = rates.iter().map(|&r| hour(r, None)).collect();
        let from = hours.len() - be.len();
        for h in &mut hours {
            h.beat_error_se = None;
        }
        for (h, &b) in hours[from..].iter_mut().zip(be) {
            h.beat_error_ms = Some(b);
        }
        hours
    }

    /// A 67 h run's few wild last hours: the scale is the other 63 hours',
    /// the wild ones off it on their side, each measure on its own; with
    /// every hour on the scale, the axes are what they were (#4520).
    #[test]
    fn a_few_wild_last_hours_are_left_off_the_scale() {
        let mut rates: Vec<f64> = (0..63).map(|i| 16.0 - 0.15 * f64::from(i)).collect();
        rates.extend([-85.5, -2590.3, -1333.7, -576.1]);
        let hours = run(&rates, &[4.79, 6.54, 6.91]);
        let rate = chart_scale(&hours, SeriesKind::Rate, true).unwrap();
        assert_eq!(rate.axis, [5.0, 20.0, 5.0]);
        assert!(rate.off[..63].iter().all(Option::is_none));
        assert_eq!(rate.off[63..], [Some(OffSide::Below); 4]);
        assert_eq!(rate.off_words().as_deref(), Some("Off the scale: 4 h"));
        let be = chart_scale(&hours, SeriesKind::BeatError, true);
        // No spread between the quartiles of a steady 0.4 ms: every hour is
        // on the scale.
        assert_eq!(be, chart_scale(&hours, SeriesKind::BeatError, false));
        let mut hours = hours;
        for (i, h) in hours[..64].iter_mut().enumerate() {
            h.beat_error_ms = Some(0.1 + 0.006 * i as f64);
        }
        hours[63].beat_error_ms = Some(0.88);
        let be = chart_scale(&hours, SeriesKind::BeatError, true).unwrap();
        assert_eq!(be.axis[..2], [0.0, 1.0]);
        assert_eq!(be.off[64..], [Some(OffSide::Above); 3]);
        assert_eq!(be.off_words().as_deref(), Some("Off the scale: 3 h"));
        assert!(!has_outliers(&hours, SeriesKind::Amplitude));
        assert!(has_outliers(&hours, SeriesKind::Rate));
        // Every hour on the scale: today's axes, and none off.
        for (kind, lo, hi) in [
            (SeriesKind::Rate, -3000.0, 1000.0),
            (SeriesKind::BeatError, 0.0, 8.0),
        ] {
            let all = chart_scale(&hours, kind, false).unwrap();
            assert_eq!(all.axis[..2], [lo, hi]);
            assert_eq!(all.off_words(), None);
        }
    }

    /// A rate that slides away in small steps stays on the scale whole, as
    /// does a run with nothing far off; and an hour across a gap but
    /// within the axis drawn is not marked off it (#4520).
    #[test]
    fn a_slide_in_small_steps_stays_on_the_scale() {
        let mut rates: Vec<f64> = (0..40).map(|i| 14.0 - 0.3 * f64::from(i)).collect();
        rates.extend([-2.0, -9.0, -20.0, -33.0]);
        let hours = run(&rates, &[]);
        let slid = chart_scale(&hours, SeriesKind::Rate, true).unwrap();
        assert!(slid.axis[0] <= -33.0 && slid.off_words().is_none());
        assert!(!has_outliers(&hours, SeriesKind::Rate));
        // Quartiles 0.1 s/d apart: 2 s/d away is across the gap, but the
        // least span takes it in.
        for far in [3.0, 7.0] {
            let mut rates: Vec<f64> = (0..20).map(|i| 5.0 + 0.01 * f64::from(i)).collect();
            rates.push(far);
            let near = chart_scale(&run(&rates, &[]), SeriesKind::Rate, true).unwrap();
            assert!((near.axis[0]..=near.axis[1]).contains(&far), "{near:?}");
            assert_eq!(near.off_words(), None, "{far}");
        }
    }

    /// A steady run's rate axis, widened to the least span, moves steadily
    /// with the rate: never down as the rate goes up, never across zero
    /// for a rate more than a step from it (Norm on #2013).
    #[test]
    fn a_steady_runs_rate_axis_moves_steadily_and_keeps_off_zero() {
        let mut last = [f64::NEG_INFINITY; 2];
        for k in 10..=80 {
            let v = f64::from(k) / 4.0;
            let [lo, hi, step] = chart_axis(&[hour(v, None)], SeriesKind::Rate).unwrap();
            assert!(
                lo >= last[0] && hi >= last[1],
                "{v}: {lo} to {hi} after {last:?}"
            );
            assert!(hi - lo >= crate::position_line::LEAST_SPAN_S_PER_DAY - 1e-9);
            if v > step {
                assert!(lo > 0.0, "{v}: {lo}");
            }
            let [nlo, nhi, _] = chart_axis(&[hour(-v, None)], SeriesKind::Rate).unwrap();
            assert_eq!([nlo, nhi], [-hi, -lo], "{v}: the same either side");
            last = [lo, hi];
        }
    }

    /// A figure is grey where thin, and a beat error also off the unlock,
    /// with its key (Norm on #1761).
    #[test]
    fn grey_is_thin_or_a_beat_error_off_the_unlock() {
        let mut h = hour(1.0, None);
        assert!(!h.grey(SeriesKind::BeatError));
        h.beat_error_source = Some(crate::session::BeatErrorSource::Drop);
        assert!(h.grey(SeriesKind::BeatError) && !h.grey(SeriesKind::Rate));
        h.caveats.push(crate::measure::Caveat::ReadingWindows {
            reading: crate::confidence::Figure::Rate,
            windows_used: 1,
            windows_in_span: 10,
        });
        assert!(h.grey(SeriesKind::Rate));
        assert_eq!(h.value(SeriesKind::BeatError), Some(0.4));
        assert!(GREY_BEAT_ERROR_KEY.starts_with("Grey beat errors"));
    }

    /// The hover writes the figure with its ± and unit, degrees closed up
    /// and the minus a true one; nothing where the hour has no figure.
    #[test]
    fn the_hover_gives_the_figure_with_its_pm_and_unit() {
        let mut h = hour(1.0, None);
        h.rate_s_per_day = Some(-1.5);
        h.rate_se = Some(0.3);
        h.amplitude_deg = Some(280.0);
        h.amplitude_se = Some(2.0);
        assert_eq!(
            h.hover_text(SeriesKind::Rate).unwrap(),
            "\u{2212}1.5 ± 0.3 s/d"
        );
        assert_eq!(h.hover_text(SeriesKind::Amplitude).unwrap(), "280 ± 2°");
        h.rate_se = None;
        assert_eq!(h.hover_text(SeriesKind::Rate).unwrap(), "\u{2212}1.5 s/d");
        h.rate_s_per_day = None;
        assert_eq!(h.hover_text(SeriesKind::Rate), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What listening told of no noise.
    const NONE: Heard = Heard {
        first_s: None,
        last_s: None,
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };

    /// [`super::from_long_take`] with nothing masked by hand: `settlings`
    /// left out of its hours alone.
    fn from_long_take(
        log: &crate::stream::BeatLog,
        clock: Option<&crate::clock::ClockFit>,
        breaks: &[crate::breaks::Break],
        settlings: &[(f64, f64)],
        positions: &[&str],
        started_utc: &str,
        sound_kept: bool,
    ) -> Option<Results> {
        let sound = unmasked(log, clock, breaks);
        super::from_long_take(&sound, settlings, positions, started_utc, sound_kept)
    }

    /// [`super::from_long_take_so_far`], as [`from_long_take`] here.
    fn from_long_take_so_far(
        log: &crate::stream::BeatLog,
        clock: Option<&crate::clock::ClockFit>,
        breaks: &[crate::breaks::Break],
        settlings: &[(f64, f64)],
        lost: &[(f64, f64)],
        positions: &[&str],
        before: Option<&Results>,
    ) -> Option<Results> {
        let sound = Sound {
            lost,
            ..unmasked(log, clock, breaks)
        };
        super::from_long_take_so_far(&sound, settlings, positions, before)
    }

    /// [`super::from_parts`], as [`from_long_take`] here.
    fn from_parts(
        log: &crate::stream::BeatLog,
        clock: Option<&crate::clock::ClockFit>,
        breaks: &[crate::breaks::Break],
        settlings: &[(f64, f64)],
        positions: &[&str],
        started_utc: &str,
    ) -> Option<Results> {
        let sound = unmasked(log, clock, breaks);
        super::from_parts(&sound, settlings, positions, started_utc)
    }

    fn unmasked<'a>(
        log: &'a crate::stream::BeatLog,
        clock: Option<&'a crate::clock::ClockFit>,
        breaks: &'a [crate::breaks::Break],
    ) -> Sound<'a> {
        Sound {
            log,
            clock,
            breaks,
            masked: &[],
            lost: &[],
            temperature: Log::NONE_LOGGED,
        }
    }

    /// One beat lasts 3600 / bph seconds, at the rate heard or, before
    /// one is, at the unheard rate.
    #[test]
    fn a_beat_lasts_an_hour_over_the_beat_rate() {
        assert_eq!(beat_s(Some(28_800)), 0.125);
        assert_eq!(beat_s(None), 3600.0 / f64::from(UNHEARD_BPH));
        assert!(beat_s(Some(0)).is_finite());
    }

    #[test]
    fn an_ending_reads_the_same_everywhere() {
        // A stopped watch and a slipped pickup sound the same: a run no
        // beat ended says only what was heard (#1895).
        assert_eq!(Ending::Stopped.text(), "No beat heard for 10 min");
        assert_eq!(
            Ending::Stopped.text_since(Some("17 Nov 22:42")),
            "No beat heard since 17 Nov 22:42"
        );
        assert_eq!(
            Ending::ByHand.text_since(Some("17 Nov 22:42")),
            Ending::ByHand.text()
        );
        assert_eq!(
            Ending::ByHand.text(),
            "Stopped by hand while the watch still ran"
        );
        assert_eq!(
            Ending::Limit.text(),
            "Reached the 80 h limit while the watch still ran"
        );
        assert_eq!(limit_text(), "80 h");
        assert_eq!(
            Ending::RecordingFailed.text(),
            "The recording was cut off while the watch still ran"
        );
        assert_eq!(Ending::RecordingFailed.short(), "Recording cut off");
    }

    /// #4513: each ending as a run's sentence gives it (Hugh 217's words):
    /// with the watch heard up to the end, after nine minutes of silence,
    /// and where that isn't known. A silence is one from [`PAUSE_S`] on
    /// (Norm 268), and a watch's own stop reads as it did.
    #[test]
    fn an_ending_says_the_watch_still_ran_only_where_it_was_heard() {
        let of = |e, silent_s| sentence(7260.0, e, silent_s, Source::Test, "DU", None);
        let run = |e| run_words(7260.0, e, Source::Test);
        for (e, ended) in [
            (Ending::ByHand, "Stopped by hand"),
            (Ending::PlanEnded, "Ended by its test plan"),
            (
                Ending::TurnBackFailed,
                "The stand couldn't turn the watch back, so the test ended",
            ),
            (Ending::Limit, "Reached the 80 h limit"),
            (Ending::TakeEnded, "The take ended"),
            (Ending::RecordingFailed, "The recording was cut off"),
            (Ending::InputFailed, "The sound input failed"),
            (Ending::StopNotConfirmed, "Ended early"),
        ] {
            let says = |rest: &str| format!("Power reserve {} in DU. {ended}{rest}.", run(e));
            for heard in [0.0, PAUSE_S - 1.0] {
                assert_eq!(of(e, Some(heard)), says(" while the watch still ran"));
            }
            assert_eq!(
                of(e, Some(PAUSE_S)),
                says(", with no beat heard for the last 30 s")
            );
            assert_eq!(
                of(e, Some(550.08)),
                says(", with no beat heard for the last 9 min 10 s")
            );
            assert_eq!(of(e, None), says(""));
        }
        for e in [Ending::Stopped, Ending::Listening] {
            for silent_s in [None, Some(0.0), Some(700.0)] {
                assert_eq!(e.text_after(silent_s), e.text());
            }
        }
    }

    /// The last beat's time is the take's start on by the first beat and
    /// the run, to the minute, in the time zone given (#1895).
    #[test]
    fn the_last_beat_is_named_to_the_minute() {
        let start = crate::full_wind::unix_of_utc("2026-11-15T07:30:00Z").unwrap();
        // First beat 12 s in, then 63 h 03 min 38 s: 22:33:50 UTC on the 17th.
        let unix = start + 12.0 + 63.0 * 3600.0 + 3.0 * 60.0 + 38.0;
        let utc = chrono::FixedOffset::east_opt(0).unwrap();
        let vancouver = chrono::FixedOffset::west_opt(8 * 3600).unwrap();
        assert_eq!(minute_words(unix, &utc).unwrap(), "17 Nov 22:33");
        assert_eq!(minute_words(unix, &vancouver).unwrap(), "17 Nov 14:33");
        assert!(last_beat_words("", 0.0, 1.0).is_none());
        assert!(last_beat_words("2026-11-15T07:30:00Z", 12.0, 3600.0).is_some());
        // The take's start, its first beat and the run each move the time
        // named: first beat 2 min in, then 63 h 03 min, 22:35 on the 17th
        // (22:33 without the first beat, 07:32 on the 15th without the run).
        let run = 63.0 * 3600.0 + 3.0 * 60.0;
        let at = |start: &str, first: f64, run: f64| last_beat_in(start, first, run, &utc);
        assert_eq!(
            at("2026-11-15T07:30:00Z", 120.0, run).unwrap(),
            "17 Nov 22:35"
        );
        assert_eq!(
            at("2026-11-15T08:30:00Z", 120.0, run).unwrap(),
            "17 Nov 23:35"
        );
        assert_eq!(
            at("2026-11-15T07:30:00Z", 0.0, run).unwrap(),
            "17 Nov 22:33"
        );
        assert_eq!(
            at("2026-11-15T07:30:00Z", 120.0, 0.0).unwrap(),
            "15 Nov 07:32"
        );
    }

    /// A run whose recording failed is at least as long as heard, and its
    /// file names how it ended (#1380).
    #[test]
    fn a_run_whose_recording_failed_reads_at_least() {
        assert_eq!(
            sentence(
                7260.0,
                Ending::RecordingFailed,
                Some(0.0),
                Source::Test,
                "DU",
                None
            ),
            "Power reserve at least 2 h 01 min in DU. The recording was cut off while the \
             watch still ran."
        );
        let v: serde_json::Value = serde_json::to_value(Ending::RecordingFailed).unwrap();
        assert_eq!(v, "recording_failed");
    }

    /// A run whose input failed is at least as long as heard, and its
    /// file names how it ended (#1882).
    #[test]
    fn a_run_whose_input_failed_reads_at_least() {
        assert_eq!(
            sentence(
                7260.0,
                Ending::InputFailed,
                Some(0.0),
                Source::Test,
                "DU",
                None
            ),
            "Power reserve at least 2 h 01 min in DU. The sound input failed while the watch \
             still ran."
        );
        assert_eq!(Ending::InputFailed.short(), "Input failed");
        let v: serde_json::Value = serde_json::to_value(Ending::InputFailed).unwrap();
        assert_eq!(v, "input_failed");
    }

    /// A run its test plan ended isn't said to be stopped by hand (#3318).
    #[test]
    fn a_run_its_plan_ended_says_so() {
        assert_eq!(
            sentence(
                7260.0,
                Ending::PlanEnded,
                Some(0.0),
                Source::Test,
                "DU",
                None
            ),
            "Power reserve 2 h 01 min in DU. Ended by its test plan while the watch still ran."
        );
        assert_eq!(
            title(7260.0, Ending::PlanEnded, Source::Test, 0),
            "Ran 2 h 01 min \u{b7} Ended by its test plan"
        );
        let v: serde_json::Value = serde_json::to_value(Ending::PlanEnded).unwrap();
        assert_eq!(v, "plan_ended");
    }

    /// #3738: a run the app stopped as the stand couldn't turn the watch
    /// back says so, not that a hand stopped it.
    #[test]
    fn a_run_its_stand_stopped_reads_at_least() {
        assert_eq!(
            sentence(
                7260.0,
                Ending::TurnBackFailed,
                Some(0.0),
                Source::Test,
                "DU",
                None
            ),
            "Power reserve at least 2 h 01 min in DU. The stand couldn't turn the watch back, \
             so the test ended while the watch still ran."
        );
        assert_eq!(
            title(7260.0, Ending::TurnBackFailed, Source::Test, 0),
            "Ran at least 2 h 01 min \u{b7} Stand couldn't turn back"
        );
        let v: serde_json::Value = serde_json::to_value(Ending::TurnBackFailed).unwrap();
        assert_eq!(v, "turn_back_failed");
    }

    /// #2502: a live stop the saved reading contradicts is its own ending,
    /// at least as long as heard, in Hugh's words (#2502, Hugh 47).
    #[test]
    fn a_stop_not_confirmed_reads_at_least() {
        assert_eq!(
            sentence(
                7260.0,
                Ending::StopNotConfirmed,
                Some(0.0),
                Source::Test,
                "DU",
                None
            ),
            "Power reserve at least 2 h 01 min in DU. Ended early while the watch still ran."
        );
        assert_eq!(
            title(7260.0, Ending::StopNotConfirmed, Source::Test, 0),
            "Ran at least 2 h 01 min \u{b7} Ended early"
        );
        let v: serde_json::Value = serde_json::to_value(Ending::StopNotConfirmed).unwrap();
        assert_eq!(v, "stop_not_confirmed");
    }

    /// #4750: a stop found after noise that may have hidden the watch is no
    /// confirmed one: at least as long as heard, and for how long the noise
    /// was there.
    #[test]
    fn a_stop_under_noise_reads_at_least() {
        let live = Ending::StoppedUnderNoise;
        let heard = Heard {
            first_s: Some(0.0),
            last_s: Some(7260.0),
            ..Heard::default()
        };
        let mut r = Results::of(&heard, live, "", "DU", false, |s| s).unwrap();
        r.noise_s = Some(780.0);
        assert_eq!(
            r.sentence("DU"),
            "Power reserve at least 2 h 01 min in DU. No beat heard, but noise may have hidden \
             the watch for 13 min 00 s."
        );
        assert_eq!(Results::from_json(&r.to_json()).unwrap(), r);
        assert_eq!(
            under_noise(Some("17 Nov 22:42"), Some(780.0)),
            "No beat heard since 17 Nov 22:42, but noise may have hidden the watch for 13 min 00 s"
        );
        assert_eq!(
            sentence(7260.0, live, None, Source::Test, "DU", None),
            "Power reserve at least 2 h 01 min in DU. No beat heard, but noise may have hidden \
             the watch."
        );
        assert_eq!(
            title(7260.0, Ending::StoppedUnderNoise, Source::Test, 0),
            "Ran at least 2 h 01 min \u{b7} No beat heard, with noise"
        );
        let saved = |last: f64| Heard {
            last_s: Some(last),
            ..Heard::default()
        };
        assert_eq!(confirmed(live, &saved(100.0), 800.0), live);
        assert_eq!(
            confirmed(live, &saved(500.0), 800.0),
            Ending::StopNotConfirmed
        );
    }

    /// #2502 (Norm on #2527): a live stop stands only while the saved
    /// beats show STOP_AFTER_S with none before the end. A saved run whose
    /// last beat is nearer the end makes it not confirmed; a saved reading
    /// that hears no run leaves it a stop; every other ending is kept.
    #[test]
    fn a_live_stop_stands_only_where_the_saved_beats_show_one() {
        let saved = |last: Option<f64>| Heard {
            first_s: last.map(|_| 1.0),
            last_s: last,
            one_side: false,
            pauses: Vec::new(),
            lost: Vec::new(),
            covered: Vec::new(),
            clear_s: None,
            hidden: Vec::new(),
        };
        let end = 1000.0;
        let quiet_since = |s: f64| saved(Some(end - s));
        assert_eq!(
            confirmed(Ending::Stopped, &quiet_since(STOP_AFTER_S), end),
            Ending::Stopped
        );
        assert_eq!(
            confirmed(Ending::Stopped, &quiet_since(STOP_AFTER_S - 0.5), end),
            Ending::StopNotConfirmed
        );
        assert_eq!(
            confirmed(Ending::Stopped, &quiet_since(13.5), end),
            Ending::StopNotConfirmed
        );
        assert_eq!(
            confirmed(Ending::Stopped, &saved(None), end),
            Ending::Stopped
        );
        for e in [
            Ending::ByHand,
            Ending::Limit,
            Ending::RecordingFailed,
            Ending::InputFailed,
        ] {
            assert_eq!(confirmed(e, &quiet_since(13.5), end), e);
            assert_eq!(confirmed(e, &quiet_since(STOP_AFTER_S), end), e);
        }
    }

    /// The rate a test holds at each check, with Auto locked at each
    /// `(lock, at)` in turn: never stopped while the watch runs, and the
    /// rate held after each.
    fn held_through(b: &[Beat], locks: &[(Option<u32>, f64)]) -> Vec<Option<u32>> {
        let (mut rate, mut held) = (TestRate::default(), None);
        locks
            .iter()
            .map(|&(lock, at)| {
                let upto = &b[..b.partition_point(|x| x.time <= at)];
                let (bph, h) = rate.hold(&mut held, lock, upto);
                assert!(!h.stopped(at), "stopped at {at} s");
                assert_eq!(h.last_s, upto.last().map(|x| x.time), "at {at} s");
                bph
            })
            .collect()
    }

    /// A relock on noise late in the run doesn't move the test off the
    /// rate the watch is heard at, so the watch's beats still make runs
    /// and an old run at the noise's rate never ends it as stopped: the
    /// stop #2496 reported.
    #[test]
    fn a_relock_on_noise_does_not_stop_the_test() {
        // 2 s of clicks heard under a 72,000 lock, then the watch at
        // 28,800 for 700 s.
        let mut b = beats(0.0, 2.0, 0.05, 1.0);
        b.extend(beats(10.0, 710.0, 0.125, 1.0));
        // Read at 72,000, only the clicks make a run: stopped at once.
        assert!(heard(&b, beat_s(Some(72_000))).stopped(712.0));
        let locks = [(Some(28_800), 400.0), (None, 600.0), (Some(72_000), 712.0)];
        assert_eq!(held_through(&b, &locks), vec![Some(28_800); 3]);
        // A rate given holds from the start.
        let mut given = Some(28_800);
        let (bph, _) = TestRate::default().hold(&mut given, Some(72_000), &b);
        assert_eq!(bph, Some(28_800));
    }

    /// A first lock on noise (handling the watch, #1617) gives way once
    /// the watch is heard at another rate, so the test isn't read at the
    /// noise's rate for the rest of the run (Norm 37 on #2527).
    #[test]
    fn a_first_lock_on_noise_gives_way_to_the_watch() {
        // 32 s of clicks under a 72,000 lock, then the watch at 28,800.
        let mut b = beats(0.0, 32.0, 0.05, 1.0);
        b.extend(beats(32.0, 732.0, 0.125, 1.0));
        let locks = [
            (Some(72_000), 30.0),
            (Some(28_800), 100.0),
            (Some(28_800), 400.0),
            (Some(72_000), 731.0),
        ];
        let held = held_through(&b, &locks);
        assert_eq!(
            held,
            [Some(72_000), Some(28_800), Some(28_800), Some(28_800)]
        );
        // 8 s into the watch the stop is told by its own rate already
        // (Norm 262 on #4081).
        let (mut rate, mut held) = (TestRate::default(), None);
        for (lock, at) in [(72_000, 30.0), (28_800, 40.0)] {
            rate.hold(
                &mut held,
                Some(lock),
                &b[..b.partition_point(|x| x.time <= at)],
            );
        }
        assert_eq!((held, rate.run_bph()), (Some(72_000), Some(28_800)));
    }

    /// A lock at half the watch's rate hears the watch to the same last
    /// beat (a 28,800 watch read at 14,400 still makes runs): a tie keeps
    /// the rate held, so the hours aren't read at half the rate (Trevor 101
    /// on #2527).
    #[test]
    fn a_tie_keeps_the_rate_held() {
        let b = beats(0.0, 700.0, 0.125, 1.0);
        let locks = [(Some(28_800), 400.0), (Some(14_400), 699.0)];
        assert_eq!(held_through(&b, &locks), [Some(28_800); 2]);
    }

    /// A first lock guessed from knocks at a slower rate than the watch's
    /// gives way once more of the beats are the watch's (#4074), though the
    /// watch's beats make runs at it too; and a later lock on noise doesn't
    /// move it back.
    #[test]
    fn a_first_lock_slower_than_the_watch_gives_way_to_it() {
        for (slow, step) in [(14_400, 0.25), (19_800, 2.0 / 11.0), (21_600, 1.0 / 6.0)] {
            // 20 s of knocks heard under the slow lock, then the watch at
            // 28,800.
            let mut b = beats(0.0, 20.0, step, 1.0);
            b.extend(beats(20.0, 720.0, 0.125, 1.0));
            // Its beats make runs at the slow rate to the end.
            assert_eq!(heard(&b, beat_s(Some(slow))).last_s, Some(719.875));
            let locks = [
                (Some(slow), 19.0),
                (Some(28_800), 60.0),
                (None, 400.0),
                (Some(slow), 719.0),
            ];
            let held = held_through(&b, &locks);
            assert_eq!(held[0], Some(slow));
            assert_eq!(held[1..], [Some(28_800); 3], "after {slow}");
        }
    }

    /// A watch heard poorly keeps its own rate against a slower lock its
    /// beats make runs at as well: with 3 gaps in 10 a beat short, and with
    /// noise in 4 gaps in 10 (Norm 262 on #4074).
    #[test]
    fn a_watch_heard_poorly_keeps_its_own_rate() {
        let (watch, slow) = (Some(28_800), Some(21_600));
        // 30 beats, then 12 with a beat short before each, 20 times over.
        let every = beats(0.0, 1_100.0, 0.125, 1.0);
        let short = |i: usize| i % 54 >= 30 && i.is_multiple_of(2);
        let missed: Vec<Beat> = (every.iter().enumerate())
            .filter(|(i, _)| *i < 54 * 20 + 30 && !short(*i))
            .map(|(_, b)| *b)
            .collect();
        let gaps = missed.windows(2).map(|w| w[1].time - w[0].time);
        let share = gaps.filter(|g| *g > 0.2).count() as f64 / missed.len() as f64;
        assert!((0.27..0.3).contains(&share), "{share}");
        let mut noisy = every[..1000].to_vec();
        let between = |b: &Beat| Beat {
            time: b.time + 0.05,
            ..*b
        };
        noisy.extend((0..999).filter(|i| i % 5 < 2).map(|i| between(&every[i])));
        noisy.sort_by(|a, b| a.time.total_cmp(&b.time));
        for b in [missed, noisy] {
            let run_to = |bph| heard(&b, beat_s(bph)).last_s;
            assert_eq!(run_to(slow), run_to(watch), "a tie");
            let (mut rate, mut held) = (TestRate::default(), watch);
            assert_eq!(rate.hold(&mut held, slow, &b).0, watch);
        }
    }

    /// Ten minutes at the watch's rate aren't given up for a lock on noise
    /// of a minute, whose own beats come at the noise's rate.
    #[test]
    fn a_minute_of_noise_does_not_move_a_long_run() {
        for (noise, step) in [(21_600, 1.0 / 6.0), (36_000, 0.1)] {
            let mut b = beats(0.0, 600.0, 0.125, 1.0);
            b.extend(beats(600.0, 660.0, step, 1.0));
            let (mut rate, mut held) = (TestRate::default(), None);
            for at in 1..=660 {
                let upto = &b[..b.partition_point(|x| x.time <= f64::from(at))];
                let lock = if at <= 602 { 28_800 } else { noise };
                let (bph, _) = rate.hold(&mut held, Some(lock), upto);
                assert_eq!(bph, Some(28_800), "{noise} at {at} s");
            }
        }
    }

    /// A rate given stays, though the watch beats at another its beats fit
    /// better: listening then locks at none but the one given.
    #[test]
    fn a_rate_given_never_moves() {
        let sound = crate::synth::generate(&Default::default(), |_| 280.0, |_| 0.0).samples;
        let mut cfg = crate::live::LiveConfig::default();
        cfg.analysis.bph = Some(21_600);
        let mut live = crate::live::LiveAnalyzer::new(48_000, cfg);
        let (mut rate, mut held) = (TestRate::default(), Some(21_600));
        for s in sound.chunks(48_000) {
            live.push(s);
            let (bph, _) = rate.hold(&mut held, live.bph(), live.beats());
            assert_eq!(bph, Some(21_600));
        }
    }

    /// A beat that starts a run is a whole beat off at any rate, and two
    /// rates the beats fit as well keep the one held, none heard yet among
    /// them (Vernon 412 on #4074).
    #[test]
    fn a_break_is_a_beat_off_and_an_equal_sum_keeps_the_rate() {
        let mut b = beats(0.0, 1.0, 0.125, 1.0);
        b.extend(beats(10.0, 11.0, 0.125, 1.0));
        for (step, off) in [(0.125, 2.0), (0.25, 2.0 + 14.0 * 0.5)] {
            assert_eq!(Hearing::default().carried(&b, step).off, off);
        }
        let (mut rate, mut held) = (TestRate::default(), Some(28_800));
        for lock in [21_600, 36_000] {
            assert_eq!(rate.hold(&mut held, Some(lock), &[]).0, Some(28_800));
        }
    }

    /// The runs go to the watch's own rate where a slower one hears it too:
    /// after a slower first lock, and once both sides are heard again. So
    /// clicks after it stops, too far apart for its rate, don't keep the
    /// test going.
    #[test]
    fn the_runs_leave_a_slower_rate_for_the_watchs() {
        for (a, b, rates) in [
            (0.0, 20.0, [14_400, 28_800, 28_800]),
            (300.0, 400.0, [28_800, 14_400, 28_800]),
        ] {
            let mut heard = beats(0.0, a, 0.125, 1.0);
            heard.extend(beats(a, b, 0.25, 1.0));
            heard.extend(beats(b, 600.0, 0.125, 1.0));
            heard.extend(beats(900.0, 910.0, 0.3, 1.0));
            let (mut rate, mut held) = (TestRate::default(), None);
            let locks = rates.into_iter().map(Some).zip([a.max(19.0), 390.0, 590.0]);
            for (lock, at) in locks.chain([(None, 1201.0)]) {
                let upto = &heard[..heard.partition_point(|x| x.time <= at)];
                let (_, h) = rate.hold(&mut held, lock, upto);
                assert_eq!(h.stopped(at), at > 1200.0, "{a}, at {at} s: {:?}", h.last_s);
            }
        }
    }

    /// A watch that loses one side after 5 minutes keeps its hours at its
    /// own rate, though Auto locks at half of it, and is heard on to its
    /// last beat: the test ends 10 minutes after that, not before (#4081).
    #[test]
    fn a_watch_that_loses_a_side_keeps_its_rate_and_is_still_heard() {
        let mut b = beats(0.0, 300.0, 0.125, 1.0);
        b.extend(beats(300.0, 480.0, 0.25, 1.0));
        let (mut rate, mut held) = (TestRate::default(), None);
        for at in 1..=1100 {
            let now = f64::from(at);
            let upto = &b[..b.partition_point(|x| x.time <= now)];
            let lock = if at < 315 { 28_800 } else { 14_400 };
            let (bph, h) = rate.hold(&mut held, Some(lock), upto);
            assert_eq!(bph, Some(28_800), "at {at} s");
            assert_eq!(h.stopped(now), now >= 479.75 + STOP_AFTER_S, "at {at} s");
        }
        assert_eq!(rate.run_bph(), Some(28_800));
        // Its saved take read at both rates again: the whole run, its hours
        // at the watch's rate.
        let mut log = take_of(480.0, 620.0);
        (log.bph, log.beats) = (28_800, b);
        let own = log.clone();
        let r = of_test(
            &log,
            rate.run_bph(),
            &own,
            None,
            &[],
            Ending::Stopped,
            &NONE,
            "",
            "DU",
            true,
        )
        .unwrap();
        assert_eq!((r.ending, r.last_beat_s), (Ending::Stopped, 479.75));
        assert_eq!(r.hours[0].bph, Some(28_800));
    }

    /// One side silent for longer than the stop waits, at a rate with no
    /// standard rate at half of it, and with the rate set: the test goes
    /// on, live and saved, to the watch's last beat (#4134).
    #[test]
    fn a_watch_with_one_side_silent_for_over_ten_minutes_is_still_heard() {
        let fs = 48_000;
        for (bph, given) in [(21_600, None), (28_800, Some(28_800))] {
            let mut cfg = crate::synth::SynthConfig {
                bph,
                snr_db: 30.0,
                duration_s: 30.0,
                ..Default::default()
            };
            let mut sound = crate::synth::generate(&cfg, |_| 280.0, |_| 0.0).samples;
            cfg.duration_s = 650.0;
            cfg.odd_gains = Some([0.0; 3]);
            let one_side = crate::synth::generate(&cfg, |_| 280.0, |_| 0.0).samples;
            sound.extend(&one_side[30 * fs..]);
            let mut cfg = crate::live::LiveConfig::default();
            cfg.analysis.bph = given;
            let mut live = crate::live::LiveAnalyzer::new(fs as u32, cfg);
            let (mut rate, mut held) = (TestRate::default(), given);
            let mut last = None;
            for (i, s) in sound.chunks(2 * fs).enumerate() {
                live.push(s);
                let now = 2.0 * (i + 1) as f64;
                let (_, h) = rate.hold(&mut held, live.bph(), live.beats());
                assert!(!h.stopped(now), "{bph} at {now} s: {:?}", h.last_s);
                last = h.last_s;
            }
            assert!(last.unwrap() > 640.0, "{bph}, live: {last:?}");
            let mut cfg = crate::stream::StreamConfig::default();
            cfg.analysis.bph = Some(bph);
            let log = crate::stream::analyze_samples(&sound, fs as u32, &cfg);
            let saved = heard(&log.beats, beat_s(Some(bph)));
            assert!(saved.last_s.unwrap() > 648.0, "{bph}, saved: {saved:?}");
            assert_eq!(saved.pauses, [], "{bph}");
        }
    }

    /// Beats two beats apart are a run only while each is on time, and a
    /// run is all one side's or none of it: 7 of each make no 8 (#4134).
    /// Read as they come in, the runs are the same.
    #[test]
    fn one_sides_beats_are_a_run_only_on_time() {
        let steps = |s: &[f64]| {
            let at = s.iter().scan(0.0, |t, step| {
                *t += step * 0.125;
                Some(*t)
            });
            at.map(|t| beats(t, t + 1.0, 1.0, 1.0)[0])
                .collect::<Vec<_>>()
        };
        let last = |b: &[Beat]| {
            let mut h = Hearing::default();
            for n in 1..b.len() {
                h.update(&b[..n], 0.125);
            }
            let whole = heard(b, 0.125);
            assert_eq!(h.update(b, 0.125), whole);
            whole.last_s
        };
        assert_eq!(last(&steps(&[2.0; 7])), None);
        assert_eq!(last(&steps(&[2.0; 8])), Some(2.0));
        assert!(last(&steps(&[2.019, 1.981].repeat(4))).is_some());
        assert_eq!(last(&steps(&[2.021; 20])), None);
        assert_eq!(last(&steps(&[1.979; 20])), None);
        // Seven one apart, then seven two apart, the one between in both.
        let mixed = [[1.0; 7].as_slice(), &[2.0; 6]].concat();
        assert_eq!(last(&steps(&mixed)), None);
    }

    /// Loud speech beside a stopped watch doesn't keep its test going: it
    /// ends 10 minutes after the last beat (Norm 262 on #4081; with runs
    /// that bridge a silent beat it went on).
    #[test]
    fn speech_after_the_stop_does_not_keep_a_test_going() {
        let fs = 48_000;
        let cfg = crate::synth::SynthConfig {
            duration_s: 40.0,
            snr_db: 18.0,
            ..Default::default()
        };
        let mut sound = crate::synth::generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let mut rng = crate::synth::Rng::new(10);
        let mut speech = vec![0.0f32; 640 * fs];
        let mut at = 0;
        // Voiced and hissed syllables, a short or a long gap after each.
        while at < speech.len() {
            let n = (fs as f64 * (0.08 + 0.2 * rng.next_f64())) as usize;
            let (pitch, gain) = (100.0 + 120.0 * rng.next_f64(), 0.05 + 0.25 * rng.next_f64());
            let hiss = rng.next_f64() < 0.35;
            for (i, v) in speech[at..].iter_mut().take(n).enumerate() {
                let swell = (std::f64::consts::PI * i as f64 / n as f64).sin();
                let turn = std::f64::consts::TAU * pitch * i as f64 / fs as f64;
                let voice = match hiss {
                    true => 2.0 * rng.next_f64() - 1.0,
                    false => (1..20)
                        .map(|h| 0.5 * (turn * h as f64).sin() / h as f64)
                        .sum(),
                };
                *v = (gain * swell * voice) as f32;
            }
            let gap = match rng.next_f64() < 0.15 {
                true => 0.4 + 1.5 * rng.next_f64(),
                false => 0.02 + 0.1 * rng.next_f64(),
            };
            at += n + (fs as f64 * gap) as usize;
        }
        for v in &mut speech {
            *v += (0.003 * rng.normal()) as f32;
        }
        sound.extend(speech);
        for given in [None, Some(28_800)] {
            let mut cfg = crate::live::LiveConfig::default();
            cfg.analysis.bph = given;
            let mut live = crate::live::LiveAnalyzer::new(fs as u32, cfg);
            let (mut rate, mut held) = (TestRate::default(), given);
            let mut ended = None;
            for (i, s) in sound.chunks(2 * fs).enumerate() {
                live.push(s);
                let now = 2.0 * (i + 1) as f64;
                let (_, h) = rate.hold(&mut held, live.bph(), live.beats());
                ended = ended.or(h.stopped(now).then_some((now, h.last_s)));
            }
            let (now, last) = ended.expect("the test ends");
            assert!((last.unwrap() - 40.0).abs() < 1.5, "{given:?}: {last:?}");
            assert!(now < 40.0 + STOP_AFTER_S + 4.0, "{given:?}: {now}");
        }
    }

    /// How far the beats are from a beat apart is the same read as they
    /// come in as in one go: the newest timed again each time, a stretch
    /// dropped, and the oldest dropped (Norm 262 on #4074).
    #[test]
    fn beats_off_their_step_add_up_the_same_a_piece_at_a_time() {
        let window_s = crate::live::LiveConfig::default().window_s;
        for step in [0.125, 1.0 / 6.0, 0.25] {
            let all = beats(0.0, 200.0, 0.125, 1.0);
            let mut h = Hearing::default();
            let mut same = |b: &[Beat], what: &str| {
                let whole = Hearing::default().carried(b, step);
                assert_eq!(h.carried(b, step).off, whole.off, "{what}");
                whole.off
            };
            for now in (2..200).step_by(2).map(f64::from) {
                let mut b = all[..all.partition_point(|b| b.time < now)].to_vec();
                for x in b.iter_mut().filter(|x| x.time > now - window_s) {
                    x.time += 1e-3 * (now + x.time).sin();
                }
                same(&b, "timed again");
            }
            let mut holed = all.clone();
            holed.retain(|b| !(50.0..100.0).contains(&b.time));
            let (off, on) = (same(&all, "all"), same(&holed, "a stretch dropped"));
            assert_ne!(off, on);
            same(&holed[16..], "the oldest dropped");
        }
    }

    /// After a real stop Auto lets go (#1394): the rate stays held and the
    /// test still ends as stopped.
    #[test]
    fn a_real_stop_still_stops_with_the_rate_let_go() {
        let b = beats(0.0, 100.0, 0.125, 1.0);
        let (mut rate, mut held) = (TestRate::default(), None);
        rate.hold(&mut held, Some(28_800), &b);
        let (bph, h) = rate.hold(&mut held, None, &b);
        assert_eq!(bph, Some(28_800));
        assert!(h.stopped(100.0 + STOP_AFTER_S));
    }

    fn beats(from: f64, to: f64, step: f64, quality: f32) -> Vec<Beat> {
        let n = ((to - from) / step).round() as i64;
        (0..n)
            .map(|i| Beat {
                index: i,
                time: from + i as f64 * step,
                quality,
            })
            .collect()
    }

    /// A take of `run_s` of beats at 28,800 bph, each beat a little early
    /// or late (a fixed pseudo-random spread of about ±0.5 ms), so its
    /// rate windows scatter as a watch's do.
    fn jittered(run_s: f64) -> crate::stream::BeatLog {
        let mut log = take_of(run_s, 0.0);
        log.bph = 28_800;
        log.beats = beats(0.0, run_s, 0.125, 1.0)
            .into_iter()
            .map(|mut b| {
                let x = (b.index as f64 * 12.9898).sin() * 43_758.545_3;
                b.time += (x - x.floor() - 0.5) * 1e-3;
                b
            })
            .collect();
        log.duration_s = run_s;
        log
    }

    /// #2543: a test's run and hours come from the take read at the
    /// test's rate, its ending from the take read at its own rate. Here
    /// the take on its own (18,000) hears a run to 15 s, then silence;
    /// read at the test's 28,800 it hears 700 s of the watch.
    #[test]
    fn a_tests_run_is_read_at_its_rate_and_its_stop_checked_at_the_takes() {
        let own = take_of(10.0, 700.0);
        let mut at_rate = jittered(700.0);
        at_rate.duration_s = own.duration_s;
        for live in [Ending::ByHand, Ending::Stopped] {
            let r = of_test(&at_rate, None, &own, None, &[], live, &NONE, "", "DU", true).unwrap();
            assert_eq!(r.ending, live, "the take on its own shows a stop");
            assert_eq!(r.last_beat_s, at_rate.beats.last().unwrap().time);
            assert!(r.pauses.is_empty());
            assert_eq!(r.hours.len(), 1);
            assert_eq!(r.hours[0].bph, Some(28_800));
        }
        // The take on its own still hearing the watch at its end: a live
        // stop is not confirmed, whatever the test's rate hears.
        let ran_on = take_of(700.0, 0.0);
        let r = of_test(
            &at_rate,
            None,
            &ran_on,
            None,
            &[],
            Ending::Stopped,
            &NONE,
            "",
            "DU",
            true,
        )
        .unwrap();
        assert_eq!(r.ending, Ending::StopNotConfirmed);
    }

    /// #4513 (Norm 268): a test's silence runs from the later of its two
    /// readings' last beats, whichever that is, to the last sound, lost
    /// sound not counted. A live stop the take's own beats contradict still
    /// says that the watch ran.
    #[test]
    fn a_tests_silence_runs_from_the_later_last_beat() {
        let of = |at_rate: &_, own: &_, breaks: &[_], live| {
            of_test(
                at_rate, None, own, None, breaks, live, &NONE, "", "DU", true,
            )
            .unwrap()
        };
        // Beats to 605 s and to 305 s, in 705 s of sound.
        let (late, early) = (take_of(600.0, 100.0), take_of(300.0, 400.0));
        for (at_rate, own) in [(&late, &early), (&early, &late)] {
            let r = of(at_rate, own, &[], Ending::ByHand);
            assert!((r.silent_s.unwrap() - 100.2).abs() < 1e-6, "{r:?}");
            assert_eq!(
                r.ending_text(),
                "Stopped by hand, with no beat heard for the last 1 min 40 s"
            );
            let back = Results::from_json(&r.to_json()).unwrap();
            assert_eq!(back.ending_text(), r.ending_text());
        }
        // Sound lost in it is time nobody listened, so it isn't counted.
        let lost = [crate::breaks::Break {
            audio_s: 610.0,
            gap_s: 80.0,
        }];
        let r = of(&late, &late, &lost, Ending::InputFailed);
        assert!((r.silent_s.unwrap() - 100.2).abs() < 1e-6, "{r:?}");
        let to_its_end = take_of(700.0, 0.0);
        let r = of(&early, &to_its_end, &[], Ending::Stopped);
        assert_eq!(r.ending, Ending::StopNotConfirmed);
        assert_eq!(r.ending_text(), "Ended early while the watch still ran");
    }

    /// Beats the take's own reading takes out of the noise after a stop
    /// don't contradict it, and its silence runs from the watch's last beat;
    /// a watch heard again in the quiet does (#4776).
    #[test]
    fn only_beats_outside_the_noise_undo_a_stop_under_it() {
        // The watch to 305 s, and the noise's beats on to 605 s.
        let log = take_of(600.0, 400.0);
        let of = |noise_to: f64| {
            let listened = Heard {
                clear_s: Some(304.8),
                covered: vec![(305.0, noise_to)],
                ..NONE
            };
            let live = Ending::StoppedUnderNoise;
            of_test(&log, None, &log, None, &[], live, &listened, "", "DU", true).unwrap()
        };
        let r = of(610.0);
        assert_eq!(r.ending, Ending::StoppedUnderNoise);
        assert!((r.last_beat_s - 304.8).abs() < 0.2, "{r:?}");
        assert!((r.silent_s.unwrap() - 700.2).abs() < 0.2, "{r:?}");
        let r = of(500.0);
        assert_eq!(r.ending, Ending::StopNotConfirmed);
        assert_eq!(r.last_beat_s, log.beats.last().unwrap().time);
    }

    /// Beats at random times, as a detector finds them in noise, over
    /// `from..to` seconds: the same each run.
    fn noise(from: f64, to: f64) -> Vec<Beat> {
        let mut heard = beats(from, to, 0.2, 1.0);
        for b in &mut heard {
            let x = (b.index as f64 * 12.9898).sin() * 43_758.545_3;
            b.time += (x - x.floor()) * 0.19;
        }
        heard
    }

    /// #4512 (Norm 268's rule): beats found in noise are no run, for a test,
    /// a long take or a test kept in parts. Forty minutes of a watch at
    /// either end keep the whole run up to its last beat, and so do 10 s of
    /// one alone; less is too short to judge.
    #[test]
    fn a_run_needs_an_hour_that_reads_as_a_watchs() {
        let test = |log: &crate::stream::BeatLog| {
            of_test(
                log,
                None,
                log,
                None,
                &[],
                Ending::ByHand,
                &NONE,
                "",
                "DU",
                true,
            )
        };
        let long = |log: &_| from_long_take(log, None, &[], &[], &["DU"], "", true);
        let parts = |log: &_| from_parts(log, None, &[], &[], &["DU"], "");
        let run = LONG_TAKE_S + 1800.0;
        let mut log = take_of(run, 60.0);
        assert!(test(&log).is_some() && long(&log).is_some() && parts(&log).is_some());
        log.beats = noise(5.0, 5.0 + run);
        assert_eq!((test(&log), long(&log), parts(&log)), (None, None, None));
        let mut an_hour = take_of(60.0, 0.0);
        an_hour.beats = noise(5.0, 65.0);
        assert_eq!(test(&an_hour), None);
        // The watch for the first 40 minutes only, then for the last.
        for (a, b) in [(5.0, 2405.0), (run - 2395.0, run + 5.0)] {
            log.beats = [noise(5.0, a), beats(a, b, 0.2, 1.0), noise(b, run + 5.0)].concat();
            let last = heard(&log.beats, 0.2).last_s.unwrap();
            for r in [test(&log), long(&log), parts(&log)] {
                assert_eq!(r.expect("a watch's hour").last_beat_s, last);
            }
        }
        assert!(test(&take_of(11.0, 0.0)).is_some());
        assert_eq!(test(&take_of(9.0, 0.0)), None);
        // One side silent all through, then a watch at half the rate set,
        // with 2 ms of beat error: no figure can be read, but the beats
        // come regularly, so each keeps its run.
        let whole = beats(5.0, 5.0 + run, 0.2, 1.0);
        for apart_s in [0.0, 0.001] {
            log.beats = whole.iter().step_by(2).cloned().collect();
            for b in &mut log.beats {
                b.time += if b.index % 4 == 0 { apart_s } else { -apart_s };
            }
            let last = log.beats.last().unwrap().time;
            for r in [test(&log), long(&log), parts(&log)] {
                let r = r.expect("a watch's beats");
                assert_eq!(r.last_beat_s, last);
                let reasons = r
                    .hours
                    .iter()
                    .map(|h| crate::measure::no_watch_reason_in(&h.caveats));
                let every_second = crate::measure::NoWatchReason::EverySecondBeat;
                assert!(reasons.into_iter().all(|w| w == Some(every_second)));
            }
        }
    }

    /// A take of `run_s` of beats at 18,000 bph from 5 s in, then
    /// `after_s` of silence.
    fn take_of(run_s: f64, after_s: f64) -> crate::stream::BeatLog {
        crate::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s: 5.0 + run_s + after_s,
            bph: 18_000,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats: beats(5.0, 5.0 + run_s, 0.2, 1.0),
            amplitude_windows: vec![],
            clipped_beats: vec![],
            clipped_samples: 0,
            jumps: vec![],
            sided: vec![],
            by_count: vec![],
            snippets: vec![],
            sound_answers: Vec::new(),
        }
    }

    /// A take of six hours or more in one position is read as a run, the
    /// stop found as a test finds it, and says where it came from.
    #[test]
    fn a_long_take_in_one_position_is_read_as_a_run() {
        let run = LONG_TAKE_S + 1800.0;
        let still = take_of(run, 60.0);
        let r = from_long_take(
            &still,
            None,
            &[],
            &[],
            &["DU"],
            "2026-11-01T00:00:00Z",
            true,
        )
        .expect("a long take");
        assert_eq!(r.source, Source::LongTake);
        assert_eq!(r.ending, Ending::TakeEnded);
        assert_eq!(
            r.ending_text(),
            "The take ended, with no beat heard for the last 1 min 00 s"
        );
        assert_eq!(r.position, "DU");
        assert!((r.run_s - (run - 0.2)).abs() < 1e-6, "{}", r.run_s);
        assert_eq!(r.hours.len(), 7, "six whole hours and the half left");
        assert!(r.hours[..6].iter().all(Hour::whole));
        let stopped = take_of(run, STOP_AFTER_S + 1.0);
        let r = from_long_take(&stopped, None, &[], &[], &["DU", "DU"], "", false).unwrap();
        assert_eq!(r.ending, Ending::Stopped);
        assert!(!r.sound_kept);
        // No position listed: the run is still read, its position unnamed.
        assert_eq!(
            from_long_take(&stopped, None, &[], &[], &[], "", true).map(|r| r.position),
            Some(String::new())
        );
    }

    /// A long take read as it is heard counts silence only over sound
    /// listened to: lost sound is no pause on the way, and none of the ten
    /// minutes with no beat that say the watch stopped (#3753).
    #[test]
    fn a_long_take_heard_on_counts_no_lost_sound_as_silence() {
        let run = LONG_TAKE_S + 1800.0;
        // Beats, a gap of `gap_s` a while in, then `after_s` with none.
        let read = |gap_s: f64, after_s: f64, lost: &[(f64, f64)]| {
            let mut log = take_of(run, after_s);
            log.beats
                .retain(|b| !(100.0..100.0 + gap_s).contains(&b.time));
            let r = from_long_take_so_far(&log, None, &[], &[], lost, &["DU"], None).unwrap();
            (r.pauses.len(), r.ending)
        };
        let end = 5.0 + run;
        assert_eq!(read(40.0, 60.0, &[]), (1, Ending::TakeEnded));
        let lost = [(105.0, 135.0), (end, end + 700.0)];
        assert_eq!(read(40.0, 700.0, &lost), (0, Ending::TakeEnded));
        // Ten minutes heard silent after it are a stop.
        let after = 700.0 + STOP_AFTER_S;
        assert_eq!(read(40.0, after - 1.0, &lost), (0, Ending::TakeEnded));
        assert_eq!(read(40.0, after + 1.0, &lost), (0, Ending::Stopped));
    }

    /// A stretch masked by hand says nothing of the watch: over good beats
    /// it is no pause and no stop, in a long take opened, one still heard
    /// and a test kept in its parts. Ten minutes of silence outside it are
    /// a stop still, and sound lost under a mask is left out once (#4379).
    #[test]
    fn a_mask_is_no_pause_and_no_stop() {
        let end = 5.0 + LONG_TAKE_S + 1800.0;
        // Beats to `end`, then `after_s` with none, less those masked.
        let read = |after_s: f64, masked: &[(f64, f64)], lost: &[(f64, f64)]| {
            let mut log = take_of(LONG_TAKE_S + 1800.0, after_s);
            crate::session::mask_log(&mut log, masked);
            let sound = Sound {
                masked,
                ..unmasked(&log, None, &[])
            };
            let read = [
                super::from_long_take(&sound, &[], &["DU"], "", true),
                super::from_long_take_so_far(&Sound { lost, ..sound }, &[], &["DU"], None),
                super::from_parts(&sound, &[], &["DU"], ""),
            ];
            read.map(|r| {
                r.map(|r| (r.pauses.len(), r.ending, r.last_beat_s))
                    .unwrap()
            })
        };
        let ran_to = |last_s: f64, r: [(usize, Ending, f64); 3]| {
            assert!(r.iter().all(|r| r.0 == 0), "{r:?}");
            assert!(r.iter().all(|r| (r.2 - last_s).abs() < 0.3), "{r:?}");
            let on = [
                Ending::TakeEnded,
                Ending::TakeEnded,
                Ending::RecordingFailed,
            ];
            assert_eq!(r.map(|r| r.1), on);
        };
        ran_to(end, read(0.0, &[(1205.0, 1925.0)], &[]));
        ran_to(end - 720.0, read(0.0, &[(end - 720.0, end)], &[]));
        // The stop: 5 min of silence, 12 min masked, and silence again.
        let mask = [(end + 300.0, end + 1020.0)];
        let all = 720.0 + STOP_AFTER_S;
        for lost in [&[][..], &[(end + 400.0, end + 900.0)]] {
            ran_to(end, read(all - 1.0, &mask, lost));
            let stopped = read(all + 1.0, &mask, lost);
            assert_eq!(stopped.map(|r| r.1), [Ending::Stopped; 3]);
        }
    }

    /// A settling's silence counts, as its beats do: 40 s of it with 20 s
    /// of settling inside is one pause (Norm 262 on #4379).
    #[test]
    fn a_settling_in_a_silence_leaves_it_a_pause() {
        let mut log = take_of(LONG_TAKE_S + 1800.0, 60.0);
        log.beats.retain(|b| !(1000.0..1040.0).contains(&b.time));
        let settling = [(1010.0, 1030.0)];
        let read = [
            from_long_take(&log, None, &[], &settling, &["DU"], "", true),
            from_long_take_so_far(&log, None, &[], &settling, &[], &["DU"], None),
            from_parts(&log, None, &[], &settling, &["DU"], ""),
        ];
        assert_eq!(read.map(|r| r.unwrap().pauses.len()), [1; 3]);
    }

    /// A run's length is the time its hours add up to, however its clock
    /// log knows of a break the take lists; one outside the run adds
    /// nothing (#4380).
    #[test]
    fn a_runs_length_is_its_hours_whatever_the_log_says_of_a_break() {
        let sound_s = LONG_TAKE_S + 1800.0;
        let log = take_of(sound_s, 60.0);
        let gap = |audio_s| {
            [crate::breaks::Break {
                audio_s,
                gap_s: 3600.0,
            }]
        };
        // A log with a line each 10 s to `to_s`, `step_s` on from 10,000 s.
        let clock = |to_s: f64, step_s: f64| {
            let lines = (0..).map(|i| f64::from(i) * 10.0);
            let pairs: Vec<(f64, f64)> = (lines.take_while(|t| *t <= to_s))
                .map(|t| (t, 1.79e9 + t + if t >= 10_000.0 { step_s } else { 0.0 }))
                .collect();
            crate::clock::ClockFit::new(&pairs).unwrap()
        };
        let (all, mid) = (log.duration_s, gap(10_000.0));
        for (what, clock, breaks, gap_s) in [
            ("no log", None, mid, 3600.0),
            ("a log that shows it", Some(clock(all, 3600.0)), mid, 3600.0),
            ("a log with no step there", Some(clock(all, 0.0)), mid, 0.0),
            (
                "a log that ended first",
                Some(clock(9_000.0, 0.0)),
                mid,
                3600.0,
            ),
            ("before the first beat", None, gap(2.0), 0.0),
            ("after the last beat", None, gap(all - 30.0), 0.0),
        ] {
            let clock = clock.as_ref();
            for r in [
                from_long_take(&log, clock, &breaks, &[], &["DU"], "", true),
                from_long_take_so_far(&log, clock, &breaks, &[], &[], &["DU"], None),
                from_parts(&log, clock, &breaks, &[], &["DU"], ""),
            ] {
                let r = r.unwrap();
                let hours: f64 = r.hours.iter().map(|h| h.span_s).sum();
                assert!(
                    (r.run_s - hours).abs() < 1e-3,
                    "{what}: {} {hours}",
                    r.run_s
                );
                let run_s = sound_s - 0.2 + gap_s;
                assert!(
                    (r.run_s - run_s).abs() < 1e-3,
                    "{what}: {} {run_s}",
                    r.run_s
                );
            }
        }
    }

    /// The six hours that make a long take's run are of time passed: a
    /// listed break counts, a cut with no time in it doesn't (#4380).
    #[test]
    fn a_long_takes_six_hours_count_a_listed_break() {
        let log = take_of(LONG_TAKE_S - 1800.0, 60.0);
        let read = |gap_s| {
            let breaks = [crate::breaks::Break {
                audio_s: 10_000.0,
                gap_s,
            }];
            from_long_take(&log, None, &breaks, &[], &["DU"], "", true)
        };
        assert!(read(3600.0).is_some() && read(0.0).is_none());
    }

    /// A test kept in parts whose save never finished is read as a test
    /// of any length to its last part: at least as long as heard, the
    /// recording ending there, unless the parts hold the watch's stop by
    /// the rule a test stops by (2c of #1514, Norm).
    #[test]
    fn a_test_kept_in_parts_reads_at_least_to_its_last_part() {
        let run = 3600.0;
        let r = from_parts(&take_of(run, 60.0), None, &[], &[], &["DU"], "").unwrap();
        assert_eq!(r.source, Source::Test);
        assert_eq!(r.ending, Ending::RecordingFailed);
        assert_eq!(r.run_words(), format!("at least {}", run_text(r.run_s)));
        assert!(!r.sound_kept);
        assert_eq!(r.hours.len(), 1);
        let stopped = from_parts(
            &take_of(run, STOP_AFTER_S + 1.0),
            None,
            &[],
            &[],
            &["DU"],
            "",
        );
        assert_eq!(stopped.map(|r| r.ending), Some(Ending::Stopped));
        // A stop not yet wholly heard by the last part isn't one.
        let short = from_parts(
            &take_of(run, STOP_AFTER_S - 1.0),
            None,
            &[],
            &[],
            &["DU"],
            "",
        );
        assert_eq!(short.map(|r| r.ending), Some(Ending::RecordingFailed));
    }

    /// Read as it is heard, a long take's run keeps its hours that had
    /// ended a minute before and measures only the rest, on the same grid:
    /// it is the run read whole.
    #[test]
    fn a_long_take_heard_on_measures_only_its_newest_hours() {
        let cut = [(LONG_TAKE_S + 900.0, LONG_TAKE_S + 960.0)];
        // Every other beat late, `named` first or second.
        let take = |run: f64, named: i64| {
            let mut log = take_of(run, 0.0);
            for b in &mut log.beats {
                b.time += 2e-4 * (b.index % 2) as f64;
                b.index += named;
            }
            log
        };
        let read = |log: &crate::stream::BeatLog, before: Option<&Results>| {
            from_long_take_so_far(log, None, &[], &cut, &[], &["DU"], before).unwrap()
        };
        let (soon, later) = (LONG_TAKE_S + 1800.0, LONG_TAKE_S + 5400.0);
        let before = read(&take(soon, 0), None);
        let whole = read(&take(later, 0), None);
        assert_eq!(read(&take(later, 0), Some(&before)), whole);
        // How many hours are kept: all of them are marked, so one measured
        // again shows. Of six whole hours and half of one more, the last
        // two aren't settled, and the one before them is measured again.
        let kept = |change: fn(&mut Results), named: i64| {
            let mut b = before.clone();
            b.hours.iter_mut().for_each(|h| h.read_s = -1.0);
            change(&mut b);
            let r = read(&take(later, named), Some(&b));
            r.hours.iter().filter(|h| h.read_s == -1.0).count()
        };
        assert_eq!(kept(|_| {}, 0), 4);
        // Its last whole hour just ended: one more again.
        assert_eq!(kept(|b| b.hours[6].span_s = 30.0, 0), 3);
        // One at another beat rate: none kept.
        let slower = |b: &mut Results| b.hours.iter_mut().for_each(|h| h.bph = Some(21_600));
        assert_eq!(kept(slower, 0), 0);
        // On hours placed from another first beat: none kept.
        assert_eq!(kept(|b| b.first_beat_s += 10.0, 0), 0);
        // Tick and Tock named the other way round since: none kept.
        assert_eq!(kept(|_| {}, 1), 0);
        let swapped = read(&take(later, 1), None);
        assert_ne!(swapped.hours[0].beat_error_ms, whole.hours[0].beat_error_ms);
        assert_eq!(read(&take(later, 1), Some(&before)), swapped);
    }

    /// A long take's settling, left out as a mask is
    /// ([`crate::session::with_holes`]), is not read in its first hour, and
    /// the hours still count from the first beat heard (#1233).
    #[test]
    fn a_settling_is_left_out_of_the_first_hour_not_the_run() {
        let take = take_of(LONG_TAKE_S + 1800.0, 60.0);
        let read = |masked: &[(f64, f64)]| {
            from_long_take(&take, None, &[], masked, &["DU"], "", true).unwrap()
        };
        let (whole, settled) = (
            read(&[]),
            read(&crate::session::with_holes(&[], &[(0.0, 125.0)])),
        );
        assert_eq!(settled.first_beat_s, whole.first_beat_s);
        assert_eq!(settled.run_s, whole.run_s);
        assert_eq!(settled.hours.len(), whole.hours.len());
        let lost = whole.hours[0].read_s - settled.hours[0].read_s;
        assert!(lost >= 110.0, "{lost}");
        assert_eq!(settled.hours[1].read_s, whole.hours[1].read_s);
    }

    /// A take shorter than [`LONG_TAKE_S`], or in more than one position,
    /// or with no beat heard, has no run.
    #[test]
    fn a_short_or_moving_take_has_no_run() {
        let short = take_of(LONG_TAKE_S - 60.0, 0.0);
        assert_eq!(
            from_long_take(&short, None, &[], &[], &["DU"], "", true),
            None
        );
        let long = take_of(LONG_TAKE_S + 60.0, 0.0);
        assert!(from_long_take(&long, None, &[], &[], &["DU"], "", true).is_some());
        assert_eq!(
            from_long_take(&long, None, &[], &[], &["DU", "CU"], "", true),
            None
        );
        let mut silent = take_of(LONG_TAKE_S + 60.0, 0.0);
        silent.beats.clear();
        assert_eq!(
            from_long_take(&silent, None, &[], &[], &["DU"], "", true),
            None
        );
    }

    /// An hour read at a rate only guessed: the file names no reason
    /// v1.2.1 would refuse it for, and reads back as it was. A name that
    /// holds the words is left alone (Felix 91 on #4115).
    #[test]
    fn an_hour_at_a_guessed_rate_keeps_the_file_readable_to_v1_2_1() {
        use crate::measure::{Caveat, NoWatchReason};
        let long = take_of(LONG_TAKE_S + 60.0, 0.0);
        let position = r#""reason": "rate_guessed" "rate_guessed": true"#;
        let mut r = from_long_take(&long, None, &[], &[], &["DU"], "", true).unwrap();
        r.position = position.into();
        let reason = NoWatchReason::RateGuessed;
        r.hours[0].caveats = vec![Caveat::NoWatch { reason }];
        let v: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
        let kept = serde_json::json!([{ "code": "no_watch", "rate_guessed": true }]);
        assert_eq!(v["hours"][0]["caveats"], kept);
        assert_eq!(v["position"], position);
        let back = Results::from_json(&r.to_json()).unwrap();
        assert_eq!(back.hours[0].caveats, r.hours[0].caveats);
        assert_eq!(back.position, position);
    }

    /// Every value a run's file can hold is one v1.2.1 knows, or is kept as
    /// one it does: it refuses the whole file over any other (#4368). Read
    /// back, each is as it was.
    #[test]
    fn a_run_holds_no_value_v1_2_1_refuses() {
        use crate::{breaks, clock, confidence, longterm, measure, session};
        // Every value of `T`, as serde lists them in refusing another.
        fn values<T: serde::de::DeserializeOwned>(json: &str) -> Vec<String> {
            let refused = serde_json::from_str::<T>(json).err().expect("refused");
            let refused = refused.to_string();
            let known = refused.split_once("expected ").expect("a list").1;
            known
                .split('`')
                .skip(1)
                .step_by(2)
                .map(Into::into)
                .collect()
        }
        let none = r#""none""#;
        let now = [
            values::<Ending>(none),
            values::<Source>(none),
            values::<session::BeatErrorSource>(none),
            values::<measure::Caveat>(r#"{"code": "none"}"#),
            values::<measure::NoWatchReason>(none),
            values::<measure::DropWhy>(none),
            values::<measure::Counted>(none),
            values::<confidence::Figure>(none),
            values::<breaks::Unlisted>(none),
            values::<clock::Against>(none),
            values::<longterm::NullModel>(none),
        ];
        // The same lists, as v1.2.1's own code gives them.
        let v1_2_1 = [
            "stopped by_hand limit take_ended listening recording_failed input_failed \
             stop_not_confirmed",
            "test long_take",
            "unlock drop",
            "no_watch set_rate_disagrees other_rate_heard off_standard_rate clipped \
             beats_missing lift_unknown coaxial_estimate clock_unknown usb_lines_not_used \
             clock_sources_disagree short_span breaks breaks_unlisted pauses_unseen \
             sides_by_count beat_error_as_size beat_error_from_drop coaxial_beat_error \
             beat_error_unknown_source beat_error_source_readings reading_windows \
             faint_sides_withheld drop_not_apart amplitude_out_of_range masked positions \
             lead_left_out lock_template_kept period_may_be_noise \
             period_search_uncalibrated timing_model_misfit",
            "scatter no_beat_sound too_short skips_places",
            "unlock_not_found unlock_inconsistent sides_disagree",
            "readings windows",
            "rate amplitude beat_error",
            "unreadable entries_skipped not_the_take",
            "clock_log correction",
            "Readings Timing",
        ];
        for (now, then) in now.iter().zip(v1_2_1) {
            let then: Vec<&str> = then.split(' ').collect();
            assert!(then.iter().all(|t| now.iter().any(|n| n == t)), "{then:?}");
            for new in now.iter().filter(|n| !then.contains(&n.as_str())) {
                // `long` alone says the first, and live the second: no hour.
                let never = ["sound_gone", "stops_early"].contains(&new.as_str());
                let value = format!(": \"{new}\"");
                let kept = KEPT_AS.iter().any(|(ours, _)| ours.ends_with(&value));
                assert!(never || kept, "v1.2.1 refuses {new}: add it to KEPT_AS");
            }
        }

        let long = take_of(LONG_TAKE_S + 60.0, 0.0);
        let mut r = from_long_take(&long, None, &[], &[], &["DU"], "", true).unwrap();
        let faint = measure::UnlockTooFaint {
            windows: 74,
            two_sided: 1,
            windows_in_span: 75,
        };
        r.hours[0].caveats = vec![
            measure::Caveat::LiftUnknown,
            measure::Caveat::UnlockTooFaint(faint),
        ];
        for (ending, name, then) in [
            (Ending::PlanEnded, "plan_ended", "take_ended"),
            (
                Ending::StoppedUnderNoise,
                "stopped_under_noise",
                "stop_not_confirmed",
            ),
            (
                Ending::TurnBackFailed,
                "turn_back_failed",
                "stop_not_confirmed",
            ),
        ] {
            r.ending = ending;
            let v: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
            assert_eq!((&v["ending"], &v[name]), (&then.into(), &true.into()));
            let kept = serde_json::json!({
                "code": "reading_windows", "reading": "amplitude", "windows_used": 0,
                "unlock_too_faint": true, "windows": 74, "two_sided": 1, "windows_in_span": 75,
            });
            assert_eq!(v["hours"][0]["caveats"][1], kept);
            // Both read back, as does a file kept before, its values as they are.
            for text in [r.to_json(), serde_json::to_string_pretty(&r).unwrap()] {
                let back = Results::from_json(&text).unwrap();
                assert_eq!(back.ending, ending);
                assert_eq!(back.hours[0].caveats, r.hours[0].caveats);
            }
        }
    }

    /// A test's file is as it was, with no `source`; a long take's run
    /// says it was read from one, and reads back.
    #[test]
    fn only_a_long_take_names_its_source() {
        let long = take_of(LONG_TAKE_S + 60.0, 0.0);
        let mut r = from_long_take(&long, None, &[], &[], &["DU"], "", true).unwrap();
        let v: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
        assert_eq!(v["source"], "long_take");
        assert_eq!(v["ending"], "take_ended");
        let back = Results::from_json(&r.to_json()).unwrap();
        assert_eq!(
            (back.source, back.ending),
            (Source::LongTake, Ending::TakeEnded)
        );
        r.source = Source::Test;
        let v: serde_json::Value = serde_json::from_str(&r.to_json()).unwrap();
        assert!(v.get("source").is_none());
        assert_eq!(Source::Test.text(), None);
        assert_eq!(
            Source::LongTake.text(),
            Some("Read from a long take, not a Power Reserve Test")
        );
        assert_eq!(
            Ending::TakeEnded.text(),
            "The take ended while the watch still ran"
        );
    }

    /// A long take's run read while still being heard is a run so far,
    /// "at least" and never "the take ended"; a stop already found stands.
    #[test]
    fn a_long_take_still_heard_reads_as_a_run_so_far() {
        let long = take_of(LONG_TAKE_S + 60.0, 0.0);
        let r = from_long_take(&long, None, &[], &[], &["DU"], "", true)
            .unwrap()
            .still_listening();
        assert_eq!(r.ending, Ending::Listening);
        assert_eq!(
            r.sentence("DU"),
            format!(
                "Ran at least {} in DU from the take's start. Still listening, no stop \
                 found yet. Read from a long take, not a Power Reserve Test.",
                run_text(r.run_s)
            )
        );
        let stopped = take_of(LONG_TAKE_S + 60.0, STOP_AFTER_S + 60.0);
        let r = from_long_take(&stopped, None, &[], &[], &["DU"], "", true).unwrap();
        assert_eq!(r.ending, Ending::Stopped);
        assert_eq!(r.still_listening().ending, Ending::Stopped);
    }

    /// A long take's run is named a run from the take's start, "at least"
    /// where the take ended first, and never a power reserve; a test's
    /// reads as it did.
    #[test]
    fn only_a_test_names_its_run_a_power_reserve() {
        let long = take_of(LONG_TAKE_S + 60.0, 0.0);
        let mut r = from_long_take(&long, None, &[], &[], &["DU"], "", true).unwrap();
        r.run_s = 65.0 * 3600.0 + 180.0;
        assert_eq!(r.run_words(), "at least 65 h 03 min");
        assert_eq!(r.ran(), "Ran at least 65 h 03 min from the take's start");
        assert_eq!(r.run_label(), "Ran from the take's start");
        assert_eq!(
            r.sentence("DU"),
            "Ran at least 65 h 03 min in DU from the take's start. The take ended while \
             the watch still ran. Read from a long take, not a Power Reserve Test."
        );
        r.ending = Ending::Stopped;
        assert_eq!(
            r.sentence("DU"),
            "Ran 65 h 03 min in DU from the take's start. No beat heard for 10 min. Read \
             from a long take, not a Power Reserve Test."
        );
        r.source = Source::Test;
        assert_eq!(r.ran(), "Ran 65 h 03 min");
        assert_eq!(r.run_label(), "Power reserve");
        assert_eq!(
            r.sentence("DU"),
            "Power reserve 65 h 03 min in DU. No beat heard for 10 min."
        );
        // With its start known, the run names when its last beat was heard.
        r.started_utc = "2026-11-15T07:30:00Z".into();
        let last = r.last_beat_words().unwrap();
        assert_eq!(
            r.sentence("DU"),
            format!("Power reserve 65 h 03 min in DU. No beat heard since {last}.")
        );
        assert_eq!(r.ending_text(), format!("No beat heard since {last}"));
        for surface in [r.sentence("DU"), r.ran()] {
            assert!(!surface.contains("at least"));
        }
        r.source = Source::LongTake;
        assert!(!r.sentence("DU").contains("Power reserve"));
        assert!(!r.ran().contains("Power reserve"));
    }

    #[test]
    fn the_run_ends_at_the_last_beat_before_ten_minutes_of_silence() {
        let step = 0.125;
        let mut b = beats(2.0, 100.0, step, 1.0);
        // A 40 s stop on the way, then the watch runs on to 200 s.
        b.extend(beats(140.0, 200.0, step, 1.0));
        // A lone click and a short burst of noise later: not the watch.
        b.push(Beat {
            index: 0,
            time: 400.0,
            quality: 0.9,
        });
        b.extend(beats(500.0, 500.5, step, 0.9));
        let h = heard(&b, step);
        assert_eq!(h.first_s, Some(2.0));
        let last = 200.0 - step;
        assert!((h.last_s.unwrap() - last).abs() < 1e-9);
        assert_eq!(h.pauses.len(), 1);
        assert!((h.pauses[0].to_s - 140.0).abs() < 1e-9);
        assert!(!h.stopped(last + STOP_AFTER_S - 1.0));
        assert!(h.stopped(last + STOP_AFTER_S));
        assert!(!heard(&[], step).stopped(1e6), "never before a first beat");
    }

    #[test]
    fn a_test_ends_when_the_watch_stops_or_at_the_limit() {
        let step = 0.125;
        let h = heard(&beats(100.0, 200.0, step, 1.0), step);
        let last = h.last_s.unwrap();
        // Begun at 100 s: running, then stopped ten minutes after the last beat.
        assert_eq!(h.ending(last + STOP_AFTER_S - 1.0, 100.0), None);
        assert_eq!(h.ending(last + STOP_AFTER_S, 100.0), Some(Ending::Stopped));
        // Still beating at the limit, counted from when it began.
        let h = heard(&beats(100.0, 300.0, step, 1.0), step);
        let n = 300.0 - step;
        assert_eq!(h.ending(n, n - LIMIT_S + 1.0), None);
        assert_eq!(h.ending(n, n - LIMIT_S), Some(Ending::Limit));
    }

    /// Beats heard a piece at a time read as one pass over them all, cut
    /// anywhere, through runs, poor beats, a stop on the way and noise;
    /// and the hearing starts again on each of the three changes it
    /// checks: the first beat (the oldest dropped, all moved), the last
    /// beat read moved, and a new beat rate (#1892).
    #[test]
    fn beats_heard_a_piece_at_a_time_read_as_one_pass() {
        let step = 0.125;
        let mut b = beats(2.0, 60.0, step, 1.0);
        b.extend(beats(60.0, 62.0, step, 0.3));
        b.extend(beats(100.0, 160.0, step, 1.0));
        b.push(Beat {
            index: 0,
            time: 200.0,
            quality: 0.9,
        });
        b.extend(beats(201.0, 201.5, step, 0.9));
        b.extend(beats(240.0, 260.0, step, 1.0));
        let whole = heard(&b, step);
        assert_eq!(whole.pauses.len(), 2, "{whole:?}");
        for cut in [1, 7, 8, 9, 400, 463, 464, 500, 1000, b.len() - 1] {
            let mut h = Hearing::default();
            let first = h.update(&b[..cut], step);
            assert_eq!(first, heard(&b[..cut], step), "cut at {cut}");
            assert_eq!(h.update(&b, step), whole, "cut at {cut}");
        }
        let mut h = Hearing::default();
        h.update(&b, step);
        assert_eq!(
            h.update(&b[16..], step),
            heard(&b[16..], step),
            "oldest dropped"
        );
        let moved: Vec<Beat> = b
            .iter()
            .map(|x| Beat {
                time: x.time + 0.01,
                ..*x
            })
            .collect();
        assert_eq!(h.update(&moved, step), heard(&moved, step), "read again");
        // Only the last beat read moves, earlier: the run ends there now.
        let mut last_moved = moved.clone();
        last_moved.last_mut().unwrap().time -= 0.05;
        assert_ne!(heard(&last_moved, step), heard(&moved, step));
        assert_eq!(
            h.update(&last_moved, step),
            heard(&last_moved, step),
            "last moved"
        );
        // Beats 0.2 s apart: no run at 0.125 s a beat (each gap over 1.5
        // beats), one run at 0.2 s.
        let slow = beats(0.0, 20.0, 0.2, 1.0);
        let mut h = Hearing::default();
        assert_eq!(h.update(&slow, step), Heard::default());
        assert_ne!(heard(&slow, 0.2), Heard::default());
        assert_eq!(h.update(&slow, 0.2), heard(&slow, 0.2), "a new beat rate");
    }

    /// The analyzer puts its newest beats elsewhere at each pass. The run
    /// is still read right, and the beats settled on are not read again:
    /// a hole put among them goes unseen (#3494).
    #[test]
    fn the_newest_beats_timed_again_do_not_have_the_take_read_again() {
        let step = 0.125;
        let window_s = crate::live::LiveConfig::default().window_s;
        assert!(RETIMED_S > window_s);
        let all = beats(0.0, 200.0, step, 1.0);
        let mut h = Hearing::default();
        let mut now = 2.0;
        while now < 200.0 {
            let mut b = all[..all.partition_point(|b| b.time < now)].to_vec();
            for x in b.iter_mut().filter(|x| x.time > now - window_s) {
                x.time += 1e-3 * now.sin();
            }
            assert_eq!(h.update(&b, step), heard(&b, step), "at {now} s");
            now += 2.0;
        }
        // Old beats turned poor matches where they are: a full read hears
        // a pause there.
        let mut poor = all;
        for b in poor.iter_mut().filter(|b| (50.0..100.0).contains(&b.time)) {
            b.quality = 0.0;
        }
        assert_eq!(heard(&poor, step).pauses.len(), 1);
        assert!(h.update(&poor, step).pauses.is_empty(), "read again");
    }

    /// Beats settled on that are then dropped, as a lock let go drops
    /// them, are seen, at the end or with the first and the last still
    /// there (Vernon 412, Norm 262 on #3672).
    #[test]
    fn settled_beats_dropped_have_the_take_read_again() {
        let step = 0.125;
        let all = beats(0.0, 200.0, step, 1.0);
        let ended = all[..800].to_vec();
        let mut holed = all.clone();
        holed.retain(|b| !(50.0..100.0).contains(&b.time));
        for left in [ended, holed] {
            let mut h = Hearing::default();
            h.update(&all, step);
            assert_ne!(heard(&left, step), heard(&all, step));
            assert_eq!(h.update(&left, step), heard(&left, step));
        }
    }

    #[test]
    fn poor_matches_are_not_heard_and_short_gaps_are_no_stop() {
        let step = 0.2;
        let mut b = beats(0.0, 10.0, step, 1.0);
        b.extend(beats(10.0, 20.0, step, 0.3));
        b.extend(beats(25.0, 30.0, step, 1.0));
        let h = heard(&b, step);
        assert!((h.last_s.unwrap() - (30.0 - step)).abs() < 1e-9);
        assert!(h.pauses.is_empty(), "15 s is under {PAUSE_S} s");
    }

    /// An hour of a run whose unlock is never found gives its beat error
    /// from the drop, as `session` reads the stretch.
    #[test]
    fn an_hour_whose_unlock_is_never_found_gives_the_drops_beat_error() {
        let audio = crate::synth::unlock_unheard(60.0, 0.8);
        let log = crate::stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &crate::stream::StreamConfig::default(),
        );
        let (first, last) = (log.beats[0].time, log.beats[log.beats.len() - 1].time);
        let h = hours(&log, None, &[], &[], first, last);
        let m = crate::session::measure_masked(&log, None, &[], &[], first, last);
        assert_eq!(m.beat_error_unlock_ms, None);
        assert!(m.beat_error_ms.is_some());
        assert_eq!(h[0].beat_error_ms, m.beat_error_ms);
    }

    /// Hours are cut on true time: a listed 30 min pause half an hour in
    /// makes the first hour 30 min of sound, not 60, and every whole hour
    /// spans 3600 s of true time (#642).
    #[test]
    fn hours_are_cut_on_true_time_across_a_pause() {
        let p = 0.125;
        let log = crate::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s: 5400.0,
            bph: 28_800,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats: beats(0.0, 5400.0, p, 1.0),
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        };
        let pause = [crate::breaks::Break {
            audio_s: 1800.0,
            gap_s: 1800.0,
        }];
        let h = hours(&log, None, &pause, &[], 0.0, 5000.0);
        let spans: Vec<f64> = h.iter().map(|x| x.span_s).collect();
        assert_eq!(h.len(), 2, "{spans:?}");
        assert!((h[0].span_s - 3600.0).abs() < 1e-3, "{spans:?}");
        assert!(h[0].whole() && !h[1].whole(), "{spans:?}");
        let total: f64 = spans.iter().sum();
        assert!((total - (5000.0 + 1800.0)).abs() < 1e-3, "{spans:?}");
    }

    /// A run of `duration_s` seconds of beats, every one heard.
    fn steady_log(duration_s: f64) -> crate::stream::BeatLog {
        crate::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s,
            bph: 28_800,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats: beats(0.0, duration_s, 0.125, 1.0),
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        }
    }

    /// A pause that ends inside an hour, or covers whole hours, keeps
    /// every hour on the grid of true hours from the first beat: an hour
    /// wholly inside the pause is kept, reading nothing and with no
    /// figures (#642; the outside review of #876).
    #[test]
    fn hours_keep_the_true_grid_across_a_pause_of_any_length() {
        let log = steady_log(5000.0);
        for (gap_s, want) in [
            (2700.0, vec![3600.0, 3600.0, 500.0]),
            (7200.0, vec![3600.0, 3600.0, 3600.0, 1400.0]),
        ] {
            let pause = [crate::breaks::Break {
                audio_s: 1800.0,
                gap_s,
            }];
            let h = hours(&log, None, &pause, &[], 0.0, 5000.0);
            let spans: Vec<f64> = h.iter().map(|x| x.span_s).collect();
            assert_eq!(spans.len(), want.len(), "gap {gap_s}: {spans:?}");
            for (got, want) in spans.iter().zip(&want) {
                assert!((got - want).abs() < 1e-3, "gap {gap_s}: {spans:?}");
            }
            assert!(h[0].rate_s_per_day.is_some(), "{:?}", h[0]);
            if gap_s > 3600.0 {
                assert_eq!(h[1].read_s, 0.0, "{:?}", h[1]);
                assert_eq!(h[1].rate_s_per_day, None, "{:?}", h[1]);
                assert_eq!(h[1].amplitude_deg, None, "{:?}", h[1]);
            }
        }
    }

    /// A card running fast or slow by a steady amount makes each whole
    /// hour 3600 s of true time, and the run its true length.
    #[test]
    fn hours_are_true_hours_on_a_card_running_fast_or_slow() {
        let log = steady_log(7500.0);
        for ppm in [-50.0, 0.0, 50.0] {
            let clock = crate::clock::ClockFit::fixed(ppm, log.duration_s);
            let h = hours(&log, Some(&clock), &[], &[], 2.375, 7402.375);
            assert_eq!(h.len(), 3, "{ppm}");
            assert!((h[0].span_s - 3600.0).abs() < 1e-3, "{ppm}: {h:?}");
            assert!((h[1].span_s - 3600.0).abs() < 1e-3, "{ppm}: {h:?}");
            let total: f64 = h.iter().map(|x| x.span_s).sum();
            assert!(
                (total - 7400.0 * crate::clock::card_scale(ppm)).abs() < 1e-3,
                "{ppm}"
            );
        }
    }

    /// An hour of a run in one position that lost ten minutes of sound misses
    /// no beat there, and nothing in it is said to be masked (#4796).
    #[test]
    fn sound_lost_in_an_hour_is_no_missing_beats() {
        let mut log = steady_log(3000.0);
        let lost = &[(1000.0, 1600.0)];
        log.beats.retain(|b| !(1000.0..1600.0).contains(&b.time));
        let read = |lost| {
            let sound = Sound {
                lost,
                ..unmasked(&log, None, &[])
            };
            let hours = hours_of_run(&sound, (0.0, 3000.0), 0, &[], None);
            hours[0].caveats.clone()
        };
        use crate::measure::Caveat::{BeatsMissing, Masked};
        let missing = |c: &_| matches!(c, BeatsMissing { .. });
        assert!(read(&[]).iter().any(missing), "beats not found");
        let wrong = |c: &_| matches!(c, BeatsMissing { .. } | Masked { .. });
        assert!(!read(lost).iter().any(wrong), "{:?}", read(lost));
    }

    /// Hours from a later hour on are those same hours of the whole run,
    /// so a chart that keeps its whole hours measures the rest on the
    /// same grid.
    #[test]
    fn hours_from_a_later_hour_are_the_whole_runs() {
        let log = steady_log(9000.0);
        let pause = [crate::breaks::Break {
            audio_s: 1800.0,
            gap_s: 2700.0,
        }];
        let all = hours(&log, None, &pause, &[], 0.0, 9000.0);
        for from in 0..=all.len() as u32 {
            let rest = hours_from(&log, None, &pause, &[], 0.0, 9000.0, from);
            assert_eq!(rest, all[from as usize..], "from hour {from}");
        }
    }

    #[test]
    fn a_run_is_read_hour_by_hour_as_session_reads_a_stretch() {
        use crate::synth::{generate, SynthConfig};
        let cfg = SynthConfig {
            duration_s: 300.0,
            rate_s_per_day: 6.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 250.0, |_| 0.0);
        let log = crate::stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &crate::stream::StreamConfig::default(),
        );
        let first = log.beats[0].time;
        let last = log.beats[log.beats.len() - 1].time;
        // A short run, one part hour, read as the stretch is measured,
        // with a mask leaving its bins out.
        let h = hours(&log, None, &[], &[(150.0, 170.0)], first, last);
        assert_eq!(h.len(), 1, "a run under an hour is one part hour");
        let m = crate::session::measure_masked(&log, None, &[], &[(150.0, 170.0)], first, last);
        assert_eq!(h[0].rate_s_per_day, m.rate_s_per_day);
        assert_eq!(h[0].amplitude_deg, m.amplitude_deg);
        assert!((h[0].rate_s_per_day.unwrap() - 6.0).abs() < 1.0, "{h:?}");
        assert!((h[0].span_s - (last - first)).abs() < 1e-9);
        // The masked 20 s and the bins it touches are not read.
        assert!(h[0].read_s <= h[0].span_s - 20.0, "{h:?}");
        assert!(h[0].read_s >= h[0].span_s - 50.0, "{h:?}");
    }

    /// Each hour carries the ± its stretch's measurement gives, the same
    /// standard errors a reading of that stretch carries (#1729), and an
    /// hour saved before them reads back without one.
    #[test]
    fn each_hour_carries_the_plus_minus_its_stretch_gives() {
        use crate::synth::{generate, SynthConfig};
        let cfg = SynthConfig {
            duration_s: 300.0,
            rate_s_per_day: 6.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 250.0, |_| 0.2);
        let log = crate::stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &crate::stream::StreamConfig::default(),
        );
        let first = log.beats[0].time;
        let last = log.beats[log.beats.len() - 1].time;
        let h = hours(&log, None, &[], &[], first, last);
        let m = crate::session::measure_masked(&log, None, &[], &[], first, last);
        let c = m.confidence.expect("a five-minute stretch has a ±");
        assert_eq!(h[0].rate_se, c.rate.se);
        assert_eq!(h[0].amplitude_se, c.amplitude.se);
        assert_eq!(h[0].beat_error_se, c.beat_error.se);
        assert!(
            h[0].rate_se.is_some() && h[0].amplitude_se.is_some(),
            "{h:?}"
        );
        let json = serde_json::to_string(&h[0]).unwrap();
        assert!(json.contains("\"rate_se\""), "{json}");
        let old = json
            .split(',')
            .filter(|f| !f.contains("_se\""))
            .collect::<Vec<_>>()
            .join(",");
        let back: Hour = serde_json::from_str(&old).unwrap();
        assert_eq!(back.rate_se, None);
        assert_eq!(back.rate_s_per_day, h[0].rate_s_per_day);
    }

    /// A last part hour too short for its own ± borrows the noise of the
    /// take around it, as any short stretch does (#1470); one too short
    /// for even that has none. Either way it is the stretch's own ±.
    #[test]
    fn a_short_last_hour_borrows_its_plus_minus_or_has_none() {
        for (tail_s, has) in [(120.0, true), (30.0, false)] {
            let log = jittered(3600.0 + tail_s);
            let last = log.duration_s - 0.2;
            let h = hours(&log, None, &[], &[], 0.0, last);
            assert_eq!(h.len(), 2, "{tail_s} s");
            // The hour starts where the grid's true hour falls in the audio.
            let a = crate::clean::Cuts::new(None, &[], &[]).audio_time(3600.0, 0.0, last);
            let m = crate::session::measure_masked(&log, None, &[], &[], a, last);
            assert!(h[1].rate_s_per_day.is_some(), "{tail_s} s");
            assert_eq!(h[1].rate_se, m.confidence.and_then(|c| c.rate.se));
            assert_eq!(h[1].rate_se.is_some(), has, "{tail_s} s: {:?}", h[1]);
            assert!(h[0].rate_se.is_some(), "a whole hour has its own ±");
        }
    }

    #[test]
    fn results_keep_true_time_and_read_back() {
        let h = Heard {
            first_s: Some(10.0),
            last_s: Some(10.0 + 166_320.0),
            one_side: false,
            pauses: vec![],
            lost: Vec::new(),
            covered: Vec::new(),
            clear_s: None,
            hidden: Vec::new(),
        };
        let r = Results::of(
            &h,
            Ending::Stopped,
            "2026-10-22T09:15:00Z",
            "DU",
            false,
            |s| s * (1.0 + 10e-6),
        )
        .unwrap();
        assert!((r.run_s - 166_320.0 * 1.00001).abs() < 1e-6);
        assert_eq!(run_text(166_320.0), "46 h 12 min");
        assert_eq!(Results::from_json(&r.to_json()).unwrap(), r);
        assert!(r.to_json().contains("\"ending\": \"stopped\""));
        assert!(Results::of(&heard(&[], 0.2), Ending::ByHand, "", "DU", true, |s| s).is_none());
    }

    /// A write whose rename fails leaves no temporary file in the folder,
    /// so a retried write never piles them up (Felix on #2660).
    #[test]
    fn a_failed_write_leaves_no_temporary_file() {
        let h = Heard {
            first_s: Some(10.0),
            last_s: Some(4000.0),
            one_side: false,
            pauses: vec![],
            lost: Vec::new(),
            covered: Vec::new(),
            clear_s: None,
            hidden: Vec::new(),
        };
        let r = Results::of(
            &h,
            Ending::ByHand,
            "2026-10-22T09:15:00Z",
            "DU",
            true,
            |s| s,
        )
        .unwrap();
        let dir = std::env::temp_dir().join(format!("tg-reserve-write-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // A folder in the file's place, not empty, refuses the rename.
        std::fs::create_dir_all(dir.join(FILE).join("held")).unwrap();
        for _ in 0..2 {
            assert!(write(&dir, &r).is_err());
        }
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, [FILE]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A run under a minute reads its seconds, under an hour its minutes
    /// and seconds, never a minute short; an hour or more, hours and
    /// minutes.
    #[test]
    fn a_short_run_reads_its_seconds() {
        assert_eq!(run_text(112.4), "1 min 52 s");
        assert_eq!(run_text(59.0), "59 s");
        assert_eq!(run_text(13.7), "13 s");
        assert_eq!(run_text(3600.0), "1 h 00 min");
        assert_eq!(run_text(166_320.0), "46 h 12 min");
    }

    /// Whole seconds are counted down, as the words count them, and an
    /// hour is whole within a second of 3600 s.
    #[test]
    fn whole_seconds_and_whole_hours() {
        assert_eq!(whole_s(113.6), 113.0);
        assert_eq!(whole_s(-2.0), 0.0);
        let hour = |span_s| Hour {
            hour: 0,
            start_s: None,
            mean_of: None,
            span_s,
            rate_s_per_day: None,
            amplitude_deg: None,
            beat_error_ms: None,
            beat_error_source: None,
            rate_se: None,
            amplitude_se: None,
            beat_error_se: None,
            temperature_c: None,
            caveats: Vec::new(),
            read_s: 0.0,
            bph: Some(28_800),
        };
        assert!(hour(3600.0).whole());
        assert!(hour(3599.4).whole());
        assert!(!hour(3598.0).whole());
        // The span an hour of a 23 h run was kept with.
        assert!(hour(3_599.999_999_999_992_7).full());
        assert!(!hour(3599.4).full());
    }

    /// An hour's share read is between none and the whole hour, and an
    /// hour whose figures can't be an hour's has none to give.
    #[test]
    fn an_hours_share_read_is_between_none_and_all() {
        let hour = |span_s: f64, read_s: f64| Hour {
            hour: 0,
            start_s: None,
            mean_of: None,
            span_s,
            rate_s_per_day: None,
            amplitude_deg: None,
            beat_error_ms: None,
            beat_error_source: None,
            rate_se: None,
            amplitude_se: None,
            beat_error_se: None,
            temperature_c: None,
            caveats: Vec::new(),
            read_s,
            bph: Some(28_800),
        };
        assert_eq!(hour(3600.0, 3500.0).read_share(), Some(3500.0 / 3600.0));
        // Within a second of the hour: the whole of it.
        assert_eq!(hour(3600.0, 3600.5).read_share(), Some(1.0));
        // Past the second's slack: none.
        assert_eq!(hour(3600.0, 3602.0).read_share(), None);
        assert_eq!(hour(1800.0, 3500.0).read_share(), None);
        assert_eq!(hour(3600.0, -10.0).read_share(), None);
        assert_eq!(hour(0.0, 10.0).read_share(), None);
    }

    /// Stop With No Beat (#1934): the one silence rule with its length
    /// given. At the Power Reserve Test's own length it stops exactly
    /// where [`Heard::stopped`] does, a second sooner not at all; a longer
    /// one waits for its own; never before a first beat.
    #[test]
    fn the_silence_rule_takes_its_length() {
        let step = 0.2;
        let h = heard(&beats(0.0, 120.0, step, 1.0), step);
        let t = h.last_s.unwrap();
        let ten = f64::from(NO_BEAT_STOP_DEFAULT_MIN) * 60.0;
        assert_eq!(ten, STOP_AFTER_S);
        assert!(!h.stopped_after(t + ten - 1.0, ten, None));
        assert!(h.stopped_after(t + ten, ten, None));
        assert_eq!(h.stopped_after(t + ten, ten, None), h.stopped(t + ten));
        assert_eq!(
            h.stopped_after(t + ten - 1.0, ten, None),
            h.stopped(t + ten - 1.0)
        );
        let hour = 3600.0;
        assert!(!h.stopped_after(t + hour - 1.0, hour, None));
        assert!(h.stopped_after(t + hour, hour, None));
        // A pause of 15 min from t + 60, resumed at t + 960 of the audio
        // clock: the silence counts from the Resume.
        let resumed = Some(t + 960.0);
        assert!(!h.stopped_after(t + 961.0, ten, resumed));
        assert!(!h.stopped_after(t + 960.0 + ten - 1.0, ten, resumed));
        assert!(h.stopped_after(t + 960.0 + ten, ten, resumed));
        // A Resume before the last beat changes nothing: the silence still
        // counts from the last beat, never from the Resume.
        assert!(h.stopped_after(t + ten, ten, Some(t - 30.0)));
        assert!(!h.stopped_after(t + ten - 1.0, ten, Some(t - 300.0)));
        // 15 min of sound with no beat from the start: listening goes on.
        assert!(!heard(&[], step).stopped_after(900.0, ten, None));
        assert!(!heard(&[], step).stopped_after(1e6, ten, resumed));
    }

    /// Stop With No Beat's minutes: 10 to begin with, the Power Reserve
    /// Test's own, kept from 10 to 60 (#1934).
    #[test]
    fn the_no_beat_stop_is_kept_from_ten_to_sixty_minutes() {
        assert_eq!(NO_BEAT_STOP_DEFAULT_MIN, 10);
        assert_eq!(NO_BEAT_STOP_MIN, 10..=60);
        assert_eq!(no_beat_stop_min(5), 10);
        assert_eq!(no_beat_stop_min(0), 10);
        assert_eq!(no_beat_stop_min(10), 10);
        assert_eq!(no_beat_stop_min(25), 25);
        assert_eq!(no_beat_stop_min(60), 60);
        assert_eq!(no_beat_stop_min(90), 60);
    }

    /// What the status bar says as Stop With No Beat stops a take: the
    /// Power Reserve Test's ending words, whole (#1934).
    #[test]
    fn a_no_beat_stop_says_when_the_last_beat_was_heard() {
        assert_eq!(
            no_beat_stop_text(Some("4 Dec 22:42"), 10),
            "Stopped listening. No beat heard since 4 Dec 22:42."
        );
        assert_eq!(
            no_beat_stop_text(None, 25),
            "Stopped listening. No beat heard for 25 min."
        );
        let now = crate::full_wind::unix_of_utc("2026-12-04T22:52:30Z").unwrap();
        assert_eq!(
            ago_words(now, 600.0),
            minute_words(now - 600.0, &chrono::Local)
        );
        let utc = chrono::FixedOffset::east_opt(0).unwrap();
        assert_eq!(minute_words(now - 600.0, &utc).unwrap(), "4 Dec 22:42");
    }

    /// A take of six hours or more that Stop With No Beat ended at its
    /// least (#1934) keeps that much silence after its last beat, so it
    /// reads as a run no beat ended, naming the last beat, never as one
    /// the take ended while the watch still ran.
    #[test]
    fn a_long_take_stopped_with_no_beat_reads_as_no_beat_heard() {
        let least = f64::from(*NO_BEAT_STOP_MIN.start()) * 60.0;
        let log = take_of(LONG_TAKE_S + 60.0, least);
        let r = from_long_take(&log, None, &[], &[], &["DU"], "2026-12-04T00:00:00Z", true)
            .expect("a long take");
        assert_eq!(r.ending, Ending::Stopped);
        assert!(
            r.ending_text().starts_with("No beat heard since "),
            "{}",
            r.ending_text()
        );
    }
}
