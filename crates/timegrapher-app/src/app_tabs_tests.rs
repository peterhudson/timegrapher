//! The bench tab row (#1862, M8; #3259): every station has its tab,
//! with no ×; "+" adds a station on a free microphone and opens takes;
//! Remove Station closes its station's tab, asking first while it
//! records.

use super::tests::{painted_text, quiet_input, themed};
use super::*;
use crate::settings::Tape;

/// Three inputs, a, b and c, listed; the first station on a.
fn three() -> TimegrapherApp {
    let device = |id: &str, name: &str| InputDevice {
        id: id.into(),
        name: name.into(),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    };
    let mut app = TimegrapherApp::with_devices(
        vec![
            device("coreaudio:a", "A Mic"),
            device("coreaudio:b", "B Mic"),
            device("coreaudio:c", "C Mic"),
        ],
        None,
    );
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("coreaudio:a".into());
    app
}

fn base(name: &str) -> PathBuf {
    let b = std::env::temp_dir().join(format!("otg-app-tabs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&b);
    b
}

/// The bench on show listening, its take recorded under `base`.
fn listening(app: &mut TimegrapherApp, base: &Path) {
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let (capture, _tx) = quiet_input(base);
    app.bench.recording.capture = Some(capture);
}

/// "+" offers only the microphones no station has: one picked adds a
/// station on it, whose tab shows. A microphone a station has opens
/// nothing (#3259).
#[test]
fn plus_adds_a_station_on_a_free_microphone() {
    let mut app = three();
    app.add_station();
    app.stations[1].mic = Some("coreaudio:b".into());
    app.station_tabs_settled();
    assert_eq!(app.bench_count(), 2, "every station has its tab");
    assert_eq!(app.plus_pick("coreaudio:a"), tabs::PlusPick::Held(0));
    assert_eq!(app.plus_pick("coreaudio:b"), tabs::PlusPick::Held(1));
    assert_eq!(
        app.plus_pick("coreaudio:c"),
        tabs::PlusPick::New("coreaudio:c".into())
    );
    app.plus_picked(tabs::PlusPick::Held(1));
    assert_eq!(
        (app.bench_count(), app.shown_at),
        (2, 0),
        "a held microphone opens nothing"
    );

    app.watches_view.view = View::Watches;
    app.plus_picked(app.plus_pick("coreaudio:c"));
    assert_eq!(app.stations.len(), 3);
    assert_eq!(app.stations[2].mic.as_deref(), Some("coreaudio:c"));
    assert_eq!(
        (app.bench_count(), app.shown_at, app.bench.station),
        (3, 2, 2)
    );
    assert_eq!(app.watches_view.view, View::Bench);
    assert_eq!(app.bench.recording.device.as_deref(), Some("coreaudio:c"));
    let names: Vec<String> = (0..3).map(|i| app.tab_name(i)).collect();
    assert_eq!(names, ["Station 1", "Station 2", "Station 3"]);
}

/// Every station has its tab: each station kept from the last run gets
/// one at launch, and a station added in Settings gets one too, each
/// laid out as the station kept it (#3259).
#[test]
fn every_station_has_a_tab() {
    let mut app = three();
    app.add_station();
    app.add_station();
    // Station 2 kept its own layout.
    app.bench.panes_view.show_readings = false;
    app.stations[1].panes = Some(app.bench.panes_view.kept());
    app.bench.panes_view.show_readings = true;
    assert_eq!(app.bench_count(), 1);
    // The frame's own step.
    app.station_tabs_settled();
    assert_eq!(app.bench_count(), 3);
    let stations: Vec<usize> = (0..3).map(|i| app.bench_at(i).station).collect();
    assert_eq!(stations, [0, 1, 2]);
    assert!(!app.bench_at(1).panes_view.show_readings);
    assert_eq!(app.shown_at, 0, "the tab on show stays");
    app.add_station();
    app.station_tabs_settled();
    assert_eq!(app.bench_count(), 4);
    app.station_tabs_settled();
    assert_eq!(app.bench_count(), 4, "one tab a station");
}

/// A station's tab has no ×, and × pressed on it closes nothing; a
/// take's own tab keeps its × (#3259).
#[test]
fn station_tabs_have_no_close() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    assert!(!app.closable(0) && !app.closable(1));
    app.close_tab(1);
    assert_eq!((app.bench_count(), app.confirm.clone()), (2, None));
    // On screen: hovered, Station 2's tab draws no × (its two strokes).
    let ctx = themed();
    let name = top_row_in(&ctx, &mut app, 2560.0)
        .0
        .into_iter()
        .find(|(t, _)| t == "Station 2")
        .unwrap()
        .1;
    let mut out = None;
    for _ in 0..2 {
        let input = egui::RawInput {
            events: vec![egui::Event::PointerMoved(name.center())],
            ..super::tests::screen()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let strokes = (out.unwrap().shapes.iter())
        .filter(|c| match &c.shape {
            egui::Shape::LineSegment { points, .. } => {
                (points[0].y - name.center().y).abs() < 10.0 && points[0].x > name.left()
            }
            _ => false,
        })
        .count();
    assert_eq!(strokes, 0, "a station's tab has no ×");
}

/// A tab pressed shows its bench; Watches shows the Watches view and
/// leaves the bench on show where it is.
#[test]
fn a_tab_pressed_shows_its_bench() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.tab_pressed(tabs::TabPress::Watches);
    assert_eq!((app.watches_view.view, app.shown_at), (View::Watches, 1));
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!((app.watches_view.view, app.shown_at), (View::Bench, 0));
    assert_eq!(app.bench.station, 0);
}

/// Remove Station on an idle station's card closes its tab at once,
/// without asking, and the station goes; the tab before it shows. The
/// only station stays (#3259).
#[test]
fn remove_station_closes_an_idle_tab_at_once() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.plus_picked(app.plus_pick("coreaudio:c"));
    app.remove_station_asked(1);
    assert!(app.confirm.is_none(), "nothing to ask about");
    assert_eq!((app.bench_count(), app.stations.len()), (2, 2));
    assert_eq!(app.shown_at, 0, "the tab before it shows");
    assert_eq!(app.bench_at(1).station, 1, "Station 3 moves down");
    assert_eq!(app.station_mic(1), Some("coreaudio:c"));
    app.remove_station_asked(0);
    assert_eq!((app.bench_count(), app.stations.len()), (1, 1));
    assert_eq!(app.station_mic(0), Some("coreaudio:c"));
    app.remove_station_asked(0);
    assert_eq!(app.stations.len(), 1, "the only station stays");
}

/// Remove Station on a station whose tab records asks first, in words
/// that say the station goes (Hugh 198), and closes nothing until
/// answered; Stop and Remove stops it, as quitting would, and the tab and
/// its station go (#3259).
#[test]
fn remove_station_asks_while_its_tab_records() {
    let b = base("ask");
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    listening(&mut app, &b);
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.remove_station_asked(1);
    assert_eq!(app.confirm, Some(Confirm::CloseBench));
    assert_eq!(
        (app.bench_count(), app.shown_at),
        (2, 1),
        "shown, not closed"
    );
    assert!(app.confirm_asks(&Confirm::CloseBench));
    app.bench.recording.quick_listen = false;
    let lines = question(&mut app);
    for want in [
        "Stop listening and remove this station?",
        "Station 2 is listening. Removing it stops it and closes its tab.",
        "Stop and Remove",
        "Cancel",
    ] {
        assert!(lines.iter().any(|l| l == want), "{want}: {lines:?}");
    }
    assert_eq!(app.stations.len(), 2, "kept until answered");
    app.confirm = None;
    app.close_bench_now(false);
    assert_eq!((app.bench_count(), app.stations.len()), (1, 1));
    assert!(!app.any_running(), "its input stopped");
    let _ = std::fs::remove_dir_all(&b);
}

/// A stopped Quick Listen not saved is asked about before Remove Station
/// throws it away, in the question any unsaved take gets there; Remove
/// Without Saving then takes the station (#3624).
#[test]
fn remove_station_asks_about_a_stopped_quick_listen() {
    let b = base("quick");
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    listening(&mut app, &b);
    app.bench.recording.quick_listen = true;
    hear(&mut app, 117);
    app.stop();
    assert!(!app.running() && app.quick_unsaved());
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.remove_station_asked(1);
    assert_eq!(app.confirm, Some(Confirm::CloseBench));
    assert_eq!((app.bench_count(), app.stations.len()), (2, 2));
    let lines = question(&mut app);
    for want in ["Save…", "Remove Without Saving", "Cancel"] {
        assert!(lines.iter().any(|l| l == want), "{want}: {lines:?}");
    }
    let asked = "Remove this station? Station 2's Quick Listen of 1:57 hasn't been saved and \
                 will be thrown away.";
    assert!(lines.join(" ").contains(asked), "{lines:?}");
    app.confirm = None;
    app.close_bench_now(true);
    assert_eq!((app.bench_count(), app.stations.len()), (1, 1));
    let _ = std::fs::remove_dir_all(&b);
}

/// Cancel on Remove Station's question keeps the station and its tab,
/// and a take's tab closed later takes no station with it.
#[test]
fn cancel_keeps_the_station() {
    let b = base("cancel");
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    listening(&mut app, &b);
    app.bench.recording.quick_listen = false;
    hear(&mut app, 8);
    app.stop();
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.remove_station_asked(1);
    assert_eq!(app.confirm, Some(Confirm::CloseBench));
    let ctx = themed();
    let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..super::tests::screen()
        };
        ctx.run(input, |ctx| {
            app.panels(ctx);
            app.confirm_dialog(ctx);
        })
    };
    let mut at = None;
    for _ in 0..3 {
        let out = frame(&mut app, vec![]);
        at = out.shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "Cancel" => {
                Some(t.pos + t.galley.size() / 2.0)
            }
            _ => None,
        });
    }
    let at = at.expect("the question shows Cancel");
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = frame(&mut app, vec![egui::Event::PointerMoved(at), press(true)]);
    let _ = frame(&mut app, vec![press(false)]);
    assert_eq!(app.confirm, None);
    assert_eq!((app.bench_count(), app.stations.len()), (2, 2));
    // Whatever closes next, no station goes with it.
    app.close_bench_now(true);
    assert_eq!((app.bench_count(), app.stations.len()), (1, 2));
    let _ = std::fs::remove_dir_all(&b);
}

