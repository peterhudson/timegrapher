//! Two watches at different beat rates in one Quick Listen (#3450): each
//! reading is read at the rate of the lock that holds at its end, and
//! nothing reaches across the change from one to the other (Norm's ruling
//! on #3450, acceptance 1, 2, 7 and 8).

use super::*;
use crate::synth::{generate, SynthConfig};

const FS: u32 = 48_000;
/// The first watch's rate, s/d, and amplitude, and the second's.
const A: (f64, f64) = (43.0, 270.0);
const B: (f64, f64) = (4.0, 245.0);

/// `seconds` of a watch at `bph` and (rate, amplitude) `of`, 20 dB.
fn watch(bph: u32, seconds: f64, of: (f64, f64), seed: u64) -> Vec<f32> {
    let cfg = SynthConfig {
        sample_rate: FS,
        bph,
        duration_s: seconds,
        rate_s_per_day: of.0,
        snr_db: 20.0,
        seed,
        ..Default::default()
    };
    generate(&cfg, |_| of.1, |_| 0.0).samples
}

/// `seconds` of an empty stand: a watch's take with its sounds silent.
fn stand(seconds: f64) -> Vec<f32> {
    let mut cfg = SynthConfig {
        sample_rate: FS,
        duration_s: seconds,
        snr_db: 20.0,
        seed: 9,
        ..Default::default()
    };
    cfg.sounds.iter_mut().for_each(|s| s.gain = 0.0);
    generate(&cfg, |_| 270.0, |_| 0.0).samples
}

fn hear(live: &mut LiveAnalyzer, sound: &[f32]) {
    for c in sound.chunks(4800) {
        live.push(c);
    }
}

/// The first watch for 45 s, 20 s of the empty stand, then the second for
/// `b_s`, on Auto, with the longest profile span: the engine, and as it
/// was just before the second.
fn swapped((a, b): (u32, u32), b_s: f64) -> (LiveAnalyzer, LiveAnalyzer) {
    let mut live = LiveAnalyzer::new(FS, LiveConfig::default());
    live.set_profile_span(MAX_PROFILE_S);
    hear(&mut live, &watch(a, 45.0, A, 1));
    hear(&mut live, &stand(20.0));
    let before = live.clone();
    assert_eq!(live.locks.len(), 1, "{a} then {b}: only the first so far");
    hear(&mut live, &watch(b, b_s, B, 2));
    (live, before)
}

/// The checks of one pair: the first watch's points stand to the bit once
/// the second is locked, the second's are its own, and from the end of
/// the first until the second has its own 10 s there is no figure.
fn each_at_its_own_rate(pair: (u32, u32)) {
    let (live, before) = swapped(pair, 60.0);
    let before = before.trend(10.0);
    assert_eq!(live.bph(), Some(pair.1), "{pair:?}");
    let after = live.trend(10.0);
    assert_eq!(after[..before.len()], before[..], "{pair:?}");
    let points = |from: f64, to: f64| -> Vec<&TrendReading> {
        (after.iter())
            .filter(|p| p.t >= from && p.t < to && p.rate_s_per_day.is_some())
            .collect()
    };
    let near = |p: &TrendReading, (rate, amp): (f64, f64)| {
        assert!((p.rate_s_per_day.unwrap() - rate).abs() < 1.0, "{p:?}");
        assert!(
            p.amplitude_deg.is_none_or(|a| (a - amp).abs() < 3.0),
            "{p:?}"
        );
    };
    let (first, second) = (points(0.0, 50.0), points(75.0, 126.0));
    assert!(first.len() > 50 && second.len() > 60, "{pair:?}");
    for part in [&first, &second] {
        let read = part.iter().filter(|p| p.amplitude_deg.is_some()).count();
        assert!(read * 4 >= part.len() * 3, "{pair:?}: {read} read");
    }
    first.iter().for_each(|p| near(p, A));
    second.iter().for_each(|p| near(p, B));
    assert_eq!(points(50.0, 75.0), Vec::<&TrendReading>::new(), "{pair:?}");
    // The cards the same, at every averaging time.
    let changed = live.rate_since();
    assert!((65.0..70.0).contains(&changed), "{changed}");
    for average_s in AVERAGES {
        let at = |t: f64| live.reading_at(t, average_s);
        assert_eq!(at(40.0).bph, Some(pair.0));
        assert_eq!(at(120.0).bph, Some(pair.1));
        for k in 0..20 {
            let r = at(changed + 0.5 * f64::from(k));
            assert_eq!((r.rate_s_per_day, r.amplitude_deg), (None, None), "{r:?}");
            assert_eq!(r.beat_error_ms, None, "{r:?}");
        }
        let r = at(changed + 10.5);
        assert!(r.span_s <= 10.6, "a reading over both: {r:?}");
    }
    // The first watch is the other rate's; none of it is left in what is
    // read at the rate held.
    assert_eq!(live.other_rate_spans(), [(0.0, changed)]);
    assert_eq!((live.bph_at(40.0), live.bph_at(120.0)), {
        (Some(pair.0), Some(pair.1))
    });
}

