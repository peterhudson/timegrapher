//! What is set while listening reaches every copy that can come back or be
//! shown: the reading held from before a rate change (#1949) and the
//! newest read as a file (#1987). The template's reread has its own test
//! in `rebuild.rs`.

use super::tests::steady_live;
use super::*;

const FS: u32 = 48_000;

/// A change, and whether a copy has it.
type Change = (
    &'static str,
    fn(&mut LiveAnalyzer),
    fn(&LiveAnalyzer) -> bool,
);

const CHANGES: [Change; 6] = [
    (
        "what is known",
        |l| l.set_known(true, true),
        |l| l.cfg.analysis.lift_known && l.clock_known,
    ),
    (
        "clock",
        |l| l.set_rate_clock(Some(&crate::clock::ClockFit::fixed(50.0, 40.0))),
        |l| l.rate_clock.as_ref().is_some_and(|c| c.ppm == 50.0),
    ),
    (
        "lift angle",
        |l| l.set_lift(40.0),
        |l| l.cfg.analysis.amplitude.lift_deg == 40.0,
    ),
    (
        "beats kept",
        |l| l.set_max_beats(12_345),
        |l| l.cfg.max_beats == 12_345,
    ),
    ("new stretch", LiveAnalyzer::new_stretch, |l| {
        l.breaks == [12.0]
    }),
    ("cut", |l| l.cut_at(11.0), |l| l.breaks == [11.0]),
];

/// Set while the beat rate is another, each change is there once the rate
/// is set back and the held reading with it.
#[test]
fn a_change_reaches_the_reading_held() {
    let (heard, _) = steady_live(12.0, 12.0);
    for (name, change, has) in CHANGES {
        let mut l = heard.clone();
        assert!(!has(&l), "{name}: there already");
        assert!(!l.set_bph(Some(21_600)));
        change(&mut l);
        assert!(l.set_bph(None), "{name}: the held reading back");
        assert!(!l.beats.is_empty(), "{name}");
        assert!(has(&l), "{name}");
    }
}

/// Each change is in the read as a file on show, and in the next one.
#[test]
fn a_change_reaches_the_read_as_a_file() {
    let (_, sound) = steady_live(13.0, 0.0);
    let (first, more) = sound.split_at(12 * FS as usize);
    let mut read = LiveAnalyzer::new(FS, LiveConfig::default()).with_figures_as_file();
    read.push_without_waiting(first);
    read.read_as_file_now();
    for (name, change, has) in CHANGES {
        // Beats are dropped as they are taken, never from one read whole.
        if name == "beats kept" {
            continue;
        }
        let mut l = read.clone();
        change(&mut l);
        assert!(l.figures().is_some_and(has), "{name}: on show");
        l.push_without_waiting(more);
        l.read_as_file_now();
        let next = l.figures().expect("read again");
        assert_eq!(next.duration_s(), 13.0);
        assert!(has(next), "{name}: in the next read");
    }
}

/// A lift angle that is none is not taken.
#[test]
fn a_lift_of_zero_changes_nothing() {
    let (mut l, _) = steady_live(12.0, 12.0);
    let before = format!("{:?}", l.reading(10.0));
    l.set_lift(0.0);
    assert_eq!(l.cfg.analysis.amplitude.lift_deg, 52.0);
    assert_eq!(format!("{:?}", l.reading(10.0)), before);
}
