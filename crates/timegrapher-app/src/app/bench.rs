//! One bench: the recording, what the take is read with, the guided
//! test, the take's readings, how its panes look and what of it is kept.
//! Bench tabs (#1862) hold one of these each.
//!
//! The app holds several (#1862, M6): the one on show is
//! `TimegrapherApp::bench`, which every pane, menu and dialog reads; the
//! others wait in `hidden`. Work for a hidden bench (taking its sound in,
//! following its test, its part of a guard) runs with it swapped in for
//! the one on show ([`TimegrapherApp::with_bench`]), so every bench goes
//! through the same code. A hidden bench draws nothing and reads no pane
//! (#1830).

use super::*;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};

/// Why a take's own tab doesn't listen, said where a way to listen is
/// greyed or refused on it (Hugh 157).
pub(super) const TAKE_TAB_LISTENS_NOT: &str =
    "This tab shows a take and has no microphone. To listen, pick a station's tab or a \
     microphone in +.";

/// Everything that belongs to the take on one bench.
pub(super) struct Bench {
    /// How the strip and charts look and follow.
    pub(super) panes_view: pane_view::PaneView,
    /// The guided tests for this bench.
    pub(super) test: guided_test::GuidedTest,
    /// The take's readings and the runs in the background that read them.
    pub(super) results: results::Results,
    /// What the take on show is read with: the watch, its beat rate and
    /// lift, the positions, masks and clock, and what its readings rest on.
    pub(super) take: take_settings::TakeSettings,
    /// Keeping and saving the take on show: kept sounds, Keep in a
    /// Watch…, saves under way, opening and the crash note.
    pub(super) keeping: keeping::Keeping,
    /// The recording on this bench: the input and its meter, listening,
    /// the live analyser, the file read and the input's clock.
    pub(super) recording: recording::Recording,
    /// The words and photos on the take (#4832).
    pub(super) note: notes_pane::Note,
    /// Listening, paused, the positions and settling, the kept sound and
    /// what of it is saved.
    pub(super) session: Session,
    /// The beats of the take listening, read for Stop With No Beat.
    pub(super) no_beat: no_beat_stop::Watch,
    /// For a bench not on show, what the Watches view had picked when it
    /// was last on show: the watch its take is of, which its saves go
    /// into. The bench on show's is the Watches view's own
    /// (`WatchesView::picked`); this is put there when it shows.
    pub(super) picked: watches_view::Picked,
    /// The station this bench listens for, in the app's list of stations
    /// (#1862, #3030). On a take's own tab ([`Self::take_only`]) it is 0
    /// and stands for no station: nothing reads it as the bench's.
    pub(super) station: usize,
    /// A bench opened on a take alone, from "+" › Open a Take… (#1862,
    /// M8b): it shows the take and belongs to no station. It never opens
    /// a microphone ([`TimegrapherApp::mic_refused`]), no station counts
    /// it as its bench, and closing it keeps nothing for a station.
    pub(super) take_only: bool,
    /// Which of the take tabs opened since the start this is, from 1, for
    /// a message to know it by ([`tabs::TabOf`]); 0 on a station's.
    pub(super) take_tab: u64,
    /// On a take's own tab until its take first shows: the tab and view
    /// shown before it opened, to go back to if the open fails or is
    /// called off. A take tab with no take goes whenever it is let go
    /// ([`TimegrapherApp::take_tab_settled`]).
    pub(super) back_to: Option<(usize, View)>,
    /// Why what listened here stopped by itself, and whether that is an
    /// error: on its own tab's status bar until something is said or done
    /// here, whatever other tabs say (#4372,
    /// [`TimegrapherApp::message_here`]).
    pub(super) stopped_why: Option<(String, bool)>,
}

/// What each bench has its own of and the settings keep one of, as the user
/// last set it, on whichever tab that was (#4492,
/// [`TimegrapherApp::choices`]).
#[derive(Clone)]
pub(super) struct Choices {
    pub(super) average_s: f64,
    pub(super) settle_s: f64,
    pub(super) measure_s: f64,
    pub(super) ten_positions: bool,
    pub(super) reserve_positions: RunDownPositions,
    pub(super) test_positions: RunDownPositions,
    pub(super) test_sphere: Option<timegrapher_core::sphere::SphereSize>,
}

impl Bench {
    /// Whether this bench is listening to an input or playing a recording.
    pub(super) fn running(&self) -> bool {
        self.recording.capture.is_some()
    }

