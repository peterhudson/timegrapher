//! Set Up following the cable wind on a simulated controller (Norm 192 on
//! #3099): hand turns past a whole turn read as what they are, Match is
//! refused a turn away from 6D, a gap leaves the cable wind not known,
//! reach bounds the free jog and the limits, and a recentre moves only the
//! zero. Acceptance tests 1, 3, 4, 7, 8 and 10 of the ruling.

use std::fs;
use std::time::Duration;

use super::*;
use crate::position_names::PositionNames;
use crate::session::Position;
use crate::stand::controller::{Controller, ARRIVAL_POLL};
use crate::stand::feetech::sim::{SimBus, SimServo};
use crate::stand::geometry::counts_of;
use crate::stand::port::{ControllerInfo, ControllerKey, SharedSim};
use crate::stand::store;
use crate::stand::wind::{NotKnownWhy, WindState, REACH_MARGIN_DEG};

const LOW: u8 = 1;
const HIGH: u8 = 2;

/// The prototype's roles: the rotation servo on bus ID 2.
const PROTOTYPE: Roles = Roles {
    rotation: HIGH,
    tilt: LOW,
};

const CROWN: PositionNames = PositionNames::Crown;

fn key() -> ControllerKey {
    ControllerKey::Sim(1)
}

fn id() -> StandId {
    StandId::new(key(), LOW, HIGH)
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("otg-follow-{name}-{}", std::process::id()));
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
    SetUp::on(bench, id(), store.to_path_buf())
}

/// A stand, tilt (bus ID 1) and rotation (bus ID 2) at `counts`, its
/// roles kept and matched at 6D where it stands.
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

fn kept(store: &std::path::Path) -> StandSettings {
    StandStore::load_from(store).unwrap().stands[0].clone()
}

/// Turn the servo on `id` by hand by `deg` (+ up its counts), its torque
/// off, at `deg_per_s`, the sheet following each [`ARRIVAL_POLL`].
fn by_hand(bus: &SharedSim, s: &mut SetUp, id: u8, deg: f64, deg_per_s: f64) {
    let total = counts_of(deg).round() as i32;
    let per_read = deg_per_s * ARRIVAL_POLL.as_secs_f64();
    let reads = (deg.abs() / per_read).ceil() as i32;
    let start = i32::from(bus.bus().position(id).unwrap());
    let mut was = start;
    for n in 1..=reads {
        let at = start + (f64::from(total) * f64::from(n) / f64::from(reads)).round() as i32;
        let across = at.div_euclid(4096) - was.div_euclid(4096);
        let raw = at.rem_euclid(4096) as u16;
        assert!(bus.bus().turn_by_hand_across(id, raw, across), "torque off");
        was = at;
        s.bench.controller().skip(ARRIVAL_POLL);
        s.tick().unwrap();
    }
}

/// Acceptance 1, through Set Up: a hand turn of +540° at 700°/s across
/// the seam reads +540°, to the count.
#[test]
fn a_hand_turn_past_a_whole_turn_reads_as_what_it_is() {
    let p = scratch("540");
    let (bus, mut s) = matched([2048, 3900], &p);
    by_hand(&bus, &mut s, HIGH, 540.0, 700.0);
    let deg = s.angles().unwrap()[0];
    assert_eq!(counts_of(deg).round() as i32, counts_of(540.0) as i32);
    assert_eq!(
        s.wind_words().unwrap(),
        "540° clockwise from 6D, as seen from the front (1 full turn and 180°)"
    );
    // Kept as it went, every WIND_WRITE_DEG at least.
    let k = kept(&p).rotation;
    assert_eq!(k.wind, Some(WindState::Kept));
    let w = k.wind_counts.unwrap();
    assert!(
        f64::from((w - 6144).abs()) <= counts_of(15.0),
        "kept {w} of 6144"
    );
    drop(s);
    assert_eq!(kept(&p).rotation.wind_counts, Some(6144), "kept on close");
}

/// Acceptance 3, the 10 Dec case: from 6D, a hand turn to +370°. Set Here
/// (the angles the sheet shows), Save Here and Finish see +370°, "1 full
/// turn and 10° clockwise", never +10°, and limits there are refused.
#[test]
fn the_10_dec_case_reads_370_degrees_never_10() {
    let p = scratch("370");
    let (bus, mut s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 340.0]);
        Ok(())
    })
    .unwrap();
    by_hand(&bus, &mut s, HIGH, 370.0, 300.0);
    // The encoder alone reads about 10°.
    let raw = bus.bus().position(HIGH).unwrap();
    assert!((i32::from(raw) - 2048 - 114).abs() <= 1, "{raw}");
    // Set Here takes the sheet's angles: +370°.
    let here = s.angles().unwrap();
    assert!((here[0] - 370.0).abs() < 0.1, "{here:?}");
    assert_eq!(
        s.wind_words().unwrap(),
        "370° clockwise from 6D, as seen from the front (1 full turn and 10°)"
    );
    // Limits taken there: refused (a span past a turn, and past the reach).
    let at_370 = StandLimits {
        rotation: [-170.0, here[0]],
        tilt: [-95.0, 95.0],
    };
    assert!(s.finish(at_370, CROWN).is_err());
    // Limits that would read +10° as inside: refused too, the stand being
    // wound 370°, outside them.
    let at_10 = StandLimits {
        rotation: [-170.0, 180.0],
        tilt: [-95.0, 95.0],
    };
    let e = s.finish(at_10, CROWN).unwrap_err();
    assert!(e.contains("outside these limits"), "{e}");
    assert_eq!(kept(&p).rotation.limits_deg, None, "nothing kept");
}

/// Acceptance 3 for Save Here: teaching from where it stands, a hand turn
/// to +370° is refused with the cable wind's words, never saved as +10°.
#[test]
fn save_here_after_a_hand_turn_past_a_turn_is_refused() {
    let p = scratch("370-teach");
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, 2048),
        SimServo::new(HIGH, 2048),
    ]));
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.built_differently().unwrap();
    s.teach(Position::H12).unwrap();
    by_hand(&bus, &mut s, HIGH, 370.0, 300.0);
    let e = s.teach(Position::H3).unwrap_err();
    assert!(
        e.contains(
            "370° clockwise from where teaching started, as seen from the front (1 full turn \
             and 10°)"
        ),
        "{e}"
    );
    assert!(kept(&p).taught(Position::H3).is_none(), "not saved");
    let e = s.finish_taught(CROWN).unwrap_err();
    assert!(e.contains("370°"), "{e}");
    // Back the way it came: saved where it truly is.
    by_hand(&bus, &mut s, HIGH, -280.0, 300.0);
    s.teach(Position::H3).unwrap();
    let t = kept(&p).taught(Position::H3).unwrap().at();
    assert_eq!(t[0], counts_of(90.0).round() as i32);
}

/// A sleep the steady clock missed (Felix 50 on #3118): the sheet's next
/// tick finds the servos weren't followed. The re-check (Norm 195) finds
/// the reading agrees, but at +190° another turn is within reach, so the
/// person confirms before anything is known: a full turn made while the
/// laptop slept is never taken as no move.
#[test]
fn a_laptop_sleep_asks_before_the_cable_wind_is_known_again() {
    let p = scratch("sleep");
    let (bus, mut s) = matched([2048, 2048], &p);
    by_hand(&bus, &mut s, HIGH, 190.0, 300.0);
    s.bench.controller().sleep_wall(Duration::from_secs(3600));
    s.tick().unwrap();
    assert_eq!(s.angles(), None);
    assert_eq!(s.bench.wind(HIGH), None, "not followed");
    assert!(s.bench.to_confirm(HIGH).is_some(), "the person confirms");
}

/// After a gap in a live process the re-check runs as when the port opens
/// (Norm 195 on #3118): near 6D with the reach kept, an agreeing reading
/// is known with nothing to ask.
#[test]
fn after_a_gap_a_reading_near_6d_is_known_again() {
    let p = scratch("gap-near");
    let (bus, mut s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 340.0]);
        Ok(())
    })
    .unwrap();
    s.bench.reload(&p);
    s.bench.controller().skip(Duration::from_millis(300));
    assert!(bus.bus().turn_by_hand(HIGH, 2048 + counts_of(2.0) as u16));
    s.tick().unwrap();
    let c = s.bench.wind(HIGH).expect("known again");
    assert!((f64::from(c) - counts_of(2.0)).abs() <= 1.0, "{c}");
}

/// Acceptance 4: no reply for 300 ms, then a reading 30° off the kept
/// value: not known, and every move Set Up makes is refused until 6D is
/// confirmed.
#[test]
fn a_gap_then_a_reading_off_leaves_the_cable_wind_not_known() {
    let p = scratch("gap");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.bench.controller().skip(Duration::from_millis(300));
    assert!(bus.bus().turn_by_hand(HIGH, 2048 + counts_of(30.0) as u16));
    s.tick().unwrap();
    assert_eq!(s.angles(), None);
    let k = kept(&p).rotation;
    assert_eq!(k.wind, Some(WindState::NotKnown));
    // The re-check after the gap (Norm 195): 30° off what was kept.
    assert_eq!(k.not_known_why, Some(NotKnownWhy::Disagrees));
    let at = bus.bus().position(HIGH).unwrap();
    assert!(s.check(Role::Rotation).is_err());
    assert!(s.reach_here().is_err());
    let limits = StandLimits {
        rotation: [-170.0, 180.0],
        tilt: [-95.0, 95.0],
    };
    assert!(s.finish(limits, CROWN).is_err());
    assert_eq!(bus.bus().position(HIGH).unwrap(), at, "nothing moved");
    // Confirming 6D needs it at 6D: 30° off is refused.
    assert!(s.confirm_zero().is_err());
    // Unwound by hand to 6D and confirmed: known again, at 0.
    assert!(bus.bus().turn_by_hand(HIGH, 2048));
    s.confirm_zero().unwrap();
    s.matched().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]));
    assert_eq!(kept(&p).rotation.wind, Some(WindState::Kept));
}

/// Acceptance 7: Match is refused with a followed cable wind of +355°, and
/// allowed at +3°.
#[test]
fn match_is_refused_a_whole_turn_from_6d() {
    let p = scratch("match");
    let (bus, mut s) = matched([2048, 2048], &p);
    by_hand(&bus, &mut s, HIGH, 355.0, 300.0);
    let e = s.matched().unwrap_err();
    assert_eq!(
        e,
        "the tilt cable is wound 1 full turn clockwise, as seen from the front: jog the \
         rotation back to 6D the way it came, then match the stand"
    );
    // In the user's Position Names (Hugh 169): Hour Up names 6D "12H".
    s.names = PositionNames::HourUp;
    assert!(s
        .matched()
        .unwrap_err()
        .contains("jog the rotation back to 12H the way"));
    by_hand(&bus, &mut s, HIGH, -352.0, 300.0);
    s.matched().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]), "6D is where it stands now");
}

/// Acceptance 8: a recentre (a free jog past the seam) moves the zero,
/// and the cable wind is unchanged.
#[test]
fn a_recentre_moves_the_zero_and_not_the_cable_wind() {
    let p = scratch("recentre");
    // The rotation servo rests 196 counts short of the seam.
    let (_bus, mut s) = matched([2048, 3900], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 340.0]);
        Ok(())
    })
    .unwrap();
    let zero = kept(&p).rotation.zero.unwrap();
    for _ in 0..3 {
        assert!(s.jog(Role::Rotation, 15.0).unwrap());
    }
    let k = kept(&p).rotation;
    assert_ne!(k.zero, Some(zero), "recentred: the zero moved");
    let deg = s.angles().unwrap()[0];
    let followed = counts_of(deg).round() as i32;
    assert_eq!(k.wind_counts, Some(followed), "the cable wind as followed");
    assert!((deg - 45.0).abs() < 0.5, "{deg}");
}

