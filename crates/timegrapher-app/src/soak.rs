//! The soak log (#1862 acceptance 3, #1678): with `OTG_SOAK_LOG` set to a
//! file, the app adds one JSON line to it every [`EVERY`] while it runs,
//! for a long run with several stations on real inputs. Each line holds
//! the process's CPU time and memory ([`timegrapher_core::process_usage`]),
//! how long the window took over its frames since the last line, waiting
//! for the app included (what a user feels), and for each bench in tab
//! order: its tab's name and its station (none on a take's own tab), its
//! input, whether it listens, the sound its take
//! holds against the time it has listened (the sound recovered), and its
//! input's breaks, the sound they lost and how far behind its sound came
//! in. Nothing is shown in the window.
//!
//! The lines are written by the listening thread ([`crate::pump`]), which
//! runs whether the window draws or not; with no frames between two lines
//! (a locked screen), `frames` is 0.

use crate::app::TimegrapherApp;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// Time between two lines.
pub(crate) const EVERY: Duration = Duration::from_secs(60);

/// The window's frame times since the last line, milliseconds: filled only
/// while the log is on.
static FRAMES: Mutex<Vec<f32>> = Mutex::new(Vec::new());

/// Where the log goes, if it is on: `OTG_SOAK_LOG`.
fn log_path() -> Option<&'static PathBuf> {
    static PATH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("OTG_SOAK_LOG").map(PathBuf::from))
        .as_ref()
}

/// Note a frame of the window that took `took`, waiting for the app
/// included; nothing while the log is off.
pub(crate) fn frame(took: Duration) {
    if log_path().is_some() {
        let mut f = FRAMES.lock().unwrap_or_else(|e| e.into_inner());
        f.push(took.as_secs_f32() * 1000.0);
    }
}

/// What a live input gave since the soak log's last line.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct InputCounts {
    /// Breaks: sound dropped, a gap in its timestamps, or a glitch.
    pub(crate) breaks: u32,
    /// The sound those breaks lost, seconds, where known.
    pub(crate) lost_s: f64,
    /// The most a block of sound came in after it was heard, seconds: the
    /// backlog between the input and the take.
    pub(crate) most_behind_s: f64,
}

impl InputCounts {
    /// A block heard at `at` came in now.
    pub(crate) fn arrived(&mut self, at: SystemTime) {
        let behind = SystemTime::now()
            .duration_since(at)
            .map_or(0.0, |d| d.as_secs_f64());
        self.most_behind_s = self.most_behind_s.max(behind);
    }

    /// A break that lost `lost_s` seconds.
    pub(crate) fn broke(&mut self, lost_s: f64) {
        self.breaks += 1;
        self.lost_s += lost_s;
    }
}

/// A bench's figures for one line ([`TimegrapherApp::soak_rows`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BenchRow {
    /// Its tab's name.
    pub(crate) tab: String,
    /// The station it listens for, by its place in the list and its name:
    /// none on a take's own tab.
    pub(crate) station: Option<(usize, String)>,
    pub(crate) input: String,
    pub(crate) listening: bool,
    /// The sound its take holds, seconds.
    pub(crate) kept_s: f64,
    pub(crate) counts: InputCounts,
}

/// The log being written.
pub(crate) struct Soak {
    path: PathBuf,
    started: Instant,
    noted: Instant,
    /// Per station (by its place in the list), when this run first saw it
    /// listening and the sound its take held then: what its recovered
    /// share is measured from.
    since: Vec<(usize, Instant, f64)>,
    failed: bool,
}

impl Soak {
    /// The log, if `OTG_SOAK_LOG` asks for one.
    pub(crate) fn start() -> Option<Soak> {
        let path = log_path()?.clone();
        crate::applog::info(&format!("soak log: a line a minute to {}", path.display()));
        Some(Soak::to(path))
    }

    /// A log to `path`, starting now.
    pub(crate) fn to(path: PathBuf) -> Soak {
        let now = Instant::now();
        Soak {
            path,
            started: now,
            noted: now,
            since: Vec::new(),
            failed: false,
        }
    }

