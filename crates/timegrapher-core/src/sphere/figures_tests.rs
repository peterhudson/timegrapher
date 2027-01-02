use super::super::tests::LISTS;
use super::super::{SPHERE_26, SPHERE_50};
use super::*;
use crate::synth::Rng;

/// The second run of the fifty positions article
/// (opentimegrapher.org/blog/2027-01-01-fifty-positions), as published in
/// its readings.csv: one real watch, 187 readings of 60 s.
const ARTICLE: &str = include_str!("../../tests/fixtures/sphere_50_run.csv");

/// The article's readings on [`SPHERE_50`], each by the position nearest
/// the side it gives.
pub(crate) fn article() -> Vec<Reading> {
    let sides = SPHERE_50.sides();
    ARTICLE
        .lines()
        .skip(1)
        .map(|line| {
            let v: Vec<f64> = line.split(',').map(|x| x.parse().unwrap()).collect();
            let side = [v[3], v[4], v[5]];
            let position = (0..sides.len())
                .max_by(|&a, &b| dot(sides[a], side).total_cmp(&dot(sides[b], side)))
                .unwrap();
            assert!(dot(sides[position], side) > 0.99999, "{line}");
            Reading {
                position,
                at_s: v[6],
                rate_s_per_day: v[7],
            }
        })
        .collect()
}

/// The first `n` of each position's readings, as this test makes them.
fn first_visits(readings: &[Reading], n: usize) -> Vec<Reading> {
    let mut seen = [0; 100];
    readings
        .iter()
        .filter(|r| {
            seen[r.position] += 1;
            seen[r.position] <= n
        })
        .copied()
        .collect()
}

/// Two rounds of `list`, 91 s from one reading to the next, of a watch
/// whose rate is `rate` of the side that faces up and the hours from the
/// middle of the test.
pub(crate) fn two_rounds(
    list: &SphereList,
    mut rate: impl FnMut([f64; 3], f64) -> f64,
) -> Vec<Reading> {
    let sides = list.sides();
    let n = sides.len();
    (0..n)
        .chain(list.second_round().iter().copied())
        .enumerate()
        .map(|(stop, position)| {
            let at_s = 91.0 * stop as f64;
            let h = (at_s - 91.0 * (2 * n - 1) as f64 / 2.0) / HOUR_S;
            Reading {
                position,
                at_s,
                rate_s_per_day: rate(sides[position], h),
            }
        })
        .collect()
}

fn close(got: f64, want: f64, within: f64) {
    assert!((got - want).abs() < within, "{got} for {want}");
}

/// A made-up watch's pattern, s/d; it averages 8 over the sphere.
pub(crate) fn pattern([x, y, z]: [f64; 3]) -> f64 {
    8.0 + 2.0 * x + 3.0 * y - z + 4.0 * (x * y)
}

/// A made-up watch gives its pattern and its drift back, with nothing of
/// the drift left in any position, in every list.
#[test]
fn a_made_up_watch_gives_its_pattern_and_drift_back() {
    for list in LISTS {
        let f = list.figures(&two_rounds(list, |side, h| pattern(side) + 0.8 * h));
        close(f.drift.unwrap().per_hour, 0.8, 1e-9);
        for (p, side) in f.positions.iter().zip(list.sides()) {
            close(p.unwrap().rate_s_per_day, pattern(side), 1e-9);
        }
        close(f.sphere.unwrap(), 8.0, 0.1);
        // The six come in opposite pairs, where only 8 is left.
        close(f.usual_six.unwrap(), 8.0, 1e-9);
    }
}

