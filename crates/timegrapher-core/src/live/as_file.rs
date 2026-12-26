//! Until live builds a file's first-chunk template again (#1327), its
//! own beats are timed on the template it locked on with, so its figures
//! would part from a saved take's of the same sound (#1987). Until then,
//! everything heard is read again as a file reads it
//! ([`crate::stream::analyze_samples`]), back to back on one background
//! thread, and the figures come only from the newest read finished: a
//! reading states the end of the sound that read covered, and equals the
//! saved take of that length. Live's own beats still draw the strip.
//! A stop reads everything heard once more, so the stopped figures are
//! the saved take's (Norm's ruling on #1987).
//! Once the first chunk and its margin are heard, each read resumes from
//! the state the last read left after that chunk and reads only the sound
//! after it ([`crate::stream::analyze_samples_resumed`]): the same log to
//! the bit as a read from the start (#2261).

use super::*;
use crate::stream::Resume;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// A read as a file: its log, and the state to resume the next read from
/// ([`crate::stream::analyze_samples_resumed`]).
type Read = (BeatLog, Option<Arc<Resume>>);

/// How much sound, seconds, is read again as a file at most: twice a
/// file's first chunk. Past it the figures are live's own even if the
/// template was never built again (the watch first heard late, or never),
/// so a read never grows past what the lag allows.
pub const AS_FILE_MAX_S: f64 = 2.0 * crate::stream::CHUNK_S;

/// How far, seconds, the figures may fall behind the sound heard, while
/// it is pushed faster than real time by [`LiveAnalyzer::push`] (a test, a
/// headless read): the newest read's end against all heard. Past it the
/// figures, once asked for, are read of everything heard there and then,
/// so such a feed never waits on reads it doesn't use and the figures it
/// is given are never further behind. Heard as it comes, nothing waits,
/// so the strip never trails the watch; the figures then trail it by two
/// reads at most, about 1.2 s for the most heard before the template is
/// built again. The app's feed never waits (Norm's ruling on #1987).
pub const READ_LAG_CAP_S: f64 = 0.5;

/// The sound read again as a file, the read in flight, and the newest
/// finished, ready to give the figures.
#[derive(Default)]
pub(super) struct AsFile {
    /// Off on a copy that isn't the reading shown (the template's reread,
    /// a reading held from before a rate change), and once the figures
    /// are live's own for good.
    on: bool,
    /// Everything heard since the start.
    heard: Vec<f32>,
    /// The read in flight, and how many samples of `heard` it reads.
    job: Option<(JoinHandle<Read>, usize)>,
    /// The state the newest read left after the first chunk, the next
    /// read resumed from it (#2261): dropped on any setting changed, and
    /// used by a read only for the same first chunk read the same way.
    resume: Mutex<Option<Arc<Resume>>>,
    /// The newest finished read, set as live is.
    view: Option<Box<LiveAnalyzer>>,
    /// Fed by [`LiveAnalyzer::push`] (a test, a headless read): no read
    /// runs in the background, and the figures are read when they are
    /// asked for, of everything heard ([`Self::fresh`]).
    on_ask: bool,
    /// Everything heard when the figures were last asked for, read then,
    /// for a feed read [`Self::on_ask`]: kept while no more than
    /// [`READ_LAG_CAP_S`] more is heard and no setting changes.
    fresh: std::sync::OnceLock<Box<LiveAnalyzer>>,
    /// Held while a backlog is taken in before a stop
    /// ([`LiveAnalyzer::hold_reads_as_file`]): a push keeps what it heard
    /// but takes no finished read and starts none.
    held: bool,
    /// Reads of everything heard made on the caller's thread, for the
    /// tests that no read is made twice.
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

impl AsFile {
    /// The state the next read resumes from, if any.
    fn resume_from(&self) -> Option<Arc<Resume>> {
        self.resume.lock().ok().and_then(|r| r.clone())
    }

    /// `resume` kept for the next read.
    fn keep_resume(&self, resume: Option<Arc<Resume>>) {
        if let Ok(mut r) = self.resume.lock() {
            *r = resume;
        }
    }
}

/// A copy keeps the newest read and what was heard; a read in flight
/// stays with the original.
impl Clone for AsFile {
    fn clone(&self) -> Self {
        AsFile {
            on: self.on,
            heard: self.heard.clone(),
            job: None,
            resume: Mutex::new(self.resume_from()),
            view: self.view.clone(),
            on_ask: self.on_ask,
            fresh: self.fresh.clone(),
            held: self.held,
            #[cfg(test)]
            reads: Default::default(),
        }
    }
}

impl std::fmt::Debug for AsFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AsFile")
            .field("on", &self.on)
            .field("heard", &self.heard.len())
            .field("reading", &self.job.as_ref().map(|j| j.1))
            .field("view_s", &self.view.as_ref().map(|v| v.settled_to))
            .finish()
    }
}

impl LiveAnalyzer {
    /// This analyzer with its figures read as a file until the template
    /// is built again, as a screen showing a watch heard live needs them
    /// (#1987). Without it every figure is live's own, as a reading that
    /// must not hang on a background thread's timing (a test, a
    /// headless print) needs.
    pub fn with_figures_as_file(mut self) -> Self {
        self.as_file = AsFile {
            on: true,
            ..Default::default()
        };
        self
    }

    /// The figures' analyzer while reads as a file give them: the newest
    /// read. None until one lands, and once the figures are live's own.
    pub fn figures(&self) -> Option<&LiveAnalyzer> {
        self.as_file.on.then(|| self.newest_read()).flatten()
    }

    /// The newest read. For a feed read when asked ([`AsFile::on_ask`]),
    /// everything heard, read now when the newest read is more than
    /// [`READ_LAG_CAP_S`] behind it.
    fn newest_read(&self) -> Option<&LiveAnalyzer> {
        if !self.as_file.on_ask {
            return self.as_file.view.as_deref();
        }
        if let Some(f) = self.as_file.fresh.get() {
            return Some(f);
        }
        let behind = self.as_file.heard.len() as f64 - self.view_len() as f64;
        if behind <= READ_LAG_CAP_S * self.fs {
            return self.as_file.view.as_deref();
        }
        Some((self.as_file.fresh).get_or_init(|| Box::new(self.view_of(self.read_heard()))))
    }

    /// Everything heard, read as a file now, on this thread, resumed
    /// after the first chunk where the last read left it.
    fn read_heard(&self) -> BeatLog {
        #[cfg(test)]
        (self.as_file.reads).fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let (log, resume) = crate::stream::analyze_samples_resumed(
            &self.as_file.heard,
            self.fs as u32,
            &self.stream_config(),
            self.as_file.resume_from(),
        );
        self.as_file.keep_resume(resume);
        log
    }

    /// Whether the figures still come from reads as a file: until the
    /// template is built again from the first chunk, or that is given up,
    /// and within [`AS_FILE_MAX_S`].
    pub fn reads_as_file(&self) -> bool {
        self.as_file.on
    }

    /// Whether the figures come from reads as a file.
    pub(super) fn read_as_a_file(&self) -> bool {
        self.as_file.on
    }

    /// The end of the sound the newest read as a file covered, seconds,
    /// while the figures come from those reads.
    pub fn read_as_file_to(&self) -> Option<f64> {
        self.figures().map(|v| v.settled_to)
    }

