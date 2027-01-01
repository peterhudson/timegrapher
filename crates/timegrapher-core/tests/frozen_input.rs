//! A computer that freezes while the sound server goes on (#3839): the
//! sound it kept comes late, all together or by and by, and only what was
//! truly lost may be a break, live, in the take's clock log and in the live
//! clock. The cases are the issue's ruling.
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use timegrapher_core::{
    breaks::{Break, GapWatch, Live},
    capture::Block,
    clock::{ClockFit, ClockTracker},
    recorder::{clock_line_due, Recorder, SessionInfo},
};

const FS: usize = 1000;
/// The card's own error, which the clock must still read.
const CARD_PPM: f64 = -20.0;
/// When the freeze starts, true seconds into the take.
const AT_S: f64 = 900.0;

/// From `at` on, nothing arrives for `len` seconds; the first `kept` of
/// that sound come afterwards at `speed` times real time, in lumps of
/// `lump` seconds, and the rest is lost.
#[derive(Clone, Copy)]
struct Freeze {
    at: f64,
    len: f64,
    kept: f64,
    speed: f64,
    lump: f64,
}

fn freeze(len: f64, kept: f64) -> Freeze {
    Freeze {
        at: AT_S,
        len,
        kept,
        speed: 1e4,
        lump: 0.0,
    }
}

/// Each block of a take of 40 min, or to 500 s past its last freeze: true
/// seconds by its end, and its arrival.
fn arrivals(block_s: f64, freezes: &[Freeze]) -> Vec<(f64, f64)> {
    let step = block_s * (1.0 - CARD_PPM * 1e-6);
    let mut todo = freezes.iter().peekable();
    let (mut t, mut free, mut seed) = (0.0, 0.0f64, 7u64);
    let end = freezes.iter().map(|f| f.at + f.len + 500.0);
    let end = end.fold(2400.0, f64::max);
    let mut out = Vec::new();
    while t < end {
        if let Some(f) = todo.next_if(|f| t >= f.at) {
            let (from, wake) = (t, t + f.len);
            free = wake.max(free);
            let mut lost = false;
            let mut held = 0.0;
            loop {
                if !lost && t - from >= f.kept - 1e-9 {
                    lost = true;
                    t = t.max(wake);
                }
                if lost && free <= t + step {
                    break;
                }
                t += step;
                held += block_s;
                if f.lump == 0.0 {
                    free += block_s / f.speed;
                } else if held >= f.lump - 1e-9 {
                    held = 0.0;
                    free += 0.15;
                }
                free = free.max(t);
                out.push((t, free));
            }
            continue;
        }
        t += step;
        // Ordinary jitter, up to 30 ms, with no pattern the log's lines
        // could fall in step with.
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        out.push((t, t + 0.03 * (seed >> 40) as f64 / (1u64 << 24) as f64));
    }
    out
}

/// What the input told of at a block: nothing, or a drop or a glitch.
type Told = Option<(usize, fn(&mut GapWatch) -> Vec<Live>)>;

struct Heard {
    /// Audio seconds and the gap of each break and cut.
    breaks: Vec<Break>,
    /// How far the take's time is ahead at its end, seconds.
    ahead_s: f64,
    /// The clock log's lines.
    log: Vec<(f64, f64)>,
    blocks: usize,
    /// Each block's end in the take's time, seconds.
    ends: Vec<f64>,
}

impl Heard {
    /// The breaks that lost time, as (audio seconds, gap).
    fn lost(&self) -> Vec<(f64, f64)> {
        let lost = self.breaks.iter().filter(|b| b.gap_s > 0.0);
        lost.map(|b| (b.audio_s, b.gap_s)).collect()
    }

    /// The reopened take's clock, with its listed breaks.
    fn reopened(&self) -> ClockFit {
        let mut fit = ClockFit::for_rates(&self.log).expect("a clock log");
        fit.place_breaks(&self.breaks);
        fit
    }
}

