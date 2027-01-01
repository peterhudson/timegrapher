//! The Power Reserve Test: the watch wound fully, set on the stand in one
//! position, and listened to until it stops. The app finds the stop
//! (core [`power_reserve`]: the last beat heard before ten minutes with
//! none), keeps the take in the watch's history with the run's results
//! beside it in `power-reserve.json`, and shows the run time. No verdict
//! is given.
//!
//! While it runs the computer is kept awake, the sound is kept, and the
//! position can't change and the listening can't pause: a run is one
//! position from wind to stop.

use crate::app::Position;
use crate::hour_steps;
use crate::theme;
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use timegrapher_core::be_angle;
use timegrapher_core::beats::Beat;
use timegrapher_core::confidence::Figure;
use timegrapher_core::figure_text::{base_digits, figure, fixed_text, true_minus};
use timegrapher_core::library::length_text;
use timegrapher_core::position_names::PositionNames;
use timegrapher_core::power_reserve::{self, warmth, Ending, Heard, Results};
use timegrapher_core::recorder::STORED_BITS;
use timegrapher_core::session::beat_error_source_label;
use timegrapher_core::steadiness::SeriesKind;

/// Bytes of sound written an hour at `sample_rate`, one channel, as the
/// recorder keeps it: at [`STORED_BITS`] whatever the microphone gives.
pub fn bytes_per_hour(sample_rate: u32) -> u64 {
    u64::from(sample_rate) * u64::from(STORED_BITS.div_ceil(8)) * 3600
}

/// The sound a run of [`power_reserve::LIMIT_S`] could write at most.
pub fn bytes_needed(sample_rate: u32) -> u64 {
    bytes_per_hour(sample_rate) * (power_reserve::LIMIT_S / 3600.0) as u64
}

/// Bytes free to this user on the disk holding `dir` (core's one source).
pub use timegrapher_core::library::free_bytes;

/// A size in GB, one decimal: "17.3 GB".
pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// Beats a run keeps, from its first to its limit at 43,200 bph, the
/// fastest beat rate, so its start and its hours are read from every beat
/// of it, not only the day the Bench keeps (about 80 MB at most).
pub const RUN_BEATS_KEPT: usize =
    (power_reserve::LIMIT_S as usize + power_reserve::STOP_AFTER_S as usize) * 12;

/// Where a cycled run's watch is after a turn that failed part way: in
/// no position the cycle names (Hugh 167 on #3114).
const CYCLE_LOST: &str = "no named position, where the stand stopped turning it";

/// What an ended run was read on, to read it again where that changes
/// (#4058): the settings on show and the stretches masked by hand.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadOn {
    pub lift_deg: f64,
    pub bph: Option<u32>,
    pub escapement: timegrapher_core::escapement::Escapement,
    pub masked: Vec<(f64, f64)>,
    /// The clock error its rates are corrected by, ppm fast; none on the
    /// sound card's own clock.
    pub clock_ppm: Option<f64>,
}

impl ReadOn {
    /// What the run's file says of it.
    pub fn read_at(&self) -> power_reserve::ReadAt {
        power_reserve::ReadAt {
            lift_deg: self.lift_deg,
            escapement: self.escapement,
            masked: self.masked.clone(),
        }
    }
}

/// A test under way or finished.
#[derive(Debug, Clone)]
pub struct Test {
    pub position: Position,
    /// Keep the sound in the take, or keep its analysis only.
    pub keep_sound: bool,
    /// When it started, UTC, RFC 3339.
    pub started_utc: String,
    /// The session's audio seconds when it started: beats before don't
    /// count.
    pub began_s: f64,
    /// The beats heard since.
    pub heard: Heard,
    /// Reads the beats since it began, each only once (#1892).
    hearing: power_reserve::Hearing,
    /// A beat was heard in it at some time, though another beat rate picked
    /// since has its beats heard afresh, none yet (Vernon 412 on #4696).
    beat_heard: bool,
    /// Picks the rates it reads at ([`Test::bph`], [`Test::run_beat_s`]).
    rate: power_reserve::TestRate,
    /// The session's audio seconds when last looked at.
    pub now_s: f64,
    /// How it ended, once it has.
    pub ending: Option<Ending>,
    /// Its results, once it has ended and the stop was found.
    pub results: Option<Results>,
    /// What they were read on; none yet for an opened take's.
    pub read_on: Option<ReadOn>,
    /// What the hours an opened take keeps were read on.
    pub kept_on: Option<ReadOn>,
    /// Sound is gone from the opened take, so they can't be read again
    /// (core `recorder::sound_gone_at_s`, #4254).
    pub off_sound: bool,
    /// Their hours were left out on opening, to be read again (#4289, #4342).
    pub hours_due: bool,
    /// Read again and not yet in its take.
    pub owed: bool,
    /// So read at another beat rate: a run its take doesn't have.
    pub new_run: bool,
    /// The beat rate the run in its take was read at, once one was written
    /// there or none was found to write (#4498).
    pub take_bph: Option<Option<u32>>,
    /// While it runs, its hours so far, the newest still filling.
    pub so_far: Vec<power_reserve::Hour>,
    /// What those hours were read at, one for them all (#4344).
    pub so_far_at: Option<power_reserve::ReadAt>,
    /// How many of those hours no later round can change, for a run
    /// turned through several positions
    /// ([`power_reserve::rounds::Rounds::settled`]).
    pub settled: Option<u32>,
    /// The take it was saved as.
    pub saved: Option<PathBuf>,
    /// Its take is being written.
    pub saving: bool,
    /// Its results not yet written into its take after its recording
    /// failed (the disk full, say): the take, and when the write last
    /// failed, tried again a minute later (#1380).
    pub unwritten: Option<(PathBuf, std::time::Instant)>,
    /// The beat rate its hours are read at, as
    /// [`power_reserve::TestRate::hold`] holds it from the session's locks
    /// ([`Test::hold_bph`]), after an automatic rate lets go (#1394) or
    /// locks on noise (#1617, #2496) too. Its stop is read at
    /// [`Test::run_beat_s`].
    pub bph: Option<u32>,
    /// Its take's hours since full wind at its start, fixed when it
    /// began: a stop found later lets the watch's wind go, never the
    /// take's (#2001).
    pub wind_h: Option<f64>,
    /// A plan Cycle's true seconds from the plan's wind to its first beat,
    /// once that beat is heard, so the run so far counts from the wind
    /// as its results will ([`power_reserve::reserve_s`], #3272). 0
    /// outside a plan.
    pub wind_s: f64,
    /// A run the station's stand turns through several positions (#3062,
    /// pick 2A): the cycle and where it has been, kept into its results
    /// as it ends ([`power_reserve::cycle`]). None for a run in one
    /// position.
    pub cycle: Option<power_reserve::cycle::Cycle>,
    /// A cycled run waiting for the stand to turn the watch to its first
    /// position, where the run begins: that position.
    pub first_turn: Option<Position>,
    /// The positions this run turns through, as it began: the pane's
    /// menu or a plan step's own. What the greyed menu shows while it
    /// runs (#3282).
    pub positions: Option<timegrapher_core::plan::RunDownPositions>,
}

impl Test {
    pub fn new(position: Position, keep_sound: bool, started_utc: String, began_s: f64) -> Test {
        Test {
            position,
            keep_sound,
            started_utc,
            began_s,
            heard: power_reserve::heard(&[], 1.0),
            hearing: power_reserve::Hearing::default(),
            beat_heard: false,
            rate: power_reserve::TestRate::default(),
            now_s: began_s,
            ending: None,
            results: None,
            read_on: None,
            kept_on: None,
            off_sound: false,
            hours_due: false,
            owed: false,
            new_run: false,
            take_bph: None,
            so_far: Vec::new(),
            so_far_at: None,
            settled: None,
            saved: None,
            saving: false,
            unwritten: None,
            bph: None,
            wind_h: None,
            wind_s: 0.0,
            cycle: None,
            first_turn: None,
            positions: None,
        }
    }

