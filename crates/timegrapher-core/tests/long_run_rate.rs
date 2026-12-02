//! The long-run report's rate over the run is the rate over the time
//! heard (Norm on #2093): the time the watch gained over the run divided
//! by the time it was heard, as `session` joins its files, never one
//! straight line through the run, which weights its middle most and its
//! ends least and reads a rate that settles early low.

use timegrapher_core::beats::Beat;
use timegrapher_core::breaks::Break;
use timegrapher_core::longrun::{self, LongReport};
use timegrapher_core::longterm::LongConfig;
use timegrapher_core::stream::BeatLog;

const BPH: u32 = 28800;
const RUN_S: f64 = 2.0 * 3600.0;

/// +50 s/d at the start falling to about +5 s/d after two hours.
fn falling(t: f64) -> f64 {
    5.0 + 45.0 * (-t / 1200.0).exp()
}

/// A small seeded scatter, µs-sized: a plain LCG so the run is the same
/// every time.
struct Scatter(u64);

impl Scatter {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * 40e-6
    }
}

/// Beats on true time of a watch whose rate is `rate(t)` s/d, from 0 to
/// `RUN_S`, with a 0.1 ms beat error and a seeded scatter. Beats inside
/// `hole` (true time) are not heard. Returns the beats and the watch's
/// true gain over the time heard, s/d.
fn beats_of(rate: impl Fn(f64) -> f64, hole: Option<(f64, f64)>) -> (Vec<Beat>, f64) {
    let nominal = 3600.0 / BPH as f64;
    let mut noise = Scatter(2093);
    let (mut t, mut k) = (0.0_f64, 0_i64);
    let (mut gained, mut heard) = (0.0, 0.0);
    let mut beats = Vec::new();
    while t < RUN_S {
        let dt = nominal / (1.0 + rate(t) / 86400.0);
        let inside = hole.is_some_and(|(a, b)| t >= a && t < b);
        if !inside {
            let side = if k % 2 == 0 { 0.5e-4 } else { -0.5e-4 };
            beats.push(Beat {
                time: t + side + noise.next(),
                index: k,
                quality: 1.0,
            });
            gained += nominal - dt;
            heard += dt;
        }
        t += dt;
        k += 1;
    }
    (beats, gained / heard * 86400.0)
}

fn log_of(beats: Vec<Beat>, duration_s: f64) -> BeatLog {
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        sample_rate: 48000,
        duration_s,
        bph: BPH,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: Vec::new(),
    }
}

fn run_rate(r: &LongReport) -> f64 {
    r.rate_s_per_day().expect("a rate over the run")
}

#[test]
fn a_rate_that_falls_early_reads_its_gain_over_the_run() {
    let (beats, truth) = beats_of(falling, None);
    let r = longrun::analyse(&log_of(beats, RUN_S), None, &LongConfig::default());
    let rate = run_rate(&r);
    // About +12.4 s/d; one line through the run read about +9.
    assert!(
        (rate - truth).abs() < 0.1,
        "rate over the run {rate:.3} s/d, true gain over the time {truth:.3} s/d"
    );
    let f = r.overall.expect("a fit");
    let period = timegrapher_core::timing::period_s(3600.0 / BPH as f64, rate);
    assert_eq!(f.period_s, period, "the period follows the rate");
}

#[test]
fn a_listed_break_leaves_the_gain_over_the_time_heard() {
    // Listening stops for 5 s at 40 min: the audio runs on from where it
    // stopped, so beats after the break sit 5 s earlier on its clock.
    let (start, gap) = (2400.0, 5.0);
    let (beats, truth) = beats_of(falling, Some((start, start + gap)));
    let audio: Vec<Beat> = beats
        .into_iter()
        .map(|b| Beat {
            time: if b.time >= start {
                b.time - gap
            } else {
                b.time
            },
            ..b
        })
        .collect();
    let breaks = [Break {
        audio_s: start,
        gap_s: gap,
    }];
    let log = log_of(audio, RUN_S - gap);
    let r = longrun::analyse_with_breaks(&log, None, &breaks, &LongConfig::default());
    let rate = run_rate(&r);
    assert!(
        (rate - truth).abs() < 0.1,
        "rate over the run {rate:.3} s/d, true gain over the time heard {truth:.3} s/d"
    );
    // No slice that reads a rate reaches into the 5 s with no sound.
    let crossing: Vec<_> = r
        .slices
        .iter()
        .filter(|s| s.rate_s_per_day.is_some() && s.start_s < start + gap && s.end_s > start)
        .collect();
    assert!(crossing.is_empty(), "{crossing:?}");
}

#[test]
fn a_steady_rate_reads_the_same_by_slices_as_by_one_fit() {
    let (beats, truth) = beats_of(|_| 6.0, None);
    let log = log_of(beats, RUN_S);
    let r = longrun::analyse(&log, None, &LongConfig::default());
    let one_line = timegrapher_core::timing::fit(&log.beats, BPH).expect("a fit");
    let rate = run_rate(&r);
    assert!((rate - truth).abs() < 0.05, "{rate} against {truth}");
    assert!(
        (rate - one_line.rate_s_per_day).abs() < 0.05,
        "{rate} against one line's {}",
        one_line.rate_s_per_day
    );
}
