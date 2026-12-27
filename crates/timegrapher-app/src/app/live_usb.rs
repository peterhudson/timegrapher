//! The recording's USB-line clock read as its sound is heard (#1721):
//! live readings are put on the clock the take would be read on, saved
//! and opened again at that moment, core's `take::live_clock`.

use super::*;
use std::sync::mpsc::Receiver;
use timegrapher_core::clock::{ClockFit, Timing};
use timegrapher_core::usbclock::{self, LiveClock};

/// The USB lines of the sound heard, measured off the window's thread.
pub(super) struct LiveUsb {
    live: usbclock::Live,
    sample_rate: u32,
    /// A measurement under way, of the first so many seconds.
    job: Option<(f64, Receiver<LiveClock>)>,
    /// The recording's breaks already cut at.
    cut: usize,
    /// The card timed against the computer's clock, as last measured: it
    /// stands through a break, while the timing starts afresh, until there
    /// is a new one.
    timing: Option<Timing>,
    /// What the readings' clock was last put together from: the lines, the
    /// kept correction and, stopped with no read of the take whole, the
    /// seconds of sound its clock log is of.
    applied: Option<(LiveClock, Option<f64>, Option<f64>)>,
}

impl LiveUsb {
    pub(super) fn new(sample_rate: u32) -> Self {
        LiveUsb {
            live: usbclock::Live::new(sample_rate),
            sample_rate,
            job: None,
            cut: 0,
            timing: None,
            applied: None,
        }
    }

    /// The samples after those heard so far.
    pub(super) fn push(&mut self, block: &[f32]) {
        self.live.push(block);
    }

    /// Cut the lines' sound at the recording's breaks, `breaks`, all of
    /// them so far: at each one's frame, where the saved take is cut, so
    /// a reading now is the one the take saved now reads (#2991).
    pub(super) fn cut_at_breaks(&mut self, breaks: &[timegrapher_core::recorder::Break]) {
        for b in breaks.iter().skip(self.cut) {
            self.live.cut_at(b.frame as usize);
        }
        self.cut = self.cut.max(breaks.len());
    }

    /// Take a finished measurement in, and start the one due.
    fn follow(&mut self) {
        if let Some((over_s, rx)) = &self.job {
            match rx.try_recv() {
                Ok(c) => self.live.set(c),
                // A read that failed found no lines, so it isn't started
                // again every frame (Percy on #1803).
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.live.set(LiveClock::NoLines { over_s: *over_s });
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
            }
            self.job = None;
        }
        if let Some(over_s) = self.live.due() {
            let parts: Vec<Vec<f32>> = self
                .live
                .samples(over_s)
                .into_iter()
                .map(<[f32]>::to_vec)
                .collect();
            let fs = self.sample_rate;
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let parts: Vec<&[f32]> = parts.iter().map(Vec::as_slice).collect();
                let _ = tx.send(usbclock::measure_at(&parts, fs, over_s));
            });
            self.job = Some((over_s, rx));
        }
    }

    /// The card timed again.
    pub(super) fn timed(&mut self, timing: Timing) {
        self.timing = Some(timing);
    }

    /// Where the clock stands, judged by the card's timing (#3920).
    pub(super) fn clock(&self) -> LiveClock {
        self.live.clock().timed(self.timing.as_ref())
    }
}