    /// The reading over the `average_s` seconds before `end_s`, while the
    /// figures come from reads as a file: live's listening state (the
    /// watch heard or not, the beat being found, the sound's level and
    /// clipping) at `end_s`, with the newest read's figures to `read_end_s`
    /// or the end of the sound it covered if sooner, where live would show
    /// figures at all; finding the beat until a read has them.
    pub(super) fn reading_as_file(
        &self,
        end_s: f64,
        read_end_s: f64,
        average_s: f64,
    ) -> Option<LiveReading> {
        if !self.as_file.on {
            return None;
        }
        let own = self.own_reading(end_s, average_s, false);
        // Live shows no figures yet: none from the read either.
        if !own.watch_heard || own.finding_beat {
            return Some(own);
        }
        let read =
            (self.newest_read()).map(|v| v.reading_at(read_end_s.min(v.settled_to), average_s));
        let waits = own.listening.is_some();
        // Until a read has figures of this watch as live hears it (one has
        // landed, past its own first seconds, at live's beat rate), none:
        // the beat is still being found, never live's own figures nor no
        // beats (Norm on #2133). Whether a verdict waits for 10 s heard is
        // the read's too, so its end, beats, span and caveats are the saved
        // take's (#2333, #2149); live's own until a read lands.
        Some(match read {
            // The read's beats stop early in its window, or are one side's
            // alone: no watch over it, as live's own reading says (Norm 261
            // on #3375, #4355).
            Some(r) if r.bph == own.bph && no_figures_come(&r) => no_watch_over(own, r.caveats),
            Some(r) if r.bph == own.bph && (r.beats_used > 0 || r.listening.is_some()) => {
                with_read_figures(own, r)
            }
            _ if waits => own,
            _ => without_figures(own),
        })
    }

    /// The trend while the figures come from reads as a file: the newest
    /// read's.
    pub(super) fn trend_as_file(&self, average_s: f64) -> Option<Vec<TrendReading>> {
        if !self.as_file.on {
            return None;
        }
        Some(match self.newest_read() {
            Some(v) => v.trend(average_s),
            None => Vec::new(),
        })
    }

    /// Holds the reads as a file in the background, or lets them go on:
    /// for a backlog taken in at once just before a stop, which reads
    /// everything heard anyway ([`Self::read_as_file_now`]). Held, a push
    /// keeps what it heard but takes no finished read and starts none, so
    /// no read of sound about to be read whole is made, and the figures
    /// stay the newest read's whatever the computer's speed (#2813).
    pub fn hold_reads_as_file(&mut self, held: bool) {
        self.as_file.held = held;
    }

    /// No more reads as a file: the figures are this analyzer's own.
    pub(super) fn stop_reading_as_file(&mut self) {
        self.as_file = AsFile::default();
    }

    /// Whether a read as a file is in flight, and whether one has
    /// landed, for the tests.
    #[cfg(test)]
    pub(super) fn read_state(&self) -> (bool, bool) {
        (self.as_file.job.is_some(), self.as_file.view.is_some())
    }

    /// Whether the read in flight has finished, for the tests.
    #[cfg(test)]
    pub(super) fn read_finished(&self) -> bool {
        self.as_file.job.as_ref().is_none_or(|j| j.0.is_finished())
    }

    /// A setting changed: the newest read as a file given it too.
    pub(super) fn in_view(&mut self, f: impl FnOnce(&mut LiveAnalyzer)) {
        self.as_file.fresh = std::sync::OnceLock::new();
        self.as_file.keep_resume(None);
        if let Some(v) = &mut self.as_file.view {
            f(v);
        }
    }

    /// After a push of `samples`: keeps them, takes a finished read's
    /// figures and starts the next read on everything heard, in the
    /// background. A feed that `wait`s ([`LiveAnalyzer::push`]) starts
    /// none: its figures are read when they are asked for
    /// ([`Self::newest_read`]), so it never waits on a read it doesn't use,
    /// until a push that doesn't wait comes.
    /// True when the figures changed.
    pub(super) fn as_file_after_push(&mut self, samples: &[f32], wait: bool) -> bool {
        if !self.as_file.on {
            return false;
        }
        if self.template_settled() || self.duration_s() > AS_FILE_MAX_S {
            self.stop_reading_as_file();
            return true;
        }
        self.as_file.heard.extend_from_slice(samples);
        // The newest push's feed decides.
        self.as_file.on_ask = wait;
        if wait {
            let heard = self.as_file.heard.len() as f64;
            if (self.as_file.fresh.get())
                .is_some_and(|f| heard - f.total as f64 > READ_LAG_CAP_S * self.fs)
            {
                self.as_file.fresh = std::sync::OnceLock::new();
            }
            return false;
        }
        if self.as_file.held {
            return false;
        }
        let landed = self.as_file.job.as_ref().is_some_and(|j| j.0.is_finished());
        let changed = landed && self.take_read();
        if self.as_file.job.is_none() && self.as_file.heard.len() > self.view_len() {
            self.start_read();
        }
        changed
    }

    /// Samples the newest read covered.
    fn view_len(&self) -> usize {
        self.as_file.view.as_ref().map_or(0, |v| v.total as usize)
    }

    fn start_read(&mut self) {
        let sound = self.as_file.heard.clone();
        let n = sound.len();
        let fs = self.fs as u32;
        let cfg = self.stream_config();
        let from = self.as_file.resume_from();
        let job = std::thread::spawn(move || {
            crate::stream::analyze_samples_resumed(&sound, fs, &cfg, from)
        });
        self.as_file.job = Some((job, n));
    }

    /// How a saved take of this sound is read.
    fn stream_config(&self) -> crate::stream::StreamConfig {
        crate::stream::StreamConfig {
            analysis: self.cfg.analysis.clone(),
            ..Default::default()
        }
    }

    /// The read in flight, waited for, as the figures. True when it gave
    /// a read.
    fn take_read(&mut self) -> bool {
        let Some((job, _)) = self.as_file.job.take() else {
            return false;
        };
        match job.join() {
            Ok(read) => {
                self.set_read(read);
                true
            }
            Err(_) => false,
        }
    }

    /// A read from the background as the figures, and its state to resume
    /// the next from.
    fn set_read(&mut self, (log, resume): Read) {
        self.as_file.keep_resume(resume);
        self.set_view(log);
    }

    /// `log` as the figures' analyzer, set as live is: its clock, masks,
    /// known flags, profile span and the caller's breaks.
    fn set_view(&mut self, log: BeatLog) {
        self.newest = Default::default();
        self.as_file.view = Some(Box::new(self.view_of(log)));
    }

    /// `log` as the figures' analyzer, set as live is.
    fn view_of(&self, mut log: BeatLog) -> LiveAnalyzer {
        // On Auto, a watch heard: the read takes the nearest standard rate
        // as live's lock does ([`LiveAnalyzer::take_nearest_standard`]).
        if self.found_bph && self.cfg.analysis.bph.is_none() {
            log.take_nearest_standard();
        }
        let mut v = LiveAnalyzer::from_log(log, self.cfg.clone());
        // A setting changed while the read ran: the log has the one before.
        v.set_lift(self.cfg.analysis.amplitude.lift_deg);
        v.set_escapement(self.cfg.analysis.amplitude.escapement);
        v.rate_clock = self.rate_clock.clone();
        v.clock_known = self.clock_known;
        v.masked = self.masked.clone();
        v.by_hand = self.by_hand.clone();
        v.set_breaks(self.given_breaks().collect());
        v
    }

