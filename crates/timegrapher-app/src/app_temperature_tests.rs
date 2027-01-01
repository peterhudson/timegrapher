//! The temperature typed in on the Listen card and kept in its take (#739).

use super::super::reserve_tests::long_log;
use super::super::tests::{append_save_test_second, painted_text, save_failure_fixture, themed};
use super::*;

fn typed(c: f64) -> Option<Temperature> {
    Temperature::typed(c)
}

/// Where `text` is drawn in `out`.
fn drawn(out: &egui::FullOutput, text: &str) -> Option<egui::Rect> {
    out.shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text() == text => {
            Some(t.galley.rect.translate(t.pos.to_vec2()))
        }
        _ => None,
    })
}

/// The window at `size`, after `events`, each in a frame of its own.
fn window(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    size: Vec2,
    events: &[egui::Event],
) -> egui::FullOutput {
    let quiet = [Vec::new(), Vec::new(), Vec::new()];
    let frames = quiet
        .into_iter()
        .chain(events.iter().map(|e| vec![e.clone()]));
    let mut out = None;
    for (i, events) in frames.chain([Vec::new(), Vec::new()]).enumerate() {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(ctx.input(|i| i.time) + 0.02 * (i + 1) as f64),
            events,
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    out.unwrap()
}

fn click(at: egui::Pos2) -> Vec<egui::Event> {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![egui::Event::PointerMoved(at), button(true), button(false)]
}

/// What the Wind box says in `out`.
fn wind_box(app: &mut TimegrapherApp, out: &egui::FullOutput) -> String {
    let words = app.wind_field().words;
    let forms = listen_card::FIELD_FORMS.iter();
    forms
        .map(|f| f.wind(&words).to_string())
        .find(|t| drawn(out, t).is_some())
        .expect("a Wind box")
}

/// Open the box saying `words`, and type `figure` in its Typed field with
/// Return.
fn type_in(app: &mut TimegrapherApp, ctx: &egui::Context, size: Vec2, words: &str, figure: &str) {
    let out = window(app, ctx, size, &[]);
    let at = drawn(&out, words).unwrap_or_else(|| panic!("no {words}: {}", painted_text(&out)));
    let out = window(app, ctx, size, &click(at.center()));
    let unit = drawn(&out, "°C").unwrap_or_else(|| panic!("no menu: {}", painted_text(&out)));
    let mut events = click(egui::pos2(unit.left() - 20.0, unit.center().y));
    events.push(egui::Event::Text(figure.into()));
    events.push(egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    });
    window(app, ctx, size, &events);
}

/// At 2560 x 1440 the field is at the right end of the Listen card's upper
/// row, above Wind, greyed with nothing given; at 1000 and 800 wide, where
/// it can't be shown whole, its choices end the Wind menu under their own
/// heading. Typed in either, it is the next take's.
#[test]
fn the_field_or_the_wind_menu_takes_a_temperature() {
    for (w, h, field) in [
        (2560.0, 1440.0, true),
        (1000.0, 700.0, false),
        (800.0, 560.0, false),
    ] {
        let size = Vec2::new(w, h);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let ctx = themed();
        let out = window(&mut app, &ctx, size, &[]);
        let wind = wind_box(&mut app, &out);
        let none = drawn(&out, "Temp \u{2014}");
        assert_eq!(none.is_some(), field, "{w}: {}", painted_text(&out));
        let open = if let Some(at) = none {
            let below = drawn(&out, &wind).unwrap();
            assert!(at.bottom() < below.top(), "{w}: above Wind");
            assert!(at.right() > below.center().x, "{w}: at the right end");
            let state = drawn(&out, "Not Started").expect("the state");
            assert!(state.right() < at.left(), "{w}: {state:?} meets {at:?}");
            "Temp \u{2014}".to_string()
        } else {
            wind.clone()
        };
        type_in(&mut app, &ctx, size, &open, "22.46");
        assert_eq!(app.temperature(), typed(22.5), "{w}: {:?}", app.message);
        let out = window(&mut app, &ctx, size, &[]);
        assert_eq!(drawn(&out, "Typed 22.5 °C").is_some(), field, "{w}");
        for c in &out.shapes {
            if let egui::Shape::Text(t) = &c.shape {
                let t = t.galley.text();
                assert!(!(t.contains("°C") && t.contains('±')), "{w}: {t}");
            }
        }
        // Not Given clears it.
        let open = if field { "Typed 22.5 °C" } else { &wind };
        let at = drawn(&out, open).unwrap().center();
        let out = window(&mut app, &ctx, size, &click(at));
        assert_eq!(drawn(&out, "Temperature").is_some(), !field, "{w}");
        let all = out.shapes.iter().filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Not Given" => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        });
        let last = all.max_by(|a, b| a.top().total_cmp(&b.top())).unwrap();
        window(&mut app, &ctx, size, &click(last.center()));
        assert_eq!(app.temperature(), None, "{w}");
    }
}

