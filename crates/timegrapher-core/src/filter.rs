//! Biquad filters (RBJ cookbook) applied forward and backward for zero phase.
//!
//! Offline analysis can afford zero-phase filtering, which keeps the
//! timing of each tick's sub-events where it really is.

use std::f64::consts::PI;

/// A filter's output below this is set to zero: it is 10^155 times under
/// the least f32 (about 1.4e-45), and f64 subnormals start at 2.2e-308.
const RING_FLOOR: f64 = 1e-200;

/// How often, in samples, a filter's state is held to `RING_FLOOR`: a
/// ring takes far longer than this to fall from it to a subnormal.
const RING_CHECK: usize = 256;

/// How many stretches of a pass run side by side ([`Biquad::run_lanes`]).
const LANES: usize = 4;
/// How long each is, samples.
const LANE: usize = 64 * RING_CHECK;
/// The sound a stretch's starting state is found from, samples: a 1 kHz
/// high-pass's ring has died away in a quarter of it at 48 kHz.
const WARM: usize = 16 * RING_CHECK;

#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
}

impl Biquad {
    fn normalized(b: [f64; 3], a: [f64; 3]) -> Self {
        Biquad {
            b0: b[0] / a[0],
            b1: b[1] / a[0],
            b2: b[2] / a[0],
            a1: a[1] / a[0],
            a2: a[2] / a[0],
        }
    }

    pub fn highpass(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0 / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        Self::normalized(
            [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0],
            [1.0 + alpha, -2.0 * c, 1.0 - alpha],
        )
    }

