use super::*;
use crate::library::{Take, Watch, WatchEntry, POISE_TEST_FILE, TAKES};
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
        timing_screws: Vec::new(),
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
    assert_eq!(
        words,
        vec![
            "Plain Rim",
            "Screws",
            "Screws with Washers",
            "Nuts",
            "Turning Weights"
        ]
    );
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
        timing_screws: Vec::new(),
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
                fs::write(
                    d.join(POISE_TEST_FILE),
                    crate::poise_test::Mark::new(None, None, std::path::Path::new("")).text(),
                )
                .unwrap();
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
                by_position: false,
                complication_test: None,
                at_end: None,
                power_reserve: None,
                wind_h: None,
                notes: None,
                plan_run: None,
                stand_notes: Vec::new(),
                temperature: None,
            }
        })
        .collect();
    let entry = WatchEntry {
        dir: dir.path().to_path_buf(),
        watch: Watch::new("W"),
        takes,
        photos: Vec::new(),
        plan_runs: Vec::new(),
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

/// Nuts (Microstella) and turning weights (Gyromax) start from their
/// sourced counts, evenly spaced, and offer their own trials (Norm 92 on
/// #2704, R1, R2, R5): a nut moved out and a weight's slot turned in add.
#[test]
fn nuts_and_turning_weights_start_from_their_counts_and_offer_their_trials() {
    assert_eq!(
        Balance::new(Kind::Nuts).screws_back_deg,
        even_screws(FIRST_NUT_COUNT)
    );
    assert_eq!(FIRST_NUT_COUNT, 4);
    assert_eq!(
        Balance::new(Kind::TurningWeights).screws_back_deg,
        even_screws(FIRST_WEIGHT_COUNT)
    );
    assert_eq!(FIRST_WEIGHT_COUNT, 8);
    assert_eq!(Kind::Nuts.acts(), &[Act::MovedIn, Act::MovedOut]);
    assert_eq!(
        Kind::TurningWeights.acts(),
        &[Act::SlotTurnedOut, Act::SlotTurnedIn]
    );
    let adds: Vec<bool> = [
        Act::MovedIn,
        Act::MovedOut,
        Act::SlotTurnedOut,
        Act::SlotTurnedIn,
    ]
    .iter()
    .map(|a| a.adds())
    .collect();
    assert_eq!(adds, vec![false, true, false, true]);
    assert_eq!(Kind::Nuts.count_words(), "Nut Count");
    assert_eq!(Kind::TurningWeights.part(), ("weight", "weights"));
    assert_eq!(Act::SlotTurnedIn.words(), "Slot Turned In");
    for k in Kind::ALL {
        for a in k.acts() {
            assert!(Kind::ALL.iter().filter(|o| o.acts().contains(a)).count() == 1);
        }
    }
}

/// A change to a kind with other parts starts them again, evenly spaced
/// at that kind's count; screws with or without washers keep theirs.
#[test]
fn a_change_to_other_parts_starts_them_evenly() {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(6).unwrap();
    b.set_kind(Kind::Nuts);
    assert_eq!(b.screws_back_deg, even_screws(4));
    b.move_screw(1, 80.0);
    b.set_kind(Kind::TurningWeights);
    assert_eq!(b.screws_back_deg, even_screws(8));
    b.set_kind(Kind::Screws);
    assert_eq!(b.screws_back_deg, even_screws(FIRST_SCREW_COUNT));
    b.set_kind(Kind::PlainRim);
    assert!(b.screws_back_deg.is_empty() && b.usable());
    let mut n = Balance::new(Kind::Nuts);
    n.set_count(6).unwrap();
    assert_eq!(n.screws_back_deg.len(), 6);
}

/// A weight is never turned part way as a trial, nor a nut given a
/// screw's or washer's act: each is refused, made or read (R5).
#[test]
fn a_part_turn_or_another_kinds_act_is_refused() {
    let w = Balance::new(Kind::TurningWeights);
    let n = Balance::new(Kind::Nuts);
    assert!(KeptTrial::new(0.0, Act::TurnedIn, &w).is_err());
    assert!(KeptTrial::new(0.0, Act::MovedOut, &w).is_err());
    assert!(KeptTrial::new(0.0, Act::WasherAdded, &n).is_err());
    assert!(KeptTrial::new(0.0, Act::SlotTurnedIn, &n).is_err());
    let dir = scratch("t9");
    let t = KeptTrial::new(45.0, Act::SlotTurnedOut, &w).unwrap();
    t.write(dir.path()).unwrap();
    assert_eq!(KeptTrial::read(dir.path()), Ok(Some(t)));
    let text = fs::read_to_string(dir.path().join(TRIAL_FILE)).unwrap();
    assert!(text.contains("\"act\": \"slot_turned_out\""), "{text}");
    assert!(text.contains("\"kind\": \"turning_weights\""), "{text}");
    for bad in [
        text.replace("slot_turned_out", "slot_turned_part"),
        text.replace("slot_turned_out", "moved_in"),
    ] {
        fs::write(dir.path().join(TRIAL_FILE), bad).unwrap();
        assert!(KeptTrial::read(dir.path()).is_err());
    }
}

/// Each kind's trial reaches the correction as its own balance, its
/// places named as a heavy spot is and whether it added.
#[test]
fn nuts_and_weights_reach_the_correction_as_their_own_kinds() {
    let n = KeptTrial::new(90.0, Act::MovedOut, &Balance::new(Kind::Nuts)).unwrap();
    assert_eq!(
        n.trial().balance,
        poise_correction::Balance::Nuts {
            places_deg: vec![180.0, 90.0, 0.0, 270.0],
            adds: true,
        }
    );
    let w = KeptTrial::new(0.0, Act::SlotTurnedOut, &Balance::new(Kind::TurningWeights)).unwrap();
    assert!(matches!(
        w.trial().balance,
        poise_correction::Balance::TurningWeights { adds: false, ref places_deg }
            if places_deg.len() == 8
    ));
}

/// Timing screws (#2704 item 3) are marked only on screwed balances, and
/// at least two poising screws are left; a new count or a kind without
/// them clears them; one out of range, twice, or on nuts is not usable.
#[test]
fn timing_screws_are_marked_on_screws_only_and_leave_two_to_poise_on() {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(4).unwrap();
    b.set_timing(1, true).unwrap();
    b.set_timing(3, true).unwrap();
    assert_eq!(b.timing_screws, vec![1, 3]);
    assert_eq!(b.poising(), vec![0, 2]);
    assert!(b.set_timing(0, true).is_err());
    assert!(b.set_timing(9, true).is_err());
    // Marked again, the list is unchanged.
    b.set_timing(1, true).unwrap();
    assert_eq!(b.timing_screws, vec![1, 3]);
    b.set_timing(3, false).unwrap();
    assert_eq!(b.timing_screws, vec![1]);
    b.set_kind(Kind::ScrewsWithWashers);
    assert_eq!(b.timing_screws, vec![1]);
    assert!(b.usable());
    for bad in [vec![4], vec![1, 1], vec![2, 1], vec![0, 1, 2]] {
        let mut odd = b.clone();
        odd.timing_screws = bad.clone();
        assert!(!odd.usable(), "{bad:?}");
    }
    let mut nuts = b.clone();
    nuts.kind = Kind::Nuts;
    assert!(!nuts.usable());
    b.set_count(6).unwrap();
    assert!(b.timing_screws.is_empty());
    // Out of range is refused while poising screws are plenty.
    assert!(b.set_timing(6, true).is_err());
    assert!(b.timing_screws.is_empty());
    b.set_timing(2, true).unwrap();
    b.set_kind(Kind::Nuts);
    assert!(b.timing_screws.is_empty());
    for k in [Kind::Nuts, Kind::TurningWeights, Kind::PlainRim] {
        assert!(Balance::new(k).set_timing(0, true).is_err(), "{k:?}");
    }
}

/// A timing screw is never named by the heavy spot, split onto, snapped
/// to for a trial, or a trial's place: the correction skips it.
#[test]
fn the_correction_never_uses_a_timing_screw() {
    let mut b = Balance::new(Kind::Screws);
    b.set_count(8).unwrap();
    // A heavy spot at 40° seen from the back lies between the screws at
    // 0° and 45°; with 45° a timing screw, between 0° and 90°.
    let bearing = from_back_view_deg(40.0);
    let mut lit = b.heavy_screws(bearing);
    lit.sort();
    assert_eq!(lit, vec![0, 1]);
    b.set_timing(1, true).unwrap();
    let mut lit = b.heavy_screws(bearing);
    lit.sort();
    assert_eq!(lit, vec![0, 2]);
    assert_eq!(b.screw_near(44.0, 10.0), Some(1));
    assert_eq!(b.poising_near(44.0, 10.0), None);
    assert_eq!(b.poising_near(44.0, 50.0), Some(0));
    let named = b.screws_named();
    let w = screw_split(1.0, named[1], &named).unwrap();
    assert!(b.split_screws(&w).is_empty());
    let why = KeptTrial::new(45.0, Act::TurnedOut, &b).unwrap_err();
    assert!(why.contains("screw 2 is a timing screw"), "{why}");
    // Nearer the timing screw than any poising screw, 2° off it, is
    // refused too (Hugh 79 on #2722); nearer a poising screw is not.
    for off in [43.0, 47.0, 25.0] {
        assert!(KeptTrial::new(off, Act::TurnedOut, &b).is_err(), "{off}");
    }
    assert_eq!(b.timing_at(21.0), None);
    assert!(KeptTrial::new(21.0, Act::TurnedOut, &b).is_ok());
    let t = KeptTrial::new(90.0, Act::TurnedOut, &b).unwrap();
    let poise_correction::Balance::Screws { places_deg, .. } = t.trial().balance else {
        panic!("{:?}", t.trial());
    };
    assert_eq!(places_deg.len(), 7);
    assert!(!places_deg.contains(&from_back_view_deg(45.0)));
    // A kept trial whose place is a timing screw is not one this build
    // can use.
    let dir = scratch("t10");
    t.write(dir.path()).unwrap();
    let text = fs::read_to_string(dir.path().join(TRIAL_FILE)).unwrap();
    let on_timing = text.replace(
        &format!("\"place_deg\": {:?}", t.place_deg),
        &format!("\"place_deg\": {:?}", from_back_view_deg(45.0)),
    );
    assert_ne!(on_timing, text);
    fs::write(dir.path().join(TRIAL_FILE), on_timing).unwrap();
    assert!(KeptTrial::read(dir.path()).is_err());
}

/// A watch keeps its timing screws in `[balance]` and reads them back.
#[test]
fn a_watch_keeps_its_timing_screws() {
    let dir = scratch("t11");
    let mut w = Watch::new("Timed");
    let mut b = Balance::new(Kind::Screws);
    b.set_count(6).unwrap();
    b.set_timing(0, true).unwrap();
    b.set_timing(3, true).unwrap();
    w.set_balance(&b).unwrap();
    let text = toml::to_string_pretty(&w).unwrap();
    assert!(text.contains("timing_screws = ["), "{text}");
    fs::write(dir.path().join(crate::library::WATCH_FILE), &text).unwrap();
    assert_eq!(Watch::read(dir.path()).unwrap().balance(), Some(b));
    let mut n = Watch::new("Nuts");
    n.set_balance(&Balance::new(Kind::Nuts)).unwrap();
    let text = toml::to_string_pretty(&n).unwrap();
    assert!(
        text.contains("kind = \"nuts\"") && !text.contains("timing"),
        "{text}"
    );
}

fn calibre_balance(kind: &str, count: u8) -> crate::calibres::CalibreBalance {
    crate::calibres::CalibreBalance {
        kind: kind.into(),
        count,
        sources: Vec::new(),
    }
}

/// A calibre's sourced balance (#2704 item 1) gives its kind with its
/// count evenly spaced from 12H, none a timing screw; a kind this build
/// doesn't know, or a count it can't draw, gives none.
#[test]
fn a_calibres_balance_is_its_kind_and_count_evenly_spaced() {
    for (kind, want) in [
        ("screws", Kind::Screws),
        ("nuts", Kind::Nuts),
        ("turning_weights", Kind::TurningWeights),
    ] {
        let b = Balance::of_calibre(&calibre_balance(kind, 6)).unwrap();
        assert_eq!(b.kind, want);
        assert_eq!(b.screws_back_deg, even_screws(6));
        assert!(b.timing_screws.is_empty() && b.usable());
    }
    assert_eq!(Kind::of_calibre("plain_rim"), None, "no row names a rim");
    assert_eq!(Kind::of_calibre("Screws"), None);
    assert_eq!(Balance::of_calibre(&calibre_balance("gyro", 4)), None);
    assert_eq!(Balance::of_calibre(&calibre_balance("nuts", 1)), None);
    assert_eq!(Balance::of_calibre(&calibre_balance("nuts", 25)), None);
}

/// Harold's rule on #2704: the watch's own `[balance]` always wins; with
/// none, its calibre's sourced kind and count (a family name finds the
/// row); with neither, or a calibre with no sourced balance, or one of
/// the user's own, a plain rim.
#[test]
fn a_watch_starts_from_its_own_balance_else_its_calibres() {
    let user = crate::calibre_store::UserCalibres::default();
    let mut w = Watch::new("W");
    assert_eq!(
        of_watch(&w, &user),
        (Balance::new(Kind::PlainRim), StartsFrom::Nothing)
    );
    w.calibre = Some("Rolex 3135".into());
    let (b, from) = of_watch(&w, &user);
    assert_eq!((b.kind, b.screws_back_deg.len()), (Kind::Nuts, 4));
    assert_eq!(from, StartsFrom::Calibre("Rolex 3135".into()));
    w.calibre = Some("324".into());
    let (b, from) = of_watch(&w, &user);
    assert_eq!((b.kind, b.screws_back_deg.len()), (Kind::TurningWeights, 4));
    assert_eq!(from, StartsFrom::Calibre("Patek Philippe 324 S C".into()));
    w.calibre = Some("ETA 2824-2".into());
    assert_eq!(of_watch(&w, &user).1, StartsFrom::Nothing);
    // The watch's own, though the calibre gives one.
    w.calibre = Some("Rolex 3135".into());
    let mut own = Balance::new(Kind::Screws);
    own.set_count(10).unwrap();
    w.set_balance(&own).unwrap();
    assert_eq!(of_watch(&w, &user), (own, StartsFrom::Watch));
    // One the user added under the same name gives none.
    let mut user = crate::calibre_store::UserCalibres::default();
    user.put_custom(crate::calibre_store::CustomCalibre {
        name: "Rolex 3135".into(),
        maker: None,
        aliases: Vec::new(),
        bph: None,
        lift_angle_deg: None,
        escape_teeth: None,
        escapement: None,
        wheels: Vec::new(),
        notes: None,
    });
    w.balance_kept = None;
    assert_eq!(of_watch(&w, &user).1, StartsFrom::Nothing);
}

#[test]
fn an_unread_test_or_watches_folder_is_said_in_one_set_of_words() {
    assert_eq!(
        super::tests_unread("t1: no session.toml"),
        "Couldn't read the tests the trial rests on: t1: no session.toml"
    );
    assert_eq!(
        super::watches_unread("W: no library.toml"),
        "Couldn't read the Watches folder: W: no library.toml"
    );
}

/// A reading in `position` at `wind_h` with a rate and its ±, as a
/// session gives one.
fn wind_reading(
    position: crate::session::Position,
    wind_h: Option<f64>,
) -> crate::session::Reading {
    let s = crate::scenarios::steady_red(330.0, 0.0, 7);
    let log = crate::scenarios::beat_log(&s, 7);
    let mut m = crate::session::measure(&log, None, 0.0, log.duration_s);
    m.rate_s_per_day = Some(1.0);
    m.amplitude_deg = Some(280.0);
    let c = m.confidence.as_mut().unwrap();
    c.rate.se = Some(0.5);
    c.amplitude.se = Some(1.0);
    crate::session::Reading {
        label: String::new(),
        position,
        wind_h,
        date: None,
        notes: None,
        duration_s: log.duration_s,
        bph: 28_800,
        bph_set: None,
        bph_set_from: None,
        run: None,
        complication: None,
        measurement: m,
        cycles: Vec::new(),
        shape: None,
        reference: None,
        temperature: None,
    }
}

/// Only the upright positions a heavy spot is fitted over count: a dial
/// reading at another wind leaves a test at one wind one test, and an
/// upright one at another wind makes it two (Trevor 179 on #2760).
#[test]
fn only_upright_positions_decide_whether_a_test_spans_two_winds() {
    use crate::poise_correction::Test;
    use crate::session::Position as P;
    let upright = [P::H12, P::H3, P::H6, P::H9, P::H1h30];
    let mut rs: Vec<_> = upright
        .iter()
        .map(|&p| wind_reading(p, Some(0.0)))
        .collect();
    rs.push(wind_reading(P::CH, Some(24.0)));
    assert_eq!(super::winds_mixed(&rs, Test::After), None);
    rs.push(wind_reading(P::H4h30, Some(24.0)));
    assert_eq!(
        super::winds_mixed(&rs, Test::Before).as_deref(),
        Some(
            "Can't say how much to correct: the test before the trial holds upright positions at \
             more than one state of wind, so it is not one test."
        )
    );
}

/// A take read as one table says its winds by its session file's entries:
/// those at the upright positions read, and no others (#3427).
#[test]
fn a_takes_winds_are_its_entries_at_the_upright_positions_read() {
    use crate::poise_correction::Test;
    use crate::session::Position as P;
    let mut read: Vec<_> = [P::H12, P::H3, P::H6, P::H9]
        .iter()
        .map(|&p| wind_reading(p, None))
        .collect();
    read[3].measurement.rate_s_per_day = None;
    let take = |entries: &[(&str, f64)]| -> crate::session::Manifest {
        let text: String = entries
            .iter()
            .map(|(p, h)| {
                format!("[[recording]]\nfile = \"a.flac\"\nposition = \"{p}\"\nwind_h = {h:?}\n")
            })
            .collect();
        toml::from_str(&text).unwrap()
    };
    let mixed = |e: &[(&str, f64)]| super::take_winds_mixed(&read, &take(e), Test::Later);
    assert_eq!(mixed(&[("12H", 5.0), ("3H", 5.0), ("6H", 5.0)]), None);
    // The dial's, and 9H with no rate, don't count.
    assert_eq!(mixed(&[("12H", 5.0), ("CH", 24.0), ("9H", 24.0)]), None);
    let why = mixed(&[("12H", 5.0), ("3H", 5.0), ("6H", 24.0)]).expect("two winds");
    assert!(why.contains("more than one state of wind"), "{why}");
}
