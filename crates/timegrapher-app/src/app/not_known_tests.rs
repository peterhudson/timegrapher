//! A servo stand whose position isn't known (#3449), with a stand of the
//! test's own in core's place.

use super::*;
use crate::app::card_turn::tests::{
    follow_until_let_go, found, idle, paired, pane_texts, settles_left_out,
};
use crate::app::position_card::StandDoing;
use crate::app::recording::opening::HOLD_OPEN;
use crate::app::stand_turn::tests::{
    open_fakes, open_fakes_cut_short, open_fakes_failing_at, open_fakes_holding, Log, UNREADY,
};
use timegrapher_core::capture::{Block, Event};
use timegrapher_core::session::Position as CorePosition;
use timegrapher_core::stand::pairing;
use timegrapher_core::synth::{generate, SynthConfig};

/// A bench listening from its start, through the app's own opening, and
/// what its input hears next.
pub(in crate::app) struct Heard {
    pub(in crate::app) app: TimegrapherApp,
    input: std::sync::mpsc::Sender<Event>,
    dir: std::path::PathBuf,
    blocks: u64,
}

impl Drop for Heard {
    fn drop(&mut self) {
        self.app.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Heard {
    pub(in crate::app) fn from(mut app: TimegrapherApp, tag: &str) -> Heard {
        let dir = std::env::temp_dir().join(format!("otg-not-known-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        HOLD_OPEN.with(|h| h.set(true));
        app.start_microphone();
        HOLD_OPEN.with(|h| h.set(false));
        let (c, input) = crate::app::tests::quiet_input(&dir);
        app.opened_with(c);
        assert!(app.running(), "{:?}", app.message);
        Heard {
            app,
            input,
            dir,
            blocks: 0,
        }
    }

    /// `seconds` of a watch ticking, and a frame after.
    pub(in crate::app) fn hears(&mut self, seconds: f64) {
        self.sent(seconds);
        self.takes_in();
    }

    fn takes_in(&mut self) {
        while self.app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
        // The figures are read in the background, which sound sent faster
        // than it is heard outruns.
        if let Some(live) = self.app.bench.recording.live.as_mut() {
            live.read_as_file_now();
        }
        self.app.follow_not_known();
    }

    /// `seconds` of a watch ticking, not yet taken in.
    fn sent(&mut self, seconds: f64) {
        let cfg = SynthConfig {
            duration_s: seconds,
            ..Default::default()
        };
        self.sent_sound(&generate(&cfg, |_| 280.0, |_| 0.0).samples);
    }

    /// [`Self::hears`] with a sound of the test's own.
    pub(in crate::app) fn hears_sound(&mut self, sound: &[f32]) {
        self.sent_sound(sound);
        self.takes_in();
    }

    fn sent_sound(&mut self, sound: &[f32]) {
        for samples in sound.chunks(960) {
            let at = std::time::UNIX_EPOCH
                + std::time::Duration::from_micros(3_000_000 + self.blocks * 20_000);
            self.blocks += 1;
            let samples = samples.to_vec();
            self.input
                .send(Event::Audio(Block { samples, at }))
                .unwrap();
        }
    }

    pub(in crate::app) fn now(&self) -> f64 {
        self.app.heard_now().unwrap()
    }

    /// The pick's turn arrives.
    pub(in crate::app) fn arrives(&mut self) {
        let now = self.app.heard_now();
        follow_until_let_go(&mut self.app, now);
        self.app.follow_not_known();
    }

    /// What a crash now would leave of the take.
    pub(in crate::app) fn cut_off(&self, to: &str) -> std::path::PathBuf {
        let recorder = self.app.bench.session.recorder.as_ref().unwrap();
        let to = self.dir.join(to);
        std::fs::create_dir_all(&to).unwrap();
        for f in std::fs::read_dir(recorder.dir()).unwrap().flatten() {
            std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
        }
        to
    }

    /// The take saved now, and its session file.
    pub(in crate::app) fn saved(&mut self, to: &str) -> (std::path::PathBuf, Manifest) {
        self.app.save_into(&self.dir.join(to));
        self.app.wait_for_save();
        let at = self.app.bench.session.saved_to().expect("saved").to_owned();
        let m = read_manifest(&at).unwrap().unwrap();
        (at, m.0)
    }
}

/// The texts one frame of the Current Position card draws.
pub(in crate::app) fn card_texts(app: &mut TimegrapherApp) -> Vec<String> {
    let ctx = crate::app::tests::themed();
    let mut texts = Vec::new();
    for compact in [false, true] {
        let out = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let at = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(300.0, 130.0));
                let mut card = ui.new_child(egui::UiBuilder::new().max_rect(at));
                app.position_card(&mut card, compact);
            });
        });
        texts.extend(out.shapes.iter().filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        }));
    }
    texts
}