/// With three icons, as in a Quick Listen on the microphone, the card is
/// wider for the field where the reading cards stay whole beside it: a full
/// row, a long take's length and all, and the card's padding kept.
#[test]
fn three_icons_leave_the_field_its_room() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.input = Input::Microphone;
    app.bench.recording.quick_listen = true;
    assert!(app.listen_icons().three());
    app.set_temperature(Some(-40.0));
    let ctx = themed();
    let out = window(&mut app, &ctx, Vec2::new(2560.0, 1440.0), &[]);
    let field = drawn(&out, "Typed -40.0 °C").expect("the field");
    let state = drawn(&out, "Not Started").expect("the state");
    assert!(state.right() < field.left(), "{state:?} meets {field:?}");
    let widths = readouts::six_widths_for(2500.0, theme::GAP, true);
    assert_eq!(widths[1], readouts::LISTEN_THREE_WIDE_W);
    for total in (600..2600).step_by(10) {
        let w = readouts::six_widths_for(total as f32, theme::GAP, true);
        assert!(w[1] <= readouts::LISTEN_WIDE_W || w[2] >= READING_FULL_W);
    }
}

/// The field's hover says whose it is: the next take's before one, this
/// one's from its start and after Stop, when what is typed still goes into
/// it (Walter on #4818), and the next one's again after New Session.
#[test]
fn the_hover_says_which_take_it_is_saved_with() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let says = |app: &mut TimegrapherApp, take: &str| {
        let ctx = themed();
        ctx.style_mut(|s| {
            s.interaction.tooltip_delay = 0.0;
            s.interaction.show_tooltips_only_when_still = false;
        });
        let size = Vec2::new(2560.0, 1440.0);
        let out = window(app, &ctx, size, &[]);
        let at = drawn(&out, "Temp \u{2014}").expect("the field").center();
        let out = window(app, &ctx, size, &[egui::Event::PointerMoved(at)]);
        let all = painted_text(&out);
        assert!(all.contains(&format!("saved with {take} take.")), "{all}");
    };
    says(&mut app, "the next");
    app.reset_session(48_000, "first".into());
    says(&mut app, "this");
    app.new_session();
    says(&mut app, "the next");
}

/// Typed before Listen it is the take's, in its file from the start, and
/// the next take starts with none, whether or not one was typed since.
#[test]
fn a_typed_temperature_is_one_takes() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_temperature(Some(22.5));
    app.reset_session(48_000, "first".into());
    assert_eq!(app.temperature(), typed(22.5), "typed before it");
    app.set_temperature(Some(23.0));
    assert_eq!(app.temperature(), typed(23.0), "changed while it runs");
    app.reset_session(48_000, "second".into());
    assert_eq!(app.temperature(), None, "the next has none");
    app.set_temperature(Some(21.0));
    app.new_session();
    assert_eq!(app.temperature(), None, "a new session has none");
}

/// Stopped or saved, a take's temperature is typed, changed and cleared in
/// its file at once, and a change of the lift angle and a save after it
/// keep it; opened again it is there (Felix's guard).
#[test]
fn a_saved_take_keeps_its_temperature_through_later_saves() {
    let (mut app, base) = save_failure_fixture("temperature");
    let own = app.recording_dir().unwrap();
    app.set_temperature(Some(21.5));
    assert_eq!(temperature::of_take(&own), typed(21.5), "in its recording");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    assert_eq!(temperature::of_take(&saved), typed(21.5));
    app.set_temperature(Some(22.5));
    assert_eq!(temperature::of_take(&saved), typed(22.5), "at once");

    app.bench.take.lift_deg = 48.0;
    app.note_settings();
    append_save_test_second(&mut app, 2);
    app.save_into(&base.join("saved"));
    // Changed while that save is written: it goes in once it is done.
    app.set_temperature(Some(23.5));
    app.wait_for_save();
    app.run_after_save();
    assert_eq!(temperature::of_take(&saved), typed(23.5));

    app.set_temperature(None);
    assert_eq!(temperature::of_take(&saved), None);
    app.set_temperature(Some(24.0));
    app.bench.session.discard_recording();
    drop(app);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.keeping.opened_path = saved.display().to_string();
    app.bench.session.analyse();
    assert_eq!(app.temperature(), typed(24.0), "opened again");
    let _ = std::fs::remove_dir_all(base);
}

