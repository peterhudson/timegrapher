//! Several stations recording at once, headless, for as long as asked
//! (#1862 acceptance 3, #1678): what it costs and whether each keeps up.
//!
//! Each station has an input of its own: a thread that sends a synthetic
//! watch's sound in real time through a live input's queue
//! ([`LiveQueue`], which drops sound when the queue is full, as a sound
//! card's callback does). One thread takes from every station in turns
//! (one [`Station::drain`] each, at most a [`Budget::default`]) as the
//! app's window does once a frame and, when asked, reads each station's
//! sound live on that same thread as a bench does. Every few seconds it
//! notes the process's CPU time and memory, how far behind each station
//! is, the sound the inputs dropped and the bytes the takes hold on disk.
//!
//! By default it runs [`STATIONS`] stations for [`RUN_S`], short enough
//! for CI. Longer runs set these, and the report goes to standard error as
//! one JSON line per note (and to a file if asked):
//!
//! - `OTG_SOAK_STATIONS`: how many stations
//! - `OTG_SOAK_S`: seconds to run
//! - `OTG_SOAK_RATE`: each input's frames a second
//! - `OTG_SOAK_READ`: `1` to read each station's sound live as well
//!   (off by default: an unoptimised build, as CI's, reads four stations
//!   at about one core and falls seconds behind; run it with `--release`)
//! - `OTG_SOAK_EVERY_S`: seconds between notes
//! - `OTG_SOAK_DIR`: the folder the takes are made in, kept after the run
//!   (a temporary folder, removed, by default)
//! - `OTG_SOAK_REPORT`: a file the JSON lines are also written to
//!
//! For example, eight stations read live for an hour:
//! `OTG_SOAK_STATIONS=8 OTG_SOAK_S=3600 OTG_SOAK_READ=1 cargo test --release -p timegrapher-core --test station_soak -- --nocapture`
//!
//! The run fails if a station's input dropped sound or glitched, if a
//! station fell more than [`MOST_BEHIND_S`] behind, if a take holds less
//! sound than its input sent, or if the bytes on disk are not the sound
//! kept. CPU time and memory are noted, never judged: the limits a release
//! claims come from these numbers on real machines.
//!
//! CPU time and peak memory are read on Unix (`getrusage`), memory in use
//! on Linux only (`/proc/self/statm`); elsewhere they are left out.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use timegrapher_core::capture::{live_read_frames, queue_blocks, Block, Event, LiveQueue};
use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
use timegrapher_core::recorder::{SessionInfo, STORED_BITS};
use timegrapher_core::station::{Budget, Drained, Heard, Input, Load, Station};
use timegrapher_core::synth::{generate, SynthConfig};

/// Stations in the default run.
const STATIONS: usize = 4;
/// Seconds of the default run.
const RUN_S: f64 = 20.0;
/// Each input's frames a second in the default run.
const RATE: u32 = 48_000;
/// Seconds between notes in the default run.
const EVERY_S: f64 = 5.0;
/// How often the taking thread takes a turn at every station: about once
/// a frame of a window drawn 50 times a second.
const ROUND: Duration = Duration::from_millis(20);
/// The most any station may fall behind: ten rounds' sound waiting to be
/// taken. The queue itself holds two minutes before it drops any.
const MOST_BEHIND_S: f64 = 2.0;
/// Seconds of the synthetic watch's sound, played over and over: a whole
/// number of beats at 28,800 a hour, so the loop has no seam.
const LOOP_S: f64 = 10.0;
/// The bytes a take's files may hold beyond its sound: headers, the clock
/// log, `session.json`, and sound a writer still holds unflushed.
const FILE_SLACK_BYTES: u64 = 256 * 1024;

/// The run asked for.
struct Plan {
    stations: usize,
    run_s: f64,
    rate: u32,
    read: bool,
    every_s: f64,
    dir: Option<PathBuf>,
    report: Option<PathBuf>,
}

impl Plan {
    fn from_env() -> Plan {
        fn var<T: std::str::FromStr>(name: &str) -> Option<T> {
            let v = std::env::var(name).ok()?;
            Some(
                v.parse()
                    .unwrap_or_else(|_| panic!("{name}={v} isn't a number")),
            )
        }
        let run_s = var("OTG_SOAK_S").unwrap_or(RUN_S);
        Plan {
            stations: var("OTG_SOAK_STATIONS").unwrap_or(STATIONS),
            run_s,
            rate: var("OTG_SOAK_RATE").unwrap_or(RATE),
            read: var::<u8>("OTG_SOAK_READ").is_some_and(|r| r != 0),
            every_s: var("OTG_SOAK_EVERY_S").unwrap_or(EVERY_S.min(run_s)),
            dir: std::env::var_os("OTG_SOAK_DIR").map(PathBuf::from),
            report: std::env::var_os("OTG_SOAK_REPORT").map(PathBuf::from),
        }
    }
}

