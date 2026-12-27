//! Starting a take on a free station from Watches (#1862, M9): a watch
//! clicked while the bench on show listens only shows its page (#3489),
//! New Take starts it on a free station, and with several stations Power Reserve Test
//! asks which.

use super::tests::{painted_text, queued_capture, themed};
use super::*;
use timegrapher_core::calibre_store::{CustomCalibre, UserCalibres};

/// Two inputs, a and b, a Watches folder holding Pepsi and Seiko, the
/// first station on a with its tab on show and Unsorted Takes picked, a
/// second station on b with no tab.
fn two(tag: &str) -> (TimegrapherApp, PathBuf) {
    let base = std::env::temp_dir().join(format!("otg-free-station-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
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
        ],
        None,
    );
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("coreaudio:a".into());
    app.add_station();
    app.stations[1].mic = Some("coreaudio:b".into());
    app.use_library(Some(base.join("Timegrapher Data")));
    for name in ["Pepsi", "Seiko"] {
        app.watches_view.watch_form = Some(watches::Form {
            watch: library::Watch::new(name),
            new: true,
            error: None,
        });
        app.save_watch_form();
    }
    app.pick_unsorted();
    app.watches_view.view = View::Watches;
    (app, base)
}

fn watch_id(app: &TimegrapherApp, name: &str) -> String {
    match &app.library {
        Ok(Some(l)) => l
            .watches
            .iter()
            .find(|e| e.watch.name == name)
            .unwrap()
            .watch
            .id
            .clone(),
        _ => panic!("no library"),
    }
}

/// The watch whose page the Watches view shows.
fn page(app: &TimegrapherApp) -> Option<String> {
    app.watches_view.shown().watch
}

/// The first station's bench, on show, listening to Pepsi.
fn pepsi_listening(app: &mut TimegrapherApp, base: &Path) -> std::sync::mpsc::Sender<Event> {
    app.list_pick(watch_id(app, "Pepsi"));
    let tx = queued_capture(app, base);
    assert!(app.running());
    tx
}

/// Seiko clicked in the list while the first station listens to Pepsi
/// only shows its page: the station on show stays, with Pepsi picked.
/// New Take there starts Seiko on the second station, whose tab is added,
/// and the first goes on listening (#3489, Hugh 211). Back on the first
/// station's tab, Pepsi's page shows.
#[test]
fn a_watch_picked_while_the_bench_listens_goes_to_a_free_station() {
    let (mut app, base) = two("pick");
    let _tx = pepsi_listening(&mut app, &base);
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.message = None;
    app.list_pick(seiko.clone());
    assert_eq!(app.message, None, "nothing refused");
    assert_eq!((app.bench_count(), app.shown_station()), (1, Some(0)));
    assert_eq!(app.watches_view.view, View::Watches, "the view stays");
    assert_eq!(page(&app).as_deref(), Some(seiko.as_str()));
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    assert!(app.running() && app.bench.take.watch == "Pepsi");
    assert_eq!(app.new_take_why(), None);
    assert_eq!(
        app.new_take_on_words().as_deref(),
        Some("On Station 2 · B Mic")
    );
    app.new_take_on(NewTake::Positions, None);
    assert_eq!((app.bench_count(), app.shown_station()), (2, Some(1)));
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(seiko.as_str()));
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    let first = app.bench_at(0);
    assert!(first.running(), "the first goes on listening");
    assert_eq!(first.picked.watch.as_deref(), Some(pepsi.as_str()));
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!(page(&app).as_deref(), Some(pepsi.as_str()));
}

/// With no station free (the second has no microphone), another watch
/// clicked over a take listening still shows its page, with nothing
/// refused; New Take there says every station is busy (#3489, Hugh 211).
#[test]
fn with_no_free_station_the_pick_is_refused_as_before() {
    let (mut app, base) = two("none-free");
    app.stations[1].mic = None;
    let _tx = pepsi_listening(&mut app, &base);
    let seiko = watch_id(&app, "Seiko");
    app.message = None;
    app.list_pick(seiko.clone());
    assert_eq!(app.message, None);
    assert_eq!(page(&app), Some(seiko));
    assert_eq!((app.bench_count(), app.shown_station()), (1, Some(0)));
    assert_eq!(
        app.new_take_why().as_deref(),
        Some("No station is free. Stop a take, or pick a microphone in +.")
    );
    app.new_take_on(NewTake::Positions, None);
    assert_eq!((app.bench_count(), app.shown_station()), (1, Some(0)));
    assert!(app.running() && app.bench.take.watch == "Pepsi");
}

/// A station with a tab but no microphone picked isn't free (Hugh 158):
/// New Take doesn't name it, and the question greys it with why.
#[test]
fn a_tab_with_no_microphone_is_not_free() {
    let (mut app, base) = two("tab-no-mic");
    assert_eq!(app.add_bench(1), Some(1));
    app.with_bench(1, |a| a.bench.recording.device = None);
    let _tx = pepsi_listening(&mut app, &base);
    let why = "Station 2 has no microphone. Pick one in Settings › Stations.";
    assert_eq!(app.station_busy(1).as_deref(), Some(why));
    assert_eq!(app.free_stations(), Vec::<usize>::new());
    assert_eq!(app.new_take_on_words(), None);
    assert_eq!(app.station_rows()[1].busy.as_deref(), Some(why));
    // Shown, it isn't either: the System Default may be Station 1's (#4376).
    app.show_bench(1);
    assert_eq!(app.station_busy(1).as_deref(), Some(why));
}

/// With one station, New Take's words are the Bench's as before: busy
/// while it listens, nothing said beside the title while it is free.
#[test]
fn one_station_keeps_the_benchs_words() {
    let base = std::env::temp_dir().join(format!("otg-free-station-one-{}", std::process::id()));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(app.new_take_why(), None);
    assert_eq!(app.new_take_on_words(), None);
    assert!(!app.reserve_asks());
    let _tx = queued_capture(&mut app, &base);
    assert_eq!(app.new_take_why(), app.watches_busy().map(str::to_string));
    assert!(app.new_take_why().is_some());
}

/// A watch one station listens to isn't started again on another: New
/// Take on its page names the station listening.
#[test]
fn new_take_on_a_watch_listening_names_its_station() {
    let (mut app, base) = two("listening");
    let _tx = pepsi_listening(&mut app, &base);
    assert_eq!(
        app.new_take_why().as_deref(),
        Some("Station 1 is listening to this watch.")
    );
    // From the second station, the same watch's page says the same.
    app.show_station(1);
    app.list_pick(watch_id(&app, "Seiko"));
    app.list_pick(watch_id(&app, "Pepsi"));
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(
        app.new_take_why().as_deref(),
        Some("Station 1 is listening to this watch.")
    );
}

/// The free stations: the bench on show's first, then those with a tab,
/// then the rest; a station listening, or with no tab and no
/// microphone, isn't free. Beside New Take's title, the first one.
#[test]
fn the_free_stations_come_in_one_order() {
    let (mut app, base) = two("order");
    app.add_station();
    app.stations[2].mic = None;
    assert_eq!(app.add_bench(1), Some(1));
    assert_eq!(app.free_stations(), vec![0, 1]);
    assert_eq!(
        app.new_take_on_words().as_deref(),
        Some("On Station 1 · A Mic")
    );
    assert_eq!(
        app.station_busy(2).as_deref(),
        Some("Station 3 has no microphone. Pick one in Settings › Stations.")
    );
    app.stations[2].mic = Some("coreaudio:c".into());
    app.show_bench(1);
    assert_eq!(app.free_stations(), vec![1, 0, 2]);
    let _tx = app.with_bench(0, |a| queued_capture(a, &base));
    assert_eq!(app.free_stations(), vec![1, 2]);
    assert_eq!(
        app.station_busy(0).as_deref(),
        Some("Station 1 is listening.")
    );
}

/// Power Reserve Test asks which station with several: each station
/// in the list, named with its microphone, the busy one greyed with why.
/// The one picked shows, with the watch picked on it, and the test is
/// set up there.
#[test]
fn power_reserve_sets_up_on_the_station_picked() {
    let (mut app, base) = two("reserve");
    let pepsi = watch_id(&app, "Pepsi");
    app.list_pick(pepsi.clone());
    assert!(app.reserve_asks());
    let rows = app.station_rows();
    let titles: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r.title.as_str(), r.mic.as_str()))
        .collect();
    assert_eq!(titles, [("Station 1", "A Mic"), ("Station 2", "B Mic")]);
    assert!(rows.iter().all(|r| r.busy.is_none()));
    app.new_take_on(NewTake::PowerReserve, Some(1));
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(app.watches_view.view, View::Bench);
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    assert_eq!(app.ready_test(), Some(NewTake::PowerReserve));
    assert_eq!(app.bench.take.watch, "Pepsi");
    // The first station, now listening, is greyed in the question.
    app.show_bench(0);
    let _tx = queued_capture(&mut app, &base);
    let rows = app.station_rows();
    assert_eq!(rows[0].busy.as_deref(), Some("Station 1 is listening."));
}

/// "Which station?" says what picking a free one sets up, by the test's
/// own name (Vernon 273 on #3113).
#[test]
fn which_station_names_the_test_it_sets_up() {
    assert_eq!(
        free_station::station_hover("Station 2", NewTake::TestPlan),
        "Open Station 2's tab and set the Test Plan up there"
    );
    assert_eq!(
        free_station::station_hover("Station 2", NewTake::PowerReserve),
        "Open Station 2's tab and set the Power Reserve Test up there"
    );
}

/// Test Plan (A8, #3062) is New Take's sixth button, last, with its
/// caption and hover; like Power Reserve Test it asks which station
/// with several (a plan needs the station with the stand), and the one
/// picked shows with the Test Plan pane set up for the watch.
#[test]
fn test_plan_asks_which_station_and_sets_the_plan_up_there() {
    let last = NEW_TAKES[NEW_TAKES.len() - 1];
    assert_eq!(
        last,
        (
            NewTake::TestPlan,
            "Test Plan",
            "A saved plan's steps one after another, the stand turning the watch for each, \
             each step's take saved into the watch",
            "Several tests, on a stand"
        )
    );
    let asking: Vec<NewTake> = (NEW_TAKES.iter().map(|t| t.0))
        .filter(|&k| free_station::asks_station(k))
        .collect();
    assert_eq!(asking, [NewTake::PowerReserve, NewTake::TestPlan]);
    let (mut app, _base) = two("plan");
    let pepsi = watch_id(&app, "Pepsi");
    app.list_pick(pepsi.clone());
    assert!(app.reserve_asks());
    app.new_take_on(NewTake::TestPlan, Some(1));
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(app.watches_view.view, View::Bench);
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    assert_eq!(app.ready_test(), Some(NewTake::TestPlan));
    assert!(pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::TestPlan
    ));
    assert_eq!(app.bench.take.watch, "Pepsi");
}

/// With one station, Test Plan sets the plan up on the Bench at once, as
/// the Positions Test button does.
#[test]
fn with_one_station_test_plan_sets_the_plan_up_at_once() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(!app.reserve_asks());
    app.new_take_on(NewTake::TestPlan, None);
    assert_eq!(app.ready_test(), Some(NewTake::TestPlan));
    assert_eq!(app.watches_view.view, View::Bench);
    assert!(pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::TestPlan
    ));
}

/// A take's own tab on show: New Take starts on the first free station,
/// moving to its tab; with none free it stays greyed with the take tab's
/// refusal, which points to +.
#[test]
fn new_take_from_a_take_tab_starts_on_a_free_station() {
    let (mut app, base) = two("take-tab");
    let pepsi = watch_id(&app, "Pepsi");
    let i = app.add_take_bench(&base.join("a take"));
    app.show_bench(i);
    app.watches_view.pick_again(watches_view::Picked {
        watch: Some(pepsi.clone()),
        unsorted: false,
    });
    assert_eq!(app.shown_station(), None);
    assert_eq!(app.new_take_why(), None);
    app.new_take_on(NewTake::Positions, None);
    assert_eq!(app.shown_station(), Some(0));
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    // None free: greyed, and a press says why.
    app.leave_ready_test();
    app.stations[1].mic = None;
    let _tx = queued_capture(&mut app, &base);
    app.show_bench(i);
    assert_eq!(
        app.new_take_why().as_deref(),
        Some(bench::TAKE_TAB_LISTENS_NOT)
    );
    app.message = None;
    app.new_take_on(NewTake::Positions, None);
    assert_eq!(app.shown_station(), None, "nothing moved");
    assert_eq!(
        app.message.as_ref().map(|(m, _)| m.as_str()),
        Some(bench::TAKE_TAB_LISTENS_NOT)
    );
}

/// In the Watches view, Power Reserve Test with several stations opens
/// its question instead of starting; picking a station there sets the
/// test up on it. Beside New Take's title, the station it starts on.
#[test]
fn the_power_reserve_button_asks_which_station() {
    let (mut app, _base) = two("button");
    app.list_pick(watch_id(&app, "Pepsi"));
    let ctx = themed();
    let frame = |app: &mut TimegrapherApp, t: f64, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            time: Some(t),
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1280.0, 900.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.watch_pane(ui));
        })
    };
    let at = |out: &egui::FullOutput, text: &str| {
        out.shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{text} not drawn:\n{}", painted_text(out)))
    };
    let click = |at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(at), button(true), button(false)]
    };
    frame(&mut app, 0.0, Vec::new());
    let out = frame(&mut app, 0.5, Vec::new());
    assert!(painted_text(&out).contains("On Station 1 · A Mic"));
    let reserve = at(&out, "Power Reserve Test");
    frame(&mut app, 1.0, click(reserve));
    assert_eq!(app.ready_test(), None, "asked, not started");
    let out = frame(&mut app, 1.5, Vec::new());
    assert!(painted_text(&out).contains(free_station::WHICH_STATION));
    let second = at(&out, "Station 2 · B Mic");
    frame(&mut app, 2.0, click(second));
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(app.ready_test(), Some(NewTake::PowerReserve));
}

/// A click on the Unsorted Takes row while the bench on show listens on
/// Unsorted (a Quick Listen) shows its page: nothing moves, nothing is
/// said, as a watch's own row does (Vernon 262).
#[test]
fn unsorted_clicked_while_its_quick_listen_listens_stays() {
    let (mut app, base) = two("unsorted-own");
    let _tx = queued_capture(&mut app, &base);
    assert!(app.watches_view.unsorted_open && app.watches_view.watch_open.is_none());
    app.message = None;
    app.unsorted_clicked();
    assert_eq!((app.bench_count(), app.shown_station()), (1, Some(0)));
    assert_eq!(app.message, None);
    assert!(app.watches_view.unsorted_open);
}

