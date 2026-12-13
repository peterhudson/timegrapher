//! A Positions Test of My List (#3062, step A1c).

use super::tests::{six_readings, ten_readings};
use super::*;

/// My List's stops in its order, with a reading each as a test of them
/// would read them (#3062, step A1c).
fn my_list_test() -> (Vec<Stop>, Test) {
    let order = [Position::CrownUp, Position::DialUp, Position::Up7h30];
    let stops: Vec<Stop> = order.iter().map(|p| p.core().into()).collect();
    let mut t = Test::of_stops(&stops).expect("a list of named positions runs");
    let readings: Vec<Reading> = ten_readings()
        .into_iter()
        .take(3)
        .zip(order)
        .map(|(mut r, p)| {
            r.position = p.core();
            r.label = p.code().into();
            r
        })
        .collect();
    t.readings = Some(readings);
    (stops, t)
}

/// A test of My List runs its stops in its order, names itself by its
/// count when done, and keeps the stops with its results, so its 24 hour
/// half runs them again in that order and its kept table rows are its
/// own; none for no stops.
#[test]
fn a_my_list_test_runs_and_keeps_its_stops() {
    let (stops, t) = my_list_test();
    assert_eq!(t.list(), List::Mine);
    assert_eq!(
        t.order(),
        [Position::CrownUp, Position::DialUp, Position::Up7h30]
    );
    assert_eq!(t.stops(), stops);
    assert_eq!(turn_title(&t, 2), "All 3 stops measured");
    let one = Test::of_stops(&stops[..1]).unwrap();
    assert_eq!(turn_title(&one, 0), "The test's one stop measured");
    assert!(Test::of_stops(&[]).is_none());
    // Typed angles run too, since step A1d2 (more in
    // `a_my_list_with_typed_angles_runs_and_keeps_them`).
    let mut typed = stops.clone();
    typed.push(Stop::typed("Wrist Out", 30.0, 90.0).unwrap());
    assert_eq!(Test::of_stops(&typed).unwrap().stops(), typed);

    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
    };
    let full = t.kept(&about).expect("a Positions Test keeps its results");
    assert_eq!(full.stops, stops);
    assert_eq!(full.list(), List::Mine);
    let json = full.to_json();
    assert!(
        json.contains("\"stops\": [\n    \"3H\",\n    \"CH\",\n    \"7H30\"\n  ]"),
        "{json}"
    );
    let back: FullWind = serde_json::from_str(&json).unwrap();
    assert_eq!(back, full);
    assert_eq!(kept_table(&full).order, t.order());

    let half = Test::after(full.clone());
    assert_eq!(half.list(), List::Mine);
    assert_eq!(half.order(), t.order());
    assert!(half.full.is_some());
    let none = (false, false, false);
    assert_eq!(
        about_text_for(None, Some(&full), none, (List::Six, "Dial Up")),
        "Start Test runs the same stops again, in the same order, and sets them against these \
         results."
    );
    assert_eq!(
        about_text_for(None, None, none, (List::Mine, "Crown Up")),
        "New Test leads you through the stops of My List."
    );
    // Set up by New Test, it names the stop the test begins in (Walter
    // 204).
    assert_eq!(
        about_text_for(None, None, (true, false, true), (List::Mine, "Crown Up")),
        "Wind the watch, then press Start Test on the Listen card. It begins in Crown Up."
    );

    // The six and ten keep no stops, as every file before.
    let mut six = Test::of_list(List::Six);
    six.readings = Some(six_readings());
    let kept = six.kept(&about).unwrap();
    assert!(kept.stops.is_empty());
    assert!(!kept.to_json().contains("stops"));
    assert_eq!(Test::after(kept).list(), List::Six);
}

/// A results file whose `stops` this build can't read (a later build's
/// stop) still opens, its positions the list (Felix 49).
#[test]
fn a_later_builds_stops_leave_the_results_readable() {
    let (_, t) = my_list_test();
    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
    };
    let json = t.kept(&about).unwrap().to_json();
    let later = json.replace("\"7H30\"\n  ]", "\"7H30\",\n    {\"dial_deg\": 7.0}\n  ]");
    assert_ne!(later, json);
    let back: FullWind = serde_json::from_str(&later).unwrap();
    assert!(back.stops.is_empty());
    assert_eq!(back.positions.len(), 3);
}