    pub fn lowpass(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0 / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        Self::normalized(
            [(1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0],
            [1.0 + alpha, -2.0 * c, 1.0 - alpha],
        )
    }

    pub fn notch(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0 / fs;
        let (s, c) = w0.sin_cos();
        let alpha = s / (2.0 * q);
        Self::normalized([1.0, -2.0 * c, 1.0], [1.0 + alpha, -2.0 * c, 1.0 - alpha])
    }

    /// One output of the recurrence. Every run of a section goes through
    /// it, so the same state and input give the same bits
    /// ([`Highpass4Reuse`] counts on that).
    #[inline(always)]
    fn step(&self, x0: f64, x1: f64, x2: f64, y1: f64, y2: f64) -> f64 {
        self.b0 * x0 + self.b1 * x1 + self.b2 * x2 - self.a1 * y1 - self.a2 * y2
    }

    /// One pass over `x`, whose sample i is sample `start + i` of a
    /// stream, backward if `back`.
    ///
    /// On digital silence the tail rings down into f64 subnormals and can
    /// ring there for ever, each sample many times slower (#2594 lane 46).
    /// Below `RING_FLOOR` it can only ever be a zero as f32, and is far
    /// under half an ulp of any sum a sample makes, so it is set to zero:
    /// the same samples, only a zero's sign moves. It is looked at once in
    /// `RING_CHECK` samples, off the sum's path, at the first sample the
    /// pass runs of each block of `RING_CHECK` stream samples
    /// ([`ring_check_at`]): counted on the stream, not from the pass's
    /// start, so a pass over a later window that holds the same state at
    /// the same sample goes on the same way ([`Highpass4Reuse`]).
    ///
    /// Most of it runs four stretches at a time ([`Biquad::run_lanes`]).
    fn run_from(&self, x: &mut [f32], start: u64, back: bool) {
        let n = x.len();
        // The pass's samples from its `a`th to its `b`th.
        let nth = |a: usize, b: usize| if back { n - b..n - a } else { a..b };
        let into = match back {
            true => (RING_CHECK - (start + n as u64) as usize % RING_CHECK) % RING_CHECK,
            false => start as usize % RING_CHECK,
        };
        let mut state = [0.0; 4];
        // To where the ring floor is first looked at, then on from there.
        let mut done = (RING_CHECK - into).min(n);
        self.run_one(&mut x[nth(0, done)], &mut state, back);
        let mut held = Vec::new();
        while n - done >= LANES * LANE {
            let lanes = &mut x[nth(done, done + LANES * LANE)];
            done += LANES * LANE;
            if !self.run_lanes(lanes, &mut held, &mut state, back) {
                break;
            }
        }
        self.run_one(&mut x[nth(done, n)], &mut state, back);
    }

    /// One pass over `x` from `state` (x1, x2, y1, y2), the ring floor
    /// looked at before each [`RING_CHECK`] samples of it.
    fn run_one(&self, x: &mut [f32], state: &mut [f64; 4], back: bool) {
        let [mut x1, mut x2, mut y1, mut y2] = *state;
        let mut left = x;
        while !left.is_empty() {
            floor_ring(&mut y1, &mut y2);
            let some = left.len().min(RING_CHECK);
            let mut one = |v: &mut f32| {
                let x0 = *v as f64;
                let y0 = self.step(x0, x1, x2, y1, y2);
                (x2, x1, y2, y1) = (x1, x0, y1, y0);
                *v = y0 as f32;
            };
            if back {
                let (rest, block) = left.split_at_mut(left.len() - some);
                block.iter_mut().rev().for_each(&mut one);
                left = rest;
            } else {
                let (block, rest) = left.split_at_mut(some);
                block.iter_mut().for_each(&mut one);
                left = rest;
            }
        }
        *state = [x1, x2, y1, y2];
    }

    /// One pass over the four stretches of `x` at once, from `state`: each
    /// output waits for the one before it, so four runs side by side take
    /// little longer than one. Each stretch but the first starts from the
    /// state a run over the [`WARM`] samples before it ends in. A ring dies
    /// away, so that is most often the pass's own state there, to the bit; the
    /// run of the stretch before tells whether it is, and one that isn't is run
    /// again from that state. False where all were, as then this costs more than
    /// it saves. `held` is room for `x`.
    fn run_lanes(
        &self,
        x: &mut [f32],
        held: &mut Vec<f32>,
        state: &mut [f64; 4],
        back: bool,
    ) -> bool {
        held.clear();
        held.extend_from_slice(x);
        // Where each stretch starts, in the pass's order.
        let at: [usize; LANES] = std::array::from_fn(|k| match back {
            true => (LANES - 1 - k) * LANE,
            false => k * LANE,
        });
        let mut from = [[0.0; 4]; LANES];
        let mut warm = [[0.0f32; WARM]; LANES];
        for k in 1..LANES {
            let before = if back { at[k] + LANE } else { at[k] - WARM };
            warm[k].copy_from_slice(&x[before..before + WARM]);
        }
        self.run_four(warm.each_mut().map(|w| &mut w[..]), &mut from, back);
        from[0] = *state;
        let mut to = from;
        let mut lanes: [&mut [f32]; LANES] = Default::default();
        for (k, lane) in x.as_chunks_mut::<LANE>().0.iter_mut().enumerate() {
            lanes[if back { LANES - 1 - k } else { k }] = lane;
        }
        self.run_four(lanes, &mut to, back);
        let mut again = 0;
        for k in 1..LANES {
            if from[k].map(f64::to_bits) != to[k - 1].map(f64::to_bits) {
                let lane = at[k]..at[k] + LANE;
                x[lane.clone()].copy_from_slice(&held[lane.clone()]);
                to[k] = to[k - 1];
                self.run_one(&mut x[lane], &mut to[k], back);
                again += 1;
            }
        }
        *state = to[LANES - 1];
        again < LANES - 1
    }

    /// [`Biquad::run_one`] over each of `lanes`, as long as one another and
    /// a whole number of [`RING_CHECK`]s, from its own of `states`.
    fn run_four(&self, lanes: [&mut [f32]; LANES], states: &mut [[f64; 4]; LANES], back: bool) {
        use std::array::from_fn;
        let blocks = lanes[0].len() / RING_CHECK;
        let mut lanes = lanes.map(|l| l.as_chunks_mut::<RING_CHECK>().0);
        let [mut x1, mut x2, mut y1, mut y2]: [[f64; LANES]; 4] =
            from_fn(|v| from_fn(|k| states[k][v]));
        for b in 0..blocks {
            let b = if back { blocks - 1 - b } else { b };
            for k in 0..LANES {
                floor_ring(&mut y1[k], &mut y2[k]);
            }
            let block: [&mut [f32; RING_CHECK]; LANES] = lanes.each_mut().map(|l| &mut l[b]);
            for i in 0..RING_CHECK {
                let i = if back { RING_CHECK - 1 - i } else { i };
                let x0: [f64; LANES] = from_fn(|k| block[k][i] as f64);
                let y0: [f64; LANES] = from_fn(|k| self.step(x0[k], x1[k], x2[k], y1[k], y2[k]));
                (x2, x1, y2, y1) = (x1, x0, y1, y0);
                for k in 0..LANES {
                    block[k][i] = y0[k] as f32;
                }
            }
        }
        *states = from_fn(|k| [x1[k], x2[k], y1[k], y2[k]]);
    }

    /// Filter in place forward, then backward (zero phase, squared magnitude).
    pub fn filtfilt(&self, x: &mut [f32]) {
        self.filtfilt_from(x, 0);
    }

    /// [`Biquad::filtfilt`] of `x`, whose sample i is sample `start + i`
    /// of a stream (where the ring floor is looked at).
    pub fn filtfilt_from(&self, x: &mut [f32], start: u64) {
        self.run_from(x, start, false);
        self.run_from(x, start, true);
    }
}

/// Whether a pass looks at the ring floor before stream sample `a`: at the
/// first sample it runs of each block of [`RING_CHECK`] stream samples.
#[inline(always)]
fn ring_check_at(a: u64, back: bool) -> bool {
    let into = a % RING_CHECK as u64;
    into == if back { RING_CHECK as u64 - 1 } else { 0 }
}

/// Set a state ringing below [`RING_FLOOR`] to zero.
#[inline(always)]
fn floor_ring(y1: &mut f64, y2: &mut f64) {
    if y1.abs() < RING_FLOOR && y2.abs() < RING_FLOOR {
        (*y1, *y2) = (0.0, 0.0);
    }
}

/// Q values of the two sections of a 4th-order Butterworth filter.
pub const BUTTERWORTH4_Q: [f64; 2] = [0.541_196_1, 1.306_563];

/// 4th-order Butterworth high-pass, zero phase.
pub fn highpass4(x: &mut [f32], fs: f64, f0: f64) {
    highpass4_from(x, 0, fs, f0);
}

/// 4th-order Butterworth low-pass, zero phase.
pub fn lowpass4(x: &mut [f32], fs: f64, f0: f64) {
    for q in BUTTERWORTH4_Q {
        Biquad::lowpass(fs, f0, q).filtfilt(x);
    }
}

/// [`highpass4`] of `x`, whose sample i is sample `start + i` of a stream:
/// the ring floor is looked at by stream sample ([`Biquad::filtfilt_from`]).
/// It can differ from [`highpass4`] of the same samples only where a ring
/// has fallen below 1e-200, by less than that.
pub fn highpass4_from(x: &mut [f32], start: u64, fs: f64, f0: f64) {
    for q in BUTTERWORTH4_Q {
        Biquad::highpass(fs, f0, q).filtfilt_from(x, start);
    }
}

/// [`highpass4_from`] of a window that moves along a stream, working out
/// again only what can differ from the last window's run.
///
/// Each of the four passes (two sections, forward then backward) keeps
/// its outputs over the window as the `f64` its recurrence held, by
/// stream sample. Where a pass of the next window has the last two
/// inputs and outputs of the kept run, and the same input from there on,
/// its whole state is the kept run's, so `Biquad::step` would give the
/// same bits again: those outputs are kept as they are, and it runs the
/// recurrence only where the input changed or the state is not yet the
/// kept one's (near each end of the window, where starting the filter
/// afresh still shows, and over the new sound). The ring floor is looked
/// at by stream sample in both, so the state goes on the same way. So the
/// result is always exactly [`highpass4_from`]'s with the window's
/// `start`, bit for bit, and while the windows overlap each sample is
/// filtered about once.
#[derive(Debug, Clone, Default)]
pub struct Highpass4Reuse {
    /// The rate and corner the kept runs were for.
    key: Option<(u64, u64)>,
    /// Stream sample of the kept window's first sample.
    start: u64,
    /// The kept window's input.
    input: Slide<f32>,
    /// Each pass's outputs, in the order [`highpass4`] runs them.
    passes: [Slide<f64>; 4],
}

impl Highpass4Reuse {
    /// [`highpass4_from`] of `x`, whose first sample is sample `start` of
    /// the stream, with corner `f0` at rate `fs`. Keeps this window's runs
    /// for the next call.
    pub fn run(&mut self, x: &[f32], start: u64, fs: f64, f0: f64) -> Vec<f32> {
        let key = Some((fs.to_bits(), f0.to_bits()));
        let kept_end = self.start + self.input.len() as u64;
        // Nothing kept to reuse: a first window, another filter, or a
        // window starting before the kept one.
        if self.key != key || start < self.start || start >= kept_end {
            *self = Highpass4Reuse {
                key,
                start,
                ..Default::default()
            };
        }
        // Drop what this window no longer holds, and make room for the
        // new sound: samples 0..kept of the window were in the kept one.
        let cut = (start - self.start) as usize;
        let kept = (self.input.len() - cut).min(x.len());
        self.input.slide(cut, kept, x.len());
        for pass in &mut self.passes {
            pass.slide(cut, kept, x.len());
        }
        self.start = start;
        // Where the input differs from the kept window's.
        let mut changed = Changed::default();
        let held = &mut self.input;
        for (i, &u) in x.iter().enumerate() {
            if i >= kept || u.to_bits() != held[i].to_bits() {
                held[i] = u;
                if i < kept {
                    changed.add(i);
                }
            }
        }
        changed.add_range(kept, x.len());
        let sections = BUTTERWORTH4_Q.map(|q| Biquad::highpass(fs, f0, q));
        for k in 0..4 {
            let (before, rest) = self.passes.split_at_mut(k);
            let out = &mut rest[0];
            let section = &sections[k / 2];
            let back = k % 2 == 1;
            changed = match before.last() {
                None => section.run_kept(|i| x[i] as f64, &changed, out, (start, kept), back),
                Some(prev) => section.run_kept(
                    |i| prev[i] as f32 as f64,
                    &changed,
                    out,
                    (start, kept),
                    back,
                ),
            };
        }
        self.passes[3].iter().map(|&v| v as f32).collect()
    }
}

/// A window's worth of samples that slides along a stream, in a ring:
/// a slide drops samples off the front and makes room at the back
/// without moving the rest, and holds no more than the window.
#[derive(Debug, Clone, Default)]
struct Slide<T> {
    buf: Vec<T>,
    /// Where the window starts in `buf`.
    head: usize,
    len: usize,
}

impl<T: Copy + Default> Slide<T> {
    fn len(&self) -> usize {
        self.len
    }