impl TimegrapherApp {
    /// Follow the USB-line clock of the sound being heard: once a
    /// measurement or the kept correction changes, the readings are put
    /// on the clock a reopened take would read (#1721).
    pub(super) fn follow_live_usb(&mut self) {
        let ppm = self.bench.recording.clock.as_ref().map(|c| c.ppm);
        let duration_s = self
            .bench
            .recording
            .live
            .as_ref()
            .map_or(0.0, |l| l.duration_s());
        let stopped_s = self.stopped_unread_s();
        let Some(u) = self.bench.recording.live_usb.as_mut() else {
            return;
        };
        if let Some(r) = self.bench.session.recorder.as_ref() {
            u.cut_at_breaks(r.breaks());
        }
        u.follow();
        let now = (u.clock(), ppm, stopped_s);
        // Not measured yet changes every second it is heard; only a
        // change of state matters to the clock.
        let same = |a: &(LiveClock, Option<f64>, Option<f64>)| match (a.0, now.0) {
            (LiveClock::NotMeasured { .. }, LiveClock::NotMeasured { .. }) => {
                (a.1, a.2) == (now.1, now.2)
            }
            _ => *a == now,
        };
        if u.applied.as_ref().is_some_and(same) {
            return;
        }
        u.applied = Some(now);
        if let Some((fit, source)) = stopped_s.and_then(|s| self.heard_clock(now.0, s)) {
            self.put_take_clock(Some(fit), source);
            return self.reread_ended_test();
        }
        let fit = timegrapher_core::take::live_clock(&now.0, ppm, duration_s);
        let source = match now.0.applied() {
            Some(lines) => Some(lines.correction().1),
            None => self.bench.recording.clock.as_ref().map(|c| c.source_text()),
        };
        let source = source.filter(|_| fit.is_some());
        self.put_take_clock(fit, source);
    }

    /// The seconds of sound in the take just stopped, where it isn't read
    /// whole ([`Self::start_stop_read`]): none while listening, or with that
    /// read under way or done.
    fn stopped_unread_s(&self) -> Option<f64> {
        let unread = self.bench.session.paused() && self.bench.results.bg.stop_read.is_none();
        let r = self.bench.session.recorder.as_ref().filter(|_| unread)?;
        Some(r.duration_s())
    }

    /// Whether the take just stopped, not read whole, has its readings on
    /// the clock found for it at Stop.
    pub(super) fn stopped_clock_read(&self) -> bool {
        let applied = (self.bench.recording.live_usb.as_ref()).and_then(|u| u.applied.as_ref());
        self.stopped_unread_s()
            .is_some_and(|s| applied.is_some_and(|(_, _, at)| *at == Some(s)))
    }

    /// The clock the take just stopped, `length_s` of sound, opens on once
    /// saved, and where it came from: its clock log's, which corrects a card
    /// with no kept correction or lines `usb`, so the figures heard need no
    /// second read of a long take's sound (#3895, #3888). None where no clock
    /// log can be read, or none corrects a take that paused: live's then.
    fn heard_clock(&self, usb: LiveClock, length_s: f64) -> Option<(ClockFit, Option<String>)> {
        let r = self.bench.session.recorder.as_ref()?;
        let kept = self.bench.recording.clock.as_ref();
        let read = timegrapher_core::take::heard_clock(
            r.dir(),
            (r.info().sample_rate, r.bytes_per_frame()),
            length_s,
            usb.lines(),
            kept.map(|c| (c.ppm, c.source_text())),
        );
        let read = read.map_err(|e| applog::warn(&format!("The clock at Stop: {e}")));
        let fit = read.as_ref().ok()?.fit.clone()?;
        // After a pause or lost sound the session's times hold the gap, and
        // the clock's own map would add it again: its rate alone, where it
        // corrects, as `put_in_session` puts it.
        let end_s = self.bench.session.elapsed_of(length_s)?;
        let fit = if end_s == length_s {
            fit
        } else {
            let ppm = Some(fit).filter(ClockFit::corrects)?.ppm;
            reading_clock(None, false, Some(ppm), end_s)?
        };
        Some((fit, read.ok()?.source))
    }

    /// What the Rate must say while the recording's own clock is still to
    /// be read, in core's words; none once it is read.
    pub(super) fn live_usb_not_yet(&self) -> Option<String> {
        let u = self.bench.recording.live_usb.as_ref()?;
        u.clock().not_yet(self.bench.recording.clock.is_some())
    }

