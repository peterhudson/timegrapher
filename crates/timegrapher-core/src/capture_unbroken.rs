//! One stretch of sound with nothing lost in it, for a reading that can't
//! hold a gap: `doctor`'s few seconds (#4756).

use super::{Event, DELIVERY_GRACE};
use std::sync::mpsc::Receiver;
use std::time::{Instant, SystemTime};

/// The stretch heard.
#[derive(Default)]
pub(super) struct Unbroken {
    pub samples: Vec<f32>,
    /// When its first sample was heard; none with no sound.
    pub from: Option<SystemTime>,
    /// How many times sound was lost while listening ([`Event::Lost`],
    /// [`Event::Glitch`]).
    pub losses: usize,
}

/// Hear `want` samples at `rate` from `rx` by `deadline`. The first loss
/// starts the listening over, once: `want` more samples, so a single loss
/// still leaves a whole stretch. With more losses, the longest stretch
/// between them. An error where the input fails or stops.
pub(super) fn hear(
    rx: &Receiver<Event>,
    want: usize,
    rate: u32,
    mut deadline: Instant,
) -> Result<Unbroken, String> {
    let mut longest = Unbroken::default();
    let mut now = Unbroken::default();
    now.samples
        .try_reserve_exact(want)
        .map_err(|e| format!("could not reserve the recording buffer: {e}"))?;
    let (mut left, mut losses) = (want, 0);
    while left > 0 {
        let wait = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok(Event::Audio(b)) => {
                now.from
                    .get_or_insert_with(|| crate::recorder::first_at(&b, f64::from(rate)));
                let take = b.samples.len().min(left);
                now.samples.extend_from_slice(&b.samples[..take]);
                left -= take;
                // Lost sound puts the end off by a time not known, so from
                // then on an input has stopped once no sound comes for the
                // grace.
                if losses > 0 {
                    deadline = Instant::now() + DELIVERY_GRACE;
                }
            }
            // With no sound since the last, it is the same loss; before
            // any sound, there is nothing it breaks.
            Ok(Event::Lost(_) | Event::Glitch) if now.samples.is_empty() => {}
            Ok(Event::Lost(_) | Event::Glitch) => {
                if losses == 0 {
                    left = want;
                    deadline = Instant::now() + DELIVERY_GRACE;
                }
                losses += 1;
                if now.samples.len() > longest.samples.len() {
                    std::mem::swap(&mut now, &mut longest);
                }
                now.samples.clear();
                now.from = None;
            }
            Ok(Event::End) => break,
            Ok(Event::Error(e)) => return Err(format!("recording failed: {e}")),
            Err(_) => return Err("the input stopped delivering audio".into()),
        }
    }
    if now.samples.len() > longest.samples.len() {
        longest = now;
    }
    Ok(Unbroken { losses, ..longest })
}

#[cfg(test)]
mod tests {
    use super::super::Block;
    use super::*;
    use std::time::Duration;

    /// 10 samples of `v`, 1 s at 10 Hz, that ended `end_s` after 1970.
    fn audio(v: f32, end_s: u64) -> Event {
        Event::Audio(Block {
            samples: vec![v; 10],
            at: SystemTime::UNIX_EPOCH + Duration::from_secs(end_s),
        })
    }

