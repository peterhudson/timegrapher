//! The sound a glitch lost, measured from the blocks' arrival (#2605). A
//! live input that overruns loses a read of sound (often 10.7 ms) and says
//! only that it glitched, not how much. Each block arrives a little after
//! its last frame was heard, and never before, so the least of the
//! blocks' offsets (arrival less the audio up to their end) over a second
//! either side of the glitch is the offset at its best each side: the
//! step between the two is the sound lost.

use std::collections::VecDeque;
use std::time::SystemTime;

/// Seconds of sound each side of a glitch whose blocks' arrival measures
/// the sound it lost: many blocks, so some came on time, and short enough
/// that a sound card's clock error (100 ppm at worst) moves the offset by
/// no more than 0.1 ms.
pub const GLITCH_SPAN_S: f64 = 1.0;

/// A glitch measured to have lost less than this is listed as losing
/// none: under the blocks' arrival jitter, so not told from no loss.
pub const GLITCH_GAP_MIN_S: f64 = 0.0005;

/// What the recorder keeps to measure the sound a glitch lost.
#[derive(Debug, Default)]
pub(super) struct GlitchGap {
    /// The frames by each block's end and its offset, seconds, for the
    /// blocks since the last break, the last [`GLITCH_SPAN_S`] of them.
    before: VecDeque<(u64, f64)>,
    /// The next break is at a glitch.
    glitched: bool,
    /// The break being measured.
    measuring: Option<Measuring>,
}

#[derive(Debug)]
struct Measuring {
    /// Its place among the take's breaks.
    index: usize,
    /// The frame it is at.
    frame: u64,
    /// The least offset of the blocks before it, and after it so far.
    before: f64,
    after: f64,
}

impl GlitchGap {
    /// The input glitched: the next break is measured.
    pub(super) fn glitched(&mut self) {
        self.glitched = true;
    }

    /// The next break is not measured, glitch or no: the blocks after it
    /// came late, so their arrival says nothing of the sound lost at it.
    pub(super) fn unmeasured(&mut self) {
        self.glitched = false;
    }

    /// A break, the take's `index`th, at `frame`, listed with
    /// `known_gap`: measured from the blocks after it when it is at a
    /// glitch and nothing else gave its gap. Any break starts the blocks
    /// before the next afresh.
    pub(super) fn broke(&mut self, index: usize, frame: u64, known_gap: f64) {
        let least = self.before.iter().map(|b| b.1).reduce(f64::min);
        self.measuring = match least {
            Some(before) if self.glitched && known_gap == 0.0 => Some(Measuring {
                index,
                frame,
                before,
                after: f64::INFINITY,
            }),
            _ => None,
        };
        self.glitched = false;
        self.before.clear();
    }

