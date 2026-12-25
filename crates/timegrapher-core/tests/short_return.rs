//! A watch put back after a gap of noise is a watch arriving: live shows
//! no figures from the run after the gap until a 10 s window fits over
//! it, as the saved read reads it, and Finding the Beat meanwhile. Stopped,
//! the take reads as `analyze` does: where no run lasted a window, no
//! regular beat, as too short, not as scattered (Norm on #2257).

use timegrapher_core::analysis::{analyze, AnalysisConfig};
use timegrapher_core::audio::Audio;
use timegrapher_core::beats::Beat;
use timegrapher_core::breaks::Break;
use timegrapher_core::cores::on_every_core;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig, LiveReading, ARRIVING_PAUSE_S, AVERAGES};
use timegrapher_core::measure::{no_watch_reason_in, Caveat, NoWatchReason};
use timegrapher_core::session::{self, Measurement};
use timegrapher_core::stream::{analyze_samples, BeatLog, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

/// How long the gap of noise is, s.
const GAP_S: f64 = 20.0;

/// A uniform noise sample in -0.5..0.5 from the generator state `x`.
fn noise(x: &mut u64) -> f32 {
    *x = x
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*x >> 33) as f32 / (1u64 << 31) as f32 - 0.5
}

/// A synthetic balance beating 28,800 at 280° for `first` s, then
/// [`GAP_S`] of uniform noise peaking at 0.75 times the sound's RMS there
/// (its own RMS about 0.43 times the watch's, Walter 46), then the watch
/// again for `back` s.
fn put_back(first: f64, back: f64) -> Audio {
    put_back_after(first, GAP_S, back)
}

/// [`put_back`] after `gap` s of noise.
fn put_back_after(first: f64, gap: f64, back: f64) -> Audio {
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: first + gap + back,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let fs = audio.sample_rate as f64;
    let span = (first * fs) as usize..((first + gap) * fs) as usize;
    let n = span.len() as f32;
    let rms = (audio.samples[span.clone()]
        .iter()
        .map(|v| v * v)
        .sum::<f32>()
        / n)
        .sqrt();
    let mut x: u64 = 12_345;
    for s in &mut audio.samples[span] {
        *s = 1.5 * rms * noise(&mut x);
    }
    audio
}

/// `secs` of low noise, with clicks at no steady rate (one every 80 to
/// 240 ms) from `burst.0` for `burst.1` s.
fn stand_noise(secs: f64, burst: Option<(f64, f64)>) -> Audio {
    let sample_rate = 48_000;
    let fs = f64::from(sample_rate);
    let mut x: u64 = 777;
    let mut samples: Vec<f32> = (0..(secs * fs) as usize)
        .map(|_| 0.004 * noise(&mut x))
        .collect();
    if let Some((from, len)) = burst {
        let mut at = (from * fs) as usize;
        while at + 200 < ((from + len) * fs) as usize {
            for (i, v) in samples[at..at + 200].iter_mut().enumerate() {
                *v += 0.3 * (-(i as f32) / 40.0).exp() * if i % 2 == 0 { 1.0 } else { -1.0 };
            }
            at += ((0.08 + 0.16 * (f64::from(noise(&mut x)) + 0.5)) * fs) as usize;
        }
    }
    Audio {
        samples,
        sample_rate,
    }
}

fn set(bph: Option<u32>) -> AnalysisConfig {
    AnalysisConfig {
        bph,
        ..Default::default()
    }
}

/// Live fed `audio`, with each reading at every Average Over taken once
/// a second.
fn listen(audio: &Audio, bph: Option<u32>) -> (LiveAnalyzer, Vec<(f64, Vec<LiveReading>)>) {
    let cfg = LiveConfig {
        analysis: set(bph),
        ..Default::default()
    };
    let mut l = LiveAnalyzer::new(audio.sample_rate, cfg);
    let mut out = Vec::new();
    let mut next = 1.0;
    for c in audio.samples.chunks(4800) {
        l.push(c);
        let t = l.duration_s();
        if t >= next {
            next += 1.0;
            out.push((t, AVERAGES.iter().map(|&a| l.reading(a)).collect()));
        }
    }
    (l, out)
}

/// The take's whole reading, as the stopped take is read.
fn whole(audio: &Audio, bph: Option<u32>) -> Measurement {
    let log = saved_log(audio, bph);
    saved_read(&log, 0.0, log.duration_s)
}

/// `audio` as a saved take logs it.
fn saved_log(audio: &Audio, bph: Option<u32>) -> BeatLog {
    let cfg = StreamConfig {
        analysis: set(bph),
        ..Default::default()
    };
    analyze_samples(&audio.samples, audio.sample_rate, &cfg)
}

/// The saved read of `log` from `from` to `to` s.
fn saved_read(log: &BeatLog, from: f64, to: f64) -> Measurement {
    let span = [(from.max(0.0), to)];
    session::measure_together(log, None, &[], &[], (&span, &span)).unwrap()
}

