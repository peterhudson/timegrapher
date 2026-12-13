//! What the picture shows (#3135 spec section 7, tests 1 and 6).

use timegrapher_stand_model::{
    checks, posed_cables, posed_parts, raster, Scene, State, View, Which, GOLDEN_GROUND,
};

#[test]
fn the_start_view_at_six_down_shows_the_tilt_cable() {
    // Guards against a default view that hides the cables behind the
    // silver tube: drawing without the tilt cable must change pixels.
    let mut scene = Scene::new();
    let s = State::SIX_DOWN;
    let solved = scene.solver.at(&s).unwrap().clone();
    let report = checks::check(&scene.model, &solved);
    let parts = posed_parts(&scene.model, &s);
    let mut all = parts.clone();
    all.extend(posed_cables(&solved, &report));
    let mut without = solved.clone();
    without.ropes.0.retain(|(w, _)| *w != Which::Tilt);
    let mut less = parts;
    less.extend(posed_cables(&without, &report));
    let (w, h) = (480, 360);
    let a = raster::draw(&all, &View::from_behind(), w, h, &GOLDEN_GROUND);
    let b = raster::draw(&less, &View::from_behind(), w, h, &GOLDEN_GROUND);
    let changed = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count();
    assert!(
        changed > 400,
        "the tilt cable shows in {changed} pixels from behind"
    );
}

#[test]
fn a_picture_is_its_size_and_opaque() {
    let mut scene = Scene::new();
    let pic = scene
        .draw(
            &State::servos(90.0, 0.0),
            &View::from_the_front(),
            200,
            150,
            &GOLDEN_GROUND,
        )
        .unwrap();
    assert_eq!(
        (pic.width, pic.height, pic.rgba.len()),
        (200, 150, 200 * 150 * 4)
    );
    assert!(pic.rgba.chunks(4).all(|p| p[3] == 255));
    assert!(!pic.report.nan);
}

#[test]
fn the_manual_joints_move_only_the_parts_on_them() {
    let m = timegrapher_stand_model::Model::reference();
    let set = posed_parts(&m, &State::SIX_DOWN);
    let turned = posed_parts(
        &m,
        &State {
            tube_joint_deg: 90.0,
            ..State::SIX_DOWN
        },
    );
    let mut i = 0;
    for part in &m.parts {
        let n = part.tris.len();
        let moved = set[i..i + n] != turned[i..i + n];
        assert_eq!(moved, part.moves.lower, "{}", part.name);
        i += n;
    }
}

/// A camera change at the same held state only rasterises again: the
/// picture equals a fresh scene's, and takes a small share of the time a
/// solve and its checks take (#3183 item 3; about 4 s against 30 ms).
#[test]
fn a_camera_change_never_re_solves() {
    let s = State::SIX_DOWN;
    let mut scene = Scene::new();
    let t0 = std::time::Instant::now();
    let behind = scene.draw(&s, &View::from_behind(), 160, 120, &GOLDEN_GROUND);
    let first = t0.elapsed();
    let t1 = std::time::Instant::now();
    let front = scene.draw(&s, &View::from_the_front(), 160, 120, &GOLDEN_GROUND);
    let second = t1.elapsed();
    let fresh = Scene::new().draw(&s, &View::from_the_front(), 160, 120, &GOLDEN_GROUND);
    assert!(behind.is_some());
    assert_eq!(front, fresh);
    assert!(
        second * 10 < first,
        "the second view took {second:?}, the first {first:?}"
    );
}
