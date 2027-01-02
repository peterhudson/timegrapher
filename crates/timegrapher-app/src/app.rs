//! The main window: input and settings on the left, the readings across
//! the top, and below them panes (the paper strip and the charts over time)
//! that can be dragged by their tabs into any arrangement.

use crate::applog;
use crate::calibre_ui;
use crate::export;
use crate::fields::{self, Format};
use crate::guided;
use crate::help;
use crate::isochronism;
use crate::photos;
use crate::pick::{Pick, Picker};
use crate::profiles;
use crate::report::{self, ReportDialog};
use crate::reserve;
use crate::scope;
use crate::settings::{HearingSettings, PaneSettings, Settings, Station, RATE_ONLY};
use crate::settings_window::{self, Tab};
use crate::steady::{self, Steadiness};
use crate::strip::{self, Anchor, StripInput, StripView};
use crate::theme::{self, DialogButton, Icon, Role};
use crate::watches;
use distributions::DistReadings;
use eframe::egui::{self, Color32, RichText, Vec2};
use egui_plot::{GridMark, Line, LineStyle, Plot, Points};
use egui_tiles::{Linear, LinearDir, SimplificationOptions, TileId, Tiles, Tree, UiResponse};
use result_keys::{
    DistKey, FreeKey, OtherRateKey, ScopeKey, ScopeRead, SoundKey, StripKey, TrendKey, WholeKey,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};
#[cfg(test)]
use take_io::order_warning;
use take_reads::{FreeJob, WholeTake};
use timegrapher_core::beats::STANDARD_BPH;
use timegrapher_core::breaks::{GapWatch, Live};
use timegrapher_core::capture::{self, Capture, Event, InputDevice, Level};
use timegrapher_core::library;
use timegrapher_core::library::{length_text, size_text};
use timegrapher_core::live::{profile_span_s, LiveAnalyzer, LiveConfig, LiveReading, AVERAGES};
use timegrapher_core::measure::Caveat;
use timegrapher_core::mixer::{self, InputGain};
use timegrapher_core::periodicity::Wheel;
use timegrapher_core::plan::RunDownPositions;
use timegrapher_core::power_reserve;
use timegrapher_core::profile::TickProfile;
use timegrapher_core::steadiness::SeriesKind;
use timegrapher_core::{checkpoint, clockstore};

mod bench;
mod card_scope;
mod card_turn;
mod charts;
mod move_through;
#[cfg(test)]
use charts::chart_key;
pub use charts::{lane_text, lane_width, paint_key, LANE_AFTER_TITLE, LANE_GAP};
pub use poise_pane::POISE_VIEWS;
pub use position::Position;
mod clock_note;
mod closing;
use clock_note::{CardChip, ClockNote};
mod compare_take;
mod complication_pane;
use new_take::{NewTake, NEW_TAKES};
mod crash;
mod dialogs;
mod distributions;
mod dock;
pub(crate) mod e_stop;
mod edge_dock;
mod guided_test;
mod input_meter;
mod keeping;
mod kept_analysis;
mod unsaved;
mod watches_view;
use unsaved::{kept_sounds, move_kept, take_name, KeptSound};
mod library_folder;
mod listen_card;
mod revision;
use revision::Revision;
mod live_usb;
use live_usb::reading_clock;
mod free_station;
mod heard_line;
#[cfg(target_os = "macos")]
pub(crate) mod mac_menu;
mod masks;
mod menus;
mod new_take;
mod no_beat_stop;
mod not_known;
mod notes_pane;
mod pane_export;
mod pane_room;
mod pane_view;
mod paper_strip;
mod picks;
mod plan_cards;
mod plan_mic;
mod plan_pause;
mod plan_reads;
mod plan_run;
mod poise_pane;
pub(crate) mod position;
mod position_card;
mod position_picker;
mod positions_test;
mod power_reserve_pane;
pub(crate) mod read_progress;
mod readings_strip;
mod readouts;
mod recording;
mod reserve_again;
mod reserve_cycle;
mod result_keys;
mod results;
mod results_again;
mod run_down_view;
use readouts::caveat_facts;
mod redraw;
mod report_cards;
mod report_page;
mod report_shop;
mod scope_panes;
mod session_marks;
mod set_up_hold;
mod settings_cards;
mod settings_general;
mod settings_pane;
mod settings_previews;
mod stand_drawing;
mod stand_find;
mod stand_pairing;
pub(crate) mod stand_pane;
mod stand_row;
mod stand_setup;
mod stand_turn;
mod stand_watch;
mod station_card;
mod stations;
mod steadiness_panes;
mod tabs;
mod take_add;
mod take_io;
mod take_reads;
mod take_settings;
mod temperature;
mod test_plan_pane;
use take_settings::WatchSetup;
mod test_body;
mod test_read;
mod to_open;
pub(crate) mod tucked;
mod watch_details;
mod watch_reports;
mod watches_pane;
mod wind;

#[cfg(test)]
use dock::{mend_tabs, put_in_place};
use pane_export::PaneExport;
use pane_room::keep_room;
use readouts::day_of;
use session_marks::{marks_in, save_marks_to_take, FileMarks};
use take_io::Opened;

/// The A and B sides' sounds.
type Profiles = [Option<TickProfile>; 2];

/// How often the sound is kept, for the profile once stopped, seconds.
const SOUND_EVERY_S: f64 = 2.0;
/// What the reading cards asked for.
struct Readouts {
    /// Where each card's controls go.
    slots: Vec<(Slot, egui::Rect)>,
    /// Current Position and Listen in their compact form, the window too
    /// narrow for their full width.
    position_compact: bool,
    listen_compact: bool,
    /// The Calibre card's limits, for its chip beside the Watch line.
    calibre_limits: Vec<(String, String)>,
    /// Keep was pressed in the Rate card's clock note.
    keep_clock: bool,
}

/// The controls the readings' cards carry, each in a strip at its card's foot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    /// The six positions.
    Position,
    /// Listen or Stop, Save, and Average Over.
    Listen,
    /// The Watch line: the Calibre card's title, the watch on the microphone, with its menu.
    WatchLine,
    /// The calibre, on the Calibre card's figure row.
    Calibre,
    /// The beat rate and the lift angle, under the calibre.
    RateAndLift,
}

/// Seconds of listening before the input's clock, timed against the
/// computer's, is offered to keep: the twenty minutes `timegrapher clock
/// measure` takes by default. It is timed again each minute after.
const CLOCK_MEASURE_S: f64 = timegrapher_core::clock::MEASURE_S;

/// How far the clock timed while listening may be from the one kept for
/// the input before the Rate card says so and offers the new one. It
/// decides only when that fact is shown.
const CLOCK_DIFFERS_PPM: f64 = 2.0;

/// The microphone's clock, timed against the computer's while listening.
struct ClockTrack {
    /// The input's name, as the clock file keeps it.
    device: String,
    /// Its endpoint id, telling it from a twin of its name (#2406).
    id: Option<String>,
    /// The USB port it is in, telling it from one alike whatever its card
    /// is called (#4164).
    port: Option<String>,
    /// Its name as the microphone menu shows it.
    shown: String,
    tracker: timegrapher_core::clock::ClockTracker,
    /// Audio seconds at which to fit again.
    next_s: f64,
    /// The latest fit, from [`CLOCK_MEASURE_S`] of audio on.
    fit: Option<timegrapher_core::clock::ClockFit>,
}

impl ClockTrack {
    /// Start timing afresh, after a gap the clock can't be timed across.
    fn restart(&mut self, sample_rate: u32) {
        self.tracker =
            timegrapher_core::clock::ClockTracker::new(sample_rate).of_input(self.id.as_deref());
        self.next_s = timegrapher_core::usbclock::TIMED_FROM_S;
        self.fit = None;
    }

    /// Count a block of audio that arrived at `at`, fitting once a minute:
    /// what that measured, when it did.
    fn push(
        &mut self,
        samples: usize,
        at: std::time::SystemTime,
    ) -> Option<timegrapher_core::clock::Timing> {
        self.tracker.push(samples, at);
        let heard_s = self.tracker.audio_s();
        if heard_s < self.next_s {
            return None;
        }
        while self.next_s <= heard_s {
            self.next_s += 60.0;
        }
        let fit = self.tracker.fit();
        let timing = fit.as_ref().and_then(|f| f.timing());
        self.fit = fit.filter(|_| heard_s >= CLOCK_MEASURE_S);
        timing
    }
}

/// The two views, as the mode switch and the View menu name them.
const VIEWS: [(View, &str, &str); 2] = [
    (
        View::Bench,
        "Bench",
        "The take on the microphone or opened: the readings cards and the panes",
    ),
    (
        View::Watches,
        "Watches",
        "Your watches and their takes: pick a watch to start Listen, a Positions Test or a \
         Power Reserve Test, or open one of its takes",
    ),
];

/// The Watch line's words with no watch picked.
const NO_WATCH: &str = "No Watch (Quick Listen)";
/// The Watch line's title on the narrowest card.
const NO_WATCH_SHORT: &str = "No Watch";
/// Below this width the Calibre card's title steps down to 12 pt.
const NARROW_TITLE_W: f32 = 160.0;
/// The Watch line's menu's width at least.
const WATCH_MENU_W: f32 = 220.0;
/// How many recent watches the Watch line's menu lists.
const RECENT_WATCHES: usize = 5;

/// Plain marks on the level meter, for reference only: the level core
/// aims a recording at and the one it calls hot.
const REFERENCE_DBFS: [f64; 2] = [
    timegrapher_core::diagnose::TARGET_PEAK_DBFS,
    timegrapher_core::diagnose::HOT_PEAK_DBFS,
];
use crate::session::{self, Action, Session};
use timegrapher_core::analysis_take;
use timegrapher_core::recorder::{self, Recorder, SavedCopy, SessionInfo};
use timegrapher_core::session::{self as core_session, Manifest, RecordedPosition, RecordingEntry};
use timegrapher_core::stream::BeatLog;

/// Open Recording… or Open Folder…, asked before anything is read: add
/// the recording to a watch, with what its files don't say filled in, or
/// just open it where it is.
#[derive(Debug, Clone)]
struct OpenAsk {
    path: PathBuf,
    /// Add to a watch, else just open it.
    add: bool,
    /// The watch it goes into, by id.
    watch: Option<String>,
    /// Into a new watch of the name `new_name` instead.
    new_watch: bool,
    new_name: String,
    /// What the recording's own files say.
    has: OpenHas,
    bph: Option<u32>,
    /// Why the beat rate last typed was refused.
    bph_refused: Option<String>,
    lift: f64,
    /// The lift angle was typed or picked, not left at the default.
    lift_set: bool,
    position: Option<Position>,
    /// When it started, in this computer's time, as 2026-10-22 14:30.
    started: String,
    error: Option<String>,
    /// Asked by Keep in a Watch…, of the recording already on show: to
    /// keep it, not to open it.
    keeping: bool,
}

/// What a recording's files say about it: its session file, if it has
/// one, and its session.json, which says it all for a take never saved.
#[derive(Debug, Clone, Default)]
struct OpenHas {
    /// It is a take: it has a session file, or is given one as it is added
    /// ([`library::recorded_manifest`]).
    manifest: bool,
    bph: Option<u32>,
    lift: Option<f64>,
    calibre: Option<String>,
    /// Every reading's position, from its session file or its file name.
    position: bool,
    started: bool,
}

/// What a recording added to a watch needs filled in: what neither its
/// files nor the watch (with its calibre) say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct OpenNeed {
    bph: bool,
    lift: bool,
    position: bool,
    started: bool,
}

/// Set Up the Microphone's width, and its status line's height: two
/// lines, whatever it says.
const SHEET_W: f32 = 440.0;
const SHEET_STATUS_H: f32 = 36.0;
/// The sheet's steps' contents start this far in, under each title.
const SHEET_INDENT: f32 = 30.0;
/// The names in the sheet's third step, right-aligned in this width.
const SHEET_LABEL_W: f32 = 104.0;

/// A step of Set Up the Microphone: its number in a small grey circle, then its title.
fn sheet_step(ui: &mut egui::Ui, n: u8, title: &str) {
    let pal = theme::pal(ui);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), egui::Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 11.0, pal.control_hover);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            n.to_string(),
            theme::semibold(12.0),
            pal.text,
        );
        // The title starts where the step's contents do.
        ui.add_space(SHEET_INDENT - 22.0 - 2.0 * ui.spacing().item_spacing.x);
        ui.label(RichText::new(title).font(theme::semibold(13.5)));
    });
}

/// A step's contents, in from its number.
fn sheet_indent(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.add_space(SHEET_INDENT - ui.spacing().item_spacing.x);
        ui.vertical(|ui| add(ui));
    });
}

/// A row of the sheet's third step: its name right-aligned, its control
/// after it on one left edge.
fn sheet_field(ui: &mut egui::Ui, label: &str, hint: &str, add: impl FnOnce(&mut egui::Ui)) {
    let pal = theme::pal(ui);
    ui.horizontal_top(|ui| {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(SHEET_LABEL_W, 20.0), egui::Sense::hover());
        if !label.is_empty() {
            ui.painter().text(
                egui::pos2(rect.right(), rect.center().y),
                egui::Align2::RIGHT_CENTER,
                label,
                egui::FontId::proportional(13.0),
                pal.text,
            );
            resp.on_hover_text(hint);
        }
        ui.vertical(|ui| add(ui));
    });
}

/// What a question before throwing away unsaved sound is about.
#[derive(Debug, Clone, PartialEq)]
enum Confirm {
    NewSession,
    /// A new take of the watch picked, of the kind asked for.
    NewTake(NewTake),
    /// A new take of the kind asked for on a watch's page (its id), over a
    /// take not saved: the watch is picked once that is put away.
    PageTake(NewTake, String),
    /// Another watch, or No Watch (`None`), picked on the Watch line
    /// while a take is on show: the take is put away.
    PickWatch(Option<String>),
    Quit,
    /// Quit, over a note no tab has, which couldn't be written into its take.
    QuitNotes,
    /// Start listening to the microphone, over a recording whose masks changed.
    Microphone,
    /// Quick Listen: a new session on the microphone, with no watch.
    QuickListen,
    /// Listen pressed over a recording opened, with nothing unsaved: it
    /// closes first (#2108). With a watch picked (`true`), a take of it;
    /// else a Quick Listen.
    CloseToListen(bool),
    /// Open a recording, analysed whole.
    Open {
        path: PathBuf,
        /// Just Open It's: no watch stays picked once it opens.
        no_watch: bool,
    },
    /// Start Test on the Power Reserve pane: a new take of the watch.
    ReserveStart,
    /// The × on the bench on show's tab (#1862, M8): it is recording, or
    /// holds sound or changes not saved.
    CloseBench,
}

/// A test that ended with no watch picked, asked where it goes: Keep in
/// Unsorted, Keep in a Watch… or Throw Away (Quick Listen's sound goes
/// without a question; a test's never does).
#[derive(Debug, Clone, Copy, PartialEq)]
enum TestKeep {
    /// A Positions Test's take, not saved yet.
    Positions,
    /// A Power Reserve Test's take, its results read, not saved yet.
    PowerReserve,
}

/// Where a session's sound is kept until it is saved or thrown away: a
/// folder of the app's own that the system doesn't clear, so sound kept
/// when the app quits without asking (or is stopped) is still there at the
/// next start. Tests use the temporary folder.
fn scratch_dir() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join("timegrapher-unsaved");
    }
    timegrapher_core::user_dirs::app_dir(timegrapher_core::user_dirs::Kind::Data).map_or_else(
        || std::env::temp_dir().join("timegrapher-unsaved"),
        |d| d.join("unsaved"),
    )
}

/// Keep acquisition and recording failures distinct from their display text.
enum CaptureFailure {
    Recording(String),
    Input(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    Microphone,
    File,
}

/// The window's two views: the Bench, one take in the readings and the
/// panes, and Watches, the library of watches and their takes. They take
/// turns filling the window between the top row and the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    Bench,
    Watches,
}

/// The panes below the readings. Tick shape and the periodicity (FFT) views will join these.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Pane {
    /// The Watches view's content and toolbar. Once a pane: a layout saved
    /// with it (or with the Microphone pane, gone since) has it taken out
    /// as it is read, and it is never in the pane tree.
    #[serde(alias = "Microphone")]
    Watch,
    Strip,
    Sound,
    /// Rate, amplitude and beat error over the take, one chart each in
    /// the one pane. Layouts saved when each was a pane of its own name
    /// them one by one.
    #[serde(alias = "Rate", alias = "Amplitude", alias = "BeatError")]
    Charts,
    /// How often each value came up, one plot for each reading in the one
    /// pane; once three panes.
    #[serde(
        alias = "RateHistogram",
        alias = "AmplitudeHistogram",
        alias = "BeatErrorHistogram"
    )]
    Distributions,
    /// The Steadiness views, each a pane of its own. Layouts saved when
    /// they were one pane name it Steadiness.
    #[serde(alias = "Steadiness")]
    SteadyReadings,
    SteadyPeriods,
    SteadyCycle,
    SteadyAutocorrelation,
    SteadyAllan,
    SteadyCusum,
    SteadyFft,
    SteadyStft,
    SteadyWavelet,
    Scope,
    Isochronism,
    PositionsTest,
    DynamicPoise,
    Complication,
    PowerReserve,
    /// A test plan's steps (#3062).
    TestPlan,
    /// The station's servo stand, as the app believes it is (#3286).
    Stand,
    /// The words and photos on the take (#4832).
    Notes,
}

