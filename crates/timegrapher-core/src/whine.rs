//! Reduce USB whine (#3015): the steady lines some USB watch stands add,
//! 1 kHz apart (the USB full-speed frame rate), taken out one by one.
//!
//! Each line is followed by a closed-loop LMS sinusoid canceller
//! [`USB_WHINE_WIDTH_HZ`] wide, at k × 1000 × r Hz for k = 1 to
//! [`LINE_COUNT`] below half the sample rate. r, the USB frame clock on the
//! sound card's, is found from the sound itself, in blocks of
//! [`BLOCK_S`] counted from when the subtraction starts ([`estimate`]): a
//! pure function of the samples, so a reading live and the saved take's
//! read the same samples. It is
//! never a clock reading: [`crate::usbclock`] stays that, on the sound as
//! it came.
//!
//! The canceller is applied once, to the sound the beat engine reads.
//! Never filtered: the saved sound, its peak and clipping checks, and the
//! USB-line clock, which reads the very lines this takes out.
//!
//! Nothing is subtracted until the lines are found: until a block of
//! [`BLOCK_S`] shows them (the first, where the whine is there from the
//! start), the sound is read as it came. At each listed break
//! ([`Canceller::cut_here`]) r is kept, the lines' amplitudes are fitted
//! again over the part's first [`USB_WHINE_WARM_S`], and the subtraction
//! comes back in over [`USB_WHINE_RAMP_S`] (Norm 160 on #3024).

use realfft::num_complex::Complex;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use std::sync::mpsc::Sender;

/// The filter a take's beats are read through, as its session file keeps
/// it: absent is off, so a take kept before it reads as it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsbWhine {
    /// The sound as it came.
    #[default]
    Off,
    /// The lines' cancellers ([`Canceller`]). (A first try, 20 Hz notches,
    /// was never released.)
    V2,
}

impl UsbWhine {
    /// Said beside a take's clock where its sound was read through the
    /// filter, by the switch's own name (#3474); none when off.
    pub fn said(self) -> Option<&'static str> {
        (!self.is_off()).then_some("Reduce USB Whine on")
    }

    /// Whether the sound is filtered.
    pub fn is_off(&self) -> bool {
        *self == UsbWhine::Off
    }

    /// `x`, one recording from its first sample at `fs` samples a second,
    /// as the beats are read from it: filtered, or as it came when off.
    pub fn heard(self, x: &[f32], fs: f64) -> std::borrow::Cow<'_, [f32]> {
        match self.canceller(fs) {
            Some(mut n) => std::borrow::Cow::Owned(n.filtered(x)),
            None => std::borrow::Cow::Borrowed(x),
        }
    }

    /// The filter for sound at `fs` samples a second, from its first
    /// sample; none when off.
    pub fn canceller(self, fs: f64) -> Option<Canceller> {
        match self {
            UsbWhine::Off => None,
            UsbWhine::V2 => Some(Canceller::new(fs)),
        }
    }
}

/// The lines' spacing, Hz: the USB full-speed frame rate.
pub const LINE_STEP_HZ: f64 = 1000.0;

/// How many lines are taken out, from [`LINE_STEP_HZ`] up: those the
/// corpus's stands show, 15 to 50 dB over the floor.
pub const LINE_COUNT: u32 = 8;

/// Each line's canceller's width between its −3 dB points, Hz: the width
/// the lines were fitted at to make the reference the readings are held
/// to (Norm 160 on #3024). The LMS step is μ = π · width / fs.
pub const USB_WHINE_WIDTH_HZ: f64 = 0.1;

/// The subtraction comes in over this long where it starts, seconds,
/// raised cosine: switched on at once, it would be a step the size of the
/// lines.
pub const USB_WHINE_RAMP_S: f64 = 0.1;

/// At a listed break, the lines' amplitudes are fitted over this
/// long of its sound, seconds, at the r already found: the cancellers
/// would take 7 s to settle from nothing.
pub const USB_WHINE_WARM_S: f64 = 1.0;

/// The sound r is found from, seconds a block: long enough to part the
/// lines from a watch's own, 2.5 Hz apart and more, by 25 bins.
pub const BLOCK_S: f64 = 10.0;

