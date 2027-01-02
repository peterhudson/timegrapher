//! The Positions Test: the app leads the watchmaker through the six
//! positions in the app's order, waits for the watch to settle in each,
//! measures it, and fills in a table in its own pane as it goes, with the
//! figures `timegrapher session` reads for the same stretches: each rate,
//! its difference from the mean, amplitude and beat error, and the means.
//! No verdict is given.
//!
//! Each position is a stretch of the one listening session, so the strip,
//! the charts and a saved session keep the positions as any change of
//! position does.

mod complication_grid;
pub(crate) use complication_grid::complication_hover_ids;
use complication_grid::{complication_grid, complication_text};
mod free_grid;
mod free_marks;
mod heard;
mod sphere;
mod sphere_pane;
mod step_drawing;
mod step_line;
mod table_cols;
mod words;
use crate::app::Position;
use crate::theme;
use eframe::egui::{self, RichText, Vec2};
use free_grid::free_grid_marked;
#[cfg(test)]
pub(crate) use free_grid::row_hover;
#[cfg(test)]
use free_grid::{extra_rows, free_grid};
pub use free_grid::{free_table, mark_ended_in_settle};
#[cfg(test)]
pub(crate) use free_marks::opened_test_table;
pub(crate) use free_marks::poise_table;
use free_marks::{
    duration_cell, free_pending_row, free_poise_table, settling_cell, Unread, NOT_MARKED,
};
pub use free_marks::{opened_readings, FreeMarks};
pub(crate) use sphere::sphere_rows;
pub(crate) use sphere_pane::{plain_banner, BannerWords};
use sphere_pane::{sphere_banner, sphere_test};
pub(crate) use table_cols::poise_table_ws;
use table_cols::{cols, live_cells, Cols};
use timegrapher_core::analysis::lock_rate_of;
use timegrapher_core::clock::ClockFit;
use timegrapher_core::clockstore::InputId;
use timegrapher_core::figure_text::base_digits::{AMPLITUDE, BEAT_ERROR, RATE};
use timegrapher_core::figure_text::{
    duration_text, figure_with_pm, fixed_text, signed_text, true_minus,
};
use timegrapher_core::library::TakeTest;
use timegrapher_core::poise_picture::AVERAGE;
use timegrapher_core::power_reserve::LeftOut;
use timegrapher_core::reading_text::WindHours;
use timegrapher_core::session::{
    self, FigureSes, Measurement, RateOn, ReadOn, Reading, SourcedFigures,
};
use timegrapher_core::sphere::{SphereSize, WholeSphere};
use timegrapher_core::stand::note::{Fault, StandNote};
use timegrapher_core::steadiness::SeriesKind;
use timegrapher_core::stop::{self, Stop};
use timegrapher_core::stream::BeatLog;
use timegrapher_core::{complication, csv_report, poise, text_report};
pub use words::position_label;

/// The file a finished test just after winding is saved to, from the
/// pane or beside a saved take, for the same six positions 24
/// hours later.
pub use timegrapher_core::library::POSITIONS_TEST_FILE as RESULTS_FILE;
/// The file's `format`, versioned: a later version adds keys.
pub const RESULTS_FORMAT: &str = "timegrapher.positions-test/1";

/// A finished test's results as saved: a test just after winding, for
/// the 24 hour half, or a 24 hour half with the full-wind results it was
/// set against.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct FullWind {
    /// [`RESULTS_FORMAT`].
    pub format: String,
    /// When the test began: `2026-10-08T21:04:05.123Z`, and Unix seconds.
    pub began_utc: String,
    pub began_unix: f64,
    /// The watch's name and the calibre as they were then, or empty.
    pub watch: String,
    pub calibre: String,
    /// The beat rate and lift angle the test was read at, and its
    /// settling and measuring times in seconds: absent from files saved
    /// before they were kept.
    #[serde(default)]
    pub bph: Option<u32>,
    #[serde(default)]
    pub lift_angle_deg: Option<f64>,
    #[serde(default)]
    pub settle_s: Option<f64>,
    #[serde(default)]
    pub measure_s: Option<f64>,
    /// Each position, in the order measured.
    pub positions: Vec<KeptRow>,
    /// For the 24 hour half: hours since the full-wind test began, to a
    /// tenth, and that test's results, which this one was set against.
    /// Absent for a full-wind test.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind_h: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<Box<FullWind>>,
    /// The figures are the listening's, not the take's sound as saved:
    /// that read failed, or never finished (#1958), and they can be from
    /// before a setting saved beside them, so the take opened again reads
    /// them again (#4490). Absent when they are the take's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub listened: bool,
    /// The [`engine`] that read the figures: a take kept by another is read
    /// again by this one (#4859). Absent in a save from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Read from its file as kept by another engine, as the full-wind
    /// test's take can't be read again: the two halves are read again
    /// together or not at all (#4859).
    #[serde(skip)]
    pub full_wind_unread: bool,
    /// The stops of a test of positions picked, in order (#3705; typed angles
    /// too, in one made before it): its 24 hour half runs them again.
    /// Absent for the six or ten, and from every file saved before; read as absent where this build
    /// can't read them (a later build's stop), so the file still opens
    /// and its positions are the list (Felix 49).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "kept_stops"
    )]
    pub stops: Vec<Stop>,
    /// A whole-sphere test's own figures (#3064), its positions then `stops`
    /// and each row every visit to its position. Absent for any other test,
    /// and read as absent where this build can't read it: the file is then
    /// that of a test of its `stops`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "kept_sphere"
    )]
    pub sphere: Option<WholeSphere>,
}

/// The engine this build reads figures with, as core tells two apart
/// ([`timegrapher_core::library::engine`]).
pub fn engine() -> Option<String> {
    let (version, source) = timegrapher_core::library::engine();
    Some(format!("{version}+{source}"))
}

/// A results file's `stops`, none where this build can't read them.
fn kept_stops<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Stop>, D::Error> {
    use serde::Deserialize;
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// A results file's `sphere`, none where this build can't read it.
fn kept_sphere<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<WholeSphere>, D::Error> {
    use serde::Deserialize;
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// One position's figures from the full-wind test.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KeptRow {
    /// The position's code as the app writes it in session.toml and
    /// session.json: DU, DD, CD, CL, CU, CR; typed angles' written form
    /// (core `Position::file_code`).
    pub position: String,
    pub rate_s_per_day: Option<f64>,
    pub amplitude_deg: Option<f64>,
    /// A size, from the unlock where found, ms.
    pub beat_error_ms: Option<f64>,
    /// Older saved rows retain an unknown source.
    #[serde(default)]
    pub beat_error_source: Option<session::BeatErrorSource>,
    /// The reading's ±s, as the live table takes them
    /// ([`FigureSes::of`]): `rate_se_s_per_day`, `amplitude_se_deg`,
    /// `beat_error_se_ms`, so a saved test opened again writes the ±s it
    /// was shown with (Norm 157 on #2995). None in a save from before.
    #[serde(flatten, default)]
    pub ses: FigureSes,
    /// Why a motorised stand flagged this reading (#3053), as facts core
    /// words when shown (#3191). Absent for a reading nothing flagged;
    /// older builds ignore it. `stand_note`, the finished words kept
    /// before, is read too.
    #[serde(
        default,
        alias = "stand_note",
        deserialize_with = "timegrapher_core::stand::note::deserialize",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub stand_notes: Vec<StandNote>,
    /// The masks its take's session file gave its stretch when it was read
    /// ([`session::RecordingEntry::masked`]), to tell a mask changed since
    /// (#4223). Absent for none, and in a save from before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masked: Vec<[f64; 2]>,
    /// The clock correction known for its take's input when it was read,
    /// where its rate could rest on it: read with another now, it is read
    /// again (#4872). Absent where the take's own clock log or USB lines
    /// set the rate, and in a save from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correction: Option<timegrapher_core::take::KnownCorrection>,
    /// Whether its rate was corrected for the sound card's clock, by
    /// whatever means ([`Measurement::clock_applied`]), for a change between
    /// two tests (#4878). Absent for no rate, for the listening's figures,
    /// which don't say, and in a save from before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_corrected: Option<bool>,
}

impl KeptRow {
    /// Its figures as `x` measures them.
    pub fn read(&mut self, x: &Measurement) {
        self.rate_s_per_day = x.rate_s_per_day;
        self.amplitude_deg = x.amplitude_deg;
        self.beat_error_ms = x.beat_error();
        self.beat_error_source = x.beat_error_source;
        self.ses = FigureSes::of(x);
        self.correction = x.clock_known;
        self.clock_corrected = (x.rate_s_per_day).map(|_| x.clock_applied.is_some());
    }

    /// Whether its position was read: with too little to read, its row is
    /// dashes.
    pub fn has_figures(&self) -> bool {
        self.rate_s_per_day.is_some() || self.amplitude_deg.is_some()
    }
}

/// `unix` seconds as a report or a run file gives a time, UTC.
pub fn utc_of(unix: f64) -> String {
    timegrapher_core::recorder::utc(
        std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(unix.max(0.0)),
    )
}

pub fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl FullWind {
    /// The list its test ran, which its 24 hour half runs too: its own
    /// pick where it kept its stops, else Ten when it kept a 45° stop.
    pub fn list(&self) -> List {
        if !self.stops.is_empty() {
            return List::Picked;
        }
        List::holding(
            self.positions
                .iter()
                .filter_map(|k| Position::from_name(&k.position)),
        )
    }

    /// The lifts of the full-wind test this half was set against and of
    /// this half, None where not recorded: do amplitudes compare (#1923).
    pub fn lifts(&self) -> [Option<f64>; 2] {
        [
            self.against.as_deref().and_then(|f| f.lift_angle_deg),
            self.lift_angle_deg,
        ]
    }

    /// Whether `other` is this same test's results, read as they may be.
    pub fn same_test(&self, other: &FullWind) -> bool {
        self.began_unix == other.began_unix
    }

    /// Hours since this test began, at `now_unix`.
    pub fn hours_ago(&self, now_unix: f64) -> f64 {
        (now_unix - self.began_unix) / 3600.0
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    /// Read a file saved by [`FullWind::to_json`], or say why not.
    pub fn from_json(text: &str) -> Result<FullWind, String> {
        let f: FullWind =
            serde_json::from_str(text).map_err(|e| format!("not a saved Positions Test ({e})"))?;
        if f.format != RESULTS_FORMAT {
            return Err(format!("a format this app doesn't read ({})", f.format));
        }
        if f.positions.is_empty() {
            return Err("no positions in it".into());
        }
        Ok(f)
    }
}

/// The full-wind tests kept in the takes folder `takes` (each take's
/// [`RESULTS_FILE`]) that began [`FULL_WIND_HOURS`] before `now_unix`,
/// newest first: those a watch's 24 hours after test can be set against,
/// for the one testing to pick from. A 24 hour half's results are never
/// among them.
pub fn full_winds_in(takes: &std::path::Path, now_unix: f64) -> Vec<FullWind> {
    let mut out: Vec<FullWind> = full_winds(takes)
        .map(|(_, f)| f)
        .filter(|f| FULL_WIND_HOURS.contains(&f.hours_ago(now_unix)))
        .collect();
    out.sort_by(|a, b| b.began_unix.total_cmp(&a.began_unix));
    out
}

/// Every full-wind test kept in the takes folder `takes`, with its take's
/// folder. A whole-sphere test has no test 24 hours after it.
pub fn full_winds(takes: &std::path::Path) -> impl Iterator<Item = (std::path::PathBuf, FullWind)> {
    let dirs = std::fs::read_dir(takes).into_iter().flatten().flatten();
    dirs.filter_map(|e| {
        let text = std::fs::read_to_string(e.path().join(RESULTS_FILE)).ok()?;
        Some((e.path(), FullWind::from_json(&text).ok()?))
    })
    .filter(|(_, f)| f.wind_h.is_none() && f.sphere.is_none())
}

/// A full-wind test as the list to pick from names it: when it began and
/// what it measured, "2026-10-27 18:58 UTC · 6 positions", or
/// "… · Dial Up only" for a test stopped after one.
pub fn choice_text(full: &FullWind, names: crate::app::position::Names) -> String {
    let measured = match full.positions.as_slice() {
        [one] => format!(
            "{} only",
            Position::from_name(&one.position).map_or(one.position.as_str(), |p| p.name_in(names))
        ),
        all => format!("{} positions", all.len()),
    };
    format!("{} · {measured}", began_text(&full.began_utc))
}

/// How long before a 24 hours after test its full-wind test began, hours.
pub const FULL_WIND_HOURS: std::ops::RangeInclusive<f64> = 12.0..=36.0;

/// [`FULL_WIND_HOURS`] in words: "12 to 36 hours ago".
pub fn full_wind_ago() -> String {
    format!(
        "{:.0} to {:.0} hours ago",
        FULL_WIND_HOURS.start(),
        FULL_WIND_HOURS.end()
    )
}

pub use timegrapher_core::plan::EACH_POSITION_S as MEASURE_S;
/// Seconds the watch is left to settle after it is turned, and then
/// measured, unless set otherwise in the pane: the project's choice. A
/// minute brings the rate's ± near half a second a day. The settling is
/// core's, as `session` reads a take.
pub use timegrapher_core::take::SETTLE_S;
/// The times the pane lets be set, seconds.
pub const SETTLE_RANGE: std::ops::RangeInclusive<f64> = 5.0..=600.0;
pub const MEASURE_RANGE: std::ops::RangeInclusive<f64> = 20.0..=3600.0;

/// The watch and how it was read, for the saved and copied results.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    /// The watch's name and the calibre, or empty when not set.
    pub watch: String,
    pub calibre: String,
    pub bph: Option<u32>,
    pub lift_angle_deg: f64,
    /// The names the report gives positions (#1994).
    pub names: crate::app::position::Names,
    /// Why each position with no figures has none, as the pane's rows name
    /// them, where a test on the Bench doesn't say it itself.
    pub unread: Vec<String>,
    /// The temperature of the take it is of, where one was given (#739).
    pub temperature: timegrapher_core::temperature::Given,
}

impl About {
    /// The lines for what is saved and copied, `own` first, in its names.
    fn unread_in_names(&self, own: Vec<String>) -> Vec<String> {
        let all = own.iter().chain(&self.unread);
        all.map(|l| self.names.rename(l)).collect()
    }
}

/// The app's order: the two horizontals, then crown down, left, up, right.
pub const ORDER: [Position; 6] = [
    Position::DialUp,
    Position::DialDown,
    Position::CrownDown,
    Position::CrownLeft,
    Position::CrownUp,
    Position::CrownRight,
];

/// The ten, in core's one order ([`timegrapher_core::plan::picks::ORDER`]):
/// the two horizontals, then the eight upright stops, 45° apart, the same
/// way round the dial throughout.
pub const TEN_ORDER: [Position; 10] = [
    Position::DialUp,
    Position::DialDown,
    Position::CrownDown,
    Position::Up7h30,
    Position::CrownLeft,
    Position::Up4h30,
    Position::CrownUp,
    Position::Up1h30,
    Position::CrownRight,
    Position::Up10h30,
];

/// Which positions a Positions Test measures, for the words that name
/// them: the six, the ten, or a pick of its own (#3705).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Six,
    Ten,
    /// Any other pick, in its own order, kept with the results
    /// ([`Test::of_stops`]): typed angles too, in a test of My List made
    /// before #3705.
    Picked,
    /// A whole-sphere test, as the next one is named (#3064).
    Sphere(SphereSize),
}

impl List {
    /// The list a test of `ps`, in their order, is.
    pub fn of(ps: &[Position]) -> List {
        if ps == ORDER {
            List::Six
        } else if ps == TEN_ORDER {
            List::Ten
        } else {
            List::Picked
        }
    }

    /// Its positions as a sentence names them.
    pub fn positions(self) -> &'static str {
        match self {
            List::Six => "the six positions",
            List::Ten => "the ten positions",
            List::Picked => "the positions picked",
            List::Sphere(SphereSize::P26) => "26 positions over the whole sphere",
            List::Sphere(SphereSize::P50) => "50 positions over the whole sphere",
            List::Sphere(SphereSize::P100) => "100 positions over the whole sphere",
        }
    }

    /// The positions it measures, in order; none for a pick, which is
    /// kept with its test ([`Test::of_stops`]).
    pub fn order(self) -> &'static [Position] {
        match self {
            List::Six => &ORDER,
            List::Ten => &TEN_ORDER,
            List::Picked | List::Sphere(_) => &[],
        }
    }

    /// The list that holds every one of `positions`: the six where they
    /// are all among them, else ten. A 24 hour half runs the list its
    /// full-wind test ran.
    pub fn holding(positions: impl IntoIterator<Item = Position>) -> List {
        let mut ps = positions.into_iter();
        if ps.all(|p| ORDER.contains(&p)) {
            List::Six
        } else {
            List::Ten
        }
    }
}

/// The order the Dynamic Poise test runs its eight upright stops in, core's
/// ([`session::Position::POISE_RUN`]): half way round, then 45° on, and so
/// on (#4359). Its tables list them round the dial ([`Kind::rows`]).
pub const POISE_ORDER: [Position; 8] = [
    Position::CrownDown,
    Position::CrownUp,
    Position::Up1h30,
    Position::Up7h30,
    Position::CrownLeft,
    Position::CrownRight,
    Position::Up10h30,
    Position::Up4h30,
];

/// Which guided test: the six positions, the eight upright stops of the
/// Dynamic Poise test, or the Complication Test's Off, On, Off in one
/// position. All run the same way; they differ in their steps, their
/// names and their tables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Positions,
    Poise,
    /// Off, On, Off with the watch in one position (#1576).
    Complication,
}

impl Kind {
    /// The positions in the order the test leads the watch through them.
    /// The Complication Test's stay in the position the card shows, so
    /// they are set as the test is made ([`Test::complication`]).
    pub fn order(self) -> &'static [Position] {
        match self {
            Kind::Positions => &ORDER,
            Kind::Poise => &POISE_ORDER,
            Kind::Complication => &[],
        }
    }

    /// The positions in the order the test's table lists them: a Dynamic
    /// Poise test's round the dial ([`session::Position::UPRIGHT`]),
    /// whatever order it runs them in (#4359); any other's as it runs.
    pub fn rows(self) -> &'static [Position] {
        match self {
            Kind::Poise => &TEN_ORDER[TEN_ORDER.len() - POISE_ORDER.len()..],
            _ => self.order(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Positions => TakeTest::Positions.name(),
            Kind::Poise => TakeTest::Poise.name(),
            Kind::Complication => TakeTest::Complication.name(),
        }
    }

    /// What the strip says over time the test didn't use.
    pub fn not_used(self) -> &'static str {
        match self {
            Kind::Positions => NOT_USED,
            Kind::Poise => NOT_USED_POISE,
            Kind::Complication => NOT_USED_COMPLICATION,
        }
    }

    /// A position's code on the test's buttons and chips: the Positions
    /// Test's DU … CR, and the hour at the top for the upright stops, as
    /// the stand names them.
    pub fn code(self, p: Position) -> &'static str {
        match self {
            Kind::Positions | Kind::Complication => p.code(),
            Kind::Poise => p.witschi(),
        }
    }
}

/// Where the test is in the position it is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// Seconds of settling left.
    Settling(f64),
    /// Seconds measured so far.
    Measuring(f64),
    /// Measured; waiting for the watch to be turned to the next position.
    Turn,
    /// The station's stand is turning the watch (#3030, S9b): to the
    /// first position before the test begins, or on to the next once a
    /// position is measured.
    Moving,
    /// Paused by the watchmaker: this position is settled and measured
    /// again from the start on Resume.
    Paused,
    /// Held by the E-STOP (#3285): after All Clear this position settles
    /// and measures the time it has left.
    Held,
    Finished,
}

/// What the strip says over the time the test didn't use: the settling
/// in each position, the rest of the time in a position that wasn't
/// measured (waiting to be turned, a measurement started again), and the
/// time before the test began.
pub const SETTLING: &str = "Settling";
pub const NOT_USED: &str = "Not Used for Positions Test";
pub const NOT_USED_POISE: &str = "Not Used for Dynamic Poise Test";
pub const NOT_USED_COMPLICATION: &str = "Not Used for Complication Test";
pub const BEFORE_TEST: &str = "Before Test";

/// What the pane's buttons asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Next,
    Redo,
    Pause,
    Resume,
    /// Set aside the earlier results loaded for the 24 hour half.
    ClearEarlier,
}

