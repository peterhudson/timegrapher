//! The USB whine canceller's tests (#3015, Norm 160's (e) on #3024).

use super::*;
use crate::synth::{generate, SynthConfig};

const FS: f64 = 48_000.0;

fn tone(f: f64, n: usize, fs: f64, amp: f64) -> Vec<f32> {
    (0..n)
        .map(|i| (amp * (TAU * f * i as f64 / fs).sin()) as f32)
        .collect()
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

/// A synthetic watch at `bph`, `rate` s/d, `seconds` long, with the USB
/// lines at `ppm` from their nominal, each `level` (peak), at `fs`.
fn whined(bph: u32, rate: f64, seconds: f64, ppm: f64, level: f64, fs: u32) -> Vec<f32> {
    let cfg = SynthConfig {
        sample_rate: fs,
        duration_s: seconds,
        bph,
        rate_s_per_day: rate,
        ..Default::default()
    };
    let mut x = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let r = 1.0 + ppm * 1e-6;
    for (i, v) in x.iter_mut().enumerate() {
        let t = i as f64 / f64::from(fs);
        let w: f64 = (1..=8)
            .map(|k| f64::from(k) * 1000.0 * r)
            .filter(|&f| f < f64::from(fs) / 2.0)
            .map(|f| level * (TAU * f * t + f / 7.0).sin())
            .sum();
        *v += w as f32;
    }
    x
}

/// The canceller's response at a tone `offset` Hz from its line at 1 kHz,
/// dB, once settled (50 s in, the last 10 s measured).
fn gain_db(fs: f64, offset: f64) -> f64 {
    let n = (60.0 * fs) as usize;
    let x = tone(1000.0 + offset, n, fs, 0.01);
    let y = Canceller::at_ratio(fs, 1.0).filtered(&x);
    let tail = n - (10.0 * fs) as usize;
    20.0 * (rms(&y[tail..]) / rms(&x[tail..])).log10()
}

/// The response Norm 160 ruled on: −3 dB at ±0.05 Hz (the width, 0.1
/// Hz), −0.26 dB at 0.2 Hz, nothing left at the line, at 44.1 and 48 kHz.
#[test]
fn each_line_is_taken_out_a_tenth_of_a_hertz_wide() {
    for fs in [44_100.0, 48_000.0] {
        let g = gain_db(fs, 0.0);
        assert!(g < -100.0, "{fs}: at the line, {g} dB");
        for (offset, want, tol) in [
            (0.01, -14.15, 0.3),
            (0.05, -3.01, 0.1),
            (0.1, -0.97, 0.05),
            (0.2, -0.26, 0.03),
            (0.5, -0.04, 0.02),
        ] {
            for o in [offset, -offset] {
                let g = gain_db(fs, o);
                assert!((g - want).abs() < tol, "{fs} Hz at {o}: {g} dB");
            }
        }
    }
}

/// From a cold start nothing is taken out for the first block, to the
/// bit; the lines are found at r to within 0.5 ppm at 0, +20 and +100 ppm,
/// and the lines are down 20 dB at once after it (Norm's (b) and (e)).
#[test]
fn the_lines_are_found_from_a_cold_start() {
    for ppm in [0.0, 20.0, 100.0] {
        let x = whined(28_800, 3.0, 25.0, ppm, 0.003, 48_000);
        let mut c = Canceller::new(FS);
        let y = c.filtered(&x);
        let block = (BLOCK_S * FS) as usize;
        assert!(
            y[..block]
                .iter()
                .zip(&x)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{ppm} ppm: the first block is as it came"
        );
        let r = c.ratio().expect("found");
        assert!(((r - 1.0) * 1e6 - ppm).abs() < 0.5, "{ppm} ppm: found {r}");
        let line_left = |s: &[f32]| -> f64 {
            // The 5 kHz line's amplitude, demodulated over 1 s.
            let f = 5000.0 * (1.0 + ppm * 1e-6);
            let z: Complex<f64> = s
                .iter()
                .enumerate()
                .map(|(i, &v)| f64::from(v) * Complex::from_polar(1.0, -TAU * f * i as f64 / FS))
                .sum();
            z.norm() / s.len() as f64
        };
        let s = block + (USB_WHINE_RAMP_S * FS) as usize;
        let e = s + FS as usize;
        let down = 20.0 * (line_left(&y[s..e]) / line_left(&x[s..e])).log10();
        assert!(
            down < -20.0,
            "{ppm} ppm: the line is down {down} dB in the first second"
        );
    }
}

/// A watch with no whine is never taken for one, at 18,000, 21,600,
/// 28,800 and 36,000 bph: its own lines stand level with their
/// neighbours, and nothing is taken out.
#[test]
fn a_watch_alone_is_never_taken_for_the_lines() {
    for bph in [18_000, 21_600, 28_800, 36_000] {
        let x = whined(bph, 0.0, 30.0, 0.0, 0.0, 48_000);
        let mut c = Canceller::new(FS);
        let y = c.filtered(&x);
        assert!(c.ratio().is_none(), "{bph}: found {:?}", c.ratio());
        assert!(
            y.iter().zip(&x).all(|(a, b)| a.to_bits() == b.to_bits()),
            "{bph}"
        );
    }
}

/// A watch whose own line falls on the 8 kHz line (its rate 0.3 s/d from
/// the card's) still has the lines found, by the other seven.
#[test]
fn a_line_on_a_watch_harmonic_is_still_found() {
    let ppm = 20.0;
    // 20 ppm is 1.728 s/d: the watch's harmonic at 8 kHz is 0.3 s/d away,
    // 0.03 Hz, inside the canceller's width.
    let x = whined(28_800, 1.728 + 0.3, 25.0, ppm, 0.003, 48_000);
    let mut c = Canceller::new(FS);
    c.filtered(&x);
    let r = c.ratio().expect("found");
    assert!(((r - 1.0) * 1e6 - ppm).abs() < 0.5, "found {r}");
}

/// Sound passed in blocks of any size, with a break at the
/// same sample, comes out the same to the bit.
#[test]
fn any_block_size_gives_the_same_samples() {
    let x = whined(28_800, 3.0, 24.0, 20.0, 0.003, 48_000);
    let cut = 17 * 48_000 + 123;
    let run = |size: usize| {
        let mut c = Canceller::new(FS);
        let mut out = Vec::new();
        for part in [&x[..cut], &x[cut..]] {
            for b in part.chunks(size) {
                out.extend(c.filtered(b));
            }
            c.cut_here();
        }
        out
    };
    let whole = run(x.len());
    for size in [1, 128, 4_800, 65_536] {
        assert!(
            run(size)
                .iter()
                .zip(&whole)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "blocks of {size}"
        );
    }
    assert!(whole.iter().zip(&x).any(|(a, b)| a != b));
}

/// The lines worked side by side ([`Canceller::take_out`]) give what each
/// line in turn gives, to the bit, through the ramp, the phasors set again
/// and, at 11,025 Hz, fewer lines than places (#4693).
#[test]
fn lines_side_by_side_give_what_one_by_one_gives() {
    for (fs, lines) in [(48_000, 8), (44_100, 8), (11_025, 5)] {
        let x = whined(28_800, 3.0, 19.0, 20.0, 0.003, fs);
        let (first, rest) = x.split_at(10 * fs as usize);
        let mut c = Canceller::new(f64::from(fs));
        c.filtered(first);
        assert!(c.running() && c.count() == lines);
        let mut one = c.clone();
        let got = c.filtered(rest);
        for (since, (&v, got)) in rest.iter().zip(&got).enumerate() {
            one.at += 1;
            let est: f64 = one.lines.iter().map(|l| 2.0 * (l.a * l.p).re).sum();
            for l in &mut one.lines {
                l.a += one.mu * (f64::from(v) - est) * l.p.conj();
                l.advance(one.at);
            }
            let g = if since as u64 >= one.ramp {
                1.0
            } else {
                0.5 - 0.5 * (PI * since as f64 / one.ramp as f64).cos()
            };
            let want = (f64::from(v) - g * est) as f32;
            assert_eq!(got.to_bits(), want.to_bits(), "{fs} Hz, sample {since}");
        }
        assert_eq!(format!("{:?}", c.lines), format!("{:?}", one.lines));
    }
}

/// Blocks searched ahead ([`Canceller::look_ahead`]) give the same sound,
/// to the bit, as each searched when it is whole, whatever is looked over
/// at once: over a cold start, a break and a step of r, which moves where
/// the blocks after it start (#4693).
#[test]
fn blocks_searched_ahead_give_the_same_samples() {
    let first = whined(28_800, 3.0, 25.0, 20.0, 0.003, 48_000);
    let mut second = whined(28_800, 3.0, 24.0, 20.0, 0.003, 48_000);
    second.extend(whined(28_800, 3.0, 50.0, 60.0, 0.003, 48_000));
    let run = |ahead: Option<usize>| {
        let mut c = Canceller::new(FS);
        let mut out = Vec::new();
        for part in [&first, &second] {
            for x in part.chunks(ahead.unwrap_or(65_536)) {
                if ahead.is_some() {
                    c.look_ahead(x);
                }
                out.extend(c.filtered(x).iter().map(|v| v.to_bits()));
            }
            c.cut_here();
        }
        let r = c.ratio().expect("found");
        assert!(((r - 1.0) * 1e6 - 60.0).abs() < 0.5, "r stepped: {r}");
        out
    };
    let want = run(None);
    for seconds in [7, 20, 100] {
        assert!(run(Some(seconds * 48_000)) == want, "{seconds} s ahead");
    }
}

/// The blocks searched ahead are the ones the canceller comes to, before
/// it runs, while it runs and after a break: else every one would be
/// searched twice.
#[test]
fn the_blocks_searched_ahead_are_the_ones_used() {
    let x = whined(28_800, 3.0, 35.0, 20.0, 0.003, 48_000);
    let block = (BLOCK_S * FS) as u64;
    let starts = |c: &Canceller| c.ahead.iter().map(|a| a.0).collect::<Vec<_>>();
    let mut c = Canceller::new(FS);
    c.look_ahead(&x);
    assert_eq!(starts(&c), [0, block, 2 * block]);
    c.filtered(&x);
    c.look_ahead(&x);
    assert_eq!(starts(&c), [3, 4, 5, 6].map(|k| k * block));
    // After a break, from the end of the warm-up.
    c.cut_here();
    let from = c.at + (USB_WHINE_WARM_S * FS) as u64;
    c.look_ahead(&x);
    assert_eq!(starts(&c), [0, 1, 2].map(|k| from + k * block));
    // What was found is what is used.
    c.ahead[0].1 = Some(1.0 + 21.5e-6);
    c.filtered(&x[..12 * 48_000]);
    assert_eq!(c.ratio(), Some(1.0 + 21.5e-6));
}

/// A state kept on the way ([`Canceller::keep_states`]) runs on to the same
/// samples, to the bit, one kept with a step of r named by one block and
/// not yet by a second among them (#4701).
#[test]
fn a_kept_state_runs_on_to_the_same_samples() {
    let mut x = whined(28_800, 3.0, 60.0, 20.0, 0.003, 48_000);
    x.extend(whined(28_800, 3.0, 45.0, 60.0, 0.003, 48_000));
    let (tx, rx) = std::sync::mpsc::channel();
    let mut c = Canceller::new(FS);
    c.keep_states(tx);
    let all = c.filtered(&x);
    drop(c);
    let kept: Vec<Canceller> = rx.iter().collect();
    let at: Vec<usize> = kept.iter().map(|c| c.at() / 48_000).collect();
    assert_eq!(at, [10, 70]);
    assert_eq!(kept[1].step.map(|s| s.1), Some(1), "half confirmed");
    for mut c in kept {
        assert!(c.gathered.is_empty() && c.states.is_none());
        let from = c.at();
        assert!(c.filtered(&x[from..]) == all[from..], "from {from}");
    }
}

/// After a break, nothing is taken out for its first
/// [`USB_WHINE_WARM_S`]; then the subtraction ramps in over
/// [`USB_WHINE_RAMP_S`], and the lines are down 20 dB within the second
/// after. r is kept.
#[test]
fn a_later_part_is_warmed_then_ramped_in() {
    let first = whined(28_800, 3.0, 15.0, 20.0, 0.003, 48_000);
    // The second part's lines at another phase: the sound jumps.
    let mut second = whined(28_800, 3.0, 5.0, 0.0, 0.0, 48_000);
    let r = 1.0 + 20e-6;
    for (i, v) in second.iter_mut().enumerate() {
        let t = i as f64 / FS;
        *v += (1..=8)
            .map(|k| 0.003 * (TAU * f64::from(k) * 1000.0 * r * t + 1.0).sin())
            .sum::<f64>() as f32;
    }
    let mut c = Canceller::new(FS);
    c.filtered(&first);
    let before = c.ratio();
    c.cut_here();
    let y = c.filtered(&second);
    assert_eq!(c.ratio(), before, "r is kept");
    let warm = (USB_WHINE_WARM_S * FS) as usize;
    let ramp = (USB_WHINE_RAMP_S * FS) as usize;
    assert!(y[..warm]
        .iter()
        .zip(&second)
        .all(|(a, b)| a.to_bits() == b.to_bits()));
    // The ramp: the first sample after the warm-up is as it came, the
    // subtraction growing smoothly to the whole by its end.
    assert_eq!(y[warm].to_bits(), second[warm].to_bits());
    let d: Vec<f64> = (warm..warm + ramp)
        .map(|i| f64::from(y[i] - second[i]).abs())
        .collect();
    assert!(
        d[..ramp / 10].iter().all(|&v| v < 0.003),
        "the ramp starts small"
    );
    // The 5 kHz line over the next second, as it came and after: the ticks
    // stay, so the line's own level is what is measured.
    let next = warm + ramp..warm + ramp + FS as usize;
    let raw = line_level(&second[next.clone()], 5000.0 * r);
    let after = line_level(&y[next], 5000.0 * r);
    assert!(after < raw * 0.1, "the line is taken out: {after} of {raw}");
}

/// The level of a line at `f` Hz in `x`: its demodulated amplitude.
fn line_level(x: &[f32], f: f64) -> f64 {
    let (mut c, mut s) = (0.0, 0.0);
    for (i, &v) in x.iter().enumerate() {
        let w = TAU * f * i as f64 / FS;
        c += f64::from(v) * w.cos();
        s += f64::from(v) * w.sin();
    }
    2.0 * c.hypot(s) / x.len() as f64
}

/// The sound after a break on another card clock (r steps by 50 ppm): r follows once
/// two blocks in a row name the new one.
#[test]
fn a_step_of_r_between_parts_is_followed() {
    let first = whined(28_800, 3.0, 15.0, 20.0, 0.003, 48_000);
    let second = whined(28_800, 3.0, 30.0, 70.0, 0.003, 48_000);
    let mut c = Canceller::new(FS);
    c.filtered(&first);
    c.cut_here();
    c.filtered(&second);
    let r = c.ratio().expect("found");
    assert!(((r - 1.0) * 1e6 - 70.0).abs() < 0.5, "followed to {r}");
    assert!(c.running());
}

/// Off filters nothing; v2 has a canceller, with no lines until it finds
/// them, and none at or past half the sample rate.
#[test]
fn off_gives_no_filter() {
    assert!(UsbWhine::Off.canceller(FS).is_none());
    assert_eq!(UsbWhine::V2.canceller(FS).map(|c| c.count()), Some(0));
    assert_eq!(Canceller::at_ratio(16_000.0, 1.0).count(), 7);
    assert_eq!(Canceller::at_ratio(44_100.0, 1.0).count(), 8);
}

/// The setting's words in a session file.
#[test]
fn the_setting_is_kept_as_a_word() {
    #[derive(Serialize, Deserialize)]
    struct S {
        usb_whine: UsbWhine,
    }
    let t = toml::to_string(&S {
        usb_whine: UsbWhine::V2,
    })
    .unwrap();
    assert_eq!(t.trim(), r#"usb_whine = "v2""#);
    let s: S = toml::from_str(r#"usb_whine = "off""#).unwrap();
    assert!(s.usb_whine.is_off());
    assert!(toml::from_str::<S>(r#"usb_whine = "v1""#).is_err());
}

/// A watch under lines whose r, in ppm, is `ppm(t)` at `t` seconds: their
/// phase follows it, without a jump.
fn whined_by(seconds: f64, ppm: impl Fn(f64) -> f64) -> Vec<f32> {
    let mut x = whined(28_800, 3.0, seconds, 0.0, 0.0, 48_000);
    let mut turns = 0.0;
    for (i, v) in x.iter_mut().enumerate() {
        let t = i as f64 / FS;
        let w: f64 = (1..=8)
            .map(|k| 0.003 * (TAU * f64::from(k) * turns + f64::from(k) / 7.0).sin())
            .sum();
        *v += w as f32;
        turns += 1000.0 * (1.0 + ppm(t) * 1e-6) / FS;
    }
    x
}

fn ppm_of(c: &Canceller) -> f64 {
    (c.ratio().expect("found") - 1.0) * 1e6
}

/// r follows a slow drift inside [`STEP_PPM`] block by block (Vernon 225
/// on #3024): lines drifting 1.5 ppm over 60 s are followed to within
/// 0.3 ppm of where they end, not left at the first block's r.
#[test]
fn a_slow_drift_of_r_is_followed() {
    let x = whined_by(60.0, |t| 20.0 + 1.5 * t / 60.0);
    let mut c = Canceller::new(FS);
    c.filtered(&x);
    let r = ppm_of(&c);
    assert!((r - 21.5).abs() < 0.3, "r {r} ppm, the lines end at 21.5");
}

/// A step of r beyond [`STEP_PPM`] is followed only once
/// [`STEP_BLOCKS`] blocks in a row name it (Vernon 225 on #3024): lines
/// 10 ppm off for one block leave r where it was; for two, r moves. The
/// blocks are counted from when the subtraction starts, 10 s in.
#[test]
fn r_steps_only_after_two_blocks_in_a_row() {
    for (off_until, moves) in [(30.0, false), (40.0, true)] {
        let x = whined_by(60.0, |t| {
            if (20.0..off_until).contains(&t) {
                30.0
            } else {
                20.0
            }
        });
        let mut c = Canceller::new(FS);
        c.filtered(&x[..off_until as usize * 48_000]);
        let r = ppm_of(&c);
        let want = if moves { 30.0 } else { 20.0 };
        assert!((r - want).abs() < 0.5, "off until {off_until} s: r {r} ppm");
    }
}

/// The canceller the headphones hear through (#3015 PR 2): it never
/// searches, so nothing is taken out until r is given, however long the
/// lines play; once given, it warms over [`USB_WHINE_WARM_S`] and takes the
/// lines out; a new r is followed in place, never warmed again.
#[test]
fn a_following_canceller_waits_for_r_then_takes_the_lines_out() {
    let x = whined(28_800, 3.0, 30.0, 20.0, 0.003, 48_000);
    let mut c = Canceller::following(FS);
    let y = c.filtered(&x[..(15.0 * FS) as usize]);
    assert!(
        y.iter().zip(&x).all(|(a, b)| a.to_bits() == b.to_bits()),
        "nothing taken out before r is given"
    );
    assert_eq!(c.ratio(), None, "r is never searched for");
    let r = 1.0 + 20e-6;
    c.follow(r);
    let rest = &x[(15.0 * FS) as usize..];
    let y = c.filtered(rest);
    let warm = (USB_WHINE_WARM_S * FS) as usize;
    assert!(y[..warm]
        .iter()
        .zip(rest)
        .all(|(a, b)| a.to_bits() == b.to_bits()));
    assert!(c.running());
    // Settled: the last seconds of the take.
    let next = (10.0 * FS) as usize..(14.0 * FS) as usize;
    let raw = line_level(&rest[next.clone()], 5000.0 * r);
    let after = line_level(&y[next], 5000.0 * r);
    assert!(after < raw * 0.1, "the line is taken out: {after} of {raw}");
    // A moved r: retuned in place, still running, no fresh warm-up.
    c.follow(r + 1e-6);
    assert_eq!(c.ratio(), Some(r + 1e-6));
    c.filtered(&rest[..100]);
    assert!(c.running(), "a new r is not warmed again");
}

/// The warm-up summed a sample at a time (Norm 161 on #3028) agrees with
/// the whole fit at once, within 1e-12 of the largest amplitude: the
/// same sums in the same order, though a platform's maths library can
/// differ in the last bit between the two (2 ULP on macOS, Norm 161).
/// The routes agree with each other to the bit: their parity tests.
#[test]
fn the_warm_up_summed_as_it_comes_agrees_with_the_whole_fit() {
    let x = whined(28_800, 3.0, 1.0, 20.0, 0.003, 48_000);
    let steps: Vec<f64> = (1..=8)
        .map(|k| f64::from(k) * 1000.0 * (1.0 + 20e-6) / FS)
        .collect();
    let mut sums = Sums::new(steps.len());
    for &v in &x {
        sums.add_at(v, &steps);
    }
    let lines: Vec<Line> = steps.iter().map(|s| Line::new(s * FS, FS)).collect();
    let mut by_line = Sums::new(lines.len());
    for &v in &x {
        by_line.add(v, &lines);
    }
    let want = fit(&x, &steps);
    let most = want.iter().map(|a| a.norm()).fold(0.0, f64::max);
    for got in [sums.solve(), by_line.solve()] {
        for (a, b) in got.iter().zip(&want) {
            assert!((a.re - b.re).abs() <= 1e-12 * most, "{a} for {b}");
            assert!((a.im - b.im).abs() <= 1e-12 * most, "{a} for {b}");
        }
    }
}

/// A follower warming holds no sound and fits nothing until its last
/// warm-up sample, which then only solves the sums: no one block does
/// work in proportion to the warm-up (Norm 161 on #3028).
#[test]
fn a_followers_warm_up_is_summed_as_it_comes() {
    let x = whined(28_800, 3.0, 3.0, 20.0, 0.003, 48_000);
    let mut c = Canceller::following(FS);
    c.follow(1.0 + 20e-6);
    let warm = (USB_WHINE_WARM_S * FS) as usize;
    for (i, b) in x[..warm].chunks(480).enumerate() {
        c.filtered(b);
        assert!(c.gathered.is_empty(), "block {i} holds sound");
        if (i + 1) * 480 < warm {
            assert_eq!(c.warming.as_ref().map(|w| w.n), Some((i + 1) * 480));
        }
    }
    assert!(c.running());
    assert!(c.warming.is_none());
    c.filtered(&x[warm..]);
    assert!(c.gathered.is_empty(), "nor does it while it runs");
}

/// A cut during the warm-up starts it again (Vernon 228 on #3028): the
/// sums never span two recordings, so the lines come in only a whole
/// [`USB_WHINE_WARM_S`] after the cut.
#[test]
fn a_cut_during_the_warm_up_starts_it_again() {
    let x = whined(28_800, 3.0, 3.0, 20.0, 0.003, 48_000);
    let mut c = Canceller::following(FS);
    c.follow(1.0 + 20e-6);
    let half = (0.5 * FS) as usize;
    let warm = (USB_WHINE_WARM_S * FS) as usize;
    c.filtered(&x[..half]);
    c.cut_here();
    assert!(c.warming.is_none(), "the sums start again");
    c.filtered(&x[half..half + warm - 1]);
    assert!(!c.running(), "still warming, a sample short of a warm-up");
    c.filtered(&x[half + warm - 1..half + warm]);
    assert!(c.running());
}
