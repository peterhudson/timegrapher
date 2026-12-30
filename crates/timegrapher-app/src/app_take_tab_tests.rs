//! A take in a tab of its own (#1862, M8b): "+" › Open a Take opens a
//! bench that shows the take and belongs to no station. Every way to
//! listen refuses on it, and closing it keeps nothing for a station.

use super::benches_tests::{closes, quit_answer};
use super::tests::{painted_text, themed};
use super::*;
use crate::app::menus::tests::click_text;
use crate::app::menus::MenuCommand;
use crate::app::recording::opening::OpenFor;
use timegrapher_core::synth::{generate, SynthConfig};

/// Two inputs, a and b, listed; the first station on a, a second
/// station on b, its tab not yet added ([`TimegrapherApp::station_tabs_settled`]).
pub(super) fn two() -> TimegrapherApp {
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
    app
}

/// A saved take of 20 s of ticking, in a folder named `name` under a
/// fresh folder for test `test`.
pub(super) fn a_take(test: &str, name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("otg-take-tab-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let take = base.join(name);
    std::fs::create_dir_all(&take).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 20.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&take.join("du.wav"), &audio).unwrap();
    std::fs::write(
        take.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = 'du.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    take
}

/// Read the take on show whole.
pub(super) fn read_whole(app: &mut TimegrapherApp) {
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
}

/// "+" › Open a Take… opens the take in a new tab, shown at once and
/// named for the take; the station's tab stays as it was. The tab's
/// hover says it doesn't listen.
#[test]
fn a_take_opens_in_a_tab_of_its_own() {
    let mut app = two();
    let take = a_take("opens", "2026-12-10 09.17");
    app.watches_view.view = View::Watches;
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    assert_eq!(app.watches_view.view, View::Bench);
    assert!(app.bench.take_only);
    assert!(!app.bench_at(0).take_only, "the station's tab is as it was");
    assert_eq!(app.bench.take_on_show(), Some(take));
    assert_eq!(app.tab_name(1), "2026-12-10 09.17");
    assert_eq!(app.tab_name(0), "Station 1");
    assert_eq!(
        app.tab_hint(1),
        "2026-12-10 09.17, a take with no watch. This tab doesn't listen."
    );
    assert_eq!(app.bench.recording.device, None, "no microphone of its own");
}

/// A take some tab already shows opens no second tab: that tab shows.
#[test]
fn a_take_already_in_a_tab_shows_that_tab() {
    let mut app = two();
    let take = a_take("again", "Again");
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.open_take_tab(take);
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
}

/// Every way to listen refuses on a take's own tab, saying why, and
/// opens nothing: Listen, Quick Listen (as at launch and from the setup
/// sheet), a test's New Take, carrying on, and opening the input itself.
#[test]
fn a_take_tab_never_opens_a_microphone() {
    let mut app = two();
    app.open_take_tab(a_take("refuses", "Refuses"));
    read_whole(&mut app);
    let refused = |app: &mut TimegrapherApp, what: &str| {
        assert!(!app.opening_input(), "{what} opened the input");
        assert!(!app.running(), "{what} listened");
        assert_eq!(
            app.message.as_ref().map(|m| m.0.as_str()),
            Some(bench::TAKE_TAB_LISTENS_NOT),
            "{what}"
        );
        assert_eq!(app.bench.test.test_ready, None, "{what} set a test up");
        app.message = None;
    };
    app.quick_listen(true);
    refused(&mut app, "Quick Listen");
    app.new_take(NewTake::Listen, true);
    refused(&mut app, "Listen");
    for kind in [
        NewTake::Positions,
        NewTake::Poise,
        NewTake::Complication,
        NewTake::PowerReserve,
    ] {
        app.new_take(kind, true);
        refused(&mut app, kind.name());
    }
    app.start_microphone();
    refused(&mut app, "start_microphone");
    app.resume_microphone();
    refused(&mut app, "Resume");
    app.open_input_for(None, OpenFor::Resume);
    refused(&mut app, "open_input_for");
    assert!(app.take_on_show().is_some(), "the take stays on show");

    // A station's tab still listens as it did: the refusal is the take
    // tab's alone.
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!(app.mic_refused(), None);
}

/// The setup sheet sets up a station's microphone: it doesn't show over
/// a take's own tab, and listens for nothing there.
#[test]
fn the_setup_sheet_waits_while_a_take_tab_shows() {
    let mut app = two();
    app.open_take_tab(a_take("sheet", "Sheet"));
    read_whole(&mut app);
    app.setup_sheet = true;
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| app.setup_sheet_dialog(ctx));
    assert!(!app.setup_tried, "the sheet didn't show");
    assert!(app.setup_sheet, "it shows on a station's tab");
    assert!(!app.opening_input());
}

/// Closing a take's own tab keeps nothing for a station: the first
/// station's layout and microphone are what its own tab left.
#[test]
fn closing_a_take_tab_keeps_nothing_for_a_station() {
    let mut app = two();
    app.open_take_tab(a_take("close", "Close"));
    read_whole(&mut app);
    let before = (app.stations[0].panes.is_some(), app.stations[0].mic.clone());
    app.bench.panes_view.show_readings = !app.bench.panes_view.show_readings;
    app.close_tab(1);
    assert!(app.confirm.is_none(), "nothing to ask about");
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
    assert!(!app.bench.take_only);
    assert_eq!(
        (app.stations[0].panes.is_some(), app.stations[0].mic.clone()),
        before
    );
}

/// × on a take's own tab holding changes not saved asks with the tab's
/// own words, never Remove Station's, even after a Remove Station
/// question was cancelled some other way (Vernon 350).
#[test]
fn closing_a_take_tab_with_changes_asks_to_close_it() {
    let mut app = two();
    app.open_take_tab(a_take("unsaved", "Unsaved"));
    read_whole(&mut app);
    app.bench.take.masked = vec![(3.0, 5.0)];
    app.station_removing = Some(1);
    app.close_tab(1);
    assert_eq!(app.confirm, Some(Confirm::CloseBench));
    app.station_removing = Some(1);
    let ctx = themed();
    let mut text = String::new();
    for _ in 0..2 {
        text = painted_text(&ctx.run(super::tests::screen(), |ctx| {
            app.panels(ctx);
            app.confirm_dialog(ctx);
        }));
    }
    assert!(text.contains("Close this tab without saving?"), "{text}");
    assert!(text.contains("Close Without Saving"), "{text}");
    assert!(!text.contains("Remove"), "{text}");
}