/// The confirm question on screen, two frames in: its painted lines.
fn question(app: &mut TimegrapherApp) -> Vec<String> {
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        text = painted_text(&ctx.run(super::tests::screen(), |ctx| {
            app.panels(ctx);
            app.confirm_dialog(ctx);
        }));
    }
    text.lines().map(str::to_string).collect()
}

/// `heard` seconds more of silence into the bench on show's recorder.
fn hear(app: &mut TimegrapherApp, heard: usize) {
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * heard],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
}

/// The question before Remove Station closes a listening tab says what
/// Stop and Remove does with its sound, by the rule closing it follows: kept for the next
/// start past 5 s, thrown away at 5 s or less or from a Quick Listen, all
/// kept by a take recording into its folder.
#[test]
fn the_close_question_says_what_happens_to_the_sound() {
    let b = base("say");
    let mut app = three();
    let root = b.join("Timegrapher Data");
    std::fs::create_dir_all(&b).unwrap();
    drop(library::Library::create(&root).unwrap());
    app.use_library(Some(root));
    assert!(app.quick_listen_ready(true));
    listening(&mut app, &b);
    let lead = "Station 1 is listening. Removing it stops it and closes its tab.";
    app.bench.recording.quick_listen = false;
    assert_eq!(
        app.close_bench_text(),
        lead,
        "nothing heard: nothing to say"
    );
    hear(&mut app, 3);
    assert_eq!(
        app.close_bench_text(),
        format!("{lead} The 0:03 of sound not saved will be thrown away."),
    );
    assert!(!app.exit_keeps(false), "5 s or less is thrown away");
    hear(&mut app, 5);
    assert_eq!(
        app.close_bench_text(),
        format!("{lead} The 0:08 of sound not saved is offered again at the next start."),
    );
    assert!(app.exit_keeps(false));
    app.bench.recording.quick_listen = true;
    assert_eq!(
        app.close_bench_text(),
        format!("{lead} The Quick Listen sound hasn't been saved and will be thrown away."),
    );
    assert!(!app.exit_keeps(false));
    // Saved, a Quick Listen records into its take as it goes.
    app.save_again();
    app.wait_for_save();
    assert!(app.streams());
    assert_eq!(
        app.close_bench_text(),
        format!("{lead} The take keeps all it has recorded."),
    );
    app.close_bench_now(false);
    let _ = std::fs::remove_dir_all(&b);
}

