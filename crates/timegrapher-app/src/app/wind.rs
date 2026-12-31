//! The watch's wind, on the Listen card (#1665, #1915): when it was last
//! fully wound, kept with the watch picked in Watches or for a Quick
//! Listen's session, set in the card's Wind field or by a test's Start,
//! and each take saved with its hours since then. A take begun or opened
//! has its own, whatever the watch's is set to since (#4187).

use super::*;
use timegrapher_core::full_wind;
use timegrapher_core::reading_text::{
    wind_before_take_words, wind_field_words, wind_since_words, WindFieldWords,
};

/// Whether Start on a test that begins at full wind (the Positions Test's
/// full-wind step, the Power Reserve Test) sets Full Wind Now by itself.
/// Peter, 14 Nov: "Yes, pressing Start on the full-wind step should set
/// Full Wind Now by itself." Recorded on #1665:
/// <https://github.com/peterhudson/timegrapher/issues/1665#issuecomment-6880962654>
pub(super) const START_SETS_FULL_WIND: bool = true;

/// The wind the card keeps.
#[derive(Default)]
pub(super) struct Wind {
    /// A Quick Listen's full wind, Unix seconds: a watch picked keeps its
    /// own in Watches.
    wound_at: Option<f64>,
    /// The wind of the take begun: its own from its start, so nothing set
    /// on another station, or in Watches, changes it (#4187). None before
    /// a take.
    of_take: Option<TakeWind>,
    /// The take on show, and its hours since full wind as its session file
    /// gives them, read once for it.
    shown: Option<(PathBuf, Option<f64>)>,
    /// The hours typed in Full Wind [ ] h ago, while its menu is open: it
    /// opens on the wind on show, never on hours typed before (#1990).
    pub(super) ago: Option<String>,
    /// The full wind a test's Start replaced, put back if the test's take
    /// is thrown away (#2001).
    before_test: Option<BeforeTest>,
}

/// The wind of a take begun.
struct TakeWind {
    /// Its full wind, Unix seconds; none where not given.
    wound: Option<f64>,
    /// Whether it was begun with no watch, and has been given none since.
    no_watch: bool,
    /// Whether it is that of the watch it was given since, never set by
    /// hand, though that comes to the same (#4509).
    from_watch: bool,
}

/// The full wind before a test's Start set it, and what it was set on:
/// a take thrown away leaves no facts behind, its Start's wind among
/// them (#2001), so this goes back, for the same watch and take only.
struct BeforeTest {
    /// A Quick Listen's full wind before the Start, Unix seconds; none
    /// where not given.
    wound: Option<f64>,
    /// The watch picked (its id) and its full wind before the Start, as
    /// kept in Watches; none for a Quick Listen.
    watch: Option<(String, Option<String>)>,
    /// The take's recording folder at the Start.
    take: Option<PathBuf>,
    /// The full wind the Start set, Unix seconds: one set since, on
    /// another station say, stays (#4187).
    set: Option<f64>,
}

/// A choice in the Wind part of a Set menu. Once a take has begun, its
/// choices count from the take's start (Norm on #1935).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum WindPick {
    Now,
    HoursAgo(f64),
    /// Full wind at the take's start.
    AtStart,
    /// Full wind these hours before the take began.
    HoursBefore(f64),
    NotGiven,
}

impl TimegrapherApp {
    /// When the watch on the stand was last fully wound, Unix seconds: the
    /// picked watch's, else the Quick Listen's; none where not given.
    pub(super) fn wound_unix(&self) -> Option<f64> {
        match self.open_watch() {
            Some(e) => e
                .watch
                .full_wind
                .as_deref()
                .and_then(full_wind::unix_of_utc),
            None => self.bench.take.wind.wound_at,
        }
    }

    /// A take begins: its wind is its own from here, starting from the
    /// watch's, or in a plan from the wind its Start Plan set (#4187).
    pub(super) fn take_gets_wind(&mut self) {
        let plan = self.bench.test.plan_run.as_ref();
        let wound = match plan.filter(|_| self.plan_running()) {
            Some(r) => Some(r.run.wound_unix()),
            None => self.wound_unix(),
        };
        let no_watch = self.open_watch().is_none();
        self.bench.take.wind.of_take = Some(TakeWind {
            wound,
            no_watch,
            from_watch: false,
        });
    }

