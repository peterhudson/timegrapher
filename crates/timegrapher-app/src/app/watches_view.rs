//! The Watches view's own state: which view fills the window, the watch
//! picked, the list's search and order, the details form, the take
//! questions, and the readings and thumbnails it shows (#1988).

use super::*;

/// The Watches view's state. One for the whole app, beside the benches.
pub(super) struct WatchesView {
    /// Which view fills the window. The app always opens on the Bench.
    pub(super) view: View,
    /// Find in Watches… asked for the search field's focus.
    pub(super) watch_search_focus: bool,
    /// The watch the New Watch form adds goes on the microphone, as the
    /// Watch line picks it: New Watch… there opened the form.
    pub(super) new_watch_on_mic: bool,
    /// The Watches view: the watch picked (its id), the list's search,
    /// order, and the details form.
    pub(super) watch_open: Option<String>,
    /// The pane shows Unsorted's takes instead of the list.
    pub(super) unsorted_open: bool,
    /// A page only looked at while the bench on show listens, or holds a take
    /// not saved or a test set up (#3489, #3565, #3577), shown instead of what is
    /// picked. Any pick ends it.
    pub(super) looking_at: Option<Picked>,
    /// The list shown over the watch picked, or Unsorted, by ‹ All
    /// Watches: kept with what was picked then, so picking anything else
    /// shows that instead. Its row is marked in the list.
    pub(super) list_for: Option<Picked>,
    /// Unsorted Takes was picked with readings on show: the Quick Listen
    /// settings wait for the next Listen, so the readings keep theirs.
    pub(super) quick_defaults: bool,
    pub(super) watch_search: String,
    pub(super) watch_sort: watches::Sort,
    /// The added field the list shows under each watch's name, by its
    /// label; none, the calibre.
    pub(super) watch_list_shows: Option<String>,
    /// The Watches view was wide enough last frame for the list and the
    /// watch side by side.
    pub(super) watches_wide: bool,
    pub(super) watch_form: Option<watches::Form>,
    /// A question about a take (Delete, Keep Analysis Only, Add to
    /// a Watch), and the take being kept as its analysis in the background.
    pub(super) take_ask: Option<watches::Ask>,
    /// A Keep Analysis Only waiting for what its take lacks to be saved
    /// into it (#3983).
    pub(super) keep_waiting: Option<watches::Ask>,
    /// The rows picked where there are several, the last one clicked first,
    /// with the watch they are of (#1866, [`TimegrapherApp::rows_picked`]).
    pub(super) several: (String, Vec<PathBuf>),
    /// The watch reports being made (#1866).
    pub(super) reports: Vec<watch_reports::Making>,
    /// The note of the take picked, where no tab has the take (#4832).
    pub(super) note: notes_pane::Note,
    /// Note… was pressed: the note's box takes the keyboard.
    pub(super) note_asked: bool,
    /// The take Add Photos… was pressed for, while its dialog is open.
    pub(super) photos_for: Option<std::path::PathBuf>,
    /// The takes asked to move while they were saved or read, each with
    /// the last watch asked for (by its id): moved once that ends (#3311,
    /// #3678).
    pub(super) moves_waiting: Vec<(std::path::PathBuf, String)>,
    /// The same for the takes Keep in a Watch files: these have the watch's
    /// settings already (#4300).
    pub(super) filings_waiting: Vec<(std::path::PathBuf, String)>,
    /// The takes' own readings the Watches list shows, worked out on a
    /// thread of their own.
    pub(super) take_readings: watches::TakeReadings,
    /// The watches' photos as thumbnails, read in the background.
    pub(super) thumbs: photos::Thumbs,
    /// What was picked to show where a page's columns don't all fit: any
    /// other page opens on its takes.
    pub(super) side: Option<(Picked, Side)>,
    /// Details stood beside the takes last frame.
    pub(super) details_beside: bool,
    /// So did the picked take's note.
    pub(super) note_beside: bool,
    /// Words typed in a watch's boxes and not yet in its file.
    pub(super) typed: Vec<watch_details::Typed>,
    /// Settings was opened to change the fields: their group is brought
    /// into view.
    pub(super) fields_asked: bool,
    /// The name being typed for a field of the user's own.
    pub(super) own_field: Option<String>,
    /// Why the last change to the list of fields wasn't made.
    pub(super) fields_refused: Option<String>,
    /// Watches view groups folded down to their caption.
    pub(super) folded: std::collections::BTreeSet<String>,
    /// The plan runs whose takes the Takes table shows under their row
    /// (A8), by run id: in memory only, never kept.
    pub(super) plans_open: std::collections::BTreeSet<String>,
}