pub struct Test {
    pub kind: Kind,
    /// The stop of each step, in order (#3062): the Positions Test's
    /// list, the Dynamic Poise test's stops, or the Complication Test's
    /// one position three times.
    stops: Vec<Stop>,
    /// The position of each stop, in order: typed angles are their own
    /// ([`Position::Typed`], step A1d2).
    order: Vec<Position>,
    /// The Positions Test's list it runs: Six for the other tests.
    list: List,
    /// Whether it is a whole-sphere test (#3064), its `stops` two rounds of
    /// its positions, then its third visits.
    sphere: Option<sphere::SphereRun>,
    pub bph_set: Option<u32>,
    /// The breaks an opened take lists, with their gaps: empty for a test
    /// listening, which is read again from its take as saved.
    pub breaks: Vec<timegrapher_core::breaks::Break>,
    /// The lift angle the readings are read at, for setting them against
    /// a full-wind test read at another (#1884).
    pub lift_deg: Option<f64>,
    pub step: usize,
    /// When the watch was put in this step's position, seconds of the
    /// session's sound; set on the first frame that has a session.
    start: Option<f64>,
    /// When the test began, seconds of the session's sound: the first
    /// position's first start.
    began: Option<f64>,
    /// The measured stretch of each position done so far.
    spans: Vec<(Position, f64, f64)>,
    /// The time the test didn't use, from the steps before this one:
    /// start, end and why ([`SETTLING`], or [`NOT_USED`] while the watch
    /// waited to be turned or a measurement was started again).
    unused: Vec<(f64, f64, &'static str)>,
    /// Each position's reading as soon as it is measured, in order.
    done: Vec<Reading>,
    /// How many positions were measured as [`Self::done`] was read
    /// ([`Self::read_beside_given_up`], #4518).
    read_beside: usize,
    /// The six readings, once the last position is measured.
    pub readings: Option<Vec<Reading>>,
    /// Seconds of settling and of measuring in each position.
    pub settle_s: f64,
    pub measure_s: f64,
    /// Paused at this second of the session's sound.
    paused: Option<f64>,
    /// Held by the E-STOP since this second of the session's sound.
    holding: Option<f64>,
    /// Each stretch the E-STOP held the test, to the end of the settle
    /// after All Clear, in order: owed back, so a position held part way
    /// finishes its own remaining time (Norm 245 on #3285).
    held: Vec<(f64, f64)>,
    /// When the test was started, Unix seconds.
    pub began_unix: f64,
    /// For the 24 hour half: the full-wind test it follows, and the hours
    /// since that one began, to a tenth (the readings' `wind_h`).
    pub full: Option<(FullWind, f64)>,
    /// The sound cards that one and this were recorded on.
    pub cards: Cards,
    /// Its figures read again from its sound as saved, as it ends (#1958).
    pub saved_read: SavedRead,
    /// The positions that read left out, and core's reason for each: shown
    /// while the figures are that read's ([`Self::unread_lines`]).
    left_out: WhyUnread,
    /// What it was last read again from is its analysis alone (#2070).
    pub from_kept: bool,
    /// Read from its saved take before its lift or masks changed: it is
    /// read from that take again on them (#4166).
    pub saved_read_due: bool,
    /// Its figures were read before the beat rate or escapement on show
    /// was changed: only its saved take read again has them on it (#4196).
    pub before_change: bool,
    /// When live's template built again took over (core's
    /// `LiveAnalyzer::template_switch_s`) as the positions so far were
    /// read: the beats are timed again then, so a switch since reads them
    /// again ([`Self::read_on`], #2510).
    read_after_switch: Option<f64>,
    /// How fast the clock the positions so far were read on runs, ppm;
    /// none for the card's own ([`Self::read_on_another_clock`], #3480).
    read_ppm: Option<f64>,
    /// Whether that clock corrects them: a log too unsure to is theirs too.
    read_corrected: bool,
    /// The names its words give positions in (#1994), the app's choice.
    pub names: crate::app::position::Names,
    /// Whether the take it ran in can carry on listening, so that, ended
    /// whole, its last position can be measured again (#3012): the app's
    /// to say, each frame the test is drawn.
    pub take_carries_on: bool,
    /// The station's stand is turning the watch to this step's position,
    /// before it starts, or on to the next once this one is measured
    /// (#3030, S9b): the test waits, in [`Phase::Moving`]. The app's to
    /// set and clear.
    pub stand_moving: bool,
    /// When the stand's turn under way was asked for, seconds of the
    /// session's sound: nothing heard from then to its arrival is read
    /// (#3749). The app's to set and clear.
    pub turning_from: Option<f64>,
    /// While [`Self::stand_moving`], the stand waits for the person to
    /// say it matches its drawing, and nothing moves yet (plan #3198
    /// step 3). The app's to set and clear.
    pub stand_checking: bool,
    /// While [`Self::stand_moving`], the stand is there and the test waits
    /// only for the sound up to its arrival (#3709). The app's to set and
    /// clear.
    pub stand_arrived: bool,
    /// Why the station's stand stopped turning the watch for this test,
    /// in words, under a plan: the plan stops the test, saying why
    /// (Hugh 179 on #3146).
    pub stand_fault: Option<String>,
    /// [`Self::stand_fault`] is of a measurement the stand didn't hold
    /// still for, and why, not of a turn (#3855).
    pub stand_fell: Option<LeftOut>,
    /// A plan's, watched by nobody: a position measured waits for the
    /// stand's read-back, and is measured again after a slip (#3855).
    pub unattended: bool,
    /// The position just measured waits for it: [`Phase::Moving`].
    reading_back: bool,
    /// Why the stand flagged each step's reading it did, by step (#3030).
    stand_notes: Vec<(usize, Fault)>,
    /// A position's measuring clock has passed 0, even if that time was
    /// later given up (Pause, Measure Again, a Set Up that changed the
    /// stand): the test has begun ([`Test::measured_any`], Hugh 211 on
    /// #3386).
    measured: bool,
    /// [`Self::measured`] as this attempt at the position began: a
    /// reading the stand refused takes back only its own attempt's time
    /// (Hugh 211 on #3386).
    measured_before: bool,
}

/// Where a finished test's figures come from (#1958): the take's sound as
/// saved, read as the take opened again and `timegrapher session` read
/// it, or, until that read is in or where it failed, the listening.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum SavedRead {
    /// Not read again: a test still under way.
    #[default]
    NotRead,
    /// Finished, its figures the listening's until its take is saved and
    /// read again: as it ends, or once its masks change.
    Pending,
    /// Being read again from its take.
    Reading,
    /// Read again: its figures are the take's as saved.
    Read,
    /// It couldn't be read again, and why: its figures are the
    /// listening's.
    Failed(String),
}

impl Test {
    /// The lifts of the full-wind test loaded at the start and of this
    /// one, None where not recorded: do amplitudes compare (#1923).
    pub fn lifts(&self) -> [Option<f64>; 2] {
        [
            self.full.as_ref().and_then(|(f, _)| f.lift_angle_deg),
            self.lift_deg,
        ]
    }

    /// What the two were read on: does a change between them mean anything
    /// (#4878). The listening's figures don't say whether they are
    /// corrected for the sound card's clock: what they were read on does.
    fn read_on_each(&self) -> [ReadOn; 2] {
        let full = self.full.as_ref().map(|(f, _)| kept_on(f, &self.cards[0]));
        let mut own = ReadOn::of(self.readings_so_far(), self.lift_deg);
        for r in &mut own.rates {
            if self.saved_read != SavedRead::Read {
                r.corrected = Some(self.read_corrected);
            }
            r.card = r.card.take().or_else(|| self.cards[1].clone());
        }
        [full.unwrap_or_default(), own]
    }

    pub fn new() -> Self {
        Test {
            kind: Kind::Positions,
            stops: ORDER.iter().map(|p| p.core().into()).collect(),
            order: ORDER.to_vec(),
            list: List::Six,
            sphere: None,
            bph_set: None,
            breaks: Vec::new(),
            lift_deg: None,
            step: 0,
            start: None,
            began: None,
            spans: Vec::new(),
            unused: Vec::new(),
            done: Vec::new(),
            read_beside: 0,
            readings: None,
            settle_s: SETTLE_S,
            measure_s: MEASURE_S,
            paused: None,
            holding: None,
            held: Vec::new(),
            began_unix: unix_now(),
            full: None,
            cards: [None, None],
            saved_read: SavedRead::NotRead,
            left_out: WhyUnread::new(),
            from_kept: false,
            saved_read_due: false,
            before_change: false,
            read_after_switch: None,
            read_ppm: None,
            read_corrected: false,
            names: Default::default(),
            take_carries_on: false,
            stand_moving: false,
            turning_from: None,
            stand_checking: false,
            stand_arrived: false,
            stand_fault: None,
            stand_fell: None,
            unattended: false,
            reading_back: false,
            stand_notes: Vec::new(),
            measured: false,
            measured_before: false,
        }
    }

    /// A Positions Test of `ps`, in their order; the six for none.
    pub fn of_positions(ps: &[session::Position]) -> Self {
        let order: Vec<Position> = (ps.iter()).filter_map(|p| Position::of_core(*p)).collect();
        let stops: Vec<Stop> = ps.iter().map(|p| (*p).into()).collect();
        match List::of(&order) {
            List::Picked => Test::of_stops(&stops).unwrap_or_else(Test::new),
            list => Test::of_list(list),
        }
    }

    /// A Positions Test of `list`'s positions, in its order: Six or
    /// Ten (a pick's are [`Test::of_stops`]).
    pub fn of_list(list: List) -> Self {
        Test {
            list,
            ..Test::new()
        }
        .over(list.order().to_vec())
    }

    /// A Positions Test of `stops`, in their order, a pick's or a kept
    /// test's: typed angles, in a test made before #3705, each a row of their own ([`Stop::key`]).
    /// None for no stops, or for typed angles with no name.
    pub fn of_stops(stops: &[Stop]) -> Option<Self> {
        let order: Vec<Position> = stops
            .iter()
            .map(|s| s.key().and_then(Position::of_core))
            .collect::<Option<_>>()?;
        (!order.is_empty()).then(|| {
            Test {
                list: List::Picked,
                ..Test::new()
            }
            .over(order)
        })
    }

    /// The same test over `order`, a stop for each.
    fn over(self, order: Vec<Position>) -> Self {
        Test {
            stops: order.iter().map(|p| p.core().into()).collect(),
            order,
            ..self
        }
    }

    /// A Dynamic Poise test: the eight upright stops, in the order it runs
    /// them ([`POISE_ORDER`]), 9H first.
    pub fn poise() -> Self {
        Test {
            kind: Kind::Poise,
            ..Test::new()
        }
        .over(POISE_ORDER.to_vec())
    }

    /// A Complication Test: the complication off, on, then off again,
    /// with the watch kept at `p` throughout.
    pub fn complication(p: Position) -> Self {
        Test {
            kind: Kind::Complication,
            ..Test::new()
        }
        .over(vec![p; complication::ORDER.len()])
    }

    /// A Complication Test kept with a take, at `p`, its Off, On and Off
    /// stretches `spans`, or the first of them (seconds of the take's
    /// sound), as its session file lists them (#1620): finished but not yet read ([`Self::finish`]).
    /// When it began, in the take's seconds, and how long it settled are
    /// the take's marks', none where it kept none (#3904).
    pub fn saved_complication(
        p: Position,
        spans: &[(f64, f64)],
        (began, settle_s): (Option<f64>, Option<f64>),
    ) -> Option<Self> {
        let (from, to) = *spans.first()?;
        let mut t = Test::complication(p);
        t.spans = spans.iter().map(|&(a, b)| (p, a, b)).collect();
        // The plots are drawn by the test's own times, not the app's.
        (t.settle_s, t.measure_s) = (settle_s.unwrap_or(0.0), to - from);
        t.began = Some(began.unwrap_or(from - t.settle_s));
        t.step = spans.len() - 1;
        Some(t)
    }

    /// The positions this test leads the watch through, in order.
    pub fn order(&self) -> &[Position] {
        &self.order
    }

    /// The positions in the order this test's table lists them
    /// ([`Kind::rows`]).
    pub fn rows(&self) -> &[Position] {
        match self.kind {
            Kind::Poise => self.kind.rows(),
            _ => self.order(),
        }
    }

    /// The stops this test measures, in order (#3062).
    pub fn stops(&self) -> &[Stop] {
        &self.stops
    }

    /// This step's stop, the last once past it.
    pub fn this_stop(&self) -> &Stop {
        &self.stops[self.step.min(self.stops.len() - 1)]
    }

    /// The next step's stop; none after the last.
    pub fn next_stop(&self) -> Option<&Stop> {
        self.stops.get(self.step + 1)
    }

