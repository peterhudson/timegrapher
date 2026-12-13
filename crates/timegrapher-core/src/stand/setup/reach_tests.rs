//! The Reach step by powered jogs (Norm 201 on #3099): the rotation is
//! never turned by hand. On the step it jogs slowly, a step of at most
//! [`GUARDED_STEP_MAX_DEG`] at a time, out to [`REACH_JOG_MAX_DEG`], and a
//! step into a taut tilt cable stalls: its torque goes off, it may only
//! jog back, and Reach Here waits for that jog back. While the rotation's
//! cable wind isn't known, its jogs are guarded the same way. Acceptance
//! tests 1 to 6 of the ruling.

use std::fs;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::stand::bench::STALLED_WORDS;
use crate::stand::controller::{Controller, GUARDED_STEP_MAX_DEG};
use crate::stand::feetech::sim::{SimBus, SimServo};
use crate::stand::geometry::counts_of;
use crate::stand::port::{ControllerInfo, ControllerKey, SharedSim};
use crate::stand::store;
use crate::stand::wind::{WindState, REACH_MARGIN_DEG};

const LOW: u8 = 1;
const HIGH: u8 = 2;

/// The prototype's roles: the rotation servo on bus ID 2.
const PROTOTYPE: Roles = Roles {
    rotation: HIGH,
    tilt: LOW,
};

/// The servo status bit for an overload.
const OVERLOAD: u8 = 0x20;

fn key() -> ControllerKey {
    ControllerKey::Sim(1)
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-reach-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d.join(store::STORE_FILE)
}

fn set_up_over(bus: &SharedSim, store: &std::path::Path) -> SetUp {
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let bench = Bench::over(info, Controller::new(Box::new(bus.clone())), store);
    SetUp::on(bench, StandId::new(key(), LOW, HIGH), store.to_path_buf())
}

/// A stand, tilt (bus ID 1) and rotation (bus ID 2) at `counts`, its
/// roles kept and matched at 6 down where it stands.
fn matched(counts: [u16; 2], store: &std::path::Path) -> (SharedSim, SetUp) {
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, counts[0]),
        SimServo::new(HIGH, counts[1]),
    ]));
    let mut s = set_up_over(&bus, store);
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    (bus, s)
}

/// The raw count `deg` clockwise of `from`, past the seam as it goes.
fn raw_at(from: u16, deg: f64) -> u16 {
    (i32::from(from) + counts_of(deg).round() as i32).rem_euclid(4096) as u16
}

/// Jog the rotation by `step` until it stops moving or a jog is refused
/// (then why).
fn jog_out(s: &mut SetUp, step: f64) -> Result<(), String> {
    while s.jog(Role::Rotation, step)? {}
    Ok(())
}

/// The rotation's followed angle from 6 down, degrees.
fn rotation(s: &SetUp) -> f64 {
    s.angles().unwrap()[0]
}

/// Acceptance 1: on the Reach step the rotation jogs slowly from +60°
/// out past +300°, across the seam, followed to the count; with no cable
/// stop it ends at +350°, and Reach Here keeps 350. A held Slow jog is
/// these same guarded jogs a tick apart ([`SetUp::hold`]); here its ticks
/// run back to back across the seam, and 1° steps elsewhere.
#[test]
fn a_slow_jog_out_crosses_the_seam_followed_and_ends_at_350() {
    let p = scratch("350");
    // 2958: the seam is 100° clockwise of 6 down.
    let (bus, mut s) = matched([2048, 2958], &p);
    s.reach_step(true);
    while rotation(&s) < 90.0 {
        s.jog(Role::Rotation, 1.0).unwrap();
    }
    let tick = Speed::Slow.tick_deg();
    while rotation(&s) < 110.0 {
        assert!(s.jog(Role::Rotation, tick).unwrap());
    }
    jog_out(&mut s, GUARDED_STEP_MAX_DEG).unwrap();
    let deg = rotation(&s);
    assert!((deg - REACH_JOG_MAX_DEG).abs() < 0.1, "{deg}");
    // Followed to the count: one seam crossing, as the shaft has it (a
    // recentre shifts where it reads).
    let b = bus.bus();
    let shaft = (b.position(HIGH).unwrap() + b.offset(HIGH).unwrap()) % 4096;
    drop(b);
    assert_eq!(
        counts_of(deg).round() as i32,
        i32::from(shaft) + 4096 - 2958
    );
    // At the edge, the sheet says why it goes no further (Hugh 178).
    assert_eq!(
        s.reach_edge_words().unwrap(),
        "Here the rotation goes no further than 350° from 6D this way. If the tilt cable isn't \
         taut yet, press Reach Here to keep 350°."
    );
    let r = s.reach_here().unwrap();
    assert!(
        r[0].is_none() && (r[1].unwrap() - 350.0).abs() < 0.1,
        "{r:?}"
    );
    assert_eq!(s.reach_edge_words(), None, "kept that way");
}

