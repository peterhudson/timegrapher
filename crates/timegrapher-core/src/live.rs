//! Live analysis: audio arrives a block at a time and the readings follow.
//!
//! Every half second the last few seconds of audio are run through the
//! same envelope, template and beat tracker as a recording, and the beats
//! that have settled since the previous pass are added to a running beat
//! log. The template is built from the first seconds of signal, then again
//! from the first 47 s as a file's reading builds it, which are read again
//! (#1327); from then on the beat's reference point stays put. The
//! readings (rate, beat error, amplitude) are fits over the last few
//! seconds of that log, so the live screen and an analysis of the saved
//! recording read from the same kind of per-beat records.

use crate::amplitude::{self, AmplitudeWindow, UnlockWindow};
use crate::analysis::{AnalysisConfig, Clipping};
use crate::beats::{self, Beat};
use crate::breaks::Break;
use crate::clean::Cuts;
use crate::dsp::{envelope, envelope_reusing, median_f32};
use crate::measure::{self, Caveat, NoWatchReason};
use crate::profile::{self, Side, TickProfile};
use crate::timing::WindowFit;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

/// A number not handed out before ([`LiveAnalyzer::beats_gen`]).
fn fresh_gen() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub use crate::clean::GAP_S;

/// Longest stretch the tick and tock profiles can cover, seconds.
pub const MAX_PROFILE_S: f64 = 60.0;

/// Seconds of settled beats the tick and tock profiles cover when asked
/// for `seconds`: 0.5 s at the least, [`MAX_PROFILE_S`] at the most.
pub fn profile_span_s(seconds: f64) -> f64 {
    seconds.clamp(0.5, MAX_PROFILE_S)
}

/// How far back the rate's ± looks for its 10 s windows, seconds: the
/// latest unbroken run of beats, up to this long. The averaging time
/// holds too few windows to judge the rate on its own.
pub const RATE_RUN_S: f64 = 300.0;

/// The least time back from a reading's end, within the sound heard since
/// the latest break, whose 10 s windows judge whether a watch is heard
/// (`session::scatter_jitter_us`): enough for one whole window under a
/// 10 s average.
pub const SCATTER_LOOKBACK_S: f64 = 15.0;

/// How long a regular run of beats is a beat still being found, not a
/// verdict, when the scatter's look back still reaches before it: the
/// look back and the step its start is floored to, so past this the look
/// back holds the run alone and its verdict stands (#2008).
pub const FINDING_S: f64 = SCATTER_LOOKBACK_S + measure::RATE_WINDOW_STEP_S;

/// How long a regular run is a beat still being found at Average Over
/// `average_s`: as long as the reading's scatter look back can still
/// reach before it, which is the averaging time itself once that is
/// longer than [`FINDING_S`] ([`crate::session::scatter_look_back`]). At
/// 1 min, a watch put on the stand after 40 s of its noise lost its
/// "Finding the Beat" 20 s in, while the minute it is judged over still
/// held the noise: its dots vanished from the strip and the cards said
/// "No Regular Beat" until the watch outweighed it (#2178).
pub fn finding_s(average_s: f64) -> f64 {
    FINDING_S.max(average_s)
}

/// The rate windows' length and step, as every reading lays them
/// ([`measure::RATE_WINDOW_S`], [`measure::RATE_WINDOW_STEP_S`]).
const RATE_W: f64 = measure::RATE_WINDOW_S;
const RATE_STEP: f64 = measure::RATE_WINDOW_STEP_S;

/// How far back the take's rate windows are first looked for when a run
/// holds too few for the rate's ±, s: 120 s, shorter than a saved
/// reading's [`crate::session::RATE_FIRST_REACH_S`] because the run's own
/// windows are counted with the borrowed ones and most often hold nearly
/// all of them; the reach doubles from there (`session::nearest_windows`).
const RATE_FIRST_REACH_S: f64 = measure::RATE_SE_MIN_S * RATE_FIRST_REACH_SHARE;
/// [`RATE_FIRST_REACH_S`] as a share of the beats the rate's ± needs.
const RATE_FIRST_REACH_SHARE: f64 = 0.4;

use crate::stream::BeatLog;
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct LiveConfig {
    /// Beat rate (`None` guesses it), lift angle, filters and the amplitude
    /// window length.
    pub analysis: AnalysisConfig,
    /// Audio analysed on each pass, seconds.
    pub window_s: f64,
    /// Time between passes, seconds.
    pub update_s: f64,
    /// Beats louder than this many times the envelope's median count as
    /// signal; below it the watch is taken to be off the microphone.
    pub min_snr: f32,
    /// Beats kept; the oldest are dropped beyond this (about a day at
    /// 28,800 bph).
    pub max_beats: usize,
    /// Settled beats behind the tick and tock profiles, seconds, up to
    /// `MAX_PROFILE_S`. Each beat's sound is kept for that long (about 5 kB
    /// a beat at 48 kHz, 2.6 MB at 60 s and 28,800 bph).
    pub profile_s: f64,
}

/// [`LiveConfig::min_snr`]'s default: beats louder than this many times
/// the envelope's median count as signal.
pub const MIN_SNR: f32 = 4.0;

/// Two peaks within this share of a beat are one beat: the beats a pass
/// takes start this far past the last kept, and the candidates or peaks
/// they take the place of are cleared this far before them (as
/// [`beats::anchor_of`] counts a new beat).
const SAME_BEAT_BEATS: f64 = 0.5;

/// Beats taken after quiet passes that start within this many beats of
/// the last kept run on from it: the hole is filled, not a stretch too
/// quiet to follow, so no jump (Norm 88 on #2696).
const FILLED_GAP_BEATS: f64 = 1.5;

impl Default for LiveConfig {
    fn default() -> Self {
        LiveConfig {
            analysis: AnalysisConfig::default(),
            window_s: 4.0,
            update_s: 0.5,
            min_snr: MIN_SNR,
            max_beats: 700_000,
            profile_s: 3.0,
        }
    }
}

/// The figures on the live screen, over the last `average_s` seconds.
#[derive(Debug, Clone, Serialize)]
pub struct LiveReading {
    /// Audio time of the reading, seconds from the start.
    pub time_s: f64,
    pub bph: Option<u32>,
    /// The supplied beat rate (option, calibre or session file), never a guess.
    /// With no supplied rate, no-watch text gives scatter only in ms (#857).
    pub bph_set: Option<u32>,
    pub rate_s_per_day: Option<f64>,
    /// Signed beat error from the fit to the beat times (near the drop), ms.
    pub beat_error_ms: Option<f64>,
    /// Signed beat error measured from the unlock, the figure checked
    /// against tg's beat error in regress: median over the amplitude
    /// windows, ms. Positive means Tick comes late; each take starts
    /// positive ([`crate::beats::SideCheck`]).
    pub beat_error_unlock_ms: Option<f64>,
    /// Source of the displayed unlock-else-drop beat error; absent when withheld.
    pub beat_error_source: Option<crate::session::BeatErrorSource>,
    pub amplitude_deg: Option<f64>,
    /// Roughly how far `amplitude_deg` could be off from the scatter of
    /// the 2 s windows alone, as `confidence::standard_error` gives it for a
    /// recording: precision, not accuracy, since a wrong lift angle moves
    /// every amplitude together.
    pub amplitude_error_deg: Option<f64>,
    /// Why `amplitude_error_deg` is none, while the watch is heard: none
    /// whenever there is a ± (#1908). Not saved.
    #[serde(skip)]
    pub amplitude_no_pm: Option<crate::confidence::NoPm>,
    pub amplitude_even_deg: Option<f64>,
    pub amplitude_odd_deg: Option<f64>,
    /// Timing scatter of the fit, microseconds.
    pub jitter_us: Option<f64>,
    /// `jitter_us` as a share of the beat period at `bph`, 0 to 1 (see
    /// `beats::timing_scatter_fraction`); what `watch_heard` is decided on.
    pub timing_scatter_fraction: Option<f64>,
    pub beats_used: usize,
    /// Seconds the readings actually cover: from the first beat of the
    /// latest unbroken run in the averaging time to the reading's time.
    /// Shorter than the averaging time early in a session or after a gap.
    pub span_s: f64,
    /// Whether the averaging time is a whole bin ([`Cuts::whole`]): it
    /// reaches into no break or masked stretch, and each 2 s of it holds
    /// a beat. A reading that is not is over less than its averaging time.
    pub whole: bool,
    /// Beat peak over the envelope's median on the latest pass
    /// ([`signal_figure`]). `None` before a pass has found a beat, and
    /// over digital silence.
    pub snr: Option<f32>,
    /// Beats in the reading with a clipped sample in their sound, counted as
    /// `analysis::Clipping` counts them for a recording.
    pub clipped_beats: usize,
    /// `clipped_beats` as a fraction of the beats in the reading.
    pub clipped_fraction: Option<f64>,
    /// False when a regular beat was looked for and not found
    /// (`measure::watch_heard` on the fit's jitter, assessed once the
    /// averaging time holds 10 s of sound; under it, false only where the
    /// beats' sound shows no watch). Then every reading is `None`, as
    /// `analyze` leaves them out; `jitter_us`, `timing_scatter_fraction`
    /// and `bph` stay. True with no figures while the reading waits for
    /// its verdict (`listening`).
    pub watch_heard: bool,
    /// The beats of the latest run are regular on their own, but it began
    /// within [`FINDING_S`] of the reading, after silence, noise or the
    /// take's start, which the scatter's look back still holds: no
    /// figures yet, and no verdict either, until the look back holds the
    /// watch alone (#2008). Only when `watch_heard` is false.
    pub finding_beat: bool,
    /// The rate's ±, from `measure::assess` as `analyze` and `session`
    /// give theirs: the scatter of 10 s windows over the run so far,
    /// scaled to the averaging time, its noise from at least
    /// [`crate::confidence::MIN_NOISE_VALUES`] of them, borrowed from
    /// the take before the reading where the run holds fewer (#1470).
    /// `None` until the take holds that many, about
    /// [`measure::RATE_SE_MIN_S`] of beats, and when no regular beat is
    /// found.
    pub rate_error_s_per_day: Option<f64>,
    /// Why `rate_error_s_per_day` is none, from `measure::assess`: none
    /// whenever there is a ± (#1908). Not saved.
    #[serde(skip)]
    pub rate_no_pm: Option<crate::confidence::NoPm>,
    /// The rate values the take holds up to the reading to take the rate's
    /// noise from, every other 10 s window, up to the
    /// [`crate::confidence::MIN_NOISE_VALUES`] its ± needs: for a hover
    /// that says how near the ± is. Not saved.
    #[serde(skip)]
    pub rate_noise_values: usize,
    /// The run's own rate values (back to a break or a move), every other
    /// 10 s window: under [`crate::confidence::MIN_NOISE_VALUES`] the rest
    /// of those are borrowed from the take nearest it, and from it the ±
    /// reads the run's own alone. For the hover (#1950). Not saved.
    #[serde(skip)]
    pub rate_own_values: usize,
    /// The 2 s windows in the averaging time that read an amplitude, and
    /// those the take holds up to the reading, up to the
    /// [`crate::confidence::MIN_NOISE_VALUES`] its ± takes its scatter
    /// from: for a hover that says why there is no ±. Not saved.
    #[serde(skip)]
    pub amplitude_values: usize,
    #[serde(skip)]
    pub amplitude_noise_values: usize,
    /// `beat_error_unlock_ms`'s ±: the standard error of its 2 s windows
    /// in the averaging time, its noise borrowed as the amplitude's.
    pub beat_error_unlock_error_ms: Option<f64>,
    /// What limits the readings, in `measure`'s order.
    pub caveats: Vec<Caveat>,
    /// Where the reading waits for its verdict
    /// ([`measure::awaiting_verdict`]: under [`measure::SHORT_SPAN_S`] of
    /// sound since the start or the latest break, masked seconds left
    /// out, Norm on #2333), so it gives no figures yet: what that sound
    /// is counted since ([`measure::LISTENING_TITLE`], #2014). None
    /// otherwise.
    pub listening: Option<measure::HeardSince>,
    /// Whether this is the take's whole reading, given at its end by
    /// [`LiveReading::at_whole_end`], rather than the engine's last
    /// averaging time: its beats and span are then the whole stretch's,
    /// each side of a break fitted apart. Not saved.
    #[serde(skip)]
    pub whole_take: bool,
}

/// Whether a stretch holds no beat at all: no beat rate found, or none
/// of its `beats_used` beats in it (an opened recording of silence, a
/// beat rate just set anew). The one rule for the app's cards and chip
/// and a reading's own caveats (Vernon on #2319).
pub fn no_beat(bph: Option<u32>, beats_used: usize) -> bool {
    bph.is_none() || beats_used == 0
}

impl LiveReading {
    /// Whether this reading's stretch holds no beat at all ([`no_beat`]).
    pub fn no_beat(&self) -> bool {
        no_beat(self.bph, self.beats_used)
    }

    /// The beat rate heard over this reading (#2223): from its rate, on
    /// the clock it is shown on, read against `bph`, with the rate's ±.
    /// None with no rate or no beat rate.
    pub fn measured(&self) -> Option<crate::timing::MeasuredRate> {
        if let Some(o) = measure::off_standard(&self.caveats) {
            return Some(o.measured());
        }
        crate::timing::MeasuredRate::of(self.bph?, self.rate_s_per_day, self.rate_error_s_per_day)
    }

    /// This reading, in a lock judged off every standard rate on Auto
    /// ([`LiveAnalyzer::lock_off_standard`], Norm on #2223 and #2316), as
    /// `analyze` and `session` read it: its rate and ± are left out and
    /// the caveat `off_standard_rate` gives the beat rate heard. A reading
    /// with no rate (one read off already) is left as it is. The lock is
    /// judged by the caller; this never judges it.
    pub fn read_off_standard(&mut self) {
        // With no rate to read, as a reading read off already is, nothing
        // is read again: any caveat it has stands.
        let (Some(bph), Some(_)) = (self.bph, self.rate_s_per_day) else {
            return;
        };
        let (rate, se) = (self.rate_s_per_day, self.rate_error_s_per_day);
        let Some(o) = crate::timing::OffStandard::reading(bph, rate, se) else {
            return;
        };
        self.caveats
            .retain(|c| !matches!(c, Caveat::OffStandardRate(_)));
        self.rate_s_per_day = None;
        self.rate_error_s_per_day = None;
        self.rate_no_pm = None;
        measure::add(&mut self.caveats, Caveat::OffStandardRate(o));
    }