    /// Step `i`'s code on the buttons and chips: a position's code, or
    /// the Complication Test's Off and On.
    pub fn step_code(&self, i: usize) -> &'static str {
        match self.kind {
            Kind::Complication => complication::ORDER.get(i).map_or("", |s| s.name()),
            // The Positions Test's in the names chosen (#1994); Dynamic
            // Poise's too where they name the 45° stops by the hour, and
            // by the hour at the top, as its stand is turned, otherwise.
            Kind::Positions => self.order.get(i).map_or("", |&p| p.code_in(self.names)),
            Kind::Poise if !self.poise_by_top() => {
                self.order.get(i).map_or("", |&p| p.code_in(self.names))
            }
            k => self.order.get(i).map_or("", |&p| k.code(p)),
        }
    }

    /// Whether Dynamic Poise names its stops by the hour at the top, as
    /// before: in Crown and Pendant, which name the 45° stops so. Hour Up
    /// and Hour Down name them in their own way, with no H in Hour Down
    /// (Hugh on #1994).
    pub fn poise_by_top(&self) -> bool {
        matches!(
            self.names,
            crate::app::position::Names::Crown | crate::app::position::Names::Pendant
        )
    }

    /// Step `i` named in words: the position, or "Complication On".
    pub fn step_name(&self, i: usize) -> String {
        match self.kind {
            Kind::Complication => format!("Complication {}", self.step_code(i)),
            _ => self
                .order
                .get(i)
                .map_or(String::new(), |p| p.name_in(self.names).to_string()),
        }
    }

    /// How the watch is for step `i`, after "once the watch is" or "with":
    /// "dial up", "the complication on", or typed angles named with their
    /// angles, "at Wrist Out (tilt 30°, rotation 90°)".
    fn step_state(&self, i: usize) -> String {
        match self.kind {
            Kind::Complication => {
                format!("the complication {}", self.step_code(i).to_lowercase())
            }
            _ => match self.typed_at(i) {
                Some(at) => at,
                None => self.step_name(i).to_lowercase(),
            },
        }
    }

    /// What to do with the watch to measure step `i` again: "put the
    /// watch back dial up", or for typed angles, where the stand holds
    /// it, "leave the watch at Wrist Out (tilt 30°, rotation 90°)"
    /// (Hugh 180).
    fn again_place(&self, i: usize) -> String {
        match self.typed_at(i) {
            Some(at) => format!("leave the watch {at}"),
            None => format!("put the watch back {}", self.step_state(i)),
        }
    }

    /// Typed angles' place for step `i`, named with its angles; none for
    /// a position.
    fn typed_at(&self, i: usize) -> Option<String> {
        let p = self.order.get(i).filter(|p| p.is_typed())?;
        Some(format!("at {}", p.core().code()))
    }

    /// The same test with its own settling and measuring times, seconds.
    pub fn timed(mut self, settle_s: f64, measure_s: f64) -> Self {
        self.settle_s = settle_s;
        self.measure_s = measure_s;
        self
    }

    /// A test of the positions saved test `full` ran, in its order: the
    /// stops it kept, else the six, or ten where it measured a 45° stop
    /// ([`List::holding`]).
    fn again(full: &FullWind) -> Self {
        Test::of_stops(&full.stops).unwrap_or_else(|| Test::of_list(full.list()))
    }

    /// The same positions [again](Test::again), after the full-wind test
    /// `full`, with the watch neither wound nor worn since.
    pub fn after(full: FullWind) -> Self {
        let mut t = Test::again(&full);
        let h = timegrapher_core::full_wind::hours_since(full.began_unix, t.began_unix);
        t.full = Some((full, h.max(0.1)));
        t
    }

    /// Hours since the watch was fully wound: none for a full-wind test.
    pub fn wind_h(&self) -> Option<f64> {
        self.full.as_ref().map(|f| f.1)
    }

    /// The finished Positions Test's results, to keep beside its take: a
    /// full-wind test's for the 24 hour half, or a 24 hour half's with the
    /// results it was set against. None for an unfinished test.
    pub fn kept(&self, about: &About) -> Option<FullWind> {
        self.readings.as_ref()?;
        self.kept_so_far(about)
    }

    /// [`Self::kept`], and an unfinished test's too, as Stop Test would
    /// keep it: the positions it has finished, once there is one (#4191).
    pub fn kept_so_far(&self, about: &About) -> Option<FullWind> {
        if self.kind != Kind::Positions || !self.has_results() {
            return None;
        }
        let listened = self.readings.is_none() || self.listened();
        let (positions, sphere) = match self.sphere_size() {
            Some(size) => {
                let (rows, whole) = self.sphere_kept(size);
                (rows, Some(whole))
            }
            None => (self.rows_kept(), None),
        };
        let positions = (positions.into_iter())
            .map(|mut row| {
                row.clock_corrected = row.clock_corrected.filter(|_| !listened);
                row
            })
            .collect();
        Some(FullWind {
            format: RESULTS_FORMAT.into(),
            began_utc: self.began_utc(),
            began_unix: self.began_unix,
            watch: about.watch.trim().to_string(),
            calibre: about.calibre.clone(),
            bph: about.bph,
            lift_angle_deg: Some(about.lift_angle_deg),
            settle_s: Some(self.settle_s),
            measure_s: Some(self.measure_s),
            positions,
            wind_h: self.wind_h(),
            against: self.full.as_ref().map(|f| Box::new(f.0.clone())),
            listened,
            engine: engine(),
            full_wind_unread: false,
            stops: match (self.sphere_size(), self.list) {
                (Some(size), _) => size.stops(),
                (None, List::Picked) => self.stops.clone(),
                _ => Vec::new(),
            },
            sphere,
        })
    }

    /// A row for each step measured, as its results keep it: one reading a
    /// step, in step order (`finish`, `finish_saved`), so reading i is step
    /// i, whose note it keeps.
    fn rows_kept(&self) -> Vec<KeptRow> {
        let readings = self.readings_so_far().iter().enumerate();
        let row = |(i, r): (usize, &Reading)| {
            let mut row = KeptRow {
                position: r.position.file_code().to_string(),
                stand_notes: self.stand_flag(i).into_iter().collect(),
                ..Default::default()
            };
            row.read(&r.measurement);
            row
        };
        readings.map(row).collect()
    }

    /// When the test began: `2026-10-08T21:04:05.123Z`.
    pub fn began_utc(&self) -> String {
        utc_of(self.began_unix)
    }

    /// When the test began, seconds of the session's sound: the first
    /// step's first start. None before its first frame.
    pub fn began_s(&self) -> Option<f64> {
        self.began
    }

    pub fn position(&self) -> Position {
        let order = self.order();
        order[self.step.min(order.len() - 1)]
    }

    /// The measured stretch of each position done so far: position,
    /// start and end in seconds of the session.
    pub fn stretches(&self) -> &[(Position, f64, f64)] {
        &self.spans
    }

    pub fn next_position(&self) -> Option<Position> {
        self.order().get(self.step + 1).copied()
    }

    /// Seconds of this step's settle still to come at `now`, as
    /// [`Test::tick`] finds them, without moving the test on: the cards
    /// show the test's opening settle as they do a move's (Walter on
    /// #2036). Paused, nothing settles: `pause` clears `start` until
    /// Resume starts the settle again.
    pub fn settling_left(&self, now: f64) -> Option<f64> {
        if self.readings.is_some() || self.holding.is_some() {
            return None;
        }
        let (from, _) = self.window(self.start?);
        (now < from).then_some(from - now)
    }

    /// Move the test on to `now`, seconds of the session's sound. Records
    /// the position's measured stretch once it is complete.
    pub fn tick(&mut self, now: f64) -> Phase {
        if self.readings.is_some() {
            return Phase::Finished;
        }
        // A plan's stand turning back to a position it slipped in says so.
        if self.paused.is_some() && !(self.unattended && self.stand_moving) {
            return Phase::Paused;
        }
        if self.holding.is_some() {
            return Phase::Held;
        }
        // The stand turns the watch: to the first position before the test
        // begins (its settle starts once it is there), or on from one
        // measured.
        if self.stand_moving && (self.start.is_none() || self.spans.len() > self.step)
            || self.reading_back
        {
            return Phase::Moving;
        }
        if self.start.is_none() {
            self.measured_before = self.measured;
        }
        let start = *self.start.get_or_insert(now);
        self.began.get_or_insert(start);
        if let Some(left) = self.settling_left(now) {
            return Phase::Settling(left);
        }
        // All Clear's settle, at the end of a held stretch.
        if let Some(&(_, b)) = self.held.iter().find(|&&(a, b)| a <= now && now < b) {
            return Phase::Settling(b - now);
        }
        let (from, to) = self.window(start);
        if now < to {
            let measured = now - from - self.held_in(from, now);
            self.measured |= measured > 0.0;
            return Phase::Measuring(measured);
        }
        self.measured = true;
        if self.spans.len() <= self.step {
            self.spans.push((self.position(), from, to));
            self.reading_back = self.unattended;
        }
        match self.reading_back {
            true => Phase::Moving,
            false => Phase::Turn,
        }
    }

    /// Whether the position just measured waits for the stand's read-back.
    pub fn reading_back(&self) -> bool {
        self.reading_back
    }

    /// The stand was in place to the measurement's end.
    pub fn read_back(&mut self) {
        self.reading_back = false;
    }

    /// The first position settles from `t`, the second Start is heard at.
    pub fn begins_at(&mut self, t: f64) {
        self.start = Some(t);
    }

    /// Stop settling or measuring this position at `now`, until Resume.
    pub fn pause(&mut self, now: f64) {
        if self.paused.is_some() || self.readings.is_some() {
            return;
        }
        self.close_step(now, true);
        self.forget_step();
        self.start = None;
        self.paused = Some(now);
    }

    /// The stand refused to start this position's reading at `now`: it is
    /// paused, and this attempt's time was never a measurement, as no
    /// reading started. Time measured before it, and given up, still
    /// counts ([`Test::measured_any`], Hugh 211 on #3386).
    pub fn reading_refused(&mut self, now: f64) {
        self.pause(now);
        self.measured = self.measured_before || !self.spans.is_empty();
    }

    /// Whether settling and measuring are paused, until Resume.
    pub fn is_paused(&self) -> bool {
        self.paused.is_some()
    }

    /// Held by the E-STOP from `now`: nothing settles or is measured
    /// until [`Self::unhold`].
    pub fn hold(&mut self, now: f64) {
        if self.readings.is_none() && self.holding.is_none() {
            self.holding = Some(now);
        }
    }

    /// Held while Set Up changed the stand's set-up (Norm 258 on #3348):
    /// the held stretch starts back where this position began to be
    /// measured, so it measures its whole time again after the settle,
    /// and nothing of it before the hold counts. That second, if the
    /// position had begun to be measured and isn't measured yet.
    pub fn hold_whole(&mut self) -> Option<f64> {
        let held = self.holding?;
        let start = self.start?;
        if self.readings.is_some() || self.spans.len() > self.step {
            return None;
        }
        let (from, _) = self.window(start);
        if from >= held {
            return None;
        }
        // Held stretches inside it are in this one now: owed once.
        self.held.retain(|&(a, _)| a < from);
        self.holding = Some(from);
        // What it measured is given up: the attempt after the hold is a
        // new one.
        self.measured_before = self.measured;
        Some(from)
    }

    /// Whether any position's measuring clock has passed 0, even if that
    /// time was given up since, leaving out a reading the stand refused
    /// to start: only a test whose stand fails before then stopped before
    /// it began (Hugh 211 on #3357 and #3386).
    pub fn measured_any(&self) -> bool {
        self.measured
    }

    /// Whether the E-STOP holds the test.
    pub fn is_held(&self) -> bool {
        self.holding.is_some()
    }

    /// All Clear: the held stretch runs to `to`, the end of the settle
    /// after it, and is owed back: the position held part way settles
    /// and measures the time it had left from there.
    pub fn unhold(&mut self, to: f64) {
        let Some(from) = self.holding.take() else {
            return;
        };
        // A second E-STOP inside All Clear's settle: one held stretch,
        // owed once (Norm 249 on #3292).
        match self.held.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => self.held.push((from, to.max(from))),
        }
    }

    /// Seconds held between `a` and `b`.
    fn held_in(&self, a: f64, b: f64) -> f64 {
        let span = |&(x, y): &(f64, f64)| (y.min(b) - x.max(a)).max(0.0);
        self.held.iter().map(span).sum()
    }

    /// The second at which `d` seconds have gone by from `t0`, not
    /// counting the held stretches.
    fn past_held(&self, t0: f64, d: f64) -> f64 {
        let mut t = t0 + d;
        for &(a, b) in &self.held {
            let a = a.max(t0);
            if b > a && a < t {
                t += b - a;
            }
        }
        t
    }

    /// Settle and measure this position again, from `now`.
    pub fn resume(&mut self, now: f64) {
        if let Some(p) = self.paused.take() {
            // Before the test began, the time is Before Test's.
            if now > p && self.began.is_some() {
                self.unused.push((p, now, self.kind.not_used()));
            }
            self.start = Some(now);
            self.measured_before = self.measured;
        }
    }

    /// Whether a position's stretch is measured but not yet read.
    pub fn needs_reading(&self) -> bool {
        self.readings.is_none() && self.done.len() < self.spans.len()
    }

    /// Whether there are results to keep: the test finished, or a position
    /// has.
    pub fn has_results(&self) -> bool {
        self.readings.is_some() || !self.done.is_empty()
    }

    /// The readings so far: each position measured, in order.
    pub fn readings_so_far(&self) -> &[Reading] {
        self.readings.as_deref().unwrap_or(&self.done)
    }

    /// On to the next position, from `now`. Returns it, or None after the
    /// last, when the readings are to be made.
    pub fn advance(&mut self, now: f64) -> Option<Position> {
        self.close_step(now, false);
        self.step += 1;
        self.start = Some(now);
        self.measured_before = self.measured;
        self.next_or_none()
    }

    fn next_or_none(&self) -> Option<Position> {
        self.order().get(self.step).copied()
    }

    /// Measure this position again from `now`.
    pub fn redo(&mut self, now: f64) {
        if self.paused.is_some() {
            return self.resume(now);
        }
        self.close_step(now, true);
        self.forget_step();
        self.start = Some(now);
        self.measured_before = self.measured;
    }

    /// Nothing measured in this position stands.
    fn forget_step(&mut self) {
        self.reading_back = false;
        self.spans.truncate(self.step);
        self.done.truncate(self.step);
        self.forget_stand_notes(self.step);
    }

    /// The stand's notes on steps `from` on go with their readings.
    fn forget_stand_notes(&mut self, from: usize) {
        self.stand_notes.retain(|&(i, _)| i < from);
    }

    /// Keep core's `fault` on step `step`'s reading, flagged by the stand
    /// (#3030), while that step's measurement stands: one that comes
    /// back after it was measured again is let go.
    pub fn note_stand(&mut self, step: usize, fault: Fault) {
        if self.spans.len() > step && self.stand_notes.iter().all(|(i, _)| *i != step) {
            self.stand_notes.push((step, fault));
            self.stand_notes.sort_by_key(|(i, _)| *i);
        }
    }

    /// The stand's notes on the readings so far, in step order, for the
    /// notes under the test's table.
    pub fn stand_notes(&self) -> impl Iterator<Item = String> + '_ {
        (self.stand_notes.iter()).map(|(i, f)| f.words(&self.row_label(*i)))
    }

    /// The stand's note on step `step`'s reading, where it flagged it,
    /// to keep with the take (#3053).
    pub fn stand_flag(&self, step: usize) -> Option<StandNote> {
        let (_, fault) = self.stand_notes.iter().find(|(i, _)| *i == step)?;
        Some(StandNote {
            position: Some(self.order.get(step)?.core().file_code().to_string()),
            start_s: None,
            end_s: None,
            fault: fault.clone(),
        })
    }

    /// Step `step`'s position as its row in the test's table names it,
    /// for core's note on its reading.
    pub fn row_label(&self, step: usize) -> String {
        self.order
            .get(step)
            .map_or_else(String::new, |p| self.kind.row_label(p.core()))
    }

    /// Whether it ended whole: every position measured, and read.
    pub(crate) fn ended_whole(&self) -> bool {
        let n = self.order().len();
        self.readings.is_some() && self.step >= n && self.spans.len() == n
    }

    /// Whether it ended whole with no regular beat heard in any position:
    /// none gave a rate, a beat rate off every standard one, or an
    /// amplitude.
    pub fn heard_nothing(&self) -> bool {
        let heard = |r: &Reading| r.measured().is_some() || r.measurement.amplitude_deg.is_some();
        self.ended_whole() && !self.readings.iter().flatten().any(heard)
    }

    /// The step a finished Positions Test or Dynamic Poise test can
    /// measure again (#3012): its last, once it ended whole and its take
    /// can carry on listening. Not a whole-sphere test's, which visits each
    /// position twice or more.
    pub fn last_again(&self) -> Option<usize> {
        let kind = matches!(self.kind, Kind::Positions | Kind::Poise) && self.sphere.is_none();
        (kind && self.take_carries_on && self.ended_whole()).then(|| self.order().len() - 1)
    }

    /// Ended whole, its last position measured again from `now`, in its
    /// take carried on (#3012): that position's stretch, and the time
    /// since the test ended, aren't used, and the test runs again from
    /// its settle in that position, to end by itself once it is measured.
    /// False, and nothing changed, for a test that didn't end whole.
    pub fn measure_last_again(&mut self, now: f64) -> bool {
        if !self.ended_whole() {
            return false;
        }
        let last = self.order().len() - 1;
        let not_used = self.kind.not_used();
        if let Some(&(_, from, to)) = self.spans.last() {
            self.unused.push((from, to, not_used));
        }
        // Since the test ended: `advance` started the step after the last.
        if let Some(ended) = self.start.filter(|&e| now > e) {
            self.unused.push((ended, now, not_used));
        }
        // Its stand was let go as it ended: nothing reads this one back.
        self.unattended = false;
        self.step = last;
        self.spans.truncate(last);
        self.done.truncate(last);
        self.forget_stand_notes(last);
        self.readings = None;
        self.saved_read = SavedRead::NotRead;
        self.paused = None;
        self.start = Some(now);
        self.measured_before = self.measured;
        true
    }

    /// The time the test doesn't use, up to `now`: the time before it
    /// began, each settling, and what came between a measurement's end (or
    /// a measurement given up) and the next start. The strip marks it so
    /// the sound outside the measured stretches reads as left out.
    pub fn unused(&self, now: f64) -> Vec<(f64, f64, &'static str)> {
        let mut out: Vec<_> = self
            .began
            .filter(|&b| b > 0.0)
            .map(|b| (0.0, b, BEFORE_TEST))
            .into_iter()
            .collect();
        out.extend(self.unused.iter().copied());
        // Once finished, the last step was closed as the test ended.
        if let (Some(s), None) = (self.start, &self.readings) {
            out.extend(self.step_unused(s, now, false));
        }
        if let Some(p) = self.paused.filter(|&p| now > p) {
            out.push((p, now, self.kind.not_used()));
        }
        out
    }

    /// One attempt at a position, started at `start`, seen at `now`.
    fn step_unused(&self, start: f64, now: f64, given_up: bool) -> Vec<(f64, f64, &'static str)> {
        let mut out = Vec::new();
        if now <= start {
            return out;
        }
        let (settled, end) = self.window(start);
        out.push((start, now.min(settled), SETTLING));
        if given_up && now > settled {
            out.push((settled, now, self.kind.not_used()));
        } else if now > end {
            out.push((end, now, self.kind.not_used()));
        }
        out
    }

    /// The test ended at `now` before it finished: what this position
    /// measured so far isn't used either.
    pub fn stop(&mut self, now: f64) {
        // A position already measured, waiting to be turned, keeps its
        // measurement: only the wait since is unused. One not read back
        // yet has none.
        if self.reading_back {
            self.forget_step();
        }
        let measured = self.spans.len() > self.step;
        self.close_step(now, !measured);
        if let Some(p) = self.paused.take().filter(|&p| now > p) {
            self.unused.push((p, now, self.kind.not_used()));
        }
        self.unhold(now);
        self.start = None;
    }

    /// Keep this attempt's unused time, at `now` as it ends.
    fn close_step(&mut self, now: f64, given_up: bool) {
        if let Some(s) = self.start {
            let u = self.step_unused(s, now, given_up);
            self.unused.extend(u);
        }
    }

    /// The stretches the test measures, up to `now`: each position done,
    /// and the one under way as far as it has got.
    pub fn measured(&self, now: f64) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = self.spans.iter().map(|&(_, a, b)| (a, b)).collect();
        if let (Some(s), None, true) = (self.start, &self.readings, self.spans.len() <= self.step) {
            let (from, to) = self.window(s);
            out.extend((now > from).then(|| (from, now.min(to))));
        }
        out
    }

    /// What a position started at `start` measures, as core places a session entry's.
    fn window(&self, start: f64) -> (f64, f64) {
        let (settle, measure) = (Some(self.settle_s), Some(self.measure_s));
        let (from, to) = timegrapher_core::take::measured(start, f64::INFINITY, settle, measure);
        // A held stretch begun before measuring ends with All Clear's
        // settle: measuring starts at its end, the settle cut short not
        // owed again, as a cycled visit's (Norm 249 on #3292). One begun
        // while measuring is owed back (Norm 245 on #3285).
        let measuring = (self.held.iter())
            .filter(|&&(a, b)| a < from && b > start)
            .fold(from, |f, &(_, b)| f.max(b));
        (measuring, self.past_held(measuring, to - from))
    }

    #[cfg(test)]
    fn measured_count(&self) -> usize {
        self.spans.len()
    }

    /// Read each position's stretch of the session, as `session` reads a
    /// recording after its settling time.
    pub fn finish(&mut self, log: &BeatLog, clock: Option<&ClockFit>, masked: &[(f64, f64)]) {
        self.read_corrected = clock.is_some_and(ClockFit::corrects);
        self.readings = Some(self.read_first(self.spans.len(), log, clock, masked));
        self.before_change = false;
    }

    /// The readings of the first `n` positions measured, in order.
    fn read_first(
        &self,
        n: usize,
        log: &BeatLog,
        clock: Option<&ClockFit>,
        masked: &[(f64, f64)],
    ) -> Vec<Reading> {
        let lock_rate = lock_rate_of(log);
        (self.spans.iter().take(n).enumerate())
            .filter_map(|(i, &(_, from, to))| {
                self.reading(i, (from, to), (log, lock_rate), clock, masked)
            })
            .collect()
    }

    /// Its positions' figures as `timegrapher session` reads the take's
    /// sound as saved (#1958): `saved`, one for each position measured,
    /// in order, its seconds measured, beat rate and measurement, from
    /// core's read of each entry of its session file. One left under the
    /// 10 s a reading needs, by a mask, has core's words for that there:
    /// it keeps its row, which has no figures and says why (#4209). Why
    /// not, and nothing changed, when `saved` doesn't hold one for each,
    /// or has no reading for a row with a figure.
    pub fn take_saved(&mut self, saved: Vec<SavedEntry>) -> Result<(), String> {
        let other = || "its session file lists other stretches than the test measured".to_string();
        let was = (self.readings.as_ref())
            .filter(|_| saved.len() == self.spans.len())
            .ok_or_else(other)?;
        let read_at = saved.iter().flatten().next().map(|s| s.1);
        let left_out = (self.spans.iter().zip(&saved))
            .filter_map(|(s, read)| Some((s.0.core(), read.as_ref().err()?.clone())))
            .collect();
        let readings = (saved.into_iter().enumerate()).map(|(i, s)| match s {
            Ok((seconds, bph, m)) => self.reading_of(i, seconds, bph, m).ok_or_else(other),
            Err(why) => {
                let blank = was.get(i).filter(|r| !has_figure(&r.measurement));
                let mut r = blank.cloned().ok_or(why)?;
                (r.bph_set, r.bph) = (self.bph_set, read_at.unwrap_or(r.bph));
                Ok(r)
            }
        });
        self.readings = Some(readings.collect::<Result<_, String>>()?);
        self.saved_read = SavedRead::Read;
        self.left_out = left_out;
        self.before_change = false;
        Ok(())
    }

    /// Whether its saved take was read with no reading at `p`, whose row
    /// then has no figures, and core says why.
    fn is_left_out(&self, p: session::Position) -> bool {
        self.saved_read == SavedRead::Read && self.left_out.iter().any(|l| l.0 == p)
    }

    /// A Positions Test's readings whose notes are their own: those of a
    /// position its saved take left out are [`Self::unread_lines`].
    fn noted(&self) -> Vec<Reading> {
        let own = |r: &&Reading| !self.is_left_out(r.position);
        self.readings_so_far().iter().filter(own).cloned().collect()
    }

    /// Why its saved take has no reading at a position, a line each.
    fn unread_lines(&self) -> Vec<String> {
        let read = (self.left_out.iter()).filter(|l| self.is_left_out(l.0));
        read.map(|l| left_out_line(self.kind, l)).collect()
    }

    /// [`Self::take_saved`] of a take with a reading for every position.
    #[cfg(test)]
    pub fn finish_saved(&mut self, saved: Vec<(f64, u32, Measurement)>) -> bool {
        self.take_saved(saved.into_iter().map(Ok).collect()).is_ok()
    }

    /// Whether its finished figures are the listening's, not yet (or not)
    /// the take's sound as saved.
    pub fn listened(&self) -> bool {
        matches!(
            self.saved_read,
            SavedRead::Pending | SavedRead::Reading | SavedRead::Failed(_)
        )
    }

    /// Where the finished test's figures come from, in a line for under
    /// its table, while they are not the take's sound as saved (#1958).
    /// Stopped with no position measured, it says so, never that its
    /// saved take couldn't be read again: there was nothing to read (#2147).
    pub fn saved_read_note(&self) -> Option<String> {
        if let Some(n) = self.stopped_unmeasured() {
            return Some(n.to_string());
        }
        // With readings, each says why it has no figure.
        if self.heard_nothing() && self.readings_so_far().is_empty() {
            let why = match self.kind {
                Kind::Positions | Kind::Poise => timegrapher_core::test_marks::NOTHING_HEARD,
                Kind::Complication => "No regular beat was heard.",
            };
            return Some(why.to_string());
        }
        match &self.saved_read {
            _ if self.reads_saved() => {
                Some("Analysing the saved take: these figures may change.".to_string())
            }
            SavedRead::Failed(why) if self.before_change => Some(format!(
                "These figures are from before the beat rate or escapement was changed: the \
                 saved take couldn't be analysed again ({why})."
            )),
            SavedRead::Failed(why) => Some(format!(
                "These are the figures heard while listening: the saved take couldn't be \
                 analysed again ({why}). Opened again, the take may read differently."
            )),
            _ => None,
        }
    }

    /// Whether its figures are being read from its saved take, or are about
    /// to be: those on show are the listening's until then.
    pub fn reads_saved(&self) -> bool {
        self.saved_read == SavedRead::Reading || self.saved_read_due
    }

    /// What a finished test stopped before any position was measured says
    /// over its empty table; None for one with a position measured, or not
    /// finished (#2147).
    fn stopped_unmeasured(&self) -> Option<&'static str> {
        let finished_empty = self.readings.as_ref().is_some_and(Vec::is_empty);
        (finished_empty && self.spans.is_empty()).then_some(match self.kind {
            Kind::Positions | Kind::Poise => timegrapher_core::test_marks::NONE_MEASURED,
            Kind::Complication => "The test was stopped before anything was measured.",
        })
    }

    /// End the test with no beat to read its stretches by: the positions
    /// read so far are its readings, so it is finished, not running.
    pub fn end_unread(&mut self) {
        self.readings = Some(std::mem::take(&mut self.done));
    }

    /// Read every position measured so far again, as when the stretches
    /// masked change; a finished test is finished again.
    pub fn reread(
        &mut self,
        log: &BeatLog,
        clock: Option<&ClockFit>,
        masked: &[(f64, f64)],
        settled_s: f64,
    ) {
        self.done.clear();
        if self.readings.is_some() {
            self.finish(log, clock, masked);
            self.ask_saved_read();
        } else {
            self.read_new(log, clock, masked, settled_s);
        }
    }

    /// What it was read on has changed: it is read again from its sound,
    /// its saved take's where it was read from that before, else once the
    /// take is saved.
    pub fn ask_saved_read(&mut self) {
        self.saved_read_due |= !matches!(self.saved_read, SavedRead::NotRead | SavedRead::Pending);
        self.saved_read = SavedRead::Pending;
    }

    /// Step `i`'s stretch of the session, `from` to `to` seconds, leaving
    /// out the stretches `masked` as `session` does. `lock_rate` is `log`'s
    /// ([`lock_rate_of`]), read once for every step: finding it goes through
    /// the whole take's beats (#3572).
    fn reading(
        &self,
        i: usize,
        (from, to): (f64, f64),
        (log, lock_rate): (&BeatLog, Option<f64>),
        clock: Option<&ClockFit>,
        masked: &[(f64, f64)],
    ) -> Option<Reading> {
        // Cut at every jump in the beats, as the whole take is, so no fit
        // runs across one.
        let jumps = crate::steady::reading_breaks(self.breaks.clone(), log);
        // A stop too short for its own ± borrows its noise only from the
        // test's stops, never the turns between (core's rule, #1624).
        let mut stops: Vec<(f64, f64)> = self.spans.iter().map(|&(_, a, b)| (a, b)).collect();
        if !stops.contains(&(from, to)) {
            stops.push((from, to));
        }
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut measurement: Measurement =
            session::measure_reading(log, clock, &jumps, masked, (from, to), &stops);
        // On Auto, a lock off every standard rate gives no rate in s/d, as
        // `session` reads the saved take's positions (#2253).
        measurement.judge_lock_at(self.bph_set, log, lock_rate);
        self.reading_of(i, measurement.measured_s(), log.bph, measurement)
    }

    /// Position `i`'s reading: `measurement` over `seconds` at `bph`.
    fn reading_of(
        &self,
        i: usize,
        seconds: f64,
        bph: u32,
        measurement: Measurement,
    ) -> Option<Reading> {
        let p = *self.order.get(i)?;
        Some(Reading {
            bph_set: self.bph_set,
            // Where the app's set rate came from is step 5's (#2224).
            bph_set_from: None,
            run: None,
            complication: (self.kind == Kind::Complication)
                .then(|| complication::ORDER.get(i).copied())
                .flatten(),
            label: self.step_name(i),
            position: session::Position::parse(p.code())?,
            wind_h: self.wind_h(),
            date: None,
            notes: None,
            duration_s: seconds,
            bph,
            measurement,
            cycles: Vec::new(),
            shape: None,
            reference: None,
            temperature: None,
        })
    }
}

/// A position read from a saved take: its seconds measured, beat rate and
/// measurement, or core's words for one too short to read.
pub type SavedEntry = Result<(f64, u32, Measurement), String>;

/// Whether `m` gives a rate, an amplitude or a beat error.
fn has_figure(m: &Measurement) -> bool {
    m.rate_s_per_day.is_some() || m.amplitude_deg.is_some() || m.beat_error().is_some()
}

