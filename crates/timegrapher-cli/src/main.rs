mod archive;
mod bundle_cmd;
mod calibres_cmd;
mod clock_cmd;
mod corpus;
mod doctor;
mod excerpt_cmd;
mod long;
mod output;
mod profile_cmd;
mod record_cmd;
mod regress_cmd;
mod regress_provenance;
mod report;
mod series_cmd;
mod session_cmd;
mod session_report;
mod shape_cmd;
mod stand_cmd;
mod synth_cmd;
mod train_cmd;
mod update_cmd;
mod watches_cmd;
mod watches_edit;

use clap::{Parser, Subcommand};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use timegrapher_core::figure_text::{figure, figure_with_pm};
use timegrapher_core::library::{base_digits, fixed_text, signed_text};
use timegrapher_core::stream::StreamConfig;
use timegrapher_core::synth::{self, SynthConfig};
use timegrapher_core::{analyze, load, Analysis, AnalysisConfig};

fn parse_bph(text: &str) -> Result<u32, String> {
    timegrapher_core::input_domain::bph_text(text)
}
fn parse_lift(text: &str) -> Result<f64, String> {
    timegrapher_core::input_domain::lift_deg(
        text.parse()
            .map_err(|_| timegrapher_core::input_domain::LIFT_RANGE_TEXT.to_string())?,
    )
}
/// `--position-names`: crown, hour-up, hour-down or pendant (#1994).
fn parse_position_names(
    text: &str,
) -> Result<timegrapher_core::position_names::PositionNames, String> {
    use timegrapher_core::position_names::PositionNames;
    PositionNames::parse(text).ok_or_else(|| {
        let all: Vec<&str> = PositionNames::ALL.iter().map(|n| n.flag()).collect();
        format!("position names must be one of {}", all.join(", "))
    })
}
fn parse_escape_teeth(text: &str) -> Result<u32, String> {
    timegrapher_core::input_domain::escape_teeth(
        text.parse()
            .map_err(|_| "escape teeth must be a positive u32 integer".to_string())?,
    )
}
fn parse_trend_average(text: &str) -> Result<f64, String> {
    timegrapher_core::input_domain::average_s(
        text.parse()
            .map_err(|_| "the averaging time must be a number of seconds".to_string())?,
    )
}
fn parse_card_ppm(text: &str) -> Result<f64, String> {
    timegrapher_core::input_domain::card_ppm(
        text.parse()
            .map_err(|_| "card ppm must be finite with a positive clock scale".to_string())?,
    )
}

/// A number from the command line: NaN, "inf" and their kin parse as
/// numbers, so each flag is held to its domain here (#1650).
fn number(text: &str) -> Result<f64, String> {
    text.parse().map_err(|_| "must be a number".to_string())
}
/// A frequency or a length of time: finite and above 0.
fn parse_positive(text: &str) -> Result<f64, String> {
    timegrapher_core::input_domain::above(number(text)?, 0.0)
}
/// A start, a time since winding or a margin: finite and 0 or more.
fn parse_non_negative(text: &str) -> Result<f64, String> {
    timegrapher_core::input_domain::at_least(number(text)?, 0.0)
}
/// `record --temperature-c`: °C a person can type in
/// ([`timegrapher_core::temperature::typed_c`]).
fn parse_temperature(text: &str) -> Result<f64, String> {
    timegrapher_core::temperature::typed_c(number(text)?)
}
/// `stand read --for`: seconds to keep reading, above 0 and at most
/// core's `MAX_READ_FOR_S`.
fn parse_read_for(text: &str) -> Result<f64, String> {
    use timegrapher_core::stand::bench::MAX_READ_FOR_S;
    let s = parse_positive(text)?;
    if s > MAX_READ_FOR_S {
        return Err(format!("must be at most {MAX_READ_FOR_S} seconds"));
    }
    Ok(s)
}
/// A signed figure: finite.
fn parse_finite(text: &str) -> Result<f64, String> {
    timegrapher_core::input_domain::finite(number(text)?)
}
/// A length to record: finite, above 0 and inside the clock's range
/// (core's `capture::checked_recording_deadline`), so a bad length is a
/// usage error, exit 2, before any input is opened (#2574).
fn parse_recording_seconds(text: &str) -> Result<f64, String> {
    let seconds = number(text)?;
    timegrapher_core::capture::checked_recording_deadline(seconds).map(|_| seconds)
}
/// A length for `record`: finite, above 0 and a duration the clock can
/// hold (core's `capture::checked_duration`, the check `record` made), so a
/// bad length exits 2 (#2574).
fn parse_take_seconds(text: &str) -> Result<f64, String> {
    let seconds = number(text)?;
    timegrapher_core::capture::checked_duration(seconds).map(|_| seconds)
}
/// Minutes to time a sound input for: finite, above 0, and in seconds a
/// duration the clock can hold (core's `capture::checked_duration`), the
/// check `clock measure` made, so a bad length exits 2 (#2574).
fn parse_clock_minutes(text: &str) -> Result<f64, String> {
    let minutes = timegrapher_core::input_domain::above(number(text)?, 0.0)?;
    timegrapher_core::capture::checked_duration(minutes * 60.0)
        .map(|_| minutes)
        .map_err(|e| format!("converted to seconds {e}"))
}
/// A position, as core's `Position::parse` reads it (#2574).
fn parse_position(text: &str) -> Result<String, String> {
    use timegrapher_core::session::Position;
    Position::parse(text)
        .map(|_| text.to_string())
        .ok_or_else(|| format!("not a position; use {}", Position::accepted_names()))
}
/// The position `record` takes: any [`parse_position`] takes but typed
/// angles (#3062, step A1d2).
fn parse_recorded_position(text: &str) -> Result<String, String> {
    record_cmd::recorded_position(text).map(|_| text.to_string())
}
/// A stop file for `record`, refused when already there (#2574).
fn parse_stop_file(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text);
    record_cmd::stop_file_free(&path).map(|()| path)
}
/// A refusal that needs two flags read together, made clap's usage error
/// (exit 2) like a value a flag's parser refuses (#2574).
fn usage_error(subcommand: &str, message: &str) -> ! {
    use clap::CommandFactory;
    let mut cli = Cli::command();
    cli.build();
    let sub = cli
        .find_subcommand_mut(subcommand)
        .expect("usage_error names a subcommand");
    sub.error(clap::error::ErrorKind::ArgumentConflict, message)
        .exit()
}

/// A `--wheel` NAME=SECONDS, checked by `long::wheel` so a bad period is
/// a usage error before any recording is read (#2423).
fn parse_wheel_flag(text: &str) -> Result<String, String> {
    long::wheel(text).map(|_| text.to_string())
}

/// Where the developer commands, `regress` and `synth`, sit in the list
/// of commands: after every command for measuring a watch (#2099).
const DEVELOPER_ORDER: usize = 1000;

#[derive(Parser)]
#[command(
    name = "timegrapher",
    version = env!("TIMEGRAPHER_LONG_VERSION"),
    about = "Analyse mechanical watch recordings beat by beat",
    after_help = "Every command with --json prints one JSON document with a `schema` field \
(e.g. timegrapher.analyze/3), the software version and the input it read. \
Exit codes: 0 success, 1 error, 2 a usage error, \
3 a take moved beyond its margins (regress). \
For live readings, use the desktop app; `record` saves one position of a test.