    /// This reading, at a take's end, as the take's whole reading `whole`
    /// (`session`'s, [`crate::session::measure_together`]) gives it, where
    /// `whole` ends where this reading does and the averaging time
    /// `average_s` holds the whole stretch it reads: there the last
    /// `average_s` and the whole take are one fact, so its figures, their
    /// ±s, why one has none, the caveats, and the beats and span they rest
    /// on (across any pause, not the latest unbroken run) are `whole`'s
    /// alone, and a
    /// take's cards at its end give what its Watches row gives, to the last
    /// bit (#2073, Norm). The engine corrects a rate fitted on the sound's
    /// time by the clock's slope, where `session` fits it on the clock's
    /// time: the same rate, but not the same float. A watch still being
    /// found at the end is read the same: whether a run is read is the
    /// whole's to say, so the stopped take reads as `analyze` does, figures
    /// or no regular beat with its reason (Norm on #2257). Where `whole`
    /// hears no watch, so does any reading at its end, over any averaging
    /// time, with the whole's reason (Walter 46 and Norm on #2311). One
    /// still waiting for 10 s heard stays without figures, on the whole's
    /// beats, span and caveats (#2333). Otherwise,
    /// with a shorter averaging time, or no watch heard nor being found,
    /// this reading stands; one still being found is then read as its own
    /// span's saved read gives it ([`Self::read_as_saved`]).
    #[must_use]
    pub fn at_whole_end(self, whole: &crate::session::Measurement, average_s: f64) -> Self {
        let ends = whole.end_s == self.time_s;
        let holds = ends && whole.start_s >= self.time_s - average_s;
        // A whole that hears no watch reads no run anywhere in it, so no
        // shorter span of it reads one either, whatever live last said
        // there (Norm's ruling and Walter 46 on #2311).
        if ends && !whole.watch_heard {
            return Self {
                jitter_us: whole.jitter_us,
                caveats: whole.caveats.clone(),
                finding_beat: false,
                listening: None,
                whole_take: true,
                ..as_file::without_figures(self)
            };
        }
        let shown = self.watch_heard || self.finding_beat;
        if !holds || !shown {
            return self;
        }
        // Under 10 s heard the whole waits too: no figures, and the beats,
        // span and caveats are the whole's, as its row gives them (#2333).
        if self.listening.is_some() {
            return Self {
                jitter_us: whole.jitter_us,
                beats_used: whole.beats_fitted,
                span_s: whole.end_s - whole.start_s - whole.masked_s,
                caveats: whole.caveats.clone(),
                whole_take: true,
                ..self
            };
        }
        let off = measure::off_standard(&self.caveats).is_some();
        let c = whole.confidence;
        let mut r = Self {
            watch_heard: true,
            finding_beat: false,
            rate_s_per_day: whole.rate_s_per_day,
            rate_error_s_per_day: c.and_then(|c| c.rate.se),
            rate_no_pm: c.and_then(|c| c.rate.no_pm),
            amplitude_deg: whole.amplitude_deg,
            amplitude_error_deg: c.and_then(|c| c.amplitude.se),
            amplitude_no_pm: c.and_then(|c| c.amplitude.no_pm),
            amplitude_even_deg: whole.amplitude_even_deg,
            amplitude_odd_deg: whole.amplitude_odd_deg,
            beat_error_ms: whole.beat_error_ms,
            beat_error_unlock_ms: whole.beat_error_unlock_ms,
            beat_error_source: whole.beat_error_source,
            beat_error_unlock_error_ms: c.and_then(|c| c.beat_error.se),
            jitter_us: whole.jitter_us,
            beats_used: whole.beats_fitted,
            span_s: whole.end_s - whole.start_s - whole.masked_s,
            caveats: whole.caveats.clone(),
            whole_take: true,
            ..self
        };
        // A whole judged off every standard rate already (the app's whole
        // take, #2253) has no rate to read again: its caveat is the
        // verdict, kept as it is (Trevor on #2316). Else the lock's verdict
        // is this reading's, and whole's rate is read in it.
        if measure::off_standard(&whole.caveats).is_some() {
            return r;
        }
        if off {
            r.read_off_standard();
        }
        r
    }

    /// A stopped take's reading still finding the beat, as the saved read
    /// of its own span, `own` ([`crate::session::measure_together`] over
    /// the last `average_s` to this reading's time), gives it: that wait
    /// can't end once the take has, and the card's figures are its Average
    /// Over's, never the whole take's (Norm's ruling on #2311). Its
    /// figures, or no regular beat with its reason; a reading not being
    /// found stands.
    #[must_use]
    pub fn read_as_saved(self, own: &crate::session::Measurement, average_s: f64) -> Self {
        if !self.finding_beat {
            return self;
        }
        Self {
            whole_take: false,
            ..self.at_whole_end(own, average_s)
        }
    }
}

#[derive(Debug, Clone)]
pub struct LiveAnalyzer {
    fs: f64,
    cfg: LiveConfig,
    /// The most recent audio; `buf[0]` is sample `buf0` of the stream.
    buf: Vec<f32>,
    buf0: u64,
    /// The last pass's high-pass runs, which the next pass's envelope
    /// reuses where they are exactly what it would work out again.
    envelope_reuse: crate::filter::Highpass4Reuse,
    total: u64,
    next_pass: u64,
    /// Beats before this time (seconds) are final.
    settled_to: f64,
    bph: Option<u32>,
    /// Whether `bph` is the rate Auto found, not one set.
    found_bph: bool,
    /// The rate a fresh guess names instead of Auto's lock, and the
    /// passes of doubt it holds ([`LiveAnalyzer::lock_doubted`]).
    doubt: Option<(u32, u32)>,
    template: Option<crate::templates::Template>,
    /// Building the template again from the first chunk (#1327).
    rebuild: rebuild::Rebuild,
    beats: Vec<Beat>,
    /// Changes whenever `beats` do, to a number no beats of any analyzer
    /// had before ([`LiveAnalyzer::beats_gen`]).
    beats_gen: u64,
    /// Times of the settled beats whose sound clipped, oldest first.
    clipped: Vec<f64>,
    amp: Vec<AmplitudeWindow>,
    next_amp_s: Option<f64>,
    /// Tick and tock sounds over the latest settled beats.
    profiles: [Option<TickProfile>; 2],
    /// Each settled beat's envelope window for the profiles: time, even
    /// side, the template it was cut on ([`Self::profile_window_at`]),
    /// samples. Oldest first.
    snippets: VecDeque<(f64, bool, UnlockWindow, Vec<f32>)>,
    /// The take's one sample of beat sound, spread evenly over everything
    /// heard ([`crate::sound_sample`]): each kept beat's time, even side
    /// and window. The watch verdict reads it, as a saved reading does.
    sample: crate::sound_sample::SoundSample<Vec<f32>>,
    snr: Option<f32>,
    /// Passes in a row with no signal.
    quiet_passes: u32,
    /// The step ([`timing_step`]) the rate was last guessed over the held
    /// sound in, and the rate ([`Self::quiet_peaks`]).
    held_guess: HeldGuess,
    /// Where beats were kept by the timing alone (Norm 72's path (b)),
    /// seconds, oldest first: a reading across a break reads none of
    /// them ([`Self::timing_kept_across_break`]).
    by_timing: Vec<(f64, f64)>,
    /// Beats taken after the sound they stand in had passed, from and
    /// taken at, seconds: a lock by the timing's judged 10 s, refused
    /// passes filled. A reading ending before they were taken gives no
    /// figures, as live gave none then ([`Self::taken_after`]).
    taken_late: Vec<(f64, f64)>,
    /// For display only: the peaks found in passes too quiet to log, each
    /// numbered from the first by the rate guessed then, the newest
    /// [`CANDIDATES_KEPT`]. Nothing is measured from them.
    candidates: VecDeque<Beat>,
    /// The beat rate the logged beats were numbered at, kept when a long
    /// silence lets a guessed rate go, so readings back in the log still
    /// fit.
    logged_bph: Option<u32>,
    /// The rate an imported beat log on Auto only guessed, where it heard
    /// no watch ([`BeatLog::rate_guessed`]): its peaks are numbered at it,
    /// so readings fit them at it and judge them as the take's reading
    /// does, but it is no beat rate heard (Norm on #2548), so neither
    /// [`Self::bph`] nor a reading's `bph` gives it.
    guessed_bph: Option<u32>,
    /// Whether the whole of an imported log with a [`Self::guessed_bph`]
    /// is heard as a watch by its verdict: the rate is then heard, though
    /// listening never locked on at it (Norm on #2548, #2584).
    guessed_heard: bool,
    /// Whether an imported beat log's lock was judged off every standard
    /// rate on Auto, as a take's reading judges it
    /// ([`crate::analysis::lock_off_standard`], #2327): the verdict of
    /// its beats, which no lock of this engine's holds.
    log_off_standard: bool,
    /// Whether an imported beat log's first chunk was read with the
    /// template a short window gave ([`BeatLog::lock_template_kept`],
    /// #1503): its readings carry the caveat a take's reading does.
    log_template_kept: bool,
    /// Known jumps in an imported beat log. Replacing position/settling
    /// boundaries must not erase these intrinsic discontinuities.
    intrinsic_breaks: Vec<f64>,
    /// The jumps of an imported beat log whose sides were named by the beat
    /// count alone ([`BeatLog::by_count`]): a reading after one says so.
    by_count: Vec<f64>,
    /// Intrinsic jumps and caller-supplied stretch boundaries, oldest first:
    /// readings never fit across one.
    breaks: Vec<f64>,
    /// Stretches masked out of the readings by hand, start and end in
    /// seconds, sorted and apart: cut like breaks, and nothing read in
    /// them.
    masked: Vec<(f64, f64)>,
    /// Whether the sound card's clock is corrected, for the caveats.
    clock_known: bool,
    /// The take's clock the rates are corrected on
    /// ([`Self::set_rate_clock`]); none, the rates as heard.
    rate_clock: Option<crate::clock::ClockFit>,
    /// Tick and Tock told apart across each jump by their sound, as a
    /// whole file's reading tells them. Readings that name a side are left
    /// out until it has, and in a stretch it never could.
    sides: beats::SideCheck,
    /// How the beats already given were renumbered
    /// ([`LiveAnalyzer::follow_numbering`]).
    numbering: numbering::Numbering,
    /// The reading as it was before a beat rate change started it again,
    /// still listening at its own rate, so going back brings every beat
    /// back (#1949; [`held::Held`]).
    held: held::Held,
    /// Until the template is built again (#1327), the figures come from
    /// everything heard read again as a file reads it (#1987;
    /// [`as_file::AsFile`]).
    as_file: as_file::AsFile,
    /// Auto's locks so far, so a pause puts back the one that read the
    /// watch ([`locks::Locks`], #2112).
    locks: locks::Locks,
}

/// Good beats looked at for a step in their timing ([`beats::jumps`]) on
/// each pass: enough for its typical intervals, and the beats around a
/// step.
const JUMP_LOOK: usize = 4 * beats::MIN_SIDE_BEATS + beats::JUMP_CONTEXT;

/// How many candidate peaks [`LiveAnalyzer::candidates`] keeps: about four
/// minutes at 28,800 beats per hour, more than a strip shows.
const CANDIDATES_KEPT: usize = 2000;

/// The share of a window's beats at Auto's locked rate under which a pass
/// asks a fresh guess ([`LiveAnalyzer::lock_doubted`]). It only decides
/// when to ask; the guess decides. A watch locked on at twice its rate
/// has every other beat empty: 0.5 to 0.67 on the #1617 put-back. On the
/// corpus takes heard live at their own rate (about 31,600 passes, the
/// low-wind Peacock and the dying YM42 excerpt among them), the lowest
/// was 0.70 and the 1st percentile 0.83 or more; the 12 passes under 0.75
/// all guessed the locked rate.
const LOCK_GOOD_SHARE: f64 = 0.75;

/// The doubt that lets Auto's lock go, seconds: passes of doubt times
/// the time between passes ([`LiveAnalyzer::lock_doubted`]), six passes
/// at the default half second. Three times the longest doubt seen on a
/// right lock (two passes, in the #1617 lift-off's noise; none on the
/// corpus), and short beside the 10 s a regular beat is judged on.
const RELOCK_S: f64 = 3.0;

impl LiveAnalyzer {
    pub fn new(sample_rate: u32, cfg: LiveConfig) -> Self {
        LiveAnalyzer {
            fs: sample_rate as f64,
            bph: cfg.analysis.bph,
            found_bph: false,
            doubt: None,
            cfg,
            buf: Vec::new(),
            buf0: 0,
            envelope_reuse: Default::default(),
            total: 0,
            next_pass: 0,
            settled_to: 0.0,
            template: None,
            rebuild: Default::default(),
            held: Default::default(),
            as_file: Default::default(),
            locks: Default::default(),
            beats: Vec::new(),
            beats_gen: fresh_gen(),
            clipped: Vec::new(),
            amp: Vec::new(),
            next_amp_s: None,
            profiles: [None, None],
            snippets: VecDeque::new(),
            sample: Default::default(),
            sides: beats::SideCheck::default(),
            numbering: Default::default(),
            snr: None,
            quiet_passes: 0,
            held_guess: HeldGuess::default(),
            by_timing: Vec::new(),
            taken_late: Vec::new(),
            candidates: VecDeque::new(),
            logged_bph: None,
            guessed_bph: None,
            guessed_heard: false,
            log_off_standard: false,
            log_template_kept: false,
            intrinsic_breaks: Vec::new(),
            by_count: Vec::new(),
            breaks: Vec::new(),
            masked: Vec::new(),
            clock_known: false,
            rate_clock: None,
        }
    }

    /// Readings over a whole recording analysed at once (`stream::analyze_file`),
    /// so a file can be looked at on the same screen as a live watch.
    pub fn from_log(log: BeatLog, cfg: LiveConfig) -> Self {
        let mut a = LiveAnalyzer::new(log.sample_rate, cfg);
        a.log_off_standard = crate::analysis::lock_off_standard(a.cfg.analysis.bph, &log);
        a.log_template_kept = log.lock_template_kept;
        a.cfg.analysis.amplitude.lift_deg = log.lift_deg;
        a.cfg.analysis.amplitude.escapement = log.escapement;
        a.total = (log.duration_s * a.fs).round() as u64;
        a.settled_to = log.duration_s;
        // A log of sound with no beat found carries 0 for its rate: no
        // beats means no rate, and 0 bph is not one (#2181). On Auto, a
        // rate only guessed, where no watch was heard, is no rate either
        // (Norm on #2548): live takes one only from its lock, and this
        // only where listening would have locked on at the log's rate
        // ([`BeatLog::rate_guessed`]). Its peaks keep the rate they are
        // numbered at, to be read at.
        let numbered = (log.bph > 0).then_some(log.bph);
        let guessed = log.rate_guessed && a.cfg.analysis.bph.is_none();
        a.bph = numbered.filter(|_| !guessed);
        a.logged_bph = a.bph;
        a.guessed_bph = numbered.filter(|_| guessed);
        // The clean beats' sound the log kept, each with its side: the
        // verdict's sample, and the profiles' recent span.
        let mut kept = log.snippets.into_iter().peekable();
        for b in &log.beats {
            while kept.next_if(|s| s.0 < b.time - 1e-9).is_some() {}
            if let Some(s) = kept.next_if(|s| (s.0 - b.time).abs() < 1e-9) {
                let even = b.index.rem_euclid(2) == 0;
                a.sample.push(s.0, even, s.1.clone());
                a.snippets.push_back((s.0, even, UnlockWindow::SHORT, s.1));
            }
        }
        a.beats = log.beats;
        a.beats_gen = fresh_gen();
        a.amp = log.amplitude_windows;
        // In order of midpoint, as listening keeps them, so a reading finds
        // its stretch's windows by halving ([`Self::amp_within`]). The
        // engine writes them so; the sort only moves a log that isn't.
        a.amp.sort_by(|x, y| amp_mid(x).total_cmp(&amp_mid(y)));
        a.clipped = log.clipped_beats;
        a.intrinsic_breaks = log.jumps;
        a.by_count = log.by_count;
        a.set_breaks(Vec::new());
        // A watch its verdict hears, read whole, is heard at the rate its
        // beats are numbered at, though listening never locked on there
        // (Norm on #2548): one rate and one verdict on one surface.
        if a.guessed_bph.is_some() {
            let end = a.duration_s();
            let r = a.own_reading_at(end, end);
            a.guessed_heard = r.watch_heard && r.listening.is_none();
        }
        a
    }

    pub fn sample_rate(&self) -> u32 {
        self.fs as u32
    }

    pub fn config(&self) -> &LiveConfig {
        &self.cfg
    }

    /// Seconds of audio received: the take's length so far
    /// ([`crate::take_length`]).
    pub fn duration_s(&self) -> f64 {
        crate::take_length::length_s(self.total, self.fs as u32)
    }

    /// The time before which the beats are final, s: a pass leaves the
    /// newest sound, where a beat may not be complete yet, to a later
    /// one. It moves on with the sound though no beat comes in it.
    pub fn settled_s(&self) -> f64 {
        self.settled_to
    }

    /// The beat rate in use, once known.
    pub fn bph(&self) -> Option<u32> {
        self.bph.or(self.guessed_bph.filter(|_| self.guessed_heard))
    }

    /// The rate the beats are numbered at, to be read at: the rate in
    /// use, or the one they were logged at, or an imported log's guess
    /// ([`Self::guessed_bph`]).
    fn numbered_bph(&self) -> Option<u32> {
        self.bph.or(self.logged_bph).or(self.guessed_bph)
    }