/// Acceptance 2: on the step the rotation's held jog goes at Slow only and
/// its steps are at most 1°, refused in core; off it, a free jog stops at
/// Check's move and a step before a reach is kept, and at the reach less
/// [`REACH_MARGIN_DEG`] once it is.
#[test]
fn on_the_step_only_slow_small_jogs_and_off_it_the_free_jog_stays_inside() {
    let p = scratch("sizes");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    let stop = AtomicBool::new(true);
    let at = bus.bus().position(HIGH).unwrap();
    for speed in [Speed::Medium, Speed::Fast] {
        let e = s.hold(Role::Rotation, 1.0, speed, &stop).unwrap_err();
        assert!(e.contains("Slow only"), "{e}");
    }
    for step in [5.0, 15.0, -5.0, -15.0, f64::NAN] {
        let e = s.jog(Role::Rotation, step).unwrap_err();
        assert!(e.contains("at most 1°"), "{e}");
    }
    assert_eq!(bus.bus().position(HIGH).unwrap(), at, "nothing moved");
    // The tilt isn't guarded: it winds no cable round a part.
    assert!(!s.guarded(Role::Tilt));
    assert!(s.jog(Role::Tilt, 5.0).unwrap());
    // Off the step: no reach kept, the free jog stops at ±60°.
    s.reach_step(false);
    assert!(!s.guarded(Role::Rotation));
    jog_out(&mut s, 15.0).unwrap();
    assert!((rotation(&s) - UNREACHED_FREE_DEG).abs() < 0.1);
    jog_out(&mut s, -15.0).unwrap();
    assert!((rotation(&s) + UNREACHED_FREE_DEG).abs() < 0.1);
    // A reach of 340° each way kept on the step: off it, the free jog
    // stops 10° inside it.
    s.reach_step(true);
    while rotation(&s) > -340.0 {
        s.jog(Role::Rotation, -1.0).unwrap();
    }
    s.reach_here().unwrap();
    while rotation(&s) < 340.0 {
        s.jog(Role::Rotation, 1.0).unwrap();
    }
    s.reach_here().unwrap();
    assert!(s.kept_reach().is_some());
    s.reach_step(false);
    jog_out(&mut s, -15.0).unwrap();
    let edge = s.kept_reach().unwrap()[0] - REACH_MARGIN_DEG;
    assert!((rotation(&s) + edge).abs() < 0.1, "{}", rotation(&s));
}

/// Acceptance 3: a taut cable at +200°. The step into it stalls: its
/// torque goes off well before a planned move's timeout, the next step out
/// and Reach Here are refused, and after one jog back Reach Here keeps at
/// most 200.
#[test]
fn a_taut_cable_stalls_the_step_and_reach_waits_for_a_jog_back() {
    let p = scratch("stall");
    let (bus, mut s) = matched([2048, 2048], &p);
    bus.bus().set_cable_stop(HIGH, raw_at(2048, 200.0), 1);
    s.reach_step(true);
    let e = jog_out(&mut s, GUARDED_STEP_MAX_DEG).unwrap_err();
    assert_eq!(e, STALLED_WORDS);
    assert_eq!(s.reach_edge_words(), None, "short of the edge");
    assert_eq!(bus.bus().torque_on(HIGH), Some(false), "torque off");
    let deg = rotation(&s);
    assert!((deg - 200.0).abs() < 0.1, "followed to the stop: {deg}");
    // Out again: refused, and nothing moves.
    let at = bus.bus().position(HIGH).unwrap();
    assert_eq!(s.jog(Role::Rotation, 0.1).unwrap_err(), STALLED_WORDS);
    assert_eq!(bus.bus().position(HIGH).unwrap(), at);
    let e = s.reach_here().unwrap_err();
    assert!(e.contains("jog the rotation back one step first"), "{e}");
    assert_eq!(s.reaching, [None, None]);
    // One jog back: Reach Here keeps where it is, inside the stop.
    assert!(s.jog(Role::Rotation, -1.0).unwrap());
    let r = s.reach_here().unwrap();
    let kept = r[1].unwrap();
    assert!(kept <= 200.0 && kept > 198.0, "{r:?}");
}

