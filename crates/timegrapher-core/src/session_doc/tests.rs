use super::entries::{lift_known, stream_config};
use super::*;
use crate::analysis::AnalysisConfig;
use crate::audio;
use crate::calibre_store::{self, UserCalibres};
use crate::session::RecordingEntry;
use crate::take::MANIFEST;

fn silent(_: Said) {}

fn options(bph: Option<u32>, lift: Option<f64>, calibre: Option<&str>) -> Options {
    Options {
        bph,
        lift,
        calibre: calibre.map(String::from),
        ..Default::default()
    }
}

#[test]
fn a_defaulted_lift_angle_is_unknown() {
    let base = Path::new(".");
    let known = |o: &Options, m: &Manifest| {
        let selection = o.calibre(m, &silent).unwrap();
        let cal = selection.calibre.as_ref();
        let c = Ctx {
            m,
            calibre: &selection,
            base,
            o,
            say: &silent,
            quiet: true,
            card_clock: false,
            opened: take::OpenedOnce::of(base, m),
            temperature: Default::default(),
        };
        lift_known(&c, cal)
    };
    let none = Manifest::default();
    assert!(!known(&options(None, None, None), &none));
    assert!(known(&options(None, Some(50.0), None), &none));
    assert!(known(&options(None, None, Some("Unitas 6497-2")), &none));
    let file: Manifest = toml::from_str("lift = 50\n").unwrap();
    assert!(known(&options(None, None, None), &file));
    // A calibre the table does not know leaves the lift angle unknown.
    let label: Manifest = toml::from_str("calibre = \"Bespoke 9999\"\n").unwrap();
    assert!(!known(&options(None, None, None), &label));
}

#[test]
fn persisted_lift_context_follows_the_winning_value() {
    let base = Path::new(".");
    for (text, flag, expected) in [
        ("lift = 52\nlift_known = false", None, false),
        ("lift = 52\nlift_known = true", None, true),
        ("lift = 49\nlift_known = false", None, false),
        ("lift = 52\nlift_known = false", Some(52.0), true),
        ("lift = 52", None, false), // An older file's default: assumed (#685).
        ("lift = 49", None, true),  // Any other value was supplied.
        ("lift_known = true", None, false), // No accompanying value.
        (
            "calibre = \"Unitas 6497-2\"\nlift_known = false",
            None,
            true,
        ),
        ("calibre = \"Bespoke 9999\"", None, false),
    ] {
        let m: Manifest = toml::from_str(text).unwrap();
        let o = options(None, flag, None);
        let selection = o.calibre(&m, &silent).unwrap();
        let c = Ctx {
            m: &m,
            calibre: &selection,
            base,
            o: &o,
            say: &silent,
            quiet: true,
            card_clock: false,
            opened: take::OpenedOnce::of(base, &m),
            temperature: Default::default(),
        };
        let (cfg, cal) = stream_config(&c).unwrap();
        assert_eq!(lift_known(&c, cal), expected, "{text}, {flag:?}");
        assert_eq!(cfg.analysis.lift_known, expected);
        let encoded = toml::to_string(&m).unwrap();
        let again: Manifest = toml::from_str(&encoded).unwrap();
        assert_eq!(again.lift, m.lift);
        assert_eq!(again.lift_known, m.lift_known);
    }
}

#[test]
fn calibre_fills_what_the_flags_and_session_file_leave_out() {
    let none = Manifest::default();
    let o = options(None, None, Some("Unitas 6497-2"));
    let selection = o.calibre(&none, &silent).unwrap();
    let cal = selection.calibre.as_ref();
    assert_eq!(o.bph(&none, cal), Some(21600));
    assert_eq!(o.lift(&none, cal), 44.0);
    // The session file wins over the calibre, and a flag over both.
    let file: Manifest = toml::from_str("bph = 18000\nlift = 50\n").unwrap();
    assert_eq!(o.bph(&file, cal), Some(18000));
    assert_eq!(o.lift(&file, cal), 50.0);
    let o = options(Some(28800), Some(53.0), Some("Unitas 6497-2"));
    assert_eq!(o.bph(&file, cal), Some(28800));
    assert_eq!(o.lift(&file, cal), 53.0);
    // No calibre: measured beat rate and 52 degrees, as before.
    let o = options(None, None, None);
    assert_eq!(o.bph(&none, None), None);
    assert_eq!(o.lift(&none, None), 52.0);
    // An unknown name lists the known ones.
    let e = options(None, None, Some("no such calibre"))
        .calibre(&Manifest::default(), &silent)
        .unwrap_err();
    assert!(e.contains("Unitas 6497-2"), "{e}");
}

