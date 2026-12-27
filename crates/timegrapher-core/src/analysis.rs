//! The whole pipeline: recording in, per-beat log and summary out.

use crate::amplitude::{AmplitudeConfig, AmplitudeWindow};
use crate::audio::Audio;
use crate::beats::{self, Beat};
use crate::confidence::{Confidence, Doubts};
use crate::dsp::percentile;
use crate::dsp::{envelope, EnvelopeConfig};
use crate::measure::NoWatchReason;
use crate::periodicity::{self, Component, Series};
use crate::timing::{self, TimingFit, WindowFit};
use crate::usbclock::{self, UsbClock};
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct AnalysisConfig {
    /// Beat rate; `None` guesses it from the recording.
    pub bph: Option<u32>,
    /// Where `bph` came from (`None` with no `bph`: Auto).
    pub bph_from: Option<crate::set_rate::BphFrom>,
    /// On Auto, the rate a take of two watches is read at in place of the
    /// guess: the one heard the longest as it was listened to, as its
    /// `session.json` keeps it ([`crate::set_rate::read_as_recorded`],
    /// Norm on #3450).
    pub bph_heard_longest: Option<u32>,
    pub envelope: EnvelopeConfig,
    pub amplitude: AmplitudeConfig,
    /// Window for the rate-over-time series, seconds.
    pub rate_window_s: f64,
    /// Window for amplitude measurements, seconds.
    pub amplitude_window_s: f64,
    pub escape_teeth: u32,
    /// The lift angle comes from the calibre or the user, not a default.
    pub lift_known: bool,
    /// The filter the beats are read through (#3015), at the engine's
    /// intake, once, from the recording's first sample
    /// ([`crate::whine`]).
    pub usb_whine: crate::whine::UsbWhine,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        AnalysisConfig {
            bph: None,
            bph_from: None,
            bph_heard_longest: None,
            envelope: EnvelopeConfig::default(),
            amplitude: AmplitudeConfig::default(),
            rate_window_s: crate::measure::RATE_WINDOW_S,
            amplitude_window_s: crate::distribution::STRETCH_S,
            escape_teeth: crate::take::ESCAPE_TEETH,
            lift_known: false,
            usb_whine: crate::whine::UsbWhine::Off,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub duration_s: f64,
    pub sample_rate: u32,
    pub bph: u32,
    /// The supplied beat rate (option, calibre or session file), never a guess.
    /// With no supplied rate, no-watch text gives scatter only in ms (#857).
    pub bph_set: Option<u32>,
    /// Where `bph_set` came from; left out with no rate set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bph_set_from: Option<crate::set_rate::BphFrom>,
    /// The beat rate the recording sounds like, when a set `bph` differs
    /// from it: every reading is then measured against the set rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bph_heard: Option<u32>,
    /// On Auto, whether `bph` was only guessed: listening locks on at it
    /// nowhere in the sound ([`crate::stream::lock_heard_in`]), so no rate
    /// was heard (Norm on #2548). [`Self::rate`] then gives none.
    #[serde(skip)]
    pub rate_guessed: bool,
    pub beats_found: usize,
    /// `beats_found` over the beats the recording's length holds at `bph`.
    pub beats_found_fraction: f64,
    /// False when a regular beat was looked for and not found, as on an
    /// empty stand: the readings below are then left out, since they would
    /// describe noise, and `jitter_us` gives the timing scatter. Regularity
    /// is assessed only with [`crate::measure::SHORT_SPAN_S`] of sound or
    /// more; a shorter recording keeps its readings and this stays true
    /// (see [`crate::measure::watch_heard`]).
    pub watch_heard: bool,
    /// Fit over the whole recording; its beat error is the drop's.
    pub overall: Option<TimingFit>,
    /// Signed beat error measured from the unlock, the figure checked
    /// against tg's beat error in regress: median over the amplitude
    /// windows, ms. Positive means Tick comes late; each take starts
    /// positive ([`crate::beats::SideCheck`]).
    pub beat_error_unlock_ms: Option<f64>,
    /// Source of the selected beat error, absent when neither event was read.
    pub beat_error_source: Option<crate::session::BeatErrorSource>,
    /// Spread of the windowed rate (5th and 95th percentiles), s/d.
    pub rate_p05: Option<f64>,
    pub rate_p95: Option<f64>,
    /// Median per-beat timing jitter (the timing scatter) within the rate
    /// windows, microseconds.
    pub jitter_us: Option<f64>,
    /// `jitter_us` as a share of the beat period at `bph`, 0 to 1 (see
    /// [`beats::timing_scatter_fraction`]); what `watch_heard` is decided on.
    pub timing_scatter_fraction: Option<f64>,
    /// Median amplitude over the recording, degrees.
    pub amplitude_deg: Option<f64>,
    pub amplitude_even_deg: Option<f64>,
    pub amplitude_odd_deg: Option<f64>,
    /// Standard errors of the three amplitudes above, degrees: their
    /// precision from the spread between windows, not their accuracy,
    /// which rests on the lift angle (see [`crate::confidence::standard_error`]).
    pub amplitude_se_deg: Option<f64>,
    pub amplitude_even_se_deg: Option<f64>,
    pub amplitude_odd_se_deg: Option<f64>,
    pub lift_deg: f64,
    /// The escapement read for (#2313), given only for a co-axial: its
    /// beat error is the unlock's or none, and its amplitude an estimate.
    #[serde(skip_serializing_if = "crate::escapement::Escapement::is_swiss_lever")]
    pub escapement: crate::escapement::Escapement,
    /// Strongest periodic components of the timing and the amplitude.
    pub timing_periods: Vec<Component>,
    pub amplitude_periods: Vec<Component>,
    /// How much of the recording is clipped.
    pub clipping: Clipping,
    /// The sound card's clock error from the USB lines in the recording,
    /// when it has them. Rates above stay on the card's clock, as tg reads
    /// them; [`Summary::rate_corrected_s_per_day`] is the corrected rate.
    /// A reading that doesn't apply ([`UsbClock::applies`]) is kept here
    /// with its `withheld` reason, corrects nothing, and is a caveat.
    pub usb_clock: Option<UsbClock>,
    /// The whole-recording rate on the card's clock, as tg reads it: the
    /// same figure as `overall`'s, given here beside the corrected one, s/d.
    pub rate_s_per_day: Option<f64>,
    /// Rate corrected onto true time with `usb_clock`, when it applies, s/d.
    pub rate_corrected_s_per_day: Option<f64>,
    /// Conditions detected, as flags; each set one is also a caveat.
    pub doubts: Doubts,
    /// Each reading's ± (standard error) for rate, amplitude and beat
    /// error; `None` when no regular beat is found.
    pub confidence: Option<Confidence>,
    /// Conditions detected that the readings rest on, each with its
    /// figure (see [`crate::measure`]); empty when none is.
    pub caveats: Vec<crate::measure::Caveat>,
    /// The shape of the Tick and Tock and the beat error early and late
    /// (see [`crate::shape::Measures`]); `None` when no readings are given.
    pub shape: Option<crate::shape::Measures>,
    /// The reading waits for its verdict, under 10 s of sound
    /// ([`crate::measure::awaiting_verdict`], #2333): no figures and no
    /// verdict either way. Not in the JSON, which says so by its missing
    /// figures and its `short_span` caveat.
    #[serde(skip)]
    pub awaiting: bool,
}

impl Summary {
    /// [`Self::withhold_readings`] while the reading waits for its
    /// verdict ([`Self::awaiting`]).
    pub fn withhold_while_awaiting(&mut self) {
        if self.awaiting {
            self.withhold_readings();
        }
    }

    /// Where `other_watches` are left out and leave too few beats to time,
    /// no watch is heard at the rate read at, as a take's reading says it:
    /// the caveat [`crate::measure::Caveat::OtherRateHeard`] names the rate
    /// heard (Felix 93 on #4411).
    fn no_watch_but_others(&mut self, other_watches: bool) {
        if other_watches && self.overall.is_none() && self.heard_as_watch() {
            self.withhold_readings();
            self.watch_heard = false;
        }
    }

    /// Clear every reading, as when no regular beat is found: they would
    /// describe noise. What says so (`watch_heard`, `jitter_us`,
    /// `timing_scatter_fraction`, `beats_found`) and what describes the recording and the sound card
    /// stay.
    pub fn withhold_readings(&mut self) {
        self.overall = None;
        self.beat_error_unlock_ms = None;
        self.beat_error_source = None;
        self.caveats
            .retain(|c| !matches!(c, crate::measure::Caveat::BeatErrorFromDrop { .. }));
        self.rate_p05 = None;
        self.rate_p95 = None;
        self.amplitude_deg = None;
        self.amplitude_even_deg = None;
        self.amplitude_odd_deg = None;
        self.amplitude_se_deg = None;
        self.amplitude_even_se_deg = None;
        self.amplitude_odd_se_deg = None;
        self.timing_periods.clear();
        self.amplitude_periods.clear();
        self.rate_s_per_day = None;
        self.rate_corrected_s_per_day = None;
        self.confidence = None;
        self.shape = None;
    }

    /// The beat rate heard or set ([`crate::measure::rate_given`]): none
    /// on Auto where the verdict hears no watch, or where it still waits
    /// and the rate was only guessed ([`Self::rate_guessed`]), as a
    /// reading opened from the log gives none (Norm on #2548 and #2669).
    pub fn rate(&self) -> Option<u32> {
        crate::measure::rate_given(
            self.bph_set.is_some(),
            self.rate_guessed,
            self.watch_heard,
            self.awaiting,
        )
        .then_some(self.bph)
    }

    /// Whether the reading gives a rate in s/d: a watch heard
    /// ([`Self::heard_as_watch`], which gives [`Self::rate`] a rate), not
    /// off every standard rate on Auto (`off_standard_rate`,
    /// [`Self::read_off_standard`]) nor read from too few of its windows
    /// ([`crate::measure::no_rate`]), as the headline's `rate_s_per_day`
    /// (#2404).
    pub fn gives_rate(&self) -> bool {
        self.heard_as_watch() && crate::measure::no_rate(&self.caveats).is_none()
    }

    /// Whether a watch is heard: its verdict says so and is not still
    /// waiting ([`Self::awaiting`]). A reading still waiting, under 10 s,
    /// has heard none yet (#2333), however `watch_heard` reads.
    pub fn heard_as_watch(&self) -> bool {
        self.watch_heard && !self.awaiting
    }

    /// Count no beats of a watch where none is heard (Norm on #2378), or
    /// none yet ([`Self::heard_as_watch`], #2333):
    /// the peaks found are noise, so `beats_found` and its share are 0
    /// ([`crate::measure::watch_beats`]), and `beats_missing` follows from
    /// that share by its one rule, with its caveat. No rate is heard in
    /// noise: `bph_heard` and the `set_rate_disagrees` caveat are left
    /// out, but for a watch beating at another rate, whose beats skip
    /// places and whose rate heard is named ([`crate::set_rate::judged`]),
    /// and with no rate set, so is `timing_scatter_fraction`, a
    /// share of a rate guessed from noise. `jitter_us` stays, the
    /// evidence. Only the documents that count beats this way call it
    /// (`analyze/3`, [`crate::analyze_doc::body`]); the verdict itself
    /// is made before, on the fraction at the rate tried (#857).
    pub fn count_no_watch(&mut self) {
        if self.heard_as_watch() {
            return;
        }
        let (found, _) =
            crate::measure::watch_beats(false, self.beats_found, self.bph, self.bph_set);
        // The rate given as every reading gives it: under 10 s a lock
        // still gives one (`measure::rate_given`, #2949).
        let bph = self.rate();
        self.beats_found = found;
        self.beats_found_fraction = 0.0;
        // The rate heard stays where a set rate is still judged: a watch
        // beating at another rate, whose beats skip places (Max 121 on
        // #2904, `set_rate::judged`).
        let judged =
            crate::set_rate::judged(false, crate::measure::no_watch_reason_in(&self.caveats));
        if !judged {
            self.bph_heard = None;
        }
        if bph.is_none() {
            self.timing_scatter_fraction = None;
        }
        // Beats missing only where the verdict says no watch (#2378): while
        // it waits under 10 s the 0 means none counted yet, not beats the
        // rate expects missing (Norm 159 on #3008), as a session reading
        // gives no caveat there.
        self.doubts.beats_missing =
            !self.watch_heard && crate::measure::beats_missing(self.beats_found_fraction);
        self.caveats.retain(|c| match c {
            crate::measure::Caveat::BeatsMissing { .. } => false,
            crate::measure::Caveat::SetRateDisagrees { .. } => judged,
            _ => true,
        });
        if self.doubts.beats_missing {
            crate::measure::add(
                &mut self.caveats,
                crate::measure::Caveat::BeatsMissing {
                    fraction: self.beats_found_fraction,
                },
            );
        }
    }

    /// A reading in a lock judged off every standard rate on Auto
    /// ([`crate::timing::OffStandard::of`], Norm on #2223 and #2316): the
    /// rate readings and their ± are left out, and the caveat
    /// `off_standard_rate` gives the beat rate heard from `overall`, on
    /// the card's clock or corrected at `ppm` fast where the reader
    /// corrects it ([`crate::analyze_doc::body`]). A caveat made before is
    /// made again; the verdict is never judged again here. `overall`
    /// stays: it is the fit at `bph`, and the drop beat error is read
    /// from it.
    pub fn read_off_standard(&mut self, ppm: Option<f64>) {
        // A reading read before keeps its rate's ± in the caveat, as
        // `bph × σ / 86,400` ([`crate::timing::MeasuredRate::of`]).
        let before = crate::measure::off_standard(&self.caveats)
            .and_then(|o| o.bph_measured_se)
            .map(|s| s * 86_400.0 / f64::from(self.bph));
        self.caveats
            .retain(|c| !matches!(c, crate::measure::Caveat::OffStandardRate(_)));
        let rate = self.overall.as_ref().map(|f| {
            ppm.map_or(f.rate_s_per_day, |p| {
                crate::clockstore::correct_rate(f.rate_s_per_day, p)
            })
        });
        let se = self.confidence.as_ref().and_then(|c| c.rate.se).or(before);
        let Some(o) = crate::timing::OffStandard::reading(self.bph, rate, se) else {
            return;
        };
        self.withhold_rate();
        crate::measure::off_standard_withheld(o, self.confidence.as_mut(), &mut self.caveats);
    }

    /// A watch's reading whose rate was read from too few of its windows
    /// (`rate`, over `beats`) gives none, and the caveat says why, as a
    /// take's reading does (#4525). `overall` stays, as off every standard rate.
    fn withhold_rate_if_too_few(&mut self, rate: crate::confidence::Coverage, beats: &[Beat]) {
        if self.heard_as_watch() && rate.withholds_rate(beats) {
            self.withhold_rate();
            let figure = crate::confidence::Figure::Rate;
            let caveat = crate::measure::Caveat::reading_windows(figure, rate);
            crate::measure::add(&mut self.caveats, caveat);
        }
    }

    /// Give no rate in s/d, its spread or its ±.
    fn withhold_rate(&mut self) {
        self.rate_s_per_day = None;
        self.rate_corrected_s_per_day = None;
        (self.rate_p05, self.rate_p95) = (None, None);
        if let Some(c) = self.confidence.as_mut() {
            c.rate.se = None;
        }
    }

    /// The sound card's clock is known from elsewhere (a stored or given
    /// correction): the `clock_unknown` condition no longer holds.
    pub fn clock_known(&mut self) {
        self.doubts.clock_unknown = false;
        self.caveats
            .retain(|c| *c != crate::measure::Caveat::ClockUnknown);
    }

    /// The beat error this reading leads with, signed, ms, and where it
    /// is from: the one [`settle_beat_error`] chose (`beat_error_source`),
    /// read back, never chosen again, so every reader of a summary (the
    /// doctor's quick look among them, #2095) gives the same one.
    pub fn headline_beat_error(&self) -> Option<(f64, crate::session::BeatErrorSource)> {
        use crate::session::BeatErrorSource;
        let source = self.beat_error_source?;
        let value = match source {
            BeatErrorSource::Unlock => self.beat_error_unlock_ms,
            BeatErrorSource::Drop => self.overall.and_then(|f| f.beat_error_ms),
        }?;
        Some((value, source))
    }
}

/// How much of the recording is clipped: the samples, and the beats with a
/// clipped sample in their sound.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Clipping {
    /// Clipped samples (see [`crate::diagnose::clipped_indices`]).
    pub samples: usize,
    /// Beats with a clipped sample within their template window.
    pub beats: usize,
    /// `beats` as a fraction of the beats found.
    pub beat_fraction: f64,
    /// Highest sample, dB relative to full scale.
    pub peak_dbfs: f64,
}

