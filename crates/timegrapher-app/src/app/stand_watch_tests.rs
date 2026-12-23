//! A stand plugged in later, and one knocked while a plain Listen goes on.

use super::*;
use crate::app::card_turn::tests::{found, idle};
use crate::app::not_known::tests::{card_texts, names_any, opened, waits, Heard};
use crate::app::stand_turn::tests::{begun, open_fakes, ready, Log};
use std::cell::RefCell;

thread_local! {
    /// How a read of a held stand answers in these tests.
    static STILL_AT: RefCell<Result<bool, String>> = const { RefCell::new(Ok(true)) };
    /// What was asked: each read's position.
    static ASKED: RefCell<Vec<Position>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn still_at(_: &StandId, p: Position) -> Result<bool, String> {
    ASKED.with(|a| a.borrow_mut().push(p));
    STILL_AT.with(|s| s.borrow().clone())
}

fn reads(answer: Result<bool, String>) {
    STILL_AT.with(|s| *s.borrow_mut() = answer);
}

/// A frame of the bench once each interval has gone by.
fn later(app: &mut TimegrapherApp) {
    let w = &mut app.bench.test.stand_watch;
    (w.looked, w.read_at) = (None, None);
    app.follow_stand_watch();
    app.follow_not_known();
}

/// A bench listening with its stand holding `p`.
fn held(p: Position, tag: &str) -> (Heard, Log) {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.list_stands();
    app.stand_motion(&id).set_lost(false);
    app.bench.take.position = p;
    (Heard::from(app, tag), log)
}

/// #3656: the stand's controller plugged in while the app listens. It is
/// found; the card names no position from then on, and nothing more is
/// read, until a pick turns the stand.
#[test]
fn a_stand_plugged_in_later_is_found_and_not_known() {
    let log = Log::default();
    open_fakes(&log);
    let mut app = idle();
    // Known until it was unplugged, and turned who knows where since.
    let id = app.station().stand.clone().unwrap();
    app.stand_motion(&id).set_lost(false);
    app.stands.lister = |_| Vec::new();
    app.list_stands();
    let mut b = Heard::from(app, "plugged-in");
    b.hears(40.0);
    later(&mut b.app);
    assert_eq!(b.app.stand_doing(), Some(StandDoing::NotConnected));
    assert_eq!(waits(&b.app), None, "the person's picker, figures at once");
    let now = b.now();

    b.app.stands.lister = |ids| ids.iter().map(found).collect();
    b.app.follow_stand_watch();
    assert_eq!(b.app.stand_doing(), Some(StandDoing::NotConnected), "waits");
    later(&mut b.app);
    assert_eq!(b.app.stand_doing(), Some(StandDoing::NotKnown));
    assert!(!names_any(&card_texts(&mut b.app)));
    b.hears(5.0);
    assert_eq!(waits(&b.app).as_deref(), Some("Position Not Known"));
    assert_eq!(b.app.masked_drawn(), [(now, b.now())]);
    assert!(log.lock().unwrap().is_empty(), "nothing turned");

    b.app.pick_position(Position::CrownDown);
    let turned = b.now();
    b.arrives();
    assert_eq!(b.app.bench.take.masked, [(now, turned)]);
    assert_eq!(b.app.stand_doing(), Some(StandDoing::Held));
    assert_eq!(b.app.shown_position(), Position::CrownDown);
}

/// #3658: a stand knocked during a plain Listen. Read away from where the
/// card says, it is not known, and what was heard since the last good read
/// is masked: the knock was somewhere in it.
#[test]
fn a_stand_knocked_while_listening_is_not_known_from_its_last_good_read() {
    let (mut b, _log) = held(Position::DialDown, "knocked");
    b.hears(30.0);
    later(&mut b.app);
    let good = b.now();
    assert_eq!(
        ASKED.with(|a| a.borrow().last().copied()),
        Some(Position::DialDown)
    );
    b.hears(5.0);
    assert!(b.app.masked_drawn().is_empty(), "held there still");

    reads(Ok(false));
    later(&mut b.app);
    assert_eq!(b.app.stand_doing(), Some(StandDoing::NotKnown));
    assert_eq!(waits(&b.app).as_deref(), Some("Position Not Known"));
    assert!(!names_any(&card_texts(&mut b.app)));
    b.hears(5.0);
    let now = b.now();
    assert_eq!(b.app.masked_drawn(), [(good, now)]);
    // Kept as it was up to then.
    b.app.stop();
    let (_, m) = b.saved("kept");
    assert_eq!(m.recordings[0].position.as_deref(), Some("DD"));
    assert_eq!(m.recordings[0].masked, [[good, now]]);
}

/// Read with nothing against it, or not read at all, a stand is still
/// where the card says; and none is read that something turns, that isn't
/// known, or that nothing listens to.
#[test]
fn a_stand_is_lost_only_by_a_read_away_from_the_card() {
    let (mut b, _log) = held(Position::DialDown, "unread");
    b.hears(5.0);
    reads(Err("its controller isn't connected".into()));
    later(&mut b.app);
    assert_eq!(b.app.stand_doing(), Some(StandDoing::Held));

    let asked = || ASKED.with(|a| a.borrow().len());
    reads(Ok(false));
    let before = asked();
    b.app.follow_stand_watch();
    assert_eq!(asked(), before, "not every frame");
    b.app.pick_position(Position::CrownDown);
    later(&mut b.app);
    assert_eq!(asked(), before, "a turn under way");
    assert!(b.app.not_known_open().is_none());
    b.app.stop();
    b.arrives();
    later(&mut b.app);
    assert_eq!(asked(), before, "nothing listens");
}

/// Vernon 416 on #3680: a stand picked while its station listens, and no
/// longer where the card says, masks nothing heard before it was picked.
#[test]
fn a_stand_picked_while_listening_masks_nothing_heard_before() {
    open_fakes(&Log::default());
    let mut app = idle();
    let id = app.station().stand.clone().unwrap();
    app.list_stands();
    app.stand_motion(&id).set_lost(false);
    app.station_mut().stand = None;
    let mut b = Heard::from(app, "picked-later");
    b.hears(60.0);
    later(&mut b.app);
    let picked = b.now();
    b.app.station_mut().stand = Some(id);
    reads(Ok(false));
    later(&mut b.app);
    b.hears(5.0);
    assert_eq!(b.app.masked_drawn(), [(picked, b.now())]);
}

/// A test that stays in one position isn't checked (the user guide says
/// so), though its stand is held and known.
#[test]
fn a_test_in_one_position_reads_no_stand() {
    for kind in [NewTake::Complication, NewTake::PowerReserve] {
        let (mut app, _log) = ready(kind, open_fakes);
        app.bench.test.reserve_positions = RunDownPositions::Current;
        app.stands.lister = |ids| ids.iter().map(found).collect();
        app.list_stands();
        let _input = begun(&mut app, "one-position");
        assert_eq!(app.stand_doing(), Some(StandDoing::Held), "{kind:?}");
        reads(Ok(false));
        later(&mut app);
        assert_eq!(ASKED.with(|a| a.borrow().len()), 0, "{kind:?}");
    }
}

/// Norm 262 on #3658: a knock while nothing reads the stand, Set Up open on
/// another one, Find running or its reads failing, is masked from the last good read
/// before, not from the read that finds it.
#[test]
fn a_knock_while_the_stand_isnt_read_is_masked_from_the_last_good_read() {
    for why in ["set-up", "find", "failed"] {
        reads(Ok(true));
        let (mut b, _log) = held(Position::DialDown, why);
        b.hears(30.0);
        later(&mut b.app);
        let good = b.now();
        reads(Ok(false));
        match why {
            "set-up" => {
                b.app.stands.setup = Some(stand_setup::StandSetup::opening("Station 2"));
            }
            "find" => b.app.stands.find = stand_find::Finds::held(),
            _ => reads(Err("no answer".into())),
        }
        for _ in 0..3 {
            b.hears(20.0);
            later(&mut b.app);
        }
        assert_eq!(b.app.stand_doing(), Some(StandDoing::Held));
        (b.app.stands.setup, b.app.stands.find) = (None, Default::default());
        reads(Ok(false));
        later(&mut b.app);
        assert_eq!(b.app.stand_doing(), Some(StandDoing::NotKnown));
        assert_eq!(b.app.masked_drawn(), [(good, b.now())], "{why}");
        // A new take has no second of the one before.
        b.app.stop();
        b.app.take_starts();
        let known = b.app.bench.test.stand_watch.good;
        assert_eq!(known, Some(0.0));
    }
}

/// Walter 299 on #3658: a crash, or a Save, while the position isn't known
/// keeps none of that time under the old one.
#[test]
fn a_take_cut_off_or_saved_after_a_knock_ends_its_position_there() {
    let (mut b, _log) = held(Position::DialDown, "knock-kept");
    b.hears(60.0);
    later(&mut b.app);
    let good = b.now();
    reads(Ok(false));
    b.hears(5.0);
    later(&mut b.app);
    b.hears(60.0);
    let end = b.now();
    let left = opened(&b.cut_off("left"));
    let masked = left.bench.take.masked.clone();
    assert!(masked.len() == 1, "{masked:?}");
    let near = |a: f64, b: f64| (a - b).abs() < 0.1;
    assert!(near(masked[0].0, good) && near(masked[0].1, left.heard_now().unwrap()));
    assert_eq!(waits(&left).as_deref(), Some("Masked"));

    let (_, m) = b.saved("kept");
    assert_eq!(m.recordings[0].position.as_deref(), Some("DD"));
    assert_eq!(m.recordings[0].masked, [[good, end]]);
    assert!(b.app.not_known_open().is_some(), "listening goes on");
}

/// Vernon 416 on #3658: knocked before Listen, a stand is not known from
/// the take's start, however much was heard before the first frame; knocked
/// while paused, or just before, from the last good read.
#[test]
fn a_stand_knocked_while_nothing_listens_is_not_known_from_before() {
    let (mut b, _log) = held(Position::DialDown, "before");
    b.hears(0.2);
    reads(Ok(false));
    later(&mut b.app);
    b.hears(60.0);
    assert_eq!(b.app.masked_drawn(), [(0.0, b.now())]);
    assert!(b.app.never_placed(), "in no position");
    // Cut off there, its file named the card's position as it started.
    let mut left = opened(&b.cut_off("left"));
    assert_eq!(waits(&left).as_deref(), Some("Masked"));
    assert!(!names_any(&card_texts(&mut left)));
    // Then picked: masked up to the pick.
    let pick = b.now();
    reads(Ok(true));
    b.app.pick_position(Position::CrownDown);
    b.arrives();
    b.hears(60.0);
    let picked = opened(&b.cut_off("picked"));
    assert_eq!(picked.shown_position(), Position::CrownDown);
    let masked = picked.bench.take.masked.clone();
    assert!(masked.len() == 1 && masked[0].0 == 0.0, "{masked:?}");
    assert!((masked[0].1 - pick).abs() < 0.1, "{masked:?}, {pick}");

    let (mut b, _log) = held(Position::DialDown, "paused");
    b.hears(30.0);
    later(&mut b.app);
    let good = b.now();
    b.hears(4.0);
    b.app.pause();
    b.app.follow_stand_watch();
    let known = b.app.bench.test.stand_watch.good;
    assert_eq!(known, Some(good));
}
