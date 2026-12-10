use super::*;

/// The cycle the tests run: visit `k` arrives at `85 k` s, settles 20 s,
/// is measured 60 s, then turns for 5 s; even visits are Dial Up, odd
/// ones Crown Down.
const VISIT_S: f64 = 85.0;
const SETTLE_S: f64 = 20.0;
const MEASURE_S: f64 = 60.0;
const VISITS: usize = 400;

fn stretch(k: usize) -> (&'static str, f64, f64) {
    let from = k as f64 * VISIT_S + SETTLE_S;
    (["DU", "CD"][k % 2], from, from + MEASURE_S)
}

fn stretches() -> Vec<(&'static str, f64, f64)> {
    (0..VISITS).map(stretch).collect()
}

/// The amplitude falls 300° to 200° over the run.
fn amp_at(t: f64) -> f64 {
    300.0 - 100.0 * t / (VISITS as f64 * VISIT_S)
}

/// Each position's own rate at amplitude `a`: Dial Up gains 2 s/d per
/// 10° lost, Crown Down loses 1 s/d per 10° from +10.
fn law(position: &str, a: f64) -> f64 {
    match position {
        "DU" => 0.2 * (300.0 - a),
        _ => 10.0 - 0.1 * (300.0 - a),
    }
}

/// A run-down read as `[rate, paired, amp]` on 10 s readings and 2 s
/// windows: each reading lying wholly inside a measured stretch reads its
/// position's law; every other one (the Settle, the turn, and a reading
/// across a stretch's edge) reads a wild +1000 s/d that no curve or walk
/// may take in.
fn run_down() -> [Grid; 3] {
    let span = VISITS as f64 * VISIT_S;
    let grid = |step: f64, f: &dyn Fn(f64, f64) -> f64| Grid {
        t0: 0.0,
        step,
        y: (0..(span / step) as usize)
            .map(|i| f(i as f64 * step, (i + 1) as f64 * step))
            .collect(),
    };
    let rate = grid(10.0, &|a, b| {
        stretches()
            .iter()
            .find(|s| s.1 <= a && b <= s.2)
            .map_or(1000.0, |s| law(s.0, amp_at((a + b) / 2.0)))
    });
    let paired = grid(10.0, &|a, b| amp_at((a + b) / 2.0));
    let amp = grid(2.0, &|a, b| amp_at((a + b) / 2.0));
    [rate, paired, amp]
}

fn read(grids: &[Grid; 3]) -> Vec<PositionIsochronism> {
    let [rate, paired, amp] = grids;
    let noise = vec![0.01; rate.y.len()];
    by_stretches(
        [rate, paired, amp],
        &noise,
        &stretches(),
        &Config::default(),
    )
}

/// Each position's curve follows its own law and no other: two laws
/// stitched into one curve, or the Settle's readings let in, would move
/// its bins off it.
#[test]
fn each_positions_curve_is_read_from_its_own_readings() {
    let read = read(&run_down());
    let names: Vec<(&str, usize)> = read
        .iter()
        .map(|p| (p.position.as_str(), p.visits))
        .collect();
    assert_eq!(names, [("DU", 200), ("CD", 200)]);
    for p in &read {
        let c = p.curve.as_ref().expect("a curve");
        assert!(c.bins.len() >= 40, "{}: {} bins", p.position, c.bins.len());
        for b in &c.bins {
            let want = law(&p.position, b.amplitude_deg);
            assert!(
                (b.rate_s_per_day - want).abs() < 0.15,
                "{} at {}°: {} s/d, law {want}",
                p.position,
                b.amplitude_deg,
                b.rate_s_per_day
            );
        }
    }
}

/// A reading counts only when it lies wholly inside the stretch: one
/// across either edge is masked, as is every reading outside it.
#[test]
fn a_reading_across_a_stretchs_edge_is_masked() {
    let g = Grid {
        t0: 0.0,
        step: 10.0,
        y: (0..10).map(|i| i as f64).collect(),
    };
    let kept = only_in(&g, &[(15.0, 50.0), (70.0, 80.0), (95.0, 200.0)]);
    let finite: Vec<f64> = kept.y.iter().copied().filter(|v| v.is_finite()).collect();
    assert_eq!(finite, [2.0, 3.0, 4.0, 7.0]);
}

