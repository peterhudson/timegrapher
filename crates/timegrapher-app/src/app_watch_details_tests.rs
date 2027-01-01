//! A watch's fields and notes, typed on its page, and the list of fields
//! in Settings › General (#4833): through the app's own window.

use super::tests::{painted_text, themed};
use super::typed_fields_tests::Window;
use super::*;
use crate::settings_window::Tab;
use library::{Library, Watch};

/// A library in a folder of its own with the watches Alpha, whose Customer
/// is "Ada", and Bravo, which has none.
fn two_watches(tag: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("otg-details-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut lib = Library::create(&base).unwrap();
    let mut a = Watch::new("Alpha");
    a.fill_field("Customer", "", "Ada").unwrap();
    lib.add(&a).unwrap();
    lib.add(&Watch::new("Bravo")).unwrap();
    base
}

/// The Watches view of the library at `base`, on Alpha.
fn on_alpha(base: &Path) -> Window {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(base.to_path_buf()));
    app.watches_view.view = View::Watches;
    let id = watch(&app, "Alpha").id;
    app.pick_watch(&id);
    let mut w = Window::new(app);
    w.wide = 1500.0;
    w.settle();
    assert!(w.app.watches_view.details_beside, "room for all three");
    assert_eq!(w.shows(CUSTOMER), "Ada");
    w
}

fn watch(app: &TimegrapherApp, name: &str) -> Watch {
    let Ok(Some(l)) = &app.library else {
        panic!("no library")
    };
    let found = l.watches.iter().find(|e| e.watch.name == name);
    found.unwrap().watch.clone()
}

/// What the files at `base` have for `field` on `name`.
fn kept(base: &Path, name: &str, field: &str) -> Vec<String> {
    let lib = Library::read(base).unwrap();
    let found = lib.watches.iter().find(|e| e.watch.name == name);
    let w = &found.unwrap().watch;
    w.field_values(field).map(String::from).collect()
}

/// The boxes of the page, down it: the toolbar's search is above them.
const CUSTOMER: usize = 1;
const JOB: usize = 2;
const NOTES: usize = 4;

/// Whatever way its box is left, what was typed is in the file of the
/// watch it was typed on, and on no other.
#[test]
fn what_is_typed_on_a_watch_is_its_own_however_the_box_is_left() {
    type Leave = fn(&mut Window);
    let ways: [(&str, Leave); 6] = [
        ("Return", |w| w.key(egui::Key::Enter, egui::Modifiers::NONE)),
        ("Tab", |w| w.key(egui::Key::Tab, egui::Modifiers::NONE)),
        ("another watch", |w| w.click_words("Bravo")),
        ("another tab", |w| {
            let bench = w.app.tab_name(0);
            w.click_tab(&bench);
        }),
        ("another view, by the app", |w| {
            w.app.watches_view.view = View::Bench;
            w.settle();
        }),
        ("closing the app", |w| {
            eframe::App::on_exit(&mut w.app, None)
        }),
    ];
    for (how, leave) in ways {
        for tap in [false, true] {
            let base = two_watches("left");
            let mut w = on_alpha(&base);
            w.tap = tap;
            w.type_in(CUSTOMER, "R. Hughes");
            assert_eq!(kept(&base, "Alpha", "Customer"), ["Ada"], "{how}: typing");
            leave(&mut w);
            assert_eq!(kept(&base, "Alpha", "Customer"), ["R. Hughes"], "{how}");
            assert!(kept(&base, "Bravo", "Customer").is_empty(), "{how}");
            drop(w);
            let _ = std::fs::remove_dir_all(base);
        }
    }
}

