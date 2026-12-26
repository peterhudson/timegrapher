use super::*;
use crate::synth::Rng;

/// One synthetic trial (Norm 79's acceptance cases on #2672): `n` upright
/// positions in even steps, the heavy spot U₀ at ψ before the trial, a
/// removal of `h` s/d at `place` on the rim, the rates' stated ± `se`
/// (their true scatter `scatter` times it) and the amplitude's ± 1°.
#[derive(Clone, Copy, Debug)]
struct Case {
    n: usize,
    /// Each test's amplitude, before and after the trial, degrees.
    amps: (f64, f64),
    u0: f64,
    psi_deg: f64,
    /// The trial: how far it moves u, s/d at a small swing, and its place.
    h: f64,
    place_deg: f64,
    /// The measured amplitudes are this times the true (a lift error).
    lift: f64,
    se: f64,
    scatter: f64,
    /// The tests' hours after full wind (the same state unless set).
    winds: (f64, f64),
    /// A later test whose true heavy spot is this share of U₀ (same angle).
    later: Option<f64>,
    /// One position's amplitude set to 220°: in which test (0 before,
    /// 1 after) and which position.
    null_at: Option<(usize, usize)>,
    /// Positions in the test after the trial, where fewer than `n`.
    after_n: Option<usize>,
}

const BASE: Case = Case {
    n: 8,
    amps: (170.0, 170.0),
    u0: 20.0,
    psi_deg: 135.0,
    h: 10.0,
    place_deg: 135.0,
    lift: 1.0,
    se: 1.0,
    scatter: 1.0,
    winds: (0.0, 0.0),
    later: None,
    null_at: None,
    after_n: None,
};

fn polar(size: f64, deg: f64) -> V2 {
    let a = deg.to_radians();
    [size * a.cos(), size * a.sin()]
}

impl Case {
    /// H, as a removal at the trial's place moves u.
    fn h_true(&self) -> V2 {
        polar(-self.h, self.place_deg)
    }

    fn u1(&self) -> V2 {
        let (u0, h) = (polar(self.u0, self.psi_deg), self.h_true());
        [u0[0] + h[0], u0[1] + h[1]]
    }

    /// The true share still needed and its angle from the trial's place.
    fn truth(&self) -> (f64, f64) {
        let u = match self.later {
            Some(s) => polar(s * self.u0, self.psi_deg),
            None => self.u1(),
        };
        let c = cdiv([-u[0], -u[1]], self.h_true());
        (c[0].hypot(c[1]), c[1].atan2(c[0]).to_degrees())
    }

    fn trial(&self) -> Trial {
        Trial {
            place_deg: self.place_deg,
            balance: Balance::Rim,
        }
    }

    fn state(&self, rng: &mut Rng, test: usize, u: V2, mean: f64) -> State {
        let amp = if test == 0 { self.amps.0 } else { self.amps.1 };
        let n = match (test, self.after_n) {
            (1, Some(m)) => m,
            _ => self.n,
        };
        let points = (0..n)
            .map(|i| {
                let deg = i as f64 * 360.0 / n as f64;
                let a = deg.to_radians();
                let truth = match self.null_at {
                    Some((t, at)) if t == test && at == i => 220.0,
                    _ => amp,
                };
                let f = poise::amplitude_factor(truth);
                let rate = mean
                    + f * (u[0] * a.cos() + u[1] * a.sin())
                    + self.scatter * self.se * rng.normal();
                Point {
                    angle_deg: deg,
                    rate_s_per_day: rate,
                    rate_se: Some(self.se),
                    amplitude_deg: Some(self.lift * (truth + rng.normal())),
                    amplitude_se: Some(1.0),
                }
            })
            .collect();
        State {
            wind_h: Some(if test == 0 {
                self.winds.0
            } else {
                self.winds.1
            }),
            marked: None,
            points,
        }
    }

    fn run(&self, rng: &mut Rng) -> Correction {
        let before = self.state(rng, 0, polar(self.u0, self.psi_deg), 3.0);
        let after = self.state(rng, 1, self.u1(), -5.0);
        let later = self
            .later
            .map(|s| self.state(rng, 1, polar(s * self.u0, self.psi_deg), -6.0));
        correct(&before, &after, later.as_ref(), &self.trial(), None, None)
    }
}

#[derive(Default, Debug, Clone)]
struct Tally {
    tests: usize,
    shares: usize,
    done: usize,
    not_seen: usize,
    no_share: usize,
    /// Of the shares, those whose range holds the true share, and whose
    /// place's ± holds the true place.
    share_held: usize,
    place_held: usize,
    went_past: usize,
    /// Per share: the range's ends, the place's offset from the trial,
    /// and the same seen from the back.
    lows: Vec<f64>,
    highs: Vec<f64>,
    offsets: Vec<f64>,
    back_offsets: Vec<f64>,
}

fn wrap(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

fn tally(seed: u64, trials: usize, c: &Case) -> Tally {
    let mut rng = Rng::new(seed);
    let (true_share, true_off) = c.truth();
    let mut t = Tally::default();
    for _ in 0..trials {
        let r = c.run(&mut rng);
        t.tests += 1;
        match &r.outcome {
            Outcome::Share(s) => {
                t.shares += 1;
                t.share_held += usize::from((s.low..=s.high).contains(&true_share));
                t.place_held += usize::from(wrap(s.offset_deg - true_off).abs() <= s.within_deg);
                t.went_past += usize::from(s.went_past);
                t.lows.push(s.low);
                t.highs.push(s.high);
                t.offsets.push(s.offset_deg);
                let back = back_view_deg(s.place_deg) - back_view_deg(c.place_deg);
                t.back_offsets.push(wrap(back));
            }
            Outcome::Done => t.done += 1,
            Outcome::NotSeen => t.not_seen += 1,
            Outcome::NoShare { .. } => t.no_share += 1,
        }
    }
    t
}

fn median(v: &[f64]) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    crate::dsp::quantile(&v, 0.5)
}

impl Tally {
    fn given(&self) -> f64 {
        self.shares as f64 / self.tests as f64
    }
    fn share_rate(&self) -> f64 {
        self.share_held as f64 / self.shares.max(1) as f64
    }
    fn place_rate(&self) -> f64 {
        self.place_held as f64 / self.shares.max(1) as f64
    }
    fn summary(&self) -> String {
        format!(
            "{} tests: share {} ({:.1}%), done {}, not seen {}, no share {}; held share {:.1}% \
             place {:.1}%; went past {}; median low {:.2} high {:.2} \
             offset {:.1} back {:.1}",
            self.tests,
            self.shares,
            100.0 * self.given(),
            self.done,
            self.not_seen,
            self.no_share,
            100.0 * self.share_rate(),
            100.0 * self.place_rate(),
            self.went_past,
            median(&self.lows),
            median(&self.highs),
            median(&self.offsets),
            median(&self.back_offsets),
        )
    }
}

/// The 2,000-test cases of A1 to A9, each from its own seed.
const ACCEPT_TRIALS: usize = 2_000;

/// A name, a seed, the case, and the check on its tally (None when it
/// passes, else what missed).
type Check = fn(&Tally) -> Option<String>;

/// The range and the place each hold the truth in at least `bar` of the
/// shares.
fn held(t: &Tally, bar: f64) -> Option<String> {
    (t.share_rate() < bar || t.place_rate() < bar).then(|| format!("held < {bar}"))
}

