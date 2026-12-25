//! Two copies of the app open at once (#4027): each saves the settings
//! changed in it over what the other has saved since, so that neither
//! wipes the other's. Of two changes to one setting, the last saved wins.

use crate::settings::{self, Settings, Whole};
use serde_json::Value;
use std::path::Path;

/// What this copy of the app last read from the settings file or saved.
#[derive(Default)]
pub struct Seen {
    /// The file, while it holds this copy's settings and no other's.
    file: Option<Vec<u8>>,
    ours: Option<Settings>,
}

impl Seen {
    /// `file` as this copy just wrote it, `whole`, its own being `ours`.
    pub fn saved(file: Option<&Path>, whole: &Settings, ours: Settings) -> Seen {
        let alone = value(whole) == value(&ours);
        Seen {
            file: file.filter(|_| alone).and_then(|f| std::fs::read(f).ok()),
            ours: Some(ours),
        }
    }

    /// `file` as the app opened, on the settings `ours`. What they have
    /// that the file didn't, taken from eframe's newer one or mended as
    /// they were read, counts as changed here.
    pub fn opened(file: Option<&Path>, ours: Settings) -> Seen {
        let mut seen = Seen::saved(file, &ours.clone(), ours);
        let read = seen.file.as_ref();
        if let Some(read) = read.and_then(|f| serde_json::from_slice(f).ok()) {
            seen.ours = Some(read);
        }
        seen
    }

    /// `ours` as they are to be saved in `file`: where another copy has
    /// written it since, its settings with those changed in this one over
    /// them.
    pub fn with_others(&self, file: &Path, ours: &Settings) -> Settings {
        let other = std::fs::read(file).ok();
        let other = other.filter(|now| self.file.as_ref() != Some(now));
        let theirs = other.and_then(|now| serde_json::from_slice(&now).ok());
        match (theirs, &self.ours) {
            (Some(theirs), Some(was)) => over(theirs, was, ours).unwrap_or_else(|| ours.clone()),
            _ => ours.clone(),
        }
    }
}

/// The settings that say which layout one bench has: one choice together.
const LAYOUT: [&str; 3] = ["panes", "panes_dragged", "layout"];

/// `theirs`, with each setting that differs between `was` and `ours` as
/// `ours` has it.
fn over(theirs: Settings, was: &Settings, ours: &Settings) -> Option<Settings> {
    let [theirs, was, ours] = [&theirs, was, ours].map(Settings::with_every_station);
    let stations = stations_over(&theirs.stations, &was.stations, &ours.stations)?;
    let merged = changed_over(value(&theirs)?, &value(&was)?, &value(&ours)?);
    let mut s: Settings = serde_json::from_value(merged.into()).ok()?;
    s.put_stations(stations);
    Some(s)
}

fn value(s: &impl serde::Serialize) -> Option<Whole> {
    match serde_json::to_value(s) {
        Ok(Value::Object(v)) => Some(v),
        _ => None,
    }
}

/// The list of names `ours`, a switch each (the microphones whose whine is
/// filtered, say), as it is with `theirs` too: what the other copy added to
/// `was` or took out of it stays so. None where they are no such lists.
fn names_over(theirs: &Value, was: &Value, ours: &Value) -> Option<Value> {
    let names = |v: &Value| -> Option<Vec<String>> { serde_json::from_value(v.clone()).ok() };
    let [theirs, was, mut ours] = [names(theirs)?, names(was)?, names(ours)?];
    ours.retain(|n| theirs.contains(n) || !was.contains(n));
    for n in theirs {
        if !was.contains(&n) && !ours.contains(&n) {
            ours.push(n);
        }
    }
    Some(ours.into())
}

/// `theirs`, with each entry that differs between `was` and `ours` as
/// `ours` has it, or out where it has none; a list of names, name by name.
fn changed_over(mut theirs: Whole, was: &Whole, ours: &Whole) -> Whole {
    let differs = |k: &str| was.get(k) != ours.get(k);
    let layout = LAYOUT.iter().any(|k| differs(k));
    for k in was.keys().chain(ours.keys()) {
        if differs(k) || layout && LAYOUT.contains(&k.as_str()) {
            match ours.get(k) {
                Some(v) => {
                    let names = (theirs.get(k).zip(was.get(k)))
                        .and_then(|(theirs, was)| names_over(theirs, was, v));
                    theirs.insert(k.clone(), names.unwrap_or_else(|| v.clone()))
                }
                None => theirs.remove(k),
            };
        }
    }
    theirs
}