/// Jog the rotation guarded to `deg`, 1° steps then 0.1° near it.
fn guarded_to(s: &mut SetUp, deg: f64) {
    loop {
        let gap = deg - s.angles().unwrap()[0];
        if gap.abs() < 0.05 {
            return;
        }
        let step: f64 = if gap.abs() > 1.0 { 1.0 } else { 0.1 };
        s.jog(Role::Rotation, step.copysign(gap)).unwrap();
    }
}

/// Acceptance 10: a free jog of the rotation stops at the reach less
/// [`REACH_MARGIN_DEG`], and limits closer to the reach than that are
/// refused.
#[test]
fn the_free_jog_and_the_limits_stay_inside_the_reach() {
    let p = scratch("reach");
    let (_bus, mut s) = matched([2048, 2048], &p);
    // Reach recorded on the Reach step by guarded jogs (Norm 201): 340°
    // each way, as the owner measured.
    s.reach_step(true);
    guarded_to(&mut s, 340.0);
    let r = s.reach_here().unwrap();
    assert!(
        r[0].is_none() && (r[1].unwrap() - 340.0).abs() < 0.1,
        "{r:?}"
    );
    guarded_to(&mut s, -340.0);
    let r = s.reach_here().unwrap();
    assert!((r[0].unwrap() - 340.0).abs() < 0.1, "{r:?}");
    assert!(s.kept_reach().is_some());
    s.reach_step(false);
    while s.angles().unwrap()[0] < 0.0 {
        s.jog(Role::Rotation, 15.0).unwrap();
    }
    // Jogged clockwise as far as it goes: 330°.
    while s.jog(Role::Rotation, 15.0).unwrap() {}
    let deg = s.angles().unwrap()[0];
    let edge = 340.0 - REACH_MARGIN_DEG;
    assert!((deg - edge).abs() < 0.1, "{deg}");
    let at = |high: f64| StandLimits {
        rotation: [high - 345.0, high],
        tilt: [-95.0, 95.0],
    };
    let e = s.finish(at(335.0), CROWN).unwrap_err();
    assert!(e.contains("inside the reach (−340° to +340°)"), "{e}");
    // Back to 6D, limits inside the reach less the margin: kept.
    while s.jog(Role::Rotation, -15.0).unwrap() {
        if s.angles().unwrap()[0] < 10.0 {
            break;
        }
    }
    let inside = StandLimits {
        rotation: [-170.0, 180.0],
        tilt: [-95.0, 95.0],
    };
    s.finish(inside, CROWN).unwrap();
    assert_eq!(s.kept_limits(), Some(inside));
    // Finish brought it back to 6D, and the cable wind was kept there.
    let w = kept(&p).rotation.wind_counts.unwrap();
    assert!(w.abs() <= 2, "{w}");
}

/// Before any reach is recorded, a free jog of the rotation stops at
/// Check's move and one jog step, and Finish asks for the reach first.
#[test]
fn without_a_reach_the_rotation_stays_near_6d_and_finish_asks_for_it() {
    let p = scratch("no-reach");
    let (_bus, mut s) = matched([2048, 2048], &p);
    while s.jog(Role::Rotation, -15.0).unwrap() {}
    let deg = s.angles().unwrap()[0];
    assert!((deg + UNREACHED_FREE_DEG).abs() < 0.1, "{deg}");
    let limits = StandLimits {
        rotation: [-170.0, 180.0],
        tilt: [-95.0, 95.0],
    };
    let e = s.finish(limits, CROWN).unwrap_err();
    assert!(e.starts_with("record how far the rotation reaches"), "{e}");
    // The tilt keeps its free jog of most of a turn.
    while s.jog(Role::Tilt, 15.0).unwrap() {}
    assert!((s.angles().unwrap()[1] - TILT_FREE_DEG).abs() < 0.1);
}

/// Opened again near 6D with the reach recorded, the cable wind kept is
/// known with nothing to ask; opened far from 6D, the person picks how the
/// tilt cable is wound. The tilt is never asked about: it is placed where
/// it reads, nearest what was kept (Norm 192's follow-up ruling, option c).
#[test]
fn opened_again_the_kept_cable_wind_is_rechecked() {
    let p = scratch("reopen");
    let (bus, s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 340.0]);
        Ok(())
    })
    .unwrap();
    drop(s);
    let mut s = set_up_over(&bus, &p);
    assert_eq!(s.bench.wind(HIGH), Some(0), "the rotation: known");
    assert_eq!(s.bench.wind(LOW), Some(0), "the tilt: placed, not asked");
    assert_eq!(s.wind_question(), None, "nothing to ask");
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    by_hand(&bus, &mut s, HIGH, 200.0, 300.0);
    by_hand(&bus, &mut s, LOW, 20.0, 300.0);
    drop(s);
    let s = set_up_over(&bus, &p);
    assert_eq!(s.bench.wind(HIGH), None, "+200°: another turn within reach");
    assert_eq!(
        s.wind_question().map(|q| q.words).as_deref(),
        Some(
            "Set Up last saw the rotation at 200° clockwise from 6D, as seen from the front. Only \
             the tilt cable shows the full turns: how is it wound?"
        )
    );
    // Each turn within the reach is a choice (Walter 205): +200° or −160°.
    let labels: Vec<String> = (s.wind_question().unwrap().choices.into_iter())
        .map(|c| c.label)
        .collect();
    assert_eq!(labels, ["200° Clockwise", "160° Anticlockwise"]);
    let tilt = f64::from(s.bench.wind(LOW).expect("the tilt: placed"));
    assert!((tilt - counts_of(20.0)).abs() <= 1.0, "{tilt}");
}

/// Teaching a stand built differently records its reach as Set Up does
/// (Norm 195 on #3118): with no reach kept the rotation's free jog stops at
/// [`UNREACHED_FREE_DEG`]; reach recorded by hand, it jogs on to 3D's +90°.
#[test]
fn teaching_records_the_reach_then_jogs_past_check() {
    let p = scratch("teach-reach");
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, 2048),
        SimServo::new(HIGH, 2048),
    ]));
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.built_differently().unwrap();
    while s.jog(Role::Rotation, 15.0).unwrap() {}
    assert!((s.angles().unwrap()[0] - UNREACHED_FREE_DEG).abs() < 0.1);
    by_hand(&bus, &mut s, HIGH, 340.0 - UNREACHED_FREE_DEG, 300.0);
    s.reach_here().unwrap();
    by_hand(&bus, &mut s, HIGH, -680.0, 300.0);
    s.reach_here().unwrap();
    assert!(s.kept_reach().is_some(), "both ways recorded");
    by_hand(&bus, &mut s, HIGH, 340.0, 300.0);
    for _ in 0..6 {
        s.jog(Role::Rotation, 15.0).unwrap();
    }
    assert!(
        (s.angles().unwrap()[0] - 90.0).abs() < 0.5,
        "{:?}",
        s.angles()
    );
}

/// The 10 Dec case with the sheet closed (Walter 205 on #3118): Finish at
/// 6D, a hand turn of +370° while nothing follows, then the sheet opens
/// again. The person is asked how the tilt cable is wound, +370° among the
/// answers, and picking it keeps +370°: Match is then refused, never a
/// kept +10°.
#[test]
fn reopened_after_a_full_hand_turn_asks_about_the_cable() {
    let p = scratch("reopen-370");
    let (bus, s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 370.0]);
        Ok(())
    })
    .unwrap();
    drop(s);
    let raw = (2048 + counts_of(370.0).round() as i32).rem_euclid(4096) as u16;
    assert!(bus.bus().turn_by_hand_across(HIGH, raw, 1));
    let mut s = set_up_over(&bus, &p);
    let q = s.wind_question().expect("asked");
    let labels: Vec<&str> = q.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "10° Clockwise",
            "350° Anticlockwise",
            "370° Clockwise (1 full turn and 10°)"
        ]
    );
    s.confirm_wind_as(&q.choices[2]).unwrap();
    let c = s.bench.wind(HIGH).unwrap();
    assert!((f64::from(c) - counts_of(370.0)).abs() <= 1.0, "{c}");
    assert!(s
        .matched()
        .unwrap_err()
        .contains("wound 1 full turn clockwise"));
}

/// Match while the cable question waits takes the waiting cable wind
/// like a followed one (Vernon 276): a stand left a full turn wound,
/// reopened, is refused Match until the person says how the tilt cable is
/// wound, and the kept turn isn't forgotten meanwhile.
#[test]
fn match_while_the_cable_question_waits_keeps_a_wound_turn() {
    let p = scratch("match-waits");
    let (bus, mut s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 400.0]);
        Ok(())
    })
    .unwrap();
    by_hand(&bus, &mut s, HIGH, 370.0, 300.0);
    drop(s);
    let wound = kept(&p).rotation.wind_counts.unwrap();
    assert!(
        (f64::from(wound) - counts_of(370.0)).abs() <= counts_of(15.0),
        "{wound}"
    );
    let mut s = set_up_over(&bus, &p);
    let q = s.wind_question().expect("asked");
    assert_eq!(
        s.matched().unwrap_err(),
        "the tilt cable may be wound 1 full turn clockwise, as seen from the front: answer the \
         question above how it is wound first, then match the stand"
    );
    assert_eq!(kept(&p).rotation.wind_counts, Some(wound), "still kept");
    let ten = q
        .choices
        .iter()
        .find(|c| c.label == "10° Clockwise")
        .unwrap();
    s.confirm_wind_as(ten).unwrap();
    s.matched().unwrap();
    assert_eq!(kept(&p).rotation.wind_counts, Some(0));
}

/// A choice from a question asked before the stand moved is refused
/// (Vernon 276): the cable winds to confirm follow the stand, so an
/// answer to an old question isn't taken. A fresh question's is.
#[test]
fn a_choice_from_before_the_stand_moved_is_refused() {
    let p = scratch("stale-choice");
    let (bus, mut s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 400.0]);
        Ok(())
    })
    .unwrap();
    by_hand(&bus, &mut s, HIGH, 370.0, 300.0);
    drop(s);
    let mut s = set_up_over(&bus, &p);
    let q = s.wind_question().expect("asked");
    by_hand(&bus, &mut s, HIGH, 30.0, 300.0);
    assert!(s.confirm_wind_as(&q.choices[0]).is_err());
    assert_eq!(s.bench.wind(HIGH), None, "not known");
    let fresh = s.wind_question().expect("asked again");
    s.confirm_wind_as(&fresh.choices[0]).unwrap();
    assert!(s.bench.wind(HIGH).is_some());
}

/// The write-ahead of a planned move (Vernon 276): before the torque goes
/// on, the store keeps the move's start and goal. The app quitting mid-move
/// (no arrival, no drop) leaves them there, and reopened with the reading
/// on the move's way the cable wind is kept (Norm 192, case 6).
#[test]
fn a_planned_move_is_written_ahead_and_survives_a_quit_mid_move() {
    let p = scratch("write-ahead");
    let (bus, mut s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([300.0, 300.0]);
        Ok(())
    })
    .unwrap();
    let travel = counts_of(40.0).round() as i32;
    s.bench.before_move(HIGH, travel).unwrap();
    assert_eq!(kept(&p).rotation.moving, Some([0, travel]));
    // Quit mid-move: nothing more is written.
    std::mem::forget(s);
    assert!(bus.bus().turn_by_hand(HIGH, (2048 + travel / 2) as u16));
    let s = set_up_over(&bus, &p);
    let c = s.bench.wind(HIGH).expect("kept: stopped on the move's way");
    assert!((c - travel / 2).abs() <= 1, "{c}");
}

