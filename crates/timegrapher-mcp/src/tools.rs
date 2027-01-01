//! The tools: each one runs a `timegrapher` command with `--json` and
//! hands back its document unchanged (docs/reference/agent-interface.md is the
//! contract). A tool is a table of parameters, each mapped to the
//! command's argument, so the schema the agent sees and the command line
//! built from its call cannot drift apart.

use serde_json::{json, Map, Value};
use timegrapher_core::session::Position;

/// How one parameter reaches the command line.
#[derive(Clone, Copy)]
pub enum Arg {
    /// A path (or several, for an array), in order, before the options.
    Positional,
    /// `--flag VALUE`.
    Flag(&'static str),
    /// Read by the server itself; never on the command line.
    Server,
}

#[derive(Clone, Copy)]
pub enum Kind {
    /// One of core's position names, `Position::names` (#1492).
    Position,
    Path,
    Paths,
    /// Positive BPH representable by the CLI's u32.
    BeatRate,
    /// Finite positive lift angle; no empirical upper limit.
    LiftAngle,
    /// One of the app's averaging times, seconds (core `live::AVERAGES`).
    Average,
    Number,
    /// Finite, positive acquisition seconds, checked before child spawn.
    CaptureSeconds,
    Text,
    /// `true` adds the bare flag; `false` or left out adds nothing.
    Switch,
}

pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub arg: Arg,
    pub required: bool,
    pub description: &'static str,
}

pub struct ToolSpec {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    /// The command and any fixed arguments, before the parameters.
    pub command: &'static [&'static str],
    pub params: &'static [Param],
    /// Changes nothing on the computer.
    pub read_only: bool,
    /// Calling it again with the same arguments leaves things as one call
    /// would: false for the tools that add a new take or a new file each time.
    pub idempotent: bool,
    /// The chat app shows the charts view beside the result.
    pub charts: bool,
    /// Flags added when the call leaves them out, as (flag, value); a value
    /// of `~` is the home folder.
    pub defaults: &'static [(&'static str, &'static str)],
}

const fn p(
    name: &'static str,
    kind: Kind,
    arg: Arg,
    required: bool,
    description: &'static str,
) -> Param {
    Param {
        name,
        kind,
        arg,
        required,
        description,
    }
}

const RECORDING: Param = p(
    "recording",
    Kind::Path,
    Arg::Positional,
    true,
    "Full path of the recording (WAV or FLAC) on this computer. Ask the person for it; \
     `~` stands for their home folder.",
);
const RECORDINGS: Param = p(
    "recordings",
    Kind::Paths,
    Arg::Positional,
    true,
    "Full paths of the recording: a take's folder (one holding session.toml), read as \
     saved with its lift angle, beat rate, calibre, masks and clock, or one sound file that \
     session.toml lists, read the same way; or one file, a folder of segments, or several \
     files read as one continuous recording in the order given. Give a take's folder to \
     read the whole take; a file no session.toml lists is read with the default lift angle \
     and settings.",
);
const LIBRARY: Param = p(
    "library",
    Kind::Path,
    Arg::Flag("--library"),
    false,
    "Full path of the watch library's folder: Timegrapher Data in the home folder if left \
     out. A library the person moved elsewhere in the app's Settings is not found by \
     itself: ask them where it is and give that folder.",
);
const BPH: Param = p(
    "bph",
    Kind::BeatRate,
    Arg::Flag("--bph"),
    false,
    "Beat rate in beats per hour, a whole number from 12000 to 72000, e.g. 28800 or an off-standard 17570 (guessed from the sound if left out).",
);
/// For tools that also take a calibre, whose lift angle fills in: the
/// order the command line reads a recording with (`resolve_for`, core
/// `take::stream_settings`): a lift the take was given, then the
/// calibre's (the one given, or the take's own), then the lift the take
/// assumed, then 52 (#2102).
const LIFT_OR_CALIBRE: Param = p(
    "lift_deg",
    Kind::LiftAngle,
    Arg::Flag("--lift"),
    false,
    "Lift angle of the calibre in degrees. Left out: the take's own, where the recording \
     is a take (or one of its sound files) that was given one; else the calibre's (the one \
     given, or the take's own), where the table has its lift angle; else the lift the take \
     assumed; else 52. Amplitude depends on it.",
);
/// The charts over time in the view, averaged as the app's Average Over.
const AVERAGE: Param = p(
    "average_s",
    Kind::Average,
    Arg::Flag("--trend-average"),
    false,
    "Seconds each point of the charts over time is averaged over, as the app's Average \
     Over: 2, 4, 8, 10, 12, 20, 30 or 60 (10 if left out). Changes only the charts.",
);
const CALIBRE: Param = p(
    "calibre",
    Kind::Text,
    Arg::Flag("--calibre"),
    false,
    "The movement, e.g. \"ETA 2824-2\" or \"Rolex 3235\", to name periodic changes after \
     its wheels; its lift angle is used where lift_deg is not given. An unknown name is \
     an error that suggests a wider search, and one several calibres share is an error \
     that lists them; list_calibres has the known ones.",
);

/// For tools that read a watch: the calibre fills in what is not given.
const CALIBRE_READING: Param = p(
    "calibre",
    Kind::Text,
    Arg::Flag("--calibre"),
    false,
    "The movement, e.g. \"ETA 2824-2\" or \"Rolex 3235\": its beat rate and lift angle \
     are used where bph and lift_deg are not given; a calibre's beat rate outside 12000 to \
     72000 bph is set aside and the take is read on Auto, with a note. An unknown name is an error that \
     suggests a wider search, and one several calibres share is an error that lists them; \
     list_calibres has the known ones.",
);
const DEVICE: Param = p(
    "device",
    Kind::Text,
    Arg::Flag("--device"),
    false,
    "Sound input: part of its name or id from list_sound_inputs (the computer's default \
     input if left out).",
);