/// A tab's hover names what it listens to, or its station's microphone,
/// or where to pick one: never the menu's "Choose a Microphone".
#[test]
fn a_tabs_hover_names_its_microphone_or_where_to_pick_one() {
    let mut app = three();
    app.add_station();
    app.stations[1].mic = None;
    app.add_bench(1);
    assert_eq!(
        app.tab_hint(1),
        "Pick Station 2's microphone in Settings › Stations. Not listening."
    );
    assert_eq!(app.tab_hint(0), "Station 1 on A Mic. Not listening.");
    let b = base("hint");
    listening(&mut app, &b);
    app.bench.recording.source_label = "A Mic".into();
    assert_eq!(app.tab_hint(0), "Station 1 is listening to A Mic.");
    app.stop();
    let _ = std::fs::remove_dir_all(&b);
}

/// The tab row draws Watches, each bench's tab by its station's name and
/// "+", in the window's top row.
#[test]
fn the_tab_row_names_each_bench() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.stations[1].name = "Datejust".into();
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        text = painted_text(&ctx.run(super::tests::screen(), |ctx| app.panels(ctx)));
    }
    for t in ["Watches", "Station 1", "Datejust", "+"] {
        assert!(text.lines().any(|l| l == t), "{t} missing: {text}");
    }
}