/// Reach Here's minimum (Vernon 276): 20° from 6D is refused, and nothing
/// is recorded that way.
#[test]
fn reach_here_near_6d_is_refused_and_records_nothing() {
    let p = scratch("reach-min");
    let (bus, mut s) = matched([2048, 2048], &p);
    by_hand(&bus, &mut s, HIGH, 20.0, 300.0);
    assert!(s.reach_here().is_err());
    assert_eq!(s.reaching, [None, None]);
    assert_eq!(kept(&p).reach_deg, None);
}

/// Teaching doesn't go on with the stand outside the limits it was taught
/// (Vernon 276): a hand turn 60° past them, followed, then reopened.
#[test]
fn teaching_is_not_resumed_outside_the_limits_taught() {
    let p = scratch("resume-outside");
    let bus = SharedSim::new(SimBus::new(vec![
        SimServo::new(LOW, 2048),
        SimServo::new(HIGH, 2048),
    ]));
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    s.built_differently().unwrap();
    s.teach(Position::H12).unwrap();
    by_hand(&bus, &mut s, HIGH, 90.0, 300.0);
    s.teach(Position::H3).unwrap();
    drop(s);
    // Closed, the stand stands 60° past the high limit taught, and its
    // kept cable wind says so: the reading agrees.
    let k = kept(&p).rotation;
    let c = counts_of(k.limits_deg.unwrap()[1] + 60.0).round() as i32;
    StandStore::update_at(&p, |st| {
        st.stands[0].rotation.wind_counts = Some(c);
        Ok(())
    })
    .unwrap();
    let raw = (i32::from(k.zero.unwrap()) + c).rem_euclid(4096) as u16;
    assert!(bus.bus().turn_by_hand(HIGH, raw));
    let mut s = set_up_over(&bus, &p);
    s.keep_roles(PROTOTYPE).unwrap();
    if s.wind_question().is_some() {
        s.confirm_wind().unwrap();
    }
    let e = s.built_differently().unwrap_err();
    assert!(
        e.contains("the rotation is outside the limits it was taught"),
        "{e}"
    );
    assert!(!s.teaching);
}

/// A cable wind that isn't known is told as the sheet opens (Walter 205),
/// naming the button; the tilt never is. The Motors wiggle while the
/// rotation's confirm waits keeps it waiting.
#[test]
fn a_wind_not_known_is_told_and_a_wiggle_keeps_a_confirm_waiting() {
    let p = scratch("told");
    let (bus, s) = matched([2048, 2048], &p);
    drop(s);
    assert!(bus.bus().turn_by_hand(HIGH, 2048 + counts_of(90.0) as u16));
    assert!(bus.bus().turn_by_hand(LOW, 2048 + counts_of(40.0) as u16));
    let s = set_up_over(&bus, &p);
    assert_eq!(
        s.wind_not_known().as_deref(),
        Some(
            "The tilt cable's wind isn't known (where the servos read doesn't agree with what \
             was kept). Jog the rotation back to 6D the way it came, with the tilt cable \
             wrapped round nothing, then press It's at 6D, Cable Unwound."
        )
    );
    // The tilt 40° off what was kept: placed where it reads, not asked.
    let tilt = f64::from(s.bench.wind(LOW).expect("the tilt: placed"));
    assert!((tilt - counts_of(40.0)).abs() <= 1.0, "{tilt}");
    drop(s);
    // Followed to +200° with the reach kept, then opened again: the
    // rotation waits for a confirm, and its wiggle keeps it waiting.
    assert!(bus.bus().turn_by_hand(HIGH, 2048));
    assert!(bus.bus().turn_by_hand(LOW, 2048));
    let mut s = set_up_over(&bus, &p);
    s.confirm_zero().unwrap();
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 340.0]);
        Ok(())
    })
    .unwrap();
    s.bench.reload(&p);
    by_hand(&bus, &mut s, HIGH, 200.0, 300.0);
    drop(s);
    let mut s = set_up_over(&bus, &p);
    assert!(s.bench.to_confirm(HIGH).is_some());
    s.show(HIGH).unwrap();
    assert!(s.bench.to_confirm(HIGH).is_some(), "still waiting");
    assert_ne!(kept(&p).rotation.wind, Some(WindState::NotKnown));
}

/// Norm 192's tilt ruling (#3099): a stand set up on the sim, rotation
/// −150° to +150° and tilt ±95°, closed at 6D. Gives the bus.
fn finished(p: &std::path::Path) -> SharedSim {
    let (bus, mut s) = matched([2048, 2048], p);
    StandStore::update_at(p, |st| {
        st.stands[0].reach_deg = Some([340.0, 340.0]);
        Ok(())
    })
    .unwrap();
    let limits = StandLimits {
        rotation: [-150.0, 150.0],
        tilt: [-95.0, 95.0],
    };
    s.finish(limits, CROWN).unwrap();
    bus
}

/// Turn the servo on `id` by hand, the sheet closed, to `deg` from its
/// kept zero.
fn hand_to(bus: &SharedSim, p: &std::path::Path, id: u8, deg: f64) {
    let k = kept(p);
    let servo = if id == LOW { k.tilt } else { k.rotation };
    let sign = servo.direction.map_or(1, |d| d.sign());
    let raw = i32::from(servo.zero.unwrap()) + sign * counts_of(deg).round() as i32;
    assert!(bus.bus().turn_by_hand(id, raw.rem_euclid(4096) as u16));
}

/// A test's Turner on the stand kept in `p`, its bench opened over the
/// sim as the app opens it.
fn turner(bus: &SharedSim, p: &std::path::Path) -> crate::stand::turn::Turner {
    turner_of(bus, p, kept(p).stand().unwrap())
}

/// [`turner`] turning stand geometry `stand`, as read before a change to
/// what is kept in `p`.
fn turner_of(
    bus: &SharedSim,
    p: &std::path::Path,
    stand: crate::stand::geometry::Stand,
) -> crate::stand::turn::Turner {
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let mut bench = Bench::over(info, Controller::new(Box::new(bus.clone())), p);
    bench.follow_stands();
    crate::stand::turn::Turner::new(bench, stand, LOW, HIGH)
}

/// Test 1: the tilt kept at +20° and reading so, the rotation known: a
/// test turn goes ahead with nothing asked.
#[test]
fn a_tilt_kept_and_agreeing_lets_a_test_turn_go_ahead() {
    let p = scratch("turn-tilt-agrees");
    let bus = finished(&p);
    hand_to(&bus, &p, LOW, 20.0);
    StandStore::update_at(&p, |st| {
        st.stands[0].tilt.wind_counts = Some(counts_of(20.0).round() as i32);
        Ok(())
    })
    .unwrap();
    let mut t = turner(&bus, &p);
    t.turn(Position::H9).unwrap();
}

/// Test 2: the tilt reading 40° off its kept cable wind, inside its
/// limits: placed by its reading, nothing asked, and the turn goes ahead.
#[test]
fn a_tilt_reading_off_its_kept_wind_is_placed_and_a_test_turn_goes_ahead() {
    let p = scratch("turn-tilt-off");
    let bus = finished(&p);
    hand_to(&bus, &p, LOW, 40.0);
    let mut t = turner(&bus, &p);
    t.turn(Position::H9).unwrap();
    assert_eq!(kept(&p).tilt.wind, Some(WindState::Kept));
}

/// Test 4: the rotation's cable wind not known, the tilt fine: a test
/// turn is refused and nothing moves. The refusal says where and what to
/// press, in Set Up's own words (Hugh 180 on #3143): 6D, or where
/// teaching started on a stand being taught.
#[test]
fn a_rotation_wind_not_known_refuses_a_test_turn() {
    for (teaching, place, button) in [
        (false, "6D", "It's at 6D, Cable Unwound"),
        (
            true,
            "where teaching started",
            "It's Where Teaching Started, Cable Unwound",
        ),
    ] {
        let p = scratch(&format!("turn-rot-unknown-{teaching}"));
        let bus = finished(&p);
        // A stand being taught has no geometry of its own: the one read
        // before turns.
        let stand = kept(&p).stand().unwrap();
        StandStore::update_at(&p, |st| {
            st.stands[0].rotation.wind = Some(WindState::NotKnown);
            st.stands[0].rotation.not_known_why = Some(NotKnownWhy::LostRead);
            st.stands[0].teaching = teaching;
            Ok(())
        })
        .unwrap();
        let before = bus.bus().position(HIGH);
        let mut t = turner_of(&bus, &p, stand).in_names_of(PositionNames::HourDown);
        let e = t.turn(Position::H9).unwrap_err();
        assert_eq!(
            e,
            format!(
                "The tilt cable's wind isn't known (the servos weren't read for a moment). In \
                 Set Up, jog the rotation back to {place} the way it came, with the tilt cable \
                 wrapped round nothing, then press {button}."
            )
        );
        assert_eq!(bus.bus().position(HIGH), before, "nothing moved");
    }
}

/// Test 5: in Set Up, a hand tilt to +370° is followed and reads +370°,
/// never +10°, and Set Here there is refused.
#[test]
fn a_hand_tilt_past_a_turn_reads_as_what_it_is() {
    let p = scratch("tilt-370");
    let (bus, mut s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 340.0]);
        Ok(())
    })
    .unwrap();
    by_hand(&bus, &mut s, LOW, 370.0, 300.0);
    let here = s.angles().unwrap();
    assert!((here[1] - 370.0).abs() < 0.1, "{here:?}");
    let at_370 = StandLimits {
        rotation: [-150.0, 150.0],
        tilt: [-95.0, here[1]],
    };
    assert!(s.finish(at_370, CROWN).is_err());
    let at_10 = StandLimits {
        rotation: [-150.0, 150.0],
        tilt: [-95.0, 95.0],
    };
    let e = s.finish(at_10, CROWN).unwrap_err();
    assert!(e.contains("outside these limits"), "{e}");
    assert_eq!(kept(&p).tilt.limits_deg, None, "nothing kept");
}

/// A servo that didn't answer as the bench opened isn't followed: a move
/// of it leaves its kept cable wind not known, never kept as it was
/// (Vernon 276, m21).
#[test]
fn a_move_of_a_servo_silent_at_open_leaves_its_wind_not_known() {
    let p = scratch("silent-at-open");
    let bus = finished(&p);
    assert_eq!(kept(&p).tilt.wind, Some(WindState::Kept));
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let mut bench = Bench::over(info, Controller::new(Box::new(bus.clone())), &p);
    // Silent while the bench opens: every reply lost.
    for _ in 0..64 {
        bus.bus()
            .queue_fault(crate::stand::feetech::sim::Fault::Drop);
    }
    bench.follow_stands();
    assert_eq!(bench.wind(LOW), None, "not followed");
    bus.bus().clear_faults();
    bench.jog(LOW, 5.0).unwrap();
    let t = kept(&p).tilt;
    assert_eq!(t.wind, Some(WindState::NotKnown));
    assert_eq!(t.not_known_why, Some(NotKnownWhy::UnfollowedMove));
}