/// Notes keep their lines: Return is one more. Emptied, they go.
#[test]
fn notes_typed_on_a_watch_are_kept_and_emptied() {
    let base = two_watches("notes");
    let mut w = on_alpha(&base);
    w.type_in(NOTES, "Oiled.");
    w.key(egui::Key::Enter, egui::Modifiers::NONE);
    w.frame(vec![egui::Event::Text("Timed.".into())]);
    w.click_field(JOB);
    let notes = |w: &Window| watch(&w.app, "Alpha").notes;
    assert_eq!(notes(&w).as_deref(), Some("Oiled.\nTimed."));
    w.type_in(NOTES, " ");
    w.click_field(JOB);
    assert_eq!(notes(&w), None);
    let _ = std::fs::remove_dir_all(base);
}

/// Words that can't be written stay in their box, the status bar saying
/// why, and are written once they can be.
#[test]
fn words_that_cant_be_written_stay_in_their_box() {
    let base = two_watches("failed");
    let mut w = on_alpha(&base);
    let Ok(Some(l)) = &w.app.library else {
        panic!("no library")
    };
    let e = l.watches.iter().find(|e| e.watch.name == "Alpha");
    let (dir, away) = (e.unwrap().dir.clone(), base.with_extension("away"));
    let _ = std::fs::remove_dir_all(&away);
    std::fs::rename(&dir, &away).unwrap();
    w.type_in(CUSTOMER, "R. Hughes");
    w.click_field(JOB);
    let (said, bad) = w.app.message.clone().unwrap();
    assert!(
        said.starts_with("Couldn't save the watch's details: "),
        "{said}"
    );
    assert!(bad);
    assert_eq!(w.shows(CUSTOMER), "R. Hughes");
    // Said once, not at every frame.
    w.app.message = None;
    w.settle();
    assert_eq!(w.app.message, None);
    std::fs::rename(&away, &dir).unwrap();
    w.click_field(CUSTOMER);
    w.click_field(JOB);
    assert_eq!(kept(&base, "Alpha", "Customer"), ["R. Hughes"]);
    let _ = std::fs::remove_dir_all(base);
}

/// A watch an earlier version gave one field twice, and a value with no
/// name, has a box for each, written alone. The search finds them all; a
/// removed field's it doesn't.
#[test]
fn an_earlier_versions_values_each_have_a_box() {
    let base = two_watches("earlier");
    let mut lib = Library::open(&base).unwrap();
    let mut w = lib.watches[0].watch.clone();
    for (label, value) in [("customer", "Grace"), ("", "Loose")] {
        w.fields.push(library::Field {
            label: label.into(),
            kind: library::FieldKind::Text,
            value: value.into(),
        });
    }
    lib.update(&w).unwrap();
    let found = |lib: &Library, words| watches::shown(lib, words, watches::Sort::Name).len();
    assert_eq!(["ada", "grace", "loose"].map(|t| found(&lib, t)), [1; 3]);
    lib.remove_field("Customer").unwrap();
    assert_eq!(["ada", "grace", "loose"].map(|t| found(&lib, t)), [0, 0, 1]);
    lib.add_field("Customer").unwrap();
    drop(lib);
    // Customer is last of the list now: the search, two fields, then it.
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(base.clone()));
    app.watches_view.view = View::Watches;
    let id = watch(&app, "Alpha").id;
    app.pick_watch(&id);
    let mut w = Window::new(app);
    w.wide = 1500.0;
    w.settle();
    assert_eq!([3, 4, 5].map(|i| w.shows(i)), ["Ada", "Grace", "Loose"]);
    assert!(painted_text(&w.frame(Vec::new())).contains("No Name"));
    w.app.watches_view.watch_search = "loose".into();
    assert!(painted_text(&w.frame(Vec::new())).contains("No Name: Loose"));
    w.app.watches_view.watch_search.clear();
    w.type_in(4, "Hopper");
    w.click_field(1);
    assert_eq!(kept(&base, "Alpha", "Customer"), ["Ada", "Hopper"]);
    w.type_in(5, " ");
    w.click_field(1);
    assert!(kept(&base, "Alpha", "").is_empty());
    let _ = std::fs::remove_dir_all(base);
}

