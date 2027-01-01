//! What the take on show is read with, for one bench: the watch and
//! calibre, beat rate, lift and position, the wind, the masks and
//! positions painted on the strip, its clock and breaks, and the
//! revision its readings rest on.

use super::*;
use timegrapher_core::stand::note::StandNote;

/// The settings the take on show is read with.
pub(super) struct TakeSettings {
    pub(super) bph: Option<u32>,
    pub(super) lift_deg: f64,
    /// (value, supplied): restored/resolved context applies at this value;
    /// numeric edits away from it retain the existing default-angle inference.
    pub(super) lift_context: (f64, bool),
    pub(super) position: Position,
    /// The position picked on the Current Position card after Stop: the
    /// next take's, where the stand turned the watch. The stopped take
    /// keeps `position` (Walter 243 on #3263).
    pub(super) next_position: Option<Position>,
    /// The beat rate the live engine had locked on to, to log a change.
    pub(super) locked_bph: Option<u32>,
    /// When the watch was last fully wound, for a Quick Listen (#1665).
    pub(super) wind: wind::Wind,
    /// The temperature typed in for it (#739).
    pub(super) temperature: temperature::Temp,
    pub(super) average_s: f64,
    pub(super) watch: String,
    /// The calibre picked on the Calibre card: a name in the table or one of the
    /// user's own, or empty when not set.
    pub(super) calibre: String,
    /// The escapement the take on show's session file sets (its
    /// `escapement` key), which outranks its calibre's (core's
    /// `Escapement::setting`, #2313) until another calibre is picked;
    /// None for a microphone session and a file that sets none.
    pub(super) escapement_set: Option<timegrapher_core::escapement::Escapement>,
    /// The filter the take's beats are read through (#3015): for a
    /// microphone take, its input's Reduce USB Whine when Listen started,
    /// kept for the whole take; for one opened, its session file's.
    pub(super) usb_whine: timegrapher_core::whine::UsbWhine,
    /// Stretches masked out of the readings on the strip, start and end in
    /// the session's seconds, sorted and apart. Saved with the take.
    pub(super) masked: Vec<(f64, f64)>,
    /// What was heard before the stand's position was known (#3449),
    /// among `masked` once it ends.
    pub(super) not_known: Option<super::not_known::NotKnown>,
    /// For a recording opened from disk: the stretches its session file
    /// masked when it was opened or last saved to, so a change can be
    /// asked about before it is thrown away. None for a microphone session.
    pub(super) opened_masks: Option<Vec<(f64, f64)>>,
    /// The marks its session file held then, to tell whether another copy
    /// of the app has changed them since (#3999). None where not known.
    pub(super) file_marks: Option<super::session_marks::FileMarks>,
    /// The strip's Mask tool is on: dragging along it masks a stretch, and
    /// a click on a masked one brings it back.
    pub(super) masking: bool,
    /// For a recording opened from disk: the positions and settling its
    /// session file gave when it was opened or last saved to, so a change
    /// made with the Position Brush can be asked about before it is thrown
    /// away. None for a microphone session.
    pub(super) opened_positions: Option<Layers>,
    /// Read again at a new beat rate: the positions as they were, and as
    /// the session file gave them, to put back once it is in, with the
    /// Settle set on the take, where one was (#4443).
    pub(super) carried_positions: Option<(Layers, Option<Layers>, Option<f64>)>,
    /// The positions as recorded under the painting, from the session file
    /// of the recording being opened, to load with the positions shown.
    pub(super) pending_recorded: Option<Positions>,
    /// Where entries of that session file that say different things meet
    /// ([`super::session_marks::joins`]), to load with them.
    pub(super) pending_joins: Vec<f64>,
    /// The Settle the take being opened was taken with, as it keeps it
    /// (core `recorder::settle_kept`).
    pub(super) pending_settle_s: Option<f64>,
    /// Where the positions of the recording being opened stop being read,
    /// as its session file ends them, to load with them.
    pub(super) pending_ends: session::Ends,
    /// The sound card's clock for the take on show, as core's
    /// `take::open_entry` reads it for every surface: from its clock log,
    /// USB lines or the correction stored for the input it was recorded
    /// on. The readings, tables and True Clock use it in place of the
    /// clock kept for the input.
    pub(super) take_clock: Option<timegrapher_core::clock::ClockFit>,
    /// Where [`Self::take_clock`] came from, in core's words
    /// (`OpenedEntry::clock_source`), so the Rate's hover names it.
    pub(super) take_clock_source: Option<String>,
    /// The take on show's USB lines, when core keeps them out of its
    /// clock (`TakeContext::usb_not_used`, #2298), so the Rate's hover
    /// says why. Cleared with every new clock ([`Self::take_clock`]).
    pub(super) take_usb_not_used: Option<timegrapher_core::usbclock::UsbClock>,
    /// The take on show's breaks, as core reads them with its beats: the
    /// pauses it lists, its clock's steps and the jumps in its beats.
    /// `None` for a session heard here, whose readings go by the clock
    /// kept for the input.
    pub(super) take_breaks: Option<Vec<timegrapher_core::breaks::Break>>,
    /// The temperature logged with an opened take, empty for any other
    /// ([`TimegrapherApp::temperature_log`]).
    pub(super) take_temperature: timegrapher_core::temperature::log::Log,
    /// The recordings the take on show is joined from; none where it is
    /// one (core's `take_context::recordings`). Cleared with its breaks.
    pub(super) recordings: Vec<timegrapher_core::session::Recording>,
    /// Why those breaks are not all the take's own list's, where they
    /// aren't (core's `breaks::Unlisted`), for the caveat that says so.
    pub(super) take_unlisted: Option<timegrapher_core::breaks::Unlisted>,
    /// The strip's Position Brush is on, with this position: dragging
    /// along the strip sets that stretch to it.
    pub(super) brush: Option<Position>,
    /// Edit ▸ Remove All Masks asked, waiting on its yes.
    pub(super) remove_masks_asked: bool,
    /// The watch set up for the microphone, kept while a recording with
    /// its own (or no) settings is open, and put back on listening again.
    pub(super) mic_setup: Option<WatchSetup>,
    /// The settings a take on show is read again with, for a new beat
    /// rate, in place of what the take saved.
    pub(super) reread_with: Option<WatchSetup>,
    /// Auto was picked for the take on show, so it is read on Auto, not at
    /// the beat rate its session file or calibre gives (#3741).
    pub(super) auto_picked: bool,
    /// Its session file holds a pick made on another tab that this one
    /// couldn't follow, its sound away: opened again from any tab, the take
    /// is read again (#4565).
    pub(super) pick_unread: bool,
    /// What the take on show's readings rest on.
    pub(super) rev: Revision,
    /// Masks on the recording on show let go by the answer to the ask
    /// before listening, so starting doesn't ask again.
    pub(super) masks_let_go: bool,
    /// The test plan run and step the take on the Bench belongs to, as its
    /// session file keeps it (#3062): set as a plan's step begins its take,
    /// read from a take opened, none for any other.
    pub(super) plan_link: Option<timegrapher_core::plan::PlanLink>,
    /// The notes a motorised stand kept with the take opened, on readings
    /// it flagged (#3053), as its session file's entries keep them, in
    /// their order: under its table again. None for any other take.
    pub(super) stand_notes: Vec<StandNote>,
}