/// How far from 1 r is looked for, parts per million: a sound card's
/// clock is within ±100 ppm.
pub const SEARCH_PPM: f64 = 300.0;

/// The search's step, parts per million: a quarter of the block's bin at
/// 8 kHz.
pub const SEARCH_STEP_PPM: f64 = 0.25;

/// A line counts as found where it stands this far over both its floor
/// and the comb about it, dB: a watch's own lines stand level with their
/// neighbours, a stand's 15 to 50 dB over theirs.
pub const ACCEPT_DB: f64 = 6.0;

/// A block names r where at least this many lines are found in it, so
/// that one line a watch's comb lands on can't name it.
pub const ACCEPT_LINES: usize = 3;

/// r moves to a block's when within this of the r in use, parts per
/// million (a block's r scatters by about ±0.3); further, only when
/// [`STEP_BLOCKS`] blocks in a row say so.
pub const STEP_PPM: f64 = 2.0;

/// See [`STEP_PPM`].
pub const STEP_BLOCKS: usize = 2;

/// The floor about a line is the median power within this of it, Hz.
const FLOOR_HZ: f64 = 400.0;

/// The comb about a line: the median power at these offsets from it, Hz,
/// either side (a watch's lines are 2.5 to 5 Hz apart at 18,000 to 36,000
/// bph).
const COMB_HZ: [f64; 9] = [2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0];

/// A canceller asked to keep its state ([`Canceller::keep_states`]) does so
/// this far apart, seconds.
const STATE_EVERY_S: f64 = 60.0;

/// The phasors are set again from their phases this often, samples.
const RESYNC: u64 = 4096;

/// One line: its frequency in cycles a sample, its phase in cycles, its
/// phasor and the phasor's step, and its amplitude: the line is
/// 2 Re(a · p).
#[derive(Debug, Clone)]
struct Line {
    step: f64,
    phase: f64,
    p: Complex<f64>,
    w: Complex<f64>,
    a: Complex<f64>,
}

impl Line {
    fn new(f: f64, fs: f64) -> Self {
        let mut l = Line {
            step: 0.0,
            phase: 0.0,
            p: Complex::new(1.0, 0.0),
            w: Complex::new(1.0, 0.0),
            a: Complex::new(0.0, 0.0),
        };
        l.retune(f, fs);
        l
    }

    /// The line at a new frequency `f`, its phase kept.
    fn retune(&mut self, f: f64, fs: f64) {
        self.step = f / fs;
        self.w = Complex::from_polar(1.0, TAU * self.step);
    }

    fn resync(&mut self) {
        self.p = Complex::from_polar(1.0, TAU * self.phase);
    }

    /// On to the next sample; `at` the samples taken in so far.
    fn advance(&mut self, at: u64) {
        self.phase = (self.phase + self.step).fract();
        if at.is_multiple_of(RESYNC) {
            self.resync();
        } else {
            self.p *= self.w;
        }
    }
}

/// Where the canceller is.
#[derive(Debug, Clone, Copy)]
enum Mode {
    /// Looking for the lines in the block being gathered: nothing taken
    /// out.
    Seeking,
    /// r known, the part's first [`USB_WHINE_WARM_S`] being gathered:
    /// nothing taken out until the amplitudes are fitted to it.
    Warming,
    /// Taking the lines out, the subtraction ramped in from the sample
    /// after `from` were taken in.
    Running { from: u64 },
}

/// The lines' cancellers run forward over a stream, from its first
/// sample, in f64, their state carried from one block to the next: the
/// same output whatever size of block the sound comes in.
#[derive(Debug, Clone)]
pub struct Canceller {
    fs: f64,
    mu: f64,
    ramp: u64,
    block: usize,
    warm: usize,
    /// r in use, once found.
    r: Option<f64>,
    lines: Vec<Line>,
    mode: Mode,
    /// Samples taken in so far.
    at: u64,
    /// The sound as it came since the block began.
    gathered: Vec<f32>,
    /// The warm-up's least-squares sums, taken a sample at a time as it
    /// comes so no one block does the whole fit (Norm 161 on #3028).
    warming: Option<Sums>,
    /// A step of r named by the blocks in a row so far, and how many.
    step: Option<(f64, usize)>,
    /// What [`Canceller::look_ahead`] found: a block's first sample, and
    /// the r it names.
    ahead: Vec<(u64, Option<f64>)>,
    /// Whether r is found from the sound ([`Canceller::new`]), or only
    /// given ([`Canceller::following`]).
    seeks: bool,
    /// Where its state goes every [`STATE_EVERY_S`], and from which sample
    /// on the next does ([`Canceller::keep_states`]).
    states: Option<(Sender<Canceller>, u64)>,
}