/// The stations, each with what was changed in it here. One added in
/// either copy stays. Where stations went, or both copies added some, the
/// two lists can't be matched, and the list of the copy that changed it
/// last, this one, is kept.
fn stations_over(
    theirs: &[settings::Station],
    was: &[settings::Station],
    ours: &[settings::Station],
) -> Option<Vec<settings::Station>> {
    if was == ours {
        return Some(theirs.to_vec());
    }
    let (n, here) = (was.len(), ours.len());
    if theirs.len() < n || here < n || (theirs.len() > n && here > n) {
        return Some(ours.to_vec());
    }
    let one = |i: usize| -> Option<settings::Station> {
        match (theirs.get(i), was.get(i), ours.get(i)) {
            (Some(t), Some(w), Some(o)) => {
                let merged = changed_over(value(t)?, &value(w)?, &value(o)?);
                serde_json::from_value(merged.into()).ok()
            }
            (t, _, o) => t.or(o).cloned(),
        }
    };
    (0..theirs.len().max(here)).map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Station;
    use crate::settings_file::{open, save};
    use std::path::PathBuf;

    /// Nothing of eframe's is read here.
    struct NoStorage;

    impl eframe::Storage for NoStorage {
        fn get_string(&self, _: &str) -> Option<String> {
            None
        }
        fn set_string(&mut self, _: &str, _: String) {}
        fn flush(&mut self) {}
    }

    /// One copy of the app: its settings, and the file as it saw it last.
    struct Copy {
        s: Settings,
        seen: Seen,
        file: PathBuf,
    }

    impl Copy {
        fn opened(file: &Path) -> Copy {
            let s = open(None, Some(file.into()), None).settings;
            let s = s.unwrap_or_default();
            let seen = Seen::opened(Some(file), s.clone());
            let file = file.into();
            Copy { s, seen, file }
        }

        fn save(&mut self) {
            let whole = self.seen.with_others(&self.file, &self.s);
            save(&mut NoStorage, Some(&self.file), &whole).unwrap();
            self.seen = Seen::saved(Some(&self.file), &whole, self.s.clone());
        }
    }

    fn file(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("otg-together-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("settings.json")
    }

    fn kept(file: &Path) -> Settings {
        open(None, Some(file.into()), None).settings.unwrap()
    }

    fn names(s: &Settings) -> Vec<&str> {
        s.stations.iter().map(|s| s.name.as_str()).collect()
    }

    /// Each copy's changes stay, whichever saves last and however often;
    /// one that changed nothing changes nothing; a setting changed in both
    /// is as the last one has it, and one put back to none is none.
    #[test]
    fn neither_copy_wipes_what_the_other_changed() {
        let f = file("both");
        // With no file yet, as the first two copies ever run.
        let [mut a, mut b, mut idle] = [(); 3].map(|()| Copy::opened(&f));
        a.s.library = Some("/moved".into());
        a.save();
        b.s.no_beat_stop_min = 7;
        b.save();
        a.s.check_updates = !a.s.check_updates;
        a.save();
        idle.save();
        let k = kept(&f);
        assert_eq!(k.library, Some("/moved".into()));
        assert_eq!(k.no_beat_stop_min, 7);
        assert_eq!(k.check_updates, a.s.check_updates);
        b.s.library = Some("/last".into());
        b.save();
        assert_eq!(kept(&f).library, Some("/last".into()));
        a.s.library = None;
        a.save();
        b.save();
        assert_eq!((kept(&f).library, kept(&f).no_beat_stop_min), (None, 7));
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    /// A list of names is kept name by name: whine filtered for one
    /// microphone in each copy is filtered for both, and turned off in one
    /// it stays off (Felix 92 on #4130).
    #[test]
    fn each_name_in_a_list_is_kept() {
        let f = file("names");
        let mut a = Copy::opened(&f);
        a.s.usb_whine_on = vec!["one".into()];
        a.save();
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.usb_whine_on.push("bench".into());
        a.save();
        b.s.usb_whine_on = vec!["two".into()];
        b.save();
        a.save();
        let mut on = kept(&f).usb_whine_on;
        on.sort();
        assert_eq!(on, ["bench", "two"]);
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    /// A station added in one copy stays when the other, which has one
    /// station, saves, and takes the microphone that one picked for its
    /// first; one removed stays away while the other changes none.
    #[test]
    fn a_station_added_in_one_copy_stays() {
        let f = file("stations");
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.put_stations(vec![Station::default(), Station::named(2)]);
        a.save();
        b.save();
        assert_eq!(names(&kept(&f)), ["Station 1", "Station 2"]);
        b.s.device = Some("coreaudio:b".into());
        b.save();
        let k = kept(&f);
        assert_eq!(names(&k), ["Station 1", "Station 2"]);
        assert_eq!(k.stations[0].mic, Some("coreaudio:b".into()));
        assert_eq!(k.device, k.stations[0].mic);
        // Named in the copy that has it, and removed there.
        a.s.stations[1].name = "Left".into();
        a.save();
        b.save();
        assert_eq!(names(&kept(&f)), ["Station 1", "Left"]);
        assert_eq!(kept(&f).device, Some("coreaudio:b".into()));
        a.s.put_stations(vec![Station::default()]);
        a.save();
        b.save();
        assert!(kept(&f).stations.is_empty(), "one alone has no list");
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    /// Alone, a copy writes its settings whole, as before, also over a
    /// file another copy left unreadable.
    #[test]
    fn a_copy_alone_writes_its_settings_whole() {
        let f = file("alone");
        let mut a = Copy::opened(&f);
        a.save();
        std::fs::write(&f, "{").unwrap();
        a.s.no_beat_stop_min = 9;
        a.save();
        assert_eq!(kept(&f).no_beat_stop_min, 9);
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }
}
