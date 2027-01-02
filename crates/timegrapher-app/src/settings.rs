//! What the app remembers between runs: the views and choices a watchmaker
//! sets once (the strip's direction and scale, the panes and their layout,
//! the profile's scale), not anything about the watch on the
//! pickup. The window's size and place are kept by eframe itself.

use crate::app::stand_pane::ReadEvery;
use crate::app::tucked::Tucked;
use crate::app::Pane;
use crate::profiles;
use crate::scope;
use crate::steady;
use crate::strip::StripView;
use eframe::egui::ThemePreference;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use timegrapher_core::capture;
use timegrapher_core::plan::{picks, RunDownPositions};
use timegrapher_core::stand::pairing::StandId;
use timegrapher_core::stop::Stop;

/// Where every build's settings sit in eframe's storage. v1.2 reads the
/// layout there strictly, and one pane it doesn't know costs it every
/// setting (#3800), so [`LAYOUT_KEYS`] are left out.
pub const KEY: &str = "timegrapher-settings";

/// Where the settings sit whole, layout included. v1.2 never touches
/// this entry, so what it doesn't know is still here after it has
/// written [`KEY`] its own way.
const WHOLE_KEY: &str = "timegrapher-settings-whole";

/// The layout in [`PaneSettings`]: the tree, and what goes with its tiles.
pub(crate) const LAYOUT_KEYS: [&str; 4] = ["panes", "panes_dragged", "panes_tucked", "layout"];

/// Under [`WHOLE_KEY`], beside the settings: the card name each
/// microphone kept by its USB port has under [`KEY`], as v1.2 reads no
/// port and listens on the default microphone instead (#4017).
pub(crate) const CARDS_KEY: &str = "mic_cards";

/// The period marks' switches as the settings keep them (#1764).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkSettings {
    /// The calibre's wheels marked on the panes' period axes, for a pane
    /// not switched yet.
    pub show_wheels: bool,
    /// Each pane's own Wheel Periods.
    #[serde(deserialize_with = "each_kept")]
    pub show_wheels_set: Vec<(steady::View, bool)>,
    /// The calibre's meshes marked, for a pane not switched yet: on, as
    /// they were before Mesh had a switch of its own.
    pub show_meshes: bool,
    /// Each pane's own Mesh.
    #[serde(deserialize_with = "each_kept")]
    pub show_meshes_set: Vec<(steady::View, bool)>,
}

impl Default for MarkSettings {
    fn default() -> Self {
        Self {
            show_wheels: true,
            show_wheels_set: Vec::new(),
            show_meshes: true,
            show_meshes_set: Vec::new(),
        }
    }
}

/// A pane of several plots shows Rate alone until its switches are
/// changed: rate, amplitude, beat error.
pub const RATE_ONLY: [bool; 3] = [true, false, false];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The first station's microphone, as builds before Settings ›
    /// Stations keep it: read when `stations` is empty, and written so
    /// those builds still find it.
    pub device: Option<String>,
    /// Settings › Stations (#1862, #3030): each station's name, its
    /// microphone and whether that microphone has been set up. Empty in
    /// settings kept before Stations: then the first station is made
    /// from `device`, `mic_set_up` and `setup_declined`.
    pub stations: Vec<Station>,
    pub average_s: f64,
    /// How the bench listening for the first station lays out and
    /// shows its panes, its switches in the keys builds before per-bench
    /// layouts read (#1862, M7). Each other station keeps its own
    /// ([`Station::panes`]).
    #[serde(flatten)]
    pub view: PaneSettings,
    pub folded: Vec<String>,
    #[serde(deserialize_with = "or_default")]
    pub theme: ThemePreference,
    /// The guided tests' settling and measuring in each position or
    /// stretch, seconds: one pair every guided test shares (#1577).
    pub positions_settle_s: f64,
    pub positions_measure_s: f64,
    /// The Current Position card's 6 | 10: ten offers the four 45° stops
    /// too. One setting with the Dynamic Poise pane's.
    pub ten_positions: bool,
    /// The Power Reserve pane's Positions with a stand (#3062, pick 2A):
    /// none for Current Position Only. Read leniently: a choice this
    /// build can't read is none, and never costs the rest of the
    /// settings.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "kept")]
    pub reserve_positions: Option<RunDownPositions>,
    /// The Positions Test's positions (#3705): none for the six, in
    /// settings kept before, which say them in `positions_list` and
    /// `my_list`, or where this build can't read them.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "kept")]
    pub test_positions: Option<RunDownPositions>,
    /// The whole-sphere test picked in their place (#3064).
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "kept")]
    pub test_sphere: Option<timegrapher_core::sphere::SphereSize>,
    /// The Positions Test's menu before #3705, "six", "ten" or "my_list",
    /// and My List's stops: read once ([`Settings::positions_picked`]),
    /// never written.
    #[serde(skip_serializing)]
    pub positions_list: serde_json::Value,
    #[serde(skip_serializing)]
    pub my_list: serde_json::Value,
    /// Calibres the watchmaker entered by hand, as earlier versions kept
    /// them: read once and moved to the user calibre file, never written.
    pub custom_calibres: Vec<CustomCalibre>,
    /// The calibres the app was last set to, the latest first.
    pub recent_calibres: Vec<String>,
    /// Calibres put on the Calibre menu's short list, and the shipped
    /// short list's ones taken off it.
    pub short_added: Vec<String>,
    pub short_removed: Vec<String>,
    /// Look for a newer release each time the app starts.
    pub check_updates: bool,
    /// Keep the computer from sleeping on its own while listening.
    pub keep_awake: bool,
    /// Settings > General > Stop With No Beat (#1934): stop listening by
    /// itself once no beat has been heard for `no_beat_stop_min` minutes.
    pub no_beat_stop: bool,
    pub no_beat_stop_min: u32,
    /// Listen to the microphone as soon as the app opens.
    pub listen_at_open: bool,
    /// The Stand pane shows Details (#3342), over its drawing or not, and
    /// how often it reads them while the stand is still (#3510).
    pub stand_details_open: bool,
    pub stand_details_on_drawing: bool,
    #[serde(deserialize_with = "or_default")]
    pub stand_read_every: ReadEvery,
    /// The first station's [`Station::mic_set_up`], as builds before
    /// Stations keep it.
    pub mic_set_up: bool,
    /// The first station's [`Station::setup_declined`], as builds before
    /// Stations keep it.
    pub setup_declined: bool,
    /// The library's folder when one was chosen in Settings; `None` is
    /// `~/Timegrapher Data`.
    pub library: Option<std::path::PathBuf>,
    /// The Settings window's category last left on, which it opens at.
    pub settings_section: String,
    /// The inputs whose own automatic gain is left on, by device id
    /// ("default" for the system default), or its USB port where it has
    /// one, as a station's microphone (#4144). Every other input with the
    /// switch has it turned off each time the app opens it.
    pub agc_on: Vec<String>,
    /// Settings > Stations > Reduce USB Whine (#3015): the inputs heard
    /// and read through the USB whine filter, by the endpoint id of the
    /// device opened (the system default's own when it is picked), or its
    /// USB port, as `agc_on`.
    pub usb_whine_on: Vec<String>,
    /// The card last seen in the USB port each microphone, and the
    /// headphones' output, is kept by, for v1.2 ([`CARDS_KEY`]) while
    /// nothing is plugged in there.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub mic_cards: BTreeMap<String, String>,
    /// What the pairing screen has been closed for: a controller no station
    /// had, or a stand whose microphone may be a twin's, with where that
    /// was. It doesn't open on its own for them again.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "or_default"
    )]
    pub stands_asked: BTreeMap<String, String>,
    /// The field the Watches view's list shows under each name (List
    /// Shows); `None` is the calibre.
    pub watch_list_shows: Option<String>,
    /// Settings > General > Run After Saving a Take: a command run once a
    /// take is saved with listening stopped, the take's folder passed to it
    /// ([`crate::after_save`]). Empty runs nothing.
    pub after_save_command: String,
    /// Settings > General > Position Names (#1994): how positions are
    /// named on screen. Saved takes keep their stable codes.
    #[serde(deserialize_with = "or_default")]
    pub position_names: timegrapher_core::position_names::PositionNames,
    /// Settings > General > Headphones (#2236), kept beside the other
    /// settings.
    #[serde(flatten)]
    pub hearing: HearingSettings,
}