impl Clipping {
    /// Above this share of clipped beats the `clipped` condition is named
    /// among the caveats.
    pub const NOTED_FRACTION: f64 = 0.01;

    pub fn measure(x: &[f32], fs: f64, beats: &[Beat]) -> Clipping {
        let idx = crate::diagnose::clipped_indices(x, CLIP_LEVEL);
        let (pre, post) = (
            (beats::PRE_S * fs).round() as usize,
            (beats::POST_S * fs).round() as usize,
        );
        let hit = |b: &Beat| {
            let c = (b.time * fs).round().max(0.0) as usize;
            let k = idx.partition_point(|&i| i < c.saturating_sub(pre));
            idx.get(k).is_some_and(|&i| i <= c + post)
        };
        let n = beats.iter().filter(|b| hit(b)).count();
        let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        Clipping::of(idx.len(), n, beats.len(), peak)
    }

    /// The clipping of `samples` clipped samples and `clipped` clipped
    /// beats of the `beats` found, with `peak` the loudest sample's size
    /// (full scale 1): as [`Self::measure`] counts it in a recording, or a
    /// streamed reading ([`crate::stream::BeatLog::clipped_samples`] and
    /// `clipped_beats`) counts it in a whole take.
    pub fn of(samples: usize, clipped: usize, beats: usize, peak: f32) -> Clipping {
        Clipping {
            samples,
            beats: clipped,
            beat_fraction: if beats == 0 {
                0.0
            } else {
                clipped as f64 / beats as f64
            },
            peak_dbfs: 20.0 * f64::from(peak).max(1e-10).log10(),
        }
    }

