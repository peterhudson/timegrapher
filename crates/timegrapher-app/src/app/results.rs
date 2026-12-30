//! The readings worked out for the take on show and the runs in the
//! background that read them, for one bench.

use super::*;

/// A reading the strip worked out, and what it rested on then
/// ([`timegrapher_core::live::LiveAnalyzer::rests_on`]).
pub(super) type StripPoint = (TrendPoint, Option<u64>);

/// What the bench has read from the take on show, and what it is reading.
pub(super) struct Results {
    /// Readings worked out afresh over the strip's window when the run kept
    /// for the whole take is too sparse there, with what they were for.
    pub(super) strip_points: Option<(StripKey, Vec<StripPoint>)>,
    /// The strip's lines thinned from a run far closer than it can show.
    pub(super) strip_lines: Option<super::paper_strip::StripLines>,
    /// What each chart draws, by its reading.
    pub(super) chart_kept: [Option<super::charts::ChartKept>; 3],
    /// Core's readings the Distributions pane counts (#1144), what they were
    /// read for and up to, and the run in the background that replaces them.
    pub(super) dist_readings: Option<result_keys::DistRead<DistReadings>>,
    pub(super) dist_job: Option<result_keys::DistRead<std::sync::mpsc::Receiver<DistReadings>>>,
    /// Sound read from the recording for the Scope once stopped: the
    /// take and stretch asked for (seconds) and what was read of it.
    pub(super) scope_audio: Option<ScopeRead>,
    /// Each beat's trace once drawn, so a beat stays on the Scope (fading
    /// as newer ones come) after the live engine has let its sound go.
    pub(super) scope_traces: std::collections::VecDeque<(ScopeKey, Vec<f32>)>,
    pub(super) scope_job: Option<std::sync::mpsc::Receiver<ScopeRead>>,
    /// The steadiness tests' latest answer over the session, and the run
    /// in the background that will replace it.
    pub(super) steady: Option<(Revision, Steadiness)>,
    pub(super) steady_job: Option<SteadyJob>,
    /// The Average Over the steadiness panes last looked at. Which
    /// stretches hear no watch, so what the tests leave out, rests on it
    /// (Norm on #2451). None until the panes first look.
    pub(super) steady_average_s: Option<f64>,
    /// What the steadiness answers and the run under way left out as
    /// unheard, each as it was read.
    pub(super) steady_heard: SteadyHeard,
    /// The steadiness answers and the run under way, put aside on a new
    /// Average Over until the readings at it are read, then kept where
    /// they leave out what it does, else dropped (#2980).
    pub(super) steady_parked: Option<SteadyParked>,
    /// The step the steadiness run under way is on, and when it started.
    pub(super) steady_work: (
        std::sync::Arc<std::sync::atomic::AtomicU8>,
        std::time::Instant,
    ),
    pub(super) trend: Vec<TrendPoint>,
    /// Changes when readings already in [`Self::trend`] are read again or
    /// let go, never as new ones come in.
    pub(super) trend_run: u64,
    /// What the readings in [`Self::trend`] were read on: the revision
    /// and Average Over.
    pub(super) trend_key: TrendKey,
    /// Whether what [`Self::trend`] hears in the position now is no more
    /// than chance (`TimegrapherApp::settle_chance`).
    pub(super) by_chance: bool,
    /// The take ([`Revision`]'s `opens`) that was last answered for.
    pub(super) chance_of: Option<u64>,
    /// Whether the whole take reads as a watch, as last read and what it
    /// was asked on (`TimegrapherApp::watch_in_whole`); and the same under
    /// way.
    pub(super) watch_in_whole: std::cell::RefCell<Option<(WholeAsked, bool)>>,
    pub(super) watch_job: std::cell::RefCell<Option<take_reads::Job<WholeAsked, bool>>>,
    /// The noise before the watch in each run read, start and end, as last
    /// read and what it was asked on (`TimegrapherApp::settle_lead`); and
    /// the same under way.
    pub(super) leads: Option<(LeadAsked, Vec<(f64, f64)>)>,
    pub(super) lead_job: Option<take_reads::Job<LeadAsked, Vec<(f64, f64)>>>,
    /// [`Self::trend`] with none heard in [`Self::leads`], and the
    /// [`Self::trend_run`] it is of; none where there is no such noise.
    pub(super) unled: Option<(u64, Vec<TrendPoint>)>,
    /// The end of the read as a file the run was last read again on, in a
    /// take's first minute.
    pub(super) trend_read_to: Option<f64>,
    /// The seconds the reading cards' sparklines have read
    /// ([`TimegrapherApp::spark_trend`]).
    pub(super) sparks: std::cell::RefCell<readouts::SparkKept>,
    /// The last [`TimegrapherApp::whole_take`] and what it was read from.
    pub(super) whole_take: std::cell::RefCell<Option<(WholeKey, Option<WholeTake>)>>,
    /// The last stopped card's own span read, and what it was read from
    /// (`TimegrapherApp::own_span_read`).
    pub(super) own_span: std::cell::RefCell<Option<(WholeKey, Option<WholeTake>)>>,
    /// The last [`TimegrapherApp::free_table`] and what it was read from.
    pub(super) free_table: std::cell::RefCell<Option<(FreeKey, Option<guided::FreeTable>)>>,
    /// The next table while listening, read in the background, and what
    /// it is read from.
    pub(super) free_job: std::cell::RefCell<Option<FreeJob>>,
    /// What the last table keeps for the next one to be read from.
    pub(super) free_fits: std::cell::RefCell<timegrapher_core::session::KeptFits>,
    /// The whole take being read in the background for the window.
    pub(super) whole_job: std::cell::RefCell<Option<take_reads::Job<WholeKey, Option<WholeTake>>>>,
    /// The beat rate last heard in a stopped take that hears no watch at
    /// the one set, and what it was listened for in
    /// (`TimegrapherApp::other_rate_wanted`); and the same under way.
    pub(super) other_rate: std::cell::RefCell<Option<(OtherRateKey, Option<u32>)>>,
    pub(super) other_rate_job:
        std::cell::RefCell<Option<take_reads::Job<OtherRateKey, Option<u32>>>>,
    /// The charts' run and a long take's run being read in the background.
    pub(super) bg: take_reads::Background,
    /// The tick and tock sound every few seconds of this session, and one
    /// worked out from the file for a moment that history doesn't cover.
    pub(super) sound_history: Vec<(f64, scope_panes::Kept)>,
    /// The profiles worked out from the recording at a moment, with the
    /// take and settings revision they were read for.
    pub(super) sound_at: Option<(SoundKey, Profiles)>,
    pub(super) sound_job: Option<(SoundKey, std::sync::mpsc::Receiver<Profiles>)>,
}