/// Settings › Stations on a take's own tab: every station is another's,
/// each with its own microphone menu, and no Level group, since nothing
/// listens there.
#[test]
fn settings_on_a_take_tab_list_every_station_as_anothers() {
    let mut app = two();
    app.open_take_tab(a_take("settings", "Settings"));
    read_whole(&mut app);
    assert_eq!(app.shown_station(), None);
    assert_eq!(app.mic_label(0), "A Mic");
    let ctx = themed();
    let mut page = || {
        ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.stations_page(ui));
        })
    };
    let _ = page();
    let painted = painted_text(&page());
    let text: Vec<&str> = painted.lines().collect();
    assert_eq!(text.iter().filter(|t| **t == "Remove Station").count(), 2);
    // Each card has its own Level (#3240).
    assert_eq!(
        text.iter().filter(|t| **t == "Level").count(),
        2,
        "{text:?}"
    );
    assert!(!text.contains(&"Show Every Input"), "{text:?}");

    app.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!(app.shown_station(), Some(0));
}

/// A take that fails to open leaves no tab behind: a folder with no
/// recording in it is refused, its tab goes, and the tab and view shown
/// before come back (Hugh 157 on #3083).
#[test]
fn a_take_that_fails_to_open_leaves_no_tab() {
    let mut app = two();
    let empty = a_take("fails", "Take").with_file_name("Holiday Photos");
    std::fs::create_dir_all(&empty).unwrap();
    app.station_tabs_settled();
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.watches_view.view = View::Watches;
    app.open_take_tab(empty.clone());
    let why = format!("There are no WAV or FLAC files in {}.", empty.display());
    assert_eq!(app.message, Some((why, true)), "it says why");
    assert_eq!((app.bench_count(), app.shown_at), (2, 0));
    assert_eq!(app.watches_view.view, View::Watches);
    assert!(app.benches().all(|b| !b.take_only));
}

/// Open's question called off (Cancel: "Close without opening
/// anything") leaves no tab either; a dialog closed with nothing picked
/// opens none.
#[test]
fn a_take_whose_open_is_called_off_leaves_no_tab() {
    let mut app = two();
    let take = a_take("cancel", "Outside");
    let root = take.parent().unwrap().join("Watches");
    drop(library::Library::create(&root).unwrap());
    app.use_library(Some(root));
    // "+" › Open a Take…'s dialog closed with nothing picked.
    app.open_take_tab_asked();
    let app = std::sync::Mutex::new(app);
    assert!(crate::pick::answer(&app, |_, pick| {
        assert_eq!(pick, Pick::Folder);
        Vec::new()
    }));
    let mut app = app.into_inner().unwrap();
    assert_eq!(app.bench_count(), 1);
    // A take from outside the watches: Open asks first, the tab waits.
    app.open_take_tab(take);
    assert!(app.bench.keeping.open_ask.is_some());
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    app.take_tab_settled();
    assert_eq!(app.bench_count(), 2, "it waits on the question");
    // Cancel, as the question's own button does it.
    app.bench.keeping.open_ask = None;
    app.keep_cancelled();
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
    assert!(!app.bench.take_only);
}

/// A take's tab stays while it shows its take, and forgets the tab to go
/// back to once it has.
#[test]
fn a_take_tab_that_opened_stays() {
    let mut app = two();
    app.open_take_tab(a_take("stays", "Stays"));
    read_whole(&mut app);
    app.take_tab_settled();
    assert_eq!(app.bench.back_to, None);
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
}

/// It stays too where a later read of its take fails, for a beat rate that
/// reads it again (#4061).
#[test]
fn a_take_tab_whose_take_is_not_read_again_stays() {
    let mut app = two();
    let take = a_take("again", "Again");
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    app.take_tab_settled();
    app.change_bph(Some(21_600));
    app.bench.recording.batch.as_mut().expect("a read").rx = std::sync::mpsc::channel().1;
    app.poll();
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    app.change_bph(Some(28_800));
    read_whole(&mut app);
    assert_eq!(app.take_on_show(), Some(take));
}

/// A take tab's refusal goes when another tab shows: it isn't true of a
/// station's tab (Walter 192 on #3083).
#[test]
fn a_take_tabs_refusal_goes_with_it() {
    let mut app = two();
    app.open_take_tab(a_take("message", "Message"));
    read_whole(&mut app);
    app.new_take(NewTake::Positions, true);
    assert_eq!(
        app.message.as_ref().map(|m| m.0.as_str()),
        Some(bench::TAKE_TAB_LISTENS_NOT)
    );
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!(app.message, None);
    // Another message stays as it was.
    app.info_msg("Saved".into());
    app.tab_pressed(tabs::TabPress::Bench(1));
    assert_eq!(app.message.as_ref().map(|m| m.0.as_str()), Some("Saved"));
}

/// New Session is greyed on a take's own tab, saying how to close it, so
/// it leaves no empty tab named for the take (Walter 192 on #3083).
#[test]
fn new_session_is_greyed_on_a_take_tab() {
    let mut app = two();
    app.open_take_tab(a_take("session", "Session"));
    read_whole(&mut app);
    assert!(app.bench.recording.live.is_some(), "a take opened has one");
    assert!(!app.menu_enabled(MenuCommand::NewSession));
    assert_eq!(
        app.new_session_off(),
        "This tab shows only its take. To close it, use × on the tab."
    );
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        app.run_menu_command(ctx, MenuCommand::NewSession)
    });
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    assert!(app.take_on_show().is_some(), "the take stays on show");
}

/// Two inputs and a Watches folder holding one take, opened in a tab of
/// its own: Station 1's tab, then the take's, on show.
fn take_in_watches(test: &str) -> (TimegrapherApp, PathBuf) {
    let mut app = two();
    let outside = a_take(test, "In Watches");
    let root = outside.parent().unwrap().join("Watches");
    let unsorted = library::Library::create(&root)
        .unwrap()
        .unsorted_dir()
        .unwrap();
    std::fs::create_dir_all(&unsorted).unwrap();
    let take = unsorted.join("In Watches");
    timegrapher_core::recorder::rename_settled(&outside, &take).unwrap();
    app.use_library(Some(root));
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    assert!(
        app.bench.keeping.open_ask.is_none(),
        "in the watches: no question"
    );
    assert_eq!(app.take_on_show(), Some(take.clone()));
    (app, take)
}

/// A take's tab whose take is let go later goes too, as × closes it: by
/// "No Watch (Quick Listen)" picked on its watch line (Walter 192).
#[test]
fn a_take_let_go_by_the_watch_line_takes_its_tab() {
    let (mut app, _) = take_in_watches("line");
    app.line_pick(None, true);
    assert_eq!(app.take_on_show(), None, "the pick let the take go");
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
    assert!(!app.bench.take_only);
}

/// A take's tab not on show whose take is let go goes too, and the tab
/// and view on show stay.
#[test]
fn a_take_tab_not_on_show_goes_without_moving_the_view() {
    let (mut app, _) = take_in_watches("hidden");
    app.station_tabs_settled();
    app.tab_pressed(tabs::TabPress::Bench(2));
    app.tab_pressed(tabs::TabPress::Watches);
    app.with_bench(1, TimegrapherApp::new_session);
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    assert_eq!(app.bench.station, 1);
    assert_eq!(app.watches_view.view, View::Watches);
    assert!(app.benches().all(|b| !b.take_only));
}

