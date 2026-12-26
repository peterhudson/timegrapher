//! Live on Auto once a watch's rate was heard and its lock lost (#3846).

use super::put_back_tests::{handling, heard, names, noise, watch, FS};
use super::*;

/// `seconds` of a watch at `bph` whose beats come `scatter_s` off their
/// time, one side `late_s` late, with the share `missing` of them not
/// heard, and its rate swinging by the share `swing` over 7 s.
fn uneven(
    (bph, seed, seconds): (u32, u64, usize),
    (scatter_s, late_s): (f64, f64),
    (missing, swing): (f64, f64),
) -> Vec<f32> {
    let (sound, mut n) = (watch(bph, seed), noise(seed + 70));
    let beat = 3600.0 / f64::from(bph);
    // One beat's own sound, from its loudest sample, laid down again.
    let cell = (beat * FS as f64) as usize;
    let peak = (cell..2 * cell)
        .max_by(|&a, &b| sound[a].abs().total_cmp(&sound[b].abs()))
        .unwrap();
    let one = &sound[peak - FS / 40..peak + FS / 200];
    let mut y: Vec<f32> = (0..seconds * FS).map(|_| n() * 0.03).collect();
    let (mut t, mut k) = (0.1, 0);
    while t < seconds as f64 - 0.2 {
        let late = if k % 2 == 1 { late_s } else { 0.0 };
        if f64::from(n().abs()) >= missing {
            let at = ((t + late) * FS as f64) as usize;
            y[at..at + one.len()]
                .iter_mut()
                .zip(one)
                .for_each(|(v, o)| *v += o);
        }
        let g = f64::from((0..12).map(|_| n()).sum::<f32>()) / 2.0;
        let turn = std::f64::consts::TAU * t / 7.0;
        t += (beat * (1.0 + swing * turn.sin()) + g * scatter_s).max(0.02);
        k += 1;
    }
    y
}

/// A loud watch whose beats turn uneven loses its lock again and again, and
/// 4 s of it can name any rate: 19,800 for 21,600 (#3846). None but its own
/// is locked on to.
#[test]
fn an_uneven_watch_is_locked_on_to_at_its_own_rate_only() {
    for seed in 1..=4 {
        let gone = uneven((21_600, seed, 90), (0.012, 0.020), (0.35, 0.05));
        let y = [&watch(21_600, seed)[..25 * FS], &gone[..]].concat();
        assert_eq!(names(&heard(&y, None).1), [21_600], "{seed}");
    }
}

/// The Reverso of #3846 as it ran down (the corpus take
/// `reverso21600_DU_rundown_110s`): heard well, then with its beats uneven,
/// it is locked on to at its own rate only, from four starts 125 ms apart.
#[test]
fn a_real_watch_running_down_is_locked_on_to_at_its_own_rate_only() {
    let Some(root) = std::env::var_os("TIMEGRAPHER_CORPUS").map(std::path::PathBuf::from) else {
        assert!(
            std::env::var_os("TIMEGRAPHER_REQUIRE_CORPUS").is_none(),
            "TIMEGRAPHER_CORPUS is not set"
        );
        eprintln!("SKIP a real watch running down: TIMEGRAPHER_CORPUS not set");
        return;
    };
    let take = root.join("takes/reverso21600_DU_rundown_110s");
    let y = ["take_part01-001.flac", "take_part02-001.flac"]
        .map(|f| crate::audio::load(&take.join(f)).expect(f).samples)
        .concat();
    for start in [0, FS / 8, FS / 4, 3 * FS / 8] {
        assert_eq!(names(&heard(&y[start..], None).1), [21_600], "{start}");
    }
}

/// Live once a second watch, `next`, is put on, and when each rate in turn is
/// locked on to, seconds after it is: 25 s of a 21,600 watch, 12 s of a quiet
/// stand, then it.
fn put_on(next: &[f32], seed: u64) -> (LiveAnalyzer, Vec<(u32, f64)>) {
    let mut n = noise(seed);
    let stand: Vec<f32> = (0..12 * FS).map(|_| n() * 0.02).collect();
    let y = [&watch(21_600, seed)[..25 * FS], &stand, next].concat();
    let (live, rates) = heard(&y, None);
    (
        live,
        rates.into_iter().map(|(r, t)| (r, t - 37.0)).collect(),
    )
}

/// Another watch put on is named as soon as its window is heard where it
/// beats evenly, and within 20 s where its beats scatter by 6 ms. The
/// rate the timing hears it at is then the one locked on to again at once.
#[test]
fn another_watch_put_on_is_named() {
    for seed in 1..=2 {
        let even = watch(28_800, seed + 9)[..40 * FS].to_vec();
        let odd = uneven((28_800, seed, 40), (0.006, 0.005), (0.0, 0.0));
        // The timing doesn't hear a watch in the uneven one.
        for (next, within, last) in [(even, 5.0, 28_800), (odd, 20.0, 21_600)] {
            let (live, rates) = put_on(&next, seed);
            assert_eq!(names(&rates), [21_600, 28_800], "{seed}");
            assert!(rates[1].1 < within, "{seed}: {} s", rates[1].1);
            assert_eq!(live.last_heard, Some(last), "{seed}");
        }
    }
}

