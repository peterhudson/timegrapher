//! The beat templates a read is tracked on ([`detect_for`]): one shared
//! by both sides, and on a co-axial one for each side as well (#2616).
//!
//! A Swiss lever's two sides share one shape: the same balance swings the
//! same arc each way through the same lever, so one template, the median of
//! both sides' beats, matches either. A co-axial's sides differ by design:
//! one side takes its impulse straight from the escape wheel, the other
//! through the lever. A template shared by both is then a blend, and one
//! side's sounds can line up with the other side's part of it; on an Omega
//! 3861 about a quarter of the Tick's beats were timed on a sound 2.2 ms
//! before the rest. So on a co-axial each side is also given a template of
//! its own, cut from that side's beats where the shared one is built, once
//! they are lined up on one sound ([`side_templates`]). Each beat is then
//! timed where its own side's template matches it best ([`onto_own_side`]).
//! A lever is read with the shared template alone.

use crate::beats::{
    detect_carried, drop_looking_back, drop_offset, median_template, median_window,
    side_drop_offset, track_peaks, Beat, ReadOn, DROP_BLOCK_S, PASS1_GATE_S, POST_S, PRE_S,
    SIDE_SOUND_GAP_S,
};
use crate::dsp::{correlate, parabolic};
use crate::escapement::Escapement;

/// The two sides' templates, by the parity of the beat index in the read
/// they were cut from: `[even, odd]`. A later read numbers its beats
/// afresh, so which template goes with which of its sides is found again
/// in each block ([`onto_own_side`]).
pub type Sides = [Vec<f32>; 2];

/// How far a beat may move to where its own side's template matches it
/// best, seconds ([`onto_own_side`]): a co-axial's last two sounds are 2 to
/// 3 ms apart, and a beat may have been found on either.
pub const SIDE_REACH_S: f64 = 0.005;

/// How high a later sound of a co-axial's side must stand against its
/// highest to be its drop: the 8500's Tock has its last at 0.54 to 0.70, so
/// at a lever's share, 0.6 ([`crate::beats::DROP_SHARE`]), where the sound
/// starts decided which of the two was the drop (Norm on #2616).
pub(crate) const SIDE_DROP_SHARE: f32 = 0.5;

/// How far the sound must fall before a co-axial side's last sound, as a
/// share of it, where its highest would else be found alone
/// ([`side_drop_offset`]): it falls to 0.37 to 0.62 on the 8500's Tock, and
/// at a lever's 0.5 ([`crate::beats`]) nine minutes of a take had no
/// amplitude (Norm on #4148).
pub(crate) const SIDE_ALONE_DIP: f32 = 0.65;

/// The most times a side's beats are put on their own template's match
/// before it is taken as it is ([`lined_up`]).
const LINE_UP_ROUNDS: usize = 8;

/// The fewest good beats of a side to cut its template from.
const SIDE_TEMPLATE_MIN: usize = 5;

/// The most beats of a side a template is cut from, spread through the
/// sound, in pass 1 and for a side's own template alike.
const SIDE_TEMPLATE_MAX: usize = 1000;

/// The templates a read's beats are tracked on: the one both sides
/// share, and on a co-axial each side's own ([`side_templates`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub shared: Vec<f32>,
    pub sides: Option<Sides>,
    /// Where pass 1 took a side's drop from an earlier group of sounds than
    /// the one its drop rule picked ([`crate::beats::drop_looking_back`]):
    /// how long after the template's drop the picked sound lies, seconds,
    /// one value for each side that did, in no side's order. Every read on
    /// the template tracks its beats on [`Template::track`] and leaves the
    /// sound each value puts after them out of where each side's drop is
    /// picked ([`crate::beats::onto_the_drop`]), never moving a beat onto
    /// another sound for it, so a read live and a saved one decide alike
    /// (#3197).
    pub late: Vec<f64>,
    /// Where pass 1 found a late sound (`late`), the template the beats
    /// are tracked on: the same windows as `shared`, running on to the
    /// latest late sound and [`crate::beats::POST_S`] past it, so the
    /// tracking matches the late sound where it lies and lines the beats
    /// up on the drop before it (Norm on #3206). The figures are read on
    /// `shared`. None where there is no late sound.
    pub track: Option<Vec<f32>>,
}

/// A template both sides share, with none of their own.
impl From<Vec<f32>> for Template {
    fn from(shared: Vec<f32>) -> Self {
        Template {
            shared,
            sides: None,
            late: Vec::new(),
            track: None,
        }
    }
}

