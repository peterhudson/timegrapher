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
use crate::confidence;
use crate::dsp::{envelope, envelope_reusing, median_f32};
use crate::measure::{self, Caveat, NoWatchReason};
use crate::profile::{self, TickProfile};
use crate::timing::{TimingFit, WindowFit};
use std::collections::{HashMap, VecDeque};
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
/// holds too few windows to judge the rate on its own. As long as the
/// ±'s [`confidence::MIN_NOISE_VALUES`] rates need wherever the run falls
/// on the windows' grid: 300 s held one too few unless it ended on it
/// (#3809).
pub const RATE_RUN_S: f64 =
    confidence::rate_span_of(confidence::rate_windows_for(confidence::MIN_NOISE_VALUES));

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
    /// A reading withheld by the fit-span rule: a watch heard whose fitted
    /// beats span too little for a reading this long to give figures
    /// ([`measure::fit_span::enough`], #2731), so no figures. On live's own
    /// reading `watch_heard` is false; where the figures come from a read
    /// as a file (the app, `record --live`) it is false too: while that read
    /// is finding the beat of a watch back after a pause (#3520), and where
    /// the fitted beats stop early in the window, no watch heard over it
    /// then, on every path, with [`measure::NoWatchReason::StopsEarly`]
    /// (Norm 261 on #3375). Either way the verdict heard a watch, so a
    /// trend counts it as heard, as before the rule (Walter 135 on #2831).
    pub fit_waiting: bool,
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
    /// How long before the reading's end its amplitude is read over,
    /// seconds, where that is longer than the reading's own time: too few
    /// of its own 2 s windows gave it ([`figures::LiveFigures`],
    /// #3977). None otherwise. Not saved.
    #[serde(skip)]
    pub amplitude_over_s: Option<f64>,
    /// [`Self::amplitude_over_s`] for the unlock beat error.
    #[serde(skip)]
    pub unlock_over_s: Option<f64>,
    /// Why there is no amplitude where too few 2 s windows found it, for its
    /// hover (#4161). Not saved.
    #[serde(skip)]
    pub amplitude_not_found: Option<measure::AmplitudeNotFound>,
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
    /// Whether this is a saved read of a watch with no run of beats long
    /// enough to fit ([`crate::session::Measurement::no_run`]): it gives
    /// no figures, the amplitude its windows read included, and has no
    /// `beats_used`. Not saved.
    #[serde(skip)]
    pub no_run: bool,
    /// Whether this waits for its verdict ([`LiveReading::listening`]) over
    /// good beats that no fit reads, as one side's alone at half the beat
    /// rate set: beats all the same ([`Self::no_beat`], #4439). So too where
    /// the whole take's read fits none: under 10 s heard no run of 10 s can
    /// be, masked or not (Norm 263 on #4466). Not saved.
    #[serde(skip)]
    pub unfitted: bool,
}

/// Whether a stretch holds no beat at all: no beat rate found, or none
/// of its `beats_used` beats in it (an opened recording of silence, a
/// beat rate just set anew). The one rule for the app's cards and chip
/// and a reading's own caveats (Vernon on #2319).
pub fn no_beat(bph: Option<u32>, beats_used: usize) -> bool {
    bph.is_none() || beats_used == 0
}

impl LiveReading {
    /// Whether this reading's stretch holds no beat at all ([`no_beat`]):
    /// a beat being found holds beats, though none is fitted yet, as just
    /// after a mask (Norm 260 on #3363), and so does one side heard alone,
    /// which no fit reads (#4355), under 10 s of it too
    /// ([`Self::unfitted`]). One read as no watch at a rate
    /// only guessed gives no beat rate, but its beats were found, and its
    /// own reason says why it has no figures (Walter 303 on #4115, #4143).
    pub fn no_beat(&self) -> bool {
        let reason = measure::no_watch_reason_in(&self.caveats);
        let unfitted = self.unfitted
            || self.finding_beat
            || reason == Some(measure::NoWatchReason::EverySecondBeat);
        no_beat(
            self.bph.or(reason.map(|_| 0)),
            usize::from(unfitted).max(self.beats_used),
        )
    }

    /// Why this reading's no-watch reason means no watch
    /// ([`NoWatchReason::why_text`], #2119), and at a rate only guessed
    /// what would help ([`measure::GUESSED_RATE_HELP`], #4143).
    pub fn no_watch_why(&self) -> Option<String> {
        let reason = measure::no_watch_reason_in(&self.caveats).unwrap_or_default();
        let why = reason.why_text()?;
        Some(match self.bph {
            None if self.beats_used > 0 && reason != NoWatchReason::RateGuessed => {
                format!("{why} {}", measure::GUESSED_RATE_HELP)
            }
            _ => why,
        })
    }

