//! The sound heard so far read whole at another beat rate, put in the
//! place of what listening read (#3692). A rate set once stopped starts
//! the reading again, and no more sound comes to read: the beats, figures
//! and cuts are then those of the recording read again. They are for the
//! stop alone: listening on starts the reading again, as a rate change
//! does, since no lock of this engine's heard them (Norm on #3764).

use super::*;

impl LiveAnalyzer {
    /// What `read`, the engine of this one's own recording read whole
    /// ([`Self::from_log`]), holds, put in place of what this one read.
    /// Listening has stopped; [`Self::skip`], as it goes on, lets it go.
    /// `at` is where a second of the recording is on this one's clock,
    /// which runs on through a pause.
    pub fn put_read(&mut self, read: &LiveAnalyzer, at: impl Fn(f64) -> f64) {
        self.start_again();
        self.newest = Default::default();
        self.bph = read.bph;
        self.logged_bph = read.logged_bph;
        self.log_read_on_auto = read.log_read_on_auto;
        self.guessed_bph = read.guessed_bph;
        self.guessed_heard = read.guessed_heard;
        self.log_off_standard = read.log_off_standard;
        self.log_template_kept = read.log_template_kept;
        self.beats = (read.beats.iter())
            .map(|b| Beat {
                time: at(b.time),
                ..*b
            })
            .collect();
        // By its end: one that starts just after a pause starts there, not
        // where the pause began.
        self.amp = read.amp.clone();
        for w in &mut self.amp {
            let length_s = w.end_s - w.start_s;
            w.end_s = at(w.end_s);
            w.start_s = w.end_s - length_s;
        }
        let moved = |times: &[f64]| times.iter().map(|&t| at(t)).collect();
        self.clipped = moved(&read.clipped);
        self.intrinsic_breaks = moved(&read.intrinsic_breaks);
        self.by_count = moved(&read.by_count);
        self.breaks = moved(&read.breaks);
        self.log_other_rates = (read.log_other_rates.iter())
            .map(|o| crate::other_rate::OtherRate {
                from_s: at(o.from_s),
                to_s: at(o.to_s),
                ..*o
            })
            .collect();
        for (t, even, w) in read.sample.items() {
            self.sample.push(at(*t), *even, w.clone());
        }
        self.beats_put = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::{analyze_samples, StreamConfig};
    use crate::synth::{generate, SynthConfig};

    const FS: u32 = 48_000;

    fn watch(bph: u32, rate: f64, seconds: f64) -> Vec<f32> {
        let cfg = SynthConfig {
            sample_rate: FS,
            bph,
            rate_s_per_day: rate,
            beat_error_ms: 1.0,
            duration_s: seconds,
            ..Default::default()
        };
        generate(&cfg, |_| 270.0, |_| 0.0).samples
    }

    fn hear(live: &mut LiveAnalyzer, sound: &[f32]) {
        for c in sound.chunks(4800) {
            live.push(c);
        }
    }

    /// Stopped after a watch at 21,600, a pause in it, listened to at
    /// 28,800: read again at 21,600 it reads on its own clock what the
    /// recording reads, the pause left out.
    #[test]
    fn a_stopped_listen_takes_its_sound_read_at_another_rate() {
        let sound = watch(21_600, 5.0, 60.0);
        let at = |s: usize| s * FS as usize;
        let mut cfg = LiveConfig::default();
        cfg.analysis.bph = Some(28_800);
        let mut live = LiveAnalyzer::new(FS, cfg.clone());
        hear(&mut live, &sound[..at(20)]);
        live.skip(100.0);
        hear(&mut live, &sound[at(20)..at(40)]);
        live.settle();
        live.set_bph(Some(21_600));
        assert!(live.beats().is_empty());

        cfg.analysis.bph = Some(21_600);
        let c = StreamConfig {
            analysis: cfg.analysis.clone(),
            ..Default::default()
        };
        let log = analyze_samples(&sound[..at(40)], FS, &c);
        let mut read = LiveAnalyzer::from_log(log, cfg);
        read.set_breaks(vec![20.0]);
        live.put_read(&read, |t| if t > 20.0 { t + 100.0 } else { t });

        assert_eq!(live.bph(), Some(21_600));
        assert_eq!(live.beats().len(), read.beats().len());
        for (end, on_clock) in [(19.0, 19.0), (39.0, 139.0)] {
            let (r, l) = (read.reading_at(end, 15.0), live.reading_at(on_clock, 15.0));
            let of = |r: &LiveReading| (r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms);
            let ((ra, aa, ba), (rb, ab, bb)) = (of(&r), of(&l));
            assert!((ra.unwrap() - rb.unwrap()).abs() < 0.01, "{r:?}\n{l:?}");
            assert!((aa.unwrap() - ab.unwrap()).abs() < 0.01, "{r:?}\n{l:?}");
            assert!((ba.unwrap() - bb.unwrap()).abs() < 0.001);
        }
        // Nothing reads across the pause.
        assert!(live.breaks().iter().any(|&b| (20.0..=120.0).contains(&b)));
    }

    /// All a read holds is put in, in its time on this clock: what an
    /// opened take's readings rest on besides its beats, read on Auto with
    /// the rate heard or only guessed (Vernon on #3764).
    #[test]
    fn a_read_is_put_in_whole() {
        let sound = watch(21_600, 5.0, 40.0);
        let mut log = analyze_samples(&sound, FS, &StreamConfig::default());
        log.clipped_beats = vec![10.0, 30.0];
        log.jumps = vec![20.0, 25.0];
        log.by_count = vec![15.0, 25.0];
        log.lock_template_kept = true;
        // One that starts where the pause does.
        let after = (log.amplitude_windows.iter_mut()).find(|w| w.start_s >= 20.0);
        after.expect("a window past 20 s").start_s = 20.0;
        let at = |t: f64| if t > 20.0 { t + 100.0 } else { t };
        for guessed in [false, true] {
            log.rate_guessed = guessed;
            let mut read = LiveAnalyzer::from_log(log.clone(), LiveConfig::default());
            read.log_off_standard = true;
            read.log_other_rates = vec![crate::other_rate::OtherRate {
                from_s: 5.0,
                to_s: 30.0,
                bph: 28_800,
            }];
            let mut live = LiveAnalyzer::new(FS, LiveConfig::default());
            live.push(&vec![0.0; 10 * FS as usize]);
            assert_eq!(live.reading(10.0).bph, None);
            live.put_read(&read, at);

            // At 10 s, one beat in, it has no timing scatter yet, so a rate
            // only guessed is not heard there (#3894).
            let named = (!guessed).then_some(21_600);
            assert_eq!(live.reading(10.0).bph, named, "{guessed}");
            let rates = |l: &LiveAnalyzer| {
                let read = (l.bph, l.logged_bph, l.log_read_on_auto);
                (read, l.guessed_bph, l.guessed_heard)
            };
            assert_eq!(rates(&live), rates(&read));
            assert_eq!((read.bph.is_none(), read.guessed_heard), (guessed, guessed));
            assert!(live.log_off_standard && live.log_template_kept);
            assert_eq!(live.clipped, [10.0, 130.0]);
            assert_eq!(live.intrinsic_breaks, [20.0, 125.0]);
            assert_eq!(live.breaks, [20.0, 125.0]);
            assert_eq!(live.by_count, [15.0, 125.0]);
            let other = &live.log_other_rates[0];
            assert_eq!((other.from_s, other.to_s, other.bph), (5.0, 130.0, 28_800));
            assert_eq!(live.sample.items().len(), read.sample.items().len());
            assert!(live.amp.iter().any(|w| w.start_s == 120.0));
            assert_eq!(live.amp.len(), read.amp.len());
            for (l, r) in live.amp.iter().zip(&read.amp) {
                assert_eq!(l.end_s, at(r.end_s));
                assert!((l.end_s - l.start_s - (r.end_s - r.start_s)).abs() < 1e-9);
            }
        }
    }

    /// Listening on after a sound read again reads what it reads with none
    /// put in: a first watch keeps no beats to be read at the second's
    /// rate, and the second's Tick and Tock are named by its own beats
    /// (Norm on #3764). Set back to the rate listened at, the beats heard at
    /// it stay.
    #[test]
    fn listening_on_starts_from_nothing_put_in() {
        let first = watch(28_800, 40.0, 40.0);
        // The last one's read is at the first rate too, found on Auto.
        let rates = [(18_000, None), (28_800, Some(21_600)), (28_800, None)];
        for (heard_at, then) in rates {
            let mut cfg = LiveConfig::default();
            cfg.analysis.bph = Some(heard_at);
            let mut live = LiveAnalyzer::new(FS, cfg.clone());
            hear(&mut live, &first);
            live.settle();
            let heard = format!("{:?}", live.beats());
            live.set_bph(then);
            let mut plain = live.clone();

            cfg.analysis.bph = then;
            let c = StreamConfig {
                analysis: cfg.analysis.clone(),
                ..Default::default()
            };
            let read = LiveAnalyzer::from_log(analyze_samples(&first, FS, &c), cfg);
            live.put_read(&read, |t| t);
            assert!(!live.beats().is_empty());
            // The first rate set back: the beats heard at it stay.
            let mut back = live.clone();
            assert!(back.set_bph(Some(heard_at)));
            back.skip(10.0);
            assert_eq!(format!("{:?}", back.beats()), heard);

            let second = watch(21_600, 4.0, 30.0);
            for l in [&mut live, &mut plain] {
                l.skip(10.0);
                assert!(l.beats().is_empty());
                hear(l, &second);
            }
            let said = |l: &LiveAnalyzer| {
                let at = [20.0, 40.0, 70.0, 80.0].map(|t| l.reading_at(t, 20.0));
                format!("{at:?} {:?}", l.beats())
            };
            assert_eq!(said(&live), said(&plain));
            let r = live.reading_at(80.0, 20.0);
            assert_eq!(r.bph, Some(21_600));
            assert!((r.rate_s_per_day.unwrap() - 4.0).abs() < 1.0, "{r:?}");
            assert!((r.beat_error_ms.unwrap() - 1.0).abs() < 0.1, "{r:?}");
        }
    }
}