#[test]
fn the_session_files_calibre_line_counts_when_the_table_knows_it() {
    let o = options(None, None, None);
    let m: Manifest = toml::from_str("calibre = \"2824-2\"\n").unwrap();
    let selection = o.calibre(&m, &silent).unwrap();
    let cal = selection.calibre.as_ref();
    assert_eq!(cal.map(|c| c.name.as_str()), Some("ETA 2824-2"));
    assert_eq!(o.bph(&m, cal), Some(28800));
    assert_eq!(o.lift(&m, cal), 50.0);
    assert!(notes_of(&m, &selection, &o).is_empty());
    // A name the table does not know is only a label.
    let m: Manifest = toml::from_str("calibre = \"Bespoke 9999\"\n").unwrap();
    assert!(o.calibre(&m, &silent).unwrap().calibre.is_none());
    // --calibre wins over the line, and explicit values over both, with
    // a note for each disagreement.
    let m: Manifest =
        toml::from_str("calibre = \"2824-2\"\nbph = 21600\nlift = 52\nescape_teeth = 15\n")
            .unwrap();
    let selection = o.calibre(&m, &silent).unwrap();
    let cal = selection.calibre.as_ref();
    assert_eq!(o.bph(&m, cal), Some(21600));
    assert_eq!(o.lift(&m, cal), 52.0);
    assert_eq!(
        notes_of(&m, &selection, &o).len(),
        3,
        "{:?}",
        notes_of(&m, &selection, &o)
    );
    let o = options(None, Some(55.0), Some("Rolex 3235"));
    let selection = o.calibre(&m, &silent).unwrap();
    let cal = selection.calibre.as_ref();
    assert_eq!(cal.map(|c| c.name.as_str()), Some("Rolex 3235"));
    assert_eq!(o.lift(&m, cal), 55.0);
    let notes = notes_of(&m, &selection, &o);
    assert!(notes[0].contains("ETA 2824-2"), "{notes:?}");
    assert_eq!(notes.len(), 3, "{notes:?}");
}

/// A session file's assumed lift gives way to its calibre's, with no
/// note of a disagreement; one it was given stands (#2226).
#[test]
fn a_calibres_lift_outranks_a_session_files_assumed_one() {
    let o = options(None, None, None);
    let assumed: Manifest =
        toml::from_str("calibre = \"Unitas 6497-2\"\nlift = 52\nlift_known = false\n").unwrap();
    let selection = o.calibre(&assumed, &silent).unwrap();
    let a = analysis_of(&assumed, &selection, &o);
    assert_eq!((a.amplitude.lift_deg, a.lift_known), (44.0, true));
    assert!(notes_of(&assumed, &selection, &o).is_empty());
    let given: Manifest =
        toml::from_str("calibre = \"Unitas 6497-2\"\nlift = 52\nlift_known = true\n").unwrap();
    let selection = o.calibre(&given, &silent).unwrap();
    let a = analysis_of(&given, &selection, &o);
    assert_eq!((a.amplitude.lift_deg, a.lift_known), (52.0, true));
    let notes = notes_of(&given, &selection, &o);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("the session file says 52°"), "{notes:?}");
}

/// The user catalogue the custom-calibre tests read: a custom calibre
/// with an alias and a wheel, and a wheel override for a shipped one.
fn custom_user() -> UserCalibres {
    serde_json::from_value(serde_json::json!({
        "schema": calibre_store::SCHEMA,
        "custom":[{"name":"Bench 44","aliases":["Workshop-A"],"bph":21600,"lift_angle_deg":44.0,"escape_teeth":20,"wheels":[{"name":"third wheel","period_s":123.0}]}],
        "wheels":[{"calibre":"Rolex 3235","name":"third wheel","period_s":241.0}],
    })).unwrap()
}