/// The take a tab shows deleted from Watches: the take is let go and its
/// tab goes, never left empty and named for it (Vernon 259).
#[test]
fn a_take_deleted_from_watches_leaves_no_empty_tab() {
    let (mut app, take) = take_in_watches("delete");
    app.answer_take_ask(watches::Ask::Delete {
        take: take.clone(),
        bytes: 0,
    });
    app.take_tab_settled();
    assert!(!take.exists(), "{:?}", app.message);
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
    assert!(!app.bench.take_only);
}

/// A take's tab with a question still asked on it (here: whether to open
/// a recording over it) waits for the answer before it goes.
#[test]
fn a_take_tab_waits_on_a_question_asked_on_it() {
    let mut app = two();
    let take = a_take("asked", "Asked");
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    app.new_session();
    app.confirm = Some(Confirm::Open {
        path: take,
        no_watch: false,
    });
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    app.confirm = None;
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
}

/// A plan run opened with a take's own tab on show gets a tab of its own
/// beside it (#4685), named for the plan, and goes as a take's does once the
/// run-down is let go (#3437).
#[test]
fn a_run_opened_beside_a_take_tab_gets_its_own() {
    use timegrapher_core::plan::{Plan, Run, RunDownPositions, Step, Until};
    let mut app = two();
    let take = a_take("run", "Beside");
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    let plan = Plan {
        name: "Morning Check".into(),
        steps: vec![Step::cycle(RunDownPositions::CycleSix, Until::Stops)],
    };
    let id = "0123456789abcdef".to_string();
    let run = Run::new(id, "w", &plan, "2026-12-11T08:00:00Z", None).unwrap();
    app.open_run(take, run);
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (3, 2));
    assert_eq!(app.tab_name(2), "Morning Check");
    assert_eq!(
        app.tab_hint(2),
        "Morning Check is a run-down in a tab of its own. It doesn't listen."
    );
    app.new_session();
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
}

/// Stop while a take is still being read whole keeps nothing of it, on
/// a station's tab as on a take's (Vernon 259 asked): the read is called
/// off, so a take's tab goes and the tab and view before it come back,
/// as for Cancel.
#[test]
fn stop_during_a_take_tabs_first_read_calls_the_open_off() {
    // On a station's tab, Stop during the read leaves nothing on show.
    let mut app = two();
    let take = a_take("stop", "Stopped");
    app.open_recording(&take, false);
    assert!(app.bench.recording.batch.is_some(), "still reading");
    app.stop();
    assert_eq!(app.take_on_show(), None);
    assert!(app.bench.recording.live.is_none(), "nothing read is kept");
    // On a take's tab, the same: the open is called off.
    app.watches_view.view = View::Watches;
    app.open_take_tab(take);
    assert!(app.bench.recording.batch.is_some(), "still reading");
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    app.stop();
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
    assert_eq!(app.watches_view.view, View::Watches);
}

/// On a take's own tab the Listen button is greyed: a press does
/// nothing, where a take opened on a station's tab asks to close it.
#[test]
fn listen_is_greyed_on_a_take_tab() {
    let mut app = two();
    app.open_take_tab(a_take("listen", "Listen"));
    read_whole(&mut app);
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
    assert_eq!(app.confirm, None, "greyed: the press did nothing");
    assert!(app.message.is_none() && !app.opening_input());
    // The same press with the take as a station's would ask first.
    app.bench.take_only = false;
    app.bench.recording.device = Some("coreaudio:a".into());
    frame(&mut app, 3.0, Vec::new());
    frame(&mut app, 4.0, press);
    assert_eq!(app.confirm, Some(Confirm::CloseToListen(false)));
}

/// Watches' New Take on a take's own tab starts on a free station
/// (#1862, M9); with none free it is greyed with the refusal as its
/// reason, beside its title as the Bench's busy reason is.
#[test]
fn new_take_is_greyed_on_a_take_tab() {
    let mut app = two();
    assert_eq!(app.new_take_why(), None);
    app.open_take_tab(a_take("newtake", "New Take"));
    read_whole(&mut app);
    assert_eq!(app.new_take_why(), None, "the first station is free");
    app.stations[1].mic = None;
    let base = std::env::temp_dir().join(format!("otg-take-tab-newtake-in-{}", std::process::id()));
    let _tx = app.with_bench(0, |a| super::tests::queued_capture(a, &base));
    assert_eq!(
        app.new_take_why().as_deref(),
        Some(bench::TAKE_TAB_LISTENS_NOT)
    );
}

/// The close question names the tab: a take's own tab by its take.
#[test]
fn the_close_question_names_a_take_tab_by_its_take() {
    let mut app = two();
    app.open_take_tab(a_take("close-text", "2026-12-10 09.17"));
    read_whole(&mut app);
    assert!(
        app.close_bench_text()
            .starts_with("2026-12-10 09.17 is listening."),
        "{}",
        app.close_bench_text()
    );
}

/// A take a station's tab saved into and holds, stopped (not on show as
/// opened), opens no second tab: that tab shows.
#[test]
fn a_take_a_station_tab_holds_shows_that_tab() {
    let mut app = two();
    let take = a_take("held", "Held");
    let m = app.bench.session.metadata_snapshot(app.save_metadata());
    app.bench.session.mark_saved(1.0, take.clone(), m);
    assert_eq!(app.take_on_show(), None);
    assert_eq!(app.take_held(), Some(take.clone()));
    app.station_tabs_settled();
    app.tab_pressed(tabs::TabPress::Bench(1));
    assert_eq!(app.shown_at, 1);
    app.open_take_tab(take);
    assert_eq!((app.bench_count(), app.shown_at), (2, 0));
}

/// A take's tab starts with the panes laid out as the bench on show had
/// them.
#[test]
fn a_take_tab_copies_the_panes_on_show() {
    let mut app = two();
    let shown = !app.bench.panes_view.show_readings;
    app.bench.panes_view.show_readings = shown;
    app.open_take_tab(a_take("panes", "Panes"));
    read_whole(&mut app);
    assert_eq!(app.bench.panes_view.show_readings, shown);
}