/// The tab on show is tinted its station's colour, and only it: the
/// others keep the row's fill, a hovered one the plain hover fill. The
/// name on show is in the text colour, and no name is in its station's
/// colour (#3225).
#[test]
fn only_the_tab_on_show_is_tinted_its_stations_colour() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.stations[1].name = "Datejust".into();
    let ctx = themed();
    let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..super::tests::screen()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    let _ = frame(&mut app, vec![]);
    let mut out = frame(&mut app, vec![]);
    let mut want = None;
    let _ = ctx.run(super::tests::screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let tint = |t| stations::tab_tint(ui, stations::tape(ui, t));
            let p = theme::pal(ui);
            want = Some((
                tint(Tape::Blue),
                tint(Tape::Orange),
                p.text,
                p.control_hover,
            ));
        });
    });
    let (blue, orange, text, hover) = want.unwrap();
    let fills = |out: &egui::FullOutput| -> Vec<Color32> {
        (out.shapes.iter())
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r) => Some(r.fill),
                _ => None,
            })
            .collect()
    };
    // Station 1's, then Datejust's: each name's colour and place.
    let names: Vec<(Color32, egui::Pos2)> = ["Station 1", "Datejust"]
        .iter()
        .filter_map(|n| {
            out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == *n => {
                    Some((t.galley.job.sections[0].format.color, t.pos))
                }
                _ => None,
            })
        })
        .collect();
    assert_eq!(app.stations[1].colour, Some(Tape::Orange));
    let f = fills(&out);
    assert!(f.contains(&orange), "the tab on show isn't tinted");
    assert!(!f.contains(&blue), "a tab not on show is tinted");
    assert!(names.len() == 2 && names[0].0 != names[1].0, "{names:?}");
    assert!(names.iter().any(|n| n.0 == text), "{names:?}");
    // The icon on the tab on show is in the text colour, over the tint;
    // a tab not on show keeps its station's colour (Hugh 205, Vernon 368).
    let marked = crate::app::stations::marked;
    let tape = crate::app::stations::tape_in;
    assert!(marked(&out, "Datejust", text), "the icon on show");
    assert!(!marked(&out, "Datejust", tape(Tape::Orange)));
    assert!(
        marked(&out, "Station 1", tape(Tape::Blue)),
        "a tab not on show"
    );
    // Hovered, Station 1's tab takes the hover fill, never its tint.
    let at = names[0].1 + Vec2::new(4.0, 4.0);
    for _ in 0..2 {
        out = frame(&mut app, vec![egui::Event::PointerMoved(at)]);
    }
    let f = fills(&out);
    assert!(f.contains(&hover), "Station 1's tab isn't hovered");
    assert!(!f.contains(&blue), "a hovered tab not on show is tinted");
}

/// The top row painted `wide` wide: its text with where each sits, and
/// the right edge of the rightmost icon (the gear's).
fn top_row(app: &mut TimegrapherApp, wide: f32) -> (Vec<(String, egui::Rect)>, f32) {
    top_row_in(&themed(), app, wide)
}

/// [`top_row`] in `ctx`, which keeps what earlier frames left.
fn top_row_in(
    ctx: &egui::Context,
    app: &mut TimegrapherApp,
    wide: f32,
) -> (Vec<(String, egui::Rect)>, f32) {
    let mut shapes = Vec::new();
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(wide, 600.0),
            )),
            ..Default::default()
        };
        shapes = ctx.run(input, |ctx| app.panels(ctx)).shapes;
    }
    row_of(&shapes)
}

/// The top row in a frame's `shapes`, as [`top_row`] gives it.
pub(super) fn row_of(shapes: &[egui::epaint::ClippedShape]) -> (Vec<(String, egui::Rect)>, f32) {
    let text: Vec<(String, egui::Rect)> = shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect();
    let file = text.iter().find(|(t, _)| t == "File").expect("File").1;
    let on_row = |r: &egui::Rect| (r.center().y - file.center().y).abs() < 4.0;
    // An icon's strokes: small, off the row's text.
    let icons = shapes
        .iter()
        .filter(|c| !matches!(c.shape, egui::Shape::Text(_)))
        .map(|c| c.shape.visual_bounding_rect())
        .filter(|r| r.is_positive() && r.width() < 30.0 && on_row(r))
        .map(|r| r.right())
        .fold(0.0, f32::max);
    (text.into_iter().filter(|(_, r)| on_row(r)).collect(), icons)
}

/// Every control on the top row is inside `wide`, the gear included.
pub(super) fn fits(row: &(Vec<(String, egui::Rect)>, f32), wide: f32) {
    let (text, gear) = row;
    let tests = text
        .iter()
        .find(|(t, _)| t.starts_with("Tests"))
        .unwrap_or_else(|| panic!("Tests missing: {text:?}"));
    assert!(
        *gear > tests.1.right(),
        "the gear after Tests: {gear} {text:?}"
    );
    assert!(*gear <= wide, "the gear off the window: {gear} {text:?}");
    for (t, r) in text {
        assert!(r.right() <= wide, "{t} off the window: {text:?}");
    }
}

/// The bench tabs' text on the row: each station's, its own.
fn tab_texts(app: &TimegrapherApp, row: &[(String, egui::Rect)]) -> Vec<String> {
    let watches = row
        .iter()
        .filter(|(t, _)| t == "Watches")
        .map(|(_, r)| r.left())
        .fold(0.0, f32::max);
    row.iter()
        .filter(|(t, r)| r.left() > watches && t.starts_with(['S', '…']))
        .map(|(t, _)| t.clone())
        .take(app.bench_count())
        .collect()
}