    #[inline(always)]
    fn at(&self, i: usize) -> usize {
        let j = self.head + i;
        if j >= self.buf.len() {
            j - self.buf.len()
        } else {
            j
        }
    }

    /// Drop the first `cut` samples, keep the next `kept`, and make the
    /// window `n` long (the rest to be written before it is read).
    fn slide(&mut self, cut: usize, kept: usize, n: usize) {
        if cut > 0 {
            self.head = self.at(cut.min(self.len));
        }
        self.len = kept;
        if self.buf.len() < n {
            let mut grown: Vec<T> = (0..kept).map(|i| self[i]).collect();
            grown.resize(n, T::default());
            (self.buf, self.head) = (grown, 0);
        }
        self.len = n;
    }

    /// The window, in order.
    fn iter(&self) -> impl Iterator<Item = &T> {
        let (a, b) = self.buf.split_at(self.head);
        let first = b.len().min(self.len);
        b[..first].iter().chain(&a[..self.len - first])
    }
}

impl<T: Copy + Default> std::ops::Index<usize> for Slide<T> {
    type Output = T;
    #[inline(always)]
    fn index(&self, i: usize) -> &T {
        debug_assert!(i < self.len);
        &self.buf[self.at(i)]
    }
}

impl<T: Copy + Default> std::ops::IndexMut<usize> for Slide<T> {
    #[inline(always)]
    fn index_mut(&mut self, i: usize) -> &mut T {
        debug_assert!(i < self.len);
        let j = self.at(i);
        &mut self.buf[j]
    }
}

/// The samples of a window, in ranges, where a pass's input or output
/// differs from the kept window's.
#[derive(Debug, Default)]
struct Changed(Vec<(usize, usize)>);

impl Changed {
    fn add(&mut self, i: usize) {
        self.add_range(i, i + 1);
    }

