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
        s.wind_words("6D").unwrap(),
        "540° clockwise from 6D, 1 full turn"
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
        s.wind_words("6D").unwrap(),
        "370° clockwise from 6D, 1 full turn"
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
        e.contains("370° clockwise from where teaching started, 1 full turn"),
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
    assert_eq!(k.not_known_why, Some(NotKnownWhy::LostRead));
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
        "the tilt cable is wound 1 full turn clockwise: unwind it to 6D the way it came, then \
         match the stand"
    );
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

/// Acceptance 10: a free jog of the rotation stops at the reach less
/// [`REACH_MARGIN_DEG`], and limits closer to the reach than that are
/// refused.
#[test]
fn the_free_jog_and_the_limits_stay_inside_the_reach() {
    let p = scratch("reach");
    let (bus, mut s) = matched([2048, 2048], &p);
    // Reach recorded by hand: 340° each way, as the owner measured.
    by_hand(&bus, &mut s, HIGH, 340.0, 300.0);
    let r = s.reach_here().unwrap();
    assert!(
        r[0].is_none() && (r[1].unwrap() - 340.0).abs() < 0.1,
        "{r:?}"
    );
    by_hand(&bus, &mut s, HIGH, -680.0, 300.0);
    let r = s.reach_here().unwrap();
    assert!((r[0].unwrap() - 340.0).abs() < 0.1, "{r:?}");
    assert!(s.kept_reach().is_some());
    by_hand(&bus, &mut s, HIGH, 340.0, 300.0);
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
    assert!(e.contains("inside its reach"), "{e}");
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
/// known with nothing to ask; opened far from 6D, the person confirms.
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
    let s = set_up_over(&bus, &p);
    assert_eq!(s.bench.wind(HIGH), Some(0), "the rotation: known");
    // The tilt has no reach: the person confirms.
    assert!(s.wind_to_confirm(PositionNames::HourDown).is_some());
    drop(s);
    let mut s = set_up_over(&bus, &p);
    s.confirm_wind().unwrap();
    s.keep_roles(PROTOTYPE).unwrap();
    s.matched().unwrap();
    by_hand(&bus, &mut s, HIGH, 200.0, 300.0);
    drop(s);
    let s = set_up_over(&bus, &p);
    assert_eq!(s.bench.wind(HIGH), None, "+200°: another turn within reach");
    assert_eq!(
        s.wind_to_confirm(PositionNames::HourDown).as_deref(),
        Some("Rotation: 200° clockwise from 6D. Tilt: 0° from 6D")
    );
}
