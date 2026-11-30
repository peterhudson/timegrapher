//! A watch whose beats stand under [`MIN_SNR`] but whose timing is clear
//! is heard live by the timing, as the reading hears it (Norm 72 on
//! #2584): live, stopped and opened give one answer.

use super::*;
use crate::synth::{generate, SynthConfig};

/// The synth watch, 28,800 bph at 280°, `duration_s` long at `snr_db`.
fn watch_at(duration_s: f64, snr_db: f64) -> crate::audio::Audio {
    generate(
        &SynthConfig {
            duration_s,
            snr_db,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    )
}

fn cfg_at(bph: Option<u32>) -> LiveConfig {
    let mut c = LiveConfig::default();
    c.analysis.bph = bph;
    c
}

/// Live fed `samples` in 0.1 s blocks, `each` called every second.
fn listen_with(
    samples: &[f32],
    fs: u32,
    bph: Option<u32>,
    each: &mut impl FnMut(&LiveAnalyzer, f64),
) -> LiveAnalyzer {
    let mut live = LiveAnalyzer::new(fs, cfg_at(bph));
    let mut next = 1.0;
    for b in samples.chunks(fs as usize / 10) {
        live.push(b);
        if live.duration_s() + 1e-9 >= next {
            each(&live, next);
            next += 1.0;
        }
    }
    live.settle();
    live
}

fn opened_at(samples: &[f32], fs: u32, bph: Option<u32>) -> LiveAnalyzer {
    let mut s = crate::stream::StreamConfig::default();
    s.analysis.bph = bph;
    let log = crate::stream::analyze_samples(samples, fs, &s);
    LiveAnalyzer::from_log(log, cfg_at(bph))
}

/// The equivalence tests' rate margin, s/d (`tests/equivalence.rs`).
const RATE_MARGIN: f64 = 0.3;

/// The one second where a quiet watch's readings part: see [`partings`].
const SETTLING_S: f64 = 10.0;

/// A reading as the acceptance compares it: heard (with figures), its
/// beat rate, and its rate.
fn heard_of(r: &LiveReading) -> (bool, Option<u32>, Option<f64>) {
    let heard = r.watch_heard && r.listening.is_none() && r.rate_s_per_day.is_some();
    (
        heard,
        r.bph.filter(|_| heard),
        r.rate_s_per_day.filter(|_| heard),
    )
}

/// Where live as it comes, stopped and opened part, at every Average
/// Over each second from 1 s, for `snr_db` at `bph`; and where any of
/// them from `heard_from` s on does not hear the watch at 28,800 bph.
fn partings(snr_db: f64, bph: Option<u32>, duration_s: f64, heard_from: f64) -> Vec<String> {
    let a = watch_at(duration_s, snr_db);
    let mut as_comes = Vec::new();
    let stopped = listen_with(&a.samples, a.sample_rate, bph, &mut |l, t| {
        for avg in AVERAGES {
            as_comes.push((t, avg, heard_of(&l.reading_at(t, avg))));
        }
    });
    let opened = opened_at(&a.samples, a.sample_rate, bph);
    let mut out = Vec::new();
    for (t, avg, live) in as_comes {
        let s = heard_of(&stopped.reading_at(t, avg));
        let o = heard_of(&opened.reading_at(t, avg));
        // The rate within the equivalence tests' margin over 10 s and
        // more; a 2 s or 4 s average parts by more than that even at
        // 30 dB, where nothing here moves.
        let same = |x: &(bool, Option<u32>, Option<f64>), y: &(bool, Option<u32>, Option<f64>)| {
            x.0 == y.0
                && x.1 == y.1
                && (avg < 10.0
                    || match (x.2, y.2) {
                        (Some(p), Some(q)) => (p - q).abs() <= RATE_MARGIN,
                        (p, q) => p.is_none() && q.is_none(),
                    })
        };
        // At 10 s the reading opened has its 10 s; live's pass settles
        // its sound a quarter second behind what it has heard, so it
        // judges the timing from the pass after, by 11 s.
        let settling = (t - SETTLING_S).abs() < 1e-9;
        if !settling && (!same(&live, &s) || !same(&live, &o)) {
            out.push(format!(
                "{snr_db} dB {bph:?} {t} s/{avg} s: live {live:?} stopped {s:?} opened {o:?}"
            ));
        }
        if t >= heard_from {
            for (how, r) in [("live", live), ("stopped", s), ("opened", o)] {
                if !(r.0 && r.1 == Some(28_800)) {
                    out.push(format!(
                        "{snr_db} dB {bph:?} {t} s/{avg} s: {how} not heard {r:?}"
                    ));
                }
            }
        }
    }
    out
}

/// Norm 72's acceptance 1 (#2584): between 12 and 16 dB, on Auto and set
/// to 28,800, live as it comes, stopped and opened give one answer at
/// every Average Over each second from 1 s (heard or not, beat rate, and
/// the rate within the equivalence margin over 10 s and more), and every
/// reading from 12 s hears the watch at 28,800 bph. At 20 dB, which
/// locks by its signal figure as before, the same holds. On main, live
/// heard none of 16 dB and under (Norm 72's table).
#[test]
fn a_quiet_watch_is_heard_live_stopped_and_opened_alike() {
    for bph in [None, Some(28_800)] {
        for snr_db in [20.0, 16.0, 15.0, 13.0, 12.0] {
            let p = partings(snr_db, bph, 20.0, 12.0);
            assert!(p.is_empty(), "{}", p.join("\n"));
        }
    }
}

/// Norm 72's acceptance 2: at 8 and 6 dB, where the reading opened hears
/// no watch, live locks on nowhere and gives no rate, as before.
#[test]
fn a_watch_the_reading_does_not_hear_is_not_heard_live() {
    for snr_db in [8.0, 6.0] {
        let a = watch_at(30.0, snr_db);
        let live = listen_with(&a.samples, a.sample_rate, None, &mut |l, t| {
            assert_eq!(l.bph(), None, "{snr_db} dB at {t} s");
        });
        let opened = opened_at(&a.samples, a.sample_rate, None);
        for t in [12.0, 20.0, 30.0] {
            for (how, l) in [("stopped", &live), ("opened", &opened)] {
                let r = l.reading_at(t, 10.0);
                assert!(!r.watch_heard, "{snr_db} dB {how} at {t} s: {r:?}");
                assert_eq!(r.rate_s_per_day, None, "{snr_db} dB {how} at {t} s");
            }
        }
    }
}

/// `first` seconds of the synth watch at `a_db`, then the same watch, the
/// same beats and noise draws, at `b_db` to `duration_s`.
fn watch_then(a_db: f64, first: f64, b_db: f64, duration_s: f64) -> crate::audio::Audio {
    let a = watch_at(duration_s, a_db);
    let b = watch_at(duration_s, b_db);
    let cut = (first * a.sample_rate as f64) as usize;
    let mut samples = a.samples[..cut].to_vec();
    samples.extend_from_slice(&b.samples[cut..]);
    crate::audio::Audio {
        samples,
        sample_rate: a.sample_rate,
    }
}

/// Norm 72's ruling 3: a watch locked on by its signal figure that goes
/// quiet under it stays heard while its timing still hears it, on Auto
/// and set to 28,800. 30 dB to 20 s, then 15 dB: live holds 28,800 and
/// its 10 s readings hear the watch to the end. On main the lock let go
/// 5 s into the quiet and nothing was read after.
#[test]
fn a_watch_gone_quiet_stays_heard_by_its_timing() {
    let a = watch_then(30.0, 20.0, 15.0, 40.0);
    for bph in [None, Some(28_800)] {
        let live = listen_with(&a.samples, a.sample_rate, bph, &mut |l, t| {
            if t >= 4.0 {
                assert_eq!(l.bph(), Some(28_800), "{bph:?} at {t} s");
            }
        });
        for t in [25.0, 30.0, 35.0, 40.0] {
            let r = live.reading_at(t, 10.0);
            assert!(
                r.watch_heard && r.rate_s_per_day.is_some(),
                "{bph:?} at {t} s: {r:?}"
            );
        }
    }
}

/// Norm 72's ruling 3, the other way: a quiet watch heard by its timing
/// that is taken off is let go. 15 dB to 20 s, then that take's noise
/// alone (the watch at 15 dB less the same watch with no noise): live
/// on Auto has locked on by 12 s and, as the sound comes, let go by the
/// end, about 10 s after the watch (a stop then puts back the lock that
/// read the watch, #2112).
#[test]
fn a_quiet_watch_taken_off_is_let_go() {
    let noisy = watch_at(45.0, 15.0);
    let clean = watch_at(45.0, 200.0);
    let cut = 20 * noisy.sample_rate as usize;
    let mut samples = noisy.samples[..cut].to_vec();
    samples.extend(
        noisy.samples[cut..]
            .iter()
            .zip(&clean.samples[cut..])
            .map(|(n, c)| n - c),
    );
    let mut held = Vec::new();
    listen_with(&samples, noisy.sample_rate, None, &mut |l, t| {
        held.push((t, l.bph()))
    });
    assert!(held.contains(&(12.0, Some(28_800))), "{held:?}");
    assert!(held.contains(&(45.0, None)), "{held:?}");
}

/// Norm 72's ruling 4: a file's read on Auto hears the lock live takes by
/// the timing, so a 15 dB watch's rate is not guessed and its read stops
/// listening at the lock; at 8 dB no lock is heard, as before.
#[test]
fn a_files_read_follows_the_lock_by_the_timing() {
    let a = watch_at(30.0, 15.0);
    let cfg = AnalysisConfig::default();
    let fs = a.sample_rate as f64;
    assert!(crate::stream::lock_heard_in(&a.samples, fs, 28_800, &cfg));
    let s = crate::stream::StreamConfig::default();
    assert!(!crate::stream::analyze_samples(&a.samples, a.sample_rate, &s).rate_guessed);
    let quiet = watch_at(30.0, 8.0);
    assert!(!crate::stream::lock_heard_in(
        &quiet.samples,
        fs,
        28_800,
        &cfg
    ));
}