/// Norm 204 on #3143: a servo that doesn't answer at the confirm at 6
/// down gives the read's own error, not a stale zero that sends the person
/// to Match; nothing is kept.
#[test]
fn a_servo_silent_at_the_confirm_gives_the_read_error() {
    let p = scratch("silent-at-confirm");
    let bus = finished(&p);
    StandStore::update_at(&p, |st| {
        st.stands[0].rotation.wind = Some(WindState::NotKnown);
        st.stands[0].rotation.not_known_why = Some(NotKnownWhy::LostRead);
        Ok(())
    })
    .unwrap();
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let mut bench = Bench::over(info, Controller::new(Box::new(bus.clone())), &p);
    bench.follow_stands();
    for _ in 0..64 {
        bus.bus()
            .queue_fault(crate::stand::feetech::sim::Fault::Drop);
    }
    let e = (bench.winds(crate::stand::bench::WindConfirm::AtRest, None)).unwrap_err();
    bus.bus().clear_faults();
    assert!(!e.contains("match the stand again"), "{e}");
    assert!(!e.contains("doesn't read as it did"), "{e}");
    assert_eq!(kept(&p).rotation.wind, Some(WindState::NotKnown));
}

/// `timegrapher stand jog` while the rotation's cable wind isn't known
/// (Norm 201, section 4): the rotation jogs only guarded steps of at most
/// 1°, stops at a taut cable with its torque off, then jogs only back the
/// way it came; the tilt jogs as ever, and moves are refused.
#[test]
fn a_cli_jog_while_the_rotation_is_not_known_is_guarded() {
    let p = scratch("cli-guarded");
    let bus = finished(&p);
    StandStore::update_at(&p, |st| {
        st.stands[0].rotation.wind = Some(WindState::NotKnown);
        st.stands[0].rotation.not_known_why = Some(NotKnownWhy::LostRead);
        Ok(())
    })
    .unwrap();
    let k = kept(&p).rotation;
    let zero = i32::from(k.zero.unwrap());
    let sign = k.direction.map_or(1, |d| d.sign());
    let stop = (zero + sign * counts_of(2.5).round() as i32).rem_euclid(4096) as u16;
    bus.bus().set_cable_stop(HIGH, stop, sign);
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let mut bench = Bench::over(info, Controller::new(Box::new(bus.clone())), &p);
    bench.guarded = true;
    bench.follow_stands();
    assert!(bench
        .move_to(
            crate::stand::bench::Target::Angles {
                tilt_deg: None,
                rotation_deg: Some(30.0)
            },
            None
        )
        .is_err());
    assert!(bench.jog(HIGH, 5.0).unwrap_err().contains("at most 1°"));
    let mut stalled = None;
    for _ in 0..6 {
        if let Err(e) = bench.jog(HIGH, 1.0) {
            stalled = Some(e);
            break;
        }
    }
    let e = stalled.expect("stopped at the taut cable");
    assert!(e.contains("taut"), "{e}");
    assert_eq!(bus.bus().torque_on(HIGH), Some(false));
    assert!(bench.jog(HIGH, 1.0).is_err(), "not further that way");
    bench.jog(HIGH, -1.0).unwrap();
    bench.jog(LOW, 5.0).unwrap();
}

/// #3157: a hand turn too fast to follow (30° between two reads) leaves
/// the follower on the reading before it. Confirmed at 6 down and matched
/// there, the cable wind is kept from the reading the confirm and Match
/// checked, not from that stale one: later reads still say 0°, never
/// −30°.
#[test]
fn a_confirm_after_a_reading_too_fast_to_follow_keeps_where_it_reads() {
    let p = scratch("too-fast");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.bench.controller().skip(Duration::from_millis(300));
    assert!(bus.bus().turn_by_hand(HIGH, 2048 + counts_of(30.0) as u16));
    s.tick().unwrap();
    assert_eq!(kept(&p).rotation.wind, Some(WindState::NotKnown));
    // Back to 6 down in no time at all: a read too fast to follow.
    assert!(bus.bus().turn_by_hand(HIGH, 2048));
    s.confirm_zero().unwrap();
    s.matched().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]));
    // A poll later, inside the gap, the stand is read again where it
    // stands: 30° in that time is a speed any servo can turn.
    s.bench.controller().skip(Duration::from_millis(150));
    s.tick().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]));
    assert_eq!(kept(&p).rotation.wind_counts, Some(0));
}

/// Norm 204: a confirm at 6 down accepts a reading up to 5° off the zero,
/// with no whole turn. The model then draws the stand where it reads,
/// 45 counts off, not at 0°.
#[test]
fn a_confirm_a_little_off_the_zero_keeps_where_it_reads() {
    let p = scratch("a-little-off");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.bench.controller().skip(Duration::from_millis(300));
    assert!(bus.bus().turn_by_hand(HIGH, 2048 + 45));
    s.tick().unwrap();
    s.confirm_zero().unwrap();
    let off = 45.0 * 360.0 / 4096.0;
    assert_eq!(s.angles(), Some([off, 0.0]));
    s.tick().unwrap();
    assert_eq!(s.angles(), Some([off, 0.0]));
    assert_eq!(kept(&p).rotation.wind_counts, Some(45));
}

/// #3157, the confirm at 6 down alone: after a read too fast to follow,
/// the confirm keeps the cable wind from the reading it checked, with no
/// Match after it to cover for it (Vernon 293).
#[test]
fn a_confirm_alone_after_a_reading_too_fast_to_follow_keeps_where_it_reads() {
    let p = scratch("too-fast-confirm");
    let (bus, mut s) = matched([2048, 2048], &p);
    s.bench.controller().skip(Duration::from_millis(300));
    assert!(bus.bus().turn_by_hand(HIGH, 2048 + counts_of(30.0) as u16));
    s.tick().unwrap();
    assert_eq!(kept(&p).rotation.wind, Some(WindState::NotKnown));
    assert!(bus.bus().turn_by_hand(HIGH, 2048));
    s.confirm_zero().unwrap();
    s.bench.controller().skip(Duration::from_millis(150));
    s.tick().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]));
    assert_eq!(kept(&p).rotation.wind_counts, Some(0));
}

/// #3157, Match alone: the stand turned 30° between two reads (too fast
/// to follow, so the follower stays at 6 down), then matched there. It
/// reads 0° at its new zero, never 30° off (Vernon 293).
#[test]
fn a_match_after_a_reading_too_fast_to_follow_keeps_where_it_reads() {
    let p = scratch("too-fast-match");
    let (bus, mut s) = matched([2048, 2048], &p);
    assert!(bus.bus().turn_by_hand(HIGH, 2048 + counts_of(30.0) as u16));
    s.matched().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]));
    s.bench.controller().skip(Duration::from_millis(150));
    s.tick().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]));
    assert_eq!(kept(&p).rotation.wind_counts, Some(0));
}

/// #3157, teaching's start alone: the same read too fast to follow, then
/// My Stand Is Built Differently starts teaching there. It reads 0° where
/// teaching started (Vernon 293).
#[test]
fn teaching_started_after_a_reading_too_fast_to_follow_keeps_where_it_reads() {
    let p = scratch("too-fast-teach");
    let (bus, mut s) = matched([2048, 2048], &p);
    assert!(bus.bus().turn_by_hand(HIGH, 2048 + counts_of(30.0) as u16));
    s.built_differently().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]));
    s.bench.controller().skip(Duration::from_millis(150));
    s.tick().unwrap();
    assert_eq!(s.angles(), Some([0.0, 0.0]));
    assert_eq!(kept(&p).rotation.wind_counts, Some(0));
}

/// A bench over `bus` and the store in `p`, its wall clock set `gap_s`
/// after the last release kept for the rotation (or at 0 with none), then
/// following as a command or the app opens it (Norm 204 on #3143).
fn opened_after(bus: &SharedSim, p: &std::path::Path, gap_s: f64) -> Bench {
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let mut bench = Bench::over(info, Controller::new(Box::new(bus.clone())), p);
    let at = kept(p).rotation.released_at.unwrap_or(0.0);
    let wall = bench.controller().wall_now().as_secs_f64();
    bench
        .controller()
        .sleep_wall(Duration::from_secs_f64((at + gap_s - wall).max(0.0)));
    bench.follow_stands();
    bench
}

/// The rotation moved under power to 120°, where another turn is within
/// its reach (Norm 192's case 3), and the port let go. Gives the bus.
fn released_at_120(p: &std::path::Path) -> SharedSim {
    let bus = finished(p);
    let mut bench = opened_after(&bus, p, 0.0);
    bench
        .move_to(
            crate::stand::bench::Target::Angles {
                tilt_deg: None,
                rotation_deg: Some(120.0),
            },
            None,
        )
        .unwrap();
    drop(bench);
    let r = kept(p).rotation;
    assert_eq!(r.wind, Some(WindState::Kept));
    assert!(r.released_raw.is_some() && r.released_at.is_some(), "{r:?}");
    bus
}

/// The rotation's angle followed now on `bench`, degrees.
fn rotation_deg(bench: &Bench, p: &std::path::Path) -> Option<f64> {
    kept(p).rotation.angle_of(bench.wind(HIGH)?)
}

/// Norm 204's carry, tests 1 and 8: a wind followed to 120° and released
/// is known at the next open 10 s later, with nothing asked, in a command
/// and in a test's Turner alike; a move from there runs, and its release
/// is kept afresh.
#[test]
fn a_wind_released_known_is_carried_to_the_next_open() {
    let p = scratch("carry");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    assert_eq!(bench.to_confirm(HIGH), None, "nothing asked");
    let at = rotation_deg(&bench, &p).unwrap();
    assert!((at - 120.0).abs() < 0.5, "{at}");
    bench
        .move_to(
            crate::stand::bench::Target::Angles {
                tilt_deg: None,
                rotation_deg: Some(110.0),
            },
            None,
        )
        .unwrap();
    drop(bench);
    let r = kept(&p).rotation;
    let deg = r.angle_of(r.wind_counts.unwrap()).unwrap();
    assert!((deg - 110.0).abs() < 0.5, "{deg}");
    assert!(r.released_raw.is_some(), "kept afresh");
    // A test's Turner opens the same way, and turns with nothing asked.
    let at = r.released_at.unwrap();
    let mut t = turner(&bus, &p);
    drop(t.turn(Position::H9).map(|_| ()));
    assert!(at <= kept(&p).rotation.released_at.unwrap_or(at));
}

/// Test 2: a case-3 wind confirmed by the person carries to the next open.
#[test]
fn a_confirm_is_carried_to_the_next_open() {
    let p = scratch("carry-confirm");
    let bus = released_at_120(&p);
    StandStore::update_at(&p, |st| {
        st.stands[0].rotation.forget_release();
        Ok(())
    })
    .unwrap();
    let mut bench = opened_after(&bus, &p, 10.0);
    assert!(bench.to_confirm(HIGH).is_some(), "case 3 asks");
    bench
        .winds(crate::stand::bench::WindConfirm::Seen(120.0), None)
        .unwrap();
    drop(bench);
    let bench = opened_after(&bus, &p, 10.0);
    assert_eq!(bench.to_confirm(HIGH), None, "carried");
    assert!(bench.wind(HIGH).is_some());
}

/// Tests 3 to 5: a reading 6° off the one released, a gap past 300 s, or
/// a wall clock earlier than the release: no carry, and case 3 asks; the
/// release is used up. At exactly 300 s it carries.
#[test]
fn a_release_carries_only_close_by_and_soon() {
    let off_6 = |p: &std::path::Path, bus: &SharedSim| {
        let r = kept(p).rotation;
        let raw = i32::from(r.released_raw.unwrap()) + counts_of(6.0).round() as i32;
        assert!(bus.bus().turn_by_hand(HIGH, raw.rem_euclid(4096) as u16));
    };
    for (name, gap, moved, carries) in [
        ("6deg", 10.0, true, false),
        ("300s", 300.0, false, true),
        ("301s", 301.0, false, false),
        ("before", -5.0, false, false),
    ] {
        let p = scratch(&format!("carry-{name}"));
        let bus = released_at_120(&p);
        if moved {
            off_6(&p, &bus);
        }
        let bench = opened_after(&bus, &p, gap);
        assert_eq!(bench.to_confirm(HIGH).is_none(), carries, "{name}");
        assert_eq!(bench.wind(HIGH).is_some(), carries, "{name}");
        if !carries {
            assert_eq!(kept(&p).rotation.released_raw, None, "{name}: used up");
        }
    }
}

