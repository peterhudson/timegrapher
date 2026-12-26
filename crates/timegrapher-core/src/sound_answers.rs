//! Whether the beats' sound is a watch's, answered once as a take is heard
//! (#3528): one answer at each half second of the take's own time, on every
//! beat's sound over the look back a 10 s reading judges its beats by
//! ([`crate::session::scatter_look_back`], 15 to 20 s). The take's one
//! sample of beat sound ([`crate::sound_sample`]) thins as the take grows,
//! so a verdict asked of it turned later, with nothing new heard of the
//! stretch, and past about 13 minutes it held too few beats of any 10 s
//! reading to answer. An answer here never changes once given, unless its
//! sound is read again ([`SoundAnswers::back_to`]). Live and
//! the file's reader both give them, here (Norm 262's ruling on #3528).

use crate::amplitude::AmplitudeConfig;
use crate::beats::Beat;
use crate::clean::Cuts;
use crate::session::scatter_look_back;
use std::collections::VecDeque;

/// An answer each this many seconds of the take, from its start.
pub const ANSWER_EVERY_S: f64 = 0.5;

/// The share of a long look back's answers that must say a watch: half.
/// Noise says yes about one time in nine, so any one yes would be too few.
pub const WATCH_SHARE: f64 = 0.5;

/// How much older than a reading's end its newest answer may be, seconds:
/// while listening, an answer waits for its beats to settle
/// ([`crate::live`]), and none is given while no beats come in. A take
/// read whole has one at every half second.
const LATEST_S: f64 = 5.0;

/// One answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The sound couldn't be judged, or wasn't asked: no beats were there,
    /// or they scatter like noise, as beats across a jump do too.
    NotKnown,
    /// The beats' averaged sound shows no unlock and no drop.
    NoWatch,
    /// It shows one, or the beats' timing alone says a watch.
    Watch,
}

impl Answer {
    /// The letter a kept answer is written as.
    fn letter(self) -> u8 {
        match self {
            Answer::NotKnown => b'?',
            Answer::NoWatch => b'n',
            Answer::Watch => b'y',
        }
    }
}

/// `answers` as they are kept: a letter each, y, n or ?.
pub fn letters(answers: &[Answer]) -> Vec<u8> {
    answers.iter().map(|a| a.letter()).collect()
}

/// The answers [`letters`] wrote; None for anything else.
pub fn from_letters(raw: &[u8]) -> Option<Vec<Answer>> {
    raw.iter()
        .map(|b| {
            [Answer::NotKnown, Answer::NoWatch, Answer::Watch]
                .into_iter()
                .find(|a| a.letter() == *b)
        })
        .collect()
}

/// A take's answers, the k-th at k times [`ANSWER_EVERY_S`], and the
/// windows of the beats the next ones are given on.
#[derive(Debug, Clone, Default)]
pub struct SoundAnswers {
    answers: Vec<Answer>,
    /// Each clean beat's envelope window, its time and side.
    windows: VecDeque<(f64, bool, Vec<f32>)>,
    /// Where the windows held start: those before it are gone, seconds.
    gone_to: f64,
}

/// How an answer is worked out, the same for live and a file.
#[derive(Clone, Copy)]
pub struct Asked<'a> {
    pub fs: f64,
    pub bph: u32,
    /// [`crate::session::window_part_s`].
    pub part_s: f64,
    pub cfg: &'a AmplitudeConfig,
}

/// When the k-th answer was given.
fn at(k: usize) -> f64 {
    k as f64 * ANSWER_EVERY_S
}

/// Where the answer at `t` looks back to: cut at the take's start alone,
/// so a file read before its breaks are known answers as live does.
fn back(t: f64) -> f64 {
    scatter_look_back(t, t, 0.0)
}

impl SoundAnswers {
    /// Go on from the `answers` a log holds.
    pub fn from_answers(answers: Vec<Answer>) -> Self {
        Self {
            answers,
            ..Self::default()
        }
    }

    pub fn answers(&self) -> &[Answer] {
        &self.answers
    }

    pub fn into_answers(self) -> Vec<Answer> {
        self.answers
    }

    /// A clean beat at `t` on side `even`, with its envelope window. In
    /// time order, each after [`Self::settle`] up to it.
    pub fn push(&mut self, t: f64, even: bool, window: &[f32]) {
        self.windows.push_back((t, even, window.to_vec()));
    }

    /// Give every answer not given yet up to `to_s`: `beats` are the
    /// take's, settled up to there, in time order.
    pub fn settle(&mut self, to_s: f64, beats: &[Beat], how: Asked) {
        while at(self.answers.len()) <= to_s {
            let t = at(self.answers.len());
            let from = back(t);
            while self.windows.front().is_some_and(|w| w.0 < from) {
                self.windows.pop_front();
            }
            self.gone_to = self.gone_to.max(from);
            let run = &beats[crate::session::stretch_beats(beats, from, t)];
            self.answers.push(self.answer(from, t, run, how));
        }
    }