/// A stopped take's card at Average Over `avg`, at its end, as the
/// desktop reads it: the whole take's reading where that is the card's
/// (`at_whole_end`), else live's, read as its own span's saved read
/// gives it while it is still finding the beat (`read_as_saved`).
fn card(l: &LiveAnalyzer, log: &BeatLog, w: &Measurement, avg: f64) -> LiveReading {
    let end = l.duration_s();
    l.reading_at(end, avg)
        .at_whole_end(w, avg)
        .read_as_saved(&saved_read(log, end - avg, end), avg)
}

/// The stopped take's reading at every Average Over that holds the whole
/// take, as the desktop reads it at Stop: a shorter one reads its own
/// last seconds where it hears the watch (`LiveReading::at_whole_end`).
fn stopped(l: &LiveAnalyzer, w: &Measurement) -> Vec<LiveReading> {
    let end = l.duration_s();
    AVERAGES
        .iter()
        .copied()
        .filter(|&a| a >= end)
        .chain([end])
        .map(|a| l.reading_at(end, a).at_whole_end(w, a))
        .collect()
}

/// The first good beat live heard after `from_s`.
fn back_at(l: &LiveAnalyzer, from_s: f64) -> f64 {
    l.beats()
        .iter()
        .find(|b| b.is_good() && b.time > from_s)
        .expect("live hears the watch again")
        .time
}

/// (1) 7 s, 20 s of noise, 9 s back, at 28,800, set and on Auto: live
/// shows no figures from the run put back, at every Average Over, and
/// finds the beat from 2 s after it is heard again. The stopped take
/// reads as `analyze` does: no regular beat, too short.
#[test]
fn a_short_return_is_found_and_stops_as_too_short() {
    let audio = put_back(7.0, 9.0);
    for bph in [Some(28_800), None] {
        let a = analyze(&audio, &set(bph)).summary;
        assert!(!a.watch_heard, "{bph:?}: {:?}", a.caveats);
        assert_eq!(
            no_watch_reason_in(&a.caveats),
            Some(NoWatchReason::TooShort),
            "{bph:?}"
        );
        let (l, readings) = listen(&audio, bph);
        let back = back_at(&l, 7.0 + GAP_S);
        for (t, rs) in readings.iter().filter(|(t, _)| *t > 7.0 + GAP_S) {
            for (r, avg) in rs.iter().zip(AVERAGES) {
                let at = format!("{bph:?} at {t:.1} s, {avg} s");
                assert!(r.rate_s_per_day.is_none(), "{at}: {r:?}");
                assert!(
                    r.amplitude_deg.is_none() && r.beat_error_ms.is_none(),
                    "{at}"
                );
                if *t >= back + 2.0 {
                    assert!(r.finding_beat && !r.watch_heard, "{at}: {:?}", r.caveats);
                }
            }
        }
        let w = whole(&audio, bph);
        assert!(!w.watch_heard, "{bph:?}");
        // The session's note says so in core's words.
        assert_eq!(
            session::no_regular_beat_in(&w, bph),
            "No regular beat found (the beats were regular, but no run of them lasted the 10 s \
             a reading needs)",
            "{bph:?}"
        );
        for r in stopped(&l, &w) {
            assert!(!r.watch_heard && !r.finding_beat, "{bph:?}: {r:?}");
            assert!(r.rate_s_per_day.is_none(), "{bph:?}");
            assert_eq!(
                no_watch_reason_in(&r.caveats),
                Some(NoWatchReason::TooShort),
                "{bph:?}"
            );
        }
        // Finding the beat at Stop, at any shorter Average Over too: the
        // whole's verdict, since that wait can't end (Walter 46 on #2311).
        // So too where live's last reading there was no watch for another
        // reason (Walter 46).
        let end = l.duration_s();
        for avg in AVERAGES {
            let live = l.reading_at(end, avg);
            let other = LiveReading {
                watch_heard: false,
                finding_beat: false,
                caveats: vec![Caveat::NoWatch {
                    reason: NoWatchReason::Scatter,
                }],
                ..live.clone()
            };
            for r in [live, other] {
                let r = r.at_whole_end(&w, avg);
                assert!(!r.watch_heard && !r.finding_beat, "{bph:?}, {avg} s: {r:?}");
                assert_eq!(
                    no_watch_reason_in(&r.caveats),
                    Some(NoWatchReason::TooShort),
                    "{bph:?}, {avg} s"
                );
            }
        }
    }
}