    pub fn running(&self) -> bool {
        self.ending.is_none()
    }

    /// Read the session's `beats` up to `now_s` at `beat_s` seconds a
    /// beat: how it ended, when it just has (the watch stopped, or the
    /// time limit).
    pub fn update(&mut self, beats: &[Beat], beat_s: f64, now_s: f64) -> Option<Ending> {
        if !self.running() {
            return None;
        }
        let from = beats.partition_point(|b| b.time < self.began_s);
        self.heard = self.hearing.listening(&beats[from..], beat_s);
        self.beat_heard |= self.heard.last_s.is_some();
        self.now_s = now_s;
        let ending = self.heard.ending(now_s, self.began_s)?;
        self.heard.end(ending);
        self.ending = Some(ending);
        Some(ending)
    }

    /// Whether, as a plan's Cycle, it stops its plan as no beat was heard in
    /// it, its time `over` or not ([`power_reserve::Heard::unheard`]).
    pub fn unheard(&self, over: bool) -> bool {
        self.running() && !self.beat_heard && self.heard.unheard(self.now_s, self.began_s, over)
    }

    /// The session's clock has no sound in the stretches `lost`: read as no
    /// silence from the next [`Test::update`] on (#3729).
    pub fn without(&mut self, lost: &[(f64, f64)]) {
        self.hearing.without(lost);
    }

    /// The sound the beats are heard over
    /// ([`timegrapher_core::live::LiveAnalyzer::floors`]), told before the
    /// next [`Test::hold_bph`] and [`Test::update`] (#4750).
    pub fn over(&mut self, floors: &std::sync::Arc<Vec<f32>>) {
        self.rate.over(floors);
        self.hearing.over(floors);
    }

    /// The rate it reads at ([`Test::bph`]), with the session's `beats`
    /// heard so far and its lock now `lock`.
    pub fn hold_bph(&mut self, beats: &[Beat], lock: Option<u32>) -> Option<u32> {
        let from = beats.partition_point(|b| b.time < self.began_s);
        self.rate.hold(&mut self.bph, lock, &beats[from..]).0
    }

    /// One beat, seconds, at the rate its runs are read at
    /// ([`power_reserve::TestRate::run_bph`]): what [`Test::update`] takes.
    pub fn run_beat_s(&self) -> f64 {
        power_reserve::beat_s(self.rate.run_bph().or(self.bph))
    }

    /// The ended run's beats at another beat rate, `bph`, in the session's
    /// `beats` with no sound in the stretches `lost`: its results are then
    /// those of [`Test::finish`] again.
    pub fn read_at(&mut self, beats: &[Beat], bph: Option<u32>, lost: &[(f64, f64)]) {
        self.bph = bph;
        self.hearing = power_reserve::Hearing::default();
        self.hearing.without(lost);
        let from = beats.partition_point(|b| b.time < self.began_s);
        let beat_s = power_reserve::beat_s(bph);
        self.heard = (self.hearing).as_listened(&beats[from..], beat_s, &self.heard, self.ending);
    }

    /// End it by hand.
    pub fn stop(&mut self) {
        if self.running() {
            self.ending = Some(Ending::ByHand);
        }
    }

    /// Its results, with `to_true` mapping audio seconds to true seconds:
    /// `None` until it ends, or when no beat was heard. Its ending is
    /// checked against its run by the rule every surface writes a test's
    /// results with ([`power_reserve::confirmed`], #2502).
    pub fn finish(&mut self, to_true: impl Fn(f64) -> f64) -> Option<&Results> {
        let ending = power_reserve::confirmed(self.ending?, &self.heard, self.now_s);
        self.ending = Some(ending);
        self.results = self.results_as(ending, self.cycle.as_ref(), to_true);
        self.results.as_ref()
    }

    /// A running test's results so far, as a crash now would leave it
    /// (#3483) and as a save now has it (#4191): ended [`Ending::RecordingFailed`], at least as long as
    /// heard, as core ends a test whose save never finished
    /// ([`power_reserve::from_parts`]), with its hours so far. A turn
    /// under way since `turning_from` ends the visit it left. `None` before
    /// its first beat.
    pub fn run_so_far(
        &self,
        turning_from: Option<f64>,
        to_true: impl Fn(f64) -> f64,
    ) -> Option<Results> {
        let mut cycle = self.cycle.clone();
        if let Some(c) = &mut cycle {
            if let Some(from) = turning_from {
                c.lost(from);
            }
            c.lost_at(self.now_s);
        }
        let mut r = self.results_as(Ending::RecordingFailed, cycle.as_ref(), to_true)?;
        r.keep_hours(self.so_far.clone());
        r.read_at = self.so_far_at.clone().filter(|_| !r.hours.is_empty());
        r.wind_s = self.wind_s;
        Some(r)
    }

    /// Its results ended `ending`. A cycled run names every position it
    /// was in, each pause's and the stop's (core's record).
    fn results_as(
        &self,
        ending: Ending,
        cycle: Option<&power_reserve::cycle::Cycle>,
        to_true: impl Fn(f64) -> f64,
    ) -> Option<Results> {
        let mut r = Results::of(
            &self.heard,
            ending,
            &self.started_utc,
            self.position.code(),
            self.keep_sound,
            to_true,
        )?;
        r.silent_s = self.heard.silent_s(self.now_s);
        r.noise_s = (ending == Ending::StoppedUnderNoise).then(|| self.heard.noise_s());
        if let Some(c) = cycle {
            c.keep(&mut r);
            (r.cycle.iter_mut()).for_each(|c| c.hidden = self.heard.hidden.clone());
        }
        Some(r)
    }

    /// How many of its hours so far are kept, the rest measured again:
    /// those settled, or in one position the full ones
    /// ([`power_reserve::Hour::full`]).
    pub fn settled_hours(&self) -> u32 {
        let full = || self.so_far.iter().take_while(|h| h.full()).count() as u32;
        self.settled.unwrap_or_else(full)
    }

    /// [`Test::settled_hours`], none where they were read at another lift
    /// angle or escapement, or with other masks, than `now`.
    pub fn settled_at(&self, now: &power_reserve::ReadAt) -> u32 {
        match self.so_far_at.as_ref() == Some(now) {
            true => self.settled_hours(),
            false => 0,
        }
    }

    /// The hours so far are read again: its first `kept` stay, `fresh`
    /// follow, and `settled` of them are, read at `at`.
    pub fn hours_read(
        &mut self,
        kept: u32,
        fresh: Vec<power_reserve::Hour>,
        settled: Option<u32>,
        at: power_reserve::ReadAt,
    ) {
        self.so_far.truncate(kept as usize);
        self.so_far.extend(fresh);
        self.settled = settled;
        self.so_far_at = Some(at);
    }

    /// The visit that began at audio second `from` is left out: the hours
    /// it fell in go, to be measured again without it. In a run through
    /// several positions those settled stay, as no closed round holds it;
    /// in one position, those that end an hour or more before it, as the
    /// grid is of true hours.
    pub fn visit_left_out(&mut self, from: f64) {
        let before = (from - self.heard.first_s.unwrap_or(from)) / 3600.0 - 1.0;
        let kept = self.settled.unwrap_or(before.max(0.0) as u32);
        self.so_far.truncate(kept as usize);
    }

    /// How many positions each of its hours is the mean of; none for a
    /// run in one position.
    fn mean_over(&self) -> Option<usize> {
        match &self.results {
            Some(r) => r.mean_over(),
            None => self.cycle.as_ref()?.several(),
        }
    }

