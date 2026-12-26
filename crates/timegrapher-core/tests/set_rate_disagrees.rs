//! A set beat rate said to disagree with the watch (Norm 73 and Norm 84
//! on #2326): `set_rate::disagrees_with`, the one rule. A set rate disagrees
//! where the rate guessed from the sound is neither standard rate beside
//! it (the guess is named), or where the rate read at it is beyond
//! `beats::STANDARD_REACH_S_PER_DAY` (the beat rate heard is named, to a
//! whole bph). A typed rate the watch beats at no longer disagrees.
//! Nothing is said where no watch is heard. `analyze` and live agree.

use timegrapher_core::analysis::{analyze, AnalysisConfig, Summary};
use timegrapher_core::audio::Audio;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::measure::{no_watch_reason_in, Caveat, NoWatchReason};
use timegrapher_core::set_rate::{disagrees_with, neighbours};
use timegrapher_core::synth::{generate, SynthConfig};

/// A synthetic balance beating `bph` at 280° for 40 s, seed 1, gaining
/// `rate` s/d on it: Norm 73's sound.
fn watch(bph: u32, rate: f64) -> Audio {
    let cfg = SynthConfig {
        bph,
        rate_s_per_day: rate,
        duration_s: 40.0,
        seed: 1,
        ..Default::default()
    };
    generate(&cfg, |_| 280.0, |_| 0.0)
}

fn at(audio: &Audio, bph: u32) -> Summary {
    let cfg = AnalysisConfig {
        bph: Some(bph),
        ..Default::default()
    };
    analyze(audio, &cfg).summary
}

/// The rate named by the caveat `set_rate_disagrees`, if it is given.
fn named(caveats: &[Caveat]) -> Option<u32> {
    caveats.iter().find_map(|c| match c {
        Caveat::SetRateDisagrees { heard } => Some(*heard),
        _ => None,
    })
}

/// Every row of Norm 73's table (#2326 issuecomment-7263990951) bar the
/// 20,000 blind spot: sound bph, its rate s/d, the rate set, the rate
/// named (none where the set rate agrees), and the s/d read at the set
/// rate, which stays (Norm 73, point 4), or none where the watch's beats
/// skip places of the rate set: a watch beating at another rate, named
/// with no figure (Norm 142 on #2904: 3:4, 5:3 and 5:6).
/// A row: sound bph, its rate s/d, the rate set, the rate named, the s/d
/// read at the set rate.
type Row = (u32, f64, u32, Option<u32>, Option<f64>);

const ROWS: [Row; 12] = [
    (17_570, 0.0, 17_570, None, Some(0.0)),
    (17_600, 0.0, 17_600, None, Some(0.0)),
    (19_000, 0.0, 19_000, None, Some(0.0)),
    (17_570, 0.0, 18_000, Some(17_570), Some(-2_064.0)),
    (18_000, 0.0, 17_570, Some(18_000), Some(2_114.5)),
    (21_600, 0.0, 21_000, Some(21_600), Some(2_468.6)),
    (17_280, 0.0, 17_570, Some(17_280), Some(-1_426.1)),
    (28_800, 0.0, 17_570, Some(28_800), None),
    (21_600, 0.0, 28_800, Some(21_600), None),
    (21_600, 0.0, 18_000, Some(21_600), None),
    (28_800, -2_174.0, 28_800, Some(28_075), Some(-2_174.0)),
    (21_600, 300.0, 21_600, None, Some(300.0)),
];

