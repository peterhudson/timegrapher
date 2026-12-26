//! The newest reading, and a stopped take's, are kept between two changes
//! (#3494, #4274), and every change drops them: a kept one is never stale.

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

/// The readings worked out now, whatever is kept: on a copy, which fits
/// its rate windows itself.
fn worked_out(l: &LiveAnalyzer) -> Vec<String> {
    let l = l.clone();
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
    l.newest.listening.set((10f64.to_bits(), stale)).unwrap();
    l.reading(10.0);
}

/// A stopped take's reading too.
#[test]
#[should_panic(expected = "a stale stopped reading")]
fn a_stale_stopped_reading_is_caught() {
    let l = heard();
    let (at, mut stale) = l.read_stopped(10.0).expect("a watch");
    stale.beats_used += 1;
    let kept = (10f64.to_bits(), Some((at, stale)));
    l.newest.stopped.set(kept).unwrap();
    l.stopped_reading_at(10.0);
}

/// A stopped take's readings worked out now, whatever is kept.
fn stopped_worked_out(l: &LiveAnalyzer) -> Vec<String> {
    let l = l.clone();
    AVERAGES
        .map(|s| format!("{:?}", l.read_stopped(s)))
        .to_vec()
}

fn read_stopped(l: &LiveAnalyzer) -> Vec<String> {
    AVERAGES
        .map(|s| format!("{:?}", l.stopped_reading_at(s)))
        .to_vec()
}

/// Asked for again with nothing changed, a stopped take's reading is the
/// one kept, not worked out again (#4274).
#[test]
fn a_stopped_reading_is_kept() {
    let l = heard();
    let first = l.stopped_reading_at(10.0);
    let kept = l.newest.stopped.get().expect("kept");
    assert_eq!(kept.0, 10f64.to_bits());
    assert_eq!(format!("{:?}", kept.1), format!("{first:?}"));
}

/// A rate window is fitted once for all the readings that take it, which
/// give what a copy that fits its own does, and any change drops the fits
/// (#1867, #4308).
#[test]
fn a_rate_window_is_fitted_once_for_the_readings_that_take_it() {
    let mut l = heard();
    let read = |l: &LiveAnalyzer, t: f64| l.reading_at(t, 10.0);
    let fitted = |l: &LiveAnalyzer| l.newest.rate_fits.0.lock().unwrap().len();
    let all = read(&l, 38.0).rate_own_values;
    let n = fitted(&l);
    assert!(all > 1 && n > 1, "{all} values of {n} windows");
    for t in [38.0, 33.0, 29.5, 24.0] {
        let of_its_own = read(&l.clone(), t);
        assert_eq!(format!("{:?}", read(&l, t)), format!("{of_its_own:?}"));
    }
    assert_eq!(fitted(&l), n, "a window was fitted again");
    let mut kept = l.newest.rate_fits.0.lock().unwrap();
    for ((bph, start, _), fit) in kept.iter() {
        let from = f64::from_bits(*start);
        let at = |t: f64| l.beats.partition_point(|b| b.time < t);
        let own = &l.beats[at(from)..at(from + RATE_W)];
        let own = crate::timing::window_fit(own, *bph, from + RATE_W / 2.0);
        assert_eq!(format!("{fit:?}"), format!("{own:?}"), "from {from} s");
    }
    // Taken away, the windows are missed: they are the ones read.
    kept.values_mut().for_each(|f| *f = None);
    drop(kept);
    assert_eq!(read(&l, 38.0).rate_own_values, 0);
    l.set_lift(40.0);
    assert_eq!(read(&l, 38.0).rate_own_values, all);
}