    /// Pick the watch `id` for the Bench. A take begun with no watch and
    /// no wind takes the watch's now, and keeps it; one begun on a watch
    /// never takes another's (Walter 303 and Norm 263 on #4193).
    pub(super) fn pick_with_wind(&mut self, id: &str) {
        self.watches_view
            .pick(watches_view::Picked::watch(id.to_string()));
        let watchs = self.wound_unix();
        if let Some(t) = &mut self.bench.take.wind.of_take {
            if std::mem::take(&mut t.no_watch) && t.wound.is_none() {
                (t.wound, t.from_watch) = (watchs, true);
            }
        }
    }

    /// The session's take moved from `from`, in a watch or given one and
    /// not filed under it yet (#4344), to `to`: where its file let that
    /// watch go, so does its wind here
    /// (core [`full_wind`]'s `left_watch`), for the next watch to give its
    /// own (Felix 89 on #4321).
    pub(super) fn wind_left(&mut self, from: &Path, to: &Path) {
        let Ok(Some(l)) = &self.library else { return };
        let name = &self.bench.take.watch;
        let given = || l.watches.iter().find(|w| w.watch.name == *name);
        if l.watch_of(from).or_else(given).is_none() {
            return;
        }
        let named = read_manifest(to).ok().flatten().and_then(|(m, _)| m.watch);
        if named.is_some_and(|w| w.is_empty()) {
            if let Some(t) = &mut self.bench.take.wind.of_take {
                if t.wound.is_none() || t.from_watch {
                    (t.wound, t.no_watch, t.from_watch) = (None, true, false);
                }
            }
        }
    }

    /// No take: the wind is the watch's again.
    pub(super) fn take_wind_goes(&mut self) {
        self.bench.take.wind.of_take = None;
    }

    /// Full wind at `at` (Unix seconds; none for Not Given), for the watch
    /// and the take begun.
    pub(super) fn set_wound(&mut self, at: Option<f64>) {
        self.set_watch_wound(at);
        self.set_take_wound(self.wound_unix());
    }

    /// Full wind at `at` for the take begun alone, where one is.
    fn set_take_wound(&mut self, at: Option<f64>) {
        if let Some(t) = &mut self.bench.take.wind.of_take {
            (t.wound, t.from_watch) = (at, false);
        }
    }

    /// The hours since full wind the take is saved with, where they are
    /// those of the watch it was given ([`Recorder::set_wind_h_from_watch`]).
    pub(super) fn wind_h_from_watch(&self) -> Option<f64> {
        let given = self.bench.take.wind.of_take.as_ref();
        let watchs = given.is_some_and(|t| t.from_watch) && self.test_wind_h().is_none();
        self.take_wind_h().filter(|_| watchs)
    }

    /// Full wind at `at` for the takes to come, not the one begun: kept
    /// with the watch picked, else for the Quick Listen.
    pub(super) fn set_watch_wound(&mut self, at: Option<f64>) {
        if self.open_watch().is_none() {
            self.bench.take.wind.wound_at = at;
            return;
        }
        self.set_watch_wind(at.map(|t| {
            timegrapher_core::recorder::utc(
                std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(t.max(0.0)),
            )
        }));
    }

    /// The watch picked's full wind, UTC as kept in Watches, saved.
    fn set_watch_wind(&mut self, utc: Option<String>) {
        let Some(mut w) = self.open_watch().map(|e| e.watch.clone()) else {
            return;
        };
        w.full_wind = utc;
        let saved = match &mut self.library {
            Ok(Some(lib)) => lib.update(&w),
            _ => Err("there is no Watches folder".into()),
        };
        if let Err(e) = saved {
            self.error(format!("Couldn't save the wind to {}: {e}", w.name));
        }
    }

    /// Set the next test against the `i`th of the watch's full-wind tests
    /// on offer.
    pub(super) fn pick_full_wind(&mut self, i: usize) {
        let Some(f) = self.bench.test.guided_choices.get(i).cloned() else {
            return;
        };
        let takes = self.open_watch().map(|e| e.dir.join(library::TAKES));
        match takes.and_then(|t| guided::full_winds(&t).find(|(_, k)| *k == f)) {
            Some((dir, _)) => self.compare_with_results(dir, compare_take::Results::Listed),
            None => self.set_compare_with(Some(f), false),
        }
    }