impl Template {
    /// This template with each side's own ([`side_templates`]), cut from
    /// the sound it was cut from, `env` at `bph`, as [`detect_for`] cuts
    /// them: from a pass that grades no quiet stretch by its own sound
    /// ([`ReadOn::for_template`]). Live keeps them whatever it reads for, so
    /// that a co-axial picked while listening is timed as one picked before
    /// it was.
    pub(crate) fn with_sides(mut self, env: &[f32], fs: f64, bph: u32) -> Template {
        if self.sides.is_none() {
            let env = &env[crate::beats::sound_onset(env, fs).unwrap_or(0)..];
            let on = ReadOn {
                for_template: true,
                ..Default::default()
            };
            let (beats, ..) = detect_carried(env, fs, bph, &self, on);
            self.sides = side_templates(env, fs, &beats);
        }
        self
    }

    /// This template as `escapement` is read on it: a lever on the shared
    /// one alone.
    pub(crate) fn read_for(&self, escapement: Escapement) -> Template {
        Template {
            sides: self.sides.clone().filter(|_| escapement.is_co_axial()),
            ..self.clone()
        }
    }

    /// The beats of `env`, `off` seconds into the take, tracked on these
    /// templates as listening reads on once it has locked on to them
    /// ([`crate::beats::ReadOn`]).
    pub fn detect_after_at(&self, env: &[f32], fs: f64, bph: u32, off: f64) -> Vec<Beat> {
        let on = ReadOn {
            off,
            locked: true,
            ..Default::default()
        };
        detect_carried(env, fs, bph, self, on).0
    }

    /// The beats of `env`, `off` seconds into a file, tracked on these
    /// templates, with the level and the watch's line carried from an
    /// earlier read, and those this read leaves
    /// ([`crate::beats::detect_carried`]).
    pub(crate) fn detect_carried(
        &self,
        env: &[f32],
        fs: f64,
        bph: u32,
        level: Option<f32>,
        off: f64,
        carried: Option<crate::beats::Carried>,
    ) -> (Vec<Beat>, Option<f32>, Option<crate::beats::Carried>) {
        let on = ReadOn {
            off,
            level,
            carried,
            ..Default::default()
        };
        detect_carried(env, fs, bph, self, on)
    }
}

/// What [`detect_for`] finds: the beats, the templates they were tracked
/// on, and the level to carry on to the sound after
/// ([`crate::beats::detect_carried`]).
#[derive(Debug, Clone)]
pub struct Detected {
    pub beats: Vec<Beat>,
    pub template: Template,
    pub level: Option<f32>,
    /// The watch's line the last read left, on `env`'s clock
    /// ([`crate::beats::Carried`]).
    pub(crate) line: Option<crate::beats::Carried>,
}

/// The template to track beats on past the latest of `late`
/// ([`Template::track`]), from the windows at `times`; None with no late
/// sound.
fn tracking(env: &[f32], fs: f64, times: &[f64], late: &[f64]) -> Option<Vec<f32>> {
    let l = late.iter().copied().reduce(f64::max)?;
    median_window(env, fs, times, PRE_S, l + POST_S)
}

/// Find every beat ([`crate::beats::detect`]) of a take read for
/// `escapement`: on a co-axial the last pass is read again with each
/// side's own template ([`side_templates`]), cut from its beats.
pub fn detect_for(env: &[f32], fs: f64, bph: u32, escapement: Escapement) -> Detected {
    detect_looking_back(env, fs, bph, escapement, true)
}

/// [`detect_for`] without looking back from the drop for an earlier group
/// of sounds (`late` empty), as on its first seconds live builds its
/// template: a decision on a few seconds of beats is not one to make
/// (Norm on #3206). From the template built again on the first chunk on,
/// live looks back as a file does.
pub(crate) fn detect_for_first_seconds(
    env: &[f32],
    fs: f64,
    bph: u32,
    escapement: Escapement,
) -> Detected {
    detect_looking_back(env, fs, bph, escapement, false)
}