    /// Reads everything heard as a file now, waiting for it, so the
    /// figures are the saved take's of all of it: for a stop, before the
    /// stopped figures show. Nothing once the figures are live's own.
    pub fn read_as_file_now(&mut self) {
        self.newest = Default::default();
        if !self.as_file.on {
            return;
        }
        if self.view_len() == self.as_file.heard.len() {
            return;
        }
        // The figures last asked for were read of everything heard, with
        // every setting since (a change drops them): that read is the one
        // wanted, not read twice.
        if let Some(f) = self.as_file.fresh.take() {
            if f.total as usize == self.as_file.heard.len() {
                self.as_file.view = Some(f);
                return;
            }
        }
        // A read in flight of everything heard is the one wanted: waited
        // for, not read twice. One of less is left to finish on its own.
        if let Some((job, n)) = self.as_file.job.take() {
            if n == self.as_file.heard.len() {
                if let Ok(read) = job.join() {
                    self.set_read(read);
                    return;
                }
            }
        }
        let log = self.read_heard();
        self.set_view(log);
    }
}

impl LiveAnalyzer {
    /// The Tick Tock Profile cut from the beats of the read of everything
    /// heard, over the profile span to its end, as the stopped figures are
    /// read: for a stop, so the Profile and the cards beside it read one
    /// sound (#3197). Live's own template is built from its first few
    /// seconds and can sit its beats a little off a lumpy drop until it is
    /// built again; the read's beats are the saved take's. Nothing once
    /// the figures are live's own.
    pub(super) fn profiles_from_read(&mut self) {
        let Some(v) = self.figures() else {
            return;
        };
        let Some(bph) = v.bph() else {
            return;
        };
        let to = v.settled_to;
        let beat = 3600.0 / bph as f64;
        let from = to - self.profile_span();
        // Only the span's sound, to the end of the sound heard, with a
        // little before it for the first beat's window.
        let a = ((from - 0.05).max(0.0) * self.fs) as usize;
        let beats: Vec<_> = (v.beats().iter())
            .filter(|b| b.time >= from)
            .map(|x| Beat {
                time: x.time - a as f64 / self.fs,
                ..*x
            })
            .collect();
        let own = crate::timing::own_beat_period_s(v.beats(), bph);
        let guides = v.profile_guides_at(to);
        let win = v.profile_window_at(to, beat);
        let profiles = crate::profile::profiles_from_audio(
            &self.as_file.heard[a..],
            self.fs,
            &beats,
            2.0 * own,
            &self.cfg.analysis,
            (guides, win),
        );
        self.profiles = profiles;
    }
}

/// Live's listening state, `own`, with the read's figures, `read`: its
/// rate, beat error and amplitude with their ±, scatter, the beats and span
/// behind them, its time, whether it waits for 10 s heard (#2333), and its
/// caveats on those figures. The figures
/// that name a side are the read's too, its sides as it tells them, as an
/// opened take's are: never held back on live's sides (Norm on #2133).
/// Where the read is still finding the beat, as just after a dropout, it
/// gives no figures, and so is this reading, as live's own says (Norm 261,
/// #3434).
fn with_read_figures(own: LiveReading, read: LiveReading) -> LiveReading {
    let mut caveats: Vec<Caveat> = (read.caveats.into_iter())
        .filter(|c| !listening_caveat(c))
        .collect();
    for c in own.caveats.into_iter().filter(listening_caveat) {
        measure::add(&mut caveats, c);
    }
    let finding_beat = own.finding_beat || read.finding_beat;
    if finding_beat {
        heard::drop_no_watch_verdict(&mut caveats);
    }
    LiveReading {
        bph: own.bph,
        bph_set: own.bph_set,
        snr: own.snr,
        clipped_beats: own.clipped_beats,
        clipped_fraction: own.clipped_fraction,
        watch_heard: own.watch_heard && !read.finding_beat,
        finding_beat,
        caveats,
        ..read
    }
}

/// Live's listening state with no figures, while no read has figures of
/// the watch live hears: the beat is still being found, as when live
/// itself first hears a regular run, its beats heard still counted
/// (Norm on #2133), and never said to be no watch (Norm 262 on #3380).
pub(super) fn without_figures(own: LiveReading) -> LiveReading {
    let mut caveats: Vec<Caveat> = own.caveats.into_iter().filter(listening_caveat).collect();
    heard::drop_no_watch_verdict(&mut caveats);
    LiveReading {
        rate_s_per_day: None,
        beat_error_ms: None,
        beat_error_unlock_ms: None,
        beat_error_source: None,
        amplitude_deg: None,
        amplitude_error_deg: None,
        amplitude_no_pm: None,
        amplitude_even_deg: None,
        amplitude_odd_deg: None,
        jitter_us: None,
        timing_scatter_fraction: None,
        whole: false,
        rate_error_s_per_day: None,
        rate_no_pm: None,
        rate_noise_values: 0,
        rate_own_values: 0,
        amplitude_values: 0,
        amplitude_noise_values: 0,
        beat_error_unlock_error_ms: None,
        amplitude_over_s: None,
        unlock_over_s: None,
        amplitude_not_found: None,
        caveats,
        whole_take: false,
        watch_heard: false,
        finding_beat: true,
        ..own
    }
}

/// Whether `r`'s no-watch reason says waiting brings no figures: a watch
/// lost early in its window ([`measure::NoWatchReason::StopsEarly`]), or
/// one side heard alone ([`measure::NoWatchReason::EverySecondBeat`]).
fn no_figures_come(r: &LiveReading) -> bool {
    use measure::NoWatchReason::{EverySecondBeat, StopsEarly};
    matches!(
        measure::no_watch_reason_in(&r.caveats),
        Some(StopsEarly | EverySecondBeat)
    )
}

/// Live's listening state with no figures and no watch heard, where the
/// read hears none over its window: its no-watch caveat, from `caveats`,
/// beside live's own listening ones. Still withheld by the fit-span rule,
/// so a trend counts it as heard (Walter 135 on #2831).
fn no_watch_over(own: LiveReading, caveats: Vec<Caveat>) -> LiveReading {
    let mut r = LiveReading {
        finding_beat: false,
        fit_waiting: true,
        ..without_figures(own)
    };
    for c in caveats
        .into_iter()
        .filter(|c| matches!(c, Caveat::NoWatch { .. }))
    {
        measure::add(&mut r.caveats, c);
    }
    r
}

