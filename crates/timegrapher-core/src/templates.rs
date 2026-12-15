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
//! its own, cut from that side's beats where the shared one is built
//! ([`side_templates`]). Each beat is then tested against its own side's
//! template ([`onto_own_side`]): on the drop, or on the side's other sound,
//! read once from the template, before it? Only a beat whose own template
//! matches better on the drop is moved, by exactly that sound's distance
//! from it; a beat whose whole sound is early or late (a real excursion, a
//! jump) is left as found. A lever is read with the shared template
//! alone, exactly as before.

use crate::beats::{
    detect_carried, drop_looking_back, drop_offset, median_template, median_window, track_peaks,
    Beat, DROP_BLOCK_S, DROP_SNAP_S, PASS1_GATE_S, PRE_S,
};
use crate::dsp::correlate;
use crate::escapement::Escapement;

/// The two sides' templates, by the parity of the beat index in the read
/// they were cut from: `[even, odd]`. A later read numbers its beats
/// afresh, so which template goes with which of its sides is found again
/// in each block ([`onto_own_side`]).
pub type Sides = [Vec<f32>; 2];

/// How far before a side's drop its other sound may lie, seconds
/// ([`onto_own_side`]): the 3861's Tick lay 2.2 ms from its stray sound,
/// and a beat's sounds are a few ms apart. It bounds where the other sound
/// is looked for on the side's template, and so how far a beat can move.
pub const SIDE_REACH_S: f64 = 0.005;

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
    /// the template tries each value on each side's sum
    /// ([`crate::beats::onto_the_drop`]): the drop moves from the sound
    /// picked there to the sound that long before it, where that reaches
    /// 0.3 of it (`EARLIER_GROUP_MIN`), so a read live and a
    /// saved one decide alike (#3197).
    pub late: Vec<f64>,
}

/// A template both sides share, with none of their own.
impl From<Vec<f32>> for Template {
    fn from(shared: Vec<f32>) -> Self {
        Template {
            shared,
            sides: None,
            late: Vec::new(),
        }
    }
}

impl Template {
    /// The beats of `env` tracked on these templates
    /// ([`crate::beats::detect_after_at`]).
    pub fn detect_after_at(
        &self,
        env: &[f32],
        fs: f64,
        bph: u32,
        level: Option<f32>,
        off: f64,
    ) -> (Vec<Beat>, Option<f32>) {
        let (beats, level, _) = self.detect_carried(env, fs, bph, level, off, None);
        (beats, level)
    }

    /// [`Template::detect_after_at`] with the watch's line carried from an
    /// earlier read, and the line this read leaves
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
        detect_carried(env, fs, bph, self, level, off, carried)
    }
}

/// What [`detect_for`] finds: the beats, the templates they were tracked
/// on, and the level to carry on to the sound after
/// ([`crate::beats::detect_after_at`]).
#[derive(Debug, Clone)]
pub struct Detected {
    pub beats: Vec<Beat>,
    pub template: Template,
    pub level: Option<f32>,
    /// The watch's line the last read left, on `env`'s clock
    /// ([`crate::beats::Carried`]).
    pub(crate) line: Option<crate::beats::Carried>,
}

