//! A real take listened to for most of a day, and how long the window
//! takes to answer then beside an hour in (#3399, #3494).
//!
//! The take's sound comes through a microphone's queue. The app runs as it
//! does on a bench: the listening thread ([`crate::pump`]) records and
//! reads it, and the window draws its frames on this thread, both sharing
//! the one app. The hours between go by as fast as the app takes them in;
//! at each mark the sound arrives at its own speed while the frames are
//! timed, waiting for the app included.
//!
//! What made a long take slow is set up: a beat rate set, as a calibre
//! sets it, and a Still strip of 30 minutes just after a change that has
//! the take's readings worked out again.
//!
//! It fails too when a frame stands still for a second, when listening
//! stops early, or when there was no watch to draw.
//!
//! Not run with the other tests: it needs 19 hours of audio. Fetch the
//! take with the corpus's `scripts/fetch.py DEST ym42_DU_65h`, then
//!
//! `OTG_LONG_TAKES=DEST cargo test --release -p timegrapher-app -- --ignored --nocapture a_long_take`

use super::*;

const TAKE: &str = "ym42_DU_65h";
/// Hours of take heard when the frames are timed. Past 17.8 the take's
/// readings worked out again are too far apart for the strip.
const MARKS_H: [f64; 2] = [1.0, 19.0];
/// Seconds the frames are timed at each mark: more than a minute, so what
/// the app does once a minute falls in it.
const TIMED_S: u64 = 75;
/// Time between the frames timed, as the window draws while listening.
const FRAME_EVERY: Duration = Duration::from_millis(100);
/// Time between frames while the hours go by, when none is timed.
const FRAME_EVERY_BETWEEN: Duration = Duration::from_secs(1);
/// How many times as long as an hour in the middle frame may take: the
/// same machine draws both, so its speed doesn't count.
const MOST_TIMES: f64 = 2.0;
/// The longest any timed frame may take, milliseconds: a window that
/// stands still a second is stuck, on any machine.
const LONGEST_MS: f64 = 1000.0;

/// Where the take is recorded, gigabytes of it: removed as the test ends,
/// failed or not.
struct Recorded(PathBuf);

impl Drop for Recorded {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The app listening to `capture`, recording it under `base`.
fn listening(base: &Path, capture: Capture) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.put_bph(Some(28_800));
    let (rate, bits) = (capture.sample_rate, capture.bits);
    app.reset_session(rate, capture.label.clone());
    app.bench.session.listen();
    let info = app.info(&capture.label, rate, bits);
    app.bench.session.recorder = Some(Recorder::start(base, info).unwrap());
    app.bench.recording.capture = Some(capture);
    app.bench.recording.opened_at = Instant::now();
    app.bench.panes_view.strip.still = true;
    app.bench.panes_view.strip.set_span(1800.0);
    app
}

fn heard_s(shell: &crate::pump::Shell) -> f64 {
    let app = shell.app();
    app.bench
        .recording
        .live
        .as_ref()
        .map_or(0.0, |l| l.duration_s())
}

/// Whether there was a watch to draw: its beats read to the end of the
/// sound, and readings of them along the strip.
fn assert_watch_drawn(app: &mut TimegrapherApp) {
    let live = app.bench.recording.live.as_ref().unwrap();
    let end = live.duration_s();
    let beats = live.beats().iter().rev();
    let newest = beats.take_while(|b| b.time > end - 10.0).count();
    assert!(
        newest >= 60,
        "{newest} beats in the last 10 s of {end:.0} s"
    );
    let (from, average) = (end - 1800.0, app.bench.take.average_s);
    let (readings, _) = app.strip_trend(from, end, average);
    let rates = readings.iter().filter_map(|p| p.rate_s_per_day).count();
    assert!(rates >= 100, "{rates} rates along the strip at {end:.0} s");
}

/// One frame of a 2560 by 1440 window, the pointer moving over it: how
/// long it took, waiting for the app included, painted shapes and all.
fn frame(shell: &mut crate::pump::Shell, ctx: &egui::Context, n: usize) -> Duration {
    let size = Vec2::new(2560.0, 1440.0);
    let mut window = eframe::Frame::_new_kittest();
    let at = egui::pos2(400.0 + (n * 7 % 1600) as f32, 700.0);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        events: vec![egui::Event::PointerMoved(at)],
        ..Default::default()
    };
    let asked = Instant::now();
    let out = ctx.run(input, |ctx| eframe::App::update(shell, ctx, &mut window));
    let _ = ctx.tessellate(out.shapes, out.pixels_per_point);
    asked.elapsed()
}

/// Draw a frame `every` so often until `done`, and give their times,
/// milliseconds, the shortest first.
fn frames_until(
    shell: &mut crate::pump::Shell,
    ctx: &egui::Context,
    every: Duration,
    done: impl Fn(&crate::pump::Shell) -> bool,
) -> Vec<f64> {
    let mut took = Vec::new();
    while !done(shell) {
        assert!(
            shell.app().running(),
            "listening stopped after {:.0} s of sound",
            heard_s(shell)
        );
        let t = frame(shell, ctx, took.len());
        took.push(t.as_secs_f64() * 1000.0);
        std::thread::sleep(every.saturating_sub(t));
    }
    took.sort_by(f64::total_cmp);
    took
}

/// The window answers as soon most of a day into a take as an hour in.
#[test]
#[ignore = "hours of real sound: see the head of this file"]
fn a_long_take_leaves_the_window_as_quick_as_a_short_one() {
    let root = PathBuf::from(std::env::var_os("OTG_LONG_TAKES").expect("OTG_LONG_TAKES"));
    let mut parts: Vec<PathBuf> = std::fs::read_dir(root.join(TAKE))
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "flac"))
        .collect();
    parts.sort();
    let base = std::env::temp_dir().join(format!("otg-long-take-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let base = Recorded(base);
    let marks_s = MARKS_H.map(|h| h * 3600.0);
    let (capture, mic) = capture::take_as_microphone(&parts, TAKE, &marks_s).unwrap();
    let mut shell = crate::pump::Shell::new(listening(&base.0, capture));
    let ctx = super::tests::themed();
    let timed = marks_s.map(|mark| {
        let began = Instant::now();
        frames_until(&mut shell, &ctx, FRAME_EVERY_BETWEEN, |s| heard_s(s) >= mark);
        let there_s = began.elapsed().as_secs_f64();
        {
            let mut app = shell.app();
            let lift = app.bench.take.lift_deg;
            app.set_lift(lift + 1.0);
        }
        let since = Instant::now();
        let ms = frames_until(&mut shell, &ctx, FRAME_EVERY, |_| since.elapsed().as_secs() >= TIMED_S);
        let at = |share: usize| ms[(ms.len() - 1) * share / 100];
        eprintln!(
            "{:.0} h (there in {there_s:.0} s): {} frames, middle {:.0} ms, 95% {:.0} ms, longest {:.0} ms",
            mark / 3600.0,
            ms.len(),
            at(50),
            at(95),
            at(100),
        );
        assert_watch_drawn(&mut shell.app());
        mic.go_on();
        (at(50), at(100))
    });
    let [(soon, soon_most), (late, late_most)] = timed;
    assert!(
        late < MOST_TIMES * soon,
        "the middle frame, ms, at {MARKS_H:?} h: {soon:.0}, {late:.0}"
    );
    assert!(
        soon_most.max(late_most) < LONGEST_MS,
        "the longest frame, ms, at {MARKS_H:?} h: {soon_most:.0}, {late_most:.0}"
    );
}
