//! The drawn stand matches the owner's model and core's angles: at rest
//! (core's 6 Down) the silver tube stands upright with the cradle level below
//! and the dial toward you, 12 at the top; dial up and down face up and
//! down; the heights are the model's; the rotation-to-tilt lead stays on
//! its ports at every stop and draws the same however the stand got
//! there; and drawing makes an image of the size asked.

use super::*;
use timegrapher_core::stand::setup::rest_pose;
use timegrapher_core::stand::setup::StandLimits;

fn rest() -> Pose {
    let p = rest_pose();
    Pose {
        rotation_deg: p.rotation_deg,
        tilt_deg: p.tilt_deg,
    }
}

/// The watch's dial centre and a point 1 mm out from it, written with Y
/// toward the user at 3 Down (level 2), as `level2` builds them.
fn dial() -> (V3, V3) {
    use dims::*;
    let fy = TUBE_Y + FLAT + 11.6;
    let wz = h() + CRADLE_TOP - 3.0 - 2.0 - 20.0;
    ([CRADLE_X, fy, wz], [CRADLE_X, fy + 1.0, wz])
}

/// Where `p` (written with Y toward the user) lies at `pose`, level 2.
fn at(pose: Pose, p: V3) -> V3 {
    pose.place(flip(p), 2)
}

/// The dial's facing at `pose`: a unit vector.
fn facing(pose: Pose) -> V3 {
    let (c, out) = dial();
    unit(sub(at(pose, out), at(pose, c)))
}

fn near(a: V3, b: V3) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
}

#[test]
fn the_rotation_axis_is_where_the_owner_measured_it() {
    // 110.13 measured with the 54 riser; 154.7 measured with the spacer.
    assert!((dims::h() - 154.7).abs() < 0.01, "{}", dims::h());
}

#[test]
fn at_rest_the_dial_faces_you_with_12_at_the_top() {
    let p = rest();
    assert!(near(facing(p), [0.0, -1.0, 0.0]), "{:?}", facing(p));
    // The 12 mark is toward +X at 3 Down (where `watch` draws it).
    let (c, _) = dial();
    let twelve = [c[0] + 14.0, c[1], c[2]];
    let up = unit(sub(at(p, twelve), at(p, c)));
    assert!(near(up, [0.0, 0.0, 1.0]), "{up:?}");
}

#[test]
fn at_rest_the_silver_tube_stands_upright_over_a_level_cradle() {
    let p = rest();
    let h = dims::h();
    // The tube's axis from the cradle end (x −45) to the cap's tip (x 33).
    let (a, b) = (
        at(p, [-45.0, dims::TUBE_Y, h]),
        at(p, [33.0, dims::TUBE_Y, h]),
    );
    let along = unit(sub(b, a));
    assert!(near(along, [0.0, 0.0, 1.0]), "tube {along:?}");
    // The cradle's axis lies level, below the servos.
    let (c0, c1) = (
        at(p, [dims::CRADLE_X, dims::TUBE_Y, h - 46.0]),
        at(p, [dims::CRADLE_X, dims::TUBE_Y, h + 52.0]),
    );
    assert!((c0[2] - c1[2]).abs() < 1e-9 && c0[2] < h, "{c0:?} {c1:?}");
}

#[test]
fn dial_up_and_dial_down_face_up_and_down() {
    // Norm 166 on #3030: DU = rotation +90°, tilt +90°; DD tilt −90°.
    let du = Pose {
        rotation_deg: 90.0,
        tilt_deg: 90.0,
    };
    let dd = Pose {
        rotation_deg: 90.0,
        tilt_deg: -90.0,
    };
    assert!(near(facing(du), [0.0, 0.0, 1.0]), "{:?}", facing(du));
    assert!(near(facing(dd), [0.0, 0.0, -1.0]), "{:?}", facing(dd));
    // The 9 Down way, with the tilt's sign reversed (Norm 172).
    let du_9d = Pose {
        rotation_deg: -90.0,
        tilt_deg: -90.0,
    };
    let dd_9d = Pose {
        rotation_deg: -90.0,
        tilt_deg: 90.0,
    };
    assert!(near(facing(du_9d), [0.0, 0.0, 1.0]), "{:?}", facing(du_9d));
    assert!(near(facing(dd_9d), [0.0, 0.0, -1.0]), "{:?}", facing(dd_9d));
}