/// How one bench lays out and shows its panes (#1862, M7): the tile tree,
/// the rows and columns dragged by hand, and each pane's switches and
/// views. Each bench has its own; a new bench starts from a copy of the
/// one on show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneSettings {
    pub strip: StripView,
    pub rate_line: bool,
    pub rate_guides: bool,
    pub overlays: [bool; 3],
    /// Whether the strip draws the temperature logged too (#739).
    pub strip_temperature: bool,
    pub follow: bool,
    /// The readings the Charts and Distributions panes draw: rate,
    /// amplitude, beat error. The charts' Match Strip and the
    /// distributions' Time Span, kept by older versions, are ignored on
    /// load: both panes always cover the whole take.
    pub chart_series: [bool; 3],
    pub dist_series: [bool; 3],
    /// The charts the Power Reserve pane draws (#1729): all three until
    /// one is turned off.
    pub reserve_series: [bool; 3],
    /// Whether it draws the temperature's chart too (#739).
    pub reserve_temperature: bool,
    /// Whether they leave outlying hours off their scale (#4520).
    pub reserve_hide_outliers: bool,
    /// The Positions Test pane's charts (#1729), the same.
    pub positions_series: [bool; 3],
    /// The Complication pane's charts (#1729), the same.
    pub complication_series: [bool; 3],
    pub hist_cumulative: bool,
    /// The Power Reserve and Positions Test panes' Info panels open.
    pub reserve_info: bool,
    pub positions_info: bool,
    pub hist_readings: bool,
    /// The Isochronism pane's view: the curve, or the walk.
    #[serde(deserialize_with = "or_default")]
    pub iso_view: crate::isochronism::View,
    #[serde(deserialize_with = "or_default")]
    pub sound: profiles::Options,
    /// The series the one Steadiness pane showed, before each view was a
    /// pane of its own: read for the panes not set yet.
    pub steady_series: [bool; 3],
    /// The series each Steadiness pane shows: rate, amplitude, beat error.
    #[serde(deserialize_with = "each_kept")]
    pub steady_shown: Vec<(steady::View, [bool; 3])>,
    /// The Periods pane's scores in dB (a build before the dB Scale
    /// called it a log scale).
    #[serde(alias = "periods_log")]
    pub periods_db: bool,
    /// The FFT pane's rate as the beat timing's spectrum, in ms.
    pub fft_timing: bool,
    /// The STFT and Wavelet Map panes' colours in dB, for a pane not
    /// switched yet: before each pane kept its own, the one choice.
    #[serde(alias = "maps_log")]
    pub maps_db: bool,
    /// Each map pane's own dB Scale.
    #[serde(deserialize_with = "each_kept")]
    pub maps_db_set: Vec<(steady::View, bool)>,
    /// The Periods, FFT, STFT Map and Wavelet Map panes' Wheel Periods
    /// and Mesh switches, kept beside the other settings as before.
    #[serde(flatten)]
    pub marks: MarkSettings,
    /// The Steadiness panes' Info panel open, for a pane not switched yet.
    pub steady_info: bool,
    /// Each Steadiness pane's own Info panel.
    #[serde(deserialize_with = "each_kept")]
    pub steady_info_set: Vec<(steady::View, bool)>,
    /// The Dynamic Poise pane's Plot, Dial and Balance, each on or off
    /// (#1729, #2672), and its Info panel.
    #[serde(flatten)]
    pub poise_views: PoiseViews,
    pub poise_info: bool,
    /// The Complication pane's Info panel.
    pub complication_info: bool,
    #[serde(deserialize_with = "or_default")]
    pub scope: scope::View,
    /// Read leniently ([`kept`]): a layout this build can't read (one
    /// holding a later build's pane) is none, the default layout, and
    /// never costs the rest of the settings (#3075).
    #[serde(deserialize_with = "kept", serialize_with = "tiles_in_order")]
    pub panes: Option<egui_tiles::Tree<Pane>>,
    /// The rows and columns of `panes` whose divider was dragged by hand.
    #[serde(serialize_with = "tiles_in_order")]
    pub panes_dragged: Vec<egui_tiles::TileId>,
    /// The panes tucked away on the window's edges (#4802), hidden in
    /// `panes`: so an older build, which knows no edges, has them hidden.
    /// None are where a file doesn't say: the default's Notes is for a
    /// layout never kept ([`Tucked::NOTES`]).
    #[serde(default, deserialize_with = "each_kept")]
    pub panes_tucked: Vec<Tucked>,
    /// The version of the layout in `panes`: an older one is replaced by
    /// the default.
    #[serde(default)]
    pub layout: u32,
    /// The readings' cards across the top shown.
    pub show_readings: bool,
    /// The readings' cards pinned open in the layout, rather than the
    /// strip that opens them over the panes on a click.
    pub readings_pinned: bool,
}

