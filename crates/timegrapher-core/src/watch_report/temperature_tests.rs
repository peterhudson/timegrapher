use super::*;
use crate::library::POSITIONS_TEST_FILE;
use list_tests::{after, beside, edit};

/// `dir`'s take given a log of `c`, a row each 10 s from 5 s on.
fn log(dir: &Path, c: &[f64]) {
    let rows = c.iter().zip(0..);
    let rows = rows.map(|(c, i)| format!("{}.00,{c:.2}\n", 10 * i + 5));
    let text = format!("take_s,temperature_c\n{}", rows.collect::<String>());
    std::fs::write(dir.join(crate::temperature::log::FILE), text).unwrap();
}

/// `dir`'s take given one typed in.
fn typed(dir: &Path, c: f64) {
    std::fs::write(dir.join(crate::take::RECORD), "{}").unwrap();
    crate::temperature::set_typed(dir, Some(c)).unwrap();
}

/// Every text of the report on `takes` with a page for each, page by page.
fn pages(takes: &[PathBuf]) -> Vec<Vec<String>> {
    let report = Template {
        take_pages: TakePages::Results,
        ..Template::new("Standard")
    };
    let shop = Shop::default();
    let about = about(None, &report, &shop);
    let (title, parts) = match (takes, two_tests::in_order(takes)) {
        (_, Some(two)) => two_tests::read(&two, &about),
        ([dir], _) if crate::library::is_positions_test(dir) => {
            with_take(dir, about.names, |s, ctx| read(s, ctx, dir, &about))
        }
        _ => list::read(takes, &about),
    }
    .unwrap();
    let sheet = draw(&title, &parts, &[], (&shop, None), about.paper, &[]);
    let text = |page: Vec<(f32, String)>| page.into_iter().map(|t| t.1).collect();
    texts(&sheet).into_iter().map(text).collect()
}

const MOVEMENT: &str = "28,800 bph · lift angle 52°";