    /// Every settled beat; times are seconds from the start of the audio.
    pub fn beats(&self) -> &[Beat] {
        &self.beats
    }

    /// A number that changes whenever [`Self::beats`] do, and is never
    /// the same for two different runs of beats, even across analyzers:
    /// what was drawn from the beats stands while it stays (#1857).
    pub fn beats_gen(&self) -> u64 {
        self.beats_gen
    }

    /// The peaks found while the sound was too quiet or irregular to log
    /// as beats, oldest first, for showing what was heard before a regular
    /// beat is found. They are not beats: no reading uses them.
    pub fn candidates(&self) -> Vec<Beat> {
        self.candidates.iter().copied().collect()
    }

    /// The sound of the tick and the tock (even and odd beats) over the last
    /// `profile_s` seconds of settled beats, with the unlock, drop and sound
    /// marks the engine measured on them. Empty for a file analysed at once.
    pub fn tick_profiles(&self) -> &[Option<TickProfile>; 2] {
        &self.profiles
    }

    /// Set how many seconds of settled beats the profiles cover (clamped to
    /// 0.5..=`MAX_PROFILE_S`), e.g. to follow the screen's averaging time.
    /// Beats already kept are reused, so a longer span fills in as beats
    /// arrive and a shorter one applies on the next pass.
    pub fn set_profile_span(&mut self, seconds: f64) {
        self.cfg.profile_s = seconds;
        self.in_shadow(|l| l.set_profile_span(seconds));
        self.in_view(|l| l.set_profile_span(seconds));
        self.in_held(|l| l.set_profile_span(seconds));
    }

    fn profile_span(&self) -> f64 {
        profile_span_s(self.cfg.profile_s)
    }

    /// Times of the settled beats whose sound clipped, oldest first.
    pub fn clipped_beats(&self) -> &[f64] {
        &self.clipped
    }

    pub fn amplitude_windows(&self) -> &[AmplitudeWindow] {
        &self.amp
    }

    /// The take's sample of beat sound ([`crate::sound_sample`]), oldest
    /// first, as a log keeps it ([`BeatLog::snippets`]), so a reading of
    /// the log judges a stretch's beat sound as this card does.
    pub fn snippets(&self) -> Vec<(f64, Vec<f32>)> {
        self.sample
            .items()
            .iter()
            .map(|s| (s.0, s.2.clone()))
            .collect()
    }

    /// Where Tick's and Tock's unlock sat, ms from the beat time, in the
    /// latest amplitude window to end by `t` seconds that read it (or the
    /// first after, before any has): the guide for a profile of the sound
    /// up to `t` ([`profile::from_snippets`]).
    pub fn profile_guides_at(&self, t: f64) -> [Option<f64>; 2] {
        let at = |side: fn(&AmplitudeWindow) -> Option<f64>| {
            let by = self.amp.partition_point(|w| w.end_s <= t + 1e-9);
            self.amp[..by]
                .iter()
                .rev()
                .find_map(side)
                .or_else(|| self.amp[by..].iter().find_map(side))
        };
        [at(|w| w.even_unlock_ms), at(|w| w.odd_unlock_ms)]
    }

    /// The template a profile of the sound up to `t` is cut on: the one
    /// the latest amplitude window to end by `t` was read on
    /// ([`amplitude::profile_window_at`], #1924).
    pub fn profile_window_at(&self, t: f64, beat: f64) -> UnlockWindow {
        amplitude::profile_window_at(&self.amp, t, 2.0 * beat)
    }

    /// Forget the beats and the template, keeping the audio clock running
    /// (for a new watch or a new position).
    pub fn restart(&mut self) {
        self.held = Default::default();
        self.start_again();
    }

    /// [`Self::restart`] but for the reading held from before a rate
    /// change, which stays.
    fn start_again(&mut self) {
        self.template = None;
        self.forget_rebuild();
        self.stop_reading_as_file();
        self.bph = self.cfg.analysis.bph;
        self.found_bph = false;
        self.doubt = None;
        self.logged_bph = self.bph;
        self.guessed_bph = None;
        self.guessed_heard = false;
        self.forget_locks();
        self.beats.clear();
        self.by_timing.clear();
        self.taken_late.clear();
        self.beats_gen = fresh_gen();
        self.numbering = Default::default();
        self.clipped.clear();
        self.amp.clear();
        self.next_amp_s = None;
        self.profiles = [None, None];
        self.snippets.clear();
        self.sample.clear();
        self.settled_to = self.duration_s();
        self.quiet_passes = 0;
        self.held_guess = HeldGuess::default();
        self.candidates.clear();
        self.intrinsic_breaks.clear();
        self.log_template_kept = false;
        self.by_count.clear();
        self.breaks.clear();
        self.sides = beats::SideCheck::default();
    }

    /// Start a new stretch now, for a new position: the beats so far are
    /// kept, the sound still being worked on (the watch being handled) is
    /// let go, the profiles start again, and no reading fits across the
    /// break.
    pub fn new_stretch(&mut self) {
        self.in_held(LiveAnalyzer::new_stretch);
        self.give_up_rebuild("a new stretch began first");
        self.stop_reading_as_file();
        let now = self.duration_s();
        self.breaks.push(now);
        // The count across the handling is a guess: the sides are checked
        // by their sound once the watch is heard again.
        self.check_sides_from(now);
        self.profiles = [None, None];
        self.snippets.clear();
        self.next_amp_s = None;
        self.settled_to = now;
        self.next_pass = self.total;
    }

    /// Known jumps and stretch boundaries, seconds, oldest first.
    pub fn breaks(&self) -> &[f64] {
        &self.breaks
    }

    /// The jumps of an imported beat log whose sides were named by the
    /// beat count alone, seconds, oldest first ([`BeatLog::by_count`]);
    /// none for a session heard live.
    pub fn by_count(&self) -> &[f64] {
        &self.by_count
    }

    /// Whether the beat log a recording was read into kept the template a
    /// short window gave for its first chunk
    /// ([`BeatLog::lock_template_kept`], #1503), so a log of this
    /// analyzer's beats carries it as the file's reading does; false for
    /// a session heard live, which locks on with that template.
    pub fn lock_template_kept(&self) -> bool {
        self.log_template_kept
    }

    /// The jumps in the beats alone, seconds, oldest first: those found
    /// listening, or in the beat log a recording was read into.
    pub fn jumps(&self) -> &[f64] {
        &self.intrinsic_breaks
    }

    /// Whether Tick and Tock are told apart at `t` seconds: false from a
    /// jump until the beats after it have been compared with those before
    /// by their sound, and in a stretch between two jumps too close for
    /// that. Readings that name a side are left out there.
    pub fn sides_known_at(&self, t: f64) -> bool {
        self.sides.known_at(t)
    }

    /// A jump in the beats at `t` seconds: no reading or amplitude window
    /// reaches across it, and the sides after it are checked by their
    /// sound. One found by its timing within a second of a break already
    /// made is that break, as a whole file's reading has it.
    fn jump_at(&mut self, t: f64, by_timing: bool) {
        let near = if by_timing { 1.0 } else { 1e-9 };
        if self.breaks.iter().any(|&b| (b - t).abs() < near) {
            return;
        }
        for v in [&mut self.intrinsic_breaks, &mut self.breaks] {
            v.push(t);
            v.sort_by(f64::total_cmp);
        }
        // The amplitude's windows start again from it.
        self.amp.retain(|w| !(w.start_s < t && w.end_s > t));
        // A grid not yet started (after a new position) starts no earlier
        // than the settled beats, so no window reaches back across that
        // break either.
        match self.next_amp_s {
            None => self.next_amp_s = Some(t.max(self.settled_to)),
            Some(s) if s < t => self.next_amp_s = Some(t),
            Some(_) => {}
        }
        self.check_sides_from(t);
    }

    /// Check the sides of the beats from `t` against those before, once
    /// enough of them are heard ([`beats::SideCheck::jump`]). A stretch
    /// that can never be told apart has its sounds join neither side's
    /// profile.
    fn check_sides_from(&mut self, t: f64) {
        if let Some((a, b)) = self.sides.jump(t) {
            self.snippets.retain(|s| !(a <= s.0 && s.0 < b));
            self.sample.retain(|s| !(a <= s.0 && s.0 < b));
        }
    }

    /// Once the beats after a jump have been compared with those before
    /// ([`beats::SideCheck::settle`]) and they match the other way round,
    /// number every beat from the jump on one further, which swaps the
    /// sides back, as a whole file is read. Too alike to tell, the count
    /// stands.
    fn settle_sides(&mut self) {
        let Some((t, beats::SideCall::Swapped)) = self.sides.settle() else {
            return;
        };
        let from = self.beats.iter().find(|b| b.time >= t).map(|b| b.index);
        for b in self.beats.iter_mut().filter(|b| b.time >= t) {
            b.index += 1;
        }
        self.beats_gen = fresh_gen();
        if let Some(from) = from {
            self.numbering.one_further_from(from);
        }
        for s in self.snippets.iter_mut().filter(|s| s.0 >= t) {
            s.1 = !s.1;
        }
        self.sample.swap_sides_from(t);
        for w in self.amp.iter_mut().filter(|w| w.start_s >= t) {
            w.swap_sides();
        }
    }

    /// Replace caller-supplied position/settling boundaries, retaining known
    /// jumps from the imported beat log. Distinct timestamps remain distinct;
    /// a position boundary is not evidence that a nearby jump is the same cut.
    pub fn set_breaks(&mut self, mut breaks: Vec<f64>) {
        self.in_held(|l| l.set_breaks(breaks.clone()));
        self.in_view(|l| l.set_breaks(breaks.clone()));
        self.give_up_rebuild("breaks were set first");
        breaks.extend_from_slice(&self.intrinsic_breaks);
        breaks.sort_by(f64::total_cmp);
        breaks.dedup();
        self.breaks = breaks;
    }

    /// Stretches masked out of the readings, start and end in seconds.
    pub fn masked(&self) -> &[(f64, f64)] {
        &self.masked
    }

    /// Replace the stretches masked out of the readings (any order;
    /// overlapping ones are joined). The beats in them are kept, for the
    /// strip, but no reading uses them or reaches across one.
    pub fn set_masked(&mut self, spans: &[(f64, f64)]) {
        let pairs: Vec<[f64; 2]> = spans.iter().map(|&(a, b)| [a, b]).collect();
        self.masked = crate::session::masked_spans(&pairs);
        self.in_shadow(|l| l.set_masked(spans));
        self.in_view(|l| l.set_masked(spans));
        self.in_held(|l| l.set_masked(spans));
    }

    /// Move the audio clock on by `seconds` with no audio, for a pause in
    /// listening: the beat log, template and readings are kept, the audio
    /// buffer starts afresh, and the beats after the pause carry on in time
    /// after a gap (which the readings don't fit across).
    pub fn skip(&mut self, seconds: f64) {
        let n = (seconds.max(0.0) * self.fs).round() as u64;
        self.let_go_held_at(self.total + n);
        self.in_held(|l| l.skip(seconds));
        self.give_up_rebuild("listening paused first");
        self.stop_reading_as_file();
        self.total += n;
        self.buf.clear();
        self.buf0 = self.total;
        self.next_pass = self.total;
        self.settled_to = self.duration_s();
        self.next_amp_s = None;
        self.quiet_passes = 0;
    }

    /// Fix the beat rate, or `None` to guess it. Starts the beat log again
    /// unless the beats are read at that rate already (or it is `None` and
    /// Auto found that rate). True when beats were heard and stand.
    pub fn set_bph(&mut self, bph: Option<u32>) -> bool {
        let heard = self.bph.is_some();
        if bph != self.cfg.analysis.bph {
            let was = std::mem::replace(&mut self.cfg.analysis.bph, bph);
            // A rate set here is given for this reading.
            self.cfg.analysis.bph_from = crate::set_rate::BphFrom::of(bph, None, None);
            // The rate the beats are already read at, or Auto where Auto
            // found that rate: the beats so far stand. Auto after a rate
            // set by hand listens for the rate afresh.
            let stands = match bph {
                Some(b) => Some(b) == self.bph,
                None => self.found_bph,
            };
            if !stands {
                if let Some(heard) = self.back_to_held(bph) {
                    return heard;
                }
                self.hold(was);
                self.start_again();
                return false;
            }
            self.in_shadow(|l| {
                l.set_bph(bph);
            });
        }
        heard
    }

    /// Say whether the lift angle is the calibre's and the sound card's
    /// clock is corrected: each unknown is a caveat.
    pub fn set_known(&mut self, lift_known: bool, clock_known: bool) {
        self.cfg.analysis.lift_known = lift_known;
        self.clock_known = clock_known;
        self.in_shadow(|l| l.set_known(lift_known, clock_known));
        self.in_view(|l| l.set_known(lift_known, clock_known));
        self.in_held(|l| l.set_known(lift_known, clock_known));
    }

    /// Correct the rates read on the recording's own clock, `clock` (its
    /// log, or its USB lines' figure), as `timegrapher session` reads them:
    /// each reading on the clock's mapping over the reading's own span, so
    /// a clock that drifts corrects each reading by its error then. None
    /// leaves them as heard, on the card's clock. A corrected clock is a
    /// known one.
    pub fn set_rate_clock(&mut self, clock: Option<&crate::clock::ClockFit>) {
        // Set every frame, so copied only when it changes.
        let same = |a: &crate::clock::ClockFit, b: &crate::clock::ClockFit| {
            let key = |c: &crate::clock::ClockFit| {
                (c.ppm, c.points, c.span_s, c.breaks.len(), c.map(c.span_s))
            };
            key(a) == key(b)
        };
        match (&self.rate_clock, clock) {
            (Some(a), Some(b)) if same(a, b) => {}
            (None, None) => {}
            _ => self.rate_clock = clock.cloned(),
        }
        self.in_shadow(|l| l.set_rate_clock(clock));
        self.in_view(|l| l.set_rate_clock(clock));
        self.in_held(|l| l.set_rate_clock(clock));
    }

    /// A clock's error over audio `from..to`, ppm fast: its mapping's
    /// slope there.
    fn clock_ppm(c: &crate::clock::ClockFit, from: f64, to: f64) -> f64 {
        if to - from < 1e-6 {
            return c.ppm;
        }
        crate::clock::ppm_of_scale((c.map(to) - c.map(from)) / (to - from))
    }

    /// Change the lift angle: windows read again at it as a kept take's ([`amplitude::relift`]).
    pub fn set_lift(&mut self, lift_deg: f64) {
        let old = self.cfg.analysis.amplitude.lift_deg;
        if lift_deg > 0.0 && lift_deg != old {
            if let Some(bph) = self.numbered_bph() {
                // A swing is two beats, at the balance's own period (#2228).
                let osc_period_s = 2.0 * crate::timing::own_beat_period_s(&self.beats, bph);
                let escapement = self.cfg.analysis.amplitude.escapement;
                amplitude::relift(&mut self.amp, osc_period_s, old, lift_deg, escapement);
                // Each profile at the new lift (`TickProfile::at_lift`): an
                // amplitude it has is scaled to it, through the same gate;
                // one with none is read from its own edges (#1539, #2228).
                for p in self.profiles.iter_mut().flatten() {
                    p.amplitude_deg = p.at_lift(osc_period_s, old, lift_deg);
                }
            }
            self.cfg.analysis.amplitude.lift_deg = lift_deg;
        }
        self.in_shadow(|l| l.set_lift(lift_deg));
        self.in_view(|l| l.set_lift(lift_deg));
        self.in_held(|l| l.set_lift(lift_deg));
    }

    /// Read for escapement `escapement` from now on (#2313): the windows
    /// kept so far read again for it as a kept take's are
    /// ([`amplitude::kept_for`]), so every reading, the ones before the
    /// change too, is the new escapement's. Nothing moves when it is the
    /// one already read for.
    pub fn set_escapement(&mut self, escapement: crate::escapement::Escapement) {
        if escapement == self.cfg.analysis.amplitude.escapement {
            return;
        }
        amplitude::kept_for(&mut self.amp, escapement);
        self.cfg.analysis.amplitude.escapement = escapement;
        self.in_shadow(|l| l.set_escapement(escapement));
        self.in_view(|l| l.set_escapement(escapement));
        self.in_held(|l| l.set_escapement(escapement));
    }