/// A take's own tab is no station's (#3225): on show it has no icon
/// and no tint. Every mark in a station's colour on the tab row is the
/// first station's icon, before its name, and the tab's fill is the
/// plain raised fill.
#[test]
fn a_take_tab_has_no_station_icon_or_tint() {
    let mut app = two();
    app.open_take_tab(a_take("mark", "Mark"));
    read_whole(&mut app);
    let ctx = themed();
    let mut out = None;
    for _ in 0..2 {
        out = Some(ctx.run(super::tests::screen(), |ctx| app.panels(ctx)));
    }
    let out = out.unwrap();
    let mut want = None;
    let _ = ctx.run(super::tests::screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let tapes: Vec<Color32> = (crate::settings::Tape::ALL.iter())
                .map(|&t| stations::tape(ui, t))
                .collect();
            let tints: Vec<Color32> = tapes.iter().map(|&c| stations::tab_tint(ui, c)).collect();
            want = Some((tapes, tints, theme::pal(ui).raised));
        });
    });
    let (tapes, tints, raised) = want.unwrap();
    let name = |n: &str| {
        (out.shapes.iter())
            .find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == n => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no {n}: {}", painted_text(&out)))
    };
    let (first, take) = (name("Station 1"), name("Mark"));
    let row = |r: egui::Rect| (r.center().y - take.center().y).abs() < 8.0;
    let mut fills = Vec::new();
    for c in &out.shapes {
        let r = c.shape.visual_bounding_rect();
        let colour = match &c.shape {
            egui::Shape::Rect(s) => {
                fills.push(s.fill);
                None
            }
            egui::Shape::Path(p) => match p.stroke.color {
                egui::epaint::ColorMode::Solid(c) => Some(c),
                _ => None,
            },
            egui::Shape::Circle(c) => Some(c.fill),
            egui::Shape::Mesh(m) => m.vertices.first().map(|v| v.color),
            _ => None,
        };
        if colour.is_some_and(|c| tapes.contains(&c)) && row(r) {
            assert!(
                r.right() <= first.left(),
                "a station mark at {r:?}, the take's at {take:?}"
            );
        }
    }
    assert!(fills.contains(&raised), "the take's tab isn't raised");
    assert!(!fills.iter().any(|f| tints.contains(f)), "a tab is tinted");
}

/// The masks and positions saved in the session file of the take in `dir`.
fn saved_marks(dir: &Path) -> (Vec<[f64; 2]>, Vec<Option<String>>) {
    let (m, _) = read_manifest(dir).unwrap().unwrap();
    let masks = m.recordings.iter().flat_map(|e| e.masked.clone()).collect();
    let positions = m.recordings.iter().map(|e| e.position.clone()).collect();
    (masks, positions)
}

/// The ways a take is opened, but "+".
const OPENS: [fn(&mut TimegrapherApp, PathBuf); 3] = [
    // File › Open Folder… and Open Recording…, and a drop on the window.
    TimegrapherApp::open_take_tab,
    // On the command line.
    |app, p| app.open_in_tab(p, None),
    // Open in Watches.
    |app, p| {
        app.watches_view.view = View::Watches;
        app.take_action(Some(watches::TakeAction::Open(p)));
    },
];

/// A take can't be open in two tabs, or each would save its marks over the
/// other's (#3943): every way to open one goes to the tab that has it, and
/// a mask saved there stays when a position is painted and saved after. A
/// mask taken out there on purpose goes from the file.
#[test]
fn a_take_another_tab_has_is_not_opened_twice() {
    for (n, open) in OPENS.iter().enumerate() {
        let mut app = two();
        let take = a_take(&format!("twice-{n}"), "Twice");
        app.open_take_tab(take.clone());
        read_whole(&mut app);
        app.mask(5.0, 12.0);
        app.save_marks();
        app.tab_pressed(tabs::TabPress::Bench(0));
        open(&mut app, take.clone());
        assert_eq!((app.bench_count(), app.shown_at), (2, 1), "way {n}");
        assert_eq!(app.watches_view.view, View::Bench);
        assert_eq!(app.bench_at(0).take_on_show(), None, "way {n}");
        app.bench.take.brush = Some(Position::CrownLeft);
        app.paint_position(14.0, 18.0);
        app.save_marks();
        let (masks, positions) = saved_marks(&take);
        assert!(!masks.is_empty(), "way {n}: the mask went");
        assert!(positions.contains(&Some("CL".into())), "{positions:?}");
        app.put_masked(Vec::new());
        app.save_marks();
        assert!(saved_marks(&take).0.is_empty(), "way {n}");
    }
}

/// The other way about: a take open on a station's tab goes to it from "+"
/// and from another station's tab, its unsaved mask kept.
#[test]
fn a_take_a_station_shows_is_not_opened_on_another() {
    let mut app = two();
    let take = a_take("station", "Station");
    // As sound found unsaved opens on its station's tab.
    app.open_recording(&take, true);
    read_whole(&mut app);
    app.mask(5.0, 12.0);
    app.station_tabs_settled();
    for open in OPENS
        .iter()
        .chain(&[TimegrapherApp::open_take_tab as fn(&mut _, _)])
    {
        app.tab_pressed(tabs::TabPress::Bench(1));
        open(&mut app, take.clone());
        assert_eq!((app.bench_count(), app.shown_at), (2, 0));
        assert_eq!(app.bench_at(1).take_on_show(), None);
        assert!(app.marks_unsaved());
    }
}

/// A recording in a take and the take's folder save the same entries, so
/// one goes to the tab of the other, which says which it has. Another take
/// opens in a tab of its own, once.
#[test]
fn a_recording_in_a_take_goes_to_the_tab_of_the_take() {
    let take = a_take("file", "Folder");
    let file = take.join("du.wav");
    for (first, then, says) in [
        (
            &take,
            &file,
            "\"du.wav\" is part of \"Folder\", which is already open.",
        ),
        (
            &file,
            &take,
            "\"du.wav\", a recording in \"Folder\", is already open.",
        ),
    ] {
        let mut app = two();
        app.open_take_tab(first.clone());
        read_whole(&mut app);
        app.tab_pressed(tabs::TabPress::Bench(0));
        app.open_take_tab(then.clone());
        assert_eq!((app.bench_count(), app.shown_at), (2, 1));
        assert_eq!(app.bench_at(0).take_on_show(), None);
        assert_eq!(app.message.as_ref().map(|m| m.0.as_str()), Some(says));
    }
    let mut app = two();
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    app.tab_pressed(tabs::TabPress::Bench(0));
    let other = a_take("other", "Other");
    for reads in [true, false] {
        app.open_take_tab(other.clone());
        assert_eq!(app.bench.recording.batch.is_some(), reads);
        read_whole(&mut app);
        assert_eq!((app.shown_at, app.take_on_show()), (2, Some(other.clone())));
    }
    assert_eq!(app.bench_count(), 3);
}