    /// Whether [`EVERY`] has passed since the last line, at `now`.
    pub(crate) fn due(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.noted) >= EVERY
    }

    /// Add a line if one is [`Self::due`] at `now`.
    pub(crate) fn tick(&mut self, app: &Mutex<TimegrapherApp>, now: Instant) {
        if !self.due(now) {
            return;
        }
        let rows = crate::pump::lock(app).soak_rows();
        let frames = std::mem::take(&mut *FRAMES.lock().unwrap_or_else(|e| e.into_inner()));
        let line = self.line(&rows, frames, now);
        self.write(&line);
    }

    /// One line: the run so far, the frames since the last line and each
    /// bench's `rows`, at `now`.
    pub(crate) fn line(
        &mut self,
        rows: &[BenchRow],
        mut frames: Vec<f32>,
        now: Instant,
    ) -> serde_json::Value {
        self.noted = now;
        let u = timegrapher_core::process_usage::usage();
        let run_s = now.duration_since(self.started).as_secs_f64();
        frames.sort_by(f32::total_cmp);
        let p95 = (!frames.is_empty()).then(|| frames[(frames.len() - 1) * 95 / 100]);
        let benches: Vec<serde_json::Value> = rows
            .iter()
            .map(|r| {
                let listened = self.listened(r, now);
                serde_json::json!({
                    "tab": r.tab,
                    "station": r.station.as_ref().map(|(_, name)| name),
                    "input": r.input,
                    "listening": r.listening,
                    "kept_s": r.kept_s,
                    "listened_s": listened.map(|(s, _)| s),
                    // The sound the take gained over the time listened.
                    "recovered": listened.and_then(|(s, k)| (s > 0.0).then_some(k / s)),
                    "breaks": r.counts.breaks,
                    "lost_s": r.counts.lost_s,
                    "most_behind_s": r.counts.most_behind_s,
                })
            })
            .collect();
        serde_json::json!({
            "t_s": run_s,
            "cpu_s": u.cpu_s,
            // Cores' worth of CPU over the run so far.
            "cpu_share": u.share(run_s),
            "rss_bytes": u.rss_bytes,
            "peak_rss_bytes": u.peak_bytes,
            "frames": frames.len(),
            "frame_ms_p95": p95,
            "frame_ms_max": frames.last(),
            "benches": benches,
        })
    }

    /// Since this run first saw `r`'s station listening: the seconds
    /// listened and the sound its take gained. A take that holds less
    /// than before (a new take) starts it again; none while not listening,
    /// nor on a take's own tab, which has no station.
    fn listened(&mut self, r: &BenchRow, now: Instant) -> Option<(f64, f64)> {
        let (station, _) = r.station.as_ref()?;
        let at = self.since.iter().position(|(s, _, _)| s == station);
        if !r.listening {
            if let Some(i) = at {
                self.since.remove(i);
            }
            return None;
        }
        let i = match at {
            Some(i) if self.since[i].2 <= r.kept_s => i,
            Some(i) => {
                self.since[i] = (*station, now, r.kept_s);
                i
            }
            None => {
                self.since.push((*station, now, r.kept_s));
                self.since.len() - 1
            }
        };
        let (_, from, kept) = &self.since[i];
        Some((now.duration_since(*from).as_secs_f64(), r.kept_s - kept))
    }

    /// Add `line` to the file; a failure is logged once.
    fn write(&mut self, line: &serde_json::Value) {
        use std::io::Write;
        let wrote = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut f| writeln!(f, "{line}"));
        if let Err(e) = wrote {
            if !std::mem::replace(&mut self.failed, true) {
                crate::applog::warn(&format!("soak log {}: {e}", self.path.display()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A row for `station`, listening or not, its take holding `kept_s`.
    fn row(listening: bool, kept_s: f64) -> BenchRow {
        BenchRow {
            tab: "Station 1".into(),
            station: Some((0, "Station 1".into())),
            input: "A Mic".into(),
            listening,
            kept_s,
            counts: InputCounts::default(),
        }
    }

    /// What a line says of its one bench's time listened and recovered.
    fn heard(soak: &mut Soak, r: BenchRow, at: Instant) -> (f64, Option<f64>) {
        let line = soak.line(&[r], Vec::new(), at);
        let b = &line["benches"][0];
        (
            b["listened_s"].as_f64().unwrap_or(-1.0),
            b["recovered"].as_f64(),
        )
    }

    /// A station's time listened runs from when the log first saw it
    /// listening: an input that stalls shows its recovered share falling
    /// (0.0 over a minute that kept nothing); a station that stops, or a
    /// new take (its take holds less), starts it again.
    #[test]
    fn time_listened_starts_again_only_when_it_should() {
        let mut soak = Soak::to(PathBuf::from("unused"));
        let t = Instant::now();
        let min = |n: u64| t + Duration::from_secs(60 * n);
        assert_eq!(heard(&mut soak, row(true, 0.0), t), (0.0, None));
        // A minute stalled: nothing more kept.
        assert_eq!(heard(&mut soak, row(true, 0.0), min(1)), (60.0, Some(0.0)));
        assert_eq!(
            heard(&mut soak, row(true, 60.0), min(2)),
            (120.0, Some(0.5))
        );
        // Stopped, then listening again: from then on.
        assert_eq!(heard(&mut soak, row(false, 60.0), min(3)), (-1.0, None));
        assert_eq!(heard(&mut soak, row(true, 60.0), min(4)), (0.0, None));
        assert_eq!(
            heard(&mut soak, row(true, 120.0), min(5)),
            (60.0, Some(1.0))
        );
        // A new take: from then on.
        assert_eq!(heard(&mut soak, row(true, 10.0), min(6)), (0.0, None));
        assert_eq!(heard(&mut soak, row(true, 70.0), min(7)), (60.0, Some(1.0)));
    }

    /// Each station's time listened is its own: two stations whose takes
    /// hold different lengths each read 10 s listened and all of it
    /// recovered over the same 10 s.
    #[test]
    fn each_station_is_timed_on_its_own() {
        let mut soak = Soak::to(PathBuf::from("unused"));
        let t = Instant::now();
        let rows = |k1: f64, k2: f64| {
            let mut two = [row(true, k1), row(true, k2)];
            two[1].tab = "Station 2".into();
            two[1].station = Some((1, "Station 2".into()));
            two
        };
        let _ = soak.line(&rows(10.0, 5.0), Vec::new(), t);
        let line = soak.line(&rows(20.0, 15.0), Vec::new(), t + Duration::from_secs(10));
        for b in 0..2 {
            let r = &line["benches"][b];
            assert_eq!(
                (r["listened_s"].as_f64(), r["recovered"].as_f64()),
                (Some(10.0), Some(1.0)),
                "{line}"
            );
        }
    }

    /// The 95th percentile of the frames: of 1 to 100 ms, 95 ms.
    #[test]
    fn the_frames_95th_percentile() {
        let mut soak = Soak::to(PathBuf::from("unused"));
        let frames: Vec<f32> = (1..=100).rev().map(|ms| ms as f32).collect();
        let line = soak.line(&[], frames, Instant::now());
        assert_eq!(line["frame_ms_p95"], 95.0);
        assert_eq!(line["frame_ms_max"], 100.0);
    }

    /// Each line is added to the end of the file, one JSON value a line.
    #[test]
    fn lines_are_added_to_the_file() {
        let dir = std::env::temp_dir().join(format!("otg-soak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut soak = Soak::to(dir.join("soak.jsonl"));
        for n in [1, 2] {
            let line = soak.line(&[], vec![n as f32], Instant::now());
            soak.write(&line);
        }
        let text = std::fs::read_to_string(dir.join("soak.jsonl")).unwrap();
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1]["frame_ms_max"], 2.0);
        assert!(!soak.failed);
    }
}
