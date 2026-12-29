use super::super::{heard, Hearing, TestRate, STOP_AFTER_S};
use super::*;
use crate::live::{LiveAnalyzer, LiveConfig};
use crate::synth::{generate, noise_rms, Rng, SynthConfig, SCALE};

/// A stopped watch's test ends 10 minutes after its last beat though the
/// microphone clicks every millisecond over a quiet floor (#4738): the
/// clicks give listening a run of peaks, but none that keep time.
#[test]
fn a_click_every_millisecond_does_not_keep_a_test_going() {
    let fs = 48_000;
    let cfg = SynthConfig {
        duration_s: 60.0,
        bph: 21_600,
        snr_db: 60.0,
        ..Default::default()
    };
    let mut sound = generate(&cfg, |_| 270.0, |_| 0.0).samples;
    let peak = sound.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let floor = noise_rms(cfg.snr_db) * SCALE;
    let mut rng = Rng::new(7);
    sound.extend((0..650 * fs).map(|_| (floor * rng.normal()) as f32));
    for click in sound.chunks_mut(fs / 1000) {
        for (v, c) in click.iter_mut().zip([1.0, -0.6, 0.3, -0.15, 0.07]) {
            *v += 0.12 * peak * c;
        }
    }
    for given in [None, Some(21_600)] {
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = given;
        let mut live = LiveAnalyzer::new(fs as u32, cfg);
        let (mut rate, mut held) = (TestRate::default(), given);
        let mut ended = None;
        for (i, s) in sound.chunks(2 * fs).enumerate() {
            live.push(s);
            let now = 2.0 * (i + 1) as f64;
            let (_, h) = rate.hold(&mut held, live.bph(), live.beats());
            ended = ended.or(h.stopped(now).then_some((now, h.last_s)));
        }
        let newest = live.beats().last().map_or(0.0, |b| b.time);
        assert!(newest > 700.0, "{given:?}: the clicks are heard as beats");
        let (now, last) = ended.expect("the test ends");
        assert!((last.unwrap() - 60.0).abs() < 5.0, "{given:?}: {last:?}");
        assert!(now < 60.0 + STOP_AFTER_S + 40.0, "{given:?}: {now}");
    }
}

/// `n` good beats from `from` s on, 0.125 s apart, each up to `off` of a beat
/// from its place.
fn beats(from: f64, n: usize, off: f64, rng: &mut Rng) -> Vec<Beat> {
    let place = |i: usize| i as f64 + off * (2.0 * rng.next_f64() - 1.0);
    let time = (0..n).map(place).map(|p| from + 0.125 * p);
    let first = (from / 0.125).round() as i64;
    time.zip(first..)
        .map(|(time, index)| Beat {
            index,
            time,
            quality: 1.0,
        })
        .collect()
}

/// Beats out of time end a run only once they have gone on for 10 minutes
/// since the last in time, as a watch about to stop may keep poor time for a
/// minute; and never where none was ever in time, as with the beat rate set
/// wrong, nor in a saved take, nor once the watch is heard again. Listened to
/// as they come in or in one go, it is the same.
#[test]
fn beats_out_of_time_for_ten_minutes_are_no_watch() {
    let last_of = |b: &[Beat]| {
        let mut h = Hearing::default();
        for n in (0..b.len()).step_by(16) {
            h.listening(&b[..n], 0.125);
        }
        let whole = Hearing::default().listening(b, 0.125);
        assert_eq!(h.listening(b, 0.125), whole);
        assert_eq!(heard(b, 0.125).last_s, b.last().map(|b| b.time));
        whole.last_s.unwrap()
    };
    let mut rng = Rng::new(3);
    let watch = beats(0.0, 800, 0.001, &mut rng);
    for (seconds, noise) in [(590.0, false), (650.0, true)] {
        let after = beats(100.0, (seconds * 8.0) as usize, 0.2, &mut rng);
        let end = after.last().unwrap().time;
        assert_eq!(last_of(&after), end, "never in time");
        let last = last_of(&[watch.clone(), after.clone()].concat());
        let want = if noise { 100.0 } else { end };
        assert!((last - want).abs() < 5.0, "{seconds} s: {last}");
        // Heard again, the watch carries the run on.
        let again = beats(end + 0.125, 400, 0.001, &mut rng);
        let end = again.last().unwrap().time;
        assert_eq!(last_of(&[watch.clone(), after, again].concat()), end);
    }
    // Silence is no noise, though the watch comes back just short of 10
    // minutes on.
    let again = beats(699.0, 400, 0.001, &mut rng);
    let mut h = Hearing::default();
    for n in 1..400 {
        let b = [watch.clone(), again[..n].to_vec()].concat();
        let last = h.listening(&b, 0.125).last_s.unwrap();
        assert!(n < RUN_BEATS || last >= 699.0, "{n} beats: {last}");
    }
}