pub(in crate::app) fn names_any(texts: &[String]) -> bool {
    Position::TEN.iter().any(|p| {
        texts
            .iter()
            .any(|t| t.starts_with(p.name_in(Default::default())))
    })
}

pub(in crate::app) fn waits(app: &TimegrapherApp) -> Option<String> {
    app.cards_state(app.card_reading()).2.map(|w| w.0)
}

/// No position on the strip or in This Take, no row of it lit, and
/// nothing read.
fn in_no_position(app: &TimegrapherApp) {
    let r = app.card_reading();
    assert!(r.is_none_or(|r| readouts::no_beat(&r)));
    assert!(app.strip_tracks().0.is_empty());
    let table = app.free_stretches();
    assert!(table.is_empty(), "{table:?}");
    let ctx = egui::Context::default();
    app.note_worked_on(&ctx, None);
    assert_eq!(crate::position_lanes::now(&ctx), None);
}

/// Hugh 211 on #3449: after a restart with a stand set up, the app
/// listens. The card, the Stand pane, the strip and the take name no
/// position, nothing heard is read, and nothing is asked of the stand.
/// Then Dial Up, the position the card had kept, is picked: the stand
/// turns, and all of them say Dial Up, what came before masked.
#[test]
fn after_a_restart_no_position_is_named_until_a_pick_turns_the_stand() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    // The look for stands at launch still under way.
    let (_look, finding) = std::sync::mpsc::channel();
    app.stands.finding = Some(finding);
    let mut b = Heard::from(app, "restart");
    b.hears(5.0);
    assert_eq!(waits(&b.app).as_deref(), Some("Position Not Known"));
    b.hears(15.0);
    b.app.stands.finding = None;
    let now = b.now();
    let texts = card_texts(&mut b.app);
    assert_eq!(texts.iter().filter(|t| *t == "Not known").count(), 2);
    assert!(!names_any(&texts), "{texts:?}");
    let pane = pane_texts(&mut b.app, &crate::app::tests::themed());
    assert!(pane.iter().any(|t| t == "Not known"), "{pane:?}");
    assert!(!names_any(&pane), "{pane:?}");
    assert!(pane.iter().any(|t| t == words::PANE), "{pane:?}");
    assert_eq!(b.app.masked_drawn(), [(0.0, now)], "hatched as it goes");
    assert_eq!(b.app.not_known_span(Some(now)), Some((0.0, now)));
    assert_eq!(waits(&b.app).as_deref(), Some("Position Not Known"));
    let r = b.app.bench.session.recorder.as_ref().unwrap();
    assert_eq!(r.first_position(), "");
    assert!(position_in_name(r.dir()).is_none(), "{:?}", r.dir());
    assert!(log.lock().unwrap().is_empty(), "nothing asked of the stand");
    in_no_position(&b.app);

    b.app.pick_position(Position::DialUp);
    assert_eq!(waits(&b.app).as_deref(), Some("Position Not Known"));
    b.arrives();
    assert_eq!(*log.lock().unwrap(), ["turn CH"]);
    assert_eq!(b.app.bench.take.masked, [(0.0, now)]);
    let texts = card_texts(&mut b.app);
    assert!(texts.iter().any(|t| t.starts_with("Dial Up")), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Not known"), "{texts:?}");
    b.hears(40.0);
    assert_eq!(waits(&b.app), None, "read once settled");
    b.app.unmask_at(5.0);
    assert_eq!(b.app.bench.take.masked, [(0.0, now)], "stays masked");
    let (_, m) = b.saved("kept");
    let named: Vec<_> = m.recordings.iter().map(|e| e.position.as_deref()).collect();
    assert_eq!(named, [Some("DU")]);
    assert_eq!(m.recordings[0].masked, [[0.0, now]]);
    // Read from the settling after the turn, as the live cards were.
    let settled = b.app.bench.session.settles().last().unwrap().1;
    assert!(settled >= now + b.app.bench.session.settle_len() - 0.1);
    assert_eq!(m.recordings[0].start_s, Some(settled));
}

