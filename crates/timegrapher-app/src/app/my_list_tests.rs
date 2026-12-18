use super::*;
use crate::app::position::{Names, Position};

/// A reach that takes every angle, as a stand with full limits would.
fn anywhere(_: &Stop) -> Result<(), String> {
    Ok(())
}

/// The sheet with Add Angles…'s fields filled in as typed.
fn typing(stops: &[Stop], name: &str, tilt: &str, rotation: &str) -> Sheet {
    Sheet {
        stops: stops.to_vec(),
        angles: Some(Angles {
            name: name.into(),
            tilt: tilt.into(),
            rotation: rotation.into(),
            error: None,
        }),
    }
}

/// Add a Position adds each named position once, at the end; ↑, ↓ and
/// Remove move and take out rows.
#[test]
fn positions_are_added_once_and_rows_move() {
    let mut s = Sheet::of(&[]);
    s.add_position(Position::CrownUp);
    s.add_position(Position::DialUp);
    s.add_position(Position::CrownUp);
    assert_eq!(
        s.stops,
        [
            Stop::from(Position::CrownUp.core()),
            Position::DialUp.core().into()
        ]
    );
    assert!(s.holds(Position::DialUp) && !s.holds(Position::DialDown));
    s.ask_row(1, RowAsk::Up);
    assert_eq!(s.stops[0], Position::DialUp.core());
    s.ask_row(0, RowAsk::Up);
    assert_eq!(s.stops[0], Position::DialUp.core(), "the first can't go up");
    s.ask_row(0, RowAsk::Remove);
    assert_eq!(s.stops, [Stop::from(Position::CrownUp.core())]);
}

/// Typed angles are core's typed stop, the name trimmed (Hugh 151), the
/// fields closed once added; the angles may carry a degree sign and a
/// true minus.
#[test]
fn typed_angles_are_added_trimmed_through_core() {
    let mut s = typing(&[], "  Wrist Out ", "30°", "\u{2212}12.5");
    s.add_angles(anywhere);
    assert_eq!(s.stops, [Stop::typed("Wrist Out", 30.0, -12.5).unwrap()]);
    assert_eq!(
        s.stops[0],
        Stop::Typed {
            name: "Wrist Out".into(),
            tilt_deg: 30.0,
            rotation_deg: -12.5
        }
    );
    assert_eq!(s.angles, None);
    assert_eq!(s.stops[0].label_in(Names::Crown), "Wrist Out");
    assert_eq!(s.stops[0].kind_line(), "Typed: tilt 30°, rotation -12.5°");
    assert_eq!(Stop::from(Position::DialUp.core()).kind_line(), "Position");
}

/// Every refusal is said under the fields, whole, and adds nothing: no
/// name, an angle that is no number, a position's name, a name in the
/// list already, and angles the stand's limits miss, in the words the
/// reach gives.
#[test]
fn refused_angles_say_why_and_add_nothing() {
    let wrist = Stop::typed("Wrist Out", 30.0, 90.0).unwrap();
    let limit = |_: &Stop| -> Result<(), String> {
        Err(
            "the stand's tilt servo can't reach Wrist In: it needs +100°, and its limits stop \
             at +95°"
                .into(),
        )
    };
    let cases: [(&str, &str, &str, &str); 6] = [
        ("  ", "30", "90", "A typed stop needs a name"),
        (
            "Wrist In",
            "thirty",
            "90",
            "Wrist In: tilt and rotation must be numbers",
        ),
        (
            "Wrist In",
            "inf",
            "90",
            "Wrist In: tilt and rotation must be numbers",
        ),
        (
            "Crown Up",
            "30",
            "90",
            "\u{201c}Crown Up\u{201d} names a position: give the typed angles another \
             name",
        ),
        (
            " wrist out",
            "10",
            "20",
            "\u{201c}wrist out\u{201d} is in the list already: give the typed \
             angles another name",
        ),
        (
            "Wrist In",
            "100",
            "90",
            "The stand's tilt servo can't reach Wrist In: it needs +100°, and its \
             limits stop at +95°",
        ),
    ];
    for (name, tilt, rotation, want) in cases {
        let mut s = typing(std::slice::from_ref(&wrist), name, tilt, rotation);
        if tilt == "100" {
            s.add_angles(limit);
        } else {
            s.add_angles(anywhere);
        }
        assert_eq!(
            s.stops,
            std::slice::from_ref(&wrist),
            "{name}: nothing added"
        );
        assert_eq!(
            s.angles.as_ref().and_then(|a| a.error.as_deref()),
            Some(want)
        );
    }
}