impl Pane {
    /// Every pane, in the order the Panes list shows them.
    const ALL: [Pane; 22] = [
        Pane::TestPlan,
        Pane::PositionsTest,
        Pane::DynamicPoise,
        Pane::Complication,
        Pane::PowerReserve,
        Pane::Strip,
        Pane::Sound,
        Pane::Scope,
        Pane::Notes,
        Pane::Stand,
        Pane::Isochronism,
        Pane::Charts,
        Pane::Distributions,
        Pane::SteadyReadings,
        Pane::SteadyPeriods,
        Pane::SteadyCycle,
        Pane::SteadyAutocorrelation,
        Pane::SteadyAllan,
        Pane::SteadyCusum,
        Pane::SteadyFft,
        Pane::SteadyStft,
        Pane::SteadyWavelet,
    ];
    /// The Steadiness views, in the order the icon bar groups them.
    const STEADY: [Pane; 9] = [
        Pane::SteadyReadings,
        Pane::SteadyPeriods,
        Pane::SteadyCycle,
        Pane::SteadyAutocorrelation,
        Pane::SteadyAllan,
        Pane::SteadyCusum,
        Pane::SteadyFft,
        Pane::SteadyStft,
        Pane::SteadyWavelet,
    ];
    /// The core panes, first in the icon bar and never folded. The Stand
    /// is greyed on a station with no servo stand (#3336).
    const CORE: [Pane; 5] = [
        Pane::Strip,
        Pane::Sound,
        Pane::Scope,
        Pane::Notes,
        Pane::Stand,
    ];
    /// The analysis views: the charts, the distributions, the Steadiness
    /// views and Isochronism.
    const ANALYSIS: [Pane; 12] = [
        Pane::Charts,
        Pane::Distributions,
        Pane::SteadyReadings,
        Pane::SteadyPeriods,
        Pane::SteadyCycle,
        Pane::SteadyAutocorrelation,
        Pane::SteadyAllan,
        Pane::SteadyCusum,
        Pane::SteadyFft,
        Pane::SteadyStft,
        Pane::SteadyWavelet,
        Pane::Isochronism,
    ];
    const TESTS: [Pane; 5] = [
        Pane::TestPlan,
        Pane::PositionsTest,
        Pane::DynamicPoise,
        Pane::Complication,
        Pane::PowerReserve,
    ];

    fn title(self) -> &'static str {
        match self {
            Pane::Watch => "Watches",
            Pane::Strip => "Paper Strip",
            Pane::Sound => "Tick Tock Profile",
            Pane::Charts => "Charts",
            Pane::Distributions => "Distributions",
            Pane::SteadyReadings => "Readings Over Time",
            Pane::SteadyPeriods => "Periods",
            Pane::SteadyCycle => "Cycle",
            Pane::SteadyAutocorrelation => "Autocorrelation",
            Pane::SteadyAllan => "Allan Deviation",
            Pane::SteadyCusum => "CUSUM",
            Pane::SteadyFft => "FFT",
            Pane::SteadyStft => "STFT Map",
            Pane::SteadyWavelet => "Wavelet Map",
            Pane::Scope => "Scope",
            Pane::Isochronism => "Isochronism",
            Pane::PositionsTest => "Positions Test",
            Pane::DynamicPoise => timegrapher_core::poise_picture::TITLE,
            Pane::Complication => "Complication",
            Pane::PowerReserve => "Power Reserve",
            Pane::TestPlan => timegrapher_core::plan::words::TEST_PLAN,
            Pane::Stand => stand_pane::TITLE,
            Pane::Notes => "Notes",
        }
    }

    /// What the pane shows, for its icon and its line in the View menu.
    fn hint(self) -> &'static str {
        match self {
            Pane::Watch => {
                "Your watches and their takes: pick a watch to start Listen, a Positions \
                 Test, a Dynamic Poise Test, a Complication Test or a Power Reserve Test, or \
                 open one of its takes"
            }
            Pane::Strip => "The beats as dots on a paper strip, like a printing timegrapher",
            Pane::Sound => "The typical tick and tock sound, with the edges the readings come from",
            Pane::Charts => {
                "The rate, amplitude and beat error over the whole take, each as a line in a \
                 chart of its own"
            }
            Pane::Distributions => {
                "How often each value of the rate, amplitude and beat error came up, on \
                 probability paper: one steady state falls on a straight line, two states \
                 bend it"
            }
            Pane::SteadyReadings => {
                "Whether the rate, amplitude and beat error each hold steady over the \
                 session, or carry a cycle, two states, a step, a drift or wander, with every \
                 reading in time order"
            }
            Pane::SteadyPeriods
            | Pane::SteadyCycle
            | Pane::SteadyAutocorrelation
            | Pane::SteadyAllan
            | Pane::SteadyCusum
            | Pane::SteadyFft
            | Pane::SteadyStft
            | Pane::SteadyWavelet => self.steady_view().map_or("", steady::View::hint),
            Pane::Scope => {
                "The sound of the latest beats as it came in, from 5 ms around the drop to \
                 400 ms or One Beat, the latest few drawn over each other. Each row is \
                 scaled to its own loudest beat."
            }
            Pane::Isochronism => {
                "How the rate moves with the amplitude as the mainspring lets down"
            }
            Pane::PositionsTest => {
                "The six positions one after another, settled and measured in turn, with \
                 their table filling in as it goes, and the test 24 hours after winding \
                 against the one just after"
            }
            Pane::DynamicPoise => {
                "The eight upright positions, 45° apart, settled and measured in turn: the \
                 once-round wave in the rate as the watch turns, and where the balance's heavy \
                 spot is"
            }
            Pane::Complication => {
                "One position with a complication off, on, then off again, settled and \
                 measured in turn: how much it lowers the amplitude and moves the rate and \
                 beat error"
            }
            Pane::PowerReserve => {
                "The watch wound fully and listened to in one position until it stops: how \
                 long it ran, kept in the watch's history"
            }
            Pane::TestPlan => {
                "Several tests run in turn, on a stand or by hand: each step keeps its own take"
            }
            Pane::Stand => stand_pane::HINT,
            Pane::Notes => "Your own words and photos, kept with this take",
        }
    }
}

impl Pane {
    /// What a Steadiness pane draws under each series.
    fn steady_view(self) -> Option<steady::View> {
        use steady::View;
        Some(match self {
            Pane::SteadyReadings => View::Readings,
            Pane::SteadyPeriods => View::Periods,
            Pane::SteadyCycle => View::Cycle,
            Pane::SteadyAutocorrelation => View::Autocorrelation,
            Pane::SteadyAllan => View::Allan,
            Pane::SteadyCusum => View::Cusum,
            Pane::SteadyFft => View::Fft,
            Pane::SteadyStft => View::Stft,
            Pane::SteadyWavelet => View::Wavelet,
            _ => return None,
        })
    }
}

/// A pane's icon. Every pane button is drawn in the secondary text
/// colour, and in the accent while its pane is shown: none takes a
/// reading's colour.
fn pane_icon(pane: Pane) -> theme::Icon {
    match pane {
        Pane::Watch => Icon::Watch,
        Pane::Strip => Icon::Strip,
        Pane::Sound => Icon::Profile,
        Pane::Scope => Icon::Scope,
        Pane::SteadyReadings => Icon::Steadiness,
        Pane::SteadyPeriods => Icon::Periods,
        Pane::SteadyCycle => Icon::Cycle,
        Pane::SteadyAutocorrelation => Icon::Autocorrelation,
        Pane::SteadyAllan => Icon::Allan,
        Pane::SteadyCusum => Icon::Cusum,
        Pane::SteadyFft => Icon::Fft,
        Pane::SteadyStft => Icon::Stft,
        Pane::SteadyWavelet => Icon::Wavelet,
        Pane::Isochronism => Icon::Isochronism,
        Pane::PositionsTest => Icon::Positions,
        Pane::DynamicPoise => Icon::Poise,
        Pane::Complication => Icon::Complication,
        Pane::PowerReserve => Icon::Reserve,
        Pane::TestPlan => Icon::Plan,
        Pane::Stand => Icon::ServoStand,
        Pane::Notes => Icon::TakeNotes,
        Pane::Charts => Icon::Charts,
        Pane::Distributions => Icon::Distributions,
    }
}

/// The Input Level's hover.
const LEVEL_HINT: &str = "The microphone's gain. This is the input volume the sound server \
     keeps, which it puts back on the microphone by itself; for some direct devices it is the \
     card's own capture level. Aim for ticks peaking in the shaded band, \
     around -10 dBFS, and never clipping.";

/// The Peak meter's hover.
const PEAK_HINT: &str = "Loudest sample in the last half second, over a shaded band from -10 \
     to -6 dBFS. Clipping is said in words, not by colour.";

/// Under the Peak meter.
const BAND_WORDS: &str = "Shaded band: −10 to −6 dBFS.";

/// What the sheet and Settings say while the sound clips.
const CLIPPING_WORDS: &str = "Clipping: lower the Input Level.";

/// Automatic Gain's standing warning, beside its switch.
const AGC_WARNING: &str = "Keep this off. It raises the level between ticks and lowers it on \
     each one, so the sound the readings come from keeps changing.";

/// [`AGC_WARNING`] in one line, for a station's card (#3246).
const AGC_SHORT: &str = "Keep this off for steady readings.";

/// The Automatic Gain switch's hover, in Settings > Stations.
const AGC_HINT: &str = "The microphone's own automatic gain, which raises its level between \
     ticks and lowers it on each one. Off, the level stays where Input Level puts it, as a \
     timegrapher needs. A stand turns it back on each time it is plugged in, so the app sets \
     it again each time it opens the input.";

const MASK_HINT: &str = "Drag across a stretch to leave it out of the readings. Nothing is \
     deleted: the beats stay, hatched. Right-click a mask to remove it; Edit > Remove All \
     Masks removes them all.";
/// The Steadiness panes' Info button.
const INFO_HINT: &str =
    "Info: what this view shows, and each reading's findings and statistics, in full.";

const EXPORT_HINT: &str = "Save this pane as a picture: a PNG of it as it is on the screen, \
     or an SVG drawing whose lines and text stay sharp at any size. The file name's ending, \
     .png or .svg, decides which. The pane's name, and a chart's key, go at the top in place \
     of its controls.";
const BRUSH_HINT: &str = "Mark a stretch of the strip as one position, on a take live or \
     opened: pick the position, then drag along the strip. Drag a change of position along \
     the track to move it.";
const SAVE_MARKS_HINT: &str = "Save the masked stretches and the positions to the recording's \
     session file, so they come back when it is opened again; nothing else in the file \
     changes. A recording with no session file gets one, which makes its folder a take: \
     refused where the folder holds other recordings, or a session file that doesn't list the \
     recording.";
const QUICK_LISTEN_HINT: &str = "Listen: the watch on the microphone, with no watch picked \
     first. Each Listen is a new take. It isn't kept unless Save keeps it, in one of your \
     watches or in a folder: listening again or quitting lets it go without asking, unless it is \
     longer than 5 min or has a note or photos.";
const STOP_HINT: &str = "Stop listening and let go of the microphone. Everything so far stays \
     on show, and the strip can be dragged back through it. A take of a watch is saved into it.";
const POSITION_HINT: &str = "The position the watch is in. Changing it while listening marks a \
     new stretch on the strip and the charts, and the readings, profile, distributions and \
     Steadiness then use only this position's beats. It is noted in a saved take.";
const SOUND_SETTINGS_HINT: &str = "The app can't set this input's level, so the system \
     does: this opens the system's sound input settings (Sound > Input on a Mac, Sound on \
     Windows), where the input volume is. Watch the Peak meter here as you change it.";
/// The takes a watch's row starts, each saved into the watch.
/// The Watches view's list column, pt.
pub(crate) const WATCH_LIST_W: f32 = 280.0;
/// How wide the watch's side grows, pt: across a 2560 window a figure
/// would sit far from its date.
const WATCH_SIDE_MAX: f32 = 1100.0;
/// The Watches view's details column, pt.
const WATCH_DETAILS_W: f32 = 380.0;
/// The least the takes have beside the details, pt: with less, the two
/// take turns.
const WATCH_TAKES_LEAST: f32 = 650.0;
/// The least and the most the picked take's note has beside the takes, pt:
/// with less, it takes turns with them.
const TAKE_NOTE_LEAST: f32 = 340.0;
const TAKE_NOTE_MAX: f32 = 440.0;
/// The Watches view's width from which the list and the watch sit side by
/// side; narrower, one shows at a time.
const WATCHES_SIDE_BY_SIDE: f32 = 900.0;
/// Why Keep in a Watch is greyed while a take is heard.
const KEEP_AFTER_STOP: &str = "Stop listening first, then keep the take in a watch.";
/// The hover on a watch that a Quick Listen still heard can be kept in.
const KEEP_HEARD_HINT: &str = "Keep this take in this watch: listening goes on, the readings \
     take the watch's calibre, lift angle and beat rate, and Stop saves it into the watch";
/// Why a Positions Test's take takes no Position Brush.
const POSITIONS_TAKE_PAINT: &str = "A Positions Test sets its own positions; paint a Listen take.";
/// Why a Power Reserve run whose results can't be read takes none: they
/// say where the watch was, and nothing reads a painting without them.
const UNREAD_PAINT: &str =
    "This take's Power Reserve results can't be read, so its positions aren't known.";
/// The hover on a test's setting it can't change while it runs.
const FIXED_IN_TEST: &str = "Fixed while the test runs.";
/// Why the beat rate can't be set while an Analysis Only test runs, and
/// what to do about it (#4021).
const RATE_KEPT: &str =
    "An Analysis Only test keeps the beat rate it started with. Stop the test, \
     press New Test, set the beat rate and start it.";
/// The same once it is stopped, and on a take opened without its sound
/// (#4079).
const RATE_READ: &str = "This take was kept without its sound, so its beat rate can't be changed.";
const NEW_SESSION_HINT: &str = "Clear everything and start again with the next watch or position. \
     Listening carries on into the new session, unless closing the kept sound fails. Unsaved \
     sound is asked about first, except a Quick Listen's of 5 min or less, which goes \
     without a question unless it has a note or photos.";
const SAVE_HINT: &str = "Save the sound of this session so far, with its clock log and \
     settings, to analyse again later. With a watch picked in the Watches view, the take is \
     saved into that watch, named for when it started; after Quick Listen, into Unsorted. \
     Otherwise the first time it asks \
     where: the take goes in a folder of its own, named for its time and watch, inside the \
     folder you choose. After \
     that, Save Again adds the sound since into the same take without asking. Listening \
     carries on, and so does the window: the copy is written in the background, with \
     Saving… in the status bar until it is done, and the take saved before stays as it was \
     until then. New Session and quitting ask before unsaved sound is thrown away, except a \
     Quick Listen's of 5 min or less, which goes without a question unless it has a note or photos; a quit \
     that can't ask (on macOS, Cmd+Q, the app menu or the Dock) keeps it when there is \
     more than 5 s of it, to offer back at the next start.";

/// A take recording into its folder, as the Save icon's hover says it.
const RECORDING_IN_HINT: &str = "while listening, its sound is added to its take every few \
     seconds, and Stop or quitting adds the last of it";

const SAVING_HINT: &str = "Saving now: wait until the sound so far is copied into its take";

const SAVE_AS_HINT: &str = "Save the session so far as a new take, in a folder you choose; \
     Save Again then goes there";

const ANALYSIS_ONLY_HINT: &str = "Keep this session's readings without its sound: every beat, \
     the amplitude windows and the Tick Tock profiles, measured from the whole take again, in a \
     new folder inside the one you choose. It takes a small part of the sound's space, but it \
     can't be measured again, and the Scope needs the sound. Opening the folder shows \
     the readings, charts and tests as before.";

fn default_layout(horizontal: bool) -> Tree<Pane> {
    let mut tiles = Tiles::default();
    // Each pane in its own tab bar from the start. Left to the tree, the
    // tab bar would take over the pane's id and the pane get a new one,
    // which loses a pane hidden before the first frame.
    let mut tabbed = |p: Pane| {
        let pane = tiles.insert_pane(p);
        tiles.insert_tab_tile(vec![pane])
    };
    let strip = tabbed(Pane::Strip);
    let sound = tabbed(Pane::Sound);
    // The charts and distributions are tabs beside the profile, as the
    // other analysis panes are: opening one never takes the strip's room.
    // Dragged out beside another pane, [`keep_room`] keeps both readable.
    let charts = tiles.insert_pane(Pane::Charts);
    let hists = tiles.insert_pane(Pane::Distributions);
    // Scope behind the profile, then the rest, as more tabs.
    let scope = tiles.insert_pane(Pane::Scope);
    let steady: Vec<TileId> = Pane::STEADY.map(|p| tiles.insert_pane(p)).to_vec();
    let isochronism = tiles.insert_pane(Pane::Isochronism);
    let positions = tiles.insert_pane(Pane::PositionsTest);
    let poise = tiles.insert_pane(Pane::DynamicPoise);
    let complication = tiles.insert_pane(Pane::Complication);
    let reserve = tiles.insert_pane(Pane::PowerReserve);
    let plan = tiles.insert_pane(Pane::TestPlan);
    let stand = tiles.insert_pane(Pane::Stand);
    let notes = tiles.insert_pane(Pane::Notes);
    if let Some(egui_tiles::Tile::Container(c)) = tiles.get_mut(sound) {
        c.add_child(scope);
        c.add_child(charts);
        c.add_child(hists);
        for v in steady {
            c.add_child(v);
        }
        c.add_child(isochronism);
        c.add_child(positions);
        c.add_child(poise);
        c.add_child(complication);
        c.add_child(reserve);
        c.add_child(plan);
        c.add_child(stand);
        c.add_child(notes);
    }
    // The strip across the middle and the profile across the bottom, with
    // the panes hidden until wanted as tabs behind the profile.
    let dir = if horizontal {
        LinearDir::Vertical
    } else {
        LinearDir::Horizontal
    };
    let mut middle = Linear::new(dir, vec![strip, sound]);
    middle.shares.set_share(strip, 1.6);
    let root = tiles.insert_container(middle);
    let mut tree = Tree::new("panes", root, tiles);
    for p in Pane::ALL {
        if !matches!(p, Pane::Strip | Pane::Sound | Pane::Scope) {
            set_pane_visible(&mut tree.tiles, p, false);
        }
    }
    tree
}