/// The title for step `step`, with its buttons' code: "Crown Down (9H, 1
/// of 8)", "Dial Up (DU, 1 of 6, 24.1 h After Full Wind)", "Complication
/// On (2 of 3)" (its name is its code, Hugh on #2128).
fn step_title_at(test: &Test, step: usize) -> String {
    let i = step.min(test.order().len() - 1);
    let (name, n, of) = (test.step_name(i), step + 1, test.order().len());
    // Typed angles' code is their name, said once (#3062, A1d2).
    let code = match test.kind {
        Kind::Complication => String::new(),
        _ if test.order()[i].is_typed() => String::new(),
        _ => format!("{}, ", test.step_code(i)),
    };
    match test.wind_h() {
        Some(h) => format!("{name} ({code}{n} of {of}, {h:.1} h After Full Wind)"),
        None => format!("{name} ({code}{n} of {of})"),
    }
}

/// The step panel at the top of the pane while the test runs, one height
/// throughout: the step drawing at its left (the watch as it should be
/// seen, #2672), the position, a chip for each of the six (done, now, to
/// come), a progress bar for its settling and measuring, one line of what
/// happens next, and Pause and Restart. Stop Test… is on the Listen card.
pub(crate) fn banner(
    ui: &mut egui::Ui,
    test: &Test,
    phase: Phase,
    note: Option<&str>,
) -> Option<Action> {
    let pal = theme::pal(ui);
    let mut action = None;
    let frame = theme::card()
        .fill(pal.accent.gamma_multiply(0.14))
        .inner_margin(egui::Margin::symmetric(14, 10));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        match step_drawing::shown(test, phase) {
            Some(drawn) => {
                ui.horizontal_top(|ui| {
                    step_drawing::draw(ui, drawn);
                    ui.add_space(6.0);
                    ui.vertical(|ui| action = step_panel(ui, test, phase, note));
                });
            }
            None => action = step_panel(ui, test, phase, note),
        }
    });
    action
}

/// The step panel beside its drawing: the title and buttons, what happens
/// next with the chips, and the progress bar.
fn step_panel(ui: &mut egui::Ui, test: &Test, phase: Phase, note: Option<&str>) -> Option<Action> {
    let pal = theme::pal(ui);
    let mut action = None;
    // The panel's own width, before a row of buttons wider than it can
    // widen it: what happens next wraps at the same width in every phase.
    let room = ui.available_width();
    ui.set_width(room);
    let (title, mut detail, frac) = phase_words(test, phase);
    // Only while the stop is under way: after the longer lines, Paused's
    // first, it would grow the panel (#3604).
    let under_way = matches!(phase, Phase::Settling(_) | Phase::Measuring(_));
    if let Some(n) = note.filter(|_| under_way) {
        detail = format!("{detail} · {n}");
    }
    let (first_w, restart_w) = slot_widths(ui, test);
    // The step's buttons on the title's line where every title the
    // test can show fits beside them, else on a row of their own: the
    // title is never cut, and the panel keeps one height (#1955).
    let slots_w = first_w + restart_w + 2.0 * ui.spacing().item_spacing.x;
    let font = theme::semibold(15.0);
    let widest = titles(test)
        .into_iter()
        .map(|t| ui.fonts_mut(|f| f.layout_no_wrap(t, font.clone(), pal.text).size().x))
        .fold(0.0_f32, f32::max);
    let beside = ui.available_width() - slots_w >= widest;
    // Where the two slots together are wider than the panel (a long
    // typed name's Start and Restart), one over the other, each at most
    // the panel's width, folding its words, never cut (Walter 214).
    let stacked = slots_w > room;
    let (first_w, restart_w) = if stacked {
        (first_w.min(room), restart_w.min(room))
    } else {
        (first_w, restart_w)
    };
    let title_label = |ui: &mut egui::Ui| {
        ui.add(egui::Label::new(RichText::new(&title).font(font.clone()).color(pal.text)).wrap());
    };
    if beside {
        ui.horizontal(|ui| {
            let title_w = ui.available_width() - slots_w;
            ui.allocate_ui_with_layout(
                Vec2::new(title_w, 26.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_width(title_w);
                    title_label(ui);
                },
            );
            action = step_buttons(ui, test, phase, first_w, restart_w);
        });
    } else if stacked {
        title_label(ui);
        ui.vertical(|ui| action = step_buttons(ui, test, phase, first_w, restart_w));
    } else {
        title_label(ui);
        ui.horizontal(|ui| action = step_buttons(ui, test, phase, first_w, restart_w));
    }
    // What happens next, wrapped over up to two lines' room, never
    // cut (Hugh on #1955).
    step_line::detail_line(ui, &detail, test, room);
    ui.add_space(4.0);
    ui.add(
        egui::ProgressBar::new(frac.clamp(0.0, 1.0))
            .desired_height(6.0)
            .fill(pal.accent),
    );
    action
}

/// Every title the step panel can show in `test`: each step's own, each
/// turn to the next, and the last.
fn titles(test: &Test) -> Vec<String> {
    let n = test.order().len();
    let mut out: Vec<String> = (0..n).map(|i| step_title_at(test, i)).collect();
    out.extend((0..n).map(|i| turn_title(test, i)));
    out.push(finished_title(test));
    out
}

/// The title on turning from step `i` to the next: the next position
/// first (Hugh on #1955), or the end of the test.
fn turn_title(test: &Test, i: usize) -> String {
    match (test.order().get(i + 1), test.kind) {
        (Some(_), Kind::Complication) => {
            format!(
                "Turn the complication {}",
                test.step_code(i + 1).to_lowercase()
            )
        }
        (Some(_), Kind::Poise) => format!("Done: {}", step_title_at(test, i)),
        (Some(p), Kind::Positions) if p.is_typed() => format!("Next: {}", p.name_in(test.names)),
        (Some(p), Kind::Positions) => format!("Next: {}", p.named(test.names)),
        (None, Kind::Positions) if test.list == List::Picked => match test.order().len() {
            1 => "1 position measured".to_string(),
            n => format!("All {n} positions measured"),
        },
        (None, Kind::Positions) => {
            let list = List::holding(test.order().iter().copied());
            format!(
                "All {} measured",
                list.positions().trim_start_matches("the ")
            )
        }
        (None, Kind::Poise) => "All 8 positions measured".to_string(),
        (None, Kind::Complication) => "All three stretches measured".to_string(),
    }
}

/// The step panel's title, what is happening, and how far through its
/// settling and measuring the position is.
pub(crate) fn phase_words(test: &Test, phase: Phase) -> (String, String, f32) {
    phase_words_at(test, test.step, phase)
}

/// The finished test's title: "Positions Test done".
fn finished_title(test: &Test) -> String {
    format!("{} done", test.kind.name())
}

/// The finished test's line while its last step `last` can be measured
/// again (#3012, Hugh 139).
fn again_words(test: &Test, last: usize) -> String {
    format!(
        "To measure {} again, {} and press Restart {} Measurement.",
        test.step_name(last),
        test.again_place(last),
        test.step_code(last)
    )
}

/// What the step panel says while the stand turns the watch at step
/// `step`: to it before it starts, or on to the next once it is measured.
fn moving_words(test: &Test, step: usize) -> (String, String, f32) {
    let on = test.stretches().len() > step;
    let to = if on { step + 1 } else { step };
    let title = if on {
        turn_title(test, step)
    } else {
        step_title_at(test, step)
    };
    // Waiting for the person to say the stand matches its drawing,
    // nothing moves yet (Walter 233, Hugh 196 on #3238).
    let detail = match test.stand_checking {
        true => format!(
            "The stand turns the watch to {} once you say it matches its drawing.",
            test.step_name(to)
        ),
        false if test.stand_arrived => format!(
            "The stand has turned the watch to {}. It settles once listening catches up, then is \
             measured.",
            test.step_name(to)
        ),
        false => format!(
            "The stand is turning the watch to {}. It settles there, then is measured.",
            test.step_name(to)
        ),
    };
    (title, detail, if on { 1.0 } else { 0.0 })
}

/// How far step `step`'s stop is turned to the next one, in words
/// ([`timegrapher_core::pose::how_far`]).
fn turned(test: &Test, step: usize) -> String {
    let at = |i: usize| test.order().get(i).map(|p| p.core());
    let far = at(step).zip(at(step + 1));
    far.and_then(|(a, b)| timegrapher_core::pose::how_far(a, b))
        .unwrap_or_default()
}

/// [`phase_words`] at step `step`.
fn phase_words_at(test: &Test, step: usize, phase: Phase) -> (String, String, f32) {
    let (settle, measure) = (test.settle_s, test.measure_s);
    match phase {
        Phase::Moving if step + 1 < test.order().len() || !test.reading_back() => {
            moving_words(test, step)
        }
        Phase::Settling(left) => (
            step_title_at(test, step),
            format!(
                "Letting the watch settle, {:.0} s",
                timegrapher_core::measure::settle_seconds(left)
            ),
            ((settle - left) / (settle + measure)) as f32,
        ),
        Phase::Measuring(done) => (
            step_title_at(test, step),
            format!("Measuring, {done:.0} s of {}", duration_text(measure)),
            ((settle + done) / (settle + measure)) as f32,
        ),
        Phase::Paused => (
            step_title_at(test, step),
            format!(
                "Paused. Resume settles and measures {} again from the start; until \
                 then the strip marks the time {}.",
                test.step_name(step),
                test.kind.not_used()
            ),
            0.0,
        ),
        Phase::Held => (
            step_title_at(test, step),
            format!(
                "Held by E-STOP. After All Clear, {} settles, then measures the time it \
                 has left.",
                test.step_name(step)
            ),
            0.0,
        ),
        Phase::Turn | Phase::Moving => match test.order().get(step + 1).copied() {
            Some(_) if test.kind == Kind::Complication => {
                let next = test.step_code(step + 1);
                // A whole sentence of its own, as the other tests' are
                // (#2003): never a lower-case end to the title's.
                (
                    turn_title(test, step),
                    format!(
                        "When it's {}, press Start {next} Measurement. Until then the strip \
                         reads {}.",
                        next.to_lowercase(),
                        test.kind.not_used()
                    ),
                    1.0,
                )
            }
            Some(p) if test.kind == Kind::Poise && !test.poise_by_top() => (
                turn_title(test, step),
                format!(
                    "Turn the watch {}, to {}, then press Start {} Measurement. Until \
                     then the strip marks it Not Used.",
                    turned(test, step),
                    p.label_in(test.names),
                    p.code_in(test.names),
                ),
                1.0,
            ),
            Some(p) if test.kind == Kind::Poise => (
                turn_title(test, step),
                format!(
                    "Turn the watch {}, to {} ({}) at the top, then press Start {} \
                     Measurement. Until then the strip marks it Not Used.",
                    turned(test, step),
                    p.name(),
                    p.witschi(),
                    p.witschi(),
                ),
                1.0,
            ),
            // The position first, whole (Hugh on #1955).
            Some(p) => (
                turn_title(test, step),
                format!(
                    "Turn the watch to it, then press Start {} Measurement. Until then \
                     the strip marks it Not Used.",
                    p.code_in(test.names)
                ),
                1.0,
            ),
            None => (
                turn_title(test, step),
                "Reading them together and keeping the take…".to_string(),
                1.0,
            ),
        },
        Phase::Finished => (
            finished_title(test),
            test.last_again()
                .map_or_else(String::new, |last| again_words(test, last)),
            1.0,
        ),
    }
}

/// The widths of the step panel's two button slots, each as wide as the
/// widest button it holds.
fn slot_widths(ui: &egui::Ui, test: &Test) -> (f32, f32) {
    let pal = theme::pal(ui);
    // Each button has its own slot, as wide as the widest it holds, so
    // none moves as the phase changes.
    let pad = 2.0 * ui.spacing().button_padding.x;
    let widest = |ui: &egui::Ui, words: &mut dyn Iterator<Item = String>| {
        let font = theme::semibold(13.0);
        words
            .map(|w| ui.fonts_mut(|f| f.layout_no_wrap(w, font.clone(), pal.text).size().x))
            .fold(84.0_f32, |a, w| a.max(w + pad))
    };
    let steps = 0..test.order().len();
    let first_w = widest(
        ui,
        &mut steps
            .clone()
            .map(|i| format!("Start {} Measurement", test.step_code(i)))
            .chain(["Resume", "Pause"].map(String::from)),
    );
    let restart_w = widest(
        ui,
        &mut steps.map(|i| format!("Restart {} Measurement", test.step_code(i))),
    );
    (first_w, restart_w)
}

/// An empty slot `w` wide, so the slots after it keep their places: in
/// a row, its width; stacked, its line.
fn blank(ui: &mut egui::Ui, w: f32) {
    ui.allocate_space(Vec2::new(w, 26.0));
}

/// A button at its own width at the left of a slot `w` wide.
fn slot(ui: &mut egui::Ui, w: f32, b: egui::Button<'_>) -> egui::Response {
    slot_if(ui, w, true, b)
}

/// [`slot`]'s button, greyed unless `can`.
fn slot_if(ui: &mut egui::Ui, w: f32, can: bool, b: egui::Button<'_>) -> egui::Response {
    let size = Vec2::new(w, 26.0);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(size);
            // Folding onto another line where the slot is narrower than
            // its words (a long typed name, stacked, Walter 214).
            ui.add_enabled(can, b.wrap())
        },
    )
    .inner
}

/// The step's buttons for this phase, each in its slot.
fn step_buttons(
    ui: &mut egui::Ui,
    test: &Test,
    phase: Phase,
    first_w: f32,
    restart_w: f32,
) -> Option<Action> {
    let name = test.step_name(test.step);
    let state = test.step_state(test.step);
    let mut action = None;
    // An empty first slot, so Restart keeps its place.
    let no_first = |ui: &mut egui::Ui| blank(ui, first_w);
    match phase {
        Phase::Turn => {
            // The last measured: no Start, as the test ends by itself once
            // it is read; Restart stays in its slot until then (#3012).
            if test.next_position().is_none() {
                no_first(ui);
            } else {
                let (next, next_hint) = test.start_button();
                if slot(ui, first_w, theme::primary(ui, &next))
                    .on_hover_text(next_hint)
                    .clicked()
                {
                    action = Some(Action::Next);
                }
            }
            let hint = restart_hint(test, test.step);
            if restart(ui, restart_w, test, test.step, hint) {
                action = Some(Action::Redo);
            }
        }
        // The stand turns the watch: nothing to press until it is there
        // (Stop Test stays on the Listen card).
        Phase::Moving | Phase::Held => {
            no_first(ui);
            blank(ui, restart_w);
        }
        Phase::Paused => {
            if slot(ui, first_w, theme::primary(ui, "Resume"))
                .on_hover_text(format!(
                    "Settle and measure {name} again from now, with the watch {state}"
                ))
                .clicked()
            {
                action = Some(Action::Resume);
            }
            // Restart's slot stays, empty.
            blank(ui, restart_w);
        }
        Phase::Settling(_) | Phase::Measuring(_) => {
            if slot(ui, first_w, theme::secondary(ui, "Pause"))
                .on_hover_text(format!(
                    "Hold the test here, to deal with the watch or the room. What \
                     {name} measured so far isn't used: Resume settles and measures it \
                     again from the start."
                ))
                .clicked()
            {
                action = Some(Action::Pause);
            }
            let hint = format!("Settle and measure {name} again from now, as after a knock");
            if restart(ui, restart_w, test, test.step, hint) {
                action = Some(Action::Redo);
            }
        }
        // Ended whole, while its take can carry on: the last position
        // can be measured again, Restart in its own slot (#3012).
        Phase::Finished => match test.last_again() {
            Some(last) => {
                no_first(ui);
                let hint = restart_last_hint(test, last);
                if restart(ui, restart_w, test, last, hint) {
                    action = Some(Action::Redo);
                }
            }
            None => {
                ui.allocate_space(Vec2::new(0.0, 26.0));
            }
        },
    }
    action
}

/// Restart's hover once step `i` is measured, before the next starts.
fn restart_hint(test: &Test, i: usize) -> String {
    format!(
        "The {} measurement was disturbed (a knock, a noise): {} and settle and \
         measure it again",
        test.step_name(i),
        test.again_place(i)
    )
}

/// Restart's hover once the test has ended whole and its last step
/// `last` can be measured again (#3012).
fn restart_last_hint(test: &Test, last: usize) -> String {
    format!(
        "The {} measurement was disturbed (a knock, a noise): {}, and listening \
         carries on in this take to settle and measure it again",
        test.step_name(last),
        test.again_place(last)
    )
}

/// Restart for step `i` in Restart's slot, `w` wide, with its hover
/// `hint`: whether it was pressed.
fn restart(ui: &mut egui::Ui, w: f32, test: &Test, i: usize, hint: String) -> bool {
    let words = format!("Restart {} Measurement", test.step_code(i));
    slot(ui, w, theme::secondary(ui, &words))
        .on_hover_text(hint)
        .clicked()
}

/// Whether a pane shows the banner for `test` in `phase`: while it runs,
/// and once finished while its last position can be measured again
/// (#3012).
pub(crate) fn shows_banner(test: &Test, phase: Phase) -> bool {
    phase != Phase::Finished || test.last_again().is_some()
}

/// The figures as the pane writes them, by core's `figure_text`: signed
/// or plain, with a true minus, no sign on a zero, a dash when missing.
pub(crate) fn signed(v: Option<f64>, d: usize) -> String {
    v.map_or_else(|| "—".to_string(), |x| true_minus(&signed_text(x, d)))
}

pub(crate) fn plain(v: Option<f64>, d: usize) -> String {
    v.map_or_else(|| "—".to_string(), |x| true_minus(&fixed_text(x, d)))
}

/// A table cell's figure at `d` decimals with its ± after it where core
/// gives one (core `figure_with_pm`: "+10.2 ± 0.3", the ± rounded up,
/// #1576; #2085), a dash where there is no figure. `signed` for a rate.
pub(crate) fn with_pm(v: Option<f64>, se: Option<f64>, d: usize, signed: bool) -> String {
    v.map_or_else(
        || "—".to_string(),
        |x| true_minus(&figure_with_pm(x, se, d, signed)),
    )
}

/// A table's title, in the pane's own type.
fn heading(ui: &mut egui::Ui, text: &str, hint: &str) {
    let pal = theme::pal(ui);
    ui.label(RichText::new(text).strong().color(pal.text))
        .on_hover_text(hint);
}

/// A figure at the right of a cell of its own width, so the tables'
/// columns line up and their stripes end with the last column.
fn right(ui: &mut egui::Ui, text: String, strong: bool, color: egui::Color32) -> egui::Response {
    right_in(ui, FIGURE_W, text, strong, color)
}

/// [`right`] in a cell `w` wide.
pub(crate) fn right_in(
    ui: &mut egui::Ui,
    w: f32,
    text: String,
    strong: bool,
    color: egui::Color32,
) -> egui::Response {
    let size = Vec2::new(w, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.set_min_size(size);
            let t = RichText::new(text).color(color);
            ui.label(if strong { t.strong() } else { t })
        },
    )
    .inner
}

/// The position column's heading, at the left, as wide as the longest
/// name.
pub(crate) fn position_head(ui: &mut egui::Ui) {
    let pal = theme::pal(ui);
    let size = Vec2::new(LABEL_W, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(size);
            ui.label(theme::caption("Position").color(pal.text_secondary));
        },
    );
}

/// A figure column's heading, at the right like its figures: its name,
/// and its unit on its own line under it (Hugh's ruling on #1086, as #1052
/// set for axes); `unit` empty for none.
pub(crate) fn column_head(ui: &mut egui::Ui, w: f32, name: &str, unit: &str, hint: &str) {
    column_head_swatch(ui, w, name, unit, hint, None);
}

/// [`column_head`], with a swatch of `swatch` before the name: for a
/// column whose figures are in the text colour because the reading's own
/// is too faint for small text (beat error's amber in light mode).
fn column_head_swatch(
    ui: &mut egui::Ui,
    w: f32,
    name: &str,
    unit: &str,
    hint: &str,
    swatch: Option<egui::Color32>,
) {
    let pal = theme::pal(ui);
    // Never narrower than its words, so a long heading can't run into the
    // one before it.
    let w = w.max(head_w(ui, name) + if swatch.is_some() { SWATCH_W } else { 0.0 });
    let line = Vec2::new(w, ui.spacing().interact_size.y);
    // The grid's row takes the height asked for, not what overflows it:
    // room for the unit's line (Walter's walk of #1110).
    let lines = if unit.is_empty() { 1.0 } else { 2.0 };
    let cell = Vec2::new(w, lines * line.y);
    let r = ui
        .allocate_ui_with_layout(cell, egui::Layout::top_down(egui::Align::Max), |ui| {
            ui.set_min_width(w);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.allocate_ui_with_layout(
                line,
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(theme::caption(name).color(pal.text_secondary));
                    if let Some(c) = swatch {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 2.0, c);
                    }
                },
            );
            if !unit.is_empty() {
                ui.label(RichText::new(unit).color(pal.text_secondary));
            }
        })
        .response;
    ui.interact(
        r.rect,
        ui.id().with(("column head", name)),
        egui::Sense::hover(),
    )
    .on_hover_text(hint);
}