/// An angle as typed: NaN where it is no number, for core to refuse.
#[test]
fn angles_are_read_as_typed() {
    assert_eq!(angle_of(" 30 "), 30.0);
    assert_eq!(angle_of("-12.5°"), -12.5);
    assert_eq!(angle_of("\u{2212}12.5 °"), -12.5);
    assert!(angle_of("").is_nan());
    assert!(angle_of("north").is_nan());
}

/// My List's name counts its stops; its hover lists them in the names
/// chosen, or says why it can't be picked: no stops, or typed angles
/// with no stand on the station (step A1d2).
#[test]
fn my_list_names_its_stops_or_why_it_cant_run() {
    let mut m = MyList::default();
    assert_eq!(name_of(m.stops.len()), "My List (0)");
    assert_eq!(m.why_not(true), Some(EMPTY));
    assert_eq!(
        m.hint(Names::Crown, true),
        "My List has no stops yet: Edit My List… adds them"
    );
    m.stops = vec![
        Position::CrownUp.core().into(),
        Position::DialUp.core().into(),
        Position::Up7h30.core().into(),
    ];
    assert_eq!(name_of(m.stops.len()), "My List (3)");
    assert_eq!(m.why_not(false), None);
    assert_eq!(
        m.hint(Names::Crown, false),
        "The stops of My List, in this order: CU, DU, 7H30"
    );
    assert_eq!(
        m.hint(Names::HourDown, false),
        "The stops of My List, in this order: 9 Down, DU, 1:30 Down"
    );
    m.stops.push(Stop::typed("Wrist Out", 30.0, 90.0).unwrap());
    assert_eq!(name_of(m.stops.len()), "My List (4)");
    assert_eq!(m.why_not(false), Some(NEEDS_STAND));
    assert_eq!(
        m.hint(Names::Crown, false),
        "Typed angles need a stand: set one up on this station first"
    );
    // With a stand, a list holding typed angles runs (step A1d2).
    assert_eq!(m.why_not(true), None);
    assert_eq!(
        m.hint(Names::Crown, true),
        "The stops of My List, in this order: CU, DU, 7H30, Wrist Out"
    );
}

/// Save List keeps the sheet's stops; Cancel leaves My List as it was. My
/// List picked and saved unable to run goes back to Six and says so.
#[test]
fn save_list_keeps_the_stops_and_cancel_doesnt() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.edit_my_list();
    let sheet = app.my_list.sheet.as_mut().unwrap();
    sheet.add_position(Position::CrownLeft);
    sheet.add_position(Position::DialUp);
    app.save_my_list();
    assert!(app.my_list.sheet.is_none());
    let kept: Vec<Stop> = vec![
        Position::CrownLeft.core().into(),
        Position::DialUp.core().into(),
    ];
    assert_eq!(app.my_list.stops, kept);
    app.bench.test.positions_list = guided::List::Mine;

    app.edit_my_list();
    app.my_list
        .sheet
        .as_mut()
        .unwrap()
        .ask_row(0, RowAsk::Remove);
    app.my_list.sheet = None; // Cancel
    assert_eq!(app.my_list.stops, kept);

    app.edit_my_list();
    let sheet = app.my_list.sheet.as_mut().unwrap();
    *sheet = typing(&sheet.stops, "Wrist Out", "30", "90");
    sheet.add_angles(anywhere);
    app.save_my_list();
    assert_eq!(app.my_list.stops.len(), 3);
    assert_eq!(app.bench.test.positions_list, guided::List::Six);
    assert_eq!(
        app.message.as_ref().map(|m| m.0.as_str()),
        Some("My List holds typed angles, which need a stand, so the Positions Test is set to Six")
    );
}