    /// Whether a plan runs on this bench at `now`: started, not stopped,
    /// with a step to come or under way.
    pub(super) fn plan_running_at(&self, now: f64) -> bool {
        (self.test.plan_run.as_ref()).is_some_and(|r| r.runs_at(now))
    }

    /// The take this bench shows, opened from disk and read whole
    /// ([`TimegrapherApp::take_on_show`]).
    pub(super) fn take_on_show(&self) -> Option<PathBuf> {
        (matches!(
            self.session.state(),
            session::State::Analysing | session::State::Analysed
        ) && !self.keeping.opened_path.is_empty())
        .then(|| PathBuf::from(&self.keeping.opened_path))
    }

    /// The recording opened on this bench whose read failed, so nothing of
    /// it shows, until another beat rate reads it again (#4061).
    pub(super) fn take_not_read(&self) -> Option<PathBuf> {
        (self.recording.input == Input::File
            && !self.keeping.opened_path.is_empty()
            && self.session.state() == session::State::Idle)
            .then(|| PathBuf::from(&self.keeping.opened_path))
    }

    /// The take this bench's session saved into
    /// ([`TimegrapherApp::take_held`]).
    pub(super) fn take_held(&self) -> Option<PathBuf> {
        self.session.saved_to().map(Path::to_path_buf)
    }

    /// The take this bench shows, saves into or is writing now, where it is the take at
    /// `path` ([`timegrapher_core::take_path::shares_marks`]), or the one
    /// take in the folder there, as opening it finds it ([`take_folder`]).
    pub(super) fn has_take(&self, path: &Path) -> Option<PathBuf> {
        let path = &take_folder(path).unwrap_or_else(|_| path.to_path_buf());
        let writing = self.keeping.saving.as_ref().map(|s| s.dest.clone());
        let takes = [self.take_on_show(), self.take_held(), writing];
        let mut takes = takes.into_iter().flatten();
        takes.find(|t| timegrapher_core::take_path::shares_marks(t, path))
    }

    /// A bench listening to `device`, or reading `file`.
    pub(super) fn new(device: Option<String>, file: Option<&PathBuf>) -> Self {
        Bench {
            panes_view: pane_view::PaneView::default(),
            test: guided_test::GuidedTest::default(),
            results: results::Results::default(),
            take: take_settings::TakeSettings::default(),
            keeping: keeping::Keeping::default(),
            recording: recording::Recording {
                input: if file.is_some() {
                    Input::File
                } else {
                    Input::Microphone
                },
                device,
                file_path: file
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                ..Default::default()
            },
            session: Session::default(),
            note: Default::default(),
            no_beat: Default::default(),
            picked: watches_view::Picked {
                watch: None,
                unsorted: false,
            },
            station: 0,
            take_only: false,
            take_tab: 0,
            back_to: None,
            stopped_why: None,
        }
    }

    /// The bench listening for station `i`: a take's own tab never is.
    pub(super) fn listens_for(&self, i: usize) -> bool {
        !self.take_only && self.station == i
    }
}

impl TimegrapherApp {
    /// How many benches the app holds, the one on show among them.
    pub(super) fn bench_count(&self) -> usize {
        self.hidden.len() + 1
    }

    /// Where `i` (in tab order, not the one on show) sits in `hidden`.
    pub(super) fn hidden_index(&self, i: usize) -> usize {
        match i < self.shown_at {
            true => i,
            false => i - 1,
        }
    }

    /// Run `f` with bench `i` (in tab order) as the bench, as though it
    /// were on show, and put it back after: what `f` does is that bench's.
    /// `f` works on that bench alone and never turns to another through
    /// this. None when there is no bench `i`.
    pub(super) fn with_bench<R>(&mut self, i: usize, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if i >= self.bench_count() {
            return None;
        }
        if i == self.shown_at {
            return Some(f(self));
        }
        // A pick made on that bench doesn't end the page looked at here.
        let page = self.watches_view.looking_at.take();
        let h = self.hidden_index(i);
        self.swap_bench(h);
        // Put back through a crash too, or the wrong take is on show (#3755).
        let r = catch_unwind(AssertUnwindSafe(|| f(self)));
        self.swap_bench(h);
        self.watches_view.looking_at = page;
        Some(r.unwrap_or_else(|crash| resume_unwind(crash)))
    }