fn holds(t: &Tally) -> Option<String> {
    held(t, 0.95)
}

fn accept_cases() -> Vec<(&'static str, u64, Case, Vec<Check>)> {
    let off = Case {
        place_deg: 175.0,
        ..BASE
    };
    vec![
        (
            "A1 base",
            7921,
            BASE,
            vec![holds, |t| {
                (t.given() < 0.70).then(|| "share given < 70%".into())
            }],
        ),
        (
            "A1 rate SE 0.5",
            7921,
            Case { se: 0.5, ..BASE },
            vec![|t| {
                (median(&t.lows) < 0.45 || median(&t.highs) > 2.2).then(|| "range too wide".into())
            }],
        ),
        ("A2 5 positions", 7922, Case { n: 5, ..BASE }, vec![holds]),
        (
            "A3 trial 40° off",
            7923,
            off,
            vec![holds, |t| {
                let (m, b) = (median(&t.offsets), median(&t.back_offsets));
                ((m + 67.5).abs() > 10.0 || (b - 67.5).abs() > 10.0)
                    .then(|| format!("median place {m}, from the back {b}"))
            }],
        ),
        (
            "A4 trial 1.5x",
            7924,
            Case { h: 30.0, ..BASE },
            vec![holds, |t| {
                ((t.went_past as f64) < 0.95 * t.shares as f64).then(|| "went past < 95%".into())
            }],
        ),
    ]
}

fn accept_cases_later() -> Vec<(&'static str, u64, Case, Vec<Check>)> {
    vec![
        (
            "A5 lift 0.92",
            7925,
            Case { lift: 0.92, ..BASE },
            vec![holds],
        ),
        (
            "A5 lift 1.08",
            7925,
            Case { lift: 1.08, ..BASE },
            vec![holds],
        ),
        (
            "A7 trial 0.1 of U0",
            7927,
            Case { h: 2.0, ..BASE },
            vec![|t| {
                ((t.not_seen as f64) < 0.85 * t.tests as f64).then(|| "not seen < 85%".into())
            }],
        ),
        (
            "A7 no change",
            7927,
            Case { h: 0.0, ..BASE },
            vec![|t| (t.given() > 0.06).then(|| "share given > 6%".into())],
        ),
        (
            "A8 scatter 2x",
            7928,
            Case {
                scatter: 2.0,
                ..BASE
            },
            vec![|t| (t.given() > 0.10).then(|| "share given > 10%".into())],
        ),
        (
            "A9 later test at 0.4 U0",
            7929,
            Case {
                later: Some(0.4),
                ..BASE
            },
            vec![holds],
        ),
    ]
}

/// A1 to A5 and A7 to A9: Norm 79's bars on #2672, set before the run, which was made
/// once on seeds 7921 to 7929 with nothing changed after (Norm 79's
/// amendment: A6 is now deterministic, below). Every case runs
/// before any bar is checked, each on a core of its own. Main only (Norm 263 on #3215).
#[test]
fn a1_to_a9_the_range_and_place_hold_the_truth_on_main() {
    let mut cases = accept_cases();
    cases.extend(accept_cases_later());
    let results = crate::cores::on_every_core(&cases, |(name, seed, c, checks)| {
        let t = tally(*seed, ACCEPT_TRIALS, c);
        let missed: Vec<String> = checks.iter().filter_map(|f| f(&t)).collect();
        (format!("{name}: {}", t.summary()), missed)
    });
    let mut missed = Vec::new();
    for (line, m) in &results {
        eprintln!("{line}");
        if !m.is_empty() {
            missed.push(format!("{line} MISSED {m:?}"));
        }
    }
    assert!(missed.is_empty(), "{missed:#?}");
}

/// A10: one position at 220° in either test gives no share, naming it,
/// every time (seed 7930).
#[test]
fn a10_a_position_in_the_null_band_gives_no_share_and_is_named() {
    let mut rng = Rng::new(7930);
    for (test, which) in [(0, Test::Before), (1, Test::After)] {
        let c = Case {
            null_at: Some((test, 2)),
            ..BASE
        };
        for _ in 0..100 {
            let r = c.run(&mut rng);
            let Outcome::NoShare {
                why: NoShare::NullBand {
                    test, angle_deg, ..
                },
            } = r.outcome
            else {
                panic!("{:?}", r.outcome);
            };
            assert_eq!((test, angle_deg), (which, 90.0));
            assert!(r.text.contains(test_name(which)), "{}", r.text);
            assert!(r.text.contains("at 3H the amplitude is"), "{}", r.text);
        }
    }
}

/// A11: 4 upright positions in one test give no share, every time (seed
/// 7931).
#[test]
fn a11_four_positions_in_a_test_give_no_share() {
    let mut rng = Rng::new(7931);
    let c = Case {
        after_n: Some(4),
        ..BASE
    };
    for _ in 0..100 {
        let r = c.run(&mut rng);
        assert_eq!(
            r.outcome,
            Outcome::NoShare {
                why: NoShare::NoFit {
                    test: Test::After,
                    lacks: Lacks::Positions
                }
            }
        );
        assert!(r.text.contains("has 4 upright positions"), "{}", r.text);
        assert_eq!(r.short_text, "Still needed: can't say");
    }
}

/// A12: where the latest test's own heavy spot is not named, the answer
/// is Done and no share: a trial that took the whole heavy spot off, with
/// no noise in the rates, deterministically; and over seeded tests
/// (seed 7932), whenever [`poise::fit`] withholds it as within the noise.
#[test]
fn a12_a_heavy_spot_within_the_noise_is_done() {
    let exact = Case {
        h: 20.0,
        scatter: 0.0,
        ..BASE
    };
    let mut rng = Rng::new(7932);
    let r = exact.run(&mut rng);
    assert_eq!(r.outcome, Outcome::Done);
    assert!(
        r.text.starts_with("No heavy spot stands clear"),
        "{}",
        r.text
    );
    assert_eq!(r.short_text, "Still needed: none clear of the noise");
    let near = Case { h: 18.0, ..BASE };
    let mut done = 0;
    for _ in 0..200 {
        let before = near.state(&mut rng, 0, polar(near.u0, near.psi_deg), 3.0);
        let after = near.state(&mut rng, 1, near.u1(), -5.0);
        let within = poise::fit(&after.points, None)
            .is_some_and(|f| f.withheld == Some(poise::Withheld::WithinNoise));
        let r = correct(&before, &after, None, &near.trial(), None, None);
        // Checks 1 to 3 come first; past them, Done exactly when the
        // latest test's own heavy spot is within the noise.
        if matches!(r.outcome, Outcome::NoShare { .. }) {
            continue;
        }
        if within {
            done += 1;
            assert_eq!(r.outcome, Outcome::Done);
        } else {
            assert_ne!(r.outcome, Outcome::Done);
        }
    }
    assert!(done > 20, "{done}");
}

