use super::*;
use crate::library::{POISE_TEST_FILE, POSITIONS_TEST_FILE};

/// A take beside `test`'s, its folder called `name`, of `stops`, which
/// `marked` names a guided test's.
pub(super) fn beside(
    test: &Path,
    name: &str,
    stops: &[(&str, Option<f64>)],
    marked: Option<&str>,
) -> PathBuf {
    let top = test.parent().unwrap();
    let own = top.file_name().unwrap().to_string_lossy();
    let made = take(&format!("{own}-{name}"), stops, "{}");
    std::fs::remove_file(made.join(POSITIONS_TEST_FILE)).unwrap();
    if let Some(file) = marked {
        std::fs::write(made.join(file), "{}").unwrap();
    }
    let dir = top.join(name);
    std::fs::rename(&made, &dir).unwrap();
    std::fs::remove_dir_all(made.parent().unwrap()).unwrap();
    dir
}

pub(super) fn add(dir: &Path, top: &str) {
    let toml = dir.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, format!("{top}\n{text}")).unwrap();
}

pub(super) fn edit(dir: &Path, change: impl Fn(&str) -> String) {
    let toml = dir.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, change(&text)).unwrap();
}

/// Every text of the report on `takes`, page by page, in the order drawn.
pub(super) fn pages(takes: &[PathBuf], about: &About) -> Vec<Vec<String>> {
    let (title, parts) = list::read(takes, about).unwrap();
    let sheet = draw(&title, &parts, &[], (about.shop, None), about.paper, &[]);
    let text = |page: Vec<(f32, String)>| page.into_iter().map(|t| t.1).collect();
    texts(&sheet).into_iter().map(text).collect()
}

/// The texts after `what` on a page.
pub(super) fn after<'a>(page: &'a [String], what: &str, n: usize) -> &'a [String] {
    let at = page.iter().position(|t| t == what).expect(what);
    &page[at + 1..][..n]
}