/// Test 6: let go while the wind waits for its confirm, or isn't known:
/// no release is kept, and the next open asks or refuses as before.
#[test]
fn no_release_is_kept_unless_the_wind_is_known() {
    let p = scratch("carry-waits");
    let bus = released_at_120(&p);
    StandStore::update_at(&p, |st| {
        st.stands[0].rotation.forget_release();
        Ok(())
    })
    .unwrap();
    let bench = opened_after(&bus, &p, 10.0);
    assert!(bench.to_confirm(HIGH).is_some());
    drop(bench);
    assert_eq!(kept(&p).rotation.released_raw, None);
    StandStore::update_at(&p, |st| {
        st.stands[0].rotation.lose_wind(NotKnownWhy::LostRead);
        Ok(())
    })
    .unwrap();
    drop(opened_after(&bus, &p, 10.0));
    let r = kept(&p).rotation;
    assert_eq!(r.released_raw, None);
    assert_eq!(r.wind, Some(WindState::NotKnown));
}

/// Test 7: a move kept under way (cut off before its arrival was kept):
/// its release carries nothing, and the move interval rule decides.
#[test]
fn a_move_kept_under_way_carries_nothing() {
    let p = scratch("carry-moving");
    let bus = released_at_120(&p);
    StandStore::update_at(&p, |st| {
        let r = &mut st.stands[0].rotation;
        let (raw, at) = (r.released_raw, r.released_at);
        let c = r.wind_counts.unwrap();
        r.keep_wind(c, Some([c, c + 4096]));
        assert_eq!(r.released_raw, None, "a moving write clears the release");
        (r.released_raw, r.released_at) = (raw, at);
        Ok(())
    })
    .unwrap();
    let bench = opened_after(&bus, &p, 10.0);
    assert_eq!(bench.wind(HIGH), None, "not carried");
}

/// The tilt's kept counts from its zero, in degrees as the user sees them.
fn tilt_kept_deg(p: &std::path::Path) -> f64 {
    let t = kept(p).tilt;
    t.angle_of(t.wind_counts.unwrap()).unwrap()
}

/// Vernon 295 on #3143: the tilt set up and reading inside its limits is
/// placed by that reading, even more than half a turn from its kept
/// counts: +250° with limits −80° to +260°, kept at 0, is kept at +250°,
/// never −110°, whichever way its servo turns (Norm 192's tilt ruling,
/// option c).
#[test]
fn a_tilt_inside_its_limits_is_placed_by_its_reading() {
    for reversed in [false, true] {
        let p = scratch(&format!("tilt-placed-{reversed}"));
        let bus = finished(&p);
        StandStore::update_at(&p, |st| {
            let t = &mut st.stands[0].tilt;
            t.limits_deg = Some([-80.0, 260.0]);
            t.wind_counts = Some(0);
            if reversed {
                t.direction = t.direction.map(|d| d.flipped());
            }
            Ok(())
        })
        .unwrap();
        hand_to(&bus, &p, LOW, 250.0);
        drop(opened_after(&bus, &p, 0.0));
        let deg = tilt_kept_deg(&p);
        assert!((deg - 250.0).abs() < 0.5, "reversed {reversed}: {deg}");
    }
}

/// Vernon 295 on #3143: before Finish, a tilt followed to +370° and read
/// again at the same count (+10° within one turn) is kept at the turn
/// nearest its kept counts, +370°, never +10°.
#[test]
fn before_finish_a_tilt_is_placed_nearest_its_kept_counts() {
    let p = scratch("tilt-before-finish");
    let (bus, mut s) = matched([2048, 2048], &p);
    by_hand(&bus, &mut s, LOW, 370.0, 300.0);
    drop(s);
    assert!((tilt_kept_deg(&p) - 370.0).abs() < 0.5);
    drop(opened_after(&bus, &p, 0.0));
    let deg = tilt_kept_deg(&p);
    assert!((deg - 370.0).abs() < 0.5, "{deg}");
}

/// Vernon 295 on #3143: a test turn waits while the rotation's cable wind
/// waits for its confirm, and nothing moves.
#[test]
fn a_test_turn_waits_for_a_confirm() {
    let p = scratch("turn-waits-confirm");
    let bus = finished(&p);
    hand_to(&bus, &p, HIGH, 120.0);
    StandStore::update_at(&p, |st| {
        let r = &mut st.stands[0].rotation;
        r.keep_wind(
            counts_of(120.0).round() as i32 * r.direction.unwrap().sign(),
            None,
        );
        Ok(())
    })
    .unwrap();
    let at = |id: u8| bus.bus().position(id);
    let before = [at(LOW), at(HIGH)];
    let mut t = turner(&bus, &p);
    let e = t.turn(Position::H9).unwrap_err();
    assert!(
        e.contains("say how the tilt cable is wound in Set Up first"),
        "{e}"
    );
    assert_eq!([at(LOW), at(HIGH)], before, "nothing moved");
}

/// Vernon 295 on #3143: a test turn keeps the cable wind it ends at, with
/// no move left under way.
#[test]
fn a_test_turn_keeps_where_it_ends() {
    let p = scratch("turn-keeps");
    let bus = finished(&p);
    let mut t = turner(&bus, &p);
    t.turn(Position::H3).unwrap();
    let r = kept(&p).rotation;
    assert_eq!(r.moving, None);
    let deg = r.angle_of(r.wind_counts.unwrap()).unwrap();
    assert!((deg.abs() - 90.0).abs() < 0.5, "{deg}");
}

/// Vernon 295 on #3143: while a test waits, its Turner's tick follows the
/// stand: a rotation turned a whole turn meanwhile is kept at +360°, not
/// at the 0° its reading alone would give.
#[test]
fn a_waiting_turner_follows_a_whole_turn() {
    let p = scratch("turner-tick");
    let bus = finished(&p);
    let mut t = turner(&bus, &p);
    let start = i32::from(bus.bus().position(HIGH).unwrap());
    let sign = kept(&p).rotation.direction.unwrap().sign();
    let total = sign * counts_of(360.0).round() as i32;
    let mut was = start;
    for n in 1..=120 {
        let at = start + total * n / 120;
        let across = at.div_euclid(4096) - was.div_euclid(4096);
        assert!(bus
            .bus()
            .turn_by_hand_across(HIGH, at.rem_euclid(4096) as u16, across));
        was = at;
        t.bench_mut().controller().skip(ARRIVAL_POLL);
        t.tick().unwrap();
    }
    let r = kept(&p).rotation;
    let deg = r.angle_of(r.wind_counts.unwrap()).unwrap();
    assert!((deg - 360.0).abs() < 0.5, "{deg}");
}

/// Vernon 290 on #3143: `stand wind --confirm DEG` keeps the choice it
/// names, the other turn too, and refuses an angle not listed, keeping
/// nothing.
#[test]
fn a_confirm_keeps_the_choice_it_names() {
    let p = scratch("confirm-choice");
    let bus = released_at_120(&p);
    StandStore::update_at(&p, |st| {
        st.stands[0].rotation.forget_release();
        Ok(())
    })
    .unwrap();
    let mut bench = opened_after(&bus, &p, 10.0);
    assert!(bench.to_confirm(HIGH).is_some());
    let e = (bench.winds(crate::stand::bench::WindConfirm::Seen(50.0), None)).unwrap_err();
    assert_eq!(e, "50° isn't one of the cable winds to confirm");
    assert_eq!(bench.wind(HIGH), None, "nothing kept");
    bench
        .winds(crate::stand::bench::WindConfirm::Seen(-240.0), None)
        .unwrap();
    let deg = rotation_deg(&bench, &p).unwrap();
    assert!((deg + 240.0).abs() < 0.5, "{deg}");
    let r = kept(&p).rotation;
    let kept_deg = r.angle_of(r.wind_counts.unwrap()).unwrap();
    assert!((kept_deg + 240.0).abs() < 0.5, "{kept_deg}");
}

/// Norm 204 on #3143 (with #3147, Norm 202): a stand's rotation with no
/// zero kept yet is guarded in the CLI as in Set Up: a jog over 1° is
/// refused, and a 1° step goes.
#[test]
fn a_cli_jog_of_a_rotation_with_no_zero_is_guarded() {
    let p = scratch("cli-no-zero");
    let bus = finished(&p);
    StandStore::update_at(&p, |st| {
        let r = &mut st.stands[0].rotation;
        r.zero = None;
        r.limits_deg = None;
        r.wind = None;
        r.wind_counts = None;
        r.forget_release();
        Ok(())
    })
    .unwrap();
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let mut bench = Bench::over(info, Controller::new(Box::new(bus.clone())), &p);
    bench.guarded = true;
    bench.follow_stands();
    let at = bus.bus().position(HIGH);
    let e = bench.jog(HIGH, 5.0).unwrap_err();
    assert!(e.contains("at most 1°"), "{e}");
    assert_eq!(bus.bus().position(HIGH), at, "nothing moved");
    assert!(bench.jog(HIGH, 1.0).unwrap().any_moved());
}

#[test]
fn a_tracked_stand_refuses_a_turn_when_tilt_does_not_level() {
    let p = scratch("tracked-tilt-stuck");
    let bus = finished(&p);
    let stand = kept(&p).stand().unwrap();
    let info = ControllerInfo {
        port: "sim:1".into(),
        key: key(),
        product: None,
        usb_ids: None,
    };
    let mut bench = Bench::over(info, Controller::new(Box::new(bus.clone())), &p);
    bench.guarded = true;
    bench.follow_stands();
    let mut t = crate::stand::turn::Turner::new(bench, stand, LOW, HIGH);
    t.turn(Position::CH).unwrap();
    let rot_before = bus.bus().position(HIGH);
    let tilt_before = bus.bus().position(LOW);
    bus.bus().set_stuck(LOW, true);
    let result = t.turn(Position::H12);
    let rot_after = bus.bus().position(HIGH);
    let tilt_after = bus.bus().position(LOW);
    let started = t.reading_starts();
    let note = t.reading_ends("6 down");
    println!("rotation {rot_before:?} to {rot_after:?}, tilt {tilt_before:?} to {tilt_after:?}");
    println!("result {result:?}, reading {started:?}, note {note:?}");
    assert_eq!(rot_after, rot_before);
    assert!(result.is_err());
    assert!(started.is_err());
}

/// #3174: a CLI move from a carried 120° to 110° whose process is held up
/// past [`crate::stand::wind::FOLLOW_GAP_MAX`] while the stand drives (a
/// loaded CI runner) loses following there. The move stays kept under way,
/// 120° to 110°, never as a settled 120°; the release carries nothing, and
/// the next open asks for the cable wind at 110°, where the stand is.
#[test]
fn a_move_whose_following_lapses_stays_kept_under_way() {
    let p = scratch("carry-lapse");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    assert!(rotation_deg(&bench, &p).is_some(), "carried");
    // The first wake comes at 180 ms, after the tracking limit but
    // with room for another reply before a stall (#3142).
    bench.controller().wake_late(Duration::from_millis(160));
    bench
        .move_to(
            crate::stand::bench::Target::Angles {
                tilt_deg: None,
                rotation_deg: Some(110.0),
            },
            None,
        )
        .unwrap();
    assert_eq!(bench.wind(HIGH), None, "following lapsed");
    drop(bench);
    let r = kept(&p).rotation;
    assert_eq!(r.wind, Some(WindState::Kept));
    let [from, to] = r.moving.expect("kept under way");
    let deg = |c| r.angle_of(c).unwrap();
    assert!((deg(from) - 120.0).abs() < 0.5, "{}", deg(from));
    assert!((deg(to) - 110.0).abs() < 0.5, "{}", deg(to));
    assert_eq!(r.released_raw, None, "nothing to carry");
    let bench = opened_after(&bus, &p, 10.0);
    assert_eq!(bench.wind(HIGH), None, "not carried");
    let asked = r.angle_of(bench.to_confirm(HIGH).expect("asked")).unwrap();
    assert!((asked - 110.0).abs() < 0.5, "{asked}");
}

