//! A window whose two sides' unlock-to-drop times disagree gives no
//! unlock beat error and no amplitude (Norm's ruling on #1788, #1707).

use super::*;
use crate::escapement::Escapement;

/// A window whose sides were `e` and `o` ms from the drop at their
/// unlocks, read at `deg` degrees each side.
fn win(i: usize, e: f64, o: f64, deg: f64) -> AmplitudeWindow {
    AmplitudeWindow {
        start_s: 2.0 * i as f64,
        end_s: 2.0 * i as f64 + 2.0,
        even_deg: Some(deg),
        odd_deg: Some(deg - 5.0),
        beat_error_ms: Some(0.3),
        beat_error_unlock_ms: unlock_beat_error_ms(Some(0.3), Some(-e), Some(-o)),
        even_unlock_ms: Some(-e),
        odd_unlock_ms: Some(-o),
        even_drop_ms: Some(0.0),
        odd_drop_ms: Some(0.0),
        extra: None,
        sound_1: [0.3; 2],
    }
}

/// A co-axial whose Tick's unlock-to-drop time is 1.5 of its Tock's by
/// design, with a stretch where the Tick's unlock is read on an earlier
/// sound (2.25, 1.5 of the design). Read for a co-axial, against the watch's own ratio,
/// every healthy window keeps its unlock beat error and the stretch
/// gives none; read against a lever's 1, the healthy ones would go.
fn coaxial(n: usize, misread: std::ops::Range<usize>) -> Vec<AmplitudeWindow> {
    (0..n)
        .map(|i| {
            let e = if misread.contains(&i) { 13.5 } else { 9.0 };
            win(i, e, 6.0, 280.0)
        })
        .collect()
}

#[test]
fn a_co_axial_is_judged_against_its_own_sides_ratio() {
    let mut w = coaxial(40, 20..24);
    screen_unlock_beat_error(&mut w, Escapement::CoAxial);
    for (i, w) in w.iter().enumerate() {
        let bad = (20..24).contains(&i);
        assert_eq!(w.sides_disagree(), bad, "{i}: {w:?}");
        assert_eq!(w.beat_error_unlock_ms.is_none(), bad, "{i}: {w:?}");
        assert_eq!(w.mean().is_none(), bad, "{i}: {w:?}");
    }
    let mut lever = coaxial(40, 20..24);
    screen_unlock_beat_error(&mut lever, Escapement::SwissLever);
    assert!(lever.iter().all(|w| w.beat_error_unlock_ms.is_none()));
}

/// Under 30 windows a co-axial has no reference of its own, so the screen
/// leaves its sides as they are (#1576's minimum).
#[test]
fn a_co_axial_with_too_few_windows_is_not_judged_on_its_sides() {
    let mut w = coaxial(29, 10..12);
    screen_unlock_beat_error(&mut w, Escapement::CoAxial);
    assert!(w.iter().all(|w| !w.sides_disagree() && w.mean().is_some()));
}

/// A window judged to disagree is judged afresh by the next screen: once
/// the co-axial's own ratio is known, its healthy windows' amplitudes come
/// back as read, and a lone outlier the side screen left out stays out.
#[test]
fn a_screen_run_again_puts_back_what_it_left_out() {
    let mut w = coaxial(40, 20..24);
    let as_read: Vec<[Option<f64>; 2]> = w.iter().map(|w| [w.even_deg, w.odd_deg]).collect();
    screen_unlock_beat_error(&mut w, Escapement::SwissLever);
    assert!(w.iter().all(|w| w.sides_disagree() && w.mean().is_none()));
    w[5].edit_extra(|x| x.outlier_deg[1] = Some(150.0));
    w[5].odd_deg = None;
    w[5].edit_extra(|x| x.sides_moved[1] = false);
    screen_unlock_beat_error(&mut w, Escapement::CoAxial);
    for (i, w) in w.iter().enumerate() {
        let bad = (20..24).contains(&i);
        assert_eq!(w.sides_disagree(), bad, "{i}");
        if !bad && i != 5 {
            assert_eq!([w.even_deg, w.odd_deg], as_read[i], "{i}");
            assert_eq!(w.outliers(), [None, None], "{i}");
        }
    }
    assert_eq!((w[5].even_deg, w[5].odd_deg), (as_read[5][0], None));
    assert_eq!(w[5].outliers(), [None, Some(150.0)]);
    // Screening again changes nothing.
    let once: Vec<_> = w
        .iter()
        .map(|w| (w.even_deg, w.odd_deg, w.extra()))
        .collect();
    screen_unlock_beat_error(&mut w, Escapement::CoAxial);
    let twice: Vec<_> = w
        .iter()
        .map(|w| (w.even_deg, w.odd_deg, w.extra()))
        .collect();
    assert_eq!(once, twice);
}