/// My List is kept in the settings with its typed angles, and picked; a
/// list this build can't read shows no stops, every other setting stays,
/// and it is written back as it was until a list is saved here (Felix
/// 49).
#[test]
fn my_list_is_kept_in_the_settings() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.my_list.stops = vec![
        Position::DialDown.core().into(),
        Stop::typed("Wrist Out", 30.0, 90.0).unwrap(),
    ];
    let json = serde_json::to_string(&app.settings()).unwrap();
    assert!(
        json.contains(
            "\"my_list\":[\"CB\",{\"name\":\"Wrist Out\",\"rotation_deg\":90.0,\"tilt_deg\":30.0}]"
        ),
        "{json}"
    );
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(serde_json::from_str(&json).unwrap());
    assert_eq!(back.my_list.stops, app.my_list.stops);

    // Picked and runnable, it stays picked.
    app.my_list.stops.pop();
    app.bench.test.positions_list = guided::List::Mine;
    app.bench.test.ten_positions = true;
    let json = serde_json::to_string(&app.settings()).unwrap();
    assert!(json.contains("\"positions_list\":\"my_list\""), "{json}");
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(serde_json::from_str(&json).unwrap());
    assert_eq!(back.bench.test.positions_list, guided::List::Mine);

    // A later build's stop: this build shows no stops and opens on Six,
    // the other settings stay, and the list is written back byte for
    // byte, not over (Felix 49), until a list is saved here.
    let later = json.replace(
        "\"my_list\":[\"CB\"]",
        "\"my_list\":[\"CB\",{\"dial_deg\":7.0}]",
    );
    assert_ne!(later, json);
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(serde_json::from_str(&later).unwrap());
    assert!(back.my_list.stops.is_empty());
    assert_eq!(back.my_list.why_not(true), Some(UNREAD));
    assert_eq!(back.bench.test.positions_list, guided::List::Six);
    assert!(back.bench.test.ten_positions);
    let again = serde_json::to_string(&back.settings()).unwrap();
    assert!(
        again.contains("\"my_list\":[\"CB\",{\"dial_deg\":7.0}]"),
        "{again}"
    );
    let kept_later: serde_json::Value = serde_json::from_str(&later).unwrap();
    let kept_again: serde_json::Value = serde_json::from_str(&again).unwrap();
    assert_eq!(kept_again["my_list"], kept_later["my_list"]);
    back.edit_my_list();
    back.my_list
        .sheet
        .as_mut()
        .unwrap()
        .add_position(Position::DialUp);
    back.save_my_list();
    assert_eq!(back.my_list.why_not(true), None);
    assert_eq!(
        serde_json::to_value(back.settings()).unwrap()["my_list"],
        serde_json::json!(["CH"])
    );

    // An older app's settings keep no list.
    let older = json.replace(",\"my_list\":[\"CB\"]", "");
    assert!(!older.contains("my_list\":["), "{older}");
    back.apply_settings(serde_json::from_str(&older).unwrap());
    assert!(back.my_list.stops.is_empty());
}