/// (b) 7 s, 20 s of noise, then 15 s (Norm's case) or 20 s back: live's
/// figures never come before a 10 s window fits over the run put back,
/// at any Average Over. With 20 s back they come before the end; with 15
/// s the end may still be finding the beat. Stopped, both read
/// `analyze`'s rate.
#[test]
fn a_return_is_read_once_a_window_fits_over_it() {
    // Each take is made once and read set and on Auto; the four cases
    // run over the machine's cores.
    let takes = [15.0, 20.0].map(|s| (s, put_back(7.0, s)));
    let cases: Vec<(f64, &Audio, Option<u32>)> = (takes.iter())
        .flat_map(|(s, audio)| [(*s, audio, Some(28_800)), (*s, audio, None)])
        .collect();
    on_every_core(&cases, |&(back_s, audio, bph)| {
        let bph_at = (back_s, bph);
        let rate = analyze(audio, &set(bph)).summary.rate_s_per_day;
        let rate = rate.unwrap_or_else(|| panic!("{bph_at:?}: analyze reads a rate"));
        let (l, readings) = listen(audio, bph);
        let back = back_at(&l, 7.0 + GAP_S);
        for (t, rs) in readings.iter().filter(|(t, _)| *t > 7.0 + GAP_S) {
            for (r, avg) in rs.iter().zip(AVERAGES) {
                if r.rate_s_per_day.is_some() {
                    assert!(*t >= back + 10.0, "{bph_at:?} at {t:.1} s, {avg} s: {r:?}");
                }
            }
        }
        let (_, last) = readings.last().unwrap();
        // 20 s back meets the finding wait (`FINDING_S`) before the end;
        // 15 s back may not, and is then still finding the beat, never
        // no regular beat.
        let read = |r: &LiveReading| r.rate_s_per_day.is_some();
        let ok = |r: &LiveReading| read(r) || (back_s < 20.0 && r.finding_beat);
        assert!(last.iter().all(ok), "{bph_at:?}: {last:?}");
        // The saved log, logged once: the whole take's read and each card.
        let log = saved_log(audio, bph);
        let w = saved_read(&log, 0.0, log.duration_s);
        let end = l.duration_s();
        let r = l.reading_at(end, end).at_whole_end(&w, end);
        let heard = r.rate_s_per_day.expect("a stopped rate");
        assert!(
            (heard - rate).abs() < 0.05,
            "{bph_at:?}: {heard} for {rate}"
        );
        // Stopped, no Average Over is left finding the beat (Walter 46).
        for avg in AVERAGES {
            let r = card(&l, &log, &w, avg);
            assert!(!r.finding_beat, "{bph_at:?}, {avg} s: {r:?}");
        }
    });
}

/// (2) Pure stand noise, and stand noise with a 9 s burst of clicks at
/// no steady rate: no regular beat, as scattered, not too short, live and
/// stopped.
#[test]
fn noise_and_an_irregular_burst_stay_scattered() {
    // Each sound is made once and read set and on Auto; the four cases
    // run over the machine's cores.
    let sounds = [None, Some((20.0, 9.0))].map(|burst| (burst, stand_noise(40.0, burst)));
    let cases: Vec<_> = (sounds.iter())
        .flat_map(|(burst, audio)| [(*burst, audio, Some(28_800)), (*burst, audio, None)])
        .collect();
    on_every_core(&cases, |&(burst, audio, bph)| {
        let at = format!("burst {burst:?}, {bph:?}");
        let a = analyze(audio, &set(bph)).summary;
        assert!(!a.watch_heard, "{at}");
        assert_ne!(
            no_watch_reason_in(&a.caveats),
            Some(NoWatchReason::TooShort),
            "{at}"
        );
        let (l, _) = listen(audio, bph);
        let end = l.duration_s();
        // Live gives no figures and never says too short. (After the
        // burst, on Auto, a 2 s average says a watch with no beats in
        // it, as on main.)
        for &avg in &AVERAGES {
            let r = l.reading(avg);
            assert!(r.rate_s_per_day.is_none(), "{at}, {avg} s: {r:?}");
            assert_ne!(
                no_watch_reason_in(&r.caveats),
                Some(NoWatchReason::TooShort),
                "{at}, {avg} s"
            );
        }
        let w = whole(audio, bph);
        let r = l.reading_at(end, end).at_whole_end(&w, end);
        assert!(!r.watch_heard, "{at}");
        assert_ne!(
            no_watch_reason_in(&r.caveats),
            Some(NoWatchReason::TooShort),
            "{at}"
        );
    });
}

/// (4) 9 s, 20 s of noise, 9 s back: `analyze` reads the one window the
/// first run fills, and the stopped take reads the same at every Average
/// Over that holds the take, though live is finding the beat put back.
#[test]
fn a_short_return_after_a_read_run_stops_as_analyze_reads() {
    let audio = put_back(9.0, 9.0);
    // Set and on Auto, side by side.
    on_every_core(&[Some(28_800), None], |&bph| {
        let rate = analyze(&audio, &set(bph)).summary.rate_s_per_day;
        let rate = rate.unwrap_or_else(|| panic!("{bph:?}: analyze reads a rate"));
        assert!((rate - 4.98).abs() < 0.05, "{bph:?}: {rate}");
        let (l, _) = listen(&audio, bph);
        let w = whole(&audio, bph);
        let end = l.duration_s();
        let r = l.reading_at(end, end).at_whole_end(&w, end);
        assert!(
            r.whole_take && r.watch_heard && !r.finding_beat,
            "{bph:?}: {r:?}"
        );
        let heard = r.rate_s_per_day.expect("a stopped rate");
        assert!((heard - rate).abs() < 0.05, "{bph:?}: {heard} for {rate}");
    });
}