    /// Keep up to `n` beats from now on, the oldest dropped beyond them.
    pub fn set_max_beats(&mut self, n: usize) {
        self.cfg.max_beats = n;
        self.in_shadow(|l| l.set_max_beats(n));
        self.in_view(|l| l.set_max_beats(n));
        self.in_held(|l| l.set_max_beats(n));
    }

    /// The sound as it came in, from `from_s` for `len_s` seconds, while it
    /// is still held (the last few seconds).
    pub fn sound(&self, from_s: f64, len_s: f64) -> Option<&[f32]> {
        if from_s < 0.0 || len_s <= 0.0 {
            return None;
        }
        let i0 = (from_s * self.fs).round() as u64;
        let i1 = ((from_s + len_s) * self.fs).round() as u64;
        if i0 < self.buf0 || i1 > self.buf0 + self.buf.len() as u64 {
            return None;
        }
        Some(&self.buf[(i0 - self.buf0) as usize..(i1 - self.buf0) as usize])
    }

    /// Add audio. Returns true when a pass ran (the readings may have changed).
    ///
    /// The passes run at the same points of the sound whatever size of
    /// block it comes in: a block is cut where a pass is due, so a
    /// microphone's 100 ms blocks and a file's 20 ms ones find the same
    /// first template and read the same beats (#1720).
    ///
    /// While the figures are read as a file, a feed faster than real time
    /// starts no read in the background: once more than
    /// [`READ_LAG_CAP_S`] behind, the figures are read of everything heard
    /// when they are asked for (#1987).
    pub fn push(&mut self, samples: &[f32]) -> bool {
        self.push_fed(samples, true)
    }

    /// [`Self::push`] whose figures never wait for a read as a file: for a
    /// feed that must not stall, such as the app's, whose figures then
    /// trail a sped-up replay until the template is built again or it
    /// stops.
    pub fn push_without_waiting(&mut self, samples: &[f32]) -> bool {
        self.push_fed(samples, false)
    }

    fn push_fed(&mut self, samples: &[f32], wait: bool) -> bool {
        self.push_held(samples);
        let mut ran = false;
        let mut rest = samples;
        while !rest.is_empty() {
            let due = self.next_pass.saturating_sub(self.total).max(1) as usize;
            let (part, later) = rest.split_at(due.min(rest.len()));
            ran |= self.push_part(part);
            rest = later;
        }
        ran | self.as_file_after_push(samples, wait)
    }

    /// [`Self::push`] for a part of a block that reaches no further than
    /// the next pass.
    fn push_part(&mut self, samples: &[f32]) -> bool {
        self.buf.extend_from_slice(samples);
        self.total += samples.len() as u64;
        let keep = self.sound_kept();
        let mut ran = false;
        if self.total >= self.next_pass {
            self.pass();
            self.next_pass = self.total + (self.cfg.update_s * self.fs).round().max(1.0) as u64;
            ran = true;
        }
        ran |= self.rebuild_after_push(samples, ran);
        if self.buf.len() > 2 * keep {
            let cut = self.buf.len() - keep;
            self.buf.drain(..cut);
            self.buf0 += cut as u64;
        }
        ran
    }

    /// The sound held, samples: a pass's window and the most the verdict
    /// looks back over ([`FINDING_S`]), so a lock by the timing can read
    /// the beats it judged ([`Self::lock_by_timing`]).
    fn sound_kept(&self) -> usize {
        ((self.cfg.window_s + FINDING_S) * self.fs).ceil() as usize
    }

    fn pass(&mut self) {
        // The audio is lent out for the pass, which changes the rest.
        let buf = std::mem::take(&mut self.buf);
        self.pass_on(&buf);
        self.buf = buf;
    }

    /// Keep this pass's peaks between `from` and `to` as candidates,
    /// numbered on from the last kept at the `beat` guessed now.
    fn keep_candidates(&mut self, local: &[Beat], off: f64, from: f64, to: f64, beat: f64) {
        for b in local {
            let t = b.time + off;
            if t < from || t >= to {
                continue;
            }
            let index = match self.candidates.back() {
                Some(last) => last.index + beats::beats_on(t - last.time, beat),
                None => 0,
            };
            self.candidates.push_back(Beat {
                index,
                time: t,
                quality: b.quality,
            });
            if self.candidates.len() > CANDIDATES_KEPT {
                self.candidates.pop_front();
            }
        }
    }

    fn pass_on(&mut self, buf: &[f32]) {
        let fs = self.fs;
        let win = ((self.cfg.window_s * fs).ceil() as usize).min(buf.len());
        // Wait for most of a window before the first pass.
        if (win as f64) < PASS_SOUND_SHARE * self.cfg.window_s * fs {
            return;
        }
        let x = &buf[buf.len() - win..];
        let start = self.buf0 + (buf.len() - win) as u64;
        let off = start as f64 / fs;
        let end = self.total as f64 / fs;
        let a = &self.cfg.analysis.clone();
        let env = envelope_reusing(x, start, fs, &a.envelope, &mut self.envelope_reuse);

        let (bph, local) = self.beats_in(&env, x, a.bph, off);
        let beat = 3600.0 / bph as f64;
        let (from, to) = pass_span(self.settled_to, off, end, bph);
        if to <= from {
            return;
        }
        let s = snr(&env, fs, &local);
        self.snr = s;
        if self.template.is_none() {
            // Under the signal figure, the timing may still hear a watch,
            // as the reading's verdict hears it (Norm 72 on #2584).
            let (bph, local) = self.quiet_peaks(buf, &env, a.bph, (bph, local), to);
            self.quiet_pass(&local, off, from, to, 3600.0 / bph as f64);
            if self.timing_hears_at(bph, to) {
                self.lock_by_timing(buf, bph, to);
            }
            return;
        }
        // Heard by the signal figure, or else by the timing over the peaks
        // settled so far: a lock lets go only where neither hears it (Norm
        // 72 on #2584, ruling 3).
        let quick = heard_over(s, self.cfg.min_snr) || clipped_out(x, fs, &local);
        // Judged at `from`, over the beats already settled: this pass's
        // own beats are judged with them in before they are taken
        // ([`Self::counted_by_timing`]).
        if !quick && !self.timing_hears_at(bph, from) {
            self.quiet_pass(&local, off, from, to, beat);
            return;
        }
        // Auto locked on to a rate the beats don't bear out: let it go,
        // and the next pass guesses again (#1617).
        if self.lock_doubted(&env, &local) {
            self.let_go_of_guess();
            self.jump_at(to, false);
            self.settled_to = to;
            return;
        }
        let taken = match self.refused_to_fill(from, to, beat) {
            Some(fill) if fill < off + 0.25 && !quick => {
                self.take_found_again(buf, bph, (fill, to))
            }
            fill => {
                let span = (self.window_fill(fill, &local, (off, from, to), beat), to);
                self.take_heard(x, &env, &local, off, span, (bph, !quick))
            }
        };
        if !taken {
            self.quiet_pass(&local, off, from, to, beat);
        }
    }

    /// A pass's beats `local` found in its sound `x` (envelope `env`,
    /// starting `off` seconds in) at `bph`, heard as a watch's: numbered on
    /// from the last settled beat and settled from `from` to `to`, with
    /// their amplitude windows and profiles. Heard by the timing alone
    /// (`by_timing`), each beat is counted on from the one before by the
    /// time between them ([`number_peaks`]), as the timing judged them,
    /// and they are taken only where the timing still hears the watch with
    /// them in ([`timing_hears_peaks`]), so a beat the window's template
    /// miscounts in noise is never read (Norm 88 on #2696). False where
    /// they are not taken: the pass is then a quiet one.
    fn take_heard(
        &mut self,
        x: &[f32],
        env: &[f32],
        local: &[Beat],
        off: f64,
        (from, to): (f64, f64),
        (bph, by_timing): (u32, bool),
    ) -> bool {
        let beat = 3600.0 / bph as f64;
        // Number this pass's beats on from the last settled beat.
        let Some(anchor) = beats::anchor_of(local, off, from, to, self.beats.last(), beat) else {
            self.settled_to = to;
            return true;
        };
        let mut anchor_t = local[anchor].time + off;
        let (mut numbered, mut count_off) =
            beats::number_on(local, anchor, anchor_t, self.beats.last(), beat);
        if by_timing {
            // Only the beats the rate's fit keeps: a peak or a run of them
            // off the watch's beat (the window's template slid on to the
            // noise) is not taken as the watch's (Norm 88 on #2696).
            let Some(keep) = self.counted_by_timing(&mut numbered[anchor..], off, to, bph) else {
                return false;
            };
            let mut k = keep.into_iter();
            let mut i = 0;
            numbered.retain(|_| {
                i += 1;
                i <= anchor || k.next().unwrap_or(true)
            });
            if numbered.len() <= anchor {
                return false;
            }

            // Counted from the first beat kept.
            anchor_t = numbered[anchor].time + off;
            count_off = beats::count_on(anchor_t, self.beats.last(), beat).1;
        }
        // A hole the beats taken now fill is no stretch too quiet to follow.
        let gap = self.beats.last().map_or(0.0, |l| anchor_t - l.time);
        let fills = by_timing || from < self.settled_to;
        let resumed = self.quiet_passes > 0 && (!fills || gap > FILLED_GAP_BEATS * beat);
        self.quiet_passes = 0;
        // Off the count by more than a quarter of a beat, or after a
        // stretch too quiet to follow: the watch's phase moved across a
        // hole (a dropout, a knock that cost a beat), so the count is a
        // guess. It is a jump.
        if self.beats.last().is_some() && (resumed || count_off.abs() > refused::ON_COUNT_BEATS) {
            self.jump_at(anchor_t, false);
        }
        // A pass heard by the timing alone does not time again the beats
        // settled before it: at a signal figure near 2 its window's
        // template can slide on to the noise, 10 to 20 ms off the beat,
        // and the rate fit judges only its new beats (Norm 88 on #2696).
        if !by_timing {
            self.redrop_heard_blocks(&numbered[..anchor], off);
        }
        self.take_beats(x, env, &numbered[anchor..], off, to, beat);
        if by_timing {
            self.kept_by_timing(anchor_t, to, beat);
            self.candidates
                .retain(|c| c.time < anchor_t - SAME_BEAT_BEATS * beat);
        }
        self.find_jumps_and_trim();
        // Amplitude and the profiles read their degrees at the balance's
        // own period, not the set rate's (#2228); the templates are cut
        // for the set rate's, as a saved read cuts them.
        let own = crate::timing::own_beat_period_s(&numbered, bph);
        self.amplitude_pass(env, &numbered, off, (from, to), [beat, own]);
        self.update_profiles_at(to, [beat, own]);
        self.settled_to = to;
        self.take_nearest_standard();
        true
    }

    /// Beats from `from` to `to` seconds kept by the timing alone, joined
    /// to the last such stretch where they run on from it, within a `beat`.
    fn kept_by_timing(&mut self, from: f64, to: f64, beat: f64) {
        match self.by_timing.last_mut() {
            Some(last) if last.1 + beat >= from => last.1 = last.1.max(to),
            _ => self.by_timing.push((from, to)),
        }
        let first = self.beats.first().map_or(to, |b| b.time);
        let gone = self.by_timing.partition_point(|s| s.1 < first);
        self.by_timing.drain(..gone);
    }

    /// Whether a reading from `from` to `to` seconds spans a break and
    /// holds beats kept by the timing alone. The timing hears a watch
    /// only over one whole 10 s window ([`timing_hears_peaks`]), so such
    /// beats are not read across a break (Norm 88 on #2696): the reading
    /// gives no figures. Beats kept by their signal figure read across
    /// breaks as ever.
    fn timing_kept_across_break(&self, from: f64, to: f64) -> bool {
        self.breaks.iter().any(|&b| b > from && b < to)
            && self.by_timing.iter().any(|&(a, b)| a < to && b > from)
    }

    /// A pass's new beats `new` (times from `off`), heard by the timing
    /// alone: counted on by the time from the last settled beat
    /// ([`number_peaks`]), and, where the timing hears the watch over the
    /// last [`measure::SHORT_SPAN_S`] to `to` with them in, among the
    /// peaks a reading's verdict takes ([`Self::heard_peaks`]), which of
    /// them the rate's fit over those peaks keeps
    /// ([`crate::timing::fit_keeps`]). None where the timing does not hear
    /// it.
    fn counted_by_timing(
        &self,
        new: &mut [Beat],
        off: f64,
        to: f64,
        bph: u32,
    ) -> Option<Vec<bool>> {
        let mut chain: Vec<Beat> = self.beats.last().copied().into_iter().collect();
        chain.extend(new.iter().map(|b| Beat {
            time: b.time + off,
            ..*b
        }));
        number_peaks(&mut chain, bph);
        let first = usize::from(self.beats.last().is_some());
        for (b, c) in new.iter_mut().zip(&chain[first..]) {
            b.index = c.index;
        }
        let holes = self.heard_cuts();
        let since = (to - measure::SHORT_SPAN_S).max(holes.look_back_from(to));
        let mut peaks = self.heard_peaks(since, to, bph);
        // The peaks before the new beats, settled or not: those a quiet
        // pass kept where the new beats now are are not counted twice, and
        // beats settled past where a lock by the timing starts are kept.
        let beat = 3600.0 / bph as f64;
        let cut = chain
            .get(first)
            .map_or(self.settled_to, |b| b.time - SAME_BEAT_BEATS * beat);
        let settled = peaks.partition_point(|p| p.time < cut);
        peaks.truncate(settled);
        let new_from = peaks.len();
        peaks.extend(chain[first..].iter().filter(|b| b.time < to));
        number_peaks(&mut peaks, bph);
        if !timing_hears_peaks(&peaks, bph, to, &holes) {
            return None;
        }
        let keeps = crate::timing::fit_keeps(&peaks).unwrap_or_default();
        let kept = |i: usize| keeps.get(new_from + i).copied().unwrap_or(true);
        Some((0..new.len()).map(kept).collect())
    }

    /// The beats in this pass's envelope `env` of samples `x`, at the rate
    /// locked on to, or else at `bph_set` or a guessed rate, locking on to
    /// it when a watch is heard in enough of them.
    fn beats_in(
        &mut self,
        env: &[f32],
        x: &[f32],
        bph_set: Option<u32>,
        off: f64,
    ) -> (u32, Vec<Beat>) {
        let fs = self.fs;
        match (&self.template, self.bph) {
            (Some(t), Some(bph)) => (bph, t.detect_after_at(env, fs, bph, None, off).0),
            _ => {
                let bph = bph_set.unwrap_or_else(|| beats::guess_bph(env, fs));
                let escapement = self.cfg.analysis.amplitude.escapement;
                let d = crate::templates::detect_for(env, fs, bph, escapement);
                let (b, t) = (d.beats, d.template);
                if locks_on(x, env, fs, &b, self.cfg.min_snr) {
                    self.template = Some(t);
                    self.bph = Some(bph);
                    self.found_bph = bph_set.is_none();
                    self.logged_bph = Some(bph);
                    self.note_lock(self.settled_to.max(off), env);
                }
                (bph, b)
            }
        }
    }

    /// A pass with no watch heard over `from` to `to`: its peaks kept as
    /// candidates, and the lock let go after a long silence.
    fn quiet_pass(&mut self, local: &[Beat], off: f64, from: f64, to: f64, beat: f64) {
        self.keep_candidates(local, off, from, to, beat);
        self.quiet_passes += 1;
        // A long silence with a guessed rate: start over on the next
        // watch, which may beat at another rate.
        if self.quiet_passes as f64 * self.cfg.update_s >= 5.0
            && self.cfg.analysis.bph.is_none()
            && self.template.is_some()
        {
            self.let_go_of_guess();
        }
        self.settled_to = to;
        self.next_amp_s = None;
    }