    /// A block written, arrived `at`, `frames` written by its end at
    /// `rate`: the break measured and the gap it now has, while it is
    /// being measured.
    pub(super) fn block(&mut self, at: SystemTime, frames: u64, rate: u32) -> Option<(usize, f64)> {
        let rate = f64::from(rate.max(1));
        let off = crate::breaks::offset_s(at, frames as f64 / rate);
        let span = (GLITCH_SPAN_S * rate) as u64;
        self.before.push_back((frames, off));
        while self.before.front().is_some_and(|b| frames - b.0 >= span) {
            self.before.pop_front();
        }
        let m = self.measuring.as_mut()?;
        m.after = m.after.min(off);
        let gap = Some(m.after - m.before).filter(|g| *g >= GLITCH_GAP_MIN_S);
        let found = (m.index, gap.unwrap_or(0.0));
        if frames - m.frame >= span {
            self.measuring = None;
        }
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    /// 20 ms blocks at 48 kHz, the `k`th arriving `late(k)` after its
    /// end, with `lost` seconds gone before block 100: the gaps given
    /// back, by block.
    fn run(late: &dyn Fn(usize) -> f64, lost: f64) -> Vec<(usize, f64)> {
        let t0 = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let mut g = GlitchGap::default();
        let mut out = Vec::new();
        for k in 0..200usize {
            let frames = 960 * (k as u64 + 1);
            let shift = if k >= 100 { lost } else { 0.0 };
            if k == 100 {
                g.glitched();
                g.broke(0, frames - 960, 0.0);
            }
            let at = t0 + Duration::from_secs_f64(0.02 * (k + 1) as f64 + shift + late(k));
            if let Some((i, gap)) = g.block(at, frames, 48_000) {
                out.push((k, gap));
                assert_eq!(i, 0);
            }
        }
        out
    }

    /// A lost read is measured to within the blocks' jitter however late
    /// most of them came, from the first block after it on, for a second.
    #[test]
    fn a_glitch_is_measured_from_the_blocks_either_side() {
        // Blocks up to 8 ms late, one in seven on time; the one just
        // before the glitch 5 ms late, so the least before it is not the
        // last.
        let late = |k: usize| match k {
            99 => 0.005,
            _ if k % 7 == 3 => 0.0,
            _ => 0.001 * (k % 9) as f64,
        };
        let found = run(&late, 0.010_667);
        assert_eq!(found.first().map(|f| f.0), Some(100));
        assert_eq!(found.len(), 50, "a second of blocks after it");
        let (_, last) = *found.last().unwrap();
        assert!((last - 0.010_667).abs() < 1e-6, "{last}");
        assert!(found.iter().all(|f| f.1 >= last - 1e-9), "{found:?}");
        // On time throughout: exactly the loss.
        let found = run(&|_| 0.0, 0.032);
        assert!(
            found.iter().all(|f| (f.1 - 0.032).abs() < 1e-6),
            "{found:?}"
        );
    }

    /// Only the last second before a glitch measures it, so a sound card's
    /// clock error over the take doesn't: 100 ppm over 60 s of on-time
    /// blocks would move the least offset 6 ms.
    #[test]
    fn a_glitch_is_measured_on_the_second_before_it_alone() {
        let t0 = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let mut g = GlitchGap::default();
        // The card runs 100 ppm slow: each 20 ms block arrives 2 µs
        // later than the last, on time all along.
        let at = |k: usize, lost: f64| {
            let s = 0.02 * (k + 1) as f64 * (1.0 + 1e-4) + lost;
            t0 + Duration::from_secs_f64(s)
        };
        let (glitch, lost) = (3_000usize, 0.010_667);
        let mut last = None;
        for k in 0..glitch + 50 {
            let frames = 960 * (k as u64 + 1);
            if k == glitch {
                g.glitched();
                g.broke(0, frames - 960, 0.0);
            }
            let shift = if k >= glitch { lost } else { 0.0 };
            last = g.block(at(k, shift), frames, 48_000).or(last);
        }
        let (_, gap) = last.expect("measured");
        assert!((gap - lost).abs() < 1e-4, "{gap}");
    }

    /// No loss, or less than the jitter tells, is listed as none.
    #[test]
    fn a_glitch_that_lost_nothing_lists_none() {
        assert!(run(&|_| 0.0, 0.0).iter().all(|f| f.1 == 0.0));
        assert!(run(&|_| 0.0, 0.0004).iter().all(|f| f.1 == 0.0));
        assert!(run(&|_| 0.0, 0.0006).iter().all(|f| f.1 > 0.0));
    }

    /// Only a glitch is measured, and only when nothing else gave its gap;
    /// and what came before the last break is not taken as before the next.
    #[test]
    fn only_a_glitch_with_no_gap_known_is_measured() {
        let t = |s: f64| UNIX_EPOCH + Duration::from_secs_f64(1_000.0 + s);
        let mut g = GlitchGap::default();
        // Nothing heard before it: nothing to measure from.
        g.glitched();
        g.broke(0, 0, 0.0);
        assert!(g.block(t(0.02), 960, 48_000).is_none());
        g.broke(1, 960, 0.0);
        assert!(g.block(t(0.05), 1_920, 48_000).is_none(), "a pause");
        g.glitched();
        g.broke(2, 1_920, 1.5);
        assert!(g.block(t(1.6), 2_880, 48_000).is_none(), "a gap known");
        // Only the block since the last break is before this glitch: the
        // late ones before that break are not.
        g.glitched();
        g.broke(3, 2_880, 0.0);
        let (i, gap) = g.block(t(1.65), 3_840, 48_000).unwrap();
        assert_eq!(i, 3);
        assert!((gap - 0.03).abs() < 1e-6, "{gap}");
    }
}