    /// The silences inside the run: its results' once it has them, as an
    /// opened run has nothing heard (#4429).
    fn pauses(&self) -> &[power_reserve::Pause] {
        (self.results.as_ref()).map_or(&self.heard.pauses, |r| &r.pauses)
    }

    /// The run it keeps if it ends now, in audio seconds: from the first
    /// beat heard to the last. `None` with no beat heard at its
    /// beat rate, which is no run.
    pub fn run_kept_s(&self) -> Option<f64> {
        Some(self.heard.last_s? - self.heard.first_s?)
    }

    /// Seconds from the first beat heard to now, or to the last beat once
    /// ended, in audio seconds.
    pub fn run_so_far_s(&self) -> f64 {
        match (self.heard.first_s, self.run_kept_s()) {
            (_, Some(run)) if !self.running() => run,
            (Some(a), _) => (self.now_s - a).max(0.0),
            _ => 0.0,
        }
    }
}

/// The Power Reserve pane: before a run, one line of what to do; then
/// the run in a title line (#1528), a grey chip when it is read from a
/// long take, and the hour charts and table, which take the rest of the
/// pane and scroll in it, with the Info panel ("i") beside them when
/// `info`. `card` is the position card's title as drawn, `watch` the
/// watch the take is kept in (none: Unsorted), and `ready` whether a run
/// is set up, waiting for Start Test on the Listen card.
#[cfg(test)]
pub fn pane(
    ui: &mut egui::Ui,
    test: Option<&Test>,
    free: Option<(u64, u64)>,
    (card, watch): (&str, &str),
    ready: bool,
    (info, shown): (bool, Shown),
) {
    let set_up = set_up_words(card, None);
    pane_first(ui, test, free, watch, (ready, &set_up), (info, shown, true));
}

/// [`pane`], `set_up` the line before a run: [`set_up_words`], or why the
/// run set up can't start; `hide` whether the charts leave outlying hours
/// off their scale (#4520).
pub fn pane_first(
    ui: &mut egui::Ui,
    test: Option<&Test>,
    free: Option<(u64, u64)>,
    watch: &str,
    (ready, set_up): (bool, &str),
    (info, shown, hide): (bool, Shown, bool),
) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let Some(t) = test else {
        before_line(ui, free, set_up, ready);
        return;
    };
    let pal = theme::pal(ui);
    // While it runs one line, its height fixed, so nothing under it moves
    // as it changes; ended, whole, on two where the pane is narrow.
    let line = egui::Label::new(theme::caption(&run_title(t)).color(pal.text));
    ui.add(if t.running() {
        line.truncate()
    } else {
        line.wrap()
    });
    if let Some(chip) = t.results.as_ref().and_then(|r| r.source.chip()) {
        let full = t.results.as_ref().and_then(|r| r.source.text());
        let why: Vec<String> = full.map(|w| format!("{w}.")).into_iter().collect();
        theme::chip(ui, chip, chip, &why, ui.available_width());
    }
    let hours: &[power_reserve::Hour] = if t.running() {
        &t.so_far
    } else {
        t.results.as_ref().map_or(&[], |r| &r.hours)
    };
    theme::with_info(
        ui,
        info,
        egui::Id::new("reserve info"),
        // In the position names chosen (#1994).
        |ui, h| {
            let names = crate::app::position::names(ui.ctx());
            let lines: Vec<String> = info_lines_in(t, watch, hours, names)
                .iter()
                .map(|l| names.rename(l))
                .collect();
            info_panel(ui, &lines, h)
        },
        |ui| {
            if !hours.is_empty() {
                hour_area(ui, hours, t.running(), (shown, hide), None);
            } else if let Some(words) = t.results.as_ref().and_then(Results::left_out_words) {
                let words = RichText::new(words);
                ui.add(egui::Label::new(words.color(pal.text_secondary)).wrap());
            }
        },
    );
}

/// The pane on a plan run's takes read as one run-down (#3272, Hugh
/// 199): its caption from core (or, while it is read, core's reading
/// line alone), the steps it doesn't read, then each take's hours placed at their hours since the
/// wind, the gaps between takes left as gaps. `charts` are those shown,
/// and whether they leave outlying hours off their scale.
pub fn run_down_pane(
    ui: &mut egui::Ui,
    caption: &str,
    unread: &[String],
    hours: &[power_reserve::Hour],
    placed: Option<&Placed>,
    charts: (Shown, bool),
) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let pal = theme::pal(ui);
    ui.add(egui::Label::new(theme::caption(caption).color(pal.text)).truncate());
    for l in unread {
        ui.add(egui::Label::new(theme::caption(l).color(pal.text_secondary)).wrap());
    }
    if let (false, Some(placed)) = (hours.is_empty(), placed) {
        hour_area(ui, hours, false, charts, Some(placed));
    }
}

/// The run's title line (#1528): while it runs, the run so far and how
/// the beats stand ("4 h 12 min · Running"); once it ends, core's
/// [`power_reserve::title`] ("Ran 9 h 46 min · No beat heard"). A later
/// step's counts from the plan's wind, and says so. Either
/// says what the hours under it are the mean of
/// ([`power_reserve::rounds::titled`], #3430).
pub(crate) fn run_title(t: &Test) -> String {
    let hours = t.results.as_ref().map_or(&t.so_far, |r| &r.hours);
    let over = t.mean_over().filter(|_| !hours.is_empty());
    // Ended with no run, there is no time to count from the wind.
    let wind_s = match &t.results {
        Some(r) => r.wind_s,
        None if t.running() => t.wind_s,
        None => 0.0,
    };
    let line = power_reserve::from_wind(run_words(t), wind_s);
    power_reserve::rounds::titled(line, over)
}

fn run_words(t: &Test) -> String {
    let restarts = t.pauses().len();
    if t.running() {
        let state = match t.heard.silent_s(t.now_s) {
            None => "Waiting for the first beats".to_string(),
            Some(s) if s >= power_reserve::PAUSE_S => format!("No beat for {}", length_text(s)),
            Some(_) => "Running".to_string(),
        };
        let mut line = format!(
            "{} \u{b7} {state}",
            power_reserve::run_text(power_reserve::reserve_s(t.wind_s, t.run_so_far_s()))
        );
        if restarts > 0 {
            line += &format!(" \u{b7} {}", power_reserve::restarted_text(restarts));
        }
        return line;
    }
    match t.results.as_ref() {
        Some(r) => power_reserve::title(r.reserve_s(), r.ending, r.source, restarts),
        // Ended with no results: no beat was heard at its beat rate
        // ([`Test::finish`]).
        None => power_reserve::no_run_title(t.ending.unwrap_or(Ending::ByHand)),
    }
}

/// The Info panel's paragraphs, in Hugh's order (#1528): the run in
/// full, where its take is kept, the beats' pauses, then what the grey
/// cells mean. `hours` are those the pane shows.
#[cfg(test)]
fn info_lines(t: &Test, watch: &str, hours: &[power_reserve::Hour]) -> Vec<String> {
    info_lines_in(t, watch, hours, PositionNames::Crown)
}