    /// A quiet pass's rate and peaks before a lock: on Auto, the rate
    /// guessed over the last [`measure::SHORT_SPAN_S`] of sound held
    /// ([`held_guess`], asked once per [`timing_step`]), and the window's
    /// peaks `found` again at it where the window's own guess differs. A
    /// 4 s window's guess wanders at a low signal figure (10 dB: 36,000,
    /// 43,200, 72,000 and 14,400 among 28,800s) where 10 s of sound names
    /// the rate each time, so the peaks the timing is judged on are all at
    /// one rate. A rate set is kept.
    fn quiet_peaks(
        &mut self,
        buf: &[f32],
        env: &[f32],
        bph_set: Option<u32>,
        found: (u32, Vec<Beat>),
        to: f64,
    ) -> (u32, Vec<Beat>) {
        if bph_set.is_some() {
            return found;
        }
        let since = self.heard_cuts().look_back_from(to).max(0.0);
        let (buf0, fs, a) = (self.buf0, self.fs, &self.cfg.analysis);
        let guess = self
            .held_guess
            .at(to, || held_guess(buf, buf0, since, fs, a));
        if guess == found.0 {
            return found;
        }
        let escapement = self.cfg.analysis.amplitude.escapement;
        let d = crate::templates::detect_for(env, self.fs, guess, escapement);
        (guess, d.beats)
    }

    /// Whether the timing of the peaks heard by `end_s`, at `bph`, hears
    /// a watch ([`timing_hears_peaks`]): the peaks a reading's verdict
    /// takes ([`Self::heard_peaks`]), since the latest break or mask.
    fn timing_hears_at(&self, bph: u32, end_s: f64) -> bool {
        let holes = self.heard_cuts();
        let from = (end_s - measure::SHORT_SPAN_S).max(holes.look_back_from(end_s));
        let peaks = self.heard_peaks(from, end_s, bph);
        timing_hears_peaks(&peaks, bph, end_s, &holes)
    }

    /// Lock on at `bph` where the timing heard a watch by the pass ending
    /// at `to` (Norm 72 on #2584, ruling 2): the template and the beats
    /// found again over the sound the timing judged, from its look back,
    /// and settled from there as a lock's are, so the beats count from
    /// where they were judged. `buf` is the sound held, from `buf0`.
    fn lock_by_timing(&mut self, buf: &[f32], bph: u32, to: f64) {
        let fs = self.fs;
        let since = self.heard_cuts().look_back_from(to).max(0.0);
        let judged_from = (to - measure::SHORT_SPAN_S).max(since);
        // From a little before it, while the filters settle, as a pass
        // skips its window's start.
        let first = (((judged_from - 0.25) * fs).floor().max(0.0) as u64).max(self.buf0);
        let Some(x) = buf.get((first - self.buf0) as usize..) else {
            return;
        };
        let off = first as f64 / fs;
        let a = &self.cfg.analysis;
        let env = envelope(x, fs, &a.envelope);
        let d = crate::templates::detect_for(&env, fs, bph, a.amplitude.escapement);
        if d.beats.len() < crate::stream::LOCK_BEATS {
            return;
        }
        self.template = Some(d.template);
        self.bph = Some(bph);
        self.found_bph = a.bph.is_none();
        self.logged_bph = Some(bph);
        let from = judged_from.max(off + 0.25);
        let locks = self.locks.len();
        self.note_lock(from, &env);
        self.gather_rebuild_from(first);
        self.settled_to = from;
        // The peaks it judged are the watch's beats now, not candidates
        // besides them: a verdict counts each once.
        self.candidates.retain(|c| c.time < from);
        let beat = 3600.0 / bph as f64;
        let ran_on = self
            .beats
            .last()
            .is_some_and(|b| b.time >= from - FILLED_GAP_BEATS * beat);
        if !self.take_heard(x, &env, &d.beats, off, (from, to), (bph, true)) {
            // No beats were taken at it: no lock.
            self.locks.truncate(locks);
            self.let_go_of_guess();
            self.settled_to = to;
            return;
        }
        // Heard after sound in which no watch was heard, the beats start
        // here: no reading reaches back across where they start, as none
        // reaches across a break (Norm 88 on #2696). Not where beats
        // already settled run on into them; one the count made within a
        // second of it is that break.
        if from > since + 0.25 && !ran_on {
            self.jump_at(from, true);
        }
        self.taken_late.push((from, to));
    }

    /// Let a guessed rate go: the next pass heard guesses it afresh.
    fn let_go_of_guess(&mut self) {
        self.template = None;
        self.forget_rebuild();
        self.stop_reading_as_file();
        self.bph = None;
        self.found_bph = false;
        self.doubt = None;
    }

    /// Whether Auto's lock has stopped fitting the sound (#1617). A pass
    /// where fewer than [`LOCK_GOOD_SHARE`] of the window's beats at the
    /// locked rate are good asks a fresh guess on the window: one naming
    /// the locked rate clears the doubt, one naming another rate adds a
    /// pass to it (or starts it afresh on a third rate), and a pass with
    /// enough good beats takes one off. The lock is let go once the
    /// doubt holds [`RELOCK_S`] of passes. So a watch put back after
    /// handling noise locked Auto on to another rate (an 18,000 bph watch
    /// read at 36,000, every other beat empty) is read again at its own
    /// rate. A rate set by hand is never doubted.
    fn lock_doubted(&mut self, env: &[f32], local: &[Beat]) -> bool {
        let locked = match (self.bph, self.found_bph, self.cfg.analysis.bph) {
            (Some(b), true, None) => b,
            _ => {
                self.doubt = None;
                return false;
            }
        };
        let good = local.iter().filter(|b| b.is_good()).count();
        if local.is_empty() || good as f64 >= LOCK_GOOD_SHARE * local.len() as f64 {
            self.doubt = self.doubt.and_then(|(r, n)| (n > 1).then_some((r, n - 1)));
            return false;
        }
        let guess = beats::guess_bph(env, self.fs);
        self.doubt = match self.doubt {
            _ if guess == locked => None,
            Some((r, n)) if r == guess => Some((r, n + 1)),
            _ => Some((guess, 1)),
        };
        self.doubt
            .is_some_and(|(_, n)| n as f64 * self.cfg.update_s >= RELOCK_S)
    }

    /// The beats settled already in each block of [`beats::DROP_BLOCK_S`]
    /// this pass heard from its start, timed again as this pass puts them
    /// on their drop ([`crate::templates::Template::detect_after_at`]). A side's beats
    /// are put on their drop a block at a time, and a saved read hears the
    /// whole block. A pass that hears only the start of a block can find
    /// too few of its beats, or a mix of them on two sounds, to tell the
    /// drop, so each beat is given again by every later pass that heard its
    /// block from the start; the last of these hears the block whole, with
    /// sound after it, as a saved read does. A beat so settles up to a
    /// pass's window after it was first given.
    fn redrop_heard_blocks(&mut self, settled: &[Beat], off: f64) {
        let b = beats::DROP_BLOCK_S;
        let start = ((off + 0.25) / b).ceil() * b;
        let first = self.beats.partition_point(|x| x.time < start - 0.01);
        for x in &mut self.beats[first..] {
            let near = settled.iter().find(|y| y.index == x.index);
            if let Some(y) = near.filter(|y| (y.time + off - x.time).abs() < beats::PRE_S) {
                x.time = y.time + off;
            }
        }
    }

    /// Settles this pass's numbered beats before `to`, noting those that
    /// clipped and keeping the good ones' sound for the profiles.
    fn take_beats(
        &mut self,
        x: &[f32],
        env: &[f32],
        numbered: &[Beat],
        off: f64,
        to: f64,
        beat: f64,
    ) {
        let fs = self.fs;
        // One scan of the window finds whether anything clipped; only then
        // is each new beat looked at on its own.
        let any_clipped = Clipping::measure(x, fs, &[]).samples > 0;
        let win = self.profile_window_at(to, beat);
        for b in numbered {
            let t = b.time + off;
            if t >= to {
                break;
            }
            if let Some(last) = self.beats.last() {
                if t - last.time < 0.5 * beat || b.index <= last.index {
                    continue;
                }
            }
            self.beats.push(Beat { time: t, ..*b });
            self.beats_gen = fresh_gen();
            if any_clipped && Clipping::measure(x, fs, std::slice::from_ref(b)).beats > 0 {
                self.clipped.push(t);
            }
            if b.is_good() {
                let even = b.index.rem_euclid(2) == 0;
                if let Some(w) = profile::snippet(env, fs, b.time, win) {
                    self.snippets.push_back((t, even, win, w.to_vec()));
                }
                if let Some(w) = profile::snippet(env, fs, b.time, UnlockWindow::SHORT) {
                    self.sample.push(t, even, w.to_vec());
                    self.sides.beat(t, b.index, b.quality, w);
                }
            }
        }
    }

    /// Marks the jumps among the latest good beats, and drops the oldest
    /// beats past those kept.
    fn find_jumps_and_trim(&mut self) {
        // A step in the beats' timing within a quarter of a beat of the
        // count (a hole that cost close to a whole number of beats) is a
        // jump too, found as a whole file's reading finds one.
        let tail = beats::good_tail(&self.beats, JUMP_LOOK);
        let found: Vec<f64> = beats::jumps_among_good(tail, &[])
            .into_iter()
            .map(|p| tail[p].time)
            .collect();
        for t in found {
            self.jump_at(t, true);
        }
        if self.beats.len() > self.cfg.max_beats {
            let cut = self.beats.len() - self.cfg.max_beats;
            self.beats.drain(..cut);
            self.beats_gen = fresh_gen();
            let first = self.beats[0].time;
            let gone = self.clipped.partition_point(|&t| t < first);
            self.clipped.drain(..gone);
        }
    }

    /// Amplitude on a grid of windows that have settled by `to`.
    fn amplitude_pass(
        &mut self,
        env: &[f32],
        numbered: &[Beat],
        off: f64,
        (from, to): (f64, f64),
        beat: [f64; 2],
    ) {
        let fs = self.fs;
        let a = &self.cfg.analysis;
        let w = a.amplitude_window_s;
        // On the saved read's grid of windows from the take's start, so
        // live and saved read the same windows (#1738). The first may
        // start with the take, as a saved read's does; a later one needs
        // a beat's guard of the sound kept before it.
        let floor = if off <= 0.0 {
            0.0
        } else {
            off + beats::PRE_S + 0.01
        };
        // A grid not yet started takes the window that holds `from`; one
        // already running (or restarted at a break) takes the next.
        let on_grid = |t: f64| (t / w - 1e-9).ceil() * w;
        let start = match self.next_amp_s {
            Some(s) => on_grid(s),
            None => (from / w + 1e-9).floor() * w,
        }
        .max(on_grid(floor));
        let mut stop = start;
        while stop + w <= to {
            stop += w;
        }
        if stop > start {
            let wins = amplitude::windows_between_at(
                env,
                fs,
                numbered,
                beat.map(|b| 2.0 * b),
                (w, start - off, stop - off),
                &a.amplitude,
            );
            let new = self.amp.len();
            self.amp.extend(wins.into_iter().map(|mut win| {
                win.start_s += off;
                win.end_s += off;
                win
            }));
            // The newest window's chunk waits for the rest of its windows.
            let open = crate::stream::amplitude_chunk_of(stop - w, w);
            self.judge_amplitude(new, open);
            self.next_amp_s = Some(stop);
        } else if self.next_amp_s.is_none() {
            self.next_amp_s = Some(start);
        }
    }

    /// The amplitude windows from `changed` on, and the chunks before
    /// `open` they touch, judged as a saved read judges them (#1738): a
    /// side too faint against the same side's in its chunk withheld
    /// ([`amplitude::withhold_faint_by_chunk`], on the grid of
    /// [`crate::stream::amplitude_chunk_of`]) once the chunk is closed, then
    /// a side's edge marked on the wrong sound left out
    /// ([`amplitude::reject_side_outliers_from`]) in each window whose
    /// neighbours changed, scored against them as read; then each
    /// window's unlock beat error screened over the take so far
    /// ([`amplitude::screen_unlock_beat_error`]). A chunk judged
    /// again with more windows withholds the sides it did and any more.
    fn judge_amplitude(&mut self, changed: usize, open: usize) {
        let w = self.cfg.analysis.amplitude_window_s;
        let chunk_of = |s: f64| crate::stream::amplitude_chunk_of(s, w);
        let Some(first) = self.amp.get(changed).map(|x| chunk_of(x.start_s)) else {
            return;
        };
        // The chunk before too: the newest windows may have closed it.
        let first = first.saturating_sub(1);
        let lo = self.amp.partition_point(|x| chunk_of(x.start_s) < first);
        let hi = self.amp.partition_point(|x| chunk_of(x.start_s) < open);
        amplitude::withhold_faint_by_chunk(&mut self.amp[lo..hi], chunk_of);
        let from = if hi > lo { changed.min(lo) } else { changed };
        let span = amplitude::OUTLIER_SPAN_S;
        let mid = |x: &AmplitudeWindow| (x.start_s + x.end_s) / 2.0;
        let from_s = mid(&self.amp[from]) - span / 2.0;
        let context = self.amp.partition_point(|x| mid(x) < from_s - span / 2.0);
        amplitude::reject_side_outliers_from(&mut self.amp[context..], span, from_s);
        // Over the whole take so far, as a saved read screens it (#1977).
        amplitude::screen_unlock_beat_error(&mut self.amp, self.cfg.analysis.amplitude.escapement);
    }

    /// Judge the newest chunk's amplitude windows now, as a saved read of
    /// the sound so far judges its last chunk: for a stop, so the readings
    /// then withhold the same faint sides as the take read again
    /// (#1738). Listening on, the chunk is judged again once it closes.
    /// With Auto, the rate is the watch's again: the rate heard as a
    /// watch longest, not one a quiet stand's noise was locked on to
    /// after it (#2112, #2114).
    pub fn settle(&mut self) {
        self.read_as_file_now();
        let w = self.cfg.analysis.amplitude_window_s;
        let chunk_of = |s: f64| crate::stream::amplitude_chunk_of(s, w);
        let Some(last) = self.amp.last().map(|x| chunk_of(x.start_s)) else {
            return;
        };
        let from = self.amp.partition_point(|x| chunk_of(x.start_s) < last);
        self.judge_amplitude(from, last + 1);
        self.in_shadow(LiveAnalyzer::settle);
        self.in_held(LiveAnalyzer::settle);
        self.back_to_watchs_lock();
    }

    /// [`Self::update_profiles_at`] at one beat, for the tests.
    #[cfg(test)]
    fn update_profiles(&mut self, to: f64, beat: f64) {
        self.update_profiles_at(to, [beat; 2]);
    }

    /// The Tick and Tock profiles from the sound kept up to `to`, cut for
    /// the set rate's beat and read in degrees at the balance's own,
    /// seconds (#2228).
    fn update_profiles_at(&mut self, to: f64, [beat, own]: [f64; 2]) {
        let fs = self.fs;
        // After the windows, so those of this pass follow a swap too.
        self.settle_sides();
        let span = self.profile_span();
        while self.snippets.front().is_some_and(|f| f.0 < to - span) {
            self.snippets.pop_front();
        }
        // Until the sides are told apart there is no Tick or Tock to show.
        let sided = self.sides.pending().is_none();
        let guides = self.profile_guides_at(to);
        let win = self.profile_window_at(to, beat);
        let a = &self.cfg.analysis;
        self.profiles = [Side::A, Side::B].map(|side| {
            let even = side == Side::A;
            let w: Vec<&[f32]> = self
                .snippets
                .iter()
                .filter(|s| s.1 == even && s.2 == win)
                .map(|s| s.3.as_slice())
                .collect();
            let guide = guides[usize::from(!even)];
            profile::from_snippets(&w, fs, side, 2.0 * own, &a.amplitude, guide, win)
                .filter(|_| sided)
        });
    }

    /// Readings over the last `average_s` seconds of settled beats.
    pub fn reading(&self, average_s: f64) -> LiveReading {
        // Read as a file, to the end of the sound the newest read covered.
        if let Some(mut r) = self.reading_as_file(self.settled_to, f64::INFINITY, average_s) {
            if self.lock_off_standard(self.settled_to) {
                r.read_off_standard();
            }
            return r;
        }
        self.reading_at(self.settled_to, average_s)
    }