/// A kept setting, `None` where this build can't read it (a later
/// build's), so it never costs the rest of the settings. Read through a
/// JSON value: flattened into [`Settings`], serde hands a field over
/// buffered, and a buffered map key (the panes' tile ids, strings in
/// JSON) can't be read as a number.
fn kept<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    d: D,
) -> Result<Option<T>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// A layout's tree, or its list of tiles, with the tiles a set holds (the
/// panes hidden or dragged) by number: a set's own order is another at each
/// start, and the same settings are to be the same text (#4292).
fn tiles_in_order<S: serde::Serializer>(tiles: &impl Serialize, s: S) -> Result<S::Ok, S::Error> {
    let mut kept = serde_json::to_value(tiles).map_err(serde::ser::Error::custom)?;
    let set = match kept.is_array() {
        true => Some(&mut kept),
        false => kept.pointer_mut("/tiles/invisible"),
    };
    if let Some(set) = set.and_then(|s| s.as_array_mut()) {
        set.sort_by_key(|tile| tile.as_u64());
    }
    kept.serialize(s)
}

/// [`kept`], with the type's own default where this build can't read it
/// (#3139): one of those is the default the settings start with.
fn or_default<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(
    d: D,
) -> Result<T, D::Error> {
    Ok(kept(d)?.unwrap_or_default())
}

/// A kept list, without those this build can't read: another pane's
/// switches don't go with a later build's pane's (#3139).
fn each_kept<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    d: D,
) -> Result<Vec<T>, D::Error> {
    let all: Option<Vec<serde_json::Value>> = kept(d)?;
    let read = |v| serde_json::from_value(v).ok();
    Ok(all
        .unwrap_or_default()
        .into_iter()
        .filter_map(read)
        .collect())
}

/// One station as the settings keep it (#1862, #3030): a microphone and
/// the watch on it, with its own name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Station {
    /// The name the user gave it, "Station 1" until then.
    pub name: String,
    /// Its microphone, by input id; `None` before one is chosen.
    pub mic: Option<String>,
    /// Its microphone has been set up (Set Up the Microphone, or a listen
    /// that opened it): until then the app asks at launch.
    pub mic_set_up: bool,
    /// Not Now was pressed on Set Up the Microphone: it isn't shown at
    /// launch again, and this doesn't count as set up.
    pub setup_declined: bool,
    /// Its motorised stand (#3030), by its controller and servos, so it
    /// is found again in another USB port; `None` without one.
    /// Read leniently ([`StandId::from_kept`]): a stand this build can't
    /// read is none, and never costs the rest of the settings.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "kept_stand"
    )]
    pub stand: Option<StandId>,
    /// How the bench listening for it lays out and shows its panes
    /// (#1862, M7), kept for the next time it has one. Never kept for
    /// the first station: its bench's are [`Settings::view`]. Read
    /// leniently: a layout this build can't read is none, and never
    /// costs the rest of the settings.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "kept_panes"
    )]
    pub panes: Option<PaneSettings>,
    /// Its colour (#3225), the tape a stand can wear to match its tab;
    /// `None` until [`Tape::next`] gives it one (kept before colours, or
    /// where this build can't read it).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "kept"
    )]
    pub colour: Option<Tape>,
    /// Its microphone is surely the one meant, as it was kept by its USB
    /// port, picked or heard: not the one a twin with its name has
    /// (#4116). Not kept.
    #[serde(skip)]
    pub mic_sure: bool,
}

/// A station's colour (#3225), named for common electrical tape so a
/// stand can wear its tab's. In the order a new station takes them: red
/// late, since it reads as an error. Green is no station's (#3273): a
/// green dot on a tab means it is listening. It is kept only so settings
/// that hold it still read; such a station takes a colour afresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tape {
    Blue,
    Orange,
    Green,
    Violet,
    Yellow,
    Red,
    Grey,
    Black,
}

impl Tape {
    /// The colours a station may have: every one but Green (#3273).
    pub const ALL: [Tape; 7] = [
        Tape::Blue,
        Tape::Orange,
        Tape::Violet,
        Tape::Yellow,
        Tape::Red,
        Tape::Grey,
        Tape::Black,
    ];

    /// The colour a new station takes: the first none of `stations`
    /// has, the first of all when every one is taken.
    pub fn next(stations: &[Station]) -> Tape {
        (Tape::ALL.into_iter())
            .find(|t| !stations.iter().any(|s| s.colour == Some(*t)))
            .unwrap_or(Tape::ALL[0])
    }

    /// Its name, as its swatch's hover says it.
    pub fn name(self) -> &'static str {
        match self {
            Tape::Blue => "Blue",
            Tape::Orange => "Orange",
            Tape::Green => "Green",
            Tape::Violet => "Violet",
            Tape::Yellow => "Yellow",
            Tape::Red => "Red",
            Tape::Grey => "Grey",
            Tape::Black => "Black",
        }
    }
}

/// A station's kept pane layout, `None` where this build can't read it,
/// its tile tree included: the station's next bench then starts from the
/// bench on show's, never from switches without their layout.
fn kept_panes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<PaneSettings>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let tree_kept = value.get("panes").is_some_and(|t| !t.is_null());
    let read: Option<PaneSettings> = kept(value).map_err(serde::de::Error::custom)?;
    Ok(read.filter(|p| p.panes.is_some() || !tree_kept))
}

impl Settings {
    /// The positions the Positions Test's picker opens with: as kept, or
    /// those its menu held before #3705, My List's typed angles left out;
    /// the six where that leaves none.
    pub fn positions_picked(&self) -> RunDownPositions {
        let kept = (self.test_positions.clone()).filter(|p| !p.picked().is_empty());
        kept.unwrap_or_else(|| {
            let stops = || {
                let kept: Vec<Stop> = serde_json::from_value(self.my_list.clone()).ok()?;
                Some(kept.iter().filter_map(Stop::position).collect())
            };
            picks::kept(&match self.positions_list.as_str() {
                Some("ten") => picks::ORDER.to_vec(),
                Some("my_list") => stops().unwrap_or_default(),
                _ => Vec::new(),
            })
        })
    }

    /// The Power Reserve pane's Positions as it opens with them: the
    /// Positions Test's list, kept before #3705, is the positions `test`
    /// it holds.
    pub fn reserve_picked(&self, test: &RunDownPositions) -> RunDownPositions {
        match &self.reserve_positions {
            None => RunDownPositions::Current,
            Some(RunDownPositions::CycleList) => test.clone(),
            Some(p) => p.clone(),
        }
    }
}

