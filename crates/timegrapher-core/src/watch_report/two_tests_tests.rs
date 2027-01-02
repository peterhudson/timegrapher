use super::*;
use crate::library::POSITIONS_TEST_FILE;
use list_tests::{add, after, beside, edit};

/// Two tests 24 hours apart, the first of three of [`SIX`], the later of
/// `stops`.
fn two(name: &str, stops: &[(&str, Option<f64>)]) -> [PathBuf; 2] {
    let first = take(name, &SIX[..3], "{}");
    let kept = Some(POSITIONS_TEST_FILE);
    let second = beside(&first, "2026-12-16 21.25 Positions Test", stops, kept);
    for dir in [&first, &second] {
        let about = r#"{"device": "USB Audio"}"#;
        std::fs::write(dir.join(crate::take::RECORD), about).unwrap();
    }
    [first, second]
}

/// Every text of the report on `takes`, page by page, in the order drawn.
fn pages(takes: &[PathBuf], about: &About) -> Vec<Vec<String>> {
    let (title, parts) = two_tests::read(&two_tests::in_order(takes).unwrap(), about).unwrap();
    let sheet = draw(&title, &parts, &[], (about.shop, None), about.paper, &[]);
    inside(&sheet, FOOTER);
    let text = |page: Vec<(f32, String)>| page.into_iter().map(|t| t.1).collect();
    texts(&sheet).into_iter().map(text).collect()
}

fn has(page: &[String], text: &str) -> bool {
    // A paragraph's lines break anywhere.
    page.join(" ").contains(text)
}

/// Both tests' own averages and figures are on the page with their changes,
/// the earlier first whichever was picked first; each test's note, line and
/// missing position are its own; and their pages follow in that order.
#[test]
fn both_tests_are_side_by_side_and_the_earlier_is_first() {
    let later = [
        ("DU", Some(6.0)),
        ("DD", Some(4.0)),
        ("CD", Some(-9.0)),
        ("CL", None),
    ];
    let [first, second] = two("two", &later);
    add(&first, "notes = \"Before\"");
    add(&second, "notes = \"After\"\nwatch = \"Explorer\"");
    edit(&second, |t| {
        t.replace("settle_s = 0.0", "settle_s = 0.0\nwind_h = 24.0")
    });
    let standard = Template {
        take_pages: TakePages::Results,
        ..Template::new("Standard")
    };
    let shop = Shop::default();
    let about = about(None, &standard, &shop);
    let both = [first.clone(), second.clone()];
    let pages = pages(&both, &about);
    assert_eq!(pages.len(), 3, "{pages:#?}");
    let page = &pages[0];
    let made = |takes: &[PathBuf]| report(takes, 0, &about).unwrap().pdf;
    let swapped = [second.clone(), first.clone()];
    assert!(made(&both) == made(&swapped));

    assert!(has(page, "Two Positions Tests, 24.1 hours apart"));
    assert!(has(page, "15 December 2026, 9:19 pm"));
    assert!(has(page, "16 December 2026, 9:25 pm, 24 h after winding"));
    assert_eq!(page[0], "Explorer");
    for (i, dir) in both.iter().enumerate() {
        let (own, _) = page_and_table(dir, None, &Template::new("Summary"));
        let own: Vec<String> = own.lines().map(String::from).collect();
        for name in AVERAGES {
            // Its heading, then a name, a figure and what follows, by test.
            let of_it = &after(page, name, 9)[3 * i + 1..][..2];
            assert_eq!(of_it, after(&own, name, 2), "{name}");
        }
    }
    // 9 to 6, 4 to 4 and −6 to −9 s/d: 2 less on average.
    assert_eq!(after(page, AVERAGES[0], 9)[6..], ["Change", "−2.0", "s/d"]);
    let row = |p: &str| {
        let at = page.iter().rposition(|t| t == p).expect(p);
        &page[at + 1..][..3]
    };
    assert_eq!(row("Dial Up"), ["+9.0", "+6.0", "−3.0"]);
    assert_eq!(row("Dial Down"), ["+4.0", "+4.0", "0.0"]);
    assert_eq!(
        after(page, "Largest difference in rate between positions", 3),
        ["15.0 s/d", "15.0 s/d", "0.0 s/d"]
    );
    assert!(has(page, "15 Dec: Before") && has(page, "16 Dec: After"));
    assert!(
        has(page, "16 Dec: Crown Left: No regular beat"),
        "{page:#?}"
    );
    // On a line of its own, after all that is said of both.
    let own = page
        .iter()
        .position(|t| t.starts_with("16 Dec: Crown Left"));
    let key = page.iter().position(|t| t.contains("Read by"));
    assert!(own > key && key.is_some(), "{page:#?}");
    assert!(has(page, "Not corrected for the sound card's clock"));
    assert!(!has(page, UNCORRECTED) && !has(page, "No rate change"));
    assert!(has(&pages[1], "15 December") && has(&pages[2], "16 December"));
    for own in &pages[1..] {
        // The table of both has no ±, so each has its own.
        assert!(own.iter().any(|t| t.contains(" ± ")), "{own:#?}");
    }
    let _ = std::fs::remove_dir_all(first.parent().unwrap());
}