impl Default for TakeSettings {
    fn default() -> Self {
        Self {
            bph: None,
            lift_deg: DEFAULT_LIFT_DEG,
            lift_context: (DEFAULT_LIFT_DEG, false),
            position: Position::DialUp,
            next_position: None,
            locked_bph: None,
            wind: Default::default(),
            temperature: Default::default(),
            average_s: timegrapher_core::live::DEFAULT_AVERAGE_S,
            watch: String::new(),
            calibre: String::new(),
            escapement_set: None,
            usb_whine: Default::default(),
            masked: Vec::new(),
            not_known: None,
            opened_masks: None,
            file_marks: None,
            masking: false,
            opened_positions: None,
            carried_positions: None,
            pending_recorded: None,
            pending_joins: Vec::new(),
            pending_settle_s: None,
            pending_ends: Default::default(),
            take_clock: None,
            take_clock_source: None,
            take_usb_not_used: None,
            take_breaks: None,
            take_temperature: Default::default(),
            recordings: Vec::new(),
            take_unlisted: None,
            brush: None,
            remove_masks_asked: false,
            mic_setup: None,
            reread_with: None,
            auto_picked: false,
            pick_unread: false,
            rev: Revision::default(),
            masks_let_go: false,
            plan_link: None,
            stand_notes: Vec::new(),
        }
    }
}

/// The Watch settings a take is read with.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct WatchSetup {
    pub(super) watch: String,
    pub(super) calibre: String,
    pub(super) escapement_set: Option<timegrapher_core::escapement::Escapement>,
    pub(super) lift_deg: f64,
    pub(super) lift_context: (f64, bool),
    pub(super) bph: Option<u32>,
    /// [`TakeSettings::auto_picked`].
    pub(super) auto_picked: bool,
    pub(super) position: Position,
}

impl Default for WatchSetup {
    fn default() -> Self {
        WatchSetup {
            watch: String::new(),
            calibre: String::new(),
            escapement_set: None,
            lift_deg: DEFAULT_LIFT_DEG,
            lift_context: (DEFAULT_LIFT_DEG, false),
            bph: None,
            auto_picked: false,
            position: Position::DialUp,
        }
    }
}