/// How far a figure column's heading text starts under its table's top:
/// centred in its first line ([`column_head`]), for words beside the
/// table to start level with it (Hugh 129 on #2967).
pub(crate) fn head_text_top(ui: &egui::Ui) -> f32 {
    let galley = ui.fonts_mut(|f| {
        f.layout_no_wrap("Rate".into(), theme::semibold(12.5), egui::Color32::WHITE)
    });
    ((ui.spacing().interact_size.y - galley.size().y) / 2.0).max(0.0)
}

/// How wide a column's heading is in its own type.
fn head_w(ui: &egui::Ui, text: &str) -> f32 {
    let font = theme::semibold(12.5);
    let color = theme::pal(ui).text;
    ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font, color).size().x)
}

/// The width of a figure's column, and of the position names'.
pub(crate) const FIGURE_W: f32 = 88.0;
/// The room a heading's swatch takes beside its name.
const SWATCH_W: f32 = 12.0;
/// The gap between a table's columns.
pub(crate) const GAP: f32 = 16.0;
/// A figure column's width, and the gap, in the tight Dynamic Poise
/// table: each heading still fits, as [`column_head`] keeps it.
pub(crate) const TIGHT_FIGURE_W: f32 = 54.0;
pub(crate) const TIGHT_GAP: f32 = 10.0;
/// A results table's width at its widths: Position and four figures.
pub(crate) const TABLE_W: f32 = 590.0;
/// The Dynamic Poise table's width at its widths, and tight: a Duration
/// column more than [`TABLE_W`] (Peter, 2026-11-18). The pane lays the
/// table out at these, or wider where its cells need it
/// ([`poise_table_ws`]).
pub(crate) const POISE_TABLE_W: f32 = TABLE_W + FIGURE_W + GAP;
pub(crate) const TIGHT_TABLE_W: f32 = 470.0 + TIGHT_FIGURE_W + TIGHT_GAP;
/// The comparison's figure columns, whose headings are longer.
const WIDE_W: f32 = 100.0;
const LABEL_W: f32 = 150.0;

/// One test's table: a row for each of its positions, in order; `status`
/// is the position under way and what it is doing (settling, measuring)
/// while the test runs. Then the means, and
/// for the Positions Test the largest difference, vertical less
/// horizontal and any conditions. Both call their means Average (Hugh on
/// #2128); the Dynamic Poise table has no largest difference, an NIHS
/// figure for the six (Hugh's spec).
fn table_grid(
    ui: &mut egui::Ui,
    (id, kind): (&str, Kind),
    t: &Table,
    status: Option<(Position, &str)>,
    live: Option<&FreeCell>,
) {
    let pal = theme::pal(ui);
    let poise = kind == Kind::Poise;
    let (mean_word, from_word) = (AVERAGE, "From Average");
    // Tight where the pane gives the Dynamic Poise table less than its
    // full widths, so it can stay beside its picture (Hugh, #1499); each
    // column as wide as its cells (Hugh 119 on #2085).
    let full = cols(ui, (t, kind), live, false);
    let tight = poise && ui.available_width() < full.width();
    let c = if tight {
        cols(ui, (t, kind), live, true)
    } else {
        full
    };
    // The dimming's key over the table, as the Power Reserve table's;
    // the Dynamic Poise pane's is in its Info panel (#1537).
    (!poise).then(|| crate::reserve::dim_key(ui, t.beat_error_dimmed.iter().any(|d| *d)));
    let be_hint = crate::reserve::beat_error_hint(BEAT_ERROR_HEAD_HINT);
    let slots = table_slots_over(&t.rows, kind, &t.order);
    let names = crate::app::position::names(ui.ctx());
    // The Dynamic Poise table says how long each stop was read, as This
    // Take's does (Peter, 2026-11-18).
    let dur = poise && (!t.durations.is_empty() || t.free.is_some());
    let blank = |ui: &mut egui::Ui| {
        if dur {
            ui.label("");
        }
    };
    let mut tops = Vec::new();
    // The row of the position being worked on now washed in the position
    // teal (Hugh 129 on #2967), after the header's row.
    let washed = washed_slot(ui, &slots);
    let grid = egui::Grid::new(id)
        .num_columns(5 + usize::from(dur))
        .spacing(Vec2::new(c.gap, 5.0))
        .min_col_width(c.narrowest())
        .with_row_color(crate::position_lanes::row_colours(ui, washed))
        .show(ui, |ui| {
            head_row(ui, &c, from_word, &be_hint);
            for &(row, p) in &slots {
                tops.push(ui.cursor().top());
                match row.and_then(|i| Some((i, t.rows.get(i)?, table_cols::row_cells(t, i)?))) {
                    Some((i, (label, ..), [d, rate, from_mean, amp, be])) => {
                        let also = p.map_or("", |p| p.also_in(names));
                        ui.label(RichText::new(kind.shown_row(label, names)).color(pal.text))
                            .on_hover_text(also);
                        if let Some(w) = c.dur.filter(|_| dur) {
                            // Back in a stop read, its settle counts down
                            // (#2966).
                            let left = (t.free.as_ref())
                                .and_then(|m| Some((m, m.left_in(kind, label)?)))
                                .map(|(m, left)| (left, m.settling_hover(left)));
                            duration_cell(ui, w, (d, left));
                        }
                        right_in(ui, c.rate, rate, false, pal.text);
                        right_in(ui, c.from, from_mean, false, pal.text);
                        right_in(ui, c.amp, amp, false, pal.text);
                        let be_ink = if t.beat_error_dimmed.get(i).copied().unwrap_or(false) {
                            pal.text_secondary
                        } else {
                            pal.text
                        };
                        right_in(ui, c.be, be, false, be_ink).on_hover_text(
                            t.beat_error_hovers.get(i).map(String::as_str).unwrap_or(""),
                        );
                    }
                    None => {
                        let doing = status.filter(|(at, _)| p == Some(*at)).map(|s| s.1);
                        unread_row(ui, (t, kind, p), (&c, dur), (doing, live));
                    }
                }
                ui.end_row();
            }
            tops.push(ui.cursor().top());
            // A mean of one position is that position: the Average comes
            // with the second (#1959), as From Average and the plots' line,
            // each figure where two positions give it (#3598).
            let averages = t.average_row();
            if let Some(row) = averages {
                let [rate, amp, be] = table_cols::mean_cells(row);
                ui.label(RichText::new(mean_word).strong().color(pal.text));
                blank(ui);
                right_in(ui, c.rate, rate, true, pal.text);
                ui.label("");
                right_in(ui, c.amp, amp, true, pal.text);
                right_in(ui, c.be, be, true, pal.text).on_hover_text(&t.beat_error_mean_hover);
                ui.end_row();
            }
            if averages.is_some() && !poise {
                largest_row(ui, t, &c);
            }
        });
    if kind == Kind::Positions {
        let codes: Vec<_> = slots
            .iter()
            .map(|(_, p)| p.map_or("", |p| p.core().common()))
            .collect();
        crate::position_lanes::table_rows(ui, (grid.response.rect.x_range(), 5.0), &codes, &tops);
        crate::position_lanes::note_table_w(ui, grid.response.rect.width());
    }
    if poise {
        // The hovered stop's row outlined, as the picture's point is
        // ringed (#2175). The stops come first, each with its position;
        // a row of no stop after them is never a point.
        let stops: Vec<_> = slots
            .iter()
            .map_while(|(_, p)| p.map(|p| p.core()))
            .collect();
        let x = (grid.response.rect.x_range(), 5.0);
        let tops = &tops[..=stops.len()];
        crate::position_lanes::rows_hovered(ui, x, (&stops, tops), poise_hover_ids());
    }
    (!poise).then(|| table_notes(ui, t));
}

/// The grid row of the position being worked on now among `slots`,
/// after the header's row (Hugh 129 on #2967).
fn washed_slot(ui: &egui::Ui, slots: &[(Option<usize>, Option<Position>)]) -> Option<usize> {
    let now = crate::position_lanes::now(ui.ctx())?;
    slots
        .iter()
        .position(|(_, p)| p.map(|p| p.core()) == Some(now))
        .map(|i| i + 1)
}

/// Where the Dynamic Poise pane keeps the stop hovered in its table or
/// its picture, and the one under the pointer in its table (#2175).
pub(crate) fn poise_hover_ids() -> (egui::Id, egui::Id) {
    (
        egui::Id::new("poise hover"),
        egui::Id::new("poise table hover"),
    )
}

/// A table's rows top to bottom, each with the position it is of, placed
/// by its position, never by its count, so each position is listed once
/// (#1855: the Dynamic Poise table listed Crown Up twice and lost 7H30).
/// Matched by [`Kind::row_label`]. Dynamic Poise: each stop in its slot
/// round the dial, read or not, never reordering (Hugh and Trevor on #1964);
/// then any row of a position not in it. Otherwise (the Positions Test's
/// tables, which keep their rows' order, #1853): every row read, then
/// each position of the order with no row.
#[cfg(test)]
pub(crate) fn table_slots(rows: &[Row], kind: Kind) -> Vec<(Option<usize>, Option<Position>)> {
    table_slots_over(rows, kind, kind.rows())
}

/// [`table_slots`] over `order`, the table's own positions (a Positions
/// Test's list, #3062).
fn table_slots_over(
    rows: &[Row],
    kind: Kind,
    order: &[Position],
) -> Vec<(Option<usize>, Option<Position>)> {
    let fixed = kind == Kind::Poise;
    let row_of = |p: Position| rows.iter().position(|r| kind.row_label(p.core()) == r.0);
    let of = |label: &str| {
        order
            .iter()
            .copied()
            .find(|p| kind.row_label(p.core()) == label)
    };
    if !fixed {
        let read = rows.iter().enumerate().map(|(i, r)| (Some(i), of(&r.0)));
        let unread = order
            .iter()
            .filter(|&&p| row_of(p).is_none())
            .map(|&p| (None, Some(p)));
        return read.chain(unread).collect();
    }
    let slotted = order.iter().map(|&p| (row_of(p), Some(p)));
    let others = (0..rows.len())
        .filter(|&i| !order.iter().any(|&p| row_of(p) == Some(i)))
        .map(|i| (Some(i), None));
    slotted.chain(others).collect()
}

/// The row of position `p` in table `t` with no reading: why it has none,
/// or what the test does in it now (`status`, `live`).
fn unread_row(
    ui: &mut egui::Ui,
    (t, kind, p): (&Table, Kind, Option<Position>),
    (c, dur): (&Cols, bool),
    (status, live): (Option<&str>, Option<&FreeCell>),
) {
    let names = crate::app::position::names(ui.ctx());
    let label = p.map_or_else(String::new, |p| kind.row_label(p.core()));
    let short = t.short.iter().find(|s| s.0 == label).map(|s| s.1);
    let marks = t.free.as_ref();
    let ended = marks
        .filter(|_| kind != Kind::Poise && short.is_none())
        .and_then(|m| {
            let (a, b) = m.ended_in(kind, &label)?;
            Some((a, b, m.settle_s))
        });
    let free = (marks.filter(|_| kind == Kind::Poise)).map(|m| (Unread::of(m, &label, short), m));
    let label = kind.shown_row(&label, names);
    match (free, ended) {
        (Some(u), _) => free_pending_row(ui, (label, c), u),
        (None, Some(at)) => free_marks::ended_row(ui, (label, c), at),
        (None, None) => pending_row(ui, (label, c, dur, short), status, live),
    }
}

/// A table row with no reading yet: the one being measured, with its
/// figures so far once it has 10 s, else the words under way (`status`),
/// else, marked under 10 s (`short`), its duration and "Under 10 s" as
/// the Positions table says it (Hugh on #1964), else greyed; a blank
/// Duration cell first when the table has one.
fn pending_row(
    ui: &mut egui::Ui,
    (label, c, dur, short): (String, &Cols, bool, Option<f64>),
    status: Option<&str>,
    live: Option<&FreeCell>,
) {
    let pal = theme::pal(ui);
    let blank = |ui: &mut egui::Ui| {
        if dur {
            ui.label("");
        }
    };
    match (status, live_cells(live)) {
        // Being measured, with 10 s or more: its figures
        // so far, in the colour of the words under way.
        (Some(_), Some([rate, amp, be])) => {
            ui.label(RichText::new(label).strong().color(pal.text))
                .on_hover_text("Being measured: its figures so far");
            blank(ui);
            right_in(ui, c.rate, rate, false, pal.accent);
            ui.label("");
            right_in(ui, c.amp, amp, false, pal.accent);
            right_in(ui, c.be, be, false, pal.accent);
        }
        (Some(s), _) => {
            ui.label(RichText::new(label).strong().color(pal.text));
            blank(ui);
            status_cell(ui, (c.rate, c.tight), s.to_string(), pal.accent);
            for _ in 0..3 {
                ui.label("");
            }
        }
        (None, _) if short.is_some() => {
            ui.label(RichText::new(label).color(pal.text));
            if let Some(w) = c.dur.filter(|_| dur) {
                right_in(
                    ui,
                    w,
                    table_duration(short.unwrap_or_default()),
                    false,
                    pal.text,
                );
            }
            under_10_s_cell(ui, (c.rate, c.tight));
            for _ in 0..3 {
                ui.label("");
            }
        }
        (None, _) => {
            ui.label(RichText::new(label).color(pal.text_tertiary));
            blank(ui);
            for _ in 0..4 {
                ui.label("");
            }
        }
    }
}

/// A Positions Test table's Largest Difference row.
fn largest_row(ui: &mut egui::Ui, t: &Table, c: &Cols) {
    let ink = theme::pal(ui).text;
    let [rate, amp, be] = table_cols::largest_cells(t);
    list_largest_label(ui, t);
    right_in(ui, c.rate, rate, true, ink);
    ui.label("");
    right_in(ui, c.amp, amp, true, ink);
    right_in(ui, c.be, be, true, ink);
    ui.end_row();
}

/// What the Dynamic Poise pane's Info panel says of its table (Hugh on
/// #1537): the grey beat errors' key where one is grey, then the notes
/// the Positions Test's table has under it.
pub(crate) fn poise_table_notes(readings: &[Reading]) -> Vec<String> {
    let t = table(readings, Kind::Poise);
    let dimmed = t.beat_error_dimmed.iter().any(|d| *d);
    dimmed
        .then(|| crate::reserve::DIM_KEY_TEXT.to_string())
        .into_iter()
        .chain(t.notes)
        .collect()
}

/// What the next row is doing, in its Rate cell: from the cell's left
/// when the table is tight, running on into the From cell the row leaves
/// empty, so it never reaches the position's name.
fn status_cell(ui: &mut egui::Ui, (fw, tight): (f32, bool), s: String, ink: egui::Color32) {
    if tight {
        ui.label(RichText::new(s).color(ink));
    } else {
        right_in(ui, fw, s, false, ink);
    }
}

/// The table's headings: Position, then each figure's name and unit.
fn head_row(ui: &mut egui::Ui, c: &Cols, from_word: &str, be_hint: &str) {
    position_head(ui);
    if let Some(w) = c.dur {
        column_head(
            ui,
            w,
            "Duration",
            "",
            "Time read in the position, less its settling and masked time",
        );
    }
    for (w, h, unit, hint) in [
        (
            c.rate,
            "Rate",
            "s/d",
            "Seconds a day gained (+) or lost (−)",
        ),
        (
            c.from,
            from_word,
            "s/d",
            "This position's rate less the mean of the positions measured",
        ),
        (
            c.amp,
            "Amplitude",
            "°",
            "The balance's swing, from the lift angle set",
        ),
        (c.be, "Beat Error", "ms", be_hint),
    ] {
        column_head(ui, w, h, unit, hint);
    }
    ui.end_row();
}

/// The Beat Error heading's hover in the positions tables (This Test,
/// This Take, the Complication Test): where its figures come from.
pub(crate) const BEAT_ERROR_HEAD_HINT: &str =
    "As a size, from the unlock, or from the drop where the unlock isn't found.";

/// The facts under a Positions Test table: its largest beat error, its
/// vertical less horizontal figures, then its notes.
fn table_notes(ui: &mut egui::Ui, t: &Table) {
    let dvh = [t.dvh_rate, t.dvh_amplitude];
    fact_lines(ui, (t.beat_error_max.as_deref(), dvh), &t.notes);
}

/// The lines under a Positions Test's This Test or This Take table, each
/// from core's values over its positions: the largest beat error line as
/// core writes it, vertical less horizontal for rate and amplitude, then
/// the notes.
pub(crate) fn fact_lines(
    ui: &mut egui::Ui,
    (beat_error_max, [dvh_rate, dvh_amplitude]): (Option<&str>, [Option<f64>; 2]),
    notes: &[String],
) {
    let pal = theme::pal(ui);
    // Core writes these in Crown's names; shown in the names chosen, as
    // the rows are (#1994).
    let names = crate::app::position::names(ui.ctx());
    if let Some(sentence) = beat_error_max {
        ui.label(RichText::new(names.rename(sentence)).color(pal.text))
            .on_hover_text(
                "The largest of the positions' beat errors, from the source the Average uses, \
                 and the position it was read in",
            );
    }
    if dvh_rate.is_some() || dvh_amplitude.is_some() {
        ui.label(
            RichText::new(format!(
                "Vertical less horizontal: {} s/d in rate, {}° in amplitude.",
                signed(dvh_rate, RATE),
                signed(dvh_amplitude, AMPLITUDE)
            ))
            .color(pal.text),
        )
        .on_hover_text(
            "DVH: the vertical positions' mean less the horizontal ones', for rate and for \
             amplitude",
        );
    }
    for n in notes {
        ui.label(RichText::new(names.rename(n)).color(pal.text));
    }
}

/// The two tests side by side: each position's rate and amplitude at full
/// wind and after, and the change, then Im and Ie.
fn comparison_grid(ui: &mut egui::Ui, c: &Comparison) {
    let pal = theme::pal(ui);
    let h = format!("{:.1} h", c.hours);
    let grid = egui::Grid::new("full-wind")
        .num_columns(7)
        .spacing(Vec2::new(16.0, 5.0))
        .min_col_width(LABEL_W.min(FIGURE_W))
        .striped(true)
        .show(ui, |ui| {
            position_head(ui);
            for (head, unit, hint) in [
                (
                    "Rate at Full".to_string(),
                    "s/d",
                    "Rate at full wind (s/d)".to_string(),
                ),
                (
                    format!("Rate at {h}"),
                    "s/d",
                    format!("Rate {h} after full wind (s/d)"),
                ),
                (
                    "Rate Change".to_string(),
                    "s/d",
                    "The later rate less the full-wind one (s/d)".to_string(),
                ),
                (
                    "Amplitude at Full".to_string(),
                    "°",
                    "Amplitude at full wind (degrees)".to_string(),
                ),
                (
                    format!("Amplitude at {h}"),
                    "°",
                    format!("Amplitude {h} after full wind (degrees)"),
                ),
                (
                    "Amplitude Change".to_string(),
                    "°",
                    "The later amplitude less the full-wind one (degrees)".to_string(),
                ),
            ] {
                column_head(ui, WIDE_W, &head, unit, &hint);
            }
            ui.end_row();
            for (p, v) in &c.rows {
                ui.label(RichText::new(position_label(*p)).color(pal.text));
                right_in(ui, WIDE_W, signed(v[0], RATE), false, pal.text);
                right_in(ui, WIDE_W, signed(v[1], RATE), false, pal.text);
                right_in(ui, WIDE_W, signed(v[2], RATE), true, pal.text);
                right_in(ui, WIDE_W, plain(v[3], AMPLITUDE), false, pal.text);
                right_in(ui, WIDE_W, plain(v[4], AMPLITUDE), false, pal.text);
                right_in(ui, WIDE_W, signed(v[5], AMPLITUDE), true, pal.text);
                ui.end_row();
            }
        });
    crate::position_lanes::note_table_w(ui, grid.response.rect.width());
    ui.add_space(4.0);
    if c.six {
        im_and_ie(ui, c);
    }
    let name = |p| position_label(p).to_string();
    for n in c.notes(WindHours::measured(c.hours), &name) {
        ui.label(RichText::new(n).color(pal.text_secondary));
    }
}

/// Im and Ie under the two tests' table, where both were of the six.
fn im_and_ie(ui: &mut egui::Ui, c: &Comparison) {
    ui.label(
        RichText::new(format!(
            "{}: {} s/d. {}: {} s/d.",
            session::IM_NAME,
            signed(c.im, RATE),
            session::IE_NAME,
            plain(c.ie, RATE)
        ))
        .color(theme::pal(ui).text),
    )
    .on_hover_text(
        "Im: the largest change over the positions without crown right (12H), as NIHS 93-10 \
         takes it. Ie: the size of the mean rate's change over the positions measured both \
         times.",
    );
}

/// When a saved test began, as the pane names it: "2026-10-08 21:04 UTC".
fn began_text(utc: &str) -> String {
    match (utc.get(..10), utc.get(11..16)) {
        (Some(d), Some(t)) => format!("{d} {t} UTC"),
        _ => utc.to_string(),
    }
}

/// The earlier test's watch, calibre and time, on one line.
fn earlier_line(full: &FullWind) -> String {
    let mut parts = vec![began_text(&full.began_utc)];
    for s in [&full.watch, &full.calibre] {
        if !s.trim().is_empty() {
            parts.push(s.trim().to_string());
        }
    }
    parts.join(" · ")
}

/// The least height left under a held banner: the table's headings and a
/// few of its rows.
const UNDER_BANNER_H: f32 = 160.0;