pub const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        name: "analyze_recording",
        title: "Analyse a Recording",
        description: "Measure one recording of a watch in one position: rate (seconds per \
            day, positive gaining), amplitude (degrees), beat error (ms), how steady the \
            beats are, and whether a regular beat was found. When `watch_heard` is false \
            no regular beat was found, and the readings are null.",
        command: &["analyze"],
        params: &[RECORDING, CALIBRE_READING, BPH, LIFT_OR_CALIBRE, AVERAGE],
        charts: true,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "run_session",
        title: "Read a Multi-Position Test",
        description: "Read a watch measured in several positions (and states of wind) as \
            one Witschi-style report: per-position readings, the characteristic values \
            (mean rate, largest difference, vertical against horizontal). Give a \
            folder holding session.toml, the session.toml itself, or recordings with the \
            position in each file name, one of {positions}. Also writes report.html \
            next to the recordings, with the plain-text Positions Test and Dynamic \
            Poise reports the app saves (positions-report.txt, poise-report.txt), also \
            given whole in `text_reports` (`file`, `text`), and the same tables as the \
            app's Save as CSV… writes them (positions-report.csv, poise-report.csv, \
            power-reserve-report.csv), given in `csv_reports` (`file`, `text`), each figure's standard error in a \
            column of its own. The report may name the vertical positions by the \
            hour at the top, with the crown at 3 o'clock: crown up is 3H, crown down 9H, \
            crown left 6H and crown right 12H. Five or more upright positions, as the \
            app's Dynamic Poise test's eight (the four 45° stops with 3H, 6H, 9H and 12H), \
            also give `poise`: the measured rate wave round the dial, its fastest hour \
            and, where the amplitude allows, the heavy spot, in the app's words. A Power \
            Reserve take's folder (the app's \
            Power Reserve Test) also gives its run in `power_reserve`: how long the watch \
            ran, how the run ended, the stops on the way and its readings by hour or by round. \
            A long take in one position gives its run there too, with \
            `source` \"long_take\": it was not a test, so the wind at its start is not known.",
        command: &["session"],
        params: &[
            p(
                "paths",
                Kind::Paths,
                Arg::Positional,
                true,
                "Full paths: a folder with session.toml, the session.toml, or the \
                 recordings themselves.",
            ),
            CALIBRE_READING,
            BPH,
            p(
                "lift_deg",
                Kind::LiftAngle,
                Arg::Flag("--lift"),
                false,
                "Lift angle in degrees (overrides session.toml; else the calibre's if the \
                 table has it; else 52).",
            ),
            p(
                "settle_s",
                Kind::Number,
                Arg::Flag("--settle"),
                false,
                "Seconds skipped at the start of each recording while the watch settles \
                 (20 if left out). It changes nothing on a take the stand turned through \
                 positions.",
            ),
        ],
        charts: true,
        read_only: false,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "check_steadiness",
        title: "Check Steadiness",
        description: "How the rate, amplitude and beat error move over a long recording \
            (an hour or more). Gives each series' headline (what was detected: a cycle, \
            two levels, level changes, a trend, or none), the same in a few words as \
            `summary`, and its statistics: \
            autocorrelation, Allan deviation, the period and its size, the wheel whose \
            turn matches a cycle, level changes and an amplitude spectrum, and findings \
            with their evidence. With `maps`, also each series' time-frequency maps (an \
            STFT and a synchrosqueezed wavelet map, drawn in the chart view; the result \
            gives each map's outline in `time_frequency_maps`), its Lomb-Scargle \
            periodogram, gaps and all, its kurtogram in `kurtograms` (the spectral \
            kurtosis at each period over windows of several lengths: about 0 is noise, \
            -1 a line of steady size, above 0 a line that comes in bursts), the \
            coherences without their grids, and each named wheel's averaged turn; it \
            takes longer. Facts only: the reading of them is the \
            caller's.",
        command: &["series", "--views"],
        params: &[
            RECORDINGS,
            BPH,
            LIFT_OR_CALIBRE,
            CALIBRE,
            p(
                "reading_s",
                Kind::Number,
                Arg::Flag("--reading"),
                false,
                "Length of each rate reading in seconds (10 if left out); also the Average Over of the readings that say where a watch is heard.",
            ),
            p(
                "maps",
                Kind::Switch,
                Arg::Flag("--maps"),
                false,
                "Add the time-frequency maps and the analyses that come with them.",
            ),
        ],
        charts: true,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "long_run",
        title: "Analyse a Long Run",
        description: "Rate and amplitude over a long recording (hours to days) and the \
            periodic changes that point at a wheel of the train, named after the calibre's \
            wheels. Also writes report.html and summary.json in a folder next to the \
            recording.",
        command: &["long"],
        params: &[RECORDINGS, BPH, LIFT_OR_CALIBRE, CALIBRE],
        charts: false,
        read_only: false,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "tick_tock_profile",
        title: "Tick and Tock Profiles",
        description: "The sound of the Tick and the Tock over a stretch of a recording, with \
            the unlock, drop and sound marks the engine measured on them: the place to look \
            when amplitude or beat error seem wrong. In the JSON, `a` is the Tick (even \
            beats) and `b` the Tock (odd beats); each side's `median`, `p10` and `p90` \
            curves go to the charts only, unless `curves` is true.",
        command: &["profile"],
        params: &[
            RECORDING,
            p(
                "at_s",
                Kind::Number,
                Arg::Flag("--at"),
                false,
                "Start of the stretch, seconds from the start (0 if left out).",
            ),
            p(
                "span_s",
                Kind::Number,
                Arg::Flag("--span"),
                false,
                "Length of the stretch, seconds (10 if left out).",
            ),
            CALIBRE_READING,
            BPH,
            LIFT_OR_CALIBRE,
            p(
                CURVES,
                Kind::Switch,
                Arg::Server,
                false,
                "true for each side's `median`, `p10` and `p90` curves in the result as \
                 well, one value per step (left out if not given: the charts draw them, \
                 and each side's marks are given).",
            ),
        ],
        charts: true,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "beat_shape",
        title: "Beat Shape",
        description: "The three sounds of each side's beat (unlock, impulse, drop): their \
            timing and level for the Tick (even beats) and the Tock (odd beats) over the \
            whole recording, the evidence for escapement faults; with `windows`, every 2 s \
            window's too.",
        command: &["shape"],
        params: &[
            RECORDING,
            CALIBRE_READING,
            BPH,
            LIFT_OR_CALIBRE,
            p(
                WINDOWS,
                Kind::Switch,
                Arg::Server,
                false,
                "true for every 2 s window's figures as well, a few hundred kB on a \
                 10 min recording (left out if not given: each side's figures over \
                 the whole recording are given).",
            ),
        ],
        charts: false,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "check_recording",
        title: "Check a Recording",
        description: "A recording's sound: level, clipping, automatic gain, noise and \
            whether ticks are heard. Its rate and beat error are analyze_recording's, \
            read with the take's own beat rate and escapement \
            (the beat error from the unlock or the drop, as `beat_error_source` says; a \
            co-axial's from the unlock only), \
            and none where no regular beat is found. Reads the file \
            only: it never opens the microphone and changes nothing.",
        command: &["doctor"],
        params: &[
            p(
                "recording",
                Kind::Path,
                Arg::Flag("--file"),
                true,
                "Full path of the recording to check.",
            ),
            BPH,
        ],
        charts: false,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "list_calibres",
        title: "Look Up a Calibre",
        description: "The calibre table: each movement's beat rate, lift angle, escape \
            wheel and train, how sure the figures are and their sources. Give a name for \
            one calibre's whole entry (an unknown name is an error, and so is one \
            several calibres share, which lists them), or `search` for the \
            calibres that answer it, best first; with neither, the common calibres and the \
            user's own are listed. A list of several gives each calibre's name, maker, other \
            names, beat rate, lift angle, escape wheel teeth and how sure the figures are, \
            at most {shown} of them, with `calibres_listed` saying how many matched: give a \
            `name` for one's train, sources and notes. Amplitude depends on the lift angle.",
        command: &["calibres"],
        params: &[
            p(
                "name",
                Kind::Text,
                Arg::Positional,
                false,
                "A calibre, e.g. \"ETA 2824-2\" (the common ones and the user's own if left \
                 out).",
            ),
            p(
                "search",
                Kind::Text,
                Arg::Flag("--search"),
                false,
                "Words to look for in calibres' names, other names and makers, e.g. \
                 \"dd 3235\" or \"AP 3120\"; not with `name`.",
            ),
        ],
        charts: false,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "work_out_train",
        title: "Work Out a Train from Its Teeth",
        description: "Each wheel's turn worked out from the tooth and leaf counts a \
            watchmaker makes on the bench, the way the calibre table's counted trains are: \
            the escape wheel turns once per its teeth times two beats, and each wheel out \
            in the next one in's turn times its teeth over that one's pinion leaves. Also \
            the beat rate where only a period is known, and how often each pinion meets a \
            new tooth. Start from a calibre's counts, or type them, or both. It only \
            works out; nothing is saved.",
        command: &["train"],
        params: &[
            p(
                "calibre",
                Kind::Text,
                Arg::Flag("--calibre"),
                false,
                "Start from this calibre's counts and periods, e.g. \"ETA 2824-2\"; the \
                 counts given below replace its own.",
            ),
            p(
                "bph",
                Kind::BeatRate,
                Arg::Flag("--bph"),
                false,
                "Beat rate in beats per hour, e.g. 28800 (the calibre's if left out).",
            ),
            p(
                "escape",
                Kind::Text,
                Arg::Flag("--escape"),
                false,
                "The escape wheel's teeth and the escape pinion's leaves, as TEETH/LEAVES, e.g. \"20/9\".",
            ),
            p(
                "fourth",
                Kind::Text,
                Arg::Flag("--fourth"),
                false,
                "The fourth wheel's teeth and the fourth pinion's leaves, e.g. \"108/9\".",
            ),
            p(
                "third",
                Kind::Text,
                Arg::Flag("--third"),
                false,
                "The third wheel's teeth and the third pinion's leaves, e.g. \"90/13\".",
            ),
            p(
                "centre",
                Kind::Text,
                Arg::Flag("--centre"),
                false,
                "The centre wheel's teeth and the centre pinion's leaves, e.g. \"77/17\".",
            ),
            p(
                "barrel",
                Kind::Text,
                Arg::Flag("--barrel"),
                false,
                "The barrel's teeth, e.g. \"101\".",
            ),
            p(
                "periods",
                Kind::Text,
                Arg::Flag("--period"),
                false,
                "Turns known, ARBOR=SECONDS split by commas, e.g. \"fourth=60, centre=3600\".",
            ),
        ],
        charts: false,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "list_watches",
        title: "List My Watches",
        description: "The watches in the library the app keeps: each one's name and \
            calibre, the beat rate and lift angle a take of it would start with (the calibre's \
            as they are now, else the watch's own), how many takes it has and \
            when the newest started, and how many Quick Listen takes wait in Unsorted. \
            Every watch is listed; `library` is the folder they were read from. It only \
            reads, so the app can be open.",
        command: &["watches", "list"],
        params: &[
            LIBRARY,
            p(
                "all",
                Kind::Switch,
                Arg::Flag("--all"),
                false,
                "Ignored: every watch is listed. Watches are kept or deleted, no longer \
                 archived; kept so older calls still work.",
            ),
        ],
        charts: false,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "show_watch",
        title: "Show a Watch",
        description: "One watch from the library, by its name (any case, spaces at either \
            end ignored), or \"Unsorted\" \
            for the Quick Listen takes: its details, the fields the person added, and every \
            take, newest first, with its full folder `path`, start, length, positions, \
            whether it kept its sound (`audio`), its own `reading` (its last position as \
            run_session reads it: rate, whether the rate is `calibrated` on the take's \
            clock, amplitude, signed beat error; the first show of a take reads its sound, which \
            takes a while, about a minute per 9 h of sound, and later shows are immediate; null \
            for a take a stand turned through positions or a Complication Test's (off, on, off), \
            where run_session gives each reading), and the readings the app showed when it saved the \
            take (`at_end`, to be retired), and its hours from full wind to its start \
            (`wind_h`, null where the wind was not given: never take that as full wind), and \
            `notes`, the person's own note on the take, or null, `photos`, the file names of the \
            photos on it (in `photos/` of its `path`), and `temperature`, the \
            temperature it was made at (`low_c` and `high_c`, °C, `source` logged for one a \
            sensor measured or typed for one a person typed in), or null. \
            The watch's `full_wind` is when it was last fully wound, UTC, or null. Pass a take's `path` to run_session, long_run or \
            check_steadiness to analyse it; a take with `audio` false holds only its \
            analysis. It changes nothing in the library.",
        command: &["watches", "show"],
        params: &[
            p(
                "name",
                Kind::Text,
                Arg::Positional,
                true,
                "The watch's name, as list_watches gives it, or \"Unsorted\".",
            ),
            LIBRARY,
        ],
        charts: false,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "record_position",
        title: "Record a Position",
        description: "Record the watch on the microphone in one position into a test \
            folder, with a quick check of the take. Without `folder`, `watch` names a watch in \
            the app's library and a new test folder is made among its takes; give that \
            folder (the result's `session_file` is in it) as `folder` for the next position. \
            Recording into the library is refused while the app has it open. Every take is \
            added to the folder's session.toml, ready for run_session, unless that file \
            changed while the take recorded and now gives another calibre, escapement, beat rate or lift (then \
            the take is kept on its own and the call fails, naming the take's folder); the check states the facts about its \
            sound (`watch_heard` and the timing scatter, and the beats clipped). This \
            uses the microphone: before every call, tell the person which position to put the \
            watch in (DU dial up, DD dial down, CU crown up, CD crown down, CL crown left, \
            CR crown right), that it should be wound and settled, and to keep the room \
            quiet; call only when they say it is ready. It takes as long as `seconds`.",
        command: &["record"],
        params: &[
            p(
                "folder",
                Kind::Path,
                Arg::Positional,
                false,
                "Full path of the test folder, one per watch and test (created if missing), \
                 e.g. ~/Timegrapher/my-watch-2026-10-11. Leave it out to start a new test \
                 under a library watch named by `watch`.",
            ),
            p(
                "position",
                Kind::Position,
                Arg::Flag("--position"),
                true,
                "The position the watch is in: DU dial up, DD dial down (Witschi's CH and \
                 CB: CH is dial up, not crown up), or standing named by the hour at the \
                 top, with the crown at 3 o'clock (CU 3H, CL 6H, CD 9H, CR 12H) and the \
                 45° stops between them (1H30, 4H30, 7H30, 10H30).",
            ),
            p(
                "seconds",
                Kind::CaptureSeconds,
                Arg::Flag("--seconds"),
                false,
                "Seconds to record (120 if left out; 60 to 120 is usual).",
            ),
            p(
                "wind_h",
                Kind::Number,
                Arg::Flag("--wind-h"),
                false,
                "Hours since the watch was fully wound: 0 for the fully wound half of a \
                 test, 24 for the run-down half. Left out, the wind is not given: its own \
                 state, never taken as fully wound.",
            ),
            p(
                "temperature_c",
                Kind::Number,
                Arg::Flag("--temperature-c"),
                false,
                "The temperature the watch is at, °C, from -40 to 125, as the person gives it: \
                 ask, never guess one. Kept to a tenth with the take as typed in. Left out, none \
                 is given. No reading is changed by it.",
            ),
            p(
                "watch",
                Kind::Text,
                Arg::Flag("--watch"),
                false,
                "With `folder`: the watch, in the owner's words (written to a new session \
                 file). Without: a watch in the app's library, by its name as list_watches \
                 gives it; its calibre, beat rate and lift angle fill in those not given.",
            ),
            LIBRARY,
            CALIBRE_READING,
            BPH,
            p(
                "lift_deg",
                Kind::LiftAngle,
                Arg::Flag("--lift"),
                false,
                "Lift angle in degrees (the calibre's if left out and the table has it, \
                 else 52). In a folder whose session.toml has a lift angle, that angle is \
                 used: a different one, given here or through the calibre, is an error, and \
                 if the file marks its angle as assumed, any lift given here or through the \
                 calibre is refused, even the same one.",
            ),
            DEVICE,
            p(
                TAKE_ID,
                Kind::Text,
                Arg::Server,
                false,
                "A name for this take, new for each take, e.g. \"DU-1\". If the call is \
                 made again with the same take_id, folder and position (say the answer \
                 was lost), the take already recorded comes back instead of a second \
                 recording, for as long as the server runs.",
            ),
        ],
        charts: true,
        read_only: false,
        idempotent: false,
        defaults: &[],
    },
    ToolSpec {
        name: "check_microphone",
        title: "Check the Microphone",
        description: "Listen for a few seconds and report the level, clipping, automatic \
            gain, the noise and whether ticks are heard: `issues[]` names each condition \
            detected with its figure, and on Linux `mixer` holds the sound card's controls \
            with the `amixer` command for each change in `fixes[]`. It changes nothing; \
            any change is the person's to make. \
            Its rate and beat error come from a few seconds of sound (10 s unless set), \
            not from a measurement of the watch. \
            This uses the microphone: put the watch on it first.",
        command: &["doctor"],
        params: &[
            DEVICE,
            p(
                "seconds",
                Kind::CaptureSeconds,
                Arg::Flag("--seconds"),
                false,
                "Seconds to listen (10 if left out); up to twice as long if sound is lost.",
            ),
            BPH,
        ],
        charts: false,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "list_sound_inputs",
        title: "List Sound Inputs",
        description: "The computer's sound inputs, which is the default, and the sample \
            rates and formats each supports. Lists them only: nothing is recorded.",
        command: &["devices"],
        params: &[],
        charts: false,
        read_only: true,
        idempotent: true,
        defaults: &[],
    },
    ToolSpec {
        name: "make_report_bundle",
        title: "Make a Report Bundle",
        description: "Make a zip the person can attach to a GitHub issue when a reading \
            looks wrong or something failed: an excerpt of the recording, what was \
            measured, the take's analysis (its beats and amplitude windows, read from the \
            whole recording, so a long take takes a while), the system and logs, with home \
            folder, user and host names removed. So are the names of the watches it can \
            find, those in ~/Timegrapher Data or in the Watches folder the recording is \
            in: ask the person to look through the zip for any other name. \
            Nothing is uploaded; the person attaches it themselves. Only the person can \
            say they listened to the excerpt or offer it to the public test corpus, so \
            this tool never does either.",
        command: &["report"],
        params: &[
            p(
                "recording",
                Kind::Path,
                Arg::Positional,
                false,
                "Full path of the recording the report is about, if any: a sound file, or a take \
                 folder, including one kept as its analysis alone (which has no excerpt).",
            ),
            p(
                "at_s",
                Kind::Number,
                Arg::Flag("--at"),
                false,
                "Start of the excerpt, seconds into the recording (0 if left out).",
            ),
            p(
                "span_s",
                Kind::Number,
                Arg::Flag("--span"),
                false,
                "Length of the excerpt, seconds (300 if left out).",
            ),
            p(
                "kind",
                Kind::Text,
                Arg::Flag("--kind"),
                false,
                "What the report is about: reading (a reading looks wrong), bug, setup or idea.",
            ),
            p(
                "note",
                Kind::Text,
                Arg::Flag("--note"),
                false,
                "What happened, in the person's words.",
            ),
            BPH,
            p(
                "lift_deg",
                Kind::LiftAngle,
                Arg::Flag("--lift"),
                false,
                "Lift angle in degrees, as set when the problem showed.",
            ),
            p(
                "out",
                Kind::Path,
                Arg::Flag("--out"),
                false,
                "Folder for the zip (the home folder if left out).",
            ),
        ],
        charts: false,
        read_only: false,
        idempotent: false,
        // The CLI's default is the current folder, which for a server the
        // chat app started is nowhere the person would look.
        defaults: &[("--out", "~")],
    },
];

