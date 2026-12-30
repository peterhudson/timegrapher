use super::super::{heard, Ending, Heard, Hearing, TestRate, STOP_AFTER_S};
use super::*;
use crate::live::{LiveAnalyzer, LiveConfig};
use crate::synth::{generate, noise_rms, Rng, SynthConfig, SCALE};
use std::sync::Arc;

const FS: usize = 48_000;

/// Listen to `sound` as a test does, looked at every 2 s: when it ended, how,
/// and the last beat heard; and the newest beat live gave.
fn listen(sound: &[f32], given: Option<u32>) -> (Option<(f64, Ending, f64)>, f64) {
    let mut cfg = LiveConfig::default();
    cfg.analysis.bph = given;
    let mut live = LiveAnalyzer::new(FS as u32, cfg);
    let (mut rate, mut held) = (TestRate::default(), given);
    let mut ended = None;
    for (i, s) in sound.chunks(2 * FS).enumerate() {
        live.push(s);
        let now = 2.0 * (i + 1) as f64;
        rate.over(live.floors());
        let (_, h) = rate.hold(&mut held, live.bph(), live.beats());
        let end = h.ending(now, 0.0);
        ended = ended.or(end.and_then(|e| Some((now, e, h.last_s?))));
    }
    (ended, live.beats().last().map_or(0.0, |b| b.time))
}

/// The sound of a watch at 21,600 for `s` seconds, and its loudest sample.
fn watch(s: f64, snr_db: f64) -> (Vec<f32>, f32) {
    let cfg = SynthConfig {
        duration_s: s,
        bph: 21_600,
        snr_db,
        ..Default::default()
    };
    let sound = generate(&cfg, |_| 270.0, |_| 0.0).samples;
    let peak = sound.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    (sound, peak)
}

/// A stopped watch's test ends 10 minutes after its last beat though the
/// microphone clicks every millisecond over a quiet floor (#4738): the
/// clicks give listening a run of peaks, but none that keep time.
#[test]
fn a_click_every_millisecond_does_not_keep_a_test_going() {
    let (mut sound, peak) = watch(320.0, 60.0);
    let floor = noise_rms(60.0) * SCALE;
    let mut rng = Rng::new(7);
    sound.extend((0..650 * FS).map(|_| (floor * rng.normal()) as f32));
    for click in sound.chunks_mut(FS / 1000) {
        for (v, c) in click.iter_mut().zip([1.0, -0.6, 0.3, -0.15, 0.07]) {
            *v += 0.12 * peak * c;
        }
    }
    for given in [None, Some(21_600)] {
        let (ended, newest) = listen(&sound, given);
        assert!(newest > 960.0, "{given:?}: the clicks are heard as beats");
        let (now, ending, last) = ended.expect("the test ends");
        assert_eq!(ending, Ending::Stopped);
        assert!((last - 320.0).abs() < 5.0, "{given:?}: {last:?}");
        assert!(now < 320.0 + STOP_AFTER_S + 40.0, "{given:?}: {now}");
    }
}

