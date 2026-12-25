//! A stop read twice in one test (a free take's 12H marked again after
//! 3H, 6H and 9H) borrows the noise for its ± from the test's other stops,
//! as a stop read once does (#1624): the time between its two stretches
//! is not a mask that leaves the stops inside it out of its pool (#3069).

use std::sync::atomic::{AtomicUsize, Ordering};
use timegrapher_core::audio::write_wav;
use timegrapher_core::confidence::Reading;
use timegrapher_core::cores::on_every_core;
use timegrapher_core::session::{self, Position, PositionRow};
use timegrapher_core::stream::{analyze_file, BeatLog, StreamConfig};
use timegrapher_core::synth::{generate, SynthConfig};

/// The free take of #3069: 12H, 3H, 6H, 9H, then 12H again, each marked
/// for 36 s and read for its last 16 s once the 20 s settle is over.
fn stops(again: Position) -> Vec<(Position, f64, f64)> {
    [
        Position::H12,
        Position::H3,
        Position::H6,
        Position::H9,
        again,
    ]
    .iter()
    .enumerate()
    .map(|(i, &p)| {
        let a = 20.0 + 36.0 * i as f64;
        (p, a, a + 16.0)
    })
    .collect()
}

/// Where a hand mask is put: inside 12H's first visit and inside 6H.
const MASKS: [(f64, f64); 2] = [(24.0, 27.0), (96.0, 99.0)];

/// A steady synthetic watch, `seed`'s noise, over the five stops; with
/// `bumped`, knocked about inside [`MASKS`], its amplitude swung from
/// 140° to 260° there, as a stretch is masked by hand to leave out.
fn take(seed: u64, bumped: bool) -> BeatLog {
    take_of(seed, bumped, 200.0)
}

/// [`take`], `duration_s` long.
fn take_of(seed: u64, bumped: bool, duration_s: f64) -> BeatLog {
    static TAKES: AtomicUsize = AtomicUsize::new(0);
    let cfg = SynthConfig {
        duration_s,
        beat_error_ms: 0.6,
        snr_db: 26.0,
        seed,
        ..Default::default()
    };
    let path = std::env::temp_dir().join(format!(
        "otg-twice-{}-{}.wav",
        std::process::id(),
        TAKES.fetch_add(1, Ordering::Relaxed)
    ));
    let amp = |t: f64| {
        let knocked = bumped && MASKS.iter().any(|&(a, b)| t >= a && t < b);
        if knocked {
            200.0 + 60.0 * (t * 1.7).sin()
        } else {
            280.0
        }
    };
    write_wav(&path, &generate(&cfg, amp, |_| 0.0)).unwrap();
    let log = analyze_file(&path, &StreamConfig::default(), |_| {}).unwrap();
    std::fs::remove_file(&path).ok();
    log
}

/// The rows the Dynamic Poise pane reads ([`session::position_rows`] over
/// [`Position::UPRIGHT`]), the take's hand masks `masked`; the last stop
/// is `again`.
fn rows(log: &BeatLog, masked: &[(f64, f64)], again: Position) -> Vec<PositionRow> {
    session::position_rows(
        &Position::UPRIGHT,
        (log, None, &[], masked),
        &[],
        &stops(again),
        session::POSITION_MIN_S,
    )
}

/// The amplitude and beat error ±s of `p`'s row.
fn pms(rows: &[PositionRow], p: Position) -> (Reading, Reading, f64, f64) {
    let m = rows
        .iter()
        .find(|r| r.position == p)
        .and_then(|r| r.measurement.as_ref())
        .expect("read");
    let c = m.confidence.expect("a watch heard");
    (
        c.amplitude,
        c.beat_error,
        m.amplitude_deg.unwrap(),
        m.beat_error_unlock_ms.unwrap(),
    )
}

/// 12H read twice, 16 s each time, keeps its amplitude and beat error ±
/// (Walter on #3069): its 16 values borrow their noise from the test's
/// stops, as each stop read once does. Read apart, each visit has both.
#[test]
fn a_stop_read_twice_keeps_its_pm() {
    let log = take(3069, false);
    let apart = rows(&log, &[], Position::H10h30);
    for p in [Position::H12, Position::H10h30] {
        let (amp, beat_error, ..) = pms(&apart, p);
        assert!(amp.se.is_some() && beat_error.se.is_some(), "{p:?} apart");
    }
    let twice = rows(&log, &[], Position::H12);
    let (amp, beat_error, ..) = pms(&twice, Position::H12);
    assert!(amp.se.is_some(), "{amp:?}");
    assert!(beat_error.se.is_some(), "{beat_error:?}");
}