/// At 800 wide, the app's narrowest, the top row keeps every control in
/// the window, the gear included, with 2, 3 and 6 stations and one
/// listening: names are cut keeping their last word, each tab ends with
/// its own number, no two read the same, and tabs past the room are
/// listed in "+", the tab on show kept. Wide, names are whole.
#[test]
fn the_top_row_fits_800_wide_however_many_tabs() {
    let b = base("fit");
    let mut app = three();
    listening(&mut app, &b);
    app.bench.recording.source_label = "A Mic".into();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    let (wide, _) = top_row(&mut app, 1440.0);
    assert_eq!(tab_texts(&app, &wide), ["Station 1", "Station 2"]);
    for stations in [2, 3, 6] {
        while app.bench_count() < stations {
            app.add_station();
            let s = app.stations.len() - 1;
            app.stations[s].mic = None;
            app.add_bench(s);
        }
        for shown in [0, stations - 1] {
            app.tab_pressed(tabs::TabPress::Bench(shown));
            let row = top_row(&mut app, 800.0);
            fits(&row, 800.0);
            let texts = tab_texts(&app, &row.0);
            assert!(!texts.is_empty(), "{:?}", row.0);
            for (a, t) in texts.iter().enumerate() {
                assert!(!texts[..a].contains(t), "two read {t}: {texts:?}");
                let n = t.rsplit(' ').next().unwrap();
                assert!(n.parse::<usize>().is_ok(), "{t} ends with its number");
            }
            let on_show = format!(" {}", shown + 1);
            assert!(
                texts.iter().any(|t| t.ends_with(&on_show)),
                "the tab on show stays: {texts:?}"
            );
            let folded = stations - texts.len();
            let plus = if folded > 0 {
                format!("+ {folded}")
            } else {
                "+".into()
            };
            assert!(row.0.iter().any(|(t, _)| *t == plus), "{plus}: {:?}", row.0);
        }
    }
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.stop();
    let _ = std::fs::remove_dir_all(&b);
}

/// The pane icons fold before any name is cut, whatever width the window
/// had before: at 1040 wide (1000 before the stations' icons, #3225),
/// three stations' names are whole after a frame at 1280 and after one
/// at 800, and the row is the same.
#[test]
fn icons_fold_before_names_are_cut() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.plus_picked(app.plus_pick("coreaudio:c"));
    let mut rows = Vec::new();
    for before in [1280.0, 800.0] {
        let ctx = themed();
        let _ = top_row_in(&ctx, &mut app, before);
        let row = top_row_in(&ctx, &mut app, 1040.0);
        fits(&row, 1040.0);
        assert_eq!(
            tab_texts(&app, &row.0),
            ["Station 1", "Station 2", "Station 3"],
            "after {before}: {:?}",
            row.0
        );
        rows.push(row.0.into_iter().map(|(t, _)| t).collect::<Vec<_>>());
    }
    assert_eq!(rows[0], rows[1]);
}

/// Two tabs never read the same: where cutting would leave "Left Bench"
/// and "Lower Bench" both "… Bench" (890 wide), one folds into "+".
#[test]
fn two_tabs_never_read_the_same() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.stations[0].name = "Left Bench".into();
    app.stations[1].name = "Lower Bench".into();
    for wide in [800.0, 890.0] {
        let (row, _) = top_row(&mut app, wide);
        let texts: Vec<_> = row
            .iter()
            .filter(|(t, _)| t.ends_with("Bench"))
            .map(|(t, _)| t.clone())
            .collect();
        assert!(!texts.is_empty(), "{row:?}");
        for (a, t) in texts.iter().enumerate() {
            assert!(!texts[..a].contains(t), "two read {t}: {row:?}");
        }
    }
}

/// The tab row folds in one direction as the window widens (#3354):
/// three stations, each on show in turn, 800 to 1000 wide in 2 pt
/// steps. No tab reads less than "Stat… 1" (no "… 1"), no fewer tabs
/// are drawn at a wider window, and while the same number are drawn
/// the tab on show never reads fewer letters of its name. Where three
/// tabs would only fit as "… 1", one folds into "+".
#[test]
fn a_tab_keeps_four_letters_and_more_as_the_window_widens() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.plus_picked(app.plus_pick("coreaudio:c"));
    // The letters of a tab's name before its number: "Stat… 1" has 4.
    let letters = |t: &str| {
        t.rsplit_once(' ')
            .map_or(0, |(h, _)| h.trim_end_matches('…').chars().count())
    };
    for shown in 0..3 {
        app.tab_pressed(tabs::TabPress::Bench(shown));
        let on_show = format!(" {}", shown + 1);
        let mut was: Option<(usize, usize, f32)> = None;
        for step in 0..=100 {
            let wide = 800.0 + 2.0 * step as f32;
            let (row, _) = top_row(&mut app, wide);
            let texts = tab_texts(&app, &row);
            for t in &texts {
                assert!(!t.starts_with('…'), "{t} at {wide}: {texts:?}");
                assert!(letters(t) >= 4, "{t} at {wide}: {texts:?}");
            }
            let t = texts
                .iter()
                .find(|t| t.ends_with(&on_show))
                .unwrap_or_else(|| panic!("the tab on show at {wide}: {texts:?}"));
            let now = (texts.len(), letters(t), wide);
            if let Some((tabs, read, at)) = was {
                assert!(now.0 >= tabs, "{texts:?} at {wide}: {tabs} tabs at {at}");
                assert!(
                    now.0 > tabs || now.1 >= read,
                    "{t} at {wide} reads less than {read} letters at {at}"
                );
            }
            was = Some(now);
        }
    }
}