    /// A watch picked: a Quick Listen's wind is let go.
    pub(super) fn forget_quick_wind(&mut self) {
        self.bench.take.wind.wound_at = None;
    }

    /// A test that begins at full wind has started, where
    /// [`START_SETS_FULL_WIND`]: full wind at its take's start when its
    /// Start began the take (`fresh`), else now. A test started on a take
    /// already listening leaves that take no wind, as a full wind after it
    /// began gives none (Norm on #1935: never moved earlier to fill one).
    pub(super) fn started_from_full_wind(&mut self, fresh: bool) {
        // A plan's steps keep the wind Start Plan set (#3062): a Full
        // Wind step later in the plan is not wound again.
        if START_SETS_FULL_WIND && !self.plan_running() {
            self.bench.take.wind.before_test = Some(BeforeTest {
                wound: self.bench.take.wind.wound_at,
                watch: self
                    .open_watch()
                    .map(|e| (e.watch.id.clone(), e.watch.full_wind.clone())),
                take: self.recording_dir(),
                set: None,
            });
            let now = guided::unix_now();
            let began = self.recording_began_unix().filter(|_| fresh);
            self.set_wound(Some(began.unwrap_or(now)));
            let set = self.wound_unix();
            if let Some(before) = &mut self.bench.take.wind.before_test {
                before.set = set;
            }
        }
    }

    /// A Power Reserve Test found the watch stopped: it is let down, so
    /// its full wind no longer holds, and the field and the takes after
    /// say Not given. The test's own take keeps its wind from its start
    /// ([`reserve::Test::wind_h`]); thrown away, the stop still stands
    /// (#2001).
    pub(super) fn wind_let_down(&mut self) {
        self.bench.take.wind.before_test = None;
        self.set_watch_wound(None);
    }

    /// The take begun is about to go: thrown away, from the Keep question
    /// or by a new take or session not saving it, the wind its test's
    /// Start set goes back to what it was before (#2001). A take saved, or
    /// kept as its analysis (Save Analysis Only…, or as it goes), keeps
    /// it; so does a watch or take other than the Start's, and one whose
    /// wind was set again since. Called once per take, before its recording is let go.
    pub(super) fn take_thrown_away(&mut self) {
        let kept = self.bench.session.saved_to().is_some()
            || self.bench.keeping.analysis_kept_to.is_some()
            || self
                .bench
                .session
                .recorder
                .as_ref()
                .is_some_and(|r| timegrapher_core::checkpoint::exists(r.dir()));
        // A test begun on this take: thrown away, its Bench goes back too
        // (#2340); kept, it stays as the test left it.
        if self.bench.test.guided.is_some() || self.bench.test.reserve.is_some() {
            self.bench_back(kept);
        }
        let Some(before) = self.bench.take.wind.before_test.take() else {
            return;
        };
        if kept || before.take != self.recording_dir() || before.set != self.wound_unix() {
            return;
        }
        let watch = self.open_watch().map(|e| e.watch.id.clone());
        match before.watch {
            Some((id, utc)) if watch.as_ref() == Some(&id) => self.set_watch_wind(utc),
            None if watch.is_none() => self.bench.take.wind.wound_at = before.wound,
            _ => {}
        }
    }

    /// The take's recording folder; none without one.
    pub(super) fn recording_dir(&self) -> Option<PathBuf> {
        Some(self.bench.session.recorder.as_ref()?.dir().to_path_buf())
    }

    /// When the take's recording began, Unix seconds; none without one.
    pub(super) fn recording_began_unix(&self) -> Option<f64> {
        let r = self.bench.session.recorder.as_ref()?;
        full_wind::unix_of_utc(r.started_utc())
    }

    /// When the take begun began, Unix seconds: its recording's start,
    /// else now while it listens; none before a take.
    pub(super) fn began_unix(&self) -> Option<f64> {
        self.bench.recording.live.as_ref()?;
        Some(self.recording_began_unix().unwrap_or_else(guided::unix_now))
    }

    /// The full wind of the take begun, its own, Unix seconds; before a
    /// take, the watch's.
    pub(super) fn take_wound(&self) -> Option<f64> {
        match &self.bench.take.wind.of_take {
            Some(t) => t.wound,
            None => self.wound_unix(),
        }
    }

    /// Hours since the watch's full wind at `at_unix`, to a tenth.
    fn wind_h_at(&self, at_unix: f64) -> Option<f64> {
        Some(full_wind::hours_since(self.wound_unix()?, at_unix))
    }