/// The long-template choice and this screen are one test at two limits:
/// with a reference of 1 and [`SIDES_UNLOCK_AGREE_SHARE`] it is
/// `sides_go_long`'s (#1703); the screen's [`SIDES_DISAGREE_RATIO`] as a
/// share passes exactly the times within that ratio of each other.
#[test]
fn the_sides_agree_within_the_share_of_their_mean() {
    let long = SIDES_UNLOCK_AGREE_SHARE;
    assert!(sides_agree(13.0, 14.9, 1.0, long));
    assert!(!sides_agree(13.0, 16.5, 1.0, long));
    // As sides_go_long takes them: distances before the beat, negative.
    assert_eq!(
        sides_agree(-0.013, -0.0149, 1.0, long),
        sides_agree(13.0, 14.9, 1.0, long)
    );
    let screen = share_of_ratio(SIDES_DISAGREE_RATIO);
    for (e, o, r0, agree) in [
        (13.0, 16.5, 1.0, true),
        (10.0, 13.9, 1.0, true),
        (10.0, 14.1, 1.0, false),
        (14.1, 10.0, 1.0, false),
        (9.0, 6.0, 1.5, true),
        (13.5, 6.0, 1.5, false),
        (9.0, 6.0, 1.0, false),
    ] {
        assert_eq!(sides_agree(e, o, r0, screen), agree, "{e} {o} {r0}");
    }
}

/// A log screened for a co-axial and then kept for a lever reads as one
/// screened for the lever: its sides judged again against 1 (Trevor 85 on
/// #2486).
#[test]
fn a_co_axial_log_kept_for_a_lever_reads_as_one_screened_for_it() {
    let mut kept = coaxial(40, 20..24);
    screen_unlock_beat_error(&mut kept, Escapement::CoAxial);
    kept_for(&mut kept, Escapement::SwissLever);
    let mut lever = coaxial(40, 20..24);
    screen_unlock_beat_error(&mut lever, Escapement::SwissLever);
    assert_eq!(format!("{kept:?}"), format!("{lever:?}"));
    // And back again.
    kept_for(&mut kept, Escapement::CoAxial);
    let mut co = coaxial(40, 20..24);
    screen_unlock_beat_error(&mut co, Escapement::CoAxial);
    assert_eq!(format!("{kept:?}"), format!("{co:?}"));
}

/// The reason a reading gives no unlock beat error is the sides only when
/// most windows that found both sides were withheld for them (Norm 32 on
/// #2486): `disagree` of 10 such windows withheld for their sides, the
/// rest outside the far fences.
fn why_of(disagree: usize) -> crate::measure::DropWhy {
    let mut w: Vec<AmplitudeWindow> = (0..10).map(|i| win(i, 7.0, 7.0, 280.0)).collect();
    for (i, w) in w.iter_mut().enumerate() {
        w.beat_error_unlock_ms = None;
        if i < disagree {
            w.edit_extra(|x| x.sides_disagree = true);
        }
    }
    let refs: Vec<&AmplitudeWindow> = w.iter().collect();
    crate::session::window_figures(&refs, false).drop_why()
}