/// Whether the pane is tall enough to hold the banner over what scrolls,
/// by the banner's height as last drawn, kept at `id`. A little less will
/// do for one held already: its height can change as it goes in and out of
/// what scrolls, and must not send it back.
fn banner_held(ui: &egui::Ui, id: egui::Id) -> bool {
    let was = id.with("held");
    let (h, held) = ui.data(|d| (d.get_temp::<f32>(id), d.get_temp(was)));
    let least = UNDER_BANNER_H - if held.unwrap_or(false) { 40.0 } else { 0.0 };
    let held = ui.available_height() - h.unwrap_or(0.0) >= least;
    ui.data_mut(|d| d.insert_temp(was, held));
    held
}

/// The pane's body under its toolbar: the banner while the test runs,
/// held above what scrolls, as `test_body` holds the other tests', so the
/// next Start is in view however far the pane is scrolled (#2153, #2180),
/// or at the top of what scrolls where the pane is too short to show the
/// table under it ([`banner_held`]); the table filling in as each position
/// is measured, and with earlier results loaded, those results and both
/// tests side by side. Returns what a button asked for.
#[allow(clippy::too_many_arguments)]
pub fn pane(
    ui: &mut egui::Ui,
    test: Option<&Test>,
    phase: Option<Phase>,
    earlier: Option<&FullWind>,
    saved: Option<Saved>,
    free: Option<(&FreeTable, &FreeMarks)>,
    live: Option<&FreeCell>,
    settle_s: f64,
    watch: bool,
    note: Option<&str>,
    (card, info, shown, ready, list, temperature): PaneLook<'_>,
) -> Option<Action> {
    let on = test.zip(phase).filter(|(t, ph)| shows_banner(t, *ph));
    // When the banner comes or goes (a test starts, stops or finishes),
    // the pane starts again from its top, not where it was scrolled.
    let id = ui.id().with("guided banner on");
    let changed = ui.data(|d| d.get_temp::<bool>(id)) != Some(on.is_some());
    ui.data_mut(|d| d.insert_temp(id, on.is_some()));
    let banner_h = ui.id().with("guided banner height");
    // Wheel and scroll bar only, as every scroll area (#2113).
    let mut area = theme::scroll(egui::ScrollArea::both()).auto_shrink([false, false]);
    if changed {
        area = area.vertical_scroll_offset(0.0);
    }
    let mut lines = info_lines(settle_s);
    // Only This Take's table has a Duration column (#4369).
    if test.is_some() || saved.is_some() || free.is_some_and(|f| f.1.opened_test) {
        lines.remove(0);
    }
    let panel = |ui: &mut egui::Ui, h: f32| {
        theme::info_text(
            ui,
            egui::Id::new("positions info panel"),
            ("Table", &lines),
            h,
        );
    };
    let body = Body {
        test,
        phase,
        earlier,
        saved: saved.map(|s| s.0),
        cards: saved.map(|s| s.1),
        free: free.map(|f| f.0),
        marks: free.map(|f| f.1),
        live,
        watch,
        note,
        card,
        ready,
        list: list.0,
        first: list.1,
        temperature,
    };
    let lines = crate::position_lanes::in_rows_order(body.lines(shown), &body.rows());
    let mut action = None;
    theme::with_info(ui, info, egui::Id::new("positions info"), panel, |ui| {
        saved_read_line(ui, test, phase);
        if test.is_none() && free.is_some_and(|f| f.0.none_measured()) {
            none_measured_line(ui);
        }
        let mut pressed = None;
        let mut head = |ui: &mut egui::Ui| {
            let Some((t, ph)) = on else { return };
            let top = ui.cursor().top();
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                pressed = match t.sphere_size() {
                    Some(_) => sphere_banner(ui, t, ph),
                    None => banner(ui, t, ph, None),
                };
                ui.add_space(6.0);
            });
            let h = ui.cursor().top() - top;
            ui.data_mut(|d| d.insert_temp(banner_h, h));
        };
        let held = on.is_some() && banner_held(ui, banner_h);
        if held {
            head(ui);
        }
        let scrolled = |ui: &mut egui::Ui| {
            if !held {
                head(ui);
            }
        };
        let asked = crate::position_lanes::beside(ui, area, &lines, scrolled, |ui| body.show(ui));
        action = pressed.or(asked);
    });
    action
}

/// How [`pane`] is laid out: the position card's title, whether its info
/// is open, which charts it shows, whether a test waits for Start Test,
/// the list the next runs with its first stop's name, and core's line on
/// the take's temperature.
type PaneLook<'a> = (
    &'a str,
    bool,
    [bool; 3],
    bool,
    (List, &'a str),
    Option<&'a str>,
);

/// What the pane's body shows, as [`pane`] was given it.
struct Body<'a> {
    test: Option<&'a Test>,
    phase: Option<Phase>,
    earlier: Option<&'a FullWind>,
    saved: Option<&'a FullWind>,
    cards: Option<&'a Cards>,
    free: Option<&'a FreeTable>,
    /// The take's marks beyond core's table (#2966).
    marks: Option<&'a FreeMarks>,
    live: Option<&'a FreeCell>,
    watch: bool,
    note: Option<&'a str>,
    card: &'a str,
    /// A test set up by New Test, waiting for Start Test.
    ready: bool,
    /// The list the next Positions Test runs (#3062).
    list: List,
    /// Its first stop's name, where a test set up by New Test begins.
    first: &'a str,
    /// Core's line on the take's temperature, where one was given (#739).
    temperature: Option<&'a str>,
}

impl Body<'_> {
    /// The position lines of what the table shows, for the `shown`
    /// measures: this test's, an opened 24 hour half's as saved, or the
    /// take's own, its 45° stops too; each over the list it ran, as its
    /// table is (Norm 203 on #3150).
    fn lines(&self, shown: [bool; 3]) -> Vec<timegrapher_core::position_line::PositionLine> {
        use crate::position_lanes::lines;
        let read = text_report::figures;
        let kept = |f: &FullWind| (kept_figures(f), cores(&kept_order(f)));
        if self.sphere_table().is_some() {
            return Vec::new();
        }
        match (self.test, self.saved, self.free) {
            (Some(t), ..) => {
                let full = t.full.as_ref().map(|(f, _)| kept(f));
                let full = full.as_ref().map(|(f, l)| (f.as_slice(), l.as_slice()));
                let wind = (t.wind_h(), full, t.lifts());
                let list = cores(t.order());
                lines((&read(t.readings_so_far()), &list), &[], wind, shown)
            }
            (None, Some(s), _) => {
                let full = s.against.as_deref().map(kept);
                let full = full.as_ref().map(|(f, l)| (f.as_slice(), l.as_slice()));
                let (figures, list) = kept(s);
                lines((&figures, &list), &[], (s.wind_h, full, s.lifts()), shown)
            }
            (None, None, Some(f)) => {
                let wind = (None, None, [None; 2]);
                match self.opened() {
                    Some(list) => lines((&read(&opened_readings(f)), &list), &[], wind, shown),
                    None => lines(
                        (&read(&f.six.0), &session::Position::ALL),
                        &read(&f.upright.0),
                        wind,
                        shown,
                    ),
                }
            }
            _ => Vec::new(),
        }
    }

    /// The list an opened Positions Test's take ran, where the pane shows
    /// that test's table: what its lines, and the full-wind test's rows
    /// under it, go by.
    fn opened(&self) -> Option<Vec<session::Position>> {
        let marks = self.marks.filter(|m| m.opened_test)?;
        let own = self.test.is_none() && self.saved.is_none();
        let t = self.free.filter(|_| own)?;
        Some(cores(free_marks::opened_order(t, marks)))
    }

    /// The positions a Full Wind table lists, top to bottom: those of the
    /// table above it, which the charts sit beside (a running test's in its
    /// order, an opened 24 hour half's as saved, an opened Positions Test's
    /// ([`Self::opened`]), else This Take's, [`card_order`]). With no table
    /// above, those the 24 hour half is about to run, so its rows stay
    /// where they are once it starts (#3097).
    fn rows(&self) -> Vec<session::Position> {
        if let Some(list) = self.opened() {
            return list;
        }
        match (self.test, self.saved, self.free, self.earlier) {
            (Some(t), ..) => cores(t.order()),
            (None, Some(s), ..) => kept_figures(s).iter().map(|f| f.0).collect(),
            (None, None, None, Some(full)) => cores(Test::again(full).order()),
            _ => card_order(),
        }
    }

    /// The Full Wind tables: an opened 24 hour half's own full-wind test,
    /// as its run showed it (#3003), then the results loaded for the next
    /// test. Results that are both show once, with Remove.
    fn full_winds(&self, ui: &mut egui::Ui) -> Option<Action> {
        let order = self.rows();
        let own = (self.saved.filter(|_| self.test.is_none()))
            .and_then(|s| s.against.as_deref())
            .filter(|&own| self.earlier != Some(own));
        if let Some(full) = own {
            ui.add_space(10.0);
            full_wind_section(ui, full, &order, FullWindOf::Saved);
        }
        let full = self.earlier?;
        ui.add_space(10.0);
        let running = self.phase.is_some_and(|p| p != Phase::Finished);
        full_wind_section(ui, full, &order, FullWindOf::Loaded { running })
            .then_some(Action::ClearEarlier)
    }

    /// The body, top to bottom; what a button asked for.
    fn show(&self, ui: &mut egui::Ui) -> Option<Action> {
        let pal = theme::pal(ui);
        ui.spacing_mut().item_spacing.y = 6.0;
        if let Some(n) = self.note {
            ui.label(RichText::new(n).color(pal.text_secondary));
        }
        self.tables(ui);
        self.comparison(ui);
        let action = self.full_winds(ui);
        ui.add_space(10.0);
        let about = about_text_for(
            self.test,
            self.earlier,
            (self.watch, self.saved.is_some(), self.ready),
            (self.list, self.first),
        );
        // While Start Test waits, the note over the tables says why, not
        // to press it (#3908).
        let waits = self.ready && self.note.is_some() && self.earlier.is_none();
        if !about.is_empty() && !waits {
            ui.add(egui::Label::new(RichText::new(about).color(pal.text_secondary)).wrap());
        }
        if let Some(t) = self.test {
            test_footer(ui, t);
        }
        action
    }

    /// The table of a whole-sphere test on show.
    fn sphere_table(&self) -> Option<timegrapher_core::sphere::SphereTable> {
        match (self.test, self.saved) {
            (Some(t), _) => t.sphere_table(),
            (None, s) => s?.sphere_table(),
        }
    }

    /// Its table and the notes under it, with the row under way.
    fn sphere(&self, ui: &mut egui::Ui, t: &timegrapher_core::sphere::SphereTable) {
        let names = crate::app::position::names(ui.ctx());
        let notes = match (self.test, self.saved) {
            (Some(t), _) => t.sphere_notes(names),
            (None, s) => s.map_or_else(Vec::new, |s| s.sphere_notes(self.free, names)),
        };
        let phase = self.phase.filter(|p| *p != Phase::Finished);
        let at = (self.test.zip(phase)).and_then(|(t, p)| row_under_way(t, p));
        let live = (self.live).filter(|_| matches!(phase, Some(Phase::Measuring(_))));
        sphere_test(ui, t, &notes, at.map(|p| (p.core(), live)));
    }

    /// This test's table, the saved run, or the take's own table.
    fn tables(&self, ui: &mut egui::Ui) {
        let sphere = self.sphere_table();
        if let Some(t) = &sphere {
            self.sphere(ui, t);
        } else if let Some(t) = self.test {
            this_test(ui, t, self.phase, self.live);
        }
        // An opened 24 hour half, or test of positions picked, shows the run as
        // saved, not read again.
        match (self.test, self.saved) {
            _ if sphere.is_some() => {}
            (None, Some(s)) => saved_test(ui, s, self.free),
            (None, None) => {
                if let Some(f) = self.free {
                    let none = FreeMarks::default();
                    match self.marks.unwrap_or(&none) {
                        m if m.opened_test => free_marks::opened_test(ui, f, m),
                        m => this_take_marked(ui, (f, m), self.card),
                    }
                }
            }
            _ => {}
        }
        let table = self.test.is_some() || self.saved.is_some() || self.free.is_some();
        if let Some(line) = self.temperature.filter(|_| table) {
            ui.label(RichText::new(line).color(theme::pal(ui).text));
        }
    }

    /// The full-wind test loaded at the start against this one, when
    /// there is one.
    fn comparison(&self, ui: &mut egui::Ui) {
        let c = match self.test {
            Some(t) => t
                .full
                .as_ref()
                .and_then(|(f, h)| comparison(f, *h, t.readings_so_far(), &t.read_on_each())),
            None => self.saved.zip(self.cards).and_then(saved_comparison),
        };
        let engines = match (self.test, self.saved) {
            (Some(t), _) => t.full.as_ref().map(|(f, _)| (&f.engine, engine())),
            (None, s) => s.and_then(|s| Some((&s.against.as_ref()?.engine, s.engine.clone()))),
        };
        let as_kept = self.test.is_none() && self.saved.is_some_and(|s| s.full_wind_unread);
        if let Some(c) = &c {
            ui.add_space(10.0);
            heading(
                ui,
                &format!("Full Wind Against {:.1} Hours", c.hours),
                "The full-wind test loaded at the start, against this one, run without \
                 winding or wearing the watch in between",
            );
            comparison_grid(ui, c);
            let apart = engines.is_some_and(|(full, own)| *full != own);
            for (on, line) in [
                (as_kept, session::TESTS_AS_KEPT),
                (apart, session::TWO_VERSIONS),
            ] {
                if on {
                    ui.label(RichText::new(line).color(theme::pal(ui).text_secondary));
                }
            }
        }
    }
}

/// This test's heading and its table, filling in as each position is
/// measured.
fn this_test(ui: &mut egui::Ui, t: &Test, phase: Option<Phase>, live: Option<&FreeCell>) {
    heading(
        ui,
        &test_title(t.wind_h()),
        "Each position's figures as soon as it is measured, read the same way as \
             the command line reads them",
    );
    test_table(ui, t, phase, live);
}

/// A Positions Test's heading: its hours after full wind for a 24 hour
/// half, never a wind it wasn't given (#1665).
pub(crate) fn test_title(wind_h: Option<f64>) -> String {
    wind_h.map_or_else(
        || "This Test".to_string(),
        |h| {
            format!(
                "This Test, {} h After Full Wind",
                timegrapher_core::figure_text::fixed_text(h, 1)
            )
        },
    )
}

/// The table of an opened test's saved results `s`, with the lines under it
/// that the test's own table had ([`saved_test_notes`]).
pub(crate) fn saved_test_table(s: &FullWind, free: Option<&FreeTable>) -> Table {
    let mut t = kept_table(s);
    if let Some(f) = free {
        t.notes.splice(0..0, saved_test_notes(s, f));
    }
    t
}

/// What an opened test's saved results `s` don't keep, from the take's own
/// table `f`: that a co-axial's amplitudes are estimates (#4286), then why
/// each position with no rate has none (#4235, #4323). Under its table, and
/// in what is saved and copied.
pub(crate) fn saved_test_notes(s: &FullWind, f: &FreeTable) -> Vec<String> {
    let read = opened_readings(f);
    let empty = (kept_figures(s).into_iter()).filter(|k| k.1.is_none());
    let why = empty.flat_map(|(p, ..)| {
        if let Some(r) = read.iter().find(|r| r.position == p) {
            return condition_lines(r, Kind::Positions);
        }
        vec![left_out_line(Kind::Positions, &(p, f.why_unread(p)))]
    });
    let estimate = f.estimate_note.map(String::from);
    estimate.into_iter().chain(why).collect()
}

/// Positions with nothing read, and core's reason for each
/// ([`timegrapher_core::take::NoReading`]).
pub type WhyUnread = Vec<(session::Position, String)>;

/// The lines for the positions `left` out of an opened take's `kind` table,
/// those its Copy and files are of (#4514): This Take's are of the six.
pub(crate) fn left_out_lines(left: &WhyUnread, kind: Kind, opened_test: bool) -> Vec<String> {
    let of = |p: &session::Position| match kind {
        Kind::Poise => p.top_deg().is_some(),
        _ => opened_test || session::Position::ALL.contains(p),
    };
    let left = left.iter().filter(|l| of(&l.0));
    left.map(|l| left_out_line(kind, l)).collect()
}

/// Core's line for a position left out, named as a `kind` table names it.
pub(crate) fn left_out_line(kind: Kind, (p, why): &(session::Position, String)) -> String {
    text_report::left_out_line(&kind.row_label(*p), why)
}

/// An opened 24 hour half's heading and table, from its saved results.
fn saved_test(ui: &mut egui::Ui, s: &FullWind, free: Option<&FreeTable>) {
    heading(
        ui,
        &test_title(s.wind_h),
        "Each position's figures as the test measured them, saved with the take",
    );
    table_grid(
        ui,
        ("positions", Kind::Positions),
        &saved_test_table(s, free),
        None,
        None,
    );
}

/// The word in the row under way.
pub(crate) fn row_status(t: &Test, phase: Option<Phase>) -> Option<&'static str> {
    match phase {
        Some(Phase::Settling(_)) => Some("Settling…"),
        Some(Phase::Measuring(_)) => Some("Measuring…"),
        Some(Phase::Paused) => Some("Paused"),
        Some(Phase::Held) => Some("Held"),
        Some(Phase::Turn | Phase::Moving) if t.needs_reading() => Some("Reading…"),
        // Nothing moves while the person checks the stand (Hugh 196).
        Some(Phase::Moving) if t.stand_checking => Some("Waiting…"),
        Some(Phase::Moving) if t.stand_arrived => Some("Catching up…"),
        Some(Phase::Moving) => Some("Turning…"),
        _ => None,
    }
}

/// The position [`row_status`]'s word is of: the one measured while it is
/// read, else the one the step panel's drawing shows, the next while the
/// watch is turned to it. Held between two, the next too: the one before
/// has its figures in its row.
fn row_under_way(t: &Test, phase: Phase) -> Option<Position> {
    match phase {
        Phase::Turn | Phase::Moving if t.needs_reading() => Some(t.position()),
        Phase::Held if t.done.len() > t.step => t.next_position(),
        _ => step_drawing::shown(t, phase).map(|s| s.0),
    }
}

/// A test's table, filling in as each position is measured, with
/// [`row_status`] in the row under way; the banner has the seconds.
pub(crate) fn test_table(
    ui: &mut egui::Ui,
    t: &Test,
    phase: Option<Phase>,
    live: Option<&FreeCell>,
) {
    let status = row_status(t, phase);
    let live = live.filter(|_| matches!(phase, Some(Phase::Measuring(_))));
    let id = match t.kind {
        Kind::Positions => "positions",
        Kind::Poise => "poise",
        Kind::Complication => "complication",
    };
    if t.kind == Kind::Complication {
        complication_grid(ui, t, status.map(str::to_string), live);
    } else {
        let mut shown = test_rows(t);
        shown.notes.extend(t.stand_notes());
        let at = phase.and_then(|p| row_under_way(t, p));
        table_grid(ui, (id, t.kind), &shown, at.zip(status), live);
    }
}

/// A finished test's saved take being analysed again, or that it couldn't
/// be, as a plain line at the top of the pane, outside its scrolling, where
/// the banner was while the test ran (#1958, Hugh 5 on #2067).
pub(crate) fn saved_read_line(ui: &mut egui::Ui, t: Option<&Test>, phase: Option<Phase>) {
    let finished = phase.is_none_or(|p| p == Phase::Finished);
    if let Some(n) = t.filter(|_| finished).and_then(Test::saved_read_note) {
        line_over_table(ui, &n);
    }
}

/// The same line over an opened test's empty table.
pub(crate) fn none_measured_line(ui: &mut egui::Ui) {
    line_over_table(ui, timegrapher_core::test_marks::NONE_MEASURED);
}

fn line_over_table(ui: &mut egui::Ui, words: &str) {
    ui.label(RichText::new(words).color(theme::pal(ui).text));
    ui.add_space(6.0);
}

/// This take's positions, as marked on the card, with the lines under
/// their table.
#[cfg(test)]
fn this_take(ui: &mut egui::Ui, f: &FreeTable, card: &str) {
    this_take_marked(ui, (f, &FreeMarks::default()), card);
}

/// [`this_take`] with the take's marks `m`, the position settling counting
/// down in its row (#2966).
fn this_take_marked(ui: &mut egui::Ui, (f, m): (&FreeTable, &FreeMarks), card: &str) {
    heading(
        ui,
        "This Take",
        &format!(
            "Each position marked on the {card} card, read as \
             the command line reads a take"
        ),
    );
    free_grid_marked(ui, f, m);
    // What its Copy says of each position (#4603), a 45° stop's too, which
    // has a row here.
    let mut read: Vec<&Reading> = f.six.0.iter().collect();
    let more = f.upright.0.iter();
    read.extend(more.filter(|r| session::Position::HALF_HOURS.contains(&r.position)));
    // The stand's notes kept with the take, after core's (#3053).
    let notes: Vec<String> = (f.beat_error_note.iter())
        .cloned()
        .chain(f.estimate_note.map(String::from))
        .chain(
            read.into_iter()
                .flat_map(|r| condition_lines(r, Kind::Positions)),
        )
        .chain(Kind::Positions.stand_words(&m.stand_notes))
        .collect();
    fact_lines(ui, (f.beat_error_max.as_deref(), f.dvh), &notes);
}

