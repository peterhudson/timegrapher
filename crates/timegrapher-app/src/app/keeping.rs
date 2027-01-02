//! Keeping and saving the take on show, for one bench: Keep in a Watch…,
//! saves and analysis-only keeps under way, the library move, and opening
//! a recording.

use super::*;
use std::sync::Arc;
use timegrapher_core::copied::Copied;

/// What is being kept, saved or opened, and what was asked about it.
pub(super) struct Keeping {
    /// The form was opened from Keep in a Watch…: Done keeps what is on
    /// show in the new watch.
    pub(super) keep_after_form: bool,
    /// The form was opened from the Calibre card's Add to Watches…: Done
    /// copies the take opened into the new watch (#1628).
    pub(super) add_after_form: bool,
    /// The watch (or Unsorted) picked before Keep in a Watch… showed the
    /// one it keeps into, put back if its question is cancelled.
    pub(super) keep_back: Option<watches_view::Picked>,
    /// The take whose sound is being removed, as it was when read
    /// ([`timegrapher_core::analysis_take::KeepPlan::stamp`]).
    pub(super) take_keep: Option<(PathBuf, String, AnalysisSave)>,
    /// A take being copied into a watch by Keep in a Watch… (#1970).
    pub(super) take_add: Option<take_add::TakeAdd>,
    /// A saved take being read to export its JSON document.
    pub(super) positions_json: Option<positions_test::PositionsJsonSave>,
    /// Where Move Library… is asking to move it to.
    pub(super) library_move_ask: Option<PathBuf>,
    /// Move Watches… was refused: why is shown under its button in
    /// Settings until the cause has passed (#2640).
    pub(super) move_refused: bool,
    /// Where the last Save put the session, if it has been saved.
    /// The folder Save offers first.
    pub(super) save_dir: String,
    /// Open Recording… or Open Folder… asking where the recording goes.
    pub(super) open_ask: Option<OpenAsk>,
    /// The recording last opened, which the path box goes back to when
    /// another can't be opened.
    pub(super) opened_path: String,
    /// The take picked in the Watches view's list, or a plan run's file
    /// ([`timegrapher_core::plan::store::run_path`]) where its row is: of
    /// several, the last one clicked ([`TimegrapherApp::rows_picked`]).
    pub(super) take_picked: Option<PathBuf>,
    /// Said with the result once the recording opening is analysed.
    pub(super) open_note: Option<String>,
    /// Keeping the session as its analysis alone, while that is worked out.
    pub(super) analysis_save: Option<AnalysisSave>,
    /// Saving the session's sound, while the copy is written.
    pub(super) saving: Option<Saving>,
    /// How far the save written last has got.
    pub(super) copied: Arc<Copied>,
    /// When a save of the take last failed, until one works: a take
    /// recording into its folder tries again a minute later.
    pub(super) stream_wait: Option<Instant>,
    /// When a guided test's finished positions were last looked at to be
    /// kept beside its sound, how many there were, and the session file
    /// written there, empty while it couldn't be
    /// ([`TimegrapherApp::keep_test_so_far`]).
    pub(super) test_kept: Option<(Instant, usize, String)>,
    /// What the status bar said of the last save of it, which failed, and
    /// why it did, until one works ([`TimegrapherApp::save_error`]).
    pub(super) save_said: Option<(String, String)>,
    /// The window closes once nothing is being written
    /// ([`TimegrapherApp::closes_after_save`]).
    pub(super) close_after_save: bool,
    /// The question at Quit was answered for this bench, so it isn't asked
    /// again ([`TimegrapherApp::quit_asks_next`]): whether what it holds may
    /// go. Not once saved, as it may hear more while others are asked about.
    pub(super) quit_answered: Option<bool>,
    /// Don't Wait was pressed for a run still being read again, while the
    /// question it was pressed in is up (#4087).
    pub(super) no_wait: bool,
    /// The beat rate picked and let go in the question that is up, while the
    /// take is back at the one it was saved with for its run (#4498).
    pub(super) let_go_bph: Option<Option<u32>>,
    /// The recording whose sound the user said may go, by its folder, and
    /// whether its take was known gone then (#3897;
    /// [`TimegrapherApp::may_let_go`]).
    pub(super) let_go: Option<(std::path::PathBuf, bool)>,
    /// What was asked while a take's save into its folder was written.
    pub(super) after_save: Vec<take_io::AfterSave>,
    /// Kept as its analysis alone: the 2 s profiles in its sound's place.
    pub(super) no_sound: Option<Vec<analysis_take::StretchProfiles>>,
    /// Where this session's analysis was last kept without its sound, and
    /// the seconds of sound it covers. The sound itself stays unsaved.
    pub(super) analysis_kept_to: Option<(PathBuf, f64)>,
}

impl Default for Keeping {
    fn default() -> Self {
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self {
            keep_after_form: false,
            add_after_form: false,
            keep_back: None,
            take_keep: None,
            take_add: None,
            positions_json: None,
            library_move_ask: None,
            move_refused: false,
            save_dir: home.join("Timegrapher recordings").display().to_string(),
            open_ask: None,
            opened_path: String::new(),
            take_picked: None,
            open_note: None,
            analysis_save: None,
            saving: None,
            copied: Arc::default(),
            stream_wait: None,
            test_kept: None,
            save_said: None,
            close_after_save: false,
            quit_answered: None,
            no_wait: false,
            let_go_bph: None,
            let_go: None,
            after_save: Vec::new(),
            no_sound: None,
            analysis_kept_to: None,
        }
    }
}

impl Keeping {
    /// How far the save being written is: bytes copied, and all of them.
    pub(super) fn save_so_far(&self) -> Option<(u64, u64)> {
        self.saving.as_ref().map(|_| self.copied.so_far())
    }
}

impl TimegrapherApp {
    /// Fill a new watch `w` with the take on show's calibre, beat rate and
    /// lift angle, as Open Recording's New Watch… does (#2122): a figure
    /// the calibre gives stays the calibre's, and a lift only assumed is
    /// left unset, as there.
    pub(super) fn fill_from_take(&self, w: &mut library::Watch) {
        let take = &self.bench.take;
        let lift = self.lift_known().then_some(take.lift_deg);
        (w.bph, w.lift) = self.cal.own_settings(&take.calibre, take.bph, lift);
        w.calibre = Some(take.calibre.clone());
    }
}