impl Canceller {
    /// The canceller for sound at `fs` samples a second, from its first
    /// sample.
    pub fn new(fs: f64) -> Self {
        Canceller {
            fs,
            mu: PI * USB_WHINE_WIDTH_HZ / fs,
            ramp: (USB_WHINE_RAMP_S * fs).round().max(1.0) as u64,
            block: (BLOCK_S * fs).round() as usize,
            warm: (USB_WHINE_WARM_S * fs).round() as usize,
            r: None,
            lines: Vec::new(),
            mode: Mode::Seeking,
            at: 0,
            gathered: Vec::new(),
            warming: None,
            step: None,
            ahead: Vec::new(),
            seeks: true,
            states: None,
        }
    }

    /// A canceller that never looks for r itself but takes it from
    /// [`Canceller::follow`]: the one the microphone is heard through,
    /// given the r its reading has found, so no block is searched where
    /// the sound is played. Nothing is taken out until r is given; then
    /// the amplitudes are fitted over [`USB_WHINE_WARM_S`] and the
    /// subtraction ramps in.
    pub fn following(fs: f64) -> Self {
        Canceller {
            seeks: false,
            ..Self::new(fs)
        }
    }

    /// For [`Canceller::following`]: follow the lines at `r` from the next
    /// sample, retuned in place, each line's phase kept, where r was
    /// already given; warmed and ramped in where it was not.
    pub fn follow(&mut self, r: f64) {
        match self.r {
            Some(now) if now == r => {}
            Some(_) => self.retune(r),
            None => {
                self.r = Some(r);
                self.lines = Self::freqs(self.fs, r)
                    .into_iter()
                    .map(|f| Line::new(f, self.fs))
                    .collect();
                self.warm_again();
            }
        }
    }

    /// Send its state to `to` every [`STATE_EVERY_S`] or so from now on: run
    /// on from one, the sound after it comes out as it does here, with none
    /// before it filtered again (#4693).
    pub(crate) fn keep_states(&mut self, to: Sender<Canceller>) {
        self.states = Some((to, self.at));
    }

    /// Keep the state where one is due and no block is part gathered, which
    /// is most of what a state holds.
    fn keep_state(&mut self) {
        let due = |s: &(_, u64)| self.at >= s.1 && self.gathered.is_empty();
        let Some((to, _)) = self.states.take_if(|s| due(s)) else {
            return;
        };
        let mut state = self.clone();
        state.ahead = Vec::new();
        // Refused only where no one wants them any more.
        if to.send(state).is_ok() {
            self.states = Some((to, self.at + (STATE_EVERY_S * self.fs) as u64));
        }
    }

    /// The samples taken in so far.
    pub(crate) fn at(&self) -> usize {
        self.at as usize
    }

    /// The r in use, the USB frame clock against the sound card's, once
    /// found: never a clock reading ([`crate::usbclock`] is that).
    pub fn ratio(&self) -> Option<f64> {
        self.r
    }

    /// The lines' frequencies at ratio `r`, below half the sample rate.
    fn freqs(fs: f64, r: f64) -> Vec<f64> {
        (1..=LINE_COUNT)
            .map(|k| f64::from(k) * LINE_STEP_HZ * r)
            .take_while(|&f| f < fs / 2.0)
            .collect()
    }

    /// How many lines are followed: none until r is found.
    pub fn count(&self) -> usize {
        self.lines.len()
    }

    /// Whether the lines are being taken out (or coming in).
    pub fn running(&self) -> bool {
        matches!(self.mode, Mode::Running { .. })
    }

