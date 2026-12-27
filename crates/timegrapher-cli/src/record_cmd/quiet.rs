//! A silent microphone under `record`: opened again, and its take goes on
//! (#4541).

use std::time::Instant;
use timegrapher_core::capture::{self, Capture};
use timegrapher_core::library::fixed_text;
use timegrapher_core::power_reserve;

/// Why a recording ends when its input sends no sound.
pub(super) const NO_AUDIO: &str = "the input stopped delivering audio";

/// An input that sends nothing for as long as one is given to start
/// ([`capture::START_WAIT_S`]), though it reports no error. Once it has
/// sent sound it is opened again, as the app does (#4530, #4541): at once,
/// then every [`capture::OPEN_AGAIN_EVERY_S`], and the take goes on. It
/// has failed once [`power_reserve::STOP_AFTER_S`] pass with no sound, or
/// at once if it never sent any.
pub(super) struct Quiet {
    /// When the last sound came, or listening began.
    since: Instant,
    /// It has sent sound.
    sent: bool,
    /// When it was last opened again in this silence.
    opened: Option<Instant>,
    /// Why it last didn't open again, said once.
    why: Option<String>,
}

impl Quiet {
    pub(super) fn new() -> Quiet {
        Quiet {
            since: Instant::now(),
            sent: false,
            opened: None,
            why: None,
        }
    }

    /// Sound came.
    pub(super) fn heard(&mut self) {
        *self = Quiet {
            sent: true,
            ..Quiet::new()
        };
    }

