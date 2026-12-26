//! A watch whose beats stand under [`MIN_SNR`] but whose timing is clear
//! is heard live by the timing, as the reading hears it (Norm 72 on
//! #2584): live, stopped and opened give one answer.

use super::by_timing::{timing_heard_rate, timing_hears_peaks};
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

/// Near the floor, the margin of a reading over 10 s and more about the
/// watch's own rate, s/d (Norm 88 on #2696): over noise seeds 1 to 32 at
/// 8.5 to 12 dB, the reading opened is this far off or further at about
/// 1 in 100 of its 10 s readings, and live and stopped never are on
/// [`SHORT_FIT_BEATS`] or more; a count gone wrong parts by far more.
const FLOOR_RATE_MARGIN: f64 = 2.0;

/// The fewest beats a reading over 10 s and more is held to
/// [`FLOOR_RATE_MARGIN`] on: 4 s of beats at 28,800. Fewer are as short a
/// fit as a 4 s reading, and held to [`FLOOR_SHORT_MARGIN`] (Norm 88 on
/// #2696): a watch lost early in a 10 s window leaves a reading on a
/// second or two of good beats (#2731).
const SHORT_FIT_BEATS: usize = 32;

/// The synth watch's own rate, s/d ([`SynthConfig`]'s default).
const SYNTH_RATE: f64 = 5.0;

/// Near the floor, the margin of a 2 s or 4 s reading, or of a longer
/// one on fewer than [`SHORT_FIT_BEATS`], about the watch's own rate, s/d
/// (Norm 88 on #2696): just above the reading opened's own 99.9th
/// percentile on the same noise (185 s/d over 2 s, 169 over 4 s, seeds 1
/// to 32 at 8 to 12 dB), and over ten times under a count gone wrong
/// (about 2,700 s/d over 4 s, 5,400 over 2 s).
const FLOOR_SHORT_MARGIN: f64 = 200.0;

/// The one second where a quiet watch's readings part: see [`partings`].
const SETTLING_S: f64 = 10.0;

/// A reading as [`heard_of`] gives it, with the beats it used.
trait PipeHeard {
    fn pipe_heard(self) -> ((bool, Option<u32>, Option<f64>), usize);
}

impl PipeHeard for LiveReading {
    fn pipe_heard(self) -> ((bool, Option<u32>, Option<f64>), usize) {
        (heard_of(&self), self.beats_used)
    }
}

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

/// Auto and set to 28,800, each with the noise drawn from the seeds `of`:
/// over [`SEED_GROUPS`], seeds 1 to 8 and 9, 10 and 12, which turned up
/// partings once (Norm 88 on #2696; a run over seeds 1 to 32 is in the
/// PR).
fn seeds(of: &'static [u64]) -> impl Iterator<Item = (Option<u32>, u64)> {
    [None, Some(28_800)]
        .into_iter()
        .flat_map(move |bph| of.iter().map(move |&seed| (bph, seed)))
}

/// The noise seeds the sweeps run on, in groups that run side by side
/// (one test each). Pull requests run the first; pushes to main run them
/// all (the others' names end `_on_main`, `.config/nextest.toml`).
const SEED_GROUPS: [&[u64]; 5] = [&[1], &[2, 3, 4], &[5, 6, 7], &[8, 9, 10], &[12]];