/// A name is cut keeping its last word whole, down to "… {last word}";
/// one of one word is not cut.
#[test]
fn a_cut_name_keeps_its_last_word() {
    let w = |t: &str| t.chars().count() as f32;
    assert_eq!(tabs::cut_name("Station 12", 99.0, &w), "Station 12");
    assert_eq!(tabs::cut_name("Station 12", 7.0, &w), "Sta… 12");
    assert_eq!(tabs::cut_name("Station 12", 1.0, &w), "… 12");
    assert_eq!(
        tabs::cut_name("Grandfather's Datejust", 15.0, &w),
        "Grand… Datejust"
    );
    assert_eq!(tabs::cut_name("Datejust", 3.0, &w), "Datejust");
}

/// "+" sets the microphone picked on the station it adds, not the first
/// free one.
#[test]
fn plus_adds_a_station_on_the_microphone_picked() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:c"));
    assert_eq!(app.station_mic(1), Some("coreaudio:c"));
    assert_eq!(
        app.plus_pick("coreaudio:b"),
        tabs::PlusPick::New("coreaudio:b".into())
    );
}

/// "+" says System default may be one of the other microphones it offers,
/// on Linux, where it is an entry of its own; with every microphone taken
/// it says that alone (#3462).
#[test]
fn plus_says_system_default_may_be_another_microphone() {
    let mut app = three();
    let menu = |app: &mut TimegrapherApp| {
        let ctx = themed();
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.free_mics_menu(ui));
        });
        painted_text(&out)
    };
    let note = "System default may be one of these microphones.";
    let text = menu(&mut app);
    assert!(text.contains("B Mic") && !text.contains(note), "{text}");
    let ids = ["alsa:hw:CARD=A,DEV=0", "alsa:default"];
    app.devices.truncate(ids.len());
    for (d, id) in app.devices.iter_mut().zip(ids) {
        d.id = id.into();
    }
    app.bench.recording.device = Some(ids[0].into());
    assert!(menu(&mut app).contains(note));
    app.add_station();
    app.stations[1].mic = Some(ids[1].into());
    let text = menu(&mut app);
    assert!(text.contains(tabs::EVERY_MIC_HAS_A_STATION), "{text}");
    assert!(!text.contains(note), "{text}");
}

/// Station 2's tab listening, then stopped with 8 s not saved, a watch's
/// take (not a Quick Listen); Station 1 on show.
fn stopped_unsaved(b: &Path) -> TimegrapherApp {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    listening(&mut app, b);
    app.bench.recording.quick_listen = false;
    hear(&mut app, 8);
    app.stop();
    app.tab_pressed(tabs::TabPress::Bench(0));
    app
}

/// Remove Station on a station whose tab is not listening but holds
/// sound not saved asks, and keeps the tab until answered; Close Without
/// Saving closes it, and the station goes.
#[test]
fn remove_station_asks_while_its_tab_holds_sound_not_saved() {
    let b = base("unsaved");
    let mut app = stopped_unsaved(&b);
    app.remove_station_asked(1);
    assert_eq!(app.confirm, Some(Confirm::CloseBench));
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    assert!(app.confirm_asks(&Confirm::CloseBench));
    let lines = question(&mut app);
    for want in [
        "Remove this station without saving?",
        "Save…",
        "Remove Without Saving",
        "Cancel",
    ] {
        assert!(lines.iter().any(|l| l == want), "{want}: {lines:?}");
    }
    assert!(!lines.iter().any(|l| l.contains("Close")), "{lines:?}");
    app.confirm = None;
    app.confirmed(Confirm::CloseBench, &themed());
    assert_eq!(app.bench_count(), 1, "Remove Without Saving closes it");
    assert_eq!(app.stations.len(), 1);
    let _ = std::fs::remove_dir_all(&b);
}

/// Once its sound is saved, Remove Station closes its tab without
/// asking.
#[test]
fn remove_station_on_a_saved_tab_closes_without_asking() {
    let b = base("saved");
    let mut app = three();
    let root = b.join("Timegrapher Data");
    std::fs::create_dir_all(&b).unwrap();
    drop(library::Library::create(&root).unwrap());
    app.use_library(Some(root));
    app.plus_picked(app.plus_pick("coreaudio:b"));
    assert!(app.quick_listen_ready(true));
    listening(&mut app, &b);
    hear(&mut app, 8);
    app.stop();
    app.save_again();
    app.wait_for_save();
    assert!(!app.confirm_asks(&Confirm::CloseBench));
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.remove_station_asked(1);
    assert_eq!(app.confirm, None);
    assert_eq!((app.bench_count(), app.stations.len()), (1, 1));
    let _ = std::fs::remove_dir_all(&b);
}

