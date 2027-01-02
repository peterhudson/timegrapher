//! Settings › Reports (#1866): what the page shows, and what each control
//! keeps.

use super::*;
use crate::app::report_shop::ShopAsk;
use crate::app::tests::{painted_text, themed};

/// The app with its reports kept in a folder of the test's own.
fn with_reports(name: &str) -> (TimegrapherApp, PathBuf) {
    let dir = std::env::temp_dir().join(format!("tg-app-reports-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reports = Reports::at(Some(dir.join("reports.json")));
    app.settings_tab = Some(Tab::Reports);
    (app, dir)
}

/// The reports' file read again.
fn kept(app: &TimegrapherApp) -> ReportStore {
    ReportStore::load_from(app.reports.path.as_ref().unwrap()).unwrap()
}

/// `n` frames of Settings and its questions in a window `size`, the first
/// with `events`; the last's output.
fn frames(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    size: (f32, f32),
    n: usize,
    mut events: Vec<egui::Event>,
) -> egui::FullOutput {
    let mut out = None;
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
            events: std::mem::take(&mut events),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| {
            app.settings_window(ctx);
            app.choose_printed_dialog(ctx);
            app.delete_report_dialog(ctx);
        }));
    }
    out.unwrap()
}

/// Where `words` are painted, each time.
fn placed(out: &egui::FullOutput, words: &str) -> Vec<egui::Rect> {
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .collect()
}

fn click(app: &mut TimegrapherApp, ctx: &egui::Context, size: (f32, f32), at: egui::Pos2) {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
        frames(app, ctx, size, 1, vec![e]);
    }
    frames(app, ctx, size, 2, vec![]);
}

const WIDE: (f32, f32) = (2560.0, 1383.0);