/// The notes of a session file read with [`analysis_of`]'s settings.
fn notes_of(m: &Manifest, calibre: &SessionCalibre, o: &Options) -> Vec<String> {
    o.calibre_notes(m, calibre, &analysis_of(m, calibre, o))
}

/// The analysis settings a session file reads with under these options.
fn analysis_of(m: &Manifest, calibre: &SessionCalibre, o: &Options) -> AnalysisConfig {
    let ctx = Ctx {
        m,
        calibre,
        base: Path::new("."),
        o,
        say: &silent,
        quiet: true,
        card_clock: false,
        opened: take::OpenedOnce::of(Path::new("."), m),
        temperature: Default::default(),
    };
    stream_config(&ctx).unwrap().0.analysis
}

#[test]
fn custom_session_catalogue_preserves_value_context_precedence() {
    let user = custom_user();
    for (text, flag_bph, flag_lift, expected) in [
        (
            "calibre = \"Workshop-A\"",
            None,
            None,
            (Some(21600), 44.0, true),
        ),
        (
            // An assumed lift gives way to the calibre's (#2226).
            "calibre = \"Workshop-A\"\nbph = 18000\nlift = 52\nlift_known = false",
            None,
            None,
            (Some(18000), 44.0, true),
        ),
        (
            "calibre = \"Workshop-A\"\nbph = 18000\nlift = 52\nlift_known = false",
            Some(28800),
            Some(52.0),
            (Some(28800), 52.0, true),
        ),
        (
            "calibre = \"Unknown label\"\nlift_known = true",
            None,
            None,
            (None, 52.0, false),
        ),
    ] {
        let m: Manifest = toml::from_str(text).unwrap();
        let o = options(flag_bph, flag_lift, None);
        let selection = o.calibre_with(&m, &user, &silent).unwrap();
        let a = analysis_of(&m, &selection, &o);
        assert_eq!((a.bph, a.amplitude.lift_deg, a.lift_known), expected);
    }
}

#[test]
fn custom_session_catalogue_is_a_snapshot() {
    let mut user = custom_user();
    let m: Manifest = toml::from_str("calibre = \"Workshop-A\"").unwrap();
    let o = options(None, None, None);
    let selected = o.calibre_with(&m, &user, &silent).unwrap();
    assert_eq!(selected.calibre.as_ref().unwrap().name, "Bench 44");
    assert!(selected
        .wheels(21600)
        .iter()
        .any(|w| w.name == "third wheel" && w.period_s == 123.0));
    user.custom[0].lift_angle_deg = Some(60.0);
    user.custom[0].wheels[0].period_s = 999.0;
    assert_eq!(analysis_of(&m, &selected, &o).amplitude.lift_deg, 44.0);
    assert!(selected.wheels(21600).iter().any(|w| w.period_s == 123.0));
    assert!(options(None, None, Some("Unknown explicit"))
        .calibre_with(&m, &user, &silent)
        .is_err());
}

/// A calibre whose row gives no escape wheel names none, unless the
/// session file gives the teeth (#3493).
#[test]
fn a_calibre_without_escape_teeth_names_no_escape_wheel() {
    let o = options(None, None, None);
    for (text, turns) in [
        ("calibre = \"Omega 8500\"", None),
        ("calibre = \"Omega 8500\"\nescape_teeth = 20", Some(5.0)),
    ] {
        let m: Manifest = toml::from_str(text).unwrap();
        let selected = o
            .calibre_with(&m, &UserCalibres::default(), &silent)
            .unwrap();
        let escape = selected
            .wheels(28800)
            .into_iter()
            .find(|w| w.name == "escape wheel");
        assert_eq!(escape.map(|w| w.period_s), turns, "{text}");
    }
}