#[test]
fn the_sides_name_the_reason_only_when_most_windows_were_withheld_for_them() {
    use crate::measure::DropWhy;
    assert_eq!(why_of(4), DropWhy::UnlockNotFound);
    assert_eq!(why_of(5), DropWhy::UnlockNotFound);
    assert_eq!(why_of(6), DropWhy::SidesDisagree);
    assert_eq!(why_of(10), DropWhy::SidesDisagree);
    assert_eq!(why_of(0), DropWhy::UnlockNotFound);
}

/// From 30 windows a co-axial has a reference of its own (#1576's
/// minimum, inclusive), so its misread windows are withheld (Trevor 85).
#[test]
fn a_co_axial_with_30_windows_is_judged_on_its_sides() {
    let mut w = coaxial(30, 10..12);
    screen_unlock_beat_error(&mut w, Escapement::CoAxial);
    for (i, w) in w.iter().enumerate() {
        assert_eq!(w.sides_disagree(), (10..12).contains(&i), "{i}");
    }
}

/// A co-axial's reference is the median ratio, which misreads short of
/// half the windows don't move: 22 healthy windows at 1.5 and 18 misread
/// at 4.5 have a mean of 2.85, against which the healthy ones would sit
/// 1.9 off and be withheld; against the median they keep their unlock
/// beat error (Trevor 85).
#[test]
fn a_co_axial_is_judged_against_the_median_ratio() {
    let mut w: Vec<AmplitudeWindow> = (0..40)
        .map(|i| {
            win(
                i,
                if i.is_multiple_of(2) && i < 36 {
                    27.0
                } else {
                    9.0
                },
                6.0,
                280.0,
            )
        })
        .collect();
    let misread = |i: usize| i.is_multiple_of(2) && i < 36;
    assert_eq!((0..40).filter(|&i| misread(i)).count(), 18);
    screen_unlock_beat_error(&mut w, Escapement::CoAxial);
    for (i, w) in w.iter().enumerate() {
        assert_eq!(w.sides_disagree(), misread(i), "{i}");
        assert_eq!(w.beat_error_unlock_ms.is_some(), !misread(i), "{i}");
    }
}

/// A side whose edges were culled still counts as found for the majority
/// that names the reason (Norm 32: "kept or culled"): of 10 windows with
/// both sides found, 4 with a side culled, 5 withheld for their sides is
/// not more than half, so the unlock was not found (Trevor 85).
#[test]
fn culled_sides_count_towards_the_majority_that_names_the_reason() {
    let mut w: Vec<AmplitudeWindow> = (0..10).map(|i| win(i, 7.0, 7.0, 280.0)).collect();
    for (i, w) in w.iter_mut().enumerate() {
        w.beat_error_unlock_ms = None;
        if i < 5 {
            w.edit_extra(|x| x.sides_disagree = true);
        }
        if i >= 6 {
            let e = [
                w.even_unlock_ms.take().unwrap(),
                w.even_drop_ms.take().unwrap(),
            ];
            w.even_deg = None;
            w.set_culled([Some(e), None]);
        }
    }
    assert!(w.iter().all(|w| w.found_both()));
    let refs: Vec<&AmplitudeWindow> = w.iter().collect();
    assert_eq!(
        crate::session::window_figures(&refs, false).drop_why(),
        crate::measure::DropWhy::UnlockNotFound
    );
}

/// A template at 48 kHz, 20 ms long with its drop's peak at 20 ms less
/// 4 ms: floor 0.01, an unlock 6 ms before the drop, and the drop's rise,
/// a straight line from the floor 0.6 ms before its peak, with `lump`
/// adding a bump to the rise (#2641).
fn template(lump: impl Fn(f64) -> f64) -> (Vec<f32>, usize) {
    let fs = 48_000.0;
    let origin = (0.016 * fs) as usize;
    let t: Vec<f32> = (0..(0.02 * fs) as usize)
        .map(|i| {
            let ms = (i as f64 - origin as f64) / fs * 1000.0;
            let unlock = 0.3 * (-((ms + 6.0) / 0.15).powi(2)).exp();
            let rise = if (-0.6..=0.0).contains(&ms) {
                1.0 + ms / 0.6
            } else if ms > 0.0 {
                (-ms / 0.4).exp()
            } else {
                0.0
            };
            (0.01 + unlock + rise + lump(ms)) as f32
        })
        .collect();
    (t, origin)
}

