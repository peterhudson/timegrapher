//! USB lines read across a take's parts and breaks (#2991, Norm 156's
//! ruling): every unbroken stretch is read on its own and the lines'
//! powers summed, by one core reader that a saved take, a take kept as
//! its analysis and a live reading all call.

use std::path::{Path, PathBuf};
use timegrapher_core::analysis::{analyze, AnalysisConfig};
use timegrapher_core::analysis_take::{self, StoredUsbClock};
use timegrapher_core::audio::{self, Audio};
use timegrapher_core::clock;
use timegrapher_core::keeper::{KeepAs, Keeper};
use timegrapher_core::stream::StreamConfig;
use timegrapher_core::synth::{generate, Rng, SynthConfig};
use timegrapher_core::usbclock::{self, LiveClock, UsbClock};

/// The card of #2987's metronome: 11.574 ppm slow, so a true rate of 0
/// reads +1.0 s/d on it.
const CARD_PPM: f64 = -11.574;
const FS: u32 = 48_000;

/// `seconds` of a 12,000 bph watch at +1.0 s/d on the card's clock, with
/// the bus's true 3 to 10 kHz lines as that card hears them (a card `ppm`
/// fast hears them `ppm` low), as the CLI repro on #2991 has it.
fn track(seconds: f64) -> Vec<f32> {
    let cfg = SynthConfig {
        bph: 12000,
        rate_s_per_day: 1.0,
        beat_error_ms: 0.0,
        duration_s: seconds,
        ..Default::default()
    };
    let mut a = generate(&cfg, |_| 270.0, |_| 0.0);
    assert_eq!(a.sample_rate, FS);
    for k in 3..=10 {
        let f = 1000.0 * f64::from(k) * (1.0 - CARD_PPM * 1e-6);
        for (i, v) in a.samples.iter_mut().enumerate() {
            *v +=
                (0.001 * (2.0 * std::f64::consts::PI * f * i as f64 / f64::from(FS)).sin()) as f32;
        }
    }
    a.samples
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tg-usb-parts-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A take of `parts` in `dir`, as the recorder writes one: a file for
/// each, `audio-001.wav` on, and a `session.json` listing them with the
/// breaks at `breaks` (frames before each). Returns its files, and their
/// sound as read back from them (16-bit).
fn take(dir: &Path, parts: &[&[f32]], breaks: &[usize]) -> (Vec<PathBuf>, Vec<Vec<f32>>) {
    let mut files = Vec::new();
    let mut sound = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let path = dir.join(format!("audio-{:03}.wav", i + 1));
        let a = Audio {
            samples: p.to_vec(),
            sample_rate: FS,
        };
        audio::write_wav(&path, &a).unwrap();
        sound.push(audio::load(&path).unwrap().samples);
        files.push(path);
    }
    let names: Vec<String> = (1..=parts.len())
        .map(|i| format!("audio-{i:03}.wav"))
        .collect();
    let listed: Vec<serde_json::Value> = breaks
        .iter()
        .map(|&f| {
            serde_json::json!({
                "audio_s": f as f64 / f64::from(FS),
                "frame": f,
                "gap_s": 0.0,
            })
        })
        .collect();
    let json = serde_json::json!({
        "sample_rate": FS,
        "segments": names,
        "breaks": listed,
    });
    std::fs::write(dir.join("session.json"), json.to_string()).unwrap();
    (files, sound)
}

fn at(s: f64) -> usize {
    (s * f64::from(FS)).round() as usize
}

fn stored(c: UsbClock) -> StoredUsbClock {
    StoredUsbClock {
        ppm: c.ppm,
        lines: c.lines,
        spread_ppm: c.spread_ppm,
    }
}

