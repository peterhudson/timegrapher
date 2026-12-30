//! Live builds its beat template again as a file's reading does (#1327):
//! from the sound of the first chunk, which it then reads again with it.

use super::*;

/// Where live is in building its template again ([`LiveAnalyzer::rebuild_template`]).
#[derive(Debug, Clone, Default)]
pub(super) struct Rebuild {
    /// The sound from the window the watch was first heard in, and the
    /// sample it starts at, gathered until it holds a file's first chunk.
    /// None before the watch is heard and once built.
    gather: Option<(u64, Vec<f32>)>,
    /// The same sound as it came, with the whine filter on (#3015).
    gather_raw: Vec<f32>,
    /// Whether the template has been built again since the watch was
    /// first heard (or that was given up).
    pub(super) done: bool,
    /// When the sound read again took over, seconds.
    switch_s: Option<f64>,
    /// The time before which it left the beats as they were, s.
    stands_to: f64,
    /// How far the beats moved then: seconds, the median over the beats
    /// both reads found (the new template's reference point against the
    /// old one's), and how their count moved.
    shift: Option<(f64, i64)>,
    /// Where the gathering starts, when not at the window the watch was
    /// first heard in ([`LiveAnalyzer::gather_rebuild_from`]).
    from: Option<u64>,
    /// Why the template was not built again, when it was not.
    given_up: Option<&'static str>,
    /// The gathered sound being read again with the template built from
    /// it, a little faster than it comes in, until it catches up.
    shadow: Option<Box<Shadow>>,
    /// Whether this analyzer is that read of the sound again: it never
    /// starts one of its own, even after it lets its lock go and locks
    /// again, or each would nest in the last (#2696).
    rereading: bool,
    /// Gathered from where the sound came back after a silence: the
    /// sample, which on the copy reading it again starts the sound as a
    /// take's start does ([`LiveAnalyzer::sound_back_at`]).
    after_silence: Option<u64>,
}

/// The sound gathered read again: a fresh analyzer and the sound it has
/// still to read.
#[derive(Debug, Clone)]
struct Shadow {
    live: LiveAnalyzer,
    pending: Vec<f32>,
    /// `pending` as it came, with the whine filter on; empty when off.
    pending_raw: Vec<f32>,
    at: usize,
    /// Where what it reads takes this analyzer's place, seconds.
    from_s: f64,
}

/// How much faster than it comes in the gathered sound is read again: 47 s
/// is caught up about 12 s after the template is built, at most this many
/// times a push's work in any one push, so the screen never waits on all
/// of it at once.
const CATCH_UP: usize = 4;

/// How much of what was read before a lock the copy that reads the lock's
/// sound again holds, seconds back from the last beat before it: more than any pass looks back over, an
/// amplitude window's chunk and its neighbours (#1738) the furthest.
const EARLIER_S: f64 = 120.0;

/// Why the template was not built again when the first chunk's template
/// read both sides in fewer windows
/// ([`crate::amplitude::reads_fewer_sides`]).
const KEPT_LOCK: &str = "the first chunk's template read both sides in fewer windows";

/// The part of a lock's good beats the sound read again must hear too to
/// take over (Norm on #4030).
const LEAST_BEATS_KEPT: f64 = 0.95;

/// Why the template was not built again when the sound read again with it
/// heard fewer beats ([`LiveAnalyzer::loses_beats_to`]).
const KEPT_BEATS: &str = "the sound read again gave fewer beats";

impl LiveAnalyzer {
    /// When the template built again from a file's first chunk of sound,
    /// and that sound read again with it, took over (#1327), seconds; None
    /// until then.
    pub fn template_switch_s(&self) -> Option<f64> {
        self.rebuild.switch_s
    }

    /// The time before which the sound read again left the beats as they
    /// were, s: 0 when it was read from the start.
    pub fn template_stands_to_s(&self) -> f64 {
        self.rebuild.stands_to
    }

    /// How far the beats moved when the first chunk read again took over:
    /// seconds (the new template's reference point against the old one's)
    /// and beats in the count, so a view anchored on the old beats can stay
    /// where it was.
    #[cfg(test)]
    pub(crate) fn template_shift(&self) -> Option<(f64, i64)> {
        self.rebuild.shift
    }

