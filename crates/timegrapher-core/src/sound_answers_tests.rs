//! The answers a take's beats give as they are heard (#3528).

use super::*;
use crate::live::{LiveAnalyzer, LiveConfig, TrendReading};
use crate::stream::{analyze_samples, BeatLog, StreamConfig};
use crate::synth::{generate, SynthConfig};

const FS: u32 = 48_000;

fn watch(bph: u32, snr_db: f64, secs: f64, rate: f64, seed: u64) -> Vec<f32> {
    let c = SynthConfig {
        bph,
        duration_s: secs,
        snr_db,
        seed,
        rate_s_per_day: rate,
        ..Default::default()
    };
    generate(&c, |_| 280.0, |_| 0.0).samples
}

fn opened(s: &[f32]) -> LiveAnalyzer {
    let log = analyze_samples(s, FS, &StreamConfig::default());
    LiveAnalyzer::from_log(log, LiveConfig::default())
}

fn heard(s: &[f32], at: usize) -> (LiveAnalyzer, Vec<TrendReading>) {
    let mut live = LiveAnalyzer::new(FS, LiveConfig::default());
    let mut early = Vec::new();
    for (k, c) in s.chunks(FS as usize / 10).enumerate() {
        live.push(c);
        if k + 1 == at {
            early = live.trend(10.0);
        }
    }
    (live, early)
}

/// A log whose beats, `off` of a beat either side, are put on a near-even
/// grid at their own pace, so that only its sound can say no watch; its
/// answers given again on the beats as moved.
fn evened(samples: &[f32], off: f64) -> BeatLog {
    let mut log = analyze_samples(samples, FS, &StreamConfig::default());
    let (first, last) = (log.beats[0], log.beats[log.beats.len() - 1]);
    let beat = (last.time - first.time) / (last.index - first.index) as f64;
    let mut moved = std::collections::HashMap::new();
    for b in &mut log.beats {
        let k = b.index - first.index;
        let even = first.time + k as f64 * beat;
        let t = even + off * beat * ((k * 7919).rem_euclid(13) as f64 / 6.0 - 1.0);
        moved.insert(b.time.to_bits(), (t, b.index.rem_euclid(2) == 0));
        b.time = t;
    }
    let mut a = SoundAnswers::default();
    for s in &mut log.snippets {
        let (t, even) = moved[&s.0.to_bits()];
        s.0 = t;
        a.push(t, even, &s.1);
    }
    let how = Asked {
        fs: FS as f64,
        bph: log.bph,
        part_s: crate::session::window_part_s(&log.amplitude_windows),
        cfg: &AmplitudeConfig::default(),
    };
    let mut out = SoundAnswers::default();
    for w in std::mem::take(&mut a.windows) {
        out.settle(w.0 - 1e-9, &log.beats, how);
        out.push(w.0, w.1, &w.2);
    }
    out.settle(log.duration_s, &log.beats, how);
    log.sound_answers = out.into_answers();
    // As where listening locked on: at a guess, beats this uneven are no
    // watch whatever their sound says (#3894).
    log.rate_guessed = false;
    log
}

/// `log` with its sample of beat sound as a longer take thins it: one
/// Tick and one Tock each `gap_s`.
fn thinned(mut log: BeatLog, gap_s: f64) -> BeatLog {
    let mut seen = std::collections::HashSet::new();
    let side: std::collections::HashMap<u64, bool> = (log.beats.iter())
        .map(|b| (b.time.to_bits(), b.index.rem_euclid(2) == 0))
        .collect();
    log.snippets
        .retain(|s| seen.insert(((s.0 / gap_s) as i64, side[&s.0.to_bits()])));
    log
}

fn live_of(log: BeatLog) -> LiveAnalyzer {
    LiveAnalyzer::from_log(log, LiveConfig::default())
}

fn bare(mut log: BeatLog) -> BeatLog {
    log.sound_answers.clear();
    log
}

/// How many of the readings at Average Over 10 s from 20 to 39.5 s, each
/// half second, hear a watch in `log`.
fn heard_in(log: BeatLog) -> usize {
    let live = live_of(log);
    let hears = |k: &i32| live.reading_at(*k as f64 / 2.0, 10.0).watch_heard;
    (40..80).filter(hears).count()
}