/// The article's watch. All its readings give the article's figures
/// without the amplitude correction. The first two visits to each, taken
/// to their own middle, 47 minutes before the whole run's, are 0.7 s/d
/// slower by the drift; 3 positions then go a third time.
#[test]
fn the_article_s_watch_reads_as_published() {
    let all = article();
    let f = SPHERE_50.figures(&all);
    let drift = f.drift.unwrap();
    close(drift.per_hour, 0.83, 0.005);
    close(drift.se, 0.10, 0.005);
    close(f.sphere.unwrap(), 9.33, 0.02);
    close(f.usual_six.unwrap(), 10.55, 0.01);

    let two = first_visits(&all, 2);
    let f = SPHERE_50.figures(&two);
    close(f.drift.unwrap().per_hour, 0.90, 0.005);
    close(f.sphere.unwrap(), 8.69, 0.02);
    close(f.usual_six.unwrap(), 10.31, 0.01);
    for p in &f.positions {
        close(p.unwrap().se.unwrap(), 1.28, 0.01);
    }
    assert_eq!(SPHERE_50.third_visits(&two).len(), 3);
}

/// Two rounds of an even watch, with the rates of some visits moved.
fn even_but(moved: &[(usize, f64)]) -> Vec<Reading> {
    let mut rng = Rng::new(3064);
    let mut readings = two_rounds(&SPHERE_26, |_, h| 5.0 + 3.0 * h + 0.2 * rng.normal());
    for &(position, by) in moved {
        // The visit in round 2.
        let last = readings.iter().rposition(|r| r.position == position);
        readings[last.unwrap()].rate_s_per_day += by;
    }
    readings
}

const NONE: [usize; 0] = [];

/// A third visit goes to a position whose two rates are far apart, once
/// the drift is off, and to one read fewer than twice; never for under
/// 1 s/d, however steady the watch.
#[test]
fn a_third_visit_goes_where_two_differ_or_one_is_missing() {
    assert_eq!(SPHERE_26.third_visits(&even_but(&[])), NONE);
    assert_eq!(
        SPHERE_26.third_visits(&even_but(&[(7, 3.0), (20, -3.0)])),
        [7, 20]
    );
    let steady = two_rounds(&SPHERE_26, |_, _| 5.0);
    let moved = |by: f64| {
        let mut r = steady.clone();
        r[4].rate_s_per_day += by;
        SPHERE_26.third_visits(&r)
    };
    assert_eq!(moved(0.9), NONE);
    assert_eq!(moved(1.2), [4]);
    // 9 missed in round 2, 11 in both.
    let mut missed = even_but(&[]);
    missed.retain(|r| r.position != 11);
    let last = missed.iter().rposition(|r| r.position == 9).unwrap();
    missed.remove(last);
    assert_eq!(SPHERE_26.third_visits(&missed), [9, 11]);
    // All three readings count the same, the far one too.
    let mut third = steady;
    third.push(Reading {
        position: 4,
        at_s: 91.0 * third.len() as f64,
        rate_s_per_day: 8.0,
    });
    let f = SPHERE_26.figures(&third);
    close(f.positions[4].unwrap().rate_s_per_day, 6.0, 0.1);
}

/// With nine positions read twice there is no drift and no ±, and the
/// rates stand as read; with ten there are both.
#[test]
fn the_drift_and_the_se_need_ten_positions_read_twice() {
    let all = two_rounds(&SPHERE_26, |side, h| pattern(side) + 0.8 * h);
    let nine = SPHERE_26.figures(&all[..26 + 9]);
    assert!(nine.drift.is_none());
    assert!(nine.positions.iter().all(|p| p.unwrap().se.is_none()));
    close(
        nine.positions[25].unwrap().rate_s_per_day,
        all[25].rate_s_per_day,
        1e-9,
    );
    // Two rates far apart send none round again without a drift.
    let mut apart = all[..26 + 9].to_vec();
    apart[26].rate_s_per_day += 20.0;
    assert_eq!(SPHERE_26.third_visits(&apart).len(), 26 - 9);
    let ten = SPHERE_26.figures(&all[..26 + 10]);
    close(ten.drift.unwrap().per_hour, 0.8, 1e-9);
    assert!(ten.positions.iter().all(|p| p.unwrap().se.is_some()));
}