    /// Whether `fraction` of the beats clipped is enough to name the
    /// `clipped` caveat: more than [`Self::NOTED_FRACTION`]. The one rule
    /// every surface asks, from a [`Clipping`]'s `beat_fraction` or a stored
    /// one.
    pub fn noted_fraction(fraction: f64) -> bool {
        fraction > Self::NOTED_FRACTION
    }
}

/// A sample at or above this magnitude counts as clipped, as in `doctor`.
pub(crate) const CLIP_LEVEL: f32 = 0.99;

#[derive(Debug, Clone, Serialize)]
pub struct Analysis {
    pub summary: Summary,
    pub beats: Vec<Beat>,
    /// Each beat's offset from the whole-recording constant-rate fit, seconds.
    pub residuals: Vec<f64>,
    pub rate_windows: Vec<WindowFit>,
    pub amplitude_windows: Vec<AmplitudeWindow>,
    /// The rate of the lock read ([`crate::timing::lock_rate`]), from
    /// its first beats after any lead, cut at its jumps and pauses
    /// ([`lock_cuts`]): what [`analyze`] judges the lock on (Norm on #2316,
    /// #2405).
    #[serde(skip)]
    pub(crate) lock_rate: Option<f64>,
}

impl Analysis {
    /// Whether the reading gives none of `kind`'s window readings
    /// (`rate_windows`, `amplitude_windows`): the rate's where the
    /// summary gives no rate in s/d ([`Summary::gives_rate`]), and
    /// every kind's where no watch is heard, by the one rule
    /// [`crate::measure::withholds`] (#2404, #2355). The windows are the
    /// fits behind the summary; a reader publishing them asks this first.
    pub fn withholds(&self, kind: crate::steadiness::SeriesKind) -> bool {
        crate::measure::withholds(
            kind,
            self.summary.heard_as_watch(),
            self.summary.gives_rate(),
        )
    }
}

pub fn analyze(audio: &Audio, cfg: &AnalysisConfig) -> Analysis {
    let fs = audio.sample_rate as f64;
    // The sound the beats are read from: through the USB whine filter
    // where it is on (#3015). The stream reads `audio` and filters it
    // itself; clipping and the USB lines are read on `audio` as it came.
    let heard = cfg.usb_whine.heard(&audio.samples, fs);
    let env = envelope(&heard, fs, &cfg.envelope);
    let read = analyze_guessed(audio, cfg, &env);
    // Heard only where listening would lock on at the rate read at; a
    // rate guessed from sound it never locks on is none (Norm on #2548).
    let guessed =
        cfg.bph.is_none() && !crate::stream::lock_heard_in(&heard, fs, read.summary.bph, cfg);
    let mut read = judge_lock(audio, cfg, &env, read);
    let s = &read.summary;
    if guessed && s.watch_heard && !crate::measure::heard_at_a_guess(s.jitter_us, s.bph) {
        // Its verdict again, told that the rate is a guess (#3894).
        let mut again = read_take(audio, cfg, Some(s.bph), &[]);
        again.0.rate_guessed = true;
        read = analyze_read(audio, cfg, &env, again, (s.bph, s.bph));
    }
    if !guessed {
        // Another watch's part, looked for once the rate is settled: with
        // it in, the take's own watch may not be heard yet.
        let found = crate::other_rate::Read {
            beats: &read.beats,
            bph: read.summary.bph,
            lock_rate: read.lock_rate,
            duration_s: audio.duration(),
            sample_rate: audio.sample_rate,
        };
        let stream = stream_config(cfg, cfg.bph);
        let feed: crate::other_rate::Feed =
            &|spans, take| crate::other_rate::feed_held(&heard, spans, take);
        let others = crate::other_rate::find(&found, &stream, feed)
            .expect("sound held in memory reads without error");
        if !others.is_empty() {
            read = read_at(audio, cfg, &env, read.summary.bph, &others).0;
            read = judge_lock(audio, cfg, &env, read);
        }
    }
    read.summary.rate_guessed = guessed;
    read
}

/// The lock [`analyze`] read on Auto, judged once on its first
/// [`beats::GUESS_SPAN_S`] of beats ([`crate::timing::lock_rate`], Norm on
/// #2316): read again at the standard rate nearest the beat rate heard
/// when that is in reach and is not the rate guessed, as if it were set
/// (its `bph_set` stays none); off every standard rate
/// ([`Summary::read_off_standard`]) when none is in reach.
fn judge_lock(audio: &Audio, cfg: &AnalysisConfig, env: &[f32], mut read: Analysis) -> Analysis {
    let s = &read.summary;
    if cfg.bph.is_some() || !s.watch_heard {
        return read;
    }
    let bph = s.bph;
    let Some(rate) = read.lock_rate else {
        return read;
    };
    match crate::timing::OffStandard::nearest_in_reach(bph, rate) {
        Some(n) if n != bph => {
            let again = read_take(audio, cfg, Some(n), &[]);
            let again = analyze_read(audio, cfg, env, again, (n, n));
            if again.summary.watch_heard {
                return again;
            }
        }
        Some(_) => {}
        None => read.summary.read_off_standard(None),
    }
    read
}

/// [`analyze`]'s read at the rate set, or guessed on Auto, before its
/// lock is judged.
fn analyze_guessed(audio: &Audio, cfg: &AnalysisConfig, env: &[f32]) -> Analysis {
    let bph = (cfg.bph).unwrap_or_else(|| beats::guess_bph(env, audio.sample_rate as f64));
    let (first, after_lead) = read_at(audio, cfg, env, bph, &[]);
    let doubted = !first.summary.watch_heard || after_lead.is_some_and(|g| g != bph);
    if cfg.bph.is_some() || !doubted {
        return first;
    }
    // No watch at the rate guessed from the first 10 s of sound, or a
    // watch after a lead that sounds like another rate: those 10 s can be
    // a lead of stand noise before a slow watch (#1423). The recording is
    // read again at the rate it sounds like where the watch starts or,
    // with no watch heard, at the rate guessed as session reads a file,
    // afresh at each chunk's sound until a watch is heard.
    let settled = match after_lead {
        Some(g) if g != bph => g,
        _ => read_take(audio, cfg, None, &[]).0.bph,
    };
    if settled == bph {
        return first;
    }
    let again = read_take(audio, cfg, Some(settled), &[]);
    let again = analyze_read(audio, cfg, env, again, (settled, settled));
    if reads_better(&again.summary, &first.summary) {
        again
    } else {
        first
    }
}

/// The recording read at `bph`, but for the other watches' parts `others`,
/// and the rate guessed where the watch starts after a lead of noise, if
/// there was one.
fn read_at(
    audio: &Audio,
    cfg: &AnalysisConfig,
    env: &[f32],
    bph: u32,
    others: &[crate::other_rate::OtherRate],
) -> (Analysis, Option<u32>) {
    let fs = audio.sample_rate as f64;
    let (log, lead_s) = read_take(audio, cfg, Some(bph), others);
    // The rate heard is guessed where the watch starts, after any lead of
    // noise, which is not taken for a rate (#1423).
    let after_lead =
        lead_s.map(|t| beats::guess_bph(&env[((t * fs) as usize).min(env.len())..], fs));
    // A guess from sound that holds another watch's part can be that
    // watch's rate, so none is held against the rate set.
    let guessed = match cfg.bph {
        Some(_) if others.is_empty() => after_lead.unwrap_or_else(|| beats::guess_bph(env, fs)),
        _ => bph,
    };
    let read = analyze_read(audio, cfg, env, (log, lead_s), (bph, guessed));
    (read, after_lead)
}

