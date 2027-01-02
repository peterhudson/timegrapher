//! A take holding a reading a motorised stand flagged says so in the
//! Takes list without a hover: its row's tags, a closed plan run's, and
//! a Dynamic Poise take's hover (#3053, Hugh 186).

use super::*;
use timegrapher_core::plan::takes::PlanGroup;
use timegrapher_core::plan::{Plan, PlanLink, Run, Step, Wind};
use timegrapher_core::stand::note::{Fault, StandNote};

const NOTE: &str = "Dial Down (DD): the stand moved 2.5° while this position was measured, \
                    more than the 1° a reading allows.";

/// A take kept as its analysis alone, its notes `notes`.
fn take(name: &str, stand_notes: Vec<StandNote>) -> Take {
    Take {
        name: name.into(),
        bytes: 0,
        audio: false,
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
        stand_notes,
        temperature: None,
    }
}

fn entry(takes: Vec<Take>, plan_runs: Vec<Run>) -> WatchEntry {
    WatchEntry {
        dir: "/nowhere/Pepsi".into(),
        watch: timegrapher_core::library::Watch::new("Pepsi"),
        takes,
        photos: Vec::new(),
        plan_runs,
    }
}

fn cx(readings: &TakeReadings) -> TakesContext<'_> {
    TakesContext {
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
    }
}

/// A take whose session file kept a stand's note is tagged Stand Fault
/// before its other tags, the whole string (Hugh 186); the same take with none has
/// no such tag.
#[test]
fn a_take_with_a_flagged_reading_is_tagged_stand_fault() {
    let readings = TakeReadings::default();
    let t = take("flagged", vec![NOTE.into()]);
    let e = entry(vec![t.clone()], Vec::new());
    assert_eq!(
        take_tags(&e, &t, &cx(&readings)),
        "Stand Fault · Analysis Only"
    );
    let clean = take("clean", Vec::new());
    let e = entry(vec![clean.clone()], Vec::new());
    assert_eq!(take_tags(&e, &clean, &cx(&readings)), "Analysis Only");
}

/// A Dynamic Poise take's hover gives the stand's notes its take kept,
/// after its Beat Error lines; one with none gives none.
#[test]
fn a_flagged_dynamic_poise_takes_hover_gives_the_note() {
    let base = std::env::temp_dir().join(format!("otg-stand-poise-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let e = entry(
        vec![
            take("flagged", vec![NOTE.into()]),
            take("clean", Vec::new()),
        ],
        Vec::new(),
    );
    let e = WatchEntry {
        dir: base.clone(),
        ..e
    };
    let readings = TakeReadings::default();
    let hover = |t: &Take| {
        let dir = e.take_dir(t);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(timegrapher_core::library::POISE_TEST_FILE), "{}").unwrap();
        take_hover(t, &cx(&readings), &dir, None, None, Names::Crown)
    };
    let h = hover(&e.takes[0]);
    assert!(h.contains(&format!("\n\n{NOTE}")), "{h}");
    assert!(!hover(&e.takes[1]).contains("the stand moved"));
    let _ = std::fs::remove_dir_all(&base);
}

/// A closed plan run's row hides its takes, so one flagged take tags
/// the run Stand Fault; with none flagged, it has no such tag.
#[test]
fn a_closed_plan_run_with_a_flagged_take_is_tagged() {
    let plan = Plan {
        name: "Check".into(),
        steps: vec![Step::positions_test(Wind::FullWind)],
    };
    let run = Run::new(
        "0123456789abcdef".into(),
        "Pepsi",
        &plan,
        "2026-12-13T10:00:00.000Z",
        None,
    )
    .unwrap();
    let linked = |notes: Vec<StandNote>| Take {
        plan_run: Some(PlanLink {
            run: "0123456789abcdef".into(),
            step: 0,
        }),
        ..take("step", notes)
    };
    let readings = TakeReadings::default();
    let g = PlanGroup {
        run: 0,
        takes: vec![0],
    };
    let tags = |t: Take| {
        let e = entry(vec![t], vec![run.clone()]);
        plans::started_parts(&e, &g, &cx(&readings)).1
    };
    let flagged = tags(linked(vec![NOTE.into()]));
    assert!(flagged.starts_with(STAND_FAULT), "{flagged}");
    assert!(!tags(linked(Vec::new())).contains(STAND_FAULT));
    // Open, its takes show their own tag: the run's row has none
    // (Vernon 310).
    let open: std::collections::BTreeSet<String> = ["0123456789abcdef".to_string()].into();
    let t = linked(vec![NOTE.into()]);
    let e = entry(vec![t.clone()], vec![run.clone()]);
    let cx_open = TakesContext {
        plans_open: &open,
        ..cx(&readings)
    };
    assert!(!plans::started_parts(&e, &g, &cx_open)
        .1
        .contains(STAND_FAULT));
    assert!(take_tags(&e, &t, &cx_open).starts_with(STAND_FAULT));
}