/// A guarded move to `tilt` and `rotation` degrees on `bench`.
fn guarded_move(bench: &mut Bench, tilt: Option<f64>, rotation: f64) -> Result<(), String> {
    bench.guarded = true;
    let to = crate::stand::bench::Target::Angles {
        tilt_deg: tilt,
        rotation_deg: Some(rotation),
    };
    bench.move_to(to, None).map(|_| ())
}

/// Both servos' raw counts on `bus`, the tilt's then the rotation's.
fn raws(bus: &SharedSim) -> [u16; 2] {
    let b = bus.bus();
    [b.position(LOW).unwrap(), b.position(HIGH).unwrap()]
}

/// After a guarded move refused by a lapse (Norm 209 on #3176): the
/// rotation's kept wind is as it was, 120° with no way under way and not
/// lost as an unfollowed move, and the re-check asks for it at 120°
/// (another turn is within reach).
fn kept_at_120_and_asked(bench: &Bench, p: &std::path::Path) {
    let r = kept(p).rotation;
    assert_eq!(r.wind, Some(WindState::Kept), "{r:?}");
    assert_eq!(r.moving, None, "no way kept: {r:?}");
    assert!((r.angle_of(r.wind_counts.unwrap()).unwrap() - 120.0).abs() < 0.5);
    let asked = bench.to_confirm(HIGH).expect("asked");
    assert!((r.angle_of(asked).unwrap() - 120.0).abs() < 0.5);
}

/// Norm 209 on #3176, test (a): following of the rotation lapses after the
/// guard (a read held up 300 ms): the move is refused, nothing moved, and
/// the lapse is re-checked like any other.
#[test]
fn a_lapse_after_the_guard_refuses_the_move() {
    let p = scratch("lapse-guard");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    assert!(bench.wind(HIGH).is_some(), "carried");
    let before = raws(&bus);
    bench
        .controller()
        .slow_reply(HIGH, false, Duration::from_millis(300));
    let e = guarded_move(&mut bench, None, 110.0).unwrap_err();
    assert!(
        e.starts_with(
            "the stand wasn't followed for a moment before the rotation turned, \
             so nothing moved. The stand was last seen at"
        ),
        "{e}"
    );
    assert_eq!(raws(&bus), before, "nothing moved");
    kept_at_120_and_asked(&bench, &p);
}

/// Test (b): the lapse already led the re-check to ask for a confirm when
/// the move's ways are kept: refused, nothing moved, the confirm still
/// asked.
#[test]
fn a_lapse_with_a_confirm_asked_refuses_the_move() {
    let p = scratch("lapse-confirm");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    bench.guarded = true;
    bench.controller().skip(Duration::from_millis(300));
    bench.keep_winds(false).unwrap();
    assert!(bench.to_confirm(HIGH).is_some(), "asked");
    let stand = kept(&p).stand().unwrap();
    let ids = crate::stand::turn::Ids {
        tilt: LOW,
        rotation: HIGH,
    };
    let before = raws(&bus);
    let to = crate::stand::geometry::Angles {
        tilt_deg: 0.0,
        rotation_deg: 110.0,
    };
    let moved = bench.kept_ordered_move(&stand, ids, before, to).unwrap();
    assert!(
        matches!(
            moved,
            Err(crate::stand::turn::Refused::Unfollowed { tilt_moved: false })
        ),
        "{moved:?}"
    );
    assert_eq!(raws(&bus), before, "nothing moved");
    kept_at_120_and_asked(&bench, &p);
}

/// Test (c): following of the rotation lapses while the tilt goes level
/// (a pause woken 160 ms late): the rotation isn't driven, the tilt is kept
/// where it ended, level, and the refusal says so.
#[test]
fn a_lapse_on_the_tilts_level_leg_stops_before_the_rotation() {
    let p = scratch("lapse-level");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    guarded_move(&mut bench, Some(30.0), 120.0).unwrap();
    let before = raws(&bus);
    bench.controller().wake_late(Duration::from_millis(160));
    let e = guarded_move(&mut bench, Some(30.0), 110.0).unwrap_err();
    assert!(
        e.starts_with(
            "the stand wasn't followed for a moment before the rotation turned, \
             so the tilt went level but the rotation didn't turn."
        ),
        "{e}"
    );
    let after = raws(&bus);
    assert_eq!(after[1], before[1], "the rotation wasn't driven");
    let t = kept(&p).tilt;
    let level = t.angle_of(t.wind_counts.unwrap()).unwrap();
    assert!(level.abs() < 0.5, "tilt kept level: {level}");
    assert_ne!(after[0], before[0], "the tilt went level");
    kept_at_120_and_asked(&bench, &p);
}

/// Test (d): a guarded move with no lapse runs as before.
#[test]
fn a_guarded_move_with_no_lapse_runs() {
    let p = scratch("lapse-none");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    guarded_move(&mut bench, None, 110.0).unwrap();
    let at = rotation_deg(&bench, &p).unwrap();
    assert!((at - 110.0).abs() < 0.5, "{at}");
    drop(bench);
    let r = kept(&p).rotation;
    assert_eq!(r.moving, None);
    assert!(r.released_raw.is_some(), "kept to carry");
}

/// Hugh 185 on #3176: a test's turn refused by a lapse whose re-check
/// finds the cable wind known again says so in a test's words, with no
/// move to run again: every other turn of 120° is beyond a reach of 130°.
#[test]
fn a_test_turn_refused_by_a_lapse_says_the_wind_is_known_again() {
    let p = scratch("lapse-turner");
    let bus = released_at_120(&p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([130.0, 130.0]);
        Ok(())
    })
    .unwrap();
    let mut t = turner(&bus, &p);
    t.bench_mut().guarded = true;
    assert!(t.bench_mut().wind(HIGH).is_some(), "carried");
    let before = raws(&bus);
    (t.bench_mut().controller()).slow_reply(HIGH, false, Duration::from_millis(300));
    let e = t.turn(Position::H9).unwrap_err().to_string();
    assert_eq!(
        e,
        "the stand wasn't followed for a moment before the rotation turned, so nothing \
         moved. The cable wind is known again."
    );
    assert_eq!(raws(&bus), before, "nothing moved");
    assert!(t.bench_mut().wind(HIGH).is_some(), "known again");
}

/// Norm 213 on #3176, test (e): following of the rotation lapses after the
/// check at the start, while the tilt's way is kept and before the
/// rotation's is (a 200 ms stall), from tilt 30° so a tilt way is kept:
/// still refused, nothing moved, the tilt's way cleared, and the wind
/// never lost as an unfollowed move.
#[test]
fn a_lapse_between_the_ways_refuses_the_move() {
    let p = scratch("lapse-ways");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    // From tilt 30°, so a tilt way is kept first (Vernon 309).
    guarded_move(&mut bench, Some(30.0), 120.0).unwrap();
    let before = raws(&bus);
    bench.stall_after_tilt_way(Duration::from_millis(200));
    // To tilt 20°: the tilt's way kept is 30° to 20°.
    let e = guarded_move(&mut bench, Some(20.0), 110.0).unwrap_err();
    assert!(
        e.starts_with(
            "the stand wasn't followed for a moment before the rotation turned, \
             so nothing moved. The stand was last seen at"
        ),
        "{e}"
    );
    assert_eq!(raws(&bus), before, "nothing moved");
    assert_eq!(kept(&p).tilt.moving, None, "no tilt way left kept");
    kept_at_120_and_asked(&bench, &p);
}

/// Vernon 309 on #3186: following of the rotation lapses on its own leg,
/// its goal already written: the check is for goal writes before the
/// rotation turns, so the tilt's last leg still runs to 30°, and the
/// rotation's move stays kept under way as any lapse during a move.
#[test]
fn a_lapse_on_the_rotations_own_leg_still_ends_the_tilts() {
    let p = scratch("lapse-own-leg");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    bench.controller().wake_late(Duration::from_millis(160));
    guarded_move(&mut bench, Some(30.0), 110.0).unwrap();
    let t = kept(&p).tilt;
    let tilt = t.angle_of(t.wind_counts.unwrap()).unwrap();
    assert!((tilt - 30.0).abs() < 0.5, "the tilt's last leg ran: {tilt}");
    assert_eq!(bench.wind(HIGH), None, "following lapsed");
    assert!(kept(&p).rotation.moving.is_some(), "kept under way");
}

/// Vernon 309 on #3186: a guarded move of the tilt alone, the rotation
/// staying where it is, isn't held by a lapse of the rotation's following
/// after the guard (Norm 209's point 3: the tilt as ever).
#[test]
fn a_guarded_tilt_only_move_runs_after_a_lapse() {
    let p = scratch("lapse-tilt-only");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    bench
        .controller()
        .slow_reply(HIGH, false, Duration::from_millis(300));
    guarded_move(&mut bench, Some(30.0), 120.0).unwrap();
    let t = kept(&p).tilt;
    let tilt = t.angle_of(t.wind_counts.unwrap()).unwrap();
    assert!((tilt - 30.0).abs() < 0.5, "{tilt}");
    let rot = bus.bus().position(HIGH).unwrap();
    let r = kept(&p).rotation;
    let deg = r
        .angle_of(i32::from(rot) - i32::from(r.zero.unwrap()))
        .unwrap();
    assert!((deg - 120.0).abs() < 0.5, "the rotation stayed: {deg}");
}

/// Position goal (Some) or torque-on (None), and its servo.
fn drive_packet(p: &[u8]) -> Option<(u8, Option<u16>)> {
    use crate::stand::feetech::register::{GOAL_POSITION, TORQUE_ENABLE};
    if p[4] != 0x03 {
        return None;
    }
    match p[5] {
        GOAL_POSITION => Some((p[2], Some(u16::from_le_bytes([p[6], p[7]])))),
        TORQUE_ENABLE if p[6] == 1 => Some((p[2], None)),
        _ => None,
    }
}

/// The position goals and torque-on writes from the new move alone.
fn drive_writes(bus: &SharedSim, start: usize) -> Vec<(u8, Option<u16>)> {
    bus.bus().sent()[start..]
        .iter()
        .filter_map(|p| drive_packet(p))
        .collect()
}

fn assert_limp(bus: &SharedSim) {
    for id in [LOW, HIGH] {
        assert_eq!(bus.bus().torque_on(id), Some(false));
    }
}

fn delayed_drive(write: usize, sent: usize) {
    let p = scratch(&format!("delay-before-{write}"));
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    let before = raws(&bus);
    let start = bus.bus().sent().len();
    bench.controller().delay_write = Some((write, Duration::from_millis(161)));
    let result = guarded_move(&mut bench, None, 110.0);
    assert_eq!(raws(&bus), before, "nothing moved");
    let expected = [(HIGH, Some(before[1])), (HIGH, None)];
    assert_eq!(drive_writes(&bus, start), &expected[..sent]);
    assert_limp(&bus);
    let e = result.unwrap_err();
    assert!(
        e.starts_with(
            "the stand wasn't followed for a moment before the rotation turned, so nothing moved."
        ),
        "{e}"
    );
    kept_at_120_and_asked(&bench, &p);
}

