//! Starting a take on a free station from Watches (#1862, M9).
//!
//! The Watches view's pick is the bench on show's. While that bench
//! listens, a watch clicked in the list only shows its page (#3489); New
//! Take pressed there, or on a take's own tab, picks the watch on the
//! first free station and starts there. With several stations, Power Reserve Test asks which free
//! station to use, then opens that station's tab.
//!
//! A station is free when its bench neither listens nor reads a take and
//! it has a microphone picked (the only station may listen to the
//! System Default). One app-wide order: the
//! bench on show's station, then the stations with a tab in tab order,
//! then the rest in station order.

use super::*;

/// Why New Take is greyed with several stations and none free.
pub(super) const EVERY_STATION_BUSY: &str =
    "No station is free. Stop a take, or pick a microphone in +.";

/// The Power Reserve Test's question, over its list of stations.
pub(super) const WHICH_STATION: &str = "Which station?";

/// One station in the Power Reserve Test's question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StationRow {
    /// Where the station sits in the list.
    pub(super) station: usize,
    /// Its name as shown.
    pub(super) title: String,
    /// Its microphone, as its menu names it.
    pub(super) mic: String,
    /// Why it can't take the test now, if it can't: the row is greyed.
    pub(super) busy: Option<String>,
}

impl TimegrapherApp {
    /// The bench listening for station `s`, in tab order, if it has one.
    fn tab_of_station(&self, s: usize) -> Option<usize> {
        (0..self.bench_count()).find(|&i| self.bench_at(i).listens_for(s))
    }

    /// A test set up on bench `i` (in tab order), waiting for Start Test,
    /// when that bench isn't on show: its watch is that test's (Walter
    /// 194). The bench on show's own set-up test is New Take's to replace,
    /// as with one station.
    fn set_up_elsewhere(&self, i: usize) -> Option<NewTake> {
        let b = self.bench_at(i);
        b.test
            .test_ready
            .filter(|_| i != self.shown_at && !b.running())
    }

    /// Why station `s` can't take a new take now, if it can't: its bench
    /// listens or reads a take, or, not on show, has a test set up; or it
    /// has no microphone picked (its menu asks for one), tab or not. The
    /// only station listens to the System Default with none picked.
    pub(super) fn station_busy(&self, s: usize) -> Option<String> {
        let title = self.station_title(s);
        let tab = self.tab_of_station(s);
        let set_up = tab.and_then(|i| self.set_up_elsewhere(i));
        match tab.map(|i| self.bench_at(i)) {
            Some(b) if b.running() => Some(format!("{title} is listening.")),
            Some(b) if b.recording.batch.is_some() => Some(format!("{title} is reading a take.")),
            // Between its steps too, when it doesn't listen (#3487).
            Some(b) if b.plan_running_at(plan_run::plan_clock()) => {
                Some(format!("{title} is running a test plan."))
            }
            _ if set_up.is_some() => {
                let test = set_up.map_or("", test_name);
                Some(format!("{title} has a {test} set up."))
            }
            _ if (self.shown_station() != Some(s) || self.stations.len() > 1)
                && self.mic_label(s) == stations::CHOOSE_MIC =>
            {
                Some(format!(
                    "{title} has no microphone. Pick one in Settings › Stations."
                ))
            }
            _ => None,
        }
    }

    /// The free stations ([`Self::station_busy`] is None), the bench on
    /// show's first, then those with a tab in tab order, then the rest in
    /// station order.
    pub(super) fn free_stations(&self) -> Vec<usize> {
        let tabbed = (0..self.bench_count())
            .filter(|&i| i != self.shown_at)
            .map(|i| self.bench_at(i))
            .filter(|b| !b.take_only)
            .map(|b| b.station);
        let rest = (0..self.stations.len()).filter(|&s| self.tab_of_station(s).is_none());
        let mut order: Vec<usize> = self.shown_station().into_iter().collect();
        order.extend(tabbed.chain(rest));
        order.retain(|&s| self.station_busy(s).is_none());
        order
    }

    /// Show station `s`'s bench, adding its tab first if it has none. The
    /// view stays as it is.
    pub(super) fn show_station(&mut self, s: usize) {
        if let Some(i) = self.tab_of_station(s).or_else(|| self.add_bench(s)) {
            self.show_bench(i);
        }
    }