/// A pick of another position than the one the card had kept, which is
/// named nowhere: not on the card, the table, or the disk.
#[test]
fn the_position_kept_from_before_is_named_nowhere() {
    let log = Log::default();
    open_fakes(&log);
    let mut b = Heard::from(idle(), "elsewhere");
    b.hears(5.0);
    b.app.pick_position(Position::CrownDown);
    b.arrives();
    b.hears(5.0);
    let spans = b
        .app
        .bench
        .session
        .position_spans(b.app.bench.take.position);
    assert!(
        spans.iter().all(|s| s.2 == Position::CrownDown),
        "{spans:?}"
    );
    let (at, m) = b.saved("kept");
    assert!(m
        .recordings
        .iter()
        .all(|e| e.position.as_deref() == Some("CD")));
    let session = std::fs::read_to_string(at.join("session.json")).unwrap();
    assert!(!session.contains("DU"), "{session}");
    // The copy left in the scratch folder, had the app stopped here,
    // names what was picked, and reads nothing from before the pick.
    let r = b.app.bench.session.recorder.as_ref().unwrap();
    let (stretches, settles) = b.app.recorded_positions(r.dir(), Some(10.0));
    assert_eq!(stretches, [(0.0, Position::CrownDown)]);
    assert!(
        settles.iter().any(|s| s.0 == 0.0 && s.1 >= 5.0),
        "{settles:?}"
    );
}

/// The take at `at` opened in an app of its own.
pub(in crate::app) fn opened(at: &std::path::Path) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(at);
    let began = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && began.elapsed().as_secs() < 300 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
    app
}

/// The recording left by a crash, before any pick, is opened masked from
/// end to end and in no position, and a save writes none (Felix 80 on
/// #3605). After a pick it opens in that position.
#[test]
fn a_take_cut_off_before_any_pick_opens_in_no_position() {
    let log = Log::default();
    open_fakes(&log);
    let mut b = Heard::from(idle(), "cut-off");
    b.hears(32.0);
    let left = b.cut_off("left");
    assert!(!left.join("session.toml").exists());
    let mut again = opened(&left);
    let end = again.heard_now().unwrap();
    let masked = again.bench.take.masked.clone();
    assert!(masked.len() == 1 && masked[0].0 == 0.0, "{masked:?}");
    assert!((masked[0].1 - end).abs() < 0.1, "{masked:?} of {end}");
    assert_eq!(waits(&again).as_deref(), Some("Masked"));
    let texts = card_texts(&mut again);
    assert!(!names_any(&texts), "{texts:?}");
    let opened_with = again.bench.take.opened_masks.as_ref();
    assert_eq!(
        opened_with,
        Some(&masked),
        "nothing of the person's to save"
    );
    again.save_marks();
    let m = read_manifest(&left).unwrap().expect("saved").0;
    let kept: Vec<_> = (m.recordings.iter())
        .map(|e| (e.position.as_deref(), e.masked.clone()))
        .collect();
    assert_eq!(kept, [(None, vec![[0.0, masked[0].1]])]);
    let pick = b.now();
    b.app.pick_position(Position::CrownDown);
    b.arrives();
    b.hears(30.0);
    let picked = opened(&b.cut_off("picked"));
    assert_eq!(picked.shown_position(), Position::CrownDown);
    let masked = picked.bench.take.masked.clone();
    assert!(masked.len() == 1 && masked[0].0 == 0.0, "{masked:?}");
    assert!((masked[0].1 - pick).abs() < 0.1, "{masked:?}, {pick}");
}