/// [`info_lines`], a cycled run's positions in `names`.
pub(crate) fn info_lines_in(
    t: &Test,
    watch: &str,
    hours: &[power_reserve::Hour],
    names: PositionNames,
) -> Vec<String> {
    let mut lines = Vec::new();
    // A cycled run: the position the stand holds now, and once ended
    // every position it was in.
    let position = match (&t.cycle, &t.results) {
        // Ended or opened: the record's cycle, as an opened run has no
        // live one (Vernon 274 on #3114).
        (_, Some(r)) if !t.running() && r.cycle.is_some() => {
            power_reserve::cycle::codes_in(&r.position, names)
        }
        (Some(c), _) => c
            .here()
            .and_then(Position::from_name)
            .map_or_else(|| CYCLE_LOST.to_string(), |p| p.label_in(names).to_string()),
        _ => t.position.label_in(names).to_string(),
    };
    let position = position.as_str();
    if let (true, Some(first)) = (t.running(), t.first_turn) {
        lines.push(format!(
            "Waiting for the stand to turn the watch to {}: the run begins there.",
            first.label_in(names)
        ));
    } else if t.running() {
        let mut run = power_reserve::measured_so_far(t.wind_s).to_string();
        if t.heard
            .silent_s(t.now_s)
            .is_some_and(|s| s >= power_reserve::PAUSE_S)
        {
            run += &format!(
                " The run ends after {} min with no beat{}.",
                power_reserve::STOP_AFTER_S / 60.0,
                match t.heard.noise_s() {
                    s if s >= power_reserve::PAUSE_S => format!(
                        ", not counting {} of noise that may be hiding the watch",
                        length_text(s)
                    ),
                    _ => String::new(),
                }
            );
        }
        lines.push(format!("Running in {position}. {run}"));
        if let Some(c) = &t.cycle {
            lines.push(c.text(names));
        }
    } else {
        lines.push(match &t.results {
            Some(r) => format!("{} {}", r.sentence(position), r.measured()),
            None => power_reserve::no_run_sentence(t.ending.unwrap_or(Ending::ByHand)),
        });
        if let Some(c) = t.results.as_ref().and_then(|r| r.cycle.as_ref()) {
            lines.push(c.text(names));
        }
    }
    // What its hours are, where they are of several positions.
    lines.extend(match &t.results {
        Some(r) => r.hours_words(),
        None => t.cycle.as_ref().and_then(|c| c.hours_words()),
    });
    if t.saving {
        lines.push("Saving the take\u{2026}".to_string());
    } else if let Some(p) = &t.saved {
        let place = if watch.is_empty() { "Unsorted" } else { watch };
        let name = p
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into());
        // Read only while the panel shows: whether its save never finished,
        // and whether it is kept as its analysis alone.
        if timegrapher_core::checkpoint::only(p) {
            lines.push(cut_words(&name));
        } else {
            let alone = !t.keep_sound && timegrapher_core::analysis_take::is_analysis_only(p);
            lines.push(format!("Kept in {place}. {}.", kept_words(&name, alone)));
        }
    }
    let n = t.pauses().len();
    if n > 0 {
        lines.push(format!(
            "Beats stopped and came back {n} time{} on the way. {}.",
            timegrapher_core::measure::plural(n),
            pause_hint()
        ));
    }
    lines.extend(hour_key_text(hours));
    lines.extend(power_reserve::estimate_note(hours).map(String::from));
    lines
}

/// What the beats' pauses are.
fn pause_hint() -> String {
    format!(
        "Silences of {:.0} s or more inside the run, after which the beats came back: a watch \
         near the end can stop and start again with a knock",
        power_reserve::PAUSE_S
    )
}

/// The Info panel: its paragraphs under "Run", as [`theme::info_text`]
/// draws them.
fn info_panel(ui: &mut egui::Ui, lines: &[String], max_h: f32) {
    let id = egui::Id::new("reserve info panel");
    theme::info_text(ui, id, ("Run", lines), max_h);
}

/// What to do before a run: set the position on the card `card`, or, with
/// a stand turning the watch, where it turns it to first (Walter 203 on
/// #3114).
pub(crate) fn set_up_words(card: &str, first: Option<&str>) -> String {
    match first {
        Some(p) => format!(
            "Wind fully, then press Start Test: the stand turns the watch to {p} first, and \
             the run begins there."
        ),
        None => format!("Wind fully, set the position on the {card} card, then press Start Test."),
    }
}

/// Before a run: what to do, whole and wrapping, with a warning when the
/// disk where the take is kept has too little room for a long run. Its
/// room is the taller of its two forms at the pane's width, so the
/// warning under it stays put as the words change (#2965).
fn before_line(ui: &mut egui::Ui, free: Option<(u64, u64)>, set_up: &str, ready: bool) {
    let pal = theme::pal(ui);
    let set_up = set_up.to_string();
    let not_yet = "New Test sets a run up on a clear Bench.".to_string();
    let w = ui.available_width();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let tall = |t: &str| {
        ui.fonts_mut(|f| f.layout(t.to_string(), font.clone(), pal.text_secondary, w))
            .size()
            .y
    };
    let h = tall(&set_up).max(tall(&not_yet));
    let words = if ready { set_up } else { not_yet };
    let mut line = ui
        .allocate_ui_with_layout(
            egui::vec2(w, h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(egui::vec2(w, h));
                ui.add(egui::Label::new(RichText::new(words).color(pal.text_secondary)).wrap())
            },
        )
        .inner;
    if let Some((have, need)) = free {
        let room = format!(
            "{} free where the take is kept; a run of up to {} writes up to {} of sound.",
            gb(have),
            timegrapher_core::power_reserve::limit_text(),
            gb(need)
        );
        if have >= need {
            line = line.on_hover_text(room);
        } else {
            theme::alert_label(
                ui,
                theme::Alert::Warning,
                &format!(
                    "Only {} free where the take is kept: a long run could fill the disk.",
                    gb(have)
                ),
                true,
            )
            .on_hover_text(room);
        }
    }
    let _ = line;
}

/// What is kept, in the folder `name`, of a run recorded with Analysis Only
/// that the app stopped in: no sound was ever saved, and nothing is being
/// (#3617).
fn cut_words(name: &str) -> String {
    format!(
        "Its beats and readings up to when the app stopped are kept in \"{name}\", without sound."
    )
}

/// Where the run's take is kept, named `name`, for the run line's hover:
/// with its beats and readings `alone` where it holds no sound (#4713).
fn kept_words(name: &str, alone: bool) -> String {
    let only = if alone {
        ", with its beats and readings only, without sound"
    } else {
        ""
    };
    format!("Kept as \"{name}\"{only}. Every pane reads it like any other take")
}

/// Where each of `hours` lies on the charts, hours since the first beat.
fn hours_at(hours: &[power_reserve::Hour]) -> Vec<(f64, f64)> {
    (hours.iter())
        .map(|h| (h.start_h(), h.start_h() + h.span_s / 3600.0))
        .collect()
}