/// A take opened shows its own, and is given another or none in its file;
/// one with no file to keep it in has the field greyed, saying why, and
/// nothing is written.
#[test]
fn a_take_opened_has_its_own_temperature() {
    let base = std::env::temp_dir().join(format!("tg-app-temp-opened-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let toml = "[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    let (with, without) = (base.join("with"), base.join("without"));
    for take in [&with, &without] {
        std::fs::create_dir_all(take).unwrap();
        std::fs::write(take.join(MANIFEST), toml).unwrap();
    }
    let record = with.join(timegrapher_core::take::RECORD);
    std::fs::write(&record, "{\"typed_temperature_c\": 19.0}").unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.keeping.opened_path = with.display().to_string();
    app.bench.session.analyse();
    app.read_temperature();
    assert_eq!(app.temperature(), typed(19.0));
    assert_eq!(app.temperature_not_kept(), None);
    app.set_temperature(Some(20.0));
    assert_eq!(app.temperature(), typed(20.0));
    let about = app.guided_about();
    assert_eq!(about.temperature.over, typed(20.0), "for its table's CSV");
    assert_eq!(temperature::of_take(&with), typed(20.0));
    app.set_temperature(None);
    assert_eq!(app.temperature(), None);

    app.bench.keeping.opened_path = without.display().to_string();
    assert_eq!(app.temperature(), None);
    assert_eq!(app.temperature_not_kept(), Some(temperature::NOT_KEPT));
    let ctx = themed();
    let size = Vec2::new(2560.0, 1440.0);
    let out = window(&mut app, &ctx, size, &[]);
    let at = drawn(&out, "Temp \u{2014}").expect("the field").center();
    let out = window(&mut app, &ctx, size, &click(at));
    assert!(drawn(&out, "°C").is_none(), "no menu opens");
    app.set_temperature(Some(20.0));
    assert!(!without.join(timegrapher_core::take::RECORD).exists());
    let said = app
        .message
        .as_ref()
        .map(|m| m.0.clone())
        .unwrap_or_default();
    assert!(said.contains(temperature::NOT_KEPT), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take `timegrapher record` made keeps each position in a folder of its
/// own: opened, it says what Watches says of it, and one typed on it goes
/// into each (Vernon on #4818). Read once, not on every frame, at every
/// width.
#[test]
fn a_recorded_session_opened_says_what_watches_says() {
    let base = std::env::temp_dir().join(format!("tg-app-temp-of-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for (n, c) in [("a", 22.5), ("b", 23.0)] {
        std::fs::create_dir_all(base.join(n)).unwrap();
        let text = format!("{{\"typed_temperature_c\": {c:?}}}");
        std::fs::write(base.join(n).join(timegrapher_core::take::RECORD), text).unwrap();
    }
    let toml = "[[recording]]\nfile = \"a\"\nposition = \"DU\"\n\
                [[recording]]\nfile = \"b\"\nposition = \"DD\"\n";
    std::fs::write(base.join(MANIFEST), toml).unwrap();
    for w in [2560.0, 1000.0] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.keeping.opened_path = base.display().to_string();
        app.bench.session.analyse();
        window(&mut app, &themed(), Vec2::new(w, 700.0), &[]);
        let read = &app.bench.take.temperature.shown;
        assert!(read.is_some(), "{w}: read once, not on every frame");
        let figures = app.temperature().map(|t| t.figures());
        assert_eq!(figures.as_deref(), Some("22.5 to 23.0"), "{w}");
        let at = |p| app.guided_about().temperature.at(p);
        assert_eq!(
            at(timegrapher_core::session::Position::CB),
            typed(23.0),
            "{w}: its own"
        );
        assert_eq!(app.temperature_not_kept(), None, "{w}");
        assert!(app.temperature_hover().contains("22.5 to 23.0 °C"), "{w}");
    }
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.keeping.opened_path = base.display().to_string();
    app.bench.session.analyse();
    app.set_temperature(Some(21.0));
    assert_eq!(app.temperature(), typed(21.0), "{:?}", app.message);
    assert_eq!(temperature::of_take(&base.join("b")), typed(21.0));
    let _ = std::fs::remove_dir_all(&base);
}

/// On a narrow window one can be typed in the Wind menu while a Positions
/// Test fixes the wind, and the pane then says it under the test's table.
#[test]
fn one_is_typed_during_a_positions_test_and_said_under_its_table() {
    let size = Vec2::new(1000.0, 700.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48_000, "test".into());
    app.bench.test.guided = Some(guided::Test::new());
    assert!(!app.position_editable(), "its wind is fixed");
    let ctx = themed();
    let out = window(&mut app, &ctx, size, &[]);
    let wind = wind_box(&mut app, &out);
    type_in(&mut app, &ctx, size, &wind, "22.5");
    assert_eq!(app.temperature(), typed(22.5));
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.positions_pane(ui));
    });
    let said = painted_text(&out);
    assert!(said.contains("Temperature: 22.5 °C, typed in."), "{said}");
}

/// A figure typed for the next take goes when a take is opened: the take
/// after it begins with none.
#[test]
fn opening_a_take_lets_go_of_the_one_typed() {
    let base = std::env::temp_dir().join(format!("tg-app-temp-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let sound = timegrapher_core::audio::Audio {
        samples: vec![0.0; 80_000],
        sample_rate: 8_000,
    };
    let wav = base.join("a.wav");
    timegrapher_core::audio::write_wav(&wav, &sound).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.set_temperature(Some(22.5));
    app.open_recording(&wav, false);
    assert!(app.take_on_show().is_some(), "{:?}", app.message);
    assert_eq!(app.typed_temperature_c(), None);
    let _ = std::fs::remove_dir_all(&base);
}

/// Two positions' figures that differ leave the take's length and state
/// their room, the field shown or its choices in the Wind menu.
#[test]
fn a_range_leaves_the_length_and_state_their_room() {
    let (base, mut app) = opened_two("range", "{\"typed_temperature_c\": 23.0}");
    let ctx = themed();
    let out = window(&mut app, &ctx, Vec2::new(2560.0, 1440.0), &[]);
    let _ = std::fs::remove_dir_all(&base);
    if let Some(field) = drawn(&out, "Typed 22.5 to 23.0 °C") {
        let state = drawn(&out, "Opening").expect("the state");
        let box_left = field.left() - ctx.style().spacing.button_padding.x;
        assert!(
            state.right() < box_left,
            "{state:?} meets the box at {box_left}"
        );
    }
}

/// A take of two positions in folders of their own, opened: 22.5 °C typed
/// on the first, `second` the other's session.json.
fn opened_two(tag: &str, second: &str) -> (PathBuf, TimegrapherApp) {
    let base = std::env::temp_dir().join(format!("tg-app-temp-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for (n, text) in [("a", "{\"typed_temperature_c\": 22.5}"), ("b", second)] {
        std::fs::create_dir_all(base.join(n)).unwrap();
        std::fs::write(base.join(n).join(timegrapher_core::take::RECORD), text).unwrap();
    }
    let toml = "[[recording]]\nfile = \"a\"\nposition = \"DU\"\n\
                [[recording]]\nfile = \"b\"\nposition = \"DD\"\n";
    std::fs::write(base.join(MANIFEST), toml).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.keeping.opened_path = base.display().to_string();
    app.bench.session.analyse();
    (base, app)
}

/// A write that reached one position's file and failed on the next: what is
/// shown is what the files now say.
#[test]
fn a_write_that_fails_part_way_shows_what_is_kept() {
    let (base, mut app) = opened_two("part", "not json");
    let (ctx, size) = (themed(), Vec2::new(2560.0, 1440.0));
    window(&mut app, &ctx, size, &[]);
    assert_eq!(app.temperature().unwrap().figures(), "22.5");
    app.set_temperature(Some(21.0));
    let kept = temperature::of_take(&base);
    assert_eq!(
        temperature::of_take(&base.join("a")),
        typed(21.0),
        "written first"
    );
    window(&mut app, &ctx, size, &[]);
    assert_eq!(app.temperature(), kept);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Typed box opens empty on a take whose positions differ: a range
/// can't be typed.
#[test]
fn the_typed_box_opens_empty_on_a_range() {
    let (base, mut app) = opened_two("box", "{\"typed_temperature_c\": 23.0}");
    let (ctx, size) = (themed(), Vec2::new(1000.0, 700.0));
    let out = window(&mut app, &ctx, size, &[]);
    let wind = wind_box(&mut app, &out);
    let at = drawn(&out, &wind).unwrap().center();
    let out = window(&mut app, &ctx, size, &click(at));
    let _ = std::fs::remove_dir_all(&base);
    assert!(drawn(&out, "°C").is_some(), "{}", painted_text(&out));
    assert!(
        drawn(&out, "22.5 to 23.0").is_none(),
        "{}",
        painted_text(&out)
    );
}

/// The app's sensor as the thread that reads it would leave it: `status`,
/// and `c` read five times just now.
fn sensor_is(app: &TimegrapherApp, status: Status, c: Option<f64>) {
    let sensor = &app.probe.sensor;
    sensor.set(|now| now.status = status);
    for _ in 0..5 {
        c.into_iter()
            .for_each(|c| sensor.take(std::time::SystemTime::now(), c));
    }
}

/// A take recorded of `rows`' seconds, the sensor reading one a second:
/// ten seconds of each.
fn heard_with(name: &str, rows: &[f64]) -> (TimegrapherApp, PathBuf) {
    let (mut app, base) = save_failure_fixture(name);
    app.note_settings();
    app.probe.sensor.set(|now| now.status = Status::Connected);
    for (i, c) in (2..).zip(rows.iter().flat_map(|c| [c; 10])) {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(i as f64 - 0.5);
        app.probe.sensor.take(at, *c);
        append_save_test_second(&mut app, i);
    }
    (app, base)
}

/// Every row of the menu drawn in `out`, top to bottom, from `first` on.
fn rows_from(out: &egui::FullOutput, first: &str) -> Vec<String> {
    let mut all: Vec<(egui::Pos2, String)> = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.rect.min + t.pos.to_vec2(),
                t.galley.text().to_string(),
            )),
            _ => None,
        })
        .collect();
    let at = all.iter().rfind(|r| r.1 == first).expect(first).0;
    all.retain(|(p, _)| p.y >= at.y && (p.x - at.x).abs() < 4.0);
    all.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    all.into_iter().map(|r| r.1).collect()
}

/// With a sensor the field is its live figure, before a take and while one
/// is heard, and the menu has its row first, at every width; one typed in
/// is that take's alone, and the next is back to the sensor.
#[test]
fn the_sensors_figure_is_live() {
    for (w, h, field) in [
        (2560.0, 1440.0, true),
        (1000.0, 700.0, false),
        (800.0, 560.0, false),
    ] {
        let size = Vec2::new(w, h);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        sensor_is(&app, Status::Connected, Some(22.4));
        let ctx = themed();
        let out = window(&mut app, &ctx, size, &[]);
        assert_eq!(drawn(&out, "22.4 °C").is_some(), field, "{w}");
        assert_eq!(app.temperature(), None, "{w}: no take has it yet");
        let wind = wind_box(&mut app, &out);
        let opens = |words| match field {
            true => words,
            false => &*wind,
        };
        let at = drawn(&out, opens("22.4 °C")).unwrap().center();
        let out = window(&mut app, &ctx, size, &click(at));
        let rows = rows_from(&out, "USB Sensor · 22.4 °C");
        assert_eq!(
            rows[..4],
            [
                "USB Sensor · 22.4 °C",
                "Typed",
                "Not Given",
                "Find a Sensor…"
            ]
        );
        window(&mut app, &ctx, size, &click(egui::pos2(5.0, h - 60.0)));

        type_in(&mut app, &ctx, size, opens("22.4 °C"), "21.0");
        assert_eq!(app.temperature(), typed(21.0), "{w}: {:?}", app.message);
        assert!(app.temperature_sensor().is_none(), "{w}: not logged");
        app.reset_session(48_000, "first".into());
        assert_eq!(app.temperature(), typed(21.0), "{w}");
        app.reset_session(48_000, "second".into());
        assert!(
            app.temperature_sensor().is_some(),
            "{w}: the sensor's again"
        );
        assert_eq!(app.temperature(), None, "{w}");
        // The one typed for this take, changed back to the sensor.
        app.set_temperature(Some(20.0));
        let out = window(&mut app, &ctx, size, &[]);
        let at = drawn(&out, opens("Typed 20.0 °C")).unwrap().center();
        let out = window(&mut app, &ctx, size, &click(at));
        let row = drawn(&out, "USB Sensor · 22.4 °C").expect("its row");
        window(&mut app, &ctx, size, &click(row.center()));
        assert!(app.temperature_sensor().is_some(), "{w}");
        assert_eq!(app.typed_temperature_c(), None, "{w}");
    }
}

/// While a take is heard the field is live; stopped, saved and opened again
/// it has the lowest and highest logged, its menu says so, and none can be
/// typed in their place. The recording logs whatever the window does.
#[test]
fn a_take_logged_shows_its_lowest_and_highest() {
    let (mut app, base) = heard_with("logged", &[22.44, 23.0, 22.9]);
    let (ctx, size) = (themed(), Vec2::new(2560.0, 1440.0));
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    sensor_is(&app, Status::Connected, Some(24.0));
    let out = window(&mut app, &ctx, size, &[]);
    assert!(drawn(&out, "24.0 °C").is_some(), "{}", painted_text(&out));
    let figures = |app: &TimegrapherApp| app.temperature().unwrap().figures();
    assert_eq!(figures(&app), "22.4 to 23.0", "the take's so far");
    let said = app.guided_about().temperature.over.unwrap().line();
    assert_eq!(said, "Temperature: 22.4 to 23.0 °C.");

    let _ = app.bench.session.pause(31.0);
    let shows = |app: &mut TimegrapherApp| {
        let out = window(app, &ctx, size, &[]);
        let at = drawn(&out, "22.4 to 23.0 °C").unwrap_or_else(|| panic!("{}", painted_text(&out)));
        let out = window(app, &ctx, size, &click(at.center()));
        let rows = rows_from(&out, "Logged · 22.4 to 23.0 °C");
        assert_eq!(
            rows[..4],
            [
                "Logged · 22.4 to 23.0 °C",
                "Typed",
                "Not Given",
                "Find a Sensor…"
            ]
        );
        let at = drawn(&out, "Not Given").unwrap().center();
        window(app, &ctx, size, &click(at));
        assert_eq!(app.temperature().unwrap().figures(), "22.4 to 23.0");
        // The greyed Typed says why once (Walter on #4831).
        let at = drawn(&out, "Typed").unwrap().center();
        let out = window(app, &ctx, size, &[egui::Event::PointerMoved(at)]);
        let why = format!("{}.", temperature::LOGGED);
        assert!(drawn(&out, &why).is_some(), "{}", painted_text(&out));
        assert!(drawn(&out, "Type a temperature first").is_none());
        window(app, &ctx, size, &click(egui::pos2(5.0, size.y - 60.0)));
    };
    shows(&mut app);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    app.bench.session.discard_recording();
    drop(app);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    sensor_is(&app, Status::Connected, Some(25.0));
    app.bench.keeping.opened_path = saved.display().to_string();
    app.bench.session.analyse();
    shows(&mut app);
    let _ = std::fs::remove_dir_all(base);
}

/// The status bar says once that the sensor went, and lets go of it once it
/// is back; one away since the app started isn't news. An error showing
/// stays, and the fault is said after it. The recording goes on.
#[test]
fn the_status_bar_says_the_sensors_faults() {
    let (mut app, base) = heard_with("faults", &[22.4]);
    let says = |app: &mut TimegrapherApp| {
        app.sensor_faults();
        app.message_here().map(|m| m.0)
    };
    assert_eq!(says(&mut app), None);
    sensor_is(&app, Status::Unplugged, None);
    app.error("No room.".into());
    assert_eq!(says(&mut app).as_deref(), Some("No room."));
    app.message_past();
    assert_eq!(
        says(&mut app).as_deref(),
        Some("Temperature sensor unplugged")
    );
    let out = window(&mut app, &themed(), Vec2::new(2560.0, 1440.0), &[]);
    assert!(
        drawn(&out, "Temp \u{2014}").is_some(),
        "{}",
        painted_text(&out)
    );
    assert!(!app.bench.session.paused(), "still heard");
    sensor_is(&app, Status::Connected, Some(22.4));
    assert_eq!(says(&mut app), None);
    sensor_is(&app, Status::Refused, None);
    let refused = "Can't open the temperature sensor: add your user to the dialout group, \
                   then log in again";
    assert_eq!(says(&mut app).as_deref(), Some(refused));
    app.done_msg("Saved.".into());
    assert_eq!(says(&mut app).as_deref(), Some("Saved."), "said once");

    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    sensor_is(&app, Status::Unplugged, None);
    assert_eq!(says(&mut app), None, "never seen plugged in");
    let _ = std::fs::remove_dir_all(base);
}

/// While the look for a sensor runs its row says so and no look for stands
/// starts; one that found none says that. A look for stands holds it off.
#[test]
fn the_look_says_how_it_goes() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (ctx, size) = (themed(), Vec2::new(2560.0, 1440.0));
    app.probe.sensor.set(|now| now.looking = true);
    let waits = "Looking for a temperature sensor now";
    assert_eq!(app.look_refused().as_deref(), Some(waits));
    let out = window(&mut app, &ctx, size, &[]);
    let at = drawn(&out, "Temp \u{2014}").unwrap().center();
    let out = window(&mut app, &ctx, size, &click(at));
    assert!(drawn(&out, "Looking…").is_some(), "{}", painted_text(&out));
    assert!(drawn(&out, "Find a Sensor…").is_none());
    app.probe.sensor.set(|now| {
        now.looking = false;
        now.none_found = true;
    });
    assert_eq!(app.look_refused(), None);
    let out = window(&mut app, &ctx, size, &[]);
    let find = drawn(&out, "No sensor found. Look Again").expect("in the open menu");
    // Held off, it opens nothing.
    let (_looks, stands) = std::sync::mpsc::channel();
    app.stands.finding = Some(stands);
    window(&mut app, &ctx, size, &click(find.center()));
    assert!(!app.probe.sensor.now().looking);
    // The sensor found, the menu goes and the field shows it.
    app.stands.finding = None;
    app.probe.sensor.set(|now| now.none_found = false);
    sensor_is(&app, Status::Connected, Some(22.4));
    let out = window(&mut app, &ctx, size, &[]);
    assert!(drawn(&out, "22.4 °C").is_some());
    assert!(drawn(&out, "Not Given").is_none(), "{}", painted_text(&out));
    // Opened again it has room for every row.
    let at = drawn(&out, "22.4 °C").unwrap().center();
    let out = window(&mut app, &ctx, size, &click(at));
    for row in ["USB Sensor · 22.4 °C", "Not Given", "Find a Sensor…"] {
        assert!(drawn(&out, row).is_some(), "{row}: {}", painted_text(&out));
    }
}