    /// A listed break comes before the next sample: the sound either
    /// side of it was not one recording, so each line's phase jumps. r is
    /// kept (a take is one input). Nothing is taken out until the lines'
    /// amplitudes are fitted again over the part's first
    /// [`USB_WHINE_WARM_S`]; then the subtraction ramps in. Before r is
    /// found, the block being gathered starts again here. A cut where
    /// nothing has come since the last is that one.
    pub fn cut_here(&mut self) {
        if self.gathered.is_empty() && self.warming.is_none() && !self.running() {
            return;
        }
        self.gathered.clear();
        self.step = None;
        if self.r.is_some() {
            self.warm_again();
        } else {
            self.mode = Mode::Seeking;
        }
    }

    /// Filter `x`, the next samples of the stream, in place.
    pub fn run(&mut self, mut x: &mut [f32]) {
        while !x.is_empty() {
            let Mode::Running { from } = self.mode else {
                self.before_running(x[0]);
                x = &mut x[1..];
                continue;
            };
            // Up to the block's end; a follower searches no block.
            let mut n = x.len();
            if self.seeks {
                n = n.min(self.block - self.gathered.len());
                self.gathered.extend_from_slice(&x[..n]);
            }
            let (now, later) = x.split_at_mut(n);
            self.take_out(now, from);
            if self.gathered.len() == self.block {
                self.track();
                self.keep_state();
            }
            x = later;
        }
    }

    /// The lines taken out of `x`, all of it while running since `from`.
    /// They are worked side by side in arrays, so the compiler takes
    /// several at once; their sum keeps the lines' order, so it is the
    /// same to the bit as line by line (#4693).
    fn take_out(&mut self, mut x: &mut [f32], from: u64) {
        const N: usize = LINE_COUNT as usize;
        while !x.is_empty() {
            // Up to the sample where the phasors are set again.
            let n = ((RESYNC - self.at % RESYNC) as usize).min(x.len());
            let (now, later) = x.split_at_mut(n);
            // A place with no line (at half the sample rate or over)
            // stays 0.
            let of = |f: fn(&Line) -> f64| -> [f64; N] {
                std::array::from_fn(|k| self.lines.get(k).map_or(0.0, f))
            };
            let (mut p_re, mut p_im) = (of(|l| l.p.re), of(|l| l.p.im));
            let (mut a_re, mut a_im) = (of(|l| l.a.re), of(|l| l.a.im));
            let (w_re, w_im) = (of(|l| l.w.re), of(|l| l.w.im));
            let (mut phase, step) = (of(|l| l.phase), of(|l| l.step));
            for (v, since) in now.iter_mut().zip(self.at - from..) {
                let mut each = [0.0; N];
                for k in 0..N {
                    each[k] = 2.0 * (a_re[k] * p_re[k] - a_im[k] * p_im[k]);
                }
                let x = f64::from(*v);
                let est: f64 = each.iter().sum();
                let g = self.mu * (x - est);
                for k in 0..N {
                    a_re[k] += g * p_re[k];
                    a_im[k] += g * -p_im[k];
                    let re = p_re[k] * w_re[k] - p_im[k] * w_im[k];
                    p_im[k] = p_re[k] * w_im[k] + p_im[k] * w_re[k];
                    p_re[k] = re;
                    // Each is under 1, so this is their sum's fraction.
                    let on = phase[k] + step[k];
                    phase[k] = if on >= 1.0 { on - 1.0 } else { on };
                }
                let ramp = if since >= self.ramp {
                    1.0
                } else {
                    0.5 - 0.5 * (PI * since as f64 / self.ramp as f64).cos()
                };
                *v = (x - ramp * est) as f32;
            }
            self.at += n as u64;
            for (k, l) in self.lines.iter_mut().enumerate() {
                l.p = Complex::new(p_re[k], p_im[k]);
                l.a = Complex::new(a_re[k], a_im[k]);
                l.phase = phase[k];
                if self.at.is_multiple_of(RESYNC) {
                    l.resync();
                }
            }
            x = later;
        }
    }