/// The hour charts and table, taking the rest of the pane and scrolling
/// in it, their bar drawn at rest, from the top each time the pane is
/// shown; `so_far` while the run goes on, its newest hour still filling.
/// The charts `shown` leave outlying hours off their scale with `hide`.
fn hour_area(
    ui: &mut egui::Ui,
    hours: &[power_reserve::Hour],
    so_far: bool,
    (shown, hide): (Shown, bool),
    placed: Option<&Placed>,
) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    let whole = charted_hours(hours, so_far);
    let charts = reserve_charts(&hours[..whole], shown, hide);
    let charts: Vec<&hour_steps::Chart> = charts.iter().collect();
    let spans: Vec<(f64, f64)> = match placed {
        Some(p) => p.spans[..whole].to_vec(),
        None => hours_at(&hours[..whole]),
    };
    let labels = placed.map(|p| &p.labels[..]);
    // The hour under the pointer last frame, in the table or a chart.
    let id = egui::Id::new("reserve hover");
    let hover: Option<usize> = ui.data(|d| d.get_temp(id)).flatten();
    let room = ui.available_rect_before_wrap();
    let table_w = table_width(ui, hours, labels) + ui.spacing().scroll.allocated_width();
    let gap = theme::GAP;
    let words = |h: usize| axis_words(&hours[h], labels.map(|l| l[h].as_str()));
    let chart_hover = hover.filter(|&h| h < whole);
    let now = if whole == 0 || charts.is_empty() {
        table_scroll(ui, room, (hours, labels), hover)
    } else if room.width() - table_w - gap >= CHARTS_MIN_W {
        // The charts beside the table (#1729), the pane's height, or
        // their least in a column of their own that scrolls when the pane
        // is shorter (Hugh on #1761).
        let split = room.left() + table_w;
        let table = egui::Rect::from_x_y_ranges(room.left()..=split, room.y_range());
        let column = egui::Rect::from_x_y_ranges(split + gap..=room.right(), room.y_range());
        let now = table_scroll(ui, table, (hours, labels), hover);
        let high = column.height().max(hour_steps::read_h(charts.len()));
        let at = ui
            .scope_builder(egui::UiBuilder::new().max_rect(column), |ui| {
                crate::theme::scroll(egui::ScrollArea::vertical())
                    .id_salt("reserve charts scroll")
                    .auto_shrink([false, false])
                    .max_height(column.height())
                    .show(ui, |ui| {
                        // Clear of the scroll bar where there is one.
                        let bar = if high > column.height() {
                            ui.spacing().scroll.allocated_width()
                        } else {
                            0.0
                        };
                        let size = egui::vec2(ui.available_width() - bar, high);
                        let (chart, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        hour_steps::stack(ui, chart, &charts, &spans, chart_hover, words)
                    })
                    .inner
            })
            .inner;
        now.or(at)
    } else {
        // Too narrow for both: the charts above the table, at least half
        // the pane, and the two scrolling together where they don't fit.
        let high = (room.height() / 2.0).max(hour_steps::read_h(charts.len()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
            run_scroll(ui, room)
                .show(ui, |ui| {
                    let size = egui::vec2(ui.available_width(), high);
                    let (chart, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let at = hour_steps::stack(ui, chart, &charts, &spans, chart_hover, words);
                    ui.add_space(gap);
                    hour_grid(ui, (hours, labels), hover).or(at)
                })
                .inner
        })
        .inner
    };
    ui.allocate_rect(room, egui::Sense::hover());
    if now != hover {
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_repaint();
    }
}

/// The least width the charts take beside the table, points (#1729):
/// narrower than this, they go above it. The Positions Test's the same.
pub(crate) const CHARTS_MIN_W: f32 = 320.0;

/// The hours' table in `rect`, scrolling, its titles pinned, the row
/// `hover` outlined. Gives the row under the pointer.
fn table_scroll(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    hours: Labelled,
    hover: Option<usize>,
) -> Option<usize> {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        run_scroll(ui, rect)
            .show(ui, |ui| hour_grid(ui, hours, hover))
            .inner
    })
    .inner
}

/// The scroll area of the pane's run in `rect`: back at its top whenever
/// it shows again, and never taller than its room, however little:
/// egui's least scrolled height of 64 would run the foot past a short
/// pane, out of reach of the wheel.
fn run_scroll(ui: &egui::Ui, rect: egui::Rect) -> egui::ScrollArea {
    let id = egui::Id::new("reserve run scroll");
    let pass = ui.ctx().cumulative_pass_nr();
    let last = ui.ctx().data_mut(|d| {
        let last = d.get_temp::<u64>(id);
        d.insert_temp(id, pass);
        last
    });
    let area = crate::theme::scroll(egui::ScrollArea::both())
        .id_salt(id)
        .auto_shrink([false, false])
        .min_scrolled_height(0.0)
        .max_height(rect.height().max(0.0))
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded);
    if last.is_none_or(|l| l + 1 < pass) {
        area.vertical_scroll_offset(0.0)
    } else {
        area
    }
}

/// The hour under the hover line, as the bottom chart names it: "4–5 h ·
/// read 100%" (#1729).
fn axis_words(h: &power_reserve::Hour, label: Option<&str>) -> String {
    let label = label.map_or_else(|| hour_label(h), str::to_string);
    match h.read_share() {
        Some(r) => format!("{label} · read {}%", fixed_text(100.0 * r, 0)),
        None => label,
    }
}

/// How many of `hours` the charts draw: none before the first whole hour
/// (app.md, #1961); while the run goes on (`so_far`) up to its last whole
/// one, as each is whole; once it has ended, all of them, the last part hour
/// too. A round's row is whole with its round (#4637).
fn charted_hours(hours: &[power_reserve::Hour], so_far: bool) -> usize {
    let whole = hours.iter().rposition(|h| h.whole()).map_or(0, |i| i + 1);
    if so_far || whole == 0 {
        whole
    } else {
        hours.len()
    }
}

/// The pane's charts switched on: rate, amplitude, beat error and the
/// temperature.
pub type Shown = [bool; 4];

/// The kinds charted of those `shown`: each with a figure in some hour,
/// so no chart stands empty on a made-up scale (#1961).
fn charted_kinds(hours: &[power_reserve::Hour], shown: Shown) -> Vec<SeriesKind> {
    [
        SeriesKind::Rate,
        SeriesKind::Amplitude,
        SeriesKind::BeatError,
    ]
    .into_iter()
    .zip(shown)
    .filter(|&(kind, on)| on && hours.iter().any(|h| h.value(kind).is_some()))
    .map(|(kind, _)| kind)
    .collect()
}

/// How many charts are drawn of `hours`, of those `shown`: the
/// [`charted_kinds`], and the temperature where any was logged (#739).
fn charted(hours: &[power_reserve::Hour], shown: Shown) -> usize {
    let warm = shown[3] && warmth::logged(hours);
    charted_kinds(hours, shown).len() + usize::from(warm)
}

/// The chart of the temperature, each hour's figure as its table row gives
/// it, in the grey of words: it is no reading of the watch. None where none
/// was logged.
fn temperature_chart(hours: &[power_reserve::Hour]) -> Option<hour_steps::Chart> {
    let axis = warmth::axis(hours)?;
    let step = |h: &power_reserve::Hour| {
        Some(hour_steps::Step {
            v: h.temperature_c?,
            hover: h.temperature_hover()?,
            band: None,
            grey: false,
            off: None,
        })
    };
    Some(hour_steps::Chart {
        kind: None,
        steps: hours.iter().map(step).collect(),
        unit: warmth::CHART.1,
        signed: false,
        axis: Some(axis),
        off_words: None,
    })
}

/// The Power Reserve charts `shown` of rate, amplitude, beat error and the
/// temperature ([`temperature_chart`]), each hour's figure and ± as its table
/// row gives it, grey where its cell is (#1729); a kind with no figure has none ([`charted_kinds`]). With
/// `hide`, outlying hours are left off the scale (core
/// [`power_reserve::chart_scale`], #4520).
fn reserve_charts(
    hours: &[power_reserve::Hour],
    shown: Shown,
    hide: bool,
) -> Vec<hour_steps::Chart> {
    use hour_steps::{Chart, Step};
    let step = |k: SeriesKind, h: &power_reserve::Hour, off| -> Option<Step> {
        Some(Step {
            off,
            v: h.value(k)?,
            hover: h.hover_text(k)?,
            band: h.band(k),
            grey: h.grey(k),
        })
    };
    charted_kinds(hours, shown)
        .into_iter()
        .filter_map(|kind| {
            let scale = power_reserve::chart_scale(hours, kind, hide)?;
            let steps = hours.iter().zip(&scale.off);
            Some(Chart {
                kind: Some(kind),
                steps: steps.map(|(h, &off)| step(kind, h, off)).collect(),
                unit: timegrapher_core::position_line::unit_of(kind),
                signed: kind == SeriesKind::Rate,
                off_words: scale.off_words(),
                axis: Some(scale.axis),
            })
        })
        .chain(temperature_chart(hours).filter(|_| shown[3]))
        .collect()
}

/// Whether any chart drawn of `hours`, of those `shown`, has an hour far
/// off the rest, for Hide Outliers to act on
/// ([`power_reserve::has_outliers`]).
pub fn has_outliers(hours: &[power_reserve::Hour], so_far: bool, shown: Shown) -> bool {
    let charted = &hours[..charted_hours(hours, so_far)];
    charted_kinds(charted, shown)
        .into_iter()
        .any(|kind| power_reserve::has_outliers(charted, kind))
}