fn detect_looking_back(
    env: &[f32],
    fs: f64,
    bph: u32,
    escapement: Escapement,
    look_back: bool,
) -> Detected {
    let done = |beats, template, level, line| Detected {
        beats,
        template,
        level,
        line,
    };

    let beat = 3600.0 / bph as f64;
    // Pass 1: maxima, used only to build the template.
    let (coarse, _) = track_peaks(env, fs, beat, Some(PASS1_GATE_S), None);
    let heard_any = coarse.iter().any(|c| c.1 > 0.0);
    let sides = [0, 1].map(|side| {
        // A maximum of nothing is no beat: in digital silence pass 1 still
        // follows the beat, and a template built on its picks there would
        // be a template of silence (#782). Sound that is all silence keeps
        // every pick, as there is nothing else to build one from.
        let times: Vec<f64> = coarse
            .iter()
            .skip(side)
            .step_by(2)
            .filter(|c| c.1 > 0.0 || !heard_any)
            .map(|c| c.0)
            .collect();
        on_the_drop(env, fs, times, 2.0 * beat)
    });
    let back = if look_back {
        looking_back([&sides[0].2, &sides[1].2])
    } else {
        [None, None]
    };
    let late: Vec<f64> = back.iter().flatten().copied().collect();
    let sample: Vec<f64> = (sides.iter().zip(back))
        .flat_map(|((times, drop, _), b)| times.iter().map(move |t| t + drop - b.unwrap_or(0.0)))
        .collect();
    // Sound too short for a beat's window has no template, so no beats:
    // an empty template, never one of NaN (#1210).
    let Some(shared) = median_template(env, fs, &sample) else {
        return done(Vec::new(), Template::from(Vec::new()), None, None);
    };
    let track = tracking(env, fs, &sample, &late);
    let template = Template {
        shared,
        sides: None,
        late,
        track,
    };
    let read = |template: &Template, carried, for_template| {
        let on = ReadOn {
            carried,
            for_template,
            ..Default::default()
        };
        detect_carried(env, fs, bph, template, on)
    };
    let (beats, level, line) = read(&template, None, true);
    // Pass 2 lines the beats up more closely than the maxima did, so a
    // template rebuilt from its beats is sharper for the final pass. It is
    // the watch's sound, so it is cut from every beat the track took as
    // good, slid ones too ([`Beat::is_tracked`]), as a beat's sound is.
    let good: Vec<f64> = beats
        .iter()
        .filter(|b| b.is_tracked())
        .map(|b| b.time)
        .collect();
    let step = (good.len() / 2000).max(1);
    let sample: Vec<f64> = good.into_iter().step_by(step).collect();
    if sample.len() < 10 {
        return done(beats, template, level, line);
    }
    let Some(shared) = median_template(env, fs, &sample) else {
        return done(beats, template, level, line);
    };
    let track = tracking(env, fs, &sample, &template.late);
    let template = Template {
        shared,
        track,
        ..template
    };
    // The sides are cut from a pass of their own; without enough beats for
    // them a co-axial is read on the shared template, as a lever is.
    if escapement.is_co_axial() {
        let (beats, _, line) = read(&template, line, true);
        if let Some(sides) = side_templates(env, fs, &beats) {
            let template = Template {
                sides: Some(sides),
                ..template
            };
            let (beats, level, line) = read(&template, line, false);
            return done(beats, template, level, line);
        }
    }
    let (beats, level, line) = read(&template, line, false);
    done(beats, template, level, line)
}

/// A side's beat times `times`, at most [`SIDE_TEMPLATE_MAX`] of them
/// spread through the sound, with where their drop lies after each: where
/// [`drop_offset`] finds it on the median of their windows, as wide before
/// as after (0 for fewer than 3), seconds, and the earlier groups looked
/// for back from there at `osc_period_s` ([`drop_looking_back`]).
fn on_the_drop(
    env: &[f32],
    fs: f64,
    times: Vec<f64>,
    osc_period_s: f64,
) -> (Vec<f64>, f64, Vec<(f64, bool)>) {
    let step = (times.len() / SIDE_TEMPLATE_MAX).max(1);
    let times: Vec<f64> = times.into_iter().step_by(step).collect();
    let origin = (PRE_S * fs).round() as usize;
    let picked = (times.len() >= 3)
        .then(|| median_window(env, fs, &times, PRE_S, PRE_S))
        .flatten()
        .and_then(|wide| drop_offset(&wide, fs, origin));
    let groups = picked.map_or(Vec::new(), |d| {
        drop_looking_back(env, fs, &times, d, osc_period_s)
    });
    (times, picked.unwrap_or(0.0), groups)
}

