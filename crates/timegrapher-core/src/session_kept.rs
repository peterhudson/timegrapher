//! What a take's table, read again every second while listening, keeps from
//! one reading to the next, so that it fits only the sound heard since
//! (#4759). Part of [`crate::session`].

use super::session_aggregates::position_rows_kept;
use super::*;
use crate::timing::TimingFit;
use std::cell::RefCell;
use std::collections::HashMap;

/// The fits of a take's scatter windows ([`scatter_windows`]), each kept for
/// as long as the window's beats stay the same: a fit rests on them, the beat
/// rate and the window's start alone. New for each take; one kept over from
/// another take gives nothing wrong, as its beats differ.
#[derive(Debug, Default)]
pub struct KeptFits(RefCell<Kept>);

#[derive(Debug, Default)]
struct Kept {
    bph: u32,
    /// The whole take's beats on true time, as last read.
    beats: Vec<Beat>,
    /// Each window's fit over `beats`, by the bits of its start.
    fits: HashMap<u64, Option<TimingFit>>,
    /// How many windows were fitted, kept or not.
    #[cfg(test)]
    fitted: std::cell::Cell<usize>,
}

/// Whether `a` and `b` are the same beats, to the bit.
fn same_beats(a: &[Beat], b: &[Beat]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_beat(a, b))
}

fn same_beat(a: &Beat, b: &Beat) -> bool {
    let bits = |x: &Beat| (x.index, x.time.to_bits(), x.quality.to_bits());
    bits(a) == bits(b)
}

impl KeptFits {
    /// Keep only the fits that hold for `beats`, the take's on true time and
    /// in order, at `bph`: those of the windows that end before the first beat
    /// that is not as it was.
    fn follow(&self, beats: Vec<Beat>, bph: u32) {
        let mut kept = self.0.borrow_mut();
        let same = (kept.beats.iter().zip(&beats)).take_while(|(a, b)| same_beat(a, b));
        let n = same.count();
        let first = |v: &[Beat]| v.get(n).map_or(f64::INFINITY, |b| b.time);
        let until = first(&kept.beats).min(first(&beats));
        if kept.bph == bph {
            let ends = |start: &u64| f64::from_bits(*start) + RATE_WINDOW_S;
            kept.fits.retain(|start, _| ends(start) <= until);
        } else {
            kept.fits.clear();
        }
        (kept.bph, kept.beats) = (bph, beats);
    }

    /// The fit of the scatter window from `start_s` over its `beats`, as
    /// [`timing::window_fit`] gives it: the one kept, else fitted now. One
    /// whose beats are not the take's own there (some masked) is not kept.
    pub(super) fn fit(&self, beats: &[Beat], bph: u32, start_s: f64) -> Option<TimingFit> {
        let kept = &mut *self.0.borrow_mut();
        let fitted = || {
            #[cfg(test)]
            kept.fitted.set(kept.fitted.get() + 1);
            timing::window_fit(beats, bph, start_s + RATE_WINDOW_S / 2.0)
        };
        let at = |t: f64| kept.beats.partition_point(|b| b.time < t);
        let own = &kept.beats[at(start_s)..at(start_s + RATE_WINDOW_S)];
        if kept.bph != bph || !same_beats(own, beats) {
            return fitted();
        }
        *(kept.fits.entry(start_s.to_bits())).or_insert_with(fitted)
    }
}