    /// What the Rate must say once the recording's own clock is read, in
    /// core's words (#2283): lines not used, or how far the lines moved
    /// it from the kept correction's clock or the card's.
    pub(super) fn live_usb_read_note(&self) -> Option<String> {
        let u = self.bench.recording.live_usb.as_ref()?;
        let kept = self.bench.recording.clock.as_ref().map(|c| c.ppm);
        u.clock().read_note(kept)
    }
}

/// The clock readings are put on, for a log `duration_s` long: for a
/// take opened (`opened`), its own clock as core read it, or none; for a
/// session heard here, the clock it is read on as it is heard (#1721),
/// else the clock kept for the input (`ppm` fast).
pub(super) fn reading_clock(
    take_clock: Option<&timegrapher_core::clock::ClockFit>,
    opened: bool,
    ppm: Option<f64>,
    duration_s: f64,
) -> Option<timegrapher_core::clock::ClockFit> {
    if opened || take_clock.is_some() {
        take_clock.cloned()
    } else {
        // The kept correction, as core puts a take with no clock log on it.
        timegrapher_core::take::clock(None, 0, 0, None, ppm, duration_s)
            .ok()
            .flatten()
    }
}

#[cfg(test)]
impl LiveUsb {
    /// A measurement's answer, as the background read gives it.
    pub(super) fn measured(&mut self, c: LiveClock) {
        self.live.set(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use timegrapher_core::usbclock::UsbClock;

    /// The Positions table's mean rate of the take heard, once read.
    fn table_rate(app: &TimegrapherApp) -> f64 {
        let ctx = egui::Context::default();
        for _ in 0..1000 {
            if let Some(t) = app.free_table_shown(&ctx) {
                return t.mean[0].expect("a mean rate");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the table was never read");
    }

    /// A read whose thread ended with no answer is taken as no lines at its
    /// length, and isn't started again (Percy on #1803, Trevor on #1804).
    #[test]
    fn a_read_that_ends_with_no_answer_finds_no_lines() {
        let mut u = LiveUsb::new(48_000);
        let (tx, rx) = std::sync::mpsc::channel();
        drop(tx);
        let over_s = usbclock::MIN_DURATION_S;
        u.job = Some((over_s, rx));
        u.follow();
        assert_eq!(u.clock(), LiveClock::NoLines { over_s });
        assert!(u.job.is_none(), "not started again");
        u.follow();
        assert!(u.job.is_none(), "nor on the next frame");
    }

    /// Heard here, the readings are on the clock the take would be read on
    /// saved and opened again (#1721): the card's until the USB lines are
    /// read, the Rate saying so meanwhile, then the lines' (19.3 ppm slow,
    /// 1.67 s/d), as core's `take::clock` puts an opened take on them.
    #[test]
    fn a_live_rate_takes_the_usb_lines_a_reopened_take_takes() {
        let mut app = super::super::tests::synthetic(40.0, 20.0);
        assert!(
            app.bench.recording.live_usb.is_some(),
            "a session heard here reads them"
        );
        app.follow_live_usb();
        let not_yet = app.live_usb_not_yet().expect("said before they are read");
        assert!(not_yet.contains("USB lines"), "{not_yet}");
        let rate = |app: &TimegrapherApp| {
            let l = app.bench.recording.live.as_ref().unwrap();
            l.reading(app.bench.take.average_s)
                .rate_s_per_day
                .expect("a rate")
        };
        let heard = rate(&app);
        let before = table_rate(&app);
        let lines = UsbClock {
            ppm: -19.3,
            lines: 8,
            spread_ppm: 0.2,
        };
        let over_s = usbclock::MAX_DURATION_S;
        let u = app.bench.recording.live_usb.as_mut().unwrap();
        u.measured(LiveClock::Measured {
            clock: lines,
            over_s,
        });
        app.follow_live_usb();
        assert_eq!(app.live_usb_not_yet(), None);
        let d = app.bench.recording.live.as_ref().unwrap().duration_s();
        let opened = timegrapher_core::take::clock(None, 0, 0, Some(-19.3), None, d)
            .unwrap()
            .unwrap();
        let fit =
            reading_clock(app.bench.take.take_clock.as_ref(), false, None, d).expect("the lines'");
        assert_eq!(format!("{fit:?}"), format!("{opened:?}"));
        // A card 19.3 ppm slow reads the watch 1.67 s/d fast: on the lines'
        // clock the rate falls by that, as in Paul's report (#1720).
        let shift = rate(&app) - heard;
        let want = -timegrapher_core::clock::rate_error_s_per_day(-19.3).abs();
        assert!((shift - want).abs() < 0.05, "{heard} then {}", rate(&app));
        // The table read before is read again on the new clock (Norm).
        let after = table_rate(&app);
        assert!(
            (after - before - want).abs() < 0.05,
            "{before} then {after}"
        );
        assert!(
            (shift.abs() - want.abs()).abs() < 0.05,
            "{heard} then {}",
            rate(&app)
        );
    }

    /// A Positions Test of 12 s at each of two positions, heard on the
    /// lines' clock from the start (`from_start`), or from between the two:
    /// the first position's rate before the change, and both after it.
    fn two_positions(from_start: bool) -> (f64, [f64; 2]) {
        let mut app = super::super::tests::synthetic(40.0, 20.0);
        let ctx = egui::Context::default();
        let on_the_lines = |app: &mut TimegrapherApp| {
            let u = app.bench.recording.live_usb.as_mut().unwrap();
            u.measured(LiveClock::Measured {
                clock: UsbClock {
                    ppm: -20.0,
                    lines: 8,
                    spread_ppm: 0.2,
                },
                over_s: usbclock::MAX_DURATION_S,
            });
            app.follow_live_usb();
        };
        let rates = |app: &TimegrapherApp| -> Vec<f64> {
            let test = app.bench.test.guided.as_ref().unwrap();
            // Read once on a clock, not again at every tick.
            let ppm = app.reading_clock(40.0).map(|c| c.ppm);
            assert!(!test.read_on_another_clock(ppm), "{ppm:?}");
            (test.readings_so_far().iter())
                .map(|r| r.measurement.rate_s_per_day.expect("a rate"))
                .collect()
        };
        if from_start {
            on_the_lines(&mut app);
        }
        let mut test = crate::guided::Test::new().timed(2.0, 12.0);
        test.tick(0.0);
        test.tick(14.0);
        app.bench.test.guided = Some(test);
        app.guided_tick(&ctx);
        let first = rates(&app);
        if !from_start {
            on_the_lines(&mut app);
        }
        // Read again as soon as the clock changes, with no position new.
        app.guided_tick(&ctx);
        let again = rates(&app);
        let test = app.bench.test.guided.as_mut().unwrap();
        test.advance(15.0);
        test.tick(15.0);
        test.tick(29.0);
        app.guided_tick(&ctx);
        let both = rates(&app);
        assert_eq!((first.len(), again.len(), both.len()), (1, 1, 2));
        assert_eq!(again[0], both[0], "read on the clock of the second");
        (first[0], [both[0], both[1]])
    }

    /// A running test's table is on one clock (Norm 263's ruling on #3480):
    /// the clock measured anew between two positions, 20 ppm from the one
    /// the first was read on, reads the first again on it, so both rows and
    /// their difference are those of a test on that clock from the start.
    /// Before, the first kept the old clock, 1.7 s/d from the second's.
    #[test]
    fn a_running_tests_positions_are_read_on_one_clock() {
        let (before, rows) = two_positions(false);
        let (on_the_lines, want) = two_positions(true);
        assert!((before - on_the_lines).abs() > 1.7, "the clock tells");
        for (row, want) in rows.iter().zip(want) {
            assert!((row - want).abs() < 0.001, "{rows:?} against {want}");
        }
        let apart = |r: [f64; 2]| r[1] - r[0];
        assert!((apart(rows) - apart(want)).abs() < 0.01);
    }

    /// 55 s of a watch at +1.0 s/d on a card 11.574 ppm slow, which hears
    /// the bus's lines that much high (0.0 s/d on true time), as heard:
    /// 7.3 ms lost at a Stop after 13 s, and 13.1 ms the input drops at a
    /// stall after 22.5 s heard. With the samples heard before each.
    fn heard_with_breaks() -> (Vec<f32>, usize, usize) {
        use timegrapher_core::synth::{generate, SynthConfig};
        let mut watch = generate(
            &SynthConfig {
                rate_s_per_day: 1.0,
                duration_s: 55.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        for k in 3..=10 {
            let f = 1000.0 * f64::from(k) * (1.0 + 11.574e-6);
            for (i, v) in watch.samples.iter_mut().enumerate() {
                *v += (0.004 * (2.0 * std::f64::consts::PI * f * i as f64 / 48000.0).sin()) as f32;
            }
        }
        let (stop, stall) = (650 * 960, 1125 * 960);
        let (lost_stop, lost_stall) = (350, 629);
        let w = &watch.samples;
        let heard = [
            &w[..stop],
            &w[stop + lost_stop..stall + lost_stop],
            &w[stall + lost_stop + lost_stall..],
        ]
        .concat();
        (heard, stop, stall)
    }

    /// A take whose first part is under 30 s, its listening stopped and
    /// carried on, keeps the USB lines' clock live, through Stop and on
    /// reopening (#2991, Norm 156's item 6): the saved take reads its lines
    /// across both parts, each on its own, as live cut them at the break.
    /// Before, the saved take read the first part alone, too short for any
    /// lines, so the Stop put the readings back on the card's clock. Sound
    /// is lost at the Stop (7.3 ms) and at a stall inside the second part
    /// (13.1 ms, #2605), so a reading across either break loses lines:
    /// live and saved are both cut there.
    #[test]
    fn a_take_stopped_after_a_short_first_part_keeps_its_usb_clock() {
        use crate::app::tests::quiet_input;
        use std::time::{Duration, Instant};
        use timegrapher_core::capture::{Block, Event};
        use timegrapher_core::measure::Caveat;
        use timegrapher_core::recorder::Recorder;
        let base = std::env::temp_dir().join(format!("tg-usb-stop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48000, "test".into());
        app.bench.session.listen();
        app.bench.session.recorder =
            Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
        let (heard, stop, stall) = heard_with_breaks();
        let lost_stall = 629u64;
        let blocks: Vec<&[f32]> = heard.chunks(960).collect();
        let listen = |app: &mut TimegrapherApp, from: usize, to: usize, ms: u64| {
            let (capture, tx) = quiet_input(&base);
            app.bench.recording.capture = Some(capture);
            app.bench.recording.opened_at = Instant::now();
            for (k, b) in blocks[from..to].iter().enumerate() {
                if from + k == stall / 960 {
                    tx.send(Event::Lost(lost_stall)).unwrap();
                }
                tx.send(Event::Audio(Block {
                    samples: b.to_vec(),
                    at: std::time::UNIX_EPOCH + Duration::from_millis(ms + 20 * k as u64),
                }))
                .unwrap();
            }
            while app.poll_for(Duration::from_secs(60)) > 0 {}
            tx
        };
        // 13 s, then Stop, and Listen again on the same input.
        let first = listen(&mut app, 0, 650, 2000);
        app.pause();
        drop(first);
        let paused = app.bench.session.resume("test").unwrap();
        let live = app.bench.recording.live.as_mut().unwrap();
        live.skip(paused);
        app.bench.session.resumed_at(live.duration_s());
        let second = listen(&mut app, 650, blocks.len(), 60_000);
        let files = app.bench.session.recorder.as_ref().unwrap().segment_paths();
        assert_eq!(files.len(), 2, "{files:?}");
        // Live reads the lines once 30 s of sound are in.
        let t = Instant::now();
        while !matches!(
            app.bench.recording.live_usb.as_ref().unwrap().clock(),
            LiveClock::Measured { .. }
        ) {
            assert!(t.elapsed() < Duration::from_secs(120), "never read");
            app.follow_live_usb();
            std::thread::sleep(Duration::from_millis(10));
        }
        app.follow_live_usb();
        // Live cut at the frames the recorder lists; read across, lines move.
        let listed = app.bench.session.recorder.as_ref().unwrap().breaks();
        let breaks: Vec<usize> = listed.iter().map(|b| b.frame as usize).collect();
        assert_eq!(breaks, [stop, stall], "the Stop and the stall");
        let first = &heard[..30 * 48000];
        let cut = usbclock::measure_at(&usbclock::split_at(first, &breaks), 48000, 30.0);
        let LiveClock::Measured { clock: lines, .. } = cut else {
            panic!("{cut:?}");
        };
        assert_eq!(app.bench.recording.live_usb.as_ref().unwrap().clock(), cut);
        assert_eq!(lines.lines, 8, "{lines:?}");
        assert!((lines.ppm + 11.574).abs() < 0.2, "{lines:?}");
        let across = usbclock::measure(first, 48000);
        assert!(
            across.is_none_or(|a| a.lines < lines.lines || (a.ppm + 11.574).abs() >= 0.2),
            "{across:?} against {lines:?}"
        );
        let on_true_clock = |app: &TimegrapherApp, when: &str| {
            let r = app.reading().expect(when);
            let rate = r.rate_s_per_day.expect(when);
            assert!(rate.abs() < 0.15, "{when}: {rate}");
            assert!(
                !r.caveats.contains(&Caveat::ClockUnknown),
                "{when}: {:?}",
                r.caveats
            );
        };
        on_true_clock(&app, "live");
        // Stop: the cards read the take as saved, on the same clock.
        app.pause();
        drop(second);
        let t = Instant::now();
        while app.stopped_take().is_none() {
            assert!(t.elapsed() < Duration::from_secs(120), "never read");
            app.poll_stop_read();
            std::thread::sleep(Duration::from_millis(10));
        }
        let kept = app.stopped_take().unwrap().clock.clone().expect("a clock");
        assert!((kept.ppm + 11.574).abs() < 0.2, "{kept:?}");
        let saved = timegrapher_core::clock::usb_lines(&files)
            .unwrap()
            .expect("the saved take's lines");
        assert!((saved.ppm - kept.ppm).abs() < 1e-9, "{saved:?} {kept:?}");
        on_true_clock(&app, "stopped");
        let _ = std::fs::remove_dir_all(base);
    }

    /// 250 s of a watch heard by a card `card_ppm` fast, its sound arriving
    /// by the computer's clock, with the bus's lines reading the card
    /// `usb_ppm` fast: listened to and recorded in `base`, the lines read.
    /// Also what the Rate said of the lines after 200 s.
    fn heard_past_the_usual(
        base: &std::path::Path,
        usb_ppm: f64,
        card_ppm: f64,
    ) -> (TimegrapherApp, Option<String>) {
        use std::time::{Duration, Instant};
        use timegrapher_core::capture::{Block, Event};
        use timegrapher_core::synth::{generate, SynthConfig};
        let cfg = SynthConfig {
            duration_s: 250.0,
            ..Default::default()
        };
        let mut watch = generate(&cfg, |_| 280.0, |_| 0.0);
        for k in 3..=10 {
            let w = std::f64::consts::TAU * 1000.0 * f64::from(k) * (1.0 - usb_ppm * 1e-6) / 48e3;
            for (i, v) in watch.samples.iter_mut().enumerate() {
                *v += (0.004 * (w * i as f64).sin()) as f32;
            }
        }
        let _ = std::fs::remove_dir_all(base);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.reset_session(48000, "test".into());
        app.bench.session.listen();
        let info = app.info("test", 48000, 16);
        app.bench.session.recorder =
            Some(timegrapher_core::recorder::Recorder::start(&base.join("live"), info).unwrap());
        app.bench.recording.clock_track = Some(ClockTrack {
            device: "test".into(),
            id: None,
            port: None,
            shown: "test".into(),
            tracker: timegrapher_core::clock::ClockTracker::new(48000),
            next_s: usbclock::TIMED_FROM_S,
            fit: None,
        });
        let (capture, tx) = crate::app::tests::quiet_input(base);
        app.bench.recording.capture = Some(capture);
        app.bench.recording.opened_at = Instant::now();
        let mut early = None;
        for (k, b) in watch.samples.chunks(4800).enumerate() {
            let heard_s = (k + 1) as f64 * 0.1;
            let at = Duration::from_secs_f64(1.79e9 + heard_s * (1.0 - card_ppm * 1e-6));
            let block = Block {
                samples: b.to_vec(),
                at: std::time::UNIX_EPOCH + at,
            };
            tx.send(Event::Audio(block)).unwrap();
            if k + 1 == 2000 || k + 1 == 2500 {
                while app.poll_for(Duration::from_secs(60)) > 0 {}
                let t = Instant::now();
                let over_s = if k + 1 == 2000 { 120.0 } else { 240.0 };
                let read = |app: &TimegrapherApp| {
                    let clock = app.bench.recording.live_usb.as_ref().unwrap().clock();
                    matches!(clock, LiveClock::Timed { over_s: s, .. } if s == over_s)
                };
                while !read(&app) {
                    assert!(t.elapsed() < Duration::from_secs(120), "never read");
                    app.follow_live_usb();
                    std::thread::sleep(Duration::from_millis(10));
                }
                app.follow_live_usb();
                if k + 1 == 2000 {
                    early = app.live_usb_read_note();
                    assert!(app.clock_note().is_some(), "the chip shows meanwhile");
                    assert!(app.bench.take.take_clock.is_none(), "not judged yet");
                }
            }
        }
        (app, early)
    }

    /// Lines that read the card 116 ppm off, either way, set the live rate
    /// once the card's timing agrees with them, and the take stopped reads
    /// on them too; a hub's, 151 ppm against a card 9.3 ppm fast, are refused
    /// live and stopped (#3920). Until the card is timed the Rate says the
    /// app is checking. Keep is offered at 20 minutes, as before.
    #[test]
    fn lines_past_the_usual_are_used_once_the_computers_clock_agrees() {
        for (name, usb, card) in [
            ("+", 116.0, 116.0),
            ("-", -116.0, -116.0),
            ("hub", 151.0, 9.3),
        ] {
            let base =
                std::env::temp_dir().join(format!("tg-usb-far{name}-{}", std::process::id()));
            let (mut app, early) = heard_past_the_usual(&base, usb, card);
            let early = early.expect("said while checking");
            assert!(early.contains("The app is checking"), "{early}");
            let used = name != "hub";
            let live = app.bench.take.take_clock.as_ref().map(|c| c.ppm);
            let said = app.live_usb_read_note().expect("said");
            if used {
                assert!((live.unwrap() - usb).abs() < 0.2, "{live:?}");
                assert!(said.contains("the computer's clock agrees"), "{said}");
            } else {
                assert_eq!(live, None);
                assert!(said.contains("clock doesn't agree"), "{said}");
            }
            assert!(app.clock_measured().is_none(), "Keep waits for 20 min");
            assert_eq!(app.clock_note().is_none(), used, "the chip goes once used");
            app.pause();
            let t = std::time::Instant::now();
            while app.stopped_take().is_none() {
                assert!(t.elapsed().as_secs() < 120, "never read");
                app.poll_stop_read();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let take = app.stopped_take().unwrap();
            let kept = take.clock.as_ref().expect("a clock");
            assert!(kept.corrects());
            assert_eq!(take.usb_not_used.is_none(), used);
            let want = if used { live.unwrap() } else { card };
            assert!((kept.ppm - want).abs() < 0.2, "{} for {want}", kept.ppm);
            let _ = std::fs::remove_dir_all(base);
        }
    }
}
