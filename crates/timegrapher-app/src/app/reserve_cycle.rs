//! A Power Reserve Test that turns the watch through several positions
//! on the station's stand as it runs down (#3062, pick 2A; A5). With a
//! stand on the station the pane's toolbar has a Positions menu: Current
//! Position Only (today's run, the default), the six, the Positions
//! Test's list, or positions chosen in Choose Positions…. A plan's Run
//! Down step runs the same way, with its own choice.
//!
//! The stand turns the watch to the first position before the run
//! begins, so the run's first beat is heard there. Then each visit is the
//! one Settle and the Positions Test's Each Position; what comes next is
//! core's ([`Cycle::next`], Norm 175 Q4): a due turn starts only while
//! the watch is heard, after [`power_reserve::PAUSE_S`] of silence the
//! position is held, and the run ends by the Power Reserve Test's own
//! rule. Core keeps every visit, and the position of each pause and of
//! the stop, in the run's results ([`Cycle::keep`]). The stand's torque
//! is off from the end of each move, so nothing moves while it listens.
//!
//! The take is one take, as every Power Reserve Test's: the turns are
//! kept in the run's results, not as moves in its session. While it runs
//! they are written beside its sound as they come, so a crash leaves each
//! visit under its own position (#3483).

use super::stand_turn::Cycled;
use super::*;
use timegrapher_core::plan::{words, RunDownPositions};
use timegrapher_core::power_reserve::cycle::{self, Cycle, Next};
use timegrapher_core::power_reserve::LeftOut;
use timegrapher_core::session::Position as CorePosition;

/// The Positions menu's hover.
const POSITIONS_HINT: &str = "Where the watch runs down: in the position held now, or \
     turned by the stand through several, round and round, until it stops";
/// Its hover while the run goes on.
const POSITIONS_RUNNING_HINT: &str = "Where the watch runs down. Stop Test to change it.";
/// The Choose Positions sheet's title, first line, Add a Position menu,
/// and its greyed button's hover.
const CHOOSE_TITLE: &str = "Choose Positions";
const CHOOSE_FIRST_LINE: &str =
    "The positions the stand turns the watch through as it runs down, in this order, round and \
     round.";
const ADD_A_POSITION: &str = "Add a Position";
const NEEDS_A_POSITION: &str = "Add a position first";
/// The Choose Positions sheet's width, points.
const CHOOSE_W: f32 = 360.0;

/// The one sentence for a stand that couldn't turn the watch, `why` as
/// the stand gives it: a plan's stop, a run that can't begin and a run
/// that turns no more all say it (Hugh 167 on #3114).
pub(super) fn couldnt_turn(why: &str) -> String {
    // One full stop, whether or not the reason ends in one (Hugh 183).
    let why = why.trim_end_matches('.');
    format!("{COULDNT_TURN}: {why}.")
}

/// The same alone in a message, no test's or plan's stop above it: the
/// outcome is the first line, all the status bar shows.
pub(super) fn turn_failed(why: &str) -> String {
    let why = why.trim_end_matches('.');
    let mut c = why.chars();
    let first: String = c.next().into_iter().flat_map(char::to_uppercase).collect();
    format!("{COULDNT_TURN}\n{first}{}.", c.as_str())
}

const COULDNT_TURN: &str = "The stand couldn't turn the watch";

/// Why the test `name` stopped with nothing kept: its stand failed
/// before a position was measured whole. "Before it began" only where
/// nothing was measured at all (Hugh 211 on #3357). Said once, on the
/// status bar.
pub(super) fn not_begun(name: &str, why: &str, measured: bool) -> String {
    let began = if measured { "" } else { " before it began" };
    format!("The {name} stopped{began}\n{}", couldnt_turn(why))
}

/// Why a cycled run stops turning part way: it goes on with the watch
/// where the stand left it.
pub(super) fn turns_no_more(said: &str) -> String {
    format!(
        "The stand stopped turning the watch\n{said} The run goes on with the watch where the \
         stand left it, in no named position."
    )
}

/// The Current Position card's hover while the stand turns the run's
/// watch, and after a turn failed part way (Hugh 167 on #3114).
/// Why "Cycle the Positions Test's List" can't run with My List picked:
/// none of its stops is a named position (Hugh 167 on #3114).
pub(super) const NO_NAMED_STOP: &str =
    "My List has no named position for the stand to turn the watch to";
/// Why a run-down leaves My List's other stops out.
const ONLY_NAMED: &str = "a run-down turns only to named positions";

pub(super) const CARD_CYCLING: &str =
    "The stand turns the watch for this Power Reserve Test: Stop Test to change the positions.";
pub(super) const CARD_LOST: &str = "The stand stopped part way from that position, so the watch \
     is in no named position now: Stop Test to end the run.";

/// The Positions setting as the settings keep it: none for Current
/// Position Only.
pub(super) fn kept(p: &RunDownPositions) -> Option<RunDownPositions> {
    (*p != RunDownPositions::Current).then(|| p.clone())
}

