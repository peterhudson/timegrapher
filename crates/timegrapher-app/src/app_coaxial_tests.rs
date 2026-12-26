//! A co-axial calibre in the app (#2313, beta): what it is read for, live
//! and opened, and what its card says.

use super::*;
use timegrapher_core::escapement::Escapement::{CoAxial, SwissLever};

/// A co-axial calibre picked is listened to as one: a session started
/// with it, and one listening when it is picked, read for a co-axial; a
/// lever's picked after it reads for a lever again.
#[test]
fn a_co_axial_calibre_is_listened_to_as_one() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.escapement(), SwissLever);
    app.set_calibre("Omega 3861".into());
    assert_eq!(app.escapement(), CoAxial);
    assert_eq!(app.live_config().analysis.amplitude.escapement, CoAxial);
    app.reset_session(48000, "syn".into());
    let read_for = |app: &TimegrapherApp| {
        app.bench
            .recording
            .live
            .as_ref()
            .unwrap()
            .config()
            .analysis
            .amplitude
            .escapement
    };
    assert_eq!(read_for(&app), CoAxial);
    app.set_calibre("ETA 2824-2".into());
    app.keep_escapement();
    assert_eq!(read_for(&app), SwissLever);
    app.set_calibre("Omega 8500".into());
    app.keep_escapement();
    assert_eq!(read_for(&app), CoAxial);
}

/// A take's session file's `escapement` outranks its calibre's, as core
/// reads it, and is saved back with the take; a microphone setup put back
/// has none.
#[test]
fn a_session_files_escapement_outranks_the_calibres() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let mic = app.watch_setup();
    let m = Manifest {
        calibre: Some("ETA 2824-2".into()),
        escapement: Some(CoAxial),
        ..Default::default()
    };
    app.apply_manifest_placed(&m, &[], None, None);
    assert_eq!(app.escapement(), CoAxial);
    assert_eq!(app.manifest_header().escapement, Some(CoAxial));
    // The watch setup carries the key: put back, each setup reads as it
    // did (Vernon on #2319).
    let keyed = app.watch_setup();
    app.set_watch_setup(mic.clone());
    assert_eq!(app.bench.take.escapement_set, None);
    assert_eq!(app.escapement(), SwissLever);
    app.set_watch_setup(keyed);
    assert_eq!(app.bench.take.escapement_set, Some(CoAxial));
    assert_eq!(app.escapement(), CoAxial);
    let m = Manifest {
        calibre: Some("Omega 3861".into()),
        escapement: Some(SwissLever),
        ..Default::default()
    };
    app.apply_manifest_placed(&m, &[], None, None);
    assert_eq!(app.escapement(), SwissLever);
    // A file with no key: the calibre's.
    let m = Manifest {
        calibre: Some("Omega 3861".into()),
        ..Default::default()
    };
    app.apply_manifest_placed(&m, &[], None, None);
    assert_eq!(app.escapement(), CoAxial);
    assert_eq!(app.manifest_header().escapement, None);
    app.set_watch_setup(mic);
    assert_eq!(app.bench.take.escapement_set, None);
    assert_eq!(app.escapement(), SwissLever);
}

/// A co-axial's card sets its lift angle as a lever's does, where a pin
/// lever's or a detent's says it is not supported in its place; its
/// calibre says how it is read.
#[test]
fn a_co_axial_calibres_lift_is_set_as_a_levers() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_calibre("Omega 3861".into());
    assert!(app.escapement_unsupported().is_none());
    assert!(app.lift_settable(), "the 3861 has no lift in the table");
    let x = app.cal.find("Omega 3861").unwrap().escapement().unwrap();
    assert_eq!(x.tag(), timegrapher_core::calibres::Escapement::COAXIAL_TAG);
    assert_eq!(x.sentence(), timegrapher_core::calibres::COAXIAL_SENTENCE);
}

