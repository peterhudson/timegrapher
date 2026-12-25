//! A swing under what the unlock search reaches gives no amplitude, never
//! a high one (#2874).
//!
//! The long unlock search reaches the unlock down to 100° × lift / 70
//! (`amplitude::min_amplitude_deg`, 74.3° at a 52° lift). Under that the
//! unlock lies before the search, and the search took the next sound, the
//! impulse: a synthetic 65° watch read 116° with ± 1° and no caveat. Where
//! the templates of a chunk's every beat hold a sound before the search on
//! both sides, agreeing with each other and at least half the loudest
//! sound inside the search, each window's sides are read from their sounds
//! before the search, which the gate culls, or withheld where a window
//! holds none: no amplitude, and the out-of-range caveat (Norm 139's
//! ruling on #2874).

use std::path::PathBuf;
use timegrapher_core::analysis::analyze;
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::measure::Caveat;
use timegrapher_core::session;
use timegrapher_core::stream::{analyze_samples, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

/// A synthetic watch at `bph` swinging `amplitude_deg` at the default 52°
/// lift: its sound `snr_db` over the noise, from noise `seed`, its impulse
/// (sound 2) at `impulse` against the unlock's 0.35.
struct Watch {
    bph: u32,
    amplitude_deg: f64,
    snr_db: f64,
    seed: u64,
    impulse: f64,
}

impl Watch {
    fn at(bph: u32, amplitude_deg: f64) -> Watch {
        let d = SynthConfig::default();
        Watch {
            bph,
            amplitude_deg,
            snr_db: d.snr_db,
            seed: d.seed,
            impulse: d.sounds[1].gain,
        }
    }

    fn audio(&self) -> timegrapher_core::audio::Audio {
        let mut cfg = SynthConfig {
            duration_s: 40.0,
            bph: self.bph,
            snr_db: self.snr_db,
            seed: self.seed,
            ..Default::default()
        };
        cfg.sounds[1].gain = self.impulse;
        generate(&cfg, |_| self.amplitude_deg, |_| 0.0)
    }
}

fn stream_cfg(bph: u32) -> StreamConfig {
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(bph);
    cfg
}

fn out_of_range(caveats: &[Caveat]) -> bool {
    caveats
        .iter()
        .any(|c| matches!(c, Caveat::AmplitudeOutOfRange { .. }))
}

/// The amplitude the saved take's reading, `analyze` and live give for
/// `watch`, and whether each says the amplitude is out of range.
fn readings_of(watch: &Watch) -> [(&'static str, Option<f64>, bool); 3] {
    readings_in(watch, &watch.audio())
}

/// As [`readings_of`], for `a`, `watch`'s sound or one made from it.
fn readings_in(
    watch: &Watch,
    a: &timegrapher_core::audio::Audio,
) -> [(&'static str, Option<f64>, bool); 3] {
    let cfg = stream_cfg(watch.bph);
    let log = analyze_samples(&a.samples, a.sample_rate, &cfg);
    let m = session::measure(&log, None, 0.0, log.duration_s);
    let s = analyze(a, &cfg.analysis).summary;
    let live = LiveConfig {
        analysis: cfg.analysis.clone(),
        ..Default::default()
    };
    let r = LiveAnalyzer::from_log(log, live).reading(20.0);
    [
        ("session", m.amplitude_deg, out_of_range(&m.caveats)),
        ("analyze", s.amplitude_deg, out_of_range(&s.caveats)),
        ("live", r.amplitude_deg, out_of_range(&r.caveats)),
    ]
}

fn readings(bph: u32, amplitude_deg: f64) -> [(&'static str, Option<f64>, bool); 3] {
    readings_of(&Watch::at(bph, amplitude_deg))
}

/// Swings under the search's reach (74.3° at 52°) read 107° to 121° on
/// main at 28,800 bph, and alike at other rates: now every reader gives
/// none and says it is out of range.
#[test]
fn a_swing_under_the_search_s_reach_gives_no_amplitude() {
    for (bph, amp) in [
        (28_800, 60.0),
        (28_800, 65.0),
        (28_800, 68.0),
        (28_800, 72.0),
        (18_000, 65.0),
        (36_000, 65.0),
    ] {
        for (who, read, said) in readings(bph, amp) {
            assert_eq!(read, None, "{who}: {bph} bph at {amp}°");
            assert!(said, "{who}: {bph} bph at {amp}° says out of range");
        }
    }
}

/// Just over the reach, and well over it, the reading is the swing, and
/// nothing is said of a range.
#[test]
fn a_swing_within_the_search_s_reach_reads_as_before() {
    for (bph, amp) in [
        (28_800, 76.0),
        (28_800, 90.0),
        (18_000, 76.0),
        (36_000, 76.0),
    ] {
        for (who, read, said) in readings(bph, amp) {
            let read = read.unwrap_or_else(|| panic!("{who}: {bph} bph at {amp}°"));
            assert!(
                (read - amp).abs() < 1.0,
                "{who}: {bph} bph at {amp}°: {read}"
            );
            assert!(!said, "{who}: {bph} bph at {amp}°");
        }
    }
}

/// On noisier sound (SNR 20, seed 1), the chunk's templates show both
/// unlocks before the search, but in 2 windows in 20 a window's own
/// templates do not: those windows kept the impulse, and the saved take
/// and `analyze` read 116° with no caveat while live said out of range
/// (Norm 139, Vernon 179 on #2891); at 21,600 bph, seed 4, 60° read 107°.
/// Such a window's sides are withheld, and every reader gives none and
/// says why.
#[test]
fn a_window_without_the_earlier_sound_is_withheld_in_a_chunk_that_has_it() {
    for (bph, amp, seed) in [(28_800, 58.0, 1), (28_800, 65.0, 1), (21_600, 60.0, 4)] {
        let watch = Watch {
            snr_db: 20.0,
            seed,
            ..Watch::at(bph, amp)
        };
        let at = format!("SNR 20, seed {seed}, {bph} bph at {amp}°");
        for (who, read, said) in readings_of(&watch) {
            assert_eq!(read, None, "{who}: {at}");
            assert!(said, "{who}: {at} says out of range");
        }
    }
}

/// In more noise no window reads a side at 65°, but the chunk's templates
/// still put both unlocks before the search, so it is out of range. A
/// healthy watch as quiet, its unlocks lost in the noise, is not (Norm 262
/// on #2822).
#[test]
fn only_a_chunk_under_the_reach_calls_a_quiet_watch_out_of_range() {
    for (amp, snr_db, out) in [
        (65.0, 16.0, true),
        (280.0, 14.0, false),
        (280.0, 16.0, false),
    ] {
        let watch = Watch {
            snr_db,
            seed: 1,
            ..Watch::at(28_800, amp)
        };
        for (who, read, said) in readings_of(&watch) {
            assert_eq!(read, None, "{who}: {amp}° at SNR {snr_db}");
            assert_eq!(said, out, "{who}: {amp}° at SNR {snr_db}");
        }
    }
}

/// The limit (Norm 139's ruling (A) on #2874): on the chunk's templates the
/// sound before the search must stand at least half the loudest sound
/// inside it, so a faint bump far before a real unlock is not taken for it
/// (the Yacht-Master below). An impulse about 1.7 times the unlock or
/// more (1.4 times at SNR 20) is then read as before: 65° with the impulse
/// at 0.7 against the unlock's 0.35 reads 116°, as on main. Pinned so a
/// change to it is seen.
#[test]
fn an_impulse_twice_the_unlock_is_read_as_before() {
    let watch = Watch {
        impulse: 0.7,
        ..Watch::at(28_800, 65.0)
    };
    for (who, read, said) in readings_of(&watch) {
        let read = read.unwrap_or_else(|| panic!("{who}"));
        assert!((read - 116.0).abs() < 1.0, "{who}: {read}");
        assert!(!said, "{who}");
    }
}

/// A real near-stop take: the Yacht-Master's last 40 min, lift 55°, whose
/// first 10 min swing about 80° to 88°, at the reach (78.6°). Both sides'
/// templates hold a faint sound about 37 ms before the drop, before the
/// search, 2% to 5% of the drop and under half its unlock inside the
/// search (26 to 29 ms) on both sides together in every chunk: it is not
/// taken for the unlock, and both sides keep their reading. Runs where
/// `TIMEGRAPHER_CORPUS` is set.
#[test]
fn a_faint_sound_far_before_a_real_unlock_keeps_the_reading() {
    let Some(root) = std::env::var_os("TIMEGRAPHER_CORPUS").map(PathBuf::from) else {
        assert!(
            std::env::var_os("TIMEGRAPHER_REQUIRE_CORPUS").is_none(),
            "TIMEGRAPHER_CORPUS is not set"
        );
        eprintln!("SKIP one side before the search: TIMEGRAPHER_CORPUS not set");
        return;
    };
    let path = root
        .join("takes")
        .join("ym42_DU_65h_excerpt_dying")
        .join("take_part01-001.flac");
    let mut a = timegrapher_core::audio::load(&path).unwrap();
    a.samples.truncate(120 * a.sample_rate as usize);
    let mut cfg = stream_cfg(28_800);
    cfg.analysis.amplitude.lift_deg = 55.0;
    let log = analyze_samples(&a.samples, a.sample_rate, &cfg);
    let two_sided = log
        .amplitude_windows
        .iter()
        .filter(|w| w.even_deg.is_some() && w.odd_deg.is_some())
        .count();
    let m = session::measure(&log, None, 0.0, log.duration_s);
    let read = m.amplitude_deg.expect("an amplitude");
    assert!((78.0..92.0).contains(&read), "{read}");
    assert!(two_sided >= 20, "{two_sided} windows read both sides");
}

/// `watch`'s sound with a click added `click_s` seconds before each drop
/// on the Tick (`[0]`) and the Tock (`[1]`), as loud as the unlock: each
/// click alone, near no noise, added to the watch's own sound.
fn with_clicks(watch: &Watch, click_s: [f64; 2]) -> timegrapher_core::audio::Audio {
    use timegrapher_core::synth::{ExtraSound, Sound};
    let click = |even: bool, at: f64| {
        let mut cfg = SynthConfig {
            duration_s: 40.0,
            bph: watch.bph,
            snr_db: 300.0,
            ..Default::default()
        };
        let unlock = cfg.sounds[0];
        cfg.sounds = [Sound {
            gain: 0.0,
            ..unlock
        }; 3];
        cfg.extra = Some(ExtraSound {
            offset_s: -at,
            even,
            sound: unlock,
        });
        generate(&cfg, |_| watch.amplitude_deg, |_| 0.0)
    };
    let mut a = watch.audio();
    for c in [click(true, click_s[0]), click(false, click_s[1])] {
        for (x, y) in a.samples.iter_mut().zip(&c.samples) {
            *x += y;
        }
    }
    a
}

/// The readings `with_clicks` gives, as [`readings_of`].
fn readings_with_clicks(
    watch: &Watch,
    click_s: [f64; 2],
) -> [(&'static str, Option<f64>, bool); 3] {
    readings_in(watch, &with_clicks(watch, click_s))
}

/// A click before the search on both sides, as loud as the unlock, but
/// 8 ms apart from Tick to Tock, is no unlock: the sides' sounds before
/// the search must agree, so a 110° swing still reads 110°.
#[test]
fn clicks_before_the_search_that_disagree_keep_the_reading() {
    let watch = Watch::at(28_800, 110.0);
    for (who, read, said) in readings_with_clicks(&watch, [0.040, 0.032]) {
        let read = read.unwrap_or_else(|| panic!("{who}"));
        assert!((read - 110.0).abs() < 1.0, "{who}: {read}");
        assert!(!said, "{who}");
    }
}

/// The limit: clicks before the search on both sides that agree, as loud
/// as the unlock, are taken for it, so a 110° swing gives none and says
/// it is out of range. Pinned so a change to it is seen.
#[test]
fn clicks_before_the_search_that_agree_give_no_amplitude() {
    let watch = Watch::at(28_800, 110.0);
    for (who, read, said) in readings_with_clicks(&watch, [0.036, 0.036]) {
        assert_eq!(read, None, "{who}");
        assert!(said, "{who}");
    }
}

/// Within the reach no sound lies before the search, so on noisier sound
/// (SNR 20, seed 2, 18,000 bph) as many windows read both sides as on
/// main, 10 of 20: looking back only where the sound found lies before
/// the search's start, a healthy chunk's windows keep their own sides.
#[test]
fn a_swing_within_the_search_s_reach_keeps_its_windows_on_noisier_sound() {
    for amp in [80.0, 90.0, 280.0] {
        let watch = Watch {
            snr_db: 20.0,
            seed: 2,
            ..Watch::at(18_000, amp)
        };
        let a = watch.audio();
        let log = analyze_samples(&a.samples, a.sample_rate, &stream_cfg(watch.bph));
        let two_sided = log
            .amplitude_windows
            .iter()
            .filter(|w| w.even_deg.is_some() && w.odd_deg.is_some())
            .count();
        assert_eq!(two_sided, 10, "{amp}°");
    }
}

/// The limit on one side: with the Tock's unlock faint (0.12 against the
/// impulse's 0.25), only the Tick's template shows its sound before the
/// search, and one side is no unlock, so 65° reads 116°, as on main.
/// Pinned so a change to it is seen.
#[test]
fn a_faint_unlock_on_one_side_is_read_as_before() {
    let watch = Watch::at(28_800, 65.0);
    let mut cfg = SynthConfig {
        duration_s: 40.0,
        ..Default::default()
    };
    cfg.odd_gains = Some([0.12, 0.25, 1.0]);
    let a = generate(&cfg, |_| watch.amplitude_deg, |_| 0.0);
    for (who, read, said) in readings_in(&watch, &a) {
        let read = read.unwrap_or_else(|| panic!("{who}"));
        assert!((read - 116.0).abs() < 1.0, "{who}: {read}");
        assert!(!said, "{who}");
    }
}

/// The other side of the limit: an impulse 1.4 times the unlock (0.5
/// against 0.35) at SNR 30 leaves the unlock before the search at least
/// half the loudest sound inside it, so 65° gives none and says it is out
/// of range (Vernon 179 on #2891: with a higher share it read 115.8°).
#[test]
fn an_impulse_under_the_share_gives_no_amplitude() {
    let watch = Watch {
        impulse: 0.5,
        ..Watch::at(28_800, 65.0)
    };
    for (who, read, said) in readings_of(&watch) {
        assert_eq!(read, None, "{who}");
        assert!(said, "{who}");
    }
}