    /// The words for the watch `id` when a station has it: its bench
    /// listens to it, or, not on show, has a test of it set up, or runs a
    /// plan on it, waiting between its steps too (#3647). The bench on
    /// show counts unless `others` (only other benches).
    fn listening_words(&self, id: &str, others: bool) -> Option<String> {
        let now = plan_run::plan_clock();
        (0..self.bench_count())
            .filter(|&i| !(others && i == self.shown_at))
            .find_map(|i| {
                let b = self.bench_at(i);
                let picked = match i == self.shown_at {
                    true => self.watches_view.watch_open.as_deref(),
                    false => b.picked.watch.as_deref(),
                };
                let picked = !b.take_only && picked == Some(id);
                let title = self.station_title(b.station);
                if picked && b.running() {
                    return Some(format!("{title} is listening to this watch."));
                }
                if let Some(kind) = self.set_up_elsewhere(i).filter(|_| picked) {
                    let test = test_name(kind);
                    return Some(format!("{title} has a {test} set up for this watch."));
                }
                // The run's own watch: a take of another may be open there.
                (b.plan_running_at(now) && self.plan_watch(b).as_deref() == Some(id))
                    .then(|| format!("{title} is running a test plan on this watch."))
            })
    }

    /// Why the bench on show can't listen to the watch picked on it:
    /// another station has it ([`Self::listening_words`]), in the Watches
    /// page's words. One watch, one station listening (#3109).
    pub(super) fn watch_taken_why(&self) -> Option<String> {
        self.taken_why(self.watches_view.watch_open.as_deref()?)
    }

    /// [`Self::watch_taken_why`] for the watch `id`: why a Quick Listen
    /// still heard here can't be kept in it (#3451).
    pub(super) fn taken_why(&self, id: &str) -> Option<String> {
        self.listening_words(id, true)
    }

    /// Whether the status bar still gives [`Self::taken_why`]'s words for
    /// a watch: they answered a pick refused, so go once one is taken or
    /// another bench shows.
    pub(super) fn says_taken(&self) -> bool {
        let (Ok(Some(l)), Some((m, _))) = (&self.library, &self.message) else {
            return false;
        };
        (l.watches.iter()).any(|e| self.taken_why(&e.watch.id).as_ref() == Some(m))
    }

    /// The Unsorted Takes row clicked in the Watches list: picked, or,
    /// while the bench on show listens or is a take's own tab, its page
    /// only shown, as a watch's is in [`Self::list_pick`]. A take from
    /// outside the Watches folder only looks here too: with a watch picked
    /// for it, [`Self::pick_unsorted`] would put it away (#3454).
    pub(super) fn unsorted_clicked(&mut self) {
        if self.running() || self.bench.take_only || self.holds_watchs() {
            return self.watches_view.look_at(watches_view::Picked::UNSORTED);
        }
        self.pick_unsorted();
    }

    /// Why New Take's buttons are greyed, said beside its title. With no
    /// station free: on a take's own tab, its refusal, which points to +;
    /// with one station, the Bench's busy words, or the station's own
    /// between a plan's steps (#3487); else that every station is busy.
    /// Then a watch some station already has.
    pub(super) fn new_take_why(&self) -> Option<String> {
        if self.free_stations().is_empty() {
            let one = self.shown_station().filter(|_| self.stations.len() < 2);
            let why = (self.mic_refused())
                .or_else(|| one.and_then(|_| self.watches_busy()))
                .map(str::to_string)
                .or_else(|| one.and_then(|s| self.station_busy(s)));
            return why.or_else(|| Some(EVERY_STATION_BUSY.to_string()));
        }
        self.listening_words(self.watches_view.shown().watch.as_deref()?, false)
    }

    /// With several stations, the station New Take starts on, said beside
    /// its title: its name and microphone.
    pub(super) fn new_take_on_words(&self) -> Option<String> {
        if self.stations.len() < 2 {
            return None;
        }
        let s = *self.free_stations().first()?;
        Some(format!(
            "On {} · {}",
            self.station_title(s),
            self.mic_label(s)
        ))
    }

    /// Whether Power Reserve Test and Test Plan ask which station
    /// ([`asks_station`]): there are several.
    pub(super) fn reserve_asks(&self) -> bool {
        self.stations.len() > 1
    }

    /// The Power Reserve Test's question: each station in station order,
    /// named with its microphone, greyed with why where it isn't free.
    pub(super) fn station_rows(&self) -> Vec<StationRow> {
        (0..self.stations.len())
            .map(|s| StationRow {
                station: s,
                title: self.station_title(s),
                mic: self.mic_label(s),
                busy: self.station_busy(s),
            })
            .collect()
    }

    /// New Take's `kind` pressed in the Watches view, on station `s`, or
    /// the first free one: that station's bench shows, with the watch
    /// picked on it, then the take starts as the Bench's New Take starts
    /// it. Picking the watch there may ask first about that bench's take;
    /// the take waits for another press.
    pub(super) fn new_take_on(&mut self, kind: NewTake, s: Option<usize>) {
        let Some(s) = s.or_else(|| self.free_stations().first().copied()) else {
            // None free: a take's own tab says why, as every way to
            // listen does there.
            self.refuse_mic();
            return;
        };
        if self.station_busy(s).is_some() {
            return;
        }
        // The page on show, picked before the bench on show or not.
        let p = self.watches_view.shown();
        if self.shown_station() != Some(s) {
            self.show_station(s);
        }
        // A take not saved is asked about, and saved, before the page's
        // watch is picked: never filed in it (#3565).
        if let Some(id) = p
            .watch
            .as_ref()
            .filter(|id| self.unsaved_held() && self.watches_view.watch_open.as_ref() != Some(*id))
        {
            if self.line_pick_asks() {
                self.confirm = Some(Confirm::PageTake(kind, id.clone()));
                return;
            }
            return self.page_take(kind, id.clone());
        }
        if !self.pick_shown(p) {
            return;
        }
        self.watches_view.view = View::Bench;
        self.new_take(kind, false);
    }