/// An open that waited on a save, its tab no longer on show, opens nothing
/// when another tab has the take by then, and turns no tab: so too when it
/// was asked for by the folder above the take, which put each tab in
/// another's place (Vernon 412).
#[test]
fn an_open_after_a_save_leaves_a_take_another_tab_has() {
    for above in [false, true] {
        let mut app = two();
        app.station_tabs_settled();
        let take = a_take(&format!("waits-{above}"), "Waits");
        let asked = match above {
            true => take.parent().unwrap().to_path_buf(),
            false => take.clone(),
        };
        app.bench.keeping.after_save.push(Box::new(|_| {}));
        app.open_recording(&asked, true);
        let mut waiting = std::mem::take(&mut app.bench.keeping.after_save);
        let then = waiting.pop().unwrap();
        app.open_take_tab(take.clone());
        read_whole(&mut app);
        assert_eq!((app.bench_count(), app.shown_at), (3, 2));
        let stations = [0, 1].map(|i| app.bench_at(i).station);
        app.with_bench(0, then);
        assert_eq!((app.bench_count(), app.shown_at), (3, 2), "{above}");
        assert_eq!(app.take_on_show(), Some(take));
        let says = format!("\"{}\" is already open.", capture_label(&asked));
        assert_eq!(app.message, Some((says, false)));
        assert_eq!([0, 1].map(|i| app.bench_at(i).station), stations);
        assert!([0, 1]
            .iter()
            .all(|&i| app.bench_at(i).take_on_show().is_none()));
    }
}

/// The folder a take is alone in opens the take, so it goes to its tab.
#[test]
fn the_folder_above_a_take_goes_to_its_tab() {
    let mut app = two();
    let take = a_take("above", "Above");
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.open_take_tab(take.parent().unwrap().to_path_buf());
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    assert_eq!(app.bench_at(0).take_on_show(), None);
}

/// Open in Watches on a take another tab has leaves the tab it was pressed
/// on with the watch it had picked, not the one whose page was looked at:
/// its next take is that watch's.
#[test]
fn open_in_watches_leaves_the_watch_picked_on_the_tab_left() {
    let (mut app, take) = take_in_watches("picked");
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.watches_view.pick(watches_view::Picked::NOTHING);
    app.watches_view.look_at(watches_view::Picked::UNSORTED);
    app.take_action(Some(watches::TakeAction::Open(take)));
    assert_eq!(app.shown_at, 1);
    let left = &app.bench_at(0).picked;
    assert!(!left.unsorted && left.watch.is_none(), "it picked the page");
}

/// A recording outside the watches, open in a tab by Just Open It, goes to
/// that tab with no question about adding it to a watch.
#[test]
fn a_recording_a_tab_has_is_not_asked_about_again() {
    let (mut app, _) = take_in_watches("asked");
    app.tab_pressed(tabs::TabPress::Bench(0));
    let outside = a_take("asked-outside", "Outside");
    app.open_recording_as(&outside, true, true);
    read_whole(&mut app);
    app.station_tabs_settled();
    app.tab_pressed(tabs::TabPress::Bench(1));
    assert!(app.open_ask_for(&outside).is_some(), "it would be asked");
    app.open_take_tab(outside.clone());
    assert_eq!(app.shown_at, 0);
    assert_eq!(app.take_on_show(), Some(outside));
    assert!((0..app.bench_count()).all(|i| app.bench_at(i).keeping.open_ask.is_none()));
}

/// A watch, or Unsorted Takes, clicked in Watches with a take's own tab on
/// show opens its page at once and leaves the tab and its take (#3454). A
/// take opened from that page gets a tab beside it.
#[test]
fn a_click_in_watches_leaves_a_take_tab_open() {
    let (mut app, take) = take_in_watches("watch-click");
    let id = |app: &mut TimegrapherApp, name: &str| {
        let Ok(Some(l)) = &mut app.library else {
            panic!("a library")
        };
        l.add(&library::Watch::new(name)).unwrap();
        l.find(name).unwrap().watch.id.clone()
    };
    let (own, other) = (id(&mut app, "Own"), id(&mut app, "Other"));
    let Ok(Some(l)) = &mut app.library else {
        panic!("a library")
    };
    // The take on show in a tab of its own, a watch's.
    let moved = l.move_take(&take, &own).unwrap();
    app.close_bench_now(true);
    app.open_take_tab(moved.clone());
    read_whole(&mut app);
    app.watches_view.view = View::Watches;
    let still = |app: &mut TimegrapherApp, what: &str| {
        app.take_tab_settled();
        assert_eq!((app.bench_count(), app.shown_at), (2, 1), "{what}");
        assert_eq!(app.take_on_show(), Some(moved.clone()), "{what}");
        assert!(app.watches_view.view == View::Watches);
    };
    app.list_pick(other.clone());
    let page = watches_view::Picked::watch(other.clone());
    assert_eq!(app.watches_view.shown(), page, "one click shows its page");
    still(&mut app, "another watch");
    app.unsorted_clicked();
    let unsorted = watches_view::Picked::UNSORTED;
    assert_eq!(app.watches_view.shown(), unsorted);
    still(&mut app, "Unsorted Takes");
    app.list_pick(own.clone());
    assert_eq!(app.watches_view.shown(), watches_view::Picked::watch(own));
    still(&mut app, "its own watch");

    // A take opened from the other watch's page.
    let Ok(Some(l)) = &mut app.library else {
        panic!("a library")
    };
    let new = l
        .find("Other")
        .unwrap()
        .dir
        .join(library::TAKES)
        .join("New");
    std::fs::create_dir_all(new.parent().unwrap()).unwrap();
    timegrapher_core::recorder::rename_settled(&a_take("watch-click-other", "New"), &new).unwrap();
    l.scan();
    app.list_pick(other.clone());
    app.take_action(Some(watches::TakeAction::Open(new.clone())));
    read_whole(&mut app);
    app.take_tab_settled();
    assert_eq!((app.bench_count(), app.shown_at), (3, 2));
    assert_eq!(app.take_on_show(), Some(new));
    assert_eq!(app.bench_at(1).take_on_show(), Some(moved));
    assert_eq!(app.watches_view.watch_open, Some(other));
}

/// A take from outside the Watches folder stays on show in its tab as the
/// watch clicked is picked for it, to be kept there (#1966), and as
/// Unsorted Takes is clicked after it (#3454).
#[test]
fn a_take_tab_from_outside_takes_the_watch_clicked() {
    let mut app = two();
    let take = a_take("outside-click", "Outside");
    let root = take.parent().unwrap().join("Watches");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    app.use_library(Some(root));
    app.list_pick(pepsi.clone());
    app.take_tab_settled();
    assert_eq!(app.watches_view.watch_open, Some(pepsi.clone()));
    assert_eq!(app.take_on_show(), Some(take.clone()), "its tab stays");

    // Unsorted Takes then only shows its page: the take, and the watch
    // picked for it, stay.
    app.unsorted_clicked();
    app.take_tab_settled();
    assert_eq!(app.watches_view.shown(), watches_view::Picked::UNSORTED);
    assert_eq!(app.watches_view.watch_open, Some(pepsi));
    assert_eq!(app.take_on_show(), Some(take), "its tab stays");
}

