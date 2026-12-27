//! A chunk read once more with a template of its own, where the kept one
//! loses beats (Norm 268 on #4616).
//!
//! A file is read from end to end with the template cut from the chunk the
//! watch is first heard in. Hours into a run the watch's sound may no
//! longer look like it: beats are missed, or found on another of the
//! beat's sounds, and the rate comes out wrong. Such a chunk is read again
//! as a first chunk is, and that read counts for the chunk alone. The kept
//! template never changes, so a chunk it reads well stays the same to the
//! bit, and the next chunk starts from what it left.

use super::*;

/// The share of the beats due in a chunk that the kept template finds good
/// where the chunk is read again: from a tenth, under which there is too
/// little of its watch to hold the new read to, to under 95%, from which
/// on nothing worth a second read is lost.
const READ_AGAIN: std::ops::Range<f64> = 0.10..0.95;

/// How many more good beats the chunk's own template must find to be
/// taken, of the beats due.
const MORE_BEATS: f64 = 0.05;

/// How far a side's beats may lie, in the median, from the kept read's
/// good ones: further, they are another sound of the beat, or another
/// watch.
const SAME_SOUND_S: f64 = 0.001;

/// How far from a kept beat its own may be looked for: wider than the
/// sounds of one beat lie apart (about 11.5 ms on #4616), well under half
/// a beat of any watch.
const SAME_BEAT_S: f64 = 0.020;

impl State {
    /// The beats of a chunk with envelope `env`: `kept`, as the kept
    /// template finds them, or as one of the chunk's own does where `kept`
    /// loses beats that it finds, each side moved by its median distance
    /// from the kept read's good beats, so that no step comes in where
    /// chunks read with different templates meet.
    pub(super) fn or_own_read(&self, env: &[f32], kept: Vec<Beat>) -> Vec<Beat> {
        let due = env.len() as f64 / self.fs * f64::from(self.bph) / 3600.0;
        let good = |beats: &[Beat]| beats.iter().filter(|b| b.is_good()).count() as f64 / due;
        let had = good(&kept);
        if !READ_AGAIN.contains(&had) {
            return kept;
        }
        let Some(own) = first_beats_in(env, self.fs, Some(self.bph), &self.cfg.analysis) else {
            return kept;
        };
        if own.template.is_none() || good(&own.beats) < had + MORE_BEATS {
            return kept;
        }
        let [Some(even), Some(odd)] = side_steps(&own.beats, &kept) else {
            return kept;
        };
        if even.abs().max(odd.abs()) >= SAME_SOUND_S {
            return kept;
        }
        let mut beats = own.beats;
        for b in &mut beats {
            b.time -= if b.index.rem_euclid(2) == 0 {
                even
            } else {
                odd
            };
        }
        beats
    }
}

