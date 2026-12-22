//! The newest reading is kept between two changes (#3494), and every
//! change drops it: a kept one is never stale.

use super::*;
use crate::synth::{generate, SynthConfig};

const FS: u32 = 48_000;

fn watch(seconds: f64) -> Vec<f32> {
    let cfg = SynthConfig {
        duration_s: seconds,
        ..Default::default()
    };
    generate(&cfg, |_| 280.0, |_| 0.0).samples
}

/// 40 s of the synth watch, heard with its figures live's own.
fn heard() -> LiveAnalyzer {
    let mut l = LiveAnalyzer::new(FS, LiveConfig::default());
    l.push(&watch(40.0));
    l
}

/// The averages read: the kept reading is the first one's.
const AVERAGES: [f64; 3] = [10.0, 20.0, 2.0];

/// The readings worked out now, whatever is kept.
fn worked_out(l: &LiveAnalyzer) -> Vec<String> {
    AVERAGES.map(|s| format!("{:?}", l.read_newest(s))).to_vec()
}

fn read(l: &LiveAnalyzer) -> Vec<String> {
    AVERAGES.map(|s| format!("{:?}", l.reading(s))).to_vec()
}

/// The kept reading is the one given, and one left stale is caught in
/// every test that reads after it.
#[test]
#[should_panic(expected = "a stale newest reading")]
fn a_stale_newest_reading_is_caught() {
    let l = heard();
    let mut stale = l.read_newest(10.0);
    stale.beats_used += 1;
    l.newest.set((10f64.to_bits(), stale)).unwrap();
    l.reading(10.0);
}

/// What is read after each change is what working it out again gives, over
/// each average, and each but the profile span moves the reading here.
#[test]
fn every_change_drops_the_newest_reading() {
    type Change = (&'static str, fn(&mut LiveAnalyzer));
    let changes: [Change; 14] = [
        ("profile span", |l| l.set_profile_span(5.0)),
        ("sound", |l| {
            l.push(&watch(2.0));
        }),
        ("sound not waited for", |l| {
            l.push_without_waiting(&watch(2.0));
        }),
        ("lift angle", |l| l.set_lift(40.0)),
        ("escapement", |l| {
            l.set_escapement(crate::escapement::Escapement::CoAxial);
        }),
        ("beat rate", |l| {
            l.set_bph(Some(21_600));
        }),
        ("what is known", |l| l.set_known(true, true)),
        ("clock", |l| {
            l.set_rate_clock(Some(&crate::clock::ClockFit::fixed(50.0, 40.0)));
        }),
        ("mask", |l| l.set_masked(&[(30.0, 36.0)])),
        ("breaks", |l| l.set_breaks(vec![36.0])),
        ("new stretch", LiveAnalyzer::new_stretch),
        ("time skipped", |l| l.skip(5.0)),
        ("restart", LiveAnalyzer::restart),
        ("beats kept", |l| {
            l.set_max_beats(20);
            l.push(&watch(1.0));
        }),
    ];
    for (name, change) in changes {
        let mut l = heard();
        let before = read(&l);
        change(&mut l);
        assert_eq!(read(&l), worked_out(&l), "{name}");
        if name != "profile span" {
            assert_ne!(read(&l), before, "{name} moves nothing here");
        }
    }
}

/// The figures read as a file land with no new sound: at a stop, and
/// when it settles.
#[test]
fn a_read_as_a_file_drops_the_newest_reading() {
    let changes: [fn(&mut LiveAnalyzer); 2] =
        [LiveAnalyzer::read_as_file_now, LiveAnalyzer::settle];
    for change in changes {
        let mut l = LiveAnalyzer::new(FS, LiveConfig::default()).with_figures_as_file();
        l.push_without_waiting(&watch(12.0));
        let before = read(&l);
        change(&mut l);
        assert_eq!(read(&l), worked_out(&l));
        assert_ne!(read(&l), before);
    }
}

/// A reading of the past kept while what it rests on stays is, 5 s on,
/// the one worked out afresh, though what is heard after it judges it
/// again: the amplitude swings at first, then holds steady, so more of the
/// first windows' unlocks fall outside the take's fences; the template is
/// built again; and in the second sound a beat and a quarter cut out at
/// 90 s swaps the sides.
#[test]
fn a_reading_kept_while_what_it_rests_on_stays_is_never_stale() {
    let cfg = SynthConfig {
        duration_s: 150.0,
        ..Default::default()
    };
    let swings = |t: f64| {
        280.0
            + if t < 40.0 {
                25.0 * (t * 0.7).sin()
            } else {
                0.0
            }
    };
    let whole = generate(&cfg, swings, |_| 0.0).samples;
    let cut = [
        &whole[..90 * FS as usize],
        &whole[90 * FS as usize + 7500..],
    ]
    .concat();
    for (sound, jumps) in [(whole, 0), (cut, 1)] {
        let mut l = LiveAnalyzer::new(FS, LiveConfig::default());
        let mut kept = std::collections::BTreeMap::new();
        let (mut stood, mut again) = (0, 0);
        for s in sound.chunks(FS as usize * 2) {
            l.push(s);
            compare(&l, &mut kept, (&mut stood, &mut again));
        }
        assert!(again > 0 && stood > 10 * again, "{stood} and {again} again");
        assert!(l.template_switch_s().is_some(), "built again");
        assert_eq!(l.jumps().len(), jumps);
        // Numbered one further, as the sides swap: the ends and the count
        // of the beats stay.
        let was = l.rests_on(130.0, 10.0);
        l.beats.iter_mut().for_each(|b| b.index += 1);
        assert_ne!(l.rests_on(130.0, 10.0), was);
    }
}

type Kept = std::collections::BTreeMap<u64, (Option<u64>, TrendReading)>;

/// Every 2 s of what `l` has heard, the reading in `kept` against one
/// worked out afresh where what it rests on stayed, and that one kept
/// where it did not; counts those that `stood` and those worked out `again`.
fn compare(l: &LiveAnalyzer, kept: &mut Kept, (stood, again): (&mut i32, &mut i32)) {
    let now = l.duration_s();
    for t in (12..=now as u32).step_by(2).map(f64::from) {
        let on = l.rests_on(t, 10.0);
        assert_eq!(on.is_some(), now - t >= 5.0);
        if on.is_none() {
            continue;
        }
        // Its ± borrow their noise from the hour around, and the strip
        // draws none.
        let fresh = TrendReading {
            rate_error_s_per_day: None,
            amplitude_error_deg: None,
            beat_error_unlock_error_ms: None,
            ..TrendReading::of(t, &l.reading_at(t, 10.0))
        };
        match kept.get(&t.to_bits()) {
            Some((was, r)) if *was == on => {
                assert_eq!(*r, fresh, "at {t} s, {now} s heard");
                *stood += 1;
                continue;
            }
            Some(_) => *again += 1,
            None => {}
        }
        kept.insert(t.to_bits(), (on, fresh));
    }
}