/// The stand turning a cycled run, from Start Test until the run ends.
pub(crate) struct ReserveStand {
    /// Gone once a turn failed: its torque is off, and it turns no more.
    stand: Option<stand_turn::TestStand>,
    /// The cycle's positions, while the stand turns the watch to the
    /// first, before the run begins.
    first: Option<Vec<CorePosition>>,
    /// The turn under way started at this audio second.
    turning_from: Option<f64>,
    /// The stand was asked to read the visit under way as its measuring
    /// started (#3415).
    started: bool,
    /// It was asked at this audio second to read it back though it stays,
    /// in one position.
    read_at: Option<f64>,
    /// Why the visit left out as the stand stopped was.
    fell: Option<LeftOut>,
    /// What the run so far last written held, and its write
    /// ([`TimegrapherApp::keep_cycle_so_far`]).
    kept: Option<SoFar>,
    writing: Option<std::thread::JoinHandle<()>>,
}

/// What tells one run so far from the next: its visits counted, the last
/// of them, the turn under way and when its hours were read.
type SoFar = (usize, Option<power_reserve::Visit>, Option<f64>, f64);

impl ReserveStand {
    /// A run whose stand failed part way: it turns no more.
    #[cfg(test)]
    pub(super) fn failed() -> ReserveStand {
        ReserveStand {
            stand: None,
            first: None,
            turning_from: None,
            started: false,
            read_at: None,
            fell: None,
            kept: None,
            writing: None,
        }
    }

    /// Its stand, while it turns the run's watch.
    pub(super) fn stand_mut(&mut self) -> Option<&mut stand_turn::TestStand> {
        self.stand.as_mut()
    }

    /// Set Up is lent the stand: the visit under way owes its first read
    /// once more, after the settle that follows (Norm 262 on #3415).
    pub(super) fn starts_afresh(&mut self) {
        (self.started, self.read_at) = (false, None);
    }
}

impl TimegrapherApp {
    /// The run's positions for its choice `p`: the position the card
    /// holds now, the six, the Positions Test's list or the ones chosen,
    /// core's one rule ([`RunDownPositions::positions`]).
    pub(super) fn reserve_cycle_positions(&self, p: &RunDownPositions) -> Vec<CorePosition> {
        // The Positions Test's list, six or ten, as its Positions menu
        // sets it (A1b, #3091), or My List's named positions (#3116): a
        // stand turns a cycle only to named positions, so its other stops
        // are left out.
        let list: Vec<CorePosition> = match self.bench.test.positions_list {
            guided::List::Mine => (self.my_list.stops.iter())
                .filter_map(timegrapher_core::stop::Stop::position)
                .collect(),
            l => l.order().iter().map(|q| q.core()).collect(),
        };
        p.positions(self.bench.take.position.core(), &list)
    }

    /// The Paper Strip's position track for a cycled run, running, ended
    /// or opened: one stretch per visit, from its arrival to the start of
    /// the turn away (the last to the strip's end), and none over a turn
    /// or a visit left out, where the watch was in no position to name (#3415).
    /// `None` for a run in one position, whose track is the session's
    /// (Walter 203 on #3114).
    pub(super) fn reserve_cycle_track(&self) -> Option<Vec<(f64, f64, Position)>> {
        let visits = self.reserve_visits()?;
        let end = self.cycle_turning().unwrap_or_else(|| self.latest_s());
        let track = visits
            .iter()
            .filter(|v| v.counts())
            .filter_map(|v| {
                let p = Position::from_name(&v.position)?;
                Some((v.from_s, v.to_s.unwrap_or(end).max(v.from_s), p))
            })
            .collect();
        Some(track)
    }

    /// The visits of the run-down on the bench turned through positions
    /// on a stand, audio seconds of its take: its kept results' once it
    /// has them, else its cycle's so far. `None` for any other take.
    pub(super) fn reserve_visits(&self) -> Option<&[timegrapher_core::power_reserve::Visit]> {
        let t = self.bench.test.reserve.as_ref()?;
        match t.results.as_ref().and_then(|r| r.cycle.as_ref()) {
            Some(c) => Some(&c.visits[..]),
            None if self.reserve_first_turning() => Some(&[]),
            None => Some(t.cycle.as_ref()?.visits()),
        }
    }

    /// Whether the stand is still turning the watch to a run's first
    /// position: in no visit yet, so in no position (#3731).
    fn reserve_first_turning(&self) -> bool {
        (self.bench.test.reserve_stand.as_ref()).is_some_and(|r| r.first.is_some())
    }

    /// Whether a run's stand waits, before its first turn, for the person
    /// to say it matches its drawing: no turn has begun, so the cards and
    /// the strip say the position isn't known, not that it settles (Norm
    /// 262 on #3749).
    pub(super) fn reserve_first_asks(&self) -> bool {
        (self.bench.test.reserve_stand.as_ref())
            .is_some_and(|r| r.first.is_some() && r.stand.as_ref().is_some_and(|s| s.asking()))
    }