/// Norm 89's acceptance 1c on #2641: a lever-shaped drop with a lower lump
/// 0.3 ms before its peak and a shallow valley between, above half, reads
/// bit for bit as today's walk, which walks back from the peak to half
/// height through any valley above it:
/// the walk crosses a lump no higher than the drop's peak. No new reason.
#[test]
fn a_lower_lump_on_a_drops_rise_is_crossed_as_before() {
    let fs = 48_000.0;
    // At -0.3 ms the rise stands at 0.51; the lump lifts it to 0.81 and
    // leaves a valley at about -0.2 ms a few percent under it.
    let bump = |ms: f64| 0.4 * (-((ms + 0.3) / 0.04).powi(2)).exp();
    let (lumpy, origin) = template(bump);
    let t = moving_average(&lumpy, ((0.0002 * fs) as usize).max(1));
    let peak = crate::dsp::argmax(&t, origin - 24, origin + 25).unwrap().0;
    let floor = 0.01;
    let (a, b) = (
        (origin as f64 - 0.32e-3 * fs) as usize,
        (origin as f64 - 0.1e-3 * fs) as usize,
    );
    let valley = (a..b).map(|i| t[i]).fold(f32::INFINITY, f32::min);
    let lump = (a - 10..a + 10).map(|i| t[i]).fold(0.0, f32::max);
    assert!(
        valley < lump && valley - floor > 0.5 * (t[peak] - floor),
        "{valley} {lump}"
    );
    assert!(lump < t[peak], "the lump is lower than the drop's peak");
    // Today's walk: back from the peak while above half, valleys and all.
    let half = floor + 0.5 * (t[peak] - floor);
    let mut i = peak;
    while t[i - 1] > half {
        i -= 1;
    }
    let today = (i - 1) as f64 + ((half - t[i - 1]) / (t[i] - t[i - 1])) as f64;
    let e = edges(&lumpy, fs, origin, 0.02).expect("edges");
    assert!(!e.not_apart);
    assert_eq!(e.peak, peak);
    assert_eq!(e.drop.to_bits(), today.to_bits(), "{e:?} {today}");
    assert!(i < a, "the walk crossed the lump");
}

/// A co-axial's small sound 0.85 ms before the drop, 0.95 as high, with
/// the valley between them anywhere from 0.3 to 0.8 of the drop: one edge
/// throughout, on the drop's own rise, and the drop is apart. As a lever's
/// it moves onto the small sound where the valley passes half (#4110). A
/// ripple 5% deep is crossed on both.
#[test]
fn a_co_axials_drop_edge_stays_on_the_drops_own_rise() {
    let fs = 48_000.0;
    let read = |valley: f32, escapement| {
        let points = [
            (-25.0, 0.01),
            (-7.1, 0.01),
            (-7.0, 0.3),
            (-6.0, 0.01),
            (-1.2, 0.01),
            (-0.85, 0.95),
            (-0.45, valley),
            (0.0, 1.0),
            (9.0, 0.01),
        ];
        let origin = (0.015 * fs) as usize;
        let level = |i: usize| {
            let ms = (i as f64 - origin as f64) / fs * 1000.0;
            let k = points.partition_point(|p| p.0 <= ms).min(points.len() - 1);
            let ((a, x), (b, y)) = (points[k - 1], points[k]);
            x + (y - x) * ((ms - a) / (b - a)) as f32
        };
        let t: Vec<f32> = (0..(0.023 * fs) as usize).map(level).collect();
        let e = edges_guided(&t, fs, origin, 0.02, None, escapement).expect("edges");
        assert!(!e.not_apart, "{valley}: {e:?}");
        (e.drop - origin as f64) / fs * 1000.0
    };
    let at = |valley: f32| [Escapement::CoAxial, Escapement::SwissLever].map(|e| read(valley, e));
    for valley in [0.3, 0.4, 0.45, 0.5, 0.55, 0.6, 0.7, 0.8] {
        let [co_axial, lever] = at(valley);
        assert!((-0.4..-0.15).contains(&co_axial), "{valley}: {co_axial} ms");
        // The 0.2 ms average fills a sharp valley a little.
        assert_eq!(lever < -0.9, valley > 0.42, "{valley}: {lever} ms");
    }
    let [ripple, lever] = at(0.9);
    assert_eq!(ripple, lever);
}

