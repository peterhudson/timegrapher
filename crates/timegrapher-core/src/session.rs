//! Test sessions: one watch measured in several positions, and perhaps at
//! several states of wind, read together the way a multi-position
//! timegrapher (Witschi's SEQ mode) reads them.
//!
//! Each recording gives one [`Reading`]: rate, amplitude and beat error
//! after a settling time, plus any periodic change and the beat shape.
//! [`evaluate`] turns the readings into Witschi's characteristic values
//! (mean rate X, largest difference D, vertical minus horizontal DVH,
//! Di = 6H − CH, isochronism and Im, Ie) and into findings: conditions
//! detected in the sound, each with the figures that show it. The
//! positions and indices follow Witschi, *Testing Methods for Mechanical
//! Watches* (D40e, 18.11.2025). Nothing here judges the watch: tolerances and what a
//! figure means for the movement are for the person, or for the
//! watchmaker skill, to weigh.

use crate::amplitude::AmplitudeWindow;
use crate::beats::Beat;
use crate::breaks::Break;
use crate::clean::{counted, Cuts};
use crate::clock::ClockFit;
use crate::dsp::percentile;
use crate::dsp::{mean_of, median_of};
use crate::shape::{ShapeReport, SideReport};
use crate::stream::BeatLog;
use crate::timing::{self, WindowFit};
use crate::twostate::{self, TwoState};
use serde::{Deserialize, Serialize, Serializer};

/// A test position, named as Witschi names them: CH dial up, CB dial
/// down, and the vertical positions by the hour mark at the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Position {
    /// Dial up (DU).
    CH,
    /// Dial down (DD).
    CB,
    /// 9 o'clock up: crown down (CD, PD).
    H9,
    /// 6 o'clock up: crown left (CL, PL).
    H6,
    /// 3 o'clock up: crown up (CU, PU).
    H3,
    /// 12 o'clock up: crown right (CR, PR), as the watch is worn upright.
    H12,
    /// Half past one up (1H30): a 45° stop between 12H and 3H (#1473).
    H1h30,
    /// Half past four up (4H30), between 3H and 6H.
    H4h30,
    /// Half past seven up (7H30), between 6H and 9H.
    H7h30,
    /// Half past ten up (10H30), between 9H and 12H.
    H10h30,
    /// Angles typed for a stand, by the name the user gave them (#3062,
    /// step A1d2): a row of its own, never one of the named positions
    /// whatever its angles (no snapping), in no horizontal or vertical
    /// figure and no Dynamic Poise fit. Written "Wrist Out (tilt 30°,
    /// rotation 90°)" ([`crate::stop::typed`]).
    Typed(crate::stop::typed::Typed),
}

/// The hour at the top on each half hour, from 12H at 0° clockwise in
/// 15° steps: "12H", "12H30", "1H" … "11H30". The upright positions' codes
/// and [`crate::poise::hour_code`] both read it, so an hour is named once.
pub const HOUR_CODES: [&str; 24] = [
    "12H", "12H30", "1H", "1H30", "2H", "2H30", "3H", "3H30", "4H", "4H30", "5H", "5H30", "6H",
    "6H30", "7H", "7H30", "8H", "8H30", "9H", "9H30", "10H", "10H30", "11H", "11H30",
];

const ALIASES: [(Position, &[&str]); 10] = [
    (Position::CH, &["ch", "du", "dialup", "faceup", "fu"]),
    (Position::CB, &["cb", "dd", "dialdown", "facedown", "fd"]),
    (
        Position::H9,
        &["9h", "cd", "pd", "crowndown", "pendantdown", "stemdown"],
    ),
    (
        Position::H6,
        &["6h", "cl", "pl", "crownleft", "pendantleft", "stemleft"],
    ),
    (
        Position::H3,
        &["3h", "cu", "pu", "crownup", "pendantup", "stemup"],
    ),
    (
        Position::H12,
        &["12h", "cr", "pr", "crownright", "pendantright", "stemright"],
    ),
    (Position::H1h30, &["1h30", "130up"]),
    (Position::H4h30, &["4h30", "430up"]),
    (Position::H7h30, &["7h30", "730up"]),
    (Position::H10h30, &["10h30", "1030up"]),
];

impl Position {
    /// In the order Witschi lists them.
    pub const ALL: [Position; 6] = [
        Position::CH,
        Position::CB,
        Position::H9,
        Position::H6,
        Position::H3,
        Position::H12,
    ];

    /// The eight upright stops, 45° apart, round the dial from 9H at the
    /// top: 9H, 7H30, 6H … 10H30. The order a table, a report and a CSV
    /// list them in; a Dynamic Poise test runs them in
    /// [`Position::POISE_RUN`].
    pub const UPRIGHT: [Position; 8] = [
        Position::H9,
        Position::H7h30,
        Position::H6,
        Position::H4h30,
        Position::H3,
        Position::H1h30,
        Position::H12,
        Position::H10h30,
    ];

    /// The eight upright stops in the order a Dynamic Poise test runs
    /// them, by hand and on a stand: half way round, then 45° clockwise as
    /// seen from the front, and so on (#4359). Going round in turn, a rate
    /// that wanders slowly over the test has the shape of a once-round
    /// wave, and a balanced watch reads a heavy spot; with opposite
    /// stops one straight after the other, the two cancel.
    pub const POISE_RUN: [Position; 8] = [
        Position::H9,
        Position::H3,
        Position::H1h30,
        Position::H7h30,
        Position::H6,
        Position::H12,
        Position::H10h30,
        Position::H4h30,
    ];

    /// The four 45° stops, in hour order.
    pub const HALF_HOURS: [Position; 4] = [
        Position::H1h30,
        Position::H4h30,
        Position::H7h30,
        Position::H10h30,
    ];

    /// All ten: [`Position::ALL`], then the four 45° stops.
    pub const TEN: [Position; 10] = [
        Position::CH,
        Position::CB,
        Position::H9,
        Position::H6,
        Position::H3,
        Position::H12,
        Position::H1h30,
        Position::H4h30,
        Position::H7h30,
        Position::H10h30,
    ];

    /// The angle of the hour at the top, degrees clockwise from 12H; none
    /// lying flat.
    pub fn top_deg(self) -> Option<f64> {
        let half_hours = match self {
            Position::CH | Position::CB | Position::Typed(_) => return None,
            Position::H12 => 0,
            Position::H1h30 => 3,
            Position::H3 => 6,
            Position::H4h30 => 9,
            Position::H6 => 12,
            Position::H7h30 => 15,
            Position::H9 => 18,
            Position::H10h30 => 21,
        };
        Some(15.0 * f64::from(half_hours))
    }

    /// Whether this is one of the four 45° stops.
    pub fn is_half_hour(self) -> bool {
        Position::HALF_HOURS.contains(&self)
    }

    /// Whether only a Dynamic Poise test reads this stop: an upright stop
    /// outside the six of the Positions Test, a 45° stop. A take holding
    /// one is reported as a poise test.
    pub fn is_poise_only(self) -> bool {
        self.is_half_hour()
    }

    /// Witschi's code: CH and CB lying, and the hour at the top standing,
    /// from [`HOUR_CODES`].
    pub fn code(self) -> &'static str {
        match self {
            Position::CH => "CH",
            Position::CB => "CB",
            Position::Typed(t) => t.code(),
            p => p
                .top_deg()
                .map_or("", |deg| HOUR_CODES[(deg / 15.0) as usize]),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Position::CH => "dial up",
            Position::CB => "dial down",
            Position::H9 => "crown down",
            Position::H6 => "crown left",
            Position::H3 => "crown up",
            Position::H12 => "crown right",
            Position::H1h30 => "1:30 up",
            Position::H4h30 => "4:30 up",
            Position::H7h30 => "7:30 up",
            Position::H10h30 => "10:30 up",
            Position::Typed(t) => t.name(),
        }
    }

    /// The name in words, in Title Case as the app shows it.
    pub fn name(self) -> &'static str {
        match self {
            Position::CH => "Dial Up",
            Position::CB => "Dial Down",
            Position::H9 => "Crown Down",
            Position::H6 => "Crown Left",
            Position::H3 => "Crown Up",
            Position::H12 => "Crown Right",
            Position::H1h30 => "1:30 Up",
            Position::H4h30 => "4:30 Up",
            Position::H7h30 => "7:30 Up",
            Position::H10h30 => "10:30 Up",
            Position::Typed(t) => t.name(),
        }
    }

    /// The name with Witschi's code, e.g. "Crown Up (3H)": the crown sits
    /// at 3 o'clock, so crown up is 3H, crown left 6H, crown down 9H and
    /// crown right 12H.
    pub fn label(self) -> String {
        if let Position::Typed(t) = self {
            return t.name().to_string();
        }
        format!("{} ({})", self.name(), self.code())
    }

    /// The name as the app and the text report show it: "Crown Up (CU,
    /// 3H)", the common code with Witschi's beside it, or "Dial Up (DU)"
    /// where Witschi's is a letter code, or "1:30 Up (1H30)" where the two
    /// are one. JSON keeps [`Position::label`].
    pub fn display_label(self) -> String {
        if let Position::Typed(t) = self {
            return t.name().to_string();
        }
        if self.common() != self.code() && self.code().starts_with(|c: char| c.is_ascii_digit()) {
            format!("{} ({}, {})", self.name(), self.common(), self.code())
        } else {
            format!("{} ({})", self.name(), self.common())
        }
    }

    /// The short name most hobby timegraphers use; the 45° stops have
    /// none but their hour code.
    pub fn common(self) -> &'static str {
        match self {
            Position::CH => "DU",
            Position::CB => "DD",
            Position::H9 => "CD",
            Position::H6 => "CL",
            Position::H3 => "CU",
            Position::H12 => "CR",
            Position::Typed(t) => t.name(),
            p => p.code(),
        }
    }

    /// The code the app writes a position by in its files (session.toml,
    /// its results): [`Position::common`], "DU", "1H30"; typed angles'
    /// written form, "Wrist Out (tilt 30°, rotation 90°)", which reads
    /// back to the same stop ([`Position::parse`]).
    pub fn file_code(self) -> &'static str {
        match self {
            Position::Typed(t) => t.code(),
            p => p.common(),
        }
    }

    /// Upright: a crown position or any upright stop. Typed angles are
    /// neither this nor [`Position::is_horizontal`].
    pub fn is_vertical(self) -> bool {
        !matches!(self, Position::CH | Position::CB | Position::Typed(_))
    }

    /// Lying flat: dial up or dial down.
    pub fn is_horizontal(self) -> bool {
        matches!(self, Position::CH | Position::CB)
    }

    /// Whether this is typed angles ([`Position::Typed`]), not a position
    /// the app names.
    pub fn is_typed(self) -> bool {
        matches!(self, Position::Typed(_))
    }

    /// The position, where it is one the app names: none for typed angles.
    pub fn named(self) -> Option<Position> {
        (!self.is_typed()).then_some(self)
    }

    /// Any of Witschi's names, the common ones (DU, DD, CU, CD, CL, CR),
    /// the pendant ones (PU, PD, PL, PR), the hour down ones (9 Down, 7:30 Down)
    /// or the words ("crown left", "9 down", "3 up"),
    /// ignoring case, spaces, hyphens and underscores.
    pub fn parse(s: &str) -> Option<Position> {
        if let Some(t) = crate::stop::typed::Typed::parse(s) {
            return Some(Position::Typed(t));
        }
        let k: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        ALIASES
            .iter()
            .find(|(_, names)| names.contains(&k.as_str()))
            .map(|(p, _)| *p)
            .or_else(|| crate::position_names::parse_hour(&k))
    }

    /// The same names as [`Position::accepted_names`], one by one, for a
    /// list a caller picks from (the MCP `record_position` choices).
    pub fn names() -> Vec<&'static str> {
        let (mut common, witschi) = Position::name_groups();
        common.extend(witschi);
        common
    }

    fn name_groups() -> (Vec<&'static str>, Vec<&'static str>) {
        let common = Position::TEN.iter().map(|p| p.common()).collect();
        let witschi = Position::witschi_only().map(|p| p.code()).collect();
        (common, witschi)
    }

    /// The positions whose Witschi code differs from the common one.
    fn witschi_only() -> impl Iterator<Item = Position> {
        Position::TEN.into_iter().filter(|p| p.code() != p.common())
    }

    /// The names every surface lists as accepted, from [`Position::TEN`]:
    /// the common ones first, then Witschi's where they differ, each with
    /// the common one it means, so CH is not read as "crown high" (#2096):
    /// "DU, DD, CD, CL, CU, CR, 1H30, 4H30, 7H30 or 10H30 (or Witschi's
    /// CH = DU, CB = DD, 9H = CD, 6H = CL, 3H = CU, 12H = CR)".
    /// [`Position::parse`] takes these and more (#1492).
    pub fn accepted_names() -> String {
        let (common, _) = Position::name_groups();
        let common = match common.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
            Some((last, _)) => (*last).to_string(),
            None => String::new(),
        };
        let witschi: Vec<String> = Position::witschi_only()
            .map(|p| format!("{} = {}", p.code(), p.common()))
            .collect();
        format!("{common} (or Witschi's {})", witschi.join(", "))
    }

    /// The position named in a file name such as `ym42_DU_48000-01.flac`.
    /// The letter names match in any case; 3H, 6H, 9H, 12H and the 45°
    /// stops (1H30 …) only in capitals, so that a duration like `2h` or
    /// `12h` is not read as one.
    pub fn from_file_name(name: &str) -> Option<Position> {
        let tokens: Vec<&str> = name
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|t| !t.is_empty())
            .collect();
        let letters = tokens.iter().find_map(|t| {
            if t.chars().all(|c| c.is_ascii_alphabetic()) {
                Position::parse(t)
            } else {
                None
            }
        });
        letters.or_else(|| {
            tokens.iter().find_map(|t| {
                Position::TEN
                    .into_iter()
                    .filter(|p| p.is_vertical())
                    .find(|p| p.code() == *t)
            })
        })
    }
}

impl std::fmt::Display for Position {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl Serialize for Position {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.code())
    }
}

/// A reading from the watch's own timegrapher (or anyone else's), to set
/// beside this one.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    #[serde(alias = "rate")]
    pub rate_s_per_day: Option<f64>,
    #[serde(alias = "amplitude")]
    pub amplitude_deg: Option<f64>,
    #[serde(alias = "beat_error")]
    pub beat_error_ms: Option<f64>,
    /// Where the numbers came from, e.g. "No. 1900, lift 52°".
    pub source: Option<String>,
    /// The clock the reference's rate was read on; left out, not recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock: Option<ReferenceClock>,
}

/// The clock a [`Reference`]'s rate was read on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceClock {
    /// The reference instrument's own time base (a bench timegrapher's
    /// crystal): set beside a clock-corrected reading.
    Own,
    /// This sound card's clock (another program reading the same
    /// recording): set beside an uncorrected reading.
    SoundCard,
}

impl Reference {
    /// Whether the reference's rate is on the same clock as a reading's:
    /// `own` beside a clock-corrected reading, `sound_card` beside an
    /// uncorrected one. A reference with no `clock` is taken as matching an
    /// uncorrected reading, as the report has always set them side by side.
    pub fn same_clock_as(&self, calibrated: bool) -> bool {
        match self.clock {
            Some(ReferenceClock::Own) => calibrated,
            Some(ReferenceClock::SoundCard) | None => !calibrated,
        }
    }
}

/// When a stretch's figures are of, true seconds from the start of the
/// recording: each at the time of what it is read from, so a break or a mask
/// inside the stretch counts (Norm 262 on #4391 and #4408). The stretch's
/// middle where nothing was read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadAt {
    /// The rate and the drop's beat error: the mean of the good beats the
    /// fit reads.
    pub fit_s: f64,
    /// The amplitude: the median middle of the windows that gave one.
    pub amplitude_s: f64,
    /// The unlock's beat error: the same, of the windows that gave one.
    pub unlock_s: f64,
}

/// Rate, amplitude and beat error over the measured part of a recording.
#[derive(Debug, Clone, Serialize)]
pub struct Measurement {
    /// The recordings of its take it was read in, by file
    /// ([`crate::take::recording_of`]); empty for a take that is one, or
    /// one read live. Not written out.
    #[serde(skip)]
    pub recordings: Vec<std::path::PathBuf>,
    /// The measured stretch, seconds from the start of the recording on
    /// the sound card's clock.
    pub start_s: f64,
    pub end_s: f64,
    /// When its figures are of ([`ReadAt`]). Not written out.
    #[serde(skip)]
    pub read_at: ReadAt,
    /// Pauses and resumes within the stretch; rate and beat error are
    /// fitted on each side of them apart.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<Break>,
    /// Seconds within the stretch masked out of the readings by hand.
    #[serde(skip_serializing_if = "is_zero")]
    pub masked_s: f64,
    pub beats: usize,
    /// The beats the rate and beat error are fitted to: `beats` but for
    /// those in a piece under [`timing::MIN_PIECE_S`] between cuts, which
    /// the fit leaves out (#2075). Not written out.
    #[serde(skip)]
    pub beats_fitted: usize,
    /// The other beat rates heard inside the stretch, each with the
    /// seconds of it they were heard for, less what is masked: left out of
    /// its readings ([`crate::other_rate`], Norm 263 on #3758). Not
    /// written out.
    #[serde(skip)]
    pub other_rates_s: Vec<(u32, f64)>,
    /// Share of the expected beats found with a clean match, 0..1.
    pub clean_fraction: f64,
    /// Whether rate is corrected for the sound card's clock.
    pub calibrated: bool,
    /// The steady error the take's clock corrects, ppm, and where the
    /// clock came from in words, as [`crate::take::OpenedEntry`] gives
    /// them: set for a reading of a take opened by
    /// [`crate::take::measure_entry`], none otherwise (#714).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_ppm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock_source: Option<String>,
    pub rate_s_per_day: Option<f64>,
    /// Signed beat error from the drop (the fitted beat times), ms (even
    /// beats late is positive).
    pub beat_error_ms: Option<f64>,
    /// Signed beat error from the unlock, the figure checked against tg's
    /// beat error in regress (median of the amplitude windows), ms.
    pub beat_error_unlock_ms: Option<f64>,
    /// Source of the selected beat error, absent when neither event was read.
    pub beat_error_source: Option<BeatErrorSource>,
    pub amplitude_deg: Option<f64>,
    pub amplitude_even_deg: Option<f64>,
    pub amplitude_odd_deg: Option<f64>,
    /// Median beat-to-beat timing scatter in 10 s windows, microseconds.
    pub jitter_us: Option<f64>,
    /// Whether a regular beat was found (see [`crate::measure::watch_heard`]).
    /// When false, as on an empty stand, rate, amplitude and beat error
    /// would describe noise, and they are left out; the findings state
    /// [`no_regular_beat`].
    pub watch_heard: bool,
    /// Median of the rate in 10 s windows, s/d. For a watch whose rate
    /// wanders with dips, this sits above `rate_s_per_day` (the fit over
    /// every beat, what the hands keep), as tg's median sits above its
    /// mean; the report headlines the fit and shows this beside it.
    pub rate_window_median_s_per_day: Option<f64>,
    /// Rate in 10 s windows, 5th and 95th percentile, s/d.
    pub rate_p05: Option<f64>,
    pub rate_p95: Option<f64>,
    /// Amplitude in its windows, 5th and 95th percentile, deg.
    pub amplitude_p05: Option<f64>,
    pub amplitude_p95: Option<f64>,
    /// Amplitude windows (2 s) in the measured stretch, and the share of
    /// them that found the unlock on both sides. Amplitude and the beat
    /// error from the unlock rest on those windows.
    pub amplitude_windows: usize,
    pub unlock_coverage: Option<f64>,
    /// Per-figure nominal and measured windows within kept time.
    pub coverage: crate::confidence::FigureCoverage,
    /// Whether amplitude (from the 2 s windows) and rate (from 10 s
    /// readings) sit at two levels the watch switches between. Not looked
    /// for in a table's rows ([`take_tables`]) or a Power Reserve hour.
    pub amplitude_states: TwoState,
    pub rate_states: TwoState,
    /// Beats in the measured stretch with a clipped sample within their
    /// template window, and their share of the beats. Clipping flattens
    /// the loudest part of a tick, which can move amplitude and beat error.
    pub clipped_beats: usize,
    pub clipped_fraction: f64,
    /// A ± and a grade for rate, amplitude and beat error, judged as
    /// `analyze` judges them (see [`crate::measure`]); `None` when no
    /// watch is heard.
    pub confidence: Option<crate::confidence::Confidence>,
    /// What limits how far the readings can be trusted.
    pub caveats: Vec<crate::measure::Caveat>,
    /// Whether the verdict still waits ([`crate::measure::verdict_heard`]):
    /// no watch is heard yet, however `watch_heard` reads (#2333).
    #[serde(skip)]
    pub awaiting: bool,
    /// On Auto, whether the log's beat rate was only guessed
    /// ([`BeatLog::rate_guessed`], Norm on #2548).
    #[serde(skip)]
    pub rate_guessed: bool,
}