Examples:
  timegrapher analyze my_take/take_part01-001.flac   one sound file of a take
  timegrapher session my_take                        a take's folder, as one report
  timegrapher doctor                                 measures the microphone input"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Analyse a WAV or FLAC recording.
    Analyze {
        /// The recording: one sound file, WAV or FLAC.
        file: PathBuf,
        /// The movement (e.g. "ETA 2824-2", "Rolex 3235"; see `calibres`):
        /// sets the beat rate, the lift angle and the escape wheel teeth
        /// from the table and names periodic components after its wheels.
        /// --bph, --lift and --escape-teeth still win.
        #[arg(long)]
        calibre: Option<String>,
        /// Beat rate in beats per hour (default: the take's, for a sound
        /// file its folder's session.toml lists; else the calibre's, or
        /// guessed).
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Lift angle in degrees (default: the take's, for a sound file its
        /// folder's session.toml lists; else the calibre's, or 52, named as
        /// the default).
        #[arg(long, value_parser = parse_lift)]
        lift: Option<f64>,
        /// Comma-separated steady tones to notch out, Hz (e.g. 5000,6000,7000).
        #[arg(long, value_delimiter = ',', value_parser = parse_positive)]
        notch: Vec<f64>,
        /// High-pass corner, Hz.
        #[arg(long, default_value_t = timegrapher_core::dsp::DEFAULT_HIGHPASS_HZ, value_parser = parse_positive)]
        highpass: f64,
        /// Escape wheel teeth, used to name periodic components (default:
        /// the calibre's; with neither, no escape wheel is named).
        #[arg(long, value_parser = parse_escape_teeth)]
        escape_teeth: Option<u32>,
        /// Write one row per beat to this CSV file.
        #[arg(long)]
        beats: Option<PathBuf>,
        /// Write rate and amplitude per window to this CSV file.
        #[arg(long)]
        windows: Option<PathBuf>,
        /// Write the readings over time, each averaged over
        /// `--trend-average` seconds as the app's charts read them, to this
        /// CSV file.
        #[arg(long)]
        trend: Option<PathBuf>,
        /// Seconds each `--trend` reading is averaged over (the app's
        /// Average Over).
        #[arg(long, default_value_t = timegrapher_core::live::DEFAULT_AVERAGE_S, value_parser = parse_trend_average)]
        trend_average: f64,
        /// Correct the rate with the clock error stored for this input,
        /// by its name or its id (see `clock list`); a name several stored
        /// inputs share is refused. Without it, the input named in the
        /// recording's sidecar is used when one is stored.
        #[arg(long)]
        device: Option<String>,
        /// Correct the rate for a sound card this many ppm fast (negative
        /// if slow), instead of a stored correction.
        #[arg(long, allow_hyphen_values = true, value_parser = parse_card_ppm)]
        card_ppm: Option<f64>,
        /// Print the summary as JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Measure the three sounds of each side's beat.
    Shape {
        /// The recording: one sound file, WAV or FLAC.
        file: PathBuf,
        /// The movement (e.g. "ETA 2824-2"; see `calibres`): its beat rate
        /// and lift angle where the take and --bph, --lift give none.
        #[arg(long)]
        calibre: Option<String>,
        /// Beat rate in beats per hour (default: the take's, for a sound
        /// file its folder's session.toml lists; else guessed).
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Lift angle in degrees (default: the take's, for a sound file its
        /// folder's session.toml lists; else 52).
        #[arg(long, value_parser = parse_lift)]
        lift: Option<f64>,
        /// Comma-separated steady tones to notch out, Hz.
        #[arg(long, value_delimiter = ',', value_parser = parse_positive)]
        notch: Vec<f64>,
        /// High-pass corner, Hz.
        #[arg(long, default_value_t = timegrapher_core::dsp::DEFAULT_HIGHPASS_HZ, value_parser = parse_positive)]
        highpass: f64,
        /// Print the measurements as JSON instead of text.
        #[arg(long)]
        json: bool,
        /// Write the Tick and Tock whole-recording templates to this CSV file
        /// (columns `even` and `odd`).
        #[arg(long)]
        templates: Option<PathBuf>,
    },
    /// The sound of the Tick and the Tock over a stretch of a recording,
    /// with the unlock, drop and sound marks the engine measured on them:
    /// the place to look when amplitude or beat error seem wrong.
    Profile {
        /// The recording: one sound file, WAV or FLAC.
        file: PathBuf,
        /// The movement (e.g. "ETA 2824-2"; see `calibres`): its beat rate
        /// and lift angle where the take and --bph, --lift give none.
        #[arg(long)]
        calibre: Option<String>,
        /// Start of the stretch, seconds from the start of the recording.
        #[arg(long, default_value_t = 0.0, value_parser = parse_non_negative)]
        at: f64,
        /// Length of the stretch, seconds.
        #[arg(long, default_value_t = 10.0, value_parser = parse_positive)]
        span: f64,
        /// Beat rate in beats per hour (default: the take's, for a sound
        /// file its folder's session.toml lists; else guessed).
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Lift angle in degrees (default: the take's, for a sound file its
        /// folder's session.toml lists; else 52).
        #[arg(long, value_parser = parse_lift)]
        lift: Option<f64>,
        /// Comma-separated steady tones to notch out, Hz.
        #[arg(long, value_delimiter = ',', value_parser = parse_positive)]
        notch: Vec<f64>,
        /// High-pass corner, Hz.
        #[arg(long, default_value_t = timegrapher_core::dsp::DEFAULT_HIGHPASS_HZ, value_parser = parse_positive)]
        highpass: f64,
        /// Print the profiles (envelopes and marks) as JSON instead of text.
        #[arg(long)]
        json: bool,
        /// Also draw them to this SVG file.
        #[arg(long)]
        svg: Option<PathBuf>,
    },
    /// Analyse a long recording (hours to days): rate and amplitude over
    /// time and the periodic changes that point at a wheel of the train.
    Long {
        /// The recording; several files are read as one continuous
        /// recording, in the order given (a capture split into segments).
        /// A folder stands for its WAV and FLAC files, sorted by name; a
        /// take's folder is read with its session.toml.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Clock log for calibrating the sound card: system time against
        /// audio captured, written during the recording, a line every
        /// minute or less; CSV or whitespace-separated, such as
        /// `unix_s,frames` or `time_ns,bytes`. It is right only where the
        /// computer corrects its clock's speed. A take's folder brings its
        /// own; this one replaces it for every entry.
        #[arg(long)]
        clock: Option<PathBuf>,
        /// Without a clock log, or with one too short or uneven to correct
        /// by, and no USB lines: correct with the clock error stored for
        /// this input, by its name or its id (see `clock list`); a name
        /// several stored inputs share is refused.
        #[arg(long)]
        device: Option<String>,
        /// Without a clock log, or with one too short or uneven to correct
        /// by, and no USB lines: correct for a sound card this many ppm
        /// fast (negative if slow).
        #[arg(long, allow_hyphen_values = true, value_parser = parse_card_ppm)]
        card_ppm: Option<f64>,
        /// Beat rate in beats per hour (guessed if omitted).
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Lift angle in degrees (default: the calibre's; 52 without a
        /// calibre or when the table has no lift angle for it).
        #[arg(long, value_parser = parse_lift)]
        lift: Option<f64>,
        /// Comma-separated steady tones to notch out, Hz.
        #[arg(long, value_delimiter = ',', value_parser = parse_positive)]
        notch: Vec<f64>,
        /// High-pass corner, Hz.
        #[arg(long, default_value_t = timegrapher_core::dsp::DEFAULT_HIGHPASS_HZ, value_parser = parse_positive)]
        highpass: f64,
        /// The movement, to name periodic components after its wheels and
        /// take its lift angle from the table (e.g. "ETA 2824-2", "Rolex
        /// 3235"; a name not in the catalogue is an error that points to
        /// `timegrapher calibres --search`, and one several calibres share
        /// is an error that lists them).
        #[arg(long)]
        calibre: Option<String>,
        /// Escape wheel teeth, used to name periodic components (default:
        /// the calibre's; with neither, no escape wheel is named).
        #[arg(long, value_parser = parse_escape_teeth)]
        escape_teeth: Option<u32>,
        /// Another wheel to name, as NAME=SECONDS per turn (repeatable),
        /// e.g. --wheel "third wheel=450".
        #[arg(long, value_parser = parse_wheel_flag)]
        wheel: Vec<String>,
        /// Folder for the report and data files (default: next to the
        /// recording, named after it).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Print the summary as JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// The structure of each series of readings in time order. Tests the
    /// rate, amplitude and beat error of a take for correlation between
    /// readings (autocorrelation, Ljung–Box, Allan deviation, CUSUM),
    /// level changes, a trend, a cycle (period search) and two levels
    /// (two-state finder), and states what each finds with its statistics.
    Series {
        /// The recording; several files are read as one continuous
        /// recording, in the order given. A folder stands for its WAV and
        /// FLAC files, sorted by name; a take's folder is read with its
        /// session.toml.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Clock log for calibrating the sound card (as for `long`).
        #[arg(long)]
        clock: Option<PathBuf>,
        /// Beat rate in beats per hour (guessed if omitted).
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Lift angle in degrees (default: the calibre's; 52 without a
        /// calibre or when the table has no lift angle for it).
        #[arg(long, value_parser = parse_lift)]
        lift: Option<f64>,
        /// Comma-separated steady tones to notch out, Hz.
        #[arg(long, value_delimiter = ',', value_parser = parse_positive)]
        notch: Vec<f64>,
        /// High-pass corner, Hz.
        #[arg(long, default_value_t = timegrapher_core::dsp::DEFAULT_HIGHPASS_HZ, value_parser = parse_positive)]
        highpass: f64,
        /// The movement, to name periodic components after its wheels and
        /// take its lift angle from the table (e.g. "ETA 2824-2", "Rolex
        /// 3235"; a name not in the catalogue is an error that points to
        /// `timegrapher calibres --search`, and one several calibres share
        /// is an error that lists them).
        #[arg(long)]
        calibre: Option<String>,
        /// Escape wheel teeth, used to name periodic components (default:
        /// the calibre's; with neither, no escape wheel is named).
        #[arg(long, value_parser = parse_escape_teeth)]
        escape_teeth: Option<u32>,
        /// Another wheel to name, as NAME=SECONDS per turn (repeatable).
        #[arg(long, value_parser = parse_wheel_flag)]
        wheel: Vec<String>,
        /// Length of each rate reading, seconds; also the Average Over of
        /// the readings that say where a watch is heard.
        #[arg(long, default_value_t = 10.0, value_parser = parse_positive)]
        reading: f64,
        /// Hours since the watch was last fully wound when the take
        /// started (for the 0 h / 24 h comparison). Left out, it is
        /// the take's session file's; with neither, the wind is not given
        /// and hours are from the take's start, never taken as hours since
        /// full wind.
        #[arg(long, value_parser = parse_non_negative)]
        wind_h: Option<f64>,
        /// Count the distributions over stretches of this many minutes as
        /// well as over the whole take (0: the whole take only).
        #[arg(long, default_value_t = 60.0, value_parser = parse_non_negative)]
        stretch_min: f64,
        /// Print the result as JSON instead of text.
        #[arg(long)]
        json: bool,
        /// With --json, add the chart data behind
        /// each headline (the readings, the period search and the fold):
        /// a few hundred kB on a long take.
        #[arg(long, requires = "json")]
        views: bool,
        /// With --json, add the time-frequency maps of each series (an
        /// STFT and a synchrosqueezed wavelet transform) and the wavelet
        /// coherence of the rate with the amplitude and of Tick's
        /// amplitude with Tock's, the Lomb-Scargle periodogram of each
        /// series' readings and each series' kurtogram: about 4.1 MB on a
        /// 2 h take (parts 6 and 7 of a DD3285 take).
        #[arg(long, requires = "json")]
        maps: bool,
    },
    /// Check GitHub for a newer published release (one request; nothing
    /// is downloaded or installed).
    Update {
        /// Print the result as JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// The user guide of this version, as Markdown: its contents, a chapter,
    /// a section, or a search for the words on the app's screen.
    Guide {
        /// The chapter, by number or file name ("7", "m8",
        /// "07-profile-and-scope"), with # and a heading for one section
        /// ("07-profile-and-scope#the-scope"). Left out: the contents.
        #[arg(default_value = "", hide_default_value = true)]
        page: String,
        /// Find the sections with these words, best first, each with the
        /// page to ask for and its closest passage.
        #[arg(long, value_name = "WORDS", conflicts_with = "page")]
        search: Option<String>,
        /// Print the text or the sections found as JSON.
        #[arg(long)]
        json: bool,
    },
    /// The table of calibres: beat rate, lift angle, escape wheel teeth and
    /// the turn of each train wheel, for `--calibre`, with the wheel periods
    /// and calibres added in the app (calibres.json in the settings folder).
    #[command(args_conflicts_with_subcommands = true)]
    Calibres {
        #[command(subcommand)]
        action: Option<CalibresAction>,
        /// Show only this calibre, with every wheel: its period from the
        /// table or the user, or unknown; and its notes and sources.
        name: Option<String>,
        /// List the calibres that answer this, best first: a calibre's
        /// name, other names or maker under any of its names ("dd 3235",
        /// "AP 3120").
        #[arg(long, conflicts_with = "name")]
        search: Option<String>,
        /// Print the table as JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// A going train worked out from its tooth and leaf counts: each
    /// wheel's turn, the beat rate where only periods are given, and each
    /// mesh's period. Counts are TEETH/LEAVES (the wheel's teeth, the
    /// leaves of the pinion on the same arbor), e.g. `--fourth 108/9`.
    Train {
        /// Start from this calibre's counts and periods (the table's and
        /// those added in the app); the flags below replace them.
        #[arg(long)]
        calibre: Option<String>,
        /// Beats per hour; the calibre's when left out.
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// The escape wheel's teeth and the escape pinion's leaves.
        #[arg(long)]
        escape: Option<String>,
        /// The fourth wheel's teeth and the fourth pinion's leaves.
        #[arg(long)]
        fourth: Option<String>,
        /// The third wheel's teeth and the third pinion's leaves.
        #[arg(long)]
        third: Option<String>,
        /// The centre wheel's teeth and the centre pinion's leaves.
        #[arg(long)]
        centre: Option<String>,
        /// The barrel's teeth.
        #[arg(long)]
        barrel: Option<String>,
        /// Periods known, ARBOR=SECONDS, several split by commas or the
        /// flag repeated, e.g. `--period fourth=60,centre=3600`.
        #[arg(long)]
        period: Vec<String>,
        /// Print the result as JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// List the sound inputs, with the sample rates and formats each supports.
    Devices {
        /// Print the list as JSON instead of text.
        #[arg(long)]
        json: bool,
        /// Read each USB microphone's automatic gain switch (macOS: over
        /// USB; Windows: the system's control), instead of listing the inputs.
        #[arg(long, conflicts_with_all = ["agc_off", "agc_on"])]
        agc: bool,
        /// Turn each USB microphone's automatic gain off (macOS, Windows),
        /// and read it back. The microphone turns it on again when it is
        /// plugged in.
        #[arg(long, conflicts_with = "agc_on")]
        agc_off: bool,
        /// Turn it back on (macOS, Windows).
        #[arg(long)]
        agc_on: bool,
    },
    /// Measure the microphone input: record a few seconds and report the
    /// level, clipping, whether the background rises between ticks, the
    /// signal above noise and whether a regular beat is found, with the
    /// mixer changes --apply makes. Changes nothing without --apply.
    Doctor {
        /// Sound input to use: part of its name or id from `devices`
        /// (default: the system's default input).
        #[arg(long)]
        device: Option<String>,
        /// ALSA card (number or name) whose mixer to read on Linux
        /// (default: from the device, or the only USB sound card).
        #[arg(long)]
        card: Option<String>,
        /// Seconds to record: by default the 10 s a reading needs, under
        /// which there is no verdict and no figures (#2333). Up to twice as
        /// long where sound is lost.
        #[arg(long, default_value_t = timegrapher_core::measure::SHORT_SPAN_S, value_parser = parse_recording_seconds)]
        seconds: f64,
        /// Check a recording instead of listening live, with the beat rate
        /// and escapement `analyze` reads it with.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Keep the recording as a WAV file, with its device and mixer
        /// settings in FILE.json beside it.
        #[arg(long)]
        save: Option<PathBuf>,
        /// Make the listed mixer changes (Linux): sets the peak to about
        /// −10 dBFS (6 dB down on an input that clips) and turns automatic
        /// gain off, then checks again.
        /// Ask the watch's owner before using this: it changes their
        /// computer's settings.
        #[arg(long)]
        apply: bool,
        /// Beat rate in beats per hour (default: the take's, for a sound
        /// file its folder's session.toml lists; else guessed).
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Print the report as JSON instead of text.
        #[arg(long)]
        json: bool,
    },
    /// Each sound input's clock error: a sound card's crystal is off by a
    /// steady 10-50 ppm (1-4 s/d on every rate). Measure it once and
    /// `analyze`, `long` and the app correct rates read on that input.
    Clock {
        #[command(subcommand)]
        action: ClockAction,
        /// Print the result as JSON instead of text.
        #[arg(long, global = true)]
        json: bool,
    },
    /// A motorised stand's controller and servos (#3030): list the
    /// controllers, read the servos, jog one, move a stand set up, switch
    /// the torque off, give a servo another bus ID, wiggle one. Nothing
    /// moves unless the command says so, and every move ends with the
    /// torque off. OTG_SIM_STAND=N lists N simulated controllers too.
    Stand {
        #[command(subcommand)]
        action: StandAction,
        /// Print the result as JSON instead of text.
        #[arg(long, global = true)]
        json: bool,
    },
    /// Record one position of a test into a session folder: a take folder
    /// as the desktop app saves it, checked at once and added to the
    /// folder's session.toml for `session`, with what was measured: no
    /// regular beat, or clipping, is stated, not refused. Listens only while
    /// it runs, for --seconds.
    Record {
        /// The session folder (created if missing); one per watch and test.
        /// Left out, --watch names a watch in the app's library, and the
        /// folder is made among its takes.
        folder: Option<PathBuf>,
        /// The app's library, for --watch without a FOLDER (default:
        /// Timegrapher Data in the home folder).
        #[arg(long)]
        library: Option<PathBuf>,
        /// Position (core `Position::accepted_names`).
        #[arg(long, value_parser = parse_recorded_position, help = format!("Position: {}", timegrapher_core::session::Position::accepted_names()))]
        position: String,
        /// Seconds to record.
        #[arg(long, default_value_t = 120.0, value_parser = parse_take_seconds)]
        seconds: f64,
        /// Sound input: part of its name or id from `devices` (default:
        /// the system's default input).
        #[arg(long)]
        device: Option<String>,
        /// Read this WAV or FLAC instead of the microphone (to try the
        /// command, and for tests).
        #[arg(long)]
        file: Option<PathBuf>,
        /// The watch, in the owner's words (for a new session file).
        /// Without a FOLDER, a watch in the app's library: its calibre,
        /// beat rate and lift angle fill in those not given, the
        /// calibre's own as they are now where it has them.
        #[arg(long)]
        watch: Option<String>,
        /// The movement, from the calibre table: gives bph and lift when
        /// they are not given (a name not in the catalogue is an error
        /// that points to `timegrapher calibres --search`, and one several
        /// calibres share is an error that lists them).
        #[arg(long)]
        calibre: Option<String>,
        /// Beat rate in beats per hour (guessed if omitted).
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Lift angle in degrees (default: the calibre's, else 52).
        #[arg(long, value_parser = parse_lift)]
        lift: Option<f64>,
        /// Hours since the watch was fully wound (0 for the fully wound
        /// half of a test, 24 for the run-down half); left out of the
        /// session file when not given.
        #[arg(long, value_parser = parse_non_negative)]
        wind_h: Option<f64>,
        /// The temperature of the watch and the room, °C, typed in: from
        /// -40 to 125, kept to a tenth with the take, and left out when
        /// not given. No reading is changed by it.
        #[arg(long, allow_hyphen_values = true, value_parser = parse_temperature)]
        temperature_c: Option<f64>,
        /// A Power Reserve Test: record until the watch stops (the last
        /// beat heard before 10 minutes with none) or 80 hours pass, in
        /// place of --seconds, and keep the run, hour by hour, in the
        /// session folder's power-reserve.json; a folder that already
        /// holds one is refused. Into a library (--watch without FOLDER)
        /// the test is one take, as the app files it.
        #[arg(long, conflicts_with = "seconds")]
        power_reserve: bool,
        /// Print the result as JSON instead of text.
        #[arg(long)]
        json: bool,
        /// Keep the latest readings in this file while recording, replaced
        /// about once a second (`timegrapher.live/1`), for a live view.
        /// With --file the file is played back in real time.
        #[arg(long)]
        live: Option<PathBuf>,
        /// End the recording early once this file exists, as the app's
        /// Stop does: a way for another program to stop it. The take is
        /// kept and checked; a Power Reserve Test ends "by hand" with its
        /// hours. Refused if the file is already there.
        #[arg(long, value_parser = parse_stop_file)]
        stop_file: Option<PathBuf>,
    },
    /// Read a watch measured in several positions (and states of wind)
    /// into one multi-position report, Witschi style.
    Session {
        /// A session file, a folder holding one, or recordings named by
        /// position (core `Position::accepted_names`).
        #[arg(required = true, help = format!(
            "A session file (session.toml), a folder holding one, or the recordings \
             themselves with the position in each file name: {}",
            timegrapher_core::session::Position::accepted_names()
        ))]
        paths: Vec<PathBuf>,
        /// Write a session.toml for this folder of recordings to edit, and stop.
        #[arg(long)]
        init: bool,
        /// Beat rate in beats per hour (overrides the session file).
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Lift angle in degrees (overrides the session file; default 52).
        #[arg(long, value_parser = parse_lift)]
        lift: Option<f64>,
        /// The movement (e.g. "ETA 2824-2", "Rolex 3235"; an unknown name
        /// lists the known ones, and one several share lists those): its beat rate, lift angle and wheels
        /// where --bph, --lift and the session file give none.
        #[arg(long)]
        calibre: Option<String>,
        /// Seconds skipped at the start of each recording while the watch
        /// settles (overrides the session file; default 20). It changes
        /// nothing where the stand turned the watch through positions: the
        /// run's visits say where each began to be measured.
        #[arg(long, value_parser = parse_non_negative)]
        settle: Option<f64>,
        /// Skip the beat-shape measurement.
        #[arg(long)]
        no_shape: bool,
        /// Skip the periodic-change search.
        #[arg(long)]
        no_cycles: bool,
        /// Folder for the report (default: session_report next to the session file).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Print the summary as JSON instead of text.
        #[arg(long)]
        json: bool,
        /// How the text, the HTML report and the text reports name the
        /// positions: crown (Crown Up, CU, 3H), hour-up (3 Up, 3H),
        /// hour-down (9 Down) or pendant (Pendant Up, PU). The JSON
        /// keeps its codes.
        #[arg(long, value_parser = parse_position_names, default_value = "crown")]
        position_names: timegrapher_core::position_names::PositionNames,
    },
    /// For developers: check the engine against tg on stored takes. Every
    /// reading of every session file under ROOT is measured again and
    /// compared with its tg reference and a baseline. Exit code 3 when a value moved away from
    /// tg by more than its margin, a reading lost beats or a value, required
    /// evidence is missing/unreadable, or an existing recording label changed.
    #[command(display_order = DEVELOPER_ORDER)]
    Regress {
        /// A folder of takes, each with a session.toml whose readings carry
        /// tg's numbers (e.g. a clone of the recordings repo).
        root: PathBuf,
        /// Baseline file (default: regress-baseline.json in ROOT).
        #[arg(long)]
        baseline: Option<PathBuf>,
        /// Accept successful measurements and label changes into the baseline.
        /// Required missing or unreadable evidence still prevents writing.
        #[arg(long)]
        write_baseline: bool,
        /// Only the takes whose folder name contains this (repeatable).
        #[arg(long = "take")]
        takes: Vec<String>,
        /// Readings measured at once (default: one per processor).
        #[arg(long)]
        jobs: Option<usize>,
        /// Margin for rate, s/d.
        #[arg(long, default_value_t = 0.3, value_parser = parse_non_negative)]
        rate_margin: f64,
        /// Margin for amplitude, degrees.
        #[arg(long, default_value_t = 1.5, value_parser = parse_non_negative)]
        amplitude_margin: f64,
        /// Margin for beat error, ms.
        #[arg(long, default_value_t = 0.03, value_parser = parse_non_negative)]
        beat_error_margin: f64,
        /// List every value, not only those that moved.
        #[arg(long)]
        all: bool,
        /// Print the outcome as JSON instead of text.
        #[arg(long)]
        json: bool,
        /// No progress lines or recording file names (for public CI logs).
        #[arg(long)]
        quiet: bool,
        /// ROOT is a checkout of the public corpus: download the audio it
        /// needs from the corpus's releases first (with curl), checked by
        /// SHA-256.
        #[arg(long)]
        fetch: bool,
        /// Only download and check the audio --fetch would, then stop
        /// without reading a take (CI's other regress checks).
        #[arg(long)]
        fetch_only: bool,
        /// Also run the corpus's smoke takes (no tg reference) through the
        /// engine; they fail only if it panics.
        #[arg(long)]
        smoke: bool,
        /// Read only the corpus's holdout takes: judged against tg,
        /// printed as counts only. The counts never fail it; an unreadable
        /// reading or a declared holdout take with no session file does.
        #[arg(long)]
        holdout: bool,
        /// With --holdout, print every reading's numbers too (milestone
        /// runs only, never in CI).
        #[arg(long)]
        reveal: bool,
    },
    /// Make a zip to attach to an issue: an excerpt of the recording, what
    /// was measured, the system, clock corrections and logs, with the home
    /// folder, user and host names removed, and the names of the watches
    /// in ~/Timegrapher Data or in the Watches folder the recording is in:
    /// look through it for any other name. Never opens the microphone.
    /// With --replay, run a bundle's commands again and show what moved.
    Report {
        /// The recording (a file, or a folder of segments), if the report
        /// is about one.
        recording: Vec<PathBuf>,
        /// Start of the excerpt, seconds into the recording.
        #[arg(long, default_value_t = 0.0, value_parser = parse_non_negative)]
        at: f64,
        /// Length of the excerpt, seconds (5 minutes of FLAC is about 18 MB;
        /// GitHub takes attachments up to 25 MB).
        #[arg(long, default_value_t = 300.0, value_parser = parse_positive)]
        span: f64,
        /// Leave the audio out.
        #[arg(long)]
        no_audio: bool,
        /// Leave the take's analysis (its beats and amplitude windows) out,
        /// which saves reading the whole recording once more.
        #[arg(long)]
        no_analysis: bool,
        /// What the report is about (default: reading with a recording, bug
        /// without).
        #[arg(long, value_enum)]
        kind: Option<bundle_cmd::Kind>,
        /// What happened, in your words.
        #[arg(long)]
        note: Option<String>,
        /// Beat rate in beats per hour, as set when the problem showed.
        #[arg(long, value_parser = parse_bph)]
        bph: Option<u32>,
        /// Lift angle in degrees, as set.
        #[arg(long, value_parser = parse_lift)]
        lift: Option<f64>,
        /// Folder for the zip (default: the current folder).
        #[arg(long)]
        out: Option<PathBuf>,
        /// Say you listened to the excerpt and it holds nothing private.
        #[arg(long)]
        listened_back: bool,
        /// Offer the excerpt to the public test corpus under CC0. Only the
        /// person who made the recording should set this.
        #[arg(long)]
        cc0: bool,
        /// Run the commands of this bundle (zip or unpacked folder) with
        /// this build and show what moved.
        #[arg(long, conflicts_with_all = ["recording", "no_audio", "no_analysis", "note", "out", "cc0", "listened_back"])]
        replay: Option<PathBuf>,
        /// Print the manifest (or the replay) as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Write a stretch of a recording or take as one FLAC file, its
    /// samples untouched: for a program that keeps the sound beside a
    /// reading. Never opens the microphone; never writes over a file.
    Excerpt {
        /// The recording (a file, or a take folder of segments).
        #[arg(required = true)]
        recording: Vec<PathBuf>,
        /// The FLAC file to write, its name ending in .flac. It must not
        /// exist yet.
        #[arg(long)]
        out: PathBuf,
        /// Start of the excerpt, seconds into the recording.
        #[arg(long, default_value_t = 0.0)]
        from: f64,
        /// End of the excerpt, seconds into the recording (default: its end).
        #[arg(long)]
        to: Option<f64>,
        /// Print what was written as JSON.
        #[arg(long)]
        json: bool,
    },
    /// The watches in the library the app keeps, with their details and
    /// takes, and the takes Quick Listen left in Unsorted; and the changes
    /// the app's Watches view makes (new, edit, add-take, move-take, note,
    /// keep-analysis-only, delete-take, add-photos, delete-photo).
    Watches {
        #[command(subcommand)]
        action: WatchesAction,
        /// The library's folder (default: Timegrapher Data in the home
        /// folder). A library chosen elsewhere in the app's Settings has to
        /// be named here.
        #[arg(long, global = true)]
        library: Option<PathBuf>,
        /// Print JSON instead of text.
        #[arg(long, global = true)]
        json: bool,
    },
    /// For developers: write a synthetic watch recording (for testing).
    #[command(display_order = DEVELOPER_ORDER + 1)]
    Synth {
        /// The WAV file to write, or with --scenario the take folder.
        out: Option<PathBuf>,
        /// Write a take with a known hidden variation instead, as a take
        /// folder (FLAC files, session.json, session.toml, a README saying
        /// what is hidden); `list` names them.
        #[arg(long, conflicts_with_all = [
            "duration", "bph", "amplitude", "rate", "beat_error", "snr",
            "fault_period", "fault_length", "fault_rate", "fault_amplitude",
        ])]
        scenario: Option<String>,
        /// The noise and beat-to-beat variation of a scenario take.
        #[arg(long, default_value_t = 1, requires = "scenario")]
        seed: u64,
        #[arg(long, default_value_t = 60.0, value_parser = parse_positive)]
        duration: f64,
        #[arg(long, default_value_t = 28800, value_parser = parse_bph)]
        bph: u32,
        #[arg(long, default_value_t = 270.0, value_parser = parse_positive)]
        amplitude: f64,
        #[arg(long, default_value_t = 5.0, value_parser = parse_finite)]
        rate: f64,
        #[arg(long, default_value_t = 0.4, value_parser = parse_finite)]
        beat_error: f64,
        #[arg(long, default_value_t = 30.0, value_parser = parse_finite)]
        snr: f64,
        /// Add a fault that repeats every this many seconds (like a bad
        /// tooth on a wheel), lasting --fault-length seconds each time.
        #[arg(long, value_parser = parse_positive)]
        fault_period: Option<f64>,
        #[arg(long, default_value_t = 8.0, value_parser = parse_positive)]
        fault_length: f64,
        /// Rate change during the fault, s/d.
        #[arg(long, default_value_t = -30.0, value_parser = parse_finite)]
        fault_rate: f64,
        /// Amplitude change during the fault, degrees.
        #[arg(long, default_value_t = -15.0, value_parser = parse_finite)]
        fault_amplitude: f64,
    },
}

#[derive(Subcommand)]
enum CalibresAction {
    /// Every calibre in the shipped table as its reference page shows it,
    /// for opentimegrapher.org/calibres/: each line's words, headings,
    /// page addresses, links and alt text, all made by core. A calibre
    /// added in the app is not included.
    Export {
        /// Print the export as JSON (`timegrapher.calibres-export/1`).
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum WatchesAction {
    /// Each watch with its calibre, number of takes, newest take and size,
    /// and how many takes wait in Unsorted.
    List {
        /// Accepted and ignored: every watch is listed (watches are no
        /// longer archived).
        #[arg(long)]
        all: bool,
    },
    /// One watch's details and every take, newest first, each with its
    /// folder to pass to `session`, `long` or `series`. `Unsorted` shows
    /// the takes Quick Listen made.
    Show {
        /// The watch, by its name, or `Unsorted`.
        name: String,
    },
    #[command(flatten)]
    Change(watches_edit::Change),
}

/// Which controller a stand command opens.
#[derive(clap::Args)]
struct StandController {
    /// The controller: its port (/dev/ttyACM0, COM3, sim:1) or its USB
    /// serial number, as `stand list` shows them (default: the only one,
    /// or, but for `jog`, `set-bus-id` and `wiggle --id`, the only one
    /// with a stand kept for it).
    #[arg(long)]
    controller: Option<String>,
}

#[derive(Subcommand)]
enum StandAction {
    /// The USB serial devices on this computer, any of which may be a stand
    /// controller: each one's port, its USB
    /// serial number or that it reports none, and the stands kept for it.
    /// Opens no port.
    List,
    /// Each servo's raw count (0-4095), torque, fault bits, and its role
    /// and angle in a stand set up. Moves nothing.
    Read {
        /// A servo's bus ID; repeat for several (default: every servo
        /// answering on IDs 0 to 20).
        #[arg(long = "id")]
        ids: Vec<u8>,
        /// Look for servos on every bus ID, 0 to 253 (about 25 s).
        #[arg(long, conflicts_with = "ids")]
        all_ids: bool,
        /// With --for: read again every MS milliseconds (1 to 60000), as
        /// a log: one line per read, each with its time since the first.
        #[arg(long, value_name = "MS", requires = "for_s", value_parser = clap::value_parser!(u32).range(1..=i64::from(timegrapher_core::stand::bench::MAX_READ_EVERY_MS)))]
        every: Option<u32>,
        /// With --every: how long to keep reading, seconds (above 0, at
        /// most 3600).
        #[arg(long = "for", value_name = "S", value_parser = parse_read_for, requires = "every")]
        for_s: Option<f64>,
        #[command(flatten)]
        which: StandController,
    },
    /// Turn one servo by a step and switch its torque off. Set up: inside
    /// its limits, positive clockwise as seen from the front (rotation) or
    /// the way that brings the clamp toward you (tilt).
    /// Not set up: along its raw counts, positive rising, at most 15°,
    /// never across the encoder's seam.
    Jog {
        /// The servo's bus ID.
        #[arg(long)]
        id: u8,
        /// The step, degrees (negative the other way).
        #[arg(allow_hyphen_values = true, value_parser = parse_finite)]
        deg: f64,
        #[command(flatten)]
        which: StandController,
    },
    /// Move a stand set up to a position, or its servos to angles, one
    /// servo after the other, and switch the torque off. Refused, with
    /// nothing moved, when a servo reads outside its limits before the
    /// move or the target is out of reach.
    Move {
        /// The position: DU, DD, "12 down", "3 down", "6 down", "9 down", a
        /// poise stop (1H30...), or Witschi's names.
        #[arg(value_parser = parse_position, conflicts_with_all = ["tilt", "rotation"], required_unless_present_any = ["tilt", "rotation"])]
        position: Option<String>,
        /// Tilt angle, degrees (0 at 6 Down, positive the way that brings the
        /// clamp toward you).
        #[arg(long, allow_hyphen_values = true, value_parser = parse_finite)]
        tilt: Option<f64>,
        /// Rotation angle, degrees (0 at 6 Down, positive clockwise as seen
        /// from the front).
        #[arg(long, allow_hyphen_values = true, value_parser = parse_finite)]
        rotation: Option<f64>,
        /// One of the stand's servos' bus IDs, when several stands on the
        /// controller are set up.
        #[arg(long)]
        id: Option<u8>,
        #[command(flatten)]
        which: StandController,
    },
    /// Switch the torque off (default: every servo answering on IDs 0 to
    /// 20), say after a command was interrupted. Moves nothing.
    Release {
        /// A servo's bus ID; repeat for several.
        #[arg(long = "id")]
        ids: Vec<u8>,
        /// Every bus ID, 0 to 253 (about 25 s).
        #[arg(long, conflicts_with = "ids")]
        all_ids: bool,
        #[command(flatten)]
        which: StandController,
    },
    /// Give a servo another bus ID, kept through power off; a stand kept
    /// with it follows. Servos come from the factory on ID 1, so connect
    /// one at a time until each has its own. Moves nothing.
    SetBusId {
        /// The servo's bus ID now.
        id: u8,
        /// Its new bus ID, 0 to 253.
        to: u8,
        #[command(flatten)]
        which: StandController,
    },
    /// Turn a servo a few degrees and back, so you can see which it is
    /// (or a microphone can hear it). Ends where it started, torque off.
    Wiggle {
        /// The servo's bus ID (default: the rotation servo of the one
        /// stand kept for the controller).
        #[arg(long)]
        id: Option<u8>,
        /// How many times, half a second apart.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=i64::from(timegrapher_core::stand::bench::MAX_WIGGLES)))]
        times: u32,
        #[command(flatten)]
        which: StandController,
    },
}

#[derive(Subcommand)]
enum ClockAction {
    /// The stored corrections and where they are kept.
    List,
    /// Time an input against the system clock (which must be kept by
    /// NTP). Nothing needs to be on the microphone. Twenty minutes gives
    /// the error to a fraction of a ppm; on Windows it takes 70 or more.
    Measure {
        /// Sound input: part of its name or id from `devices` (default:
        /// the system's default input).
        #[arg(long)]
        device: Option<String>,
        #[arg(long, default_value_t = timegrapher_core::clock::MEASURE_S / 60.0, value_parser = parse_clock_minutes)]
        minutes: f64,
        /// Keep the result for this input.
        #[arg(long)]
        save: bool,
    },
    /// Read the error from a recording's clock log (audio position
    /// against the computer's clock; see `long --clock`).
    FromLog {
        /// The clock log: the recording's audio position against the
        /// computer's clock.
        log: PathBuf,
        /// The recording the log belongs to (for its sample rate, and
        /// the breaks the session.json beside it lists).
        recording: PathBuf,
        /// The input it was recorded on, as `devices` names it.
        #[arg(long)]
        device: String,
        /// Keep the result for this input.
        #[arg(long)]
        save: bool,
    },
    /// Store a known error by hand: ppm fast, negative if slow.
    Set {
        /// The input, as `devices` names it.
        device: String,
        /// Its error in ppm.
        #[arg(allow_hyphen_values = true, value_parser = parse_card_ppm)]
        ppm: f64,
    },
    /// Remove an input's stored correction.
    Forget {
        /// The input, as `devices` names it, or its id where two inputs
        /// share a name.
        device: String,
    },
}

/// The OS error a write to a pipe whose reader has gone fails with: EPIPE,
/// 32 on Linux and macOS alike.
#[cfg(unix)]
const BROKEN_PIPE_OS_ERROR: i32 = 32;

/// The status to exit with when stdout's reader has gone: 141, which is
/// 128 + 13 (SIGPIPE), what `cat`, `grep` and `git` give in the same pipe,
/// so a shell or script still sees that the output was not all written.
#[cfg(unix)]
const STDOUT_READER_GONE_STATUS: i32 = 141;

/// Whether a panic is `println!` failing because stdout's reader has gone,
/// as when the output is piped into `head` or `less` is quit early
/// (#2098). Rust ignores SIGPIPE, so the write fails with EPIPE, and
/// `println!` panics with "failed printing to stdout: " and that error.
#[cfg(unix)]
fn stdout_reader_gone(message: &str) -> bool {
    let gone = std::io::Error::from_raw_os_error(BROKEN_PIPE_OS_ERROR).to_string();
    message
        .strip_prefix("failed printing to stdout: ")
        .is_some_and(|e| e == gone)
}

/// Exit quietly with status 141 when stdout's reader goes away mid-output,
/// as other command-line tools do, instead of a panic and exit 101 (#2098).
/// What a command prints to a terminal or a file is unchanged, and every
/// other panic is reported as before.
fn quiet_when_stdout_closes() {
    #[cfg(unix)]
    {
        let report = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let payload = info.payload();
            let message = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied());
            if message.is_some_and(stdout_reader_gone) {
                std::process::exit(STDOUT_READER_GONE_STATUS);
            }
            report(info);
        }));
    }
}

fn main() -> ExitCode {
    quiet_when_stdout_closes();
    let cli = Cli::parse();
    let res = match cli.command {
        Command::Regress {
            root,
            baseline,
            write_baseline,
            takes,
            jobs,
            rate_margin,
            amplitude_margin,
            beat_error_margin,
            all,
            json,
            quiet,
            fetch,
            fetch_only,
            smoke,
            holdout,
            reveal,
        } => {
            let o = regress_cmd::Options {
                fetch,
                fetch_only,
                smoke,
                holdout,
                reveal,
                root,
                baseline,
                write_baseline,
                takes,
                jobs,
                margins: regress_cmd::Margins {
                    rate_s_per_day: rate_margin,
                    amplitude_deg: amplitude_margin,
                    beat_error_ms: beat_error_margin,
                    ..Default::default()
                },
                all,
                json,
                quiet,
            };
            if let Err(e) = regress_cmd::check_flags(&o) {
                usage_error("regress", &e)
            }
            match regress_cmd::run(&o) {
                Ok(true) => Ok(()),
                Ok(false) => return ExitCode::from(3),
                Err(e) => Err(e),
            }
        }
        c => run(c),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Every command but `regress`, which says how it ended in its exit code.
fn run(c: Command) -> Result<(), String> {
    match c {
        c @ (Command::Analyze { .. } | Command::Shape { .. } | Command::Profile { .. }) => {
            measure_command(c)
        }
        c @ (Command::Long { .. } | Command::Series { .. }) => long_command(c),
        c @ (Command::Session { .. } | Command::Report { .. }) => session_command(c),
        Command::Excerpt {
            recording,
            out,
            from,
            to,
            json,
        } => {
            if let Err(e) =
                excerpt_cmd::check_span(from, to).and_then(|()| excerpt_cmd::check_out(&out))
            {
                usage_error("excerpt", &e)
            }
            excerpt_cmd::run(&excerpt_cmd::Options {
                recording,
                out,
                from,
                to,
                json,
            })
        }
        Command::Train {
            calibre,
            bph,
            escape,
            fourth,
            third,
            centre,
            barrel,
            period,
            json,
        } => train_cmd::run(&train_cmd::Options {
            calibre,
            bph,
            counts: [escape, fourth, third, centre, barrel],
            periods: period,
            json,
        }),
        c @ (Command::Synth { .. }
        | Command::Calibres { .. }
        | Command::Guide { .. }
        | Command::Watches { .. }
        | Command::Devices { .. }
        | Command::Update { .. }) => table_command(c),
        c @ (Command::Clock { .. } | Command::Doctor { .. } | Command::Record { .. }) => {
            tool_command(c)
        }
        Command::Stand { action, json } => stand_command(action, json),
        // Listed so a new command can't go unrouted.
        Command::Regress { .. } => unreachable!("main runs regress itself"),
    }
}

/// Analyze, shape and profile: the commands that read one recording. A
/// take folder of one recording is read as that file from the start, so
/// its session file's calibre, lift and beat rate, its `take` and its
/// clock are found as for the file (#2092).
fn measure_command(mut c: Command) -> Result<(), String> {
    if let Command::Analyze { file, .. }
    | Command::Shape { file, .. }
    | Command::Profile { file, .. } = &mut c
    {
        *file = timegrapher_core::audio::recording(file)
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    match c {
        Command::Analyze {
            file,
            calibre,
            bph,
            lift,
            notch,
            highpass,
            escape_teeth,
            beats,
            windows,
            trend,
            trend_average,
            device,
            card_ppm,
            json,
        } => {
            let outputs = [
                ("--beats", &beats),
                ("--windows", &windows),
                ("--trend", &trend),
            ];
            refuse_overwrites("analyze", &file, &outputs);
            calibres_cmd::resolve_for(&file, calibre.as_deref(), bph, lift, escape_teeth).and_then(
                |r| {
                    let cfg = analysis_config(&r, notch, highpass);
                    let take = session_cmd::take_of(&file, bph, lift, calibre.clone());
                    clock_cmd::correction(&file, device.as_deref(), card_ppm).and_then(|c| {
                        run_analyze(
                            &file,
                            &cfg,
                            &r.train,
                            (
                                beats,
                                windows,
                                trend.map(|path| TrendOut {
                                    path,
                                    average_s: trend_average,
                                    card_ppm,
                                    device: device.clone(),
                                }),
                            ),
                            c,
                            take,
                            json,
                        )
                    })
                },
            )
        }
        Command::Shape {
            file,
            calibre,
            bph,
            lift,
            notch,
            highpass,
            json,
            templates,
        } => {
            refuse_overwrites("shape", &file, &[("--templates", &templates)]);
            let r = calibres_cmd::resolve_for(&file, calibre.as_deref(), bph, lift, None)?;
            let o = shape_cmd::Options {
                cfg: analysis_config(&r, notch, highpass),
                json,
                templates: templates.as_deref(),
            };
            shape_cmd::run(&file, &o)
        }
        c @ Command::Profile { .. } => profile_command(c),
        _ => unreachable!("run passes measure_command only Analyze, Shape, Profile"),
    }
}

/// The recording `file` names, a take folder's one recording included; a
/// folder that names none is left for the command to refuse as it reads it.
fn recording_read(file: &Path) -> PathBuf {
    timegrapher_core::audio::recording(file).unwrap_or_else(|_| file.to_path_buf())
}

/// Refuse a `record --live` file that names the recording `--file` plays.
/// The live file is written as its name with .tmp first, so that too.
fn refuse_live_over_recording(file: Option<&Path>, live: &Option<PathBuf>) {
    if let Some(file) = file.map(recording_read) {
        let tmp = live.as_ref().map(|p| p.with_extension("tmp"));
        refuse_overwrites("record", &file, &[("--live", live)]);
        refuse_overwrites("record", &file, &[("--live", &tmp)]);
    }
}

/// Refuse the outputs given that name the recording `file`, a file of its
/// take or each other, before anything is read: a usage error, exit 2
/// (#2574, #3401).
fn refuse_overwrites(subcommand: &str, file: &Path, outputs: &[(&str, &Option<PathBuf>)]) {
    let given: Vec<(&str, &Path)> = (outputs.iter())
        .filter_map(|(flag, p)| p.as_deref().map(|p| (*flag, p)))
        .collect();
    if let Err(e) = output::files_apart(file, &given) {
        usage_error(subcommand, &e)
    }
}

/// What `analyze` reads a recording with, and `shape`, `profile` and
/// `doctor` with it (#2104, #3931):
/// the resolved beat rate, lift angle, escapement and escape wheel, and
/// the envelope's notches and high-pass corner.
fn analysis_config(r: &calibres_cmd::Resolved, notch: Vec<f64>, highpass: f64) -> AnalysisConfig {
    let mut cfg = AnalysisConfig {
        bph: r.bph,
        bph_from: r.bph_from,
        escape_teeth: r.escape_teeth,
        lift_known: r.lift_known,
        ..Default::default()
    };
    cfg.amplitude.lift_deg = r.lift_deg;
    cfg.amplitude.escapement = r.escapement;
    cfg.envelope.notch_hz = notch;
    cfg.envelope.highpass_hz = highpass;
    cfg.usb_whine = r.usb_whine;
    cfg
}

/// What `doctor` reads the sound with: a `file` as `analyze` reads it, its
/// take's settings included (#3931); the microphone with the defaults. A
/// session file that can't be read is said on stderr, which the MCP server
/// shows with the result.
fn doctor_analysis(file: Option<&Path>, bph: Option<u32>) -> Result<AnalysisConfig, String> {
    if let Some(Err(e)) = file.map(timegrapher_core::take_path::take_of) {
        eprintln!("note: read without the take's settings. {e}");
    }
    let r = match file {
        Some(f) => calibres_cmd::resolve_for(f, None, bph, None, None)?,
        None => calibres_cmd::resolve(None, bph, None, None)?,
    };
    let highpass = timegrapher_core::dsp::DEFAULT_HIGHPASS_HZ;
    Ok(analysis_config(&r, Vec::new(), highpass))
}

/// Profile: the sound of the Tick and of the Tock over a stretch.
fn profile_command(c: Command) -> Result<(), String> {
    let Command::Profile {
        file,
        calibre,
        at,
        span,
        bph,
        lift,
        notch,
        highpass,
        json,
        svg,
    } = c
    else {
        unreachable!("measure_command passes profile_command only Profile")
    };
    refuse_overwrites("profile", &file, &[("--svg", &svg)]);
    let r = calibres_cmd::resolve_for(&file, calibre.as_deref(), bph, lift, None)?;
    let o = profile_cmd::Options {
        cfg: analysis_config(&r, notch, highpass),
        at_s: at,
        span_s: span,
        json,
        svg: svg.as_deref(),
    };
    profile_cmd::run(&file, &o)
}

/// Long and series: the commands that read a long run.
fn long_command(c: Command) -> Result<(), String> {
    match c {
        Command::Long {
            files,
            clock,
            device,
            card_ppm,
            bph,
            lift,
            notch,
            highpass,
            calibre,
            escape_teeth,
            wheel,
            out,
            json,
        } => {
            let mut cfg = StreamConfig::default();
            cfg.analysis.bph = bph;
            cfg.analysis.envelope.notch_hz = notch;
            cfg.analysis.envelope.highpass_hz = highpass;
            long::run(
                &files,
                long::ClockArgs {
                    log: clock.as_deref(),
                    device: device.as_deref(),
                    card_ppm,
                },
                &cfg,
                lift,
                long::Train {
                    calibre: calibre.as_deref(),
                    escape_teeth,
                },
                &wheel,
                out,
                json,
            )
        }
        Command::Series {
            files,
            clock,
            bph,
            lift,
            notch,
            highpass,
            calibre,
            escape_teeth,
            wheel,
            reading,
            wind_h,
            stretch_min,
            json,
            views,
            maps,
        } => {
            let mut cfg = StreamConfig::default();
            cfg.analysis.bph = bph;
            cfg.analysis.envelope.notch_hz = notch;
            cfg.analysis.envelope.highpass_hz = highpass;
            if reading.is_nan() || reading <= 0.0 {
                Err("--reading must be a positive number of seconds".to_string())
            } else if stretch_min.is_nan() || stretch_min < 0.0 {
                Err("--stretch-min must be 0 or a positive number of minutes".to_string())
            } else {
                series_cmd::run(series_cmd::Options {
                    files: &files,
                    clock_log: clock.as_deref(),
                    stream: cfg,
                    lift,
                    train: long::Train {
                        calibre: calibre.as_deref(),
                        escape_teeth,
                    },
                    wheels: &wheel,
                    check: timegrapher_core::steadiness::Config {
                        rate_reading_s: reading,
                        wind_h,
                        stretch_s: stretch_min * 60.0,
                        ..Default::default()
                    },
                    json,
                    views,
                    maps,
                })
            }
        }
        _ => unreachable!("run passes long_command only Long, Series"),
    }
}

/// Session and report.
fn session_command(c: Command) -> Result<(), String> {
    match c {
        Command::Session {
            paths,
            init,
            bph,
            lift,
            calibre,
            settle,
            no_shape,
            no_cycles,
            out,
            json,
            position_names,
        } => {
            // More than one path for --init is a usage error, exit 2; a
            // path that is not a folder is the input failing, exit 1.
            if init && paths.len() > 1 {
                usage_error("session", session_cmd::INIT_ONE_FOLDER)
            }
            session_cmd::run(
                &paths,
                &session_cmd::Options {
                    read: timegrapher_core::session_doc::Options {
                        bph,
                        lift,
                        calibre,
                        settle,
                        no_shape,
                        no_cycles,
                        position_names,
                    },
                    out,
                    json,
                    init,
                },
            )
        }
        Command::Report {
            recording,
            at,
            span,
            no_audio,
            no_analysis,
            kind,
            note,
            bph,
            lift,
            out,
            listened_back,
            cc0,
            replay,
            json,
        } => match replay {
            Some(b) => bundle_cmd::replay(&b, json),
            None => {
                let kind = kind.unwrap_or(if recording.is_empty() {
                    bundle_cmd::Kind::Bug
                } else {
                    bundle_cmd::Kind::Reading
                });
                bundle_cmd::run(&bundle_cmd::Options {
                    recording,
                    at,
                    span,
                    no_audio,
                    no_analysis,
                    kind,
                    note,
                    bph,
                    lift,
                    out,
                    json,
                    listened_back,
                    cc0,
                })
            }
        },
        _ => unreachable!("run passes session_command only Session, Report"),
    }
}

/// Synth, the calibre table, watches, devices and updates.
fn table_command(c: Command) -> Result<(), String> {
    match c {
        Command::Synth {
            out,
            scenario,
            seed,
            duration,
            bph,
            amplitude,
            rate,
            beat_error,
            snr,
            fault_period,
            fault_length,
            fault_rate,
            fault_amplitude,
        } => match (scenario.as_deref(), out) {
            (Some("list"), _) => {
                print!("{}", synth_cmd::list());
                Ok(())
            }
            (Some(name), Some(out)) => synth_cmd::write(&out, name, seed),
            (_, None) => usage_error(
                "synth",
                "synth needs OUT: a WAV file, or with --scenario a folder",
            ),
            (None, Some(out)) => {
                let cfg = SynthConfig {
                    duration_s: duration,
                    bph,
                    rate_s_per_day: rate,
                    beat_error_ms: beat_error,
                    snr_db: snr,
                    ..Default::default()
                };
                let bad = |t: f64| fault_period.is_some_and(|p| t % p < fault_length);
                let audio = synth::generate(
                    &cfg,
                    |t| amplitude + if bad(t) { fault_amplitude } else { 0.0 },
                    |t| if bad(t) { fault_rate } else { 0.0 },
                );
                timegrapher_core::audio::write_wav(&out, &audio).map_err(|e| e.to_string())
            }
        },
        Command::Calibres {
            action: Some(CalibresAction::Export { json }),
            ..
        } => calibres_cmd::export(json),
        Command::Calibres {
            action: None,
            name,
            search,
            json,
        } => calibres_cmd::run(name.as_deref(), search.as_deref(), json),
        Command::Guide { page, search, json } => run_guide(&page, search.as_deref(), json),
        Command::Watches {
            action,
            library,
            json,
        } => match action {
            WatchesAction::List { all } => watches_cmd::list(library.as_deref(), all, json),
            WatchesAction::Show { name } => watches_cmd::show(&name, library.as_deref(), json),
            WatchesAction::Change(c) => watches_edit::run(&c, library.as_deref(), json),
        },
        Command::Devices {
            json,
            agc,
            agc_off,
            agc_on,
        } if agc || agc_off || agc_on => {
            run_usb_agc(json, agc_off.then_some(false).or(agc_on.then_some(true)))
        }
        Command::Devices { json, .. } => run_devices(json),
        Command::Update { json } => update_cmd::run(json),
        _ => {
            unreachable!(
                "run passes table_command only Synth, Calibres, Guide, Watches, Devices, Update"
            )
        }
    }
}

/// `guide`: a page of the user guide, or what a search of it finds.
fn run_guide(page: &str, search: Option<&str>, json: bool) -> Result<(), String> {
    use timegrapher_core::user_guide;
    let read = || {
        user_guide::read(page).map_err(|e| {
            format!("{e}; `timegrapher guide` lists the chapters, and `--search` finds words")
        })
    };
    if json {
        let body = match search {
            Some(words) => serde_json::json!({ "sections": user_guide::search(words) }),
            None => serde_json::json!({ "text": read()? }),
        };
        let settings = serde_json::json!({ "page": page, "search": search });
        return output::print("guide", output::input(&[], settings), &body);
    }
    match search {
        Some(words) => print!("{}", user_guide::search_text(words)),
        None => print!("{}", read()?),
    }
    Ok(())
}

/// `stand`: its action and the controller it names.
fn stand_command(action: StandAction, json: bool) -> Result<(), String> {
    use stand_cmd::Action;
    let (a, which) = match action {
        StandAction::List => (Action::List, None),
        StandAction::Read {
            ids,
            all_ids,
            every,
            for_s,
            which,
        } => (
            Action::Read {
                ids,
                all_ids,
                log: every.zip(for_s),
            },
            which.controller,
        ),
        StandAction::Jog { id, deg, which } => (Action::Jog { id, deg }, which.controller),
        StandAction::Move {
            position,
            tilt,
            rotation,
            id,
            which,
        } => (
            Action::Move {
                position,
                tilt,
                rotation,
                id,
            },
            which.controller,
        ),
        StandAction::Release {
            ids,
            all_ids,
            which,
        } => (Action::Release { ids, all_ids }, which.controller),
        StandAction::SetBusId { id, to, which } => (Action::SetBusId { id, to }, which.controller),
        StandAction::Wiggle { id, times, which } => {
            (Action::Wiggle { id, times }, which.controller)
        }
    };
    stand_cmd::run(a, which.as_deref(), json)
}

/// The clock, the doctor and recording.
fn tool_command(c: Command) -> Result<(), String> {
    match c {
        Command::Clock { action, json } => {
            let a = match action {
                ClockAction::List => clock_cmd::Action::List,
                ClockAction::Measure {
                    device,
                    minutes,
                    save,
                } => clock_cmd::Action::Measure {
                    device,
                    minutes,
                    save,
                },
                ClockAction::FromLog {
                    log,
                    recording,
                    device,
                    save,
                } => clock_cmd::Action::FromLog {
                    log,
                    recording,
                    device,
                    save,
                },
                ClockAction::Set { device, ppm } => clock_cmd::Action::Set { device, ppm },
                ClockAction::Forget { device } => clock_cmd::Action::Forget { device },
            };
            clock_cmd::run(a, json)
        }
        Command::Doctor {
            device,
            card,
            seconds,
            file,
            save,
            apply,
            bph,
            json,
        } => {
            if let (Some(file), Some(save)) = (&file, &save) {
                if let Err(e) = output::save_apart(&recording_read(file), save) {
                    usage_error("doctor", &e)
                }
            }
            let o = doctor::Options {
                analysis: doctor_analysis(file.as_deref(), bph)?,
                device,
                card,
                seconds,
                file,
                save,
                apply,
                json,
            };
            doctor::run(&o)
        }
        Command::Record {
            folder,
            library,
            position,
            seconds,
            device,
            file,
            watch,
            calibre,
            bph,
            lift,
            wind_h,
            temperature_c,
            json,
            live,
            power_reserve,
            stop_file,
        } => {
            if folder.is_none() && watch.is_none() {
                usage_error("record", record_cmd::FOLDER_OR_WATCH)
            }
            refuse_live_over_recording(file.as_deref(), &live);
            let o = record_cmd::Options {
                folder,
                library,
                position,
                seconds,
                device,
                file,
                watch,
                calibre,
                bph,
                lift,
                wind_h,
                temperature_c,
                json,
                live,
                power_reserve,
                stop_file,
            };
            record_cmd::run(&o)
        }
        _ => unreachable!("run passes tool_command only Clock, Doctor, Record"),
    }
}

fn run_analyze(
    file: &Path,
    cfg: &AnalysisConfig,
    train: &long::ResolvedTrain,
    (beats, windows, trend): (Option<PathBuf>, Option<PathBuf>, Option<TrendOut>),
    clock: Option<(f64, String)>,
    take: Option<serde_json::Value>,
    json: bool,
) -> Result<(), String> {
    let audio = load(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut a = analyze(&audio, cfg);
    let calibre = train.calibre.as_ref();
    // A calibre's own wheels name the periodic components; with none,
    // only an escape wheel `--escape-teeth` gives does.
    let wheels = train.analysis_wheels(a.summary.bph);
    calibres_cmd::rename(&mut a.summary.timing_periods, &wheels);
    calibres_cmd::rename(&mut a.summary.amplitude_periods, &wheels);
    // The clock is core's pick for a take with no clock log
    // (`take::clock_from`): the recording's USB lines when it has them,
    // else a stored or given correction, said when the two disagree (#635).
    if clock.is_some() {
        a.summary.clock_known();
    }
    let usb = timegrapher_core::analyze_doc::usb_clock(&a.summary);
    let ppm = |c: &Option<(f64, String)>| c.as_ref().map(|(p, _)| *p);
    use timegrapher_core::take::{clock as take_clock, clock_from, ClockFrom};
    let fit = take_clock(None, 0, 0, ppm(&usb), ppm(&clock), a.summary.duration_s)?;
    if let Some(d) = fit.as_ref().and_then(|f| f.sources_disagree()) {
        timegrapher_core::measure::add(&mut a.summary.caveats, d.into());
    }
    let clock = match clock_from(false, ppm(&usb), ppm(&clock)) {
        Some(ClockFrom::Usb) => usb,
        Some(_) => clock,
        None => None,
    };
    if let Some(p) = beats {
        write_beats(&p, &a).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if let Some(p) = windows {
        let ppm = clock.as_ref().map(|(ppm, _)| *ppm);
        write_windows(&p, &a, ppm).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if let Some(t) = trend {
        write_trend(file, cfg, &t)?;
    }
    if json {
        use timegrapher_core::analyze_doc;
        // The text says it on its Set rate line; the JSON leaves it to stderr,
        // as `record` does (Max on #2321).
        if let Some(why) = timegrapher_core::set_rate::set_aside_why(calibre)
            .filter(|_| a.summary.bph_set.is_none())
        {
            eprintln!(
                "note: {why}, {}",
                timegrapher_core::set_rate::read_at_text(None, None)
            );
        }
        let settings = analyze_doc::settings(cfg, calibre.map(|c| c.name.as_str()));
        let mut body = analyze_doc::body(
            &a.summary,
            clock.as_ref().map(|(ppm, from)| (*ppm, from.as_str())),
        )?;
        // The file is a take's: what `session` reads of it, beside the
        // whole file read alone.
        if let Some(t) = take {
            body["take"] = t;
        }
        output::print(
            "analyze",
            output::input(&[file.to_path_buf()], settings),
            &body,
        )?;
    } else {
        // The calibre's own figures: a flag, then a take's session file,
        // comes before them (#1573), and the lines below give what was used.
        if let Some(c) = calibre {
            let figures: Vec<String> = [
                c.bph.map(|b| format!("{b} bph")),
                c.lift_angle_deg.map(|l| format!("lift {l}°")),
            ]
            .into_iter()
            .flatten()
            .collect();
            println!(
                "Calibre      {}: {}, unless a flag or the take's session file says otherwise",
                c.name,
                if figures.is_empty() {
                    "no beat rate or lift angle".into()
                } else {
                    figures.join(", ")
                }
            );
        }
        if let Some(said) = cfg.usb_whine.said() {
            println!("Filter       {said}");
        }
        // A listed file leads with what `session` reads of it, as the MCP
        // lead does (#695, #826); the whole file read alone follows.
        if let Some(t) = &take {
            print_take(t);
        }
        if take.as_ref().is_some_and(|t| t["readings"].is_array()) {
            println!("{WHOLE_FILE}");
        }
        print_summary(&a, clock.as_ref(), calibre);
    }
    Ok(())
}

/// The line between a listed file's take readings and the whole file's.
/// The Calibre and Beat rate lines say what it is read at: a flag may have
/// replaced the take's own (#3475).
const WHOLE_FILE: &str = "Whole file   read alone, with no settling:";

/// What `session` reads of a take's file ([`session_cmd::take_of`]), one
/// line for each entry naming it ([`take_lines`]).
fn print_take(t: &serde_json::Value) {
    if let Some(error) = t["error"].as_str() {
        eprintln!(
            "note: {} could not be read for this file's take: {error}",
            t["session_file"].as_str().unwrap_or("")
        );
        return;
    }
    for line in take_lines(t) {
        println!("{line}");
    }
}

/// The take block's lines: who lists the file, then each entry's rate,
/// amplitude and beat error with their ± (core's `pm_text`), as the MCP
/// lead gives them, and each entry left out. A position of a run the stand
/// turned the watch in names the run, not the stretch from its first visit
/// to its last, which holds other positions, and the run's note follows.
fn take_lines(t: &serde_json::Value) -> Vec<String> {
    let mut lines = vec![format!(
        "Take         {} lists this file; `timegrapher session` reads it:",
        t["session_file"].as_str().unwrap_or("")
    )];
    use timegrapher_core::complication;
    for r in t["readings"].as_array().into_iter().flatten() {
        let m = &r["measurement"];
        let at = |k: &str| m[k].as_f64().map_or("-".into(), |x| fixed_text(x, 0));
        let said = timegrapher_core::reading_text::measurement(m);
        let over = match r["run"]["text"].as_str() {
            Some(run) => run.to_string(),
            None => format!("from {} to {} s", at("start_s"), at("end_s")),
        };
        let position = complication::named(
            position_label(&r["position"]),
            complication::Stretch::from_saved(r["complication"].as_str()),
        );
        lines.push(format!("             {position} {over}: {said}"));
    }
    for l in t["left_out"].as_array().into_iter().flatten() {
        lines.push(format!(
            "             {} is left out: {}",
            position_label(&l["position"]),
            l["why"].as_str().unwrap_or("")
        ));
    }
    let of_a_run = (t["readings"].as_array().into_iter().flatten())
        .filter(|r| r["run"].is_object())
        .count();
    if let Some(note) = timegrapher_core::take::run_note_over(of_a_run) {
        lines.push(format!("             {note}"));
    }
    lines
}

/// A position as core names it ("Crown Up (CU, 3H)"); a code core does
/// not know stays as given.
fn position_label(p: &serde_json::Value) -> String {
    let p = p.as_str().unwrap_or("-");
    timegrapher_core::reading_text::position_name(p)
}

/// The clock correction applied to a rate read on the sound card.
pub fn clock_json(ppm: f64, from: &str, card_rate: Option<f64>) -> serde_json::Value {
    timegrapher_core::clockstore::correction_json(ppm, from, card_rate)
}

#[cfg(feature = "live")]
fn run_devices(json: bool) -> Result<(), String> {
    use timegrapher_core::capture::{kept_id, kept_mic_sure};
    let devs = timegrapher_core::capture::list_formats()?;
    if json {
        // Each input with the id a station keeps it by (#3220) and
        // whether that id surely names it.
        let rows: Vec<serde_json::Value> = devs
            .iter()
            .map(|d| {
                let mut row = serde_json::to_value(d).unwrap_or_default();
                let key = kept_id(&d.id);
                row["sure"] = kept_mic_sure(&devs, &key, &[]).into();
                row["kept_id"] = key.into();
                row
            })
            .collect();
        return output::print(
            "devices",
            serde_json::json!({ "host": timegrapher_core::capture::host() }),
            &serde_json::json!({ "devices": rows }),
        );
    }
    if devs.is_empty() {
        println!("No sound inputs found.");
    }
    for d in &devs {
        println!(
            "{}{}",
            d.name,
            if d.is_default { "  (default)" } else { "" }
        );
        println!("    id {}", d.id);
        let key = kept_id(&d.id);
        if key != d.id {
            println!("    kept as {key}");
        } else if !kept_mic_sure(&devs, &key, &[]) {
            println!("    kept by a name another input may take");
        }
        for c in &d.supported {
            let rate = if c.min_sample_rate == c.max_sample_rate {
                format!("{} Hz", c.min_sample_rate)
            } else {
                format!("{}-{} Hz", c.min_sample_rate, c.max_sample_rate)
            };
            let ch = if c.min_channels == c.max_channels {
                c.min_channels.to_string()
            } else {
                format!("{}-{}", c.min_channels, c.max_channels)
            };
            println!("    {ch} channel(s), {rate}, {}", c.sample_format);
        }
    }
    Ok(())
}

#[cfg(not(feature = "live"))]
fn run_devices(_json: bool) -> Result<(), String> {
    Err("this build has no sound input support; build with --features live".into())
}

/// `devices --agc`, `--agc-off`, `--agc-on`: each USB microphone's
/// automatic gain switch, read and set over USB.
fn run_usb_agc(json: bool, set: Option<bool>) -> Result<(), String> {
    // On Windows the system's own control, input by input.
    #[cfg(windows)]
    {
        let found = timegrapher_core::mixer::endpoint_agc(None, set)?;
        if json {
            return output::print(
                "usb_agc",
                serde_json::json!({ "set": set }),
                &serde_json::json!({ "microphones": found }),
            );
        }
        if found.is_empty() {
            println!("No input with an automatic gain switch found.");
        }
        let state = |v: Option<bool>| match v {
            Some(true) => "on",
            Some(false) => "off",
            None => "not read",
        };
        for f in &found {
            println!("{}", f.name);
            println!("    automatic gain {}", state(f.before));
            if set.is_some() {
                println!("    after the change {}", state(f.after));
            }
            if let Some(e) = &f.error {
                println!("    {e}");
            }
        }
        return Ok(());
    }
    #[allow(unreachable_code)]
    let found = timegrapher_core::mixer::usb_agc(None, set)?;
    if json {
        return output::print(
            "usb_agc",
            serde_json::json!({ "set": set }),
            &serde_json::json!({ "microphones": found }),
        );
    }
    if found.is_empty() {
        println!("No USB microphone with an automatic gain switch found.");
    }
    let state = |v: Option<bool>| match v {
        Some(true) => "on",
        Some(false) => "off",
        None => "not read",
    };
    for f in &found {
        println!(
            "{} ({:04x}:{:04x}), unit {} channel {}",
            f.name, f.vendor_id, f.product_id, f.control.unit, f.control.channel
        );
        println!("    automatic gain {}", state(f.before));
        if set.is_some() {
            println!("    after the change {}", state(f.after));
        }
        if let Some((cur, lo, hi)) = f.volume_db {
            println!(
                "    capture volume {} dB (from {} to {} dB)",
                signed_text(cur, 1),
                signed_text(lo, 1),
                signed_text(hi, 1)
            );
        }
        if let Some(e) = &f.error {
            println!("    {e}");
        }
    }
    Ok(())
}

fn opt(v: Option<f64>, digits: usize) -> String {
    v.map_or("-".into(), |x| fixed_text(x, digits))
}

/// Beat error from the unlock as the headline, with the drop's alongside;
/// from the drop, why (core's reason in the reading's `caveats`: the
/// unlock not found, or its two sides disagreeing, #1788). `drop_ms` is none
/// on a co-axial (`Escapement::drop_beat_error`, #2313): the unlock's
/// alone, or "none" with the reason core gives for it
/// (`DropWhy::coaxial_of`), and a bare "none" where it gives none.
pub fn beat_error_text(
    unlock_ms: Option<f64>,
    drop_ms: Option<f64>,
    caveats: &[timegrapher_core::measure::Caveat],
) -> String {
    use timegrapher_core::measure::DropWhy;
    let be = |v: f64| fixed_text(v.abs(), base_digits::BEAT_ERROR);
    match (unlock_ms, drop_ms) {
        (Some(u), Some(d)) => format!("{} ms (from the unlock; {} ms from the drop)", be(u), be(d)),
        (Some(u), None) => format!("{} ms (from the unlock)", be(u)),
        (None, Some(d)) => format!(
            "{} ms from the drop ({})",
            be(d),
            DropWhy::of(caveats).words()
        ),
        (None, None) => match DropWhy::coaxial_of(caveats) {
            Some(why) => format!("none ({})", why.words()),
            None => "none".into(),
        },
    }
}

/// `analyze`'s text for a recording with no regular beat found, in core's
/// words; None when a watch is heard. `shape` says the same (#2371).
fn no_watch_line(s: &timegrapher_core::analysis::Summary) -> Option<String> {
    (!s.watch_heard)
        .then(|| timegrapher_core::measure::no_watch_said(&s.caveats, s.jitter_us, s.bph_set))
}

/// `analyze`'s line for a recording too short for its beats' regularity
/// to be judged: a whole recording read from its start holds a whole
/// scatter window once it is 10 s long (#1688). None when it is judged.
fn regularity_line(s: &timegrapher_core::analysis::Summary) -> Option<String> {
    use timegrapher_core::measure;
    (!measure::regularity_assessed(s.duration_s, true))
        .then(|| measure::not_assessed_text(s.duration_s))
}

fn print_summary(
    a: &Analysis,
    clock: Option<&(f64, String)>,
    calibre: Option<&timegrapher_core::take::Calibre>,
) {
    use timegrapher_core::measure;
    // Off every standard rate on Auto, the caveat's figures are read at
    // the clock's correction, as the JSON reads them (#2223).
    let read;
    let s = match clock {
        Some((ppm, _)) if measure::off_standard(&a.summary.caveats).is_some() => {
            let mut s = a.summary.clone();
            s.read_off_standard(Some(*ppm));
            read = s;
            &read
        }
        _ => &a.summary,
    };
    println!(
        "Duration     {} s at {} Hz",
        fixed_text(s.duration_s, 1),
        s.sample_rate
    );
    if let Some(line) = no_watch_line(s) {
        println!("{line}");
        return;
    }
    if let Some(line) = regularity_line(s) {
        println!("{line}");
    }
    // While the verdict waits under 10 s, no beats of a watch are counted
    // yet, whatever the peaks: the rate given, else Auto, and why
    // (`measure::beats_not_counted_text`, Hugh 137 on #3008, #2949).
    let rate_shown = s
        .rate()
        .filter(|_| measure::off_standard(&s.caveats).is_none());
    if !s.heard_as_watch() {
        let rate = rate_shown.map_or_else(|| "Auto".to_string(), |b| format!("{b} bph"));
        println!("Beat rate    {rate}, {}", measure::beats_not_counted_text());
    // Off every standard rate, no standard rate is named (Hugh on #2316).
    } else if measure::off_standard(&s.caveats).is_some() {
        println!("Beat rate    Auto, {} beats found", s.beats_found);
    } else if s.rate().is_none() {
        // Only guessed: no rate was heard, and the peaks are no watch's
        // beats (#2548, Norm on #2378).
        let (found, _) = measure::watch_beats(false, s.beats_found, s.bph, s.bph_set);
        println!("Beat rate    Auto, {found} beats found");
    } else {
        println!(
            "Beat rate    {} bph, {} beats found ({}% of those expected)",
            s.bph,
            s.beats_found,
            fixed_text(s.beats_found_fraction * 100.0, 1)
        );
    }
    // The caveat's own sentence, one text (Norm on #2326, #2338).
    if let Some(said) = s
        .bph_heard
        .and_then(|heard| measure::Caveat::SetRateDisagrees { heard }.long(None))
    {
        println!("Set rate     {said}");
    }
    if let Some(why) =
        timegrapher_core::set_rate::set_aside_why(calibre).filter(|_| s.bph_set.is_none())
    {
        println!(
            "Set rate     {why}, {}",
            timegrapher_core::set_rate::read_at_text(None, None)
        );
    }
    print_rate(s, clock);
    println!(
        "Jitter       {} us per beat (within 10 s windows)",
        opt(s.jitter_us, 0)
    );
    if s.gives_rate() {
        println!(
            "{}",
            rate_spread_line(s.rate_p05, s.rate_p95, clock.map(|c| c.0))
        );
    }
    // Tick and Tock have no ± of their own; they are at the amplitude's
    // place, as the figure beside them (#1470).
    let side = |x: Option<f64>| {
        x.map_or("-".into(), |x| {
            figure(x, s.amplitude_se_deg, base_digits::AMPLITUDE, false)
        })
    };
    println!(
        "Amplitude    {} deg (Tick {}, Tock {}; lift angle {} deg)",
        s.amplitude_deg.map_or("-".into(), |a| figure_with_pm(
            a,
            s.amplitude_se_deg,
            base_digits::AMPLITUDE,
            false
        )),
        side(s.amplitude_even_deg),
        side(s.amplitude_odd_deg),
        s.lift_deg
    );
    print_conditions(s, calibre);
    print_shape_and_periods(s);
}

/// The rate's spread over the 10 s windows, `p05` and `p95` on the card's
/// clock, put on the clock the rate above it is on: corrected at `ppm`
/// as the rate is, with the card's clock beside, so the spread brackets
/// the rate it sits under (#2089).
fn rate_spread_line(p05: Option<f64>, p95: Option<f64>, ppm: Option<f64>) -> String {
    let of = format!(
        "Rate spread  {} to {} s/d (5th-95th percentile of 10 s windows)",
        opt(p05, 1),
        opt(p95, 1)
    );
    match ppm {
        Some(ppm) => {
            let fix =
                |x: Option<f64>| x.map(|x| timegrapher_core::clockstore::correct_rate(x, ppm));
            format!(
                "Rate spread  {} to {} s/d (5th-95th percentile of 10 s windows), corrected for the sound card's clock; {} to {} s/d on the card's clock",
                opt(fix(p05), 1),
                opt(fix(p95), 1),
                opt(p05, 1),
                opt(p95, 1)
            )
        }
        None => of,
    }
}

/// The rate, corrected for the card's clock where it can be, and the beat
/// error, each with its ± at the figure's place (core's `figure_with_pm`,
/// #1470). The rate on the card's clock and the beat error from the drop
/// take the same place as the figure beside them.
fn print_rate(s: &timegrapher_core::analysis::Summary, clock: Option<&(f64, String)>) {
    let c = s.confidence.as_ref();
    // On Auto off every standard rate, or read from too few of its
    // windows, no rate in s/d (#2223, #4525).
    let none = timegrapher_core::measure::no_rate(&s.caveats);
    if let Some(f) = &s.overall {
        let rate_se = c.and_then(|c| c.rate.se);
        match clock {
            _ if none.is_some() => {
                println!("Rate         {}", none.and_then(|c| c.long(None)).unwrap_or_default());
            }
            Some((ppm, from)) => println!(
                "Rate         {} s/d, corrected for the sound card's clock ({} ppm {}, {from}); {} s/d on the card's clock",
                figure_with_pm(
                    timegrapher_core::clockstore::correct_rate(f.rate_s_per_day, *ppm),
                    rate_se,
                    base_digits::RATE,
                    true
                ),
                fixed_text(ppm.abs(), base_digits::CLOCK),
                if *ppm >= 0.0 { "fast" } else { "slow" },
                figure(f.rate_s_per_day, rate_se, base_digits::RATE, true)
            ),
            None => println!(
                "Rate         {} s/d",
                figure_with_pm(f.rate_s_per_day, rate_se, base_digits::RATE, true)
            ),
        }
        // The ± is the unlock figure's.
        let be_se = c
            .and_then(|c| c.beat_error.se)
            .filter(|e| e.is_finite() && *e > 0.0);
        let drop = s.escapement.drop_beat_error(f.beat_error_ms);
        match (s.beat_error_unlock_ms, be_se) {
            (Some(u), Some(_)) => println!(
                "Beat error   {} ms (from the unlock{})",
                figure_with_pm(u.abs(), be_se, base_digits::BEAT_ERROR, false),
                drop.map_or(String::new(), |d| format!(
                    "; {} ms from the drop",
                    figure(d.abs(), be_se, base_digits::BEAT_ERROR, false)
                ))
            ),
            _ => println!(
                "Beat error   {}",
                beat_error_text(s.beat_error_unlock_ms, drop, &s.caveats)
            ),
        }
    } else if s.awaiting {
        println!(
            "Rate         {}",
            timegrapher_core::session::no_readings_yet()
        );
    } else {
        println!("Rate         not enough clean beats to fit");
    }
}

/// The conditions the figures were read under, and clipping.
fn print_conditions(
    s: &timegrapher_core::analysis::Summary,
    calibre: Option<&timegrapher_core::take::Calibre>,
) {
    use timegrapher_core::measure::{no_rate, Caveat};
    let conditions: Vec<String> = s
        .caveats
        .iter()
        .filter(|c| Some(**c) != no_rate(&s.caveats)) // said in the rate's place
        .filter_map(|c| match c {
            // Said on their own lines.
            Caveat::NoWatch { .. }
            | Caveat::SetRateDisagrees { .. }
            | Caveat::Clipped { .. }
            | Caveat::BeatsMissing { .. } => None,
            // While the verdict waits, the regularity line says it, from
            // the same constant (Hugh 137 on #3008).
            Caveat::ShortSpan { .. } if !s.heard_as_watch() => None,
            Caveat::LiftUnknown => c.short(s.lift_deg, s.beats_found).map(|w| {
                match timegrapher_core::take::lift_default_why(calibre) {
                    Some(why) => format!("{w}; {why}"),
                    None => w,
                }
            }),
            // With its times, and how to read it.
            Caveat::OtherRateHeard { .. } => c.long(None),
            _ => c.short(s.lift_deg, s.beats_found),
        })
        .collect();
    for (i, line) in conditions.iter().enumerate() {
        println!("{:<13}{line}", if i == 0 { "Conditions" } else { "" });
    }
    let c = &s.clipping;
    if c.samples > 0 {
        println!(
            "Clipping     on {}% of beats ({} of {}, {} samples), peak {} dBFS",
            fixed_text(c.beat_fraction * 100.0, 1),
            c.beats,
            s.beats_found,
            c.samples,
            fixed_text(c.peak_dbfs, 1)
        );
    }
}

/// The beat's shape on each side, and the strongest periodic components.
fn print_shape_and_periods(s: &timegrapher_core::analysis::Summary) {
    if let Some(m) = &s.shape {
        let pct = |v: Option<f64>| {
            v.map_or("-".to_string(), |v| {
                format!("{}%", fixed_text(v * 100.0, 0))
            })
        };
        for (i, (side, d)) in [("Tick", &m.even), ("Tock", &m.odd)].iter().enumerate() {
            println!(
                "{:<13}{side}: sound 1 in {}, sound 2 in {} of {} windows; 1-2 {} ms, 1-3 {} ms, level 1/3 {}, tail {}",
                if i == 0 { "Shape" } else { "" },
                pct(d.share_with_sound_1),
                pct(d.share_with_sound_2),
                d.windows_measured,
                opt(d.i12_ms, 2),
                opt(d.i13_ms, 2),
                opt(d.ratio13, 2),
                opt(d.tail_ratio, 2),
            );
        }
        if let (Some(a), Some(b)) = (m.beat_error_first_quarter_ms, m.beat_error_last_quarter_ms) {
            println!(
                "{:<13}beat error from the unlock {} ms in the first quarter, {} ms in the last ({} window{} each)",
                "",
                signed_text(a, base_digits::BEAT_ERROR),
                signed_text(b, base_digits::BEAT_ERROR),
                m.beat_error_quarter_windows,
                timegrapher_core::measure::plural(m.beat_error_quarter_windows)
            );
        }
    }
    for (title, list) in [
        ("timing", &s.timing_periods),
        ("amplitude", &s.amplitude_periods),
    ] {
        if list.is_empty() {
            continue;
        }
        println!("Periodic components in {title}:");
        for c in list.iter().take(3) {
            println!(
                "  {:>8} s  explains {:>4}% of variance  {}",
                fixed_text(c.period_s, 1),
                fixed_text(c.power * 100.0, 0),
                c.wheel
                    .as_deref()
                    .map(|w| format!("({w}?)"))
                    .unwrap_or_default()
            );
        }
    }
}

fn write_beats(p: &Path, a: &Analysis) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(p)?);
    writeln!(w, "index,time_s,quality,residual_us")?;
    for (b, r) in a.beats.iter().zip(&a.residuals) {
        writeln!(
            w,
            "{},{:.6},{:.3},{:.1}",
            b.index,
            b.time,
            b.quality,
            r * 1e6
        )?;
    }
    w.flush()
}

/// Where `analyze --trend` writes, and how it reads the take.
struct TrendOut {
    path: PathBuf,
    average_s: f64,
    /// The correction the reader gives, as for the whole file.
    card_ppm: Option<f64>,
    device: Option<String>,
}

/// The readings over time as the app's charts read them: the file opened
/// whole as its take's context (core's `TakeContext` on `take::whole_entry`:
/// its beats, clock, breaks, the masks of the session file's entries
/// naming it and each entry's window),
/// cut where the app cuts a take's readings (its breaks, moves and
/// settling ends, `take::reading_cuts`), on the take's clock where it
/// corrects, then core's trend, each reading averaged over `average_s`
/// (`LiveAnalyzer::trend`), over every beat of the file (the app keeps
/// the latest `RUN_BEATS_KEPT`). A reading with no figures (not a whole
/// averaging time) is a row of blanks. `clock_ppm` is the clock fit's
/// steady ppm, blank where the rates are on the sound card's clock; a
/// fit that drifts corrects each reading by its ppm over that reading.
fn write_trend(file: &Path, cfg: &AnalysisConfig, t: &TrendOut) -> Result<(), String> {
    use timegrapher_core::take;
    use timegrapher_core::take_context::{Masks, TakeContext};
    let p = &t.path;
    let average_s = t.average_s;
    // A session file that can't be read leaves the file read alone, as
    // the whole file's own reading is; `take` says why.
    let listing = session_cmd::listing_of(file).ok().flatten();
    let (base, mut m, entry) = take::whole_entry(file, listing.as_ref().map(|(m, _)| m))?;
    // A file no session file lists is a take of one entry naming it.
    if m.recordings.is_empty() {
        m.recordings.push(entry);
    }
    let settings = take::EntrySettings {
        stream: StreamConfig {
            analysis: cfg.clone(),
            ..Default::default()
        },
        card_clock: false,
        settle_s: None,
    };
    let (ctx, log) = TakeContext::open(
        &base,
        &m,
        settings,
        Masks::Cut,
        take::usb,
        |first| take::correction_for(&m, first, t.card_ppm, t.device.as_deref()),
        |_, _| {},
    )?;
    let (stretches, settles) = ctx.positions(&m);
    let changes: Vec<f64> = stretches.iter().map(|s| s.0).collect();
    // Every beat of the file, however long, not only the day a live
    // listen keeps, on core's one set-up of a take's readings, as
    // `series` reads its heard flags.
    let cuts = timegrapher_core::heard_read::Cuts {
        breaks: &ctx.breaks,
        changes: &changes,
        settles: &settles,
        masked: &ctx.masked,
    };
    let trend =
        timegrapher_core::heard_read::trend_of(&log, cfg, cuts, ctx.clock.as_ref(), average_s);
    let clock = ctx.clock.as_ref().filter(|c| c.corrects());
    // The rates' clock: the correction's ppm, blank on the card's.
    let clock_ppm = clock.map_or(String::new(), |c| format!("{:.3}", c.ppm));
    let write = || -> std::io::Result<()> {
        let mut w = BufWriter::new(File::create(p)?);
        writeln!(
            w,
            "t_s,average_s,rate_s_per_day,amplitude_deg,amplitude_even_deg,amplitude_odd_deg,beat_error_unlock_ms,beat_error_ms,heard,clock_ppm"
        )?;
        let v = |x: Option<f64>, d: usize| x.map_or(String::new(), |x| format!("{x:.d$}"));
        for r in &trend {
            writeln!(
                w,
                "{:.2},{average_s},{},{},{},{},{},{},{},{clock_ppm}",
                r.t,
                v(r.rate_s_per_day, 3),
                v(r.amplitude_deg, 2),
                v(r.amplitude_even_deg, 2),
                v(r.amplitude_odd_deg, 2),
                v(r.beat_error_unlock_ms, 4),
                v(r.beat_error_ms, 4),
                r.heard
            )?;
        }
        w.flush()
    };
    write().map_err(|e| format!("{}: {e}", p.display()))
}

/// The windows CSV. Each rate is on the clock the headline rate is on:
/// corrected at `ppm` where the take's clock is known, as `--trend` and
/// the text's rate spread are, and `clock_ppm` says which (blank on the
/// sound card's clock, #2186).
fn write_windows(p: &Path, a: &Analysis, ppm: Option<f64>) -> std::io::Result<()> {
    // Where each side's unlock and drop sat, ms from the beat time, are
    // written by `be_ms`: the sign matters here, so not run through `opt`.
    let mut w = BufWriter::new(File::create(p)?);
    writeln!(
        w,
        "kind,start_s,end_s,rate_s_per_day,beat_error_ms,beat_error_unlock_ms,amplitude_even_deg,amplitude_odd_deg,unlock_even_ms,unlock_odd_ms,drop_even_ms,drop_odd_ms,clock_ppm"
    )?;
    let clock_ppm = ppm.map_or(String::new(), |ppm| format!("{ppm:.3}"));
    let on_clock = |rate: f64| {
        ppm.map_or(rate, |ppm| {
            timegrapher_core::clockstore::correct_rate(rate, ppm)
        })
    };
    // Each kind's figures only where the reading gives them, as its
    // headline does (core's verdict, #2404, #2355): no rate off every
    // standard rate on Auto, and no row at all
    // where no watch is heard.
    use timegrapher_core::steadiness::SeriesKind;
    let given = |kind: SeriesKind| !a.withholds(kind);
    let (rate, amp, be) = (
        given(SeriesKind::Rate),
        given(SeriesKind::Amplitude),
        given(SeriesKind::BeatError),
    );
    // The drop's beat error, none on a co-axial (#2313).
    let drop = |v: Option<f64>| {
        a.summary
            .escapement
            .drop_beat_error(v.filter(|_| be))
            .map_or(String::new(), |v| format!("{v:.3}"))
    };
    let be_ms =
        |v: Option<f64>, f: &dyn Fn(f64) -> String| v.filter(|_| be).map_or(String::new(), f);
    for r in a.rate_windows.iter().filter(|_| rate || be) {
        let rate_s_per_day = rate.then(|| on_clock(r.fit.rate_s_per_day));
        writeln!(
            w,
            "rate,{:.2},{:.2},{},{},,,,,,,,{clock_ppm}",
            r.start_s,
            r.end_s,
            rate_s_per_day.map_or(String::new(), |v| format!("{v:.2}")),
            drop(r.fit.beat_error_ms)
        )?;
    }
    let deg = |v: Option<f64>| opt(v.filter(|_| amp), 1).replace('-', "");
    for m in a.amplitude_windows.iter().filter(|_| amp || be) {
        writeln!(
            w,
            "amplitude,{:.2},{:.2},,{},{},{},{},{},{},{},{},{clock_ppm}",
            m.start_s,
            m.end_s,
            drop(m.beat_error_ms),
            be_ms(m.beat_error_unlock_ms, &|v| format!("{v:.3}")),
            deg(m.even_deg),
            deg(m.odd_deg),
            be_ms(m.even_unlock_ms, &|v| format!("{v:.4}")),
            be_ms(m.odd_unlock_ms, &|v| format!("{v:.4}")),
            be_ms(m.even_drop_ms, &|v| format!("{v:.4}")),
            be_ms(m.odd_drop_ms, &|v| format!("{v:.4}"))
        )?;
    }
    w.flush()
}

#[cfg(test)]
mod take_lines_tests {
    use super::*;

    #[test]
    fn take_lines_use_the_shared_reading_words() {
        let cases: serde_json::Value = serde_json::from_str(include_str!(
            "../../timegrapher-core/tests/fixtures/reading_text.json"
        ))
        .unwrap();
        for c in cases.as_array().unwrap() {
            let lines = take_lines(&serde_json::json!({"readings": [c]}));
            let expected = format!(
                "             {} from - to - s: {}",
                c["position_text"].as_str().unwrap(),
                c["text"].as_str().unwrap()
            );
            assert_eq!(lines[1], expected);
        }
    }

    /// A take entry with no regular beat says so, with no figures, and
    /// one left out says why (#826).
    #[test]
    fn take_lines_say_no_regular_beat_and_left_out() {
        let t = serde_json::json!({
            "session_file": "session.toml",
            "readings": [{
                "position": "DU",
                "measurement": { "watch_heard": false, "start_s": 10.0, "end_s": 30.0 }
            }],
            "left_out": [{ "position": "CD", "why": "nothing to read" }]
        });
        let lines = take_lines(&t);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].starts_with("Take         session.toml lists this file"));
        assert!(
            lines[1].ends_with("from 10 to 30 s: no regular beat found"),
            "{}",
            lines[1]
        );
        assert!(lines[1].contains("Dial Up (DU"), "{}", lines[1]);
        assert!(
            lines[2].contains("is left out: nothing to read"),
            "{}",
            lines[2]
        );
    }

    /// A position of a run the stand turned the watch in names the run: the
    /// stretch from its first visit to its last holds other positions. The
    /// run's note follows, once (Max 102 on #3592), and not for a run read
    /// in one position (Vernon 415 on #3627).
    #[test]
    fn take_lines_of_a_cycled_run_name_the_run() {
        let read = |position: &str| {
            serde_json::json!({
                "position": position,
                "run": { "text": "over a 2 min run from full wind" },
                "measurement": { "watch_heard": false, "start_s": 5.0, "end_s": 79.0 }
            })
        };
        let one = take_lines(&serde_json::json!({ "readings": [read("DU")] }));
        let lines = take_lines(&serde_json::json!({ "readings": [read("DU"), read("DD")] }));
        assert_eq!(one[1..], lines[1..2]);
        assert_eq!(
            lines[1..],
            [
                "             Dial Up (DU) over a 2 min run from full wind: no regular beat found",
                "             Dial Down (DD) over a 2 min run from full wind: no regular beat found",
                "             The positions were read at different stages of the run, so the \
                 differences between them can include some of the watch running down.",
            ]
        );
    }
}

#[cfg(test)]
mod numeric_input_tests {
    use super::*;

    fn args(command: &str) -> Vec<String> {
        let mut args = vec!["timegrapher".into(), command.into()];
        match command {
            "doctor" => {}
            "record" => args.extend(["unused-folder", "--position", "DU"].map(String::from)),
            _ => args.push("unused.wav".into()),
        }
        args
    }

    #[test]
    fn numeric_inputs_reject_invalid_explicit_scalars_before_dispatch() {
        for command in [
            "analyze", "shape", "profile", "long", "series", "doctor", "record", "session",
            "synth", "report",
        ] {
            let mut argv = args(command);
            argv.push("--bph=0".into());
            assert!(Cli::try_parse_from(argv).is_err(), "{command}: zero BPH");
        }
        for command in [
            "analyze", "shape", "profile", "long", "series", "record", "session", "report",
        ] {
            for value in ["0", "-1", "NaN", "inf", "-inf"] {
                let mut argv = args(command);
                argv.push(format!("--lift={value}"));
                assert!(
                    Cli::try_parse_from(argv).is_err(),
                    "{command}: lift {value}"
                );
            }
        }
        for command in ["analyze", "long", "series"] {
            let mut argv = args(command);
            argv.push("--escape-teeth=0".into());
            assert!(Cli::try_parse_from(argv).is_err(), "{command}: zero teeth");
        }
        for value in ["NaN", "inf", "-inf", "1000000", "1000001"] {
            for command in ["analyze", "long"] {
                let mut argv = args(command);
                argv.push(format!("--card-ppm={value}"));
                assert!(Cli::try_parse_from(argv).is_err(), "{command}: ppm {value}");
            }
            assert!(
                Cli::try_parse_from(["timegrapher", "clock", "set", "unused-device", value])
                    .is_err()
            );
        }
    }

    #[test]
    fn numeric_inputs_preserve_defaults_valid_extremes_and_report_analysis_settings() {
        let parsed = Cli::try_parse_from(args("analyze")).unwrap();
        assert!(matches!(
            parsed.command,
            Command::Analyze {
                bph: None,
                lift: None,
                escape_teeth: None,
                card_ppm: None,
                ..
            }
        ));
        let parsed = Cli::try_parse_from(args("shape")).unwrap();
        assert!(matches!(parsed.command, Command::Shape { lift: None, .. }));
        for ppm in ["0", "-12.5", "-999999.9999999999", "12.5"] {
            assert!(Cli::try_parse_from([
                "timegrapher",
                "analyze",
                "unused.wav",
                "--bph=12000",
                "--lift=52",
                "--escape-teeth=1",
                &format!("--card-ppm={ppm}")
            ])
            .is_ok());
        }
        assert!(Cli::try_parse_from([
            "timegrapher",
            "analyze",
            "unused.wav",
            "--bph=72000",
            "--lift=90",
            "--escape-teeth=4294967295"
        ])
        .is_ok());
        // Report settings are forwarded to analysis subprocesses, even with --no-audio.
        assert!(Cli::try_parse_from([
            "timegrapher",
            "report",
            "--bph=28800",
            "--lift=52",
            "--no-audio"
        ])
        .is_ok());
    }
}

#[cfg(test)]
mod beat_error_wording {
    use super::*;
    use timegrapher_core::measure::{Caveat, DropWhy};

    #[test]
    fn a_beat_error_from_the_drop_says_why() {
        let inconsistent = [Caveat::BeatErrorFromDrop {
            why: DropWhy::UnlockInconsistent,
        }];
        let why = DropWhy::of(&inconsistent);
        assert_eq!(why, DropWhy::UnlockInconsistent);
        let text = beat_error_text(None, Some(0.45), &inconsistent);
        assert!(text.contains(DropWhy::UnlockInconsistent.words()), "{text}");
        assert!(!text.contains(DropWhy::UnlockNotFound.words()), "{text}");
        let text = beat_error_text(None, Some(0.45), &[Caveat::FROM_DROP]);
        assert!(text.contains(DropWhy::UnlockNotFound.words()), "{text}");
    }

    #[test]
    fn a_co_axial_beat_error_gives_no_drop() {
        let text = beat_error_text(Some(0.62), None, &[]);
        assert_eq!(text, "0.62 ms (from the unlock)");
        assert_eq!(beat_error_text(None, None, &[]), "none");
    }

    /// A co-axial with no beat error says why, in core's words: the
    /// unlock not found, or found with its signs disagreeing (Hugh's
    /// option (a) on #2317).
    #[test]
    fn a_co_axial_with_no_beat_error_says_why() {
        for why in [DropWhy::UnlockNotFound, DropWhy::UnlockInconsistent] {
            let caveats = [Caveat::CoaxialBeatError { why: Some(why) }];
            let text = beat_error_text(None, None, &caveats);
            assert_eq!(text, format!("none ({})", why.words()));
        }
        let heard = [Caveat::CoaxialBeatError { why: None }];
        assert_eq!(
            beat_error_text(Some(0.62), None, &heard),
            "0.62 ms (from the unlock)"
        );
        assert_eq!(beat_error_text(None, None, &heard), "none");
    }
}

#[cfg(test)]
mod acquisition_defaults {
    use super::*;

    #[test]
    fn public_acquisition_defaults_remain_unchanged() {
        let doctor = Cli::try_parse_from(["timegrapher", "doctor"]).unwrap();
        assert!(matches!(
            doctor.command,
            Command::Doctor { seconds, .. } if seconds == timegrapher_core::measure::SHORT_SPAN_S
        ));
        let record = Cli::try_parse_from([
            "timegrapher",
            "record",
            "unused-test-folder",
            "--position",
            "DU",
        ])
        .unwrap();
        assert!(matches!(
            record.command,
            Command::Record { seconds: 120.0, .. }
        ));
        let clock = Cli::try_parse_from(["timegrapher", "clock", "measure"]).unwrap();
        assert!(matches!(
            clock.command,
            Command::Clock {
                action: ClockAction::Measure { minutes: 20.0, .. },
                ..
            }
        ));
    }
}

#[cfg(test)]
mod report_clock_context {
    use super::*;

    #[test]
    fn explicit_zero_correction_keeps_precedence_and_document_shape() {
        // The explicit reader path must not consult a device or user's store.
        let (ppm, from) = clock_cmd::correction(
            std::path::Path::new("nonexistent-report-excerpt.flac"),
            Some("nonexistent-input"),
            Some(0.0),
        )
        .unwrap()
        .unwrap();
        assert_eq!(ppm, 0.0);
        assert_eq!(from, "given with --card-ppm");
        let doc = clock_json(ppm, &from, Some(12.0));
        assert_eq!(doc["ppm"], 0.0);
        assert_eq!(doc["from"], from);
        assert_eq!(doc["rate_error_s_per_day"], 0.0);
        assert!((doc["rate_s_per_day"].as_f64().unwrap() - 12.0).abs() < 1e-9);
        assert_eq!(
            clock_json(ppm, &from, None)["rate_s_per_day"],
            serde_json::Value::Null
        );
    }
}

#[cfg(test)]
mod rate_spread_tests {
    use super::*;

    /// The spread is on the rate's clock, said so, with the card's clock
    /// beside it; with no correction it stays as read (#2089).
    #[test]
    fn the_spread_is_on_the_rate_s_clock() {
        let ppm = -19.3;
        let fix = |x: f64| timegrapher_core::clockstore::correct_rate(x, ppm);
        assert_eq!(
            rate_spread_line(Some(7.2), Some(14.7), Some(ppm)),
            format!(
                "Rate spread  {} to {} s/d (5th-95th percentile of 10 s windows), corrected for the sound card's clock; 7.2 to 14.7 s/d on the card's clock",
                opt(Some(fix(7.2)), 1),
                opt(Some(fix(14.7)), 1)
            )
        );
        assert_eq!(
            rate_spread_line(Some(-3.0), Some(4.3), None),
            "Rate spread  -3.0 to 4.3 s/d (5th-95th percentile of 10 s windows)"
        );
    }
}

#[cfg(test)]
mod position_names_tests {
    use super::*;
    use timegrapher_core::position_names::PositionNames;

    /// `session --position-names` takes the four choices, crown when not
    /// given, and refuses any other naming them all (#1994).
    #[test]
    fn session_takes_the_four_names_and_refuses_another() {
        let names = |extra: &[&str]| {
            let argv = [&["timegrapher", "session", "take"][..], extra].concat();
            match Cli::try_parse_from(argv).map(|c| c.command) {
                Ok(Command::Session { position_names, .. }) => Ok(position_names),
                Ok(_) => panic!("not session"),
                Err(e) => Err(e.to_string()),
            }
        };
        assert_eq!(names(&[]), Ok(PositionNames::Crown));
        for n in PositionNames::ALL {
            assert_eq!(names(&["--position-names", n.flag()]), Ok(n));
        }
        let refused = names(&["--position-names", "witschi"]).unwrap_err();
        assert!(
            refused.contains("crown, hour-up, hour-down, pendant"),
            "{refused}"
        );
    }
}
