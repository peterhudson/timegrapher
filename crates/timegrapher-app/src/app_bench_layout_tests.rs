//! Each bench's own pane layout (#1862, M7): a bench new to its station
//! starts from a copy of the bench on show's; each station's bench keeps
//! its own, saved and put back with the settings.

use super::*;

/// The panes on show laid out and switched apart from the starting ones:
/// the profile hidden, Follow on, the charts drawing rate and amplitude.
fn laid_out(v: &mut pane_view::PaneView) {
    set_pane_visible(&mut v.panes.tiles, Pane::Sound, false);
    v.follow = true;
    v.chart_series = [true, true, false];
}

/// A bench for a station that never had one is laid out as the bench on
/// show was when it was added, and is its own from then: a change to
/// either leaves the other as it was.
#[test]
fn a_new_bench_starts_from_a_copy_of_the_layout_on_show() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    laid_out(&mut app.bench.panes_view);
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    let shown = app.bench.panes_view.kept();
    let new = app.with_bench(1, |a| a.bench.panes_view.kept()).unwrap();
    // As the shown one comes back from the settings.
    assert_eq!(new, pane_view::PaneView::from_kept(shown).kept());
    assert!(new.follow);
    assert_eq!(new.chart_series, [true, true, false]);
    assert!(!pane_visible(&new.panes.unwrap().tiles, Pane::Sound));

    // Its own from then on.
    app.with_bench(1, |a| {
        set_pane_visible(&mut a.bench.panes_view.panes.tiles, Pane::Sound, true);
        a.bench.panes_view.follow = false;
    });
    assert!(!pane_visible(
        &app.bench.panes_view.panes.tiles,
        Pane::Sound
    ));
    assert!(app.bench.panes_view.follow);
}

/// Each station's bench keeps its own layout through the settings: the
/// next run puts the first station's on the bench and the second
/// station's on its bench when one is opened for it, not a copy of the
/// bench on show's.
#[test]
fn each_bench_layout_is_kept_and_put_back() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.with_bench(1, |a| laid_out(&mut a.bench.panes_view));
    // Each as it comes back from the settings.
    let back_as = |v: PaneSettings| pane_view::PaneView::from_kept(v).kept();
    let first = back_as(app.bench.panes_view.kept());
    let second = back_as(app.with_bench(1, |a| a.bench.panes_view.kept()).unwrap());
    assert_ne!(first, second);

    // Through the settings file, as the next run reads it.
    let json = serde_json::to_string(&app.settings()).unwrap();
    let mut next = TimegrapherApp::with_devices(Vec::new(), None);
    next.apply_settings(serde_json::from_str(&json).unwrap());
    assert_eq!(next.bench.panes_view.kept(), first);
    assert_eq!(next.add_bench(1), Some(1));
    let back = next.with_bench(1, |a| a.bench.panes_view.kept()).unwrap();
    assert_eq!(back, second);
    assert!(!pane_visible(&back.panes.unwrap().tiles, Pane::Sound));
}

/// The first station's layout stays in the keys builds before per-bench
/// layouts read, never in the station itself; another station's goes in
/// its own entry.
#[test]
fn the_first_station_layout_stays_where_older_builds_read_it() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    laid_out(&mut app.bench.panes_view);
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    let v = serde_json::to_value(app.settings()).unwrap();
    assert_eq!(v["follow"], serde_json::json!(true));
    assert!(v["panes"].is_object());
    assert!(v["stations"][0].get("panes").is_none());
    assert_eq!(v["stations"][1]["panes"]["follow"], serde_json::json!(true));
}

/// A station's layout this build can't read is none: the rest of the
/// settings stand, and its next bench starts from the bench on show's.
#[test]
fn a_station_layout_that_cannot_be_read_costs_nothing_else() {
    let s = Settings {
        stations: vec![Station::named(1), Station::named(2)],
        keep_awake: false,
        ..Default::default()
    };
    let mut v = serde_json::to_value(&s).unwrap();
    v["stations"][1]["panes"] = serde_json::json!({ "panes": 42 });
    let back: Settings = serde_json::from_value(v).unwrap();
    assert_eq!(back.stations.len(), 2);
    assert_eq!(back.stations[1].panes, None);
    assert!(!back.keep_awake);
}

/// The settings as eframe keeps them: one string under a key.
pub(super) struct Kept(pub(super) Option<String>);

impl eframe::Storage for Kept {
    fn get_string(&self, _key: &str) -> Option<String> {
        self.0.clone()
    }
    fn set_string(&mut self, _key: &str, value: String) {
        self.0 = Some(value);
    }
    fn flush(&mut self) {}
}