    /// Search the whole blocks of `x`, the stream's next samples, for r
    /// now, side by side over the machine's cores, for [`Canceller::run`]
    /// to use as it comes to each (#4693). Nothing it gives changes: a
    /// block's search rests on that block's sound alone, and a block that
    /// comes to start elsewhere (after a step of r) is searched then.
    pub fn look_ahead(&mut self, x: &[f32]) {
        // Where the block being gathered starts, or will after the
        // warm-up, before or after the next sample.
        let warm_left = match self.mode {
            Mode::Warming => self.warm - self.warming.as_ref().map_or(0, |w| w.n),
            _ => 0,
        };
        let sound: Vec<f32> = (self.gathered.iter())
            .chain(x.iter().skip(warm_left))
            .copied()
            .collect();
        let start = self.at + warm_left as u64 - self.gathered.len() as u64;
        let blocks: Vec<&[f32]> = sound.chunks_exact(self.block).collect();
        let found = crate::cores::on_every_core(&blocks, |b| estimate(b, self.fs));
        self.ahead = (start..).step_by(self.block).zip(found).collect();
    }

    /// r as the block just gathered names it.
    fn named(&self) -> Option<f64> {
        let start = self.at - self.gathered.len() as u64;
        match self.ahead.iter().find(|a| a.0 == start) {
            Some(a) => a.1,
            None => estimate(&self.gathered, self.fs),
        }
    }

    /// `x` filtered, the canceller's state moved on.
    pub fn filtered(&mut self, x: &[f32]) -> Vec<f32> {
        let mut y = x.to_vec();
        self.run(&mut y);
        y
    }

    /// The next sample `v` while seeking or warming: nothing is taken out.
    fn before_running(&mut self, v: f32) {
        self.at += 1;
        // The warm-up is summed as it comes; a follower searches no block.
        if matches!(self.mode, Mode::Warming) {
            let n = self.lines.len();
            (self.warming.get_or_insert_with(|| Sums::new(n))).add(v, &self.lines);
        } else if self.seeks {
            self.gathered.push(v);
        }
        for l in &mut self.lines {
            l.advance(self.at);
        }
        self.after_gathered();
        self.keep_state();
    }

    /// Once the block, or the warm-up, is whole: the lines found, or
    /// their amplitudes fitted.
    fn after_gathered(&mut self) {
        match self.mode {
            Mode::Seeking if self.gathered.len() == self.block => match self.named() {
                Some(r) => {
                    self.r = Some(r);
                    self.lines = Self::freqs(self.fs, r)
                        .into_iter()
                        .map(|f| Line::new(f, self.fs))
                        .collect();
                    self.warm_on_gathered();
                }
                None => self.gathered.clear(),
            },
            Mode::Warming if self.warming.as_ref().is_some_and(|w| w.n == self.warm) => {
                let sums = self.warming.take().expect("summed");
                self.warm_on(sums);
            }
            _ => {}
        }
    }

    /// The lines' amplitudes fitted over the sound gathered, by least
    /// squares at the r in use, their phases set to run on from the next
    /// sample; then the subtraction ramps in.
    fn warm_on_gathered(&mut self) {
        let steps: Vec<f64> = self.lines.iter().map(|l| l.step).collect();
        let mut sums = Sums::new(steps.len());
        for &v in &self.gathered {
            sums.add_at(v, &steps);
        }
        self.warm_on(sums);
    }

    /// The lines' amplitudes from the least-squares `sums` of the sound
    /// just before the next sample, their phases set to run on from it;
    /// then the subtraction ramps in.
    fn warm_on(&mut self, sums: Sums) {
        let n = sums.n;
        let a = sums.solve();
        for (l, a) in self.lines.iter_mut().zip(a) {
            // The fit's phase is 0 at the first sample gathered; the next
            // sample is `n` steps on.
            l.phase = (n as f64 * l.step).fract();
            l.resync();
            l.a = a;
        }
        self.gathered.clear();
        self.mode = Mode::Running { from: self.at };
    }

