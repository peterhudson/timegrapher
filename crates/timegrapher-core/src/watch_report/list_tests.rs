use super::*;
use crate::library::{POISE_TEST_FILE, POSITIONS_TEST_FILE};

/// A take beside `test`'s, its folder called `name`, of `stops`, which
/// `marked` names a guided test's.
fn beside(test: &Path, name: &str, stops: &[(&str, Option<f64>)], marked: Option<&str>) -> PathBuf {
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

fn add(dir: &Path, top: &str) {
    let toml = dir.join(crate::take::MANIFEST);
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, format!("{top}\n{text}")).unwrap();
}

/// Every text of the report on `takes`, page by page, in the order drawn.
fn pages(takes: &[PathBuf], about: &About) -> Vec<Vec<String>> {
    let (title, parts) = list::read(takes, about).unwrap();
    let sheet = draw(&title, &parts, &[], (about.shop, None), about.paper, &[]);
    let text = |page: Vec<(f32, String)>| page.into_iter().map(|t| t.1).collect();
    texts(&sheet).into_iter().map(text).collect()
}

/// The texts after `what` on a page.
fn after<'a>(page: &'a [String], what: &str, n: usize) -> &'a [String] {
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
    let named = all[1].iter().filter(|t| *t == "Dial Up").count();
    assert_eq!(named, 2, "over each chart once");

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

/// A list longer than the page runs on to the next with its headings again,
/// every line once, none under the footer.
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
        }
    }
}