/// The Info panel's lines (#1528): how the table for a take is read.
fn info_lines(settle_s: f64) -> Vec<String> {
    vec![
        format!(
            "Duration leaves out the first {} after each change of position (Settle) and \
             masked time.",
            table_duration(settle_s)
        ),
        "A position shows readings once it has 10 s.".to_string(),
    ]
}

/// Which full-wind results a Full Wind table gives.
#[derive(Clone, Copy, PartialEq)]
enum FullWindOf {
    /// Those an opened 24 hour half was set against, saved with it.
    Saved,
    /// Those loaded for the next test, or for the one `running`.
    Loaded { running: bool },
}

/// A full-wind test's results, with Remove on loaded ones while no test
/// runs: whether Remove was pressed.
fn full_wind_section(
    ui: &mut egui::Ui,
    full: &FullWind,
    order: &[session::Position],
    of: FullWindOf,
) -> bool {
    let pal = theme::pal(ui);
    let mut removed = false;
    ui.horizontal(|ui| {
        let hover = match of {
            FullWindOf::Saved => {
                "The results of the test just after winding that this test was set \
                 against, saved with it"
            }
            FullWindOf::Loaded { .. } => {
                "The results loaded from the test just after winding, to set the next \
                 test against"
            }
        };
        heading(ui, "Full Wind", hover);
        ui.label(RichText::new(earlier_line(full)).color(pal.text_secondary));
        if of == (FullWindOf::Loaded { running: false })
            && ui
                .add(egui::Button::new("Remove").frame_when_inactive(false))
                .on_hover_text(
                    "Set these results aside: the next test is then a full-wind \
                         one",
                )
                .clicked()
        {
            removed = true;
        }
    });
    let id = match of {
        FullWindOf::Saved => "saved against",
        FullWindOf::Loaded { .. } => "earlier",
    };
    table_grid(
        ui,
        (id, Kind::Positions),
        &kept_table_in(full, order),
        None,
        None,
    );
    removed
}

/// What the pane says under its tables, in one line: the next thing to
/// do. With nothing yet, where the test starts; with full-wind results
/// loaded, what the next test does with them; after a full-wind test, the
/// test 24 hours after winding. The steps are in its "?" (Hugh, #1528).
/// None over an opened 24 hour half (`saved`), whose tables have rows.
/// Set up by New Test (`ready`), the next step: Start Test (#1959).
#[cfg(test)]
fn about_text(
    test: Option<&Test>,
    earlier: Option<&FullWind>,
    flags: (bool, bool, bool),
) -> std::borrow::Cow<'static, str> {
    about_text_for(test, earlier, flags, (List::Six, "Dial Up"))
}

/// [`about_text`] naming `list`, the list the next test runs: the menu's,
/// or with full-wind results loaded, theirs (Walter 195), and `first`,
/// the name of the stop a test set up by New Test begins in (Walter 204).
fn about_text_for(
    test: Option<&Test>,
    earlier: Option<&FullWind>,
    (watch, saved, ready): (bool, bool, bool),
    (list, first): (List, &str),
) -> std::borrow::Cow<'static, str> {
    let text = match (test, earlier) {
        (None, None) if saved => "",
        // True before Start Test and while the stand goes round.
        (None, None) if ready && matches!(list, List::Sphere(_)) => {
            "Wind the watch fully. From Start Test the stand first goes to every position \
             without listening, for you to watch. Start Listening then begins round 1."
        }
        (None, None) if ready => {
            return format!(
                "Wind the watch, then press Start Test on the Listen card. It begins in {first}."
            )
            .into();
        }
        (None, None) => match list {
            List::Six => "New Test leads you through the six positions.",
            List::Ten => "New Test leads you through the ten positions.",
            List::Picked => "New Test leads you through the positions picked.",
            List::Sphere(SphereSize::P26) => {
                "New Test measures the watch in 26 positions over the whole sphere."
            }
            List::Sphere(SphereSize::P50) => {
                "New Test measures the watch in 50 positions over the whole sphere."
            }
            List::Sphere(SphereSize::P100) => {
                "New Test measures the watch in 100 positions over the whole sphere."
            }
        },
        (None, Some(e)) => match e.list() {
            List::Six => {
                "Start Test runs the six positions again and sets them against these results."
            }
            List::Ten => {
                "Start Test runs the ten positions again and sets them against these results."
            }
            List::Picked | List::Sphere(_) => {
                "Start Test runs the same positions again, in the same order, and sets them \
                 against these results."
            }
        },
        // A whole-sphere test runs at full wind only.
        (Some(t), _) if t.sphere.is_some() => "",
        (Some(t), _) if t.readings.iter().any(|r| !r.is_empty()) && t.full.is_none() && watch => {
            "For the same test 24 hours after winding, leave the watch unwound and off \
                 the wrist, then set Wind to 24 Hours After and press New Test."
        }
        (Some(t), _) if t.readings.iter().any(|r| !r.is_empty()) && t.full.is_none() => {
            "For the same test 24 hours after winding, first keep these results with Save \
                 Results for 24 Hours\u{2026} on the toolbar. \"?\" has the steps."
        }
        _ => "",
    };
    text.into()
}

/// How long each position settles and is measured, and how to read the
/// results.
fn test_footer(ui: &mut egui::Ui, t: &Test) {
    let pal = theme::pal(ui);
    ui.add(
        egui::Label::new(
            RichText::new(t.footer_text())
                .small()
                .color(pal.text_tertiary),
        )
        .wrap(),
    );
}

/// A row of the table: position, rate, rate less the mean, amplitude and
/// beat error.
pub type Row = (String, Option<f64>, Option<f64>, Option<f64>, Option<f64>);

/// The figures behind the results table: each position's label, rate,
/// rate less the mean, amplitude and beat error (a size), then the means.
pub struct Table {
    pub rows: Vec<Row>,
    /// Each row's ±s, written after its Rate, Amplitude and Beat Error
    /// (core [`FigureSes`], #2085); none for a saved test's results,
    /// which keep none.
    pub pms: Vec<FigureSes>,
    /// The stops marked under 10 s, too short to read: each label and
    /// duration, shown in its slot as the Positions table shows it.
    pub short: Vec<(String, f64)>,
    pub beat_error_hovers: Vec<String>,
    /// Each position's beat error dimmed: one not from the unlock (from
    /// the drop, or its source not recorded), as in the Power Reserve
    /// table; never where it has none (#3773).
    pub beat_error_dimmed: Vec<bool>,
    /// The Beat Error lines where there are no hovers, as a take's hover
    /// gives them (core [`session::StateIndices::beat_error_lines`]).
    pub beat_error_lines: Vec<String>,
    /// The Average row's Beat Error hover: its source, in the cells'
    /// words (core `session::beat_error_source_label`).
    pub beat_error_mean_hover: String,
    pub mean_rate: Option<f64>,
    pub mean_amplitude: Option<f64>,
    pub mean_beat_error: Option<f64>,
    /// The largest difference between the rates, s/d (D).
    pub largest_difference: Option<f64>,
    /// The same for amplitude, degrees, and beat error, ms.
    pub largest_amplitude: Option<f64>,
    pub beat_error_difference: Option<f64>,
    /// The Largest Difference row's name: core's for the table's list,
    /// "Largest Difference" for the six, "Largest Difference over 10
    /// stops" for another (#3062), and each figure's count for its hover
    /// where they differ.
    pub largest_label: String,
    pub largest_counts: Option<String>,
    /// How many of the rows gave a rate, and an amplitude: those the mean
    /// is over, where there is one (core
    /// [`stop::table::PositionsFigures::over`], #2922).
    pub mean_over: [usize; 2],
    /// The positions the table is over, in order: its rows' slots
    /// ([`table_slots`]).
    pub order: Vec<Position>,
    /// The largest beat error with its ± and the position it was read in,
    /// "Largest beat error: 0.70 ± 0.03 ms in Crown Left (CL, 6H).": core
    /// [`session::StateIndices::beat_error_max_sentence`] (#2886), the
    /// line the CSV writes too (#2851). None
    /// where core gives none (fewer than two positions of the chosen
    /// beat-error source).
    pub beat_error_max: Option<String>,
    /// The vertical positions' mean rate less the horizontal ones', s/d
    /// (DVH).
    pub dvh_rate: Option<f64>,
    /// The same for amplitude, degrees.
    pub dvh_amplitude: Option<f64>,
    /// Conditions found in a position's sound, one line each: no regular
    /// beat, clipping, a short stretch of beats.
    pub notes: Vec<String>,
    /// Each row's time read, seconds, when the table is of readings taken
    /// here; empty for a saved test's results, which keep none.
    pub durations: Vec<f64>,
    /// With no test on the Bench, a free take's marks: each stop with no
    /// reading says what it has instead, settling, Ended in Settle or Not
    /// marked, and the Duration column shows from the first mark (#2966).
    /// An opened Positions Test's too, for its stops Ended in Settle. None
    /// for a running test and a saved test's results.
    pub free: Option<FreeMarks>,
}

/// The table from the readings, with the figures `timegrapher session`
/// prints for the same stretches and its position names, over the
/// positions of `kind`.
pub fn table(readings: &[Reading], kind: Kind) -> Table {
    table_in(readings, kind, kind.rows())
}

/// Core's lines on what was found in the sound of reading `r`, its position
/// named as a `kind` table names it.
fn condition_lines(r: &Reading, kind: Kind) -> Vec<String> {
    text_report::conditions(&kind.row_label(r.position), r.bph_set, &r.measurement)
}

/// [`table`] over `order`: a running test's own positions.
fn table_in(readings: &[Reading], kind: Kind, order: &[Position]) -> Table {
    let figures = text_report::figures(readings);
    let estimate = text_report::estimate_note(readings).map(String::from);
    let conditions = readings.iter().flat_map(|r| condition_lines(r, kind));
    let notes = estimate.into_iter().chain(conditions).collect();
    let mut t = table_of_over(&figures, notes, kind, order);
    t.durations = readings.iter().map(|r| r.duration_s).collect();
    t
}

/// A test's table so far. A position its saved take left out says why in
/// core's words for that, as the take opened again and `session` do.
pub(crate) fn test_rows(t: &Test) -> Table {
    let mut shown = table_in(t.readings_so_far(), t.kind, t.rows());
    if t.kind == Kind::Positions {
        shown.notes = table_in(&t.noted(), t.kind, t.order()).notes;
        shown.notes.extend(t.unread_lines());
    }
    shown
}

/// The table of an earlier test's saved results, over the positions it
/// kept.
pub fn kept_table(full: &FullWind) -> Table {
    let figures = kept_figures(full);
    table_of_over(
        &figures,
        kept_notes(full),
        Kind::Positions,
        &kept_order(full),
    )
}

/// The stand's notes a saved test kept on its readings (#3053), in the
/// order measured: under its table wherever it shows, as they showed
/// under the test's.
pub fn kept_notes(full: &FullWind) -> Vec<String> {
    let rows = full.positions.iter();
    let notes: Vec<StandNote> = rows.flat_map(|k| k.stand_notes.clone()).collect();
    Kind::Positions.stand_words(&notes)
}

/// [`kept_table`] with its rows in `order`, the rows of the table it sits
/// under, so the two read across row by row whatever order the earlier
/// test was recorded in (Hugh on #1853). A position `order` doesn't hold
/// comes after, as saved.
pub fn kept_table_in(full: &FullWind, order: &[session::Position]) -> Table {
    let mut figures = kept_figures(full);
    figures.sort_by_key(|f| order.iter().position(|&p| p == f.0).unwrap_or(order.len()));
    table_of_over(
        &figures,
        kept_notes(full),
        Kind::Positions,
        &kept_order(full),
    )
}

/// The positions saved test `full` ran, by core's rule, which `session`
/// reads the same file by (core `stop::table::kept_list`).
pub(crate) fn kept_order(full: &FullWind) -> Vec<Position> {
    order_kept(&full.stops, &kept_figures(full))
}

/// The positions a test with `figures` ran: the six, or ten where it
/// measured a 45° stop.
fn held_order(figures: &[SourcedFigures]) -> Vec<Position> {
    order_kept(&[], figures)
}

/// Core `stop::table::kept_list` in the app's positions.
fn order_kept(stops: &[Stop], figures: &[SourcedFigures]) -> Vec<Position> {
    let read: Vec<session::Position> = figures.iter().map(|f| f.0).collect();
    let list = timegrapher_core::stop::table::kept_list(stops, &read);
    list.into_iter().filter_map(Position::of_core).collect()
}

/// A saved test's figures, as core reads them, each with the ±s it was
/// saved with (none in a save from before #2995).
fn kept_figures(full: &FullWind) -> Vec<SourcedFigures> {
    full.positions
        .iter()
        .filter_map(|k| {
            Some((
                session::Position::parse(&k.position)?,
                k.rate_s_per_day,
                k.amplitude_deg,
                k.beat_error_ms,
                k.beat_error_source,
                k.ses,
            ))
        })
        .collect()
}

/// The table's summary lines are core `session::sourced_indices`, the values
/// `timegrapher session` gives for the same readings (repeat readings of
/// a position averaged first), over the positions of the test's `kind`:
/// the six, or the Dynamic Poise test's eight upright stops.
#[cfg(test)]
fn table_of(figures: &[SourcedFigures], notes: Vec<String>, kind: Kind) -> Table {
    table_of_over(figures, notes, kind, kind.rows())
}

/// [`table_of`] over `order`, a Positions Test's list. Over a list other
/// than the six (#3062), its Average, largest differences and vertical
/// less horizontal are core's over the list's stops
/// ([`stop::table::list_figures`], Norm 175 Q6a): each over the stops it
/// was read at, the group figures only with all their positions in the
/// list.
fn table_of_over(
    figures: &[SourcedFigures],
    mut notes: Vec<String>,
    kind: Kind,
    order: &[Position],
) -> Table {
    let over: Vec<session::Position> = order.iter().map(|p| p.core()).collect();
    // A Positions Test's figures for its list, as its report and CSV give
    // them (Norm 189); the other tests' over their own order.
    let pf = match kind {
        Kind::Positions => stop::table::positions_figures(figures, &over, &over),
        _ => stop::table::PositionsFigures::of(session::sourced_indices_over(None, figures, &over)),
    };
    // From Average only once there is an average (#1959).
    let mean = pf.average_row().and_then(|a| a[0]);
    let ix = pf.ix;
    // The note only when a position is left out of the average, or there
    // is none to take (Hugh on #2154 and #2349).
    notes.extend(ix.beat_error_note(|p| kind.row_label(p)));

    Table {
        beat_error_hovers: figures
            .iter()
            .map(|f| session::beat_error_source_label(f.4).into())
            .collect(),
        beat_error_dimmed: figures
            .iter()
            .map(|f| session::BeatErrorSource::greyed(f.3, f.4))
            .collect(),
        beat_error_lines: ix.beat_error_lines(|p| kind.row_label(p)),
        beat_error_mean_hover: session::beat_error_source_label(ix.beat_error_source).into(),
        pms: figures.iter().map(|f| f.5).collect(),
        rows: figures
            .iter()
            .map(|&(p, rate, amp, be, ..)| {
                (
                    kind.row_label(p),
                    rate,
                    rate.zip(mean).map(|(x, x0)| x - x0),
                    amp,
                    be,
                )
            })
            .collect(),
        mean_rate: ix.x,
        mean_amplitude: ix.amplitude_mean,
        mean_beat_error: ix.beat_error_mean,
        largest_difference: ix.d_rate,
        largest_amplitude: ix.d_amplitude,
        beat_error_difference: ix.d_beat_error,
        beat_error_max: ix.beat_error_max_sentence(Default::default()),
        dvh_rate: ix.dvh_rate,
        dvh_amplitude: ix.dvh_amplitude,
        largest_label: pf.largest_label,
        largest_counts: pf.counts,
        mean_over: pf.over,
        order: order.to_vec(),
        notes,
        durations: Vec::new(),
        short: Vec::new(),
        free: None,
    }
}

impl Table {
    /// The Average row's rate, amplitude and beat error, where it has one
    /// (core [`stop::table::average_row`], #3598).
    pub fn average_row(&self) -> Option<[Option<f64>; 3]> {
        stop::table::average_row(
            [self.mean_rate, self.mean_amplitude, self.mean_beat_error],
            self.mean_over,
        )
    }
}

/// One row of a free take's table: what the position's duration allows.
#[derive(Debug, Clone, PartialEq)]
pub enum FreeCell {
    /// No time marked in the position.
    NotMarked,
    /// Marked, but each stretch in it ended within its Settle, so nothing
    /// was read (Hugh 102 on #2159): where the first was marked and ended,
    /// seconds into the take, and the Settle, seconds.
    EndedInSettle(f64, f64, f64),
    /// Marked, but under the 10 s one reading needs.
    Short,
    /// 10 s or more marked, but no stretch of it clear enough to read
    /// (cut by masks, breaks or a beat lost).
    Unread,
    /// Its rate, amplitude and beat error (a size).
    Read(Option<f64>, Option<f64>, Option<f64>),
}

/// A free take's table: each position in the card's order with its
/// duration and readings, then the mean and the largest difference of
/// rate, amplitude and beat error over the positions read. The figures
/// are core `session::take_tables`'s.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FreeTable {
    /// Each position's label, duration, cell and ±s (#2085).
    pub rows: Vec<(String, f64, FreeCell, FigureSes)>,
    /// Rate (s/d), amplitude (degrees) and beat error (ms).
    pub mean: [Option<f64>; 3],
    pub largest: [Option<f64>; 3],
    /// How many positions have readings.
    pub read: usize,
    /// The 45° stops read in the take, after the six and outside their
    /// Average and Largest Difference (Peter, 2026-11-18, #1941): each
    /// stop's label, code, duration, figures and their ±s.
    pub extra: Vec<(String, &'static str, f64, FreeCell, FigureSes)>,
    /// The six positions as readings, for the pane's exports with no test
    /// on the Bench (#1660).
    pub six: TakeReadings,
    /// The take's upright stops read the same way, for the Dynamic Poise
    /// pane with no test on the Bench (#1619).
    pub upright: TakeReadings,
    /// The upright stops marked under 10 s, each label and duration
    /// (Hugh on #1964).
    pub short: Vec<(String, f64)>,
    /// The six's largest beat error line, with its ± and position (core
    /// [`session::StateIndices::beat_error_max_sentence`]), their vertical
    /// less horizontal rate and amplitude (DVH), and core's note on the
    /// rows the Beat Error figures leave out
    /// ([`session::StateIndices::beat_error_note`]): the lines under the
    /// This Test table, under this one too (#2917).
    pub beat_error_max: Option<String>,
    pub dvh: [Option<f64>; 2],
    pub beat_error_note: Option<String>,
    /// That a co-axial's amplitudes are estimates, the next line there
    /// (core `measure::coaxial_estimate_note`, #4226).
    pub estimate_note: Option<&'static str>,
}

impl FreeTable {
    /// Whether `p` has a reading.
    pub(crate) fn reads(&self, p: session::Position) -> bool {
        let mut read = self.six.0.iter().chain(&self.upright.0);
        read.any(|r| r.position == p)
    }

    /// Core's reason why `p`, marked, has no reading: every stretch in it
    /// ended in its Settle, or the seconds measured, under 10 s.
    pub(crate) fn why_unread(&self, p: session::Position) -> String {
        use timegrapher_core::take::NoReading;
        let label = position_label(p);
        let six = self.rows.iter().map(|r| (&r.0, r.1, &r.2));
        let mut rows = six.chain(self.extra.iter().map(|e| (&e.0, e.2, &e.3)));
        let measured_s = match rows.find(|r| *r.0 == label) {
            Some((.., FreeCell::EndedInSettle(..))) => return NoReading::Nothing.to_string(),
            row => row.map_or(0.0, |r| r.1),
        };
        let length_s = measured_s;
        let short = NoReading::Short {
            measured_s,
            length_s,
        };
        short.to_string()
    }

    /// Whether it is an opened Positions Test's stopped before any
    /// position was measured: the default, with no row, where every take
    /// read has the six (#3756).
    fn none_measured(&self) -> bool {
        self.rows.is_empty()
    }
}

/// A take's positions read again, as readings: each position marked long
/// enough to read, in the order core `session::position_rows` gives.
#[derive(Debug, Clone, Default)]
pub struct TakeReadings(pub Vec<Reading>);

/// The same when every reading has the same position, duration and
/// figures.
impl PartialEq for TakeReadings {
    fn eq(&self, other: &Self) -> bool {
        let durations = |u: &TakeReadings| u.0.iter().map(|r| r.duration_s).collect::<Vec<_>>();
        text_report::figures(&self.0) == text_report::figures(&other.0)
            && durations(self) == durations(other)
    }
}

/// The readings of core's `rows` that were read, for a take at `bph`,
/// `bph_set` the beat rate supplied (as a test's readings carry it).
pub fn take_readings(
    rows: &[session::PositionRow],
    bph: u32,
    bph_set: Option<u32>,
) -> TakeReadings {
    TakeReadings(
        rows.iter()
            .filter_map(|r| {
                Some(Reading {
                    label: position_label(r.position),
                    position: r.position,
                    wind_h: None,
                    date: None,
                    notes: None,
                    duration_s: r.duration_s,
                    bph,
                    bph_set,
                    bph_set_from: None,
                    run: None,
                    complication: None,
                    measurement: r.measurement.clone()?,
                    cycles: Vec::new(),
                    shape: None,
                    reference: None,
                    temperature: None,
                })
            })
            .collect(),
    )
}

