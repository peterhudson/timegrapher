use super::*;
use crate::library::{Field, FieldKind};

/// A settings folder of the test's own, empty.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-reports-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A file that can't be read, one of a later version of the app or one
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
        format!(r#"{{"schema": "{SCHEMA}", "reports": [{report}], "colour": 1}}"#),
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

/// With no file there are two reports, Summary and Standard. New Report, Duplicate, a
/// rename and Delete are kept as made; a name another has is refused, and
/// so is deleting the last.
#[test]
fn reports_are_kept_and_the_last_one_stays() {
    let dir = folder("kept");
    let p = dir.join("settings").join(STORE_FILE);
    let names =
        |s: &ReportStore| -> Vec<String> { s.reports.iter().map(|r| r.name.clone()).collect() };
    let start = ReportStore::load_from(&p).unwrap();
    assert_eq!(names(&start), ["Summary", "Standard"]);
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
        all[..4].iter().try_for_each(|n| s.remove(n))?;
        Ok(s.remove(all[4]))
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

/// A report's list offers Customer, what is filled in on any watch, and
/// what is ticked though no watch has it now; and a field filled in later
/// is offered unticked.
#[test]
fn a_field_filled_in_later_is_offered_and_not_ticked() {
    let watch = |fields: &[(&str, &str)]| {
        let mut w = Watch::new("Explorer");
        w.fields = (fields.iter())
            .map(|(label, value)| Field {
                label: label.to_string(),
                kind: FieldKind::Text,
                value: value.to_string(),
            })
            .collect();
        w
    };
    let mut report = Template::new("Summary");
    report.tick("Strap", true);
    let watches = [
        watch(&[("Lug Width", "20"), ("Year", ""), ("Job Number", "12")]),
        watch(&[("job number", "13"), ("Purchase Price", "9100")]),
    ];
    let offered = fields_offered(&watches, &report);
    let names = [
        "Purchase Price",
        "Customer",
        "Job Number",
        "Lug Width",
        "Strap",
    ];
    assert_eq!(offered, names);
    let ticked: Vec<&String> = offered.iter().filter(|f| report.ticks(f)).collect();
    assert_eq!(ticked, ["Customer", "Strap"]);
    assert_eq!(report.ticked_words(), "Customer, Strap, Take Note");
    report.tick("customer", false);
    report.tick("strap", false);
    report.take_note = false;
    assert_eq!(report.ticked_words(), "None");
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
    assert_eq!(s.reports.len(), 2);
}

/// The reports the app starts with are as the spec has them: one page, and
/// one with a page for each take. The take's pages and its photos are kept
/// as they are picked, and a report kept before there were any has neither.
#[test]
fn the_takes_pages_and_photos_are_kept_as_picked() {
    let mut s = ReportStore::default();
    let [summary, standard] = &s.reports[..] else {
        panic!("{:?}", s.reports);
    };
    assert_eq!(summary, &Template::new("Summary"));
    assert_eq!(summary.pages_words(), "1 page");
    assert_eq!(standard.pages_words(), "1 page, then 1 for each take");
    assert_eq!(standard.ticked_words(), "Customer, Take Note");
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