fn hear(block_s: f64, arrivals: &[(f64, f64)], told: Told) -> Heard {
    let start = UNIX_EPOCH + Duration::from_secs(1_800_000_000);
    let samples = (block_s * FS as f64).round() as usize;
    let mut w = GapWatch::new(FS as u32);
    let mut out = Vec::new();
    for (k, a) in arrivals.iter().enumerate() {
        if let Some((_, tell)) = told.filter(|t| t.0 == k) {
            out.extend(tell(&mut w));
        }
        out.extend(w.push(Block {
            samples: vec![k as f32; samples],
            at: start + Duration::from_secs_f64(a.1),
        }));
    }
    out.extend(w.finish());
    let (mut audio, mut gaps) = (0.0, 0.0);
    let mut last: Option<SystemTime> = None;
    // As the recorder logs: no line for sound that came late.
    let mut late = false;
    let mut h = Heard {
        breaks: Vec::new(),
        ahead_s: 0.0,
        log: Vec::new(),
        blocks: 0,
        ends: Vec::new(),
    };
    for l in out {
        let gap_s = l.lost_s();
        match l {
            Live::Late => late = true,
            Live::Break(_) => late = false,
            _ => {}
        }
        let Live::Block(b) = l else {
            gaps += gap_s;
            h.breaks.push(Break {
                audio_s: audio,
                gap_s,
            });
            last = None;
            continue;
        };
        assert_eq!(b.samples[0], h.blocks as f32, "blocks out of order");
        h.blocks += 1;
        audio += block_s;
        h.ends.push(audio + gaps);
        if !late && clock_line_due(audio, last, b.at) {
            last = Some(b.at);
            let at = b.at.duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
            h.log.push((audio, at));
        }
    }
    h.ahead_s = audio + gaps - arrivals.last().unwrap().0;
    h
}

/// Hear `freezes` in long and short blocks: the breaks that lost time are
/// `want` (audio seconds, gap), the time is right to 0.25 s and the
/// reopened clock to 3 ppm.
fn check(what: &str, freezes: &[Freeze], want: &[(f64, f64)]) {
    check_to(3.0, what, freezes, want);
}

/// [`check`], with the reopened clock right to `ppm`.
fn check_to(ppm: f64, what: &str, freezes: &[Freeze], want: &[(f64, f64)]) {
    for block_s in [0.1, 0.02] {
        let h = hear(block_s, &arrivals(block_s, freezes), None);
        let lost = h.lost();
        let what = format!("{what}, blocks of {block_s} s: {lost:?}");
        assert_eq!(lost.len(), want.len(), "{what}");
        for (l, w) in lost.iter().zip(want) {
            assert!((l.0 - w.0).abs() < 0.25, "{what}");
            assert!((l.1 - w.1).abs() < 0.25, "{what}");
        }
        assert!(h.ahead_s.abs() < 0.25, "{what}: {} s ahead", h.ahead_s);
        let fit = h.reopened();
        assert!(fit.withheld.is_none(), "{what}: {:?}", fit.withheld);
        assert!((fit.ppm - CARD_PPM).abs() < ppm, "{what}: {} ppm", fit.ppm);
        // A line left out as late is counted as left out. The three of the
        // first 3 s and the last are neither (#4851).
        assert_eq!(fit.points + fit.rejected + 4, h.log.len(), "{what}");
    }
}

#[test]
fn a_freeze_that_kept_all_its_sound_is_no_break() {
    for len in [12.0, 40.0] {
        check("all kept", &[freeze(len, len)], &[]);
    }
}

#[test]
fn a_freeze_that_kept_some_sound_is_one_break_of_the_rest() {
    for (len, kept) in [(12.0, 8.0), (40.0, 30.0), (80.0, 46.0)] {
        let f = [freeze(len, kept)];
        check("some kept", &f, &[(AT_S + kept, len - kept)]);
        // Nothing says the late sound follows the sound before it, so a
        // cut goes at its start.
        let h = hear(0.1, &arrivals(0.1, &f), None);
        let cut = h.breaks.iter().find(|b| b.gap_s == 0.0).expect("a cut");
        assert!((cut.audio_s - AT_S).abs() < 0.25, "{cut:?}");
    }
}

#[test]
fn a_sleep_is_one_break_whatever_sound_was_kept() {
    for kept in [0.0, 4.0, 9.0] {
        let lost = (AT_S + kept, 600.0 - kept);
        check("asleep", &[freeze(600.0, kept)], &[lost]);
    }
    let lost = (AT_S + 0.3, 2400.0 - 0.3);
    check("asleep for 40 min", &[freeze(2400.0, 0.3)], &[lost]);
}