impl Measurement {
    /// Whether a watch is heard: the verdict says so and no longer waits
    /// ([`Self::awaiting`]), as [`crate::analysis::Summary::heard_as_watch`].
    pub fn heard_as_watch(&self) -> bool {
        self.watch_heard && !self.awaiting
    }

    /// Whether a watch is heard with no run of its beats to fit: beats in
    /// the stretch, but none of [`timing::MIN_PIECE_S`] between its masks
    /// and breaks, so no rate. A reading shown on its own gives no other
    /// figure then (Norm 262 on #3698); one read among others, as a
    /// Cycle's visit or a Power Reserve hour, keeps its amplitude.
    pub fn no_run(&self) -> bool {
        self.watch_heard && self.beats > 0 && self.beats_fitted == 0
    }

    /// The beat rate heard over this measurement where it is read against
    /// `bph` (#2223): from its rate, on its clock, and the rate's ±. None
    /// when no rate is read.
    pub fn measured(&self, bph: u32) -> Option<crate::timing::MeasuredRate> {
        if let Some(o) = crate::measure::off_standard(&self.caveats) {
            return Some(o.measured());
        }
        let se = self.confidence.as_ref().and_then(|c| c.rate.se);
        crate::timing::MeasuredRate::of(bph, self.rate_s_per_day, se)
    }

    /// A reading in a lock judged off every standard rate on Auto
    /// ([`crate::timing::OffStandard::of`]), as
    /// [`crate::analysis::Summary::read_off_standard`] reads it: the rate
    /// readings, their ± and the rate's states are left out, and the
    /// caveat `off_standard_rate` gives the beat rate heard, read against
    /// `bph`. The caller judges the lock; this never does.
    pub fn read_off_standard(&mut self, bph: u32) {
        let se = self.confidence.as_ref().and_then(|c| c.rate.se);
        let Some(o) = crate::timing::OffStandard::reading(bph, self.rate_s_per_day, se) else {
            return;
        };
        self.withhold_rate();
        crate::measure::off_standard_withheld(o, self.confidence.as_mut(), &mut self.caveats);
    }

    /// Give no rate, and nothing read from its windows.
    fn withhold_rate(&mut self) {
        self.rate_s_per_day = None;
        self.rate_window_median_s_per_day = None;
        (self.rate_p05, self.rate_p95) = (None, None);
        self.rate_states = twostate::find(&[], &twostate::Params::default());
        if let Some(c) = self.confidence.as_mut() {
            c.rate.se = None;
        }
    }

    /// This reading of `log`'s beats, judged as every reading of a take's
    /// beats is judged (#2253, #2327): on Auto (`bph_set` none), where
    /// the log's lock is off every standard rate
    /// ([`crate::analysis::lock_off_standard`]), read off at the log's
    /// rate ([`Self::read_off_standard`]). The one judge-and-read for a
    /// saved take's reading, the app's whole take and its Positions Test
    /// rows.
    ///
    /// Then, on Auto, a reading whose own rate read at the log's
    /// rate puts its beats within reach of another standard rate
    /// ([`crate::timing::OffStandard::nearest_in_reach`]) was heard at
    /// that rate, not the log's: its beats were found by a lock at it, as
    /// a guided test's position measured while listening heard another
    /// watch (#2448). It gives no readings
    /// ([`Self::heard_at_another_rate`]).
    ///
    /// At a rate set, the reading says where the set rate disagrees with
    /// the beat rate heard ([`crate::set_rate::disagrees_with`], #2338): a log
    /// keeps no guess, so only where the lock's rate
    /// ([`crate::analysis::lock_rate_of`]) is out of reach of the rate
    /// set, naming the beat rate heard over this reading
    /// ([`crate::set_rate::disagrees_with`]).
    pub fn judge_lock(&mut self, bph_set: Option<u32>, log: &BeatLog) {
        self.judge_lock_at(bph_set, log, crate::analysis::lock_rate_of(log));
    }

    /// [`Self::judge_lock`] with the lock's rate read already: finding it
    /// goes through every beat of the take, so whoever reads several
    /// stretches of one log reads it once (#3572).
    pub fn judge_lock_at(&mut self, bph_set: Option<u32>, log: &BeatLog, lock_rate: Option<f64>) {
        if crate::timing::OffStandard::of(bph_set, log.bph, lock_rate).is_some() {
            self.read_off_standard(log.bph);
        }
        let no_watch = crate::measure::no_watch_reason_in(&self.caveats);
        let heard = crate::set_rate::disagrees_with(
            bph_set,
            (
                crate::set_rate::judged(self.watch_heard, no_watch),
                self.awaiting,
            ),
            no_watch != Some(crate::measure::NoWatchReason::SkipsPlaces)
                && crate::measure::skipped_places::holds_every_beat(
                    &log.beats[stretch_beats(&log.beats, self.start_s, self.end_s)],
                    self.start_s,
                    log.bph,
                ),
            None,
            lock_rate,
            self.measured(log.bph).map(|m| m.bph),
        );
        if let Some(heard) = heard {
            crate::measure::add(
                &mut self.caveats,
                crate::measure::Caveat::SetRateDisagrees { heard },
            );
        }
        let other = self
            .rate_s_per_day
            .filter(|_| self.watch_heard && bph_set.is_none())
            .and_then(|r| crate::timing::OffStandard::nearest_in_reach(log.bph, r))
            .filter(|&n| n != log.bph);
        if let Some(heard) = other {
            self.heard_at_another_rate(heard);
        }
    }

    /// The stretch was heard at `heard`, another beat rate than the one
    /// it is read at (Norm on #2448): a test reads one watch at one rate,
    /// so no watch is heard at the test's rate and no readings are given,
    /// as where no regular beat is found; the caveat
    /// [`crate::measure::Caveat::OtherRateHeard`] names the rate heard.
    /// What says what was heard (`beats`, `jitter_us`, the clock and the
    /// cuts) stays. The caller finds the rate; this never does.
    pub fn heard_at_another_rate(&mut self, heard: u32) {
        self.no_figures_of_another_rate();
        let (from_s, to_s) = (self.start_s, self.end_s);
        crate::measure::add(
            &mut self.caveats,
            crate::measure::Caveat::OtherRateHeard {
                heard,
                from_s,
                to_s,
            },
        );
    }

    /// The other watches of its take in this reading, `others`, named; one
    /// that hears no watch at the take's rate gives no figures (Norm on
    /// #3450).
    fn name_other_rates(&mut self, others: &[(crate::other_rate::OtherRate, f64)]) {
        let read = self.heard_as_watch() && self.beats_fitted > 0;
        if !others.is_empty() && !read {
            self.no_figures_of_another_rate();
            self.awaiting = false;
        }
        for &(o, held_s) in others {
            crate::measure::add(&mut self.caveats, o.into());
            match self.other_rates_s.iter_mut().find(|r| r.0 == o.bph) {
                Some(r) => r.1 += held_s,
                None => self.other_rates_s.push((o.bph, held_s)),
            }
        }
    }

    /// No figures, as where no regular beat is found, for beats heard at
    /// another rate than the one read at: no "no regular beat" either.
    fn no_figures_of_another_rate(&mut self) {
        use crate::measure::Caveat;
        self.watch_heard = false;
        self.rate_s_per_day = None;
        self.rate_window_median_s_per_day = None;
        (self.rate_p05, self.rate_p95) = (None, None);
        self.beat_error_ms = None;
        self.beat_error_unlock_ms = None;
        self.beat_error_source = None;
        self.amplitude_deg = None;
        self.amplitude_even_deg = None;
        self.amplitude_odd_deg = None;
        (self.amplitude_p05, self.amplitude_p95) = (None, None);
        self.unlock_coverage = None;
        self.rate_states = twostate::find(&[], &twostate::Params::default());
        self.amplitude_states = twostate::find(&[], &twostate::Params::default());
        self.confidence = None;
        // Caveats on figures no longer given go with them.
        self.caveats
            .retain(|c| c.scopes() == [crate::measure::Scope::Take]);
        self.caveats
            .retain(|c| !matches!(c, Caveat::NoWatch { .. }));
    }

    /// The lift angle was a default, not the calibre's: the caveat is
    /// named, as `analyze` names it. [`measure`] takes the lift angle as
    /// known.
    pub fn lift_unknown(&mut self) {
        crate::measure::add(&mut self.caveats, crate::measure::Caveat::LiftUnknown);
    }

    /// The take's breaks are not all its own list's ([`crate::breaks::Unlisted`]):
    /// the caveat is named.
    pub fn breaks_unlisted(&mut self, why: crate::breaks::Unlisted) {
        crate::measure::add(
            &mut self.caveats,
            crate::measure::Caveat::BreaksUnlisted { why },
        );
    }

    /// What a take's reading names beside its figures, as every reader of
    /// the take names it: its lift, when that is not known
    /// ([`Self::lift_unknown`]), and why its breaks are not all its own
    /// list's, when they are not ([`Self::breaks_unlisted`]).
    pub fn take_doubts(&mut self, lift_known: bool, unlisted: Option<crate::breaks::Unlisted>) {
        if !lift_known {
            self.lift_unknown();
        }
        if let Some(why) = unlisted {
            self.breaks_unlisted(why);
        }
    }

    /// The beat error the report shows ([`beat_error_size`]). Unsigned, ms.
    pub fn beat_error(&self) -> Option<f64> {
        beat_error_size(self.beat_error_unlock_ms, self.beat_error_ms)
    }

    /// That beat error with its sign ([`beat_error_signed`]), ms.
    pub fn beat_error_signed(&self) -> Option<f64> {
        beat_error_signed(self.beat_error_unlock_ms, self.beat_error_ms)
    }

    /// Its masked caveat says `by_hand_s` seconds, or is left out for none,
    /// whatever else was left out as a mask is.
    fn say_masked(&mut self, by_hand_s: f64) {
        self.caveats
            .retain(|c| !matches!(c, crate::measure::Caveat::Masked { .. }));
        if by_hand_s > 0.0 {
            let c = crate::measure::Caveat::Masked { seconds: by_hand_s };
            crate::measure::add(&mut self.caveats, c);
        }
    }

    /// The seconds measured: the stretch read, less what was masked out.
    pub fn measured_s(&self) -> f64 {
        self.end_s - self.start_s - self.masked_s
    }
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Masked stretches as given, cleaned for use: finite, start before end,
/// sorted, and overlapping ones joined.
pub fn masked_spans(spans: &[[f64; 2]]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = spans
        .iter()
        .filter(|s| s[0].is_finite() && s[1].is_finite() && s[1] > s[0])
        .map(|s| (s[0], s[1]))
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(v.len());
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Whether `t` falls in one of the (cleaned) masked stretches.
pub fn in_mask(masked: &[(f64, f64)], t: f64) -> bool {
    masked.iter().any(|&(a, b)| t >= a && t <= b)
}

/// Seconds of the masked stretches that fall between `from_s` and `to_s`.
pub fn masked_within(masked: &[(f64, f64)], from_s: f64, to_s: f64) -> f64 {
    masked
        .iter()
        .map(|&(a, b)| (b.min(to_s) - a.max(from_s)).max(0.0))
        .sum()
}

/// Seconds of sound from the first to the last of `beats` outside the
/// masks, less what is masked between them. On audio time, as the masks
/// are, so a break's gap is never in it (#3550).
fn heard_span_s(beats: &[Beat], masked: &[(f64, f64)]) -> f64 {
    let mut heard = beats
        .iter()
        .map(|b| b.time)
        .filter(|&t| !in_mask(masked, t));
    let Some(first) = heard.next() else {
        return 0.0;
    };
    let last = heard.next_back().unwrap_or(first);
    last - first - masked_within(masked, first, last)
}

/// Leave the masked stretches out of a beat log: their beats, the
/// amplitude windows that reach into them, their clipped beats, and what
/// was answered of their sound ([`crate::sound_answers`]).
pub fn mask_log(log: &mut BeatLog, masked: &[(f64, f64)]) {
    if masked.is_empty() {
        return;
    }
    log.beats.retain(|b| !in_mask(masked, b.time));
    log.amplitude_windows.retain(|w| !window_in_mask(masked, w));
    log.clipped_beats.retain(|&t| !in_mask(masked, t));
    for &(a, b) in masked {
        crate::sound_answers::forget(&mut log.sound_answers, a, b);
    }
}

/// Whether the amplitude window `w` reaches into one of the masked
/// stretches, as [`mask_log`] leaves such a window out.
pub fn window_in_mask(masked: &[(f64, f64)], w: &AmplitudeWindow) -> bool {
    masked.iter().any(|&(a, b)| w.start_s < b && w.end_s > a)
}

/// The stretches masked by hand, `masked`, with the `holes` (a take's
/// settlings) left out as a mask is:
/// together, cleaned ([`masked_spans`]). What a reading over a whole take
/// culls, so none falls in a settling (#1233).
pub fn with_holes(masked: &[(f64, f64)], holes: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let pairs: Vec<[f64; 2]> = masked.iter().chain(holes).map(|&(a, b)| [a, b]).collect();
    masked_spans(&pairs)
}

/// Leave the holes `holes` out of a log read in stretches, as a mask is:
/// their beats and the windows reaching into them out of `log`
/// ([`mask_log`]), the holes added to `masked` (the stretches masked by
/// hand), and every stretch left out cut at both ends among `breaks`
/// ([`crate::clean::mask_breaks`]), so no reading spans one. What
/// `series` and `long` do with a take's holes and masks, and the app's
/// Distributions and Steadiness panes with a position's (#1156).
pub fn leave_out(
    log: &mut BeatLog,
    breaks: &mut Vec<crate::breaks::Break>,
    masked: &mut Vec<(f64, f64)>,
    holes: &[(f64, f64)],
) {
    if !holes.is_empty() {
        mask_log(log, holes);
        *masked = with_holes(masked, holes);
    }
    breaks.extend(crate::clean::mask_breaks(masked));
    breaks.sort_by(|a, b| a.audio_s.total_cmp(&b.audio_s));
}

#[path = "session_windows.rs"]
mod session_windows;
pub(crate) use session_windows::window_span_in;
pub use session_windows::{
    nearest_windows, noise_enough, rate_noise_enough, read_within, stop_window_in, stretch_beats,
    stretch_windows, window_in, AMPLITUDE_FIRST_REACH_S, BORROW_LOOK_S, RATE_FIRST_REACH_S,
};

/// What a stretch's amplitude windows ([`stretch_windows`]) read.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WindowFigures {
    pub amplitude_deg: Option<f64>,
    pub amplitude_even_deg: Option<f64>,
    pub amplitude_odd_deg: Option<f64>,
    /// Signed, as [`timing::median_signed`] gives it.
    pub beat_error_unlock_ms: Option<f64>,
    /// The unlock beat errors disagree in sign more than their spread
    /// allows, so no unlock beat error is given ([`unlock_inconsistent`],
    /// #1439).
    pub unlock_inconsistent: bool,
    /// Too few windows give an unlock beat error, and more than half of those
    /// that found both sides' edges, kept or culled, were withheld because
    /// their two sides disagree ([`AmplitudeWindow::sides_disagree`],
    /// Norm's ruling on #2486): the majority names the cause.
    pub sides_disagree: bool,
}

/// [`WindowFigures`] of `wins`: the medians of their amplitude, Tick's and
/// Tock's, and of their unlock beat error, taken as sizes where `turned`
/// ([`timing::sign_turns`] over the stretch's beats). No unlock beat error
/// where its windows disagree in sign more than their spread allows
/// ([`unlock_inconsistent`], #1439): the drop's is used.
pub fn window_figures(wins: &[&AmplitudeWindow], turned: bool) -> WindowFigures {
    let inconsistent = unlock_inconsistent(wins, turned);
    WindowFigures {
        amplitude_deg: median_of(wins.iter().filter_map(|w| w.mean())),
        amplitude_even_deg: median_of(wins.iter().filter_map(|w| w.even_deg)),
        amplitude_odd_deg: median_of(wins.iter().filter_map(|w| w.odd_deg)),
        beat_error_unlock_ms: (!inconsistent)
            .then(|| {
                timing::median_signed(wins.iter().filter_map(|w| w.beat_error_unlock_ms), turned)
            })
            .flatten(),
        unlock_inconsistent: inconsistent,
        sides_disagree: sides_disagree_most(wins)
            && wins.iter().all(|w| w.beat_error_unlock_ms.is_none()),
    }
}

/// Whether more than half of the windows of `wins` that found both sides'
/// edges were withheld for their sides ([`WindowFigures::sides_disagree`]), on their times or on the
/// sounds they read ([`AmplitudeWindow::side_misread`]).
fn sides_disagree_most(wins: &[&AmplitudeWindow]) -> bool {
    let count = |f: fn(&AmplitudeWindow) -> bool| wins.iter().filter(|w| f(w)).count();
    let misread = count(AmplitudeWindow::side_misread);
    let found = count(AmplitudeWindow::found_both) + misread;
    let withheld = count(AmplitudeWindow::sides_disagree) + misread;
    2 * withheld > found
}

/// Whether the unlock beat errors of `wins`, as the figure takes them
/// (sizes where `turned`), disagree in sign more than their spread allows
/// ([`crate::confidence::unlock_inconsistent`], #1439).
pub fn unlock_inconsistent(wins: &[&AmplitudeWindow], turned: bool) -> bool {
    let v: Vec<f64> = wins
        .iter()
        .filter_map(|w| w.beat_error_unlock_ms)
        .map(|x| if turned { x.abs() } else { x })
        .collect();
    crate::confidence::unlock_inconsistent(&v)
}

/// The 2 s cells, laid from the sound's start to `duration_s` as the
/// measured windows are, that a stretch from `from_s` to `to_s` takes in
/// by the rule its windows are taken in by ([`stretch_windows`]): middle
/// inside, half-open, on the sound's own clock, and clear of every hole.
/// With nothing culled, every one holds a window. The nominal count each
/// window figure's coverage is read against; counted on true time, a
/// window on the stretch's edge was used but not possible (#3938).
pub fn window_cells(holes: &Cuts, duration_s: f64, part: f64, from_s: f64, to_s: f64) -> usize {
    // From the last cell that may start before the stretch: a trend asks
    // for thousands of short stretches of a long take.
    crate::clean::nominal_windows((from_s - part).max(0.0), duration_s, part, part)
        .filter(|&(a, b)| window_span_in(a, b, from_s, to_s))
        .filter(|&(a, b)| holes.clear(holes.true_time(a), holes.true_time(b)))
        .count()
}

/// `figures` with each one withheld that too few of the stretch's
/// windows `wins` give, against its `cells` nominal windows
/// ([`crate::confidence::too_few_windows`], #1429).
pub fn floor_figures(
    figures: WindowFigures,
    wins: &[&AmplitudeWindow],
    cells: usize,
) -> WindowFigures {
    let keep = |v: Option<f64>, f: fn(&AmplitudeWindow) -> bool| {
        v.filter(|_| {
            !crate::confidence::too_few_windows(wins.iter().filter(|w| f(w)).count(), cells)
        })
    };
    let beat_error_unlock_ms = keep(figures.beat_error_unlock_ms, |w| {
        w.beat_error_unlock_ms.is_some()
    });
    WindowFigures {
        amplitude_deg: keep(figures.amplitude_deg, |w| w.mean().is_some()),
        amplitude_even_deg: keep(figures.amplitude_even_deg, |w| w.even_deg.is_some()),
        amplitude_odd_deg: keep(figures.amplitude_odd_deg, |w| w.odd_deg.is_some()),
        beat_error_unlock_ms,
        unlock_inconsistent: figures.unlock_inconsistent,
        // Withheld here, the few windows that gave it don't speak for the
        // rest (#3818).
        sides_disagree: figures.sides_disagree
            || (beat_error_unlock_ms.is_none()
                && figures.beat_error_unlock_ms.is_some()
                && sides_disagree_most(wins)),
    }
}

impl WindowFigures {
    /// Why these give no unlock beat error, where they give none: its
    /// signs disagreeing (#1439), its sides disagreeing in most windows
    /// (#1788), else not found.
    pub fn drop_why(&self) -> crate::measure::DropWhy {
        use crate::measure::DropWhy;
        if self.unlock_inconsistent {
            DropWhy::UnlockInconsistent
        } else if self.sides_disagree {
            DropWhy::SidesDisagree
        } else {
            DropWhy::UnlockNotFound
        }
    }