/// Each take has a line: a Positions Test's with its page's averages, a
/// Dynamic Poise Test's with the average its own report gives, a plain
/// take's with its row's figures in Watches, and one with no beat its
/// reason. Their pages follow in the list's order, and what is said of how
/// they were read names the take.
#[test]
fn the_list_has_each_takes_own_figures_or_why_it_has_none() {
    let test = take("list", &SIX[..3], r#"{"stops": ["DU", "DD", "CD"]}"#);
    let up: Vec<_> = Position::UPRIGHT[..3]
        .iter()
        .map(|p| (p.code(), Some(3.0)))
        .collect();
    let poise = beside(&test, "2026-12-14 08.00 Poise", &up, Some(POISE_TEST_FILE));
    let plain = beside(
        &test,
        "2026-10-30 10.47 Dial Up",
        &[("DU", Some(9.0))],
        None,
    );
    add(&plain, "card_ppm_fast = 100.0");
    let silent = beside(&test, "2025-10-29 10.47 Dial Up", &[("DU", None)], None);
    let takes = [test.clone(), poise.clone(), plain.clone(), silent];
    let report = Template {
        take_pages: TakePages::Results,
        ..Template::new("Standard")
    };
    let shop = Shop::default();
    let about = about(None, &report, &shop);
    let pages = pages(&takes, &about);
    assert_eq!(pages.len(), 4, "{pages:#?}");
    let list = &pages[0];
    let text = list.join("\n");
    assert!(text.contains("4 takes, 29 October 2025 to 15 December 2026"));
    let cells = |take: &str| after(list, take, 3).to_vec();
    let bare = |cell: &str| {
        cell.split(" ±")
            .next()
            .unwrap()
            .trim_end_matches('°')
            .to_string()
    };

    let (own, _) = page_and_table(&test, None, &Template::new("Summary"));
    let own: Vec<String> = own.lines().map(String::from).collect();
    for (i, t) in ["Average Rate", "Average Amplitude", "Average Beat Error"]
        .iter()
        .enumerate()
    {
        let [figure, pm] = after(&own, t, 2) else {
            unreachable!()
        };
        let cell = cells("Positions Test")[i].replace('°', "");
        assert!(format!("{figure} {pm}").replace('°', "").starts_with(&cell));
    }
    assert!(cells("Positions Test").concat().contains('±'));

    let names = PositionNames::Crown;
    let table = with_session(&poise, names, |s| {
        text_report::poise(&Default::default(), &s.readings)
    });
    let table = true_minus(&table.unwrap());
    let average = table.lines().find(|l| l.starts_with("Average")).unwrap();
    for cell in cells("Dynamic Poise Test") {
        assert!(average.contains(&bare(&cell)), "{cell}: {average}");
    }

    let row = crate::library::reading(&plain).unwrap();
    let row =
        crate::library::figure_texts(row.rate_s_per_day, row.amplitude_deg, row.beat_error_ms);
    for (cell, shown) in cells("Dial Up, 25 s").iter().zip(row) {
        let apart = |t: &str| t.replace('−', "-").parse::<f64>().unwrap();
        let (cell, shown) = (bare(cell), shown.unwrap());
        assert!(
            (apart(&cell) - apart(&shown)).abs() < 0.11,
            "{cell} {shown}"
        );
    }

    let why = list.iter().filter(|t| t.starts_with("No regular beat"));
    assert_eq!(why.count(), 1, "{list:?}");
    let clock = "30 Oct 2026, 10:47 am: The rate is corrected by";
    assert!(text.contains(clock), "{text}");
    let none = "15 Dec 2026, 9:19 pm; 14 Dec 2026, 8:00 am: The rate is not corrected";
    assert!(text.contains(none), "{text}");

    for (page, test) in pages[1..]
        .iter()
        .zip(["Positions", "Dynamic Poise", "Dial Up, 25 s"])
    {
        assert!(page[1].starts_with(test), "{page:?}");
        assert!(page.iter().any(|t| t == "Rate over the take"));
    }
    after(&pages[3], "Rate", 2);
    for (page, table) in [(1, true), (2, true), (3, false)] {
        assert_eq!(pages[page].iter().any(|t| t == "Position"), table);
    }
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// A take with no figures says why in their place: a Positions Test with no
/// beat in any position, a Power Reserve Test, which says how
/// its run ended too, a Complication Test, and a take whose beats are in no
/// run long enough to read.
#[test]
fn a_take_without_figures_says_why_in_their_place() {
    let test = take("why", &[("DU", None), ("DD", None)], "{}");
    let reserve = beside(&test, "2026-12-14 08.00 Reserve", &SIX[..1], None);
    let results = serde_json::json!({
        "schema": crate::power_reserve::SCHEMA, "started_utc": "2026-12-14T16:00:00Z",
        "position": "DU", "sound_kept": true, "ending": "by_hand",
        "first_beat_s": 0.1, "last_beat_s": 24.0, "run_s": 23.9,
    });
    let file = reserve.join(crate::power_reserve::FILE);
    std::fs::write(file, results.to_string()).unwrap();
    let marked = |dir: &Path, each: &[&str]| {
        let toml = dir.join(crate::take::MANIFEST);
        let text = std::fs::read_to_string(&toml).unwrap();
        let mut parts = text.split("settle_s = 0.0\n");
        let mut made = parts.next().unwrap().to_string();
        for (extra, part) in each.iter().zip(parts) {
            made += &format!("settle_s = 0.0\n{extra}\n{part}");
        }
        std::fs::write(&toml, made).unwrap();
    };
    let complication = beside(
        &test,
        "2026-12-13 08.00 Complication",
        &[("DU", Some(3.0)); 3],
        None,
    );
    let stretches = ["off", "on", "off"].map(|s| format!("complication = \"{s}\""));
    marked(&complication, &stretches.each_ref().map(|s| &s[..]));
    let broken = beside(
        &test,
        "2026-12-12 08.00 Dial Up",
        &[("DU", Some(3.0))],
        None,
    );
    let no_run = "masked = [[3.0, 6.0], [9.0, 12.0], [15.0, 18.0], [21.0, 24.0]]";
    marked(&broken, &[no_run]);
    let (report, shop) = (Template::new("Summary"), Shop::default());
    let takes = [test.clone(), reserve, complication, broken];
    let list = pages(&takes, &about(None, &report, &shop)).concat();
    let reserve = list.iter().find(|t| t.starts_with("Power Reserve"));
    let reserve = reserve.unwrap_or_else(|| panic!("{list:?}"));
    let why = |take: &str| after(&list, take, 1)[0].clone();
    assert!(
        why("Positions Test").starts_with("No regular beat"),
        "{list:?}"
    );
    assert_eq!(
        after(&list, reserve, 2),
        ["Read hour by hour, so no one figure", "Stopped by hand"]
    );
    assert_eq!(
        why("Complication Test"),
        "Read with the complication off and on"
    );
    assert!(
        why("Dial Up, 25 s").starts_with("Beats were heard, but"),
        "{list:?}"
    );
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// A take whose recordings follow one another in one position is read whole,
/// as Watches reads it, and is one stretch on its page. Of one in two
/// positions, the page says which its figures are of.
#[test]
fn a_plain_takes_figures_are_its_rows_and_say_what_they_are_of() {
    let test = take("whole", &SIX[..1], "{}");
    let shop = Shop::default();
    let report = Template {
        take_pages: TakePages::Results,
        ..Template::new("Standard")
    };
    let about = about(None, &report, &shop);
    let stops = [("DU", Some(9.0)), ("DU", Some(-9.0))];
    let twice = beside(&test, "2026-12-16 10.00 Dial Up", &stops, None);
    add(&twice, "card_ppm_fast = 50.0");
    let all = pages(std::slice::from_ref(&twice), &about);
    let rate = crate::library::reading(&twice).unwrap().rate_s_per_day;
    assert!(rate.unwrap().abs() < 8.0, "both read together: {rate:?}");
    let shown: f64 = {
        let cell = &after(&all[0], "Dial Up, 50 s", 1)[0];
        let figure = cell.split(' ').next().unwrap();
        figure.replace('−', "-").parse().unwrap()
    };
    assert!((shown - rate.unwrap()).abs() < 1.0, "{shown} {rate:?}");
    assert!(all[0].contains(&"1 take, 16 December 2026".to_string()));
    for page in &all {
        let said = |t: &String| t.starts_with("The rate is corrected by");
        assert!(page.iter().any(said), "{page:?}");
    }
    let named = all[1].iter().filter(|t| *t == "Dial Up").count();
    assert_eq!(named, 2, "over each chart once");

    // With time between them that nobody read, they are two stretches.
    let apart = beside(
        &test,
        "2026-12-16 11.00 Dial Up",
        &[("DU", Some(9.0)); 3],
        None,
    );
    edit(&apart, |t| {
        let each: Vec<&str> = t.split("\n[[recording]]").collect();
        [each[0], each[1], each[3]].join("\n[[recording]]")
    });
    let all = pages(&[apart], &about);
    let named = all[1].iter().filter(|t| *t == "Dial Up").count();
    assert_eq!(named, 4, "over each chart twice: {all:?}");

    // Long enough for the ± of an amplitude and a beat error, which the row in
    // Watches doesn't show; a rate's takes 5 minutes.
    let long = beside(
        &test,
        "2026-12-18 10.00 Dial Up",
        &[("DU", Some(3.0)); 4],
        None,
    );
    let all = pages(&[long], &about);
    for cell in &after(&all[0], "Dial Up, 2 min", 3)[1..] {
        assert!(cell.contains(" ± "), "{cell}");
    }

    let stops = [("DU", Some(9.0)), ("CD", Some(-9.0))];
    let two = beside(&test, "2026-12-17 10.00 Two", &stops, None);
    let said = "The figures are all of Crown Down, not of the take's other positions.";
    for page in pages(&[two], &about) {
        assert!(page.contains(&said.to_string()), "{page:?}");
    }
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// A position of a listed test that was too short to read is said.
#[test]
fn a_listed_tests_position_not_read_is_said() {
    let stops = [("DU", Some(3.0)), ("DD", Some(3.0)), ("CD", Some(3.0))];
    let test = take("unread", &stops, "{}");
    let other = beside(&test, "2026-10-30 10.47 Dial Up", &SIX[..1], None);
    edit(&test, |t| t.replace("end_s = 75.0", "end_s = 54.0"));
    let (report, shop) = (Template::new("Summary"), Shop::default());
    let text = pages(&[test.clone(), other], &about(None, &report, &shop)).concat();
    let said = |t: &String| t.contains("Crown Down") && t.contains("10 s needed");
    assert!(text.iter().any(said), "{text:#?}");
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// With Customer and the take's Note ticked, the price, the watch's notes
/// and photos and the takes' photos are nowhere in the file's text or its
/// pictures, and each is there once it is ticked: a take's note under its
/// line, and its photos with its date.
#[test]
fn a_list_prints_what_is_ticked_and_nothing_else() {
    let test = take("listed-ticks", &SIX[..2], r#"{"stops": ["DU", "DD"]}"#);
    add(&test, "notes = \"Oiled\"");
    let plain = beside(&test, "2026-10-30 10.47 Dial Up", &SIX[..1], None);
    add(&plain, "notes = \"As it came in\"");
    let takes = [test.clone(), plain.clone()];
    let watch = full_watch();
    let shop = Shop::default();
    let asked = std::cell::RefCell::new(Vec::new());
    let read_photo = |path: &Path, _: PictureKind| {
        asked.borrow_mut().push(path.to_path_buf());
        Ok(Picture {
            size: [4, 3],
            pixels: Pixels::Jpeg(b"a photo".to_vec()),
        })
    };
    let (dial, movement) = (PathBuf::from("dial.jpg"), plain.join("photos/movement.jpg"));
    let printed = |report: &Template| {
        let about = About {
            photos: std::slice::from_ref(&dial),
            take_photos: std::slice::from_ref(&movement),
            read: &read_photo,
            ..about(Some(&watch), report, &shop)
        };
        report_of(&takes, &about);
        (pages(&takes, &about).concat().join("\n"), asked.take())
    };
    fn report_of(takes: &[PathBuf], about: &About) {
        assert!(report(takes, 0, about).unwrap().pdf.starts_with(b"%PDF-"));
    }
    let start = Template::new("Summary");
    let (text, photos) = printed(&start);
    for there in ["Customer: A. Rossi", "Oiled", "As it came in"] {
        assert!(text.contains(there), "{there}: {text}");
    }
    assert!(!text.contains("9100") && !text.contains("Bought cheap"));
    assert!(
        !text.contains("Rate over the take"),
        "no page for each take"
    );
    assert!(photos.is_empty(), "{photos:?}");
    let note = text.find("As it came in").unwrap();
    assert!(text.find("Dial Up, 25 s").unwrap() < note);
    assert!(text.find("Oiled").unwrap() < text.find("Dial Up, 25 s").unwrap());

    let mut all = start.clone();
    all.tick("Purchase Price", true);
    all.take_note = false;
    (all.watch_notes, all.watch_photos, all.take_photos) = (true, true, true);
    let (text, photos) = printed(&all);
    assert!(text.contains("9100") && text.contains("Bought cheap"));
    assert!(!text.contains("Oiled") && !text.contains("As it came in"));
    assert_eq!(photos, [dial.clone(), movement.clone()]);
    assert_eq!(
        list::photos_heading(&plain),
        "Photos of the take, 30 October 2026, 10:47 am"
    );
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// The lift angle and beat rate the takes share are the watch's, and one
/// they don't share is on each take's own line.
#[test]
fn what_the_takes_dont_share_is_on_their_own_lines() {
    let test = take("apart", &SIX[..1], "{}");
    let a = beside(&test, "2026-10-30 10.47 A", &SIX[..1], None);
    let b = beside(&test, "2026-10-30 11.47 B", &SIX[..1], None);
    let toml = b.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replace("lift = 52.0", "lift = 48.0")).unwrap();
    let (report, shop) = (Template::new("Summary"), Shop::default());
    let about = about(None, &report, &shop);
    let page = pages(&[b, a.clone()], &about).concat();
    let times = |t: &str| page.iter().filter(|l| *l == t).count();
    assert_eq!(times("28,800 bph"), 1, "{page:?}");
    assert_eq!((times("lift angle 52°"), times("lift angle 48°")), (1, 1));
    let same = pages(&[a.clone(), a], &about).concat();
    assert!(same.contains(&"28,800 bph · lift angle 52°".to_string()));
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// The takes left out are counted under the page, of a list and of one
/// Positions Test.
#[test]
fn the_takes_left_out_are_counted() {
    assert_eq!(
        list::left_out_line(1),
        "1 take is left out: it was still being recorded, or its sound was being removed."
    );
    assert!(list::left_out_line(2).starts_with("2 takes are left out: each was"));
    let test = take("left-out", &SIX[..2], r#"{"stops": ["DU", "DD"]}"#);
    let plain = beside(&test, "2026-10-30 10.47 Dial Up", &SIX[..1], None);
    let (bare, shop) = (Template::new("Summary"), Shop::default());
    let about = about(None, &bare, &shop);
    for takes in [vec![test.clone()], vec![test.clone(), plain]] {
        let made = |left_out| report(&takes, left_out, &about).unwrap().pdf;
        assert!(made(1) != made(0), "{takes:?}");
    }
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// A take's length is to the minute, and to the second under one.
#[test]
fn a_takes_length_is_to_the_minute() {
    let said = [
        (25.4, "25 s"),
        (59.7, "1 min"),
        (1499.0, "25 min"),
        (3599.0, "1 h 00 min"),
        (67.5 * 3600.0, "67 h 30 min"),
    ];
    for (s, words) in said {
        assert_eq!(list::length(s), words);
    }
}

/// A list longer than the page runs on to the next with its headings again,
/// every line once, none under the footer, and a take's line is on one page
/// with what is under it.
#[test]
fn a_long_list_runs_on_with_its_headings() {
    let title = example::title(&Template::new(""));
    let lines = (0..70).map(list::line).collect();
    let parts = [Part::List(lines)];
    for paper in [Paper::Letter, Paper::A4] {
        let sheet = draw(&title, &parts, &[], (&Shop::default(), None), paper, &[]);
        inside(&sheet, FOOTER);
        let pages = texts(&sheet);
        assert!(pages.len() > 2);
        for page in &pages {
            assert_eq!(page.iter().filter(|t| t.1 == "Beat Error (ms)").count(), 1);
        }
        let all: Vec<&String> = pages.iter().flatten().map(|t| &t.1).collect();
        for i in 0..70 {
            for t in [format!("Take {i}"), format!("Note {i}")] {
                assert_eq!(all.iter().filter(|l| **l == &t).count(), 1, "{t}");
            }
            let on = |t: &str| pages.iter().position(|p| p.iter().any(|l| l.1 == t));
            let take = on(&format!("Take {i}"));
            assert_eq!(take, on(&format!("Lift {i}")), "{i}");
            assert_eq!(take, on(&format!("Note {i}")), "{i}");
        }
    }
}

/// Why a take can't be read names its file and none of this computer's
/// folders: the page is for the watch's owner. So also of a file its session
/// file names outside its folder, by a path from the root or back out of it,
/// and of a clock log.
#[test]
fn no_folder_of_this_computer_is_printed() {
    let test = take("folders", &SIX[..1], r#"{"stops": ["DU"]}"#);
    let top = test.parent().unwrap().display().to_string();
    let (report, shop) = (Template::new("Summary"), Shop::default());
    let about = about(None, &report, &shop);
    // The session file's text has each backslash of a Windows path twice.
    let away = format!("{top}/Private Customers/where.wav").replace('\\', "\\\\");
    for (i, (from, to)) in [
        ("take.wav", "gone.wav"),
        ("take.wav", "sound/gone.wav"),
        ("take.wav", "../Private Customers/gone.wav"),
        ("take.wav", &away),
        (
            "settle_s = 0.0",
            "settle_s = 0.0\nclock = \"../Private Customers/log.csv\"",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let bad = beside(
            &test,
            &format!("2026-12-0{} 10.00 Bad", i + 1),
            &SIX[..1],
            None,
        );
        let toml = bad.join(crate::take::MANIFEST);
        let text = std::fs::read_to_string(&toml).unwrap();
        std::fs::write(&toml, text.replace(from, to)).unwrap();
        let text = pages(&[test.clone(), bad], &about).concat().join("\n");
        let file = ["gone.wav", "where.wav", "log.csv"].map(|f| text.to_lowercase().contains(f));
        assert!(file.contains(&true), "{to}: the file isn't named: {text}");
        for folder in [&top, "Private Customers", "sound/"] {
            assert!(!text.contains(folder), "{to}: {folder} in {text}");
        }
    }
    // Nor the settings', whose file of the sound cards' clocks is read too.
    let clocks = crate::clockstore::path().unwrap();
    let why = list::unread(&format!("{}: key must be", clocks.display()), &test);
    assert_eq!(why, "clocks.json: key must be");
    // The app's own takes name their folder, and not a file in it.
    let gone = beside(&test, "2026-12-09 10.00 Gone", &SIX[..1], None);
    edit(&gone, |t| t.replace("take.wav", "."));
    std::fs::remove_file(gone.join("take.wav")).unwrap();
    let text = pages(&[test.clone(), gone], &about).concat().join(" ");
    let why = "There are no WAV or FLAC files in this take.";
    assert!(text.contains(why), "{text}");
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// A take too short to read, a test's or not, and one whose session file is
/// damaged have their line with the reason in place of the figures, no page
/// of their own, and nothing under About the Readings. The others print.
#[test]
fn a_take_with_nothing_to_read_says_why_and_has_no_page() {
    let test = take("short", &SIX[..1], r#"{"stops": ["DU"]}"#);
    let short = |t: &str| t.replace("end_s = 25.0", "end_s = 4.0");
    let plain = beside(&test, "2026-12-01 10.00 Dial Up", &SIX[..1], None);
    edit(&plain, short);
    let poise = beside(
        &test,
        "2026-12-02 10.00 Poise",
        &SIX[..1],
        Some(POISE_TEST_FILE),
    );
    edit(&poise, short);
    let damaged = beside(&test, "2026-12-03 10.00 Damaged", &SIX[..1], None);
    edit(&damaged, |t| format!("bph = = 1\n{t}"));
    let shop = Shop::default();
    let report = Template {
        take_pages: TakePages::Results,
        ..Template::new("Standard")
    };
    let all = pages(
        &[test.clone(), damaged, poise, plain],
        &about(None, &report, &shop),
    );
    assert_eq!(all.len(), 2, "the one read has a page: {all:#?}");
    let text = all[0].join("\n");
    let why = "The sound is under the 10 s needed";
    assert_eq!(text.matches(why).count(), 2, "{text}");
    assert!(text.contains("3 Dec 2026, 10:00 am"), "{text}");
    assert!(text.contains("session.toml: "), "{text}");
    // A test of one position has its page, and no average.
    let one = "One position measured is too few for a mean";
    assert_eq!(after(&all[0], "Positions Test", 1).concat(), one);
    // The one that can't be opened doesn't say what it is of.
    assert_eq!(all[0].iter().filter(|t| *t == NONE).count(), 1, "{text}");
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// A take's page that runs on says whose it is at the top of its further
/// pages, not what the report is of; the photos after it have the report's.
#[test]
fn a_takes_further_pages_are_headed_as_its_own() {
    let title = |test: &str, details: &str| Title {
        watch: "Explorer".into(),
        details: vec![details.into()],
        test: test.into(),
        temperature: None,
    };
    let own = title("Poise, 14 December", &"Calibre 1016 ".repeat(1200));
    let page = take_page::TakePage::new(&own, example::averages());
    let parts = [Part::Take(Box::new(page))];
    let photo = Arc::new(Picture {
        size: [4, 3],
        pixels: Pixels::Jpeg(b"a photo".to_vec()),
    });
    let of_all = title("6 takes", "");
    let shop = Shop::default();
    let sheet = draw(&of_all, &parts, &[photo], (&shop, None), Paper::Letter, &[]);
    let pages = texts(&sheet);
    assert!(pages.len() > 3, "{}", pages.len());
    let (photos, further) = pages[2..].split_last().unwrap();
    for page in further {
        assert_eq!(page[0].1, "Explorer · Poise, 14 December");
    }
    assert_eq!(photos[0].1, "Explorer · 6 takes");
}