#[test]
fn late_sound_that_comes_slowly_or_in_lumps_is_no_break() {
    for speed in [1.2, 2.0] {
        let f = Freeze {
            speed,
            ..freeze(12.0, 12.0)
        };
        check("slowly", &[f], &[]);
    }
    let lumps = Freeze {
        lump: 0.5,
        ..freeze(12.0, 12.0)
    };
    check("in lumps", &[lumps], &[]);
}

#[test]
fn sound_lost_just_after_or_before_a_freeze_is_still_found() {
    let lost = |at| Freeze {
        at,
        ..freeze(5.0, 0.0)
    };
    check(
        "lost after",
        &[freeze(12.0, 12.0), lost(AT_S + 13.0)],
        &[(AT_S + 13.0, 5.0)],
    );
    // The scatter of the log's lines alone reaches 3 ppm once a break
    // parts it, so this pair is the ruling's own.
    let later = Freeze {
        at: AT_S + 6.0,
        ..freeze(12.0, 12.0)
    };
    check("lost before", &[lost(AT_S), later], &[(AT_S, 5.0)]);
}

#[test]
fn two_losses_close_together_are_two_breaks_of_their_own_length() {
    let first = freeze(6.0, 0.0);
    // 2 s of sound after the first, while it is still being judged.
    let second = Freeze {
        at: AT_S + 8.0,
        ..freeze(3.0, 0.0)
    };
    check(
        "lost twice",
        &[first, second],
        &[(AT_S, 6.0), (AT_S + 2.0, 3.0)],
    );
}

#[test]
fn a_delay_that_only_drifts_after_a_sleep_is_not_waited_for() {
    // 0.05 s less delay in each second of sound: under what late sound
    // that is still coming makes.
    let mut w = GapWatch::new(FS as u32);
    let mut given = None;
    for k in 0..400 {
        let t = 0.1 * (k + 1) as f64;
        let late = if t > 20.0 {
            600.0 - 0.05 * (t - 20.0)
        } else {
            1.0
        };
        let out = w.push(Block {
            samples: vec![0.0; FS / 10],
            at: UNIX_EPOCH + Duration::from_secs_f64(1.8e9 + t + late),
        });
        if out.iter().any(|l| matches!(l, Live::Break(_))) {
            given.get_or_insert(t);
        }
    }
    let t = given.expect("a break");
    assert!(t < 26.0, "judged only after {:.1} s of sound", t - 20.0);
}

#[test]
fn a_glitch_after_a_late_line_stays_where_it_was() {
    let a = arrivals(0.1, &[freeze(12.0, 12.0)]);
    // 3 s after waking, before the log's next line.
    let k = a.iter().position(|b| b.0 > AT_S + 15.0).unwrap();
    let h = hear(0.1, &a, Some((k, |w| w.glitch())));
    let late = |l: &&(f64, f64)| l.0 > AT_S && l.0 < h.breaks[0].audio_s;
    assert_eq!(h.log.iter().filter(late).count(), 1, "the late line");
    let fit = h.reopened();
    assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
    assert_eq!(fit.breaks[0].audio_s, h.breaks[0].audio_s);
}

#[test]
fn a_late_line_and_a_gap_later_leave_the_clock_right() {
    for len in [4.0, 12.0] {
        let gap = Freeze {
            at: 1800.0,
            ..freeze(60.0, 0.0)
        };
        check("a gap later", &[freeze(len, len), gap], &[(1800.0, 60.0)]);
    }
}

#[test]
fn the_live_clock_reads_right_after_a_freeze() {
    for len in [4.0, 12.0] {
        let mut t = ClockTracker::new(FS as u32);
        for (_, at) in arrivals(0.02, &[freeze(len, len)]) {
            t.push(20, UNIX_EPOCH + Duration::from_secs_f64(1.8e9 + at));
        }
        let ppm = t.fit().expect("a clock").ppm;
        assert!((ppm - CARD_PPM).abs() < 3.0, "{len} s: {ppm} ppm");
    }
}