    /// 3 s heard from `events`; the input then says no more.
    fn heard(events: Vec<Event>) -> Result<Unbroken, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        for e in events {
            tx.send(e).unwrap();
        }
        drop(tx);
        hear(&rx, 30, 10, Instant::now() + Duration::from_secs(60))
    }

    /// One lost moment starts the listening over and is counted, and the
    /// sound either side is never joined (#4756).
    #[test]
    fn one_lost_moment_still_leaves_a_whole_stretch() {
        for loss in [Event::Glitch, Event::Lost(4)] {
            let h = heard(vec![
                audio(0.1, 1),
                audio(0.1, 2),
                loss,
                // The same loss, told twice.
                Event::Glitch,
                audio(0.2, 13),
                audio(0.2, 14),
                audio(0.2, 15),
                audio(0.3, 16),
            ])
            .unwrap();
            assert_eq!(h.samples, [0.2; 30]);
            assert_eq!(h.losses, 1);
            // Its own start, not the listening's.
            let from = SystemTime::UNIX_EPOCH + Duration::from_secs(12);
            assert_eq!(h.from, Some(from));
        }
    }

    /// An input that keeps losing sound is not listened to for ever: the
    /// longest stretch is given with its own start, wherever it lies.
    #[test]
    fn with_more_losses_the_longest_stretch_is_given() {
        // Stretches of so many seconds, a loss between each two; the
        // listening ends 3 s after the first.
        for (stretches, longest) in [([2, 1, 1, 1], 0), ([1, 2, 1, 0], 1), ([1, 1, 2, 0], 2)] {
            let (mut events, mut from) = (Vec::new(), 0);
            for (i, &secs) in stretches.iter().enumerate() {
                if i > 0 {
                    events.push(Event::Glitch);
                }
                // Each starts at its own hundred.
                for s in 1..=secs {
                    events.push(audio(i as f32, 100 * (i as u64 + 1) + s));
                }
                if i == longest {
                    from = 100 * (i as u64 + 1);
                }
            }
            let h = heard(events).unwrap();
            assert_eq!(h.samples, [longest as f32; 20], "{stretches:?}");
            let from = SystemTime::UNIX_EPOCH + Duration::from_secs(from);
            assert_eq!(h.from, Some(from), "{stretches:?}");
            let losses = if longest == 0 { 3 } else { 2 };
            assert_eq!(h.losses, losses, "{stretches:?}");
        }
    }

    /// With nothing lost it is the sound asked for; a glitch before any
    /// sound breaks nothing.
    #[test]
    fn with_no_loss_it_is_the_sound_asked_for() {
        let h = heard(vec![
            Event::Glitch,
            audio(0.1, 1),
            audio(0.1, 2),
            audio(0.1, 3),
            audio(0.2, 4),
        ])
        .unwrap();
        assert_eq!((h.samples, h.losses), (vec![0.1; 30], 0));
    }

    /// An input that fails or stops still says so, after a loss too.
    #[test]
    fn an_input_that_fails_or_stops_is_an_error() {
        let lost = || vec![audio(0.1, 1), Event::Glitch, audio(0.1, 2)];
        let said = |events| heard(events).err().unwrap();
        assert_eq!(said(lost()), "the input stopped delivering audio");
        let mut failed = lost();
        failed.push(Event::Error("gone".into()));
        assert_eq!(said(failed), "recording failed: gone");
    }

    /// `at_once`, then `events` each `gap_ms` after the last, heard for 2.5 s
    /// of sound with no time left for it to come in.
    fn heard_as_sent(
        at_once: [Event; 2],
        gap_ms: u64,
        events: Vec<Event>,
    ) -> Result<Unbroken, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        for e in at_once {
            tx.send(e).unwrap();
        }
        std::thread::spawn(move || {
            for e in events {
                std::thread::sleep(Duration::from_millis(gap_ms));
                if tx.send(e).is_err() {
                    return;
                }
            }
        });
        hear(&rx, 25, 10, Instant::now())
    }

    /// The sound after a loss comes past the time the listening was given,
    /// for longer than the grace, and is waited for; no more of it is taken
    /// than was asked for.
    #[test]
    fn the_sound_after_a_loss_is_waited_for() {
        let sound = (3..6).map(|s| audio(0.2, s)).collect();
        let h = heard_as_sent([audio(0.1, 1), Event::Glitch], 800, sound).unwrap();
        assert_eq!((h.samples, h.losses), (vec![0.2; 25], 1));
    }

    /// An input that only loses sound from then on has stopped, however
    /// often it says so.
    #[test]
    fn an_input_that_only_loses_sound_has_stopped() {
        let losses = (0..100).map(|_| Event::Glitch).collect();
        let began = Instant::now();
        let said = heard_as_sent([audio(0.1, 1), Event::Glitch], 50, losses).err();
        assert_eq!(said.as_deref(), Some("the input stopped delivering audio"));
        assert!(began.elapsed() < Duration::from_secs(4));
    }
}