#[test]
fn a_shipped_calibres_wheel_override_is_read_unless_the_catalogue_is_empty() {
    let user = custom_user();
    let o = options(None, None, None);
    let shipped: Manifest = toml::from_str("calibre = \"Rolex 3235\"").unwrap();
    let selected = o.calibre_with(&shipped, &user, &silent).unwrap();
    assert!(selected
        .wheels(28800)
        .iter()
        .any(|w| w.name == "third wheel" && w.period_s == 241.0));
    let corpus = o
        .calibre_with(&shipped, &UserCalibres::default(), &silent)
        .unwrap();
    assert!(
        !corpus
            .wheels(28800)
            .iter()
            .any(|w| w.name == "third wheel" && w.period_s == 241.0),
        "regression adapter's explicit empty catalogue ignores ambient overrides"
    );
}

#[test]
fn consumed_manifest_toml_validation_keeps_aliases_legacy_fields_and_context() {
    for (text, field) in [
        ("bph=0", "bph"),
        ("lift=nan", "lift"),
        ("lift_angle=0", "lift"),
        ("escape_teeth=0", "escape_teeth"),
        ("card_ppm_fast=1000000", "card_ppm_fast"),
    ] {
        let m: Manifest = toml::from_str(text).unwrap();
        assert!(m
            .validate_analysis_inputs()
            .unwrap_err()
            .starts_with(&format!("{field}:")));
    }
    let text="calibre=\"Unknown label\"\nlift_angle=52\nlift_known=false\ncard_ppm_fast=0\ntolerance=\"old\"\n[limits]\nrate=99\n";
    let m: Manifest = toml::from_str(text).unwrap();
    m.validate_analysis_inputs().unwrap();
    assert_eq!(m.lift, Some(52.0));
    assert_eq!(m.lift_known, Some(false));
    assert_eq!(m.calibre.as_deref(), Some("Unknown label"));
    assert_eq!(m.card_ppm, Some(0.0));
    let encoded = toml::to_string(&m).unwrap();
    let again: Manifest = toml::from_str(&encoded).unwrap();
    again.validate_analysis_inputs().unwrap();
    assert_eq!(again.lift_known, m.lift_known);
    assert!(toml::from_str::<Manifest>("no_such_key=1").is_err());
}

