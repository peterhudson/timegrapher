//! A session reading on Auto gives no beat rate where the verdict hears
//! no watch, even where listening locked on at the rate once (Norm 68 on
//! #2669): beats a lock passed on (`rate_guessed` false) but scattered as
//! voices are, over 60 s, read `bph` null and "Auto" alone; the same
//! beats regular give the rate, and a rate set is always given.
use timegrapher_core::{
    beats::Beat,
    session::{self, Position, Reading},
    stream::BeatLog,
};

/// 60 s of beats at 28,800 bph, each moved by up to `scatter_s` either
/// way, seeded; a lock passed on them (`rate_guessed` false).
fn log(scatter_s: f64) -> BeatLog {
    let mut seed: u64 = 0x2669;
    let beats = (0..480)
        .map(|index| {
            seed ^= seed >> 12;
            seed ^= seed << 25;
            seed ^= seed >> 27;
            let u = (seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64;
            Beat {
                index,
                time: index as f64 / 8.0 + scatter_s * (2.0 * u - 1.0),
                quality: 1.0,
            }
        })
        .collect();
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 60.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    }
}

fn reading(log: &BeatLog, bph_set: Option<u32>) -> Reading {
    Reading {
        bph_set,
        bph_set_from: None,
        run: None,
        complication: None,
        label: "DU.wav".into(),
        position: Position::CH,
        wind_h: None,
        date: None,
        notes: None,
        duration_s: log.duration_s,
        bph: log.bph,
        measurement: session::measure(log, None, 0.0, log.duration_s),
        cycles: vec![],
        shape: None,
        reference: None,
        temperature: None,
    }
}

#[test]
fn a_lock_on_voices_gives_no_rate_where_no_watch_is_heard() {
    let voices = log(0.04);
    let r = reading(&voices, None);
    assert!(!r.measurement.watch_heard, "the verdict hears no watch");
    assert_eq!(r.rate(), None);
    assert_eq!(timegrapher_core::set_rate::header_text(&r), "Auto");
    assert!(serde_json::to_value(&r).unwrap()["bph"].is_null());
    // A rate set is given whatever is heard.
    assert_eq!(reading(&voices, Some(28800)).rate(), Some(28800));
    // The same beats regular: a watch heard, its rate given.
    let watch = reading(&log(0.0), None);
    assert!(watch.measurement.watch_heard);
    assert_eq!(watch.rate(), Some(28800));
    assert_eq!(serde_json::to_value(&watch).unwrap()["bph"], 28800);
}

/// The rule's every case (Norm 68 on #2669): set, heard, waiting with a
/// lock, waiting on a guess, no watch with a lock.
#[test]
fn the_rule_for_a_rate_given() {
    use timegrapher_core::measure::rate_given;
    // (set, guessed, watch_heard, awaiting) -> given
    for (set, guessed, heard, awaiting, want) in [
        (true, false, false, false, true),
        (false, false, true, false, true),
        (false, true, true, false, true),
        (false, false, true, true, true),
        (false, true, true, true, false),
        (false, false, false, false, false),
        (false, true, false, false, false),
    ] {
        assert_eq!(
            rate_given(set, guessed, heard, awaiting),
            want,
            "{set} {guessed} {heard} {awaiting}"
        );
    }
}
