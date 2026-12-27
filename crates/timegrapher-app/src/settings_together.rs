//! Two copies of the app open at once (#4027): each saves the settings
//! changed in it over what the other has saved since, so that neither
//! wipes the other's. Of two changes to one setting, the last saved wins.

use crate::settings::{self, Settings, Whole, CARDS_KEY, LAYOUT_KEYS};
use crate::steady::View;
use serde_json::Value;
use std::path::Path;

/// The settings that hold several of their own, each kept for itself: a
/// pane's switches, a later station's panes, the card in each USB port and what the
/// pairing screen was closed for.
/// Any other is one choice, as a stand is.
const GROUPS: [&str; 6] = [
    "strip",
    "sound",
    "scope",
    "panes",
    CARDS_KEY,
    "stands_asked",
];

/// `ours` as they are to be saved in `file`: over the settings there, which
/// another copy may have written, those changed in this one since `was`, as
/// this copy last read or saved them.
pub fn with_others(file: &Path, was: Option<&Settings>, ours: &Settings) -> Settings {
    let theirs = std::fs::read(file).ok();
    let theirs = theirs.and_then(|now| serde_json::from_slice(&now).ok());
    let all = theirs.zip(was).and_then(|(t, was)| over(t, was, ours));
    all.unwrap_or_else(|| ours.clone())
}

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

/// The setting `ours` with what the other copy changed in it: a list with
/// an entry for each microphone, calibre or pane is kept entry by entry,
/// and a row of switches switch by switch, but for the maps', of which one
/// is on. What was changed in both is as it is here.
fn merged(theirs: Option<&Value>, was: Option<&Value>, ours: &Value) -> Value {
    if was == Some(ours) {
        return theirs.unwrap_or(ours).clone();
    }
    let (Some(Value::Array(theirs)), Some(Value::Array(was)), Value::Array(now)) =
        (theirs, was, ours)
    else {
        return ours.clone();
    };
    let all = |is: fn(&Value) -> bool| [theirs, was, now].iter().all(|l| l.iter().all(is));
    if all(Value::is_boolean) && theirs.len() == now.len() && was.len() == now.len() {
        let each = (theirs.iter().zip(was)).zip(now);
        return each
            .map(|((t, w), o)| merged(Some(t), Some(w), o))
            .collect();
    }
    if !all(|v| key(v).is_some()) {
        return ours.clone();
    }
    let of = |l: &[Value], v: &Value| l.iter().find(|x| key(x) == key(v)).cloned();
    let stays = |v: &&Value| of(theirs, v).is_some() || of(was, v).is_none();
    let here = (now.iter().filter(stays)).map(|v| match (v, of(theirs, v), of(was, v)) {
        (Value::Array(o), Some(t), Some(w)) => {
            let map = serde_json::from_value(o[0].clone()).is_ok_and(View::is_map);
            let v = match map && w[1] != o[1] {
                true => o[1].clone(),
                false => merged(t.get(1), w.get(1), &o[1]),
            };
            Value::from(vec![o[0].clone(), v])
        }
        _ => v.clone(),
    });
    let added = |v: &&Value| of(was, v).is_none() && of(now, v).is_none();
    here.chain(theirs.iter().filter(added).cloned()).collect()
}

/// What an entry of a list is of: the name it is, or the one it starts
/// with, before what is kept for it.
fn key(entry: &Value) -> Option<&str> {
    match entry {
        Value::Array(pair) if pair.len() == 2 => pair[0].as_str(),
        name => name.as_str(),
    }
}

/// `theirs`, with each entry that differs between `was` and `ours` as
/// `ours` has it ([`merged`]), or out where it has none. The layout is one
/// choice, and one of the [`GROUPS`] is kept the same way.
fn changed_over(mut theirs: Whole, was: &Whole, ours: &Whole) -> Whole {
    let differs = |k: &str| was.get(k) != ours.get(k);
    // A station's own "panes" are a group, not the layout.
    let layout = ours.contains_key("layout") && LAYOUT_KEYS.iter().any(|k| differs(k));
    for k in was.keys().chain(ours.keys()) {
        let whole = layout && LAYOUT_KEYS.contains(&k.as_str());
        match ours.get(k) {
            Some(v) if whole => theirs.insert(k.clone(), v.clone()),
            Some(v) if differs(k) => {
                let group = |v: Option<&Value>| v.and_then(Value::as_object).cloned();
                let of = |v| group(v).unwrap_or_default();
                let v = match group(Some(v)).filter(|_| GROUPS.contains(&k.as_str())) {
                    Some(v) => changed_over(of(theirs.get(k)), &of(was.get(k)), &v).into(),
                    None => merged(theirs.get(k), was.get(k), v),
                };
                theirs.insert(k.clone(), v)
            }
            None if whole || differs(k) => theirs.remove(k),
            _ => None,
        };
    }
    theirs
}