/// A14: the screw split by the sine rule, both the same way as the trial,
/// and a place on a screw puts it all on that screw.
#[test]
fn a14_the_share_is_split_onto_two_screws_by_the_sine_rule() {
    let w = screw_split(1.0, 30.0, &[0.0, 90.0, 180.0, 270.0]).unwrap();
    assert_eq!((w.first_deg, w.second_deg), (0.0, 90.0));
    let (s60, s30) = (60f64.to_radians().sin(), 30f64.to_radians().sin());
    assert!((w.first - s60).abs() < 1e-12, "{w:?}");
    assert!((w.second - s30).abs() < 1e-12, "{w:?}");
    assert!(w.first > 0.0 && w.second > 0.0);
    // The vector sum is the share at its place.
    let sum = [
        w.first + w.second * 90f64.to_radians().cos(),
        w.second * 90f64.to_radians().sin(),
    ];
    assert!((sum[1].atan2(sum[0]).to_degrees() - 30.0).abs() < 1e-9);
    let on = screw_split(0.7, 90.0, &[0.0, 90.0, 180.0, 270.0]).unwrap();
    assert_eq!(on.first_deg, 90.0);
    assert!(
        (on.first - 0.7).abs() < 1e-12 && on.second.abs() < 1e-12,
        "{on:?}"
    );
    // Across the wrap, between 315° and 45°.
    let wrap = screw_split(2.0, 350.0, &[45.0, 315.0]).unwrap();
    assert_eq!((wrap.first_deg, wrap.second_deg), (315.0, 45.0));
    let (a, b) = (55f64.to_radians().sin(), 35f64.to_radians().sin());
    let s = 90f64.to_radians().sin();
    assert!((wrap.first - 2.0 * a / s).abs() < 1e-12 && (wrap.second - 2.0 * b / s).abs() < 1e-12);
    // No split with one screw, or two either side 180° or more apart.
    assert!(screw_split(1.0, 30.0, &[0.0]).is_none());
    assert!(screw_split(1.0, 30.0, &[0.0, 180.0]).is_none());
    assert!(screw_split(1.0, 30.0, &[0.0, 200.0]).is_none());
}

/// A3's trap: a place named by the hour at the top when it hangs lowest
/// lies half a turn from that hour, and the back mirrors the dial side, so
/// a turn clockwise seen from the dial is anticlockwise seen from the back.
#[test]
fn the_back_view_mirrors_the_dial_side() {
    // With 12H up the place hangs at the bottom, at 180° seen from the
    // back with 12H still up.
    assert_eq!(back_view_deg(0.0), 180.0);
    assert_eq!(back_view_deg(90.0), 90.0);
    assert_eq!(back_view_deg(180.0), 0.0);
    assert_eq!(back_view_deg(270.0), 270.0);
    assert_eq!(back_view_deg(-30.0), 210.0);
    // 175° less 67.5° from the dial is 67.5° clockwise from the back.
    assert_eq!(wrap(back_view_deg(107.5) - back_view_deg(175.0)), 67.5);
}

/// The model's algebra: g(c) = u_L + c·H, its covariance through M(z),
/// and ĉ where g is zero.
#[test]
fn g_is_u_latest_plus_c_times_h_and_its_covariance_follows() {
    let s = |u: V2, own: M2, common: V2| Spot { u, own, common };
    let at = AtK {
        k: 1.0,
        chi2: 0.0,
        spots: vec![
            s([3.0, 1.0], [[0.5, 0.1], [0.1, 0.4]], [0.2, -0.1]),
            s([1.0, 2.0], [[0.3, -0.05], [-0.05, 0.6]], [0.1, 0.3]),
        ],
    };
    let c = [0.4, -0.7];
    let (g, cov) = at.g(c);
    let (h, hcov) = at.h();
    assert_eq!(h, [-2.0, 1.0]);
    let ch = cmul(c, h);
    assert!((g[0] - (1.0 + ch[0])).abs() < 1e-12 && (g[1] - (2.0 + ch[1])).abs() < 1e-12);
    // cov(H): each test's own plus the common error's difference.
    assert!((hcov[0][0] - (0.5 + 0.3 + 0.01)).abs() < 1e-12, "{hcov:?}");
    assert!(
        (hcov[0][1] - (0.1 - 0.05 + (-0.1) * 0.4)).abs() < 1e-12,
        "{hcov:?}"
    );
    // By brute force: g as Σ w_j·u_j, each a·cos + b·sin pair perturbed.
    let w1 = [1.0 + c[0], c[1]];
    let w0 = [-c[0], -c[1]];
    let m = |z: V2, s: M2| sandwich(mat(z), s);
    let (s0, s1) = (m(w0, at.spots[0].own), m(w1, at.spots[1].own));
    let v0 = mv(mat(w0), at.spots[0].common);
    let v1 = mv(mat(w1), at.spots[1].common);
    let v = [v0[0] + v1[0], v0[1] + v1[1]];
    for i in 0..2 {
        for j in 0..2 {
            let want = s0[i][j] + s1[i][j] + v[i] * v[j];
            assert!((cov[i][j] - want).abs() < 1e-12, "{i}{j}");
        }
    }
    let c0 = at.c_hat();
    let (g0, _) = at.g(c0);
    assert!(g0[0].abs() < 1e-12 && g0[1].abs() < 1e-12, "{g0:?}");
    assert_eq!(at.q(c0), 0.0);
    // M(z)·v is z·v.
    assert_eq!(mv(mat([0.0, 1.0]), [1.0, 0.0]), [0.0, 1.0]);
    assert_eq!(cmul([0.0, 1.0], [0.0, 1.0]), [-1.0, 0.0]);
    assert_eq!(cdiv([-1.0, 0.0], [0.0, 1.0]), [0.0, 1.0]);
}

/// With round ±s the range is the circle the algebra gives: q is
/// |u₁ − s·u₀|² / (σ₁² + |s|²·σ₀²) in s = c / (1 + c), here with u₀ = 4,
/// u₁ = 2 and σ = 0.5 each.
#[test]
fn the_edge_is_where_q_reaches_the_bar() {
    let s = |u: V2| Spot {
        u,
        own: [[0.25, 0.0], [0.0, 0.25]],
        common: [0.0; 2],
    };
    let at = AtK {
        k: 1.0,
        chi2: 0.0,
        spots: vec![s([4.0, 0.0]), s([2.0, 0.0])],
    };
    let t = agree_chi2();
    let edge = at.edge(t).unwrap();
    assert_eq!(edge.len(), RAYS);
    for b in &edge {
        assert!((at.q(*b) - t).abs() < 1e-6, "{}", at.q(*b));
    }
    // ĉ = 1; along the real line the edge is where (2 − 2c)² = t·0.25·
    // ((1 + c)² + c²).
    let f = |c: f64| (2.0 - 2.0 * c).powi(2) - t * 0.25 * ((1.0 + c).powi(2) + c * c);
    let hi = edge[0][0];
    assert!(f(hi).abs() < 1e-6, "{hi}");
    // Unbounded when the trial is not seen.
    let weak = AtK {
        k: 1.0,
        chi2: 0.0,
        spots: vec![s([4.0, 0.0]), s([3.5, 0.0])],
    };
    assert!(weak.seen() <= t);
    assert!(weak.edge(t).is_none());
}

#[test]
fn edge_root_finds_the_first_crossing_from_any_guess() {
    for guess in [1e-6, 0.3, 2.0, 1e6, f64::NAN, 0.0] {
        let r = edge_root(|r| r * r - 2.0, guess).unwrap();
        assert!((r - 2f64.sqrt()).abs() < 1e-8, "{guess}: {r}");
    }
    assert!(edge_root(|_| -1.0, 1.0).is_none());
}

