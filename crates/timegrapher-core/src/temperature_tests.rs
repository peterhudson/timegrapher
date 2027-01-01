//! A temperature typed in: what can be, its words, and its place in the
//! take's `session.json`.

use super::*;
use std::fs;
use std::path::PathBuf;

pub(super) fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("tg-temperature-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn t(c: f64) -> Temperature {
    Temperature::typed(c).unwrap()
}

#[test]
fn a_typed_temperature_is_kept_to_a_tenth_from_minus_40_to_125() {
    assert_eq!(typed_c(22.46), Ok(22.5));
    assert_eq!(typed_c(-40.0), Ok(-40.0));
    assert_eq!(typed_c(125.0), Ok(125.0));
    assert!(typed_c(-0.01).unwrap().is_sign_positive(), "never -0");
    for c in [-40.1, 125.1, f64::NAN, f64::INFINITY] {
        let why = typed_c(c).unwrap_err();
        assert_eq!(why, "temperature must be from -40 to 125 °C", "{c}");
        assert_eq!(Temperature::typed(c), None, "{c}");
    }
}

/// One figure for one temperature, the lowest and highest for several, how
/// many of the readings it is of where some have none, and nothing at all
/// where none has.
#[test]
fn its_words() {
    assert_eq!(t(22.5).line(), "Temperature: 22.5 °C, typed in.");
    assert_eq!(t(21.0).words(), "21.0 °C, typed in");
    let line = |all: &[Option<Temperature>]| over(all).map(|t| t.line());
    assert_eq!(line(&[]), None);
    assert_eq!(line(&[None, None]), None);
    assert_eq!(
        line(&[Some(t(22.5)), Some(t(22.5))]).unwrap(),
        "Temperature: 22.5 °C, typed in."
    );
    for (first, then) in [(23.0, 21.5), (21.5, 23.0)] {
        assert_eq!(
            line(&[Some(t(first)), Some(t(then))]).unwrap(),
            "Temperature: 21.5 to 23.0 °C, typed in."
        );
    }
    assert_eq!(
        line(&[Some(t(22.5)), None, None]).unwrap(),
        "Temperature: 22.5 °C, typed in, for 1 of 3 readings."
    );
    assert_eq!(field_words(Some(t(22.5))), "Typed 22.5 °C");
    assert_eq!(field_words(None), "Temp \u{2014}");
    assert_eq!(hover_words(Some(t(-5.0))), "Temperature -5.0 °C, typed in");
    assert_eq!(hover_words(None), "Temperature not given");
}

/// Set, changed and cleared in the take's file, every other key kept; a
/// take with no such file is refused, never passed over in silence, but
/// clears.
#[test]
fn a_saved_take_is_given_one_changed_and_cleared() {
    let d = dir("set");
    assert!(!can_keep(&d));
    assert_eq!(set_typed(&d, Some(22.5)), Err(NOT_KEPT.to_string()));
    assert_eq!(set_typed(&d, None), Ok(()));
    assert!(!d.join(take::RECORD).exists());

    let text = "{\n  \"watch\": \"Pepsi\",\n  \"later_key\": [1, 2]\n}\n";
    fs::write(d.join(take::RECORD), text).unwrap();
    assert!(can_keep(&d));
    assert_eq!(of_take(&d), None);
    set_typed(&d, None).unwrap();
    let now = || fs::read_to_string(d.join(take::RECORD)).unwrap();
    assert_eq!(now(), text, "nothing to clear");
    set_typed(&d, Some(22.46)).unwrap();
    assert_eq!(of_take(&d), Temperature::typed(22.5));
    set_typed(&d, Some(-3.0)).unwrap();
    assert_eq!(of_take(&d), Temperature::typed(-3.0));
    assert!(set_typed(&d, Some(200.0)).is_err());
    assert_eq!(of_take(&d), Temperature::typed(-3.0), "a slip changes none");
    set_typed(&d, None).unwrap();
    assert_eq!(of_take(&d), None);
    let v: serde_json::Value = serde_json::from_str(&now()).unwrap();
    assert_eq!(v["watch"], "Pepsi");
    assert_eq!(v["later_key"], serde_json::json!([1, 2]));
    let _ = fs::remove_dir_all(&d);
}