/// Item 3 of Norm 156's acceptance: the #2991 repro, a 45 s take split at
/// 12.99 s with no sound lost, reads the lines of the whole: as many as
/// the one-file read, within 0.2 ppm of it. Before, the first part alone
/// was read, under 30 s, and gave none.
#[test]
fn a_take_split_before_30_s_reads_the_lines_of_its_whole_sound() {
    let dir = scratch("split");
    let x = track(45.0);
    let cut = at(12.99);
    let (files, sound) = take(&dir, &[&x[..cut], &x[cut..]], &[cut]);
    let joined: Vec<f32> = sound.concat();
    let one = usbclock::measure(&joined, FS).expect("the one file's lines");
    let split = clock::usb_lines(&files).unwrap().expect("the parts' lines");
    assert_eq!(split.lines, one.lines, "{split:?} against {one:?}");
    assert!(
        (split.ppm - one.ppm).abs() < 0.2,
        "{split:?} against {one:?}"
    );
    assert!((split.ppm - CARD_PPM).abs() < 0.2, "{split:?}");
    // The first part alone, as read before, holds too little sound.
    assert_eq!(clock::usb_lines(&files[..1]).unwrap(), None);
    let _ = std::fs::remove_dir_all(dir);
}

/// Item 4: with sound lost at the break, each stretch read on its own
/// keeps every line within 0.2 ppm of the card's true error, where the
/// parts joined end to end (as live joined them before) do not.
#[test]
fn sound_lost_at_a_break_leaves_the_lines_where_they_are() {
    let x = track(45.0);
    let unsplit = usbclock::measure(&x, FS).expect("lines");
    for (split_s, lost_ms) in [(12.99, 7.3), (22.5, 13.1)] {
        let a = at(split_s);
        let lost = at(lost_ms / 1000.0);
        let (before, after) = (&x[..a], &x[a + lost..]);
        let read = usbclock::measure_parts(&[before, after], FS).expect("lines");
        assert_eq!(read.lines, unsplit.lines, "{split_s} s: {read:?}");
        assert!((read.ppm - CARD_PPM).abs() < 0.2, "{split_s} s: {read:?}");
        // Saved as a take, the same.
        let dir = scratch(&format!("lost-{a}"));
        let (files, _) = take(&dir, &[before, after], &[a]);
        let saved = clock::usb_lines(&files).unwrap().expect("lines");
        assert_eq!(saved.lines, unsplit.lines, "{split_s} s: {saved:?}");
        assert!((saved.ppm - CARD_PPM).abs() < 0.2, "{split_s} s: {saved:?}");
        let _ = std::fs::remove_dir_all(dir);
        // Joined end to end, the lost sound's phase step moves the lines.
        let joined = [before, after].concat();
        let wrong = usbclock::measure(&joined, FS);
        assert!(
            wrong.is_none_or(|w| w.lines < unsplit.lines || (w.ppm - CARD_PPM).abs() >= 0.2),
            "{split_s} s joined: {wrong:?}"
        );
    }
}

