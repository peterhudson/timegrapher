//! The sound card's clock error, read from the recording itself.
//!
//! A USB microphone hears its own bus: the host sends a start-of-frame
//! packet every millisecond, and the card's supply carries it into the
//! audio as faint lines at exact multiples of 1 kHz. Those lines run on the
//! host's clock, so where they land on the card's clock gives the card's
//! error with no system-clock log at all. On the stored takes the lines
//! from 3 to 10 kHz agree with one another within 0.1 ppm and with the
//! NTP clock logs within about 1 ppm (0.1 s/d). That is true of those takes
//! only: the lines always carry the host crystal's own error, which internet
//! time doesn't correct, and two other computers' ran 11 to 12 and 54 ppm
//! fast (#4356). A card with no such lines (a non-USB input, a clean supply)
//! gives no answer.
//!
//! The lines time the card against whichever crystal makes the 1 ms
//! frames: behind a hub, dock or Thunderbolt device with its own USB
//! controller, that one's, not the computer's. A reading past most
//! sound cards' crystals ([`MAX_CARD_PPM`]) is kept, but applied only where
//! the card's timing against the computer's clock agrees with it
//! ([`UsbClock::applies`], #2283, #3920).

use crate::clock::{ClockFit, Timing, DISAGREE_PPM, DISAGREE_SE, MIN_POINTS};
use realfft::num_complex::Complex;
use rustfft::FftPlanner;
use serde::Serialize;

/// The card's error from the USB lines. Written with a `withheld` reason,
/// [`IMPLAUSIBLE`], when the sound alone doesn't let it be applied
/// ([`UsbClock::withheld`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UsbClock {
    /// Positive: the card's clock runs fast, as in [`crate::clockstore`].
    pub ppm: f64,
    /// Lines that stood clear of the noise and agreed.
    pub lines: usize,
    /// Largest difference between those lines, ppm.
    pub spread_ppm: f64,
}

/// Largest sound-card clock error, ppm either way, the USB lines are
/// applied with on their own (Norm on #2283): an ordinary crystal's tolerance,
/// temperature and ageing approach but stay under it, where cards are
/// typically 10 to 50 ppm off ([`crate::clock`]). A reading past it times
/// the card against another crystal, such as a hub's or a Thunderbolt
/// device's USB controller (#2291 read +151.1 ppm through one; #2292, the
/// same microphone plugged in direct, +9.3 ppm). It lies inside the
/// search, the ±200 ppm `SEARCH_PPM`. A card can be that far off too, so
/// one past it applies where the card's timing agrees
/// ([`UsbClock::applies`], #3920).
pub const MAX_CARD_PPM: f64 = 100.0;

/// Seconds the card must be timed against the computer's clock before that
/// can say whether lines past [`MAX_CARD_PPM`] are the card's own (Norm on
/// #3920): of the stored clock logs' 3-minute windows, 413 of the 420 sure
/// enough lie within [`DISAGREE_PPM`] of the hours round them, and waiting
/// longer gains almost nothing.
pub const TIMED_MIN_S: f64 = 180.0;

/// Seconds of listening before a live card is first timed, each minute
/// after: the minute after [`TIMED_MIN_S`], since the timing's entries end a
/// second short of the sound heard. [`LiveClock::read_note`] says "4 minutes
/// or more": an unsure timing takes longer.
pub const TIMED_FROM_S: f64 = TIMED_MIN_S + 60.0;

/// Why a USB-line reading is not applied: it is past [`MAX_CARD_PPM`].
pub const IMPLAUSIBLE: &str = "usb_lines_implausible";

impl Serialize for UsbClock {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let withheld = self.withheld();
        let mut st = s.serialize_struct("UsbClock", 3 + usize::from(withheld.is_some()))?;
        st.serialize_field("ppm", &self.ppm)?;
        st.serialize_field("lines", &self.lines)?;
        st.serialize_field("spread_ppm", &self.spread_ppm)?;
        if let Some(w) = withheld {
            st.serialize_field("withheld", w)?;
        }
        st.end()
    }
}

/// What the card's timing against the computer's clock says of a USB-line
/// reading ([`UsbClock::judged`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Judged {
    /// Within [`MAX_CARD_PPM`]: it applies, whatever the timing.
    Within,
    /// Past it, and the timing agrees: the card really is that far off.
    Agrees,
    /// Past it, and the timing doesn't agree, as behind a hub.
    Apart,
    /// Past it, with no timing long and sure enough to say.
    Unsettled,
}

impl UsbClock {
    /// The reading judged by `timing`, the card's against the computer's
    /// clock (Norm on #3920). The lines time the card against the USB
    /// clock, so behind a hub with a crystal of its own the two differ by
    /// that crystal's error. A timing says only from [`TIMED_MIN_S`] and
    /// [`MIN_POINTS`] entries on, and with [`DISAGREE_SE`] of its standard
    /// errors within [`DISAGREE_PPM`]. How far apart they may be never
    /// widens with that error, or a poor timing would agree with anything.
    pub fn judged(&self, timing: Option<&Timing>) -> Judged {
        if self.ppm.abs() <= MAX_CARD_PPM {
            return Judged::Within;
        }
        let sure = |t: &&Timing| {
            t.span_s >= TIMED_MIN_S
                && t.points >= MIN_POINTS
                && DISAGREE_SE * t.ppm_sd <= DISAGREE_PPM
        };
        match timing.filter(sure) {
            Some(t) if (self.ppm - t.ppm).abs() <= DISAGREE_PPM => Judged::Agrees,
            Some(_) => Judged::Apart,
            None => Judged::Unsettled,
        }
    }