impl Default for Results {
    fn default() -> Self {
        Self {
            strip_points: None,
            strip_lines: None,
            chart_kept: Default::default(),
            dist_readings: None,
            dist_job: None,
            scope_audio: None,
            scope_traces: std::collections::VecDeque::new(),
            scope_job: None,
            steady: None,
            steady_job: None,
            steady_average_s: None,
            steady_heard: SteadyHeard::default(),
            steady_parked: None,
            steady_work: (Default::default(), std::time::Instant::now()),
            trend: Vec::new(),
            trend_run: 0,
            trend_key: TrendKey::default(),
            by_chance: false,
            chance_of: None,
            watch_in_whole: Default::default(),
            watch_job: Default::default(),
            leads: None,
            lead_job: None,
            unled: None,
            trend_read_to: None,
            sparks: Default::default(),
            whole_take: Default::default(),
            own_span: Default::default(),
            free_table: Default::default(),
            free_job: Default::default(),
            free_fits: Default::default(),
            whole_job: Default::default(),
            other_rate: Default::default(),
            other_rate_job: Default::default(),
            bg: Default::default(),
            sound_history: Vec::new(),
            sound_at: None,
            sound_job: None,
        }
    }
}

/// What whether a whole take reads as a watch was asked on.
#[derive(Debug, Clone)]
pub(super) struct WholeAsked {
    /// The take ([`Revision`]'s `opens`).
    pub(super) opens: u64,
    /// [`Results::trend_run`]: a mask, a move, a new clock or a stop reads
    /// the readings again.
    pub(super) run: u64,
    /// How many readings heard a watch, and how many none.
    pub(super) heard: usize,
    pub(super) unheard: usize,
}