/// The moving-flag reads sent to the rotation between its last torque
/// on and the torque off after it: a guarded step's polls.
fn polls_of_last_step(bus: &SharedSim) -> usize {
    use crate::stand::feetech::register;
    let b = bus.bus();
    let torque = |on: u8| {
        move |p: &&Vec<u8>| {
            p[2] == HIGH && p[4] == 0x03 && p[5] == register::TORQUE_ENABLE && p[6] == on
        }
    };
    let sent: Vec<&Vec<u8>> = b.sent().iter().collect();
    let on = sent.iter().rposition(torque(1)).expect("torque on");
    let off = on + sent[on..].iter().position(torque(0)).expect("then off");
    (sent[on..off].iter())
        .filter(|p| p[2] == HIGH && p[4] == 0x02 && p[5] == register::MOVING)
        .count()
}

/// The stall is seen in its time (Norm 202 on #3145): held at a taut
/// cable, the step stalls before the first bus command whose reply, lost,
/// would end past [`GUARDED_ARRIVE_MAX`], on the controller's clock (in
/// tests it moves only at each pause, so the poll is exact whatever the
/// computer's load), sends nothing more to the servo, and its torque goes
/// off.
#[test]
fn a_stall_is_stopped_in_its_time() {
    use crate::stand::controller::{ARRIVAL_POLL, GUARDED_ARRIVE_MAX};
    use crate::stand::port::REPLY_TIMEOUT;
    let p = scratch("stall-time");
    let (bus, mut s) = matched([2048, 2048], &p);
    bus.bus().set_cable_stop(HIGH, raw_at(2048, 0.5), 1);
    s.reach_step(true);
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    // Polls go at each ARRIVAL_POLL from the torque on; the first whose
    // command could end past the bound (here 220 ms) isn't sent.
    let in_time = (GUARDED_ARRIVE_MAX - REPLY_TIMEOUT).as_millis() / ARRIVAL_POLL.as_millis() + 1;
    let tick = ARRIVAL_POLL * u32::try_from(in_time).unwrap();
    assert_eq!(s.bench.controller().stalled_after(), Some(tick));
    assert_eq!(polls_of_last_step(&bus), usize::try_from(in_time).unwrap());
    assert_eq!(bus.bus().torque_on(HIGH), Some(false), "torque off");
}

/// Norm 202 on #3145: a pause that wakes late (a loaded computer) past
/// the time a command's reply could take: the next thing sent to the
/// servo is the torque off, not another poll.
#[test]
fn a_late_wake_turns_the_torque_off_next() {
    use std::time::Duration;
    let p = scratch("late-wake");
    let (bus, mut s) = matched([2048, 2048], &p);
    bus.bus().set_cable_stop(HIGH, raw_at(2048, 0.5), 1);
    s.reach_step(true);
    // The step's first pause wakes at 230 ms, not 20 ms.
    s.bench.controller().wake_late(Duration::from_millis(210));
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    assert_eq!(
        s.bench.controller().stalled_after(),
        Some(Duration::from_millis(230))
    );
    assert_eq!(
        polls_of_last_step(&bus),
        1,
        "only the poll before the pause"
    );
    assert_eq!(bus.bus().torque_on(HIGH), Some(false), "torque off");
}

/// A lost reply in a guarded step's poll is a stall, not a retry
/// (Norm 202): its torque goes off at once.
#[test]
fn a_lost_reply_on_a_guarded_step_is_a_stall() {
    let p = scratch("lost");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    bus.bus().drop_moving_replies(1);
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    assert_eq!(bus.bus().torque_on(HIGH), Some(false), "torque off");
}