    /// Whether the reading corrects the rates: the one check every surface
    /// takes it through, live and saved alike (#2283). It does within
    /// [`MAX_CARD_PPM`] either way, exactly at it included, and past it
    /// where `timing` agrees ([`UsbClock::judged`]).
    pub fn applies(&self, timing: Option<&Timing>) -> bool {
        matches!(self.judged(timing), Judged::Within | Judged::Agrees)
    }

    /// The reading when it applies ([`UsbClock::applies`]).
    pub fn applied(self, timing: Option<&Timing>) -> Option<UsbClock> {
        self.applies(timing).then_some(self)
    }

    /// Why the reading is not applied on the sound alone, with no timing of
    /// its card, [`IMPLAUSIBLE`]; `None` when it is.
    pub fn withheld(&self) -> Option<&'static str> {
        (!self.applies(None)).then_some(IMPLAUSIBLE)
    }

    /// The card's error read, whole ppm, with no sign; one within half a
    /// ppm past [`MAX_CARD_PPM`] is rounded up, so it never reads as within
    /// it (Hugh on #2297).
    fn whole_ppm(&self) -> String {
        let size = self.ppm.abs();
        let whole = if size.round() <= MAX_CARD_PPM {
            size.ceil()
        } else {
            size.round()
        };
        format!("{whole:.0}")
    }

    /// What a reader is told of a reading not applied, in a line (Hugh on
    /// #2283).
    pub(crate) fn not_used_short(&self) -> String {
        format!("USB lines not used: card read {} ppm off", self.whole_ppm())
    }

    /// Why a reading judged by `timing` is not applied, in full, with what
    /// the user can do (Hugh on #2283, #3920); `None` when it applies.
    pub fn not_used_text(&self, timing: Option<&Timing>) -> Option<String> {
        let judged = self.judged(timing);
        matches!(judged, Judged::Apart | Judged::Unsettled)
            .then(|| self.not_used_words(judged == Judged::Apart))
    }

    /// The caveat of a reading not applied to a take on the clock `fit`,
    /// which says what the take's clock log measured.
    pub(crate) fn not_used(&self, fit: Option<&ClockFit>) -> crate::measure::Caveat {
        let timing = fit.and_then(ClockFit::timing);
        crate::measure::Caveat::UsbLinesNotUsed {
            ppm: self.ppm,
            clock_disagrees: self.judged(timing.as_ref()) == Judged::Apart,
        }
    }

    /// [`UsbClock::not_used_text`]'s words, where the computer's clock says
    /// otherwise (`apart`) or there is nothing to say.
    pub(crate) fn not_used_words(&self, apart: bool) -> String {
        let why = if apart {
            ", and the computer's clock doesn't agree"
        } else {
            ", more than a sound card's clock should be"
        };
        format!(
            "The USB lines read the card {} ppm off{why}, so they are not used. If the mic is plugged into a hub, dock or Thunderbolt device, plug it straight into the computer.",
            self.whole_ppm()
        )
    }

    /// What a live rate says of lines past [`MAX_CARD_PPM`] until the card
    /// has been timed long and surely enough to judge them (Hugh on #3920).
    fn checking_text(&self) -> String {
        format!(
            "The USB lines read the card {} ppm off, more than is usual. The app is checking that against the computer's clock, which takes 4 minutes or more.",
            self.whole_ppm()
        )
    }

    /// The correction and source text used in analysis documents.
    pub fn correction(&self) -> (f64, String) {
        (
            self.ppm,
            format!(
                "from {} USB lines in the recording, {:.1} ppm apart",
                self.lines, self.spread_ppm
            ),
        )
    }
}

/// Lines searched: these harmonics of 1 kHz, Hz.
const LINES_HZ: [u32; 8] = [3000, 4000, 5000, 6000, 7000, 8000, 9000, 10000];
/// Search this far either side of each harmonic, ppm.
const SEARCH_PPM: f64 = 200.0;
/// A line counts when its peak is this far above the median of its search
/// range, dB.
const MIN_SNR_DB: f64 = 20.0;
/// Where the sound beside a line is heard, Hz from it, within
/// [`SEARCH_PPM`] of each place. Wherever two harmonics of a standard beat
/// lie as lines do, it has one here too, about as strong: 280 is for
/// 19,800 and 25,200 bph, which can have none at 120 or 240
/// ([`crate::beats::STANDARD_BPH`]; #3857, #4394).
const BESIDE_HZ: [i32; 6] = [-280, -240, -120, 120, 240, 280];
/// Least median lead of the agreeing lines, dB, for them to be the USB
/// bus's and not the harmonics of a steady watch's beat, which stand on
/// whole kilohertz too, off by the watch's rate. A line's lead is its
/// height less the highest near [`BESIDE_HZ`]. On the corpus's takes
/// outside the holdout the lines of a whole file lead by 17.3 dB or more,
/// of 60 s by 7.8 (one piece of 313 is under 8) and of 30 s by 7.7 (one of
/// 844): those read once more sound is heard. The beats of 3,600 made-up
/// watches, 1,119 of them clear and agreeing as lines do, lead by 5.3 at
/// most, on an even noise floor (Norm 262 on #4394).
const MIN_LEAD_DB: f64 = 8.0;
/// Lines further than this from their median are dropped, ppm.
const AGREE_PPM: f64 = 1.0;
/// Shortest recording worth measuring, seconds.
pub const MIN_DURATION_S: f64 = 30.0;
/// Longest stretch measured, seconds: ten minutes already gives 0.1 ppm,
/// and the search cost grows with the square of the length.
pub const MAX_DURATION_S: f64 = 600.0;
/// Rate the baseband is decimated to, Hz: wide enough for the search range
/// at 10 kHz (±2 Hz).
const BASEBAND_HZ: f64 = 8.0;

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// Baseband blocks a stretch needs to be read at all: a shorter one adds
/// nothing to a line's power, and its sound doesn't count towards
/// [`MIN_DURATION_S`] (Norm 156 on #2991, item 5).
const MIN_BLOCKS: usize = 8;