    /// Swap `hidden[h]` with the bench on show, and with it what the
    /// Watches view has picked, which is the bench on show's: each bench's
    /// saves go into the watch it was picked for, never the one another
    /// bench has picked (Felix 35 on #3040).
    fn swap_bench(&mut self, h: usize) {
        std::mem::swap(&mut self.bench, &mut self.hidden[h]);
        let was = self.watches_view.picked();
        self.watches_view.pick_again(self.bench.picked.clone());
        self.hidden[h].picked = was;
    }

    /// The first answer `f` gives for any bench, the one on show first.
    pub(super) fn any_bench<R>(&mut self, mut f: impl FnMut(&mut Self) -> Option<R>) -> Option<R> {
        let shown = self.shown_at;
        f(self).or_else(|| {
            (0..self.bench_count())
                .filter(|&i| i != shown)
                .find_map(|i| self.with_bench(i, &mut f).flatten())
        })
    }

    /// Every bench, the one on show first.
    pub(super) fn benches(&self) -> impl Iterator<Item = &Bench> {
        std::iter::once(&self.bench).chain(&self.hidden)
    }

    /// Whether any bench is listening to an input or playing a recording.
    pub(crate) fn any_running(&self) -> bool {
        self.benches().any(Bench::running)
    }

    /// The bench listening for station `i`, if one is.
    pub(super) fn bench_of_station(&self, i: usize) -> Option<&Bench> {
        self.benches().find(|b| b.listens_for(i))
    }

    /// Station `i`'s microphone, to change: the one picked on the bench
    /// listening for it, else the one the station keeps.
    pub(super) fn station_mic_mut(&mut self, i: usize) -> &mut Option<String> {
        let bench = std::iter::once(&mut self.bench).chain(&mut self.hidden);
        match bench.into_iter().find(|b| b.listens_for(i)) {
            Some(b) => &mut b.recording.device,
            None => &mut self.stations[i].mic,
        }
    }

    /// Station `i`'s microphone: the one picked on the bench listening for
    /// it, else the one the station keeps.
    pub(super) fn mic_of_station(&self, i: usize) -> Option<&str> {
        match self.bench_of_station(i) {
            Some(b) => b.recording.device.as_deref(),
            None => self.stations[i].mic.as_deref(),
        }
    }

    /// Whether a bench listens for station `i`.
    pub(super) fn station_has_bench(&self, i: usize) -> bool {
        self.bench_of_station(i).is_some()
    }

    /// A station removed from the list at `i`: every bench after it moves
    /// down one, and so does a message's; one of the station gone names none.
    pub(super) fn station_removed(&mut self, i: usize) {
        let of_station = |f: &mut tabs::TabOf| f.take.is_none() && f.station == i;
        self.message_from.take_if(of_station);
        if let Some(f) = self.message_from.as_mut().filter(|f| f.station > i) {
            f.station -= 1;
        }
        for b in std::iter::once(&mut self.bench).chain(&mut self.hidden) {
            if b.station > i {
                b.station -= 1;
            }
        }
    }

    /// A new bench, last in tab order and not shown, listening for
    /// `station` on its microphone, with the choices set now
    /// ([`Self::choices`]). Its panes are laid out and shown as the
    /// station's bench last had them, kept in the settings; for a station
    /// that never had a bench, as a copy of the bench on show's (#1862,
    /// M7). Returns where it sits. None when there is no such station or a
    /// bench already listens for it: one station, one bench.
    pub(super) fn add_bench(&mut self, station: usize) -> Option<usize> {
        if station >= self.stations.len() || self.station_has_bench(station) {
            return None;
        }
        let mut b = Bench::new(self.stations[station].mic.clone(), None);
        b.recording.devices_listed = self.bench.recording.devices_listed;
        b.recording.all_inputs = self.bench.recording.all_inputs;
        b.station = station;
        b.panes_view = pane_view::PaneView::from_kept(
            self.stations[station]
                .panes
                .clone()
                .unwrap_or_else(|| self.bench.panes_view.kept()),
        );
        let i = self.push_bench(b);
        applog::info(&format!("bench added for {}", self.station_title(station)));
        Some(i)
    }

    /// Put `b` last in tab order, not shown, with the choices set now
    /// ([`Self::choices`]). Returns where it sits.
    fn push_bench(&mut self, mut b: Bench) -> usize {
        let set = self.choices();
        b.session.set_settle_s(set.settle_s);
        b.test.guided_measure_s = set.measure_s;
        b.test.ten_positions = set.ten_positions;
        b.test.reserve_positions = set.reserve_positions;
        b.test.test_positions = set.test_positions;
        b.test.test_sphere = set.test_sphere;
        self.hidden.push(b);
        let i = self.bench_count() - 1;
        self.with_bench(i, |a| a.set_average(set.average_s));
        i
    }