/// A station's kept stand, `None` where this build can't read it.
fn kept_stand<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<StandId>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(StandId::from_kept(value))
}

impl Default for Station {
    /// The first station, in the first colour.
    fn default() -> Self {
        Station {
            colour: Some(Tape::ALL[0]),
            ..Station::named(1)
        }
    }
}

impl Station {
    /// A station with no microphone yet, named "Station `n`".
    pub fn named(n: usize) -> Station {
        Station {
            name: format!("Station {n}"),
            mic: None,
            mic_set_up: false,
            setup_declined: false,
            stand: None,
            panes: None,
            colour: None,
            mic_sure: false,
        }
    }
}

/// Settings > General > Headphones as the settings keep it (#2236): the
/// output the microphone is heard on, by where it is plugged in
/// ([`capture::kept_id`]; `None` is the system's own), and how loud, 0 to 1.
/// Whether it is heard is not kept: the headphones icon is off each time
/// the app starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HearingSettings {
    pub hearing_output: Option<String>,
    /// That output's card by name, where no other could have its name: it
    /// is found by it in another USB port.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hearing_card: Option<String>,
    pub hearing_volume: f32,
}

impl Default for HearingSettings {
    fn default() -> Self {
        Self {
            hearing_output: None,
            hearing_card: None,
            hearing_volume: crate::app::HEARING_VOLUME,
        }
    }
}

/// A calibre's train as earlier versions kept it in the settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomCalibre {
    pub name: String,
    pub wheels: Vec<CustomWheel>,
}

/// One wheel of a typed-in train.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomWheel {
    pub name: String,
    /// One full turn, seconds.
    pub period_s: f64,
}

impl Default for Settings {
    /// How the app first opens.
    fn default() -> Self {
        Settings {
            device: None,
            stations: Vec::new(),
            average_s: timegrapher_core::live::DEFAULT_AVERAGE_S,
            view: PaneSettings::default(),
            folded: Vec::new(),
            theme: ThemePreference::System,
            positions_settle_s: crate::guided::SETTLE_S,
            positions_measure_s: crate::guided::MEASURE_S,
            ten_positions: false,
            reserve_positions: None,
            test_positions: None,
            test_sphere: None,
            positions_list: serde_json::Value::Null,
            my_list: serde_json::Value::Null,
            custom_calibres: Vec::new(),
            recent_calibres: Vec::new(),
            short_added: Vec::new(),
            short_removed: Vec::new(),
            check_updates: true,
            keep_awake: true,
            no_beat_stop: true,
            no_beat_stop_min: timegrapher_core::power_reserve::NO_BEAT_STOP_DEFAULT_MIN,
            listen_at_open: true,
            stand_details_open: false,
            stand_details_on_drawing: false,
            stand_read_every: ReadEvery::default(),
            mic_set_up: false,
            setup_declined: false,
            library: None,
            settings_section: "general".into(),
            agc_on: Vec::new(),
            usb_whine_on: Vec::new(),
            mic_cards: BTreeMap::new(),
            stands_asked: BTreeMap::new(),
            watch_list_shows: None,
            after_save_command: String::new(),
            position_names: Default::default(),
            hearing: HearingSettings::default(),
        }
    }
}

impl Default for PaneSettings {
    /// How a bench's panes first look.
    fn default() -> Self {
        PaneSettings {
            strip: StripView {
                half_width_ms: 10.0,
                span_s: timegrapher_core::live::DEFAULT_STRIP_S,
                horizontal: true,
                still: false,
                clock: false,
            },
            rate_line: true,
            rate_guides: true,
            overlays: [true, false, false],
            strip_temperature: true,
            follow: false,
            chart_series: RATE_ONLY,
            dist_series: RATE_ONLY,
            reserve_series: [true; 3],
            reserve_temperature: true,
            reserve_hide_outliers: true,
            positions_series: [true; 3],
            complication_series: [true; 3],
            hist_cumulative: false,
            reserve_info: false,
            positions_info: false,
            hist_readings: true,
            iso_view: Default::default(),
            sound: profiles::Options::default(),
            steady_series: RATE_ONLY,
            steady_shown: Vec::new(),
            periods_db: false,
            fft_timing: false,
            maps_db: false,
            maps_db_set: Vec::new(),
            marks: MarkSettings::default(),
            steady_info: false,
            steady_info_set: Vec::new(),
            poise_views: PoiseViews::default(),
            poise_info: false,
            complication_info: false,
            scope: scope::View::default(),
            panes: None,
            panes_dragged: Vec::new(),
            panes_tucked: vec![Tucked::NOTES],
            layout: crate::app::LAYOUT,
            show_readings: true,
            readings_pinned: true,
        }
    }
}

/// The Dynamic Poise pane's Plot, Dial and Balance on or off, kept as
/// `poise_views` (Plot and Dial, as builds before Balance keep them) and
/// `poise_balance_view`, so a build before Balance still reads the
/// settings, and its own keep Balance as it was (Felix 121 on #2690).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "KeptPoiseViews", into = "KeptPoiseViews")]
pub struct PoiseViews(pub [bool; 3]);

impl Default for PoiseViews {
    fn default() -> PoiseViews {
        PoiseViews(crate::app::POISE_VIEWS)
    }
}

/// [`PoiseViews`] as the settings file keeps it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct KeptPoiseViews {
    poise_views: Option<[bool; 2]>,
    poise_balance_view: Option<bool>,
}

impl From<KeptPoiseViews> for PoiseViews {
    fn from(k: KeptPoiseViews) -> PoiseViews {
        let [plot, dial, balance] = crate::app::POISE_VIEWS;
        let [plot, dial] = k.poise_views.unwrap_or([plot, dial]);
        PoiseViews([plot, dial, k.poise_balance_view.unwrap_or(balance)])
    }
}

impl From<PoiseViews> for KeptPoiseViews {
    fn from(v: PoiseViews) -> KeptPoiseViews {
        let [plot, dial, balance] = v.0;
        KeptPoiseViews {
            poise_views: Some([plot, dial]),
            poise_balance_view: Some(balance),
        }
    }
}

/// The stations as [`Settings::stations`] lists `all` of them: none for one
/// that `device`, `mic_set_up` and `setup_declined` hold whole, called by
/// its number, in the first colour and on no stand.
pub fn stations_listed(all: Vec<Station>) -> Vec<Station> {
    let plain = |s: &Station| {
        s.name == Station::default().name
            && s.stand.is_none()
            && s.colour.is_none_or(|c| c == Tape::ALL[0])
    };
    match all.as_slice() {
        [only] if plain(only) => Vec::new(),
        _ => all,
    }
}