/// 7 s, `gap` s of noise, 9 s back.
/// Live's good beats pause for the gap and the time it takes to hear the
/// watch again; at the end, live's reading at each Average Over, and the
/// pause it heard.
fn at_the_end(gap: f64, bph: Option<u32>) -> (Vec<LiveReading>, f64) {
    let audio = put_back_after(7.0, gap, 9.0);
    let (l, _) = listen(&audio, bph);
    let good: Vec<f64> = l
        .beats()
        .iter()
        .filter(|b| b.is_good())
        .map(|b| b.time)
        .collect();
    let pause = good.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    (AVERAGES.iter().map(|&a| l.reading(a)).collect(), pause)
}

/// (Norm on #2257) After 11 s of noise, a pause live hears as 13 s or
/// more, past [`ARRIVING_PAUSE_S`], the watch is arriving: at the end it
/// is found, with no figures, at every Average Over, set and on Auto.
#[test]
fn a_pause_of_a_window_or_more_is_a_watch_arriving() {
    for bph in [Some(28_800), None] {
        let (rs, pause) = at_the_end(11.0, bph);
        assert!(pause >= ARRIVING_PAUSE_S, "{bph:?}: {pause}");
        for (r, avg) in rs.iter().zip(AVERAGES) {
            assert!(
                r.finding_beat && r.rate_s_per_day.is_none(),
                "{bph:?}, {avg} s: {r:?}"
            );
        }
    }
}

/// Norm's HOLD on #2311: the watch read for 15 s, then lifted into
/// [`GAP_S`]-style stand noise for 40 s, never put back. Live's look
/// back cuts the read run, which is no short run: never too short, at
/// any Average Over, set and Auto, live each second and stopped.
#[test]
fn a_lift_after_a_read_run_is_never_too_short() {
    let audio = put_back_after(15.0, 40.0, 0.0);
    // Set and on Auto, side by side.
    on_every_core(&[Some(28_800), None], |&bph| {
        let (l, readings) = listen(&audio, bph);
        for (t, rs) in &readings {
            for (r, avg) in rs.iter().zip(AVERAGES) {
                assert_ne!(
                    no_watch_reason_in(&r.caveats),
                    Some(NoWatchReason::TooShort),
                    "{bph:?} at {t:.1} s, {avg} s: {r:?}"
                );
            }
        }
        let w = whole(&audio, bph);
        for r in stopped(&l, &w) {
            assert_ne!(
                no_watch_reason_in(&r.caveats),
                Some(NoWatchReason::TooShort),
                "{bph:?} stopped: {r:?}"
            );
        }
        let a = analyze(&audio, &set(bph)).summary;
        assert_ne!(
            no_watch_reason_in(&a.caveats),
            Some(NoWatchReason::TooShort),
            "{bph:?}"
        );
    });
}

/// The reading of `log` over the span from `from` to `to`, with `breaks`.
fn read_span(
    log: &timegrapher_core::stream::BeatLog,
    breaks: &[Break],
    (from, to): (f64, f64),
) -> Measurement {
    let span = [(from, to)];
    session::measure_together(log, None, breaks, &[], (&span, &span)).unwrap()
}

/// The beat log of `audio`, set or on Auto.
fn log_of(audio: &Audio, bph: Option<u32>) -> timegrapher_core::stream::BeatLog {
    let cfg = StreamConfig {
        analysis: set(bph),
        ..Default::default()
    };
    analyze_samples(&audio.samples, audio.sample_rate, &cfg)
}

/// Vernon on #2311: a saved reading over a span that starts inside the
/// watch's 15 s run, then the lift, cuts that run as live's look back
/// does. The cut run is no short run: the spans read as scattered, never
/// too short.
#[test]
fn a_span_begun_mid_run_is_never_too_short() {
    let audio = put_back_after(15.0, 40.0, 0.0);
    for bph in [Some(28_800), None] {
        let log = log_of(&audio, bph);
        for span in [(8.0, 20.0), (10.0, 20.0), (10.0, 26.0), (12.0, 30.0)] {
            let m = read_span(&log, &[], span);
            assert_eq!(
                no_watch_reason_in(&m.caveats),
                Some(NoWatchReason::Scatter),
                "{bph:?} {span:?}"
            );
        }
    }
}

/// The watch 15 s, a new position at 15 s with the watch running on, 7 s
/// more, then 20 s of noise: the run since the new position began at a
/// cut, so it counts, and it is too short. Read saved from the cut, and
/// live from 31.5 to 33 s, at every Average Over, set and Auto (Vernon on
/// #2311).
#[test]
fn a_run_begun_at_a_new_position_is_too_short() {
    let audio = put_back_after(22.0, 20.0, 0.0);
    let cut = [Break {
        audio_s: 15.0,
        gap_s: 0.0,
    }];
    for bph in [Some(28_800), None] {
        let log = log_of(&audio, bph);
        for to in [26.0, 30.0, 42.0] {
            let m = read_span(&log, &cut, (15.0, to));
            assert_eq!(
                no_watch_reason_in(&m.caveats),
                Some(NoWatchReason::TooShort),
                "{bph:?} to {to}"
            );
        }
        let cfg = LiveConfig {
            analysis: set(bph),
            ..Default::default()
        };
        let mut l = LiveAnalyzer::new(audio.sample_rate, cfg);
        let mut moved = false;
        let mut said = Vec::new();
        for c in audio.samples.chunks(4800) {
            l.push(c);
            let t = l.duration_s();
            if !moved && t >= 15.0 {
                l.new_stretch();
                moved = true;
            }
            // Past the run's end (22 s) by more than live's finding wait,
            // while its look back still holds the run's start.
            if (31.5..=33.0).contains(&t) {
                said.extend(AVERAGES.iter().map(|&a| (t, a, l.reading(a))));
            }
        }
        assert!(!said.is_empty());
        for (t, avg, r) in said {
            assert_eq!(
                no_watch_reason_in(&r.caveats),
                Some(NoWatchReason::TooShort),
                "{bph:?} live at {t:.1} s, {avg} s: {r:?}"
            );
        }
    }
}