    /// Add `a..b`, which starts at or after every range added before.
    fn add_range(&mut self, a: usize, b: usize) {
        if a >= b {
            return;
        }
        match self.0.last_mut() {
            Some(last) if last.1 >= a => last.1 = last.1.max(b),
            _ => self.0.push((a, b)),
        }
    }

    fn contains(&self, i: usize) -> bool {
        let r = self.0.partition_point(|&(_, b)| b <= i);
        self.0.get(r).is_some_and(|&(a, _)| a <= i)
    }

    /// The first changed sample at or after `i`.
    fn next_from(&self, i: usize) -> Option<usize> {
        let r = self.0.partition_point(|&(_, b)| b <= i);
        self.0.get(r).map(|&(a, _)| a.max(i))
    }

    /// The last changed sample at or before `i`.
    fn last_to(&self, i: usize) -> Option<usize> {
        let r = self.0.partition_point(|&(a, _)| a <= i);
        r.checked_sub(1).map(|r| (self.0[r].1 - 1).min(i))
    }
}

impl Biquad {
    /// Run the samples `at` names, in that order, from `state` (x1, x2,
    /// y1, y2) with nothing kept to compare: the new sound. Gives the
    /// state after them.
    fn run_new(
        &self,
        input: &impl Fn(usize) -> f64,
        out: &mut Slide<f64>,
        at: impl Iterator<Item = usize>,
        start: u64,
        (mut x1, mut x2, mut y1, mut y2): (f64, f64, f64, f64),
        back: bool,
    ) -> (f64, f64, f64, f64) {
        for i in at {
            if ring_check_at(start + i as u64, back) {
                floor_ring(&mut y1, &mut y2);
            }
            let x0 = input(i);
            let y0 = self.step(x0, x1, x2, y1, y2);
            (x2, x1, y2, y1) = (x1, x0, y1, y0);
            out[i] = y0;
        }
        (x1, x2, y1, y2)
    }

    /// One pass, backward if `back`, as [`Biquad::run_from`] gives it,
    /// over a window whose sample i is stream sample `start + i` and whose
    /// input there reads `input(i)` (the `f64` the recurrence takes it
    /// as). The ring floor is looked at where `run_from` looks, so the
    /// next state is the same function of the state, the input and the
    /// stream sample in both. `out` holds the kept run's outputs for
    /// samples `0..kept` and gets this run's; `changed` holds where the
    /// input differs from the kept run's. Gives where the output does.
    fn run_kept(
        &self,
        input: impl Fn(usize) -> f64,
        changed: &Changed,
        out: &mut Slide<f64>,
        (start, kept): (u64, usize),
        back: bool,
    ) -> Changed {
        let n = out.len();
        let (mut x1, mut x2, mut y1, mut y2) = (0.0f64, 0.0, 0.0, 0.0);
        let mut differs = Changed::default();
        // The state the pass holds just after running sample `i1`, with
        // `i2` and `i3` run just before it (`None` before the window), from
        // their inputs and outputs: as the run held it, but for a ring
        // floor looked at before `i1`, which set the older output to zero
        // where it and the one before it were below `RING_FLOOR`.
        let state = |out: &Slide<f64>, i1: usize, i2: usize, i3: Option<usize>| {
            let older = i3.map_or(0.0, |k| out[k]);
            let floored = ring_check_at(start + i1 as u64, back)
                && out[i2].abs() < RING_FLOOR
                && older.abs() < RING_FLOOR;
            let y2 = if floored { 0.0 } else { out[i2] };
            (input(i1), input(i2), out[i1], y2)
        };
        // The new sound, which the kept run never heard. Backward, it
        // comes first.
        if back {
            let held = (x1, x2, y1, y2);
            (x1, x2, y1, y2) = self.run_new(&input, out, (kept..n).rev(), start, held, back);
        }
        // How many samples in a row just before this one had the kept
        // run's input and output: three make the state the kept run's,
        // since `state` gives it from them.
        let mut same = 0usize;
        // Where the run has reached among the kept samples, counted in
        // the order it runs.
        let mut p = 0;
        let mut found = Vec::new();
        while p < kept {
            let i = if back { kept - 1 - p } else { p };
            if same >= 3 && !changed.contains(i) {
                // The state and the input are the kept run's up to the
                // next changed input: its outputs stand.
                p = if back {
                    changed.last_to(i).map_or(kept, |c| kept - 1 - c)
                } else {
                    changed.next_from(i).unwrap_or(kept).min(kept)
                };
                if p == kept {
                    break;
                }
                (x1, x2, y1, y2) = if back {
                    let i1 = kept - p;
                    state(out, i1, i1 + 1, Some(i1 + 2))
                } else {
                    state(out, p - 1, p - 2, Some(p - 3))
                };
                same = 0;
                continue;
            }
            if ring_check_at(start + i as u64, back) {
                floor_ring(&mut y1, &mut y2);
            }
            let x0 = input(i);
            let y0 = self.step(x0, x1, x2, y1, y2);
            let new_bits = out[i].to_bits() != y0.to_bits();
            same = if new_bits || changed.contains(i) {
                0
            } else {
                same + 1
            };
            if new_bits {
                found.push(i);
            }
            (x2, x1, y2, y1) = (x1, x0, y1, y0);
            out[i] = y0;
            p += 1;
        }
        // The new sound, forward: on from the kept samples' state.
        if !back && kept < n {
            // After the kept samples' outputs were left standing, the
            // state is theirs.
            if kept >= 2 {
                (x1, x2, y1, y2) = state(out, kept - 1, kept - 2, kept.checked_sub(3));
            }
            let held = (x1, x2, y1, y2);
            self.run_new(&input, out, kept..n, start, held, back);
        }
        if back {
            found.reverse();
        }
        for i in found {
            differs.add(i);
        }
        differs.add_range(kept, n);
        differs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 48_000.0;

    fn sine(f: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * PI * f * i as f64 / FS).sin() as f32)
            .collect()
    }