#[test]
fn the_lowest_moving_part_at_rest_is_the_cradle_67_mm_up() {
    let m = Model::reference();
    let low = (m.levels[1..].iter())
        .flatten()
        .flat_map(|t| t.p.map(|v| rest().place(v, 2)[2]))
        .fold(f64::INFINITY, f64::min);
    // Level 1 parts are placed as level 2 here, which at tilt 0 is the
    // same.
    assert!((low - 67.0).abs() < 1.0, "{low}");
}

/// A rotation every 22.5° from rest, twice as fine as the poise stops
/// (inside the reference stand's rotation limits), and both limits, at
/// tilt 0 and at dial up and down.
fn stop_poses() -> Vec<Pose> {
    let [lo, hi] = StandLimits::REFERENCE.rotation;
    let mut rotations: Vec<f64> = (0..16)
        .map(|k| {
            let r = rest().rotation_deg + 22.5 * f64::from(k);
            if r > hi {
                r - 360.0
            } else {
                r
            }
        })
        .collect();
    rotations.extend([lo, hi]);
    for &r in &rotations {
        assert!((lo..=hi).contains(&r), "{r} outside the limits");
    }
    (rotations.iter())
        .flat_map(|&r| {
            [0.0, 90.0, -90.0].map(|t| Pose {
                rotation_deg: r,
                tilt_deg: t,
            })
        })
        .collect()
}

#[test]
fn the_lead_ends_at_its_ports_at_every_stop_and_at_the_limits() {
    for p in stop_poses() {
        let path = lead_path(p);
        let [(a, na), (b, nb)] = lead_ports(p);
        assert!(near(path[0], a), "{p:?}: {:?} not at {a:?}", path[0]);
        assert!(near(path[path.len() - 1], b), "{p:?}: not at the tilt port");
        // It leaves each port along the port's way out.
        let first = unit(sub(path[1], path[0]));
        let last = unit(sub(path[path.len() - 2], path[path.len() - 1]));
        assert!(dot(first, na) > 0.99, "{p:?}: {first:?}");
        assert!(dot(last, nb) > 0.99, "{p:?}: {last:?}");
        // The tilt servo's port turns with the rotation, so it is where
        // the rotation puts its point (level 1).
        let port = p.place(flip([16.0, 45.5, dims::h()]), 1);
        assert!(near(b, port), "{p:?}");
    }
}

/// Whether the segment `a`–`b` crosses the triangle `t` (Möller–Trumbore),
/// its ends excluded.
fn crosses(a: V3, b: V3, t: [V3; 3]) -> bool {
    let d = sub(b, a);
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return false;
    }
    let s = sub(a, t[0]);
    let u = dot(s, p) / det;
    let q = cross(s, e1);
    let v = dot(d, q) / det;
    let f = dot(e2, q) / det;
    (0.0..=1.0).contains(&u) && v >= 0.0 && u + v <= 1.0 && f > 1e-9 && f < 1.0 - 1e-9
}

/// The lead's centre line, past the piece that leaves each port (its
/// ends lie on the parts' faces), crosses no face of any part: at 6 down,
/// the pose the person checks, at every 22.5° pose and at both limits,
/// dial up and down included (Hugh 188).
#[test]
fn the_lead_keeps_out_of_every_part_at_6_down_and_every_stop() {
    let m = Model::reference();
    let mut poses = vec![rest()];
    poses.extend(stop_poses());
    let mut hit = Vec::new();
    for p in poses {
        let tris = m.posed(p);
        let path = lead_path(p);
        let inner = &path[1..path.len() - 1];
        let n = inner
            .windows(2)
            .map(|w| tris.iter().filter(|t| crosses(w[0], w[1], t.p)).count())
            .sum::<usize>();
        if n > 0 {
            hit.push((p.rotation_deg, p.tilt_deg, n));
        }
    }
    assert!(
        hit.is_empty(),
        "faces crossed (rotation, tilt, faces): {hit:?}"
    );
}

