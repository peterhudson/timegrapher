//! The owner's sign-off, checked (#3135 spec section 6 and test 1): the
//! model's sources hash to what `APPROVED.toml` records, and this build
//! reproduces every golden hash bit for bit.

use std::path::Path;

use timegrapher_stand_model::{approved, golden, picture_states};

fn dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn approved_toml() -> String {
    std::fs::read_to_string(dir().join("APPROVED.toml")).expect("APPROVED.toml")
}

#[test]
fn the_model_sources_are_the_ones_approved_toml_records() {
    let toml = approved_toml();
    let want = approved::entry(&toml, "sources", "sha256");
    let got = approved::sources_hash(dir());
    assert_eq!(
        want,
        vec![got.clone()],
        "the stand model's sources changed: a model change needs the owner's sign-off, \
         recorded in APPROVED.toml in the same PR (run the `approved` example for the new values)"
    );
    let pin = approved::libm_pin(dir());
    assert!(
        !pin.is_empty(),
        "libm must be pinned exactly (`libm = \"=x.y.z\"`)"
    );
    assert_eq!(approved::entry(&toml, "sources", "libm"), vec![pin]);
}

#[test]
fn the_sign_off_says_what_it_is() {
    let toml = approved_toml();
    let state = approved::entry(&toml, "sign_off", "state");
    assert!(state == ["pending"] || state == ["signed"], "{state:?}");
    if state == ["signed"] {
        assert_eq!(approved::entry(&toml, "sign_off", "commit")[0].len(), 40);
        assert!(approved::entry(&toml, "sign_off", "words")[0].starts_with("https://"));
    }
}

/// The golden hashes normal CI checks: 6 down from behind and from the
/// front, and the cradle joint at 30° from behind. All 25 are checked by
/// the slow job (the two tests below), as the solve with the guard takes
/// hours for them all (Cody's CI call on #3144; Norm 200 to OK the split).
const QUICK: [usize; 3] = [1, 13, 9];

#[test]
fn a_quick_sample_of_the_golden_hashes_holds() {
    let toml = approved_toml();
    let n = picture_states().len();
    let behind = approved::entry(&toml, "golden", "behind");
    let front = approved::entry(&toml, "golden", "front");
    for i in QUICK {
        let want = if i <= n {
            &behind[i - 1]
        } else {
            &front[i - 1 - n]
        };
        assert_eq!(&golden::hash(i).expect("no NaN"), want, "golden {i}");
    }
}

#[test]
#[ignore = "slow (hours): the stand-model-slow CI job runs it"]
fn the_sweeps_cable_bits_are_the_golden_ones() {
    let want = approved::entry(&approved_toml(), "golden", "sweep");
    assert_eq!(
        want,
        vec![golden::sweep_hash().expect("no NaN over the sweep")]
    );
}

#[test]
#[ignore = "slow (hours): the stand-model-slow CI job runs it"]
fn the_twelve_pictures_are_the_golden_ones_from_behind_and_the_front() {
    let toml = approved_toml();
    let n = picture_states().len();
    assert_eq!(n, 12);
    for (key, from) in [("behind", 1), ("front", 1 + n)] {
        let want = approved::entry(&toml, "golden", key);
        assert_eq!(want.len(), n, "{key}");
        for (i, w) in want.iter().enumerate() {
            let got = golden::hash(from + i).expect("no NaN");
            assert_eq!(&got, w, "{key} picture {i}: {:?}", picture_states()[i]);
        }
    }
}