    /// `c` with no ± for a figure these give none of: a withheld amplitude
    /// ([`floor_figures`], #1429) has no ±, and nor has a beat error with
    /// no unlock figure, as a reading whose beat error comes from the drop
    /// has none.
    pub fn floor_confidence(&self, c: &mut crate::confidence::Confidence) {
        if self.amplitude_deg.is_none() {
            c.amplitude.se = None;
        }
        if self.beat_error_unlock_ms.is_none() {
            c.beat_error.se = None;
        }
    }
}

/// A stretch's timing fit and window figures, as every reading of a
/// stretch takes them: saved (`session`), whole (`analyze`) and live
/// (#512, one engine reads a stretch).
#[derive(Debug, Clone)]
pub struct StretchFits {
    /// Rate and beat error, fitted piece by piece between the cuts, a long
    /// stretch's rate the time gained over the time heard
    /// ([`timing::fit_run`]); none with no beat rate.
    pub fit: Option<timing::TimingFit>,
    /// Whether the beat error's sign turns between pieces
    /// ([`timing::sign_turns`]).
    pub turned: bool,
    /// The amplitude windows' figures, the unlock beat error as sizes
    /// where it turns ([`window_figures`]).
    pub figures: WindowFigures,
}

impl StretchFits {
    /// These fits of `beats` cut at `cuts`, a reading over `over_s` seconds,
    /// with no fit where it rests on too short a run of them
    /// ([`timing::rests_on_enough`]), as live gives no figures then.
    pub(crate) fn on_enough(mut self, beats: &[Beat], cuts: &[f64], over_s: f64) -> Self {
        self.fit = (self.fit).filter(|_| timing::rests_on_enough(beats, cuts, over_s));
        self
    }
}

/// [`StretchFits`] of a stretch's `beats` (true time, in order) at `bph`,
/// cut at `cuts`, and of its amplitude windows `wins`: the one way a
/// reading of a stretch is fitted (#512).
pub fn stretch_fits(
    beats: &[Beat],
    bph: Option<u32>,
    cuts: &[f64],
    wins: &[&AmplitudeWindow],
) -> StretchFits {
    let turned = bph.is_some_and(|bph| timing::sign_turns(beats, bph, cuts));
    StretchFits {
        fit: bph.and_then(|bph| timing::fit_run(beats, bph, cuts)),
        turned,
        figures: window_figures(wins, turned),
    }
}

/// The length of the parts a stretch's windows must be whole in, seconds:
/// its amplitude windows' length, else 2 s.
pub fn window_part_s(amp: &[AmplitudeWindow]) -> f64 {
    amp.first().map_or(2.0, |w| w.end_s - w.start_s)
}

use crate::measure::{RATE_SE_MIN_S, RATE_WINDOW_S, RATE_WINDOW_STEP_S};

/// The 10 s windows, one every 5 s, that a stretch from `from_s` to
/// `to_s` (true time) is read in for its rates and its timing scatter.
pub fn scatter_windows(
    holes: &Cuts,
    beats: &[Beat],
    bph: u32,
    from_s: f64,
    to_s: f64,
    part_s: f64,
) -> Vec<WindowFit> {
    scatter_windows_kept(holes, beats, bph, (from_s, to_s), part_s, None)
}

/// [`scatter_windows`], each fit `kept` holds taken from it.
pub(crate) fn scatter_windows_kept(
    holes: &Cuts,
    beats: &[Beat],
    bph: u32,
    span: (f64, f64),
    part_s: f64,
    kept: Option<&KeptFits>,
) -> Vec<WindowFit> {
    let lay = (RATE_WINDOW_S, RATE_WINDOW_STEP_S, part_s);
    holes.windows_by(beats, span, lay, |beats, start_s| match kept {
        Some(kept) => kept.fit(beats, bph, start_s),
        None => timing::window_fit(beats, bph, start_s + RATE_WINDOW_S / 2.0),
    })
}

/// Whether the stretch from `from_s` to `to_s` (true time) can hold a
/// whole scatter window ([`scatter_windows`]: `len` seconds, one every
/// `step` on the take's grid) clear of its `holes`: decided from where
/// the windows fall, not from the beats in them, so a stretch of noise
/// whose windows give no fit still holds one ([`crate::measure::regularity_assessed`],
/// Norm on #1688). A 10 s window every 5 s fits in every stretch of
/// 15 s or more without a cut, and in some under that.
pub fn holds_scatter_window(holes: &Cuts, from_s: f64, to_s: f64, len: f64, step: f64) -> bool {
    crate::clean::nominal_windows(from_s, to_s, len, step).any(|(a, b)| holes.clear(a, b))
}

/// Where a reading ending at `end_s` judges its beats' regularity from,
/// seconds: its own start, `from_s`, or the tiling point at or before
/// [`crate::live::SCATTER_LOOKBACK_S`] back from its end, whichever is
/// earlier, so a 10 s reading holds a whole window (#636); never before
/// `since_s`, the latest cut or break or the take's start
/// ([`Cuts::look_back_from`]; a mask is skipped, not a cut, #2029), so it
/// never reaches into another position's sound. Live and saved readings
/// both look back by it (Norm on #1688, #680).
pub fn scatter_look_back(from_s: f64, end_s: f64, since_s: f64) -> f64 {
    let step = RATE_WINDOW_STEP_S;
    let back = ((end_s - crate::live::SCATTER_LOOKBACK_S) / step).floor() * step;
    from_s.min(back).max(since_s).max(0.0)
}

/// The scatter a saved stretch's regularity is judged on.
struct Judged {
    jitter_us: Option<f64>,
    /// Whether a whole window lies where it is judged.
    holds_window: bool,
    /// Where it is judged from, audio seconds.
    from_s: f64,
}

/// A saved stretch's `windows`, from `audio` (start, end) on true time
/// `on_true`, when they hold a whole window. When they cannot, the
/// windows looking back as live's do ([`scatter_look_back`]) from the
/// latest cut before its end (#1688): so a short stretch is judged as
/// the live screen judged it, and one with a whole window inside reads
/// as it always has.
fn judged_scatter(
    log: &BeatLog,
    holes: &Cuts,
    audio: (f64, f64),
    on_true: (f64, f64),
    windows: &[WindowFit],
) -> Judged {
    let ((from_s, to_s), (from_t, to_t)) = (audio, on_true);
    let holds = |a: f64| holds_scatter_window(holes, a, to_t, RATE_WINDOW_S, RATE_WINDOW_STEP_S);
    if holds(from_t) {
        return Judged {
            jitter_us: scatter_jitter_us(windows),
            holds_window: true,
            from_s,
        };
    }
    let back_t = scatter_look_back(from_t, to_t, holes.look_back_from(to_t));
    let back_s = holes.audio_time(back_t, 0.0, from_s);
    let beats = holes.beats(&log.beats[stretch_beats(&log.beats, back_s, to_s)]);
    let part = window_part_s(&log.amplitude_windows);
    let back = scatter_windows(holes, &beats, log.bph, back_t, to_t, part);
    Judged {
        jitter_us: scatter_jitter_us(&back),
        holds_window: holds(back_t),
        from_s: back_s,
    }
}

/// The timing scatter a stretch is judged on for whether a watch is
/// heard: the median jitter of its windows. Live and saved readings and
/// `analyze` all decide on it (#680).
pub fn scatter_jitter_us(windows: &[WindowFit]) -> Option<f64> {
    median_of(windows.iter().map(|w| w.fit.jitter_us))
}

#[path = "session_kept.rs"]
mod kept;
pub use kept::{take_tables, KeptFits};

#[path = "session_lead.rs"]
mod lead;
use lead::measure_from_lead_joined;
pub use lead::{
    lead_s, measure_from_lead, watch_lead_s, LEAD_SCATTER_FLOOR, LEAD_SCATTER_RATIO,
    LEAD_WATCH_MIN_S,
};

#[path = "beat_error_aggregate.rs"]
mod beat_error_aggregate;
pub use beat_error_aggregate::{
    select_beat_errors, select_window_beat_errors, window_beat_error, BeatErrorSelection,
    BeatErrorSources,
};

/// The event used for a reading's selected beat error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeatErrorSource {
    Unlock,
    Drop,
}

impl std::fmt::Display for BeatErrorSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unlock => "unlock",
            Self::Drop => "drop",
        })
    }
}

impl BeatErrorSource {
    /// Whether `beat_error_ms` from `source` is drawn grey: one there is,
    /// not taken from the unlock (the drop, or its source not recorded).
    /// The one rule for every surface's tables and charts (#1076, #3773),
    /// always with [`crate::power_reserve::GREY_BEAT_ERROR_KEY`].
    pub fn greyed(beat_error_ms: Option<f64>, source: Option<Self>) -> bool {
        beat_error_ms.is_some() && source != Some(Self::Unlock)
    }

    /// The factual caveat for falling back to the drop, naming `why`
    /// ([`WindowFigures::drop_why`]).
    pub fn caveat_why(self, why: crate::measure::DropWhy) -> Option<crate::measure::Caveat> {
        (self == Self::Drop).then_some(crate::measure::Caveat::BeatErrorFromDrop { why })
    }
}

/// A selected beat error's label, including legacy readings of unknown origin.
pub fn beat_error_source_label(source: Option<BeatErrorSource>) -> &'static str {
    match source {
        Some(BeatErrorSource::Unlock) => "Beat Error from the Unlock",
        Some(BeatErrorSource::Drop) => "Beat Error from the Drop",
        None => "Beat Error (source not recorded)",
    }
}

/// Choose the unlock where found, otherwise the drop, retaining its source.
pub fn chosen_beat_error(
    unlock_ms: Option<f64>,
    drop_ms: Option<f64>,
) -> Option<(f64, BeatErrorSource)> {
    unlock_ms
        .map(|v| (v, BeatErrorSource::Unlock))
        .or_else(|| drop_ms.map(|v| (v, BeatErrorSource::Drop)))
}

/// The beat error a reading gives, from its signed beat errors: from the
/// unlock (`unlock_ms`) where it was found, else from the drop
/// (`drop_ms`). Signed, ms; both sides are named alike, so the sign means
/// the same from either. Every beat error a take's reading gives is read
/// here or through [`beat_error_size`].
pub fn beat_error_signed(unlock_ms: Option<f64>, drop_ms: Option<f64>) -> Option<f64> {
    chosen_beat_error(unlock_ms, drop_ms).map(|(value, _)| value)
}

/// The beat error a reading shows: [`beat_error_signed`]'s size, ms. The
/// MCP server's leads take theirs here too.
pub fn beat_error_size(unlock_ms: Option<f64>, drop_ms: Option<f64>) -> Option<f64> {
    beat_error_signed(unlock_ms, drop_ms).map(f64::abs)
}

/// Measure the stretch of `log` from `from_s` to `to_s` (seconds on the
/// sound card's clock; `to_s` past the end means to the end). With a
/// clock fit, beat times are mapped onto true time first.
pub fn measure(log: &BeatLog, clock: Option<&ClockFit>, from_s: f64, to_s: f64) -> Measurement {
    measure_with_breaks(log, clock, &[], from_s, to_s)
}

/// [`measure`] for a take with breaks, whose beats have been renumbered
/// with [`crate::breaks::renumber`]: rate and beat error are fitted per
/// stretch between breaks, and no 10 s window reaches across one.
pub fn measure_with_breaks(
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[Break],
    from_s: f64,
    to_s: f64,
) -> Measurement {
    measure_masked(log, clock, breaks, &[], from_s, to_s)
}

/// [`measure_with_breaks`] leaving out stretches masked by hand (cleaned
/// with [`masked_spans`]). Each mask, like each break's gap, is cut at
/// both ends, so no fit, 10 s window or two-state sample reaches into
/// one; the masks' beats and amplitude windows are left out,
/// the beats expected and the sound listened to leave out their time, and
/// the caveats say how much was masked.
pub fn measure_masked(
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[Break],
    masked: &[(f64, f64)],
    from_s: f64,
    to_s: f64,
) -> Measurement {
    measure_reading(log, clock, breaks, masked, (from_s, to_s), &[])
}

/// [`measure_masked`] of a stretch of a take whose readings are `read`
/// (audio seconds, in time order): the stretches its test read, each stop
/// after its settling. A reading too short for its own ± borrows its
/// noise only from inside them, never from the turns, settling or
/// handling between (#1624); with fewer than two (a plain take, or a
/// test's first stop alone), from the take around it, as before.
pub fn measure_reading(
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[Break],
    masked: &[(f64, f64)],
    (from_s, to_s): (f64, f64),
    read: &[(f64, f64)],
) -> Measurement {
    let take = (log, clock, breaks);
    measure_reading_joined(take, (masked, masked), (from_s, to_s), read, None)
}

/// [`measure_reading`] of an hour of a Power Reserve run, or of one visit in
/// it, with its two levels not looked for, as in a table's rows: nothing
/// shows an hour's, and they took half its time (#4747). The stretches
/// `lost`, with no sound in them, are left out as a mask is, but not said to
/// be masked: no beat is missing there, and they aren't measured (#4796).
pub(crate) fn measure_hour(
    take: (&BeatLog, Option<&ClockFit>, &[Break]),
    (masked, lost): (Spans<'_>, Spans<'_>),
    span: (f64, f64),
    read: &[(f64, f64)],
) -> Measurement {
    let none_kept = KeptFits::default();
    let out = &with_holes(masked, lost);
    let mut m = measure_reading_joined(take, (out, out), span, read, Some(&none_kept));
    m.say_masked(masked_within(masked, m.start_s, m.end_s));
    m
}