/// A sound file listed by name has its folder's, and a take whose
/// positions are in folders of their own has each one's, how many it is of
/// where some have none, and one typed for it in every folder; never
/// written where a folder is not in the take (Vernon on #4818).
#[test]
fn a_take_of_folders_has_each_ones() {
    let d = dir("folders");
    let keep = |of: &str, text: &str| {
        fs::create_dir_all(d.join(of)).unwrap();
        fs::write(d.join(of).join(take::RECORD), text).unwrap();
    };
    let list = |files: [(&str, &str); 2]| {
        let toml =
            files.map(|(f, p)| format!("[[recording]]\nfile = \"{f}\"\nposition = \"{p}\"\n"));
        fs::write(d.join("take").join(take::MANIFEST), toml.concat()).unwrap();
    };
    keep("take", "{\"typed_temperature_c\": 19.0}");
    assert_eq!(of_entry(&d.join("take"), "a.flac"), Some(t(19.0)));
    fs::remove_file(d.join("take").join(take::RECORD)).unwrap();
    keep("take/a", "{\"typed_temperature_c\": 22.5}");
    keep("take/b", "{}");
    let whole = d.join("take");
    list([("a", "DU"), ("b", "DD")]);
    let given = Given::of_take(&whole);
    let words = given.over.unwrap().words();
    assert_eq!(words, "22.5 °C, typed in, for 1 of 2 readings");
    assert_eq!(given.at(Position::CH), Some(t(22.5)));
    assert_eq!(given.at(Position::CB), None);
    assert!(can_keep(&whole));
    set_typed(&whole, Some(20.0)).unwrap();
    assert_eq!(of_take(&whole), Some(t(20.0)));
    assert_eq!(in_folder(&whole.join("b")), Some(t(20.0)));
    set_typed(&whole, None).unwrap();
    assert_eq!(of_take(&whole), None);

    keep("other", "{}");
    list([("a", "DU"), ("../other", "DD")]);
    assert!(!can_keep(&whole));
    assert!(set_typed(&whole, Some(20.0)).is_err());
    assert_eq!(in_folder(&whole.join("a")), None);
    let _ = fs::remove_dir_all(&d);
}

/// A value that can't be one is none, in the reader and in the library's
/// list, which keeps the take.
#[test]
fn a_value_that_cant_be_one_is_ignored() {
    let d = dir("bad");
    for bad in ["\"warm\"", "null", "126", "-1e300", "[22.5]", "true"] {
        let text = format!("{{\"{TYPED_KEY}\": {bad}, \"duration_s\": 60.0}}");
        fs::write(d.join(take::RECORD), text).unwrap();
        assert_eq!(of_take(&d), None, "{bad}");
    }
    let lib = d.join("Timegrapher Data");
    let made = crate::library::Library::create(&lib).unwrap();
    drop(made);
    let takes = lib
        .join(crate::library::UNSORTED)
        .join(crate::library::TAKES);
    for (name, value) in [("Good", "22.5"), ("Bad", "999")] {
        let take = takes.join(name);
        fs::create_dir_all(&take).unwrap();
        fs::write(take.join("a.flac"), b"").unwrap();
        fs::write(
            take.join(take::MANIFEST),
            "[[recording]]\nfile = \".\"\nposition = \"DU\"\n",
        )
        .unwrap();
        let text = format!("{{\"{TYPED_KEY}\": {value}, \"duration_s\": 60.0}}");
        fs::write(take.join(take::RECORD), text).unwrap();
    }
    let read = crate::library::Library::read(&lib).unwrap();
    let of = |name: &str| {
        let all = &read.unsorted.takes;
        let t = all.iter().find(|t| t.name == name).expect("listed");
        t.temperature
    };
    assert_eq!(of("Good"), Temperature::typed(22.5));
    assert_eq!(of("Bad"), None);
    let _ = fs::remove_dir_all(&d);
}

/// One position's figure typed for the whole take goes into the others
/// too.
#[test]
fn one_given_to_some_goes_into_the_rest() {
    let d = dir("rest");
    for (of, text) in [("a", "{\"typed_temperature_c\": 22.5}"), ("b", "{}")] {
        fs::create_dir_all(d.join(of)).unwrap();
        fs::write(d.join(of).join(take::RECORD), text).unwrap();
    }
    let list = "[[recording]]\nfile = \"a\"\nposition = \"DU\"\n[[recording]]\nfile = \"b\"\nposition = \"DD\"\n";
    fs::write(d.join(take::MANIFEST), list).unwrap();
    set_typed(&d, Some(22.5)).unwrap();
    assert_eq!(of_take(&d), Some(t(22.5)), "both");
    let _ = fs::remove_dir_all(&d);
}

/// Watches says how many of a take's readings a temperature is of.
#[test]
fn the_library_says_how_many() {
    let lib = dir("many").join("Timegrapher Data");
    drop(crate::library::Library::create(&lib).unwrap());
    let d = lib
        .join(crate::library::UNSORTED)
        .join(crate::library::TAKES)
        .join("Two");
    for (of, text) in [("a", "{\"typed_temperature_c\": 22.5}"), ("b", "{}")] {
        fs::create_dir_all(d.join(of)).unwrap();
        fs::write(d.join(of).join("a.flac"), b"").unwrap();
        fs::write(d.join(of).join(take::RECORD), text).unwrap();
    }
    let list = "[[recording]]\nfile = \"a\"\nposition = \"DU\"\n[[recording]]\nfile = \"b\"\nposition = \"DD\"\n";
    fs::write(d.join(take::MANIFEST), list).unwrap();
    let read = crate::library::Library::read(&lib).unwrap();
    let given = read.unsorted.takes[0].temperature.unwrap();
    assert_eq!(given.words(), "22.5 °C, typed in, for 1 of 2 readings");
    let _ = fs::remove_dir_all(lib.parent().unwrap());
}