#[test]
fn a_28800_watch_then_a_21600_one_each_read_at_its_own_rate() {
    each_at_its_own_rate((28_800, 21_600));
}

#[test]
fn a_21600_watch_then_a_28800_one_each_read_at_its_own_rate() {
    each_at_its_own_rate((21_600, 28_800));
}

#[test]
fn a_28800_watch_then_an_18000_one_each_read_at_its_own_rate() {
    each_at_its_own_rate((28_800, 18_000));
}

#[test]
fn an_18000_watch_then_a_28800_one_each_read_at_its_own_rate() {
    each_at_its_own_rate((18_000, 28_800));
}

/// What is kept of the first watch is no part of the second's figures: not
/// the windows its ± takes its noise from, its unlock's guide, nor its
/// profile's sound. The first's stand, its amplitude at a lift angle set
/// after the second is locked on too.
#[test]
fn nothing_of_the_first_watch_is_read_in_the_second() {
    let (mut live, mut before) = swapped((28_800, 21_600), 25.0);
    let changed = live.rate_since();
    let r = live.reading(10.0);
    assert!(r.rate_s_per_day.is_some(), "{r:?}");
    // No more to take its noise from than the second heard alone has.
    let mut alone = LiveAnalyzer::new(FS, LiveConfig::default());
    hear(&mut alone, &watch(21_600, 25.0, B, 2));
    let own = alone.reading(10.0);
    assert!(own.rate_noise_values > 0 && own.amplitude_noise_values > 0);
    assert!(r.rate_noise_values <= own.rate_noise_values, "{r:?}");
    assert!(
        r.amplitude_noise_values <= own.amplitude_noise_values,
        "{r:?}"
    );
    let own = live.windows_in((changed, f64::INFINITY));
    let first = live.amp[own.clone()].iter().find_map(|w| w.even_unlock_ms);
    assert!(first.is_some());
    assert_eq!(live.profile_guides_at(changed)[0], first);
    let guides = |l: &LiveAnalyzer| l.profile_guides_at(40.0);
    assert_eq!(guides(&live), guides(&before));
    let beats = live.beats.iter().filter(|b| b.time >= changed).count();
    for p in live.tick_profiles().iter().flatten() {
        assert!(p.beats <= beats / 2 + 1, "{} of {beats}", p.beats);
    }
    assert!(live.tick_profiles()[0].is_some());
    for lift_deg in [49.0, 38.0] {
        live.set_lift(lift_deg);
        before.set_lift(lift_deg);
        let was = before.trend(10.0);
        assert!(was.iter().any(|p| p.amplitude_deg.is_some()));
        assert_eq!(live.trend(10.0)[..was.len()], was[..], "{lift_deg}");
    }
    // Read out of reach at a lift angle far off, then again at its own from
    // the edges kept, each is read by its own watch's beat period.
    for lift_deg in [90.0, 52.0] {
        live.set_lift(lift_deg);
        let read = live.trend(10.0).iter().any(|p| p.amplitude_deg.is_some());
        assert_eq!(read, lift_deg < 90.0, "{lift_deg}");
    }
    let near = |deg: Option<f64>, of: (f64, f64)| {
        assert!((deg.unwrap() - of.1).abs() < 3.0, "{deg:?} of {of:?}");
    };
    near(live.reading_at(40.0, 10.0).amplitude_deg, A);
    near(live.reading(10.0).amplitude_deg, B);
    near(live.tick_profiles()[0].as_ref().unwrap().amplitude_deg, B);
}

