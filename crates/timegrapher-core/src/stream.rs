//! Chunked analysis of recordings too long to hold in memory.
//!
//! The recording is decoded block by block and analysed in chunks with a
//! little overlap on each side. The beat template is built once, from the
//! first chunk, and used for every later chunk, so the beat's reference
//! point stays put across chunk boundaries; otherwise the boundaries would
//! show up as a fake periodic component at the chunk length. A chunk it
//! loses beats in is read with one of its own, held to the same reference
//! point ([`own_chunk`]). Beat numbers run on across chunks, so tick and
//! toc keep their sides for the whole run.

use crate::amplitude::{self, AmplitudeWindow};
use crate::analysis::AnalysisConfig;
use crate::audio::{self, AudioError};
use crate::beats::{self, Beat};
use crate::dsp::envelope;
use crate::escapement::Escapement;
use crate::profile;
use crate::templates::Template;
use crate::whine::Canceller;
use serde::Serialize;
use std::path::Path;

mod own_chunk;
mod resume;
pub use resume::{analyze_samples_resumed, Resume};

#[derive(Debug, Clone)]
pub struct StreamConfig {
    pub analysis: AnalysisConfig,
    /// Length of each chunk's own stretch of the recording, seconds. Not a
    /// divisor of 60 s, so any boundary effect cannot pose as the fourth wheel.
    pub chunk_s: f64,
    /// Extra audio on each side of a chunk, seconds.
    pub margin_s: f64,
}

/// A chunk's own stretch of the recording by default, seconds
/// ([`StreamConfig::chunk_s`]), and the grid [`amplitude_chunk_of`] groups
/// amplitude windows by whatever the chunks read with.
pub const CHUNK_S: f64 = 47.0;

/// The extra audio on each side of a chunk by default, seconds
/// ([`StreamConfig::margin_s`]), and in [`amplitude_chunk_of`]'s grid.
pub const MARGIN_S: f64 = 1.0;

impl Default for StreamConfig {
    fn default() -> Self {
        StreamConfig {
            analysis: AnalysisConfig::default(),
            chunk_s: CHUNK_S,
            margin_s: MARGIN_S,
        }
    }
}

/// Every beat of a recording, and the amplitude in short windows.
/// Times are seconds from the start of the recording on the sound card's clock.
#[derive(Debug, Clone, Serialize)]
pub struct BeatLog {
    pub sample_rate: u32,
    pub duration_s: f64,
    pub bph: u32,
    pub lift_deg: f64,
    /// The escapement the windows were read for (#2313): a co-axial's
    /// readings give no drop beat error, and its amplitude is an estimate.
    #[serde(skip_serializing_if = "crate::escapement::Escapement::is_swiss_lever")]
    pub escapement: crate::escapement::Escapement,
    pub beats: Vec<Beat>,
    pub amplitude_windows: Vec<AmplitudeWindow>,
    /// Times of the beats with a clipped sample within their template
    /// window, as [`crate::analysis::Clipping`] counts them.
    #[serde(skip_serializing)]
    pub clipped_beats: Vec<f64>,
    /// Clipped samples in the whole recording.
    pub clipped_samples: usize,
    /// Audio seconds where the beats jumped ([`beats::jumps`]): listening
    /// stopped and started again there, whether or not a break is listed.
    /// [`crate::breaks::with_jumps`] makes them breaks for the readings.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub jumps: Vec<f64>,
    /// The jumps and listed breaks where the side sounds told Tick from
    /// Tock after them, so the beat numbers there already keep the sides;
    /// at the other jumps the count across the hole is a guess.
    #[serde(skip)]
    pub sided: Vec<f64>,
    /// The breaks, audio seconds, whose sides are named by the beat count
    /// alone ([`crate::breaks::by_count`]): the jumps not in `sided`, or
    /// after [`crate::breaks::renumber`] the breaks it returns.
    #[serde(skip)]
    pub by_count: Vec<f64>,
    /// Clean beats' envelope windows ([`crate::profile::snippet`]) with
    /// each beat's time, sampled evenly across the whole take within a
    /// fixed budget ([`crate::sound_sample`]), so that a stretch anywhere
    /// in it can be looked at by its sound ([`BeatLog::beat_sound`]).
    #[serde(skip)]
    pub snippets: Vec<(f64, Vec<f32>)>,
    /// Whether the beats' sound was a watch's, asked at each half second
    /// ([`crate::sound_answers`]); none for a log kept before it was.
    #[serde(skip)]
    pub sound_answers: Vec<crate::sound_answers::Answer>,
    /// Whether the chunk the watch was first heard in was read with the
    /// template a short window gave, as live locks on with, because the
    /// chunk's own read both sides in fewer amplitude windows by more than
    /// 2 SE (#1503): the reading then carries
    /// [`crate::measure::Caveat::LockTemplateKept`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub lock_template_kept: bool,
    /// On Auto, whether `bph` was only guessed: listening locks on at it
    /// in no window of the sound ([`LockWatch`]), so the peaks were
    /// numbered at a rate guessed from the sound and no rate was heard
    /// (Norm on #2548): [`crate::live::LiveAnalyzer::from_log`] takes
    /// none from such a log, as live takes one only from its lock.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rate_guessed: bool,
    /// Where another watch is heard, at another beat rate than `bph`
    /// ([`crate::other_rate`], Norm on #3450): its beats are not among
    /// `beats`, and every reading leaves the stretch out and names it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_rates: Vec<crate::other_rate::OtherRate>,
}

impl BeatLog {
    /// Whether `b`, a break its readings are cut at, is a jump in the beats
    /// that nothing lists ([`crate::breaks::with_jumps`]). The app's log
    /// holds the listed ones among its jumps too, so one of no length alone.
    pub(crate) fn unlisted(&self, b: &crate::breaks::Break) -> bool {
        b.gap_s == 0.0 && self.jumps.contains(&b.audio_s)
    }

    /// `breaks` without those nothing lists ([`Self::unlisted`]): what
    /// there was to read is clear of these, and a window cut by any other
    /// jump was there to read, and wasn't (#4525).
    pub(crate) fn listed(&self, breaks: &[crate::breaks::Break]) -> Vec<crate::breaks::Break> {
        (breaks.iter().filter(|b| !self.unlisted(b)).copied()).collect()
    }

    /// A log read on Auto, of a watch heard, takes the standard rate
    /// nearest the beat rate heard over its lock's first
    /// [`crate::beats::GUESS_SPAN_S`]
    /// ([`crate::analysis::lock_rate_of`]) when that is in reach and is
    /// not the rate guessed (Norm on #2316): 17,280 at +990 s/d, guessed
    /// as 18,000, is read at 17,280. Only the rate it is read against
    /// moves; within the gap to the next standard rate, the beats count
    /// the same at either.
    pub fn take_nearest_standard(&mut self) {
        if self.bph == 0 {
            return;
        }
        let near = crate::analysis::lock_rate_of(self)
            .and_then(|r| crate::timing::OffStandard::nearest_in_reach(self.bph, r));
        if let Some(n) = near {
            self.bph = n;
        }
    }

    /// Leave out everything before `from_s` (audio seconds): the beats, the
    /// amplitude windows that start before it, and the jumps, clipped beats
    /// and kept envelope windows there. The beats keep their numbers, so
    /// Tick and Tock stay named as they were. A lead of noise before the
    /// watch is left out this way ([`crate::session::watch_lead_s`]).
    pub fn keep_from(&mut self, from_s: f64) {
        self.beats.retain(|b| b.time >= from_s);
        self.amplitude_windows.retain(|w| w.start_s >= from_s);
        self.clipped_beats.retain(|&t| t >= from_s);
        for v in [&mut self.jumps, &mut self.sided, &mut self.by_count] {
            v.retain(|&t| t > from_s);
        }
        self.snippets.retain(|s| s.0 >= from_s);
        crate::sound_answers::forget(&mut self.sound_answers, f64::NEG_INFINITY, from_s);
    }

    /// Move everything `from_s` later, a whole number of
    /// [`crate::sound_answers::ANSWER_EVERY_S`]: the log of a recording read
    /// from there on.
    pub(crate) fn start_at(&mut self, from_s: f64) {
        self.beats.iter_mut().for_each(|b| b.time += from_s);
        for w in &mut self.amplitude_windows {
            w.start_s += from_s;
            w.end_s += from_s;
        }
        for v in [
            &mut self.clipped_beats,
            &mut self.jumps,
            &mut self.sided,
            &mut self.by_count,
        ] {
            v.iter_mut().for_each(|t| *t += from_s);
        }
        self.snippets.iter_mut().for_each(|s| s.0 += from_s);
        let before = (from_s / crate::sound_answers::ANSWER_EVERY_S).round() as usize;
        let before = std::iter::repeat_n(crate::sound_answers::Answer::NotKnown, before);
        self.sound_answers.splice(0..0, before);
    }

    /// Whether the beats' sound from `from_s` to `end_s` (audio seconds) is
    /// a watch's: as answered while the take was read
    /// ([`crate::sound_answers::verdict`]), or, where none of those answers
    /// can be used, from the take's sample of it
    /// ([`Self::sample_sound`]). `cuts` are the breaks in the sound.
    pub fn beat_sound(
        &self,
        (from_s, end_s): (f64, f64),
        cuts: &[f64],
        masked: &[(f64, f64)],
        cfg: &crate::amplitude::AmplitudeConfig,
    ) -> Option<bool> {
        crate::sound_answers::verdict(&self.sound_answers, (from_s, end_s), cuts, masked).or_else(
            || {
                let run = crate::session::stretch_beats(&self.beats, from_s, end_s);
                let beats: Vec<Beat> = (self.beats[run].iter())
                    .filter(|b| !crate::session::in_mask(masked, b.time))
                    .copied()
                    .collect();
                self.sample_sound(&beats, cfg)
            },
        )
    }

    /// [`crate::measure::stretch_beat_sound`] for `beats`, a stretch's
    /// beats as this log holds them (audio time): the profiles of their
    /// kept envelope windows, Tick from the even beats.
    pub fn sample_sound(
        &self,
        beats: &[Beat],
        cfg: &crate::amplitude::AmplitudeConfig,
    ) -> Option<bool> {
        let find = |t: f64| {
            let k = self.snippets.partition_point(|s| s.0 < t - 1e-9);
            self.snippets
                .get(k)
                .filter(|s| (s.0 - t).abs() < 1e-9)
                .map(|s| s.1.as_slice())
        };
        let snips: Vec<(f64, bool, &[f32])> = beats
            .iter()
            .filter(|b| b.is_tracked())
            .filter_map(|b| Some((b.time, b.index.rem_euclid(2) == 0, find(b.time)?)))
            .collect();
        crate::measure::stretch_beat_sound(
            &snips,
            beats.first()?.time,
            beats.last()?.time,
            self.sample_rate as f64,
            self.bph,
            cfg,
        )
    }
}

#[derive(Clone, Debug)]
struct State {
    fs: f64,
    cfg: StreamConfig,
    template: Option<Template>,
    /// The template a short window gave, to read the chunk the watch is
    /// first heard in with in place of that chunk's own ([`State::chunk`]).
    lock_try: Option<Template>,
    /// The rate listening holds as the chunk's sound is in ([`HeldRates`]),
    /// read at on Auto until a watch is heard, in place of a guess.
    held: Option<u32>,
    /// Whether the chunk the watch was first heard in is read with the
    /// template a short window gave ([`BeatLog::lock_template_kept`]).
    lock_template_kept: bool,
    /// Listening's lock, followed through the sound: the rates live
    /// would have locked on to in its windows ([`crate::live::lock_rate_in`]),
    /// looked for until one is the rate read at. The log's rate is heard
    /// only where it is among them (Norm on #2548).
    locks: LockWatch,
    /// The typical beat's match with `template` at the end of the sound
    /// read so far ([`beats::detect_carried`]).
    level: Option<f32>,
    /// The watch's line the last read left, on the take's clock: the next
    /// read, of this chunk again or the next, starts with it in force
    /// (Norm 129 on #2862, [`beats::Carried`]).
    line: Option<beats::Carried>,
    /// Tick and Tock told apart across each jump by their sound, as live
    /// listening tells them.
    sides: beats::SideCheck,
    /// Listed breaks ([`feed_parts`]) no beat has been kept after yet,
    /// seconds, oldest first: each is a jump for `sides`.
    listed: std::collections::VecDeque<f64>,
    jumps: Vec<f64>,
    bph: u32,
    beats: Vec<Beat>,
    /// The amplitude windows, put together after the last chunk from
    /// the windows each chunk's [`AmpJob`] found.
    amp: Vec<AmplitudeWindow>,
    /// Next amplitude window start, seconds.
    next_amp_s: f64,
    /// Chunks analysed so far.
    chunks: usize,
    /// Each side swap's time, with the number of chunks analysed before
    /// it: it swaps the windows those chunks found from that time on.
    swaps: Vec<(usize, f64)>,
    /// The amplitude windows found so far, `(chunk, windows)` as they
    /// come, in any order; put together after the last chunk.
    found: Vec<(usize, Vec<AmplitudeWindow>)>,
    /// The amplitude jobs sent and not yet all back, in order: each one's
    /// chunk and end, seconds.
    amp_out: std::collections::VecDeque<(usize, f64)>,
    /// Chunks whose amplitude windows are back, past `amp_out`'s first.
    amp_back: std::collections::BTreeSet<usize>,
    /// Every amplitude window starting before this, seconds, is found.
    amp_found_to_s: f64,
    clipped_beats: Vec<f64>,
    clipped_samples: usize,
    snippets: crate::sound_sample::SoundSample<Vec<f32>>,
    sound_answers: crate::sound_answers::SoundAnswers,
    /// This state as the first chunk left it, kept for a read that can be
    /// resumed from there ([`resume`]).
    first: resume::First,
}

impl State {
    /// Analyse chunk `c`, keeping the beats whose time falls in its own
    /// stretch. Its envelope and clipped samples, which depend on its
    /// sound alone, were found beforehand ([`Prepared::prepare`]), so that
    /// many chunks can have them found at once; the rest carries on from
    /// the chunk before, in order.
    ///
    /// Returns what is needed to find the amplitude windows starting in
    /// the chunk, which are found off this thread ([`AmpJob::run`]).
    fn chunk(&mut self, c: &Prepared) -> Option<AmpJob> {
        if self.template.is_some() {
            return self.read_chunk(c);
        }
        let before = self.clone();
        let job = self.read_chunk(c);
        if self.template.is_none() {
            return job;
        }
        // The chunk the watch is first heard in: read again with the
        // template a short window gives, as live locks on with, which is
        // kept when the chunk's own reads both sides in fewer amplitude
        // windows by more than 2 SE, as live keeps its lock's (#1503).
        let Some(lock) = lock_template(
            &c.env,
            self.fs,
            self.bph,
            self.cfg.analysis.amplitude.escapement,
        ) else {
            return job;
        };
        let mut alt = before;
        alt.lock_try = Some(lock);
        let alt_job = alt.read_chunk(c);
        if alt.template.is_none() {
            return job;
        }
        let (fs, cfg) = (self.fs, &self.cfg.analysis);
        let wins =
            |j: &Option<AmpJob>| j.as_ref().map_or_else(Vec::new, |j| j.run(&c.env, fs, cfg));
        #[cfg_attr(not(test), expect(unused_mut, reason = "spoiled in tests"))]
        let mut own = wins(&job);
        #[cfg(test)]
        if tests::SPOIL_OWN.with(std::cell::Cell::get) {
            own.iter_mut().for_each(|w| w.even_deg = None);
        }
        if !crate::amplitude::reads_fewer_sides(&wins(&alt_job), &own) {
            return job;
        }
        alt.lock_template_kept = true;
        *self = alt;
        alt_job
    }

