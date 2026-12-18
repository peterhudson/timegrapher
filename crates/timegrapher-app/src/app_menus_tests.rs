//! The window's menus: what each one lists, each item's shortcut and
//! name, and what running an item does.

use super::*;
use crate::app::tests::{
    append_save_test_second, painted_text, save_failure_fixture, screen, synthetic, themed,
};

#[test]
fn help_shows_the_check_and_its_result_even_during_a_startup_check() {
    use timegrapher_core::update::{compare, Release};

    let release = |version: &str| Release {
        version: version.into(),
        url: "https://example.org/release".into(),
        published_at: None,
        notes: String::new(),
    };
    for (reply, expected, action) in [
        (
            Ok(compare("1.0.0", release("1.0.0"))),
            "Open Timegrapher 1.0.0 is up to date",
            "Close",
        ),
        (
            Ok(compare("1.0.0", release("1.0.1"))),
            "Open Timegrapher 1.0.1 is available",
            "Download",
        ),
        (
            Err("offline".into()),
            "Couldn't check for updates: offline",
            "Close",
        ),
    ] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.updates.notice = Some(release("1.0.1"));
        let ctx = themed();
        let tx = app.updates.pending_for_test();
        let mut frame =
            |events| ctx.run(egui::RawInput { events, ..screen() }, |ctx| app.panels(ctx));
        frame(vec![]);
        let bar = frame(vec![]);
        assert!(!painted_text(&bar).contains("Checking for Updates…"));
        frame(click_text(&bar, "Help"));
        frame(vec![]);
        let menu = frame(vec![]);
        frame(click_text(&menu, "Check for Updates…"));
        frame(vec![]);
        assert!(painted_text(&frame(vec![])).contains("Checking for Updates…"));
        tx.send(reply).unwrap();
        frame(vec![]);
        let result = frame(vec![]);
        assert!(painted_text(&result).contains(expected));
        assert!(ctx.memory(|m| m.top_modal_layer().is_some()));
        let out = frame(click_text(&result, action));
        let opened_release = out.platform_output.commands.iter().any(|cmd| {
            matches!(cmd, egui::OutputCommand::OpenUrl(page) if page.url == "https://example.org/release")
        });
        assert_eq!(opened_release, action == "Download");
        frame(vec![]);
        assert!(!painted_text(&frame(vec![])).contains(expected));
        assert_eq!(app.updates.notice.is_some(), expected.contains("offline"));
    }
}

/// Click the painted label, so the test uses the menu's actual hit target.
fn click_text(out: &egui::FullOutput, label: &str) -> Vec<egui::Event> {
    let pos = out
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing {label}"));
    let button = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![egui::Event::PointerMoved(pos), button(true), button(false)]
}

/// Draw `menu` on its own in one frame, as its drop-down shows it, and
/// give back the text painted.
fn drawn(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    menu: fn(&mut TimegrapherApp, &mut egui::Ui),
) -> String {
    let out = ctx.run(screen(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| menu(app, ui));
    });
    painted_text(&out)
}

/// Each item with a shortcut has its own, on the platform's command key;
/// only Save As adds Shift, so Save's key is not Save As's. Nothing else
/// has one.
#[test]
fn each_shortcut_is_one_command_key_of_its_own() {
    let keys: Vec<_> = MenuCommand::WITH_KEYS
        .iter()
        .map(|&c| menu_shortcut(c).unwrap_or_else(|| panic!("{c:?} has no shortcut")))
        .collect();
    for (i, k) in keys.iter().enumerate() {
        assert!(k.modifiers.command, "{k:?}");
        assert!(!keys[..i].contains(k), "{k:?} twice");
    }
    let save = menu_shortcut(MenuCommand::Save).unwrap();
    let save_as = menu_shortcut(MenuCommand::SaveAs).unwrap();
    assert_eq!(
        (save.logical_key, save_as.logical_key),
        (egui::Key::S, egui::Key::S)
    );
    assert!(!save.modifiers.shift && save_as.modifiers.shift);
    assert_eq!(
        menu_shortcut(MenuCommand::Settings).unwrap().logical_key,
        egui::Key::Comma
    );
    for c in [
        MenuCommand::OpenFolder,
        MenuCommand::SaveAnalysisOnly,
        MenuCommand::NewSession,
        MenuCommand::RemoveMasks,
        MenuCommand::Readings,
        MenuCommand::CompactReadings,
        MenuCommand::Pane(Pane::Scope),
        MenuCommand::ResetPanes,
        MenuCommand::NewWatch,
        MenuCommand::FindInWatches,
        MenuCommand::UserGuide,
        MenuCommand::CheckForUpdates,
        MenuCommand::ReportProblem,
    ] {
        assert_eq!(menu_shortcut(c), None, "{c:?}");
    }
}

