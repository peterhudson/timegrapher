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
    // readings each, and 29 whole 2 s windows: the window across the
    // Settle's end (104 s to 106 s on the first) is not counted.
    let cd = read[1].walk.as_ref().unwrap();
    assert!(cd
        .points
        .iter()
        .all(|p| (p.readings, p.rate_slots, p.amp_windows, p.amp_slots) == (5, 5, 29, 29)));
    // Merged as every walk is: two visits a point.
    let m = crate::walk::merged(du, 2);
    assert_eq!((m.points.len(), m.bin_s), (100, 4.0 * VISIT_S));
}

/// Each point's hours count the time left out before it, as the curve's
/// do ([`Config::time_out`], Norm 263 on #3926).
#[test]
fn a_positions_walk_counts_the_time_left_out() {
    let [rate, paired, amp] = run_down();
    let noise = vec![0.01; rate.y.len()];
    let from = 10.0 * VISIT_S;
    let at = |time_out| {
        let cfg = Config {
            time_out,
            ..Default::default()
        };
        let read = by_stretches([&rate, &paired, &amp], &noise, &stretches(), &cfg);
        let points = |p: &PositionIsochronism| p.walk.clone().unwrap().points;
        read.iter().flat_map(points).map(|p| p.t_s).collect()
    };
    let (read, take): (Vec<f64>, Vec<f64>) = (at(Vec::new()), at(vec![(from, 3600.0)]));
    let want: Vec<f64> = (read.iter())
        .map(|&t| if t < from { t } else { t + 3600.0 })
        .collect();
    assert_eq!(take, want);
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

/// Visits of the `letting-down` scenario's take `log`: Crown Right, Dial
/// Up and Dial Down in turn, one visit (Dial Up's second) turned away
/// inside its Settle, the last still open.
fn letting_down_visits(log: &BeatLog) -> Vec<Visit> {
    let n = (log.duration_s / VISIT_S) as usize;
    let mut visits: Vec<Visit> = (0..n)
        .map(|k| {
            let from_s = k as f64 * VISIT_S;
            Visit {
                position: ["CR", "DU", "DD"][k % 3].into(),
                from_s,
                measure_from_s: from_s + SETTLE_S,
                to_s: Some(from_s + VISIT_S - 5.0),
                held: Vec::new(),
                left_out: None,
            }
        })
        .collect();
    visits[4].to_s = Some(visits[4].from_s + SETTLE_S / 2.0);
    visits.last_mut().unwrap().to_s = None;
    visits
}

/// Each walk point of `read` lies inside one of its own position's
/// measured stretches on true time, with `breaks`' gaps added.
fn points_in_own_visits(
    read: &[PositionIsochronism],
    visits: &[Visit],
    breaks: &[crate::breaks::Break],
    end_s: f64,
) {
    let t = |a: f64| crate::clean::true_time(None, breaks, a);
    for p in read {
        let w = p.walk.as_ref().expect("a walk");
        for q in &w.points {
            let own = visits.iter().any(|v| {
                v.position == p.position
                    && t(v.measure_from_s) < q.t_s
                    && q.t_s < t(v.to_s.unwrap_or(end_s))
            });
            assert!(
                own,
                "{} point at {} is in none of its visits",
                p.position, q.t_s
            );
        }
    }
}

/// The whole path from a take's beats: the run's visits, in audio
/// seconds, give each position its own curve and walk, in the order
/// first measured; a visit turned away inside its Settle measures
/// nothing, and the last, still open, runs to the take's end.
#[test]
fn a_takes_visits_give_each_position_its_isochronism() {
    let s = crate::scenarios::find("letting-down").unwrap();
    let log = crate::scenarios::beat_log(&s, 1);
    let visits = letting_down_visits(&log);
    let n = visits.len();
    let read = isochronism_by_position(&log, None, &[], &visits, &Config::default());
    let names: Vec<&str> = read.iter().map(|p| p.position.as_str()).collect();
    assert_eq!(names, ["CR", "DU", "DD"]);
    let count = |p: &str| visits.iter().filter(|v| v.position == p).count();
    assert_eq!(read[1].visits, count("DU") - 1);
    points_in_own_visits(&read, &visits, &[], log.duration_s);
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

/// Visits are kept in audio seconds and the readings lie on true time:
/// after a break of 600 s every later stretch sits 600 s later, and each
/// walk point still falls inside its own visit there. Left on audio time,
/// the stretches would sit 600 s early, over other visits' readings.
#[test]
fn visits_are_read_on_true_time_across_a_break() {
    let s = crate::scenarios::find("letting-down").unwrap();
    let log = crate::scenarios::beat_log(&s, 1);
    let visits = letting_down_visits(&log);
    let breaks = [crate::breaks::Break {
        audio_s: 10.0 * VISIT_S,
        gap_s: 600.0,
    }];
    let read = isochronism_by_position(&log, None, &breaks, &visits, &Config::default());
    assert_eq!(read.len(), 3);
    let after = |p: &PositionIsochronism| {
        let w = p.walk.as_ref().unwrap();
        w.points
            .iter()
            .filter(|q| q.t_s > 10.0 * VISIT_S + 600.0)
            .count()
    };
    assert!(
        read.iter().all(|p| after(p) > 0),
        "no point after the break"
    );
    points_in_own_visits(&read, &visits, &breaks, log.duration_s);
}

/// A visit whose measured stretch holds no reading (one that began after
/// the watch stopped, or a stretch no reading hears) is not counted, so
/// the count is the same live and opened (Walter 215 on #3163).
#[test]
fn a_visit_with_no_reading_is_not_counted() {
    let mut grids = run_down();
    // Visit 3 (Crown Down) heard nothing: every reading in it gone.
    let (_, from, to) = stretch(3);
    for i in cells_in(&grids[0], from, to) {
        grids[0].y[i as usize] = f64::NAN;
    }
    let read = read(&grids);
    let cd = read.iter().find(|p| p.position == "CD").unwrap();
    assert_eq!(cd.visits, 199);
    let du = read.iter().find(|p| p.position == "DU").unwrap();
    assert_eq!(du.visits, 200);
}

/// A visit left out gives its position no curve point, walk point or
/// visit: as if the run had never made it (Norm 262 on #3415).
#[test]
fn a_visit_left_out_is_in_no_positions_isochronism() {
    let s = crate::scenarios::find("letting-down").unwrap();
    let log = crate::scenarios::beat_log(&s, 1);
    let mut visits = letting_down_visits(&log);
    // Compared as printed: a figure not read is NaN, equal to nothing.
    let read = |v: &[Visit]| {
        let r = isochronism_by_position(&log, None, &[], v, &Config::default());
        format!("{r:?}")
    };
    let all = read(&visits);
    let mut without = visits.clone();
    without.remove(5);
    visits[5].left_out = Some(crate::power_reserve::LeftOut::Moved);
    let left = read(&visits);
    assert_eq!(left, read(&without));
    assert_ne!(left, all);
}