/// Two takes masked and not saved, each in a tab of its own, with
/// the station's tab on show.
fn two_changed(test: &str) -> (TimegrapherApp, [PathBuf; 2]) {
    let mut app = two();
    let takes = ["a", "b"].map(|t| a_take(&format!("{test}-{t}"), t));
    for take in &takes {
        app.open_take_tab(take.clone());
        read_whole(&mut app);
        app.mask(2.0, 4.0);
    }
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.watches_view.view = View::Watches;
    (app, takes)
}

fn has_mask(take: &Path) -> bool {
    let text = std::fs::read_to_string(take.join("session.toml")).unwrap();
    text.contains("masked")
}

/// #4091: Quit asks about each tab with changes in turn, showing it. Each
/// answer is that tab's own.
#[test]
fn quit_asks_about_every_changed_take_in_turn() {
    for (first, second) in [(true, false), (false, true)] {
        let (mut app, [a, b]) = two_changed(&format!("quit-{first}"));
        let press = |save| match save {
            true => "Save",
            false => "Quit Without Saving",
        };
        assert!(!closes(&mut app));
        assert_eq!((app.shown_at, app.watches_view.view), (1, View::Bench));
        assert!(!quit_answer(&mut app, press(first)), "B isn't asked yet");
        assert_eq!(app.shown_at, 2);
        assert!(quit_answer(&mut app, press(second)), "both answered");
        assert!(closes(&mut app), "not asked again");
        eframe::App::on_exit(&mut app, None);
        assert_eq!([has_mask(&a), has_mask(&b)], [first, second]);
    }
}

/// #4091: Cancel at the second question calls the Quit off: the first tab
/// keeps its changes, and the next Quit asks about both again.
#[test]
fn cancel_at_the_second_question_forgets_the_first_answer() {
    let (mut app, _) = two_changed("quit-cancel");
    assert!(!closes(&mut app));
    assert!(!quit_answer(&mut app, "Quit Without Saving"));
    assert!(!quit_answer(&mut app, "Cancel"));
    assert_eq!((app.confirm.clone(), app.may_close), (None, false));
    for i in [1, 2] {
        assert_eq!(app.with_bench(i, |a| a.marks_unsaved()), Some(true));
    }
    // The tab last shown is shown too when Watches is over it (Walter 297),
    // and asked about again, answered before or not (Vernon 418).
    for last in ["Cancel", "Quit Without Saving"] {
        app.watches_view.view = View::Watches;
        app.show_bench(2);
        assert!(!closes(&mut app));
        assert_eq!((app.shown_at, app.watches_view.view), (2, View::Bench));
        assert!(!quit_answer(&mut app, "Quit Without Saving"), "asks again");
        let quits = quit_answer(&mut app, last);
        assert_eq!(quits, last != "Cancel", "asks again");
    }
}

/// #4091: a position painted on a take not on show is asked about at Quit.
#[test]
fn quit_asks_about_a_position_painted_on_another_tab() {
    let mut app = two();
    app.open_take_tab(a_take("quit-paint", "Painted"));
    read_whole(&mut app);
    app.bench.take.brush = Some(Position::CrownLeft);
    app.paint_position(6.0, 12.0);
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert!(!closes(&mut app));
    assert_eq!(app.shown_at, 1);
}

/// A take whose read failed, a recording in it opened in another tab since, is that tab's: a
/// beat rate set in the first reads it in no second one (#4152), nor do
/// positions another copy of the app saved (Felix 88 on #4159).
#[test]
fn a_take_not_read_is_left_to_the_tab_that_has_it_since() {
    let mut app = two();
    let take = a_take("since", "Since");
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    app.take_tab_settled();
    app.change_bph(Some(21_600));
    app.bench.recording.batch.as_mut().expect("a read").rx = std::sync::mpsc::channel().1;
    app.poll();
    app.tab_pressed(tabs::TabPress::Bench(0));
    let sound = take.join("du.wav");
    app.open_take_tab(sound.clone());
    read_whole(&mut app);
    assert_eq!((app.bench_count(), app.shown_at), (3, 2));
    app.tab_pressed(tabs::TabPress::Bench(1));
    app.change_bph(Some(28_800));
    assert!(app.bench.recording.batch.is_none(), "not read here");
    assert_eq!(app.take_on_show(), None);
    assert_eq!(app.bench_at(2).take_on_show(), Some(sound));
    let file = take.join(MANIFEST);
    let turned = std::fs::read_to_string(&file).unwrap().replace("DU", "DD");
    std::fs::write(&file, turned).unwrap();
    app.show_marks_saved_elsewhere();
    assert!(app.bench.recording.batch.is_none(), "not read here");
    app.with_bench(2, |app| {
        app.show_marks_saved_elsewhere();
        assert!(app.bench.recording.batch.is_some(), "read where it shows");
    });
}

/// Average Over, Settle, Each Position, the card's 6 | 10, and the Power
/// Reserve's and the Positions Test's positions.
type Choices = (f64, (f64, f64), bool, RunDownPositions, RunDownPositions);

fn choose(app: &mut TimegrapherApp, (average_s, (settle_s, each_s), ten, reserve, test): Choices) {
    app.set_average(average_s);
    app.set_positions_times(settle_s, each_s);
    app.set_own_ten(ten);
    app.bench.test.reserve_positions = reserve;
    app.bench.test.test_positions = test;
}

fn chosen(app: &TimegrapherApp) -> Choices {
    (
        app.bench.take.average_s,
        app.plan_timings(),
        app.own_ten(),
        app.bench.test.reserve_positions.clone(),
        app.bench.test.test_positions.clone(),
    )
}

/// The choices the app starts with once `app` has saved its settings.
fn at_the_next_start(app: &mut TimegrapherApp) -> Choices {
    let mut disk = bench_layout_tests::Kept(None);
    eframe::App::save(app, &mut disk);
    let mut next = TimegrapherApp::with_devices(Vec::new(), None);
    next.apply_settings(crate::settings::load(&disk).unwrap());
    chosen(&next)
}