/// Item 5: live = saved = kept, at every live read. A two-part take with
/// sound lost at its break is heard by [`usbclock::Live`] part by part,
/// cut at the break, and saved at each length a live read is due: the
/// saved take's lines, the live reading's, the analysis kept from its
/// files and the analysis a [`Keeper`] keeps while it records are one.
#[test]
fn live_saved_and_kept_read_the_same_lines_at_every_read() {
    let x = track(66.0);
    let a = at(12.99);
    let lost = at(0.0073);
    let parts_heard = [&x[..a], &x[a + lost..]];
    let mut live = usbclock::Live::new(FS);
    let mut reads = Vec::new();
    let mut heard = 0usize;
    for (i, part) in parts_heard.iter().enumerate() {
        if i > 0 {
            live.cut_at(heard);
        }
        for block in part.chunks(4800) {
            live.push(block);
            heard += block.len();
            let Some(t) = live.due() else {
                continue;
            };
            live.set(usbclock::measure_at(&live.samples(t), FS, t));
            let c = live.clock();
            let n = at(t);
            // The take saved now: its sound to this sample.
            let dir = scratch(&format!("eq-{n}"));
            let (files, sound) = if n <= a {
                take(&dir, &[&x[..n]], &[])
            } else {
                let second = &x[a + lost..a + lost + (n - a)];
                take(&dir, &[&x[..a], second], &[a])
            };
            let saved = clock::usb_lines(&files).unwrap();
            let LiveClock::Measured { clock: lines, .. } = c else {
                panic!("{t} s: {c:?}");
            };
            reads.push(t);
            let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
            let cfg = StreamConfig::default();
            let analysed = analysis_take::measure(&paths, &cfg, &[], serde_json::json!({}), |_| {})
                .unwrap()
                .header
                .usb_clock;
            let keeper = Keeper::start(KeepAs {
                sample_rate: FS,
                bytes_per_frame: 2,
                cfg: cfg.clone(),
                shapes: Vec::new(),
                software: serde_json::json!({}),
                checkpoints: None,
            });
            for (j, s) in sound.iter().enumerate() {
                if j > 0 {
                    assert!(keeper.cut());
                }
                for b in s.chunks(4800) {
                    assert!(keeper.push(b));
                }
            }
            let kept = keeper.finish().unwrap().header.usb_clock;
            // The live reading heard the f32 sound and the saved one its
            // 16-bit file, so the live one is read again on the files'
            // sound, cut as live cut it.
            let mut again = usbclock::Live::new(FS);
            for (j, s) in sound.iter().enumerate() {
                if j > 0 {
                    again.cut_at(a);
                }
                again.push(s);
            }
            let LiveClock::Measured {
                clock: on_files, ..
            } = usbclock::measure_at(&again.samples(t), FS, t)
            else {
                panic!("{t} s on the files' sound");
            };
            assert_eq!(saved, Some(on_files), "{t} s: saved against live");
            assert_eq!(analysed, Some(stored(on_files)), "{t} s: kept from files");
            assert_eq!(kept, Some(stored(on_files)), "{t} s: kept while recorded");
            assert!((lines.ppm - on_files.ppm).abs() < 0.05, "{t} s: {lines:?}");
            assert!((lines.ppm - CARD_PPM).abs() < 0.2, "{t} s: {lines:?}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    assert_eq!(heard, x.len() - lost);
    assert_eq!(reads, [30.0, 60.0]);
}

/// The lines of a take's files as an analysis kept from them reads them.
fn kept_from(files: &[PathBuf]) -> Option<StoredUsbClock> {
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    analysis_take::measure(
        &paths,
        &StreamConfig::default(),
        &[],
        serde_json::json!({}),
        |_| {},
    )
    .unwrap()
    .header
    .usb_clock
}

/// A stall or a sleep inside one file, as the recorder writes it since
/// #2605: sound lost at 12.99 s, listening carried on in the same file,
/// and the break listed in `session.json` by its frame. The saved take
/// and the analysis kept from it cut there and keep every line within
/// 0.2 ppm of the card's error; read across, as with the listed break
/// ignored, item 4 shows the lines move.
#[test]
fn a_break_listed_inside_one_file_cuts_its_lines_there() {
    let x = track(45.0);
    let unsplit = usbclock::measure(&x, FS).expect("lines");
    let (a, lost) = (at(12.99), at(0.0073));
    let heard = [&x[..a], &x[a + lost..]].concat();
    let dir = scratch("in-file");
    let (files, _) = take(&dir, &[&heard], &[a]);
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    assert_eq!(clock::usb_cuts(&paths, &[heard.len()], FS), [a]);
    let saved = clock::usb_lines(&files).unwrap().expect("lines");
    assert_eq!(saved.lines, unsplit.lines, "{saved:?}");
    assert!((saved.ppm - CARD_PPM).abs() < 0.2, "{saved:?}");
    assert_eq!(kept_from(&files), Some(stored(saved)));
    let _ = std::fs::remove_dir_all(dir);
}

/// Sound files given on their own, with no `session.json` beside them
/// (`timegrapher long a.wav b.wav`), are cut at each file: 7.3 ms lost
/// between them leaves every line within 0.2 ppm.
#[test]
fn plain_files_with_no_session_json_are_cut_at_each_file() {
    let x = track(45.0);
    let unsplit = usbclock::measure(&x, FS).expect("lines");
    let (a, lost) = (at(12.99), at(0.0073));
    let dir = scratch("plain");
    let (files, sound) = take(&dir, &[&x[..a], &x[a + lost..]], &[]);
    std::fs::remove_file(dir.join("session.json")).unwrap();
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    let lens: Vec<usize> = sound.iter().map(Vec::len).collect();
    assert_eq!(clock::usb_cuts(&paths, &lens, FS), [a]);
    let saved = clock::usb_lines(&files).unwrap().expect("lines");
    assert_eq!(saved.lines, unsplit.lines, "{saved:?}");
    assert!((saved.ppm - CARD_PPM).abs() < 0.2, "{saved:?}");
    assert_eq!(kept_from(&files), Some(stored(saved)));
    let _ = std::fs::remove_dir_all(dir);
}

/// The cuts stop at the 600 s the lines are read over: a break or a file
/// past them, or at the very start, cuts nothing.
#[test]
fn a_takes_cuts_are_those_inside_the_sound_read() {
    let dir = scratch("cuts");
    let keep = at(usbclock::MAX_DURATION_S);
    let files: Vec<PathBuf> = (1..=3)
        .map(|i| dir.join(format!("audio-{i:03}.wav")))
        .collect();
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    // No session.json: the file starts alone, those past 600 s left out.
    assert_eq!(
        clock::usb_cuts(&paths, &[at(500.0), at(100.0), at(50.0)], FS),
        [at(500.0)]
    );
    assert_eq!(
        clock::usb_cuts(&paths[..1], &[keep + 10], FS),
        Vec::<usize>::new()
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// A stretch under 1 s (8 baseband blocks) adds nothing and its sound
/// doesn't count toward the 30 s: a Stop and Listen again that heard
/// 0.6 s more after 29.5 s gives no lines, 1.2 s more does.
#[test]
fn a_stretch_under_a_second_counts_for_nothing() {
    let x = track(31.0);
    let a = at(29.5);
    assert_eq!(
        usbclock::measure_parts(&[&x[..a], &x[a..at(30.1)]], FS),
        None
    );
    let read = usbclock::measure_parts(&[&x[..a], &x[a..at(30.7)]], FS).expect("lines");
    assert!((read.ppm - CARD_PPM).abs() < 0.2, "{read:?}");
}

/// The lines are read over the first 600 s of sound and no more: a file
/// longer than that (`analyze` of one plain file passes all of it) reads
/// as its first 600 s, and so do parts that run past it.
#[test]
fn the_lines_are_read_over_the_first_600_s_of_sound() {
    const LOW: u32 = 12_000;
    let n = 620 * LOW as usize;
    let mut seed = 0x2991_u64;
    let x: Vec<f32> = (0..n)
        .map(|i| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let noise = ((seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.02;
            let t = i as f64 / f64::from(LOW);
            let lines: f64 = [3000.0, 4000.0, 5000.0]
                .iter()
                .map(|f| {
                    0.002 * (2.0 * std::f64::consts::PI * f * (1.0 - CARD_PPM * 1e-6) * t).sin()
                })
                .sum();
            noise + lines as f32
        })
        .collect();
    let s = |t: f64| (t * f64::from(LOW)) as usize;
    let whole = usbclock::measure(&x, LOW).expect("lines");
    assert_eq!(Some(whole), usbclock::measure(&x[..s(600.0)], LOW));
    assert!((whole.ppm - CARD_PPM).abs() < 0.2, "{whole:?}");
    let a = s(590.0);
    assert_eq!(
        usbclock::measure_parts(&[&x[..a], &x[a..s(620.0)]], LOW),
        usbclock::measure_parts(&[&x[..a], &x[a..s(600.0)]], LOW),
    );
}

/// A saved take is fed to its readers file by file
/// ([`timegrapher_core::stream::feed_parts`]), with an empty block at
/// each listed break and nowhere else: the one place the USB whine
/// canceller starts again (Norm 160 on #3024). The sound between them is
/// the files' sound.
#[test]
fn a_take_is_fed_with_a_cut_at_each_listed_break_only() {
    let x = track(20.0);
    let (a, b) = (at(4.5), at(12.0));
    let dir = scratch("feed");
    let (files, sound) = take(&dir, &[&x[..b], &x[b..]], &[a, b]);
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    let (mut fed, mut cuts) = (Vec::new(), Vec::new());
    let lens = timegrapher_core::stream::feed_parts(&paths, &mut |block| {
        if block.is_empty() {
            cuts.push(fed.len());
        } else {
            fed.extend_from_slice(block);
        }
        true
    })
    .unwrap();
    assert_eq!(lens, [sound[0].len(), sound[1].len()]);
    assert_eq!(fed, sound.concat());
    assert_eq!(cuts, [a, b]);
    let _ = std::fs::remove_dir_all(dir);
    // The same files with only the break inside the first listed: the
    // second file's start is no break (the recorder starts a file each
    // hour of unbroken sound), so it is not cut.
    let dir = scratch("feed-one-break");
    let (files, _) = take(&dir, &[&x[..b], &x[b..]], &[a]);
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    let mut cuts = Vec::new();
    let mut fed = 0;
    timegrapher_core::stream::feed_parts(&paths, &mut |block| {
        if block.is_empty() {
            cuts.push(fed);
        }
        fed += block.len();
        true
    })
    .unwrap();
    assert_eq!(cuts, [a]);
    let _ = std::fs::remove_dir_all(dir);
}

/// With the filter off, a file that ends exactly where the stretch starts
/// is skipped unread, by the length its header gives
/// ([`timegrapher_core::stream::heard_span`], as `session`'s excerpt
/// read before it, Vernon 225 on #3024): its sound is not decoded, so a
/// first file whose samples are cut short past its header still gives
/// the second file's sound from its first sample.
#[test]
fn a_stretch_from_a_file_join_skips_the_file_before_it_unread() {
    use timegrapher_core::whine::UsbWhine;
    let x = track(4.0);
    let half = at(2.0);
    let dir = scratch("span-join");
    let (files, sound) = take(&dir, &[&x[..half], &x[half..]], &[]);
    // The first file keeps its header (2 s of frames) and loses most of
    // its samples: reading it would give the wrong count.
    let first = std::fs::read(&files[0]).unwrap();
    std::fs::write(&files[0], &first[..first.len() - 2 * 10_000]).unwrap();
    let paths: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
    let span = timegrapher_core::stream::heard_span(&paths, (half, half + at(1.0)), UsbWhine::Off)
        .unwrap();
    assert_eq!(span, sound[1][..at(1.0)]);
    let _ = std::fs::remove_dir_all(dir);
}

/// A made-up watch as steady as a real one can be (#3857): the same sound
/// at every beat of `bph`, at `rate_s_per_day(t)`, each beat `scatter_s` off
/// (SD), in a stand's faint noise, and no USB lines.
fn steady_watch(
    bph: u32,
    seconds: f64,
    scatter_s: f64,
    rate_s_per_day: impl Fn(f64) -> f64,
) -> Vec<f32> {
    let mut rng = Rng::new(3857);
    let mut x: Vec<f64> = (0..at(seconds)).map(|_| 0.004 * rng.normal()).collect();
    let mut t = 0.05;
    while t < seconds - 0.05 {
        let beat = t + scatter_s * rng.normal();
        for (from, gain, hz, tau) in [
            (0.0, 0.35, 5200.0, 0.00025),
            (0.0035, 0.25, 3800.0, 0.00035),
            (0.0078, 1.0, 6100.0, 0.00045),
        ] {
            let start = beat + from;
            for (i, v) in x.iter_mut().enumerate().skip(at(start) + 1).take(at(0.004)) {
                let s = i as f64 / f64::from(FS) - start;
                let rise = 1.0 - (-s / 0.00005).exp();
                *v += gain * rise * (-s / tau).exp() * (std::f64::consts::TAU * hz * s).sin();
            }
        }
        t += timegrapher_core::synth::period(3600.0 / f64::from(bph), rate_s_per_day(t));
    }
    x.iter().map(|&v| (0.5 * v) as f32).collect()
}

/// `x` with the bus's true 3 to 10 kHz lines as a card `ppm` fast hears
/// them.
fn with_lines(mut x: Vec<f32>, ppm: f64) -> Vec<f32> {
    for k in 3..=10 {
        let w = std::f64::consts::TAU * 1000.0 * f64::from(k) * (1.0 - ppm * 1e-6);
        for (i, v) in x.iter_mut().enumerate() {
            *v += (0.001 * (w * i as f64 / f64::from(FS)).sin()) as f32;
        }
    }
    x
}

/// The rate `analyze` heads the reading of `x` with, s/d.
fn rate_of(x: &[f32]) -> f64 {
    let audio = Audio {
        samples: x.to_vec(),
        sample_rate: FS,
    };
    let s = analyze(&audio, &AnalysisConfig::default()).summary;
    s.rate_corrected_s_per_day.or(s.rate_s_per_day).unwrap()
}

/// A steady watch's own beat stands on whole kilohertz too, off by its
/// rate: +5 s/d as the lines of a card 57.9 ppm slow, and then the watch
/// read +0.0. It gives no USB clock, live at any length or saved, so no
/// clock error is carried to the position after it either (#3857).
#[test]
fn a_steady_watchs_own_beat_is_not_taken_for_usb_lines() {
    for scatter_s in [20e-6, 45e-6] {
        let turned = 125.0;
        let x = steady_watch(
            28800,
            250.0,
            scatter_s,
            |t| if t < turned { 5.0 } else { -6.0 },
        );
        let mut live = usbclock::Live::new(FS);
        let mut reads = Vec::new();
        for block in x.chunks(4800) {
            live.push(block);
            if let Some(t) = live.due() {
                live.set(usbclock::measure_at(&live.samples(t), FS, t));
                reads.push(t);
                assert_eq!(live.clock(), LiveClock::NoLines { over_s: t });
            }
        }
        assert_eq!(reads, [30.0, 60.0, 120.0, 240.0]);
        let dir = scratch(&format!("steady-{:.0}", scatter_s * 1e6));
        let (files, sound) = take(&dir, &[&x[..at(turned)]], &[]);
        assert_eq!(clock::usb_lines(&files), Ok(None));
        assert!((rate_of(&sound[0]) - 5.0).abs() < 0.05);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Nor is the beat of a watch well off its rate, whose harmonics beside a
/// line lie a little to the side of the places looked at, or of one at
/// 19,800 bph, which here has none near 120 or 240 Hz from it (#4394).
#[test]
fn a_steady_watchs_beat_off_its_rate_is_not_taken_for_usb_lines() {
    for (bph, rate) in [(19800, 34.0), (21600, 34.0), (25200, 36.0)] {
        let x = steady_watch(bph, 40.0, 10e-6, |_| rate);
        assert_eq!(usbclock::measure(&x, FS), None, "{bph} bph, {rate} s/d");
    }
}

/// With real USB lines in the sound, those are read, not the beat: the
/// watch of [`a_steady_watchs_own_beat_is_not_taken_for_usb_lines`] on a
/// card 13 ppm fast, and one that runs true on a card 19 ppm slow, whose
/// beat falls just where the lines do (Norm 263 on #3857).
#[test]
fn a_steady_watch_with_usb_lines_is_read_on_them() {
    for (card_ppm, rate) in [(13.0, 5.0), (-19.0, 0.0)] {
        // Its rate as this card hears it.
        let heard = rate + clock::rate_error_s_per_day(card_ppm);
        let x = with_lines(steady_watch(28800, 120.0, 45e-6, |_| heard), card_ppm);
        let read = usbclock::measure(&x, FS).expect("the lines");
        assert!((read.ppm - card_ppm).abs() < 0.2, "{read:?}");
        assert!((rate_of(&x) - rate).abs() < 0.05, "{}", rate_of(&x));
    }
}

/// Sound as strong at any one place beside the lines tells them from the
/// bus's; beside a few of them it doesn't (#3857).
#[test]
fn sound_beside_most_lines_and_not_a_few_takes_them_for_a_beat() {
    let clear = track(60.0);
    let beside = |hz: f64, lines: std::ops::RangeInclusive<i32>| {
        let mut x = clear.clone();
        for k in lines {
            let w = std::f64::consts::TAU * (1000.0 * f64::from(k) + hz) * (1.0 - CARD_PPM * 1e-6);
            for (i, v) in x.iter_mut().enumerate() {
                *v += (0.001 * (w * i as f64 / f64::from(FS)).sin()) as f32;
            }
        }
        usbclock::measure(&x, FS).map(|c| c.lines)
    };
    let all = usbclock::measure(&clear, FS).expect("the lines").lines;
    for hz in [-280.0, -240.0, -120.0, 120.0, 240.0, 280.0] {
        assert_eq!(beside(hz, 3..=10), None, "beside all, {hz} Hz");
        assert_eq!(beside(hz, 3..=4), Some(all), "beside two, {hz} Hz");
    }
}