/// A lost reply to a guarded step's goal write is a stall too (Norm 202,
/// #3154): the write goes once, not again, and the torque goes off with
/// no poll sent.
#[test]
fn a_lost_goal_reply_on_a_guarded_step_is_a_stall() {
    use crate::stand::feetech::register;
    let p = scratch("lost-goal");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    let from = bus.bus().sent().len();
    bus.bus().drop_goal_replies(1);
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    assert_eq!(bus.bus().torque_on(HIGH), Some(false), "torque off");
    let b = bus.bus();
    let sent = &b.sent()[from..];
    let to_high = |op: u8, reg: u8| -> Vec<&Vec<u8>> {
        (sent.iter())
            .filter(|p| p[2] == HIGH && p[4] == op && p[5] == reg)
            .collect()
    };
    // The goal written where the servo stands before the torque goes on,
    // then the step's goal: that once, not again.
    let goals: Vec<[u8; 2]> = (to_high(0x03, register::GOAL_POSITION).iter())
        .map(|p| [p[6], p[7]])
        .collect();
    assert_eq!(goals.len(), 2, "the step's goal sent once: {goals:?}");
    assert_ne!(goals[0], goals[1]);
    assert!(to_high(0x02, register::MOVING).is_empty(), "no poll sent");
}

/// Where the stand shows the rotation (angle, cable wind) against where
/// the sim servo really is, matched at 2048.
fn shown_and_real(s: &SetUp, bus: &SharedSim) -> ((f64, Option<i32>), (f64, i32)) {
    let real = i32::from(bus.bus().position(HIGH).unwrap()) - 2048;
    let shown = (s.angles().map_or(f64::NAN, |a| a[0]), s.bench.wind(HIGH));
    (shown, (f64::from(real) * 360.0 / 4096.0, real))
}

/// Norm 208 on #3154: after a stall on a lost reply, the stand shows where
/// the servo came to rest, not where it was before the step: a lost goal
/// reply (the write landed, the servo moved) and a lost poll reply.
#[test]
fn after_a_stall_on_a_lost_reply_the_stand_shows_where_it_rests() {
    for lost_goal in [true, false] {
        let p = scratch(if lost_goal { "rest-goal" } else { "rest-poll" });
        let (bus, mut s) = matched([2048, 2048], &p);
        s.reach_step(true);
        assert!(s.jog(Role::Rotation, 1.0).unwrap());
        match lost_goal {
            true => bus.bus().drop_goal_replies(1),
            false => bus.bus().drop_moving_replies(1),
        }
        assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
        assert_eq!(bus.bus().torque_on(HIGH), Some(false), "torque off");
        let (shown, (deg, counts)) = shown_and_real(&s, &bus);
        assert!(
            counts > 11,
            "the servo went on past the first step: {counts}"
        );
        assert_eq!(shown, (deg, Some(counts)), "lost goal reply: {lost_goal}");
    }
}

/// Norm 208 on #3154: a stall on a lost goal reply whose rest can't be
/// read either: the rotation's cable wind isn't known, never shown where
/// it was before the step.
#[test]
fn a_stall_whose_rest_cant_be_read_loses_the_wind() {
    let p = scratch("rest-lost");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    // Every try of the read after the torque goes off is lost too.
    bus.bus()
        .drop_goal_reply_then_reads(crate::stand::controller::REPLY_TRIES);
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    assert_eq!(bus.bus().torque_on(HIGH), Some(false), "torque off");
    assert_eq!(s.bench.wind(HIGH), None, "not known");
    assert_eq!(s.angles(), None);
}

/// Vernon 298 on #3154: the rest read after a stall goes with the usual
/// tries, not the guarded step's one: a single lost reply to it is tried
/// again, and the stand shows where the servo rests.
#[test]
fn a_stalls_rest_read_is_tried_again() {
    let p = scratch("rest-retry");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    bus.bus().drop_goal_reply_then_reads(1);
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    let (shown, (deg, counts)) = shown_and_real(&s, &bus);
    assert_eq!(shown, (deg, Some(counts)));
}