    /// The rms of the middle half, away from the ends' start-up.
    fn rms_mid(x: &[f32]) -> f64 {
        let m = &x[x.len() / 4..3 * x.len() / 4];
        (m.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / m.len() as f64).sqrt()
    }

    /// The 4th-order Butterworth high-pass, run forward and back, is down
    /// 6 dB at its corner (twice the 3 dB of one pass), keeps what is well
    /// above it and takes out what is well below: 8th order in all.
    #[test]
    fn the_highpass_keeps_whats_above_its_corner_and_takes_out_whats_below() {
        let f0 = 1000.0;
        let gain = |f: f64| {
            let mut x = sine(f, 48_000);
            highpass4(&mut x, FS, f0);
            rms_mid(&x) / std::f64::consts::FRAC_1_SQRT_2
        };
        assert!((gain(f0) - 0.5).abs() < 0.01, "{}", gain(f0));
        assert!((gain(8.0 * f0) - 1.0).abs() < 0.001, "{}", gain(8.0 * f0));
        // An octave below, 8th order: 48 dB down, 1/256 in amplitude.
        assert!(gain(f0 / 2.0) < 1.0 / 200.0, "{}", gain(f0 / 2.0));
        assert!(gain(50.0) < 1e-6, "{}", gain(50.0));
    }

    /// The low-pass mirrors the high-pass: down 6 dB at its corner, keeps
    /// what is well below it and takes out what is an octave above.
    #[test]
    fn the_lowpass_keeps_whats_below_its_corner_and_takes_out_whats_above() {
        let f0 = 4000.0;
        let gain = |f: f64| {
            let mut x = sine(f, 48_000);
            lowpass4(&mut x, FS, f0);
            rms_mid(&x) / std::f64::consts::FRAC_1_SQRT_2
        };
        assert!((gain(f0) - 0.5).abs() < 0.01, "{}", gain(f0));
        assert!((gain(f0 / 8.0) - 1.0).abs() < 0.001, "{}", gain(f0 / 8.0));
        assert!(gain(2.0 * f0) < 1.0 / 200.0, "{}", gain(2.0 * f0));
    }