    /// The cuts in what has been heard: every break, as a hole of no
    /// width, and every masked stretch. Live time is true time.
    pub fn cuts(&self) -> Cuts<'static> {
        let breaks: Vec<Break> = self
            .breaks
            .iter()
            .map(|&audio_s| Break {
                audio_s,
                gap_s: 0.0,
            })
            .collect();
        Cuts::new(None, &breaks, &self.masked)
    }

    /// Under 10 s of sound (`waiting`) there is no verdict and no
    /// figures, and the reading says what the sound is counted since: an
    /// empty stand's first seconds read over 100,000 s/d when the
    /// timing's "watch" stood (#2014), and a stopped take a rate from
    /// about ten beats (#2333).
    fn listening_at(&self, waiting: bool, end_s: f64) -> Option<measure::HeardSince> {
        waiting.then(|| self.heard_since_kind(end_s))
    }

    /// What the sound heard up to `end_s` is heard since: the take's
    /// start, or the latest break ([`Cuts::heard_from`]).
    fn heard_since_kind(&self, end_s: f64) -> measure::HeardSince {
        if self.heard_cuts().heard_from(end_s) <= 0.0 {
            measure::HeardSince::Start
        } else {
            measure::HeardSince::Break
        }
    }

    /// The cuts in the sound itself: every break that is not a jump in
    /// the beats, and every masked stretch. The watch verdict looks back
    /// to the latest of them.
    fn heard_cuts(&self) -> Cuts<'static> {
        let breaks: Vec<Break> = self
            .breaks
            .iter()
            .filter(|b| !self.intrinsic_breaks.contains(b))
            .map(|&audio_s| Break {
                audio_s,
                gap_s: 0.0,
            })
            .collect();
        Cuts::new(None, &breaks, &self.masked)
    }

    /// The peaks heard from `from_s` to `to_s`: the settled beats, and
    /// the candidates where no regular beat was being logged, in time
    /// order and counted on as one run, as a saved reading's beat log
    /// holds them. With no candidates there, the settled beats as they
    /// are. Noise heard between two runs of the watch's beats is a hole
    /// in them, as a saved log holds it (its peaks there are no good
    /// beats, so no window reads them): the watch either side is read
    /// with its beats missing, not judged by the noise's scatter (Norm on
    /// #2240). Noise before the first beat, or after the latest by `to_s`,
    /// is heard as it is (#679, #680).
    fn heard_peaks(&self, from_s: f64, to_s: f64, bph: u32) -> Vec<Beat> {
        let beats = &self.beats[crate::session::stretch_beats(&self.beats, from_s, to_s)];
        // The beats heard by `to_s`: a reading of the past reads it as it
        // was heard then.
        let heard = &self.beats[..self.beats.partition_point(|b| b.time < to_s)];
        let between = match (heard.first(), heard.last()) {
            (Some(a), Some(b)) => a.time..b.time,
            _ => 0.0..0.0,
        };
        let mut peaks: Vec<Beat> = self
            .candidates
            .iter()
            .filter(|c| c.time >= from_s && c.time < to_s && !between.contains(&c.time))
            .copied()
            .collect();
        if peaks.is_empty() {
            return beats.to_vec();
        }
        peaks.extend_from_slice(beats);
        peaks.sort_by(|a, b| a.time.total_cmp(&b.time));
        number_peaks(&mut peaks, bph);
        peaks
    }

    /// Readings over the `average_s` seconds before `end_s`.
    /// On Auto, in a lock off every standard rate, it gives no rate in
    /// s/d ([`LiveReading::read_off_standard`], #2223).
    pub fn reading_at(&self, end_s: f64, average_s: f64) -> LiveReading {
        let mut r = (self.reading_as_file(end_s, end_s, average_s)).unwrap_or_else(|| {
            let own = self.own_reading_at(end_s, average_s);
            if self.timing_kept_across_break(end_s - average_s, end_s) || self.taken_after(end_s) {
                as_file::without_figures(own)
            } else {
                own
            }
        });
        if self.lock_off_standard(end_s) {
            r.read_off_standard();
        }
        r
    }

    /// A reading's drop beat error, `fit`'s, as the take's escapement gives
    /// it ([`crate::escapement::Escapement::drop_beat_error`]), adding to
    /// `caveats` the one an amplitude carries on a co-axial, where an
    /// `amplitude` is shown (#2313).
    fn drop_for(
        &self,
        fit: Option<crate::timing::TimingFit>,
        amplitude: Option<f64>,
        caveats: &mut Vec<Caveat>,
    ) -> Option<f64> {
        let escapement = self.cfg.analysis.amplitude.escapement;
        if let Some(caveat) = escapement.amplitude_caveat(amplitude.is_some()) {
            measure::add(caveats, caveat);
        }
        escapement.drop_beat_error(fit.map(|f| f.beat_error_ms))
    }

    /// Adds to `caveats` the one a reading's beat error from `source`
    /// carries, with the unlock as `figures` found it, as the take's
    /// escapement gives it
    /// ([`crate::escapement::Escapement::beat_error_caveat`]).
    fn say_beat_error(
        &self,
        caveats: &mut Vec<Caveat>,
        source: Option<crate::session::BeatErrorSource>,
        figures: &crate::session::WindowFigures,
        shown: bool,
    ) {
        let escapement = self.cfg.analysis.amplitude.escapement;
        if let Some(caveat) = escapement.beat_error_caveat(source, figures.drop_why(), shown) {
            measure::add(caveats, caveat);
        }
    }

    /// [`Self::reading_at`] from this analyzer's own beats.
    fn own_reading_at(&self, end_s: f64, average_s: f64) -> LiveReading {
        let window_from = end_s - average_s;
        let masked_s = crate::session::masked_within(&self.masked, window_from, end_s);
        let st = self.stretch_at(window_from, end_s);
        let (from, lo, hi, span_s) = (st.from, st.lo, st.hi, st.span_s);
        let holes = &st.holes;
        let bph = self.numbered_bph();
        let (wins, amp_beats) = self.amplitude_stretch(&st, end_s, average_s);
        // Fitted as every reading of a stretch is (#512). The latest run
        // holds no cut (`stretch_at` starts it after the latest one), so
        // it is fitted whole and its beat error's sign does not turn.
        let crate::session::StretchFits { fit, figures, .. } =
            crate::session::stretch_fits(&self.beats[lo..hi], bph, &[], &wins);
        let figures = match amp_beats {
            Some(r) => crate::session::stretch_fits(&self.beats[r], bph, &[], &wins).figures,
            None => figures,
        };
        let (run_from, rate_windows) = self.run_rate_windows(&st, bph, end_s);
        // The take's windows the ±s borrow their noise from (#1470): the
        // run's own rate windows when they hold enough.
        let take_rate = (!crate::session::rate_noise_enough(&rate_windows))
            .then(|| self.take_rate_windows(&st, bph, run_from, &rate_windows));
        let take_rate = take_rate.as_deref().unwrap_or(&rate_windows);
        let take_amp = self.take_amplitude_windows(&st, end_s);
        let amplitude_se =
            crate::confidence::amplitude_windows_se_or_why(wins.iter().copied(), &take_amp, |w| {
                w.mean()
            });
        let verdict = self.verdict_at(holes, bph, window_from, end_s, st.listened_s);
        let no_watch = verdict.no_watch;
        let (watch_heard, finding_beat) =
            self.heard_or_found(&verdict, fit.as_ref(), bph, (end_s, average_s), holes);
        let listening = self.listening_at(watch_heard && verdict.awaiting, end_s);
        let read = watch_heard && listening.is_none();
        let heard = |v: Option<f64>| v.filter(|_| read);
        // Figures that name a side wait until the sides are told apart.
        let sides_known = self.sides_known_at(end_s);
        let sided = |v: Option<f64>| heard(v).filter(|_| sides_known);
        let clipped_fraction = st.clipped_fraction();
        let take = measure::TakeWindows {
            rate: take_rate,
            amplitude: &take_amp,
        };
        let assessment = self.assess_at(
            &st,
            (&rate_windows, &wins, take),
            bph,
            no_watch,
            (end_s, average_s),
        );
        let mut caveats = assessment.caveats;
        let beat_error_ms = sided(self.drop_for(fit, heard(figures.amplitude_deg), &mut caveats));
        let beat_error_unlock_ms = sided(figures.beat_error_unlock_ms);
        let beat_error_source =
            crate::session::chosen_beat_error(beat_error_unlock_ms, beat_error_ms)
                .map(|(_, source)| source);
        // Said only with beats read: a reading with none, as just after
        // the beat rate is set anew, waits for beats (Walter on #2319).
        let shown = read && sides_known && !no_beat(bph, fit.map_or(0, |f| f.beats_used));
        self.say_beat_error(&mut caveats, beat_error_source, &figures, shown);
        self.window_caveats(&mut caveats, masked_s);
        let whole = holes.whole(&self.beats, window_from, end_s, GAP_S);
        LiveReading {
            bph_set: self.cfg.analysis.bph,
            time_s: end_s,
            // Never a guess: only a rate heard or set, or the rate of a
            // watch this reading's verdict hears (Norm on #2548).
            bph: self.bph.or(self.logged_bph).or(self
                .guessed_bph
                .filter(|_| watch_heard && listening.is_none())),
            rate_s_per_day: heard(fit.map(|f| f.rate_s_per_day)).map(|v| {
                self.rate_clock.as_ref().map_or(v, |c| {
                    crate::clockstore::correct_rate(v, Self::clock_ppm(c, from, end_s))
                })
            }),
            beat_error_ms,
            beat_error_unlock_ms,
            beat_error_source,
            amplitude_deg: heard(figures.amplitude_deg),
            amplitude_error_deg: heard(amplitude_se.ok()),
            amplitude_no_pm: amplitude_se.err().filter(|_| watch_heard),
            amplitude_even_deg: sided(figures.amplitude_even_deg),
            amplitude_odd_deg: sided(figures.amplitude_odd_deg),
            jitter_us: verdict.jitter_us,
            timing_scatter_fraction: verdict.timing_scatter_fraction,
            beats_used: fit.map_or(0, |f| f.beats_used),
            span_s,
            whole,
            snr: self.snr,
            clipped_beats: st.clipped_beats,
            clipped_fraction,
            watch_heard,
            finding_beat,
            rate_error_s_per_day: heard(assessment.confidence.and_then(|c| c.rate.se)),
            rate_no_pm: assessment.confidence.and_then(|c| c.rate.no_pm),
            rate_noise_values: crate::confidence::rate_value_count(take_rate.len())
                .min(crate::confidence::MIN_NOISE_VALUES),
            rate_own_values: crate::confidence::rate_value_count(rate_windows.len()),
            amplitude_values: wins.iter().filter(|w| w.mean().is_some()).count(),
            amplitude_noise_values: take_amp
                .iter()
                .filter(|w| w.mean().is_some())
                .count()
                .min(crate::confidence::MIN_NOISE_VALUES),
            beat_error_unlock_error_ms: sided(assessment.confidence.and_then(|c| c.beat_error.se)),
            caveats,
            listening,
            whole_take: false,
        }
    }

    /// The amplitude windows a reading ending at `end_s` over
    /// `average_s` is read from, with the beats they go with where those
    /// differ from the run's `st`. The amplitude, and the beat error from
    /// the unlock, which come from the same windows, are read over at
    /// least SHORT_SPAN_S: a shorter average holds a window or so, and a
    /// window that missed a side blanked the reading (Norm, #1951). The
    /// rate and the beat error from the drop keep the average chosen. No
    /// window reaches back across the latest cut: the amplitude windows'
    /// grid starts again at each cut, and `stretch_windows` keeps only
    /// windows clear of every hole, so a jump in a recording read whole
    /// falls between two.
    fn amplitude_stretch(
        &self,
        st: &Stretch,
        end_s: f64,
        average_s: f64,
    ) -> (Vec<&AmplitudeWindow>, Option<std::ops::Range<usize>>) {
        let longer =
            measure::amplitude_span_s(average_s).map(|s| self.stretch_at(end_s - s, end_s));
        // The longer stretch's own holes: a gap before the average's
        // start but within the 10 s is not in `st`'s.
        let (from, holes) = longer
            .as_ref()
            .map_or((st.from, &st.holes), |a| (a.from, &a.holes));
        let wins =
            crate::session::stretch_windows(holes, self.amp_within(from, end_s), from, end_s);
        (wins, longer.map(|a| a.lo..a.hi))
    }

    /// The amplitude windows whose midpoint lies from `from_s` up to but
    /// not at `to_s`, found by halving: the only ones
    /// [`crate::session::window_in`] can take for that stretch. `amp` is
    /// kept in order of midpoint: listening adds each pass's windows after
    /// the last, and [`Self::from_log`] sorts a log's. Filtering every
    /// window of a 65 h take for each of a trend's 4,000 readings held
    /// the window for seconds after a mask (#978).
    fn amp_within(&self, from_s: f64, to_s: f64) -> &[AmplitudeWindow] {
        let lo = self.amp.partition_point(|w| amp_mid(w) < from_s);
        let hi = self.amp.partition_point(|w| amp_mid(w) < to_s);
        &self.amp[lo..hi.max(lo)]
    }

    /// The stretch read at `end_s` over the averaging time from
    /// `window_from`.
    fn stretch_at(&self, window_from: f64, end_s: f64) -> Stretch {
        // Breaks and masked stretches cut the readings: they start again
        // at the latest one's end, and inside a masked one there is nothing
        // to read. So does a pause between beats (clean::GAP_S).
        let holes = self.cuts();
        // The sound heard over the averaging time, since the start or the
        // latest break.
        let since = holes.stretch_from(end_s).max(0.0);
        let listened_s = (end_s - window_from.max(since).max(0.0)).max(0.0);
        // Only the latest unbroken run of beats.
        let cut = holes.run_cut(&self.beats, window_from, end_s);
        let from = window_from.max(cut);
        // The stretch's beats and windows as a saved reading takes them.
        let std::ops::Range { start: lo, end: hi } =
            crate::session::stretch_beats(&self.beats, from, end_s);
        let span_s = if lo < hi {
            end_s - self.beats[lo].time.max(from)
        } else {
            0.0
        };
        let clipped_beats = self.clipped.partition_point(|&t| t <= end_s)
            - self
                .clipped
                .partition_point(|&t| t < self.beats.get(lo).map_or(end_s, |b| b.time));
        Stretch {
            holes,
            listened_s,
            from,
            lo,
            hi,
            span_s,
            clipped_beats,
        }
    }

    /// A reading's caveats of its window: the seconds masked in it, and
    /// the rebuild's, where it kept its lock template.
    fn window_caveats(&self, caveats: &mut Vec<Caveat>, masked_s: f64) {
        if masked_s > 0.0 {
            measure::add(caveats, Caveat::Masked { seconds: masked_s });
        }
        self.add_rebuild_caveat(caveats);
    }

    /// Whether a watch is heard by `verdict`, and where not, whether the
    /// run fitted as `fit` is a beat being found ([`Self::young_regular_run`]).
    /// One arriving after a pause is not heard until it is read (#2257).
    fn heard_or_found(
        &self,
        verdict: &Verdict,
        fit: Option<&crate::timing::TimingFit>,
        bph: Option<u32>,
        at: (f64, f64),
        holes: &Cuts,
    ) -> (bool, bool) {
        let Some(pause) = verdict.arriving else {
            let heard = verdict.no_watch.is_none();
            return (heard, !heard && self.young_regular_run(fit, bph, at, holes));
        };
        // Arriving: found while its run since the pause is regular, or too
        // short yet to fit, by the test the stopped read's reason uses.
        let lo = self.beats.partition_point(|b| b.time < pause);
        let hi = self.beats.partition_point(|b| b.time <= at.0);
        let good: Vec<Beat> = self.beats[lo..hi]
            .iter()
            .filter(|b| b.is_good())
            .copied()
            .collect();
        let found = bph.is_some_and(|b| {
            let run = crate::timing::fit(&good, b);
            run.is_none() || measure::regular_run(run.as_ref(), b)
        });
        (false, found)
    }

    /// Whether the run a reading ending at `end_s` is fitted on is heard
    /// on its own and began within [`FINDING_S`]: after a pause in the
    /// beats, or after the take's start, inside that time (#2008).
    fn young_regular_run(
        &self,
        fit: Option<&crate::timing::TimingFit>,
        bph: Option<u32>,
        (end_s, average_s): (f64, f64),
        holes: &Cuts,
    ) -> bool {
        let (Some(fit), Some(b)) = (fit, bph) else {
            return false;
        };
        let look_from = end_s - finding_s(average_s);
        let cut = holes.run_cut(&self.beats, look_from, end_s).max(look_from);
        let first = self.beats.partition_point(|x| x.time < cut);
        let Some(start) = self.beats.get(first).map(|x| x.time) else {
            return false;
        };
        let began_after_quiet = look_from <= 0.0 || start - look_from > GAP_S;
        // Heard on its own by the rule every reader uses: its scatter, and
        // from the doubt line up its beats' sound, which can veto (Norm:
        // stand noise scatters under 2% often, #675). Not yet judged on a
        // whole window, it says a beat is heard only where its sound says
        // a watch, not merely where nothing says otherwise (#2014).
        if !began_after_quiet || !measure::regular_run(Some(fit), b) {
            return false;
        }
        let v = self.verdict_since(holes, bph, (start, end_s), end_s - start, start);
        v.no_watch.is_none() && (v.assessed || v.beat_sound == Some(true))
    }

    /// Whether a watch is heard at `end_s`, and the beats' scatter it is
    /// judged from.
    fn verdict_at(
        &self,
        holes: &Cuts,
        bph: Option<u32>,
        window_from: f64,
        end_s: f64,
        listened_s: f64,
    ) -> Verdict {
        let heard_since = self.heard_cuts().look_back_from(end_s).max(0.0);
        self.verdict_since(holes, bph, (window_from, end_s), listened_s, heard_since)
    }

    /// [`Self::verdict_at`] over the sound heard since `heard_since`.
    fn verdict_since(
        &self,
        holes: &Cuts,
        bph: Option<u32>,
        (window_from, end_s): (f64, f64),
        listened_s: f64,
        heard_since: f64,
    ) -> Verdict {
        // Beats scattered like noise are no regular beat: no readings, as
        // `analyze` gives none. Under 10 s of sound it is not assessed.
        // The scatter is a saved reading's, from the 10 s windows over all
        // the sound heard since the latest break (a mask is skipped by the
        // windows, not a cut, #2029), not the latest
        // run's alone: a short regular run at the end of noise is no watch
        // (#679, #680). A jump in the beats is no break in the sound, so
        // the windows skip it but still look back past it. The sound heard
        // before a regular beat was found counts by its peaks (the
        // candidates), as a saved reading logs them. It looks back at
        // least SCATTER_LOOKBACK_S, so a 10 s average holds a whole window,
        // from the tiling point at or before that (#636), as session's
        // windows lie on the same tiling: so the sound before a jump in
        // the beats gets its own whole window.
        // Within that of a break, before a window can be whole, regularity
        // is not assessed; past it, no whole window is noise.
        let scatter_from = crate::session::scatter_look_back(window_from, end_s, heard_since);
        let scatter = bph.map_or_else(Vec::new, |b| {
            crate::session::scatter_windows(
                holes,
                &self.heard_peaks(scatter_from, end_s, b),
                b,
                scatter_from,
                end_s,
                crate::session::window_part_s(&self.amp),
            )
        });
        let jitter_us = crate::session::scatter_jitter_us(&scatter);
        // Judged over the sound its scatter is read from, its look back,
        // not the reading's own span: whether a watch is heard does not
        // depend on how it is averaged. A 2 s average of an empty stand
        // scattering 4% of a beat over its look back was not judged, so
        // its strip drew the noise as a watch (#1965).
        let judged_s = judged_s(!scatter.is_empty(), end_s, scatter_from, heard_since, holes);
        // Its look back always holds a whole window past a cut's first
        // SCATTER_LOOKBACK_S, before which `judged_s` is 0 (#1688).
        let assessed = measure::regularity_assessed(judged_s, true);
        let timing_scatter_fraction =
            bph.and_then(|b| crate::beats::timing_scatter_fraction(jitter_us, b));
        // Where the timing can't say, the beats' averaged sound, from the
        // take's sample of beat sound, says whether a watch is heard: over
        // the beats the scatter is read from, as a saved reading judges
        // its stretch's ([`BeatLog::beat_sound`]), not the latest run's.
        let sound_beats = crate::session::stretch_beats(&self.beats, scatter_from, end_s);
        let beat_sound = match (bph, &self.beats[sound_beats]) {
            (Some(b), [first, .., last]) if measure::beat_sound_needed(jitter_us, b, assessed) => {
                let snips: Vec<(f64, bool, &[f32])> = self
                    .sample
                    .items()
                    .iter()
                    .filter(|s| s.0 >= first.time && s.0 <= last.time)
                    .filter(|s| !crate::session::in_mask(&self.masked, s.0))
                    .map(|s| (s.0, s.1, s.2.as_slice()))
                    .collect();
                measure::stretch_beat_sound(
                    &snips,
                    first.time,
                    last.time,
                    self.fs,
                    b,
                    &self.cfg.analysis.amplitude,
                )
            }
            _ => None,
        };
        let reason = match bph {
            // Its runs from the latest break, counted from its look back:
            // a run the look back cuts is no short run (Norm on #2311).
            Some(b) => measure::no_watch_reason_of(
                jitter_us,
                b,
                (assessed, beat_sound),
                (
                    &self.beats[crate::session::stretch_beats(&self.beats, heard_since, end_s)],
                    scatter_from,
                ),
            ),
            // No beat rate found: judged on the sound it would have been
            // judged over, its look back too, as a 10 s average is (#1965).
            None => {
                let back_s = end_s
                    - scatter_from
                    - crate::session::masked_within(&self.masked, scatter_from, end_s);
                measure::regularity_assessed(listened_s.max(back_s), true)
                    .then_some(NoWatchReason::Scatter)
            }
        };
        let (no_watch, awaiting) = measure::verdict_heard(self.heard_cuts().heard_s(end_s), reason);
        Verdict {
            jitter_us,
            timing_scatter_fraction,
            arriving: self.arriving(&scatter, heard_since, end_s),
            no_watch,
            awaiting,
            assessed,
            beat_sound,
        }
    }

    /// Where the watch heard by `end_s` is arriving from, after a pause of
    /// [`ARRIVING_PAUSE_S`] or more in its good beats since `heard_since`:
    /// the first beat after it, where no `scatter` window has fitted over
    /// the beats after the pause, and the pause ended under
    /// [`SCATTER_LOOKBACK_S`] ago. A saved read's verdict rests on the
    /// windows it fits, and none fits across a pause, so the run after one
    /// is read once a window fits over it; until then it adds nothing to
    /// the figures, however long the sound before the pause (Norm on
    /// #2257). A jump in the beats, with a shorter pause or none, is not
    /// one (#1170).
    fn arriving(
        &self,
        scatter: &[crate::timing::WindowFit],
        heard_since: f64,
        end_s: f64,
    ) -> Option<f64> {
        let lo = self.beats.partition_point(|b| b.time < heard_since);
        let hi = self.beats.partition_point(|b| b.time <= end_s);
        // Walked back from the end, only as far as a pause ending within
        // the look back: the work is the look back's, not the take's.
        let since = end_s - SCATTER_LOOKBACK_S;
        let mut good = self.beats[lo..hi].iter().rev().filter(|b| b.is_good());
        let mut later = good.next()?;
        let pause = loop {
            if later.time <= since {
                return None;
            }
            let b = good.next()?;
            // A pause a mask lies in is the mask's, not the watch's (#2257).
            if later.time - b.time >= ARRIVING_PAUSE_S
                && crate::session::masked_within(&self.masked, b.time, later.time) == 0.0
            {
                break later.time;
            }
            later = b;
        };
        // A window fitted over the beats after the pause: none spans it.
        (!scatter.iter().any(|w| w.end_s > pause)).then_some(pause)
    }

    /// The beats from `from_s` up to the stretch's end: no window
    /// [`Cuts::windows`] lays from `from_s` reads an earlier one.
    fn beats_from(&self, st: &Stretch, from_s: f64) -> &[Beat] {
        let lo = self.beats[..st.hi].partition_point(|b| b.time < from_s);
        &self.beats[lo..st.hi]
    }

    /// The rate's 10 s windows over the run so far: the latest unbroken
    /// run of beats, back to a break, up to RATE_RUN_S; and where the run
    /// starts.
    fn run_rate_windows(
        &self,
        st: &Stretch,
        bph: Option<u32>,
        end_s: f64,
    ) -> (f64, Vec<WindowFit>) {
        let floor = st.from.min(end_s - RATE_RUN_S);
        let from = floor.max(st.holes.run_cut(&self.beats, floor, end_s));
        let windows = bph.map_or_else(Vec::new, |b| {
            st.holes.windows(
                self.beats_from(st, from),
                b,
                from,
                end_s,
                RATE_W,
                RATE_STEP,
                GAP_S,
            )
        });
        (from, windows)
    }

    /// The take's rate windows nearest a reading whose run from `run_from`
    /// holds the windows `run`, outside the masks and across its cuts,
    /// that the rate's ± borrows its noise from where the run holds too
    /// few (#1470): those before the run, ending by its start, then the
    /// run's own. All lie on the take's one tiling (#636).
    fn take_rate_windows(
        &self,
        st: &Stretch,
        bph: Option<u32>,
        run_from: f64,
        run: &[WindowFit],
    ) -> Vec<WindowFit> {
        bph.map_or_else(Vec::new, |b| {
            crate::session::nearest_windows(
                (run_from, run_from, run_from),
                RATE_FIRST_REACH_S,
                |a, _| {
                    let beats = self.beats_from(st, a);
                    let mut w = st
                        .holes
                        .windows(beats, b, a, run_from, RATE_W, RATE_STEP, GAP_S);
                    w.extend_from_slice(run);
                    w
                },
                crate::session::rate_noise_enough,
            )
        })
    }

    /// The take's amplitude windows up to `end_s` nearest it, as
    /// [`Self::take_rate_windows`] for the amplitude and beat error.
    fn take_amplitude_windows(&self, st: &Stretch, end_s: f64) -> Vec<&AmplitudeWindow> {
        crate::session::nearest_windows(
            (end_s, end_s, end_s),
            crate::session::AMPLITUDE_FIRST_REACH_S,
            |a, _| crate::session::stretch_windows(&st.holes, self.amp_within(a, end_s), a, end_s),
            |w: &[&AmplitudeWindow]| crate::session::noise_enough(w),
        )
    }

    /// The confidence and caveats of the reading over `st`, from the run's
    /// rate windows and the stretch's amplitude windows, its ± borrowing
    /// noise from `take`.
    fn assess_at(
        &self,
        st: &Stretch,
        (rate_windows, wins, take): (&[WindowFit], &[&AmplitudeWindow], measure::TakeWindows),
        bph: Option<u32>,
        no_watch: Option<NoWatchReason>,
        (end_s, average_s): (f64, f64),
    ) -> measure::Assessment {
        // The rate's ± is scaled to the averaging time by `measure`.
        measure::assess_in(
            rate_windows,
            wins,
            take,
            &measure::Context {
                watch_heard: no_watch.is_none(),
                no_watch_reason: no_watch.unwrap_or_default(),
                bph_heard: self.set_rate_heard(end_s, no_watch.is_none()),
                lift_known: self.cfg.analysis.lift_known,
                clock_known: self.clock_known || self.rate_clock.is_some(),
                beats: st.hi - st.lo,
                expected: bph.map_or(0.0, |b| b as f64 / 3600.0 * st.span_s),
                clipped_fraction: st.clipped_fraction().unwrap_or(0.0),
                // The time the beats stand for, each one beat long: a full
                // 10 s average is 10 s of beats, though its first and last
                // beats are one beat less apart.
                span_s: st.span_s + bph.map_or(0.0, |b| 3600.0 / b as f64),
                listened_s: st.listened_s,
                breaks: 0,
                // Tick and Tock here are named across every such jump
                // before the reading.
                sides_by_count: self.by_count.iter().filter(|&&b| b <= end_s).count(),
                beat_error_as_size: false,
                average_s: Some(average_s),
            },
        )
    }
}