    /// The stretches a cycled run's positions are read over, each visit's
    /// after its Settle ([`cycle::measured_in`]), for the Positions Test
    /// pane's This Take: the visit a turn is leaving ends where the turn
    /// began. `None` for any other take.
    pub(super) fn reserve_stretches(&self) -> Option<Vec<(CorePosition, f64, f64)>> {
        let end = self.cycle_turning().unwrap_or(f64::INFINITY);
        Some(cycle::measured_in(self.reserve_visits()?, end))
    }

    /// When the turn under way of a cycled run began: one that missed its
    /// position goes on into the next (#3415).
    pub(super) fn cycle_turning(&self) -> Option<f64> {
        let c = (self.bench.test.reserve.as_ref()).and_then(|t| t.cycle.as_ref());
        (c.and_then(Cycle::away)).or_else(|| (self.bench.test.reserve_stand.as_ref())?.turning_from)
    }

    /// The settling of a cycled run on the bench, its turns with it
    /// ([`cycle::settlings`]), the turn under way running to `open_to`.
    /// Empty for any other take.
    pub(super) fn cycle_settles(&self, open_to: f64) -> Vec<(f64, f64)> {
        let mut out = self
            .reserve_visits()
            .map_or_else(Vec::new, cycle::settlings);
        out.extend(self.cycle_lost());
        out.extend(self.cycle_turning().map(|from| (from, open_to)));
        out
    }

    /// The turn that failed in a cycled run, and the Settle after it
    /// ([`cycle::Cycled::lost_s`]).
    pub(super) fn cycle_lost(&self) -> Option<(f64, f64)> {
        let t = self.bench.test.reserve.as_ref()?;
        match t.results.as_ref().and_then(|r| r.cycle.as_ref()) {
            Some(c) => c.lost_s,
            None => t.cycle.as_ref()?.lost_s(),
        }
    }

    /// Cut the engine's readings at each turn's start and where each visit
    /// begins to be read, once heard: a mask alone is a watch not moved,
    /// which a long average and the watch verdict read back through.
    pub(super) fn cut_cycle(&mut self) {
        let settles = self.cycle_settles(f64::MAX);
        if let Some(live) = self.bench.recording.live.as_mut() {
            let heard = live.duration_s();
            // The older ones are cut already.
            for &(a, b) in settles.iter().rev().take(4) {
                for t in [a, b].into_iter().filter(|&t| t <= heard) {
                    live.cut_at(t);
                }
            }
        }
    }

    /// Seconds of a cycled run's settling still to come at `at`: the whole
    /// Settle while the stand turns, as a turn by the card counts it.
    pub(super) fn cycle_settle_left(&self, at: f64) -> Option<f64> {
        if self.cycle_turning().is_some_and(|from| at >= from) {
            return Some(self.bench.session.settle_len());
        }
        let settles = self.cycle_settles(at);
        (settles.iter().find(|s| at >= s.0 && at < s.1)).map(|s| s.1 - at)
    }