/// The lead runs in steps of 2 mm or less, and along its wrap round the
/// rotation axis, beside the parts that turn, it keeps the wrap's distance
/// from the axis: it goes round the axis, never across it (code review
/// on #3205; the wrap a cylinder, not a plane, since #3223).
#[test]
fn the_lead_goes_round_the_axis_in_short_steps() {
    let h = dims::h();
    let mut poses = vec![rest()];
    poses.extend(stop_poses());
    for p in poses {
        let path = lead_path(p);
        for w in path.windows(2) {
            let d = sub(w[1], w[0]);
            assert!(dot(d, d).sqrt() <= 2.0 + 1e-9, "{p:?}: a step of {d:?}");
        }
        // The wrap: 18.5 to 30 mm toward the user (world −Y).
        let on_arc: Vec<f64> = (path.iter())
            .filter(|q| (-30.0..=-18.5).contains(&q[1]))
            .map(|q| q[0].hypot(q[2] - h))
            .collect();
        assert!(on_arc.len() > 2, "{p:?}: no wrap");
        for r in on_arc {
            assert!(r > 28.0 - 1e-6, "{p:?}: {r} mm from the axis");
        }
    }
}

#[test]
fn the_same_pose_draws_the_same_image_whatever_came_before() {
    let m = Model::reference();
    let ground = Ground {
        bg: Color32::from_rgb(1, 2, 3),
        desk: Color32::from_rgb(4, 5, 6),
    };
    let image = |p: Pose| {
        let tris = scene(&m, p);
        draw(&tris, &points(&tris), FRONT_RIGHT, [96, 72], ground)
    };
    let target = Pose {
        rotation_deg: 112.5,
        tilt_deg: 0.0,
    };
    let first = image(target);
    // Reached the long way round, through both limits and dial down.
    for p in stop_poses().into_iter().rev() {
        image(p);
    }
    assert_eq!(image(target), first);
    assert_eq!(lead_path(target), lead_path(target));
    // And the lead is in the scene drawn, in its own colour.
    let lead_tris = scene(&m, target).len() - m.posed(target).len();
    assert_eq!(lead_tris, lead(target).len());
    assert!(lead_tris > 0 && lead(target).iter().all(|t| t.ink == ink::LEAD));
}

#[test]
fn a_drawing_is_the_size_asked_with_the_stand_in_it() {
    let m = Model::reference();
    let ground = Ground {
        bg: Color32::from_rgb(1, 2, 3),
        desk: Color32::from_rgb(4, 5, 6),
    };
    let tris = m.posed(rest());
    let image = draw(&tris, &points(&tris), FRONT_RIGHT, [160, 120], ground);
    assert_eq!(image.size, [160, 120]);
    let stand = (image.pixels.iter())
        .filter(|p| **p != ground.bg && **p != ground.desk)
        .count();
    // Parts and their shadow cover a good part of the picture, not all.
    assert!(stand > 160 * 120 / 20 && stand < 160 * 120, "{stand}");
}

/// Every point of the parts drawn in `ink`, placed at rest.
fn inked(ink: ink::Rgb) -> Vec<V3> {
    let m = Model::reference();
    (m.levels[2].iter())
        .filter(|t| t.ink == ink)
        .flat_map(|t| t.p.map(|v| rest().place(v, 2)))
        .collect()
}