/// Samples in one baseband block at `fs`.
fn block_len(fs: u32) -> usize {
    (fs as f64 / BASEBAND_HZ).round() as usize
}

/// The exact phases of `f0s` at each sample, for one round of them all:
/// f0 and fs are whole Hz, so each repeats every fs / gcd samples.
fn phases<const N: usize>(fs: u32, f0s: [u32; N]) -> Vec<[Complex<f64>; N]> {
    let round = (fs / f0s.into_iter().fold(fs, gcd)) as usize;
    let own = f0s.map(|f0| (fs / gcd(fs, f0)) as usize);
    (0..round)
        .map(|k| {
            std::array::from_fn(|j| {
                let i = (k % own[j]) as f64;
                let a = -2.0 * std::f64::consts::PI * f0s[j] as f64 * i / fs as f64;
                Complex::new(a.cos(), a.sin())
            })
        })
        .collect()
}

/// One unbroken stretch `x` mixed down to each frequency of `table`
/// ([`phases`]), summed in blocks of `block` samples and Hann-windowed
/// over its own length; `None` when it is under [`MIN_BLOCKS`] blocks.
/// One pass over the sound for them all, as reading it is most of the cost
/// (#4476); each one's sum is the same to the last bit as alone.
fn baseband<const N: usize>(
    x: &[f32],
    table: &[[Complex<f64>; N]],
    block: usize,
) -> Option<Vec<[Complex<f64>; N]>> {
    let n = x.len() / block;
    if n < MIN_BLOCKS {
        return None;
    }
    let mut z = Vec::with_capacity(n);
    let mut k = 0usize;
    for b in 0..n {
        let mut acc = [Complex::new(0.0, 0.0); N];
        for &v in &x[b * block..(b + 1) * block] {
            let v = v as f64;
            for (acc, t) in acc.iter_mut().zip(&table[k]) {
                *acc += t * v;
            }
            k += 1;
            if k == table.len() {
                k = 0;
            }
        }
        // Hann window over the whole stretch.
        let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * (b as f64 + 0.5) / n as f64).cos();
        z.push(acc.map(|a| a * w));
    }
    Some(z)
}

/// The sound within [`SEARCH_PPM`] of `f0`, heard over the unbroken
/// stretches of a recording. Each stretch keeps a phase of its own, as
/// sound lost at a break shifts each line's phase by an unknown amount: a
/// line's power is the sum of the stretches' powers, |S₁(ν)|² + |S₂(ν)|² +
/// …, the most likely reading of one frequency with an unknown phase in
/// each (Norm 156 on #2991). With one stretch it is that stretch's power.
struct Near {
    f0: f64,
    /// Each stretch's [`baseband`].
    zs: Vec<Vec<Complex<f64>>>,
    /// Length of a baseband block, seconds.
    dt: f64,
    /// Grid step, Hz: a quarter of the longest stretch's resolution.
    step: f64,
    /// Where on the grid the sound is strongest, in steps from `f0`;
    /// `None` when that is an end of the search.
    peak: Option<i64>,
    /// The height of the strongest sound on the grid above its median, dB.
    top_db: f64,
}

impl Near {
    /// The sound near each of `f0s` in `parts`; `None` with no stretch long
    /// enough or no sound there.
    fn read<const N: usize>(parts: &[&[f32]], fs: u32, f0s: [u32; N]) -> [Option<Near>; N] {
        let table = phases(fs, f0s);
        let block = block_len(fs);
        let zs: Vec<_> = parts
            .iter()
            .filter_map(|x| baseband(x, &table, block))
            .collect();
        std::array::from_fn(|j| {
            let own = |z: &Vec<[Complex<f64>; N]>| z.iter().map(|v| v[j]).collect();
            let dt = block as f64 / fs as f64;
            Near::of(zs.iter().map(own).collect(), dt, f0s[j])
        })
    }

    /// The sound near `f0` from its [`baseband`] in each stretch, in blocks
    /// of `dt` seconds.
    fn of(zs: Vec<Vec<Complex<f64>>>, dt: f64, f0: u32) -> Option<Near> {
        let longest = zs.iter().map(Vec::len).max()?;
        let step = 0.25 / (longest as f64 * dt);
        let m = (f0 as f64 * SEARCH_PPM * 1e-6 / step).ceil() as i64;
        // The grid's powers: its step is that of an FFT over four times the
        // longest stretch.
        let n = 4 * longest;
        let fft = FftPlanner::new().plan_fft_forward(n);
        let mut p = vec![0.0; 2 * m as usize + 1];
        for z in &zs {
            let mut s = z.clone();
            s.resize(n, Complex::new(0.0, 0.0));
            fft.process(&mut s);
            for (p, i) in p.iter_mut().zip(-m..) {
                *p += s[i.rem_euclid(n as i64) as usize].norm_sqr();
            }
        }
        let i = (0..p.len()).max_by(|&a, &b| p[a].total_cmp(&p[b]))?;
        let peak = (i > 0 && i + 1 < p.len()).then_some(i as i64 - m);
        let top = p[i];
        let floor = crate::dsp::upper_median(&mut p);
        (floor > 0.0).then_some(Near {
            f0: f64::from(f0),
            zs,
            dt,
            step,
            peak,
            top_db: 10.0 * (top / floor).log10(),
        })
    }