impl WholeAsked {
    /// Whether the answer `watch` to this stands for `now`.
    pub(super) fn stands(&self, now: &Self, watch: bool) -> bool {
        self.run == now.run
            && if watch {
                now.unheard <= self.unheard
            } else {
                now.heard <= self.heard
            }
    }
}

/// What the noise before the watch was asked on.
#[derive(Debug, Clone)]
pub(super) struct LeadAsked {
    /// The take, and the run of its readings, as [`WholeAsked`]'s.
    pub(super) opens: u64,
    pub(super) run: u64,
    /// Where each run read starts.
    pub(super) starts: Vec<f64>,
    /// The last stretch the readings hear a watch in; none when none does.
    pub(super) stretch: Option<(f64, f64)>,
}

impl LeadAsked {
    /// Whether the answer to this stands for `now`: not once a watch is
    /// heard anew, as it is put on, nor once it is heard twice as long,
    /// since one is known by its first 20 s. So a watch heard on and on is
    /// asked about ever less often.
    pub(super) fn stands(&self, now: &Self) -> bool {
        let same = self.run == now.run && self.starts == now.starts;
        let near = self
            .stretch
            .zip(now.stretch)
            .is_some_and(|(was, is)| was.0 == is.0 && is.1 - is.0 < 2.0 * (was.1 - was.0));
        same && near
    }
}

/// The steadiness run in the background: the [`Revision`] it reads, and
/// where its answer comes.
pub(super) struct SteadyJob {
    pub(super) rev: Revision,
    pub(super) rx: std::sync::mpsc::Receiver<steady::Answer>,
}

/// What the steadiness tests leave out of a take that rests on the
/// Average Over: the stretches no reading hears a watch in
/// ([`timegrapher_core::heard_read::Heard::left_out`]) and the heard parts
/// of the runs read ([`TimegrapherApp::heard_runs`]). Two reads with the
/// same give the same answer, to the bit (#2980).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HeardKey {
    pub(super) left_out: Vec<(f64, f64)>,
    pub(super) heard: Vec<(f64, f64)>,
}

/// The [`HeardKey`] each steadiness answer and the run under way were
/// read on, where known.
#[derive(Default)]
pub(super) struct SteadyHeard {
    pub(super) job: Option<HeardKey>,
    pub(super) tests: Option<HeardKey>,
    pub(super) isochronism: Option<HeardKey>,
}

/// The steadiness answers and the run under way, put aside while the
/// readings at a new Average Over are read (#2980).
pub(super) struct SteadyParked {
    pub(super) job: Option<SteadyJob>,
    pub(super) tests: Option<(Revision, Steadiness)>,
    pub(super) isochronism: Option<(Revision, steady::IsochronismAlone)>,
}

impl Results {
    /// Let go of what was read of the stretches a watch is heard in, as
    /// other stretches count now.
    pub(super) fn let_go_heard(&mut self) {
        (self.dist_readings, self.dist_job) = (None, None);
        (self.steady, self.steady_job) = (None, None);
        (self.steady_parked, self.bg.isochronism) = (None, None);
    }

    /// Let go of the readings and sounds past `t` seconds, and of a run
    /// being read.
    pub(super) fn let_go_past(&mut self, t: f64) {
        self.bg.trend = None;
        self.trend.retain(|p| p.t <= t);
        self.trend_run += 1;
        self.sound_history.retain(|h| h.0 <= t);
    }
}