/// Whether the tool opens the microphone: recording a position, and the
/// microphone check, which has no recording to read instead.
pub fn listens(t: &ToolSpec) -> bool {
    t.command[0] == "record"
        || (t.command[0] == "doctor"
            && !t
                .params
                .iter()
                .any(|p| matches!(p.arg, Arg::Flag("--file"))))
}

/// Plain notes before a result's document, for what the numbers alone do
/// not say: a microphone check's readings come from a few seconds. What
/// limits a recording's or a test's readings is in its lead (summary.rs).
pub fn notes(t: &ToolSpec) -> Vec<String> {
    let mut notes = Vec::new();
    if t.name == "check_microphone" {
        notes.push(
            "The rate and beat error here come from a few seconds of sound (10 s unless \
             set), not from a measurement of the watch: record_position or \
             analyze_recording measures the watch."
                .to_string(),
        );
    }
    notes
}

/// `beat_shape`'s switch for the per-window figures, read by the server
/// (`views::shape_compact`, #2097).
pub const WINDOWS: &str = "windows";

/// `tick_tock_profile`'s switch for its curves in the result, read by the
/// server (`views::profile_charts`, #2097).
pub const CURVES: &str = "curves";

/// `record_position`'s retry identifier, read by the server.
pub const TAKE_ID: &str = "take_id";