/// The parts one after another on Auto, with the longest profile span:
/// the engine, and its 10 s reading each half second as it was heard.
fn heard_through(parts: &[Vec<f32>]) -> (LiveAnalyzer, Vec<LiveReading>) {
    let mut live = LiveAnalyzer::new(FS, LiveConfig::default());
    live.set_profile_span(MAX_PROFILE_S);
    let mut read = Vec::new();
    for c in parts.concat().chunks(FS as usize / 2) {
        hear(&mut live, c);
        read.push(live.reading(10.0));
    }
    (live, read)
}

/// The second watch put on with no gap, or after digital silence, is
/// given no figure until its own 10 s are heard, and then without a wait
/// (acceptance 2): what was heard of the first counts for nothing, nor
/// does a silence from before it.
#[test]
fn a_second_watch_waits_for_its_own_ten_seconds_with_no_gap_too() {
    let zeros = |s: usize| vec![0.0; FS as usize * s];
    let (a, b) = (watch(28_800, 45.0, A, 1), watch(21_600, 25.0, B, 2));
    for parts in [
        vec![a.clone(), b.clone()],
        vec![a.clone(), zeros(8), b.clone()],
        vec![zeros(5), a, b],
    ] {
        let (live, read) = heard_through(&parts);
        let changed = live.rate_since();
        let first = (read.iter())
            .find(|r| r.bph == Some(21_600) && r.rate_s_per_day.is_some())
            .expect("a figure");
        let waited = first.time_s - changed;
        assert!((10.0..11.5).contains(&waited), "{waited} s: {first:?}");
        // The change is a cut in what the panes read too.
        assert_eq!(live.cuts().look_back_from(changed + 0.1), changed);
    }
}

/// The amplitude window the change falls in holds the second watch's
/// beats, so it is the second's own.
#[test]
fn the_window_the_change_falls_in_is_the_second_watchs() {
    let (live, _) = heard_through(&[
        watch(28_800, 45.0, A, 1),
        stand(1.0),
        watch(21_600, 40.0, B, 2),
    ]);
    let changed = live.rate_since();
    let own = live.windows_in((changed, f64::INFINITY));
    let over = |w: &AmplitudeWindow| w.start_s < changed && w.end_s > changed;
    let k = live.amp.iter().position(over).expect("a window over it");
    assert!(own.contains(&k), "{k} in {own:?}");
}

/// The first watch put back after the second: both its parts are read at
/// its rate, and only the second's between them is another's.
#[test]
fn a_first_watch_put_back_is_read_in_both_its_parts() {
    let again = watch(28_800, 25.0, A, 3);
    let (live, _) = heard_through(&[
        watch(28_800, 30.0, A, 1),
        stand(10.0),
        watch(21_600, 30.0, B, 2),
        stand(10.0),
        again,
    ]);
    let out = live.other_rate_spans();
    assert!(
        matches!(out[..], [(from, to)] if (40.0..45.0).contains(&from) && (80.0..85.0).contains(&to)),
        "{out:?}"
    );
    for (t, (rate, _), bph) in [(25.0, A, 28_800), (65.0, B, 21_600), (104.0, A, 28_800)] {
        let r = live.reading_at(t, 10.0);
        assert_eq!(r.bph, Some(bph), "{r:?}");
        assert!((r.rate_s_per_day.unwrap() - rate).abs() < 1.5, "{r:?}");
    }
}

/// A first watch at 150 degrees, whose unlocks need the long profile
/// template, chooses neither the second's template nor its guides.
#[test]
fn a_first_watch_at_a_low_amplitude_shapes_no_profile_of_the_second() {
    let low = watch(28_800, 45.0, (A.0, 150.0), 1);
    let (live, _) = heard_through(&[low, watch(21_600, 25.0, B, 2)]);
    let (changed, beat) = (live.rate_since(), 3600.0 / 21_600.0);
    let template = |t: f64| live.profile_window_at(t, beat);
    assert_ne!(template(40.0), template(live.settled_to));
    assert_eq!(template(changed), template(live.settled_to));
    let own = live.windows_in((changed, f64::INFINITY)).start;
    assert!(live.amp[..own].iter().all(|w| w.end_s <= changed));
    assert_eq!(
        live.profile_guides_at(changed)[0],
        live.amp[own..].iter().find_map(|w| w.even_unlock_ms)
    );
}