/// One input: a thread sending `sound`, looped, in reads of
/// [`live_read_frames`] at real time through a live input's queue, until
/// `stop`. Returns the frames it sent.
fn input(
    sound: Arc<Vec<f32>>,
    rate: u32,
    stop: Arc<AtomicBool>,
) -> (Receiver<Event>, std::thread::JoinHandle<u64>) {
    let frames = live_read_frames(rate, None) as usize;
    let (tx, rx) = sync_channel(queue_blocks(frames as u32, rate));
    let feed = std::thread::spawn(move || {
        let mut queue = LiveQueue::new(tx, rate);
        let start = Instant::now();
        let mut sent = 0u64;
        let mut at = 0;
        while !stop.load(Ordering::Relaxed) {
            let due = start + Duration::from_secs_f64((sent + frames as u64) as f64 / rate as f64);
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
            let mut samples = Vec::with_capacity(frames);
            while samples.len() < frames {
                let n = (frames - samples.len()).min(sound.len() - at);
                samples.extend_from_slice(&sound[at..at + n]);
                at = (at + n) % sound.len();
            }
            queue.send(Block {
                samples,
                at: SystemTime::now(),
            });
            sent += frames as u64;
        }
        sent
    });
    (rx, feed)
}

/// The process's CPU seconds (user and system) and its peak memory in
/// bytes, where the system says.
#[cfg(unix)]
fn usage() -> (Option<f64>, Option<u64>) {
    // SAFETY: getrusage only writes the struct it is given.
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) } != 0 {
        return (None, None);
    }
    let secs = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    // Kilobytes on Linux, bytes on macOS.
    let unit = if cfg!(target_os = "macos") { 1 } else { 1024 };
    (
        Some(secs(u.ru_utime) + secs(u.ru_stime)),
        Some(u.ru_maxrss as u64 * unit),
    )
}

#[cfg(not(unix))]
fn usage() -> (Option<f64>, Option<u64>) {
    (None, None)
}

/// The process's memory in use, bytes: Linux only.
fn rss() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    #[cfg(unix)]
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
    #[cfg(not(unix))]
    let page = 4096;
    Some(pages * page)
}