    /// The power `df` Hz from `f0`.
    fn power(&self, df: f64) -> f64 {
        self.zs
            .iter()
            .map(|z| {
                let step = Complex::from_polar(1.0, -2.0 * std::f64::consts::PI * df * self.dt);
                let mut rot = Complex::from_polar(1.0, -std::f64::consts::PI * df * self.dt);
                let mut s = Complex::new(0.0, 0.0);
                for &v in z {
                    s += v * rot;
                    rot *= step;
                }
                s.norm_sqr()
            })
            .sum()
    }

    /// The strongest line: its frequency offset as the card's error, ppm,
    /// and its height above the noise, dB.
    fn line(&self) -> Option<(f64, f64)> {
        // A parabola on the log power through the grid's peak and its
        // neighbours.
        let at = |i: i64| i as f64 * self.step;
        let i = self.peak?;
        let [a, b, c] = [i - 1, i, i + 1].map(|i| self.power(at(i)).ln());
        let den = a - 2.0 * b + c;
        let frac = if den < 0.0 { 0.5 * (a - c) / den } else { 0.0 };
        let df = at(i) + frac * self.step;
        // A line at f0 true hertz is heard at f0 × card_scale card hertz
        // ([`crate::clock::card_scale`]), so df / f0 is card_scale − 1,
        // which is −ppm × 1e-6: taken from df directly, with no 1 + df / f0
        // to round.
        Some((-df / self.f0 * 1e6, self.top_db))
    }
}

/// A line's lead, dB ([`MIN_LEAD_DB`]): the height `db` of the one at
/// `f0`, less the highest of the sound beside it.
fn lead_db(parts: &[&[f32]], fs: u32, f0: u32, db: f64) -> f64 {
    let places = BESIDE_HZ.map(|d| f0.saturating_add_signed(d));
    let beside = Near::read(parts, fs, places)
        .iter()
        .flatten()
        .map(|n| n.top_db)
        .fold(f64::NEG_INFINITY, f64::max);
    db - beside
}

/// The card's clock error from the USB lines in `x`, one unbroken
/// stretch of sound, or `None` when fewer than two lines stand clear and
/// agree: [`measure_parts`] of it alone.
pub fn measure(x: &[f32], fs: u32) -> Option<UsbClock> {
    measure_parts(&[x], fs)
}

/// `x` cut into its unbroken stretches at the samples `cuts` (each the
/// first sample after a break, sorted): those at 0 or past the end cut
/// nothing.
pub fn split_at<'a>(x: &'a [f32], cuts: &[usize]) -> Vec<&'a [f32]> {
    let mut out = Vec::with_capacity(cuts.len() + 1);
    let mut a = 0;
    for &c in cuts {
        if c > a && c < x.len() {
            out.push(&x[a..c]);
            a = c;
        }
    }
    out.push(&x[a..]);
    out
}

/// The card's clock error from the USB lines in `parts`, a recording's
/// unbroken stretches of sound in order, or `None` when fewer than two
/// lines stand clear, agree and stand alone ([`MIN_LEAD_DB`]). The one
/// reader of the lines: a saved take's ([`crate::clock::usb_lines`]), a
/// take kept as its analysis ([`crate::keeper`]) and a live one ([`Live`])
/// all read them here, so they cut and count alike (Norm 156 on #2991).
/// The first [`MAX_DURATION_S`] of sound are read, across every stretch; a
/// stretch too short to read adds nothing, and its sound doesn't count
/// towards the [`MIN_DURATION_S`] needed.
pub fn measure_parts(parts: &[&[f32]], fs: u32) -> Option<UsbClock> {
    let block = block_len(fs);
    let mut left = (MAX_DURATION_S * fs as f64) as usize;
    let mut read: Vec<&[f32]> = Vec::with_capacity(parts.len());
    for &p in parts {
        let p = &p[..p.len().min(left)];
        left -= p.len();
        if block > 0 && p.len() / block >= MIN_BLOCKS {
            read.push(p);
        }
    }
    let heard: usize = read.iter().map(|p| p.len()).sum();
    if (heard as f64) < MIN_DURATION_S * fs as f64 {
        return None;
    }
    // Below 2 kHz sampling no line fits under the Nyquist limit.
    let top = (fs / 2).saturating_sub(1000);
    // Each line's f0, ppm and height.
    let mut lines: Vec<(u32, f64, f64)> = LINES_HZ
        .into_iter()
        .zip(Near::read(&read, fs, LINES_HZ))
        .filter(|&(f0, _)| f0 <= top)
        .filter_map(|(f0, near)| near?.line().map(|(p, db)| (f0, p, db)))
        .filter(|&(_, _, db)| db >= MIN_SNR_DB)
        .collect();
    if lines.len() < 2 {
        return None;
    }
    let mid = crate::dsp::median(&mut lines.iter().map(|l| l.1).collect::<Vec<_>>());
    lines.retain(|l| (l.1 - mid).abs() <= AGREE_PPM);
    if lines.len() < 2 {
        return None;
    }
    let mut leads = crate::cores::on_every_core(&lines, |&(f0, _, db)| lead_db(&read, fs, f0, db));
    if crate::dsp::median(&mut leads) < MIN_LEAD_DB {
        return None;
    }
    let ppm: Vec<f64> = lines.iter().map(|l| l.1).collect();
    let lo = ppm.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = ppm.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some(UsbClock {
        ppm: crate::dsp::median(&mut ppm.clone()),
        lines: ppm.len(),
        spread_ppm: hi - lo,
    })
}