/// A layout holding a pane this build doesn't know (kept by a later
/// build, going back to this one) is none: the bench opens on the
/// default layout, and every other setting is kept (#3075).
#[test]
fn a_layout_with_a_later_builds_pane_keeps_every_other_setting() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    laid_out(&mut app.bench.panes_view);
    app.bench.test.ten_positions = true;
    let mut v = serde_json::to_value(app.settings()).unwrap();
    let tiles = v["panes"]["tiles"]["tiles"].as_object_mut().unwrap();
    let pane = tiles.values_mut().find_map(|t| t.get_mut("Pane")).unwrap();
    *pane = serde_json::json!("LaterPane");
    let kept = Kept(Some(v.to_string()));

    let s = crate::settings::load(&kept).expect("the settings are read");
    assert_eq!(s.view.panes, None);
    assert!(s.ten_positions);
    assert!(s.view.follow);
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(s);
    assert!(back.bench.test.ten_positions);
    assert!(back.bench.panes_view.follow);
    let fresh = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(back.bench.panes_view.panes == fresh.bench.panes_view.panes);
}

/// A choice this build doesn't know (kept by a later build) is the default
/// alone, and one pane's switch goes without the others' (#3139).
#[test]
fn a_later_builds_choice_keeps_every_other_setting() {
    let mut s = Settings {
        ten_positions: true,
        theme: egui::ThemePreference::Dark,
        ..Settings::default()
    };
    let known = vec![(crate::steady::View::Fft, true)];
    s.view.maps_db_set = known.clone();
    s.view.steady_info_set = known.clone();
    s.view.marks.show_wheels_set = known.clone();
    s.view.marks.show_meshes_set = known.clone();
    s.view.steady_shown = vec![(crate::steady::View::Fft, [true; 3])];
    let whole = serde_json::to_value(&s).unwrap();
    let fresh = serde_json::to_value(Settings::default()).unwrap();
    let load = |v: &serde_json::Value| {
        let s = crate::settings::load(&Kept(Some(v.to_string()))).expect("the settings are read");
        serde_json::to_value(s).unwrap()
    };
    for key in [
        "theme",
        "stand_read_every",
        "position_names",
        "iso_view",
        "scope",
        "sound",
    ] {
        let (mut v, mut want) = (whole.clone(), whole.clone());
        v[key] = serde_json::json!("later");
        want[key] = fresh[key].clone();
        assert_eq!(load(&v), want, "{key}");
    }
    for key in [
        "maps_db_set",
        "steady_info_set",
        "show_wheels_set",
        "show_meshes_set",
        "steady_shown",
    ] {
        let mut v = whole.clone();
        let list = v[key].as_array_mut().unwrap();
        list.insert(0, serde_json::json!(["later", true]));
        assert_eq!(load(&v), whole, "{key}");
    }
}

/// A settings file this build can't read whole, as before #3075, is no
/// settings: the app starts on the defaults.
#[test]
fn a_settings_file_that_cannot_be_read_is_none() {
    assert!(crate::settings::load(&Kept(Some("not settings".into()))).is_none());
    let mut v = serde_json::to_value(Settings::default()).unwrap();
    v["ten_positions"] = serde_json::json!("yes");
    assert!(crate::settings::load(&Kept(Some(v.to_string()))).is_none());
    assert!(crate::settings::load(&Kept(None)).is_none());
}

/// Saved while another station's bench is on show, the keys older builds
/// read still hold the first station's bench's layout, and the other
/// station's is its own; the next run puts the first station's on the
/// bench (Vernon 243 on #3050).
#[test]
fn saved_with_another_bench_on_show_each_keeps_its_own() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.with_bench(1, |a| laid_out(&mut a.bench.panes_view));
    app.show_bench(1);
    assert_eq!(app.bench.station, 1);
    let kept = app.settings();
    assert!(!kept.view.follow);
    assert!(pane_visible(
        &kept.view.panes.clone().unwrap().tiles,
        Pane::Sound
    ));
    let second = kept.stations[1].panes.clone().unwrap();
    assert!(second.follow);
    assert!(!pane_visible(&second.panes.unwrap().tiles, Pane::Sound));

    let json = serde_json::to_string(&kept).unwrap();
    let mut next = TimegrapherApp::with_devices(Vec::new(), None);
    next.apply_settings(serde_json::from_str(&json).unwrap());
    assert_eq!(next.bench.station, 0);
    assert!(!next.bench.panes_view.follow);
    assert!(pane_visible(
        &next.bench.panes_view.panes.tiles,
        Pane::Sound
    ));
}

/// A pane of several plots kept with every plot off comes back with Rate
/// on: a pane with none shown would be empty.
#[test]
fn a_chart_pane_kept_with_nothing_on_comes_back_with_rate() {
    let kept = PaneSettings {
        chart_series: [false; 3],
        dist_series: [false; 3],
        ..Default::default()
    };
    let v = pane_view::PaneView::from_kept(kept);
    assert_eq!((v.chart_series, v.dist_series), (RATE_ONLY, RATE_ONLY));
}