/// The date line ends with the lowest and highest logged as the positions
/// shown were measured, not between them nor in another state of wind, and
/// the take's own page has the same. One typed in says so; with none the page
/// has no word of it.
#[test]
fn a_tests_date_line_ends_with_its_temperature() {
    let stops = [
        ("DU", Some(9.0)),
        ("DD", Some(4.0)),
        ("DU", Some(3.0)),
        ("DD", Some(1.0)),
    ];
    let dir = take("warm", &stops, "{}");
    edit(&dir, |t| {
        let mut parts = t.split("settle_s = 0.0\n");
        let first = parts.next().unwrap().to_string();
        let wind = [0.0, 0.0, 24.0, 24.0].iter().zip(parts);
        let t = wind.fold(first, |t, (h, part)| {
            format!("{t}settle_s = 0.0\nwind_h = {h:.1}\n{part}")
        });
        t.replace("start_s = 75.0", "start_s = 80.0")
    });
    let date = "Positions Test 24 h after winding · 15 December 2026, 9:19 pm";
    let says = |temperature: &str| {
        let pages = pages(std::slice::from_ref(&dir));
        assert_eq!(pages.len(), 2, "{pages:#?}");
        let line = |page: &[String], start: &str| {
            let line = page.iter().find(|t| t.starts_with(start));
            line.unwrap_or_else(|| panic!("{page:#?}")).clone()
        };
        assert_eq!(line(&pages[0], date), format!("{date}{temperature}"));
        assert_eq!(line(&pages[0], MOVEMENT), MOVEMENT);
        assert_eq!(line(&pages[1], date), date, "in large letters");
        let own = format!("{MOVEMENT}{temperature}");
        assert_eq!(line(&pages[1], MOVEMENT), own);
    };
    says("");
    typed(&dir, -2.5);
    says(" · −2.5 °C (typed in)");
    // The first five rows are at full wind, and the eighth is as it settled.
    let full = [10.0, 11.0, 12.0, 11.0, 10.0];
    log(
        &dir,
        &[&full[..], &[22.44, 22.6, 40.0, 22.9, 22.5]].concat(),
    );
    says(" · 22.4 to 22.9 °C");
    // In a list too, where it has a line.
    let (report, shop) = (Template::new("Summary"), Shop::default());
    let listed = list::read(std::slice::from_ref(&dir), &about(None, &report, &shop));
    let (title, parts) = listed.unwrap();
    let sheet = draw(&title, &parts, &[], (&shop, None), Paper::Letter, &[]);
    let list = texts(&sheet).concat();
    assert!(list.iter().any(|t| t.1 == "22.4 to 22.9 °C"), "{list:#?}");
    // And beside another test.
    let kept = Some(POSITIONS_TEST_FILE);
    let later = beside(&dir, "2026-12-16 21.25 Positions Test", &stops[..2], kept);
    let two = pages(&[later, dir.clone()]).concat();
    let line = "15 December 2026, 9:19 pm, 24 h after winding · 22.4 to 22.9 °C";
    assert!(two.iter().any(|t| t == line), "{two:#?}");
    log(&dir, &[&full[..], &[22.4, 22.4]].concat());
    says(" · 22.4 °C (for 1 of 2 readings)");
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// Each of two tests has its own at the end of its line, and no change is
/// given between them.
#[test]
fn each_of_two_tests_has_its_own_temperature() {
    let first = take("warm-two", &SIX[..3], "{}");
    let kept = Some(POSITIONS_TEST_FILE);
    let second = beside(&first, "2026-12-16 21.25 Positions Test", &SIX[..3], kept);
    log(&first, &[21.0, 21.5]);
    typed(&second, 25.0);
    let pages = pages(&[second, first.clone()]);
    let all = pages[0].join("\n");
    let first_line = "15 December 2026, 9:19 pm · 21.0 to 21.5 °C (for 1 of 3 readings)";
    assert!(pages[0].iter().any(|t| t == first_line), "{all}");
    let second_line = "16 December 2026, 9:25 pm · 25.0 °C (typed in)";
    assert!(pages[0].iter().any(|t| t.starts_with(second_line)), "{all}");
    assert_eq!(all.matches("°C").count(), 2, "{all}");
    assert!(pages[1].contains(&format!(
        "{MOVEMENT} · 21.0 to 21.5 °C (for 1 of 3 readings)"
    )));
    assert!(pages[2].contains(&format!("{MOVEMENT} · 25.0 °C (typed in)")));
    let _ = std::fs::remove_dir_all(first.parent().unwrap());
}

/// In a list each take's is under it, after the lift angle where that is
/// there too: a Power Reserve Test's and a take with no beat's as well, and
/// nothing under a take with none.
#[test]
fn each_take_of_a_list_has_its_own_temperature_under_it() {
    let test = take("warm-list", &SIX[..2], "{}");
    log(&test, &[22.0, 22.1, 22.2, 22.3]);
    let other = |name: &str, rate| beside(&test, name, &[("DU", rate)], None);
    let reserve = other("2026-12-14 08.00 Reserve", Some(3.0));
    let results = serde_json::json!({
        "schema": crate::power_reserve::SCHEMA, "started_utc": "2026-12-14T16:00:00Z",
        "position": "DU", "sound_kept": true, "ending": "by_hand",
        "first_beat_s": 0.1, "last_beat_s": 24.0, "run_s": 23.9,
    });
    let file = reserve.join(crate::power_reserve::FILE);
    std::fs::write(file, results.to_string()).unwrap();
    log(&reserve, &[18.0, 19.0]);
    let silent = other("2026-12-13 08.00 Dial Up", None);
    typed(&silent, 20.0);
    let none = other("2026-12-12 08.00 Dial Up", Some(3.0));
    let lift = other("2026-12-11 08.00 Dial Up", Some(3.0));
    typed(&lift, 21.0);
    let of = |takes: &[&PathBuf]| pages(&takes.iter().map(|d| (*d).clone()).collect::<Vec<_>>());

    let all = of(&[&test, &reserve, &silent, &none]);
    let list = &all[0];
    let under = |date: &str| {
        let from = list.iter().position(|t| t.starts_with(date)).expect(date);
        let own = list[from + 1..].iter();
        let own = own.take_while(|t| !t.contains("Dec 2026,") && *t != "About the readings");
        own.filter(|t| t.contains("°C"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(under("15 Dec"), ["22.0 to 22.3 °C"], "{list:#?}");
    assert_eq!(under("14 Dec"), ["18.0 to 19.0 °C"], "{list:#?}");
    assert_eq!(under("13 Dec"), ["20.0 °C (typed in)"], "{list:#?}");
    assert!(under("12 Dec").is_empty(), "{list:#?}");
    let reserve = list.iter().find(|t| t.starts_with("Power Reserve"));
    assert_eq!(after(list, reserve.unwrap(), 2)[1], "18.0 to 19.0 °C");

    // At two lift angles each take says its own before it.
    edit(&lift, |t| t.replace("lift = 52.0", "lift = 50.0"));
    let all = of(&[&test, &lift]);
    assert!(all[0].contains(&"lift angle 52° · 22.0 to 22.3 °C".into()));
    assert!(all[0].contains(&"lift angle 50° · 21.0 °C (typed in)".into()));
    let own = "28,800 bph · lift angle 50° · 21.0 °C (typed in)";
    assert!(all[2].iter().any(|t| t == own), "{all:#?}");
    let _ = std::fs::remove_dir_all(test.parent().unwrap());
}

/// A take that no test made has that of the position its figures are of, each
/// time it was listed in it, in the list and on its own page: nothing where
/// only another position's was logged.
#[test]
fn a_plain_takes_temperature_is_of_the_position_of_its_figures() {
    let (up, down) = (("DU", Some(9.0)), ("CD", Some(4.0)));
    let first = take("warm-plain", &SIX[..2], "{}");
    let two = beside(&first, "2026-12-14 08.00 Two", &[up, down], None);
    let three = beside(&first, "2026-12-13 08.00 Three", &[up, down, up], None);
    let says = |dir: &PathBuf, temperature: &[&str]| {
        for page in pages(std::slice::from_ref(dir)) {
            let own = page.iter().filter(|t| t.contains("°C"));
            let own: Vec<_> = own.map(|t| t.trim_start_matches(MOVEMENT)).collect();
            let own: Vec<_> = own.iter().map(|t| t.trim_start_matches(" · ")).collect();
            assert_eq!(own, temperature, "{page:#?}");
        }
    };
    let logged = [20.0, 20.1, 22.0, 22.1, 22.2, 25.0, 25.1];
    log(&two, &logged[..5]);
    says(&two, &["22.0 to 22.2 °C"]);
    log(&two, &logged[..2]);
    says(&two, &[]);
    log(&three, &logged);
    says(&three, &["20.0 to 25.1 °C"]);
    log(&three, &logged[..2]);
    says(&three, &["20.0 to 20.1 °C (for 1 of 2 readings)"]);
    let _ = std::fs::remove_dir_all(first.parent().unwrap());
}
