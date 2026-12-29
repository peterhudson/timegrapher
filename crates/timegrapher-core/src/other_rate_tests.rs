//! Two watches at different beat rates in one saved take (Norm's ruling on
//! #3450, acceptance 3, 4, 6 and 7): the take is read at one rate, and the
//! other watch's part is left out and named.

use super::*;
use crate::measure::Caveat;
use crate::session::{Manifest, Measurement, RecordingEntry};
use crate::synth::{generate, SynthConfig};
use crate::take::EntrySettings;
use crate::take_context::{Masks, TakeContext};

const FS: u32 = 48_000;
/// The first watch's rate, s/d, and amplitude, and the second's.
const A: (f64, f64) = (43.0, 270.0);
const B: (f64, f64) = (4.0, 245.0);
/// Where the first ends and the second is put on, seconds.
const A_TO: f64 = 45.0;
const B_FROM: f64 = 65.0;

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

/// The first watch for 45 s, 20 s of the empty stand, then the second for
/// `b_s`.
fn swapped((a, b): (u32, u32), b_s: f64) -> Vec<f32> {
    let mut x = watch(a, A_TO, A, 1);
    x.extend(stand(B_FROM - A_TO));
    x.extend(watch(b, b_s, B, 2));
    x
}

/// Reads `sound` from a sample on.
fn read_from(sound: &[f32]) -> impl Fn(usize, &StreamConfig) -> Result<BeatLog, AudioError> + '_ {
    |from, cfg| Ok(stream::analyze_samples(&sound[from..], FS, cfg))
}

/// `sound` read on Auto with the other watches' parts left out.
fn heard(sound: &[f32]) -> BeatLog {
    let cfg = StreamConfig::default();
    let mut log = stream::analyze_samples(sound, FS, &cfg);
    let feed: Feed = &|s, t| feed_held(sound, s, t);
    find_and_leave_out(&mut log, &cfg, feed, &read_from(sound)).unwrap();
    log
}

/// Many pieces, read in parts at once, are each listened to once, whole and
/// under their own number, the last cut off where the sound ends.
#[test]
fn pieces_read_in_parts_keep_their_numbers_and_sound() {
    let sound: Vec<f32> = (0..20_050).map(|i| i as f32).collect();
    let spans: Vec<(usize, usize)> = (0..5 * PART).map(|k| (k * 67, k * 67 + 80)).collect();
    let feed: Feed = &|s, t| feed_held(&sound, s, t);
    let got = on_each(feed, &spans, |i, x| (i, x)).unwrap();
    for (i, (got, &(from, to))) in got.into_iter().zip(&spans).enumerate() {
        let to = to.min(sound.len());
        assert_eq!(got, (from < to).then(|| (i, sound[from..to].to_vec())));
    }
}

/// The first look holds ten minutes of sound at most, however long a watch
/// is heard, and what it holds is the sound there.
#[test]
fn the_first_look_holds_ten_minutes_of_the_sound_where_it_is() {
    // 40 s of the empty stand, then 40 s of a watch, over and over.
    let mut turn = stand(40.0);
    turn.extend(watch(21_600, 40.0, B, 2));
    let sound =
        |from: usize, to: usize| -> Vec<f32> { (from..to).map(|i| turn[i % turn.len()]).collect() };
    let feed: Feed = &|spans, take| {
        for (i, &(from, to)) in spans.iter().enumerate() {
            take(i, &sound(from, to));
        }
        Ok(())
    };
    let fs = f64::from(FS);
    let (found, held) = may_lock(
        feed,
        pieces(&[(0.0, 20.0 * PIECE_S)], fs),
        fs,
        &AnalysisConfig::default(),
    )
    .unwrap();
    let long: usize = found.iter().map(|p| p.listen.1 - p.listen.0).sum();
    assert!(long as f64 > HELD_S * fs, "more of it than is held: {long}");
    let kept: usize = held.iter().map(|h| h.1.len()).sum();
    assert!(!held.is_empty() && kept as f64 <= HELD_S * fs, "{kept}");
    for (at, x) in &held {
        assert!(*x == sound(*at, at + x.len()), "held from {at}");
    }
}

/// Sound held from the first look is given as it is, and the rest asked for
/// under its own number.
#[test]
fn sound_held_is_not_read_again() {
    let sound: Vec<f32> = (0..1000).map(|i| i as f32).collect();
    let held = vec![(100, sound[100..200].to_vec())];
    let asked = std::sync::Mutex::new(Vec::new());
    let feed: Feed = &|s, t| {
        asked.lock().unwrap().extend_from_slice(s);
        feed_held(&sound, s, t)
    };
    let spans = [(90, 150), (100, 200), (120, 130), (150, 201)];
    let mut got = vec![Vec::new(); spans.len()];
    feed_with(&held, feed, &spans, &mut |i, b| got[i].extend_from_slice(b)).unwrap();
    for (got, (from, to)) in got.iter().zip(spans) {
        assert_eq!(got, &sound[from..to]);
    }
    assert_eq!(*asked.lock().unwrap(), [(90, 150), (150, 201)]);
}

/// `sound` opened as a take of one recording read at `bph` (None: Auto),
/// `masked` by hand, and its whole reading.
fn read(
    name: &str,
    sound: Vec<f32>,
    bph: Option<u32>,
    masked: &[[f64; 2]],
) -> (BeatLog, Measurement) {
    read_kept(name, sound, bph, masked, None)
}