/// A walk point is one visit: each visit's six whole readings and thirty
/// windows are its slots, not a 300 s bin's (which would hold one visit
/// and read its coverage as a fifth), and its rate is that visit's own.
#[test]
fn each_visit_is_one_walk_point_counted_against_its_own_stretch() {
    let read = read(&run_down());
    let du = read[0].walk.as_ref().expect("a walk");
    assert_eq!((du.points.len(), du.bin_s), (200, 2.0 * VISIT_S));
    for (j, p) in du.points.iter().enumerate() {
        let (_, from, to) = stretch(2 * j);
        assert!(from < p.t_s && p.t_s < to, "point {j} at {}", p.t_s);
        assert_eq!(
            (p.readings, p.rate_slots, p.amp_windows, p.amp_slots),
            (6, 6, 30, 30)
        );
        assert!(!p.thin);
        assert!((p.rate_s_per_day - law("DU", p.amplitude_deg)).abs() < 0.05);
    }
    // Crown Down's visits start 5 s off the readings' tiling: five whole
    // readings each.
    let cd = read[1].walk.as_ref().unwrap();
    assert!(cd
        .points
        .iter()
        .all(|p| (p.readings, p.rate_slots) == (5, 5)));
    // Merged as every walk is: two visits a point.
    let m = crate::walk::merged(du, 2);
    assert_eq!((m.points.len(), m.bin_s), (100, 4.0 * VISIT_S));
}

/// A visit read from under 60% of its own slots is thin, and from under
/// a tenth of them gives no point, as a base bin does.
#[test]
fn a_visit_is_thin_or_left_out_on_its_own_slots() {
    let mut grids = run_down();
    // Dial Up's first visit (readings 2 to 7) keeps 3 of 6, its second
    // (readings 19 to 24) none.
    grids[0].y[5..8].fill(f64::NAN);
    grids[0].y[19..25].fill(f64::NAN);
    let read = read(&grids);
    let du = read[0].walk.as_ref().unwrap();
    assert_eq!(du.points.len(), 199);
    assert_eq!((du.points[0].readings, du.points[0].thin), (3, true));
    assert!(du.points[1].t_s > stretch(4).1);
}

/// The whole path from a take's beats: the run's visits, in audio
/// seconds, give each position its own curve and walk, in the order
/// first visited; a visit turned away inside its Settle measures
/// nothing, and the last, still open, runs to the take's end.
#[test]
fn a_takes_visits_give_each_position_its_isochronism() {
    let s = crate::scenarios::find("letting-down").unwrap();
    let log = crate::scenarios::beat_log(&s, 1);
    let n = (log.duration_s / VISIT_S) as usize;
    let mut visits: Vec<Visit> = (0..n)
        .map(|k| {
            let from_s = k as f64 * VISIT_S;
            Visit {
                position: ["CR", "DU", "DD"][k % 3].into(),
                from_s,
                measure_from_s: from_s + SETTLE_S,
                to_s: Some(from_s + VISIT_S - 5.0),
            }
        })
        .collect();
    visits[4].to_s = Some(visits[4].from_s + SETTLE_S / 2.0);
    visits.last_mut().unwrap().to_s = None;
    let read = isochronism_by_position(&log, None, &[], &visits, &Config::default());
    let names: Vec<&str> = read.iter().map(|p| p.position.as_str()).collect();
    assert_eq!(names, ["CR", "DU", "DD"]);
    let count = |p: &str| visits.iter().filter(|v| v.position == p).count();
    assert_eq!(read[1].visits, count("DU") - 1);
    for p in &read {
        let w = p.walk.as_ref().expect("a walk");
        for q in &w.points {
            let own = visits.iter().any(|v| {
                v.position == p.position
                    && v.measure_from_s < q.t_s
                    && q.t_s < v.to_s.unwrap_or(log.duration_s)
            });
            assert!(
                own,
                "{} point at {} is in none of its visits",
                p.position, q.t_s
            );
        }
    }
    let last = read
        .iter()
        .find(|p| p.position == visits[n - 1].position)
        .unwrap();
    let end = last.walk.as_ref().unwrap().points.last().unwrap().t_s;
    assert!(
        end > visits[n - 1].measure_from_s,
        "the open visit gave no point"
    );
}
