use super::*;

/// A settings folder of the test's own, empty.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-reports-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A file of one report, with `more` in it.
fn kept_with(more: &str) -> String {
    format!(r#"{{"schema": "{SCHEMA}", "reports": [{{"name": "A", "fields": [], {more}}}]}}"#)
}

/// A file that can't be read, one of a later schema, one damaged or one
/// changed by hand to lead out of its folder is said so and left as it was,
/// whatever is asked.
#[test]
fn a_file_that_cant_be_read_is_left_as_it_was() {
    let dir = folder("unread");
    let p = dir.join(STORE_FILE);
    let logo = dir.join("logo.png");
    fs::write(&logo, b"\x89PNG and the rest").unwrap();
    let report = r#"{"name": "Summary", "fields": []}"#;
    for text in [
        "not JSON".to_string(),
        r#"{"schema": "timegrapher.reports/2", "reports": []}"#.to_string(),
        format!(r#"{{"schema": "{SCHEMA}", "reports": []}}"#),
        format!(r#"{{"schema": "{SCHEMA}", "reports": [{report}, {report}]}}"#),
        kept_with(r#""table": "yes""#),
        kept_with(r#""take_pages": 4"#),
        format!(
            r#"{{"schema": "{SCHEMA}", "shop": {{"logo": "../report-logo-1.png"}}, "reports": [{report}]}}"#
        ),
    ] {
        fs::write(&p, &text).unwrap();
        assert!(ReportStore::load_from(&p).is_err(), "{text}");
        assert!(ReportStore::update_at(&p, |s| Ok(s.add())).is_err());
        assert!(set_logo(&p, &logo).is_err() && remove_logo(&p).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), text);
    }
    let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().collect();
    assert_eq!(left.len(), 2, "a copy left behind: {left:?}");
    let _ = fs::remove_dir_all(&dir);
}

/// What a later version of the app adds to the file stays in it whatever is
/// changed here, and goes with a copy of its report. That report alone says
/// so, and prints what this version knows of it.
#[test]
fn what_a_later_version_keeps_is_never_lost() {
    let dir = folder("later");
    let p = dir.join(STORE_FILE);
    let text = r#"{"schema": "timegrapher.reports/1", "labels": {"size": [62, 29]},
        "shop": {"name": "Example", "tax_number": "12"},
        "reports": [{"name": "Full", "fields": ["Customer"], "table": true,
            "take_pages": "raw", "spectrum": true},
            {"name": "Summary", "fields": []}]}"#;
    fs::write(&p, text).unwrap();
    let full = ReportStore::load_from(&p).unwrap().reports[0].clone();
    let mut known = full.clone();
    (known.take_pages, known.later) = (TakePages::None, Map::new());
    assert_eq!(full.pages_words(), known.pages_words());
    let drawn = |r: &Template| {
        let names = crate::watch_report::PositionNames::Crown;
        crate::watch_report::example(r, &Shop::default(), None, Paper::A4, names)
    };
    assert_eq!(drawn(&full), drawn(&known));
    assert!(full.later_words().is_some() && known.later_words().is_none());
    known.take_pages = TakePages::Later("raw".into());
    assert!(known.later_words().is_some(), "the level alone");

    let logo = dir.join("logo.png");
    fs::write(&logo, b"\x89PNG and the rest").unwrap();
    let mut off = full.clone();
    off.table = false;
    ReportStore::update_at(&p, |s| {
        s.change(&full, &off).unwrap();
        s.duplicate("Full").unwrap();
        let mut renamed = s.get("Full").unwrap().clone();
        renamed.name = "Complete".into();
        s.add();
        s.save(renamed, Some("Full"))
    })
    .unwrap();
    set_logo(&p, &logo).unwrap();
    remove_logo(&p).unwrap();
    let file = || serde_json::from_str::<Value>(&fs::read_to_string(&p).unwrap()).unwrap();
    let now = file();
    assert_eq!(now["labels"]["size"][1], 29);
    assert_eq!(now["shop"]["tax_number"], "12");
    for (i, name) in ["Complete", "Full copy"].into_iter().enumerate() {
        let r = &now["reports"][i];
        assert_eq!((&r["name"], &r["table"]), (&name.into(), &false.into()));
        assert_eq!(
            (&r["take_pages"], &r["spectrum"]),
            (&"raw".into(), &true.into())
        );
    }
    for other in ["Summary", NEW_REPORT_NAME] {
        let s = ReportStore::load_from(&p).unwrap();
        assert_eq!(s.get(other).unwrap().later_words(), None);
    }

    // A level picked here takes its place, and the key stays.
    let (_, s) = ReportStore::update_at(&p, |s| {
        let was = s.reports[0].clone();
        let now = Template {
            take_pages: TakePages::Results,
            ..was.clone()
        };
        s.change(&was, &now).ok_or(String::new())
    })
    .unwrap();
    assert!(s.reports[0].later_words().is_some(), "its key");
    let r = &file()["reports"][0];
    assert_eq!(
        (&r["take_pages"], &r["spectrum"]),
        (&"results".into(), &true.into())
    );
    let _ = fs::remove_dir_all(&dir);
}

/// With no file there are three reports, Summary, Standard and Full. New
/// Report, Duplicate, a rename and Delete are kept as made; a name another
/// has is refused, and so is deleting the last.
#[test]
fn reports_are_kept_and_the_last_one_stays() {
    let dir = folder("kept");
    let p = dir.join("settings").join(STORE_FILE);
    let names =
        |s: &ReportStore| -> Vec<String> { s.reports.iter().map(|r| r.name.clone()).collect() };
    let start = ReportStore::load_from(&p).unwrap();
    assert_eq!(names(&start), ["Summary", "Standard", "Full"]);
    let (_, s) = ReportStore::update_at(&p, |s| {
        s.duplicate("Summary");
        s.add();
        Ok(s.add())
    })
    .unwrap();
    let all = [
        "Summary",
        "Summary copy",
        "Standard",
        "Full",
        "New Report",
        "New Report 2",
    ];
    assert_eq!(names(&s), all);
    assert_eq!(ReportStore::load_from(&p).unwrap(), s);
    let twice = Template::new(" summary ");
    let refused = ReportStore::update_at(&p, |s| s.save(twice, Some("New Report")));
    let said = "A report called \"summary\" is already kept";
    assert_eq!(refused.unwrap_err(), said);
    let unnamed = ReportStore::update_at(&p, |s| s.save(Template::new(" "), Some("Summary")));
    assert!(unnamed.is_err());
    let (last, s) = ReportStore::update_at(&p, |s| {
        all[..5].iter().try_for_each(|n| s.remove(n))?;
        Ok(s.remove(all[5]))
    })
    .unwrap();
    assert_eq!(last.unwrap_err(), KEEP_ONE);
    assert_eq!(names(&s), ["New Report 2"]);
    let _ = fs::remove_dir_all(&dir);
}

/// The logo is a copy of the shop's own, so the picture it came from can
/// go; a new one takes its place, and Remove leaves no file.
#[test]
fn the_logo_is_a_copy_and_the_one_before_it_goes() {
    let dir = folder("logo");
    let p = dir.join("settings").join(STORE_FILE);
    let from = dir.join("Logo of mine.PNG");
    let copies = || -> Vec<PathBuf> {
        let files = fs::read_dir(p.parent().unwrap()).unwrap().flatten();
        files.map(|f| f.path()).filter(|f| *f != p).collect()
    };
    fs::write(&from, b"\x89PNG one").unwrap();
    set_logo(&p, &from).unwrap();
    fs::remove_file(&from).unwrap();
    assert_eq!(fs::read(&copies()[0]).unwrap(), b"\x89PNG one");
    fs::write(&from, b"\xff\xd8\xff two").unwrap();
    let s = set_logo(&p, &from).unwrap();
    let named = p.with_file_name(s.shop.logo.unwrap());
    assert_eq!(copies(), [named]);
    fs::write(&from, b"GIF89a").unwrap();
    assert!(set_logo(&p, &from).is_err());
    // One byte over the most, its start a PNG's.
    fs::write(&from, b"\x89PNG").unwrap();
    let big = fs::OpenOptions::new().write(true).open(&from).unwrap();
    big.set_len(LOGO_MAX_BYTES + 1).unwrap();
    let why = set_logo(&p, &from).unwrap_err();
    assert_eq!(why, "The logo's file is larger than 20 MB");
    assert_eq!(fs::read(&copies()[0]).unwrap(), b"\xff\xd8\xff two");
    assert_eq!(remove_logo(&p).unwrap().shop.logo, None);
    assert!(copies().is_empty());
    let _ = fs::remove_dir_all(&dir);
}

/// A report prints its ticks among the fields every watch has, in their
/// order. One added to them later isn't ticked; one taken off them isn't
/// printed, and is once it is back.
#[test]
fn a_field_filled_in_later_is_offered_and_not_ticked() {
    let mut report = Template::new("Summary");
    report.tick("Strap", true);
    let words = |report: &Template, listed: &[&str]| {
        let listed: Vec<String> = listed.iter().map(|f| f.to_string()).collect();
        report.printing(&listed).ticked_words()
    };
    let all = ["Strap", "Job Number", "customer", "Lug Width"];
    assert_eq!(words(&report, &all), "Strap, customer, Take Note");
    assert_eq!(words(&report, &all[1..]), "customer, Take Note");
    assert!(report.ticks("strap"), "for when it is back");
    report.tick("customer", false);
    report.tick("strap", false);
    report.take_note = false;
    assert_eq!(words(&report, &all), "None");
}

/// Two copies of the app open: a change made in one is the only thing it
/// changes, so a price taken off in the other stays off (#1866). One the
/// other renamed isn't kept again under its old name.
#[test]
fn a_change_leaves_what_another_copy_changed() {
    let mut s = ReportStore::default();
    s.reports[0].tick("Purchase Price", true);
    let shown = s.reports[0].clone();
    let change = |s: &mut ReportStore, make: fn(&mut Template)| {
        let mut now = shown.clone();
        make(&mut now);
        s.change(&shown, &now)
    };
    change(&mut s, |r| r.tick("Purchase Price", false)).unwrap();
    change(&mut s, |r| r.take_note = false).unwrap();
    change(&mut s, |r| r.table = false).unwrap();
    change(&mut s, |r| r.tick("Strap", true)).unwrap();
    let mut all = Template::new("Summary");
    all.tick("Strap", true);
    (all.take_note, all.table) = (false, false);
    assert_eq!(s.reports[0], all);
    s.reports[0].name = "For the Owner".into();
    assert_eq!(change(&mut s, |r| r.table = false), None);
    assert_eq!(s.reports.len(), 3);
}

/// The reports the app starts with are as the spec has them: one page, one
/// with a page for each take, and one with everything. The take's pages and its photos are kept
/// as they are picked, and a report kept before there were any has neither.
#[test]
fn the_takes_pages_and_photos_are_kept_as_picked() {
    let mut s = ReportStore::default();
    let [summary, standard, full] = &s.reports[..] else {
        panic!("{:?}", s.reports);
    };
    assert_eq!(summary, &Template::new("Summary"));
    assert_eq!(summary.pages_words(), "1 page");
    assert_eq!(standard.pages_words(), "1 page, then 1 for each take");
    assert_eq!(standard.ticked_words(), "Customer, Take Note");
    assert_eq!(full.pages_words(), "1 page, then several for each take");
    assert_eq!(full.ticked_words(), "Customer, Take Note");
    let was = summary.clone();
    let mut now = was.clone();
    (now.take_pages, now.take_photos) = (TakePages::Results, true);
    s.change(&was, &now).unwrap();
    assert_eq!(s.reports[0], now);
    assert_eq!(now.ticked_words(), "Customer, Take Note, Take Photos");
    let long = "1 page, then 1 for each take, then the take's photos";
    assert_eq!(now.pages_words(), long);
    now.watch_photos = true;
    assert!(now.pages_words().ends_with(", then the photos"));
    let text = serde_json::to_string(&now).unwrap();
    assert_eq!(serde_json::from_str::<Template>(&text).unwrap(), now);
    let before: Template = serde_json::from_str(r#"{"name": "Old", "fields": []}"#).unwrap();
    assert_eq!(before.take_pages, TakePages::None);
    assert!(!before.take_photos);
}

/// The footer leaves the page room for the report, and loses nothing typed.
#[test]
fn the_footer_has_six_lines_at_most() {
    assert_eq!(footer_text("Terms\n30\tdays"), "Terms\n30 days");
    assert_eq!(
        footer_text("1\n2\n3\n4\n5\n6\n7\n8"),
        "1\n2\n3\n4\n5\n6 7 8"
    );
}