#[test]
fn the_shown_range_is_rounded_outward() {
    let s = Share {
        point: 1.0,
        low: 0.76,
        high: 1.31,
        offset_deg: 0.0,
        place_deg: 0.0,
        within_deg: 8.2,
        back_view_deg: 0.0,
        went_past: false,
        step: 0.7,
        screws: None,
        moved_off_deg: None,
        level: None,
    };
    assert_eq!(s.shown(), (0.7, 1.4, 9.0));
    assert_eq!(round_down(0.3), 0.3);
    assert_eq!(round_up(0.3), 0.3);
    assert_eq!(round_down(0.29), 0.2);
}

/// The caveats' words as a share's text carries them, each after a space.
fn caveats(r: &Correction) -> String {
    r.caveat_words().iter().map(|w| format!(" {w}")).collect()
}

/// The base case's words: the range, the place from the back, the step
/// for a removal, the assumption; a screwed balance splits the share.
#[test]
fn the_words_give_the_range_place_and_step() {
    let mut rng = Rng::new(9701);
    let c = Case {
        place_deg: 175.0,
        se: 0.3,
        ..BASE
    };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let r = correct(&before, &after, None, &c.trial(), None, None);
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    let (lo, hi, within) = s.shown();
    assert!(s.offset_deg < 0.0, "{s:?}");
    let want = format!(
        "Still needed: {} to {} times the trial, {} ± {}° clockwise from the trial's place, \
         seen from the back. That place hangs lowest with {} at the top. Removal can't be \
         undone: remove {} times the trial there, then re-test.{} Assumes only the trial \
         changed between the two tests.",
        fixed_text(lo, 1),
        fixed_text(hi, 1),
        fixed_text(-s.offset_deg, 0),
        fixed_text(within, 0),
        poise::hour_code(s.place_deg),
        fixed_text(s.step, 1),
        caveats(&r),
    );
    assert_eq!(r.text, want);
    assert_eq!(s.step, round_down(s.low));
    assert!(!s.went_past && s.moved_off_deg.is_none());
    let screws = Trial {
        place_deg: 175.0,
        balance: Balance::Screws {
            places_deg: vec![0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0],
            adds: false,
        },
    };
    let r = correct(&before, &after, None, &screws, None, None);
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    let w = s.screws.unwrap();
    assert_eq!(s.step, s.point);
    assert_eq!((w.first_deg, w.second_deg), (90.0, 135.0));
    let tail = format!(
        "seen from the back. That place hangs lowest with {} at the top. On the screws at 90° \
         and 135°: {} and {} times the trial, the same way as the trial.{} Assumes only the \
         trial changed between the two tests.",
        poise::hour_code(s.place_deg),
        fixed_text(w.first, 1),
        fixed_text(w.second, 1),
        caveats(&r),
    );
    assert!(r.text.ends_with(&tail), "{}", r.text);
}

/// Where the trial moved the reading well away from where it was entered,
/// the words say so first, and the share still follows what it did; a
/// screw turned out is taken to move u towards its place.
#[test]
fn a_trial_that_moved_the_reading_elsewhere_is_noted() {
    let mut rng = Rng::new(9702);
    let c = Case { se: 0.3, ..BASE };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let entered = |place_deg, balance| Trial { place_deg, balance };
    // Made at 135°, entered at 45°: H points at 315°, 90° from 225°.
    let r = correct(
        &before,
        &after,
        None,
        &entered(45.0, Balance::Rim),
        None,
        None,
    );
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    let off = s.moved_off_deg.unwrap();
    assert!((off - 90.0).abs() < 10.0, "{off}");
    assert!(
        r.text.starts_with(&format!(
            "The trial acted {}° from the place you entered, so the place given follows where \
             it acted. Still needed: ",
            fixed_text(off.abs(), 0)
        )),
        "{}",
        r.text
    );
    assert!(
        s.offset_deg.abs() < 15.0 && (s.point - 1.0).abs() < 0.3,
        "{s:?}"
    );
    // Entered where it was made, as a removal: no note.
    let r = correct(
        &before,
        &after,
        None,
        &entered(135.0, Balance::Rim),
        None,
        None,
    );
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    assert_eq!(s.moved_off_deg, None);
    // The same data taken as weight added at 315°: H points where it was
    // made, so no note either; at 135° it is half a turn off.
    let adds = |place| {
        Balance::Screws {
            places_deg: vec![0.0, 90.0, 180.0, 270.0],
            adds: true,
        }
        .clone()
        .then_at(place)
    };
    let r = correct(&before, &after, None, &adds(315.0), None, None);
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    assert_eq!(s.moved_off_deg, None);
    let r = correct(&before, &after, None, &adds(135.0), None, None);
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    assert!(s.moved_off_deg.unwrap().abs() > 170.0, "{s:?}");
}

trait At {
    fn then_at(self, place_deg: f64) -> Trial;
}

impl At for Balance {
    fn then_at(self, place_deg: f64) -> Trial {
        Trial {
            place_deg,
            balance: self,
        }
    }
}

/// The checks' words: the trial not seen, a test that scatters, and the
/// caveats each said once.
#[test]
fn not_seen_scatter_and_caveats_have_their_words() {
    let mut rng = Rng::new(9703);
    let c = Case {
        h: 0.0,
        se: 0.3,
        ..BASE
    };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let r = correct(&before, &after, None, &c.trial(), None, None);
    assert_eq!(r.outcome, Outcome::NotSeen);
    assert!(r
        .text
        .starts_with("The trial did not move the reading clearly. Make a larger"));
    assert!(!r.text.contains("undo"), "{}", r.text);
    assert!(r.trial_chi2.unwrap() <= r.seen_chi2);
    let wild = Case {
        scatter: 6.0,
        ..BASE
    };
    let before = wild.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = wild.state(&mut rng, 1, wild.u1(), -5.0);
    let r = correct(&before, &after, None, &wild.trial(), None, None);
    assert!(
        matches!(
            r.outcome,
            Outcome::NoShare {
                why: NoShare::Scatter { dof: 10, .. }
            }
        ),
        "{:?}",
        r.outcome
    );
    // The last comparison's caveat.
    let c = Case { se: 0.3, ..BASE };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let prior = poise_compare::Outcome::Disagree {
        amplitude_wave: false,
        slope: None,
        amplitude_se: true,
    };
    let r = correct(&before, &after, None, &c.trial(), None, Some(&prior));
    assert!(r.caveats.contains(&Caveat::PartNotBalance));
    assert!(r
        .text
        .contains("evens the rates out at this amplitude only."));
    let agree = poise_compare::Outcome::CantTell {
        why: poise_compare::CantTell::Scatter { chi2: 1.0, dof: 2 },
    };
    let r = correct(&before, &after, None, &c.trial(), None, Some(&agree));
    assert!(!r.caveats.contains(&Caveat::PartNotBalance));
}