    /// Answer whether the beats' sound is a watch's up to `to_s`, the
    /// beats before it all in ([`crate::sound_answers`]).
    fn answer_to(&mut self, to_s: f64) {
        let how = crate::sound_answers::Asked {
            fs: self.fs,
            bph: self.bph,
            part_s: self.cfg.analysis.amplitude_window_s,
            cfg: &self.cfg.analysis.amplitude,
        };
        self.sound_answers.settle(to_s, &self.beats, how);
    }

    /// [`State::chunk`] read with the template it has, or else the one
    /// its own sound gives ([`State::first_beats`]).
    fn read_chunk(&mut self, c: &Prepared) -> Option<AmpJob> {
        self.chunks += 1;
        self.listed.extend(&c.breaks);
        let (x, x0, core_a, core_b, env) = (&c.x[..], c.x0, c.core_a, c.core_b, &c.env[..]);
        let fs = self.fs;
        let (local, heard_first) = match &self.template {
            Some(t) => {
                let at = x0 as f64 / fs;
                let (b, level, line) =
                    t.detect_carried(env, fs, self.bph, self.level, at, self.line);
                (self.level, self.line) = (level, line.or(self.line));
                self.listen_for_lock(x, x0, core_b);
                (self.or_own_read(env, b), false)
            }
            None => {
                let first = self.first_beats(env);
                self.listen_for_lock(x, x0, core_b);
                let (b, heard_first, line) = first?;
                self.line = line.map(|l| l.shifted(x0 as f64 / fs));
                (b, heard_first)
            }
        };
        let off = x0 as f64 / fs;
        let beat = 3600.0 / self.bph as f64;

        // Number the chunk's beats on from the last beat kept so far.
        let anchor = beats::anchor_of(&local, off, core_a, core_b, self.beats.last(), beat)?;
        let (mut numbered, _) = beats::number_after(&local, off, anchor, &self.beats, beat);
        // Jumps in the timing, with the beats just before the chunk so one
        // at its start is seen too.
        let end = numbered[anchor..]
            .iter()
            .position(|b| b.time + off >= core_b)
            .map_or(numbered.len(), |p| anchor + p);
        // The good beats before the chunk, reaching back past a stretch of
        // noise beats after a dropout ([`beats::jumps_among_good`]).
        let before: Vec<Beat> = beats::good_tail(&self.beats, beats::JUMP_CONTEXT)
            .iter()
            .map(|b| Beat {
                time: b.time - off,
                ..*b
            })
            .collect();
        let cuts: Vec<usize> = beats::jumps_among_good(&numbered[anchor..end], &before)
            .into_iter()
            .map(|p| p + anchor)
            .collect();
        let kept_from = self.beats.len();
        for k in anchor..end {
            let b = numbered[k];
            let t = b.time + off;
            // A listed break is a jump for the sides whatever the timing
            // shows: beats that happen to fall in step with those before
            // it may still be a side out (#3391).
            while let Some(&at) = self.listed.front().filter(|&&at| at <= t) {
                self.sides.jump(at);
                self.listed.pop_front();
            }
            // Seen again from the next chunk: the same jump. Where the
            // watch is first heard after noise, its first beat is one too.
            let cut = cuts.contains(&k) || (heard_first && k == anchor);
            if cut && !self.jumps.last().is_some_and(|&j| t - j <= 1.0) {
                self.jumps.push(t);
                self.sides.jump(t);
            }
            if let Some(last) = self.beats.last() {
                if t - last.time < 0.5 * beat || b.index <= last.index {
                    continue;
                }
            }
            self.answer_to(t);
            self.beats.push(Beat { time: t, ..b });
            if let Some(w) = beat_window(env, fs, &b) {
                if let Some((tick, w)) = sound_snippet(&b, w) {
                    self.snippets.push(t, tick, w.to_vec());
                    self.sound_answers.push(t, tick, w);
                }
                self.sides.beat(t, b.index, b.quality, w);
            }
            if let Some((j, beats::SideCall::Swapped)) = self.sides.settle() {
                swap_sides_from(j, &mut self.beats, &mut []);
                self.snippets.swap_sides_from(j);
                // The windows of the chunks before this one, found
                // elsewhere, are swapped when put together.
                self.swaps.push((self.chunks - 1, j));
                swap_sides_from(j - off, &mut numbered, &mut []);
                // The numbers step by one there, so it is a jump to every
                // reader, though the timing showed none (#3391).
                if j.is_finite() && !self.jumps.last().is_some_and(|&o| j - o <= 1.0) {
                    self.jumps.push(j);
                }
            }
        }
        self.count_clipping(&c.clipped, off, core_a, core_b, kept_from);

        self.amplitude_job(numbered, off, off + x.len() as f64 / fs, core_b)
    }

    /// On Auto, listening's lock followed through the chunk's sound `x`
    /// (from sample `x0`, its own stretch ending at `core_b`) at the rate
    /// read at, in every chunk until a window locks at it, whether or not
    /// a template is kept yet: live may lock later than the file's
    /// template is kept ([`LockWatch`], #2548).
    fn listen_for_lock(&mut self, x: &[f32], x0: usize, core_b: f64) {
        if self.cfg.analysis.bph.is_none() {
            let a = &self.cfg.analysis;
            self.locks.listen(x, x0, core_b, self.fs, self.bph, a);
        }
    }

    /// The beats of a chunk before a watch has been heard, and whether the
    /// watch is first heard in it after beats were already kept; none
    /// where the chunk holds no sound.
    fn first_beats(&mut self, env: &[f32]) -> Option<(Vec<Beat>, bool, Option<beats::Carried>)> {
        let a = &self.cfg.analysis;
        let f = first_beats_in(env, self.fs, a.bph.or(a.bph_heard_longest).or(self.held), a)?;
        self.bph = f.bph;
        let mut heard_first = false;
        let mut found = f.beats;
        let mut line = f.line;
        if let Some(t) = f.template {
            // A short window's template, tried in its place ([`State::chunk`]).
            // Its read founds its own line: carrying in the line the first
            // template's read found changed no reading (Norm 129 on #2862).
            if let Some(lock) = self.lock_try.take() {
                let (b, level, l) = lock.detect_carried(env, self.fs, f.bph, None, 0.0, None);
                (found, self.template, self.level) = (b, Some(lock), level);
                line = l.or(line);
            } else {
                self.template = Some(t);
                self.level = f.level;
            }
            // The beats found before the watch was heard are noise,
            // and no count of beats runs on from them.
            heard_first = !self.beats.is_empty();
        }
        Some((found, heard_first, line))
    }

    /// Clipping, counted on this chunk's own stretch: its clipped samples
    /// (`idx`, the chunk's clipped sample indices) in `[core_a, core_b)`,
    /// and which beats kept from `kept_from` on clipped.
    fn count_clipping(
        &mut self,
        idx: &[usize],
        off: f64,
        core_a: f64,
        core_b: f64,
        kept_from: usize,
    ) {
        let fs = self.fs;
        if !idx.is_empty() {
            let at = |i: usize| off + i as f64 / fs;
            self.clipped_samples += idx
                .iter()
                .filter(|&&i| at(i) >= core_a && at(i) < core_b)
                .count();
            let (pre, post) = (beats::PRE_S, beats::POST_S);
            for b in &self.beats[kept_from..] {
                let lo = ((b.time - pre - off) * fs).floor().max(0.0) as usize;
                let hi = ((b.time + post - off) * fs).ceil().max(0.0) as usize;
                let k = idx.partition_point(|&i| i < lo);
                if idx.get(k).is_some_and(|&i| i <= hi) {
                    self.clipped_beats.push(b.time);
                }
            }
        }
    }

    /// Amplitude on a fixed grid of windows starting inside a chunk that
    /// starts at `off` and ends at `x_end` seconds: which windows, found
    /// by [`AmpJob::run`].
    fn amplitude_job(
        &mut self,
        numbered: Vec<Beat>,
        off: f64,
        x_end: f64,
        core_b: f64,
    ) -> Option<AmpJob> {
        let w = self.cfg.analysis.amplitude_window_s;
        let mut to = self.next_amp_s;
        while to < core_b && to + w <= x_end {
            to += w;
        }
        if to > self.next_amp_s {
            self.amp_out.push_back((self.chunks - 1, to));
        }
        // The degrees read the balance's own period, not the set rate's
        // (#2228).
        let own = crate::timing::own_beat_period_s(&numbered, self.bph);
        let beat = 3600.0 / self.bph.max(1) as f64;
        (to > self.next_amp_s).then(|| AmpJob {
            chunk: self.chunks - 1,
            numbered,
            off,
            from_s: std::mem::replace(&mut self.next_amp_s, to),
            to_s: to,
            beat: [beat, own],
        })
    }

    /// The amplitude windows of every chunk, `found` as `(chunk,
    /// windows)` in any order: put in chunk order, each swapped by the
    /// side swaps made after its chunk from its start on, as when they
    /// were found in turn.
    fn put_amplitude_together(&mut self, found: Vec<(usize, Vec<AmplitudeWindow>)>) {
        let mut found = std::mem::take(&mut self.found)
            .into_iter()
            .chain(found)
            .collect::<Vec<_>>();
        found.sort_by_key(|f| f.0);
        for (k, wins) in found {
            for mut w in wins {
                swap_found(&mut w, k, &self.swaps);
                self.amp.push(w);
            }
        }
    }

    /// The amplitude windows of chunk `k`, just found.
    fn windows_found(&mut self, (k, wins): (usize, Vec<AmplitudeWindow>)) {
        self.found.push((k, wins));
        self.amp_back.insert(k);
        while let Some(&(first, to_s)) = self.amp_out.front() {
            if !self.amp_back.remove(&first) {
                break;
            }
            self.amp_out.pop_front();
            self.amp_found_to_s = to_s;
        }
    }
}

/// Swap the sides of amplitude window `w`, found in chunk `k`, as the
/// side `swaps` made after that chunk say ([`State::swaps`]).
pub(crate) fn swap_found(w: &mut AmplitudeWindow, k: usize, swaps: &[(usize, f64)]) {
    let n = swaps
        .iter()
        .filter(|&&(after, t)| after > k && w.start_s >= t)
        .count();
    if n % 2 == 1 {
        w.swap_sides();
    }
}

/// The chunk, counted from 0, that the window of `window_s` starting at
/// `start_s` falls in on a grid of [`CHUNK_S`] with [`MARGIN_S`]: the
/// first whose own stretch ends after it starts, with room for the window
/// in its margin, as a default read's amplitude job takes it
/// ([`State::amplitude_job`]). The one grid a saved read and live both
/// group the windows by for [`amplitude::withhold_faint_by_chunk`], from
/// these constants and not a read's config, so the two can't differ
/// (#1738).
pub fn amplitude_chunk_of(start_s: f64, window_s: f64) -> usize {
    let k = (start_s / CHUNK_S).floor().max(0.0) as usize;
    let core_b = (k + 1) as f64 * CHUNK_S;
    k + usize::from(start_s + window_s > core_b + MARGIN_S + 1e-9)
}

/// The amplitude windows starting in one chunk, from `from_s` to `to_s`
/// seconds, and what finding them needs besides the chunk's envelope:
/// its numbered beats, which the in-order analysis gives
/// ([`State::chunk`]).
struct AmpJob {
    /// The chunk's place in the recording, counted from 0.
    chunk: usize,
    numbered: Vec<Beat>,
    /// The chunk's start, seconds.
    off: f64,
    from_s: f64,
    to_s: f64,
    /// The set rate's beat, which the templates are cut for, and the
    /// balance's own, which the degrees are read at (#2228), seconds.
    beat: [f64; 2],
}

impl AmpJob {
    /// The windows on `env`, the chunk's envelope, at the recording's
    /// times.
    fn run(&self, env: &[f32], fs: f64, cfg: &AnalysisConfig) -> Vec<AmplitudeWindow> {
        // An amplitude thread's panic, for the test that it comes out of
        // the reading: windows of 1.25 s.
        #[cfg(test)]
        assert!(
            cfg.amplitude_window_s != 1.25,
            "test: a chunk's amplitude failed"
        );
        let off = self.off;
        let mut wins = amplitude::windows_between_at(
            env,
            fs,
            &self.numbered,
            self.beat.map(|b| 2.0 * b),
            (cfg.amplitude_window_s, self.from_s - off, self.to_s - off),
            &cfg.amplitude,
        );
        amplitude::withhold_one_sided(&mut wins, &self.numbered);
        for win in &mut wins {
            win.start_s += off;
            win.end_s += off;
        }
        wins
    }
}

/// Number every beat from `t` seconds on one further, which swaps Tick
/// and Tock back after a jump ([`beats::SideCheck`]), and swap the sides of
/// the amplitude windows from there.
fn swap_sides_from(t: f64, beats: &mut [Beat], amp: &mut [AmplitudeWindow]) {
    for b in beats.iter_mut().filter(|b| b.time >= t) {
        b.index += 1;
    }
    for w in amp.iter_mut().filter(|w| w.start_s >= t) {
        w.swap_sides();
    }
}

/// Analyse a WAV or FLAC file of any length into a beat log. `progress`
/// is called with the seconds of audio processed so far.
pub fn analyze_file(
    path: &Path,
    cfg: &StreamConfig,
    progress: impl FnMut(f64),
) -> Result<BeatLog, AudioError> {
    analyze_files(&[path], cfg, progress)
}

/// Analyse several files as one continuous recording, in the order given
/// (a long capture split into segments with no gaps between them).
pub fn analyze_files(
    paths: &[&Path],
    cfg: &StreamConfig,
    progress: impl FnMut(f64),
) -> Result<BeatLog, AudioError> {
    analyze_files_peak(paths, cfg, progress).map(|(log, _)| log)
}

/// [`analyze_files`], with the size of the loudest sample read (full
/// scale 1), found as each block is read: for the take's peak level
/// ([`crate::analysis::Clipping::of`]) with no second pass.
pub fn analyze_files_peak(
    paths: &[&Path],
    cfg: &StreamConfig,
    mut progress: impl FnMut(f64),
) -> Result<(BeatLog, f32), AudioError> {
    let Some(first) = paths.first() else {
        return Err(AudioError::Unsupported("no files given".into()));
    };
    let info = audio::info(first)?;
    for p in &paths[1..] {
        let i = audio::info(p)?;
        if i.sample_rate != info.sample_rate {
            return Err(AudioError::Unsupported(format!(
                "{} is at {} Hz but {} is at {} Hz",
                p.display(),
                i.sample_rate,
                first.display(),
                info.sample_rate
            )));
        }
    }
    let mut peak = 0f32;
    let mut cutter = Cutter::new(f64::from(info.sample_rate), cfg);
    let threads = prepare_threads();
    cutter.ahead = (threads + 1) * crate::whine::BLOCK_S as usize * info.sample_rate as usize;
    // The filter's states on the way, for the looks after it to start from.
    let (states_tx, states) = std::sync::mpsc::channel();
    if let Some((c, _)) = &mut cutter.whine {
        c.keep_states(states_tx);
    }
    let (st, total) = read_fed(
        (State::new(info.sample_rate, cfg), cutter),
        threads,
        |push| {
            decoded_ahead(paths, &mut |block| {
                peak = block.iter().fold(peak, |m, v| m.max(v.abs()));
                push(block)
            })
        },
        &mut progress,
        |_| {},
        Default::default(),
    )?;
    let mut log = st.finish(info.sample_rate, total);
    let states: Vec<Canceller> = states.try_iter().collect();
    look_for_others(&mut log, paths, cfg, &states, progress)?;
    Ok((log, peak))
}