pub fn find(name: &str) -> Option<&'static ToolSpec> {
    TOOLS.iter().find(|t| t.name == name)
}

/// The tool's description with `{positions}` filled from core's one list
/// of accepted position names (#1492).
pub fn description(t: &ToolSpec) -> String {
    t.description
        .replace("{positions}", &Position::accepted_names())
        .replace("{shown}", &crate::views::CALIBRES_SHOWN.to_string())
}

/// The tool's definition as MCP lists it.
pub fn definition(t: &ToolSpec) -> Value {
    let mut props = Map::new();
    let mut required = Vec::new();
    for p in t.params {
        let schema = match p.kind {
            Kind::Path | Kind::Text => json!({"type": "string"}),
            Kind::Position => json!({"type": "string", "enum": Position::names()}),
            Kind::Paths => json!({"type": "array", "items": {"type": "string"}, "minItems": 1}),
            Kind::BeatRate => {
                let range = timegrapher_core::input_domain::BPH_RANGE;
                json!({"type":"integer", "minimum":range.start(), "maximum":range.end()})
            }
            Kind::LiftAngle => json!({
                "type": "number",
                "minimum": timegrapher_core::input_domain::LIFT_RANGE_DEG.start(),
                "maximum": timegrapher_core::input_domain::LIFT_RANGE_DEG.end(),
            }),
            Kind::Average => {
                json!({"type": "number", "enum": timegrapher_core::live::AVERAGES})
            }
            Kind::Number => json!({"type": "number"}),
            Kind::CaptureSeconds => json!({"type": "number", "exclusiveMinimum": 0}),
            Kind::Switch => json!({"type": "boolean"}),
        };
        let mut schema = schema.as_object().unwrap().clone();
        schema.insert("description".into(), p.description.into());
        props.insert(p.name.into(), Value::Object(schema));
        if p.required {
            required.push(p.name);
        }
    }
    let mut d = json!({
        "name": t.name,
        "title": t.title,
        "description": description(t),
        "inputSchema": {
            "type": "object",
            "properties": props,
            "required": required,
            "additionalProperties": false,
        },
        "annotations": {
            "title": t.title,
            "readOnlyHint": t.read_only,
            "destructiveHint": false,
            "idempotentHint": t.idempotent,
            "openWorldHint": false,
        },
    });
    if t.charts {
        d["_meta"] = crate::views::tool_meta();
    }
    d
}