/// A slope taken off: its common error reaches every test's heavy spot
/// together, and its caveat is carried over once.
#[test]
fn a_slope_is_taken_off_each_test_and_said_once() {
    let mut rng = Rng::new(9704);
    let c = Case { se: 0.3, ..BASE };
    let mut before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let mut after = c.state(&mut rng, 1, c.u1(), -5.0);
    // An amplitude wave, so the slope's lever is not zero.
    for s in [&mut before, &mut after] {
        for p in &mut s.points {
            let a = p.angle_deg.to_radians();
            p.amplitude_deg = p.amplitude_deg.map(|x| x + 6.0 * a.cos());
        }
    }
    let slope = Slope {
        s_per_day_per_deg: 0.0,
        se: 0.15,
    };
    let r = correct(&before, &after, None, &c.trial(), Some(slope), None);
    assert!(matches!(r.outcome, Outcome::Share(_)), "{:?}", r.outcome);
    let n = r.text.matches("Corrected for isochronism").count();
    assert_eq!(n, 1, "{}", r.text);
    let tests = [(Test::Before, &before), (Test::After, &after)];
    let prepared: Vec<Prepared> = tests
        .iter()
        .map(|(_, s)| prepare(s, Some(slope)).unwrap())
        .collect();
    let at = at_k(&prepared, 1.0, Some(slope)).unwrap();
    assert!(at
        .spots
        .iter()
        .all(|s| s.common[0].hypot(s.common[1]) > 1e-3));
    let plain = at_k(&prepared, 1.0, None).unwrap();
    assert!(plain.spots.iter().all(|s| s.common == [0.0; 2]));
}

/// A test that lacks positions with five or more lacks them for a gap
/// round the dial (Hugh 171 on #3062, (c)).
const GAPPED: &str = "has a gap over 180° round the dial, and it needs every gap 180° or less.";

/// Every line that is not a share, said whole (Hugh 79 on #2676): Done
/// names the latest test, the range reaching 0, no bracketing screws, and
/// each reason for no share.
#[test]
fn every_other_line_is_said_whole() {
    let mut rng = Rng::new(9705);
    let c = Case { se: 0.3, ..BASE };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let mut r = correct(&before, &after, None, &c.trial(), None, None);
    let Outcome::Share(share) = r.outcome.clone() else {
        panic!("{:?}", r.outcome);
    };
    let say = |r: &mut Correction, o: Outcome| {
        r.outcome = o;
        r.sentence()
    };
    assert_eq!(
        say(&mut r, Outcome::Done),
        "No heavy spot stands clear of the noise in the test after the trial. Stop here, or \
         re-test with more positions."
    );
    assert_eq!(
        say(&mut r, Outcome::NotSeen),
        "The trial did not move the reading clearly. Make a larger trial of the same kind at \
         the same place, then re-test."
    );
    let no = |why| Outcome::NoShare { why };
    let lead = "Can't say how much to correct";
    let fit = |test, lacks| no(NoShare::NoFit { test, lacks });
    for (o, want) in [
        (
            fit(Test::Before, Lacks::Fit),
            format!("{lead}: in the test before the trial, the positions can't fix a heavy spot."),
        ),
        (
            fit(Test::After, Lacks::Positions),
            format!("{lead}: the test after the trial {GAPPED}"),
        ),
        (
            fit(Test::After, Lacks::Amplitude),
            format!("{lead}: in the test after the trial a position has no amplitude."),
        ),
        (
            fit(Test::Before, Lacks::RateSe),
            format!("{lead}: in the test before the trial a position's rate has no ±."),
        ),
        (
            no(NoShare::Scatter {
                chi2: 30.0,
                dof: 10,
            }),
            format!(
                "{lead}: the positions scatter more than their ± allow, so what the trial did \
                 can't be measured."
            ),
        ),
        (
            no(NoShare::NullBand {
                test: Test::After,
                angle_deg: 90.0,
                amplitude_deg: 220.0,
                reached_by_se: None,
            }),
            format!(
                "{lead}: in the test after the trial, at 3H the amplitude is 220°, near 219.5°, \
                 where poise barely moves the rate."
            ),
        ),
    ] {
        assert_eq!(say(&mut r, o), want);
    }
    let at_zero = Share {
        step: 0.0,
        ..share.clone()
    };
    let text = say(&mut r, Outcome::Share(at_zero));
    assert!(
        text.contains(
            "at the top. The range reaches 0, so no removal is offered. Re-test with more \
             positions. Assumes"
        ),
        "{text}"
    );
    r.trial.balance = Balance::Screws {
        places_deg: vec![0.0],
        adds: false,
    };
    let text = say(&mut r, Outcome::Share(share.clone()));
    assert!(
        text.contains(
            "at the top. No two screws less than 180° apart lie either side of that place, so \
             it can't be split between screws. Assumes"
        ),
        "{text}"
    );
    // After a later test, Done names it.
    let later = c.state(&mut rng, 1, [0.0; 2], -6.0);
    let mut r = correct(&before, &after, Some(&later), &c.trial(), None, None);
    assert_eq!(
        say(&mut r, Outcome::Done),
        "No heavy spot stands clear of the noise in the later test. Stop here, or re-test with \
         more positions."
    );
}

/// A6 (Norm 79's amendment on #2672): tests in two states of wind give no
/// share, with its words, in every test (seed 7926): 150° then 180°, lift
/// 1.08×, 24 h and full wind.
#[test]
fn a6_two_wind_states_give_no_share() {
    let c = Case {
        amps: (150.0, 180.0),
        lift: 1.08,
        winds: (24.0, 0.0),
        ..BASE
    };
    let mut rng = Rng::new(7926);
    let mut stopped = 0;
    for _ in 0..ACCEPT_TRIALS {
        let r = c.run(&mut rng);
        // Checks 1 to 3 come before it.
        if matches!(
            r.outcome,
            Outcome::NoShare {
                why: NoShare::NoFit { .. } | NoShare::NullBand { .. } | NoShare::Scatter { .. }
            }
        ) {
            continue;
        }
        assert_eq!(
            r.outcome,
            Outcome::NoShare {
                why: NoShare::WindStates
            }
        );
        assert_eq!(r.text, "Re-test at the same wind as the first test.");
        stopped += 1;
    }
    assert!(stopped > ACCEPT_TRIALS * 9 / 10, "{stopped}");
}