/// A reading live heard, stopped where the whole take hears no watch,
/// reads as the whole does: no figures, no watch heard (Vernon on #2311).
#[test]
fn a_heard_reading_stops_as_the_whole_take_hears_none() {
    let watch = put_back_after(20.0, 0.0, 0.0);
    let (l, _) = listen(&watch, Some(28_800));
    let end = l.duration_s();
    let live = l.reading_at(end, end);
    assert!(
        live.watch_heard && live.rate_s_per_day.is_some(),
        "{live:?}"
    );
    let none = whole(&stand_noise(20.0, None), Some(28_800));
    assert!(!none.watch_heard);
    let r = live.at_whole_end(&none, end);
    assert!(!r.watch_heard, "{r:?}");
    assert!(
        r.rate_s_per_day.is_none() && r.amplitude_deg.is_none(),
        "{r:?}"
    );
    assert!(r.beat_error_ms.is_none(), "{r:?}");
}

/// A reading the whole take can't speak for, asked without working it out
/// (`LiveReading::may_be_whole`), is left just as it is by
/// `at_whole_end`; and one it speaks for is never passed over (#4274):
/// a watch heard, none heard, and a whole that ends before the sound does.
#[test]
fn a_reading_the_whole_cannot_speak_for_stands() {
    let watch = put_back_after(40.0, 0.0, 0.0);
    let log = saved_log(&watch, Some(28_800));
    let l = opened(&log, Some(28_800));
    let end = l.duration_s();
    let heard = saved_read(&log, 0.0, end);
    let short = saved_read(&log, 0.0, 30.0);
    let mut none = heard.clone();
    none.watch_heard = false;
    for (name, w, says) in [
        ("heard", &heard, vec![60.0]),
        ("none", &none, AVERAGES.to_vec()),
        ("short", &short, Vec::new()),
    ] {
        for avg in AVERAGES {
            let live = l.reading_at(end, avg);
            let before = format!("{live:?}");
            let r = live.at_whole_end(w, avg);
            let may = LiveReading::may_be_whole(w, end, avg);
            assert_eq!(may, says.contains(&avg), "{name}, {avg} s");
            assert_eq!(r.whole_take, may, "{name}, {avg} s");
            assert!(may || format!("{r:?}") == before, "{name}, {avg} s");
        }
    }
}

/// A mask over the noise is no pause: the watch runs on through it, so
/// the run after it is not arriving, and live reads it with figures from
/// 9 s after the mask at every Average Over, set and Auto (Vernon on #2311;
/// from 5 s until #2731: its beats come back about 3.5 s after the mask,
/// and a reading then needs 4 s of them).
#[test]
fn a_masked_gap_is_no_pause() {
    let audio = put_back(7.0, 20.0);
    // Set and on Auto, side by side.
    on_every_core(&[Some(28_800), None], |&bph| {
        let cfg = LiveConfig {
            analysis: set(bph),
            ..Default::default()
        };
        let mut l = LiveAnalyzer::new(audio.sample_rate, cfg);
        l.set_masked(&[(7.0, 7.0 + GAP_S)]);
        for c in audio.samples.chunks(4800) {
            l.push(c);
            let t = l.duration_s();
            if t >= 7.0 + GAP_S + 9.0 {
                for &avg in &AVERAGES {
                    let r = l.reading(avg);
                    assert!(
                        r.watch_heard && r.rate_s_per_day.is_some(),
                        "{bph:?} at {t:.1} s, {avg} s: {r:?}"
                    );
                }
            }
        }
    });
}

/// Once a window fits over a return, it is no longer arriving: on Auto,
/// 7 s, 20 s of noise and 30 s back read with figures at every Average
/// Over from 14 s after the noise, by the finding rule alone (#2008), not
/// held until the look back has passed the pause (Vernon on #2311).
#[test]
fn a_return_a_window_fits_over_is_no_longer_arriving() {
    let audio = put_back(7.0, 30.0);
    let (_, readings) = listen(&audio, None);
    for (t, rs) in readings.iter().filter(|(t, _)| *t >= 7.0 + GAP_S + 14.0) {
        for (r, avg) in rs.iter().zip(AVERAGES) {
            assert!(r.rate_s_per_day.is_some(), "at {t:.1} s, {avg} s: {r:?}");
        }
    }
}