/// At each width the five tabs stand clear of Done, with their icons where
/// there is room, and the page has the shop's card, a report's and the
/// tile, each row's words clear of its control.
#[test]
fn the_page_fits_at_every_width() {
    let ctx = themed();
    let (mut app, dir) = with_reports("fit");
    for size in [WIDE, (1000.0, 1400.0), (800.0, 1900.0)] {
        let out = frames(&mut app, &ctx, size, 4, vec![]);
        let one = |words: &str| {
            let at = placed(&out, words);
            assert!(!at.is_empty(), "{size:?}, {words}: {}", painted_text(&out));
            at[0]
        };
        let (tab, done) = (one("Reports"), one("Done"));
        assert!(
            tab.right() + 16.0 < done.left(),
            "{size:?}: {tab:?} {done:?}"
        );
        let gap = tab.left() - one("Test Plans").right();
        assert_eq!(gap > 40.0, size.0 >= 900.0, "{size:?}: icons, {gap}");
        assert!(one("Your Shop").right() < size.0);
        let (caption, choose) = (one("Customer, Take Note"), one("Choose…"));
        let beside = placed(&out, "Choose…");
        assert!(beside.len() == 4, "the logo's and the reports': {choose:?}");
        assert!(caption.right() < beside[1].left(), "{size:?}: {caption:?}");
        one("Table of Positions");
        one("Differences Between Positions");
        one("1 page");
        one("1 page, then 1 for each take");
        one("1 page, then several for each take");
        let (caption, none) = (one("Pages for Each Take"), one("None"));
        let (results, all) = (one("Results"), one("Everything"));
        assert!(caption.height() < 24.0, "{size:?}: one line: {caption:?}");
        let under = caption.bottom() <= none.top();
        assert_eq!(under, size.0 == 1000.0, "{size:?}: {caption:?}, {none:?}");
        assert!(under || caption.right() < none.left(), "{size:?}: {none:?}");
        assert!(none.right() < results.left(), "{size:?}: {results:?}");
        assert!(results.right() < all.left(), "{size:?}: {all:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// New Report is a card more, its name selected to type over: what is typed
/// next is its name. The last report's Delete is greyed; of two, one goes
/// once the question is answered.
#[test]
fn a_new_report_is_named_by_typing_and_deleted_once_asked() {
    let ctx = themed();
    let (mut app, dir) = with_reports("new");
    let start = app.reports.change(Card::New, |s| {
        s.remove("Standard").and_then(|()| s.remove("Full"))
    });
    assert!(start.is_some());
    let out = frames(&mut app, &ctx, WIDE, 4, vec![]);
    let at = placed(&out, "Delete Report…")[0].center();
    click(&mut app, &ctx, WIDE, at);
    assert_eq!(app.reports.deleting, None, "the last one");

    click(
        &mut app,
        &ctx,
        WIDE,
        placed(&out, NEW_REPORT_NAME)[0].center(),
    );
    assert_eq!(kept(&app).reports[1].name, NEW_REPORT_NAME);
    let typed = vec![egui::Event::Text("Full".into())];
    frames(&mut app, &ctx, WIDE, 2, typed);
    let enter = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    };
    let out = frames(&mut app, &ctx, WIDE, 3, vec![enter(true), enter(false)]);
    assert_eq!(app.reports.names(), ["Summary", "Full"]);

    let delete = placed(&out, "Delete Report…")[1].center();
    click(&mut app, &ctx, WIDE, delete);
    assert_eq!(app.reports.deleting.as_deref(), Some("Full"));
    assert_eq!(kept(&app).reports.len(), 2, "asked first");
    let out = frames(&mut app, &ctx, WIDE, 2, vec![]);
    let sure = placed(&out, "Delete Report")[0].center();
    click(&mut app, &ctx, WIDE, sure);
    assert_eq!(kept(&app).reports.len(), 1);
    assert_eq!(app.reports.deleting, None);
    let _ = std::fs::remove_dir_all(dir);
}

/// Choose… lists what the watches have filled in, then their notes and
/// photos, then the take's. A tick is kept at once, shows on the card and on
/// its small page, and so are the pages picked for each take.
#[test]
fn choose_ticks_what_the_report_prints() {
    let ctx = themed();
    let (mut app, dir) = with_reports("choose");
    let root = dir.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut watch = library::Watch::new("Explorer");
    watch.set_field("Lug Width", "20").unwrap();
    lib.add(&watch).unwrap();
    drop(lib);
    app.use_library(Some(root));
    app.report_asked("Summary", ReportAsk::Choose);
    let out = frames(&mut app, &ctx, WIDE, 3, vec![]);
    let text = painted_text(&out);
    let list = text.rsplit_once("On the Watch\n").unwrap().1;
    let lines: Vec<&str> = list.lines().take(10).collect();
    let all = [
        "Customer",
        "Job Number",
        "Serial Number",
        "Lug Width",
        "Notes",
        "Photos",
        "On Each Take",
        "Note",
        "Photos",
        "Done",
    ];
    assert_eq!(lines, all, "{text}");
    let lug = *placed(&out, "Lug Width").last().unwrap();
    click(&mut app, &ctx, WIDE, lug.center());
    assert!(kept(&app).reports[0].ticks("Lug Width"));
    let out = frames(&mut app, &ctx, WIDE, 2, vec![]);
    let takes = placed(&out, "Photos").last().unwrap().center();
    click(&mut app, &ctx, WIDE, takes);
    let report = kept(&app).reports[0].clone();
    assert!(report.take_photos && !report.watch_photos, "{report:?}");
    let out = frames(&mut app, &ctx, WIDE, 2, vec![]);
    let done = placed(&out, "Done").last().unwrap().center();
    click(&mut app, &ctx, WIDE, done);
    assert_eq!(app.reports.choosing, None);
    assert!(app.settings_tab.is_some(), "Settings stays");
    let text = painted_text(&frames(&mut app, &ctx, WIDE, 2, vec![]));
    assert!(
        text.contains("Customer, Lug Width, Take Note, Take Photos"),
        "{text}"
    );
    assert!(text.contains("Lug Width: Example"), "the page: {text}");
    let out = frames(&mut app, &ctx, WIDE, 2, vec![]);
    for (words, level) in [
        ("Results", TakePages::Results),
        ("Everything", TakePages::Everything),
    ] {
        // Summary's card is the first.
        click(&mut app, &ctx, WIDE, placed(&out, words)[0].center());
        assert_eq!(kept(&app).reports[0].take_pages, level);
    }

    // Off every watch, it is on neither the card, its page nor the list,
    // and its tick waits for it, whatever else is changed on the card.
    fn fields(app: &mut TimegrapherApp) -> &mut library::Library {
        app.library.as_mut().unwrap().as_mut().unwrap()
    }
    fields(&mut app).remove_field("Lug Width").unwrap();
    let out = frames(&mut app, &ctx, WIDE, 2, vec![]);
    let text = painted_text(&out);
    assert!(text.contains("Customer, Take Note"), "{text}");
    assert!(!text.contains("Lug Width"), "{text}");
    // Summary's card is the first; the logo has a Choose… before it.
    let right = placed(&out, "Choose…")[1].right();
    let row = placed(&out, "Table of Positions")[0].center().y;
    click(&mut app, &ctx, WIDE, egui::pos2(right - 12.0, row));
    assert!(!kept(&app).reports[0].table, "switched off");
    app.report_asked("Summary", ReportAsk::Choose);
    let text = painted_text(&frames(&mut app, &ctx, WIDE, 3, vec![]));
    assert!(!text.contains("Lug Width"), "{text}");
    app.reports.choosing = None;
    fields(&mut app).add_field("Lug Width").unwrap();
    let text = painted_text(&frames(&mut app, &ctx, WIDE, 2, vec![]));
    assert!(text.contains("Customer, Lug Width, Take Note"), "{text}");
    let _ = std::fs::remove_dir_all(dir);
}

/// What is typed of the shop, and the paper picked, are kept at once and
/// on the small page; a name needed or another's is refused on its card.
#[test]
fn each_change_is_kept_and_a_name_in_use_refused() {
    let ctx = themed();
    let (mut app, dir) = with_reports("kept");
    app.shop_asked(ShopAsk::Text(|s| &mut s.name, "Example Repair".into()));
    app.shop_asked(ShopAsk::Paper(Paper::A4));
    let shop = kept(&app).shop;
    assert_eq!(
        (&shop.name[..], shop.paper),
        ("Example Repair", Some(Paper::A4))
    );
    let out = frames(&mut app, &ctx, WIDE, 3, vec![]);
    let drawn = placed(&out, "Example Repair");
    assert_eq!(
        drawn.len(),
        4,
        "its field and the three pages: {}",
        painted_text(&out)
    );
    let whole = |c: &egui::epaint::ClippedShape| match &c.shape {
        egui::Shape::Text(t) if t.galley.text() == "Example Repair" => c
            .clip_rect
            .contains_rect(t.galley.rect.translate(t.pos.to_vec2())),
        _ => true,
    };
    assert!(out.shapes.iter().all(whole), "cut by its field");
    app.report_asked("Summary", ReportAsk::Duplicate);
    for (typed, why) in [
        (" ", NEEDS_NAME),
        (
            "summary copy",
            "A report called \"summary copy\" is already kept",
        ),
    ] {
        app.report_asked("Summary", ReportAsk::Rename(typed.into()));
        let out = frames(&mut app, &ctx, WIDE, 3, vec![]);
        assert_eq!(placed(&out, why).len(), 1, "{}", painted_text(&out));
    }
    assert_eq!(kept(&app).reports[0].name, "Summary");
    let _ = std::fs::remove_dir_all(dir);
}

/// New Report and New Plan say at their tile why one wasn't made.
#[test]
fn a_new_one_that_cant_be_kept_says_why_at_its_tile() {
    let ctx = themed();
    let (mut app, dir) = with_reports("refused");
    // A file where the folder should be.
    let file = dir.join("taken");
    std::fs::write(&file, "").unwrap();
    app.reports.path = Some(file.join("reports.json"));
    app.new_report_pressed(&ctx);
    let why = app.reports.error_on(&Card::New).unwrap().to_string();
    let out = frames(&mut app, &ctx, WIDE, 3, vec![]);
    assert_eq!(placed(&out, &why).len(), 1, "{}", painted_text(&out));
    app.plans.path = Some(file.join("plans.json"));
    app.settings_tab = Some(Tab::TestPlans);
    app.new_plan_pressed();
    let why = app.plans.error.as_ref().unwrap().1.clone();
    let out = frames(&mut app, &ctx, WIDE, 3, vec![]);
    assert_eq!(placed(&out, &why).len(), 1, "{}", painted_text(&out));
    let _ = std::fs::remove_dir_all(dir);
}

/// A shop's line takes 120 letters and its footer 400, whatever is pasted,
/// so the page has room for the report.
#[test]
fn the_shops_fields_take_only_so_much() {
    let ctx = themed();
    let (mut app, dir) = with_reports("limits");
    for name in ["Address", "Footer Text"] {
        let out = frames(&mut app, &ctx, WIDE, 3, vec![]);
        let row = placed(&out, name)[0];
        let field = egui::pos2(row.left() + 200.0, row.center().y);
        click(&mut app, &ctx, WIDE, field);
        let paste = egui::Event::Paste("x".repeat(600));
        frames(&mut app, &ctx, WIDE, 2, vec![paste]);
    }
    let shop = kept(&app).shop;
    assert_eq!((shop.address.len(), shop.footer.len()), (120, 400));
    let _ = std::fs::remove_dir_all(dir);
}

/// The small page is laid out again for another paper and other names of
/// the positions.
#[test]
fn the_small_page_follows_the_paper_and_the_names() {
    let ctx = themed();
    let (mut app, dir) = with_reports("follows");
    app.shop_asked(ShopAsk::Paper(Paper::Letter));
    let page = |app: &mut TimegrapherApp| {
        let text = painted_text(&frames(app, &ctx, WIDE, 3, vec![]));
        (app.reports.pages[0].size().unwrap(), text)
    };
    let (size, text) = page(&mut app);
    assert_eq!(size, Paper::Letter.size());
    assert!(text.contains("Crown Left"), "{text}");
    app.shop_asked(ShopAsk::Paper(Paper::A4));
    assert_eq!(page(&mut app).0, Paper::A4.size());
    app.position_names = position::Names::HourUp;
    let (_, text) = page(&mut app);
    assert!(!text.contains("Crown Left"), "{text}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A picture that can't be read isn't taken as the logo, and says so on
/// the shop's card; one that can is copied, on white where it is clear,
/// and Remove takes it off.
#[test]
fn a_logo_is_taken_only_if_it_can_be_read() {
    let ctx = themed();
    let (mut app, dir) = with_reports("logo");
    let from = dir.join("shop.png");
    std::fs::write(&from, b"\x89PNG and no more").unwrap();
    app.logo_picked(&from);
    assert_eq!(app.reports.logo_path(), None);
    let why = app.reports.error_on(&Card::Shop).unwrap();
    assert!(why.starts_with("Couldn't read shop.png: "), "{why}");

    let mut img = image::RgbaImage::from_pixel(40, 20, image::Rgba([200, 0, 0, 255]));
    img.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
    img.save(&from).unwrap();
    app.logo_picked(&from);
    let copy = app.reports.logo_path().unwrap();
    assert!(copy.is_file() && copy != from);
    let kind = timegrapher_core::watch_report::PictureKind::Logo;
    let read = crate::photos::for_report(&copy, kind).unwrap();
    let timegrapher_core::watch_report::Pixels::Rgb(rgb) = read.pixels else {
        panic!("not pixels");
    };
    assert_eq!(rgb[..6], [255, 255, 255, 200, 0, 0]);
    let text = painted_text(&frames(&mut app, &ctx, WIDE, 3, vec![]));
    assert!(
        text.contains("Replace…") && text.contains("Remove"),
        "{text}"
    );
    let wide = |app: &mut TimegrapherApp| {
        let logo = app.reports.logo(&ctx).unwrap().clone().unwrap();
        logo.fitted(Vec2::splat(10.0))
    };
    assert_eq!(wide(&mut app), Vec2::new(10.0, 5.0));
    image::RgbImage::new(20, 40).save(&from).unwrap();
    app.logo_picked(&from);
    assert_eq!(wide(&mut app), Vec2::new(5.0, 10.0), "the new one");
    assert!(!copy.exists());
    let copy = app.reports.logo_path().unwrap();
    app.shop_asked(ShopAsk::RemoveLogo);
    assert!(app.reports.logo_path().is_none() && !copy.exists());
    let _ = std::fs::remove_dir_all(dir);
}

/// A report with a part of a later version's says so on its card alone, with
/// neither choice of pages picked; picking one takes that level's place, and
/// the shop's card works.
#[test]
fn a_later_versions_report_says_so_on_its_card() {
    let ctx = themed();
    let (mut app, dir) = with_reports("later");
    let path = dir.join("reports.json");
    let text = r#"{"schema": "timegrapher.reports/1", "reports": [
        {"name": "Full", "fields": ["Customer"], "take_pages": "raw"},
        {"name": "Summary", "fields": []}]}"#;
    std::fs::write(&path, text).unwrap();
    app.reports = Reports::at(Some(path.clone()));
    app.shop_asked(ShopAsk::Text(|s| &mut s.name, "Example Repair".into()));
    assert_eq!(kept(&app).shop.name, "Example Repair");
    let words = kept(&app).reports[0].later_words().unwrap();
    let out = frames(&mut app, &ctx, WIDE, 3, vec![]);
    let text = painted_text(&out);
    assert_eq!(text.matches(words).count(), 1, "{text}");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains("\"raw\""), "{saved}");
    let none = placed(&out, "None");
    let first = none.iter().min_by(|a, b| a.left().total_cmp(&b.left()));
    click(&mut app, &ctx, WIDE, first.unwrap().center());
    assert_eq!(kept(&app).reports[0].take_pages, TakePages::None);
    let text = painted_text(&frames(&mut app, &ctx, WIDE, 2, vec![]));
    assert!(!text.contains(words), "{text}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A file that can't be read is said so, with no card to change it by, and
/// is left as it was.
#[test]
fn an_unreadable_file_is_said_and_left() {
    let ctx = themed();
    let (mut app, dir) = with_reports("unread");
    let path = dir.join("reports.json");
    std::fs::write(&path, "not JSON").unwrap();
    app.reports = Reports::at(Some(path.clone()));
    assert!(app.reports.names().is_empty());
    let text = painted_text(&frames(&mut app, &ctx, WIDE, 3, vec![]));
    assert!(text.contains("Couldn't read the reports kept: "), "{text}");
    assert!(!text.contains("Your Shop"), "{text}");
    app.new_report_pressed(&ctx);
    app.shop_asked(ShopAsk::Text(|s| &mut s.name, "x".into()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not JSON");
    let _ = std::fs::remove_dir_all(dir);
}
