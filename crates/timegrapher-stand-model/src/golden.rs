//! The golden hashes (spec test 1, Norm 200 Q4.6): worked out the same way
//! natively and in the wasm build, and compared with `APPROVED.toml`.

use crate::{
    cable_bits, picture_states, sha256::Sha256, sweep_states, Scene, Solver, View, GOLDEN_GROUND,
};

/// The golden pictures' size, pixels.
pub const PICTURE: [usize; 2] = [320, 240];
/// How many golden hashes there are: the sweep, then each picture state
/// from behind, then from the front.
pub fn count() -> usize {
    1 + 2 * picture_states().len()
}

/// The f64 bits of every cable point over the 187-state sweep, hashed; or
/// `None` if any point is not a number.
pub fn sweep_hash() -> Option<String> {
    let mut solver = Solver::new();
    let mut h = Sha256::new();
    for s in sweep_states() {
        let solved = solver.at(&s)?;
        let bits = cable_bits(solved);
        let nan = solved
            .ropes
            .0
            .iter()
            .any(|(_, r)| r.shape.p.iter().flatten().any(|v| !v.is_finite()));
        if nan {
            return None;
        }
        h.update(&bits);
    }
    Some(h.hex())
}

/// Golden hash `which`: 0 the sweep, 1 to 12 the picture states from
/// behind, 13 to 24 from the front.
pub fn hash(which: usize) -> Option<String> {
    if which == 0 {
        return sweep_hash();
    }
    let states = picture_states();
    let n = states.len();
    let (s, view) = match which {
        w if w <= n => (states[w - 1], View::from_behind()),
        w if w <= 2 * n => (states[w - 1 - n], View::from_the_front()),
        _ => return None,
    };
    let pic = Scene::new().draw(&s, &view, PICTURE[0], PICTURE[1], &GOLDEN_GROUND)?;
    if pic.report.nan {
        return None;
    }
    Some(crate::sha256::hex(&pic.rgba))
}