/// [`measure_reading`] of a reading whose `masked` stretches hold, besides
/// the take's own masks `take_masked`, the time between its stretches (a
/// position read twice, [`measure_together`]). The time between is the
/// other stops of its test, which the reading's ± may borrow its noise
/// from as a stop read once does (#1624): its noise pool is cut by
/// `take_masked` only, never by the time between its own stretches, or a
/// stop read twice would find no stop to borrow from and give no ± (#3069).
/// With `kept`, as [`take_tables`] reads it: its window fits from there, and
/// its two levels not looked for.
#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
pub(crate) fn measure_reading_joined(
    (log, clock, breaks): (&BeatLog, Option<&ClockFit>, &[Break]),
    (masked, take_masked): (Spans<'_>, Spans<'_>),
    (from_s, to_s): (f64, f64),
    read: &[(f64, f64)],
    kept: Option<&KeptFits>,
) -> Measurement {
    // A test is two or more stops: one stretch alone reads as a plain
    // take, so every caller passing its own span gets the same figures.
    let stops: &[(f64, f64)] = if read.len() < 2 { &[] } else { read };
    // A reversed or out-of-range stretch reads as an empty one.
    let to_s = to_s.min(log.duration_s).max(0.0);
    let from_s = from_s.max(0.0).min(to_s);
    // Another watch's part of the take, heard at another beat rate, is
    // left out as a mask is, but named and not said to be masked (Norm on
    // #3450).
    let others = crate::other_rate::within(&log.other_rates, masked, (from_s, to_s));
    let by_hand_s = masked_within(masked, from_s, to_s);
    let others_at = crate::other_rate::spans(&log.other_rates);
    let (masked, take_masked) = (
        &with_holes(masked, &others_at)[..],
        &with_holes(take_masked, &others_at)[..],
    );
    let masked_s = masked_within(masked, from_s, to_s);
    // Every cut (each gap, each mask, each clock step no break explains),
    // the beats outside the masks on true time, and which bins are whole:
    // no fit, window or sample reaches into a cut, and none takes in a
    // ragged edge of beats beside one. Its breaks take a gap under 0 s
    // (the recorder's timestamps put the first sound after a pause before
    // the last one before it) as none: true time does not run backwards.
    let holes = Cuts::new(clock, breaks, masked);
    let on_time = holes.breaks();
    let map = |t: f64| holes.true_time(t);
    let in_range: Vec<Beat> = log.beats[stretch_beats(&log.beats, from_s, to_s)].to_vec();
    let beats = holes.beats(&in_range);
    let (from_t, to_t) = (map(from_s), map(to_s));
    // A hole outside the reading, or at its edge, cuts nothing in it
    // (#3930). Its sound ends just before `to_s`: a pause there adds its
    // gap to `to_t`.
    let cuts = if holes.clear(from_t, map(to_s - crate::clean::EDGE_S)) {
        Cuts::none().fit_cuts(&beats)
    } else {
        holes.fit_cuts(&beats)
    };
    let part = window_part_s(&log.amplitude_windows);
    let windows = scatter_windows_kept(&holes, &beats, log.bph, (from_t, to_t), part, kept);
    let mut amp = stretch_windows(&holes, &log.amplitude_windows, from_s, to_s);
    // A test's stop takes only the windows wholly inside it: one over its
    // edge holds the handling between stops (#1624).
    amp.retain(|w| stop_window_in(w, stops, from_s, to_s));
    let StretchFits {
        fit,
        turned,
        figures,
    } = stretch_fits(&beats, Some(log.bph), &cuts, &amp).on_enough(&beats, &cuts, to_s - from_s);
    let to_read = Cuts::new(clock, &log.listed(breaks), masked);
    let cells = window_cells(&to_read, log.duration_s, part, from_s, to_s);
    let figures = floor_figures(figures, &amp, cells);
    let amps: Vec<f64> = amp.iter().filter_map(|w| w.mean()).collect();
    let read_at = {
        let middle = map((from_s + to_s) / 2.0);
        let of = |read: fn(&AmplitudeWindow) -> bool| {
            let read = amp.iter().filter(|w| read(w));
            median_of(read.map(|w| holes.window_middle(w))).unwrap_or(middle)
        };
        ReadAt {
            fit_s: timing::fitted_mean_s(&beats, &cuts).unwrap_or(middle),
            amplitude_s: of(|w| w.mean().is_some()),
            unlock_s: of(|w| w.beat_error_unlock_ms.is_some()),
        }
    };
    let gaps: f64 = on_time
        .iter()
        // A pause at the stretch's end is in `map(to_s)`, as one at its
        // start is in `map(from_s)`.
        .filter(|b| b.audio_s > from_s && b.audio_s <= to_s)
        .map(|b| b.gap_s)
        .sum();
    let span = map(to_s) - map(from_s) - gaps - masked_s;
    let expected = crate::beats::expected_beats(span, log.bph);
    let clean = beats.iter().filter(|b| b.is_good()).count();
    let clipped = log
        .clipped_beats
        .iter()
        .filter(|&&t| t >= from_s && t < to_s && !in_mask(masked, t))
        .count();
    let listened_s = to_s - from_s - masked_s;
    let judged = judged_scatter(log, &holes, (from_s, to_s), (from_t, to_t), &windows);
    let windows = counted(windows, &beats);
    let rates: Vec<f64> = windows.iter().map(|w| w.fit.rate_s_per_day).collect();
    let jitter_us = judged.jitter_us;
    // Where regularity is not judged, the beats' averaged sound (outside
    // the masks) says whether a watch is heard.
    let cuts: Vec<f64> = on_time.iter().map(|b| b.audio_s).collect();
    let beat_sound = log.beat_sound(
        (judged.from_s, to_s),
        &cuts,
        masked,
        &crate::amplitude::AmplitudeConfig {
            lift_deg: log.lift_deg,
            ..Default::default()
        },
    );
    // Judged over the look back its scatter is read from, as live's are (#1965);
    // one that reads none, as into a settle the log left out, judges nothing.
    let judged_s = match judged.jitter_us {
        Some(_) => to_s - judged.from_s - masked_within(masked, judged.from_s, to_s),
        None => listened_s,
    };
    let assessed = crate::measure::regularity_assessed(judged_s, judged.holds_window);
    // Its runs from the latest cut before the stretch, counted from its
    // start: a run the stretch's start cuts is no short run (Norm on #2311).
    // Of the beats before it the last good one says that, so the reading
    // costs the same late in a long take as early (#4747).
    let cut_from = holes.look_back_from(from_t);
    let run = stretch_beats(&log.beats, from_s, to_s);
    let before = (log.beats[..run.start].iter())
        .rposition(|b| b.is_good() && !holes.is_masked(b.time))
        .unwrap_or(run.start);
    let since_cut: Vec<Beat> = holes
        .beats(&log.beats[before..run.end])
        .into_iter()
        .filter(|b| b.time >= cut_from)
        .collect();
    // The sound behind the reading: since the latest cut, or the
    // stretch's own where it reads across one.
    let (no_watch, awaiting) = crate::measure::verdict_heard(
        holes.heard_s(to_t).max(listened_s),
        crate::measure::no_watch_reason_of(
            jitter_us,
            (log.bph, log.rate_guessed),
            (assessed, beat_sound),
            (&since_cut, from_t),
        ),
    );
    let (amplitude_states, rate_states) = match kept {
        Some(_) => (no_states(), no_states()),
        None => two_levels(log, &holes, &beats, (from_t, to_t), part, &amp),
    };
    let mut m = Measurement {
        recordings: Vec::new(),
        start_s: from_s,
        end_s: to_s,
        read_at,
        breaks: breaks
            .iter()
            .filter(|b| b.audio_s > from_s && b.audio_s < to_s)
            .copied()
            .collect(),
        masked_s,
        beats: beats.len(),
        beats_fitted: fit.map_or(0, |f| f.beats_used),
        other_rates_s: Vec::new(),
        clean_fraction: (clean as f64 / expected.max(1.0)).min(1.0),
        calibrated: clock.is_some_and(ClockFit::corrects),
        clock_ppm: None,
        clock_source: None,
        rate_s_per_day: fit.map(|f| f.rate_s_per_day),
        // None on a co-axial: the beat times' beat error is no drop's (#2313).
        beat_error_ms: log
            .escapement
            .drop_beat_error(fit.and_then(|f| f.beat_error_ms)),
        beat_error_unlock_ms: figures.beat_error_unlock_ms,
        beat_error_source: None,
        amplitude_deg: figures.amplitude_deg,
        amplitude_even_deg: figures.amplitude_even_deg,
        amplitude_odd_deg: figures.amplitude_odd_deg,
        jitter_us,
        watch_heard: no_watch.is_none(),
        rate_window_median_s_per_day: median_of(rates.iter().copied()),
        rate_p05: percentile(&rates, 0.05),
        rate_p95: percentile(&rates, 0.95),
        amplitude_p05: figures.amplitude_deg.and(percentile(&amps, 0.05)),
        amplitude_p95: figures.amplitude_deg.and(percentile(&amps, 0.95)),
        coverage: Default::default(),
        amplitude_windows: amp.len(),
        unlock_coverage: (!amp.is_empty()).then(|| {
            amp.iter()
                .filter(|w| w.beat_error_unlock_ms.is_some())
                .count() as f64
                / amp.len() as f64
        }),
        amplitude_states,
        rate_states,
        clipped_beats: clipped,
        clipped_fraction: if beats.is_empty() {
            0.0
        } else {
            clipped as f64 / beats.len() as f64
        },
        confidence: None,
        caveats: Vec::new(),
        awaiting,
        rate_guessed: log.rate_guessed,
    };
    // The take's windows nearest the stretch, to borrow the ±'s noise
    // from where it holds too few values (#1470).
    let span = (from_s, to_s, log.duration_s);
    let within = |a: f64, b: f64| read_within(stops, a, b);
    // Cut by the take's own masks and breaks, not by the time between the
    // reading's stretches (#3069). Masks move no time, so it maps as `map`.
    let pool_cuts = Cuts::new(clock, breaks, take_masked);
    let take_rate = nearest_windows(
        span,
        RATE_FIRST_REACH_S,
        |a, b| {
            within(a, b)
                .into_iter()
                .flat_map(|(a, b)| {
                    let near = pool_cuts.beats(&log.beats[stretch_beats(&log.beats, a, b)]);
                    let on_true = (map(a), map(b));
                    let w = scatter_windows_kept(&pool_cuts, &near, log.bph, on_true, part, kept);
                    counted(w, &near)
                })
                .collect()
        },
        rate_noise_enough,
    );
    let take_amp = nearest_windows(
        span,
        AMPLITUDE_FIRST_REACH_S,
        |a, b| {
            let parts = within(a, b);
            log.amplitude_windows
                .iter()
                .filter(|w| parts.iter().any(|&(a, b)| stop_window_in(w, stops, a, b)))
                .filter(|w| pool_cuts.clear(map(w.start_s), map(w.end_s)))
                .collect()
        },
        |w: &[&AmplitudeWindow]| noise_enough(w),
    );
    let take = crate::measure::TakeWindows {
        rate: &take_rate,
        amplitude: &take_amp,
    };
    let a = crate::measure::assess_in(
        &windows,
        &amp,
        take,
        &crate::measure::Context {
            watch_heard: m.watch_heard,
            no_watch_reason: no_watch.unwrap_or_default(),
            bph_heard: None,
            lift_known: true,
            clock_known: m.calibrated,
            beats: beats.len(),
            expected,
            clipped_fraction: m.clipped_fraction,
            span_s: heard_span_s(&in_range, masked),
            listened_s,
            breaks: crate::breaks::events(
                &m.breaks.iter().map(|b| b.audio_s).collect::<Vec<_>>(),
                &log.beats,
                log.bph,
            ),
            sides_by_count: log
                .by_count
                .iter()
                .filter(|&&t| t > m.start_s && t < m.end_s)
                .count(),
            beat_error_as_size: turned && fit.is_some(),
            average_s: None,
        },
    );
    m.confidence = a.confidence;
    if let Some(c) = m.confidence.as_mut() {
        figures.floor_confidence(c);
    }
    m.caveats = a.caveats;
    if log.lock_template_kept {
        crate::measure::add(&mut m.caveats, crate::measure::Caveat::LockTemplateKept);
    }
    if by_hand_s > 0.0 {
        crate::measure::add(
            &mut m.caveats,
            crate::measure::Caveat::Masked { seconds: by_hand_s },
        );
    }
    if let Some(d) = clock.and_then(ClockFit::sources_disagree) {
        crate::measure::add(&mut m.caveats, d.into());
    }
    // A listed pause in the stretch with no gap in the clock log adds no
    // time, and is said (#646).
    if let Some(count) = clock.map(|c| c.unseen(&m.breaks)).filter(|&n| n > 0) {
        crate::measure::add(
            &mut m.caveats,
            crate::measure::Caveat::PausesUnseen { count },
        );
    }
    // No regular beat, or no verdict yet (#2014): no figures.
    if !m.heard_as_watch() {
        // While it waits none are counted yet, so none are missing, as
        // `analyze` counts them (Norm 159 on #3008).
        let counted = !m.awaiting;
        m.caveats
            .retain(|c| counted || !matches!(c, crate::measure::Caveat::BeatsMissing { .. }));
        m.rate_s_per_day = None;
        m.beat_error_ms = None;
        m.beat_error_unlock_ms = None;
        m.amplitude_deg = None;
        m.amplitude_even_deg = None;
        m.amplitude_odd_deg = None;
        m.rate_window_median_s_per_day = None;
        m.rate_p05 = None;
        m.rate_p95 = None;
        m.amplitude_p05 = None;
        m.amplitude_p95 = None;
        m.unlock_coverage = None;
        m.amplitude_states = no_states();
        m.rate_states = no_states();
    }
    m.beat_error_source =
        chosen_beat_error(m.beat_error_unlock_ms, m.beat_error_ms).map(|(_, source)| source);
    m.coverage = reading_coverage(
        &to_read,
        &beats,
        &windows,
        (&amp, cells),
        (from_t, to_t),
        m.beat_error_source,
    );
    if m.coverage.rate.withholds_rate(&beats) {
        m.withhold_rate();
    }
    // A reading still waiting has no figure for a window count to qualify
    // (#2333).
    if m.heard_as_watch() {
        for (reading, coverage) in [
            (crate::confidence::Figure::Rate, m.coverage.rate),
            (crate::confidence::Figure::Amplitude, m.coverage.amplitude),
            (crate::confidence::Figure::BeatError, m.coverage.beat_error),
        ] {
            if coverage.is_thin() {
                crate::measure::add(
                    &mut m.caveats,
                    crate::measure::Caveat::reading_windows(reading, coverage),
                );
            }
        }
    }
    if let Some(caveat) = log.escapement.beat_error_caveat(
        m.beat_error_source,
        figures.drop_why(),
        m.heard_as_watch(),
    ) {
        crate::measure::add(&mut m.caveats, caveat);
    }
    if let Some(caveat) = log.escapement.amplitude_caveat(m.amplitude_deg.is_some()) {
        crate::measure::add(&mut m.caveats, caveat);
    }
    let read = m.heard_as_watch();
    say_no_amplitude_why_floored(&mut m.caveats, &amp, &figures, cells, read);
    m.name_other_rates(&others);
    m
}

/// No two levels: a reading's where none were looked for.
fn no_states() -> TwoState {
    twostate::find(&[], &twostate::Params::default())
}

/// The two levels a reading's amplitude and its rate go between, over its
/// `beats` and its amplitude windows `amp`, `on_true` its start and end on
/// true time and `part` as [`Cuts::windows`] takes it.
fn two_levels(
    log: &BeatLog,
    holes: &Cuts,
    beats: &[Beat],
    on_true: (f64, f64),
    part: f64,
    amp: &[&AmplitudeWindow],
) -> (TwoState, TwoState) {
    let every_10_s = holes.windows(
        beats,
        log.bph,
        on_true.0,
        on_true.1,
        RATE_WINDOW_S,
        RATE_WINDOW_S,
        part,
    );
    let rate_samples: Vec<twostate::Sample> = counted(every_10_s, beats)
        .iter()
        .map(|w| twostate::Sample {
            start_s: w.start_s,
            end_s: w.end_s,
            value: w.fit.rate_s_per_day,
            ..Default::default()
        })
        .collect();
    let map = |t: f64| holes.true_time(t);
    // On true time, as the rate samples are, so a pause is a hole in the
    // two-state blocks.
    let amp_samples: Vec<twostate::Sample> = amp
        .iter()
        .filter_map(|w| {
            Some(twostate::Sample {
                start_s: map(w.start_s),
                end_s: map(w.end_s),
                value: w.mean()?,
                tick: w.even_deg,
                tock: w.odd_deg,
                beat_error_unlock_ms: w.beat_error_unlock_ms,
                beat_error_drop_ms: log.escapement.drop_beat_error(w.beat_error_ms),
                tick_unlock_ms: w.even_unlock_ms,
                tock_unlock_ms: w.odd_unlock_ms,
            })
        })
        .collect();
    let find = |samples: &[twostate::Sample]| twostate::find(samples, &twostate::Params::default());
    (find(&amp_samples), find(&rate_samples))
}

/// Why a floored reading's amplitude is withheld:
/// [`crate::measure::no_amplitude_why`] by the reading's own
/// figure after [`floor_figures`] of `cells` nominal windows, and only on
/// a reading with figures (`read`: a watch heard, no verdict awaited),
/// in place of the assessment's (Norm 60, Vernon 123 on #2625). The one
/// call a live reading, a saved take's and `analyze` share.
pub fn say_no_amplitude_why_floored(
    caveats: &mut Vec<crate::measure::Caveat>,
    wins: &[&AmplitudeWindow],
    figures: &WindowFigures,
    cells: usize,
    read: bool,
) {
    let why = crate::measure::no_amplitude_why(wins, figures.amplitude_deg.is_some(), cells);
    crate::measure::say_no_amplitude_why(caveats, why.filter(|_| read));
}

/// A clock fit for a sound card known to be `ppm` fast (negative: slow),
/// for recordings made without a clock log on a card calibrated before.
pub fn fixed_clock(ppm: f64, duration_s: f64) -> Option<ClockFit> {
    Some(ClockFit::fixed(ppm, duration_s))
}

#[path = "session_cycles.rs"]
mod session_cycles;
pub(crate) use session_cycles::same_period_note;
#[cfg(test)]
pub(crate) use session_cycles::wheel_fraction;
pub use session_cycles::{
    amplitude_swings_too, cycles, long_timing_swing_note, size_text, size_words, timing_swing_note,
    timing_swing_text, Cycle, RATE_SHARE_NOTE, RATE_SHARE_WHY,
};
use session_cycles::{folded_into, harmonic_parent};

/// One pallet stone's beat shape, from `shape`.
///
/// An analysis-only take stores this in its `timegrapher.analysis/1` file
/// ([`crate::analysis_take`]). A field added later must be an `Option`, so
/// that a file saved before it existed still reads, the field as not
/// measured; nothing missing is filled in with a value.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapeSide {
    pub i12_ms: Option<f64>,
    pub i13_ms: Option<f64>,
    pub ratio13: Option<f64>,
    pub ratio23: Option<f64>,
    pub noise_ratio: Option<f64>,
    /// Share of the windows in which a distinct unlock (sound 1) was found.
    pub sound1_found: f64,
    /// Extra sounds before the unlock and after the drop on the
    /// whole-recording template: (ms from the unlock edge, level of the drop).
    pub extra_pre: Vec<(f64, f64)>,
    pub extra_post: Vec<(f64, f64)>,
}

/// Both sides' beat shapes. Stored in an analysis-only take, so a field
/// added later must be an `Option`, as for [`ShapeSide`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapeSummary {
    /// Where in the recording the shape was measured from, seconds; with
    /// `measured_s`, the stretch it was measured on. None in a take kept
    /// as its analysis before it was stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_s: Option<f64>,
    /// Seconds of audio the shape was measured on.
    pub measured_s: f64,
    pub even: ShapeSide,
    pub odd: ShapeSide,
}

fn shape_side(s: &SideReport) -> ShapeSide {
    let w = &s.windows;
    let ev = |l: Option<&Vec<crate::shape::ExtraEvent>>| -> Vec<(f64, f64)> {
        l.map(|v| v.iter().map(|e| (e.t_ms, e.level)).collect())
            .unwrap_or_default()
    };
    ShapeSide {
        i12_ms: w.i12_ms,
        i13_ms: w.i13_ms,
        ratio13: w.ratio13,
        ratio23: w.ratio23,
        noise_ratio: w.noise_ratio,
        sound1_found: s.windows_with_1 as f64 / s.windows_measured.max(1) as f64,
        extra_pre: ev(s.whole.as_ref().map(|w| &w.extra_pre)),
        extra_post: ev(s.whole.as_ref().map(|w| &w.extra_post)),
    }
}

/// The beat shape `r`, measured on `measured_s` seconds from `from_s`.
pub fn shape_summary(r: &ShapeReport, from_s: f64, measured_s: f64) -> ShapeSummary {
    ShapeSummary {
        from_s: Some(from_s),
        measured_s,
        even: shape_side(&r.even),
        odd: shape_side(&r.odd),
    }
}

/// Everything learnt from one recording. Its JSON also gives the beat
/// rate heard ([`Reading::measured`]) as `bph_measured` and
/// `bph_measured_se`, after `measurement`, worked out as it is written so
/// it never stands apart from the rate it comes from.
#[derive(Debug, Clone)]
pub struct Reading {
    /// The recording's name, as shown in the report.
    pub label: String,
    pub position: Position,
    /// Hours since the watch was fully wound (`None`: not given, its own
    /// state, never taken as full wind).
    pub wind_h: Option<f64>,
    pub date: Option<String>,
    pub notes: Option<String>,
    pub duration_s: f64,
    pub bph: u32,
    /// The supplied beat rate (option, calibre or session file), never a guess.
    /// With no supplied rate, no-watch text gives scatter only in ms (#857).
    pub bph_set: Option<u32>,
    /// Where `bph_set` came from ([`crate::set_rate::BphFrom`]); left out
    /// with no rate set.
    pub bph_set_from: Option<crate::set_rate::BphFrom>,
    pub measurement: Measurement,
    pub cycles: Vec<Cycle>,
    pub shape: Option<ShapeSummary>,
    pub reference: Option<Reference>,
    /// The cycled run this is one position of, read over all its visits,
    /// where it is one ([`crate::take::cycled_run`]); `wind_h` is then
    /// `None`, as the reading is of no one state of wind.
    pub run: Option<crate::take::RunRead>,
    /// The stretch of a Complication Test it is, as its entry says
    /// ([`RecordingEntry::complication`]); left out of the JSON for any
    /// other reading (#3945).
    pub complication: Option<crate::complication::Stretch>,
}

impl Reading {
    /// The beat rate heard over this reading's measurement, read against
    /// its `bph` (#2223); none when the measurement has no rate.
    pub fn measured(&self) -> Option<crate::timing::MeasuredRate> {
        self.measurement.measured(self.bph)
    }

    /// Its position as `names` gives it, with its stretch of a
    /// Complication Test ([`crate::complication::named`]).
    pub fn name_in(&self, names: crate::position_names::PositionNames) -> String {
        crate::complication::named(self.position.label_in(names), self.complication)
    }
}

#[path = "session_reading_json.rs"]
mod reading_json;

/// One position at one state of wind (repeat readings averaged).
#[derive(Debug, Clone, Serialize)]
pub struct PositionValue {
    pub position: Position,
    pub rate_s_per_day: Option<f64>,
    pub amplitude_deg: Option<f64>,
    /// Unsigned, from the unlock where found, else from the drop.
    pub beat_error_ms: Option<f64>,
    /// Readings averaged into this value.
    pub readings: usize,
    /// The ± of each figure ([`FigureSes`], #2085): in the JSON,
    /// `rate_se_s_per_day`, `amplitude_se_deg` and `beat_error_se_ms`
    /// beside the figures (#2893).
    #[serde(flatten)]
    pub ses: FigureSes,
    /// Source and input counts for this aggregate's beat-error statistic.
    pub beat_error_source: Option<BeatErrorSource>,
    pub beat_error_sources: BeatErrorSources,
    pub caveats: Vec<crate::measure::Caveat>,
}