/// The least height the pane's run needs under its toolbar once it has
/// hours: its line and the charts it draws at a height that reads, the
/// table scrolling beside or under them; with no chart (none whole yet,
/// none with a figure, or all off, #1852), its line and the table's
/// titles and first row whole (#1962); none before an hour. The Paper
/// Strip above gives room for it, down to its own least.
pub fn least_h(test: Option<&Test>, shown: Shown) -> Option<f32> {
    let t = test?;
    let (hours, so_far) = match t.results.as_ref() {
        Some(r) => (&r.hours[..], false),
        None => (&t.so_far[..], true),
    };
    if hours.is_empty() {
        return None;
    }
    let n = charted(&hours[..charted_hours(hours, so_far)], shown);
    // The line 22 over it, 12 under it.
    if n > 0 {
        return Some(22.0 + hour_steps::read_h(n) + 12.0);
    }
    // The titles two rows of 22, name over unit, then the first row
    // whole; the rest scroll.
    Some(22.0 + 3.0 * 22.0 + 12.0)
}

/// A run stopped by hand after `hours` whole hours, for the tests.
#[cfg(test)]
pub fn finished_run(hours: u32) -> Test {
    let beats: Vec<Beat> = (0..160)
        .map(|i| Beat {
            index: i,
            time: i as f64 * 0.2,
            quality: 1.0,
        })
        .collect();
    let mut t = Test::new(Position::DialUp, true, String::new(), 0.0);
    t.update(&beats, 0.2, 32.0);
    t.stop();
    t.finish(|s| s);
    if let Some(r) = t.results.as_mut() {
        r.hours = (0..hours)
            .map(|h| power_reserve::Hour {
                hour: h,
                start_s: None,
                mean_of: None,
                span_s: 3600.0,
                rate_s_per_day: Some(6.5),
                amplitude_deg: Some(281.0),
                beat_error_ms: Some(0.4),
                beat_error_source: None,
                rate_se: None,
                amplitude_se: None,
                beat_error_se: None,
                temperature_c: None,
                caveats: Vec::new(),
                read_s: 3500.0,
                bph: Some(28_800),
            })
            .collect();
    }
    t
}

/// The height a run of `hours` reads well in: the toolbar and the run's
/// line, two charts of a readable height when it draws any of those
/// `shown` ([`charted_hours`], [`charted`]), and the table; with no
/// chart, the line and the table alone, so no room stands empty under it
/// (#1962). `so_far` while the run goes on.
pub fn run_h(hours: &[power_reserve::Hour], so_far: bool, shown: Shown) -> f32 {
    let row_h = 22.0;
    let charts = if charted(&hours[..charted_hours(hours, so_far)], shown) == 0 {
        0.0
    } else {
        2.0 * 160.0
    };
    60.0 + charts + 8.0 + (hours.len() as f32 + 2.0) * row_h
}

/// A value written by core's figure rule `text`, or a dash; its unit is
/// in the column's title.
fn cell(v: Option<f64>, text: impl Fn(f64) -> String) -> String {
    v.map_or_else(|| "–".to_string(), text)
}

/// The hour column's words: "0–1 h", and the last part hour a range of
/// the same form, its end in tenths of an hour, "46–46.4 h", never 46.0 or
/// the next whole hour (Hugh's ruling on #1086).
fn hour_label(h: &power_reserve::Hour) -> String {
    if let Some(label) = h.round_label() {
        return label;
    }
    if h.whole() {
        return format!("{}–{} h", h.hour, h.hour + 1);
    }
    let tenths = (h.span_s / 360.0).round().clamp(1.0, 9.0);
    format!(
        "{}–{} h",
        h.hour,
        fixed_text(f64::from(h.hour) + tenths / 10.0, 1)
    )
}

/// A part hour's exact length, in its label's hover; whole seconds, as the
/// run's own words count them. Of a round's row, why it has no figure.
fn part_hour_hover(h: &power_reserve::Hour) -> Option<(String, bool)> {
    if h.start_s.is_some() {
        return h.no_mean_words().map(|w| (w, false));
    }
    (!h.whole()).then(|| {
        (
            format!(
                "A part hour: {} past {} h",
                length_text(power_reserve::whole_s(h.span_s)),
                h.hour
            ),
            false,
        )
    })
}

/// What the grey beat errors mean, in their key and the Beat Error title's
/// hover: one text for both.
macro_rules! dim_key {
    () => {
        timegrapher_core::grey_beat_error_key!()
    };
}

/// The dimming's key, over a table so it is in view with the rows, only
/// when a row is dimmed (Hugh's rulings on Walter's walks of #1079 and
/// #1081).
pub fn dim_key(ui: &mut egui::Ui, any_dimmed: bool) {
    if any_dimmed {
        ui.label(RichText::new(dim_key!()).color(theme::pal(ui).text_secondary));
    }
}

/// What a grey amplitude or beat error read from few windows in the Power
/// Reserve table means.
pub const THIN_KEY: &str =
    "Grey amplitudes and beat errors: read from few of the row's windows; the hover says how many.";

/// The hour's coverage caveat for `figure`, when the figure is shown and
/// stands on under 60% of its windows (core's caveat, #1429, #1439): the
/// cell is dimmed and the caveat is in its hover. Amplitude and beat error
/// alike, one rule.
fn thin(h: &power_reserve::Hour, figure: Figure) -> Option<String> {
    h.thin(figure).and_then(|c| c.long(None))
}

/// The hour's beat error's hover and whether it is grey: its source in
/// words, then core's word on why it is from the drop where it is (the
/// unlock not found, or its two sides disagreeing, #1788), then its coverage caveat
/// when thin ([`thin`]).
fn beat_error_hover(h: &power_reserve::Hour) -> (String, bool) {
    let src = h.beat_error_source;
    let mut words = vec![beat_error_source_label(src).to_string()];
    words.extend(
        h.caveats
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    timegrapher_core::measure::Caveat::BeatErrorFromDrop { .. }
                )
            })
            .filter_map(|c| c.long(None)),
    );
    words.extend(thin(h, Figure::BeatError));
    (words.join(". "), h.grey(SeriesKind::BeatError))
}

/// Whether an hour's BE Angle is grey: its beat error or its amplitude
/// is ([`beat_error_hover`], [`thin`]).
fn angle_grey(h: &power_reserve::Hour) -> bool {
    h.be_angle().is_some() && (beat_error_hover(h).1 || thin(h, Figure::Amplitude).is_some())
}

/// Whether any of the hour's amplitude or beat error is thin ([`thin`]).
fn any_thin(h: &power_reserve::Hour) -> bool {
    [Figure::Amplitude, Figure::BeatError]
        .into_iter()
        .any(|f| thin(h, f).is_some())
}