/// No figure typed is taken for a take that has a log, nor saved with it.
#[test]
fn none_is_typed_for_a_take_logged() {
    let (mut app, base) = heard_with("logged-typed", &[22.4]);
    let (ctx, size) = (themed(), Vec2::new(2560.0, 1440.0));
    let _ = app.bench.session.pause(11.0);
    type_in(&mut app, &ctx, size, "22.4 °C", "30.0");
    assert_eq!(app.typed_temperature_c(), None);
    assert!(app.temperature_sensor().is_some(), "still logged");
    let _ = std::fs::remove_dir_all(base);
}

/// A take opened that has no temperature isn't offered the sensor's, which
/// is of now.
#[test]
fn an_opened_take_is_not_offered_the_sensor() {
    let (mut app, base) = heard_with("opened-bare", &[]);
    append_save_test_second(&mut app, 2);
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let saved = app.bench.session.saved_to().expect("saved").to_path_buf();
    app.bench.session.discard_recording();
    drop(app);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    sensor_is(&app, Status::Connected, Some(25.0));
    assert!(app.temperature_first_row().is_some(), "before it");
    app.bench.keeping.opened_path = saved.display().to_string();
    app.bench.session.analyse();
    assert_eq!(app.temperature(), None);
    assert_eq!(app.temperature_first_row(), None);
    let _ = std::fs::remove_dir_all(base);
}