/// Stop and Remove keeps what the question says it keeps: 8 s of a
/// watch's take not saved stays for the next start to offer back.
#[test]
fn stop_and_close_keeps_the_sound_for_the_next_start() {
    let b = base("keep");
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    listening(&mut app, &b);
    app.bench.recording.quick_listen = false;
    hear(&mut app, 8);
    assert!(app.close_bench_text().contains("offered again"));
    let dir = app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .dir()
        .to_path_buf();
    app.close_bench_now(false);
    assert_eq!(app.bench_count(), 1);
    assert!(dir.exists(), "kept for the next start");
    let _ = std::fs::remove_dir_all(&b);
}

/// Remove Station's question on screen: Stop and Remove for a listening
/// tab, the unsaved question's Remove Without Saving for a stopped one.
#[test]
fn the_close_question_on_screen_by_whether_it_listens() {
    let b = base("screen");
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    listening(&mut app, &b);
    app.bench.recording.quick_listen = false;
    hear(&mut app, 8);
    let ctx = themed();
    let shown = |app: &mut TimegrapherApp| {
        app.confirm = Some(Confirm::CloseBench);
        app.station_removing = Some(1);
        let mut text = String::new();
        for _ in 0..2 {
            text = painted_text(&ctx.run(super::tests::screen(), |ctx| {
                app.panels(ctx);
                app.confirm_dialog(ctx);
            }));
        }
        text
    };
    let text = shown(&mut app);
    assert!(text.contains("Stop and Remove"), "{text}");
    assert!(!text.contains("Remove Without Saving"), "{text}");
    app.stop();
    let text = shown(&mut app);
    assert!(text.contains("Remove Without Saving"), "{text}");
    assert!(!text.contains("Stop and Remove"), "{text}");
    let _ = std::fs::remove_dir_all(&b);
}

/// The tab row's fit counts each station's icon (#3225): three
/// stations' names, whole from 1000 wide, are cut at 980, where they
/// would fit without their icons, and the row stays in the window.
#[test]
fn the_tab_row_budgets_each_stations_icon() {
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.plus_picked(app.plus_pick("coreaudio:c"));
    let whole = top_row(&mut app, 1000.0);
    assert_eq!(
        tab_texts(&app, &whole.0),
        ["Station 1", "Station 2", "Station 3"]
    );
    let row = top_row(&mut app, 980.0);
    fits(&row, 980.0);
    let texts = tab_texts(&app, &row.0);
    assert_eq!(texts.len(), 3, "{:?}", row.0);
    assert!(texts.iter().all(|t| t.contains('…')), "{texts:?}");
}

/// The Stand icon leaves the bar at a width where, with it, any tab on
/// show would read less than its whole name (Hugh 211, Vernon 387 on
/// #3345). Decided by the width and every name, never by the station on
/// show or its stand, so switching never moves the bar.
#[test]
fn the_stand_icon_leaves_the_bar_before_a_tab_name_is_cut() {
    let ctx = themed();
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.plus_picked(app.plus_pick("coreaudio:c"));
    app.show_bench(0);
    app.station_mut().stand = Some(crate::app::stand_row::tests::sim_stand(1));
    let on = |ctx: &egui::Context| TimegrapherApp::stand_on_bar(ctx);
    // 800: the tab on show whole beside "+ 2", as on main, and no icon.
    let row = top_row_in(&ctx, &mut app, 800.0);
    fits(&row, 800.0);
    assert_eq!(tab_texts(&app, &row.0), ["Station 1"]);
    assert!(row.0.iter().any(|(t, _)| t == "+ 2"), "{:?}", row.0);
    assert!(!on(&ctx));
    // At 1000 three names are whole only without it, as on main.
    let row = top_row_in(&ctx, &mut app, 1000.0);
    assert_eq!(
        tab_texts(&app, &row.0),
        ["Station 1", "Station 2", "Station 3"]
    );
    assert!(!on(&ctx));
    for w in [1024.0, 2560.0] {
        top_row_in(&ctx, &mut app, w);
        assert!(on(&ctx), "at {w}");
    }
    // A station with a stand and one without: the same bar.
    for w in [800.0, 1000.0] {
        app.show_bench(0);
        let a = top_row_in(&ctx, &mut app, w);
        let was = on(&ctx);
        app.show_bench(1);
        assert!(app.stand_pane_off());
        let b = top_row_in(&ctx, &mut app, w);
        assert_eq!(a.1, b.1, "the gear moved at {w}");
        assert_eq!(was, on(&ctx), "at {w}");
    }
    // The narrowest width keeping the icon, with each station on show.
    let leaves = |app: &mut TimegrapherApp| -> Vec<u32> {
        (0..3)
            .map(|i| {
                app.show_bench(i);
                let w = (800..1100)
                    .step_by(2)
                    .find(|&w| {
                        top_row_in(&ctx, app, w as f32);
                        on(&ctx)
                    })
                    .expect("on the bar by 1100");
                // There, beside the icon, the tab on show is whole
                // (Vernon 387 on #3345).
                let row = top_row_in(&ctx, app, w as f32);
                let name = app.tab_name(i);
                assert!(
                    row.0.iter().any(|(t, _)| *t == name),
                    "{name} at {w}: {:?}",
                    row.0
                );
                w
            })
            .collect()
    };
    let short = leaves(&mut app);
    assert!(short.iter().all(|&w| w == short[0]), "{short:?}");
    app.stations[2].name = "Bench by the window".into();
    let long = leaves(&mut app);
    assert!(long.iter().all(|&w| w == long[0]), "{long:?}");
    assert!(long[0] > short[0], "{short:?} {long:?}");
}