/// The stretch a live reading reads: the latest unbroken run of settled
/// beats within the averaging time.
struct Stretch {
    /// The breaks and masked stretches in what has been heard.
    holes: Cuts<'static>,
    /// The sound heard over the averaging time, since the start or the
    /// latest break.
    listened_s: f64,
    /// Where the run's reading starts.
    from: f64,
    /// The run's first settled beat.
    lo: usize,
    /// One past the run's last settled beat.
    hi: usize,
    /// The time the run's beats span.
    span_s: f64,
    /// The run's beats that clipped.
    clipped_beats: usize,
}

impl Stretch {
    /// The fraction of the run's beats that clipped; none with no beats.
    fn clipped_fraction(&self) -> Option<f64> {
        (self.hi > self.lo).then(|| self.clipped_beats as f64 / (self.hi - self.lo) as f64)
    }
}

/// Whether a watch is heard, and the beats' scatter it is judged from.
struct Verdict {
    /// The median timing jitter of the 10 s windows, in µs.
    jitter_us: Option<f64>,
    /// That jitter as a fraction of a beat.
    timing_scatter_fraction: Option<f64>,
    /// Why no watch is heard; none when one is.
    no_watch: Option<NoWatchReason>,
    /// Where a watch heard again after a pause in its beats is heard from,
    /// not yet read ([`LiveAnalyzer::arriving`]): no figures, found where
    /// regular.
    arriving: Option<f64>,
    /// No verdict yet: under 10 s of sound heard
    /// ([`measure::awaiting_verdict`]). No figures then (#2014, #2333).
    awaiting: bool,
    /// Whether the scatter was judged: a whole window or more heard.
    assessed: bool,
    /// What the beats' averaged sound said, where it was asked.
    beat_sound: Option<bool>,
}

/// Whether most of the beats found clipped: a watch far too loud, whose
/// flattened peaks make the signal look weaker than it is. Its beats are
/// read (and the clipping said) rather than taken for silence.
fn clipped_out(x: &[f32], fs: f64, beats: &[Beat]) -> bool {
    beats.len() >= 8 && Clipping::measure(x, fs, beats).beat_fraction > 0.5
}

/// The signal figure of `beats` in `env`: the median beat peak over the
/// median of the envelope, as the readings give it. `None` with no beats,
/// which have no peak to measure (#2546), and where the envelope's median
/// is zero (digital silence, a muted input): neither has a figure.
pub fn signal_figure(env: &[f32], fs: f64, beats: &[Beat]) -> Option<f32> {
    snr(env, fs, beats)
}

/// Median beat peak over the median of the envelope, or `None` with no
/// beats or when that median is zero.
fn snr(env: &[f32], fs: f64, beats: &[Beat]) -> Option<f32> {
    let w = (0.001 * fs) as usize;
    let mut peaks: Vec<f32> = beats
        .iter()
        .filter_map(|b| {
            let c = (b.time * fs).round() as usize;
            let a = c.saturating_sub(w);
            let z = (c + w).min(env.len());
            (a < z).then(|| env[a..z].iter().copied().fold(0.0, f32::max))
        })
        .collect();
    if peaks.is_empty() {
        return None;
    }
    let floor = snr_floor(env);
    (floor > 0.0).then(|| median_f32(&mut peaks) / floor)
}

/// The envelope's median that [`snr`] divides by.
fn snr_floor(env: &[f32]) -> f32 {
    let mut all: Vec<f32> = env.iter().step_by(7).copied().collect();
    median_f32(&mut all)
}