/// Find every beat ([`crate::beats::detect`]) of a take read for
/// `escapement`: on a co-axial the last pass is read again with each
/// side's own template ([`side_templates`]), cut from its beats.
pub fn detect_for(env: &[f32], fs: f64, bph: u32, escapement: Escapement) -> Detected {
    let done = |beats, template, level, line| Detected {
        beats,
        template,
        level,
        line,
    };

    let beat = 3600.0 / bph as f64;
    // Pass 1: maxima, used only to build the template.
    let (coarse, _) = track_peaks(env, fs, beat, Some(PASS1_GATE_S), None);
    let mut sample = Vec::new();
    let mut late = Vec::new();
    let heard_any = coarse.iter().any(|c| c.1 > 0.0);
    for side in 0..2 {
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
        let (times, back) = on_the_drop(env, fs, times, 2.0 * beat);
        sample.extend(times);
        late.extend((back > 0.0).then_some(back));
    }
    // Sound too short for a beat's window has no template, so no beats:
    // an empty template, never one of NaN (#1210).
    let Some(shared) = median_template(env, fs, &sample) else {
        return done(Vec::new(), Template::from(Vec::new()), None, None);
    };
    let template = Template {
        shared,
        sides: None,
        late,
    };
    let (beats, level, line) = detect_carried(env, fs, bph, &template, None, 0.0, None);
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
    let template = Template { shared, ..template };
    let (beats, level, line) = detect_carried(env, fs, bph, &template, None, 0.0, line);
    let sides = escapement
        .is_co_axial()
        .then(|| side_templates(env, fs, &beats));
    let Some(sides) = sides.flatten() else {
        return done(beats, template, level, line);
    };
    let template = Template {
        sides: Some(sides),
        ..template
    };
    let (beats, level, line) = detect_carried(env, fs, bph, &template, None, 0.0, line);
    done(beats, template, level, line)
}

/// A side's beat times `times`, at most [`SIDE_TEMPLATE_MAX`] of them
/// spread through the sound, each moved onto the side's drop: where
/// [`drop_offset`] finds it on the median of their windows, as wide before
/// as after, then looked for back from there ([`drop_looking_back`]) at
/// `osc_period_s`. Fewer than 3 are left where they are. With how far
/// back the look-back moved the drop, seconds (0 where it did not).
fn on_the_drop(env: &[f32], fs: f64, times: Vec<f64>, osc_period_s: f64) -> (Vec<f64>, f64) {
    let step = (times.len() / SIDE_TEMPLATE_MAX).max(1);
    let times: Vec<f64> = times.into_iter().step_by(step).collect();
    let origin = (PRE_S * fs).round() as usize;
    let picked = (times.len() >= 3)
        .then(|| median_window(env, fs, &times, PRE_S, PRE_S))
        .flatten()
        .and_then(|wide| drop_offset(&wide, fs, origin));
    let drop = picked.map_or(0.0, |d| drop_looking_back(env, fs, &times, d, osc_period_s));
    let back = picked.map_or(0.0, |d| d - drop);
    (times.iter().map(|t| t + drop).collect(), back)
}

/// Each side's template ([`median_template`]), cut from the beats the track
/// took as good ([`Beat::is_tracked`]) of
/// `beats` on that side where they were timed. They are not moved onto a
/// drop first, as pass 1's are: with the shared template's beats moved by
/// [`drop_offset`] of the side's own median window, some takes' sides were
/// timed on a sound other than the drop the shared template puts them on
/// (#2616). The side's drop is found from its own shape in each block
/// instead ([`onto_own_side`]). None where a side has fewer than
/// [`SIDE_TEMPLATE_MIN`] good beats, or its windows don't fit in the sound.
pub fn side_templates(env: &[f32], fs: f64, beats: &[Beat]) -> Option<Sides> {
    let side = |p: i64| {
        let times: Vec<f64> = (beats.iter())
            .filter(|b| b.is_tracked() && b.index.rem_euclid(2) == p)
            .map(|b| b.time)
            .collect();
        (times.len() >= SIDE_TEMPLATE_MIN)
            .then(|| median_template(env, fs, &times))
            .flatten()
    };
    Some([side(0)?, side(1)?])
}

/// The match of `env` with template `t`, made zero-mean and of unit size,
/// so that two templates' matches can be added up together.
fn unit_match(env: &[f32], t: &[f32]) -> Vec<f32> {
    let mean = t.iter().sum::<f32>() / t.len().max(1) as f32;
    let zm: Vec<f32> = t.iter().map(|v| v - mean).collect();
    let size = zm.iter().map(|v| v * v).sum::<f32>().sqrt();
    let size = size.max(f32::MIN_POSITIVE);
    let zm: Vec<f32> = zm.iter().map(|v| v / size).collect();
    correlate(env, &zm)
}