/// A return whose timing wanders like no watch's (its rate jumping by up
/// to 10,000 s/d each beat) is not a beat being found: never Finding the
/// Beat once its run can be fitted, and no figures (Vernon on #2311).
#[test]
fn an_irregular_return_is_not_found() {
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 9.0,
        ..Default::default()
    };
    let wander = generate(
        &cfg,
        |_| 280.0,
        |t| {
            let mut x = (t * 8.0) as u64 + 99;
            20_000.0 * f64::from(noise(&mut x))
        },
    );
    let mut audio = put_back_after(7.0, GAP_S, 0.0);
    audio.samples.extend(wander.samples);
    let (_, readings) = listen(&audio, Some(28_800));
    for (t, rs) in readings.iter().filter(|(t, _)| *t >= 7.0 + GAP_S + 4.0) {
        for (r, avg) in rs.iter().zip(AVERAGES) {
            assert!(
                !r.finding_beat && r.rate_s_per_day.is_none(),
                "at {t:.1} s, {avg} s: {r:?}"
            );
        }
    }
}

/// Norm's ruling on #2311, (i) to (iii): 120 s of watch, 20 s of noise,
/// then 12 s or 30 s back, at 28,800 and on Auto. The whole take hears
/// the watch, so a stopped card whose Average Over is shorter reads its
/// own span: never the whole take's figures, never finding the beat, but
/// the saved read of its own last seconds, figures or no regular beat
/// with its reason. One that holds the take reads the whole's, to the bit.
#[test]
fn a_stopped_card_reads_its_own_span_after_a_long_run() {
    // Each take is made once and read set and on Auto; the four cases
    // run over the machine's cores.
    let takes = [12.0, 30.0].map(|s| (s, put_back(120.0, s)));
    let cases: Vec<(f64, &Audio, Option<u32>)> = (takes.iter())
        .flat_map(|(s, audio)| [(*s, audio, Some(28_800)), (*s, audio, None)])
        .collect();
    on_every_core(&cases, |&(back_s, audio, bph)| {
        let at = (back_s, bph);
        let log = saved_log(audio, bph);
        let w = saved_read(&log, 0.0, log.duration_s);
        assert!(w.watch_heard, "{at:?}");
        let (l, _) = listen(audio, bph);
        let end = l.duration_s();
        for avg in AVERAGES {
            let r = card(&l, &log, &w, avg);
            let own = saved_read(&log, end - avg, end);
            let at = format!("{at:?}, {avg} s");
            assert!(!r.whole_take && !r.finding_beat, "{at}: {r:?}");
            assert_eq!(r.watch_heard, own.watch_heard, "{at}: {r:?} / {own:?}");
            // Read as saved, the card is its span's read to the bit. A card
            // live still hears stands, as on main: from 10 s on it is that
            // read within 0.05 s/d; over 2 s or 4 s a heard card and a read
            // of those seconds alone may differ more (0.9 s/d here).
            let read = l.reading_at(end, avg).finding_beat;
            match (r.rate_s_per_day, own.rate_s_per_day) {
                (Some(x), Some(y)) if read => assert_eq!(x, y, "{at}"),
                (Some(x), Some(y)) if avg >= 10.0 => {
                    assert!((x - y).abs() < 0.05, "{at}: {x} for {y}");
                }
                (Some(_), Some(_)) => {}
                (x, y) => assert_eq!(x, y, "{at}"),
            }
            assert_eq!(
                no_watch_reason_in(&r.caveats),
                no_watch_reason_in(&own.caveats),
                "{at}"
            );
        }
        // 30 s back: the 10 s card reads the return.
        if back_s == 30.0 {
            let r = card(&l, &log, &w, 10.0);
            assert!(r.rate_s_per_day.is_some(), "{at:?}: {r:?}");
        }
        // An Average Over that holds the take: the whole's, to the bit.
        let r = card(&l, &log, &w, end);
        assert!(r.whole_take, "{at:?}");
        assert_eq!(r.rate_s_per_day, w.rate_s_per_day, "{at:?}");
    });
}

/// The stopped take as it opens: live built from its saved log.
fn opened(log: &BeatLog, bph: Option<u32>) -> LiveAnalyzer {
    let cfg = LiveConfig {
        analysis: set(bph),
        ..Default::default()
    };
    LiveAnalyzer::from_log(log.clone(), cfg)
}

/// `first` s of watch, lifted into `tail` s of the stand's noise with a
/// burst of clicks at no steady rate, `burst.1` s long from `burst.0` s
/// after the lift: the watch being handled.
fn lifted_into_clicks(first: f64, tail: f64, burst: (f64, f64)) -> Audio {
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: first,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let clicks = stand_noise(tail, Some(burst));
    assert_eq!(audio.sample_rate, clicks.sample_rate);
    audio.samples.extend_from_slice(&clicks.samples);
    audio
}