#[test]
fn every_row_of_the_ruling() {
    let wrong: Vec<String> = ROWS
        .iter()
        .filter_map(|&(sound, rate, set, want, read)| {
            let s = at(&watch(sound, rate), set);
            let got = (s.bph_heard, named(&s.caveats));
            let r = s.rate_s_per_day;
            let off = match (r, read) {
                (Some(r), Some(read)) => (r - read).abs() > 0.06,
                (r, read) => r.is_some() != read.is_some(),
            };
            (got != (want, want) || off).then(|| {
                format!("{sound} at {rate} set {set}: {got:?} {r:?} for {want:?} {read:?}")
            })
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The known blind spot (Norm 16, point 4): 21,600 typed as 20,000 is
/// inside the gap between its neighbours, so the guess is one of them,
/// and no watch is heard there. It reads no regular beat, no figure and
/// no `set_rate_disagrees`.
#[test]
fn a_watch_typed_inside_the_gap_reads_no_watch_only() {
    let s = at(&watch(21_600, 0.0), 20_000);
    assert!(!s.watch_heard, "{:?}", s.caveats);
    assert_eq!(s.rate_s_per_day, None);
    assert_eq!((s.bph_heard, named(&s.caveats)), (None, None));
    assert!(s
        .caveats
        .iter()
        .any(|c| matches!(c, Caveat::NoWatch { .. })));
}

/// The rule for a reader with a guess, whose beats hold every place.
fn disagrees(
    set: Option<u32>,
    verdict: (bool, bool),
    guessed: u32,
    lock_rate: Option<f64>,
    measured_bph: Option<f64>,
) -> Option<u32> {
    disagrees_with(set, verdict, true, Some(guessed), lock_rate, measured_bph)
}

/// A guess that is the standard rate on either side of a typed one is not
/// named, whether or not the beats hold every place: it is only the nearest
/// the guess could be (#3602).
#[test]
fn a_guess_beside_a_typed_rate_is_not_named() {
    for guess in [17_280, 18_000] {
        for every_place in [true, false] {
            assert_eq!(
                disagrees_with(
                    Some(17_570),
                    (true, false),
                    every_place,
                    Some(guess),
                    None,
                    None
                ),
                None,
                "guessed {guess}, every place {every_place}"
            );
        }
    }
}

/// The rule alone: the neighbours of a set rate, a standard rate its own;
/// a guess beside a typed rate agrees; the reach is 1000 s/d, inclusive;
/// nothing on Auto or with no watch heard.
#[test]
fn the_rule() {
    assert_eq!(neighbours(18_000), (Some(18_000), Some(18_000)));
    assert_eq!(neighbours(17_570), (Some(17_280), Some(18_000)));
    assert_eq!(neighbours(11_000), (None, Some(12_000)));
    assert_eq!(neighbours(80_000), (Some(72_000), None));
    let m = Some(17_570.4);
    for guess in [17_280, 18_000] {
        assert_eq!(
            disagrees(Some(17_570), (true, false), guess, Some(0.0), m),
            None
        );
    }
    assert_eq!(
        disagrees(Some(17_570), (true, false), 21_600, Some(0.0), m),
        None
    );
    // Beats on every place of the set rate's, in reach, rule out a guess
    // that could not fall so. One beating a whole number of times to each
    // oscillation of the set rate could, and stands (Norm 262 on #3464); so
    // does any guess where the beats skip places or are too few to tell.
    for (set, guess, every_place, want) in [
        (28_800, 21_600, true, None),
        (28_800, 14_400, true, Some(14_400)),
        (14_400, 21_600, true, Some(21_600)),
        (28_800, 72_000, true, Some(72_000)),
        (21_600, 28_800, true, None),
        (14_400, 28_800, true, Some(28_800)),
        (14_390, 28_800, true, Some(28_800)),
        (28_800, 21_600, false, Some(21_600)),
    ] {
        assert_eq!(
            disagrees_with(
                Some(set),
                (true, false),
                every_place,
                Some(guess),
                Some(0.0),
                None
            ),
            want,
            "set {set}, guessed {guess}, every place {every_place}"
        );
    }
    // (b) before (a) where the beats hold every place: the rate measured,
    // not the guess (Norm 142 on #2904, amending Norm 73; #2918).
    assert_eq!(
        disagrees(Some(18_000), (true, false), 17_280, Some(-2_064.0), m),
        Some(17_570)
    );
    assert_eq!(
        disagrees(Some(18_000), (true, false), 18_000, Some(-2_064.0), m),
        Some(17_570)
    );
    assert_eq!(
        disagrees(Some(18_000), (true, false), 18_000, Some(-1_000.0), m),
        None
    );
    assert_eq!(
        disagrees(Some(18_000), (true, false), 18_000, Some(1_000.1), m),
        Some(17_570)
    );
    assert_eq!(
        disagrees(Some(18_000), (true, false), 18_000, None, m),
        None
    );
    assert_eq!(
        disagrees(None, (true, false), 21_600, Some(-2_064.0), m),
        None
    );
    assert_eq!(
        disagrees(Some(18_000), (false, false), 21_600, Some(-2_064.0), m),
        None
    );
    assert_eq!(
        disagrees(Some(18_000), (true, true), 21_600, Some(-2_064.0), m),
        None
    );
}

/// A live analyzer at the rate set `set`, fed `audio` in 0.1 s blocks
/// up to `secs`.
fn live_to(audio: &Audio, set: u32, secs: f64) -> LiveAnalyzer {
    let mut l = LiveAnalyzer::new(
        audio.sample_rate,
        LiveConfig {
            analysis: AnalysisConfig {
                bph: Some(set),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let n = ((secs * f64::from(audio.sample_rate)) as usize).min(audio.samples.len());
    for c in audio.samples[..n].chunks(4800) {
        l.push(c);
    }
    l
}

/// `audio`'s first `secs`.
fn first(audio: &Audio, secs: f64) -> Audio {
    let n = (secs * f64::from(audio.sample_rate)) as usize;
    Audio {
        samples: audio.samples[..n].to_vec(),
        sample_rate: audio.sample_rate,
    }
}

/// Nothing is named while the verdict waits, under 10 s of sound
/// (`measure::awaiting_verdict`), and the same rate is named once it is
/// judged, by `analyze` and live alike (Vernon 147 on #2699): at 5 s
/// and at 12 s, for both of the cases that are new.
#[test]
fn nothing_is_named_before_the_verdict() {
    for (sound, rate, set, want) in [
        (17_570, 0.0, 18_000, 17_570),
        (28_800, -2_174.0, 28_800, 28_075),
    ] {
        let audio = watch(sound, rate);
        for (secs, named_then) in [(5.0, None), (12.0, Some(want))] {
            let at_s = format!("{sound} at {rate} set {set}, {secs} s");
            let s = at(&first(&audio, secs), set);
            assert_eq!(
                (s.bph_heard, named(&s.caveats)),
                (named_then, named_then),
                "analyze, {at_s}"
            );
            let r = live_to(&audio, set, secs).reading(10.0);
            assert_eq!(
                named(&r.caveats),
                named_then,
                "live, {at_s}: {:?}",
                r.caveats
            );
        }
    }
}

/// A lock that heard a watch names nothing in a reading whose own
/// verdict hears none: 17,570 set to 18,000 for 20 s, then 20 s of
/// noise. The last 10 s hear no watch, though the lock is out of reach.
#[test]
fn live_names_nothing_where_its_reading_hears_no_watch() {
    let mut audio = watch(17_570, 0.0);
    let fs = audio.sample_rate as usize;
    let rms =
        (audio.samples[..20 * fs].iter().map(|v| v * v).sum::<f32>() / (20 * fs) as f32).sqrt();
    let mut x: u64 = 12_345;
    for s in &mut audio.samples[20 * fs..] {
        x = x
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *s = 1.5 * rms * ((x >> 33) as f32 / (1u64 << 31) as f32 - 0.5);
    }
    let l = live_to(&audio, 18_000, 40.0);
    let r = l.reading(10.0);
    assert!(!r.watch_heard, "{:?}", r.caveats);
    assert_eq!(named(&r.caveats), None, "{:?}", r.caveats);
}

/// Live judges the set rate as `analyze` does, once per lock: 17,570 set
/// to 18,000 names 17570 over the whole take and over its last 10 s, and
/// 17,570 typed as 17,570 names nothing.
#[test]
fn live_agrees_with_analyze() {
    let audio = watch(17_570, 0.0);
    for (set, want) in [(18_000, Some(17_570)), (17_570, None)] {
        assert_eq!(named(&at(&audio, set).caveats), want, "analyze, set {set}");
        let mut l = LiveAnalyzer::new(
            audio.sample_rate,
            LiveConfig {
                analysis: AnalysisConfig {
                    bph: Some(set),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        for c in audio.samples.chunks(4800) {
            l.push(c);
        }
        for average_s in [40.0, 10.0] {
            let r = l.reading(average_s);
            assert!(r.watch_heard, "set {set}, {average_s} s: {:?}", r.caveats);
            assert_eq!(named(&r.caveats), want, "live, set {set}, {average_s} s");
        }
    }
}

/// On Auto no rate is set, so nothing disagrees with one, however far
/// the watch reads from every standard rate: 28,800 at −2174 s/d on Auto
/// is read off standard (`off_standard_rate`) and carries no
/// `set_rate_disagrees` and no `bph_heard` (Vernon 147, M5).
#[test]
fn auto_off_standard_names_no_set_rate() {
    let audio = watch(28_800, -2_174.0);
    let s = analyze(&audio, &AnalysisConfig::default()).summary;
    assert!(
        timegrapher_core::measure::off_standard(&s.caveats).is_some(),
        "{:?}",
        s.caveats
    );
    assert_eq!((s.bph_heard, named(&s.caveats)), (None, None));
}

/// Live guesses the rate once, from the few seconds it locks on in. With
/// another watch's sound over a 28,800 watch's in them alone, as a hand or a
/// stand's turn can leave there, the guess is wrong; the beats after it fall
/// on every place of the 28,800 set, so nothing else is named.
#[test]
fn a_wrong_guess_at_the_lock_is_not_named() {
    let mut audio = watch(28_800, 0.0);
    let cfg = SynthConfig {
        bph: 21_600,
        duration_s: 3.0,
        seed: 2,
        ..Default::default()
    };
    let other = generate(&cfg, |_| 280.0, |_| 0.0);
    let n = 3 * audio.sample_rate as usize;
    for (a, b) in audio.samples[..n].iter_mut().zip(&other.samples) {
        *a += 3.0 * b;
    }
    for secs in [12.0, 40.0] {
        let r = live_to(&audio, 28_800, secs).reading(10.0);
        assert!(r.watch_heard, "{secs} s: {:?}", r.caveats);
        assert_eq!(named(&r.caveats), None, "{secs} s: {:?}", r.caveats);
    }
}

/// A rate set wrong is still named where the watch's beats, or noise
/// beside them, fill every place of it, through `analyze`: 21,600 beats 3
/// times to each oscillation of 14,400 (Norm 262 on #3464), and 18,000 once
/// to each of 36,000, noise filling the side it leaves empty (Vernon 415).
/// The first comes a third of a beat early and late in turn, so no watch is
/// heard at 14,400 (Norm 263 on #4345).
#[test]
fn a_rate_set_wrong_is_named_though_every_place_is_filled() {
    let sets = [(21_600, 14_400, 30.0, false), (18_000, 36_000, 13.0, true)];
    for (bph, set, snr_db, heard) in sets {
        let cfg = SynthConfig {
            bph,
            snr_db,
            duration_s: 30.0,
            seed: 1,
            ..Default::default()
        };
        let s = at(&generate(&cfg, |_| 280.0, |_| 0.0), set);
        assert_eq!(s.watch_heard, heard, "{bph} set {set}: {:?}", s.caveats);
        let why = (!heard).then_some(NoWatchReason::SkipsPlaces);
        assert_eq!(no_watch_reason_in(&s.caveats), why, "{bph} set {set}");
        if !heard {
            assert_eq!(s.rate_s_per_day, None, "{bph} set {set}");
        }
        assert_eq!(s.bph_heard, Some(bph), "{bph} set {set}: {:?}", s.caveats);
    }
}