/// #4492: what is chosen for the tests and the readings on one tab is
/// there at the next start, whichever tab is on show as the settings are
/// saved: a take's, or a second station's, open before or since. The last
/// set of each is the one kept, and a new tab starts with them.
#[test]
fn choices_are_kept_whichever_tab_is_on_show() {
    let stops = |ps: &[&str]| RunDownPositions::Chosen(ps.iter().map(|&p| p.into()).collect());
    let mine = (
        AVERAGES[0],
        (30.0, 90.0),
        true,
        stops(&["CL", "DU"]),
        stops(&["CB", "10H30"]),
    );
    let mut app = two();
    app.station_tabs_settled();
    choose(&mut app, mine.clone());
    app.open_take_tab(a_take("choices", "Choices"));
    read_whole(&mut app);
    assert_eq!(chosen(&app), mine, "a new tab");
    assert_eq!(at_the_next_start(&mut app), mine, "a take's tab");
    app.tab_pressed(tabs::TabPress::Bench(1));
    assert_eq!(app.shown_station(), Some(1));
    assert_eq!(at_the_next_start(&mut app), mine, "a second station");
    // Its own are still those of the launch; a tab opened from it has
    // the last set.
    assert_ne!(chosen(&app), mine);
    app.open_take_tab(a_take("choices-more", "More"));
    read_whole(&mut app);
    assert_eq!(chosen(&app), mine, "a new tab from a second station");
    app.close_bench_now(true);
    app.tab_pressed(tabs::TabPress::Bench(1));

    // Two set there, and the first station's others stay.
    app.set_positions_times(45.0, chosen(&app).1 .1);
    app.bench.test.test_positions = stops(&["DU", "DD"]);
    let (average_s, _, ten, reserve, _) = mine;
    let both = (average_s, (45.0, 90.0), ten, reserve, stops(&["DU", "DD"]));
    assert_eq!(at_the_next_start(&mut app), both);
    app.tab_pressed(tabs::TabPress::Bench(0));
    assert_eq!(at_the_next_start(&mut app), both, "back on the first");
    // One more set here, the take's tab shown and closed.
    app.set_average(AVERAGES[1]);
    let last = (AVERAGES[1], both.1, both.2, both.3, both.4);
    app.tab_pressed(tabs::TabPress::Bench(2));
    app.close_bench_now(true);
    assert_eq!(app.bench_count(), 2);
    assert_eq!(at_the_next_start(&mut app), last, "a take's tab closed");
}

/// #4492: a list picked on one station and then put back to what it was
/// there is the last set, over another station's.
#[test]
fn a_choice_put_back_is_the_one_kept() {
    let mut app = two();
    app.station_tabs_settled();
    let two_dials = RunDownPositions::Chosen(vec!["DU".into(), "DD".into()]);
    app.bench.test.test_positions = two_dials.clone();
    app.tab_pressed(tabs::TabPress::Bench(1));
    assert_eq!(at_the_next_start(&mut app).4, two_dials);
    for p in [two_dials, RunDownPositions::CycleSix] {
        app.bench.test.test_positions = p;
        super::keep_tests::one_window_frame(&mut app);
    }
    assert_eq!(at_the_next_start(&mut app).4, RunDownPositions::CycleSix);
}

/// However a take is opened, it opens in a tab of its own and the station
/// on show goes on listening, its sound untouched and nothing asked (#4685).
#[test]
fn a_take_opened_leaves_the_station_listening() {
    for (n, open) in OPENS.iter().enumerate() {
        let mut app = two();
        app.station_tabs_settled();
        let take = a_take(&format!("beside-{n}"), "Beside");
        let _tx = super::tests::queued_capture(&mut app, &take.parent().unwrap().join("mic"));
        open(&mut app, take.clone());
        assert_eq!((app.bench_count(), app.shown_at), (3, 2), "way {n}");
        assert!(app.bench.take_only && app.confirm.is_none(), "way {n}");
        read_whole(&mut app);
        assert_eq!(app.take_on_show(), Some(take), "way {n}");
        assert!(app.bench_at(0).running(), "way {n}: it stopped");
        assert_eq!(app.bench_at(0).take_on_show(), None, "way {n}");
    }
}

/// With two stations kept, a take given on the command line opens after both
/// (Vernon 425 on #4704).
#[test]
fn a_take_on_the_command_line_opens_after_every_station() {
    let set = two().settings();
    let app = TimegrapherApp::new(Some(a_take("launch-two", "Launch")), Some(set));
    assert_eq!((app.bench_count(), app.shown_at), (3, 2));
    assert!(app.bench.take_only);
}

/// A take given on the command line opens in a tab of its own, after the
/// stations' (#4685); one that can't be read says so and leaves the first
/// station's tab on show, not listening.
#[test]
fn a_take_on_the_command_line_opens_in_a_tab_of_its_own() {
    let take = a_take("launch", "Launch");
    let set_up = Settings {
        mic_set_up: true,
        ..Settings::default()
    };
    let mut app = TimegrapherApp::new(Some(take.clone()), Some(set_up.clone()));
    read_whole(&mut app);
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    assert!(app.bench.take_only);
    assert_eq!(app.take_on_show(), Some(take.clone()));
    assert_eq!(app.bench_at(0).take_on_show(), None);
    assert!(!app.setup_sheet && !app.bench_at(0).recording.listen_pending);
    drop(app);
    let gone = take.join("gone");
    let app = TimegrapherApp::new(Some(gone), Some(set_up));
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
    assert!(app.message.as_ref().is_some_and(|m| m.1), "said");
    assert!(!app.bench.recording.listen_pending);
}

/// A take whose tab couldn't read it again is read there when it is opened
/// again, not in a second tab beside it (#4685).
#[test]
fn a_take_whose_read_failed_is_opened_again_in_its_tab() {
    let mut app = two();
    app.station_tabs_settled();
    let take = a_take("opened-again", "Again");
    app.open_take_tab(take.clone());
    read_whole(&mut app);
    app.take_tab_settled();
    app.change_bph(Some(21_600));
    app.bench.recording.batch.as_mut().expect("a read").rx = std::sync::mpsc::channel().1;
    app.poll();
    assert_eq!(app.bench.take_not_read(), Some(take.clone()));
    app.tab_pressed(tabs::TabPress::Bench(0));
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    assert_eq!((app.bench_count(), app.shown_at), (3, 2));
    read_whole(&mut app);
    assert_eq!(app.take_on_show(), Some(take));
}

/// A take dropped on the window opens in a tab of its own; while a question
/// is open the drop does nothing, and the question stays (#4685).
#[test]
fn a_drop_while_a_question_is_open_does_nothing() {
    let mut app = two();
    let ctx = themed();
    let drop = |app: &mut TimegrapherApp, take: Option<PathBuf>| {
        let file = |path| egui::DroppedFile {
            path: Some(path),
            ..Default::default()
        };
        let input = egui::RawInput {
            dropped_files: take.into_iter().map(file).collect(),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            app.open_dropped(ctx);
            app.take_tab_settled();
            app.confirm_dialog(ctx);
            app.settings_unread_dialog(ctx);
        });
    };
    // Masks not saved, and × pressed.
    app.bench.take.opened_masks = Some(Vec::new());
    app.bench.take.masked = vec![(1.0, 2.0)];
    app.confirm = Some(Confirm::CloseBench);
    drop(&mut app, None);
    drop(&mut app, Some(a_take("drop-asked", "Asked")));
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
    assert_eq!(app.confirm, Some(Confirm::CloseBench));
    // Another sheet, that asks nothing of the take.
    app.confirm = None;
    app.settings_unread = Some("unread".into());
    drop(&mut app, None);
    drop(&mut app, Some(a_take("drop-sheet", "Sheet")));
    assert_eq!(app.bench_count(), 1);
    app.settings_unread = None;
    drop(&mut app, None);
    drop(&mut app, Some(a_take("drop", "Dropped")));
    assert_eq!((app.bench_count(), app.shown_at), (2, 1));
    assert_eq!(app.tab_name(1), "Dropped");
}