/// The amplitude's co-axial caveat keeps the owner's full words wherever
/// they fit, and tries each of core's shorter ones in turn, down to
/// "Beta", before the count (Hugh on #2319, Norm on #2332).
#[test]
fn the_estimate_chip_tries_shorter_words_before_the_count() {
    use timegrapher_core::measure::{Caveat, COAXIAL_ESTIMATE_SHORTER, COAXIAL_SHORTEST};
    let c = Caveat::CoaxialEstimate;
    let one = [(c.short(52.0, 0).unwrap(), c.long(None).unwrap())];
    assert_eq!(one[0].0, "co-axial escapement estimate (beta)");
    let words = |room: usize| readouts::limits_chip_words(&one, |w| w.len() <= room);
    assert_eq!(words(99), "Co-axial Escapement Estimate (beta)");
    assert_eq!(words(30), "Co-axial Estimate (beta)");
    assert_eq!(words(10), "Beta");
    assert_eq!(words(3), "", "a bare chip where not even Beta fits");
    assert_eq!(
        COAXIAL_ESTIMATE_SHORTER.len(),
        "Co-axial Estimate (beta)".len()
    );
    assert_eq!(COAXIAL_SHORTEST.len(), "Beta".len());
    let two = [one[0].clone(), one[0].clone()];
    let words = |room: usize| readouts::limits_chip_words(&two, |w| w.len() <= room);
    assert_eq!(words(30), "Co-axial Estimate (beta) +1");
    assert_eq!(words(10), "Beta +1");
    // A limit with no shorter form still falls to the count.
    let other = [("clipped".to_string(), "Clipped.".to_string())];
    let words = |room: usize| readouts::limits_chip_words(&other, |w| w.len() <= room);
    assert_eq!(words(7), "Clipped");
    assert_eq!(
        words(6),
        "",
        "no shorter form: \"1 limit\" doesn't fit either"
    );
}

/// The Beat Error chip's co-axial words where the unlock gave a beat
/// error fall to "Beta" before the count; where it gave none, the reason
/// is kept whole or the count is shown, as before (Norm on #2332).
#[test]
fn the_beat_error_chip_falls_to_beta_before_the_count() {
    use timegrapher_core::measure::{Caveat, DropWhy};
    let chip = |why: Option<DropWhy>, room: usize| {
        let c = Caveat::CoaxialBeatError { why };
        let one = [(c.short(52.0, 0).unwrap(), c.long(None).unwrap())];
        readouts::limits_chip_words(&one, |w| w.len() <= room)
    };
    assert_eq!(chip(None, 99), "Co-axial (beta)");
    assert_eq!(chip(None, 10), "Beta");
    assert_eq!(chip(Some(DropWhy::UnlockNotFound), 10), "1 limit");
}

/// A co-axial's Amplitude and Beat Error chips say "beta" at every window
/// width, in the shortest of core's forms that fits, never only "1 limit"
/// (#2332, Norm's re-check: "1 limit" at 1280, no words at 1000 and 800).
/// The one exception is 800 in Quick Listen, where the Listen card's three
/// icons leave the trend row too little room: there both cards keep a bare
/// warning chip, its hover giving the whole sentence (Hugh on #2882).
/// Live, Omega 8500 picked, as the shakedown ran.
#[test]
fn a_co_axial_cards_chips_say_beta_wherever_it_fits() {
    let ctx = super::tests::themed();
    let mut apps = [false, true].map(listening_to_an_omega_8500);
    for (quick_listen, w) in [
        (false, 2560.0),
        (false, 1920.0),
        (false, 1280.0),
        (false, 1000.0),
        (false, 800.0),
        (true, 1000.0),
        (true, 900.0),
        (true, 800.0),
    ] {
        let app = &mut apps[usize::from(quick_listen)];
        let (row, text) = super::readouts_tests::card_row(app, &ctx, w, None);
        let at = format!("{w}, Quick Listen {quick_listen}");
        let beta = text
            .lines()
            .filter(|l| l.to_lowercase().contains("beta"))
            .count();
        let bare = quick_listen && w == 800.0;
        assert_eq!(
            beta,
            if bare { 0 } else { 2 },
            "Amplitude's and Beat Error's chips at {at}: {text}"
        );
        assert!(
            !text.lines().any(|l| l == "1 limit"),
            "a bare count at {at}: {text}"
        );
        // Both cards draw their chip, bare or not: never dropped.
        let amplitude = row
            .captions
            .iter()
            .find(|c| c.0 == "Amplitude" || c.0 == "Amp.")
            .expect("the Amplitude card drawn")
            .1;
        let chips = row
            .chips
            .iter()
            .filter(|c| c.left() >= amplitude.left() - 1.0)
            .count();
        assert_eq!(chips, 2, "Amplitude's and Beat Error's chips at {at}");
    }
}