/// A test set up on a station not on show, waiting for Start Test, keeps
/// that station busy, and its watch is that test's (Walter 194): New Take
/// goes past it to a free station, and on the test's watch names it. The bench on show's own set-up test stays New
/// Take's to replace.
#[test]
fn a_test_set_up_on_another_station_keeps_it_busy() {
    let (mut app, base) = two("set-up");
    let dynamic = "Station 2 has a Dynamic Poise Test set up.";
    app.add_station();
    app.stations[2].mic = Some("coreaudio:c".into());
    let pepsi = watch_id(&app, "Pepsi");
    app.list_pick(pepsi.clone());
    app.new_take_on(NewTake::PowerReserve, Some(1));
    assert_eq!(app.ready_test(), Some(NewTake::PowerReserve));
    assert_eq!(app.free_stations().first(), Some(&1), "its own: free");
    app.show_bench(0);
    app.watches_view.view = View::Watches;
    app.list_pick(watch_id(&app, "Seiko"));
    let _tx = queued_capture(&mut app, &base);
    app.list_pick(pepsi.clone());
    assert_eq!(app.shown_station(), Some(0), "only its page shows");
    assert_eq!(app.free_stations(), [2], "past the set-up station");
    assert_eq!(
        app.station_busy(1).as_deref(),
        Some("Station 2 has a Power Reserve Test set up.")
    );
    assert_eq!(
        app.new_take_why().as_deref(),
        Some("Station 2 has a Power Reserve Test set up for this watch.")
    );
    // The question greys it with why.
    assert_eq!(
        app.station_rows()[1].busy.as_deref(),
        Some("Station 2 has a Power Reserve Test set up.")
    );
    let set_up = app.bench_at(1);
    assert_eq!(set_up.test.test_ready, Some(NewTake::PowerReserve));
    assert_eq!(set_up.picked.watch.as_deref(), Some(pepsi.as_str()));
    // Each test by its New Take name.
    app.with_bench(1, |a| a.bench.test.test_ready = Some(NewTake::Poise));
    assert_eq!(app.station_busy(1).as_deref(), Some(dynamic));
}

/// A take opened and being read on `app`'s bench on show.
fn reading(app: &mut TimegrapherApp) {
    let (_tx, rx) = std::sync::mpsc::channel();
    app.bench.recording.batch = Some(Batch {
        rx,
        progress: Default::default(),
        cancel: Default::default(),
        duration_s: None,
        label: String::new(),
        started: Instant::now(),
        files: 1,
        first: String::new(),
        last: String::new(),
        stretches: Vec::new(),
        settles: Vec::new(),
        order_note: None,
    });
}

/// A station reading a take isn't free (Vernon 262): another watch
/// picked over a take listening is refused, and the reading is left
/// alone.
#[test]
fn a_station_reading_a_take_is_not_free() {
    let (mut app, base) = two("reading");
    assert_eq!(app.add_bench(1), Some(1));
    app.with_bench(1, reading);
    let _tx = pepsi_listening(&mut app, &base);
    assert_eq!(
        app.station_busy(1).as_deref(),
        Some("Station 2 is reading a take.")
    );
    app.message = None;
    app.list_pick(watch_id(&app, "Seiko"));
    assert_eq!((app.bench_count(), app.shown_station()), (2, Some(0)));
    assert_eq!(app.message, None);
    assert_eq!(app.free_stations(), Vec::<usize>::new());
    assert!(app.bench_at(1).recording.batch.is_some());
}

/// A pick on a station reading a take, or on a take's own tab, stays
/// where it is (Vernon 262).
#[test]
fn a_pick_moves_only_while_the_bench_on_show_listens() {
    let (mut app, base) = two("no-move");
    reading(&mut app);
    app.list_pick(watch_id(&app, "Seiko"));
    assert_eq!((app.bench_count(), app.shown_station()), (1, Some(0)));
    app.bench.recording.batch = None;
    let i = app.add_take_bench(&base.join("a take"));
    app.show_bench(i);
    app.list_pick(watch_id(&app, "Pepsi"));
    assert_eq!((app.bench_count(), app.shown_at), (2, i));
    assert_eq!(app.shown_station(), None);
}

/// New Take on a free station whose bench holds another watch's take
/// with marks not saved (Vernon 262): that station shows with the
/// question asked, and nothing starts until it is answered.
#[test]
fn new_take_waits_for_the_free_stations_question() {
    let (mut app, base) = two("asks");
    let pepsi = watch_id(&app, "Pepsi");
    let pepsi_dir = match &app.library {
        Ok(Some(l)) => l.find("Pepsi").unwrap().dir.clone(),
        _ => panic!("no library"),
    };
    assert_eq!(app.add_bench(1), Some(1));
    app.with_bench(1, |a| {
        let take = pepsi_dir.join(library::TAKES).join("2026-12-10 09.00");
        a.bench.keeping.opened_path = take.display().to_string();
        a.bench.session.set_state(session::State::Analysed);
        a.bench.take.opened_masks = Some(Vec::new());
        a.bench.take.masked = vec![(1.0, 2.0)];
        a.watches_view.pick_again(watches_view::Picked {
            watch: Some(pepsi.clone()),
            unsorted: false,
        });
        assert!(a.needs_save_confirmation());
    });
    let _tx = queued_capture(&mut app, &base);
    let seiko = watch_id(&app, "Seiko");
    app.watches_view.pick_again(watches_view::Picked {
        watch: Some(seiko.clone()),
        unsorted: false,
    });
    app.new_take_on(NewTake::Positions, None);
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(app.confirm, Some(Confirm::PickWatch(Some(seiko))));
    assert!(!app.running());
    assert_eq!(app.bench.test.test_ready, None, "nothing set up yet");
}

/// A busy station's row in "Which station?" is greyed (Vernon 262): a
/// click on it sets nothing up.
#[test]
fn a_busy_row_in_the_question_is_greyed() {
    let rows = [
        free_station::StationRow {
            station: 0,
            title: "Station 1".into(),
            mic: "A Mic".into(),
            busy: Some("Station 1 is listening.".into()),
        },
        free_station::StationRow {
            station: 1,
            title: "Station 2".into(),
            mic: "B Mic".into(),
            busy: None,
        },
    ];
    let ctx = themed();
    let picked = std::cell::RefCell::new(Vec::new());
    let frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(600.0, 400.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                picked.borrow_mut().extend(free_station::station_menu(
                    ui,
                    &rows,
                    NewTake::PowerReserve,
                ));
            });
        })
    };
    let out = frame(Vec::new());
    let at = |text: &str| {
        out.shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .unwrap()
    };
    let (busy, free) = (at("Station 1 · A Mic"), at("Station 2 · B Mic"));
    let click = |at: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(at), button(true), button(false)]
    };
    frame(click(busy));
    frame(Vec::new());
    assert!(picked.borrow().is_empty(), "the busy row did nothing");
    frame(click(free));
    assert_eq!(*picked.borrow(), [1], "the free row picks");
}

/// The Unsorted row clicked while the bench on show listens to a watch
/// shows Unsorted Takes, and nothing moves (#3489, Hugh 211): the
/// listening station keeps its watch, nothing refused.
#[test]
fn unsorted_clicked_over_a_watch_listening_shows_its_page() {
    let (mut app, base) = two("unsorted-move");
    let _tx = pepsi_listening(&mut app, &base);
    app.message = None;
    app.unsorted_clicked();
    assert_eq!((app.bench_count(), app.shown_station()), (1, Some(0)));
    assert_eq!(app.watches_view.shown(), watches_view::Picked::UNSORTED);
    assert_eq!(app.message, None);
    let pepsi = watch_id(&app, "Pepsi");
    assert_eq!(app.watches_view.watch_open, Some(pepsi));
    assert!(app.running() && app.bench.take.watch == "Pepsi");
}

