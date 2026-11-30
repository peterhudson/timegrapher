use super::*;
use crate::library::{Take, Watch, WatchEntry, POISE_TEST_FILE, POISE_TEST_TEXT, TAKES};
use crate::poise_correction::{back_view_deg, crown_back_deg, screw_split};
use std::fs;
use std::path::Path;

/// A folder of its own for one test, removed after it.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scratch(tag: &str) -> Scratch {
    let d = std::env::temp_dir().join(format!(
        "otg-poise-balance-{tag}-{}-{}",
        std::process::id(),
        crate::library::Watch::new("x").id
    ));
    fs::create_dir_all(&d).unwrap();
    Scratch(d)
}

/// How far apart two places are, either way round, degrees 0 to 180.
fn apart(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

#[test]
fn the_crown_is_at_9h_seen_from_the_back() {
    assert_eq!(crown_back_deg(), 270.0);
}

/// Hugh's amendment on #2672: a heavy spot named "9H at the top" hangs
/// towards the dial's 3H, the crown's side; "3H at the top" the far side.
#[test]
fn a_heavy_spot_with_9h_at_the_top_is_drawn_on_the_crowns_side() {
    let crown = crown_back_deg();
    assert!(apart(back_view_deg(270.0), crown) < 1.0);
    assert!(apart(back_view_deg(90.0), crown) > 179.0);
    // 12H and 6H at the top hang at 6H and 12H, a quarter round from it.
    assert!((apart(back_view_deg(0.0), crown) - 90.0).abs() < 1e-9);
    assert_eq!(back_view_deg(0.0), 180.0);
}

#[test]
fn a_place_on_the_drawing_names_back_to_itself() {
    for i in 0..72 {
        let back = 5.0 * i as f64 + 0.25;
        let named = from_back_view_deg(back);
        assert!((back_view_deg(named) - back).abs() < 1e-9, "{back}");
    }
    // The mirror is not the identity: 30° clockwise from 12H seen from the
    // back hangs lowest with 5H at the top.
    assert_eq!(from_back_view_deg(30.0), 150.0);
}

#[test]
fn screws_start_evenly_spaced_from_12h() {
    assert_eq!(even_screws(4), vec![0.0, 90.0, 180.0, 270.0]);
    let b = Balance::new(Kind::Screws);
    assert_eq!(b.screws_back_deg, even_screws(FIRST_SCREW_COUNT));
    assert!(Balance::new(Kind::PlainRim).screws_back_deg.is_empty());
}

#[test]
fn a_change_of_kind_keeps_the_screws_and_a_plain_rim_drops_them() {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(6).unwrap();
    b.move_screw(1, 75.0);
    b.set_kind(Kind::ScrewsWithWashers);
    assert_eq!(b.screws_back_deg.len(), 6);
    assert_eq!(b.screws_back_deg[1], 75.0);
    b.set_kind(Kind::PlainRim);
    assert!(b.screws_back_deg.is_empty());
    assert!(b.usable());
}

#[test]
fn the_count_is_held_to_its_range_and_resets_the_places() {
    let mut b = Balance::new(Kind::Screws);
    b.move_screw(0, 10.0);
    assert!(b.set_count(1).is_err());
    assert!(b.set_count(25).is_err());
    assert_eq!(b.screws_back_deg.len(), FIRST_SCREW_COUNT);
    b.set_count(2).unwrap();
    assert_eq!(b.screws_back_deg, vec![0.0, 180.0]);
    b.set_count(24).unwrap();
    assert_eq!(b.screws_back_deg.len(), 24);
    let mut rim = Balance::new(Kind::PlainRim);
    assert!(rim.set_count(4).is_err());
}

#[test]
fn a_dragged_screw_wraps_and_ignores_a_place_that_is_not_a_number() {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(4).unwrap();
    b.move_screw(2, -30.0);
    assert_eq!(b.screws_back_deg[2], 330.0);
    b.move_screw(2, f64::NAN);
    assert_eq!(b.screws_back_deg[2], 330.0);
    b.move_screw(9, 10.0);
    assert_eq!(b.screws_back_deg.len(), 4);
}

#[test]
fn only_a_balance_that_can_be_drawn_is_usable() {
    let mut b = Balance::new(Kind::Screws);
    assert!(b.usable());
    b.screws_back_deg = vec![0.0];
    assert!(!b.usable());
    b.screws_back_deg = even_screws(25);
    assert!(!b.usable());
    b.screws_back_deg = vec![0.0, f64::INFINITY];
    assert!(!b.usable());
    let rim = Balance {
        kind: Kind::PlainRim,
        screws_back_deg: vec![0.0, 180.0],
    };
    assert!(!rim.usable());
}

#[test]
fn screws_are_numbered_clockwise_from_the_one_nearest_12h() {
    let mut b = Balance::new(Kind::Screws);
    b.screws_back_deg = vec![90.0, 345.0, 180.0, 20.0];
    // 345 is nearest 12H (15° away); then 20, 90, 180.
    assert_eq!(b.numbers(), vec![3, 1, 4, 2]);
    // Of two as near, the one clockwise of 12H is 1.
    b.screws_back_deg = vec![90.0, 350.0, 180.0, 10.0];
    assert_eq!(b.numbers(), vec![2, 4, 3, 1]);
    b.set_count(4).unwrap();
    assert_eq!(b.numbers(), vec![1, 2, 3, 4]);
    assert!(Balance::new(Kind::PlainRim).numbers().is_empty());
}

#[test]
fn the_screws_nearest_the_heavy_spot_are_those_either_side_of_it() {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(4).unwrap();
    // 12H at the top hangs at 6H, seen from the back: on screw 3.
    assert_eq!(b.heavy_screws(0.0), vec![2]);
    // 4H30 at the top hangs at the dial's 10H30, which is 1H30 seen from
    // the back: between 12H and 3H there.
    let mut both = b.heavy_screws(135.0);
    both.sort();
    assert_eq!(both, vec![0, 1]);
    // 7H30 at the top hangs at the dial's 1H30, 10H30 seen from the back:
    // the mirror puts it on the other side.
    let mut other = b.heavy_screws(225.0);
    other.sort();
    assert_eq!(other, vec![0, 3]);
    assert!(Balance::new(Kind::PlainRim).heavy_screws(0.0).is_empty());
}

#[test]
fn a_split_lands_on_the_stored_screws_with_their_levels() {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(4).unwrap();
    b.move_screw(0, 10.0);
    let named = b.screws_named();
    // A share between the screws at 3H and 6H seen from the back, nearer 3H.
    let w = screw_split(0.8, from_back_view_deg(110.0), &named).unwrap();
    let mut got = b.split_screws(&w);
    got.sort_by_key(|g| g.0);
    let level = |s: f64| Level::of(s);
    let (at3, at6) = if w.first_deg == from_back_view_deg(90.0) {
        (w.first, w.second)
    } else {
        (w.second, w.first)
    };
    assert_eq!(got, vec![(1, level(at3)), (2, level(at6))]);
    // A share on one screw alone gives that screw only.
    let one = screw_split(0.8, named[0], &named).unwrap();
    assert_eq!(b.split_screws(&one), vec![(0, Level::Medium)]);
}

#[test]
fn a_click_snaps_to_the_nearest_screw_within_reach() {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(4).unwrap();
    assert_eq!(b.screw_near(355.0, 10.0), Some(0));
    assert_eq!(b.screw_near(100.0, 15.0), Some(1));
    assert_eq!(b.screw_near(45.0, 10.0), None);
    assert_eq!(b.screw_near(45.0, 45.0), Some(0));
    assert_eq!(Balance::new(Kind::PlainRim).screw_near(0.0, 10.0), None);
}

#[test]
fn each_kind_offers_its_own_trials() {
    assert_eq!(Kind::PlainRim.acts(), &[Act::Removed]);
    assert_eq!(Kind::Screws.acts(), &[Act::TurnedIn, Act::TurnedOut]);
    assert_eq!(
        Kind::ScrewsWithWashers.acts(),
        &[Act::WasherAdded, Act::WasherRemoved]
    );
    let adds: Vec<bool> = [
        Act::Removed,
        Act::TurnedIn,
        Act::TurnedOut,
        Act::WasherAdded,
        Act::WasherRemoved,
    ]
    .iter()
    .map(|a| a.adds())
    .collect();
    assert_eq!(adds, vec![false, false, true, true, false]);
    let words: Vec<&str> = Kind::ALL.iter().map(|k| k.words()).collect();
    assert_eq!(words, vec!["Plain Rim", "Screws", "Screws with Washers"]);
    assert_eq!(Act::WasherRemoved.words(), "Washer Removed");
}

#[test]
fn a_trial_is_refused_where_its_kind_does_not_offer_it() {
    let rim = Balance::new(Kind::PlainRim);
    assert!(KeptTrial::new(0.0, Act::TurnedIn, &rim).is_err());
    assert!(KeptTrial::new(f64::NAN, Act::Removed, &rim).is_err());
    let bad = Balance {
        kind: Kind::Screws,
        screws_back_deg: vec![0.0],
    };
    assert!(KeptTrial::new(0.0, Act::TurnedIn, &bad).is_err());
}

#[test]
fn a_trial_names_its_place_as_a_heavy_spot_and_mirrors_its_screws() {
    let rim = KeptTrial::new(30.0, Act::Removed, &Balance::new(Kind::PlainRim)).unwrap();
    let t = rim.trial();
    assert_eq!(t.place_deg, 150.0);
    assert_eq!(t.balance, poise_correction::Balance::Rim);
    let mut b = Balance::new(Kind::Screws);
    b.set_count(4).unwrap();
    b.move_screw(1, 80.0);
    let out = KeptTrial::new(80.0, Act::TurnedOut, &b).unwrap();
    assert_eq!(
        out.trial().balance,
        poise_correction::Balance::Screws {
            places_deg: vec![180.0, 100.0, 0.0, 270.0],
            adds: true,
        }
    );
    let washer = KeptTrial::new(0.0, Act::WasherRemoved, &{
        let mut w = b.clone();
        w.set_kind(Kind::ScrewsWithWashers);
        w
    })
    .unwrap();
    assert!(matches!(
        washer.trial().balance,
        poise_correction::Balance::Screws { adds: false, .. }
    ));
}

#[test]
fn a_kept_trial_reads_back_and_a_bad_one_is_an_error() {
    let dir = scratch("t1");
    assert_eq!(KeptTrial::read(dir.path()), Ok(None));
    let mut b = Balance::new(Kind::Screws);
    b.set_count(3).unwrap();
    let t = KeptTrial::new(200.0, Act::TurnedIn, &b).unwrap();
    t.write(dir.path()).unwrap();
    assert_eq!(KeptTrial::read(dir.path()), Ok(Some(t.clone())));
    let text = fs::read_to_string(dir.path().join(TRIAL_FILE)).unwrap();
    assert!(text.contains("\"format\": \"timegrapher.poise-trial/1\""));
    assert!(text.contains("\"act\": \"turned_in\""));
    // A second trial on the same take replaces the first.
    let again = KeptTrial::new(10.0, Act::TurnedOut, &b).unwrap();
    again.write(dir.path()).unwrap();
    assert_eq!(KeptTrial::read(dir.path()), Ok(Some(again)));
    for bad in [
        text.replace("poise-trial/1", "poise-trial/2"),
        text.replace("turned_in", "removed"),
        "{".to_string(),
    ] {
        fs::write(dir.path().join(TRIAL_FILE), bad).unwrap();
        assert!(KeptTrial::read(dir.path()).is_err());
    }
}

#[test]
fn a_watch_keeps_its_balance_beside_its_fields() {
    let dir = scratch("t2");
    let mut w = Watch::new("Screwed");
    w.set_field("Make", "Old").unwrap();
    w.full_wind = Some("2026-11-29T10:00:00.000Z".into());
    let mut b = Balance::new(Kind::ScrewsWithWashers);
    b.set_count(4).unwrap();
    b.move_screw(3, 300.5);
    w.set_balance(&b).unwrap();
    let text = toml::to_string_pretty(&w).unwrap();
    fs::write(dir.path().join(crate::library::WATCH_FILE), &text).unwrap();
    let back = Watch::read(dir.path()).unwrap();
    assert_eq!(back, w);
    assert_eq!(back.balance(), Some(b));
    assert!(text.contains("kind = \"screws_with_washers\""), "{text}");
}

#[test]
fn a_watch_with_no_balance_or_one_edited_out_of_range_reads_as_none() {
    let dir = scratch("t3");
    let p = dir.path().join(crate::library::WATCH_FILE);
    fs::write(&p, "id = \"a\"\nname = \"Plain\"\n").unwrap();
    let w = Watch::read(dir.path()).unwrap();
    assert_eq!(w.balance_kept, None);
    assert!(!toml::to_string_pretty(&w).unwrap().contains("balance"));
    fs::write(
        &p,
        "id = \"a\"\nname = \"Odd\"\n\n[balance]\nkind = \"screws\"\nscrews_back_deg = [0.0]\n",
    )
    .unwrap();
    let w = Watch::read(dir.path()).unwrap();
    assert!(w.balance_kept.is_some());
    assert_eq!(w.balance(), None);
}

/// A `[balance]` this build can't read (a kind a later build adds, a
/// wrong type, a key it doesn't know) hides nothing else: the watch
/// reads, its balance is none, and a save writes the table back as it
/// was (Felix 121 on #2690).
#[test]
fn a_balance_this_build_cant_read_keeps_the_watch_and_its_text() {
    let dir = scratch("t3b");
    let p = dir.path().join(crate::library::WATCH_FILE);
    for table in [
        "kind = \"weighted\"\nscrews_back_deg = [0.0, 180.0]\nmass_mg = 3.5\n",
        "kind = 3\n",
        "kind = \"screws\"\nscrews_back_deg = \"x\"\n",
    ] {
        fs::write(
            &p,
            format!("id = \"a\"\nname = \"Later\"\n\n[balance]\n{table}"),
        )
        .unwrap();
        let w = Watch::read(dir.path()).unwrap_or_else(|e| panic!("{table}: {e}"));
        assert_eq!(w.name, "Later");
        assert_eq!(w.balance(), None, "{table}");
        let saved = toml::to_string_pretty(&w).unwrap();
        let again: Watch = toml::from_str(&saved).unwrap();
        assert_eq!(again.balance_kept, w.balance_kept, "{saved}");
        for line in table.lines() {
            let key = line.split(" = ").next().unwrap();
            assert!(saved.contains(&format!("{key} = ")), "{key} in {saved}");
        }
    }
}

/// A watch whose takes, newest first, are those `names`; each named in
/// `poise` is a Dynamic Poise take, and each in `trials` keeps a trial.
fn watch_with(names: &[&str], poise: &[&str], trials: &[&str]) -> (Scratch, WatchEntry) {
    let dir = scratch("t4");
    let takes = names
        .iter()
        .map(|n| {
            let d = dir.path().join(TAKES).join(n);
            fs::create_dir_all(&d).unwrap();
            if poise.contains(n) {
                fs::write(d.join(POISE_TEST_FILE), POISE_TEST_TEXT).unwrap();
            }
            if trials.contains(n) {
                let act = if n.ends_with('s') {
                    Act::TurnedIn
                } else {
                    Act::Removed
                };
                let kind = if n.ends_with('s') {
                    Kind::Screws
                } else {
                    Kind::PlainRim
                };
                KeptTrial::new(0.0, act, &Balance::new(kind))
                    .unwrap()
                    .write(&d)
                    .unwrap();
            }
            Take {
                name: n.to_string(),
                bytes: 0,
                audio: true,
                incomplete: false,
                started_utc: None,
                named_start: None,
                duration_s: None,
                positions: Vec::new(),
                at_end: None,
                power_reserve: None,
                wind_h: None,
            }
        })
        .collect();
    let entry = WatchEntry {
        dir: dir.path().to_path_buf(),
        watch: Watch::new("W"),
        takes,
        photos: Vec::new(),
    };
    (dir, entry)
}

fn take(e: &WatchEntry, name: &str) -> std::path::PathBuf {
    e.dir.join(TAKES).join(name)
}

#[test]
fn the_test_after_a_trial_is_set_against_it() {
    let (_d, e) = watch_with(&["t2", "listen", "t1"], &["t2", "t1"], &["t1"]);
    let got = trial_tests(&e, Some(&take(&e, "t2"))).unwrap().unwrap();
    assert_eq!(got.before, take(&e, "t1"));
    assert_eq!(got.after, Tested::OnShow);
    assert_eq!(got.later, None);
    assert_eq!(got.trial.act, Act::Removed);
    // The trial's own test, and a take that is not a test, have none.
    assert_eq!(trial_tests(&e, Some(&take(&e, "t1"))), Ok(None));
    assert_eq!(trial_tests(&e, Some(&take(&e, "listen"))), Ok(None));
    // A test on the Bench not kept yet is later than t2.
    let new = trial_tests(&e, None).unwrap().unwrap();
    assert_eq!(
        (new.before, new.after, new.later),
        (
            take(&e, "t1"),
            Tested::Kept(take(&e, "t2")),
            Some(Tested::OnShow)
        )
    );
}

#[test]
fn a_new_test_straight_after_its_trial_is_the_after_test() {
    let (_d, e) = watch_with(&["t1"], &["t1"], &["t1"]);
    let got = trial_tests(&e, None).unwrap().unwrap();
    assert_eq!((got.after, got.later), (Tested::OnShow, None));
    let (_d, e) = watch_with(&["t1"], &["t1"], &[]);
    assert_eq!(trial_tests(&e, None), Ok(None));
}

#[test]
fn a_later_test_uses_the_same_trial_and_a_newer_trial_starts_again() {
    let (_d, e) = watch_with(
        &["t4", "t3", "t2", "t1"],
        &["t4", "t3", "t2", "t1"],
        &["t1"],
    );
    let got = trial_tests(&e, Some(&take(&e, "t4"))).unwrap().unwrap();
    assert_eq!(
        (got.before, got.after, got.later),
        (
            take(&e, "t1"),
            Tested::Kept(take(&e, "t2")),
            Some(Tested::OnShow)
        )
    );
    let (_d, e) = watch_with(
        &["t4", "t3s", "t2", "t1"],
        &["t4", "t3s", "t2", "t1"],
        &["t1", "t3s"],
    );
    let got = trial_tests(&e, Some(&take(&e, "t4"))).unwrap().unwrap();
    assert_eq!((got.before, got.later), (take(&e, "t3s"), None));
    assert_eq!(got.trial.act, Act::TurnedIn);
    // The trial's own test still answers the trial before it.
    let own = trial_tests(&e, Some(&take(&e, "t3s"))).unwrap().unwrap();
    assert_eq!(own.before, take(&e, "t1"));
    assert_eq!(own.after, Tested::Kept(take(&e, "t2")));
    assert_eq!(own.later, Some(Tested::OnShow));
}

/// The newest trial can't be read: no answer, and why, naming its take;
/// never the older trial in its place, for that correction was made
/// (Felix 121 on #2690).
#[test]
fn a_trial_that_cant_be_read_stops_the_answer_and_says_so() {
    let (_d, e) = watch_with(&["t3", "t2", "t1"], &["t3", "t2", "t1"], &["t1", "t2"]);
    fs::write(take(&e, "t2").join(TRIAL_FILE), "{").unwrap();
    let why = trial_tests(&e, Some(&take(&e, "t3"))).unwrap_err();
    assert!(
        why.starts_with("The trial kept with t2 can't be read: "),
        "{why}"
    );
    // The test the unread trial followed still answers the one before.
    let own = trial_tests(&e, Some(&take(&e, "t2"))).unwrap().unwrap();
    assert_eq!(own.before, take(&e, "t1"));
}

#[test]
fn a_list_of_take_folders_pairs_as_the_watch_does() {
    let (_d, e) = watch_with(&["t3", "t2", "t1"], &["t3", "t2", "t1"], &["t1"]);
    let folders: Vec<std::path::PathBuf> = ["t3", "t2", "t1"].iter().map(|n| take(&e, n)).collect();
    assert_eq!(
        trial_tests_in(&folders, Some(&take(&e, "t3"))),
        trial_tests(&e, Some(&take(&e, "t3")))
    );
    assert_eq!(
        trial_tests_in(&folders, Some(Path::new("/nowhere"))),
        Ok(None)
    );
}

/// A trial is kept only where the Watches folder may be written, in a
/// take of a watch (Felix 121 on #2690).
#[test]
fn a_trial_is_kept_only_where_the_watches_folder_may_be_written() {
    let dir = scratch("t5");
    let root = dir.path().join("lib");
    let mut lib = Library::create(&root).unwrap();
    let w = lib.add(&Watch::new("Screwed")).unwrap();
    let t = w.join(TAKES).join("t1");
    fs::create_dir_all(&t).unwrap();
    let u = lib.unsorted_dir().unwrap().join("u1");
    fs::create_dir_all(&u).unwrap();
    let trial = KeptTrial::new(90.0, Act::Removed, &Balance::new(Kind::PlainRim)).unwrap();
    assert!(lib.keep_trial(&u, &trial).is_err(), "not into Unsorted");
    assert!(lib
        .keep_trial(&dir.path().join("elsewhere"), &trial)
        .is_err());
    lib.read_only = Some("Another copy of the app has the Watches folder open".into());
    let why = lib.keep_trial(&t, &trial).unwrap_err();
    assert!(why.starts_with("Another copy"), "{why}");
    assert_eq!(KeptTrial::read(&t), Ok(None));
    lib.read_only = None;
    lib.keep_trial(&t, &trial).unwrap();
    assert_eq!(KeptTrial::read(&t), Ok(Some(trial)));
}