    /// The position the stand turns the watch to before a run begins, in
    /// the user's Position Names: none without a stand or with Current
    /// Position Only. What the pane's line before a run names.
    pub(super) fn reserve_first_turn(&self) -> Option<&'static str> {
        self.station().stand.as_ref()?;
        let choice = &self.bench.test.reserve_positions;
        if *choice == RunDownPositions::Current {
            return None;
        }
        let first = *self.reserve_cycle_positions(choice).first()?;
        Position::of_core(first).map(|p| p.label_in(self.position_names))
    }

    /// With My List picked for the Positions Test, the short names of its
    /// stops a run-down leaves out (none of them named positions), in
    /// the user's Position Names, and whether it has a named position at
    /// all. `None` with Six or Ten.
    fn my_list_left(&self) -> Option<(Vec<String>, bool)> {
        if self.bench.test.positions_list != guided::List::Mine {
            return None;
        }
        let stops = &self.my_list.stops;
        let named = stops.iter().any(|s| s.position().is_some());
        let left = stops
            .iter()
            .filter(|s| s.position().is_none())
            .map(|s| s.short_in(self.position_names))
            .collect();
        Some((left, named))
    }

    /// Whether "Cycle the Positions Test's List" can't run: My List
    /// picked with no named position.
    pub(super) fn cycle_list_unnamed(&self) -> bool {
        self.my_list_left().is_some_and(|(_, named)| !named)
    }

    /// The hover of "Cycle the Positions Test's List" in the Positions
    /// menu where it differs from the menu's own (Hugh 167 on #3114):
    /// greyed, why; with My List's other stops left out, which.
    pub(super) fn cycle_list_hover(&self) -> Option<String> {
        let (left, named) = self.my_list_left()?;
        if !named {
            return Some(format!("{NO_NAMED_STOP}: {ONLY_NAMED}"));
        }
        (!left.is_empty()).then(|| {
            format!(
                "Turns the watch through My List's named positions, in its order, leaving out \
                 {}: {ONLY_NAMED}",
                left.join(", ")
            )
        })
    }

    /// Whether the Positions kept for a run can't run: a stand on the
    /// station, "Cycle the Positions Test's List" picked, and My List
    /// with no named position. Start Test is greyed, saying so.
    pub(super) fn reserve_positions_blocked(&self) -> bool {
        self.station().stand.is_some()
            && self.bench.test.reserve_positions == RunDownPositions::CycleList
            && self.cycle_list_unnamed()
    }

    /// The pane's line before a run: [`reserve::set_up_words`], or why
    /// the Positions picked can't run.
    pub(super) fn reserve_set_up_line(&self, card: &str) -> String {
        if self.reserve_positions_blocked() {
            return format!("{NO_NAMED_STOP}. Pick other Positions, then press Start Test.");
        }
        crate::reserve::set_up_words(card, self.reserve_first_turn())
    }

    /// The Power Reserve pane's toolbar, with a stand on the station: the
    /// Positions menu, greyed while a run goes on, showing the positions
    /// that run turns through, a plan step's too (#3282).
    pub(super) fn reserve_positions_menu(&mut self, ui: &mut egui::Ui, running: bool) {
        let names = self.position_names;
        let current = self.bench.take.position.core();
        let now = self.reserve_positions_shown_now(running);
        let shown = words::run_down_item(&now, current, names);
        let items = [
            RunDownPositions::Current,
            RunDownPositions::CycleSix,
            RunDownPositions::CycleList,
        ];
        let unnamed = self.cycle_list_unnamed();
        let list_hover = self.cycle_list_hover();
        let mut picked = None;
        let mut choose = false;
        let hint = if running {
            POSITIONS_RUNNING_HINT
        } else {
            POSITIONS_HINT
        };
        ui.add_enabled_ui(!running, |ui| {
            theme::tool_field(ui, "Positions", hint, |ui| {
                egui::ComboBox::from_id_salt("reserve positions")
                    .selected_text(&shown)
                    .show_ui(ui, |ui| {
                        let chosen = matches!(now, RunDownPositions::Chosen(_)).then_some(&now);
                        for p in items.iter().chain(chosen) {
                            let words = words::run_down_item(p, current, names);
                            let list = *p == RunDownPositions::CycleList;
                            let live = !(list && unnamed);
                            let mut item = ui
                                .add_enabled_ui(live, |ui| ui.selectable_label(*p == now, words))
                                .inner;
                            if let Some(h) = list_hover.as_deref().filter(|_| list) {
                                item = item.on_hover_text(h).on_disabled_hover_text(h);
                            }
                            if item.clicked() {
                                picked = Some(p.clone());
                            }
                        }
                        ui.separator();
                        if ui
                            .selectable_label(false, words::CHOOSE_POSITIONS)
                            .clicked()
                        {
                            choose = true;
                        }
                    });
            });
        });
        if let Some(p) = picked {
            self.bench.test.reserve_positions = p;
        }
        if choose {
            self.open_choose_positions();
        }
    }

    /// The positions the menu shows: while a run goes on, those it began
    /// with; else the menu's own choice.
    pub(super) fn reserve_positions_shown_now(&self, running: bool) -> RunDownPositions {
        let run = self.bench.test.reserve.as_ref().filter(|_| running);
        (run.and_then(|t| t.positions.clone()))
            .unwrap_or_else(|| self.bench.test.reserve_positions.clone())
    }

    /// Choose Positions…: the sheet opens on the positions the menu has
    /// now, or none.
    pub(super) fn open_choose_positions(&mut self) {
        let now = &self.bench.test.reserve_positions;
        let start = match now {
            RunDownPositions::Current => Vec::new(),
            p => self.reserve_cycle_positions(p),
        };
        self.bench.test.reserve_choose = Some(start);
    }

    /// The Choose Positions sheet, while it is open.
    pub(super) fn choose_positions_dialog(&mut self, ctx: &egui::Context) {
        let names = self.position_names;
        let Some(list) = self.bench.test.reserve_choose.as_mut() else {
            return;
        };
        let mut choice = None;
        theme::sheet(egui::Id::new("choose positions")).show(ctx, |ui| {
            ui.set_width(CHOOSE_W);
            choice = choose_body(ui, list, names);
        });
        match choice {
            Some(0) => self.use_chosen_positions(),
            Some(_) => self.bench.test.reserve_choose = None,
            None => {}
        }
    }

    /// Use Positions: the menu takes the positions chosen, in their
    /// order; the sheet closes. Nothing is taken with none.
    pub(super) fn use_chosen_positions(&mut self) {
        let Some(list) = self.bench.test.reserve_choose.take() else {
            return;
        };
        if list.is_empty() {
            self.bench.test.reserve_choose = Some(list);
            return;
        }
        // The six in their order are the six's own item, never a copy
        // with the same words (Hugh 167).
        self.bench.test.reserve_positions = if list == CorePosition::ALL {
            RunDownPositions::CycleSix
        } else {
            RunDownPositions::Chosen(list.iter().map(|p| p.code().to_string()).collect())
        };
    }

    /// The run just begun: with a stand on the station and its choice
    /// more than the position held now, the stand turns the watch to the
    /// cycle's first position, and the run waits for it
    /// ([`Self::reserve_stand_follow`]). A plan's Run Down step gives its
    /// own choice.
    pub(super) fn reserve_stand_begins(&mut self) {
        self.bench.test.reserve_fault = None;
        self.bench.test.reserve_stand = None;
        let choice = (self.bench.test.reserve_plan_positions.take())
            .unwrap_or_else(|| self.bench.test.reserve_positions.clone());
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.positions = Some(choice.clone());
        }
        let Some(id) = self.station().stand.clone() else {
            return;
        };
        if choice == RunDownPositions::Current {
            return;
        }
        let positions = self.reserve_cycle_positions(&choice);
        let Some(&first) = positions.first() else {
            return;
        };
        applog::info(&format!(
            "power reserve test turned through {} by the stand: {}",
            positions
                .iter()
                .map(|p| p.common())
                .collect::<Vec<_>>()
                .join(" "),
            id.detail()
        ));
        self.card_turn_stops();
        let motion = self.stand_motion(&id);
        let mut stand = self.open_test_stand(id, motion);
        stand.turn(first.into());
        if let Some(t) = self.bench.test.reserve.as_mut() {
            t.first_turn = Position::of_core(first);
        }
        self.bench.test.reserve_stand = Some(ReserveStand {
            stand: Some(stand),
            first: Some(positions),
            // The take began with Start Test (#3720).
            turning_from: Some(0.0),
            started: false,
            read_at: None,
            fell: None,
            kept: None,
            writing: None,
        });
        self.mask_engine();
    }

    /// The test `name`, whose stand failed before a position was measured
    /// whole, keeps no take: its seconds are thrown away as Throw Away
    /// would, with no question, and the stand's reason stays on the status
    /// bar (Walter 203 on #3114, Hugh 179 on #3146), saying it stopped
    /// before it began unless part of a position was `measured`.
    pub(super) fn stopped_before_begun(&mut self, name: &str, why: &str, measured: bool) {
        self.pause();
        self.new_session();
        // A save still busy refuses that: the test ends as a Stop ends it
        // rather than stay half begun (Felix 48).
        if self.reserve_running() || self.guided_running() {
            self.stop_listening();
        }
        self.error(not_begun(name, why, measured));
    }

    /// The stand turning this bench's Power Reserve run, if one is.
    pub(super) fn reserve_test_stand(&mut self) -> Option<&mut stand_turn::TestStand> {
        (self.bench.test.reserve_stand.as_mut()).and_then(ReserveStand::stand_mut)
    }

    /// Follow the stand turning the run's watch, at `now` in the take's
    /// sound: take in its answer. Whether the run still waits for its
    /// first turn, so reads no beat yet.
    pub(super) fn reserve_stand_follow(&mut self, now: f64) -> bool {
        while let Some(a) = self.reserve_test_stand().and_then(|s| s.cycle_answer()) {
            match a {
                Cycled::Arrived => {
                    self.reserve_turned(now);
                    if let Some(p) = self.reserve_cycle_here() {
                        self.bench_before_at(p);
                    }
                }
                Cycled::Missed => self.reserve_turn_missed(now),
                Cycled::VisitHeld => self.reserve_visit_held(),
                Cycled::LeftOut(why, on) => self.reserve_leaves_out(why, on),
                Cycled::Stopped(why) => self.reserve_turn_failed(&why, now),
            }
        }
        self.reserve_first_turning()
    }

    /// The stand has turned the watch where it was asked, at `now`: the
    /// first turn begins the run there; a later one starts the next visit.
    fn reserve_turned(&mut self, now: f64) {
        let settle_s = self.bench.session.settle_len();
        let each_s = self.bench.test.guided_measure_s;
        let Some(rs) = self.bench.test.reserve_stand.as_mut() else {
            return;
        };
        let first = rs.first.take();
        let from = rs.turning_from.take();
        if let Some(s) = rs.stand.as_ref() {
            s.cycles();
        }
        let Some(t) = self.bench.test.reserve.as_mut() else {
            return;
        };
        let Some(positions) = first else {
            if let (Some(from), Some(c)) = (from, t.cycle.as_mut()) {
                c.turned(from, now);
            }
            self.mask_engine();
            return;
        };
        // Beats before the watch is there don't count.
        t.first_turn = None;
        t.began_s = now;
        t.now_s = now;
        t.cycle = Cycle::start(&positions, settle_s, each_s, now);
        let at = positions.first().copied().and_then(Position::of_core);
        if let Some(p) = at {
            t.position = p;
            // The take notes where its run begins, as a move by hand.
            self.set_position(p);
        }
        self.bench.test.reserve_read_s = f64::NEG_INFINITY;
        self.mask_engine();
    }

    /// The turn under way missed its position and the run carries on: the
    /// visit it was to begin is left out (#3415).
    fn reserve_turn_missed(&mut self, now: f64) {
        let from = (self.bench.test.reserve_stand.as_mut()).and_then(|r| r.turning_from.take());
        let Some(c) = (self.bench.test.reserve.as_mut()).and_then(|t| t.cycle.as_mut()) else {
            return;
        };
        c.missed(from.unwrap_or(now));
        self.reserve_leaves_out(LeftOut::Moved, true);
    }

    /// The stand was read in place: in one position, the visit is good to
    /// when it was asked.
    fn reserve_visit_held(&mut self) {
        let at = (self.bench.test.reserve_stand.as_mut()).and_then(|r| r.read_at.take());
        let c = (self.bench.test.reserve.as_mut()).and_then(|t| t.cycle.as_mut());
        if let (Some(at), Some(c)) = (at, c) {
            c.held_to(at);
        }
    }

    /// The visit under way is left out for `why`, noted in the plan
    /// running it; said on the status bar when the run carries on (`on`;
    /// where it doesn't, or is over, that is said instead).
    fn reserve_leaves_out(&mut self, why: LeftOut, on: bool) {
        if let Some(rs) = self.bench.test.reserve_stand.as_mut() {
            rs.read_at = None;
            rs.fell = (!on).then_some(why);
        }
        let Some(t) = self.bench.test.reserve.as_mut() else {
            return;
        };
        let left = (t.cycle.as_mut()).and_then(|c| c.leave_out(why));
        let Some((position, from)) = left.map(|(p, from)| (p.to_string(), from)) else {
            return;
        };
        // The hours it fell in are measured again without it; an hour
        // more, as the grid is of true hours.
        let before = (from - t.heard.first_s.unwrap_or(from)) / 3600.0 - 1.0;
        t.so_far.truncate(before.max(0.0) as usize);
        let names = self.position_names;
        if on {
            self.info_msg(cycle::goes_on_text(&position, why, names));
        } else {
            applog::info(&cycle::left_out_text(&position, why, names));
        }
        // Last, so a note that couldn't be written is what is shown.
        self.plan_leaves_out(&position, why);
    }

    /// The stand couldn't turn the watch: its torque is off and it turns
    /// no more. Before the run began, the test stops, as nothing was
    /// measured (a plan running it stops saying why); part way, the run
    /// goes on where the stand stopped, and the visit it left ends where
    /// the turn began; but a plan's Cycle that isn't until the watch stops
    /// stops its plan, as what it measures is named positions (Hugh 211 on
    /// #3415).
    fn reserve_turn_failed(&mut self, why: &str, now: f64) {
        applog::info(&format!("stand stopped turning the run's watch: {why}"));
        let Some(rs) = self.bench.test.reserve_stand.as_mut() else {
            return;
        };
        rs.stand = None;
        let said = match rs.fell.take() {
            Some(left) => cycle::visit_fault_text(left, why),
            None => couldnt_turn(why),
        };
        let first = rs.first.take().is_some();
        let from = rs.turning_from.take().unwrap_or(now);
        if let Some(c) = (self.bench.test.reserve.as_mut()).and_then(|t| t.cycle.as_mut()) {
            c.lost(from);
            c.lost_at(now);
        }
        self.bench.test.reserve_fault = Some(said.clone());
        self.mask_engine();
        if first {
            // A run that never began keeps no take: its 0 s are thrown
            // away as Throw Away would, with no question, and the stand's
            // reason stays on the status bar (Walter 203 on #3114). A plan
            // stops itself, saying why.
            if !self.plan_running() {
                self.stopped_before_begun("Power Reserve Test", why, false);
            }
        } else if !self.plan_stops_with_its_stand() {
            self.error(turns_no_more(&said));
        }
    }

    /// The run's beats just read, the take's sound `now` seconds long, at
    /// `beat_s` seconds a beat: a turn due by core's rule starts, the
    /// stand asked to turn the watch on. Whether the watch is heard is
    /// asked at the second the beats are final to (the analyser's
    /// settled time), not the sound's end, whose newest beats aren't in
    /// yet (Paul 48 on #3066): else a heard watch could read as silent.
    pub(super) fn reserve_cycle_turn(&mut self, now: f64, beat_s: f64) {
        let Some(read_to) = (self.bench.recording.live.as_ref()).map(|l| l.settled_s()) else {
            return;
        };
        let Some(rs) = self.bench.test.reserve_stand.as_mut() else {
            return;
        };
        if rs.first.is_some() || rs.turning_from.is_some() {
            return;
        }
        let Some(stand) = rs.stand.as_mut() else {
            return;
        };
        let Some(t) = self.bench.test.reserve.as_ref() else {
            return;
        };
        let Some(c) = t.cycle.as_ref() else {
            return;
        };
        if !rs.started && c.settled(now) {
            rs.started = true;
            stand.visit_starts();
        }
        if rs.read_at.is_none() && c.read_due(now) {
            rs.read_at = Some(now);
            stand.visit_ends();
        }
        if let Next::Turn(p) = c.next(&t.heard, read_to, beat_s) {
            // Read back before anything drives the stand (Norm 262).
            if c.measuring(now) {
                stand.visit_ends();
            }
            rs.started = false;
            rs.turning_from = Some(now);
            stand.turn(p.into());
            self.mask_engine();
        }
    }

    /// Write the running cycled run's results so far beside the sound
    /// being recorded, at each turn and as its hours are read, so a take
    /// left by a crash opens with each visit under its own position
    /// (#3483). Written on a thread of its own, one at a time: the window
    /// never waits for the disk. A save of the take copies the file with
    /// the sound; the run's own results replace it as it ends.
    pub(super) fn keep_cycle_so_far(&mut self) {
        if self.so_far_writing() {
            return;
        }
        let hours_s = self.bench.test.reserve_hours_s;
        let (Some(rs), Some(t)) = (&self.bench.test.reserve_stand, &self.bench.test.reserve) else {
            return;
        };
        let Some(visits) = t.cycle.as_ref().map(Cycle::visits) else {
            return;
        };
        let now = (
            visits.len(),
            visits.last().cloned(),
            rs.turning_from,
            hours_s,
        );
        if rs.kept.as_ref() == Some(&now) {
            return;
        }
        let Some(r) = t.cycle_so_far(rs.turning_from, self.to_true()) else {
            return;
        };
        let Some(rec) = self.bench.session.recorder.as_ref() else {
            return;
        };
        let file = rec.dir().join(power_reserve::FILE);
        let r = r.on_sound(|s| self.bench.session.sound_of(s));
        let write = move || {
            if let Err(e) = library::write_atomic(&file, r.to_json().as_bytes()) {
                applog::warn(&format!("couldn't write the run so far: {e}"));
            }
        };
        if let Some(rs) = self.bench.test.reserve_stand.as_mut() {
            rs.kept = Some(now);
            rs.writing = Some(std::thread::spawn(write));
        }
    }

    /// Whether the run so far is being written now: a save of the take
    /// waits for it, as it copies the folder's files.
    pub(super) fn so_far_writing(&self) -> bool {
        let rs = self.bench.test.reserve_stand.as_ref();
        rs.and_then(|r| r.writing.as_ref())
            .is_some_and(|w| !w.is_finished())
    }

    /// Wait until the run so far is written.
    pub(super) fn wait_for_so_far(&mut self) {
        let rs = self.bench.test.reserve_stand.as_mut();
        if let Some(w) = rs.and_then(|r| r.writing.take()) {
            let _ = w.join();
        }
    }

    /// Write an ended cycled run's results over its run so far beside the
    /// sound, until a save has them: a crash before then opens it as it
    /// ended (Felix 80 on #3570).
    pub(super) fn keep_cycle_results(&self) {
        let t = self.bench.test.reserve.as_ref();
        let ended = t.filter(|t| t.cycle.is_some() && !t.running());
        let results = ended.and_then(|t| t.results.clone());
        let (Some(r), Some(rec)) = (results, self.bench.session.recorder.as_ref()) else {
            return;
        };
        let file = rec.dir().join(power_reserve::FILE);
        let r = r.on_sound(|s| self.bench.session.sound_of(s));
        if let Err(e) = library::write_atomic(&file, r.to_json().as_bytes()) {
            applog::warn(&format!("couldn't write the ended run: {e}"));
        }
    }

    /// The run has ended: the stand lets go, a move under way stopping
    /// where it is, torque off; a visit left by that move ends where it
    /// began. The last visit is read back first, and left out if the stand
    /// didn't hold it (#3415).
    pub(super) fn reserve_stand_ends(&mut self) {
        self.wait_for_so_far();
        let Some(mut rs) = self.bench.test.reserve_stand.take() else {
            return;
        };
        let now = (self.bench.recording.live.as_ref()).map_or(0.0, |l| l.duration_s());
        if let Some(s) = rs.stand.as_mut() {
            let c = (self.bench.test.reserve.as_ref()).and_then(|t| t.cycle.as_ref());
            let mut unread = rs.turning_from.is_none() && c.is_some_and(|c| c.measuring(now));
            if unread {
                s.visit_ends();
            }
            s.finish();
            while let Some(a) = s.cycle_answer() {
                match a {
                    Cycled::VisitHeld => unread = false,
                    Cycled::LeftOut(why, _) => {
                        unread = false;
                        self.reserve_leaves_out(why, false);
                    }
                    Cycled::Stopped(_) => break,
                    Cycled::Arrived | Cycled::Missed => {}
                }
            }
            // A read that never came is a stand that couldn't be read.
            if unread {
                self.reserve_leaves_out(LeftOut::NotRead, false);
            }
        }
        let Some(c) = (self.bench.test.reserve.as_mut()).and_then(|t| t.cycle.as_mut()) else {
            // Stopped on the first turn: nothing settles any more.
            self.mask_engine();
            return;
        };
        if let Some(from) = rs.turning_from {
            c.lost(from);
        }
        c.lost_at(now);
        // The card, and the next take, name where the stand last held the
        // watch, not where the cycle began (Vernon 274 on #3114): kept for
        // what follows, never a move in the ended take's session.
        if let Some(p) = Position::from_name(c.last_held()) {
            self.bench.take.position = p;
        }
        self.mask_engine();
    }

    /// Where the stand last held the running cycled run's watch, for the
    /// Current Position card: still during the turn after (as the Info
    /// panel names it) and after a turn that failed part way (Hugh 167 on
    /// #3114). None outside such a run.
    pub(super) fn reserve_cycle_here(&self) -> Option<Position> {
        let t = self.bench.test.reserve.as_ref().filter(|t| t.running())?;
        Position::from_name(t.cycle.as_ref()?.last_held())
    }

    /// An ended cycled run opened or kept: the card, the toolbar's line,
    /// the strip's chip and a New Test name where it left the watch, as
    /// the card shows it, not the session's first position (Walter 203
    /// on #3114).
    pub(super) fn reserve_cycle_card(&mut self) {
        if let Some(p) = self.reserve_cycle_left() {
            self.bench.take.position = p;
        }
    }

    /// Where an ended cycled run on show left the watch: its last visit's
    /// position, which the card shows in place of the take's session
    /// (whose stretches name only the first), as the Info panel and the
    /// strip do (Walter 203 on #3114). None for any other run.
    pub(super) fn reserve_cycle_left(&self) -> Option<Position> {
        let t = self.bench.test.reserve.as_ref().filter(|t| !t.running())?;
        let c = t.results.as_ref()?.cycle.as_ref()?;
        Position::from_name(cycle::last_held(&c.visits))
    }

    /// The card's hover for a cycled run: turning, or stopped part way.
    pub(super) fn reserve_cycle_lock_words(&self) -> &'static str {
        let lost = (self.bench.test.reserve.as_ref())
            .and_then(|t| t.cycle.as_ref())
            .is_some_and(|c| c.here().is_none());
        if lost {
            CARD_LOST
        } else if self.plan_running() {
            super::listen_card::PLAN_SETS_POSITION
        } else {
            CARD_CYCLING
        }
    }

    /// Whether the running Power Reserve Test is one the stand turns.
    pub(super) fn reserve_cycled(&self) -> bool {
        self.reserve_running()
            && (self.bench.test.reserve_stand.is_some()
                || self
                    .bench
                    .test
                    .reserve
                    .as_ref()
                    .is_some_and(|t| t.cycle.is_some()))
    }
}

