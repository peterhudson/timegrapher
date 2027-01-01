//! A chunk read once more with a template of its own, where the kept one
//! loses beats (Norm 268 on #4616) or times one side on another sound
//! (Norm 268 on #4655).
//!
//! A file is read from end to end with the template cut from the chunk the
//! watch is first heard in. Hours into a run the watch's sound may no
//! longer look like it: beats are missed, or found on another of the
//! beat's sounds, and the rate comes out wrong. Such a chunk is read again
//! as a first chunk is, and that read counts for the chunk alone. So is one
//! whose beats are found, but with one side on a sound about 15 ms before
//! its drop, which its own template doesn't take for the drop. The kept
//! template never changes, so a chunk it reads well stays the same to the
//! bit, and the next chunk starts from what it left.

use super::*;

/// The share of the beats due in a chunk that the kept template finds good
/// where the chunk is read again: from a tenth, under which there is too
/// little of its watch to hold the new read to, to under 95%, from which
/// on nothing worth a second read is lost.
const READ_AGAIN: std::ops::Range<f64> = 0.10..0.95;

/// How many more good beats the chunk's own template must find to be
/// taken, of the beats due; and how many fewer it may find where it puts
/// right a side on another sound.
const MORE_BEATS: f64 = 0.05;

/// How far a side's beats may lie, in the median, from the kept read's
/// good ones: further, they are another sound of the beat, or another
/// watch.
const SAME_SOUND_S: f64 = 0.001;

/// How far from a kept beat its own may be looked for: wider than the
/// sounds of one beat lie apart (about 11.5 ms on #4616), well under half
/// a beat of any watch.
const SAME_BEAT_S: f64 = 0.020;

/// The good beats before a chunk that say how far its sides lie apart.
const SIDES_BEFORE: usize = 100;

impl State {
    /// The beats of a chunk with envelope `env`: `kept`, as the kept
    /// template finds them, or as one of the chunk's own does where `kept`
    /// loses beats that it finds, each side moved by its median distance
    /// from the kept read's good beats, so that no step comes in where
    /// chunks read with different templates meet. Where `kept` has one side
    /// on another sound ([`sides_apart`] steps from the beats before by
    /// [`beats::SIDE_SOUND_GAP_S`], and the own read's doesn't), both sides
    /// are moved by the distance of the side that isn't: the other's is the
    /// way between the two sounds.
    pub(super) fn or_own_read(&self, env: &[f32], kept: Vec<Beat>) -> Vec<Beat> {
        let due = env.len() as f64 / self.fs * f64::from(self.bph) / 3600.0;
        let good = |beats: &[Beat]| beats.iter().filter(|b| b.is_good()).count() as f64 / due;
        let had = good(&kept);
        let before = sides_apart(beats::good_tail(&self.beats, SIDES_BEFORE));
        let strayed = |beats: &[Beat]| {
            (before.zip(sides_apart(beats)))
                .is_some_and(|(was, is)| (is - was).abs() >= beats::SIDE_SOUND_GAP_S)
        };
        let one_strayed = had >= READ_AGAIN.start && strayed(&kept);
        if !READ_AGAIN.contains(&had) && !one_strayed {
            return kept;
        }
        let Some(own) = first_beats_in(env, self.fs, Some(self.bph), &self.cfg.analysis) else {
            return kept;
        };
        let [Some(even), Some(odd)] = side_steps(&own.beats, &kept) else {
            return kept;
        };
        let (near, far) = if even.abs() < odd.abs() {
            (even, odd)
        } else {
            (odd, even)
        };
        let more = good(&own.beats) - had;
        // The rule for lost beats is asked of every chunk read again, the
        // one for a side on another sound where that one doesn't take it.
        let by = if far.abs() < SAME_SOUND_S && more >= MORE_BEATS {
            [even, odd]
        } else if near.abs() < SAME_SOUND_S
            && one_strayed
            && !strayed(&own.beats)
            && more > -MORE_BEATS
        {
            // The side nearer the kept read's is the one on its own sound.
            [near; 2]
        } else {
            return kept;
        };
        if own.template.is_none() {
            return kept;
        }
        let mut beats = own.beats;
        for b in &mut beats {
            b.time -= by[b.index.rem_euclid(2) as usize];
        }
        beats
    }
}

/// How far the sides of `beats` lie apart, seconds: the median distance of
/// a good beat from halfway between the good ones before and after it, as a
/// size, so the rate doesn't enter it. None with too few such beats.
fn sides_apart(beats: &[Beat]) -> Option<f64> {
    let good: Vec<&Beat> = beats.iter().filter(|b| b.is_good()).collect();
    let off: Vec<f64> = (good.windows(3))
        .filter(|w| w[2].index - w[0].index == 2)
        .map(|w| {
            let off = w[1].time - (w[0].time + w[2].time) / 2.0;
            if w[1].index.rem_euclid(2) == 0 {
                off
            } else {
                -off
            }
        })
        .collect();
    if off.len() < crate::confidence::MIN_VALUES {
        return None;
    }
    crate::dsp::median_of(off.into_iter()).map(f64::abs)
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

    /// A chunk with one side on a sound 15 ms before its drop comes back
    /// right, whether nearly all its beats are found or a quarter, where
    /// the beats before it have their sides as near as its own read does
    /// (#4655). The watch's own beat error stays.
    #[test]
    fn a_chunk_with_one_side_on_another_sound_gets_its_own_read() {
        let cfg = SynthConfig {
            duration_s: CHUNK_SOUND_S,
            seed: 1,
            beat_error_ms: 0.5,
            ..Default::default()
        };
        let (mut st, env, own) = chunk(&generate(&cfg, |_| 270.0, |_| 0.0).samples);
        let apart = |beats: &[Beat]| sides_apart(beats).unwrap();
        assert!((apart(&own) - 0.0005).abs() < 0.0001, "{}", apart(&own));
        st.beats.clone_from(&own);
        for by in [[-0.015, 0.0002], [0.0002, -0.015]] {
            for of_ten in [10, 3] {
                let read = st.or_own_read(&env, kept(&own, of_ten, by));
                let want = kept(&own, 10, [0.0002; 2]);
                assert_eq!(read.len(), want.len(), "{by:?} {of_ten}");
                assert!((apart(&read) - apart(&own)).abs() < 1e-6, "{by:?}");
                for (r, w) in read.iter().zip(&want) {
                    assert!((r.time - w.time).abs() < 1e-6, "{by:?}: {r:?}, {w:?}");
                }
            }
        }
    }

    /// It stays as read where no beats before it say where its sides lie,
    /// where they lay that far apart before, where both sides or neither
    /// are on another sound, and where a side moved by less than two sounds
    /// lie apart.
    #[test]
    fn a_chunk_whose_sides_lie_as_before_stays_as_read() {
        let (mut st, env, own) = chunk(&watch(1));
        let one = [-0.015, 0.0];
        let k = kept(&own, 10, one);
        assert!(same(&st.or_own_read(&env, k.clone()), &k), "none before");
        st.beats.clone_from(&k);
        assert!(same(&st.or_own_read(&env, k.clone()), &k), "apart before");
        st.beats.clone_from(&own);
        for by in [[-0.015; 2], [0.0; 2], [-0.0025, 0.0]] {
            let k = kept(&own, 10, by);
            assert!(same(&st.or_own_read(&env, k.clone()), &k), "{by:?}");
        }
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