/// Witschi's characteristic values for one state of wind.
#[derive(Debug, Clone, Serialize)]
pub struct StateIndices {
    /// Hours since the watch was fully wound, 0 at full wind; `None` for
    /// the readings whose wind was not given, a state of its own.
    pub wind_h: Option<f64>,
    /// The cycled run its readings are over, in words
    /// ([`crate::take::RunRead`]); left out for any other state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    pub positions: Vec<PositionValue>,
    /// Mean rate over the positions, and over the horizontal and the
    /// vertical ones.
    pub x: Option<f64>,
    pub xh: Option<f64>,
    pub xv: Option<f64>,
    /// Largest difference between positions, rate and amplitude, over all,
    /// vertical only and horizontal only.
    pub d_rate: Option<f64>,
    pub d_amplitude: Option<f64>,
    pub dv_rate: Option<f64>,
    pub dh_rate: Option<f64>,
    /// Vertical mean minus horizontal mean.
    pub dvh_rate: Option<f64>,
    pub dvh_amplitude: Option<f64>,
    /// 6H minus CH.
    pub di: Option<f64>,
    pub amplitude_mean: Option<f64>,
    /// Mean unsigned beat error over the positions, ms.
    pub beat_error_mean: Option<f64>,
    /// Largest difference between the positions' unsigned beat errors, ms.
    pub d_beat_error: Option<f64>,
    /// The largest unsigned beat error over the positions, and its
    /// position ([`largest_beat_error`], #2364).
    pub beat_error_max: Option<LargestBeatError>,
    /// The ± of `beat_error_max`, ms: its named position's
    /// `beat_error_se_ms` ([`StateIndices::beat_error_max_se`], Norm 138
    /// on #2885); `None` where there is no largest or that figure has no
    /// ± (#2893). Set where the state is built; the JSON's copy.
    pub beat_error_max_se_ms: Option<f64>,
    /// Source and input counts for this aggregate's beat-error statistic.
    pub beat_error_source: Option<BeatErrorSource>,
    pub beat_error_sources: BeatErrorSources,
    pub caveats: Vec<crate::measure::Caveat>,
}

/// How one position's rate and amplitude change as the watch runs down.
#[derive(Debug, Clone, Serialize)]
pub struct Isochronism {
    pub position: Position,
    pub from_wind_h: f64,
    pub to_wind_h: f64,
    pub rate_change: f64,
    pub amplitude_change: Option<f64>,
    /// Change in the unsigned beat error (from the unlock where found,
    /// else from the drop), ms.
    pub beat_error_change: Option<f64>,
    /// Source and input counts for this aggregate's beat-error statistic.
    pub beat_error_source: Option<BeatErrorSource>,
    pub beat_error_sources: BeatErrorSources,
    pub caveats: Vec<crate::measure::Caveat>,
}

/// A condition detected in one recording's sound, with the figures that
/// show it. A finding states what was measured; it does not say what it
/// means for the watch.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    /// Stable identifier of the condition, for programs and agents
    /// reading the report (e.g. "clipping"); the title is for people.
    pub code: &'static str,
    /// Index into the readings, for a finding about one recording.
    pub recording: Option<usize>,
    pub title: String,
    /// The figures, and the recording they come from.
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionReport {
    /// One per state of wind, fullest first.
    pub states: Vec<StateIndices>,
    pub isochronism: Vec<Isochronism>,
    /// Largest isochronism over the positions excluding 12H (NIHS 93-10),
    /// and over all positions, signed, s/d.
    pub im: Option<f64>,
    pub im_all: Option<f64>,
    /// Change of the mean rate X from the fullest to the least wound state,
    /// over the positions measured in both, s/d.
    pub ie: Option<f64>,
    pub findings: Vec<Finding>,
    /// Each state's position lines, as every surface draws the Positions
    /// Test (#1729).
    pub position_lines: Vec<crate::position_line::StateLines>,
    /// What to know of positions read over a cycled run
    /// ([`crate::take::run_note`]); left out for one read in one position
    /// and for any other take.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run_note: Option<&'static str>,
    /// That the characteristic values are over the six positions alone
    /// ([`SIX_ONLY_NOTE`]), where another was read too and the take is not
    /// a test of other positions (#3153, #2998).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub six_note: Option<&'static str>,
    /// What to say of the take's test before its figures: for one stopped
    /// before any position was measured, that they are not a test's
    /// ([`crate::test_marks::TEST_NOTE`]); for a Complication Test, its
    /// results ([`crate::complication::TakeResults::note`]). Left out for
    /// any other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_note: Option<String>,
    /// A Complication Test's results ([`evaluate_complication`]); left out
    /// for any other take.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complication: Option<crate::complication::TakeResults>,
    /// The positions the test was of, read or not, where they are not the
    /// six: each state's values are over these ([`evaluate_test`]). Left
    /// out for the six and for recordings not of a test.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test_positions: Option<Vec<Position>>,
}

/// Which figures over some of the six a report names: those whose
/// positions its test was of, a dash where one wasn't read. The others
/// are left out, with no row, line or dash (Norm 262 on #3705).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupsShown {
    pub horizontal: bool,
    pub vertical: bool,
    /// Vertical less horizontal, Im and Ie.
    pub six: bool,
    pub di: bool,
}

impl SessionReport {
    /// [`GroupsShown`] for its test: all for the six, and for recordings
    /// not of a test.
    pub fn groups_shown(&self) -> GroupsShown {
        let list = self.test_positions.as_deref();
        let of = |ps: &[Position]| list.is_none_or(|l| ps.iter().all(|p| l.contains(p)));
        GroupsShown {
            horizontal: of(&[Position::CH, Position::CB]),
            vertical: of(&[Position::H9, Position::H6, Position::H3, Position::H12]),
            six: of(&Position::ALL),
            di: of(&[Position::H6, Position::CH]),
        }
    }

    /// What the largest differences of its state `st` are over, " over 2
    /// stops", for a test not of the six: the stops with a rate, as
    /// [`crate::stop::table::largest_difference_label`] counts them. Empty
    /// for the six and where there is none.
    pub fn d_over(&self, st: &StateIndices) -> String {
        let read = st.positions.iter().filter(|v| v.rate_s_per_day.is_some());
        match read.count() {
            n if n >= 2 && self.test_positions.is_some() => format!(" over {n} stops"),
            _ => String::new(),
        }
    }
}

pub(crate) fn spread(v: impl Iterator<Item = f64>) -> Option<f64> {
    let w: Vec<f64> = v.filter(|x| x.is_finite()).collect();
    if w.len() < 2 {
        return None;
    }
    let lo = w.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = w.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some(hi - lo)
}

#[path = "session_wind.rs"]
mod session_wind;
pub use session_wind::{in_wind_state, report_states};
pub(crate) use session_wind::{run_of, wind_key, wind_keys};

fn state(wind_h: Option<f64>, readings: &[&Reading], over: &[Position]) -> StateIndices {
    let figures: Vec<SourcedFigures> = readings
        .iter()
        .map(|r| sourced(r.position, &r.measurement))
        .collect();
    StateIndices {
        run: run_of(readings.iter().copied()),
        ..sourced_indices_over(wind_h, &figures, over)
    }
}

/// Witschi's characteristic values for one state of wind `wind_h`, from
/// each reading's figures, repeat readings of a position averaged: the
/// values `session` gives, for any interface that shows them.
#[path = "session_aggregates.rs"]
mod session_aggregates;
pub use session_aggregates::{
    comparison, group_count, group_mean, has_mean, holds_reading, in_own_recordings,
    judge_rows_lock, largest_beat_error, mean_of_words, mean_se, position_rows, positions_table,
    settled_s, six_only_note, sourced, sourced_indices, sourced_indices_over, Comparison,
    FigureSes, LargestBeatError, LiftGap, Own, PositionGroup, PositionRow, PositionsTable,
    Recording, SourcedFigures, TakeRead, IE_NAME, IM_NAME, MEAN_LEAST_POSITIONS, POSITION_MIN_S,
    SIX_ONLY_NOTE,
};

fn largest(v: impl Iterator<Item = f64>) -> Option<f64> {
    v.max_by(|a, b| a.abs().total_cmp(&b.abs()))
}

/// Stretches of a take, start and end (s), in time order.
pub type Spans<'a> = &'a [(f64, f64)];

/// Stretches `spans` of a take (in time order) read together as one
/// reading, as [`measure_masked`] reads a take: from the first's start to
/// the last's end, with the time between them and the `masked` stretches
/// left out (cleaned with [`masked_spans`], so masked time is counted
/// once). Its `masked_s` is all that is left out; its masked caveat says
/// only the time masked by hand inside the stretches (#1228). None for no
/// stretches. What a Positions Test table reads each position by, and the
/// app its whole take. A reading too short for its own ± borrows its
/// noise from inside the take's `read` stretches ([`measure_reading`]):
/// all the stops of its test, other positions' too (#1624).
pub fn measure_together(
    log: &BeatLog,
    clock: Option<&ClockFit>,
    breaks: &[Break],
    masked: &[(f64, f64)],
    (spans, read): (Spans<'_>, Spans<'_>),
) -> Option<Measurement> {
    measure_together_kept((log, clock, breaks, masked), (spans, read), None)
}

/// [`measure_together`], with `kept` as [`measure_reading_joined`] reads
/// with it.
fn measure_together_kept(
    (log, clock, breaks, masked): TakeRead<'_>,
    (spans, read): (Spans<'_>, Spans<'_>),
    kept: Option<&KeptFits>,
) -> Option<Measurement> {
    let (&(from, _), &(_, to)) = (spans.first()?, spans.last()?);
    let pairs = |v: &[(f64, f64)]| v.iter().map(|&(a, b)| [a, b]).collect::<Vec<_>>();
    let mut cut = masked.to_vec();
    cut.extend(spans.windows(2).map(|w| (w[0].1, w[1].0)));
    let cut = masked_spans(&pairs(&cut));
    // A lead of noise before the watch is left out, as every whole
    // reading of a stretch leaves it out (#844, #2177).
    let take = (log, clock, breaks);
    let mut m = measure_from_lead_joined(take, (&cut, masked), (from, to), read, from, kept);
    let hand = masked_spans(&pairs(masked));
    let by_hand: f64 = spans.iter().map(|&(a, b)| masked_within(&hand, a, b)).sum();
    m.say_masked(by_hand);
    Some(m)
}

/// Witschi's characteristic values for the readings, and the conditions
/// found in each recording.
pub fn evaluate(readings: &[Reading]) -> SessionReport {
    evaluate_over(readings, None)
}

/// [`evaluate`] for the readings of a test of the positions `list`
/// ([`crate::take::test_positions`]): as [`evaluate`] where they are the
/// six; over any other list, each state's values are its table's in the
/// app ([`crate::stop::table::positions_figures`]), and Im and Ie are
/// given only where all six are in it (#3727).
pub fn evaluate_test(readings: &[Reading], list: &[Position]) -> SessionReport {
    evaluate_over(readings, Some(list))
}

/// [`evaluate`] for the readings of a Complication Test's take: what the
/// complication changes, and none of what `evaluate` makes over several
/// readings, as it would average Off with On, or set one against the
/// other as if the wind had made the change (#3945).
pub fn evaluate_complication(
    readings: &[Reading],
    test: crate::complication::Saved,
) -> SessionReport {
    let results = crate::complication::TakeResults::of(test, readings);
    SessionReport {
        test_note: Some(results.note()),
        complication: Some(results),
        ..evaluate_states(Vec::new(), findings(readings))
    }
}

/// The reasons `st`'s own of `readings` give for a beat error from the
/// drop, given to each position's average of them and to the state's of the
/// positions: figures ([`SourcedFigures`]) carry the source alone (#4596).
fn state_drop_reasons(st: &mut StateIndices, readings: &[Reading]) {
    for v in &mut st.positions {
        let own = readings
            .iter()
            .filter(|r| r.position == v.position && in_wind_state(r.wind_h, st.wind_h));
        let given = own.flat_map(|r| &r.measurement.caveats);
        crate::measure::give_drop_reasons(&mut v.caveats, given);
    }
    let given = st.positions.iter().flat_map(|v| &v.caveats);
    crate::measure::give_drop_reasons(&mut st.caveats, given);
}

fn evaluate_over(readings: &[Reading], list: Option<&[Position]>) -> SessionReport {
    let stops =
        |l: &[Position]| -> Vec<crate::stop::Stop> { l.iter().map(|&p| p.into()).collect() };
    let list = list.filter(|l| !crate::stop::table::is_the_six(&stops(l)));
    // States of wind, fullest first, then wind not given: over the six,
    // and over all ten for the position lines' lanes.
    let over = |positions: &[Position]| -> Vec<StateIndices> {
        wind_keys(readings)
            .into_iter()
            .map(|k| {
                let rs: Vec<&Reading> = readings
                    .iter()
                    .filter(|r| wind_key(r.wind_h) == k)
                    .collect();
                state(k.map(|k| k as f64 / 10.0), &rs, positions)
            })
            .collect()
    };
    let mut states = over(list.unwrap_or(&Position::ALL));
    if let Some(l) = list {
        for st in &mut states {
            let rs = readings
                .iter()
                .filter(|r| in_wind_state(r.wind_h, st.wind_h));
            let figures: Vec<_> = rs.map(|r| sourced(r.position, &r.measurement)).collect();
            *st = StateIndices {
                wind_h: st.wind_h,
                run: st.run.take(),
                ..crate::stop::table::positions_figures(&figures, l, l).ix
            };
        }
    }
    for st in &mut states {
        state_drop_reasons(st, readings);
    }
    let mut report = evaluate_states(states, findings(readings));
    report.run_note = crate::take::run_note(readings);
    if list.is_none() {
        report.six_note = six_only_note(readings.iter().map(|r| r.position));
    }
    let mut lanes = Position::TEN.to_vec();
    lanes.extend(list.into_iter().flatten().filter(|p| p.is_typed()));
    report.position_lines = crate::position_line::state_lines_listed(
        &report.states,
        &over(&lanes),
        list.map(stops).as_deref(),
    );
    if list.is_some_and(|l| !crate::stop::table::holds_the_six(l)) {
        (report.im, report.im_all, report.ie) = (None, None, None);
    }
    report.test_positions = list.map(<[Position]>::to_vec);
    report
}

/// [`evaluate`] from the states of wind already read, fullest first,
/// with the conditions `findings`: for figures kept without their
/// readings, such as a saved Positions Test's.
pub fn evaluate_states(states: Vec<StateIndices>, findings: Vec<Finding>) -> SessionReport {
    // Isochronism: each position from the fullest to the least wound
    // state it was measured in, over the states whose wind was given: the
    // six, then any other position a test's states are over (#3727).
    let given: Vec<&StateIndices> = states.iter().filter(|s| s.wind_h.is_some()).collect();
    let mut isochronism = Vec::new();
    let mut each = Position::ALL.to_vec();
    for v in given.iter().flat_map(|s| &s.positions) {
        if !each.contains(&v.position) {
            each.push(v.position);
        }
    }
    for p in each {
        let at: Vec<(&StateIndices, &PositionValue)> = given
            .iter()
            .copied()
            .filter_map(|s| {
                s.positions
                    .iter()
                    .find(|v| v.position == p && v.rate_s_per_day.is_some())
                    .map(|v| (s, v))
            })
            .collect();
        if let (Some(a), Some(b)) = (at.first(), at.last()) {
            if at.len() >= 2 {
                let selected = select_beat_errors([
                    a.1.beat_error_ms.zip(a.1.beat_error_source),
                    b.1.beat_error_ms.zip(b.1.beat_error_source),
                ]);
                let mut caveats = selected.caveats();
                let ends = a.1.caveats.iter().chain(&b.1.caveats);
                crate::measure::give_drop_reasons(&mut caveats, ends);
                isochronism.push(Isochronism {
                    position: p,
                    from_wind_h: a.0.wind_h.expect("a given state's wind"),
                    to_wind_h: b.0.wind_h.expect("a given state's wind"),
                    rate_change: b.1.rate_s_per_day.unwrap() - a.1.rate_s_per_day.unwrap(),
                    amplitude_change: b.1.amplitude_deg.zip(a.1.amplitude_deg).map(|(x, y)| x - y),
                    beat_error_change: (selected.values.len() == 2)
                        .then(|| selected.values[1].1 - selected.values[0].1),
                    beat_error_source: selected.beat_error_source,
                    beat_error_sources: selected.beat_error_sources,
                    caveats,
                });
            }
        }
    }
    // Im over the positions read in both the fullest and the least wound
    // state, so every change it compares spans the same hours; a position
    // missing from either keeps its own row, beside it (#1896). Im, Im* and
    // Ie are of the six alone (Norm 262 on #3737).
    let of_six = |p: Position| Position::ALL.contains(&p);
    let span = given
        .first()
        .zip(given.last())
        .map(|(a, b)| (a.wind_h, b.wind_h));
    let spanning: Vec<&Isochronism> = isochronism
        .iter()
        .filter(|i| of_six(i.position))
        .filter(|i| span == Some((Some(i.from_wind_h), Some(i.to_wind_h))))
        .collect();
    let im = largest(
        spanning
            .iter()
            .filter(|i| i.position != Position::H12)
            .map(|i| i.rate_change),
    );
    let im_all = largest(spanning.iter().map(|i| i.rate_change));
    let ie = match (given.first(), given.last()) {
        (Some(a), Some(b)) if given.len() >= 2 => {
            // The positions with a rate in both states, so each mean is
            // over the same positions.
            let common = |s: &StateIndices, o: &StateIndices| {
                mean_of(
                    s.positions
                        .iter()
                        .filter(|v| of_six(v.position))
                        .filter(|v| {
                            o.positions
                                .iter()
                                .any(|w| w.position == v.position && w.rate_s_per_day.is_some())
                        })
                        .filter_map(|v| v.rate_s_per_day),
                )
            };
            common(a, b).zip(common(b, a)).map(|(x, y)| (y - x).abs())
        }
        _ => None,
    };
    SessionReport {
        position_lines: crate::position_line::state_lines(&states),
        states,
        isochronism,
        im,
        im_all,
        ie,
        findings,
        run_note: None,
        six_note: None,
        test_note: None,
        complication: None,
        test_positions: None,
    }
}

/// Below this share of amplitude windows that found the unlock on both
/// sides, the share is listed among the findings.
const UNLOCK_COVERAGE_LISTED: f64 = 0.6;

/// Below this many seconds measured after settling, the length is listed
/// among the findings: the "≥40 s measurement time" of Witschi's
/// *Testing Methods for Mechanical Watches* (D40e, 2025, measurement tips).
const SHORT_MEASURE_S: f64 = 40.0;

/// The sentence for a recording with no regular beat, e.g. "No regular
/// beat found (timing scatter 8.6 ms, 6.9% of a beat)", as every surface
/// states it. `bph_set` is supplied by the user, calibre or session file;
/// without it, only ms are shown, never a percent of a guessed beat. A
/// scatter of half a beat or more is no figure
/// ([`crate::beats::scatter_stated`], Norm on #2117): "No regular beat
/// found (the beats found are too scattered to time)".
pub fn no_regular_beat(jitter_us: Option<f64>, bph_set: Option<u32>) -> String {
    let j = jitter_us.filter(|j| j.is_finite());
    if j.is_some_and(|j| !crate::beats::scatter_stated(j, bph_set)) {
        return crate::beats::NO_BEAT_KEPT_TEXT.to_string();
    }
    crate::beats::no_regular_beat_text(
        j,
        bph_set.and_then(|b| crate::beats::timing_scatter_fraction(j, b)),
    )
}