    /// A block gathered while running: r follows it where it names one
    /// near, or steps where [`STEP_BLOCKS`] in a row name one further,
    /// the amplitudes then fitted again as after a break.
    fn track(&mut self) {
        let found = self.named();
        self.gathered.clear();
        let (Some(new), Some(r)) = (found, self.r) else {
            self.step = None;
            return;
        };
        let ppm = |a: f64, b: f64| ((a - b) / b).abs() * 1e6;
        if ppm(new, r) <= STEP_PPM {
            self.step = None;
            self.retune(new);
            return;
        }
        let n = match self.step {
            Some((s, n)) if ppm(new, s) <= STEP_PPM => n + 1,
            _ => 1,
        };
        if n < STEP_BLOCKS {
            self.step = Some((new, n));
            return;
        }
        self.step = None;
        self.retune(new);
        self.warm_again();
    }

    /// Fit the lines' amplitudes again, from the next sample, over
    /// [`USB_WHINE_WARM_S`], nothing taken out meanwhile.
    fn warm_again(&mut self) {
        self.gathered.clear();
        self.warming = None;
        self.mode = Mode::Warming;
    }

    fn retune(&mut self, r: f64) {
        self.r = Some(r);
        for (l, f) in self.lines.iter_mut().zip(Self::freqs(self.fs, r)) {
            l.retune(f, self.fs);
        }
    }

    /// A canceller already following lines at `r`, from nothing, the
    /// subtraction full from the first sample, r never moved: for the
    /// tests of its response.
    #[cfg(test)]
    pub(crate) fn at_ratio(fs: f64, r: f64) -> Self {
        let mut c = Self::new(fs);
        c.block = usize::MAX;
        c.r = Some(r);
        c.lines = Self::freqs(fs, r)
            .into_iter()
            .map(|f| Line::new(f, fs))
            .collect();
        c.ramp = 1;
        c.mode = Mode::Running { from: 0 };
        c
    }
}

/// The lines' r looked for in sound read with the filter off, for what is
/// heard to follow it (Hugh 143 on #3028): each [`BLOCK_S`] block as it
/// came names r where [`estimate`] finds the lines, the latest kept.
/// Nothing is taken out of anything.
#[derive(Debug, Clone)]
pub struct Finder {
    fs: f64,
    block: usize,
    gathered: Vec<f32>,
    r: Option<f64>,
}

impl Finder {
    pub fn new(fs: f64) -> Self {
        Finder {
            fs,
            block: (BLOCK_S * fs).round() as usize,
            gathered: Vec::new(),
            r: None,
        }
    }

    /// Take in `x`, sound as it came, looking for the lines in each block
    /// as it fills.
    pub fn push(&mut self, mut x: &[f32]) {
        while !x.is_empty() {
            let n = (self.block - self.gathered.len()).min(x.len());
            self.gathered.extend_from_slice(&x[..n]);
            x = &x[n..];
            if self.gathered.len() == self.block {
                if let Some(r) = estimate(&self.gathered, self.fs) {
                    self.r = Some(r);
                }
                self.gathered.clear();
            }
        }
    }

    /// A break: the block being gathered starts again; r is kept.
    pub fn cut_here(&mut self) {
        self.gathered.clear();
    }

    /// The r the latest block that named one found.
    pub fn ratio(&self) -> Option<f64> {
        self.r
    }
}

/// The amplitudes `a_k` that best fit `x` as Σ 2 Re(a_k e^{j2π s_k n}),
/// n from 0, by least squares, for lines of `steps` cycles a sample, the
/// whole fit at once: the fit as it was before [`Sums`], kept for the
/// test that the sums give it to the bit.
#[cfg(test)]
fn fit(x: &[f32], steps: &[f64]) -> Vec<Complex<f64>> {
    let m = 2 * steps.len();
    let mut ata = vec![0.0f64; m * m];
    let mut atb = vec![0.0f64; m];
    let mut row = vec![0.0f64; m];
    for (n, &v) in x.iter().enumerate() {
        for (k, s) in steps.iter().enumerate() {
            let (sin, cos) = (TAU * (n as f64 * s).fract()).sin_cos();
            row[2 * k] = cos;
            row[2 * k + 1] = sin;
        }
        for i in 0..m {
            atb[i] += row[i] * f64::from(v);
            for j in i..m {
                ata[i * m + j] += row[i] * row[j];
            }
        }
    }
    for i in 0..m {
        for j in 0..i {
            ata[i * m + j] = ata[j * m + i];
        }
    }
    let c = solve(ata, atb, m);
    (0..steps.len())
        .map(|k| Complex::new(c[2 * k] / 2.0, -c[2 * k + 1] / 2.0))
        .collect()
}

