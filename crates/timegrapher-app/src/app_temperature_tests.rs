//! The temperature typed in on the Listen card and kept in its take (#739).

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