/// A watch the search finds by a field alone shows that field under its
/// name in the list, in place of its calibre.
#[test]
fn a_row_shows_the_field_it_was_found_by() {
    let base = two_watches("found");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(base.clone()));
    app.watches_view.watch_search = "ada".into();
    let ctx = themed();
    let words = painted_text(&drawn(&mut app, &ctx, 1000.0));
    assert!(words.contains("Customer: Ada"), "{words}");
    app.watches_view.watch_search = "alpha".into();
    let words = painted_text(&drawn(&mut app, &ctx, 1000.0));
    assert!(!words.contains("Customer: Ada"), "{words}");
    let _ = std::fs::remove_dir_all(base);
}

/// Words that couldn't be written while the folder was away are, with no
/// one going back to their box: once other words are written, or as the
/// app ends. Until then they show in their box, also once a field above it
/// is removed.
#[test]
fn words_that_couldnt_be_written_are_tried_again() {
    type Then = fn(&mut Window);
    let ways: [(&str, Then); 2] = [
        ("other words written", |w| {
            w.type_in(CUSTOMER, "Bea");
            w.click_field(NOTES - 1);
            w.settle();
        }),
        ("closing the app", |w| {
            eframe::App::on_exit(&mut w.app, None)
        }),
    ];
    for (how, then) in ways {
        let base = two_watches("again");
        let mut w = on_alpha(&base);
        let dir = {
            let Ok(Some(l)) = &w.app.library else {
                panic!("no library")
            };
            let e = l.watches.iter().find(|e| e.watch.name == "Alpha");
            e.unwrap().dir.clone()
        };
        let away = base.with_extension("away");
        let _ = std::fs::remove_dir_all(&away);
        std::fs::rename(&dir, &away).unwrap();
        w.type_in(JOB + 1, "S-1");
        w.click_field(CUSTOMER);
        std::fs::rename(&away, &dir).unwrap();
        w.settle();
        assert!(kept(&base, "Alpha", "Serial Number").is_empty(), "{how}");
        if let Ok(Some(l)) = &mut w.app.library {
            l.remove_field("Job Number").unwrap();
        }
        w.settle();
        assert_eq!(w.shows(JOB), "S-1", "{how}: its box, one up");
        let page = watches_view::Picked::watch(watch(&w.app, "Alpha").id);
        w.app.watches_view.side = Some((page, watches_view::Side::Details));
        w.wide = 1000.0;
        w.settle();
        assert!(!w.app.watches_view.details_beside);
        assert_eq!(w.shows(JOB), "S-1", "{how}: in a narrow window");
        then(&mut w);
        assert_eq!(kept(&base, "Alpha", "Serial Number"), ["S-1"], "{how}");
        drop(w);
        let _ = std::fs::remove_dir_all(base);
    }
}

/// A copy of the app that can only read the watches takes nothing typed.
#[test]
fn a_copy_that_can_only_read_takes_nothing_typed() {
    let base = two_watches("read-only");
    let mut w = on_alpha(&base);
    if let Ok(Some(l)) = &mut w.app.library {
        l.read_only = Some("Another copy has them".into());
    }
    w.type_in(CUSTOMER, "R. Hughes");
    assert!(w.app.watches_view.typed.is_empty());
    w.settle();
    assert_eq!(kept(&base, "Alpha", "Customer"), ["Ada"]);
    let _ = std::fs::remove_dir_all(base);
}

/// The Watches view drawn `wide` across, the last of a few frames' words.
pub(super) fn drawn(app: &mut TimegrapherApp, ctx: &egui::Context, wide: f32) -> egui::FullOutput {
    let draw = |app: &mut TimegrapherApp| {
        let size = Vec2::new(wide, 900.0);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| app.watch_pane(ui));
        })
    };
    draw(app);
    draw(app);
    draw(app)
}