/// Vernon 298 on #3154: a stall whose torque-off write is never answered
/// (it may still be on, or have moved on): the rest isn't taken as read,
/// and the rotation's cable wind isn't known.
#[test]
fn a_stall_whose_torque_off_isnt_answered_loses_the_wind() {
    let p = scratch("off-lost");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    bus.bus()
        .drop_goal_reply_then_torque_offs(crate::stand::controller::REPLY_TRIES);
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    assert_eq!(s.bench.wind(HIGH), None, "not known");
    assert_eq!(s.angles(), None);
}

/// Only a step back that moved clears a stall (Norm 202): one stopped
/// before it moved leaves Reach Here refused.
#[test]
fn a_step_back_that_doesnt_move_keeps_the_stall() {
    let p = scratch("back-fails");
    let (bus, mut s) = matched([2048, 2048], &p);
    bus.bus().set_cable_stop(HIGH, raw_at(2048, 100.0), 1);
    s.reach_step(true);
    assert_eq!(
        jog_out(&mut s, GUARDED_STEP_MAX_DEG).unwrap_err(),
        STALLED_WORDS
    );
    let stop = std::sync::Arc::new(AtomicBool::new(true));
    s.bench.controller().stop_on(std::sync::Arc::clone(&stop));
    assert!(s.jog(Role::Rotation, -1.0).is_err(), "stopped");
    assert!(s.reach_here().is_err(), "still stalled");
    stop.store(false, std::sync::atomic::Ordering::Relaxed);
    assert!(s.jog(Role::Rotation, -1.0).unwrap());
    assert!(s.reach_here().is_ok());
}

/// Acceptance 4: an overload bit on a guarded step's reply is a stall.
#[test]
fn an_overload_bit_on_a_guarded_step_is_a_stall() {
    let p = scratch("overload");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    bus.bus().set_status(HIGH, OVERLOAD);
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    assert_eq!(bus.bus().torque_on(HIGH), Some(false), "torque off");
    bus.bus().set_status(HIGH, 0);
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    assert!(s.jog(Role::Rotation, -1.0).unwrap());
    assert!(s.jog(Role::Rotation, 1.0).unwrap(), "the stall cleared");
}

/// Acceptance 5: with the rotation's cable wind not known, planned moves
/// and unguarded jogs are refused; guarded rotation jogs go, with the
/// stall stop; It's at 6 down makes the cable wind known at 0.
#[test]
fn not_known_the_rotation_jogs_guarded_back_to_6_down() {
    let p = scratch("not-known");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.bench
        .controller()
        .skip(std::time::Duration::from_millis(300));
    // 30° off what was kept after the gap: not known.
    assert!(bus.bus().turn_by_hand(HIGH, raw_at(2048, 30.0)));
    s.tick().unwrap();
    assert_eq!(kept(&p).rotation.wind, Some(WindState::NotKnown));
    assert!(s.guarded(Role::Rotation));
    assert!(s.check(Role::Rotation).is_err());
    assert!(s.reach_here().is_err());
    let e = s.jog(Role::Rotation, 5.0).unwrap_err();
    assert!(e.contains("at most 1°"), "{e}");
    let stop = AtomicBool::new(true);
    assert!(s.hold(Role::Rotation, 1.0, Speed::Fast, &stop).is_err());
    // The stall stop holds here too.
    bus.bus().set_status(HIGH, OVERLOAD);
    assert_eq!(s.jog(Role::Rotation, -1.0).unwrap_err(), STALLED_WORDS);
    bus.bus().set_status(HIGH, 0);
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    // Jogged back to 6 down, a degree at a time, and confirmed there.
    for _ in 0..31 {
        s.jog(Role::Rotation, -1.0).unwrap();
    }
    let off = i32::from(bus.bus().position(HIGH).unwrap()) - 2048;
    assert!(off.abs() <= counts_of(1.0).round() as i32, "{off}");
    s.confirm_zero().unwrap();
    assert_eq!(kept(&p).rotation.wind, Some(WindState::Kept));
    assert!(!s.guarded(Role::Rotation));
}

fn kept(store: &std::path::Path) -> StandSettings {
    StandStore::load_from(store).unwrap().stands[0].clone()
}