/// The lengths of sound, seconds, at which a [`Live`] reading measures the
/// USB lines: from [`MIN_DURATION_S`], doubling, to [`MAX_DURATION_S`],
/// past which a saved take reads no more. Each measurement is the one a
/// take saved at that length reads ([`measure_parts`] on the same samples,
/// cut at the same breaks); the
/// doubling keeps their cost, which grows with the square of the length,
/// to about twice the last one's.
pub const LIVE_READS_S: [f64; 6] = [MIN_DURATION_S, 60.0, 120.0, 240.0, 480.0, MAX_DURATION_S];

/// Where a live reading's USB-line clock stands (#1721).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LiveClock {
    /// Too little sound for the lines yet: `heard_s` of [`MIN_DURATION_S`].
    NotMeasured { heard_s: f64 },
    /// Measured on the first `over_s` of sound, as a take saved at that
    /// length reads them.
    Measured { clock: UsbClock, over_s: f64 },
    /// The first `over_s` of sound holds no lines that stand clear and
    /// agree, so a take saved then reads none either.
    NoLines { over_s: f64 },
    /// The lines of the first `over_s` of sound read a card error past
    /// [`MAX_CARD_PPM`]: kept, and not applied, as a take saved then
    /// keeps them (#2283).
    Implausible { clock: UsbClock, over_s: f64 },
    /// Such lines while the card is timed against the computer's clock
    /// ([`LiveClock::timed`]): applied where the two agree (#3920).
    Timed {
        clock: UsbClock,
        over_s: f64,
        judged: Judged,
    },
}

impl LiveClock {
    /// The lines, whether they apply or not, once they were found.
    pub fn lines(&self) -> Option<UsbClock> {
        match *self {
            LiveClock::Measured { clock, .. }
            | LiveClock::Implausible { clock, .. }
            | LiveClock::Timed { clock, .. } => Some(clock),
            LiveClock::NotMeasured { .. } | LiveClock::NoLines { .. } => None,
        }
    }

    /// The lines when they were found and apply.
    pub fn applied(&self) -> Option<UsbClock> {
        self.lines().filter(|_| match self {
            LiveClock::Timed { judged, .. } => *judged == Judged::Agrees,
            LiveClock::Implausible { .. } => false,
            _ => true,
        })
    }

    /// The lines' correction, ppm, when they were found and apply.
    pub fn usb_ppm(&self) -> Option<f64> {
        self.applied().map(|c| c.ppm)
    }

    /// Lines past [`MAX_CARD_PPM`] judged by the card's `timing` so far, as
    /// a take saved now judges them by its clock log
    /// ([`UsbClock::judged`]); any other clock as it is.
    pub fn timed(self, timing: Option<&Timing>) -> LiveClock {
        match self {
            LiveClock::Implausible { clock, over_s } => LiveClock::Timed {
                clock,
                over_s,
                judged: clock.judged(timing),
            },
            c => c,
        }
    }

    /// What a live rate must say beside it while the recording's own clock
    /// is still to be read; `None` once it is read, lines or none, when the
    /// rate is the one the take reads saved and opened again. `kept`: a
    /// correction known for the input is applied meanwhile.
    pub fn not_yet(&self, kept: bool) -> Option<String> {
        let LiveClock::NotMeasured { heard_s } = self else {
            return None;
        };
        let on = if kept {
            "the correction kept for this input"
        } else {
            "the sound card's clock"
        };
        Some(format!(
            "For now this rate is on {on}. The recording's own clock (its USB lines) is read once {MIN_DURATION_S:.0} s of sound are in: {:.0} s so far.",
            heard_s.max(0.0).floor()
        ))
    }

    /// The length of sound measured, once it is.
    fn over_s(&self) -> Option<f64> {
        match *self {
            LiveClock::Measured { over_s, .. }
            | LiveClock::NoLines { over_s }
            | LiveClock::Implausible { over_s, .. }
            | LiveClock::Timed { over_s, .. } => Some(over_s),
            LiveClock::NotMeasured { .. } => None,
        }
    }

    /// What a live rate must say beside it once the lines are read (#2283):
    /// for lines not applied, [`UsbClock::not_used_text`], or that they are
    /// being checked against the computer's clock (#3920); for lines that
    /// put the rate on another clock than `kept_ppm`'s (the correction
    /// kept for the input, or none: the card's own), by how much the shown
    /// rate moved, when that is 0.1 s/d or more as written. `None` before
    /// the lines are read ([`LiveClock::not_yet`] says so then), with no
    /// lines, or when the rate stays where it was.
    pub fn read_note(&self, kept_ppm: Option<f64>) -> Option<String> {
        match self {
            LiveClock::Implausible { clock, .. } => clock.not_used_text(None),
            LiveClock::Measured { clock, .. } => step_note(clock.ppm, "", kept_ppm),
            LiveClock::Timed { clock, judged, .. } => match judged {
                Judged::Unsettled => Some(clock.checking_text()),
                Judged::Apart => Some(clock.not_used_words(true)),
                Judged::Within | Judged::Agrees => {
                    step_note(clock.ppm, ", and the computer's clock agrees", kept_ppm)
                }
            },
            LiveClock::NotMeasured { .. } | LiveClock::NoLines { .. } => None,
        }
    }
}