    /// Why the template was not built again from the first chunk, when it
    /// was not (#1327), for the log: live and a file may then differ.
    pub fn template_rebuild_given_up(&self) -> Option<&'static str> {
        self.rebuild.given_up
    }

    /// Whether live kept the template it locked on with because the first
    /// chunk's read both sides in fewer windows (#1500): its readings may
    /// then differ from a file's reading of the same sound, which uses the
    /// first chunk's.
    #[cfg(test)]
    pub(crate) fn kept_lock_template(&self) -> bool {
        self.rebuild.given_up == Some(KEPT_LOCK)
    }

    /// [`Caveat::LockTemplateKept`] on a reading ending at `t` when live
    /// kept the template it locked on with then.
    pub(super) fn add_rebuild_caveat(&self, t: f64, caveats: &mut Vec<Caveat>) {
        if self.kept_template_at(t) {
            measure::add(caveats, Caveat::LockTemplateKept);
        }
    }

    /// Whether sound is held to build the template again or being read
    /// again with it.
    pub fn gathering(&self) -> bool {
        self.rebuild.gather.is_some() || self.rebuild.shadow.is_some()
    }

    /// Whether the template is done with: built again and taken over, or
    /// given up, with no sound being read again.
    pub(super) fn template_settled(&self) -> bool {
        self.rebuild.done && !self.gathering()
    }

    /// Start again: the next watch heard has its template built again.
    pub(super) fn forget_rebuild(&mut self) {
        self.rebuild = Rebuild {
            rereading: self.rebuild.rereading,
            ..Rebuild::default()
        };
    }

    /// Stop building the template again: what the caller changed (a
    /// pause, its own breaks) has no place in the sound gathered. The template stays as first built.
    pub(super) fn give_up_rebuild(&mut self, why: &'static str) {
        // Before the watch is heard nothing is gathered: a pause or breaks
        // then come before the first chunk, which the copy keeps.
        if self.template.is_none() {
            return;
        }
        if !self.rebuild.done {
            self.rebuild.given_up = Some(why);
        }
        self.rebuild.gather = None;
        self.rebuild.gather_raw = Vec::new();
        self.rebuild.shadow = None;
        self.rebuild.done = true;
    }

    /// Whether the sound this analyzer reads starts at sample `start`
    /// after a silence it never heard: a copy reading the first chunk
    /// again from where the sound came back (#2780).
    pub(super) fn sound_back_at(&self, start: u64) -> bool {
        self.rebuild.done && self.rebuild.after_silence == Some(start)
    }

    /// Whether the first chunk is being read again now, for the tests.
    #[cfg(test)]
    pub(super) fn rereading(&self) -> bool {
        self.rebuild.shadow.is_some()
    }

    /// How many reads of the sound again are nested in each other, for
    /// the tests: one at most.
    #[cfg(test)]
    pub(super) fn rereads_nested(&self) -> usize {
        self.rebuild
            .shadow
            .as_ref()
            .map_or(0, |sh| 1 + sh.live.rereads_nested())
    }

    /// The same change made to the analyzer reading the sound again.
    pub(super) fn in_shadow(&mut self, f: impl FnOnce(&mut LiveAnalyzer)) {
        if let Some(sh) = &mut self.rebuild.shadow {
            f(&mut sh.live);
        }
    }

    /// After a push of `samples`, `passed` when a pass ran: gathers them,
    /// builds the template again once a chunk is gathered, and reads the
    /// sound again a little further. True when the readings may have
    /// changed.
    pub(super) fn rebuild_after_push(
        &mut self,
        samples: &[f32],
        raw: &[f32],
        passed: bool,
    ) -> bool {
        let keeps_raw = self.raw_held.is_some();
        if let Some((_, g)) = &mut self.rebuild.gather {
            g.extend_from_slice(samples);
            if keeps_raw {
                self.rebuild.gather_raw.extend_from_slice(raw);
            }
        }
        if let Some(sh) = &mut self.rebuild.shadow {
            sh.pending.extend_from_slice(samples);
            if keeps_raw {
                sh.pending_raw.extend_from_slice(raw);
            }
            self.catch_up(samples.len());
            return true;
        }
        if passed {
            self.rebuild_template();
        }
        false
    }

    /// Gathers the sound for the template built again from sample `g0`
    /// on: a lock by the timing reads its beats from the start of the
    /// sound it judged ([`Self::lock_by_timing`]), so the first chunk
    /// starts there too, not at the window it locked in.
    /// The sample the template rebuild's gathering starts at, once it has
    /// started, for the tests.
    #[cfg(test)]
    pub(super) fn rebuild_gathered_from(&self) -> Option<u64> {
        self.rebuild.gather.as_ref().map(|g| g.0)
    }

    pub(super) fn gather_rebuild_from(&mut self, g0: u64) {
        if self.rebuild.gather.is_none() && !self.rebuild.done {
            self.rebuild.from = Some(g0);
        }
    }

    /// Gathers the sound from the window the watch was first heard in
    /// until it holds a file's first chunk, then builds the template again
    /// from it as a file's reading does ([`crate::stream::first_beats_in`])
    /// and reads that sound again with it ([`Self::reread`]), so live and
    /// a file read the beats with the same template from the start, with
    /// no cut between two (#1327). The sound gathered is let go. Done after
    /// every lock, as another watch, or the same one put back, is then
    /// heard (Norm 263 on #3644).
    fn rebuild_template(&mut self) {
        let Some(bph) = self
            .bph
            .filter(|_| self.template.is_some() && !self.rebuild.done && !self.rebuild.rereading)
        else {
            return;
        };
        if self.rebuild.gather.is_none() {
            let win = ((self.cfg.window_s * self.fs).ceil() as usize).min(self.buf.len());
            let (from, back) = match self.rebuild.from.take() {
                // A lock by the timing gathers from the sound it judged.
                Some(g0) if g0 >= self.buf0 => (((g0 - self.buf0) as usize).min(self.buf.len()), 0),
                _ => {
                    let from = self.buf.len() - win;
                    // From where the sound came back, when the window starts
                    // in a silence, as the pass read it: the copy starts there
                    // as a file of the watch alone would (#2780).
                    let lead = &self.buf[from.saturating_sub(silence_run(self.fs))..];
                    let back = silence_end(lead, win, self.fs);
                    (from + back, back)
                }
            };
            let g0 = self.buf0 + from as u64;
            self.rebuild.after_silence = (back > 0).then_some(g0);
            self.rebuild.gather = Some((g0, self.buf[from..].to_vec()));
            if let Some(r) = &self.raw_held {
                self.rebuild.gather_raw = r[from..].to_vec();
            }
        }
        let chunk = (crate::stream::StreamConfig::default().chunk_s * self.fs).round() as usize;
        if self
            .rebuild
            .gather
            .as_ref()
            .is_some_and(|(_, g)| g.len() < chunk)
        {
            return;
        }
        let Some((g0, g)) = self.rebuild.gather.take() else {
            return;
        };
        let g_raw = std::mem::take(&mut self.rebuild.gather_raw);
        self.rebuild.done = true;
        let a = &self.cfg.analysis;
        let env = envelope(&g[..chunk], self.fs, &a.envelope);
        let first = crate::stream::first_beats_in(&env, self.fs, Some(bph), a);
        let Some(t) = first.and_then(|f| Some(f.template?.with_sides(&env, self.fs, &f.beats)))
        else {
            self.rebuild.given_up = Some("no watch heard in the first chunk");
            return;
        };
        drop(env);
        self.reread(g0, g, g_raw, t);
    }

    /// Starts reading the sound `g`, from sample `g0` to now, again with
    /// `template` as a file reads its first chunk: a copy of this analyzer
    /// as it was before the lock ([`Self::back_to_before_lock`]), with the
    /// masks kept, finds the beats, amplitude windows, profiles and cuts
    /// since `g0` again through the same passes ([`Self::catch_up`]).
    fn reread(
        &mut self,
        g0: u64,
        g: Vec<f32>,
        g_raw: Vec<f32>,
        template: crate::templates::Template,
    ) {
        let since = g0 as f64 / self.fs;
        let earlier = self.beats.partition_point(|b| b.time < since);
        let last_s = self.beats[..earlier].last().map_or(since, |b| b.time);
        let mut l = self.copy_from(last_s - EARLIER_S);
        // It hears the sound this one filtered.
        l.whine = None;
        l.whine_finder = None;
        l.stop_reading_as_file();
        let from_s = l.back_to_before_lock(since);
        let before =
            |v: &[f64]| -> Vec<f64> { v.iter().copied().filter(|&t| t < from_s).collect() };
        // The caller's breaks all stand: those set before the watch was
        // heard, and the new stretches begun since (a pause or breaks set
        // later give the rebuild up). The jumps live found are found
        // again.
        l.intrinsic_breaks = before(&self.intrinsic_breaks);
        l.breaks = (self.breaks.iter().copied())
            .filter(|t| *t < from_s || !self.intrinsic_breaks.contains(t))
            .collect();
        l.by_count = before(&self.by_count);
        l.relock_template(&template);
        l.template = Some(template);
        l.rebuild.done = true;
        l.rebuild.rereading = true;
        l.rebuild.after_silence = self.rebuild.after_silence;
        l.buf.clear();
        if let Some(r) = &mut l.raw_held {
            r.clear();
        }
        (l.buf0, l.total, l.next_pass) = (g0, g0, g0);
        self.rebuild.shadow = Some(Box::new(Shadow {
            live: l,
            pending: g,
            pending_raw: g_raw,
            at: 0,
            from_s,
        }));
    }

    /// A copy of this analyzer with none of its beats and windows before
    /// `s` seconds, nor its held reading: a day's would hold the screen up.
    fn copy_from(&mut self, s: f64) -> LiveAnalyzer {
        let beats = self.beats[self.beats.partition_point(|b| b.time < s)..].to_vec();
        let amp = self.amp[self.amp.partition_point(|w| w.start_s < s)..].to_vec();
        let all = (
            std::mem::replace(&mut self.beats, beats),
            std::mem::replace(&mut self.amp, amp),
            std::mem::take(&mut self.held),
        );
        let l = self.clone();
        (self.beats, self.amp, self.held) = all;
        l
    }

    /// Reads up to [`CATCH_UP`] times `n` samples more of the sound being
    /// read again, and once it has caught up, takes its reading over: the
    /// first chunk's readings change once, then.
    fn catch_up(&mut self, n: usize) {
        let step = (self.cfg.update_s * self.fs).round().max(1.0) as usize;
        let Some(sh) = self.rebuild.shadow.as_mut() else {
            return;
        };
        let to = (sh.at + CATCH_UP * n).min(sh.pending.len());
        while sh.at < to {
            let end = (sh.at + step).min(to);
            let heard = &sh.pending[sh.at..end];
            let raw = sh.pending_raw.get(sh.at..end).unwrap_or(heard);
            sh.live.push_heard(heard, raw);
            sh.at = end;
        }
        if sh.at < sh.pending.len() {
            // Let go of what has been read, now and then.
            if sh.at > sh.pending.len() / 2 {
                sh.pending.drain(..sh.at);
                if !sh.pending_raw.is_empty() {
                    sh.pending_raw.drain(..sh.at);
                }
                sh.at = 0;
            }
            return;
        }
        let Some(sh) = self.rebuild.shadow.take() else {
            return;
        };
        let (l, from_s) = (sh.live, sh.from_s);
        // From the lock on alone, as the copy read it.
        let read = l.amp.partition_point(|w| w.end_s <= from_s);
        if crate::amplitude::reads_fewer_sides(&self.amp, &l.amp[read..]) {
            // The shadow is gone and the template stays as first built.
            self.rebuild.given_up = Some(KEPT_LOCK);
            self.locks.keep_template();
            return;
        }
        if self.loses_beats_to(&l, from_s) {
            self.rebuild.given_up = Some(KEPT_BEATS);
            return;
        }
        self.take_over(l, from_s);
    }

    /// Whether `again`, the copy that read the sound from `from_s` seconds
    /// on again, holds fewer than [`LEAST_BEATS_KEPT`] of the good beats
    /// heard here since. On a quiet watch it can lose its lock part way, and
    /// those beats would go. One locked on at another rate is not held to
    /// the count: a lock at twice the rate can hold twice the beats.
    fn loses_beats_to(&self, again: &LiveAnalyzer, from_s: f64) -> bool {
        if again.template.is_some() && again.bph != self.numbered_bph() {
            return false;
        }
        let good = |l: &LiveAnalyzer| {
            let since = l.beats.iter().filter(|b| b.time >= from_s && b.is_good());
            since.count() as f64
        };
        good(again) < LEAST_BEATS_KEPT * good(self)
    }

    /// The copy `l` that read the sound from `from_s` seconds on again goes
    /// on in this analyzer's place, with the beats and windows before it as
    /// they are here.
    fn take_over(&mut self, mut l: LiveAnalyzer, from_s: f64) {
        l.rebuild.rereading = false;
        // A lock's sound is read again once. On a quiet watch the copy can
        // let its lock go and find it again: still the watch held here, and
        // its sound since the lock is no longer held to be read (#3980).
        l.rebuild.done |= l.template.is_some();
        l.rebuild.switch_s = Some(self.duration_s());
        let first = |b: &[Beat]| b.partition_point(|b| b.time < from_s);
        let (old, new) = (first(&self.beats), first(&l.beats));
        l.rebuild.shift = moved(&self.beats[old..], &l.beats[new..]);
        let from = self.beats.get(old).filter(|_| old > 0);
        l.numbering = std::mem::take(&mut self.numbering)
            .taken_over(l.rebuild.shift, from.map_or(i64::MIN, |b| b.index));
        self.beats.truncate(old);
        self.beats.extend_from_slice(&l.beats[new..]);
        l.beats = std::mem::take(&mut self.beats);
        // The clipped marks come from the read their beats come from.
        self.clipped.retain(|&t| t < from_s);
        l.clipped.retain(|&t| t >= from_s);
        l.clipped.splice(..0, self.clipped.drain(..));
        let (old, new) = (
            self.amp.partition_point(|w| w.end_s <= from_s),
            l.amp.partition_point(|w| w.end_s <= from_s),
        );
        self.amp.truncate(old);
        self.amp.extend(l.amp.drain(new..));
        l.amp = std::mem::take(&mut self.amp);
        l.beats_gen = fresh_gen();
        l.past_gen = fresh_gen();
        let stands_to = if old > 0 { from_s } else { 0.0 };
        l.rebuild.stands_to = stands_to;
        l.past_since = (self.past_gen, l.past_gen, stands_to);
        // Counted by where the beats are in the list.
        l.places = Default::default();
        l.count_places();
        l.held = std::mem::take(&mut self.held);
        // It goes on filtering where this one left off.
        l.whine = self.whine.take();
        l.whine_finder = self.whine_finder.take();
        l.floors = std::mem::take(&mut self.floors);
        *self = l;
    }
}