/// The bytes the files in `dir` hold. Each file's own size, read from
/// the file: on Windows a folder's listing can give an older size for a
/// file still being written, until it is closed (Vernon 233 on #3035).
fn bytes_in(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter_map(|e| std::fs::metadata(e.path()).ok())
                .filter(|m| m.is_file())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

/// One station under the soak: its take, its input and its reading.
struct Bench {
    station: Station,
    rx: Receiver<Event>,
    feed: Option<std::thread::JoinHandle<u64>>,
    live: Option<LiveAnalyzer>,
    dir: PathBuf,
}

impl Bench {
    /// One turn at this station: at most a [`Budget::default`] taken.
    fn turn(&mut self) -> Drained {
        self.station
            .drain(&self.rx, Budget::default())
            .unwrap_or_else(|e| panic!("{}: {e}", self.dir.display()))
    }
}

/// One note: the whole run's figures so far, as a JSON line.
fn note(t0: Instant, benches: &[Bench], rate: u32) -> serde_json::Value {
    let (cpu_s, peak) = usage();
    let loads: Vec<Load> = benches.iter().map(|b| b.station.load()).collect();
    let most = |f: fn(&Load) -> f64| loads.iter().map(f).fold(0.0, f64::max);
    serde_json::json!({
        "t_s": t0.elapsed().as_secs_f64(),
        "stations": benches.len(),
        "rate": rate,
        "cpu_s": cpu_s,
        // Cores' worth of CPU over the run so far.
        "cpu_share": cpu_s.map(|c| c / t0.elapsed().as_secs_f64()),
        "rss_bytes": rss(),
        "peak_rss_bytes": peak,
        "recorded_s": benches.iter().map(|b| b.station.recorded_s()).fold(f64::INFINITY, f64::min),
        "behind_s": most(|l| l.behind_s),
        "most_behind_s": most(|l| l.most_behind_s),
        "dropped_frames": loads.iter().map(|l| l.dropped_frames).sum::<u64>(),
        "glitches": loads.iter().map(|l| l.glitches).sum::<u64>(),
        "turns_cut": loads.iter().map(|l| l.turns_cut).sum::<u64>(),
        "disk_bytes": benches.iter().map(|b| bytes_in(&b.dir)).sum::<u64>(),
        "beats": benches.iter().filter_map(|b| b.live.as_ref()).map(|l| l.beats().len()).sum::<usize>(),
    })
}

fn say(line: &serde_json::Value, report: &mut Option<std::fs::File>) {
    use std::io::Write;
    eprintln!("soak: {line}");
    if let Some(f) = report.as_mut() {
        writeln!(f, "{line}").expect("the report file can be written");
    }
}

/// Station `k`: its take started under `parent`, its input sending
/// `sound` until `stop`, and its live reading if the plan asks.
fn bench(
    k: usize,
    plan: &Plan,
    parent: &Path,
    synth: &SynthConfig,
    sound: &Arc<Vec<f32>>,
    stop: &Arc<AtomicBool>,
) -> Bench {
    let label = format!("soak input {k}");
    let mut station = Station::new(Input {
        label: label.clone(),
        device_id: Some(format!("soak-{k}")),
        twin: false,
        sample_rate: plan.rate,
        bits: STORED_BITS,
        is_file: false,
    });
    let info = SessionInfo {
        watch: format!("Soak {k}"),
        position: "DU".into(),
        lift_deg: synth.lift_deg,
        bph: Some(synth.bph),
        device: String::new(),
        sample_rate: 0,
        bits: 0,
        software: "station soak".into(),
        calibre: String::new(),
        escapement: None,
    };
    let dir = station.start(parent, info, None).unwrap().to_path_buf();
    let (rx, feed) = input(sound.clone(), plan.rate, stop.clone());
    let live = plan
        .read
        .then(|| LiveAnalyzer::new(plan.rate, LiveConfig::default()));
    Bench {
        station,
        rx,
        feed: Some(feed),
        live,
        dir,
    }
}

/// Each station kept every frame its input sent, dropped none, never
/// fell [`MOST_BEHIND_S`] behind, and its files hold its sound.
fn check(benches: &[Bench], sent: &[u64], rate: u32) {
    let frame_bytes = u64::from(STORED_BITS / 8);
    for (b, sent) in benches.iter().zip(sent) {
        let load = b.station.load();
        let name = b.dir.display();
        assert_eq!(load.dropped_frames, 0, "{name}: {load:?}");
        assert_eq!(load.glitches, 0, "{name}: {load:?}");
        assert!(
            load.most_behind_s < MOST_BEHIND_S,
            "{name} fell {:.2} s behind: {load:?}",
            load.most_behind_s
        );
        let kept = (b.station.recorded_s() * rate as f64).round() as u64;
        assert_eq!(kept, *sent, "{name}: every frame sent is kept");
        let sound = kept * frame_bytes;
        let disk = bytes_in(&b.dir);
        assert!(
            (sound.saturating_sub(FILE_SLACK_BYTES)..=sound + FILE_SLACK_BYTES).contains(&disk),
            "{name}: {disk} bytes on disk for {sound} bytes of sound"
        );
    }
}

#[test]
fn several_stations_keep_up_with_their_inputs() {
    let plan = Plan::from_env();
    let temp = plan.dir.is_none();
    let parent = plan.dir.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("otg-station-soak-{}", std::process::id()))
    });
    std::fs::create_dir_all(&parent).unwrap();
    let mut report = plan
        .report
        .as_ref()
        .map(|p| std::fs::File::create_new(p).expect("a new report file"));
    let synth = SynthConfig {
        sample_rate: plan.rate,
        duration_s: LOOP_S,
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let sound = Arc::new(generate(&synth, |_| 280.0, |_| 0.0).samples);
    let stop = Arc::new(AtomicBool::new(false));
    let mut benches: Vec<Bench> = (0..plan.stations)
        .map(|k| bench(k, &plan, &parent, &synth, &sound, &stop))
        .collect();

    let t0 = Instant::now();
    let mut next_note = plan.every_s;
    let mut first: Option<serde_json::Value> = None;
    while t0.elapsed().as_secs_f64() < plan.run_s {
        let round = Instant::now();
        for b in benches.iter_mut() {
            let d = b.turn();
            assert!(
                !d.gone && !d.ended && d.failed.is_none(),
                "{}: the input went: {:?}",
                b.dir.display(),
                d.failed
            );
            let Some(live) = b.live.as_mut() else {
                continue;
            };
            for h in d.heard {
                match h {
                    Heard::Sound(s) => {
                        live.push_without_waiting(&s.samples);
                    }
                    Heard::Break(lost) => live.skip(lost.lost_s()),
                }
            }
        }
        if t0.elapsed().as_secs_f64() >= next_note {
            let line = note(t0, &benches, plan.rate);
            say(&line, &mut report);
            first.get_or_insert(line);
            next_note += plan.every_s;
        }
        if let Some(wait) = ROUND.checked_sub(round.elapsed()) {
            std::thread::sleep(wait);
        }
    }

    // The inputs stop; what they sent is taken, then each take is kept.
    stop.store(true, Ordering::Relaxed);
    let sent: Vec<u64> = benches
        .iter_mut()
        .map(|b| b.feed.take().unwrap().join().unwrap())
        .collect();
    // A turn at every station each round, until every input has gone.
    while benches
        .iter_mut()
        .map(Bench::turn)
        .filter(|d| !d.gone)
        .count()
        > 0
    {}
    let last = note(t0, &benches, plan.rate);
    say(&last, &mut report);

    check(&benches, &sent, plan.rate);

    // Each take kept as FLAC, as a stop keeps it.
    let keep = Instant::now();
    let mut kept_bytes = 0;
    for b in benches.iter_mut() {
        let dir = b.station.stop().unwrap();
        kept_bytes += bytes_in(&dir);
    }
    say(
        &serde_json::json!({
            "kept_s": keep.elapsed().as_secs_f64(),
            "kept_bytes": kept_bytes,
            "first": first,
        }),
        &mut report,
    );
    if temp {
        let _ = std::fs::remove_dir_all(&parent);
    }
}