    fn answer(&self, from: f64, t: f64, run: &[Beat], how: Asked) -> Answer {
        let [first, .., last] = run else {
            return Answer::NotKnown;
        };
        let cuts = Cuts::new(None, &[], &[]);
        let fits = crate::session::scatter_windows(&cuts, run, how.bph, from, t, how.part_s);
        let jitter = crate::session::scatter_jitter_us(&fits);
        if jitter.is_some() {
            // Under the doubt, with no beats missing, the timing alone says
            // a watch. The few beats found near the floor can keep time
            // while their sound shows none, so there it is asked.
            let found = run.len() as f64 * 3600.0 / (how.bph as f64 * (t - from));
            if !crate::measure::beats_missing(found)
                && !crate::measure::beat_sound_needed(jitter, how.bph, true)
            {
                return Answer::Watch;
            }
            // Scattered like noise, no reading asks the sound, and asking
            // it of a quiet take's every half second made it 6 to 9%
            // longer to read.
            if !crate::measure::watch_heard(jitter, how.bph, true) {
                return Answer::NotKnown;
            }
        }
        // Read again from here, with some of the sound before it gone: a
        // part of the look back could answer other than the whole did.
        if from < self.gone_to {
            return Answer::NotKnown;
        }
        let windows: Vec<(f64, bool, &[f32])> = (self.windows.iter())
            .filter(|w| w.0 <= t)
            .map(|w| (w.0, w.1, w.2.as_slice()))
            .collect();
        match crate::measure::stretch_beat_sound(
            &windows, first.time, last.time, how.fs, how.bph, how.cfg,
        ) {
            None => Answer::NotKnown,
            Some(false) => Answer::NoWatch,
            Some(true) => Answer::Watch,
        }
    }

    /// The sound from `from_s` on is read again: its answers are given
    /// anew. Until a look back holds only windows still here, the timing
    /// alone can say yes, and no other answer is known.
    pub fn back_to(&mut self, from_s: f64) {
        let kept = (0..self.answers.len()).take_while(|&k| at(k) < from_s);
        self.answers.truncate(kept.count());
        self.windows.retain(|w| w.0 < from_s);
        self.gone_to = self.gone_to.min(from_s);
    }

    /// The beats from `a` to `b` are let go, and the answers that heard
    /// them with them.
    pub fn let_go(&mut self, a: f64, b: f64) {
        forget(&mut self.answers, a, b);
        self.windows.retain(|w| !(a <= w.0 && w.0 < b));
    }
}

/// Forget the `answers` whose look back holds sound from `a` to `b`.
pub fn forget(answers: &mut [Answer], a: f64, b: f64) {
    for (k, x) in answers.iter_mut().enumerate() {
        if back(at(k)) < b && at(k) >= a {
            *x = Answer::NotKnown;
        }
    }
}

/// Whether the beats' sound over the look back from `from_s` to `end_s`
/// (audio seconds) is a watch's, from a take's `answers`; None where none
/// is known, so the take's sample is asked. A look back no longer than an
/// answer's own takes the newest answer at or before its end; a longer one
/// those lying wholly inside it, a watch where [`WATCH_SHARE`] of those
/// known say so. An answer whose look back crosses one of the `cuts` (the
/// breaks in the sound, audio seconds, in time order) or touches a mask is
/// not used, nor, for the newest, one from before a cut the look back
/// starts after. A jump in the beats is no cut: the reading's own look back
/// goes on past it.
pub fn verdict(
    answers: &[Answer],
    (from_s, end_s): (f64, f64),
    cuts: &[f64],
    masked: &[(f64, f64)],
) -> Option<bool> {
    let newest = ((end_s / ANSWER_EVERY_S).floor() as usize).min(answers.len().checked_sub(1)?);
    let late = end_s - at(newest) > LATEST_S;
    // No cut from where the answer looks back to, up to `to`.
    let clear = |k: usize, to: f64| {
        let (a, b) = (back(at(k)), at(k));
        cuts.get(cuts.partition_point(|&c| c <= a))
            .is_none_or(|&c| c > to)
            && !masked.iter().any(|m| m.0 < b && m.1 > a)
    };
    if from_s >= back(end_s) {
        return match answers[newest] {
            Answer::NotKnown => None,
            _ if late || !clear(newest, end_s) => None,
            a => Some(a == Answer::Watch),
        };
    }
    let first = (0..=newest).rev().take_while(|&k| back(at(k)) >= from_s);
    let (mut yes, mut known) = (0usize, 0usize);
    for k in first.filter(|&k| answers[k] != Answer::NotKnown && clear(k, at(k))) {
        known += 1;
        yes += usize::from(answers[k] == Answer::Watch);
    }
    (known > 0).then_some(yes as f64 >= WATCH_SHARE * known as f64)
}

#[cfg(test)]
#[path = "sound_answers_tests.rs"]
mod tests;