#[test]
fn at_rest_the_crown_is_on_your_right_with_the_clamp_on_its_end() {
    // The owner, 11 Dec: the crown should show which way the watch faces.
    let (c, _) = dial();
    let centre = at(rest(), c);
    let crown = inked(ink::CROWN);
    assert!(!crown.is_empty(), "no crown drawn");
    let reach = crown.iter().map(|p| p[0]).fold(f64::MIN, f64::max) - centre[0];
    assert!(
        (reach - (20.0 + CROWN_OUT)).abs() < 1e-6,
        "crown reaches {reach}"
    );
    for p in &crown {
        assert!(p[0] - centre[0] > 20.0, "crown not on the right: {p:?}");
        assert!(
            (p[2] - centre[2]).abs() < 3.7,
            "crown not level with the dial: {p:?}"
        );
    }
    let clamp = inked(ink::CLAMP);
    let near_edge = clamp.iter().map(|p| p[0]).fold(f64::MAX, f64::min) - centre[0];
    assert!(
        (near_edge - reach).abs() < 1e-6,
        "clamp at {near_edge}, crown to {reach}"
    );
}

#[test]
fn with_the_manual_joints_set_the_i_mark_is_whole_and_faces_you() {
    // The owner, 11 Dec: the I is whole when the tube's joint is set, and
    // the cradle sits on the pad.
    use dims::*;
    let h = h();
    let a0 = at(rest(), [SEAM, TUBE_Y, h]);
    let along = unit(sub(at(rest(), [SEAM + 1.0, TUBE_Y, h]), a0));
    let toward = facing(rest());
    let off = |p: V3| {
        let d = sub(p, a0);
        let s = dot(d, along);
        let r = sub(d, along.map(|c| c * s));
        (s, dot(r, r).sqrt(), dot(d, toward))
    };
    let i: Vec<_> = inked(ink::MARK)
        .into_iter()
        .map(off)
        .filter(|&(_, r, _)| r > 12.4)
        .collect();
    assert!(!i.is_empty(), "no I mark drawn");
    for &(_, _, f) in &i {
        assert!(f > 11.0, "I mark not toward you: {f}");
    }
    let lo = i.iter().map(|q| q.0).fold(f64::MAX, f64::min);
    let hi = i.iter().map(|q| q.0).fold(f64::MIN, f64::max);
    assert!(
        lo < -5.9 && hi > 5.9,
        "I mark not across the seam: {lo}..{hi}"
    );
    // The stem alone (within 1 mm of the line round the tube that faces
    // you, so not the serifs) crosses the seam both ways.
    let across = unit(sub(at(rest(), [SEAM, TUBE_Y, h + 1.0]), a0));
    let stem: Vec<f64> = inked(ink::MARK)
        .into_iter()
        .filter(|&p| off(p).1 > 12.4 && dot(sub(p, a0), across).abs() < 1.0 + 1e-9)
        .map(|p| off(p).0)
        .collect();
    let s_lo = stem.iter().copied().fold(f64::MAX, f64::min);
    let s_hi = stem.iter().copied().fold(f64::MIN, f64::max);
    assert!(
        s_lo < -4.0 && s_hi > 4.0,
        "I's stem not whole across the seam: {s_lo}..{s_hi}"
    );
    let pad = inked(ink::PAD);
    assert!(!pad.is_empty(), "no pad drawn");
    for p in pad {
        let (_, _, f) = off(p);
        assert!(f > PAD_FLAT - 1e-9, "pad not on the flat toward you: {f}");
    }
    // The pad sits on the tube's flat: no tube under the pad's footprint
    // stands toward you past the flat.
    for p in inked(ink::ALUMINIUM) {
        let (s, _, f) = off(p);
        let x = SEAM + s;
        let z = dot(sub(p, a0), across);
        if (-62.0..=-46.0).contains(&x) && z.abs() <= 8.0 {
            assert!(
                f < PAD_FLAT + 1e-9,
                "tube stands past its flat under the pad: {f}"
            );
        }
    }
    // The cradle rests on the pad: within the cutout, on the tube's side,
    // no cradle lies toward you closer than the pad's face, and some lies
    // right on it (the cutout's edge).
    let c0 = at(rest(), [CRADLE_X, TUBE_Y, h]);
    // Triangle centres, as the pieces beside the cutout have corners only
    // at its two sides.
    let m = Model::reference();
    let rest_on: Vec<f64> = (m.levels[2].iter())
        .filter(|t| t.ink == ink::CRADLE)
        .map(|t| {
            let q = t.p.map(|v| rest().place(v, 2));
            [0, 1, 2].map(|k| (q[0][k] + q[1][k] + q[2][k]) / 3.0)
        })
        .filter(|&p| {
            let d = sub(p, c0);
            dot(d, across).abs() < SLOT_W / 2.0 - 1e-6 && dot(d, along) > -12.0 + 1e-6
        })
        .map(|p| dot(sub(p, c0), toward))
        .collect();
    assert!(!rest_on.is_empty(), "no cradle beside the cutout");
    let low = rest_on.iter().copied().fold(f64::MAX, f64::min);
    assert!(
        low > PAD_FLAT + PAD_T - 1e-6,
        "cradle sunk below the pad's face: {low}"
    );
    assert!(
        low < PAD_FLAT + PAD_T + 1e-6,
        "cradle's edge not on the pad: {low}"
    );
}

