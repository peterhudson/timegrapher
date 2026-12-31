//! A temperature typed in: what can be, its words, and its place in the
//! take's `session.json`.

use super::*;
use std::fs;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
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
    let line = |all: &[Option<Temperature>]| line_over(all);
    assert_eq!(line(&[]), None);
    assert_eq!(line(&[None, None]), None);
    assert_eq!(
        line(&[Some(t(22.5)), Some(t(22.5))]).unwrap(),
        "Temperature: 22.5 °C, typed in."
    );
    assert_eq!(
        line(&[Some(t(23.0)), Some(t(21.5))]).unwrap(),
        "Temperature: 21.5 to 23.0 °C, typed in."
    );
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