/// A beat rate as given, when a whole number in
/// [`timegrapher_core::input_domain::BPH_RANGE`]; a decimal is refused,
/// never rounded (#2224).
fn beat_rate_arg(t: &ToolSpec, p: &Param, n: &serde_json::Number) -> Result<Vec<String>, String> {
    // `as_u64` is None for a decimal or a negative number, which `bph` refuses.
    timegrapher_core::input_domain::bph(n.as_u64().unwrap_or(0))
        .map_err(|e| format!("{}: {}: {e}", t.name, p.name))?;
    Ok(vec![n.to_string()])
}

/// The averaging time `n` for `p`, refused by its own name when it is
/// not one of the app's ([`timegrapher_core::input_domain::average_s`]).
fn average_arg(t: &ToolSpec, p: &Param, n: &serde_json::Number) -> Result<Vec<String>, String> {
    timegrapher_core::input_domain::average_s(n.as_f64().unwrap_or(f64::NAN))
        .map_err(|e| format!("{}: {}: {e}", t.name, p.name))?;
    Ok(vec![n.to_string()])
}

/// Why `v` is not a value of `p`: a position that is none of them, with
/// the ones there are, a list with nothing in it, or the wrong type.
fn refused(t: &ToolSpec, p: &Param, v: &Value) -> String {
    match (p.kind, v) {
        (Kind::Position, Value::String(s)) => format!(
            "{}: {}: unknown position '{s}' (use {})",
            t.name,
            p.name,
            Position::names().join(", ")
        ),
        (Kind::Paths, Value::Array(a)) if a.is_empty() => {
            format!("{}: {} is empty", t.name, p.name)
        }
        _ => format!("{}: {} has the wrong type", t.name, p.name),
    }
}

/// The command line for a call, after the `timegrapher` program name.
pub fn command_line(t: &ToolSpec, args: &Map<String, Value>) -> Result<Vec<String>, String> {
    if let Some(unknown) = args
        .keys()
        .find(|k| !t.params.iter().any(|p| p.name == k.as_str()))
    {
        return Err(format!("{}: no parameter named {unknown}", t.name));
    }
    let mut positional = Vec::new();
    let mut options = Vec::new();
    for p in t.params {
        let Some(v) = args.get(p.name).filter(|v| !v.is_null()) else {
            if p.required {
                return Err(format!("{}: {} is required", t.name, p.name));
            }
            continue;
        };
        if let Kind::Switch = p.kind {
            match (v, p.arg) {
                (Value::Bool(true), Arg::Flag(flag)) => options.push(flag.to_string()),
                (Value::Bool(_), _) => {}
                _ => return Err(format!("{}: {} must be true or false", t.name, p.name)),
            }
            continue;
        }
        let values: Vec<String> = match (p.kind, v) {
            (Kind::Path, Value::String(s)) => vec![expand_home(s)?],
            (Kind::Paths, Value::Array(a)) if !a.is_empty() => a
                .iter()
                .map(|x| match x {
                    Value::String(s) => expand_home(s),
                    _ => Err(format!("{}: {} must be strings", t.name, p.name)),
                })
                .collect::<Result<_, _>>()?,
            (Kind::Paths, Value::String(s)) => vec![expand_home(s)?],
            (Kind::Text, Value::String(s)) => vec![s.clone()],
            (Kind::Position, Value::String(s)) if Position::names().contains(&s.as_str()) => {
                vec![s.clone()]
            }
            (Kind::BeatRate, Value::Number(n)) => beat_rate_arg(t, p, n)?,
            (Kind::LiftAngle, Value::Number(n)) => {
                let value = n.as_f64().ok_or_else(|| {
                    format!(
                        "{}: {}: {}",
                        t.name,
                        p.name,
                        timegrapher_core::input_domain::LIFT_RANGE_TEXT
                    )
                })?;
                timegrapher_core::input_domain::lift_deg(value)
                    .map_err(|e| format!("{}: {}: {e}", t.name, p.name))?;
                vec![n.to_string()]
            }
            (Kind::Average, Value::Number(n)) => average_arg(t, p, n)?,
            (Kind::Number, Value::Number(n)) if n.as_f64().is_some_and(f64::is_finite) => {
                vec![n.to_string()]
            }
            (Kind::CaptureSeconds, Value::Number(n)) => {
                let seconds = n
                    .as_f64()
                    .ok_or_else(|| format!("{}: {} must be a number of seconds", t.name, p.name))?;
                let checked = if t.command[0] == "doctor" {
                    timegrapher_core::capture::checked_recording_deadline(seconds).map(|_| ())
                } else {
                    timegrapher_core::capture::checked_duration(seconds).map(|_| ())
                };
                checked.map_err(|e| format!("{}: {} {e}", t.name, p.name))?;
                vec![n.to_string()]
            }
            _ => return Err(refused(t, p, v)),
        };
        match p.arg {
            Arg::Positional => positional.extend(values),
            Arg::Flag(flag) => {
                for v in values {
                    // `=` keeps a value starting with `-` from reading as a flag.
                    options.push(format!("{flag}={v}"));
                }
            }
            Arg::Server => {}
        }
    }
    for (flag, value) in t.defaults {
        let prefix = format!("{flag}=");
        if !options.iter().any(|o| o.starts_with(&prefix)) {
            options.push(format!("{prefix}{}", expand_home(value)?));
        }
    }
    let mut line: Vec<String> = t.command.iter().map(|s| s.to_string()).collect();
    line.extend(options);
    line.push("--json".into());
    if !positional.is_empty() {
        line.push("--".into());
        line.extend(positional);
    }
    Ok(line)
}