/// Seeded runs of the take on a steady watch (math standards: a ± gets a
/// seeded run on null and gapped data), with no masks and with a mask
/// inside 12H's first visit and one inside 6H over a knock: every stop read keeps both
/// ±s, and 12H's figures read twice fall within 1.96 ± of their centre
/// over the seeds in at least 10 of 12 (about 95% each).
///
/// A knock masked by hand stays out of every stop's ± (#1624): with
/// [`MASKS`] over a knock, each row's amplitude and beat error ± are
/// within 15% of the same take's with no knock, seeds 1 to 6. A pool cut
/// by no masks at all reads the knock and widens the 3H, 6H and 9H ±s by
/// up to 83%.
///
/// Both checks read the same 24 takes (seeds 1 to 12, steady and
/// knocked), each made and analysed once, side by side (Norm on #3212).
#[test]
fn a_stop_read_twice_covers_on_null_and_gapped_seeds() {
    let cases: Vec<(u64, bool)> = (1..=12u64)
        .flat_map(|seed| [(seed, false), (seed, true)])
        .collect();
    let logs = on_every_core(&cases, |&(seed, bumped)| take(seed, bumped));
    let log = |seed: u64, bumped: bool| {
        let i = cases.iter().position(|&c| c == (seed, bumped)).unwrap();
        &logs[i]
    };
    for masked in [vec![], MASKS.to_vec()] {
        let mut read = Vec::new();
        for seed in 1..=12u64 {
            let twice = rows(log(seed, !masked.is_empty()), &masked, Position::H12);
            for r in &twice {
                let Some(m) = &r.measurement else { continue };
                let c = m.confidence.expect("a watch heard");
                assert!(c.amplitude.se.is_some(), "{seed} {:?} {c:?}", r.position);
                assert!(c.beat_error.se.is_some(), "{seed} {:?} {c:?}", r.position);
            }
            let (amp, beat_error, a, b) = pms(&twice, Position::H12);
            read.push([(a, amp.se.unwrap()), (b, beat_error.se.unwrap())]);
        }
        for figure in 0..2 {
            let centre = read.iter().map(|r| r[figure].0).sum::<f64>() / read.len() as f64;
            let within = read
                .iter()
                .filter(|r| ((r[figure].0 - centre) / r[figure].1).abs() <= 1.96)
                .count();
            assert!(
                within >= 10,
                "{} masks, figure {figure}: {within} of 12",
                masked.len()
            );
        }
    }
    for seed in 1..=6u64 {
        let quiet = rows(log(seed, false), &MASKS, Position::H12);
        let knocked = rows(log(seed, true), &MASKS, Position::H12);
        for p in [Position::H12, Position::H3, Position::H6, Position::H9] {
            let (a, b, ..) = pms(&quiet, p);
            let (c, d, ..) = pms(&knocked, p);
            for (q, k) in [(a.se, c.se), (b.se, d.se)] {
                let (q, k) = (q.expect("a ±"), k.expect("a ±"));
                assert!(k <= 1.15 * q, "{seed} {p:?}: {k} vs {q}");
            }
        }
    }
}

/// The Positions pane's This Take row reads by the same rule
/// ([`session::positions_table`]): the six positions, dial up marked
/// again after the other five, keeps its amplitude and beat error ±.
#[test]
fn a_position_read_twice_in_the_table_keeps_its_pm() {
    let log = take_of(3069, false, 260.0);
    let order = [Position::ALL.as_slice(), &[Position::CH]].concat();
    let stretches: Vec<(Position, f64, f64)> = order
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let a = 20.0 + 36.0 * i as f64;
            (p, a, a + 16.0)
        })
        .collect();
    let table = session::positions_table(
        (&log, None, &[], &[]),
        &[],
        &stretches,
        session::POSITION_MIN_S,
    );
    let (amp, beat_error, ..) = pms(&table.rows, Position::CH);
    assert!(amp.se.is_some(), "{amp:?}");
    assert!(beat_error.se.is_some(), "{beat_error:?}");
}

/// The rate's pool is cut as the amplitude's is (Vernon on #3123): 12H
/// read twice borrows as many rate values as 3H, read once, does; and
/// with [`MASKS`], every row's pool holds fewer than with none, as the
/// masked windows are left out of it.
#[test]
fn a_stop_read_twice_borrows_its_rate_noise_as_a_stop_read_once() {
    let log = take(3069, false);
    let pool = |masked: &[(f64, f64)], p: Position| {
        let rows = rows(&log, masked, Position::H12);
        let m = rows
            .iter()
            .find(|r| r.position == p)
            .and_then(|r| r.measurement.as_ref())
            .expect("read");
        m.confidence.expect("a watch heard").rate_pool_values
    };
    assert_eq!(pool(&[], Position::H12), pool(&[], Position::H3));
    for p in [Position::H12, Position::H3, Position::H6, Position::H9] {
        let (with, without) = (pool(&MASKS, p), pool(&[], p));
        assert!(
            with < without,
            "{p:?}: {with} with masks, {without} without"
        );
    }
}