#[test]
fn at_rest_the_numerals_read_12_3_6_9_the_right_way_round() {
    // The owner, 11 Dec: numbers on the dial show which way it faces.
    // Numerals sit farther from the centre than the hands reach.
    let (c, _) = dial();
    let centre = at(rest(), c);
    let ink: Vec<V3> = inked(ink::HAND)
        .into_iter()
        .map(|p| sub(p, centre))
        .filter(|d| (d[0] * d[0] + d[2] * d[2]).sqrt() > 9.5)
        .collect();
    let group = |keep: &dyn Fn(&V3) -> bool| -> Vec<V3> {
        ink.iter().copied().filter(|d| keep(d)).collect()
    };
    let span = |g: &[V3], k: usize| {
        let lo = g.iter().map(|d| d[k]).fold(f64::MAX, f64::min);
        let hi = g.iter().map(|d| d[k]).fold(f64::MIN, f64::max);
        (lo, hi)
    };
    let lowest_x = |g: &[V3]| {
        let (z0, _) = span(g, 2);
        let row: Vec<f64> = g.iter().filter(|d| d[2] < z0 + 0.5).map(|d| d[0]).collect();
        row.iter().sum::<f64>() / row.len() as f64
    };
    // 12 at the top: two glyphs, the 2's base on the right, lowest.
    let top = group(&|d| d[2] > 8.0);
    assert!(!top.is_empty(), "nothing at 12");
    let (x0, x1) = span(&top, 0);
    assert!(x1 - x0 > 5.0, "one glyph at 12, not two: {x0}..{x1}");
    let mid = (x0 + x1) / 2.0;
    assert!(lowest_x(&top) > mid, "12 reads backwards or upside down");
    // 3 on the right: its bottom curve's low point is central.
    let right = group(&|d| d[0] > 8.0);
    let (r0, r1) = span(&right, 0);
    assert!(
        (lowest_x(&right) - (r0 + r1) / 2.0).abs() < 0.5,
        "not a 3 on the right"
    );
    // 9 on the left: its tail ends low on the left.
    let left = group(&|d| d[0] < -8.0);
    let (l0, l1) = span(&left, 0);
    assert!(
        lowest_x(&left) < (l0 + l1) / 2.0 - 0.6,
        "not a 9 on the left"
    );
    // 6 at the bottom: one glyph.
    let bottom = group(&|d| d[2] < -8.0);
    let (b0, b1) = span(&bottom, 0);
    assert!(b1 - b0 < 4.0, "not one glyph at 6: {b0}..{b1}");
}