/// Where the beat time sits more than `DROP_SNAP_S` after the drop's
/// peak, the window's end lands on the drop's fall: the edge climbs to the
/// peak and reads as from the beat time itself, not as a louder sound
/// before the drop (#2641).
#[test]
fn a_peak_just_outside_the_snap_window_is_climbed_to() {
    let fs = 48_000.0;
    let (t, origin) = template(|_| 0.0);
    let at = edges(&t, fs, origin, 0.02).expect("edges");
    let late = origin + (0.0006 * fs) as usize;
    let e = edges(&t, fs, late, 0.02).expect("edges");
    assert!(!e.not_apart, "{e:?}");
    assert_eq!(e.peak, at.peak);
    assert_eq!(e.drop.to_bits(), at.drop.to_bits(), "{e:?} {at:?}");
}

/// Norm 89's acceptance 1d on #2641: a 9906-shaped window whose louder
/// earlier sound already stands above the drop at the window's end. The
/// peak stays on the drop inside the window, never climbing onto the
/// louder sound; the side is not apart, its edge on the drop's own rise.
#[test]
fn a_louder_sound_past_the_snap_window_is_not_climbed_onto() {
    let fs = 48_000.0;
    let louder = |ms: f64| 1.6 * (-((ms + 0.65) / 0.25).powi(2)).exp();
    let (t, origin) = template(louder);
    let (alone, _) = template(|_| 0.0);
    let a = edges(&alone, fs, origin, 0.02).expect("edges");
    let s = moving_average(&t, ((0.0002 * fs) as usize).max(1));
    let snap = (crate::beats::DROP_SNAP_S * fs).round() as usize;
    let lo = origin - snap;
    let (top, _) = crate::dsp::argmax(&s, lo, origin + snap + 1).unwrap();
    assert_eq!(
        top, lo,
        "the louder sound stands highest at the window's end"
    );
    assert!(s[lo - 1] > s[lo], "and rises past it");
    let e = edges(&t, fs, origin, 0.02).expect("edges");
    assert!(e.not_apart, "{e:?}");
    assert!(e.peak.abs_diff(a.peak) <= 2, "{e:?} {a:?}");
    assert!((e.drop - a.drop).abs() < 0.0003 * fs, "{e:?} {a:?}");
    // Exactly where the drop's own rise crosses halfway from the valley
    // the walk stopped at to the peak.
    let floor = e.floor;
    let half = floor + 0.5 * (s[e.peak] - floor);
    let mut i = e.peak;
    while s[i - 1] <= s[i] {
        assert!(s[i - 1] > half, "the walk reaches the valley above half");
        i -= 1;
    }
    let level = s[i] + 0.5 * (s[e.peak] - s[i]);
    let j = (i..=e.peak).find(|&j| s[j] > level).unwrap();
    let want = (j - 1) as f64 + ((level - s[j - 1]) / (s[j] - s[j - 1])) as f64;
    assert_eq!(e.drop.to_bits(), want.to_bits(), "{e:?} {want}");
}

/// Beats every 0.125 s for 4 s, odd ones `be_ms` late, as a window's
/// timing reads them.
fn beats_late(be_ms: f64) -> Vec<Beat> {
    (0..32i64)
        .map(|k| Beat {
            index: k,
            time: 0.1 + 0.125 * k as f64 + if k % 2 == 1 { be_ms / 1000.0 } else { 0.0 },
            quality: 1.0,
        })
        .collect()
}