impl Settings {
    /// These with every station in the list, one alone too.
    pub fn with_every_station(&self) -> Settings {
        let mut s = self.clone();
        if s.stations.is_empty() {
            s.stations.push(Station {
                mic: s.device.clone(),
                mic_set_up: s.mic_set_up,
                setup_declined: s.setup_declined,
                ..Station::default()
            });
        }
        s
    }

    /// Hold the stations `all`, the first in its own keys too.
    pub fn put_stations(&mut self, all: Vec<Station>) {
        if let Some(first) = all.first() {
            self.device = first.mic.clone();
            (self.mic_set_up, self.setup_declined) = (first.mic_set_up, first.setup_declined);
        }
        self.stations = stations_listed(all);
    }
}

/// The settings whole, as they are kept.
pub type Whole = serde_json::Map<String, serde_json::Value>;

/// The settings kept last time, if any could be read: those under
/// [`KEY`], which the build that ran last wrote, and from [`WHOLE_KEY`]
/// the layout and whatever that build didn't know. Settings kept before
/// [`WHOLE_KEY`] are all under [`KEY`], layout included.
pub fn load(storage: &dyn eframe::Storage) -> Option<Settings> {
    let last = entry(storage, KEY)?;
    match entry(storage, WHOLE_KEY) {
        Some(all) => joined(last, all),
        None => serde_json::from_value(last.into()).ok(),
    }
}

/// The settings in `whole`, the app's own file ([`crate::settings_file`]),
/// which wins unless v1.2 ran last: that changes [`KEY`] in `storage` and
/// not [`WHOLE_KEY`], so where it isn't what goes with that ([`shared`]),
/// or there is no whole entry, what [`KEY`] holds is newer and goes over
/// `whole`.
pub fn load_over(storage: Option<&dyn eframe::Storage>, mut whole: Whole) -> Option<Settings> {
    let entries = storage.map(|s| (entry(s, KEY), entry(s, WHOLE_KEY)));
    let (last, mut all) = entries.unwrap_or_default();
    match last.filter(|last| all.as_ref().map(shared).as_ref() != Some(last)) {
        Some(last) => {
            let cards = all.as_mut().and_then(|all| all.remove(CARDS_KEY));
            whole.insert(
                CARDS_KEY.into(),
                cards.unwrap_or_else(|| serde_json::json!({})),
            );
            joined(last, whole)
        }
        None => serde_json::from_value(whole.into()).ok(),
    }
}

/// Whether v1.2 wrote `storage` from nothing: its own entry is there and
/// the whole one isn't.
pub fn by_v1_2_alone(storage: &dyn eframe::Storage) -> bool {
    entry(storage, KEY).is_some() && entry(storage, WHOLE_KEY).is_none()
}

fn entry(storage: &dyn eframe::Storage, key: &str) -> Option<Whole> {
    serde_json::from_str(&storage.get_string(key)?).ok()
}

/// What goes under [`KEY`] with `whole` under [`WHOLE_KEY`]: no layout, and
/// each microphone, and the headphones' output, by its card.
fn shared(whole: &Whole) -> Whole {
    let mut all = without_layout(whole.clone());
    let cards = all.remove(CARDS_KEY).unwrap_or_default();
    let by_card = |mic: &mut serde_json::Value| {
        if let Some(card) = mic.as_str().and_then(|mic| cards.get(mic)) {
            *mic = card.clone();
        }
    };
    for key in ["device", "hearing_output"] {
        all.get_mut(key).into_iter().for_each(by_card);
    }
    let stations = all.get_mut("stations").and_then(|s| s.as_array_mut());
    let mics = stations.into_iter().flatten();
    mics.filter_map(|s| s.get_mut("mic")).for_each(by_card);
    for key in ["agc_on", "usb_whine_on"] {
        let on = all.get_mut(key).and_then(|on| on.as_array_mut());
        on.into_iter().flatten().for_each(by_card);
    }
    all
}

fn without_layout(mut all: Whole) -> Whole {
    all.retain(|k, _| !LAYOUT_KEYS.contains(&k.as_str()));
    all
}

/// The settings in `all` with those in `last`, which the build that ran
/// last wrote, over them; the layout stays `all`'s.
fn joined(last: Whole, mut all: Whole) -> Option<Settings> {
    let whole: Settings = serde_json::from_value(all.clone().into()).unwrap_or_default();
    let cards = all.get(CARDS_KEY).cloned().unwrap_or_default();
    all.extend(without_layout(last));
    let mut s: Settings = serde_json::from_value(all.into()).ok()?;
    s.mics_by_port(&whole, &cards);
    s.stations_whole(whole.stations);
    Some(s)
}

/// Keep the settings: whole for this build, and for one that can't read
/// them all without the layout and with each microphone by its card.
pub fn store(storage: &mut dyn eframe::Storage, s: &Settings) {
    store_with(storage, s, capture::card_id);
}

/// [`store`], with the card in a USB port now as `card_of` gives it. An
/// empty port has the card last seen in it.
fn store_with(
    storage: &mut dyn eframe::Storage,
    s: &Settings,
    card_of: impl Fn(&str) -> Option<String>,
) {
    let Ok(serde_json::Value::Object(mut whole)) = serde_json::to_value(s) else {
        return;
    };
    let mics = s.stations.iter().map(|s| &s.mic);
    let mics = mics.chain([&s.device, &s.hearing.hearing_output]);
    let card_of = |mic: &String| card_of(mic).or_else(|| s.mic_cards.get(mic).cloned());
    let card = |mic: &String| Some((mic.clone(), card_of(mic)?.into()));
    let switched = s.agc_on.iter().chain(&s.usb_whine_on);
    let cards: Whole = mics.flatten().chain(switched).filter_map(card).collect();
    whole.insert(CARDS_KEY.into(), cards.into());
    storage.set_string(KEY, serde_json::Value::from(shared(&whole)).to_string());
    storage.set_string(WHOLE_KEY, serde_json::Value::from(whole).to_string());
}

