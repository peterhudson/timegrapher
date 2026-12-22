//! A take's sound sent as a microphone sends it, for running a live
//! session as long as the take without waiting for it (#3399): the parts
//! go through a queue as [`super::Event::Audio`] blocks of
//! [`super::LIVE_READ_S`] as fast as they are taken up to each mark, then
//! at real time, so a window is measured hours into a take as
//! a person there feels it.

use super::*;
use std::sync::atomic::AtomicU64;

/// Where a [`take_as_microphone`] has come to.
#[derive(Debug, Clone, Default)]
pub struct AsMic {
    /// Marks reached: from each on, the sound comes at real time until
    /// [`AsMic::go_on`].
    reached: Arc<AtomicU64>,
    /// Marks gone on from.
    left: Arc<AtomicU64>,
}

impl AsMic {
    /// How many marks the sound sent has reached.
    pub fn reached(&self) -> usize {
        self.reached.load(Ordering::Relaxed) as usize
    }

    /// Go on from the mark reached, as fast as the sound is taken again.
    /// Several inputs held at a mark until all are there stay in step.
    pub fn go_on(&self) {
        self.left
            .store(self.reached.load(Ordering::Relaxed), Ordering::Relaxed);
    }
}

/// The sound of `paths`, one take's parts in order, as a live microphone
/// `id` sends it: as fast as it is taken up to each of `marks_s` seconds
/// (in order), then at real time until [`AsMic::go_on`]. The queue makes
/// it wait, so none is lost. Its blocks' times run on with the sound, and
/// end near now, so core's gap rule finds no break in it.
pub fn take_as_microphone(
    paths: &[PathBuf],
    id: &str,
    marks_s: &[f64],
) -> Result<(Capture, AsMic), String> {
    let first = paths.first().ok_or("No recordings to replay")?;
    let info = audio::info(first).map_err(|e| e.to_string())?;
    let fs = info.sample_rate;
    let frames = live_read_frames(fs, None) as usize;
    let (tx, rx) = sync_channel(queue_blocks(frames as u32, fs));
    let stop = Arc::new(AtomicBool::new(false));
    let at = AsMic::default();
    let (paths, marks, stop2, at2) = (paths.to_vec(), marks_s.to_vec(), stop.clone(), at.clone());
    let last = marks.last().copied().unwrap_or(0.0);
    let from = SystemTime::now() - Duration::from_secs_f64(last.max(0.0));
    std::thread::spawn(move || {
        let mut sent = 0u64;
        // The mark under way, and when its stretch at real time began.
        let mut mark = 0;
        let mut since: Option<Instant> = None;
        for p in &paths {
            let r = audio::stream_while(p, frames, |b| {
                let s = sent as f64 / fs as f64;
                if since.is_none() && marks.get(mark).is_some_and(|m| s >= *m) {
                    since = Some(Instant::now());
                    at2.reached.fetch_add(1, Ordering::Relaxed);
                }
                sent += b.len() as u64;
                if let Some(t) = since {
                    let due = s + b.len() as f64 / fs as f64 - marks[mark];
                    if let Some(w) = Duration::from_secs_f64(due).checked_sub(t.elapsed()) {
                        std::thread::sleep(w);
                    }
                    if at2.left.load(Ordering::Relaxed) as usize > mark {
                        since = None;
                        mark += 1;
                    }
                }
                let block = Block {
                    samples: b.to_vec(),
                    at: from + Duration::from_secs_f64(sent as f64 / fs as f64),
                };
                !stop2.load(Ordering::Relaxed) && tx.send(Event::Audio(block)).is_ok()
            });
            if let Err(e) = r {
                let _ = tx.send(Event::Error(format!("{}: {e}", p.display())));
                return;
            }
        }
        let _ = tx.send(Event::End);
    });
    let capture = Capture {
        rx,
        sample_rate: fs,
        bits: (info.bytes_per_frame.max(2) * 8).min(24) as u16,
        label: id.to_string(),
        device_id: Some(id.to_string()),
        is_file: false,
        stop,
        speed: Arc::new(AtomicU32::new(1.0f32.to_bits())),
        tap: Tap::new(fs),
        #[cfg(feature = "capture")]
        _stream: None,
    };
    Ok((capture, at))
}