/// The six in the Current Position card's order, as the free take's
/// table lists them: DU, DD, CU, CD, CL, CR.
pub fn card_order() -> Vec<session::Position> {
    Position::ALL
        .iter()
        .filter_map(|p| session::Position::parse(p.code()))
        .collect()
}

/// Core's rows of a take's table in the card's order ([`card_order`]).
pub fn card_rows(t: &session::PositionsTable) -> Vec<session::PositionRow> {
    card_order()
        .into_iter()
        .filter_map(|p| t.rows.iter().find(|r| r.position == p).cloned())
        .collect()
}

/// A stop marked too short to read, in its Rate cell: from the Rate
/// column's left in a tight table, as the words under way are, across the
/// empty figure cells, so it never runs back over the Duration (Walter
/// and Hugh on #1964). The Positions table and Dynamic Poise share it.
pub(crate) fn under_10_s_cell(ui: &mut egui::Ui, (fw, tight): (f32, bool)) {
    let ink = theme::pal(ui).text_secondary;
    status_cell(ui, (fw, tight), UNDER_10_S.into(), ink);
}

/// What a stop marked too short to read says in its row.
pub(crate) const UNDER_10_S: &str = "Under 10 s";

/// A duration as the table writes it: "35 s", "4 min 10 s", "1 h 5 min".
pub(crate) fn table_duration(v: f64) -> String {
    let s = v.round().max(0.0) as u64;
    match (s / 3600, s % 3600 / 60, s % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s} s"),
        (h, 0, _) => format!("{h} h"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

/// The label of a table's Largest Difference row, with its hover.
fn largest_label(ui: &mut egui::Ui) {
    let pal = theme::pal(ui);
    ui.label(
        RichText::new(stop::table::LARGEST_DIFFERENCE)
            .strong()
            .color(pal.text),
    )
    .on_hover_text(LARGEST_HINT);
}

/// What the Largest Difference row is, for its hover.
const LARGEST_HINT: &str =
    "Between the positions read: the highest rate, amplitude or beat error less the lowest";

/// A test's Largest Difference label, its name core's for the table's
/// list ([`Table::largest_label`]), with [`largest_label`]'s hover and
/// each figure's count after it where they differ.
fn list_largest_label(ui: &mut egui::Ui, t: &Table) {
    let pal = theme::pal(ui);
    let hint = match &t.largest_counts {
        Some(counts) => format!("{LARGEST_HINT}. {counts}"),
        None => LARGEST_HINT.to_string(),
    };
    ui.label(RichText::new(&t.largest_label).strong().color(pal.text))
        .on_hover_text(hint);
}

/// The full-wind test against the 24 hour half: core's
/// [`session::Comparison`].
pub use session::Comparison;

/// Full wind (`full`) against the 24 hour half's `readings`, `hours`
/// later. The kept figures stand in for the full-wind measurements. `on` is
/// what each was read on, full wind first ([`Test::read_on_each`]); the half is of the full-wind test's positions.
pub fn comparison(
    full: &FullWind,
    hours: f64,
    readings: &[Reading],
    on: &[ReadOn; 2],
) -> Option<Comparison> {
    let picked = cores(&kept_order(full));
    session::comparison(
        &kept_figures(full),
        hours,
        &text_report::figures(readings),
        on.each_ref(),
        [&picked, &picked],
    )
}

/// A saved 24 hour half (`later`) against the full-wind results it was set
/// against, both from the file: what the run showed, read again from
/// nothing but its saved rows. None for a full-wind test's results.
pub fn saved_comparison((later, cards): Saved) -> Option<Comparison> {
    let full = later.against.as_deref()?;
    session::comparison(
        &kept_figures(full),
        later.wind_h?,
        &kept_figures(later),
        saved_on((later, cards)).each_ref(),
        [full, later]
            .map(|f| cores(&kept_order(f)))
            .each_ref()
            .map(|p| &p[..]),
    )
}

/// The test as text a spreadsheet takes: the watch and how it was read,
/// the table with each figure's standard error, and in the 24 hour half
/// both tests side by side, all written by core [`csv_report`] (#2851).
/// Fields are split by `sep`: a comma for a CSV file, a tab for the
/// clipboard.
pub fn export_text(test: &Test, about: &About, sep: char) -> String {
    let head = csv_report::Head {
        began_utc: Some(test.began_utc()),
        full_wind: test
            .full
            .as_ref()
            .map(|(full, h)| (full.began_utc.clone(), *h)),
        settle_s: Some(test.settle_s),
        measure_s: Some(test.measure_s),
        ..csv_head(about)
    };
    let readings = test.readings_so_far();
    match test.kind {
        Kind::Complication => complication_export(&head, test, sep),
        Kind::Poise => poise_csv(&head, readings, sep),
        Kind::Positions => {
            if let Some(t) = test.sphere_table() {
                return csv_report::sphere(&head, &t, &test.sphere_notes(about.names), sep);
            }
            let full = test.full.as_ref().map(|(f, h)| (kept_of(f), *h));
            let on = test.read_on_each();
            let earlier = full.as_ref().map(|f| earlier_of(f, &on));
            let figures = text_report::figures(readings);
            let order = csv_report::order_of(&figures);
            let list = cores(test.order());
            let head = csv_report::Head {
                unread: about.unread_in_names(test.unread_lines()),
                ..head
            };
            let noted = test.noted();
            csv_report::positions_listed(&head, &figures, &noted, earlier, (&order, &list), sep)
        }
    }
}

/// The Complication Test as text under `head`.
fn complication_export(head: &csv_report::Head, test: &Test, sep: char) -> String {
    let mut out = csv_report::head(head, test.readings_so_far(), sep);
    out += &csv_report::line(
        &["Position".into(), test.position().name().to_string()],
        sep,
    );
    out.push('\n');
    out += &complication_text(test, sep);
    out
}

/// An opened take's Complication Test as text, as [`export_text`] gives
/// the test's when it ran (#3904): when it began, Unix seconds, and its
/// settling and measuring times are the take's, each left out where the
/// take doesn't say.
pub fn opened_complication_text(
    test: &Test,
    about: &About,
    began_unix: Option<f64>,
    (settle_s, measure_s): (Option<f64>, Option<f64>),
    sep: char,
) -> String {
    let head = csv_report::Head {
        began_utc: began_unix.map(utc_of),
        settle_s,
        measure_s,
        ..csv_head(about)
    };
    complication_export(&head, test, sep)
}

/// Core's positions of `order`.
fn cores(order: &[Position]) -> Vec<session::Position> {
    order.iter().map(|p| p.core()).collect()
}

/// An opened 24 hour half's saved results as text, as [`export_text`]
/// gives the test's when it ran (#1706): the watch and how it was read as
/// the results keep them, the table the pane shows, then the full-wind
/// test against it. A line the results don't keep is left out.
pub fn saved_export_text((s, cards): Saved, about: &About, sep: char) -> String {
    let head = csv_report::Head {
        began_utc: Some(s.began_utc.clone()),
        full_wind: s
            .against
            .as_deref()
            .zip(s.wind_h)
            .map(|(full, h)| (full.began_utc.clone(), h)),
        settle_s: s.settle_s,
        measure_s: s.measure_s,
        ..csv_head(&saved_about(s, about))
    };
    if let Some(t) = s.sphere_table() {
        return csv_report::sphere(&head, &t, &about.unread, sep);
    }
    let full = saved_full(s);
    let on = saved_on((s, cards));
    let earlier = full.as_ref().map(|f| earlier_of(f, &on));
    let figures = kept_figures(s);
    let order = csv_report::order_of(&figures);
    let list = cores(&kept_order(s));
    csv_report::positions_listed(&head, &figures, &[], earlier, (&order, &list), sep)
}

/// An opened 24 hour half's saved results as the plain-text report, as
/// [`report_text`] gives the test's (#1706): its rows in the order the
/// pane shows them, then the full-wind test against it. `take` is the
/// take's folder name, for the Date.
pub fn saved_report_text(
    (s, cards): Saved,
    about: &About,
    lift_known: bool,
    take: Option<&str>,
) -> String {
    let about = saved_about(s, about);
    let lengths = s.settle_s.zip(s.measure_s);
    let header = report_header(&about, lift_known, take, lengths);
    if let Some(t) = s.sphere_table() {
        return text_report::sphere(&header, &t, &about.unread);
    }
    let figures = kept_figures(s);
    let order: Vec<session::Position> = figures.iter().map(|f| f.0).collect();
    let full = saved_full(s);
    let on = saved_on((s, cards));
    let earlier = full.as_ref().map(|f| earlier_of(f, &on));
    let list = cores(&kept_order(s));
    text_report::positions_listed(&header, &figures, earlier, (&order, &list), &[])
}

/// A kept test's figures, and the positions it was of, read or not.
type Kept = (Vec<SourcedFigures>, Vec<session::Position>);

fn kept_of(f: &FullWind) -> Kept {
    (kept_figures(f), cores(&kept_order(f)))
}

/// The full-wind test a saved 24 hour half was set against, and the hours
/// since. None for a full-wind test's results.
fn saved_full(s: &FullWind) -> Option<(Kept, f64)> {
    s.against
        .as_deref()
        .zip(s.wind_h)
        .map(|(f, h)| (kept_of(f), h))
}

/// The sound cards a full-wind test and the 24 hour half after it were
/// recorded on, each where it is known.
pub type Cards = [Option<InputId>; 2];

/// A saved 24 hour half's results, and the two's cards.
pub type Saved<'a> = (&'a FullWind, &'a Cards);

/// What kept test `f`, recorded on `card`, was read on. Its beat rate is the
/// one it was set to: on Auto, none.
fn kept_on(f: &FullWind, card: &Option<InputId>) -> ReadOn {
    let on = |k: &KeptRow| {
        Some(RateOn {
            position: session::Position::parse(&k.position)?,
            bph: f.bph,
            corrected: k.clock_corrected,
            card: card.clone(),
            file: None,
        })
    };
    ReadOn {
        rates: (f.positions.iter())
            .filter(|k| k.has_figures())
            .filter_map(on)
            .collect(),
        lift_deg: f.lift_angle_deg,
    }
}

/// What a saved 24 hour half and the full-wind test it was set against were
/// read on, that one first.
fn saved_on((s, [full, own]): Saved) -> [ReadOn; 2] {
    let against = s.against.as_deref().map(|f| kept_on(f, full));
    [against.unwrap_or_default(), kept_on(s, own)]
}

/// A full-wind test's figures and the hours since it, as the earlier test
/// a table is set against, the two read `on`.
fn earlier_of<'a>(
    ((figures, picked), hours): &'a (Kept, f64),
    on: &'a [ReadOn; 2],
) -> text_report::Earlier<'a> {
    text_report::Earlier {
        figures,
        hours: WindHours::measured(*hours),
        on: on.each_ref(),
        picked,
    }
}

/// The watch as saved results keep it, the pane's where they keep none.
fn saved_about(s: &FullWind, about: &About) -> About {
    let or = |kept: &str, now: &str| if kept.trim().is_empty() { now } else { kept }.to_string();
    About {
        watch: or(&s.watch, &about.watch),
        calibre: or(&s.calibre, &about.calibre),
        bph: s.bph.or(about.bph),
        lift_angle_deg: s.lift_angle_deg.unwrap_or(about.lift_angle_deg),
        names: about.names,
        unread: about.unread.clone(),
        temperature: about.temperature.clone(),
    }
}

/// A reopened take's table of `kind` as text, as [`export_text`] gives
/// a test's: the watch and how it was read, the table, and for Dynamic
/// Poise the fit. The rows are the ones the pane shows (#1657, #1660); a
/// take keeps no test of its own, so there is no settling or start to
/// give.
pub fn kept_rows_text(readings: &[Reading], kind: Kind, about: &About, sep: char) -> String {
    let head = csv_head(about);
    if kind == Kind::Poise {
        return poise_csv(&head, readings, sep);
    }
    let figures = text_report::figures(readings);
    let order = csv_report::order_of(&figures);
    let list = cores(&held_order(&figures));
    csv_report::positions_listed(&head, &figures, readings, None, (&order, &list), sep)
}

/// The watch, its calibre, beat rate and lift, as the CSV's first lines
/// give them.
fn csv_head(about: &About) -> csv_report::Head {
    csv_report::Head {
        watch: about.watch.clone(),
        calibre: about.calibre.clone(),
        bph: about.bph,
        lift_angle_deg: Some(about.lift_angle_deg),
        names: about.names,
        unread: about.unread_in_names(Vec::new()),
        temperature: about.temperature.clone(),
        ..Default::default()
    }
}

/// A Dynamic Poise table as core [`csv_report::poise`] writes it, its
/// rows round the dial as the pane's table has them.
fn poise_csv(head: &csv_report::Head, readings: &[Reading], sep: char) -> String {
    csv_report::poise(head, readings, &session::Position::UPRIGHT, sep)
}

/// The Dynamic Poise table's Average rate, and its name on the picture's
/// average line and ring, "Average +4.0", as its Average row shows it.
pub fn poise_mean(readings: &[Reading]) -> Option<(f64, String)> {
    let m = timegrapher_core::poise_picture::mean(readings)?;
    Some((m, timegrapher_core::poise_picture::mean_name(m)))
}

/// The poise fit of a test's upright readings ([`poise::shown_fit`]).
pub fn poise_fit(readings: &[Reading]) -> Option<poise::PoiseFit> {
    poise::shown_fit(readings.iter().map(|r| (r.position, &r.measurement)))
}

/// The dialog for saving the full-wind results for the 24 hour half,
/// starting in `dir`.
pub fn results_dialog(k: &FullWind, dir: &std::path::Path) -> rfd::FileDialog {
    let stamp: String = k
        .began_utc
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == 'T')
        .take(15)
        .collect();
    let mut d = rfd::FileDialog::new()
        .set_title("Save the Results for the Test 24 Hours Later")
        .set_file_name(format!("positions-test-{stamp}Z.json"))
        .add_filter("Positions Test Results", &["json"]);
    if dir.is_dir() {
        d = d.set_directory(dir);
    }
    d
}

/// The test as the plain-text report core writes ([`text_report`]): the
/// watch and how it was read, the table, and in the 24 hour half the
/// full-wind test beside it. The lift angle is left out when
/// `lift_known` is false (the default, not set for the watch), and `take`
/// is the take's folder name, whose start is the report's Date. None for
/// a Complication Test, which has no text report.
pub fn report_text(
    test: &Test,
    about: &About,
    lift_known: bool,
    take: Option<&str>,
) -> Option<String> {
    let header = report_header(
        about,
        lift_known,
        take,
        Some((test.settle_s, test.measure_s)),
    );
    let readings = test.readings_so_far();
    match test.kind {
        Kind::Positions => {
            if let Some(t) = test.sphere_table() {
                let notes = test.sphere_notes(about.names);
                return Some(text_report::sphere(&header, &t, &notes));
            }
            let full = test.full.as_ref().map(|(f, h)| (kept_of(f), *h));
            let on = test.read_on_each();
            let earlier = full.as_ref().map(|f| earlier_of(f, &on));
            // The six's rows in core's order, as before; another list's
            // in the test's.
            let list = cores(test.order());
            let order = if test.order() == ORDER {
                session::Position::ALL.to_vec()
            } else {
                list.clone()
            };
            let figures = text_report::figures(readings);
            let header = text_report::Header {
                unread: about.unread_in_names(test.unread_lines()),
                ..header
            };
            Some(text_report::positions_listed(
                &header,
                &figures,
                earlier,
                (&order, &list),
                &test.noted(),
            ))
        }
        Kind::Poise => Some(text_report::poise(&header, readings)),
        Kind::Complication => None,
    }
}

/// A reopened take's table of `kind` as the plain-text report, as
/// [`report_text`] gives a test's (#1660). A take keeps no test of its
/// own, so the settling and measuring lines are left out, as `timegrapher
/// session` leaves them out for a take. None for a Complication Test.
pub fn kept_report_text(
    readings: &[Reading],
    kind: Kind,
    about: &About,
    lift_known: bool,
    take: Option<&str>,
) -> Option<String> {
    let header = report_header(about, lift_known, take, None);
    match kind {
        Kind::Positions => {
            let figures = text_report::figures(readings);
            let list = cores(&held_order(&figures));
            // The rows as `readings` has them, the table's own order: the
            // card's for This Take (#1705), the test's for one opened.
            let order: Vec<_> = figures.iter().map(|f| f.0).collect();
            Some(text_report::positions_listed(
                &header,
                &figures,
                None,
                (&order, &list),
                readings,
            ))
        }
        Kind::Poise => Some(text_report::poise(&header, readings)),
        Kind::Complication => None,
    }
}

/// The text report's heading: the pane's watch, its calibre, beat rate
/// and its lift angle, which is left out only when it is the default
/// (`lift_known` false) and the calibre's name already gives it, "Rolex
/// 3235 (53°)", so the report and the CSV always agree on it (Hugh on
/// #1705); the Date from `take`, the
/// take's folder name; the settling and measuring `lengths` when known.
fn report_header(
    about: &About,
    lift_known: bool,
    take: Option<&str>,
    lengths: Option<(f64, f64)>,
) -> text_report::Header {
    text_report::Header {
        watch: Some(about.watch.clone()),
        date: take.and_then(text_report::take_date),
        calibre: Some(about.calibre.clone()),
        bph: about.bph,
        lift_angle_deg: (lift_known || !calibre_carries_lift(about))
            .then_some(about.lift_angle_deg),
        settle_s: lengths.map(|l| l.0),
        measure_s: lengths.map(|l| l.1),
        names: about.names,
        unread: about.unread_in_names(Vec::new()),
    }
}

/// Whether the calibre's name gives the lift angle as the calibre table
/// names one, "Rolex 3235 (53°)".
fn calibre_carries_lift(about: &About) -> bool {
    about.calibre.contains(&format!(
        "({}°)",
        fixed_text(about.lift_angle_deg, AMPLITUDE)
    ))
}

/// When the test began in this computer's time, as a take's name starts
/// ([`timegrapher_core::library::TAKE_NAME_TIME`]): "2026-11-13 19.17".
pub fn began_name(test: &Test) -> String {
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(test.began_unix);
    chrono::DateTime::<chrono::Local>::from(at)
        .format(timegrapher_core::library::TAKE_NAME_TIME)
        .to_string()
}

/// The name a test's text report and its CSV are saved under, before the
/// extension: "Test Watch Positions Test 2026-11-13 19.17", the watch's
/// name as a file name allows (left out with no watch), the test, and `stamp`, when its take
/// began ([`timegrapher_core::library::TAKE_NAME_TIME`]). One rule for both
/// (Hugh on #2851).
pub fn save_name(kind: Kind, watch: &str, stamp: &str) -> String {
    // No watch, no name for it: "Positions Test 2026-12-02 17.26".
    let watch = watch.trim();
    let watch = if watch.is_empty() {
        String::new()
    } else {
        timegrapher_core::library::folder_name(watch)
    };
    [watch, kind.name().to_string(), stamp.to_string()]
        .iter()
        .filter(|s| !s.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
}

/// [`save_name`] with `ext`, "Test Watch Positions Test 2026-11-13
/// 19.17.txt", stamped with when its `take` says it began, so one test
/// keeps one name whenever it is saved (#3908); now where the take's name
/// doesn't say.
pub fn save_file_name(kind: Kind, watch: &str, take: Option<&str>, ext: &str) -> String {
    let began = take.and_then(timegrapher_core::library::named_start);
    let stamp = began.map_or_else(
        || {
            chrono::Local::now()
                .format(timegrapher_core::library::TAKE_NAME_TIME)
                .to_string()
        },
        |t| t.replace('T', " ").replace(':', "."),
    );
    format!("{}.{ext}", save_name(kind, watch, &stamp))
}

/// The dialog for saving a test's text report, starting in `dir`, named
/// by [`save_file_name`].
pub fn text_dialog(
    kind: Kind,
    watch: &str,
    take: Option<&str>,
    dir: &std::path::Path,
) -> rfd::FileDialog {
    let mut d = rfd::FileDialog::new()
        .set_title(format!("Save the {} as Text", kind.name()))
        .set_file_name(save_file_name(kind, watch, take, "txt"))
        .add_filter("Text", &["txt"]);
    if dir.is_dir() {
        d = d.set_directory(dir);
    }
    d
}

/// The dialog for saving the test as a CSV file, starting in `dir`, named
/// as its text report is ([`save_file_name`]) with `.csv`.
pub fn csv_dialog(
    kind: Kind,
    watch: &str,
    take: Option<&str>,
    dir: &std::path::Path,
) -> rfd::FileDialog {
    let mut d = rfd::FileDialog::new()
        .set_title(format!("Save the {} as CSV", kind.name()))
        .set_file_name(save_file_name(kind, watch, take, "csv"))
        .add_filter("CSV", &["csv"]);
    if dir.is_dir() {
        d = d.set_directory(dir);
    }
    d
}

#[cfg(test)]
#[path = "guided/full_wind_tests.rs"]
mod full_wind_tests;

#[cfg(test)]
#[path = "guided/wash_tests.rs"]
mod wash_tests;

#[cfg(test)]
#[path = "guided_mine_tests.rs"]
mod mine_tests;

#[cfg(test)]
#[path = "guided_tests.rs"]
pub(crate) mod tests;