impl Settings {
    /// Give each station, the microphone kept beside them, the headphones'
    /// output, and each input's switches the USB port they have in `whole`
    /// where they still have the card name `cards` says was written for
    /// that port. Any other is what v1.2 changed it to, and stays.
    fn mics_by_port(&mut self, whole: &Settings, cards: &serde_json::Value) {
        let card = |port: &String| cards.get(port)?.as_str();
        let switches = [
            (&mut self.agc_on, &whole.agc_on),
            (&mut self.usb_whine_on, &whole.usb_whine_on),
        ];
        for (on, was) in switches {
            // Two ports may have been written as one card: each once.
            let mut ports: Vec<&String> = was.iter().collect();
            for k in on {
                if let Some(at) = ports.iter().position(|p| card(p) == Some(k.as_str())) {
                    k.clone_from(ports.remove(at));
                }
            }
        }
        let back = |mic: &mut Option<String>, was: &Option<String>| {
            let card = was.as_ref().and_then(card);
            if card.is_some() && mic.as_deref() == card {
                mic.clone_from(was);
            }
        };
        back(&mut self.device, &whole.device);
        let output = &mut self.hearing.hearing_output;
        back(output, &whole.hearing.hearing_output);
        for s in &mut self.stations {
            // A lone "Station 1" is in no list: its microphone is `device`.
            let was = whole.stations.iter().find(|w| w.name == s.name);
            let first = s.name == Station::default().name;
            match was {
                Some(w) => back(&mut s.mic, &w.mic),
                None if first => back(&mut s.mic, &whole.device),
                None => {}
            }
        }
    }

    /// Give each station back the colour and layout it has in `whole`,
    /// by its name, and a stand v1.2 can't read ([`by_usb_port`]): v1.2
    /// keeps none of them, nor a list at all for one station named
    /// "Station 1" without a stand it can read.
    fn stations_whole(&mut self, whole: Vec<Station>) {
        if self.stations.is_empty() && !whole.is_empty() {
            self.stations.push(Station {
                mic: self.device.clone(),
                mic_set_up: self.mic_set_up,
                setup_declined: self.setup_declined,
                ..Station::named(1)
            });
        }
        for s in &mut self.stations {
            if let Some(w) = whole.iter().find(|w| w.name == s.name) {
                s.colour = s.colour.or(w.colour);
                s.panes = s.panes.take().or_else(|| w.panes.clone());
                let unread = || w.stand.clone().filter(by_usb_port);
                s.stand = s.stand.take().or_else(unread);
            }
        }
    }
}