/// A position's ± is the spread of one reading over the square root of its
/// own readings. The spread is of what the positions and the drift leave,
/// over the readings less one for each of those.
#[test]
fn a_position_s_se_goes_by_its_own_readings() {
    let mut r = even_but(&[]);
    // One reading of 0, three of 1, and two of each of the rest.
    let last = r.iter().rposition(|r| r.position == 0).unwrap();
    r.remove(last);
    let at_s = r.last().unwrap().at_s + 91.0;
    let rate_s_per_day = r[1].rate_s_per_day + 3.0;
    r.push(Reading {
        position: 1,
        at_s,
        rate_s_per_day,
    });
    let f = SPHERE_26.figures(&r);
    let middle = mean_of(r.iter().map(|r| r.at_s)).unwrap();
    let left: f64 = (r.iter())
        .map(|r| {
            let drift = f.drift.unwrap().per_hour * (r.at_s - middle) / HOUR_S;
            r.rate_s_per_day - drift - f.positions[r.position].unwrap().rate_s_per_day
        })
        .map(|off| off * off)
        .sum();
    let spread = (left / (52 - 26 - 1) as f64).sqrt();
    for (i, visits) in [(0, 1.0), (1, 3.0), (2, 2.0), (25, 2.0)] {
        let se = f.positions[i].unwrap().se.unwrap();
        close(se, spread / f64::sqrt(visits), 1e-9);
    }
}

/// The usual six are only those, also on the 26, which has all ten.
#[test]
fn the_usual_six_leave_the_other_named_positions_out() {
    for list in LISTS {
        // Fast only with a corner of the case down.
        let corner = |[x, y, _]: [f64; 3], _| 5.0 + 40.0 * (x * y).powi(2);
        let f = list.figures(&two_rounds(list, corner));
        close(f.usual_six.unwrap(), 5.0, 1e-9);
    }
}

/// The average over the sphere is given from nine positions in ten; the
/// neighbours of those missing take their tiles over.
#[test]
fn the_average_over_the_sphere_stands_a_few_missing() {
    assert_eq!([26, 50, 100].map(needed), [24, 45, 90]);
    for list in LISTS {
        let all = two_rounds(list, |side, _| pattern(side));
        let n = list.sides().len();
        // The fastest positions, all on one side.
        let mut by_rate: Vec<usize> = (0..n).collect();
        by_rate.sort_by(|&a, &b| all[b].rate_s_per_day.total_cmp(&all[a].rate_s_per_day));
        let without = |gone: usize| {
            let gone = &by_rate[..gone];
            let read: Vec<Reading> = all
                .iter()
                .filter(|r| !gone.contains(&r.position))
                .copied()
                .collect();
            list.figures(&read)
        };
        let f = without(n - needed(n));
        // Dropped with their shares, they would move it further.
        close(f.sphere.unwrap(), 8.0, 0.35);
        assert!(f.positions[by_rate[0]].is_none());
        let f = without(n - needed(n) + 1);
        assert!(f.sphere.is_none() && f.middle.is_some());
    }
    let mut five = two_rounds(&SPHERE_50, |side, _| pattern(side));
    five.retain(|r| r.position != 0);
    let f = SPHERE_50.figures(&five);
    assert!(f.usual_six.is_none() && f.sphere.is_some());
    let none = SPHERE_50.figures(&[]);
    assert!(none.middle.is_none() && none.largest_difference.is_none());
    let one = SPHERE_50.figures(&five[..1]);
    assert!(one.middle.is_some() && one.largest_difference.is_none());
    assert!(SPHERE_50.fill(&none).is_none());
}