/// Stand noise whose beats come almost evenly reads the same however long
/// the take has run since: its one sample of beat sound thins to a Tick
/// and a Tock each 8 s by 26 minutes, too few to say no watch, and from
/// there on such noise was heard as one (#3528).
#[test]
fn even_noise_is_no_watch_however_long_the_take() {
    let logs = crate::cores::on_every_core(&[1u64, 2, 3, 4], |&seed| {
        evened(&crate::edge_takes::silence(60.0, seed), 0.016)
    });
    let count = |f: &dyn Fn(BeatLog) -> BeatLog| -> usize {
        logs.iter().map(|l| heard_in(f(l.clone()))).sum()
    };
    let whole = count(&|l| l);
    assert!(whole < 60, "{whole} of 160 heard");
    assert_eq!(count(&|l| thinned(l, 8.0)), whole);
    let sample_alone = count(&|l| bare(thinned(l, 8.0)));
    assert!(sample_alone > 2 * whole, "{sample_alone} against {whole}");
}

/// Points read as a watch is heard keep their figures once the take has
/// run on: the first watch's, before 20 s of an empty stand, read the same
/// two minutes later (#3528). At 25,200 bph two of six seeds lost 4 and 6
/// points, across a jump live found in the beats.
#[test]
fn points_read_stay_read_as_the_take_grows() {
    crate::cores::on_every_core(&[3u64, 6], |&seed| {
        let mut s = watch(25_200, 12.0, 45.0, 43.0, seed);
        s.extend(crate::edge_takes::silence(20.0, seed));
        s.extend(watch(25_200, 12.0, 120.0, 5.0, seed + 100));
        let (live, early) = heard(&s, 650);
        let late = live.trend(10.0);
        let rated = |r: &TrendReading| r.t < 58.0 && r.rate_s_per_day.is_some();
        let lost: Vec<f64> = (early.iter().zip(&late))
            .filter(|(a, b)| rated(a) && b.rate_s_per_day.is_none())
            .map(|(a, _)| a.t)
            .collect();
        assert!(early.iter().filter(|r| rated(r)).count() > 20, "{seed}");
        assert_eq!(lost, Vec::<f64>::new(), "seed {seed}");
    });
}

/// Live and the file's reader answer alike from 10 s, before which no
/// verdict is given, and give each half second one answer; the file to its
/// end.
#[test]
fn live_and_the_file_answer_alike() {
    let s = watch(28_800, 14.0, 60.0, 5.0, 1);
    let (live, _) = heard(&s, 0);
    let file = opened(&s);
    let (a, b) = (live.sound_answers(), file.sound_answers());
    assert_eq!(b.len(), 121);
    assert!(a.len() > 110, "{}", a.len());
    assert_eq!(letters(&a[20..]), letters(&b[20..a.len()]));
    assert!(b[40..].iter().all(|x| *x == Answer::Watch));
}

/// No reading that starts after a break takes its answer from before it:
/// with every answer that heard some of it turned over, noise or watch,
/// each reads as it did (Norm 262's test on #3528).
#[test]
fn a_reading_after_a_break_takes_no_answer_from_before_it() {
    const BREAK_S: f64 = 60.0;
    let log = evened(&crate::edge_takes::silence(100.0, 1), 0.016);
    for before in [Answer::Watch, Answer::NoWatch] {
        let mut turned = log.clone();
        for (k, a) in turned.sound_answers.iter_mut().enumerate() {
            if back(at(k)) < BREAK_S {
                *a = before;
            }
        }
        let verdicts = |log: &BeatLog, breaks: Vec<f64>, average_s: f64| -> Vec<bool> {
            let mut live = live_of(log.clone());
            live.set_breaks(breaks);
            (142..=200)
                .map(|k| live.reading_at(k as f64 / 2.0, average_s).watch_heard)
                .collect()
        };
        for average_s in [10.0, 60.0] {
            assert_eq!(
                verdicts(&turned, vec![BREAK_S], average_s),
                verdicts(&log, vec![BREAK_S], average_s),
                "{before:?} over {average_s} s"
            );
        }
        // With no break the minute's readings do take them.
        if before == Answer::Watch {
            assert_ne!(
                verdicts(&turned, vec![], 60.0),
                verdicts(&log, vec![], 60.0)
            );
        }
    }
}

/// `log` with every answer whose look back holds sound from `a` to `b`
/// turned to a watch's.
fn turned_to_watch(log: &BeatLog, (a, b): (f64, f64)) -> BeatLog {
    let mut log = log.clone();
    for (k, x) in log.sound_answers.iter_mut().enumerate() {
        if back(at(k)) < b && at(k) >= a {
            *x = Answer::Watch;
        }
    }
    log
}