/// A lock knocks name before any watch is heard is no watch's rate: the
/// timing doesn't hear one at it. (Seed 2's knocks no longer name 14,400,
/// #3538.)
#[test]
fn a_lock_on_knocks_is_no_watch_heard() {
    for seed in [1, 3, 4, 5] {
        let y = [&handling(seed), &watch(28_800, seed)[..8 * FS]].concat();
        let live = heard(&y, None).0;
        assert_eq!(
            (live.bph(), live.last_heard),
            (Some(14_400), None),
            "{seed}"
        );
    }
}

/// Even beats lock on at another rate at once, but neither beats that
/// scatter nor even ones with a third of them missing do, nor half the
/// watch's own rate: every other beat of the same watch is as even, and
/// 14,400 was locked on to as a 28,800 watch was put back.
#[test]
fn only_even_beats_lock_at_once_and_not_at_half_the_rate() {
    let mut live = heard(&watch(28_800, 1)[..20 * FS], None).0;
    let mut may = |sound: &[f32], at: u32| {
        let env = envelope(&sound[..4 * FS], live.fs, &Default::default());
        let beats = beats::detect(&env, live.fs, at).0;
        live.may_lock(at, &beats, 4.0)
    };
    assert!(may(&watch(21_600, 2), 21_600));
    assert!(may(&watch(36_000, 2), 36_000));
    assert!(!may(&watch(28_800, 2), 14_400));
    for seed in 1..=3 {
        let scattered = uneven((36_000, seed, 5), (0.002, 0.0), (0.0, 0.0));
        assert!(!may(&scattered, 36_000), "scattered, {seed}");
        let missing = uneven((36_000, seed, 5), (0.0, 0.0), (0.35, 0.0));
        assert!(!may(&missing, 36_000), "missing, {seed}");
    }
}

/// `n` good beats of a watch at `bph`, in 4 s.
fn beats_of(bph: u32, n: usize) -> Vec<Beat> {
    let env = envelope(&watch(bph, 2)[..4 * FS], FS as f64, &Default::default());
    let beats = beats::detect(&env, FS as f64, bph).0;
    let good: Vec<Beat> = beats.into_iter().filter(Beat::is_good).take(n).collect();
    assert_eq!(good.len(), n);
    good
}

/// While passes name 19,800, one that guesses another rate and finds under
/// 2 in 5 of its beats is passed over: it neither locks on at the watch's
/// own rate nor starts the wait again. One that finds more does both, and
/// with no other rate named the watch's own needs none (#3912).
#[test]
fn a_stray_guess_neither_locks_nor_starts_the_wait_again() {
    let mut live = heard(&watch(21_600, 1)[..20 * FS], None).0;
    // 22 beats of 19,800 in 4 s.
    let named = beats_of(19_800, 9);
    let mut after = |passes: usize, bph: u32, found: usize| {
        live.let_go_of_lock();
        for _ in 0..passes {
            assert!(!live.may_lock(19_800, &named, 4.0));
        }
        let locks = live.may_lock(bph, &beats_of(bph, found), 4.0);
        let more = (1..=20).find(|_| live.may_lock(19_800, &named, 4.0));
        (locks, more)
    };
    // 24 beats of 21,600 in 4 s, and 20 of 18,000.
    assert_eq!(after(6, 21_600, 9), (false, Some(6)));
    assert_eq!(after(6, 18_000, 7), (false, Some(6)));
    assert_eq!(after(6, 21_600, 10), (true, Some(12)));
    assert_eq!(after(6, 18_000, 8), (false, Some(12)));
    assert_eq!(after(0, 21_600, 0), (true, Some(12)));
}

/// A limping watch put on after another is guessed at the first one's rate
/// now and then, with few beats found there: it is named all the same, and
/// not as the first again (#3912).
#[test]
fn a_limping_second_watch_is_not_named_as_the_first() {
    for seed in [3, 6] {
        let next = uneven((25_200, seed, 40), (0.012, 0.020), (0.0, 0.0));
        let (_, rates) = put_on(&next, seed);
        assert_eq!(names(&rates), [21_600, 25_200], "{seed}");
        assert!(rates[1].1 < 15.0, "{seed}: {} s", rates[1].1);
    }
}

/// Another rate than the watch's waits until passes name it alone for 6 s;
/// the watch's own never does, nor any with a rate set, nor any once a new
/// listen starts.
#[test]
fn another_rate_waits_only_after_a_watch_on_auto() {
    let mut live = heard(&watch(21_600, 1)[..20 * FS], None).0;
    assert_eq!(live.last_heard, Some(21_600));
    // Too few beats found to be even, and enough to count.
    let found = beats_of(19_800, 9);
    let passes = |l: &mut LiveAnalyzer, bph| {
        (1..=20)
            .find(|_| l.may_lock(bph, &found, 4.0))
            .map(|n| f64::from(n) * l.cfg.update_s)
    };
    let mut set = live.clone();
    set.cfg.analysis.bph = Some(19_800);
    assert!(set.may_lock(19_800, &[], 4.0));
    assert_eq!(passes(&mut live, 19_800), Some(6.0));
    // One other guess between starts the wait again.
    live.let_go_of_lock();
    for _ in 0..11 {
        assert!(!live.may_lock(19_800, &[], 4.0));
    }
    assert!(!live.may_lock(18_000, &beats_of(18_000, 8), 4.0));
    assert_eq!(passes(&mut live, 19_800), Some(6.0));
    assert!(live.may_lock(21_600, &beats_of(21_600, 10), 4.0));
    live.restart();
    assert!(live.may_lock(19_800, &[], 4.0));
}
