//! The guided Positions, Poise, Power Reserve and Complication tests for one bench.

use super::*;

/// The guided tests' state. One per bench.
pub(super) struct GuidedTest {
    /// The Power Reserve Test, while it runs and once ended, until a new
    /// test or a new session.
    pub(super) reserve: Option<reserve::Test>,
    /// The keeping picked for the next Power Reserve Test. It runs in the
    /// Current Position card's position: there is no second setting.
    pub(super) reserve_keep_sound: bool,
    /// The Power Reserve pane's Positions (#3062, pick 2A): the one
    /// position held, or a cycle the station's stand turns the watch
    /// through. Only with a stand; kept in the settings.
    pub(super) reserve_positions: RunDownPositions,
    /// A plan's Run Down step's positions, for the run its step starts:
    /// taken as that run begins, in place of `reserve_positions`.
    pub(super) reserve_plan_positions: Option<RunDownPositions>,
    /// The stand turning a cycled run, from its start until it ends.
    pub(super) reserve_stand: Option<reserve_cycle::ReserveStand>,
    /// Why the stand stopped turning the run's watch, in a sentence, until
    /// the next run.
    pub(super) reserve_fault: Option<String>,
    /// The take opened is a Power Reserve run's whose results can't be
    /// read: where it was in which position isn't known, as its session
    /// file names only the first (#3757).
    pub(super) reserve_unread: bool,
    /// When the running test last read the beats, audio seconds.
    pub(super) reserve_read_s: f64,
    /// When the running Power Reserve Test's hours were last measured,
    /// audio seconds.
    pub(super) reserve_hours_s: f64,
    /// All of them being read again in the background, and what at (#4681).
    pub(super) reserve_reading: Option<(
        power_reserve::ReadAt,
        std::thread::JoinHandle<super::power_reserve_pane::HoursSoFar>,
    )>,
    /// An opened take's Complication Test, its three stretches from the
    /// session file, read again once the take's beats are in (#1620).
    pub(super) complication_saved: Option<guided::Test>,
    /// A test ended with no watch picked: where it goes, asked.
    pub(super) test_keep: Option<TestKeep>,
    /// This take ran a Positions Test.
    pub(super) positions_take: bool,
    /// The position card's title as last drawn, for the words naming it.
    pub(super) position_card_title: &'static str,
    /// The Positions Test, while it runs and once finished, until a new
    /// test or a new session.
    pub(super) guided: Option<guided::Test>,
    /// The time the Positions Test didn't use, marked on the strip; kept
    /// after the test ends, until a new session.
    pub(super) guided_unused: Vec<(f64, f64, &'static str)>,
    /// The stretches the Positions Test measured, the one under way
    /// included, kept like `guided_unused`.
    pub(super) guided_measured: Vec<(f64, f64)>,
    /// The full-wind test's results the next test is set against as its
    /// 24 hour half: picked from `guided_choices`, or loaded from a file.
    pub(super) guided_earlier: Option<guided::FullWind>,
    /// An opened 24 hour half's saved results, which the pane shows again.
    pub(super) guided_saved: Option<guided::FullWind>,
    /// The sound cards its full-wind test and it were recorded on.
    pub(super) saved_cards: guided::Cards,
    /// For a watch set up for 24 Hours After, its full-wind tests from 12
    /// to 36 hours ago, newest first, for Compare With to pick from.
    pub(super) guided_choices: Vec<guided::FullWind>,
    /// Whether `guided_earlier` was loaded from a file, so it stays when
    /// the watch's takes are searched again.
    pub(super) guided_earlier_file: bool,
    /// A take being read to compare with: no saved Positions Test (#1851),
    /// or one read otherwise now than its results were (#4224).
    pub(super) compare_take: Option<compare_take::Reading>,
    /// The take `guided_earlier` was read from, and what it was read on.
    pub(super) compare_read: Option<compare_take::Of>,
    /// What `guided_choices` was found for: the watch, the Wind setting,
    /// the minute and the watch's takes folder. Any of them otherwise, it
    /// is searched for again, so a test passing the 12 hour mark, or a
    /// take added or removed, is seen.
    pub(super) guided_earlier_for: Option<FullWindKey>,
    /// For a watch, the next Positions Test is its 24 hours after half,
    /// set against the watch's own full-wind test (Wind on its toolbar).
    pub(super) guided_after: bool,
    /// A test set up on a clear Bench, waiting for Start Test on the
    /// Listen card: the Positions Test or the Power Reserve Test.
    pub(super) test_ready: Option<NewTake>,
    /// The test set up whose Start Test waits on the input opening: Stop
    /// while it opens sets it up again (#2735).
    pub(super) ready_while_opening: Option<NewTake>,
    /// The Current Position card as it was before New Test set a test up
    /// on the Bench: Cancel Test, or the test's take thrown away, puts it
    /// back, so the Bench is left as it was (#2340).
    pub(super) bench_before: Option<BenchBefore>,
    /// Stop Test… pressed on the Listen card, its question open.
    pub(super) stop_test_ask: bool,
    /// The Current Position card offers ten positions, the four 45°
    /// stops too, rather than six (its 6 | 10 switch, kept).
    pub(super) ten_positions: bool,
    /// The Current Position card's cursor, while it is out (#3286).
    pub(super) cursor: Option<super::position_card::Cursor>,
    /// Seconds of measuring in each position, for the next test. Its
    /// settling is the Settle the session keeps (`Session::settle_len`),
    /// the one record the strip and every test read.
    pub(super) guided_measure_s: f64,
    /// The Positions Test's picker: the positions the next test measures
    /// (#3705), kept in the settings. A plan's step has its own.
    pub(super) test_positions: RunDownPositions,
    /// The whole-sphere test picked in its place (#3064), kept in the
    /// settings: run only as [`TimegrapherApp::next_sphere`] has it.
    pub(super) test_sphere: Option<timegrapher_core::sphere::SphereSize>,
    /// The stand's move-through before a whole-sphere test.
    pub(super) move_through: Option<super::move_through::MoveThrough>,
    /// The guided test to begin once the ask before listening is
    /// answered, and for the Positions Test whether just after winding
    /// (`None`) or the 24 hour half.
    pub(super) guided_after_ask: Option<(guided::Kind, Option<guided::FullWind>)>,
    /// The Dynamic Poise pane's trial correction for the test on show
    /// (#2672).
    pub(super) poise_trial: poise_pane::TrialState,
    /// The Dynamic Poise pane's Wind and Compare With, and the tests
    /// read for them (#2672).
    pub(super) poise_compare: poise_pane::CompareState,
    /// The plan picked in the Test Plan pane's Plan menu, by its name
    /// (#3062).
    pub(super) plan: Option<String>,
    /// The station's stand turning the watch for the test, while it runs
    /// and until its last answers are in (#3030, S9b).
    pub(super) stand: Option<stand_turn::TestStand>,
    /// The station's stand turning the watch to a position picked on the
    /// Current Position card, until it is there (#3236).
    pub(super) card_turn: Option<card_turn::CardTurn>,
    /// Where in the take's sound the E-STOP held this bench's stand,
    /// until All Clear masks the stretch (#3285).
    pub(super) e_stop_from: Option<f64>,
    /// The Current Position card's stand is set up and connected, and
    /// nobody knows where it is ([`super::not_known`], #3449).
    pub(super) not_known: bool,
    /// The station's stand looked for and read now and then (#3656,
    /// #3658).
    pub(super) stand_watch: super::stand_watch::StandWatch,
    /// The station's microphone looked for while a plan waits (#4245).
    pub(super) mic_watch: super::plan_mic::MicWatch,
    /// Set Up changed the held stand's set-up (#3348): the measurement
    /// held part way measures its whole time again at the resume.
    pub(super) set_up_changed: bool,
    /// The test plan started on this bench, from Start Plan until another
    /// is set up (#3062, A4).
    pub(super) plan_run: Option<plan_run::Running>,
    /// The run's takes read as one run-down, from Open Run-Down until
    /// another take or plan is set up (#3272).
    pub(super) run_down: Option<super::run_down_view::RunDownView>,
    /// Open Run-Down pressed: it opens once the panes are drawn
    /// ([`TimegrapherApp::dock_ui`]).
    pub(super) run_down_asked: bool,
}

/// The Current Position card before a test was set up on it: its
/// position and its 6 | 10 switch.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BenchBefore {
    pub(super) position: Position,
    pub(super) ten: bool,
}