/// Stopped and saved before any pick: kept with no position named and
/// all of it masked. Listen then carries the take on, still masked.
#[test]
fn a_take_saved_before_any_pick_names_no_position() {
    let log = Log::default();
    open_fakes(&log);
    let mut b = Heard::from(idle(), "unpicked");
    b.hears(12.0);
    let now = b.now();
    b.app.stop();
    assert_eq!(b.app.bench.take.masked, [(0.0, now)]);
    assert_eq!(waits(&b.app).as_deref(), Some("Position Not Known"));
    let (at, m) = b.saved("kept");
    assert!(m.recordings.iter().all(|e| e.position.is_none()));
    assert!(m.recordings.iter().all(|e| e.masked == [[0.0, now]]));
    let session = std::fs::read_to_string(at.join("session.json")).unwrap();
    assert!(session.contains(r#""position": """#), "{session}");
    assert!(b.app.can_resume(), "the same take carries on");
    assert!(log.lock().unwrap().is_empty());
    // Opened again: all of it still masked, and no figure read.
    let mut again = opened(&at);
    assert_eq!(again.bench.take.masked, [(0.0, now)]);
    assert_eq!(waits(&again).as_deref(), Some("Masked"));
    let texts = card_texts(&mut again);
    assert!(!names_any(&texts), "{texts:?}");
    assert!(again.strip_tracks().0.is_empty());
    // Unmasked, it reads as any take with no position named.
    again.set_masked(Vec::new());
    assert!(names_any(&card_texts(&mut again)));
}

/// A take masked from end to end by the person was in a position all the
/// same: opened again, it still names it.
#[test]
fn a_take_all_masked_by_hand_keeps_its_position() {
    let mut b = Heard::from(TimegrapherApp::with_devices(Vec::new(), None), "by-hand");
    b.app.pick_position(Position::CrownDown);
    b.hears(12.0);
    let now = b.now();
    b.app.stop();
    b.app.set_masked(vec![(0.0, now)]);
    let (at, _) = b.saved("kept");
    let again = opened(&at);
    assert_eq!(again.bench.take.masked, [(0.0, now)]);
    assert!(!again.names_no_position());
    assert_eq!(again.shown_position(), Position::CrownDown);
}

/// Condition 1: a station with no servo stand, one unplugged or one
/// not set up keeps the person's picker, and figures at once.
#[test]
fn only_a_stand_set_up_and_connected_is_not_known() {
    let log = Log::default();
    open_fakes(&log);
    let plain = TimegrapherApp::with_devices(Vec::new(), None);
    let mut unplugged = idle();
    unplugged.stands.lister = |_| Vec::new();
    let mut not_set_up = idle();
    not_set_up.stands.lister = |ids| {
        (ids.iter())
            .map(|id| timegrapher_core::stand::pairing::FoundStand {
                id: id.clone(),
                name: "Stand A".into(),
                detail: String::new(),
                set_up: false,
            })
            .collect()
    };
    for (what, app) in [
        ("no stand", plain),
        ("unplugged", unplugged),
        ("not set up", not_set_up),
    ] {
        let mut b = Heard::from(app, "today");
        b.hears(40.0);
        assert!(!b.app.position_not_known(), "{what}");
        assert_eq!(waits(&b.app), None, "{what}: figures at once");
        assert!(b.app.masked_drawn().is_empty(), "{what}");
        assert_eq!(b.app.position_code(), "DU", "{what}");
        let texts = card_texts(&mut b.app);
        assert!(names_any(&texts), "{what}: {texts:?}");
    }
    // Listed as set up, then left not set up by a Set Up opened again.
    UNREADY.with(|u| u.set(true));
    let mut b = Heard::from(idle(), "since");
    b.hears(5.0);
    UNREADY.with(|u| u.set(false));
    assert!(!b.app.position_not_known(), "not set up since");
    assert!(b.app.masked_drawn().is_empty());
}

/// The first pick's turn fails: listening stops, all of the take is
/// masked, and it is kept with no position named. The next take isn't in
/// a known position either.
#[test]
fn a_first_pick_that_fails_leaves_the_position_not_known() {
    let log = Log::default();
    open_fakes_failing_at(&log, CorePosition::H9);
    let mut b = Heard::from(idle(), "fails");
    b.hears(5.0);
    b.app.pick_position(Position::CrownDown);
    b.arrives();
    let now = b.now();
    assert!(!b.app.running());
    assert!(b.app.position_not_known());
    assert_eq!(b.app.bench.take.masked, [(0.0, now)]);
    assert_eq!(b.app.position_code(), "");
    let (said, _) = b.app.message.clone().unwrap();
    assert!(!said.contains("The card is back"), "{said}");
    assert!(!b.app.can_resume(), "Listen starts a new take");
    // Its file has no visit to the pick (#3515).
    let (at, _) = b.saved("failed");
    let file = timegrapher_core::recorder::recorded_setup(&at).unwrap();
    assert_eq!(file.first_position.as_deref(), Some(""));
    assert!(file.moves.is_empty(), "{:?}", file.moves);
}

/// Set Up finished while listening, on a stand not known before: it is
/// at 6 Down, where Set Up left it, and nothing turns it back to the
/// position the card had kept.
#[test]
fn set_up_finished_while_listening_makes_it_known() {
    let log = Log::default();
    open_fakes(&log);
    let mut b = Heard::from(idle(), "set-up");
    b.hears(5.0);
    let now = b.now();
    b.app.card_turns_back();
    assert!(b.app.bench.test.card_turn.is_none(), "closed unfinished");
    assert!(b.app.position_not_known());
    let id = b.app.station().stand.clone().unwrap();
    b.app.card_at_set_up_end(&id);
    b.app.follow_not_known();
    assert!(!b.app.position_not_known());
    assert_eq!(b.app.shown_position(), Position::CrownRight);
    assert_eq!(b.app.position_code(), "CR");
    assert_eq!(b.app.bench.take.masked, [(0.0, now)]);
    settles_left_out(&b.app);
    assert!(log.lock().unwrap().is_empty());
}

/// Hugh 211's yes: a test that turns the stand starts as today, and its
/// take names its first stop. One that stays where the card says can't
/// start until a position is picked.
#[test]
fn a_test_that_stays_put_waits_for_a_pick() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    app.list_stands();
    app.follow_not_known();
    assert!(app.position_not_known());
    for kind in [NewTake::Complication, NewTake::PowerReserve] {
        let why = app.not_known_start(Some(kind));
        assert_eq!(why.as_deref(), Some(words::PICKER_HOVER), "{kind:?}");
    }
    assert_eq!(app.not_known_start(Some(NewTake::Positions)), None);
    app.bench.test.reserve_positions = RunDownPositions::CycleSix;
    assert_eq!(app.not_known_start(Some(NewTake::PowerReserve)), None);

    let mut b = Heard::from(paired(app), "test");
    assert_eq!(b.app.position_code(), "");
    b.app.begin_guided_test(guided::Kind::Positions, None, true);
    assert_eq!(b.app.position_code(), "DU");
    let r = b.app.bench.session.recorder.as_ref().unwrap();
    assert_eq!(r.first_position(), "DU");
    b.app.follow_not_known();
    assert!(b.app.masked_drawn().is_empty());
    b.app.bench.test.stand = None;
}

/// Held by the E-STOP before any pick, the card still names no position.
#[test]
fn held_before_any_pick_names_no_position() {
    let log = Log::default();
    open_fakes(&log);
    let mut b = Heard::from(idle(), "held");
    b.hears(5.0);
    b.app.e_stop();
    b.app.follow_not_known();
    assert!(b.app.held_here());
    let texts = card_texts(&mut b.app);
    assert!(!names_any(&texts), "{texts:?}");
    assert!(b.app.names_no_position());
}

/// Stop Test while the stand is still on its first turn, the take kept:
/// the card and the next take name no position, not the first stop the
/// stand never reached (Norm 263, #3514).
#[test]
fn a_test_stopped_on_its_first_turn_leaves_the_position_not_known() {
    let log = Log::default();
    let release = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    open_fakes_cut_short(&log, CorePosition::CH, &release);
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.list_stands();
    app.stand_motion(&id).set_lost(false);
    app.bench.take.position = Position::CrownLeft;
    let mut b = Heard::from(app, "first-turn");
    b.app.begin_guided_test(guided::Kind::Positions, None, true);
    let began = std::time::Instant::now();
    while log.lock().unwrap().is_empty() {
        assert!(began.elapsed().as_secs() < 60, "never turned");
        b.app.follow_stand();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(b.app.position_code(), "DU", "the test says where");
    b.app.stop_test();
    release.store(true, std::sync::atomic::Ordering::Relaxed);
    while b.app.bench.test.stand.is_some() {
        assert!(began.elapsed().as_secs() < 60, "never let go");
        b.app.follow_stand();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    b.app.stop();
    b.saved("kept");
    b.app.follow_not_known();
    assert!(b.app.position_not_known(), "the card names none");
    b.app.new_session();
    let mut next = Heard::from(std::mem::replace(&mut b.app, idle()), "next");
    next.hears(5.0);
    assert_eq!(next.app.position_code(), "", "nor the next take");
    assert_eq!(next.app.masked_drawn(), [(0.0, next.now())]);
}

/// #3504, Hugh 211's words, on the card's "?".
#[test]
fn the_card_s_help_says_the_stand_turns_the_watch() {
    let own = "- The picker under the name sets the position: pick from its menu to set it at \
               once, or step with ‹ and ›. With a servo stand, the stand turns the watch there, \
               listening or not.";
    assert!(crate::help::POSITION.contains(&own));
}

/// Hugh 211's words, in the middle of the square where the stand is drawn.
#[test]
fn the_stand_pane_says_how_to_have_the_stand_drawn() {
    assert_eq!(
        words::PANE,
        "Pick a position on the Current Position card. The stand turns there and is drawn here."
    );
}

/// #3504, Hugh 211's words: with a stand set up, the picker's hover says
/// the stand turns; without one, it is today's.
#[test]
fn the_picker_s_hover_says_the_stand_turns_the_watch() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    assert!(!app.stand_turns_picks(), "nothing listed yet");
    app.list_stands();
    assert!(app.stand_turns_picks());
    assert!(!TimegrapherApp::with_devices(Vec::new(), None).stand_turns_picks());
    assert_eq!(
        position_card::picker_hint("Ctrl + arrows", true),
        "The stand turns the watch to the position picked. ‹ › or Ctrl + arrows step to one, \
         and the stand turns 1.5 s after the last step, or at once with Enter. The menu turns it \
         at once."
    );
    assert_eq!(
        position_card::picker_hint("Ctrl + arrows", false),
        "Where the watch is. ‹ › or Ctrl + arrows step to a position, set 1.5 s after the last \
         step, or at once with Enter. The menu sets one at once."
    );
}

/// Esc part way through a later turn: the card and the Stand pane name
/// neither end of it, and All Clear says it stopped between them. The
/// turn finished, the card names where it got to.
#[test]
fn stopped_part_way_through_a_turn_no_position_is_named() {
    let log = Log::default();
    let release = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.list_stands();
    app.stand_motion(&id).set_lost(false);
    // Stopped while it holds a position: that one is still named.
    app.e_stop();
    assert!(app.held_here());
    assert!(names_any(&card_texts(&mut app)));
    app.all_clear();
    app.pick_position(Position::CrownDown);
    let began = std::time::Instant::now();
    while log.lock().unwrap().is_empty() {
        assert!(began.elapsed().as_secs() < 60, "never turned");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(names_any(&card_texts(&mut app)), "the turn's end, turning");
    app.e_stop();
    app.follow_not_known();
    let texts = card_texts(&mut app);
    assert!(!names_any(&texts), "{texts:?}");
    // In the picker's place is All Clear, so the card says so itself, on a
    // compact one too, over how it is held where there is room (Hugh 211).
    let says = |what: &str| texts.iter().filter(|t| *t == what).count();
    assert_eq!(
        (says("Not known"), says("Held by E-STOP")),
        (2, 1),
        "{texts:?}"
    );
    assert_eq!(app.known_position_name(), "Not known");
    app.all_clear();
    release.store(true, std::sync::atomic::Ordering::Relaxed);
    follow_until_let_go(&mut app, None);
    app.follow_not_known();
    assert!(names_any(&card_texts(&mut app)));
    assert_eq!(app.shown_position(), Position::CrownDown);
}

/// Esc on the first turn since launch: All Clear says the stand is at no
/// known position, not between the one the card had kept and the pick.
#[test]
fn stopped_on_the_first_turn_all_clear_says_not_known() {
    let log = Log::default();
    let release = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    open_fakes_cut_short(&log, CorePosition::H9, &release);
    let mut app = idle();
    app.list_stands();
    app.pick_position(Position::CrownDown);
    let began = std::time::Instant::now();
    while log.lock().unwrap().is_empty() {
        assert!(began.elapsed().as_secs() < 60, "never turned");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    app.e_stop();
    release.store(true, std::sync::atomic::Ordering::Relaxed);
    while app.row_words(0).unwrap().reading {
        assert!(began.elapsed().as_secs() < 60, "never read back");
        app.follow_card_turn();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let w = app.row_words(0).unwrap();
    assert_eq!(w.at, "Not known");
    assert!(w.resumes.contains("finishes the turn to"), "{}", w.resumes);
}

/// Listen pressed while the E-STOP holds the first pick's turn part way:
/// the take is in the position picked, where the turn ends after All
/// Clear, not in none.
#[test]
fn a_take_started_with_the_first_turn_held_is_in_the_position_picked() {
    let log = Log::default();
    let release = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    open_fakes_holding(&log, CorePosition::H9, &release);
    let mut app = idle();
    app.list_stands();
    app.pick_position(Position::CrownDown);
    let began = std::time::Instant::now();
    while log.lock().unwrap().is_empty() {
        assert!(began.elapsed().as_secs() < 60, "never turned");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    app.e_stop();
    let mut b = Heard::from(app, "held-turn");
    b.hears(5.0);
    assert!(b.app.held_part_way());
    assert_eq!(b.app.not_known_open(), None);
    assert_eq!(b.app.position_code(), "CD");
    release.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A turn fails with sound still to come in: that is masked with the
/// turn, not read in the position the watch was in before it (#3515).
#[test]
fn what_comes_in_as_a_failed_turn_stops_the_take_is_masked() {
    let log = Log::default();
    open_fakes_failing_at(&log, CorePosition::H9);
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.list_stands();
    app.stand_motion(&id).set_lost(false);
    let mut b = Heard::from(app, "still-coming");
    b.hears(5.0);
    let click = b.now();
    b.app.pick_position(Position::CrownDown);
    b.sent(1.0);
    b.arrives();
    assert!(!b.app.running());
    let end = b.now();
    assert!(end > click + 0.5, "{click} to {end}");
    assert_eq!(b.app.bench.take.masked, [(click, end)]);
}

/// Set Up on the bench's station, closed with the stand not set up: it
/// sent the stand a move, or was only looked into.
fn set_up_left(app: &mut TimegrapherApp, moved: bool) {
    let ctx = egui::Context::default();
    app.open_set_up(&ctx, 0, false);
    let s = app.stands.setup.take().unwrap();
    // Its thread tells of the last move once Set Up has closed.
    UNREADY.with(|u| u.set(true));
    s.moved.store(moved, std::sync::atomic::Ordering::Relaxed);
}

/// Hugh 211 on #3657: Set Up moved the stand and closed with it not set
/// up. The card names no position, and a Listen is masked, until a pick
/// says where the watch is; the stand turns to none.
#[test]
fn a_stand_set_up_left_moved_and_not_set_up_is_not_known_until_a_pick() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    app.stands.lister = |ids| {
        (ids.iter().map(crate::app::card_turn::tests::found))
            .map(|s| pairing::FoundStand { set_up: false, ..s })
            .collect()
    };
    app.list_stands();
    app.bench.take.position = Position::CrownUp;
    set_up_left(&mut app, true);
    app.follow_not_known();
    assert!(!names_any(&card_texts(&mut app)));
    let pane = pane_texts(&mut app, &crate::app::tests::themed());
    assert!(pane.iter().any(|t| t == words::PICKER), "{pane:?}");
    assert!(
        pane.iter().any(|t| t == "Not known until Set Up"),
        "{pane:?}"
    );
    app.bench.test.reserve_positions = RunDownPositions::Current;
    let start = app.not_known_start(Some(NewTake::PowerReserve));
    let by_hand =
        "The watch's position isn't known. Pick where it is on the Current Position card.";
    assert_eq!(start.as_deref(), Some(by_hand));
    let hover = app.picker_hover("Arrows", "");
    assert!(hover.starts_with("Where the watch is. "), "{hover}");

    // A look into Set Up again moves nothing, and tells nothing.
    set_up_left(&mut app, false);
    let mut b = Heard::from(app, "set-up-left");
    b.hears(40.0);
    assert_eq!(waits(&b.app).as_deref(), Some("Position Not Known"));
    assert_eq!(b.app.masked_drawn(), [(0.0, b.now())]);

    b.app.pick_position(Position::CrownLeft);
    b.app.follow_not_known();
    let known = b.now();
    b.hears(40.0);
    assert!(card_texts(&mut b.app).iter().any(|t| t == "Crown Left"));
    assert_eq!(b.app.bench.take.masked, [(0.0, known)]);
    assert_eq!(waits(&b.app), None);
    assert!(log.lock().unwrap().is_empty(), "nothing turned");
    UNREADY.with(|u| u.set(false));
}

/// Only looked into, or finished, Set Up leaves the card its position; and
/// a stand set up since is back to the rule for one that turns (#3657).
#[test]
fn set_up_that_moved_nothing_leaves_the_card_its_position() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    app.list_stands();
    app.bench.take.position = Position::CrownUp;
    set_up_left(&mut app, false);
    app.follow_not_known();
    assert!(!app.position_not_known());

    set_up_left(&mut app, true);
    app.follow_not_known();
    assert!(app.position_not_known());
    // Set Up again, to its end, then left only looked into.
    UNREADY.with(|u| u.set(false));
    let id = app.station().stand.clone().unwrap();
    app.card_at_set_up_end(&id);
    app.follow_not_known();
    assert!(!app.position_not_known());
    set_up_left(&mut app, false);
    app.follow_not_known();
    assert!(!app.position_not_known());
    UNREADY.with(|u| u.set(false));
}

/// The time in a position not known is in no row of This Take while it goes
/// on, as once it is masked at its end: Dial Up keeps the 40 s it had
/// settled for (Vernon 416 on #3832).
#[test]
fn time_not_known_is_left_out_of_the_table_as_it_goes() {
    let log = Log::default();
    open_fakes(&log);
    let mut b = Heard::from(idle(), "table");
    b.app.pick_position(Position::DialUp);
    b.arrives();
    b.hears(60.0);
    let ctx = egui::Context::default();
    let dial_up = |app: &TimegrapherApp| {
        *app.bench.results.free_table.borrow_mut() = None;
        *app.bench.results.free_job.borrow_mut() = None;
        let t = app.free_table(&ctx).expect("a table");
        t.six.0[0].measurement.measured_s()
    };
    let (from, before) = (b.now(), dial_up(&b.app));
    let id = b.app.station().stand.clone().unwrap();
    b.app.stands.motions.remove(&id);
    b.app.follow_not_known();
    b.hears(40.0);
    assert_eq!(b.app.not_known_open(), Some(from));
    let now = dial_up(&b.app);
    assert!((now - before).abs() < 1.1, "{now} s, {before} s before");
}

/// A stand not set up, never turned or lost since: the hand puts the watch
/// where the card says, in a test and out of one, so it is named; a test's
/// stand lost where the test turned it isn't (#3708).
#[test]
fn a_watch_placed_by_hand_is_named_beside_a_lost_stand() {
    for (turned, in_test, named) in [
        (true, false, true),
        (false, true, true),
        (true, true, false),
    ] {
        let mut app = idle();
        app.stands.lister = |ids| {
            let not_set_up = |id| pairing::FoundStand {
                set_up: false,
                ..found(id)
            };
            ids.iter().map(not_set_up).collect()
        };
        let id = app.station().stand.clone().unwrap();
        let motion = app.stand_motion(&id);
        if turned {
            motion.starts(Some(&app.shown_position().core().into()));
        }
        motion.ended(false);
        if in_test {
            app.bench.test.guided = Some(crate::guided::Test::new());
        }
        assert_eq!(app.position_editable(), !in_test);
        assert_eq!(app.stand_doing(), Some(StandDoing::NotKnown));
        assert!(!app.position_not_known());
        assert_eq!(app.names_no_position(), !named, "{turned} {in_test}");
    }
}