/// Opening a test pane never moves the bar (Hugh 211 on #3362): at 800
/// with two default stations, the tab row and the gear read the same with
/// no test pane open and with one, "Tests ⏷" with no count, "Station 1"
/// whole. Before, "Tests (1)" cut the tab on show to "S… 1".
#[test]
fn opening_a_test_pane_never_moves_the_bar() {
    let ctx = themed();
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    app.show_bench(0);
    for p in Pane::TESTS {
        app.show_pane(p, false);
    }
    let closed = top_row_in(&ctx, &mut app, 800.0);
    app.show_pane(Pane::PowerReserve, true);
    assert!(pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::PowerReserve
    ));
    let open = top_row_in(&ctx, &mut app, 800.0);
    fits(&open, 800.0);
    assert_eq!(tab_texts(&app, &open.0), ["Station 1"], "{:?}", open.0);
    assert!(open.0.iter().any(|(t, _)| t == "Tests ⏷"), "{:?}", open.0);
    assert_eq!(closed.0, open.0);
    assert_eq!(closed.1, open.1, "the gear moved");
}

/// A question asked from Settings shows above it: Remove Station's, Delete
/// Plan…'s, Delete Report…'s and Choose…'s list, though the click that asks lands in one frame, so
/// Settings is lifted with it, and Settings was last above (#3452, #3485).
#[test]
fn a_question_asked_from_settings_shows_above_it() {
    let b = base("over-settings");
    let mut app = three();
    app.plus_picked(app.plus_pick("coreaudio:b"));
    listening(&mut app, &b);
    // Heard until the end: a sender let go would end the input.
    let (capture, _tx) = quiet_input(&b);
    app.bench.recording.capture = Some(capture);
    app.bench.recording.quick_listen = false;
    app.settings_tab = Some(Tab::Stations);
    let ctx = themed();
    let mut window = eframe::Frame::_new_kittest();
    let mut frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let size = egui::vec2(1600.0, 1000.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| eframe::App::update(app, ctx, &mut window))
    };
    let press = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    // Where Settings has nothing to press.
    let idle = egui::pos2(800.0, 900.0);
    type Ask = fn(&mut TimegrapherApp);
    let asks: [(&str, Ask, Ask); 4] = [
        (
            "confirm",
            |a| a.remove_station_asked(1),
            |a| a.confirm = None,
        ),
        (
            "delete plan",
            |a| a.card_asked("Overnight", plan_cards::CardAsk::Delete),
            |a| a.plans.deleting = None,
        ),
        (
            "delete report",
            |a| a.report_asked("Summary", report_cards::ReportAsk::Delete),
            |a| a.reports.deleting = None,
        ),
        (
            "choose printed",
            |a| a.report_asked("Summary", report_cards::ReportAsk::Choose),
            |a| a.reports.choosing = None,
        ),
    ];
    let centre = egui::pos2(800.0, 500.0);
    let on_top = |ctx: &egui::Context| ctx.layer_id_at(centre).map(|l| l.id);
    for (id, ask, answered) in asks {
        // Asked and answered with Settings shut, then asked again from
        // Settings: the question opened last, though it was there first.
        app.settings_tab = None;
        ask(&mut app);
        for _ in 0..3 {
            frame(&mut app, Vec::new());
        }
        answered(&mut app);
        for _ in 0..3 {
            frame(&mut app, Vec::new());
        }
        app.settings_tab = Some(Tab::Stations);
        for _ in 0..3 {
            frame(&mut app, Vec::new());
        }
        ask(&mut app);
        for _ in 0..3 {
            frame(&mut app, Vec::new());
        }
        assert_eq!(on_top(&ctx), Some(egui::Id::new(id)), "asked before");
        answered(&mut app);
        frame(&mut app, Vec::new());
        // Asked and answered once, then Settings pressed.
        ask(&mut app);
        for _ in 0..3 {
            frame(&mut app, Vec::new());
        }
        answered(&mut app);
        frame(&mut app, Vec::new());
        frame(&mut app, vec![egui::Event::PointerMoved(idle)]);
        frame(&mut app, vec![press(idle, true)]);
        frame(&mut app, vec![press(idle, false)]);
        assert_eq!(on_top(&ctx), Some(egui::Id::new("settings")), "{id}");
        // The whole click in the frame that asks.
        ask(&mut app);
        frame(&mut app, vec![press(idle, true), press(idle, false)]);
        for _ in 0..3 {
            frame(&mut app, Vec::new());
        }
        assert_eq!(on_top(&ctx), Some(egui::Id::new(id)));
        assert!(app.settings_tab.is_some(), "Settings stays open under it");
        answered(&mut app);
        for _ in 0..2 {
            frame(&mut app, Vec::new());
        }
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
}