/// A flagged take that is no test's gives its note in its hover too
/// (Hugh 186 on #3191), in its test's names for the positions otherwise.
#[test]
fn a_flagged_takes_hover_gives_the_note_with_no_results_kept() {
    let base = std::env::temp_dir().join(format!("otg-stand-hover-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let left = StandNote {
        position: Some("CD".into()),
        start_s: None,
        end_s: None,
        fault: Fault::LeftLimits,
    };
    let readings = TakeReadings::default();
    let hover = || {
        take_hover(
            &take("t", vec![left.clone()]),
            &cx(&readings),
            &base,
            None,
            None,
            Names::Crown,
        )
    };
    let words = "the stand left its limits while this position was measured.";
    let h = hover();
    assert!(
        h.contains(&format!("\n\nCrown Down (CD, 9H): {words}")),
        "{h}"
    );
    std::fs::write(base.join(timegrapher_core::library::POISE_TEST_FILE), "{}").unwrap();
    let h = hover();
    assert!(h.contains(&format!("\n\nCrown Down (9H): {words}")), "{h}");
    let _ = std::fs::remove_dir_all(&base);
}

/// The Takes table's texts drawn `w` points wide for `e`.
fn drawn(e: &WatchEntry, cx: &TakesContext, w: f32) -> Vec<(String, egui::Rect)> {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let mut texts = Vec::new();
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(w, 400.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                takes_table(ui, e, cx);
            });
        });
        texts = (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(s) => Some((
                    s.galley.text().to_string(),
                    s.galley.rect.translate(s.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect();
    }
    texts
}

/// A flagged Analysis Only take, and a flagged one with its audio, in
/// every table from 500 to 1000 points (Walter 221 saw "Stand…" and
/// "Analysi…" at a 1000 window): Stand Fault is drawn whole on each
/// row, no tag ends in "…", and where the date is cut for it, the date
/// and tags still end before Position (Hugh 186).
#[test]
fn stand_fault_is_drawn_whole_however_narrow_the_table() {
    let dated = |name: &str, audio: bool| Take {
        audio,
        started_utc: Some("2026-10-27T12:30:00Z".into()),
        duration_s: Some(60.0),
        bytes: 1_400_000,
        positions: vec!["DU".into()],
        ..take(name, vec![NOTE.into()])
    };
    let e = entry(
        vec![
            dated("2026-10-27 09.30 Dial Up", true),
            dated("2026-10-27 09.10 Dial Up", false),
        ],
        Vec::new(),
    );
    let readings = TakeReadings::default();
    let cx = cx(&readings);
    for w in (500..=1000).step_by(10) {
        let texts = drawn(&e, &cx, w as f32);
        // Each row's tags, drawn as one text, lead with Stand Fault whole.
        let tags: Vec<_> = (texts.iter())
            .filter(|t| t.0.starts_with("Stand") || t.0.contains("Analysi"))
            .collect();
        assert_eq!(tags.len(), 2, "at {w}: {texts:?}");
        for t in tags {
            let fault_first = t.0 == STAND_FAULT || t.0.starts_with("Stand Fault · ");
            assert!(fault_first && !t.0.ends_with('…'), "at {w}: {t:?}");
        }
        let position = (texts.iter().filter(|t| t.0 == "DU"))
            .map(|t| t.1.left())
            .fold(f32::INFINITY, f32::min);
        assert!(
            (texts.iter().filter(|t| t.1.left() < position)).all(|t| t.1.right() < position),
            "at {w}: {texts:?}"
        );
    }
    // At 500 the dates gave way for it, cut with "…".
    let narrow = drawn(&e, &cx, 500.0);
    assert!(
        narrow
            .iter()
            .any(|t| t.0.starts_with('2') && t.0.ends_with('…')),
        "{narrow:?}"
    );
}

/// Tags left out are left out whole, from the last: a plan run's
/// "Running · 2 of 5 steps done" in a room that holds only part of it
/// shows "Running" (Hugh 186).
#[test]
fn tags_that_dont_fit_are_left_out_whole() {
    let ctx = egui::Context::default();
    crate::theme::install(&ctx);
    let _ = ctx.run(egui::RawInput::default(), |_| {});
    let w = |t: &str| text_width(&ctx, t, 11.0, egui::Color32::WHITE);
    let tags = "Running · 2 of 5 steps done";
    assert_eq!(whole_tags(tags, w(tags), w), tags);
    assert_eq!(whole_tags(tags, w(tags) - 1.0, w), "Running");
    assert_eq!(whole_tags(tags, w("Running") - 1.0, w), "");
    assert_eq!(
        rows::with_step("Stand Fault · Analysis Only", "Step 2"),
        "Stand Fault · Step 2 · Analysis Only"
    );
    assert_eq!(
        rows::with_step("Stand Fault", "Step 2"),
        "Stand Fault · Step 2"
    );
    assert_eq!(
        rows::with_step("Analysis Only", "Step 2"),
        "Step 2 · Analysis Only"
    );
    assert_eq!(rows::with_step("", "Step 2"), "Step 2");
}

/// Both tests' hovers give the stand's notes in a paragraph of their own,
/// one to a line, after the Beat Error lines or with none (#3202).
#[test]
fn stand_notes_are_a_paragraph_of_their_own_one_to_a_line() {
    use timegrapher_core::session::BeatErrorSource;
    let other = "Crown Up (CU): the stand moved 3.0° while this position was measured, more \
                 than the 1° a reading allows.";
    let base = std::env::temp_dir().join(format!("otg-stand-lines-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let readings = TakeReadings::default();
    let notes = || vec![NOTE.into(), other.into()];
    let hover = |dir: &Path, notes: Vec<StandNote>| {
        take_hover(
            &take("t", notes),
            &cx(&readings),
            dir,
            None,
            None,
            Names::Crown,
        )
    };
    let results = |name: &str, beat_error_ms: Option<f64>| {
        let row = |position: &str| crate::guided::KeptRow {
            position: position.into(),
            rate_s_per_day: Some(5.0),
            amplitude_deg: Some(300.0),
            beat_error_ms,
            beat_error_source: Some(BeatErrorSource::Unlock),
            ses: timegrapher_core::session::FigureSes::NONE,
            stand_notes: Vec::new(),
            masked: Vec::new(),
            correction: None,
            clock_corrected: None,
        };
        let full = crate::guided::FullWind {
            format: crate::guided::RESULTS_FORMAT.into(),
            began_utc: "2026-12-10T09:00:00.000Z".into(),
            began_unix: 0.0,
            watch: "W".into(),
            calibre: String::new(),
            bph: Some(28800),
            lift_angle_deg: Some(52.0),
            settle_s: None,
            measure_s: None,
            positions: ["DU", "DD", "CU"].map(row).to_vec(),
            wind_h: None,
            against: None,
            listened: false,
            engine: crate::guided::engine(),
            full_wind_unread: false,
            stops: Vec::new(),
            sphere: None,
        };
        let dir = base.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(crate::guided::RESULTS_FILE), full.to_json()).unwrap();
        dir
    };
    let h = hover(&results("explained", Some(0.1)), notes());
    assert!(
        h.contains(&format!(
            "Beat Error from the Unlock.\n\n{NOTE}\n{other}\n\n"
        )),
        "{h}"
    );
    // No Beat Error lines: no blank paragraph for them.
    let h = hover(&results("plain", None), notes());
    assert!(
        h.contains(&format!("\n\n{NOTE}\n{other}\n\n")) && !h.contains("\n\n\n"),
        "{h}"
    );
    let poise = base.join("poise");
    std::fs::create_dir_all(&poise).unwrap();
    std::fs::write(poise.join(timegrapher_core::library::POISE_TEST_FILE), "{}").unwrap();
    let h = hover(&poise, notes());
    assert!(h.contains(&format!("\n\n{NOTE}\n{other}\n\n")), "{h}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take's hover leads with its whole start, which Stand Fault can cut
/// short in its row; with no start known it says only that (#3202).
#[test]
fn a_takes_hover_gives_its_whole_start() {
    let readings = TakeReadings::default();
    let hover = |t: &Take| {
        take_hover(
            t,
            &cx(&readings),
            Path::new("/nowhere/t"),
            None,
            None,
            Names::Crown,
        )
    };
    let recorded = Take {
        started_utc: Some("2026-12-13T17:02:00Z".into()),
        ..take("recorded", vec![NOTE.into()])
    };
    let words = started_words(&recorded);
    assert_eq!(words.len(), "2026-12-13 17:02".len());
    let h = hover(&recorded);
    assert!(h.starts_with(&format!("Started {words}\n")), "{h}");
    let named = Take {
        named_start: Some("2026-12-13T17:02".into()),
        ..take("named", Vec::new())
    };
    let h = hover(&named);
    assert!(h.starts_with("Started 2026-12-13 17:02\n"), "{h}");
    let h = hover(&take("unknown", Vec::new()));
    assert!(
        !h.contains("Started") && h.contains("Start time not recorded."),
        "{h}"
    );
}