/// The menu's button names the list the next test runs: 6 or 10, or
/// My List with the count of the stops it runs. A 24 hour half shows its
/// full-wind test's kept count, not My List's now (Hugh 168's break case:
/// My List of CU, DU, CR, then changed to five stops).
#[test]
fn the_menu_shows_the_count_the_next_test_runs() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.positions_menu_label(), "6");
    app.bench.test.positions_list = guided::List::Ten;
    assert_eq!(app.positions_menu_label(), "10");
    let three: Vec<Stop> = [Position::CrownUp, Position::DialUp, Position::CrownRight]
        .iter()
        .map(|p| p.core().into())
        .collect();
    app.my_list.stops = three.clone();
    app.bench.test.positions_list = guided::List::Mine;
    assert_eq!(app.positions_menu_label(), "My List (3)");

    // The full-wind test of those three kept, then My List changed to five.
    let mut t = guided::Test::of_stops(&three).unwrap();
    t.readings = Some(Vec::new());
    let about = guided::About {
        watch: "W".into(),
        calibre: String::new(),
        bph: Some(28800),
        lift_angle_deg: 52.0,
        names: Default::default(),
    };
    let full = t.kept(&about).unwrap();
    assert_eq!(full.stops, three);
    app.my_list.stops = guided::List::Ten.order()[..5]
        .iter()
        .map(|p| p.core().into())
        .collect();
    assert_eq!(app.positions_menu_label(), "My List (5)");
    // Set against it, with no watch open, the next test is its half.
    app.bench.test.guided_earlier = Some(full.clone());
    assert_eq!(app.next_list(), (guided::List::Mine, true));
    assert_eq!(app.positions_menu_label(), "My List (3)");
    let half = guided::Test::after(full);
    assert_eq!(
        half.order(),
        [Position::CrownUp, Position::DialUp, Position::CrownRight]
    );
}

/// While a test of My List runs, the menu shows it, My List and its
/// count, even where its stops are the ten's kind (a 45° stop) and My
/// List has changed since it began (Vernon 275).
#[test]
fn the_menu_shows_my_list_while_its_test_runs() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let three: Vec<Stop> = [Position::CrownUp, Position::DialUp, Position::Up7h30]
        .iter()
        .map(|p| p.core().into())
        .collect();
    app.my_list.stops = three.clone();
    app.bench.test.positions_list = guided::List::Mine;
    let test = guided::Test::of_stops(&three).unwrap();
    assert_eq!(test.kind, guided::Kind::Positions);
    assert!(test.readings.is_none());
    app.bench.test.guided = Some(test);
    assert_eq!(app.next_list(), (guided::List::Mine, false));
    assert_eq!(app.positions_menu_label(), "My List (3)");
    app.my_list.stops = guided::List::Ten.order()[..5]
        .iter()
        .map(|p| p.core().into())
        .collect();
    app.bench.test.positions_list = guided::List::Six;
    assert_eq!(app.next_list(), (guided::List::Mine, false));
    assert_eq!(app.positions_menu_label(), "My List (3)");
}

/// The status lines when My List can't run, keyed on the reason (Hugh
/// 168).
#[test]
fn my_list_says_why_it_cant_run_in_the_status_bar() {
    assert_eq!(
        Lack::Empty.set_six(),
        "My List is empty, so the Positions Test is set to Six"
    );
    assert_eq!(
        Lack::Stand.set_six(),
        "My List holds typed angles, which need a stand, so the Positions Test is set to Six"
    );
    assert_eq!(
        Lack::Empty.not_started(),
        "The test didn't start: My List is empty"
    );
    assert_eq!(
        Lack::Stand.not_started(),
        "The test didn't start: typed angles need a stand on this station"
    );
    let mut m = MyList::default();
    assert_eq!(m.lack(true), Some(Lack::Empty));
    m.stops = vec![Stop::typed("Wrist Out", 30.0, 90.0).unwrap()];
    assert_eq!(m.lack(false), Some(Lack::Stand));
    assert_eq!(m.lack(true), None);
}