/// Whether a second read of a recording (`again`, at another rate) is
/// kept over the first (#1423): when it hears a watch and the first does
/// not. When both do: the read that kept the larger share of the beats
/// its span holds (`kept_of`), by more than 2 standard errors of the
/// difference; within that, at exactly 2:1, the higher rate, as a read at
/// half the watch's rate keeps every other beat at a full share; else the
/// one whose scatter within 10 s windows (`overall.jitter_us`) is smaller:
/// about one line through a long take, the drift of its rate, the same at
/// both, would hide the difference (Norm 263 on #3638). A read at a
/// harmonic of the watch's rate sets beats on the wrong sound or between
/// beats, or keeps only the cleanest few. A tie keeps the first.
pub fn reads_better(again: &Summary, first: &Summary) -> bool {
    if !again.watch_heard {
        return false;
    }
    if !first.watch_heard {
        return true;
    }
    let (Some((k2, n2)), Some((k1, n1))) = (kept_of(again), kept_of(first)) else {
        return again.overall.is_some() && first.overall.is_none();
    };
    if let Some(higher) = crate::confidence::share_differs(k1, n1, k2, n2) {
        return higher;
    }
    if again.bph == 2 * first.bph || first.bph == 2 * again.bph {
        return again.bph > first.bph;
    }
    let sd = |s: &Summary| s.overall.map_or(f64::INFINITY, |f| f.jitter_us);
    sd(again) < sd(first)
}

/// A read's beats kept by its rate fit (at most as many as it holds), and
/// the beats its span holds at its rate, any lead of noise and other
/// watch's parts left out, counting the beats at both ends as the kept ones
/// are counted.
fn kept_of(s: &Summary) -> Option<(f64, f64)> {
    let left_out = s.caveats.iter().map(|c| match c {
        crate::measure::Caveat::LeadLeftOut { seconds } => *seconds,
        crate::measure::Caveat::OtherRateHeard { from_s, to_s, .. } => to_s - from_s,
        _ => 0.0,
    });
    let span = s.duration_s - left_out.sum::<f64>();
    let held = crate::beats::expected_beats(span, s.bph) + 1.0;
    s.overall
        .filter(|_| span > 0.0)
        .map(|f| ((f.beats_used as f64).min(held), held))
}

/// [`analyze`] of a recording read at `bph` (`log`, with any lead of
/// noise left out up to `lead_s`), `guessed` the rate it sounds like.
fn analyze_read(
    audio: &Audio,
    cfg: &AnalysisConfig,
    env: &[f32],
    (log, lead_s): (crate::stream::BeatLog, Option<f64>),
    (bph, guessed): (u32, u32),
) -> Analysis {
    let from_s = lead_s.unwrap_or(0.0);
    let lock_rate = crate::timing::lock_rate(&log.beats, bph, &lock_cuts(&log.jumps, &log.beats));
    // Another watch's part, heard at another beat rate, is left out as a
    // mask is, and named (Norm on #3450).
    let others = crate::other_rate::spans(&log.other_rates);
    // Under 10 s the beats' averaged sound says whether a watch is heard.
    let beat_sound = log.beat_sound((from_s, audio.duration()), &[], &[], &cfg.amplitude);
    let at = (bph, log.rate_guessed);
    let (beats, amplitude_windows) = (log.beats, log.amplitude_windows);
    let fits = fit_take(
        &beats,
        &amplitude_windows,
        (&log.jumps, &others),
        bph,
        from_s,
        audio.duration(),
        cfg,
    );
    let rates = fits.rates();
    let (timing_periods, amplitude_periods) =
        periods(&beats, &fits.residuals, &fits.clear, bph, cfg);

    // The whole take: its own values are all there are to borrow (#1470).
    let take: Vec<&AmplitudeWindow> = fits.clear.iter().collect();
    let se = |f: &dyn Fn(&AmplitudeWindow) -> Option<f64>| {
        crate::confidence::amplitude_windows_se(take.iter().copied(), &take, f)
    };
    let heard = hear(audio, &beats, at, &fits, (from_s, &others), beat_sound);
    let watch_heard = heard.no_watch.is_none();
    let (at, run) = ((cfg.bph, bph), (&beats[..], from_s));
    let one_sides = crate::set_rate::from_one_side(Some(guessed), at, run, &mut 0);
    let guessed = Some(guessed).filter(|_| !one_sides);
    let bph_heard = set_rate_heard(cfg, (bph, guessed), &fits, &heard, lock_rate);
    // A withheld figure has no ± (#1429).
    let f = &fits.figures;
    let amplitude_se_deg = f.amplitude_deg.and(se(&|w| w.mean()));
    let assessment = assess_take(
        cfg,
        &beats,
        (&log.jumps, log.by_count.len(), &others),
        (bph, bph_heard),
        &fits,
        &heard,
        lead_s,
    );
    let mut confidence = assessment.confidence;
    if let Some(c) = confidence.as_mut() {
        f.floor_confidence(c);
    }
    let mut caveats = assessment.caveats;
    say_of_log(&mut caveats, log.lock_template_kept, &log.other_rates);
    let shape = (watch_heard && !heard.awaiting)
        .then(|| take_shape(env, audio.sample_rate, &beats, &fits, bph, cfg));
    let mut summary = Summary {
        bph_set: cfg.bph,
        bph_set_from: cfg.bph.and(cfg.bph_from),
        duration_s: audio.duration(),
        sample_rate: audio.sample_rate,
        bph,
        bph_heard,
        rate_guessed: false,
        beats_found: beats.len(),
        beats_found_fraction: heard.found_fraction(beats.len()),
        watch_heard,
        overall: fits.overall.map(|f| heard.scatter_of(f)),
        beat_error_source: None,
        beat_error_unlock_ms: fits.figures.beat_error_unlock_ms,
        rate_p05: percentile(&rates, 0.05),
        rate_p95: percentile(&rates, 0.95),
        jitter_us: heard.jitter_us,
        timing_scatter_fraction: beats::timing_scatter_fraction(heard.jitter_us, bph),
        amplitude_deg: fits.figures.amplitude_deg,
        amplitude_even_deg: fits.figures.amplitude_even_deg,
        amplitude_odd_deg: fits.figures.amplitude_odd_deg,
        amplitude_se_deg,
        amplitude_even_se_deg: f.amplitude_even_deg.and(se(&|w| w.even_deg)),
        amplitude_odd_se_deg: f.amplitude_odd_deg.and(se(&|w| w.odd_deg)),
        lift_deg: cfg.amplitude.lift_deg,
        escapement: cfg.amplitude.escapement,
        timing_periods,
        amplitude_periods,
        clipping: heard.clipping,
        usb_clock: heard.usb_clock,
        rate_s_per_day: fits.overall.map(|f| f.rate_s_per_day),
        rate_corrected_s_per_day: heard.usb_clock.and_then(|c| c.applied(None)).and_then(|c| {
            fits.overall
                .map(|f| crate::clockstore::correct_rate(f.rate_s_per_day, c.ppm))
        }),
        doubts: assessment.doubts,
        confidence,
        caveats,
        shape,
        awaiting: heard.awaiting,
    };
    summary.withhold_while_awaiting();
    summary.no_watch_but_others(!others.is_empty());
    settle_beat_error(&mut summary, fits.figures.drop_why());
    summary.withhold_rate_if_too_few(fits.rate, &beats);
    Analysis {
        summary,
        beats,
        residuals: fits.residuals,
        rate_windows: fits.rate_windows,
        amplitude_windows,
        lock_rate,
    }
}

/// Adds to `caveats` what a take's beats say of themselves: the lock's
/// template kept, and each other watch left out.
fn say_of_log(
    caveats: &mut Vec<crate::measure::Caveat>,
    template_kept: bool,
    others: &[crate::other_rate::OtherRate],
) {
    if template_kept {
        crate::measure::add(caveats, crate::measure::Caveat::LockTemplateKept);
    }
    for &o in others {
        crate::measure::add(caveats, o.into());
    }
}

/// What the beats say of whether a watch is heard, and how the sound was
/// taken.
struct Heard {
    /// The median timing scatter of the rate windows, in µs.
    jitter_us: Option<f64>,
    /// Why no watch is heard; none when one is.
    no_watch: Option<NoWatchReason>,
    /// No verdict yet: under 10 s of sound
    /// ([`crate::measure::awaiting_verdict`]). No figures then.
    awaiting: bool,
    /// The sound heard after any lead of noise.
    listened_s: f64,
    /// The beats expected over it.
    expected: f64,
    clipping: Clipping,
    usb_clock: Option<UsbClock>,
    /// The beats after any lead of noise are enough to judge and fall on
    /// every place of the rate's
    /// ([`crate::measure::skipped_places::holds_every_beat`]).
    every_place: bool,
}

impl Heard {
    /// `found` beats over those expected; 0 where none are.
    fn found_fraction(&self, found: usize) -> f64 {
        if self.expected > 0.0 {
            found as f64 / self.expected
        } else {
            0.0
        }
    }

    /// The whole take's `fit` with its jitter the scatter within the 10 s
    /// windows, where one is fitted: about one line through the take, a
    /// rate that drifts counts as scatter (Norm 263 on #3638).
    fn scatter_of(&self, fit: TimingFit) -> TimingFit {
        TimingFit {
            jitter_us: self.jitter_us.unwrap_or(fit.jitter_us),
            ..fit
        }
    }
}

