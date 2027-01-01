//! What the readings rest on, headless: a take's clock log and USB
//! lines reach its figures, and never the take opened before.

use super::tests::{reopened, synthetic};
use super::*;
use timegrapher_core::steadiness::IsoShort;
use timegrapher_core::synth::{generate, SynthConfig};
use timegrapher_core::walk::IsochronismWalk;

/// A take whose session file names a clock log is read on that log,
/// as `timegrapher session` reads it: the Positions table's rates and
/// the Rate card's figure are corrected for the sound card's clock, so
/// the two agree, and the Rate's hover says so. Without the log the
/// rates are as heard.
#[test]
fn a_takes_clock_log_corrects_its_rates() {
    let base = std::env::temp_dir().join(format!("tg-app-clock-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 120.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&base.join("audio-001.wav"), &audio).unwrap();
    // The card's clock 50 ppm off the computer's.
    let mut log = String::from("unix_s,frames\n");
    for k in 0..13 {
        let audio_s = 10.0 * k as f64;
        log += &format!(
            "{:.6},{}\n",
            1_700_000_000.0 + audio_s * (1.0 + 50e-6),
            (audio_s * audio.sample_rate as f64) as u64
        );
    }
    std::fs::write(base.join("clock.csv"), log).unwrap();
    let manifest = |clock: bool| {
        let c = if clock { "clock = 'clock.csv'\n" } else { "" };
        format!(
            "bph = 28800\nlift = 52.0\n\n\
             [[recording]]\nfile = '.'\nposition = 'DU'\n{c}start_s = 0.0\nend_s = 60.0\nsettle_s = 0.0\n\n\
             [[recording]]\nfile = '.'\nposition = 'DD'\n{c}start_s = 60.0\nsettle_s = 0.0\n"
        )
    };
    let rate_of = |clock: bool| {
        std::fs::write(base.join(MANIFEST), manifest(clock)).unwrap();
        let app = reopened(&base);
        let ctx = egui::Context::default();
        let t = app.free_table(&ctx).expect("a table");
        let rate = match t.rows[0].2 {
            guided::FreeCell::Read(Some(r), _, _) => r,
            ref c => panic!("{c:?}"),
        };
        let ppm = app.bench.take.take_clock.as_ref().map(|f| f.ppm);
        let card = app
            .bench
            .recording
            .live
            .as_ref()
            .unwrap()
            .reading_at(110.0, 10.0)
            .rate_s_per_day;
        (
            rate,
            ppm,
            app.true_clock_words(10.0),
            card.expect("a card figure"),
        )
    };
    let (heard, none, words, card_heard) = rate_of(false);
    assert_eq!(none, None);
    assert_eq!(words, None, "no clock kept, no log: no True Clock");
    let (corrected, ppm, words, card) = rate_of(true);
    let ppm = ppm.expect("the log read");
    assert!((ppm.abs() - 50.0).abs() < 0.5, "{ppm}");
    let want = timegrapher_core::clockstore::correct_rate(heard, ppm);
    assert!(
        (corrected - want).abs() < 0.02,
        "{corrected} {want} {heard}"
    );
    assert!((corrected - heard).abs() > 4.0, "{corrected} {heard}");
    assert!(words.is_some_and(|w| w.contains("clock log")));
    // The card's figure is on the same clock as the table.
    let want = timegrapher_core::clockstore::correct_rate(card_heard, ppm);
    assert!((card - want).abs() < 0.02, "{card} {want} {card_heard}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take's clock log of too few entries corrects nothing: the card's
/// rate is the rate heard, and the Rate hover says what the log
/// measured and why it isn't applied.
#[test]
fn a_loose_clock_log_corrects_nothing_and_says_why() {
    let base = std::env::temp_dir().join(format!("tg-app-clock-loose-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 120.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&base.join("audio-001.wav"), &audio).unwrap();
    // Five entries, the card 50 ppm off: three that measure it (#4851),
    // under the ten a correction needs.
    let mut log = String::from("unix_s,frames\n");
    for k in 0..5 {
        let audio_s = 25.0 * k as f64;
        log += &format!(
            "{:.6},{}\n",
            1_700_000_000.0 + audio_s * (1.0 + 50e-6),
            (audio_s * audio.sample_rate as f64) as u64
        );
    }
    std::fs::write(base.join("clock.csv"), log).unwrap();
    let manifest = |clock: bool| {
        let c = if clock { "clock = 'clock.csv'\n" } else { "" };
        format!(
            "bph = 28800\nlift = 52.0\n\n\
             [[recording]]\nfile = '.'\nposition = 'DU'\n{c}settle_s = 0.0\n"
        )
    };
    let card = |clock: bool| {
        std::fs::write(base.join(MANIFEST), manifest(clock)).unwrap();
        let app = reopened(&base);
        let card = app
            .bench
            .recording
            .live
            .as_ref()
            .unwrap()
            .reading_at(110.0, 10.0)
            .rate_s_per_day
            .expect("a card figure");
        (app, card)
    };
    let (_, heard) = card(false);
    let (app, rate) = card(true);
    let fit = app.bench.take.take_clock.as_ref().expect("the log read");
    assert!(!fit.corrects());
    assert_eq!(app.take_rate_ppm(), None);
    assert!((rate - heard).abs() < 1e-9, "{rate} {heard}");
    let words = app.true_clock_words(rate).expect("said");
    assert!(words.starts_with("The clock log's 3 entries"), "{words}");
    assert!(words.contains("not applied"), "{words}");
    let _ = std::fs::remove_dir_all(&base);
}

/// With a correction known for its sound card, such a take reads on that
/// (#3623): the card's rate is the one with no log at all, and the Rate
/// hover names the correction and says why the log isn't used.
#[test]
fn a_loose_clock_log_leaves_the_rate_to_a_known_correction() {
    let base = std::env::temp_dir().join(format!("tg-app-clock-known-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 60.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&base.join("audio-001.wav"), &audio).unwrap();
    let mut log = String::from("audio_s,unix_s\n");
    for k in 0..5 {
        let audio_s = 10.0 * k as f64;
        log += &format!("{audio_s},{}\n", 1_700_000_000.0 + audio_s);
    }
    std::fs::write(base.join("clock.csv"), log).unwrap();
    let card = |lines: &str| {
        let (known, clock) = lines.split_once('|').unwrap();
        let text = format!(
            "bph = 28800\nlift = 52.0\n{known}\n\n\
             [[recording]]\nfile = '.'\nposition = 'DU'\n{clock}\nsettle_s = 0.0\n"
        );
        std::fs::write(base.join(MANIFEST), text).unwrap();
        let app = reopened(&base);
        let rate = app.reading().and_then(|r| r.rate_s_per_day);
        (rate.expect("a card figure"), app)
    };
    let (heard, _) = card("|clock = 'clock.csv'");
    let (no_log, _) = card("card_ppm_fast = -20.0|");
    let (rate, app) = card("card_ppm_fast = -20.0|clock = 'clock.csv'");
    assert!((rate - no_log).abs() < 1e-6, "{rate} {no_log}");
    assert!((heard - rate - 1.728).abs() < 0.01, "{heard} {rate}");
    let words = app.true_clock_words(rate).expect("said");
    for part in [
        "20.0 ppm slow, card_ppm_fast -20 in session.toml; clock log clock.csv for its breaks",
        "The clock log's 3 entries",
        "not applied, as too few entries",
    ] {
        assert!(words.contains(part), "{part}: {words}");
    }
    assert!(!words.contains("stays on the sound card's clock"));
    let _ = std::fs::remove_dir_all(&base);
}

/// A take kept as its analysis alone is read on its own clock log, and
/// never on the clock of the take opened before it.
#[test]
fn an_analysis_only_take_reads_its_own_clock() {
    let base = std::env::temp_dir().join(format!("tg-app-clock-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (a, b) = (base.join("a"), base.join("b"));
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let audio = generate(
        &SynthConfig {
            duration_s: 120.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    let wav = a.join("audio-001.wav");
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    // A log of 13 entries 10 s apart on a card `ppm` fast.
    let log = |ppm: f64| {
        let mut log = String::from("unix_s,frames\n");
        for k in 0..13 {
            let audio_s = 10.0 * k as f64;
            log += &format!(
                "{:.6},{}\n",
                1_700_000_000.0 + audio_s * timegrapher_core::clock::card_scale(ppm),
                (audio_s * audio.sample_rate as f64) as u64
            );
        }
        log
    };
    let manifest = |audio: bool| {
        format!(
            "{}bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n\
             clock = 'clock.csv'\nsettle_s = 0.0\n",
            if audio { "" } else { "audio = false\n" }
        )
    };
    std::fs::write(a.join("clock.csv"), log(-50.0)).unwrap();
    std::fs::write(a.join(MANIFEST), manifest(true)).unwrap();
    // The same sound kept as its analysis, with a log of its own.
    let stored = analysis_take::measure(
        &[wav.as_path()],
        &timegrapher_core::stream::StreamConfig::default(),
        &[],
        serde_json::json!({"name": "timegrapher", "version": "test"}),
        |_| {},
    )
    .unwrap();
    analysis_take::write(&b, &stored).unwrap();
    std::fs::write(b.join("clock.csv"), log(-10.0)).unwrap();
    std::fs::write(b.join(MANIFEST), manifest(false)).unwrap();
    let ppm = |app: &TimegrapherApp| app.bench.take.take_clock.as_ref().map(|f| f.ppm);
    let mut app = reopened(&a);
    assert!((ppm(&app).expect("a's log") + 50.0).abs() < 1.0);
    app.start_batch(&b);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
    assert!(
        (ppm(&app).expect("b's own log") + 10.0).abs() < 1.0,
        "{:?}",
        ppm(&app)
    );
    // Opened fresh, the same.
    let app = reopened(&b);
    assert!((ppm(&app).expect("b's own log") + 10.0).abs() < 1.0);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose recording carries USB lines has its rate set by them,
/// over a clock log loose or not, as `timegrapher series` reads it: the
/// card figure and charts corrected, and the hover saying so with
/// what the log measured.
#[test]
fn a_takes_usb_lines_set_its_rate() {
    let base = std::env::temp_dir().join(format!("tg-app-clock-usb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (plain, lined) = (base.join("plain"), base.join("lined"));
    let audio = generate(
        &SynthConfig {
            duration_s: 120.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    // The same sound with the faint 5, 6 and 7 kHz lines a USB card
    // 19.5 ppm slow hears from its bus.
    let mut with_lines = audio.clone();
    let fs = with_lines.sample_rate as f64;
    for (i, v) in with_lines.samples.iter_mut().enumerate() {
        for (f, a) in [(5000.0, 0.002), (6000.0, 0.003), (7000.0, 0.002)] {
            let f = f * (1.0 + 19.5e-6);
            *v += (a * (2.0 * std::f64::consts::PI * f * i as f64 / fs).sin()) as f32;
        }
    }
    let mut log = String::from("unix_s,frames\n");
    for k in 0..5 {
        let audio_s = 25.0 * k as f64;
        log += &format!(
            "{:.6},{}\n",
            1_700_000_000.0 + audio_s * (1.0 + 50e-6),
            (audio_s * audio.sample_rate as f64) as u64
        );
    }
    for (dir, a) in [(&plain, &audio), (&lined, &with_lines)] {
        std::fs::create_dir_all(dir).unwrap();
        timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), a).unwrap();
        std::fs::write(dir.join("clock.csv"), &log).unwrap();
        std::fs::write(
            dir.join(MANIFEST),
            "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n\
             clock = 'clock.csv'\nsettle_s = 0.0\n",
        )
        .unwrap();
    }
    let card = |app: &TimegrapherApp| {
        app.bench
            .recording
            .live
            .as_ref()
            .unwrap()
            .reading_at(110.0, 10.0)
            .rate_s_per_day
            .expect("a card figure")
    };
    // No lines: the log stands, too loose to correct by.
    let app = reopened(&plain);
    let heard = card(&app);
    assert_eq!(app.take_rate_ppm(), None, "the log alone is too loose");
    let app = reopened(&lined);
    let ppm = app.take_rate_ppm().expect("set by the lines");
    assert!((ppm + 19.5).abs() < 0.2, "{ppm}");
    let rate = card(&app);
    let want = timegrapher_core::clockstore::correct_rate(heard, ppm);
    assert!((rate - want).abs() < 0.05, "{rate} {want}");
    let last = app
        .bench
        .results
        .trend
        .last()
        .and_then(|p| p.rate_s_per_day)
        .expect("charts");
    assert!(
        (last - heard).abs() > 1.0,
        "the charts are on the lines' clock: {last} {heard}"
    );
    let words = app.true_clock_words(rate).expect("said");
    // Where the clock came from in core's words: the lines rate it, the
    // log keeps its breaks.
    let source = app
        .bench
        .take
        .take_clock_source
        .clone()
        .expect("core's words");
    assert!(
        source.contains("USB lines in the recording") && source.ends_with("for its breaks"),
        "{source}"
    );
    // The figure the lines measured, as the hover prints it, and the source.
    let said = format!("clock, {:.1} ppm slow, {source},", ppm.abs());
    assert!(words.contains(&said), "{words} {said}");
    assert!(words.contains("The clock log's 3 entries"), "{words}");
    let _ = std::fs::remove_dir_all(&base);
}
/// The steadiness tests' answer on what the readings rest on now, as
/// JSON, once it comes.
fn steadiness_now(app: &mut TimegrapherApp, ctx: &egui::Context) -> String {
    let start = Instant::now();
    loop {
        // As the window reads the readings again, then a Steadiness pane
        // shown asks for them.
        app.refresh_trend();
        app.bench.results.bg.shown_pass[0] = Some(ctx.cumulative_pass_nr());
        app.update_steady(ctx);
        if let Some((rev, s)) = &app.bench.results.steady {
            if *rev == app.bench.take.rev {
                return serde_json::to_string(&s.report).unwrap();
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(300),
            "the steadiness tests never came"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Only what the panes shown want is read (#1830): an Isochronism pane
/// alone reads the isochronism alone, as the whole check gives it; a
/// Steadiness pane the tests without the time-frequency maps; an STFT or
/// Wavelet pane the maps too.
#[test]
fn the_steadiness_job_reads_only_what_the_panes_shown_want() {
    let ctx = egui::Context::default();
    let mut app = synthetic(320.0, 12.0);
    let wait = |app: &mut TimegrapherApp, done: &dyn Fn(&TimegrapherApp) -> bool| {
        let start = Instant::now();
        while !done(app) {
            assert!(start.elapsed() < Duration::from_secs(60), "never read");
            std::thread::sleep(Duration::from_millis(20));
            app.update_steady(&ctx);
        }
    };
    // No Steadiness pane shown: the isochronism alone.
    wait(&mut app, &|a| a.bench.results.bg.isochronism.is_some());
    assert!(app.bench.results.steady.is_none() && app.bench.results.steady_job.is_none());
    let alone = &app.bench.results.bg.isochronism.as_ref().unwrap().1;
    let read = |r: &timegrapher_core::steadiness::IsoRead| {
        (j(&r.as_ref().ok()), r.as_ref().err().copied())
    };
    let alone = (read(&alone.isochronism), j(&alone.walk));
    // A Steadiness pane: the tests, without the maps; their isochronism
    // is the one read alone.
    steadiness_now(&mut app, &ctx);
    let s = &app.bench.results.steady.as_ref().expect("the tests ran").1;
    assert!(s.maps.is_none());
    assert_eq!(alone, (read(&s.report.isochronism), j(&s.report.walk)));
    // An STFT or Wavelet pane: the maps too.
    app.bench.results.bg.shown_pass[1] = Some(ctx.cumulative_pass_nr());
    wait(&mut app, &|a| {
        a.bench
            .results
            .steady
            .as_ref()
            .is_some_and(|s| s.1.maps.is_some())
    });
}

/// A pane counts as shown on the pass that drew it and the next, so the
/// panes drawn earlier in a pass than it still read what it wants; two
/// passes on it is closed (#1830).
#[test]
fn a_pane_counts_as_shown_for_its_pass_and_the_next() {
    use steady::Need;
    let mut app = synthetic(40.0, 12.0);
    assert_eq!(app.steady_need(10), Need::Isochronism);
    app.bench.results.bg.shown_pass = [Some(10), Some(10)];
    assert_eq!(app.steady_need(10), Need::Maps);
    assert_eq!(app.steady_need(11), Need::Maps);
    assert_eq!(app.steady_need(12), Need::Isochronism);
    app.bench.results.bg.shown_pass = [Some(11), Some(10)];
    assert_eq!(app.steady_need(12), Need::Tests);
    assert_eq!(app.steady_need(13), Need::Isochronism);
}

/// The Isochronism pane shows the newer of the tests' isochronism and the
/// one read alone (#1830): the tests' when theirs covers more of the take,
/// the one read alone when it does.
#[test]
fn the_isochronism_pane_shows_the_newer_answer() {
    let ctx = egui::Context::default();
    let mut app = synthetic(320.0, 12.0);
    steadiness_now(&mut app, &ctx);
    let upto = app
        .bench
        .results
        .steady
        .as_ref()
        .expect("the tests ran")
        .1
        .upto_s;
    let same = |a: Option<&IsochronismWalk>, b: Option<&IsochronismWalk>| match (a, b) {
        (Some(a), Some(b)) => std::ptr::eq(a, b),
        (a, b) => a.is_none() && b.is_none(),
    };
    for (alone_upto, tests_shown) in [(upto - 10.0, true), (upto + 10.0, false)] {
        app.bench.results.bg.isochronism = Some((
            app.bench.take.rev,
            steady::IsochronismAlone {
                isochronism: Err(IsoShort::Short {
                    readings: 0,
                    full_steps: 0,
                }),
                walk: Some(IsochronismWalk::default()),
                upto_s: alone_upto,
                heard_s: alone_upto,
                by_position: None,
            },
        ));
        let (_, walk) = app.isochronism_shown().expect("an answer");
        let tests = app
            .bench
            .results
            .steady
            .as_ref()
            .unwrap()
            .1
            .report
            .walk
            .as_ref();
        let alone = app
            .bench
            .results
            .bg
            .isochronism
            .as_ref()
            .unwrap()
            .1
            .walk
            .as_ref();
        let want = if tests_shown { tests } else { alone };
        assert!(same(walk, want), "tests' shown: {tests_shown}");
    }
}

fn j(v: &impl serde::Serialize) -> String {
    serde_json::to_string(v).unwrap()
}

/// The steadiness job the panes start marks the picked calibre's meshes,
/// core's `Catalog::meshes` (#1472).
#[test]
fn the_steadiness_job_carries_the_calibres_meshes() {
    let ctx = egui::Context::default();
    let mut app = synthetic(320.0, 12.0);
    app.set_calibre("ETA 2824-2".into());
    steadiness_now(&mut app, &ctx);
    let meshes = &app
        .bench
        .results
        .steady
        .as_ref()
        .expect("the tests ran")
        .1
        .meshes;
    let names: Vec<&str> = meshes.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "escape pinion",
            "fourth pinion",
            "third pinion",
            "centre pinion"
        ]
    );
    assert_eq!(*meshes, app.calibre_meshes());
}

/// Every pane's figures: the whole take, the charts' run of readings, the
/// Positions table and the steadiness tests.
fn panes(app: &mut TimegrapherApp, ctx: &egui::Context) -> [String; 4] {
    app.refresh_trend();
    let w = app.whole_take().expect("the whole take");
    [
        format!(
            "{:?} {:?} {}",
            w.m.rate_s_per_day, w.m.amplitude_deg, w.span
        ),
        format!("{:?}", app.bench.results.trend),
        format!("{:?}", app.free_table(ctx).expect("a table")),
        steadiness_now(app, ctx),
    ]
}

/// A change to what the readings rest on, by name.
type Change = (&'static str, Box<dyn Fn(&mut TimegrapherApp)>);

/// Every figure kept for later follows what its readings rest on: a new
/// lift angle, a clock for the take and a mask each move the whole take,
/// the charts, the Positions table and the steadiness tests, with
/// nothing cleared by hand.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn every_pane_follows_the_lift_the_clock_and_the_masks() {
    let ctx = egui::Context::default();
    // Long enough that 5 minutes of beats are still heard once the mask
    // takes its minute out: the steadiness tests wait for that (#2451).
    let mut app = synthetic(380.0, 12.0);
    // Read as a take opened, on its own clock.
    app.put_take_breaks(Some(Vec::new()), None);
    let names = ["whole take", "charts", "Positions table", "steadiness"];
    let mut before = panes(&mut app, &ctx);
    let lift = app.bench.take.lift_deg + 10.0;
    let duration = app.bench.recording.live.as_ref().unwrap().duration_s();
    let changes: [Change; 3] = [
        ("lift", Box::new(move |app| app.set_lift(lift))),
        (
            "clock",
            Box::new(move |app| {
                app.put_take_clock(
                    Some(timegrapher_core::clock::ClockFit::fixed(50.0, duration)),
                    None,
                )
            }),
        ),
        ("mask", Box::new(|app| app.set_masked(vec![(100.0, 160.0)]))),
    ];
    for (change, apply) in &changes {
        apply(&mut app);
        let after = panes(&mut app, &ctx);
        for (i, name) in names.iter().enumerate() {
            assert_ne!(before[i], after[i], "{name} after the {change}");
        }
        before = after;
    }
}

/// The Scope's sound for `lo` to `hi` s as it is drawn: read from the
/// recording when it isn't already, as the frames read it.
fn scope_drawn(app: &mut TimegrapherApp, lo: f64, hi: f64) -> (Vec<f32>, f64, f64) {
    for _ in 0..3 {
        match app.scope_cut(lo, hi) {
            Some((Some(cut), _)) => return cut,
            Some((None, Some(why))) if !why.starts_with("Reading") => panic!("{why}"),
            _ => {}
        }
        if let Some(rx) = app.bench.results.scope_job.take() {
            let read = rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
            app.bench.results.scope_audio = Some(read);
        }
    }
    panic!("the Scope read nothing for {lo} to {hi} s");
}

/// Sound the Scope read from one take is never drawn for the next take
/// opened, over the same seconds: the Scope reads it again from that
/// take's own recording (#1988 N1).
#[test]
fn the_scope_never_draws_sound_read_from_the_take_before() {
    let base = std::env::temp_dir().join(format!("tg-app-scope-take-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let take = |name: &str, amp: f64| {
        let audio = generate(
            &SynthConfig {
                duration_s: 30.0,
                ..Default::default()
            },
            |_| amp,
            |_| 0.0,
        );
        let path = base.join(name);
        timegrapher_core::audio::write_wav(&path, &audio).unwrap();
        path
    };
    let (first, second) = (take("first.wav", 280.0), take("second.wav", 200.0));
    let mut app = reopened(&first);
    app.bench.recording.input = Input::File;
    let (lo, hi) = (10.0, 12.0);
    let was = scope_drawn(&mut app, lo, hi);
    app.start_batch(&second);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
    app.bench.recording.input = Input::File;
    let now = scope_drawn(&mut app, lo, hi);
    let own = crate::span::read(&[second], now.1, now.0.len() as f64 / now.2).unwrap();
    assert_ne!(now.0, was.0, "the first take's sound drawn for the second");
    assert_eq!(
        now.0,
        own.mono[..now.0.len()],
        "not the second take's own sound"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A beat's trace kept on the Scope is drawn again only for the take it
/// was drawn from: once another take is on show, a beat with the same
/// index and time is traced afresh, as the Scope pane reads it (#1988 N1).
#[test]
fn the_scope_never_draws_a_trace_kept_from_the_take_before() {
    let mut app = synthetic(30.0, 0.0);
    let beats = app.bench.recording.live.as_ref().unwrap().beats();
    let picks = vec![beats[beats.len() - 4..beats.len() - 1].to_vec()];
    let (zoom, beat_s) = (scope::Zoom::Ms20, 3600.0 / 28_800.0);
    let fresh = app.scope_traces_known(&picks, zoom, beat_s);
    assert!(
        fresh[0].iter().all(Option::is_some),
        "traced from the engine's sound"
    );
    // What this take kept, marked so it shows if drawn again.
    for (_, t) in app.bench.results.scope_traces.iter_mut() {
        t.fill(9.0);
    }
    let marked = |known: &[Vec<Option<Vec<f32>>>]| {
        known[0]
            .iter()
            .all(|t| t.as_ref().unwrap().iter().all(|&v| v == 9.0))
    };
    assert!(
        marked(&app.scope_traces_known(&picks, zoom, beat_s)),
        "kept, same take"
    );
    // The same engine on show as another take.
    app.bench.take.rev.new_take();
    let next = app.scope_traces_known(&picks, zoom, beat_s);
    assert!(!marked(&next), "the first take's trace drawn for the next");
    assert_eq!(next, fresh);
}

/// A take of a minute in its own folder under `base`, no clock log, its
/// sound carrying the bus's 3 to 10 kHz lines from a card `ppm` fast, as
/// core's `usb_lines_not_used` tests make it.
fn take_with_lines(base: &Path, name: &str, ppm: f64) -> PathBuf {
    let mut audio = generate(
        &SynthConfig {
            duration_s: 60.0,
            ..Default::default()
        },
        |_| 270.0,
        |_| 0.0,
    );
    let fs = f64::from(audio.sample_rate);
    for k in 3..=10 {
        let f = 1000.0 * f64::from(k) * (1.0 - ppm * 1e-6);
        for (i, v) in audio.samples.iter_mut().enumerate() {
            *v += (0.001 * (std::f64::consts::TAU * f * i as f64 / fs).sin()) as f32;
        }
    }
    let dir = base.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &audio).unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "bph = 28800\nlift = 52.0\n\n[[recording]]\nfile = '.'\nposition = 'DU'\n",
    )
    .unwrap();
    dir
}

/// A reopened take whose USB lines read the card past a card's error
/// (#2291's hub, 151 ppm fast) leaves its Rate on the card's clock, and
/// the Rate's hover says why in the words the live Rate says it with
/// (core's `UsbClock::not_used_text`, #2298). The next take opened, its
/// lines within a card's error, says nothing of the lines before.
#[test]
fn a_reopened_takes_rate_says_why_its_usb_lines_are_not_used() {
    let base = std::env::temp_dir().join(format!("tg-app-usb-not-used-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let hub = take_with_lines(&base, "hub", 151.0);
    let direct = take_with_lines(&base, "direct", 9.3);
    let mut app = reopened(&hub);
    assert_eq!(app.take_rate_ppm(), None, "the lines correct nothing");
    let lines = app
        .bench
        .take
        .take_usb_not_used
        .expect("core's reading kept");
    assert!((lines.ppm - 151.0).abs() < 0.1, "{lines:?}");
    let note = app.clock_read_note(Some(4.3)).expect("said with a rate");
    assert_eq!(Some(note.clone()), lines.not_used_text(None));
    assert!(
        note.starts_with("The USB lines read the card 151 ppm off"),
        "{note}"
    );
    assert_eq!(app.clock_read_note(None), None, "only with a figure");
    // A new clock (listening, or a take that fails to open) takes the
    // lines said with the one before.
    let mut cleared = reopened(&hub);
    cleared.put_take_clock(None, None);
    assert_eq!(cleared.clock_read_note(Some(4.3)), None);
    // Opened next in the same window: its lines correct the rate, and
    // the hub's are not said of it.
    app.start_batch(&direct);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let ppm = app.take_rate_ppm().expect("set by its lines");
    assert!((ppm - 9.3).abs() < 0.1, "{ppm}");
    assert_eq!(app.bench.take.take_usb_not_used, None);
    assert_eq!(app.clock_read_note(Some(4.3)), None);
    let _ = std::fs::remove_dir_all(&base);
}