impl Default for WatchesView {
    fn default() -> Self {
        Self {
            view: View::Bench,
            watch_search_focus: false,
            new_watch_on_mic: false,
            watch_open: None,
            unsorted_open: false,
            looking_at: None,
            list_for: None,
            quick_defaults: false,
            watch_search: String::new(),
            watch_sort: watches::Sort::default(),
            watch_list_shows: None,
            watches_wide: true,
            watch_form: None,
            take_ask: None,
            keep_waiting: None,
            several: Default::default(),
            reports: Vec::new(),
            note: notes_pane::Note::default(),
            note_asked: false,
            photos_for: None,
            moves_waiting: Vec::new(),
            filings_waiting: Vec::new(),
            take_readings: watches::TakeReadings::default(),
            thumbs: Default::default(),
            side: None,
            details_beside: false,
            note_beside: false,
            typed: Vec::new(),
            fields_asked: false,
            own_field: None,
            fields_refused: None,
            folded: Default::default(),
            plans_open: Default::default(),
        }
    }
}

/// A column of a watch's page, which takes turns with the others where they
/// don't all fit (#4833).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Side {
    Details,
    Takes,
    Note,
}

/// What the Watches view has picked: a watch (its id), Unsorted Takes,
/// or neither, as [`WatchesView::watch_open`] and
/// [`WatchesView::unsorted_open`] hold it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Picked {
    pub(super) watch: Option<String>,
    pub(super) unsorted: bool,
}

impl Picked {
    /// The watch `id`.
    pub(super) fn watch(id: String) -> Self {
        Self {
            watch: Some(id),
            unsorted: false,
        }
    }

    /// Unsorted Takes, with no watch.
    pub(super) const UNSORTED: Picked = Picked {
        watch: None,
        unsorted: true,
    };

    /// No watch, nor Unsorted Takes: a recording opened where it is.
    pub(super) const NOTHING: Picked = Picked {
        watch: None,
        unsorted: false,
    };
}

impl WatchesView {
    /// What is picked now.
    pub(super) fn picked(&self) -> Picked {
        Picked {
            watch: self.watch_open.clone(),
            unsorted: self.unsorted_open,
        }
    }

    /// What the Watches view shows: what is picked for the Bench, or the
    /// page looked at while it listens.
    pub(super) fn shown(&self) -> Picked {
        self.looking_at.clone().unwrap_or_else(|| self.picked())
    }

    /// Show `p`'s page, what is picked for the Bench left as it is.
    pub(super) fn look_at(&mut self, p: Picked) {
        self.list_for = None;
        self.looking_at = (!self.is_picked(&p)).then_some(p);
    }

    /// Whether `p` is what is picked now.
    pub(super) fn is_picked(&self, p: &Picked) -> bool {
        p.watch == self.watch_open && p.unsorted == self.unsorted_open
    }

    /// Pick `p` for the Bench: every pick ends the page looked at.
    pub(super) fn pick(&mut self, p: Picked) {
        self.looking_at = None;
        self.pick_again(p);
    }

    /// Pick `p` for the Bench, the page on show left as it is.
    pub(super) fn pick_behind(&mut self, p: Picked) {
        let page = self.shown();
        self.pick_again(p);
        self.looking_at = (!self.is_picked(&page)).then_some(page);
    }

    /// Pick `p` again, as benches are swapped.
    pub(super) fn pick_again(&mut self, p: Picked) {
        self.watch_open = p.watch;
        self.unsorted_open = p.unsorted;
    }
}