/// A My List holding typed angles runs (#3062, step A1d2): each typed
/// stop a row of its own, never a named position even on one's angles,
/// named in its steps with its angles, kept in the results file by its
/// name and angles and read back to the same stop, so the kept table,
/// the 24 hour half and the reports have its row.
#[test]
fn a_my_list_with_typed_angles_runs_and_keeps_them() {
    let wrist = Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    // On dial up's angles (rotation +90°, tilt +90°), never dial up.
    let flat = Stop::typed("Flat", 90.0, 90.0).unwrap();
    let stops: Vec<Stop> = vec![
        Position::CrownUp.core().into(),
        wrist.clone(),
        Position::DialUp.core().into(),
        flat,
    ];
    let mut t = Test::of_stops(&stops).expect("typed angles run");
    assert_eq!(t.stops(), stops);
    let typed = t.order()[1];
    assert!(typed.is_typed());
    assert_eq!(typed.code(), "Wrist Out (tilt 30°, rotation 90°)");
    for names in crate::app::position::Names::ALL {
        assert_eq!(typed.label_in(names), "Wrist Out");
        assert_eq!(typed.code_in(names), "Wrist Out");
    }
    assert!(t.order()[3].is_typed());
    assert_ne!(t.order()[3], Position::DialUp);
    assert_ne!(t.order()[3].core(), timegrapher_core::session::Position::CH);

    // Its steps name it once, and give its angles where the watch goes.
    assert_eq!(step_title_at(&t, 1), "Wrist Out (2 of 4)");
    assert_eq!(turn_title(&t, 0), "Next: Wrist Out");
    assert_eq!(turn_title(&t, 1), "Next: Dial Up (DU)");
    assert_eq!(t.step_state(1), "at Wrist Out (tilt 30°, rotation 90°)");
    assert_eq!(t.step_place(1), "at Wrist Out (tilt 30°, rotation 90°)");
    assert_eq!(t.step_place(0), "in Crown Up");

    let readings: Vec<Reading> = ten_readings()
        .into_iter()
        .take(4)
        .zip(t.order().to_vec())
        .map(|(mut r, p)| {
            r.position = p.core();
            r.label = p.code().into();
            r
        })
        .collect();
    t.readings = Some(readings);
    let about = About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
    };
    let full = t.kept(&about).expect("a Positions Test keeps its results");
    let codes: Vec<&str> = full.positions.iter().map(|k| k.position.as_str()).collect();
    assert_eq!(
        codes,
        [
            "CU",
            "Wrist Out (tilt 30°, rotation 90°)",
            "DU",
            "Flat (tilt 90°, rotation 90°)"
        ]
    );
    let back: FullWind = serde_json::from_str(&full.to_json()).unwrap();
    assert_eq!(back, full);
    assert_eq!(back.stops, stops);
    let table = kept_table(&back);
    assert_eq!(table.order, t.order());
    let half = Test::after(back.clone());
    assert_eq!(half.order(), t.order());

    // The reports have its row, by its name, and the largest difference
    // is over the four stops.
    let csv = export_text(&t, &about, ',');
    assert!(csv.contains("Wrist Out,"), "{csv}");
    assert!(csv.contains("Largest Difference over 4 stops"), "{csv}");
    let saved = saved_export_text(&back, &about, ',');
    assert!(saved.contains("Wrist Out,"), "{saved}");
    let text = saved_report_text(&back, &about, true, None);
    assert!(text.contains("Wrist Out"), "{text}");
}

/// Once the stand can't turn the watch, a test of My List can't go on
/// by hand: the panel says only the stand can, and Start or Resume can't
/// be pressed, for typed angles (Hugh 180, Norm 201 on #3099) and for a
/// named stop alike, as no one turns a servo stand by hand (Norm 200 on
/// #3144, 7676648348 item 4).
#[test]
fn a_stand_fault_stops_short_of_typed_angles() {
    let wrist = Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    let du: Stop = Position::DialUp.core().into();
    let fault = "the stand's controller isn't answering";
    let said = "The stand can't turn the watch for this test. The stand's controller \
                isn't answering.";
    let only = "Only the stand can turn the watch to Wrist Out (tilt 30°, rotation 90°), \
                so this test can't go on by hand. Stop Test… ends it.";

    // Typed angles first, the fault before the test began.
    let mut first = Test::of_stops(&[wrist.clone(), du.clone()]).expect("runs");
    assert!(!first.stand_only(0));
    first.stand_fault = Some(fault.into());
    assert!(first.stand_only(0));
    assert!(first.stand_only(1));
    let (title, detail, _) = phase_words_at(&first, 0, Phase::Paused);
    assert_eq!(title, "Wrist Out (1 of 2)");
    assert_eq!(detail, format!("{said} {only}"));
    assert_eq!(first.stand_only_hint(0), STAND_ONLY_HINT);

    // Typed angles next, the fault once the stop before was measured.
    let mut next = Test::of_stops(&[du.clone(), wrist]).expect("runs");
    next.stand_fault = Some(fault.into());
    assert!(next.stand_only(1));
    let (title, detail, _) = phase_words_at(&next, 0, Phase::Turn);
    assert_eq!(title, "Next: Wrist Out");
    assert_eq!(detail, format!("{said} {only}"));
    assert_eq!(
        STAND_ONLY_HINT,
        "Only the stand can turn the watch to typed angles"
    );

    // A named stop first: not by hand either.
    let mut named = Test::of_stops(&[du, Position::CrownUp.core().into()]).expect("runs");
    named.stand_fault = Some(fault.into());
    assert!(named.stand_only(0));
    let (_, detail, _) = phase_words_at(&named, 0, Phase::Paused);
    assert_eq!(
        detail,
        format!(
            "{said} Only the stand can turn the watch to Dial Up, so this test can't go on by \
             hand. Stop Test… ends it."
        )
    );
    assert_eq!(named.stand_only_hint(0), STAND_STOPPED_HINT);
}