    /// The choices as the bench on show has them, a plan's step's own
    /// never among them.
    pub(super) fn choices_here(&self) -> Choices {
        let (settle_s, measure_s) = self.plan_timings();
        Choices {
            average_s: self.bench.take.average_s,
            settle_s,
            measure_s,
            ten_positions: self.own_ten(),
            reserve_positions: self.bench.test.reserve_positions.clone(),
            test_positions: self.bench.test.test_positions.clone(),
            test_sphere: self.bench.test.test_sphere,
        }
    }

    /// The choices the settings keep and a new bench starts with: each as
    /// the bench on show has it where it was changed there since last looked
    /// at, else as last set, on any bench ([`Self::choices_before`]).
    pub(super) fn choices(&self) -> Choices {
        fn set<T: PartialEq>(here: T, came: T, before: T) -> T {
            if here == came {
                before
            } else {
                here
            }
        }
        let here = self.choices_here();
        let Some((before, came)) = self.choices_before.clone() else {
            return here;
        };
        Choices {
            average_s: set(here.average_s, came.average_s, before.average_s),
            settle_s: set(here.settle_s, came.settle_s, before.settle_s),
            measure_s: set(here.measure_s, came.measure_s, before.measure_s),
            ten_positions: set(here.ten_positions, came.ten_positions, before.ten_positions),
            reserve_positions: set(
                here.reserve_positions,
                came.reserve_positions,
                before.reserve_positions,
            ),
            test_positions: set(
                here.test_positions,
                came.test_positions,
                before.test_positions,
            ),
            test_sphere: set(here.test_sphere, came.test_sphere, before.test_sphere),
        }
    }

    /// A new bench for a take's own tab ([`Bench::take_only`]), to open
    /// `take` in, last in tab order and not shown ([`Self::push_bench`]),
    /// its panes laid out as the bench on show's. Returns where it sits.
    pub(super) fn add_take_bench(&mut self, take: &Path) -> usize {
        let mut b = Bench::new(None, Some(&take.to_path_buf()));
        b.recording.devices_listed = self.bench.recording.devices_listed;
        b.take_only = true;
        self.take_tabs += 1;
        b.take_tab = self.take_tabs;
        b.panes_view = pane_view::PaneView::from_kept(self.bench.panes_view.kept());
        let i = self.push_bench(b);
        applog::info("bench added for a take of its own");
        i
    }

    /// The station the bench on show listens for: none on a take's own
    /// tab.
    pub(super) fn shown_station(&self) -> Option<usize> {
        (!self.bench.take_only).then_some(self.bench.station)
    }