#[test]
fn a_drop_or_a_glitch_during_the_late_sound_keeps_its_place() {
    let a = arrivals(0.1, &[freeze(12.0, 12.0)]);
    // 6 s into the late sound. A drop of 2 s: that sound never comes, and
    // its true time is in the drop.
    let k = a.iter().position(|b| b.0 > AT_S + 6.0).unwrap();
    let mut dropped = a.clone();
    dropped.drain(k..k + 20);
    let h = hear(0.1, &dropped, Some((k, |w| w.lost(2 * FS as u64))));
    assert_eq!(h.breaks.len(), 1, "{:?}", h.breaks);
    assert!((h.breaks[0].audio_s - k as f64 * 0.1).abs() < 1e-6);
    assert_eq!(h.breaks[0].gap_s, 2.0);
    assert!(h.ahead_s.abs() < 0.25, "{} s ahead", h.ahead_s);

    let h = hear(0.1, &a, Some((k, |w| w.glitch())));
    assert_eq!(h.breaks.len(), 1, "{:?}", h.breaks);
    assert!((h.breaks[0].audio_s - k as f64 * 0.1).abs() < 1e-6);
    assert_eq!(h.breaks[0].gap_s, 0.0);
    assert!(h.ahead_s.abs() < 0.25, "{} s ahead", h.ahead_s);
}

/// #3899: the time lost is at the end of the sound that was kept, so that
/// sound sits at its true time in the take.
#[test]
fn sound_that_came_late_sits_at_its_true_time() {
    let a = arrivals(0.1, &[freeze(80.0, 46.0)]);
    let h = hear(0.1, &a, None);
    let first = a.iter().position(|b| b.1 - b.0 > 1.0).unwrap();
    let off = |k: usize| h.ends[k] - a[k].0;
    let kept = a[first..].iter().take_while(|b| b.1 - b.0 > 1.0).count();
    assert_eq!(kept, 460, "46 s of late sound");
    for k in first..first + kept {
        assert!((off(k) - off(first - 1)).abs() < 1e-3, "block {k}");
    }
}

#[test]
fn a_drop_or_a_glitch_in_late_sound_before_a_loss_keeps_its_place() {
    let a = arrivals(0.1, &[freeze(80.0, 46.0)]);
    let k = a.iter().position(|b| b.0 > AT_S + 20.0).unwrap();
    let mut dropped = a.clone();
    dropped.drain(k..k + 20);
    let drop: Told = Some((k, |w| w.lost(2 * FS as u64)));
    let glitch: Told = Some((k, |w| w.glitch()));
    for (heard, told, gap) in [(&dropped, drop, 2.0), (&a, glitch, 0.0)] {
        let h = hear(0.1, heard, told);
        assert_eq!(h.breaks.len(), 3, "{:?}", h.breaks);
        assert_eq!(h.breaks[0].gap_s, 0.0);
        assert!((h.breaks[1].audio_s - k as f64 * 0.1).abs() < 1e-6);
        assert_eq!(h.breaks[1].gap_s, gap);
        assert!((h.breaks[2].gap_s - 34.0).abs() < 0.25, "{:?}", h.breaks);
        assert!(h.ahead_s.abs() < 0.25, "{} s ahead", h.ahead_s);
    }
}

#[test]
fn an_input_that_ends_during_the_late_sound_loses_nothing() {
    let slow = Freeze {
        speed: 2.0,
        ..freeze(12.0, 12.0)
    };
    let a = arrivals(0.1, &[slow]);
    let first = a.iter().position(|b| b.0 > AT_S).unwrap();
    for held in [1, 30, 100] {
        let a = &a[..first + held];
        assert_eq!(hear(0.1, a, None).blocks, a.len(), "{held} blocks held");
    }
}

#[test]
fn the_log_alone_puts_a_break_at_the_first_line_after_it() {
    let h = hear(0.1, &arrivals(0.1, &[freeze(12.0, 3.0)]), None);
    let first = h.log.iter().find(|l| l.0 > AT_S).unwrap().0;
    let fit = ClockFit::for_rates(&h.log).unwrap();
    assert_eq!(fit.breaks.len(), 1, "{:?}", fit.breaks);
    assert_eq!(fit.breaks[0].audio_s, first);
    assert!((fit.breaks[0].gap_s - 9.0).abs() < 0.25, "{:?}", fit.breaks);
    assert!((fit.ppm - CARD_PPM).abs() < 3.0, "{} ppm", fit.ppm);
}