/// `seconds` of a 28800 bph watch sent as a microphone sends it, heard,
/// then Stop: the take is saved into the watch picked, and the save is
/// written.
fn heard_and_stopped(app: &mut TimegrapherApp, base: &Path, seconds: f64) {
    use timegrapher_core::synth::{generate, SynthConfig};
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    let tx = queued_capture(app, base);
    let cfg = SynthConfig {
        duration_s: seconds,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    for (k, b) in audio.samples.chunks(960).enumerate() {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(1000 + 20 * k as u64);
        tx.send(Event::Audio(capture::Block {
            samples: b.to_vec(),
            at,
        }))
        .unwrap();
    }
    let i = app.shown_at;
    while app.pump_bench(i).unwrap() > 0 {}
    app.stop_listening();
    // The saves and the asks waiting on them, done as the frames do them.
    while app.bench.keeping.saving.is_some() || !app.bench.keeping.after_save.is_empty() {
        app.wait_for_save();
        app.run_after_save();
    }
    assert!(!app.running());
    assert!(app.bench.recording.live.is_some(), "a take on show");
}

/// Walter 197 on #3104: the first station listens to Pepsi; Seiko,
/// picked on the second, is heard and stopped there, its take saved in
/// Seiko's folder. Pepsi picked then in the list, with the second
/// station's bench behind the Watches view, puts Seiko's take away, as
/// a take of another watch always is (#1303): the bench never shows
/// Seiko's take under Pepsi's name. The first station goes on listening
/// to Pepsi, and New Take on Pepsi's page names it.
#[test]
fn a_watch_another_station_listens_to_puts_a_free_benchs_take_away() {
    let (mut app, base) = two("relabel");
    let _tx = pepsi_listening(&mut app, &base);
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.show_station(1);
    app.list_pick(seiko.clone());
    heard_and_stopped(&mut app, &base.join("b"), 12.0);
    let held = app.take_held().expect("saved into its take");
    assert!(held.starts_with(base.join("Timegrapher Data").join("Seiko")));
    app.list_pick(pepsi.clone());
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    assert!(app.bench.recording.live.is_none(), "Seiko's take put away");
    assert_eq!(app.take_held(), None);
    assert!(app.bench_at(0).running(), "the first goes on listening");
    assert_eq!(
        app.bench_at(0).picked.watch.as_deref(),
        Some(pepsi.as_str())
    );
    assert_eq!(
        app.new_take_why().as_deref(),
        Some("Station 1 is listening to this watch.")
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// With one station, the same: a take heard, stopped and saved into
/// Seiko stays when Seiko is picked again, and is put away when Pepsi
/// is picked in the Watches list, so the card and the status bar never
/// name Pepsi over Seiko's take (#3104, #1303).
#[test]
fn a_stopped_take_is_put_away_when_another_watch_is_picked() {
    let base =
        std::env::temp_dir().join(format!("otg-free-station-one-stop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(base.join("Timegrapher Data")));
    for name in ["Pepsi", "Seiko"] {
        app.watches_view.watch_form = Some(watches::Form {
            watch: library::Watch::new(name),
            new: true,
            error: None,
        });
        app.save_watch_form();
    }
    app.watches_view.view = View::Watches;
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.list_pick(seiko.clone());
    heard_and_stopped(&mut app, &base, 12.0);
    let held = app.take_held();
    app.list_pick(seiko.clone());
    assert!(app.bench.recording.live.is_some(), "its own watch keeps it");
    assert_eq!(app.take_held(), held);
    app.list_pick(pepsi.clone());
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    assert!(app.bench.recording.live.is_none(), "Seiko's take put away");
    assert_eq!(app.take_held(), None);
    // So does a watch added with New Watch… (#3049).
    heard_and_stopped(&mut app, &base, 12.0);
    app.watches_view.watch_form = Some(watches::Form {
        watch: library::Watch::new("Other"),
        new: true,
        error: None,
    });
    app.save_watch_form();
    assert!(app.bench.recording.live.is_none(), "Pepsi's take put away");
    assert_eq!(app.take_held(), None);
    assert_eq!(app.named_watch(), Some(("Other".into(), true)));
    let _ = std::fs::remove_dir_all(&base);
}

/// Walter 198 on #3109: the first station listens to Pepsi; Seiko goes
/// to the second station, then Pepsi is picked there too. The second
/// station's Listen is greyed and refused with the Watches page's words,
/// so one watch is never heard on two microphones at once. With Seiko
/// picked there instead, it listens.
#[test]
fn listen_is_refused_for_a_watch_another_station_listens_to() {
    let (mut app, base) = two("second-take");
    let _tx = pepsi_listening(&mut app, &base);
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.show_station(1);
    app.list_pick(seiko.clone());
    assert_eq!(app.listen_refused(), None, "Seiko may listen here");
    app.list_pick(pepsi.clone());
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(app.watches_view.watch_open.as_deref(), Some(pepsi.as_str()));
    let why = "Station 1 is listening to this watch.";
    assert_eq!(app.listen_refused().as_deref(), Some(why));
    app.message = None;
    app.new_take(NewTake::Listen, false);
    assert!(!app.running() && !app.opening_input(), "no second take");
    assert_eq!(app.message.as_ref().map(|(m, _)| m.as_str()), Some(why));
    app.message = None;
    app.start_microphone();
    assert!(!app.running() && !app.opening_input());
    assert_eq!(app.message.as_ref().map(|(m, _)| m.as_str()), Some(why));
    // The first station's tab, listening, doesn't keep the refusal said.
    app.show_bench(0);
    assert_eq!(app.message, None);
    assert_eq!(
        app.listen_refused(),
        None,
        "Station 1 isn't refused by its own listening"
    );
    app.show_bench(1);
    // Seiko picked back on the second station isn't refused: Listen goes
    // on to open its input (none in a test, so that says it can't).
    app.list_pick(seiko);
    assert_eq!(app.listen_refused(), None);
    app.new_take(NewTake::Listen, false);
    let said = app.message.as_ref().map(|(m, _)| m.as_str()).unwrap_or("");
    assert!(said.starts_with("Can't open the input."), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// The Listen button on the second station, with Pepsi picked there while
/// the first station listens to it, is greyed: a press does nothing and
/// says nothing (Vernon 272). With Seiko picked there instead, the same
/// press goes on to listen.
#[test]
fn listen_is_greyed_for_a_watch_another_station_listens_to() {
    let (mut app, base) = two("greyed");
    let _tx = pepsi_listening(&mut app, &base);
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.show_station(1);
    app.list_pick(pepsi);
    let ctx = themed();
    let frame = |app: &mut TimegrapherApp, t: f64, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            time: Some(t),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.listen_go(ui, None));
        });
    };
    let at = egui::pos2(8.0 + LISTEN_BUTTON / 2.0, 8.0 + LISTEN_BUTTON / 2.0);
    let press = vec![
        egui::Event::PointerMoved(at),
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Default::default(),
        },
        egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        },
    ];
    app.message = None;
    frame(&mut app, 0.0, Vec::new());
    frame(&mut app, 1.0, Vec::new());
    frame(&mut app, 2.0, press.clone());
    assert_eq!(app.message, None, "greyed: the press did nothing");
    assert!(!app.running() && !app.opening_input());
    // Seiko picked there: the same press listens (no input in a test, so
    // it says it can't open one).
    app.list_pick(seiko);
    frame(&mut app, 3.0, Vec::new());
    frame(&mut app, 4.0, press);
    let said = app.message.as_ref().map(|(m, _)| m.as_str()).unwrap_or("");
    assert!(said.starts_with("Can't open the input."), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Station 1 listens to Pepsi; the second station, on show, hears a Quick
/// Listen.
fn quick_listen_beside_pepsi(
    tag: &str,
) -> (TimegrapherApp, PathBuf, [std::sync::mpsc::Sender<Event>; 2]) {
    let (mut app, base) = two(tag);
    let first = pepsi_listening(&mut app, &base.join("a"));
    app.show_station(1);
    app.pick_unsorted();
    assert!(app.quick_listen_ready(true));
    app.bench.session.listen();
    let mut r = Recorder::start(&base.join("unsaved"), app.info("", 48000, 16)).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 5],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    let second = queued_capture(&mut app, &base.join("b"));
    assert!(app.running() && app.bench.recording.quick_listen);
    app.message = None;
    (app, base, [first, second])
}

/// A Quick Listen heard on one station isn't kept in a watch another
/// station listens to, whichever way it is picked (#3451): the same words
/// as Listen's, and it goes on as a Quick Listen. A watch no station
/// listens to takes it; so does Pepsi, once Station 1 has stopped.
#[test]
fn a_quick_listen_is_not_kept_in_a_watch_another_station_listens_to() {
    let (mut app, base, _tx) = quick_listen_beside_pepsi("keep-taken");
    let pepsi = watch_id(&app, "Pepsi");
    type Pick = fn(&mut TimegrapherApp, String);
    let ways: [(&str, Pick); 2] = [
        ("the card's title menu", |a, id| {
            a.line_pick(Some(id), false)
        }),
        ("Keep in a Watch", |a, id| a.keep_into(&id)),
    ];
    for (way, pick) in ways {
        app.message = None;
        pick(&mut app, pepsi.clone());
        assert_eq!(
            app.message.as_ref().map(|(m, _)| m.as_str()),
            Some("Station 1 is listening to this watch."),
            "{way}"
        );
        assert!(app.running() && app.bench.recording.quick_listen, "{way}");
        assert_eq!(app.watches_view.watch_open, None, "{way}");
        assert_eq!(app.bench.take.watch, "", "{way}");
    }
    // The words answered that press: not said on the other station's tab.
    app.show_bench(0);
    assert_eq!(app.message, None);
    app.show_bench(1);
    app.with_bench(0, |a| a.bench.recording.capture = None);
    assert!(!app.bench_at(0).running());
    app.line_pick(Some(pepsi.clone()), false);
    assert_eq!(app.bench.take.watch, "Pepsi");
    // Its own watch, heard here, is not another station's.
    assert_eq!(app.taken_why(&pepsi), None);
    drop((app, _tx));
    let _ = std::fs::remove_dir_all(&base);

    // Pepsi's refusal isn't said over Seiko, kept while heard or picked
    // once stopped.
    for heard in [true, false] {
        let (mut app, base, _tx) = quick_listen_beside_pepsi("keep-free");
        let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
        app.line_pick(Some(pepsi), false);
        assert!(app.message.is_some());
        if heard {
            app.line_pick(Some(seiko), false);
            assert!(app.running() && !app.bench.recording.quick_listen);
            assert_eq!(app.bench.take.watch, "Seiko");
        } else {
            app.bench.recording.capture = None;
            app.pick_watch(&seiko);
        }
        assert_eq!(app.message, None, "heard: {heard}");
        drop((app, _tx));
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Once stopped, a Quick Listen can be kept in a watch another station
/// listens to (#3451): it is one watch's past take, not a second station
/// listening. It is saved into the watch, and nothing is refused.
#[test]
fn a_stopped_quick_listen_is_kept_in_a_watch_another_station_listens_to() {
    let (mut app, base, _tx) = quick_listen_beside_pepsi("keep-stopped");
    let pepsi = watch_id(&app, "Pepsi");
    app.stop_listening();
    assert!(!app.running() && app.bench.recording.quick_listen);
    assert!(app.taken_why(&pepsi).is_some(), "Station 1 still listens");
    app.keep_into(&pepsi);
    while app.bench.keeping.saving.is_some() || !app.bench.keeping.after_save.is_empty() {
        app.wait_for_save();
        app.run_after_save();
    }
    assert_eq!(app.bench.take.watch, "Pepsi");
    let takes = base.join("Timegrapher Data").join("Pepsi").join("takes");
    let kept = app.take_held().expect("saved into its take");
    assert!(kept.starts_with(&takes) && kept.is_dir(), "{kept:?}");
    let said = app.message.as_ref().map_or("", |(m, _)| m.as_str());
    assert!(!said.contains("is listening to this watch"), "{said}");
    assert!(app.bench_at(0).running(), "Station 1 goes on listening");
    drop((app, _tx));
    let _ = std::fs::remove_dir_all(&base);
}

type DrawMenu = fn(&mut TimegrapherApp, &mut egui::Ui);

/// The card's title menu, and the Save menu (its button, to be opened).
const KEEP_MENUS: [(&str, DrawMenu); 2] = [
    ("title", |a, ui| a.watch_line_menu(ui, false)),
    ("save", |a, ui| a.save_menu(ui, 32.0)),
];

/// One frame of a menu: the words drawn, and where.
fn menu_pass(
    ctx: &egui::Context,
    time: f64,
    app: &mut TimegrapherApp,
    draw: DrawMenu,
    events: Vec<egui::Event>,
) -> Vec<(String, egui::Pos2)> {
    let input = egui::RawInput {
        time: Some(time),
        events,
        ..Default::default()
    };
    let out = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| draw(app, ui));
    });
    let words = |c: &egui::epaint::ClippedShape| match &c.shape {
        egui::Shape::Text(t) => Some((
            t.galley.text().to_string(),
            t.galley.rect.translate(t.pos.to_vec2()).center(),
        )),
        _ => None,
    };
    out.shapes.iter().filter_map(words).collect()
}

fn click_at(pos: egui::Pos2) -> Vec<egui::Event> {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![egui::Event::PointerMoved(pos), button(true), button(false)]
}

/// The two menus that keep a Quick Listen still heard in a watch, drawn:
/// Pepsi, which Station 1 listens to, is greyed with why in its hover and
/// a click on it does nothing; Seiko can be clicked (#3451).
#[test]
fn a_watch_another_station_listens_to_is_greyed_in_both_menus() {
    let why = "Station 1 is listening to this watch.";
    for (menu, draw) in KEEP_MENUS {
        let (mut app, base, _tx) = quick_listen_beside_pepsi(&format!("menu-{menu}"));
        let ctx = themed();
        let mut time = 0.0;
        let mut pass = |app: &mut TimegrapherApp, events| {
            time += 0.25;
            menu_pass(&ctx, time, app, draw, events)
        };
        pass(&mut app, Vec::new());
        if menu == "save" {
            pass(&mut app, click_at(egui::pos2(24.0, 24.0)));
        }
        let drawn = pass(&mut app, Vec::new());
        let at = |name: &str| drawn.iter().find(|t| t.0 == name).expect(menu).1;
        let (pepsi, seiko) = (at("Pepsi"), at("Seiko"));
        for (over, says) in [(seiko, KEEP_HEARD_HINT), (pepsi, why)] {
            pass(&mut app, vec![egui::Event::PointerMoved(over)]);
            let said = (0..8).any(|_| pass(&mut app, Vec::new()).iter().any(|t| t.0 == says));
            assert!(said, "{menu}: {says}");
        }
        app.message = None;
        pass(&mut app, click_at(pepsi));
        assert_eq!(app.message, None, "{menu}: greyed, the click did nothing");
        assert!(app.bench.recording.quick_listen, "{menu}");
        // Off Pepsi, so its hover covers nothing; a menu the click closed
        // is opened again.
        pass(
            &mut app,
            vec![egui::Event::PointerMoved(egui::pos2(24.0, 24.0))],
        );
        pass(&mut app, Vec::new());
        if !pass(&mut app, Vec::new()).iter().any(|t| t.0 == "Seiko") {
            pass(&mut app, click_at(egui::pos2(24.0, 24.0)));
            pass(&mut app, Vec::new());
        }
        pass(&mut app, click_at(seiko));
        assert_eq!(app.bench.take.watch, "Seiko", "{menu}");
        drop((app, _tx));
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// With nothing heard on the station on show, both menus leave Pepsi live
/// while Station 1 listens to it (#3451). The title menu of a station with
/// no take says it is taken, and picks it: Listen is then refused. The
/// Save menu keeps the stopped Quick Listen in it.
#[test]
fn a_watch_another_station_listens_to_can_be_picked_with_nothing_heard() {
    let why = "Station 1 is listening to this watch.";
    for (menu, draw) in KEEP_MENUS {
        let (mut app, base, _tx) = if menu == "title" {
            let (mut app, base) = two("idle-title");
            let tx = pepsi_listening(&mut app, &base);
            let seiko = watch_id(&app, "Seiko");
            app.show_station(1);
            app.list_pick(seiko);
            (app, base, vec![tx])
        } else {
            let (mut app, base, tx) = quick_listen_beside_pepsi("idle-save");
            app.stop_listening();
            (app, base, Vec::from(tx))
        };
        assert_eq!(app.shown_station(), Some(1), "{menu}");
        assert!(!app.running() && app.bench_at(0).running(), "{menu}");
        let ctx = themed();
        let mut time = 0.0;
        let mut pass = |app: &mut TimegrapherApp, events| {
            time += 0.25;
            menu_pass(&ctx, time, app, draw, events)
        };
        pass(&mut app, Vec::new());
        if menu == "save" {
            pass(&mut app, click_at(egui::pos2(24.0, 24.0)));
        }
        let drawn = pass(&mut app, Vec::new());
        let pepsi = drawn.iter().find(|t| t.0 == "Pepsi").expect(menu).1;
        if menu == "title" {
            pass(&mut app, vec![egui::Event::PointerMoved(pepsi)]);
            let said = (0..8).any(|_| pass(&mut app, Vec::new()).iter().any(|t| t.0 == why));
            assert!(said, "its hover says it is taken");
        }
        pass(&mut app, click_at(pepsi));
        if menu == "title" {
            let id = watch_id(&app, "Pepsi");
            assert_eq!(app.watches_view.watch_open, Some(id), "picked");
            app.message = None;
            app.new_take(NewTake::Listen, false);
            assert!(!app.running() && !app.opening_input());
            assert_eq!(app.message.as_ref().map(|(m, _)| m.as_str()), Some(why));
        } else {
            assert_eq!(app.bench.take.watch, "Pepsi", "kept");
        }
        drop((app, _tx));
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A custom calibre renamed in Settings stays the calibre of its watches,
/// in their files and on each station set to it, so after a restart too;
/// deleted, they keep the lift angle and beat rate it last gave, not those
/// saved when it was picked. A watch that can't be written is named, with
/// why (#3556, Hugh 211).
#[test]
fn a_custom_calibre_renamed_or_deleted_is_followed_in_every_watch_and_station() {
    type Custom = timegrapher_core::calibre_store::CustomCalibre;
    let custom = |name: &str, lift: f64| -> Custom {
        let text = format!(r#"{{"name":"{name}","bph":28800,"lift_angle_deg":{lift}}}"#);
        serde_json::from_str(&text).unwrap()
    };
    const WATCHES: [&str; 2] = ["Pepsi", "Seiko"];
    let (mut app, base) = two("follow-calibre");
    let root = base.join("Timegrapher Data");
    app.cal.user.custom = vec![custom("Rn A", 44.0)];
    for (s, name) in WATCHES.into_iter().enumerate() {
        let mut w = library::Watch::new(name);
        w.id = watch_id(&app, name);
        (w.calibre, w.lift, w.bph) = (Some("Rn A".into()), Some(44.0), Some(28800));
        match &mut app.library {
            Ok(Some(l)) => l.update(&w).unwrap(),
            _ => panic!("no library"),
        }
        app.show_station(s);
        app.pick_watch(&w.id);
        assert_eq!(app.bench.take.calibre, "Rn A");
    }
    let on = |app: &TimegrapherApp| -> Vec<(String, f64, Option<u32>)> {
        let of =
            |b: &crate::app::bench::Bench| (b.take.calibre.clone(), b.take.lift_deg, b.take.bph);
        app.benches().map(of).collect()
    };
    // The app started again: what each watch picked is read with.
    let restarted = |user: &[Custom]| {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.cal.user.custom = user.to_vec();
        app.use_library(Some(root.clone()));
        WATCHES.map(|name| {
            app.pick_watch(&watch_id(&app, name));
            on(&app).remove(0)
        })
    };

    // Its lift edited to 60 since, then renamed.
    app.cal.user.custom = vec![custom("Rn B", 60.0)];
    let renamed = calibre_ui::Change {
        renamed: Some("Rn B".into()),
        was: Some(custom("Rn A", 60.0)),
        ..Default::default()
    };
    // A take on the bench has the new name in its session file too.
    let info = app.info("Seiko", 48000, 16);
    let recorder = Recorder::start(&base.join("scratch"), info).unwrap();
    let session = recorder.dir().join("session.json");
    app.bench.session.recorder = Some(recorder);
    app.calibre_changed("Rn A", &renamed);
    assert_eq!(app.message, None);
    app.bench.session.recorder = None;
    let session = std::fs::read_to_string(session).unwrap();
    assert!(session.contains("Rn B"), "{session}");
    assert!(on(&app).iter().all(|b| b.0 == "Rn B"), "{:?}", on(&app));
    let read = ("Rn B".to_string(), 60.0, Some(28800));
    assert_eq!(restarted(&app.cal.user.custom), [read.clone(), read]);

    app.cal.user.custom.clear();
    let deleted = calibre_ui::Change {
        deleted: true,
        was: Some(custom("Rn B", 60.0)),
        ..Default::default()
    };
    let files = WATCHES.map(|name| root.join(name).join("watch.toml"));
    let before = files.clone().map(|f| std::fs::read(f).unwrap());
    app.calibre_changed("Rn B", &deleted);
    assert_eq!(app.message, None);
    let read = (String::new(), 60.0, Some(28800));
    assert_eq!(on(&app), [read.clone(), read.clone()]);
    assert_eq!(restarted(&[]), [read.clone(), read]);

    // Files that can't be read or written: folders in their place.
    for (blocked, line) in [
        (1, "Couldn't update Pepsi's calibre"),
        (2, "Couldn't update the calibre of 2 watches: Pepsi, Seiko"),
    ] {
        for (f, was) in files.iter().zip(&before) {
            let _ = std::fs::remove_dir(f);
            std::fs::write(f, was).unwrap();
        }
        app.use_library(Some(root.clone()));
        for f in &files[..blocked] {
            std::fs::remove_file(f).unwrap();
            std::fs::create_dir(f).unwrap();
        }
        app.calibre_changed("Rn B", &deleted);
        let (said, _) = app.message.take().expect(line);
        let mut lines = said.lines();
        assert_eq!(lines.next(), Some(line));
        assert_eq!(lines.count(), blocked, "why, for each: {said}");
    }
    // Another copy of the app has the folder: one reason for them all.
    for (f, was) in files.iter().zip(&before) {
        let _ = std::fs::remove_dir(f);
        std::fs::write(f, was).unwrap();
    }
    app.library = Ok(None);
    let other = library::Library::open(&root).unwrap();
    app.use_library(Some(root.clone()));
    app.calibre_changed("Rn B", &deleted);
    let (said, _) = app.message.take().expect("read only");
    assert_eq!(said.lines().count(), 2, "why, once: {said}");
    drop(other);
    let _ = std::fs::remove_dir_all(&base);
}

/// The takes of the watch, or Unsorted Takes, on the page shown.
fn takes_of(app: &TimegrapherApp, name: &str) -> usize {
    match &app.library {
        Ok(Some(l)) if name.is_empty() => l.unsorted.takes.len(),
        Ok(Some(l)) => l.find(name).unwrap().takes.len(),
        _ => panic!("no library"),
    }
}

/// The question on show answered with Return, its default (Save…), and
/// what it waits for carried through as the frames do.
fn answer_with_save(app: &mut TimegrapherApp) {
    let ctx = themed();
    let frame = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.confirm_dialog(ctx));
    };
    frame(app, Vec::new());
    frame(
        app,
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }],
    );
    assert!(app.bench.keeping.saving.is_some(), "Save… saves");
    app.wait_for_save();
    app.run_after_save();
    frame(app, Vec::new());
    assert_eq!(app.confirm, None);
}

/// Walter 299 on #3565, ruled by Hugh 211: a Quick Listen with no watch
/// is never named after, or filed in, a watch clicked in Watches, whether
/// clicked once it stopped or while it listened (#3489). New Take on that
/// watch's page says Save… keeps it in Unsorted Takes, and it does; the
/// new take is the watch's. So does a take opened there.
#[test]
fn a_stopped_quick_listen_is_never_filed_in_the_watch_looked_at() {
    for (tag, listening, unsorted_first, open) in [
        ("held", false, false, false),
        ("held-heard", true, false, false),
        ("held-unsorted", false, true, false),
        ("held-open", false, true, true),
    ] {
        let (mut app, base) = two(tag);
        app.stations.truncate(1);
        let seiko = watch_id(&app, "Seiko");
        assert!(app.quick_listen_ready(true));
        if listening {
            let _tx = queued_capture(&mut app, &base);
            app.list_pick(seiko.clone());
        }
        heard_and_stopped(&mut app, &base, 12.0);
        if unsorted_first {
            app.unsorted_clicked();
        }
        app.list_pick(seiko.clone());
        assert_eq!(page(&app), Some(seiko.clone()), "{tag}");
        assert_eq!(app.watches_view.watch_open, None, "{tag}: only looked at");
        assert_eq!(app.status_words(), "Quick Listen · No watch · Stopped");
        if open {
            let take = base.join("Timegrapher Data/Seiko/takes/earlier");
            std::fs::create_dir_all(&take).unwrap();
            app.take_action(Some(watches::TakeAction::Open(take)));
            assert!(matches!(app.confirm, Some(Confirm::Open { .. })));
        } else {
            app.new_take_on(NewTake::Positions, None);
            assert_eq!(
                app.confirm,
                Some(Confirm::PageTake(NewTake::Positions, seiko.clone()))
            );
        }
        assert_eq!(app.status_words(), "Quick Listen · No watch · Stopped");
        let heard = length_text(app.unsaved_s());
        assert_eq!(
            app.confirm_text(None, false, false),
            format!(
                "This Quick Listen's {heard} of sound hasn't been saved. Save… keeps it in \
                 Unsorted Takes; otherwise it is thrown away."
            )
        );
        answer_with_save(&mut app);
        assert_eq!(
            (takes_of(&app, "Seiko"), takes_of(&app, "")),
            (0, 1),
            "{tag}"
        );
        assert_eq!(app.watches_view.watch_open, Some(seiko), "{tag}");
        if !open {
            assert_eq!(app.ready_test(), Some(NewTake::Positions));
            assert_eq!(app.bench.take.watch, "Seiko");
            assert!(app.bench.session.recorder.is_none(), "put away");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Only a Quick Listen that Save… can keep in Unsorted Takes is asked about
/// in those words (#3565): not a test's take, nor one with no Watches
/// folder, or one that can only be read.
#[test]
fn only_a_quick_listen_that_can_go_to_unsorted_takes_says_so() {
    let (mut app, base) = two("held-words");
    app.stations.truncate(1);
    assert!(app.quick_listen_ready(true));
    heard_and_stopped(&mut app, &base, 12.0);
    let into_unsorted =
        |app: &TimegrapherApp| app.confirm_text(None, false, false).contains("Unsorted");
    assert!(into_unsorted(&app));
    app.bench.test.guided = Some(guided::Test::poise());
    assert!(!into_unsorted(&app), "a test");
    app.bench.test.guided = None;
    if let Ok(Some(l)) = &mut app.library {
        l.read_only = Some("another copy has it".into());
    }
    assert!(!into_unsorted(&app), "read only");
    app.library = Ok(None);
    assert!(!into_unsorted(&app), "no Watches folder");
    let _ = std::fs::remove_dir_all(&base);
}

/// A Quick Listen under 5 s goes without a question: New Take, or a take
/// opened, on a watch's page picks that watch at once (#3565).
#[test]
fn a_short_quick_listen_is_let_go_and_the_pages_watch_picked() {
    for open in [false, true] {
        let (mut app, base) = two("held-short");
        app.stations.truncate(1);
        let seiko = watch_id(&app, "Seiko");
        assert!(app.quick_listen_ready(true));
        heard_and_stopped(&mut app, &base, 3.0);
        app.list_pick(seiko.clone());
        assert_eq!(app.watches_view.watch_open, None, "only looked at");
        if open {
            let take = base.join("Timegrapher Data/Seiko/takes/earlier");
            std::fs::create_dir_all(&take).unwrap();
            app.take_action(Some(watches::TakeAction::Open(take)));
        } else {
            app.new_take_on(NewTake::Positions, None);
            assert_eq!(app.ready_test(), Some(NewTake::Positions));
        }
        assert_eq!(app.confirm, None);
        assert_eq!(app.watches_view.watch_open, Some(seiko));
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A page looked at goes with the bench it was looked at over, and New
/// Take with nothing shown leaves the free station its own watch (#3489).
#[test]
fn a_page_looked_at_stays_with_its_bench() {
    let (mut app, base) = two("look-bench");
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    app.show_station(1);
    app.pick_unsorted();
    app.show_station(0);
    let _tx = queued_capture(&mut app, &base);
    app.list_pick(seiko.clone());
    assert_eq!(page(&app), Some(seiko.clone()));
    // Another bench's pick, as its take is moved to a watch, isn't this one's.
    app.with_bench(1, |a| {
        (a.watches_view).pick(watches_view::Picked::watch(pepsi.clone()))
    });
    assert_eq!(app.bench_at(1).picked.watch, Some(pepsi.clone()));
    assert_eq!(page(&app), Some(seiko));
    app.show_station(1);
    app.pick_unsorted();
    app.show_station(0);
    app.list_pick(pepsi.clone());
    app.show_station(1);
    assert_eq!(app.watches_view.shown(), watches_view::Picked::UNSORTED);
    app.list_pick(pepsi.clone());
    app.show_station(0);
    app.watches_view.pick(watches_view::Picked::NOTHING);
    app.new_take_on(NewTake::Positions, None);
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(app.watches_view.watch_open, Some(pepsi));
    let _ = std::fs::remove_dir_all(&base);
}

/// Walter 294 on #3577: a plan or test set up for a watch stays that
/// watch's when another, or Unsorted Takes, is clicked in Watches, which
/// only shows its page. New Take there sets up for the watch shown.
#[test]
fn a_test_set_up_keeps_its_watch_when_another_is_clicked() {
    for kind in [NewTake::TestPlan, NewTake::Positions, NewTake::PowerReserve] {
        let (mut app, base) = two("ready-kept");
        let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
        app.list_pick(pepsi.clone());
        app.new_take_on(kind, Some(0));
        app.watches_view.view = View::Watches;
        let before = app.status_words();
        assert!(before.contains(" · Pepsi · "), "{before}");
        app.list_pick(seiko.clone());
        assert_eq!(page(&app), Some(seiko.clone()));
        assert_eq!(
            (app.status_words(), app.ready_test()),
            (before.clone(), Some(kind))
        );
        assert_eq!(app.bench.take.watch, "Pepsi");
        app.unsorted_clicked();
        assert_eq!(app.watches_view.shown(), watches_view::Picked::UNSORTED);
        assert_eq!(app.status_words(), before);
        app.list_pick(seiko.clone());
        app.new_take_on(kind, Some(0));
        assert_eq!(app.watches_view.watch_open, Some(seiko));
        assert_eq!(app.status_words(), before.replace("Pepsi", "Seiko"));
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take of Pepsi's of 15 s stopped before it could be saved.
fn unsaved_pepsi(tag: &str) -> (TimegrapherApp, PathBuf) {
    let (mut app, base) = two(tag);
    app.list_pick(watch_id(&app, "Pepsi"));
    app.bench.session.listen();
    let info = app.info("Pepsi", 48000, 16);
    let mut r = Recorder::start(&base.join("scratch"), info).unwrap();
    r.write(&capture::Block {
        samples: vec![0.0; 48000 * 15],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.session.set_state(session::State::Paused {
        since: Instant::now(),
    });
    let words = app.status_words();
    assert!(words.contains(" · Pepsi · "), "{words}");
    (app, base)
}

/// Vernon 411 on PR #3607: a take opened over a watch's unsaved take is
/// shown under its own watch, or none in Unsorted Takes, once Save… has
/// kept that one; the page looked at is picked only for a take on it.
#[test]
fn a_take_opened_over_an_unsaved_one_keeps_its_own_watch() {
    let pepsis = ("Pepsi", "old one · Pepsi · Opened", Some("Pepsi"));
    let unsorted = ("Unsorted", "old one · No watch picked · Opened", None);
    for ((folder, words, picked), looked_at) in
        [(unsorted, None), (pepsis, None), (pepsis, Some("Seiko"))]
    {
        let (mut app, base) = unsaved_pepsi("unsaved-open");
        let take = base
            .join("Timegrapher Data")
            .join(folder)
            .join("takes/old one");
        drop(super::tests::opened_recording(
            &take,
            "take_part01-001.wav",
            10.0,
        ));
        app.scan_library();
        match looked_at {
            Some(name) => app.list_pick(watch_id(&app, name)),
            None => app.unsorted_clicked(),
        }
        if picked.is_none() {
            app.take_action(Some(watches::TakeAction::Open(take)));
        } else {
            // From the File menu, with another page looked at.
            app.open_picked(take);
        }
        assert!(matches!(app.confirm, Some(Confirm::Open { .. })));
        answer_with_save(&mut app);
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
        assert_eq!(app.status_words(), words);
        let id = picked.map(|n| watch_id(&app, n));
        assert_eq!(app.watches_view.watch_open, id);
        assert_eq!(app.watches_view.unsorted_open, id.is_none());
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A watch's take stopped before it could be saved stays that watch's
/// when another is clicked: New Take there asks, and Save… saves it in
/// its own watch (Hugh 211 on #3577).
#[test]
fn a_watchs_unsaved_take_is_never_filed_in_another() {
    let (mut app, base) = unsaved_pepsi("unsaved-watch");
    let seiko = watch_id(&app, "Seiko");
    let before = app.status_words();
    app.unsorted_clicked();
    assert_eq!(app.status_words(), before);
    app.list_pick(seiko.clone());
    assert_eq!(page(&app), Some(seiko.clone()));
    assert_eq!(app.status_words(), before);
    app.new_take_on(NewTake::Positions, None);
    assert_eq!(
        app.confirm,
        Some(Confirm::PageTake(NewTake::Positions, seiko.clone()))
    );
    assert!(app
        .confirm_text(None, false, false)
        .ends_with("hasn't been saved and will be thrown away."));
    answer_with_save(&mut app);
    let takes = ["Pepsi", "Seiko", ""].map(|w| takes_of(&app, w));
    assert_eq!(takes, [1, 0, 0]);
    assert_eq!(app.watches_view.watch_open, Some(seiko));
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    let _ = std::fs::remove_dir_all(&base);
}

/// Opening a recording over a stopped Quick Listen asks once Unsorted
/// Takes is clicked, and not before, so the "Not saved" hover doesn't
/// name it as unasked (#3624).
#[test]
fn opening_over_a_stopped_quick_listen_asks_once_unsorted_is_clicked() {
    for clicked in [false, true] {
        let (mut app, base) = two(&format!("open-over-{clicked}"));
        app.stations.truncate(1);
        assert!(app.quick_listen_ready(true));
        heard_and_stopped(&mut app, &base, 6.0);
        assert!(app.quick_unsaved() && app.unsaved_s() > 5.0);
        if clicked {
            app.unsorted_clicked();
        }
        let take = base.join("Timegrapher Data/Unsorted/earlier");
        std::fs::create_dir_all(&take).unwrap();
        app.take_action(Some(watches::TakeAction::Open(take)));
        let asks = matches!(app.confirm, Some(Confirm::Open { .. }));
        assert_eq!(asks, clicked);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #3917 (Walter 299): Unsorted Takes clicked over a stopped Quick Listen
/// leaves its Save icon, and the menu as it was: Unsorted Takes, each
/// watch, a folder. The icon stays once the take is saved. A test's take
/// has none, as before.
#[test]
fn unsorted_clicked_over_a_stopped_quick_listen_leaves_its_save_icon() {
    let (mut app, base) = two("save-icon");
    app.stations.truncate(1);
    assert!(app.quick_listen_ready(true));
    heard_and_stopped(&mut app, &base, 6.0);
    let menu = |app: &mut TimegrapherApp| {
        let (ctx, draw) = (themed(), KEEP_MENUS[1].1);
        menu_pass(&ctx, 0.25, app, draw, Vec::new());
        menu_pass(&ctx, 0.5, app, draw, click_at(egui::pos2(24.0, 24.0)));
        let drawn = menu_pass(&ctx, 0.75, app, draw, Vec::new());
        drawn.into_iter().map(|t| t.0).collect::<Vec<_>>()
    };
    let before = menu(&mut app);
    for item in ["Unsorted Takes", "Pepsi", "Seiko", "Save in a Folder…"] {
        assert!(before.iter().any(|t| t == item), "{item}: {before:?}");
    }
    app.unsorted_clicked();
    assert!(app.listen_icons().save);
    assert_eq!(menu(&mut app), before);
    app.bench.test.guided = Some(guided::Test::poise());
    assert!(!app.listen_icons().save, "a test's");
    app.bench.test.guided = None;
    app.save_again();
    while app.bench.keeping.saving.is_some() || !app.bench.keeping.after_save.is_empty() {
        app.wait_for_save();
        app.run_after_save();
    }
    assert_eq!(takes_of(&app, ""), 1);
    assert!(app.listen_icons().save && !app.saves_into_unsorted());
    let _ = std::fs::remove_dir_all(&base);
}

/// Unsorted Takes clicked over a watch's own stopped take, saved and then
/// changed, leaves it on show with no Save icon, as before: it is that
/// watch's, never offered to another (Vernon 406 on #3917).
#[test]
fn unsorted_clicked_over_a_watchs_changed_take_shows_no_save_icon() {
    let (mut app, base) = two("save-icon-watch");
    app.stations.truncate(1);
    let pepsi = watch_id(&app, "Pepsi");
    app.pick_watch(&pepsi);
    heard_and_stopped(&mut app, &base, 6.0);
    assert_eq!(takes_of(&app, "Pepsi"), 1);
    app.set_lift(48.0);
    assert!(app.needs_save_confirmation() && !app.listen_icons().save);
    app.unsorted_clicked();
    assert!(app.open_watch().is_none() && app.bench.recording.live.is_some());
    assert!(!app.listen_icons().save && !app.holds_quick_listen());
    let _ = std::fs::remove_dir_all(&base);
}

/// #3662: a take of one watch opened with another picked, by every way a
/// take is opened, opens as its own watch, and a lift angle set then goes
/// to that watch, or to none, and never to the one that was picked.
#[test]
fn a_take_opens_as_its_own_watch_however_it_is_opened() {
    type Way = (
        &'static str,
        fn(&mut TimegrapherApp, &Path),
        &'static str,
        &'static str,
    );
    let own = "old one · Pepsi · Opened";
    let ways: [Way; 7] = [
        ("Open Folder…", |a, t| a.open_picked(t.into()), "Pepsi", own),
        (
            "Unsaved Take Found, or a drop",
            |a, t| a.open_recording(t, true),
            "Pepsi",
            own,
        ),
        (
            "Open…, its sound file",
            |a, t| a.open_picked(t.join("take_part01-001.wav")),
            "Pepsi",
            "take_part01-001.wav · Pepsi · Opened",
        ),
        (
            "by another name",
            |a, t| {
                let up = t.parent().unwrap().parent().unwrap();
                a.open_picked(up.join("takes/../takes/old one"));
            },
            "Pepsi",
            own,
        ),
        (
            "Unsorted's",
            |a, t| a.open_picked(t.into()),
            "Unsorted",
            "old one · No watch picked · Opened",
        ),
        (
            "outside, dropped: to be kept in the watch picked",
            |a, t| a.open_recording(t, true),
            "",
            "old one · Seiko · Opened",
        ),
        (
            "with nothing picked, by the page",
            |a, t| {
                a.watches_view.pick(watches_view::Picked::NOTHING);
                a.open_recording(t, true);
            },
            "Pepsi",
            own,
        ),
    ];
    for (way, open, folder, words) in ways {
        let (mut app, base) = two("own-watch");
        let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
        let data = base.join("Timegrapher Data");
        let take = match folder {
            "" => base.join("elsewhere/old one"),
            f => data.join(f).join("takes/old one"),
        };
        let name = "take_part01-001.wav";
        drop(super::tests::opened_recording(&take, name, 10.0));
        app.scan_library();
        app.list_pick(seiko.clone());
        app.set_lift(53.0);
        app.save_card_to_watch();
        let lift = |app: &TimegrapherApp, id: &str| {
            let Ok(Some(l)) = &app.library else {
                panic!("a library")
            };
            let e = l.watches.iter().find(|e| e.watch.id == id).unwrap();
            e.watch.lift
        };
        assert_eq!(lift(&app, &seiko), Some(53.0));
        let before = std::fs::read(data.join("Seiko/watch.toml")).unwrap();
        app.bench.recording.input = Input::File;
        open(&mut app, &take);
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
        assert_eq!(app.status_words(), words, "{way}");
        let of_pepsi = folder == "Pepsi";
        let picked = match folder {
            "Pepsi" => Some(pepsi.clone()),
            "" => Some(seiko.clone()),
            _ => None,
        };
        assert_eq!(app.watches_view.watch_open, picked, "{way}");
        app.set_lift(44.0);
        app.save_card_to_watch();
        assert_eq!(lift(&app, &pepsi), of_pepsi.then_some(44.0), "{way}");
        // Even with the other watch picked again behind it.
        app.watches_view
            .pick(watches_view::Picked::watch(seiko.clone()));
        app.set_lift(45.0);
        app.save_card_to_watch();
        let after = std::fs::read(data.join("Seiko/watch.toml")).unwrap();
        assert_eq!(after, before, "{way}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The next take after one opened is of the watch it opened as, with that
/// watch's own settings, none of the one picked before (#3662).
#[test]
fn the_take_after_one_opened_is_its_watchs() {
    let (mut app, base) = two("own-next");
    let take = base.join("Timegrapher Data/Pepsi/takes/old one");
    let name = "take_part01-001.wav";
    drop(super::tests::opened_recording(&take, name, 10.0));
    app.scan_library();
    app.list_pick(watch_id(&app, "Seiko"));
    app.set_lift(53.0);
    app.save_card_to_watch();
    // Put away as a Quick Listen, which the take opened is not.
    app.bench.recording.quick_listen = true;
    app.open_picked(take.join(name));
    while app.bench.recording.batch.is_some() {
        app.poll();
    }
    assert!(!app.bench.recording.quick_listen);
    // Its watch picked again leaves it on show, and another puts it away:
    // its sound file alone is one of the watch's takes too.
    app.pick_watch(&watch_id(&app, "Pepsi"));
    assert!(app.take_on_show().is_some() && !app.shown_outside_watches());
    app.pick_watch(&watch_id(&app, "Seiko"));
    assert_eq!(app.take_on_show(), None);
    app.open_picked(take);
    while app.bench.recording.batch.is_some() {
        app.poll();
    }
    app.take_setup();
    assert_eq!(app.bench.take.watch, "Pepsi");
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    assert!(!app.bench.recording.quick_listen);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take given a watch once it had begun, copied out of Watches by hand,
/// opens as that watch's: its session file names it, and its session.json
/// what it was begun on (#4344).
#[test]
fn a_take_outside_watches_opens_as_the_watch_its_session_file_names() {
    let (mut app, base) = two("own-outside");
    let dir = base.join("copied out");
    drop(super::tests::opened_recording(&dir, "audio-001.wav", 10.0));
    let record = r#"{"watch":"","position":"DU","lift_deg":52.0,"bph":null}"#;
    std::fs::write(dir.join("session.json"), record).unwrap();
    let toml = "watch = \"Pepsi\"\n\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    std::fs::write(dir.join("session.toml"), toml).unwrap();
    app.list_pick(watch_id(&app, "Seiko"));
    app.open_recording_as(&dir, true, false);
    while app.bench.recording.batch.is_some() {
        app.poll();
    }
    let pepsi = watch_id(&app, "Pepsi");
    assert_eq!(app.watches_view.watch_open, Some(pepsi));
    let _ = std::fs::remove_dir_all(&base);
}

/// Sound found unsaved after a crash opens as the watch it was heard
/// with, whichever is picked, so Save… can only keep it there; one of a
/// watch no longer in Watches, or opened with Just Open It, as none
/// (#3662).
#[test]
fn sound_found_unsaved_opens_as_the_watch_it_was_heard_with() {
    for (heard, just_open, picked) in [
        ("Pepsi", false, Some("Pepsi")),
        ("Pepsi", true, None),
        ("Gone", false, None),
        // Two watches of that name, one copied in by hand.
        ("Twin", false, None),
        ("", false, None),
    ] {
        let (mut app, base) = two("own-unsaved");
        let dir = base.join("scratch-of-it");
        drop(super::tests::opened_recording(&dir, "audio-001.wav", 10.0));
        let record = format!(r#"{{"watch":"{heard}","position":"DU","lift_deg":52.0,"bph":null}}"#);
        std::fs::write(dir.join("session.json"), record).unwrap();
        for (n, folder) in ["Twin", "Twin copy"].iter().enumerate() {
            let watch = base.join("Timegrapher Data").join(folder);
            std::fs::create_dir_all(&watch).unwrap();
            let toml = format!("id = \"0123456789abcde{n}\"\nname = \"Twin\"\n");
            std::fs::write(watch.join("watch.toml"), toml).unwrap();
        }
        app.scan_library();
        let Ok(Some(l)) = &app.library else {
            panic!("a library")
        };
        assert_eq!(
            l.watches.iter().filter(|e| e.watch.name == "Twin").count(),
            2
        );
        app.list_pick(watch_id(&app, "Seiko"));
        app.open_recording_as(&dir, true, just_open);
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
        let id = picked.map(|n| watch_id(&app, n));
        assert_eq!(app.watches_view.watch_open, id, "{heard:?} {just_open}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A take given at launch opens as its own watch's, by its folder or a path
/// to it with `..` in it or through a link (#3662).
#[test]
fn a_take_given_at_launch_opens_as_its_own_watch() {
    let (app, base) = two("own-launch");
    let pepsi = watch_id(&app, "Pepsi");
    let settings = Settings {
        library: Some(base.join("Timegrapher Data")),
        ..app.settings()
    };
    drop(app);
    let takes = base.join("Timegrapher Data/Pepsi/takes");
    let take = takes.join("old one");
    drop(super::tests::opened_recording(
        &take,
        "take_part01-001.wav",
        10.0,
    ));
    let given = vec![take.clone(), takes.join("../takes/old one")];
    #[cfg(unix)]
    let given = {
        let link = base.join("link to it");
        std::os::unix::fs::symlink(&take, &link).unwrap();
        [given, vec![link]].concat()
    };
    for path in given {
        let mut app = TimegrapherApp::new(Some(path.clone()), Some(settings.clone()));
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
        assert_eq!(app.watches_view.watch_open, Some(pepsi.clone()), "{path:?}");
        assert_eq!(app.status_words(), "old one · Pepsi · Opened", "{path:?}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A report knows the name of the watch a take from outside Watches gives
/// itself, to take it out (#3645).
#[test]
fn a_report_takes_out_the_name_an_outside_takes_own_file_gives() {
    let (mut app, base) = two("own-report");
    app.bench.take.watch = "Qv Lindqvist".into();
    assert_eq!(
        timegrapher_core::redact::without_watches("Qv Lindqvist"),
        "Qv Lindqvist"
    );
    app.open_report();
    assert_eq!(
        timegrapher_core::redact::without_watches("Qv Lindqvist"),
        "<watch>"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// The watch `id` changed by `f` in Edit Watch, and saved.
fn edit(app: &mut TimegrapherApp, id: &str, f: impl FnOnce(&mut library::Watch)) {
    open_form(app, id);
    f(&mut app.watches_view.watch_form.as_mut().unwrap().watch);
    app.save_watch_form();
    assert!(app.watches_view.watch_form.is_none());
}

/// Edit Watch open on the watch `id`.
fn open_form(app: &mut TimegrapherApp, id: &str) {
    app.watches_view.watch_form = Some(watches::Form {
        watch: record(app, id),
        new: false,
        error: None,
    });
}

/// The watch `id` as the library has it.
fn record(app: &TimegrapherApp, id: &str) -> library::Watch {
    let Ok(Some(l)) = &app.library else {
        panic!("no library");
    };
    let entry = l.watches.iter().find(|e| e.watch.id == id);
    entry.unwrap().watch.clone()
}

/// The user's calibre "Mine", 21600 and 48°, in the app.
fn add_mine(app: &mut TimegrapherApp) -> CustomCalibre {
    let mut c = calibre_ui::custom("Mine", []);
    c.set_bph(Some(21_600));
    c.lift_angle_deg = Some(48.0);
    app.cal.user.put_custom(c.clone());
    c
}

/// A calibre's beat rate changed in Settings is followed by every tab set
/// to it with no take on it: Quick Listen, and a test set up. A take keeps
/// the rate it is read at, and one out of range is set aside (#4202).
#[test]
fn a_calibres_new_beat_rate_is_followed_by_each_tab_without_a_take() {
    let (mut app, base) = two("calibre-rate");
    add_mine(&mut app);
    let pepsi = watch_id(&app, "Pepsi");
    edit(&mut app, &pepsi, |w| w.calibre = Some("Mine".into()));
    app.show_station(0);
    app.set_calibre("Mine".into());
    app.show_station(1);
    app.pick_watch(&pepsi);
    app.new_take(NewTake::Positions, false);
    assert!(app.ready_test().is_some());
    let retype = |app: &mut TimegrapherApp, bph: u32| {
        app.cal.user.custom[0].set_bph(Some(bph));
        let change = calibre_ui::Change {
            bph: Some(bph),
            ..Default::default()
        };
        app.calibre_changed("Mine", &change);
        [0, 1].map(|i| app.with_bench(i, |a| a.bench.take.bph).unwrap())
    };
    assert_eq!(retype(&mut app, 28_800), [Some(28_800); 2]);
    assert_eq!(retype(&mut app, 500), [Some(28_800); 2]);
    app.reset_session(48_000, "test".into());
    let read = [0, 1].map(|i| if i == app.shown_at { 28_800 } else { 18_000 });
    assert_eq!(retype(&mut app, 18_000), read.map(Some));
    // One opened is left as it is read too, from while it opens.
    let take = base.join("Timegrapher Data/Seiko/takes/old one");
    drop(super::tests::opened_recording(&take, "a.wav", 10.0));
    app.scan_library();
    app.new_session();
    app.bench.recording.input = Input::File;
    app.open_recording(&take, true);
    for bph in [19_800, 21_600] {
        app.put_calibre("Mine".into());
        let was = app.bench.take.bph;
        assert_ne!(was, Some(bph));
        assert_eq!(retype(&mut app, bph)[app.shown_at], was);
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A calibre renamed or deleted from Edit Watch's own menu is followed in
/// the form, so Save doesn't put the old name back (#4204).
#[test]
fn edit_watch_follows_its_calibre_renamed_or_deleted_while_open() {
    let (mut app, base) = two("form-calibre");
    let mine = add_mine(&mut app);
    let pepsi = watch_id(&app, "Pepsi");
    for now in [Some("Ours"), None] {
        edit(&mut app, &pepsi, |w| {
            (w.calibre, w.lift, w.bph) = (Some("Mine".into()), None, None);
        });
        open_form(&mut app, &pepsi);
        let change = calibre_ui::Change {
            renamed: now.map(str::to_string),
            deleted: now.is_none(),
            was: Some(mine.clone()),
            ..Default::default()
        };
        app.calibre_changed("Mine", &change);
        let followed = record(&app, &pepsi);
        assert_eq!(followed.calibre.as_deref(), now);
        app.save_watch_form();
        let saved = record(&app, &pepsi);
        assert_eq!(saved.calibre.as_deref(), now);
        assert_eq!((saved.lift, saved.bph), (followed.lift, followed.bph));
        assert_eq!(saved.lift, now.is_none().then_some(48.0));
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch renamed while takes of it are on the Bench: each is saved and
/// exported under the name its card shows, on every tab, and another
/// watch's take keeps its own (#4205).
#[test]
fn a_take_on_the_bench_follows_its_watchs_new_name() {
    let (mut app, base) = two("renamed");
    let [pepsi, seiko] = ["Pepsi", "Seiko"].map(|n| watch_id(&app, n));
    for (i, id) in [&pepsi, &seiko].into_iter().enumerate() {
        app.show_station(i);
        app.pick_watch(id);
        app.reset_session(48_000, "test".into());
        app.bench.session.listen();
    }
    // Its session file on the way too.
    app.show_station(0);
    let info = app.info("A Mic", 48_000, 16);
    let recorder = Recorder::start(&base.join("scratch"), info).unwrap();
    let session = recorder.dir().join("session.json");
    app.bench.session.recorder = Some(recorder);
    app.show_station(1);
    edit(&mut app, &pepsi, |w| w.name = "Pepsi II".into());
    let session = std::fs::read_to_string(session).unwrap();
    assert!(session.contains("Pepsi II"), "{session}");
    for (i, name) in ["Pepsi II", "Seiko"].into_iter().enumerate() {
        app.show_station(i);
        assert_eq!(app.named_watch(), Some((name.to_string(), true)));
        assert_eq!(app.guided_about().watch, name);
        assert_eq!(app.manifest_header().watch.as_deref(), Some(name));
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Set Wind on a take open in another tab: that tab's card and its 24 hour
/// half's results say the new wind too (#4206).
#[test]
fn set_wind_is_shown_on_every_tab_the_take_is_open_in() {
    let (mut app, base) = two("wind-tabs");
    let take = base.join("Timegrapher Data/Pepsi/takes/old one");
    drop(super::tests::opened_recording(&take, "a.wav", 10.0));
    let text = "[[recording]]\nfile = \"a.wav\"\nposition = \"DU\"\nwind_h = 2.0\n";
    std::fs::write(take.join(MANIFEST), text).unwrap();
    app.scan_library();
    app.show_station(0);
    app.bench.recording.input = Input::File;
    app.open_recording(&take, true);
    while app.bench.recording.batch.is_some() {
        app.poll();
    }
    let full = plan_run::tests::full_wind(0.0);
    let half = guided::FullWind {
        wind_h: Some(2.0),
        against: Some(Box::new(full.clone())),
        ..full
    };
    std::fs::write(take.join(guided::RESULTS_FILE), half.to_json()).unwrap();
    app.load_saved_test(&take);
    assert_eq!(app.shown_wind(), Some(Some(2.0)));
    assert_eq!(app.positions_saved().unwrap().wind_h, Some(2.0));
    app.show_station(1);
    // Another test's results on show here keep their own wind.
    app.bench.test.guided_saved = Some(guided::FullWind {
        wind_h: Some(7.0),
        ..guided::FullWind::from_json(&half.to_json()).unwrap()
    });
    app.set_take_wind(&take, Some(5.0));
    assert_eq!(app.positions_saved().unwrap().wind_h, Some(7.0));
    app.show_station(0);
    assert_eq!(app.shown_wind(), Some(Some(5.0)));
    assert_eq!(app.positions_saved().unwrap().wind_h, Some(5.0));
    let _ = std::fs::remove_dir_all(&base);
}

/// Nor is a take opened whose read failed: it waits for a beat rate picked
/// for it, never read again at the calibre's by itself (#4061, #4202).
#[test]
fn a_calibres_new_beat_rate_leaves_a_take_whose_read_failed() {
    let (mut app, base) = two("calibre-failed");
    add_mine(&mut app);
    let take = base.join("Timegrapher Data/Seiko/takes/old one");
    drop(super::tests::opened_recording(&take, "a.wav", 10.0));
    app.scan_library();
    app.bench.recording.input = Input::File;
    app.open_recording(&take, true);
    app.put_calibre("Mine".into());
    app.bench.recording.batch.as_mut().expect("a read").rx = std::sync::mpsc::channel().1;
    app.poll();
    assert!(app.bench.take_not_read().is_some());
    let was = app.bench.take.bph;
    app.cal.user.custom[0].set_bph(Some(28_800));
    let change = calibre_ui::Change {
        bph: Some(28_800),
        ..Default::default()
    };
    app.calibre_changed("Mine", &change);
    assert!(app.bench.recording.batch.is_none(), "not read again");
    assert_eq!(app.bench.take.bph, was);
    let _ = std::fs::remove_dir_all(&base);
}

/// The calibre "Mine" as another copy of the app saves it to `store`, set by
/// `set`, with one called "Theirs".
fn other_copy_saves(store: &Path, set: impl Fn(&mut CustomCalibre)) {
    let mut c = calibre_ui::custom("Mine", []);
    set(&mut c);
    let mut user = UserCalibres::default();
    user.put_custom(c);
    user.put_custom(calibre_ui::custom("Theirs", []));
    user.save(store).unwrap();
}

/// A calibre's lift angle changed in another copy of the app is followed on
/// coming back to the window by a take open on any tab, and by sound never
/// saved, where they are read at the calibre's; one the session file gives,
/// or one picked by hand, stays (#4592).
#[test]
fn a_lift_changed_in_another_copy_is_followed_by_the_takes_read_at_it() {
    let (mut app, base) = two("lift-elsewhere");
    let store = base.join("calibres.json");
    let other_copy = |l: Option<f64>| other_copy_saves(&store, |c| c.lift_angle_deg = l);
    let ctx = egui::Context::default();
    let frame = |app: &mut TimegrapherApp, events| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.reread_library_on_focus(ctx));
    };
    let back = || vec![egui::Event::WindowFocused(true)];
    // The lift on show, whether it is known, and the one its beats are read at.
    let shown = |app: &TimegrapherApp| {
        let live = app.bench.recording.live.as_ref().expect("read");
        let read = live.config().analysis.amplitude.lift_deg;
        (app.bench.take.lift_deg, app.lift_known(), read)
    };
    // A take there that names no calibre is read at its watch's.
    let watches = "Timegrapher Data/Seiko/takes/old one";
    let seiko = watch_id(&app, "Seiko");
    let entry = "[[recording]]\nfile = \"a.wav\"\n";
    // Where the take is, its file's lift, Mine's before, the watch's own, one
    // picked by hand, and the lift once Mine's is 54, or the default lift.
    let mine = "calibre = \"Mine\"\n";
    let unnamed = "lift = 60.0\nlift_known = true\n";
    let own = &format!("{mine}{unnamed}");
    let assumed = &format!("{mine}lift = 52.0\nlift_known = false\n");
    for (at, file, before, of_watch, picked, want) in [
        (watches, mine, Some(60.0), None, None, 54.0),
        (watches, unnamed, Some(60.0), None, None, 54.0),
        (watches, "", None, Some(58.0), None, 54.0),
        (watches, own, Some(60.0), None, None, 60.0),
        (watches, assumed, None, None, None, 54.0),
        (watches, assumed, None, None, None, DEFAULT_LIFT_DEG),
        (watches, mine, None, None, Some(58.0), 58.0),
        ("elsewhere", mine, None, None, Some(58.0), 58.0),
    ] {
        let case = format!("{at}, {file:?}, {before:?}, {of_watch:?}, {picked:?}");
        other_copy(before);
        app.cal = calibre_ui::Calibres::open(Some(store.clone()));
        edit(&mut app, &seiko, |w| {
            (w.calibre, w.lift) = (Some("Mine".into()), of_watch);
        });
        let take = base.join(at);
        drop(super::tests::opened_recording(&take, "a.wav", 10.0));
        let text = format!("{file}\n{entry}");
        std::fs::write(take.join(MANIFEST), text).unwrap();
        app.scan_library();
        app.show_station(0);
        app.new_session();
        app.bench.recording.input = Input::File;
        app.open_recording(&take, true);
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
        if let Some(l) = picked {
            app.pick_lift(l);
        }
        let known = before.or(of_watch).or(picked);
        let (was, known) = (known.unwrap_or(DEFAULT_LIFT_DEG), known.is_some());
        assert_eq!(shown(&app), (was, known, was), "{case}");
        // The take's tab isn't the one on show.
        app.show_station(1);
        let given = if want == DEFAULT_LIFT_DEG { want } else { 54.0 };
        other_copy(Some(given));
        frame(&mut app, Vec::new());
        app.show_station(0);
        assert_eq!(shown(&app), (was, known, was), "not back yet: {case}");
        app.show_station(1);
        frame(&mut app, back());
        app.show_station(0);
        assert_eq!(shown(&app), (want, true, want), "{case}");
        // As the take opened again has it, where it was in the folder.
        if at == watches {
            app.new_session();
            app.open_recording(&take, true);
            while app.bench.recording.batch.is_some() {
                app.poll();
            }
            assert_eq!(shown(&app), (want, true, want), "opened again: {case}");
        }
    }
    // Sound never saved, the change taken in by one made here meanwhile.
    app.new_session();
    app.bench.recording.input = Input::Microphone;
    app.set_calibre("Mine".into());
    app.reset_session(48_000, "test".into());
    assert_eq!(shown(&app), (54.0, true, 54.0));
    other_copy(Some(50.0));
    app.cal.take_in_other_copies();
    frame(&mut app, Vec::new());
    assert_eq!(shown(&app), (50.0, true, 50.0));
    // Heard here and saved, its session file has the lift: that stays.
    heard_and_stopped(&mut app, &base, 12.0);
    app.keep_in_watch(&seiko);
    while app.bench.keeping.saving.is_some() || !app.bench.keeping.after_save.is_empty() {
        app.wait_for_save();
        app.run_after_save();
    }
    assert!(app.take_held().is_some());
    other_copy(Some(54.0));
    frame(&mut app, back());
    assert_eq!(app.bench.take.lift_deg, 50.0);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take given at launch is read at the lift angle of the calibre its
/// session file names, one of the user's own, or of its watch's where the
/// file names none, and follows a change to it. One that can't be opened
/// leaves the app on the recording asked for, not listening (#4631).
#[test]
fn a_take_given_at_launch_is_read_at_its_own_calibres_lift() {
    const MARKER: &str = "TIMEGRAPHER_LAUNCH_LIFT_TEST_CHILD";
    if std::env::var_os(MARKER).is_none() {
        // The user's calibres are read from the settings folder: one of its
        // own, in a child test process.
        let root = std::env::temp_dir().join(format!("otg-launch-lift-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = module_path!().split_once("::").unwrap().1;
        let name = "a_take_given_at_launch_is_read_at_its_own_calibres_lift";
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("{path}::{name}"), "--nocapture"])
            .env(MARKER, "1")
            .env("TIMEGRAPHER_CONFIG_DIR", &root)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{out}\n{err}");
        assert!(out.contains("1 passed"), "{out}");
        return;
    }
    let store = timegrapher_core::calibre_store::default_path().unwrap();
    let (mut app, base) = two("launch-lift");
    let seiko = watch_id(&app, "Seiko");
    edit(&mut app, &seiko, |w| w.calibre = Some("Mine".into()));
    let mut settings = Settings {
        library: Some(base.join("Timegrapher Data")),
        ..app.settings()
    };
    settings.stations[0].mic_set_up = true;
    drop(app);
    for (at, file) in [
        ("elsewhere", "calibre = \"Mine\"\n"),
        ("Timegrapher Data/Seiko/takes/named", "calibre = \"Mine\"\n"),
        ("Timegrapher Data/Seiko/takes/unnamed", ""),
    ] {
        other_copy_saves(&store, |c| c.lift_angle_deg = Some(46.0));
        let take = base.join(at);
        drop(super::tests::opened_recording(&take, "a.wav", 10.0));
        let text = format!("{file}\n[[recording]]\nfile = \"a.wav\"\n");
        std::fs::write(take.join(MANIFEST), text).unwrap();
        let mut app = TimegrapherApp::new(Some(take), Some(settings.clone()));
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
        // The lift on show, and the one its beats are read at.
        let shown = |app: &TimegrapherApp| {
            let live = app.bench.recording.live.as_ref().expect("read");
            let read = live.config().analysis.amplitude.lift_deg;
            (app.bench.take.lift_deg, app.lift_known(), read)
        };
        assert_eq!(app.bench.take.calibre, "Mine", "{at}");
        assert_eq!(shown(&app), (46.0, true, 46.0), "{at}");
        other_copy_saves(&store, |c| c.lift_angle_deg = Some(54.0));
        app.cal.take_in_other_copies();
        app.follow_other_copies();
        assert_eq!(shown(&app), (54.0, true, 54.0), "{at}, changed since");
    }
    let gone = base.join("gone");
    let app = TimegrapherApp::new(Some(gone.clone()), Some(settings));
    assert!(app.message.as_ref().is_some_and(|m| m.1), "said");
    assert_eq!(app.bench.recording.file_path, gone.display().to_string());
    assert!(app.bench.recording.input == Input::File);
    assert!(!app.bench.recording.listen_pending);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose read failed keeps the lift its session file gives (#4592).
#[test]
fn a_lift_changed_in_another_copy_leaves_a_take_whose_read_failed() {
    let (mut app, base) = two("lift-failed");
    let store = base.join("calibres.json");
    let other_copy = |l| other_copy_saves(&store, |c| c.lift_angle_deg = Some(l));
    other_copy(60.0);
    app.cal = calibre_ui::Calibres::open(Some(store.clone()));
    let take = base.join("Timegrapher Data/Seiko/takes/old one");
    drop(super::tests::opened_recording(&take, "a.wav", 10.0));
    let text = "calibre = \"Mine\"\nlift = 60.0\nlift_known = true\n\n\
                [[recording]]\nfile = \"a.wav\"\n";
    std::fs::write(take.join(MANIFEST), text).unwrap();
    app.scan_library();
    app.bench.recording.input = Input::File;
    app.open_recording(&take, true);
    app.bench.recording.batch.as_mut().expect("a read").rx = std::sync::mpsc::channel().1;
    app.poll();
    assert!(app.bench.take_not_read().is_some());
    other_copy(54.0);
    app.cal.take_in_other_copies();
    app.follow_other_copies();
    assert_eq!(app.cal.lift("Mine"), Some(54.0));
    assert_eq!(app.bench.take.lift_deg, 60.0);
    let _ = std::fs::remove_dir_all(&base);
}

/// A calibre's beat rate changed in another copy is followed by each tab set
/// to it with no take, and its wheels by a take open too, whose Steadiness
/// then names them afresh; a rate picked by hand stays, and a tab of another
/// calibre is left (#4592).
#[test]
fn a_rate_and_wheels_changed_in_another_copy_are_followed() {
    let (mut app, base) = two("rate-elsewhere");
    let store = base.join("calibres.json");
    let other_copy = |bph: Option<u32>, third_s: f64| {
        other_copy_saves(&store, |c| {
            let turns = [("third wheel", third_s), ("fourth wheel", 60.0)];
            c.wheels = calibre_ui::custom("Mine", turns).wheels;
            c.set_bph(bph);
        });
    };
    other_copy(Some(21_600), 450.0);
    app.cal = calibre_ui::Calibres::open(Some(store.clone()));
    app.show_station(0);
    app.set_calibre("Mine".into());
    app.show_station(1);
    app.set_calibre("Mine".into());
    let changed = |app: &mut TimegrapherApp, bph, third_s| {
        other_copy(bph, third_s);
        let of = |app: &mut TimegrapherApp| {
            [0, 1].map(|i| {
                app.with_bench(i, |a| (a.bench.take.bph, a.bench.take.rev.settings))
                    .unwrap()
            })
        };
        let was = of(app);
        app.cal.take_in_other_copies();
        app.follow_other_copies();
        let now = of(app);
        // The rate on each tab, and whether its readings are due again.
        [0, 1].map(|i| (now[i].0, now[i].1 != was[i].1))
    };
    let both = [(Some(28_800), true); 2];
    assert_eq!(changed(&mut app, Some(28_800), 450.0), both);
    // Picked by hand on one tab: a rate, then Auto.
    app.change_bph(Some(18_000));
    let one = [(Some(21_600), true), (Some(18_000), true)];
    assert_eq!(changed(&mut app, Some(21_600), 450.0), one);
    app.change_bph(None);
    let auto = [(Some(28_800), true), (None, true)];
    assert_eq!(changed(&mut app, Some(28_800), 450.0), auto);
    // None given, then one: the tab left on Auto takes it.
    app.set_calibre("Theirs".into());
    changed(&mut app, None, 450.0);
    app.show_station(0);
    app.change_bph(None);
    let given = [(Some(19_800), true), (None, false)];
    assert_eq!(changed(&mut app, Some(19_800), 450.0), given);
    // A take keeps the rate it is read at, and takes the wheels.
    app.reset_session(48_000, "test".into());
    assert_eq!(changed(&mut app, Some(21_600), 450.0), given);
    assert_eq!(changed(&mut app, Some(21_600), 480.0), given);
    let wheels = app.calibre_wheels().unwrap();
    assert!(wheels.iter().any(|w| w.period_s == 480.0));
    let same = [(Some(19_800), false), (None, false)];
    assert_eq!(changed(&mut app, Some(21_600), 480.0), same);
    // Tooth counts alone: no wheel's turn changes, but a pinion's line is new.
    let mut user = UserCalibres::load(&store).unwrap();
    user.set_count("Mine", "third wheel", Some(75), None);
    user.set_count("Mine", "fourth wheel", None, Some(8));
    user.save(&store).unwrap();
    app.show_station(0);
    let turns = |app: &TimegrapherApp| format!("{:?}", app.calibre_wheels());
    let (was, meshes) = (app.bench.take.rev.settings, app.calibre_meshes());
    let turned = turns(&app);
    app.cal.take_in_other_copies();
    app.follow_other_copies();
    assert_eq!(turns(&app), turned);
    assert_ne!(app.calibre_meshes(), meshes);
    assert_ne!(app.bench.take.rev.settings, was);
    // A watch's own rate gives way to its calibre's, as when it is picked.
    changed(&mut app, None, 480.0);
    app.show_station(1);
    let seiko = watch_id(&app, "Seiko");
    edit(&mut app, &seiko, |w| {
        (w.calibre, w.bph) = (Some("Mine".into()), Some(18_000));
    });
    app.list_pick(seiko.clone());
    let watch = record(&app, &seiko);
    app.apply_watch(&watch);
    assert_eq!(app.bench.take.bph, Some(18_000));
    assert_eq!(
        changed(&mut app, Some(21_600), 480.0)[1],
        (Some(21_600), true)
    );
    // One out of range is set aside: the tab stays on Auto.
    edit(&mut app, &seiko, |w| w.bph = None);
    changed(&mut app, None, 480.0);
    app.change_bph(None);
    assert_eq!(changed(&mut app, Some(8_000), 480.0)[1].0, None);
    let _ = std::fs::remove_dir_all(&base);
}

/// Edit Watch open on a watch of another calibre keeps it (#4204).
#[test]
fn edit_watch_keeps_a_calibre_that_wasnt_renamed() {
    let (mut app, base) = two("form-other");
    let mine = add_mine(&mut app);
    let pepsi = watch_id(&app, "Pepsi");
    edit(&mut app, &pepsi, |w| w.calibre = Some("Theirs".into()));
    open_form(&mut app, &pepsi);
    let change = calibre_ui::Change {
        renamed: Some("Ours".into()),
        was: Some(mine),
        ..Default::default()
    };
    app.calibre_changed("Mine", &change);
    app.save_watch_form();
    assert_eq!(record(&app, &pepsi).calibre.as_deref(), Some("Theirs"));
    let _ = std::fs::remove_dir_all(&base);
}

/// A take opened from the Watches folder, whose lift angle wasn't known,
/// keeps the one picked on the Calibre card: its row and the take opened
/// again read with it (#4190), in a watch that has that lift already, and
/// in Unsorted Takes. One outside the folder stays as it was measured.
#[test]
fn a_lift_picked_on_an_opened_take_is_the_takes() {
    for folder in [
        "Timegrapher Data/Pepsi/takes",
        "Timegrapher Data/Unsorted/takes",
        "elsewhere",
    ] {
        let (mut app, base) = two("picked-lift");
        let take = base.join(folder).join("old one");
        drop(super::tests::opened_recording(
            &take,
            "take_part01-001.wav",
            10.0,
        ));
        let entry = "[[recording]]\nfile = \"take_part01-001.wav\"\nposition = \"DU\"\n";
        let file = format!("lift = 52.0\nlift_known = false\n\n{entry}");
        std::fs::write(take.join("session.toml"), file).unwrap();
        app.scan_library();
        app.list_pick(watch_id(&app, "Pepsi"));
        app.set_lift(55.0);
        app.save_card_to_watch();
        let open = |app: &mut TimegrapherApp| {
            app.open_recording(&take, false);
            while app.bench.recording.batch.is_some() {
                app.poll();
            }
            (app.bench.take.lift_deg, app.lift_known())
        };
        let row = || library::reading(&take).unwrap().amplitude_deg.unwrap();
        assert_eq!(open(&mut app), (52.0, false), "{folder}");
        let was = row();
        app.pick_lift(55.0);
        let card = app.whole_take().expect("read whole").m.amplitude_deg;
        let kept = folder != "elsewhere";
        let want = if kept { card.unwrap() } else { was };
        assert!(
            (row() - want).abs() < 0.05,
            "{folder}: {} not {want}",
            row()
        );
        app.new_session();
        let now = if kept { (55.0, true) } else { (52.0, false) };
        assert_eq!(open(&mut app), now, "{folder}");
        // The default picked again is the default, assumed, as before.
        app.pick_lift(DEFAULT_LIFT_DEG);
        app.new_session();
        assert_eq!(open(&mut app), (52.0, false), "{folder}");
        assert!((row() - was).abs() < 0.05, "{folder}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A Quick Listen stopped and then saved into a watch with another lift
/// angle: its Positions table, drawn in the same frame, and the figures
/// written with it are at the watch's lift, as its saved copy reads
/// (#4195). So are they once a lift is picked.
#[test]
fn a_stopped_quick_listen_kept_in_a_watch_reads_at_the_watchs_lift() {
    let (mut app, base) = two("kept-lift");
    let pepsi = watch_id(&app, "Pepsi");
    app.list_pick(pepsi.clone());
    app.set_lift(48.0);
    app.save_card_to_watch();
    app.pick_unsorted();
    app.watches_view.view = View::Bench;
    assert!(app.quick_listen_ready(true));
    heard_and_stopped(&mut app, &base, 20.0);
    let read_whole = |app: &mut TimegrapherApp| {
        while app.stop_read_waits().is_some() {
            app.poll_stop_read();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.poll_stop_read();
        assert!(app.stopped_take().is_some(), "read whole");
    };
    read_whole(&mut app);
    // The table's average amplitude: of the one position heard.
    let table = |app: &TimegrapherApp| {
        let t = app.free_table(&egui::Context::default()).expect("a table");
        t.mean[1].expect("an amplitude")
    };
    let at_52 = table(&app);
    app.keep_in_watch(&pepsi);
    assert_eq!(app.bench.take.lift_deg, 48.0);
    let at_48 = table(&app);
    assert!(
        (at_48 - at_52 * 48.0 / 52.0).abs() < 0.5,
        "{at_52}, then {at_48}"
    );
    while app.bench.keeping.saving.is_some() || !app.bench.keeping.after_save.is_empty() {
        app.wait_for_save();
        app.run_after_save();
    }
    let take = app.bench.session.saved_to().expect("saved").to_path_buf();
    let text = std::fs::read_to_string(take.join("session.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let written = json["result"]["amplitude_deg"].as_f64().expect("a figure");
    assert!((written - at_48).abs() < 0.5, "{written}, not {at_48}");
    read_whole(&mut app);
    app.pick_lift(44.0);
    let at_44 = table(&app);
    assert!(
        (at_44 - at_52 * 44.0 / 52.0).abs() < 0.5,
        "{at_52}, then {at_44}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// On an older take of a watch with no calibre, a beat rate picked on the
/// card is all that changes in the watch, never its lift angle, and a lift
/// picked never its beat rate (#4200).
#[test]
fn the_card_saves_to_the_watch_only_what_is_picked() {
    let (mut app, base) = two("one-figure");
    let pepsi = watch_id(&app, "Pepsi");
    app.list_pick(pepsi.clone());
    app.save_to_watch(|w| (w.lift, w.bph) = (Some(44.0), Some(18_000)));
    let watch = |app: &TimegrapherApp| {
        let w = &app.open_watch().expect("Pepsi").watch;
        (w.lift, w.bph)
    };
    assert_eq!(watch(&app), (Some(44.0), Some(18_000)));
    let take = base.join("Timegrapher Data/Pepsi/takes/old one");
    drop(super::tests::opened_recording(
        &take,
        "take_part01-001.wav",
        10.0,
    ));
    app.scan_library();
    app.open_recording(&take, false);
    let read = |app: &mut TimegrapherApp| {
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
    };
    read(&mut app);
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    app.pick_bph(Some(21_600));
    read(&mut app);
    assert_eq!(watch(&app), (Some(44.0), Some(21_600)));
    app.pick_bph(None);
    read(&mut app);
    app.save_to_watch(|w| w.bph = Some(18_000));
    app.pick_lift(48.0);
    assert_eq!(watch(&app), (Some(48.0), Some(18_000)));
    let _ = std::fs::remove_dir_all(&base);
}

/// A lift angle picked on an opened take isn't written to it while its
/// sound is being removed, the Watches folder is moved, or this copy can
/// only read that: the status bar says why.
#[test]
fn a_lift_picked_is_not_written_to_a_take_that_cant_be_saved_into() {
    let (mut app, base) = two("lift-refused");
    let take = base.join("Timegrapher Data/Pepsi/takes/old one");
    drop(super::tests::opened_recording(
        &take,
        "take_part01-001.wav",
        10.0,
    ));
    let entry = "[[recording]]\nfile = \"take_part01-001.wav\"\nposition = \"DU\"\n";
    std::fs::write(take.join("session.toml"), entry).unwrap();
    app.scan_library();
    app.open_recording(&take, false);
    while app.bench.recording.batch.is_some() {
        app.poll();
    }
    let file = || std::fs::read_to_string(take.join("session.toml")).unwrap();
    let was = file();
    let refused = |app: &mut TimegrapherApp, lift: f64, why: &str| {
        app.pick_lift(lift);
        assert_eq!(file(), was, "{why}");
        let said = app.message.as_ref().map(|(m, _)| m.clone());
        assert!(said.is_some_and(|m| m.contains(why)), "{why}");
    };
    app.bench.keeping.take_keep = Some((
        take.clone(),
        String::new(),
        AnalysisSave {
            rx: std::sync::mpsc::channel().1,
            progress: Default::default(),
            cancel: Default::default(),
            total_s: 1.0,
        },
    ));
    refused(&mut app, 44.0, "being removed");
    app.bench.keeping.take_keep = None;
    let (_tx, rx) = std::sync::mpsc::channel();
    app.library_moving = Some((base.clone(), rx));
    refused(&mut app, 45.0, super::library_folder::MOVING_NOW);
    app.library_moving = None;
    // The card keeps its lift, so the same one can be picked again.
    assert_eq!(app.bench.take.lift_deg, DEFAULT_LIFT_DEG);
    let read_only = |app: &mut TimegrapherApp, why: Option<&str>| match &mut app.library {
        Ok(Some(l)) => l.read_only = why.map(String::from),
        _ => panic!("a library"),
    };
    read_only(&mut app, Some("Another copy has it open"));
    refused(&mut app, 46.0, "Another copy has it open");
    read_only(&mut app, None);
    // Written, and the Watches list read again: the take's file grew.
    let bytes = |app: &TimegrapherApp| {
        app.library.as_ref().unwrap().as_ref().unwrap().watches[0].takes[0].bytes
    };
    let before = bytes(&app);
    app.pick_lift(47.0);
    assert!(file().contains("lift = 47.0"), "{}", file());
    let grew = (file().len() - was.len()) as u64;
    assert_eq!(bytes(&app), before + grew);
    let _ = std::fs::remove_dir_all(&base);
}

/// A recording in the Watches folder that no session file lists can't keep
/// a pick: each one is said not to be, also once the sound is read again
/// for it, and the session file of the take beside it, which isn't
/// its own, stays as it was (#4510).
#[test]
fn a_pick_on_a_recording_no_session_file_lists_is_said_not_to_be_kept() {
    let json = r#"{"watch": "", "lift_deg": 48.0, "bph": 18000}"#;
    let other = "lift = 50.0\n\n[[recording]]\nfile = \"other.wav\"\nposition = \"DU\"\n";
    for (name, record, listed) in [
        ("bare", None, None),
        ("recorded", Some(json), None),
        ("beside", None, Some(other)),
    ] {
        let (mut app, base) = two(&format!("pick-unlisted-{name}"));
        let take = base.join("Timegrapher Data/Unsorted/takes/old one");
        drop(super::tests::opened_recording(&take, "one.wav", 10.0));
        if let Some(json) = record {
            std::fs::write(take.join("session.json"), json).unwrap();
        }
        let mut path = take.clone();
        if let Some(toml) = listed {
            std::fs::copy(take.join("one.wav"), take.join("other.wav")).unwrap();
            std::fs::write(take.join("session.toml"), toml).unwrap();
            path = take.join("one.wav");
        }
        app.scan_library();
        let settle = |app: &mut TimegrapherApp| {
            while app.bench.recording.batch.is_some() {
                app.poll();
            }
        };
        let open = |app: &mut TimegrapherApp| {
            app.new_session();
            app.open_recording(&path, false);
            settle(app);
            assert_eq!(app.take_on_show(), Some(path.clone()), "{name}");
            let t = &app.bench.take;
            (t.bph, t.calibre.clone(), t.lift_deg)
        };
        let was = open(&mut app);
        for what in ["lift angle", "beat rate", "calibre"] {
            app.message = None;
            match what {
                "lift angle" => app.pick_lift(44.0),
                "beat rate" => app.pick_bph(Some(28_800)),
                _ => app.pick_calibre("Unitas 6497-2".into()),
            }
            settle(&mut app);
            let said = app.message.as_ref().map_or("", |(m, _)| m);
            let want = format!(
                "Couldn't save the {what} to the take: no session.toml in its folder lists it, \
                 so it will open again without the pick."
            );
            assert!(said.starts_with(&want), "{name}: {said}");
        }
        assert_eq!(app.bench.take.lift_deg, 44.0, "{name}: on show meanwhile");
        let now = std::fs::read_to_string(take.join("session.toml")).ok();
        assert_eq!(now.as_deref(), listed, "{name}");
        assert_eq!(open(&mut app), was, "{name}");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The note that a recording has no watch settings is said as it opens, and
/// not again once it is read again at a beat rate picked: it named the lift
/// angle it opened at, not the one picked since (#4598).
#[test]
fn the_note_of_no_settings_is_not_said_again_after_a_pick() {
    let (mut app, base) = two("note-once");
    let take = base.join("elsewhere");
    drop(super::tests::opened_recording(&take, "one.wav", 10.0));
    let settle = |app: &mut TimegrapherApp| {
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
        app.message.clone().map_or(String::new(), |(m, _)| m)
    };
    app.open_recording(&take, false);
    let note = "No watch settings in the file: Calibre Not Set, Lift 52°, Dial Up. ";
    let said = settle(&mut app);
    assert!(said.starts_with(note), "{said}");
    app.pick_lift(44.0);
    app.pick_bph(Some(28_800));
    let said = settle(&mut app);
    assert!(said.starts_with("Analysed the whole recording."), "{said}");
    assert_eq!(app.bench.take.lift_deg, 44.0);
    // Opened again, it starts from the defaults again, and says so.
    app.open_recording(&take, false);
    let said = settle(&mut app);
    assert!(said.starts_with(note), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A take whose sound goes while it is open says so of a lift picked, never
/// that its session file doesn't list it (Felix 93 on #4595).
#[test]
fn a_lift_picked_with_the_sound_gone_says_the_sound_cant_be_read() {
    let (mut app, base) = two("pick-sound-gone");
    let take = base.join("Timegrapher Data/Unsorted/takes/old one");
    drop(super::tests::opened_recording(&take, "one.wav", 10.0));
    let toml = "lift = 50.0\n\n[[recording]]\nfile = \"one.wav\"\nposition = \"DU\"\n";
    std::fs::write(take.join("session.toml"), toml).unwrap();
    app.scan_library();
    app.open_recording(&take, false);
    while app.bench.recording.batch.is_some() {
        app.poll();
    }
    std::fs::remove_file(take.join("one.wav")).unwrap();
    app.pick_lift(44.0);
    let said = app.message.as_ref().map_or("", |(m, _)| m);
    let want = "Couldn't save the lift angle to the take: its sound can't be read. ";
    assert!(said.starts_with(want), "{said}");
    let now = std::fs::read_to_string(take.join("session.toml")).unwrap();
    assert_eq!(now, toml);
    let _ = std::fs::remove_dir_all(&base);
}

/// A recording no session file lists, in a watch whose calibre isn't set:
/// the watch keeps the lift picked, and the message speaks of the take
/// alone, which opens again without it (Vernon 418 on #4595).
#[test]
fn a_lift_the_watch_keeps_is_said_not_to_be_kept_in_an_unlisted_take() {
    let (mut app, base) = two("pick-unlisted-watch");
    let pepsi = watch_id(&app, "Pepsi");
    app.list_pick(pepsi.clone());
    let take = base.join("Timegrapher Data/Pepsi/takes/old one");
    drop(super::tests::opened_recording(&take, "one.wav", 10.0));
    app.scan_library();
    let open = |app: &mut TimegrapherApp| {
        app.new_session();
        app.open_recording(&take, false);
        while app.bench.recording.batch.is_some() {
            app.poll();
        }
        app.bench.take.lift_deg
    };
    assert_eq!(open(&mut app), DEFAULT_LIFT_DEG);
    app.pick_lift(47.0);
    let said = app.message.as_ref().map_or("", |(m, _)| m);
    assert!(said.ends_with("so it will open again without the pick."));
    assert_eq!(record(&app, &pepsi).lift, Some(47.0));
    assert_eq!(open(&mut app), DEFAULT_LIFT_DEG);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take opened from the Watches folder keeps a beat rate, Auto and a
/// calibre picked on the Calibre card, as it does a lift angle: it opens
/// with them again and its row reads with them (Walter 303, #4225). One
/// outside the folder stays as it was measured, and one being copied is
/// not changed.
#[test]
fn a_rate_or_calibre_picked_on_an_opened_take_is_the_takes() {
    for folder in ["Timegrapher Data/Unsorted/takes", "elsewhere"] {
        let (mut app, base) = two("picked-rate");
        let take = base.join(folder).join("old one");
        drop(super::tests::opened_recording(
            &take,
            "take_part01-001.wav",
            10.0,
        ));
        let entry = "[[recording]]\nfile = \"take_part01-001.wav\"\nposition = \"DU\"\n";
        // Saved at a rate the watch doesn't beat at.
        let file = format!("bph = 18000\nlift = 52.0\nlift_known = false\n\n{entry}");
        std::fs::write(take.join("session.toml"), file).unwrap();
        let json = r#"{"watch": "", "lift_deg": 52.0, "bph": 18000}"#;
        std::fs::write(take.join("session.json"), json).unwrap();
        app.scan_library();
        let settle = |app: &mut TimegrapherApp| {
            while app.bench.recording.batch.is_some() {
                app.poll();
            }
        };
        let open = |app: &mut TimegrapherApp| {
            app.new_session();
            app.open_recording(&take, false);
            settle(app);
            let t = &app.bench.take;
            (t.bph, t.calibre.clone(), t.lift_deg)
        };
        let row = || library::reading(&take).unwrap().rate_s_per_day;
        let kept = folder != "elsewhere";
        let was = (Some(18_000), String::new(), 52.0);
        assert_eq!(open(&mut app), was, "{folder}");
        assert_eq!(row(), None, "{folder}");
        app.pick_bph(Some(28_800));
        settle(&mut app);
        let picked = (Some(28_800), String::new(), 52.0);
        assert_eq!(row().is_some(), kept, "{folder}");
        let now = open(&mut app);
        assert_eq!(now, if kept { picked } else { was.clone() }, "{folder}");
        // Its beat rate and lift angle with it.
        app.pick_calibre("ETA 2824-2".into());
        settle(&mut app);
        let t = &app.bench.take;
        let picked = (t.bph, t.calibre.clone(), t.lift_deg);
        assert_eq!((picked.0, picked.1.as_str()), (Some(28_800), "ETA 2824-2"));
        let now = open(&mut app);
        assert_eq!(now, if kept { picked } else { was.clone() }, "{folder}");
        // Another's lift takes the place of one that was known.
        if kept {
            app.pick_calibre("Unitas 6497-2".into());
            settle(&mut app);
            let other = (Some(21_600), "Unitas 6497-2".to_string(), 44.0);
            assert_eq!(open(&mut app), other);
            let text = std::fs::read_to_string(take.join("session.toml")).unwrap();
            assert!(text.contains("lift = 44.0"), "{text}");
            app.pick_calibre("ETA 2824-2".into());
            settle(&mut app);
        }
        app.pick_bph(None);
        settle(&mut app);
        let now = open(&mut app).0;
        assert_eq!(now, if kept { None } else { was.0 }, "{folder}");
        assert_eq!(row().is_some(), kept, "{folder}");
        let file = || std::fs::read_to_string(take.join("session.toml")).unwrap();
        let before = file();
        app.bench.keeping.take_keep = Some((
            take.clone(),
            String::new(),
            AnalysisSave {
                rx: std::sync::mpsc::channel().1,
                progress: Default::default(),
                cancel: Default::default(),
                total_s: 1.0,
            },
        ));
        if kept {
            let shown = app.bench.take.bph;
            app.pick_bph(Some(21_600));
            app.pick_calibre("Unitas 6497-2".into());
            assert_eq!(app.bench.take.bph, shown);
            assert_eq!(app.bench.take.calibre, "ETA 2824-2");
            let said = app.message.as_ref().map(|(m, _)| m.clone()).unwrap();
            assert!(said.contains("The calibre can't change yet"), "{said}");
        }
        assert_eq!(file(), before);
        app.bench.keeping.take_keep = None;
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Edit Watch on the watch `id`: its lift angle and beat rate set, saved.
fn edit_watch(app: &mut TimegrapherApp, id: &str, lift: f64, bph: u32) {
    let Ok(Some(l)) = &app.library else { panic!() };
    let entry = l.watches.iter().find(|e| e.watch.id == id).unwrap();
    let mut watch = entry.watch.clone();
    (watch.lift, watch.bph) = (Some(lift), Some(bph));
    app.watches_view.watch_form = Some(watches::Form {
        watch,
        new: false,
        error: None,
    });
    app.save_watch_form();
    assert!(app.watches_view.watch_form.is_none());
}

/// A test waiting for Start Test follows its watch when another tab
/// changes it, in Edit Watch or on an older take's card, so it starts and
/// is saved with the watch's details as they are then; a take opened on a
/// tab keeps its own (#4201).
#[test]
fn a_test_set_up_follows_its_watch_changed_on_another_tab() {
    let (mut app, base) = two("set-up-follows");
    let pepsi = watch_id(&app, "Pepsi");
    let edit = |app: &mut TimegrapherApp, lift, bph| edit_watch(app, &pepsi, lift, bph);
    let has = |app: &TimegrapherApp| (app.bench.take.lift_deg, app.bench.take.bph);
    edit(&mut app, 52.0, 28_800);
    app.list_pick(pepsi.clone());
    app.new_take(NewTake::Positions, false);
    assert_eq!(has(&app), (52.0, Some(28_800)));

    // The other tab shows an older take of the watch.
    app.add_station();
    app.add_bench(1);
    app.show_bench(1);
    let take = base.join("Timegrapher Data/Pepsi/takes/old one");
    drop(super::tests::opened_recording(
        &take,
        "take_part01-001.wav",
        10.0,
    ));
    app.scan_library();
    app.bench.recording.input = Input::File;
    app.open_recording(&take, true);
    while app.bench.recording.batch.is_some() {
        app.poll();
    }
    let old = has(&app);
    edit(&mut app, 44.0, 21_600);
    assert_eq!(has(&app), old, "a take opened keeps its own");
    app.show_bench(0);
    assert_eq!(app.ready_test(), Some(NewTake::Positions));
    assert_eq!(has(&app), (44.0, Some(21_600)));

    // A beat rate picked on the older take's card is the watch's too.
    app.show_bench(1);
    app.pick_bph(Some(18_000));
    app.show_bench(0);
    assert_eq!(app.bench.take.bph, Some(18_000));

    // The test begun is saved with them.
    edit(&mut app, 44.0, 21_600);
    app.start_ready_test();
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.begin_guided_test(guided::Kind::Positions, None, true);
    let m = app.take_manifest();
    assert_eq!(
        (m.lift, m.bph, m.lift_known),
        (Some(44.0), Some(21_600), Some(true))
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch changed on one tab leaves another alone where it has another
/// watch's test set up, runs a test of the watch, reads a take of it, or
/// shows one it couldn't read (#4201).
#[test]
fn a_watch_changed_on_another_tab_leaves_other_watches_and_takes_alone() {
    let (mut app, base) = two("left-alone");
    let (pepsi, seiko) = (watch_id(&app, "Pepsi"), watch_id(&app, "Seiko"));
    edit_watch(&mut app, &pepsi, 52.0, 28_800);
    edit_watch(&mut app, &seiko, 50.0, 18_000);
    app.add_bench(1);
    app.show_bench(0);
    let has = |app: &TimegrapherApp| {
        let t = &app.bench.take;
        (t.watch.clone(), t.lift_deg, t.bph)
    };
    // Pepsi changed on the other tab, then this one shown again.
    let changed = |app: &mut TimegrapherApp, lift, bph| {
        let before = has(app);
        app.show_bench(1);
        edit_watch(app, &pepsi, lift, bph);
        app.show_bench(0);
        (before, has(app))
    };

    app.list_pick(seiko);
    app.new_take(NewTake::Positions, false);
    let (before, after) = changed(&mut app, 44.0, 21_600);
    assert_eq!(before, ("Seiko".into(), 50.0, Some(18_000)));
    assert_eq!(after, before, "another watch's test");
    app.leave_ready_test();

    app.list_pick(pepsi.clone());
    app.new_take(NewTake::Positions, false);
    app.start_ready_test();
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.begin_guided_test(guided::Kind::Positions, None, true);
    let (before, after) = changed(&mut app, 45.0, 19_800);
    assert_eq!(before, ("Pepsi".into(), 44.0, Some(21_600)));
    assert_eq!(after, before, "a test begun");
    app.new_session();

    let take = base.join("Timegrapher Data/Pepsi/takes/old one");
    drop(super::tests::opened_recording(
        &take,
        "take_part01-001.wav",
        10.0,
    ));
    app.scan_library();
    app.bench.recording.input = Input::File;
    app.open_recording(&take, true);
    let of_pepsi = |app: &TimegrapherApp| {
        assert_eq!(app.watches_view.watch_open.as_ref(), Some(&pepsi));
        assert!(app.bench.recording.live.is_none() && !app.running());
    };
    of_pepsi(&app);
    assert!(app.bench.recording.batch.is_some(), "being read");
    let (before, after) = changed(&mut app, 46.0, 21_600);
    assert_eq!(after, before, "a take being read");
    while app.bench.recording.batch.is_some() {
        app.poll();
    }

    app.change_bph(Some(25_200));
    app.bench.recording.batch.as_mut().expect("a read").rx = std::sync::mpsc::channel().1;
    app.poll();
    of_pepsi(&app);
    assert_eq!(app.bench.take_not_read(), Some(take));
    let (before, after) = changed(&mut app, 47.0, 28_800);
    assert_eq!(after, before, "a take not read");
    let _ = std::fs::remove_dir_all(&base);
}