    /// The take's hours since full wind at its start, as it is saved:
    /// none for a full wind after it began ([`full_wind::wind_h_at_start`]).
    pub(super) fn take_wind_h(&self) -> Option<f64> {
        let wound = self.take_wound()?;
        match self.recording_began_unix() {
            Some(began) => full_wind::wind_h_at_start(wound, began),
            None => Some(full_wind::hours_since(wound, guided::unix_now())),
        }
    }

    /// Each entry's hours since full wind, as a take saves them: a
    /// Positions Test's 24 hour half its own, from its full-wind test; a
    /// Power Reserve Test's its own from its start (#2001); any other
    /// take the card's.
    pub(super) fn entry_wind_h(&self) -> Option<f64> {
        self.test_wind_h().or_else(|| self.take_wind_h())
    }

    /// The hours since full wind a test gives its entries itself.
    fn test_wind_h(&self) -> Option<f64> {
        let test = &self.bench.test;
        let guided = test.guided.as_ref().and_then(|t| t.wind_h());
        guided.or_else(|| test.reserve.as_ref().and_then(|t| t.wind_h))
    }

    /// The take on show's hours since full wind (inner none where not
    /// given), or none with no take on show.
    pub(super) fn shown_wind(&mut self) -> Option<Option<f64>> {
        let Some(take) = self.take_on_show() else {
            self.bench.take.wind.shown = None;
            return None;
        };
        if self.bench.take.wind.shown.as_ref().map(|s| &s.0) != Some(&take) {
            let h = read_manifest(&take)
                .ok()
                .flatten()
                .and_then(|(m, _)| full_wind::take_wind_h(&m));
            self.bench.take.wind.shown = Some((take, h));
        }
        self.bench.take.wind.shown.as_ref().map(|s| s.1)
    }

    /// Set Wind on the take `take`: its hours since full wind given
    /// (`wind_h`) or not, written through core, and its row and the card
    /// read again.
    pub(super) fn set_take_wind(&mut self, take: &Path, wind_h: Option<f64>) {
        if let Some(why) = self.take_wind_refused(take) {
            return self.error(why);
        }
        self.write_take_wind(take, wind_h);
    }

    /// Why the wind of `take` can't be written now, from the card or from
    /// Set Wind (Felix on #1947): the session's own saved take, whose next
    /// save would undo it, or a take being kept, recorded or read, whose
    /// session file is about to be replaced. On any bench (#1862). Nor in a
    /// Watches folder this copy of the app may only read (#3944).
    pub(super) fn take_wind_refused(&mut self, take: &Path) -> Option<String> {
        self.take_fact_refused(take, crate::take_wind::HELD)
    }

    /// [`Self::take_wind_refused`] for a fact of the take whose words for a
    /// take a session holds are `held_words`.
    pub(super) fn take_fact_refused(&mut self, take: &Path, held_words: &str) -> Option<String> {
        let held = |a: &mut Self| (a.take_held().as_deref() == Some(take)).then_some(());
        if self.any_bench(held).is_some() {
            return Some(held_words.into());
        }
        // A move holds the folder read-only too, but ends (#2718).
        if self.moving_holds(take) {
            return Some(super::library_folder::MOVING_NOW.into());
        }
        self.only_reads(take).or_else(|| self.take_busy(take, true))
    }

    /// The take `take`'s hours since full wind written into its session
    /// file through core, and its row and the card read again, on every
    /// tab (#4206).
    fn write_take_wind(&mut self, take: &Path, wind_h: Option<f64>) {
        if self.moving_refuses(take) {
            return;
        }
        if let Err(e) = full_wind::set_take_wind_h(take, wind_h) {
            return self.error(format!("Couldn't set the take's wind: {e}"));
        }
        self.any_bench(|a| {
            a.bench.take.wind.shown = None;
            if a.take_on_show().as_deref() == Some(take) {
                a.shown_test_wind(take, wind_h);
            }
            None::<()>
        });
        self.scan_library();
    }

    /// The bench's take, moved to `to`: its test on show has the hours since
    /// full wind its session file gives it now, as the watch it went to, or
    /// left, changes them (#4633).
    pub(super) fn moved_test_wind(&mut self, to: &Path) {
        let take = self.take_on_show().or_else(|| self.take_held());
        let Some(take) = take.filter(|t| t.starts_with(to)) else {
            return;
        };
        if let Ok(Some((m, _))) = read_manifest(&take) {
            self.shown_test_wind(&take, full_wind::take_wind_h(&m));
        }
    }

