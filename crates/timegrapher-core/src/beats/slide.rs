//! Where the file read's tracker was carried off the watch (Norm 117 on
//! #2720): [`Slide`].

use super::{side, JUMP_QUALITY};

/// Beats in a row, each found within [`super::BEAT_WINDOW_S`] of where it was
/// due, that show the track holds the watch: then a beat found further off
/// the line starts a slide ([`Slide`]). Beat-to-beat changes in a watch's
/// timing are tenths of a millisecond, so a watch heard clearly holds this
/// many at once; noise, which lands anywhere within [`super::MAX_OFFSET`] (about
/// one in six of its beats within the window), almost never does. A beat
/// missed, or one the beat window rescued, ends the run. Eight, as the
/// steering window Norm 117 tried on #2720 waited for.
const SLIDE_HOLD: usize = 8;

/// Where the track was carried off the watch (Norm 117 on #2720). Each
/// beat found steers the track, and a beat taken anywhere within
/// [`super::MAX_OFFSET`] of where it was due moves the next prediction with it.
/// So a run of noise peaks, each a few milliseconds off, can walk the track
/// through the noise until it finds the watch again a whole beat away, and
/// a fit takes the walk as rate. Once the track has held the watch for
/// [`SLIDE_HOLD`] beats in a row, each within [`super::BEAT_WINDOW_S`] of where it
/// was due, their line is the watch's. A beat found further than that from
/// the line is slid: it is not the watch, and is never good
/// ([`super::Beat::is_good`]). A beat back on the line is the watch again, as after
/// a knock; and where the track holds a new line for [`SLIDE_HOLD`] beats,
/// that is the watch's line from there, with the beats just before the run
/// that lie on it. A slid beat that keeping its side on one sound moves
/// back onto the line is the watch's beat ([`super::detect_after_at`]). The line's
/// period follows the beats on it alone. The steering itself is left as it
/// is, so noise still scatters as noise and a watch off rate is still
/// followed. Where the track comes out of a slide off the count it was on,
/// the good beats either side step by that much, and the jump search
/// ([`super::jumps_among_good`]) finds the jump there.
#[derive(Default)]
pub(super) struct Slide {
    /// The watch's line: each side's last beat on it (sample, beat
    /// number) and the beat period then, samples.
    line: Option<([(f64, i64); 2], f64)>,
    /// Whether the track is off the line.
    sliding: bool,
    /// Steering beats in a row found on time, where in `marks` that run
    /// began, and each side's latest beat in it.
    held: usize,
    from: usize,
    seen: [(f64, i64); 2],
    /// For each beat found, where the line had it due (sample) if it is
    /// slid, and where it is (sample, beat number).
    pub(super) marks: Vec<Option<f64>>,
    at: Vec<(f64, i64)>,
}

impl Slide {
    /// The next beat found, beat `k` at sample `t` with the track's beat
    /// period `per`: whether it `steers` the track (a faint peak kept
    /// between beats does not), and whether it was found `on_time`, within
    /// [`super::BEAT_WINDOW_S`] (`window` samples) of where the track had it due.
    pub(super) fn found(
        &mut self,
        (t, k): (f64, i64),
        per: f64,
        window: f64,
        steers: bool,
        on_time: bool,
    ) {
        self.at.push((t, k));
        let due = self.line.map(|(at, p)| {
            let (t0, k0) = at[side(k)];
            t0 + (k - k0) as f64 * p
        });
        if !steers {
            self.marks.push(due.filter(|_| self.sliding));
            return;
        }
        if on_time {
            // Beats in a row: a beat missed between ends the run.
            let next = self.held > 0 && self.seen[side(k - 1)].1 == k - 1;
            if !next {
                (self.held, self.from) = (0, self.marks.len());
            }
            self.held += 1;
            self.seen[side(k)] = (t, k);
        } else {
            self.held = 0;
        }
        match due.map(|d| (t - d).abs() < window) {
            Some(true) => self.sliding = false,
            Some(false) => self.sliding = true,
            None => {}
        }
        self.marks.push(due.filter(|_| self.sliding));
        if self.held >= SLIDE_HOLD && (self.sliding || self.line.is_none()) {
            self.marks[self.from..].fill(None);
            self.sliding = false;
            self.line = Some((self.seen, per));
            // The beats just before the run that lie on its line are the
            // watch too, as where it came out of a jump.
            let seen = self.seen;
            let on = |&(t, k): &(f64, i64)| {
                let (t0, k0) = seen[side(k)];
                (t - t0 - (k - k0) as f64 * per).abs() < window
            };
            let back = self.at[..self.from]
                .iter()
                .rev()
                .take_while(|b| on(b))
                .count();
            self.marks[self.from - back..self.from].fill(None);
        }
        // The line's period follows the beats on it alone: the track's own
        // is pulled by every beat it takes, a knock's too.
        if let (Some((at, p)), false) = (&mut self.line, self.sliding) {
            let (t0, k0) = at[side(k)];
            if k > k0 {
                *p = 0.9 * *p + 0.1 * (t - t0) / (k - k0) as f64;
            }
            at[side(k)] = (t, k);
        }
    }
}

/// The highest [`super::Beat::quality`] a slid beat ([`Slide`]) is given, so it is
/// never good: a beat the track walked through the noise to is not timed
/// from, however well it matched.
pub(super) const SLID_QUALITY: f32 = JUMP_QUALITY;