/// No reading while listening takes an answer that heard a masked stretch.
#[test]
fn a_live_reading_takes_no_answer_from_a_mask() {
    const MASK: (f64, f64) = (60.0, 62.0);
    let log = evened(&crate::edge_takes::silence(100.0, 1), 0.016);
    let verdicts = |log: &BeatLog, masked: &[(f64, f64)]| -> Vec<bool> {
        let mut live = live_of(log.clone());
        live.set_masked(masked);
        (146..=200)
            .map(|k| live.reading_at(k as f64 / 2.0, 10.0).watch_heard)
            .collect()
    };
    let turned = turned_to_watch(&log, MASK);
    assert_eq!(verdicts(&turned, &[MASK]), verdicts(&log, &[MASK]));
    assert_ne!(verdicts(&turned, &[]), verdicts(&log, &[]));
}

/// A saved take's reading after a break takes no answer from before it.
#[test]
fn a_saved_reading_after_a_break_takes_no_answer_from_before_it() {
    let log = evened(&crate::edge_takes::silence(100.0, 1), 0.016);
    let verdicts = |log: &BeatLog, breaks: &[crate::breaks::Break]| -> Vec<bool> {
        (142..=200)
            .map(|k| k as f64 / 2.0)
            .map(|t| crate::session::measure_masked(log, None, breaks, &[], t - 10.0, t))
            .map(|m| m.watch_heard)
            .collect()
    };
    let cut = [crate::breaks::Break {
        audio_s: 60.0,
        gap_s: 0.0,
    }];
    let turned = turned_to_watch(&log, (0.0, 60.0));
    assert_eq!(verdicts(&turned, &cut), verdicts(&log, &cut));
    assert_ne!(verdicts(&turned, &[]), verdicts(&log, &[]));
}

/// Sound read again from 40 s gives the answers a first read of it gives,
/// or none is known, where the sound before it is gone: here a watch's
/// sound to 40 s and noise after it, first read as a watch's throughout.
#[test]
fn sound_read_again_is_answered_as_a_first_read_or_not_known() {
    const AGAIN_S: f64 = 40.0;
    let log = evened(&crate::edge_takes::silence(100.0, 1), 0.016);
    let tick = analyze_samples(&watch(log.bph, 30.0, 10.0, 0.0, 1), FS, &Default::default());
    let tick = &tick.snippets[20].1;
    let side: std::collections::HashMap<u64, bool> = (log.beats.iter())
        .map(|b| (b.time.to_bits(), b.index.rem_euclid(2) == 0))
        .collect();
    let how = Asked {
        fs: FS as f64,
        bph: log.bph,
        part_s: crate::session::window_part_s(&log.amplitude_windows),
        cfg: &AmplitudeConfig::default(),
    };
    let read = |a: &mut SoundAnswers, from_s: f64, watch_to_s: f64| {
        for (t, w) in log.snippets.iter().filter(|s| s.0 >= from_s) {
            a.settle(t - 1e-9, &log.beats, how);
            let w = if *t < watch_to_s { tick } else { w };
            a.push(*t, side[&t.to_bits()], w);
        }
        a.settle(log.duration_s, &log.beats, how);
    };
    let (mut first, mut again) = (SoundAnswers::default(), SoundAnswers::default());
    read(&mut first, 0.0, AGAIN_S);
    read(&mut again, 0.0, f64::INFINITY);
    again.back_to(AGAIN_S);
    read(&mut again, AGAIN_S, AGAIN_S);
    let (first, again) = (first.into_answers(), again.into_answers());
    assert_eq!(first.len(), again.len());
    let whole = (0..).find(|&k| back(at(k)) >= AGAIN_S).unwrap();
    assert_eq!(letters(&again[whole..]), letters(&first[whole..]));
    assert!(again[whole..].contains(&Answer::NoWatch));
    let part = (AGAIN_S / ANSWER_EVERY_S) as usize..whole;
    for k in part.clone() {
        let a = again[k];
        assert!(a == Answer::NotKnown || a == first[k], "{} s", at(k));
    }
    assert!(first[part].contains(&Answer::Watch));
}

/// A lead of noise left out takes the answers that heard it with it.
#[test]
fn a_lead_left_out_takes_its_answers_with_it() {
    let mut log = analyze_samples(&watch(28_800, 14.0, 60.0, 5.0, 1), FS, &Default::default());
    log.keep_from(20.0);
    let known = |t: f64| log.sound_answers[(t / ANSWER_EVERY_S) as usize] == Answer::Watch;
    assert!(!known(15.0) && !known(30.0) && known(45.0));
}

