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
/// the issue starting at `start`: 0.5 to 8 s, Auto and set, on the noise
/// `seeds` (#2780's acceptance: 1 to 4; seed 1 on pull requests, 2 to 4 on
/// main only, Norm 218 on #3207). A reading off by more than its margin
/// parts; one opened off too (#2720) is not held here. Also whether every
/// take read the watch again at its end, live and stopped.
fn partings(snr_db: f64, start: f64, seeds: &[u64]) -> Vec<String> {
    let mut out = Vec::new();
    for &seed in seeds {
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
    let p = partings(30.0, 15.0, &[1]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_loud_watch_back_from_a_silence_late_in_a_take_reads_its_own_rate_seeds_2_to_4_on_main() {
    let p = partings(30.0, 15.0, &[2, 3, 4]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_loud_watch_back_from_a_silence_early_in_a_take_reads_its_own_rate() {
    let p = partings(30.0, 3.0, &[1]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_loud_watch_back_from_a_silence_early_in_a_take_reads_its_own_rate_seeds_2_to_4_on_main() {
    let p = partings(30.0, 3.0, &[2, 3, 4]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_20_db_back_from_a_silence_late_in_a_take_reads_its_own_rate() {
    let p = partings(20.0, 15.0, &[1]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_20_db_back_from_a_silence_late_in_a_take_reads_its_own_rate_seeds_2_to_4_on_main() {
    let p = partings(20.0, 15.0, &[2, 3, 4]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_20_db_back_from_a_silence_early_in_a_take_reads_its_own_rate() {
    let p = partings(20.0, 3.0, &[1]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_20_db_back_from_a_silence_early_in_a_take_reads_its_own_rate_seeds_2_to_4_on_main() {
    let p = partings(20.0, 3.0, &[2, 3, 4]);
    assert!(p.is_empty(), "{p:#?}");
}

/// Main only (Norm 228 on #3215).
#[test]
fn a_watch_at_16_db_back_from_a_silence_late_in_a_take_reads_its_own_rate_on_main() {
    let p = partings(16.0, 15.0, &[1]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_16_db_back_from_a_silence_late_in_a_take_reads_its_own_rate_seeds_2_to_4_on_main() {
    let p = partings(16.0, 15.0, &[2, 3, 4]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_16_db_back_from_a_silence_early_in_a_take_reads_its_own_rate() {
    let p = partings(16.0, 3.0, &[1]);
    assert!(p.is_empty(), "{p:#?}");
}

#[test]
fn a_watch_at_16_db_back_from_a_silence_early_in_a_take_reads_its_own_rate_seeds_2_to_4_on_main() {
    let p = partings(16.0, 3.0, &[2, 3, 4]);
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

/// One watch, a 6 s silence, then `tail_s` of a watch at another rate,
/// fed to live in 0.1 s blocks, with what live locked on to at its end.
pub(crate) fn swapped(first: u32, then: u32, tail_s: f64) -> (Vec<f32>, Option<u32>) {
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
    let mut s = watch(first, 15.0);
    s.extend(std::iter::repeat_n(0.0, 6 * FS as usize));
    s.extend(watch(then, tail_s));
    let mut live = LiveAnalyzer::new(FS, cfg_at(None));
    for c in s.chunks(FS as usize / 10) {
        live.push(c);
    }
    (s, live.bph)
}

/// A file's reading follows live's lock through a silence (#2548): a
/// watch back after 6 s of silence, cut off 3 to 4 s after it is back,
/// is heard at its own rate by the file's lock (`stream::lock_heard_in`)
/// exactly where live locked on to it. Live waits for 3 s of sound to
/// lock; a lock reading the half-silent window, or waiting 1 s, parts.
/// Main only (Norm 228 on #3215).
#[test]
fn a_files_lock_follows_lives_through_a_silence_on_main() {
    let a = crate::analysis::AnalysisConfig::default();
    for tail in 30..=40 {
        let tail_s = tail as f64 / 10.0;
        for (first, then) in [(18_000, 28_800), (28_800, 18_000), (28_800, 21_600)] {
            let (s, live) = swapped(first, then, tail_s);
            let file = crate::stream::lock_heard_in(&s, FS as f64, then, &a);
            assert_eq!(
                file,
                live == Some(then),
                "{first} then {then}, {tail_s} s back: live {live:?}"
            );
        }
    }
}

/// The 30 dB watch through 1.5 s of silence at 15 s, fed in 0.1 s
/// blocks, with the seconds at which live had found a jump at the
/// watch's return.
fn through_a_short_silence(bph: Option<u32>, silence_s: f64) -> (LiveAnalyzer, Option<f64>) {
    let s = silenced(30.0, (15.0, 15.0 + silence_s), 1);
    let mut live = LiveAnalyzer::new(FS, cfg_at(bph));
    let mut found = None;
    for c in s.chunks(FS as usize / 10) {
        live.push(c);
        let back = 15.0 + silence_s;
        if found.is_none()
            && live
                .jumps()
                .iter()
                .any(|&j| (back..back + 1.0).contains(&j))
        {
            found = Some(live.duration_s() - back);
        }
    }
    (live, found)
}

/// The count across a silence is a guess, so it is a jump, even one too
/// short for a pass to be quiet (half a window of silence): no reading
/// fits beats from both sides of it (#2780).
#[test]
fn a_silence_is_a_jump_in_the_count() {
    for bph in [None, Some(28_800)] {
        let (live, found) = through_a_short_silence(bph, 1.5);
        assert!(found.is_some(), "{bph:?}: jumps {:?}", live.jumps());
        let jump = live.jumps().iter().copied().find(|&j| j > 16.5).unwrap();
        let r = live.reading_at(jump + 3.0, 10.0);
        assert!(
            r.span_s <= 3.0 + 1e-9,
            "{bph:?}: {} s across the jump",
            r.span_s
        );
    }
}

/// The watch back after a silence under [`QUIET_LET_GO_S`] (3 s, with a
/// held lock's 1 s wait, 4 s of quiet) keeps its lock on Auto, and is
/// found again within about a second and a half of its return: a lock
/// let go would wait 3 s for sound to lock again.
#[test]
fn the_watch_back_after_a_short_silence_keeps_its_lock() {
    let (live, found) = through_a_short_silence(None, 3.0);
    let found = found.expect("found again");
    assert!(found <= 1.5, "found {found} s after its return");
    assert_eq!(live.bph(), Some(28_800));
}

/// Live holds a pass's window and the second before it, which tells a
/// silence's tail ([`pass_sound`]), after every block once it has heard
/// that much.
#[test]
fn live_holds_the_sound_before_a_passs_window() {
    let s = silenced(30.0, (6.0, 8.0), 1);
    let mut live = LiveAnalyzer::new(FS, cfg_at(None));
    let fs = FS as f64;
    let need = (live.config().window_s * fs).ceil() as usize + silence_run(fs);
    for c in s.chunks(FS as usize / 10) {
        live.push(c);
        let heard = (live.duration_s() * fs).round() as usize;
        assert!(
            live.buf.len() >= need.min(heard),
            "{} at {}",
            live.buf.len(),
            heard
        );
    }
}

/// The first chunk read again from where the watch came back after a
/// silence, not from the window it was first heard in, keeps every beat
/// and amplitude window of the watch heard alone (#2780): read from the
/// window's start, it lost its first beats and cut the count.
#[test]
fn the_first_chunk_read_again_after_a_silence_keeps_every_beat() {
    let watch = generate(
        &SynthConfig {
            duration_s: 70.0,
            rate_s_per_day: 12.0,
            ..Default::default()
        },
        |_| 280.8,
        |_| 0.0,
    )
    .samples;
    let heard = |lead: f64| {
        let mut s = vec![0.0f32; (lead * f64::from(FS)) as usize];
        s.extend_from_slice(&watch);
        let mut live = LiveAnalyzer::new(FS, cfg_at(None));
        for b in s.chunks(960) {
            live.push(b);
        }
        live.settle();
        assert!(
            live.template_switch_s().is_some(),
            "the first chunk was read again"
        );
        let beats: Vec<(i64, f64)> = (live.beats().iter())
            .map(|b| (b.index, b.time - lead))
            .collect();
        let amp: Vec<f64> = (live.amplitude_windows().iter())
            .map(|w| w.start_s - lead)
            .collect();
        (beats, amp, live.jumps().to_vec())
    };
    let (alone, back) = (heard(0.0), heard(30.0));
    assert!(back.2.is_empty(), "no jump: {:?}", back.2);
    assert_eq!(back.0.len(), alone.0.len(), "beats");
    for (a, b) in alone.0.iter().zip(&back.0) {
        assert_eq!(a.0, b.0, "beat count at {:.4}", a.1);
        assert!((a.1 - b.1).abs() < 1e-6, "{a:?} {b:?}");
    }
    assert_eq!(back.1.len(), alone.1.len(), "amplitude windows");
    assert!((back.1[0] - alone.1[0]).abs() < 1e-6, "{:?}", back.1[0]);
}

/// A watch at 14 to 16 dB, under the signal figure, back from a digital
/// silence of 2 or 3 s early in a take, on Auto (#2816): live locks on to
/// 28,800 within 5 s of its return, the louder no later than the quieter,
/// every reading gives the watch's rate within its margin or no figures,
/// and the last reads it. On main a window ending in the silence read a
/// doubled signal figure and locked on to 72,000, and the rate guessed
/// over 10 s of sound with the silence in it was 72,000 too: the peaks
/// kept at it hid the watch until 24 to 30 s.
#[test]
fn a_quiet_watch_back_from_a_silence_is_locked_on_to_within_5_s() {
    let mut wrong = Vec::new();
    for seed in [1, 2] {
        for gap in [(3.0, 5.0), (3.0, 6.0), (4.0, 6.0), (4.0, 7.0)] {
            let mut locks = Vec::new();
            for snr_db in [14.0, 15.0, 16.0] {
                let case = format!("{snr_db} dB, seed {seed}, silent {gap:?}");
                let s = silenced(snr_db, gap, seed);
                let mut live = LiveAnalyzer::new(FS, cfg_at(None));
                let mut lock = None;
                let mut next = 1.0;
                let mut last = None;
                for c in s.chunks(FS as usize / 10) {
                    live.push(c);
                    let t = live.duration_s();
                    if lock.is_none() && t > gap.1 && live.bph == Some(28_800) {
                        lock = Some(t);
                    }
                    if t + 1e-9 >= next {
                        let r = live.reading_at(next, 10.0);
                        let m = if r.beats_used >= SHORT_FIT_BEATS {
                            RATE_MARGIN
                        } else {
                            SHORT_MARGIN
                        };
                        let off = r.rate_s_per_day.map(|v| (v - SYNTH_RATE).abs() > m);
                        if off == Some(true) {
                            wrong.push(format!("{case}: at {next} s {:?}", r.rate_s_per_day));
                        }
                        last = Some(off == Some(false));
                        next += 1.0;
                    }
                }
                if !lock.is_some_and(|l| l <= gap.1 + 5.0) {
                    wrong.push(format!("{case}: locked at {lock:?}"));
                }
                if last != Some(true) {
                    wrong.push(format!("{case}: not read at the end"));
                }
                locks.push(lock.unwrap_or(f64::INFINITY));
            }
            if locks.windows(2).any(|w| w[1] > w[0]) {
                wrong.push(format!(
                    "seed {seed}, silent {gap:?}: louder locks later {locks:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The signal figure's floor is the median of a window's sound: a digital
/// silence in it, a run of the envelope's exact zeros a second or more
/// long ([`silent_runs`]), is no noise (#2816). Shorter runs are read as
/// they are.
#[test]
fn a_digital_silence_is_no_noise_floor() {
    let fs = 1000.0;
    let run = silence_run(fs);
    let floor_of = |x: &[f32]| snr_floor(x, &silent_runs(x, fs));
    let sound: Vec<f32> = (0..7 * run)
        .map(|i| 0.01 + (i % 10) as f32 * 0.001)
        .collect();
    let silent = |n: usize| vec![0.0_f32; n];
    let floor = floor_of(&sound);
    assert_eq!(floor_of(&[sound.clone(), silent(run)].concat()), floor);
    // Mostly silence: still the sound's own floor.
    assert_eq!(floor_of(&[sound.clone(), silent(8 * run)].concat()), floor);
    // Leading too, a whole number of the floor's every-7th samples long.
    let lead = run.div_ceil(7) * 7;
    assert_eq!(floor_of(&[silent(lead), sound.clone()].concat()), floor);
    assert!(
        floor_of(&[sound.clone(), silent(run - 1)].concat()) < floor,
        "a run under a second is read"
    );
    assert_eq!(floor_of(&silent(2 * run)), 0.0);
}

/// The signal figure's peaks are read over the same sound as its floor:
/// beats placed in a digital silence before a watch, whose peaks are
/// zero, do not pull its median down (#2816).
#[test]
fn beats_in_a_digital_silence_are_no_peaks() {
    let fs = 1000.0;
    let run = silence_run(fs);
    // Most of the beats in the silence: kept, they would make the median
    // peak zero.
    let mut env = vec![0.0_f32; 5 * run];
    let beats_from = env.len();
    env.extend((0..2 * run).map(|i| if i % 100 == 0 { 1.0 } else { 0.1 }));
    let at = |k: usize| Beat {
        index: k as i64,
        time: k as f64 / fs,
        quality: 1.0,
    };
    let watch: Vec<Beat> = (beats_from..env.len()).step_by(100).map(at).collect();
    let with_silent: Vec<Beat> = (0..env.len()).step_by(100).map(at).collect();
    let own = snr(&env, fs, &watch).unwrap();
    assert!((own - 10.0).abs() < 1e-3, "{own}");
    assert_eq!(snr(&env, fs, &with_silent), Some(own));
    assert!(with_silent.len() > 2 * watch.len());
    assert_eq!(snr(&env[..beats_from], fs, &with_silent[..50]), None);
}

/// A file's read on live's passes locks as live does: a window of 2 s of
/// sound then 2 s of digital silence locks on to no rate, where its floor
/// read over the silence locked on to 72,000 (#2816).
#[test]
fn a_window_ending_in_a_silence_locks_on_to_no_wrong_rate() {
    let a = LiveConfig::default().analysis;
    let s = silenced(16.0, (3.0, 6.0), 1);
    let fs = FS as f64;
    let win = (LiveConfig::default().window_s * fs) as usize;
    let x = &s[..(5.0 * fs) as usize];
    assert_eq!(lock_rate_in(x, win, fs, &a, MIN_SNR), None);
}

/// The sound before a digital silence `x` ends in: a closing run of
/// [`silence_run`] zeros or more is cut, a shorter one kept, and all
/// silence is kept as it is.
#[test]
fn the_sound_before_a_closing_silence_ends_where_it_starts() {
    let fs = 1000.0;
    let run = silence_run(fs);
    let x = |zeros: usize| [vec![0.5_f32; 500], vec![0.0; zeros]].concat();
    assert_eq!(sound_before_silence(&x(run), fs), 500);
    assert_eq!(sound_before_silence(&x(run - 1), fs), 500 + run - 1);
    assert_eq!(sound_before_silence(&x(0), fs), 500);
    assert_eq!(sound_before_silence(&vec![0.0; 2 * run], fs), 2 * run);
}

/// The rate a quiet pass on Auto reads its peaks at is guessed over the
/// held sound after its latest digital silence, and before one it ends
/// in: 10 s with 3 s of silence in it, or ending in 2 s of it, name the
/// watch's 28,800, where the silence read in named 72,000 (#2816).
#[test]
fn the_held_guess_reads_no_digital_silence() {
    let a = LiveConfig::default().analysis;
    let s = silenced(16.0, (3.0, 6.0), 1);
    let fs = FS as f64;
    let at = |t: f64| (t * fs) as usize;
    // A silence 3 s into the 10 s held before 10 s.
    assert_eq!(held_guess(&s[..at(10.0)], 0, 0.0, fs, &a), 28_800);
    // Part of a silence at its start, told by the sound before it.
    assert_eq!(held_guess(&s[..at(15.5)], 0, 0.0, fs, &a), 28_800);
    // 3 s of sound, then 2 s of silence at its end.
    assert_eq!(held_guess(&s[..at(5.0)], 0, 0.0, fs, &a), 28_800);
}

/// Walter 283's input on #3363: the quick-listen guide clip with 6 s of
/// silence at 40 s, masked 60 to 65 s. Just after the mask the stretch
/// holds good beats but too few to fit: a beat being found, never no
/// beats heard over them, read live, stopped and opened alike, at Average
/// Over 2, 4 and 10 s (Norm 260's ruling). At 10 s, figures come once 4 s
/// of beats are fitted, the same stopped and opened.
#[test]
fn good_beats_after_a_mask_with_no_fit_are_a_beat_being_found() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let mut s = crate::audio::load(&clip).expect("the guide clip").samples;
    let at = 40 * FS as usize;
    s.splice(at..at, std::iter::repeat_n(0.0f32, 6 * FS as usize));
    s.truncate(80 * FS as usize);
    let masked = [(60.0, 65.0)];
    let ends: Vec<f64> = (0..=32).map(|k| 60.0 + 0.5 * f64::from(k)).collect();
    let averages = [2.0, 4.0, 10.0];
    let mut live = LiveAnalyzer::new(FS, cfg_at(None));
    live.set_masked(&masked);
    let mut as_came = Vec::new();
    let mut next = 0;
    for c in s.chunks(FS as usize / 10) {
        live.push(c);
        while next < ends.len() && live.duration_s() + 1e-9 >= ends[next] {
            for average in averages {
                as_came.push((
                    ends[next],
                    average,
                    live.reading_at(ends[next], average),
                    live.settled_s(),
                ));
            }
            next += 1;
        }
    }
    live.settle();
    let log = crate::stream::analyze_samples(&s, FS, &crate::stream::StreamConfig::default());
    let mut opened = LiveAnalyzer::from_log(log, cfg_at(None));
    opened.set_masked(&masked);
    // Good beats in the stretch after the mask, as far as `to`: live
    // as it came had settled its beats only so far.
    let good = |a: &LiveAnalyzer, t: f64, average: f64, to: f64| {
        let from = (t - average).max(65.0);
        a.beats()
            .iter()
            .any(|b| b.is_good() && b.time > from && b.time <= t.min(to))
    };
    let mut found = 0;
    for (t, average, came, settled) in &as_came {
        if *t <= 65.0 {
            continue;
        }
        let stopped = live.reading_at(*t, *average);
        let file = opened.reading_at(*t, *average);
        let readers = [
            ("live", came, &live, *settled),
            ("stopped", &stopped, &live, f64::INFINITY),
            ("opened", &file, &opened, f64::INFINITY),
        ];
        for (who, r, a, to) in readers {
            if good(a, *t, *average, to) {
                assert!(!r.no_beat(), "{who} at {t} s over {average} s: {r:?}");
            }
        }
        if *average == 10.0 && *t <= 66.0 {
            found += 1;
            assert!(
                stopped.finding_beat && file.finding_beat,
                "{t} s: {stopped:?} {file:?}"
            );
        }
        if *average == 10.0 && *t >= 70.0 {
            assert!(stopped.rate_s_per_day.is_some(), "{t} s: {stopped:?}");
            assert!(file.rate_s_per_day.is_some(), "{t} s: {file:?}");
        }
    }
    assert_eq!(found, 2);
}

/// Norm 261 on #3369: the guide clip's first 30 s, then the watch gone,
/// with only a faint hiss. Once its last beat is over a second before a
/// reading's end, its beats are leaving the window, not arriving: never a
/// beat being found, read stopped and opened, at Average Over 2 and 10 s.
#[test]
fn a_watchs_last_beats_leaving_the_window_are_not_a_beat_being_found() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let mut s = crate::audio::load(&clip).expect("the guide clip").samples;
    s.truncate(30 * FS as usize);
    let mut seed = 1u32;
    s.extend((0..60 * FS as usize).map(|_| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (f64::from(seed >> 8) / f64::from(1u32 << 24) - 0.5) as f32 * 1e-3
    }));
    let mut live = LiveAnalyzer::new(FS, cfg_at(None));
    for c in s.chunks(FS as usize / 10) {
        live.push(c);
    }
    live.settle();
    let log = crate::stream::analyze_samples(&s, FS, &crate::stream::StreamConfig::default());
    let opened = LiveAnalyzer::from_log(log, cfg_at(None));
    for k in 0..=130 {
        let t = 25.0 + 0.5 * f64::from(k);
        for average in [2.0, 10.0] {
            for (who, a) in [("stopped", &live), ("opened", &opened)] {
                let r = a.reading_at(t, average);
                let last = (a.beats().iter().rev())
                    .find(|b| b.is_good() && b.time <= t)
                    .map_or(f64::NEG_INFINITY, |b| b.time);
                if t - last > crate::clean::COUNT_GAP_S {
                    assert!(!r.finding_beat, "{who} at {t} s over {average} s: {r:?}");
                }
            }
        }
    }
}

/// Vernon 399's mutant M7 on #3369: a take's first second, heard live
/// and read back with Average Over 10 s, still awaits its verdict, so good beats with no
/// fit yet there read Under 10 s Heard, never a beat being found: the
/// no-fit rule leaves a reading awaiting its verdict alone (Norm 260's
/// ruling, item 2). The guide clip, on Auto and set.
#[test]
fn a_takes_first_second_is_under_ten_seconds_heard_not_a_beat_being_found() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let mut s = crate::audio::load(&clip).expect("the guide clip").samples;
    // Enough after the first second that live's beats there are final.
    s.truncate(20 * FS as usize);
    for bph in [None, Some(18_000)] {
        let mut live = LiveAnalyzer::new(FS, cfg_at(bph));
        for c in s.chunks(FS as usize / 20) {
            live.push(c);
        }
        for k in 4..19 {
            let t = 0.05 * f64::from(k);
            let r = live.reading_at(t, 10.0);
            assert!(r.listening.is_some(), "{bph:?} at {t} s: {r:?}");
            assert!(!r.finding_beat, "{bph:?} at {t} s: {r:?}");
        }
    }
}

/// Read as a file, as the app and `record --live` read, the guide clip with
/// its sound lost for 1.5 or 3 s from 20 s says at every reading what the
/// newest read says: a rate, or a beat being found until it has one, never
/// a watch heard with neither, for about 5 s (Norm 261, #3434). Average
/// Over 10 s, every 0.5 s from 18 to 45 s.
#[test]
fn after_a_dropout_a_reading_as_a_file_has_a_rate_or_finds_the_beat() {
    let clip = guide_clip_paused(0.0, 45.0);
    for gap_s in [1.5, 3.0] {
        let mut s = clip.clone();
        s[20 * FS as usize..((20.0 + gap_s) * FS as f64) as usize].fill(0.0);
        let mut live = LiveAnalyzer::new(FS, cfg_at(None)).with_figures_as_file();
        let mut found = 0;
        for (k, c) in s.chunks(FS as usize / 2).enumerate() {
            live.push(c);
            let t = (k + 1) as f64 / 2.0;
            if t < 18.0 {
                continue;
            }
            assert!(live.reads_as_file(), "{gap_s} s gap at {t} s");
            live.read_as_file_now();
            let r = live.reading(10.0);
            let rated = r.rate_s_per_day.is_some();
            assert_eq!(
                (r.watch_heard, r.finding_beat),
                (rated, !rated),
                "{gap_s} s gap at {t} s: {r:?}"
            );
            found += usize::from(r.finding_beat);
        }
        let r = live.reading(10.0);
        assert!(r.rate_s_per_day.is_some(), "{gap_s} s gap, at the end");
        assert!((4..=16).contains(&found), "{gap_s} s gap: {found} found");
    }
}

/// The quick-listen guide clip with `gap_s` of digital silence put in at
/// 40 s, cut to `len_s` (Walter 288 on #3371).
fn guide_clip_paused(gap_s: f64, len_s: f64) -> Vec<f32> {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let mut s = crate::audio::load(&clip).expect("the guide clip").samples;
    let at = 40 * FS as usize;
    s.splice(
        at..at,
        std::iter::repeat_n(0.0f32, (gap_s * FS as f64) as usize),
    );
    s.truncate((len_s * FS as f64) as usize);
    s
}

/// Readings at Average Over `average_s` ending at `ends`: live as it came
/// (`push`), each read once its beats had settled to its end, then the
/// same analyzer stopped, and the take opened (`from_log`).
fn three_readers(
    s: &[f32],
    ends: &[f64],
    average_s: f64,
) -> [(&'static str, Vec<LiveReading>, Vec<Beat>); 3] {
    let mut live = LiveAnalyzer::new(FS, cfg_at(None));
    let mut came = Vec::new();
    for c in s.chunks(FS as usize / 10) {
        live.push(c);
        while came.len() < ends.len() && live.settled_s() >= ends[came.len()] {
            came.push(live.reading_at(ends[came.len()], average_s));
        }
    }
    live.settle();
    let log = crate::stream::analyze_samples(s, FS, &crate::stream::StreamConfig::default());
    let opened = LiveAnalyzer::from_log(log, cfg_at(None));
    let read = |a: &LiveAnalyzer| ends.iter().map(|&t| a.reading_at(t, average_s)).collect();
    [
        ("live", came, live.beats().to_vec()),
        ("stopped", read(&live), live.beats().to_vec()),
        ("opened", read(&opened), opened.beats().to_vec()),
    ]
}

/// Walter 288's input on #3371, the guide clip with a pause of digital
/// silence at 40 s and no mask, with pauses of 6 (his), 8, 10 and 12 s
/// (Norm 261 on #3377), read at Average Over 10 s every 0.5 s from 44 to
/// 75 s, stopped and opened, and live as it came for the 6 s pause. Once
/// the beats are back, no reader says the run is too short; each finds
/// the beat until it gives a rate, and once it gives one, every later
/// reading gives one too. On main opened read "too short" from 50 to 54.5 s after
/// the 6 s pause, once the last beat before it left the look back; with
/// the verdict borrowed only within the reading's look back, the 8 s pause
/// still gave figures, then "too short" at 55 s (Norm 261's ruling, as
/// amended). Stopped and opened give a rate from the same step after the
/// 6 s pause; after the longer ones live's re-lock is a jump, and the
/// bare stopped analyzer reads its own way there (Norm 261 on #3377).
#[test]
fn figures_after_a_pause_stay_while_the_run_since_is_regular() {
    let ends: Vec<f64> = (0..=62).map(|k| 44.0 + 0.5 * f64::from(k)).collect();
    for gap in [6.0, 8.0, 10.0, 12.0] {
        let s = guide_clip_paused(gap, 77.0);
        let mut first_rate = Vec::new();
        for (who, readings, beats) in three_readers(&s, &ends, 10.0) {
            if who == "live" && gap > 6.0 {
                continue;
            }
            assert_eq!(readings.len(), ends.len(), "{who} {gap} s");
            // The first beat back after the pause.
            let back = beats
                .iter()
                .find(|b| b.is_good() && b.time > 41.0)
                .unwrap()
                .time;
            let mut rated = None;
            for (&t, r) in ends.iter().zip(&readings).filter(|(&t, _)| t > back) {
                let too_short = (r.caveats.iter()).any(|c| {
                    matches!(
                        c,
                        Caveat::NoWatch {
                            reason: NoWatchReason::TooShort
                        }
                    )
                });
                assert!(!too_short, "{who} {gap} s pause at {t} s: {r:?}");
                // Finding the beat is no verdict of no watch (#3380).
                assert!(
                    !r.finding_beat
                        || (measure::no_watch_reason_in(&r.caveats))
                            .is_none_or(NoWatchReason::beats_were_regular),
                    "{who} {gap} s pause at {t} s: {r:?}"
                );
                match (r.rate_s_per_day, rated) {
                    (Some(_), None) => rated = Some(t),
                    (Some(_), Some(_)) => {}
                    (None, Some(from)) => {
                        panic!("{who} {gap} s pause at {t} s, rated from {from} s: {r:?}")
                    }
                    // No figures yet: a beat being found. With no fit at
                    // all yet, its state is #3363's.
                    (None, None) => assert!(
                        r.finding_beat || r.beats_used == 0,
                        "{who} {gap} s pause at {t} s: {r:?}"
                    ),
                }
            }
            let rated = rated.unwrap_or_else(|| panic!("{who} {gap} s: no rate after the pause"));
            // After Walter's 6 s pause, before the run's own window fits.
            if gap == 6.0 {
                assert!(rated < 55.0, "{who}: rated only from {rated} s");
            }
            first_rate.push(rated);
        }
        if gap == 6.0 {
            assert_eq!(first_rate[1], first_rate[2], "stopped and opened");
        }
    }
}

/// The other side of Norm 261's ruling on #3371: the guide clip's first
/// 30 s, then the corpus's empty stand (`ym42_DU_65h_excerpt_emptystand`),
/// read at Average Over 10 s every 0.5 s from 30 to 60 s, live, stopped
/// and opened. Once the watch's last beat is over 1 s before a reading's
/// end, no reader finds the beat in the stand's noise, and none gives a
/// rate once under 4 s of the watch's beats are left in its window, or
/// hears a watch once they are all gone from it. It reads the same on
/// main: the noise's run is no regular run, so it gets today's verdict.
#[test]
fn noise_after_the_watch_is_never_a_beat_found() {
    let Some(root) = std::env::var_os("TIMEGRAPHER_CORPUS").map(std::path::PathBuf::from) else {
        assert!(
            std::env::var_os("TIMEGRAPHER_REQUIRE_CORPUS").is_none(),
            "TIMEGRAPHER_CORPUS is not set"
        );
        eprintln!("SKIP noise after the watch: TIMEGRAPHER_CORPUS not set");
        return;
    };
    let mut s = guide_clip_paused(0.0, 30.0);
    let stand = root.join("takes/ym42_DU_65h_excerpt_emptystand/take_part01-001.flac");
    let stand = crate::audio::load(&stand).expect("the empty stand").samples;
    s.extend_from_slice(&stand[..30 * FS as usize]);
    let ends: Vec<f64> = (0..=60).map(|k| 30.0 + 0.5 * f64::from(k)).collect();
    for (who, readings, beats) in three_readers(&s, &ends, 10.0) {
        let last = beats
            .iter()
            .rfind(|b| b.is_good() && b.time <= 30.0)
            .unwrap()
            .time;
        for (&t, r) in ends.iter().zip(&readings).filter(|(&t, _)| t - last > 1.0) {
            assert!(!r.finding_beat, "{who} at {t} s: {r:?}");
            // Under 4 s of the watch's beats left in the window, no fit
            // gives figures: the rest is the stand's noise.
            if t - last > 10.0 - measure::fit_span::LEAST_FIT_SPAN_S {
                assert!(r.rate_s_per_day.is_none(), "{who} at {t} s: {r:?}");
            }
            // The watch's beats gone from the window: no watch is heard.
            if t - last > 10.0 {
                assert!(!r.watch_heard, "{who} at {t} s: {r:?}");
            }
        }
    }
}

/// A pause longer than the look back still starts the count again (Norm
/// 261's ruling on #3371, item 4): after the guide clip's 16 s pause at
/// 40 s, opened, at Average Over 10 s, no window before the run ends
/// within [`SCATTER_LOOKBACK_S`] of its first beat (about 56 s), so from
/// 57 to 63 s, before the run's own window fits, its regular beats are
/// too short, with no rate (Vernon 401 on #3377).
#[test]
fn after_a_pause_longer_than_the_look_back_the_run_is_too_short() {
    let s = guide_clip_paused(16.0, 70.0);
    let log = crate::stream::analyze_samples(&s, FS, &crate::stream::StreamConfig::default());
    let opened = LiveAnalyzer::from_log(log, cfg_at(None));
    for k in 0..=12 {
        let t = 57.0 + 0.5 * f64::from(k);
        let r = opened.reading_at(t, 10.0);
        let too_short = Caveat::NoWatch {
            reason: NoWatchReason::TooShort,
        };
        assert!(r.caveats.contains(&too_short), "{t} s: {r:?}");
        assert!(r.rate_s_per_day.is_none(), "{t} s: {r:?}");
    }
}

/// The run's own pause is the latest one (Vernon 401 on #3377): the guide
/// clip with 20 s of silence at 10 s, longer than the look back, and 6 s
/// at its 40 s, so the second pause is at 60 to 66 s. Opened, at Average
/// Over 10 s, ends every 0.5 s from 66 to 80 s: the run after the short
/// pause stays heard, as the watch was heard just before it, so no
/// reading says too short, a rate comes by 70.5 s, and every later one
/// gives one. Read from the first pause, nothing before it was heard,
/// and it said too short from 70 to 74.5 s.
#[test]
fn the_run_after_a_short_pause_follows_a_long_one_and_stays_heard() {
    let mut s = guide_clip_paused(6.0, 76.0);
    let at = 10 * FS as usize;
    s.splice(at..at, std::iter::repeat_n(0.0f32, 20 * FS as usize));
    let log = crate::stream::analyze_samples(&s, FS, &crate::stream::StreamConfig::default());
    let opened = LiveAnalyzer::from_log(log, cfg_at(None));
    let mut rated = None;
    for k in 0..=28 {
        let t = 66.0 + 0.5 * f64::from(k);
        let r = opened.reading_at(t, 10.0);
        let too_short = Caveat::NoWatch {
            reason: NoWatchReason::TooShort,
        };
        assert!(!r.caveats.contains(&too_short), "{t} s: {r:?}");
        match (r.rate_s_per_day, rated) {
            (Some(_), None) => rated = Some(t),
            (None, Some(from)) => panic!("{t} s, rated from {from} s: {r:?}"),
            _ => {}
        }
    }
    assert!(rated.is_some_and(|t| t <= 70.5), "rated from {rated:?}");
}

/// Norm 261 on #3375: the guide clip's first 30 s, then the watch gone,
/// with only a faint hiss. From 30 to 50 s at Average Over 10 s, every
/// reading gives a rate, or says why not: a beat being found, no watch
/// heard, no beats heard, or under 10 s heard. Never a watch heard with no
/// figures, as the cards drew a bare unit for 1.5 s. Read live as it came
/// (its own figures and read as a file, as the app and `record --live`
/// read them), stopped and opened. A watch whose beats stop early in the
/// window says so, as no regular beat ([`NoWatchReason::StopsEarly`]).
#[test]
fn a_watch_that_stops_reads_no_regular_beat_never_a_bare_unit() {
    let s = clip_then_hiss(30, 30);
    let ends: Vec<f64> = (60..=100).map(|k| 0.5 * f64::from(k)).collect();
    let mut live = LiveAnalyzer::new(FS, cfg_at(None));
    let mut as_file = LiveAnalyzer::new(FS, cfg_at(None)).with_figures_as_file();
    let mut came = Vec::new();
    let mut next = 0;
    for c in s.chunks(FS as usize / 10) {
        live.push(c);
        as_file.push(c);
        while next < ends.len() && live.settled_s() + 1e-9 >= ends[next] {
            let t = ends[next];
            came.push((t, "live", live.reading_at(t, 10.0)));
            as_file.read_as_file_now();
            came.push((t, "as a file", as_file.reading_at(t, 10.0)));
            next += 1;
        }
    }
    live.settle();
    let log = crate::stream::analyze_samples(&s, FS, &crate::stream::StreamConfig::default());
    let opened = LiveAnalyzer::from_log(log, cfg_at(None));
    for &t in &ends {
        came.push((t, "stopped", live.reading_at(t, 10.0)));
        came.push((t, "opened", opened.reading_at(t, 10.0)));
    }
    assert_eq!(came.len(), 4 * ends.len());
    let mut stops = std::collections::BTreeSet::new();
    for (t, who, r) in &came {
        let says = r.rate_s_per_day.is_some()
            || r.finding_beat
            || !r.watch_heard
            || r.no_beat()
            || r.listening.is_some();
        assert!(says, "{who} at {t} s: {r:?}");
        let reason = measure::no_watch_reason_in(&r.caveats);
        if r.fit_waiting && !r.watch_heard && !r.finding_beat {
            assert_eq!(
                reason,
                Some(NoWatchReason::StopsEarly),
                "{who} at {t} s: {r:?}"
            );
            stops.insert(*who);
        }
        if reason == Some(NoWatchReason::StopsEarly) {
            assert!(
                !r.watch_heard && r.amplitude_deg.is_none(),
                "{who} at {t} s: {r:?}"
            );
        }
    }
    // Opened, no reading over this hiss rests on a short fit; live,
    // stopped and read as a file, some do.
    for who in ["live", "as a file", "stopped"] {
        assert!(stops.contains(who), "{who}: {stops:?}");
    }
}

/// The guide clip's first `watch_s` seconds, then a faint hiss for
/// `hiss_s`: the input of the #3375 tests.
fn clip_then_hiss(watch_s: usize, hiss_s: usize) -> Vec<f32> {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let mut s = crate::audio::load(&clip).expect("the guide clip").samples;
    s.truncate(watch_s * FS as usize);
    let mut seed = 1u32;
    s.extend((0..hiss_s * FS as usize).map(|_| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (f64::from(seed >> 8) / f64::from(1u32 << 24) - 0.5) as f32 * 1e-3
    }));
    s
}

/// Vernon 406's mutant M2 on #3397: a reading withheld by the fit-span
/// rule whose beats are a watch arriving, back after a short dropout of
/// hiss, is a beat being found, never [`NoWatchReason::StopsEarly`]
/// (Norm 261 on #3375, item 1: only the arriving case is Finding the
/// Beat).
#[test]
fn a_watch_arriving_on_a_short_fit_is_found_not_stopped() {
    let mut found = 0;
    for gap in [1, 2, 3] {
        let mut s = clip_then_hiss(30, gap);
        let back = s[..15 * FS as usize].to_vec();
        s.extend(back);
        let mut live = LiveAnalyzer::new(FS, cfg_at(None));
        for c in s.chunks(FS as usize / 10) {
            live.push(c);
        }
        live.settle();
        let from = (30 + gap) as f64;
        for k in 0..=32 {
            let t = from + 0.25 * f64::from(k);
            let r = live.reading_at(t, 10.0);
            let reason = measure::no_watch_reason_in(&r.caveats);
            assert_ne!(
                reason,
                Some(NoWatchReason::StopsEarly),
                "{gap} s gap, {t} s: {r:?}"
            );
            found += usize::from(r.fit_waiting && r.finding_beat);
        }
    }
    assert!(found > 0, "no reading arrived on a short fit");
}

/// Vernon 406's mutant M3 on #3397: hiss alone, no watch from the start,
/// is no watch for its own reason, never a watch whose beats stop early:
/// no reading carries [`NoWatchReason::StopsEarly`], and none carries two
/// no-watch reasons.
#[test]
fn hiss_alone_is_no_watch_for_its_own_reason_only() {
    let s = clip_then_hiss(0, 30);
    let mut live = LiveAnalyzer::new(FS, cfg_at(None));
    for c in s.chunks(FS as usize / 10) {
        live.push(c);
    }
    live.settle();
    let mut unheard = 0;
    for k in 0..=36 {
        let t = 12.0 + 0.5 * f64::from(k);
        let r = live.reading_at(t, 10.0);
        let reasons: Vec<_> = (r.caveats.iter())
            .filter_map(|c| match c {
                Caveat::NoWatch { reason } => Some(*reason),
                _ => None,
            })
            .collect();
        assert!(reasons.len() <= 1, "{t} s: {r:?}");
        assert!(
            !reasons.contains(&NoWatchReason::StopsEarly),
            "{t} s: {r:?}"
        );
        unheard += usize::from(!r.watch_heard && !r.finding_beat);
    }
    assert!(unheard > 0, "the hiss was heard as a watch");
}

/// A watch that pauses, with only a faint hiss, and comes back (#3520),
/// read as it comes, its own figures and read as a file as the app shows
/// them: once it is back each reading gives a rate, or says it is finding
/// the beat, hears no regular one or no beats, never a watch heard with no
/// figures, which the cards drew as a bare unit. 20 s back its figures are
/// the watch's own rate.
#[test]
fn a_watch_back_after_a_pause_is_found_never_a_bare_unit() {
    let cfg = SynthConfig {
        duration_s: 30.0,
        rate_s_per_day: SYNTH_RATE,
        ..Default::default()
    };
    let tick = generate(&cfg, |_| 270.0, |_| 0.0).samples;
    for gap in [2, 4, 6] {
        let mut s = tick.clone();
        let mut seed = 1u32;
        s.extend((0..gap * FS as usize).map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (f64::from(seed >> 8) / f64::from(1u32 << 24) - 0.5) as f32 * 1e-3
        }));
        s.extend_from_slice(&tick[..21 * FS as usize]);
        let back = (30 + gap) as f64;
        let mut live = LiveAnalyzer::new(FS, cfg_at(None));
        let mut as_file = LiveAnalyzer::new(FS, cfg_at(None)).with_figures_as_file();
        let (mut t, mut withheld) = (back + 0.5, 0);
        for c in s.chunks(FS as usize / 10) {
            live.push(c);
            as_file.push(c);
            while t <= back + 20.0 && live.settled_s() + 1e-9 >= t {
                as_file.read_as_file_now();
                for (who, l) in [("live", &live), ("as a file", &as_file)] {
                    let r = l.reading_at(t, 10.0);
                    let at = format!("{gap} s pause, {who} at {t} s: {r:?}");
                    let says = r.rate_s_per_day.is_some() || !r.watch_heard || r.no_beat();
                    assert!(says, "{at}");
                    withheld += usize::from(who == "as a file" && r.fit_waiting);
                    if t == back + 20.0 {
                        let rate = r.rate_s_per_day.expect(&at);
                        assert!((rate - SYNTH_RATE).abs() < RATE_MARGIN, "{at}");
                    }
                }
                t += 0.25;
            }
        }
        assert!(withheld > 0, "{gap} s pause: no reading was withheld");
    }
}

/// Norm 262's listens on #3380: a watch back from a pause of quiet noise
/// is being found, with no verdict of no watch beside it, as live reads it
/// and with its figures from reads as a file.
#[test]
fn a_beat_being_found_after_a_quiet_pause_is_no_verdict_of_no_watch() {
    crate::cores::on_every_core(
        &[(30.0, false), (14.0, false), (30.0, true)],
        |&(db, file)| {
            let cfg = SynthConfig {
                duration_s: 75.0,
                snr_db: db,
                ..Default::default()
            };
            let mut s = generate(&cfg, |_| 280.0, |_| 0.0).samples;
            let mut level: Vec<f32> = s[..FS as usize * 4].iter().map(|x| x.abs()).collect();
            level.sort_by(f32::total_cmp);
            let noise = f64::from(level[level.len() / 2]) / 0.6745;
            let mut r = crate::synth::Rng::new(3380);
            for x in &mut s[FS as usize * 40..FS as usize * 65] {
                *x = (r.normal() * noise) as f32;
            }
            let mut live = LiveAnalyzer::new(FS, cfg_at(None));
            if file {
                live = live.with_figures_as_file();
            }
            let mut finding = 0;
            for (k, c) in s.chunks(FS as usize / 4).enumerate() {
                live.push(c);
                if file && k >= 160 && k % 8 == 0 {
                    live.read_as_file_now();
                }
                let r = live.reading(20.0);
                if !r.finding_beat || k < 160 {
                    continue;
                }
                finding += 1;
                let why = measure::no_watch_reason_in(&r.caveats);
                assert!(
                    why.is_none_or(NoWatchReason::beats_were_regular),
                    "{db} dB, {file}, {} s: {why:?}",
                    0.25 * (k + 1) as f64
                );
            }
            assert!(finding > 20, "{db} dB, {file}: being found {finding} times");
        },
    );
}