    /// Four stretches side by side give one run's bits, forward and
    /// backward, from any stream sample, for sound with silence in it, for a
    /// ring too long for the warm-up (a 50 Hz corner at 192 kHz) and for
    /// lengths about the stretches' own.
    #[test]
    fn stretches_side_by_side_give_the_bits_of_one_run() {
        let mut seed = 7u64;
        let mut noise = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            (seed >> 40) as f32 / 16_777_216.0 - 0.5
        };
        let group = LANES * LANE;
        for (fs, f0) in [(48_000.0, 1000.0), (96_000.0, 1000.0), (192_000.0, 50.0)] {
            for (n, start) in [(group - 1, 0), (group + 300, 77), (3 * group + 5, 1000)] {
                let mut x: Vec<f32> = (0..n).map(|_| 1e-3 * noise()).collect();
                x[n / 3..n / 2].fill(0.0);
                for q in BUTTERWORTH4_Q {
                    let section = Biquad::highpass(fs, f0, q);
                    for back in [false, true] {
                        let mut one = x.clone();
                        let (mut x1, mut x2, mut y1, mut y2) = (0.0f64, 0.0, 0.0, 0.0);
                        for k in 0..n {
                            let i = if back { n - 1 - k } else { k };
                            if ring_check_at(start + i as u64, back) {
                                floor_ring(&mut y1, &mut y2);
                            }
                            let x0 = f64::from(one[i]);
                            let y0 = section.step(x0, x1, x2, y1, y2);
                            (x2, x1, y2, y1) = (x1, x0, y1, y0);
                            one[i] = y0 as f32;
                        }
                        section.run_from(&mut x, start, back);
                        let same = x.iter().zip(&one).all(|(a, b)| a.to_bits() == b.to_bits());
                        assert!(same, "{fs} Hz, corner {f0}, {n} from {start}, back {back}");
                    }
                }
            }
        }
    }

    /// Forward then back, nothing is moved in time: a click's peak stays
    /// on its sample, as a tick's sub-events must.
    #[test]
    fn the_filters_move_nothing_in_time() {
        let mut x = vec![0.0f32; 4801];
        x[2400] = 1.0;
        highpass4(&mut x, FS, 1000.0);
        let peak = (0..x.len())
            .max_by(|&a, &b| x[a].abs().total_cmp(&x[b].abs()))
            .unwrap();
        assert_eq!(peak, 2400);
        // Symmetric about it, as only a zero-phase filter leaves it.
        for k in 1..200 {
            assert!((x[2400 - k] - x[2400 + k]).abs() < 1e-6, "{k}");
        }
    }

    /// The notch takes out its frequency, mains hum, and leaves the rest.
    #[test]
    fn the_notch_takes_out_its_frequency_only() {
        let gain = |f: f64| {
            let mut x = sine(f, 8 * 48_000);
            Biquad::notch(FS, 50.0, 30.0).filtfilt(&mut x);
            rms_mid(&x) / std::f64::consts::FRAC_1_SQRT_2
        };
        assert!(gain(50.0) < 1e-3, "{}", gain(50.0));
        assert!((gain(5000.0) - 1.0).abs() < 1e-3, "{}", gain(5000.0));
        assert!((gain(25.0) - 1.0).abs() < 0.01, "{}", gain(25.0));
    }

    /// The bits of `highpass4_from` of `x`, from stream sample `start`.
    fn plain(x: &[f32], start: usize, fs: f64, f0: f64) -> Vec<u32> {
        let mut y = x.to_vec();
        highpass4_from(&mut y, start as u64, fs, f0);
        y.iter().map(|v| v.to_bits()).collect()
    }

    /// The `f64` bits each pass of `highpass4_from` holds, run one sample
    /// at a time: the floor looked at before each stream sample
    /// `ring_check_at` names, as the definition of what [`Highpass4Reuse`]
    /// keeps.
    fn passes_by_sample(x: &[f32], start: u64, fs: f64, f0: f64) -> Vec<Vec<u64>> {
        let mut input = x.to_vec();
        let mut passes = Vec::new();
        for q in BUTTERWORTH4_Q {
            let f = Biquad::highpass(fs, f0, q);
            for back in [false, true] {
                let n = input.len();
                let mut ys = vec![0.0f64; n];
                let (mut x1, mut x2, mut y1, mut y2) = (0.0f64, 0.0, 0.0, 0.0);
                for p in 0..n {
                    let i = if back { n - 1 - p } else { p };
                    if ring_check_at(start + i as u64, back) {
                        floor_ring(&mut y1, &mut y2);
                    }
                    let x0 = input[i] as f64;
                    let y0 = f.step(x0, x1, x2, y1, y2);
                    (x2, x1, y2, y1) = (x1, x0, y1, y0);
                    ys[i] = y0;
                }
                input = ys.iter().map(|&v| v as f32).collect();
                passes.push(ys.iter().map(|v| v.to_bits()).collect());
            }
        }
        passes
    }

    /// Whether every pass `reuse` keeps holds the bits of
    /// [`passes_by_sample`] of window `x` from stream sample `start`.
    fn keeps_every_pass(reuse: &Highpass4Reuse, x: &[f32], start: u64, fs: f64) -> bool {
        let want = passes_by_sample(x, start, fs, 1500.0);
        reuse.start == start
            && (0..4).all(|k| {
                let kept: Vec<u64> = reuse.passes[k].iter().map(|v| v.to_bits()).collect();
                kept == want[k]
            })
    }

    /// Ticks and silences over and over, windows moved by steps of every
    /// kind: the output and each pass kept are the definition's bits.
    #[test]
    fn reused_windows_at_odd_steps_through_repeated_silences_keep_every_bit() {
        let tick = sine(3000.0, 4800);
        let mut x = Vec::new();
        for _ in 0..3 {
            x.extend(tick.iter().map(|v| v * 0.3));
            x.extend(std::iter::repeat_n(0.0f32, 3 * 48_000));
        }
        let w = 4 * 48_000;
        for step in [24_000usize, 24_001, 23_999, 4801] {
            let mut reuse = Highpass4Reuse::default();
            let mut start = 0;
            while start + w <= x.len() {
                let win = &x[start..start + w];
                let got: Vec<u32> = reuse
                    .run(win, start as u64, FS, 1500.0)
                    .iter()
                    .map(|v| v.to_bits())
                    .collect();
                assert!(got == plain(win, start, FS, 1500.0), "step {step}, {start}");
                assert!(
                    keeps_every_pass(&reuse, win, start as u64, FS),
                    "step {step}, {start}"
                );
                start += step;
            }
        }
    }

    /// Windows sliding along a stream as the live engine moves them, and
    /// every other way they can come: each run reusing the last gives
    /// `highpass4_from`'s bits exactly, through a digital silence long
    /// enough for the ring floor to act.
    #[test]
    fn a_sliding_window_reused_is_highpass4_bit_for_bit() {
        use crate::synth::{generate, SynthConfig};
        // Rate, noise, the digital silence and the sample that is no
        // number: a long silence the floor acts in, and a short one.
        for (rate, snr_db, silence, nan) in [
            (44_100u32, 30.0, (6.5, 10.5), 12.5),
            (48_000, 10.0, (6.5, 10.5), 12.5),
            (96_000, 0.0, (6.5, 10.5), 12.5),
            (44_100, 30.0, (8.0, 8.5), 9.0),
            (48_000, 10.0, (8.0, 8.5), 9.0),
            (96_000, 0.0, (8.0, 8.5), 9.0),
        ] {
            let synth = SynthConfig {
                duration_s: 14.0,
                sample_rate: rate,
                snr_db,
                ..Default::default()
            };
            let mut x = generate(&synth, |_| 280.0, |_| 0.0).samples;
            let fs = rate as f64;
            let s = |t: f64| (t * fs) as usize;
            // A knock, digital silence, and a sample that is no number.
            x[s(6.0)..s(6.01)].fill(0.9);
            x[s(silence.0)..s(silence.1)].fill(0.0);
            x[s(nan)] = f32::NAN;
            // (window start, end, rate) in seconds, in the order asked.
            let mut asks = vec![(0.0, 1.0, fs), (0.0, 1.5, fs), (0.0, 3.0, fs)];
            let mut t = 0.0;
            while t + 4.0 <= 13.0 {
                asks.push((t, t + 4.0, fs));
                t += 0.5;
            }
            asks.extend([
                (9.2, 13.0, fs),       // a step of other than 0.5 s
                (9.2, 12.0, fs),       // a window ending earlier
                (9.3, 13.5, 2.0 * fs), // another rate
                (9.3, 13.5, fs),
                (2.0, 6.0, fs),   // a window starting before the kept one
                (13.0, 14.0, fs), // one not overlapping it
            ]);
            let mut reuse = Highpass4Reuse::default();
            for (a, b, fs_ask) in asks {
                let w = &x[s(a)..s(b)];
                let got: Vec<u32> = reuse
                    .run(w, s(a) as u64, fs_ask, 1500.0)
                    .iter()
                    .map(|v| v.to_bits())
                    .collect();
                let want = plain(w, s(a), fs_ask, 1500.0);
                assert!(got == want, "{rate} Hz, {a}..{b} s");
                assert!(
                    keeps_every_pass(&reuse, w, s(a) as u64, fs_ask),
                    "{rate} Hz, {a}..{b} s"
                );
                // The floor acted: the silence, a second and more from
                // any sound, is all true zeros.
                let (q0, q1) = (silence.0.max(a) + 1.1, silence.1.min(b) - 1.1);
                if q1 > q0 && fs_ask == fs && b <= nan {
                    let quiet = &want[s(q0) - s(a)..s(q1) - s(a)];
                    assert!(quiet.iter().all(|&v| v == 0), "{rate} Hz, {a}..{b} s");
                }
            }
        }
    }

    /// A kept window whose sound is not the stream's any more (a feed
    /// started again at the same sample count) is not reused where it
    /// differs.
    #[test]
    fn a_reused_window_follows_a_changed_input() {
        let fs = FS;
        let x: Vec<f32> = (0..5 * 48_000)
            .map(|i| ((i as f64 * 0.37).sin() * (i as f64 * 0.0011).cos()) as f32)
            .collect();
        let mut reuse = Highpass4Reuse::default();
        reuse.run(&x[..192_000], 0, fs, 1500.0);
        let mut y = x[24_000..216_000].to_vec();
        for v in &mut y[50_000..50_100] {
            *v = -*v;
        }
        y[100_000] = 0.25;
        let got: Vec<u32> = reuse
            .run(&y, 24_000, fs, 1500.0)
            .iter()
            .map(|v| v.to_bits())
            .collect();
        assert!(got == plain(&y, 24_000, fs, 1500.0));
    }

    /// The filter as it ran before the ring floor: every sample summed in
    /// full, subnormals and all.
    fn run_in_full(f: &Biquad, x: &mut [f32]) {
        for pass in 0..2 {
            let (mut x1, mut x2, mut y1, mut y2) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            let mut step = |v: &mut f32| {
                let x0 = *v as f64;
                let y0 = f.b0 * x0 + f.b1 * x1 + f.b2 * x2 - f.a1 * y1 - f.a2 * y2;
                (x2, x1, y2, y1) = (x1, x0, y1, y0);
                *v = y0 as f32;
            };
            if pass == 0 {
                x.iter_mut().for_each(&mut step);
            } else {
                x.iter_mut().rev().for_each(&mut step);
            }
        }
    }

    /// Ticks, then 20 s of digital silence, then ticks again: the filters
    /// give every sample they gave summed in full, but for the sign of a
    /// zero, and the silence comes out as true zeros, not a ring of
    /// subnormals that made a long digital silence ten times slower
    /// (#2594 lane 46).
    #[test]
    fn digital_silence_reads_as_summed_in_full_without_a_subnormal_ring() {
        let tick = sine(3000.0, 4800);
        let mut x = Vec::new();
        x.extend(tick.iter().map(|v| v * 0.3));
        // 62 more puts a check one sample after the second ticks' onset,
        // where a floor on either past output alone, not both, would cut
        // a sample of the onset (Trevor 147).
        x.extend(std::iter::repeat_n(0.0f32, 20 * 48_000 + 62));
        x.extend(tick.iter().map(|v| v * 0.001));
        let quiet = 4800 + 48_000..4800 + 19 * 48_000;
        // The narrow notch rings for some 50 s before it falls that low.
        for (f, still) in [
            (Biquad::highpass(FS, 1500.0, BUTTERWORTH4_Q[0]), true),
            (Biquad::highpass(FS, 1500.0, BUTTERWORTH4_Q[1]), true),
            (Biquad::notch(FS, 50.0, 30.0), false),
        ] {
            let mut full = x.clone();
            run_in_full(&f, &mut full);
            let mut y = x.clone();
            f.filtfilt(&mut y);
            for (i, (a, b)) in y.iter().zip(&full).enumerate() {
                assert_eq!(a.abs().to_bits(), b.abs().to_bits(), "{f:?} sample {i}");
            }
            // The full sum rings below f32 there; the floored one is still.
            if still {
                assert!(y[quiet.clone()].iter().all(|v| v.to_bits() == 0), "{f:?}");
            }
        }
    }

    /// Where the ring floor is looked at moves no sample but for a zero's
    /// sign: `highpass4_from` at any start gives `highpass4`'s samples,
    /// through ticks, a digital silence and ticks again.
    #[test]
    fn the_floor_counted_from_any_stream_sample_moves_only_a_zeros_sign() {
        let tick = sine(3000.0, 4800);
        let mut x = Vec::new();
        x.extend(tick.iter().map(|v| v * 0.3));
        x.extend(std::iter::repeat_n(0.0f32, 5 * 48_000));
        x.extend(tick.iter().map(|v| v * 0.001));
        let mut at_zero = x.clone();
        highpass4(&mut at_zero, FS, 1500.0);
        for start in [1u64, 255, 256, 1000, 48_000 * 3600 + 77] {
            let mut y = x.clone();
            highpass4_from(&mut y, start, FS, 1500.0);
            for (i, (a, b)) in y.iter().zip(&at_zero).enumerate() {
                assert_eq!(a.abs().to_bits(), b.abs().to_bits(), "{start} sample {i}");
            }
        }
    }

    /// The backward passes' check falls one sample after the onset they
    /// meet running back out of a long silence (the end of the forward
    /// pass's ring after the first ticks), where a floor on either past
    /// output alone, not both, would cut a sample of it: every sample is
    /// still the full sum's but for a zero's sign.
    #[test]
    fn a_backward_check_just_after_an_onset_cuts_nothing() {
        let tick = sine(3000.0, 4800);
        for q in BUTTERWORTH4_Q {
            let f = Biquad::highpass(FS, 1500.0, q);
            // Lead with as many zeros as put the check the backward pass
            // makes after its onset (the forward output's last sound
            // before the silence) on the sample just after it.
            let take = |lead: usize| {
                let mut x = vec![0.0f32; lead];
                x.extend(tick.iter().map(|v| v * 0.3));
                x.extend(std::iter::repeat_n(0.0f32, 20 * 48_000));
                x.extend(tick.iter().map(|v| v * 0.001));
                x
            };
            let aligned = (0..RING_CHECK).find_map(|lead| {
                let mut fwd = take(lead);
                f.run_from(&mut fwd, 0, false);
                let half = &fwd[..fwd.len() / 2];
                let onset = half.iter().rposition(|v| *v != 0.0)?;
                (onset >= 1 && (onset - 1) % RING_CHECK == RING_CHECK - 1).then_some(lead)
            });
            let x = take(aligned.expect("a lead that aligns the check"));
            let mut full = x.clone();
            run_in_full(&f, &mut full);
            let mut y = x.clone();
            f.filtfilt(&mut y);
            for (i, (a, b)) in y.iter().zip(&full).enumerate() {
                assert_eq!(a.abs().to_bits(), b.abs().to_bits(), "{f:?} sample {i}");
            }
        }
    }

    /// A window that ends just after the first check where the floor acts
    /// (forward), then one that runs on from it: the state rebuilt there
    /// holds the floored older output, so every kept pass keeps every bit
    /// (Norm 76).
    #[test]
    fn a_reload_on_the_check_where_the_floor_first_acts_keeps_every_bit() {
        let tick = sine(3000.0, 4800);
        let mut x: Vec<f32> = tick.iter().map(|v| v * 0.3).collect();
        x.extend(std::iter::repeat_n(0.0f32, 4 * 48_000));
        let full = passes_by_sample(&x, 0, FS, 1500.0);
        let y: Vec<f64> = full[0].iter().map(|&b| f64::from_bits(b)).collect();
        let c = (2..y.len())
            .find(|&c| {
                ring_check_at(c as u64, false)
                    && y[c - 1] != 0.0
                    && y[c - 1].abs() < RING_FLOOR
                    && y[c - 2].abs() < RING_FLOOR
            })
            .expect("a check where the floor acts");
        for (s0, e1) in [(0usize, c + 1), (100, c + 1), (0, c + 2)] {
            let mut reuse = Highpass4Reuse::default();
            reuse.run(&x[s0..e1], s0 as u64, FS, 1500.0);
            let w = &x[s0 + 50..e1 + 1000];
            reuse.run(w, (s0 + 50) as u64, FS, 1500.0);
            assert!(
                keeps_every_pass(&reuse, w, (s0 + 50) as u64, FS),
                "{s0} {e1}"
            );
        }
    }
}