/// Three columns where the takes have their least width beside the
/// details. Narrower, a watch opens on its takes, its details a press
/// away; a new watch on its details. The next watch opens on its takes.
#[test]
fn the_details_give_way_to_the_takes_where_both_dont_fit() {
    let base = two_watches("fold");
    let mut app = on_alpha(&base).app;
    let ctx = themed();
    let least = WATCH_LIST_W + 17.0 + WATCH_DETAILS_W + 25.0 + WATCH_TAKES_LEAST;
    let parts = |app: &mut TimegrapherApp, wide: f32| {
        let words = painted_text(&drawn(app, &ctx, wide));
        ["Bravo", "Customer", "New Take", "Takes 0"].map(|t| words.lines().any(|l| l == t))
    };
    assert_eq!(parts(&mut app, 2560.0), [true, true, true, false]);
    // The takes take turns with a take's note here, not with the details.
    assert_eq!(parts(&mut app, least), [true, true, true, true]);
    assert_eq!(parts(&mut app, least - 1.0), [true, false, true, true]);
    assert_eq!(parts(&mut app, 1000.0), [true, false, true, true]);
    let alpha = watch(&app, "Alpha").id;
    let page = watches_view::Picked::watch(alpha.clone());
    app.watches_view.side = Some((page, watches_view::Side::Details));
    assert_eq!(parts(&mut app, 1000.0), [true, true, false, true]);
    // Wide enough again, both are there.
    assert_eq!(parts(&mut app, least), [true, true, true, true]);
    let bravo = watch(&app, "Bravo").id;
    app.pick_watch(&bravo);
    assert_eq!(parts(&mut app, 1000.0), [true, false, true, true]);
    app.watches_view.watch_form = Some(watches::Form {
        watch: Watch::new("Charlie"),
        new: true,
        error: None,
    });
    app.save_watch_form();
    assert_eq!(parts(&mut app, 1000.0), [true, true, false, true]);
    drop(app);
    let _ = std::fs::remove_dir_all(base);
}

/// Nothing on a watch's page is wider than its column, a long name, field
/// and value included, and none is drawn over another (#4430).
#[test]
fn long_words_keep_to_the_details() {
    let base = two_watches("long");
    let mut lib = Library::open(&base).unwrap();
    let mut w = lib.watches[0].watch.clone();
    w.notes = Some("a".repeat(400));
    let value = "AB-1234567-".repeat(12);
    w.fill_field(&"A long name of a field ".repeat(4), "", &value)
        .unwrap();
    lib.update(&w).unwrap();
    drop(lib);
    let mut app = on_alpha(&base).app;
    let ctx = themed();
    for wide in [2560.0, 1360.0] {
        let out = drawn(&mut app, &ctx, wide);
        let (left, right) = (WATCH_LIST_W + 17.0, WATCH_LIST_W + 17.0 + WATCH_DETAILS_W);
        let texts = out.shapes.iter().filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => {
                let at = t.visual_bounding_rect().intersect(c.clip_rect);
                Some((t.galley.text().to_string(), at))
            }
            _ => None,
        });
        let here: Vec<_> = texts
            .filter(|(_, at)| at.is_positive() && at.center().x > left && at.left() < right)
            .collect();
        assert!(here.iter().any(|(t, _)| *t == value), "{here:?}");
        for (i, (words, at)) in here.iter().enumerate() {
            assert!(
                at.left() >= left - 1.0 && at.right() <= right,
                "{words}: {at:?}"
            );
            for (other, on) in &here[i + 1..] {
                assert!(!at.shrink(1.0).intersects(*on), "{words} over {other}");
            }
        }
    }
    drop(app);
    let _ = std::fs::remove_dir_all(base);
}

