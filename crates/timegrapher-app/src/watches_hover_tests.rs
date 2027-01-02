//! The Watches takes row's hover and its one-line facts: what a take's
//! figures are of, and what read them. Split from `watches.rs` by concern.

use super::*;

/// A take's hover names the engine that read its kept reading, and
/// says nothing of an engine while it is being read or couldn't be
/// (#1521, Hugh).
#[test]
fn a_takes_hover_names_the_engine_that_read_it() {
    let (version, source) = timegrapher_core::library::engine();
    let line = format!("Read by Open Timegrapher {version}, engine {source}");
    assert_eq!(engine_line(), line);
    let take = Take {
        name: "test".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: None,
        positions: Vec::new(),
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let dir = PathBuf::from("watch/test");
    let read = Reading {
        position: Some("DU".into()),
        rate_s_per_day: Some(3.5),
        calibrated: false,
        amplitude_deg: Some(281.0),
        beat_error_ms: Some(0.4),
        beat_error_source: None,
        caveats: Vec::new(),
        watch_heard: true,
    };
    let hover = |state: TakeReading| {
        let readings = TakeReadings::known([(dir.clone(), state)]);
        let cx = TakesContext {
            others: &[],
            writable: true,
            keeping: None,
            unsorted: false,
            picked: None,
            also: &[],
            on_show: None,
            held: None,
            writing: &[],
            readings: &readings,
            plans_open: &crate::watches::NO_PLANS_OPEN,
            plans_running: &[],
            reports: &[],
            now_unix: 0.0,
        };
        take_hover(&take, &cx, &dir, None, readings.reading(&dir), Names::Crown)
    };
    let kept = hover(TakeReading::Read(Ok(read.clone())));
    assert!(kept.contains(&format!("\n\n{line}\n\n")), "{kept}");
    for state in [
        TakeReading::Reading,
        TakeReading::Read(Err("no beats".into())),
    ] {
        let h = hover(state);
        assert!(!h.contains("Read by Open Timegrapher"), "{h}");
    }
}

/// A take of more than one position says which position its figures
/// are, and that they are all of it after settling, not the
/// Bench's at Stop; its facts no longer run them on after every
/// position's name (#1979).
#[test]
fn a_takes_hover_names_the_position_its_figures_are_of() {
    let take = Take {
        name: "test".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(120.0),
        positions: vec!["DU".into(), "CU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let read = Reading {
        position: Some("CU".into()),
        rate_s_per_day: Some(-12.8),
        calibrated: false,
        amplitude_deg: Some(220.0),
        beat_error_ms: Some(0.03),
        beat_error_source: None,
        caveats: Vec::new(),
        watch_heard: true,
    };
    let dir = PathBuf::from("watch/test");
    let hover = |t: &Take, mean_of: Option<usize>| {
        let readings = TakeReadings::known([(dir.clone(), TakeReading::Read(Ok(read.clone())))]);
        let cx = TakesContext {
            others: &[],
            writable: true,
            keeping: None,
            unsorted: false,
            picked: None,
            also: &[],
            on_show: None,
            held: None,
            writing: &[],
            readings: &readings,
            plans_open: &crate::watches::NO_PLANS_OPEN,
            plans_running: &[],
            reports: &[],
            now_unix: 0.0,
        };
        take_hover(t, &cx, &dir, mean_of, readings.reading(&dir), Names::Crown)
    };
    let h = hover(&take, None);
    // A take not listened to (no session.json start) had no figures live
    // at Stop, so says nothing of them (Hugh 5 on #2075).
    assert!(!h.contains(super::AT_STOP_LINE), "{h}");
    // One listened to says why the cards at Stop can differ, on the line
    // after its figures (#2073).
    let listened = Take {
        started_utc: Some("2026-11-19T16:00:00Z".into()),
        ..take.clone()
    };
    let said = hover(&listened, None);
    assert!(
        said.contains(&format!(" 0.03 ms\n{}", super::AT_STOP_LINE)),
        "{said}"
    );
    let first = h.lines().next().unwrap();
    assert!(!first.contains("s/d"), "{h}");
    assert!(
        h.contains("\nAll of Crown Up after settling: \u{2212}12.8 s/d · 220° · 0.03 ms"),
        "{h}"
    );
    let one = Take {
        positions: vec!["DU".into()],
        ..take.clone()
    };
    let h = hover(&one, None);
    assert!(
        h.contains("\nThe whole take after settling: \u{2212}12.8 s/d"),
        "{h}"
    );
    // A Positions Test's figures are its mean, said apart.
    let h = hover(&take, Some(2));
    assert!(!h.contains("after settling"), "{h}");
}

/// The row's hover says how many positions a test's figures are the
/// mean of: six only when six were measured.
#[test]
fn a_tests_hover_counts_the_positions_measured() {
    assert!(figures_hover(Some(6), false).contains("Mean of the six positions"));
    assert!(figures_hover(Some(2), false).contains("Mean of the 2 positions measured"));
    assert!(figures_hover(Some(1), false).contains("the one position measured"));
    assert_eq!(
        figures_hover(None, true),
        "\n\nRate, Amplitude and Beat Error are given hour by hour in the take: open it to \
         see them."
    );
    assert_eq!(figures_hover(None, false), "");
}

#[test]
fn a_take_line_says_what_it_measured_with_beat_error_as_a_size() {
    let t = Take {
        name: "2026-10-20 14.32 Dial Up".into(),
        bytes: 1_900_000,
        audio: false,
        incomplete: true,
        started_utc: Some("2026-10-20T21:32:00Z".into()),
        named_start: None,
        duration_s: Some(120.0),
        positions: vec!["DU".into(), "CL".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let reading = Reading {
        position: Some("CL".into()),
        rate_s_per_day: Some(3.5),
        calibrated: true,
        amplitude_deg: Some(281.0),
        beat_error_ms: Some(-0.4),
        beat_error_source: None,
        caveats: Vec::new(),
        watch_heard: true,
    };
    let r = Some(&reading);
    let line = take_line(&t, None, r, Names::Crown);
    assert!(line.starts_with("Dial Up, Crown Left · "), "{line}");
    assert!(
        line.contains("+3.5 s/d · 281° · 0.40 ms · Analysis Only · Incomplete"),
        "{line}"
    );
    // Until the reading is worked out, no figures.
    let line = take_line(&t, None, None, Names::Crown);
    assert!(!line.contains("s/d") && !line.contains('°'), "{line}");
    // A Power Reserve take leads with its run, not its length.
    let r = Take {
        positions: vec!["CL".into()],
        power_reserve: Some(timegrapher_core::power_reserve::Summary {
            run_s: 166_320.0,
            wind_s: 0.0,
            ending: timegrapher_core::power_reserve::Ending::Stopped,
            silent_s: Some(0.0),
            position: "CL".into(),
        }),
        ..t.clone()
    };
    let line = take_line(&r, None, Some(&reading), Names::Crown);
    assert!(
        line.starts_with("Power Reserve 46 h 12 min · Crown Left · Analysis Only"),
        "{line}"
    );
    // Nor does a Positions Test's last window stand for the test.
    let line = take_line(&t, Some(TakeTest::Positions), Some(&reading), Names::Crown);
    assert!(!line.contains("+3.5") && !line.contains("281°"), "{line}");
    assert!(local_minute("2026-10-20T21:32:00Z").is_some_and(|m| m.len() == 16));
    assert_eq!(local_minute("not a time"), None);
}
#[test]
fn positions_take_hover_explains_the_actual_beat_error_mean() {
    use crate::guided::{FullWind, KeptRow, RESULTS_FILE, RESULTS_FORMAT};
    use timegrapher_core::session::BeatErrorSource as S;
    for legacy in [true, false] {
        let dir =
            std::env::temp_dir().join(format!("tg-source-hover-{}-{legacy}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let full = FullWind {
            wind_h: None,
            against: None,
            listened: false,
            engine: crate::guided::engine(),
            full_wind_unread: false,
            format: RESULTS_FORMAT.into(),
            began_utc: String::new(),
            began_unix: 0.0,
            watch: String::new(),
            calibre: String::new(),
            bph: None,
            lift_angle_deg: None,
            settle_s: None,
            measure_s: None,
            positions: [("DU", S::Unlock), ("DD", S::Drop), ("CU", S::Unlock)]
                .into_iter()
                .map(|(p, source)| KeptRow {
                    position: p.into(),
                    rate_s_per_day: Some(1.0),
                    amplitude_deg: Some(270.0),
                    beat_error_ms: Some(0.4),
                    beat_error_source: if legacy { None } else { Some(source) },
                    ses: timegrapher_core::session::FigureSes::NONE,
                    stand_notes: Vec::new(),
                    masked: Vec::new(),
                    correction: None,
                    clock_corrected: None,
                })
                .collect(),
            stops: Vec::new(),
            sphere: None,
        };
        std::fs::write(dir.join(RESULTS_FILE), full.to_json()).unwrap();
        let readings = TakeReadings::default();
        let cx = TakesContext {
            others: &[],
            writable: true,
            keeping: None,
            unsorted: false,
            picked: None,
            also: &[],
            on_show: None,
            held: None,
            writing: &[],
            readings: &readings,
            plans_open: &crate::watches::NO_PLANS_OPEN,
            plans_running: &[],
            reports: &[],
            now_unix: 0.0,
        };
        let take = Take {
            name: "test".into(),
            bytes: 0,
            audio: false,
            incomplete: false,
            started_utc: None,
            named_start: None,
            duration_s: None,
            positions: vec!["DU".into(), "DD".into(), "CU".into()],
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        let hover = take_hover(&take, &cx, &dir, Some(3), None, Names::Crown);
        assert!(hover.contains("Rate and Amplitude: Mean of the 3 positions measured"));
        if legacy {
            assert_eq!(positions_means(&dir).unwrap().1[2], None);
            assert!(
                hover.contains(
                    "No Beat Error average: these readings have no recorded beat-error source."
                ),
                "{hover}"
            );
        } else {
            assert!(
                hover.contains(
                    "Beat Error from the Unlock. The Beat Error figures across positions use only the 2 \
                     positions read from the unlock; Dial Down (DD), read from the drop, \
                     is left out."
                ),
                "{hover}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A Positions take whose readings have no beat error gets no Beat Error
/// lines in its hover, and no blank lines for them (Trevor on #2834).
#[test]
fn positions_take_hover_has_no_beat_error_lines_when_none_was_read() {
    use crate::guided::{FullWind, KeptRow, RESULTS_FILE, RESULTS_FORMAT};
    use timegrapher_core::session::BeatErrorSource as S;
    {
        let dir = std::env::temp_dir().join(format!("tg-no-be-hover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let full = FullWind {
            wind_h: None,
            against: None,
            listened: false,
            engine: crate::guided::engine(),
            full_wind_unread: false,
            format: RESULTS_FORMAT.into(),
            began_utc: String::new(),
            began_unix: 0.0,
            watch: String::new(),
            calibre: String::new(),
            bph: None,
            lift_angle_deg: None,
            settle_s: None,
            measure_s: None,
            positions: [("DU", S::Unlock), ("DD", S::Drop), ("CU", S::Unlock)]
                .into_iter()
                .map(|(p, source)| KeptRow {
                    position: p.into(),
                    rate_s_per_day: Some(1.0),
                    amplitude_deg: Some(270.0),
                    beat_error_ms: None,
                    beat_error_source: Some(source),
                    ses: timegrapher_core::session::FigureSes::NONE,
                    stand_notes: Vec::new(),
                    masked: Vec::new(),
                    correction: None,
                    clock_corrected: None,
                })
                .collect(),
            stops: Vec::new(),
            sphere: None,
        };
        std::fs::write(dir.join(RESULTS_FILE), full.to_json()).unwrap();
        let readings = TakeReadings::default();
        let cx = TakesContext {
            others: &[],
            writable: true,
            keeping: None,
            unsorted: false,
            picked: None,
            also: &[],
            on_show: None,
            held: None,
            writing: &[],
            readings: &readings,
            plans_open: &crate::watches::NO_PLANS_OPEN,
            plans_running: &[],
            reports: &[],
            now_unix: 0.0,
        };
        let take = Take {
            name: "test".into(),
            bytes: 0,
            audio: false,
            incomplete: false,
            started_utc: None,
            named_start: None,
            duration_s: None,
            positions: vec!["DU".into(), "DD".into(), "CU".into()],
            by_position: false,
            complication_test: None,
            at_end: None,
            power_reserve: None,
            wind_h: None,
            notes: None,
            plan_run: None,
            stand_notes: Vec::new(),
            temperature: None,
        };
        let hover = take_hover(&take, &cx, &dir, Some(3), None, Names::Crown);
        assert!(hover.contains("Rate and Amplitude: Mean of the 3 positions measured"));
        assert_eq!(positions_means(&dir).unwrap().1[2], None);
        assert!(!hover.contains("Beat Error"), "{hover}");
        assert!(
            !hover.ends_with('\n') && !hover.contains("\n\n\n"),
            "{hover:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The take the session on the Bench writes, recording or saved, is
/// tagged On Show and its hover says it is on the Bench, as a take opened
/// there is, not only once it is opened (#1981).
#[test]
fn the_take_on_the_bench_is_tagged_on_show_while_its_session_writes_it() {
    let take = Take {
        name: "2026-11-18 19.56".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(60.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let e = WatchEntry {
        dir: "/nowhere/Pepsi".into(),
        watch: timegrapher_core::library::Watch::new("Pepsi"),
        takes: vec![take.clone()],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    let dir = e.take_dir(&take);
    let readings = TakeReadings::default();
    let cx = |on_show, held| TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show,
        held,
        writing: &[],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    for (on_show, held) in [(Some(dir.as_path()), None), (None, Some(dir.as_path()))] {
        let cx = cx(on_show, held);
        assert_eq!(take_tags(&e, &take, &cx), "On Show");
        assert!(
            take_hover(&take, &cx, &dir, None, None, Names::Crown).contains("on show on the Bench")
        );
    }
    let cx = cx(None, None);
    assert_eq!(take_tags(&e, &take, &cx), "");
}

/// A take still being recorded on the Bench is tagged Recording, and its
/// row gives no length, figures or size from its first write: a dim dash,
/// with a hover saying they come once it stops. Stopped, its row is as
/// any other's (Walter, #2027).
#[test]
fn a_take_still_being_recorded_shows_no_first_write_figures() {
    let take = Take {
        name: "2026-11-18 19.56".into(),
        bytes: 1_200_000,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(5.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let e = WatchEntry {
        dir: "/nowhere/Pepsi".into(),
        watch: timegrapher_core::library::Watch::new("Pepsi"),
        takes: vec![take.clone()],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    let dir = e.take_dir(&take);
    let read = Reading {
        rate_s_per_day: Some(5.4),
        ..Default::default()
    };
    let readings = TakeReadings::known([(dir.clone(), TakeReading::Read(Ok(read)))]);
    let cx = |writing| TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: Some(dir.as_path()),
        writing,
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let now = [Recording::on_show(&dir)];
    let rec = cx(&now);
    assert_eq!(take_tags(&e, &take, &rec), "Recording");
    let (cells, dim) = row_cells(&take, &dir, &rec, Names::Crown);
    assert!(dim);
    assert!(cells[1..].iter().all(|c| c == "—"), "{cells:?}");
    let h = take_hover(
        &take,
        &rec,
        &dir,
        None,
        readings.reading(&dir),
        Names::Crown,
    );
    assert!(h.contains("being recorded") && !h.contains("+5.4"), "{h}");
    // Stopped: its row is the take's own again.
    let done = cx(&[]);
    assert_eq!(take_tags(&e, &take, &done), "On Show");
    let (cells, dim) = row_cells(&take, &dir, &done, Names::Crown);
    assert!(!dim);
    assert_eq!((cells[2].as_str(), cells[3].as_str()), ("0:05", "+5.4"));
    // Its row and "+" › Open a Take name its position as the strip does
    // (#3462).
    for (names, at) in [(Names::Crown, "DU"), (Names::HourUp, "CH")] {
        assert_eq!(row_cells(&take, &dir, &done, names).0[1], at);
        let words = take_menu_words(&take, &dir, names);
        assert!(words.ends_with(&format!(" · {at}")), "{words}");
    }
}

/// A watch's size in the list is a dash while the Bench records into
/// one of its takes, as that take's row is: the library holds only the
/// take's first write until it stops. Another watch's, or once it stops,
/// its size (Walter 2 on #2032, #2034).
#[test]
fn a_watchs_size_waits_while_a_take_records_into_it() {
    let take = Take {
        name: "2026-11-19 05.40".into(),
        bytes: 3_900_000,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(5.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let e = WatchEntry {
        dir: "/nowhere/Pepsi".into(),
        watch: timegrapher_core::library::Watch::new("Pepsi"),
        takes: vec![take.clone()],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    let dir = e.take_dir(&take);
    let what = "Show this watch's details and takes.";
    assert_eq!(
        crate::size_wait::size_or_wait(&e.dir, &[Recording::on_show(&dir)], what, || list_size(
            e.bytes()
        )),
        (
            "—".to_string(),
            "Show this watch's details and takes. Its size is given once the take being \
             recorded stops."
                .to_string()
        )
    );
    let other = PathBuf::from("/nowhere/Pepsi 2/takes/2026-11-19 05.40");
    // Two stations recording, the other watch's take first (#3479).
    let both = [Recording::on_show(&other), Recording::on_show(&dir)];
    let size = crate::size_wait::size_or_wait(&e.dir, &both, what, || list_size(e.bytes()));
    assert_eq!(size.0, "—");
    let shown = ("3.9 MB".to_string(), what.to_string());
    assert_eq!(
        crate::size_wait::size_or_wait(&e.dir, &[Recording::on_show(&other)], what, || list_size(
            e.bytes()
        )),
        shown
    );
    assert_eq!(
        crate::size_wait::size_or_wait(&e.dir, &[], what, || list_size(e.bytes())),
        shown
    );
}

/// Open greyed out with no take picked says the real reason: with no
/// takes, that there are none; with takes, to pick one (#2007).
#[test]
fn open_greyed_out_gives_the_real_reason() {
    let mut e = WatchEntry {
        dir: "/nowhere/Unsorted".into(),
        watch: timegrapher_core::library::Watch::new("Unsorted"),
        takes: Vec::new(),
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    assert_eq!(none_picked(&e), NO_TAKES);
    e.takes.push(Take {
        name: "2026-11-19 06.00".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: None,
        positions: Vec::new(),
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    });
    assert_eq!(none_picked(&e), "Pick a take first");
}

/// A Positions Test stopped before any position was measured has no
/// Mean row: its row's figures are the dim dash, not blank cells. One
/// measured, its Mean shows (Walter on #2032, #2007).
#[test]
fn a_positions_test_with_nothing_measured_shows_a_dash() {
    let take = Take {
        name: "2026-11-19 06.10".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(20.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let none = Some((TakeTest::Positions, [None; 3]));
    assert!(dashed(&take, none));
    let cells = take_cells(&take, none, None, Names::Crown);
    assert_eq!(&cells[3..6], ["—", "—", "—"], "{cells:?}");
    let one = Some((TakeTest::Positions, [Some(4.0), Some(280.0), Some(0.3)]));
    assert!(!dashed(&take, one));
    assert!(!take_cells(&take, one, None, Names::Crown)[3..6].contains(&"—".to_string()));
}

/// A Dynamic Poise Test's take, marked by its file, in a folder of its
/// own named for `name`; with its library entry.
fn poise_take(name: &str) -> (PathBuf, Take) {
    let dir = std::env::temp_dir().join(format!("tg-app-poise-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(timegrapher_core::library::POISE_TEST_FILE),
        timegrapher_core::poise_test::Mark::new(None, None, Path::new("")).text(),
    )
    .unwrap();
    let take = Take {
        name: "2026-12-03 04.00".into(),
        bytes: 1_000_000,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(500.0),
        positions: ["9H", "7H30", "6H"].map(String::from).to_vec(),
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    (dir, take)
}

/// The take's row cells, whether they are dim, and its hover, with its
/// Dynamic Poise row at `state`.
fn poise_row(take: &Take, dir: &Path, state: Option<PoiseRow>) -> ([String; 7], bool, String) {
    let mut readings = TakeReadings::default();
    if let Some(s) = state {
        readings.poise_mut().set(dir, s);
    }
    row_of(take, dir, &readings)
}

/// A take's row as `readings` has it: its cells, whether its figures are
/// dim, and its hover.
fn row_of(take: &Take, dir: &Path, readings: &TakeReadings) -> ([String; 7], bool, String) {
    let cx = TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: None,
        writing: &[],
        readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let (cells, dim) = row_cells(take, dir, &cx, Names::Crown);
    (
        cells,
        dim,
        take_hover(take, &cx, dir, None, None, Names::Crown),
    )
}

/// A take read with no figure to give shows the dim dash, never the
/// blank of one still being read, and its hover says why; one with any
/// figure shows it as ever (#3744).
#[test]
fn a_take_read_with_no_figure_shows_a_dash_and_why() {
    use timegrapher_core::measure::{Caveat, NoWatchReason};
    let (dir, take) = poise_take("no-figure");
    std::fs::remove_file(dir.join(timegrapher_core::library::POISE_TEST_FILE)).unwrap();
    let row = |r: TakeReading| row_of(&take, &dir, &TakeReadings::known([(dir.clone(), r)]));
    let silent = |caveats: Vec<Caveat>| {
        TakeReading::Read(Ok(Reading {
            caveats,
            ..Default::default()
        }))
    };
    let scatter = Caveat::NoWatch {
        reason: NoWatchReason::Scatter,
    };
    for (r, why) in [
        (
            silent(vec![scatter, Caveat::SetRateDisagrees { heard: 21_600 }]),
            "none. Heard at 21600 bph, not at the beat rate set.",
        ),
        (silent(vec![scatter]), "none. No regular beat found."),
        (
            TakeReading::Read(Err("no position known".into())),
            "the take couldn't be read: no position known",
        ),
    ] {
        let (cells, dim, hover) = row(r);
        assert_eq!(&cells[3..6], ["—", "—", "—"], "{why}");
        assert!(dim);
        let why = format!("\n\nRate, Amplitude and Beat Error: {why}\n");
        assert!(hover.contains(&why), "{hover}");
    }
    let (cells, dim, _) = row(TakeReading::Reading);
    assert_eq!(
        (&cells[3..6], dim),
        (&["", "", ""].map(String::from)[..], false)
    );
    let (cells, dim, _) = row(TakeReading::Read(Ok(Reading {
        amplitude_deg: Some(270.0),
        watch_heard: true,
        ..Default::default()
    })));
    assert_eq!(
        (&cells[3..6], dim),
        (&["", "270", ""].map(String::from)[..], false)
    );
    let only = |r: Reading| row(TakeReading::Read(Ok(r))).0[3..6].to_vec();
    let error = only(Reading {
        beat_error_ms: Some(0.3),
        watch_heard: true,
        ..Default::default()
    });
    assert_eq!(error, ["", "", "0.30"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A guided test's row and hover stay its own, whatever its take reads as
/// a whole (#3744).
#[test]
fn a_tests_row_takes_no_dash_from_its_whole_reading() {
    let (dir, take) = poise_take("own-figures");
    let row = |r: Option<TakeReading>| {
        let mut readings = TakeReadings::known(r.map(|r| (dir.clone(), r)));
        let figures = [Some(4.0), Some(280.0), None];
        readings
            .poise_mut()
            .set(&dir, poise_read(8, figures).unwrap());
        row_of(&take, &dir, &readings)
    };
    let (cells, dim, _) = row(None);
    let silent = TakeReading::Read(Ok(Reading::default()));
    let (cells_too, dim_too, hover) = row(Some(silent));
    assert_eq!((cells_too, dim_too), (cells, dim));
    assert!(!hover.contains("Beat Error: none."), "{hover}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Dynamic Poise row read, its figures over `n` positions each.
fn poise_read(n: usize, figures: [Option<f64>; 3]) -> Option<PoiseRow> {
    poise_counted([n; 3], figures, &[])
}

/// A Dynamic Poise row read, each figure over its count of positions,
/// with the table's Beat Error `lines`.
fn poise_counted(
    counts: [usize; 3],
    figures: [Option<f64>; 3],
    lines: &[&str],
) -> Option<PoiseRow> {
    poise_averaged(counts, counts, figures, lines)
}

/// [`poise_counted`] with `read` positions reading each figure, more
/// than its Average is over where it has none.
fn poise_averaged(
    counts: [usize; 3],
    read: [usize; 3],
    figures: [Option<f64>; 3],
    lines: &[&str],
) -> Option<PoiseRow> {
    Some(PoiseRow::Read(Ok(
        crate::take_readings::poise_rows::PoiseMeans {
            figures,
            counts,
            read,
            beat_error_lines: lines.iter().map(|l| l.to_string()).collect(),
        },
    )))
}

/// A Dynamic Poise Test's row (#2010): blank, not dim, while its stops
/// are read again or when they couldn't be, its hover saying which; once
/// read, the Average row's figures, never a dash, its hover saying what
/// they are an Average of; and the dim dash when no stop was measured.
#[test]
fn a_dynamic_poise_tests_row_shows_its_average_once_read() {
    let (dir, take) = poise_take("avg");
    let row = |state: Option<PoiseRow>| poise_row(&take, &dir, state);
    for (state, says) in [
        (None, "being read from the take's stops"),
        (Some(PoiseRow::Reading), "being read from the take's stops"),
        (
            Some(PoiseRow::Read(Err("no sound".into()))),
            "the take's stops couldn't be read: no sound",
        ),
    ] {
        let (cells, dim, hover) = row(state);
        assert_eq!(cells[1], "Dynamic Poise Test");
        assert_eq!(&cells[3..6], ["", "", ""], "{cells:?}");
        assert!(!dim);
        assert!(
            hover.contains(&format!("\n\nRate, Amplitude and Beat Error: {says}.")),
            "{hover}"
        );
    }
    let (cells, dim, hover) = row(poise_read(3, [Some(-2.04), Some(271.4), Some(0.314)]));
    assert_eq!(&cells[3..6], ["−2.0", "271", "0.31"], "{cells:?}");
    assert!(!dim);
    assert!(
        hover.contains(
            "Rate, Amplitude and Beat Error: Average of the 3 upright positions measured."
        ),
        "{hover}"
    );
    let (_, _, hover) = row(poise_read(1, [Some(1.0), Some(280.0), Some(0.2)]));
    assert!(
        hover.contains("Error: the one upright position measured."),
        "{hover}"
    );
    let (cells, dim, hover) = row(poise_read(0, [None; 3]));
    assert_eq!(&cells[3..6], ["—", "—", "—"], "{cells:?}");
    assert!(dim);
    assert!(hover.contains("no upright position measured."), "{hover}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Dynamic Poise row whose figures are over different stops says how
/// many each is over (Norm 134, Hugh 117 on #2877): every rate withheld
/// on Auto, one stop with no Beat Error, Beat Error from mixed sources
/// (the chosen source's count, never all), and none averaged.
#[test]
fn a_dynamic_poise_rows_hover_counts_each_figures_stops() {
    let (dir, take) = poise_take("counts");
    let row = |state: Option<PoiseRow>| poise_row(&take, &dir, state);
    // On Auto with every rate withheld (#2253), the Amplitude and Beat
    // Error still show, and the hover counts the positions behind each,
    // with the table's Beat Error lines (Norm 134 on #2877).
    let (cells, dim, hover) = row(poise_counted(
        [0, 5, 5],
        [None, Some(279.45), Some(0.40)],
        &["Beat Error from the unlock."],
    ));
    assert_eq!(&cells[3..6], ["", "279", "0.40"], "{cells:?}");
    assert!(!dim);
    assert!(
        hover.contains(
            "\n\nRate: none of the 5 upright positions measured gives one.\nAmplitude: Average \
             of the 5 upright positions measured.\nBeat Error: Average of the 5 upright \
             positions measured.\n\nBeat Error from the unlock."
        ),
        "{hover}"
    );
    // One stop with no Beat Error (Walter 147, Hugh 117).
    let (cells, _, hover) = row(poise_counted(
        [1, 1, 0],
        [Some(1.0), Some(280.0), None],
        &[],
    ));
    assert_eq!(&cells[3..6], ["+1.0", "280", ""], "{cells:?}");
    assert!(
        hover.ends_with(&format!(
            "\nBeat Error: the one upright position measured doesn't give one.\n\n\
             Click to pick this take, double-click to open it. Right-click for more. {}",
            report::PICK_MORE
        )),
        "{hover}"
    );
    // Three stops from the unlock and two from the drop: the Beat Error
    // is the Average of the three, never of five (Norm 134 on #2877).
    let note = "Beat Error average is over the 3 positions read from the unlock.";
    let (_, _, hover) = row(poise_counted(
        [5, 5, 3],
        [Some(1.0), Some(280.0), Some(0.3)],
        &["Beat Error from the Unlock.", note],
    ));
    assert!(
        hover.contains("\nBeat Error: Average of the 3 upright positions measured.\n\n"),
        "{hover}"
    );
    assert!(!hover.contains("Rate, Amplitude and Beat Error"), "{hover}");
    // One from each: no Beat Error average, so no count claiming one;
    // the table's line says why.
    let why = "No Beat Error average: only 9H is read from the unlock.";
    let (cells, _, hover) = row(poise_averaged(
        [2, 2, 0],
        [2, 2, 2],
        [Some(1.0), Some(280.0), None],
        &[why],
    ));
    assert_eq!(cells[5], "", "{cells:?}");
    assert!(
        hover.contains(&format!(
            "Rate: Average of the 2 upright positions measured.\nAmplitude: Average of the 2 \
             upright positions measured.\nBeat Error: no Average of the 2 upright positions \
             measured.\n\n{why}"
        )),
        "{hover}"
    );
    // Two stops, rate and amplitude withheld, Beat Error one from each
    // source: no figure has an Average, but the stops read a Beat Error,
    // so the hover splits and never says nothing was measured (Vernon
    // 176 on #2877).
    let why = "No Beat Error average: only 9H is read from the unlock.";
    let (cells, dim, hover) = row(poise_averaged([0; 3], [0, 0, 2], [None; 3], &[why]));
    assert_eq!(&cells[3..6], ["—", "—", "—"], "{cells:?}");
    assert!(dim);
    assert!(
        hover.contains(&format!(
            "\n\nRate: none of the 2 upright positions measured gives one.\nAmplitude: none of \
             the 2 upright positions measured gives one.\nBeat Error: no Average of the 2 \
             upright positions measured.\n\n{why}"
        )),
        "{hover}"
    );
    assert!(!hover.contains("Rate, Amplitude and Beat Error"), "{hover}");
    // One stop that reads a Beat Error: a mean of one is no Average
    // (Walter 147's one-stop take).
    let (cells, _, hover) = row(poise_averaged(
        [1, 1, 0],
        [1, 1, 1],
        [Some(1.0), Some(280.0), None],
        &[],
    ));
    assert_eq!(cells[5], "", "{cells:?}");
    assert!(
        hover.contains(
            "Rate: the one upright position measured.\nAmplitude: the one upright position \
             measured.\nBeat Error: no Average of the one upright position measured."
        ),
        "{hover}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The menu of `take` in a fresh window after a click on its item
/// `press`, or resting on it: what it does, and its texts.
pub(crate) fn menu_after(
    e: &WatchEntry,
    cx: &TakesContext,
    item: &str,
    press: bool,
) -> (Option<TakeAction>, Vec<String>) {
    drawn_after(|ui| take_menu(ui, e, &e.takes[0], cx), item, press)
}

/// [`menu_after`] with any menu, as `draw` draws it.
pub(crate) fn drawn_after(
    mut draw: impl FnMut(&mut egui::Ui) -> Option<TakeAction>,
    item: &str,
    press: bool,
) -> (Option<TakeAction>, Vec<String>) {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    let mut act = None;
    let mut time = 0.0;
    let mut frame = |events: Vec<egui::Event>| {
        time += 0.5;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                act = draw(ui).or(act.take());
            });
        });
        (out.shapes.into_iter())
            .filter_map(|c| match c.shape {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.rect.translate(s.pos.to_vec2()).center(),
                )),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    frame(Vec::new());
    let at = (frame(Vec::new()).into_iter())
        .find(|t| t.0 == item)
        .unwrap()
        .1;
    frame(vec![egui::Event::PointerMoved(at)]);
    // A help bubble is measured in its first frame, and placed in its next.
    frame(Vec::new());
    for pressed in [true, false] {
        frame(match press {
            true => vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            }],
            false => Vec::new(),
        });
    }
    let texts = frame(Vec::new()).into_iter().map(|t| t.0).collect();
    (act, texts)
}

/// A watch with one take, its sound kept.
fn one_take() -> WatchEntry {
    let take = Take {
        name: "2026-12-22 08.00".into(),
        bytes: 1_200_000,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(5.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    WatchEntry {
        dir: "/nowhere/Pepsi".into(),
        watch: timegrapher_core::library::Watch::new("Pepsi"),
        takes: vec![take],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    }
}

/// Save Watch Report… is offered on a take, a Positions Test's or not; on one
/// being recorded it is greyed out and says why (#1866).
#[test]
fn a_watch_report_is_offered_on_a_take() {
    const ITEM: &str = "Save Watch Report…";
    let base = std::env::temp_dir().join(format!("tg-menu-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut e = one_take();
    e.dir = base.clone();
    let dir = e.take_dir(&e.takes[0]);
    std::fs::create_dir_all(&dir).unwrap();
    let readings = TakeReadings::default();
    let now = [Recording::on_show(&dir)];
    let names = ["Summary".to_string()];
    let cx = |recording: bool| TakesContext {
        others: &[],
        writable: false,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: recording.then_some(dir.as_path()),
        writing: &now[..usize::from(recording)],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &names,
        now_unix: 0.0,
    };
    let offered = || menu_after(&e, &cx(false), ITEM, true).0;
    let report = Some(TakeAction::Report(dir.clone().into(), "Summary".into()));
    assert_eq!(offered(), report);
    let results = timegrapher_core::library::POSITIONS_TEST_FILE;
    std::fs::write(dir.join(results), "{}").unwrap();
    let (_, texts) = menu_after(&e, &cx(true), ITEM, false);
    let why = crate::take_note::RECORDING;
    assert!(texts.iter().any(|t| t == why), "{texts:?}");
    assert_eq!(menu_after(&e, &cx(true), ITEM, true).0, None);
    let act = offered();
    let _ = std::fs::remove_dir_all(&base);
    assert_eq!(act, report);
}

/// "Save Watch Report" stays on one line, its arrow after it, in a menu
/// first opened while the take's sound was being removed, with no list of
/// reports, and narrower for it.
#[test]
fn the_list_of_reports_stays_on_one_line_in_a_menu_opened_before() {
    let base = std::env::temp_dir().join(format!("tg-menu-line-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut e = one_take();
    e.dir = base.clone();
    let dir = e.take_dir(&e.takes[0]);
    std::fs::create_dir_all(&dir).unwrap();
    let readings = TakeReadings::default();
    let names = ["Summary", "Standard"].map(String::from);
    let cx = |removing: bool| TakesContext {
        others: &[],
        writable: true,
        keeping: removing.then_some((dir.as_path(), 0.5)),
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: None,
        writing: &[],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &names,
        now_unix: 0.0,
    };
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    // The texts after a click at `at`: each with its place and lines.
    let removing = std::cell::Cell::new(true);
    let click = |at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let moved = egui::Event::PointerMoved(at);
        let mut texts = Vec::new();
        for events in [
            vec![moved],
            vec![button(true)],
            vec![button(false)],
            vec![],
            vec![],
        ] {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.menu_button("More", |ui| {
                        take_menu(ui, &e, &e.takes[0], &cx(removing.get()))
                    });
                });
            });
            let shapes = out.shapes.into_iter().map(|c| c.shape);
            let found = shapes.filter_map(|s| match s {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.rect.translate(s.pos.to_vec2()),
                    s.galley.rows.len(),
                )),
                _ => None,
            });
            texts = found.collect::<Vec<_>>();
        }
        texts
    };
    let away = egui::pos2(900.0, 700.0);
    let more = click(away)[0].1.center();
    let first = click(more);
    assert!(
        first.iter().any(|t| t.0 == "Save Watch Report…"),
        "{first:?}"
    );
    click(away);
    removing.set(false);
    let then = click(more);
    let _ = std::fs::remove_dir_all(&base);
    let at = then.iter().position(|t| t.0 == "Save Watch Report");
    let (_, words, lines) = &then[at.unwrap_or_else(|| panic!("{then:?}"))];
    assert_eq!(*lines, 1, "{then:?}");
    let arrow = (then.iter())
        .find(|t| t.0 == egui::containers::menu::SubMenuButton::RIGHT_ARROW)
        .unwrap_or_else(|| panic!("{then:?}"));
    assert!(words.right() <= arrow.1.left(), "{then:?}");
}

/// With two reports or more the item is a list of their names, in the order
/// of their cards, and the one picked is the one made (#1866).
#[test]
fn several_reports_are_a_list_in_the_menu() {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let names = ["Summary", "Full", "Owner's Copy"].map(String::from);
    let mut picked = None;
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                picked = report::report_item(ui, &names, None).or(picked.take());
            });
        });
        let texts = out.shapes.into_iter().filter_map(|c| match c.shape {
            egui::Shape::Text(s) => {
                let at = s.galley.rect.translate(s.pos.to_vec2()).center();
                Some((s.galley.text().to_string(), at))
            }
            _ => None,
        });
        texts.collect::<Vec<_>>()
    };
    let mut click = |at: egui::Pos2| {
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![press(true)]);
        frame(vec![press(false)]);
        frame(Vec::new())
    };
    let shut = click(egui::pos2(900.0, 700.0));
    assert_eq!(shut.len(), 1, "{shut:?}");
    let open = click(shut[0].1);
    let at = |name: &str| open.iter().position(|t| t.0 == name).expect(name);
    assert!(at("Summary") < at("Full") && at("Full") < at("Owner's Copy"));
    click(open[at("Full")].1);
    assert_eq!(picked.as_deref(), Some("Full"));
}

/// The menu of the take the Bench is recording into greys out Keep
/// Analysis Only, Move To and Delete, saying to press Stop
/// first, so nobody confirms what is then refused; stopped, each works
/// (#2870).
#[test]
fn the_take_being_recorded_offers_no_change_that_is_then_refused() {
    let e = one_take();
    let dir = e.take_dir(&e.takes[0]);
    let readings = TakeReadings::default();
    let others = [("id".to_string(), "Reverso".to_string())];
    let now = [Recording::on_show(&dir)];
    let cx = |recording: bool| TakesContext {
        others: &others,
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: recording.then_some(dir.as_path()),
        writing: &now[..usize::from(recording)],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let (recording, stopped) = (cx(true), cx(false));
    let has = |texts: &[String], t: &str| texts.iter().any(|x| x == t);
    for item in ["Keep Analysis Only…", "Move To", "Delete…"] {
        let (act, texts) = menu_after(&e, &recording, item, true);
        assert_eq!(act, None, "{item}");
        assert!(!has(&texts, "Reverso"), "{item}: {texts:?}");
        let (_, texts) = menu_after(&e, &recording, item, false);
        assert!(
            has(&texts, crate::take_note::RECORDING),
            "{item}: {texts:?}"
        );
    }
    // Its note can be written as it records (#4832).
    let (act, _) = menu_after(&e, &recording, "Note…", true);
    assert_eq!(act, Some(TakeAction::Note(dir.clone())));
    let locked = TakesContext {
        writable: false,
        ..cx(false)
    };
    let (act, _) = menu_after(&e, &locked, "Note…", true);
    assert_eq!(act, None);
    let (_, texts) = menu_after(&e, &locked, "Note…", false);
    assert!(has(&texts, ONLY_READS), "{texts:?}");
    let (act, _) = menu_after(&e, &stopped, "Keep Analysis Only…", true);
    assert_eq!(act, Some(TakeAction::KeepAnalysis(dir.clone())));
    let (act, _) = menu_after(&e, &stopped, "Delete…", true);
    assert_eq!(act, Some(TakeAction::Delete(dir.clone())));
    let (_, texts) = menu_after(&e, &stopped, "Move To", true);
    assert!(has(&texts, "Reverso"), "{texts:?}");
    // Recorded on another station, its row says Recording as well (#3479),
    // but the menu stays live: the status bar names the station to stop
    // (Hugh 211 on #3441).
    let there = [Recording {
        station: Some("Station 2".into()),
        ..Recording::on_show(&dir)
    }];
    let elsewhere = TakesContext {
        held: None,
        writing: &there,
        ..cx(true)
    };
    assert_eq!(take_tags(&e, &e.takes[0], &elsewhere), "Recording");
    let (cells, dim) = row_cells(&e.takes[0], &dir, &elsewhere, Names::Crown);
    assert!(dim && cells[1..].iter().all(|c| c == "—"), "{cells:?}");
    for (cx, place) in [(&elsewhere, "Station 2"), (&recording, "the Bench")] {
        assert_eq!(
            take_hover(&e.takes[0], cx, &dir, None, None, Names::Crown),
            format!(
                "This take is being recorded on {place}. Its positions, length, figures and size \
                 are given here once it stops. Right-click for more."
            )
        );
    }
    let (act, _) = menu_after(&e, &elsewhere, "Delete…", true);
    assert_eq!(act, Some(TakeAction::Delete(dir.clone())));
    // With no other watch it can still go to Unsorted Takes (#3506), so the
    // hover says to press Stop.
    let alone = TakesContext {
        others: &[],
        ..cx(true)
    };
    let (_, texts) = menu_after(&e, &alone, "Move To", false);
    assert!(has(&texts, crate::take_note::RECORDING), "{texts:?}");
    // In Unsorted Takes with nowhere to move it, Stop wouldn't help, so the
    // hover doesn't say to press it.
    let nowhere = TakesContext {
        unsorted: true,
        ..alone
    };
    let (_, texts) = menu_after(&e, &nowhere, "File Under a Watch", false);
    assert!(
        has(&texts, "There is no watch yet: New Watch… adds one"),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|t| t.contains("Stop")), "{texts:?}");
}

/// A take's menu opens it while it is recorded, which shows the tab that
/// has it, and not while its sound is being removed (#4685).
#[test]
fn a_takes_menu_opens_it_unless_its_sound_is_being_removed() {
    let e = one_take();
    let dir = e.take_dir(&e.takes[0]);
    let readings = TakeReadings::default();
    let now = [Recording::on_show(&dir)];
    let recording = TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: Some(&dir),
        writing: &now,
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let (act, _) = menu_after(&e, &recording, "Open", true);
    assert_eq!(act, Some(TakeAction::Open(dir.clone())));
    let removing = TakesContext {
        keeping: Some((&dir, 0.5)),
        held: None,
        writing: &[],
        ..recording
    };
    let (act, _) = menu_after(&e, &removing, "Open", true);
    assert_eq!(act, None);
}

/// The hover's figures lines for a Positions Test of `read`, positions
/// measured in `order`, each with a rate and with an amplitude or not, and
/// its row's mean rate; `mine`, a test of My List's `order`.
fn positions_hover(
    name: &str,
    order: &[&str],
    mine: bool,
    read: &[(bool, bool)],
) -> (String, Option<f64>) {
    use crate::guided::{FullWind, KeptRow, RESULTS_FILE, RESULTS_FORMAT};
    use timegrapher_core::session;
    // A folder each, as the results are read again only when changed.
    let (dir, take) = poise_take(&format!("positions-{name}"));
    let _ = std::fs::remove_file(dir.join(timegrapher_core::library::POISE_TEST_FILE));
    let full = FullWind {
        format: RESULTS_FORMAT.into(),
        began_utc: String::new(),
        began_unix: 0.0,
        watch: String::new(),
        calibre: String::new(),
        bph: None,
        lift_angle_deg: None,
        settle_s: None,
        measure_s: None,
        positions: (order.iter().zip(read))
            .enumerate()
            .map(|(k, (p, &(rate, amp)))| KeptRow {
                position: p.to_string(),
                rate_s_per_day: rate.then_some(k as f64),
                amplitude_deg: amp.then_some(270.0),
                beat_error_ms: None,
                beat_error_source: None,
                ses: session::FigureSes::NONE,
                stand_notes: Vec::new(),
                masked: Vec::new(),
                correction: None,
                clock_corrected: None,
            })
            .collect(),
        wind_h: None,
        against: None,
        listened: false,
        engine: crate::guided::engine(),
        full_wind_unread: false,
        stops: (order.iter().filter(|_| mine))
            .map(|p| session::Position::parse(p).unwrap().into())
            .collect(),
        sphere: None,
    };
    std::fs::write(dir.join(RESULTS_FILE), full.to_json()).unwrap();
    let (count, means) = positions_means(&dir).unwrap();
    assert_eq!(count, read.len(), "the positions measured");
    let readings = TakeReadings::default();
    let cx = TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: None,
        writing: &[],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let text = take_hover(&take, &cx, &dir, Some(count), None, Names::Crown);
    let lines: Vec<&str> = (text.lines())
        .filter(|l| l.starts_with("Rate") || l.starts_with("Amplitude"))
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    (lines.join("\n"), means[0])
}

/// A Positions Test whose take is read at another lift angle or beat rate
/// now shows its results read again, never those it kept: blank while
/// they are read, or where they can't be, its hover saying which (#3691).
#[test]
fn a_positions_test_read_again_never_shows_what_it_kept() {
    use crate::guided::{FullWind, KeptRow, RESULTS_FILE, RESULTS_FORMAT};
    let (dir, take) = poise_take("positions-again");
    let _ = std::fs::remove_file(dir.join(timegrapher_core::library::POISE_TEST_FILE));
    let row = |position: &str, amplitude| KeptRow {
        position: position.into(),
        rate_s_per_day: Some(4.0),
        amplitude_deg: Some(amplitude),
        ..Default::default()
    };
    let results = |amplitude| {
        serde_json::from_value::<FullWind>(serde_json::json!({
            "format": RESULTS_FORMAT, "began_utc": "", "began_unix": 0.0, "watch": "",
            "calibre": "", "positions": [row("DU", amplitude), row("DD", amplitude)],
        }))
        .unwrap()
    };
    std::fs::write(dir.join(RESULTS_FILE), results(239.0).to_json()).unwrap();
    let again = crate::watches::test_summary(&results(275.0));
    let shown = |state| {
        let (cells, _, hover) = poise_row(&take, &dir, state);
        let figures = hover.split_once("Rate").map_or("", |(_, f)| f);
        let figures = figures.split("\n\n").next().unwrap_or_default().to_string();
        (cells[1].clone(), cells[4].clone(), figures)
    };
    let mean = " and Amplitude: Mean of the 2 positions measured.";
    let row = |amplitude: &str, hover: &str| {
        (
            "Positions Test".to_string(),
            amplitude.to_string(),
            hover.to_string(),
        )
    };
    let kept = shown(None);
    let read = shown(Some(PoiseRow::Positions(again)));
    let reading = shown(Some(PoiseRow::Reading));
    let failed = shown(Some(PoiseRow::Read(Err("no sound".into()))));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(kept, row("239", mean));
    assert_eq!(read, row("275", mean));
    let why = ", Amplitude and Beat Error: being read from the take's sound.";
    assert_eq!(reading, row("", why));
    let why = ", Amplitude and Beat Error: the take couldn't be read: no sound";
    assert_eq!(failed, row("", why));
}

/// A Positions Test's hover counts the positions its mean is over, as its
/// table does: one measured but with no reading is in no mean (#2922).
#[test]
fn a_positions_tests_hover_counts_the_positions_with_a_reading() {
    let six = ["DU", "DD", "CU", "CR", "CD", "CL"];
    let hover =
        |i: usize, read: &[(bool, bool)]| positions_hover(&format!("six-{i}"), &six, false, read);
    let (yes, no) = ((true, true), (false, false));
    let all = "Rate and Amplitude: Mean of the six positions.";
    assert_eq!(hover(0, &[yes; 6]), (all.into(), Some(2.5)));
    // Dial Down gave no reading: the mean is of 0, 2, 3, 4 and 5.
    let (text, rate) = hover(1, &[yes, no, yes, yes, yes, yes]);
    assert_eq!(
        text,
        "Rate and Amplitude: the mean of 5 of the 6 positions measured."
    );
    assert_eq!(rate, Some(2.8));
    let rates = |i, read: &[(bool, bool)]| hover(i, read).0;
    assert_eq!(
        rates(2, &[yes, (false, true), yes]),
        "Rate: the mean of 2 of the 3 positions measured.\nAmplitude: the mean of the 3 positions \
         measured."
    );
    assert_eq!(
        rates(3, &[yes, no, (true, false)]),
        "Rate: the mean of 2 of the 3 positions measured.\nAmplitude: from 1 of the 3 positions \
         measured."
    );
    assert_eq!(
        rates(4, &[no, no]),
        "Rate: none of the 2 positions measured gives one.\nAmplitude: none of the 2 positions \
         measured gives one."
    );
    assert_eq!(
        rates(5, &[(true, false)]),
        "Rate: from the one position measured.\nAmplitude: the one position measured gives none."
    );
}

/// Core gives a list other than the six, here with a 45° stop, no mean of
/// one reading: the row has no figure, and the hover says there is no mean
/// (Vernon 411 on #3590).
#[test]
fn a_test_of_my_lists_hover_gives_no_mean_of_one_reading() {
    let mine = |i: usize, read: &[(bool, bool)]| {
        positions_hover(&format!("mine-{i}"), &["DU", "1H30", "DD"], true, read)
    };
    let (yes, no) = ((true, true), (false, false));
    let amp = (false, true);
    assert_eq!(
        mine(0, &[yes, amp, amp]),
        (
            "Rate: only 1 of the 3 positions measured gives one, too few for a mean.\nAmplitude: \
             the mean of the 3 positions measured."
                .into(),
            None
        )
    );
    assert_eq!(
        mine(1, &[yes, no, yes]),
        (
            "Rate and Amplitude: the mean of 2 of the 3 positions measured.".into(),
            Some(1.0)
        )
    );
    assert_eq!(
        mine(2, &[yes]),
        (
            "Rate and Amplitude: one position measured is too few for a mean.".into(),
            None
        )
    );
}

/// A take a stand turned through positions says its figures are given by
/// position too, and names those it measured (Hugh 211 on #3593).
#[test]
fn a_turned_takes_hover_says_its_figures_are_by_position_too() {
    let take = Take {
        name: "test".into(),
        bytes: 1_900_000,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(111.0),
        positions: vec!["DU".into(), "DD".into()],
        by_position: true,
        complication_test: None,
        at_end: None,
        power_reserve: Some(timegrapher_core::power_reserve::Summary {
            run_s: 110.0,
            wind_s: 0.0,
            ending: timegrapher_core::power_reserve::Ending::Stopped,
            silent_s: Some(0.0),
            position: "DU DD CU".into(),
        }),
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let readings = TakeReadings::default();
    let cx = TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: None,
        writing: &[],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let h = take_hover(
        &take,
        &cx,
        &PathBuf::from("watch/test"),
        None,
        None,
        Names::Crown,
    );
    assert!(
        h.starts_with("Power Reserve 1 min 50 s · Dial Up, Dial Down\n"),
        "{h}"
    );
    assert!(
        h.contains(
            "\n\nRate, Amplitude and Beat Error are given hour by hour, and by position, in \
             the take: open it to see them.\n\n"
        ),
        "{h}"
    );
}

/// A take whose Power Reserve results can't be read: Power Reserve, its
/// length and dashes in its row, though a reading of its whole sound is
/// kept, and its hover says why (Walter 299 on #3752).
#[test]
fn a_run_that_cant_be_read_has_dashes_and_its_hover_says_why() {
    let dir = std::env::temp_dir().join(format!("tg-hover-refused-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(timegrapher_core::power_reserve::FILE), "{").unwrap();
    let take = Take {
        name: "2026-12-23 10.00 Power Reserve".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(140.0),
        positions: Vec::new(),
        by_position: true,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let read = Reading {
        position: Some("DU".into()),
        rate_s_per_day: Some(41.8),
        calibrated: false,
        amplitude_deg: Some(221.0),
        beat_error_ms: Some(0.4),
        beat_error_source: None,
        caveats: Vec::new(),
        watch_heard: true,
    };
    let cells = take_cells(&take, None, Some(&read), Names::Crown);
    assert_eq!(cells[1..6], ["Power Reserve", "2:20", "—", "—", "—"]);
    assert!(!TakeReadings::read_for(&take, &dir), "never read as one");
    let readings = TakeReadings::default();
    let cx = TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: None,
        writing: &[],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let hover = take_hover(&take, &cx, &dir, None, Some(&read), Names::Crown);
    assert!(
        hover.contains("This take's Power Reserve results can't be read: "),
        "{hover}"
    );
    assert!(!hover.contains("41.8"), "{hover}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take's hover names its positions in the Position Names chosen: its
/// facts' list and what its figures are of, as the Position column does;
/// a Dynamic Poise's stops stay the hour at the top (#3858).
#[test]
fn a_takes_hover_names_positions_as_chosen() {
    let take = Take {
        name: "test".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: None,
        positions: vec!["DU".into(), "CD".into()],
        by_position: false,
        complication_test: None,
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    let dir = PathBuf::from("watch/test");
    let readings = TakeReadings::default();
    let cx = TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: None,
        writing: &[],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let read = Reading {
        rate_s_per_day: Some(3.5),
        position: Some("CD".into()),
        ..Default::default()
    };
    for (names, down) in [
        (Names::Crown, "Crown Down"),
        (Names::Pendant, "Pendant Down"),
        (Names::HourUp, "9 Up"),
    ] {
        let hover = take_hover(&take, &cx, &dir, None, Some(&read), names);
        let list = format!("Dial Up, {down}");
        assert!(hover.contains(&list), "{list}: {hover}");
        let of = format!("All of {down} after settling: ");
        assert!(hover.contains(&of), "{of}: {hover}");
        let poise = take_line(&take, Some(TakeTest::Poise), None, names);
        assert!(poise.contains("CH, 9H"), "{poise}");
    }
    // The table's row hands on the names the window is set to.
    let e = WatchEntry {
        dir: "watch".into(),
        watch: timegrapher_core::library::Watch::new("Pepsi"),
        takes: vec![take],
        photos: Vec::new(),
        plan_runs: Vec::new(),
    };
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    crate::app::position::set_names(&ctx, Names::Pendant);
    let mut drawn = Vec::new();
    let mut at = egui::Pos2::ZERO;
    for time in 0..6 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 800.0),
            )),
            time: Some(f64::from(time)),
            events: vec![egui::Event::PointerMoved(at)],
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| takes_table(ui, &e, &cx));
        });
        drawn = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
                _ => None,
            })
            .collect::<Vec<_>>();
        at = drawn.iter().find(|t| t.0 == "DU, PD").map_or(at, |t| t.1);
    }
    let listed = drawn.iter().any(|t| t.0.contains("Dial Up, Pendant Down"));
    assert!(listed, "{drawn:?}");
}

/// A Complication Test's take names its test, with dashes for its
/// figures: never its Off and On stretches read as one (#3652). Its hover
/// says where they are, or that a test stopped early has none, and its row
/// waits for no reading.
#[test]
fn a_complication_tests_row_names_the_test_with_no_averaged_figures() {
    let dir = PathBuf::from("watch/complication");
    let mut take = Take {
        name: "2026-12-23 11.00 Dial Up".into(),
        bytes: 0,
        audio: true,
        incomplete: false,
        started_utc: None,
        named_start: None,
        duration_s: Some(180.0),
        positions: vec!["DU".into()],
        by_position: false,
        complication_test: Some(timegrapher_core::complication::Saved::Whole),
        at_end: None,
        power_reserve: None,
        wind_h: None,
        notes: None,
        plan_run: None,
        stand_notes: Vec::new(),
        temperature: None,
    };
    assert!(!TakeReadings::read_for(&take, &dir), "never read as one");
    let readings = TakeReadings::default();
    let cx = TakesContext {
        others: &[],
        writable: true,
        keeping: None,
        unsorted: false,
        picked: None,
        also: &[],
        on_show: None,
        held: None,
        writing: &[],
        readings: &readings,
        plans_open: &crate::watches::NO_PLANS_OPEN,
        plans_running: &[],
        reports: &[],
        now_unix: 0.0,
    };
    let (cells, dim) = row_cells(&take, &dir, &cx, Names::Crown);
    assert_eq!(cells[1..6], ["Complication Test", "3:00", "—", "—", "—"]);
    assert!(dim, "the dashes are dim, as a Power Reserve Test's");
    assert!(take_menu_words(&take, &dir, Names::Crown).ends_with(" · Complication Test"));
    let hover = take_hover(&take, &cx, &dir, None, None, Names::Crown);
    assert!(
        hover.starts_with("Complication Test · Dial Up · 3:00\n"),
        "{hover}"
    );
    assert!(
        hover.contains(
            "\n\nRate, Amplitude and Beat Error are given with the complication off and on in \
             the take: open it to see them."
        ),
        "{hover}"
    );

    take.complication_test = Some(timegrapher_core::complication::Saved::Part);
    assert!(!TakeReadings::read_for(&take, &dir), "nor a part of one");
    let (cells, dim) = row_cells(&take, &dir, &cx, Names::Crown);
    assert_eq!(cells[1..6], ["Complication Test", "3:00", "—", "—", "—"]);
    assert!(dim);
    let hover = take_hover(&take, &cx, &dir, None, None, Names::Crown);
    assert!(
        hover.contains("\n\nThe test was stopped before all three"),
        "{hover}"
    );
    assert!(!hover.contains("open it to see them"), "{hover}");
}

/// The line for a folder that can't be read says why in its hover, and a
/// click on its words or its mark gives the folder to show (#4038).
#[test]
fn the_line_for_an_unread_folder_says_why_and_gives_the_folder() {
    let unread = [Unread {
        dir: PathBuf::from("Data/Alpha"),
        name: "Alpha".into(),
        why: "Data/Alpha/watch.toml: no name\n".into(),
    }];
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut picked = None;
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                picked = unread_lines(ui, &unread);
            });
        });
        (picked, format!("{:?}", out.shapes))
    };
    assert_eq!(frame(vec![]).0, None);
    // On its mark, and on its words.
    for x in [15.0, 60.0] {
        let pos = egui::pos2(x, 19.0);
        // Off the line first: a click hides its hover until then.
        for at in [egui::pos2(500.0, 500.0), pos] {
            frame(vec![egui::Event::PointerMoved(at)]);
        }
        for _ in 0..3 {
            frame(vec![]);
        }
        let (_, hover) = frame(vec![]);
        assert!(hover.contains("no name"), "{hover}");
        assert!(hover.contains("Click to show its folder."), "{hover}");
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![press(true)]);
        let (picked, _) = frame(vec![press(false)]);
        assert_eq!(picked, Some(PathBuf::from("Data/Alpha")), "at {x}");
    }
}

/// Open and a double click do nothing while the take's sound is being
/// removed (Vernon 425 on #4704).
#[test]
fn open_and_a_double_click_wait_while_a_takes_sound_is_removed() {
    let e = one_take();
    let dir = e.take_dir(&e.takes[0]);
    let readings = TakeReadings::default();
    for removing in [false, true] {
        let cx = TakesContext {
            others: &[],
            writable: true,
            keeping: removing.then_some((dir.as_path(), 0.5)),
            unsorted: false,
            picked: Some(&dir),
            also: &[],
            on_show: None,
            held: None,
            writing: &[],
            readings: &readings,
            plans_open: &crate::watches::NO_PLANS_OPEN,
            plans_running: &[],
            reports: &[],
            now_unix: 0.0,
        };
        for (what, clicks) in [("Open", 1), ("DU", 2)] {
            let ctx = egui::Context::default();
            theme::install(&ctx);
            let (mut opened, mut time) = (false, 0.0);
            let mut frame = |events: Vec<egui::Event>| {
                time += 0.05;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1600.0, 800.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let a = ui.horizontal(|ui| takes_buttons(ui, &e, &cx)).inner;
                        let b = takes_table(ui, &e, &cx);
                        opened |= matches!(a.or(b), Some(TakeAction::Open(_)));
                    });
                });
                (out.shapes.into_iter())
                    .filter_map(|c| match c.shape {
                        egui::Shape::Text(s) => Some((
                            s.galley.text().to_string(),
                            s.galley.rect.translate(s.pos.to_vec2()).center(),
                        )),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            frame(Vec::new());
            let texts = frame(Vec::new());
            let at = (texts.iter().find(|t| t.0.starts_with(what)))
                .unwrap_or_else(|| panic!("{what}: {texts:?}"))
                .1;
            frame(vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false].repeat(clicks) {
                frame(vec![egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }]);
            }
            assert_eq!(opened, !removing, "{what}, removing {removing}");
        }
    }
}