/// [`LiveClock::read_note`] for lines read at `ppm` fast, after a rate on
/// `kept_ppm`'s clock: the card's error whole and signed, with `agrees`
/// after it, and the shown rate's move, signed, at the rate's place
/// ([`crate::figure_text`]).
fn step_note(ppm: f64, agrees: &str, kept_ppm: Option<f64>) -> Option<String> {
    use crate::clock::rate_error_s_per_day;
    use crate::figure_text::{base_digits, figure, is_zero_text, signed_text};
    // A rate corrected by a clock moves by minus its rate error.
    let moved = rate_error_s_per_day(kept_ppm.unwrap_or(0.0)) - rate_error_s_per_day(ppm);
    let moved = figure(moved, None, base_digits::RATE, true);
    if is_zero_text(&moved) {
        return None;
    }
    Some(format!(
        "USB lines corrected the clock (card {} ppm{agrees}), moving the rate by {moved} s/d",
        signed_text(ppm, 0)
    ))
}

/// The USB-line clock read while the sound is heard (#1721): the first
/// [`MAX_DURATION_S`] are kept, as a saved take's reading keeps them, and
/// measured at each length of [`LIVE_READS_S`] reached. [`Live::due`]
/// says when a measurement is due, [`Live::samples`] gives its sound (to
/// measure off the audio thread with [`measure_at`]) and [`Live::set`]
/// takes its answer; [`Live::clock`] is the latest. [`Live::cut`] marks a
/// break, so the sound either side is read as stretches of their own, as
/// a saved take's is at its listed breaks (#2991).
#[derive(Debug, Clone)]
pub struct Live {
    fs: u32,
    keep: usize,
    x: Vec<f32>,
    heard: usize,
    /// Where each unbroken stretch after the first starts, samples, sorted
    /// ([`Live::cut_at`]).
    cuts: Vec<usize>,
    clock: Option<LiveClock>,
}

impl Live {
    pub fn new(fs: u32) -> Self {
        Live {
            fs,
            keep: (MAX_DURATION_S * f64::from(fs)) as usize,
            x: Vec::new(),
            heard: 0,
            cuts: Vec::new(),
            clock: None,
        }
    }

    /// A break before sample `at`, counted from the first heard: sound may
    /// have been lost there, so the sound after it is read as a stretch of
    /// its own ([`measure_parts`]), as a saved take is cut at its listed
    /// breaks. Cutting at a place twice, or at the start, changes nothing.
    pub fn cut_at(&mut self, at: usize) {
        if at == 0 {
            return;
        }
        if let Err(i) = self.cuts.binary_search(&at) {
            self.cuts.insert(i, at);
        }
    }

    /// The samples after those heard so far.
    pub fn push(&mut self, block: &[f32]) {
        if self.x.len() < self.keep {
            let take = (self.keep - self.x.len()).min(block.len());
            self.x.extend_from_slice(&block[..take]);
        }
        self.heard += block.len();
    }

    /// The sound kept, the first [`MAX_DURATION_S`], in its unbroken
    /// stretches.
    pub fn kept(&self) -> Vec<&[f32]> {
        split_at(&self.x, &self.cuts)
    }

    fn heard_s(&self) -> f64 {
        self.heard as f64 / f64::from(self.fs)
    }

    fn over_s(&self) -> Option<f64> {
        self.clock.as_ref().and_then(LiveClock::over_s)
    }

    /// The longest length of [`LIVE_READS_S`] heard and not yet measured.
    pub fn due(&self) -> Option<f64> {
        let heard = self.heard_s();
        LIVE_READS_S
            .iter()
            .copied()
            .rev()
            .find(|&t| t <= heard)
            .filter(|&t| self.over_s().is_none_or(|o| t > o))
    }

    /// The first `over_s` of sound kept, to measure, in its unbroken
    /// stretches.
    pub fn samples(&self, over_s: f64) -> Vec<&[f32]> {
        let n = (over_s * f64::from(self.fs)).round() as usize;
        split_at(&self.x[..n.min(self.x.len())], &self.cuts)
    }

    /// A measurement's answer, kept unless a longer one is already in.
    pub fn set(&mut self, clock: LiveClock) {
        let over = |c: &LiveClock| c.over_s().unwrap_or(f64::NEG_INFINITY);
        if self.clock.as_ref().is_none_or(|c| over(&clock) > over(c)) {
            self.clock = Some(clock);
        }
    }

    /// The latest measurement, or how much sound is in until the first.
    pub fn clock(&self) -> LiveClock {
        self.clock.unwrap_or(LiveClock::NotMeasured {
            heard_s: self.heard_s(),
        })
    }
}

/// [`measure_parts`] on `parts`, the unbroken stretches of the first
/// `over_s` of a reading's sound, as a [`LiveClock`], judged on the sound
/// alone ([`UsbClock::applies`]); [`LiveClock::timed`] then judges it by
/// the card's timing.
pub fn measure_at(parts: &[&[f32]], fs: u32, over_s: f64) -> LiveClock {
    judged(measure_parts(parts, fs), over_s)
}