/// How far back each side's drop moves onto an earlier group of sounds
/// ([`crate::beats::earlier_drops`]), seconds, decided once for both
/// sides, as they share one template: a side whose earliest group that
/// leads, and the other side onto its own earliest group that leads or,
/// failing one, that lies within half of [`crate::beats::SIDE_SOUND_GAP_S`]
/// of the leading side's distance back, the same late sound after each
/// side's drop. Both move or neither does: never one side alone (Norm on
/// #3206).
fn looking_back(groups: [&[(f64, bool)]; 2]) -> [Option<f64>; 2] {
    let lead = groups.map(|g| g.iter().find(|x| x.1).map(|x| x.0));
    let follow = |side: usize, l: f64| {
        (groups[side].iter())
            .find(|x| (x.0 - l).abs() <= SIDE_SOUND_GAP_S / 2.0)
            .map(|x| x.0)
    };
    match lead {
        [Some(a), Some(b)] => [Some(a), Some(b)],
        [Some(a), None] => follow(1, a).map_or([None, None], |b| [Some(a), Some(b)]),
        [None, Some(b)] => follow(0, b).map_or([None, None], |a| [Some(a), Some(b)]),
        [None, None] => [None, None],
    }
}

/// Each side's template, cut from the beats of `beats` on that side that
/// the track took as good ([`Beat::is_tracked`]), lined up on one sound
/// first ([`lined_up`]). None where a side has fewer than
/// [`SIDE_TEMPLATE_MIN`] of them, or its windows don't fit in the sound.
pub fn side_templates(env: &[f32], fs: f64, beats: &[Beat]) -> Option<Sides> {
    let side = |p: i64| {
        let times: Vec<f64> = (beats.iter())
            .filter(|b| b.is_tracked() && b.index.rem_euclid(2) == p)
            .map(|b| b.time)
            .collect();
        (times.len() >= SIDE_TEMPLATE_MIN)
            .then(|| lined_up(env, fs, times))
            .flatten()
    };
    Some([side(0)?, side(1)?])
}

/// The template of a side's beats at `times`, cut on its drop
/// ([`median_template`]). The beats come timed on either of a co-axial's
/// last two sounds, and a template of both would be sharp on neither
/// (#2616, #3833), so they are lined up first: each put where the template
/// cut from them all matches it best, and it cut again, until no beat
/// moves. The drop is then read once, on that sharp template
/// ([`side_drop_offset`]).
fn lined_up(env: &[f32], fs: f64, times: Vec<f64>) -> Option<Vec<f32>> {
    let step = (times.len() / SIDE_TEMPLATE_MAX).max(1);
    let mut times: Vec<f64> = times.into_iter().step_by(step).collect();
    for _ in 0..LINE_UP_ROUNDS {
        let m = unit_match(env, &median_template(env, fs, &times)?);
        let mut moved = false;
        for t in &mut times {
            let Some(c) = match_at(*t, fs, m.len()) else {
                continue;
            };
            let best = peak_near(&m, c, fs).unwrap_or(c);
            moved |= best != c;
            *t += (best as f64 - c as f64) / fs;
        }
        if !moved {
            break;
        }
    }
    let wide = median_window(env, fs, &times, PRE_S, PRE_S)?;
    let origin = (PRE_S * fs).round() as usize;
    let drop = side_drop_offset(&wide, fs, origin)?;
    times.iter_mut().for_each(|t| *t += drop);
    median_template(env, fs, &times)
}

/// The match of `env` with template `t` made zero-mean and of unit size,
/// so that two templates' matches can be added up together.
fn unit_match(env: &[f32], t: &[f32]) -> Vec<f32> {
    let mean = t.iter().sum::<f32>() / t.len().max(1) as f32;
    let zm: Vec<f32> = t.iter().map(|v| v - mean).collect();
    let size = zm.iter().map(|v| v * v).sum::<f32>().sqrt();
    let size = size.max(f32::MIN_POSITIVE);
    correlate(env, &zm.iter().map(|v| v / size).collect::<Vec<_>>())
}

/// Where a beat at `t` seconds lies on a match `len` long; None off its ends.
fn match_at(t: f64, fs: f64, len: usize) -> Option<usize> {
    let i = (t * fs - PRE_S * fs).round();
    (i >= 1.0 && (i as usize) + 1 < len).then_some(i as usize)
}