/// Each beat on another sound of its side put on the side's drop, as its
/// own side's template places it (#2616, Norm's per-beat test).
///
/// The beats are taken in blocks of [`DROP_BLOCK_S`] on the take's own
/// clock (the sound starts `off` seconds into the take), as `onto_the_drop`
/// takes them, so a saved read and live, which cut the sound into reads
/// differently, decide alike. In each block the two templates go with the
/// block's two sides in whichever pairing their matches at the beats, as
/// the beats lie, add up higher: a later read numbers its beats afresh.
/// Then each beat is tested on its own ([`other_sound`]): on its drop, or
/// on its side's other sound, `Δ` before the drop? It moves by exactly `Δ`
/// when its own template's match is higher `Δ` later than where it lies,
/// and is otherwise left as found, so a real excursion or a jump stays.
pub fn onto_own_side(env: &[f32], fs: f64, sides: &Sides, beats: &mut [Beat], off: f64) {
    if beats.is_empty() {
        return;
    }
    let own = [unit_match(env, &sides[0]), unit_match(env, &sides[1])];
    let gap = [other_sound(&sides[0], fs), other_sound(&sides[1], fs)];
    let snap = (DROP_SNAP_S * fs).round() as usize;
    let at = |t: f64, len: usize| {
        let i = (t * fs - PRE_S * fs).round();
        (i >= 1.0 && (i as usize) + 1 < len).then_some(i as usize)
    };
    let block = |t: f64| ((t + off) / DROP_BLOCK_S).floor() as i64;
    let mut start = 0;
    while start < beats.len() {
        let k = block(beats[start].time);
        let end = start
            + beats[start..]
                .iter()
                .take_while(|b| block(b.time) == k)
                .count();
        let run = &mut beats[start..end];
        start = end;
        // Which template goes with which side in this block.
        let mut sum = [[0f64; 2]; 2];
        for b in run.iter() {
            if let Some(c) = at(b.time, own[0].len()) {
                let p = b.index.rem_euclid(2) as usize;
                for (v, m) in sum[p].iter_mut().zip(&own) {
                    *v += f64::from(m[c]);
                }
            }
        }
        let straight = sum[0][0] + sum[1][1] >= sum[0][1] + sum[1][0];
        for b in run.iter_mut() {
            let p = b.index.rem_euclid(2) as usize;
            let q = if straight { p } else { 1 - p };
            let (m, Some(d)) = (&own[q], gap[q]) else {
                continue;
            };
            let Some(c) = at(b.time, m.len()) else {
                continue;
            };
            if c + d + snap + 1 >= m.len() {
                continue;
            }
            if best_near(m, c + d, snap) > best_near(m, c, snap) {
                b.time += d as f64 / fs;
            }
        }
    }
}

/// How many samples before a side's drop its other sound lies, read once
/// from the side's own template `t`: its highest peak from twice
/// [`DROP_SNAP_S`] to [`SIDE_REACH_S`] before the drop (where the template
/// is cut, [`PRE_S`] into it). None where it has no peak there.
fn other_sound(t: &[f32], fs: f64) -> Option<usize> {
    let origin = (PRE_S * fs).round() as usize;
    let near = 2 * (DROP_SNAP_S * fs).round() as usize;
    let reach = (SIDE_REACH_S * fs).round() as usize;
    (origin.saturating_sub(reach).max(1)..origin.saturating_sub(near))
        .filter(|&j| j + 1 < t.len() && t[j] >= t[j - 1] && t[j] > t[j + 1])
        .max_by(|&x, &y| t[x].total_cmp(&t[y]))
        .map(|j| origin - j)
}

/// The highest value of `m` within `w` of sample `c`: a beat's own peak on
/// a match, which lies a sample or two from where the shared one put it.
fn best_near(m: &[f32], c: usize, w: usize) -> f32 {
    m[c.saturating_sub(w)..(c + w + 1).min(m.len())]
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max)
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
}