/// Edit Fields… opens the list in Settings. A field's × takes its box off
/// every watch and nothing from any file; added again, it is back with
/// what was filled in. One of the user's own is added by its name.
#[test]
fn settings_changes_the_fields_of_every_watch() {
    let base = two_watches("settings");
    let mut w = on_alpha(&base);
    w.click_words("Edit Fields…");
    assert_eq!(w.app.settings_tab, Some(Tab::General));
    // The page glides to the list.
    for _ in 0..60 {
        w.frame(vec![]);
    }
    let fields = |w: &Window| match &w.app.library {
        Ok(Some(l)) => l.fields().to_vec(),
        _ => panic!("no library"),
    };
    // Settings stands over the page, which has the same words behind it.
    let on_top = |w: &mut Window, words: &str| {
        let out = w.frame(vec![]);
        let at = out.shapes.iter().rev().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == words => Some(t.visual_bounding_rect()),
            _ => None,
        });
        at.unwrap_or_else(|| panic!("{words:?} isn't drawn"))
    };
    let cross = on_top(&mut w, "Customer").right_center() + egui::vec2(12.0, 0.0);
    w.click(cross);
    assert_eq!(fields(&w), ["Job Number", "Serial Number"]);
    assert_eq!(kept(&base, "Alpha", "Customer"), ["Ada"]);
    w.click_words("Add Field ⏷");
    let suggested = on_top(&mut w, "Customer").center();
    w.click(suggested);
    assert_eq!(fields(&w), ["Job Number", "Serial Number", "Customer"]);
    w.click_words("Add Field ⏷");
    w.click_words("Your Own…");
    w.frame(vec![egui::Event::Text("Strap".into())]);
    w.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(fields(&w)[3], "Strap");
    // Left with nothing typed, its box goes and nothing is said.
    w.click_words("Add Field ⏷");
    w.click_words("Your Own…");
    w.frame(Vec::new());
    assert!(w.app.watches_view.own_field.is_some());
    w.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!(w.app.watches_view.own_field, None);
    assert_eq!(w.app.message, None);
    // One already there is refused where it is typed, until it is changed.
    w.click_words("Add Field ⏷");
    w.click_words("Your Own…");
    w.frame(vec![egui::Event::Text("strap".into())]);
    w.key(egui::Key::Enter, egui::Modifiers::NONE);
    let said = "There is already a field called \"Strap\"";
    let says = |w: &mut Window| painted_text(&w.frame(vec![])).lines().any(|l| l == said);
    assert!(says(&mut w), "under its box");
    assert_eq!(fields(&w).len(), 4);
    let typed = on_top(&mut w, "strap").center();
    w.click(typed);
    assert!(says(&mut w));
    w.frame(vec![egui::Event::Text("2".into())]);
    assert!(!says(&mut w), "the name was changed");
    w.key(egui::Key::A, egui::Modifiers::COMMAND);
    w.frame(vec![egui::Event::Text("strap".into())]);
    w.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(says(&mut w), "refused again");
    w.app.open_settings(Tab::General);
    assert!(!says(&mut w), "Settings was opened afresh");
    w.click(typed);
    w.key(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(says(&mut w));
    let cross = |w: &mut Window, field| on_top(w, field).right_center() + egui::vec2(12.0, 0.0);
    let at = cross(&mut w, "Job Number");
    w.click(at);
    assert_eq!(fields(&w), ["Serial Number", "Customer", "Strap"]);
    assert!(!says(&mut w), "another change was made");
    // A × that can't be written is said there too, until one is.
    // Only the file: Windows moves no folder whose lock the app holds.
    let file = base.join(library::LIBRARY_FILE);
    let away = file.with_extension("away");
    std::fs::rename(&file, &away).unwrap();
    let at = cross(&mut w, "Strap");
    w.click(at);
    let why = w.app.watches_view.fields_refused.clone().expect("refused");
    assert!(painted_text(&w.frame(Vec::new())).contains(&why));
    assert_eq!(fields(&w).len(), 3);
    std::fs::rename(&away, &file).unwrap();
    w.click(at);
    assert_eq!(w.app.watches_view.fields_refused, None);
    assert_eq!(fields(&w), ["Serial Number", "Customer"]);
    let _ = std::fs::remove_dir_all(base);
}