impl Default for GuidedTest {
    fn default() -> Self {
        Self {
            reserve: None,
            reserve_keep_sound: true,
            reserve_positions: RunDownPositions::Current,
            reserve_plan_positions: None,
            reserve_stand: None,
            reserve_fault: None,
            reserve_unread: false,
            reserve_read_s: 0.0,
            reserve_hours_s: f64::NEG_INFINITY,
            reserve_reading: None,
            complication_saved: None,
            test_keep: None,
            positions_take: false,
            position_card_title: "Current Position",
            guided: None,
            guided_unused: Vec::new(),
            guided_measured: Vec::new(),
            guided_earlier: None,
            guided_saved: None,
            saved_cards: [None, None],
            guided_choices: Vec::new(),
            guided_earlier_file: false,
            compare_take: None,
            compare_read: None,
            guided_earlier_for: None,
            guided_after: false,
            test_ready: None,
            ready_while_opening: None,
            bench_before: None,
            stop_test_ask: false,
            ten_positions: false,
            cursor: None,
            guided_measure_s: guided::MEASURE_S,
            test_positions: RunDownPositions::CycleSix,
            test_sphere: None,
            move_through: None,
            guided_after_ask: None,
            poise_trial: Default::default(),
            poise_compare: Default::default(),
            plan: None,
            stand: None,
            card_turn: None,
            e_stop_from: None,
            not_known: false,
            stand_watch: Default::default(),
            mic_watch: Default::default(),
            set_up_changed: false,
            plan_run: None,
            run_down: None,
            run_down_asked: false,
        }
    }
}