/// A second watch heard for 6 s only gives no figure, and the first's
/// stand (acceptance 7).
#[test]
fn a_second_watch_heard_for_six_seconds_gives_no_figure() {
    let (live, before) = swapped((28_800, 21_600), 6.0);
    assert_eq!(live.bph(), Some(21_600));
    let before = before.trend(10.0);
    let after = live.trend(10.0);
    assert_eq!(after[..before.len()], before[..]);
    let late = |p: &&TrendReading| p.t > 50.0 && p.rate_s_per_day.is_some();
    assert_eq!(after.iter().find(late), None);
    for average_s in AVERAGES {
        assert_eq!(live.reading(average_s).rate_s_per_day, None);
    }
}

/// The same rate locked on to again after a quiet is no change of rate:
/// nothing is cut or left out there (acceptance 8; as before the change).
#[test]
fn the_same_rate_found_again_is_no_cut() {
    let (live, _) = swapped((28_800, 28_800), 30.0);
    assert_eq!(live.locks.len(), 2);
    assert_eq!(live.rate_cuts().count(), 0);
    assert!(live.other_rate_spans().is_empty());
    let all = (f64::NEG_INFINITY, f64::INFINITY);
    assert_eq!(live.rate_stretch_at(20.0), all);
    assert_eq!(live.rate_stretch_at(90.0), all);
    assert_eq!(live.windows_in(all), 0..live.amp.len());
}

/// Once the second watch is lost too and no rate is held, each watch's
/// points stand as they were read (#3569).
#[test]
fn both_watches_points_stand_once_both_are_lost() {
    let (mut live, _) = swapped((28_800, 21_600), 45.0);
    hear(&mut live, &stand(5.0));
    let before = live.trend(10.0);
    hear(&mut live, &stand(15.0));
    assert_eq!(live.bph(), None);
    assert_eq!(live.trend(10.0)[..before.len()], before[..]);
}

/// In an opened take's other watch a reading names that watch's rate: it
/// waits for nothing and gives no verdict of its own, not even of the
/// stand up to that watch's start. Outside it stands.
#[test]
fn inside_an_opened_takes_other_watch_its_rate_is_named() {
    let sound = [watch(28_800, 30.0, A, 1), stand(30.0)].concat();
    let mut log = crate::stream::analyze_samples(&sound, FS, &Default::default());
    log.other_rates.clear();
    let plain = LiveAnalyzer::from_log(log.clone(), LiveConfig::default());
    let other = |from_s, to_s| crate::other_rate::OtherRate {
        bph: 21_600,
        from_s,
        to_s,
    };
    let others = [other(2.0, 8.0), other(45.0, 58.0)];
    log.other_rates.extend(others);
    let live = LiveAnalyzer::from_log(log, LiveConfig::default());
    let no_watch = |r: &LiveReading| measure::no_watch_reason_in(&r.caveats);
    // Without it: a wait at 5 s, and a verdict of no watch at 45 s.
    assert!(plain.reading_at(5.0, 10.0).listening.is_some());
    assert!(no_watch(&plain.reading_at(45.0, 10.0)).is_some());
    for (t, other) in [5.0, 45.0].into_iter().zip(others) {
        let r = live.reading_at(t, 10.0);
        assert_eq!((r.watch_heard, r.listening), (false, None), "{t}");
        assert_eq!(no_watch(&r), None, "{t}");
        assert!(r.caveats.contains(&other.into()), "{t}: {r:?}");
    }
    let past = live.reading_at(59.0, 10.0);
    assert!(!past.caveats.contains(&others[1].into()));
}

/// A stopped take whose watch comes back for 2.5 s after a pause, then
/// goes: the reading ends at the return's last good beat, though weaker
/// ones, which no reading counts, are heard before and after it.
#[test]
fn a_short_return_ends_a_stopped_reading_at_its_last_good_beat() {
    let sound = [
        watch(28_800, 30.0, A, 5),
        stand(12.0),
        watch(28_800, 2.5, A, 15),
        stand(3.0),
    ]
    .concat();
    let log = crate::stream::analyze_samples(&sound, FS, &Default::default());
    let live = LiveAnalyzer::from_log(log, LiveConfig::default());
    let last = live.beats.iter().rfind(|b| b.is_good()).unwrap().time;
    assert!(last > 42.0 && live.beats.last().unwrap().time > last);
    let (at, r) = live.stopped_reading_at(10.0).unwrap();
    assert_eq!(at, last);
    let why = measure::no_watch_reason_in(&r.caveats);
    assert_eq!(why, Some(measure::NoWatchReason::TooShort));
}