/// The app listening live to a synthetic Omega 8500 (25,200 bph, 190°,
/// +3 s/d, 0.6 ms) for 60 s, its readings pinned; Quick Listen's three
/// icons on the Listen card with `quick_listen`.
fn listening_to_an_omega_8500(quick_listen: bool) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_calibre("Omega 8500".into());
    assert_eq!(app.escapement(), CoAxial);
    app.reset_session(48000, "syn".into());
    let cfg = timegrapher_core::synth::SynthConfig {
        bph: 25_200,
        duration_s: 60.0,
        rate_s_per_day: 3.0,
        beat_error_ms: 0.6,
        ..Default::default()
    };
    let audio = timegrapher_core::synth::generate(&cfg, |_| 190.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        if live.push(b) {
            live.read_as_file_now();
            let r = live.reading(app.bench.take.average_s);
            app.bench.results.trend.push(TrendPoint::of(r.time_s, &r));
        }
    }
    app.poll();
    app.refresh_trend();
    app.bench.panes_view.readings_pinned = true;
    app.bench.recording.quick_listen = quick_listen;
    app
}

/// The Beat Error chip says where a co-axial's beat error comes from in
/// core's short words, for each reason there is none (Vernon on #2319).
#[test]
fn the_beat_error_chip_says_why_a_co_axial_has_none() {
    use timegrapher_core::measure::{Caveat, DropWhy};
    for (why, short, chip) in [
        (None, "co-axial (beta)", "Co-axial (beta)"),
        (
            Some(DropWhy::UnlockNotFound),
            "co-axial: unlock not found",
            "Co-axial: Unlock Not Found",
        ),
        (
            Some(DropWhy::UnlockInconsistent),
            "co-axial: the unlock's signs disagree beyond their spread",
            "Co-axial: the Unlock's Signs Disagree Beyond Their Spread",
        ),
    ] {
        let c = Caveat::CoaxialBeatError { why };
        let one = [(c.short(52.0, 0).unwrap(), c.long(None).unwrap())];
        assert_eq!(one[0].0, short, "{why:?}");
        assert_eq!(readouts::limits_chip_words(&one, |_| true), chip, "{why:?}");
    }
}