/// Another watch looked for in `log`, just read from `paths`
/// ([`crate::other_rate::find_and_leave_out`]), on a thread of its own:
/// this one tells `progress` meanwhile that all is read, so that a caller
/// who stops the reading there, by unwinding, stops the looks too (#4701).
fn look_for_others(
    log: &mut BeatLog,
    paths: &[&Path],
    cfg: &StreamConfig,
    states: &[Canceller],
    mut progress: impl FnMut(f64),
) -> Result<(), AudioError> {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    struct Stop<'a>(&'a AtomicBool);
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Relaxed);
        }
    }
    let (read_s, sample_rate) = (log.duration_s, log.sample_rate);
    let stopped = AtomicBool::new(false);
    let going = || !stopped.load(Relaxed);
    let whine = (cfg.analysis.usb_whine, states);
    let feed: crate::other_rate::Feed =
        &|spans, take| feed_spans(paths, spans, whine, &going, take);
    std::thread::scope(|sc| {
        let (done, waits) = std::sync::mpsc::channel::<()>();
        let looks = sc.spawn(move || {
            let _done = done;
            crate::other_rate::find_and_leave_out(log, cfg, feed, &|from, cfg| {
                analyze_files_from(paths, sample_rate, from, cfg, &going)
            })
        });
        let _stop = Stop(&stopped);
        let every = std::time::Duration::from_millis(100);
        progress(read_s);
        while waits.recv_timeout(every) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            progress(read_s);
        }
        (looks.join()).unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}

/// [`feed_parts`], the files decoded on a thread of their own while `push`
/// works on the sound before.
fn decoded_ahead(paths: &[&Path], push: &mut dyn FnMut(&[f32]) -> bool) -> Result<(), AudioError> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<f32>>(64);
    std::thread::scope(|sc| {
        let decoder = sc.spawn(move || {
            feed_parts(paths, &mut |block| tx.send(block.to_vec()).is_ok()).map(|_| ())
        });
        for block in rx {
            if !push(&block) {
                break;
            }
        }
        decoder.join().expect("the decoding thread panicked")
    })
}

/// The recording `paths` from sample `from` on, cut at the breaks it lists,
/// read as a recording of its own.
fn analyze_files_from(
    paths: &[&Path],
    sample_rate: u32,
    from: usize,
    cfg: &StreamConfig,
    going: &(dyn Fn() -> bool + Sync),
) -> Result<BeatLog, AudioError> {
    let fed = |push: &mut dyn FnMut(&[f32]) -> bool| {
        let mut before = from;
        let mut later = |block: &[f32]| {
            let skip = before.min(block.len());
            before -= skip;
            // An empty block is a break.
            let wanted = before == 0 && (skip == 0 || skip < block.len());
            going() && (!wanted || push(&block[skip..]))
        };
        feed_parts(paths, &mut later).map(|_| ())
    };
    analyze_fed(sample_rate, cfg, prepare_threads(), fed, |_| {})
}

/// The sound of `paths`, a take's files in order, passed to `push` block
/// by block as one recording, with an empty block at each break the take
/// lists ([`crate::breaks::listed_cuts`]): where the USB whine canceller
/// starts again ([`crate::whine::Canceller::cut_here`]) and Tick and Tock
/// are told apart afresh ([`beats::SideCheck::jump`]), the one rule every
/// reader of a take follows. A file start alone is no break: the
/// recorder starts a new file each hour of unbroken sound, and lists a
/// pause as a break (Vernon 225 on #3024). Each file is decoded to its end, but
/// no further file once `push` has said no more is wanted. With the
/// samples decoded from each file.
pub fn feed_parts(
    paths: &[&Path],
    push: &mut dyn FnMut(&[f32]) -> bool,
) -> Result<Vec<usize>, AudioError> {
    feed_reached(paths, &|_| true, &mut |_, block| push(block))
}

/// [`feed_parts`], each block with the sample it starts at, but for the
/// files `reached` doesn't want the samples of, which are skipped unread
/// where their header gives their length.
fn feed_reached(
    paths: &[&Path],
    reached: &dyn Fn(std::ops::Range<usize>) -> bool,
    push: &mut dyn FnMut(usize, &[f32]) -> bool,
) -> Result<Vec<usize>, AudioError> {
    let Some(first) = paths.first() else {
        return Ok(Vec::new());
    };
    let fs = audio::info(first)?.sample_rate;
    let cuts = crate::breaks::listed_cuts(paths, fs);
    let mut next = cuts.into_iter().filter(|&c| c > 0).peekable();
    let (mut read, mut wanted, mut lens) = (0usize, true, Vec::new());
    for path in paths {
        if !wanted {
            break;
        }
        let from = read;
        if let Some(n) = (audio::info(path)
            .ok()
            .and_then(|i| i.frames)
            .map(|n| n as usize))
        .filter(|&n| !reached(from..from + n))
        {
            read += n;
            lens.push(n);
            continue;
        }
        audio::stream(path, 1 << 16, |block| {
            let mut rest = block;
            while wanted && !rest.is_empty() {
                while let Some(&c) = next.peek().filter(|&&c| c <= read) {
                    if c == read {
                        wanted = push(read, &[]);
                    }
                    next.next();
                }
                let n = match next.peek() {
                    Some(&c) if c < read + rest.len() => c - read,
                    _ => rest.len(),
                };
                let (part, later) = rest.split_at(n);
                wanted = wanted && push(read, part);
                read += n;
                rest = later;
            }
            if !wanted {
                read += rest.len();
            }
        })?;
        lens.push(read - from);
    }
    Ok(lens)
}

/// Analyse a recording held in memory into a beat log, chunk by chunk
/// exactly as [`analyze_files`] reads a file, so that a reading of a file
/// and of the same audio in memory rest on the same beats. Another watch's
/// part ([`BeatLog::other_rates`]) is not looked for:
/// [`crate::analysis::analyze`] does once it has settled the rate.
pub fn analyze_samples(samples: &[f32], sample_rate: u32, cfg: &StreamConfig) -> BeatLog {
    let fed = |push: &mut dyn FnMut(&[f32]) -> bool| {
        samples.chunks(1 << 16).all(push);
        Ok(())
    };
    analyze_fed(sample_rate, cfg, prepare_threads(), fed, |_| {})
        .expect("sound held in memory reads without error")
}

/// Threads to prepare chunks on: every core but one, which the decoding
/// and the in-order analysis keep busy.
pub(crate) fn prepare_threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(1).max(1))
}

/// Chunks cut and waiting to be prepared, and prepared and waiting to be
/// analysed, for each preparing thread: enough to keep every thread busy,
/// few enough to hold little (a 48 s chunk at 48 kHz, with its
/// envelope, is about 18 MB).
const QUEUED_PER_THREAD: usize = 2;

/// The sound `feed` passes to the function it is given, read as one
/// recording, in three stages that run at once: the sound is cut into
/// chunks on one thread, each chunk's envelope and clipping are found on
/// `threads` threads ([`Prepared::prepare`]), and the chunks are analysed
/// in order on this one ([`State::chunk`]), which calls `progress` with
/// the seconds read so far. Each chunk and its analysis are the same
/// whatever the number of threads, so the log is too.
fn analyze_fed(
    sample_rate: u32,
    cfg: &StreamConfig,
    threads: usize,
    feed: impl FnOnce(&mut dyn FnMut(&[f32]) -> bool) -> Result<(), AudioError> + Send,
    progress: impl FnMut(f64),
) -> Result<BeatLog, AudioError> {
    analyze_fed_seen(
        sample_rate,
        cfg,
        threads,
        feed,
        progress,
        |_| {},
        Default::default(),
    )
}

/// The samples fed before a beat rate, or none, was held ([`HeldRates`]).
type HeldFrom = (usize, Option<u32>);

/// The beat rate listening held as the sound was fed, for a take kept
/// while it is recorded (Norm on #4048): each rate, or none, with the
/// samples fed before it, noted before the sound it was held at the start
/// of is fed, so a chunk finds the same one however fast it is read.
#[derive(Clone, Default)]
pub(crate) struct HeldRates(std::sync::Arc<std::sync::Mutex<Vec<HeldFrom>>>);

impl HeldRates {
    /// `bph` is held after `fed` samples.
    pub(crate) fn note(&self, fed: usize, bph: Option<u32>) {
        (self.0.lock().unwrap_or_else(|e| e.into_inner())).push((fed, bph));
    }

    /// The rate held as the sound up to sample `end` came in.
    fn at(&self, end: usize) -> Option<u32> {
        let held = self.0.lock().unwrap_or_else(|e| e.into_inner());
        held.iter().rev().find(|h| h.0 < end)?.1
    }
}

/// How a take is read as it is listened to: nothing of it for a file.
#[derive(Default)]
pub(crate) struct Listened {
    pub held: HeldRates,
    /// Each chunk's amplitude windows found before the next chunk is read.
    pub in_step: bool,
}

/// A chunk just analysed, in order, as [`analyze_fed_seen`] shows it: its
/// sound, and the beats kept so far. A beat kept is final but for its
/// side: a side swap ([`State::chunk`]) adds 1 to the numbers of the
/// beats from its time on, at a pending jump's time or, when the take's
/// sides are named the other way round, at minus infinity (all of them).
pub(crate) struct Seen<'a> {
    /// The chunk's sound, its margins included, from sample `x0` on, as
    /// the beats are read from it: through the USB whine filter where it
    /// is on (#3015).
    pub x: &'a [f32],
    /// The same sound as it came: `x` itself where nothing filters it.
    pub raw: &'a [f32],
    pub x0: usize,
    /// Its own stretch's start, seconds.
    pub core_a: f64,
    pub beats: &'a [Beat],
    pub bph: u32,
    /// Every side swap so far, in order: chunks analysed before it, and
    /// its time.
    pub swaps: &'a [(usize, f64)],
    /// The jump whose sides are still to be checked, seconds: a swap may
    /// still come at it.
    pub pending: Option<f64>,
    /// Whether the watch has been heard: until it is, the beat rate is
    /// guessed again from each chunk, so `bph` may change.
    pub heard: bool,
    /// The amplitude windows found so far, `(chunk, windows)` in any
    /// order, each still to be swapped by the `swaps` made after its chunk
    /// ([`swap_found`]); every window starting before `windows_to_s` is
    /// among them.
    pub windows: &'a [(usize, Vec<AmplitudeWindow>)],
    pub windows_to_s: f64,
    pub clipped_beats: &'a [f64],
    pub clipped_samples: usize,
    pub jumps: &'a [f64],
    pub sided: &'a [f64],
    /// [`BeatLog::lock_template_kept`] so far.
    pub lock_template_kept: bool,
    /// [`BeatLog::rate_guessed`] so far: on Auto, no window has locked on
    /// at `bph` yet. It turns false once one does.
    pub rate_guessed: bool,
}

/// [`analyze_fed`], with `seen` shown each chunk once it is analysed, in
/// order (#1514): a take kept as its analysis while it is recorded reads
/// its beats as they come.
pub(crate) fn analyze_fed_seen(
    sample_rate: u32,
    cfg: &StreamConfig,
    threads: usize,
    feed: impl FnOnce(&mut dyn FnMut(&[f32]) -> bool) -> Result<(), AudioError> + Send,
    progress: impl FnMut(f64),
    seen: impl FnMut(Seen),
    how: Listened,
) -> Result<BeatLog, AudioError> {
    let fs = sample_rate as f64;
    let from = (State::new(sample_rate, cfg), Cutter::new(fs, cfg));
    let (st, total) = read_fed(from, threads, feed, progress, seen, how)?;
    Ok(st.finish(sample_rate, total))
}

/// [`analyze_fed_seen`] from `from`: the state and the cutter as the
/// chunks analysed so far left them, the sound `feed` passes running on
/// from the cutter's end (from the start for a new read; after the first
/// chunk for a read resumed, [`resume`]). The state once every chunk is
/// analysed, and the samples read in all.
fn read_fed(
    (mut st, cutter): (State, Cutter),
    threads: usize,
    feed: impl FnOnce(&mut dyn FnMut(&[f32]) -> bool) -> Result<(), AudioError> + Send,
    mut progress: impl FnMut(f64),
    mut seen: impl FnMut(Seen),
    how: Listened,
) -> Result<(State, usize), AudioError> {
    use std::sync::mpsc::sync_channel;
    let threads = threads.max(1);
    let fs = st.fs;
    let cfg = &st.cfg.clone();
    let env_cfg = &cfg.analysis.envelope;
    let first = st.chunks;
    let queued = QUEUED_PER_THREAD * threads;
    let (cut_tx, cut_rx) = sync_channel::<(usize, Prepared)>(queued);
    let (done_tx, done_rx) = sync_channel::<(usize, Prepared)>(queued);
    // Owned by the preparing threads alone: once they have all stopped
    // (the analysis panicked, or every one of them did), the cutter's
    // sends fail and it stops, so nothing waits on it.
    let cut_rx = std::sync::Arc::new(std::sync::Mutex::new(cut_rx));
    // Chunks analysed in order, waiting for their amplitude windows to be
    // found, and the windows found, in any order.
    let (job_tx, job_rx) = sync_channel::<(AmpJob, Prepared)>(queued);
    let job_rx = std::sync::Arc::new(std::sync::Mutex::new(job_rx));
    let (wins_tx, wins_rx) = std::sync::mpsc::channel();
    let total = std::thread::scope(|sc| {
        let cutter = sc.spawn(move || cut((cutter, first), feed, cut_tx));
        for rx in std::iter::repeat_n(cut_rx, threads) {
            let tx = done_tx.clone();
            sc.spawn(move || prepare_all(&rx, &tx, fs, env_cfg));
        }
        drop(done_tx);
        for rx in std::iter::repeat_n(job_rx, threads) {
            let tx = wins_tx.clone();
            sc.spawn(move || amplitude_all(&rx, &tx, fs, cfg));
        }
        drop(wins_tx);
        in_order(
            &mut st,
            (done_rx, &wins_rx),
            &job_tx,
            &mut progress,
            &mut seen,
            &how,
        );
        drop(job_tx);
        cutter.join().expect("the cutting thread panicked")
    })?;
    let wins: Vec<Found> = wins_rx.into_iter().collect();
    st.first.windows_found(&st.found, &wins);
    st.put_amplitude_together(wins);
    progress(total as f64 / fs);
    Ok((st, total))
}

/// A chunk's amplitude windows, found: its number, and them.
type Found = (usize, Vec<AmplitudeWindow>);

/// A queue several threads take from, each item once.
type Shared<T> = std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<T>>>;

/// [`analyze_fed`]'s first stage: the sound `feed` passes, cut by `c`
/// into chunks and sent, numbered on from `n`, to `tx` until nothing more
/// is wanted; with the samples read.
fn cut(
    (mut c, mut n): (Cutter, usize),
    feed: impl FnOnce(&mut dyn FnMut(&[f32]) -> bool) -> Result<(), AudioError>,
    tx: std::sync::mpsc::SyncSender<(usize, Prepared)>,
) -> Result<usize, AudioError> {
    // False once nothing more is wanted.
    let wanted = std::cell::Cell::new(true);
    let mut send = |p: Prepared| {
        if wanted.get() && tx.send((n, p)).is_err() {
            wanted.set(false);
        }
        n += 1;
    };
    feed(&mut |block| {
        if wanted.get() {
            c.push(block, &mut send);
        }
        wanted.get()
    })?;
    Ok(c.finish(&mut send))
}

/// [`analyze_fed`]'s second stage, on one of its threads: prepare chunks
/// from `rx` and send them to `tx` until either is closed.
fn prepare_all(
    rx: &Shared<(usize, Prepared)>,
    tx: &std::sync::mpsc::SyncSender<(usize, Prepared)>,
    fs: f64,
    cfg: &crate::dsp::EnvelopeConfig,
) {
    loop {
        let next = rx.lock().expect("a preparing thread panicked").recv();
        let Ok((i, mut c)) = next else { break };
        c.prepare(fs, cfg);
        if tx.send((i, c)).is_err() {
            break;
        }
    }
}