/// The File, Edit, Watches and Help menus list their items, each with
/// its shortcut; before anything is heard Save is "Save…", and Check for
/// Updates is not yet checking.
#[test]
fn the_menus_list_their_items_and_shortcuts() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let key = |c| ctx.format_shortcut(&menu_shortcut(c).unwrap());
    let file = drawn(&mut app, &ctx, TimegrapherApp::file_menu);
    for item in [
        "Open Recording…",
        "Open Folder…",
        "Save…",
        "Save As…",
        "Save Analysis Only…",
        "New Session",
        "Quit",
    ] {
        assert!(file.lines().any(|l| l == item), "{item} not in {file}");
    }
    for c in [
        MenuCommand::OpenRecording,
        MenuCommand::Save,
        MenuCommand::SaveAs,
        MenuCommand::Quit,
    ] {
        assert!(file.contains(&key(c)), "{c:?}'s key not in {file}");
    }
    let edit = drawn(&mut app, &ctx, TimegrapherApp::edit_menu);
    assert!(edit.contains("Remove All Masks…"), "{edit}");
    assert!(edit.contains("Settings…"), "{edit}");
    assert!(edit.contains(&key(MenuCommand::Settings)), "{edit}");
    let watches = drawn(&mut app, &ctx, TimegrapherApp::watches_menu);
    assert!(watches.contains("New Watch…"), "{watches}");
    assert!(watches.contains("Find in Watches…"), "{watches}");
    let help = drawn(&mut app, &ctx, TimegrapherApp::help_menu);
    assert!(help.contains("User Guide"), "{help}");
    assert!(help.contains("Check for Updates…"), "{help}");
    assert!(help.contains("Report a Problem…"), "{help}");
    assert!(!help.contains("Checking"), "{help}");
    assert_eq!(
        app.menu_name(MenuCommand::CheckForUpdates),
        Some("Check for Updates…")
    );
    assert_eq!(app.menu_name(MenuCommand::Quit), None);
}

/// The View menu has both views, the readings' two items, a box for
/// every pane in the icon bar's order and Reset Panes; the Analysis
/// panes are in a menu of their own.
#[test]
fn the_view_menu_has_both_views_and_every_pane() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let view = drawn(&mut app, &ctx, TimegrapherApp::view_menu);
    let lines: Vec<&str> = view.lines().collect();
    let at = |name: &str| {
        lines
            .iter()
            .position(|l| *l == name)
            .unwrap_or_else(|| panic!("{name} not in {view}"))
    };
    let order: Vec<usize> = ["Bench", "Watches", "Readings", "Compact Readings"]
        .into_iter()
        .chain(Pane::CORE.iter().map(|p| p.title()))
        .chain([Pane::Stand.title(), "Analysis"])
        .chain(Pane::TESTS.iter().map(|p| p.title()))
        .chain(["Reset Panes"])
        .map(at)
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{view}");
    for c in [
        MenuCommand::View(View::Bench),
        MenuCommand::View(View::Watches),
    ] {
        let k = ctx.format_shortcut(&menu_shortcut(c).unwrap());
        assert!(view.contains(&k), "{k} not in {view}");
    }
    // The Analysis panes wait in their own menu, closed.
    assert!(!lines.contains(&Pane::ANALYSIS[0].title()), "{view}");
}

/// A view's item picks it and is ticked while it shows; Find in Watches
/// goes to Watches with the search ready to type in; New Watch… opens
/// the form.
#[test]
fn the_view_and_watches_items_go_where_they_say() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    assert!(app.menu_checked(MenuCommand::View(View::Bench)));
    app.run_menu_command(&ctx, MenuCommand::View(View::Watches));
    assert_eq!(app.watches_view.view, View::Watches);
    assert!(app.menu_checked(MenuCommand::View(View::Watches)));
    assert!(!app.menu_checked(MenuCommand::View(View::Bench)));
    app.run_menu_command(&ctx, MenuCommand::View(View::Bench));
    assert_eq!(app.watches_view.view, View::Bench);
    assert!(!app.watches_view.watch_search_focus);
    app.run_menu_command(&ctx, MenuCommand::FindInWatches);
    assert_eq!(app.watches_view.view, View::Watches);
    assert!(app.watches_view.watch_search_focus);
    assert!(app.watches_view.watch_form.is_none());
    app.run_menu_command(&ctx, MenuCommand::NewWatch);
    assert!(app.watches_view.watch_form.is_some());
}

/// A pane's item shows a hidden pane and hides a shown one, its tick
/// following; Reset Panes puts back the readings and the panes the app
/// starts with. Both are the Bench's, dimmed in Watches.
#[test]
fn a_panes_item_toggles_it_and_reset_panes_puts_them_back() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let charts = MenuCommand::Pane(Pane::Charts);
    let strip = MenuCommand::Pane(Pane::Strip);
    assert!(!app.menu_checked(charts));
    assert!(app.menu_checked(strip));
    app.run_menu_command(&ctx, charts);
    assert!(app.menu_checked(charts));
    app.run_menu_command(&ctx, strip);
    assert!(!app.menu_checked(strip));
    app.run_menu_command(&ctx, MenuCommand::Readings);
    assert!(!app.bench.panes_view.show_readings);
    app.watches_view.view = View::Watches;
    assert!(!app.menu_enabled(MenuCommand::ResetPanes));
    assert!(!app.menu_enabled(charts));
    app.run_menu_command(&ctx, MenuCommand::ResetPanes);
    assert!(!app.menu_checked(strip), "Reset Panes ran in Watches");
    app.watches_view.view = View::Bench;
    app.run_menu_command(&ctx, MenuCommand::ResetPanes);
    assert!(app.bench.panes_view.show_readings);
    assert!(app.menu_checked(strip));
    assert!(!app.menu_checked(charts));
}