/// The Power Reserve table's key, one line, naming each kind of grey cell
/// its rows hold; none when no cell is grey.
fn hour_key_text(hours: &[power_reserve::Hour]) -> Option<String> {
    let parts: Vec<&str> = [
        (
            hours.iter().any(power_reserve::Hour::beat_error_off_unlock),
            dim_key!(),
        ),
        (hours.iter().any(any_thin), THIN_KEY),
    ]
    .into_iter()
    .filter_map(|(on, t)| on.then_some(t))
    .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The key's words: for the Dynamic Poise pane's Info panel (#1537), and
/// for tests that look for it as drawn.
pub const DIM_KEY_TEXT: &str = dim_key!();

/// The Beat Error column's hover ends with the key.
pub fn beat_error_hint(lead: &str) -> String {
    format!("{lead} {}", dim_key!())
}

/// The table's titles: each name, its unit under it (none for Hours),
/// and what the column holds (Hugh's ruling on #1086).
pub(crate) const HOUR_COLUMNS: [(&str, &str, &str); 6] = [
    (
        power_reserve::HOURS_COLUMN.0,
        "",
        power_reserve::HOURS_COLUMN.1,
    ),
    (
        "Rate",
        "s/d",
        "The row's rate: seconds a day gained (+) or lost (−)",
    ),
    ("Amplitude", "°", "The row's amplitude"),
    (
        "Beat Error",
        "ms",
        concat!(
            "The row's beat error as a size, from the unlock, or from the drop in a row \
             where the unlock isn't found. ",
            dim_key!()
        ),
    ),
    (be_angle::NAME, "°", be_angle::COLUMN_HINT),
    power_reserve::READ_COLUMN,
];

/// The titles of the table of `hours`: [`HOUR_COLUMNS`], with the
/// temperature before the last where any was logged (#739).
fn hour_columns(hours: &[power_reserve::Hour]) -> Vec<(&'static str, &'static str, &'static str)> {
    let mut columns = HOUR_COLUMNS.to_vec();
    if warmth::logged(hours) {
        columns.insert(columns.len() - 1, warmth::COLUMN);
    }
    columns
}

/// A title as drawn: its words, its hover, the cell, and where its name
/// and its unit lie.
struct Title {
    name: &'static str,
    unit: &'static str,
    hint: &'static str,
    cell: egui::Rect,
    name_at: egui::Pos2,
    unit_at: egui::Pos2,
}

/// Why an hour's Read (%) is a dash: its times can't belong to a real
/// hour (core `Hour::read_share`).
const NO_READ_SHARE: &str = "Not shown: this hour's reading time is longer than the hour";

/// The hover of a Read (%) that is a dash; none where it isn't.
fn no_read_hover(h: &power_reserve::Hour) -> Option<(String, bool)> {
    let why = || h.no_mean_words().unwrap_or_else(|| NO_READ_SHARE.into());
    h.read_share().is_none().then(|| (why(), false))
}

/// A table cell: its text, and the words of its hover with whether it is
/// dimmed (a beat error's source; why a share is missing).
type Cell = (String, Option<(String, bool)>);

/// The table itself: the hour named at the left, the figures right-aligned
/// under their titles.
fn hour_grid(ui: &mut egui::Ui, hours: Labelled, hover: Option<usize>) -> Option<usize> {
    let pal = theme::pal(ui);
    let rows = labelled_rows(hours);
    let columns = hour_columns(hours.0);
    let widths = column_widths(ui, &columns, &rows);
    let row_h = ui.spacing().interact_size.y;
    let put = |ui: &mut egui::Ui, c: usize, text: RichText| {
        if c == 0 {
            return ui.label(text);
        }
        // One cell, its column's width, the figure at its right.
        ui.allocate_ui_with_layout(
            egui::vec2(widths[c], row_h),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.set_min_width(widths[c]);
                ui.label(text)
            },
        )
        .inner
    };
    let mut titles = Vec::new();
    let mut spans: Vec<egui::Rect> = Vec::new();
    let grid = egui::Grid::new("reserve hours")
        .striped(true)
        .spacing([COLUMN_GAP, GRID_GAP])
        .show(ui, |ui| {
            for (c, (name, unit, hint)) in columns.into_iter().enumerate() {
                titles.push(title(ui, (name, unit, hint), widths[c], c > 0));
            }
            ui.end_row();
            for row in &rows {
                let mut span = egui::Rect::NOTHING;
                for (c, (text, source)) in row.iter().enumerate() {
                    // A beat error not from the unlock and a thin
                    // amplitude dimmed, and every beat error's source in
                    // words.
                    let colour = if source.as_ref().is_some_and(|s| s.1) {
                        pal.text_secondary
                    } else {
                        pal.text
                    };
                    let r = put(ui, c, RichText::new(text).color(colour));
                    span = span.union(r.rect);
                    if let Some((words, _)) = source {
                        r.on_hover_text(words.as_str());
                    }
                }
                spans.push(span);
                ui.end_row();
            }
        });
    // Each row's band, the gaps around it included, so the pointer is
    // always over one row or the next.
    let band = |r: egui::Rect| r.expand2(egui::vec2(COLUMN_GAP / 2.0, GRID_GAP / 2.0));
    // The hovered hour's row outlined (#1729).
    if let Some(r) = hover.and_then(|h| spans.get(h)) {
        ui.painter().rect_stroke(
            band(*r),
            egui::CornerRadius::same(2),
            egui::Stroke::new(1.0_f32, pal.text_secondary),
            egui::StrokeKind::Inside,
        );
    }
    pin_titles(ui, &titles, grid.response.rect, rows.len());
    let pointer = ui.ctx().pointer_hover_pos()?;
    if !theme::pointer_on(ui.ctx(), ui.layer_id(), ui.clip_rect()) {
        return None;
    }
    spans.iter().position(|r| band(*r).contains(pointer))
}

/// The gap between the table's columns, points.
const COLUMN_GAP: f32 = 18.0;

/// Hours, and the words that name each in place of its own hours: a
/// run-down's, at its hours since the wind (#3272).
type Labelled<'a> = (&'a [power_reserve::Hour], Option<&'a [String]>);

/// A run-down's hours placed from the wind: each hour's span on the
/// chart's axis and its row's words ([`timegrapher_core::plan::run_down`]).
pub struct Placed {
    pub spans: Vec<(f64, f64)>,
    pub labels: Vec<String>,
}

/// [`hour_rows`], each named by its label where it has one, a cell for each
/// of the [`hour_columns`].
fn labelled_rows((hours, labels): Labelled) -> Vec<Vec<Cell>> {
    let mut rows: Vec<Vec<Cell>> = hour_rows(hours).into_iter().map(Vec::from).collect();
    if warmth::logged(hours) {
        for (row, h) in rows.iter_mut().zip(hours) {
            let why = || Some((warmth::TOO_LITTLE.to_string(), false));
            let cell = match h.temperature_text() {
                Some(t) => (t, None),
                None => ("–".to_string(), why()),
            };
            row.insert(row.len() - 1, cell);
        }
    }
    if let Some(labels) = labels {
        for ((row, h), label) in rows.iter_mut().zip(hours).zip(labels) {
            let why = h.start_s.and_then(|_| part_hour_hover(h));
            row[0] = (label.clone(), why);
        }
    }
    rows
}

/// The table's rows: for each hour, each cell's text, and the words of
/// its hover with whether it is dimmed.
fn hour_rows(hours: &[power_reserve::Hour]) -> Vec<[Cell; 6]> {
    // Each cell: its text, and the words of its source with whether it is
    // dimmed, for a beat error not from the unlock.
    hours
        .iter()
        .map(|h| {
            if let Some(row) = unread_row(h) {
                return row;
            }
            [
                (hour_label(h), part_hour_hover(h)),
                (
                    cell(h.rate_s_per_day, |v| {
                        true_minus(&figure(v, None, base_digits::RATE, true))
                    }),
                    // Grey when thin, as the amplitude (Norm on #1761).
                    thin(h, Figure::Rate).map(|w| (w, true)),
                ),
                (
                    cell(h.amplitude_deg, |v| {
                        figure(v, None, base_digits::AMPLITUDE, false)
                    }),
                    thin(h, Figure::Amplitude).map(|w| (w, true)),
                ),
                (
                    cell(h.beat_error_ms.map(f64::abs), |v| {
                        figure(v, None, base_digits::BEAT_ERROR, false)
                    }),
                    // Its source in words, why it is from the drop
                    // where it is, and its coverage caveat when thin
                    // (#1439).
                    Some(beat_error_hover(h)),
                ),
                // Grey when its beat error or amplitude is (Hugh's spec).
                (
                    h.be_angle().map_or_else(|| "–".to_string(), |a| a.number()),
                    angle_grey(h).then(|| (be_angle::COLUMN_HINT.to_string(), true)),
                ),
                // A dash says why in its hover (Walter's walk of #1084).
                (
                    cell(h.read_share(), |v| fixed_text(100.0 * v, 0)),
                    no_read_hover(h),
                ),
            ]
        })
        .collect()
}

/// The row of an hour that was heard but has no figure, saying why in
/// place of a row of dashes: its beats too irregular for a regular beat,
/// as every surface says it (#1967, the end of a run-down). None for an
/// hour with a figure, or with nothing heard.
fn unread_row(h: &power_reserve::Hour) -> Option<[Cell; 6]> {
    use timegrapher_core::measure::{no_watch_reason_in, no_watch_said, NO_WATCH_TITLE};
    let none = h.rate_s_per_day.is_none() && h.amplitude_deg.is_none();
    if !none || h.beat_error_ms.is_some() || h.read_s <= 0.0 {
        return None;
    }
    let (head, why) = match no_watch_reason_in(&h.caveats) {
        Some(_) => (
            NO_WATCH_TITLE.to_string(),
            format!(
                "{}. {}",
                no_watch_said(&h.caveats, None, h.bph).trim_end_matches('.'),
                timegrapher_core::session::NO_READINGS
            ),
        ),
        None => ("–".to_string(), UNREAD_HOUR.to_string()),
    };
    let dash = || ("–".to_string(), Some((why.clone(), true)));
    Some([
        (hour_label(h), part_hour_hover(h)),
        (head, Some((why.clone(), true))),
        dash(),
        dash(),
        dash(),
        (
            cell(h.read_share(), |v| fixed_text(100.0 * v, 0)),
            no_read_hover(h),
        ),
    ])
}

/// Why an hour heard has no figure, where its beats were not judged
/// irregular: none of its stretches held enough to read.
const UNREAD_HOUR: &str =
    "Heard, but too little of this hour held together to read a rate, amplitude or beat error.";

/// The width of the table of `hours`, its stripes' edges included.
fn table_width(ui: &egui::Ui, hours: &[power_reserve::Hour], labels: Option<&[String]>) -> f32 {
    let widths = column_widths(ui, &hour_columns(hours), &labelled_rows((hours, labels)));
    widths.iter().sum::<f32>() + COLUMN_GAP * (widths.len() - 1) as f32 + 4.0
}

/// Each column as wide as its title or its widest figure, a point to
/// spare for the bold title.
fn column_widths(ui: &egui::Ui, columns: &[(&str, &str, &str)], rows: &[Vec<Cell>]) -> Vec<f32> {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let wide = |t: &str| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
    };
    columns
        .iter()
        .enumerate()
        .map(|(c, (head, unit, _))| {
            rows.iter()
                .map(|r| wide(&r[c].0))
                .fold((wide(head) + 1.0).max(wide(unit)), f32::max)
        })
        .collect()
}