/// The amplitude windows of each chunk from `rx`, sent to `tx` with the
/// chunk's number, on one of [`analyze_fed`]'s threads, until either is
/// closed.
fn amplitude_all(
    rx: &Shared<(AmpJob, Prepared)>,
    tx: &std::sync::mpsc::Sender<(usize, Vec<AmplitudeWindow>)>,
    fs: f64,
    cfg: &StreamConfig,
) {
    loop {
        let next = rx.lock().expect("an amplitude thread panicked").recv();
        let Ok((job, c)) = next else { break };
        if tx
            .send((job.chunk, job.run(&c.env, fs, &cfg.analysis)))
            .is_err()
        {
            break;
        }
    }
}

/// [`analyze_fed`]'s third stage: the prepared chunks from `rx`, analysed
/// in the order cut whatever order they come in, each chunk's amplitude
/// job sent to `jobs` and the windows found taken from `wins` as they
/// come, and `progress` told each chunk's end but the last. `in_step`
/// waits for each chunk's windows before the next chunk is shown, so
/// what `seen` is shown never depends on how fast the amplitude threads
/// run: a test's schedule, never a recording's (#1938).
fn in_order(
    st: &mut State,
    (rx, wins): (
        std::sync::mpsc::Receiver<(usize, Prepared)>,
        &std::sync::mpsc::Receiver<Found>,
    ),
    jobs: &std::sync::mpsc::SyncSender<(AmpJob, Prepared)>,
    progress: &mut impl FnMut(f64),
    seen: &mut impl FnMut(Seen),
    how: &Listened,
) {
    let mut ready = std::collections::BTreeMap::new();
    let mut next = st.chunks;
    for (i, c) in rx {
        ready.insert(i, c);
        while let Some(c) = ready.remove(&next) {
            st.held = how.held.at(c.x0 + c.x.len());
            let job = st.chunk(&c);
            next += 1;
            st.keep_first(c.core_b);
            while let Ok(found) = wins.try_recv() {
                st.windows_found(found);
            }
            seen(Seen {
                x: &c.x,
                raw: c.raw.as_deref().unwrap_or(&c.x),
                x0: c.x0,
                core_a: c.core_a,
                beats: &st.beats,
                bph: st.bph,
                swaps: &st.swaps,
                pending: st.sides.pending_since(),
                heard: st.template.is_some(),
                windows: &st.found,
                windows_to_s: st.amp_found_to_s,
                clipped_beats: &st.clipped_beats,
                clipped_samples: st.clipped_samples,
                jumps: &st.jumps,
                sided: st.sides.sided(),
                lock_template_kept: st.lock_template_kept,
                rate_guessed: st.rate_guessed(),
            });
            // The last chunk's end is reported once, by the caller.
            if c.core_b.is_finite() {
                progress(c.core_b);
            }
            // Stops when the amplitude threads have (one panicked).
            if job.is_some_and(|job| jobs.send((job, c)).is_err()) {
                return;
            }
            while how.in_step && !st.amp_out.is_empty() {
                let Ok(found) = wins.recv() else { return };
                st.windows_found(found);
            }
        }
    }
}

/// One chunk of the recording with what its sound alone gives: its
/// envelope and its clipped samples. Chunks are prepared several at a
/// time, each on a thread of its own, and analysed in order after
/// ([`State::chunk`]).
struct Prepared {
    /// The chunk's sound, margins included, starting at sample `x0`.
    x: Vec<f32>,
    x0: usize,
    /// Its own stretch, seconds.
    core_a: f64,
    core_b: f64,
    env: Vec<f32>,
    /// Indices into `x` of its clipped samples.
    clipped: Vec<usize>,
    /// The listed breaks in its own stretch, seconds.
    breaks: Vec<f64>,
    /// The same stretch as it came, where `x` was filtered
    /// ([`AnalysisConfig::usb_whine`]): clipping is judged on it.
    raw: Option<Vec<f32>>,
}

impl Prepared {
    fn prepare(&mut self, fs: f64, cfg: &crate::dsp::EnvelopeConfig) {
        // A preparing thread's panic, for the test that it comes out of
        // the reading.
        #[cfg(test)]
        assert!(
            !self.x.first().is_some_and(|v| v.is_nan()),
            "test: a chunk failed"
        );
        self.env = envelope(&self.x, fs, cfg);
        let as_came = self.raw.as_deref().unwrap_or(&self.x);
        self.clipped = crate::diagnose::clipped_indices(as_came, crate::analysis::CLIP_LEVEL);
    }
}

/// Cuts sound passed in blocks of any size into chunks on a fixed grid:
/// each chunk's own stretch with a margin on either side.
struct Cutter {
    fs: f64,
    core: usize,
    margin: usize,
    /// `buf` holds samples from absolute index `buf0`; the next chunk's own
    /// stretch starts at `next`.
    buf: Vec<f32>,
    buf0: usize,
    next: usize,
    total: usize,
    /// The listed breaks from `next` on, samples.
    breaks: Vec<usize>,
    /// The filter `buf` was run through from the first sample, and `buf`
    /// as it came, while one is set ([`AnalysisConfig::usb_whine`]): the
    /// engine's one intake, ahead of every chunk (Norm on #3015).
    whine: Option<(crate::whine::Canceller, Vec<f32>)>,
    /// Sound waiting for the filter until there is `ahead` of it, samples,
    /// so that its blocks are searched side by side
    /// ([`crate::whine::Canceller::look_ahead`], #4693); 0 where sound is
    /// read as it comes in, and none waits.
    waiting: Vec<f32>,
    ahead: usize,
}

impl Cutter {
    fn new(fs: f64, cfg: &StreamConfig) -> Self {
        Cutter {
            fs,
            core: (cfg.chunk_s * fs).round() as usize,
            margin: (cfg.margin_s * fs).round() as usize,
            buf: Vec::new(),
            buf0: 0,
            next: 0,
            total: 0,
            breaks: Vec::new(),
            whine: (cfg.analysis.usb_whine.canceller(fs)).map(|n| (n, Vec::new())),
            waiting: Vec::new(),
            ahead: 0,
        }
    }

    fn chunk(&self, from: usize, to: usize, core_b: f64) -> Prepared {
        Prepared {
            x: self.buf[from - self.buf0..to - self.buf0].to_vec(),
            x0: from,
            core_a: self.next as f64 / self.fs,
            core_b,
            env: Vec::new(),
            clipped: Vec::new(),
            breaks: (self.breaks.iter().map(|&c| c as f64 / self.fs))
                .filter(|&c| c < core_b)
                .collect(),
            raw: (self.whine.as_ref())
                .map(|(_, raw)| raw[from - self.buf0..to - self.buf0].to_vec()),
        }
    }

    fn push(&mut self, block: &[f32], out: &mut impl FnMut(Prepared)) {
        if self.ahead == 0 || self.whine.is_none() {
            return self.take(block, out);
        }
        self.waiting.extend_from_slice(block);
        if block.is_empty() || self.waiting.len() >= self.ahead {
            self.take_waiting(out);
        }
        if block.is_empty() {
            self.take(block, out);
        }
    }

    /// The sound waiting, filtered and cut.
    fn take_waiting(&mut self, out: &mut impl FnMut(Prepared)) {
        let waiting = std::mem::take(&mut self.waiting);
        if let Some((c, _)) = &mut self.whine {
            c.look_ahead(&waiting);
        }
        for b in waiting.chunks(1 << 16) {
            self.take(b, out);
        }
    }

    /// [`Cutter::push`], `block` filtered at once.
    fn take(&mut self, block: &[f32], out: &mut impl FnMut(Prepared)) {
        if block.is_empty() {
            // A listed break ([`feed_parts`]).
            self.breaks.push(self.total);
            if let Some((c, _)) = &mut self.whine {
                c.cut_here();
            }
            return;
        }
        let (core, margin) = (self.core, self.margin);
        match &mut self.whine {
            Some((notches, raw)) => {
                raw.extend_from_slice(block);
                self.buf.extend(notches.filtered(block));
            }
            None => self.buf.extend_from_slice(block),
        }
        self.total += block.len();
        while self.buf0 + self.buf.len() >= self.next + core + margin {
            let from = self.next.saturating_sub(margin);
            out(self.chunk(
                from,
                self.next + core + margin,
                (self.next + core) as f64 / self.fs,
            ));
            self.next += core;
            self.breaks.retain(|&c| c >= self.next);
            let keep_from = self.next.saturating_sub(margin);
            self.buf.drain(..keep_from - self.buf0);
            if let Some((_, raw)) = &mut self.whine {
                raw.drain(..keep_from - self.buf0);
            }
            self.buf0 = keep_from;
        }
    }

    /// The last chunk, if any sound is left, running to the end; the
    /// samples read in all.
    fn finish(mut self, out: &mut impl FnMut(Prepared)) -> usize {
        self.take_waiting(out);
        if self.total > self.next {
            let from = self.next.saturating_sub(self.margin);
            out(self.chunk(from, self.buf0 + self.buf.len(), f64::INFINITY));
        }
        self.total
    }
}

impl State {
    fn new(sample_rate: u32, cfg: &StreamConfig) -> Self {
        State {
            fs: sample_rate as f64,
            cfg: cfg.clone(),
            template: None,
            lock_try: None,
            held: None,
            lock_template_kept: false,
            locks: LockWatch::default(),
            level: None,
            line: None,
            sides: beats::SideCheck::default(),
            listed: Default::default(),
            jumps: Vec::new(),
            bph: (cfg.analysis.bph)
                .or(cfg.analysis.bph_heard_longest)
                .unwrap_or(0),
            beats: Vec::new(),
            amp: Vec::new(),
            next_amp_s: 0.0,
            chunks: 0,
            swaps: Vec::new(),
            found: Vec::new(),
            amp_out: Default::default(),
            amp_back: Default::default(),
            amp_found_to_s: 0.0,
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            snippets: Default::default(),
            sound_answers: Default::default(),
            first: Default::default(),
        }
    }

    /// [`BeatLog::rate_guessed`] as far as the chunks analysed reach.
    fn rate_guessed(&self) -> bool {
        self.cfg.analysis.bph.is_none() && !self.locks.heard(self.bph)
    }

    /// The log of a recording of `total` samples, every chunk analysed.
    fn finish(mut self, sample_rate: u32, total: usize) -> BeatLog {
        self.answer_to(crate::take_length::length_s(total as u64, sample_rate));
        let rate_guessed = self.rate_guessed();
        BeatLog {
            sample_rate,
            duration_s: crate::take_length::length_s(total as u64, sample_rate),
            bph: self.bph,
            lift_deg: self.cfg.analysis.amplitude.lift_deg,
            escapement: self.cfg.analysis.amplitude.escapement,
            beats: self.beats,
            amplitude_windows: {
                let mut amp = self.amp;
                let w = self.cfg.analysis.amplitude_window_s;
                amplitude::withhold_faint_by_chunk(&mut amp, |s| amplitude_chunk_of(s, w));
                amplitude::reject_side_outliers(
                    &mut amp,
                    amplitude::OUTLIER_SPAN_S,
                    self.cfg.analysis.amplitude.escapement,
                );
                amp
            },
            clipped_beats: self.clipped_beats,
            clipped_samples: self.clipped_samples,
            by_count: crate::breaks::by_count(self.jumps.iter().copied(), self.sides.sided()),
            jumps: self.jumps,
            sided: self.sides.sided().to_vec(),
            snippets: self.snippets.into_items(),
            sound_answers: self.sound_answers.into_answers(),
            lock_template_kept: self.lock_template_kept,
            rate_guessed,
            other_rates: Vec::new(),
        }
    }
}

/// Beat `b`'s envelope window on the short template
/// ([`crate::profile::snippet`]), times from the start of `env`: the
/// window the beat sound sample and the side check keep.
fn beat_window<'a>(env: &'a [f32], fs: f64, b: &Beat) -> Option<&'a [f32]> {
    profile::snippet(env, fs, b.time, crate::amplitude::UnlockWindow::SHORT)
}

/// Beat `b`'s window `w` as the beat sound is judged from it: only a beat
/// the track took as good, slid or not ([`Beat::is_tracked`]), with
/// whether it is a Tick (an even beat).
/// The one choice for the take's beat sound sample and the first chunk's
/// watch test ([`watch_heard_in`]).
fn sound_snippet<'a>(b: &Beat, w: &'a [f32]) -> Option<(bool, &'a [f32])> {
    b.is_tracked().then_some((b.index.rem_euclid(2) == 0, w))
}

/// Whether the first stretch's `beats` (times from the start of `env`)
/// are a watch's, as every reading judges a stretch: by their timing
/// scatter (`jitter_us`) and, where that is in doubt
/// ([`crate::measure::beat_sound_needed`]), by their averaged sound
/// ([`crate::measure::no_watch_reason`]). The stretch holds whole scatter
/// windows wherever it has a scatter, so its regularity is assessed.
fn watch_heard_in(
    env: &[f32],
    fs: f64,
    bph: u32,
    beats: &[Beat],
    jitter_us: Option<f64>,
    cfg: &crate::amplitude::AmplitudeConfig,
) -> bool {
    let sound = || {
        let snips: Vec<(bool, &[f32])> = beats
            .iter()
            .filter_map(|b| sound_snippet(b, beat_window(env, fs, b)?))
            .collect();
        crate::measure::beat_sound_found(snips, fs, bph, cfg)
    };
    let sound = crate::measure::beat_sound_needed(jitter_us, bph, true)
        .then(sound)
        .flatten();
    crate::measure::no_watch_reason(jitter_us, (bph, false), true, sound).is_none()
}

/// The template live locks on with, from the envelope `env` of the chunk
/// a watch is first heard in at `bph`: the beats of its first
/// [`crate::live::LiveConfig`] window from where its sound starts, when
/// that holds enough of them ([`LOCK_BEATS`]). None where it doesn't.
fn lock_template(env: &[f32], fs: f64, bph: u32, escapement: Escapement) -> Option<Template> {
    let from = beats::sound_onset(env, fs)?;
    let window = crate::live::LiveConfig::default().window_s;
    let to = (from + (window * fs).ceil() as usize).min(env.len());
    let d = crate::templates::detect_for(&env[from..to], fs, bph, escapement);
    (d.beats.len() >= LOCK_BEATS).then_some(d.template)
}

/// The fewest beats a short window holds for live to lock on with them.
pub(crate) const LOCK_BEATS: usize = 8;

/// Live's passes over sound held from sample `from` (#2548, #2448): the
/// one pass grid every reader that follows listening's lock through a
/// file uses ([`LockWatch`], [`rate_locked_in`]).
struct Passes {
    /// A pass's window of sound, and the step between passes, samples
    /// ([`crate::live::LiveConfig`] `window_s` and `update_s`).
    win: usize,
    step: usize,
    min_snr: f32,
}

impl Passes {
    fn live(fs: f64) -> Self {
        let live = crate::live::LiveConfig::default();
        Passes {
            win: (live.window_s * fs).ceil() as usize,
            step: (live.update_s * fs).round().max(1.0) as usize,
            min_snr: live.min_snr,
        }
    }

    /// The ends of the passes after sample `after`, up to `to`, each with
    /// [`crate::live::PASS_SOUND_SHARE`] of a window of the sound held
    /// from `from` behind it. Live's passes end a sample after each
    /// `update_s`: its first pass comes with the first sample, and each
    /// next one `update_s` after the last.
    fn ends(&self, from: usize, after: usize, to: usize) -> Vec<usize> {
        let first = 1 + after.div_ceil(self.step) * self.step;
        (first..=to)
            .step_by(self.step)
            .filter(|&t| {
                (t - self.start(from, t)) as f64 >= crate::live::PASS_SOUND_SHARE * self.win as f64
            })
            .collect()
    }

    /// Where the window of the pass ending at sample `t` starts, in the
    /// sound held from `from`.
    fn start(&self, from: usize, t: usize) -> usize {
        t.saturating_sub(self.win).max(from)
    }