    /// Why the bench on show can't open a microphone, if it can't: a
    /// take's own tab never listens (#1862, M8b). Every way to listen
    /// asks this first; opening the input asks it again.
    pub(super) fn mic_refused(&self) -> Option<&'static str> {
        self.bench.take_only.then_some(TAKE_TAB_LISTENS_NOT)
    }

    /// Why the bench on show can't listen now, if it can't: a take's own
    /// tab ([`Self::mic_refused`]), a watch another station listens to
    /// ([`Self::watch_taken_why`], #3109), Find listening on the
    /// stations' microphones ([`Self::find_listens_why`]), or no
    /// microphone picked beside other stations ([`Self::mic_unpicked`]).
    /// Every way to listen asks this first, through [`Self::refuse_mic`].
    pub(super) fn listen_refused(&self) -> Option<String> {
        self.mic_refused()
            .map(str::to_string)
            .or_else(|| self.watch_taken_why())
            .or_else(|| self.find_listens_why())
            .or_else(|| self.mic_unpicked())
    }

    /// Whether the bench on show refuses to listen
    /// ([`Self::listen_refused`]); the status line says why when it does.
    pub(super) fn refuse_mic(&mut self) -> bool {
        let why = self.listen_refused();
        let refused = why.is_some();
        if let Some(why) = why {
            self.info_msg(why);
        }
        refused
    }

    /// Show bench `i` (in tab order); the one on show till now waits in its
    /// place, still recording.
    pub(super) fn show_bench(&mut self, i: usize) {
        if i == self.shown_at || i >= self.bench_count() {
            return;
        }
        let refused = self.listen_refused();
        let taken = self.says_taken();
        let choices = self.choices();
        self.note_typed();
        // The page looked at over that bench's listening goes with it.
        self.watches_view.looking_at = None;
        let h = self.hidden_index(i);
        self.swap_bench(h);
        self.choices_before = Some((choices, self.choices_here()));
        let mut was = self.hidden.remove(h);
        // The headphones are one choice for the app, and only the station
        // on show is heard: they move to it, the one left falls silent,
        // and they open on the one now shown (#3240).
        let mut ears = std::mem::take(&mut was.recording.hearing);
        ears.let_go();
        self.bench.recording.hearing = ears;
        let back = match self.shown_at < i {
            true => self.shown_at,
            false => self.shown_at - 1,
        };
        // A cursor's wait ends with the bench on show: it is never set on
        // coming back (Vernon 360 on #3290).
        was.test.cursor = None;
        self.bench.test.cursor = None;
        self.hidden.insert(back, was);
        self.shown_at = i;
        // A take tab's refusal, or a refusal for a watch another station
        // has (#3109, #3451), answered a press on the bench left: the one now shown
        // says its own on its greyed Listen.
        let said = |m: &(String, bool)| {
            taken || m.0 == TAKE_TAB_LISTENS_NOT || refused.as_deref() == Some(m.0.as_str())
        };
        if self.message.as_ref().is_some_and(said) {
            self.message = None;
        }
    }

    /// Take in the sound bench `i` (in tab order) has been sent and follow
    /// its tests, as the listening thread does for each bench whether it
    /// shows or not ([`Self::pump`]). Returns the blocks taken; None when
    /// there is no bench `i`. The first bench's turn also follows a stand
    /// turning back after Set Up, whichever bench it is on (#3555). A crash
    /// in it ends that bench's turn only ([`Self::through_crash`]).
    pub(crate) fn pump_bench(&mut self, i: usize) -> Option<usize> {
        if i == 0 {
            self.set_up_closed_follow();
        }
        self.with_bench(i, |a| a.through_crash(Self::pump).unwrap_or(1))
    }

    /// A bench's part of a frame of the window, beside drawing it: the
    /// one list for every bench. The bench on show takes in its sound here
    /// too (`take_sound`, [`Self::poll`]); the others are tended by
    /// [`Self::tend_hidden_benches`]. Its saves, reads of a take whole,
    /// asks waiting on a save, a test's take written and a take kept or
    /// added go ahead whichever bench shows (#1862). The listening thread
    /// runs it too ([`Self::pump`]).
    pub(super) fn bench_frame(&mut self, take_sound: bool) {
        self.take_opened();
        if take_sound {
            self.through_crash(|a| a.poll_for(FRAME_BUDGET));
        }
        self.follow_live_usb();
        self.poll_test_read();
        self.poll_results_again();
        self.poll_compare_take();
        self.poll_stop_read();
        // Asks waiting on a save go ahead here, not while the sound is
        // taken in.
        self.run_after_save();
        self.reserve_saved();
        self.poll_take_keep();
        self.poll_take_add();
        // A stand turns a hidden bench's watch too (#3030), and a plan
        // runs on a hidden bench as on the one on show (#3062).
        self.follow_stand();
        self.follow_card_turn();
        self.follow_move_through();
        self.follow_stand_watch();
        self.follow_plan_mic();
        self.follow_not_known();
        self.plan_tick();
        self.note_tick();
    }

    /// Each bench not on show's part of a frame ([`Self::bench_frame`]).
    /// Their sound comes in on the listening thread; with none (it didn't
    /// start, or crashed), here, as the thread would take it ([`Self::pump`]).
    pub(super) fn tend_hidden_benches(&mut self) {
        let shown = self.shown_at;
        let pumps = self.pump_fault.is_some();
        for i in (0..self.bench_count()).filter(|&i| i != shown) {
            self.with_bench(i, |a| {
                if pumps {
                    a.pump();
                }
                a.bench_frame(false);
                // Its takes are let go once read, its tab shown or not
                // (#3695).
                a.run_down_follow();
            });
        }
    }

    /// The bench's part of quitting: its last seconds and any save asked
    /// for written, then its unsaved sound kept for the next start unless
    /// the user `answered` the ask about it at Close.
    pub(super) fn bench_exit(&mut self, answered: bool) {
        // A stand turning the watch stops where it is, torque off, before
        // the app goes (#3030).
        self.bench.test.stand = None;
        // A run keeping its analysis alone has no sound to offer back at the
        // next start, so it is kept as a take unless let go (#4091).
        if !answered {
            self.kept_run_ends();
        }
        let knew = self.saved_copy_gone();
        // A take recording into its folder takes its last seconds too.
        let streamed = self.streams();
        // A Power Reserve Test under way ends here too, its run in what is
        // saved or kept below (#4124).
        let run = (self.bench.test.reserve.as_mut()).filter(|t| t.running());
        let runs = run.map(|t| t.stop()).is_some();
        self.stop();
        if runs {
            self.finish_reserve();
            if let Some(t) = self.bench.test.reserve.as_mut() {
                (t.owed, t.new_run) = (true, true);
            }
        }
        // A save being written finishes first: quitting part way would
        // leave half a take, and the sound it copies is let go below.
        // So does a take kept as its analysis alone.
        self.wait_for_save();
        self.wait_for_kept();
        // Asks waiting on it are let go, but a Stop's save is made below.
        let asked = !std::mem::take(&mut self.bench.keeping.after_save).is_empty();
        if (streamed || asked) && self.kept_take() && !self.nothing_heard() {
            self.save_again();
            self.wait_for_save();
        } else if !answered || (runs && !self.needs_save_confirmation()) {
            self.save_last_seconds();
        }
        // A take saved while its test ran, at the question, lacks its run.
        if self.unsaved_s() == 0.0 {
            self.reserve_write_owed();
        }
        if !answered {
            self.wait_for_run();
        }
        // A plan stopped by this notes its take while it is still held.
        self.finish_stop();
        self.write_stop_again();
        self.look_at_saved_copy();
        // An answer given while the take was there says nothing of the only
        // copy left (#3897).
        let answered = answered && (knew || !self.saved_copy_gone());
        self.note_write_now();
        // Sound the user hasn't been asked about is kept for the next start to
        // offer back: on macOS, Cmd+Q and Quit in the app menu or the Dock
        // quit without the window's close being asked first, uncancellable.
        if self.exit_keeps(answered) {
            self.keep_run_results();
            self.keep_test_so_far(true);
            self.bench.session.keep_recording();
        } else {
            self.take_thrown_away();
            self.bench.session.discard_recording();
        }
    }

    /// Whether [`Self::bench_exit`] keeps the bench on show's sound not
    /// saved for the next start to offer back, rather than throwing it
    /// away: more than 5 s of it, or any its take's last save couldn't add
    /// (#3897), not a Quick Listen's, and not answered; or the rest of a
    /// take whose hours are gone, which no answer could save (#4033).
    /// The question before a tab closes says the same ([`Self::close_bench_text`]).
    pub(super) fn exit_keeps(&self, answered: bool) -> bool {
        let more = match self.bench.session.saved_to() {
            Some(_) => self.unsaved_s() > 0.0,
            None => self.more_than_seconds_unsaved() || self.note_unsaved(),
        };
        self.rest_left().is_some() || !answered && more && !self.quick_unsaved()
    }

    /// Each bench's figures for a soak note, in tab order, taking the
    /// counts each input gathered since the last ([`crate::soak`]).
    pub(crate) fn soak_rows(&mut self) -> Vec<crate::soak::BenchRow> {
        let named: Vec<(String, Option<(usize, String)>)> = (0..self.bench_count())
            .map(|i| {
                let b = self.bench_at(i);
                let station = (!b.take_only).then(|| (b.station, self.station_title(b.station)));
                (self.tab_name(i), station)
            })
            .collect();
        let mut rows = Vec::new();
        for (i, (tab, station)) in named.into_iter().enumerate() {
            let b = match i == self.shown_at {
                true => &mut self.bench,
                false => {
                    let h = self.hidden_index(i);
                    &mut self.hidden[h]
                }
            };
            rows.push(crate::soak::BenchRow {
                tab,
                station,
                input: b.recording.source_label.clone(),
                listening: b.running(),
                kept_s: b.session.recorder.as_ref().map_or(0.0, |r| r.duration_s()),
                counts: std::mem::take(&mut b.recording.counts),
            });
        }
        rows
    }

    /// Whether any bench wants the computer held awake now
    /// ([`Self::wants_awake`]).
    pub(crate) fn any_wants_awake(&mut self) -> bool {
        self.any_bench(|a| a.wants_awake().then_some(())).is_some()
    }
}