/// The shape of a take's beats in `env` at `fs`, on its fitted beat period.
fn take_shape(
    env: &[f32],
    sample_rate: u32,
    beats: &[Beat],
    fits: &Fits,
    bph: u32,
    cfg: &AnalysisConfig,
) -> crate::shape::Measures {
    let (fs, escapement) = (f64::from(sample_rate), cfg.amplitude.escapement);
    let r = beats_shape(env, fs, beats, fits.overall.as_ref(), bph, escapement);
    crate::shape::Measures::of(&r, &fits.clear)
}

/// The shape of `beats` in `env` at `fs`, measured on the beat period of
/// their fit `overall` (or 3600/`bph` with none).
fn beats_shape(
    env: &[f32],
    fs: f64,
    beats: &[Beat],
    overall: Option<&TimingFit>,
    bph: u32,
    escapement: crate::escapement::Escapement,
) -> crate::shape::ShapeReport {
    let beat_s = crate::timing::beat_period_s(overall, bph);
    let cfg = crate::shape::ShapeConfig {
        escapement,
        ..Default::default()
    };
    crate::shape::analyze(env, fs, beats, beat_s, &cfg)
}

/// The shape of the beats [`analyze`] read from `audio` with `cfg` (`a`):
/// on `cfg`'s envelope, on
/// `a`'s beats, whose sides are named as its beat error names them
/// ([`beats::SideCheck`]), and on their fitted period. The one reading
/// behind `analyze`'s shape and `timegrapher shape`, so both give each
/// side the same sounds (#2104). Where `analyze` reads no shape (no
/// regular beat found, or no verdict yet), it is read on no beats: no
/// window and no figure, so nothing is measured on noise (#2371).
pub fn shape_report(
    audio: &Audio,
    cfg: &AnalysisConfig,
    a: &Analysis,
) -> crate::shape::ShapeReport {
    let fs = audio.sample_rate as f64;
    let heard = cfg.usb_whine.heard(&audio.samples, fs);
    let env = envelope(&heard, fs, &cfg.envelope);
    let s = &a.summary;
    let beats: &[Beat] = if s.shape.is_some() { &a.beats } else { &[] };
    let escapement = cfg.amplitude.escapement;
    beats_shape(&env, fs, beats, s.overall.as_ref(), s.bph, escapement)
}

