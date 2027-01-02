use super::*;
use crate::library::POSITIONS_TEST_FILE;
use everything_page::SEARCHED;
use list_tests::{after, beside, edit, pages as all_pages};
use serde_json::json;

/// The folder of a take of `positions`, each its code and its seconds in
/// turn, and `name` of its own: the amplitude falls by 1° a minute and the
/// rate rises by 3 s/d for each degree, the fourth wheel's minute on it. Its
/// positions' entries are of one file.
fn of(name: &str, positions: &[(&str, f64)]) -> PathBuf {
    let dir = take(&format!("everything-{name}"), &SIX[..1], "{}");
    let end_s: f64 = positions.iter().map(|p| p.1).sum();
    sound(&dir.join("take.wav"), 0.0, end_s);
    let mut toml =
        String::from("bph = 28800\nlift = 52.0\nlift_known = true\ncalibre = \"ETA 2824-2\"\n");
    let mut from = 0.0;
    for (code, len) in positions {
        toml += &entry("take.wav", code, from, from + len);
        from += len;
    }
    std::fs::write(dir.join(crate::take::MANIFEST), toml).unwrap();
    dir
}

/// That watch from `from_s` of its run on, for `len_s`.
fn sound(path: &Path, from_s: f64, len_s: f64) {
    let cfg = SynthConfig {
        duration_s: len_s,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let fell = move |t: f64| (from_s + t) / 60.0;
    let turn = |t: f64| (t / 60.0 * std::f64::consts::TAU).sin();
    let audio = generate(
        &cfg,
        move |t| 290.0 - fell(t),
        move |t| 3.0 * fell(t) + 6.0 * turn(from_s + t),
    );
    crate::audio::write_wav(path, &audio).unwrap();
}

fn entry(file: &str, code: &str, from: f64, to: f64) -> String {
    format!(
        "\n[[recording]]\nfile = \"{file}\"\nposition = \"{code}\"\n\
         start_s = {from:.1}\nend_s = {to:.1}\nsettle_s = 0.0\n"
    )
}

fn plain(dir: &Path) {
    std::fs::remove_file(dir.join(POSITIONS_TEST_FILE)).unwrap();
}

/// What is on the pages of the takes `dirs` after the first, a text each.
fn own(dirs: &[&Path], take_pages: TakePages) -> Vec<String> {
    let report = Template {
        take_pages,
        ..Template::new("Full")
    };
    let shop = Shop::default();
    let about = about(None, &report, &shop);
    let dirs: Vec<PathBuf> = dirs.iter().map(|d| d.to_path_buf()).collect();
    let made = match two_tests::in_order(&dirs) {
        Some(two) => two_tests::read(&two, &about),
        None if dirs.len() == 1 && crate::library::is_positions_test(&dirs[0]) => {
            with_take(&dirs[0], about.names, |s, ctx| {
                read(s, ctx, &dirs[0], &about)
            })
        }
        None => return all_pages(&dirs, &about)[1..].concat(),
    };
    let (title, parts) = made.unwrap();
    let sheet = draw(&title, &parts, &[], (&shop, None), about.paper, &[]);
    let pages = texts(&sheet);
    let all = pages.into_iter().skip(1).flatten().map(|t| t.1);
    // The shop has nothing on a page, so only the foot and the title are
    // between two of them.
    all.collect()
}

fn done(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

fn has(page: &[String], text: &str) -> bool {
    page.iter().any(|t| t == text)
}

/// A position with five minutes of beats has its tests: the cycle put in,
/// with its wheel, and the slope put in, with its sign. One with fewer says
/// how long it was heard. Results has none of it, and what it has comes
/// first.
#[test]
fn a_position_long_enough_has_its_tests_and_a_short_one_says_why() {
    let dir = of("one", &[("DU", 500.0), ("DD", 60.0)]);
    let page = own(&[&dir], TakePages::Everything);
    let results = own(&[&dir], TakePages::Results);
    done(&dir);
    for what in ["Steadiness", "Isochronism", SEARCHED] {
        assert!(has(&page, &format!("{what} in Dial Up")), "{page:#?}");
        assert!(!has(&page, &format!("{what} in Dial Down")), "{page:#?}");
        assert!(!has(&results, &format!("{what} in Dial Up")));
    }
    let same = results.iter().zip(&page).take_while(|(a, b)| a == b);
    assert!(same.count() > results.len() / 2, "the results come first");

    let all = page.join(" ");
    assert!(all.contains("Heard: 1:00 in Dial Down."), "{all}");
    assert!(all.contains(" s (the fourth wheel), "), "{all}");
    for other in ["complication", "timing swing"] {
        assert!(!all.contains(other), "{all}");
    }
    let rows = after(&page, "Wheel", 4);
    assert!(
        rows[0].starts_with("Rate, ") && rows[3] == "fourth wheel",
        "{rows:?}"
    );
    let every: f64 = rows[0][6..].trim_end_matches(" s").parse().unwrap();
    assert!((every - 60.0).abs() < 1.5, "{rows:?}");
    let slope = page.iter().find(|t| t.contains("s/d per degree")).unwrap();
    let slope = slope.trim_start_matches("Rate: ").replace('−', "-");
    let slope: f64 = slope.split(' ').next().unwrap().parse().unwrap();
    assert!((slope + 3.0).abs() < 1.0, "{slope}");
    let counts = after(&page, "Readings of 10 s", 3);
    assert!(
        counts
            .iter()
            .all(|n| (46..=50).contains(&n.parse::<u32>().unwrap())),
        "{counts:?}"
    );
}

/// A take kept as a file every few minutes is one position's, though no file
/// is five minutes long.
#[test]
fn files_of_one_position_are_tested_as_one() {
    let dir = of("files", &[("DU", 200.0)]);
    plain(&dir);
    sound(&dir.join("take2.wav"), 200.0, 200.0);
    edit(&dir, |t| {
        t.to_string() + &entry("take2.wav", "DU", 0.0, 200.0)
    });
    let page = own(&[&dir], TakePages::Everything);
    done(&dir);
    let headed = page
        .iter()
        .filter(|t| *t == "Steadiness in Dial Up")
        .count();
    assert_eq!(headed, 1, "{page:#?}");
    let counts = after(&page, "Readings of 10 s", 1);
    assert!(counts[0].parse::<u32>().unwrap() > 36, "{counts:?}");
}

/// A position recorded on two clock logs can't be read as one: the report is
/// made all the same, and says so.
#[test]
fn a_position_on_two_clocks_says_it_cant_be_read_as_one() {
    let dir = of("clocks", &[("DU", 30.0)]);
    plain(&dir);
    std::fs::copy(dir.join("take.wav"), dir.join("take2.wav")).unwrap();
    for name in ["a.csv", "b.csv"] {
        let rows = (0..40).map(|i| format!("{},{}\n", i * 48_000, 1e9 + f64::from(i)));
        let log = format!("audio_frame,unix_s\n{}", rows.collect::<String>());
        std::fs::write(dir.join(name), log).unwrap();
    }
    edit(&dir, |t| {
        let one = t.to_string() + "clock = \"a.csv\"\n";
        one + &entry("take2.wav", "DU", 0.0, 30.0) + "clock = \"b.csv\"\n"
    });
    let all = own(&[&dir], TakePages::Everything).join(" ");
    done(&dir);
    let said = "No steadiness, isochronism or cycles in Dial Up: its recordings can't be read";
    assert!(all.contains(said), "{all}");
}

/// Each position of a test at two states of wind is tested over the one the
/// report gives, not both joined.
#[test]
fn only_the_state_of_wind_on_the_first_page_is_tested() {
    let dir = of("winds", &[("DU", 330.0), ("DU", 60.0)]);
    edit(&dir, |t| {
        let (first, last) = t.rsplit_once("settle_s = 0.0").unwrap();
        let first = first.replace("settle_s = 0.0", "settle_s = 0.0\nwind_h = 0.0");
        format!("{first}settle_s = 0.0\nwind_h = 24.0{last}")
    });
    let all = own(&[&dir], TakePages::Everything).join(" ");
    done(&dir);
    assert!(all.contains("Heard: 1:00 in Dial Up."), "{all}");
    assert!(!all.contains("Steadiness in"), "{all}");
}

/// A Complication Test's stretches are tested together, and it says so.
#[test]
fn a_complication_test_is_tested_whole() {
    let dir = of(
        "complication",
        &[("DU", 110.0), ("DU", 130.0), ("DU", 110.0)],
    );
    plain(&dir);
    edit(&dir, |t| {
        let mut on = ["off", "on", "off"].iter();
        let of = |part: &str| match part.contains("settle_s") {
            true => format!("{part}complication = \"{}\"\n", on.next().unwrap()),
            false => part.to_string(),
        };
        let parts: Vec<String> = t.split("\n[[recording]]").map(of).collect();
        parts.join("\n[[recording]]")
    });
    let page = own(&[&dir], TakePages::Everything);
    done(&dir);
    assert!(has(&page, "On less Off") || page.join(" ").contains("On less Off"));
    assert!(has(&page, "Steadiness in Dial Up"), "{page:#?}");
    let all = page.join(" ");
    assert!(all.contains("with the complication off and on."), "{all}");
}

/// Two Positions Tests, and a list, have it for each take.
#[test]
fn every_kind_of_report_has_it_for_each_take() {
    let first = of("kinds", &[("DU", 30.0)]);
    let second = beside(
        &first,
        "2026-12-16 21.19 Positions Test",
        &SIX[..1],
        Some(POSITIONS_TEST_FILE),
    );
    let listed = beside(&first, "2026-12-17 21.19 Dial Up", &SIX[..1], None);
    let said = "Steadiness, isochronism and cycles need 5 minutes of beats in one position.";
    let count = |dirs: &[&Path]| {
        let page = own(dirs, TakePages::Everything);
        page.iter().filter(|t| t.starts_with(said)).count()
    };
    assert_eq!(count(&[&first]), 1);
    assert_eq!(count(&[&first, &second]), 2);
    assert_eq!(count(&[&first, &second, &listed]), 3);
    done(&first);
}

/// A run of 420 s the stand turned every 70 s.
fn turned(name: &str) -> PathBuf {
    let dir = of(name, &[("DU", 420.0)]);
    plain(&dir);
    edit(&dir, |t| {
        let whole = t.replace("take.wav", ".");
        whole.replace("start_s = 0.0\nend_s = 420.0\n", "")
    });
    let visit = |i: usize| {
        let (from, to) = (70.0 * i as f64, 70.0 * i as f64 + 65.0);
        let position = ["DU", "DD"][i % 2];
        json!({"position": position, "from_s": from,
            "measure_from_s": from + 5.0, "to_s": to})
    };
    let visits: Vec<_> = (0..6).map(visit).collect();
    let kept = json!({
        "schema": crate::power_reserve::SCHEMA, "started_utc": "2026-12-14T16:00:00Z",
        "position": "DU DD", "sound_kept": true, "ending": "by_hand", "first_beat_s": 0.1,
        "last_beat_s": 419.0, "run_s": 418.9, "hours": [],
        "cycle": {"positions": ["DU", "DD"], "settle_s": 5.0, "each_s": 60.0,
            "visits": visits, "pause_positions": [], "stopped_in": null, "lost_s": null},
    });
    std::fs::write(dir.join(crate::power_reserve::FILE), kept.to_string()).unwrap();
    dir
}

/// A run the stand turned is tested whole, with an isochronism for each
/// position, each turn and its Settle left out.
#[test]
fn a_run_the_stand_turned_is_tested_whole() {
    let dir = turned("turned");
    let page = own(&[&dir], TakePages::Everything);
    done(&dir);
    for heading in [
        "Steadiness",
        "Isochronism in Dial Up",
        "Isochronism in Dial Down",
        SEARCHED,
    ] {
        assert!(has(&page, heading), "{heading}: {page:#?}");
    }
    // Six visits' 60 s, not the 420 s of the take.
    let counts = after(&page, "Readings of 10 s", 1);
    assert!(
        (28..=36).contains(&counts[0].parse::<u32>().unwrap()),
        "{counts:?}"
    );
    let said = "The steadiness and the cycles are of every position together.";
    assert!(page.join(" ").contains(said), "{page:#?}");
}

/// A clock log's correction is in the tested rates once: in a position's,
/// joined on its clock, and in a turned run's, which is not.
#[test]
fn the_tested_rates_are_on_the_takes_clock() {
    let median = |dir: &Path| {
        let page = own(&[dir], TakePages::Everything);
        let median = after(&page, "Median", 1)[0].replace('−', "-");
        median.parse::<f64>().unwrap()
    };
    for dir in [of("clock", &[("DU", 330.0)]), turned("turned-clock")] {
        let before = median(&dir);
        let row = |i: i32| format!("{},{}\n", i * 10, 1e9 + 10.005 * f64::from(i));
        let log = "audio_s,unix_s\n".to_string() + &(0..=42).map(row).collect::<String>();
        std::fs::write(dir.join("clock.csv"), log).unwrap();
        edit(&dir, |t| t.to_string() + "clock = \"clock.csv\"\n");
        let moved = median(&dir) - before;
        done(&dir);
        // 500 parts in a million of a day.
        assert!((moved + 43.2).abs() < 1.5, "{moved}");
    }
}