/// A15 (Norm 79's amendment): with no slope, cov(g) is the block-diagonal
/// −M(c)·Σ₀·M(c)ᵀ + M(1 + c)·Σ₁·M(1 + c)ᵀ to 1e-12; with a slope, it is
/// A·Σ·Aᵀ over the tests' joint covariance, A = [−M(c), M(1 + c)], whose
/// cross block is the slope's σ²·g₀·g₁ᵀ, and cov(H) = Σ₀ + Σ₁ − Σ₀₁ − Σ₀₁ᵀ
/// (seed 7935).
#[test]
fn a15_the_joint_covariance_carries_the_slopes_cross_blocks() {
    let mut rng = Rng::new(7935);
    let c = Case { se: 0.5, ..BASE };
    let mut before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let mut after = c.state(&mut rng, 1, c.u1(), -5.0);
    for s in [&mut before, &mut after] {
        for p in &mut s.points {
            let a = p.angle_deg.to_radians();
            p.amplitude_deg = p.amplitude_deg.map(|x| x + 5.0 * (a - 0.4).cos());
        }
    }
    let slope = Slope {
        s_per_day_per_deg: -0.1,
        se: 0.05,
    };
    let cz = [0.7, -0.4];
    let a_of = |z: V2| {
        let (m0, m1) = (mat([-z[0], -z[1]]), mat([1.0 + z[0], z[1]]));
        [
            [m0[0][0], m0[0][1], m1[0][0], m1[0][1]],
            [m0[1][0], m0[1][1], m1[1][0], m1[1][1]],
        ]
    };
    let close = |x: M2, y: M2, what: &str| {
        for i in 0..2 {
            for j in 0..2 {
                assert!(
                    (x[i][j] - y[i][j]).abs() < 1e-12,
                    "{what} {i}{j}: {x:?} {y:?}"
                );
            }
        }
    };
    for k in [0.95, 1.0, 1.04] {
        let pre = |sl| -> Vec<Prepared> {
            [&before, &after]
                .iter()
                .map(|s| prepare(s, sl).unwrap())
                .collect()
        };
        // No slope: block diagonal.
        let plain = at_k(&pre(None), k, None).unwrap();
        let (_, cov) = plain.g(cz);
        let (s0, s1) = (plain.spots[0].own, plain.spots[1].own);
        let m = |z: V2, s: M2| sandwich(mat(z), s);
        let want = m([-cz[0], -cz[1]], s0);
        let want1 = m([1.0 + cz[0], cz[1]], s1);
        let sum = [
            [want[0][0] + want1[0][0], want[0][1] + want1[0][1]],
            [want[1][0] + want1[1][0], want[1][1] + want1[1][1]],
        ];
        close(cov, sum, "no slope");
        // With a slope: the joint 4 × 4 Σ, each test's g by its own solve.
        let prepared = pre(Some(slope));
        let at = at_k(&prepared, k, Some(slope)).unwrap();
        let g = slope_g(&prepared, k);
        let var = slope.se * slope.se;
        let block = |j: usize, l: usize| -> M2 {
            let mut b = [[0.0; 2]; 2];
            for (i, row) in b.iter_mut().enumerate() {
                for (jj, x) in row.iter_mut().enumerate() {
                    *x = var * g[j][i] * g[l][jj]
                        + if j == l { at.spots[j].own[i][jj] } else { 0.0 };
                }
            }
            b
        };
        // The cross block is σ²·g₀·g₁ᵀ, and it is not zero here.
        let cross = block(0, 1);
        assert!(cross[0][0].abs() + cross[1][1].abs() > 1e-6, "{cross:?}");
        let mut sigma = [[0.0; 4]; 4];
        for (j, l) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let b = block(j, l);
            for i in 0..2 {
                for jj in 0..2 {
                    sigma[2 * j + i][2 * l + jj] = b[i][jj];
                }
            }
        }
        let asat = a_sigma_at(a_of(cz), &sigma);
        close(at.g(cz).1, asat, "A·Σ·Aᵀ");
        let (s0, s1, c01) = (block(0, 0), block(1, 1), block(0, 1));
        let h = [
            [
                s0[0][0] + s1[0][0] - 2.0 * c01[0][0],
                s0[0][1] + s1[0][1] - c01[0][1] - c01[1][0],
            ],
            [
                s0[1][0] + s1[1][0] - c01[1][0] - c01[0][1],
                s0[1][1] + s1[1][1] - 2.0 * c01[1][1],
            ],
        ];
        close(at.h().1, h, "cov(H)");
    }
}

/// Each test's g, the fit of its lever on its own rows at lift scale `k`.
fn slope_g(prepared: &[Prepared], k: f64) -> Vec<V2> {
    prepared
        .iter()
        .map(|t| {
            let rows = rows_at(t, k);
            let (b, _) = poise::wls(&rows, &t.input.lever, t.input.ses.as_deref()).unwrap();
            [b[1], b[2]]
        })
        .collect()
}

/// A·Σ·Aᵀ for a 2 × 4 A.
fn a_sigma_at(a: [[f64; 4]; 2], sigma: &[[f64; 4]; 4]) -> M2 {
    let mut out = [[0.0; 2]; 2];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = (0..4)
                .flat_map(|p| (0..4).map(move |q| (p, q)))
                .map(|(p, q)| a[i][p] * sigma[p][q] * a[j][q])
                .sum();
        }
    }
    out
}

/// The five levels at each of Peter's edges (#2672, 00:23Z 30 Nov): each
/// edge belongs to the level above it.
#[test]
fn the_levels_change_at_each_edge() {
    assert_eq!(LEVEL_EDGES, [0.25, 0.5, 1.0, 2.0]);
    let below = |e: f64| e - 1e-9;
    let cases = [
        (0.0, Level::VerySmall),
        (below(0.25), Level::VerySmall),
        (0.25, Level::Small),
        (below(0.5), Level::Small),
        (0.5, Level::Medium),
        (below(1.0), Level::Medium),
        (1.0, Level::Large),
        (below(2.0), Level::Large),
        (2.0, Level::VeryLarge),
        (40.0, Level::VeryLarge),
    ];
    for (share, want) in cases {
        assert_eq!(Level::of(share), want, "{share}");
    }
    let words: Vec<&str> = [
        Level::VerySmall,
        Level::Small,
        Level::Medium,
        Level::Large,
        Level::VeryLarge,
    ]
    .iter()
    .map(|l| l.words())
    .collect();
    assert_eq!(
        words,
        ["Very Small", "Small", "Medium", "Large", "Very Large"]
    );
    // A share that rounds to 0.0 has no level.
    assert_eq!(Level::shown(0.049), None);
    assert_eq!(Level::shown(0.05), Some(Level::VerySmall));
}

/// The level is read from the rim's step (the range's low end) or each
/// screw's share, never from the point; the one-line answer says it, and
/// any other answer is its whole sentence.
#[test]
fn the_level_follows_the_step_or_each_screw_not_the_point() {
    let mut rng = Rng::new(9706);
    let c = Case { se: 0.3, ..BASE };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let r = correct(&before, &after, None, &c.trial(), None, None);
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    assert_eq!(s.level, Some(Level::of(s.step)));
    assert_eq!(
        r.short_text,
        format!("Still needed: {}", Level::of(s.step).words())
    );
    // A point and a step either side of an edge: the step decides.
    let mut r2 = r.clone();
    let edge = Share {
        point: 1.2,
        low: 0.97,
        step: 0.9,
        level: Some(Level::of(0.9)),
        ..s.clone()
    };
    r2.outcome = Outcome::Share(edge);
    assert_eq!(r2.still_needed(), "Still needed: Medium");
    // On screws, each screw's own level; a screw with nothing to do has none.
    let screws = |place_deg| Trial {
        place_deg,
        balance: Balance::Screws {
            places_deg: vec![0.0, 90.0, 180.0, 270.0],
            adds: false,
        },
    };
    let r = correct(&before, &after, None, &screws(160.0), None, None);
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    let w = s.screws.unwrap();
    assert_eq!(s.level, None);
    assert_eq!(
        (w.first_level, w.second_level),
        (Some(Level::of(w.first)), Some(Level::of(w.second)))
    );
    assert_eq!(
        r.short_text,
        format!(
            "Still needed: {} at {}° and {} at {}°",
            Level::of(w.first).words(),
            fixed_text(w.first_deg, 0),
            Level::of(w.second).words(),
            fixed_text(w.second_deg, 0)
        )
    );
    let one = screw_split(0.7, 90.0, &[0.0, 90.0, 180.0]).unwrap();
    assert_eq!(
        (one.first_level, one.second_level),
        (Some(Level::Medium), None)
    );
    // No level before a trial is seen, or without a share: the sentence.
    let none = Case {
        h: 0.0,
        se: 0.3,
        ..BASE
    };
    let after = none.state(&mut rng, 1, none.u1(), -5.0);
    let r = correct(&before, &after, None, &none.trial(), None, None);
    assert_eq!(r.outcome, Outcome::NotSeen);
    assert_eq!(r.short_text, "Still needed: trial not seen");
}

