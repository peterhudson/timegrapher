//! `settings.json`, the settings in a file of the app's own, beside
//! `clocks.json`. eframe empties its file (`app.ron`) before it writes it
//! again, so a full disk can leave that empty or cut short (#4001); this
//! one is written beside itself and moved into place, so a save that fails
//! leaves the settings kept before it whole.

use crate::settings::{self, Settings};
use std::path::{Path, PathBuf};
use timegrapher_core::{clockstore, library, recorder};

/// Where the settings are kept.
pub fn path() -> Option<PathBuf> {
    clockstore::config_dir().map(|d| d.join("settings.json"))
}

/// The settings as the app starts.
#[derive(Default)]
pub struct Opened {
    pub settings: Option<Settings>,
    /// Those in the app's own file as it was read here.
    pub read: Option<Settings>,
    /// Where to keep them: none where a file that can't be read is still
    /// in the way, so it is never written over.
    pub file: Option<PathBuf>,
    /// What to tell the person of a file that couldn't be read.
    pub said: Option<String>,
}

/// The settings kept in `file`, else in eframe's `storage`, which it read
/// from the file `eframes`. One that can't be read is moved aside, never
/// written over, and named.
pub fn open(
    storage: Option<&dyn eframe::Storage>,
    file: Option<PathBuf>,
    eframes: Option<&Path>,
) -> Opened {
    let mut o = Opened {
        file,
        ..Opened::default()
    };
    let read = o.file.as_deref().map_or(Ok(None), read);
    let ahead = storage.and_then(|s| s.get_string(AHEAD));
    let ahead = ahead.as_deref().filter(|a| ["true", UNREAD].contains(a));
    let newer = storage.filter(|_| ahead.is_some()).and_then(settings::load);
    // Settings that didn't come from the ones in the app's own file, which
    // are not written over: eframe's file was lost and v1.2 started afresh
    // on it, or the last run couldn't read the app's own (#4292).
    let apart = match &read {
        Ok(Some(_)) if storage.is_some_and(settings::by_v1_2_alone) => {
            Some("An older version of the app started afresh, and its settings are used")
        }
        Ok(Some(whole)) if ahead == Some(UNREAD) && newer.is_some() && !same(&newer, whole) => {
            Some("The app couldn't open them last time, and the settings kept since are used")
        }
        _ => None,
    };
    o.settings = match &read {
        Ok(Some(whole)) => newer.or_else(|| settings::load_over(storage, whole.clone())),
        _ => storage.and_then(settings::load),
    };
    if let Some(why) = apart {
        let old = o.put_aside();
        o.said = Some(format!("{why}.\n{old}"));
        return o;
    }
    let whole = read.as_ref().ok().cloned().flatten();
    o.read = whole.and_then(|w| settings::load_over(None, w));
    let mut said = Vec::new();
    if let Err(why) = &read {
        crate::applog::error(&format!("The settings couldn't be read: {why}"));
        said.push(o.put_aside());
    }
    // eframe says nothing of a file it can't read: it is there, and gave no
    // settings. Its next save would empty it.
    if let Some(p) = eframes.filter(|p| o.settings.is_none() && p.exists()) {
        said.push(kept_words(p, &aside(p)));
    }
    if !said.is_empty() {
        let found = match o.settings {
            Some(_) => "The app opened on its second copy of them",
            None => {
                "Your stations, panes and Watches folder start afresh, and need setting up \
                 again. Your takes are not touched"
            }
        };
        o.said = Some(format!("{found}.\n{}", said.join("\n")));
    }
    o
}

impl Opened {
    /// Move the app's own file aside: where it is now. One that can't be
    /// moved is never written over.
    fn put_aside(&mut self) -> String {
        let Some(file) = self.file.take() else {
            return String::new();
        };
        let kept = aside(&file);
        let words = kept_words(&file, &kept);
        self.file = kept.is_ok().then_some(file);
        words
    }
}

/// Whether `s` is what the app's own file holds, `whole`, but for the cards
/// remembered: eframe's copy has only those of the microphones in use.
fn same(s: &Option<Settings>, whole: &settings::Whole) -> bool {
    let value = |s: Option<Settings>| {
        let mut s = s?;
        s.mic_cards.clear();
        serde_json::to_value(s).ok()
    };
    value(s.clone()) == value(settings::load_over(None, whole.clone()))
}