/// The median move of the beats from `old` to `new`, seconds, over the
/// beats both found (each `new` beat paired with the nearest `old` one
/// within a millisecond), and the move in their count there.
fn moved(old: &[Beat], new: &[Beat]) -> Option<(f64, i64)> {
    let d: Vec<(f64, i64)> = new
        .iter()
        .filter_map(|b| {
            let i = old.partition_point(|o| o.time < b.time);
            [i.checked_sub(1), Some(i)]
                .into_iter()
                .flatten()
                .filter_map(|j| old.get(j))
                .map(|o| (b.time - o.time, b.index - o.index))
                .filter(|x| x.0.abs() <= 0.001)
                .min_by(|x, y| x.0.abs().total_cmp(&y.0.abs()))
        })
        .collect();
    if d.is_empty() {
        return None;
    }
    let mut dt: Vec<f64> = d.iter().map(|x| x.0).collect();
    let mut di: Vec<i64> = d.iter().map(|x| x.1).collect();
    Some((
        crate::dsp::upper_median(&mut dt),
        crate::dsp::upper_median_ord(&mut di)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{generate, SynthConfig};

    fn heard(seconds: f64, mut then: impl FnMut(&mut LiveAnalyzer, f64)) -> LiveAnalyzer {
        let cfg = SynthConfig {
            duration_s: seconds,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        let mut l = LiveAnalyzer::new(cfg.sample_rate, LiveConfig::default());
        for c in audio.samples.chunks(960) {
            l.push(c);
            let t = l.duration_s();
            then(&mut l, t);
        }
        l
    }

    #[test]
    fn the_first_chunk_read_again_takes_over_with_the_beats_moved_by_little() {
        let l = heard(80.0, |_, _| {});
        let at = l.template_switch_s().expect("taken over");
        // 47 s gathered, then read again four times faster than it comes.
        assert!((55.0..70.0).contains(&at), "{at}");
        assert!(!l.gathering());
        let (dt, di) = l.template_shift().expect("the beats paired");
        assert!(dt.abs() < 0.001 && di == 0, "{dt} {di}");
        assert!(l.breaks().is_empty() && l.template_rebuild_given_up().is_none());
    }

    /// The clipped marks are split at the lock as the beats are: each is at
    /// a beat, and those heard before the lock stay (#4062).
    #[test]
    fn the_clipped_marks_follow_their_beats_through_a_takeover() {
        let cfg = SynthConfig {
            bph: 28_800,
            duration_s: 70.0,
            seed: 2,
            snr_db: 14.0,
            gain_jitter: 0.4,
            beat_error_ms: 1.0,
            ..Default::default()
        };
        let mut x = generate(&cfg, |_| 270.0, |_| 0.0).samples;
        x.extend(vec![0.0; 6 * 48_000]);
        let mut l = LiveAnalyzer::new(48_000, LiveConfig::default());
        for c in x.chunks(4800) {
            let before = l.clipped_beats().iter().filter(|&&t| t < 15.0).count();
            let loud: Vec<f32> = c.iter().map(|v| (v * 10.0).clamp(-1.0, 1.0)).collect();
            l.push(&loud);
            let on_a_beat = |t: &f64| l.beats().iter().any(|b| b.time == *t);
            assert!(l.clipped_beats().iter().all(on_a_beat));
            let after = l.clipped_beats().iter().filter(|&&t| t < 15.0).count();
            assert!(
                after >= before,
                "{before} marks before the lock, then {after}"
            );
        }
        assert!(l.template_switch_s().is_some(), "taken over");
        assert!(l.clipped_beats().iter().any(|&t| t < 15.0));
    }

    /// #2318 (finding 3b): a strip anchored before the takeover follows it
    /// ([`LiveAnalyzer::follow_numbering`]): the anchor is kept, not set
    /// again, and a beat drawn before the switch keeps its lead through it.
    #[test]
    fn a_beat_drawn_before_the_takeover_keeps_its_lead_through_it() {
        use crate::live::NumberingSeen;
        use crate::timing::Anchor;
        let (mut anchor, mut seen) = (None::<Anchor>, NumberingSeen::default());
        let mut drawn: Option<(f64, f64)> = None;
        let mut through = None;
        let l = heard(80.0, |l, t| {
            l.follow_numbering(&mut anchor, &mut seen);
            let p = 3600.0 / l.bph().unwrap_or(28800) as f64;
            let beats = l.beats();
            if anchor.is_none() && beats.len() >= 16 && t < 20.0 {
                anchor = Anchor::centre_on(&beats[..16], p, 16);
            }
            let Some(a) = anchor else {
                return;
            };
            // One beat drawn at 20 s, well before the switch.
            if drawn.is_none() && t >= 20.0 {
                let b = beats
                    .iter()
                    .find(|b| b.time >= 10.0)
                    .expect("a beat at 10 s");
                drawn = Some((b.time, a.lead_ms(b, p)));
            }
            if let (Some((bt, lead)), Some(_)) = (drawn, l.template_switch_s()) {
                if through.is_none() {
                    let b = beats
                        .iter()
                        .min_by(|x, y| (x.time - bt).abs().total_cmp(&(y.time - bt).abs()));
                    through = b.map(|b| (b.time - bt, a.lead_ms(b, p) - lead));
                }
            }
        });
        assert!(l.template_shift().is_some(), "taken over, paired");
        assert!(
            anchor.is_some(),
            "the anchor followed the takeover, not dropped"
        );
        let (dt, dlead) = through.expect("the beat seen after the switch");
        assert!(dt.abs() < 0.001, "the same beat: {dt} s apart");
        assert!(dlead.abs() < 1.0, "its lead moved {dlead} ms");
    }

    /// What the caller changes while the first chunk is read again reaches
    /// the copy that takes over: lift, masks, known flags, clock, profile
    /// span and the beats kept. A cut reaches the copy at once, so no
    /// reading of the copy's fits across it.
    #[test]
    fn changes_made_while_reading_again_survive_the_takeover() {
        let mut set = false;
        let clock = crate::clock::ClockFit::fixed(12.0, 80.0);
        let l = heard(80.0, |l, _| {
            if !set && l.rebuild.shadow.is_some() {
                set = true;
                l.set_lift(49.0);
                l.set_masked(&[(20.0, 22.0)]);
                l.set_known(true, true);
                l.set_rate_clock(Some(&clock));
                l.set_profile_span(7.0);
                l.set_max_beats(12_345);
                l.cut_at(45.0);
                let copy = &l.rebuild.shadow.as_ref().unwrap().live;
                assert_eq!(copy.breaks, [45.0]);
            }
        });
        assert!(set && l.template_switch_s().is_some());
        assert_eq!(l.cfg.analysis.amplitude.lift_deg, 49.0);
        assert!(!l.masked.is_empty());
        assert!(l.cfg.analysis.lift_known && l.clock_known);
        assert_eq!(l.rate_clock.as_ref().map(|c| c.ppm), Some(12.0));
        assert_eq!(l.cfg.profile_s, 7.0);
        assert_eq!(l.cfg.max_beats, 12_345);
    }

    fn kept_caveat(l: &LiveAnalyzer) -> bool {
        l.reading(10.0).caveats.contains(&Caveat::LockTemplateKept)
    }

    /// What the caller does at 30 s, before the takeover, and why the
    /// first template then stays. Only the kept lock template carries the
    /// caveat, not a rebuild given up for another reason.
    fn given_up_by(act: impl Fn(&mut LiveAnalyzer)) -> LiveAnalyzer {
        let l = heard(80.0, |l, t| {
            if (30.0..30.02).contains(&t) {
                act(l);
            }
        });
        assert_eq!(l.template_switch_s(), None);
        assert!(!l.gathering());
        assert!(!kept_caveat(&l));
        l
    }

    /// A new stretch (a position picked) before the takeover gives
    /// nothing up (Norm 253 on #3270): the figures are read as a file
    /// until the takeover, the template is built again, and the pick is a
    /// break after it, whether made while the first chunk is gathered or
    /// while the copy reads it again and its clock is behind.
    #[test]
    fn a_new_stretch_before_the_takeover_keeps_the_rebuild_and_its_break() {
        for while_rereading in [false, true] {
            let mut pick = None;
            let mut as_file_till_switch = true;
            let cfg = SynthConfig {
                duration_s: 80.0,
                ..Default::default()
            };
            let audio = generate(&cfg, |_| 280.0, |_| 0.0);
            let mut l =
                LiveAnalyzer::new(cfg.sample_rate, LiveConfig::default()).with_figures_as_file();
            for c in audio.samples.chunks(960) {
                l.push(c);
                let t = l.duration_s();
                let due = if while_rereading {
                    l.rereading()
                } else {
                    t >= 30.0
                };
                if pick.is_none() && due {
                    l.new_stretch();
                    pick = Some(t);
                }
                if l.template_switch_s().is_none() {
                    as_file_till_switch &= l.reads_as_file();
                }
            }
            let at = pick.expect("picked");
            assert!(
                l.template_switch_s().is_some_and(|s| s > at),
                "taken over after the pick at {at}: {:?}",
                l.template_switch_s()
            );
            assert_eq!(l.template_rebuild_given_up(), None);
            assert!(as_file_till_switch && !l.reads_as_file());
            assert!(l.breaks().contains(&at), "{at} {:?}", l.breaks());
        }
    }

    #[test]
    fn a_pause_or_breaks_before_the_takeover_keep_the_first_template_too() {
        let l = given_up_by(|l| l.skip(2.0));
        assert_eq!(
            l.template_rebuild_given_up(),
            Some("listening paused first")
        );
        let l = given_up_by(|l| l.set_breaks(vec![29.0]));
        assert_eq!(l.template_rebuild_given_up(), Some("breaks were set first"));
    }

    /// Breaks set before the watch is heard give nothing up; the copy that
    /// reads the first chunk again keeps them.
    #[test]
    fn breaks_before_the_watch_is_heard_survive_the_takeover() {
        // A set rate: guessing one starts the beat log, and its breaks,
        // afresh when it locks on.
        let cfg = SynthConfig {
            duration_s: 80.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        let mut live = LiveConfig::default();
        live.analysis.bph = Some(cfg.bph);
        let mut l = LiveAnalyzer::new(cfg.sample_rate, live);
        for c in audio.samples.chunks(960) {
            l.push(c);
            if (1.0..1.02).contains(&l.duration_s()) {
                l.set_breaks(vec![0.5]);
            }
        }
        assert!(l.template_switch_s().is_some());
        assert_eq!(l.breaks(), &[0.5]);
    }

    /// A listen to `parts`, each a watch at 28,800 bph for so many seconds
    /// or a digital silence, seen by `then` after every 20 ms.
    fn heard_in_turn(
        parts: &[(bool, f64)],
        mut then: impl FnMut(&mut LiveAnalyzer),
    ) -> LiveAnalyzer {
        let mut l = LiveAnalyzer::new(48_000, LiveConfig::default());
        for &(watch, duration_s) in parts {
            let cfg = SynthConfig {
                duration_s,
                ..Default::default()
            };
            let mut sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
            if !watch {
                sound.fill(0.0);
            }
            for c in sound.chunks(960) {
                l.push(c);
                then(&mut l);
            }
        }
        l
    }

    /// The beats before `s` seconds, and the windows, to the bit.
    fn read_before(l: &LiveAnalyzer, s: f64) -> (Vec<(i64, u64)>, Vec<String>) {
        let beats = l.beats.iter().filter(|b| b.time < s);
        let amp = l.amp.iter().filter(|w| w.end_s < s);
        (
            beats.map(|b| (b.index, b.time.to_bits())).collect(),
            amp.map(|w| format!("{w:?}")).collect(),
        )
    }

    /// A watch heard again after a long silence has its template built
    /// again (#3644, Norm 263): it reads as it does heard alone, and what
    /// was read before the silence stays to the bit. A day of beats before
    /// it is not copied to do it, and the beats before the lock are said to
    /// stand.
    #[test]
    fn a_watch_heard_again_after_a_silence_has_its_template_built_again() {
        const DAY: i64 = 86_400 * 8;
        let (mut before, mut copied, mut gen_was) = (None, None, 0);
        // Silent for longer than what is copied from before the lock.
        const BACK_S: f64 = 10.0 + EARLIER_S + 8.0;
        let parts = [(true, 10.0), (false, BACK_S - 10.0), (true, 80.0)];
        let l = heard_in_turn(&parts, |l| {
            let t = l.duration_s();
            if before.is_none() && t >= 17.0 {
                let first = l.beats[0];
                let day = (-DAY..0).map(|k| Beat {
                    index: first.index + k,
                    time: first.time + k as f64 * 0.125,
                    ..first
                });
                l.beats.splice(..0, day);
                before = Some(read_before(l, BACK_S));
            }
            if let Some(sh) = &l.rebuild.shadow {
                copied = copied.max(Some(sh.live.beats.len()));
                gen_was = l.past_gen();
            }
        });
        assert!(l.template_switch_s().is_some(), "taken over");
        assert_eq!(l.template_rebuild_given_up(), None);
        assert_eq!(Some(read_before(&l, BACK_S)), before);
        assert!(copied.is_some_and(|n| n < 3_000), "{copied:?} beats copied");
        let (was, now, from_s) = l.past_since();
        assert_eq!((was, now), (gen_was, l.past_gen()));
        assert!((0.0..=4.0).contains(&(from_s - BACK_S)), "{from_s}");
        assert_eq!(l.template_stands_to_s(), from_s);
        assert_eq!(l.jumps().len(), 1, "no reading crosses the silence");
        let alone = heard_in_turn(&[(true, 80.0)], |_| {});
        let from = l.beats.partition_point(|b| b.time < BACK_S);
        assert!(l.beats[from].index > l.beats[from - 1].index);
        assert!(l.beats.len() - from + 35 >= alone.beats.len());
        for b in &l.beats[from..] {
            let i = alone
                .beats
                .partition_point(|a| a.time < b.time - BACK_S - 0.05);
            let off = alone.beats[i].time + BACK_S - b.time;
            assert!(off.abs() < 1e-5, "{off} s off at {}", b.time);
        }
    }

    /// The sound read again is answered anew (#3528): the answers it gave
    /// at first go with that read, and those before the lock stand.
    #[test]
    fn sound_read_again_is_answered_anew() {
        use crate::sound_answers::{Answer, SoundAnswers};
        const BACK_S: f64 = 40.0;
        let mut turned = false;
        let l = heard_in_turn(&[(true, 20.0), (false, 20.0), (true, 80.0)], |l| {
            if !turned && l.duration_s() >= BACK_S + 40.0 {
                assert_eq!(l.template_switch_s(), None);
                let all = vec![Answer::NoWatch; l.sound_answers().len()];
                l.sound_answers = SoundAnswers::from_answers(all);
                turned = true;
            }
        });
        assert!(turned && l.template_switch_s().is_some());
        let k = |t: f64| (t / crate::sound_answers::ANSWER_EVERY_S) as usize;
        let a = l.sound_answers();
        assert!(a[..k(BACK_S)].iter().all(|x| *x == Answer::NoWatch));
        assert!(a[k(BACK_S)..].iter().all(|x| *x != Answer::NoWatch));
        assert!(a[k(BACK_S + 20.0)..].iter().all(|x| *x == Answer::Watch));
    }

    /// A quiet watch's sound is read again once: read a second time, only
    /// from a minute after its lock, the beats of that minute were lost
    /// (#3980).
    #[test]
    fn a_quiet_watch_heard_for_minutes_keeps_every_minutes_beats() {
        let cfg = SynthConfig {
            bph: 21_600,
            duration_s: 200.0,
            snr_db: 14.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        let mut l = LiveAnalyzer::new(cfg.sample_rate, LiveConfig::default());
        for c in audio.samples.chunks(4800) {
            l.push(c);
        }
        assert!(l.template_switch_s().is_some(), "read again");
        // Six beats a second, and hardly one missed.
        for from in (0..180).step_by(20).map(f64::from) {
            let heard = |b: &&Beat| b.is_good() && (from..from + 20.0).contains(&b.time);
            let n = l.beats().iter().filter(heard).count();
            assert!(n > 110, "{n} of 120 beats from {from} s");
        }
    }

    /// A copy that has caught up holding `kept` of the 100 good beats heard
    /// since the lock, and 10 noisy ones, locked on at `bph`, or on to nothing with `None`:
    /// the listen just before it would take over, and just after.
    fn caught_up_with(kept: usize, bph: Option<u32>) -> [LiveAnalyzer; 2] {
        let cfg = SynthConfig {
            duration_s: 60.0,
            ..Default::default()
        };
        let mut l = LiveAnalyzer::new(cfg.sample_rate, LiveConfig::default());
        for c in generate(&cfg, |_| 280.0, |_| 0.0).samples.chunks(4800) {
            l.push(c);
            if l.rebuild.shadow.is_some() {
                break;
            }
        }
        let sh = l.rebuild.shadow.as_mut().expect("a copy reads");
        let since = sh.from_s;
        l.beats.retain(|b| b.time >= since && b.is_good());
        l.beats.truncate(100);
        assert_eq!(l.beats.len(), 100);
        sh.live.beats = l.beats[..kept].to_vec();
        // And ten noisy ones, which count for nothing.
        let last = l.beats[kept - 1];
        sh.live.beats.extend((1..=10).map(|k| Beat {
            index: last.index + k,
            time: last.time + 0.125 * k as f64,
            quality: 0.0,
        }));
        sh.live.bph = bph;
        if bph.is_none() {
            sh.live.template = None;
        }
        (sh.at, sh.pending) = (0, Vec::new());
        let before = l.clone();
        l.catch_up(0);
        assert!(l.rebuild.shadow.is_none());
        [before, l]
    }

    /// The sound read again takes over with 95 in 100 of the good beats,
    /// not with 94, nor with those once it has lost its lock. At another
    /// rate the count doesn't hold it back (Norm on #4030). Refused, it
    /// leaves the listen as it was.
    #[test]
    fn a_second_read_needs_95_in_100_of_the_beats() {
        let same = Some(28_800);
        for (kept, bph, takes) in [
            (95, same, true),
            (94, same, false),
            (94, None, false),
            (50, Some(14_400), true),
        ] {
            let case = format!("{kept} at {bph:?}");
            let [before, l] = caught_up_with(kept, bph);
            assert_eq!(l.template_switch_s().is_some(), takes, "{case}");
            let good = l.beats.iter().filter(|b| b.is_good()).count();
            assert_eq!(good, if takes { kept } else { 100 }, "{case}");
            if !takes {
                assert_eq!(l.template_rebuild_given_up(), Some(KEPT_BEATS));
                assert!(l.template == before.template, "{case}");
                let held = |l: &LiveAnalyzer| format!("{:?}", (&l.locks, &l.breaks, l.bph));
                assert_eq!(held(&l), held(&before), "{case}");
                assert!(!kept_caveat(&l), "{case}");
            }
        }
    }

    /// The most good beats that went in one push of `sound`, fed 0.1 s at a
    /// time.
    fn most_lost(sound: &[f32]) -> usize {
        let mut l = LiveAnalyzer::new(48_000, LiveConfig::default());
        let (mut held, mut lost) = (0, 0);
        for c in sound.chunks(4800) {
            l.push(c);
            let n = l.beats.iter().filter(|b| b.is_good()).count();
            lost = lost.max(held.max(n) - n);
            held = n;
        }
        lost
    }

    /// The sound read again takes over only where it hears about as many
    /// beats (#4030). At 10 dB the copy lost its lock part way, and 279
    /// good beats went at once.
    #[test]
    fn a_second_read_that_hears_fewer_beats_never_takes_over() {
        let cfg = SynthConfig {
            bph: 21_600,
            duration_s: 240.0,
            snr_db: 10.0,
            seed: 3,
            rate_s_per_day: 5.0,
            beat_error_ms: 0.4,
            ..Default::default()
        };
        // At a quiet room's level on the card, 0.003 of full scale.
        let level = 0.003 / (crate::synth::noise_rms(cfg.snr_db) * crate::synth::SCALE);
        let sound = generate(&cfg, |_| 280.0, |_| 0.0).samples;
        let sound: Vec<f32> = sound.iter().map(|x| x * level as f32).collect();
        let lost = most_lost(&sound);
        assert!(lost <= 20, "{lost} beats went at once");
    }

    /// A copy that takes over with its lock let go leaves the next lock to
    /// be read again; one with a lock has had its turn.
    #[test]
    fn the_next_lock_after_a_takeover_with_none_is_read_again() {
        for held in [true, false] {
            let mut l = heard(20.0, |_, _| {});
            let mut copy = l.clone();
            copy.forget_rebuild();
            if !held {
                copy.template = None;
            }
            l.take_over(copy, 0.0);
            assert_eq!(l.rebuild.done, held);
        }
    }

    /// A watch lifted off before its first chunk is whole, three times
    /// over: nothing takes over, and the sound gathered is let go.
    #[test]
    fn a_watch_lifted_off_early_has_nothing_built_again() {
        let on_off = [(true, 15.0), (false, 8.0)];
        let mut gathered = 0;
        let l = heard_in_turn(&on_off.repeat(3), |l| {
            assert_eq!(l.template_switch_s(), None);
            gathered = gathered.max(l.rebuild.gather.as_ref().map_or(0, |g| g.1.len()));
        });
        assert!((1..=24 * 48_000).contains(&gathered), "{gathered} samples");
        assert_eq!(l.template_rebuild_given_up(), None);
    }

    /// The caveat of a template kept is said of the readings in the lock
    /// that kept it, not of a watch heard after it.
    #[test]
    fn the_caveat_of_a_template_kept_is_its_locks_alone() {
        let l = heard_in_turn(&[(true, 70.0), (false, 8.0), (true, 70.0)], |l| {
            if l.duration_s() < 70.0 {
                for w in l.rebuild.shadow.iter_mut().flat_map(|s| &mut s.live.amp) {
                    w.even_deg = None;
                }
            }
        });
        assert!(l.template_switch_s().is_some());
        let kept = |t| (l.reading_at(t, 10.0).caveats).contains(&Caveat::LockTemplateKept);
        assert!(kept(60.0) && !kept(140.0));
    }

    /// The caller's pause goes back from a false lock to the watch's
    /// (#2112): what was gathered or read again of the false lock is let
    /// go and never takes over, and the watch keeps the template it had,
    /// built again or not.
    #[test]
    fn a_false_lock_let_go_never_takes_over() {
        for (watch_s, lure_s) in [(30.0, 20.0), (70.0, 20.0), (70.0, 52.0)] {
            let case = format!("{watch_s} s, then a false lock for {lure_s} s");
            let mut l = heard_in_turn(&[(true, watch_s)], |_| {});
            let template = l.template.clone();
            let cfg = SynthConfig {
                duration_s: lure_s,
                bph: 72_000,
                ..Default::default()
            };
            l.push(&vec![0.0; 8 * 48_000]);
            l.push(&generate(&cfg, |_| 280.0, |_| 0.0).samples);
            assert_eq!(l.bph, Some(72_000), "{case}");
            assert!(l.gathering(), "{case}");
            assert_eq!(l.rereading(), lure_s > 47.0, "{case}");
            l.settle();
            assert_eq!(l.bph, Some(28_800), "{case}");
            assert!(!l.gathering() && l.template == template, "{case}");
            let cfg = SynthConfig {
                duration_s: 70.0,
                ..Default::default()
            };
            l.push(&generate(&cfg, |_| 280.0, |_| 0.0).samples);
            assert!(l.beats.iter().any(|b| b.time < 20.0), "{case}");
        }
    }

    /// A copy that reads both sides in far fewer windows doesn't take
    /// over: live keeps its template, says why, and its readings carry the
    /// caveat.
    #[test]
    fn a_copy_that_reads_fewer_sides_is_refused_with_its_caveat() {
        let l = heard(80.0, |l, _| {
            if let Some(sh) = l.rebuild.shadow.as_mut() {
                for w in &mut sh.live.amp {
                    w.even_deg = None;
                }
            }
        });
        assert_eq!(l.template_switch_s(), None);
        assert!(!l.gathering() && l.kept_lock_template());
        assert_eq!(l.template_rebuild_given_up(), Some(KEPT_LOCK));
        assert!(kept_caveat(&l));
    }

    /// The reading held from before a beat rate change (#1949) is still
    /// there to go back to after the takeover, every beat with it.
    #[test]
    fn a_reading_held_survives_the_takeover() {
        let mut set = false;
        let mut l = heard(100.0, |l, t| {
            if !set && t >= 20.0 {
                set = true;
                l.set_bph(Some(14_400));
            }
        });
        assert!(l.template_switch_s().is_some() && l.holds_reading());
        assert!(l.set_bph(None));
        assert_eq!(l.bph(), Some(28_800));
        assert!(l.beats[0].time < 5.0 && l.beats.len() > 700);
    }

    /// Setting the rate Auto found, while the copy reads, reaches the copy.
    #[test]
    fn a_rate_set_while_reading_again_survives_the_takeover() {
        let mut set = false;
        let l = heard(80.0, |l, _| {
            if !set && l.rebuild.shadow.is_some() {
                set = true;
                let bph = l.bph;
                assert!(l.set_bph(bph));
            }
        });
        assert!(set && l.template_switch_s().is_some());
        assert_eq!(l.cfg.analysis.bph, Some(28_800));
    }

    #[test]
    fn the_beats_move_by_their_median_and_their_count_by_its_median() {
        let at = |t: f64, index: i64| Beat {
            time: t,
            index,
            quality: 1.0,
        };
        let old: Vec<Beat> = (0..10).map(|i| at(i as f64 * 0.2, i)).collect();
        let new: Vec<Beat> = (0..10)
            .map(|i| at(i as f64 * 0.2 + 0.0003, i + 1))
            .collect();
        let (dt, di) = moved(&old, &new).unwrap();
        assert!((dt - 0.0003).abs() < 1e-12 && di == 1, "{dt} {di}");
        assert_eq!(moved(&old, &[at(5.0, 0)]), None);
    }

    /// The count moves by the median of the beats' moves: with two of
    /// ten not moving it is still 1, where the least would be 0 (Vernon
    /// 28 on #2273).
    #[test]
    fn the_count_moves_by_its_median_not_its_least() {
        let at = |t: f64, index: i64| Beat {
            time: t,
            index,
            quality: 1.0,
        };
        let old: Vec<Beat> = (0..10).map(|i| at(i as f64 * 0.2, i)).collect();
        let new: Vec<Beat> = (0..10)
            .map(|i| at(i as f64 * 0.2 + 0.0003, i + i64::from(i >= 2)))
            .collect();
        assert_eq!(moved(&old, &new).map(|m| m.1), Some(1));
    }

    /// The takeover is refused when the sound read again gives both sides
    /// in a share of the windows lower by more than 2 SE (#1500, Walter's
    /// run 11): the lock's template read 7 of 10 windows there, the first
    /// chunk's 1 of 11.
    #[test]
    fn a_template_that_reads_fewer_sides_does_not_take_over() {
        let win = |a: f64, both: bool| AmplitudeWindow {
            start_s: a,
            end_s: a + 2.0,
            even_deg: both.then_some(300.0),
            odd_deg: Some(330.0),
            beat_error_ms: None,
            beat_error_unlock_ms: None,
            even_unlock_ms: None,
            odd_unlock_ms: None,
            even_drop_ms: None,
            odd_drop_ms: None,
            extra: None,
            sound_1: [f32::NAN; 2],
        };
        let run = |from: f64, n: usize, k: usize| -> Vec<AmplitudeWindow> {
            (0..n).map(|i| win(from + 2.0 * i as f64, i < k)).collect()
        };
        // Windows before the stretch read again don't count.
        let mut old = run(0.0, 20, 0);
        old.extend(run(40.0, 10, 7));
        assert!(crate::amplitude::reads_fewer_sides(&old, &run(41.0, 11, 1)));
        assert!(!crate::amplitude::reads_fewer_sides(
            &old,
            &run(41.0, 11, 5)
        ));
        assert!(!crate::amplitude::reads_fewer_sides(
            &old,
            &run(41.0, 10, 10)
        ));
        assert!(!crate::amplitude::reads_fewer_sides(&old, &[]));
    }
}