/// A stall of 4 s that kept `kept` seconds of its sound, which then comes at
/// once, at twice real time and in lumps (#3841).
fn short_stalls(kept: f64) -> [Freeze; 3] {
    let f = freeze(4.0, kept);
    [f, Freeze { speed: 2.0, ..f }, Freeze { lump: 0.5, ..f }]
}

#[test]
fn a_short_stall_that_kept_most_of_its_sound_is_one_break_of_the_rest() {
    // The time is lost where the sound kept ends (#3899).
    let lost = [(AT_S + 3.0, 1.0)];
    for f in short_stalls(3.0) {
        check_to(12.0, "4 s, 3 s kept", &[f], &lost);
        // A second stall soon after, its sound all kept, is no break. One
        // that starts within about 1 s is still judged with the first.
        let second = Freeze {
            at: AT_S + 5.6,
            ..freeze(2.0, 2.0)
        };
        let what = "4 s, 3 s kept, then 2 s";
        check_to(12.0, what, &[f, second], &lost);
    }
}

#[test]
fn a_short_stall_that_kept_all_its_sound_is_no_break() {
    for f in short_stalls(4.0) {
        check("4 s, all kept", &[f], &[]);
    }
}

#[test]
fn a_short_stalls_sound_that_comes_back_slowly_is_waited_for() {
    // #4039: at 1.2 times real time or in lumps of 0.2 s, 4 s all kept read
    // as a break of seconds.
    let f = freeze(4.0, 4.0);
    let slow = [Freeze { speed: 1.2, ..f }, Freeze { lump: 0.2, ..f }];
    for f in slow {
        check("4 s, all kept, coming slowly", &[f], &[]);
    }
    // Wherever it falls between the clock log's lines.
    for later_s in [2.5, 5.0, 7.5] {
        let at = AT_S + later_s;
        check("the same, later", &[Freeze { at, ..slow[0] }], &[]);
    }
    // With none kept there is nothing to wait for: 4 s to cover the stall,
    // and the blocks it is judged on.
    let block_s = 0.1;
    let a = arrivals(block_s, &[freeze(4.0, 0.0)]);
    let first = a.iter().position(|b| b.0 > AT_S).unwrap();
    let mut w = GapWatch::new(FS as u32);
    let mut judged = None;
    for (k, b) in a.iter().enumerate() {
        let out = w.push(Block {
            samples: vec![0.0; (block_s * FS as f64) as usize],
            at: UNIX_EPOCH + Duration::from_secs_f64(1.8e9 + b.1),
        });
        if out.iter().any(|l| matches!(l, Live::Break(_))) {
            judged.get_or_insert(k);
        }
    }
    let held_s = (judged.expect("a break") - first) as f64 * block_s;
    assert!(held_s < 4.6, "held for {held_s} s");
    check("4 s, none kept", &[freeze(4.0, 0.0)], &[(AT_S, 4.0)]);
}

#[test]
fn a_stall_under_a_second_that_lost_half_its_sound_is_one_break() {
    // Less than `MIN_GAP_S` lost, but half the stall: half is enough.
    let h = hear(0.02, &arrivals(0.02, &[freeze(0.8, 0.4)]), None);
    let lost = h.lost();
    assert_eq!(lost.len(), 1, "{lost:?}");
    assert!((lost[0].0 - (AT_S + 0.4)).abs() < 0.1, "{lost:?}");
    assert!((lost[0].1 - 0.4).abs() < 0.05, "{lost:?}");
    assert!(h.ahead_s.abs() < 0.1, "{} s ahead", h.ahead_s);
}

#[test]
fn an_input_that_ends_during_a_short_stalls_late_sound_is_judged_by_half() {
    // All kept, at twice real time: what is still missing at the end is only
    // late, so it is a break from half the rise up, as before #3841.
    let block_s = 0.02;
    let a = arrivals(block_s, &[short_stalls(4.0)[1]]);
    let first = a.iter().position(|b| b.0 > AT_S).unwrap();
    for (heard_s, breaks) in [(0.5, 1), (5.0, 0), (6.0, 0), (7.0, 0)] {
        let n = first + (heard_s / block_s) as usize;
        let h = hear(block_s, &a[..n], None);
        assert_eq!(h.blocks, n, "{heard_s} s heard: blocks lost");
        assert_eq!(h.lost().len(), breaks, "{heard_s} s heard: {:?}", h.lost());
    }
}