/// A drag turns the stand with the hand (#3216): dragged right, the side
/// nearest the eye goes right on the screen and the far side left; dragged
/// down, the eye rises over the top.
#[test]
fn the_stand_turns_with_the_hand_when_dragged() {
    let size = [400, 300];
    let target = [-15.0, -45.0, dims::h() - 60.0];
    let behind = View {
        yaw_deg: 140.0,
        pitch_deg: 25.0,
    };
    for view in [FRONT_RIGHT, behind] {
        let eye = Camera::new(view, size).eye;
        let toward = unit([eye[0] - target[0], eye[1] - target[1], 0.0]);
        let at = |k: f64| [0, 1, 2].map(|j| target[j] + k * toward[j]);
        let x = |v: View, p: V3| Camera::new(v, size).project(p).unwrap()[0];
        let turned = dragged(view, Vec2::new(10.0, 0.0));
        assert!(
            x(turned, at(60.0)) > x(view, at(60.0)),
            "{view:?}: near side"
        );
        assert!(
            x(turned, at(-60.0)) < x(view, at(-60.0)),
            "{view:?}: far side"
        );
        let lower = dragged(view, Vec2::new(0.0, 10.0));
        assert!(Camera::new(lower, size).eye[2] > eye[2], "{view:?}");
    }
}

/// The stand fills the drawing (Hugh 189 on #3223): at 6 down from the
/// home view its parts span at least 75% of the drawing's smaller side,
/// in the big window's drawing and at the least size, and stay inside it.
#[test]
fn the_stand_fills_the_drawing_at_any_size() {
    let m = Model::reference();
    let desk = Color32::from_rgb(200, 201, 202);
    let ground = Ground { bg: desk, desk };
    let shadow = scale(desk, 0.55);
    for size in [[1530, 1080], [460, 160]] {
        let tris = scene(&m, rest());
        let image = draw(&tris, &points(&tris), FRONT_RIGHT, size, ground);
        let (mut lo, mut hi) = ([usize::MAX; 2], [0; 2]);
        for (k, p) in image.pixels.iter().enumerate() {
            if *p != desk && *p != shadow {
                let xy = [k % size[0], k / size[0]];
                for i in 0..2 {
                    lo[i] = lo[i].min(xy[i]);
                    hi[i] = hi[i].max(xy[i]);
                }
            }
        }
        let small = usize::from(size[1] < size[0]);
        let span = (hi[small] + 1 - lo[small]) as f64 / size[small] as f64;
        assert!(span >= 0.75, "{size:?}: the stand spans {span:.2}");
        assert!(lo[0] > 0 && lo[1] > 0, "{size:?}: cut at the edge {lo:?}");
        // Centred: the margins either side, and above and below, alike
        // (Vernon 322 on #3223).
        let (left, right) = (lo[0] as f64, (size[0] - 1 - hi[0]) as f64);
        let (top, bottom) = (lo[1] as f64, (size[1] - 1 - hi[1]) as f64);
        assert!(
            (left - right).abs() <= 3.0,
            "{size:?}: {left} left, {right} right"
        );
        assert!(
            (top - bottom).abs() <= 3.0,
            "{size:?}: {top} above, {bottom} below"
        );
        assert!(
            hi[0] + 1 < size[0] && hi[1] + 1 < size[1],
            "{size:?}: {hi:?}"
        );
    }
}

/// The lead bends as a lead does, with no corner anywhere along it, even
/// where it goes onto the arc round the axis and off it (Walter 227 on
/// #3223): no two steps of it turn more than 30° from each other.
#[test]
fn the_lead_has_no_sharp_corner() {
    let mut poses = vec![rest()];
    poses.extend(stop_poses());
    for p in poses {
        let path = lead_path(p);
        let steps: Vec<V3> = (path.windows(2))
            .map(|w| sub(w[1], w[0]))
            .filter(|d| dot(*d, *d) > 1e-12)
            .map(unit)
            .collect();
        for (i, w) in steps.windows(2).enumerate() {
            let turn = dot(w[0], w[1]).clamp(-1.0, 1.0).acos().to_degrees();
            assert!(turn <= 30.0, "{p:?}: turns {turn:.0}° at step {i}");
        }
    }
}

/// At 6 down the lead is one arch over the top, as on the owner's stand:
/// across the run (world X) it moves one way only, never stepping back
/// (Hugh 191 on #3223).
#[test]
fn at_rest_the_lead_runs_over_the_top_without_a_sideways_step() {
    let path = lead_path(rest());
    for w in path.windows(2) {
        assert!(w[1][0] >= w[0][0] - 1e-9, "steps back at {:?}", w[1]);
    }
}