/// New Session is dimmed before anything is heard and does nothing.
#[test]
fn new_session_is_dimmed_before_anything_is_heard() {
    let ctx = themed();
    let mut fresh = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(!fresh.menu_enabled(MenuCommand::NewSession));
    fresh.run_menu_command(&ctx, MenuCommand::NewSession);
    assert_eq!(fresh.confirm, None);
}

/// A take with nothing to save is cleared at once, nothing asked.
#[test]
fn new_session_clears_a_take_with_nothing_to_save() {
    let ctx = themed();
    let mut app = synthetic(30.0, 5.0);
    assert!(!app.needs_save_confirmation());
    assert!(app.menu_enabled(MenuCommand::NewSession));
    app.run_menu_command(&ctx, MenuCommand::NewSession);
    assert_eq!(app.confirm, None);
    assert!(
        app.bench.recording.live.is_none(),
        "the take is still shown"
    );
}

/// A take with sound not yet saved is kept, and New Session asks first.
#[test]
fn new_session_asks_before_clearing_unsaved_sound() {
    let ctx = themed();
    let (mut app, base) = save_failure_fixture("menu-new-session");
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    for second in 2..=8 {
        append_save_test_second(&mut app, second);
    }
    assert!(app.needs_save_confirmation());
    app.run_menu_command(&ctx, MenuCommand::NewSession);
    assert_eq!(app.confirm, Some(Confirm::NewSession));
    assert!(
        app.bench.recording.live.is_some(),
        "the take was cleared before asking"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Report a Problem… opens its window over the app.
#[test]
fn report_a_problem_opens_its_window() {
    let mut app = synthetic(10.0, 5.0);
    let ctx = themed();
    // A window's first frame only sizes it: the second paints it.
    let shown = |app: &mut TimegrapherApp| {
        let mut out = None;
        for _ in 0..2 {
            out = Some(ctx.run(screen(), |ctx| {
                app.report.ui(ctx);
            }));
        }
        painted_text(&out.unwrap()).contains("Report a Problem")
    };
    assert!(!shown(&mut app));
    app.run_menu_command(&ctx, MenuCommand::ReportProblem);
    assert!(shown(&mut app));
}

/// Help > User Guide opens the manual in the browser: a test build has
/// no installed copy beside it, so it opens the copy on GitHub.
#[test]
fn user_guide_opens_the_manual() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let ctx = themed();
    let out = ctx.run(screen(), |ctx| {
        app.run_menu_command(ctx, MenuCommand::UserGuide);
    });
    let urls: Vec<String> = out
        .platform_output
        .commands
        .iter()
        .filter_map(|c| match c {
            egui::OutputCommand::OpenUrl(u) => Some(u.url.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(urls, [crate::guide::online()]);
}

/// A recording opened from disk is not saved from File, so a dimmed
/// Save, Save As and Save Analysis Only never say to listen first or to
/// save first: from outside the library they name the Listen card's Save,
/// which keeps it in a watch, and from inside it they say it stays where
/// it is (#2385).
#[test]
fn a_dimmed_save_names_how_an_opened_recording_is_kept() {
    let base = std::env::temp_dir().join(format!("tg-app-opened-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    drop(lib);
    let outside = base.join("outside").join("bench.flac");
    std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
    std::fs::write(&outside, b"").unwrap();
    let inside = root.join("bench.flac");
    std::fs::write(&inside, b"").unwrap();

    let mut app = synthetic(5.0, 0.0);
    app.use_library(Some(root.clone()));
    let nothing = "Nothing to save yet: listen to a watch first";
    assert_eq!(app.nothing_to_save_hint(), nothing);
    assert_eq!(app.save_as_off_hint(), "Save once first; Save… asks where");

    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = outside.display().to_string();
    assert!(app.addable_take().is_some());
    assert_eq!(app.nothing_to_save_hint(), OPENED_KEEP_HINT);
    assert_eq!(app.save_as_off_hint(), OPENED_KEEP_HINT);

    app.bench.keeping.opened_path = inside.display().to_string();
    assert!(app.addable_take().is_none());
    assert_eq!(app.nothing_to_save_hint(), OPENED_STAYS_HINT);
    assert_eq!(app.save_as_off_hint(), OPENED_STAYS_HINT);

    for hint in [OPENED_KEEP_HINT, OPENED_STAYS_HINT] {
        assert!(
            !hint.contains("listen") && !hint.contains("first"),
            "{hint}"
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}