/// The least-squares sums `AᵀA` and `Aᵀx` of a fit of lines to sound,
/// taken a sample at a time, its n from 0 at the first: the same sums in
/// the same order however the sound comes.
#[derive(Debug, Clone)]
struct Sums {
    m: usize,
    ata: Vec<f64>,
    atb: Vec<f64>,
    row: Vec<f64>,
    /// Samples summed so far.
    n: usize,
}

impl Sums {
    fn new(lines: usize) -> Self {
        let m = 2 * lines;
        Sums {
            m,
            ata: vec![0.0; m * m],
            atb: vec![0.0; m],
            row: vec![0.0; m],
            n: 0,
        }
    }

    /// The next sample `v`, for `lines`.
    fn add(&mut self, v: f32, lines: &[Line]) {
        for (k, l) in lines.iter().enumerate() {
            self.set_row(k, l.step);
        }
        self.sum_row(v);
    }

    /// The next sample `v`, for lines of `steps` cycles a sample.
    fn add_at(&mut self, v: f32, steps: &[f64]) {
        for (k, &s) in steps.iter().enumerate() {
            self.set_row(k, s);
        }
        self.sum_row(v);
    }

    fn set_row(&mut self, k: usize, s: f64) {
        let (sin, cos) = (TAU * (self.n as f64 * s).fract()).sin_cos();
        self.row[2 * k] = cos;
        self.row[2 * k + 1] = sin;
    }

    fn sum_row(&mut self, v: f32) {
        let m = self.m;
        for i in 0..m {
            self.atb[i] += self.row[i] * f64::from(v);
            for j in i..m {
                self.ata[i * m + j] += self.row[i] * self.row[j];
            }
        }
        self.n += 1;
    }

    /// The amplitudes `a_k` the sums name.
    fn solve(mut self) -> Vec<Complex<f64>> {
        let m = self.m;
        for i in 0..m {
            for j in 0..i {
                self.ata[i * m + j] = self.ata[j * m + i];
            }
        }
        let c = solve(self.ata, self.atb, m);
        // c_cos cos θ + c_sin sin θ = 2 Re(a e^{jθ}) where a = (c_cos − j c_sin) / 2.
        (0..m / 2)
            .map(|k| Complex::new(c[2 * k] / 2.0, -c[2 * k + 1] / 2.0))
            .collect()
    }
}

/// `a x = b`, `a` being `m` × `m`, by Gaussian elimination with partial
/// pivoting: zeros where it is singular.
fn solve(mut a: Vec<f64>, mut b: Vec<f64>, m: usize) -> Vec<f64> {
    for c in 0..m {
        let p = (c..m)
            .max_by(|&i, &j| a[i * m + c].abs().total_cmp(&a[j * m + c].abs()))
            .unwrap_or(c);
        if a[p * m + c].abs() < 1e-9 {
            return vec![0.0; m];
        }
        if p != c {
            for j in 0..m {
                a.swap(c * m + j, p * m + j);
            }
            b.swap(c, p);
        }
        for i in c + 1..m {
            let f = a[i * m + c] / a[c * m + c];
            for j in c..m {
                a[i * m + j] -= f * a[c * m + j];
            }
            b[i] -= f * b[c];
        }
    }
    let mut x = vec![0.0; m];
    for c in (0..m).rev() {
        let s: f64 = (c + 1..m).map(|j| a[c * m + j] * x[j]).sum();
        x[c] = (b[c] - s) / a[c * m + c];
    }
    x
}