/// The rule for which answers a look back takes (Norm 262 on #3528).
#[test]
fn which_answers_a_look_back_takes() {
    use Answer::{NoWatch as N, NotKnown as Q, Watch as Y};
    // A watch to 60 s, noise after.
    let answers: Vec<Answer> = (0..=240).map(|k| if k <= 120 { Y } else { N }).collect();
    let ask =
        |a: &[Answer], span, cuts: &[f64], masked: &[(f64, f64)]| verdict(a, span, cuts, masked);
    let short = |end: f64| (back(end), end);
    // A 10 s reading's: the newest at or before its end.
    assert_eq!(ask(&answers, short(60.4), &[], &[]), Some(true));
    assert_eq!(ask(&answers, short(60.5), &[], &[]), Some(false));
    // Not one whose look back crosses a break, or touches a mask.
    assert_eq!(ask(&answers, (61.0, 70.0), &[61.0], &[]), None);
    assert_eq!(ask(&answers, (61.0, 90.0), &[61.0], &[]), Some(false));
    assert_eq!(ask(&answers, short(70.0), &[], &[(62.0, 63.0)]), None);
    assert_eq!(
        ask(&answers, short(70.0), &[], &[(71.0, 72.0)]),
        Some(false)
    );
    // Nor, while listening, the newest from before a break the reading
    // starts after.
    assert_eq!(ask(&answers[..=120], (61.0, 62.0), &[61.0], &[]), None);
    // Not one that isn't known, nor one far behind the reading's end.
    let mut unknown = answers.clone();
    unknown[140] = Q;
    assert_eq!(ask(&unknown, short(70.0), &[], &[]), None);
    assert_eq!(ask(&answers, short(125.0), &[], &[]), Some(false));
    assert_eq!(ask(&answers, short(125.5), &[], &[]), None);
    assert_eq!(ask(&[], short(70.0), &[], &[]), None);
    // A longer one's: a watch where half of those wholly inside say so.
    // From 20 s, a look back of 20 s: the answers from 40 s on.
    let first = (0..).find(|&k| back(at(k)) >= 20.0).unwrap();
    let even = 120 + (120 - first + 1);
    assert_eq!(ask(&answers, (20.0, at(even)), &[], &[]), Some(true));
    assert_eq!(ask(&answers, (20.0, at(even + 1)), &[], &[]), Some(false));
}

/// Answers whose sound is let go go with it, by a lock's or by a mask, and
/// a new start has none.
#[test]
fn answers_go_with_their_sound() {
    let mut a = SoundAnswers::from_answers(vec![Answer::Watch; 200]);
    a.let_go(30.0, 40.0);
    let known = |t: f64| a.answers()[(t / ANSWER_EVERY_S) as usize] == Answer::Watch;
    assert!(known(29.5) && !known(30.0) && !known(45.0) && known(65.0));
    let mut log = analyze_samples(&watch(28_800, 14.0, 60.0, 5.0, 1), FS, &Default::default());
    assert_eq!(log.sound_answers[60], Answer::Watch);
    crate::session::mask_log(&mut log, &[(25.0, 35.0)]);
    assert_eq!(log.sound_answers[60], Answer::NotKnown);
    let (mut live, _) = heard(&watch(28_800, 14.0, 20.0, 5.0, 1), 0);
    assert!(!live.sound_answers().is_empty());
    live.restart();
    assert!(live.sound_answers().is_empty());
}

/// Where the timing alone tells, the sound isn't asked: with no beat's
/// window at all, a clean watch answers yes.
#[test]
fn the_sound_is_asked_only_where_the_timing_cant_say() {
    let answers = |log: &BeatLog| {
        let mut a = SoundAnswers::default();
        let how = Asked {
            fs: FS as f64,
            bph: log.bph,
            part_s: crate::session::window_part_s(&log.amplitude_windows),
            cfg: &AmplitudeConfig::default(),
        };
        a.settle(log.duration_s, &log.beats, how);
        a.into_answers()[60..].to_vec()
    };
    let read = |s: &[f32]| analyze_samples(s, FS, &StreamConfig::default());
    let noise = crate::edge_takes::silence(40.0, 1);
    let all = |log: &BeatLog, want| answers(log).iter().all(|a| *a == want);
    assert!(all(
        &read(&watch(28_800, 30.0, 40.0, 5.0, 1)),
        Answer::Watch
    ));
    assert!(all(&read(&noise), Answer::NotKnown));
    assert!(all(&evened(&noise, 0.016), Answer::NotKnown));
}

/// Answers kept as letters read back, and anything else is none.
#[test]
fn answers_read_back() {
    let all = [Answer::Watch, Answer::NoWatch, Answer::NotKnown];
    assert_eq!(letters(&all), b"yn?");
    assert_eq!(from_letters(b"yn?").as_deref(), Some(&all[..]));
    assert_eq!(from_letters(b"yn\n"), None);
}