/// Acceptance 6: no product text Set Up shows asks anyone to turn a servo
/// or the stand by hand. The manual joints are turned by hand, and a text
/// may say a servo was turned by hand while off.
#[test]
fn no_text_asks_for_a_servo_turned_by_hand() {
    let sources = [
        include_str!("../setup.rs"),
        include_str!("check.rs"),
        include_str!("teach.rs"),
        include_str!("../bench_guard.rs"),
        include_str!("../wind.rs"),
    ];
    for src in sources {
        for words in string_literals(src) {
            let w = words.to_lowercase();
            let asks = ["by hand", "rotate it", "turn it back", "turn the stand"]
                .iter()
                .any(|bad| w.contains(bad))
                && !w.contains("manual joint")
                && !w.contains("turned by hand while off");
            assert!(!asks, "asks for a hand turn: {words}");
        }
    }
}

/// The string literals in `src` outside comments, their line breaks
/// (`\` at a line end) joined.
fn string_literals(src: &str) -> Vec<String> {
    let code: String = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut out = Vec::new();
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('\n') => {
                        while chars.peek().is_some_and(|c| c.is_whitespace()) {
                            chars.next();
                        }
                    }
                    Some(e) => s.push(e),
                    None => break,
                },
                '"' => break,
                c => s.push(c),
            }
        }
        out.push(s);
    }
    out
}