/// What a recording with no regular beat has none of, said after
/// [`no_regular_beat`] or [`no_regular_beat_in`] where the readings would
/// otherwise stand (#510): "No regular beat found (…). There are no rate,
/// amplitude or beat error readings."
pub const NO_READINGS: &str = "There are no rate, amplitude or beat error readings.";

/// What a reading still waiting under 10 s says in its rate's place: that
/// the sound is too short, and [`NO_READINGS`]. Not how long its beats
/// span: no watch is heard yet, so there are none to name (#3837).
pub fn no_readings_yet() -> String {
    format!("{} {NO_READINGS}", crate::measure::waiting_text())
}

/// [`crate::measure::no_watch_text`] for a measurement, by its no-watch
/// reason ([`crate::measure::NoWatchReason::Scatter`] where it gives none).
/// One heard at another beat rate than its take's
/// ([`Measurement::heard_at_another_rate`]) says that rate instead (Hugh
/// on #2448): "Heard at 21600 bph, not at the test's beat rate".
pub fn no_regular_beat_in(m: &Measurement, bph_set: Option<u32>) -> String {
    let other = m.caveats.iter().find_map(|c| match c {
        crate::measure::Caveat::OtherRateHeard { heard, .. } => Some(*heard),
        _ => None,
    });
    if let Some(heard) = other {
        return format!("Heard at {heard} bph, not at the test's beat rate");
    }
    crate::measure::no_watch_said(&m.caveats, m.jitter_us, bph_set)
}

#[expect(
    clippy::too_many_lines,
    reason = "over the limit before it was set; split it (architecture guide, section 12)"
)]
fn findings(readings: &[Reading]) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut push = |code: &'static str, recording: usize, title: String, evidence: String| {
        out.push(Finding {
            code,
            recording: Some(recording),
            title,
            evidence,
        })
    };
    let at = |r: &Reading| {
        let w = r.wind_h.filter(|&w| w > 0.0).map_or(String::new(), |w| {
            format!(", {}", crate::reading_text::wind_words(w))
        });
        let name = r
            .label
            .rsplit(['/', '\\'])
            .find(|s| !s.is_empty())
            .unwrap_or(&r.label);
        // The whole take, "." or ". (17–77 s)", has no name to give (#3475).
        let name = match name.strip_prefix('.') {
            Some("") => "",
            Some(s) if s.starts_with(" (") => s.trim_matches([' ', '(', ')']),
            _ => name,
        };
        let of = format!("{name}{w}");
        let of = of.trim_start_matches(", ");
        let position = r.position.display_label();
        if of.is_empty() {
            position
        } else {
            format!("{position} ({of})")
        }
    };

    for (ri, r) in readings.iter().enumerate() {
        let m = &r.measurement;
        if !m.watch_heard {
            push(
                "no_regular_beat",
                ri,
                no_regular_beat_in(m, r.bph_set),
                format!("in {}; rate, amplitude and beat error are not shown", at(r)),
            );
            continue;
        }
        if let Some(c) = m.unlock_coverage.filter(|&c| c < UNLOCK_COVERAGE_LISTED) {
            let sides = match (m.amplitude_even_deg, m.amplitude_odd_deg) {
                (Some(e), Some(o)) => format!("; Tick and Tock read {e:.0}° and {o:.0}°"),
                _ => String::new(),
            };
            push(
                "unlock_unreliable",
                ri,
                format!("Unlock found in {:.0}% of windows", 100.0 * c),
                format!(
                    "{:.0}% of the {} amplitude windows in {} found the unlock on both sides; amplitude and the beat error from the unlock rest on those windows{sides}",
                    100.0 * c,
                    m.amplitude_windows,
                    at(r),
                ),
            );
        }
        if crate::analysis::Clipping::noted_fraction(m.clipped_fraction) {
            push(
                "clipping",
                ri,
                format!("Clipped on {:.1}% of beats", 100.0 * m.clipped_fraction),
                format!(
                    "{} of the {} beats in {} have a clipped sample",
                    m.clipped_beats,
                    m.beats,
                    at(r),
                ),
            );
        }
        let measured = m.measured_s();
        if measured < SHORT_MEASURE_S {
            push(
                "measurement_short",
                ri,
                format!("{measured:.0} s measured"),
                format!("{measured:.0} s measured after settling in {}", at(r)),
            );
        }
        // A sharp event once per period also shows at whole fractions of
        // it; a cycle core marks as a harmonic of another listed one is
        // reported with that one, not on its own, unless it is a wheel's
        // own line or explains more of the variation than that one does:
        // then it is reported in its own right, the mark a note.
        let harmonic_of = |c: &Cycle| harmonic_parent(r, c);
        let folded = |c: &Cycle| folded_into(r, c);
        for c in &r.cycles {
            let size = c.size_words();
            let fa = crate::longterm::false_alarm_text(c.significance, c.beyond_simulated, |s| {
                format!("{:.0e}", 10f64.powf(-s.min(300.0)))
            });
            if folded(c).is_some() {
                continue;
            }
            let harmonics: Vec<String> = r
                .cycles
                .iter()
                .filter(|h| folded(h).is_some_and(|w| std::ptr::eq(w, c)))
                .map(|h| format!("{:.2} s", h.period_s))
                .collect();
            let of = if c.wheel.is_some() {
                "the turn"
            } else {
                "its period"
            };
            let mut harmonics = if harmonics.is_empty() {
                String::new()
            } else {
                format!(
                    "; also at whole fractions of {of} ({})",
                    harmonics.join(", ")
                )
            };
            if let (Some(w), Some(h)) = (harmonic_of(c), c.harmonic_of) {
                let than = if w.explained < c.explained {
                    "weaker"
                } else {
                    "stronger"
                };
                harmonics += &format!(
                    "; at 1/{} of the {:.2} s {} cycle, a {than} line",
                    h.n, w.period_s, w.series
                );
            }
            // A sentence of its own, last in the evidence.
            if let Some(note) = c.note {
                harmonics += &format!(". {note}");
            }
            match &c.wheel {
                Some(w) => push(
                    "cycle_wheel",
                    ri,
                    format!("Regular {} change once per turn of the {w}", c.series),
                    format!(
                        "{} repeats every {:.2} s ({size}{}) in {}; false-alarm chance {fa}{harmonics}",
                        c.series,
                        c.period_s,
                        c.share_percent()
                            .map_or(String::new(), |p| format!(", {p:.0}% of the variation")),
                        at(r)
                    ),
                ),
                None if c.fraction_of.is_some() => {
                    let (w, n) = c.fraction_of.clone().unwrap();
                    push(
                        "cycle_wheel_fraction",
                        ri,
                        format!("Regular {} change at 1/{n} of the {w}'s turn", c.series),
                        format!(
                            "{} repeats every {:.2} s ({size}) in {}; false-alarm chance {fa}{harmonics}",
                            c.series,
                            c.period_s,
                            at(r)
                        ),
                    )
                }
                None => push(
                    "cycle_other",
                    ri,
                    format!("Regular {} change not tied to a listed wheel", c.series),
                    format!(
                        "{} repeats every {:.2} s ({size}) in {}; false-alarm chance {fa}{}{harmonics}",
                        c.series,
                        c.period_s,
                        at(r),
                        c.nearest_wheel
                            .as_ref()
                            .map_or(String::new(), |(w, off)| format!("; nearest is the {w}, {off:+.1}% off"))
                    ),
                ),
            }
        }
        if let Some(sh) = &r.shape {
            for (side, v) in [("Tick", &sh.even), ("Tock", &sh.odd)] {
                if let Some(q) = v.ratio13.filter(|&q| q >= 1.0) {
                    push(
                        "shape_unlock_loud",
                        ri,
                        format!("Unlocking as loud as the drop on {side}"),
                        format!(
                            "level of sound 1 to sound 3 is {q:.2} on {side} beats in {}",
                            at(r)
                        ),
                    );
                }
                let extra = v.extra_pre.len() + v.extra_post.len();
                if extra > 0 {
                    push(
                        "shape_extra_sounds",
                        ri,
                        format!("Extra sounds around the beat on {side}"),
                        format!(
                            "{} before the unlock and {} after the drop on {side} beats in {}",
                            v.extra_pre.len(),
                            v.extra_post.len(),
                            at(r)
                        ),
                    );
                }
            }
        }
    }
    if let Some(f) = clocks_differ(readings) {
        out.push(f);
    }
    out
}

/// The readings heard, when some are corrected for the sound card's clock
/// and some are not: their rates differ by the card's error as well as by
/// position, as 50 ppm is 4.32 s/d (#1896). The figures across positions
/// are only as good as the weaker clock, and the finding says so.
fn clocks_differ(readings: &[Reading]) -> Option<Finding> {
    let heard: Vec<&Reading> = readings
        .iter()
        .filter(|r| r.measurement.watch_heard)
        .collect();
    let corrected = heard.iter().filter(|r| r.measurement.calibrated).count();
    (corrected > 0 && corrected < heard.len()).then(|| Finding {
        code: "clocks_differ",
        recording: None,
        title: "Readings on different clocks".to_string(),
        evidence: format!(
            "{corrected} of the {} readings are corrected for the sound card's clock and the \
             rest are not, so the differences between them include the card's own error \
             (50 ppm is {:.2} s/d)",
            heard.len(),
            crate::clock::rate_error_s_per_day(50.0).abs(),
        ),
    })
}

/// The message for a session file's old `card_ppm`, ppm slow (#657).
pub const OLD_CARD_PPM: &str = "card_ppm is now card_ppm_fast, positive when the sound card \
     runs fast: write card_ppm_fast with the old value's sign changed";

fn refuse_card_ppm<'de, D: serde::Deserializer<'de>>(_: D) -> Result<Option<()>, D::Error> {
    Err(serde::de::Error::custom(OLD_CARD_PPM))
}

/// What a session file describes: the watch and its recordings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub watch: Option<String>,
    pub calibre: Option<String>,
    pub owner: Option<String>,
    pub bph: Option<u32>,
    #[serde(alias = "lift_angle")]
    pub lift: Option<f64>,
    /// Whether the accompanying lift was supplied rather than assumed.
    /// Absent metadata retains each reader's legacy inference.
    pub lift_known: Option<bool>,
    pub escape_teeth: Option<u32>,
    /// The escapement the take is read for (`"co-axial"` or `"swiss
    /// lever"`), over its calibre's (#2313,
    /// [`crate::escapement::Escapement::setting`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escapement: Option<crate::escapement::Escapement>,
    /// The filter the beats were read through while it was recorded, and
    /// are read through again (`"v2"`, #3015). Absent is off: a take
    /// kept before it reads as it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_whine: Option<crate::whine::UsbWhine>,
    /// More wheels to name in the cycle search, as name = seconds per
    /// turn, e.g. { "third wheel" = 450.0 }.
    #[serde(default)]
    pub wheels: std::collections::BTreeMap<String, f64>,
    /// Read and ignored: session files written before schema /2 named a
    /// tolerance class here.
    #[serde(default, skip_serializing)]
    pub tolerance: Option<serde::de::IgnoredAny>,
    /// Seconds to skip at the start of each recording while the watch
    /// settles after a position change (Witschi: 20 s).
    pub settle_s: Option<f64>,
    /// Seconds to measure after settling (default: the rest of the recording).
    pub measure_s: Option<f64>,
    /// A known sound-card error for recordings with no clock log: ppm fast
    /// (negative: slow), as [`crate::clock::card_scale`] defines it.
    #[serde(rename = "card_ppm_fast")]
    pub card_ppm: Option<f64>,
    /// Refused: session files written before #657 gave the error as
    /// `card_ppm`, ppm slow. A file that still does is not read, so a
    /// saved take never changes meaning unseen.
    #[serde(
        default,
        rename = "card_ppm",
        deserialize_with = "refuse_card_ppm",
        skip_serializing
    )]
    pub old_card_ppm: Option<()>,
    /// Run the beat-shape measurement on each recording (default true).
    pub shape: Option<bool>,
    /// Run the periodic-change search on each recording (default true).
    pub cycles: Option<bool>,
    pub notes: Option<String>,
    /// Read and ignored, as `tolerance` is.
    #[serde(default, skip_serializing)]
    pub limits: Option<serde::de::IgnoredAny>,
    #[serde(default, rename = "recording")]
    pub recordings: Vec<RecordingEntry>,
    /// True where `recordings` are only some of its session file's, those of
    /// one sound file: each is still read as one of several
    /// ([`Manifest::lists_several`], #4011). Never in the file.
    #[serde(skip)]
    pub cut_down: bool,
    /// False for a take kept as its analysis alone, with no sound: its
    /// beats are read from `analysis/` (see [`crate::analysis_take`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<bool>,
    /// The positions as recorded, where painting with the app's Position
    /// Brush changed them: one entry per stretch, as the recordings list
    /// them. The app reads them to bring the recorded positions back;
    /// readings take the positions from `recording`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recorded: Vec<RecordedPosition>,
    /// The Test Plan run this take is a step of, and which step (#3062):
    /// the Takes list groups a run's takes by it. Absent: no plan made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_run: Option<crate::plan::PlanLink>,
    /// To where the take's sound is whole, seconds, where an hour is gone
    /// from its start or its middle: set as the session file is read
    /// ([`crate::recorder::keep_placed`]), never in it.
    #[serde(skip)]
    pub placed_to_s: Option<f64>,
}

/// One stretch in one position as recorded, before any painting.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordedPosition {
    pub position: String,
    /// Start, once settled after the change of position, seconds into the
    /// sound; left out means its start.
    pub start_s: Option<f64>,
    /// End, seconds into the sound; left out means its end.
    pub end_s: Option<f64>,
    /// The recording it is of, as its `[[recording]]` entries name it,
    /// where the session file lists others too (#3961); left out, it is of
    /// whichever is opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

impl Manifest {
    /// Whether what `e` lists is of sound after an hour that is gone
    /// ([`Self::placed_to_s`]), so what it is of isn't known.
    pub fn sound_gone(&self, e: &RecordingEntry) -> bool {
        crate::take::names_whole_folder(&e.file)
            && (self.placed_to_s).is_some_and(|to| e.start_s.unwrap_or(0.0) >= to)
    }

    /// Whether its session file lists more than one recording, also where
    /// only one sound file's are kept here ([`Manifest::cut_down`]).
    pub fn lists_several(&self) -> bool {
        self.cut_down || self.recordings.len() > 1
    }

    /// Check the four persisted analysis scalars at a manifest consumption
    /// boundary. Parsing, construction and serialization do not call this.
    /// Valid fields keep their values and precedence; no watch ranges are added.
    /// Each refusal names the field, its range and the value found.
    pub fn validate_analysis_inputs(&self) -> Result<(), String> {
        if let Some(value) = self.bph {
            crate::input_domain::bph(u64::from(value))
                .map_err(|e| format!("bph: {e}, not {value}"))?;
        }
        if let Some(value) = self.lift {
            crate::input_domain::lift_deg(value).map_err(|e| format!("lift: {e}, not {value}"))?;
        }
        if let Some(value) = self.escape_teeth {
            crate::input_domain::escape_teeth(value)
                .map_err(|e| format!("escape_teeth: {e}, not {value}"))?;
        }
        if let Some(value) = self.card_ppm {
            crate::input_domain::card_ppm(value)
                .map_err(|e| format!("card_ppm_fast: {e}, not {value}"))?;
        }
        Ok(())
    }
}

/// One recording in a session file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordingEntry {
    /// A WAV or FLAC file, or a folder of segment files read as one
    /// recording, relative to the session file.
    pub file: String,
    /// Position name, e.g. "CH", "DU", "6H", "crown left". Guessed from
    /// the file name when left out.
    pub position: Option<String>,
    /// Hours since the watch was fully wound; 0 or left out means full.
    pub wind_h: Option<f64>,
    pub date: Option<String>,
    /// Clock log for this recording (see docs/reference/long-runs.md).
    pub clock: Option<String>,
    /// Start of this reading, seconds into the file or folder; left out
    /// means its start. With `end_s`, one continuous take that moved
    /// through several positions is listed once per position.
    pub start_s: Option<f64>,
    /// End of this reading, seconds into the file or folder; left out
    /// means its end.
    pub end_s: Option<f64>,
    pub settle_s: Option<f64>,
    pub measure_s: Option<f64>,
    /// Stretches left out of the readings by hand, as `[start, end]` pairs
    /// in seconds into the file or folder, such as a bump of the stand:
    /// `masked = [[600.0, 612.5]]`. They are cut out like breaks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub masked: Vec<[f64; 2]>,
    pub notes: Option<String>,
    pub reference: Option<Reference>,
    /// The Complication Test's stretch this entry is, `"off"` or `"on"`
    /// (#1620): a take keeps its test's three stretches so they are read
    /// again when it is opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub complication: Option<String>,
    /// The stand's notes on this reading as finished words, one to a line
    /// (#3053): read ([`crate::stand::note::in_entries`]), never written
    /// now. A take keeps them as facts in its `session.json`, as builds
    /// before v1.3 refuse a session file with this key (#3801).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand_note: Option<String>,
    /// A fault confirmed at the bench, on a corpus holdout take:
    /// `fault = { id = "unlock_too_strong", side = "Tick", source = "bench: ..." }`.
    /// Left out, the recording is of a healthy watch.
    pub fault: Option<KnownFault>,
}

/// A fault a recording is known to show, and how it was confirmed.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownFault {
    /// One of the fault ids `analyze` reports in `faults[]`.
    pub id: String,
    /// Tick, Tock or both; left out, either side counts.
    pub side: Option<String>,
    /// How the fault was confirmed, e.g. "bench: ...".
    pub source: Option<String>,
}

#[cfg(test)]
mod manifest_input_tests {
    use super::*;