/// A change has its sign where the figures have none, also up; a difference
/// only one test gives has its row and one neither gives has none; each test's
/// bars are its own, the earlier's grey; and the photos are in their order.
#[test]
fn a_rise_has_its_plus_and_each_bar_is_its_own_tests() {
    let risen = [("DU", Some(15.0)), ("DD", Some(4.0)), ("CD", Some(-7.0))];
    let [first, second] = two("risen", &risen);
    let (summary, shop) = (Template::new("Summary"), Shop::default());
    let about = about(None, &summary, &shop);
    let both = [second.clone(), first.clone()];
    let page = &pages(&both, &about)[0];
    assert_eq!(after(page, AVERAGES[0], 9)[6..], ["Change", "+1.7", "s/d"]);
    let largest = "Largest difference in rate between positions";
    assert_eq!(
        after(page, largest, 3),
        ["15.0 s/d", "22.0 s/d", "+7.0 s/d"]
    );
    assert!(has(page, two_tests::CHANGE_PM));
    assert!(!has(page, "No change is given"));

    let order = two_tests::in_order(&both).unwrap();
    let (title, parts) = two_tests::read(&order, &about).unwrap();
    let Part::TwoTests(t) = &parts[0] else {
        panic!("no two tests")
    };
    let rates: Vec<f64> = t.bars.iter().map(|b| b.rate.unwrap().round()).collect();
    assert_eq!(rates, [9.0, 15.0, 4.0, 4.0, -6.0, -7.0]);
    let sheet = draw(&title, &parts, &[], (&shop, None), about.paper, &[]);
    let drawn = sheet.marks()[0].iter().filter_map(|m| match m {
        Mark::Block { colour, .. } => Some(*colour),
        _ => None,
    });
    let (grey, up, down) = (colour::EARLIER, colour::GAINS, colour::LOSES);
    let (key, bars) = ([grey, up, down], [grey, up, grey, up, grey, down]);
    assert_eq!(drawn.collect::<Vec<_>>(), [&key[..], &bars].concat());

    let photos = [second.join("b.jpg"), first.join("a.jpg")];
    let asked = std::cell::RefCell::new(Vec::new());
    let read = |path: &Path, _: PictureKind| {
        asked.borrow_mut().push(path.to_path_buf());
        Err("not read".into())
    };
    let mut with_photos = Template::new("Summary");
    with_photos.take_photos = true;
    let about = About {
        report: &with_photos,
        take_photos: &photos,
        read: &read,
        ..about
    };
    report(&both, 0, &about).unwrap();
    assert_eq!(asked.take(), [photos[1].clone(), photos[0].clone()]);

    // The later of two positions: no vertical ones, so no such difference.
    let kept = Some(POSITIONS_TEST_FILE);
    let flat = beside(&first, "2026-12-17 21.25 Positions Test", &risen[..2], kept);
    let page = &pages(&[flat.clone(), first.clone()], &about)[0];
    let minus = "Vertical minus horizontal, rate";
    assert_eq!(after(page, minus, 3), ["−12.5 s/d", "", ""]);
    assert!(has(
        page,
        "No change is given for an average or a difference"
    ));
    assert!(page
        .iter()
        .any(|l| l.starts_with("Largest beat error, ") && l.contains(" then ")));
    let flat_too = beside(&first, "2026-12-18 21.25 Positions Test", &risen[..2], kept);
    let page = &pages(&[flat.clone(), flat_too], &about)[0];
    assert!(!page.iter().any(|l| l == minus), "{page:#?}");

    // One position has no averages, so there is no ± of a change to explain.
    let alone = beside(&first, "2026-12-19 21.25 Positions Test", &risen[..1], kept);
    let page = &pages(&[flat, alone], &about)[0];
    assert!(!has(page, two_tests::CHANGE_PM), "{page:#?}");
    let _ = std::fs::remove_dir_all(first.parent().unwrap());
}