/// The app's whole-take log of a co-axial session is read for a co-axial:
/// no drop beat error, and the reading says where its beat error comes
/// from (Norm on #2319).
#[test]
fn a_co_axial_sessions_whole_take_log_is_read_as_one() {
    use timegrapher_core::measure::Caveat;
    use timegrapher_core::synth::{generate, SynthConfig};
    let audio = generate(
        &SynthConfig {
            bph: 28_800,
            duration_s: 30.0,
            beat_error_ms: 0.6,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    for escapement in [CoAxial, SwissLever] {
        let mut cfg = timegrapher_core::live::LiveConfig::default();
        cfg.analysis.bph = Some(28_800);
        cfg.analysis.amplitude.escapement = escapement;
        let mut live = LiveAnalyzer::new(48_000, cfg);
        live.push(&audio.samples);
        let log = crate::steady::log_of(&live).expect("a log");
        assert_eq!(log.escapement, escapement);
        let m = timegrapher_core::session::measure(&log, None, 0.0, log.duration_s);
        let said = m
            .caveats
            .iter()
            .any(|c| matches!(c, Caveat::CoaxialBeatError { .. }));
        assert_eq!(
            m.beat_error_ms.is_none(),
            escapement == CoAxial,
            "{escapement:?}"
        );
        assert_eq!(said, escapement == CoAxial, "{escapement:?}");
    }
}

/// A stopped co-axial card still finding the beat at the watch's last
/// beat reads as the saved read of its own span: read for a co-axial, so
/// no drop beat error and its co-axial caveat (Norm on #2319; the lever's
/// case is `a_stopped_card_still_finding_reads_its_own_span`).
#[test]
fn a_stopped_co_axial_card_reads_its_own_span_as_a_co_axial() {
    use timegrapher_core::measure::Caveat;
    let base = std::env::temp_dir().join(format!("tg-coaxial-span-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&base);
    let mut app =
        super::readouts_tests::stopped_short_return_as(&base, (30.0, 20.0, 11.0), |app| {
            app.bench.take.escapement_set = Some(CoAxial)
        });
    assert_eq!(app.escapement(), CoAxial);
    let mut read = 0;
    for average in timegrapher_core::live::AVERAGES {
        app.bench.take.average_s = average;
        let _ = app.whole_take();
        let s = app.stopped_take().expect("stopped");
        let at = timegrapher_core::beats::last_watch_beat_s(s.live.beats()).expect("a last beat");
        if !s.live.reading_at(at, average).finding_beat {
            continue;
        }
        let own = app.own_span_read(at - average, at).expect("its span read");
        let r = app.card_reading().expect("a reading");
        assert!(!r.finding_beat, "{average} s: {r:?}");
        assert_eq!(own.beat_error_ms, None, "{average} s: {own:?}");
        assert_eq!(r.beat_error_ms, None, "{average} s: {r:?}");
        if r.watch_heard {
            read += 1;
            assert!(
                r.caveats
                    .iter()
                    .any(|c| matches!(c, Caveat::CoaxialBeatError { .. })),
                "{average} s: {:?}",
                r.caveats
            );
        }
    }
    assert!(read > 0, "a card read as its own span's saved read");
    let _ = std::fs::remove_dir_all(base);
}

/// Sound never saved keeps its calibre and escapement in its
/// session.json as it is heard, a calibre picked mid-take included, and
/// opens with them: a co-axial's read for a co-axial (#2396).
#[test]
fn unsaved_sound_opens_with_the_calibre_it_was_heard_with() {
    use timegrapher_core::recorder::{recorded_setup, Recorder};
    let scratch = std::env::temp_dir().join(format!("tg-coax-unsaved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let r = Recorder::start(&scratch, app.info("test", 8000, 16)).unwrap();
    let dir = r.dir().to_path_buf();
    assert_eq!(recorded_setup(&dir).unwrap().calibre, None);
    app.bench.session.recorder = Some(r);
    // One that changes neither lift nor beat rate is written too.
    app.set_calibre("Bench Calibre".into());
    let heard = recorded_setup(&dir).unwrap().calibre;
    assert_eq!(heard.as_deref(), Some("Bench Calibre"));
    app.set_calibre("ETA 2824-2".into());
    app.set_calibre("Omega 3861".into());
    let heard = recorded_setup(&dir).unwrap();
    assert_eq!(heard.calibre.as_deref(), Some("Omega 3861"));
    assert_eq!(heard.escapement, None);
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.put_recorded(heard, &dir);
    assert_eq!(opened.bench.take.calibre, "Omega 3861");
    assert_eq!(opened.escapement(), CoAxial);
    assert_eq!(opened.bench.take.lift_deg, app.bench.take.lift_deg);
    assert_eq!(opened.lift_known(), app.lift_known());
    // The take's own escapement, set by the file it came from, goes too.
    let m = Manifest {
        calibre: Some("ETA 2824-2".into()),
        escapement: Some(CoAxial),
        ..Default::default()
    };
    app.apply_manifest_placed(&m, &[], None, None);
    app.note_settings();
    let heard = recorded_setup(&dir).unwrap();
    assert_eq!(heard.escapement, Some(CoAxial));
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.put_recorded(heard, &dir);
    assert_eq!(opened.escapement(), CoAxial);
    drop(app);
    let _ = std::fs::remove_dir_all(&scratch);
}

/// A custom calibre the user set to co-axial is listened to as one, as a
/// table row is (#2387); set back to a Swiss lever, as a lever.
#[test]
fn a_custom_co_axial_calibre_is_listened_to_as_one() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut c = crate::calibre_ui::custom("Bench CA", []);
    c.bph = Some(21600);
    c.escapement = timegrapher_core::calibres::Escapement::added_by_you("co-axial");
    app.cal.user.custom.push(c);
    app.set_calibre("Bench CA".into());
    assert_eq!(app.escapement(), CoAxial);
    assert_eq!(app.live_config().analysis.amplitude.escapement, CoAxial);
    app.cal.user.custom[0].escapement = None;
    assert_eq!(app.escapement(), SwissLever);
}

/// A take opened as a lever's and read again for the co-axial calibre
/// picked over it: the whole take beside the Beat Error card is read for
/// the co-axial too, as its card is, never kept from the lever's read
/// (#2600). The pick reads the take again at the calibre's beat rate, and
/// the frames run as the window runs them: escapement, poll, then the
/// panes.
#[test]
fn a_co_axial_picked_over_an_opened_take_reads_its_whole_take_again() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-coax-whole-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            bph: 21_600,
            duration_s: 40.0,
            beat_error_ms: 0.6,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let path = base.join("coaxial_DU.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for s in &audio.samples {
        w.write_sample((s * 20_000.0) as i16).unwrap();
    }
    w.finalize().unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.open_recording(&path, false);
    let ctx = super::tests::themed();
    // The window's frames until the take is read and its whole take has
    // come from the background, then 50 more, as a hover read a while
    // after the pick sees it.
    let settled = |app: &mut TimegrapherApp| {
        let start = std::time::Instant::now();
        let mut after = None::<usize>;
        loop {
            app.keep_escapement();
            app.poll();
            super::tests::frames(app, &ctx, 1);
            let read = app.bench.recording.batch.is_none();
            if let Some(w) = app.whole_take_shown(&ctx).filter(|_| read) {
                let n = after.get_or_insert(0);
                *n += 1;
                if *n > 50 {
                    return w;
                }
            }
            assert!(start.elapsed().as_secs() < 300, "never read");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    };
    let lever = settled(&mut app);
    assert_eq!(app.escapement(), SwissLever);
    let drop = lever.m.beat_error().expect("a lever's beat error");
    assert!((drop - 0.6).abs() < 0.1, "{drop}");
    app.pick_calibre("Omega 3861".into());
    assert_eq!(app.escapement(), CoAxial);
    // The take read again lands read for the co-axial: before any frame
    // sets the engine's escapement, so no reading is made for the lever
    // and thrown away (Vernon 137).
    let start = std::time::Instant::now();
    while app.bench.recording.batch.is_some() {
        app.poll();
        assert!(start.elapsed().as_secs() < 300, "never read");
    }
    let engine = app.bench.recording.live.as_ref().expect("the engine");
    assert_eq!(engine.config().analysis.amplitude.escapement, CoAxial);
    let shown = settled(&mut app);
    // What reading the whole take afresh gives now, for the co-axial.
    *app.bench.results.whole_take.borrow_mut() = None;
    let afresh = app.whole_take().expect("the whole take");
    assert_eq!(
        afresh.m.beat_error_ms, None,
        "a co-axial has no drop figure"
    );
    assert_eq!(
        (shown.m.beat_error(), shown.m.beat_error_ms),
        (afresh.m.beat_error(), afresh.m.beat_error_ms),
        "the whole take shown is read for the co-axial"
    );
    // A lever's calibre at the same beat rate: no new rate reads the take
    // again, the new escapement does, so its beats are found for the
    // lever, as a take opened and set to it straight from Not Set reads
    // (Walter 93).
    app.pick_calibre("Miyota 8215".into());
    assert_eq!(app.bench.take.bph, Some(21_600));
    assert!(app.bench.recording.batch.is_none(), "no new beat rate");
    app.keep_escapement();
    assert!(app.bench.recording.batch.is_some(), "read again");
    let lever_again = settled(&mut app);
    let engine = app.bench.recording.live.as_ref().expect("the engine");
    assert_eq!(engine.config().analysis.amplitude.escapement, SwissLever);
    let mut straight = TimegrapherApp::with_devices(Vec::new(), None);
    straight.open_recording(&path, false);
    let _ = settled(&mut straight);
    straight.pick_calibre("Miyota 8215".into());
    let straight_whole = settled(&mut straight);
    let beats = |a: &TimegrapherApp| a.bench.recording.live.as_ref().map(|l| l.beats().len());
    assert_eq!(beats(&app), beats(&straight));
    assert_eq!(
        (lever_again.m.beat_error_ms, lever_again.m.rate_s_per_day),
        (
            straight_whole.m.beat_error_ms,
            straight_whole.m.rate_s_per_day
        ),
        "read for the lever as a take set to it straight away"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Each take opened is read for its own escapement from the start, never
/// the take on show before it: a co-axial calibre's take opened after a
/// lever's, and a lever's after it (Vernon 137 and Norm 69 on #2670).
#[test]
fn a_take_opened_is_read_for_its_own_escapement() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-coax-opens-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let audio = generate(
        &SynthConfig {
            bph: 21_600,
            duration_s: 15.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let take = |name: &str, calibre: &str| {
        let dir = base.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let mut w = hound::WavWriter::create(dir.join("take_DU.wav"), spec).unwrap();
        for s in &audio.samples {
            w.write_sample((s * 20_000.0) as i16).unwrap();
        }
        w.finalize().unwrap();
        let toml = format!(
            "calibre = \"{calibre}\"\nbph = 21600\n\n[[recording]]\nfile = \"take_DU.wav\"\nposition = \"DU\"\n"
        );
        std::fs::write(dir.join("session.toml"), toml).unwrap();
        dir
    };
    let lever = take("lever", "ETA 2824-2");
    let coaxial = take("coaxial", "Omega 3861");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    for (dir, escapement) in [
        (&lever, SwissLever),
        (&coaxial, CoAxial),
        (&lever, SwissLever),
    ] {
        app.open_recording(dir, false);
        let start = std::time::Instant::now();
        while app.bench.recording.batch.is_some() {
            app.poll();
            assert!(start.elapsed().as_secs() < 300, "never read");
        }
        assert_eq!(app.escapement(), escapement, "{}", dir.display());
        // As it lands, before any frame sets the engine's escapement.
        let engine = app.bench.recording.live.as_ref().expect("the engine");
        let read_for = engine.config().analysis.amplitude.escapement;
        assert_eq!(read_for, escapement, "{}", dir.display());
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A take read beside the one on show, as the Full Wind compare take is
/// (`read_compare_take`), keeps the escapement its own file gives, either
/// way round; only a take opened to go on show is read for the escapement
/// on show (Norm 69 on #2670).
#[test]
fn a_take_read_beside_the_one_on_show_keeps_its_own_escapement() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let file = |calibre: &str| Manifest {
        calibre: Some(calibre.into()),
        ..Default::default()
    };
    let read_for =
        |s: timegrapher_core::take::EntrySettings| s.stream.analysis.amplitude.escapement;
    // Not Set on show: a 3861's file reads for a co-axial.
    assert_eq!(app.escapement(), SwissLever);
    assert_eq!(read_for(app.entry_settings(&file("Omega 3861"))), CoAxial);
    assert_eq!(
        read_for(app.shown_entry_settings(&file("Omega 3861"))),
        SwissLever
    );
    // A 3861 on show: an ETA's file reads for a lever.
    app.set_calibre("Omega 3861".into());
    assert_eq!(
        read_for(app.entry_settings(&file("ETA 2824-2"))),
        SwissLever
    );
    assert_eq!(
        read_for(app.shown_entry_settings(&file("ETA 2824-2"))),
        CoAxial
    );
}

/// A custom calibre's escapement changed in place while its take is on
/// show: the engine reads for the new one and the whole take kept from
/// the old is read again (`keep_escapement` moves the revision, #2600;
/// Vernon 137).
#[test]
fn an_escapement_changed_in_place_reads_the_whole_take_again() {
    let mut app = super::tests::synthetic(30.0, 5.0);
    let mut c = crate::calibre_ui::custom("Bench CA", []);
    c.bph = Some(28_800);
    app.cal.user.custom.push(c);
    app.set_calibre("Bench CA".into());
    app.keep_escapement();
    assert_eq!(app.escapement(), SwissLever);
    let lever = app.whole_take().expect("the whole take");
    assert!(lever.m.beat_error_ms.is_some(), "a lever's drop figure");
    app.cal.user.custom[0].escapement =
        timegrapher_core::calibres::Escapement::added_by_you("co-axial");
    assert_eq!(app.escapement(), CoAxial);
    app.keep_escapement();
    let coaxial = app.whole_take().expect("the whole take");
    assert_eq!(coaxial.m.beat_error_ms, None, "read again for the co-axial");
}

/// An escapement changed while the take on show is being read again:
/// the reading under way holds no engine yet, so it is let land, and
/// exactly one reading follows, landing on the escapement on show (Vernon
/// 137 on #2670).
#[test]
fn a_reading_under_way_is_for_the_escapement_on_show() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-coax-under-way-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            bph: 21_600,
            duration_s: 20.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let path = base.join("under_way_DU.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for s in &audio.samples {
        w.write_sample((s * 20_000.0) as i16).unwrap();
    }
    w.finalize().unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.open_recording(&path, false);
    let start = std::time::Instant::now();
    while app.bench.recording.batch.is_some() {
        app.poll();
        assert!(start.elapsed().as_secs() < 300, "never read");
    }
    let cancel = |app: &TimegrapherApp| {
        let b = app
            .bench
            .recording
            .batch
            .as_ref()
            .expect("a reading under way");
        b.cancel.clone()
    };
    // Auto to 21600: the take is read again, for the co-axial on show.
    app.pick_calibre("Omega 3861".into());
    let coaxial = cancel(&app);
    for _ in 0..5 {
        app.keep_escapement();
        assert!(std::sync::Arc::ptr_eq(&coaxial, &cancel(&app)), "let be");
    }
    // A lever at the same rate while it is under way: it lands, then the
    // take is read once more, for the lever.
    app.pick_calibre("Miyota 8215".into());
    assert!(app.bench.recording.live.is_none(), "no engine while read");
    for _ in 0..5 {
        app.keep_escapement();
        assert!(std::sync::Arc::ptr_eq(&coaxial, &cancel(&app)), "let be");
    }
    let land = |app: &mut TimegrapherApp| {
        let start = std::time::Instant::now();
        while app.bench.recording.batch.is_some() {
            app.poll();
            assert!(start.elapsed().as_secs() < 300, "never read");
        }
    };
    land(&mut app);
    app.keep_escapement();
    let lever = cancel(&app);
    for _ in 0..5 {
        app.keep_escapement();
        assert!(std::sync::Arc::ptr_eq(&lever, &cancel(&app)), "let be");
    }
    land(&mut app);
    let engine = app.bench.recording.live.as_ref().expect("the engine");
    assert_eq!(engine.config().analysis.amplitude.escapement, SwissLever);
    app.keep_escapement();
    assert!(app.bench.recording.batch.is_none(), "no third reading");
    let _ = std::fs::remove_dir_all(&base);
}

/// The Positions Test table says a co-axial's amplitudes are estimates,
/// once, in the Amplitude card's words, under This Take too; a lever's
/// says nothing (Walter 303, #4226).
#[test]
fn the_positions_table_says_a_co_axials_amplitude_is_an_estimate() {
    use timegrapher_core::measure::COAXIAL_ESTIMATE_LONG;
    let (mut app, base) =
        super::poise_tests::saved_and_opened("coaxial4226", guided::Kind::Positions.order());
    let mut said = |calibre: &str| {
        app.pick_calibre(calibre.into());
        // The sound's own, whatever the calibre beats at.
        app.pick_bph(None);
        app.set_lift(52.0);
        let start = std::time::Instant::now();
        app.keep_escapement();
        while app.bench.recording.batch.is_some() {
            app.poll();
            app.keep_escapement();
            assert!(start.elapsed().as_secs() < 300, "never read");
        }
        let t = app.free_table(&egui::Context::default()).expect("a table");
        assert!(t.mean[1].is_some(), "{calibre}: an amplitude");
        let drawn = super::poise_tests::draw(&mut app, Pane::PositionsTest);
        let drawn = drawn.split_whitespace().collect::<Vec<_>>().join(" ");
        (
            t.estimate_note,
            drawn.matches(COAXIAL_ESTIMATE_LONG).count(),
        )
    };
    assert_eq!(said("Omega 3861"), (Some(COAXIAL_ESTIMATE_LONG), 1));
    assert_eq!(said("ETA 2824-2"), (None, 0));
    let _ = std::fs::remove_dir_all(base);
}

/// A co-axial calibre deleted, one take of it in a watch and one in
/// Unsorted Takes with files that can't be read: the status bar says it is
/// takes that couldn't be kept, not the watch's calibre (Vernon 412 on
/// #4285), and says both where both failed.
#[test]
fn a_take_that_cant_keep_its_escapement_is_said_as_a_take() {
    use timegrapher_core::library::{Library, Watch};
    let base = std::env::temp_dir().join(format!("tg-not-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Watches");
    let mut w = Watch::new("Speedy");
    w.calibre = Some("Bench CA".into());
    Library::create(&root).unwrap().add(&w).unwrap();
    let files = ["Speedy/takes/old", "Unsorted/takes/old"].map(|at| {
        std::fs::create_dir_all(root.join(at)).unwrap();
        std::fs::write(root.join(at).join("session.json"), "{}").unwrap();
        root.join(at).join("session.toml")
    });
    // Listed, then broken.
    const OLD: &str = "calibre = \"Bench CA\"\n\n[[recording]]\nfile = \".\"\n";
    let write = |text: &str| {
        for f in &files {
            std::fs::write(f, text).unwrap();
        }
    };
    write(OLD);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    write("calibre = ");
    let mut was = crate::calibre_ui::custom("Bench CA", [("balance", 1.0 / 3.0)]);
    was.escapement = timegrapher_core::calibres::Escapement::added_by_you("co-axial");
    let deleted = crate::calibre_ui::Change {
        deleted: true,
        was: Some(was),
        ..Default::default()
    };
    const TAKES: &str = "Couldn't keep every take a co-axial's in Speedy, Unsorted Takes";
    app.calibre_changed("Bench CA", &deleted);
    let (said, _) = app.message.take().expect("said");
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines[0], TAKES);
    assert!(!said.contains("Couldn't update"), "{said}");
    assert!(lines[1].contains("session.toml"), "why: {said}");

    // The watch's own file can't be written either.
    let mut w = Watch::read(&root.join("Speedy")).unwrap();
    assert_eq!(w.calibre, None, "its calibre was updated");
    w.calibre = Some("Bench CA".into());
    write(OLD);
    match &mut app.library {
        Ok(Some(l)) => l.update(&w).unwrap(),
        _ => panic!("no library"),
    }
    let file = root.join("Speedy/watch.toml");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    write("calibre = ");
    app.calibre_changed("Bench CA", &deleted);
    let (said, _) = app.message.take().expect("said");
    assert!(
        said.starts_with("Couldn't update Speedy's calibre\n"),
        "{said}"
    );
    assert!(said.contains(TAKES), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of a co-axial calibre of the user's own keeps its escapement in
/// its session files (#4263): renamed, deleted or gone when it is opened,
/// it is read as a co-axial. Another calibre picked, or the calibre's own
/// escapement changed, the take on show follows that instead.
#[test]
fn a_take_keeps_your_own_calibres_escapement() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut c = crate::calibre_ui::custom("Bench CA", [("balance", 1.0 / 3.0)]);
    c.escapement = timegrapher_core::calibres::Escapement::added_by_you("co-axial");
    app.cal.user.custom.push(c);
    app.set_calibre("Omega 3861".into());
    assert_eq!(app.info("", 0, 0).escapement, None, "the table gives it");
    app.set_calibre("Bench CA".into());
    let saved = app.manifest_header();
    assert_eq!(saved.escapement, Some(CoAxial));
    assert_eq!(app.info("", 0, 0).escapement, Some(CoAxial));
    let kept = app.save_metadata();

    // Opened where the calibre is no more.
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.apply_manifest_placed(&saved, &[], None, None);
    assert_eq!(opened.escapement(), CoAxial);
    assert_eq!(opened.manifest_header().escapement, Some(CoAxial));
    let added = opened.cal.find("Bench CA").expect("added with its wheels");
    assert_eq!(added.escapement().unwrap().kind, "co-axial");
    // Renamed while it is on show.
    let renamed = crate::calibre_ui::Change {
        renamed: Some("Bench CB".into()),
        ..Default::default()
    };
    opened.calibre_changed("Bench CA", &renamed);
    assert_eq!(opened.bench.take.calibre, "Bench CB");
    assert_eq!(opened.escapement(), CoAxial);
    opened.set_calibre("ETA 2824-2".into());
    assert_eq!(opened.escapement(), SwissLever);
    assert_eq!(opened.manifest_header().escapement, None);

    // The calibre set to a Swiss lever with its take on show: to be saved.
    app.apply_manifest_placed(&saved, &[], None, None);
    assert_eq!(app.save_metadata(), kept);
    app.cal.user.custom[0].escapement = None;
    assert_eq!(app.escapement(), CoAxial);
    let changed = crate::calibre_ui::Change {
        escapement: true,
        ..Default::default()
    };
    app.calibre_changed("Bench CA", &changed);
    assert_eq!(app.escapement(), SwissLever);
    assert_ne!(app.save_metadata(), kept);
}