    /// The test on show, of the take in `take`, begun `wind_h` after full
    /// wind. Hours being read again start from that too.
    fn shown_test_wind(&mut self, take: &Path, wind_h: Option<f64>) {
        self.saved_test_wind(take);
        if let Some(t) = &mut self.bench.test.reserve {
            t.results = t.results.take().map(|r| r.begun_at(wind_h));
            self.bench.results.bg.old_hours = None;
        }
    }

    /// The saved results on show, a 24 hour half's from the take in `dir`,
    /// take that take's wind for their heading, comparison and exports, as
    /// the Listen card and Watches give it: Set Wind writes it to the
    /// session file alone (#1990). With none given there, the test's own.
    pub(super) fn saved_test_wind(&mut self, dir: &Path) {
        let Some(saved) = &mut self.bench.test.guided_saved else {
            return;
        };
        let Some(own) = results_again::kept(dir).ok().and_then(|f| f.wind_h) else {
            return;
        };
        let take = read_manifest(dir)
            .ok()
            .flatten()
            .and_then(|(m, _)| full_wind::take_wind_h(&m));
        saved.wind_h = Some(take.unwrap_or(own));
    }

    /// The Listen card's Wind field (#1915). A take opened, or begun
    /// (running or stopped), shows its hours from full wind to its start,
    /// set from the field counting from its start (#1935); a test that
    /// sets its own wind (Positions, Power Reserve) holds it fixed. Before a take, the watch's wind
    /// now, counting up, set from the field.
    pub(super) fn wind_field(&mut self) -> WindField {
        if let Some(h) = self.shown_wind() {
            return WindField::began(h, true);
        }
        if self.bench.recording.live.is_some() {
            // The Positions Test and a Power Reserve Test set their own
            // wind; a Dynamic Poise or Complication Test doesn't (Gus). A
            // plan's steps all count from the one it began at (#3666).
            let own = self.reserve_is_test()
                || self.plan_running()
                || self
                    .bench
                    .test
                    .guided
                    .as_ref()
                    .is_some_and(|t| t.kind == guided::Kind::Positions);
            return WindField::began(self.entry_wind_h(), !own);
        }
        let h = self.wind_h_at(guided::unix_now());
        WindField {
            words: wind_field_words(h, false),
            hover: format!("{}. {WIND_HINT}", wind_since_words(h)),
            settable: self.position_editable(),
            given: h.is_some(),
            says_click: false,
        }
    }

    /// Act on a choice in the Wind menu. A take opened has it written
    /// into its session file; once a take has begun, a take already saved
    /// is given its new wind at once (#1935).
    pub(super) fn pick_wind(&mut self, pick: WindPick) {
        if let Some(take) = self.take_on_show() {
            let h = match pick {
                WindPick::Now | WindPick::AtStart => Some(0.0),
                WindPick::HoursAgo(h) | WindPick::HoursBefore(h) => Some(h.max(0.0)),
                WindPick::NotGiven => None,
            };
            return self.set_take_wind(&take, h);
        }
        let now = guided::unix_now();
        let began = self.began_unix().unwrap_or(now);
        // A wind given by hand is newer than any a test's Start replaced:
        // nothing goes back if the test is then thrown away (Vernon on #2031).
        self.bench.take.wind.before_test = None;
        let at = match pick {
            WindPick::Now => Some(now),
            WindPick::HoursAgo(h) => Some(now - h.max(0.0) * 3600.0),
            WindPick::AtStart => Some(began),
            WindPick::HoursBefore(h) => Some(began - h.max(0.0) * 3600.0),
            WindPick::NotGiven => None,
        };
        if self.take_wound() == self.wound_unix() {
            self.set_wound(at);
        } else {
            // The watch was wound, or its wind set, elsewhere since: that
            // stays, and this is the take's alone (#4187).
            self.set_take_wound(at);
        }
        if self.bench.recording.live.is_some() {
            self.resave_take_wind();
        }
    }

    /// The take begun, saved already: its session file given the wind as
    /// its next save would write it, and its row read again.
    fn resave_take_wind(&mut self) {
        if let Some(take) = self.bench.session.saved_to().map(Path::to_path_buf) {
            self.write_take_wind(&take, self.entry_wind_h());
        }
    }