    /// The rate the pass ending at `t` locks on to in `sound`, held from
    /// sample `from` ([`crate::live::lock_rate_in`]).
    fn lock(
        &self,
        sound: &[f32],
        from: usize,
        t: usize,
        fs: f64,
        a: &AnalysisConfig,
    ) -> Option<u32> {
        let start = self.start(from, t);
        // With the sound before the window that tells a silence's tail,
        // as live's pass reads it.
        let lead = (start - from).min(crate::live::silence_run(fs));
        let x = &sound[start - lead - from..t - from];
        crate::live::lock_rate_in(x, t - start, fs, a, self.min_snr)
    }

    /// The peaks live's quiet pass ending at `t` keeps, in `sound` held
    /// from sample `from`: its window's beats at `rate`, from `after`
    /// (the last pass's end) or a quarter second into the window, to `to`,
    /// seconds ([`crate::live::LiveAnalyzer`]'s pass).
    #[allow(clippy::too_many_arguments)]
    fn quiet_peaks(
        &self,
        sound: &[f32],
        from: usize,
        t: usize,
        fs: f64,
        a: &AnalysisConfig,
        rate: u32,
        (after, to): (f64, f64),
    ) -> Vec<Beat> {
        let start = self.start(from, t);
        let x = &sound[start - from..t - from];
        let off = start as f64 / fs;
        let env = envelope(x, fs, &a.envelope);
        let d = crate::templates::detect_for(&env, fs, rate, a.amplitude.escapement);
        let (lo, _) = crate::live::pass_span(after, off, to, rate);
        (d.beats.into_iter())
            .map(|b| Beat {
                time: b.time + off,
                ..b
            })
            .filter(|b| b.time >= lo && b.time < to)
            .collect()
    }
}

/// Listening's lock, followed through a file's sound on Auto as live
/// would follow it (Norm on #2548): a pass every
/// [`crate::live::LiveConfig`] `update_s` from the first sample, each on the
/// `window_s` of sound before it once it has most of one, as live's
/// passes are. Looked for until a window locks at the rate read at.
#[derive(Clone, Debug, Default)]
struct LockWatch {
    /// The rates passes locked on to, in the order found, each with the
    /// sample its pass ended at: by the signal figure, then by the timing.
    rates: Vec<(usize, u32)>,
    /// The window's worth of sound before `tail_end`, and the sound before it
    /// that tells a silence's tail (`Passes::lock`), the sample the last
    /// chunk listened to ended at, for the windows that reach back into it.
    tail: Vec<f32>,
    tail_end: usize,
    /// The peaks live's quiet passes would keep, seconds, the newest
    /// [`crate::live::FINDING_S`] of them, for the timing to judge
    /// ([`crate::live::timing_hears_peaks`], Norm 72 on #2584).
    peaks: Vec<Beat>,
    /// Where the last pass settled to, seconds, and the step
    /// (`live::by_timing::timing_step`) the rate was last guessed over the
    /// held sound in, with that rate ([`crate::live::held_guess`]).
    last_to: Option<f64>,
    guess: crate::live::HeldGuess,
    /// The sample the sound a pass's rate is guessed over starts from at
    /// the earliest: the end of the last mask a pass reached into.
    since: usize,
    /// Following every pass ([`rate_locked_in`]): the rate the passes last
    /// locked on to, by the signal figure or by the timing, and the passes
    /// since that heard nothing. The next passes read their quiet peaks at
    /// it, not at the rate guessed, as live stays locked on at it until
    /// [`crate::live::QUIET_LET_GO_S`] of passes hear nothing.
    locked: Option<u32>,
    quiet: usize,
    /// The passes read at once over the cores: twice their number where
    /// none is set. The result is the same whatever it is.
    batch: Option<usize>,
}

/// Whether listening on Auto locks on at `bph` anywhere in `samples`, as
/// [`LockWatch`] follows it through a file read in chunks: the rate is
/// heard there, though too little of the watch may be heard yet to judge
/// it (Norm on #2548). Looks until the first window that locks at `bph`.
pub(crate) fn lock_heard_in(samples: &[f32], fs: f64, bph: u32, a: &AnalysisConfig) -> bool {
    let mut w = LockWatch::default();
    w.listen(samples, 0, f64::INFINITY, fs, bph, a);
    w.heard(bph)
}

/// Samples `from` to `to` of the take `paths` (its files read as one
/// recording) as its beats are read from them: through `usb_whine` from
/// the take's first sample, starting again at each listed break
/// ([`feed_parts`], #3015), so a stretch is the sound every other reading
/// of the take hears. Fewer where the take ends first. With the filter
/// off, a file before the stretch whose header gives its length is
/// skipped unread. The one reading behind [`rate_locked_in`] and
/// `session`'s shape excerpt.
pub fn heard_span(
    paths: &[&Path],
    (from, to): (usize, usize),
    usb_whine: crate::whine::UsbWhine,
) -> Result<Vec<f32>, AudioError> {
    let mut sound = Vec::with_capacity(to.saturating_sub(from));
    feed_spans(
        paths,
        &[(from, to)],
        (usb_whine, &[]),
        &|| true,
        &mut |_, b| sound.extend_from_slice(b),
    )?;
    Ok(sound)
}

/// The stretches `spans` (samples, start and end, in time order) of the
/// take `paths` as [`heard_span`] gives one, all in one pass: `take` is
/// given each block with the number of its stretch, a block in two
/// stretches once for each. With the filter on, each stretch is filtered
/// from the last of `states` before it, the filter's own on its way through
/// the take ([`Canceller::keep_states`]), or from the take's first sample.
/// A file nothing is wanted of whose header gives its length is skipped
/// unread. An error once `going` says no.
pub(crate) fn feed_spans(
    paths: &[&Path],
    spans: &[(usize, usize)],
    (usb_whine, states): (crate::whine::UsbWhine, &[Canceller]),
    going: &(dyn Fn() -> bool + Sync),
    take: &mut dyn FnMut(usize, &[f32]),
) -> Result<(), AudioError> {
    let told = || match going() {
        true => Ok(()),
        false => Err(AudioError::Unsupported("the reading was stopped".into())),
    };
    told()?;
    let (Some(first), Some(end)) = (paths.first(), spans.iter().map(|s| s.1).max()) else {
        return Ok(());
    };
    let mut pos = 0usize;
    let mut give = |b: &[f32], pos: &mut usize| {
        for (i, &(from, to)) in spans.iter().enumerate() {
            let (lo, hi) = (from.max(*pos), to.min(*pos + b.len()));
            if lo < hi {
                take(i, &b[lo - *pos..hi - *pos]);
            }
        }
        *pos += b.len();
        *pos < end && going()
    };
    let fs = f64::from(audio::info(first)?.sample_rate);
    let Some(whine) = usb_whine.canceller(fs) else {
        for path in paths {
            if pos >= end {
                break;
            }
            let reached = |n: usize| spans.iter().any(|s| s.0 < pos + n && s.1 > pos);
            if let Some(n) = audio::info(path)?
                .frames
                .map(|n| n as usize)
                .filter(|&n| !reached(n))
            {
                pos += n;
                continue;
            }
            audio::stream_while(path, 1 << 16, |b| give(b, &mut pos))?;
            told()?;
        }
        return Ok(());
    };
    // What to filter: from each state to the end of the last stretch
    // reached from it, one after another.
    let mut runs: Vec<(Canceller, usize)> = Vec::new();
    let mut spans = spans.to_vec();
    spans.sort_unstable();
    for (from, to) in spans {
        let before = states[..states.partition_point(|s| s.at() <= from)].last();
        match (runs.last_mut(), before) {
            // Filtered already up to there or past it.
            (Some(last), before) if before.is_none_or(|s| s.at() <= last.1) => {
                last.1 = last.1.max(to);
            }
            (_, before) => runs.push((before.unwrap_or(&whine).clone(), to)),
        }
    }
    let starts: Vec<(usize, usize)> = runs.iter().map(|r| (r.0.at(), r.1)).collect();
    let reached = |file: std::ops::Range<usize>| {
        (starts.iter()).any(|&(from, to)| from < file.end && to > file.start)
    };
    let mut runs = runs.into_iter().peekable();
    feed_reached(paths, &reached, &mut |mut at, mut b| loop {
        while runs.next_if(|r| r.1 <= at).is_some() {}
        let Some((whine, to)) = runs.peek_mut() else {
            return false;
        };
        if at < whine.at() {
            // Not yet: its own state comes at `whine.at()`.
            let skip = b.len().min(whine.at() - at);
            (at, b) = (at + skip, &b[skip..]);
            if b.is_empty() {
                return true;
            }
        }
        if b.is_empty() {
            whine.cut_here();
            return true;
        }
        let (now, later) = b.split_at(b.len().min(*to - at));
        pos = at;
        if !give(&whine.filtered(now), &mut pos) {
            return false;
        }
        (at, b) = (at + now.len(), later);
        if b.is_empty() {
            return true;
        }
    })?;
    told()
}

/// Samples `span` of a recording at `sample_rate` Hz read with `cfg` as a
/// recording of its own, timed from its start: its sound from `feed`,
/// already through the USB whine filter.
pub(crate) fn analyze_span(
    feed: crate::other_rate::Feed,
    span: (usize, usize),
    sample_rate: u32,
    cfg: &StreamConfig,
) -> Result<BeatLog, AudioError> {
    let mut cfg = cfg.clone();
    cfg.analysis.usb_whine = Default::default();
    let fed = |push: &mut dyn FnMut(&[f32]) -> bool| {
        feed(&[span], &mut |_, b| {
            push(b);
        })
    };
    analyze_fed(sample_rate, &cfg, prepare_threads(), fed, |_| {})
}

/// The beat rate listening on Auto locks on to most often over audio
/// seconds `from_s` to `to_s` of the recording `files` (its segments, read
/// one after another), as [`LockWatch`] follows live's lock: a pass every
/// [`crate::live::LiveConfig`] `update_s` from the recording's first
/// sample, each on the `window_s` of sound before it within the stretch,
/// once it has [`crate::live::PASS_SOUND_SHARE`] of one ([`Passes`]), and
/// none whose window reaches into a stretch `masked`. None where no pass
/// locks. A take's position read at its
/// test's rate names with it the rate its stretch was heard at instead
/// (Norm on #2448).
pub fn rate_locked_in(
    files: &[impl AsRef<Path>],
    (from_s, to_s): (f64, f64),
    masked: &[(f64, f64)],
    a: &AnalysisConfig,
) -> Result<Option<u32>, AudioError> {
    let Some(first) = files.first() else {
        return Ok(None);
    };
    let fs = audio::info(first.as_ref())?.sample_rate as f64;
    let at = |t: f64| (t.max(0.0) * fs).round() as usize;
    let from = at(from_s);
    let paths: Vec<&Path> = files.iter().map(|f| f.as_ref()).collect();
    let sound = heard_span(&paths, (from, at(to_s)), a.usb_whine)?;
    Ok(locked_in_sound((&sound, from), fs, masked, a).map(|(bph, _)| bph))
}

/// [`rate_locked_in`] of the sound held from sample `from` of its
/// recording at `fs` Hz, with the sample the window of the first pass that
/// locked at it starts at.
pub(crate) fn locked_in_sound(
    (sound, from): (&[f32], usize),
    fs: f64,
    masked: &[(f64, f64)],
    a: &AnalysisConfig,
) -> Option<(u32, usize)> {
    let at = |t: f64| (t.max(0.0) * fs).round() as usize;
    let to = from + sound.len();
    let passes = Passes::live(fs);
    // Live's passes, run by run between those whose window reaches into
    // a mask: each run follows the lock as live does, by the signal figure
    // or by the timing (#2712), and none judges peaks across a mask.
    let mut w = LockWatch::default();
    let mut run = Vec::new();
    for t in passes.ends(from, from, to) {
        let start = passes.start(from, t);
        let into = masked
            .iter()
            .filter(|&&(m0, m1)| at(m0) < t && start < at(m1));
        let Some(since) = into.map(|&(_, m1)| at(m1)).max() else {
            run.push(t);
            continue;
        };
        w.follow(&passes, &run, (sound, from), fs, a, None);
        run.clear();
        w.restart(since);
    }
    w.follow(&passes, &run, (sound, from), fs, a, None);
    let bph = w.most_often()?;
    let first = w.rates.iter().find(|r| r.1 == bph)?.0;
    Some((bph, passes.start(from, first)))
}

/// The rate a take's entry was heard at instead of the take's `bph`
/// (Norm on #2448): only for a test's position, one of the take's
/// `entries` where it has several, read from its sound (`sound`), with
/// no watch heard at the take's rate (`watch_heard` false); then the
/// rate listening on Auto locks on to in its sound, where that sound read
/// at it hears a watch (`locked`, asked only then), and it isn't `bph`.
pub(crate) fn rate_heard_instead(
    entries: usize,
    watch_heard: bool,
    sound: bool,
    bph: u32,
    locked: impl FnOnce() -> Option<u32>,
) -> Option<u32> {
    if entries < 2 || watch_heard || !sound {
        return None;
    }
    locked().filter(|&n| n != bph)
}

impl LockWatch {
    /// Whether a pass locked on at `bph`.
    fn heard(&self, bph: u32) -> bool {
        self.rates.iter().any(|&(_, r)| r == bph)
    }

    /// The rate passes locked on to most often, each pass counted once at
    /// the rate it locked on to first, and the first found of those.
    fn most_often(&self) -> Option<u32> {
        let mut counts: Vec<(u32, usize)> = Vec::new();
        let mut last = None;
        for &(t, r) in &self.rates {
            if last == Some(t) {
                continue;
            }
            last = Some(t);
            match counts.iter_mut().find(|c| c.0 == r) {
                Some(c) => c.1 += 1,
                None => counts.push((r, 1)),
            }
        }
        // `max_by_key` keeps the last of the most.
        let most = counts.iter().map(|c| c.1).max();
        counts.iter().find(|c| Some(c.1) == most).map(|c| c.0)
    }

    /// Listening starts again after a mask ending at sample `since`: no
    /// peak kept before it is judged with those after, and no rate is
    /// guessed over the sound before it.
    fn restart(&mut self, since: usize) {
        self.peaks.clear();
        (self.last_to, self.guess) = (None, Default::default());
        (self.since, self.locked, self.quiet) = (since, None, 0);
    }

    /// After a pass `update_s` on from the last: locked on at `heard`
    /// where it locked on or heard a watch, or else one pass quieter,
    /// letting the lock go after [`crate::live::QUIET_LET_GO_S`] of them
    /// as live's quiet passes do.
    fn hold(&mut self, heard: Option<u32>, update_s: f64) {
        if heard.is_some() {
            (self.locked, self.quiet) = (heard, 0);
            return;
        }
        self.quiet += 1;
        if self.quiet as f64 * update_s >= crate::live::QUIET_LET_GO_S {
            (self.locked, self.quiet) = (None, 0);
        }
    }

    /// The passes ending in a chunk's own stretch, up to `core_b` seconds,
    /// its sound `x` starting at sample `x0`, until one locks at `bph`.
    fn listen(&mut self, x: &[f32], x0: usize, core_b: f64, fs: f64, bph: u32, a: &AnalysisConfig) {
        if self.heard(bph) {
            return;
        }
        let passes = Passes::live(fs);
        // The sound from the tail's start, where it runs on into this
        // chunk, to the end of the chunk's own stretch.
        let x_end = x0 + x.len();
        let end = if core_b.is_finite() {
            ((core_b * fs).round() as usize).min(x_end)
        } else {
            x_end
        };
        let done = self.tail_end;
        let runs_on = !self.tail.is_empty() && (x0..=x_end).contains(&done);
        let (from, mut sound) = if runs_on {
            (done - self.tail.len(), std::mem::take(&mut self.tail))
        } else {
            self.restart(0);
            (x0, Vec::new())
        };
        let have = from + sound.len();
        if end > have {
            sound.extend_from_slice(&x[have - x0..end - x0]);
        }
        let to = from + sound.len();
        // Each pass once, ending after the last listened to.
        let ends = passes.ends(from, done.max(from), to);
        self.follow(&passes, &ends, (&sound, from), fs, a, Some(bph));
        let keep = sound.len().min(held_tail(fs, passes.win));
        self.tail = sound[sound.len() - keep..].to_vec();
        self.tail_end = to;
    }