/// A caveat on what is heard, not on the figures: no watch, a set rate
/// the sound disagrees with, clipping.
fn listening_caveat(c: &Caveat) -> bool {
    matches!(
        c,
        Caveat::NoWatch { .. } | Caveat::SetRateDisagrees { .. } | Caveat::Clipped { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{generate, SynthConfig};
    use std::sync::Arc;

    /// Two parts of a take with a whine on them, joined as a saved take's
    /// parts are read: the second from another seed, so the sound jumps
    /// where they meet, as at a break.
    fn whined_parts() -> Vec<f32> {
        let part = |seed: u64| {
            let cfg = SynthConfig {
                duration_s: 30.0,
                bph: 28_800,
                seed,
                ..Default::default()
            };
            generate(&cfg, |_| 280.0, |_| 0.0).samples
        };
        let mut x = part(1);
        x.extend(part(2));
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f64 / 48_000.0;
            *v += (1..=8)
                .map(|k| 0.002 * (2.0 * std::f64::consts::PI * 1000.0 * k as f64 * t).sin())
                .sum::<f64>() as f32;
        }
        x
    }

    /// With the USB whine filter on (#3015), live reads what a saved take
    /// of the same two parts reads, whatever size of block the sound comes
    /// in (Norm on #3015, Q5 d): its own held sound is the take's sound
    /// filtered once from its first sample, and its figures, read as a
    /// file of the sound as it came, are the saved take's to the bit.
    #[test]
    fn live_through_the_whine_filter_reads_as_the_saved_take() {
        use crate::whine::{Canceller, UsbWhine};
        let x = whined_parts();
        let mut saved_cfg = crate::stream::StreamConfig::default();
        saved_cfg.analysis.usb_whine = UsbWhine::V2;
        let saved = format!(
            "{:?}",
            crate::stream::analyze_samples(&x, 48_000, &saved_cfg)
        );
        let off = format!(
            "{:?}",
            crate::stream::analyze_samples(&x, 48_000, &Default::default())
        );
        assert_ne!(saved, off, "the filter changes what is read");
        let filtered = Canceller::new(48_000.0).filtered(&x);
        for block in [128, 1024, 4800] {
            let mut cfg = LiveConfig::default();
            cfg.analysis.usb_whine = UsbWhine::V2;
            let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
            for c in x.chunks(block) {
                live.push(c);
            }
            let held = live.sound(59.0, 1.0).expect("the last second is held");
            let want = &filtered[59 * 48_000..60 * 48_000];
            assert!(
                held.iter()
                    .zip(want)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "blocks of {block}: live holds the take's sound filtered once"
            );
            assert_eq!(
                format!("{:?}", live.read_heard()),
                saved,
                "blocks of {block}"
            );
        }
    }

    /// With the filter off, a live reading set to find the whine anyway
    /// (Hugh 143 on #3028) names the lines' r for the headphones once a
    /// block shows them, and reads what the saved take read as it came
    /// does, to the bit; one not set to finds none.
    #[test]
    fn live_with_the_filter_off_finds_the_whine_for_the_headphones_only() {
        let x = whined_parts();
        let off = format!(
            "{:?}",
            crate::stream::analyze_samples(&x, 48_000, &Default::default())
        );
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default())
            .with_figures_as_file()
            .finding_whine();
        let mut plain = LiveAnalyzer::new(48_000, LiveConfig::default());
        let mut found_at = None;
        for (i, c) in x.chunks(4800).enumerate() {
            live.push(c);
            plain.push(c);
            if found_at.is_none() && live.whine_ratio().is_some() {
                found_at = Some((i + 1) * 4800);
            }
        }
        assert_eq!(found_at, Some(480_000), "found with the first block");
        let r = live.whine_ratio().expect("found");
        assert!((r - 1.0).abs() < 1e-6, "r {r}");
        assert_eq!(plain.whine_ratio(), None);
        // The filter names them itself: nothing is looked for twice.
        let mut on = LiveConfig::default();
        on.analysis.usb_whine = crate::whine::UsbWhine::V2;
        let on = LiveAnalyzer::new(48_000, on).finding_whine();
        assert!(on.whine_finder.is_none());
        assert_eq!(format!("{:?}", live.read_heard()), off);
    }

    /// The off take's whine search goes on with the reading that takes
    /// over (Norm 161 on #3028): after a rate set and set back (the held
    /// reading back in place) and after the template's rebuild takes over,
    /// the lines' r is still named, and named again by later blocks.
    #[test]
    fn the_whine_search_goes_on_with_the_reading_that_takes_over() {
        let cfg = SynthConfig {
            duration_s: 80.0,
            bph: 28_800,
            ..Default::default()
        };
        let mut x = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f64 / 48_000.0;
            *v += (1..=8)
                .map(|k| 0.002 * (2.0 * std::f64::consts::PI * 1000.0 * k as f64 * t).sin())
                .sum::<f64>() as f32;
        }
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).finding_whine();
        for (i, c) in x.chunks(4800).enumerate() {
            match i {
                300 => {
                    live.set_bph(Some(21_600));
                }
                350 => {
                    live.set_bph(None);
                }
                _ => {}
            }
            live.push(c);
            if i == 360 {
                assert!(live.whine_ratio().is_some(), "after the rate set back");
            }
        }
        assert!(live.template_switch_s().is_some(), "the rebuild took over");
        assert!(live.whine_ratio().is_some(), "after the rebuild");
        assert!(live.whine_finder.is_some());
    }

    /// The off take's whine search starts its block again at a pause
    /// (Vernon 228 on #3028): no block spans the break, so the first r
    /// after a Resume is named a whole block after it.
    #[test]
    fn the_whine_search_starts_its_block_again_at_a_pause() {
        let x = whined_parts();
        let fs = 48_000;
        let mut live = LiveAnalyzer::new(fs, LiveConfig::default()).finding_whine();
        live.push(&x[..5 * fs as usize]);
        live.skip(1.0);
        let after = &x[5 * fs as usize..];
        live.push(&after[..(9.9 * f64::from(fs)) as usize]);
        assert_eq!(live.whine_ratio(), None, "9.9 s after the pause");
        live.push(&after[(9.9 * f64::from(fs)) as usize..10 * fs as usize]);
        assert!(live.whine_ratio().is_some(), "10 s after the pause");
    }

    /// A take kept in two files with no break between them (the recorder
    /// starts a new file each hour of unbroken sound) is one recording to
    /// the USB whine filter (Vernon 225 and Norm 160 on #3024): the saved
    /// take's reading of its files, which goes on across the join, is
    /// live's reading of its sound to the bit.
    #[test]
    fn live_through_the_whine_filter_reads_a_take_in_two_files_as_saved() {
        use crate::whine::{Canceller, UsbWhine};
        let x = whined_parts();
        let dir = std::env::temp_dir().join(format!("otg-whine-two-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let paths: Vec<std::path::PathBuf> = x
            .chunks(30 * 48_000)
            .enumerate()
            .map(|(i, part)| {
                let path = dir.join(format!("take_part01-{:03}.wav", i + 1));
                let a = crate::audio::Audio {
                    samples: part.to_vec(),
                    sample_rate: 48_000,
                };
                crate::audio::write_wav(&path, &a).unwrap();
                path
            })
            .collect();
        let refs: Vec<&std::path::Path> = paths.iter().map(|p| p.as_path()).collect();
        let sound: Vec<f32> = paths
            .iter()
            .flat_map(|p| crate::audio::load(p).unwrap().samples)
            .collect();
        let mut saved_cfg = crate::stream::StreamConfig::default();
        saved_cfg.analysis.usb_whine = UsbWhine::V2;
        let saved = format!(
            "{:?}",
            crate::stream::analyze_files(&refs, &saved_cfg, |_| {}).unwrap()
        );
        let filtered = Canceller::new(48_000.0).filtered(&sound);
        let mut cfg = LiveConfig::default();
        cfg.analysis.usb_whine = UsbWhine::V2;
        let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
        for c in sound.chunks(4800) {
            live.push(c);
        }
        let held = live
            .sound(30.0, 1.0)
            .expect("the second after the join is held");
        assert!(
            held.iter()
                .zip(&filtered[30 * 48_000..31 * 48_000])
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "the filter goes on across the join"
        );
        assert_eq!(format!("{:?}", live.read_heard()), saved);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// [`whined_parts`] kept as one file in `dir` whose `session.json`
    /// lists a break at 30 s, where its two parts meet: the file, and
    /// the sound as read back from it.
    fn take_with_a_break(dir: &std::path::Path) -> (std::path::PathBuf, Vec<f32>) {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join("take_part01-001.wav");
        let a = crate::audio::Audio {
            samples: whined_parts(),
            sample_rate: 48_000,
        };
        crate::audio::write_wav(&path, &a).unwrap();
        let json = serde_json::json!({
            "sample_rate": 48_000,
            "segments": ["take_part01-001.wav"],
            "breaks": [{"audio_s": 30.0, "frame": 30 * 48_000, "gap_s": 0.0}],
        });
        std::fs::write(dir.join("session.json"), json.to_string()).unwrap();
        let sound = crate::audio::load(&path).unwrap().samples;
        (path, sound)
    }

    /// A saved take with a break listed in its `session.json` is read
    /// through the USB whine filter started again there, as live started
    /// again at a pause (Vernon 225 on #3024): live's held sound after the
    /// pause and the saved take's beats are those of the sound cut there,
    /// to the bit, and the stretch a lock or a shape is read on
    /// ([`crate::stream::heard_span`]) is the sound cut there.
    #[test]
    fn a_saved_take_with_a_listed_break_reads_as_live_with_a_pause() {
        use crate::whine::{Canceller, UsbWhine};
        let dir = std::env::temp_dir().join(format!("otg-whine-break-{}", std::process::id()));
        let (path, sound) = take_with_a_break(&dir);
        let half = 30 * 48_000;
        let mut c = Canceller::new(48_000.0);
        let mut cut = c.filtered(&sound[..half]);
        c.cut_here();
        cut.extend(c.filtered(&sound[half..]));
        let straight = Canceller::new(48_000.0).filtered(&sound);
        assert_ne!(cut[half..half + 48_000], straight[half..half + 48_000]);
        let span =
            crate::stream::heard_span(&[&path], (29 * 48_000, 32 * 48_000), UsbWhine::V2).unwrap();
        assert!(
            span.iter()
                .zip(&cut[29 * 48_000..32 * 48_000])
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "the stretch is cut at the break"
        );
        let mut saved_cfg = crate::stream::StreamConfig::default();
        saved_cfg.analysis.usb_whine = UsbWhine::V2;
        let mut saved = crate::stream::analyze_files(&[&path], &saved_cfg, |_| {}).unwrap();
        let mut cfg = LiveConfig::default();
        cfg.analysis.usb_whine = UsbWhine::V2;
        let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
        for b in sound[..half].chunks(4800) {
            live.push(b);
        }
        live.skip(0.0);
        for b in sound[half..].chunks(4800) {
            live.push(b);
        }
        let held = live.sound(30.0, 1.0).expect("the second after the break");
        assert!(held
            .iter()
            .zip(&cut[half..half + 48_000])
            .all(|(a, b)| a.to_bits() == b.to_bits()));
        // The saved take's sides are also checked at the break it lists (#3391), which
        // the sound alone doesn't tell of.
        assert_eq!(std::mem::take(&mut saved.sided), [30.0]);
        let saved = format!("{saved:?}");
        // The saved take's beats are those of the sound cut there (it is
        // not clipped, so the sound as it came adds nothing), not of the
        // sound filtered straight through.
        let read = |x: &[f32]| {
            format!(
                "{:?}",
                crate::stream::analyze_samples(x, 48_000, &Default::default())
            )
        };
        assert_eq!(saved, read(&cut));
        assert_ne!(saved, read(&straight));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// With the filter on, a pause in listening is a break (Norm on
    /// #3015, Q5 d): live starts the filter again at the sample a saved
    /// take's reading of the two parts starts it, keeping r, so its held
    /// sound after the pause is the two parts filtered with a cut between
    /// them, to the bit, whatever the pause and the block size.
    #[test]
    fn live_through_the_whine_filter_starts_again_after_a_pause_as_a_saved_take() {
        use crate::whine::{Canceller, UsbWhine};
        let x = whined_parts();
        let half = 30 * 48_000;
        let mut c = Canceller::new(48_000.0);
        let mut want = c.filtered(&x[..half]);
        assert!(c.running(), "the lines are found in the first part");
        c.cut_here();
        want.extend(c.filtered(&x[half..]));
        assert!(
            want[half..half + 48_000]
                .iter()
                .zip(&x[half..])
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "the second part's first second is warmed on, as it came"
        );
        for (pause, block) in [(0.0, 1024), (2.0, 128), (2.0, 4800)] {
            let mut cfg = LiveConfig::default();
            cfg.analysis.usb_whine = UsbWhine::V2;
            let mut live = LiveAnalyzer::new(48_000, cfg);
            for b in x[..half].chunks(block) {
                live.push(b);
            }
            live.skip(pause);
            for b in x[half..].chunks(block) {
                live.push(b);
            }
            let held = live
                .sound(59.0 + pause, 1.0)
                .expect("the last second is held");
            assert!(
                held.iter()
                    .zip(&want[59 * 48_000..60 * 48_000])
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "pause {pause} s, blocks of {block}"
            );
        }
    }

    /// With the filter on, live goes on filtering after its template is
    /// built again and its reading taken over, and after a beat rate
    /// change it goes back on; and it judges its beats' clipping on the
    /// sound as it came, as a saved take does (Vernon 225 on #3024): over
    /// 120 s of a watch clipped at 1.3 times its peak under a whine, the
    /// same beats clip with the filter on as off.
    #[test]
    fn live_through_the_whine_filter_judges_clipping_on_the_sound_as_it_came() {
        use crate::whine::{Canceller, UsbWhine};
        let cfg = crate::synth::SynthConfig {
            duration_s: 120.0,
            bph: 28_800,
            ..Default::default()
        };
        let mut x = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f64 / 48_000.0;
            let whine: f64 = (1..=8)
                .map(|k| 0.01 * (2.0 * std::f64::consts::PI * 1000.0 * k as f64 * t).sin())
                .sum();
            *v = (*v / peak * 1.3 + whine as f32).clamp(-1.0, 1.0);
        }
        let read = |usb_whine| {
            let mut c = LiveConfig::default();
            c.analysis.usb_whine = usb_whine;
            let mut live = LiveAnalyzer::new(48_000, c);
            for c in x.chunks(4_800) {
                live.push(c);
            }
            live
        };
        let (off, on) = (read(UsbWhine::Off), read(UsbWhine::V2));
        assert!(on.template_settled(), "the template was built again");
        let filtered = Canceller::new(48_000.0).filtered(&x);
        let held = on.sound(119.0, 1.0).expect("the last second is held");
        assert!(
            held.iter()
                .zip(&filtered[119 * 48_000..])
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "live still filters after the reading read again took over"
        );
        let (a, b) = (off.clipped_beats(), on.clipped_beats());
        assert!(a.len() > 400, "{} beats clip", a.len());
        assert_eq!(b.len(), a.len());
        for (a, b) in a.iter().zip(b) {
            assert!((a - b).abs() < 1e-4, "{a} against {b}");
        }
    }

    /// A beat rate changed and set back brings the reading from before the
    /// change back (#1949): it goes on filtering the sound as the one it
    /// stands in for did.
    #[test]
    fn the_reading_back_from_a_rate_change_goes_on_filtering() {
        use crate::whine::{Canceller, UsbWhine};
        let x = whined_parts();
        let mut cfg = LiveConfig::default();
        cfg.analysis.usb_whine = UsbWhine::V2;
        let mut live = LiveAnalyzer::new(48_000, cfg);
        let s = |t: usize| t * 48_000;
        for c in x[..s(40)].chunks(4_800) {
            live.push(c);
        }
        assert!(!live.set_bph(Some(21_600)));
        assert!(live.holds_reading());
        for c in x[s(40)..s(50)].chunks(4_800) {
            live.push(c);
        }
        assert!(live.set_bph(None), "the reading from before comes back");
        assert!(!live.holds_reading());
        for c in x[s(50)..].chunks(4_800) {
            live.push(c);
        }
        let filtered = Canceller::new(48_000.0).filtered(&x);
        let held = live.sound(59.0, 1.0).expect("the last second is held");
        assert!(
            held.iter()
                .zip(&filtered[s(59)..])
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "the reading back filters the sound"
        );
    }

    fn watch(bph: u32) -> Vec<f32> {
        let cfg = SynthConfig {
            duration_s: 20.0,
            bph,
            ..Default::default()
        };
        generate(&cfg, |_| 280.0, |_| 0.0).samples
    }

    /// The read's beat error and Tick and Tock amplitudes stay on show
    /// where live has lost its sides, as after a jump it hasn't yet
    /// checked by sound: they are the read's, the saved take's, as an
    /// opened take shows them (Norm on Walter 17's hold of #2133).
    #[test]
    fn the_reads_sides_stand_where_live_lost_its_own() {
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        for c in watch(28_800).chunks(960) {
            live.push(c);
        }
        live.read_as_file_now();
        let before = live.reading(10.0);
        assert!(before.beat_error_ms.is_some(), "{before:?}");
        let end = live.settled_to;
        live.jump_at(end - 1.0, true);
        assert!(!live.sides_known_at(end), "live lost its sides");
        let r = live.reading(10.0);
        assert!(r.rate_s_per_day.is_some(), "{r:?}");
        for (name, v) in [
            ("beat error", r.beat_error_ms),
            ("from the unlock", r.beat_error_unlock_ms),
            ("Tick amplitude", r.amplitude_even_deg),
            ("Tock amplitude", r.amplitude_odd_deg),
        ] {
            assert!(v.is_some(), "{name}: {r:?}");
        }
    }

    /// `sound` fed by `push` (read when asked) and by
    /// `push_without_waiting` then read whole once more as a stop does
    /// (the background's read, [`LiveAnalyzer::read_as_file_now`]).
    fn fed_both(sound: &[f32]) -> (LiveAnalyzer, LiveAnalyzer) {
        let mut asked = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        let mut whole = asked.clone();
        for c in sound.chunks(960) {
            asked.push(c);
            whole.push_without_waiting(c);
        }
        whole.read_as_file_now();
        (asked, whole)
    }

    /// A push fed figures asked for past the cap reads everything heard
    /// there and then, with the background's own read: the figures are a
    /// full read of all heard, to the bit (Norm on #2133).
    #[test]
    fn an_ask_past_the_cap_reads_everything_heard() {
        let sound = watch(28_800);
        let (asked, whole) = fed_both(&sound);
        let got = asked.reading(10.0);
        assert!(got.rate_s_per_day.is_some(), "{got:?}");
        assert_eq!(format!("{got:?}"), format!("{:?}", whole.reading(10.0)));
        assert_eq!(asked.read_as_file_to(), Some(asked.duration_s()));
        // As a full read of all heard, set as live is.
        let log = crate::stream::analyze_samples(&sound, 48_000, &asked.stream_config());
        let full = asked.view_of(log);
        let r = full.reading_at(full.settled_to, 10.0);
        assert_eq!(
            got.rate_s_per_day.map(f64::to_bits),
            r.rate_s_per_day.map(f64::to_bits)
        );
        assert_eq!(
            got.amplitude_deg.map(f64::to_bits),
            r.amplitude_deg.map(f64::to_bits)
        );
    }

    /// A stop after the figures were asked for of everything heard keeps
    /// that read, the one a stop would make: not read twice, and the
    /// figures the same to the bit.
    #[test]
    fn a_stop_after_an_ask_of_all_heard_reads_it_once() {
        let (mut asked, whole) = fed_both(&watch(28_800));
        let got = asked.reading(10.0);
        assert!(got.rate_s_per_day.is_some(), "{got:?}");
        assert_eq!(asked.read_as_file_to(), Some(asked.duration_s()));
        let reads = |l: &LiveAnalyzer| l.as_file.reads.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(reads(&asked), 1);
        asked.read_as_file_now();
        assert_eq!(reads(&asked), 1, "the stop read nothing again");
        // As the stop of a feed read in the background, which reads it all.
        assert_eq!(format!("{:?}", asked.reading(10.0)), format!("{got:?}"));
        assert_eq!(reads(&asked), 1, "the ask after the stop read nothing");
        assert_eq!(format!("{got:?}"), format!("{:?}", whole.reading(10.0)));
    }

    /// A stop after an ask that left out sound heard since (less than the
    /// cap) reads everything heard: the figures reach the end of the
    /// sound, as a background-fed take's after its stop, to the bit.
    #[test]
    fn a_stop_after_an_ask_short_of_all_heard_reads_it_all() {
        let sound = watch(28_800);
        let (mut asked, mut whole) = fed_both(&sound);
        let _ = asked.reading(10.0);
        let more = &watch(28_800)[..4_800];
        asked.push(more);
        whole.push_without_waiting(more);
        assert!(asked.read_as_file_to() < Some(asked.duration_s()), "kept");
        asked.read_as_file_now();
        whole.read_as_file_now();
        assert_eq!(asked.read_as_file_to(), Some(asked.duration_s()));
        let got = asked.reading(10.0);
        assert!(got.rate_s_per_day.is_some(), "{got:?}");
        assert_eq!(format!("{got:?}"), format!("{:?}", whole.reading(10.0)));
    }

    /// Asks past the first chunk resume the reads from where the last
    /// read left it (#2261), and the figures are still a full read's of
    /// everything heard, to the bit; a setting changed drops the resume.
    #[test]
    fn asks_past_the_first_chunk_resume_the_read() {
        let cfg = SynthConfig {
            duration_s: 60.0,
            bph: 28_800,
            ..Default::default()
        };
        let sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let mut asked = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        let (mut fed, mut firsts) = (0, Vec::new());
        for at_s in [49.0, 55.0, 60.0] {
            let to = (at_s as usize * 48_000).min(sound.len());
            for c in sound[fed..to].chunks(960) {
                asked.push(c);
            }
            fed = to;
            if at_s == 55.0 {
                asked.set_lift(50.0);
                assert!(asked.as_file.resume_from().is_none(), "dropped");
            }
            let got = asked.reading(10.0);
            assert!(
                asked.reads_as_file() && got.rate_s_per_day.is_some(),
                "{got:?}"
            );
            let log = crate::stream::analyze_samples(&sound[..to], 48_000, &asked.stream_config());
            let full = asked.view_of(log);
            assert_eq!(asked.read_as_file_to(), Some(full.settled_to));
            let r = full.reading_at(full.settled_to, 10.0);
            for (name, a, b) in [
                ("rate", got.rate_s_per_day, r.rate_s_per_day),
                ("amplitude", got.amplitude_deg, r.amplitude_deg),
                ("beat error", got.beat_error_ms, r.beat_error_ms),
            ] {
                assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits), "{at_s} s: {name}");
            }
            firsts.push(asked.as_file.resume_from().expect("kept past 48 s"));
        }
        assert!(
            !Arc::ptr_eq(&firsts[0], &firsts[1]),
            "read again on the new lift"
        );
        assert!(Arc::ptr_eq(&firsts[1], &firsts[2]), "resumed");
    }

    /// A take fed in the background past the first chunk: each read in
    /// the background keeps its resume, the next resumes from it, and the
    /// figures are a full read's of everything heard, to the bit (Vernon
    /// on #2265).
    #[test]
    fn background_reads_past_the_first_chunk_resume() {
        let cfg = SynthConfig {
            duration_s: 56.0,
            bph: 28_800,
            ..Default::default()
        };
        let sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        // A read in the background of everything heard to `to`, waited for.
        let read_to = |live: &mut LiveAnalyzer, fed: &mut usize, to: usize| {
            for c in sound[*fed..to].chunks(960) {
                live.push_without_waiting(c);
            }
            *fed = to;
            if let Some((job, _)) = live.as_file.job.take() {
                let _ = job.join();
            }
            live.start_read();
            assert!(live.take_read(), "the background read landed");
        };
        let mut fed = 0;
        read_to(&mut live, &mut fed, 50 * 48_000);
        let first = live.as_file.resume_from().expect("kept past 48 s");
        read_to(&mut live, &mut fed, sound.len());
        let next = live.as_file.resume_from().expect("kept");
        assert!(Arc::ptr_eq(&first, &next), "resumed");
        assert!(live.reads_as_file());
        let got = live.reading(10.0);
        assert!(got.rate_s_per_day.is_some(), "{got:?}");
        let log = crate::stream::analyze_samples(&sound, 48_000, &live.stream_config());
        let full = live.view_of(log);
        assert_eq!(live.read_as_file_to(), Some(full.settled_to));
        let r = full.reading_at(full.settled_to, 10.0);
        for (name, a, b) in [
            ("rate", got.rate_s_per_day, r.rate_s_per_day),
            ("amplitude", got.amplitude_deg, r.amplitude_deg),
            ("beat error", got.beat_error_ms, r.beat_error_ms),
        ] {
            assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits), "{name}");
        }
    }

    /// What is known said again, as the app says it every frame, drops no
    /// read: a stop reads on from where the last one left the first chunk.
    #[test]
    fn what_is_known_said_again_keeps_the_read() {
        let mut asked = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        asked.push(&watch(28_800));
        asked.set_known(true, true);
        let _ = asked.reading(10.0);
        asked.set_known(true, true);
        assert!(asked.as_file.fresh.get().is_some(), "kept");
        asked.set_known(true, false);
        assert!(asked.as_file.fresh.get().is_none(), "dropped");
    }

    /// A feed that doesn't wait reads in the background, though the one
    /// before it waited, and says so when a read lands with no pass due.
    #[test]
    fn a_read_landing_between_passes_is_said() {
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        live.push(&watch(28_800));
        live.push_without_waiting(&[0.0]);
        assert!(live.figures().is_none(), "none has landed");
        while !live.as_file.job.as_ref().expect("a read").0.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(live.push_without_waiting(&[0.0]), "the read landed");
        assert!(live.figures().is_some());
    }

    /// Past [`AS_FILE_MAX_S`] the figures are live's own, though the
    /// template was never built again.
    #[test]
    fn reads_as_a_file_end_past_the_most_read() {
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        live.push(&vec![0.0; (AS_FILE_MAX_S * 48_000.0) as usize]);
        assert!(live.reads_as_file());
        live.push(&[0.0]);
        assert!(!live.reads_as_file() && live.figures().is_none());
    }

    /// A trend from a time on holds none before it while the figures are a
    /// read as a file's, and all from it.
    #[test]
    fn a_trend_read_as_a_file_starts_where_asked() {
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        live.push(&watch(28_800));
        let (all, late) = (live.trend(10.0), live.trend_from(15.0, 10.0));
        assert_eq!((all[0].t, late[0].t), (0.5, 15.0));
        assert_eq!(late[..], all[all.len() - late.len()..]);
    }

    /// At a stop the Tick Tock Profile is cut from the read's beats of the
    /// profile span alone, as from the whole sound, at a low amplitude too,
    /// whose longer template is cut (#1924).
    #[test]
    fn a_stops_profile_is_the_reads_over_its_span() {
        for amplitude in [280.0, 150.0] {
            let cfg = SynthConfig {
                duration_s: 20.0,
                ..Default::default()
            };
            let sound = generate(&cfg, |_| amplitude, |_| 0.0).samples;
            let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
            live.push(&sound);
            // The span's start falls all round the beat, 125 ms.
            for span in [5.0, 5.03, 5.06, 5.09] {
                live.set_profile_span(span);
                live.settle();
                let v = live.figures().expect("read");
                let beats: Vec<Beat> = (v.beats().iter())
                    .filter(|b| b.time >= 20.0 - span)
                    .copied()
                    .collect();
                let how = (v.profile_guides_at(20.0), v.profile_window_at(20.0, 0.125));
                let period = 2.0 * crate::timing::own_beat_period_s(v.beats(), 28_800);
                let a = &live.cfg.analysis;
                let whole =
                    crate::profile::profiles_from_audio(&sound, 48_000.0, &beats, period, a, how);
                for (got, want) in live.tick_profiles().iter().zip(&whole) {
                    let (got, want) = (got.as_ref().unwrap(), want.as_ref().unwrap());
                    let at = format!("{amplitude}°, {span} s");
                    assert_eq!(got.beats, want.beats, "{at}");
                    assert_eq!(got.t0_ms, want.t0_ms, "{at}: the template");
                    let (a, b) = (got.amplitude_deg.unwrap(), want.amplitude_deg.unwrap());
                    assert!((a - b).abs() < 0.1, "{at}: {a} for {b}");
                }
            }
        }
    }

    /// A setting changed while the newest read is within the cap of all
    /// heard drops it: the next ask reads everything heard again, with the
    /// change, to the bit (Norm on #2133).
    #[test]
    fn a_setting_changed_inside_the_cap_reads_again() {
        let mut sound = watch(28_800);
        let mut asked = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        for c in sound.chunks(960) {
            asked.push(c);
        }
        let before = asked.reading(10.0);
        // Within the cap: the read kept, and still the figures.
        let more = watch(28_800)[..4_800].to_vec();
        asked.push(&more);
        sound.extend_from_slice(&more);
        assert_eq!(asked.read_as_file_to(), Some(before.time_s));
        asked.set_lift(44.0);
        let after = asked.reading(10.0);
        assert_ne!(after.amplitude_deg, before.amplitude_deg, "the lift took");
        let log = crate::stream::analyze_samples(&sound, 48_000, &asked.stream_config());
        let full = asked.view_of(log);
        assert_eq!(asked.read_as_file_to(), Some(full.settled_to));
        let r = full.reading_at(full.settled_to, 10.0);
        assert_eq!(
            after.amplitude_deg.map(f64::to_bits),
            r.amplitude_deg.map(f64::to_bits)
        );
        assert_eq!(
            after.rate_s_per_day.map(f64::to_bits),
            r.rate_s_per_day.map(f64::to_bits)
        );
    }

    /// A lift or an escapement set while a read runs in the background is
    /// the read's too once it lands, as one set just after it landed
    /// (#4006).
    #[test]
    fn a_setting_changed_while_a_read_runs_is_the_reads_too() {
        let sound = watch(28_800);
        let coaxial = crate::escapement::Escapement::CoAxial;
        let sets: [fn(&mut LiveAnalyzer); 2] = [
            |l| l.set_lift(44.0),
            |l| l.set_escapement(crate::escapement::Escapement::CoAxial),
        ];
        for set in sets {
            let read = |while_it_runs: bool| {
                let mut l = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
                l.push_without_waiting(&sound);
                assert_eq!(l.read_state(), (true, false));
                if while_it_runs {
                    set(&mut l);
                }
                while !l.read_finished() {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                assert!(l.take_read());
                if !while_it_runs {
                    set(&mut l);
                }
                l
            };
            let (during, after) = (read(true), read(false));
            let amplitude = |l: &LiveAnalyzer| l.reading(10.0).amplitude_deg.map(f64::to_bits);
            assert!(amplitude(&during).is_some());
            assert_eq!(amplitude(&during), amplitude(&after));
            let of = |l: &LiveAnalyzer| {
                let a = &l.figures().expect("landed").cfg.analysis.amplitude;
                (a.lift_deg, a.escapement == coaxial)
            };
            assert_eq!(of(&during), of(&after));
        }
    }

    /// A read heard at another beat rate than live's gives no figures, nor
    /// live's own: the beat is still being found (#1987, Norm on #2133).
    #[test]
    fn a_read_at_another_beat_rate_is_still_finding_the_beat() {
        let sound = watch(28_800);
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        for c in sound.chunks(960) {
            live.push(c);
        }
        live.read_as_file_now();
        assert!(
            live.reading(10.0).rate_s_per_day.is_some(),
            "read at live's rate"
        );
        let other = crate::stream::analyze_samples(&watch(21_600), 48_000, &live.stream_config());
        assert_ne!(other.bph, 28_800);
        live.set_view(other);
        let r = live.reading(10.0);
        assert!(r.finding_beat && !r.watch_heard, "{r:?}");
        assert_eq!((r.rate_s_per_day, r.amplitude_deg), (None, None));
        assert!(r.beats_used > 0, "its beats are heard");
    }

    /// A read still finding the beat takes live's verdict of no watch off
    /// the reading, but for a run too short, or places skipped beside the
    /// rate it is heard at; a read with figures leaves it (Norm 262 on
    /// #3380).
    #[test]
    fn a_read_finding_the_beat_drops_lives_no_watch_verdict() {
        use measure::NoWatchReason::{Scatter, SkipsPlaces, TooShort};
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default());
        live.push(&watch(28_800));
        let heard = live.reading(10.0);
        assert!(heard.watch_heard && !heard.finding_beat, "{heard:?}");
        let said = |reason, finding_beat, other: Option<u32>| {
            let mut own = heard.clone();
            (own.caveats).extend(other.map(|heard| Caveat::SetRateDisagrees { heard }));
            measure::add(&mut own.caveats, Caveat::NoWatch { reason });
            let mut read = heard.clone();
            read.finding_beat = finding_beat;
            let r = with_read_figures(own, read);
            assert_eq!(r.finding_beat, finding_beat);
            measure::no_watch_reason_in(&r.caveats)
        };
        assert_eq!(said(Scatter, true, None), None);
        assert_eq!(said(SkipsPlaces, true, None), None);
        assert_eq!(said(TooShort, true, None), Some(TooShort));
        assert_eq!(said(Scatter, false, None), Some(Scatter));
        let other = Some(21_600);
        assert_eq!(said(Scatter, true, other), None);
        assert_eq!(said(SkipsPlaces, true, other), Some(SkipsPlaces));
    }

    /// A read that hears one side alone where live hears a watch says that,
    /// as live's own reading would: no beat still being found (#4462).
    #[test]
    fn a_read_of_one_side_alone_says_so() {
        use super::super::one_side_tests::tock_silent;
        let sound = |back_s| tock_silent(28_800, (25.0, 7), (0.0, back_s, 20.0));
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = Some(28_800);
        let mut live = LiveAnalyzer::new(48_000, cfg).with_figures_as_file();
        live.push(&sound(0.0));
        let config = live.stream_config();
        live.set_view(crate::stream::analyze_samples(
            &sound(20.0),
            48_000,
            &config,
        ));
        live.as_file.on_ask = false;
        let r = live.reading(10.0);
        let reason = measure::no_watch_reason_in(&r.caveats);
        let one_side = measure::NoWatchReason::EverySecondBeat;
        assert_eq!(reason, Some(one_side), "{r:?}");
        assert!(!r.watch_heard && !r.finding_beat && !r.no_beat(), "{r:?}");
    }

    /// A synthetic watch at `bph`, 20 s, that stops: 6 s of digital
    /// silence after it.
    fn stopping(bph: u32) -> Vec<f32> {
        let mut s = watch(bph);
        s.resize(26 * 48_000, 0.0);
        s
    }

    /// Vernon 406's mutants M5 to M7 on #3397 (Norm 261 on #3375): read as
    /// a file, once the read has landed, a watch that stopped 6 s before
    /// the reading's end is no watch over its 10 s window, with the reason
    /// `StopsEarly`: not heard, not being found, still withheld by the
    /// fit-span rule. A read at another beat rate than live's is not that
    /// verdict: the beat is still being found.
    #[test]
    fn a_read_whose_watch_stopped_early_is_no_watch_over_the_window() {
        let mut live = LiveAnalyzer::new(48_000, LiveConfig::default()).with_figures_as_file();
        for c in stopping(28_800).chunks(960) {
            live.push(c);
        }
        live.read_as_file_now();
        let r = live.reading(10.0);
        assert_eq!(
            (r.watch_heard, r.finding_beat, r.fit_waiting),
            (false, false, true),
            "{r:?}"
        );
        assert_eq!(
            measure::no_watch_reason_in(&r.caveats),
            Some(measure::NoWatchReason::StopsEarly),
            "{r:?}"
        );
        assert_eq!((r.rate_s_per_day, r.amplitude_deg), (None, None));
        let other =
            crate::stream::analyze_samples(&stopping(21_600), 48_000, &live.stream_config());
        assert_ne!(other.bph, 28_800);
        live.set_view(other);
        let r = live.reading(10.0);
        assert!(r.finding_beat && !r.watch_heard, "{r:?}");
        assert_ne!(
            measure::no_watch_reason_in(&r.caveats),
            Some(measure::NoWatchReason::StopsEarly),
            "{r:?}"
        );
    }
}