/// The readings cards' widths: Current Position, Listen and Calibre keep
/// these while the three reading cards share the rest; on a narrower
/// window they step down (see `readouts`) before the reading cards do.
/// The readings cards left to right, by their place in `readouts`'
/// widths: Position, Calibre, Listen, Rate, Amplitude, Beat Error.
const CARD_ORDER: [usize; 6] = [0, 5, 1, 2, 3, 4];
const POSITION_W: f32 = 250.0;
const LISTEN_W: f32 = 210.0;
const CALIBRE_W: f32 = 250.0;
/// A reading card wide enough for its figure in full, and for its
/// compact figure with room to spare.
const READING_FULL_W: f32 = 210.0;
const READING_ROOMY_W: f32 = 150.0;
const POSITION_COMPACT_W: f32 = 112.0;
/// A compact Listen card gives the take's length beside its caption; on
/// the narrowest windows it drops to `LISTEN_NARROWEST_W`, still room for
/// both, and the reading cards keep `CAPTION_FIT_W`, room for their
/// captions whole. Both hold two icons: Listen or Stop, and Save or the
/// headphones.
const LISTEN_COMPACT_W: f32 = 140.0;
const LISTEN_NARROWEST_W: f32 = 126.0;
/// The same two steps while the card holds three icons, Listen or Stop,
/// Save and the headphones, which is only in Quick Listen on the
/// microphone (Hugh 115 on #2863): one icon wider compact, and at the
/// narrowest just the three icons, their gaps and the card's padding.
const LISTEN_THREE_COMPACT_W: f32 = LISTEN_COMPACT_W + LISTEN_BUTTON;
const LISTEN_THREE_NARROWEST_W: f32 =
    3.0 * LISTEN_BUTTON + 2.0 * LISTEN_GAP + 2.0 * theme::CARD_PADDING as f32;
const CAPTION_FIT_W: f32 = 118.0;
/// The compact Calibre card: wide enough for the beat rate and the lift
/// side by side where the reading cards keep their captions whole beside
/// it, else narrower, the beat rates then in the Calibre menu.
const CALIBRE_ROOMY_W: f32 = 250.0;
const CALIBRE_COMPACT_W: f32 = 126.0;
/// The Current Position card's picture, and on a compact card.
const POSITION_PIC: f32 = 46.0;
const POSITION_PIC_COMPACT: f32 = 40.0;
/// The Listen card's buttons, and the gap between them.
const LISTEN_BUTTON: f32 = 40.0;
const LISTEN_GAP: f32 = 8.0;
/// How loud the microphone is heard on headphones until a volume is set:
/// 40% of its own level (#2236).
pub(crate) const HEARING_VOLUME: f32 = 0.4;

/// A readings card's three rows inside its padding.
#[derive(Clone)]
struct CardRows {
    inner: egui::Rect,
    title: egui::Rect,
    figure: egui::Rect,
    controls: egui::Rect,
}

impl CardRows {
    fn of(card: egui::Rect) -> Self {
        let inner = card.shrink(f32::from(theme::CARD_PADDING));
        let band = |top: f32, h: f32| {
            egui::Rect::from_min_size(
                egui::pos2(inner.left(), inner.top() + top),
                Vec2::new(inner.width(), h),
            )
        };
        CardRows {
            inner,
            title: band(0.0, theme::TITLE_ROW_H),
            figure: band(theme::TITLE_ROW_H + theme::ROW_GAP, theme::FIGURE_ROW_H),
            // At the foot.
            controls: band(inner.height() - theme::CONTROL_H, theme::CONTROL_H),
        }
    }
}

/// The input's clock in words, as Quartz Correction gives it.
struct ClockWords {
    /// "20.2 ppm fast", or "Not Timed".
    value: String,
    hint: String,
}