/// The stations, each with what was changed in it here. One added in
/// either copy stays, and one put in another's place is taken whole. Where
/// stations went, both copies added some, or each gave one microphone or
/// stand to another station (#4507), the two lists can't be matched, and the
/// list of the copy that changed it last, this one, is kept.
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
    let another = |s: &settings::Station, w: &settings::Station| s.name != w.name && s.mic != w.mic;
    let one = |i: usize| -> Option<settings::Station> {
        match (theirs.get(i), was.get(i), ours.get(i)) {
            (_, Some(w), Some(o)) if another(o, w) => Some(o.clone()),
            (Some(t), Some(w), _) if another(t, w) => Some(t.clone()),
            (Some(t), Some(w), Some(o)) => {
                let merged = changed_over(value(t)?, &value(w)?, &value(o)?);
                serde_json::from_value(merged.into()).ok()
            }
            (t, _, o) => t.or(o).cloned(),
        }
    };
    let all: Vec<_> = (0..theirs.len().max(here))
        .map(one)
        .collect::<Option<_>>()?;
    let twice = all.iter().enumerate().any(|(i, s)| {
        let same = |t: &settings::Station| {
            (s.mic.is_some() && t.mic == s.mic) || (s.stand.is_some() && t.stand == s.stand)
        };
        all[..i].iter().any(same)
    });
    Some(if twice { ours.to_vec() } else { all })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::Zoom;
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
        seen: Settings,
        file: PathBuf,
    }

    impl Copy {
        fn opened(file: &Path) -> Copy {
            let o = open(None, Some(file.into()), None);
            let s = o.settings.unwrap_or_default();
            let seen = o.read.unwrap_or_else(|| s.clone());
            let file = file.into();
            Copy { s, seen, file }
        }

        fn save(&mut self) {
            let whole = with_others(&self.file, Some(&self.seen), &self.s);
            save(&mut NoStorage, Some(&self.file), &whole).unwrap();
            self.seen = self.s.clone();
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
        // Turned off in the copy that saved first.
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.usb_whine_on.retain(|n| n != "two");
        a.save();
        b.s.usb_whine_on.push("three".into());
        b.save();
        assert_eq!(kept(&f).usb_whine_on, ["bench", "three"]);
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    /// Of a list with an entry for each pane, and of a chart's three
    /// switches, each is kept for itself (Vernon 419 on #4130).
    #[test]
    fn each_panes_switches_are_kept() {
        use crate::steady::View;
        let f = file("switches");
        let mut a = Copy::opened(&f);
        a.s.view.steady_shown = vec![(View::Periods, [true; 3])];
        a.save();
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.view.steady_info_set = vec![(View::Periods, true)];
        a.s.view.steady_shown[0].1[0] = false;
        let was = a.s.view.overlays;
        a.s.view.overlays[0] = !was[0];
        a.save();
        b.s.view.steady_info_set = vec![(View::Cycle, true)];
        b.s.view.steady_shown[0].1[1] = false;
        b.s.view.overlays[1] = !was[1];
        b.save();
        a.save();
        let mut k = kept(&f).view;
        assert_eq!(k.overlays, [!was[0], !was[1], was[2]]);
        assert_eq!(k.steady_shown, [(View::Periods, [false, false, true])]);
        k.steady_info_set.sort();
        assert_eq!(
            k.steady_info_set,
            [(View::Periods, true), (View::Cycle, true)]
        );
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    /// So are those of a second station's bench, and the card last seen in
    /// each USB port (Felix 92 on #4129): one new in each copy, with none
    /// before, and one changed.
    #[test]
    fn a_second_stations_switches_and_each_ports_card_are_kept() {
        let f = file("ports");
        let mut a = Copy::opened(&f);
        let second = Station {
            panes: Some(a.s.view.clone()),
            ..Station::named(2)
        };
        a.s.put_stations(vec![Station::default(), second]);
        a.save();
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        let panes = |c: &mut Copy| c.s.stations[1].panes.clone().unwrap();
        let (mut one, mut two) = (panes(&mut a), panes(&mut b));
        let was = (one.reserve_info, one.positions_info);
        one.reserve_info = !was.0;
        a.s.stations[1].panes = Some(one);
        a.s.mic_cards = [("usb:1-1".into(), "A".into())].into();
        a.save();
        two.positions_info = !was.1;
        b.s.stations[1].panes = Some(two);
        b.s.mic_cards = [("usb:1-2".into(), "B".into())].into();
        b.save();
        a.s.mic_cards.insert("usb:1-1".into(), "C".into());
        a.save();
        let k = kept(&f);
        let panes = k.stations[1].panes.as_ref().unwrap();
        assert_eq!((panes.reserve_info, panes.positions_info), (!was.0, !was.1));
        let cards = [("usb:1-1", "C"), ("usb:1-2", "B")];
        assert_eq!(k.mic_cards, cards.map(|(p, c)| (p.into(), c.into())).into());
        // So is what each copy's pairing screen was closed for (#4657).
        let asked = |key: &str| [(key.to_string(), String::new())].into();
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.stands_asked = asked("serial:A");
        a.save();
        b.s.stands_asked = asked("serial:B");
        b.save();
        assert!(kept(&f).stands_asked.keys().eq(["serial:A", "serial:B"]));
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    /// #4507: so are the switches a pane keeps together, but of the maps one
    /// is on, the last picked.
    #[test]
    fn each_switch_of_a_pane_is_kept_and_one_map() {
        let f = file("nested");
        let mut a = Copy::opened(&f);
        a.s.view.steady_shown = vec![(View::Stft, [true, false, false])];
        a.save();
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        let (strip, sound) = (a.s.view.strip, a.s.view.sound);
        assert_ne!((a.s.view.scope.zoom, a.s.view.scope.ring), (Zoom::Ms5, 7));
        a.s.view.strip.horizontal = !strip.horizontal;
        a.s.view.sound.edges = !sound.edges;
        a.s.view.scope.zoom = Zoom::Ms5;
        a.s.view.steady_shown[0].1 = [false, true, false];
        a.save();
        b.s.view.strip.clock = !strip.clock;
        b.s.view.sound.sounds = !sound.sounds;
        b.s.view.scope.ring = 7;
        b.s.view.steady_shown[0].1 = [false, false, true];
        b.save();
        a.save();
        let k = kept(&f).view;
        assert_eq!(
            (k.strip.horizontal, k.strip.clock),
            (!strip.horizontal, !strip.clock)
        );
        assert_eq!(
            (k.sound.edges, k.sound.sounds),
            (!sound.edges, !sound.sounds)
        );
        assert_eq!((k.scope.zoom, k.scope.ring), (Zoom::Ms5, 7));
        assert_eq!(k.steady_shown, [(View::Stft, [false, false, true])]);
        // One picked in a copy stays when the other turns another pane's
        // switch (Vernon 421 on #4555).
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.view.steady_shown[0].1 = [false, true, false];
        a.save();
        b.s.view.steady_shown.push((View::Periods, [true; 3]));
        b.save();
        let shown = kept(&f).view.steady_shown;
        assert_eq!(shown[0], (View::Stft, [false, true, false]));
        assert_eq!(shown[1], (View::Periods, [true; 3]));
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    /// #4507: a microphone or a stand each copy gave to another station is on
    /// one, the last saved, whose list is kept.
    #[test]
    fn one_microphone_or_stand_is_never_on_two_stations() {
        let on = |i, mic: &str, bus: u8| Station {
            mic: Some(mic.into()),
            stand: serde_json::from_value(serde_json::json!({
                "controller": {"serial": "s"}, "bus_ids": [bus, 9],
            }))
            .ok(),
            ..Station::named(i)
        };
        for (first, last) in [(("c", 1), ("c", 2)), (("c", 3), ("d", 3))] {
            let f = file("twice");
            let mut a = Copy::opened(&f);
            a.s.put_stations(vec![on(1, "a", 1), on(2, "b", 2)]);
            assert!(a.s.stations[0].stand.is_some());
            a.save();
            let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
            a.s.put_stations(vec![on(1, first.0, first.1), on(2, "b", 2)]);
            a.save();
            b.s.put_stations(vec![on(1, "a", 1), on(2, last.0, last.1)]);
            b.save();
            assert_eq!(kept(&f).stations, b.s.stations);
            assert_eq!(kept(&f).device, Some("a".into()));
            let _ = std::fs::remove_dir_all(f.parent().unwrap());
        }
    }

    /// The layout is one choice: the last copy to change any of it has it
    /// whole, never one copy's panes under the other's version.
    #[test]
    fn the_layout_is_kept_whole() {
        let f = file("layout");
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.view.panes_dragged = vec![egui_tiles::TileId::from_u64(1)];
        a.save();
        b.s.view.layout += 1;
        b.save();
        let k = kept(&f).view;
        assert_eq!((k.panes_dragged.len(), k.layout), (0, b.s.view.layout));
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    /// Both copies having added a station, the last saved list is kept,
    /// never one station made of two. A station taken out and another put
    /// in its place isn't mixed with the one the other copy still has.
    #[test]
    fn two_stations_are_never_mixed() {
        let on = |name: &str, mic: &str| Station {
            name: name.into(),
            mic: Some(mic.into()),
            ..Default::default()
        };
        let f = file("mixed");
        let mut a = Copy::opened(&f);
        a.s.put_stations(vec![on("One", "m1"), on("Left", "m2")]);
        a.save();
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.put_stations(vec![on("One", "m1"), on("Right", "m3")]);
        a.save();
        b.s.put_stations(vec![on("One", "m1"), on("Left", "m4")]);
        b.save();
        assert_eq!(kept(&f).stations[1], on("Right", "m3"));
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        b.s.put_stations(vec![on("One", "m5"), on("Right", "m3")]);
        b.s.stations[1].setup_declined = true;
        b.save();
        a.s.stations[1] = on("New", "m6");
        a.save();
        let k = kept(&f).stations;
        assert_eq!(k, [on("One", "m5"), on("New", "m6")]);
        let [mut a, mut b] = [(); 2].map(|()| Copy::opened(&f));
        a.s.stations.push(on("Third", "a"));
        a.save();
        b.s.stations.push(on("Other", "b"));
        b.save();
        assert_eq!(kept(&f).stations, b.s.stations);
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