#[test]
fn a_session_file_with_impossible_times_is_refused_before_any_audio() {
    let dir = std::env::temp_dir().join(format!("tg-times-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join(MANIFEST);
    for (text, field) in [
        ("settle_s = 0\nmeasure_s = -20\n", "measure_s"),
        ("settle_s = -20\nmeasure_s = 1\n", "settle_s"),
        ("measure_s = 0\n", "measure_s"),
        ("settle_s = nan\n", "settle_s"),
        (
            "[[recording]]\nfile = \"a.wav\"\nstart_s = nan\n",
            "a.wav: start_s",
        ),
        (
            "[[recording]]\nfile = \"a.wav\"\nstart_s = -1\n",
            "a.wav: start_s",
        ),
        (
            "[[recording]]\nfile = \"a.wav\"\nend_s = 0\n",
            "a.wav: end_s",
        ),
        (
            "[[recording]]\nfile = \"a.wav\"\nsettle_s = inf\n",
            "a.wav: settle_s",
        ),
        (
            "[[recording]]\nfile = \"a.wav\"\nmeasure_s = -5\n",
            "a.wav: measure_s",
        ),
    ] {
        let text = if text.contains("[[recording]]") {
            text.to_string()
        } else {
            format!("{text}[[recording]]\nfile = \"a.wav\"\n")
        };
        fs::write(&f, &text).unwrap();
        let err = load_manifest_file(&f).unwrap_err();
        assert!(err.contains(&format!("{field} is")), "{text}: {err}");
    }
    fs::write(
        &f,
        "settle_s = 0\nmeasure_s = 10\n[[recording]]\nfile = \"a.wav\"\nstart_s = 0\nend_s = 60\n",
    )
    .unwrap();
    load_manifest_file(&f).unwrap();
    fs::remove_dir_all(&dir).ok();
}

/// Without a clock log, a recording's USB lines set the rate, as in
/// `series` and `long`; read on the sound card's clock, as `regress`
/// sets readings beside tg's, they don't.
#[test]
fn usb_lines_set_the_rate_without_a_clock_log() {
    use crate::synth::{generate, SynthConfig};
    let dir = std::env::temp_dir().join(format!("tg-session-usb-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let cfg = SynthConfig {
        duration_s: 120.0,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 3.0);
    // The lines of a card 20 ppm slow: a true 5, 6 and 7 kHz lands
    // 20 ppm high on its clock.
    let fs_hz = audio.sample_rate as f64;
    for (f, a) in [(5000.0, 0.002), (6000.0, 0.003), (7000.0, 0.002)] {
        let f = f * (1.0 + 20e-6);
        for (i, v) in audio.samples.iter_mut().enumerate() {
            *v += (a * (2.0 * std::f64::consts::PI * f * i as f64 / fs_hz).sin()) as f32;
        }
    }
    audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
    fs::write(
        dir.join(MANIFEST),
        "bph = 28800\nlift = 52\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let (m, base, _) = load_manifest_file(&dir.join(MANIFEST)).unwrap();
    let o = options(None, None, None);
    let selection = o.calibre(&m, &silent).unwrap();
    let read = |card_clock| {
        let c = Ctx {
            m: &m,
            calibre: &selection,
            base: &base,
            o: &o,
            say: &silent,
            quiet: true,
            card_clock,
            opened: take::OpenedOnce::of(&base, &m),
            temperature: Default::default(),
        };
        read_one(&m.recordings[0], &c).unwrap().measurement
    };
    let card = read(true);
    assert!(!card.calibrated);
    let on_card = card.rate_s_per_day.unwrap();
    assert!(
        (on_card - 3.0).abs() < 0.3,
        "rate on the card's clock {on_card}"
    );
    let usb = read(false);
    assert!(usb.calibrated, "the USB lines were not used");
    let corrected = usb.rate_s_per_day.unwrap();
    // 20 ppm is 1.728 s/d.
    assert!(
        (on_card - corrected - 1.728).abs() < 0.1,
        "{on_card} on the card's clock, {corrected} on the USB lines'"
    );
    // The JSON reading says what the clock corrects and where it came
    // from, as the app's clock line does (#714).
    let json = serde_json::to_value(&usb).unwrap();
    let ppm = json["clock_ppm"].as_f64().unwrap();
    // The card runs 20 ppm slow: negative, as every clock ppm is
    // positive when the card runs fast (#657).
    assert!((ppm + 20.0).abs() < 0.5, "{json}");
    let source = json["clock_source"].as_str().unwrap();
    assert!(source.contains("USB lines"), "{source}");
    let _ = fs::remove_dir_all(&dir);
}

/// Loose files read a reserve only from the folder they share, never
/// from the working folder (#1879).
#[test]
fn loose_files_read_their_own_folders_reserve() {
    let p = |s: &str| PathBuf::from(s);
    assert_eq!(
        take_folder(&[p("../b/DU.wav"), p("../b/DD.wav")]),
        Some(p("../b"))
    );
    assert_eq!(take_folder(&[p("DU.wav"), p("DD.wav")]), Some(p(".")));
    assert_eq!(take_folder(&[p("a/DU.wav"), p("b/DD.wav")]), None);
    assert_eq!(take_folder(&[p("w/session.toml")]), Some(p("w")));
    let dir = std::env::temp_dir();
    assert_eq!(take_folder(std::slice::from_ref(&dir)), Some(dir));
}

/// A Power Reserve Test's folder gives its run in `power_reserve`; a
/// folder without one has no such key, and a broken file is an error.
#[test]
fn a_power_reserve_take_gives_its_run() {
    use crate::power_reserve::{self, Ending, Heard, Results};
    let base = std::env::temp_dir().join(format!("tg-session-reserve-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    assert_eq!(power_reserve_of(&base), Ok(None));
    let heard = Heard {
        first_s: Some(2.0),
        last_s: Some(2.0 + 151_200.0),
        one_side: false,
        pauses: Vec::new(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };
    let r = Results::of(
        &heard,
        Ending::Stopped,
        "2026-10-22T16:15:00Z",
        "CL",
        true,
        |s| s,
    )
    .unwrap();
    power_reserve::write(&base, &r).unwrap();
    assert_eq!(power_reserve_of(&base), Ok(Some(r.clone())));
    let s = Session {
        names: Default::default(),
        schema: String::new(),
        software: serde_json::Value::Null,
        input: serde_json::Value::Null,
        watch: None,
        calibre: None,
        owner: None,
        notes: None,
        bph: Some(28800),
        lift_deg: 52.0,
        lift_known: true,
        readings: Vec::new(),
        left_out: Vec::new(),
        report: session::evaluate(&[]),
        power_reserve: Some(r),
        poise: Vec::new(),
        poise_compare: None,
        poise_trial: None,
        text_reports: Vec::new(),
        csv_reports: Vec::new(),
    };
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!(v["power_reserve"]["run_s"], 151_200.0);
    assert_eq!(v["power_reserve"]["ending"], "stopped");
    let none = Session {
        power_reserve: None,
        ..s
    };
    assert!(serde_json::to_value(&none)
        .unwrap()
        .get("power_reserve")
        .is_none());
    fs::write(base.join(power_reserve::FILE), "{").unwrap();
    assert!(power_reserve_of(&base).is_err());
    let _ = fs::remove_dir_all(&base);
}

/// Every left-out line gives its stretch as a span, and a stretch that
/// ended within its Settle says so in core's one wording; one saved
/// with its start equal to its end, which keeps only where it ended,
/// reads "to 13 s", never "at 13 s" (Hugh 102 on #2159).
#[test]
fn a_left_out_line_gives_its_stretch_and_ended_in_settle() {
    let entry = |start: Option<f64>, end: Option<f64>| RecordingEntry {
        file: "audio-001.flac".into(),
        position: Some("DU".into()),
        start_s: start,
        end_s: end,
        ..Default::default()
    };
    let nothing = take::NoReading::Nothing;
    assert_eq!(
        LeftOut::new(&entry(Some(0.0), Some(13.0)), &nothing).text(),
        "audio-001.flac, Dial Up (DU), 0\u{2013}13 s, left out: ended in Settle"
    );
    assert_eq!(
        LeftOut::new(&entry(Some(13.1), Some(13.1)), &nothing).text(),
        "audio-001.flac, Dial Up (DU), to 13 s, left out: ended in Settle"
    );
    let unsettled = take::NoReading::Unsettled {
        file: "audio-001.flac".into(),
        settle_s: 1000.0,
        length_s: 80.0,
    };
    assert_eq!(
        LeftOut::new(&entry(None, None), &unsettled).text(),
        "audio-001.flac, Dial Up (DU), 0\u{2013}80 s, left out: a settle_s of 1000 s \
         leaves nothing of its 80 s stretch to read; give it a shorter settle_s"
    );
    let outside = take::NoReading::Outside("out".into());
    assert_eq!(
        LeftOut::new(&entry(Some(90.0), None), &outside).text(),
        "audio-001.flac, Dial Up (DU), from 90 s, left out: out"
    );
}

/// The same `duration_s` of a watch in each of `files`.
fn write_watch(files: &[PathBuf], duration_s: f64) {
    use crate::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        duration_s,
        sample_rate: 16_000,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 3.0);
    for f in files {
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        audio::write_wav(f, &audio).unwrap();
    }
}

/// A take's entries of one recording are measured from one read of its
/// sound, each over its own stretch (#4298): the second is still read once
/// the sound is gone, and as it is when read alone.
#[test]
fn entries_of_one_recording_are_read_from_its_sound_once() {
    let dir = std::env::temp_dir().join(format!("tg-session-once-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let wav = dir.join("take.wav");
    write_watch(std::slice::from_ref(&wav), 60.0);
    let m: Manifest = toml::from_str(
        "bph = 28800\nlift = 52\nsettle_s = 0.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 25.0\n\
         masked = [[10.0, 12.0]]\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"CD\"\nstart_s = 30.0\n",
    )
    .unwrap();
    let o = Options {
        no_shape: true,
        no_cycles: true,
        ..Default::default()
    };
    let selection = o.calibre(&m, &silent).unwrap();
    let ctx = || Ctx::of(&m, &selection, &dir, &o, &silent, true);
    let json = |r: Reading| serde_json::to_value(r).unwrap();
    let alone = json(read_one(&m.recordings[1], &ctx()).unwrap());
    let c = ctx();
    read_one(&m.recordings[0], &c).unwrap();
    fs::remove_file(&wav).unwrap();
    assert_eq!(json(read_one(&m.recordings[1], &c).unwrap()), alone);
    assert!(read_one(&m.recordings[1], &ctx()).is_err());
    let _ = fs::remove_dir_all(&dir);
}

/// Every entry of one recording reads as it does alone, on Auto, whatever
/// masks and clock logs the entries before it have.
#[test]
fn entries_of_one_recording_keep_their_own_clocks_and_masks() {
    let dir = std::env::temp_dir().join(format!("tg-session-clocks-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    write_watch(&[dir.join("take.wav")], 120.0);
    let log = |ppm: f64| {
        let mut t = String::from("audio_s,unix_s\n");
        for i in 0..=12 {
            let s = f64::from(i) * 10.0;
            t += &format!("{s},{:.6}\n", 1.7e9 + s * (1.0 + ppm * 1e-6));
        }
        t
    };
    fs::write(dir.join("c1.csv"), log(0.0)).unwrap();
    fs::write(dir.join("c2.csv"), log(500.0)).unwrap();
    let m: Manifest = toml::from_str(
        "lift = 52\nsettle_s = 0.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 50.0\n\
         masked = [[0.0, 20.0], [70.0, 100.0]]\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"CD\"\nstart_s = 60.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"CU\"\nclock = \"c1.csv\"\n\
         masked = [[30.0, 40.0]]\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"CL\"\nclock = \"c2.csv\"\n",
    )
    .unwrap();
    let o = Options {
        no_shape: true,
        no_cycles: true,
        ..Default::default()
    };
    let selection = o.calibre(&m, &silent).unwrap();
    let ctx = || Ctx::of(&m, &selection, &dir, &o, &silent, true);
    let json = |r: Reading| serde_json::to_value(r).unwrap();
    let c = ctx();
    let entries = m.recordings.iter();
    let together: Vec<_> = entries.map(|e| json(read_one(e, &c).unwrap())).collect();
    for (e, read) in m.recordings.iter().zip(&together) {
        assert_eq!(
            *read,
            json(read_one(e, &ctx()).unwrap()),
            "{:?}",
            e.position
        );
    }
    let rate = |i: usize| &together[i]["measurement"]["rate_s_per_day"];
    assert_ne!(rate(2), rate(3), "each on its own log");
    let _ = fs::remove_dir_all(&dir);
}

/// The files of a long take, named from another folder, are read whole for
/// its run from the folder they are in; of files in two folders, or in two
/// positions, no run is asked for. Each gives its report (#4751).
#[test]
fn a_long_takes_files_named_from_another_folder_are_reported() {
    let dir = std::env::temp_dir().join(format!("tg-session-named-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let at = |name: &str| dir.join(name);
    let files = ["a/DU_1.wav", "a/DU_2.wav", "a/DD_2.wav", "b/DU_2.wav"].map(at);
    write_watch(&files, 300.0);
    let [first, same, turned, elsewhere] = &files;
    let o = Options {
        no_shape: true,
        no_cycles: true,
        ..Default::default()
    };
    for (second, whole) in [(same, 1), (turned, 0), (elsewhere, 0)] {
        // Ten minutes named over and over: as much sound as a long run.
        let times = (crate::power_reserve::LONG_TAKE_S / 600.0).ceil() as usize;
        let named: Vec<PathBuf> = std::iter::repeat_n([first, second], times)
            .flatten()
            .cloned()
            .collect();
        let read_whole = std::cell::Cell::new(0);
        let say = |said: Said| {
            if matches!(said, Said::ReadingWhole) {
                read_whole.set(read_whole.get() + 1);
            }
        };
        let take = Take::open(&named, &o, &say).unwrap();
        let read = take.read(&o, serde_json::json!({}), &say);
        let n = read.map(|s| s.readings.len());
        assert_eq!(n, Ok(2 * times), "{}", second.display());
        assert_eq!(read_whole.get(), whole, "{}", second.display());
    }
    let _ = fs::remove_dir_all(&dir);
}