/// [`read`] of a take with the recorder's `session.json`, `record`.
fn read_kept(
    name: &str,
    sound: Vec<f32>,
    bph: Option<u32>,
    masked: &[[f64; 2]],
    record: Option<serde_json::Value>,
) -> (BeatLog, Measurement) {
    let dir = std::env::temp_dir().join(format!("tg-other-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let audio = crate::audio::Audio {
        sample_rate: FS,
        samples: sound,
    };
    crate::audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
    if let Some(r) = record {
        std::fs::write(dir.join(crate::take::RECORD), r.to_string()).unwrap();
    }
    let m = Manifest {
        recordings: vec![RecordingEntry {
            file: "take.wav".into(),
            masked: masked.to_vec(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut settings = EntrySettings {
        stream: StreamConfig::default(),
        card_clock: false,
        settle_s: None,
    };
    settings.stream.analysis.bph = bph;
    let (ctx, log) = TakeContext::open(
        &dir,
        &m,
        settings,
        Masks::Cut,
        |_| Ok(None),
        |_| Ok(None),
        |_, _| {},
    )
    .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let whole = (0.0, log.duration_s);
    let read =
        crate::session::measure_from_lead(&log, None, &ctx.breaks, &ctx.masked, whole, &[], 0.0);
    (log, read)
}

/// The other rates a reading names, with their seconds.
fn named(m: &Measurement) -> Vec<(u32, f64, f64)> {
    let other = |c: &Caveat| match *c {
        Caveat::OtherRateHeard {
            heard,
            from_s,
            to_s,
        } => Some((heard, from_s, to_s)),
        _ => None,
    };
    m.caveats.iter().filter_map(other).collect()
}

/// The figures of the watch `of`, and none but the part from `from` to
/// `to` named, at `bph`.
#[track_caller]
fn reads(m: &Measurement, of: (f64, f64), bph: u32, (from, to): (f64, f64)) {
    let (rate, amp) = (m.rate_s_per_day.unwrap(), m.amplitude_deg.unwrap());
    assert!((rate - of.0).abs() < 0.5, "{rate}");
    assert!((amp - of.1).abs() < 3.0, "{amp}");
    let &[(heard, a, b)] = &named(m)[..] else {
        panic!("{:?}", m.caveats);
    };
    assert_eq!(heard, bph);
    assert!((a - from).abs() < 2.0 && (b - to).abs() < 2.0, "{a} to {b}");
    assert!(m.start_s <= a || m.start_s >= b, "{}", m.start_s);
    // Left out as a mask is, what the reading's span holds of it, but not
    // said to be masked by hand.
    let held_s = (b.min(m.end_s) - a.max(m.start_s)).max(0.0);
    assert!((m.masked_s - held_s).abs() < 1e-9, "{}", m.masked_s);
    let hand = |c: &Caveat| matches!(c, Caveat::Masked { .. });
    assert!(!m.caveats.iter().any(hand), "{:?}", m.caveats);
}

/// Acceptance 3 and 4: the take on Auto is the first watch's, and read at
/// the second's rate it is the second's, the other named in each.
fn each_named_in_the_others_reading((a, b): (u32, u32)) {
    let sound = swapped((a, b), 60.0);
    let name = format!("{a}-{b}");
    let end = B_FROM + 60.0;
    let (log, first) = read(&name, sound.clone(), None, &[]);
    assert_eq!(log.bph, a);
    reads(&first, A, b, (B_FROM, end));
    // The beats found of the first watch's own 45 s.
    let own = crate::session::measure(&log, None, 0.0, A_TO);
    let expected = crate::beats::expected_beats(A_TO, a);
    assert!(own.beats as f64 >= 0.95 * expected, "{}", own.beats);
    // A reading inside the second's part: no figures, and never "no
    // regular beat".
    let inside = crate::session::measure(&log, None, 80.0, 110.0);
    assert!(!inside.watch_heard && inside.rate_s_per_day.is_none());
    assert_eq!(named(&inside).len(), 1);
    assert_eq!(crate::measure::no_watch_reason_in(&inside.caveats), None);
    let live = crate::live::LiveAnalyzer::from_log(log, Default::default());
    let at = |t: f64| live.reading_at(t, 10.0);
    assert!(at(40.0).rate_s_per_day.is_some() && at(40.0).other_rate().is_none());
    let r = at(100.0);
    assert_eq!((r.rate_s_per_day, r.amplitude_deg), (None, None));
    let says = crate::measure::Wait::OtherRate {
        heard: b,
        read_at: a,
    };
    assert_eq!((r.no_beat(), r.other_rate()), (true, Some(says)));

    let (log, second) = read(&name, sound, Some(b), &[]);
    assert_eq!(log.bph, b);
    reads(&second, B, a, (0.0, A_TO));
    let start = second.start_s;
    assert!((start - B_FROM).abs() < 2.0, "{start}");
}

#[test]
fn a_28800_take_names_the_21600_watch_in_it() {
    each_named_in_the_others_reading((28_800, 21_600));
}

#[test]
fn a_21600_take_names_the_28800_watch_in_it() {
    each_named_in_the_others_reading((21_600, 28_800));
}

#[test]
fn a_28800_take_names_the_18000_watch_in_it_on_main() {
    each_named_in_the_others_reading((28_800, 18_000));
}

#[test]
fn an_18000_take_names_the_28800_watch_in_it_on_main() {
    each_named_in_the_others_reading((18_000, 28_800));
}

/// Acceptance 5: heard live on Auto for longer than the first, the second
/// is the watch the stopped take keeps the rate of, and its file, still on
/// Auto, reads at it, with the first named. One watch alone keeps none.
#[test]
fn a_stopped_take_keeps_the_rate_heard_longest_and_names_the_other() {
    let stopped = |sound: &[f32]| {
        let mut live = crate::live::LiveAnalyzer::new(FS, Default::default());
        for c in sound.chunks(4800) {
            live.push(c);
        }
        live.settle();
        live
    };
    let sound = swapped((28_800, 21_600), 90.0);
    let live = stopped(&sound);
    assert_eq!(live.bph(), Some(21_600));
    assert_eq!(live.rate_heard_longest(), Some(21_600));
    assert_eq!(stopped(&sound[..60 * 48_000]).rate_heard_longest(), None);
    let record = serde_json::json!({
        "lift_deg": 52.0, "bph": null, "bph_heard_longest": live.rate_heard_longest(),
    });
    let (_, m) = read_kept("longest", sound, None, &[], Some(record));
    reads(&m, B, 28_800, (0.0, A_TO));
}

/// What is named of a take is kept with its beats, and read back the same.
#[test]
fn the_other_watch_is_kept_with_the_beats() {
    let sound = swapped((28_800, 21_600), 60.0);
    let log = heard(&sound);
    assert_eq!(log.other_rates.len(), 1);
    let kept = crate::beat_cache::decode(&crate::beat_cache::encode(&log, 1.0)).unwrap();
    assert_eq!(kept.0.other_rates, log.other_rates);
    // As its analysis alone, with no sound to find it in again.
    let dir = std::env::temp_dir().join(format!("tg-other-kept-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let others = log.other_rates.clone();
    let stored =
        crate::analysis_take::from_log(log, &StreamConfig::default(), 4, serde_json::json!({}));
    crate::analysis_take::save(&dir, &[], &stored).unwrap();
    let read = crate::analysis_take::read(&dir).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let (&[a], &[b]) = (&read.log.other_rates[..], &others[..]) else {
        panic!("{:?}", read.log.other_rates);
    };
    assert_eq!(a.bph, b.bph);
    // Written as text: to a nanosecond.
    assert!((a.from_s - b.from_s).abs() < 1e-9 && (a.to_s - b.to_s).abs() < 1e-9);
}

/// Put on with no pause, the second starts where the first ends.
#[test]
fn a_watch_put_on_at_once_is_named_from_its_first_beat() {
    let mut x = watch(28_800, A_TO, A, 1);
    x.extend(watch(21_600, 60.0, B, 2));
    let (_, m) = read("at-once", x, None, &[]);
    reads(&m, A, 21_600, (A_TO, A_TO + 60.0));
}

/// Acceptance 7: heard for 6 s, the second is not named and moves no
/// figure of the first's.
#[test]
fn a_second_watch_heard_for_6_s_is_not_named_and_gives_no_figure() {
    let (_, m) = read("short", swapped((28_800, 21_600), 6.0), None, &[]);
    assert_eq!(named(&m), []);
    let rate = m.rate_s_per_day.unwrap();
    assert!((rate - A.0).abs() < 0.5, "{rate}");
    assert!((m.amplitude_deg.unwrap() - A.1).abs() < 3.0);
}

/// Masked by hand, the second's part is masked, not named.
#[test]
fn a_second_watch_masked_by_hand_is_not_named() {
    let sound = swapped((28_800, 21_600), 60.0);
    let (_, m) = read("masked", sound, None, &[[60.0, 130.0]]);
    assert_eq!(named(&m), []);
    let hand = |c: &Caveat| matches!(c, Caveat::Masked { .. });
    assert!(m.caveats.iter().any(hand), "{:?}", m.caveats);
}

/// A bump masked by hand in the take's own part: the masked caveat counts
/// it alone, not the other watch's part, which its own caveat names.
#[test]
fn a_mask_by_hand_is_counted_apart_from_the_other_watchs_part() {
    let sound = swapped((28_800, 21_600), 60.0);
    let (_, m) = read("masked-own", sound, None, &[[90.0, 95.0]]);
    assert_eq!(named(&m).len(), 1);
    let hand = m.caveats.iter().find_map(|c| match c {
        Caveat::Masked { seconds } => Some(*seconds),
        _ => None,
    });
    assert_eq!(hand, Some(5.0), "{:?}", m.caveats);
}

/// Acceptance 6: nothing is named where one watch, or none, is heard.
#[test]
fn one_watch_alone_names_no_other() {
    let mut emptied = watch(28_800, A_TO, A, 1);
    emptied.extend(stand(60.0));
    let mut dropout = watch(28_800, 60.0, A, 1);
    dropout[25 * FS as usize..30 * FS as usize].copy_from_slice(&stand(5.0));
    // One side 12 dB quieter: every second beat's sound turned down.
    let mut lame = watch(28_800, 60.0, (0.0, 270.0), 1);
    for (i, v) in lame.iter_mut().enumerate() {
        if (i as f64 / f64::from(FS) / 0.125) as usize % 2 == 1 {
            *v *= 0.25;
        }
    }
    let stops = SynthConfig {
        sample_rate: FS,
        duration_s: 90.0,
        rate_s_per_day: A.0,
        snr_db: 20.0,
        ..Default::default()
    };
    // Its amplitude falls to a stop at 60 s, then the stand.
    let mut run_down = generate(&stops, |t| 270.0 - 3.0 * t, |_| 0.0).samples;
    run_down.truncate(60 * FS as usize);
    run_down.extend(stand(60.0));
    let alone = [
        ("emptied", emptied),
        ("dropout", dropout),
        ("lame", lame),
        ("run-down", run_down),
        ("stand", stand(60.0)),
    ];
    for (name, sound) in alone {
        for bph in [None, Some(28_800)] {
            let (log, m) = read(name, sound.clone(), bph, &[]);
            assert_eq!((log.other_rates, named(&m)), (vec![], vec![]), "{name}");
        }
    }
}

/// Set to a rate no watch in it beats at, the take names no part: the set
/// rate is said to disagree with it whole.
#[test]
fn a_rate_no_watch_beats_at_names_no_part() {
    let (log, _) = read("set", watch(21_600, 60.0, B, 2), Some(28_800), &[]);
    assert_eq!(log.other_rates, []);
}

/// `analyze` reads the sound of a recording as its opened take reads: the
/// same watch, the other named and out of the beats expected.
#[test]
fn analyze_names_the_other_watch_too() {
    // On 60 s of the second the first is heard over the whole; on 90 s it
    // is only once the second is left out.
    for (b_s, bph) in [(60.0, None), (90.0, None), (90.0, Some(28_800))] {
        let audio = crate::audio::Audio {
            sample_rate: FS,
            samples: swapped((28_800, 21_600), b_s),
        };
        let cfg = AnalysisConfig {
            bph,
            ..Default::default()
        };
        let s = crate::analysis::analyze(&audio, &cfg).summary;
        assert!((s.rate_s_per_day.unwrap() - A.0).abs() < 0.5, "{s:?}");
        assert!((s.amplitude_deg.unwrap() - A.1).abs() < 3.0, "{s:?}");
        let named = |c: &&Caveat| matches!(c, Caveat::OtherRateHeard { heard: 21_600, .. });
        assert_eq!(s.caveats.iter().filter(named).count(), 1, "{:?}", s.caveats);
        let held = crate::beats::expected_beats(B_FROM, 28_800);
        let expected = s.beats_found as f64 / s.beats_found_fraction;
        assert!((expected / held - 1.0).abs() < 0.02, "{expected} of {held}");
    }
}

/// Read at the second watch's rate, as the caveat says to, `analyze` gives
/// its figures and doesn't hold the first one's rate against the rate set.
#[test]
fn analyze_at_the_other_watchs_rate_reads_it_with_no_doubt_of_the_rate() {
    for (a, b) in [(28_800, 21_600), (21_600, 28_800)] {
        let audio = crate::audio::Audio {
            sample_rate: FS,
            samples: swapped((a, b), 60.0),
        };
        let cfg = AnalysisConfig {
            bph: Some(b),
            ..Default::default()
        };
        let s = crate::analysis::analyze(&audio, &cfg).summary;
        assert!((s.rate_s_per_day.unwrap() - B.0).abs() < 0.5, "{s:?}");
        let named = |c: &Caveat| matches!(c, Caveat::OtherRateHeard { heard, .. } if *heard == a);
        assert!(s.caveats.iter().any(named), "{:?}", s.caveats);
        assert_eq!(s.bph_heard, None);
    }
}

/// The second watch's part starts at its own first beat, whatever the
/// stand's noise before it: read from the window it was first locked on to
/// in, these two started 26 s late, tracked off their place from the noise
/// on, and 5.8 s late, a start in the noise that beat as steadily taken for
/// the watch's (#2954).
#[test]
fn the_second_watchs_part_starts_at_its_first_beat() {
    for (a, b, seed) in [(28_800, 21_600, 11), (21_600, 28_800, 12)] {
        let mut x = watch(a, 60.0, A, seed);
        x.extend(stand(20.0));
        x.extend(watch(b, 45.0, B, seed + 50));
        let log = heard(&x);
        let [o] = log.other_rates[..] else {
            panic!("{a} then {b}: {:?}", log.other_rates);
        };
        assert_eq!(o.bph, b);
        assert!((80.0..80.5).contains(&o.from_s), "{a} then {b}: {o:?}");
        assert!((124.5..125.0).contains(&o.to_s), "{a} then {b}: {o:?}");
    }
}

/// The first look before Auto's passes finds a part of 10 s wherever it
/// lies in a long empty stand, loud or quiet, and leaves out hours of the
/// stand alone.
#[test]
fn the_first_look_misses_no_part_long_enough_to_name() {
    let fs = f64::from(FS);
    let a = AnalysisConfig::default();
    let look = |sound: &[f32]| may_lock_in(sound, fs, &a).map(|l| l.0);
    let part = |bph: u32, snr_db: f64, gain: f64, seconds: f64| {
        let mut cfg = SynthConfig {
            sample_rate: FS,
            bph,
            duration_s: seconds,
            snr_db,
            seed: u64::from(bph) + seconds as u64,
            ..Default::default()
        };
        cfg.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&cfg, |_| 270.0, |_| 0.0).samples
    };
    for bph in [18_000, 21_600, 28_800] {
        for snr_db in [14.0, 20.0] {
            for from in [20.0, 21.3, 22.5, 23.7, 24.9] {
                let mut x = part(bph, snr_db, 0.0, from);
                x.extend(part(bph, snr_db, 1.0, SHORT_SPAN_S + 0.5));
                x.extend(part(bph, snr_db, 0.0, 20.0));
                let what = format!("{bph} bph at {snr_db} dB from {from} s");
                let (a, b) = look(&x).expect(&what);
                assert!(a as f64 <= from * fs, "{what}: {a}");
                assert!(b as f64 >= (from + SHORT_SPAN_S) * fs, "{what}: {b}");
            }
        }
    }
    let empty: Vec<Vec<f32>> = (0..10)
        .map(|k| part(28_800, 20.0, 0.0, 60.0 + f64::from(k)))
        .collect();
    let looked = empty.iter().filter(|x| look(x).is_some()).count();
    assert!(looked <= 1, "{looked} of 10 minutes of the stand alone");
}

/// `sound` read as [`heard`] does: the other watches found in it, with how
/// many times over the sound with no beat at the take's rate was given. More
/// than 20 times over, the search is taken to have no end.
fn heard_and_given(sound: &[f32], silent_s: f64) -> (Vec<OtherRate>, f64) {
    let cfg = StreamConfig::default();
    let mut log = stream::analyze_samples(sound, FS, &cfg);
    let given = std::sync::atomic::AtomicUsize::new(0);
    let feed = |spans: &[(usize, usize)], take: &mut dyn FnMut(usize, &[f32])| {
        feed_held(sound, spans, &mut |i, block| {
            let so_far = given.fetch_add(block.len(), std::sync::atomic::Ordering::Relaxed);
            assert!((so_far as f64) < 20.0 * silent_s * f64::from(FS), "no end");
            take(i, block);
        })
    };
    find_and_leave_out(&mut log, &cfg, &feed, &read_from(sound)).unwrap();
    let given = given.into_inner() as f64 / f64::from(FS);
    (log.other_rates, given / silent_s)
}

/// The rates of `found` in time order, each from and to within 2 s of
/// `expected`.
#[track_caller]
fn finds(found: &[OtherRate], expected: &[(u32, f64, f64)]) {
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (o, &(bph, from, to)) in found.iter().zip(expected) {
        assert_eq!(o.bph, bph, "{found:?}");
        assert!((o.from_s - from).abs() < 2.0, "{found:?}");
        assert!((o.to_s - to).abs() < 2.0, "{found:?}");
    }
}

/// Once the other watch is found, no more of its minutes are listened to for
/// a rate: its sound is given for the first look, and to be read, and little
/// more (#3766).
#[test]
fn minutes_of_a_watch_already_found_are_not_listened_to_again() {
    let mut x = watch(28_800, 420.0, A, 1);
    x.extend(watch(21_600, 400.0, B, 2));
    let (found, given) = heard_and_given(&x, 400.0);
    finds(&found, &[(21_600, 420.0, 820.0)]);
    assert!(given < 2.8, "given {given} times");
}

/// The take's own watch, too weak to read and clipping, is no other: past
/// the first look none of it is listened to (#3766).
#[test]
fn minutes_of_a_watch_too_weak_to_read_are_not_listened_to_twice() {
    let mut x = watch(28_800, 260.0, A, 1);
    let weak = SynthConfig {
        sample_rate: FS,
        bph: 28_800,
        duration_s: 240.0,
        snr_db: 0.0,
        seed: 3,
        ..Default::default()
    };
    x.extend(generate(&weak, |_| 200.0, |_| 0.0).samples);
    let clips = x.iter().filter(|v| v.abs() >= crate::analysis::CLIP_LEVEL);
    assert!(clips.count() > 100);
    let (found, given) = heard_and_given(&x, 240.0);
    finds(&found, &[]);
    assert!(given < 1.6, "given {given} times");
}

/// Stopping at a watch found misses none heard later: a third put on
/// straight after the second, the second again after minutes of the empty
/// stand, and one heard only in the recording's last 25 s (#3766).
#[test]
fn a_watch_heard_after_the_one_found_is_named_too() {
    let mut x = watch(28_800, 300.0, A, 1);
    x.extend(watch(21_600, 130.0, B, 2));
    x.extend(watch(18_000, 100.0, B, 3));
    x.extend(stand(200.0));
    x.extend(watch(21_600, 25.0, B, 4));
    let (found, _) = heard_and_given(&x, 455.0);
    let expected = [
        (21_600, 300.0, 430.0),
        (18_000, 430.0, 530.0),
        (21_600, 730.0, 755.0),
    ];
    finds(&found, &expected);
}

/// A watch at 3/2 of the take's rate fills every place of it, and is
/// named and left out all the same, after 20 s of the empty stand or put on
/// at once: the 14,400 watch before it keeps its figures at a set 14,400
/// (Norm 263 on #4345).
#[test]
fn a_watch_at_three_halves_of_the_takes_rate_is_named() {
    let at_once = [watch(14_400, 45.0, A, 1), watch(21_600, 60.0, B, 2)].concat();
    for (name, x, from) in [
        ("two-thirds", swapped((14_400, 21_600), 60.0), B_FROM),
        ("two-thirds-at-once", at_once, A_TO),
    ] {
        let end = x.len() as f64 / f64::from(FS);
        let (log, r) = read(name, x, Some(14_400), &[]);
        finds(&log.other_rates, &[(21_600, from, end)]);
        assert!(r.watch_heard, "{name}: {:?}", r.caveats);
        let rate = r.rate_s_per_day.expect("a rate");
        assert!((rate - A.0).abs() < 2.0, "{name}: {rate}");
    }
}

/// A 21,600 watch at a set 14,400, both of its sides held for the first
/// 47 s and one for the rest: over the whole take that is a 14,400 watch
/// with a side lost, so its rate is named only if all of the take is
/// listened to (Walter 305 on #4411). With both sides held throughout the
/// set rate is said to disagree instead.
#[test]
fn a_take_partly_told_as_anothers_is_listened_to_whole() {
    let own_s = 3600.0 / 21_600.0;
    let to = |both_s: f64| -> Vec<Beat> {
        let kept = |i: i64| i % 3 == 0 || (i % 3 == 1 && i as f64 * own_s < both_s);
        let beat = |i: i64| Beat {
            index: i / 3 * 2 + i % 3,
            time: i as f64 * own_s,
            quality: 5.0,
        };
        (0..1440).filter(|&i| kept(i)).map(beat).collect()
    };
    let of = |beats: &[Beat]| {
        silent(&Read {
            beats,
            bph: 14_400,
            lock_rate: None,
            duration_s: 240.0,
            sample_rate: FS,
        })
    };
    assert_eq!(of(&to(47.0)), [(0.0, 240.0)]);
    assert_eq!(of(&to(240.0)), []);
}

/// A take left out whole as another watch's: `analyze` hears no watch at
/// the rate set, counts no beats and names the other rate, as the take's
/// reading does (Felix 93 on #4411).
#[test]
fn a_take_all_anothers_is_no_watch_to_analyze_too() {
    let audio = crate::audio::Audio {
        sample_rate: FS,
        samples: watch(21_600, 150.0, B, 2),
    };
    let cfg = crate::analysis::AnalysisConfig {
        bph: Some(14_400),
        ..Default::default()
    };
    let mut a = crate::analysis::analyze(&audio, &cfg).summary;
    a.count_no_watch();
    let (_, r) = read("all-anothers", audio.samples, Some(14_400), &[]);
    let rates = |caveats: &[Caveat]| -> Vec<u32> {
        let heard = |c: &Caveat| match c {
            Caveat::OtherRateHeard { heard, .. } => Some(*heard),
            _ => None,
        };
        caveats.iter().filter_map(heard).collect()
    };
    assert_eq!((a.watch_heard, r.watch_heard), (false, false));
    assert_eq!(
        (rates(&a.caveats), rates(&r.caveats)),
        (vec![21_600], vec![21_600])
    );
    assert_eq!((a.beats_found, a.beats_found_fraction), (0, 0.0));
    assert_eq!((a.rate_s_per_day, r.rate_s_per_day), (None, None));
    assert_eq!(a.amplitude_deg, None);
}

/// `seconds` of a watch at `bph` and 250 degrees, at `snr_db`.
fn weaker(bph: u32, seconds: f64, snr_db: f64, seed: u64) -> Vec<f32> {
    let cfg = SynthConfig {
        sample_rate: FS,
        bph,
        duration_s: seconds,
        snr_db,
        seed,
        ..Default::default()
    };
    generate(&cfg, |_| 250.0, |_| 0.0).samples
}

/// A watch put on straight after the one found keeps its own name, though
/// its beats can be numbered at that one's rate too, and that one ends where
/// it starts, wherever in a minute listened to that is (Norm 262 and Vernon
/// 412 on #3780).
#[test]
fn a_watch_put_on_straight_after_the_one_found_keeps_its_name() {
    for (a, b, b_s, c, c_s) in [
        (28_800, 18_000, 200.0, 17_280, 60.0),
        (28_800, 17_280, 200.0, 18_000, 60.0),
        (28_800, 18_000, 54.0, 17_280, 60.0),
        (28_800, 18_000, 75.0, 17_280, 40.0),
        (28_800, 18_000, 100.0, 17_280, 60.0),
        (21_600, 14_400, 200.0, 28_800, 60.0),
    ] {
        let mut x = watch(a, 330.0, A, 1);
        x.extend(watch(b, b_s, B, 2));
        x.extend(watch(c, c_s, B, 3));
        let (found, _) = heard_and_given(&x, b_s + c_s);
        let on = 330.0 + b_s;
        finds(&found, &[(b, 330.0, on), (c, on, on + c_s)]);
        assert!(found[0].to_s <= found[1].from_s, "{found:?}");
    }
}

/// Each of two watches put on within a minute is named, the second only to
/// its own end where the first watch is back before it is put on again
/// (Norm on #4100).
#[test]
fn each_watch_put_on_within_a_minute_is_named() {
    let on = |rates: &[(u32, f64)]| {
        let mut x = watch(28_800, 75.0, A, 1);
        for (i, &(bph, s)) in rates.iter().enumerate() {
            x.extend(watch(
                bph,
                s,
                if bph == 28_800 { A } else { B },
                i as u64 + 2,
            ));
        }
        heard(&x).other_rates
    };
    let two = [(21_600, 25.0), (18_000, 25.0)];
    let named = [(21_600, 75.0, 100.0), (18_000, 100.0, 125.0)];
    finds(&on(&two), &named);
    let back = [&two[..], &[(28_800, 75.0), (18_000, 40.0)]].concat();
    finds(
        &on(&back),
        &[&named[..], &[(18_000, 200.0, 240.0)]].concat(),
    );
}

/// A second watch that fades for some seconds is left out whole: those
/// seconds don't come back into the first one's rate (Norm on #4100).
#[test]
fn a_second_watch_that_fades_stays_out_of_the_first_ones_rate() {
    let mut x = watch(21_600, 150.0, A, 1);
    let parts = [
        (60.0, 20.0),
        (12.0, 6.0),
        (30.0, 20.0),
        (15.0, 4.0),
        (30.0, 20.0),
    ];
    for (i, (s, snr_db)) in parts.into_iter().enumerate() {
        x.extend(weaker(18_000, s, snr_db, i as u64 + 2));
    }
    let audio = crate::audio::Audio {
        sample_rate: FS,
        samples: x,
    };
    let s = crate::analysis::analyze(&audio, &Default::default()).summary;
    assert!((s.rate_s_per_day.unwrap() - A.0).abs() < 0.3, "{s:?}");
}

/// The search ends where the second watch drops one beat in three from some
/// second on, though Auto locks on to it again where its part ends, which
/// can fall just past a sample (Felix 88 on #4123).
#[test]
fn a_second_watch_that_drops_beats_is_not_searched_for_ever() {
    for (bph, whole_s, seed) in [(21_600, 18.7, 6), (18_000, 12.3, 3)] {
        let mut second = watch(bph, 58.0, B, seed);
        let beat = 3600.0 / f64::from(bph) * f64::from(FS);
        let quiet = stand(58.0);
        for k in (whole_s * f64::from(FS)) as usize..second.len() {
            if ((k as f64 / beat) as usize).is_multiple_of(3) {
                second[k] = quiet[k];
            }
        }
        let mut x = watch(28_800, 75.0, A, 1);
        x.extend(second);
        let (found, given) = heard_and_given(&x, 58.0);
        finds(&found, &[(bph, 75.0, 75.0 + whole_s)]);
        assert!(given < 5.0, "given {given} times");
    }
}

/// The end of a watch already found is not read again from that watch's
/// start, where a short one after it shares its last minute (Vernon 412 on
/// #3780).
#[test]
fn a_watch_found_is_not_read_again_from_its_last_minute() {
    let mut x = watch(28_800, 330.0, A, 1);
    x.extend(watch(18_000, 500.0, B, 2));
    x.extend(watch(17_280, 30.0, B, 3));
    let (found, given) = heard_and_given(&x, 530.0);
    finds(&found, &[(18_000, 330.0, 830.0), (17_280, 830.0, 860.0)]);
    assert!(given < 3.0, "given {given} times");
}

/// A watch put on between two turns of another is named, and so is each turn
/// (#3798).
#[test]
fn a_watch_put_on_between_two_turns_of_another_is_named() {
    for between_s in [60.0, 300.0] {
        let mut x = watch(28_800, 90.0, A, 1);
        x.extend(watch(21_600, 60.0, B, 2));
        x.extend(watch(18_000, between_s, B, 3));
        x.extend(watch(21_600, 60.0, B, 4));
        let (cfg, off) = (StreamConfig::default(), 150.0 + between_s);
        let read = Read {
            beats: &stream::analyze_samples(&x[..90 * FS as usize], FS, &cfg).beats,
            bph: 28_800,
            lock_rate: None,
            duration_s: off + 60.0,
            sample_rate: FS,
        };
        let found = find(&read, &cfg, &|s, t| feed_held(&x, s, t)).unwrap();
        let expected = [
            (21_600, 90.0, 150.0),
            (18_000, 150.0, off),
            (21_600, off, off + 60.0),
        ];
        finds(&found, &expected);
    }
}

/// Read on a moment into the next watch, the one before ends where that one
/// starts, and neither is left out for it.
#[test]
fn a_watch_read_on_into_the_next_one_ends_where_that_starts() {
    let mut x = weaker(19_800, 100.0, 20.0, 11);
    x.extend(weaker(25_200, 50.0, 12.0, 65));
    x.extend(weaker(17_280, 114.0, 20.0, 66));
    x.extend(weaker(18_000, 94.0, 15.0, 90));
    let (found, _) = heard_and_given(&x, 258.0);
    let expected = [
        (25_200, 100.0, 150.0),
        (17_280, 150.0, 264.0),
        (18_000, 264.0, 358.0),
    ];
    finds(&found, &expected);
    assert!(found[1].to_s <= found[2].from_s, "{found:?}");
}

/// Of two rates found over the same seconds the first found is named: a
/// watch follows another only with 10 s of its own, and so does the other.
#[test]
fn two_watches_are_not_named_over_the_same_seconds() {
    let at = |from_s: f64, to_s: f64| OtherRate {
        bph: 18_000,
        from_s,
        to_s,
    };
    let one = at(100.0, 150.0);
    for (from_s, to_s, own) in [
        (150.0, 160.0, true),
        (145.0, 160.0, true),
        (145.0, 159.0, false),
        (109.0, 200.0, false),
        (110.0, 140.0, false),
    ] {
        assert_eq!(follows(&one, &at(from_s, to_s)), own, "{from_s} to {to_s}");
    }
}

/// A sound locked on to at a rate no watch is then read at is read at it
/// once, not for each of its minutes (Vernon 412 on #3780).
#[test]
fn a_run_no_watch_is_named_in_is_read_once() {
    let mut x = weaker(25_200, 111.0, 20.0, 1);
    x.extend(weaker(28_800, 101.0, 16.0, 11));
    x.extend(stand(58.0));
    x.extend(weaker(21_600, 35.0, 4.0, 21));
    let (found, given) = heard_and_given(&x, 194.0);
    finds(&found, &[(28_800, 111.0, 212.0)]);
    assert!(given < 3.6, "given {given} times");
}

/// A take read alone at a set rate is listened to for another over its
/// first 60 s alone, so a long one is not read again whole: a watch put on
/// after them is not named (Vernon 407 on #3725).
#[test]
fn a_watch_first_heard_after_60_s_is_not_the_rate_named() {
    let mut sound = stand(60.0);
    sound.extend(watch(28_800, 60.0, B, 2));
    let file = std::env::temp_dir().join(format!("tg-after-60-{}.wav", std::process::id()));
    let audio = crate::audio::Audio {
        sample_rate: FS,
        samples: sound,
    };
    crate::audio::write_wav(&file, &audio).unwrap();
    let mut stream = StreamConfig::default();
    stream.analysis.bph = Some(18_000);
    let files = [file.clone()];
    let named = |from| crate::take::heard_at_other_rate(&files, (from, 120.0), &[], &stream);
    assert_eq!(named(60.0), Some(28_800), "from where it is put on");
    assert_eq!(named(0.0), None, "from the take's start");
    let _ = std::fs::remove_file(file);
}

/// A second watch of another sound than [`watch`]'s: its unlock is loud, and
/// its drop deep and long.
fn another_watch(bph: u32, seconds: f64) -> Vec<f32> {
    let sound = |gain, freq_hz, decay_s| crate::synth::Sound {
        gain,
        freq_hz,
        decay_s,
    };
    let cfg = SynthConfig {
        sample_rate: FS,
        bph,
        duration_s: seconds,
        rate_s_per_day: B.0,
        beat_error_ms: 0.8,
        snr_db: 20.0,
        seed: 2,
        sounds: [
            sound(1.0, 2600.0, 0.0012),
            sound(0.5, 7400.0, 0.0002),
            sound(0.9, 2100.0, 0.0015),
        ],
        ..Default::default()
    };
    generate(&cfg, |_| B.1, |_| 0.0).samples
}

/// Read at the second watch's rate, a file is read as that watch's own cut
/// is: on the sound of its own beats, not of the first watch's (Norm 268 on
/// #3702). A saved take and `analyze` each.
#[test]
fn the_second_watch_is_read_on_its_own_sound() {
    let b = 21_600;
    let own = another_watch(b, 60.0);
    let (_, alone) = read("own-alone", own.clone(), Some(b), &[]);
    let cfg = AnalysisConfig {
        bph: Some(b),
        ..Default::default()
    };
    let summary = |samples| {
        let audio = crate::audio::Audio {
            sample_rate: FS,
            samples,
        };
        crate::analysis::analyze(&audio, &cfg).summary
    };
    let near = |what: &str, got: [Option<f64>; 3], want: [Option<f64>; 3]| {
        for ((got, want), by) in got.into_iter().zip(want).zip([0.1, 0.05, 3.0]) {
            let (got, want) = (got.expect(what), want.expect(what));
            assert!((got - want).abs() < by, "{what}: {got} against {want}");
        }
    };
    let of_take = |m: &Measurement| [m.rate_s_per_day, m.beat_error_ms, m.amplitude_deg];
    let of_file = |s: &crate::analysis::Summary| {
        let fit = s.overall.and_then(|f| f.beat_error_ms);
        [s.rate_s_per_day, fit, s.amplitude_deg]
    };
    let file_alone = summary(own.clone());
    for stand_s in [0.0, 20.0] {
        let mut x = watch(28_800, A_TO, A, 1);
        x.extend(stand(stand_s));
        x.extend(&own);
        let (log, m) = read("own-sound", x.clone(), Some(b), &[]);
        near("a take", of_take(&m), of_take(&alone));
        // On the take's own time, all of it.
        let first = log.beats.first().unwrap().time;
        assert!((first - A_TO - stand_s).abs() < 0.5, "{first}");
        assert!((log.duration_s - x.len() as f64 / f64::from(FS)).abs() < 1e-9);
        near("a file", of_file(&summary(x)), of_file(&file_alone));
    }
}

/// The noise between another watch and the take's own is told as left out
/// with its seconds, not as beats the own one missed (Vernon 412 on #4217): on
/// a saved take, on `analyze`, and with noise before the other one too.
#[test]
fn noise_between_two_watches_is_no_beats_missed() {
    let own = another_watch(21_600, 60.0);
    let cfg = AnalysisConfig {
        bph: Some(21_600),
        ..Default::default()
    };
    for (before_s, between_s) in [(0.0, 0.0), (0.0, 10.0), (0.0, 40.0), (15.0, 10.0)] {
        let mut x = stand(before_s);
        x.extend(watch(28_800, A_TO, A, 1));
        x.extend(stand(between_s));
        x.extend(&own);
        let (_, take) = read("noise-between", x.clone(), Some(21_600), &[]);
        let audio = crate::audio::Audio {
            sample_rate: FS,
            samples: x,
        };
        let file = crate::analysis::analyze(&audio, &cfg).summary;
        // Nor does the other's part lower its share of beats kept, against a
        // read of its own 60 s that kept four in five.
        let mut fewer = file.clone();
        fewer.caveats.clear();
        fewer.duration_s = 60.0;
        let kept = &mut fewer.overall.as_mut().unwrap().beats_used;
        *kept = *kept * 4 / 5;
        assert!(crate::analysis::reads_better(&file, &fewer));
        for (what, caveats) in [("take", take.caveats), ("file", file.caveats)] {
            let left = caveats.iter().find_map(|c| match *c {
                Caveat::LeadLeftOut { seconds } => Some(seconds),
                _ => None,
            });
            let noise_s = before_s + between_s;
            let near = left.map_or(noise_s == 0.0, |s| (s - noise_s).abs() < 1.0);
            assert!(near, "{what}, {noise_s} s: {caveats:?}");
            let missed = |c: &Caveat| matches!(c, Caveat::BeatsMissing { .. });
            assert!(!caveats.iter().any(missed), "{what}: {caveats:?}");
        }
    }
}

/// Quiet before the first beat is a lead only where another watch was heard in
/// it, inside the stretch read, and a second or more is left after that one
/// (Vernon 412 on #4217).
#[test]
fn quiet_before_the_first_beat_is_a_lead_only_after_another_watch() {
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(21_600);
    let mut log = stream::analyze_samples(&another_watch(21_600, 60.0), FS, &cfg);
    log.beats.retain(|b| b.time > 20.0);
    let first_s = log.beats[0].time;
    let mut lead = |other: Option<(f64, f64)>, from_s: f64| {
        let named = |(from_s, to_s)| OtherRate {
            bph: 28_800,
            from_s,
            to_s,
        };
        log.other_rates = other.map(named).into_iter().collect();
        let held = spans(&log.other_rates);
        crate::session::lead_s(&log, None, &[], &held, from_s, log.duration_s)
    };
    assert_eq!(lead(Some((5.0, 10.0)), 0.0), Some(first_s));
    assert_eq!(lead(None, 0.0), None);
    assert_eq!(lead(Some((5.0, 10.0)), 12.0), None);
    assert_eq!(lead(Some((50.0, 55.0)), 0.0), None);
    assert_eq!(lead(Some((0.0, first_s - 0.5)), 0.0), None);
}

/// A few beats at the take's rate found after another watch are no watch's
/// start, and the seconds before them no lead of noise (Felix 91 on #4217).
#[test]
fn a_few_beats_after_another_watch_make_no_lead() {
    let mut x = watch(28_800, A_TO, A, 1);
    x.extend(stand(20.0));
    x.extend(another_watch(21_600, 60.0));
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(21_600);
    let mut log = stream::analyze_samples(&x, FS, &cfg);
    let feed: Feed = &|s, t| feed_held(&x, s, t);
    find_and_leave_out(&mut log, &cfg, feed, &read_from(&x)).unwrap();
    let from_s = log.beats[0].time;
    let lead = |log: &BeatLog| crate::session::lead_s(log, None, &[], &[], 0.0, log.duration_s);
    assert_eq!(lead(&log), Some(from_s));
    // What a mask leaves of them is all that counts (Vernon 412).
    let masked = [(from_s + 3.0, from_s + 55.0)];
    let left = crate::session::lead_s(&log, None, &[], &masked, 0.0, log.duration_s);
    assert_eq!(left, None);
    log.beats.retain(|b| b.time < from_s + 3.0);
    assert_eq!(lead(&log), None);
}

/// After two other watches, the take's own is read from past the end of the
/// last of them (Vernon 412 on #4217).
#[test]
fn a_third_watch_is_read_from_past_the_second() {
    let own = 21_600;
    for tail_s in [20.0, 20.2, 20.3, 20.4] {
        let mut x = watch(28_800, 25.0, A, 1);
        x.extend(watch(25_200, tail_s, A, 3));
        x.extend(another_watch(own, 60.0));
        let mut cfg = StreamConfig::default();
        cfg.analysis.bph = Some(own);
        let mut log = stream::analyze_samples(&x, FS, &cfg);
        let feed: Feed = &|s, t| feed_held(&x, s, t);
        let from_s = std::cell::Cell::new(0.0);
        let read = |from: usize, cfg: &StreamConfig| {
            from_s.set(from as f64 / f64::from(FS));
            read_from(&x)(from, cfg)
        };
        find_and_leave_out(&mut log, &cfg, feed, &read).unwrap();
        let ends: Vec<f64> = log.other_rates.iter().map(|o| o.to_s).collect();
        assert_eq!(ends.len(), 2, "{ends:?}");
        assert!(from_s.get() >= ends[1], "{} {ends:?}", from_s.get());
    }
}

/// The log of the second read is on the take's own time in every field
/// (Vernon 412 on #4217).
#[test]
fn every_time_of_the_second_read_is_the_takes_own() {
    let b = 21_600;
    let mut x = watch(28_800, A_TO, A, 1);
    x.extend(stand(20.0));
    x.extend(another_watch(b, 60.0));
    // A clipped stretch of each watch, a step in the second's beats.
    let at = |s: f64| (s * f64::from(FS)) as usize;
    for r in [at(10.0)..at(12.0), at(90.0)..at(92.0)] {
        x[r].iter_mut()
            .for_each(|v| *v = (*v * 40.0).clamp(-1.0, 1.0));
    }
    x.drain(at(100.0)..at(100.07));
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(b);
    let plain = stream::analyze_samples(&x, FS, &cfg);
    let mut log = plain.clone();
    let feed: Feed = &|s, t| feed_held(&x, s, t);
    find_and_leave_out(&mut log, &cfg, feed, &read_from(&x)).unwrap();
    assert_eq!(log.other_rates.len(), 1);
    assert_eq!(log.sound_answers.len(), plain.sound_answers.len());
    let jumps = &log.jumps;
    assert!(jumps.iter().any(|j| (j - 100.0).abs() < 5.0), "{jumps:?}");
    let clipped = &log.clipped_beats;
    assert!(!clipped.is_empty() && clipped.iter().all(|t| (89.0..93.0).contains(t)));
    assert!(log.amplitude_windows.iter().all(|w| w.start_s > 60.0));
    assert!(log.sided.iter().chain(&log.by_count).all(|&t| t > 60.0));
    assert!(log.snippets.iter().all(|s| s.0 > 60.0));
    assert_eq!(log.clipped_samples, plain.clipped_samples);
    let last = |l: &BeatLog| l.beats.last().unwrap().time;
    assert!((last(&log) - last(&plain)).abs() < 0.3);
}

/// A take whose own watch is on first is read once: another put on between
/// is left out, and nothing of its own is read again.
#[test]
fn a_take_of_the_first_watch_is_not_read_again() {
    let mut x = swapped((28_800, 21_600), 40.0);
    x.extend(watch(28_800, 45.0, A, 3));
    let cfg = StreamConfig::default();
    let mut log = stream::analyze_samples(&x, FS, &cfg);
    let feed: Feed = &|s, t| feed_held(&x, s, t);
    find_and_leave_out(&mut log, &cfg, feed, &|_, _| panic!("read again")).unwrap();
    assert_eq!(log.other_rates.len(), 1, "{:?}", log.other_rates);
}

/// A lead of noise after another watch counts its own seconds, not that
/// watch's, which is named by itself (#3702).
#[test]
fn a_lead_after_another_watch_counts_its_noise_alone() {
    let rms = crate::synth::noise_rms(20.0) * crate::synth::SCALE;
    let mut rng = crate::synth::Rng::new(5);
    let n = 60 * FS as usize;
    let mut x: Vec<f32> = (0..n).map(|_| (rms * rng.normal()) as f32).collect();
    x.extend(watch(28_800, 60.0, B, 2));
    let mut log = stream::analyze_samples(&x, FS, &StreamConfig::default());
    let read = |log: &BeatLog| {
        crate::session::measure_from_lead(log, None, &[], &[], (0.0, 120.0), &[], 0.0)
    };
    let lead = |m: &Measurement| {
        let of = |c: &Caveat| match *c {
            Caveat::LeadLeftOut { seconds } => Some(seconds),
            _ => None,
        };
        m.caveats.iter().find_map(of).expect("the noise named")
    };
    let all = lead(&read(&log));
    assert!((55.0..70.0).contains(&all), "{all}");
    let other = OtherRate {
        bph: 21_600,
        from_s: 0.0,
        to_s: 30.0,
    };
    leave_out(&mut log, vec![other]);
    let m = read(&log);
    assert!((lead(&m) - (all - 30.0)).abs() < 1e-9, "{:?}", m.caveats);
    assert_eq!(named(&m), [(21_600, 0.0, 30.0)]);
}

/// A watch put on for less time than the one after it is named too: Auto
/// locks on to the longer one first (Norm 268 on #4151). Felix 89's rows,
/// and one at real watches' rates.
#[test]
fn a_shorter_watch_before_a_longer_one_is_named() {
    for on in [
        &[(21_600, 12.0), (25_200, 30.0)][..],
        &[(18_000, 14.0), (36_000, 14.0)],
        &[(18_000, 20.0), (36_000, 20.0)],
        &[(21_600, 20.0), (18_000, 20.0), (36_000, 20.0)],
    ] {
        let mut x = watch(28_800, 58.0, A, 1);
        let mut named = Vec::new();
        for (&(bph, s), seed) in on.iter().zip(2..) {
            let from = x.len() as f64 / f64::from(FS);
            x.extend(watch(bph, s, B, seed));
            named.push((bph, from, from + s));
        }
        x.extend(watch(28_800, 56.0, A, 9));
        finds(&heard(&x).other_rates, &named);
    }
}

/// A watch that fades is named once: as the corpus's Reverso was found, fading
/// over 43 s between two turns of the Peacock.
#[test]
fn a_second_watch_that_fades_is_named_once() {
    let other = |(bph, from_s, to_s)| OtherRate { bph, from_s, to_s };
    let joined = |found: &[(u32, f64, f64)]| {
        let mut out: Vec<OtherRate> = found.iter().copied().map(other).collect();
        join_turns(&mut out, crate::live::LiveConfig::default().update_s);
        out.iter()
            .map(|o| (o.bph, o.from_s, o.to_s))
            .collect::<Vec<_>>()
    };
    let faded = [(21_600, 60.1, 70.3), (21_600, 70.4, 99.8)];
    assert_eq!(joined(&faded), [(21_600, 60.1, 99.8)]);
    // Put on twice, or two watches, they are two.
    let twice = [(21_600, 60.1, 70.3), (21_600, 82.3, 99.8)];
    assert_eq!(joined(&twice), twice);
    let two = [(21_600, 60.1, 70.3), (25_200, 70.4, 99.8)];
    assert_eq!(joined(&two), two);
}