/// Whether `snr` says a watch is heard: at least `min`. Digital silence,
/// with no figure, is not.
fn heard_over(snr: Option<f32>, min: f32) -> bool {
    snr.is_some_and(|s| s >= min)
}

/// Whether listening locks on to `beats`, found in a window's sound `x`
/// with envelope `env`: they stand over the noise by `min_snr`, or are
/// clipped, and there are [`crate::stream::LOCK_BEATS`] of them. The one
/// test of a rate heard on Auto before a watch's beats are judged: live's
/// lock, and a file's reading's on live's windows (#2548).
pub(crate) fn locks_on(x: &[f32], env: &[f32], fs: f64, beats: &[Beat], min_snr: f32) -> bool {
    (heard_over(snr(env, fs, beats), min_snr) || clipped_out(x, fs, beats))
        && beats.len() >= crate::stream::LOCK_BEATS
}

/// The rate listening on Auto locks on to in one pass's window of sound
/// `x`, as [`LiveAnalyzer`]'s pass reads it: its envelope, the rate it
/// guesses there, the beats at that rate, and [`locks_on`]. None where it
/// doesn't lock.
pub(crate) fn lock_rate_in(x: &[f32], fs: f64, a: &AnalysisConfig, min_snr: f32) -> Option<u32> {
    let env = envelope(x, fs, &a.envelope);
    // No beat in it can stand `min_snr` over the floor where no sample
    // does, and none clips where no sample clips: then it cannot lock,
    // at whatever rate, so no rate is guessed (the same test, sooner).
    let floor = snr_floor(&env);
    let peak = env.iter().copied().fold(0.0_f32, f32::max);
    let clips = !crate::diagnose::clipped_indices(x, crate::analysis::CLIP_LEVEL).is_empty();
    if !clips && (floor <= 0.0 || peak / floor < min_snr) {
        return None;
    }
    let bph = beats::guess_bph(&env, fs);
    let (b, _) = beats::detect(&env, fs, bph);
    locks_on(x, &env, fs, &b, min_snr).then_some(bph)
}

/// The step of [`measure::RATE_WINDOW_STEP_S`] a pass ending at `to`
/// seconds lies in: a quiet pass's rate is guessed over the held sound
/// once in each ([`held_guess`]), as the verdict's windows move on by one
/// step.
pub(crate) fn timing_step(to: f64) -> i64 {
    (to / measure::RATE_WINDOW_STEP_S).floor() as i64
}

/// The rate a quiet pass on Auto reads its peaks at, guessed over the held
/// sound ([`held_guess`]) at the first pass in each [`timing_step`] and
/// kept for the rest of that step: live's quiet passes and a file's read
/// on live's passes (`stream::LockWatch`) both keep it here.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct HeldGuess(Option<(i64, u32)>);

impl HeldGuess {
    /// The rate for a pass ending at `to` seconds: the step's, or `guess`
    /// asked once where the step is new.
    pub(crate) fn at(&mut self, to: f64, guess: impl FnOnce() -> u32) -> u32 {
        let step = timing_step(to);
        if let Some((s, g)) = self.0 {
            if s == step {
                return g;
            }
        }
        let g = guess();
        self.0 = Some((step, g));
        g
    }
}

/// The span a pass whose window starts `off` seconds in and ends at `end`
/// settles, at `bph`, after the last pass settled to `settled_to`: from a
/// quarter second into the window (the filters settling) or where the
/// last pass ended, to `(0.6 * beat).max(0.25)` before the end (beats near
/// the end may not be complete yet; they settle on a later pass). Live's
/// pass and a file's read on live's passes (`stream::LockWatch`) both take
/// their beats over it.
pub(crate) fn pass_span(settled_to: f64, off: f64, end: f64, bph: u32) -> (f64, f64) {
    let beat = 3600.0 / bph.max(1) as f64;
    (settled_to.max(off + 0.25), end - (0.6 * beat).max(0.25))
}

/// The rate guessed ([`beats::guess_bph`]) over the last
/// [`measure::SHORT_SPAN_S`] of sound `buf`, held from sample `buf0`,
/// since `since_s` seconds: what a quiet pass on Auto reads its peaks at
/// ([`LiveAnalyzer::quiet_peaks`]), and a file's read on live's passes
/// too.
pub(crate) fn held_guess(buf: &[f32], buf0: u64, since_s: f64, fs: f64, a: &AnalysisConfig) -> u32 {
    let n = ((measure::SHORT_SPAN_S * fs).ceil() as usize).min(buf.len());
    let since = ((since_s * fs).ceil().max(0.0) as u64).saturating_sub(buf0) as usize;
    let x = &buf[(buf.len() - n).max(since.min(buf.len()))..];
    beats::guess_bph(&envelope(x, fs, &a.envelope), fs)
}

/// Number `peaks`, oldest first, on from the first at `bph`: each the
/// beats after the one before ([`beats::beats_on`]), as the peaks a
/// verdict judges are counted ([`LiveAnalyzer::heard_peaks`]).
pub(crate) fn number_peaks(peaks: &mut [Beat], bph: u32) {
    let beat = 3600.0 / bph.max(1) as f64;
    for i in 1..peaks.len() {
        peaks[i].index =
            peaks[i - 1].index + beats::beats_on(peaks[i].time - peaks[i - 1].time, beat);
    }
}

/// Path (b) of the one test of a watch heard (Norm 72 on #2584): whether
/// `peaks` (numbered at `bph`) over the last [`measure::SHORT_SPAN_S`]
/// before `to` seconds hear a watch by their timing, judged as a reading
/// judges a window's beats: the window clear of `holes` and whole (a
/// good peak in each of its parts, [`crate::clean::Cuts::whole`]), so
/// regularity is assessed ([`measure::regularity_assessed`]), its timing
/// scatter that of [`crate::timing::window_fit`], and [`timing_hears`]
/// with the beats' sound unasked, so only a scatter under
/// [`crate::beats::NOISE_DOUBT_FRACTION`] hears it. One window ending at
/// the pass, so a watch that stops or is lost in noise is not heard
/// by the sound before it. Live's passes under the signal figure ask it,
/// and a file's read on live's pass grid asks it of the same peaks.
pub(crate) fn timing_hears_peaks(peaks: &[Beat], bph: u32, to: f64, holes: &Cuts) -> bool {
    let from = to - measure::SHORT_SPAN_S;
    let lo = peaks.partition_point(|b| b.time < from);
    let hi = peaks.partition_point(|b| b.time < to);
    let peaks = &peaks[lo..hi];
    let good: Vec<Beat> = peaks.iter().filter(|b| b.is_good()).copied().collect();
    let part = crate::session::window_part_s(&[]);
    let whole = holes.whole(&good, from, to, part);
    let fit = crate::timing::window_fit(peaks, bph, (from + to) / 2.0).filter(|_| whole);
    let assessed = measure::regularity_assessed(to - from, whole);
    timing_hears(fit.map(|f| f.jitter_us), bph, assessed, None)
}

/// Whether a stretch's timing hears a watch whatever its signal figure
/// (Norm 72 on #2584): its regularity `assessed` and
/// [`measure::no_watch_reason`] finding none, without asking the beats'
/// sound where the scatter is under [`crate::beats::NOISE_DOUBT_FRACTION`]
/// ([`measure::beat_sound_needed`] false), and in the doubt band only
/// where the sound was asked and shows a watch (`beat_sound`
/// `Some(true)`). The verdict's own two functions, no threshold of its
/// own.
fn timing_hears(
    jitter_us: Option<f64>,
    bph: u32,
    assessed: bool,
    beat_sound: Option<bool>,
) -> bool {
    assessed
        && measure::no_watch_reason(jitter_us, bph, assessed, beat_sound).is_none()
        && (!measure::beat_sound_needed(jitter_us, bph, assessed) || beat_sound == Some(true))
}

/// The share of a window ([`LiveConfig::window_s`]) of sound a pass
/// waits for before it reads: listening's first pass, and so its first
/// lock, comes once 3 of a 4 s window are heard. A file's reading follows
/// listening's lock on the same passes (#2548).
pub(crate) const PASS_SOUND_SHARE: f64 = 0.75;

/// Averaging times offered for the readings, seconds: the app's Average
/// Over, and what `analyze --trend-average` takes.
pub const AVERAGES: [f64; 6] = [2.0, 4.0, 10.0, 20.0, 30.0, 60.0];
/// The averaging time the app starts at, seconds.
pub const DEFAULT_AVERAGE_S: f64 = 10.0;
/// The seconds of beats the live strip shows at first: the app's strip,
/// and the strip `record --live` keeps.
pub const DEFAULT_STRIP_S: f64 = 30.0;

/// Most readings a trend over a whole take is read at: the app's charts
/// over time, and the MCP view's.
pub const TREND_POINTS: f64 = 4000.0;

/// An amplitude window's midpoint, the time [`crate::session::window_in`]
/// places it by.
fn amp_mid(w: &AmplitudeWindow) -> f64 {
    (w.start_s + w.end_s) / 2.0
}

/// The times a trend over `duration_s` seconds is read at: evenly spaced,
/// at most [`TREND_POINTS`] of them and no closer than 0.5 s, the last at
/// or before the end.
pub fn trend_times(duration_s: f64) -> Vec<f64> {
    let step = (duration_s / TREND_POINTS).max(0.5);
    let mut out = Vec::new();
    let mut t = step;
    while t <= duration_s + 1e-9 {
        out.push(t);
        t += step;
    }
    out
}

/// One reading of a trend over a take: the figures a chart over time
/// draws at `t`. A reading whose averaging time is not a whole bin (just
/// after the start, a break or a masked stretch, or over a dropout; see
/// [`LiveReading::whole`]) has no figures, since it isn't the average the
/// chart is of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrendReading {
    pub t: f64,
    pub rate_s_per_day: Option<f64>,
    pub amplitude_deg: Option<f64>,
    /// The Tick's (even beats') and the Tock's amplitude.
    pub amplitude_even_deg: Option<f64>,
    pub amplitude_odd_deg: Option<f64>,
    pub beat_error_unlock_ms: Option<f64>,
    pub beat_error_ms: Option<f64>,
    /// Each figure's standard error, as its card shows it after "±", so
    /// a chart's values box and the card agree (#1063, #1470): the rate's, the amplitude's (Tick's and Tock's take the
    /// same, as on the card) and the beat error from the unlock's.
    pub rate_error_s_per_day: Option<f64>,
    pub amplitude_error_deg: Option<f64>,
    pub beat_error_unlock_error_ms: Option<f64>,
    /// The beats were spaced like a watch's, not scattered like noise: a
    /// watch was heard. Never while the reading waits for its verdict
    /// ([`LiveReading::listening`]).
    pub heard: bool,
}

/// Keep non-overlapping readings in time order, at least one averaging time apart.
/// The microsecond tolerance preserves the grid boundary despite floating rounding.
pub fn spaced_readings<T>(readings: impl IntoIterator<Item = (f64, T)>, every_s: f64) -> Vec<T> {
    const TIME_EPS_S: f64 = 1e-6;
    let mut last = f64::NEG_INFINITY;
    readings
        .into_iter()
        .filter_map(|(t, value)| {
            if t >= last + every_s - TIME_EPS_S {
                last = t;
                Some(value)
            } else {
                None
            }
        })
        .collect()
}

impl TrendReading {
    /// The displayed beat error and its source, using the direct-reading rule.
    pub fn beat_error(&self) -> Option<(f64, crate::session::BeatErrorSource)> {
        crate::session::chosen_beat_error(self.beat_error_unlock_ms, self.beat_error_ms)
    }

    /// One source's displayed readings, leaving the other source as holes.
    pub fn beat_error_from(&self, source: crate::session::BeatErrorSource) -> Option<f64> {
        self.beat_error()
            .filter(|(_, s)| *s == source)
            .map(|(v, _)| v)
    }

    /// The trend's reading at `t` from the live reading there.
    pub fn of(t: f64, r: &LiveReading) -> Self {
        if !r.whole {
            return TrendReading {
                t,
                rate_s_per_day: None,
                amplitude_deg: None,
                amplitude_even_deg: None,
                amplitude_odd_deg: None,
                beat_error_unlock_ms: None,
                beat_error_ms: None,
                rate_error_s_per_day: None,
                amplitude_error_deg: None,
                beat_error_unlock_error_ms: None,
                heard: false,
            };
        }
        TrendReading {
            t,
            rate_s_per_day: r.rate_s_per_day,
            amplitude_deg: r.amplitude_deg,
            amplitude_even_deg: r.amplitude_even_deg,
            amplitude_odd_deg: r.amplitude_odd_deg,
            beat_error_unlock_ms: r.beat_error_unlock_ms,
            beat_error_ms: r.beat_error_ms,
            rate_error_s_per_day: r.rate_error_s_per_day,
            amplitude_error_deg: r.amplitude_error_deg,
            beat_error_unlock_error_ms: r.beat_error_unlock_error_ms,
            // A reading still waiting for its verdict (under 10 s of
            // sound, #2014) has heard no watch yet: counted as heard, an
            // empty stand opened at Average Over 2 or 4 s had its first
            // seconds' readings say a watch was found, and the strip drew
            // its noise as one (#1965).
            heard: r.beats_used > 0 && r.watch_heard && r.listening.is_none(),
        }
    }
}

impl LiveAnalyzer {
    /// The readings over the whole of what has been heard, each averaged
    /// over `average_s` ([`Self::reading_at`]), at [`trend_times`].
    pub fn trend(&self, average_s: f64) -> Vec<TrendReading> {
        if let Some(t) = self.trend_as_file(average_s) {
            return t;
        }
        trend_times(self.duration_s())
            .into_iter()
            .map(|t| TrendReading::of(t, &self.reading_at(t, average_s)))
            .collect()
    }
}

/// The shortest pause in a watch's good beats after which it is a watch
/// arriving ([`LiveAnalyzer::arriving`]), seconds: a rate window,
/// [`measure::RATE_WINDOW_S`]. A shorter pause is a beat lost at a jump or
/// a short hole, the run before it still in the window, read across it as
/// a hole (#1170, #2240); one a window long or more is the watch gone
/// (Norm on #2257). The pause live hears includes its 2 to 3.5 s re-lock,
/// so a gap of 7 to 9 s of noise sits on the line.
pub const ARRIVING_PAUSE_S: f64 = measure::RATE_WINDOW_S;

/// How long the watch verdict judges a reading ending at `end_s` over,
/// seconds, from `judged_from`, where its scatter is read from
/// ([`crate::session::scatter_look_back`]): none while no scatter window
/// fits (`fitted` false) within [`SCATTER_LOOKBACK_S`] of the latest
/// heard break, `heard_since`, or the latest of the reading's `holes`, a
/// jump in the beats too: the windows skip a jump, so until one fits after
/// it there may be none, and none is no verdict of noise (#1170). Past
/// that, having none is.
fn judged_s(fitted: bool, end_s: f64, judged_from: f64, heard_since: f64, holes: &Cuts) -> f64 {
    let cut_since = holes.stretch_from(end_s).max(heard_since);
    if !fitted && end_s - cut_since < SCATTER_LOOKBACK_S {
        0.0
    } else {
        (end_s - judged_from.max(heard_since)).max(0.0)
    }
}

mod as_file;
pub use as_file::{AS_FILE_MAX_S, READ_LAG_CAP_S};
mod held;
mod kept_trend;
mod locks;
pub use kept_trend::keep_trend_point;
mod numbering;
pub use numbering::NumberingSeen;
mod rebuild;
mod refused;
mod unheard;
pub use unheard::{heard_seconds, heard_spans, in_spans, unheard_spans};

#[cfg(test)]
mod jump_tests;

#[cfg(test)]
mod count_tests;
#[cfg(test)]
mod drop_why_tests;
#[cfg(test)]
mod escapement_tests;
#[cfg(test)]
mod sound_tests;

#[cfg(test)]
#[path = "live/live_tests.rs"]
mod tests;

#[cfg(test)]
mod relock_tests;

#[cfg(test)]
pub(crate) mod guessed_rate_tests;

#[cfg(test)]
mod quiet_watch_tests;