/// Whether a watch is heard in `beats` at `bph`, listened to from
/// `from_s` but for the other watches' parts `others`, and how the sound
/// was taken.
fn hear(
    audio: &Audio,
    beats: &[Beat],
    (bph, only_guessed): (u32, bool),
    fits: &Fits,
    (from_s, others): (f64, crate::session::Spans<'_>),
    beat_sound: Option<bool>,
) -> Heard {
    let fs = audio.sample_rate as f64;
    let to_s = audio.duration();
    let listened_s = to_s - from_s - crate::session::masked_within(others, from_s, to_s);
    let jitter_us = fits.jitter_us;
    let assessed = crate::measure::regularity_assessed(listened_s, fits.holds_window);
    // Its beats are the whole take's, every run counted.
    let (no_watch, awaiting) = crate::measure::verdict_heard(
        audio.duration(),
        crate::measure::no_watch_reason_of(
            jitter_us,
            (bph, only_guessed),
            (assessed, beat_sound),
            (beats, f64::NEG_INFINITY),
        ),
    );
    Heard {
        jitter_us,
        no_watch,
        awaiting,
        listened_s,
        expected: crate::beats::expected_beats(listened_s, bph),
        clipping: Clipping::measure(&audio.samples, fs, beats),
        usb_clock: usbclock::measure(&audio.samples, audio.sample_rate),
        every_place: no_watch != Some(NoWatchReason::SkipsPlaces)
            && crate::measure::skipped_places::holds_every_beat(beats, from_s, bph),
    }
}

/// The beat rate heard that the rate set disagrees with
/// ([`crate::set_rate::disagrees_with`], Norm on #2326): judged at the rate
/// set, `bph`, against the rate `guessed` from the sound (none where it was
/// one side's alone, [`crate::set_rate::from_one_side`]) and the lock's
/// rate `lock_rate` ([`crate::timing::lock_rate`]), only where a watch is
/// heard, the rate measured first where the beats hold every place
/// (Norm 142 on #2904); naming the beat rate heard over the whole take
/// on the clock its rate is read on (its USB lines' where they apply).
fn set_rate_heard(
    cfg: &AnalysisConfig,
    (bph, guessed): (u32, Option<u32>),
    fits: &Fits,
    heard: &Heard,
    lock_rate: Option<f64>,
) -> Option<u32> {
    let rate = fits.overall.map(|f| {
        heard
            .usb_clock
            .and_then(|c| c.applied(None))
            .map_or(f.rate_s_per_day, |c| {
                crate::clockstore::correct_rate(f.rate_s_per_day, c.ppm)
            })
    });
    let measured = crate::timing::MeasuredRate::of(bph, rate, None).map(|m| m.bph);
    let verdict = (
        crate::set_rate::judged(heard.no_watch.is_none(), heard.no_watch),
        heard.awaiting,
    );
    crate::set_rate::disagrees_with(
        cfg.bph,
        verdict,
        heard.every_place,
        guessed,
        lock_rate,
        measured,
    )
}

/// A whole take's assessment, from its `jumps` and the jumps that name
/// Tick and Tock by count (`by_count`), less the other watches' parts
/// `others`, the rate read at and the beat rate
/// heard that a rate set disagrees with, its fits, and whether a watch is
/// heard; with a caveat for a lead of noise left out up to `lead_s`.
fn assess_take(
    cfg: &AnalysisConfig,
    beats: &[Beat],
    (jumps, by_count, others): (&[f64], usize, crate::session::Spans<'_>),
    (bph, bph_heard): (u32, Option<u32>),
    fits: &Fits,
    heard: &Heard,
    lead_s: Option<f64>,
) -> crate::measure::Assessment {
    let context = crate::measure::Context {
        watch_heard: heard.no_watch.is_none(),
        no_watch_reason: heard.no_watch.unwrap_or_default(),
        bph_heard,
        lift_known: cfg.lift_known,
        clock_known: heard.usb_clock.is_some_and(|c| c.applies(None)),
        beats: beats.len(),
        expected: heard.expected,
        clipped_fraction: heard.clipping.beat_fraction,
        span_s: beats_span(beats, others),
        listened_s: heard.listened_s,
        breaks: crate::breaks::events(jumps, beats, bph),
        sides_by_count: by_count,
        beat_error_as_size: fits.turned && fits.overall.is_some(),
        average_s: None,
    };
    let mut assessment = crate::measure::assess(
        &fits.rate_windows,
        &fits.clear.iter().collect::<Vec<_>>(),
        &context,
    );
    if let Some(t) = lead_s {
        // Another watch's part before it is named by itself (#3702).
        let seconds = t - crate::session::masked_within(others, 0.0, t);
        crate::measure::add(
            &mut assessment.caveats,
            crate::measure::Caveat::LeadLeftOut { seconds },
        );
    }
    if let Some(c) = heard.usb_clock.filter(|c| !c.applies(None)) {
        crate::measure::add(
            &mut assessment.caveats,
            crate::measure::Caveat::UsbLinesNotUsed {
                ppm: c.ppm,
                clock_disagrees: false,
            },
        );
    }
    // Why its amplitude is withheld, where the sides read out of range,
    // as a saved take's reading says it (#2625).
    let clear: Vec<&AmplitudeWindow> = fits.clear.iter().collect();
    let read = heard.no_watch.is_none() && !heard.awaiting;
    crate::session::say_no_amplitude_why_floored(
        &mut assessment.caveats,
        &clear,
        &fits.figures,
        fits.cells,
        read,
    );
    assessment
}

/// The timing and amplitude fits of a take's beats, with its jumps as cuts.
struct Fits {
    /// The amplitude windows clear of the jumps.
    clear: Vec<AmplitudeWindow>,
    /// The nominal amplitude windows the figures' share floor counts
    /// against ([`crate::session::floor_figures`]).
    cells: usize,
    /// Rate and beat error over the whole take, fitted piece by piece,
    /// and the clear windows' figures, as every reading of a stretch takes
    /// them ([`crate::session::stretch_fits`]).
    overall: Option<TimingFit>,
    /// Whether the beat error's sign turns between pieces.
    turned: bool,
    figures: crate::session::WindowFigures,
    /// Each beat's timing residual.
    residuals: Vec<f64>,
    /// The timing scatter of every rate window from `from_s` on, which
    /// says whether a watch is heard.
    jitter_us: Option<f64>,
    /// Those whose rate is a figure ([`crate::clean::counted`]).
    rate_windows: Vec<WindowFit>,
    /// Those, of the windows there were to read.
    rate: crate::confidence::Coverage,
    /// Whether a whole rate window fits from `from_s` on, clear of the
    /// jumps ([`crate::session::holds_scatter_window`]), so regularity is
    /// judged (#1688).
    holds_window: bool,
}

impl Fits {
    /// Each rate window's rate.
    fn rates(&self) -> Vec<f64> {
        self.rate_windows
            .iter()
            .map(|w| w.fit.rate_s_per_day)
            .collect()
    }
}

/// The fits of `beats` at `bph` from `from_s` to `duration`, cut at the
/// `jumps` and around the stretches `others` left out.
fn fit_take(
    beats: &[Beat],
    amplitude_windows: &[AmplitudeWindow],
    (jumps, others): (&[f64], crate::session::Spans<'_>),
    bph: u32,
    from_s: f64,
    duration: f64,
    cfg: &AnalysisConfig,
) -> Fits {
    // Where listening stopped and started again the beats jump, and no
    // count of beats across the hole is known: rate and timing are fitted
    // on each stretch between jumps, and no window spans one or takes in a
    // stretch with no beats.
    let jumps = jump_breaks(jumps);
    let holes = crate::clean::Cuts::new(None, &jumps, others);
    // Across a pause of more than `clean::GAP_S` between beats no beat
    // count is known either, so it is a cut too, as in `session` (Norm on
    // #2405): the one cut list for every fit over a stretch of beats.
    let cuts = holes.fit_cuts(beats);
    // The readings take only the amplitude windows clear of the jumps, as
    // `session` does: the windows themselves are kept whole.
    let clear: Vec<AmplitudeWindow> = holes
        .amplitude_windows(amplitude_windows)
        .into_iter()
        .cloned()
        .collect();
    let crate::session::StretchFits {
        fit: overall,
        turned,
        figures,
    } = crate::session::stretch_fits(beats, Some(bph), &cuts, &clear.iter().collect::<Vec<_>>())
        .on_enough(beats, &cuts, duration - from_s);
    let residuals =
        timing::residuals_pieces(beats, &cuts).unwrap_or_else(|| vec![f64::NAN; beats.len()]);
    let part = crate::session::window_part_s(amplitude_windows);
    // Too few windows give no window figure, as in `session` (#1429): the
    // figures' own windows (none before `from_s`, which the lead's
    // `keep_from` left out) against the cells from `from_s` on.
    // No break is listed here, so a window a jump cuts was there to read
    // (#4525).
    let to_read = crate::clean::Cuts::new(None, &[], others);
    let cells = crate::session::window_cells(&to_read, duration, part, from_s, duration);
    let figures = crate::session::floor_figures(figures, &clear.iter().collect::<Vec<_>>(), cells);
    let rate_windows = holes.windows(
        beats,
        bph,
        from_s,
        duration,
        cfg.rate_window_s,
        cfg.rate_window_s / 2.0,
        part,
    );
    let holds_window = crate::session::holds_scatter_window(
        &holes,
        from_s,
        duration,
        cfg.rate_window_s,
        cfg.rate_window_s / 2.0,
    );
    let jitter_us = crate::session::scatter_jitter_us(&rate_windows);
    let rate_windows = crate::clean::counted(rate_windows, beats);
    let grid = (cfg.rate_window_s, cfg.rate_window_s / 2.0);
    let used = rate_windows.len();
    let rate = crate::session::rate_coverage(&to_read, beats, used, (from_s, duration), grid);
    Fits {
        clear,
        cells,
        overall,
        turned,
        figures,
        residuals,
        jitter_us,
        rate_windows,
        rate,
        holds_window,
    }
}

/// The time from the first beat to the last, less the stretches `others`
/// left out; 0 with none.
fn beats_span(beats: &[Beat], others: crate::session::Spans<'_>) -> f64 {
    match (beats.first(), beats.last()) {
        (Some(a), Some(b)) => {
            b.time - a.time - crate::session::masked_within(others, a.time, b.time)
        }
        _ => 0.0,
    }
}

/// How [`analyze`] reads a recording's beats at `bph`.
fn stream_config(cfg: &AnalysisConfig, bph: Option<u32>) -> crate::stream::StreamConfig {
    crate::stream::StreamConfig {
        analysis: AnalysisConfig { bph, ..cfg.clone() },
        ..Default::default()
    }
}

/// The take's beats and amplitude windows at `bph`, with the other
/// watches' parts `others` and any lead of noise before the watch left out,
/// and where the watch starts if there was one.
fn read_take(
    audio: &Audio,
    cfg: &AnalysisConfig,
    bph: Option<u32>,
    others: &[crate::other_rate::OtherRate],
) -> (crate::stream::BeatLog, Option<f64>) {
    // The beats and the amplitude windows come from the chunked stream,
    // the one beat pipeline every reading of a recording rests on (session,
    // long, series and regress read files through it).
    let stream = stream_config(cfg, bph);
    let from = |from: usize, stream: &crate::stream::StreamConfig| {
        let sound = &audio.samples[from.min(audio.samples.len())..];
        crate::stream::analyze_samples(sound, audio.sample_rate, stream)
    };
    let mut log = from(0, &stream);
    if !others.is_empty() {
        let heard = (cfg.usb_whine).heard(&audio.samples, f64::from(audio.sample_rate));
        let feed: crate::other_rate::Feed =
            &|spans, take| crate::other_rate::feed_held(&heard, spans, take);
        let others = others.to_vec();
        crate::other_rate::read_own(&mut log, &stream, others, feed, &|at, s| Ok(from(at, s)))
            .expect("sound held in memory reads without error");
    }
    // A lead of noise before the watch is left out (#844).
    let lead_s = lead_of(&log, audio.duration());
    if let Some(t) = lead_s {
        log.keep_from(t);
    }
    (log, lead_s)
}

/// Each jump in the beats as a break of no width.
fn jump_breaks(jumps: &[f64]) -> Vec<crate::breaks::Break> {
    jumps
        .iter()
        .map(|&audio_s| crate::breaks::Break {
            audio_s,
            gap_s: 0.0,
        })
        .collect()
}

/// The periods found in the timing residuals and in the amplitude, in 1 s
/// bins.
fn periods(
    beats: &[Beat],
    residuals: &[f64],
    clear: &[AmplitudeWindow],
    bph: u32,
    cfg: &AnalysisConfig,
) -> (Vec<Component>, Vec<Component>) {
    // Periodicity: timing residuals and amplitude, in 1 s bins.
    let wheels = periodicity::standard_wheels(bph, cfg.escape_teeth);
    let good: Vec<(f64, f64)> = beats
        .iter()
        .zip(residuals)
        .filter(|(b, r)| b.is_good() && r.is_finite())
        .map(|(b, &r)| (b.time, r))
        .collect();
    let search = |s: Series| -> Vec<Component> {
        if s.t.len() < 30 {
            return Vec::new();
        }
        let s = periodicity::detrend(&s);
        let span = s.t[s.t.len() - 1] - s.t[0];
        let periods = periodicity::log_periods(4.0, (span / 3.0).max(8.0), 800);
        let power = periodicity::lomb_scargle(&s, &periods);
        periodicity::peaks(&periods, &power, &wheels, 5, span)
    };
    let timing_series = periodicity::bin_median(
        &good.iter().map(|g| g.0).collect::<Vec<_>>(),
        &good.iter().map(|g| g.1).collect::<Vec<_>>(),
        1.0,
    );
    let amp_series = Series {
        t: clear
            .iter()
            .filter(|w| w.mean().is_some())
            .map(|w| (w.start_s + w.end_s) / 2.0)
            .collect(),
        y: clear.iter().filter_map(|w| w.mean()).collect(),
    };
    (search(timing_series), search(amp_series))
}

/// Withholds the readings where no watch is heard, and chooses the beat
/// error shown, with its caveat: why it is from the drop where it is
/// (`why`, [`crate::session::WindowFigures::drop_why`]); never the drop on a
/// co-axial, whose amplitude carries its caveat (#2313).
fn settle_beat_error(summary: &mut Summary, why: crate::measure::DropWhy) {
    if !summary.watch_heard {
        summary.withhold_readings();
    }
    let escapement = summary.escapement;
    summary.beat_error_source = crate::session::chosen_beat_error(
        summary.beat_error_unlock_ms,
        escapement.drop_beat_error(summary.overall.and_then(|f| f.beat_error_ms)),
    )
    .map(|(_, source)| source);
    if let Some(caveat) =
        escapement.beat_error_caveat(summary.beat_error_source, why, summary.watch_heard)
    {
        crate::measure::add(&mut summary.caveats, caveat);
    }
    if let Some(caveat) = escapement.amplitude_caveat(summary.amplitude_deg.is_some()) {
        crate::measure::add(&mut summary.caveats, caveat);
    }
}

/// The rate of the lock a beat log on Auto was read at
/// ([`crate::timing::lock_rate`]): over its first
/// [`beats::GUESS_SPAN_S`] of beats after any lead of noise ([`lead_of`]),
/// as [`analyze`] judges its read. A take's reading judges its lock on it.
pub fn lock_rate_of(log: &crate::stream::BeatLog) -> Option<f64> {
    let from = lead_of(log, log.duration_s).unwrap_or(f64::NEG_INFINITY);
    let i = log.beats.partition_point(|b| b.time < from);
    crate::timing::lock_rate(&log.beats[i..], log.bph, &lock_cuts(&log.jumps, &log.beats))
}

/// Where a lock's rate ([`crate::timing::lock_rate`]) over `beats` is
/// cut: the `jumps` (a saved log's jumps, live's breaks) and every pause
/// in the beats ([`crate::clean::Cuts::fit_cuts`]), so the lock is judged
/// on no fit the headline cuts (Norm on #2405). The one rule for a saved
/// read and live (#2802).
pub(crate) fn lock_cuts(jumps: &[f64], beats: &[Beat]) -> Vec<f64> {
    crate::clean::Cuts::new(None, &jump_breaks(jumps), &[]).fit_cuts(beats)
}

/// Whether the lock a beat log `log` was read at is judged off every
/// standard rate (Norm on #2223 and #2316): on Auto (`bph_set` none),
/// its rate over its first [`beats::GUESS_SPAN_S`] ([`lock_rate_of`]) out
/// of reach of every standard rate ([`crate::timing::OffStandard::of`]).
/// The one verdict for every reading of a take's beats: a saved take's,
/// and the app's whole take, stopped or opened, and its positions
/// (#2253, #2327). Such a reading is then read with its
/// `read_off_standard`.
pub fn lock_off_standard(bph_set: Option<u32>, log: &crate::stream::BeatLog) -> bool {
    bph_set.is_none() && crate::timing::OffStandard::of(None, log.bph, lock_rate_of(log)).is_some()
}

/// Where the watch starts in `log` after a lead of noise, judged as a
/// take's reading judges it ([`crate::session::lead_s`]), with the beats'
/// jumps as its breaks.
fn lead_of(log: &crate::stream::BeatLog, duration: f64) -> Option<f64> {
    let jumps = jump_breaks(&log.jumps);
    // Another watch's part is left out, not noise before this one.
    let others = crate::other_rate::spans(&log.other_rates);
    crate::session::lead_s(log, None, &jumps, &others, 0.0, duration)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{generate, SynthConfig};

    /// A whole take whose good beats span under 4 s is fitted on none of
    /// them by `analyze`, as by `session`; from 4 s on it is (#2833).
    #[test]
    fn analyze_gives_no_rate_on_a_short_fit() {
        let cfg = SynthConfig {
            duration_s: 30.0,
            ..Default::default()
        };
        let a = generate(&cfg, |_| 280.0, |_| 0.0);
        let sc = crate::stream::StreamConfig::default();
        let mut log = crate::stream::analyze_samples(&a.samples, a.sample_rate, &sc);
        let all = log.beats.clone();
        for (s, fitted) in [(3.5, false), (4.5, true)] {
            log.beats.clone_from(&all);
            for b in &mut log.beats {
                if !(12.0..12.0 + s).contains(&b.time) {
                    b.quality = 0.0;
                }
            }
            let fits = fit_take(
                &log.beats,
                &[],
                (&[], &[]),
                log.bph,
                0.0,
                30.0,
                &AnalysisConfig::default(),
            );
            assert_eq!(fits.overall.is_some(), fitted, "{s} s");
        }
    }

    /// `analyze`'s 10 s rates are read across no count gap, as `session`'s
    /// aren't: 3 ms lost with 1.2 s of beats is no 26 s/d. How the beats
    /// scatter, which says whether a watch is heard, is read from every
    /// window, so with a gap in each there is still a scatter (#3936,
    /// Vernon 406).
    #[test]
    fn analyzes_rates_are_read_across_no_count_gap() {
        let read = |lost: fn(i64) -> bool| {
            let beats: Vec<Beat> = (0..480)
                .filter(|&i| !lost(i))
                .map(|i| Beat {
                    index: i,
                    time: 0.125 * i as f64 + if i < 240 { 0.0 } else { 0.003 },
                    quality: 1.0,
                })
                .collect();
            let cfg = AnalysisConfig::default();
            let fits = fit_take(&beats, &[], (&[], &[]), 28_800, 0.0, 60.0, &cfg);
            (fits.rates(), fits.jitter_us)
        };
        let (rates, _) = read(|i| (240..250).contains(&i));
        assert!(rates.len() >= 6, "{rates:?}");
        assert!(rates.iter().all(|r| r.abs() < 0.01), "{rates:?}");
        let (rates, scatter) = read(|i| i % 40 < 10);
        assert!(rates.is_empty(), "{rates:?}");
        assert!(scatter.is_some(), "the scatter's windows are gone");
    }

    /// `analyze`'s periods are named at the resolution the timing's own
    /// span gives (#2394): on 10 min at 21,600 bph (escape wheel 5 s with
    /// 15 teeth), a 64 s line is the fourth wheel (resolution 6.8 s, 7%
    /// off) and a 5.08 s line is not the escape wheel (1.6% off, past 1%
    /// and the 0.04 s resolution).
    #[test]
    fn analyze_periods_are_named_at_the_takes_own_resolution() {
        let beats: Vec<Beat> = (0..3600)
            .map(|i| Beat {
                index: i,
                time: i as f64 / 6.0,
                quality: 1.0,
            })
            .collect();
        let tau = std::f64::consts::TAU;
        let residuals: Vec<f64> = beats
            .iter()
            .map(|b| 1e-3 * (tau * b.time / 64.0).sin() + 1e-3 * (tau * b.time / 5.08).sin())
            .collect();
        let (timing, _) = periods(&beats, &residuals, &[], 21600, &AnalysisConfig::default());
        let near = |p: f64| {
            timing
                .iter()
                .find(|c| (c.period_s / p - 1.0).abs() < 0.01)
                .unwrap_or_else(|| panic!("no line near {p} s: {timing:?}"))
        };
        assert_eq!(near(64.0).wheel.as_deref(), Some("fourth wheel"));
        assert_eq!(near(5.08).wheel, None, "{:?}", near(5.08));
    }

    /// One rule names the `clipped` caveat: strictly more than
    /// `NOTED_FRACTION`.
    #[test]
    fn clipping_noted_above_the_fraction_only() {
        assert!(!Clipping::noted_fraction(0.0));
        assert!(!Clipping::noted_fraction(Clipping::NOTED_FRACTION));
        assert!(Clipping::noted_fraction(Clipping::NOTED_FRACTION + 1e-9));
    }

    /// Clipping in figures (#1417): the clipped beats as a share of the
    /// beats found, none of none, and the peak in dB of full scale, a half
    /// scale peak at −6.02 dBFS and digital silence floored at −200.
    #[test]
    fn clipping_is_a_share_of_the_beats_and_a_peak_in_dbfs() {
        let c = Clipping::of(40, 3, 12, 0.5);
        assert_eq!((c.samples, c.beats), (40, 3));
        assert!((c.beat_fraction - 0.25).abs() < 1e-12, "{c:?}");
        assert!((c.peak_dbfs + 6.0206).abs() < 1e-4, "{c:?}");
        assert_eq!(Clipping::of(0, 0, 0, 1.0).beat_fraction, 0.0);
        assert!(Clipping::of(0, 0, 0, 1.0).peak_dbfs.abs() < 1e-12);
        assert!((Clipping::of(0, 0, 8, 0.0).peak_dbfs + 200.0).abs() < 1e-9);
        // Three beats at 1, 2 and 3 s, one clipped run at the second.
        let fs = 8000.0;
        let mut x = vec![0.1f32; 4 * 8000];
        for v in &mut x[16_000..16_004] {
            *v = 1.0;
        }
        let beats: Vec<Beat> = (1..=3)
            .map(|i| Beat {
                index: i,
                time: i as f64,
                quality: 1.0,
            })
            .collect();
        let m = Clipping::measure(&x, fs, &beats);
        assert_eq!(m.beats, 1, "{m:?}");
        assert!((m.beat_fraction - 1.0 / 3.0).abs() < 1e-12, "{m:?}");
        assert!(m.peak_dbfs.abs() < 1e-9, "{m:?}");
    }

    #[test]
    fn analyze_reads_the_same_amplitude_windows_as_session() {
        // 90 s at 28,800 bph with 6 ms of silence every 11.1 s: listening
        // stopped and started, so the beats jump there. A window across a
        // jump reads a beat error far off (−0.65 ms where the watch has
        // −0.40), and neither reading takes one.
        let a = generate(
            &SynthConfig {
                duration_s: 90.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        let fs = a.sample_rate as f64;
        let mut samples = Vec::new();
        for (k, c) in a.samples.chunks((fs * 11.1).round() as usize).enumerate() {
            if k > 0 {
                samples.extend(vec![0.0; (fs * 0.006) as usize]);
            }
            samples.extend_from_slice(c);
        }
        let audio = Audio {
            sample_rate: a.sample_rate,
            samples,
        };
        let cfg = AnalysisConfig {
            bph: Some(28800),
            ..Default::default()
        };
        let summary = analyze(&audio, &cfg).summary;
        let log = crate::stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &crate::stream::StreamConfig {
                analysis: cfg.clone(),
                ..Default::default()
            },
        );
        assert!(log.jumps.len() >= 7, "{:?}", log.jumps);
        let breaks: Vec<crate::breaks::Break> = log
            .jumps
            .iter()
            .map(|&audio_s| crate::breaks::Break {
                audio_s,
                gap_s: 0.0,
            })
            .collect();
        let m = crate::session::measure_with_breaks(&log, None, &breaks, 0.0, log.duration_s);
        assert_eq!(summary.amplitude_deg, m.amplitude_deg);
        assert_eq!(summary.beat_error_unlock_ms, m.beat_error_unlock_ms);
    }
    /// A take whose unlock reads −0.9 ms in three windows of five and the
    /// watch's +0.6 ms in the rest (#1439): `analyze`, as session does,
    /// gives the drop's beat error and says the unlock was inconsistent,
    /// not that it was not found (Trevor's mutant on #1458).
    #[test]
    fn analyze_says_an_inconsistent_unlock_falls_back_to_the_drop() {
        use crate::measure::{Caveat, DropWhy};
        use crate::session::BeatErrorSource;
        let take = |even_unlock_lead_s: f64| {
            let cfg = SynthConfig {
                duration_s: 90.0,
                beat_error_ms: 0.6,
                even_unlock_lead_s,
                ..Default::default()
            };
            generate(&cfg, |_| 270.0, |_| 0.0)
        };
        let (far, near) = (take(0.0015), take(0.0));
        let fs = far.sample_rate as f64;
        // Spliced between beats, 6 s of every 10 from the far take.
        let samples = (0..far.samples.len())
            .map(|i| match (i as f64 / fs - 0.1125).rem_euclid(10.0) < 6.0 {
                true => far.samples[i],
                false => near.samples[i],
            })
            .collect();
        let audio = Audio {
            sample_rate: far.sample_rate,
            samples,
        };
        let cfg = AnalysisConfig {
            bph: Some(28800),
            ..Default::default()
        };
        let s = analyze(&audio, &cfg).summary;
        assert_eq!(s.beat_error_unlock_ms, None, "{s:?}");
        assert_eq!(s.beat_error_source, Some(BeatErrorSource::Drop));
        assert!((s.overall.unwrap().beat_error_ms.unwrap() - 0.6).abs() < 0.05);
        assert!(s.caveats.contains(&Caveat::BeatErrorFromDrop {
            why: DropWhy::UnlockInconsistent
        }));
        assert!(!s.caveats.contains(&Caveat::FROM_DROP));
    }

    /// The timing's periods are searched on the good beats alone: moving
    /// the faint beats of a quiet stretch (−20 dB, 12 s) by 10 ms leaves
    /// them as they are, and the watch's 10 s swing in rate is found.
    #[test]
    fn the_timing_periods_are_searched_on_good_beats_alone() {
        let a = generate(
            &SynthConfig {
                duration_s: 60.0,
                ..Default::default()
            },
            |_| 270.0,
            |t| 30.0 * (std::f64::consts::TAU * t / 10.0).sin(),
        );
        let fs = a.sample_rate as f64;
        let periods = |shift: usize| {
            let mut b = a.clone();
            for (i, v) in b.samples.iter_mut().enumerate() {
                if (20.0..32.0).contains(&(i as f64 / fs)) {
                    *v = 0.1 * a.samples[i - shift];
                }
            }
            let r = analyze(&b, &AnalysisConfig::default());
            assert!(r.beats.iter().any(|b| !b.is_good()));
            r.summary
                .timing_periods
                .iter()
                .map(|c| c.period_s)
                .collect::<Vec<_>>()
        };
        let still = periods(0);
        assert!((still[0] - 10.0).abs() < 0.1, "{still:?}");
        assert_eq!(periods((0.01 * fs) as usize), still);
    }

    /// [`crate::measure::withholds`]' whole table (#2404): no watch
    /// withholds every kind; a watch with no rate in s/d withholds the
    /// rate alone; a watch with a rate withholds none.
    #[test]
    fn withholds_every_kind_with_no_watch_and_the_rate_with_no_rate() {
        use crate::steadiness::SeriesKind::{Amplitude, BeatError, Rate};
        for (heard, rate_given, want) in [
            (false, false, [true, true, true]),
            (false, true, [true, true, true]),
            (true, false, [true, false, false]),
            (true, true, [false, false, false]),
        ] {
            let got = [Rate, Amplitude, BeatError]
                .map(|k| crate::measure::withholds(k, heard, rate_given));
            assert_eq!(got, want, "heard {heard}, rate given {rate_given}");
        }
    }

    /// The audit's probe (#2404) as `analyze`'s windows read it: 17,570
    /// bph at +5 s/d on Auto is off every standard rate, so its windows
    /// give no rate, as its headline gives none, while their amplitude and
    /// beat error stay; set at 17,570 every kind reads. Noise alone
    /// (#2355) gives no window figure of any kind, set or not.
    #[test]
    fn the_windows_follow_the_headlines_verdict() {
        use crate::steadiness::SeriesKind::{Amplitude, BeatError, Rate};
        let off = generate(
            &SynthConfig {
                duration_s: 60.0,
                bph: 17570,
                rate_s_per_day: 5.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        let auto = analyze(&off, &AnalysisConfig::default());
        assert!(auto.summary.rate_s_per_day.is_none());
        assert!(crate::measure::off_standard(&auto.summary.caveats).is_some());
        assert!(!auto.summary.gives_rate());
        assert!(!auto.rate_windows.is_empty());
        assert!(auto.withholds(Rate));
        assert!(!auto.withholds(Amplitude) && !auto.withholds(BeatError));
        let set = analyze(
            &off,
            &AnalysisConfig {
                bph: Some(17570),
                ..Default::default()
            },
        );
        assert!(set.summary.gives_rate(), "{:?}", set.summary.caveats);
        assert!(set.summary.rate_s_per_day.is_some());
        assert!([Rate, Amplitude, BeatError]
            .iter()
            .all(|&k| !set.withholds(k)));

        let noise = generate(
            &SynthConfig {
                duration_s: 30.0,
                snr_db: -40.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        for bph in [None, Some(28800)] {
            let cfg = AnalysisConfig {
                bph,
                ..Default::default()
            };
            let a = analyze(&noise, &cfg);
            assert!(!a.summary.heard_as_watch(), "{bph:?}");
            assert!(!a.summary.gives_rate(), "{bph:?}");
            assert!(!a.rate_windows.is_empty(), "{bph:?}");
            assert!(
                [Rate, Amplitude, BeatError].iter().all(|&k| a.withholds(k)),
                "{bph:?}"
            );
        }
    }

    /// The headline beat error reads back the source chosen: from the
    /// drop, the whole-recording fit's, never the unlock's figure.
    #[test]
    fn the_headline_beat_error_reads_back_the_source_chosen() {
        use crate::session::BeatErrorSource;
        let a = generate(
            &SynthConfig {
                duration_s: 30.0,
                beat_error_ms: 0.6,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        let mut s = analyze(&a, &AnalysisConfig::default()).summary;
        let drop = s.overall.unwrap().beat_error_ms.unwrap();
        let unlock = s.beat_error_unlock_ms.unwrap();
        assert_eq!(
            s.headline_beat_error(),
            Some((unlock, BeatErrorSource::Unlock))
        );
        s.beat_error_source = Some(BeatErrorSource::Drop);
        s.beat_error_unlock_ms = Some(9.0);
        assert_eq!(s.headline_beat_error(), Some((drop, BeatErrorSource::Drop)));
        s.beat_error_source = None;
        assert_eq!(s.headline_beat_error(), None);
    }

    /// `analyze` judges its lock on a rate cut where its headline is cut
    /// (#2405): with 2.503 s of silence 4 s in, inside the lock's first
    /// [`beats::GUESS_SPAN_S`], the lock's rate is the watch's +10 s/d, not
    /// a fit across the pause's phase step.
    #[test]
    fn analyzes_lock_rate_is_cut_at_a_pause() {
        let mut audio = generate(
            &SynthConfig {
                duration_s: 30.0,
                rate_s_per_day: 10.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        let at = 4 * audio.sample_rate as usize;
        let zeros = (2.503 * audio.sample_rate as f64).round() as usize;
        audio
            .samples
            .splice(at..at, std::iter::repeat_n(0.0, zeros));
        let cfg = AnalysisConfig {
            bph: Some(28_800),
            ..Default::default()
        };
        let rate = analyze(&audio, &cfg).lock_rate.expect("a lock rate");
        assert!((rate - 10.0).abs() < 0.5, "lock rate {rate:+.2} s/d");
    }
}