/// The range is the union over the k window, not the best k's alone
/// (Trevor 149's mutant on #2676): with more than one k in the window,
/// the union reaches at least as far as the best k's range each way, and
/// further on some side, and it is what `correct` gives.
#[test]
fn the_range_is_the_union_over_the_k_window() {
    let mut rng = Rng::new(9708);
    let c = Case { lift: 1.05, ..BASE };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let prepared: Vec<Prepared> = [&before, &after]
        .iter()
        .map(|s| prepare(s, None).unwrap())
        .collect();
    let fits: Vec<AtK> = poise_compare::lift_scales()
        .filter_map(|k| at_k(&prepared, k, None))
        .collect();
    let best = fits
        .iter()
        .min_by(|x, y| x.chi2.total_cmp(&y.chi2))
        .unwrap();
    let near: Vec<&AtK> = fits
        .iter()
        .filter(|f| f.chi2 - best.chi2 <= CLEAR_SE * CLEAR_SE)
        .collect();
    assert!(near.len() > 1, "{}", near.len());
    let t = agree_chi2();
    let union = share(best, &near, &c.trial(), t).unwrap();
    let alone = share(best, &[best], &c.trial(), t).unwrap();
    assert!(union.low <= alone.low && union.high >= alone.high);
    assert!(union.within_deg >= alone.within_deg);
    assert!(
        union.low < alone.low - 1e-6
            || union.high > alone.high + 1e-6
            || union.within_deg > alone.within_deg + 1e-6,
        "{union:?} {alone:?}"
    );
    assert_eq!(union.point, alone.point);
    let r = correct(&before, &after, None, &c.trial(), None, None);
    assert_eq!(r.outcome, Outcome::Share(union));
}

/// A range that holds no correction at all (q(0) within the bar, the
/// latest heavy spot still named): low end 0, the place ± 180°, and no
/// removal offered (Trevor 149's mutant on #2676). The first such test
/// from seed 9709.
#[test]
fn a_range_that_holds_zero_offers_no_removal() {
    let mut rng = Rng::new(9709);
    let c = Case { h: 16.0, ..BASE };
    let found = (0..2_000).find_map(|_| {
        let r = c.run(&mut rng);
        match &r.outcome {
            Outcome::Share(s) if s.low == 0.0 => Some((s.clone(), r)),
            _ => None,
        }
    });
    let (s, r) = found.expect("no range holding 0 in 2,000 tests");
    assert_eq!(s.within_deg, 180.0);
    assert_eq!((s.step, s.level), (0.0, None));
    assert!(
        r.text.contains(
            "The range reaches 0, so no removal is offered. Re-test with more positions."
        ),
        "{}",
        r.text
    );
    // The short form (Hugh 79 on #2690); the sentence stays in `text`.
    assert_eq!(r.short_text, "Still needed: can't say");
}

/// Check 5 over the whole window (Trevor 149's mutant on #2676): a trial
/// seen at the best k but not at another k in the window is not seen,
/// and `trial_chi2` is the least over the window. The first such test of
/// a weak trial from seed 9710.
#[test]
fn a_trial_unseen_at_any_k_in_the_window_is_not_seen() {
    let mut rng = Rng::new(9710);
    let c = Case { h: 4.0, ..BASE };
    let t = agree_chi2();
    let found = (0..4_000).find_map(|_| {
        let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
        let after = c.state(&mut rng, 1, c.u1(), -5.0);
        let prepared: Vec<Prepared> = [&before, &after]
            .iter()
            .map(|s| prepare(s, None).unwrap())
            .collect();
        let fits: Vec<AtK> = poise_compare::lift_scales()
            .filter_map(|k| at_k(&prepared, k, None))
            .collect();
        let best = fits.iter().min_by(|x, y| x.chi2.total_cmp(&y.chi2))?;
        let least = fits
            .iter()
            .filter(|f| f.chi2 - best.chi2 <= CLEAR_SE * CLEAR_SE)
            .map(AtK::seen)
            .fold(f64::INFINITY, f64::min);
        (best.seen() > t && least <= t).then_some((before, after, least))
    });
    let (before, after, least) = found.expect("no such test in 4,000");
    let r = correct(&before, &after, None, &c.trial(), None, None);
    assert_eq!(r.outcome, Outcome::NotSeen);
    assert_eq!(r.trial_chi2, Some(least));
}

/// ĉ and Done come from the latest test (Trevor 149's mutants on #2676):
/// with a later test, the point follows its truth, 0.8, not the re-test's
/// 1.0; and Done follows the later test's own heavy spot, not the
/// re-test's.
#[test]
fn the_share_and_done_follow_the_latest_test() {
    let mut rng = Rng::new(9711);
    let c = Case {
        se: 0.1,
        later: Some(0.4),
        ..BASE
    };
    let r = c.run(&mut rng);
    let Outcome::Share(s) = &r.outcome else {
        panic!("{:?}", r.outcome);
    };
    assert!((s.point - 0.8).abs() < 0.08, "{s:?}");
    // The later test's heavy spot gone, with no noise in the rates: Done,
    // though the re-test's is still named.
    let gone = Case {
        scatter: 0.0,
        later: Some(0.0),
        ..BASE
    };
    let r = gone.run(&mut rng);
    assert_eq!(r.outcome, Outcome::Done);
    // The re-test's gone and the later test's named: not Done.
    let back = Case {
        scatter: 0.0,
        h: 20.0,
        later: Some(0.4),
        ..BASE
    };
    let r = back.run(&mut rng);
    assert!(!matches!(r.outcome, Outcome::Done), "{:?}", r.outcome);
}

/// Norm 92 on #2704: a nut trial gives the same answer as the matching
/// screw trial (R2), its words adding the nuts' caveat and the rate line
/// (R3, R4); on turning weights the share is split the same way, but
/// each weight has its level and no amount in trials (R6).
#[test]
fn nuts_answer_as_screws_and_turning_weights_by_levels_only() {
    let mut rng = Rng::new(9701);
    let c = Case {
        place_deg: 175.0,
        se: 0.3,
        ..BASE
    };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let places = vec![0.0, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0];
    let on = |balance: Balance| {
        let t = Trial {
            place_deg: 175.0,
            balance,
        };
        correct(&before, &after, None, &t, None, None)
    };
    let screws = on(Balance::Screws {
        places_deg: places.clone(),
        adds: false,
    });
    let nuts = on(Balance::Nuts {
        places_deg: places.clone(),
        adds: false,
    });
    let weights = on(Balance::TurningWeights {
        places_deg: places.clone(),
        adds: false,
    });
    assert_eq!(nuts.outcome, screws.outcome);
    assert_eq!(weights.outcome, screws.outcome);
    assert_eq!(nuts.short_text, screws.short_text);
    assert_eq!(weights.short_text, screws.short_text);
    let Outcome::Share(s) = &screws.outcome else {
        panic!("{:?}", screws.outcome);
    };
    let w = s.screws.unwrap();
    assert_eq!(
        nuts.text,
        screws
            .text
            .replace("On the screws at", "On the nuts at")
            .replace(
                "the same way as the trial.",
                &format!("the same way as the trial.{NUTS_TEXT}")
            )
    );
    assert!(nuts.text.contains(
        "Assumes the nuts are alike. This also changes the rate. To restore it, move an \
         opposite pair equally the same way, which leaves the poise."
    ));
    assert!(
        !weights.text.contains("times the trial"),
        "{}",
        weights.text
    );
    let (l1, l2) = (w.first_level.unwrap(), w.second_level.unwrap());
    // This seed's share puts a trial or more on the weight at 90°.
    assert!(w.first >= 1.0 && w.second < 1.0, "{w:?}");
    let want = format!(
        "On the weights at 90° and 135°: {} and {}, the same way as the trial. Turn the one at \
         90° a full half turn and the one at 135° part way, then re-test. A half turn is as much \
         as one weight can give, and a part turn also moves the weight sideways.",
        l1.words(),
        l2.words()
    );
    assert!(weights.text.contains(&want), "{}", weights.text);
    assert!(
        weights.text.starts_with(&format!(
            "Still needed: {} ± ",
            fixed_text(s.offset_deg.abs(), 0)
        )),
        "{}",
        weights.text
    );
}