/// The earlier is the one that began first, where the clocks were put back
/// between the two, and the time between them is the real one. Two inputs of
/// one name aren't known to be one.
#[test]
fn a_tests_record_says_which_was_first() {
    let [_, second] = two("put-back", &SIX[..2]);
    let kept = Some(POSITIONS_TEST_FILE);
    let before = beside(&second, "2026-11-01 01.50 Positions Test", &SIX[..2], kept);
    let after = beside(&second, "2026-11-01 01.10 Positions Test", &SIX[..2], kept);
    let record = |dir: &Path, utc: &str, more: &str| {
        let text = format!(r#"{{"device": "USB Audio", "started_utc": "{utc}"{more}}}"#);
        std::fs::write(dir.join(crate::take::RECORD), text).unwrap();
    };
    record(&before, "2026-11-01T08:50:00Z", "");
    record(&after, "2026-11-01T09:10:00Z", "");
    let (summary, shop) = (Template::new("Summary"), Shop::default());
    let about = about(None, &summary, &shop);
    let both = [after.clone(), before.clone()];
    let order = two_tests::in_order(&both).unwrap();
    assert_eq!(order.each_ref().map(|t| &t.0), [&before, &after]);
    assert_eq!(two_tests::apart(&order), "0.3 hours");
    let page = pages(&both, &about).concat();
    assert!(!has(&page, "No rate change"), "{page:#?}");
    // Two with one time in their names would have one heading.
    let twin = beside(
        &second,
        "2026-11-01 01.50 Positions Test 2",
        &SIX[..2],
        kept,
    );
    record(&twin, "2026-11-01T09:50:00Z", "");
    assert!(two_tests::in_order(&[before.clone(), twin]).is_none());
    record(&after, "2026-11-01T09:10:00Z", r#", "device_twin": true"#);
    let page = pages(&both, &about).concat();
    assert!(has(&page, "one sound card isn't known"), "{page:#?}");
    let _ = std::fs::remove_dir_all(second.parent().unwrap());
}

/// Each test's own lift angle is on its line, with no amplitude change and
/// the reason; only what is ticked prints.
#[test]
fn tests_at_two_lift_angles_say_each_and_give_no_amplitude_change() {
    let [first, second] = two("lifts", &SIX[..3]);
    add(&first, "notes = \"Before\"");
    edit(&second, |t| t.replace("lift = 52.0", "lift = 50.0"));
    let bare = Template {
        take_note: false,
        table: false,
        differences: false,
        ..Template::new("Bare")
    };
    let shop = Shop::default();
    let pages = pages(&[first.clone(), second], &about(None, &bare, &shop));
    let page = &pages[0];
    assert!(has(page, "9:19 pm · lift angle 52°"), "{page:#?}");
    assert!(has(page, "9:25 pm · lift angle 50°"), "{page:#?}");
    let common = page.iter().find(|l| l.ends_with("28,800 bph"));
    assert!(common.is_some_and(|l| !l.contains("lift")), "{page:#?}");
    assert_eq!(after(page, AVERAGES[1], 9)[6..], ["Change", "", ""]);
    assert!(has(
        page,
        "No amplitude change is given: the two tests used"
    ));
    for out in ["Position", "Largest difference", "Before", "Notes"] {
        assert!(!page.iter().any(|l| l.starts_with(out)), "{out}: {page:#?}");
    }
    let _ = std::fs::remove_dir_all(first.parent().unwrap());
}

/// A reason that is of some positions names them, as the others have a change.
#[test]
fn a_reason_of_some_positions_names_them() {
    let changes = crate::session::TestChanges {
        positions: Vec::new(),
        averages: Default::default(),
        differences: Default::default(),
        why: [(
            crate::session::NoChange::OneCorrected,
            [Position::CH, Position::H6].to_vec(),
        )]
        .to_vec(),
        other_positions: false,
    };
    let (columns, on) = (
        ["a", "b"].map(String::from),
        ["on a", "on b"].map(String::from),
    );
    let name = |p: Position| p.words_in(PositionNames::Crown);
    let (all, some) = two_tests::why_no_change(&changes, &columns, &on, &name);
    let named = "Dial Up, Crown Left: No rate change is given: ";
    assert!(some.len() == 1 && some[0].starts_with(named), "{some:?}");
    assert!(all.is_empty(), "{all:?}");
}

/// A take whose positions are parts of the whole take, as the app records
/// one, was recorded on the card its `session.json` names; and a position
/// recorded on another card has a line of its own that says so.
#[test]
fn the_card_is_known_and_one_positions_reason_is_on_the_page() {
    let [first, second] = two("cards", &SIX[..3]);
    let (summary, shop) = (Template::new("Summary"), Shop::default());
    let about = about(None, &summary, &shop);
    let both = [first.clone(), second.clone()];
    edit(&first, |t| t.replace("\"take.wav\"", "\".\""));
    let page = &pages(&both, &about)[0];
    assert!(!has(page, "No rate change is given"), "{page:#?}");

    std::fs::copy(second.join("take.wav"), second.join("other.wav")).unwrap();
    let other = r#"{"recording": {"source": {"device": {"name": "Line In"}}}}"#;
    std::fs::write(second.join("other.wav.json"), other).unwrap();
    edit(&second, |t| {
        let (before, last) = t.rsplit_once("\"take.wav\"").unwrap();
        format!("{before}\"other.wav\"{last}")
    });
    let page = &pages(&both, &about)[0];
    let why = "Crown Down: No rate change is given: neither rate is corrected";
    assert!(has(page, why), "{page:#?}");
    let _ = std::fs::remove_dir_all(first.parent().unwrap());
}

/// Two tests are side by side only where each can be read and it is known
/// which was first; else they are the list, which says why.
#[test]
fn two_that_cant_be_set_side_by_side_are_a_list() {
    let [first, second] = two("not-two", &SIX[..3]);
    let in_order = |takes: &[PathBuf]| two_tests::in_order(takes).map(|t| t.map(|t| t.0));
    let both = [second.clone(), first.clone()];
    assert_eq!(in_order(&both), Some([first.clone(), second.clone()]));
    assert_eq!(in_order(&both[..1]), None);
    assert_eq!(in_order(&[both[0].clone(), both[0].clone()]), None);
    let (summary, shop) = (Template::new("Summary"), Shop::default());
    let about = about(None, &summary, &shop);
    std::fs::remove_file(second.join("take.wav")).unwrap();
    let list = list::read(&both, &about).unwrap();
    let list = draw(&list.0, &list.1, &[], (&shop, None), about.paper, &[]);
    let made = report(&both, 0, &about).unwrap().pdf;
    assert!(Some(made) == list_pdf(&list));
    std::fs::remove_file(second.join(POSITIONS_TEST_FILE)).unwrap();
    assert_eq!(in_order(&both), None);
    let _ = std::fs::remove_dir_all(first.parent().unwrap());
}

fn list_pdf(sheet: &Sheet) -> Option<Vec<u8>> {
    sheet.pdf("Unnamed Watch report")
}

/// The columns are headed by their dates, with the years where they differ,
/// and by the times on one day; the time between is in days from three.
#[test]
fn the_columns_and_the_time_between() {
    let at = |t: &str| chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M").unwrap();
    let first = at("2026-12-15 21:19");
    for (second, heads, on, apart) in [
        (
            "2026-12-16 21:25",
            ["15 Dec", "16 Dec"],
            "on 16 Dec",
            "24.1 hours",
        ),
        (
            "2026-12-15 23:04",
            ["9:19 pm", "11:04 pm"],
            "at 11:04 pm",
            "1.8 hours",
        ),
        (
            "2027-01-02 21:19",
            ["15 Dec 2026", "2 Jan 2027"],
            "on 2 Jan 2027",
            "18 days",
        ),
    ] {
        let second = at(second);
        let (columns, said) = two_tests::columns([first, second]);
        assert_eq!((columns, &said[1][..]), (heads.map(String::from), on));
        let nowhere = || PathBuf::from("nowhere");
        let between = two_tests::apart(&[(nowhere(), first), (nowhere(), second)]);
        assert_eq!(between, apart);
    }
}

/// Six positions, both tests' notes and what is said of two tests are one
/// page; as many positions as a list can have run on with their headings,
/// none lost or off the page, under any names the positions have.
#[test]
fn two_tests_are_one_page_and_many_positions_run_on() {
    let about = vec![
        "Each average is the mean of the 6 positions measured".to_string(),
        clock_text(ClockApplied {
            from: ClockFrom::Usb,
            ppm: -6.0,
            sd: None,
        }),
        two_tests::CHANGE_PM.into(),
    ];
    let title = Title {
        watch: "Explorer".into(),
        details: vec!["Calibre 3285".into(), "Customer: A. Rossi".into()],
        test: "Two Positions Tests, 24.1 hours apart".into(),
        temperature: None,
    };
    let notes = "15 Dec: Cleaned.\n16 Dec: Run in.";
    for paper in [Paper::Letter, Paper::A4] {
        let drawn = |positions: usize, shop: &Shop| {
            let parts = [
                Part::TwoTests(Box::new(two_tests::made_up(positions))),
                Part::Notes(notes.into()),
                Part::AboutReadings(about.clone()),
            ];
            let sheet = draw(&title, &parts, &[], (shop, None), paper, &[]);
            inside(&sheet, FOOTER);
            texts(&sheet)
        };
        let one = drawn(6, &Shop::default());
        assert_eq!(one.len(), 1, "{paper:?}");
        let one: Vec<String> = one.concat().into_iter().map(|t| t.1).collect();
        assert!(has(&one, "drawn as the black line on each bar"));
        // One paragraph, each line with its full stop.
        assert!(has(&one, "positions measured. The rate"));
        let pages = drawn(45, &Shop::default());
        assert!(pages.len() > 2);
        let all: Vec<&String> = pages.iter().flatten().map(|t| &t.1).collect();
        for i in 0..45 {
            // Once in the chart and once in the table.
            let times = all.iter().filter(|t| ***t == format!("Position {i}"));
            assert_eq!(times.count(), 2, "{i}");
        }
        for page in &pages {
            let on = |t: &str| page.iter().filter(|l| l.1 == t).count();
            let rows = page.iter().any(|l| l.1 == "0.30");
            assert_eq!(on("Beat Error (ms)"), usize::from(rows));
        }
    }
}