/// One title's cell, `w` wide: its name, and its unit on its own line
/// under it in plain secondary text, at the right over figures (`right`)
/// and at the left over the hours.
fn title(
    ui: &mut egui::Ui,
    (name, unit, hint): (&'static str, &'static str, &'static str),
    w: f32,
    right: bool,
) -> Title {
    let pal = theme::pal(ui);
    let align = if right {
        egui::Align::Max
    } else {
        egui::Align::Min
    };
    let r = ui.allocate_ui_with_layout(
        egui::vec2(w, ui.spacing().interact_size.y),
        egui::Layout::top_down(align),
        |ui| {
            ui.set_min_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            // Words that take no pointer, so the whole cell, name and unit,
            // gives the column's hover (Hugh's ruling on #1592).
            let words = |ui: &mut egui::Ui, t: RichText| {
                ui.add(egui::Label::new(t).selectable(false))
                    .rect
                    .left_top()
            };
            let n = words(ui, RichText::new(name).strong().color(pal.text_secondary));
            // An empty line where there is no unit, so every name sits at
            // the cell's top.
            let u = words(ui, RichText::new(unit).color(pal.text_secondary));
            (n, u)
        },
    );
    let (name_at, unit_at) = r.inner;
    let cell = r.response.rect;
    ui.interact(cell, ui.id().with(("title", name)), egui::Sense::hover())
        .on_hover_text(hint);
    Title {
        name,
        unit,
        hint,
        cell,
        name_at,
        unit_at,
    }
}

/// The table's titles kept in view: once they scroll above the pane's
/// top while rows still show, drawn again there over the rows, so each
/// figure keeps its unit in sight (Walter's walk of #1055). The band under
/// them reaches down to the first row that shows whole, so no row shows
/// cut, and they sit at its foot, tight over that row as in their own
/// place. The pinned titles keep their hovers. What the grey cells mean
/// is in the Info panel (#1528). `table` is the whole table, titles
/// and `rows` rows of hours.
fn pin_titles(ui: &mut egui::Ui, titles: &[Title], table: egui::Rect, rows: usize) {
    let top = ui.clip_rect().top();
    let Some(head) = titles.iter().map(|t| t.cell).reduce(|a, b| a.union(b)) else {
        return;
    };
    // The first hour's row, and from one hour's top to the next's, the
    // gap between included.
    let first_row = head.bottom() + GRID_GAP;
    let pitch = (table.bottom() - first_row + GRID_GAP) / rows.max(1) as f32;
    let next = ((top + head.height() + GRID_GAP - first_row) / pitch)
        .ceil()
        .max(0.0);
    let band_bottom = first_row + next * pitch;
    if head.top() >= top || table.bottom() <= band_bottom {
        return;
    }
    // The titles at the band's foot.
    let titles_top = band_bottom - GRID_GAP - head.height();
    let dy = titles_top - head.top();
    let pal = theme::pal(ui);
    let painter = ui.painter();
    painter.rect_filled(
        // As wide and as deep as egui's row stripes, which reach 2 pt past
        // the table at each side and half the gap above and below a row,
        // so no hidden row's stripe edges show round it.
        egui::Rect::from_x_y_ranges(
            table.x_range().expand(2.0),
            top..=band_bottom - GRID_GAP / 2.0,
        ),
        0.0,
        pal.card,
    );
    let font = egui::TextStyle::Body.resolve(ui.style());
    let down = egui::vec2(0.0, dy);
    for t in titles {
        for (words, at) in [(t.name, t.name_at), (t.unit, t.unit_at)] {
            painter.text(
                at + down,
                egui::Align2::LEFT_TOP,
                words,
                font.clone(),
                pal.text_secondary,
            );
        }
    }
    // Over the rows they cover, so their hovers win.
    for t in titles {
        ui.interact(
            t.cell.translate(down),
            ui.id().with(("pinned title", t.name)),
            egui::Sense::hover(),
        )
        .on_hover_text(t.hint);
    }
}

/// The gap between the table's rows, points.
const GRID_GAP: f32 = 3.0;

/// The dialog for saving the run as a CSV file, starting in `dir`.
pub fn csv_dialog(dir: &std::path::Path) -> rfd::FileDialog {
    let stamp: String = timegrapher_core::recorder::utc(std::time::SystemTime::now())
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'T')
        .take(15)
        .collect();
    let mut d = rfd::FileDialog::new()
        .set_title("Save the Power Reserve Test as CSV")
        .set_file_name(format!("power-reserve-{stamp}Z.csv"))
        .add_filter("CSV", &["csv"]);
    if dir.is_dir() {
        d = d.set_directory(dir);
    }
    d
}

/// The run as text for Copy and a CSV file: core's one writer, which
/// `timegrapher session` uses too.
pub use timegrapher_core::csv_report::power_reserve as results_text;

#[cfg(test)]
#[path = "reserve_tests.rs"]
mod tests;