/// Each row of Edit My List shows its stop's name on one line and its
/// kind on the line under it, never wrapped, rows added while the sheet
/// is open too (Walter 204: from an empty list, Add a Position ›
/// Crown Up).
#[test]
fn the_sheet_shows_each_stop_on_one_line() {
    let ctx = crate::app::tests::themed();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.edit_my_list();
    let draw = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 820.0),
                )),
                ..Default::default()
            };
            out = Some(ctx.run(input, |ctx| app.my_list_dialog(ctx)));
        }
        out.unwrap()
    };
    draw(&mut app);
    let sheet = app.my_list.sheet.as_mut().unwrap();
    sheet.add_position(Position::CrownUp);
    draw(&mut app);
    let sheet = app.my_list.sheet.as_mut().unwrap();
    sheet.add_position(Position::Up7h30);
    sheet.stops.push(Stop::typed("Wrist In", 3.0, 5.0).unwrap());
    // A 60-character typed name wraps inside the sheet (Hugh 168).
    let long = "Wrist Out, strap side down, after an hour on the wrist, flat";
    assert_eq!(long.chars().count(), 60);
    sheet.stops.push(Stop::typed(long, 3.0, 5.0).unwrap());
    sheet.angles = Some(Angles::default());
    let out = draw(&mut app);
    let texts: Vec<(String, egui::Rect)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect();
    let at = |text: &str| {
        (texts.iter().find(|(t, _)| t == text))
            .unwrap_or_else(|| panic!("{text:?} not drawn"))
            .1
    };
    let right = at("Edit My List").left() + SHEET_W;
    for (t, r) in &texts {
        assert!(
            r.right() <= right + 0.5,
            "{t:?} at {r:?} past the sheet's edge at {right}"
        );
    }
    assert!(
        at(long).height() > at("Wrist In").height(),
        "the long name wrapped"
    );
    // The fields' button isn't a second Cancel.
    assert!(texts.iter().any(|(t, _)| t == "Don't Add"));
    assert_eq!(texts.iter().filter(|(t, _)| t == "Cancel").count(), 1);
    let rows = |text: &str| {
        out.shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == text => Some(t.galley.rows.len()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{text:?} not drawn"))
    };
    for text in [
        "Crown Up (CU, 3H)",
        "7:30 Up (7H30)",
        "Wrist In",
        "Position",
        "Typed: tilt 3°, rotation 5°",
    ] {
        assert_eq!(rows(text), 1, "{text:?} on one line");
    }
}

/// The ready line names the stop the next test begins in: My List's
/// first, typed angles by their name, or Dial Up for the six and ten
/// (Walter 204).
#[test]
fn the_next_test_begins_in_its_lists_first_stop() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.next_first_stop(), "Dial Up");
    app.bench.test.positions_list = guided::List::Ten;
    assert_eq!(app.next_first_stop(), "Dial Up");
    app.my_list.stops = [Position::CrownUp, Position::DialUp, Position::Up7h30]
        .iter()
        .map(|p| p.core().into())
        .collect();
    app.bench.test.positions_list = guided::List::Mine;
    assert_eq!(app.next_first_stop(), "Crown Up");
    // Typed angles' own name, since a test of them runs (step A1d2).
    app.my_list.stops = vec![Stop::typed("Wrist In", 3.0, 5.0).unwrap()];
    assert_eq!(app.next_first_stop(), "Wrist In");
}

/// A kept My List of typed angles, picked, opens on Six where this
/// station has no stand, saying why in the status bar, so New Test never
/// throws away sound for a test that can't start; with the station's
/// stand kept, it opens picked (Walter 214, Vernon 293 on #3152).
#[test]
fn a_typed_my_list_opens_on_six_without_a_stand() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.my_list.stops = vec![
        Position::DialUp.core().into(),
        Stop::typed("Wrist Out", 30.0, 90.0).unwrap(),
    ];
    app.bench.test.positions_list = guided::List::Mine;
    let reopened = |app: &TimegrapherApp| {
        let json = serde_json::to_string(&app.settings()).unwrap();
        let mut back = TimegrapherApp::with_devices(Vec::new(), None);
        back.apply_settings(serde_json::from_str(&json).unwrap());
        back
    };
    let back = reopened(&app);
    assert_eq!(back.my_list.stops, app.my_list.stops);
    assert_eq!(back.bench.test.positions_list, guided::List::Six);
    assert_eq!(
        back.message.as_ref().map(|m| m.0.as_str()),
        Some("My List holds typed angles, which need a stand, so the Positions Test is set to Six")
    );

    let stand: timegrapher_core::stand::pairing::StandId =
        serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(stand);
    let back = reopened(&app);
    assert_eq!(back.bench.test.positions_list, guided::List::Mine);
    assert_eq!(back.message, None);
}