/// A measurement of the first `over_s` of sound as a [`LiveClock`].
fn judged(clock: Option<UsbClock>, over_s: f64) -> LiveClock {
    match clock {
        Some(clock) if clock.applies(None) => LiveClock::Measured { clock, over_s },
        Some(clock) => LiveClock::Implausible { clock, over_s },
        None => LiveClock::NoLines { over_s },
    }
}

#[cfg(test)]
mod tests {
    /// Sound sampled too slowly to hold any USB line reads no clock, rather
    /// than overflowing on the line search's upper end.
    #[test]
    fn slow_sampling_reads_no_clock() {
        for fs in [100, 1000, 1999, 2000] {
            assert!(
                super::measure(&vec![0.0; 120 * fs as usize], fs).is_none(),
                "{fs} Hz"
            );
        }
    }

    use super::*;

    fn noise(n: usize, seed: u64) -> Vec<f32> {
        let mut s = seed;
        (0..n)
            .map(|_| {
                s = s
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((s >> 11) as f64 / (1u64 << 53) as f64 - 0.5) as f32
            })
            .collect()
    }

    /// At 44,100 Hz too, where a block isn't whole rounds of the phases, so
    /// they must run on from one block to the next.
    #[test]
    fn finds_a_slow_card_from_its_lines() {
        // A card 20 ppm slow counts fewer samples per true second, so a
        // true 5, 6 and 7 kHz line lands 20 ppm high on its clock.
        for fs in [48000u32, 44100] {
            let n = fs as usize * 60;
            let mut x = noise(n, 7);
            for v in x.iter_mut() {
                *v *= 0.02;
            }
            for (f, a) in [(5000.0, 0.002), (6000.0, 0.003), (7000.0, 0.002)] {
                let f = f * (1.0 + 20e-6);
                for (i, v) in x.iter_mut().enumerate() {
                    *v +=
                        (a * (2.0 * std::f64::consts::PI * f * i as f64 / fs as f64).sin()) as f32;
                }
            }
            let c = measure(&x, fs).expect("lines found");
            assert!((c.ppm + 20.0).abs() < 0.2, "{fs} Hz: ppm {}", c.ppm);
            assert!(c.lines >= 3, "{fs} Hz: lines {}", c.lines);
        }
    }

    #[test]
    fn no_lines_no_answer() {
        let fs = 48000u32;
        assert_eq!(measure(&noise(fs as usize * 40, 3), fs), None);
        assert_eq!(measure(&noise(fs as usize * 5, 3), fs), None);
    }

    /// Places read together in one pass over the sound (#4476) are each the
    /// sound read there alone, to the last bit, at a sampling rate whose
    /// blocks hold whole rounds of the phases and at one whose don't.
    #[test]
    fn places_read_together_are_the_same_as_alone() {
        let bits = |n: &Near| {
            let zs = n.zs.iter().flatten();
            let zs: Vec<_> = zs.map(|z| (z.re.to_bits(), z.im.to_bits())).collect();
            (n.f0, zs, n.peak, n.top_db.to_bits())
        };
        for fs in [48000u32, 44100] {
            let x = noise(fs as usize * 10, 5);
            let parts = x.split_at(fs as usize * 4 + 7);
            let parts = [parts.0, parts.1];
            let places = BESIDE_HZ.map(|d| 5000u32.saturating_add_signed(d));
            for (f0, near) in places.into_iter().zip(Near::read(&parts, fs, places)) {
                let [alone] = Near::read(&parts, fs, [f0]);
                assert_eq!(
                    near.as_ref().map(bits).expect("sound"),
                    alone.as_ref().map(bits).expect("sound"),
                    "{f0} Hz at {fs} Hz"
                );
            }
        }
    }

    /// A live reading measures at each length of LIVE_READS_S the lines a
    /// take saved at that length reads, keeps the longest, and says the
    /// rate is not yet on the recording's clock before the first.
    #[test]
    fn a_live_reading_measures_what_a_saved_take_would() {
        let fs = 48000u32;
        let n = fs as usize * 130;
        let mut x = noise(n, 11);
        for v in x.iter_mut() {
            *v *= 0.02;
        }
        for (f, a) in [(5000.0, 0.002), (6000.0, 0.003), (7000.0, 0.002)] {
            let f = f * (1.0 - 19.3e-6);
            for (i, v) in x.iter_mut().enumerate() {
                *v += (a * (2.0 * std::f64::consts::PI * f * i as f64 / fs as f64).sin()) as f32;
            }
        }
        let mut live = Live::new(fs);
        let mut seen = Vec::new();
        for block in x.chunks(4800) {
            live.push(block);
            if let Some(t) = live.due() {
                seen.push(t);
                let c = measure_at(&live.samples(t), fs, t);
                let saved = measure(&x[..(t * fs as f64) as usize], fs).expect("lines");
                assert_eq!(
                    c,
                    LiveClock::Measured {
                        clock: saved,
                        over_s: t
                    }
                );
                live.set(c);
            }
            if live.due().is_none() && seen.is_empty() {
                let note = live.clock().not_yet(false).expect("not measured yet");
                assert!(note.contains("sound card"), "{note}");
                assert_eq!(live.clock().usb_ppm(), None);
            }
        }
        assert_eq!(seen, [30.0, 60.0, 120.0]);
        assert!((live.clock().usb_ppm().unwrap() - 19.3).abs() < 0.2);
        assert_eq!(live.clock().not_yet(true), None);
        // A shorter answer arriving late does not replace a longer one.
        live.set(LiveClock::NoLines { over_s: 60.0 });
        assert!(matches!(
            live.clock(),
            LiveClock::Measured { over_s: 120.0, .. }
        ));
        assert_eq!(live.kept(), [&x[..n]]);
    }