    /// A session file written before #657 gave the card's error as
    /// `card_ppm`, ppm slow: it is refused, saying how to write it now,
    /// rather than read with its meaning turned over.
    #[test]
    fn an_old_card_ppm_is_refused_with_how_to_write_it() {
        let e = toml::from_str::<Manifest>("card_ppm = 19.3\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains(OLD_CARD_PPM), "{e}");
        let m: Manifest = toml::from_str("card_ppm_fast = -19.3\n").unwrap();
        assert_eq!(m.card_ppm, Some(-19.3));
        let text = toml::to_string(&m).unwrap();
        assert!(text.contains("card_ppm_fast = -19.3"), "{text}");
    }

    /// A window belongs to the stretch holding its midpoint, the start in
    /// and the end out, so two stretches that meet share none (#632).
    #[test]
    fn a_window_belongs_to_the_one_stretch_holding_its_midpoint() {
        let w = |a: f64| AmplitudeWindow {
            start_s: a,
            end_s: a + 2.0,
            even_deg: None,
            odd_deg: None,
            beat_error_ms: None,
            beat_error_unlock_ms: None,
            even_unlock_ms: None,
            odd_unlock_ms: None,
            even_drop_ms: None,
            odd_drop_ms: None,
            extra: None,
            sound_1: [f32::NAN; 2],
        };
        // Midpoint 11 s: in 10..20 and 11..12, not 0..11 or 12..20.
        assert!(window_in(&w(10.0), 10.0, 20.0));
        assert!(window_in(&w(10.0), 11.0, 12.0));
        assert!(!window_in(&w(10.0), 0.0, 11.0));
        assert!(!window_in(&w(10.0), 12.0, 20.0));
        // Half in, half out: in the stretch holding its middle only.
        assert!(window_in(&w(9.5), 10.0, 20.0));
        assert!(!window_in(&w(8.5), 10.0, 20.0));
        assert!(!window_in(&w(19.0), 10.0, 20.0));
        assert!(window_in(&w(19.0), 20.0, 30.0));
    }

    #[test]
    fn no_regular_beat_without_a_set_rate_keeps_only_the_scatter_in_ms() {
        assert_eq!(
            no_regular_beat(Some(8600.0), None),
            "No regular beat found (timing scatter 8.6 ms)"
        );
        assert_eq!(
            crate::measure::no_watch_text(
                crate::measure::NoWatchReason::Scatter,
                Some(8600.0),
                None
            ),
            no_regular_beat(Some(8600.0), None)
        );
    }

    /// With no timing scatter the sentence is beats.rs's own, as with one.
    #[test]
    fn no_regular_beat_is_the_one_sentence_without_a_scatter() {
        let none = crate::beats::no_regular_beat_text(None, None);
        assert_eq!(no_regular_beat(None, Some(28800)), none);
        assert_eq!(no_regular_beat(Some(f64::NAN), Some(28800)), none);
        assert_eq!(
            no_regular_beat(Some(8600.0), Some(28800)),
            "No regular beat found (timing scatter 8.6 ms, 6.9% of a beat)"
        );
    }

    #[test]
    fn a_stored_shape_missing_an_optional_field_reads_it_as_not_measured() {
        // As an analysis-only take saved before an `Option` field existed
        // would hold it: the field reads as none, and nothing else changes.
        let mut v = serde_json::json!({
            "measured_s": 30.0,
            "even": {
                "i12_ms": 2.5, "i13_ms": 6.0, "ratio13": 0.4, "ratio23": 0.7,
                "noise_ratio": 0.1, "sound1_found": 0.9,
                "extra_pre": [[1.5, 0.2]], "extra_post": [],
            },
        });
        v["odd"] = v["even"].clone();
        v["odd"].as_object_mut().unwrap().remove("ratio23");
        let s: ShapeSummary = serde_json::from_value(v).unwrap();
        assert_eq!(s.odd.ratio23, None);
        assert_eq!(s.even.ratio23, Some(0.7));
        assert_eq!(s.odd.sound1_found, 0.9);
        assert_eq!(s.odd.extra_pre, vec![(1.5, 0.2)]);
        // A field that is not an `Option` is never filled in.
        let mut w = serde_json::to_value(&s).unwrap();
        w["odd"].as_object_mut().unwrap().remove("sound1_found");
        assert!(serde_json::from_value::<ShapeSummary>(w).is_err());
    }

    #[test]
    fn consumed_manifest_domains_reject_invalid_scalars() {
        let invalid = Manifest {
            bph: Some(0),
            ..Default::default()
        };
        assert!(invalid
            .validate_analysis_inputs()
            .unwrap_err()
            .starts_with("bph:"));
        let invalid = Manifest {
            escape_teeth: Some(0),
            ..Default::default()
        };
        assert!(invalid
            .validate_analysis_inputs()
            .unwrap_err()
            .starts_with("escape_teeth:"));
        for value in [
            0.0,
            -0.0,
            -1.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
            9.99,
            90.01,
            f64::MAX,
        ] {
            let invalid = Manifest {
                lift: Some(value),
                ..Default::default()
            };
            assert!(invalid
                .validate_analysis_inputs()
                .unwrap_err()
                .starts_with("lift:"));
        }
        for value in [
            1_000_000.0,
            1_000_001.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            let invalid = Manifest {
                card_ppm: Some(value),
                ..Default::default()
            };
            assert!(invalid
                .validate_analysis_inputs()
                .unwrap_err()
                .starts_with("card_ppm_fast:"));
        }
    }

    #[test]
    fn consumed_manifest_domains_preserve_defaults_valid_extremes_and_context() {
        Manifest::default().validate_analysis_inputs().unwrap();
        for value in [10.0, 52.0, 90.0] {
            for ppm in [999_999.999_999_999_9, 12.5, 0.0, -0.0, -12.5, -f64::MAX] {
                let m = Manifest {
                    bph: Some(72_000),
                    lift: Some(value),
                    lift_known: Some(false),
                    escape_teeth: Some(u32::MAX),
                    card_ppm: Some(ppm),
                    calibre: Some("Unknown descriptive label".into()),
                    ..Default::default()
                };
                let before = serde_json::to_value(&m).unwrap();
                m.validate_analysis_inputs().unwrap();
                assert_eq!(
                    serde_json::to_value(&m).unwrap(),
                    before,
                    "validation must not normalize values/context"
                );
            }
        }
        // Consumption validation is explicit, not a Deserialize/Serialize hook.
        let m: Manifest = serde_json::from_str("{\"bph\":0,\"lift\":0}").unwrap();
        assert!(m.validate_analysis_inputs().is_err());
        assert_eq!(serde_json::to_value(&m).unwrap()["bph"], 0);
        let orphan: Manifest =
            serde_json::from_str("{\"lift_known\":true,\"calibre\":\"label\",\"settle_s\":-1}")
                .unwrap();
        orphan.validate_analysis_inputs().unwrap();
        assert_eq!(orphan.lift, None); // Context and interval policy are unchanged.
    }
}

#[cfg(test)]
mod beat_error_tests {
    use super::*;

    /// A take whose unlock is never found gives its beat error from the
    /// drop, signed as the drop gives it; one whose unlock is heard gives
    /// the unlock's, with the same sign.
    #[test]
    fn a_take_whose_unlock_is_never_found_gives_the_drops_beat_error() {
        let read = |audio: crate::audio::Audio| {
            let log = crate::stream::analyze_samples(
                &audio.samples,
                audio.sample_rate,
                &crate::stream::StreamConfig::default(),
            );
            measure(&log, None, 0.0, f64::INFINITY)
        };
        let m = read(crate::synth::unlock_unheard(60.0, 0.8));
        assert_eq!(m.beat_error_unlock_ms, None, "the unlock is never found");
        let drop = m.beat_error_ms.expect("the drop's beat error");
        assert_eq!(m.beat_error_signed(), Some(drop));
        assert_eq!(m.beat_error(), Some(drop.abs()));
        assert!((drop - 0.8).abs() < 0.05, "{drop}");
        let heard = read(crate::synth::generate(
            &crate::synth::SynthConfig {
                duration_s: 60.0,
                beat_error_ms: 0.8,
                ..Default::default()
            },
            |_| 250.0,
            |_| 0.0,
        ));
        let unlock = heard.beat_error_unlock_ms.expect("the unlock's beat error");
        assert_eq!(heard.beat_error_signed(), Some(unlock));
        assert_eq!(unlock.signum(), drop.signum(), "{unlock} and {drop}");
    }
}

#[cfg(test)]
mod beat_error_source_tests {
    use crate::{analyze, audio, library, power_reserve, session, stream, synth, AnalysisConfig};
    use serde_json::Value;