/// Whether `stand` is kept by its board's USB port path (#3220), which
/// v1.2 reads as no stand.
fn by_usb_port(stand: &StandId) -> bool {
    let kept = serde_json::to_value(stand).unwrap_or_default();
    kept.pointer("/controller/usb_port").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings kept before the strip had still paper read as moving
    /// paper, every other choice kept.
    #[test]
    fn older_settings_read_as_moving_paper() {
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        let strip = v["strip"].as_object_mut().unwrap();
        strip.remove("still");
        strip.insert("span_s".into(), serde_json::json!(120.0));
        let s: Settings = serde_json::from_value(v).unwrap();
        assert!(!s.view.strip.still);
        assert_eq!(s.view.strip.span_s, 120.0);
    }

    /// Settings kept by a build before the dB Scale keep their choice:
    /// a log scale then is the dB Scale now.
    #[test]
    fn an_older_log_scale_choice_is_kept_as_db() {
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("periods_db");
        o.remove("maps_db");
        o.insert("periods_log".into(), true.into());
        o.insert("maps_log".into(), true.into());
        let s: Settings = serde_json::from_value(v).unwrap();
        assert!(s.view.periods_db && s.view.maps_db);
    }

    /// Settings kept before the Balance view keep their Plot and Dial,
    /// and Balance starts on; Balance is kept beside them, and
    /// `poise_views` stays two, so a build before Balance reads these
    /// settings whole (Felix 121 on #2690).
    #[test]
    fn older_poise_views_keep_plot_and_dial_and_balance_starts_on() {
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(v["poise_views"], serde_json::json!([true, false]));
        assert_eq!(v["poise_balance_view"], serde_json::json!(true));
        v["poise_views"] = serde_json::json!([false, true]);
        v.as_object_mut().unwrap().remove("poise_balance_view");
        v["poise_info"] = true.into();
        let s: Settings = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(s.view.poise_views, PoiseViews([false, true, true]));
        assert!(s.view.poise_info);
        let mut s = s;
        s.view.poise_views = PoiseViews([true, false, false]);
        let kept = serde_json::to_value(&s).unwrap();
        assert_eq!(kept["poise_views"], serde_json::json!([true, false]));
        let back: Settings = serde_json::from_value(kept.clone()).unwrap();
        assert_eq!(back.view.poise_views, PoiseViews([true, false, false]));
        // A build before Balance: `[bool; 2]`, unknown keys passed over.
        #[derive(Deserialize)]
        struct Older {
            poise_views: [bool; 2],
            poise_info: bool,
        }
        let older: Older = serde_json::from_value(kept).unwrap();
        assert_eq!((older.poise_views, older.poise_info), ([true, false], true));
    }

    /// Settings kept while a station had a Kind still read whole: the
    /// `cradle` key is passed over, the station's other choices kept
    /// (#3258).
    #[test]
    fn a_station_kept_as_a_cradle_still_reads() {
        let mut v = serde_json::to_value(Settings::default()).unwrap();
        let mut named = serde_json::to_value(Station::named(2)).unwrap();
        named["name"] = "Bench Left".into();
        named["cradle"] = true.into();
        v["stations"] = serde_json::json!([Station::named(1), named]);
        let s: Settings = serde_json::from_value(v).unwrap();
        assert_eq!(s.stations.len(), 2);
        assert_eq!(s.stations[1].name, "Bench Left");
    }

    /// eframe's storage: each entry a string under its key.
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

    /// Settings with what v1.2 doesn't know changed from its default, on
    /// `stations`.
    fn newer(stations: Vec<Station>) -> Settings {
        let mut tiles = egui_tiles::Tiles::default();
        let panes = vec![
            tiles.insert_pane(Pane::Strip),
            tiles.insert_pane(Pane::Stand),
        ];
        let root = tiles.insert_horizontal_tile(panes);
        Settings {
            stations,
            view: PaneSettings {
                panes: Some(egui_tiles::Tree::new("panes", root, tiles)),
                panes_dragged: vec![root],
                ..Default::default()
            },
            reserve_positions: Some(RunDownPositions::Current),
            stand_details_open: true,
            library: Some("/watches".into()),
            stands_asked: BTreeMap::from([("serial:A".into(), String::new())]),
            ..Default::default()
        }
    }

    /// What the pairing screen was closed for, in a form a later build
    /// keeps, is none here, and costs no other setting.
    #[test]
    fn a_later_form_of_stands_asked_keeps_every_other_setting() {
        let later = serde_json::json!({"library": "/watches", "stands_asked": {"serial:A": [1]}});
        let s: Settings = serde_json::from_value(later).unwrap();
        assert!(s.stands_asked.is_empty());
        assert_eq!(s.library, Some("/watches".into()));
    }

    /// Have v1.2 run on `kept` and quit: it reads its own entry, and
    /// writes back only what it knows, with a layout of its own and Keep
    /// Awake switched off.
    fn run_v1_2(kept: &mut Entries) {
        let mut v: serde_json::Value = serde_json::from_str(&kept.0[KEY]).unwrap();
        for k in LAYOUT_KEYS {
            assert!(v.get(k).is_none(), "v1.2 reads {k} strictly");
        }
        let o = v.as_object_mut().unwrap();
        for k in [
            "reserve_positions",
            "positions_list",
            "my_list",
            "stand_details_open",
            "stand_details_on_drawing",
            "stand_read_every",
            "stands_asked",
        ] {
            o.remove(k);
        }
        let tree = egui_tiles::Tree::new_horizontal("panes", vec![Pane::Strip]);
        o.insert("panes".into(), serde_json::to_value(tree).unwrap());
        o.insert("panes_dragged".into(), serde_json::json!([]));
        o.insert("layout".into(), crate::app::LAYOUT.into());
        o.insert("keep_awake".into(), false.into());
        let stations = o["stations"].as_array_mut().unwrap();
        for s in stations.iter_mut() {
            s.as_object_mut().unwrap().remove("colour");
            s.as_object_mut().unwrap().remove("panes");
            // It reads a stand kept by its USB port path as none.
            if s.pointer("/stand/controller/usb_port").is_some() {
                s.as_object_mut().unwrap().remove("stand");
            }
        }
        // One station by its number, without a stand, is in `device`.
        let plain = |s: &serde_json::Value| s["name"] == "Station 1" && s.get("stand").is_none();
        if stations.len() == 1 && plain(&stations[0]) {
            stations.clear();
        }
        kept.0.insert(KEY.into(), v.to_string());
    }

    /// Going back to v1.2 and up again (#3800): v1.2 finds its settings
    /// without a layout it can't read, and this build then has what v1.2
    /// changed and everything v1.2 doesn't know as it was.
    #[test]
    fn every_setting_outlives_a_run_of_v1_2() {
        let usb_port = serde_json::json!({"controller": {"usb_port": "1-2.3"}, "bus_ids": [1, 2]});
        let stand = StandId::from_kept(usb_port);
        assert!(stand.is_some());
        let second = Station {
            name: "Bench Left".into(),
            stand: stand.clone(),
            colour: Some(Tape::Violet),
            panes: Some(PaneSettings {
                follow: true,
                ..Default::default()
            }),
            ..Station::named(2)
        };
        let first = Station {
            mic: Some("alsa:default".into()),
            mic_set_up: true,
            colour: Some(Tape::Orange),
            ..Station::named(1)
        };
        let on_stand = Station {
            stand,
            ..first.clone()
        };
        for stations in [vec![first.clone()], vec![on_stand], vec![first, second]] {
            let mut s = newer(stations);
            s.device = s.stations[0].mic.clone();
            s.mic_set_up = true;
            let mut kept = Entries::default();
            store(&mut kept, &s);
            let json = |s: &Settings| serde_json::to_value(s).unwrap();
            // The app's own file (#4001), which v1.2 doesn't know.
            let own = json(&s).as_object().unwrap().clone();
            run_v1_2(&mut kept);
            let back = load(&kept).unwrap();
            s.keep_awake = false;
            assert_eq!(json(&back), json(&s));
            let over = |kept: &Entries| json(&load_over(Some(kept), own.clone()).unwrap());
            assert_eq!(over(&kept), json(&s));
            // Started on an empty file, v1.2 leaves its own entry alone.
            kept.0.remove(WHOLE_KEY);
            assert_eq!(over(&kept), json(&s));
        }
    }

    /// A microphone kept by its USB port (#4017): v1.2, which reads no
    /// port, finds it by its card's name. This build has the port again,
    /// though the card may have another name by then, unless v1.2 picked
    /// another microphone. One not plugged in is written as it is.
    #[test]
    fn a_mic_kept_by_its_usb_port_is_found_by_v1_2_and_keeps_its_port() {
        let port = |n: u8| Some(format!("alsa:usb:1-2.{n},DEV=0"));
        let card = |n: u8| Some(format!("alsa:hw:CARD=Device_{n},DEV=0"));
        let gone = port(9);
        let card_of = |kept: &str| {
            let n = kept.strip_prefix("alsa:usb:1-2.")?.strip_suffix(",DEV=0")?;
            card(n.parse().ok()?).filter(|_| n != "9")
        };
        let on = |n: usize, mic: &Option<String>| Station {
            mic: mic.clone(),
            ..Station::named(n)
        };
        let three = vec![on(1, &port(1)), on(2, &port(2)), on(3, &gone)];
        for stations in [Vec::new(), three] {
            let s = Settings {
                device: port(1),
                ..newer(stations)
            };
            let mut kept = Entries::default();
            store_with(&mut kept, &s, card_of);
            let shared: Settings = serde_json::from_str(&kept.0[KEY]).unwrap();
            assert_eq!(shared.device, card(1));
            let mics = |s: &Settings| s.stations.iter().map(|s| s.mic.clone()).collect::<Vec<_>>();
            let by_card = [card(1), card(2), gone.clone()];
            assert_eq!(mics(&shared), by_card[..s.stations.len()]);
            // The app's own file (#4001), changed since: v1.2 hasn't run, so
            // it wins, though the two entries name a microphone differently.
            let mut own = serde_json::to_value(&s).unwrap();
            own["library"] = "/newer".into();
            let own = own.as_object().unwrap().clone();
            let over = |kept: &Entries| load_over(Some(kept), own.clone()).unwrap();
            assert_eq!(over(&kept).library, Some("/newer".into()));
            assert_eq!(mics(&over(&kept)), mics(&s));
            // As it was, whether v1.2 ran between or not.
            assert_eq!(load(&kept).unwrap().device, s.device);
            assert_eq!(mics(&load(&kept).unwrap()), mics(&s));
            run_v1_2(&mut kept);
            assert_eq!(over(&kept).library, Some("/watches".into()));
            assert_eq!(over(&kept).device, s.device);
            assert_eq!(mics(&over(&kept)), mics(&s));
            assert_eq!(load(&kept).unwrap().device, s.device);
            assert_eq!(mics(&load(&kept).unwrap()), mics(&s));
            // v1.2 lists its first station once it has two.
            let mut v: serde_json::Value = serde_json::from_str(&kept.0[KEY]).unwrap();
            let listed = [on(1, &card(1)), on(2, &card(1))];
            v["stations"] = serde_json::to_value(listed).unwrap();
            kept.0.insert(KEY.into(), v.to_string());
            // The second it gave another microphone, by its card.
            let back = mics(&load(&kept).unwrap());
            assert_eq!(back, [port(1), card(1)]);
        }
    }

    /// With nothing in its port, v1.2 is given the card last seen there,
    /// and this build has the port again after (Felix 92 on #4129).
    #[test]
    fn a_mic_unplugged_at_quit_is_found_by_v1_2_and_keeps_its_port() {
        let (port, card) = ("alsa:usb:1-2.3,DEV=0", "alsa:hw:CARD=Device,DEV=0");
        let mut s = newer(Vec::new());
        s.device = Some(port.into());
        s.mic_cards = BTreeMap::from([(port.into(), card.into())]);
        let mut kept = Entries::default();
        store_with(&mut kept, &s, |_| None);
        let shared: Settings = serde_json::from_str(&kept.0[KEY]).unwrap();
        assert_eq!(shared.device.as_deref(), Some(card));
        assert!(shared.mic_cards.is_empty());
        run_v1_2(&mut kept);
        let own = serde_json::to_value(&s).unwrap();
        let own = own.as_object().unwrap().clone();
        for back in [load(&kept), load_over(Some(&kept), own)] {
            let back = back.unwrap();
            assert_eq!(back.device, s.device);
            assert_eq!(back.mic_cards, s.mic_cards, "for the next quit");
        }
    }

    /// An input's switches kept by its USB port (#4144): v1.2 has them by
    /// the card's name, two ports it was given as one card too, and this
    /// build by the port again, but for what v1.2 switched.
    #[test]
    fn switches_kept_by_a_usb_port_are_found_by_v1_2_and_keep_their_port() {
        let port = |n: u8| format!("alsa:usb:1-2.{n},DEV=0");
        let card = |n: u8| format!("alsa:hw:CARD=Device_{n},DEV=0");
        let mut s = newer(Vec::new());
        s.usb_whine_on = vec![port(1), port(2), "default".into()];
        s.agc_on = vec![port(2), port(3)];
        s.mic_cards = [1, 2, 3].map(|n| (port(n), card(n.min(2)))).into();
        let mut kept = Entries::default();
        store_with(&mut kept, &s, |_| None);
        let shared: Settings = serde_json::from_str(&kept.0[KEY]).unwrap();
        assert_eq!(shared.usb_whine_on, [card(1), card(2), "default".into()]);
        assert_eq!(shared.agc_on, [card(2), card(2)]);
        run_v1_2(&mut kept);
        let own = serde_json::to_value(&s).unwrap();
        let own = own.as_object().unwrap().clone();
        let both = |kept: &Entries| [load(kept), load_over(Some(kept), own.clone())];
        for back in both(&kept) {
            let back = back.unwrap();
            assert_eq!(back.usb_whine_on, s.usb_whine_on);
            assert_eq!(back.agc_on, s.agc_on);
        }
        // Switched in v1.2: the first off, a fourth on.
        let mut v: serde_json::Value = serde_json::from_str(&kept.0[KEY]).unwrap();
        v["usb_whine_on"] = serde_json::json!([card(2), "default", card(4)]);
        kept.0.insert(KEY.into(), v.to_string());
        for back in both(&kept) {
            let on = [port(2), "default".into(), card(4)];
            assert_eq!(back.unwrap().usb_whine_on, on);
        }
    }

    /// The headphones' output kept by its USB port (#4170) goes to v1.2 by
    /// its card's name, unplugged at Quit or not, and comes back by its
    /// port, unless v1.2 picked another.
    #[test]
    fn an_output_kept_by_its_usb_port_is_found_by_v1_2_and_keeps_its_port() {
        let (port, card) = ("alsa:usb:1-2.3,DEV=0", "alsa:hw:CARD=Device,DEV=0");
        let mut s = newer(Vec::new());
        s.hearing.hearing_output = Some(port.into());
        let mut kept = Entries::default();
        for there in [true, false] {
            store_with(&mut kept, &s, |id| {
                (there && id == port).then(|| card.into())
            });
            let shared: Settings = serde_json::from_str(&kept.0[KEY]).unwrap();
            assert_eq!(shared.hearing.hearing_output.as_deref(), Some(card));
            s.mic_cards = [(port.into(), card.into())].into();
        }
        run_v1_2(&mut kept);
        let back = |kept: &Entries| load(kept).unwrap().hearing.hearing_output;
        assert_eq!(back(&kept).as_deref(), Some(port));
        let mut v: serde_json::Value = serde_json::from_str(&kept.0[KEY]).unwrap();
        v["hearing_output"] = "alsa:hw:CARD=PCH,DEV=0".into();
        kept.0.insert(KEY.into(), v.to_string());
        assert_eq!(back(&kept).as_deref(), Some("alsa:hw:CARD=PCH,DEV=0"));
    }

    /// A station removed, or a stand taken off one, in v1.2 stays so
    /// here: only what v1.2 doesn't know comes back.
    #[test]
    fn what_v1_2_took_away_stays_away() {
        let stand = serde_json::json!({"controller": {"sim": 1}, "bus_ids": [1, 2]});
        let mut on_stand = Station::named(1);
        on_stand.name = "Bench".into();
        on_stand.stand = StandId::from_kept(stand);
        assert!(on_stand.stand.is_some());
        let mut kept = Entries::default();
        store(&mut kept, &newer(vec![on_stand, Station::named(2)]));
        let mut v: serde_json::Value = serde_json::from_str(&kept.0[KEY]).unwrap();
        let stations = v["stations"].as_array_mut().unwrap();
        stations.pop();
        stations[0].as_object_mut().unwrap().remove("stand");
        kept.0.insert(KEY.into(), v.to_string());
        let back = load(&kept).unwrap();
        assert_eq!(back.stations.len(), 1);
        assert_eq!(back.stations[0].stand, None);
    }

    /// Settings v1.2 kept, all under one key, come over with their
    /// layout.
    #[test]
    fn settings_from_v1_2_keep_their_layout() {
        let s = newer(vec![Station::named(1)]);
        let mut kept = Entries::default();
        kept.0
            .insert(KEY.into(), serde_json::to_string(&s).unwrap());
        let back = load(&kept).unwrap();
        assert!(back.view.panes.is_some());
        assert_eq!(back.view, s.view);
    }
}