/// A lead can't pass through itself: no two points of it more than 3
/// diameters apart along it come within 2 diameters of each other, at
/// every stop, both limits, tilt 0 and ±90, Try It's poses and Which
/// Motor's pictures (Hugh 191 on #3223).
#[test]
fn the_lead_never_folds_back() {
    use timegrapher_core::stand::setup::{try_poses, Saw};
    let d = 2.0 * LEAD_R;
    let mut poses = vec![rest()];
    poses.extend(stop_poses());
    let pictures = Saw::ALL.map(Saw::pose);
    for c in try_poses().into_iter().chain(pictures) {
        poses.push(Pose {
            rotation_deg: c.rotation_deg,
            tilt_deg: c.tilt_deg,
        });
    }
    for p in poses {
        let path = lead_path(p);
        let mut along = vec![0.0];
        for w in path.windows(2) {
            let s = sub(w[1], w[0]);
            along.push(along[along.len() - 1] + dot(s, s).sqrt());
        }
        for i in 0..path.len() {
            for j in i + 1..path.len() {
                if along[j] - along[i] > 3.0 * d {
                    let s = sub(path[j], path[i]);
                    let gap = dot(s, s).sqrt();
                    assert!(gap >= 2.0 * d, "{p:?}: folds back, {gap:.1} mm at {i}, {j}");
                }
            }
        }
    }
}

/// Every picture is framed once on the stand's whole reach (the owner's
/// note, Hugh 205's ruling on #3309): at one view and size the base, at
/// the bottom of the picture, stays still pixel for pixel at 6 down, at
/// each rotation and tilt limit and their corners, at Try It's 4:30 down
/// tilted and at each Which Motor pose. Only the moving parts' shadow on
/// the desk may change there (the shadow stays, owner 17 Dec). And no
/// pose runs off the picture: none of its edge pixels holds a part.
#[test]
fn the_base_stays_on_the_same_pixels_at_every_pose() {
    use timegrapher_core::stand::setup::{try_poses, Saw};
    let m = Model::reference();
    let reach = reach(&m);
    let desk = Color32::from_rgb(200, 201, 202);
    let ground = Ground { bg: desk, desk };
    let shadow = scale(desk, 0.55);
    let [w, h] = [480, 360];
    // The parts drawn in the bottom 70 rows, the desk and shadow left out.
    let base = |name: &str, pose: Pose| -> Vec<Option<Color32>> {
        let ask = Ask {
            pose,
            still: false,
            view: FRONT_RIGHT,
            size: [w, h],
            ground,
        };
        let parts: Vec<Option<Color32>> = (image(&m, &reach, ask).pixels.iter())
            .map(|p| (*p != desk && *p != shadow).then_some(*p))
            .collect();
        let edge = |i: usize| i < w || i >= w * (h - 1) || i.is_multiple_of(w) || i % w == w - 1;
        let off = (parts.iter().enumerate()).any(|(i, p)| p.is_some() && edge(i));
        assert!(!off, "{name}, {pose:?}: the stand runs off the picture");
        parts[w * (h - 70)..].to_vec()
    };
    let at = |rotation_deg: f64, tilt_deg: f64| Pose {
        rotation_deg,
        tilt_deg,
    };
    let core = |p: timegrapher_core::stand::setup::Pose| at(p.rotation_deg, p.tilt_deg);
    let ([r0, r1], [t0, t1]) = (StandLimits::REFERENCE.rotation, StandLimits::REFERENCE.tilt);
    let mut poses = vec![
        ("a rotation limit", at(r0, 0.0)),
        ("the other rotation limit", at(r1, 0.0)),
        ("a tilt limit", at(0.0, t0)),
        ("the other tilt limit", at(0.0, t1)),
        ("a corner", at(r0, t0)),
        ("another corner", at(r1, t1)),
        ("4:30 down tilted", core(try_poses()[1])),
    ];
    poses.extend(Saw::ALL.map(|saw| ("a Which Motor pose", core(saw.pose()))));
    let still = base("6 down", rest());
    let parts = still.iter().flatten().count();
    assert!(parts > 400, "only {parts} pixels of base");
    for (name, p) in poses {
        assert!(base(name, p) == still, "the base moved at {name}, {p:?}");
    }
}