/// The highest peak of the match `m` within [`SIDE_REACH_S`] of sample `c`.
fn peak_near(m: &[f32], c: usize, fs: f64) -> Option<usize> {
    let w = (SIDE_REACH_S * fs).round() as usize;
    (c.saturating_sub(w).max(1)..(c + w + 1).min(m.len().saturating_sub(1)))
        .filter(|&j| m[j] >= m[j - 1] && m[j] > m[j + 1])
        .max_by(|&x, &y| m[x].total_cmp(&m[y]))
}

/// Each beat put where its own side's template matches it best, within
/// [`SIDE_REACH_S`] (#2616, #3833).
///
/// The beats are taken in blocks of [`DROP_BLOCK_S`] on the take's own
/// clock (the sound starts `off` seconds into the take), as `onto_the_drop`
/// takes them, so a saved read and live, which cut the sound into reads
/// differently, decide alike. In each block the two templates go with the
/// block's two sides in whichever pairing their best matches at the beats
/// add up higher: a later read numbers its beats afresh. A beat whose whole
/// sound is early or late (a real excursion, a jump) is matched, and so
/// timed, where it lies.
pub fn onto_own_side(env: &[f32], fs: f64, sides: &Sides, beats: &mut [Beat], off: f64) {
    if beats.is_empty() {
        return;
    }
    let own = [unit_match(env, &sides[0]), unit_match(env, &sides[1])];
    // Where a beat's best match with each of the two lies.
    let peaks = |b: &Beat| {
        let c = match_at(b.time, fs, own[0].len())?;
        Some([peak_near(&own[0], c, fs)?, peak_near(&own[1], c, fs)?])
    };
    let block = |b: &Beat| ((b.time + off) / DROP_BLOCK_S).floor() as i64;
    for run in beats.chunk_by_mut(|a, b| block(a) == block(b)) {
        let at: Vec<Option<[usize; 2]>> = run.iter().map(peaks).collect();
        let side = |b: &Beat| b.index.rem_euclid(2) as usize;
        // Which template goes with which side in this block.
        let mut sum = [[0f64; 2]; 2];
        for (b, at) in run.iter().zip(&at) {
            for q in 0..2 {
                sum[side(b)][q] += at.map_or(0.0, |at| f64::from(own[q][at[q]]));
            }
        }
        let straight = sum[0][0] + sum[1][1] >= sum[0][1] + sum[1][0];
        for (b, at) in run.iter_mut().zip(&at) {
            let q = if straight { side(b) } else { 1 - side(b) };
            if let Some(at) = at {
                b.time = parabolic(&own[q], at[q]) / fs + PRE_S;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A beat on its drop stays there when its own template matches
    /// nearly as well, though not as well, one other-sound distance later:
    /// here a second copy of the beat at 85% of its level, 2.2 ms late
    /// (Trevor on #2616). Only a better match moves a beat.
    #[test]
    fn a_beat_matched_nearly_as_well_later_stays_on_its_drop() {
        let fs = 48_000.0;
        let origin = (PRE_S * fs).round() as usize;
        let len = origin + (crate::beats::POST_S * fs).round() as usize;
        let gap = (0.0022 * fs).round() as usize;
        let bump = |i: usize, at: usize, h: f32| {
            let x = (i as f32 - at as f32) / (0.0002 * fs as f32);
            h * (-0.5 * x * x).exp()
        };
        let t: Vec<f32> = (0..len)
            .map(|i| bump(i, origin, 1.0) + bump(i, origin - gap, 0.9))
            .collect();
        let period = 3600.0 / 21_600.0;
        let mut env = vec![0f32; (10.0 * fs) as usize];
        let mut beats = Vec::new();
        for k in 0..55 {
            let time = 0.2 + k as f64 * period;
            let start = (time * fs).round() as usize - origin;
            for (j, v) in t.iter().enumerate() {
                env[start + j] += v;
                env[start + gap + j] += 0.85 * v;
            }
            beats.push(Beat {
                index: k,
                time: (start + origin) as f64 / fs,
                quality: 1.0,
            });
        }
        let was: Vec<f64> = beats.iter().map(|b| b.time).collect();
        onto_own_side(&env, fs, &[t.clone(), t], &mut beats, 0.0);
        let moved = (beats.iter().zip(&was))
            .filter(|(b, w)| (b.time - **w).abs() > 1e-6)
            .count();
        assert_eq!(moved, 0);
    }

    /// A side at 0.35 of the other is good in every read on after a lock,
    /// whichever side the read's nine beats have more of; a file's read
    /// grades by the median alone, and a read of one side only grades
    /// alike in both (Norm 268 on #4031).
    #[test]
    fn a_quiet_side_is_good_in_each_read_on_after_a_lock() {
        let fs = 48_000.0;
        let origin = (PRE_S * fs).round() as usize;
        let len = origin + (crate::beats::POST_S * fs).round() as usize;
        let shared: Vec<f32> = (0..len)
            .map(|i| (i as f32 - origin as f32) / (0.0002 * fs as f32))
            .map(|x| (-0.5 * x * x).exp())
            .collect();
        let t = Template::from(shared.clone());
        let period = 3600.0 / 21_600.0;
        // Which beats of a read are good, on after a lock and in a file.
        let good = |heights: &[f32]| {
            let mut env = vec![0f32; ((heights.len() as f64 + 1.0) * period * fs) as usize];
            for (k, h) in heights.iter().enumerate() {
                let start = ((k as f64 + 1.0) * period * fs).round() as usize - origin;
                for (e, v) in env[start..].iter_mut().zip(&shared) {
                    *e += h * v;
                }
            }
            let locked = t.detect_after_at(&env, fs, 21_600, 0.0);
            let file = t.detect_carried(&env, fs, 21_600, None, 0.0, None).0;
            [locked, file].map(|b| b.iter().map(Beat::is_good).collect::<Vec<_>>())
        };
        let turns = |a: f32, b: f32| [a, b, a, b, a, b, a, b, a];
        let (all, loud) = (
            vec![true; 9],
            (0..9).map(|k| k % 2 == 0).collect::<Vec<_>>(),
        );
        assert_eq!(good(&turns(1.0, 0.35)), [all.clone(), loud]);
        assert_eq!(good(&turns(0.35, 1.0)), [all.clone(), all]);
        assert_eq!(good(&[1.0]), [vec![true], vec![true]]);
    }

    /// A quieter position of another sound after a loud one is found, and
    /// its beats are good, but no template is cut from them: the loud one's
    /// beats are timed on its own sound, on a lever's shared template and
    /// on a co-axial's sides, as live cuts them too (Norm 268 on #2921).
    #[test]
    fn a_quieter_position_changes_no_template() {
        let fs = 8000.0;
        let bump = |env: &mut [f32], at: f64, h: f32| {
            let c = at * fs;
            for (i, v) in env.iter_mut().enumerate().skip(c as usize - 10).take(21) {
                let x = ((i as f64 - c) / (0.0002 * fs)) as f32;
                *v += h * (-0.5 * x * x).exp();
            }
        };
        // 20 s of beats of one sound, then `quiet_s` of beats at a quarter of
        // their height, without the sound before the drop.
        let env = |quiet_s: f64| {
            let mut env = vec![0f32; ((20.5 + quiet_s) * fs) as usize];
            for k in 0..((20.0 + quiet_s) * 8.0) as usize {
                let (drop, loud) = (0.25 + k as f64 * 0.125, k < 160);
                // The loud beats' first sound varies from beat to beat.
                let first = [0.2, 0.3, 0.4, 0.5, 0.6][k / 2 % 5];
                bump(&mut env, drop, if loud { 1.0 } else { 0.25 });
                bump(&mut env, drop - 0.005, if loud { first } else { 0.0 });
            }
            env
        };
        let [alone, both] = [env(0.0), env(15.0)];
        let read = |env: &[f32], kind| detect_for(env, fs, 28_800, kind).template;
        let sides = |t: Template| t.sides.expect("enough beats").concat();
        let lever = |env: &[f32]| read(env, Escapement::SwissLever);
        let co_axial = |env: &[f32]| sides(read(env, Escapement::CoAxial));
        let live = |env: &[f32]| sides(lever(env).with_sides(env, fs, 28_800));
        for (name, a, b) in [
            ("lever", lever(&alone).shared, lever(&both).shared),
            ("co-axial", co_axial(&alone), co_axial(&both)),
            ("live", live(&alone), live(&both)),
        ] {
            assert_eq!(a.len(), b.len(), "{name}");
            let top = a.iter().copied().fold(0.0, f32::max);
            let off = (a.iter().zip(&b)).fold(0f32, |m, (a, b)| m.max((a - b).abs()));
            assert!(off < 0.05 * top, "{name}: {} of its height", off / top);
        }
        let beats = detect_for(&both, fs, 28_800, Escapement::SwissLever).beats;
        let good = beats.iter().filter(|b| b.time > 21.0 && b.is_good());
        assert!(good.count() >= 110);
    }

    /// A co-axial side's drop is its last sound where the sound before it
    /// falls to 0.6 of it, as on the 8500's Tock, but only if it has no
    /// other: the 3861's two sounds are apart, and a third as loud 2.2 ms
    /// after them is not the drop (Norm on #4148).
    #[test]
    fn a_sides_lone_sound_is_looked_at_again_and_two_are_not() {
        let fs = 48_000.0;
        let origin = (PRE_S * fs).round() as usize;
        // Sounds at (ms from the origin, height), and the level between two.
        let drop = |sounds: &[(f64, f32)], (from, to, level): (f64, f64, f32)| {
            let ms = |i: usize| (i as f64 - origin as f64) / fs * 1e3;
            let t: Vec<f32> = (0..2 * origin)
                .map(|i| {
                    let bumps = sounds.iter().map(|&(at, h)| {
                        let x = ((ms(i) - at) / 0.2) as f32;
                        h * (-0.5 * x * x).exp()
                    });
                    let between = if ms(i) > from && ms(i) < to {
                        level
                    } else {
                        0.0
                    };
                    bumps.fold(between, f32::max)
                })
                .collect();
            side_drop_offset(&t, fs, origin).unwrap() * 1e3
        };
        let tock = drop(&[(0.0, 1.0), (2.3, 0.7)], (0.0, 2.3, 0.42));
        assert!((tock - 2.3).abs() < 0.05, "{tock} ms");
        // One lumpy sound, falling only to 0.75 of its second lump.
        let lumpy = drop(&[(0.0, 1.0), (2.3, 0.7)], (0.0, 2.3, 0.525));
        assert!(lumpy.abs() < 0.05, "{lumpy} ms");
        // The higher of the two first, and last.
        for (a, b) in [(1.0, 0.8), (0.8, 1.0)] {
            let sounds = [(-2.5, a), (0.0, b), (2.2, 0.6)];
            let at = drop(&sounds, (0.0, 2.2, 0.36));
            assert!(at.abs() < 0.05, "{at} ms with {a} and {b}");
        }
    }

    /// A co-axial's beats found on either of a side's last two sounds,
    /// 2.2 ms apart, the last at 0.55 of the other as on the 8500's Tock,
    /// give the template of beats all found on the last (#2616, #3833).
    #[test]
    fn a_sides_beats_found_on_either_sound_are_cut_on_the_last() {
        let fs = 48_000.0;
        let (gap, period) = (0.0022, 3600.0 / 25_200.0);
        let mut env = vec![0f32; (12.0 * fs) as usize];
        let drops: Vec<f64> = (0..72).map(|k| 0.2 + k as f64 * period).collect();
        for t in &drops {
            for (at, h) in [(t - gap, 1.0f32), (*t, 0.55)] {
                let c = (at * fs).round() as usize;
                for (i, v) in env.iter_mut().enumerate().skip(c - 40).take(81) {
                    let x = (i as f32 - c as f32) / (0.0002 * fs as f32);
                    *v += h * (-0.5 * x * x).exp();
                }
            }
        }
        // `early(k)`: whether beat k was found on the sound before the drop.
        let cut = |early: &dyn Fn(usize) -> bool| {
            let beats: Vec<Beat> = (drops.iter().enumerate())
                .map(|(k, t)| Beat {
                    index: k as i64,
                    time: t - if early(k) { gap } else { 0.0 },
                    quality: 1.0,
                })
                .collect();
            side_templates(&env, fs, &beats).expect("enough beats")
        };
        let peak = |t: &[f32]| (0..t.len()).max_by(|&a, &b| t[a].total_cmp(&t[b]));
        let first = ((PRE_S - gap) * fs).round() as usize;
        let cases: [(&str, &dyn Fn(usize) -> bool); 4] = [
            ("none early", &|_| false),
            ("all early", &|_| true),
            ("every other of a side", &|k| k % 4 < 2),
            ("one in three of a side", &|k| k % 6 < 2),
        ];
        for (name, early) in cases {
            for t in cut(early) {
                let at = peak(&t).unwrap();
                assert!(at.abs_diff(first) <= 2, "{name}: {at}, not {first}");
            }
        }
    }
}
