//! A watch heard through a stretch of digital silence (lifted off the
//! stand, the mic unplugged): its readings once it is back (#2780).

use super::*;
use crate::synth::{generate, SynthConfig};

const FS: u32 = 48_000;

/// The synth watch at 28,800 bph and +5.0 s/d, 35 s at `snr_db` with its
/// noise drawn from `seed`, cut to digital silence over `gap` seconds.
fn silenced(snr_db: f64, gap: (f64, f64), seed: u64) -> Vec<f32> {
    let mut s = generate(
        &SynthConfig {
            duration_s: 35.0,
            snr_db,
            seed,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    )
    .samples;
    let at = |t: f64| (t * FS as f64) as usize;
    s[at(gap.0)..at(gap.1)].fill(0.0);
    s
}

fn cfg_at(bph: Option<u32>) -> LiveConfig {
    let mut c = LiveConfig::default();
    c.analysis.bph = bph;
    c
}

/// The synth watch's own rate, s/d.
const SYNTH_RATE: f64 = 5.0;

/// The issue's margin about the watch's own rate, s/d (Norm 88 on
/// #2780), for a 10 s reading on [`SHORT_FIT_BEATS`] or more.
const RATE_MARGIN: f64 = 2.0;

/// The fewest beats a 10 s reading is held to [`RATE_MARGIN`] on: 4 s of
/// beats at 28,800. A reading a second after the watch is back fits a
/// handful of beats, which scatter by a few s/d at 20 dB (as on #2696,
/// #2731); a count gone wrong parts by hundreds.
const SHORT_FIT_BEATS: usize = 32;

/// The margin of a 10 s reading on fewer beats, s/d (#2731).
const SHORT_MARGIN: f64 = 50.0;

/// Where a 10 s reading live as it came, or stopped, parts from the
/// watch's own rate while the reading opened has it, for every gap of
/// the issue starting at `start`: 0.5 to 8 s, Auto and set, noise seeds
/// 1 to 4. A reading off by more than its margin parts; one opened off
/// too (#2720) is not held here. Also whether every take read the watch
/// again at its end, live and stopped.
fn partings(snr_db: f64, start: f64) -> Vec<String> {
    let mut out = Vec::new();
    for seed in 1..=4 {
        for len in [0.5, 1.0, 2.0, 3.5, 5.0, 8.0] {
            for bph in [None, Some(28_800)] {
                let gap = (start, start + len);
                let s = silenced(snr_db, gap, seed);
                let mut live = LiveAnalyzer::new(FS, cfg_at(bph));
                let mut as_came = Vec::new();
                let mut next = 1.0;
                for c in s.chunks(FS as usize / 10) {
                    live.push(c);
                    if live.duration_s() + 1e-9 >= next {
                        let r = live.reading_at(next, 10.0);
                        as_came.push((next, r.rate_s_per_day, r.beats_used));
                        next += 1.0;
                    }
                }
                live.settle();
                let mut sc = crate::stream::StreamConfig::default();
                sc.analysis.bph = bph;
                let log = crate::stream::analyze_samples(&s, FS, &sc);
                let opened = LiveAnalyzer::from_log(log, cfg_at(bph));
                let off = |v: Option<f64>, beats: usize| {
                    let m = if beats >= SHORT_FIT_BEATS {
                        RATE_MARGIN
                    } else {
                        SHORT_MARGIN
                    };
                    v.is_some_and(|v| (v - SYNTH_RATE).abs() > m)
                };
                let case = format!("{snr_db} dB, seed {seed}, silent {gap:?}, {bph:?}");
                for &(t, r, beats) in &as_came {
                    let st = live.reading_at(t, 10.0);
                    let o = opened.reading_at(t, 10.0);
                    let opened_off = o
                        .rate_s_per_day
                        .is_some_and(|v| (v - SYNTH_RATE).abs() > RATE_MARGIN);
                    if !opened_off && (off(r, beats) || off(st.rate_s_per_day, st.beats_used)) {
                        out.push(format!(
                            "{case} at {t} s: live {r:?} on {beats}, stopped {:?} on {}, opened {:?}",
                            st.rate_s_per_day, st.beats_used, o.rate_s_per_day
                        ));
                    }
                }
                // Read again by the end: the fix is not a blank.
                let end = s.len() as f64 / FS as f64;
                let last = as_came.last().map(|a| (a.1, a.2));
                for (who, (r, beats)) in [
                    ("live", last.unwrap_or((None, 0))),
                    ("stopped", {
                        let st = live.reading_at(end, 10.0);
                        (st.rate_s_per_day, st.beats_used)
                    }),
                ] {
                    let read = r.is_some_and(|v| (v - SYNTH_RATE).abs() <= RATE_MARGIN)
                        && beats >= SHORT_FIT_BEATS;
                    if snr_db >= 20.0 && !read {
                        out.push(format!(
                            "{case}: {who} not read again by the end: {r:?} on {beats}"
                        ));
                    }
                }
            }
        }
    }
    out
}

#[test]
fn a_loud_watch_back_from_a_silence_late_in_a_take_reads_its_own_rate() {
    let p = partings(30.0, 15.0);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_loud_watch_back_from_a_silence_early_in_a_take_reads_its_own_rate() {
    let p = partings(30.0, 3.0);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_20_db_back_from_a_silence_late_in_a_take_reads_its_own_rate() {
    let p = partings(20.0, 15.0);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_20_db_back_from_a_silence_early_in_a_take_reads_its_own_rate() {
    let p = partings(20.0, 3.0);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_16_db_back_from_a_silence_late_in_a_take_reads_its_own_rate() {
    let p = partings(16.0, 15.0);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_16_db_back_from_a_silence_early_in_a_take_reads_its_own_rate() {
    let p = partings(16.0, 3.0);
    assert!(p.is_empty(), "{p:#?}");
}

/// A pass reads from the end of a silence a second or more long, told
/// from its tail by the sound before the window; silence at its end, or a
/// short one, is read as it is.
#[test]
fn a_pass_reads_the_sound_after_a_digital_silence() {
    let fs = 1000.0;
    let sound = |n: usize| vec![0.5_f32; n];
    let zeros = |n: usize| vec![0.0_f32; n];
    let cat = |parts: &[Vec<f32>]| parts.concat();
    assert_eq!(sound_after_silence(&sound(4000), fs), 0);
    assert_eq!(sound_after_silence(&zeros(4000), fs), 0);
    assert_eq!(
        sound_after_silence(&cat(&[sound(1000), zeros(1500), sound(1500)]), fs),
        2500
    );
    assert_eq!(
        sound_after_silence(&cat(&[sound(1000), zeros(1000), sound(2000)]), fs),
        2000,
        "exactly a second is a silence"
    );
    assert_eq!(
        sound_after_silence(&cat(&[sound(1000), zeros(999), sound(2001)]), fs),
        0,
        "a sample short of a second is not"
    );
    assert_eq!(
        sound_after_silence(&cat(&[sound(1000), zeros(900), sound(2100)]), fs),
        0,
        "shorter than the slowest beat: a quiet between beats"
    );
    assert_eq!(
        sound_after_silence(&cat(&[sound(2000), zeros(2000)]), fs),
        0,
        "a watch going quiet is read as it is"
    );
    // A window opening on the last 0.3 s of a silence, told by the sound
    // before it; a 0.3 s dropout is read as it is.
    let tail = cat(&[zeros(1000), zeros(300), sound(3700)]);
    assert_eq!(pass_sound(&tail, 4000, fs, 3.0), Some(300));
    let dropout = cat(&[sound(1000), zeros(300), sound(3700)]);
    assert_eq!(pass_sound(&dropout, 4000, fs, 3.0), Some(0));
    // A lock waits for 3 s of a 4 s window after a silence; a lock held,
    // for a second.
    assert_eq!(sound_needed_s(4.0, false), 3.0);
    assert_eq!(sound_needed_s(4.0, true), 1.0);
    let wait = |z: usize| pass_sound(&cat(&[zeros(1000 + z), sound(4000 - z)]), 4000, fs, 3.0);
    assert_eq!(wait(1000), Some(1000));
    assert_eq!(wait(1001), None);
}

/// One watch, then a digital silence of 4 to 6 s, then another at
/// another rate, on Auto: the lock is let go over the silence, as after
/// as long a stretch of quiet passes, and the second watch is read at its
/// own rate (Norm 114 on #2786). 17,570 is off every standard rate, so it
/// is read at 18,000 with no rate.
#[test]
fn a_new_watch_after_a_long_silence_is_guessed_afresh() {
    let watch = |bph: u32, duration_s: f64| {
        generate(
            &SynthConfig {
                duration_s,
                bph,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        )
        .samples
    };
    let swaps = [(18_000, 28_800), (28_800, 18_000), (17_570, 28_800)];
    for silence_s in [4.0, 4.9, 5.5, 6.0] {
        for (first, then) in swaps {
            let mut s = watch(first, 15.0);
            s.extend(std::iter::repeat_n(0.0, (silence_s * FS as f64) as usize));
            s.extend(watch(then, 30.0));
            let mut live = LiveAnalyzer::new(FS, cfg_at(None));
            for c in s.chunks(FS as usize / 10) {
                live.push(c);
            }
            let r = live.reading(10.0);
            let case = format!("{first} then {then} across {silence_s} s");
            assert_eq!(r.bph, Some(then), "{case}");
            assert!(
                r.rate_s_per_day
                    .is_some_and(|v| (v - SYNTH_RATE).abs() < 1.0),
                "{case}: {:?}",
                r.rate_s_per_day
            );
        }
    }
}