/// Every corner of `tris`, to frame a picture on them.
fn points(tris: &[Tri]) -> Vec<V3> {
    tris.iter().flat_map(|t| t.p).collect()
}

/// The reach frame holds the stand at every pose within the limits and
/// from views a drag gives, not only the first (Vernon 378 on #3326): on
/// a grid over the reference limits, at the front-right view, from above
/// and from the left, no part reaches the picture's edge.
#[test]
fn no_pose_in_reach_runs_off_the_picture_from_any_view() {
    let m = Model::reference();
    let reach = reach(&m);
    let desk = Color32::from_rgb(200, 201, 202);
    let ground = Ground { bg: desk, desk };
    let shadow = scale(desk, 0.55);
    let [w, h] = [184, 184];
    let ([r0, r1], [t0, t1]) = (StandLimits::REFERENCE.rotation, StandLimits::REFERENCE.tilt);
    let steps = |lo: f64, hi: f64, by: f64| {
        let n = ((hi - lo) / by).ceil() as usize;
        (0..=n).map(move |i| (lo + by * i as f64).min(hi))
    };
    let views = [
        FRONT_RIGHT,
        View {
            yaw_deg: 30.0,
            pitch_deg: 80.0,
        },
        View {
            yaw_deg: -60.0,
            pitch_deg: 40.0,
        },
    ];
    for view in views {
        for rotation_deg in steps(r0, r1, 15.0) {
            for tilt_deg in steps(t0, t1, 20.0) {
                let pose = Pose {
                    rotation_deg,
                    tilt_deg,
                };
                let ask = Ask {
                    pose,
                    still: false,
                    view,
                    size: [w, h],
                    ground,
                };
                let image = image(&m, &reach, ask);
                let off = (image.pixels.iter().enumerate()).any(|(i, p)| {
                    let edge = i < w || i >= w * (h - 1) || i.is_multiple_of(w) || i % w == w - 1;
                    edge && *p != desk && *p != shadow
                });
                assert!(!off, "{view:?}, {pose:?}: the stand runs off the picture");
            }
        }
    }
}

/// The last picture stays while the stand is followed, though a look at it
/// misses one of Set Up's steps. One asked for before a turn that nothing
/// drew is never shown after it, though it only comes then (#3707).
#[test]
fn a_picture_from_before_a_turn_nothing_drew_is_never_shown() {
    let ctx = egui::Context::default();
    let (asks, asked) = mpsc::channel();
    let (made, images) = mpsc::channel();
    let mut d = StandDrawing {
        asks,
        images,
        asked: None,
        lost: 0,
        shown: None,
        view: FRONT_RIGHT,
        home: FRONT_RIGHT,
    };
    let mut drawn = |rotation_deg: f64| {
        let pose = Pose {
            rotation_deg,
            tilt_deg: 0.0,
        };
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                d.show(ui, pose, Vec2::splat(100.0));
            });
        });
        let picture = |s: &egui::Shape| matches!(s, egui::Shape::Mesh(m) if m.texture_id != Default::default());
        out.shapes.iter().any(|c| picture(&c.shape))
    };
    let send = || {
        let ask = asked.try_iter().last().unwrap();
        let image = egui::ColorImage::new([2, 2], vec![Color32::WHITE; 4]);
        made.send((ask, image)).unwrap();
    };
    assert!(!drawn(0.0), "none made yet");
    send();
    assert!(drawn(30.0), "followed over two steps");
    // The one at 30° comes after a turn to 90° that nothing drew.
    send();
    assert!(!drawn(90.0), "shown from before the turn");
    send();
    assert!(drawn(90.0));
}