/// Turning weights: one weight with a level, or none, is said as such; a
/// weight given a trial or more is turned a full half turn, the most it
/// gives (Norm 95 on #2722; words Hugh 79's); with no two either side,
/// the weights are named; a trial unseen is not sent to a larger trial.
#[test]
fn turning_weights_say_each_case_in_their_own_words() {
    let split = |first: Option<Level>, second: Option<Level>| ScrewSplit {
        first_deg: 90.0,
        first: 0.0,
        second_deg: 135.0,
        second: 0.0,
        first_level: first,
        second_level: second,
    };
    let shared = |first: f64, second: f64| ScrewSplit {
        first,
        second,
        first_level: Level::shown(first),
        second_level: Level::shown(second),
        ..split(None, None)
    };
    for (w, want) in [
        (
            shared(0.0, 0.3),
            "On the weight at 135°: Small, the same way as the trial. Turn it part way, then \
             re-test. A part turn also moves the weight sideways.",
        ),
        (
            shared(0.0, 1.2),
            "On the weight at 135°: Large, the same way as the trial. Turn it a full half turn, \
             then re-test. A half turn is as much as one weight can give.",
        ),
        (
            shared(2.5, 1.1),
            "On the weights at 90° and 135°: Very Large and Large, the same way as the trial. \
             Turn each a full half turn, then re-test. A half turn is as much as one weight can \
             give.",
        ),
        (
            shared(0.99, 0.4),
            "On the weights at 90° and 135°: Medium and Small, the same way as the trial. Turn \
             each part way, then re-test. A part turn also moves the weight sideways.",
        ),
        (
            shared(1.3, 0.3),
            "On the weights at 90° and 135°: Large and Small, the same way as the trial. Turn the \
             one at 90° a full half turn and the one at 135° part way, then re-test. A half turn \
             is as much as one weight can give, and a part turn also moves the weight sideways.",
        ),
        // The 1.0 edge itself is a full half turn.
        (
            shared(0.3, 1.0),
            "On the weights at 90° and 135°: Small and Large, the same way as the trial. Turn the \
             one at 135° a full half turn and the one at 90° part way, then re-test. A half turn \
             is as much as one weight can give, and a part turn also moves the weight sideways.",
        ),
        (
            split(None, None),
            "Still needed: less than Very Small on each weight either side of that place.",
        ),
    ] {
        assert_eq!(turning_text(&w), want, "{w:?}");
    }
    let mut rng = Rng::new(9702);
    let before = BASE.state(&mut rng, 0, polar(BASE.u0, BASE.psi_deg), 3.0);
    let after = BASE.state(&mut rng, 1, polar(BASE.u0, BASE.psi_deg), -5.0);
    let t = Trial {
        place_deg: BASE.place_deg,
        balance: Balance::TurningWeights {
            places_deg: vec![0.0],
            adds: true,
        },
    };
    let mut r = correct(&before, &after, None, &t, None, None);
    r.outcome = Outcome::NotSeen;
    assert_eq!(
        r.sentence(),
        "The trial did not move the reading clearly. A half turn is as much as one weight can \
         give, so re-test with more positions."
    );
    let share = Share {
        point: 0.5,
        low: 0.3,
        high: 0.7,
        offset_deg: 10.0,
        place_deg: 145.0,
        within_deg: 20.0,
        back_view_deg: back_view_deg(145.0),
        went_past: false,
        step: 0.5,
        screws: None,
        level: Some(Level::Medium),
        moved_off_deg: None,
    };
    assert_eq!(
        r.step_text(&share),
        "No two weights less than 180° apart lie either side of that place, so it can't be \
         split between weights."
    );
}

/// A nut moved out and a weight's slot turned in add weight at their
/// place, so u moves towards it; the others take it off.
#[test]
fn moved_out_and_slot_turned_in_count_as_adds() {
    let trial = |balance| Trial {
        place_deg: 0.0,
        balance,
    };
    let places = || vec![0.0, 180.0];
    for (b, removes) in [
        (
            Balance::Nuts {
                places_deg: places(),
                adds: true,
            },
            false,
        ),
        (
            Balance::Nuts {
                places_deg: places(),
                adds: false,
            },
            true,
        ),
        (
            Balance::TurningWeights {
                places_deg: places(),
                adds: true,
            },
            false,
        ),
        (
            Balance::TurningWeights {
                places_deg: places(),
                adds: false,
            },
            true,
        ),
    ] {
        assert_eq!(trial(b.clone()).removes(), removes, "{b:?}");
    }
}

/// Hugh 171 on #3062: a test with fewer than five positions lacks them by
/// count, said as before (c); with fewer than eight, the scatter words
/// still ask for eight (e).
#[test]
fn with_fewer_positions_the_count_and_the_ask_for_eight_stay() {
    let mut rng = Rng::new(9705);
    let c = Case { se: 0.3, ..BASE };
    let before = c.state(&mut rng, 0, polar(c.u0, c.psi_deg), 3.0);
    let after = c.state(&mut rng, 1, c.u1(), -5.0);
    let mut r = correct(&before, &after, None, &c.trial(), None, None);
    let lead = "Can't say how much to correct";
    r.after.positions = 4;
    r.outcome = Outcome::NoShare {
        why: NoShare::NoFit {
            test: Test::After,
            lacks: Lacks::Positions,
        },
    };
    assert_eq!(
        r.sentence(),
        format!("{lead}: the test after the trial has 4 upright positions, and it needs 5.")
    );
    r.outcome = Outcome::NoShare {
        why: NoShare::Scatter {
            chi2: 30.0,
            dof: 10,
        },
    };
    assert_eq!(
        r.sentence(),
        format!(
            "{lead}: the positions scatter more than their ± allow, so what the trial did \
             can't be measured. Eight positions in each test can show why."
        )
    );
}

/// With stops still to measure only "Stop here" is held back; every other
/// answer is said (Norm 268 on #3903).
#[test]
fn only_stop_here_waits_for_the_last_stop() {
    let c = Case { se: 0.3, ..BASE };
    let share = c.run(&mut Rng::new(3903)).outcome;
    assert!(matches!(share, Outcome::Share(_)), "{share:?}");
    assert!(share.said_part_way());
    assert!(Outcome::NotSeen.said_part_way());
    assert!(!Outcome::Done.said_part_way());
}