/// Where the choices are in the Wind menu, its hover says why the sensor
/// gives nothing.
#[test]
fn the_wind_hover_says_why_there_is_no_reading() {
    let app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.temperature_hover(), "", "no sensor");
    sensor_is(&app, Status::Connected, None);
    let why = "\n\nNo reading from the temperature sensor in the last 10 s.";
    assert_eq!(app.temperature_hover(), why);
}

/// While stands are looked for, the row for the sensor's look is greyed and
/// its hover says why.
#[test]
fn a_look_for_stands_holds_the_sensors_off() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let (ctx, size) = (themed(), Vec2::new(2560.0, 1440.0));
    let (_looks, stands) = std::sync::mpsc::channel();
    app.stands.finding = Some(stands);
    let out = window(&mut app, &ctx, size, &[]);
    let at = drawn(&out, "Temp \u{2014}").unwrap().center();
    let out = window(&mut app, &ctx, size, &click(at));
    let find = drawn(&out, "Find a Sensor…").unwrap().center();
    window(&mut app, &ctx, size, &[egui::Event::PointerMoved(find)]);
    let out = (0..20).fold(None, |_, _| Some(window(&mut app, &ctx, size, &[])));
    let text = painted_text(&out.unwrap());
    assert!(text.contains("Looking for stands now"), "{text}");
}