/// A take's Positions Test table and its eight upright stops' rows
/// ([`Position::UPRIGHT`]), as [`positions_table`] and [`position_rows`] read
/// them, each position once: what the app's This Take table and its Dynamic
/// Poise pane show, read again every second while listening. `kept` holds
/// the window fits of the last reading. The one difference is that the two
/// levels are not looked for ([`Measurement::amplitude_states`],
/// [`Measurement::rate_states`] hold none): no table shows them, and they
/// took longer than all the rest (#4759). A Positions Test table shown
/// anywhere is read by this; [`positions_table`] is the whole reading it is
/// held against.
pub fn take_tables(
    take: TakeRead<'_>,
    recordings: &[Recording],
    stretches: &[(Position, f64, f64)],
    min_s: f64,
    kept: &KeptFits,
) -> (PositionsTable, Vec<PositionRow>) {
    let (log, clock, breaks, _) = take;
    kept.follow(Cuts::new(clock, breaks, &[]).beats(&log.beats), log.bph);
    let over = &Position::TEN;
    let mut six = position_rows_kept(over, take, recordings, stretches, min_s, Some(kept));
    let upright = (Position::UPRIGHT.iter())
        .filter_map(|p| six.iter().find(|r| r.position == *p).cloned())
        .collect();
    six.truncate(Position::ALL.len());
    (PositionsTable::of(six), upright)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{generate, SynthConfig};

    /// 150 s of a watch whose rate wanders, so that no two windows fit alike.
    fn wandering() -> BeatLog {
        let cfg = SynthConfig {
            duration_s: 150.0,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |t| 20.0 * (t / 17.0).sin());
        let stream = crate::stream::StreamConfig::default();
        crate::stream::analyze_samples(&audio.samples, cfg.sample_rate, &stream)
    }

    /// `log` as it was once `end_s` had been heard.
    fn heard_to(log: &BeatLog, end_s: f64) -> BeatLog {
        let mut log = log.clone();
        log.beats.retain(|b| b.time < end_s);
        log.amplitude_windows.retain(|w| w.end_s <= end_s);
        log.duration_s = end_s;
        log
    }

    /// Dial up to 60 s, then 9 o'clock up, then half past seven up from 110 s.
    fn stops(end_s: f64) -> Vec<(Position, f64, f64)> {
        [
            (Position::CH, 0.0, 60.0),
            (Position::H9, 65.0, 105.0),
            (Position::H7h30, 110.0, f64::INFINITY),
        ]
        .into_iter()
        .filter(|s| s.1 < end_s)
        .map(|(p, a, b)| (p, a, b.min(end_s)))
        .collect()
    }

    /// Every figure of `rows` to the last digit, but for the two levels.
    fn figures(rows: &[PositionRow]) -> String {
        let mut rows = rows.to_vec();
        for m in rows.iter_mut().filter_map(|r| r.measurement.as_mut()) {
            (m.amplitude_states, m.rate_states) = (no_states(), no_states());
        }
        format!("{rows:?}")
    }

    /// The table of `take` from `kept`, held against each position read whole.
    fn as_whole(take: TakeRead<'_>, kept: &KeptFits, why: &str) -> usize {
        let stops = stops(take.0.duration_s);
        let before = kept.0.borrow().fitted.get();
        let (t, upright) = take_tables(take, &[], &stops, POSITION_MIN_S, kept);
        let whole = positions_table(take, &[], &stops, POSITION_MIN_S);
        assert_eq!(figures(&t.rows), figures(&whole.rows), "{why}");
        assert_eq!(
            format!("{:?}", t.indices),
            format!("{:?}", whole.indices),
            "{why}"
        );
        let whole = position_rows(&Position::UPRIGHT, take, &[], &stops, POSITION_MIN_S);
        assert_eq!(figures(&upright), figures(&whole), "{why}");
        kept.0.borrow().fitted.get() - before
    }

    /// While listening, a table read again fits only the windows of the sound
    /// since the last, however long the take, and its figures are the whole
    /// reading's to the last digit (#4759): after a second more, a move, a
    /// mask, a pause, another clock, another beat rate, and another take.
    #[test]
    fn a_table_read_again_fits_only_the_new_sound_and_reads_the_same() {
        let log = wandering();
        let kept = KeptFits::default();
        let first = as_whole((&heard_to(&log, 90.0), None, &[], &[]), &kept, "first");
        assert!(first >= 10, "{first} windows");
        for end in 91..=150 {
            let log = heard_to(&log, f64::from(end));
            let new = as_whole((&log, None, &[], &[]), &kept, "a second more");
            assert!(new <= 1, "{new} windows fitted to {end} s");
        }
        let masked = [(20.0, 31.0)];
        let mut cut = log.clone();
        cut.beats.retain(|b| !in_mask(&masked, b.time));
        as_whole((&log, None, &[], &masked), &kept, "a mask");
        as_whole((&cut, None, &[], &masked), &kept, "its beats gone");
        let breaks = [Break {
            audio_s: 40.0,
            gap_s: 3.7,
        }];
        as_whole((&log, None, &breaks, &[]), &kept, "a pause");
        let clock = ClockFit::fixed(-20.0, 150.0);
        let on_clock = (&log, Some(&clock), &[][..], &[][..]);
        assert!(as_whole(on_clock, &kept, "a clock") >= 10);
        assert_eq!(as_whole(on_clock, &kept, "the same again"), 0);
        let mut other = log.clone();
        other.bph = 21_600;
        as_whole((&other, None, &[], &[]), &kept, "another beat rate");
        // One beat of the last window moved, as one read again can be.
        as_whole((&log, None, &[], &[]), &kept, "the take's own");
        let mut moved = log.clone();
        let i = moved.beats.partition_point(|b| b.time < 135.0);
        moved.beats[i].time += 4e-5;
        as_whole((&moved, None, &[], &[]), &kept, "a beat moved");
    }

    /// A window whose beats are not the take's own there, one masked, is
    /// fitted on those it has, and its fit is not kept as the take's.
    #[test]
    fn a_window_with_a_beat_masked_is_fitted_on_its_own() {
        let log = wandering();
        let kept = KeptFits::default();
        kept.follow(log.beats.clone(), log.bph);
        let at = |t: f64| log.beats.partition_point(|b| b.time < t);
        let whole = &log.beats[at(20.0)..at(30.0)];
        let fit = |beats: &[Beat]| format!("{:?}", timing::window_fit(beats, log.bph, 25.0));
        assert_ne!(fit(&whole[1..]), fit(whole));
        for beats in [&whole[1..], whole, &whole[1..]] {
            let got = kept.fit(beats, log.bph, 20.0);
            assert_eq!(format!("{got:?}"), fit(beats));
        }
    }

    /// The table doesn't look for two levels, which nothing in it shows and
    /// which took over half its time; `session`'s rows do.
    #[test]
    fn a_table_looks_for_no_two_levels() {
        let log = wandering();
        let take = (&log, None, &[][..], &[][..]);
        let stops = [(Position::CH, 0.0, 150.0)];
        let states = |rows: &[PositionRow]| {
            let m = rows[0].measurement.as_ref().expect("dial up is read");
            (
                format!("{:?}", m.amplitude_states),
                format!("{:?}", m.rate_states),
            )
        };
        let none = format!("{:?}", no_states());
        let (t, _) = take_tables(take, &[], &stops, POSITION_MIN_S, &KeptFits::default());
        assert_eq!(states(&t.rows), (none.clone(), none.clone()));
        let (amplitude, rate) = states(&positions_table(take, &[], &stops, POSITION_MIN_S).rows);
        assert!(amplitude != none && rate != none, "{amplitude} {rate}");
    }
}