/// Everything a stopped take's reading rests on, changed on a take
/// already read: over each average, the reading asked for next is the one
/// worked out afresh, and not the one before (#4274).
#[test]
fn every_change_drops_the_stopped_reading() {
    type Change = (&'static str, fn(&mut LiveAnalyzer));
    let changes: [Change; 13] = [
        ("sound", |l| {
            l.push(&watch(2.0));
        }),
        ("lift angle", |l| l.set_lift(40.0)),
        ("escapement", |l| {
            l.set_escapement(crate::escapement::Escapement::CoAxial);
        }),
        ("beat rate", |l| {
            l.set_bph(Some(21_600));
        }),
        ("beat rate set, the one heard", |l| {
            l.set_bph(Some(28_800));
        }),
        ("what is known", |l| l.set_known(true, true)),
        ("clock", |l| {
            l.set_rate_clock(Some(&crate::clock::ClockFit::fixed(50.0, 40.0)));
        }),
        ("mask", |l| l.set_masked(&[(30.0, 36.0)])),
        ("settling", |l| l.set_masked_and_holes(&[], &[(30.0, 36.0)])),
        ("breaks", |l| l.set_breaks(vec![36.0])),
        ("cut", |l| l.cut_at(36.0)),
        ("sound read again", |l| {
            let mut again = LiveAnalyzer::new(FS, LiveConfig::default());
            again.push(&watch(30.0));
            l.put_read(&again, |t| t);
        }),
        ("restart", LiveAnalyzer::restart),
    ];
    for (name, change) in changes {
        let mut l = heard();
        let before = read_stopped(&l);
        change(&mut l);
        let after = read_stopped(&l);
        assert_eq!(after, stopped_worked_out(&l), "{name}");
        assert_ne!(after, before, "{name} moves nothing here");
    }
}

/// Each change taken back brings the first reading back: a mask, the clock.
#[test]
fn a_change_taken_back_gives_the_first_stopped_reading() {
    type Change = fn(&mut LiveAnalyzer);
    let there_and_back: [(Change, Change); 2] = [
        (|l| l.set_masked(&[(30.0, 36.0)]), |l| l.set_masked(&[])),
        (
            |l| l.set_rate_clock(Some(&crate::clock::ClockFit::fixed(50.0, 40.0))),
            |l| l.set_rate_clock(None),
        ),
    ];
    let mut l = heard();
    let first = read_stopped(&l);
    for (there, back) in there_and_back {
        there(&mut l);
        assert_ne!(read_stopped(&l), first);
        back(&mut l);
        assert_eq!(read_stopped(&l), first);
    }
}

/// What is read after each change is what working it out again gives, over
/// each average, and each but the profile span moves the reading here.
#[test]
fn every_change_drops_the_newest_reading() {
    type Change = (&'static str, fn(&mut LiveAnalyzer));
    let changes: [Change; 15] = [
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
        ("cut", |l| l.cut_at(36.0)),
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
    }
}

/// Each thing a reading at 25 s over 10 s rests on, changed alone, changes
/// the number, and a change past the reading's end does not.
#[test]
fn each_thing_a_reading_rests_on_changes_its_number() {
    fn beat_at(l: &mut LiveAnalyzer, t: f64) -> &mut Beat {
        let i = l.beats.partition_point(|b| b.time < t);
        &mut l.beats[i]
    }
    /// Where the stretch begins: the look back's.
    fn from() -> f64 {
        crate::session::scatter_look_back(15.0, 25.0, 0.0)
    }
    type Change = (&'static str, fn(&mut LiveAnalyzer));
    let changes: [Change; 14] = [
        ("beat's number", |l| beat_at(l, 20.0).index += 1),
        ("beat's time", |l| beat_at(l, 20.0).time += 1e-6),
        ("beat's quality", |l| beat_at(l, 20.0).quality *= 0.5),
        ("beat before", |l| {
            let i = l.beats.partition_point(|b| b.time < from()) - 1;
            l.beats[i].time -= 1e-6;
        }),
        ("candidate", |l| {
            let b = *beat_at(l, 20.0);
            l.candidates.push_back(b);
        }),
        ("break", |l| l.breaks.push(20.0)),
        ("mask", |l| l.masked.push((18.0, 20.0))),
        ("mask over the start", |l| l.masked.push((0.0, 20.0))),
        ("beats' sound kept", |l| l.sample.swap_sides_from(20.0)),
        ("amplitude window", |l| {
            let i = l.amp.partition_point(|w| w.start_s < 20.0);
            l.amp[i].even_deg = None;
        }),
        ("beat rate", |l| l.bph = Some(21_600)),
        ("lock off every standard rate", |l| {
            l.locks.truncate(0);
            l.log_off_standard = true;
        }),
        ("sides", |l| {
            // Two jumps, the second found before the first: the stretch
            // between them is never told apart.
            l.sides.jump(39.0);
            l.sides.jump(20.0);
        }),
        ("beats taken late", |l| l.taken_late.push((20.0, 30.0))),
    ];
    let number = |l: &LiveAnalyzer| l.rests_on(25.0, 10.0).expect("settled");
    let l = heard();
    let was = number(&l);
    for (name, change) in changes {
        let mut l = l.clone();
        change(&mut l);
        assert_ne!(number(&l), was, "{name}");
    }
    // A longer reading than the look back rests on its first beats too.
    let mut early = l.clone();
    beat_at(&mut early, 6.0).time += 1e-6;
    assert_eq!(number(&early), was, "before the reading");
    assert_ne!(early.rests_on(35.0, 30.0), l.rests_on(35.0, 30.0));
    let mut later = l.clone();
    beat_at(&mut later, 26.0).time += 1e-6;
    later.breaks.push(26.0);
    later.masked.push((26.0, 28.0));
    assert_eq!(number(&later), was, "past the reading");
}

/// A reading rests on nothing that stays while the figures are a read as a
/// file's.
#[test]
fn a_read_as_a_files_reading_is_not_kept() {
    let sound = watch(20.0);
    let mut own = LiveAnalyzer::new(FS, LiveConfig::default());
    let mut as_file = own.clone().with_figures_as_file();
    own.push(&sound);
    as_file.push_without_waiting(&sound);
    assert!(as_file.read_as_a_file());
    assert!(own.rests_on(12.0, 10.0).is_some());
    assert_eq!(as_file.rests_on(12.0, 10.0), None);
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