/// Measuring typed angles again, the watch stays where the stand holds
/// it: "leave the watch at", never "put the watch back at" (Hugh 180);
/// a named stop's words are as before.
#[test]
fn typed_angles_measured_again_leave_the_watch_there() {
    let wrist = Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    let t = Test::of_stops(&[Position::DialUp.core().into(), wrist]).expect("runs");
    assert_eq!(
        again_words(&t, 1),
        "To measure Wrist Out again, leave the watch at Wrist Out (tilt 30°, rotation 90°) \
         and press Restart Wrist Out Measurement."
    );
    assert_eq!(
        restart_hint(&t, 1),
        "The Wrist Out measurement was disturbed (a knock, a noise): leave the watch at \
         Wrist Out (tilt 30°, rotation 90°) and settle and measure it again"
    );
    assert_eq!(
        restart_last_hint(&t, 1),
        "The Wrist Out measurement was disturbed (a knock, a noise): leave the watch at \
         Wrist Out (tilt 30°, rotation 90°), and listening carries on in this take to \
         settle and measure it again"
    );
    assert_eq!(
        restart_hint(&t, 0),
        "The Dial Up measurement was disturbed (a knock, a noise): put the watch back \
         dial up and settle and measure it again"
    );
}

/// A My List of typed angles with the longest name Add Angles takes:
/// the step panel's Start and Restart, one over the other where they
/// don't fit side by side, fold their words inside the panel, never cut,
/// at every phase and at the widths the panel has beside the charts
/// (Walter 214 on #3152: "Restart Wrist Out Measuremen" at 1920).
#[test]
fn a_long_typed_names_buttons_are_never_cut() {
    let long = Stop::typed("Crown Up Tilted Thirty M", -30.0, -45.0).unwrap();
    let wrist = Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    let mut test = Test::of_stops(&[Position::DialUp.core().into(), wrist, long])
        .expect("runs")
        .timed(10.0, 30.0);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    for step in 0..3 {
        test.step = step;
        let phases = [
            Phase::Settling(5.0),
            Phase::Measuring(10.0),
            Phase::Paused,
            Phase::Turn,
        ];
        for (phase, w) in phases
            .into_iter()
            .flat_map(|p| [360.0, 480.0, 600.0, 1000.0].map(move |w| (p, w)))
        {
            let mut texts = Vec::new();
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(w, 600.0),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        banner(ui, &test, phase, None);
                    });
                });
                texts = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Text(s) => Some((
                            s.galley.text().to_string(),
                            s.galley.rect.translate(s.pos.to_vec2()),
                            c.clip_rect,
                            s.galley.elided,
                        )),
                        _ => None,
                    })
                    .collect::<Vec<_>>();
            }
            let at = format!("step {step} {phase:?} at {w}");
            let mut buttons = 0;
            for (t, rect, clip, elided) in &texts {
                assert!(!elided, "{at}: cut: {t}");
                assert!(
                    clip.contains_rect(rect.shrink(0.5)) && rect.right() <= w,
                    "{at}: {t} {rect:?} cut by {clip:?}"
                );
                buttons += usize::from(t == "Start Crown Up Tilted Thirty M Measurement");
            }
            assert!(
                step != 1 || phase != Phase::Turn || buttons == 1,
                "{at}: {texts:?}"
            );
        }
    }
}