/// On the article's run the fill passes through each position's rate and
/// stays within 0.2 s/d of the fastest and the slowest (math ruling on
/// #3064), and a position left out is filled from those around it.
#[test]
fn the_fill_goes_through_the_positions_and_little_past_them() {
    let f = SPHERE_50.figures(&article());
    let fill = SPHERE_50.fill(&f).unwrap();
    let rates: Vec<f64> = f
        .positions
        .iter()
        .map(|p| p.unwrap().rate_s_per_day)
        .collect();
    for (rate, side) in rates.iter().zip(SPHERE_50.sides()) {
        close(fill.at(side), *rate, 1e-3);
    }
    let (slowest, fastest) = rates
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &r| (lo.min(r), hi.max(r)));
    close(f.largest_difference.unwrap(), fastest - slowest, 1e-9);
    let mut rng = Rng::new(50);
    for _ in 0..20_000 {
        let at = fill.at(rng_side(&mut rng));
        assert!(at > slowest - 0.2 && at < fastest + 0.2, "{at}");
    }
    // One left out at a time, the ruling's 2.0 s/d.
    let mut miss = 0.0;
    for (i, side) in SPHERE_50.sides().into_iter().enumerate() {
        let mut others = f.clone();
        others.positions[i] = None;
        miss += (SPHERE_50.fill(&others).unwrap().at(side) - rates[i]).powi(2) / 50.0;
    }
    close(miss.sqrt(), 2.0, 0.1);
}

fn rng_side(rng: &mut Rng) -> [f64; 3] {
    let v = [rng.normal(), rng.normal(), rng.normal()];
    let size = dot(v, v).sqrt();
    v.map(|x| x / size)
}

/// The colours' ends: the furthest rate, rounded up, but never closer than
/// 5 s/d before there is a ±, or five ± after.
#[test]
fn the_colour_scale_is_never_nearer_than_noise_reaches() {
    assert_eq!(SPHERE_50.figures(&article()).scale, 8.0);
    let all = two_rounds(&SPHERE_26, |_, _| 5.0);
    assert_eq!(SPHERE_26.figures(&all[..26]).scale, 5.0);
    // A perfectly even watch still has a scale.
    assert_eq!(SPHERE_26.figures(&all).scale, 1.0);
    let noisy = SPHERE_26.figures(&even_but(&[(7, 3.0), (20, -3.0)]));
    let se = noisy.positions[0].unwrap().se.unwrap();
    assert_eq!(noisy.scale, (5.0 * se).ceil());
    // One side 9 s/d fast.
    let far = two_rounds(&SPHERE_26, |[_, y, _], _| 5.0 + 9.3 * y);
    assert_eq!(SPHERE_26.figures(&far).scale, 10.0);
}

/// The ± hold the true figure about as often as one standard error should,
/// 68 times in 100: on steady watches that differ only by noise, and with
/// one visit in six not read and the third visits made.
#[test]
fn the_ses_hold_the_true_figures() {
    const DRIFT: f64 = 0.9;
    const NOISE: f64 = 1.5;
    let mut rng = Rng::new(20_270_102);
    for missed in [0.0, 1.0 / 6.0] {
        let (mut rates, mut drifts) = (Vec::new(), Vec::new());
        for _ in 0..200 {
            let mut r = two_rounds(&SPHERE_26, |_, h| DRIFT * h + NOISE * rng.normal());
            let middle = mean_of(r.iter().map(|r| r.at_s)).unwrap();
            let at = |at_s: f64| DRIFT * (at_s - middle) / HOUR_S;
            r.retain(|_| rng.next_f64() >= missed);
            if missed > 0.0 {
                for position in SPHERE_26.third_visits(&r) {
                    let at_s = r.last().unwrap().at_s + 91.0;
                    r.push(Reading {
                        position,
                        at_s,
                        rate_s_per_day: at(at_s) + NOISE * rng.normal(),
                    });
                }
            }
            let truth = at(mean_of(r.iter().map(|r| r.at_s)).unwrap());
            let f = SPHERE_26.figures(&r);
            let d = f.drift.unwrap();
            drifts.push((d.per_hour - DRIFT).abs() < d.se);
            for p in f.positions.iter().flatten() {
                rates.push((p.rate_s_per_day - truth).abs() < p.se.unwrap());
            }
        }
        let held = |v: &[bool]| 100.0 * v.iter().filter(|&&h| h).count() as f64 / v.len() as f64;
        close(held(&drifts), 68.0, 10.0);
        close(held(&rates), 68.0, 4.0);
    }
}