/// Walter 211 on #3145: a held Slow jog on Reach said, part way out, that
/// the stand wasn't followed for a moment, though nothing but the jog
/// moved it. Each jog keeps its cable wind in the settings file, and while
/// that write took longer than [`crate::stand::wind::FOLLOW_GAP_MAX`] (a
/// loaded disk: 400 ms seen) no servo was read, so following lapsed.
/// Reads go on through every settings write.
#[test]
fn a_slow_settings_write_never_loses_the_cable_wind() {
    let p = scratch("slow-write");
    let (_bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    s.bench.slow_writes(std::time::Duration::from_millis(250));
    let tick = Speed::Slow.tick_deg();
    for _ in 0..6 {
        assert!(s.jog(Role::Rotation, tick).unwrap());
        s.bench.tick().unwrap();
        assert_eq!(s.wind_not_known(), None, "at {}°", rotation(&s));
    }
    s.bench.slow_writes(std::time::Duration::ZERO);
    assert!(rotation(&s) > 5.0 * tick, "{}", rotation(&s));
    assert!(kept(&p).rotation.kept_wind().is_ok());
}

/// Walter 211 on #3145: through a held jog the sheet is told where the
/// stand is after every step, not only once it is let go.
#[test]
fn a_held_jog_is_seen_at_every_step() {
    let p = scratch("hold-seen");
    let (_bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    let stop = AtomicBool::new(false);
    let mut seen = Vec::new();
    s.hold_seen(Role::Rotation, 1.0, Speed::Slow, &stop, |s| {
        seen.push(rotation(s));
        if seen.len() == 8 {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    })
    .unwrap();
    assert_eq!(seen.len(), 8);
    assert!(seen.windows(2).all(|w| w[1] > w[0]), "{seen:?}");
    assert_eq!(seen.last().copied(), Some(rotation(&s)));
}

/// Walter 211 on #3145: following lapsed on the Reach step with the zero
/// a count past the seam; jogged back to 6 down and confirmed there, the
/// rotation must jog both ways again, not be refused anticlockwise as a
/// servo not set up.
#[test]
fn confirmed_at_6_down_after_a_lapse_it_jogs_both_ways() {
    let p = scratch("lapse-seam");
    let (bus, mut s) = matched([2048, 1], &p);
    s.reach_step(true);
    for _ in 0..3 {
        assert!(s.jog(Role::Rotation, 1.0).unwrap());
    }
    s.bench
        .controller()
        .skip(std::time::Duration::from_millis(300));
    assert!(s.jog(Role::Rotation, 1.0).is_err());
    assert!(s.wind_not_known().is_some());
    // Guarded jogs back, by the servo's own counts, to 6 down.
    let raw = |bus: &SharedSim| {
        let b = bus.bus();
        (b.position(HIGH).unwrap() + b.offset(HIGH).unwrap()) % 4096
    };
    while raw(&bus) != 1 {
        let step = if raw(&bus) > 12 { -1.0 } else { -0.1 };
        s.jog(Role::Rotation, step).unwrap();
    }
    s.confirm_zero().unwrap();
    assert_eq!(s.wind_not_known(), None);
    assert!(s.jog(Role::Rotation, -1.0).unwrap());
    assert!(rotation(&s) < -0.9, "{}", rotation(&s));
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    assert!(s.jog(Role::Rotation, 1.0).unwrap());
    assert!(rotation(&s) > 0.9, "{}", rotation(&s));
}

/// A tilt cable on the simulated stand (`OTG_SIM_STAND` has one taut at
/// 340° each way): a walk out on Reach stalls where it goes taut, each
/// way, and Reach Here keeps a jog inside that.
#[test]
fn a_sim_tilt_cable_stalls_the_reach_both_ways() {
    let p = scratch("sim-cable");
    // 2048 + 100°: the seam is 80° clockwise of 6 down.
    let (bus, mut s) = matched([2048, raw_at(2048, 100.0)], &p);
    bus.bus()
        .set_tilt_cable(HIGH, counts_of(90.0).round() as u32);
    s.reach_step(true);
    for (way, kept) in [(1.0, 1), (-1.0, 0)] {
        assert_eq!(jog_out(&mut s, way).unwrap_err(), STALLED_WORDS);
        let deg = rotation(&s);
        assert!((deg * way - 90.0).abs() < 1.0, "{deg}");
        assert!(s.jog(Role::Rotation, -way).unwrap());
        let r = s.reach_here().unwrap();
        assert!((r[kept].unwrap() - 89.0).abs() < 1.0, "{r:?}");
    }
}

/// Hugh 178 on #3145: one angle reads the same in the read-back, the
/// question and its answers: each rounds to the degree first (Norm 195).
#[test]
fn the_read_back_rounds_as_the_question_does() {
    assert_eq!(
        read_back_words([0.5, -0.4], PositionNames::HourDown),
        "Read: rotation +1° (0 full turns), tilt 0°. That is 6 Down."
    );
    assert_eq!(
        crate::stand::wind::wind_words(0.5, "6 down"),
        "1° clockwise from 6 down, as seen from the front"
    );
    assert_eq!(
        read_back_words([359.6, 0.0], PositionNames::HourDown),
        "Read: rotation +360° (1 full turn), tilt 0°. That is 6 Down."
    );
    assert_eq!(
        read_back_words([-0.3, 0.2], PositionNames::HourDown),
        "Read: rotation 0° (0 full turns), tilt 0°. That is 6 Down."
    );
}

/// Walter 211 on #3145 (Norm 201 case 5): with the rotation's cable wind
/// not known, Motors' sway of it is no planned move but guarded steps of
/// at most 1°, stopped at a stall, and it ends where it started.
#[test]
fn not_known_motors_sways_the_rotation_guarded() {
    let p = scratch("sway");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.bench
        .controller()
        .skip(std::time::Duration::from_millis(300));
    // 30° off what was kept after the gap: not known.
    assert!(bus.bus().turn_by_hand(HIGH, raw_at(2048, 30.0)));
    s.tick().unwrap();
    assert_eq!(kept(&p).rotation.wind, Some(WindState::NotKnown));
    let before = bus.bus().position(HIGH).unwrap();
    let longest = bus.bus().longest_way(HIGH).unwrap();
    let sent = bus.bus().sent().len();
    s.show(HIGH).unwrap();
    let b = bus.bus();
    assert_eq!(b.position(HIGH), Some(before), "back where it started");
    // It swayed to each side, as far as the sway goes (Vernon 290, mutant
    // D): the goals it was sent reach about ±WIGGLE_DEG.
    let goals: Vec<i32> = (b.sent()[sent..].iter())
        .filter(|p| {
            p[2] == HIGH && p[4] == 0x03 && p[5] == crate::stand::feetech::register::GOAL_POSITION
        })
        .map(|p| i32::from(u16::from_le_bytes([p[6], p[7]])) - i32::from(before))
        .collect();
    let wiggle = counts_of(crate::stand::bench::WIGGLE_DEG).round() as i32;
    let near = |c: i32| (c - wiggle).abs() <= 2;
    assert!(goals.iter().any(|&g| near(g)), "{goals:?}");
    assert!(goals.iter().any(|&g| near(-g)), "{goals:?}");
    let step = counts_of(GUARDED_STEP_MAX_DEG).round() as u32;
    assert!(b.longest_way(HIGH).unwrap() <= longest.max(step + 1));
    drop(b);
    // A stall stops it, its torque off.
    bus.bus().set_status(HIGH, OVERLOAD);
    assert_eq!(s.show(HIGH).unwrap_err(), STALLED_WORDS);
    assert_eq!(bus.bus().torque_on(HIGH), Some(false));
    bus.bus().set_status(HIGH, 0);
    // The tilt sways as before.
    s.show(LOW).unwrap();
}

/// Vernon 290 (mutant A): a step back that comes back without moving
/// (the servo answers but doesn't turn) keeps the stall: Reach Here and
/// the step out stay refused until a step back moves.
#[test]
fn a_step_back_that_comes_back_unmoved_keeps_the_stall() {
    let p = scratch("back-unmoved");
    let (bus, mut s) = matched([2048, 2048], &p);
    bus.bus().set_cable_stop(HIGH, raw_at(2048, 60.0), 1);
    s.reach_step(true);
    assert_eq!(
        jog_out(&mut s, GUARDED_STEP_MAX_DEG).unwrap_err(),
        STALLED_WORDS
    );
    bus.bus().set_stuck(HIGH, true);
    let at = bus.bus().position(HIGH);
    let _ = s.jog(Role::Rotation, -1.0).unwrap();
    assert_eq!(bus.bus().position(HIGH), at);
    assert!(s.reach_here().is_err(), "still stalled");
    assert_eq!(s.jog(Role::Rotation, 1.0).unwrap_err(), STALLED_WORDS);
    bus.bus().set_stuck(HIGH, false);
    assert!(s.jog(Role::Rotation, -1.0).unwrap());
    assert!(s.reach_here().is_ok());
}

/// Vernon 290 (mutant B): a cable wind waiting for the person's confirm
/// isn't lost: no not-known words are shown. Its angle is known only to a
/// full turn, though, so the rotation jogs guarded, as the CLI's does
/// (Norm 204 on #3143): a 5° jog is refused.
#[test]
fn a_wind_waiting_for_a_confirm_isnt_lost() {
    let p = scratch("waits");
    let (bus, s) = matched([2048, 2048], &p);
    store::StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 370.0]);
        Ok(())
    })
    .unwrap();
    drop(s);
    assert!(bus.bus().turn_by_hand_across(HIGH, raw_at(2048, 370.0), 1));
    let mut s = set_up_over(&bus, &p);
    assert!(s.bench.to_confirm(HIGH).is_some(), "waits for the confirm");
    assert!(s.guarded(Role::Rotation));
    assert_eq!(s.wind_not_known(), None);
    let at = bus.bus().position(HIGH);
    let e = s.jog(Role::Rotation, 5.0).unwrap_err();
    assert!(e.contains("at most 1°"), "{e}");
    assert_eq!(bus.bus().position(HIGH), at, "nothing moved");
}

/// Vernon 290 (mutant C): on the Reach step, a jog back out toward a
/// side already kept stops [`REACH_MARGIN_DEG`] inside it.
#[test]
fn on_the_step_a_kept_side_keeps_its_margin() {
    let p = scratch("step-margin");
    let (_bus, mut s) = matched([2048, 2048], &p);
    s.reach_step(true);
    while rotation(&s) > -60.0 {
        s.jog(Role::Rotation, -1.0).unwrap();
    }
    let kept = s.reach_here().unwrap()[0].expect("anticlockwise kept");
    while rotation(&s) < -40.0 {
        s.jog(Role::Rotation, 1.0).unwrap();
    }
    jog_out(&mut s, -GUARDED_STEP_MAX_DEG).unwrap();
    let edge = kept - REACH_MARGIN_DEG;
    assert!((rotation(&s) + edge).abs() < 0.1, "{}", rotation(&s));
}