/// The unlock-to-drop time, ms, that reads `deg` at `lift` on a balance
/// of period `osc`.
fn ms_at(deg: f64, lift: f64, osc: f64) -> f64 {
    osc / std::f64::consts::PI * (lift / (2.0 * deg)).asin() * 1000.0
}

/// A side whose drop was not apart still gives the window its unlock beat
/// error, exactly as the same edges kept would: beside a side culled over
/// range at the first read, at a new lift that culls or keeps the other
/// side, and after the screen (#2641; Norm 71 kept the edges for this).
#[test]
fn a_side_not_apart_still_counts_for_the_unlock_beat_error() {
    let osc = 0.25;
    let cfg = AmplitudeConfig::default();
    let beats = beats_late(0.4);
    let be = crate::timing::beat_error_ms(&beats);
    assert!(be.is_some());
    let side = |unlock_ms: f64, not_apart: bool| {
        Some(SideEdges {
            sound_1: 0.3,
            edges: Some((unlock_ms / 1000.0, -0.0002, not_apart)),
        })
    };
    // Tick 6 ms before its drop, not apart; Tock 420° at 52°: culled.
    let tock = -0.2 - ms_at(420.0, 52.0, osc);
    let first = |apart: bool| {
        window_of(
            &beats,
            (0.0, 4.0),
            &[side(-6.2, apart), side(tock, false)],
            osc,
            &cfg,
        )
    };
    let w = first(true);
    assert_eq!(w.even_deg, None);
    assert!(w.culled()[1].is_some());
    let want = unlock_beat_error_ms(be, Some(-6.2), Some(tock)).unwrap();
    assert_eq!(w.beat_error_unlock_ms, Some(want));
    assert_eq!(first(false).beat_error_unlock_ms, Some(want), "as kept");
    // At 40° the Tock comes in range: the not-apart Tick's unlock still
    // decides the figure with it.
    let mut x = w.clone();
    at_lift(&mut x, osc, 52.0, 40.0, Escapement::SwissLever);
    assert!(x.odd_deg.is_some());
    assert_eq!(x.beat_error_unlock_ms, Some(want));
    // A Tock kept at 52° and culled at 70°: the window is still heard.
    let kept_tock = -0.2 - ms_at(345.0, 52.0, osc);
    let w2 = window_of(
        &beats,
        (0.0, 4.0),
        &[side(-6.2, true), side(kept_tock, false)],
        osc,
        &cfg,
    );
    assert!(w2.odd_deg.is_some());
    let want2 = unlock_beat_error_ms(be, Some(-6.2), Some(kept_tock)).unwrap();
    let mut y = w2.clone();
    at_lift(&mut y, osc, 52.0, 70.0, Escapement::SwissLever);
    assert_eq!(y.odd_deg, None);
    assert!(y.culled()[1].is_some());
    assert_eq!(y.beat_error_unlock_ms, Some(want2));
    // The screen over a run of such windows keeps it too.
    let mut run: Vec<AmplitudeWindow> = (0..20)
        .map(|i| {
            let mut w = w.clone();
            w.start_s = 2.0 * i as f64;
            w.end_s = w.start_s + 2.0;
            w.beat_error_unlock_ms = None;
            w
        })
        .collect();
    screen_unlock_beat_error(&mut run, Escapement::SwissLever);
    assert!(run.iter().all(|w| w.beat_error_unlock_ms == Some(want)));
}