    /// Live's passes ending at `ends` over `sound` held from sample
    /// `from`, in order: the rate each locks on to by the signal figure,
    /// and the one its quiet peaks are heard at by the timing (Norm 72 on
    /// #2584), noted in `rates`. Stops at the first pass that locks at
    /// `stop`, where one is given; it then asks only whether any pass
    /// locks at that rate, each pass's quiet peaks read at the rate
    /// guessed. With no `stop`, every pass, holding the lock as live does
    /// (`locked`): held there, a timing lock at twice a 13 dB watch's rate
    /// turned a file's read on Auto to a guessed rate (Trevor 224 on
    /// #2842), so a file's read keeps its first-lock question.
    fn follow(
        &mut self,
        passes: &Passes,
        ends: &[usize],
        (sound, from): (&[f32], usize),
        fs: f64,
        a: &AnalysisConfig,
        stop: Option<u32>,
    ) {
        // A few at a time over the cores, in order, so a watch heard at
        // once costs a few windows and noise heard nowhere is read at the
        // cores' pace.
        let cores = || 2 * std::thread::available_parallelism().map_or(1, |n| n.get());
        let batch = self.batch.unwrap_or_else(cores);
        'passes: for ends in ends.chunks(batch) {
            let quick = crate::cores::on_every_core(ends, |&t| passes.lock(sound, from, t, fs, a));
            // The quiet peaks only of the passes before one that locks at
            // `stop`: listening stops there, so a loud watch costs no more
            // than its quick lock.
            let upto = (quick.iter())
                .position(|&q| stop.is_some() && q == stop)
                .unwrap_or(ends.len());
            let guessed = self.guesses(&ends[..upto], sound, from, fs, a);
            // Read at the rate locked on to as the batch starts, where one is.
            let rates = guessed.iter().map(|&g| self.locked.unwrap_or(g));
            let mut jobs = Vec::with_capacity(upto);
            for (&t, rate) in ends.iter().zip(rates) {
                let (_, to) = crate::live::pass_span(0.0, 0.0, t as f64 / fs, rate);
                jobs.push((t, rate, self.last_to.unwrap_or(f64::NEG_INFINITY), to));
                self.last_to = Some(to);
            }
            let mut peaks = crate::cores::on_every_core(&jobs, |&(t, rate, after, to)| {
                passes.quiet_peaks(sound, from, t, fs, a, rate, (after, to))
            })
            .into_iter();
            for (i, quick) in quick.into_iter().enumerate() {
                if let Some(r) = quick {
                    self.rates.push((ends[i], r));
                    if Some(r) == stop {
                        break 'passes;
                    }
                }
                let (Some(mut peaks), Some(&(t, read_at, after, to))) = (peaks.next(), jobs.get(i))
                else {
                    continue;
                };
                // Following every pass, at the rate this pass locks on to,
                // or the one locked on to before it, taken or let go of
                // earlier in the batch.
                let held = if stop.is_none() {
                    quick.or(self.locked)
                } else {
                    None
                };
                let rate = held.unwrap_or(guessed[i]);
                if rate != read_at {
                    peaks = passes.quiet_peaks(sound, from, t, fs, a, rate, (after, to));
                }
                // Heard at `rate`, or at half of it where the peaks fill
                // one side's slots only (#2846).
                let heard = self.timing_heard(peaks, rate, to);
                if stop.is_none() {
                    self.hold(quick.or(heard), passes.step as f64 / fs);
                }
                if let Some(heard) = heard {
                    self.rates.push((t, heard));
                    if Some(heard) == stop {
                        break 'passes;
                    }
                }
            }
        }
    }
}

impl LockWatch {
    /// The rate each pass ending at `ends` reads its quiet peaks at on
    /// Auto: the one guessed over the held sound ([`crate::live::held_guess`])
    /// at the first pass in each step, as live's quiet passes guess it.
    fn guesses(
        &mut self,
        ends: &[usize],
        sound: &[f32],
        from: usize,
        fs: f64,
        a: &AnalysisConfig,
    ) -> Vec<u32> {
        let mut out = Vec::with_capacity(ends.len());
        // Live asks at its pass's end, which is the same quarter second
        // before the window's end at every standard rate.
        let slowest = beats::STANDARD_BPH[0];
        for &t in ends {
            let (_, to) = crate::live::pass_span(0.0, 0.0, t as f64 / fs, slowest);
            let held = &sound[..t - from];
            let since = self.since as f64 / fs;
            out.push(self.guess.at(to, || {
                crate::live::held_guess(held, from as u64, since, fs, a)
            }));
        }
        out
    }

    /// The rate the timing hears a watch at once a pass's `peaks`, read at
    /// `rate`, join those kept, judged over the last
    /// [`crate::measure::SHORT_SPAN_S`] to `to` seconds, as live judges
    /// its quiet passes ([`crate::live::timing_heard_rate`]): `rate`, or
    /// half of it where they fill one side's slots only (#2846). None
    /// where it hears none.
    fn timing_heard(&mut self, peaks: Vec<Beat>, rate: u32, to: f64) -> Option<u32> {
        self.peaks.extend(peaks);
        let keep_from = to - crate::live::FINDING_S;
        let drop = self.peaks.partition_point(|b| b.time < keep_from);
        self.peaks.drain(..drop);
        let judged_from = to - crate::measure::SHORT_SPAN_S;
        let lo = self.peaks.partition_point(|b| b.time < judged_from);
        let mut judged = self.peaks[lo..].to_vec();
        crate::live::number_peaks(&mut judged, rate);
        let holes = crate::clean::Cuts::none();
        crate::live::timing_heard_rate(&judged, rate, to, &holes)
    }
}

/// The beats of the first stretch a watch may be heard in, and the
/// template they give.
pub struct FirstBeats {
    /// The rate set, or else guessed from `env`.
    pub bph: u32,
    /// The beats found, times from the start of `env`.
    pub beats: Vec<Beat>,
    /// The beat templates, kept only when the beats are a watch's.
    pub template: Option<Template>,
    /// The level to carry on to the sound after ([`beats::detect_carried`]).
    pub level: Option<f32>,
    /// The watch's line the read left, times from the start of `env`
    /// ([`beats::Carried`]).
    pub(crate) line: Option<beats::Carried>,
}

/// The beat template as a file's reading builds it, from the envelope
/// `env` of its first chunk: looked at from where its sound starts, at
/// the rate set (`bph`) or a guessed one, and kept only once its beats
/// are a watch's (#476), judged as every reading judges a stretch
/// ([`crate::measure::no_watch_reason`]): the median timing scatter of
/// its `a.amplitude_window_s` windows, and, where that scatter is in doubt,
/// the beats' averaged sound. Stand noise after exact zeros scattered
/// 1.9% of a beat at a given 28,800 bph and passed on timing alone;
/// its template then read the watch after it, so no step onto the
/// watch was found and the lead was read in (#2189). Silence or noise
/// before the watch is placed sets neither the rate nor the beat's sound.
/// Live builds its template again this way once it has a chunk's sound
/// (#1327), so both read with the same template. None when `env` holds
/// no sound.
pub fn first_beats_in(
    env: &[f32],
    fs: f64,
    bph: Option<u32>,
    a: &AnalysisConfig,
) -> Option<FirstBeats> {
    let from = beats::sound_onset(env, fs)?;
    let bph = bph.unwrap_or_else(|| beats::guess_bph(env, fs));
    let d = crate::templates::detect_for(&env[from..], fs, bph, a.amplitude.escapement);
    let (b, t, level) = (d.beats, d.template, d.level);
    let shift = from as f64 / fs;
    let line = d.line.map(|l| l.shifted(shift));
    let beats: Vec<Beat> = b
        .into_iter()
        .map(|x| Beat {
            time: x.time + shift,
            ..x
        })
        .collect();
    let windows = crate::session::scatter_windows(
        &crate::clean::Cuts::new(None, &[], &[]),
        &beats,
        bph,
        0.0,
        env.len() as f64 / fs,
        a.amplitude_window_s,
    );
    let jitter_us = crate::session::scatter_jitter_us(&windows);
    let heard = watch_heard_in(env, fs, bph, &beats, jitter_us, &a.amplitude);
    Some(FirstBeats {
        bph,
        beats,
        template: heard.then_some(t),
        level: if heard { level } else { None },
        line: line.filter(|_| heard),
    })
}

