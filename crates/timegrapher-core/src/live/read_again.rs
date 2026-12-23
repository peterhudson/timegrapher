//! The sound heard so far read whole at another beat rate, put in the
//! place of what listening read (#3692). A rate set once stopped starts
//! the reading again, and no more sound comes to read: the beats, figures
//! and cuts are then those of the recording read again, and listening
//! goes on from them as after any pause.

use super::*;

impl LiveAnalyzer {
    /// What `read`, the engine of this one's own recording read whole
    /// ([`Self::from_log`]), holds, put in place of what this one read.
    /// Listening has paused, or this one has heard nothing since. `at` is
    /// where a second of the recording is on this one's clock, which runs
    /// on through a pause.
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
        // The beats heard next are numbered on these: their sides are told
        // by these beats' sound.
        self.sides = beats::SideCheck::named_by(self.sample.items());
        self.count_places();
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
    /// recording reads, the pause left out; and listening on, the beats to
    /// come are numbered and sided on from there.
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

        // Listening on, the first beat out of step with the count.
        let n = live.beats().len();
        live.skip(10.0);
        let whole = analyze_samples(&sound, FS, &c);
        hear(&mut live, &sound[at(40) + FS as usize / 6..]);
        assert!(live.beats().len() > n + 80, "{}", live.beats().len());
        let r = live.reading_at(live.duration_s(), 15.0);
        assert!((r.rate_s_per_day.unwrap() - 5.0).abs() < 1.0, "{r:?}");
        let shift = live.duration_s() - 60.0;
        let mut same = 0;
        let new: Vec<&Beat> = live.beats()[n..].iter().filter(|b| b.is_good()).collect();
        for b in &new {
            let t = b.time - shift;
            let k = whole.beats.partition_point(|w| w.time < t - 0.003);
            let w = &whole.beats[k];
            assert!((w.time - t).abs() < 0.003);
            same += usize::from((w.index - b.index).rem_euclid(2) == 0);
        }
        assert!(
            same as f64 > 0.95 * new.len() as f64,
            "{same} of {}",
            new.len()
        );
        assert!(live.sides_known_at(live.duration_s()));
    }
}