#[test]
fn tracking_at_write_before_the_initial_goal() {
    delayed_drive(1, 0);
}

#[test]
fn tracking_at_write_before_torque_on() {
    delayed_drive(2, 1);
}

#[test]
fn tracking_at_write_before_the_target() {
    delayed_drive(3, 2);
}

/// A position goal switches torque on even at the present count. If
/// the reply to it or torque-on is lost, a lapse before the retry must
/// still release both servos and leave the move under way.
#[test]
fn tracking_at_write_lost_reply_while_preparing_to_move() {
    use crate::stand::feetech::sim::Fault;
    // Find the two packets on a normal move, without assuming how many
    // commands the guard and plan take.
    let p = scratch("delay-prepare-reference");
    let reference = released_at_120(&p);
    let mut bench = opened_after(&reference, &p, 10.0);
    let start = reference.bus().sent().len();
    guarded_move(&mut bench, None, 110.0).unwrap();
    let packets: Vec<_> = reference.bus().sent()[start..]
        .iter()
        .enumerate()
        .filter_map(|(n, p)| drive_packet(p).map(|_| n))
        .collect();
    assert_eq!(packets.len(), 3);
    for (index, &packet) in packets[..2].iter().enumerate() {
        let p = scratch(&format!("delay-prepare-retry-{index}"));
        let bus = released_at_120(&p);
        let mut bench = opened_after(&bus, &p, 10.0);
        let before = raws(&bus);
        let start = bus.bus().sent().len();
        for _ in 0..packet {
            bus.bus().queue_fault(Fault::Noise(Vec::new()));
        }
        bus.bus().queue_fault(Fault::Drop);
        bench.controller().delay_write = Some((index + 2, Duration::from_millis(161)));
        let result = guarded_move(&mut bench, None, 110.0);
        let expected = [(HIGH, Some(before[1])), (HIGH, None)];
        assert_eq!(drive_writes(&bus, start), &expected[..=index]);
        let e = result.unwrap_err();
        assert!(
            e.contains("servo didn't answer") && !e.contains("nothing moved"),
            "{e}"
        );
        assert_eq!(raws(&bus), before);
        assert_limp(&bus);
        assert!(kept(&p).rotation.moving.is_some());
        assert!(bench.wind(HIGH).is_none());
    }
}

/// A lost reply is not proof that the goal wasn't sent. A gap then
/// prohibits a retry, but the move must stay kept as under way.
#[test]
fn tracking_at_write_lost_reply_after_a_goal_is_not_a_refusal_before_motion() {
    let p = scratch("delay-goal-retry");
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    let before = raws(&bus);
    let start = bus.bus().sent().len();
    bus.bus().drop_goal_replies(1);
    bench.controller().delay_write = Some((4, Duration::from_millis(161)));
    let result = guarded_move(&mut bench, None, 110.0);
    let after = raws(&bus);
    assert_ne!(before[1], after[1], "the first goal landed");
    assert_eq!(
        drive_writes(&bus, start),
        [
            (HIGH, Some(before[1])),
            (HIGH, None),
            (HIGH, Some(after[1]))
        ]
    );
    let e = result.unwrap_err();
    assert!(
        e.contains("servo didn't answer") && !e.contains("nothing moved"),
        "{e}"
    );
    assert_limp(&bus);
    assert!(kept(&p).rotation.moving.is_some());
    assert!(bench.wind(HIGH).is_none());
}

/// Pin the existing timing bound. One slow reply (100 ms) fits. The
/// last permitted instant still permits a write, including a retry.
#[test]
fn tracking_at_write_through_the_last_followed_instant() {
    for ms in [0, 100, 160] {
        for write in [1, 4] {
            let p = scratch(&format!("delay-ok-{ms}-{write}"));
            let bus = released_at_120(&p);
            let mut bench = opened_after(&bus, &p, 10.0);
            if write == 4 {
                bus.bus().drop_goal_replies(1);
            }
            let start = bus.bus().sent().len();
            let before = raws(&bus);
            bench.controller().delay_write = Some((write, Duration::from_millis(ms)));
            guarded_move(&mut bench, None, 110.0).unwrap();
            assert_ne!(raws(&bus)[1], before[1]);
            let sent = drive_writes(&bus, start);
            assert_eq!(sent.len(), if write == 4 { 4 } else { 3 });
            assert_limp(&bus);
        }
    }
}

/// The second read changes a tilt-only plan. The new rotation has
/// neither a kept way nor permission to move.
fn drift_after_tilt_request(ms: u64, counts: u16, rotation: Option<f64>, refused: Option<&str>) {
    let p = scratch(&format!("tilt-plan-drift-{ms}-{counts}-{rotation:?}"));
    let bus = released_at_120(&p);
    let mut bench = opened_after(&bus, &p, 10.0);
    bench.guarded = true;
    let before = raws(&bus);
    let shifted = before[1] + counts;
    let start = bus.bus().sent().len();
    bench.controller().drift_before_plan = Some((bus.clone(), Duration::from_millis(ms), shifted));
    let to = crate::stand::bench::Target::Angles {
        tilt_deg: Some(30.0),
        rotation_deg: rotation,
    };
    let result = bench.move_to(to, None);
    assert!(bench.controller().drift_before_plan.is_none());
    let after = raws(&bus);
    assert_eq!(after[1], shifted, "the stand did not drive the rotation");
    assert_limp(&bus);
    if let Some(words) = refused {
        assert_eq!(after[0], before[0]);
        assert!(drive_writes(&bus, start).is_empty());
        let e = result.unwrap_err();
        assert!(e.starts_with(words), "{e}");
        if ms > 160 {
            assert!(bench.wind(HIGH).is_none());
            assert!(bench.to_confirm(HIGH).is_some());
        } else {
            assert!(bench.wind(HIGH).is_some());
        }
        let stand = kept(&p);
        assert_eq!(stand.tilt.moving, None);
        assert_eq!(stand.rotation.moving, None);
    } else {
        result.unwrap();
        assert_ne!(after[0], before[0], "the tilt moved");
        assert!(drive_writes(&bus, start).iter().all(|(id, _)| *id == LOW));
    }
}

#[test]
fn tracking_at_write_a_tilt_cannot_add_a_rotation_after_a_lapse() {
    for rotation in [None, Some(120.5)] {
        drift_after_tilt_request(
            210,
            32,
            rotation,
            Some(
                "the stand wasn't followed for a moment before the rotation turned, so nothing moved.",
            ),
        );
    }
}

#[test]
fn tracking_at_write_a_tilt_cannot_add_an_unplanned_rotation_while_followed() {
    drift_after_tilt_request(20, 12, None, Some("the stand's rotation servo is at +121°"));
}

#[test]
fn tracking_at_write_genuine_tilt_only_still_runs() {
    drift_after_tilt_request(20, 11, None, None);
    drift_after_tilt_request(210, 0, None, None);
}

/// At the first wake, 20 + 210 ms have elapsed. A further command with
/// its reply allowance would exceed the planned leg's 300 ms budget.
/// Release comes next, before any poll or next leg, even when a previous
/// poll found the destination. Nothing uncertain survives reopening.
#[test]
fn a_late_wake_releases_the_pair_before_any_new_poll_or_leg() {
    use crate::stand::feetech::register::{MOVING, TORQUE_ENABLE};
    for (case, driven, guarded) in [
        ("plain", HIGH, false),
        ("on-level", LOW, true),
        ("on-rotation", HIGH, true),
    ] {
        let p = scratch(&format!("progress-late-{case}"));
        let bus = released_at_120(&p);
        let mut bench = opened_after(&bus, &p, 10.0);
        if driven == LOW {
            guarded_move(&mut bench, Some(30.0), 120.0).unwrap();
        }
        let start = bus.bus().sent().len();
        bench.controller().wake_late(Duration::from_millis(210));
        let result = if guarded {
            guarded_move(&mut bench, Some(30.0), 110.0)
        } else {
            bench
                .move_to(
                    crate::stand::bench::Target::Angles {
                        tilt_deg: None,
                        rotation_deg: Some(110.0),
                    },
                    None,
                )
                .map(|_| ())
        };
        let error = result.unwrap_err();
        assert!(error.contains("stalled"), "{case} {error}");
        assert_limp(&bus);
        let sent = bus.bus().sent()[start..].to_vec();
        let flags = sent.iter().filter(|p| p[4..6] == [2, MOVING]).count();
        assert_eq!(flags, 1, "{case}");
        let off = sent
            .iter()
            .position(|p| p[4..].starts_with(&[3, TORQUE_ENABLE, 0]))
            .unwrap();
        let partner = if driven == HIGH { LOW } else { HIGH };
        assert_eq!(sent[off][2], driven);
        assert_eq!(sent[off + 1][2], partner);
        assert_eq!(sent[off + 1][4..7], [3, TORQUE_ENABLE, 0]);
        assert!(sent[off..].iter().all(|p| drive_packet(p).is_none()));
        assert_eq!(drive_writes(&bus, start).len(), 3, "only the first leg");
        assert_eq!(bench.wind(HIGH), None);
        drop(bench);
        assert_eq!(kept(&p).rotation.released_raw, None);
        let reopened = opened_after(&bus, &p, 10.0);
        assert_eq!(reopened.wind(HIGH), None, "{case}");
    }
}

/// A guarded stand with the rotation limits of the other-way tests
/// (#3183) and room for either −90° or +270° in the cable reach.
fn wide_turner(tag: &str) -> (SharedSim, crate::stand::turn::Turner, PathBuf) {
    let p = scratch(tag);
    let (bus, mut s) = matched([2048, 2048], &p);
    StandStore::update_at(&p, |st| {
        st.stands[0].reach_deg = Some([340.0, 340.0]);
        Ok(())
    })
    .unwrap();
    s.finish(
        StandLimits {
            rotation: [-140.0, 210.0],
            tilt: [-95.0, 95.0],
        },
        CROWN,
    )
    .unwrap();
    drop(s);
    let mut t = turner(&bus, &p);
    t.bench_mut().guarded = true;
    (bus, t, p)
}

/// Follow each simulated sample, including the turn count which a
/// single raw reading cannot distinguish.
fn follow_to(bus: &SharedSim, t: &mut crate::stand::turn::Turner, p: &std::path::Path, deg: f64) {
    let r = kept(p).rotation;
    let sign = r.direction.unwrap().sign();
    let zero = i32::from(r.zero.unwrap());
    let start = i32::from(bus.bus().position(HIGH).unwrap());
    let counts = counts_of(deg).round() as i32;
    let goal = zero + sign * counts;
    let mut was = start;
    for n in 1..=120 {
        let at = start + (goal - start) * n / 120;
        let across = at.div_euclid(4096) - was.div_euclid(4096);
        assert!(bus
            .bus()
            .turn_by_hand_across(HIGH, at.rem_euclid(4096) as u16, across));
        was = at;
        t.bench_mut().controller().skip(ARRIVAL_POLL);
        t.tick().unwrap();
    }
    assert_eq!(
        i32::from(bus.bus().position(HIGH).unwrap()),
        goal.rem_euclid(4096)
    );
    assert_eq!(t.bench_mut().wind(HIGH), Some(sign * counts));
    assert_eq!(rotation_deg(t.bench_mut(), p).map(f64::round), Some(deg));
}

fn wrote_goal(bus: &SharedSim, before: usize) -> bool {
    use crate::stand::feetech::register;
    bus.bus().sent()[before..]
        .iter()
        .any(|p| p[4] == 0x03 && p[5] == register::GOAL_POSITION)
}

fn level_at(rotation: f64) -> crate::stop::Stop {
    crate::stop::Stop::typed("Side", 0.0, rotation).unwrap()
}