    /// Put the take on the Bench away, pick the watch `id` and start its
    /// new take, `kind`, all asked about before.
    pub(super) fn page_take(&mut self, kind: NewTake, id: String) {
        self.line_pick(Some(id), true);
        self.watches_view.view = View::Bench;
        self.new_take(kind, true);
    }

    /// Whether the Bench holds what is a watch's: a plan running, waiting
    /// between its steps too (#3642), or, the watch's picked, a test or
    /// plan set up and waiting for Start, or a take not saved. A click in
    /// Watches leaves it that watch's (#3577).
    pub(super) fn holds_watchs(&self) -> bool {
        self.plan_running()
            || self.open_watch().is_some() && (self.ready_test().is_some() || self.unsaved_held())
    }

    /// Pick `p` as a question is answered or a copy ends, or only show its
    /// page when a plan's step has begun meanwhile: its take stays its own
    /// watch's (#3642).
    pub(super) fn pick_answered(&mut self, p: watches_view::Picked) {
        match self.plan_step_under_way().is_some() {
            true => self.watches_view.look_at(p),
            false => self.watches_view.pick(p),
        }
    }

    /// Whether the Bench holds sound heard here and not saved: a click in
    /// Watches only looks, so it is never named after, or filed in, a
    /// watch looked at (#3565).
    pub(super) fn unsaved_held(&self) -> bool {
        self.bench.session.mic()
            && self.bench.session.recorder.is_some()
            && self.bench.session.saved_to().is_none()
    }

    /// Whether the sound heard here is a Quick Listen's, which only Save
    /// keeps: begun as one, or, once Unsorted Takes is clicked (#3917),
    /// no watch's, picked now or when it was heard, and no test's.
    pub(super) fn holds_quick_listen(&self) -> bool {
        let test = self.bench.test.guided.is_some() || self.bench.test.reserve.is_some();
        self.bench.recording.quick_listen
            || self.bench.session.mic()
                && self.bench.session.recorder.is_some()
                && self.open_watch().is_none()
                && self.bench.take.watch.is_empty()
                && !test
    }

    /// Pick `p`, the page the Watches view shows, on the bench on show,
    /// unless it is already. Nothing shown (no watch, not Unsorted) leaves
    /// the bench's own pick. Returns whether the bench may go on: not
    /// while a question about the take on show waits.
    pub(super) fn pick_shown(&mut self, p: watches_view::Picked) -> bool {
        if self.watches_view.is_picked(&p) || (p.watch.is_none() && !p.unsorted) {
            return true;
        }
        match &p.watch {
            Some(id) => self.pick_watch(id),
            None => self.pick_unsorted(),
        }
        self.watches_view.is_picked(&p)
    }
}

/// A test's name as its New Take button reads ([`NEW_TAKES`]).
fn test_name(kind: NewTake) -> &'static str {
    NEW_TAKES.iter().find(|t| t.0 == kind).map_or("", |t| t.1)
}

/// Whether New Take's `kind` asks which station, with several: the long
/// tests, Power Reserve Test and Test Plan (A8: a plan needs the station
/// with the stand, often not the first free one).
pub(super) fn asks_station(kind: NewTake) -> bool {
    matches!(kind, NewTake::PowerReserve | NewTake::TestPlan)
}

/// A free station's hover in [`station_menu`]: what picking it does.
pub(super) fn station_hover(title: &str, kind: NewTake) -> String {
    format!(
        "Open {title}'s tab and set the {} up there",
        test_name(kind)
    )
}

/// The question of New Take's `kind` ([`asks_station`]) as a menu: each
/// station's row, greyed with why where it isn't free. Returns the
/// station picked.
pub(super) fn station_menu(ui: &mut egui::Ui, rows: &[StationRow], kind: NewTake) -> Option<usize> {
    ui.weak(WHICH_STATION);
    let mut picked = None;
    for row in rows {
        let label = format!("{} · {}", row.title, row.mic);
        let r = ui.add_enabled(row.busy.is_none(), egui::Button::new(label));
        let r = match &row.busy {
            None => r.on_hover_text(station_hover(&row.title, kind)),
            Some(why) => r.on_disabled_hover_text(why),
        };
        if r.clicked() {
            picked = Some(row.station);
        }
    }
    picked
}