    /// What the figures of a reading ending in another watch's part of its
    /// take say in their place ([`Caveat::OtherRateHeard`]).
    pub fn other_rate(&self) -> Option<measure::Wait> {
        let heard = self.caveats.iter().find_map(|c| match c {
            Caveat::OtherRateHeard { heard, .. } => Some(*heard),
            _ => None,
        })?;
        self.bph
            .map(|read_at| measure::Wait::OtherRate { heard, read_at })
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

    /// Whether `whole` ends at `time_s`, and whether `average_s` before
    /// then holds the whole stretch it reads.
    fn ends_and_holds(
        whole: &crate::session::Measurement,
        time_s: f64,
        average_s: f64,
    ) -> (bool, bool) {
        let ends = whole.end_s == time_s;
        (ends, ends && whole.start_s >= time_s - average_s)
    }

    /// Whether [`Self::at_whole_end`] may give `whole`'s figures for a
    /// reading at `time_s` over `average_s`. Where not, the reading would
    /// stand as it is, so it need not be worked out to ask (#4274).
    pub fn may_be_whole(whole: &crate::session::Measurement, time_s: f64, average_s: f64) -> bool {
        let (ends, holds) = Self::ends_and_holds(whole, time_s, average_s);
        holds || (ends && !whole.watch_heard)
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
    /// beats, span and caveats (#2333). So does one whose whole has no run
    /// of beats long enough to fit ([`LiveReading::no_run`], Norm 262 on
    /// #3698). Otherwise, with a shorter averaging time, or no watch heard
    /// nor being found, this reading stands; one still being found is then
    /// read as its own span's saved read gives it ([`Self::read_as_saved`]).
    #[must_use]
    pub fn at_whole_end(self, whole: &crate::session::Measurement, average_s: f64) -> Self {
        let (ends, holds) = Self::ends_and_holds(whole, self.time_s, average_s);
        // A whole that hears no watch reads no run anywhere in it, so no
        // shorter span of it reads one either, whatever live last said
        // there (Norm's ruling and Walter 46 on #2311).
        if ends && !whole.watch_heard {
            return Self {
                jitter_us: whole.jitter_us,
                caveats: whole.caveats.clone(),
                finding_beat: false,
                fit_waiting: false,
                listening: None,
                whole_take: true,
                ..as_file::without_figures(self)
            };
        }
        let shown = self.watch_heard || self.finding_beat;
        if !holds || !shown {
            return self;
        }
        let span_s = whole.end_s - whole.start_s - whole.masked_s;
        // Under 10 s heard the whole waits too: no figures, and the beats,
        // span and caveats are the whole's, as its row gives them (#2333).
        if self.listening.is_some() {
            return Self {
                jitter_us: whole.jitter_us,
                beats_used: whole.beats_fitted,
                span_s,
                caveats: whole.caveats.clone(),
                whole_take: true,
                unfitted: self.unfitted || whole.no_run(),
                ..self
            };
        }
        let off = measure::off_standard(&self.caveats).is_some();
        let c = whole.confidence;
        let mut r = Self {
            watch_heard: true,
            finding_beat: false,
            fit_waiting: false,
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
            amplitude_over_s: None,
            unlock_over_s: None,
            amplitude_not_found: None,
            jitter_us: whole.jitter_us,
            beats_used: whole.beats_fitted,
            span_s,
            caveats: whole.caveats.clone(),
            whole_take: true,
            ..self
        };
        if whole.no_run() {
            return Self {
                caveats: whole.caveats.clone(),
                watch_heard: true,
                finding_beat: false,
                whole_take: true,
                no_run: true,
                ..as_file::without_figures(r)
            };
        }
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

/// The newest readings worked out since the analyzer last changed, each
/// with the time averaged over (its bits), the first one asked for.
#[derive(Debug, Clone, Default)]
struct Newest {
    /// [`LiveAnalyzer::reading`]'s.
    listening: std::sync::OnceLock<(u64, LiveReading)>,
    /// [`LiveAnalyzer::stopped_reading_at`]'s.
    stopped: std::sync::OnceLock<(u64, Option<(f64, LiveReading)>)>,
    /// The rate windows' fits.
    rate_fits: RateFits,
}

/// The fits of the rate windows readings asked for, by beat rate, start (its
/// bits) and how many beats each holds. Every reading in the five minutes
/// after a window takes it: fitted again for each, they held the app a third
/// of a second where the strip and the cards' lines are worked out again
/// (#1867, #4308).
#[derive(Debug, Default)]
struct RateFits(std::sync::Mutex<HashMap<(u32, u64, usize), Option<TimingFit>>>);

impl RateFits {
    /// The fit of the window from `start_s` at `bph`, whose beats are `beats`.
    fn of(&self, beats: &[Beat], bph: u32, start_s: f64) -> Option<TimingFit> {
        let fit = || crate::timing::window_fit(beats, bph, start_s + RATE_W / 2.0);
        match self.0.lock() {
            Ok(mut kept) => {
                let of = (bph, start_s.to_bits(), beats.len());
                *kept.entry(of).or_insert_with(fit)
            }
            Err(_) => fit(),
        }
    }
}

/// A copy fits its own.
impl Clone for RateFits {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone)]
pub struct LiveAnalyzer {
    /// The newest readings, kept as a window asks for one some twenty
    /// times a frame (#3494, #4274). Every `pub` method that changes what
    /// they read drops them.
    newest: Newest,
    fs: f64,
    cfg: LiveConfig,
    /// The filter the beats are read through (#3015,
    /// [`crate::analysis::AnalysisConfig::usb_whine`]), running from the
    /// first sample: each block pushed goes through it once, here, before
    /// anything reads it, as a saved take of the sound is read. None when
    /// off, and on a copy pushed sound this one filtered.
    whine: Option<crate::whine::Canceller>,
    /// With the filter off, the lines looked for anyway, for what is heard
    /// ([`Self::finding_whine`]); never touches what is read.
    whine_finder: Option<crate::whine::Finder>,
    /// The most recent audio; `buf[0]` is sample `buf0` of the stream.
    buf: Vec<f32>,
    /// With the whine filter on, the same samples as `buf` as they came,
    /// before the filter: the beats' clipping is judged on them, as a
    /// saved take's is (Vernon 225 on #3024). None when off, where `buf`
    /// is the sound as it came. Copies of an analyzer that filters keep it.
    raw_held: Option<Vec<f32>>,
    buf0: u64,
    /// The last pass's high-pass runs, which the next pass's envelope
    /// reuses where they are exactly what it would work out again.
    envelope_reuse: crate::filter::Highpass4Reuse,
    total: u64,
    next_pass: u64,
    /// Beats before this time (seconds) are final.
    settled_to: f64,
    /// Where listening last carried on after lost sound, seconds
    /// ([`Self::skip`]): a pass judges the timing on the sound since
    /// ([`Self::pass_cuts`]).
    skipped_at: Option<f64>,
    bph: Option<u32>,
    /// Whether `bph` is the rate Auto found, not one set.
    found_bph: bool,
    /// Whether the log this was built from ([`Self::from_log`]) was read
    /// on Auto at the rate `bph` holds: back on Auto its beats stand, as
    /// Auto found that rate (#2452).
    log_read_on_auto: bool,
    /// The rate a fresh guess names instead of Auto's lock, and the
    /// passes of doubt it holds ([`LiveAnalyzer::lock_doubted`]).
    doubt: Option<(u32, u32)>,
    /// When Auto's lock is next asked whether the sound is a watch at
    /// another rate, seconds ([`Self::heard_at_another_rate`]).
    other_rate_due: f64,
    /// The rate the timing last heard a watch at in this listen, and the
    /// other rate the passes since a lock went have guessed, with how many
    /// in a row ([`Self::may_lock`]).
    last_heard: Option<u32>,
    guessed_since: Option<(u32, u32)>,
    template: Option<crate::templates::Template>,
    /// Building the template again from the first chunk (#1327).
    rebuild: rebuild::Rebuild,
    beats: Vec<Beat>,
    /// Changes whenever `beats` do, to a number no beats of any analyzer
    /// had before ([`LiveAnalyzer::beats_gen`]).
    beats_gen: u64,
    /// Changes when beats final already do ([`LiveAnalyzer::past_gen`]).
    past_gen: u64,
    /// Where the beats of one [`Self::past_gen`] start to differ from
    /// those of another ([`LiveAnalyzer::past_since`]).
    past_since: (u64, u64, f64),
    /// The places the latest lock's beats fall at, counted as they settle
    /// ([`Self::count_places`]); started again where beats already counted
    /// change or go.
    places: crate::measure::skipped_places::RunningPlaces,
    /// Times of the settled beats whose sound clipped, oldest first.
    clipped: Vec<f64>,
    amp: Vec<AmplitudeWindow>,
    /// Whether the latest windows' swing is under the unlock search's
    /// reach ([`Self::judge_reach`]).
    reach: reach::Reach,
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
    /// Whether the beats' sound was a watch's, answered at each half
    /// second as the beats settle ([`crate::sound_answers`]).
    sound_answers: crate::sound_answers::SoundAnswers,
    snr: Option<f32>,
    /// Passes in a row with no signal.
    quiet_passes: u32,
    /// Where the latest digital silence a pass read ended, seconds.
    silence_to: Option<f64>,
    /// Quiet passes since Auto's lock last took beats on its count, or
    /// beats the timing bore out. A pass that takes beats by their signal
    /// figure only with a jump does not end them: another watch put on
    /// the stand after a short silence is found at the old rate now and
    /// then, a beat or two off the count each time, which held the old
    /// lock for as long as that went on (#2801).
    lost_passes: u32,
    /// The step ([`by_timing::timing_step`]) the rate was last guessed over the held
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
    /// Each stretch [`Self::skip`] moved the clock on by.
    lost: Vec<(f64, f64)>,
    /// How loud the sound pushed was ([`Self::floors`]); a copy, pushed
    /// sound this one filtered, has none of its own.
    floors: floors::Floors,
    /// Stretches masked out of the readings, start and end in seconds,
    /// sorted and apart: cut like breaks, and nothing read in them.
    masked: Vec<(f64, f64)>,
    /// Those of `masked` masked by hand, the only ones a reading's caveat
    /// counts: a settling is part of every take (#2182).
    by_hand: Vec<(f64, f64)>,
    /// The other watches of the log this was built from
    /// ([`BeatLog::other_rates`]).
    log_other_rates: Vec<crate::other_rate::OtherRate>,
    /// See [`LiveAnalyzer::rate_heard_longest`].
    heard_longest: Option<u32>,
    /// Whether the sound card's clock is corrected, for the caveats.
    clock_known: bool,
    /// The take's clock the rates are corrected on
    /// ([`Self::set_rate_clock`]); none, the rates as heard.
    rate_clock: Option<crate::clock::ClockFit>,
    /// Tick and Tock told apart across each jump by their sound, as a
    /// whole file's reading tells them. Readings that name a side are left
    /// out until it has, and in a stretch it never could.
    sides: beats::SideCheck,
    /// Whether the beats are another engine's, put in once stopped
    /// ([`Self::put_read`]): let go as listening goes on.
    beats_put: bool,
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
/// all guessed the locked rate. The share is of the beats the pass's
/// sound holds at the locked rate where the template found fewer (#2801),
/// but a pass doubted on that alone whose guess is a whole fraction or
/// multiple of the locked rate (one side of the watch found now and then)
/// counts as one with enough beats (Norm 143 on #2905).
///
/// [`LiveAnalyzer::heard_at_another_rate`] asks it of the beats at the
/// other rate, and there it decides: it must stand clear above the 0.67
/// that a watch read at twice its rate can fill, or a watch would be
/// locked on to at twice its rate (Norm on #3763).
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
            newest: Default::default(),
            fs: sample_rate as f64,
            bph: cfg.analysis.bph,
            found_bph: false,
            log_read_on_auto: false,
            doubt: None,
            other_rate_due: 0.0,
            last_heard: None,
            guessed_since: None,
            whine: cfg.analysis.usb_whine.canceller(sample_rate as f64),
            whine_finder: None,
            raw_held: (!cfg.analysis.usb_whine.is_off()).then(Vec::new),
            cfg,

            buf: Vec::new(),
            buf0: 0,
            envelope_reuse: Default::default(),
            total: 0,
            next_pass: 0,
            settled_to: 0.0,
            skipped_at: None,
            template: None,
            rebuild: Default::default(),
            held: Default::default(),
            as_file: Default::default(),
            locks: Default::default(),
            beats: Vec::new(),
            beats_gen: fresh_gen(),
            past_gen: fresh_gen(),
            past_since: Default::default(),
            places: Default::default(),
            clipped: Vec::new(),
            amp: Vec::new(),
            reach: Default::default(),
            next_amp_s: None,
            profiles: [None, None],
            snippets: VecDeque::new(),
            sample: Default::default(),
            sound_answers: Default::default(),
            sides: beats::SideCheck::default(),
            beats_put: false,
            numbering: Default::default(),
            snr: None,
            quiet_passes: 0,
            silence_to: None,
            lost_passes: 0,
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
            log_other_rates: Vec::new(),
            heard_longest: None,
            by_count: Vec::new(),
            breaks: Vec::new(),
            lost: Vec::new(),
            floors: Default::default(),
            masked: Vec::new(),
            by_hand: Vec::new(),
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
        a.log_read_on_auto = a.bph.is_some() && a.cfg.analysis.bph.is_none();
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
        a.sound_answers = crate::sound_answers::SoundAnswers::from_answers(log.sound_answers);
        a.beats = log.beats;
        a.beats_gen = fresh_gen();
        a.past_gen = fresh_gen();
        a.amp = log.amplitude_windows;
        // In order of midpoint, as listening keeps them, so a reading finds
        // its stretch's windows by halving ([`Self::amp_within`]). The
        // engine writes them so; the sort only moves a log that isn't.
        a.amp.sort_by(|x, y| amp_mid(x).total_cmp(&amp_mid(y)));
        a.clipped = log.clipped_beats;
        a.intrinsic_breaks = log.jumps;
        // As listening keeps them: they are looked up by halving.
        a.intrinsic_breaks.sort_by(f64::total_cmp);
        a.log_other_rates = log.other_rates;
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

    /// Whether the rate the beats up to `t` are numbered at was only
    /// guessed: an imported log's ([`Self::guessed_bph`]). Listening takes
    /// a rate from its lock alone, so it never reads at a guess.
    pub fn only_guessed_at(&self, t: f64) -> bool {
        self.guessed_bph.is_some() && self.bph.is_none() && self.lock_bph_at(t).is_none()
    }

    /// The rate the beats a reading ending at `t` reads are numbered at:
    /// its lock's ([`Self::lock_bph_at`]), else [`Self::numbered_bph`].
    fn numbered_bph_at(&self, t: f64) -> Option<u32> {
        self.lock_bph_at(t).or_else(|| self.numbered_bph())
    }

    /// The beat rate the Paper Strip and the Scope draw at before one is
    /// known, so a 28,800 watch's first peaks line up while Auto still
    /// looks for its rate. [`crate::power_reserve::UNHEARD_BPH`] is the
    /// Power Reserve Test's own.
    pub const UNKNOWN_BPH: u32 = 28_800;

    /// The beat rate the watch heard at `t` seconds is read at: that of the
    /// lock that holds then, though another watch was locked on to since
    /// (#3450), else [`Self::bph`].
    pub fn bph_at(&self, t: f64) -> Option<u32> {
        self.lock_bph_at(t).or_else(|| self.bph())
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

    /// The time before which no later pass times a beat again, s: a beat
    /// is given again by the passes that hear its block
    /// ([`Self::redrop_heard_blocks`]), so it is final a pass's window
    /// after it was heard, later than [`Self::settled_s`]. Only a change
    /// of [`Self::past_gen`] moves a beat before it; a lock by the timing
    /// can still add beats up to [`measure::SHORT_SPAN_S`] before the
    /// lock, with no such change ([`Self::lock_by_timing`]). Of the beats alone:
    /// an amplitude window before it can still be judged again
    /// ([`crate::plan::until::Kept::read`]).
    pub fn final_s(&self) -> f64 {
        self.settled_to.min(self.duration_s() - self.cfg.window_s)
    }

    /// A number that changes when beats before [`Self::final_s`] are read
    /// again, counted again or let go: the first chunk read again with its
    /// own template ([`Self::template_switch_s`]), the two sides swapped, a
    /// lock let go, or another take. Never as the sound goes on.
    pub fn past_gen(&self) -> u64 {
        self.past_gen
    }

    /// Two numbers [`Self::past_gen`] gave, the older first, and the time
    /// before which the beats and windows of both are the same, s: only
    /// the sound since a lock was read again (#3644), or Tick and Tock
    /// swapped back after a jump (#3668).
    pub fn past_since(&self) -> (u64, u64, f64) {
        self.past_since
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
        self.newest = Default::default();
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

    /// The answers a log of this take keeps ([`BeatLog::sound_answers`]).
    pub fn sound_answers(&self) -> &[crate::sound_answers::Answer] {
        self.sound_answers.answers()
    }

    /// Where Tick's and Tock's unlock sat, ms from the beat time, in the
    /// latest amplitude window to end by `t` seconds that read that side's
    /// amplitude (or the first after, before any has): the guide for a
    /// profile of the sound up to `t` ([`profile::from_snippets`]). A
    /// window that withheld a side's amplitude has said its unlock is not
    /// one to read from, so it guides nothing (Norm 261, #3383).
    pub fn profile_guides_at(&self, t: f64) -> [Option<f64>; 2] {
        // The watch's own windows, none of one heard at another rate (#3450).
        let amp = &self.amp[self.windows_in(self.rate_stretch_at(t))];
        let at = |side: fn(&AmplitudeWindow) -> Option<f64>| {
            let by = amp.partition_point(|w| w.end_s <= t + 1e-9);
            amp[..by]
                .iter()
                .rev()
                .find_map(side)
                .or_else(|| amp[by..].iter().find_map(side))
        };
        [
            at(|w| w.even_deg.and(w.even_unlock_ms)),
            at(|w| w.odd_deg.and(w.odd_unlock_ms)),
        ]
    }

    /// The template a profile of the sound up to `t` is cut on: the one
    /// the latest amplitude window to end by `t` was read on
    /// ([`amplitude::profile_window_at`], #1924).
    pub fn profile_window_at(&self, t: f64, beat: f64) -> UnlockWindow {
        let amp = &self.amp[self.windows_in(self.rate_stretch_at(t))];
        amplitude::profile_window_at(amp, t, 2.0 * beat)
    }

    /// Forget the beats and the template, keeping the audio clock running
    /// (for a new watch or a new position).
    pub fn restart(&mut self) {
        self.newest = Default::default();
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
        self.log_read_on_auto = false;
        self.doubt = None;
        self.logged_bph = self.bph;
        self.guessed_bph = None;
        self.guessed_heard = false;
        self.forget_locks();
        self.beats.clear();
        self.places = Default::default();
        self.by_timing.clear();
        self.taken_late.clear();
        self.beats_gen = fresh_gen();
        self.past_gen = fresh_gen();
        self.numbering = Default::default();
        self.clipped.clear();
        self.amp.clear();
        self.reach = Default::default();
        self.next_amp_s = None;
        self.profiles = [None, None];
        self.snippets.clear();
        self.sample.clear();
        self.sound_answers = Default::default();
        self.settled_to = self.duration_s();
        self.quiet_passes = 0;
        self.silence_to = None;
        self.lost_passes = 0;
        self.held_guess = HeldGuess::default();
        self.other_rate_due = 0.0;
        self.last_heard = None;
        self.candidates.clear();
        self.intrinsic_breaks.clear();
        self.log_other_rates.clear();
        self.log_template_kept = false;
        self.by_count.clear();
        self.breaks.clear();
        self.skipped_at = None;
        self.sides = beats::SideCheck::default();
        self.beats_put = false;
    }

    /// Start a new stretch now, for a new position: the beats so far are
    /// kept, the sound still being worked on (the watch being handled) is
    /// let go, the profiles start again, and no reading fits across the
    /// break. The figures go on being read as a file and the template is
    /// still built again, as a saved take of the same sound has the pick
    /// as a break in it (Norm 253 on #3270): the break reaches the copy
    /// reading the first chunk again, at this time, and the read as a
    /// file already landed.
    pub fn new_stretch(&mut self) {
        self.newest = Default::default();
        self.in_held(LiveAnalyzer::new_stretch);
        let now = self.duration_s();
        self.in_shadow(|l| l.break_at(now));
        self.in_view(|l| l.break_at(now));
        self.breaks.push(now);
        // The count across the handling is a guess: the sides are checked
        // by their sound once the watch is heard again.
        self.check_sides_from(now);
        self.profiles = [None, None];
        self.snippets.clear();
        self.reach = Default::default();
        self.next_amp_s = None;
        self.settled_to = now;
    }

    /// A stretch boundary at `t` seconds, kept in time order: the pick
    /// given to a copy whose clock is not there yet, or past it.
    fn break_at(&mut self, t: f64) {
        if !self.breaks.contains(&t) {
            self.newest = Default::default();
            self.breaks.push(t);
            self.breaks.sort_by(f64::total_cmp);
        }
    }

    /// No reading fits across `t` seconds: a boundary the caller names
    /// after the sound there was heard, as a stand's turn is. Every copy
    /// takes it, the sound and the profiles go on, and the figures go on
    /// being read as a file (#3484).
    pub fn cut_at(&mut self, t: f64) {
        self.in_held(|l| l.break_at(t));
        self.in_shadow(|l| l.break_at(t));
        self.in_view(|l| l.break_at(t));
        self.break_at(t);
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

    /// Every beat from `t` on, and every one to come, numbered one further;
    /// those before it stand (#3668).
    fn number_one_further_from(&mut self, t: f64) {
        let from = self.beats.iter().find(|b| b.time >= t).map(|b| b.index);
        for b in self.beats.iter_mut().filter(|b| b.time >= t) {
            b.index += 1;
        }
        self.beats_gen = fresh_gen();
        let was = std::mem::replace(&mut self.past_gen, fresh_gen());
        self.past_since = (was, self.past_gen, t);
        self.places = Default::default();
        if let Some(from) = from {
            self.numbering.one_further_from(from);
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
        self.number_one_further_from(t);
        for s in self.snippets.iter_mut().filter(|s| s.0 >= t) {
            s.1 = !s.1;
        }
        self.sample.swap_sides_from(t);
        for w in self.amp.iter_mut().filter(|w| w.start_s >= t) {
            w.swap_sides();
        }
        self.reach.swap_sides_from(t);
    }

    /// Replace caller-supplied position/settling boundaries, retaining known
    /// jumps from the imported beat log. Distinct timestamps remain distinct;
    /// a position boundary is not evidence that a nearby jump is the same cut.
    pub fn set_breaks(&mut self, mut breaks: Vec<f64>) {
        self.newest = Default::default();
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
        self.set_masked_and_holes(spans, &[]);
    }

    /// [`Self::set_masked`] with `by_hand`, and `holes` (a take's
    /// settlings) left out as a mask is
    /// ([`crate::session::with_holes`]) but never called masked (#2182).
    pub fn set_masked_and_holes(&mut self, by_hand: &[(f64, f64)], holes: &[(f64, f64)]) {
        self.newest = Default::default();
        self.masked = crate::session::with_holes(by_hand, holes);
        self.by_hand = crate::session::with_holes(by_hand, &[]);
        self.in_shadow(|l| l.set_masked_and_holes(by_hand, holes));
        self.in_view(|l| l.set_masked_and_holes(by_hand, holes));
        self.in_held(|l| l.set_masked_and_holes(by_hand, holes));
    }

    /// The USB frame clock against the sound card's that the USB whine
    /// filter found in the sound read (#3015), once found: what the
    /// microphone is heard through follows it
    /// ([`crate::capture::Capture::set_usb_whine_ratio`]).
    pub fn whine_ratio(&self) -> Option<f64> {
        match (&self.whine, &self.whine_finder) {
            (Some(w), _) => w.ratio(),
            (None, Some(f)) => f.ratio(),
            (None, None) => None,
        }
    }

    /// This analyzer, its sound searched for the USB whine's lines even
    /// with the filter off, so [`Self::whine_ratio`] names them for the
    /// headphones (Hugh 143 on #3028): the readings are as without it.
    #[must_use]
    pub fn finding_whine(mut self) -> Self {
        if self.whine.is_none() {
            self.whine_finder = Some(crate::whine::Finder::new(self.fs));
        }
        self
    }

    /// Move the audio clock on by `seconds` with no audio, for a pause in
    /// listening: the beat log, template and readings are kept, the audio
    /// buffer starts afresh, and the beats after the pause carry on in time
    /// after a gap (which the readings don't fit across). Beats put in once
    /// stopped ([`Self::put_read`]) are let go: no lock here heard them.
    pub fn skip(&mut self, seconds: f64) {
        self.newest = Default::default();
        if self.beats_put {
            self.start_again();
        }
        let n = (seconds.max(0.0) * self.fs).round() as u64;
        self.let_go_held_at(self.total + n);
        self.in_held(|l| l.skip(seconds));
        self.give_up_rebuild("listening paused first");
        self.stop_reading_as_file();
        // The sound after it is after a break: the USB whine filter starts
        // again, at the sample a saved take's reading starts it
        // ([`crate::stream::feed_parts`]).
        if let Some(w) = &mut self.whine {
            w.cut_here();
        }
        if let Some(f) = &mut self.whine_finder {
            f.cut_here();
        }
        let from = self.duration_s();
        self.total += n;
        if n > 0 {
            self.lost.push((from, self.duration_s()));
        }
        self.buf.clear();
        if let Some(r) = &mut self.raw_held {
            r.clear();
        }
        self.buf0 = self.total;
        self.next_pass = self.total;
        self.settled_to = self.duration_s();
        self.skipped_at = Some(self.settled_to);
        // The count across the pause is a guess, whether or not the beats
        // after it show a step: the sides are checked, as a saved take's
        // are at the break it lists ([`crate::stream::feed_parts`], #3391).
        self.check_sides_from(self.settled_to);
        self.next_amp_s = None;
        self.quiet_passes = 0;
        self.lost_passes = 0;
    }

    /// Each stretch of the clock with no sound in it, start and end in
    /// seconds, oldest first ([`Self::skip`]).
    pub fn lost(&self) -> &[(f64, f64)] {
        &self.lost
    }

    /// The floor of each 10 s window of the sound heard, one every 5 s from
    /// the start: how loud it is between the beats, NaN where none of it was
    /// heard. What [`crate::power_reserve::Hearing::over`] takes (#4750).
    pub fn floors(&self) -> &std::sync::Arc<Vec<f32>> {
        self.floors.windows()
    }

    /// Fix the beat rate, or `None` to guess it. Starts the beat log again
    /// unless the beats are read at that rate already (or it is `None` and
    /// Auto found that rate). True when beats were heard and stand.
    pub fn set_bph(&mut self, bph: Option<u32>) -> bool {
        self.newest = Default::default();
        let heard = self.bph.is_some();
        if bph != self.cfg.analysis.bph {
            let was = std::mem::replace(&mut self.cfg.analysis.bph, bph);
            // A rate set here is given for this reading.
            self.cfg.analysis.bph_from = crate::set_rate::BphFrom::of(bph, None, None);
            // The rate the beats are already read at, or Auto where Auto
            // found that rate: the beats so far stand. Auto after a rate
            // set by hand listens for the rate afresh. Beats put in at a
            // stop give way to those heard at it ([`Self::put_read`]).
            let stands = self.stands_at(bph);
            if self.beats_put || !stands {
                if let Some(heard) = self.back_to_held(bph) {
                    return heard;
                }
            }
            if !stands {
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

    /// Whether the beats so far stand with the beat rate set to `bph`:
    /// the rate they are read at, or Auto where Auto found that rate,
    /// listening or in the log this was built from (#2452).
    pub(super) fn stands_at(&self, bph: Option<u32>) -> bool {
        match bph {
            Some(b) => Some(b) == self.bph,
            None => self.found_bph || self.log_read_on_auto,
        }
    }

    /// Say whether the lift angle is the calibre's and the sound card's
    /// clock is corrected: each unknown is a caveat.
    pub fn set_known(&mut self, lift_known: bool, clock_known: bool) {
        // Said every frame: nothing kept is let go unless it changes.
        if (self.cfg.analysis.lift_known, self.clock_known) == (lift_known, clock_known) {
            return;
        }
        self.newest = Default::default();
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
        self.newest = Default::default();
        self.rate_clock = clock.cloned();
        self.in_shadow(|l| l.set_rate_clock(clock));
        self.in_view(|l| l.set_rate_clock(clock));
        self.in_held(|l| l.set_rate_clock(clock));
    }

    /// Change the lift angle: windows read again at it as a kept take's ([`amplitude::relift`]).
    pub fn set_lift(&mut self, lift_deg: f64) {
        self.newest = Default::default();
        let old = self.cfg.analysis.amplitude.lift_deg;
        if lift_deg > 0.0 && lift_deg != old {
            let numbered = self.numbered_bph().is_some();
            if let Some(osc_period_s) = numbered
                .then(|| self.relift_windows(old, lift_deg))
                .flatten()
            {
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
    /// change too, is the new escapement's, and the beats from here on are
    /// timed for it ([`Self::beats_in`]). The beats before stay where the
    /// old one timed them until the sound is read again, as at a Stop (Norm
    /// on #2616). Nothing moves when it is the one already read for.
    pub fn set_escapement(&mut self, escapement: crate::escapement::Escapement) {
        self.newest = Default::default();
        if escapement == self.cfg.analysis.amplitude.escapement {
            return;
        }
        amplitude::kept_for(&mut self.amp, escapement);
        self.cfg.analysis.amplitude.escapement = escapement;
        self.in_shadow(|l| l.set_escapement(escapement));
        self.in_view(|l| l.set_escapement(escapement));
        self.in_held(|l| l.set_escapement(escapement));
    }

    /// Keep up to `n` beats from now on, the oldest dropped beyond them
    /// as the next are taken.
    pub fn set_max_beats(&mut self, n: usize) {
        self.cfg.max_beats = n;
        self.in_shadow(|l| l.set_max_beats(n));
        self.in_held(|l| l.set_max_beats(n));
    }

    /// The sound as the beats are read from it (through the USB whine
    /// filter where the take uses it, #3015), from `from_s` for `len_s`
    /// seconds, while it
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
    /// While the figures are read as a file, they never hold a push up:
    /// each read of everything heard runs in the background, so the strip
    /// never trails the watch, and the figures trail it by two reads at
    /// most, about 1.2 s for the most heard before the template is built
    /// again. A feed faster than real time leaves them further behind,
    /// until then or a stop ([`Self::read_as_file_now`], #1987).
    pub fn push(&mut self, raw: &[f32]) -> bool {
        self.newest = Default::default();
        let filtered = self.whine.as_mut().map(|w| w.filtered(raw));
        if let Some(f) = &mut self.whine_finder {
            f.push(raw);
        }
        let samples = filtered.as_deref().unwrap_or(raw);
        let highpass_hz = self.cfg.analysis.envelope.highpass_hz;
        self.floors.push(samples, self.total, self.fs, highpass_hz);
        self.push_heard(samples, raw)
    }

    /// [`Self::push`] for `samples` as the beats are read from them,
    /// already through the filter where it is on, and `raw`, the same
    /// samples as they came (`samples` itself when it is off): a copy of
    /// an analyzer that filters is fed this way.
    pub(super) fn push_heard(&mut self, samples: &[f32], raw: &[f32]) -> bool {
        self.push_held(samples, raw);
        let mut ran = false;
        let (mut rest, mut rest_raw) = (samples, raw);
        while !rest.is_empty() {
            let due = self.next_pass.saturating_sub(self.total).max(1) as usize;
            let (part, later) = rest.split_at(due.min(rest.len()));
            let (raw_part, raw_later) = rest_raw.split_at(part.len());
            ran |= self.push_part(part, raw_part);
            (rest, rest_raw) = (later, raw_later);
        }
        // Read as a file, the sound as it came: the read filters it as
        // a saved take's does, and judges its clipping on it.
        ran | self.as_file_after_push(raw)
    }

    /// [`Self::push`] for a part of a block that reaches no further than
    /// the next pass.
    fn push_part(&mut self, samples: &[f32], raw: &[f32]) -> bool {
        self.buf.extend_from_slice(samples);
        if let Some(r) = &mut self.raw_held {
            r.extend_from_slice(raw);
        }
        self.total += samples.len() as u64;
        let keep = self.sound_kept();
        let mut ran = false;
        if self.total >= self.next_pass {
            self.pass();
            self.next_pass = self.total + (self.cfg.update_s * self.fs).round().max(1.0) as u64;
            ran = true;
        }
        ran |= self.rebuild_after_push(samples, raw, ran);
        // A pass reads its window and the sound just before it, which
        // tells a silence's tail (`pass_sound`).
        let keep = keep + silence_run(self.fs);
        if self.buf.len() > 2 * keep {
            let cut = self.buf.len() - keep;
            self.buf.drain(..cut);
            if let Some(r) = &mut self.raw_held {
                r.drain(..cut);
            }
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
        let x = &buf[buf.len() - win..];
        // Only the sound since the latest digital silence is read, and a
        // pass waits for most of a window of it, as before the first pass
        // (#2780). The sound before the window tells a silence's tail.
        let lead = &buf[(buf.len() - win).saturating_sub(silence_run(fs))..];
        let heard = silence_end(lead, win, fs);
        if heard > 0 {
            let back_s = (self.buf0 + (buf.len() - win + heard) as u64) as f64 / fs;
            self.let_go_after_silence(back_s);
            self.silence_to = Some(back_s);
        }
        let need_s = sound_needed_s(self.cfg.window_s, self.template.is_some());
        if ((win - heard) as f64) < need_s * fs {
            return;
        }
        let x = &x[heard..];
        let start = self.buf0 + (buf.len() - x.len()) as u64;
        let silence_to = (heard > 0).then_some(start as f64 / fs);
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
            // At the rate the timing hears it at: half the rate guessed
            // where the peaks fill one side's slots only (#2846).
            if let Some(heard) = self.timing_rate_at(bph, to) {
                self.lock_by_timing(buf, heard, to);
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
        //
        // A set rate's lock is held though the watch is long lost, where
        // Auto lets its go. Once the timing hears it, the lock goes too,
        // for one with every beat the timing judged, as on Auto: with this
        // pass's beats alone taken, the peaks before them no longer
        // counted, and a quiet watch was never read again (#3715).
        let lost = self.lost_for_long();
        if !quick && (lost || !self.timing_hears_at(bph, from)) {
            self.quiet_pass(&local, off, from, to, beat);
            if lost && self.timing_hears_at(bph, to) {
                self.let_go_of_lock();
                self.lock_by_timing(buf, bph, to);
            }
            return;
        }
        if self.last_heard != Some(bph) && self.timing_hears_at(bph, from) {
            self.last_heard = Some(bph);
        }
        // Auto locked on to a rate the beats don't bear out: let it go,
        // and the next pass guesses again (#1617).
        if self.lock_doubted(x, &env, &local) || self.heard_at_another_rate(buf, bph, from) {
            self.let_go_of_lock();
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
                self.take_heard(x, &env, &local, (off, silence_to), span, (bph, !quick))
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
    /// them in ([`by_timing::timing_hears_peaks`]), so a beat the window's template
    /// miscounts in noise is never read (Norm 88 on #2696). False where
    /// they are not taken: the pass is then a quiet one.
    fn take_heard(
        &mut self,
        x: &[f32],
        env: &[f32],
        local: &[Beat],
        (off, silence_to): (f64, Option<f64>),
        span: (f64, f64),
        (bph, by_timing): (u32, bool),
    ) -> bool {
        self.take_pass(
            x,
            env,
            local,
            (off, silence_to),
            span,
            (bph, by_timing, false),
        )
    }

    /// [`Self::take_heard`], and with `afresh`, once the beats are to be
    /// taken, what was made at another rate from the span's start on let go
    /// ([`Self::afresh_from`]).
    fn take_pass(
        &mut self,
        x: &[f32],
        env: &[f32],
        local: &[Beat],
        (off, silence_to): (f64, Option<f64>),
        (from, to): (f64, f64),
        (bph, by_timing, afresh): (u32, bool, bool),
    ) -> bool {
        let beat = 3600.0 / bph as f64;
        // Number this pass's beats on from the last settled beat.
        let Some(anchor) = beats::anchor_of(local, off, from, to, self.beats.last(), beat) else {
            self.settled_to = to;
            return true;
        };
        let mut anchor_t = local[anchor].time + off;
        let (mut numbered, mut count_off) =
            beats::number_after(local, off, anchor, &self.beats, beat);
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
        if afresh {
            self.afresh_from(from);
        }
        // A hole the beats taken now fill is no stretch too quiet to follow.
        let gap = self.beats.last().map_or(0.0, |l| anchor_t - l.time);
        let fills = by_timing || from < self.settled_to;
        // The count runs on across a silence too: a guess, as after a
        // quiet stretch.
        let across_silence =
            silence_to.is_some_and(|t| self.beats.last().is_some_and(|b| b.time < t));
        let resumed =
            (self.quiet_passes > 0 && (!fills || gap > FILLED_GAP_BEATS * beat)) || across_silence;
        self.quiet_passes = 0;
        // Off the count by more than a quarter of a beat, or after a
        // stretch too quiet to follow: the watch's phase moved across a
        // hole (a dropout, a knock that cost a beat), so the count is a
        // guess. It is a jump.
        if self.beats.last().is_some() && (resumed || count_off.abs() > beats::ON_COUNT_BEATS) {
            self.jump_at(anchor_t, false);
        } else {
            self.lost_passes = 0;
        }
        // Beats the timing bears out end the quiet too, on the count or
        // not; beats taken by their signal figure alone, off the count, do
        // not.
        if by_timing {
            self.lost_passes = 0;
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
        // A copy reading the first chunk again from the sound's return
        // after a silence has no sound before it to guard, as at the
        // take's start.
        let at_start = off <= 0.0 || self.sound_back_at((off * self.fs).round() as u64);
        self.amplitude_pass(env, &numbered, (off, at_start), (from, to), [beat, own]);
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
    /// only over one whole 10 s window ([`by_timing::timing_hears_peaks`]), so such
    /// beats are not read across a break (Norm 88 on #2696): the reading
    /// gives no figures. Beats kept by their signal figure read across
    /// breaks as ever.
    fn timing_kept_across_break(&self, from: f64, to: f64) -> bool {
        self.breaks.iter().any(|&b| b > from && b < to)
            && self.by_timing.iter().any(|&(a, b)| a < to && b > from)
    }

    /// The watch heard again at `back_s` after a digital silence: where
    /// the quiet from the last beat to the pass that reads it, a held
    /// lock's wait for sound ([`sound_needed_s`]) after `back_s`, reaches
    /// [`QUIET_LET_GO_S`], a guessed rate is let go, so the watch back is
    /// guessed afresh (it may beat at another rate). Those are the passes
    /// that counted as quiet when a pass read the silence in its window
    /// (Norm 114 on #2786).
    fn let_go_after_silence(&mut self, back_s: f64) {
        let read_s = back_s + sound_needed_s(self.cfg.window_s, true);
        let long = self
            .beats
            .last()
            .is_some_and(|b| read_s - b.time >= QUIET_LET_GO_S);
        if long && self.cfg.analysis.bph.is_none() && self.template.is_some() {
            self.let_go_of_lock();
        }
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
            (Some(t), Some(bph)) => {
                let t = t.read_for(self.cfg.analysis.amplitude.escapement);
                (bph, t.detect_after_at(env, fs, bph, off))
            }
            _ => {
                let bph = bph_set.unwrap_or_else(|| beats::guess_bph(env, fs));
                let escapement = self.cfg.analysis.amplitude.escapement;
                let d = crate::templates::detect_for_first_seconds(env, fs, bph, escapement);
                let (b, t) = (d.beats, d.template);
                let win_s = x.len() as f64 / fs;
                if self.may_lock(bph, &b, win_s) && locks_on(x, env, fs, &b, self.cfg.min_snr) {
                    self.template = Some(t.with_sides(env, fs, &b));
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
        self.lost_passes = if self.template.is_some() {
            self.lost_passes + 1
        } else {
            0
        };
        // A long silence with a guessed rate, or as long with no beat
        // taken on the lock's count: start over on the next watch, which
        // may beat at another rate.
        if self.lost_for_long() && self.cfg.analysis.bph.is_none() && self.template.is_some() {
            self.let_go_of_lock();
        }
        self.settled_to = to;
        self.next_amp_s = None;
    }

    /// Whether no watch was heard, or no beat taken on the lock's count,
    /// for [`QUIET_LET_GO_S`] of passes.
    fn lost_for_long(&self) -> bool {
        let quiet = self.quiet_passes.max(self.lost_passes);
        quiet as f64 * self.cfg.update_s >= QUIET_LET_GO_S
    }

    /// A quiet pass's rate and peaks before a lock: on Auto, the rate
    /// guessed over the last [`measure::SHORT_SPAN_S`] of sound held
    /// ([`held_guess`], asked once per [`by_timing::timing_step`]), and the window's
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
        let guess = self.guess_held(buf, to);
        if guess == found.0 {
            return found;
        }
        let escapement = self.cfg.analysis.amplitude.escapement;
        let d = crate::templates::detect_for_first_seconds(env, self.fs, guess, escapement);
        (guess, d.beats)
    }

    /// The rate guessed over the sound held (`buf`) for a pass at `to`
    /// seconds, since the latest break or mask ([`held_guess`]).
    fn guess_held(&mut self, buf: &[f32], to: f64) -> u32 {
        let since = self.pass_cuts(to).look_back_from(to).max(0.0);
        let (buf0, fs, a) = (self.buf0, self.fs, &self.cfg.analysis);
        self.held_guess
            .at(to, || held_guess(buf, buf0, since, fs, a))
    }

    /// Whether the timing of the peaks heard by `end_s`, at `bph`, hears
    /// a watch ([`by_timing::timing_hears_peaks`]): the peaks a reading's verdict
    /// takes ([`Self::heard_peaks`]), since the latest break or mask.
    fn timing_hears_at(&self, bph: u32, end_s: f64) -> bool {
        self.timing_rate_at(bph, end_s) == Some(bph)
    }

    /// The rate the timing of the peaks heard by `end_s`, numbered at
    /// `bph`, hears a watch at ([`by_timing::timing_heard_rate`]): `bph`,
    /// or half of it where they fill one side's slots only (#2846).
    fn timing_rate_at(&self, bph: u32, end_s: f64) -> Option<u32> {
        let holes = self.pass_cuts(end_s);
        let from = (end_s - measure::SHORT_SPAN_S).max(holes.look_back_from(end_s));
        let peaks = self.heard_peaks(from, end_s, bph);
        by_timing::timing_heard_rate(&peaks, bph, end_s, &holes)
    }

    /// Let the lock go: the next pass heard guesses the rate afresh. A
    /// rate set stays.
    fn let_go_of_lock(&mut self) {
        self.template = None;
        self.forget_rebuild();
        self.stop_reading_as_file();
        self.bph = self.cfg.analysis.bph;
        self.found_bph = false;
        self.doubt = None;
        self.guessed_since = None;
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
    fn lock_doubted(&mut self, x: &[f32], env: &[f32], local: &[Beat]) -> bool {
        let locked = match (self.bph, self.found_bph, self.cfg.analysis.bph) {
            (Some(b), true, None) => b,
            _ => {
                self.doubt = None;
                return false;
            }
        };
        let good = local.iter().filter(|b| b.is_good()).count();
        // The beats the pass's sound holds at the locked rate, where the
        // template found fewer: another watch put on the stand after a
        // short silence is found at the old rate only where its beats
        // happen to fall on the old count, a beat a second or so, every
        // one good (#2801). Exact zeros (a dropout) hold no beat.
        let sound = x.iter().filter(|&&v| v != 0.0).count();
        let slots = sound as f64 / self.fs * f64::from(locked) / 3600.0;
        let share_of = (local.len() as f64).max(slots.floor());
        let less = |d: Option<(u32, u32)>| d.and_then(|(r, n)| (n > 1).then_some((r, n - 1)));
        if local.is_empty() || good as f64 >= LOCK_GOOD_SHARE * share_of {
            self.doubt = less(self.doubt);
            return false;
        }
        let guess = beats::guess_bph(env, self.fs);
        // Doubted by the share of slots alone, a guess at a whole fraction
        // or multiple of the locked rate is the watch with one side found
        // now and then (a side quieter than the other, Norm 143 on #2905),
        // not another watch: the pass counts as one the template found
        // enough beats in, as before #2801.
        let by_slots = good as f64 >= LOCK_GOOD_SHARE * local.len() as f64;
        let (lo, hi) = (guess.min(locked).max(1), guess.max(locked));
        if by_slots && guess != locked && hi % lo == 0 {
            self.doubt = less(self.doubt);
            return false;
        }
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
                // Its clipped mark, noted at its time, moves with it.
                if let Ok(c) = (self.clipped).binary_search_by(|c| c.total_cmp(&x.time)) {
                    self.clipped[c] = y.time + off;
                }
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
        // is each new beat looked at on its own. Both on the sound as it
        // came: `x` is the tail of the sound held.
        let held = std::mem::take(&mut self.raw_held);
        let x_raw = match &held {
            Some(r) if r.len() >= x.len() => &r[r.len() - x.len()..],
            _ => x,
        };
        let any_clipped = Clipping::measure(x_raw, fs, &[]).samples > 0;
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
            self.answer_to(t);
            self.beats.push(Beat { time: t, ..*b });
            self.beats_gen = fresh_gen();
            if any_clipped && Clipping::measure(x_raw, fs, std::slice::from_ref(b)).beats > 0 {
                self.clipped.push(t);
            }
            if b.is_tracked() {
                let even = b.index.rem_euclid(2) == 0;
                if let Some(w) = profile::snippet(env, fs, b.time, win) {
                    self.snippets.push_back((t, even, win, w.to_vec()));
                }
                if let Some(w) = profile::snippet(env, fs, b.time, UnlockWindow::SHORT) {
                    self.sample.push(t, even, w.to_vec());
                    self.sound_answers.push(t, even, w);
                    self.sides.beat(t, b.index, b.quality, w);
                }
            }
        }
        self.raw_held = held;
        self.answer_to(to);
    }

    /// Answers whether the beats' sound is a watch's up to `to_s`, the
    /// beats before it all settled ([`crate::sound_answers`]).
    fn answer_to(&mut self, to_s: f64) {
        let Some(bph) = self.numbered_bph() else {
            return;
        };
        let how = crate::sound_answers::Asked {
            fs: self.fs,
            bph,
            part_s: self.cfg.analysis.amplitude_window_s,
            cfg: &self.cfg.analysis.amplitude,
        };
        self.sound_answers.settle(to_s, &self.beats, how);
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
            self.places.drop_first(&self.beats, cut);
            self.beats.drain(..cut);
            self.beats_gen = fresh_gen();
            let first = self.beats[0].time;
            let gone = self.clipped.partition_point(|&t| t < first);
            self.clipped.drain(..gone);
        }
        self.count_places();
        self.judge_guess();
    }

    /// Amplitude on a grid of windows that have settled by `to`. `env`
    /// starts at `off`, the start of the sound read if `at_start`.
    fn amplitude_pass(
        &mut self,
        env: &[f32],
        numbered: &[Beat],
        (off, at_start): (f64, bool),
        (from, to): (f64, f64),
        beat: [f64; 2],
    ) {
        let fs = self.fs;
        let a = &self.cfg.analysis;
        let w = a.amplitude_window_s;
        // On the saved read's grid of windows from the take's start, so
        // live and saved read the same windows (#1738). The first may
        // start with the take, as a saved read's does, or with the sound
        // a copy reads again from after a silence (#2780); a later one
        // needs a beat's guard of the sound kept before it.
        let floor = if at_start {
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
            self.judge_reach(new, env, numbered, (off, 2.0 * beat[0]));
            // On every beat heard so far, as the sound held is a few seconds
            // long, and again until the beats after a window are in.
            let recent = start - crate::timing::MIN_PIECE_S;
            let about = self.amp.partition_point(|x| x.start_s < recent).min(new);
            amplitude::withhold_one_sided(&mut self.amp[about..], &self.beats);
            // The newest window's chunk waits for the rest of its windows.
            let open = crate::stream::amplitude_chunk_of(stop - w, w);
            self.judge_amplitude(about, open);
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
    /// Only the windows at the rate held: another watch's stand as they
    /// were read (Norm on #3450).
    fn judge_amplitude(&mut self, changed: usize, open: usize) {
        let own = self.windows_in((self.rate_since(), f64::INFINITY)).start;
        let changed = changed.saturating_sub(own);
        let amp = &mut self.amp[own..];
        let w = self.cfg.analysis.amplitude_window_s;
        let chunk_of = |s: f64| crate::stream::amplitude_chunk_of(s, w);
        let Some(first) = amp.get(changed).map(|x| chunk_of(x.start_s)) else {
            return;
        };
        // The chunk before too: the newest windows may have closed it.
        let first = first.saturating_sub(1);
        let lo = amp.partition_point(|x| chunk_of(x.start_s) < first);
        let hi = amp.partition_point(|x| chunk_of(x.start_s) < open);
        amplitude::withhold_faint_by_chunk(&mut amp[lo..hi], chunk_of);
        let from = if hi > lo { changed.min(lo) } else { changed };
        let span = amplitude::OUTLIER_SPAN_S;
        let mid = |x: &AmplitudeWindow| (x.start_s + x.end_s) / 2.0;
        let from_s = mid(&amp[from]) - span / 2.0;
        let context = amp.partition_point(|x| mid(x) < from_s - span / 2.0);
        amplitude::reject_side_outliers_from(&mut amp[context..], span, from_s);
        // Over the whole take so far, as a saved read screens it (#1977).
        amplitude::screen_unlock_beat_error(amp, self.cfg.analysis.amplitude.escapement);
    }

    /// Judge the newest chunk's amplitude windows now, as a saved read of
    /// the sound so far judges its last chunk: for a stop, so the readings
    /// then withhold the same faint sides as the take read again
    /// (#1738). Listening on, the chunk is judged again once it closes.
    /// With Auto, the rate is the watch's again: the rate heard as a
    /// watch longest, not one a quiet stand's noise was locked on to
    /// after it (#2112, #2114).
    pub fn settle(&mut self) {
        self.newest = Default::default();
        self.read_as_file_now();
        self.profiles_from_read();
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
        // None of another watch's sound, heard before at another rate.
        let since = self.rate_since();
        // Until the sides are told apart there is no Tick or Tock to show.
        let sided = self.sides.pending().is_none();
        let guides = self.profile_guides_at(to);
        let win = self.profile_window_at(to, beat);
        let a = &self.cfg.analysis;
        let snips = [true, false].map(|even| -> Vec<&[f32]> {
            self.snippets
                .iter()
                .filter(|s| sided && s.1 == even && s.2 == win && s.0 >= since)
                .map(|s| s.3.as_slice())
                .collect()
        });
        self.profiles =
            profile::both_from_snippets(snips, fs, 2.0 * own, &a.amplitude, (guides, win));
    }

    /// Readings over the last `average_s` seconds of settled beats.
    pub fn reading(&self, average_s: f64) -> LiveReading {
        let key = average_s.to_bits();
        let (of, r) = (self.newest.listening).get_or_init(|| (key, self.read_newest(average_s)));
        if *of == key {
            // Every test that reads twice looks for a change that kept it.
            #[cfg(test)]
            assert_eq!(
                format!("{r:?}"),
                format!("{:?}", self.read_newest(average_s)),
                "a stale newest reading"
            );
            return r.clone();
        }
        self.read_newest(average_s)
    }

    /// [`Self::reading`], worked out.
    fn read_newest(&self, average_s: f64) -> LiveReading {
        // Read as a file, to the end of the sound the newest read covered.
        self.reading_to(self.settled_to, f64::INFINITY, average_s)
    }

    /// The cuts in what has been heard: every break and every change of
    /// the beat rate heard ([`Self::rate_cuts`]), as holes of no width, and
    /// every masked stretch and other watch of an opened take's. Live time
    /// is true time.
    pub fn cuts(&self) -> Cuts<'static> {
        let breaks: Vec<Break> = self
            .breaks
            .iter()
            .map(|&audio_s| Break {
                audio_s,
                gap_s: 0.0,
            })
            .chain(self.rate_cuts())
            .collect();
        let others = crate::other_rate::spans(&self.log_other_rates);
        Cuts::new(
            None,
            &breaks,
            &crate::session::with_holes(&self.masked, &others),
        )
    }

    /// The other watches of an opened take, heard at another beat rate
    /// than it is read at and left out of its readings
    /// ([`BeatLog::other_rates`]).
    pub fn log_other_rates(&self) -> &[crate::other_rate::OtherRate] {
        &self.log_other_rates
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
        if self.heard_cuts(end_s).heard_from(end_s) <= 0.0 {
            measure::HeardSince::Start
        } else {
            measure::HeardSince::Break
        }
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
            self.rate_windows(st, self.beats_from(st, from), b, (from, end_s))
        });
        (from, windows)
    }

    /// The rate's 10 s windows of `beats`, clear of `st`'s holes, from
    /// `from` to `to` s ([`Cuts::windows`]), each fitted once ([`RateFits`]).
    fn rate_windows(
        &self,
        st: &Stretch,
        beats: &[Beat],
        bph: u32,
        span: (f64, f64),
    ) -> Vec<WindowFit> {
        let lay = (RATE_W, RATE_STEP, GAP_S);
        let fits = &self.newest.rate_fits;
        (st.holes).windows_by(beats, span, lay, |b, s| fits.of(b, bph, s))
    }

    /// The take's rate windows nearest a reading whose run from `run_from`
    /// holds the windows `run`, outside the masks and across its cuts,
    /// that the rate's ± borrows its noise from where the run holds too
    /// few (#1470): those before the run, ending by its start, then the
    /// run's own. All lie on the take's one tiling (#636). None before the beat
    /// rate heard last changed: another watch's (#3450).
    fn take_rate_windows(
        &self,
        st: &Stretch,
        bph: Option<u32>,
        run_from: f64,
        run: &[WindowFit],
    ) -> Vec<WindowFit> {
        let since = self.rate_stretch_at(run_from).0;
        bph.map_or_else(Vec::new, |b| {
            crate::session::nearest_windows(
                (run_from, run_from, run_from),
                RATE_FIRST_REACH_S,
                |a, _| {
                    let a = a.max(since);
                    let beats = self.beats_from(st, a);
                    let w = self.rate_windows(st, beats, b, (a, run_from));
                    let mut w = crate::clean::counted(w, beats);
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
        let since = self.rate_stretch_at(end_s).0;
        crate::session::nearest_windows(
            (end_s, end_s, end_s),
            crate::session::AMPLITUDE_FIRST_REACH_S,
            |a, _| {
                let a = a.max(since);
                crate::session::stretch_windows(&st.holes, self.amp_within(a, end_s), a, end_s)
            },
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
        (end_s, average_s, rate): (f64, f64, Option<f64>),
    ) -> measure::Assessment {
        // The rate's ± is scaled to the averaging time by `measure`.
        measure::assess_in(
            rate_windows,
            wins,
            take,
            &measure::Context {
                watch_heard: no_watch.is_none(),
                no_watch_reason: no_watch.unwrap_or_default(),
                bph_heard: self.set_rate_heard(end_s, no_watch, rate),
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

    /// Whether the run holds a good beat, of the take's `beats`.
    fn holds_good(&self, beats: &[Beat]) -> bool {
        beats[self.lo..self.hi].iter().any(Beat::is_good)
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
/// median of the envelope, as the readings give it, over the sound: runs
/// of exact zeros 1 s or longer, and the beats in them, left out
/// ([`silent_runs`], #2816). `None` where no beat is found outside those
/// runs, which have no peak to measure (#2546), or where the median of the
/// rest is zero (all digital silence, or a muted input).
pub fn signal_figure(env: &[f32], fs: f64, beats: &[Beat]) -> Option<f32> {
    snr(env, fs, beats)
}

/// Median beat peak over the median of the envelope, both over its
/// sound ([`silent_runs`] left out), or `None` with no beats there or
/// when that median is zero.
fn snr(env: &[f32], fs: f64, beats: &[Beat]) -> Option<f32> {
    let silent = silent_runs(env, fs);
    let w = (0.001 * fs) as usize;
    let mut peaks: Vec<f32> = beats
        .iter()
        .filter_map(|b| {
            let c = (b.time * fs).round() as usize;
            let a = c.saturating_sub(w);
            let z = (c + w).min(env.len());
            let sound = !silent.iter().any(|r| r.contains(&c));
            (sound && a < z).then(|| env[a..z].iter().copied().fold(0.0, f32::max))
        })
        .collect();
    if peaks.is_empty() {
        return None;
    }
    let floor = snr_floor(env, &silent);
    (floor > 0.0).then(|| median_f32(&mut peaks) / floor)
}

/// The digital silences in an envelope `env`: its runs of exact zeros at
/// least [`silence_run`] long, sample ranges. The signal figure is read
/// over the rest, its peaks and its floor alike (#2816).
fn silent_runs(env: &[f32], fs: f64) -> Vec<std::ops::Range<usize>> {
    crate::dsp::zero_runs(env, silence_run(fs)).collect()
}

/// The digital silence an envelope `env` opens on, samples: the first of
/// [`silent_runs`] where it starts at the envelope's start, else 0. A
/// check that finds its beats over a whole file finds them from here, so
/// the silence does not misplace them (#2816).
pub(crate) fn leading_silence(env: &[f32], fs: f64) -> usize {
    silent_runs(env, fs)
        .first()
        .filter(|r| r.start == 0)
        .map_or(0, |r| r.end)
}

/// The envelope's median that [`snr`] divides by, over its sound: the
/// digital silences in it (`silent`, [`silent_runs`]) are no noise
/// floor. A window ending in one, the watch going quiet, read its floor
/// low, and Auto locked on to a rate the sound before it did not bear
/// out (#2816). Shorter runs of zeros count, so a muted input's lone
/// samples still leave a median of zero, and no figure. Zero with no
/// sound.
fn snr_floor(env: &[f32], silent: &[std::ops::Range<usize>]) -> f32 {
    let mut all: Vec<f32> = (0..env.len())
        .step_by(7)
        .filter(|k| !silent.iter().any(|r| r.contains(k)))
        .map(|k| env[k])
        .collect();
    if all.is_empty() {
        return 0.0;
    }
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
pub(crate) fn lock_rate_in(
    x: &[f32],
    win: usize,
    fs: f64,
    a: &AnalysisConfig,
    min_snr: f32,
) -> Option<u32> {
    let window_s = LiveConfig::default().window_s;
    let need_s = sound_needed_s(window_s, false);
    let x = &x[x.len() - win..][pass_sound(x, win, fs, need_s)?..];
    let env = envelope(x, fs, &a.envelope);
    // No beat in it can stand `min_snr` over the floor where no sample
    // does, and none clips where no sample clips: then it cannot lock,
    // at whatever rate, so no rate is guessed (the same test, sooner).
    let floor = snr_floor(&env, &silent_runs(&env, fs));
    let peak = env.iter().copied().fold(0.0_f32, f32::max);
    let clips = !crate::diagnose::clipped_indices(x, crate::analysis::CLIP_LEVEL).is_empty();
    if !clips && (floor <= 0.0 || peak / floor < min_snr) {
        return None;
    }
    let bph = beats::guess_bph(&env, fs);
    let (b, _) = beats::detect(&env, fs, bph);
    locks_on(x, &env, fs, &b, min_snr).then_some(bph)
}

/// Seconds with no watch heard after which a guessed rate is let go: a
/// long silence, and the next watch may beat at another rate.
pub(crate) const QUIET_LET_GO_S: f64 = 5.0;

/// The share of a window ([`LiveConfig::window_s`]) of sound a pass
/// waits for before it reads: listening's first pass, and so its first
/// lock, comes once 3 of a 4 s window are heard. A file's reading follows
/// listening's lock on the same passes (#2548).
pub(crate) const PASS_SOUND_SHARE: f64 = 0.75;

/// Where the sound a pass reads starts in its window, the last `win`
/// samples of `x` (whatever is before them is the sound before the
/// window, up to [`silence_run`] of it), or `None` while the window holds
/// less than `need_s` of sound after a silence ([`sound_after_silence`]).
/// A window half silent has no signal figure (its envelope's median is
/// zero), and one that opens on silence tracks the beats from a start
/// with no beat in it: back from a dropout, live read a loud watch at
/// thousands of s/d off its first beats (#2780).
pub(crate) fn pass_sound(x: &[f32], win: usize, fs: f64, need_s: f64) -> Option<usize> {
    let from = silence_end(x, win, fs);
    ((win - from) as f64 >= need_s * fs).then_some(from)
}

/// Where the sound after a digital silence starts in the window, the last
/// `win` samples of `x` ([`sound_after_silence`] over `x`, which holds the
/// sound before the window too): 0 with none in it.
fn silence_end(x: &[f32], win: usize, fs: f64) -> usize {
    sound_after_silence(x, fs).saturating_sub(x.len() - win)
}

/// The sound a pass waits for, seconds, in a window of `window_s`: for a
/// lock, [`PASS_SOUND_SHARE`] of a window, at a take's start and after a
/// digital silence alike; on a lock held, [`beats::ONSET_BLOCK_S`] after
/// a silence, a stretch that holds a beat at every standard rate, so the
/// watch is found again within about a second of its return (Norm on
/// #2247).
pub(crate) fn sound_needed_s(window_s: f64, locked: bool) -> f64 {
    if locked {
        beats::ONSET_BLOCK_S
    } else {
        PASS_SOUND_SHARE * window_s
    }
}

/// The shortest digital silence a pass reads past, samples:
/// [`beats::ONSET_BLOCK_S`], longer than the slowest standard rate's
/// beat, so never the quiet between a watch's beats, nor a dropout of a
/// fraction of a second.
pub(crate) fn silence_run(fs: f64) -> usize {
    (beats::ONSET_BLOCK_S * fs) as usize
}

/// Where the sound after the latest digital silence in `x` starts,
/// samples: the end of the latest run of exact zeros at least
/// [`silence_run`] long that sound follows. Silence at the end, a watch
/// going quiet, is read as it is. 0 with no such silence.
pub(crate) fn sound_after_silence(x: &[f32], fs: f64) -> usize {
    let run = silence_run(fs);
    let Some(last) = x.iter().rposition(|&v| v != 0.0) else {
        return 0;
    };
    let mut zeros = 0;
    for i in (0..last).rev() {
        if x[i] == 0.0 {
            zeros += 1;
            if zeros >= run {
                // The first sample after the run.
                return i + zeros;
            }
        } else {
            zeros = 0;
        }
    }
    0
}

/// Where the sound before a digital silence that `x` ends in ends,
/// samples: the start of a closing run of exact zeros at least
/// [`silence_run`] long with sound before it. `x.len()` with none, and
/// where `x` is all silence.
pub(crate) fn sound_before_silence(x: &[f32], fs: f64) -> usize {
    match x.iter().rposition(|&v| v != 0.0) {
        Some(last) if x.len() - (last + 1) >= silence_run(fs) => last + 1,
        _ => x.len(),
    }
}

/// Averaging times offered for the readings, seconds: the app's Average
/// Over, and what `analyze --trend-average` takes.
pub const AVERAGES: [f64; 8] = [2.0, 4.0, 8.0, 10.0, 12.0, 20.0, 30.0, 60.0];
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
            // A watch heard on too short a fit for figures is still heard
            // (#2731).
            heard: r.beats_used > 0 && (r.watch_heard || r.fit_waiting) && r.listening.is_none(),
        }
    }
}

impl LiveAnalyzer {
    /// The readings over the whole of what has been heard, each averaged
    /// over `average_s` ([`Self::reading_at`]), at [`trend_times`].
    pub fn trend(&self, average_s: f64) -> Vec<TrendReading> {
        self.trend_from(0.0, average_s)
    }

    /// [`Self::trend`]'s readings from `from_s` seconds on.
    pub fn trend_from(&self, from_s: f64, average_s: f64) -> Vec<TrendReading> {
        if let Some(mut t) = self.trend_as_file(average_s) {
            t.retain(|r| r.t >= from_s);
            return t;
        }
        trend_times(self.duration_s())
            .into_iter()
            .filter(|&t| t >= from_s)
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
pub use as_file::AS_FILE_MAX_S;
mod held;
mod kept_trend;
mod locks;
pub use kept_trend::keep_trend_point;
mod numbering;
pub use numbering::NumberingSeen;
mod by_timing;
mod figures;
mod floors;
mod heard;
mod reach;
mod read_again;
mod rebuild;
mod refused;
pub(crate) use by_timing::{held_guess, number_peaks, pass_span, timing_heard_rate, HeldGuess};
mod unheard;
pub use unheard::{heard_seconds, heard_spans, in_spans, spans_outside, unheard_spans};

#[cfg(test)]
mod copies_tests;
#[cfg(test)]
mod few_windows_tests;
#[cfg(test)]
mod glitch_tests;
#[cfg(test)]
mod jump_tests;
#[cfg(test)]
mod kept_tests;
#[cfg(test)]
mod lost_rate_tests;
#[cfg(test)]
mod newest_tests;
#[cfg(test)]
mod one_side_tests;
#[cfg(test)]
mod pause_sides_tests;
#[cfg(test)]
mod put_back_tests;
#[cfg(test)]
mod silence_tests;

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
mod two_watches_tests;

#[cfg(test)]
pub(crate) mod guessed_rate_tests;

#[cfg(test)]
mod quiet_watch_tests;