/// The power spectrum of a block, Hann-windowed and zero-padded to twice
/// its length or more (a power of two), and its bin width, Hz.
fn spectrum(x: &[f32], fs: f64) -> (Vec<f64>, f64) {
    let n = x.len();
    let size = (2 * n).next_power_of_two();
    let (fft, _) = crate::dsp::real_fft_plans(size);
    let mut buf = fft.make_input_vec();
    for (i, (b, &v)) in buf.iter_mut().zip(x).enumerate() {
        *b = f64::from(v) * (0.5 - 0.5 * (TAU * i as f64 / n as f64).cos());
    }
    let mut spec = fft.make_output_vec();
    let p = match fft.process(&mut buf, &mut spec) {
        Ok(()) => spec.iter().map(|c| c.norm_sqr()).collect(),
        Err(_) => vec![0.0; size / 2 + 1],
    };
    (p, fs / size as f64)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// r, the lines' spacing over [`LINE_STEP_HZ`], named by `x`, a block of
/// sound as it came at `fs`; none where fewer than [`ACCEPT_LINES`] lines
/// stand [`ACCEPT_DB`] over both their floor and the comb about them. A
/// watch's own lines, level with their neighbours, never do. The best of
/// a search over ±[`SEARCH_PPM`] scores the lines together; then each
/// found line's peak, a parabola through its three bins, names r, weighted
/// by its order squared and its height over its floor.
pub fn estimate(x: &[f32], fs: f64) -> Option<f64> {
    if x.len() < 2 {
        return None;
    }
    let (p, df) = spectrum(x, fs);
    let bin = |f: f64| ((f / df).round() as usize).min(p.len() - 2).max(1);
    let at = |f: f64| p[bin(f) - 1].max(p[bin(f)]).max(p[bin(f) + 1]);
    let top = fs / 2.0 - FLOOR_HZ - COMB_HZ[COMB_HZ.len() - 1];
    let ks: Vec<f64> = (1..=LINE_COUNT)
        .map(|k| f64::from(k) * LINE_STEP_HZ)
        .take_while(|&f| f * (1.0 + SEARCH_PPM * 1e-6) < top)
        .collect();
    let floor: Vec<f64> = ks
        .iter()
        .map(|&f| median(p[bin(f - FLOOR_HZ)..=bin(f + FLOOR_HZ)].to_vec()).max(f64::MIN_POSITIVE))
        .collect();
    let scores = |r: f64| -> Vec<f64> {
        ks.iter()
            .zip(&floor)
            .map(|(&k, &fl)| {
                let f = k * r;
                let comb = median(
                    COMB_HZ
                        .iter()
                        .flat_map(|&o| [at(f - o), at(f + o)])
                        .collect(),
                );
                10.0 * (at(f) / fl.max(comb)).log10()
            })
            .collect()
    };
    let steps = (SEARCH_PPM / SEARCH_STEP_PPM).round() as i64;
    let (_, best) = (-steps..=steps)
        .map(|i| 1.0 + i as f64 * SEARCH_STEP_PPM * 1e-6)
        .map(|r| (scores(r).iter().sum::<f64>(), r))
        .fold(
            (f64::NEG_INFINITY, 1.0),
            |m, s| if s.0 > m.0 { s } else { m },
        );
    let found = scores(best);
    if found.iter().filter(|&&s| s >= ACCEPT_DB).count() < ACCEPT_LINES {
        return None;
    }
    let (mut num, mut den) = (0.0, 0.0);
    for ((&k, &fl), _) in ks
        .iter()
        .zip(&floor)
        .zip(&found)
        .filter(|(_, s)| **s >= ACCEPT_DB)
    {
        let c = bin(k * best);
        let i = [c - 1, c, c + 1]
            .into_iter()
            .max_by(|&a, &b| p[a].total_cmp(&p[b]))
            .unwrap_or(c)
            .clamp(1, p.len() - 2);
        let (a, b, c) = (p[i - 1].ln(), p[i].ln(), p[i + 1].ln());
        let curve = a - 2.0 * b + c;
        let d = if curve < 0.0 {
            0.5 * (a - c) / curve
        } else {
            0.0
        };
        let w = (k / LINE_STEP_HZ).powi(2) * (p[i] / fl).min(1e4);
        num += w * (i as f64 + d) * df / k;
        den += w;
    }
    (den > 0.0).then(|| num / den)
}

#[cfg(test)]
#[path = "whine_tests.rs"]
mod tests;