/// Where the choices are in the Wind menu, an opened take that can't be
/// given a temperature has them all greyed, and each says that one reason.
#[test]
fn a_menu_greyed_whole_has_one_hover() {
    let base = std::env::temp_dir().join(format!("tg-app-temp-greyed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let toml = "[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    std::fs::write(base.join(MANIFEST), toml).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.keeping.opened_path = base.display().to_string();
    app.bench.session.analyse();
    let (ctx, size) = (themed(), Vec2::new(1000.0, 700.0));
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let out = window(&mut app, &ctx, size, &[]);
    let at = drawn(&out, &wind_box(&mut app, &out)).unwrap().center();
    let out = window(&mut app, &ctx, size, &click(at));
    let why = format!("{}.", temperature::NOT_KEPT);
    for (row, own) in [
        ("Typed", "Type a temperature first"),
        ("Find a Sensor…", FIND_HINT),
    ] {
        let at = drawn(&out, row).unwrap_or_else(|| panic!("{}", painted_text(&out)));
        // From outside the menu, so that the last row's hover has gone.
        let over = [egui::pos2(5.0, 5.0), at.center()].map(egui::Event::PointerMoved);
        let out = window(&mut app, &ctx, size, &over);
        assert!(drawn(&out, &why).is_some(), "{row}: {}", painted_text(&out));
        assert!(drawn(&out, own).is_none(), "{row}");
        let logged = format!("{}.", temperature::LOGGED);
        assert!(drawn(&out, &logged).is_none(), "{row}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A take of 40 s with a row of temperature each 10 s but the third.
fn logged_take(tag: &str, rows: &str) -> TimegrapherApp {
    let name = format!("otg-temperature-{tag}-{}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    if !rows.is_empty() {
        let text = format!("take_s,temperature_c\n{rows}");
        std::fs::write(dir.join("temperature.csv"), text).unwrap();
    }
    let app = super::super::tests::opened_recording(&dir, "audio-001.wav", 40.0);
    let _ = std::fs::remove_dir_all(&dir);
    app
}

/// What is logged in a take opened is a grey line of its own over the Paper
/// Strip, with its axis, broken where nothing was logged, and its switch
/// takes it off and brings it back (#739).
#[test]
fn the_logged_temperature_is_a_line_on_the_strip() {
    let mut app = logged_take("line", "5,22.5\n15,22.6\n35,22.8\n");
    let whole = (0.0, 40.0);
    let (lines, _) = app.strip_lines(whole, 900.0, &theme::DARK);
    let line = lines.last().unwrap();
    assert_eq!((line.name, line.short), ("Temperature", "Temp."));
    assert_eq!((line.unit, line.min_span), (" °C", 2.0));
    assert_eq!(line.color, theme::DARK.text_secondary);
    let near = |t: f64| {
        let by = |p: &&[f64; 2]| (1e6 * (p[0] - t).abs()) as i64;
        line.points.iter().min_by_key(by).unwrap()[1]
    };
    assert!((near(5.0) - 22.5).abs() < 0.05 && (near(35.0) - 22.8).abs() < 0.05);
    assert!(near(25.0).is_nan(), "{:?}", line.points);
    let ctx = themed();
    for (w, h) in [(2560.0, 1440.0), (1000.0, 900.0), (800.0, 900.0)] {
        let size = Vec2::new(w, h);
        app.bench.panes_view.overlays = [true; 3];
        let out = window(&mut app, &ctx, size, &[]);
        let named = drawn(&out, "Temp.").or(drawn(&out, "Temperature"));
        assert!(named.is_some(), "{w}: {}", painted_text(&out));
    }
    let size = Vec2::new(2560.0, 1440.0);
    window(&mut app, &ctx, size, &[]);
    let at = strip_switch(&ctx);
    let out = window(&mut app, &ctx, size, &click(at));
    assert!(!app.bench.panes_view.strip_temperature);
    assert!(drawn(&out, "Temp.").is_none());
    assert_eq!(app.strip_lines(whole, 900.0, &theme::DARK).0.len(), 3);
    window(&mut app, &ctx, size, &click(at));
    assert!(app.bench.panes_view.strip_temperature);
}

/// The rows of `s` seconds of a log, one each 10 s: what `at` gives for the
/// row of that number, none for a row left out.
fn rows_for(s: f64, at: impl Fn(i32) -> Option<f64>) -> String {
    let rows = (0..(s / 10.0) as i32).filter_map(|i| at(i).map(|c| (10 * i + 5, c)));
    rows.map(|(t, c)| format!("{t},{c}\n")).collect()
}

/// Days of temperature are thinned to what the strip can show where the
/// watch's readings have a long hole too: drawn whole there, 65 hours of it
/// took most of every frame (#4847). Its own gap still shows, and a row more
/// is drawn.
#[test]
fn days_of_temperature_are_thinned_over_a_hole_in_the_readings() {
    let days = 65.0 * 3600.0;
    let but = |i| match i {
        5000 => Some(30.0),
        i => (!(9000..9360).contains(&i)).then_some(22.5),
    };
    let mut app = logged_take("days", &rows_for(days, but));
    let like = *app.bench.results.trend.last().unwrap();
    let run = |hole: std::ops::Range<f64>| {
        let all = (0..46_800).map(|i| TrendPoint {
            t: f64::from(i) * 5.0,
            ..like
        });
        all.filter(|p| !hole.contains(&p.t)).collect()
    };
    let window = (-5.0, days);
    for hole in [0.0..0.0, 100_000.0..110_000.0] {
        app.put_trend(run(hole));
        let (lines, thinned) = app.strip_lines(window, 900.0, &theme::DARK);
        assert!(thinned);
        let points = &lines.last().unwrap().points;
        assert!(points.len() <= 900 * 8, "{}", points.len());
        assert!(points.iter().any(|p| p[1] == 30.0));
        assert!(points.iter().any(|p| p[1].is_nan()));
    }
    app.put_trend(run(0.0..0.0));
    let (before, _) = app.strip_lines(window, 900.0, &theme::DARK);
    let more = logged_take("days-more", &rows_for(days + 10.0, but));
    app.bench.take.take_temperature = more.bench.take.take_temperature.clone();
    let (after, _) = app.strip_lines(window, 900.0, &theme::DARK);
    assert!(!std::sync::Arc::ptr_eq(&before, &after));
}

/// While a take is heard its rows are drawn on the session's clock, as the
/// strip is: after a pause, where the sound went on.
#[test]
fn a_live_line_goes_on_after_a_pause() {
    let (mut app, base) = heard_with("pause", &[22.0, 22.0]);
    app.bench.session.pause(21.0).unwrap().unwrap();
    app.bench.session.resume("test").unwrap();
    app.bench.session.resumed_at(81.0);
    for i in 82..92_u32 {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(f64::from(i) - 0.5);
        app.probe.sensor.take(at, 26.0);
        append_save_test_second(&mut app, i.into());
    }
    let (lines, _) = app.strip_lines((0.0, 100.0), 900.0, &theme::DARK);
    let warm = lines.last().unwrap().points.iter().filter(|p| p[1] == 26.0);
    let at: Vec<f64> = warm.map(|p| p[0]).collect();
    assert!(
        !at.is_empty() && at.iter().all(|t| (81.0..=91.0).contains(t)),
        "{at:?}"
    );
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(base);
}

/// A long take opened that is no Power Reserve Test has its temperature in
/// the hours read from it.
#[test]
fn a_long_takes_hours_have_its_temperature() {
    let run = timegrapher_core::power_reserve::LONG_TAKE_S + 1800.0;
    let mut app = logged_take("long", &rows_for(run, |_| Some(22.5)));
    let logged = app.bench.take.take_temperature.clone();
    app.show_log(long_log(run), "long".into(), vec![], vec![]);
    app.bench.take.take_temperature = logged;
    app.bench.test.reserve = None;
    app.reserve_from_long_take();
    let hours = &app.bench.test.reserve.as_ref().unwrap().results;
    let hours = &hours.as_ref().unwrap().hours;
    assert!(hours.len() > 5);
    assert!(
        hours.iter().all(|h| h.temperature_c == Some(22.5)),
        "{hours:?}"
    );
}

/// The middle of the strip's Temperature switch, the last of those its
/// toolbar drew over the strip.
fn strip_switch(ctx: &egui::Context) -> egui::Pos2 {
    let tools = theme::tools_drawn_at(ctx);
    let at = tools
        .iter()
        .find(|t| t.0 == "Paper Strip/Draw Over the Strip");
    let at = at.unwrap_or_else(|| panic!("{tools:?}")).1;
    egui::pos2(at.right() - 13.0, at.center().y)
}

/// A take with nothing logged has no line, no axis and a switch that does
/// nothing (#739).
#[test]
fn with_no_temperature_logged_the_strip_keeps_its_room() {
    let mut app = logged_take("none", "");
    app.bench.panes_view.overlays = [true; 3];
    let (lines, _) = app.strip_lines((0.0, 40.0), 900.0, &theme::DARK);
    assert_eq!(lines.len(), 3);
    let ctx = themed();
    let size = Vec2::new(2560.0, 1440.0);
    let out = window(&mut app, &ctx, size, &[]);
    assert!(drawn(&out, "Temp.").is_none());
    let at = strip_switch(&ctx);
    window(&mut app, &ctx, size, &click(at));
    assert!(app.bench.panes_view.strip_temperature, "greyed");
}

/// Settings kept before the temperature could be drawn bring back their own
/// three switches, with the temperature's on; switched off, they stay so.
#[test]
fn older_settings_open_with_the_temperature_drawn() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let view = &mut app.bench.panes_view;
    view.overlays = [false, true, true];
    (view.strip_temperature, view.reserve_temperature) = (false, false);
    let kept = serde_json::to_value(app.settings()).unwrap();
    let back = |kept: serde_json::Value| {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.apply_settings(serde_json::from_value(kept).unwrap());
        let view = &app.bench.panes_view;
        let on = (view.strip_temperature, view.reserve_temperature);
        (view.overlays, on)
    };
    assert_eq!(back(kept.clone()), ([false, true, true], (false, false)));
    let mut older = kept;
    let gone = without(&mut older, &["strip_temperature", "reserve_temperature"]);
    assert_eq!(gone, 2, "{older}");
    assert_eq!(back(older), ([false, true, true], (true, true)));
}

/// `v` with every key of `names` taken out, and how many there were.
fn without(v: &mut serde_json::Value, names: &[&str]) -> usize {
    let Some(map) = v.as_object_mut() else {
        return 0;
    };
    let own = names.iter().filter(|n| map.remove(**n).is_some()).count();
    own + map.values_mut().map(|v| without(v, names)).sum::<usize>()
}