/// What [`partings`] asks of live as it comes and stopped against the
/// reading opened.
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    /// The same answer, and from `heard_from` s on all three hear the
    /// watch at 28,800 bph.
    Alike { heard_from: f64 },
    /// No figures, or figures of the watch itself: 28,800 and its own
    /// rate within the floor's margins, whatever the reading opened
    /// gives (Norm 88 on #2696).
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
            let r = l.reading_at(t, avg);
            as_comes.push((t, avg, heard_of(&r), r.beats_used));
        }
    });
    let opened = opened_at(&a.samples, a.sample_rate, bph);
    let mut out = Vec::new();
    for (t, avg, live, live_beats) in as_comes {
        let (s, s_beats) = (stopped.reading_at(t, avg)).pipe_heard();
        let (o, o_beats) = (opened.reading_at(t, avg)).pipe_heard();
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
        // The floor's margin for a reading on `beats`.
        let truth = |beats: usize| {
            if avg < 10.0 || beats < SHORT_FIT_BEATS {
                FLOOR_SHORT_MARGIN
            } else {
                FLOOR_RATE_MARGIN
            }
        };
        // Heard off the watch's own rate, by more than the floor's margins.
        let off = |(r, beats): (&(bool, Option<u32>, Option<f64>), usize)| {
            r.0 && (r.1 != Some(28_800)
                || r.2.is_none_or(|v| (v - SYNTH_RATE).abs() > truth(beats)))
        };
        let parted = match ask {
            Ask::Alike { .. } => !same(&live, &s) || !same(&live, &o),
            // Figures only of the watch itself: near the floor two
            // timings of the same beats part by about a s/d, and the
            // reading opened's beat finder loses the watch now and then
            // (#2711, #2720), so it is no yardstick there (Norm 88 on
            // #2696).
            Ask::Floor => {
                let near_opened = |(r, beats): (&(bool, Option<u32>, Option<f64>), usize)| {
                    o.0 && !off((&o, o_beats))
                        && r.1 == o.1
                        && matches!((r.2, o.2), (Some(p), Some(q)) if (p - q).abs() <= truth(beats))
                };
                let parts = |r| off(r) && !near_opened(r);
                // Stopped may give figures where live at that second gave
                // none: live settles a quarter to 0.6 s behind what it has
                // heard, on main too. Its figures meet the same floor
                // (Norm 88 on #2696, #2729).
                parts((&live, live_beats)) || parts((&s, s_beats))
            }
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
/// seed 1 here and seeds 2 to 10 and 12 in the tests named for them, which
/// run on main only (12 dB on seed 1 only). At 30, 20 and 18 dB, which lock
/// by their signal figure as before, the same holds, on seed 1 only (#3207:
/// `equivalence.rs` and `silence_tests` hold loud watches). On main, live
/// heard none of 16 dB and under (Norm 72's table). Main only (Norm 228 on #3215).
#[test]
fn a_quiet_watch_is_heard_live_stopped_and_opened_alike_on_main() {
    heard_alike(SEED_GROUPS[0]);
}

/// [`a_quiet_watch_is_heard_live_stopped_and_opened_alike_on_main`] on seeds 2 to 4.
#[test]
fn a_quiet_watch_is_heard_alike_seeds_2_to_4_on_main() {
    heard_alike(SEED_GROUPS[1]);
}

/// [`a_quiet_watch_is_heard_live_stopped_and_opened_alike_on_main`] on seeds 5 to 7.
#[test]
fn a_quiet_watch_is_heard_alike_seeds_5_to_7_on_main() {
    heard_alike(SEED_GROUPS[2]);
}

/// [`a_quiet_watch_is_heard_live_stopped_and_opened_alike_on_main`] on seeds 8 to 10.
#[test]
fn a_quiet_watch_is_heard_alike_seeds_8_to_10_on_main() {
    heard_alike(SEED_GROUPS[3]);
}

/// [`a_quiet_watch_is_heard_live_stopped_and_opened_alike_on_main`] on seed 12.
#[test]
fn a_quiet_watch_is_heard_alike_seeds_12_on_main() {
    heard_alike(SEED_GROUPS[4]);
}

/// Acceptance 1 on the noise seeds `of`.
fn heard_alike(of: &'static [u64]) {
    let mut p = Vec::new();
    for (bph, seed) in seeds(of) {
        for snr_db in [30.0, 20.0, 18.0, 16.0, 15.0, 13.0, 12.0] {
            // 12 dB on the other seeds is held to the floor (Norm 88 on
            // #2696, #2711): live as it comes reads there on a tenth of
            // its beats now and then. 30, 20 and 18 dB are seed 1's alone
            // (Norm 218 on #3207).
            if seed > 1 && !(13.0..=16.0).contains(&snr_db) {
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

/// Norm 88's floor (#2696): from 8 to 12 dB in half steps, where
/// live's beat finding on a 4 s window goes wrong now and then, on Auto
/// and set to 28,800, over 60 s, at every Average Over each second from
/// 1 s, on noise seed 1 here and seeds 2 to 10 and 12 in the tests named
/// for them (main only), live as it comes and stopped give no
/// figures or figures only of the watch itself (28,800, and its rate
/// within the floor's margins): never a rate the watch does not run at.
/// The reading opened is no yardstick here: two timings of the same
/// beats part by about a s/d, and its own beat finder loses the watch now
/// and then (#2711, #2720). Main only (Norm 228 on #3215).
#[test]
fn a_watch_near_the_floor_is_read_as_opened_or_not_at_all_on_main() {
    near_the_floor(SEED_GROUPS[0]);
}

/// [`a_watch_near_the_floor_is_read_as_opened_or_not_at_all_on_main`] on seeds 2 to 4.
#[test]
fn a_watch_near_the_floor_seeds_2_to_4_on_main() {
    near_the_floor(SEED_GROUPS[1]);
}

/// [`a_watch_near_the_floor_is_read_as_opened_or_not_at_all_on_main`] on seeds 5 to 7.
#[test]
fn a_watch_near_the_floor_seeds_5_to_7_on_main() {
    near_the_floor(SEED_GROUPS[2]);
}

/// [`a_watch_near_the_floor_is_read_as_opened_or_not_at_all_on_main`] on seeds 8 to 10.
#[test]
fn a_watch_near_the_floor_seeds_8_to_10_on_main() {
    near_the_floor(SEED_GROUPS[3]);
}

/// [`a_watch_near_the_floor_is_read_as_opened_or_not_at_all_on_main`] on seed 12.
#[test]
fn a_watch_near_the_floor_seeds_12_on_main() {
    near_the_floor(SEED_GROUPS[4]);
}

/// Norm 88's floor on the noise seeds `of`.
fn near_the_floor(of: &'static [u64]) {
    let mut p = Vec::new();
    for (bph, seed) in seeds(of) {
        for snr_db in [12.0, 11.5, 11.0, 10.5, 10.0, 9.5, 9.0, 8.5, 8.0] {
            p.extend(partings(snr_db, bph, (60.0, seed), Ask::Floor));
        }
    }
    assert!(p.is_empty(), "{}", p.join("\n"));
}

/// Norm 72's acceptance 2, on Auto: at 8, 7 and 6 dB live locks on
/// nowhere and gives no rate, as before. At a set rate the reading opened
/// hears 8 dB on some noise, so a set rate there is held to the floor
/// instead (Norm 88 on #2696), and so is Auto at 8 dB opened, which guesses
/// the watch's rate there (Norm 262 on #3538).
#[test]
fn a_watch_the_reading_does_not_hear_is_not_heard_live() {
    for snr_db in [8.0, 7.0, 6.0] {
        let a = watch_at(30.0, snr_db);
        let live = listen_with(&a.samples, a.sample_rate, None, &mut |l, t| {
            assert_eq!(l.bph(), None, "{snr_db} dB at {t} s");
        });
        let opened = opened_at(&a.samples, a.sample_rate, None);
        for t in [12.0, 20.0, 30.0] {
            for (how, l) in [("stopped", &live), ("opened", &opened)] {
                let r = l.reading_at(t, 10.0);
                if (snr_db, how) == (8.0, "opened") && r.watch_heard {
                    assert_eq!(r.bph, Some(28_800), "{snr_db} dB {how} at {t} s");
                    let margin = if r.beats_used < SHORT_FIT_BEATS {
                        FLOOR_SHORT_MARGIN
                    } else {
                        FLOOR_RATE_MARGIN
                    };
                    let off = r.rate_s_per_day.map(|v| (v - SYNTH_RATE).abs());
                    assert!(off.is_some_and(|o| o <= margin), "at {t} s: {r:?}");
                    continue;
                }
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

/// The analyzer that took over from the read of the sound again builds a
/// new watch's template again too (Trevor 158 on #2696): after a restart
/// the next watch heard gathers its first chunk, as the first did. 30 dB:
/// the read again takes over within 80 s; then a restart and 12 s more.
#[test]
fn a_reread_taken_over_rebuilds_the_next_watch() {
    let a = watch_drawn(80.0, 30.0, 1);
    let fs = a.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &a.samples, fs);
    assert!(
        live.template_switch_s().is_some(),
        "the read again took over"
    );
    live.restart();
    fed(&mut live, &a.samples[..12 * fs as usize], fs);
    assert!(
        live.rebuild_gathered_from().is_some(),
        "the next watch gathers"
    );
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

/// At 16 dB the signal figure crosses [`MIN_SNR`] pass to pass, so a
/// quick lock's passes are refused for a while before the timing can
/// judge 10 s (Norm 88 on #2696, seeds 5 and 8). The timing then hears
/// the refused passes' peaks with the watch's: their beats are found
/// again and taken, with no hole and no break, and a timing lock that
/// fails leaves the quick lock's beats as they were. So live as it
/// comes, stopped and opened hear the watch alike from 12 s.
#[test]
fn a_watch_heard_by_the_timing_after_refused_passes_runs_on() {
    let mut p = Vec::new();
    for bph in [None, Some(28_800)] {
        for seed in [5, 8] {
            p.extend(partings(
                16.0,
                bph,
                (60.0, seed),
                Ask::Alike { heard_from: 12.0 },
            ));
        }
    }
    assert!(p.is_empty(), "{}", p.join("\n"));
}

/// Live fed `samples` in 0.1 s blocks.
fn fed(live: &mut LiveAnalyzer, samples: &[f32], fs: u32) {
    for b in samples.chunks(fs as usize / 10) {
        live.push(b);
    }
}

/// A pass heard by the timing alone counts on from the first beat its
/// rate fit keeps, not from the first peak found (Trevor 158 on #2696): a
/// first peak 40 ms early (a third of a beat at 28,800) is dropped, and
/// the beats kept after it run on the count, so no jump is made there.
#[test]
fn a_timing_pass_counts_on_from_its_first_kept_beat() {
    let a = watch_drawn(24.0, 15.0, 1);
    let fs = a.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &a.samples[..20 * fs as usize], fs);
    assert!(!live.by_timing.is_empty(), "15 dB is heard by the timing");
    live.quiet_passes = 0;
    let last = *live.beats.last().unwrap();
    let beat = 3600.0 / 28_800.0;
    let off = 18.0;
    let x = &a.samples[18 * fs as usize..22 * fs as usize];
    let env = envelope(x, fs as f64, &live.cfg.analysis.envelope);
    let local: Vec<Beat> = (1..=4)
        .map(|k| Beat {
            time: last.time + k as f64 * beat - if k == 1 { 0.040 } else { 0.0 } - off,
            ..last
        })
        .collect();
    let (breaks, n) = (live.breaks.clone(), live.beats.len());
    let from = live.settled_to;
    assert!(live.take_heard(
        x,
        &env,
        &local,
        (off, None),
        (from, from + 0.6),
        (28_800, true)
    ));
    assert!(live.beats.len() > n, "beats kept after the early peak");
    assert!(
        (live.beats[n].time - (last.time + 2.0 * beat)).abs() < 1e-9
            && live.beats[n].index == last.index + 2,
        "the early peak is dropped and the next counted on"
    );
    assert_eq!(live.breaks, breaks, "no jump where the kept beats run on");
}

/// A restart forgets the stretches kept by the timing (Trevor 158 on
/// #2696): after a watch heard by the timing (15 dB), a restart and a new
/// position in the next watch's (30 dB) take, a reading reaching back
/// over the first watch's time across that break is not one the guard
/// blanks ([`LiveAnalyzer::timing_kept_across_break`]).
#[test]
fn a_restart_forgets_the_beats_kept_by_the_timing() {
    let quiet = watch_drawn(20.0, 15.0, 1);
    let loud = watch_drawn(14.0, 30.0, 1);
    let fs = quiet.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &quiet.samples, fs);
    assert!(!live.by_timing.is_empty(), "15 dB is heard by the timing");
    live.restart();
    let most = 12 * fs as usize;
    fed(&mut live, &loud.samples[..most], fs);
    live.new_stretch();
    fed(&mut live, &loud.samples[most..], fs);
    assert!(
        live.breaks.iter().any(|&b| b > 30.0),
        "the new position is a break"
    );
    assert!(!live.timing_kept_across_break(10.0, 34.0));
}

/// Passes refused after the timing judged them stay a hole (Trevor 158
/// on #2696): [`LiveAnalyzer::refused_to_fill`] fills only passes refused
/// before the timing could judge a whole [`measure::SHORT_SPAN_S`].
#[test]
fn passes_refused_after_the_timing_judged_them_stay_a_hole() {
    let a = watch_drawn(14.0, 30.0, 1);
    let fs = a.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &a.samples, fs);
    assert!(
        live.by_timing.is_empty(),
        "30 dB locks by its signal figure"
    );
    let beat = 3600.0 / 28_800.0;
    let to = live.settled_to + 0.5;
    live.quiet_passes = 2;
    assert!(
        live.settled_to > measure::SHORT_SPAN_S,
        "settled past the 10 s the timing judges"
    );
    assert_eq!(live.refused_to_fill(to - 0.5, to, beat), None);
    live.settled_to = measure::SHORT_SPAN_S - 1.0;
    assert!(live.refused_to_fill(to - 0.5, to, beat).is_some());
}

/// Passes refused after a beat the timing kept are not filled (Trevor 158
/// on #2696): the timing judged their peaks with the watch's and kept
/// what it heard, so a window may not fill back over them; after beats a
/// signal figure settled, it may. 15 dB, locked by the timing, with the
/// fill's other conditions met.
#[test]
fn passes_refused_after_a_timing_stretch_are_not_filled() {
    let a = watch_drawn(20.0, 15.0, 1);
    let fs = a.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &a.samples, fs);
    let last = live.beats.last().unwrap().time;
    assert!(
        live.by_timing.last().is_some_and(|s| s.1 >= last),
        "15 dB's last beat is kept by the timing: {:?}",
        live.by_timing
    );
    let beat = 3600.0 / 28_800.0;
    let to = live.settled_to + 0.5;
    live.quiet_passes = 2;
    live.settled_to = measure::SHORT_SPAN_S - 1.0;
    assert_eq!(live.refused_to_fill(to - 0.5, to, beat), None);
    live.by_timing.clear();
    assert!(live.refused_to_fill(to - 0.5, to, beat).is_some());
}

/// A reading that ends while beats in it were still to be taken late
/// gives no figures (Trevor 158 on #2696): live as it came had none of
/// them then. A 30 dB watch's reading has figures until a late take is
/// marked across its end.
#[test]
fn a_reading_before_a_late_take_gives_no_figures() {
    let a = watch_drawn(20.0, 30.0, 1);
    let fs = a.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &a.samples, fs);
    assert!(live.taken_late.is_empty(), "30 dB takes nothing late");
    let end = 15.0;
    assert!(heard_of(&live.reading_at(end, 10.0)).0);
    live.taken_late.push((end - 2.0, end + 2.0));
    assert!(!heard_of(&live.reading_at(end, 10.0)).0);
    assert!(
        heard_of(&live.reading_at(end + 3.0, 10.0)).0,
        "past the take"
    );
}

/// A pass heard by the timing drops the candidates within half a beat
/// before its first kept beat, which are that beat found again (Trevor
/// 158 on #2696), and keeps those from before the 10 s it judged.
#[test]
fn a_timing_pass_drops_the_candidates_on_its_first_beat() {
    let a = watch_drawn(24.0, 15.0, 1);
    let fs = a.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &a.samples[..20 * fs as usize], fs);
    live.quiet_passes = 0;
    let last = *live.beats.last().unwrap();
    let beat = 3600.0 / 28_800.0;
    let off = 18.0;
    let x = &a.samples[18 * fs as usize..22 * fs as usize];
    let env = envelope(x, fs as f64, &live.cfg.analysis.envelope);
    let local: Vec<Beat> = (1..=4)
        .map(|k| Beat {
            time: last.time + k as f64 * beat - off,
            ..last
        })
        .collect();
    live.candidates.clear();
    let early = last.time - measure::SHORT_SPAN_S;
    live.candidates.push_back(Beat {
        time: early,
        ..last
    });
    for k in 1..=3 {
        let at = last.time + (k as f64 - 0.3) * beat;
        live.candidates.push_back(Beat { time: at, ..last });
    }
    let (n, from) = (live.beats.len(), live.settled_to);
    assert!(live.take_heard(
        x,
        &env,
        &local,
        (off, None),
        (from, from + 0.6),
        (28_800, true)
    ));
    let first = live.beats[n].time;
    let kept: Vec<f64> = live.candidates.iter().map(|c| c.time).collect();
    assert!(kept.contains(&early), "{kept:?}");
    assert!(
        kept.iter().all(|&c| c < first - 0.5 * beat),
        "first kept beat at {first}: {kept:?}"
    );
}

/// A timing lock whose timing does not hear its beats leaves no lock
/// (Trevor 158 on #2696): a loud watch's sound cut each second and joined
/// 40 ms on, so its beats are found but run off the count at every join.
#[test]
fn a_failed_timing_lock_leaves_no_lock() {
    let a = watch_drawn(16.0, 30.0, 1);
    let fs = a.sample_rate as usize;
    let shift = fs / 25;
    let x: Vec<f32> = (0..12)
        .flat_map(|k| a.samples[k * (fs + shift)..][..fs].iter().copied())
        .collect();
    let mut live = LiveAnalyzer::new(a.sample_rate, cfg_at(None));
    live.lock_by_timing(&x, 28_800, 12.0);
    assert_eq!(live.bph(), None, "the timing hears no watch there");
    assert_eq!(live.locks.len(), 0);
}

/// A timing lock after sound in which no watch was heard starts with a
/// jump (Norm 88 on #2696): no reading reaches back across where its
/// beats start. 8 s of noise as loud as the watch's sound, then the
/// 15 dB watch, on Auto: no beat before, so the lock's own jump is the
/// only break where its beats start.
#[test]
fn a_timing_lock_after_no_watch_starts_with_a_jump() {
    let a = watch_drawn(22.0, 15.0, 1);
    let mut rng = crate::synth::Rng::new(2);
    let level = (a.samples.iter().map(|v| v * v).sum::<f32>() / a.samples.len() as f32).sqrt();
    let mut x: Vec<f32> = (0..8 * a.sample_rate as usize)
        .map(|_| (level as f64 * rng.normal()) as f32)
        .collect();
    x.extend_from_slice(&a.samples);
    let live = listen_with(&x, a.sample_rate, None, &mut |_, _| {});
    let from = live.taken_late.first().map(|t| t.0);
    assert!(from.is_some_and(|f| f > 8.0), "{:?}", live.taken_late);
    assert!(
        live.breaks
            .iter()
            .any(|&b| from.is_some_and(|f| (b - f).abs() < 1e-9)),
        "{from:?}: {:?}",
        live.breaks
    );
}

/// A timing lock where settled beats run on into it makes no jump
/// (Trevor 158 on #2696): at 10 dB, Auto, noise seed 9, the timing takes
/// 26.75 s on late, its last beat before at 26.67 s, a beat earlier.
#[test]
fn a_timing_lock_run_on_into_makes_no_jump() {
    let a = watch_drawn(40.0, 10.0, 9);
    let live = listen_with(&a.samples, a.sample_rate, None, &mut |_, _| {});
    let at = 26.75;
    assert!(
        live.taken_late.iter().any(|t| (t.0 - at).abs() < 0.01),
        "{:?}",
        live.taken_late
    );
    assert!(
        !live.breaks.iter().any(|b| (b - at).abs() < 0.1),
        "{:?}",
        live.breaks
    );
}

/// Refused passes filled from the sound held are taken late (Trevor 158
/// on #2696): a reading ending inside the filled stretch, before the fill
/// was taken, gives no figures, as live as it came gave none, and one
/// ending after it reads. The beats found again are the watch's own, each
/// on the count from the last one taken.
#[test]
fn refused_passes_found_again_are_taken_late() {
    let a = watch_drawn(62.0, 15.0, 1);
    let fs = a.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &a.samples[..60 * fs as usize], fs);
    assert!(live.buf0 > 0, "old sound went");
    assert!(live.template.is_some(), "15 dB is locked by the timing");
    let late = live.taken_late.len();
    let from = live.settled_to;
    let to = from + 0.5;
    let buf = live.buf.clone();
    let (n, last) = (live.beats.len(), *live.beats.last().unwrap());
    assert!(live.take_found_again(&buf, 28_800, (from, to)));
    let off: Vec<f64> = (live.beats[n..].iter().zip(1..))
        .map(|(b, k)| b.time - last.time - k as f64 * 0.125)
        .collect();
    assert!(
        off.len() >= 4 && off.iter().all(|o| o.abs() < 0.003),
        "{off:?}"
    );
    assert_eq!(live.taken_late.len(), late + 1);
    let r = |end: f64| heard_of(&live.reading_at(end, 10.0));
    assert!(!r(from + 0.25).0, "{:?}", r(from + 0.25));
    assert!(r(to + 0.1).0, "{:?}", r(to + 0.1));
}

/// A restart forgets the late takes (Trevor 158 on #2696), as it forgets
/// the stretches kept by the timing. A reading of the new run ends after
/// the restart, past every earlier take, so no old mark can blank it;
/// this keeps the marks from growing across runs.
#[test]
fn a_restart_forgets_the_late_takes() {
    let quiet = watch_drawn(20.0, 15.0, 1);
    let fs = quiet.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &quiet.samples, fs);
    assert!(
        !live.taken_late.is_empty(),
        "15 dB is taken late by the timing"
    );
    live.restart();
    assert!(live.taken_late.is_empty());
}

/// A dropout takes no beat in the silence (#2696): 30 and 20 dB on Auto,
/// the sound cut to digital silence from 3 s for 3.5 or 4 s. The quick
/// window reaching back over the silence takes no beats there. The
/// readings after a dropout are #2780's: they part from the watch's own
/// rate on main too, and by more.
#[test]
fn a_dropout_takes_no_beat_in_the_silence() {
    for gap in [3.5, 4.0] {
        for snr_db in [30.0, 20.0] {
            let a = watch_drawn(16.0, snr_db, 1);
            let fs = a.sample_rate as f64;
            let mut x = a.samples.clone();
            let (s0, s1) = ((3.0 * fs) as usize, ((3.0 + gap) * fs) as usize);
            x[s0..s1].fill(0.0);
            let live = listen_with(&x, a.sample_rate, None, &mut |_, _| {});
            assert!(
                !live
                    .beats
                    .iter()
                    .any(|b| b.time > 3.0 + 0.1 && b.time < 3.0 + gap),
                "{gap} s at {snr_db} dB: a beat in the silence"
            );
        }
    }
}

/// A quick window fills the refused passes before it only where its first
/// beat there is on the count (Trevor 158 on #2696): hand-made beats, the
/// first a beat and a third after the last settled one, within
/// [`FILLED_GAP_BEATS`] but off the count, take the pass's own span; on
/// the count, the fill.
#[test]
fn a_quick_window_fills_only_on_the_count() {
    let a = watch_drawn(12.0, 30.0, 1);
    let fs = a.sample_rate;
    let mut live = LiveAnalyzer::new(fs, cfg_at(None));
    fed(&mut live, &a.samples, fs);
    let last = *live.beats.last().unwrap();
    let beat = 3600.0 / 28_800.0;
    let fill = last.time + 0.5 * beat;
    let (off, from) = (last.time - 1.0, last.time + 4.0 * beat);
    let span = (off, from, from + 0.5);
    let from_first = |first: f64| -> Vec<Beat> {
        (0..6)
            .map(|k| Beat {
                time: first + k as f64 * beat - off,
                ..last
            })
            .collect()
    };
    let on = from_first(last.time + beat);
    assert_eq!(live.window_fill(Some(fill), &on, span, beat), fill);
    let off_count = from_first(last.time + (1.0 + 1.0 / 3.0) * beat);
    assert_eq!(live.window_fill(Some(fill), &off_count, span, beat), from);
}

/// A quiet watch heard by its timing listens on past its first chunk
/// read again (Walter 130 on #2696): 14 dB, Auto and set to 28,800, 120 s.
/// The read of the sound again never starts one of its own inside it (on
/// `e1b8f45` they nested from 60 s and listening stopped there), and
/// every 10 s reading from 20 s hears 28,800 within the floor's margin.
#[test]
fn a_quiet_watch_listens_past_its_first_chunk() {
    let a = watch_drawn(120.0, 14.0, 1);
    for bph in [None, Some(28_800)] {
        let live = listen_with(&a.samples, a.sample_rate, bph, &mut |l, t| {
            assert!(l.rereads_nested() <= 1, "{bph:?} at {t} s");
            if t >= 20.0 && t % 10.0 == 0.0 {
                let r = heard_of(&l.reading_at(t, 10.0));
                assert!(
                    r.1 == Some(28_800)
                        && r.2
                            .is_some_and(|v| (v - SYNTH_RATE).abs() <= FLOOR_RATE_MARGIN),
                    "{bph:?} at {t} s: {r:?}"
                );
            }
        });
        assert!(live.duration_s() >= 120.0 - 1e-9, "{bph:?}");
    }
}

/// #2720: opened at 10.5 dB on noise seeds 2 and 3, the beat finder
/// loses the watch at a jump about 16 s in and follows the noise after
/// it. The verdict looks back past the jump to the regular windows
/// before it, and on main the readings at 20 s heard the watch at +865
/// and +240 s/d from that noise. A run since a jump too short for a
/// scatter window of its own is heard only where it is regular itself:
/// no figures there, or figures within the floor's margins.
#[test]
fn a_run_of_noise_after_a_jump_in_an_opened_take_is_not_read() {
    for seed in [2, 3] {
        let a = watch_drawn(60.0, 10.5, seed);
        for bph in [None, Some(28_800)] {
            let opened = opened_at(&a.samples, a.sample_rate, bph);
            for avg in [10.0, 60.0] {
                let r = opened.reading_at(20.0, avg);
                let (heard, rate_bph, rate) = heard_of(&r);
                let margin = if r.beats_used < SHORT_FIT_BEATS {
                    FLOOR_SHORT_MARGIN
                } else {
                    FLOOR_RATE_MARGIN
                };
                assert!(
                    !heard
                        || rate_bph == Some(28_800)
                            && rate.is_some_and(|v| (v - SYNTH_RATE).abs() <= margin),
                    "seed {seed} {bph:?} 20 s/{avg} s: {:?} on {} beats",
                    heard_of(&r),
                    r.beats_used
                );
            }
        }
    }
}

/// A long reading fitted on a second or two of beats gives no figures
/// (Norm 119 on #2731): the issue's case, 9.5 dB on noise seed 10, read at
/// 38 s over 10 s, which live and stopped read +11.2 s/d from 9 beats over
/// 1.1 s; and a 13 dB watch read 1 s after an 8 s silence ending at 23 s,
/// which they read +10.1 from 8 beats over 0.9 s. Opened, whose beat
/// finder can hear more of the window, gives none or the watch's own rate
/// within [`FLOOR_RATE_MARGIN`]. The dropout's reading waits on its fit: opened
/// it is Finding the Beat, as the beats back after the silence run to
/// its end; live and stopped it rests on the second before the silence.
#[test]
fn a_long_reading_on_a_second_of_beats_gives_no_figures() {
    let floor = watch_drawn(60.0, 9.5, 10);
    let mut gone = watch_drawn(35.0, 13.0, 1).samples;
    let fs = floor.sample_rate as f64;
    gone[(15.0 * fs) as usize..(23.0 * fs) as usize].fill(0.0);
    for (what, samples, at) in [("floor", &floor.samples, 38.0), ("dropout", &gone, 24.0)] {
        for bph in [None, Some(28_800)] {
            let mut as_comes = None;
            let stopped = listen_with(samples, floor.sample_rate, bph, &mut |l, t| {
                if (t - at).abs() < 1e-9 {
                    as_comes = Some(l.reading_at(t, 10.0));
                }
            });
            let opened = opened_at(samples, floor.sample_rate, bph);
            for (how, r) in [
                ("live", as_comes.expect("read at its second")),
                ("stopped", stopped.reading_at(at, 10.0)),
                ("opened", opened.reading_at(at, 10.0)),
            ] {
                let own = |v: f64| how == "opened" && (v - SYNTH_RATE).abs() <= FLOOR_RATE_MARGIN;
                assert!(
                    r.rate_s_per_day.is_none_or(own),
                    "{what} {bph:?} {how}: {r:?}"
                );
                if what == "dropout" {
                    // Withheld, not lost: the watch is still heard. Opened,
                    // the fit is on the beats back from 23 s, which run to
                    // the reading's end: the beat is being found. Live and
                    // stopped, it is on the second before the silence
                    // (14.0 to 14.9 s), lost early in the window: not
                    // (Trevor 218 on #2831).
                    assert!(r.fit_waiting, "{what} {bph:?} {how}: {r:?}");
                    assert_eq!(
                        r.finding_beat,
                        how == "opened",
                        "{what} {bph:?} {how}: {r:?}"
                    );
                }
            }
        }
    }
}

/// Live on Auto never locks a quiet watch at twice its rate (#2846): its
/// peaks fill one side of 43,200's slots only, so the timing hears it at
/// 21,600, and live locks on at that rate at once. A 12 dB watch (seed 6)
/// and an 11 dB one (seed 4) were held at 43,200 for 30 s with no rate;
/// each is locked at 21,600 by 12 s and 20 s and read at 40 s. An 11 dB
/// one (seed 3), locked at the rate guessed instead, was never locked in
/// 40 s; it is locked at 21,600 by then (its reading at 40 s has too few
/// beats for a rate).
#[test]
fn live_never_locks_a_quiet_watch_at_twice_its_rate() {
    for (snr_db, seed, by, reads) in [
        (12.0, 6, 12.0, true),
        (11.0, 4, 20.0, true),
        (11.0, 3, 40.0, false),
    ] {
        let a = generate(
            &SynthConfig {
                duration_s: 40.0,
                bph: 21_600,
                snr_db,
                seed,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let mut twice = false;
        let mut locked_at = None;
        let live = listen_with(&a.samples, a.sample_rate, None, &mut |l, t| {
            twice |= l.bph() == Some(43_200);
            if l.bph() == Some(21_600) {
                locked_at.get_or_insert(t);
            }
        });
        let r = live.reading(10.0);
        assert!(!twice, "{snr_db} dB, seed {seed}: locked at 43,200");
        assert!(
            locked_at.is_some_and(|t| t <= by),
            "{snr_db} dB, seed {seed}: locked at 21,600 at {locked_at:?} s, by {by} s"
        );
        assert_eq!(r.bph, Some(21_600), "{snr_db} dB, seed {seed}");
        if reads {
            assert!(r.rate_s_per_day.is_some(), "{snr_db} dB, seed {seed}");
        }
    }
}

/// The timing hears a watch at half the rate only where the fuller side's
/// peaks, numbered at half the rate, are heard there (#2846, "there or
/// nowhere"): a 21,600 watch's beats at 43,200 with noise between them
/// are heard at 21,600, but with its beats gone for 2 s, the noise
/// keeping the window whole at 43,200, at no rate.
#[test]
fn half_the_rate_is_heard_only_where_its_window_is_whole() {
    let beat = 3600.0 / 43_200.0;
    let none = Cuts::none();
    let peaks = |gap: bool| -> Vec<Beat> {
        let mut out: Vec<Beat> = (0..120i64)
            .filter(|i| i % 6 == 3 || (i % 2 == 0 && !(gap && (48..72).contains(i))))
            .map(|i| {
                let off = if i % 2 == 0 {
                    (((i * 31) % 13) as f64 - 6.0) * 0.5e-4
                } else {
                    let sign = if (i / 6) % 2 == 0 { 1.0 } else { -1.0 };
                    sign * (0.7e-3 + ((i * 7) % 5) as f64 * 0.1e-3)
                };
                Beat {
                    index: i,
                    time: 0.05 + i as f64 * beat + off,
                    quality: 1.0,
                }
            })
            .collect();
        out.sort_by(|a, b| a.time.total_cmp(&b.time));
        out
    };
    let to = 0.05 + 120.0 * beat;
    assert_eq!(
        timing_heard_rate(&peaks(false), 43_200, to, &none),
        Some(21_600)
    );
    assert_eq!(timing_heard_rate(&peaks(true), 43_200, to, &none), None);
}

/// A 21,600 watch with one side at 0.35 of the other, 30 dB over the
/// noise, keeps its rate from the lock on, wherever listening starts: a
/// read of half a second holds three beats, two of the quiet side in one
/// and one in the next, and graded by the read's median alone the quiet
/// side was good at the same place once a second, so places seemed
/// skipped and the rate went (Norm 268 on #4031).
#[test]
fn a_watch_with_one_quiet_side_keeps_its_rate() {
    let mut watch = SynthConfig {
        duration_s: 90.0,
        bph: 21_600,
        snr_db: 30.0,
        seed: 2,
        ..Default::default()
    };
    watch.odd_gains = Some(watch.sounds.each_ref().map(|s| s.gain * 0.35));
    let sound = generate(&watch, |_| 280.0, |_| 0.0);
    let fs = sound.sample_rate;
    for start_s in [0.0, 3.7, 11.3, 22.9] {
        let from = (start_s * fs as f64) as usize;
        let samples = &sound.samples[from..from + 60 * fs as usize];
        listen_with(samples, fs, None, &mut |live, at| {
            // At 10 s the beats read span 9 s, too few for any watch's rate.
            if at >= 11.0 {
                let rate = live.reading(10.0).rate_s_per_day;
                let rate = rate.unwrap_or_else(|| panic!("no rate {at} s after {start_s}"));
                assert!(
                    (rate - SYNTH_RATE).abs() < RATE_MARGIN,
                    "{rate} s/d at {at} s"
                );
            }
        });
    }
}

/// Tock falls silent after 10 s: Tick stays Tick to the end. The sound is
/// 45 s of a made-up watch from 534 s on, where a pass counted on from a
/// peak of noise in Tock's place and Tick turned to Tock (Walter 299,
/// #4228).
#[test]
fn the_side_still_heard_keeps_its_name_when_the_other_falls_silent() {
    const FROM_S: f64 = 534.0;
    let heard = |gain: f64| {
        let mut watch = SynthConfig {
            duration_s: 700.0,
            bph: 21_600,
            snr_db: 25.0,
            rate_s_per_day: 5.0,
            ..Default::default()
        };
        watch.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&watch, |_| 280.0, |_| 0.0).samples
    };
    // The first beat falls at 0.05 s.
    let beat_at = |t: f64| (t - 0.05) * 6.0 * (1.0 + 5.0 / 86_400.0);
    let at = |t: f64| (t * 48_000.0) as usize;
    let mut samples = heard(1.0);
    let hush = heard(0.0);
    for i in at(FROM_S + 10.0)..samples.len() {
        if beat_at(i as f64 / 48_000.0).round() % 2.0 != 0.0 {
            samples[i] = hush[i];
        }
    }
    let mut cfg = LiveConfig::default();
    cfg.analysis.bph = Some(21_600);
    let mut live = LiveAnalyzer::new(48_000, cfg);
    for chunk in samples[at(FROM_S)..at(FROM_S + 45.0)].chunks(4_800) {
        live.push(chunk);
    }
    // Each Tick's time and number.
    let ticks: Vec<(f64, i64)> = (live.beats().iter())
        .map(|b| (b.time + FROM_S, b.index))
        .filter(|&(t, _)| {
            let k = beat_at(t);
            k.round() % 2.0 == 0.0 && (k - k.round()).abs() < 0.02
        })
        .collect();
    assert!(ticks.len() > 110, "{}", ticks.len());
    let turned = ticks.iter().find(|t| (t.1 - ticks[0].1) % 2 != 0);
    assert!(turned.is_none(), "Tick is Tock at {turned:?}");
}

/// Vernon 399's mutant M8 on #3369: Norm 88's watch near the floor, at
/// 9 dB on noise seed 1, read over 2 s from 55 to 58 s, as it comes and
/// stopped, on Auto and set. The verdict there finds no watch, though a
/// few good beats lie within a second of the end with no fit: a verdict
/// against the watch stands, never a beat being found (Norm 260's ruling,
/// item 1: "with no verdict against the watch").
#[test]
fn a_no_watch_verdict_near_the_floor_is_not_a_beat_being_found() {
    let a = watch_drawn(60.0, 9.0, 1);
    for bph in [None, Some(28_800)] {
        let mut came = Vec::new();
        let stopped = listen_with(&a.samples, a.sample_rate, bph, &mut |l, t| {
            if (55.0..=58.0).contains(&t) {
                came.push((t, l.reading_at(t, 2.0)));
            }
        });
        assert_eq!(came.len(), 4, "{bph:?}");
        for (t, r) in came {
            let s = stopped.reading_at(t, 2.0);
            assert!(!r.finding_beat, "{bph:?} as it came at {t} s: {r:?}");
            assert!(!s.finding_beat, "{bph:?} stopped at {t} s: {s:?}");
        }
    }
}

/// A 21,600 watch put on 8 s after a 28,800 one, both at 14 dB, keeps its
/// rate through its second read (#3994). There it is locked on to at 43,200
/// and then by its timing at 21,600, from sound the first lock had settled:
/// with those beats' numbers it read over 10,000 s/d out, its lock was off
/// every standard rate, and it had no rate from then on.
#[test]
fn a_watch_relocked_at_its_own_rate_keeps_its_rate() {
    let watch = |bph, seed, duration_s, amplitude: f64| {
        let cfg = SynthConfig {
            bph,
            seed,
            duration_s,
            snr_db: 14.0,
            rate_s_per_day: 5.0,
            ..Default::default()
        };
        generate(&cfg, |_| amplitude, |_| 5.0).samples
    };
    let first = watch(28_800, 1, 46.0, 280.0);
    let second = watch(21_600, 41, 180.0, 230.0);
    let mut level: Vec<f32> = first[..48_000 * 4].iter().map(|x| x.abs()).collect();
    level.sort_by(f32::total_cmp);
    let noise = f64::from(level[level.len() / 2]) / 0.6745;
    crate::cores::on_every_core(&[5u64, 10], |&seed| {
        let mut r = crate::synth::Rng::new(seed * 7919 + 13);
        let quiet = (0..48_000 * 8).map(|_| (r.normal() * noise) as f32);
        let mut sound = first.clone();
        sound.extend(quiet);
        sound.extend(&second[..48_000 * 96]);
        let mut l = LiveAnalyzer::new(48_000, LiveConfig::default());
        let mut rated = 0;
        for (k, c) in sound.chunks(48_000).enumerate() {
            l.push(c);
            if k < 80 || k % 2 == 1 {
                continue;
            }
            let case = format!("quiet {seed}, {} s", k + 1);
            assert!(!l.lock_off_standard(l.settled_to), "{case}");
            if let Some(rate) = l.reading(10.0).rate_s_per_day {
                assert!((rate - 10.0).abs() < 0.5, "{case}: {rate}");
                rated += 1;
            }
        }
        assert!(l.template_switch_s().is_some(), "quiet {seed}: read again");
        assert!(rated >= 28, "quiet {seed}: a rate at {rated} of 35");
    });
}