/// Keep Analysis Only at work on `take`, never done.
fn keep_held(take: &Path) -> Option<(PathBuf, String, AnalysisSave)> {
    let job = AnalysisSave {
        rx: std::sync::mpsc::channel().1,
        progress: Default::default(),
        cancel: Default::default(),
        total_s: 20.0,
    };
    Some((take.to_path_buf(), String::new(), job))
}

/// The watch's side of Watches, drawn once with `events`.
fn watch_side_frame(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let screen = egui::Vec2::new(1000.0, 800.0);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen)),
        events,
        ..Default::default()
    };
    ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.watch_side(ui));
    })
}

/// Watches shows a take's sound being removed, with Cancel, whichever tab
/// is on show, and doesn't open the take (#4723): so too with another
/// watch's take at work on the tab on show. Cancel ends that take's alone.
#[test]
fn watches_shows_a_keep_started_on_another_tab() {
    for other in [false, true] {
        let (mut app, take) = take_in_watches(&format!("keep-bar-{other}"));
        app.hidden[0].keeping.take_keep = keep_held(&take);
        app.bench.keeping.take_keep = keep_held(Path::new("elsewhere")).filter(|_| other);
        app.unsorted_clicked();
        app.take_action(Some(watches::TakeAction::Pick(take.clone())));
        let ctx = themed();
        let mut frame = |events| watch_side_frame(&mut app, &ctx, events);
        frame(vec![]);
        let shown = frame(vec![]);
        assert!(painted_text(&shown).contains("Keeping its analysis"));
        frame(click_text(&shown, "Open"));
        let shown = frame(vec![]);
        frame(click_text(&shown, "Cancel"));
        let after = painted_text(&frame(vec![]));
        assert!(!after.contains("Keeping its analysis"), "{after}");
        assert_eq!((app.bench_count(), app.shown_at), (2, 1));
        assert_eq!(app.watches_view.view, View::Bench, "Open did nothing");
        assert!(app.hidden[0].keeping.take_keep.is_none());
        assert_eq!(app.bench.keeping.take_keep.is_some(), other);
        let _ = std::fs::remove_dir_all(take.ancestors().nth(3).unwrap());
    }
}

/// Keep Analysis Only… is grey while another watch's take is at work, on
/// the tab on show or on another (#4723, Vernon 421).
#[test]
fn a_keep_of_another_watch_greys_keep_analysis_only() {
    for at in [None, Some(0), Some(1)] {
        let (mut app, take) = take_in_watches(&format!("keep-elsewhere-{at:?}"));
        let toml = "bph = 28800\n\n[[recording]]\nfile = '.'\n";
        std::fs::write(take.join("session.toml"), toml).unwrap();
        app.scan_library();
        if let Some(i) = at {
            let keep = keep_held(Path::new("elsewhere"));
            app.with_bench(i, |a| a.bench.keeping.take_keep = keep);
        }
        app.unsorted_clicked();
        app.take_action(Some(watches::TakeAction::Pick(take.clone())));
        let ctx = themed();
        let mut frame = |events| watch_side_frame(&mut app, &ctx, events);
        frame(vec![]);
        let shown = frame(vec![]);
        assert!(!painted_text(&shown).contains("Keeping its analysis"));
        frame(click_text(&shown, "…"));
        frame(vec![]);
        let menu = frame(vec![]);
        frame(click_text(&menu, "Keep Analysis Only…"));
        let asked = app.watches_view.take_ask.is_some();
        assert_eq!(asked, at.is_none(), "{at:?}: {:?}", app.message);
        let _ = std::fs::remove_dir_all(take.ancestors().nth(3).unwrap());
    }
}

/// × on the tab Keep Analysis Only was started from doesn't end it: it goes
/// on from another tab, the window drawing on by itself, until the take's
/// sound is gone (#4723).
#[test]
fn a_keep_goes_on_once_its_tab_is_closed() {
    let (mut app, other) = take_in_watches("keep-closed");
    let take = other.with_file_name("Kept");
    timegrapher_core::recorder::rename_settled(&a_take("keep-closed-take", "Kept"), &take).unwrap();
    let toml = "bph = 28800\n\n[[recording]]\nfile = '.'\n";
    std::fs::write(take.join("session.toml"), toml).unwrap();
    app.scan_library();
    app.start_take_keep(take.clone());
    app.close_tab(1);
    assert_eq!((app.bench_count(), app.shown_at), (1, 0));
    app.station_tabs_settled();
    app.show_bench(1);
    let began = Instant::now();
    while app.benches().any(|b| b.keeping.take_keep.is_some()) {
        assert!(app.repaint_every().is_some(), "drawn on by itself");
        assert!(began.elapsed().as_secs() < 120, "still at work");
        app.tend_hidden_benches();
        std::thread::sleep(Duration::from_millis(20));
    }
    let said = app.message.clone().unwrap().0;
    assert!(
        said.starts_with("Removed the sound from \"Kept\""),
        "{said}"
    );
    assert!(!take.join("du.wav").exists());
    let _ = std::fs::remove_dir_all(other.ancestors().nth(3).unwrap());
}

/// It goes on from a tab with no such work of its own, not only the one
/// then on show; with none, the status bar says that it stopped (#4723).
#[test]
fn a_keep_whose_tab_closes_never_takes_anothers_place() {
    for free in [true, false] {
        let mut app = two();
        app.station_tabs_settled();
        app.open_take_tab(a_take(&format!("keep-full-{free}"), "Beside"));
        read_whole(&mut app);
        app.message = None;
        for (i, take) in ["one", "two", "three"].into_iter().enumerate() {
            let keep = keep_held(Path::new(take)).filter(|_| i > 0 || !free);
            app.with_bench(i, |a| a.bench.keeping.take_keep = keep);
        }
        app.close_tab(2);
        let kept: Vec<_> = (0..app.bench_count())
            .map(|i| {
                app.bench_at(i)
                    .keeping
                    .take_keep
                    .as_ref()
                    .unwrap()
                    .0
                    .clone()
            })
            .collect();
        let first = if free { "three" } else { "one" };
        assert_eq!(kept, [Path::new(first), Path::new("two")]);
        let said = app.message.take().map(|m| m.0);
        let stopped = "\"three\" keeps its sound: Keep Analysis Only stopped as its tab closed.";
        assert_eq!(said.as_deref(), (!free).then_some(stopped));
    }
}