/// The sheet's title, first line, positions with ↑ ↓ Remove, Add a
/// Position and its buttons; gives the button pressed: 0 Use Positions,
/// 1 Cancel.
fn choose_body(
    ui: &mut egui::Ui,
    list: &mut Vec<CorePosition>,
    names: timegrapher_core::position_names::PositionNames,
) -> Option<usize> {
    let pal = theme::pal(ui);
    ui.label(RichText::new(CHOOSE_TITLE).font(theme::semibold(15.0)));
    ui.add_space(4.0);
    ui.add(egui::Label::new(RichText::new(CHOOSE_FIRST_LINE).color(pal.text_secondary)).wrap());
    ui.add_space(8.0);
    let n = list.len();
    let mut asked = None;
    egui::Grid::new("choose positions rows")
        .num_columns(3)
        .striped(true)
        .spacing(egui::vec2(12.0, 6.0))
        .show(ui, |ui| {
            for (i, p) in list.iter().enumerate() {
                ui.label(RichText::new(format!("{}", i + 1)).color(pal.text_secondary));
                ui.label(p.label_in(names));
                ui.horizontal(|ui| {
                    let buttons = [
                        (0, "↑", "Move the position up", i > 0),
                        (1, "↓", "Move the position down", i + 1 < n),
                        (2, "Remove", "Take the position out", true),
                    ];
                    for (a, label, hint, on) in buttons {
                        if ui
                            .add_enabled(on, egui::Button::new(label).small())
                            .on_hover_text(hint)
                            .clicked()
                        {
                            asked = Some((i, a));
                        }
                    }
                });
                ui.end_row();
            }
        });
    match asked {
        Some((i, 0)) if i > 0 => list.swap(i, i - 1),
        Some((i, 1)) if i + 1 < n => list.swap(i, i + 1),
        Some((i, 2)) => {
            list.remove(i);
        }
        _ => {}
    }
    ui.add_space(6.0);
    let mut add = None;
    egui::ComboBox::from_id_salt("choose positions add")
        .selected_text(ADD_A_POSITION)
        .show_ui(ui, |ui| {
            for p in CorePosition::TEN {
                if ui.selectable_label(false, p.label_in(names)).clicked() {
                    add = Some(p);
                }
            }
        })
        .response
        .on_hover_text("Add a position at the end of the list");
    if let Some(p) = add {
        list.push(p);
    }
    ui.add_space(10.0);
    let none = list.is_empty();
    theme::dialog_buttons(
        ui,
        &[
            DialogButton::new(
                Role::Default,
                "Use Positions",
                "Run down through these positions, in this order, round and round",
            )
            .enabled_unless(!none, NEEDS_A_POSITION),
            DialogButton::new(Role::Cancel, "Cancel", "Leave the Positions menu as it was"),
        ],
    )
}