    fn at(ppm: f64) -> UsbClock {
        UsbClock {
            ppm,
            lines: 6,
            spread_ppm: 0.05,
        }
    }

    /// A reading `ppm` off that applies, live and saved alike.
    fn assert_kept(ppm: f64) {
        let c = at(ppm);
        assert!(c.applies(None), "{ppm}");
        assert_eq!(c.applied(None), Some(c));
        assert_eq!(c.withheld(), None);
        assert_eq!(c.not_used_text(None), None);
        let live = judged(Some(c), 30.0);
        assert_eq!(
            live,
            LiveClock::Measured {
                clock: c,
                over_s: 30.0
            }
        );
        assert_eq!(live.usb_ppm(), Some(ppm));
        let json = serde_json::to_value(c).unwrap();
        assert!(json.get("withheld").is_none(), "{json}");
        assert!(crate::take::live_clock(&live, None, 300.0).is_some());
    }

    /// A reading `ppm` off, 100.1 either way, kept with its reason and
    /// applied nowhere, live and saved alike.
    fn assert_withheld(ppm: f64) {
        let c = at(ppm);
        assert!(!c.applies(None), "{ppm}");
        assert_eq!(c.applied(None), None);
        assert_eq!(c.withheld(), Some(IMPLAUSIBLE));
        let live = judged(Some(c), 30.0);
        assert_eq!(
            live,
            LiveClock::Implausible {
                clock: c,
                over_s: 30.0
            }
        );
        assert_eq!(live.usb_ppm(), None);
        assert_eq!(live.not_yet(false), None);
        // Nothing measured is lost.
        let json = serde_json::to_value(c).unwrap();
        assert_eq!(json["withheld"], "usb_lines_implausible");
        assert_eq!(json["ppm"], ppm);
        assert_eq!(json["lines"], 6);
        // The card's own clock, or a kept correction, stays.
        assert!(crate::take::live_clock(&live, None, 300.0).is_none());
        let kept = crate::take::live_clock(&live, Some(5.0), 300.0).expect("the kept one");
        assert_eq!(kept.ppm, 5.0);
        assert_eq!(
            live.read_note(None).as_deref(),
            Some(
                "The USB lines read the card 101 ppm off, more than a sound card's clock \
                 should be, so they are not used. If the mic is plugged into a hub, dock or \
                 Thunderbolt device, plug it straight into the computer."
            )
        );
        assert_eq!(
            c.not_used_short(),
            "USB lines not used: card read 101 ppm off"
        );
    }

    /// Norm's bound on #2283, at its edge: a card read 100.0 ppm off either
    /// way is kept and applied; 100.1 ppm is kept with its reason and
    /// corrects nothing, live and saved alike.
    #[test]
    fn usb_lines_past_a_cards_largest_error_are_kept_and_not_applied() {
        for ppm in [MAX_CARD_PPM, -MAX_CARD_PPM, 100.0, -100.0] {
            assert_kept(ppm);
        }
        for ppm in [100.1, -100.1] {
            assert_withheld(ppm);
        }
        // A later read, judged alone, replaces a withheld one.
        let mut live = Live::new(48_000);
        live.set(judged(Some(at(151.1)), 30.0));
        live.set(judged(Some(at(9.3)), 60.0));
        assert_eq!(live.clock().usb_ppm(), Some(9.3));
        live.set(judged(Some(at(151.1)), 120.0));
        assert_eq!(live.clock().usb_ppm(), None);
    }

    /// Hugh's words on #2283: the rate's move when the lines move the
    /// clock, fast and slow, and none when it stays where it was.
    #[test]
    fn a_read_that_moves_the_clock_says_by_how_much() {
        let read = |ppm: f64| LiveClock::Measured {
            clock: UsbClock {
                ppm,
                lines: 6,
                spread_ppm: 0.16,
            },
            over_s: 30.0,
        };
        assert_eq!(
            read(9.3).read_note(None).as_deref(),
            Some("USB lines corrected the clock (card +9 ppm), moving the rate by +0.8 s/d")
        );
        assert_eq!(
            read(-19.3).read_note(None).as_deref(),
            Some("USB lines corrected the clock (card -19 ppm), moving the rate by -1.7 s/d")
        );
        // From a kept correction of +20 ppm to the lines' +9.3.
        assert_eq!(
            read(9.3).read_note(Some(20.0)).as_deref(),
            Some("USB lines corrected the clock (card +9 ppm), moving the rate by -0.9 s/d")
        );
        assert_eq!(read(9.3).read_note(Some(9.3)), None);
        assert_eq!(read(0.4).read_note(None), None, "under 0.05 s/d");
        assert_eq!(LiveClock::NoLines { over_s: 30.0 }.read_note(None), None);
        assert_eq!(
            LiveClock::NotMeasured { heard_s: 3.0 }.read_note(None),
            None
        );
    }

    #[test]
    fn a_live_reading_with_no_lines_says_so_once_measured() {
        let fs = 48000u32;
        let mut live = Live::new(fs);
        live.push(&noise(fs as usize * 31, 5));
        let t = live.due().unwrap();
        live.set(measure_at(&live.samples(t), fs, t));
        assert_eq!(live.clock(), LiveClock::NoLines { over_s: 30.0 });
        assert_eq!(live.clock().not_yet(false), None);
        assert_eq!(live.due(), None);
    }
}
