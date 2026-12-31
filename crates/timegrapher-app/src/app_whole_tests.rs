//! The whole take's reading, headless: it is session's reading of the
//! same stretch, at any length session reads.

use super::readouts_tests::{cards_text, painted};
use super::tests::{hear_all, painted_text, synthetic, themed};
use super::*;

/// The whole take's beat error, where its sign turns over at a jump
/// in the beats, combines the sizes either side and says so, as
/// `session` does, not a figure that cancels to nothing; where the
/// beats agree in sign either side it stays signed.
#[test]
fn whole_take_beat_error_keeps_its_size_across_a_turn() {
    // 120 s at 28,800 bph with a jump at 80 s: the tock 0.6 ms late
    // for the 640 beats before it and `after` ms for the 320 after.
    let app_with = |after: f64| {
        let beats = (0..960)
            .map(|index| {
                let be = if index < 640 { 0.6 } else { after };
                let half = be / 2000.0 * if index % 2 == 1 { 1.0 } else { -1.0 };
                timegrapher_core::beats::Beat {
                    time: index as f64 * 0.125 + half,
                    index,
                    quality: 1.0,
                }
            })
            .collect();
        let log = BeatLog {
            lock_template_kept: false,
            rate_guessed: false,
            other_rates: Vec::new(),
            sample_rate: 48_000,
            duration_s: 120.0,
            bph: 28_800,
            lift_deg: 52.0,
            escapement: Default::default(),
            beats,
            amplitude_windows: Vec::new(),
            clipped_beats: Vec::new(),
            clipped_samples: 0,
            jumps: vec![80.0],
            sided: Vec::new(),
            by_count: Vec::new(),
            snippets: Vec::new(),
            sound_answers: Vec::new(),
        };
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.live = Some(LiveAnalyzer::from_log(log, LiveConfig::default()));
        app
    };
    let sizes = |w: &WholeTake| w.m.caveats.contains(&Caveat::BeatErrorAsSize);
    // Sizes across the turn, beat-weighted: (0.6 × 640 + 0.4 × 320) / 960.
    let size = (0.6 * 640.0 + 0.4 * 320.0) / 960.0;
    // What a signed combination would cancel to: (0.6 × 640 − 0.4 × 320) / 960.
    let cancelled = (0.6 * 640.0 - 0.4 * 320.0) / 960.0;
    let w = app_with(-0.4).whole_take().expect("whole take");
    let be = w.m.beat_error_ms.unwrap();
    assert!(sizes(&w));
    // The jump is a break the whole take's hover names, as a card's
    // own reading never reaches across it.
    assert!(w.m.caveats.contains(&Caveat::Breaks { count: 1 }));
    assert!(
        whole_breaks_text(&w).starts_with(" 1 break in this stretch: a hole in the sound"),
        "{}",
        whole_breaks_text(&w)
    );
    assert!((be - size).abs() < 1e-3, "{be} vs {size}");
    assert_eq!(w.m.beat_error(), Some(be));
    assert!((be - cancelled).abs() > 0.2, "{be} all but cancelled");
    // Where the beats keep one sign either side, the figure keeps it:
    // the same size, signed.
    let w = app_with(0.4).whole_take().expect("whole take");
    let be = w.m.beat_error_ms.unwrap();
    assert!(!sizes(&w));
    assert!((be.abs() - size).abs() < 1e-3, "{be} vs {size}");
    assert!(be < 0.0, "signed: {be}");
}

/// A stopped take has its whole-take reading at any length session
/// reads it, and Average Over, which session has none of, changes
/// nothing in it: the app adds no shortest take of its own.
#[test]
fn the_whole_take_is_read_at_any_length_and_any_average() {
    let mut app = synthetic(60.0, 12.0);
    app.bench.take.average_s = 60.0;
    let long = app.whole_take().expect("60 s at an Average Over of 60 s");
    app.bench.take.average_s = 10.0;
    let short = app.whole_take().expect("60 s at an Average Over of 10 s");
    assert_eq!(long.m.rate_s_per_day, short.m.rate_s_per_day);
    assert_eq!(long.span, short.span);
    let app = synthetic(8.0, 12.0);
    let w = app.whole_take().expect("an 8 s take, as session reads one");
    assert!(w.span > 0.0 && w.span <= 8.0, "{}", w.span);
}

/// The whole take line is `session`'s reading of the same stretch:
/// the rate fitted over every beat, not a mean of the readings shown.
#[test]
fn whole_take_is_the_session_reading() {
    let app = synthetic(60.0, 12.0);
    let w = app.whole_take().expect("whole take");
    let log = steady::log_of(app.bench.recording.live.as_ref().unwrap()).unwrap();
    let spans = app.current_spans();
    // Just listened to, the take reads to its last reading with a
    // watch heard, never past its end.
    let to = app
        .last_heard_s()
        .min(app.bench.recording.live.as_ref().unwrap().duration_s());
    let from = spans[0].0.max(0.0);
    let m = timegrapher_core::session::measure(&log, None, from, to);
    assert_eq!(w.m.rate_s_per_day, m.rate_s_per_day);
    assert_eq!(w.m.amplitude_deg, m.amplitude_deg);
    assert!((w.span - (to - from)).abs() < 1e-9, "{}", w.span);
}

/// A take whose breaks are not all its own list's says so, in core's
/// words, on the cards and beside the whole take's breaks, as session
/// says it.
#[test]
fn a_take_whose_breaks_are_not_its_own_lists_says_so() {
    use timegrapher_core::breaks::Unlisted;
    let mut app = synthetic(60.0, 12.0);
    // Opened as a take is, its beats read to its end: an opened take's
    // cards read to its end (#2073), and the engine listened to here had
    // not yet read the last of its sound.
    let mut log = steady::log_of(app.bench.recording.live.as_ref().unwrap()).unwrap();
    log.duration_s = log.beats.last().unwrap().time;
    app.bench.recording.live = Some(LiveAnalyzer::from_log(log, LiveConfig::default()));
    app.put_take_breaks(Some(Vec::new()), Some(Unlisted::Unreadable));
    let w = app.whole_take().expect("whole take");
    assert!(
        w.m.caveats
            .iter()
            .any(|c| matches!(c, Caveat::BreaksUnlisted { .. })),
        "{:?}",
        w.m.caveats
    );
    assert!(
        whole_breaks_text(&w).contains("session.json could not be read"),
        "{}",
        whole_breaks_text(&w)
    );
    let ctx = themed();
    let text = painted_text(&ctx.run(Default::default(), |ctx| app.panels(ctx)));
    assert!(
        text.to_lowercase().contains("breaks from the clock log"),
        "{text}"
    );
    // A take with its own list says nothing of it.
    app.put_take_breaks(Some(Vec::new()), None);
    let w = app.whole_take().expect("whole take");
    assert!(!whole_breaks_text(&w).contains("session.json"));
}