/// A side read from the long template's earlier sound keeps that read's
/// not-apart flag (#2641): its unlock 25 ms before the drop, past the short
/// template, a louder sound just before the drop; and the same read with
/// the drop alone is not flagged.
#[test]
fn a_side_read_from_its_earlier_sound_keeps_its_drop_not_apart() {
    let fs = 48_000.0;
    let n = (5.0 * fs) as usize;
    let times: Vec<f64> = (0..36).map(|k| 0.2 + 0.125 * k as f64).collect();
    let env = |louder: f64| -> Vec<f32> {
        let mut env = vec![0.01f32; n];
        for &t in &times {
            let at = (t * fs) as isize;
            for d in -(0.03 * fs) as isize..(0.008 * fs) as isize {
                let ms = d as f64 / fs * 1000.0;
                let unlock = 0.3 * (-((ms + 25.0) / 0.15).powi(2)).exp();
                let middle = 0.25 * (-((ms + 10.0) / 0.15).powi(2)).exp();
                let rise = if (-0.6..=0.0).contains(&ms) {
                    1.0 + ms / 0.6
                } else if ms > 0.0 {
                    (-ms / 0.4).exp()
                } else {
                    0.0
                };
                let before = louder * (-((ms + 0.65) / 0.25).powi(2)).exp();
                env[(at + d) as usize] += (unlock + middle + rise + before) as f32;
            }
        }
        env
    };
    let cfg = AmplitudeConfig::default();
    let long_pre_s = 0.033;
    let read = |louder: f64| side_edges(&env(louder), fs, &times, None, long_pre_s, &cfg).unwrap();
    let (u, _, apart) = read(1.6).edges.unwrap();
    assert!(
        (u + 0.025).abs() < 0.0005,
        "read from the earlier sound: {u}"
    );
    assert!(apart);
    let (u, _, apart) = read(0.0).edges.unwrap();
    assert!((u + 0.025).abs() < 0.0005, "{u}");
    assert!(!apart);
}

/// A window side whose drop was not apart gives no amplitude and is not
/// culled; its edges are kept for the unlock beat error, it stays so at
/// any lift, and a lever window with that side is not "unheard" (#2641).
#[test]
fn a_side_not_apart_keeps_its_edges_but_no_amplitude() {
    let side = |not_apart: bool| SideEdges {
        sound_1: 0.3,
        edges: Some((-0.0062, -0.0002, not_apart)),
    };
    let beats: Vec<Beat> = Vec::new();
    let cfg = AmplitudeConfig::default();
    let osc = 0.25;
    let w = window_of(
        &beats,
        (0.0, 2.0),
        &[Some(side(true)), Some(side(false))],
        osc,
        &cfg,
    );
    assert_eq!(w.even_deg, None);
    assert!(w.odd_deg.is_some());
    assert_eq!(w.culled(), [None, None]);
    assert_eq!(w.not_apart()[0], Some([-6.2, -0.2]));
    assert!(w.heard(0));
    assert_eq!(edges_found(&w)[0], Some([-6.2, -0.2]));
    for lift in [40.0, 52.0, 70.0] {
        let mut x = w.clone();
        at_lift(&mut x, osc, 52.0, lift, Escapement::SwissLever);
        assert_eq!(x.even_deg, None, "{lift}");
        assert_eq!(x.not_apart(), w.not_apart(), "{lift}");
    }
    let mut x = w.clone();
    x.swap_sides();
    assert_eq!(x.not_apart(), [None, Some([-6.2, -0.2])]);
    x.withhold_side(1);
    assert_eq!(x.not_apart(), [None, None]);
}

/// A side whose drop was not apart counts as read when two templates are
/// weighed ([`reads_fewer_sides`]): that is the watch's sound, not the
/// template reading it worse, so withholding its amplitude must not flip
/// which template a take keeps (#2641; the Omega 8500's 16 h take).
#[test]
fn a_side_not_apart_counts_as_read_when_templates_are_weighed() {
    let old: Vec<AmplitudeWindow> = (0..60).map(|i| win(i, 9.0, 6.0, 280.0)).collect();
    let mut new = old.clone();
    for w in new.iter_mut().take(40) {
        w.even_deg = None;
        w.set_not_apart([Some([-9.0, 0.0]), None]);
    }
    assert!(!reads_fewer_sides(&old, &new));
    for w in new.iter_mut().take(40) {
        w.set_not_apart([None, None]);
    }
    assert!(reads_fewer_sides(&old, &new));
}