/// Where the unread `file` now is, moved aside or not.
fn kept_words(file: &Path, kept: &std::io::Result<PathBuf>) -> String {
    match kept {
        Ok(p) => format!("The old file is kept as\n{}", p.display()),
        Err(e) => format!("{} couldn't be moved aside: {e}.", file.display()),
    }
}

/// The settings in `file`; none with no file there.
fn read(file: &Path) -> Result<Option<settings::Whole>, String> {
    let text = match recorder::read_settled(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let failed = |e: serde_json::Error| format!("{}: {e}", file.display());
    let whole: settings::Whole = serde_json::from_str(&text).map_err(failed)?;
    serde_json::from_value::<Settings>(whole.clone().into()).map_err(failed)?;
    Ok(Some(whole))
}

/// Move `file` aside under a name of its own, "settings unread 2026-12-25
/// 00.55.12.json", so one kept before is never written over.
fn aside(file: &Path) -> std::io::Result<PathBuf> {
    let part = |s: Option<&std::ffi::OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    let now = chrono::Local::now().format("%Y-%m-%d %H.%M.%S");
    let name = format!(
        "{} unread {now}.{}",
        part(file.file_stem()),
        part(file.extension())
    );
    let to = file.with_file_name(name);
    recorder::rename_settled(file, &to)?;
    Ok(to)
}

/// The entry in eframe's storage that says its settings are newer than the
/// app's own file, as "true" or [`UNREAD`].
const AHEAD: &str = "timegrapher-settings-ahead";

/// [`AHEAD`] where the app's own file was neither read nor moved aside in
/// that run: what it holds may be nowhere else.
const UNREAD: &str = "unread";

/// Keep `s` in both files. A full disk can refuse the app's own, which
/// needs room for a second copy, and take eframe's, emptied first: that
/// one then says it is ahead, and is read at the next start.
pub fn save(
    storage: &mut dyn eframe::Storage,
    file: Option<&Path>,
    s: &Settings,
) -> Result<(), String> {
    let kept = file.map_or(Ok(()), |f| keep(f, s));
    let ahead = match (file, &kept) {
        (None, _) => UNREAD,
        (_, Err(_)) => "true",
        _ => "false",
    };
    storage.set_string(AHEAD, ahead.into());
    settings::store(storage, s);
    kept
}

/// Keep `s` in `file`, where it has changed.
fn keep(file: &Path, s: &Settings) -> Result<(), String> {
    // Through a value, so the same settings are always the same text.
    let text = serde_json::to_value(s)
        .and_then(|v| serde_json::to_string_pretty(&v))
        .map_err(|e| e.to_string())?;
    if std::fs::read(file).is_ok_and(|kept| kept == text.as_bytes()) {
        return Ok(());
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    library::write_atomic(file, text.as_bytes())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// eframe's storage, and the folder both files are in.
    #[derive(Default)]
    struct Entries(std::collections::HashMap<String, String>);

    impl eframe::Storage for Entries {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn flush(&mut self) {}
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("otg-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn named(name: &str) -> Settings {
        let station = |name: &str, n| settings::Station {
            name: name.into(),
            ..settings::Station::named(n)
        };
        Settings {
            stations: vec![station("Bench Left", 1), station(name, 2)],
            library: Some("/watches".into()),
            ..Settings::default()
        }
    }

    fn second(o: &Opened) -> Option<&str> {
        Some(&o.settings.as_ref()?.stations.get(1)?.name)
    }

    /// The files in `dir` moved aside.
    fn asides(dir: &Path) -> Vec<PathBuf> {
        let files = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
        files
            .filter(|p| p.to_string_lossy().contains(" unread "))
            .collect()
    }

    /// eframe's file emptied by a full disk, or left as it was before the
    /// last changes, costs nothing: the app's own is whole.
    #[test]
    fn eframes_file_cut_short_costs_no_setting() {
        let dir = folder("cut");
        let (file, eframes) = (dir.join("settings.json"), dir.join("app.ron"));
        let mut old = Entries::default();
        settings::store(&mut old, &named("Before"));
        keep(&file, &named("Bench Right")).unwrap();
        std::fs::write(&eframes, "").unwrap();
        for storage in [Entries::default(), old] {
            let o = open(Some(&storage), Some(file.clone()), Some(&eframes));
            assert_eq!(second(&o), Some("Bench Right"));
            assert_eq!((o.said, o.file), (None, Some(file.clone())));
        }
        assert!(asides(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One that can't be read and can't be moved aside either is never
    /// written over. (Its name leaves no room for the longer one.)
    #[test]
    fn an_unread_file_that_cannot_be_moved_is_left_as_it_is() {
        let dir = folder("stuck");
        let file = dir.join(format!("{}.json", "s".repeat(240)));
        std::fs::write(&file, "{").unwrap();
        let mut storage = Entries::default();
        let o = open(Some(&storage), Some(file.clone()), None);
        assert_eq!(o.file, None);
        assert!(o.said.unwrap().contains("couldn't be moved aside"));
        save(&mut storage, o.file.as_deref(), &named("Later")).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Used in v1.3, changed in v1.2.1, and back in v1.3: v1.2.1 knows only
    /// its entry in eframe's file, and what it changed there wins over the
    /// older `settings.json`, once. From the next save v1.3's own wins.
    #[test]
    fn what_v1_2_1_changed_wins_over_an_older_settings_file() {
        let dir = folder("back");
        let file = dir.join("settings.json");
        let mut eframes = Entries::default();
        super::save(&mut eframes, Some(&file), &named("Bench Right")).unwrap();
        // v1.2.1 moves the Watches folder and renames a station.
        let mut v: serde_json::Value = serde_json::from_str(&eframes.0[settings::KEY]).unwrap();
        v["library"] = "/newer".into();
        v["stations"][1]["name"] = "Newer".into();
        eframes.0.insert(settings::KEY.into(), v.to_string());
        let back = open(Some(&eframes), Some(file.clone()), None);
        assert_eq!(second(&back), Some("Newer"));
        let mut s = back.settings.unwrap();
        assert_eq!(s.library, Some("/newer".into()));
        super::save(&mut eframes, Some(&file), &s).unwrap();
        // Changed in v1.3 again, eframe's copy left behind by a full disk.
        s.library = Some("/newest".into());
        keep(&file, &s).unwrap();
        let again = open(Some(&eframes), Some(file.clone()), None);
        assert_eq!(again.settings.unwrap().library, Some("/newest".into()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A full disk that takes eframe's file and refuses the app's own, as
    /// it needs room for two (Felix 88 on #4001): the change is in
    /// eframe's, and is there at the next start, until the app's own is
    /// saved again.
    #[test]
    fn a_change_only_eframes_file_took_is_not_lost() {
        let dir = folder("ahead");
        let file = dir.join("settings.json");
        let mut eframes = Entries::default();
        save(&mut eframes, Some(&file), &named("Before")).unwrap();
        // Refused: its folder is a file for now.
        let away = dir.with_extension("away");
        timegrapher_core::recorder::rename_settled(&dir, &away).unwrap();
        std::fs::write(&dir, "").unwrap();
        assert!(save(&mut eframes, Some(&file), &named("Changed")).is_err());
        std::fs::remove_file(&dir).unwrap();
        timegrapher_core::recorder::rename_settled(&away, &dir).unwrap();
        let o = open(Some(&eframes), Some(file.clone()), None);
        assert_eq!((second(&o), &o.said), (Some("Changed"), &None));
        save(&mut eframes, Some(&file), &named("After")).unwrap();
        // eframe's left behind this time.
        keep(&file, &named("Last")).unwrap();
        let o = open(Some(&eframes), Some(file), None);
        assert_eq!(second(&o), Some("Last"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The app's own file held by another program as the app opens: what is
    /// changed in that run is in eframe's alone, and there at the next start.
    #[test]
    fn a_run_without_its_own_file_is_not_lost() {
        let dir = folder("held");
        let file = dir.join("settings.json");
        let mut eframes = Entries::default();
        save(&mut eframes, Some(&file), &named("Before")).unwrap();
        save(&mut eframes, None, &named("Changed")).unwrap();
        let o = open(Some(&eframes), Some(file), None);
        assert_eq!(second(&o), Some("Changed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The app's own file held as the app opens, with eframe's copy lost:
    /// that run starts afresh, and what it keeps wins at the next start.
    /// The settings before it are moved aside whole and named, once, and
    /// are read again where they are put back (#4292).
    #[test]
    fn good_settings_a_run_could_not_open_are_kept_aside() {
        let dir = folder("unopened");
        let file = dir.join("settings.json");
        keep(&file, &named("Bench Right")).unwrap();
        let was = std::fs::read(&file).unwrap();
        let mut eframes = Entries::default();
        save(&mut eframes, None, &named("Afresh")).unwrap();
        let o = open(Some(&eframes), Some(file.clone()), None);
        assert_eq!((second(&o), &o.file), (Some("Afresh"), &Some(file.clone())));
        let kept = asides(&dir);
        assert_eq!(std::fs::read(&kept[0]).unwrap(), was);
        let said = o.said.unwrap();
        assert!(said.contains(&kept[0].display().to_string()), "{said}");
        save(&mut eframes, Some(&file), &named("Later")).unwrap();
        let o = open(Some(&eframes), Some(file.clone()), None);
        assert_eq!((second(&o), &o.said), (Some("Later"), &None));
        recorder::rename_settled(&kept[0], &file).unwrap();
        let o = open(Some(&eframes), Some(file.clone()), None);
        assert_eq!((second(&o), &o.said), (Some("Bench Right"), &None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With eframe's copy whole and nothing changed in the run that
    /// couldn't open the app's own, nothing is moved or said. The hidden
    /// panes and the dragged dividers are sets, in another order at each
    /// start, and only the app's own file has the card of a port no longer
    /// used (Felix 96 and Vernon 421 on #4313).
    #[test]
    fn a_run_that_changed_nothing_moves_nothing_aside() {
        let dir = folder("unchanged");
        let file = dir.join("settings.json");
        let mut s = crate::app::TimegrapherApp::with_devices(Vec::new(), None).settings();
        s.view.panes_dragged = [2, 1, 3].map(egui_tiles::TileId::from_u64).into();
        let mut whole = serde_json::to_value(&s).unwrap();
        let hidden = whole.pointer_mut("/panes/tiles/invisible").unwrap();
        let hidden = hidden.as_array_mut().unwrap();
        assert!(hidden.len() > 1 && hidden.is_sorted_by_key(|t| t.as_u64()));
        hidden.reverse();
        whole["panes_dragged"].as_array_mut().unwrap().reverse();
        whole["mic_cards"] = serde_json::json!({"alsa:usb:1-1": "Unused"});
        std::fs::write(&file, whole.to_string()).unwrap();
        let mut eframes = Entries::default();
        save(&mut eframes, None, &s).unwrap();
        let o = open(Some(&eframes), Some(file.clone()), None);
        assert_eq!((&o.said, &o.file), (&None, &Some(file.clone())));
        assert!(file.exists() && asides(&dir).is_empty());
        // One pane hidden or shown is a change.
        whole["panes"]["tiles"]["invisible"]
            .as_array_mut()
            .unwrap()
            .pop();
        std::fs::write(&file, whole.to_string()).unwrap();
        let o = open(Some(&eframes), Some(file.clone()), None);
        assert!(o.said.is_some() && asides(&dir).len() == 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// eframe's file lost, then v1.2 run: what v1.2 wrote is used, and the
    /// settings before it are kept aside and named.
    #[test]
    fn settings_v1_2_started_afresh_on_leave_the_old_ones_aside() {
        let dir = folder("afresh");
        let file = dir.join("settings.json");
        keep(&file, &named("Bench Right")).unwrap();
        let was = std::fs::read(&file).unwrap();
        let mut eframes = Entries::default();
        settings::store(&mut eframes, &named("Afresh"));
        eframes.0.retain(|k, _| k == settings::KEY);
        let o = open(Some(&eframes), Some(file.clone()), None);
        assert_eq!(second(&o), Some("Afresh"));
        let kept = asides(&dir);
        assert_eq!(std::fs::read(&kept[0]).unwrap(), was);
        let said = o.said.unwrap();
        assert!(said.contains(&kept[0].display().to_string()), "{said}");
        assert_eq!(o.file, Some(file));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A settings file that can't be read is kept aside, whatever is in
    /// it, and named; eframe's copy stands in for it where that is whole.
    #[test]
    fn a_file_that_cannot_be_read_is_kept_aside_and_named() {
        let mut whole = Entries::default();
        settings::store(&mut whole, &named("Bench Right"));
        for (what, cut, storage, found) in [
            ("cut", &b"{\"stations\": ["[..], whole, Some("Bench Right")),
            ("not text", &[0xff, 0xfe][..], Entries::default(), None),
            (
                "not settings",
                b"{\"stations\": 3}",
                Entries::default(),
                None,
            ),
        ] {
            let dir = folder("aside");
            let file = dir.join("settings.json");
            std::fs::write(&file, cut).unwrap();
            let eframes = dir.join("app.ron");
            std::fs::write(&eframes, "{").unwrap();
            let o = open(Some(&storage), Some(file.clone()), Some(&eframes));
            assert_eq!(second(&o), found, "{what}");
            let mut kept = asides(&dir);
            kept.sort_by_key(|p| p.extension() != Some("json".as_ref()));
            // eframe's too, where it gave nothing.
            assert_eq!(kept.len(), if found.is_some() { 1 } else { 2 }, "{what}");
            assert_eq!(eframes.exists(), found.is_some(), "{what}");
            assert_eq!(std::fs::read(&kept[0]).unwrap(), cut, "{what}");
            let said = o.said.unwrap();
            assert!(said.contains(&kept[0].display().to_string()), "{said}");
            assert_eq!(said.contains("start afresh"), found.is_none(), "{said}");
            // The next save goes where it was, the one aside untouched.
            keep(&o.file.unwrap(), &named("New")).unwrap();
            assert!(file.is_file() && kept[0].is_file(), "{what}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Settings kept by v1.2 alone, its file cut short: kept aside before
    /// eframe writes over it, and said. A first start says nothing.
    #[test]
    fn an_older_builds_file_cut_short_is_kept_aside_too() {
        let dir = folder("older");
        let (file, eframes) = (dir.join("settings.json"), dir.join("app.ron"));
        let none = Entries::default();
        let first = open(Some(&none), Some(file.clone()), Some(&eframes));
        assert!(first.settings.is_none() && first.said.is_none());
        std::fs::write(&eframes, "{\"timegrapher-sett").unwrap();
        let o = open(Some(&none), Some(file.clone()), Some(&eframes));
        assert!(o.settings.is_none());
        assert!(o.said.is_some_and(|s| s.contains("app unread ")));
        assert_eq!((asides(&dir).len(), eframes.exists()), (1, false));
        assert_eq!(o.file, Some(file));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A save puts a new file in place of the old one, never emptying it
    /// first: what the old one held stays whole until then.
    #[test]
    fn a_save_never_empties_the_file_it_replaces() {
        let dir = folder("replaced");
        let (file, old) = (dir.join("new").join("settings.json"), dir.join("old"));
        keep(&file, &named("One")).unwrap();
        let was = std::fs::read(&file).unwrap();
        std::fs::hard_link(&file, &old).unwrap();
        keep(&file, &named("Two")).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), was);
        assert_eq!(second(&open(None, Some(file.clone()), None)), Some("Two"));
        // Settings that haven't changed aren't written again.
        let same = dir.join("same");
        std::fs::hard_link(&file, &same).unwrap();
        keep(&file, &named("Two")).unwrap();
        std::fs::write(&same, "the same file").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"the same file");
        // One that can't be written says so.
        assert!(keep(&old.join("settings.json"), &named("Three")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The file `p` held open as a virus scan holds one, sharing it as
    /// `share` says but never letting it be moved, for 0.3 s.
    #[cfg(windows)]
    pub(crate) fn held_for_a_moment(p: &Path, share: u32) -> std::thread::JoinHandle<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let mut o = std::fs::OpenOptions::new();
        let held = o.read(true).share_mode(share).open(p).unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(held);
        })
    }

    /// A virus scan holding the settings as the app opens is waited for:
    /// good ones are read, never moved aside as unread, and ones that
    /// can't be read are moved aside (#4258).
    #[cfg(windows)]
    #[test]
    fn settings_held_open_for_a_moment_are_waited_for() {
        let dir = folder("scan");
        let file = dir.join("settings.json");
        keep(&file, &named("Bench Right")).unwrap();
        let held = held_for_a_moment(&file, 0);
        let o = open(None, Some(file.clone()), None);
        held.join().unwrap();
        assert_eq!((second(&o), &o.said), (Some("Bench Right"), &None));
        assert!(asides(&dir).is_empty());
        std::fs::write(&file, "{").unwrap();
        // FILE_SHARE_READ: it can be read meanwhile.
        let held = held_for_a_moment(&file, 1);
        let o = open(None, Some(file.clone()), None);
        held.join().unwrap();
        assert_eq!((o.file, asides(&dir).len()), (Some(file), 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
