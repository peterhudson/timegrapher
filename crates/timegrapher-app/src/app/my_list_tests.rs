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
        ("  ", "30", "90", "Not added: A typed stop needs a name"),
        (
            "Wrist In",
            "thirty",
            "90",
            "Not added: Wrist In: tilt and rotation must be numbers",
        ),
        (
            "Wrist In",
            "inf",
            "90",
            "Not added: Wrist In: tilt and rotation must be numbers",
        ),
        (
            "Crown Up",
            "30",
            "90",
            "Not added: \u{201c}Crown Up\u{201d} names a position: give the typed angles another \
             name",
        ),
        (
            " wrist out",
            "10",
            "20",
            "Not added: \u{201c}wrist out\u{201d} is in the list already: give the typed \
             angles another name",
        ),
        (
            "Wrist In",
            "100",
            "90",
            "Not added: the stand's tilt servo can't reach Wrist In: it needs +100°, and its \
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
/// chosen, or says why it can't be picked: no stops, or typed angles,
/// which can't be measured until step A1d.
#[test]
fn my_list_names_its_stops_or_why_it_cant_run() {
    let mut m = MyList::default();
    assert_eq!(m.name(), "My List (0)");
    assert_eq!(m.why_not(), Some(EMPTY));
    assert_eq!(
        m.hint(Names::Crown),
        "My List has no stops yet: Edit My List… adds them"
    );
    m.stops = vec![
        Position::CrownUp.core().into(),
        Position::DialUp.core().into(),
        Position::Up7h30.core().into(),
    ];
    assert_eq!(m.name(), "My List (3)");
    assert_eq!(m.why_not(), None);
    assert_eq!(
        m.hint(Names::Crown),
        "The stops of My List, in this order: CU, DU, 7H30"
    );
    assert_eq!(
        m.hint(Names::HourDown),
        "The stops of My List, in this order: 9D, DU, 1:30D"
    );
    m.stops.push(Stop::typed("Wrist Out", 30.0, 90.0).unwrap());
    assert_eq!(m.name(), "My List (4)");
    assert_eq!(m.why_not(), Some(TYPED_NOT_YET));
    assert_eq!(
        m.hint(Names::Crown),
        "My List holds typed angles, which a Positions Test can't measure yet"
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
        Some(
            "My List holds typed angles, which a Positions Test can't measure yet: the \
             Positions Test is set to Six"
        )
    );
}

/// My List is kept in the settings with its typed angles, and picked; a
/// list this build can't read is empty and every other setting stays
/// (Felix 45's rule for the menu, kept for the list).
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
            "\"my_list\":[\"CB\",{\"name\":\"Wrist Out\",\"tilt_deg\":30.0,\"rotation_deg\":90.0}]"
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

    // A later build's stop: the list is empty, picked reads as Six, and
    // the other settings stay.
    let later = json.replace("\"my_list\":[\"CB\"]", "\"my_list\":[{\"dial_deg\":7.0}]");
    assert_ne!(later, json);
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(serde_json::from_str(&later).unwrap());
    assert!(back.my_list.stops.is_empty());
    assert_eq!(back.bench.test.positions_list, guided::List::Six);
    assert!(back.bench.test.ten_positions);

    // An older app's settings keep no list.
    let older = json.replace(",\"my_list\":[\"CB\"]", "");
    assert!(!older.contains("my_list\":["), "{older}");
    back.apply_settings(serde_json::from_str(&older).unwrap());
    assert!(back.my_list.stops.is_empty());
}