/// A fan over a running watch for 11 minutes ends no test (#4750).
#[test]
fn a_fan_over_a_running_watch_is_no_stop() {
    let (mut sound, peak) = watch(1050.0, 40.0);
    let mut rng = Rng::new(11);
    for v in &mut sound[330 * FS..990 * FS] {
        *v += (0.9 * f64::from(peak) * rng.normal()) as f32;
    }
    let (ended, newest) = listen(&sound, Some(21_600));
    assert_eq!(ended, None);
    assert!(newest > 1040.0, "heard again: {newest}");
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
/// wrong, nor in a saved take, nor once the watch is heard again, nor under
/// louder sound, nor where the watch was in time for less than half of the 10
/// minutes before. Listened to as they come in or in one go, it is the same.
#[test]
fn beats_out_of_time_for_ten_minutes_are_no_watch() {
    let last_over = |floors: &Arc<Vec<f32>>, b: &[Beat]| {
        let mut h = Hearing::default();
        h.over(floors);
        for n in (0..b.len()).step_by(400) {
            h.listening(&b[..n], 0.125);
        }
        let mut whole = Hearing::default();
        whole.over(floors);
        let whole = whole.listening(b, 0.125);
        assert_eq!(h.listening(b, 0.125), whole);
        assert_eq!(heard(b, 0.125).last_s, b.last().map(|b| b.time));
        whole.last_s.unwrap()
    };
    let even = Arc::new(vec![1.0; 300]);
    let last_of = |b: &[Beat]| last_over(&even, b);
    let mut rng = Rng::new(3);
    let watch = beats(0.0, 2800, 0.001, &mut rng);
    for (seconds, noise) in [(590.0, false), (650.0, true)] {
        let after = beats(350.0, (seconds * 8.0) as usize, 0.2, &mut rng);
        let end = after.last().unwrap().time;
        assert_eq!(last_of(&after), end, "never in time");
        let both = [watch.clone(), after.clone()].concat();
        let last = last_of(&both);
        let want = if noise { 350.0 } else { end };
        assert!((last - want).abs() < 5.0, "{seconds} s: {last}");
        // Up to 1.25 times as loud is no louder.
        for (level, last) in [(1.2, last), (1.3, end)] {
            let mut louder = vec![1.0; 70];
            louder.resize(300, level);
            assert_eq!(last_over(&Arc::new(louder), &both), last, "{level}");
        }
        // Its beats can be the noise's own: a stop after it says so.
        let mut fan = vec![1.0; 70];
        fan.resize((end / 5.0) as usize, 3.0);
        fan.resize(400, 1.0);
        let mut h = Hearing::default();
        h.over(&Arc::new(fan));
        let h = h.listening(&both, 0.125);
        assert_eq!(h.last_s, Some(end));
        assert!((h.noise_s() - seconds).abs() < 15.0, "{}", h.noise_s());
        let ending = h.ending(end + 610.0, 0.0);
        assert_eq!(ending, Some(Ending::StoppedUnderNoise));
        // Heard for under 5 minutes before, and with no loudness known.
        assert_eq!(last_of(&both[560..]), end);
        assert_eq!(last_over(&Arc::default(), &both), end);
        // Heard again, the watch carries the run on.
        let again = beats(end + 0.125, 400, 0.001, &mut rng);
        let end = again.last().unwrap().time;
        assert_eq!(last_of(&[both, again].concat()), end);
    }
    // Silence is no noise, though the watch comes back just short of 10
    // minutes on.
    let again = beats(949.0, 400, 0.001, &mut rng);
    let mut h = Hearing::default();
    h.over(&even);
    for n in 1..400 {
        let b = [watch.clone(), again[..n].to_vec()].concat();
        let last = h.listening(&b, 0.125).last_s.unwrap();
        assert!(n < RUN_BEATS || last >= 949.0, "{n} beats: {last}");
    }
}

/// A silence counts towards a stop but where the sound is louder than while
/// the watch was in time; with nothing louder a stop comes when it always
/// did. The gain raised while the watch runs changes nothing.
#[test]
fn only_a_louder_silence_does_not_count() {
    let mut rng = Rng::new(5);
    let mut watch = beats(0.0, 6400, 0.001, &mut rng);
    watch.last_mut().unwrap().time = 800.0;
    let last = 800.0;
    let ends = |louder: std::ops::Range<usize>, level: f32| {
        let floor = |i| if louder.contains(&i) { level } else { 1.0 };
        let mut h = Hearing::default();
        h.over(&(0..500).map(floor).collect::<Vec<f32>>().into());
        let h = h.listening(&watch, 0.125);
        let ending = |now: &f64| h.ending(*now, 0.0);
        let mut looks = (0..1600).map(|s| last + f64::from(s));
        let now = looks.find(|now| ending(now).is_some())?;
        Some(((now - last).round(), ending(&now)?))
    };
    let main = Some((STOP_AFTER_S, Ending::Stopped));
    assert_eq!(ends(0..0, 1.0), main);
    assert_eq!(ends(170..200, 1.25), main);
    // The watch was heard over it.
    assert_eq!(ends(40..160, 3.0), main);
    // 155 s of it: 30 windows, each 5 s on.
    let late = Some((STOP_AFTER_S + 155.0, Ending::StoppedUnderNoise));
    assert_eq!(ends(170..200, 3.0), late);
    // For good, as the gain raised after the stop: until Stop.
    assert_eq!(ends(170..500, 3.0), None);
}

/// `beats` over `floors`, listened to as they come in and in one go, the
/// same either way; ended 10 minutes of quiet after `noise_to`.
fn ended(beats: &[Beat], floors: &Arc<Vec<f32>>, noise_to: f64) -> Heard {
    let mut h = Hearing::default();
    h.over(floors);
    for n in (0..beats.len()).step_by(160) {
        h.listening(&beats[..n], 0.125);
    }
    let mut whole = Hearing::default();
    whole.over(floors);
    let mut heard = whole.listening(beats, 0.125);
    assert_eq!(h.listening(beats, 0.125), heard);
    let ends = |h: &Heard| h.ending(noise_to + STOP_AFTER_S + 5.0, 0.0);
    // When it ends is as before.
    assert_eq!(heard.ending(noise_to + STOP_AFTER_S - 5.0, 0.0), None);
    let ending = ends(&heard);
    assert_eq!(ending, Some(Ending::StoppedUnderNoise));
    heard.end(ending.unwrap());
    assert_eq!(ends(&heard), ending, "asked again");
    heard
}

/// Floors of 1, and of 3 in the stretches `loud`, 5 s each.
fn floors(loud: &[(usize, usize)]) -> Arc<Vec<f32>> {
    let of = |i: usize| loud.iter().any(|l| (l.0..l.1).contains(&(i * 5)));
    let level = |i| if of(i) { 3.0 } else { 1.0 };
    (0..500).map(level).collect::<Vec<f32>>().into()
}

/// A test stopped under noise ends at the watch's own last beat, not at the
/// noise's (#4776): beats out of time in the quiet before the noise are the
/// watch's, and those in the noise, and in its last seconds, which no window
/// tells as louder, are not. The stops told among them go.
#[test]
fn a_run_stopped_under_noise_ends_at_the_watchs_last_beat() {
    let mut rng = Rng::new(9);
    let mut b = beats(0.0, 3200, 0.001, &mut rng);
    for (from, n) in [(400.0, 160), (425.0, 400), (520.0, 400), (650.0, 416)] {
        b.extend(beats(from, n, 0.2, &mut rng));
    }
    let (noise, noise_to) = (floors(&[(420, 695)]), 702.0);
    let main = heard(&b, 0.125);
    assert_eq!(
        (main.last_s.unwrap().round(), main.pauses.len()),
        (702.0, 2)
    );
    let h = ended(&b, &noise, noise_to);
    assert!((h.last_s.unwrap() - 420.0).abs() < 0.2, "{h:?}");
    assert_eq!(h.pauses, []);
    assert!((h.noise_s() - 280.0).abs() < 1.0, "{}", h.noise_s());
    // No visit of a stand's after it was heard.
    let (from_s, to_s) = (h.last_s.unwrap(), main.last_s.unwrap());
    assert_eq!(h.hidden, [super::super::Pause { from_s, to_s }]);
    // Its saved sound says the same, at another beat rate first or not.
    let ended = Some(Ending::StoppedUnderNoise);
    let other = Hearing::default().as_listened(&b, 0.1, &h, ended);
    assert_ne!(other.last_s, h.last_s);
    let saved = Hearing::default().as_listened(&b, 0.125, &other, ended);
    assert_eq!(saved, h);
    // Ended otherwise, or in time again after the noise, it is all kept.
    let by_hand = Hearing::default().as_listened(&b, 0.125, &h, Some(Ending::ByHand));
    assert_eq!(by_hand.last_s, main.last_s);
    b.extend(beats(710.0, 480, 0.001, &mut rng));
    let mut again = Hearing::default();
    again.over(&noise);
    let again = again.listening(&b, 0.125);
    assert_eq!(again.last_s, heard(&b, 0.125).last_s);
    assert_eq!(again.noise_s(), 0.0);
}

/// The last seconds before the noise are the watch's, though the first window
/// told as louder begins in them, and after them nothing is heard, or only the
/// noise's own beats after 40 s of quiet.
#[test]
fn a_run_ends_at_its_last_beat_before_the_noise() {
    let mut rng = Rng::new(17);
    let mut b = beats(0.0, 3840, 0.001, &mut rng);
    let last = b.last().unwrap().time;
    let mut later = b.clone();
    b.extend(beats(480.0, 5, 0.1, &mut rng));
    let h = ended(&b, &floors(&[(475, 835)]), 840.0);
    assert_eq!(h.last_s, Some(last));
    // Nor is the quiet between them and beats of the noise's a stop.
    later.extend(beats(560.0, 400, 0.2, &mut rng));
    let h = ended(&later, &floors(&[(520, 835)]), 840.0);
    assert_eq!((h.last_s, h.pauses), (Some(last), vec![]));
}

/// A silence that noise covers is no stop on the way, though the watch is
/// heard again (#4777), unless 30 s or more of it was quiet; and one in the
/// quiet is told to the second, noise before and after it or not. Each noise
/// is judged by the sound the watch was heard over before it, and listening
/// piece by piece or in one go is the same.
#[test]
fn a_silence_under_noise_is_no_stop_on_the_way() {
    let mut rng = Rng::new(13);
    // The watch, silent from 400 to 700 s, 1000 to 1200 s and 1500 to 1535 s.
    let on = [(0.0, 3200), (700.0, 2400), (1200.0, 2400), (1535.0, 800)];
    let b: Vec<Beat> = (on.iter())
        .flat_map(|&(from, n)| beats(from, n, 0.001, &mut rng))
        .collect();
    let told = |loud: &[(usize, usize)]| {
        let mut h = Hearing::default();
        h.over(&floors(loud));
        for n in (0..b.len()).step_by(160) {
            h.listening(&b[..n], 0.125);
        }
        let mut whole = Hearing::default();
        whole.over(&floors(loud));
        let whole = whole.listening(&b, 0.125);
        assert_eq!(h.listening(&b, 0.125), whole);
        let saved = Hearing::default().as_listened(&b, 0.125, &whole, None);
        assert_eq!(saved.pauses, whole.pauses);
        whole.pauses
    };
    let main = heard(&b, 0.125).pauses;
    assert_eq!(main.len(), 3);
    assert_eq!(told(&[]), main);
    assert_eq!(told(&[(400, 695), (1000, 1195)]), main[2..]);
    assert_eq!(told(&[(425, 695), (1000, 1175)]), main[2..], "25 s quiet");
    assert_eq!(told(&[(435, 695), (1000, 1165)]), main, "35 s quiet");
    assert_eq!(told(&[(300, 390), (710, 900), (1540, 1600)]), main);
}