/// The median distance of the good beats of `own`, even then odd, from the
/// good beat of `kept` nearest each, seconds: none for a side with none
/// within [`SAME_BEAT_S`].
fn side_steps(own: &[Beat], kept: &[Beat]) -> [Option<f64>; 2] {
    let mut steps = [vec![], vec![]];
    for k in kept.iter().filter(|b| b.is_good()) {
        let from = own.partition_point(|b| b.time < k.time - SAME_BEAT_S);
        let near = (own[from..].iter())
            .take_while(|b| b.time < k.time + SAME_BEAT_S)
            .filter(|b| b.is_good())
            .min_by(|a, b| {
                let far = |b: &Beat| (b.time - k.time).abs();
                far(a).total_cmp(&far(b))
            });
        if let Some(b) = near {
            steps[b.index.rem_euclid(2) as usize].push(b.time - k.time);
        }
    }
    steps.map(|s| crate::dsp::median_of(s.into_iter()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{generate, SynthConfig};

    const FS: u32 = 48_000;
    /// A chunk's sound, its margins included, seconds.
    const CHUNK_SOUND_S: f64 = CHUNK_S + 2.0 * MARGIN_S;

    fn watch(seed: u64) -> Vec<f32> {
        let cfg = SynthConfig {
            duration_s: CHUNK_SOUND_S,
            seed,
            ..Default::default()
        };
        generate(&cfg, |_| 270.0, |_| 0.0).samples
    }

    /// A read holding 28,800 bph, the envelope of `sound`, and the beats
    /// the sound's own template finds in it.
    fn chunk(sound: &[f32]) -> (State, Vec<f32>, Vec<Beat>) {
        let mut st = State::new(FS, &StreamConfig::default());
        st.bph = 28_800;
        let env = envelope(sound, st.fs, &st.cfg.analysis.envelope);
        let own = first_beats_in(&env, st.fs, Some(st.bph), &st.cfg.analysis).unwrap();
        assert!(own.template.is_some(), "a watch is heard");
        (st, env, own.beats)
    }

    /// The first `of_ten` of each ten of `own`, the even beats `even` and
    /// the odd ones `odd` seconds later: a read by another template.
    fn kept(own: &[Beat], of_ten: usize, [even, odd]: [f64; 2]) -> Vec<Beat> {
        let by = |b: &Beat| {
            if b.index.rem_euclid(2) == 0 {
                even
            } else {
                odd
            }
        };
        (own.iter().enumerate())
            .filter(|(i, _)| i % 10 < of_ten)
            .map(|(_, b)| Beat {
                time: b.time + by(b),
                ..*b
            })
            .collect()
    }

    fn same(a: &[Beat], b: &[Beat]) -> bool {
        format!("{a:?}") == format!("{b:?}")
    }

    /// A chunk the kept template loses beats in gets every beat its own
    /// finds, each side where the kept template puts it.
    #[test]
    fn a_chunk_losing_beats_gets_its_own_reads_where_the_kept_one_puts_them() {
        let (st, env, own) = chunk(&watch(1));
        let steps = [0.0003, -0.0002];
        for of_ten in [2, 6, 9] {
            let read = st.or_own_read(&env, kept(&own, of_ten, steps));
            let want = kept(&own, 10, steps);
            assert_eq!(read.len(), want.len(), "{of_ten}");
            for (r, w) in read.iter().zip(&want) {
                assert!((r.time - w.time).abs() < 1e-6, "{of_ten}: {r:?}, {w:?}");
            }
        }
    }

    /// A chunk read well, or hardly at all, stays as it was read to the
    /// bit, though its own template would find more in it; and so does one
    /// whose beats its own template puts elsewhere on either side: another
    /// sound of the beat, or another watch.
    #[test]
    fn a_chunk_read_well_or_hardly_or_elsewhere_stays_as_read() {
        let (st, env, own) = chunk(&watch(2));
        let mut one_lost = own.clone();
        one_lost.truncate(own.len() * 96 / 100);
        let far = [[0.0015, 0.0], [0.0, -0.0015], [0.0115, 0.0115], [0.05; 2]];
        let mut reads = vec![one_lost, kept(&own, 10, [0.0; 2]), Vec::new()];
        reads.push(own[..own.len() * 9 / 100].to_vec());
        reads.extend(far.map(|by| kept(&own, 6, by)));
        for (n, k) in reads.into_iter().enumerate() {
            assert!(same(&st.or_own_read(&env, k.clone()), &k), "{n}");
        }
    }

    /// A chunk's own read is held to the kept read's good beats alone.
    /// Most of its beats here lie on the sound before the drop, off the
    /// watch's line, and don't keep the others lost.
    #[test]
    fn a_chunks_poor_beats_do_not_hold_its_own_read() {
        let (st, env, own) = chunk(&watch(1));
        let mut k = own.clone();
        for (_, b) in k.iter_mut().enumerate().filter(|(i, _)| i % 10 >= 4) {
            b.time -= 0.0115;
            b.quality = 0.3;
            assert!(!b.is_good());
        }
        assert!(same(&st.or_own_read(&env, k), &own));
    }

    /// Noise read again gives no watch, so however many beats are found in
    /// it, the chunk stays as read.
    #[test]
    fn a_chunk_of_noise_stays_as_read() {
        let sound = crate::live::guessed_rate_tests::hiss(CHUNK_SOUND_S);
        let mut st = State::new(FS, &StreamConfig::default());
        st.bph = 28_800;
        let env = envelope(&sound, st.fs, &st.cfg.analysis.envelope);
        let own = first_beats_in(&env, st.fs, Some(st.bph), &st.cfg.analysis).unwrap();
        assert!(own.template.is_none(), "no watch is heard");
        let good: Vec<Beat> = own.beats.into_iter().filter(|b| b.is_good()).collect();
        let k = kept(&good, 6, [0.0; 2]);
        assert!(same(&st.or_own_read(&env, k.clone()), &k));
    }

    /// A chunk's own read is taken for 5% more of the beats due and not
    /// for less, as where both lose the end of the sound to silence.
    #[test]
    fn a_few_more_beats_are_not_worth_another_read() {
        let mut sound = watch(3);
        let heard = sound.len() * 85 / 100;
        sound[heard..].fill(0.0);
        let (st, env, own) = chunk(&sound);
        let due = CHUNK_SOUND_S * 8.0;
        for (fewer, taken) in [(0.03, false), (0.08, true)] {
            let k = own[(fewer * due) as usize..].to_vec();
            let read = st.or_own_read(&env, k.clone());
            assert_eq!(same(&read, &k), !taken, "{fewer} fewer");
        }
    }

    /// A second watch at the same beat rate, louder than the first, which
    /// fades in the second chunk: every good beat there is the first
    /// watch's. The kept template alone finds 155 of them and 93 of the
    /// second's.
    #[test]
    fn a_louder_second_watch_does_not_get_a_fading_ones_chunk() {
        let made = |seed, impulse| {
            let mut cfg = SynthConfig {
                duration_s: 100.0,
                seed,
                rate_s_per_day: 0.0,
                beat_error_ms: 0.0,
                ..Default::default()
            };
            cfg.sounds[1].gain = impulse;
            generate(&cfg, |_| 270.0, |_| 0.0).samples
        };
        let (first, second) = (made(1, 0.25), made(2, 0.6));
        // Halfway between the first's beats, from 65 s.
        let (by, from) = (3_000, 65 * FS as usize);
        let x: Vec<f32> = (first.iter().enumerate())
            .map(|(i, v)| {
                let t = i as f32 / FS as f32;
                let fade = 1.0 - 0.5 * ((t - 47.0) / 30.0).clamp(0.0, 1.0);
                v * fade + if i >= from { second[i - by] } else { 0.0 }
            })
            .collect();
        let mut cfg = StreamConfig::default();
        cfg.analysis.bph = Some(28_800);
        let good: Vec<f64> = (analyze_samples(&x, FS, &cfg).beats.iter())
            .filter(|b| b.is_good())
            .map(|b| b.time)
            .collect();
        let late = good.iter().filter(|t| (48.0..94.0).contains(*t));
        let on = |t: &f64| ((t - good[0] + 0.0625).rem_euclid(0.125) - 0.0625).abs() < 0.005;
        let (own, other): (Vec<f64>, Vec<f64>) = late.partition(|t| on(t));
        assert!(own.len() > 360, "{} of 368", own.len());
        assert!(other.is_empty(), "{} of the second's", other.len());
    }
}
