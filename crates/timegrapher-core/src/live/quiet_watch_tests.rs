//! A watch whose beats stand under [`MIN_SNR`] but whose timing is clear
//! is heard live by the timing, as the reading hears it (Norm 72 on
//! #2584): live, stopped and opened give one answer.

use super::*;
use crate::synth::{generate, SynthConfig};

/// The synth watch, 28,800 bph at 280°, `duration_s` long at `snr_db`.
fn watch_at(duration_s: f64, snr_db: f64) -> crate::audio::Audio {
    watch_drawn(duration_s, snr_db, 1)
}

/// [`watch_at`] with the noise drawn from `seed`.
fn watch_drawn(duration_s: f64, snr_db: f64, seed: u64) -> crate::audio::Audio {
    generate(
        &SynthConfig {
            duration_s,
            snr_db,
            seed,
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

/// The rate margin near the floor, 10 and 11 dB, s/d (Norm 88 on #2696):
/// live's beat timing on its 4 s windows parts from the opened read's by
/// up to about this at a signal figure near 2; a count gone wrong parts
/// by far more.
const FLOOR_RATE_MARGIN: f64 = 1.0;

/// The synth watch's own rate, s/d ([`SynthConfig`]'s default).
const SYNTH_RATE: f64 = 5.0;

/// Near the floor, where the reading opened gives no figures, the margin
/// of a 2 s or 4 s reading about the watch's own rate, s/d (Norm 88 on
/// #2696): a short reading scatters by tens of s/d even on clean beats; a
/// count gone wrong parts by hundreds.
const FLOOR_SHORT_MARGIN: f64 = 50.0;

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

/// Auto and set to 28,800, each with the noise drawn from seeds 1 to 4
/// (Norm 88 on #2696).
fn seeds() -> impl Iterator<Item = (Option<u32>, u64)> {
    [None, Some(28_800)]
        .into_iter()
        .flat_map(|bph| (1..=4).map(move |seed| (bph, seed)))
}

/// What [`partings`] asks of live as it comes and stopped against the
/// reading opened.
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    /// The same answer, and from `heard_from` s on all three hear the
    /// watch at 28,800 bph.
    Alike { heard_from: f64 },
    /// The same answer where live hears the watch, or no watch: never a
    /// rate the reading opened does not give (Norm 88 on #2696).
    Floor,
}

/// Where live as it comes or stopped part from the reading opened, at
/// every Average Over each second from 1 s, for `snr_db` at `bph`, as
/// `ask` asks.
fn partings(
    snr_db: f64,
    bph: Option<u32>,
    (duration_s, seed): (f64, u64),
    ask: Ask,
) -> Vec<String> {
    let a = watch_drawn(duration_s, snr_db, seed);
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
        let margin = match ask {
            Ask::Alike { .. } => RATE_MARGIN,
            Ask::Floor => FLOOR_RATE_MARGIN,
        };
        let same = |x: &(bool, Option<u32>, Option<f64>), y: &(bool, Option<u32>, Option<f64>)| {
            x.0 == y.0
                && x.1 == y.1
                && (avg < 10.0
                    || match (x.2, y.2) {
                        (Some(p), Some(q)) => (p - q).abs() <= margin,
                        (p, q) => p.is_none() && q.is_none(),
                    })
        };
        // At 10 s the reading opened has its 10 s; live's pass settles
        // its sound a quarter second behind what it has heard, so it
        // judges the timing from the pass after, by 11 s.
        let settling = (t - SETTLING_S).abs() < 1e-9;
        // Heard off the watch's own rate, by more than the floor's margins.
        let truth = if avg < 10.0 {
            FLOOR_SHORT_MARGIN
        } else {
            FLOOR_RATE_MARGIN
        };
        let off = |r: &(bool, Option<u32>, Option<f64>)| {
            r.0 && (r.1 != Some(28_800) || r.2.is_none_or(|v| (v - SYNTH_RATE).abs() > truth))
        };
        let parted = match ask {
            Ask::Alike { .. } => !same(&live, &s) || !same(&live, &o),
            // Where the reading opened hears the watch at its own rate,
            // the same; where it gives none or is off it (its beat finder
            // loses the watch), figures only of the watch itself (Norm 88
            // on #2696).
            Ask::Floor if o.0 && !off(&o) => (live.0 && !same(&live, &o)) || (s.0 && !same(&s, &o)),
            Ask::Floor => off(&live) || off(&s),
        };
        if !settling && parted {
            out.push(format!(
                "{snr_db} dB {bph:?} seed {seed} {t} s/{avg} s: live {live:?} stopped {s:?} opened {o:?}"
            ));
        }
        if matches!(ask, Ask::Alike { heard_from } if t >= heard_from) {
            for (how, r) in [("live", live), ("stopped", s), ("opened", o)] {
                if !(r.0 && r.1 == Some(28_800)) {
                    out.push(format!(
                        "{snr_db} dB {bph:?} seed {seed} {t} s/{avg} s: {how} not heard {r:?}"
                    ));
                }
            }
        }
    }
    out
}

/// Norm 72's acceptance 1 (#2584): between 12 and 16 dB, on Auto and set
/// to 28,800, over 60 s, live as it comes, stopped and opened give one
/// answer at every Average Over each second from 1 s (heard or not, beat
/// rate, and the rate within the equivalence margin over 10 s and more),
/// and every reading from 12 s hears the watch at 28,800 bph, on noise
/// seeds 1 to 4 (12 dB on seed 1 only). At 30, 20 and 18 dB, which lock
/// by their signal figure as before, the same holds. On main, live heard
/// none of 16 dB and under (Norm 72's table).
#[test]
fn a_quiet_watch_is_heard_live_stopped_and_opened_alike() {
    let mut p = Vec::new();
    for (bph, seed) in seeds() {
        for snr_db in [30.0, 20.0, 18.0, 16.0, 15.0, 13.0, 12.0] {
            // 12 dB on seeds 2 to 4 is held to the floor (Norm 88 on
            // #2696, #2711): live as it comes reads there on a tenth of
            // its beats now and then.
            if snr_db < 13.0 && seed > 1 {
                continue;
            }
            p.extend(partings(
                snr_db,
                bph,
                (60.0, seed),
                Ask::Alike { heard_from: 12.0 },
            ));
        }
    }
    assert!(p.is_empty(), "{}", p.join("\n"));
}

/// Norm 88's floor (#2696): from 8.5 to 12 dB in half steps, where
/// live's beat finding on a 4 s window goes wrong now and then, on Auto
/// and set to 28,800, over 60 s, at every Average Over each second from
/// 1 s, live as it comes and stopped either give the reading opened's
/// answer or no figures. Where the reading opened gives none (9 dB, its
/// own beat finder loses the watch, #2711), they give figures only of the
/// watch itself: never a rate the watch does not run at.
#[test]
fn a_watch_near_the_floor_is_read_as_opened_or_not_at_all() {
    let mut p = Vec::new();
    for (bph, seed) in seeds() {
        for snr_db in [12.0, 11.5, 11.0, 10.5, 10.0, 9.5, 9.0, 8.5] {
            p.extend(partings(snr_db, bph, (60.0, seed), Ask::Floor));
        }
    }
    assert!(p.is_empty(), "{}", p.join("\n"));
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

/// A pass heard by the timing alone takes only the beats the rate's fit
/// keeps (Norm 88 on #2696): at 10 dB on Auto, where the window's
/// template now and then slides on to the noise, no run of beats off the
/// watch's own beat is kept. Before, such runs, 25 to 46 ms off, were
/// kept and read (+66.8 s/d against the opened reading's +4.6).
#[test]
fn a_quiet_watchs_beats_stay_on_its_beat() {
    let a = watch_at(60.0, 10.0);
    let live = listen_with(&a.samples, a.sample_rate, None, &mut |_, _| {});
    // The synth's beat, +5 s/d, and its phase: the median of the beats'
    // offsets from it.
    let beat = 3600.0 / 28_800.0 * (1.0 - 5.0 / 86_400.0);
    let at = |t: f64| t - (t / beat).round() * beat;
    let mut offs: Vec<f64> = live.beats().iter().map(|b| at(b.time)).collect();
    offs.sort_by(f64::total_cmp);
    let phase = offs[offs.len() / 2];
    // A fifth of a beat (25 ms): far over the watch's scatter at 10 dB
    // (under 2 ms), and over where a beat's drop is placed again on its
    // side (13 ms here, the drop's own reading).
    let off: Vec<_> = (live.beats().iter())
        .map(|b| (b.time, at(b.time - phase) * 1e3))
        .filter(|(_, ms)| ms.abs() > 0.2 * beat * 1e3)
        .collect();
    assert!(off.is_empty(), "{off:?}");
}

/// Norm 88's guard (#2696): the timing hears a watch only over one whole
/// 10 s window, so a reading whose span holds a break and beats kept by
/// the timing alone gives no figures. One whose beats were all kept by
/// their signal figure reads across a break as before.
#[test]
fn a_reading_across_a_break_reads_no_beats_kept_by_the_timing() {
    let read = |snr_db: f64| {
        let a = watch_at(30.0, snr_db);
        let mut live = listen_with(&a.samples, a.sample_rate, None, &mut |_, _| {});
        let before = live.reading_at(30.0, 30.0).rate_s_per_day;
        live.set_breaks(vec![20.0]);
        (
            before,
            live.reading_at(30.0, 30.0),
            live.reading_at(30.0, 9.0),
        )
    };
    // 15 dB, heard by the timing: no figures across the break; after it,
    // within the last run, figures as before.
    let (before, across, after) = read(15.0);
    assert!(before.is_some());
    assert_eq!(across.rate_s_per_day, None, "{across:?}");
    assert!(!across.watch_heard);
    assert!(after.rate_s_per_day.is_some(), "{after:?}");
    // 30 dB, heard by its signal figure: read across the break.
    let (before, across, _) = read(30.0);
    assert!(before.is_some());
    assert!(across.rate_s_per_day.is_some(), "{across:?}");
}

/// `count` peaks at 28,800 bph, numbered on, each off its beat by a
/// uniform draw whose scatter is `fraction` of a beat (a fixed draw).
fn peaks_scattered(count: i64, fraction: f64) -> Vec<Beat> {
    let beat = 3600.0 / 28_800.0;
    let mut seed: u64 = 2584;
    (0..count)
        .map(|i| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let u = (seed >> 11) as f64 / (1u64 << 53) as f64;
            let off = (2.0 * u - 1.0) * 3f64.sqrt() * fraction * beat;
            Beat {
                index: i,
                time: 0.05 + i as f64 * beat + off,
                quality: 1.0,
            }
        })
        .collect()
}

/// The timing hears a watch only where its scatter is under
/// [`beats::NOISE_DOUBT_FRACTION`] (Norm 72 on #2584): the doubt band,
/// where the reading would ask the beats' sound, never locks by the
/// timing, and a scatter past it hears no watch (Trevor 158 on #2696).
#[test]
fn the_timing_hears_only_a_scatter_under_the_doubt_band() {
    let to = 0.05 + 80.0 * 3600.0 / 28_800.0;
    let none = Cuts::none();
    let hears = |f: f64| timing_hears_peaks(&peaks_scattered(80, f), 28_800, to, &none);
    assert!(hears(0.002));
    assert!(!hears(0.01));
    assert!(!hears(0.05));
}

/// On Auto a quiet pass reads its peaks at the rate guessed over the
/// held 10 s (Norm 72 on #2584): at 10 dB the 4 s window's own guess
/// wanders, and with it the timing never hears the watch. Live locks on
/// at 28,800 by 12 s.
#[test]
fn a_watch_at_10_db_locks_on_auto_by_the_held_guess() {
    let a = watch_at(12.0, 10.0);
    let live = listen_with(&a.samples, a.sample_rate, None, &mut |_, _| {});
    assert_eq!(live.bph(), Some(28_800));
}

/// The timing judges no peak from before a break (Trevor 158 on #2696):
/// a 15 dB watch broken at 5 s locks by the timing only once it has a
/// whole 10 s after the break, and keeps no beat from before it.
#[test]
fn the_timing_judges_nothing_across_a_break() {
    let a = watch_at(25.0, 15.0);
    let fs = a.sample_rate as usize;
    let mut live = LiveAnalyzer::new(a.sample_rate, cfg_at(None));
    let mut held = Vec::new();
    for (i, b) in a.samples.chunks(fs / 10).enumerate() {
        live.push(b);
        if i + 1 == 50 {
            live.set_breaks(vec![5.0]);
        }
        if (i + 1) % 10 == 0 {
            held.push(((i + 1) / 10, live.bph()));
        }
    }
    for (t, bph) in &held {
        if *t <= 14 {
            assert_eq!(*bph, None, "{t} s: {held:?}");
        }
    }
    assert!(held.contains(&(17, Some(28_800))), "{held:?}");
    assert!(live.beats().iter().all(|b| b.time >= 5.0));
}

/// A lock by the timing at a rate set is not a rate found (Trevor 158 on
/// #2696): on Auto it is.
#[test]
fn a_lock_by_the_timing_finds_a_rate_only_on_auto() {
    let a = watch_at(12.0, 15.0);
    for (bph, found) in [(None, true), (Some(28_800), false)] {
        let live = listen_with(&a.samples, a.sample_rate, bph, &mut |_, _| {});
        assert!(live.template.is_some(), "{bph:?}");
        assert_eq!(live.found_bph, found, "{bph:?}");
    }
}

/// After a lock by the timing, the template is built again from the
/// sound where the judged beats start, not from the window it locked in
/// (Trevor 158 on #2696).
#[test]
fn a_lock_by_the_timing_rebuilds_from_the_judged_sound() {
    let a = watch_at(12.0, 15.0);
    let live = listen_with(&a.samples, a.sample_rate, None, &mut |_, _| {});
    let first = live.beats().first().map(|b| b.time).unwrap();
    let from = live.rebuild_gathered_from().expect("gathering");
    let from_s = from as f64 / a.sample_rate as f64;
    assert!(from_s <= first && first - from_s < 0.5, "{from_s} {first}");
}

/// A new position forgets the held guess, so a watch heard there in the
/// same 5 s step is not read at the rate guessed before (Trevor 158 on
/// #2696).
#[test]
fn a_restart_forgets_the_held_guess() {
    let a = watch_at(12.0, 15.0);
    let mut live = listen_with(&a.samples, a.sample_rate, None, &mut |_, _| {});
    assert!(live.held_guess.0.is_some());
    live.restart();
    assert!(live.held_guess.0.is_none());
}