    /// No sound is waiting: open `cap`'s input again when that is due. An
    /// error once the input has failed, never before it has been opened
    /// again and given time to send: a computer waking from a long sleep
    /// may count it all as silence.
    pub(super) fn wait(&mut self, cap: &Capture, now: Instant) -> Result<(), String> {
        let quiet_s = now.saturating_duration_since(self.since).as_secs_f64();
        let stream = cap.stream.as_ref().filter(|_| self.sent);
        if quiet_s < capture::START_WAIT_S {
            return Ok(());
        }
        let Some(stream) = stream else {
            return Err(NO_AUDIO.into());
        };
        match self.opened {
            Some(at) if (now - at).as_secs_f64() < capture::OPEN_AGAIN_EVERY_S => return Ok(()),
            Some(_) if quiet_s >= power_reserve::STOP_AFTER_S => return Err(NO_AUDIO.into()),
            Some(_) => {}
            None => eprintln!(
                "  no sound is arriving from this input: opening it again. The recording carries \
                 on, and ends if none comes for {} min",
                fixed_text(power_reserve::STOP_AFTER_S / 60.0, 0)
            ),
        }
        let why = stream.open_again().err();
        if let Some(e) = why.as_ref().filter(|_| why != self.why) {
            eprintln!("  no sound is arriving, and the input didn't open again: {e}");
        }
        self.why = why;
        self.opened = Some(now);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    /// A microphone of `tx`'s sound, whose stream `open` opens: on each
    /// opening, how many there were before.
    fn mic(
        base: &Path,
        mut open: impl FnMut(u32, &std::sync::mpsc::SyncSender<Event>) -> Result<(), String>
            + Send
            + 'static,
    ) -> Capture {
        let _ = fs::remove_dir_all(base);
        fs::create_dir_all(base).unwrap();
        let wav = base.join("mic.wav");
        let sound = audio::Audio {
            samples: vec![0.0; 480],
            sample_rate: 48_000,
        };
        audio::write_wav(&wav, &sound).unwrap();
        let mut cap = capture::replay_file(&wav).unwrap();
        let (tx, rx) = std::sync::mpsc::sync_channel(capture::QUEUE_BLOCKS);
        cap.rx = rx;
        cap.is_file = false;
        let mut n = 0;
        let stream = capture::Stream::start(move || {
            n += 1;
            open(n - 1, &tx).map(|()| Box::new(()) as capture::OpenStream)
        });
        cap.stream = Some(stream.unwrap());
        cap
    }

    /// `record` listening to a microphone that falls silent opens it again
    /// and goes on with the same take, the time lost its one break. A stop
    /// file ends it at once while it is silent (#4541).
    #[test]
    fn a_silent_input_is_opened_again_and_its_take_goes_on() {
        let base = std::env::temp_dir().join(format!("otg-record-quiet-{}", std::process::id()));
        let stop = base.join("stop");
        let asks = stop.clone();
        // 1 s of sound; 14 s lost, then 9 s; then a refusal, and Stop.
        let cap = mic(&base, move |n, tx| {
            let (from_ms, blocks) = match n {
                0 => (0, 50),
                1 => (15_000, 450),
                _ => {
                    fs::write(&asks, "").unwrap();
                    return Err("busy".into());
                }
            };
            for k in 1..=blocks {
                let at =
                    SystemTime::UNIX_EPOCH + Duration::from_millis(1_000_000 + from_ms + 20 * k);
                let samples = vec![0.0; 960];
                tx.send(Event::Audio(Block { samples, at })).unwrap();
            }
            Ok(())
        });
        let mut o = crate::record_cmd::tests::options(base.clone());
        o.seconds = 60.0;
        o.stop_file = Some(stop);
        let about = SessionInfo {
            watch: String::new(),
            position: "DU".into(),
            lift_deg: 52.0,
            bph: None,
            device: String::new(),
            sample_rate: 0,
            bits: 0,
            software: String::new(),
            calibre: String::new(),
            escapement: None,
        };
        let set = settings(&o).unwrap();
        let pos = Position::parse("DU").unwrap();
        let began = Instant::now();
        let got = listen(&o, pos, &set, about, (&cap, false));
        let took = began.elapsed().as_secs_f64();
        let (mut station, _, _, _, stopped) = got.unwrap();
        assert!(stopped);
        // Two silences of 5 s, and no wait for the next opening.
        assert!(took < 15.0, "{took}");
        assert_eq!(station.recorded_s(), 10.0);
        let dir = station.stop().unwrap();
        let session = fs::read_to_string(dir.join("session.json")).unwrap();
        let session: serde_json::Value = serde_json::from_str(&session).unwrap();
        let breaks = session["breaks"].as_array().unwrap();
        assert_eq!(breaks.len(), 1, "{breaks:?}");
        let of = |key: &str| breaks[0][key].as_f64().unwrap();
        assert!((of("gap_s") - 14.0).abs() < 0.05, "{breaks:?}");
        assert!((of("audio_s") - 1.0).abs() < 0.05, "{breaks:?}");
        drop(cap);
        let _ = fs::remove_dir_all(&base);
    }

    /// A silent input is opened again at once, then every 10 s, refused or
    /// not, and has failed once 10 min pass, though never before it was
    /// opened again; one that never sent any sound fails at once (#4541).
    #[test]
    fn a_silent_input_is_tried_every_ten_seconds_for_ten_minutes() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let base = std::env::temp_dir().join(format!("otg-record-tries-{}", std::process::id()));
        let opens = std::sync::Arc::new(AtomicU32::new(0));
        let count = opens.clone();
        let cap = mic(&base, move |n, _| {
            count.store(n, Ordering::SeqCst);
            match n {
                2 => Err("busy".into()),
                _ => Ok(()),
            }
        });
        let failed = || Err(NO_AUDIO.to_string());
        // What a wait `s` seconds into `q`'s silence says, and the openings
        // so far.
        let at = |q: &mut Quiet, s: f64| {
            let now = q.since + Duration::from_secs_f64(s);
            (q.wait(&cap, now), opens.load(Ordering::SeqCst))
        };
        let mut q = Quiet::new();
        assert_eq!(at(&mut q, 4.9), (Ok(()), 0));
        assert_eq!(at(&mut q, 5.0), (failed(), 0), "never sent any sound");
        q.heard();
        assert_eq!(at(&mut q, 4.9), (Ok(()), 0));
        // At 5 s, then every 10 s to 595 s; the second is refused.
        for n in 0..60 {
            let due = 5.0 + 10.0 * f64::from(n);
            assert_eq!(at(&mut q, due), (Ok(()), n + 1));
            assert_eq!(at(&mut q, due + 9.9), (Ok(()), n + 1));
        }
        assert_eq!(at(&mut q, 605.0), (failed(), 60));
        // Sound, then a sleep counted as silence: opened again first.
        q.heard();
        assert_eq!(at(&mut q, 30_000.0), (Ok(()), 61));
        assert_eq!(at(&mut q, 30_009.9), (Ok(()), 61));
        assert_eq!(at(&mut q, 30_010.0), (failed(), 61));
        drop(cap);
        let _ = fs::remove_dir_all(&base);
    }
}