/// `~` and `~/...` to the home folder. Other paths must be absolute: the
/// server's working folder is whatever the chat app started it in, so a
/// relative path would point somewhere the person never meant.
fn expand_home(s: &str) -> Result<String, String> {
    Ok(expand_home_path(s)?.to_string_lossy().into_owned())
}

/// Native expansion for record destinations; identity and process arguments
/// must not replace non-UTF8 native path components with display characters.
pub(crate) fn expand_home_path(s: &str) -> Result<std::path::PathBuf, String> {
    let home = || {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(std::path::PathBuf::from)
            .ok_or_else(|| "no home folder to expand ~ in".to_string())
    };
    let path = if s == "~" {
        home()?
    } else if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        home()?.join(rest)
    } else {
        std::path::PathBuf::from(s)
    };
    if !path.is_absolute() {
        return Err(format!(
            "{s} is not a full path: ask the person for the whole path (starting with / on \
             a Mac or Linux, a drive letter on Windows, or ~ for their home folder)"
        ));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    /// A full path on whichever system the test runs on.
    fn full(name: &str) -> String {
        std::env::temp_dir()
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    /// `tick_tock_profile` and `beat_shape` take a calibre, as the other
    /// tools that read a recording do, passed on as `--calibre`, and their
    /// lift angle says what a left-out one is: the take's, else the
    /// calibre's, else 52 (#2102).
    #[test]
    fn the_profile_and_shape_tools_take_a_calibre() {
        for name in ["tick_tock_profile", "beat_shape"] {
            let tool = find(name).unwrap();
            let line = command_line(
                tool,
                &args(json!({"recording": full("a.wav"), "calibre": "ETA 2824-2"})),
            )
            .unwrap();
            assert!(line.iter().any(|a| a == "--calibre=ETA 2824-2"), "{line:?}");
            let lift = tool.params.iter().find(|p| p.name == "lift_deg").unwrap();
            assert_eq!(lift.description, LIFT_OR_CALIBRE.description, "{name}");
            let take = lift.description.find("the take's own").expect(name);
            let calibre = lift.description.find("the calibre's").expect(name);
            assert!(take < calibre, "{name}");
            assert!(!lift.description.contains("52 if left out"), "{name}");
        }
    }

    #[test]
    fn analyze_line() {
        let t = find("analyze_recording").unwrap();
        let line = command_line(
            t,
            &args(json!({"recording": full("take.flac"), "bph": 28800, "lift_deg": 52.5})),
        )
        .unwrap();
        assert_eq!(
            line,
            [
                "analyze",
                "--bph=28800",
                "--lift=52.5",
                "--json",
                "--",
                &full("take.flac")
            ]
        );
    }

    #[test]
    fn a_switch_is_a_bare_flag_only_when_true() {
        let t = find("list_watches").unwrap();
        let line = |a: Value| command_line(t, &args(a));
        assert_eq!(
            line(json!({"all": true})).unwrap(),
            ["watches", "list", "--all", "--json"]
        );
        assert_eq!(
            line(json!({"all": false})).unwrap(),
            ["watches", "list", "--json"]
        );
        assert!(line(json!({"all": "yes"})).is_err());
        assert_eq!(
            definition(t)["inputSchema"]["properties"]["all"]["type"],
            "boolean"
        );
        let t = find("show_watch").unwrap();
        assert_eq!(
            command_line(t, &args(json!({"name": "-Pepsi", "library": full("lib")}))).unwrap(),
            [
                "watches",
                "show",
                &format!("--library={}", full("lib")),
                "--json",
                "--",
                "-Pepsi"
            ]
        );
    }

    /// The microphone check says the seconds `doctor` listens for when
    /// none are set: the 10 s a reading needs (#2333).
    #[test]
    fn the_microphone_check_says_the_doctors_default_seconds() {
        let t = find("check_microphone").unwrap();
        let s = format!("{:.0}", timegrapher_core::measure::SHORT_SPAN_S);
        assert!(
            t.description.contains(&format!("({s} s unless set)")),
            "{}",
            t.description
        );
        let p = t.params.iter().find(|p| p.name == "seconds").unwrap();
        assert!(
            p.description.contains(&format!("({s} if left out)")),
            "{}",
            p.description
        );
        let note = notes(t).concat();
        assert!(note.contains(&format!("({s} s unless set)")), "{note}");
    }

    /// A wrong position is told which there are, not that its type is
    /// wrong (#3475).
    #[test]
    fn a_wrong_position_lists_the_positions() {
        let t = find("record_position").unwrap();
        let e = command_line(t, &args(json!({"folder": full("t"), "position": "XX"}))).unwrap_err();
        assert!(e.contains("position: unknown position 'XX'"), "{e}");
        assert!(e.contains(&Position::names().join(", ")), "{e}");
        let e = command_line(t, &args(json!({"folder": full("t"), "position": 3}))).unwrap_err();
        assert!(e.ends_with("position has the wrong type"), "{e}");
    }

    /// An empty list is refused as empty, not as the wrong type (#3652).
    #[test]
    fn an_empty_list_of_paths_is_refused_as_empty() {
        let t = find("run_session").unwrap();
        let refusal = |paths| command_line(t, &args(json!({ "paths": paths }))).unwrap_err();
        assert_eq!(refusal(json!([])), "run_session: paths is empty");
        assert_eq!(refusal(json!(3)), "run_session: paths has the wrong type");
    }

    #[test]
    fn recording_is_a_flag_for_doctor() {
        let t = find("check_recording").unwrap();
        let line = command_line(t, &args(json!({"recording": full("t.wav")}))).unwrap();
        assert_eq!(
            line,
            ["doctor", &format!("--file={}", full("t.wav")), "--json"]
        );
    }

    #[test]
    fn acquisition_seconds_reject_invalid_lengths_and_preserve_defaults() {
        for name in ["record_position", "check_microphone"] {
            let tool = find(name).unwrap();
            assert_eq!(
                definition(tool)["inputSchema"]["properties"]["seconds"]["exclusiveMinimum"],
                0
            );
            let mut values = json!({ "seconds": 120 });
            if name == "record_position" {
                values["folder"] = json!(full("test"));
                values["position"] = json!("DU");
                values["wind_h"] = json!(0);
            }
            let line = command_line(tool, values.as_object().unwrap()).unwrap();
            assert!(line.contains(&"--seconds=120".to_string()));
            for seconds in [
                json!(0),
                json!(-1),
                json!(1e300),
                json!(1e-300),
                json!("NaN"),
            ] {
                values["seconds"] = seconds;
                let error = command_line(tool, values.as_object().unwrap()).unwrap_err();
                assert!(error.contains("seconds"), "{name}: {error}");
            }
            values.as_object_mut().unwrap().remove("seconds");
            let line = command_line(tool, values.as_object().unwrap()).unwrap();
            assert!(!line.iter().any(|arg| arg.starts_with("--seconds=")));
        }
    }

    #[test]
    fn refuses_bad_calls() {
        let t = find("analyze_recording").unwrap();
        assert!(command_line(t, &args(json!({}))).is_err());
        assert!(command_line(t, &args(json!({"recording": "take.flac"}))).is_err());
        assert!(command_line(t, &args(json!({"recording": full("t"), "apply": true}))).is_err());
        assert!(command_line(t, &args(json!({"recording": full("t"), "bph": -1}))).is_err());
        assert!(command_line(t, &args(json!({"recording": full("t"), "bph": "x"}))).is_err());
    }

    #[test]
    fn no_tool_sets_consent_or_changes_settings() {
        for t in TOOLS {
            let names: Vec<_> = t.params.iter().map(|p| p.name).collect();
            for forbidden in ["cc0", "listened_back", "apply", "save"] {
                assert!(!names.contains(&forbidden), "{} has {forbidden}", t.name);
            }
        }
    }

    /// The microphone is used by exactly the tools that say so, as
    /// docs/reference/mcp.md decides: recording a position and the live check.
    #[test]
    fn only_the_listening_tools_use_the_mic() {
        let mut listening: Vec<&str> = TOOLS
            .iter()
            .filter(|t| listens(t))
            .map(|t| t.name)
            .collect();
        listening.sort();
        assert_eq!(listening, ["check_microphone", "record_position"]);
        for t in TOOLS {
            assert_eq!(
                listens(t),
                t.description.contains("uses the microphone"),
                "{}",
                t.name
            );
        }
        // The file check never listens: its recording is required.
        let file_check = find("check_recording").unwrap();
        assert!(file_check
            .params
            .iter()
            .any(|p| p.required && matches!(p.arg, Arg::Flag("--file"))));
    }

    /// A chat app may repeat a call it thinks is harmless to repeat: only
    /// the tools that make something new each time say they are not.
    #[test]
    fn only_the_tools_that_add_files_are_not_idempotent() {
        let mut not: Vec<&str> = TOOLS
            .iter()
            .filter(|t| definition(t)["annotations"]["idempotentHint"] == false)
            .map(|t| t.name)
            .collect();
        not.sort();
        assert_eq!(not, ["make_report_bundle", "record_position"]);
        for t in TOOLS.iter().filter(|t| t.read_only) {
            assert!(t.idempotent, "{}", t.name);
        }
    }

    #[test]
    fn a_quick_check_is_called_out() {
        let mic = find("check_microphone").unwrap();
        assert!(notes(mic)[0].contains("a few seconds of sound"));
        assert!(notes(find("analyze_recording").unwrap()).is_empty());
    }

    #[test]
    fn the_take_id_stays_off_the_command_line() {
        let t = find("record_position").unwrap();
        let line = command_line(
            t,
            &args(json!({"folder": full("test"), "position": "DU", "take_id": "DU-1"})),
        )
        .unwrap();
        assert!(!line.iter().any(|a| a.contains("DU-1")), "{line:?}");
    }

    /// A temperature the person gives reaches the CLI as given, one below
    /// zero too (#739).
    #[test]
    fn a_typed_temperature_reaches_the_command_line() {
        let t = find("record_position").unwrap();
        for (c, flag) in [(json!(22.5), "22.5"), (json!(-5), "-5")] {
            let given = json!({"folder": full("test"), "position": "DU", "temperature_c": c});
            let line = command_line(t, &args(given)).unwrap();
            assert!(
                line.contains(&format!("--temperature-c={flag}")),
                "{line:?}"
            );
        }
    }

    #[test]
    fn positions_are_checked() {
        let t = find("record_position").unwrap();
        let ok = args(json!({"folder": full("test"), "position": "DU"}));
        let line = command_line(t, &ok).unwrap();
        assert_eq!(
            line[..2],
            ["record".to_string(), "--position=DU".to_string()]
        );
        let bad = args(json!({"folder": full("test"), "position": "up"}));
        assert!(command_line(t, &bad).is_err());
        // The 45° stops come from core's list too (#1492).
        let stop = args(json!({"folder": full("test"), "position": "1H30"}));
        assert_eq!(command_line(t, &stop).unwrap()[1], "--position=1H30");
        let d = definition(t);
        let choices = d["inputSchema"]["properties"]["position"]["enum"].clone();
        assert_eq!(choices, json!(Position::names()));
        // The enum offers CH and CB: the text says they are dial up and
        // dial down, so CH is not taken for crown up (#2096).
        let said = d["inputSchema"]["properties"]["position"]["description"]
            .as_str()
            .unwrap();
        assert!(said.contains("Witschi's CH and CB"), "{said}");
        assert!(said.contains("CH is dial up, not crown up"), "{said}");
    }

    /// run_session names the accepted positions from core (#1492).
    /// `list_calibres` names its cap from the one constant (#2097).
    #[test]
    fn the_calibre_list_names_its_cap() {
        let d = definition(find("list_calibres").unwrap());
        let text = d["description"].as_str().unwrap();
        assert!(!text.contains("{shown}"), "{text}");
        assert!(
            text.contains(&format!("at most {} of them", crate::views::CALIBRES_SHOWN)),
            "{text}"
        );
    }

    #[test]
    fn descriptions_name_positions_from_core() {
        let d = definition(find("run_session").unwrap());
        let text = d["description"].as_str().unwrap();
        assert!(text.contains(&Position::accepted_names()), "{text}");
        for t in TOOLS {
            assert!(!description(t).contains('{'), "{}", t.name);
        }
    }

    /// The Claude Desktop bundle lists the tools the server has.
    #[test]
    fn the_bundle_lists_every_tool() {
        let manifest: Value =
            serde_json::from_str(include_str!("../packaging/manifest.json")).unwrap();
        let mut listed: Vec<&str> = manifest["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        let mut tools: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
        tools.push(crate::guidance::GUIDE_TOOL);
        listed.sort();
        tools.sort();
        assert_eq!(listed, tools);
    }

    #[test]
    fn definitions_are_well_formed() {
        for t in TOOLS {
            let d = definition(t);
            assert_eq!(d["inputSchema"]["type"], "object");
            assert!(d["description"].as_str().unwrap().len() > 40);
        }
    }
}

#[cfg(test)]
mod numeric_input_tests {
    use super::*;
    fn args(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    // Match the existing tools tests: a native absolute path, without creating a file.
    fn full(name: &str) -> String {
        std::env::temp_dir()
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn numeric_inputs_match_domains_and_schema_before_child_construction() {
        let t = find("analyze_recording").unwrap();
        for value in [json!(0), json!(-1), json!(u32::MAX as u64 + 1)] {
            let error = command_line(
                t,
                &args(json!({"recording":full("unused.wav"),"bph":value})),
            )
            .unwrap_err();
            assert!(error.contains("bph"), "wrong rejection: {error}");
        }
        for value in [json!(0), json!(-0.0), json!(-1.0), json!(9.9), json!(95)] {
            let error = command_line(
                t,
                &args(json!({"recording":full("unused.wav"),"lift_deg":value})),
            )
            .unwrap_err();
            assert!(error.contains("lift_deg"), "wrong rejection: {error}");
        }
        // The averaging time is refused by its own name, before the CLI.
        for value in [json!(15), json!(0), json!(-10)] {
            let error = command_line(
                t,
                &args(json!({"recording":full("unused.wav"),"average_s":value})),
            )
            .unwrap_err();
            assert!(error.contains("average_s"), "wrong rejection: {error}");
            assert!(!error.contains("--trend-average"), "{error}");
        }
        let schema = definition(t);
        assert_eq!(
            schema["inputSchema"]["properties"]["average_s"]["enum"],
            json!(timegrapher_core::live::AVERAGES)
        );
        assert_eq!(schema["inputSchema"]["properties"]["bph"]["maximum"], 72000);
        assert_eq!(
            schema["inputSchema"]["properties"]["lift_deg"]["minimum"],
            10.0
        );
        assert_eq!(
            schema["inputSchema"]["properties"]["lift_deg"]["maximum"],
            90.0
        );
        let line = command_line(
            t,
            &args(json!({"recording":full("unused.wav"),"bph":72000,"lift_deg":52.0})),
        )
        .unwrap_or_else(|error| panic!("valid native-path numeric control rejected: {error}"));
        assert!(line.contains(&"--bph=72000".to_string()), "{line:?}");
        assert!(line.contains(&"--lift=52.0".to_string()), "{line:?}");
        for (name, field, expected) in [
            ("run_session", "paths", json!([full("unused")])),
            ("record_position", "folder", json!(full("unused"))),
        ] {
            let t = find(name).unwrap();
            let mut a = args(json!({"lift_deg":0}));
            if name == "record_position" {
                a.insert("position".into(), json!("DU"));
            }
            a.insert(field.into(), expected);
            let error = command_line(t, &a).unwrap_err();
            assert!(
                error.contains("lift_deg"),
                "{name}: wrong rejection: {error}"
            );
        }
    }

    /// A typed rate (#2224): any whole rate from 12,000 to 72,000 bph,
    /// off-standard ones included, reaches the CLI as given; one outside
    /// the range, or a decimal, is refused with the range, never rounded.
    #[test]
    fn a_beat_rate_is_a_whole_number_from_12000_to_72000() {
        let t = find("analyze_recording").unwrap();
        let schema = definition(t);
        let bph = &schema["inputSchema"]["properties"]["bph"];
        assert_eq!(
            (&bph["type"], &bph["minimum"], &bph["maximum"]),
            (&json!("integer"), &json!(12000), &json!(72000))
        );
        for value in [12_000, 17_570, 72_000] {
            let line = command_line(
                t,
                &args(json!({"recording":full("unused.wav"),"bph":value})),
            )
            .unwrap();
            assert!(line.contains(&format!("--bph={value}")), "{line:?}");
        }
        for value in [
            json!(11_999),
            json!(72_001),
            json!(17_570.5),
            json!(17_570.0),
            json!(u32::MAX),
        ] {
            let error = command_line(
                t,
                &args(json!({"recording":full("unused.wav"),"bph":value})),
            )
            .unwrap_err();
            assert!(
                error.contains("bph")
                    && error.contains(timegrapher_core::input_domain::BPH_RANGE_TEXT),
                "{value}: {error}"
            );
        }
    }

    #[test]
    fn numeric_inputs_validate_report_analysis_settings() {
        let t = find("make_report_bundle").unwrap();
        let schema = definition(t);
        assert_eq!(schema["inputSchema"]["properties"]["bph"]["maximum"], 72000);
        assert_eq!(
            schema["inputSchema"]["properties"]["lift_deg"]["minimum"],
            10.0
        );
        assert_eq!(
            schema["inputSchema"]["properties"]["lift_deg"]["maximum"],
            90.0
        );
        for a in [
            json!({"bph":0}),
            json!({"bph":u32::MAX as u64+1}),
            json!({"lift_deg":0}),
            json!({"lift_deg":-1}),
        ] {
            let field = if a.get("bph").is_some() {
                "bph"
            } else {
                "lift_deg"
            };
            let error = command_line(t, &args(a)).unwrap_err();
            assert!(error.contains(field), "wrong rejection: {error}");
        }
        assert!(command_line(t, &args(json!({"bph":72000,"lift_deg":52}))).is_ok());
    }
}