/// Which sides of `wins`, from the window `first` on, [`reject_side_outliers_from`]
/// leaves out, worked out from its rule for each window by itself: a side
/// over 5 robust SDs (0.5° at least) from the median of its others within
/// 30 s, of which there are 5 or more, while the other side is within a
/// quarter as far of its own.
fn lone_one_by_one(wins: &[AmplitudeWindow], first: usize) -> Vec<[bool; 2]> {
    let mid = |w: &AmplitudeWindow| (w.start_s + w.end_s) / 2.0;
    let off = |i: usize, k: usize| -> Option<(f64, f64)> {
        let deg = |w: &AmplitudeWindow| [w.even_deg, w.odd_deg][k];
        let v = deg(&wins[i])?;
        let near: Vec<f64> = (wins.iter().enumerate())
            .filter(|(j, w)| *j != i && (mid(w) - mid(&wins[i])).abs() <= OUTLIER_SPAN_S / 2.0)
            .filter_map(|(_, w)| deg(w))
            .collect();
        let m = crate::dsp::median(&mut near.clone());
        let sd = crate::dsp::robust_sd_about(&near, m).max(0.5);
        (near.len() >= 5).then(|| ((v - m).abs(), (v - m).abs() / sd))
    };
    let lone = |a: Option<(f64, f64)>, b: Option<(f64, f64)>| matches!((a, b), (Some(a), Some(b)) if a.1 > 5.0 && b.0 < 0.25 * a.0);
    (first..wins.len())
        .map(|i| [lone(off(i, 0), off(i, 1)), lone(off(i, 1), off(i, 0))])
        .collect()
}

/// The amplitudes around a window are kept in order from one window to the
/// next (#4308): the sides left out are those each window judged by itself
/// leaves out, with sides missing, equal amplitudes, hours not heard and
/// too few neighbours, over the whole run and from a time on.
#[test]
fn lone_sides_are_those_each_window_judged_by_itself_leaves_out() {
    let mut r = 88_172_645_463_325_252u64;
    let mut any = |n: u64| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        r % n
    };
    let mut at = 0;
    let wins: Vec<AmplitudeWindow> = (0..3000)
        .map(|_| {
            // Mostly the next window; now and then some missed, or an hour.
            at += match any(60) {
                0 => 1800,
                1..=3 => 2 + any(16) as usize,
                _ => 1,
            };
            let mut w = win(at, 9.0, 9.0, 270.0);
            for deg in [&mut w.even_deg, &mut w.odd_deg] {
                let wrong = [0.0, 3.0, 8.0, -40.0][any(4) as usize];
                let noise = any(9) as f64 * 0.25;
                let wrong = if any(12) == 0 { wrong } else { 0.0 };
                *deg = (any(15) != 0).then_some(270.0 + noise + wrong);
            }
            w
        })
        .collect();
    let mid = |w: &AmplitudeWindow| (w.start_s + w.end_s) / 2.0;
    for first in [0, 1, 1234, 2999] {
        let mut got = wins.clone();
        let from_s = mid(&wins[first]);
        let n = reject_side_outliers_from(&mut got, OUTLIER_SPAN_S, from_s);
        let want = lone_one_by_one(&wins, first);
        assert_eq!(n, want.iter().flatten().filter(|&&out| out).count());
        assert!(first > 1234 || n > 100, "{n} left out from {first}");
        let sides = |w: &AmplitudeWindow| (w.even_deg, w.odd_deg, w.outliers());
        assert!((0..first).all(|i| sides(&got[i]) == sides(&wins[i])));
        for (i, out) in want.iter().enumerate() {
            let (g, w) = (&got[first + i], &wins[first + i]);
            let kept = [w.even_deg, w.odd_deg];
            let left = [0, 1].map(|k| kept[k].filter(|_| out[k]));
            assert_eq!(g.outliers(), left, "window {}", first + i);
            let on = [0, 1].map(|k| kept[k].filter(|_| !out[k]));
            assert_eq!([g.even_deg, g.odd_deg], on, "window {}", first + i);
        }
    }
}