    /// The Wind menu in `ui`: its pick, once one is made, and the menu
    /// closed.
    pub(super) fn wind_menu(&mut self, ui: &mut egui::Ui) -> Option<WindPick> {
        let shown = self.shown_wind();
        let begun = shown.is_some() || self.bench.recording.live.is_some();
        let mut ago = self.bench.take.wind.ago.take().unwrap_or_else(|| {
            let h = match shown {
                Some(h) => h,
                None if begun => self.entry_wind_h(),
                None => self.wind_h_at(guided::unix_now()),
            };
            fields::plain(h.unwrap_or(0.0))
        });
        let picked = wind_choices(ui, &mut ago, begun);
        if picked.is_some() {
            ui.close();
        } else {
            self.bench.take.wind.ago = Some(ago);
        }
        picked
    }
}

/// The Listen card's Wind field as it stands.
pub(super) struct WindField {
    /// Its words in each of its widths: "Full 2.0 h ago" before a take,
    /// "Began 2.0 h after full" from its start, "Not given".
    pub words: WindFieldWords,
    /// The wind in full, and what the field does.
    pub hover: String,
    /// Whether it opens the Wind menu.
    pub settable: bool,
    /// Whether its hover already says what a click does.
    pub says_click: bool,
    /// Whether a wind is given: muted where not.
    pub given: bool,
}

impl WindField {
    /// A take's wind, hours from full wind to its start: set from the
    /// field (`settable`), or fixed by its test (Hugh on #1947).
    fn began(h: Option<f64>, settable: bool) -> Self {
        let fact = wind_before_take_words(h);
        let hover = match (settable, h) {
            (false, _) => format!("{fact}. {WIND_TEST_HINT}"),
            (true, Some(_)) => format!("{fact}, saved with the take. {WIND_CHANGE_CLICK}"),
            (true, None) => format!("{fact}. {WIND_SET_CLICK}"),
        };
        WindField {
            words: wind_field_words(h, true),
            hover,
            settable,
            given: h.is_some(),
            says_click: settable,
        }
    }
}

/// The Wind field's hover before a take.
const WIND_HINT: &str = "When the watch was last fully wound. Each take is saved with the \
     hours from then to its start. Set it here before a take: Full Wind Now, some hours ago, \
     or Not Given.";

/// What a click on the Wind field of a take with a wind does.
const WIND_CHANGE_CLICK: &str = "Click to change it, counted from Start.";

/// What a click on the Wind field of a take with none does.
const WIND_SET_CLICK: &str = "Click to set it, counted from Start.";

/// The Wind field's hover in a test that keeps its own wind.
const WIND_TEST_HINT: &str = "Set by the test, and saved with its take.";

/// The Wind menu: Full Wind Now, Full Wind [ ] h ago with its hours
/// typed in `ago`, and Not Given; once a take has begun (`begun`), Full
/// Wind at Start and Full Wind [ ] h before Start, never after (Norm on
/// #1935; Hugh's words). The one picked.
fn wind_choices(ui: &mut egui::Ui, ago: &mut String, begun: bool) -> Option<WindPick> {
    let mut picked = None;
    let (first, hours, unit): (_, fn(f64) -> WindPick, _) = if begun {
        (
            ("Full Wind at Start", WindPick::AtStart),
            WindPick::HoursBefore,
            "h before Start",
        )
    } else {
        (
            ("Full Wind Now", WindPick::Now),
            WindPick::HoursAgo,
            "h ago",
        )
    };
    if ui.selectable_label(false, first.0).clicked() {
        picked = Some(first.1);
    }
    ui.horizontal(|ui| {
        let typed = fields::parse_number(ago).filter(|h| *h >= 0.0);
        if ui
            .add_enabled(typed.is_some(), egui::Button::new("Full Wind").frame(false))
            .clicked()
        {
            picked = typed.map(hours);
        }
        let field = ui.add(egui::TextEdit::singleline(ago).desired_width(36.0));
        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            picked = typed.map(hours);
        }
        ui.label(unit);
    });
    if ui.selectable_label(false, "Not Given").clicked() {
        picked = Some(WindPick::NotGiven);
    }
    picked
}

#[cfg(test)]
#[path = "../app_wind_tests.rs"]
mod tests;