/// #2330: 30 s of watch, 20 s of noise, then 9 s back, stopped, set and
/// on Auto. The watch's last beat is the first run's, 29.9 s, but the
/// watch came back after it, too short a run for a piece: a stopped card
/// shorter than the take reads at the return's last beat, and says no
/// regular beat, too short, with no figures, at every Average Over (Norm
/// 136), also where the watch is lifted again after the return and
/// handled (Vernon 177): it reads at the return's last beat, not a click;
/// and where the watch was handled before it was put back for 6 s (Norm
/// 136).
/// A take lifted into the stand's noise with the clicks of handling it (1
/// to 4 s and 8 s from 12 s after the lift, Vernon 177 and Norm 136; 10 s
/// from 10 s) still reads at the watch's last beat, with figures (#2081):
/// those clicks are no watch by their sound.
#[test]
fn a_stopped_card_reads_a_short_return_after_a_long_run() {
    // Put back for 9 s, then lifted again: 10 s of the stand's noise with
    // 3 s of handling clicks from 4 s after (Vernon 177 at f53cbf5).
    let mut handled = put_back(30.0, 9.0);
    let clicks = stand_noise(10.0, Some((4.0, 3.0)));
    assert_eq!(handled.sample_rate, clicks.sample_rate);
    handled.samples.extend_from_slice(&clicks.samples);
    // Lifted, 2 s of handling clicks 12 s later, then put back for 6 s
    // (Norm 136 at f53cbf5).
    let watch = generate(
        &SynthConfig {
            bph: 28_800,
            duration_s: 36.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let fs = watch.sample_rate as usize;
    let mut clicked_back = watch.clone();
    clicked_back.samples = watch.samples[..30 * fs].to_vec();
    let gap = stand_noise(20.0, Some((12.0, 2.0)));
    assert_eq!(watch.sample_rate, gap.sample_rate);
    clicked_back.samples.extend_from_slice(&gap.samples);
    clicked_back
        .samples
        .extend_from_slice(&watch.samples[30 * fs..]);
    let mut takes = vec![
        (true, put_back(30.0, 9.0)),
        (true, handled),
        (true, clicked_back),
    ];
    for burst in [
        (12.0, 1.0),
        (12.0, 1.5),
        (12.0, 2.0),
        (12.0, 3.0),
        (12.0, 4.0),
    ] {
        takes.push((false, lifted_into_clicks(30.0, 30.0, burst)));
    }
    takes.push((false, lifted_into_clicks(30.0, 30.0, (12.0, 8.0))));
    takes.push((false, lifted_into_clicks(30.0, 30.0, (10.0, 10.0))));
    let cases: Vec<(usize, bool, &Audio, Option<u32>)> = (takes.iter().enumerate())
        .flat_map(|(k, (back, a))| [(k, *back, a, Some(28_800)), (k, *back, a, None)])
        .collect();
    on_every_core(&cases, |&(k, back, audio, bph)| {
        let log = saved_log(audio, bph);
        let l = opened(&log, bph);
        let last = timegrapher_core::beats::last_watch_beat_s(l.beats()).expect("a run");
        assert!((29.0..30.0).contains(&last), "{k}, {bph:?}: {last}");
        for avg in AVERAGES.into_iter().filter(|&a| a < l.duration_s()) {
            let here = format!("take {k}, {bph:?}, {avg} s");
            let (at, r) = l.stopped_reading_at(avg).expect("a reading");
            if !back {
                assert_eq!(at, last, "{here}");
                assert!(r.rate_s_per_day.is_some(), "{here}: {r:?}");
                continue;
            }
            assert!(at > 50.0 && at < 59.0, "{here}: {at}");
            assert!(!r.finding_beat && !r.watch_heard, "{here}: {r:?}");
            assert!(r.listening.is_none(), "{here}: {r:?}");
            let figures = (r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms);
            assert_eq!(figures, (None, None, None), "{here}: {r:?}");
            assert_eq!(r.beat_error_unlock_ms, None, "{here}: {r:?}");
            assert_eq!(
                no_watch_reason_in(&r.caveats),
                Some(NoWatchReason::TooShort),
                "{here}"
            );
        }
    });
}

/// One tick of another watch on the first one's beat grid, a little over
/// [`clean::COUNT_GAP_S`] after its last beat, leaves the stopped card at
/// that last beat with its figures, as one a little sooner does (#3859:
/// "No Beats Heard", read from that tick alone).
///
/// [`clean::COUNT_GAP_S`]: timegrapher_core::clean::COUNT_GAP_S
#[test]
fn a_stray_tick_after_the_watch_keeps_its_figures() {
    let log = saved_log(&lifted_into_clicks(40.0, 20.0, (5.0, 0.0)), Some(28_800));
    let last = *(log.beats.iter().rfind(|b| b.is_good())).expect("the watch");
    let read = |gap: f64| {
        let mut log = log.clone();
        log.beats.retain(|b| b.time <= last.time);
        log.beats.push(Beat {
            index: last.index + 8,
            time: last.time + gap,
            quality: 1.0,
        });
        opened(&log, Some(28_800))
            .stopped_reading_at(10.0)
            .expect("a reading")
    };
    for (gap, end) in [(0.998, last.time + 0.998), (1.002, last.time)] {
        let (at, r) = read(gap);
        assert_eq!(at, end, "{gap}");
        let rate = r.rate_s_per_day.unwrap_or(f64::NAN);
        assert!(
            (rate - 5.0).abs() < 1.0,
            "the synthetic's rate, {gap}: {r:?}"
        );
        assert!(r.amplitude_deg.is_some(), "{gap}: {r:?}");
    }
}

/// A stopped card with no rate at its end reads back a piece at most
/// (Norm 263 on #3859): bunches of 4 beats at no steady rate, each after
/// a gap over [`clean::COUNT_GAP_S`], leave the figures from before them
/// while the last ends within 10 s of the watch, and none past that.
///
/// [`clean::COUNT_GAP_S`]: timegrapher_core::clean::COUNT_GAP_S
#[test]
fn a_stopped_card_reads_back_a_piece_at_most() {
    let mut log = saved_log(&lifted_into_clicks(40.0, 20.0, (5.0, 0.0)), Some(28_800));
    let last = *(log.beats.iter().rfind(|b| b.is_good())).expect("the watch");
    log.beats.retain(|b| b.time <= last.time);
    for back in [9.9, 10.1] {
        let mut log = log.clone();
        for bunch in 0..5 {
            let from = 1.5 + f64::from(bunch) * (back - 2.1) / 4.0;
            for beat in [0.0, 0.17, 0.39, 0.6] {
                log.beats.push(Beat {
                    index: last.index + ((from + beat) / 0.125).round() as i64,
                    time: last.time + from + beat,
                    quality: 1.0,
                });
            }
        }
        let end = last.time + back;
        let (at, r) = (opened(&log, Some(28_800)).stopped_reading_at(10.0)).expect("a reading");
        if back < 10.0 {
            assert_eq!(at, last.time, "{back}");
            let rate = r.rate_s_per_day.unwrap_or(f64::NAN);
            assert!((rate - 5.0).abs() < 1.0, "{back}: {r:?}");
        } else {
            assert!((at - end).abs() < 1e-6, "{back}: {at}");
            assert_eq!(r.rate_s_per_day, None, "{back}: {r:?}");
        }
    }
}

/// A run of a piece or more after such a gap is the watch, not a few last
/// beats (#3859): a minute of it, its last 11 s scattered, says why those
/// can't be read, not that it was too short.
#[test]
fn a_long_run_after_a_short_gap_is_never_too_short() {
    let mut log = saved_log(&lifted_into_clicks(40.0, 20.0, (5.0, 0.0)), Some(28_800));
    let last = *(log.beats.iter().rfind(|b| b.is_good())).expect("the watch");
    log.beats.retain(|b| b.time <= last.time);
    let mut x: u64 = 99;
    for k in 0..570 {
        let off = if k < 480 { 0.0 } else { 0.1 * noise(&mut x) };
        log.beats.push(Beat {
            index: last.index + 12 + i64::from(k),
            time: last.time + 1.5 + f64::from(k) * 0.125 + f64::from(off),
            quality: 1.0,
        });
    }
    let end = log.beats.last().expect("the run").time;
    let (at, r) = (opened(&log, Some(28_800)).stopped_reading_at(10.0)).expect("a reading");
    assert!((at - end).abs() < 1e-6, "{at}");
    assert_eq!(r.rate_s_per_day, None, "{r:?}");
    let why = no_watch_reason_in(&r.caveats);
    assert_eq!(why, Some(NoWatchReason::Scatter), "{r:?}");
}

/// More beats after such a gap, still too few to read (Norm 263 on #3859):
/// 4 or 5 leave the card at the watch's last beat before the gap; 16, a
/// watch heard on its own, say no regular beat, too short; 8 say so after
/// 1.2 s, and after 1.7 s aren't heard as a watch, so leave the card before
/// the gap; and 40 are read as they are.
/// None says it is finding the beat: the take has stopped.
#[test]
fn a_few_beats_after_a_short_gap_never_empty_the_card() {
    let cases: Vec<(f64, u32)> = [1.2, 1.7]
        .into_iter()
        .flat_map(|gap| [4, 5, 8, 16, 40].map(|beats| (gap, beats)))
        .collect();
    on_every_core(&cases, |&(gap, beats)| {
        let here = format!("{beats} beats after {gap} s");
        let mut audio = put_back_after(30.0, gap, f64::from(beats) * 0.125);
        let quiet = stand_noise(gap, None).samples;
        let from = 30 * audio.sample_rate as usize;
        audio.samples[from..from + quiet.len()].copy_from_slice(&quiet);
        audio.samples.extend(stand_noise(7.0, None).samples);
        let l = opened(&saved_log(&audio, Some(28_800)), Some(28_800));
        let (at, r) = l.stopped_reading_at(10.0).expect("a reading");
        assert!(!r.finding_beat, "{here}: {r:?}");
        let before = at < 30.1;
        let few = beats < 8 || (beats == 8 && gap > 1.5);
        assert_eq!(before, few, "{here}: {at}");
        if !before && beats < 40 {
            assert_eq!(r.rate_s_per_day, None, "{here}: {r:?}");
            let why = no_watch_reason_in(&r.caveats);
            assert_eq!(why, Some(NoWatchReason::TooShort), "{here}");
            return;
        }
        let rate = r.rate_s_per_day.unwrap_or(f64::NAN);
        assert!((rate - 5.0).abs() < 1.0, "{here}: {r:?}");
    });
}