    fn check(audio: audio::Audio, source: &str) {
        let log = stream::analyze_samples(
            &audio.samples,
            audio.sample_rate,
            &stream::StreamConfig::default(),
        );
        let measurement = session::measure(&log, None, 0.0, log.duration_s);
        let mut summary = analyze(&audio, &AnalysisConfig::default()).summary;
        let hours = power_reserve::hours(&log, None, &[], &[], 0.0, log.duration_s);
        let dir = std::env::temp_dir().join(format!("tg-source-{source}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        audio::write_wav(&dir.join("take.wav"), &audio).unwrap();
        std::fs::write(
            dir.join("session.toml"),
            "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\n",
        )
        .unwrap();
        let kept = library::reading(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        old_reading(&kept);
        old_reading(&hours[0]);
        for (name, value) in [
            ("measurement", serde_json::to_value(&measurement).unwrap()),
            ("summary", serde_json::to_value(&summary).unwrap()),
            ("hour", serde_json::to_value(&hours[0]).unwrap()),
            ("library", serde_json::to_value(&kept).unwrap()),
        ] {
            assert_eq!(value["beat_error_source"], source, "{name}");
            let drop = value["caveats"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["code"] == "beat_error_from_drop");
            assert_eq!(drop, source == "drop", "{name}");
        }
        summary.withhold_readings();
        let withheld = serde_json::to_value(summary).unwrap();
        assert_eq!(withheld.get("beat_error_source"), Some(&Value::Null));
        assert!(withheld["caveats"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| { c["code"] != "beat_error_from_drop" }));
    }

    fn old_reading<T: serde::Serialize + serde::de::DeserializeOwned>(reading: &T) {
        let mut old = serde_json::to_value(reading).unwrap();
        let fields = old.as_object_mut().unwrap();
        fields.remove("beat_error_source");
        fields.remove("caveats");
        let restored: T = serde_json::from_value(old).unwrap();
        let restored = serde_json::to_value(restored).unwrap();
        assert_eq!(restored.get("beat_error_source"), Some(&Value::Null));
        assert_eq!(restored["caveats"], serde_json::json!([]));
    }

    #[test]
    fn unlock_source_travels_with_direct_readings() {
        check(
            synth::generate(
                &synth::SynthConfig {
                    duration_s: 30.0,
                    beat_error_ms: 0.8,
                    seed: 658,
                    ..Default::default()
                },
                |_| 250.0,
                |_| 0.0,
            ),
            "unlock",
        );
    }

    #[test]
    fn unheard_unlock_uses_drop_with_a_factual_caveat() {
        check(synth::unlock_unheard(30.0, 0.8), "drop");
    }
}

/// The `used` rate windows, of those of their grid (length and step)
/// from `from` to `to` (true time) that are clear of `to_read`'s holes.
pub(crate) fn rate_coverage(
    to_read: &Cuts,
    beats: &[Beat],
    used: usize,
    (from, to): (f64, f64),
    (window_s, step_s): (f64, f64),
) -> crate::confidence::Coverage {
    let windows_in_span = beats.first().map_or(0, |b| {
        let t0 = crate::clean::lay_from(b.time, from, step_s);
        crate::clean::nominal_windows(t0, to, window_s, step_s)
            .filter(|&(a, b)| to_read.clear(a, b))
            .count()
    });
    crate::confidence::Coverage {
        windows_used: used,
        windows_in_span,
    }
}

/// The windows each figure was read from, of those of its grid from `from`
/// to `to` (true time) that are clear of `to_read`'s holes; `amp` with its
/// cells ([`window_cells`]).
fn reading_coverage(
    to_read: &Cuts,
    beats: &[Beat],
    rate: &[WindowFit],
    (amp, amp_total): (&[&AmplitudeWindow], usize),
    (from, to): (f64, f64),
    source: Option<BeatErrorSource>,
) -> crate::confidence::FigureCoverage {
    use crate::confidence::{Coverage, FigureCoverage};
    let grid = (RATE_WINDOW_S, RATE_WINDOW_STEP_S);
    FigureCoverage {
        rate: rate_coverage(to_read, beats, rate.len(), (from, to), grid),
        amplitude: Coverage {
            windows_used: amp.iter().filter(|w| w.mean().is_some()).count(),
            windows_in_span: amp_total,
        },
        beat_error: Coverage {
            windows_used: amp
                .iter()
                .filter(|w| match source {
                    Some(BeatErrorSource::Unlock) => w.beat_error_unlock_ms.is_some(),
                    Some(BeatErrorSource::Drop) => w.beat_error_ms.is_some(),
                    None => false,
                })
                .count(),
            windows_in_span: amp_total,
        },
    }
}

#[cfg(test)]
mod reading_coverage_tests {
    use super::*;

    fn log() -> BeatLog {
        let cfg = crate::synth::SynthConfig {
            duration_s: 60.0,
            seed: 645,
            ..Default::default()
        };
        let audio = crate::synth::generate(&cfg, |_| 270.0, |_| 0.0);
        let mut log =
            crate::stream::analyze_samples(&audio.samples, audio.sample_rate, &Default::default());
        // Exact beat spacing makes both sides of a mask use the same rate grid.
        for (i, beat) in log.beats.iter_mut().enumerate() {
            beat.time = i as f64 * 3600.0 / log.bph as f64;
            beat.index = i as i64;
        }
        // A little scatter so the windows have noise to give a ± from (a
        // scatter of exactly 0 gives none, #1898): sizes 1 to 5 tenths,
        // each once up and once down, so the median of the windows is
        // still 270° and 0.4 ms.
        for (i, w) in log.amplitude_windows.iter_mut().enumerate() {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            let d = sign * 0.2 * (1 + (i / 2) % 5) as f64;
            w.even_deg = Some(270.0 + 0.5 * d);
            w.odd_deg = Some(270.0 + 0.5 * d);
            w.beat_error_unlock_ms = Some(0.4 + 0.01 * d);
        }
        log
    }

    fn thin(log: &mut BeatLog, keep: usize) {
        for w in log.amplitude_windows.iter_mut().skip(keep) {
            w.even_deg = None;
            w.odd_deg = None;
            w.beat_error_unlock_ms = None;
        }
    }

    /// [`log`] laid end to end `times` times, beats and windows alike.
    fn long_log(times: usize) -> BeatLog {
        let one = log();
        let span = 60.0;
        let n = one.beats.len() as i64;
        let mut long = one.clone();
        long.beats.clear();
        long.amplitude_windows.clear();
        for k in 0..times {
            let dt = k as f64 * span;
            long.beats.extend(one.beats.iter().map(|b| Beat {
                time: b.time + dt,
                index: b.index + k as i64 * n,
                ..*b
            }));
            long.amplitude_windows
                .extend(one.amplitude_windows.iter().map(|w| AmplitudeWindow {
                    start_s: w.start_s + dt,
                    end_s: w.end_s + dt,
                    ..w.clone()
                }));
        }
        long.duration_s = span * times as f64;
        long
    }

    /// A short reading borrows for its ± up to an hour back or on, and no
    /// further (#3937): with everything nearer masked, each figure has its
    /// ± while the hour's far end still holds the values it lacks, and
    /// none once it doesn't, though the sound runs on past the hour.
    #[test]
    fn a_reading_borrows_from_within_an_hour_and_no_further() {
        let mut log = long_log(180);
        for b in &mut log.beats {
            b.time += 1e-4 * (0.63 * b.time).sin();
        }
        // Which of a `span_s` reading's rate, amplitude and beat error
        // have a ±, the only other sound starting `far` s off, on one side.
        let given = |span_s: f64, far: f64, back: bool| {
            let (from, to) = (5400.0, 5400.0 + span_s);
            let mask = if back {
                [(from - far, from), (to, log.duration_s)]
            } else {
                [(0.0, from), (to, to + far)]
            };
            let c = measure_masked(&log, None, &[], &mask, from, to)
                .confidence
                .expect("a watch heard");
            [c.rate.se, c.amplitude.se, c.beat_error.se].map(|se| se.is_some())
        };
        for back in [true, false] {
            // 60 s lacks 24 of the rate's 30 values: about 240 s of sound.
            assert!(given(60.0, 3350.0, back)[0], "back {back}");
            assert!(!given(60.0, 3365.0, back)[0], "back {back}");
            // 20 s lacks 20 of the others' 30: 40 s of sound.
            assert_eq!(given(20.0, 3555.0, back)[1..], [true; 2], "back {back}");
            assert_eq!(given(20.0, 3570.0, back)[1..], [false; 2], "back {back}");
        }
    }

    fn amplitude_caveat(m: &Measurement) -> Option<(usize, usize)> {
        m.caveats.iter().find_map(|c| match c {
            crate::measure::Caveat::ReadingWindows {
                reading: crate::confidence::Figure::Amplitude,
                windows_used,
                windows_in_span,
            } => Some((*windows_used, *windows_in_span)),
            _ => None,
        })
    }

    /// The YM42 run-down's hour 56 in small (#1439): over 10 minutes, four
    /// in five unlock windows read about −5 ms and the rest the watch's
    /// +0.6 ms. The unlock beat error is withheld, the drop's is shown, and
    /// the caveat says the unlock was inconsistent, with no ± for it.
    #[test]
    fn an_inconsistent_unlock_falls_back_to_the_drop() {
        use crate::measure::{Caveat, DropWhy};
        let mut log = long_log(10);
        for (i, w) in log.amplitude_windows.iter_mut().enumerate() {
            let k = i as f64 * 0.001;
            w.beat_error_unlock_ms = Some(if i % 5 == 4 { 0.6 + k } else { -5.0 - k });
        }
        let m = measure(&log, None, 0.0, 600.0);
        assert_eq!(m.beat_error_unlock_ms, None);
        assert_eq!(m.beat_error_source, Some(BeatErrorSource::Drop));
        assert!(m.beat_error_ms.is_some());
        assert!(m.caveats.contains(&Caveat::BeatErrorFromDrop {
            why: DropWhy::UnlockInconsistent
        }));
        assert_eq!(m.confidence.unwrap().beat_error.se, None);
        // Its windows' own values, consistent, keep the unlock.
        for (i, w) in log.amplitude_windows.iter_mut().enumerate() {
            w.beat_error_unlock_ms = Some(0.6 + i as f64 * 0.001);
        }
        let m = measure(&log, None, 0.0, 600.0);
        assert_eq!(m.beat_error_source, Some(BeatErrorSource::Unlock));
    }

    /// Power Reserve's last hour of the YM42 65 h take (#1429): 2 stray
    /// windows of an hour's 1,800 give no amplitude and no unlock beat
    /// error, and the reading still says how many windows it had.
    #[test]
    fn two_windows_of_an_hour_give_no_amplitude() {
        let mut log = long_log(60);
        thin(&mut log, 2);
        let m = measure(&log, None, 0.0, 3600.0);
        assert_eq!(m.coverage.amplitude.windows_in_span, 1800);
        assert_eq!(m.amplitude_deg, None);
        assert_eq!(m.amplitude_even_deg, None);
        assert_eq!(m.amplitude_odd_deg, None);
        assert_eq!(m.amplitude_p05, None);
        assert_eq!(m.beat_error_unlock_ms, None);
        assert_ne!(m.beat_error_source, Some(BeatErrorSource::Unlock));
        let c = m.confidence.unwrap();
        assert_eq!(c.amplitude.se, None);
        assert_eq!(c.beat_error.se, None);
        assert_eq!(amplitude_caveat(&m), Some((2, 1800)));
    }

    /// The share floor: under 10% of the hour's 1,800 windows (180) no
    /// amplitude; at 10% it stands, with its coverage caveat.
    #[test]
    fn an_hour_reads_its_amplitude_from_a_tenth_of_its_windows() {
        for (keep, read) in [(179, false), (180, true)] {
            let mut log = long_log(60);
            thin(&mut log, keep);
            let m = measure(&log, None, 0.0, 3600.0);
            assert_eq!(m.amplitude_deg.is_some(), read, "{keep} windows");
            assert_eq!(m.beat_error_unlock_ms.is_some(), read, "{keep} windows");
            // A withheld figure has no ± either (#1429).
            let c = m.confidence.unwrap();
            assert_eq!(c.amplitude.se.is_some(), read, "{keep} windows");
            assert_eq!(c.beat_error.se.is_some(), read, "{keep} windows");
            assert_eq!(amplitude_caveat(&m), Some((keep, 1800)));
        }
    }

    /// In a minute's 30 windows, 10% is 3: 2 give no amplitude, 3 do.
    #[test]
    fn a_minute_reads_its_amplitude_from_three_windows() {
        for (keep, read) in [(2, false), (3, true)] {
            let mut log = log();
            thin(&mut log, keep);
            let m = measure(&log, None, 0.0, 60.0);
            assert_eq!(m.amplitude_deg.is_some(), read, "{keep} windows");
        }
    }

    /// A withheld figure gives no ± (#1429): `floor_confidence` clears
    /// the amplitude's and the unlock beat error's, and keeps the rate's.
    #[test]
    fn a_withheld_figure_has_no_uncertainty() {
        let mut c = crate::confidence::Confidence::new(Some(0.1), Some(2.0), Some(0.01));
        WindowFigures {
            amplitude_deg: Some(270.0),
            beat_error_unlock_ms: Some(0.4),
            ..Default::default()
        }
        .floor_confidence(&mut c);
        assert_eq!(
            (c.rate.se, c.amplitude.se, c.beat_error.se),
            (Some(0.1), Some(2.0), Some(0.01))
        );
        WindowFigures::default().floor_confidence(&mut c);
        assert_eq!(
            (c.rate.se, c.amplitude.se, c.beat_error.se),
            (Some(0.1), None, None)
        );
    }

    /// `analyze` takes the same floor (#1429).
    #[test]
    fn floor_figures_withholds_each_figure_on_its_own_count() {
        let log = log();
        let mut wins: Vec<AmplitudeWindow> = log.amplitude_windows.clone();
        // Tock read in 2 windows of 30, Tick in all.
        for w in wins.iter_mut().skip(2) {
            w.odd_deg = None;
        }
        let refs: Vec<&AmplitudeWindow> = wins.iter().collect();
        let f = floor_figures(window_figures(&refs, false), &refs, 30);
        assert_eq!(f.amplitude_odd_deg, None);
        assert_eq!(f.amplitude_deg, None);
        assert_eq!(f.amplitude_even_deg, Some(270.0));
        assert!(f.beat_error_unlock_ms.is_some());
    }

    /// Where the floor takes the unlock beat error away, the reason is that
    /// of the windows that gave none, not the one or two that did (#3818).
    #[test]
    fn a_beat_error_floored_away_says_why_the_rest_gave_none() {
        use crate::measure::DropWhy;
        let mut wins: Vec<AmplitudeWindow> = log().amplitude_windows.clone();
        for w in &mut wins[2..] {
            (w.even_deg, w.odd_deg) = (None, None);
            w.beat_error_unlock_ms = None;
        }
        let floored = |wins: &[AmplitudeWindow], cells: usize| {
            let refs: Vec<&AmplitudeWindow> = wins.iter().collect();
            floor_figures(window_figures(&refs, false), &refs, cells)
        };
        let f = floored(&wins, 30);
        assert_eq!(f.beat_error_unlock_ms, None);
        assert_eq!(f.drop_why(), DropWhy::UnlockNotFound);
        for w in &mut wins[2..] {
            (w.even_unlock_ms, w.odd_unlock_ms) = (Some(-10.0), Some(-10.0));
            (w.even_drop_ms, w.odd_drop_ms) = (Some(0.0), Some(0.0));
            w.edit_extra(|x| x.sides_disagree = true);
        }
        let f = floored(&wins, 30);
        assert_eq!(f.beat_error_unlock_ms, None);
        assert_eq!(f.drop_why(), DropWhy::SidesDisagree);
        // Enough windows for a figure: no reason for none.
        let f = floored(&wins, 10);
        assert!(f.beat_error_unlock_ms.is_some() && !f.sides_disagree);
    }

    #[test]
    fn missing_measurements_count_against_window_coverage() {
        let mut log = log();
        thin(&mut log, 5);
        let m = measure(&log, None, 0.0, 60.0);
        assert_eq!(m.coverage.amplitude.windows_used, 5);
        assert_eq!(m.coverage.amplitude.windows_in_span, 30);
        assert!(m.caveats.iter().any(|c| matches!(c,
            crate::measure::Caveat::ReadingWindows { reading, windows_used: 5, windows_in_span: 30 }
                if *reading == crate::confidence::Figure::Amplitude)));
    }

    #[test]
    fn two_measured_windows_have_no_uncertainty() {
        let mut log = log();
        thin(&mut log, 2);
        let m = measure(&log, None, 0.0, 60.0);
        assert_eq!(m.coverage.amplitude.windows_used, 2);
        let c = m.confidence.unwrap();
        assert_eq!(c.amplitude.se, None);
        assert_eq!(c.beat_error.se, None);
    }

    #[test]
    fn full_window_coverage_has_no_thin_caveat() {
        let log = log();
        let m = measure(&log, None, 0.0, 60.0);
        assert_eq!(m.coverage.amplitude.windows_used, 30);
        assert_eq!(m.coverage.amplitude.windows_in_span, 30);
        assert_eq!(
            m.coverage.rate.windows_used,
            m.coverage.rate.windows_in_span
        );
        assert_eq!(
            m.coverage.beat_error.windows_used,
            m.coverage.beat_error.windows_in_span
        );
        assert!(m.confidence.unwrap().amplitude.se.is_some());
        assert!(!m
            .caveats
            .iter()
            .any(|c| matches!(c, crate::measure::Caveat::ReadingWindows { .. })));
    }

    /// A stretch whose first beat falls just after a tiling point lays its
    /// rate windows from that point, and counts its span from it too, so
    /// none is used that the span does not hold (#636).
    #[test]
    fn rate_coverage_counts_the_windows_laid_from_the_stretchs_start() {
        let mut log = log();
        for b in &mut log.beats {
            b.time += 0.3;
        }
        let m = measure(&log, None, 0.0, 60.0);
        assert_eq!(m.coverage.rate.windows_used, 11);
        assert_eq!(m.coverage.rate.windows_in_span, 11);
    }

    /// The cells a stretch takes in are counted on the sound's own clock,
    /// where the windows are laid (#3938): on a sound card well off true
    /// time, its ends on true time would take in another number of cells,
    /// one of which no window could fill.
    #[test]
    fn coverage_counts_cells_on_the_sounds_own_clock() {
        let log = log();
        let k = 1.0 + 0.005;
        let pairs: Vec<(f64, f64)> = (0..=6)
            .map(|i| {
                let t = i as f64 * 10.0;
                (t, 1.79e9 + t * k)
            })
            .collect();
        let clock = ClockFit::new(&pairs).unwrap();
        let map = crate::longrun::true_time(Some(&clock), &[]);
        let (from, to) = (map(10.0), map(40.9));
        let cells = |a: f64, b: f64| {
            (0..40)
                .filter(|c| (a..b).contains(&(2.0 * *c as f64 + 1.0)))
                .count()
        };
        assert_ne!(
            cells(from, to),
            cells(10.0, 40.9),
            "the test needs ends that differ"
        );
        let c = measure(&log, Some(&clock), 10.0, 40.9).coverage.amplitude;
        assert_eq!((c.windows_used, c.windows_in_span), (15, 15));
    }

    /// A stretch from the middle of a cell takes the cell in where its
    /// middle lies inside.
    #[test]
    fn a_stretch_takes_in_the_cell_it_starts_in() {
        let cells = |from: f64| window_cells(&Cuts::none(), 60.0, 2.0, from, from + 10.0);
        assert_eq!([10.0, 10.5, 11.0, 11.5].map(cells), [5; 4]);
    }

    /// The clock of a sound card `ppm` slow, over [`log`]'s minute.
    fn off_by(ppm: f64) -> ClockFit {
        let at = |t: f64| (t, 1.79e9 + t * (1.0 + ppm * 1e-6));
        let pairs: Vec<_> = (0..=6).map(|i| at(f64::from(i) * 10.0)).collect();
        ClockFit::new(&pairs).unwrap()
    }

    /// Whatever the sound card's error, a stretch uses no more windows than
    /// it could hold, a window with its middle on the edge where two
    /// stretches meet counts in one of them, and a mask or a pause takes the
    /// same windows from both counts (#3938): with every window read, all of
    /// them are used.
    #[test]
    fn every_window_read_is_used_of_as_many_whatever_the_clock() {
        let log = log();
        for ppm in [-200.0, -20.0, 0.0, 20.0, 200.0] {
            let clock = off_by(ppm);
            let paused = Break {
                audio_s: 27.0,
                gap_s: 60.0,
            };
            for (breaks, masked) in [
                (vec![], vec![]),
                (vec![], vec![(24.0, 31.0)]),
                (vec![paused], vec![]),
            ] {
                let used = |from, to| {
                    let m = measure_masked(&log, Some(&clock), &breaks, &masked, from, to);
                    let c = m.coverage.amplitude;
                    let at = format!("{from} to {to} at {ppm} ppm, {breaks:?} {masked:?}");
                    assert_eq!(c.windows_used, c.windows_in_span, "{at}");
                    c.windows_used
                };
                for meet in [21.0, 22.0, 33.0, 40.0] {
                    let parts = used(11.0, meet) + used(meet, 51.0);
                    assert_eq!(parts, used(11.0, 51.0), "met at {meet}, {ppm} ppm");
                }
            }
        }
    }

    /// One window read of eleven gives no amplitude and no unlock beat
    /// error, whichever way the sound card is off (#3938): at 20 ppm slow it
    /// was counted as one of ten and shown.
    #[test]
    fn the_floor_on_the_windows_read_does_not_move_with_the_clock() {
        let mut log = log();
        for (i, w) in log.amplitude_windows.iter_mut().enumerate() {
            if i != 8 {
                (w.even_deg, w.odd_deg, w.beat_error_unlock_ms) = (None, None, None);
            }
        }
        for ppm in [-20.0, 0.0, 20.0] {
            let m = measure(&log, Some(&off_by(ppm)), 11.0, 32.0);
            let c = m.coverage.amplitude;
            assert_eq!((c.windows_used, c.windows_in_span), (1, 11), "{ppm} ppm");
            assert_eq!(m.amplitude_deg, None, "{ppm} ppm");
            assert_eq!(m.beat_error_unlock_ms, None, "{ppm} ppm");
        }
    }

    /// A watch exactly on its rate, some of its beats not heard and the
    /// ones after them 3 ms late, under the jump rule: no 10 s window is
    /// read across more than 1 s with no good beat, wherever that lies on
    /// the 2 s grid, so the spread stays the watch's (#3936). Beats that
    /// time badly in the gap don't bridge it, and a gap of a second or
    /// less is read across. The windows not read are sound listened to, so
    /// they still count as possible, as at a listed break they don't.
    #[test]
    fn no_rate_window_is_read_across_a_count_gap() {
        let whole = log();
        // Its beats, the last before and the first after: inside a 2 s
        // part, over the edge of one, over the start of a 10 s window.
        for (last, first) in [(162, 172), (188, 198), (156, 166), (162, 169), (188, 195)] {
            for bridged in [false, true] {
                let mut log = whole.clone();
                if bridged {
                    for b in &mut log.beats[last + 1..first] {
                        b.quality = crate::beats::JUMP_QUALITY;
                    }
                } else {
                    log.beats.drain(last + 1..first);
                }
                for b in log.beats.iter_mut().filter(|b| b.index >= first as i64) {
                    b.time += 0.003;
                }
                let across = first - last > 7;
                let m = measure(&log, None, 0.0, 60.0);
                let c = m.coverage.rate;
                let at = format!("beats {last} to {first}, {bridged}: {c:?}");
                assert_eq!(c.windows_in_span, 11, "{at}");
                assert_eq!(c.windows_used < 11, across, "{at}");
                let p05 = m.rate_p05.expect("a spread");
                assert_eq!(p05.abs() < 0.01, across, "{p05} s/d, {at}");
                if across {
                    let cut = Break {
                        audio_s: log.beats[last].time + 0.5,
                        gap_s: 0.0,
                    };
                    let c = measure_masked(&log, None, &[cut], &[], 0.0, 60.0);
                    let c = c.coverage.rate;
                    assert_eq!(c.windows_used, c.windows_in_span, "{at}, cut: {c:?}");
                }
            }
        }
    }

    /// Every `step_s` from `from_s` on, 1.2 s of `log`'s beats go and those
    /// after them are 3 ms later.
    fn jump_every(log: &mut BeatLog, from_s: f64, step_s: f64) {
        let times = (0..).map(|i| from_s + step_s * i as f64);
        for from_s in times.take_while(|&t| t < log.duration_s) {
            log.beats
                .retain(|b| !(from_s..from_s + 1.2).contains(&b.time));
            for b in log.beats.iter_mut().filter(|b| b.time > from_s) {
                b.time += 0.003;
            }
        }
    }

    /// The noise a short reading borrows for its rate's ± is the watch's:
    /// windows over count gaps elsewhere in the take, which read the jumps
    /// there as rate, are not borrowed (#3936, Vernon 406).
    #[test]
    fn a_reading_borrows_no_window_over_a_count_gap() {
        let mut log = long_log(30);
        for b in &mut log.beats {
            b.time += 1e-4 * (0.63 * b.time).sin();
        }
        let se = |log: &BeatLog| {
            let c = measure(log, None, 26.0, 64.0).confidence;
            c.and_then(|c| c.rate.se).expect("a ±")
        };
        let steady = se(&log);
        jump_every(&mut log, 64.5, 16.0);
        let gaps = se(&log);
        assert!(gaps < 2.0 * steady, "{gaps}, {steady} s/d");
    }

    /// The 10 s rate readings of Distributions and Steadiness are read
    /// across no count gap either (#3936, Vernon 406).
    #[test]
    fn steadiness_reads_no_rate_across_a_count_gap() {
        let mut log = log();
        jump_every(&mut log, 24.5, 40.0);
        let read = crate::steadiness::rate_windows(&log, None, &[], 10.0);
        let starts: Vec<f64> = read.iter().map(|w| w.start_s).collect();
        assert_eq!(starts, [0.0, 10.0, 30.0, 40.0, 50.0]);
    }

    /// A steady watch whose beats jump 3 ms across a gap every 40 s runs at
    /// one rate, not two: the windows over the gaps, which would read 26 s/d
    /// slow, are no level of it (#3936, Vernon 412).
    #[test]
    fn windows_over_count_gaps_are_no_second_rate_level() {
        let mut log = long_log(12);
        jump_every(&mut log, 24.5, 40.0);
        let states = measure(&log, None, 0.0, 720.0).rate_states;
        assert!(states.fitted && !states.two_levels, "{states:?}");
    }

    /// A Power Reserve hour looks for no two levels, which nothing shows and
    /// which took half its time, and reads all else as any stretch (#4747).
    #[test]
    fn an_hour_looks_for_no_two_levels_and_reads_the_same() {
        let mut log = long_log(12);
        jump_every(&mut log, 24.5, 40.0);
        let (masked, span) = ([(100.0, 130.0)], (60.0, 700.0));
        let mut whole = measure_masked(&log, None, &[], &masked, span.0, span.1);
        assert!(whole.rate_states.fitted && whole.amplitude_states.fitted);
        (whole.rate_states, whole.amplitude_states) = (no_states(), no_states());
        let hour = measure_hour((&log, None, &[]), (&masked, &[]), span, &[]);
        assert_eq!(format!("{hour:?}"), format!("{whole:?}"));
    }

    /// Beats that come in one 8 s run, too short to read: it is said to be a
    /// short run only where it begins in the reading. One the reading's start
    /// cuts is not, though the beat before the start is in doubt or masked
    /// (Norm on #2311), which is all a reading asks of the sound before it
    /// (#4747).
    #[test]
    fn a_run_cut_by_a_readings_start_is_no_short_run() {
        let mut log = log();
        log.beats.retain(|b| (22.0..30.0).contains(&b.time));
        let why = |log: &BeatLog, masked: &[(f64, f64)], from_s: f64| {
            let m = measure_masked(log, None, &[], masked, from_s, 40.0);
            assert!(!m.watch_heard, "{m:?}");
            crate::measure::no_watch_reason_in(&m.caveats)
        };
        use crate::measure::NoWatchReason::{Scatter, TooShort};
        assert_eq!(why(&log, &[], 21.0), Some(TooShort));
        assert_eq!(why(&log, &[], 25.0), Some(Scatter));
        let before = |b: &Beat| b.time < 25.0 - 1e-6;
        let last = log.beats.iter().rposition(before).unwrap();
        let at = log.beats[last].time;
        assert_eq!(why(&log, &[(at - 0.01, at + 0.01)], 25.0), Some(Scatter));
        log.beats[last].quality = 0.0;
        assert_eq!(why(&log, &[], 25.0), Some(Scatter));
    }

    /// A 10 s reading with a gap in it gives no rate, as no 10 s run of
    /// beats is there to fit, and says none of its windows gave one; the
    /// watch is still heard, so its amplitude stands. One with 10 s clear
    /// on one side of the gap keeps its rate (#3936).
    #[test]
    fn a_reading_too_short_to_clear_a_count_gap_keeps_its_amplitude() {
        let mut log = log();
        log.beats.retain(|b| !(36..45).contains(&b.index));
        let short = measure(&log, None, 0.0, 10.0);
        assert!(short.watch_heard);
        let c = short.coverage.rate;
        assert_eq!((c.windows_used, c.windows_in_span), (0, 1));
        assert_eq!((short.rate_s_per_day, short.rate_p05), (None, None));
        assert!(short.amplitude_deg.is_some());
        let long = measure(&log, None, 0.0, 17.0);
        assert!(long.rate_s_per_day.expect("a rate").abs() < 0.01);
        assert!(long.amplitude_deg.is_some() && long.beat_error_ms.is_some());
    }

    #[test]
    fn mask_coverage_counts_only_the_kept_stretches() {
        let log = log();
        let masked = measure_masked(&log, None, &[], &[(20.0, 40.0)], 0.0, 60.0);
        let a = measure(&log, None, 0.0, 20.0);
        let b = measure(&log, None, 40.0, 60.0);
        for (whole, first, last) in [
            (masked.coverage.rate, a.coverage.rate, b.coverage.rate),
            (
                masked.coverage.amplitude,
                a.coverage.amplitude,
                b.coverage.amplitude,
            ),
            (
                masked.coverage.beat_error,
                a.coverage.beat_error,
                b.coverage.beat_error,
            ),
        ] {
            assert_eq!(
                whole.windows_in_span,
                first.windows_in_span + last.windows_in_span
            );
            assert_eq!(whole.windows_used, first.windows_used + last.windows_used);
        }
        assert_eq!(masked.coverage.amplitude.windows_in_span, 20);
    }

    /// A reading over 18 s whose good beats span under 4 s is fitted on
    /// none of them, in `session` and `long` alike, as live gives none
    /// (Norm 119 on #2833); from 4 s on it does, and so does a reading
    /// under 10 s.
    #[test]
    fn a_saved_reading_on_a_short_fit_gives_no_rate() {
        let audio = crate::synth::generate(
            &crate::synth::SynthConfig {
                duration_s: 30.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let sc = crate::stream::StreamConfig::default();
        let whole = crate::stream::analyze_samples(&audio.samples, audio.sample_rate, &sc);
        let good_over = |s: f64| {
            let mut log = whole.clone();
            for b in &mut log.beats {
                if !(12.0..12.0 + s).contains(&b.time) {
                    b.quality = 0.0;
                }
            }
            log
        };
        let read = |s: f64, to: f64| {
            let m = super::measure(&good_over(s), None, 11.0, to);
            assert!(m.beats_fitted > 0 || m.rate_s_per_day.is_none(), "{m:?}");
            m.beats_fitted > 0
        };
        assert!(!read(3.5, 29.0));
        assert!(read(4.5, 29.0));
        assert!(read(3.5, 20.0), "9 s is no long reading");
        // `long`, of the same watch heard but for one slice of 10 s.
        let slices = |s: f64| {
            let mut log = whole.clone();
            for b in &mut log.beats {
                if (10.0..20.0).contains(&b.time) && !(12.0..12.0 + s).contains(&b.time) {
                    b.quality = 0.0;
                }
            }
            let r = crate::longrun::analyse(&log, None, &Default::default());
            (r.slices.iter().map(|s| s.rate_s_per_day.is_some())).collect::<Vec<_>>()
        };
        assert_eq!(slices(3.5), [true, false, true]);
        assert_eq!(slices(4.5), [true, true, true]);
    }
}

#[cfg(test)]
#[path = "unlisted_jumps_tests.rs"]
mod unlisted_jumps_tests;
