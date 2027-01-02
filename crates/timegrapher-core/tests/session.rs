//! Test sessions end to end: synthetic recordings in six positions, read
//! as a session, with Witschi's values and the findings checked. The
//! findings state conditions found in the sound; none judges the watch.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use timegrapher_core::audio::write_wav;
use timegrapher_core::longterm::Harmonic;
use timegrapher_core::session::{self, evaluate, evaluate_test, Cycle, Position, Reading};
use timegrapher_core::stream::{analyze_file, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

/// A temporary WAV path of its own for every call: the tests run in
/// parallel, and two readings with the same values must not share a file.
fn temp_wav(tag: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!(
        "tg-session-{tag}-{}-{}.wav",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// The beat log of a synthetic watch at `amp` degrees, read as a file.
fn log_of(cfg: &SynthConfig, amp: f64, tag: &str) -> timegrapher_core::stream::BeatLog {
    let path = temp_wav(tag);
    write_wav(&path, &generate(cfg, |_| amp, |_| 0.0)).unwrap();
    let log = analyze_file(&path, &StreamConfig::default(), |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    log
}

fn reading(position: Position, wind_h: f64, rate: f64, amp: f64, beat_error: f64) -> Reading {
    let cfg = SynthConfig {
        duration_s: 60.0,
        rate_s_per_day: rate,
        beat_error_ms: beat_error,
        snr_db: 26.0,
        ..Default::default()
    };
    let log = log_of(&cfg, amp, position.code());
    let mut measurement = session::measure(&log, None, 20.0, f64::INFINITY);
    measurement.recorded_on = Some(one_card());
    Reading {
        bph_set: Some(cfg.bph),
        bph_set_from: None,
        run: None,
        complication: None,
        label: format!("{}.wav", position.code()),
        position,
        wind_h: Some(wind_h),
        date: None,
        notes: None,
        duration_s: log.duration_s,
        bph: log.bph,
        measurement,
        cycles: Vec::new(),
        shape: None,
        reference: None,
        temperature: None,
    }
}

/// The sound card every [`reading`] was recorded on.
fn one_card() -> timegrapher_core::clockstore::InputId {
    timegrapher_core::clockstore::InputId {
        name: "USB Audio".into(),
        ..Default::default()
    }
}

fn close(a: Option<f64>, b: f64, tol: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < tol)
}

/// Every code a session finding can carry: conditions found in the sound.
const FACT_CODES: [&str; 9] = [
    "no_regular_beat",
    "unlock_unreliable",
    "clipping",
    "measurement_short",
    "cycle_wheel",
    "cycle_wheel_fraction",
    "cycle_other",
    "shape_unlock_loud",
    "shape_extra_sounds",
];

fn only_facts(rep: &session::SessionReport) {
    for f in &rep.findings {
        assert!(FACT_CODES.contains(&f.code), "{f:?}");
    }
}

#[test]
fn positions_parse_from_any_common_name() {
    for (s, p) in [
        ("DU", Position::CH),
        ("dial up", Position::CH),
        ("dd", Position::CB),
        ("CL", Position::H6),
        ("crown-left", Position::H6),
        ("PU", Position::H3),
        ("12H", Position::H12),
        ("cd", Position::H9),
    ] {
        assert_eq!(Position::parse(s), Some(p), "{s}");
    }
    assert_eq!(
        Position::from_file_name("ym42_DU_48000-01.flac"),
        Some(Position::CH)
    );
    assert_eq!(
        Position::from_file_name("dandong_CL_20min.flac"),
        Some(Position::H6)
    );
    assert_eq!(Position::from_file_name("rolex_6H.wav"), Some(Position::H6));
    // A duration is not a position.
    assert_eq!(Position::from_file_name("ym42_2h.flac"), None);
    assert_eq!(Position::from_file_name("run_12h.flac"), None);
}

#[test]
fn six_positions_give_witschi_values_and_findings() {
    // Horizontal positions fast, vertical slower, 6H slowest and low.
    let set = [
        (Position::CH, 6.0, 285.0),
        (Position::CB, 8.0, 280.0),
        (Position::H9, -2.0, 250.0),
        (Position::H6, -8.0, 210.0),
        (Position::H3, 1.0, 255.0),
        (Position::H12, 3.0, 252.0),
    ];
    let readings: Vec<Reading> = set
        .iter()
        .map(|&(p, r, a)| reading(p, 0.0, r, a, 0.2))
        .collect();
    for (r, &(p, rate, amp)) in readings.iter().zip(&set) {
        let m = &r.measurement;
        assert!(
            close(m.rate_s_per_day, rate, 0.5),
            "{p}: rate {:?}",
            m.rate_s_per_day
        );
        assert!(
            close(m.amplitude_deg, amp, 8.0),
            "{p}: amplitude {:?}",
            m.amplitude_deg
        );
        assert!(
            close(m.beat_error_ms.map(f64::abs), 0.2, 0.05),
            "{p}: {:?}",
            m.beat_error_ms
        );
        // Unlock and drop beat errors agree when the sides' impulses match.
        assert!(
            close(m.beat_error(), 0.2, 0.05),
            "{p}: {:?}",
            m.beat_error_unlock_ms
        );
        assert!(
            (m.end_s - m.start_s - 40.0).abs() < 0.5,
            "settling time not skipped"
        );
    }
    let rep = evaluate(&readings);
    assert_eq!(rep.states.len(), 1);
    let st = &rep.states[0];
    assert!(close(st.x, 8.0 / 6.0, 0.4), "X {:?}", st.x);
    assert!(close(st.xh, 7.0, 0.4), "XH {:?}", st.xh);
    assert!(close(st.xv, -1.5, 0.4), "XV {:?}", st.xv);
    assert!(close(st.d_rate, 16.0, 0.6), "D {:?}", st.d_rate);
    assert!(close(st.dv_rate, 11.0, 0.6), "DV {:?}", st.dv_rate);
    assert!(close(st.dvh_rate, -8.5, 0.6), "DVH {:?}", st.dvh_rate);
    assert!(close(st.di, -14.0, 0.6), "Di {:?}", st.di);

    // A 210° amplitude, a 16 s/d spread and a DVH of −8.5 s/d are figures
    // in the table, not findings.
    only_facts(&rep);
}

#[test]
fn isochronism_from_two_states_of_wind() {
    let readings = vec![
        reading(Position::CH, 0.0, 4.0, 290.0, 0.1),
        reading(Position::H6, 0.0, 1.0, 260.0, 0.1),
        reading(Position::CH, 24.0, 7.0, 250.0, 0.4),
        reading(Position::H6, 24.0, -3.0, 215.0, 0.1),
    ];
    let rep = evaluate(&readings);
    assert_eq!(rep.states.len(), 2);
    assert_eq!(rep.isochronism.len(), 2);
    let ch = rep
        .isochronism
        .iter()
        .find(|i| i.position == Position::CH)
        .unwrap();
    assert!(close(ch.rate_change, 3.0, 0.6), "{ch:?}");
    assert!(
        close(ch.amplitude_change, -40.0, 8.0),
        "{:?}",
        ch.amplitude_change
    );
    assert!(
        close(ch.beat_error_change, 0.3, 0.1),
        "{:?}",
        ch.beat_error_change
    );
    assert!(close(rep.im, -4.0, 0.6), "Im {:?}", rep.im);
    assert!(close(rep.ie, 0.5, 0.6), "Ie {:?}", rep.ie);
}

#[test]
fn isochronism_never_subtracts_different_beat_error_sources() {
    use session::{BeatErrorSource, BeatErrorSources};
    use timegrapher_core::measure::Caveat;

    let mut full = reading(Position::CH, 0.0, 4.0, 290.0, 0.2);
    full.measurement.beat_error_unlock_ms = Some(0.2);
    full.measurement.beat_error_source = Some(BeatErrorSource::Unlock);
    let mut unwound = reading(Position::CH, 24.0, 7.0, 250.0, 0.8);
    unwound.measurement.beat_error_unlock_ms = None;
    unwound.measurement.beat_error_ms = Some(0.8);
    unwound.measurement.beat_error_source = Some(BeatErrorSource::Drop);

    let report = evaluate(&[full, unwound]);
    assert_eq!(report.isochronism.len(), 1);
    let change = &report.isochronism[0];
    assert_eq!(change.from_wind_h, 0.0);
    assert_eq!(change.to_wind_h, 24.0);
    assert_eq!(change.beat_error_change, None);
    assert_eq!(change.beat_error_source, Some(BeatErrorSource::Unlock));
    assert_eq!(
        change.beat_error_sources,
        BeatErrorSources { unlock: 1, drop: 1 }
    );
    assert!(matches!(
        change.caveats.as_slice(),
        [Caveat::BeatErrorSourceReadings {
            source: BeatErrorSource::Unlock,
            used: 1,
            readings: 2,
            counted: timegrapher_core::measure::Counted::Readings,
        }]
    ));
}

#[test]
fn ie_pairs_only_positions_with_a_rate_in_both_states() {
    // CH reads 0 s/d at both states of wind. 6H reads 100 s/d when full
    // and has no rate when run down (as for no regular beat found), so it
    // is not a position measured in both: Ie is CH's change alone, 0 s/d,
    // not the mean of CH and 6H full against CH alone run down.
    let mut readings = vec![
        reading(Position::CH, 0.0, 0.0, 280.0, 0.1),
        reading(Position::H6, 0.0, 100.0, 280.0, 0.1),
        reading(Position::CH, 24.0, 0.0, 250.0, 0.1),
        reading(Position::H6, 24.0, 100.0, 250.0, 0.1),
    ];
    readings[3].measurement.rate_s_per_day = None;
    let rep = evaluate(&readings);
    assert_eq!(rep.states.len(), 2);
    assert!(close(rep.ie, 0.0, 0.6), "Ie {:?}", rep.ie);
}

#[test]
fn large_beat_error_is_measured_not_judged() {
    // Also checks the beat rate is still guessed right with 2.5 ms of beat error.
    let readings = vec![reading(Position::CH, 0.0, 2.0, 280.0, 2.5)];
    assert!(close(readings[0].measurement.beat_error(), 2.5, 0.1));
    let rep = evaluate(&readings);
    only_facts(&rep);
}

#[test]
fn unlock_missing_in_most_windows_is_stated_with_its_share() {
    let mut readings = vec![reading(Position::CH, 0.0, 2.0, 200.0, 0.1)];
    assert!(readings[0].measurement.unlock_coverage.unwrap() > 0.9);
    // As on a smeared tick, where most windows lose one side's unlock.
    readings[0].measurement.unlock_coverage = Some(0.2);
    let rep = evaluate(&readings);
    only_facts(&rep);
    let f = rep
        .findings
        .iter()
        .find(|f| f.code == "unlock_unreliable")
        .expect("coverage stated");
    assert_eq!(f.title, "Unlock found in 20% of windows");
    assert!(f.evidence.starts_with("20% of the "), "{}", f.evidence);
    // The amplitude is still shown.
    assert!(readings[0].measurement.amplitude_deg.is_some());
}

#[test]
fn clipped_recording_is_flagged() {
    let clean = reading(Position::CH, 0.0, 2.0, 280.0, 0.1);
    assert_eq!(clean.measurement.clipped_beats, 0);
    let rep = evaluate(std::slice::from_ref(&clean));
    assert!(!rep.findings.iter().any(|f| f.code == "clipping"));

    // The same watch with the input level far too high: every tick's peak
    // is flattened at full scale.
    let cfg = SynthConfig {
        duration_s: 60.0,
        rate_s_per_day: 2.0,
        beat_error_ms: 0.1,
        snr_db: 26.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let peak = audio.samples.iter().fold(0f32, |m, v| m.max(v.abs()));
    for v in &mut audio.samples {
        *v = (*v * 3.0 / peak).clamp(-1.0, 1.0);
    }
    let path = temp_wav("clipped");
    write_wav(&path, &audio).unwrap();
    let log = analyze_file(&path, &StreamConfig::default(), |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    let m = session::measure(&log, None, 20.0, f64::INFINITY);
    assert!(m.clipped_fraction > 0.5, "{}", m.clipped_fraction);
    // Counted as `analyze` counts it on the whole recording.
    let whole = timegrapher_core::analysis::Clipping::measure(
        &audio.samples,
        audio.sample_rate as f64,
        &log.beats,
    );
    assert!((whole.beats as i64 - log.clipped_beats.len() as i64).abs() <= 2);
    let r = Reading {
        measurement: m,
        ..clean
    };
    let rep = evaluate(&[r]);
    let f = rep.findings.iter().find(|f| f.code == "clipping").unwrap();
    assert!(f.title.starts_with("Clipped on "), "{}", f.title);
    assert!(
        f.evidence.contains(" beats in Dial Up (DU)"),
        "{}",
        f.evidence
    );
}

#[test]
fn short_rate_cycle_is_sized_in_ms() {
    // A 10 s rate swing, too short for 10 s rate readings to follow: the
    // cycle list states it as a timing swing in ms, as `long` does.
    let cfg = SynthConfig {
        duration_s: 240.0,
        snr_db: 30.0,
        ..Default::default()
    };
    let audio = generate(
        &cfg,
        |_| 280.0,
        |t| 60.0 * (2.0 * std::f64::consts::PI * t / 10.0).sin(),
    );
    let path = temp_wav("cycle");
    write_wav(&path, &audio).unwrap();
    let log = analyze_file(&path, &StreamConfig::default(), |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    let lc = timegrapher_core::longterm::LongConfig::default();
    let report = timegrapher_core::longrun::analyse(&log, None, &lc);
    let cycles = session::cycles(&report, &lc.wheels);
    let c = cycles
        .iter()
        .find(|c| c.series == "rate" && (c.period_s - 10.0).abs() < 0.2)
        .expect("10 s rate cycle");
    assert_eq!(c.unit(), "ms");
    assert!(c.size_text().ends_with(" ms"), "{}", c.size_text());
    assert!(c.size > 0.0 && c.size < 5.0, "{}", c.size);
}

#[test]
fn an_empty_stand_gives_no_readings() {
    // Hiss with no ticks in it: the session shows no rate, amplitude or
    // beat error, and states the timing scatter it found instead.
    let fs = 48000u32;
    let mut state = 12345u64;
    let mut uniform = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 11) as f64 / (1u64 << 53) as f64) as f32 - 0.5
    };
    let samples: Vec<f32> = (0..fs as usize * 60).map(|_| 0.01 * uniform()).collect();
    let audio = timegrapher_core::audio::Audio {
        samples,
        sample_rate: fs,
    };
    let path = temp_wav("empty");
    write_wav(&path, &audio).unwrap();
    let cfg = StreamConfig {
        analysis: timegrapher_core::analysis::AnalysisConfig {
            bph: Some(21600),
            ..Default::default()
        },
        ..Default::default()
    };
    let log = analyze_file(&path, &cfg, |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    let m = session::measure(&log, None, 20.0, f64::INFINITY);
    assert!(
        !m.watch_heard,
        "noise taken for a watch: jitter {:?} us",
        m.jitter_us
    );
    assert!(m.rate_s_per_day.is_none() && m.amplitude_deg.is_none() && m.beat_error().is_none());
    let r = Reading {
        measurement: m,
        ..reading(Position::CH, 0.0, 5.0, 280.0, 0.2)
    };
    let rep = evaluate(&[r]);
    assert_eq!(rep.findings.len(), 1, "{:?}", rep.findings);
    let f = &rep.findings[0];
    assert_eq!(f.code, "no_regular_beat");
    assert!(
        f.title
            .starts_with("No regular beat found (timing scatter ")
            && f.title.ends_with("% of a beat)"),
        "{}",
        f.title
    );
    assert!(f.evidence.starts_with("in Dial Up (DU)"), "{}", f.evidence);

    // A watch is still heard.
    assert!(
        reading(Position::CH, 0.0, 5.0, 280.0, 0.2)
            .measurement
            .watch_heard
    );
}

#[test]
fn amplitude_over_330_is_shown_not_judged() {
    let mut r = reading(Position::CH, 0.0, 5.0, 280.0, 0.2);
    r.measurement.amplitude_deg = Some(335.0);
    let rep = evaluate(&[r]);
    only_facts(&rep);
    assert!(!rep.findings.iter().any(|f| f.evidence.contains("335")));
}

#[test]
fn positions_are_named_as_the_app_names_them() {
    assert_eq!(Position::H3.display_label(), "Crown Up (CU, 3H)");
    assert_eq!(Position::H12.display_label(), "Crown Right (CR, 12H)");
    assert_eq!(Position::H9.display_label(), "Crown Down (CD, 9H)");
    assert_eq!(Position::H6.display_label(), "Crown Left (CL, 6H)");
    assert_eq!(Position::CH.display_label(), "Dial Up (DU)");
    assert_eq!(Position::CB.display_label(), "Dial Down (DD)");
    // The JSON keeps Witschi's code alone.
    assert_eq!(Position::H3.label(), "Crown Up (3H)");
    assert_eq!(Position::CB.label(), "Dial Down (CB)");
}

/// The four 45° stops (#1473): named "1:30 Up (1H30)" everywhere, each at
/// its hour's angle, read from a name or a file name, and kept out of the
/// six Witschi positions so no six-position figure changes.
#[test]
fn the_45_degree_stops_are_named_placed_and_kept_out_of_the_six() {
    for (p, label, deg) in [
        (Position::H1h30, "1:30 Up (1H30)", 45.0),
        (Position::H4h30, "4:30 Up (4H30)", 135.0),
        (Position::H7h30, "7:30 Up (7H30)", 225.0),
        (Position::H10h30, "10:30 Up (10H30)", 315.0),
    ] {
        assert_eq!(p.label(), label);
        assert_eq!(p.display_label(), label);
        assert_eq!(p.top_deg(), Some(deg));
        assert!(p.is_vertical() && p.is_half_hour());
        assert!(!Position::ALL.contains(&p));
        assert_eq!(Position::parse(p.code()), Some(p));
        assert_eq!(Position::parse(p.name()), Some(p));
        assert_eq!(
            Position::from_file_name(&format!("ym42_{}_48000-01.flac", p.code())),
            Some(p)
        );
        assert_eq!(timegrapher_core::poise::hour_code(deg), p.code());
    }
    for (p, deg) in [
        (Position::H12, 0.0),
        (Position::H3, 90.0),
        (Position::H6, 180.0),
        (Position::H9, 270.0),
    ] {
        assert_eq!(p.top_deg(), Some(deg));
        assert_eq!(timegrapher_core::poise::hour_code(deg), p.code());
    }
    assert_eq!(Position::CH.top_deg(), None);
    assert_eq!(Position::CB.top_deg(), None);
    // The stand's order, 45° at a time the same way round.
    let turns: Vec<f64> = Position::UPRIGHT
        .iter()
        .map(|p| p.top_deg().unwrap())
        .collect();
    assert_eq!(turns, [270.0, 225.0, 180.0, 135.0, 90.0, 45.0, 0.0, 315.0]);
    assert_eq!(&Position::TEN[..6], &Position::ALL);
    assert_eq!(&Position::TEN[6..], &Position::HALF_HOURS);
    // A lower-case duration is still not a position.
    assert_eq!(Position::from_file_name("run_1h30.flac"), None);
}

#[test]
fn a_masked_stretch_is_left_out_of_the_readings() {
    // A bump of the stand: the beats run 400 s/d fast for ten seconds.
    let cfg = SynthConfig {
        duration_s: 60.0,
        rate_s_per_day: 5.0,
        snr_db: 26.0,
        ..Default::default()
    };
    let path = temp_wav("masked");
    let bump = |t: f64| {
        if (30.0..40.0).contains(&t) {
            400.0
        } else {
            0.0
        }
    };
    write_wav(&path, &generate(&cfg, |_| 280.0, bump)).unwrap();
    let mut log = analyze_file(&path, &StreamConfig::default(), |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    let whole = session::measure(&log, None, 20.0, f64::INFINITY);
    let masked = session::masked_spans(&[[29.0, 41.0], [40.0, 41.5], [9.0, 8.0]]);
    assert_eq!(masked, [(29.0, 41.5)], "cleaned and joined");
    session::mask_log(&mut log, &masked);
    let m = session::measure_masked(&log, None, &[], &masked, 20.0, f64::INFINITY);
    assert!(
        close(m.rate_s_per_day, 5.0, 3.0),
        "masked {:?}, whole {:?}",
        m.rate_s_per_day,
        whole.rate_s_per_day
    );
    assert!(
        !close(whole.rate_s_per_day, 5.0, 3.0),
        "{:?}",
        whole.rate_s_per_day
    );
    assert!((m.masked_s - 12.5).abs() < 1e-9);
    assert!(m
        .caveats
        .contains(&timegrapher_core::measure::Caveat::Masked { seconds: 12.5 }));
    assert!(!m
        .caveats
        .iter()
        .any(|c| matches!(c, timegrapher_core::measure::Caveat::BeatsMissing { .. })));
    let json = serde_json::to_value(&m).unwrap();
    assert_eq!(json["masked_s"], 12.5);
    assert_eq!(
        serde_json::to_value(&whole).unwrap().get("masked_s"),
        None,
        "left out when nothing is masked"
    );
}

#[test]
fn no_rate_window_takes_in_the_ragged_edge_after_a_mask() {
    // A watch at 5 s/d, 28,800 bph. For two seconds after the mask the
    // beats run 300 s/d fast: only a window that starts inside the mask
    // and reaches past its end, fitted on those two seconds alone, sees
    // that rate without the steady beats around it.
    let bph = 28_800;
    let period = timegrapher_core::timing::period_s(3600.0 / bph as f64, 5.0);
    let mask = (100.0, 203.0);
    let beats: Vec<timegrapher_core::beats::Beat> = (0..(240.0 / period) as i64)
        .map(|k| {
            let t = k as f64 * period;
            let fast = (t - 203.0).clamp(0.0, 2.0) * 300.0 / 86400.0;
            timegrapher_core::beats::Beat {
                index: k,
                time: t - if t < 205.0 { fast } else { 0.0 },
                quality: 1.0,
            }
        })
        .filter(|b| !(mask.0..mask.1).contains(&b.time))
        .collect();
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 44_100,
        duration_s: 240.0,
        bph,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let m = session::measure_masked(&log, None, &[], &[mask], 80.0, 232.0);
    // The 10 s windows that remain lie wholly on one side of the mask.
    let (p05, p95) = (
        m.rate_p05.expect("rate windows"),
        m.rate_p95.expect("rate windows"),
    );
    assert!((p05 - 5.0).abs() < 1.0, "10 s rates reach {p05} s/d");
    assert!((p95 - 5.0).abs() < 1.0, "10 s rates reach {p95} s/d");
}

#[test]
fn no_rate_window_takes_in_the_ragged_edge_after_a_break() {
    // The same watch, with the audio stopped from 100 s to 203 s of true
    // time: a break of 103 s at audio second 100. For two seconds after it
    // the beats run 300 s/d fast, seen only by a window that starts inside
    // the gap and reaches past its end.
    let bph = 28_800;
    let period = timegrapher_core::timing::period_s(3600.0 / bph as f64, 5.0);
    let brk = timegrapher_core::breaks::Break {
        audio_s: 100.0,
        gap_s: 103.0,
    };
    let beats: Vec<timegrapher_core::beats::Beat> = (0..(240.0 / period) as i64)
        .filter_map(|k| {
            let t = k as f64 * period;
            let fast = (t - 203.0).clamp(0.0, 2.0) * 300.0 / 86400.0;
            let t = t - if t < 205.0 { fast } else { 0.0 };
            let audio = if t < 100.0 {
                t
            } else if t >= 203.0 {
                t - brk.gap_s
            } else {
                return None;
            };
            Some(timegrapher_core::beats::Beat {
                index: k,
                time: audio,
                quality: 1.0,
            })
        })
        .collect();
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 44_100,
        duration_s: 240.0 - brk.gap_s,
        bph,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let m = session::measure_masked(&log, None, &[brk], &[], 80.0, 129.0);
    let (p05, p95) = (
        m.rate_p05.expect("rate windows"),
        m.rate_p95.expect("rate windows"),
    );
    assert!((p05 - 5.0).abs() < 1.0, "10 s rates reach {p05} s/d");
    assert!((p95 - 5.0).abs() < 1.0, "10 s rates reach {p95} s/d");
}

#[test]
fn no_rate_window_takes_in_the_ragged_edge_after_a_pause_in_a_clock_log() {
    // The pause of the break test, as an app take saves it: the break is
    // listed at the frame where the sound resumes, and the clock log, a
    // line every 10 s and one per block around the pause, writes its
    // first line after the pause one 10 ms block later, with the frames
    // counted to the end of that block. The clock fit takes the two lines
    // either side of the step as the recorder's pair at a pause and puts
    // its own break at the line at the pause.
    let bph = 28_800;
    let period = timegrapher_core::timing::period_s(3600.0 / bph as f64, 5.0);
    let (pause_s, gap_s, block_s) = (100.0, 103.0, 0.01);
    let brk = timegrapher_core::breaks::Break {
        audio_s: pause_s,
        gap_s,
    };
    let mut lines: Vec<(f64, f64)> = (1..=10)
        .map(|i| (i as f64 * 10.0, i as f64 * 10.0))
        .collect();
    lines.extend((0..4).map(|i| {
        let a = pause_s + block_s + i as f64 * 10.0;
        (a, a + gap_s)
    }));
    let mut clock = timegrapher_core::clock::ClockFit::new(&lines).unwrap();
    assert_eq!(clock.breaks.len(), 1);
    assert!((clock.breaks[0].audio_s - pause_s).abs() < 1e-9);
    // As `session` reads it: the clock fit's break matched to the listed one.
    clock.place_breaks(&[brk]);
    assert!((clock.breaks[0].audio_s - pause_s).abs() < 1e-9);
    // Then the same with a second pause of 0.3 s at 207 s of true time,
    // 4 s of sound after the first: too short for the clock fit to find,
    // so only its listed break marks it.
    for short in [None, Some(0.3)] {
        let short_at = pause_s + gap_s + 4.0;
        let beats: Vec<timegrapher_core::beats::Beat> = (0..(240.0 / period) as i64)
            .filter_map(|k| {
                let t = k as f64 * period;
                let fast = (t - 203.0).clamp(0.0, 2.0) * 300.0 / 86400.0;
                let t = t - if t < 205.0 { fast } else { 0.0 };
                let audio = if t < pause_s {
                    t
                } else if t < pause_s + gap_s {
                    return None;
                } else {
                    match short {
                        Some(g) if t >= short_at + g => t - gap_s - g,
                        Some(_) if t >= short_at => return None,
                        _ => t - gap_s,
                    }
                };
                Some(timegrapher_core::beats::Beat {
                    index: k,
                    time: audio,
                    quality: 1.0,
                })
            })
            .collect();
        let mut breaks = vec![brk];
        breaks.extend(short.map(|g| timegrapher_core::breaks::Break {
            audio_s: short_at - gap_s,
            gap_s: g,
        }));
        let log = timegrapher_core::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 44_100,
            duration_s: 240.0 - gap_s - short.unwrap_or(0.0),
            bph,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats,
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        };
        let m = session::measure_masked(&log, Some(&clock), &breaks, &[], 80.0, 129.0);
        let (p05, p95) = (
            m.rate_p05.expect("rate windows"),
            m.rate_p95.expect("rate windows"),
        );
        let rate = m.rate_s_per_day.expect("rate");
        assert!(
            (p05 - 5.0).abs() < 1.0,
            "{short:?}: 10 s rates reach {p05} s/d"
        );
        assert!(
            (p95 - 5.0).abs() < 1.0,
            "{short:?}: 10 s rates reach {p95} s/d"
        );
        assert!((rate - 5.0).abs() < 1.0, "{short:?}: rate {rate} s/d");
    }
}

#[test]
fn a_break_with_no_gap_keeps_its_single_cut() {
    // A restart with no time lost, as a jump the analysis found: from a
    // beat on, the sound runs 3 ms late and the watch at 10 s/d, not 5.
    // Only that one cut splits the fit, and every beat is in it.
    let bph = 28_800;
    let period = |r: f64| timegrapher_core::timing::period_s(3600.0 / bph as f64, r);
    let at = 500;
    let beats: Vec<timegrapher_core::beats::Beat> = (0..960)
        .map(|k| timegrapher_core::beats::Beat {
            index: k,
            time: if k < at {
                k as f64 * period(5.0)
            } else {
                at as f64 * period(5.0) + 0.003 + (k - at) as f64 * period(10.0)
            },
            quality: 1.0,
        })
        .collect();
    let jump = beats[at as usize].time;
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 44_100,
        duration_s: 120.0,
        bph,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: beats.clone(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let inside: Vec<_> = beats
        .iter()
        .filter(|b| b.time >= 20.0 && b.time < 110.0)
        .copied()
        .collect();
    let want = timegrapher_core::timing::fit_pieces(&inside, bph, &[jump - 1e-6]).unwrap();
    // A gap under 0 s, as the recorder can write, is taken as none.
    for gap_s in [0.0, -0.2] {
        let brk = timegrapher_core::breaks::Break {
            audio_s: jump,
            gap_s,
        };
        let m = session::measure_masked(&log, None, &[brk], &[], 20.0, 110.0);
        let rate = m.rate_s_per_day.expect("rate");
        assert!(
            (rate - want.rate_s_per_day).abs() < 1e-9,
            "gap {gap_s} s: rate {rate} s/d, one cut gives {} s/d",
            want.rate_s_per_day
        );
    }
}

#[test]
fn a_pause_at_either_end_of_a_reading_is_no_missing_beat() {
    // Every beat heard, 60 s either side of a pause of 1,000 s at audio
    // second 60, as when a position change is written at a pause. A
    // reading that ends or starts at the pause, or spans it, expects only
    // the beats of the time it listened.
    let bph = 28_800;
    let period = 3600.0 / bph as f64;
    let gap_s = 1000.0;
    let brk = timegrapher_core::breaks::Break {
        audio_s: 60.0,
        gap_s,
    };
    let beats: Vec<timegrapher_core::beats::Beat> = (0..960)
        .map(|k| timegrapher_core::beats::Beat {
            index: k + if k >= 480 { (gap_s / period) as i64 } else { 0 },
            time: k as f64 * period,
            quality: 1.0,
        })
        .collect();
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 44_100,
        duration_s: 120.0,
        bph,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    // No clock, a steady correction, and a clock log that holds the pause
    // with its break moved to the listed one, as `session` reads it.
    let lines: Vec<(f64, f64)> = (0..=12)
        .map(|i| {
            let a = i as f64 * 10.0;
            (a, a + if a >= 60.0 { gap_s } else { 0.0 })
        })
        .collect();
    let mut logged = timegrapher_core::clock::ClockFit::new(&lines).unwrap();
    logged.place_breaks(&[brk]);
    let clocks = [None, session::fixed_clock(0.0, 120.0), Some(logged)];
    for (c, clock) in clocks.iter().enumerate() {
        for (from, to) in [(0.0, 60.0), (60.0, 120.0), (0.0, 120.0)] {
            let m = session::measure_masked(&log, clock.as_ref(), &[brk], &[], from, to);
            assert!(
                m.clean_fraction > 0.99,
                "clock {c}, {from}-{to} s: {} of the beats expected",
                m.clean_fraction
            );
            assert!(
                !m.caveats.iter().any(|k| matches!(
                    k,
                    timegrapher_core::measure::Caveat::BeatsMissing { .. }
                        | timegrapher_core::measure::Caveat::ShortSpan { .. }
                )),
                "clock {c}, {from}-{to} s: {:?}",
                m.caveats
            );
        }
    }
}

#[test]
fn a_reversed_stretch_reads_as_empty_rather_than_panicking() {
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 44_100,
        duration_s: 60.0,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..480)
            .map(|k| timegrapher_core::beats::Beat {
                index: k,
                time: k as f64 * 0.125,
                quality: 1.0,
            })
            .collect(),
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    for (from, to) in [(0.0, -20.0), (-20.0, -19.0), (30.0, 10.0)] {
        let m = session::measure_masked(&log, None, &[], &[], from, to);
        assert!(m.rate_s_per_day.is_none(), "{from}-{to} s");
        assert_eq!(m.beats, 0, "{from}-{to} s");
    }
    // A start that is not a number reads from the start.
    let m = session::measure_masked(&log, None, &[], &[], f64::NAN, 10.0);
    assert!(m.beats > 0);
}

#[test]
fn a_clock_step_no_listed_pause_explains_is_cut() {
    // The system clock steps 1 s forward at audio second 98 with no pause
    // in the sound: the log has a line at the step, so the clock fit's
    // break sits there, and no listed break moves it. The beats run on
    // unbroken, so one fit across the step reads the 1 s as the watch
    // falling behind. First with nothing listed, the log running to 160 s;
    // then with a listed pause of 0.3 s at 100 s, too short for the clock
    // fit, the log ending at 100 s.
    let bph = 28_800;
    let period = timegrapher_core::timing::period_s(3600.0 / bph as f64, 5.0);
    for short in [None, Some(0.3)] {
        let mut lines: Vec<(f64, f64)> = (0..10)
            .map(|i| (i as f64 * 10.0, i as f64 * 10.0))
            .collect();
        lines.push((98.0, 99.0));
        let end = if short.is_some() { 100.0 } else { 160.0 };
        lines.extend(
            (0..)
                .map(|i| 100.0 + i as f64 * 10.0)
                .take_while(|&a| a <= end)
                .map(|a| (a, a + 1.0)),
        );
        let mut clock = timegrapher_core::clock::ClockFit::new(&lines).unwrap();
        let listed: Vec<timegrapher_core::breaks::Break> = short
            .iter()
            .map(|&gap_s| timegrapher_core::breaks::Break {
                audio_s: 100.0,
                gap_s,
            })
            .collect();
        clock.place_breaks(&listed);
        // The step's break, and no other: the short listed pause has no log
        // entry after it for the clock fit to take a break at.
        assert_eq!(clock.breaks.len(), 1, "{:?}", clock.breaks);
        assert!((clock.breaks[0].audio_s - 98.0).abs() < 1e-9);
        assert!((clock.breaks[0].gap_s - 1.0).abs() < 1e-6);
        let g = short.unwrap_or(0.0);
        let beats: Vec<timegrapher_core::beats::Beat> = (0..(156.0 / period) as i64)
            .filter_map(|k| {
                let t = k as f64 * period;
                if (100.0..100.0 + g).contains(&t) {
                    return None;
                }
                Some(timegrapher_core::beats::Beat {
                    index: k,
                    time: if t < 100.0 { t } else { t - g },
                    quality: 1.0,
                })
            })
            .collect();
        let log = timegrapher_core::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 44_100,
            duration_s: 156.0 - g,
            bph,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats,
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        };
        let m = session::measure_masked(&log, Some(&clock), &listed, &[], 80.0, 150.0);
        let rate = m.rate_s_per_day.expect("rate");
        assert!((rate - 5.0).abs() < 0.01, "{short:?}: rate {rate} s/d");
    }
}

#[test]
fn a_stretch_of_exactly_ten_seconds_is_heard() {
    // Perfect beats at 28,800 bph over exactly 10 s, and just either side
    // of it (issue #228): with no beat at or after the 10 s window's end,
    // the stretch still has one whole window, so its scatter is measured
    // and the watch is heard. Before, 10 s exactly read "no watch heard".
    for duration in [9.999_f64, 10.0, 10.125, 20.0] {
        let log = timegrapher_core::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s: duration,
            bph: 28_800,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats: (0..)
                .take_while(|&i| i as f64 * 0.125 < duration)
                .map(|i| timegrapher_core::beats::Beat {
                    index: i,
                    time: i as f64 * 0.125,
                    quality: 1.0,
                })
                .collect(),
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        };
        let m = session::measure(&log, None, 0.0, duration);
        assert!(m.watch_heard, "{duration} s: {:?}", m.caveats);
        if duration < 10.0 {
            // Under 10 s of sound whose beats' sound can't be judged (no
            // snippets) there is no verdict yet, so no rate (#2014; Norm's
            // rule, Peter's OK on #2017).
            assert_eq!(m.rate_s_per_day, None, "{duration} s");
            continue;
        }
        assert!(m.rate_s_per_day.unwrap().abs() < 1e-6, "{duration} s");
        if duration >= 10.0 {
            assert!(m.jitter_us.is_some(), "{duration} s");
        }
    }
}

#[test]
fn a_takes_positions_table_reads_each_position_marked() {
    // Dial up for 40 s at +5 s/d, then crown up for 40 s at +25 s/d, with
    // a moment of crown down between them too short to read.
    let cfg = SynthConfig {
        duration_s: 90.0,
        rate_s_per_day: 5.0,
        snr_db: 26.0,
        ..Default::default()
    };
    let path = temp_wav("positions-table");
    let faster = |t: f64| if t >= 48.0 { 20.0 } else { 0.0 };
    write_wav(&path, &generate(&cfg, |_| 280.0, faster)).unwrap();
    let log = analyze_file(&path, &StreamConfig::default(), |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    let stretches = [
        (Position::CH, 2.0, 42.0),
        (Position::H9, 43.0, 47.0),
        (Position::H3, 50.0, 90.0),
    ];
    // Five seconds of dial up masked: its duration leaves them out.
    let masked = [(20.0, 25.0)];
    let t = session::positions_table(
        (&log, None, &[], &masked),
        &[],
        &stretches,
        session::POSITION_MIN_S,
    );
    let row = |p: Position| t.rows.iter().find(|r| r.position == p).unwrap();
    assert_eq!(t.rows.len(), 6);
    let du = row(Position::CH);
    assert!((du.duration_s - 35.0).abs() < 1e-9, "{}", du.duration_s);
    let du_rate = du.measurement.as_ref().unwrap().rate_s_per_day;
    assert!(close(du_rate, 5.0, 3.0), "{du_rate:?}");
    let cu_rate = row(Position::H3)
        .measurement
        .as_ref()
        .unwrap()
        .rate_s_per_day;
    assert!(close(cu_rate, 25.0, 3.0), "{cu_rate:?}");
    let cd = row(Position::H9);
    assert!((cd.duration_s - 4.0).abs() < 1e-9 && cd.measurement.is_none());
    let dd = row(Position::CB);
    assert!(dd.duration_s == 0.0 && dd.measurement.is_none());
    // The largest difference is over the two positions read.
    let d = t.indices.d_rate.unwrap();
    assert!((d.abs() - 20.0).abs() < 4.0, "{d}");
    // The averages and the largest differences of amplitude and beat
    // error are over the same two positions.
    let (du_m, cu_m) = (
        du.measurement.as_ref().unwrap(),
        row(Position::H3).measurement.as_ref().unwrap(),
    );
    let both =
        |f: &dyn Fn(&session::Measurement) -> Option<f64>| (f(du_m).unwrap(), f(cu_m).unwrap());
    let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-9;
    let (a, b) = both(&|m| m.rate_s_per_day);
    assert!(near(t.indices.x, (a + b) / 2.0));
    let (a, b) = both(&|m| m.amplitude_deg);
    assert!(near(t.indices.amplitude_mean, (a + b) / 2.0));
    assert!(near(t.indices.d_amplitude, (a - b).abs()));
    let (a, b) = both(&|m| m.beat_error());
    assert!(near(t.indices.beat_error_mean, (a + b) / 2.0));
    assert!(near(t.indices.d_beat_error, (a - b).abs()));

    // A position marked twice is read as one, the time between left out.
    let twice = [(Position::CH, 2.0, 20.0), (Position::CH, 26.0, 42.0)];
    let t = session::positions_table((&log, None, &[], &[]), &[], &twice, session::POSITION_MIN_S);
    let du = &t.rows[0];
    assert!((du.duration_s - 34.0).abs() < 1e-9, "{}", du.duration_s);
    assert!(close(
        du.measurement.as_ref().unwrap().rate_s_per_day,
        5.0,
        3.0
    ));
    assert!(t.indices.d_rate.is_none(), "one position: no difference");
    assert!(t.indices.d_amplitude.is_none() && t.indices.d_beat_error.is_none());
}

/// Stretches read together leave out the time between them and the masks,
/// counting a mask over that time once; no stretches read nothing.
#[test]
fn stretches_read_together_count_masked_time_once() {
    let cfg = SynthConfig {
        duration_s: 45.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let path = temp_wav("read-together");
    write_wav(&path, &generate(&cfg, |_| 280.0, |_| 0.0)).unwrap();
    let log = analyze_file(&path, &StreamConfig::default(), |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    let spans = [(2.0, 20.0), (26.0, 42.0)];
    // A mask from 15 s to 30 s covers the 6 s between the stretches too.
    let m = session::measure_together(&log, None, &[], &[(15.0, 30.0)], (&spans, &[])).unwrap();
    assert!((m.masked_s - 15.0).abs() < 1e-9, "{}", m.masked_s);
    // Its caveat says what was masked by hand inside the stretches: 15 s
    // to 20 s and 26 s to 30 s (#1228).
    let said: Vec<f64> = m
        .caveats
        .iter()
        .filter_map(|c| match c {
            timegrapher_core::measure::Caveat::Masked { seconds } => Some(*seconds),
            _ => None,
        })
        .collect();
    assert_eq!(said.len(), 1, "{:?}", m.caveats);
    assert!((said[0] - 9.0).abs() < 1e-9, "{said:?}");
    // With no hand masks, the time between is left out with no caveat.
    let m = session::measure_together(&log, None, &[], &[], (&spans, &[])).unwrap();
    assert!((m.masked_s - 6.0).abs() < 1e-9, "{}", m.masked_s);
    let masked_caveat = |c: &timegrapher_core::measure::Caveat| {
        matches!(c, timegrapher_core::measure::Caveat::Masked { .. })
    };
    assert!(!m.caveats.iter().any(masked_caveat), "{:?}", m.caveats);
    assert!(close(m.rate_s_per_day, 5.0, 3.0), "{:?}", m.rate_s_per_day);
    assert!(session::measure_together(&log, None, &[], &[], (&[], &[])).is_none());
}

/// A break the recorder wrote with a gap under 0 s (its timestamps put the
/// first sound after a pause before the last one before it) is read as a
/// break of no time: true time doesn't run backwards.
#[test]
fn a_break_with_a_gap_under_zero_reads_as_no_gap() {
    use timegrapher_core::breaks::Break;
    use timegrapher_core::scenarios;
    let s = scenarios::find("control").unwrap();
    let log = scenarios::beat_log(&s, 5);
    let at = |gap_s| {
        let breaks = [Break {
            audio_s: 1800.0,
            gap_s,
        }];
        serde_json::to_value(session::measure_masked(
            &log,
            None,
            &breaks,
            &[],
            0.0,
            3600.0,
        ))
        .unwrap()
    };
    let (mut under, mut none) = (at(-0.5), at(0.0));
    // Everything but the breaks listed as given.
    under["breaks"] = serde_json::Value::Null;
    none["breaks"] = serde_json::Value::Null;
    assert_eq!(under, none);
}

/// A rate that switches between two levels is found in the take's 10 s
/// rate samples, at its two levels.
#[test]
fn a_rate_switching_between_two_levels_is_found_in_its_samples() {
    use timegrapher_core::scenarios::{beat_log, Scenario};
    let s = Scenario {
        name: "two-rates",
        summary: "",
        expect: "",
        finds: &[],
        duration_s: 3600.0,
        rate: Box::new(|t| {
            if (t / 300.0) as i64 % 2 == 0 {
                0.0
            } else {
                8.0
            }
        }),
        amplitude: Box::new(|_| 270.0),
        beat_error: Box::new(|_| 0.4),
    };
    let log = beat_log(&s, 3);
    let m = session::measure_masked(&log, None, &[], &[], 0.0, log.duration_s);
    let r = &m.rate_states;
    assert!(r.two_levels, "{r:?}");
    assert!(r.low.abs() < 1.5, "{r:?}");
    assert!((r.high - 8.0).abs() < 1.5, "{r:?}");
}

/// A rate cycle of the given period, tied to the given wheel, that explains
/// 0.3 of the variation.
fn cycle(period_s: f64, wheel: Option<&str>) -> Cycle {
    Cycle {
        series: "rate",
        period_s,
        size: 2.0,
        size_unit: "s/d",
        significance: 8.0,
        beyond_simulated: false,
        explained: 0.3,
        wheel: wheel.map(str::to_string),
        nearest_wheel: None,
        fraction_of: None,
        harmonic_of: None,
        note: None,
    }
}

/// A rate cycle, found in the beat timing, is given no share of the
/// variation (a real escape wheel line read "0% of the variation", #2100);
/// an amplitude cycle keeps its share. Each rate line names its quantity,
/// written one place finer than its figure, and the reason for ms is said
/// once (Norm on #2100).
#[test]
fn rate_cycles_name_their_quantity_and_give_no_share() {
    let mut r = reading(Position::CH, 2.0, 3.0, 280.0, 0.3);
    let amp = Cycle {
        series: "amplitude",
        size: 7.83,
        size_unit: "deg",
        ..cycle(60.1, Some("fourth wheel"))
    };
    let escape = Cycle {
        size: 0.1034,
        size_unit: "ms",
        ..cycle(5.0, Some("escape wheel"))
    };
    let slow = Cycle {
        size: 3.041,
        nearest_wheel: Some(("fourth wheel".into(), 8.0)),
        ..cycle(64.9, None)
    };
    r.cycles = vec![escape, amp, slow];
    assert_eq!(
        session::timing_swing_note(std::slice::from_ref(&r)),
        Some(session::timing_swing_text())
    );
    let rep = evaluate(&[r]);
    let of = |code: &str| -> Vec<&str> {
        rep.findings
            .iter()
            .filter(|f| f.code == code)
            .map(|f| f.evidence.as_str())
            .collect()
    };
    let wheel = of("cycle_wheel");
    assert_eq!(wheel.len(), 2, "{wheel:?}");
    let rate = wheel.iter().find(|e| e.starts_with("rate")).unwrap();
    assert!(
        rate.contains("(timing swing 0.103 ms peak to peak)"),
        "{rate}"
    );
    assert!(!rate.contains("of the variation"), "{rate}");
    let amp = wheel.iter().find(|e| e.starts_with("amplitude")).unwrap();
    assert!(
        amp.contains("(7.8° peak to peak, 30% of the variation)"),
        "{amp}"
    );
    let other = of("cycle_other");
    assert_eq!(other.len(), 1, "{other:?}");
    assert!(
        other[0].contains("(rate swing 3.04 s/d peak to peak)"),
        "{}",
        other[0]
    );
    assert!(
        other[0].contains("; nearest is the fourth wheel, +8.0% off"),
        "{}",
        other[0]
    );
    assert!(session::timing_swing_text().contains("shorter than 30 s"));
}

/// With no cycle sized in ms in a finding, the reason for ms is not said:
/// not for none, not for one in a reading with no watch heard (it gives no
/// cycle finding), and not for an ms harmonic folded into its longer cycle.
#[test]
fn no_timing_swing_no_note() {
    let mut r = reading(Position::CH, 2.0, 3.0, 280.0, 0.3);
    r.cycles = vec![cycle(60.19, Some("fourth wheel"))];
    assert_eq!(session::timing_swing_note(std::slice::from_ref(&r)), None);
    let ms = |period_s: f64| Cycle {
        size: 0.1,
        size_unit: "ms",
        explained: 0.1,
        ..cycle(period_s, None)
    };
    let mut unheard = reading(Position::CH, 2.0, 3.0, 280.0, 0.3);
    unheard.measurement.watch_heard = false;
    unheard.cycles = vec![ms(5.0)];
    assert_eq!(session::timing_swing_note(&[unheard]), None);
    let mut folded = r.clone();
    folded.cycles.push(Cycle {
        harmonic_of: Some(Harmonic {
            period_s: 60.19,
            n: 4,
        }),
        ..ms(15.05)
    });
    assert_eq!(session::timing_swing_note(&[folded]), None);
}

/// A cycle tied to a wheel is reported with the wheel, a cycle core marks
/// as a harmonic of it is folded into it, and a cycle tied to no wheel is
/// reported on its own.
#[test]
fn cycles_are_reported_by_wheel_with_their_harmonics_folded_in() {
    let mut r = reading(Position::CH, 2.0, 3.0, 280.0, 0.3);
    // Core marks 30.5 s as the second harmonic of 60.19 s, though their
    // ratio, 1.97, is more than 1% from 2 (#762).
    let half = Cycle {
        harmonic_of: Some(Harmonic {
            period_s: 60.19,
            n: 2,
        }),
        ..cycle(30.5, None)
    };
    r.cycles = vec![cycle(60.19, Some("fourth wheel")), half, cycle(7.3, None)];
    let rep = evaluate(&[r]);
    let of = |code: &str| -> Vec<&str> {
        rep.findings
            .iter()
            .filter(|f| f.code == code)
            .map(|f| f.evidence.as_str())
            .collect()
    };
    let wheel = of("cycle_wheel");
    assert_eq!(wheel.len(), 1, "{wheel:?}");
    assert!(
        wheel[0].contains("also at whole fractions of the turn (30.50 s)"),
        "{}",
        wheel[0]
    );
    let other = of("cycle_other");
    assert_eq!(other.len(), 1, "{other:?}");
    assert!(other[0].contains("every 7.30 s"), "{}", other[0]);
    // Only core's mark folds a cycle in: an unmarked one at half a
    // wheel's turn is its own, and a marked one folds into a cycle tied
    // to no wheel too.
    let mut r = reading(Position::CH, 2.0, 3.0, 280.0, 0.3);
    let third = Cycle {
        harmonic_of: Some(Harmonic {
            period_s: 21.9,
            n: 3,
        }),
        ..cycle(7.3, None)
    };
    r.cycles = vec![
        cycle(60.0, Some("fourth wheel")),
        cycle(30.0, None),
        cycle(21.9, None),
        third,
    ];
    let rep = evaluate(&[r]);
    let of = |code: &str| -> Vec<&str> {
        rep.findings
            .iter()
            .filter(|f| f.code == code)
            .map(|f| f.evidence.as_str())
            .collect()
    };
    assert_eq!(of("cycle_wheel").len(), 1);
    let other = of("cycle_other");
    assert_eq!(other.len(), 2, "{other:?}");
    assert!(other[0].contains("every 30.00 s"), "{}", other[0]);
    assert!(
        other[1].contains("every 21.90 s")
            && other[1].ends_with("whole fractions of its period (7.30 s)"),
        "{}",
        other[1]
    );
    // A marked line that explains more than the line it is a harmonic of
    // is reported in its own right, the mark a note, never folded away.
    let mut r = reading(Position::CH, 2.0, 3.0, 280.0, 0.3);
    let strong = Cycle {
        explained: 0.6,
        harmonic_of: Some(Harmonic {
            period_s: 240.2,
            n: 8,
        }),
        ..cycle(30.0, None)
    };
    r.cycles = vec![strong, cycle(240.2, None)];
    let rep = evaluate(&[r]);
    let other: Vec<&str> = rep
        .findings
        .iter()
        .filter(|f| f.code == "cycle_other")
        .map(|f| f.evidence.as_str())
        .collect();
    assert_eq!(other.len(), 2, "{other:?}");
    assert!(
        other[0].contains("every 30.00 s")
            && other[0].ends_with("at 1/8 of the 240.20 s rate cycle, a weaker line"),
        "{}",
        other[0]
    );
    assert!(!other[1].contains("whole fractions"), "{}", other[1]);
}

/// A wheel's own line keeps its row though it is marked, weaker, as a
/// harmonic of a longer line.
#[test]
fn a_wheels_own_line_is_never_folded_into_another() {
    let mut r = reading(Position::CH, 2.0, 3.0, 280.0, 0.3);
    let wheel = Cycle {
        explained: 0.1,
        harmonic_of: Some(Harmonic {
            period_s: 240.0,
            n: 4,
        }),
        ..cycle(60.0, Some("fourth wheel"))
    };
    r.cycles = vec![wheel, cycle(240.0, None)];
    let rep = evaluate(&[r]);
    let wheel: Vec<&str> = rep
        .findings
        .iter()
        .filter(|f| f.code == "cycle_wheel")
        .map(|f| f.evidence.as_str())
        .collect();
    assert_eq!(wheel.len(), 1, "{wheel:?}");
    assert!(
        wheel[0].contains("at 1/4 of the 240.00 s rate cycle, a stronger line"),
        "{}",
        wheel[0]
    );
}

/// A reading's beat error is from the unlock where it was found, else from
/// the drop, as a size.
#[test]
fn a_readings_beat_error_is_the_unlocks_else_the_drops() {
    assert_eq!(session::beat_error_size(Some(-0.4), Some(0.3)), Some(0.4));
    assert_eq!(session::beat_error_size(None, Some(-0.3)), Some(0.3));
    assert_eq!(session::beat_error_size(None, None), None);
}

#[test]
fn a_listed_pause_the_clock_log_did_not_see_is_said() {
    // A 30 s pause listed at 100 s that the clock log, a line every 10 s
    // with no step, does not show: the reading names it, and the rate is
    // read on through it as the log has it (#646).
    let bph = 28_800;
    let period = timegrapher_core::timing::period_s(3600.0 / bph as f64, 5.0);
    let beats: Vec<timegrapher_core::beats::Beat> = (0..(240.0 / period) as i64)
        .map(|k| timegrapher_core::beats::Beat {
            index: k,
            time: k as f64 * period,
            quality: 1.0,
        })
        .collect();
    let log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 44_100,
        duration_s: 240.0,
        bph,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats,
        amplitude_windows: Vec::new(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let lines: Vec<(f64, f64)> = (0..=24)
        .map(|i| (i as f64 * 10.0, i as f64 * 10.0))
        .collect();
    let clock = timegrapher_core::clock::ClockFit::new(&lines).unwrap();
    assert!(clock.breaks.is_empty());
    let brk = [timegrapher_core::breaks::Break {
        audio_s: 100.0,
        gap_s: 30.0,
    }];
    let unseen = timegrapher_core::measure::Caveat::PausesUnseen { count: 1 };
    let m = session::measure_masked(&log, Some(&clock), &brk, &[], 20.0, 230.0);
    assert!(m.caveats.contains(&unseen), "{:?}", m.caveats);
    let rate = m.rate_s_per_day.expect("rate");
    assert!((rate - 5.0).abs() < 0.1, "rate {rate} s/d");
    // With no clock log the listed gap is all there is to go on.
    let m = session::measure_masked(&log, None, &brk, &[], 20.0, 230.0);
    assert!(!m.caveats.contains(&unseen), "{:?}", m.caveats);
    // Outside the stretch, it is not this reading's.
    let m = session::measure_masked(&log, Some(&clock), &brk, &[], 120.0, 230.0);
    assert!(!m.caveats.contains(&unseen), "{:?}", m.caveats);
}

/// A listed gap shorter than a step the clock log can show (sound a
/// glitch lost, #2605) counts where the log spans it, and is not said to
/// be unseen; one the log could show and doesn't still is (#646).
#[test]
fn a_listed_gap_too_short_for_the_clock_log_to_show_counts() {
    let lines: Vec<(f64, f64)> = (0..=24)
        .map(|i| (i as f64 * 10.0, i as f64 * 10.0))
        .collect();
    let clock = timegrapher_core::clock::ClockFit::new(&lines).unwrap();
    let at = |gap_s: f64| timegrapher_core::breaks::Break {
        audio_s: 100.0,
        gap_s,
    };
    let short = at(0.011);
    assert!(clock.keeps_gap(&short));
    assert_eq!(clock.unseen(&[short]), 0);
    let kept = timegrapher_core::breaks::as_kept(&[short], Some(&clock));
    assert_eq!(kept[0].gap_s, 0.011);
    let shown = at(timegrapher_core::breaks::MIN_GAP_S);
    assert!(!clock.keeps_gap(&shown));
    assert_eq!(clock.unseen(&[shown]), 1);
    // A negative gap (a clock stepped back) is judged by the log as
    // before: not kept where it spans it.
    assert!(!clock.keeps_gap(&at(-0.011)));
}

/// A hole in a run read in stretches is left out as a mask is: its beats
/// and every window reaching into it, merged with the masks by hand, and
/// each stretch left out cut at both ends (#1156).
#[test]
fn a_hole_is_left_out_and_cut_like_a_mask() {
    use timegrapher_core::amplitude::AmplitudeWindow;
    use timegrapher_core::breaks::Break;
    let window = |start_s: f64| AmplitudeWindow {
        start_s,
        end_s: start_s + 2.0,
        even_deg: Some(280.0),
        odd_deg: Some(280.0),
        beat_error_ms: None,
        beat_error_unlock_ms: None,
        even_unlock_ms: None,
        odd_unlock_ms: None,
        even_drop_ms: None,
        odd_drop_ms: None,
        extra: None,
        sound_1: [f32::NAN; 2],
    };
    let mut log = timegrapher_core::stream::BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: 100.0,
        bph: 28800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..800)
            .map(|index| timegrapher_core::beats::Beat {
                index,
                time: index as f64 / 8.0,
                quality: 1.0,
            })
            .collect(),
        amplitude_windows: (0..50).map(|k| window(k as f64 * 2.0)).collect(),
        clipped_beats: Vec::new(),
        clipped_samples: 0,
        jumps: Vec::new(),
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    };
    let mut breaks = vec![Break {
        audio_s: 90.0,
        gap_s: 3.0,
    }];
    let mut masked = vec![(10.0, 15.0)];
    session::leave_out(&mut log, &mut breaks, &mut masked, &[(41.0, 50.0)]);
    assert!(!log.beats.iter().any(|b| b.time > 41.0 && b.time < 50.0));
    assert!(log
        .amplitude_windows
        .iter()
        .all(|w| w.end_s <= 41.0 || w.start_s >= 50.0));
    assert!(session::window_in_mask(&[(41.0, 50.0)], &window(40.0)));
    assert!(!session::window_in_mask(&[(41.0, 50.0)], &window(50.0)));
    assert_eq!(masked, [(10.0, 15.0), (41.0, 50.0)]);
    let at: Vec<f64> = breaks.iter().map(|b| b.audio_s).collect();
    assert_eq!(at, [10.0, 15.0, 41.0, 50.0, 90.0]);
    // Only the masks by hand: nothing more taken out of the log.
    let beats = log.beats.len();
    let mut breaks = Vec::new();
    session::leave_out(&mut log, &mut breaks, &mut masked, &[]);
    assert_eq!(log.beats.len(), beats);
    assert_eq!(breaks.len(), 4);
}

/// A cycle whose false-alarm chance lies past the simulated null's range
/// says so instead of quoting the tail's extrapolation; one within it
/// keeps its number (#1243).
#[test]
fn a_cycle_beyond_the_simulated_range_says_so() {
    let mut r = reading(Position::CH, 2.0, 3.0, 280.0, 0.3);
    let beyond = Cycle {
        significance: 87.0,
        beyond_simulated: true,
        ..cycle(5.0, None)
    };
    r.cycles = vec![beyond, cycle(7.3, None)];
    let rep = evaluate(&[r]);
    let other: Vec<&str> = rep
        .findings
        .iter()
        .filter(|f| f.code == "cycle_other")
        .map(|f| f.evidence.as_str())
        .collect();
    assert_eq!(other.len(), 2, "{other:?}");
    let five = other.iter().find(|e| e.contains("every 5.00 s")).unwrap();
    assert!(
        five.contains("false-alarm chance under 0.0003, beyond the simulated range"),
        "{five}"
    );
    assert!(!five.contains("1e-87"), "{five}");
    let seven = other.iter().find(|e| e.contains("every 7.30 s")).unwrap();
    assert!(seven.contains("false-alarm chance 1e-8"), "{seven}");
}

/// Clipped beats in a masked stretch are left out with its other beats.
#[test]
fn a_mask_leaves_out_its_clipped_beats() {
    let cfg = SynthConfig {
        duration_s: 30.0,
        ..Default::default()
    };
    let mut log = log_of(&cfg, 280.0, "mask-clipped");
    log.clipped_beats = vec![5.0, 15.0, 25.0];
    session::mask_log(&mut log, &[(10.0, 20.0)]);
    assert_eq!(log.clipped_beats, vec![5.0, 25.0]);
}

/// States of wind 0.1 h apart are two states, as the wind is keyed to
/// tenths of an hour.
#[test]
fn states_of_wind_a_tenth_of_an_hour_apart_are_kept_apart() {
    let a = reading(Position::CH, 0.0, 2.0, 280.0, 0.1);
    let b = Reading {
        wind_h: Some(0.1),
        ..a.clone()
    };
    let rep = evaluate(&[a, b]);
    let winds: Vec<Option<f64>> = rep.states.iter().map(|s| s.wind_h).collect();
    assert_eq!(winds, vec![Some(0.0), Some(0.1)]);
}

/// The largest isochronism leaves crown right (12H) out (NIHS 93-10);
/// the largest over all positions takes it in.
#[test]
fn the_largest_isochronism_leaves_crown_right_out() {
    let at = |p: Position, wind_h: f64, rate: f64| {
        let mut r = reading(p, wind_h, 2.0, 280.0, 0.1);
        r.measurement.rate_s_per_day = Some(rate);
        r
    };
    let readings = [
        at(Position::CH, 0.0, 2.0),
        at(Position::CH, 24.0, 5.0),
        at(Position::H12, 0.0, 2.0),
        at(Position::H12, 24.0, 12.0),
    ];
    let rep = evaluate(&readings);
    assert!(close(rep.im, 3.0, 1e-9), "{:?}", rep.im);
    assert!(close(rep.im_all, 10.0, 1e-9), "{:?}", rep.im_all);
}

/// Two states of wind change as any two tests do (Norm 268 on #4878): with
/// one rate corrected for the sound card's clock and the other not, there is
/// no rate change, nor Im, Im* or Ie over it, and the other changes stand.
#[test]
fn a_rate_corrected_at_one_wind_alone_has_no_change() {
    use timegrapher_core::session::NoChange;
    use timegrapher_core::take::{ClockApplied, ClockFrom};
    let at = |p: Position, wind_h: f64, corrected: bool| {
        let mut r = reading(p, wind_h, 2.0, 280.0 - wind_h, 0.1);
        r.measurement.clock_applied = corrected.then_some(ClockApplied {
            from: ClockFrom::Usb,
            ppm: 20.0,
            sd: None,
        });
        r
    };
    let of = |right_at_full: bool| {
        evaluate(&[
            at(Position::CH, 0.0, true),
            at(Position::CH, 24.0, true),
            at(Position::H12, 0.0, right_at_full),
            at(Position::H12, 24.0, true),
        ])
    };
    let both = of(true);
    assert!(both.im.is_some() && both.im_all.is_some() && both.ie.is_some());
    assert!(both.no_change.is_empty());
    let one = of(false);
    assert_eq!((one.im, one.im_all, one.ie), (both.im, None, None));
    let [up, right] = one.isochronism.as_slice() else {
        panic!("{:?}", one.isochronism)
    };
    assert_eq!(up.rate_change, both.isochronism[0].rate_change);
    assert_eq!(right.rate_change, None);
    assert!(right.amplitude_change.is_some() && right.beat_error_change.is_some());
    assert_eq!(
        one.no_change,
        [(NoChange::OneCorrected, vec![Position::H12])]
    );
    let json = serde_json::to_value(&one).unwrap();
    assert!(json["isochronism"][1]["rate_change"].is_null() && json["ie"].is_null());
    assert!(json.get("no_change").is_none(), "said in the text alone");
}

/// A session's charts draw the full-wind figure beside a later state's only
/// where the two compare, each state by what it was read on, the 45° stops
/// too (Norm 268 on #4890). All of it is read at the session's one lift, so
/// the amplitudes compare.
#[test]
fn a_sessions_charts_draw_only_the_full_wind_rates_that_compare() {
    use timegrapher_core::take::{ClockApplied, ClockFrom};
    let at = |p: Position, wind_h: f64, corrected: bool| {
        let mut r = reading(p, wind_h, 2.0, 280.0 - wind_h, 0.1);
        r.measurement.clock_applied = corrected.then_some(ClockApplied {
            from: ClockFrom::Usb,
            ppm: 20.0,
            sd: None,
        });
        r
    };
    let of = [Position::CH, Position::H12, Position::H1h30];
    let mut readings = Vec::new();
    for (wind_h, corrected) in [
        (0.0, [true, true, true]),
        (12.0, [true, true, false]),
        (24.0, [true, false, true]),
    ] {
        readings.extend(of.iter().zip(corrected).map(|(p, c)| at(*p, wind_h, c)));
    }
    let rep = evaluate(&readings);
    let drawn: Vec<_> = (rep.position_lines.iter())
        .map(|st| {
            [&st.rate, &st.amplitude].map(|line| {
                of.map(|p| {
                    let lane = line.lanes.iter().find(|l| l.position == p.common());
                    lane.unwrap().full_wind.is_some()
                })
            })
        })
        .collect();
    assert_eq!(
        drawn,
        [
            [[false; 3], [false; 3]],
            [[true, true, false], [true; 3]],
            [[true, false, true], [true; 3]],
        ]
    );
}

/// Read at 28,800 beats per hour at full wind and at 21,600 a day later, a
/// position has no change of any kind, as in any two tests (Norm 268 on
/// #4878); one read at one beat rate has all three.
#[test]
fn a_position_read_at_two_beat_rates_has_no_change() {
    use timegrapher_core::session::NoChange;
    let at = |p: Position, wind_h: f64, bph: u32| {
        let mut r = reading(p, wind_h, 2.0, 280.0 - wind_h, 0.1);
        (r.bph, r.bph_set) = (bph, Some(bph));
        r
    };
    let rep = evaluate(&[
        at(Position::CH, 0.0, 28_800),
        at(Position::CH, 24.0, 28_800),
        at(Position::H12, 0.0, 28_800),
        at(Position::H12, 24.0, 21_600),
    ]);
    let changes: Vec<_> = (rep.isochronism.iter())
        .map(|i| [i.rate_change, i.amplitude_change, i.beat_error_change].map(|c| c.is_some()))
        .collect();
    assert_eq!(changes, [[true; 3], [false; 3]]);
    assert_eq!(rep.no_change, [(NoChange::BeatRates, vec![Position::H12])]);
}

/// A test of chosen positions is evaluated over them, at both states of
/// wind: Norm 262's known answer on #3705, with no Im or Ie, though Dial
/// Down was read in both. The six are as [`evaluate`] gives them (#3727).
#[test]
fn a_chosen_set_is_evaluated_over_its_own_positions() {
    use Position::{H1h30, CB, CH, H12};
    let at = |p: Position, wind_h: f64, rate: f64| {
        let mut r = reading(p, wind_h, 2.0, 280.0, 0.1);
        r.measurement.rate_s_per_day = Some(rate);
        r
    };
    let readings = [
        at(CB, 0.0, 3.0),
        at(H1h30, 0.0, -1.0),
        at(CB, 24.0, 1.0),
        at(H1h30, 24.0, -4.0),
        // Read, and not one of the test's.
        at(H12, 24.0, 50.0),
    ];
    let rep = evaluate_test(&readings, &[CB, H1h30]);
    let got: Vec<_> = rep
        .states
        .iter()
        .map(|s| (s.wind_h, s.x, s.d_rate))
        .collect();
    assert_eq!(
        got,
        [
            (Some(0.0), Some(1.0), Some(4.0)),
            (Some(24.0), Some(-1.5), Some(5.0))
        ]
    );
    for s in &rep.states {
        assert_eq!((s.xh, s.xv, s.dvh_rate, s.di), (None, None, None, None));
        assert_eq!(rep.d_over(s), " over 2 stops");
    }
    assert_eq!((rep.im, rep.im_all, rep.ie), (None, None, None));
    // The charts' Average is the values' own, and no other is drawn.
    for (lines, x) in rep.position_lines.iter().zip([1.0, -1.5]) {
        let averages: Vec<f64> = lines.rate.averages.iter().map(|a| a.value).collect();
        assert_eq!(averages, [x]);
    }
    let shown = rep.groups_shown();
    assert!(!shown.horizontal && !shown.vertical && !shown.six && !shown.di);
    let json = serde_json::to_value(&rep).unwrap();
    assert_eq!(json["test_positions"], serde_json::json!(["CB", "1H30"]));

    let six = [at(CH, 0.0, 2.0), at(CB, 0.0, 4.0), at(H1h30, 0.0, 9.0)];
    let plain = serde_json::to_value(evaluate(&six)).unwrap();
    let test = evaluate_test(&six, &Position::ALL);
    assert!(test.groups_shown().six);
    assert_eq!(serde_json::to_value(test).unwrap(), plain);
    assert!(plain.get("test_positions").is_none());
    // Each position read in both keeps its own change.
    let changes: Vec<_> = (rep.isochronism.iter())
        .map(|i| (i.position, i.rate_change))
        .collect();
    assert_eq!(changes, [(CB, Some(-2.0)), (H1h30, Some(-3.0))]);
    // All six and one more: Im and Ie are given, over the six alone, though
    // the other changed far more.
    let more: Vec<Position> = Position::ALL.into_iter().chain([H1h30]).collect();
    let both = [
        at(CH, 0.0, 2.0),
        at(CB, 0.0, 2.0),
        at(CH, 24.0, 5.0),
        at(CB, 24.0, 7.0),
        at(H1h30, 0.0, 2.0),
        at(H1h30, 24.0, -30.0),
    ];
    let rep = evaluate_test(&both, &more);
    assert_eq!(
        (rep.im, rep.im_all, rep.ie),
        (Some(5.0), Some(5.0), Some(4.0))
    );
    let changes = rep.isochronism.iter().map(|i| i.rate_change);
    assert_eq!(
        changes.collect::<Vec<_>>(),
        [Some(3.0), Some(5.0), Some(-32.0)]
    );
}

/// A report over the six that also read a 45° stop or typed angles says
/// they are not in its values, in a table or a listing by hand alike; one
/// of the six says nothing, nor does a test of other positions, whose
/// values are over its own (#3153, #2998).
#[test]
fn values_that_leave_out_a_position_read_carry_the_note() {
    use timegrapher_core::session::SIX_ONLY_NOTE;
    let of = |ps: &[Position]| -> Vec<_> {
        let read = |p: &Position| reading(*p, 0.0, 2.0, 280.0, 0.1);
        ps.iter().map(read).collect()
    };
    let six = of(&Position::ALL);
    assert_eq!(evaluate(&six).six_note, None);
    assert_eq!(evaluate_test(&six, &Position::ALL).six_note, None);
    let typed = Position::parse("Wrist Out (tilt 30°, rotation 90°)").unwrap();
    for other in [Position::H1h30, typed] {
        let positions = [&Position::ALL[..], &[other]].concat();
        let read = of(&positions);
        assert_eq!(evaluate(&read).six_note, Some(SIX_ONLY_NOTE), "{other}");
        assert_eq!(evaluate_test(&read, &positions).six_note, None, "{other}");
    }
}

/// What a chosen set's report says it is over: each state's chart by the
/// list, not only the last's; D's count only from two stops of a test; and
/// a lane for a typed angle the test was of (Vernon 412 on #3737).
#[test]
fn a_chosen_sets_charts_and_count_are_of_its_list() {
    use Position::{CH, H6, H9};
    let at = |p: Position, wind_h: f64, rate: f64| {
        let mut r = reading(p, wind_h, 2.0, 280.0, 0.1);
        r.measurement.rate_s_per_day = Some(rate);
        r
    };
    let both = [
        at(H9, 0.0, 3.0),
        at(H6, 0.0, 1.0),
        at(H9, 24.0, 2.0),
        at(H6, 24.0, -1.0),
    ];
    let rep = evaluate_test(&both, &[H9, H6]);
    for lines in &rep.position_lines {
        let names: Vec<&str> = (lines.rate.averages.iter()).map(|a| a.name).collect();
        assert_eq!(names, ["Average"], "{}", lines.name);
    }
    let by_hand = evaluate(&both);
    assert_eq!(by_hand.d_over(&by_hand.states[0]), "");
    let one = evaluate_test(&both[..1], &[H9, H6]);
    assert_eq!(one.d_over(&one.states[0]), "");

    let typed = Position::parse("Wrist Out (tilt 30°, rotation 90°)").unwrap();
    assert!(typed.is_typed());
    let rep = evaluate_test(&[at(CH, 0.0, 2.0), at(typed, 0.0, 4.0)], &[CH, typed]);
    assert_eq!(rep.states[0].x, Some(3.0));
    let lanes = &rep.position_lines[0].rate.lanes;
    let lane = lanes.iter().find(|l| l.name.contains("Wrist Out"));
    assert_eq!(lane.and_then(|l| l.value), Some(4.0));
}

/// Im compares only the changes from the fullest to the least wound
/// state: a position read at full wind and 12 h but not 24 h keeps its own
/// row, and its 12 h change is not set beside the others' 24 h ones (#1896).
#[test]
fn im_takes_only_the_positions_read_across_the_whole_span() {
    let at = |p: Position, wind_h: f64, rate: f64| {
        let mut r = reading(p, wind_h, 2.0, 280.0, 0.1);
        r.measurement.rate_s_per_day = Some(rate);
        r
    };
    let readings = [
        at(Position::CH, 0.0, 2.0),
        at(Position::CH, 24.0, 5.0),
        at(Position::CB, 0.0, 2.0),
        at(Position::CB, 12.0, 20.0),
    ];
    let rep = evaluate(&readings);
    let cb = rep.isochronism.iter().find(|i| i.position == Position::CB);
    let cb = cb.expect("crown down keeps its own row");
    assert_eq!((cb.from_wind_h, cb.to_wind_h), (0.0, 12.0));
    assert!(close(rep.im, 3.0, 1e-9), "{:?}", rep.im);
    assert!(close(rep.im_all, 3.0, 1e-9), "{:?}", rep.im_all);
}

/// Readings on the sound card's clock beside readings corrected for it
/// are listed once for the session; all on one clock, nothing (#1896).
#[test]
fn readings_on_different_clocks_are_listed() {
    let a = reading(Position::CH, 0.0, 2.0, 280.0, 0.1);
    let mut b = reading(Position::CB, 0.0, 2.0, 280.0, 0.1);
    let codes = |rs: &[Reading]| -> Vec<(&'static str, Option<usize>)> {
        evaluate(rs)
            .findings
            .iter()
            .filter(|f| f.code == "clocks_differ")
            .map(|f| (f.code, f.recording))
            .collect()
    };
    // All on one clock, corrected or not: nothing.
    for on in [false, true] {
        let (mut a, mut b) = (a.clone(), b.clone());
        a.measurement.calibrated = on;
        b.measurement.calibrated = on;
        assert!(codes(&[a, b]).is_empty(), "all calibrated {on}");
    }
    let mut a = a;
    a.measurement.calibrated = true;
    b.measurement.calibrated = false;
    assert_eq!(codes(&[a.clone(), b.clone()]), [("clocks_differ", None)]);
    // A reading with no watch heard gives no rate, so its clock isn't
    // counted.
    let mut unheard = b.clone();
    unheard.measurement.watch_heard = false;
    assert!(codes(&[a.clone(), unheard]).is_empty());
    let f = evaluate(&[a, b]).findings;
    let f = f.iter().find(|f| f.code == "clocks_differ").unwrap();
    assert!(f.evidence.contains("1 of the 2 readings"), "{}", f.evidence);
    assert!(f.evidence.contains("50 ppm is 4.32 s/d"), "{}", f.evidence);
}

/// The unlock's coverage is listed under 60% of windows, not at 70%.
#[test]
fn unlock_coverage_is_listed_under_sixty_percent() {
    let base = reading(Position::CH, 0.0, 2.0, 280.0, 0.1);
    let listed = |c: f64| {
        let mut r = base.clone();
        r.measurement.unlock_coverage = Some(c);
        evaluate(&[r])
            .findings
            .iter()
            .any(|f| f.code == "unlock_unreliable")
    };
    assert!(listed(0.5));
    assert!(!listed(0.7));
}

/// Under 40 s measured after settling is listed; 40 s is not.
#[test]
fn a_measurement_under_forty_seconds_is_listed() {
    let base = reading(Position::CH, 0.0, 2.0, 280.0, 0.1);
    let short = |s: f64| {
        let mut r = base.clone();
        r.measurement.end_s = r.measurement.start_s + s + r.measurement.masked_s;
        evaluate(&[r])
            .findings
            .into_iter()
            .find(|f| f.code == "measurement_short")
            .map(|f| f.title)
    };
    assert_eq!(short(30.0).as_deref(), Some("30 s measured"));
    assert_eq!(short(40.0), None);
}

/// A finding names its position as the table beside it does, in every
/// choice of names (#2866).
#[test]
fn a_finding_names_the_position_as_its_table_row_does() {
    use timegrapher_core::position_names::PositionNames;
    for p in [Position::CH, Position::H3, Position::H1h30] {
        let mut r = reading(p, 0.0, 2.0, 280.0, 0.1);
        r.measurement.unlock_coverage = Some(0.2);
        r.label = "take.wav".into();
        let readings = [r];
        let rep = evaluate(&readings);
        let find = |f: &&session::Finding| f.code == "unlock_unreliable";
        let f = rep.findings.iter().find(find).unwrap();
        for names in PositionNames::ALL {
            let e = f.named_in(&readings, names).evidence;
            let want = format!(" in {} (take.wav", p.label_in(names));
            assert!(e.contains(&want), "{want}: {e}");
        }
    }
}

/// A finding names the recording by its file name, from a Windows path
/// too, and says the hours after winding only when there are some.
#[test]
fn a_finding_names_the_file_and_any_hours_after_winding() {
    let mut r = reading(Position::CH, 0.0, 2.0, 280.0, 0.1);
    r.measurement.unlock_coverage = Some(0.2);
    let evidence = |label: &str, wind_h: Option<f64>| {
        let r = Reading {
            label: label.into(),
            wind_h,
            ..r.clone()
        };
        let rep = evaluate(&[r]);
        let f = rep.findings.iter().find(|f| f.code == "unlock_unreliable");
        f.unwrap().evidence.clone()
    };
    let e = evidence("C:\\takes\\du.wav", Some(0.0));
    assert!(e.contains("Dial Up (DU) (du.wav)"), "{e}");
    assert!(!e.contains("after winding"), "{e}");
    let e = evidence("takes/du.wav", None);
    assert!(e.contains("(du.wav)"), "{e}");
    let e = evidence("takes/du.wav", Some(24.0));
    assert!(e.contains("(du.wav, 24 h after winding)"), "{e}");
}

/// The unlock is said to be as loud as the drop from a ratio of 1, not
/// at 0.9.
#[test]
fn an_unlock_as_loud_as_the_drop_is_said_from_a_ratio_of_one() {
    let side = |ratio13: f64| session::ShapeSide {
        i12_ms: None,
        i13_ms: None,
        ratio13: Some(ratio13),
        ratio23: None,
        noise_ratio: None,
        sound1_found: 1.0,
        extra_pre: Vec::new(),
        extra_post: Vec::new(),
    };
    let base = reading(Position::CH, 0.0, 2.0, 280.0, 0.1);
    let loud = |even: f64| {
        let r = Reading {
            shape: Some(session::ShapeSummary {
                from_s: None,
                measured_s: 40.0,
                even: side(even),
                odd: side(0.5),
            }),
            ..base.clone()
        };
        let rep = evaluate(&[r]);
        rep.findings
            .iter()
            .filter(|f| f.code == "shape_unlock_loud")
            .count()
    };
    assert_eq!(loud(1.0), 1);
    assert_eq!(loud(0.9), 0);
}

/// A position marked past the end of the take is read to its end.
#[test]
fn a_position_marked_past_the_end_is_read_to_it() {
    let cfg = SynthConfig {
        duration_s: 30.0,
        ..Default::default()
    };
    let log = log_of(&cfg, 280.0, "past-end");
    let t = session::positions_table(
        (&log, None, &[], &[]),
        &[],
        &[(Position::CH, 2.0, 200.0)],
        session::POSITION_MIN_S,
    );
    let du = &t.rows[0];
    assert!(
        (du.duration_s - (log.duration_s - 2.0)).abs() < 1e-9,
        "{}",
        du.duration_s
    );
}

/// A reading whose wind was not given is a state of its own, listed after
/// the given ones, and never pooled with full wind (#1665): full wind at
/// +5 s/d and not given at +25 s/d were one "full wind" state of +15 s/d.
#[test]
fn a_reading_with_no_wind_given_is_never_taken_as_full_wind() {
    let full = reading(Position::CH, 0.0, 5.0, 280.0, 0.1);
    let unset = Reading {
        wind_h: None,
        ..reading(Position::CH, 0.0, 25.0, 280.0, 0.1)
    };
    let rep = evaluate(&[unset, full]);
    let winds: Vec<Option<f64>> = rep.states.iter().map(|s| s.wind_h).collect();
    assert_eq!(winds, vec![Some(0.0), None]);
    assert!(close(rep.states[0].x, 5.0, 0.5), "{:?}", rep.states[0].x);
    assert!(close(rep.states[1].x, 25.0, 0.5), "{:?}", rep.states[1].x);
}

/// The isochronism and Ie run from the fullest to the least wound state
/// whose wind was given; the readings with no wind given take no part.
#[test]
fn the_isochronism_and_ie_leave_out_wind_not_given() {
    let unset = Reading {
        wind_h: None,
        ..reading(Position::CH, 0.0, 50.0, 280.0, 0.1)
    };
    let rep = evaluate(&[
        reading(Position::CH, 0.0, 5.0, 280.0, 0.1),
        reading(Position::CH, 24.0, 10.0, 260.0, 0.1),
        unset,
    ]);
    assert_eq!(rep.states.len(), 3);
    let ch = &rep.isochronism[0];
    assert_eq!((ch.from_wind_h, ch.to_wind_h), (0.0, 24.0));
    assert!(close(ch.rate_change, 5.0, 0.5), "{ch:?}");
    assert!(close(rep.ie, 5.0, 0.5), "{:?}", rep.ie);
    // Wind not given alone: no isochronism, no Ie.
    let alone = evaluate(&[
        Reading {
            wind_h: None,
            ..reading(Position::CH, 0.0, 5.0, 280.0, 0.1)
        },
        reading(Position::CH, 24.0, 10.0, 260.0, 0.1),
    ]);
    assert!(alone.isochronism.is_empty() && alone.ie.is_none());
}

/// Every surface names a state of wind the same way, wind not given too.
#[test]
fn a_state_of_wind_not_given_is_named_so() {
    use timegrapher_core::reading_text::wind_state_words;
    assert_eq!(wind_state_words(None), "wind not given");
    assert_eq!(wind_state_words(Some(0.0)), "full wind");
    assert_eq!(wind_state_words(Some(24.0)), "24 h after winding");
}

/// A wind that is not a number (`wind_h = nan` in a session file) is not
/// given, never full wind.
#[test]
fn a_wind_that_is_not_a_number_is_not_given() {
    let nan = Reading {
        wind_h: Some(f64::NAN),
        ..reading(Position::CH, 0.0, 25.0, 280.0, 0.1)
    };
    let rep = evaluate(&[reading(Position::CH, 0.0, 5.0, 280.0, 0.1), nan]);
    let winds: Vec<Option<f64>> = rep.states.iter().map(|s| s.wind_h).collect();
    assert_eq!(winds, vec![Some(0.0), None]);
}

/// A session's text report is of the least wound state whose wind was
/// given, set against the fullest; readings whose wind was not given join
/// neither, and are reported on their own only when no wind was given.
#[test]
fn the_text_report_never_pools_wind_not_given() {
    let unset = Reading {
        wind_h: None,
        ..reading(Position::CH, 0.0, 50.0, 280.0, 0.1)
    };
    let all = [
        reading(Position::CH, 0.0, 5.0, 280.0, 0.1),
        reading(Position::CH, 24.0, 10.0, 260.0, 0.1),
        unset.clone(),
    ];
    let (shown, against) = session::report_states(&all);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].wind_h, Some(24.0));
    let (full, hours) = against.expect("set against full wind");
    assert_eq!((full.len(), full[0].wind_h, hours), (1, Some(0.0), 24.0));
    let full_and_unset = [all[0].clone(), unset.clone()];
    let (shown, against) = session::report_states(&full_and_unset);
    assert_eq!((shown.len(), shown[0].wind_h), (1, Some(0.0)));
    assert!(against.is_none());
    let (shown, against) = session::report_states(std::slice::from_ref(&unset));
    assert_eq!((shown.len(), shown[0].wind_h), (1, None));
    assert!(against.is_none());
}

/// Two given states neither of which is full wind (2 h and 24 h): the
/// report is of the later one alone, never with the earlier labelled as
/// the full-wind test.
#[test]
fn a_report_is_set_only_against_full_wind() {
    let two = [
        reading(Position::CH, 2.0, 5.0, 280.0, 0.1),
        reading(Position::CH, 24.0, 10.0, 260.0, 0.1),
    ];
    let (shown, against) = session::report_states(&two);
    assert_eq!((shown.len(), shown[0].wind_h), (1, Some(24.0)));
    assert!(against.is_none());
}

/// Eight upright stops of `stop_s` each, 10 s apart, the first `off`
/// seconds past the 5 s window grid, on a synthetic watch whose rate runs
/// 30 s/d each way round the dial, read as the Dynamic Poise pane and
/// `session` read them ([`session::position_rows`] over
/// [`Position::UPRIGHT`], then [`poise::shown_fit`]); with the rate
/// windows the stops hold in all.
fn poise_of_stops(stop_s: f64, off: f64) -> (timegrapher_core::poise::PoiseFit, usize) {
    poise_of_takes(stop_s, off, 8)
}

/// [`poise_of_stops`], a recording for every `in_take` of the stops.
fn poise_of_takes(
    stop_s: f64,
    off: f64,
    in_take: usize,
) -> (timegrapher_core::poise::PoiseFit, usize) {
    let rows: Vec<_> = Position::UPRIGHT
        .chunks(in_take)
        .flat_map(|held| rows_of_take(stop_s, off, held))
        .collect();
    // Last held first: the table's order needn't be the take's.
    let read = || {
        rows.iter()
            .rev()
            .filter_map(|r| Some((r.position, r.measurement.as_ref()?)))
    };
    let windows = read().map(|(_, m)| m.coverage.rate.windows_used).sum();
    let fit = timegrapher_core::poise::shown_fit(read()).expect("eight stops fit");
    (fit, windows)
}

/// One recording of [`poise_of_stops`]' watch, held at `held` in turn.
fn rows_of_take(
    stop_s: f64,
    off: f64,
    held: &'static [Position],
) -> Vec<timegrapher_core::session::PositionRow> {
    let faster = |_: f64, top_deg: f64| 30.0 * top_deg.to_radians().cos();
    rows_of_watch((stop_s, off), held, 280.0, faster)
}

/// One recording of a watch at `amplitude` degrees, held at `held` in turn
/// for `stop_s` each, its rate 10 s/d and what `faster` gives at a time and
/// an angle of the hour at the top.
fn rows_of_watch(
    (stop_s, off): (f64, f64),
    held: &'static [Position],
    amplitude: f64,
    faster: impl Fn(f64, f64) -> f64 + Copy,
) -> Vec<timegrapher_core::session::PositionRow> {
    let gap = 10.0;
    // Each stop the same way off the grid: they are 5 s steps apart.
    let first = gap + off;
    let cfg = SynthConfig {
        duration_s: first + held.len() as f64 * (stop_s + gap),
        rate_s_per_day: 10.0,
        snr_db: 26.0,
        ..Default::default()
    };
    let last = held.len() as f64 - 1.0;
    let at = move |t: f64| ((t - first) / (stop_s + gap)).floor().clamp(0.0, last) as usize;
    let angle = |i: usize| held[i].top_deg().unwrap();
    let faster = move |t: f64| faster(t, angle(at(t)));
    let path = temp_wav("poise-stops");
    write_wav(&path, &generate(&cfg, |_| amplitude, faster)).unwrap();
    let log = analyze_file(&path, &StreamConfig::default(), |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    let stops: Vec<(Position, f64, f64)> = (0..held.len())
        .map(|i| {
            let from = first + i as f64 * (stop_s + gap);
            (held[i], from, from + stop_s)
        })
        .collect();
    // The take's own, as `session` marks a take it reads by itself.
    let recording = session::Recording {
        file: path,
        start_s: 0.0,
        end_s: log.duration_s,
    };
    session::position_rows(
        held,
        (&log, None, &[], &[]),
        &[recording],
        &stops,
        session::POSITION_MIN_S,
    )
}

/// A balanced watch, 175° in eight 60 s stops in a Dynamic Poise test's
/// order, names no fastest hour and no heavy spot (#4359) where its rate
/// runs up 12 s/d an hour, nor where it goes twice round the dial by
/// 3 s/d, two opposite stops alike: core's poise test
/// `a_drift_or_a_twice_round_wave_is_not_named` from the sound on.
#[test]
fn a_drift_or_a_twice_round_wave_is_no_heavy_spot() {
    type Faster = fn(f64, f64) -> f64;
    let cases: [(&str, Faster); 2] = [
        ("drift", |t, _| 12.0 * t / 3600.0),
        ("twice", |_, deg| 3.0 * (2.0 * deg).to_radians().cos()),
    ];
    let fits = timegrapher_core::cores::on_every_core(&cases, |&(_, faster)| {
        let rows = rows_of_watch((60.0, 0.0), &Position::POISE_RUN, 175.0, faster);
        let read = rows
            .iter()
            .filter_map(|r| Some((r.position, r.measurement.as_ref()?)));
        timegrapher_core::poise::shown_fit(read).expect("eight stops fit")
    });
    for ((what, _), f) in cases.iter().zip(&fits) {
        let size = f.wave.size;
        println!("{what}: {:.2} of its ±", size.value / size.se.unwrap());
        assert!(
            !f.wave_clear && f.heavy_spot.is_none(),
            "{what}: {}",
            f.text
        );
        assert!(size.value < size.se.unwrap(), "{what}: {}", f.text);
        assert!(!f.text.contains("fastest at"), "{what}: {}", f.text);
    }
}

/// The words after a wave's size, which core gives.
fn after_size(text: &str) -> &str {
    let at = text.find("Once-round wave").expect("the sentence");
    let (head, tail) = text[at..].split_once(" s/d each way").expect("its size");
    let size = head
        .strip_prefix("Once-round wave over 8 upright positions: ")
        .expect("its head");
    assert!(size.parse::<f64>().is_ok(), "{text}");
    tail
}

/// Eight 30 s stops hold too few rate readings together for a ± (20 of
/// the 30 one needs, the pool taking every other window across one
/// stop's end into the next's): the wave is stated with no ±, and the
/// words say why and what stop length would give one (Norm on #1960,
/// #2041). Sixty-second stops, the app's Each Position, have their ± and
/// their fastest hour.
#[test]
fn poise_stops_too_short_for_a_rate_pm_say_why() {
    use timegrapher_core::confidence::NoPm;
    let (short, _) = poise_of_stops(30.0, 0.0);
    assert_eq!(short.wave.size.se, None, "{}", short.text);
    assert_eq!(short.wave.size.no_pm, Some(NoPm::PoolShort));
    let pool = short.rate_pool.expect("the reason");
    assert_eq!((pool.values, pool.needed, pool.stops), (20, 30, 8));
    assert_eq!(
        (pool.stop_s, pool.reason, pool.fewest),
        (50.0, NoPm::PoolShort, 3)
    );
    assert!(
        after_size(&short.text).starts_with(
            ", with no ±, so no fastest hour. The 8 positions hold 20 rate readings, and a ± \
             needs 30, which 50 s measured at each position would give."
        ),
        "{}",
        short.text
    );
    assert!((short.wave.size.value - 30.0).abs() < 3.0, "{}", short.text);
    let (long, _) = poise_of_stops(60.0, 0.0);
    assert!(long.wave.size.se.is_some(), "{}", long.text);
    assert_eq!(long.rate_pool, None);
    assert!(
        long.wave_clear && long.text.contains("fastest at"),
        "{}",
        long.text
    );
}

/// Stops in more than one recording hold their rate readings apart, so
/// the length named is what a stop alone in its recording needs, 305 s,
/// and beside it the length in one take, which
/// [`poise_stops_too_short_for_a_rate_pm_say_why`] names. At 305 s each has
/// its ±. All in one take, however short, keep their own words (#2963,
/// Norm).
#[test]
fn poise_stops_in_recordings_of_their_own_name_their_own_length() {
    let reads = [(200.0, 1), (30.0, 1), (60.0, 4), (305.0, 1), (10.0, 8)];
    let fits = timegrapher_core::cores::on_every_core(&reads, |&(stop_s, in_take)| {
        poise_of_takes(stop_s, 2.5, in_take).0
    });
    for fit in &fits[..3] {
        let pool = fit.rate_pool.expect("the reason");
        assert_eq!((pool.one_take, pool.stop_s), (false, 305.0), "{}", fit.text);
        let why = format!(
            ", with no ±, so no fastest hour. The shortest recording holds {} of the 30 rate \
             readings a ± needs, which 5:05 measured at each position would give, or 50 s at \
             each in one take.",
            pool.values
        );
        assert!(after_size(&fit.text).starts_with(&why), "{}", fit.text);
    }
    assert_eq!(fits[0].rate_pool.map(|p| p.values), Some(22));
    assert!(fits[3].wave.size.se.is_some(), "{}", fits[3].text);
    assert_eq!(fits[3].rate_pool, None);
    let pool = fits[4].rate_pool.expect("the reason");
    assert_eq!((pool.one_take, pool.stop_s), (true, 50.0));
    assert!(
        fits[4].text.contains("The 8 positions hold"),
        "{}",
        fits[4].text
    );
}

/// Seven stops in one take and the eighth alone are not one take, though
/// none overlap in time: their counts differ, and the fewer is the one
/// named (#2963; Felix 88, Vernon 416).
#[test]
fn seven_stops_in_one_take_and_one_alone_are_not_one_take() {
    let (seven, alone) = Position::UPRIGHT.split_at(7);
    let mut rows = rows_of_take(45.0, 0.0, seven);
    let from = 7.0 * 60.0;
    rows.extend(rows_of_take(200.0, 0.0, alone));
    let mut read: Vec<_> = rows
        .iter()
        .filter_map(|r| Some((r.position, r.measurement.clone()?)))
        .collect();
    let counts: Vec<usize> = read
        .iter()
        .map(|(_, m)| m.confidence.expect("heard").rate_pool_values)
        .collect();
    assert!(counts[7] < counts[0], "{counts:?}");
    let eighth = &mut read[7].1;
    (eighth.start_s, eighth.end_s) = (eighth.start_s + from, eighth.end_s + from);
    let fit = timegrapher_core::poise::shown_fit(read.iter().map(|(p, m)| (*p, m)))
        .expect("eight stops fit");
    // Whichever is read first.
    let back = timegrapher_core::poise::shown_fit(read.iter().rev().map(|(p, m)| (*p, m)));
    assert_eq!(back.expect("eight stops fit").rate_pool, fit.rate_pool);
    let pool = fit.rate_pool.expect("the reason");
    assert_eq!(
        (pool.values, pool.one_take, pool.stop_s),
        (counts[7], false, 305.0),
        "{}",
        fit.text
    );
}

/// Stops that start off the 5 s window grid, as a live test's do, hold one
/// window fewer: eight 30 s stops then hold 2 rate readings each, under a
/// stop's own least of 3, so each is TooFew. At every offset, on the grid
/// too, the count the words give is the pool's own, the stops' windows
/// laid end to end, and the length they name gives a ± (Norm and Walter 5
/// on #2041); 60 s stops keep their ± and state the fastest hour.
#[test]
fn poise_stops_off_the_grid_say_why_too() {
    use timegrapher_core::confidence::{rate_value_count, NoPm};
    // The twelve reads (30, 50 and 60 s stops at each offset) run on
    // every core, then are checked in order. 50 s is the stop length the
    // short stops' reason names: the test checks `pool.stop_s` is 50.
    let offsets = [0.0, 1.3, 2.5, 4.9];
    let reads: Vec<(f64, f64)> = offsets
        .iter()
        .flat_map(|&off| [(30.0, off), (50.0, off), (60.0, off)])
        .collect();
    let mut fits = timegrapher_core::cores::on_every_core(&reads, |&(stop_s, off)| {
        poise_of_stops(stop_s, off)
    })
    .into_iter();
    for off in offsets {
        let (short, windows) = fits.next().expect("the 30 s read");
        let (enough, enough_windows) = fits.next().expect("the 50 s read");
        let (long, _) = fits.next().expect("the 60 s read");
        assert_eq!(short.wave.size.se, None, "{off}: {}", short.text);
        let pool = short.rate_pool.expect("the reason");
        assert_eq!(pool.values, rate_value_count(windows), "{off}");
        assert_eq!(
            (pool.needed, pool.stops, pool.stop_s),
            (30, 8, 50.0),
            "{off}"
        );
        if off > 0.0 {
            assert_eq!(short.wave.size.no_pm, Some(NoPm::TooFew), "{off}");
            assert_eq!(
                (pool.values, pool.reason, pool.fewest),
                (16, NoPm::TooFew, 2)
            );
            assert!(
                after_size(&short.text).starts_with(
                    ", with no ±, so no fastest hour. The 8 positions hold 16 rate readings, as \
                     few as 2 at one position. A ± needs 3 at each position and 30 in all, \
                     which 50 s measured at each position would give."
                ),
                "{off}: {}",
                short.text
            );
        }
        assert!(enough.wave.size.se.is_some(), "{off}: {}", enough.text);
        assert!(rate_value_count(enough_windows) >= 30, "{off}");
        assert!(long.wave.size.se.is_some(), "{off}: {}", long.text);
        assert!(
            long.wave_clear && long.text.contains("fastest at"),
            "{off}: {}",
            long.text
        );
    }
}

/// A saved stretch from 22 to 35 s with 30–32 s masked holds no whole
/// scatter window of its own, so it looks back as live does: past the
/// mask, to a window before it (Norm on #2029). Noise stays no watch,
/// with no rate; a watch is judged, a watch.
#[test]
fn a_saved_stretch_looks_back_past_a_mask() {
    for noise in [true, false] {
        let mut rng = timegrapher_core::synth::Rng::new(29);
        let log = timegrapher_core::stream::BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s: 35.0,
            bph: 28_800,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats: (0..280)
                .map(|i| timegrapher_core::beats::Beat {
                    index: i,
                    time: i as f64 * 0.125 + if noise { 0.1 * rng.next_f64() } else { 0.0 },
                    quality: 1.0,
                })
                .collect(),
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: Vec::new(),
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        };
        let m = session::measure_masked(&log, None, &[], &[(30.0, 32.0)], 22.0, 35.0);
        assert_eq!(m.watch_heard, !noise, "noise {noise}: {:?}", m.caveats);
        if noise {
            assert_eq!(m.rate_s_per_day, None);
        }
        assert!(m.jitter_us.is_some(), "noise {noise}: judged");
    }
}

/// A stretch whose beats were found by a lock at 21600 bph, read at a
/// test's 28800 (Norm on #2448), as a guided test reads a position
/// measured while listening heard another watch: no watch at the test's
/// rate, no readings, and the caveat names the 21600 heard. Read at its
/// own rate, the same beats keep their figures.
#[test]
fn beats_heard_at_another_rate_give_no_readings_at_the_tests() {
    use timegrapher_core::measure::Caveat;
    let cfg = SynthConfig {
        duration_s: 30.0,
        bph: 21_600,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let mut log = log_of(&cfg, 280.0, "other-rate");
    assert_eq!(log.bph, 21_600);
    let read = |log: &timegrapher_core::stream::BeatLog| {
        let mut m = session::measure(log, None, 5.0, 30.0);
        m.judge_lock(None, log);
        m
    };
    let own = read(&log);
    assert!(own.watch_heard && own.rate_s_per_day.is_some(), "{own:?}");
    assert!(!own
        .caveats
        .iter()
        .any(|c| matches!(c, Caveat::OtherRateHeard { .. })));
    log.bph = 28_800;
    let mut m = session::measure(&log, None, 5.0, 30.0);
    assert!(m.rate_s_per_day.is_some(), "the fit before it is judged");
    m.judge_lock(None, &log);
    assert!(!m.watch_heard);
    assert_eq!(
        (
            m.rate_s_per_day,
            m.amplitude_deg,
            m.beat_error(),
            m.confidence
        ),
        (None, None, None, None)
    );
    assert!(
        m.caveats
            .iter()
            .any(|c| matches!(c, Caveat::OtherRateHeard { heard: 21_600, .. })),
        "{:?}",
        m.caveats
    );
}

/// With a beat rate set, a reading against it is the reading (Norm on
/// #2223, Norm 66 on #2655): a 17280 bph watch read at a set 18000
/// keeps its figures, about -3451 s/d, and names no other rate heard.
#[test]
fn a_watch_read_at_a_set_rate_one_step_off_keeps_its_figures() {
    use timegrapher_core::measure::Caveat;
    let watch = SynthConfig {
        duration_s: 60.0,
        bph: 17_280,
        ..Default::default()
    };
    let path = temp_wav("set-one-step-off");
    write_wav(&path, &generate(&watch, |_| 280.0, |_| 0.0)).unwrap();
    let mut cfg = StreamConfig::default();
    cfg.analysis.bph = Some(18_000);
    let log = analyze_file(&path, &cfg, |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!(log.bph, 18_000);
    let mut m = session::measure(&log, None, 5.0, 60.0);
    m.judge_lock(Some(18_000), &log);
    let rate = m.rate_s_per_day.expect("a rate against the rate set");
    assert!((rate + 3451.0).abs() < 20.0, "{rate}");
    assert!(m.watch_heard && m.amplitude_deg.is_some(), "{m:?}");
    assert!(!m
        .caveats
        .iter()
        .any(|c| matches!(c, Caveat::OtherRateHeard { .. })));
}

/// The rate listening locks on to in a stretch of a recording (Norm on
/// #2448): a 21600 bph watch's sound locks at 21600; an empty stand, or
/// the stretch masked, at none.
#[test]
fn the_rate_listening_locks_on_to_in_a_stretch() {
    use timegrapher_core::stream::rate_locked_in;
    let a = timegrapher_core::analysis::AnalysisConfig::default();
    let watch = SynthConfig {
        duration_s: 30.0,
        bph: 21_600,
        ..Default::default()
    };
    let path = temp_wav("locked-watch");
    write_wav(&path, &generate(&watch, |_| 280.0, |_| 0.0)).unwrap();
    let files = [path.clone()];
    assert_eq!(
        rate_locked_in(&files, (10.0, 30.0), &[], &a).unwrap(),
        Some(21_600)
    );
    let masked = [(5.0, 31.0)];
    assert_eq!(
        rate_locked_in(&files, (10.0, 30.0), &masked, &a).unwrap(),
        None
    );
    std::fs::remove_file(&path).ok();
    let mut quiet = generate(&watch, |_| 280.0, |_| 0.0);
    quiet.samples.iter_mut().for_each(|v| *v = 0.0);
    let path = temp_wav("locked-quiet");
    write_wav(&path, &quiet).unwrap();
    assert_eq!(
        rate_locked_in(std::slice::from_ref(&path), (10.0, 30.0), &[], &a).unwrap(),
        None
    );
    std::fs::remove_file(&path).ok();
}

/// A stretch heard at another rate says so where a no-watch row says
/// what it found (Hugh on #2448), not "No regular beat found".
#[test]
fn a_stretch_heard_at_another_rate_says_the_rate_heard() {
    let cfg = SynthConfig {
        duration_s: 30.0,
        bph: 21_600,
        ..Default::default()
    };
    let mut log = log_of(&cfg, 280.0, "other-rate-words");
    log.bph = 28_800;
    let mut m = session::measure(&log, None, 5.0, 30.0);
    m.judge_lock(None, &log);
    let want = "Heard at 21600 bph, not at the test's beat rate";
    assert_eq!(session::no_regular_beat_in(&m, None), want);
    assert_eq!(session::no_regular_beat_in(&m, Some(28_800)), want);
}

/// Two watches one after the other, `first` for `a_s` seconds then
/// `second` for `b_s`, written as one recording.
fn two_watches(first: u32, a_s: f64, second: u32, b_s: f64, tag: &str) -> PathBuf {
    let part = |bph, duration_s| {
        let cfg = SynthConfig {
            duration_s,
            bph,
            ..Default::default()
        };
        generate(&cfg, |_| 280.0, |_| 0.0)
    };
    let mut audio = part(first, a_s);
    audio.samples.extend(part(second, b_s).samples);
    let path = temp_wav(tag);
    write_wav(&path, &audio).unwrap();
    path
}

/// [`timegrapher_core::stream::rate_locked_in`] names the rate locked
/// on to most often, whichever came first (Trevor 140 on #2655); leaves
/// out every pass whose window reaches into a mask, though no one mask
/// holds a whole window; and gives none for a stretch under live's
/// share of a window.
#[test]
fn the_rate_locked_on_to_most_often_in_a_stretch_of_two_watches() {
    use timegrapher_core::stream::rate_locked_in;
    let a = timegrapher_core::analysis::AnalysisConfig::default();
    let later = two_watches(28_800, 8.0, 21_600, 20.0, "two-later");
    let earlier = two_watches(28_800, 20.0, 21_600, 8.0, "two-earlier");
    let locked = |p: &PathBuf, span, masked: &[(f64, f64)]| {
        rate_locked_in(std::slice::from_ref(p), span, masked, &a).unwrap()
    };
    assert_eq!(
        locked(&later, (0.0, 28.0), &[]),
        Some(21_600),
        "most often, last"
    );
    assert_eq!(
        locked(&earlier, (0.0, 28.0), &[]),
        Some(28_800),
        "most often, first"
    );
    // 3 s masks end to end over the first watch: each pass reaching into
    // one is left out, so only the second watch is heard.
    let masks: Vec<(f64, f64)> = (0..7)
        .map(|i| (3.0 * i as f64, 3.0 * (i + 1) as f64))
        .collect();
    assert_eq!(
        locked(&earlier, (0.0, 28.0), &masks),
        Some(21_600),
        "masked"
    );
    // 2.5 s: under 3 s of a 4 s window, so no pass.
    assert_eq!(locked(&earlier, (10.0, 12.5), &[]), None, "too short");
    std::fs::remove_file(&later).ok();
    std::fs::remove_file(&earlier).ok();
}

/// [`session::Measurement::heard_at_another_rate`] clears every figure
/// and every caveat on one, keeps the caveats on the take as a whole and
/// the evidence of what was heard, and names the rate heard.
#[test]
fn heard_at_another_rate_clears_every_figure() {
    use timegrapher_core::measure::Caveat;
    let cfg = SynthConfig {
        duration_s: 60.0,
        ..Default::default()
    };
    let log = log_of(&cfg, 280.0, "clears");
    let mut m = session::measure(&log, None, 5.0, 60.0);
    m.caveats.push(Caveat::LiftUnknown);
    m.caveats.push(Caveat::Breaks { count: 1 });
    let before = format!("{m:?}");
    for (name, v) in [
        ("rate", m.rate_s_per_day),
        ("rate median", m.rate_window_median_s_per_day),
        ("rate p05", m.rate_p05),
        ("rate p95", m.rate_p95),
        ("amplitude", m.amplitude_deg),
        ("amplitude even", m.amplitude_even_deg),
        ("amplitude odd", m.amplitude_odd_deg),
        ("amplitude p05", m.amplitude_p05),
        ("amplitude p95", m.amplitude_p95),
        ("beat error", m.beat_error_ms),
        ("unlock beat error", m.beat_error_unlock_ms),
        ("unlock coverage", m.unlock_coverage),
    ] {
        assert!(v.is_some(), "{name} before: {before}");
    }
    assert!(
        m.beat_error_source.is_some() && m.confidence.is_some(),
        "{before}"
    );
    let (beats, jitter) = (m.beats, m.jitter_us);
    m.heard_at_another_rate(21_600);
    for (name, v) in [
        ("rate", m.rate_s_per_day),
        ("rate median", m.rate_window_median_s_per_day),
        ("rate p05", m.rate_p05),
        ("rate p95", m.rate_p95),
        ("amplitude", m.amplitude_deg),
        ("amplitude even", m.amplitude_even_deg),
        ("amplitude odd", m.amplitude_odd_deg),
        ("amplitude p05", m.amplitude_p05),
        ("amplitude p95", m.amplitude_p95),
        ("beat error", m.beat_error_ms),
        ("unlock beat error", m.beat_error_unlock_ms),
        ("unlock coverage", m.unlock_coverage),
    ] {
        assert!(v.is_none(), "{name} after");
    }
    assert!(m.beat_error_source.is_none() && m.confidence.is_none());
    assert!(!m.watch_heard);
    let empty = format!(
        "{:?}",
        timegrapher_core::twostate::find(&[], &Default::default())
    );
    assert_eq!(format!("{:?}", m.rate_states), empty);
    assert_eq!(format!("{:?}", m.amplitude_states), empty);
    assert_eq!(
        m.caveats,
        [
            Caveat::OtherRateHeard {
                heard: 21_600,
                from_s: m.start_s,
                to_s: m.end_s,
            },
            Caveat::Breaks { count: 1 }
        ]
    );
    assert_eq!(
        (m.beats, m.jitter_us),
        (beats, jitter),
        "the evidence stays"
    );
}

/// The averages over readings and positions, and the change as the watch
/// runs down, give their readings' own reasons for a beat error from the
/// drop, each once (#4596): over the six and over a test's own list. The
/// sound is of 28,800 with Tick's unlock missing.
#[test]
fn averages_from_the_drop_give_their_readings_reasons() {
    use timegrapher_core::measure::{Caveat, DropWhy};
    let cfg = SynthConfig {
        duration_s: 60.0,
        odd_gains: Some([0.0, 0.25, 1.0]),
        ..Default::default()
    };
    let from = |why| Caveat::BeatErrorFromDrop { why };
    let given = |c: &[Caveat]| -> Vec<Caveat> {
        let drop = |c: &&Caveat| matches!(c, Caveat::BeatErrorFromDrop { .. });
        c.iter().filter(drop).copied().collect()
    };
    let log = log_of(&cfg, 285.0, "drop-reasons");
    let mut heard = reading(Position::CH, 0.0, 0.0, 285.0, 0.0);
    heard.measurement = session::measure(&log, None, 0.0, f64::INFINITY);
    let [none, sides] = [DropWhy::UnlockNotFound, DropWhy::SidesDisagree].map(from);
    assert_eq!(given(&heard.measurement.caveats), [sides]);
    let at = |position, wind_h, why| {
        let mut r = heard.clone();
        (r.position, r.wind_h) = (position, Some(wind_h));
        for c in &mut r.measurement.caveats {
            if matches!(c, Caveat::BeatErrorFromDrop { .. }) {
                *c = why;
            }
        }
        r
    };
    let (du, dd, cd) = (Position::CH, Position::CB, Position::H6);
    let readings = [
        at(du, 0.0, sides),
        at(du, 0.0, sides),
        at(dd, 0.0, sides),
        at(du, 24.0, none),
        at(dd, 24.0, sides),
        at(dd, 24.0, none),
        at(cd, 24.0, none),
    ];
    let list = [du, dd, cd, Position::H7h30];
    for rep in [evaluate(&readings), evaluate_test(&readings, &list)] {
        let [full, later] = rep.states.as_slice() else {
            panic!("{:?}", rep.states)
        };
        let each = |st: &session::StateIndices| -> Vec<Vec<Caveat>> {
            st.positions.iter().map(|v| given(&v.caveats)).collect()
        };
        assert_eq!(each(full), [[sides], [sides]]);
        assert_eq!(given(&full.caveats), [sides]);
        assert_eq!(each(later), [vec![none], vec![sides, none], vec![none]]);
        assert_eq!(given(&later.caveats), [none, sides]);
        let change = |p| {
            let row = rep.isochronism.iter().find(|i| i.position == p);
            given(&row.unwrap().caveats)
        };
        assert_eq!(change(du), [sides, none]);
        assert_eq!(change(dd), [sides, none]);
    }
}