/// The sound a file's read on live's passes holds from one chunk to the
/// next, samples: the [`crate::live::FINDING_S`] a lock by the timing
/// judges across chunks (Trevor 158 on #2696), and at least a window and
/// the sound before it that tells a silence's tail (#2780).
fn held_tail(fs: f64, win: usize) -> usize {
    ((crate::live::FINDING_S * fs).ceil() as usize).max(win + crate::live::silence_run(fs))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stretch is read to its own end and no further: a WAV cut short
    /// after it gives it, and one cut inside it is an error (#3777).
    #[test]
    fn a_stretch_is_given_from_a_wav_cut_short_after_it() {
        let path = std::env::temp_dir().join(format!("tg-cut-after-{}.wav", std::process::id()));
        let samples: Vec<f32> = (0..400_000).map(|i| (i % 100) as f32 / 200.0).collect();
        let sound = audio::Audio {
            samples,
            sample_rate: 48_000,
        };
        audio::write_wav(&path, &sound).unwrap();
        let whole = audio::load(&path).unwrap().samples;
        // The header still gives 400,000 samples; 300,000 are left.
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(44 + 2 * 300_000).unwrap();
        drop(file);
        let read = |span| heard_span(&[&path], span, crate::whine::UsbWhine::Off);
        assert!(read((100_000, 200_000)).unwrap() == whole[100_000..200_000]);
        assert!(read((250_000, 350_000)).is_err());
        std::fs::remove_file(&path).ok();
    }

    /// A watch heard through USB lines for `s` seconds, in two files from
    /// `edge_s` on, with a break listed at `break_s`: its folder, its sample
    /// rate and its files.
    fn whine_take(
        name: &str,
        (s, edge_s): (usize, usize),
        break_s: f64,
    ) -> (std::path::PathBuf, u32, [std::path::PathBuf; 2]) {
        use crate::synth::{generate, SynthConfig};
        let dir = std::env::temp_dir().join(format!("tg-whine-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let synth = SynthConfig {
            duration_s: s as f64,
            ..Default::default()
        };
        let mut audio = generate(&synth, |_| 270.0, |_| 0.0);
        let fs = audio.sample_rate as usize;
        for (i, v) in audio.samples.iter_mut().enumerate() {
            let t = std::f64::consts::TAU * i as f64 / fs as f64 * (1.0 + 20e-6);
            let lines = (4..=7).map(|k| 0.004 * (1000.0 * f64::from(k) * t).sin());
            *v += lines.sum::<f64>() as f32;
        }
        let (a, b) = audio.samples.split_at(edge_s * fs);
        let paths = [("audio-001.wav", a), ("audio-002.wav", b)].map(|(name, x)| {
            let part = audio::Audio {
                samples: x.to_vec(),
                sample_rate: audio.sample_rate,
            };
            audio::write_wav(&dir.join(name), &part).unwrap();
            dir.join(name)
        });
        let json = serde_json::json!({
            "sample_rate": fs,
            "segments": ["audio-001.wav", "audio-002.wav"],
            "breaks": [{"audio_s": break_s, "gap_s": 0.0}],
        });
        std::fs::write(dir.join("session.json"), json.to_string()).unwrap();
        (dir, audio.sample_rate, paths)
    }

    /// A reading stopped once all is read, by unwinding from its progress as
    /// a cancelled open does, stops the looks for another watch too: they
    /// end before they name the one there is (#4701).
    #[test]
    fn a_reading_stopped_during_the_looks_ends_them() {
        use crate::synth::{generate, SynthConfig};
        use crate::whine::UsbWhine;
        let watch = |bph, duration_s| {
            let synth = SynthConfig {
                bph,
                duration_s,
                ..Default::default()
            };
            generate(&synth, |_| 270.0, |_| 0.0)
        };
        let mut audio = watch(28_800, 60.0);
        audio.samples.extend(watch(21_600, 40.0).samples);
        let path = std::env::temp_dir().join(format!("tg-stop-looks-{}.wav", std::process::id()));
        audio::write_wav(&path, &audio).unwrap();
        for usb_whine in [UsbWhine::Off, UsbWhine::V2] {
            let mut cfg = StreamConfig::default();
            cfg.analysis.bph = Some(28_800);
            cfg.analysis.usb_whine = usb_whine;
            let whole = analyze_files(&[&path], &cfg, |_| {}).unwrap();
            assert_eq!(whole.other_rates.len(), 1, "{usb_whine:?}");
            let read = || {
                let fed =
                    |push: &mut dyn FnMut(&[f32]) -> bool| feed_parts(&[&path], push).map(|_| ());
                analyze_fed(audio.sample_rate, &cfg, 2, fed, |_| {}).unwrap()
            };
            let mut log = read();
            look_for_others(&mut log, &[&path], &cfg, &[], |_| {}).unwrap();
            assert!(format!("{log:?}") == format!("{whole:?}"), "the looks");
            let mut log = read();
            let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                // Not at the first telling: later ones must come too.
                let mut told = 0;
                look_for_others(&mut log, &[&path], &cfg, &[], |_| {
                    told += 1;
                    if told == 2 {
                        std::panic::resume_unwind(Box::new("stopped"));
                    }
                })
            }));
            assert!(stopped.is_err());
            assert!(log.other_rates.is_empty(), "{usb_whine:?}: looked on");
        }
        std::fs::remove_file(&path).ok();
    }

    /// A damaged file in a take read with the files decoded ahead is an
    /// error, not a take cut short (Vernon 425 on #4697).
    #[test]
    fn a_damaged_file_decoded_ahead_is_an_error() {
        let (dir, _, files) = whine_take("damaged", (10, 5), 0.0);
        let paths = files.each_ref().map(|p| p.as_path());
        let cfg = StreamConfig::default();
        assert!(analyze_files(&paths, &cfg, |_| {}).is_ok());
        let bytes = std::fs::read(paths[1]).unwrap();
        std::fs::write(paths[1], &bytes[..bytes.len() / 2]).unwrap();
        assert!(analyze_files(&paths, &cfg, |_| {}).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Stretches read from a filter state kept on the way hold the sound the
    /// whole take read from its first sample does, to the bit: at the start,
    /// in the middle, over a file join and a listed break, one in another,
    /// out of order and to the end. A file before the state is not read.
    #[test]
    fn stretches_read_from_a_kept_filter_state_hold_the_same_sound() {
        use crate::whine::UsbWhine;
        let (dir, sample_rate, files) = whine_take("states", (260, 130), 195.5);
        let paths = files.each_ref().map(|p| p.as_path());
        let fs = sample_rate as usize;
        let (tx, rx) = std::sync::mpsc::channel();
        let mut whole = UsbWhine::V2.canceller(sample_rate.into()).unwrap();
        whole.keep_states(tx);
        let mut all: Vec<f32> = Vec::new();
        feed_parts(&paths, &mut |b| {
            match b.is_empty() {
                true => whole.cut_here(),
                false => all.extend(whole.filtered(b)),
            }
            true
        })
        .unwrap();
        drop(whole);
        let states: Vec<Canceller> = rx.iter().collect();
        assert_eq!(states.len(), 5, "one a minute, the first at 0");
        let same = |spans: &[(usize, usize)]| {
            let mut got = vec![Vec::new(); spans.len()];
            feed_spans(
                &paths,
                spans,
                (UsbWhine::V2, &states),
                &|| true,
                &mut |i, b| got[i].extend_from_slice(b),
            )
            .unwrap();
            for (&(from, to), got) in spans.iter().zip(got) {
                assert!(got == all[from..to], "{from} to {to}");
            }
        };
        let end = all.len();
        same(&[(0, 5 * fs), (70 * fs, 75 * fs + 7)]);
        same(&[(128 * fs, 133 * fs), (194 * fs, 200 * fs), (199 * fs, end)]);
        same(&[(250 * fs, end), (65 * fs, 90 * fs), (70 * fs, 72 * fs)]);
        for s in &states {
            same(&[(s.at(), s.at() + 1)]);
            // Two in one decoded block, from two states.
            let before = s.at() - 9_000;
            same(&[(before, before + 4_000), (s.at() + 10, s.at() + 4_000)]);
        }
        same(&[(0, end)]);
        // From just after the listed break, and in the warm-up after it.
        let cut = (195.5 * fs as f64) as usize;
        same(&[(cut, cut + 3 * fs)]);
        same(&[(cut + fs / 2, cut + 3 * fs)]);
        // The first file's sound another's of its length: none is read from it.
        let blank = audio::Audio {
            samples: vec![0.5; 130 * fs],
            sample_rate,
        };
        audio::write_wav(paths[0], &blank).unwrap();
        same(&[(190 * fs, 210 * fs), (240 * fs, end)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A take's files read through the USB whine filter, the filter's
    /// blocks searched ahead side by side, read as the same sound with
    /// each block searched when it is whole, to the bit: over a file join
    /// and a listed break (#4693).
    #[test]
    fn files_read_through_the_whine_filter_ahead_read_the_same() {
        let (dir, sample_rate, paths) = whine_take("ahead", (90, 40), 57.3);
        let paths = paths.each_ref().map(|p| p.as_path());
        assert_eq!(crate::breaks::listed_cuts(&paths, 48_000).len(), 1);
        let mut cfg = StreamConfig::default();
        let read = |cfg: &StreamConfig| analyze_files(&paths, cfg, |_| {}).unwrap();
        let off = format!("{:?}", read(&cfg));
        cfg.analysis.usb_whine = crate::whine::UsbWhine::V2;
        let as_whole = analyze_fed(
            sample_rate,
            &cfg,
            2,
            |push| feed_parts(&paths, push).map(|_| ()),
            |_| {},
        )
        .unwrap();
        let ahead = format!("{:?}", read(&cfg));
        assert!(ahead == format!("{as_whole:?}"), "the same log");
        assert!(ahead != off, "the filter is on");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A clipped take read through the USB whine filter (#3015) counts
    /// the same clipped samples and clipped beats as read without it:
    /// clipping is judged on the sound as it came, not on the filtered
    /// sound the beats are read from (Norm on #3015, Q2 and Q5 f).
    #[test]
    fn the_whine_filter_leaves_clipping_as_the_sound_came() {
        use crate::synth::{generate, SynthConfig};
        let cfg = SynthConfig {
            duration_s: 30.0,
            bph: 28_800,
            ..Default::default()
        };
        let mut x = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
        for (i, v) in x.iter_mut().enumerate() {
            let whine = 0.01 * (2.0 * std::f64::consts::PI * 5000.0 * i as f64 / 48_000.0).sin();
            *v = (*v / peak * 1.3 + whine as f32).clamp(-1.0, 1.0);
        }
        let read = |usb_whine| {
            let mut c = StreamConfig::default();
            c.analysis.usb_whine = usb_whine;
            analyze_samples(&x, 48_000, &c)
        };
        let (off, on) = (
            read(crate::whine::UsbWhine::Off),
            read(crate::whine::UsbWhine::V2),
        );
        assert!(off.clipped_samples > 0, "the take clips");
        assert!(!off.clipped_beats.is_empty(), "beats clip");
        assert_eq!(on.clipped_samples, off.clipped_samples);
        // The same beats are clipped; their times are read from the
        // filtered sound, so they move by microseconds.
        assert_eq!(on.clipped_beats.len(), off.clipped_beats.len());
        for (a, b) in on.clipped_beats.iter().zip(&off.clipped_beats) {
            assert!((a - b).abs() < 1e-4, "{a} against {b}");
        }
        assert_eq!(on.beats.len(), off.beats.len());
    }

    /// The synth watch at 15 dB, 28,800 bph, `duration_s` long.
    fn quiet_watch(duration_s: f64) -> crate::audio::Audio {
        let c = crate::synth::SynthConfig {
            duration_s,
            snr_db: 15.0,
            ..Default::default()
        };
        crate::synth::generate(&c, |_| 280.0, |_| 0.0)
    }

    /// A watch with a dropout 3 s in, digital silence of 0.2 to 2 s, is
    /// read at its own rate from the start: its beats are the same read's
    /// without the dropout, less those in the silence, within 1%. The 10 s
    /// its rate was guessed over held the silence and guessed 72,000, kept
    /// for the whole first chunk (47 s), which gained or lost hundreds of
    /// beats (Norm 147), and live's figures, read as a file's, showed
    /// "Finding the beat" for about a minute (#2830). Main only (Norm 228 on #3215).
    #[test]
    fn a_dropout_near_the_start_does_not_set_the_files_rate_on_main() {
        let fs = 48_000.0;
        let at = |t: f64| (t * fs) as usize;
        for (snr_db, seed) in [14.0, 17.0, 20.0]
            .into_iter()
            .flat_map(|d| (1..=3).map(move |s| (d, s)))
        {
            let c = crate::synth::SynthConfig {
                duration_s: 30.0,
                snr_db,
                seed,
                ..Default::default()
            };
            let whole = crate::synth::generate(&c, |_| 280.0, |_| 0.0).samples;
            let cfg = StreamConfig::default();
            let clean = analyze_samples(&whole, fs as u32, &cfg).beats;
            for len in [0.2, 0.5, 0.9, 2.0] {
                let mut s = whole.clone();
                s[at(3.0)..at(3.0 + len)].fill(0.0);
                let log = analyze_samples(&s, fs as u32, &cfg);
                let case = format!("{snr_db} dB, seed {seed}, {len} s");
                assert_eq!(log.bph, 28_800, "{case}");
                let want = clean
                    .iter()
                    .filter(|b| !(3.0..3.0 + len).contains(&b.time))
                    .count() as f64;
                let got = log.beats.len() as f64;
                assert!(
                    (got - want).abs() <= 0.01 * want,
                    "{case}: {got} beats, want {want}"
                );
            }
        }
    }

    /// A file's read on Auto hears live's lock by the timing where the
    /// 10 s it judges spans the chunks the file is read in: the tail held
    /// across them is [`crate::live::FINDING_S`], not a window (Trevor
    /// 158 on #2696). A chunk that does not run on from the last drops
    /// the peaks kept before it.
    #[test]
    fn a_files_read_hears_a_lock_by_the_timing_across_its_chunks() {
        let a = quiet_watch(30.0);
        let fs = a.sample_rate as f64;
        let cfg = AnalysisConfig::default();
        let n = (2.0 * fs) as usize;
        let mut w = LockWatch::default();
        for (k, x) in a.samples.chunks(n).enumerate() {
            w.listen(x, k * n, f64::INFINITY, fs, 28_800, &cfg);
        }
        assert!(w.heard(28_800));
        let mut w = LockWatch::default();
        w.listen(&a.samples[..3 * n], 0, f64::INFINITY, fs, 28_800, &cfg);
        assert!(!w.peaks.is_empty());
        let x0 = 10 * n;
        w.listen(&a.samples[x0..x0 + n], x0, f64::INFINITY, fs, 28_800, &cfg);
        let start = x0 as f64 / fs;
        assert!(
            w.peaks.iter().all(|p| p.time >= start),
            "{:?}",
            w.peaks.first()
        );
    }

    /// A lock is held while passes hear it, and let go after
    /// [`crate::live::QUIET_LET_GO_S`] of passes in a row that hear
    /// nothing, as live counts its quiet passes from the last that heard
    /// the watch (`LiveAnalyzer::take_heard` resets them).
    #[test]
    fn a_lock_is_let_go_after_lives_quiet_time_in_a_row() {
        let update_s = crate::live::LiveConfig::default().update_s;
        let short = (crate::live::QUIET_LET_GO_S / update_s).ceil() as usize - 1;
        let mut w = LockWatch::default();
        w.hold(Some(21_600), update_s);
        for _ in 0..short {
            w.hold(None, update_s);
        }
        assert_eq!(w.locked, Some(21_600), "held, quiet for {short} passes");
        w.hold(Some(21_600), update_s);
        for _ in 0..short {
            w.hold(None, update_s);
        }
        assert_eq!(w.locked, Some(21_600), "heard again: counted afresh");
        w.hold(None, update_s);
        assert_eq!(w.locked, None, "let go");
    }

    /// Following every pass reads the same whatever the number of passes
    /// read at once over the cores: a lock taken or let go within one
    /// batch reads the next passes' quiet peaks again at the rate held
    /// (Trevor 224 on #2842). A 9 dB watch whose lock is held and let go.
    #[test]
    fn every_pass_is_followed_alike_whatever_the_batch() {
        let a = crate::synth::generate(
            &crate::synth::SynthConfig {
                duration_s: 40.0,
                bph: 21_600,
                snr_db: 9.0,
                seed: 2,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let fs = a.sample_rate as f64;
        let cfg = AnalysisConfig::default();
        let from = (10.0 * fs) as usize;
        let sound = &a.samples[from..];
        let passes = Passes::live(fs);
        let ends = passes.ends(from, from, from + sound.len());
        let rates = |batch| {
            let mut w = LockWatch {
                batch: Some(batch),
                ..Default::default()
            };
            w.follow(&passes, &ends, (sound, from), fs, &cfg, None);
            w.rates
        };
        let one = rates(1);
        assert!(one.iter().any(|&(_, r)| r == 21_600), "{one:?}");
        assert_eq!(rates(64), one);
    }

    /// A file read in chunks follows live's lock through a silence as the
    /// whole file does (#2780): the tail a chunk keeps holds the sound
    /// before a pass's window, which tells a silence's tail, so a window
    /// reaching back across a chunk's start reads as it would whole. One
    /// watch, 6 s of silence, then another for 3 to 4 s, in 1.3 s chunks.
    /// Main only (Norm 228 on #3215).
    #[test]
    fn a_lock_through_a_silence_reads_alike_in_chunks_on_main() {
        let fs = 48_000.0;
        let a = AnalysisConfig::default();
        let watch = |bph: u32, duration_s: f64| {
            crate::synth::generate(
                &crate::synth::SynthConfig {
                    duration_s,
                    bph,
                    ..Default::default()
                },
                |_| 280.0,
                |_| 0.0,
            )
            .samples
        };
        for tail in 30..=40 {
            let tail_s = tail as f64 / 10.0;
            for (first, then) in [(18_000, 28_800), (28_800, 18_000), (28_800, 21_600)] {
                let mut s = watch(first, 15.0);
                s.extend(std::iter::repeat_n(0.0, 6 * fs as usize));
                s.extend(watch(then, tail_s));
                let whole = lock_heard_in(&s, fs, then, &a);
                let mut w = LockWatch::default();
                let n = (1.3 * fs) as usize;
                for (i, c) in s.chunks(n).enumerate() {
                    w.listen(c, i * n, f64::INFINITY, fs, then, &a);
                }
                assert_eq!(w.heard(then), whole, "{first} then {then}, {tail_s} s back");
                // The tail holds a window and the sound before it.
                let lead = crate::live::silence_run(fs);
                assert!(w.tail.len() >= Passes::live(fs).win + lead);
                assert_eq!(w.tail.len(), held_tail(fs, Passes::live(fs).win));
            }
        }
    }

    /// Rule 2 of #2448 asks the sound only for a test's position with
    /// no watch heard at the take's rate, from its sound, and names a
    /// rate only where it is not the take's.
    #[test]
    fn an_entry_is_heard_at_another_rate_only_as_a_tests_position() {
        let other = || Some(21_600);
        assert_eq!(
            rate_heard_instead(2, false, true, 28_800, other),
            Some(21_600)
        );
        assert_eq!(
            rate_heard_instead(2, false, true, 28_800, || Some(28_800)),
            None
        );
        assert_eq!(rate_heard_instead(2, false, true, 28_800, || None), None);
        assert_eq!(rate_heard_instead(1, false, true, 28_800, other), None);
        assert_eq!(rate_heard_instead(2, true, true, 28_800, other), None);
        assert_eq!(rate_heard_instead(2, false, false, 28_800, other), None);
    }

    use crate::synth::{generate, SynthConfig};

    thread_local! {
        /// The Tick left out of every amplitude window the first chunk's
        /// own template reads, as on Walter's damaged captures (#1503).
        pub(super) static SPOIL_OWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The amplitude chunk grid (#1738, Trevor on #1800): a 2 s window that
    /// starts in a chunk's last 2 s belongs to it while it ends inside the
    /// chunk's margin, and to the next once it reaches past it.
    #[test]
    fn a_window_in_a_chunks_margin_is_that_chunks() {
        let at = |s: f64| amplitude_chunk_of(s, 2.0);
        assert_eq!((CHUNK_S, MARGIN_S), (47.0, 1.0));
        // Chunk 0's own stretch is 0 to 47 s; its margin runs to 48 s.
        for (start, chunk) in [
            (0.0, 0),
            (44.0, 0),
            // Ends at 47 s, inside the stretch.
            (45.0, 0),
            // Ends at 48 s, the margin's end: still chunk 0.
            (46.0, 0),
            // Ends at 48.5 s, past the margin.
            (46.5, 1),
            (47.0, 1),
            // Chunk 1's own stretch ends at 94 s, its margin at 95 s.
            (93.0, 1),
            (93.5, 2),
            (94.0, 2),
        ] {
            assert_eq!(at(start), chunk, "a window starting at {start} s");
        }
    }

    /// A file's reading keeps the template its first chunk gives on clean
    /// sound, and the one its first 4 s give, as live locks on, when the
    /// chunk's reads both sides in far fewer windows (#1503): then the
    /// windows are read on both sides and the reading says so.
    #[test]
    fn a_first_chunk_template_reading_fewer_sides_gives_way_to_the_lock_on_one() {
        let cfg = SynthConfig {
            duration_s: 120.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        let read = |spoil: bool| {
            SPOIL_OWN.with(|s| s.set(spoil));
            let log = analyze_samples(&audio.samples, cfg.sample_rate, &StreamConfig::default());
            SPOIL_OWN.with(|s| s.set(false));
            log
        };
        let clean = read(false);
        assert!(!clean.lock_template_kept);
        let both = |l: &BeatLog| {
            l.amplitude_windows
                .iter()
                .filter(|w| w.mean().is_some())
                .count()
        };
        assert!(both(&clean) > 50, "{}", both(&clean));
        let kept = read(true);
        assert!(kept.lock_template_kept);
        assert!(both(&kept) > 50, "{}", both(&kept));
        let m = crate::session::measure(&kept, None, 0.0, 120.0);
        assert!(m
            .caveats
            .contains(&crate::measure::Caveat::LockTemplateKept));
        let m = crate::session::measure(&clean, None, 0.0, 120.0);
        assert!(!m
            .caveats
            .contains(&crate::measure::Caveat::LockTemplateKept));
    }

    /// A co-axial's kept lock-on template carries its sides' own templates
    /// too (#2616): read with it, a co-axial whose sides differ is timed as
    /// with its first chunk's own, not with the shared template alone.
    #[test]
    fn a_kept_lock_on_template_reads_a_co_axial_on_its_own_sides() {
        let mut synth = SynthConfig {
            duration_s: 60.0,
            bph: 21_600,
            lift_deg: 36.0,
            seed: 3,
            impulse_at: 0.66,
            odd_impulse_at: Some(0.3),
            odd_gains: Some([0.3, 0.5, 1.0]),
            gain_jitter: 0.15,
            ..Default::default()
        };
        synth.sounds[1].gain = 0.95;
        let audio = generate(&synth, |_| 300.0, |_| 0.0);
        let mut cfg = StreamConfig::default();
        cfg.analysis.bph = Some(21_600);
        cfg.analysis.amplitude.lift_deg = 36.0;
        cfg.analysis.amplitude.escapement = crate::escapement::Escapement::CoAxial;
        let read = |spoil: bool| {
            SPOIL_OWN.with(|s| s.set(spoil));
            let log = analyze_samples(&audio.samples, synth.sample_rate, &cfg);
            SPOIL_OWN.with(|s| s.set(false));
            log
        };
        let (own, kept) = (read(false), read(true));
        assert!(kept.lock_template_kept);
        let off: Vec<f64> = (kept.beats.iter())
            .map(|b| {
                (own.beats.iter())
                    .map(|x| (x.time - b.time).abs())
                    .fold(f64::INFINITY, f64::min)
            })
            .collect();
        let far = off.iter().filter(|&&d| d > 0.001).count();
        assert!(
            far * 100 <= kept.beats.len(),
            "{far} of {}",
            kept.beats.len()
        );
    }

    /// The chunks' envelopes and clipping found on several threads give
    /// the same log, to the bit, as one thread does: on
    /// a take with a dropout (a jump in the beats), a quiet stretch and
    /// clipped beats, read as one recording in uneven blocks.
    #[test]
    fn preparing_chunks_on_several_threads_changes_nothing() {
        let mut a = generate(
            &SynthConfig {
                duration_s: 600.0,
                ..Default::default()
            },
            |t| 270.0 + 10.0 * (t / 90.0).sin(),
            |_| 0.3,
        );
        let fs = a.sample_rate as f64;
        for (i, v) in a.samples.iter_mut().enumerate() {
            let t = i as f64 / fs;
            if (300.0..320.0).contains(&t) {
                *v *= 0.1;
            } else if (400.0..420.0).contains(&t) {
                *v = (*v * 40.0).clamp(-1.0, 1.0);
            }
        }
        // 3.3 s of listening lost: the beats jump there.
        let cut = (200.0 * fs) as usize;
        a.samples.drain(cut..cut + (3.3 * fs) as usize);
        let read = |threads: usize| {
            let fed = |push: &mut dyn FnMut(&[f32]) -> bool| {
                // Uneven blocks, as no decoder gives them.
                a.samples.chunks(40_009).all(push);
                Ok(())
            };
            analyze_fed(
                a.sample_rate,
                &StreamConfig::default(),
                threads,
                fed,
                |_| {},
            )
            .unwrap()
        };
        let one = read(1);
        assert!(!one.jumps.is_empty(), "no jump");
        assert!(!one.clipped_beats.is_empty(), "no clipping");
        for threads in [2, 5] {
            let many = read(threads);
            let bits = |log: &BeatLog| {
                let beats: Vec<_> = log
                    .beats
                    .iter()
                    .map(|b| (b.time.to_bits(), b.index, b.quality.to_bits()))
                    .collect();
                let amp: Vec<String> = log
                    .amplitude_windows
                    .iter()
                    .map(|w| format!("{w:?}"))
                    .collect();
                let snips: Vec<_> = log
                    .snippets
                    .iter()
                    .map(|s| (s.0.to_bits(), s.1.clone()))
                    .collect();
                (
                    beats,
                    amp,
                    log.clipped_beats.clone(),
                    log.clipped_samples,
                    log.jumps.clone(),
                    log.sided.clone(),
                    log.by_count.clone(),
                    snips,
                    log.bph,
                    log.duration_s.to_bits(),
                )
            };
            assert!(bits(&one) == bits(&many), "{threads} threads");
        }
    }

    /// Whether `read` returns (panicking) within a minute: a panic while a
    /// recording is read must come out of the reading, not leave it
    /// waiting for ever (Trevor's probe, #1116).
    fn returns_from(read: impl FnOnce() + Send + 'static) -> bool {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read));
            let _ = tx.send(r.is_err());
        });
        rx.recv_timeout(std::time::Duration::from_secs(60)) == Ok(true)
    }

    /// The first chunk's beats are a watch's only as every reading judges
    /// a stretch (#2189): stand noise whose beats scatter 1.9% of a beat,
    /// under the 2% line, as Walter's after exact zeros did at a given
    /// 28,800 bph, shows no watch's sound, so it is no watch and gives no
    /// template; a watch at the same scatter still is one.
    #[test]
    fn noise_scattering_under_the_line_gives_no_template_where_its_sound_shows_no_watch() {
        let (fs, bph) = (48000.0, 28800);
        let cfg = AnalysisConfig::default();
        let beat = 3600.0 / bph as f64;
        // 1.9% of a beat, in the doubt zone.
        let jitter_us = Some(0.019 * beat * 1e6);
        assert!(crate::measure::beat_sound_needed(jitter_us, bph, true));
        assert!(beats::watch_heard(jitter_us, bph), "passes on timing alone");
        let mut rng = crate::synth::Rng::new(7);
        let noise: Vec<f32> = (0..(30.0 * fs) as usize)
            .map(|_| (0.05 * rng.normal()) as f32)
            .collect();
        let env = envelope(&noise, fs, &cfg.envelope);
        let on_grid: Vec<Beat> = (1..230)
            .map(|k| Beat {
                index: k,
                time: k as f64 * beat,
                quality: 1.0,
            })
            .collect();
        assert!(!watch_heard_in(
            &env,
            fs,
            bph,
            &on_grid,
            jitter_us,
            &cfg.amplitude
        ));
        let watch = generate(
            &SynthConfig {
                duration_s: 30.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        let env = envelope(&watch.samples, fs, &cfg.envelope);
        let (heard, _) = beats::detect(&env, fs, bph);
        assert!(watch_heard_in(
            &env,
            fs,
            bph,
            &heard,
            jitter_us,
            &cfg.amplitude
        ));
    }

    /// [`first_beats_in`] keeps no template where its beats pass on timing
    /// alone but their sound shows no watch (#2189): 10 s of exact zeros,
    /// then clicks every beat at 28,800 bph, each set off at random by
    /// about 1.5% of a beat, in noise. A click has no unlock or drop, as
    /// the stand's sound had none.
    #[test]
    fn exact_zeros_then_regular_clicks_in_noise_give_no_template() {
        let (fs, bph) = (48000.0, 28800);
        let cfg = AnalysisConfig::default();
        let beat = 3600.0 / bph as f64;
        let mut rng = crate::synth::Rng::new(11);
        let n = (47.0 * fs) as usize;
        let zeros = (10.0 * fs) as usize;
        let mut x: Vec<f32> = (0..n)
            .map(|i| {
                if i < zeros {
                    0.0
                } else {
                    (0.02 * rng.normal()) as f32
                }
            })
            .collect();
        let mut t = 10.0 + 0.5 * beat;
        while t < 46.5 {
            let at = ((t + SCATTER * beat * rng.normal()) * fs) as usize;
            x[at] = 1.0;
            t += beat;
        }
        let env = envelope(&x, fs, &cfg.envelope);
        let f = first_beats_in(&env, fs, Some(bph), &cfg).expect("sound");
        let w = crate::session::scatter_windows(
            &crate::clean::Cuts::new(None, &[], &[]),
            &f.beats,
            bph,
            0.0,
            env.len() as f64 / fs,
            cfg.amplitude_window_s,
        );
        let jitter_us = crate::session::scatter_jitter_us(&w);
        assert!(beats::watch_heard(jitter_us, bph), "passes on timing alone");
        assert!(crate::measure::beat_sound_needed(jitter_us, bph, true));
        assert!(f.template.is_none(), "a template kept from clicks");
    }

    /// How far each click is set off, SD as a share of a beat
    /// ([`exact_zeros_then_regular_clicks_in_noise_give_no_template`]):
    /// the clicks' scatter comes out about 1.3%, in the doubt zone.
    const SCATTER: f64 = 0.012;

    /// The beat sound is judged from good beats' windows only, Tick from
    /// the even beats, for the take's sample and the first chunk's watch
    /// test alike ([`sound_snippet`]).
    #[test]
    fn only_a_good_beats_window_is_a_sound_snippet() {
        let w = [0.0f32; 4];
        let beat = |index, quality| Beat {
            index,
            time: 0.0,
            quality,
        };
        assert_eq!(sound_snippet(&beat(4, 1.0), &w).map(|s| s.0), Some(true));
        assert_eq!(sound_snippet(&beat(5, 1.0), &w).map(|s| s.0), Some(false));
        let bad = beats::JUMP_QUALITY * 0.5;
        assert!(sound_snippet(&beat(4, bad), &w).is_none());
    }

    /// A long take's worth of chunks, more than the queues hold.
    fn fifteen_minutes() -> Vec<f32> {
        generate(
            &SynthConfig {
                duration_s: 900.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.3,
        )
        .samples
    }

    #[test]
    fn a_panic_in_the_analysis_comes_out_of_the_reading() {
        let x = fifteen_minutes();
        assert!(returns_from(move || {
            let fed = |push: &mut dyn FnMut(&[f32]) -> bool| {
                x.chunks(1 << 16).all(push);
                Ok(())
            };
            let _ = analyze_fed(48_000, &StreamConfig::default(), 1, fed, |_| panic!("boom"));
        }));
    }

    #[test]
    fn a_panic_while_preparing_comes_out_of_the_reading() {
        let mut x = fifteen_minutes();
        // Every chunk's preparation panics ([`Prepared::prepare`] under
        // test, on a chunk starting with NaN).
        x.iter_mut().for_each(|v| *v = f32::NAN);
        assert!(returns_from(move || {
            let fed = |push: &mut dyn FnMut(&[f32]) -> bool| {
                x.chunks(1 << 16).all(push);
                Ok(())
            };
            let _ = analyze_fed(48_000, &StreamConfig::default(), 2, fed, |_| {});
        }));
    }

    #[test]
    fn a_panic_while_finding_the_amplitude_comes_out_of_the_reading() {
        let x = fifteen_minutes();
        // Every chunk's amplitude windows panic ([`AmpJob::run`] under
        // test, on windows of 1.25 s).
        let mut cfg = StreamConfig::default();
        cfg.analysis.amplitude_window_s = 1.25;
        assert!(returns_from(move || {
            let fed = |push: &mut dyn FnMut(&[f32]) -> bool| {
                x.chunks(1 << 16).all(push);
                Ok(())
            };
            let _ = analyze_fed(48_000, &cfg, 2, fed, |_| {});
        }));
    }

    /// The envelope windows kept are the good beats', over the whole take:
    /// none for the faint beats of a quiet stretch (−20 dB, 20 to 24 s),
    /// and the beats after the first minute too, within the sample's
    /// budget.
    #[test]
    fn snippets_are_the_good_beats_of_the_whole_take() {
        let mut a = generate(
            &SynthConfig {
                duration_s: 70.0,
                ..Default::default()
            },
            |_| 270.0,
            |_| 0.0,
        );
        let fs = a.sample_rate as f64;
        for (i, v) in a.samples.iter_mut().enumerate() {
            if (20.0..24.0).contains(&(i as f64 / fs)) {
                *v *= 0.1;
            }
        }
        let log = analyze_samples(&a.samples, a.sample_rate, &StreamConfig::default());
        let good: Vec<f64> = log
            .beats
            .iter()
            .filter(|b| b.is_good())
            .map(|b| b.time)
            .collect();
        assert!(log.beats.iter().any(|b| !b.is_good()));
        let kept: Vec<f64> = log.snippets.iter().map(|s| s.0).collect();
        assert!(kept.iter().any(|&t| t >= 65.0), "the end is kept");
        let budget = crate::sound_sample::SOUND_SAMPLE_BEATS;
        assert!(
            (budget / 2..=budget).contains(&kept.len()) && good.len() > budget,
            "{} of {}",
            kept.len(),
            good.len()
        );
        for t in kept {
            assert!(good.iter().any(|&g| (g - t).abs() < 1e-9), "{t}");
        }
    }

    /// A watch whose impulse grows as loud as its drop, 0.8 to 1.2 of it,
    /// after the template was built while it was quiet (as Peter's DayDate
    /// 36 run-down's Tick, #1819), at 20% noise, is timed on its drop: in
    /// 99% of beats or more within 0.1 ms of the same take whose impulse
    /// stays quiet. Without the move onto the drop, 79% of beats were at
    /// 1.2, on these seeds.
    #[test]
    fn a_beat_whose_impulse_grows_as_loud_as_its_drop_is_timed_on_its_drop() {
        let read = |impulse: f64, seed: u64| {
            let seg = |gain: f64, seed: u64| {
                let mut c = SynthConfig {
                    duration_s: 240.0,
                    seed,
                    snr_db: 20.0 * (1.0 / 0.2f64).log10(),
                    ..Default::default()
                };
                c.sounds[1].gain = gain;
                generate(&c, |_| 220.0, |_| 0.0)
            };
            let (a, b) = (seg(0.25, seed), seg(impulse, seed + 1));
            let mut x = a.samples;
            x.extend_from_slice(&b.samples);
            let cfg = StreamConfig {
                analysis: AnalysisConfig {
                    bph: Some(28800),
                    ..Default::default()
                },
                ..Default::default()
            };
            analyze_samples(&x, a.sample_rate, &cfg)
        };
        for (r, seed) in [(0.8, 181_900), (1.0, 181_902), (1.2, 181_904)] {
            let (quiet, tie) = (read(0.25, seed), read(r, seed));
            let late = |l: &BeatLog| -> Vec<f64> {
                (l.beats.iter())
                    .filter(|b| b.time >= 250.0)
                    .map(|b| b.time)
                    .collect()
            };
            let (q, t) = (late(&quiet), late(&tie));
            let near = (t.iter())
                .filter(|x| {
                    let i = q.partition_point(|v| v < x);
                    [i.checked_sub(1), Some(i)]
                        .into_iter()
                        .flatten()
                        .filter_map(|j| q.get(j))
                        .any(|v| (v - *x).abs() <= 1e-4)
                })
                .count();
            eprintln!("S {r}: {near} of {}", q.len());
            assert!(near * 100 >= q.len() * 99, "{r}: {near} of {}", q.len());
        }
    }

    /// Each chunk shows whether the rate is only guessed so far, as the
    /// finished log says it (#2583): on Auto, hiss is still a guess at its
    /// last chunk, and a watch is heard by then. The take's parts keep it
    /// from there ([`crate::checkpoint`]).
    #[test]
    fn each_chunk_shows_whether_the_rate_is_guessed() {
        let watch = generate(
            &SynthConfig {
                duration_s: 15.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        for (what, x, guessed) in [
            ("hiss", crate::live::guessed_rate_tests::hiss(15.0), true),
            ("a watch", watch.samples, false),
        ] {
            let fed = |push: &mut dyn FnMut(&[f32]) -> bool| {
                x.chunks(1 << 16).all(push);
                Ok(())
            };
            let mut last = None;
            let cfg = StreamConfig::default();
            let log = analyze_fed_seen(
                48_000,
                &cfg,
                1,
                fed,
                |_| {},
                |s| last = Some(s.rate_guessed),
                Default::default(),
            )
            .unwrap();
            assert_eq!(log.rate_guessed, guessed, "{what}");
            assert_eq!(last, Some(guessed), "{what}: the last chunk");
        }
    }
}