#[test]
fn time_lost_while_a_short_stalls_sound_still_comes_is_counted() {
    // 4 s, all kept, coming at 1.2 times real time, and 3 s lost 0.3 s
    // after: counted from the least late block, not from the first.
    let first = Freeze {
        speed: 1.2,
        ..freeze(4.0, 4.0)
    };
    let second = Freeze {
        at: AT_S + 4.3,
        ..freeze(3.0, 0.0)
    };
    for block_s in [0.1, 0.02] {
        let h = hear(block_s, &arrivals(block_s, &[first, second]), None);
        assert_eq!(h.lost().len(), 1, "{:?}", h.lost());
        assert!(h.ahead_s.abs() < 0.6, "{} s ahead", h.ahead_s);
    }
}

/// The breaks a recorder lists for `arrivals`, their gaps in order, where
/// it is `paused_here` at each as the app does ([`Recorder::pause_here`]),
/// or only told of the loss as the command line does.
fn recorded(arrivals: &[(f64, f64)], block_s: f64, paused_here: bool) -> Vec<f64> {
    static TAKES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = TAKES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("tg-frozen-{n}-{}", std::process::id()));
    let info = SessionInfo {
        watch: String::new(),
        position: "DU".into(),
        lift_deg: 52.0,
        bph: Some(28800),
        device: "test".into(),
        sample_rate: FS as u32,
        bits: 16,
        software: "test".into(),
        calibre: String::new(),
        escapement: None,
    };
    let mut rec = Recorder::start(&base, info).unwrap();
    let mut w = GapWatch::new(FS as u32);
    let samples = (block_s * FS as f64).round() as usize;
    let mut out = Vec::new();
    for a in arrivals {
        out.extend(w.push(Block {
            samples: vec![0.1; samples],
            at: UNIX_EPOCH + Duration::from_secs_f64(1.8e9 + a.1),
        }));
    }
    out.extend(w.finish());
    for l in out {
        if let Live::Block(b) = &l {
            rec.write(b).unwrap();
            continue;
        }
        if paused_here {
            rec.pause_here().unwrap();
            rec.resume("test");
        }
        rec.lost_at(&l);
    }
    let gaps = rec.breaks().iter().map(|b| b.gap_s).collect();
    drop(rec);
    let _ = std::fs::remove_dir_all(&base);
    gaps
}

/// The take counts the time away once, whichever surface records it: none
/// at the start of the sound that came late, and what was lost at its end
/// (Walter 303 on #4153).
#[test]
fn a_recorder_counts_a_freeze_or_a_sleep_once() {
    let cases = [
        // Linux: the sound server went on, and kept the first of the sound.
        ("frozen", freeze(130.0, 44.0), 86.0),
        ("frozen, all kept", freeze(12.0, 12.0), 0.0),
        // A sleep, where the input stops too (macOS and Windows): only what
        // its buffer held is left, or nothing.
        ("asleep", freeze(600.0, 0.3), 599.7),
        ("asleep, none kept", freeze(600.0, 0.0), 600.0),
    ];
    for (what, f, lost) in cases {
        for block_s in [0.1, 0.02] {
            let a = arrivals(block_s, &[Freeze { at: 30.0, ..f }]);
            let a = &a[..a.partition_point(|b| b.0 < 30.0 + f.len + 30.0)];
            let app = recorded(a, block_s, true);
            let what = format!("{what}, blocks of {block_s} s: {app:?}");
            assert!((app.iter().sum::<f64>() - lost).abs() < 0.25, "{what}");
            let line = recorded(a, block_s, false);
            assert_eq!(app.len(), line.len(), "{what}, {line:?}");
            for (a, l) in app.iter().zip(&line) {
                assert!((a - l).abs() < 1e-3, "{what}, {line:?}");
            }
        }
    }
}