/// A reading's limit in short in Title Case, for its chip: "9 s of Beats",
/// "3% Clipped", "28800 bph Heard".
fn chip_words(short: &str) -> String {
    short
        .split(' ')
        .enumerate()
        .map(|(n, w)| {
            let keep = matches!(w, "s" | "bph" | "ms" | "ppm" | "is")
                || (n > 0 && matches!(w, "a" | "of" | "by" | "the"))
                || w.chars().next().is_none_or(|c| !c.is_alphabetic());
            if keep {
                w.to_string()
            } else {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().chain(c).collect())
                    .unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` then `tail`, the text cut short with "…" where the two are
/// wider than `room`, so the tail always shows.
fn elide(ui: &egui::Ui, text: &str, tail: &str, font: &egui::FontId, room: f32) -> String {
    let wide = |t: &str| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
    };
    let whole = format!("{text}{tail}");
    if wide(&whole) <= room {
        return whole;
    }
    let chars: Vec<char> = text.chars().collect();
    let cut = |n: usize| {
        format!(
            "{}…{tail}",
            chars[..n].iter().collect::<String>().trim_end()
        )
    };
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if wide(&cut(mid)) <= room {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    cut(lo)
}

/// The Calibre card's figure, when it is words and not the pop-up: the
/// calibre, or "No Calibre", at the readings' figure size, smaller where
/// the card is too narrow for it, as a figure is.
fn calibre_figure(ui: &mut egui::Ui, text: &str, colour: Color32) -> egui::Response {
    let room = ui.available_width();
    let wide = ui
        .painter()
        .layout_no_wrap(text.to_string(), theme::display(theme::FIGURE_PT), colour)
        .size()
        .x;
    let size = if wide > room {
        (theme::FIGURE_PT * room / wide).floor().max(12.0)
    } else {
        theme::FIGURE_PT
    };
    ui.add(
        egui::Label::new(RichText::new(text).font(theme::display(size)).color(colour)).truncate(),
    )
}

/// The USB microphone behind the picked input, for its automatic gain
/// switch on macOS: the one plugged in where the input's id says, else the
/// one of its name. Where two answer to that id (one serial number on
/// both), two inputs have that name, or the input isn't listed, none is
/// guessed: the switch is unread, and says why (#4168).
fn usb_agc_of(
    mut list: Vec<mixer::UsbAgc>,
    inputs: &[InputDevice],
    picked: Option<&str>,
) -> Option<mixer::UsbAgc> {
    let own = |m: &mixer::UsbAgc| picked.is_some_and(|id| m.is_input(id));
    let (mut found, unsure) = match list.iter().position(own) {
        Some(i) => {
            let at = list[i].location;
            let unsure = list.iter().any(|m| own(m) && m.location != at);
            (list.swap_remove(i), unsure)
        }
        None => {
            let name = (inputs.iter())
                .find(|d| Some(d.id.as_str()) == picked)
                .map(|d| d.name.as_str());
            let alone = |n| inputs.iter().filter(|d| d.name == n).count() == 1;
            let unsure = picked.is_some() && !name.is_some_and(alone);
            let found = usb_agc_for(list, picked.map(|id| name.unwrap_or(id)))?;
            (found, unsure)
        }
    };
    if unsure {
        found.before = None;
        found.error = Some("the app can't tell which USB microphone this is".into());
    }
    Some(found)
}

/// The USB microphone of an input's name: the one whose name the input's carries (or the other way
/// round), or for the system default (`label` `None`) the only one there
/// is.
fn usb_agc_for(list: Vec<mixer::UsbAgc>, label: Option<&str>) -> Option<mixer::UsbAgc> {
    let named = |m: &mixer::UsbAgc| {
        let (a, b) = (m.name.to_lowercase(), label?.to_lowercase());
        (!a.is_empty() && (a.contains(&b) || b.contains(&a))).then_some(())
    };
    if label.is_none() && list.len() == 1 {
        return list.into_iter().next();
    }
    list.into_iter().find(|m| named(m).is_some())
}

/// Open the system's sound input settings, where the input volume is set
/// on a system whose inputs the app can't turn up or down.
fn open_sound_settings() -> std::io::Result<()> {
    let (program, page) = if cfg!(target_os = "macos") {
        // System Settings (macOS 13 and later) and System Preferences
        // before it name the page differently.
        let major = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|v| v.trim().split('.').next()?.parse::<u32>().ok());
        let page = if major.is_some_and(|m| m < 13) {
            "x-apple.systempreferences:com.apple.preference.sound?input"
        } else {
            "x-apple.systempreferences:com.apple.Sound-Settings.extension?input"
        };
        ("open", page)
    } else if cfg!(target_os = "windows") {
        ("explorer", "ms-settings:sound")
    } else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "no sound settings page to open on this system",
        ));
    };
    std::process::Command::new(program)
        .arg(page)
        .spawn()
        .map(|_| ())
}

/// The layout's version: a layout saved before this one is replaced by the
/// default once, as the panes moved.
/// 3: the charts and the distributions became one pane each.
pub(crate) const LAYOUT: u32 = 3;

/// After a drag moves a tab out of a tab group, egui_tiles can leave the
/// group's active tab pointing at the tile that left, so the group shows
/// nothing. Point every group back at one of its own tabs.
fn repair_tabs(tree: &mut Tree<Pane>) {
    for tile in tree.tiles.tiles_mut() {
        if let egui_tiles::Tile::Container(egui_tiles::Container::Tabs(t)) = tile {
            if t.active.is_none_or(|a| !t.children.contains(&a)) {
                t.active = t.children.first().copied();
            }
        }
    }
}

/// A layout saved before a pane existed (Steadiness, Scope, Positions
/// Test), with it added
/// as a tab beside the profile (or at the top, if the profile is not in
/// tabs).
fn add_missing(tree: &mut Tree<Pane>, pane: Pane) {
    if tree.tiles.find_pane(&pane).is_some() {
        return;
    }
    let pane = tree.tiles.insert_pane(pane);
    let host = tree
        .tiles
        .find_pane(&Pane::Sound)
        .and_then(|sound| tree.tiles.parent_of(sound))
        .filter(|&id| {
            matches!(
                tree.tiles.get(id),
                Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(_)))
            )
        })
        .or(tree.root());
    if let Some(Some(egui_tiles::Tile::Container(c))) = host.map(|id| tree.tiles.get_mut(id)) {
        c.add_child(pane);
    }
}

/// The least height a pane is laid out at, one above another, and the
/// least width, side by side: room for its toolbar and one plot.
const MIN_PANE_H: f32 = 140.0;
const MIN_PANE_W: f32 = 240.0;
/// The window's margin at the sides of the panes and below them.
const BENCH_MARGIN: f32 = 12.0;
/// The height of a pane's tab bar.
const TAB_BAR_H: f32 = 24.0;

/// Each Steadiness pane's series, at least one shown; a pane not set yet
/// takes `old`, the choice the one Steadiness pane had, unless that was
/// every series, which older apps wrote whatever was chosen: those panes
/// show Rate alone, as at first.
fn steady_series_from(
    shown: Vec<(steady::View, [bool; 3])>,
    old: [bool; 3],
) -> std::collections::BTreeMap<steady::View, [bool; 3]> {
    let every = Some(old).filter(|s| *s != [true; 3]);
    shown
        .into_iter()
        .chain(
            Pane::STEADY
                .iter()
                .filter_map(|p| Some((p.steady_view()?, every?))),
        )
        .filter(|(_, s)| s.contains(&true))
        .fold(Default::default(), |mut m, (v, s)| {
            m.entry(v).or_insert(s);
            m
        })
}

/// A saved pane layout brought up to this app's panes: Watches out, as a
/// view of the window now, and each pane added since in.
fn upgraded_layout(mut p: Tree<Pane>) -> Tree<Pane> {
    if let Some(w) = p.tiles.find_pane(&Pane::Watch) {
        p.remove_recursively(w);
    }
    add_missing(&mut p, Pane::SteadyReadings);
    // The views that were choices in the one Steadiness pane join
    // it hidden, each to be shown from its icon.
    for v in Pane::STEADY.into_iter().skip(1) {
        if p.tiles.find_pane(&v).is_none() {
            add_missing(&mut p, v);
            set_pane_visible(&mut p.tiles, v, false);
        }
    }
    add_missing(&mut p, Pane::Scope);
    add_missing(&mut p, Pane::Isochronism);
    add_missing(&mut p, Pane::PositionsTest);
    if p.tiles.find_pane(&Pane::DynamicPoise).is_none() {
        add_missing(&mut p, Pane::DynamicPoise);
        set_pane_visible(&mut p.tiles, Pane::DynamicPoise, false);
    }
    if p.tiles.find_pane(&Pane::Complication).is_none() {
        add_missing(&mut p, Pane::Complication);
        set_pane_visible(&mut p.tiles, Pane::Complication, false);
    }
    if p.tiles.find_pane(&Pane::PowerReserve).is_none() {
        add_missing(&mut p, Pane::PowerReserve);
        set_pane_visible(&mut p.tiles, Pane::PowerReserve, false);
    }
    if p.tiles.find_pane(&Pane::TestPlan).is_none() {
        add_missing(&mut p, Pane::TestPlan);
        set_pane_visible(&mut p.tiles, Pane::TestPlan, false);
    }
    if p.tiles.find_pane(&Pane::Stand).is_none() {
        add_missing(&mut p, Pane::Stand);
        set_pane_visible(&mut p.tiles, Pane::Stand, false);
    }
    if p.tiles.find_pane(&Pane::Notes).is_none() {
        add_missing(&mut p, Pane::Notes);
        set_pane_visible(&mut p.tiles, Pane::Notes, false);
    }
    p
}

/// A group of the pane icons: its name, its hover and its panes.
type PaneGroup = (&'static str, &'static str, &'static [Pane]);

/// The pane icons' groups: the core panes, unnamed, then Analysis and
/// Tests.
fn pane_groups() -> [PaneGroup; 3] {
    [
        ("", "", &Pane::CORE),
        (
            "Analysis",
            "The readings over the take as charts and as distributions, how the rate, \
             amplitude and beat error each change over the session, from the same tests \
             the command line runs, and how the rate moves with the amplitude: each \
             view a pane of its own, so two can sit side by side",
            &Pane::ANALYSIS,
        ),
        (
            "Tests",
            "The Test Plan and the guided tests: Positions Test, Dynamic Poise, Complication \
             and Power Reserve, each with its results",
            &Pane::TESTS,
        ),
    ]
}

/// Which of `groups` fold into a menu: where the bar is too narrow for
/// every icon, the largest groups fold into a menu under their name,
/// until the rest fit.
fn folded_groups(ui: &egui::Ui, groups: &[PaneGroup; 3]) -> [bool; 5] {
    let small = egui::TextStyle::Small.resolve(ui.style());
    let words = |ui: &egui::Ui, t: &str| {
        ui.fonts_mut(|f| f.layout_no_wrap(t.to_string(), small.clone(), Color32::WHITE))
            .size()
            .x
    };
    let icon_w = 28.0;
    let open_w = |ui: &egui::Ui, name: &str, n: usize| {
        let label = if name.is_empty() {
            0.0
        } else {
            14.0 + words(ui, name) + 4.0
        };
        label + n as f32 * icon_w
    };
    let folded_w = |ui: &egui::Ui, name: &str| 14.0 + words(ui, name) + 28.0;
    let mut folded = [false; 5];
    let width = |folded: &[bool; 5], ui: &egui::Ui| {
        groups
            .iter()
            .zip(folded)
            .map(|((name, _, panes), &f)| {
                if f {
                    folded_w(ui, name)
                } else {
                    open_w(ui, name, panes.len())
                }
            })
            .sum::<f32>()
            + 14.0
            + 2.0 * icon_w
    };
    let room = ui.available_width();
    let mut order: Vec<usize> = (1..groups.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(groups[i].2.len()));
    for i in order {
        if width(&folded, ui) <= room {
            break;
        }
        folded[i] = true;
    }
    folded
}

/// Each row or column of panes' shares, to see which a drag changed.
fn shares_of(tiles: &Tiles<Pane>) -> std::collections::HashMap<TileId, Vec<u32>> {
    tiles
        .tile_ids()
        .filter_map(|id| match tiles.get(id) {
            Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(l))) => Some((
                id,
                l.children.iter().map(|&c| l.shares[c].to_bits()).collect(),
            )),
            _ => None,
        })
        .collect()
}

/// The status bar's progress words while a take is read: how far, as the
/// take's name is already at the left of the bar.
fn batch_words(frac: f64, known: bool) -> String {
    if known {
        format!("Analysing, {:.0}%", frac * 100.0)
    } else {
        "Analysing…".to_string()
    }
}

/// Bring the row holding `pane` (its tabs, or the pane itself) up to `h`
/// points where it is shorter, no more than half the rows' room, so the
/// rows above keep the larger part, the other rows sharing the rest as
/// they did; from where the panes were last laid out. Never down: other
/// panes share the row (#3501). Nor for a pane hidden or tucked away,
/// which has no part of it.
fn grow_row(tiles: &mut Tiles<Pane>, pane: Pane, h: f32) {
    let Some(id) = tiles.find_pane(&pane).filter(|&id| tiles.is_visible(id)) else {
        return;
    };
    let row = tiles
        .parent_of(id)
        .filter(|&p| {
            matches!(
                tiles.get(p),
                Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(_)))
            )
        })
        .unwrap_or(id);
    let (Some(linear), Some(now)) = (tiles.parent_of(row), tiles.rect(row)) else {
        return;
    };
    let Some(rect) = tiles.rect(linear) else {
        return;
    };
    let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(l))) = tiles.get(linear)
    else {
        return;
    };
    let shown: Vec<TileId> = l
        .children
        .iter()
        .copied()
        .filter(|&c| tiles.is_visible(c))
        .collect();
    let room = rect.height() - 8.0 * (shown.len() as f32 - 1.0);
    // Grown, never past half the room, nor into another row's least.
    let others_least = MIN_PANE_H * (shown.len() as f32 - 1.0);
    let h = h.min(room / 2.0).min(room - others_least);
    if l.dir != LinearDir::Vertical || shown.len() < 2 || now.height() >= h {
        return;
    }
    let others: f32 = shown
        .iter()
        .filter(|&&c| c != row)
        .map(|&c| l.shares[c])
        .sum();
    let f = h / room;
    if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(l))) =
        tiles.get_mut(linear)
    {
        l.shares.set_share(row, others * f / (1.0 - f));
    }
}

/// Whether a saved layout holds every pane exactly once.
fn layout_is_whole(tree: &Tree<Pane>) -> bool {
    let panes: Vec<Pane> = tree
        .tiles
        .tiles()
        .filter_map(|t| match t {
            egui_tiles::Tile::Pane(p) => Some(*p),
            _ => None,
        })
        .collect();
    panes.len() == Pane::ALL.len() && Pane::ALL.iter().all(|p| panes.contains(p))
}

/// Whether a pane is shown.
fn pane_visible(tiles: &Tiles<Pane>, pane: Pane) -> bool {
    tiles
        .find_pane(&pane)
        .is_some_and(|id| tiles.is_visible(id))
}

/// Show or hide a pane. A hidden pane keeps its place, so it comes back
/// where it was.
fn set_pane_visible(tiles: &mut Tiles<Pane>, pane: Pane, visible: bool) {
    if let Some(id) = tiles.find_pane(&pane) {
        tiles.set_visible(id, visible);
        sync_containers(tiles);
    }
}

/// Hide every container with nothing visible in it, and show the rest, so
/// hidden panes leave no empty frame or tab bar behind.
fn sync_containers(tiles: &mut Tiles<Pane>) {
    loop {
        let mut changed = false;
        let ids: Vec<TileId> = tiles.tile_ids().collect();
        for id in ids {
            let Some(c) = tiles.get_container(id) else {
                continue;
            };
            let any = c.children().any(|&c| tiles.is_visible(c));
            if any != tiles.is_visible(id) {
                tiles.set_visible(id, any);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

/// Shares labelled up the probability plot, percent, as on probability
/// paper.
const PROBABILITY_MARKS: [(f64, &str); 11] = [
    (0.1, "0.1%"),
    (1.0, "1%"),
    (5.0, "5%"),
    (10.0, "10%"),
    (25.0, "25%"),
    (50.0, "50%"),
    (75.0, "75%"),
    (90.0, "90%"),
    (95.0, "95%"),
    (99.0, "99%"),
    (99.9, "99.9%"),
];

/// The longest a frame spends saving and reading sound that has come in;
/// any more waits for the next frame.
const FRAME_BUDGET: Duration = Duration::from_millis(20);
/// The same for [`TimegrapherApp::pump`], which runs off the window's
/// thread and only holds the window up while it works.
pub(crate) const PUMP_BUDGET: Duration = Duration::from_millis(50);
/// Strip widths offered, ms either side of the centre. 62.5 ms is half a
/// beat at 28,800 bph, the widest view in which tick and tock can't wrap
/// onto each other; the wider ones keep a long take's drift from wrapping.
const WIDTHS: [f64; 16] = [
    1.0, 2.5, 5.0, 10.0, 20.0, 50.0, 62.5, 100.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0,
    30_000.0, 60_000.0,
];
/// Strip lengths offered, seconds: from a few seconds of beats to a two-hour
/// run. Fit, the whole session, is a switch of its own beside them.
const SPANS: [f64; 11] = [
    10.0, 30.0, 60.0, 300.0, 1800.0, 3600.0, 7200.0, 21_600.0, 86_400.0, 172_800.0, 259_200.0,
];

/// The strip's width either side of the centre: ±250 ms, ±2 s.
fn width_label(v: f64) -> String {
    if v >= 1000.0 {
        format!("±{} s", fields::plain(v / 1000.0))
    } else {
        format!("±{} ms", fields::plain(v))
    }
}

/// A width typed as 250, ±250 ms or ±2 s, in ms.
fn parse_width(s: &str) -> Option<f64> {
    let t = s.trim().to_lowercase();
    let v = fields::parse_number(&t)?;
    Some(if t.ends_with('s') && !t.ends_with("ms") {
        v * 1000.0
    } else {
        v
    })
}

/// The strip's width, as its field shows and reads it.
const HALF_WIDTH: Format = Format {
    show: width_label,
    parse: parse_width,
};
/// Settle times offered on the Positions Test pane, seconds.
const SETTLES: [f64; 4] = [10.0, 20.0, 30.0, 60.0];
/// Measure times offered on the Positions Test pane, seconds.
const MEASURES: [f64; 6] = [30.0, 60.0, 90.0, 120.0, 180.0, 300.0];
/// Lift angles offered, degrees.
const LIFTS: [f64; 7] = [44.0, 49.0, 50.0, 52.0, 53.0, 55.0, 59.0];

const MS: Format = Format {
    show: fields::plain,
    parse: fields::parse_number,
};
/// A Cycle's hours, with their h, typed as hours or as any length
/// ("30 min").
const HOURS: Format = Format {
    show: show_hours,
    parse: fields::parse_hours,
};
fn show_hours(v: f64) -> String {
    format!("{} h", fields::hours(v))
}
/// An angle in whole or half degrees, with its °.
const DEGREES: Format = Format {
    show: show_degrees,
    parse: fields::parse_number,
};
fn show_degrees(v: f64) -> String {
    format!("{}°", fields::plain(v))
}
/// A wheel's period: as many decimals as it has, up to three (3.75 s).
const DURATION: Format = Format {
    show: fields::duration,
    parse: fields::parse_duration,
};

/// One point of the charts over time.
/// One line on a reading's chart over the session.
#[derive(Clone)]
struct ChartLine {
    name: String,
    /// Its value in a reading.
    of: fn(&TrendPoint) -> Option<f64>,
    color: Color32,
    style: LineStyle,
    /// The swatch beside its value under the pointer.
    key: Color32,
    /// A colour drawn solid under the dashed line, showing in its gaps:
    /// Tick's and Tock's amplitude dash violet with blue or deep orange.
    under: Option<Color32>,
    /// The reading itself, drawn heavier than the lines beside it.
    main: bool,
    /// A point's ±, as its card shows it, to write the point's value to
    /// the decimals the card does (#1063).
    se: fn(&TrendPoint) -> Option<f64>,
}

/// How long the Listen button takes no tap after it replaces Stop, s: a
/// lagging window can still show Stop for a moment after it has gone.
const LISTEN_SETTLE_S: f64 = 0.5;

/// The Listen button's state now (`now`, s), from last frame's (`None` when
/// Stop stood there): when its count began, from the frame after Listen first
/// shows, and whether the latest press came [`LISTEN_SETTLE_S`] after that.
/// A press delivered sooner was made while Stop was on screen (#725).
fn listen_tap(was: Option<(f64, bool)>, now: f64, pressed: bool) -> (f64, bool) {
    let (since, armed) = was.map_or((f64::INFINITY, false), |(t, a)| (t.min(now), a));
    let settled = since.is_finite() && now - since >= LISTEN_SETTLE_S;
    (since, if pressed { settled } else { armed })
}

/// The key a run of readings is kept under: its averaging time in ms.
fn trend_key(seconds: f64) -> u64 {
    (seconds * 1000.0).round() as u64
}

/// A reading of a chart over time: core's trend reading.
type TrendPoint = timegrapher_core::live::TrendReading;

/// Where each position began, seconds, and the position, oldest first.
type Stretches = Vec<(f64, Position)>;

struct Batch {
    rx: std::sync::mpsc::Receiver<Result<Option<Opened>, String>>,
    progress: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Set to stop the analysis.
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    duration_s: Option<f64>,
    label: String,
    started: Instant,
    /// How many files, and the first and last names, for a folder.
    files: usize,
    first: String,
    last: String,
    /// The positions the take's session file gives, to mark once it is in.
    stretches: Vec<(f64, Position)>,
    /// The settling before each position's readings, from the same file.
    settles: Vec<(f64, f64)>,
    /// Where the files' order disagrees with when they were written.
    order_note: Option<String>,
}

/// A copy of the session's sound being written on a thread of its own,
/// so the window and listening carry on meanwhile.
struct Saving {
    thread: std::thread::JoinHandle<std::io::Result<SavedCopy>>,
    /// The take's folder.
    dest: PathBuf,
    /// The folder it is in, for the next Save… to start in.
    parent: PathBuf,
    /// Seconds of sound it holds.
    secs: f64,
    metadata: session::MetadataSnapshot,
    /// Read the library again once it is written: a new take in a watch.
    rescan: bool,
    /// A take recording into its folder as it goes, which says nothing
    /// when it is done.
    streamed: Streamed,
}

/// Whether a save is one of a take recording into its folder as it goes
/// ([`TimegrapherApp::stream_tick`]).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Streamed {
    No,
    Yes,
}

use kept_analysis::AnalysisSave;
use timegrapher_core::recorder::{STREAM_EVERY_S, STREAM_RETRY};

impl Drop for Batch {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Unwound through the analysis to stop it when it is cancelled.
struct Cancelled;

/// What a full-wind search was made for: the watch, the Wind setting,
/// the minute, and the watch's takes folder: when it last changed and
/// the takes in it, as a folder's time can stay the same over a take
/// added and removed at once (on Windows, within its time's resolution).
type FullWindKey = (
    Option<String>,
    bool,
    i64,
    Option<std::time::SystemTime>,
    Vec<std::ffi::OsString>,
);

pub struct TimegrapherApp {
    /// Report a Problem.
    report: ReportDialog,
    updates: crate::update::Updates,
    /// What an earlier run left unsaved, and its crash (#3685).
    last_run: unsaved::LastRun,
    /// The app's own settings file ([`crate::settings_file`]).
    settings_file: Option<PathBuf>,
    /// That file as this copy of the app last read or wrote it.
    settings_seen: Option<Settings>,
    /// The Watches folder and the count of stations at the last frame,
    /// and whether Settings was open.
    settings_were: Option<(Option<PathBuf>, usize, bool)>,
    /// What became of settings that couldn't be read, till OK is pressed.
    settings_unread: Option<String>,
    /// Why the last save of the settings failed, till one works (#4057).
    settings_unsaved: Option<String>,
    update_dialog: Option<dialogs::UpdateDialog>,
    /// Look for a newer release each time the app starts.
    check_at_start: bool,
    /// Keep the computer from sleeping on its own while listening.
    keep_awake: bool,
    /// Stop With No Beat (#1934): stop listening by itself once no beat
    /// has been heard for `no_beat_stop_min` minutes.
    no_beat_stop: bool,
    no_beat_stop_min: u32,
    /// Listen to the microphone as soon as the app opens.
    listen_at_open: bool,
    /// The command run after a take is saved ([`crate::after_save`]).
    after_save_command: String,
    /// Settings › General › Position Names (#1994).
    position_names: position::Names,
    /// The inputs whose automatic gain is left on (Settings > Stations).
    agc_on: Vec<String>,
    /// The inputs read and heard through the USB whine filter (#3015).
    usb_whine_on: Vec<String>,
    /// Settings › Stations (#1862, #3030): each station's name, its
    /// microphone as kept and whether it is set up; never empty. The
    /// bench's own station has its microphone picked on the bench
    /// ([`stations`]).
    stations: Vec<Station>,
    /// The stands found for Settings › Stations, and the look or wiggle
    /// running (#3030).
    stands: stand_row::Stands,
    /// The computer's temperature sensor (#739).
    probe: temperature::Probe,
    /// The E-STOP holding stands until All Clear (#3285).
    e_stop: Option<e_stop::EStop>,
    /// Esc pressed this frame, caught before egui read the input.
    esc_pressed: bool,
    /// Keys held as Esc was pressed, until each is let go (#3649).
    esc_let_go: std::collections::HashSet<egui::Key>,
    /// The test plans kept, app-wide, and the Edit Plan sheet (#3062).
    plans: test_plan_pane::Plans,
    /// The watch reports and the shop's details kept (#1866).
    reports: report_cards::Reports,
    /// Set Up the Microphone is open (the first launch).
    setup_sheet: bool,
    /// Set Up the Microphone has tried listening once.
    setup_tried: bool,
    /// Why the computer isn't being kept awake although asked, set by the
    /// listening thread.
    pub(crate) awake_fault: Option<String>,
    /// That the listening thread didn't start, and why, or crashed: then
    /// sound is only taken while the window draws.
    pub(crate) pump_fault: Option<String>,
    /// The user's calibres, the short list and the recent picks.
    cal: calibre_ui::Calibres,
    /// The Settings window, open at a section, and the kept clocks as read
    /// when it opened or last changed.
    settings_tab: Option<Tab>,
    /// The section Settings opened at last, to open at again.
    settings_last: Tab,
    kept_clocks: Result<clockstore::ClockStore, String>,
    /// The kept clock Forget is asking about.
    forget_ask: Option<clockstore::DeviceClock>,
    /// The library's folder when the user chose one; `None` is the default, `~/Timegrapher Data`.
    library_dir: Option<PathBuf>,
    /// The library as read when Settings opened or it last changed:
    /// `Ok(None)` while there is none at its folder.
    library: Result<Option<library::Library>, String>,
    /// Asking before something throws away unsaved sound.
    confirm: Option<Confirm>,
    /// The station Remove Station removes once its tab's close question is
    /// answered ([`Self::remove_station_asked`]).
    station_removing: Option<usize>,
    /// The window may close: the user has said what to do with the sound.
    may_close: bool,
    /// A save that a close waited for failed, so Quit's question is asked
    /// ([`Self::save_error`]).
    quit_save_failed: bool,
    /// The window's close waits for a test plan or a guided test to be
    /// stopped, or goes on with it ([`Self::quit_asks_about_tests`]).
    quit_stops_test: bool,
    /// Light, dark or following the system, kept for the next start.
    theme: egui::ThemePreference,

    message: Option<(String, bool)>,
    /// The tab whose bench said the message; None for the app's own
    /// ([`Self::message_here`]).
    message_from: Option<tabs::TabOf>,
    /// How many take tabs were opened since the start.
    take_tabs: u64,
    /// The Watches view's own state.
    watches_view: watches_view::WatchesView,
    /// Notes on takes no longer on a bench, not written yet.
    notes_owed: Vec<notes_pane::Note>,
    /// The Notes pane was drawn in the last frame.
    notes_drawn: bool,
    /// The bench: the take on show, recorded, read, tested, drawn and kept.
    bench: bench::Bench,
    /// The other benches, each its own station's, in tab order with the
    /// one on show left out (#1862): they record, follow a Power Reserve
    /// Test and Stop With No Beat, and finish their saves and reads, but
    /// draw nothing (#1830). A Positions Test's steps go on only while
    /// its bench shows.
    hidden: Vec<bench::Bench>,
    /// The computer's inputs as last listed, whichever bench listed them
    /// (#4422).
    devices: Vec<InputDevice>,
    /// Each station with no bench's microphone level, as last read for
    /// its card in Settings › Stations (#3240), by its microphone.
    idle_levels: std::collections::HashMap<Option<String>, input_meter::InputMeter>,
    /// The station whose name is being edited, its field, and the name it
    /// had when the edit began (#3269).
    name_edit: Option<(usize, egui::Id, String)>,
    /// Each station card's live view while Settings › Stations is open
    /// (#3247).
    scopes: card_scope::CardScopes,
    /// Saved hours still WAVs being kept as FLAC, from start-up (#503):
    /// the library's, whichever bench shows.
    wav_keep: Option<library_folder::WavKeep>,
    /// A move of the Watches folder under way: where to, and its outcome
    /// when done. The library's, so every bench's writes wait for it
    /// (#2718).
    library_moving: Option<(PathBuf, LibraryMove)>,
    /// How far that move has got.
    library_copied: std::sync::Arc<timegrapher_core::copied::Copied>,
    /// What went wrong in the last Move Watches…, said under its button in
    /// Settings too, whose backdrop dims the status bar (#3908), until
    /// another of its buttons is pressed or Settings is opened again.
    library_move_failed: Option<String>,
    /// When [`Self::take_over_library`] last asked.
    take_over_asked: Option<Instant>,
    /// Where the bench on show sits among them all, in tab order.
    shown_at: usize,
    /// The settings' choices as last set, and as the bench on show had them
    /// then: looked at each frame and as another bench shows
    /// ([`Self::choices`]).
    choices_before: Option<(bench::Choices, bench::Choices)>,
}

impl TimegrapherApp {
    /// The app on the settings `kept`, saying so where they couldn't be
    /// read.
    pub fn opened(file: Option<PathBuf>, kept: crate::settings_file::Opened) -> Self {
        let mut app = Self::new(file, kept.settings);
        app.settings_file = kept.file;
        app.settings_unread = kept.said;
        app.settings_seen = Some(kept.read.unwrap_or_else(|| app.settings()));
        app
    }

    pub fn new(file: Option<PathBuf>, saved: Option<Settings>) -> Self {
        // No device is touched at launch: see `devices_listed`.
        // A take in Watches is opened by its name there, however it was given.
        let library = (saved.as_ref().and_then(|s| s.library.clone()))
            .or_else(library_folder::default_library);
        let file = file.map(|f| library.map_or(f.clone(), |l| library::named_in(&l, &f)));
        let mut app = Self::with_devices(Vec::new(), None);
        app.bench.recording.devices_listed = false;
        app.cal = calibre_ui::Calibres::open(timegrapher_core::calibre_store::default_path());
        if let Some(s) = saved {
            app.apply_settings(s);
        }
        if file.is_none() {
            app.at_launch();
        }
        app.last_run.crash = applog::dir().and_then(|d| applog::unseen_crashes(&d).pop());
        app.last_run.kept = kept_sounds(&scratch_dir());
        app.read_library();
        // The take asked for at launch is read as one opened later is: with
        // the settings, the user's calibres and the watches known (#4631).
        if let Some(f) = file {
            app.station_tabs_settled();
            app.open_in_tab(f, None);
        }
        // A step kept before #3705 takes the positions the Positions Test
        // holds now, once.
        app.plans = test_plan_pane::Plans::at(
            timegrapher_core::plan::store::path(),
            app.plan_timings(),
            app.bench.test.test_positions.picked(),
        );
        app.reports = report_cards::Reports::at(timegrapher_core::watch_report::store::path());
        app.stop_cut_short_plans();
        app.restore_paused_plans();
        app.keep_saved_wavs();
        app.bench.recording.check_pending = app.check_at_start;
        app
    }

    /// Once the microphone is set up the app opens listening; the first
    /// time it asks which microphone first. Not with a recording asked for,
    /// which opens instead.
    fn at_launch(&mut self) {
        let station = self.station();
        let (set_up, declined) = (station.mic_set_up, station.setup_declined);
        self.bench.recording.listen_pending = set_up && self.listen_at_open;
        self.setup_sheet = !set_up && !declined;
    }

    /// The views and choices kept from the last time the app ran.
    pub fn settings(&self) -> Settings {
        let (first, stations) = self.stations_written();
        let set = self.choices();
        Settings {
            device: first.mic,
            average_s: set.average_s,
            view: self.first_panes(),
            folded: self.watches_view.folded.iter().cloned().collect(),
            theme: self.theme,
            positions_settle_s: set.settle_s,
            ten_positions: set.ten_positions,
            reserve_positions: reserve_cycle::kept(&set.reserve_positions),
            test_sphere: set.test_sphere,
            test_positions: Some(set.test_positions).filter(|p| *p != RunDownPositions::CycleSix),
            positions_list: serde_json::Value::Null,
            my_list: serde_json::Value::Null,
            positions_measure_s: set.measure_s,
            // Drop legacy entries only after their user-catalogue save succeeds.
            custom_calibres: self.cal.pending_legacy().to_vec(),
            recent_calibres: self.cal.recent.clone(),
            short_added: self.cal.short_added.clone(),
            short_removed: self.cal.short_removed.clone(),
            check_updates: self.check_at_start,
            keep_awake: self.keep_awake,
            no_beat_stop: self.no_beat_stop,
            no_beat_stop_min: self.no_beat_stop_min,
            listen_at_open: self.listen_at_open,
            stand_details_open: self.stands.details_open,
            stand_details_on_drawing: self.stands.details_on_drawing,
            stand_read_every: self.stands.read_every,
            mic_set_up: first.mic_set_up,
            setup_declined: first.setup_declined,
            stations,
            library: self.library_dir.clone(),
            settings_section: self.settings_last.key().into(),
            agc_on: self.agc_on.clone(),
            usb_whine_on: self.usb_whine_on.clone(),
            mic_cards: self.stands.pairing.mic_cards.clone(),
            stands_asked: self.stands.pairing.stands_asked.clone(),
            watch_list_shows: self.watches_view.watch_list_shows.clone(),
            after_save_command: self.after_save_command.clone(),
            position_names: self.position_names,
            hearing: self.bench.recording.hearing.kept(),
        }
    }

    /// Put back the views and choices from the last time. The bench
    /// listens for the first station, so its panes go back as that
    /// station's bench had them ([`pane_view::PaneView::restore`]).
    pub fn apply_settings(&mut self, s: Settings) {
        self.bench.test.test_positions = s.positions_picked();
        self.bench.test.test_sphere = s.test_sphere;
        self.bench.test.reserve_positions = s.reserve_picked(&self.bench.test.test_positions);
        let Settings {
            device,
            stations,
            average_s,
            view,
            folded,
            theme,
            positions_settle_s,
            positions_measure_s,
            ten_positions,
            reserve_positions: _,
            test_positions: _,
            test_sphere: _,
            positions_list: _,
            my_list: _,
            custom_calibres,
            recent_calibres,
            short_added,
            short_removed,
            check_updates,
            keep_awake,
            no_beat_stop,
            no_beat_stop_min,
            listen_at_open,
            stand_details_open,
            stand_details_on_drawing,
            stand_read_every,
            mic_set_up,
            setup_declined,
            library,
            settings_section,
            agc_on,
            usb_whine_on,
            mic_cards,
            stands_asked,
            watch_list_shows,
            after_save_command,
            position_names: names,
            hearing,
        } = s;
        (self.after_save_command, self.agc_on) = (after_save_command, agc_on);
        self.usb_whine_on = usb_whine_on;
        self.stands.pairing.mic_cards = mic_cards;
        self.stands.pairing.stands_asked = stands_asked;
        self.settings_last = Tab::from_key(&settings_section);
        (self.listen_at_open, self.bench.test.ten_positions) = (listen_at_open, ten_positions);
        self.stands.details_open = stand_details_open;
        self.stands.details_on_drawing = stand_details_on_drawing;
        self.stands.read_every = stand_read_every;
        (self.library_dir, self.watches_view.watch_list_shows) = (library, watch_list_shows);
        (self.watches_view.folded, self.position_names) = (folded.into_iter().collect(), names);
        (self.check_at_start, self.keep_awake) = (check_updates, keep_awake);
        self.no_beat_stop = no_beat_stop;
        self.no_beat_stop_min = power_reserve::no_beat_stop_min(no_beat_stop_min);
        // One Average Over for every pane; a pane's own time, saved by an
        // older app, is read and left out.
        if AVERAGES.contains(&average_s) {
            self.set_average(average_s);
        }
        self.restore_calibres(custom_calibres, recent_calibres, short_added, short_removed);
        self.restore_stations(stations, (device, mic_set_up, setup_declined), hearing);
        self.theme = theme;
        self.set_positions_times(positions_settle_s, positions_measure_s);
        self.bench.panes_view.restore(view);
    }

    /// The calibres typed in by an older version moved to the user
    /// calibre file, and the recent and short lists put back.
    fn restore_calibres(
        &mut self,
        custom: Vec<crate::settings::CustomCalibre>,
        recent: Vec<String>,
        added: Vec<String>,
        removed: Vec<String>,
    ) {
        self.cal.migrate(custom);
        self.cal.restore(recent, added, removed);
    }

    /// The input `device` saved last time, checked against the inputs
    /// when they are listed, and how it was heard (#2236).
    fn restore_microphone(&mut self, device: Option<String>, hearing: HearingSettings) {
        self.bench.recording.hearing.restore(hearing);
        let Some(d) = device else { return };
        let rec = &mut self.bench.recording;
        let there =
            !rec.devices_listed || capture::choices(&self.devices).iter().any(|c| c.id == d);
        match there {
            true => rec.device = Some(d),
            false => rec.unplugged = Some((d, rec.device.clone())),
        }
    }

    /// The Positions Test's settle and measure times, each kept in its
    /// range.
    pub(crate) fn set_positions_times(&mut self, settle_s: f64, measure_s: f64) {
        self.bench.session.set_settle_s(
            settle_s.clamp(*guided::SETTLE_RANGE.start(), *guided::SETTLE_RANGE.end()),
        );
        self.bench.test.guided_measure_s =
            measure_s.clamp(*guided::MEASURE_RANGE.start(), *guided::MEASURE_RANGE.end());
    }

    /// The app with a given device list, set to the recording `file` where
    /// one is asked for, which [`Self::new`] then opens. Tests pass an empty
    /// list: listing devices from several test threads at once crashes on
    /// Windows.
    pub(crate) fn with_devices(devices: Vec<InputDevice>, file: Option<PathBuf>) -> Self {
        let device = capture::choices(&devices).first().map(|c| c.id.clone());
        TimegrapherApp {
            bench: bench::Bench::new(device, file.as_ref()),
            devices,
            hidden: Vec::new(),
            idle_levels: Default::default(),
            name_edit: None,
            scopes: Default::default(),
            wav_keep: None,
            library_moving: None,
            library_copied: std::sync::Arc::default(),
            library_move_failed: None,
            take_over_asked: None,
            shown_at: 0,
            choices_before: None,
            report: ReportDialog::default(),
            updates: Default::default(),
            last_run: Default::default(),
            settings_file: None,
            settings_seen: None,
            settings_were: None,
            settings_unread: None,
            settings_unsaved: None,
            update_dialog: None,
            check_at_start: true,
            keep_awake: true,
            no_beat_stop: true,
            no_beat_stop_min: power_reserve::NO_BEAT_STOP_DEFAULT_MIN,
            listen_at_open: true,
            after_save_command: String::new(),
            position_names: Default::default(),
            stations: vec![Station::default()],
            stands: Default::default(),
            probe: Default::default(),
            e_stop: None,
            esc_pressed: false,
            esc_let_go: Default::default(),
            plans: Default::default(),
            reports: Default::default(),
            setup_sheet: false,
            setup_tried: false,
            awake_fault: None,
            pump_fault: None,
            cal: calibre_ui::Calibres::in_memory(),
            settings_tab: None,
            settings_last: Tab::General,
            kept_clocks: Ok(clockstore::ClockStore::default()),
            forget_ask: None,
            library_dir: None,
            library: Ok(None),
            watches_view: watches_view::WatchesView::default(),
            notes_owed: Vec::new(),
            notes_drawn: false,
            confirm: None,
            station_removing: None,
            may_close: false,
            quit_save_failed: false,
            quit_stops_test: false,
            // As the settings first are.
            theme: egui::ThemePreference::System,
            agc_on: Vec::new(),
            usb_whine_on: Vec::new(),
            message: None,
            message_from: None,
            take_tabs: 0,
        }
    }

    pub(crate) fn running(&self) -> bool {
        self.bench.running()
    }

    /// Whether to hold the computer awake now: listening to the
    /// microphone or a test plan running, waiting for a step's time
    /// included (#3424), while the app asks to stay awake (`asks_awake`).
    pub(crate) fn wants_awake(&self) -> bool {
        let listens = self.running() && self.bench.session.mic();
        self.asks_awake() && (listens || self.plan_running())
    }

    /// Seconds of sound heard so far in this session, for the log.
    pub(crate) fn heard_s(&self) -> f64 {
        self.bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.duration_s())
    }

    /// Work the charts out again over the whole session, for a new
    /// averaging time or lift angle.
    fn rebuild_trend(&mut self) {
        let average_s = self.bench.take.average_s;
        let points = self
            .engine_read()
            .map_or_else(Vec::new, |l| l.trend(average_s));
        self.put_trend(points);
    }

    /// The charts from the engine's readings at the averaging time,
    /// `points`, read here or off the window's thread. A stopped take's
    /// come in its saved sound's time, which leaves the pauses out.
    fn put_trend(&mut self, mut points: Vec<TrendPoint>) {
        self.bench.results.strip_points = None;
        if self.stopped_take().is_some() {
            for p in &mut points {
                p.t = self.bench.session.elapsed_of(p.t).unwrap_or(p.t);
            }
        }
        points.retain(|p| self.bench.session.replay_reading_allowed(p.t));
        self.bench.results.trend = points;
        self.bench.results.trend_run += 1;
        self.bench.results.trend_key = self.trend_now();
    }

    /// Read the run of readings again when what it rests on changed since: the take's settings,
    /// clock, breaks or masks, or Average Over. While listening the next frame reads it (#1825).
    fn refresh_trend(&mut self) {
        if self.bench.results.trend_key != self.trend_now() && !self.running() {
            self.rebuild_trend();
        }
    }

    /// Live's first chunk read again with the file's template took over (#1327): the charts'
    /// points from its sound on are read again and a run being read in the background on the old one dropped.
    /// The strip's anchor moves with every renumbering of the beats (that one, and the sides
    /// named), so the view stays (#2318). A given-up rebuild is logged.
    fn follow_rebuild(&mut self) {
        let rec = &mut self.bench.recording;
        let Some(live) = &rec.live else {
            return;
        };
        live.follow_numbering(&mut rec.anchor, &mut rec.numbering_seen);
        let now = recording::RebuildSeen::of(live);
        let seen = std::mem::replace(&mut rec.rebuild_seen, now);
        // A template only dropped (the beat lost) leaves the points as they were read.
        if now.switch_s.is_some() && now.switch_s != seen.switch_s {
            // The points before the sound read again stand. A whole run being read is read again
            // in the background: read here, a long take's held the window for seconds (#3820).
            let from_s = live.template_stands_to_s();
            let trend = &mut self.bench.results.trend;
            trend.retain(|p| p.t < from_s);
            trend.extend(live.trend_from(from_s, self.bench.take.average_s));
            self.bench.results.trend_run += 1;
            if self.bench.results.bg.trend.is_some() {
                self.read_run_again();
            }
        }
        if let Some(why) = now.given_up.filter(|_| now.given_up != seen.given_up) {
            applog::info(&format!("Live kept its first beat template: {why}"));
        }
    }

    fn latest_s(&self) -> f64 {
        self.bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.beats().last().map_or(l.duration_s(), |b| b.time))
    }

    /// The end of the last reading with a watch heard; the end when none
    /// was.
    fn last_heard_s(&self) -> f64 {
        self.bench
            .results
            .trend
            .iter()
            .rev()
            .find(|p| p.heard)
            .map_or(f64::INFINITY, |p| p.t)
    }

    /// With Fit on, the strip's length is the session so far.
    fn follow_fit(&mut self) {
        if self.strip_fitted() {
            self.bench.panes_view.strip_end = None;
            self.bench.panes_view.strip.set_span(self.strip_end_s());
        }
    }

    fn reading(&self) -> Option<LiveReading> {
        self.reading_over(self.bench.take.average_s)
    }

    /// The newest reading, averaged over `average` seconds.
    fn reading_over(&self, average: f64) -> Option<LiveReading> {
        let live = self.bench.recording.live.as_ref()?;
        // Stopped inside a settle: the last readings of the position before
        // the move, rather than nothing: up to it, as at it the readings
        // start again.
        if let Some(at) = self.stopped_in_settle() {
            return Some(live.reading_at(at.next_down(), average));
        }
        // Nothing is read while the watch settles after a move, nor of its
        // beats from then once it falls silent (#4090).
        if self.settle_left_at(self.settle_asked_s()).is_some() {
            return None;
        }
        let reading = if !self.running() {
            self.stopped_reading(live, average)
        } else {
            live.reading(average)
        };
        self.bench
            .session
            .replay_reading_allowed(reading.time_s)
            .then_some(reading)
    }

    /// The reading at `t` in the session, as the newest is read: none
    /// while the watch settles, or where an opened test's take says the
    /// test didn't use it. The reading cards show it at the strip's
    /// newest edge when the strip is moved off the newest beats.
    fn reading_at_time(&self, t: f64) -> Option<LiveReading> {
        let live = self.bench.recording.live.as_ref()?;
        if self.settle_left_at(t).is_some() || self.not_used_at(t).is_some() {
            return None;
        }
        let average = self.bench.take.average_s;
        let mut reading = live.reading_at(t, average);
        // Just stopped, the take reads as its saved take opens (#2151), in
        // the saved sound's time, which leaves the pauses out (#3330, Norm
        // 257): live may have cut its beats at a jump its saved read
        // doesn't find, so they wait for more beats that can't come
        // (#3334, #3355). Moved back, still finding the beat is a wait
        // that ends later in the take, so it shows as the file does; only
        // the take's end reads it as saved (Norm 260 on #3361).
        if let Some(s) = self.stopped_take() {
            if let Some(at) = self.bench.session.audio_of(t) {
                let r = s.live.reading_at(at, average);
                reading = LiveReading {
                    time_s: t,
                    ..take_reads::heard_under_ten(r)
                };
            }
        }
        self.bench
            .session
            .replay_reading_allowed(reading.time_s)
            .then_some(reading)
    }

    /// Put the beats just before the strip's newest edge on the centre line.
    fn centre(&mut self) {
        let end = self.strip_end_s();
        if let Some(l) = &self.bench.recording.live {
            if let Some(bph) = l.bph_at(end) {
                let beats = l.beats();
                let breaks = self.bench.take.take_breaks.as_deref().unwrap_or_default();
                let hi = beats.partition_point(|b| b.time <= end);
                let clock = self.take_rate_clock();
                if let Some(a) =
                    Anchor::centre_on_true(&beats[..hi], 3600.0 / bph as f64, 8, breaks, clock)
                {
                    self.bench.recording.anchor = Some(a);
                }
            }
        }
    }

    /// The inputs the device menu offers.
    fn input_choices(&self) -> Vec<capture::InputChoice> {
        if self.bench.recording.all_inputs {
            self.devices
                .iter()
                .map(|d| capture::InputChoice {
                    id: d.id.clone(),
                    label: format!("{} ({})", d.name, d.id),
                    detail: String::new(),
                    is_default: d.is_default,
                })
                .collect()
        } else {
            capture::choices(&self.devices)
        }
    }

    /// Compare With: the full-wind test the 24 hours after test is set
    /// against, picked each time from the watch's own tests from 12 to 36
    /// hours ago, newest first, or loaded from a file.
    fn compare_with(&mut self, ui: &mut egui::Ui) {
        let shown = self.compare_with_text(ui);
        let listed = self.bench.test.guided_choices.len();
        let mut picked: Option<usize> = None;
        let mut from_file = false;
        theme::tool_field(
            ui,
            "Compare With",
            &format!(
                "The full-wind test this one is set against: one of the watch's own from {}, \
                 or results saved to a file",
                guided::full_wind_ago()
            ),
            |ui| {
                egui::ComboBox::from_id_salt(("compare with", listed))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (i, f) in self.bench.test.guided_choices.iter().enumerate() {
                            let on = !self.bench.test.guided_earlier_file
                                && (self.bench.test.guided_earlier.as_ref())
                                    .is_some_and(|e| e.same_test(f));
                            if ui
                                .selectable_label(on, guided::choice_text(f, self.position_names))
                                .clicked()
                            {
                                picked = Some(i);
                            }
                        }
                        if !self.bench.test.guided_choices.is_empty() {
                            ui.separator();
                        }
                        if ui
                            .selectable_label(false, RichText::new("From a File…").small())
                            .clicked()
                        {
                            from_file = true;
                        }
                    });
            },
        );
        if let Some(i) = picked {
            self.pick_full_wind(i);
        }
        if from_file {
            self.load_earlier();
        }
    }

    /// A pane's toolbar: its settings in a row and its "?" at the right.
    fn pane_tools(&mut self, ui: &mut egui::Ui, pane: Pane) -> bool {
        let title = pane.title();
        match pane {
            Pane::Watch => theme::pane_toolbar(ui, title, watches::HELP, |ui| {
                self.watches_tools(ui);
            }),
            Pane::Strip => theme::pane_toolbar(ui, title, help::STRIP, |ui| {
                self.strip_settings(ui);
            }),
            Pane::Sound | Pane::Scope => self.sound_tools(ui, pane),
            p if p.steady_view().is_some() => self.steady_tools(ui, p),
            Pane::Isochronism => self.isochronism_tools(ui),
            Pane::PositionsTest => self.positions_tools(ui, title),
            Pane::DynamicPoise => self.poise_tools(ui, title),
            Pane::Complication => self.complication_tools(ui, title),
            Pane::PowerReserve => self.reserve_toolbar(ui, title),
            Pane::TestPlan => self.plan_tools(ui, title),
            Pane::Stand => self.stand_tools(ui, title),
            Pane::Notes => self.notes_tools(ui, title),
            Pane::Distributions => theme::pane_toolbar(ui, title, &help::HISTOGRAMS, |ui| {
                steady::series_switches(ui, &mut self.bench.panes_view.dist_series);
                theme::bar_gap(ui);
                self.histogram_settings(ui);
                self.export_button(ui, pane);
            }),
            Pane::Charts => theme::pane_toolbar(ui, title, help::CHARTS, |ui| {
                steady::series_switches(ui, &mut self.bench.panes_view.chart_series);
                theme::bar_gap(ui);
                self.charts_fit_switch(ui);
                theme::bar_gap(ui);
                self.export_button(ui, pane);
            }),
            _ => return false,
        }
        true
    }

    /// A button for each pane, its icon pressed while the pane shows.
    /// The icon bar: the pane icons under their groups' names, then the
    /// Settings gear. With `shown` false (the Watches view) the pane icons
    /// and names hide but keep their room, so the gear never moves.
    /// Returns whether every group that can fold is folded, and the Stand
    /// and the Notes icons' room (none where one isn't on the bar).
    fn pane_icons(&mut self, ui: &mut egui::Ui, shown: bool) -> (bool, [f32; 2]) {
        ui.spacing_mut().item_spacing.x = 2.0;
        let all_folded = ui
            .scope(|ui| {
                if !shown {
                    ui.set_invisible();
                }
                self.pane_icon_groups(ui)
            })
            .inner;
        ui.add_space(6.0);
        ui.separator();
        self.settings_gear(ui);
        all_folded
    }

    fn pane_icon_groups(&mut self, ui: &mut egui::Ui) -> (bool, [f32; 2]) {
        ui.spacing_mut().item_spacing.x = 2.0;
        let pal = theme::pal(ui);
        // The readings' cards, which are no pane, then the core panes,
        // Watches first, the analysis views and the tests, each group under
        // its name.
        if theme::icon_toggle(
            ui,
            Icon::Readings,
            self.bench.panes_view.show_readings,
            pal.accent,
        )
        .on_hover_text(
            "Readings: the Position, Listen, Rate, Amplitude, Beat Error and Beat Rate \
                 cards across the top",
        )
        .clicked()
        {
            self.bench.panes_view.show_readings = !self.bench.panes_view.show_readings;
        }
        let mut groups = pane_groups();
        // Off the bar where it would cut a tab's name (Hugh 211 on #3345):
        // View > Stand still opens the pane.
        let with_notes = groups;
        groups[0].2 = match Self::stand_on_bar(ui.ctx()) {
            true => &[Pane::Strip, Pane::Sound, Pane::Scope, Pane::Stand],
            false => &[Pane::Strip, Pane::Sound, Pane::Scope],
        };
        let folded = folded_groups(ui, &groups);
        // Notes is on it only where that folds no group either: it has its
        // tab on the window's edge, and View > Notes (#4832).
        if Self::notes_on_bar(ui.ctx()) && folded_groups(ui, &with_notes) == folded {
            groups = with_notes;
        }
        let mut room = [0.0; 2];
        for (g, (name, hint, panes)) in groups.into_iter().enumerate() {
            if !name.is_empty() {
                ui.add_space(6.0);
                ui.separator();
            }
            if folded[g] {
                self.folded_group(ui, name, hint, panes);
            } else {
                let of = self.group_icons(ui, name, hint, panes);
                room = [room[0] + of[0], room[1] + of[1]];
            }
        }
        (folded[1..groups.len()].iter().all(|&f| f), room)
    }

    /// A group of pane icons folded into a menu under its `name`, its
    /// label the same whatever is open, so opening a pane never shifts the
    /// bar (Hugh 211 on #3362): the menu ticks the panes that show.
    fn folded_group(&mut self, ui: &mut egui::Ui, name: &str, hint: &str, panes: &[Pane]) {
        let button = ui
            .add(
                egui::Button::new(RichText::new(format!("{name} ⏷")).small())
                    .frame_when_inactive(false),
            )
            .on_hover_text(format!(
                "{hint}. Folded into a menu while the window is narrow: {}.",
                panes
                    .iter()
                    .map(|p| p.title())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        egui::Popup::menu(&button).show(|ui| {
            for &pane in panes {
                let mut shown = self.bench.panes_view.shows(pane);
                if ui
                    .checkbox(&mut shown, pane.title())
                    .on_hover_text(pane.hint())
                    .changed()
                {
                    self.show_pane(pane, shown);
                }
            }
        });
    }

    /// A group of pane icons under its `name`, each showing or hiding its
    /// pane. Returns the Stand and the Notes icons' room, none for one it
    /// doesn't have.
    fn group_icons(
        &mut self,
        ui: &mut egui::Ui,
        name: &str,
        hint: &str,
        panes: &[Pane],
    ) -> [f32; 2] {
        let mut room = [0.0; 2];
        let pal = theme::pal(ui);
        if !name.is_empty() {
            ui.label(RichText::new(name).small().color(pal.text_tertiary))
                .on_hover_text(hint);
        }
        for &pane in panes {
            let on = self.bench.panes_view.shows(pane);
            let icon = pane_icon(pane);
            // Greyed as View > Stand is: only while hidden, so a pane left
            // open when its stand is unpaired can still be hidden (Hugh 211
            // and Vernon 387 on #3345).
            let greyed = pane == Pane::Stand && !self.menu_enabled(menus::MenuCommand::Pane(pane));
            let from = ui.cursor().min.x;
            let clicked = ui
                .add_enabled_ui(!greyed, |ui| {
                    theme::icon_toggle_off(ui, icon, on, pal.accent, pal.text_secondary)
                        .on_hover_text(format!("{}: {}", pane.title(), pane.hint()))
                        .on_disabled_hover_text(stand_pane::PANE_OFF)
                        .clicked()
                })
                .inner;
            for (w, of) in room.iter_mut().zip([Pane::Stand, Pane::Notes]) {
                if pane == of {
                    *w = ui.cursor().min.x - from;
                }
            }
            if clicked {
                self.show_pane(pane, !on);
            }
        }
        room
    }

    // Each part the readings rest on is set here, and only here, so every
    // figure that keys on it is read again (see [`Revision`]).

    /// Show a pane at the front of its tabs, or hide it: what its icon and
    /// its View menu item do.
    fn show_pane(&mut self, pane: Pane, on: bool) {
        if on && pane == Pane::Stand && self.stand_pane_off() {
            return;
        }
        if self.bench.panes_view.tucks.show(pane, on) {
            return;
        }
        if on {
            self.reveal_pane(pane);
        } else {
            self.undrag(pane);
            set_pane_visible(&mut self.bench.panes_view.panes.tiles, pane, false);
        }
    }

    /// A pane shown or hidden: the rows holding it share their room out
    /// afresh, each pane at its least, rather than as last dragged.
    fn undrag(&mut self, pane: Pane) {
        let mut at = self.bench.panes_view.panes.tiles.find_pane(&pane);
        while let Some(id) = at {
            self.bench.panes_view.panes_dragged.remove(&id);
            at = self.bench.panes_view.panes.tiles.parent_of(id);
        }
    }

    /// Show a pane and bring its tab to the front; one tucked away is held
    /// out.
    fn reveal_pane(&mut self, pane: Pane) {
        if self.bench.panes_view.tucks.hold_out(pane) {
            return;
        }
        let was = pane_visible(&self.bench.panes_view.panes.tiles, pane);
        if !was {
            self.undrag(pane);
        }
        set_pane_visible(&mut self.bench.panes_view.panes.tiles, pane, true);
        self.drop_hid_note();
        // With a run read before it showed, its charts get room.
        if pane == Pane::PowerReserve && !was {
            self.grow_reserve_row();
        }
        let Some(id) = self.bench.panes_view.panes.tiles.find_pane(&pane) else {
            return;
        };
        if let Some(parent) = self.bench.panes_view.panes.tiles.parent_of(id) {
            if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(t))) =
                self.bench.panes_view.panes.tiles.get_mut(parent)
            {
                t.set_active(id);
            }
        }
    }

    /// The Watches view: the watches and their takes, filling the window
    /// below the top row, as a card with its toolbar at the top, as a
    /// pane's is.
    fn watches_view(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal(ui);
        let rect = ui.max_rect();
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(theme::CARD_RADIUS), pal.card);
        let inner = rect.shrink2(Vec2::new(8.0, 6.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
            self.pane_tools(ui, Pane::Watch);
            self.watch_pane(ui);
        });
    }

    fn main_view(&mut self, ui: &mut egui::Ui) {
        // Nothing appears above the readings: notices are in the status
        // bar, so the window never moves under the pointer.
        // The readings, and on them what a take needs, unless hidden.
        if self.bench.panes_view.show_readings {
            self.readings(ui);
        }

        // A drag can leave a container holding only hidden panes.
        sync_containers(&mut self.bench.panes_view.panes.tiles);
        if Pane::ALL.iter().all(|&p| !self.bench.panes_view.shows(p)) {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(
                        "Every pane is hidden. Turn one on with its icon at the top or in the \
                         View menu, or choose Reset Panes in the View menu.",
                    )
                    .size(15.0)
                    .weak(),
                );
            });
            return;
        }
        self.bench.panes_view.charts_to_live_now =
            std::mem::take(&mut self.bench.panes_view.charts_to_live);
        self.dock_ui(ui);
    }

    /// Whether `pane`'s plot would be under [`SHORT_PLOT_H`] tall here
    /// (with a little give, so it doesn't flicker at the edge): then the
    /// pane says so in one line in its place.
    fn too_short(&mut self, ui: &mut egui::Ui, pane: Pane) -> bool {
        let below = match pane {
            // Their own least is kept, or they hold no plot.
            Pane::Watch
            | Pane::Strip
            | Pane::PositionsTest
            | Pane::DynamicPoise
            | Pane::Complication
            | Pane::PowerReserve
            | Pane::TestPlan
            | Pane::Notes => return false,
            // A map's key sits under its picture.
            Pane::SteadyStft | Pane::SteadyWavelet => crate::tfmap::KEY_H,
            _ => 0.0,
        };
        let was = self.bench.panes_view.panes_short.contains(&pane);
        let least = SHORT_PLOT_H + below + if was { SHORT_PLOT_GIVE } else { 0.0 };
        if ui.available_height() >= least {
            self.bench.panes_view.panes_short.remove(&pane);
            return false;
        }
        self.bench.panes_view.panes_short.insert(pane);
        let remedy = match self.bench.panes_view.tucks.out_from(pane) {
            None => "Drag the divider up or make the window taller.",
            Some(tucked::Edge::Bottom) => "Drag its top edge up or make the window taller.",
            Some(_) => "Make the window taller.",
        };
        let pal = theme::pal(ui);
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(no_room(pane.title(), remedy)).color(pal.text_secondary));
        });
        true
    }

    /// Keep the height `pane` needs: what is above its plots, one plot
    /// `least` tall, the line naming those with no room, and the margin.
    fn note_need(&mut self, ui: &egui::Ui, pane: Pane, least: f32) {
        let above = ui.cursor().top() - self.bench.panes_view.pane_top;
        self.bench
            .panes_view
            .pane_need
            .insert(pane, above + least + STACKED_NOTE_H + 6.0);
    }
}

/// Points sorted by x in runs, split wherever one is missing: a gap in
/// them ([`strip::gap_before`]), not a change in their spacing.
fn segments(points: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        if i == 0 || strip::gap_before(points, i) {
            out.push(Vec::new());
        }
        if let Some(seg) = out.last_mut() {
            seg.push(p);
        }
    }
    // One with no value is a run of its own.
    out.retain(|seg| seg[0][1].is_finite());
    out
}

/// The value of the point [`nearest_at`] `x`.
#[cfg(test)]
fn value_at(points: &[[f64; 2]], x: f64) -> Option<f64> {
    nearest_at(points, x).map(|i| points[i][1])
}

/// Which point is nearest `x` in points sorted by x: none in a gap in the
/// line ([`strip::gap_before`]), or further past either end than the step
/// beside it.
fn nearest_at(points: &[[f64; 2]], x: f64) -> Option<usize> {
    let n = points.len();
    let i = points.partition_point(|p| p[0] < x);
    let step = |j: usize| points[j][0] - points[j - 1][0];
    let near = match i {
        _ if n == 0 => return None,
        0 => (n < 2 || points[0][0] - x <= step(1)).then_some(0)?,
        _ if i == n => (n < 2 || x - points[n - 1][0] <= step(n - 1)).then_some(n - 1)?,
        _ if points[i][0] == x => i,
        _ if strip::gap_before(points, i) => return None,
        _ if x - points[i - 1][0] < points[i][0] - x => i - 1,
        _ => i,
    };
    Some(near).filter(|&i| points[i][1].is_finite())
}

/// Which of `items`, each at its time, is nearest `x` and no further from
/// it than `reach`.
pub(crate) fn nearest_within<T>(
    items: impl Iterator<Item = (f64, T)>,
    x: f64,
    reach: f64,
) -> Option<T> {
    let items = items.map(|(t, item)| ((t - x).abs(), item));
    let near = items.filter(|(off, _)| *off <= reach);
    near.min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, item)| item)
}

/// The position a recording's file or folder name carries, as a word of
/// its own: `reverso_DU_01.flac` is dial up, `ym42_7H30.flac` is 7:30 up
/// (the hour codes in capitals, so `2h` stays a duration).
fn position_in_name(path: &Path) -> Option<Position> {
    let name = path.file_stem()?.to_str()?;
    let words: Vec<&str> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let found: Vec<Position> = words
        .iter()
        .filter_map(|w| {
            let up = w.to_ascii_uppercase();
            Position::TEN.into_iter().find(|p| {
                (w.len() == 2 && p.code() == up) || (p.core().is_vertical() && p.witschi() == *w)
            })
        })
        .collect();
    // Exactly one, or it is no guess at all.
    match found.as_slice() {
        [p] => Some(*p),
        _ => None,
    }
}

/// A chart's time label at `t` seconds, in view `r`.
fn chart_time_label(t: f64, step: f64, r: &std::ops::RangeInclusive<f64>) -> String {
    // Nothing before the session starts: a time there read as a second
    // "0:00".
    if t < -1e-6 {
        return String::new();
    }
    // A long time ("1:30:00") at the right end would be cut.
    // Marks less than a second apart name their tenths, so no two read
    // the same.
    let label = if step < 1.0 - 1e-9 {
        let fine = strip::fmt_time_fine(t);
        fine[..fine.len() - 1].to_string()
    } else {
        length_text(t)
    };
    let frac = if label.len() > 5 { 0.03 } else { 0.0 };
    theme::clear_of_right_edge(label, t, r, frac)
}

/// One plot for each reading `shown`, one above the other, sharing the
/// height left in `ui` evenly. A pane too short for them all draws the
/// first ones at a readable height and names the rest, rather than
/// squeezing every plot flat or spilling out of the pane: in a line under
/// the plots, or with `chip`, as words `draw` puts in a grey chip under
/// the first plot's title (#1528): what isn't shown, and what to do.
fn stacked(
    ui: &mut egui::Ui,
    shown: [bool; 3],
    (least, chip): (f32, bool),
    mut draw: impl FnMut(&mut egui::Ui, SeriesKind, Option<&(String, String)>),
) -> [bool; 3] {
    let kinds: Vec<SeriesKind> = steady::SERIES
        .into_iter()
        .zip(shown)
        .filter_map(|(k, on)| on.then_some(k))
        .collect();
    let gap = charts::STACKED_GAP;
    let step_gap = charts::step_gap(ui);
    let room = ui.available_height();
    let w = ui.available_width();
    // The note under the first `n` plots, whole and wrapping: its room is
    // measured at the pane's width for what it names, so the plots are
    // sized to leave it (#2965). With every plot drawn, none is drawn, and
    // the least is kept as before.
    let note = |n: usize| {
        if chip || n >= kinds.len() {
            return STACKED_NOTE_H;
        }
        let (what, remedy) = no_room_words(&kinds[..n], &kinds[n..]);
        stacked_note_h(ui, &no_room(&what, &remedy), w).max(STACKED_NOTE_H)
    };
    let fits = |n: usize| charts::stacked_h(ui, n, least) + note(n);
    let mut n = kinds.len();
    while n > 1 && fits(n) > room {
        n -= 1;
    }
    let left_out = &kinds[n..];
    let room = if left_out.is_empty() || chip {
        room
    } else {
        room - note(n)
    };
    let left = (!left_out.is_empty()).then(|| no_room_words(&kinds[..n], left_out));
    let h = ((room - step_gap * (n as f32 - 1.0)) / n.max(1) as f32).max(24.0);
    for (i, &k) in kinds[..n].iter().enumerate() {
        if i > 0 {
            ui.add_space(gap);
        }
        ui.allocate_ui_with_layout(
            Vec2::new(w, h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_min_size(Vec2::new(w, h));
                ui.set_max_height(h);
                draw(ui, k, left.as_ref().filter(|_| chip && i == 0));
            },
        );
    }
    if let Some((what, remedy)) = left.as_ref().filter(|_| !chip) {
        let line = no_room(what, remedy);
        let pal = theme::pal(ui);
        ui.add(egui::Label::new(RichText::new(line).small().color(pal.text_secondary)).wrap());
    }
    steady::SERIES.map(|k| kinds[..n].contains(&k))
}

/// The least height a chart is drawn at in the Charts pane, its time axis
/// included.
const STACKED_MIN_H: f32 = 70.0;
/// The least height a distribution is drawn at, its summary line and
/// axis included: about 60 pt of plot.
const DIST_MIN_H: f32 = 100.0;
/// The least height of a pane's plot; under it the pane says it has no
/// room instead of drawing a sliver.
const SHORT_PLOT_H: f32 = 48.0;
/// The give above `SHORT_PLOT_H` a pane already saying it has no room
/// needs before it draws its plot again, so a height on the edge doesn't
/// flicker between the two.
const SHORT_PLOT_GIVE: f32 = 2.0;

/// The line in place of plots with no room: what is not shown, then the
/// remedy.
/// What stacked plots leave out for want of room, `left_out`, in a few
/// words ("Beat Error not shown: no room"), and what to do: turn off a
/// plot that is `shown`, by the picture on its switch.
fn no_room_words(shown: &[SeriesKind], left_out: &[SeriesKind]) -> (String, String) {
    let names: Vec<&str> = left_out.iter().map(|&k| steady::title(k)).collect();
    // The switches are pictures: say which picture turns which off.
    let switches: Vec<String> = shown
        .iter()
        .map(|&k| {
            let picture = match k {
                SeriesKind::Rate => "the hare",
                SeriesKind::Amplitude => "the swing",
                SeriesKind::BeatError => "the seesaw",
            };
            format!("{picture} ({})", steady::title(k))
        })
        .collect();
    (
        names.join(" and "),
        format!(
            "Make the pane taller, or turn off {}.",
            switches.join(" or ")
        ),
    )
}

fn no_room(what: &str, remedy: &str) -> String {
    format!("{}. {remedy}", no_room_short(what))
}

/// [`no_room`] without the remedy, for a chip.
fn no_room_short(what: &str) -> String {
    format!("{what} not shown: no room")
}
/// The least height of the note under stacked plots naming those with
/// no room: one line.
const STACKED_NOTE_H: f32 = 18.0;

/// The height the note under stacked plots, `line`, takes wrapped at `w`,
/// with the space above it.
fn stacked_note_h(ui: &egui::Ui, line: &str, w: f32) -> f32 {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let tall = ui.fonts_mut(|f| f.layout(line.to_string(), font, Color32::WHITE, w).size().y);
    tall + ui.spacing().item_spacing.y
}
/// The least height of the Paper Strip under its toolbar: its lane, at
/// least 100 pt of dots and the time axis, the amplitude scale's labels
/// apart. The strip keeps it whatever pane is opened under it, and no
/// divider dragged by hand takes it lower (#1976).
const STRIP_MIN_H: f32 = STRIP_MIN_PLOT_H + 39.0;
/// The least height of the Paper Strip's dots.
const STRIP_MIN_PLOT_H: f32 = 100.0;

/// A chart's value labels, small, beside its grid lines in the gutter.
fn paint_y_labels(ui: &egui::Ui, t: &egui_plot::PlotTransform, unit: &str) {
    let frame = *t.frame();
    let b = t.bounds();
    let (lo, hi) = (b.min()[1], b.max()[1]);
    if hi.partial_cmp(&lo) != Some(std::cmp::Ordering::Greater) || frame.height() <= 0.0 {
        return;
    }
    let marks = theme::short_y_grid(egui_plot::GridInput {
        bounds: (lo, hi),
        base_step_size: (hi - lo) / frame.height() as f64 * 8.0,
    });
    let painter = ui.painter();
    let color = theme::pal(ui).text_secondary;
    let font = egui::TextStyle::Small.resolve(ui.style());
    for m in marks {
        let v = timegrapher_core::chart_scale::axis_number(m.value, m.step_size);
        let y = t.position_from_point_y(m.value);
        let drawn = painter.text(
            egui::pos2(frame.left() - 6.0, y),
            egui::Align2::RIGHT_CENTER,
            timegrapher_core::figure_text::true_minus(&format!("{v}{unit}")),
            font.clone(),
            color,
        );
        theme::note_gutter_label(ui.ctx(), drawn);
    }
}

/// From the lowest value to the highest, padded a little, so every point
/// drawn is inside the chart: core's scale, which the MCP view uses too.
fn data_range(points: &[[f64; 2]]) -> Option<(f64, f64)> {
    let ys: Vec<f64> = points.iter().map(|p| p[1]).collect();
    timegrapher_core::chart_scale::data_range(&ys)
}

/// The least a pane is squeezed to, points.
const PANE_MIN_H: f32 = 120.0;

/// What the settling after a move is, wherever it is shown, for a
/// settling of `s` seconds: the Positions Test pane's Settle, one for
/// every change of position.
fn settle_hint(s: f64) -> String {
    format!(
        "For the first {s:.0} seconds after the watch is put in a new position (the \
         Positions Test pane's Settle) it settles: the hand leaves the stand and the \
         balance steadies. Those beats are drawn faintly on the Paper Strip and left out of \
         the readings, the charts' points, the Distributions and the Steadiness tests. The \
         sound is still kept, and a saved take's positions start after it."
    )
}

/// What core opens to read the take at `path` (core's `TakeContext::open`,
/// as `series` and `long` open a take): its folder and its session file
/// `manifest` with only that file's entries for the recording, each
/// spelling the recording as the one opened. With no session file, one
/// entry naming the recording. Core's error where it can't read the take
/// whole, as where the entries name two clock logs.
fn take_entry(
    path: &Path,
    manifest: Option<&(Manifest, Vec<RecordingEntry>)>,
) -> Result<(PathBuf, Manifest), String> {
    // Its entries may spell the recording differently ("./a.wav"); core reads the one opened.
    let (base, _, opened) = timegrapher_core::take::whole_entry(path, None)?;
    let m = match manifest {
        Some((m, e)) => Manifest {
            recordings: e
                .iter()
                .map(|e| RecordingEntry {
                    file: opened.file.clone(),
                    ..e.clone()
                })
                .collect(),
            ..m.clone()
        },
        None => Manifest {
            recordings: vec![opened],
            ..Manifest::default()
        },
    };
    // A take core can't read whole (entries on two clock logs) is
    // refused here, before the window starts reading it.
    timegrapher_core::take::whole_take(&m)?;
    Ok((base, m))
}

/// Where a bug report starts: the repository's bug form.
const BUG_REPORT_URL: &str =
    "https://github.com/peterhudson/timegrapher/issues/new?template=bug.yml";

/// The session file a recording's folder may carry (see `timegrapher
/// session`), which the app writes when it saves a take.
use timegrapher_core::take::MANIFEST;
/// The take a path belongs to, and how a folder's recordings are
/// ordered: core's one rule for the app, the command line and MCP (#1573).
use timegrapher_core::take_path::{
    folder as take_dir, lists, recordings_in, take_of as read_manifest,
};

/// What a recording added to a watch is given, of what its files and the
/// watch didn't say.
struct Fill {
    bph: Option<u32>,
    /// The lift angle, and whether it was given rather than left at the
    /// default.
    lift: Option<(f64, bool)>,
    position: Option<Position>,
    started_utc: Option<String>,
    duration_s: f64,
}

/// The session.json for a take given `fill`: the one at `existing`, if
/// there is one, with its start and length added where it has none.
fn with_start(existing: Option<&Path>, fill: &Fill) -> Result<String, String> {
    let mut v = match existing.filter(|p| p.is_file()) {
        Some(p) => {
            let text = timegrapher_core::recorder::read_settled(p)
                .map_err(|e| format!("{}: {e}", p.display()))?;
            serde_json::from_str(&text).map_err(|e| format!("Can't read {}: {e}", p.display()))?
        }
        None => serde_json::json!({}),
    };
    let o = v
        .as_object_mut()
        .ok_or("session.json doesn't hold an object")?;
    if let Some(s) = &fill.started_utc {
        o.entry("started_utc").or_insert_with(|| s.clone().into());
    }
    if fill.duration_s > 0.0 {
        o.entry("duration_s")
            .or_insert_with(|| fill.duration_s.into());
    }
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

/// Write `fill` into the session files of the take at `take`, added to
/// `watch` from outside: only what they leave out, keeping the rest of
/// session.toml as it was, comments too.
fn fill_take(take: &Path, watch: &library::Watch, fill: &Fill) -> Result<(), String> {
    let file = take.join(MANIFEST);
    let text = timegrapher_core::recorder::read_settled(&file)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    if !doc.contains_key("watch") {
        doc["watch"] = toml_edit::value(watch.name.as_str());
    }
    if let Some(c) = watch.calibre.as_deref().filter(|c| !c.is_empty()) {
        if !doc.contains_key("calibre") {
            doc["calibre"] = toml_edit::value(c);
        }
    }
    if let Some(b) = fill.bph {
        doc["bph"] = toml_edit::value(i64::from(b));
    }
    if let Some((l, known)) = fill.lift {
        library::set_lift(&mut doc, l, known);
    }
    if let Some(p) = fill.position {
        let set = |t: &mut dyn toml_edit::TableLike| {
            if !t.contains_key("position") {
                t.insert("position", toml_edit::value(p.code()));
            }
        };
        match doc.get_mut("recording") {
            Some(toml_edit::Item::ArrayOfTables(tables)) => tables.iter_mut().for_each(|t| set(t)),
            Some(toml_edit::Item::Value(toml_edit::Value::Array(entries))) => entries
                .iter_mut()
                .filter_map(|v| v.as_inline_table_mut())
                .for_each(|t| set(t)),
            _ => {}
        }
    }
    write_replacing(&file, &doc.to_string())?;
    // It stands though the take was recorded on Auto, as a watch's does.
    if fill.bph.is_some() && timegrapher_core::set_rate::recorded_on_auto(take) {
        timegrapher_core::set_rate::mark_watch_rate(take)?;
    }
    if fill.started_utc.is_some() {
        let json = take.join("session.json");
        write_replacing(&json, &with_start(Some(&json), fill)?)?;
    }
    Ok(())
}

/// Read all of the take at `take`, whose session file was just made for it:
/// what that masks is only where nobody knew its position, said since.
fn unmask_take(take: &Path) -> Result<(), String> {
    let file = take.join(MANIFEST);
    let wrong = |e: String| format!("{}: {e}", file.display());
    let text = timegrapher_core::recorder::read_settled(&file).map_err(|e| wrong(e.to_string()))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| wrong(e.to_string()))?;
    if let Some(t) = doc["recording"].as_array_of_tables_mut() {
        t.iter_mut().for_each(|t| drop(t.remove("masked")));
    }
    write_replacing(&file, &doc.to_string())
}

/// `text` as a minute in this computer's time, written 2026-10-22 14:30.
fn parse_local_minute(text: &str) -> Option<std::time::SystemTime> {
    use chrono::TimeZone;
    let t = chrono::NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%d %H:%M").ok()?;
    chrono::Local
        .from_local_datetime(&t)
        .earliest()
        .map(std::time::SystemTime::from)
}

/// A recording's length in seconds, when its header says.
fn audio_length(f: &Path) -> Option<f64> {
    timegrapher_core::audio::info(f)
        .ok()
        .and_then(|i| i.frames.map(|n| n as f64 / i.sample_rate.max(1) as f64))
}

/// When the first of `files` started, by when it was last written less
/// its length: a guess, offered to be corrected.
fn started_guess(files: &[PathBuf]) -> Option<chrono::DateTime<chrono::Local>> {
    let f = files.first()?;
    let written = std::fs::metadata(f).ok()?.modified().ok()?;
    let length = Duration::from_secs_f64(audio_length(f).unwrap_or(0.0).max(0.0));
    Some(written.checked_sub(length).unwrap_or(written).into())
}

/// `t` seconds to the nearest tenth.
fn tenth(t: f64) -> f64 {
    (t * 10.0).round() / 10.0
}

/// Write `text` to `target` by core's one rule for a file put in place
/// whole: a file beside it, flushed to disk, then renamed over it, so
/// neither a failed write nor a power cut leaves half a file (#1286).
fn write_replacing(target: &Path, text: &str) -> Result<(), String> {
    library::write_atomic(target, text.as_bytes())
}

/// How the files in a folder are put together, said where a folder is
/// opened. The command line's `long` and `series` read folders the same way.
const FOLDER_RULE: &str = "A recording this app saved (its own folder, or the folder you saved it \
     into), or a folder of WAV or FLAC segments of one long run, joined end to end in the order \
     its session.toml lists them, else in file-name order with numbers counted (part2 before \
     part10).";

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Names compared with each run of digits read as a number, so part2
/// comes before part10, and otherwise ignoring case.
pub(crate) fn natural_order(a: &str, b: &str) -> std::cmp::Ordering {
    timegrapher_core::recording_order::natural_order(a, b)
}

/// Why a folder whose session file says it was kept without its sound
/// can't be read, when it has no `analysis/` folder: it is refused as
/// `timegrapher session` refuses it, sound in it or not.
fn no_analysis_to_read(path: &Path) -> Option<String> {
    let dir = take_dir(path)?;
    if checkpoint::is_kept(dir) || !dir.join(MANIFEST).is_file() {
        return None;
    }
    let m: Manifest = toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).ok()?).ok()?;
    (m.audio == Some(false)).then(|| {
        format!(
            "{}: its {MANIFEST} says audio = false, but there is no {}/ folder to read.",
            capture_label(dir),
            analysis_take::DIR
        )
    })
}

/// The folder to open for `path`: itself when it holds sound (or isn't a
/// folder), else the one take folder inside it, which is where the app
/// saves a take. Several takes inside are named so one can be picked.
fn take_folder(path: &Path) -> Result<PathBuf, String> {
    let is_take = |p: &Path| recordings_in(p).is_ok() || checkpoint::is_kept(p);
    if !path.is_dir() || is_take(path) {
        return Ok(path.to_path_buf());
    }
    let mut takes: Vec<PathBuf> = std::fs::read_dir(path)
        .map_err(|e| format!("Can't read the folder {}: {e}", path.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && is_take(p))
        .collect();
    takes.sort();
    match takes.len() {
        0 => recordings_in(path).map(|_| path.to_path_buf()),
        1 => Ok(takes.remove(0)),
        _ => Err(format!(
            "{} holds {} takes; open one of them: {}.",
            path.display(),
            takes.len(),
            takes
                .iter()
                .map(|p| capture_label(p))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

use timegrapher_core::library::folder_bytes as folder_size;

/// A library move's outcome, from its thread ([`library::move_library`]).
type LibraryMove = std::sync::mpsc::Receiver<Result<Option<String>, String>>;

/// Open `path` in the system's own program for it: a folder in the file
/// manager, a PDF in the viewer.
fn reveal(path: &Path) -> std::io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(path).spawn()?;
    // Waited on apart, so it leaves no zombie process behind.
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn capture_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

impl TimegrapherApp {
    /// The menus and pane icons across the top, the status line along the
    /// bottom and the readings and panes between, all on the window colour
    /// with the content in cards.
    fn panels(&mut self, ctx: &egui::Context) {
        // The names positions are shown in, for what draws from `ui` alone
        // and for the guided test's words (#1994).
        position::set_names(ctx, self.position_names);
        if let Some(t) = self.bench.test.guided.as_mut() {
            t.names = self.position_names;
        }
        self.poll_updates(ctx);
        if std::mem::take(&mut self.bench.panes_view.gutter_fresh) {
            theme::reset_time_gutter(ctx);
        }
        crate::pump::timed("charts' readings", || self.take_reads_shown(ctx));
        self.compare_with_each_frame(ctx);
        self.read_temperature();
        self.sensor_faults();
        let pal = theme::palette(ctx.style().visuals.dark_mode);
        let bar = egui::Frame::new().fill(pal.window);
        egui::TopBottomPanel::top("menus")
            .frame(bar.inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ctx, |ui| self.menu_bar(ui));
        egui::TopBottomPanel::bottom("status")
            .frame(bar.inner_margin(egui::Margin::symmetric(14, 5)))
            .show(ctx, |ui| self.status_bar(ui));
        // The menus' shortcuts, Cmd+1 and Cmd+2 before the bare digits
        // are read. While a sheet is open only Quit runs.
        let top = theme::takes_keys(ctx, egui::LayerId::background());
        for c in menus::MenuCommand::WITH_KEYS {
            let key = menus::menu_shortcut(c).filter(|_| top || c == menus::MenuCommand::Quit);
            if key.is_some_and(|k| ctx.input_mut(|i| i.consume_shortcut(&k))) {
                self.run_menu_command(ctx, c);
            }
        }
        self.list_stands();
        // The position cursor's keys, alone.
        self.position_cursor(ctx);
        egui::CentralPanel::default()
            .frame(bar.inner_margin(egui::Margin {
                left: BENCH_MARGIN as i8,
                right: BENCH_MARGIN as i8,
                top: 8,
                bottom: BENCH_MARGIN as i8,
            }))
            .show(ctx, |ui| match self.watches_view.view {
                View::Bench => self.main_view(ui),
                View::Watches => self.watches_view(ui),
            });
        self.settings_window(ctx);
        self.pairing_tick(ctx);
        self.pairing_screen(ctx);
        self.show_update_dialog(ctx);
    }
}

impl TimegrapherApp {
    /// The window's close asked for: waited on while the library moves or a
    /// save or a copy is written, and for a take recording into its folder;
    /// asked about with unsaved sound.
    fn close_requests(&mut self, ctx: &egui::Context) {
        let asked = ctx.input(|i| i.viewport().close_requested());
        if self.library_moving.is_none() {
            if self.quit_asks_about_tests(ctx) {
                return;
            }
            if asked && self.streams() {
                // Changes on the other tabs are asked about before a take
                // recording into its folder is stopped, so Cancel leaves it
                // going (#4091).
                if self.quit_asks(ctx) {
                    return;
                }
                // Then Stop, which saves the last seconds, and close once
                // that is written. Nothing is unsaved then, so nothing is
                // asked, unless that save failed (#3897). One already told to
                // quit without its save isn't saved here again: that would
                // fail, and hold the window open.
                if self.bench.keeping.quit_answered != Some(true) {
                    self.close_once_written(ctx);
                    self.stop_listening();
                }
            }
        }
        if self.closes_after_save() {
            self.no_close_waits();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // Closed part way, a move would leave half a library behind, and a
        // save half a take.
        if asked && self.written().is_some() {
            self.close_once_written(ctx);
        } else if asked {
            self.quit_asks(ctx);
        }
        // Said in the question: why the save a close waited for failed.
        if std::mem::take(&mut self.quit_save_failed) {
            self.ask_to_quit();
        }
    }

    /// The window's close asked for: whether it is held for a question.
    fn quit_asks(&mut self, ctx: &egui::Context) -> bool {
        let asks = !self.may_close && self.ask_to_quit();
        if asks {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        asks
    }

    /// Quit's question, if there is one. What a Quit called off was told no
    /// longer counts.
    fn ask_to_quit(&mut self) -> bool {
        self.bench.keeping.quit_answered = None;
        for b in &mut self.hidden {
            b.keeping.quit_answered = None;
        }
        self.quit_asks_next()
    }
}

impl eframe::App for TimegrapherApp {
    /// Esc is caught here, before egui or any widget reads the input: it
    /// is the E-STOP and nothing else (#3285).
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        crate::fields::click_apart(ctx, raw_input);
        self.let_go_at_esc(ctx, raw_input);
        self.catch_esc(raw_input);
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        crate::frame_built();
        crate::text_size::keep_to_window(ctx);
        let esc = self.e_stop_if_pressed();
        let was_working = self.repaint_every().is_some();
        if std::mem::take(&mut self.bench.recording.listen_pending) && !self.running() {
            self.quick_listen(false);
        }
        // A microphone that opened is one set up.
        if self.running() && self.bench.session.mic() && !self.setup_sheet {
            self.station_mut().mic_set_up = true;
        }
        // What the readings rest on: a calibre's lift angle and a measured
        // clock.
        let lift_known = self.lift_known();
        let clock_known = self.bench.recording.clock.is_some();
        if let Some(l) = &mut self.bench.recording.live {
            l.set_known(lift_known, clock_known);
        }
        self.keep_escapement();
        self.open_dropped(ctx);

        crate::pump::timed("poll", || self.poll());
        self.take_tab_settled();
        self.station_tabs_settled();
        self.tend_hidden_benches();
        self.tend_hearing();

        self.export_tick(ctx);

        self.close_requests(ctx);
        crate::pump::timed("Positions Test", || self.guided_tick(ctx));
        self.reserve_tick(ctx);
        self.run_down_follow();
        self.no_beat_follow();
        theme::focus_in_view(ctx);
        self.panels(ctx);
        self.keep_details(ctx.memory(|m| m.focused()));
        self.confirm_dialog(ctx);
        self.remove_masks_dialog(ctx);
        self.kept_delete_dialog(ctx);
        self.watch_form_dialog(ctx);
        self.test_keep_dialog(ctx);
        self.stop_test_dialog(ctx);
        self.set_up_hold_follow(ctx);
        self.stand_confirm_dialog(ctx);
        self.all_clear_dialog(ctx);
        self.stop_plan_dialog(ctx);
        self.plan_pause_dialog(ctx, esc);
        self.delete_plan_dialog(ctx);
        self.choose_printed_dialog(ctx);
        self.delete_report_dialog(ctx);
        self.open_ask_dialog(ctx);
        self.setup_sheet_dialog(ctx);
        // After it: Return pressing OK here is not Done there.
        self.settings_unread_dialog(ctx);
        self.take_ask_dialog(ctx);
        self.move_when_read();
        self.file_when_read(false);
        self.keep_when_saved();
        self.make_watch_reports();
        self.reread_library_on_focus(ctx);
        self.take_over_library(ctx);
        self.report_ui(ctx);
        self.report_save_asked();
        // Each frame, so that one set back to what it was counts as set.
        self.choices_before = Some((self.choices(), self.choices_here()));
        self.save_settings_that_cannot_wait(frame.storage_mut());
        self.e_stop_over_the_frame(esc);
        theme::popups_above_dialogs(ctx);
        theme::keep_focus(ctx);
        // Never in a pane's picture, which is cut from the window.
        if self.bench.panes_view.export.is_none() {
            theme::focus_ring(ctx);
        }
        self.draw_again(ctx, was_working);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let (ours, file) = (self.settings(), self.settings_file.as_deref());
        // Read, changed and written under one lock, as another copy of the
        // app may be saving too (#4027).
        let _lock = file.map(|f| timegrapher_core::temp_lock::file("settings", f));
        let was = self.settings_seen.as_ref();
        let s = file.map_or(ours.clone(), |f| {
            crate::settings_together::with_others(f, was, &ours)
        });
        self.settings_unsaved = crate::settings_file::save(storage, file, &s).err();
        match &self.settings_unsaved {
            None => self.settings_seen = Some(ours),
            Some(e) => applog::error(&format!("The settings couldn't be saved: {e}")),
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Every moving stand is told to stop before anything is saved: a
        // long take takes time to save. Set Up's and Find Pairs' are
        // waited for after (#3587).
        let ending = self.stop_stands_to_quit();
        self.keep_details_at_exit();
        // What a bench holds goes only by its own answer at Close (#4091),
        // else it is kept for the next start to offer back (#1862): one on
        // show may have gone on listening since nothing of it was asked
        // about (#4788).
        let shown = self.shown_at;
        let exit = |a: &mut Self| {
            a.bench_exit(a.may_close && a.bench.keeping.quit_answered == Some(true));
        };
        for i in (0..self.bench_count()).filter(|&i| i != shown) {
            self.with_bench(i, exit);
        }
        exit(self);
        self.notes_at_exit();
        self.file_when_read(true);
        Self::wait_for_stands(&ending, e_stop::QUIT_WAIT);
    }
}

/// A status-bar notice's pop-over: the alert's icon and its words in
/// the text colour, then its buttons as they fit.
fn notice(
    ui: &mut egui::Ui,
    kind: Option<theme::Alert>,
    words: &str,
    buttons: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    theme::card()
        .fill(theme::pal(ui).control)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let text = theme::pal(ui).text;
            ui.horizontal_top(|ui| {
                if let Some(kind) = kind {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                    theme::alert_icon(ui.painter(), rect, kind, theme::pal(ui));
                }
                ui.add(egui::Label::new(RichText::new(words).color(text)).wrap());
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), buttons);
        })
        .response
}

/// Everything Average Over sets, and what it leaves alone.
const AVERAGE_REACH: &str = "How much of the latest beats each reading is fitted over. It sets: \
     the three readings and their ±; every point on the Rate, \
     Amplitude and Beat Error charts; the Paper Strip's Rate Line and the Amplitude, Rate \
     and Beat Error lines drawn over it; the Distributions when Values is Readings; and the Tick Tock Profile, \
     the typical beat over the same time up to 60 s, with the Unlock and Drop marks on the \
     Scope. It doesn't change Steadiness and Isochronism (always 10 s rate and 2 s \
     amplitude readings) or the Positions Test (a minute a position).";

/// How many beats' traces the Scope keeps: the most it draws, both sides.
const SCOPE_KEPT: usize = 40;

/// The lift angle used until a calibre is picked or one is typed in.
pub use timegrapher_core::take::DEFAULT_LIFT_DEG;

/// An error as a person reads it: the system's own words for the common
/// file errors, and no "(os error 2)" codes. The log keeps the original.
fn plain_error(m: &str) -> String {
    let mut t = m
        .replace("No such file or directory", "nothing is there")
        .replace("Permission denied", "it isn't allowed to be read here")
        .replace("Is a directory", "it is a folder, not a file");
    while let Some(i) = t.find(" (os error ") {
        match t[i..].find(')') {
            Some(j) => t.replace_range(i..i + j + 1, ""),
            None => break,
        }
    }
    t
}

/// "No regular beat found", in core's words: with the timing scatter
/// that decided it, or that the beats' sound shows no unlock or drop; or
/// the beat rate heard where the rate set disagrees with it
/// ([`timegrapher_core::measure::no_watch_said`]).
fn no_regular_beat(r: &LiveReading) -> String {
    timegrapher_core::measure::no_watch_said(&r.caveats, r.jitter_us, r.bph_set)
}

/// A take's changes of position and the settling after each.
type Positions = timegrapher_core::take::Positions<Position>;
/// The positions shown, those recorded under them where painting changed
/// them, and where they stop being read.
type Layers = (Positions, Option<Positions>, session::Ends);

/// One entry per stretch in one position, as a session file lists it:
/// start, end and the position's code.
type Entries = Vec<(Option<f64>, Option<f64>, String)>;

/// The session file's entries for `spans` (start, end, position) and the
/// settling that begins them: one per stretch, from the end of its
/// settling to the next change or where the take stops being read; one
/// with no end while the watch stayed put and is read to the end, and no
/// start unless it settled first.
fn entries_of(spans: &[(f64, f64, Position)], settles: &[(f64, f64)]) -> Entries {
    let one = matches!(spans, [s] if s.1.is_infinite());
    spans
        .iter()
        .map(|&(a, b, p)| {
            let a = a.max(0.0);
            let start = settles
                .iter()
                .find(|s| (s.0 - a).abs() < 1e-6)
                .map_or(a, |s| s.1.min(b));
            let end = b.is_finite().then_some(b);
            (
                (!one || start > 0.0).then_some(start),
                end.filter(|_| !one),
                p.code().to_string(),
            )
        })
        .collect()
}

/// [`entries_of`] a layer of positions and their settling, read to `end`.
fn entries_in((stretches, settles): &Positions, end: Option<f64>) -> Entries {
    let spans: Vec<(f64, f64, Position)> = (0..stretches.len())
        .map(|i| {
            let (a, p) = stretches[i];
            let b = (stretches.get(i + 1).map(|s| s.0))
                .or(end)
                .unwrap_or(f64::INFINITY);
            (if i == 0 { f64::NEG_INFINITY } else { a }, b, p)
        })
        .collect();
    entries_of(&spans, settles)
}

/// The breaks a whole take is read across, in the caveat's words: a
/// card's own reading never reaches across one, so the whole take's hover
/// says them.
fn whole_breaks_text(w: &WholeTake) -> String {
    cut_caveats_text(&w.m.caveats)
}

/// Of `caveats`, the breaks and the sides named by the beat count across
/// them, as the cards word them, each after a space.
fn cut_caveats_text(caveats: &[Caveat]) -> String {
    let picked = |keep: fn(&Caveat) -> bool| -> Vec<Caveat> {
        caveats.iter().filter(|c| keep(c)).cloned().collect()
    };
    let breaks = picked(Caveat::is_about_breaks);
    let sides = picked(|c| matches!(c, Caveat::SidesByCount { .. }));
    caveat_facts(&breaks, 0.0, 0)
        .into_iter()
        .chain(caveat_facts(&sides, 0.0, 0))
        .map(|(_, hover)| format!(" {hover}"))
        .collect()
}

const WHOLE_AS_SIZES: &str = "whole take is given as a size: its sign differs either side of a cut";

/// How long closing an input may take before the app carries on.
const RELEASE_WAIT: Duration = Duration::from_secs(2);

/// Drop `v` on a thread of its own, waiting up to `wait` for it: true
/// when it finished in time. Otherwise it is left to finish, or not, on
/// that thread.
fn drop_within<T: Send + 'static>(v: T, wait: Duration) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("close input".into())
        .spawn(move || {
            drop(v);
            let _ = tx.send(());
        });
    spawned.is_ok() && rx.recv_timeout(wait).is_ok()
}

#[cfg(test)]
#[path = "app_shared_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "app_text_size_tests.rs"]
mod text_size_tests;

#[cfg(test)]
#[path = "app_layout_tests.rs"]
mod layout_tests;

#[cfg(test)]
#[path = "app_long_take_tests.rs"]
mod long_take_tests;

#[cfg(test)]
#[path = "app_corpus_tests.rs"]
mod corpus_tests;

#[cfg(test)]
#[path = "app_steady_tests.rs"]
mod steady_tests;

#[cfg(test)]
#[path = "app_iso_positions_tests.rs"]
mod iso_positions_tests;

#[cfg(test)]
#[path = "app_lift_tests.rs"]
mod lift_tests;

#[cfg(test)]
#[path = "app_typed_fields_tests.rs"]
mod typed_fields_tests;

#[cfg(test)]
#[path = "app_watch_details_tests.rs"]
mod watch_details_tests;

#[cfg(test)]
#[path = "app_typed_rate_tests.rs"]
mod typed_rate_tests;

#[cfg(test)]
#[path = "app_coaxial_tests.rs"]
mod coaxial_tests;

#[cfg(test)]
#[path = "app_strip_tests.rs"]
mod strip_tests;

#[cfg(test)]
#[path = "app_status_tests.rs"]
mod status_tests;

#[cfg(test)]
#[path = "app_revision_tests.rs"]
mod revision_tests;

#[cfg(test)]
#[path = "app_whole_tests.rs"]
mod whole_tests;

#[cfg(test)]
#[path = "app_charts_tests.rs"]
mod charts_tests;

#[cfg(test)]
#[path = "app_reserve_tests.rs"]
mod reserve_tests;

#[cfg(test)]
#[path = "app_capture_tests.rs"]
mod capture_tests;

#[cfg(test)]
#[path = "app_benches_tests.rs"]
mod benches_tests;

#[cfg(test)]
#[path = "app_bench_layout_tests.rs"]
mod bench_layout_tests;

#[cfg(test)]
#[path = "app_tabs_tests.rs"]
mod tabs_tests;

#[cfg(test)]
#[path = "app_take_tab_tests.rs"]
mod take_tab_tests;

#[cfg(test)]
#[path = "app_opening_tab_tests.rs"]
mod opening_tab_tests;

#[cfg(test)]
#[path = "app_plus_menu_tests.rs"]
pub(crate) mod plus_menu_tests;

#[cfg(test)]
#[path = "app_takes_picked_tests.rs"]
mod takes_picked_tests;

#[cfg(test)]
#[path = "app_long_menu_tests.rs"]
mod long_menu_tests;

#[cfg(test)]
#[path = "app_free_station_tests.rs"]
mod free_station_tests;

#[cfg(test)]
#[path = "app_listen_tests.rs"]
mod listen_tests;

#[cfg(test)]
#[path = "app_closing_tests.rs"]
mod closing_tests;

#[cfg(test)]
#[path = "app_readouts_tests.rs"]
mod readouts_tests;

#[cfg(test)]
#[path = "app_after_stop_tests.rs"]
mod after_stop_tests;

#[cfg(test)]
#[path = "app_heard_tests.rs"]
mod heard_tests;

#[cfg(test)]
#[path = "app_save_tests.rs"]
pub(crate) mod save_tests;

#[cfg(test)]
#[path = "app_keep_tests.rs"]
mod keep_tests;

#[cfg(test)]
#[path = "app_positions_tests.rs"]
mod positions_tests;

#[cfg(test)]
#[path = "app_position_names_tests.rs"]
mod position_names_tests;

#[cfg(test)]
#[path = "app_complication_tests.rs"]
mod complication_tests;
#[cfg(test)]
#[path = "app_poise_tests.rs"]
mod poise_tests;

#[cfg(test)]
#[path = "app_masks_tests.rs"]
mod masks_tests;

#[cfg(test)]
#[path = "app_failed_open_tests.rs"]
mod failed_open_tests;

#[cfg(test)]
#[path = "app_open_tests.rs"]
mod open_tests;

#[cfg(test)]
#[path = "app_replay_tests.rs"]
mod replay_tests;

#[cfg(test)]
#[path = "app_cards_tests.rs"]
mod cards_tests;

#[cfg(test)]
#[path = "app_opened_test_tests.rs"]
mod opened_test_tests;

#[cfg(test)]
#[path = "app_read_end_tests.rs"]
mod read_end_tests;

#[cfg(test)]
#[path = "app_settle_row_tests.rs"]
mod settle_row_tests;

#[cfg(test)]
#[path = "app_watch_line_tests.rs"]
mod watch_line_tests;

#[cfg(test)]
#[path = "app_settings_tests.rs"]
mod settings_tests;

#[cfg(test)]
#[path = "app_fit_tests.rs"]
mod fit_tests;

#[cfg(test)]
#[path = "app_keyboard_tests.rs"]
mod keyboard_tests;