/// A hand mask across the end of the settle, core's edge take
/// `edge_mask_across_settle`, reads as session reads it: masked, and no
/// break where the mask's ends cut the beats (#682).
#[test]
fn a_mask_across_the_settle_is_no_break() {
    let root = std::env::temp_dir().join(format!("tg-app-mask-settle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let takes = timegrapher_core::edge_takes::write_all(&root).unwrap();
    let take = takes
        .iter()
        .find(|t| t.id == "edge_mask_across_settle")
        .expect("the edge take");
    let app = super::tests::reopened(&root.join("takes").join(take.id));
    let w = app.whole_take().expect("whole take");
    let codes = timegrapher_core::edge_takes::caveat_codes(&w.m);
    let table = app.free_table(&egui::Context::default()).expect("a table");
    let row = timegrapher_core::edge_takes::caveat_codes(&table.six.0[0].measurement);
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(codes, ["masked"], "{codes:?}");
    assert_eq!(row, ["masked"], "its row in the table");
}

/// The whole take is its position's row in the take's table to the bit,
/// just stopped and opened: its windows never run on into the settling
/// before it, and its ± is borrowed from every position's stretches
/// (Norm 263 and Vernon 416 on #3832).
#[test]
fn the_whole_take_is_its_positions_row_just_stopped_and_opened() {
    use timegrapher_core::synth::{generate, SynthConfig};
    // One position, after 3 s of the watch being put there.
    let one = [(3.0, Position::DialDown)];
    let three = [(40.0, Position::DialDown), (80.0, Position::CrownDown)];
    for (moves, to) in [(&one[..], 95.0), (&three[..], 135.0)] {
        let n = moves.len();
        let base = std::env::temp_dir().join(format!("tg-row-{to}-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let cfg = SynthConfig {
            duration_s: to,
            snr_db: 20.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        let (mut app, _) = stopped_listened_moved(&base, &audio, |_| {}, moves);
        let stopped = app.whole_take().expect("just stopped").m;
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        let saved = app.bench.session.saved_to().expect("saved");
        let app = super::tests::reopened(saved);
        let opened = app.whole_take().expect("opened").m;
        let table = app.free_table(&egui::Context::default()).expect("a table");
        let last = moves[n - 1].1.core();
        let row = table.six.0.iter().find(|r| r.position == last);
        let row = &row.expect("its row").measurement;
        let _ = std::fs::remove_dir_all(&base);
        for (what, m) in [("just stopped", &stopped), ("opened", &opened)] {
            assert_eq!(m.amplitude_deg, row.amplitude_deg, "{what}, {n}");
            assert_eq!(m.confidence, row.confidence, "{what}, {n}");
        }
        let pm = row.confidence.and_then(|c| c.amplitude.se);
        assert!(pm.is_some(), "{n}: {:?}", row.confidence);
    }
}

/// A take whose session file gives the default lift with no `lift_known`,
/// as older files do, reads it as assumed, and the whole take says so as
/// session's reading does; with the marker it says nothing of it (#685).
#[test]
fn an_older_takes_default_lift_is_named_assumed_on_the_whole_take() {
    let root = std::env::temp_dir().join(format!("tg-app-bare-lift-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let takes = timegrapher_core::edge_takes::write_all(&root).unwrap();
    let take = takes
        .iter()
        .find(|t| t.id == "edge_mask_across_settle")
        .expect("the edge take");
    let dir = root.join("takes").join(take.id);
    let codes = || {
        let app = super::tests::reopened(&dir);
        timegrapher_core::edge_takes::caveat_codes(&app.whole_take().expect("whole take").m)
    };
    let marked = codes();
    let file = dir.join("session.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("lift = 52\nlift_known = true\n"), "{text}");
    std::fs::write(&file, text.replace("lift_known = true\n", "")).unwrap();
    let bare = codes();
    let _ = std::fs::remove_dir_all(&root);
    assert!(!marked.iter().any(|c| c == "lift_unknown"), "{marked:?}");
    assert!(bare.iter().any(|c| c == "lift_unknown"), "{bare:?}");
}

/// The whole take's hover says the breaks it is read across and, where
/// Tick and Tock were named by the count across them, that too.
#[test]
fn the_whole_takes_hover_says_its_sides_were_named_by_count() {
    let text = cut_caveats_text(&[
        Caveat::Breaks { count: 1 },
        Caveat::SidesByCount { count: 1 },
        Caveat::ClockUnknown,
    ]);
    assert!(text.starts_with(" 1 break in this stretch: "), "{text}");
    assert!(
        text.ends_with(
            " Tick and Tock are named by the beat count across 1 break in this \
             stretch, not told apart by their sound."
        ),
        "{text}"
    );
    assert_eq!(cut_caveats_text(&[Caveat::ClockUnknown]), "");
}

/// The whole take reads the settled stretches of the position it is in
/// together, as a Positions Test table reads a position's (core's
/// `session::measure_together`): a mask over the time between two of them
/// is masked time once, not again as the time between them.
#[test]
fn a_mask_between_two_stretches_counts_once_on_the_whole_take() {
    let base = std::env::temp_dir().join(format!("tg-app-whole-mask-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(
        base.join(timegrapher_core::take::MANIFEST),
        "lift = 52.0\nsettle_s = 5.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"CU\"\nend_s = 20.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"CD\"\nstart_s = 20.0\nend_s = 30.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"CU\"\nstart_s = 30.0\n\
         masked = [[15.0, 40.0]]\n",
    )
    .unwrap();
    let app = super::tests::opened_recording(&base, "take.wav", 60.0);
    let _ = std::fs::remove_dir_all(&base);
    let spans: Vec<(f64, f64)> = app
        .current_spans()
        .into_iter()
        .map(|(a, b)| (a, b.min(60.0)))
        .collect();
    assert_eq!(spans, [(5.0, 20.0), (35.0, 60.0)]);
    let w = app.whole_take().expect("whole take");
    // 15 s to 40 s: the 15 s between the stretches is in it.
    assert!((w.m.masked_s - 25.0).abs() < 1e-9, "{}", w.m.masked_s);
    // Its caveat says only what was masked by hand in CU: 15 s to 20 s
    // and 35 s to 40 s (#1228).
    assert!(
        w.m.caveats.contains(&Caveat::Masked { seconds: 10.0 }),
        "{:?}",
        w.m.caveats
    );
    // Its hover's "over" is the stretch read less what that left out
    // (core's `Measurement::measured_s`): 5 s to 60 s less the 25 s
    // masked, not the stretches' 40 s with the hand's 10 s in them (#2177).
    assert!((w.span - 30.0).abs() < 1e-9, "{}", w.span);
    assert_eq!(w.span, w.m.measured_s());
}

/// A take kept as several files, its last position listed as more than
/// one of them: its Watches row (core `library::reading`) and the Bench's
/// whole take once it is opened give one rate, amplitude and beat error,
/// with the same caveats, to the last bit (#2121, Trevor): the row reads
/// the whole position as the Bench does. Two files in Dial Up, and Dial
/// Up, Dial Down, Dial Up, where the position's stretches are apart; and
/// the same with the last visit under 10 s once settled, which both read
/// with the first (Norm 263 on #3606).
#[test]
fn a_takes_row_reads_its_last_position_as_the_bench_does() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let part_s = 60.0;
    // The last file's length; 12 s settles for 6 s, so holds 6 s.
    let cases: [(&[(&str, f64)], f64); 3] = [
        (&[("DU", 40.0), ("DU", 0.0)], part_s),
        (&[("DU", 0.0), ("DD", 200.0), ("DU", 6.0)], part_s),
        (&[("DU", 0.0), ("DD", 200.0), ("DU", 6.0)], 12.0),
    ];
    let mut wrong = Vec::new();
    for (k, &(parts, last_s)) in cases.iter().enumerate() {
        let dir = std::env::temp_dir().join(format!("tg-row-bench-{k}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rates: Vec<f64> = parts.iter().map(|p| p.1).collect();
        let n = rates.len();
        let audio = generate(
            &SynthConfig {
                duration_s: part_s * (n - 1) as f64 + last_s,
                rate_s_per_day: 0.0,
                ..Default::default()
            },
            |_| 270.0,
            |t| rates[((t / part_s) as usize).min(n - 1)],
        );
        let per = (part_s * f64::from(audio.sample_rate)) as usize;
        let mut session = "bph = 28800\nlift = 52\nlift_known = true\n".to_string();
        for (i, (position, _)) in parts.iter().enumerate() {
            let name = format!("audio-{:03}.wav", i + 1);
            let end = ((i + 1) * per).min(audio.samples.len());
            let part = timegrapher_core::audio::Audio {
                samples: audio.samples[i * per..end].to_vec(),
                sample_rate: audio.sample_rate,
            };
            timegrapher_core::audio::write_wav(&dir.join(&name), &part).unwrap();
            session.push_str(&format!(
                "\n[[recording]]\nfile = '{name}'\nposition = '{position}'\n"
            ));
        }
        std::fs::write(dir.join("session.toml"), session).unwrap();
        let row = timegrapher_core::library::reading(&dir).unwrap();
        let app = super::tests::reopened(&dir);
        let w = app
            .whole_take()
            .expect("the whole take in the last position");
        let _ = std::fs::remove_dir_all(&dir);
        let bench = (
            w.m.rate_s_per_day,
            w.m.amplitude_deg,
            w.m.beat_error_signed(),
            &w.m.caveats,
        );
        let kept = (
            row.rate_s_per_day,
            row.amplitude_deg,
            row.beat_error_ms,
            &row.caveats,
        );
        if bench != kept {
            wrong.push(format!("{parts:?}: row {kept:?}, Bench {bench:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A watch beating 17,570 bph on Auto, opened as File > Open opens it
/// (#2327): Auto's lock is off every standard rate, so the whole take,
/// the cards at its end, the charts' points and its Positions Test table
/// give no rate in s/d and name the caveat `off_standard_rate`, as
/// `analyze` and a saved take's reading do (#2253).
#[test]
fn an_off_standard_watch_opened_on_auto_has_no_rate_in_s_per_day() {
    use timegrapher_core::measure::off_standard;
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-off-standard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let wav = base.join("off.wav");
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 60.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&wav, &audio).unwrap();
    // At a set rate: the take with its session file naming 18,000.
    let take = base.join("set");
    std::fs::create_dir_all(&take).unwrap();
    timegrapher_core::audio::write_wav(&take.join("off.wav"), &audio).unwrap();
    std::fs::write(
        take.join("session.toml"),
        "bph = 18000\n\n[[recording]]\nfile = 'off.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    let opened = |bph: Option<u32>| {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_recording(if bph.is_some() { &take } else { &wav }, false);
        let t = std::time::Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
        }
        assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
        app
    };
    // Set to 18,000, the whole take, the cards and the table read the
    // rate against it, with no caveat.
    let mut set = opened(Some(18_000));
    let w = set.whole_take().expect("the whole take at 18,000");
    let rate =
        w.m.rate_s_per_day
            .unwrap_or_else(|| panic!("{:?}", w.m.caveats));
    assert!((rate + 2059.1).abs() < 1.0, "{rate}");
    assert!(off_standard(&w.m.caveats).is_none(), "{:?}", w.m.caveats);
    set.bench.take.average_s = 10.0;
    assert!(set.reading().and_then(|r| r.rate_s_per_day).is_some());
    let t = set.free_table(&egui::Context::default()).expect("a table");
    assert!(t.mean[0].is_some(), "{t:?}");
    assert_eq!(set.take_manifest().bph, Some(18_000));
    let mut app = opened(None);
    let _ = std::fs::remove_dir_all(&base);
    let w = app.whole_take().expect("the whole take");
    assert_eq!(w.m.rate_s_per_day, None, "{:?}", w.m.caveats);
    let o = off_standard(&w.m.caveats).unwrap_or_else(|| panic!("{:?}", w.m.caveats));
    assert!((o.bph_measured - 17_570.0).abs() < 2.0, "{o:?}");
    for average in [10.0, 60.0] {
        app.bench.take.average_s = average;
        let r = app.reading().expect("a reading at the end");
        assert_eq!(r.rate_s_per_day, None, "over {average} s: {r:?}");
        assert!(
            off_standard(&r.caveats).is_some(),
            "over {average} s: {:?}",
            r.caveats
        );
    }
    let rates: Vec<f64> = (app.bench.results.trend.iter())
        .filter_map(|p| p.rate_s_per_day)
        .collect();
    assert!(rates.is_empty(), "the charts' rates: {rates:?}");
    let t = app.free_table(&egui::Context::default()).expect("a table");
    assert!(t.read > 0, "{t:?}");
    assert_eq!((t.mean[0], t.largest[0]), (None, None), "{t:?}");
    assert!(t.mean[1].is_some(), "amplitude stays: {t:?}");
    // Over 2 s and 4 s the Rate card waits for no more beats: no number
    // of them brings a rate in s/d here, and the chip says why (#2357).
    let ctx = themed();
    for average in [2.0, 4.0] {
        app.bench.take.average_s = average;
        let mut out = ctx.run(super::tests::screen(), |ctx| app.panels(ctx));
        for _ in 0..2 {
            out = ctx.run(super::tests::screen(), |ctx| app.panels(ctx));
        }
        let shown = painted_text(&out);
        let wait = timegrapher_core::measure::WAITING_FOR_MORE_BEATS;
        assert!(!shown.contains(wait), "over {average} s:\n{shown}");
        assert!(!shown.contains("More Beats"), "over {average} s:\n{shown}");
    }
}

/// A take recorded on Auto, opened (Peter on #2357): its `session.json`
/// says `bph: null`, so the 17,280 its `session.toml` keeps is Auto's
/// guess. It opens on Auto, as `timegrapher session` reads it, whether
/// its session file names its one sound file or the folder holds two,
/// and its lock off every standard rate gives no rate in s/d. Recorded at
/// 17,280, it reads at 17,280.
#[test]
fn a_take_recorded_on_auto_opens_on_auto() {
    use timegrapher_core::measure::off_standard;
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-as-recorded-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    // One sound file named in the session file, or the folder's two.
    let opened = |info: &str, parts: bool| {
        let take = base.join(format!("{info}-{parts}"));
        std::fs::create_dir_all(&take).unwrap();
        let file = if parts {
            let half = audio.samples.len() / 2;
            for (i, s) in [&audio.samples[..half], &audio.samples[half..]]
                .iter()
                .enumerate()
            {
                let part = timegrapher_core::audio::Audio {
                    samples: s.to_vec(),
                    sample_rate: audio.sample_rate,
                };
                let name = format!("off-{:03}.wav", i + 1);
                timegrapher_core::audio::write_wav(&take.join(name), &part).unwrap();
            }
            "."
        } else {
            timegrapher_core::audio::write_wav(&take.join("off.wav"), &audio).unwrap();
            "off.wav"
        };
        std::fs::write(
            take.join("session.toml"),
            format!("bph = 17280\n\n[[recording]]\nfile = '{file}'\nposition = 'DU'\n"),
        )
        .unwrap();
        let json = format!(r#"{{"watch": "", "position": "DU", "lift_deg": 52.0, "bph": {info}}}"#);
        std::fs::write(take.join(timegrapher_core::take::RECORD), json).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.open_recording(&take, false);
        let t = std::time::Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
            app.poll();
        }
        assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
        app
    };
    let (auto, parts) = (opened("null", false), opened("null", true));
    let set = opened("17280", false);
    let _ = std::fs::remove_dir_all(&base);
    for (auto, how) in [(auto, "one file"), (parts, "a folder of two")] {
        assert_eq!(auto.bench.take.bph, None, "{how}");
        let w = auto.whole_take().expect("the whole take on Auto");
        assert_eq!(w.m.rate_s_per_day, None, "{how}: {:?}", w.m.caveats);
        assert!(
            off_standard(&w.m.caveats).is_some(),
            "{how}: {:?}",
            w.m.caveats
        );
    }
    assert_eq!(set.bench.take.bph, Some(17_280));
    let w = set.whole_take().expect("the whole take at 17,280");
    assert!(w.m.rate_s_per_day.is_some_and(|r| r > 1_000.0), "{:?}", w.m);
}

/// A take recorded on Auto whose session file names a calibre with a
/// beat rate, the Audemars Piguet 2121 at 19,800, and no `bph` line, is
/// read on Auto (#2357), and its Calibre card says so (Hugh 65 on #2432):
/// the Beat Rate pop-up, not the calibre's rate, with the rate heard off
/// every standard rate, and the chip's hover names it. Picking the
/// calibre again reads the take at its rate.
#[test]
fn a_take_on_auto_over_its_calibre_says_auto_on_the_calibre_card() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let take = std::env::temp_dir().join(format!("tg-auto-calibre-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&take);
    std::fs::create_dir_all(&take).unwrap();
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&take.join("off.wav"), &audio).unwrap();
    std::fs::write(
        take.join("session.toml"),
        "calibre = 'Audemars Piguet 2121'\n\n[[recording]]\nfile = 'off.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    let json = r#"{"watch": "", "position": "DU", "lift_deg": 52.0, "bph": null}"#;
    std::fs::write(take.join(timegrapher_core::take::RECORD), json).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.open_recording(&take, false);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
    assert_eq!(app.bench.take.calibre, "Audemars Piguet 2121");
    assert_eq!(app.bench.take.bph, None);
    assert!(!app.bph_set_by_calibre());
    let auto = app.auto_rate();
    assert_eq!(app.bph_shown(auto), "Auto 17571 heard");
    assert_eq!(app.watch_facts().2, "17571 heard", "the strip's bare rate");
    assert_eq!(
        app.calibre_chips(),
        vec![(
            "Audemars Piguet 2121 is 19800 bph".to_string(),
            "The Audemars Piguet 2121 beats at 19800 bph. This take is read on Auto: 17571 bph \
             heard. Pick the calibre again to read the take at 19800 bph."
                .to_string()
        )]
    );
    // Picked again, the calibre sets the rate.
    app.pick_calibre("Audemars Piguet 2121".into());
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
    assert_eq!(app.bench.take.bph, Some(19800));
    let r = app.card_reading().expect("the take read again");
    assert_eq!(r.bph_set, Some(19800), "the reading shown is read at 19800");
    assert!(!r.watch_heard, "a 17,570 watch read at 19,800");
    assert!(app.bph_set_by_calibre());
    assert!(app.calibre_chips().is_empty());
    let _ = std::fs::remove_dir_all(&take);
}

/// A take's Positions Test table, its six and its upright stops, read by
/// `take_reads::read_table` (#2253): on Auto, in a lock off every
/// standard rate, no row of either and no value over them is in s/d, and
/// each row names the caveat; at the rate set, every row reads its rate.
#[test]
fn an_off_standard_takes_table_and_upright_stops_have_no_rate_on_auto() {
    use timegrapher_core::measure::off_standard;
    use timegrapher_core::session::Position;
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 90.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let stream = timegrapher_core::stream::StreamConfig::default();
    let log = timegrapher_core::stream::analyze_samples(&audio.samples, 48_000, &stream);
    let stretches = [
        (Position::CH, 0.0, 30.0),
        (Position::H9, 30.0, 60.0),
        (Position::H7h30, 60.0, 90.0),
    ];
    for bph_set in [None, Some(log.bph)] {
        let t = super::take_reads::read_table((&log, None, &[], &[]), &[], &stretches, bph_set);
        let rows: Vec<_> = (t.six.0.iter()).chain(t.upright.0.iter()).collect();
        assert!(t.upright.0.len() >= 2 && t.six.0.len() >= 2, "{t:?}");
        for r in rows {
            let m = &r.measurement;
            let at = format!("{bph_set:?} {:?}", r.position);
            assert_eq!(m.rate_s_per_day.is_none(), bph_set.is_none(), "{at}: {m:?}");
            assert_eq!(
                off_standard(&m.caveats).is_some(),
                bph_set.is_none(),
                "{at}"
            );
            assert!(m.amplitude_deg.is_some(), "{at}");
        }
        assert_eq!(t.mean[0].is_none(), bph_set.is_none(), "{bph_set:?}: {t:?}");
    }
}

/// Eight recordings of `stop_s` in the upright positions, faster towards
/// Crown Down, in one folder: each named by its own entry, or, `whole`, one
/// take cut into eight sound files, as the app keeps one, its entries
/// naming the folder.
fn upright_stops(name: &str, stop_s: f64, whole: bool) -> std::path::PathBuf {
    use timegrapher_core::session::Position;
    use timegrapher_core::synth::{generate, SynthConfig};
    let dir = std::env::temp_dir().join(format!("tg-4139-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ups = Position::UPRIGHT;
    let rate = |p: Position| 10.0 + 30.0 * p.top_deg().unwrap().to_radians().cos();
    let cfg = SynthConfig {
        duration_s: stop_s * ups.len() as f64,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let audio = generate(
        &cfg,
        |_| 280.0,
        |t| rate(ups[((t / stop_s) as usize).min(7)]),
    );
    let per = (stop_s * f64::from(audio.sample_rate)) as usize;
    let mut session = "bph = 28800\nlift = 52\nlift_known = true\n".to_string();
    for (i, p) in ups.iter().enumerate() {
        let file = format!("audio-{:03}.wav", i + 1);
        let part = timegrapher_core::audio::Audio {
            samples: audio.samples[i * per..(i + 1) * per].to_vec(),
            sample_rate: audio.sample_rate,
        };
        timegrapher_core::audio::write_wav(&dir.join(&file), &part).unwrap();
        let code = p.code();
        session.push_str(&match whole {
            false => format!("\n[[recording]]\nfile = '{file}'\nposition = '{code}'\n"),
            true => format!(
                "\n[[recording]]\nfile = '.'\nposition = '{code}'\nstart_s = {:?}\nend_s = {:?}\n",
                i as f64 * stop_s,
                (i + 1) as f64 * stop_s
            ),
        });
    }
    std::fs::write(dir.join("session.toml"), session).unwrap();
    dir
}

/// The upright stops of the take in `dir` and the words on their wave, as
/// the app opens it and as `session` reads its entries.
fn upright_both_ways(dir: &Path) -> [(Vec<timegrapher_core::confidence::Confidence>, String); 2] {
    let mut app = opened_take(dir);
    let t = app
        .free_table(&egui::Context::default())
        .expect("the take's table");
    let (m, _) = read_manifest(dir).unwrap().unwrap();
    // The whole take, in the position on show, rests on its own too.
    let last = timegrapher_core::session::Position::UPRIGHT[7];
    let row = (t.upright.0.iter()).find(|r| r.position == last);
    let ses = |m: &timegrapher_core::session::Measurement| {
        m.confidence.map(|c| (c.rate.se, c.amplitude.se))
    };
    let whole = app.whole_take().expect("the whole take");
    assert_eq!(ses(&whole.m), ses(&row.expect("the last stop").measurement));
    // So do the four of the six positions that are upright, in This Take.
    let four: Vec<_> = (t.six.0.iter())
        .filter_map(|r| Some((r, t.upright.0.iter().find(|u| u.position == r.position)?)))
        .collect();
    assert_eq!(four.len(), 4);
    for (six, upright) in four {
        assert_eq!(ses(&six.measurement), ses(&upright.measurement));
    }
    // And so does the take as Compare With reads it.
    let compared =
        super::compare_take::table_of_take(dir, &m, app.entry_settings(&m)).expect("its table");
    for (a, b) in compared.upright.0.iter().zip(&t.upright.0) {
        assert_eq!(ses(&a.measurement), ses(&b.measurement));
    }
    let read: Vec<_> = timegrapher_core::take_context::measure_entries(
        dir,
        &m,
        &app.entry_settings(&m),
        timegrapher_core::take::usb,
        |_| Ok(None),
        |_, _| {},
    )
    .into_iter()
    .map(|r| r.expect("read").measurement)
    .collect();
    let _ = std::fs::remove_dir_all(dir);
    // The next take is not joined from them.
    app.no_marks_yet();
    assert!(app.bench.take.recordings.is_empty());
    let ups = timegrapher_core::session::Position::UPRIGHT;
    let of = |v: Vec<(_, &timegrapher_core::session::Measurement)>| {
        let rates = v.iter().map(|r| r.1.confidence.expect("heard"));
        let fit = timegrapher_core::poise::shown_fit(v.iter().copied()).expect("eight stops");
        (rates.collect(), fit.text)
    };
    [
        of((t.upright.0.iter())
            .map(|r| (r.position, &r.measurement))
            .collect()),
        of(ups.into_iter().zip(&read).collect()),
    ]
}

/// A reading's ± takes its noise from its own recording alone, in the app as
/// in `session` (#4139, Norm 263): eight recordings of 1:20 in one folder
/// have no ± in either, though on the app's clock they lie end to end, and
/// both name the length a stop alone needs; at 5:25 each has the same ± in
/// both.
#[test]
fn recordings_of_their_own_share_no_noise_in_the_app() {
    let [app, session] = upright_both_ways(&upright_stops("short", 80.0, false));
    assert!(app.0.iter().all(|c| c.rate.se.is_none()), "{app:?}");
    assert!(
        app.1
            .contains("which 5:05 measured at each position would give"),
        "{}",
        app.1
    );
    assert_eq!(app.1, session.1);
    let [app, session] = upright_both_ways(&upright_stops("long", 325.0, false));
    // The joined sound's beats are timed on its own template, so the ±s are
    // the same to a quarter of themselves, not to the bit.
    for (a, s) in app.0.iter().zip(&session.0) {
        assert_eq!(a.rate_pool_values, s.rate_pool_values);
        for (a, s) in [
            (a.rate, s.rate),
            (a.amplitude, s.amplitude),
            (a.beat_error, s.beat_error),
        ] {
            let (a, s) = (a.se.expect("a ±"), s.se.expect("a ±"));
            assert!((a - s).abs() < 0.25 * s, "{a} {s}");
        }
    }
    assert_eq!(app.1, session.1);
}

/// One take the app cut into eight sound files is one recording: its
/// stops share their noise, as `session`'s do (#4139, Norm 263).
#[test]
fn a_take_cut_into_parts_shares_its_noise() {
    let [app, session] = upright_both_ways(&upright_stops("parts", 80.0, true));
    assert!(app.0.iter().all(|c| c.rate.se.is_some()), "{app:?}");
    assert_eq!(app, session);
}

/// A take recorded on Auto, moved into a watch that sets a beat rate
/// (#1283): the move marks the take's `session.json`, so the watch's rate
/// stands (Peter on #2357), even where it is the rate Auto guessed and
/// `session.toml` does not change, and the take on show is read again at
/// it. Before the move it opens on Auto.
#[test]
fn a_take_recorded_on_auto_moved_into_a_watch_takes_its_rate() {
    use timegrapher_core::{library, synth::generate, synth::SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-app-move-auto-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let pepsi = lib.add(&library::Watch::new("Pepsi")).unwrap();
    let mut own = library::Watch::new("Own");
    own.bph = Some(17_280);
    lib.add(&own).unwrap();
    let own_id = lib.find("Own").unwrap().watch.id.clone();
    drop(lib);
    let take = pepsi.join(library::TAKES).join("2026-11-26 10.00 Dial Up");
    std::fs::create_dir_all(&take).unwrap();
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    std::fs::write(
        take.join(timegrapher_core::take::MANIFEST),
        "watch = \"Pepsi\"\nbph = 17280\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let record = r#"{"watch": "Pepsi", "position": "DU", "lift_deg": 52.0, "bph": null}"#;
    std::fs::write(take.join(timegrapher_core::take::RECORD), record).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    let open = |app: &mut TimegrapherApp| {
        let t = std::time::Instant::now();
        while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 60 {
            app.poll();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    open(&mut app);
    assert_eq!(app.bench.take.bph, None, "opened on Auto");
    app.watches_view.take_readings.wait();
    app.move_take(&take, &own_id);
    let at = root
        .join("Own")
        .join(library::TAKES)
        .join(take.file_name().unwrap());
    assert!(!timegrapher_core::set_rate::recorded_on_auto(&at));
    assert!(app.bench.recording.batch.is_some(), "read again");
    open(&mut app);
    assert_eq!(app.take_on_show().as_ref(), Some(&at));
    assert_eq!(app.bench.take.bph, Some(17_280));
    let w = app.whole_take().expect("the whole take at 17,280");
    assert!(w.m.rate_s_per_day.is_some_and(|r| r > 1_000.0), "{:?}", w.m);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The other two opens of a take recorded on Auto (Vernon 56's P2 and
/// P4): played (Play, the folder of sound files on the strip) and kept
/// as its analysis alone then opened. Each opens on Auto, as File > Open
/// does (`apply_take_manifest`).
#[test]
fn a_take_recorded_on_auto_plays_and_opens_kept_on_auto() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-as-recorded-play-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let take = base.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&take.join("take_part01-001.wav"), &audio).unwrap();
    std::fs::write(
        take.join(timegrapher_core::take::MANIFEST),
        "bph = 17280\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
    )
    .unwrap();
    let record = r#"{"watch": "", "position": "DU", "lift_deg": 52.0, "bph": null}"#;
    std::fs::write(take.join(timegrapher_core::take::RECORD), record).unwrap();
    // Played.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(18_000);
    app.start_replay(&take);
    assert!(
        app.message.as_ref().is_none_or(|(_, e)| !e),
        "{:?}",
        app.message
    );
    assert_eq!(app.bench.take.bph, None, "played");
    app.stop();
    // Kept as its analysis alone, then opened.
    let plan = timegrapher_core::analysis_take::plan_keep(&take, &Default::default()).unwrap();
    let kept =
        timegrapher_core::analysis_take::write_kept(&take, &plan, serde_json::Value::Null, |_| {})
            .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(18_000);
    app.open_recording(&kept, false);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    let _ = std::fs::remove_dir_all(&base);
    assert!(
        app.message.as_ref().is_none_or(|(_, e)| !e),
        "{:?}",
        app.message
    );
    assert_eq!(app.bench.take.bph, None, "kept");
}

/// The take saved in `take`, opened as the app opens a take.
pub(super) fn opened_take(take: &Path) -> TimegrapherApp {
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.open_recording(take, false);
    let t = std::time::Instant::now();
    while opened.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        opened.poll();
    }
    assert!(
        opened.bench.recording.batch.is_none(),
        "{:?}",
        opened.message
    );
    opened
}

/// The stopped take `app` and the same take `opened` read live's lock at
/// Stop, `locked`: its rate, and one verdict and wait (Norm on #2548).
fn reads_live_lock(app: &TimegrapherApp, opened: &TimegrapherApp, locked: Option<u32>, at: &str) {
    let r = app.card_reading().expect("a reading");
    let o = opened.card_reading().expect("an opened reading");
    assert_eq!(r.bph, locked, "{at}: stopped, live's lock at Stop");
    assert_eq!(o.bph, locked, "{at}: opened, live's lock at Stop");
    assert_eq!(app.bph_heard(), locked, "{at}: stopped beat rate");
    assert_eq!(opened.bph_heard(), locked, "{at}: opened beat rate");
    assert_eq!(o.watch_heard, r.watch_heard, "{at}: opened verdict");
    assert_eq!(o.listening, r.listening, "{at}: opened wait");
}

/// A ticking watch Stopped at every second from 1 to 12 s, and either
/// side of 10 s: under 10 s heard, live waits and the stopped take (read
/// as its saved take opens) reads no figures and says "Under 10 s Heard"
/// on every card, at every Average Over, never a rate from a few beats;
/// from 10 s both read. No Stop raises a fault, even one so short that
/// its clock log has two lines (Norm on #2333; #2334). Stopped before
/// live has locked on, no rate was heard: the beat rate reads "Auto" and
/// the cards "No Beats Heard", stopped and opened as live (Norm on
/// #2548). At every stop, stopped and opened read live's lock at Stop.
#[test]
fn an_early_stop_reads_under_ten_seconds_heard_and_no_fault() {
    use timegrapher_core::measure::{HeardSince, Wait};
    use timegrapher_core::synth::{generate, SynthConfig};
    let ctx = themed();
    let stops = [
        1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 9.9, 10.1, 10.5, 11.0, 12.0,
    ];
    let short = Wait::ShortHeard {
        since: HeardSince::Start,
    };
    for stop_s in stops {
        let base =
            std::env::temp_dir().join(format!("tg-early-stop-{}-{stop_s}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::create_dir_all(&base);
        let cfg = SynthConfig {
            bph: 28_800,
            duration_s: stop_s,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        let mut stopped_rate = None;
        let (mut app, locked) = stopped_listened_locked(&base, &audio, |_| {});
        assert_eq!(app.message, None, "{stop_s} s: no fault");
        let mut opened = opened_take(&base.join("live"));
        for average in timegrapher_core::live::AVERAGES {
            app.bench.take.average_s = average;
            opened.bench.take.average_s = average;
            let r = app.card_reading().expect("a reading");
            let at = format!("{stop_s} s at {average} s");
            reads_live_lock(&app, &opened, locked, &at);
            if stop_s < 10.0 && locked.is_none() {
                assert!(
                    r.rate_s_per_day.is_none()
                        && r.amplitude_deg.is_none()
                        && r.beat_error_ms.is_none(),
                    "{at}: {r:?}"
                );
                assert_eq!(r.listening, Some(HeardSince::Start), "{at}: {r:?}");
                assert_eq!(app.watch_facts().1, "Auto", "{at}");
                let text = cards_text(&app, &ctx);
                assert_eq!(painted(&text, "No Beats"), 3, "{at}: {text}");
                assert!(!text.contains("s/d"), "{at}: {text}");
            } else if stop_s < 10.0 {
                assert!(
                    r.rate_s_per_day.is_none()
                        && r.amplitude_deg.is_none()
                        && r.beat_error_ms.is_none(),
                    "{at}: {r:?}"
                );
                assert_eq!(r.listening, Some(HeardSince::Start), "{at}: {r:?}");
                assert_eq!(
                    app.listening(Some(&r)),
                    Some((short.title(), short.text())),
                    "{at}"
                );
                let text = cards_text(&app, &ctx);
                assert_eq!(painted(&text, "Under 10 s"), 3, "{at}: {text}");
                assert!(!text.contains("s/d"), "{at}: {text}");
            } else {
                assert!(
                    r.rate_s_per_day.is_some() && r.listening.is_none(),
                    "{at}: {r:?}"
                );
                stopped_rate = r.rate_s_per_day;
            }
        }
        assert_eq!(stopped_rate.is_some(), stop_s >= 10.0, "{stop_s} s");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// `audio` at 48 kHz listened to through the capture, the app set up by
/// `prep` first (its beat rate, say), as the window hears it, stopped,
/// and its Stop read in.
pub(super) fn stopped_listened(
    base: &Path,
    audio: &timegrapher_core::audio::Audio,
    prep: impl FnOnce(&mut TimegrapherApp),
) -> TimegrapherApp {
    stopped_listened_locked(base, audio, prep).0
}

/// [`stopped_listened`], with the beat rate live had locked on to when
/// it was stopped, if any (#2548).
pub(super) fn stopped_listened_locked(
    base: &Path,
    audio: &timegrapher_core::audio::Audio,
    prep: impl FnOnce(&mut TimegrapherApp),
) -> (TimegrapherApp, Option<u32>) {
    stopped_listened_moved(base, audio, prep, &[])
}

/// [`stopped_listened_locked`], the watch moved at each of `moves`,
/// seconds into the sound, to a position.
fn stopped_listened_moved(
    base: &Path,
    audio: &timegrapher_core::audio::Audio,
    prep: impl FnOnce(&mut TimegrapherApp),
    moves: &[(f64, Position)],
) -> (TimegrapherApp, Option<u32>) {
    use timegrapher_core::capture::{Block, Event};
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    prep(&mut app);
    app.reset_session(48000, "short return".into());
    app.bench.session.listen();
    let info = app.info("short return", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, base);
    let mut moves = moves.iter().peekable();
    for (k, samples) in audio.samples.chunks(960).enumerate() {
        while let Some(&(_, to)) = moves.next_if(|m| m.0 <= k as f64 * 0.02) {
            while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
            app.change_position(to);
        }
        let us = 3e6 + (k * 960) as f64 / 48_000.0 * 1e6;
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
        let samples = samples.to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
    }
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    let locked = app.bench.recording.live.as_ref().and_then(|l| l.bph());
    app.stop();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(
            t.elapsed().as_secs() < 120,
            "the Stop read is still under way"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_stop_read();
    assert!(
        app.stopped_take().is_some(),
        "the take stopped is read whole: {:?}",
        app.message
    );
    (app, locked)
}

/// Two watches at two beat rates heard in one take on Auto, 20 s of an
/// empty stand between them, then stopped (Shane's run, Norm on #3450): the
/// take is the watch's heard longest, first or last, and gives its figures
/// with the other named, stopped as opened. Looked back anywhere in the
/// other's part, the cards say the beat rate heard there, never "No Beats
/// Heard"; where the other came last, the strip ends at the take's own
/// last beat, and they give its last reading.
#[test]
fn a_stopped_take_of_two_watches_reads_one_and_names_the_other() {
    use timegrapher_core::measure::Caveat;
    use timegrapher_core::synth::{generate, SynthConfig};
    let watch = |bph: u32, duration_s: f64, rate_s_per_day: f64, gain: f64| {
        let mut cfg = SynthConfig {
            bph,
            duration_s,
            rate_s_per_day,
            snr_db: 20.0,
            ..Default::default()
        };
        cfg.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&cfg, |_| 270.0, |_| 0.0)
    };
    for ((a, a_s), (b, b_s)) in [
        ((28_800, 30.0), (21_600, 60.0)),
        ((21_600, 60.0), (28_800, 30.0)),
    ] {
        let mut audio = watch(a, a_s, 43.0, 1.0);
        audio.samples.extend(watch(28_800, 20.0, 0.0, 0.0).samples);
        audio.samples.extend(watch(b, b_s, 4.0, 1.0).samples);
        let base = std::env::temp_dir().join(format!("tg-two-{a_s}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut stopped = stopped_listened(&base, &audio, |_| {});
        let mut opened = opened_take(&base.join("live"));
        let first = (a, 43.0, (0.0, a_s));
        let second = (b, 4.0, (a_s + 20.0, a_s + 20.0 + b_s));
        let (own, other) = match a_s > b_s {
            true => (first, second),
            false => (second, first),
        };
        for (app, what) in [(&mut stopped, "stopped"), (&mut opened, "opened")] {
            let what = format!("{what}, {a_s} s then {b_s} s");
            assert_eq!(app.bph_heard(), Some(own.0), "{what}");
            let m = app.whole_take().expect("the whole take").m;
            assert!((m.rate_s_per_day.unwrap() - own.1).abs() < 0.5, "{what}");
            let named: Vec<_> = (m.caveats.iter())
                .filter_map(|c| match *c {
                    Caveat::OtherRateHeard {
                        heard,
                        from_s,
                        to_s,
                    } => Some((heard, from_s, to_s)),
                    _ => None,
                })
                .collect();
            let &[(heard, from, to)] = &named[..] else {
                panic!("{what}: {:?}", m.caveats);
            };
            assert_eq!(heard, other.0, "{what}");
            let (a, b) = other.2;
            assert!((from - a).abs() < 2.0 && (to - b).abs() < 2.0, "{what}");
            let mut end = from + 1.0;
            while end < to {
                app.bench.panes_view.strip_end = Some(end);
                let r = app.card_reading();
                let words = app.cards_state(r.clone()).2.map(|w| w.0);
                let says = (a == 0.0).then(|| format!("{} bph Heard", other.0));
                assert_eq!(words, says, "{what}, {end:.0} s: {r:?}");
                let rate = r.and_then(|r| r.rate_s_per_day);
                assert_eq!(rate.is_some(), says.is_none(), "{what}, {end:.0} s");
                end += 5.0;
            }
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take stopped then saved leaves the beats its Stop read found in the
/// beat cache, keyed to the saved copy's files as File > Open reads them,
/// so opening the copy straight after reads no sound again: the same
/// beats to the bit as the copy's own sound gives (#2167). Nothing is
/// kept before it is saved, and once per place it is saved to.
#[test]
fn a_stopped_take_saved_leaves_its_beats_for_its_open() {
    use timegrapher_core::beat_cache;
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-stop-read-kept-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = stopped_listened(&base, &audio, |_| {});
    let cache = base.join("cache");
    let copies = || std::fs::read_dir(&cache).map_or(0, |d| d.count());
    assert!(!app.keep_stop_read_in(&cache), "kept before it was saved");
    assert_eq!(copies(), 0, "kept before it was saved");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    assert!(app.keep_stop_read_in(&cache), "not kept once saved");
    assert_eq!(copies(), 1, "the saved copy's beats");
    // Once a place: the window asks each frame, and writes it once.
    assert!(
        !app.keep_stop_read_in(&cache),
        "kept again in the same place"
    );
    assert_eq!(copies(), 1, "kept again in the same place");
    // Opened as File > Open opens it: its settings, its files.
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.open_recording(&saved, false);
    let t = std::time::Instant::now();
    while opened.bench.recording.batch.is_some() {
        opened.poll();
        assert!(t.elapsed().as_secs() < 120, "still opening");
    }
    let manifest = read_manifest(&saved).unwrap();
    let (at, m) = take_entry(&saved, manifest.as_ref()).unwrap();
    let read_with = timegrapher_core::set_rate::as_recorded(&at, &opened.entry_settings(&m)).stream;
    let files = timegrapher_core::take_context::TakeContext::sound_read(&at, &m).unwrap();
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    let kept = beat_cache::read(&cache, &paths, &read_with);
    // The copy's own sound, read (this app keeps no copies).
    let own = timegrapher_core::take::sound_beats(&paths, &read_with).unwrap();
    let _ = std::fs::remove_dir_all(&base);
    let (log, _) = kept.expect("the saved copy's open finds its beats");
    assert!(!log.beats.is_empty());
    assert_eq!(beat_cache::encode(&log, 0.0), beat_cache::encode(&own, 0.0));
}

/// From Stop on, the Rate's hover is the one the take saved and opened
/// again has (#3640): on the sound card's clock where its log corrects
/// nothing and its USB lines aren't used, which it says, and on the
/// correction kept for its input, whose words come
/// first and name the log, as listening's don't (Vernon 407 on #3670).
#[test]
fn a_stopped_takes_rate_hover_names_its_clock_as_its_file_does() {
    use timegrapher_core::audio::Audio;
    use timegrapher_core::clockstore::{ClockStore, DeviceClock};
    use timegrapher_core::synth::{generate, SynthConfig};
    const MARKER: &str = "TG_STOPPED_HOVER_CLOCK";
    if std::env::var_os(MARKER).is_none() {
        // The kept clocks are read from the settings folder: one of its
        // own, in a child test process.
        let root = std::env::temp_dir().join(format!("tg-stop-hover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = module_path!().split_once("::").unwrap().1;
        let name = "a_stopped_takes_rate_hover_names_its_clock_as_its_file_does";
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{path}::{name}"), "--nocapture"])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{out}\n{err}");
        assert!(out.contains("1 passed"), "{out}");
        std::fs::remove_dir_all(root).unwrap();
        return;
    }
    let root = PathBuf::from(std::env::var_os("TIMEGRAPHER_CONFIG_DIR").unwrap());
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 32.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let kept = DeviceClock {
        device: "short return".into(),
        id: None,
        port: None,
        ppm: -20.0,
        ppm_sd: None,
        span_s: 600.0,
        measured_utc: "2026-10-20T10:00:00Z".into(),
        source: "measure".into(),
    };
    let rate_hover = |app: &mut TimegrapherApp| whole_hovers(app).remove(0);
    // The hover stopped, saved and opened, the same words each time.
    let hover = |base: &Path, audio: &Audio, clock: Option<DeviceClock>| {
        std::fs::create_dir_all(base).unwrap();
        let mut app = stopped_listened(base, audio, |_| {});
        app.bench.recording.clock = clock;
        let stopped = rate_hover(&mut app);
        app.save_into(&base.join("saved"));
        app.wait_for_save();
        let saved = rate_hover(&mut app);
        let dir = app.bench.session.saved_to().expect("saved").to_path_buf();
        let opened = rate_hover(&mut opened_take(&dir));
        assert_eq!(stopped, opened, "stopped");
        assert_eq!(saved, opened, "saved");
        opened
    };
    // The bus's lines from a card 151 ppm fast, past a card's error (#2291).
    let mut lined = audio.clone();
    for k in 3..=10 {
        let f = 1000.0 * f64::from(k) * (1.0 - 151e-6);
        for (i, v) in lined.samples.iter_mut().enumerate() {
            *v += (0.001 * (std::f64::consts::TAU * f * i as f64 / 48000.0).sin()) as f32;
        }
    }
    let on_card = hover(&root.join("card"), &lined, None);
    assert!(
        on_card.starts_with("The USB lines read the card 151 ppm off"),
        "{on_card}"
    );
    assert!(
        on_card.contains("stays on the sound card's clock"),
        "{on_card}"
    );
    let mut store = ClockStore::default();
    store.set(kept.clone());
    store.save_to(&root.join("clocks.json")).unwrap();
    let corrected = hover(&root.join("kept"), &audio, Some(kept));
    assert!(corrected.starts_with("The rate corrected"), "{corrected}");
    assert!(corrected.contains("for its breaks"), "{corrected}");
}

/// An app listening for a watch at 28,800 for 26 s, a pause of 5 s, which
/// the sound kept doesn't hold, then one at 21,600 for 22 s, then stopped.
fn two_watches_stopped(base: &Path) -> TimegrapherApp {
    let _ = std::fs::remove_dir_all(base);
    std::fs::create_dir_all(base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "rates".into());
    app.bench.session.listen();
    let info = app.info("rates", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    hear_watch(&mut app, base, (28_800, 40.0), (0, 26));
    app.bench.session.pause_here(26.0).unwrap().unwrap();
    app.bench.session.resume("rates").unwrap();
    app.bench.recording.live.as_mut().unwrap().skip(5.0);
    app.bench.session.resumed_at(31.0);
    hear_watch(&mut app, base, (21_600, 4.0), (26, 22));
    app.stop();
    app
}

/// `app` hears a watch at `bph`, `rate` s/d, for `seconds` after `from` s
/// of sound.
fn hear_watch(
    app: &mut TimegrapherApp,
    base: &Path,
    (bph, rate): (u32, f64),
    (from, seconds): (u64, u32),
) {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        bph,
        rate_s_per_day: rate,
        duration_s: f64::from(seconds),
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let tx = super::tests::queued_capture(app, base);
    for (k, samples) in audio.samples.chunks(960).enumerate() {
        let ms = 3000 + 1000 * from + 20 * k as u64;
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms);
        let samples = samples.to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
    }
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
}

/// Once the stopped `app` has read its sound: the beat rate, the rate on
/// the cards within 1 s/d of `rate`, and the strip's first and last beat.
/// The cards say Analysing until then where the strip has no beats, and
/// the charts are of the beats read.
fn stopped_at(app: &mut TimegrapherApp, bph: u32, rate: f64) -> (f64, f64) {
    use timegrapher_core::measure::Wait;
    app.poll_stop_read();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        let live = app.bench.recording.live.as_ref().unwrap();
        if live.beats().is_empty() {
            let said = app.cards_unheard().map(|w| w.0);
            assert_eq!(said, Some(Wait::Analysing.title()));
            app.refresh_trend();
        }
        assert!(t.elapsed().as_secs() < 120, "still being read");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poll_stop_read();
    }
    app.poll_stop_read();
    app.poll();
    app.refresh_trend();
    let live = app.bench.recording.live.as_ref().unwrap();
    assert_eq!(live.bph(), Some(bph));
    let r = app.stopped_reading(live, 15.0);
    assert!((r.rate_s_per_day.unwrap() - rate).abs() < 1.0, "{r:?}");
    let strip = live.beats();
    let span = (strip.first().unwrap().time, strip.last().unwrap().time);
    let mut charts = app.bench.results.trend.iter();
    assert!(charts.any(|p| p.t < span.1 && p.rate_s_per_day.is_some()));
    assert!(app.bench.recording.anchor.is_some());
    span
}

/// Neither the charts nor the strip's line are left from other beats.
fn starts_afresh(app: &TimegrapherApp) -> bool {
    app.bench.results.trend.is_empty() && app.bench.recording.anchor.is_none()
}

/// Another beat rate set once stopped, on a take two watches were heard
/// in, reads its sound again at that rate: the cards and the strip show
/// the watch that beats at it, on the session's clock, and Auto brings
/// the first watch back (#3692).
#[test]
fn a_beat_rate_set_after_the_stop_reads_the_sound_again() {
    let base = std::env::temp_dir().join(format!("otg-stop-rate-{}", std::process::id()));
    let mut app = two_watches_stopped(&base);
    let first = stopped_at(&mut app, 28_800, 40.0);

    app.change_bph(Some(28_800));
    app.poll_stop_read();
    assert!(app.stop_read_waits().is_none(), "its beats stand");

    app.change_bph(Some(21_600));
    app.poll_stop_read();
    assert!(app
        .bench
        .recording
        .live
        .as_ref()
        .unwrap()
        .beats()
        .is_empty());
    assert!(app.stop_read_waits().is_some());
    let span = stopped_at(&mut app, 21_600, 4.0);
    let on_clock = (51.0..53.0).contains(&span.1);
    assert!(on_clock, "the strip shows the second watch: {span:?}");
    assert!((app.unsaved_s() - 48.0).abs() < 0.1, "nothing lost");

    app.change_bph(None);
    assert!(starts_afresh(&app), "the second's");
    assert_eq!(stopped_at(&mut app, 28_800, 40.0), first);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A stopped take moved to a watch with another beat rate is read again
/// at it, on the cards and the strip (Vernon on #3764).
#[test]
fn a_stopped_take_moved_to_a_watch_at_another_rate_is_read_at_it() {
    let base = std::env::temp_dir().join(format!("otg-stop-moved-{}", std::process::id()));
    let mut app = two_watches_stopped(&base);
    stopped_at(&mut app, 28_800, 40.0);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let to = app.bench.session.saved_to().expect("saved").to_path_buf();
    let mut second = library::Watch::new("Second");
    second.bph = Some(21_600);
    app.read_moved_again(&to, &second, false);
    assert!(app.stop_read_waits().is_some());
    let span = stopped_at(&mut app, 21_600, 4.0);
    assert!((51.0..53.0).contains(&span.1), "{span:?}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// [`two_watches_stopped`], saved under `base`, its sound in the saved
/// take alone since (#2040), and where that is.
fn kept_in_its_take(base: &Path) -> (TimegrapherApp, PathBuf) {
    let mut app = two_watches_stopped(base);
    let recorder = app.bench.session.recorder.as_mut().unwrap();
    recorder.keep_saved_hours_in_copy();
    stopped_at(&mut app, 28_800, 40.0);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("saved").to_path_buf();
    let t = std::time::Instant::now();
    while !read_from(&app, &take) {
        assert!(t.elapsed().as_secs() < 120, "let go in time");
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    (app, take)
}

/// Whether the recording's sound is read from the folder `dir` alone.
fn read_from(app: &TimegrapherApp, dir: &Path) -> bool {
    let files = app.bench.session.recorder.as_ref().unwrap().segment_paths();
    files.iter().all(|p| p.starts_with(dir))
}

/// A stopped take kept, whose sound is in its saved take alone since
/// (#2040), is read again from there: at a beat rate set by hand, and once
/// moved to a watch at another rate with a change unsaved (#3799).
#[test]
fn a_stopped_take_kept_is_read_again_from_its_saved_take() {
    let base = std::env::temp_dir().join(format!("otg-stop-kept-{}", std::process::id()));
    let (mut app, from) = kept_in_its_take(&base);
    assert_eq!(app.take_busy(&from, false), None);
    app.change_bph(Some(21_600));
    app.poll_stop_read();
    let busy = app.take_refusal(&from, false);
    assert!(busy.is_some_and(|b| b.ends), "a move waits for the read");
    let folder = app.move_wait(&base);
    assert_eq!(folder, Some(library_folder::STOP_READING_INSIDE));
    stopped_at(&mut app, 21_600, 4.0);
    app.change_bph(None);
    stopped_at(&mut app, 28_800, 40.0);

    assert_eq!(app.take_busy(&from, false), None);
    assert_eq!(app.move_wait(&base), None);
    let to = base.join("moved");
    timegrapher_core::recorder::rename_settled(&from, &to).unwrap();
    app.take_moved(&from, &to);
    assert!(read_from(&app, &to));
    let mut second = library::Watch::new("Second");
    second.bph = Some(21_600);
    app.read_moved_again(&to, &second, false);
    stopped_at(&mut app, 21_600, 4.0);
    app.change_bph(None);
    stopped_at(&mut app, 28_800, 40.0);

    // A rate set while the Watches folder moves, the take already gone
    // from its old place, is read once the move ends, where the take is
    // then.
    let (_moving, rx) = std::sync::mpsc::channel();
    app.library_moving = Some((to.clone(), rx));
    let last = base.join("last");
    timegrapher_core::recorder::rename_settled(&to, &last).unwrap();
    app.change_bph(Some(21_600));
    for _ in 0..50 {
        app.poll_stop_read();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let still = std::sync::atomic::Ordering::Relaxed;
    let read = app.stop_read_waits().map(|s| s.progress.load(still));
    assert_eq!(read, Some(0), "it waits, with nothing read");
    app.library_moving = None;
    app.paths_moved(&to, &last);
    stopped_at(&mut app, 21_600, 4.0);
    assert!(!app.message.as_ref().is_some_and(|m| m.1), "a fault said");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// With the drive of the take just stopped unplugged, a beat rate picked
/// waits and its figures stay; back, the same pick reads it (#4331).
#[test]
fn a_rate_waits_while_a_stopped_takes_saved_sound_is_away() {
    let base = std::env::temp_dir().join(format!("otg-stop-away-{}", std::process::id()));
    let (mut app, take) = kept_in_its_take(&base);
    let away = base.join("away");
    timegrapher_core::recorder::rename_settled(&take, &away).unwrap();
    app.message = None;
    app.pick_bph(Some(21_600));
    let (said, error) = app.message.clone().expect("said");
    assert!(
        error && said.starts_with("The take's sound can't be read"),
        "{said}"
    );
    app.message = None;
    app.pick_bph(Some(28_800));
    assert_eq!(app.message, None, "the rate it is read at");
    stopped_at(&mut app, 28_800, 40.0);
    app.pick_bph(Some(21_600));
    assert!(app.message.is_some(), "still away");
    timegrapher_core::recorder::rename_settled(&away, &take).unwrap();
    app.pick_bph(Some(21_600));
    assert_eq!(app.message, None, "no longer so");
    stopped_at(&mut app, 21_600, 4.0);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Its own sound still here, a stopped take is read again at another rate
/// though its saved copy is gone (#4331).
#[test]
fn a_stopped_takes_own_sound_is_read_with_its_saved_copy_away() {
    let base = std::env::temp_dir().join(format!("otg-stop-own-{}", std::process::id()));
    let mut app = two_watches_stopped(&base);
    stopped_at(&mut app, 28_800, 40.0);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let take = app.bench.session.saved_to().expect("saved").to_path_buf();
    timegrapher_core::recorder::rename_settled(&take, &base.join("away")).unwrap();
    app.pick_bph(Some(21_600));
    assert_eq!(app.bench.take.bph, Some(21_600), "{:?}", app.message);
    stopped_at(&mut app, 21_600, 4.0);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Another take put in the saved take's place is not read as this one: a
/// beat rate set then says the take couldn't be read (#2650, Vernon on
/// #3840).
#[test]
fn another_take_in_its_place_is_not_read_as_the_one_stopped() {
    let base = std::env::temp_dir().join(format!("otg-stop-swap-{}", std::process::id()));
    let (mut app, take) = kept_in_its_take(&base);
    let record = take.join(timegrapher_core::take::RECORD);
    let mut other: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&record).unwrap()).unwrap();
    other["started_utc"] = "2001-01-01T00:00:00Z".into();
    std::fs::write(&record, other.to_string()).unwrap();
    app.message = None;
    app.change_bph(Some(21_600));
    app.poll_stop_read();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        assert!(t.elapsed().as_secs() < 120, "still being read");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poll_stop_read();
    }
    assert!(app.stopped_take().is_none(), "the other take read");
    let said = app.message.as_ref().map(|m| m.0.as_str()).unwrap_or("");
    assert!(said.starts_with("The take stopped couldn't be"), "{said}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Listening on after a beat rate set once stopped starts afresh, and the
/// whole is read again at the next Stop (#3692, Norm on #3764).
#[test]
fn listening_on_after_a_beat_rate_set_starts_afresh() {
    let base = std::env::temp_dir().join(format!("otg-stop-on-{}", std::process::id()));
    let mut app = two_watches_stopped(&base);
    stopped_at(&mut app, 28_800, 40.0);
    app.change_bph(Some(21_600));
    stopped_at(&mut app, 21_600, 4.0);
    assert!(app.bench.session.paused(), "Start goes on with it");
    let (capture, _tx) = super::tests::quiet_input(&base);
    app.resume_opening().send(Ok(capture)).unwrap();
    app.take_opened();
    assert!(app.running(), "{:?}", app.message);
    assert!(starts_afresh(&app), "the stop's");
    hear_watch(&mut app, &base, (21_600, 4.0), (48, 22));
    let live = app.bench.recording.live.as_ref().unwrap();
    assert!(live.beats()[0].time >= 53.0, "none kept from the stop");
    let r = live.reading(15.0);
    assert!((r.rate_s_per_day.unwrap() - 4.0).abs() < 1.0, "{r:?}");
    app.stop();
    stopped_at(&mut app, 21_600, 4.0);
    assert!((app.unsaved_s() - 70.0).abs() < 0.1, "both parts kept");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A listen that heard no watch keeps its faint peaks on the strip once
/// its sound is read whole after the Stop, and once a beat rate tried is
/// set back (Vernon on #3764).
#[test]
fn a_stop_with_no_watch_heard_keeps_its_faint_peaks() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("otg-stop-quiet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut cfg = SynthConfig {
        duration_s: 30.0,
        snr_db: 20.0,
        ..Default::default()
    };
    cfg.sounds.iter_mut().for_each(|s| s.gain = 0.0);
    let noise = generate(&cfg, |_| 270.0, |_| 0.0);
    let set = Some(28_800);
    for (name, bph, tried) in [("auto", None, set), ("set", set, None)] {
        let dir = base.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = stopped_listened(&dir, &noise, |a| a.put_bph(bph));
        assert!(!app.stopped_take().unwrap().live.beats().is_empty());
        let peaks = |a: &TimegrapherApp| {
            let live = a.bench.recording.live.as_ref().unwrap();
            assert!(live.beats().is_empty());
            live.candidates().len()
        };
        let before = peaks(&app);
        assert!(before > 50, "{name}: {before}");
        app.poll_stop_read();
        assert_eq!(peaks(&app), before, "{name}");
        for rate in [tried, bph] {
            app.change_bph(rate);
            app.poll_stop_read();
            while app.stop_read_waits().is_some() {
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll_stop_read();
            }
            app.poll_stop_read();
        }
        assert_eq!(peaks(&app), before, "{name}, set back");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A take saved part way while listening, listened on, then stopped:
/// that save holds less than the Stop read read, so nothing is kept for
/// it, and the Save Again that follows into the same place is kept
/// (Vernon 106 on #2570).
#[test]
fn a_save_before_the_stop_is_not_kept_but_save_again_is() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let base =
        std::env::temp_dir().join(format!("otg-stop-read-save-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "again".into());
    app.bench.session.listen();
    let info = app.info("again", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    let half = audio.samples.len() / 2;
    let send = |from: usize, to: usize| {
        for (k, samples) in audio.samples[from..to].chunks(960).enumerate() {
            let us = 3e6 + (from + k * 960) as f64 / 48_000.0 * 1e6;
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
            let samples = samples.to_vec();
            tx.send(Event::Audio(Block { samples, at })).unwrap();
        }
    };
    send(0, half);
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    send(half, audio.samples.len());
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    app.stop();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(
            t.elapsed().as_secs() < 120,
            "the Stop read is still under way"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_stop_read();
    assert!(
        app.stopped_take().is_some(),
        "the take stopped is read whole"
    );
    let cache = base.join("cache");
    let copies = || std::fs::read_dir(&cache).map_or(0, |d| d.count());
    let first = app.bench.session.saved_to().expect("saved").to_path_buf();
    assert!(
        !app.keep_stop_read_in(&cache),
        "kept for a save of part of it"
    );
    assert_eq!(copies(), 0, "kept for a save of part of it");
    app.save_again();
    app.wait_for_save();
    assert_eq!(
        app.bench.session.saved_to(),
        Some(first.as_path()),
        "saved again elsewhere"
    );
    let kept = (app.keep_stop_read_in(&cache), copies());
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(kept, (true, 1), "Save Again's beats");
}

/// A take kept as it records (a watch's own take, as a guided test's
/// is) keeps each closed hour in its take alone once a save has checked
/// it there (#2040). Stopped, it is read from the session's own folder:
/// none of its hours goes from there while that read is under way, so it
/// reads whole with no fault, and they go once it is done (#2779: a
/// Positions Test stopped said a missing audio-001.wav couldn't be read).
#[test]
fn a_stop_read_keeps_the_hours_it_reads_until_it_is_done() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-stop-read-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "held".into());
    app.bench.session.listen();
    let info = app.info("held", 48000, 16);
    let mut r = Recorder::start(&base.join("live"), info).unwrap();
    r.keep_saved_hours_in_copy();
    let scratch = r.dir().to_path_buf();
    app.bench.session.recorder = Some(r);
    let tx = super::tests::queued_capture(&mut app, &base);
    for (k, samples) in audio.samples.chunks(960).enumerate() {
        let us = 3e6 + (k * 960) as f64 / 48_000.0 * 1e6;
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
        let samples = samples.to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
    }
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    app.stop();
    // The save at the Stop checks the hour just closed in its copy, and
    // the window lets go of the session's own each frame it can.
    app.save_again();
    app.wait_for_save();
    let sounds = || {
        std::fs::read_dir(&scratch)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("audio-"))
            .count()
    };
    // The window tidies frame after frame, long enough for the hour to
    // be kept as FLAC and let go, without taking the read in: the hour
    // goes only once the read is done, so what it read is there to take.
    let t = std::time::Instant::now();
    while t.elapsed().as_secs() < 3 {
        app.tidy_recording();
        if sounds() == 0 {
            app.poll_stop_read();
            assert!(app.stop_read_waits().is_none(), "let go while it is read");
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(
            t.elapsed().as_secs() < 120,
            "the Stop read is still under way"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_stop_read();
    let (said, read) = (app.message.clone(), app.stopped_take().is_some());
    // Once read, the hour goes to the take alone, as before.
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(t.elapsed().as_secs() < 120, "let go in time");
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let left = sounds();
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
    // The save's own note may show; no fault does.
    assert!(
        !said.as_ref().is_some_and(|m| m.1),
        "a fault at the Stop: {said:?}"
    );
    assert!(read, "the take stopped is read whole");
    assert_eq!(left, 0, "the session's own copy is let go once read");
}

/// What each reading card's figure says on hover, Rate, Amplitude and
/// Beat Error, in `app` drawn whole: the tooltip that names the whole
/// take, or "" where none does.
pub(super) fn whole_hovers(app: &mut TimegrapherApp) -> Vec<String> {
    // The window reads the whole take in the background, and a slow
    // machine can draw every frame before it comes: read it first.
    app.whole_take().expect("a whole take");
    let r = app.shown_on_cards().expect("a reading on the cards");
    let figures = [
        readouts::rate_figure(&r),
        readouts::amplitude_figure(&r),
        readouts::beat_error_figure(&r),
    ];
    figures
        .into_iter()
        .map(|figure| {
            let figure = figure.expect("a figure on each card");
            let ctx = themed();
            ctx.style_mut(|s| {
                s.interaction.tooltip_delay = 0.0;
                s.interaction.show_tooltips_only_when_still = false;
            });
            let mut at = None;
            let mut hover = String::new();
            for _ in 0..6 {
                let input = egui::RawInput {
                    events: at.map(egui::Event::PointerMoved).into_iter().collect(),
                    ..super::tests::screen()
                };
                let out = ctx.run(input, |ctx| app.panels(ctx));
                let texts = out.shapes.iter().filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => Some(t),
                    _ => None,
                });
                for t in texts {
                    let words = t.galley.text();
                    if at.is_none()
                        && figure.starts_with(words)
                        && !words.is_empty()
                        && words != "+"
                    {
                        at = Some(t.galley.rect.translate(t.pos.to_vec2()).center());
                    }
                    if words.contains("Whole take ") {
                        hover = words.to_string();
                    }
                }
            }
            assert!(at.is_some(), "{figure} drawn");
            hover
        })
        .collect()
}

/// `app`'s take opened as saved, its beats read to its end, the log
/// saying whether the beat shape was kept from lock-on, `kept`.
fn reopened_log(kept: bool) -> TimegrapherApp {
    let mut app = synthetic(60.0, 12.0);
    let mut log = steady::log_of(app.bench.recording.live.as_ref().unwrap()).unwrap();
    log.duration_s = log.beats.last().unwrap().time;
    log.lock_template_kept = kept;
    app.bench.recording.live = Some(LiveAnalyzer::from_log(log, LiveConfig::default()));
    app.put_take_breaks(Some(Vec::new()), None);
    app
}

/// The whole take's own caveats, those said for the take, end each of
/// the three whole-take hovers in a paragraph of their own, in core's
/// sentence, once; one said for the amplitude and the beat error ends
/// those two only (Hugh 84 on #2541 and #2727).
#[test]
fn the_whole_takes_own_caveats_end_each_whole_take_hover() {
    let mut app = reopened_log(false);
    let mut w = app.whole_take().expect("whole take");
    assert!(!w.m.caveats.contains(&Caveat::LockTemplateKept));
    let plain = whole_hovers(&mut app);
    // The whole take as session reads a take whose beat shape was kept
    // from lock-on, the reading shown not.
    // Sides too faint to read in it too, said for the amplitude and the
    // beat error: on those two hovers, before the lock as core lists them.
    let faint = Caveat::FaintSidesWithheld {
        sides: 19,
        windows: 19,
    };
    w.m.caveats.extend([faint, Caveat::LockTemplateKept]);
    app.bench
        .results
        .whole_take
        .borrow_mut()
        .as_mut()
        .unwrap()
        .1 = Some(w);
    let r = app.shown_on_cards().unwrap();
    assert!(!r.caveats.contains(&Caveat::LockTemplateKept), "{r:?}");
    let sentence = Caveat::LockTemplateKept.long(Some(52.0)).unwrap();
    let faint = faint.long(Some(52.0)).unwrap();
    let hovers = whole_hovers(&mut app);
    for (i, (hover, before)) in hovers.iter().zip(&plain).enumerate() {
        assert!(!before.is_empty(), "a whole-take hover");
        // Rate, then Amplitude and Beat Error.
        let own = if i == 0 {
            sentence.clone()
        } else {
            format!("{faint} {sentence}")
        };
        assert_eq!(*hover, format!("{before}\n\n{own}"));
        assert_eq!(hover.matches(&sentence).count(), 1, "{hover}");
    }
}

/// Where the reading shown carries the take's caveat, the status bar's
/// chip says it, so no whole-take hover says it again (Hugh 84 on #2541):
/// here Average Over holds the whole take, so the cards show its reading
/// (core `LiveReading::at_whole_end`).
#[test]
fn a_caveat_the_chip_says_is_not_said_on_the_whole_take_hover() {
    let mut app = reopened_log(true);
    app.bench.take.average_s = 120.0;
    let w = app.whole_take().expect("whole take");
    assert!(
        w.m.caveats.contains(&Caveat::LockTemplateKept),
        "{:?}",
        w.m.caveats
    );
    let r = app.shown_on_cards().unwrap();
    assert!(r.caveats.contains(&Caveat::LockTemplateKept), "{r:?}");
    let sentence = Caveat::LockTemplateKept.long(Some(52.0)).unwrap();
    for hover in whole_hovers(&mut app) {
        assert!(!hover.is_empty(), "a whole-take hover");
        assert!(!hover.contains(&sentence), "{hover}");
    }
}

/// The whole take's own caveats as their paragraph: in core's sentences
/// and order; never its breaks or sides (the whole line says them), one
/// said elsewhere, or one the reading shown carries (Hugh 84 on
/// #2541).
#[test]
fn the_whole_takes_paragraph_leaves_out_what_is_said_elsewhere() {
    use timegrapher_core::measure::Scope;
    let lift = 52.0;
    let long = |c: Caveat| c.long(Some(lift)).unwrap();
    let lock = Caveat::LockTemplateKept;
    let short = Caveat::ShortSpan { span_s: 40.0 };
    let elsewhere = [
        Caveat::ClockUnknown,
        Caveat::NoWatch {
            reason: Default::default(),
        },
        Caveat::ClockSourcesDisagree {
            usb_ppm: -20.0,
            log_ppm: -5.0,
            log_ppm_sd: 1.0,
            against: Default::default(),
        },
        Caveat::LiftUnknown,
    ];
    let cuts = [
        Caveat::Breaks { count: 1 },
        Caveat::SidesByCount { count: 1 },
    ];
    // Cuts alone, or ones said elsewhere: nothing, so the hover is as it was.
    assert_eq!(
        readouts::whole_caveats_text(&cuts, &[], Scope::BeatError, lift),
        ""
    );
    assert_eq!(
        readouts::whole_caveats_text(&elsewhere, &[], Scope::Rate, lift),
        ""
    );
    let whole: Vec<Caveat> = elsewhere
        .iter()
        .chain(&cuts)
        .chain(&[short, Caveat::BeatErrorAsSize, lock])
        .copied()
        .collect();
    assert_eq!(
        readouts::whole_caveats_text(&whole, &[], Scope::Rate, lift),
        format!("\n\n{} {}", long(short), long(lock))
    );
    // The reading shown carries the same fact: the chip says it.
    assert_eq!(
        readouts::whole_caveats_text(&whole, &[short], Scope::Rate, lift),
        format!("\n\n{}", long(lock))
    );
    // One with another figure is another fact, said in both places.
    assert_eq!(
        readouts::whole_caveats_text(
            &whole,
            &[Caveat::ShortSpan { span_s: 12.0 }],
            Scope::Rate,
            lift,
        ),
        format!("\n\n{} {}", long(short), long(lock))
    );
}

/// A caveat said for both the amplitude and the beat error, sides too
/// faint to read, is on the whole-take paragraph of those two cards'
/// hovers, in core's order, and never the Rate card's; where the reading
/// shown carries the same one, the chip says it, so none does (Walter
/// 101 and Hugh 84 on #2727).
#[test]
fn faint_sides_of_the_whole_take_are_said_on_amplitude_and_beat_error_only() {
    use timegrapher_core::measure::Scope;
    let lift = 52.0;
    let long = |c: Caveat| c.long(Some(lift)).unwrap();
    let faint = Caveat::FaintSidesWithheld {
        sides: 19,
        windows: 19,
    };
    let lock = Caveat::LockTemplateKept;
    let whole = [faint, lock];
    let shown = [Caveat::FaintSidesWithheld {
        sides: 1,
        windows: 1,
    }];
    let text = |shown: &[Caveat], card| readouts::whole_caveats_text(&whole, shown, card, lift);
    assert_eq!(text(&shown, Scope::Rate), format!("\n\n{}", long(lock)));
    for card in [Scope::Amplitude, Scope::BeatError] {
        assert_eq!(
            text(&shown, card),
            format!("\n\n{} {}", long(faint), long(lock)),
            "{card:?}"
        );
    }
    for card in [Scope::Rate, Scope::Amplitude, Scope::BeatError] {
        assert_eq!(
            text(&[faint], card),
            format!("\n\n{}", long(lock)),
            "{card:?}"
        );
    }
}

/// A watch beating at another rate than the one set has no figures, but
/// the status bar's chip names the rate it beats at, live and on the
/// take opened, so the user knows which rate to pick (Hugh 120 and
/// Walter 153 on #2904): a 21,600 watch at a set 28,800, and a watch at
/// 17,571 (−2,059 s/d at a set 18,000, #2338), whose opened take's cards
/// read a stretch with no guess of the rate, so its whole take names it.
#[test]
fn the_chip_names_the_rate_heard_where_the_set_rate_disagrees() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let heard = |app: &TimegrapherApp| -> Vec<String> {
        app.status_limits().into_iter().map(|l| l.0).collect()
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28_800);
    app.reset_session(48000, "syn".into());
    let cfg = SynthConfig {
        bph: 21_600,
        duration_s: 40.0,
        rate_s_per_day: 5.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    hear_all(app.bench.recording.live.as_mut().unwrap(), &audio.samples);
    app.poll();
    let r = app.card_reading().expect("a reading");
    assert_eq!(r.rate_s_per_day, None, "{r:?}");
    assert!(
        heard(&app).contains(&"21600 bph heard".to_string()),
        "{:?}",
        heard(&app)
    );
    let base = std::env::temp_dir().join(format!("tg-chip-heard-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 18_000,
        rate_s_per_day: -2059.0,
        duration_s: 60.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&base.join("off.wav"), &audio).unwrap();
    std::fs::write(
        base.join("session.toml"),
        "bph = 18000\n\n[[recording]]\nfile = 'off.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    let mut opened = opened_take(&base);
    let _ = std::fs::remove_dir_all(&base);
    opened.bench.take.average_s = 10.0;
    // Read as the window reads it in the background.
    assert!(opened.whole_take().is_some());
    assert!(
        heard(&opened).contains(&"17571 bph heard".to_string()),
        "{:?}",
        heard(&opened)
    );
}

/// A kept take listened to again once its first hour is kept in its take
/// alone (#2040), as a guided test's last position measured again is
/// (#3012): stopped again, its session's folder no longer holds that
/// hour, so it isn't read from there as if the rest were all it held.
/// The cards read the whole take as the live engine heard it (Walter 177:
/// they said "No Beats Heard").
#[test]
fn a_kept_take_listened_to_again_after_its_hour_went_reads_whole() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let base =
        std::env::temp_dir().join(format!("otg-stop-read-listen-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 70.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "again".into());
    app.bench.session.listen();
    let info = app.info("again", 48000, 16);
    let mut r = Recorder::start(&base.join("live"), info).unwrap();
    r.keep_saved_hours_in_copy();
    app.bench.session.recorder = Some(r);
    let send = |tx: &std::sync::mpsc::Sender<Event>, from_s: f64, to_s: f64, at_s: f64| {
        let (a, b) = ((from_s * 48_000.0) as usize, (to_s * 48_000.0) as usize);
        for (k, samples) in audio.samples[a..b].chunks(960).enumerate() {
            let us = (at_s + (k * 960) as f64 / 48_000.0) * 1e6;
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
            let samples = samples.to_vec();
            tx.send(Event::Audio(Block { samples, at })).unwrap();
        }
    };
    let tx = super::tests::queued_capture(&mut app, &base);
    send(&tx, 0.0, 40.0, 3.0);
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    app.stop();
    app.save_again();
    app.wait_for_save();
    let t = std::time::Instant::now();
    let wait_read = |app: &mut TimegrapherApp| {
        while app.stop_read_waits().is_some() {
            app.poll_stop_read();
            assert!(t.elapsed().as_secs() < 120, "the Stop read");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.poll_stop_read();
    };
    wait_read(&mut app);
    // The first hour goes to the take alone once read.
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(t.elapsed().as_secs() < 120, "let go in time");
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Listening carries on in the take, and stops again.
    let answer = app.resume_opening();
    let (c, tx2) = super::tests::quiet_input(&base.join("again"));
    answer.send(Ok(c)).unwrap();
    app.poll();
    assert!(app.running(), "{:?}", app.message);
    send(&tx2, 40.0, 70.0, 63.0);
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    app.stop();
    wait_read(&mut app);
    let read_s = app.stopped_take().map(|s| s.live.duration_s());
    let card = app.card_reading();
    drop((tx, tx2));
    let _ = std::fs::remove_dir_all(&base);
    assert!(
        read_s.is_none_or(|s| s > 65.0),
        "read as if the take were {read_s:?} s"
    );
    let card = card.expect("a reading");
    assert!(card.rate_s_per_day.is_some(), "{card:?}");
}

/// What the Tick Tock Profile shows at `end` once worked out: its line,
/// or its two sides.
fn profile_shown_at(app: &mut TimegrapherApp, end: f64) -> Result<String, String> {
    let t = std::time::Instant::now();
    loop {
        let s = app.profiles_at(end);
        match s.line {
            Some(l) if l.starts_with("Working it out") => {}
            Some(l) => return Err(l),
            None if s.wait.is_some() => return Err(format!("wait: {:?}", s.wait)),
            None => {
                assert!(s.profiles.iter().all(Option::is_some), "at {end}");
                return Ok(format!("{:?}", s.profiles));
            }
        }
        assert!(t.elapsed().as_secs() < 60, "still working out {end}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Mask the 5 s ending a second before the first sound `app` kept at
/// `from` or later, so that sound's window reaches into the mask and
/// `sound_at` culls it. Returns when it was kept and the mask.
fn mask_before_kept(app: &mut TimegrapherApp, from: f64) -> (f64, (f64, f64)) {
    let history = &app.bench.results.sound_history;
    let (k, span) = (history.iter().find(|h| h.0 >= from))
        .map(|h| (h.0, h.1.span_s))
        .expect("a sound kept");
    let mask = (k - 6.0, k - 1.0);
    app.mask(mask.0, mask.1);
    let culled = scope_panes::kept_culled(k, span, &app.bench.take.masked);
    assert!(culled, "{k} s: {:?}", app.bench.take.masked);
    (k, mask)
}

/// The take in `dir` opened as File > Open Recording opens it, masked
/// over `mask`, at Average Over 10 s.
fn opened_masked(dir: &Path, mask: (f64, f64)) -> TimegrapherApp {
    let mut file = opened(dir);
    file.set_masked(vec![mask]);
    file
}

/// The take in `dir` opened as File > Open Recording opens it, at
/// Average Over 10 s.
fn opened(dir: &Path) -> TimegrapherApp {
    let mut file = TimegrapherApp::with_devices(Vec::new(), None);
    file.set_average(10.0);
    file.bench.recording.input = Input::File;
    file.start_batch(dir);
    let t = std::time::Instant::now();
    while file.bench.recording.batch.is_some() {
        assert!(t.elapsed().as_secs() < 120, "still opening");
        file.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    file
}

/// A take stopped, then masked just before a sound it kept while
/// listening (#3370, Norm 261): from the mask's end to 2 s past that
/// sound, every 0.5 s, its Tick Tock Profile is the one its file opened
/// with the same mask works out, never Masked (each moment's nearest
/// sound kept is culled there). With its Stop read let go, the profile at
/// that sound waits while the cards find the beat, and once they read it
/// is worked out from the sound kept and live's beats, never Masked.
#[test]
fn a_stopped_take_masked_reads_its_profile_as_its_file_does() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-stopped-mask-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 50.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let few = Some(timegrapher_core::measure::Wait::NoRun.title());
    let mut app = stopped_listened(&base, &audio, |a| a.set_average(10.0));
    // The moments picked by hand, not by which sounds this machine kept:
    // near the take's end, where the cards say too few beats in a row and
    // the profile still draws (#3690), then in its middle.
    let near_end = (49.17, few);
    let (mut k, mut file) = (0.0, TimegrapherApp::with_devices(Vec::new(), None));
    for (at, says) in [near_end, (31.0, None)] {
        app.set_masked(Vec::new());
        let kept = app.bench.results.sound_history[0].1.clone();
        app.bench.results.sound_history = vec![(at, kept)];
        let mask;
        (k, mask) = mask_before_kept(&mut app, at);
        app.poll_stop_read();
        file = opened_masked(&base.join("live"), mask);
        for a in [&app, &file] {
            assert_eq!(a.cards_unheard().map(|w| w.0), says, "{at}");
        }
        let mut end = mask.1 + 0.5;
        while end <= (k + 2.0).min(app.latest_s()) {
            let stopped = profile_shown_at(&mut app, end);
            assert!(stopped.is_ok(), "at {end}: {stopped:?}");
            assert_eq!(stopped, profile_shown_at(&mut file, end), "at {end}");
            end += 0.5;
        }
    }
    // No Stop read (it failed): worked out from the sound kept, with the
    // live engine's beats, never Masked.
    app.bench.results.bg.stop_read = None;
    // Over 10 s, that soon after the mask the cards are finding the beat,
    // and the profile waits with them, as the file's do (#3434); over 2 s
    // they read it.
    for (average, wait) in [(10.0, Some("Finding the Beat")), (2.0, None)] {
        for (what, a) in [("stopped", &mut app), ("file", &mut file)] {
            a.set_average(average);
            a.bench.panes_view.strip_end = Some(k);
            let says = a.cards_unheard().map(|(line, _)| line);
            assert_eq!(says.as_deref(), wait, "{what} over {average} s");
            let shown = profile_shown_at(a, k);
            match wait {
                Some(_) => assert_eq!(shown, Err(format!("wait: {wait:?}")), "{what}"),
                None => assert!(shown.is_ok(), "{what}: {shown:?}"),
            }
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch heard half as loud again from 26 to 30 s, opened, then masked there
/// (#3373, Norm 261): the profile at 35 s, worked out before the mask, is
/// worked out again without the beats inside it, to the bit the one made
/// from its window's other beats, and unmasked is as it was.
#[test]
fn a_profile_worked_out_leaves_out_the_beats_inside_a_mask() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("otg-mask-beats-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 45.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    for x in &mut audio.samples[26 * 48_000..30 * 48_000] {
        *x *= 1.5;
    }
    timegrapher_core::audio::write_wav(&base.join("audio-001.wav"), &audio).unwrap();
    let (end, mask) = (35.0, (26.0, 30.0));
    let mut app = opened(&base);
    app.bench.panes_view.strip_end = Some(end);
    let louder = profile_shown_at(&mut app, end).expect("drawn");
    app.set_masked(vec![mask]);
    let masked = profile_shown_at(&mut app, end).expect("drawn");
    assert_ne!(masked, louder, "the loud beats left out");
    // The same window's beats outside the mask, made into profiles alone.
    let live = app.bench.recording.live.as_ref().unwrap();
    let from = end - live.config().profile_s;
    assert!(from < mask.0, "the window reaches over the mask: {from}");
    let files = [base.join("audio-001.wav")];
    let sound = crate::span::read(&files, from - 0.05, end - from + 0.1).unwrap();
    let kept: Vec<_> = (live.beats().iter())
        .filter(|b| b.time >= from && b.time < end && (b.time < mask.0 || b.time > mask.1))
        .map(|b| timegrapher_core::beats::Beat {
            time: b.time - sound.t0,
            ..*b
        })
        .collect();
    let made = timegrapher_core::profile::profiles_from_audio(
        &sound.mono,
        sound.rate,
        &kept,
        0.25,
        &live.config().analysis,
        (
            live.profile_guides_at(end),
            live.profile_window_at(end, 0.125),
        ),
    );
    assert_eq!(masked, format!("{made:?}"));
    app.set_masked(Vec::new());
    assert_eq!(profile_shown_at(&mut app, end).as_ref(), Ok(&louder));
    let _ = std::fs::remove_dir_all(&base);
}

/// Walter 289's case on #3373: the quick-listen guide clip masked from
/// 1:00 to 1:05 over real beats, stopped and opened from its file. The two
/// time the masked beats differently, so with them left out the two
/// profiles are equal to the bit every 0.5 s from 1:05 to 1:17.
#[test]
fn a_stopped_take_masked_over_beats_reads_its_profile_as_its_file_does() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let audio = timegrapher_core::audio::load(&clip).expect("the guide clip");
    let base = std::env::temp_dir().join(format!("otg-mask-clip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = stopped_listened(&base, &audio, |a| a.set_average(10.0));
    assert!(app.latest_s() > 77.0, "{}", app.latest_s());
    app.set_masked(vec![(60.0, 65.0)]);
    let mut file = opened_masked(&base.join("live"), (60.0, 65.0));
    let mut drawn = 0;
    for k in 0..=24 {
        let end = 65.0 + 0.5 * f64::from(k);
        app.bench.panes_view.strip_end = Some(end);
        file.bench.panes_view.strip_end = Some(end);
        let stopped = profile_shown_at(&mut app, end);
        assert_eq!(stopped, profile_shown_at(&mut file, end), "at {end}");
        drawn += usize::from(stopped.is_ok());
    }
    assert!(drawn >= 12, "{drawn} drawn");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take paused part way, resumed after 60 s, stopped, then masked
/// just before a sound kept after the Resume: its Tick Tock Profile is
/// cut from its sound at the sound's own time, which leaves the pause out
/// (`Session::audio_of`), as its file opened works out that moment.
#[test]
fn a_stopped_take_masked_after_a_pause_reads_its_sound_time() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-stopped-mask-pause-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 30.0,
        ..Default::default()
    };
    let once = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_average(10.0);
    app.reset_session(48000, "paused".into());
    app.bench.session.listen();
    let info = app.info("paused", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    let send = |app: &mut TimegrapherApp, from_us: f64| {
        for (k, samples) in once.samples.chunks(960).enumerate() {
            let us = from_us + (k * 960) as f64 / 48_000.0 * 1e6;
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
            let samples = samples.to_vec();
            tx.send(Event::Audio(Block { samples, at })).unwrap();
        }
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    };
    send(&mut app, 3e6);
    let paused_at = app.bench.recording.live.as_ref().unwrap().duration_s();
    app.bench.session.pause(paused_at).unwrap().unwrap();
    app.bench.session.resume("test").unwrap();
    let live = app.bench.recording.live.as_mut().unwrap();
    live.skip(60.0);
    let resumed = live.duration_s();
    app.bench.session.resumed_at(resumed);
    send(&mut app, 33e6);
    app.stop();
    let t = std::time::Instant::now();
    while app.stop_read_waits().is_some() {
        app.poll_stop_read();
        assert!(
            t.elapsed().as_secs() < 120,
            "the Stop read is still under way"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.poll_stop_read();
    assert!(
        app.stopped_take().is_some(),
        "the take stopped is read whole"
    );
    let (k, mask) = mask_before_kept(&mut app, resumed + 15.0);
    let sound = |app: &TimegrapherApp, t: f64| app.bench.session.audio_of(t).unwrap();
    let in_sound = (sound(&app, mask.0), sound(&app, mask.1));
    assert!(in_sound.0 < k - 50.0, "the pause left out: {in_sound:?}");
    let mut file = opened_masked(&base.join("live"), in_sound);
    let mut end = mask.1 + 0.5;
    while end <= (k + 2.0).min(app.latest_s()) {
        let stopped = profile_shown_at(&mut app, end);
        assert!(stopped.is_ok(), "at {end}: {stopped:?}");
        let at = sound(&app, end);
        assert_eq!(stopped, profile_shown_at(&mut file, at), "at {end} ({at})");
        end += 0.5;
    }
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// The computer frozen or asleep for 130 s at 0:15 while a take records:
/// the take counts the time away once, as the strip does, whether the
/// sound server went on and kept the first 44 s of its sound (Linux), or
/// the input stopped too and only what its buffer held came, or nothing
/// (macOS and Windows, Walter 303 on #4153).
#[test]
fn a_freeze_while_recording_is_counted_once() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 45.0,
        ..Default::default()
    };
    let once = generate(&cfg, |_| 280.0, |_| 0.0);
    for kept_s in [44.0, 0.3, 0.0] {
        let name = format!("tg-freeze-{kept_s}-{}", std::process::id());
        let base = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48000, "frozen".into());
        app.bench.session.listen();
        let info = app.info("frozen", 48000, 16);
        app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
        let tx = super::tests::queued_capture(&mut app, &base);
        let mut hear = |sound: &[f32], arrives: &dyn Fn(f64) -> f64| {
            for (k, samples) in sound.chunks(960).enumerate() {
                let at = arrives((k + 1) as f64 * 0.02);
                let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(3.0 + at);
                let samples = samples.to_vec();
                tx.send(Event::Audio(Block { samples, at })).unwrap();
                while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
            }
        };
        let frames = |s: f64| (s * 48_000.0) as usize;
        hear(&once.samples[..frames(15.0)], &|t| t);
        hear(&once.samples[..frames(kept_s)], &|t| 145.0 + t * 1e-3);
        hear(&once.samples[frames(15.0)..], &|t| 145.0 + t);
        let rec = app.bench.session.recorder.as_ref().unwrap();
        let gaps: Vec<f64> = rec.breaks().iter().map(|b| b.gap_s).collect();
        let lost: f64 = gaps.iter().sum();
        assert!(
            (lost - (130.0 - kept_s)).abs() < 0.25,
            "{kept_s} s kept: {gaps:?}"
        );
        let live_s = app.bench.recording.live.as_ref().unwrap().duration_s();
        assert!(
            (rec.duration_s() + lost - live_s).abs() < 0.05,
            "{kept_s} s kept: {live_s} s on the strip, {gaps:?}"
        );
        drop(tx);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take kept, then carried on and stopped again, as Restart carries on
/// a Positions Test that ended whole (#3012), has no Stop read: masked
/// just before a sound kept after it carried on, from the mask's end to
/// 8 s past that sound its Tick Tock Profile is drawn, worked out from
/// the sound kept, wherever the cards don't wait: never "Masked" nor "No
/// sound kept" (Walter 289 on #3372).
#[test]
fn a_take_carried_on_after_its_save_then_masked_draws_its_profile() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("otg-carried-mask-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 70.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_average(10.0);
    app.reset_session(48000, "carried".into());
    app.bench.session.listen();
    let info = app.info("carried", 48000, 16);
    let mut r = Recorder::start(&base.join("live"), info).unwrap();
    r.keep_saved_hours_in_copy();
    app.bench.session.recorder = Some(r);
    let send = |tx: &std::sync::mpsc::Sender<Event>, from_s: f64, to_s: f64, at_s: f64| {
        let (a, b) = ((from_s * 48_000.0) as usize, (to_s * 48_000.0) as usize);
        for (k, samples) in audio.samples[a..b].chunks(960).enumerate() {
            let us = (at_s + (k * 960) as f64 / 48_000.0) * 1e6;
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
            let samples = samples.to_vec();
            tx.send(Event::Audio(Block { samples, at })).unwrap();
        }
    };
    let tx = super::tests::queued_capture(&mut app, &base);
    send(&tx, 0.0, 40.0, 3.0);
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    app.stop();
    app.save_again();
    app.wait_for_save();
    let t = std::time::Instant::now();
    let wait_read = |app: &mut TimegrapherApp| {
        while app.stop_read_waits().is_some() {
            app.poll_stop_read();
            assert!(t.elapsed().as_secs() < 120, "the Stop read");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.poll_stop_read();
    };
    wait_read(&mut app);
    while app.bench.session.recorder.as_ref().unwrap().releasing() {
        assert!(t.elapsed().as_secs() < 120, "let go in time");
        app.tidy_recording();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let answer = app.resume_opening();
    let (c, tx2) = super::tests::quiet_input(&base.join("again"));
    answer.send(Ok(c)).unwrap();
    app.poll();
    assert!(app.running(), "{:?}", app.message);
    // A minute's wait before it carried on: the take's time runs on over
    // it, its sound doesn't.
    let live = app.bench.recording.live.as_mut().unwrap();
    live.skip(60.0);
    app.bench.session.resumed_at(live.duration_s());
    send(&tx2, 40.0, 70.0, 63.0);
    while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    app.stop();
    wait_read(&mut app);
    assert!(app.stopped_take().is_none(), "read whole after all");
    let from = app.latest_s() - 16.0;
    let (k, mask) = mask_before_kept(&mut app, from);
    // Up to 8 s past that sound, each moment's nearest kept is culled.
    let (mut end, mut drawn) = (mask.1 + 0.5, 0);
    while end <= (k + 8.0).min(app.latest_s()) {
        app.bench.panes_view.strip_end = Some(end);
        match profile_shown_at(&mut app, end) {
            Ok(_) => drawn += 1,
            // The cards' own wait, as they show it.
            Err(l) if l.starts_with("wait:") => {}
            Err(l) => panic!("at {end}: {l}"),
        }
        end += 0.5;
    }
    assert!(drawn > 4, "{drawn} drawn");
    drop((tx, tx2));
    let _ = std::fs::remove_dir_all(&base);
}

/// Still listening, with a mask made at 20 to 25 s and the input gone
/// silent until the beat is lost (#3381): moved back past the mask, the
/// Tick Tock Profile is worked out at the beat rate heard then, never "No
/// sound kept", also after two pauses.
#[test]
fn a_moment_past_a_mask_draws_its_profile_with_the_beat_lost() {
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("otg-beat-lost-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 40.0,
        ..Default::default()
    };
    let watch = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_average(10.0);
    app.reset_session(48000, "beat lost".into());
    app.bench.session.listen();
    let info = app.info("beat lost", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("live"), info).unwrap());
    let tx = super::tests::queued_capture(&mut app, &base);
    let mut sent = 0usize;
    let mut send = |app: &mut TimegrapherApp, sound: &[f32]| {
        for samples in sound.chunks(960) {
            let us = 3e6 + sent as f64 / 48_000.0 * 1e6;
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_micros(us as u64);
            let samples = samples.to_vec();
            sent += samples.len();
            tx.send(Event::Audio(Block { samples, at })).unwrap();
        }
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    };
    let silence = vec![0.0f32; 15 * 48_000];
    for pauses in 0..3 {
        if pauses > 0 {
            let now = app.bench.recording.live.as_ref().unwrap().duration_s();
            app.bench.session.pause(now).unwrap().unwrap();
            app.bench.session.resume("test").unwrap();
            let live = app.bench.recording.live.as_mut().unwrap();
            live.skip(60.0);
            app.bench.session.resumed_at(live.duration_s());
        }
        let from = app.bench.recording.live.as_ref().unwrap().duration_s();
        send(&mut app, &watch);
        app.mask(from + 20.0, from + 25.0);
        send(&mut app, &silence);
        let live = app.bench.recording.live.as_ref().unwrap();
        assert!(app.running() && live.bph().is_none(), "the beat is lost");
        let mut drawn = 0;
        for k in 1..=24 {
            let end = from + 25.0 + 0.5 * f64::from(k);
            app.bench.panes_view.strip_end = Some(end);
            match profile_shown_at(&mut app, end) {
                Ok(_) => drawn += 1,
                // The cards' own wait, as they show it.
                Err(l) if l.starts_with("wait:") => {}
                Err(l) => panic!("{pauses} pauses, at {end}: {l}"),
            }
        }
        assert!(drawn >= 12, "{pauses} pauses: {drawn} drawn");
        app.bench.panes_view.strip_end = None;
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Walter 289's #3374: the quick-listen guide clip with 6 s of silence
/// put in at 40 s, heard live, stopped, no mask. Read whole, the stopped
/// take's Tick Tock Profile is its file's to the bit at every moment from
/// 1:00 to 1:19, every 0.5 s, worked out from its sound as the file's is,
/// never the profile kept while listening (Norm 261).
#[test]
fn a_stopped_take_reads_its_profile_as_its_file_does_at_every_moment() {
    let clip = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../guide-figures/data/quick-listen/take_part01-001.flac");
    let mut audio = timegrapher_core::audio::load(&clip).expect("the guide clip");
    let rate = audio.sample_rate as usize;
    audio
        .samples
        .splice(40 * rate..40 * rate, vec![0.0; 6 * rate]);
    let base = std::env::temp_dir().join(format!("otg-stopped-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = stopped_listened(&base, &audio, |a| a.set_average(10.0));
    assert!(app.latest_s() > 79.0, "{}", app.latest_s());
    let mut file = opened(&base.join("live"));
    for k in 0..39 {
        let end = 60.0 + 0.5 * f64::from(k);
        app.bench.panes_view.strip_end = Some(end);
        file.bench.panes_view.strip_end = Some(end);
        let stopped = profile_shown_at(&mut app, end);
        assert!(stopped.is_ok(), "at {end}: {stopped:?}");
        assert_eq!(stopped, profile_shown_at(&mut file, end), "at {end}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A whole take with no amplitude because its sides read out of range says
/// why in the Amplitude hover, in core's words, where the stretch shown
/// doesn't say so itself (#2875).
#[test]
fn a_whole_take_out_of_range_says_why_in_the_amplitude_hover() {
    use timegrapher_core::measure::OutOfRange;
    let mut app = synthetic(60.0, 12.0);
    let mut w = app.whole_take().expect("whole take");
    assert_eq!(readouts::whole_out_text(&w, 52.0), "", "it has a figure");
    let out = Caveat::AmplitudeOutOfRange(OutOfRange {
        sides: 19,
        windows: 14,
        two_sided: 0,
        windows_in_span: 30,
    });
    w.m.amplitude_deg = None;
    assert_eq!(readouts::whole_out_text(&w, 52.0), "", "for another reason");
    w.m.caveats.push(out);
    app.bench
        .results
        .whole_take
        .borrow_mut()
        .as_mut()
        .unwrap()
        .1 = Some(w);
    let figure = readouts::amplitude_figure(&app.shown_on_cards().unwrap()).unwrap();
    let hover = super::tests::painted_over(&figure, |ctx| app.panels(ctx));
    let whole = "Tick 279°, Tock 279°: each side's own amplitude. Worked out with a lift angle of \
                 52°, on the Calibre card.\n\n± 1° is one standard error (0.08, rounded up). It \
                 comes from at least 30 readings of 2 s each: those in this average, or if it has \
                 fewer, the 30 nearest in this take.\n\nWhole take over 1:00, no amplitude: at a \
                 lift angle of 52°, 19 sides in 14 windows were outside 74° to 380°, and no \
                 window read both sides inside it. Every amplitude is worked out from the lift \
                 angle.";
    assert!(hover.ends_with(&format!("\n{whole}")), "{hover}");
    // The stretch shown out of range too: its own sentence, and no other.
    app.set_lift(90.0);
    let r = app.shown_on_cards().unwrap();
    let out = |c: &Caveat| matches!(c, Caveat::AmplitudeOutOfRange(_));
    assert!(r.caveats.iter().any(out), "{r:?}");
    let w = app.whole_take().expect("whole take");
    assert!(w.m.caveats.iter().any(out), "{:?}", w.m.caveats);
    let hover = super::tests::painted_over("Out of", |ctx| app.panels(ctx));
    assert!(hover.contains("No amplitude: at a lift angle"), "{hover}");
    assert!(!hover.contains("no amplitude: at"), "{hover}");
}

/// Opening another recording lets the first one's masks and the Mask tool
/// go (#3601).
#[test]
fn opening_another_recording_lets_the_first_ones_masks_go() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("tg-open-another-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 6.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let (first, second) = (base.join("first.wav"), base.join("second.wav"));
    for wav in [&first, &second] {
        timegrapher_core::audio::write_wav(wav, &audio).unwrap();
    }
    let mut app = opened_masked(&first, (2.0, 4.0));
    app.bench.take.masking = true;
    app.open_recording(&second, false);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() {
        assert!(t.elapsed().as_secs() < 120, "still opening");
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(app.bench.take.masked, []);
    assert!(!app.bench.take.masking);
}

/// Several positions with no settling between them all load, and the last
/// is the one the watch is in (#3601).
#[test]
fn positions_with_no_settling_all_load() {
    let mut session = crate::session::Session::default();
    let two = [(0.0, Position::DialUp), (30.0, Position::CrownDown)];
    let last = super::take_io::load_positions(
        &mut session,
        &two,
        &[],
        (None, Default::default()),
        60.0,
        Position::DialUp,
    );
    assert_eq!(last, Position::CrownDown);
    assert_eq!(session.stretches(), two);
}

/// At a beat rate only guessed, the whole take gives a rate where `session`
/// and the cards do, and none where they give none: here a faint watch whose
/// last seconds, all a mask leaves, are too unsteady for a guess. Locked on
/// to at that rate, the same beats read (#4502).
#[test]
fn a_whole_take_at_a_guessed_rate_reads_as_session_and_the_cards_do() {
    use timegrapher_core::measure::{no_watch_reason_in, NoWatchReason};
    use timegrapher_core::synth::{generate, SynthConfig};
    let cfg = SynthConfig {
        bph: 21_600,
        snr_db: 10.0,
        seed: 4,
        duration_s: 35.0,
        ..Default::default()
    };
    let steady = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let mut sound = steady.clone();
    // From 24 s, two beats in four come 50 samples early.
    for k in 24 * cfg.sample_rate as usize..sound.len() - 50 {
        let beat = (k as f64 / cfg.sample_rate as f64 * cfg.bph as f64 / 3600.0) as usize;
        if beat % 4 < 2 {
            sound[k] = steady[k + 50];
        }
    }
    let stream = timegrapher_core::stream::StreamConfig::default();
    let mut log = timegrapher_core::stream::analyze_samples(&sound, cfg.sample_rate, &stream);
    assert!(log.rate_guessed, "listening never locks on");
    let masked = vec![(0.0, 24.0)];
    let spans = [(0.0, 35.0)];
    for (guessed, masks, read) in [
        (true, Vec::new(), true),
        (true, masked.clone(), false),
        (false, masked, true),
    ] {
        let what = format!("guessed {guessed}, masked {masks:?}");
        log.rate_guessed = guessed;
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.live = Some(LiveAnalyzer::from_log(log.clone(), Default::default()));
        app.put_take_breaks(Some(Vec::new()), None);
        app.set_masked(masks.clone());
        app.rebuild_trend();
        let session =
            timegrapher_core::session::measure_together(&log, None, &[], &masks, (&spans, &spans))
                .unwrap();
        let whole = app.whole_take().expect("whole take").m;
        let card = app.stopped_reading(app.bench.recording.live.as_ref().unwrap(), 60.0);
        let why = (!read).then_some(NoWatchReason::RateGuessed);
        for caveats in [&session.caveats, &whole.caveats, &card.caveats] {
            assert_eq!(no_watch_reason_in(caveats), why, "{what}: {caveats:?}");
        }
        assert_eq!(whole.rate_s_per_day.is_some(), read, "{what}");
        assert_eq!(card.rate_s_per_day.is_some(), read, "{what}");
        let figures = |m: &timegrapher_core::session::Measurement| {
            (m.rate_s_per_day, m.amplitude_deg, m.beat_error_ms)
        };
        assert_eq!(figures(&whole), figures(&session), "{what}");
    }
}

/// A folder listed whole and by some of its files gives in Compare With the
/// table it shows opened: read to its end where they say one position
/// (#4621), and each file in its own where one says another.
#[test]
fn a_folder_listed_whole_and_by_file_compares_as_it_shows() {
    let dir = std::env::temp_dir().join(format!("otg-whole-compared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, rate) in [("a.wav", 5.0), ("b.wav", 25.0), ("c.wav", 45.0)] {
        let cfg = timegrapher_core::synth::SynthConfig {
            duration_s: 60.0,
            ..Default::default()
        };
        let sound = timegrapher_core::synth::generate(&cfg, |_| 270.0, |_| rate);
        timegrapher_core::audio::write_wav(&dir.join(name), &sound).unwrap();
    }
    for (listed, seconds) in [
        (&[(".", "DU"), ("a.wav", "DU")][..], &[160.0][..]),
        (&[(".", "DU"), ("a.wav", "DU"), ("b.wav", "DU")], &[160.0]),
        // The last file is in no position that is known.
        (
            &[(".", "DU"), ("a.wav", "DU"), ("b.wav", "DD")],
            &[40.0, 40.0],
        ),
        // Wherever the folder is listed.
        (
            &[("a.wav", "DU"), (".", "DU"), ("b.wav", "DD")],
            &[40.0, 40.0],
        ),
    ] {
        let mut text = "bph = 28800\nlift = 52.0\n".to_string();
        for (file, position) in listed {
            text += &format!("\n[[recording]]\nfile = '{file}'\nposition = '{position}'\n");
        }
        std::fs::write(dir.join("session.toml"), text).unwrap();
        let app = opened_take(&dir);
        let own = app
            .free_table(&egui::Context::default())
            .expect("the take's table");
        let (m, _) = read_manifest(&dir).unwrap().unwrap();
        let compared =
            super::compare_take::table_of_take(&dir, &m, app.entry_settings(&m)).expect("read");
        let rows = |t: &crate::guided::FreeTable| -> Vec<_> {
            (t.six.0.iter())
                .map(|r| {
                    (
                        r.position,
                        r.measurement.measured_s(),
                        r.measurement.clone(),
                    )
                })
                .collect()
        };
        let read: Vec<f64> = rows(&compared).iter().map(|r| r.1.round()).collect();
        assert_eq!(read, seconds, "{listed:?}");
        assert_eq!(
            format!("{:?}", rows(&compared)),
            format!("{:?}", rows(&own)),
            "{listed:?}"
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Throwaway probe for #2945, never to land.
#[test]
fn probe_2945_stops() {
    use timegrapher_core::synth::{generate, SynthConfig};
    let secs: u64 = std::env::var("PROBE_S").map_or(5, |s| s.parse().unwrap());
    let start = std::time::Instant::now();
    let (mut runs, mut bad) = (0, 0);
    while start.elapsed().as_secs() < secs {
        for stop_s in [1.0, 1.5, 2.0, 3.0] {
            let base = std::env::temp_dir().join(format!("otg-probe-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            let _ = std::fs::create_dir_all(&base);
            let cfg = SynthConfig {
                bph: 28_800,
                duration_s: stop_s,
                ..Default::default()
            };
            let audio = generate(&cfg, |_| 280.0, |_| 0.0);
            runs += 1;
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let (app, _) = stopped_listened_locked(&base, &audio, |_| {});
                let opened = opened_take(&base.join("live"));
                assert!(opened.card_reading().is_some(), "{:?}", opened.message);
                drop(app);
            }));
            if r.is_err() {
                bad += 1;
                eprintln!("PROBE FAILED at {stop_s} s, run {runs}");
            }
        }
    }
    eprintln!("PROBE DONE {runs} runs, {bad} failed");
}

/// Throwaway probe for #2945, never to land.
#[cfg(windows)]
#[test]
fn probe_2945_held() {
    use std::os::windows::fs::OpenOptionsExt;
    use timegrapher_core::synth::{generate, SynthConfig};
    let base = std::env::temp_dir().join(format!("otg-probe-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 12.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let (app, _) = stopped_listened_locked(&base, &audio, |_| {});
    drop(app);
    let live = std::fs::read_dir(base.join("live")).unwrap().next().unwrap().unwrap().path();
    std::thread::sleep(std::time::Duration::from_secs(1));
    let flac = live.join("audio-001.flac");
    eprintln!("PROBE flac there {}", flac.is_file());
    for share in [7u32, 3, 1, 0] {
        for (name, file) in [("flac", flac.clone()), ("json", live.join("session.json"))] {
            let held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(share)
                .open(&file);
            let held = match held {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("PROBE held {name} share {share}: can't hold {e:?}");
                    continue;
                }
            };
            let t = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                drop(held);
            });
            let opened = opened_take(&live);
            eprintln!(
                "PROBE held {name} share {share}: reading {} message {:?}",
                opened.card_reading().is_some(),
                opened.message
            );
            t.join().unwrap();
        }
    }
}