/// Both the apparent no-op and the turn back to zero start outside
/// the range. No goal, no position reached, and no reading can start.
#[test]
fn a_turn_from_270_never_starts_at_minus_90() {
    for target in [-90.0, 0.0] {
        let (bus, mut t, p) = wide_turner(&format!("turn-270-{target}"));
        follow_to(&bus, &mut t, &p, 270.0);
        let sent = bus.bus().sent().len();
        let result = t.turn(level_at(target));
        assert!(!wrote_goal(&bus, sent), "{result:?}");
        assert!(result.is_err());
        assert!(t.begin_reading().is_err());
        assert_eq!(rotation_deg(t.bench_mut(), &p), Some(270.0));
    }
}

/// Identical raw readings, both cable winds chosen by the real
/// confirmation path. Only the stand at −90° can turn back to zero.
#[test]
fn a_confirmed_whole_turn_is_respected_before_a_goal() {
    for selected in [-90.0, 270.0] {
        let p = scratch(&format!("confirm-before-goal-{selected}"));
        let bus = finished(&p);
        hand_to(&bus, &p, HIGH, -90.0);
        StandStore::update_at(&p, |st| {
            let r = &mut st.stands[0].rotation;
            r.keep_wind(
                counts_of(-90.0).round() as i32 * r.direction.unwrap().sign(),
                None,
            );
            r.forget_release();
            Ok(())
        })
        .unwrap();
        let mut b = opened_after(&bus, &p, 10.0);
        b.guarded = true;
        let count =
            counts_of(selected).round() as i32 * kept(&p).rotation.direction.unwrap().sign();
        assert!(b.wind_choices(HIGH).contains(&count));
        b.confirm_wind_as(HIGH, count).unwrap();
        assert_eq!(rotation_deg(&b, &p), Some(selected));
        let sent = bus.bus().sent().len();
        let result = b.move_to(
            crate::stand::bench::Target::Angles {
                tilt_deg: Some(0.0),
                rotation_deg: Some(0.0),
            },
            Some(HIGH),
        );
        if selected < 0.0 {
            result.unwrap();
            assert_eq!(rotation_deg(&b, &p), Some(0.0));
        } else {
            assert!(!wrote_goal(&bus, sent), "{result:?}");
            assert!(result.is_err());
            assert!(result.unwrap_err().contains("tracked rotation"));
            assert_eq!(rotation_deg(&b, &p), Some(selected));
        }
    }
}

/// A complete turn to the same encoder count before a reading starts
/// prevents it. During an open reading it flags it.
#[test]
fn a_whole_turn_is_seen_at_both_ends_of_a_reading() {
    for during in [false, true] {
        let (bus, mut t, p) = wide_turner(&format!("reading-270-{during}"));
        t.turn(level_at(-90.0)).unwrap();
        t.begin_reading().unwrap();
        assert!(!t.end_reading().unwrap().flagged());
        if during {
            t.begin_reading().unwrap();
        }
        follow_to(&bus, &mut t, &p, 270.0);
        if during {
            assert!(t.end_reading().unwrap().flagged());
        } else {
            assert!(t.begin_reading().is_err());
        }
    }
}

/// A reading cannot silently use a fresh epoch after the turn.
#[test]
fn a_reading_keeps_the_turns_followed_zero() {
    for during in [false, true] {
        let (_bus, mut t, _p) = wide_turner(&format!("reading-gap-{during}"));
        t.turn(level_at(-90.0)).unwrap();
        if during {
            t.begin_reading().unwrap();
        }
        t.bench_mut().controller().lose(HIGH);
        if during {
            assert!(t.reading_ends("Side").is_some());
        } else {
            assert!(t.begin_reading().is_err());
        }
    }
}

/// The last good reading is at +210°. A sudden +10° is too fast to
/// follow. It must not be treated as the opposite limit at −140°.
#[test]
fn a_dropped_sample_cannot_change_the_turn() {
    let (bus, mut t, p) = wide_turner("dropped-limit");
    follow_to(&bus, &mut t, &p, 210.0);
    hand_to(&bus, &p, HIGH, 220.0);
    let sent = bus.bus().sent().len();
    let result = t.turn(level_at(-140.0));
    assert!(result.is_err(), "{result:?}");
    assert!(!wrote_goal(&bus, sent));
}

#[test]
fn refusing_the_wrong_turn_releases_a_previously_held_servo() {
    use crate::stand::feetech::{Bus, Torque};
    let (bus, mut t, p) = wide_turner("held-wrong-turn");
    follow_to(&bus, &mut t, &p, 270.0);
    let mut other = Bus::new(bus.clone());
    other.set_torque(LOW, Torque::On).unwrap();
    let sent = bus.bus().sent().len();
    let result = t.bench_mut().move_to(
        crate::stand::bench::Target::Angles {
            tilt_deg: Some(0.0),
            rotation_deg: Some(0.0),
        },
        Some(HIGH),
    );
    assert_eq!(bus.bus().torque_on(LOW), Some(false));
    assert!(!wrote_goal(&bus, sent), "{result:?}");
    assert!(result.is_err());
}

#[test]
fn a_jog_cannot_turn_from_270_as_if_at_minus_90() {
    let (bus, mut t, p) = wide_turner("jog-wrong-turn");
    follow_to(&bus, &mut t, &p, 270.0);
    let sent = bus.bus().sent().len();
    let result = t.bench_mut().jog(HIGH, 90.0);
    assert!(!wrote_goal(&bus, sent), "{result:?}");
    assert!(result.is_err());
    assert_eq!(rotation_deg(t.bench_mut(), &p), Some(270.0));
}

/// The last sample reaches the same raw count as the requested
/// position, but the follower could not accept it.
#[test]
fn a_dropped_sample_cannot_validate_a_reading() {
    for during in [false, true] {
        let (bus, mut t, p) = wide_turner(&format!("drop-reading-{during}"));
        t.turn(level_at(-90.0)).unwrap();
        if during {
            t.begin_reading().unwrap();
        }
        follow_to(&bus, &mut t, &p, 180.0);
        hand_to(&bus, &p, HIGH, 270.0);
        if during {
            assert!(t.reading_ends("Side").is_some());
        } else {
            assert!(t.begin_reading().is_err());
        }
    }
}

/// The encoder gap still admits its original jog back to the nearer
/// limit. The very same count a full turn away is not that gap.
#[test]
fn a_tracked_inward_jog_can_leave_the_adjacent_gap() {
    for (from, limit, step) in [(212., 210., -5.), (-142., -140., 5.)] {
        let (bus, mut t, p) = wide_turner(&format!("adjacent-{from}"));
        follow_to(&bus, &mut t, &p, from);
        let before = bus.bus().sent().len();
        let outward = t.bench_mut().jog(HIGH, -step);
        assert!(outward.is_err());
        assert!(drive_writes(&bus, before).is_empty());
        t.bench_mut().jog(HIGH, step).unwrap();
        assert_eq!(rotation_deg(t.bench_mut(), &p).map(f64::round), Some(limit));
        assert_limp(&bus);
    }
}

/// A refused jog kept no way under way. A lost reply to an actual goal
/// must keep its way and cannot be reported as a refusal before motion.
#[test]
fn tracking_at_write_a_guarded_jog_distinguishes_an_unanswered_goal() {
    for write in 1..=4 {
        let p = scratch(&format!("delay-jog-{write}"));
        let bus = released_at_120(&p);
        let mut bench = opened_after(&bus, &p, 10.);
        bench.guarded = true;
        let before = raws(&bus);
        let start = bus.bus().sent().len();
        if write == 4 {
            bus.bus().drop_goal_replies(1);
        }
        bench.controller().delay_write = Some((write, Duration::from_millis(161)));
        let message = bench.jog(HIGH, -10.).unwrap_err();
        assert_limp(&bus);
        assert_eq!(drive_writes(&bus, start).len(), write - 1);
        if write == 4 {
            assert_ne!(raws(&bus), before);
            assert!(message.contains("servo didn't answer"), "{message}");
            assert!(kept(&p).rotation.moving.is_some());
        } else {
            assert_eq!(raws(&bus), before);
            kept_at_120_and_asked(&bench, &p);
            assert!(message.contains("nothing moved"), "{message}");
        }
    }
}

/// A limp count can look like the far limit after the servo sags out
/// of the range. It must not be reported as an arrival on that turn.
#[test]
fn a_tracked_jog_cannot_land_on_the_wrong_turn() {
    for shift in [114, 230] {
        let (bus, mut t, p) = wide_turner(&format!("sag-jog-{shift}"));
        follow_to(&bus, &mut t, &p, 200.);
        let sign = kept(&p).rotation.direction.unwrap().sign();
        bus.bus().set_sag(HIGH, (sign * shift) as i16, 0);
        let result = t.bench_mut().jog(HIGH, 10.);
        assert!(result.is_err(), "{result:?}");
        assert_limp(&bus);
    }
}

#[test]
fn a_lapse_on_a_later_wiggle_leg_reports_what_moved() {
    for later in [false, true] {
        let p = scratch(&format!("wiggle-lapse-{later}"));
        let bus = released_at_120(&p);
        let mut bench = opened_after(&bus, &p, 10.);
        bench.guarded = true;
        let before = raws(&bus);
        let start = bus.bus().sent().len();
        let write = if later { 7 } else { 4 };
        bench.controller().delay_write = Some((write, Duration::from_millis(161)));
        let message = bench.wiggle(Some(HIGH), 2).unwrap_err();
        assert_eq!(drive_writes(&bus, start).len(), write - 1);
        assert_limp(&bus);
        assert_eq!(kept(&p).rotation.moving, None);
        assert!(!message.contains("nothing moved"), "{message}");
        if later {
            assert_eq!(raws(&bus), before);
            assert!(
                message.starts_with(
                    "the stand wasn't followed for a moment, so this outward step didn't start."
                ),
                "{message}"
            );
        } else {
            assert_ne!(raws(&bus), before);
            assert!(
                message.starts_with("the stand wasn't followed for a moment after the outward step, so the return didn't start."),
                "{message}"
            );
        }
    }
}

/// A whole-turn refusal is still a failed preflight. Its release can
/// go unheard even when no new move has been sent.
#[test]
fn a_wrong_turn_preserves_an_unheard_preflight_release() {
    use crate::stand::feetech::{sim::Fault, Bus, Torque};
    let (bus, mut t, p) = wide_turner("wrong-turn-unheard-release");
    follow_to(&bus, &mut t, &p, 270.0);
    let mut other = Bus::new(bus.clone());
    other.set_torque(LOW, Torque::On).unwrap();
    let sent = bus.bus().sent().len();
    // Both pings and both position reads succeed. The holding tilt
    // misses the subsequent release. Rotation must still receive it.
    for _ in 0..4 {
        bus.bus().queue_fault(Fault::Noise(Vec::new()));
    }
    bus.bus().queue_fault(Fault::Unheard);
    let error = t
        .bench_mut()
        .move_to(
            crate::stand::bench::Target::Angles {
                tilt_deg: Some(0.0),
                rotation_deg: Some(0.0),
            },
            Some(HIGH),
        )
        .unwrap_err();
    assert!(!wrote_goal(&bus, sent), "{error}");
    assert_eq!(bus.bus().torque_on(LOW), Some(true));
    assert!(bus.bus().sent()[sent..].iter().any(|packet| {
        packet[2] == HIGH
            && packet[4..].starts_with(&[3, crate::stand::feetech::register::TORQUE_ENABLE, 0])
    }));
    assert!(error.contains("tracked rotation"), "{error}");
    assert!(error.contains("release of bus ID 1"), "{error}");
}
