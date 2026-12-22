//! Three stations recording real takes for hours, and how long the window
//! takes to answer (#3399): what a bench session of a day feels like.
//!
//! Each station runs a Power Reserve Test of a watch picked, its sound a
//! long take of the public corpus sent through a microphone's queue. The
//! app runs as it does on a bench: the listening thread ([`crate::pump`])
//! records and reads every station, and the window draws its frames on
//! this thread, both sharing the one app. The hours between marks go by as
//! fast as the app takes them in; at each mark the sound arrives at its own
//! speed while the frames are timed, waiting for the app included.
//!
//! Not run with the other tests: it needs hours of audio. Fetch the takes
//! ([`TAKES`]) with the corpus's `scripts/fetch.py DEST TAKE ...`, then
//!
//! `OTG_LONG_TAKES=DEST cargo test --release -p timegrapher-app -- --ignored --nocapture three_long_takes`

use super::*;

/// The corpus takes the stations hear, one each.
const TAKES: [&str; 3] = [
    "ym42_DU_65h",
    "datejust41_3235_multipos_51h",
    "dd3285_explorer2_DU_69h",
];
/// Hours of take each station holds when the window is timed, unless
/// `OTG_LONG_TAKE_HOURS` lists others.
const MARKS_H: &str = "1,6,12,24";
/// Seconds the frames are timed at each mark: more than a minute, so what
/// the app does once a minute falls in it.
const TIMED_S: u64 = 75;
/// Time between frames, as the window draws while listening.
const FRAME_EVERY: Duration = Duration::from_millis(100);

/// The most 95% of the frames at a mark may take, milliseconds
/// (`docs/developer/soak-runs.md`, "What a run must show").
const LIMIT_MS: f64 = 50.0;

/// An app with a station for each of `captures`, each running a Power Reserve
/// Test of its own watch under `base`, the first on show.
fn testing(base: &Path, captures: Vec<Capture>) -> TimegrapherApp {
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let ids: Vec<String> = (0..captures.len())
        .map(|i| {
            let name = format!("Watch {}", i + 1);
            lib.add(&library::Watch::new(&name)).unwrap();
            lib.find(&name).unwrap().watch.id.clone()
        })
        .collect();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    for (i, (capture, id)) in captures.into_iter().zip(ids).enumerate() {
        if i > 0 {
            app.add_station();
            assert_eq!(app.add_bench(i), Some(i));
        }
        app.with_bench(i, |a| {
            a.pick_watch(&id);
            a.reserve_session();
            let (rate, bits) = (capture.sample_rate, capture.bits);
            a.reset_session(rate, capture.label.clone());
            a.bench.session.listen();
            let info = a.info(&capture.label, rate, bits);
            let unsaved = base.join(format!("unsaved-{i}"));
            a.bench.session.recorder = Some(Recorder::start(&unsaved, info).unwrap());
            a.bench.recording.capture = Some(capture);
            a.bench.recording.opened_at = Instant::now();
            a.begin_reserve();
            assert!(a.reserve_running() && a.streams(), "station {}", i + 1);
        });
    }
    app
}

/// Each station's seconds of take, in tab order.
fn heard(shell: &crate::pump::Shell) -> Vec<f64> {
    let mut app = shell.app();
    (0..app.bench_count())
        .map(|i| {
            app.with_bench(i, |a| {
                assert!(
                    a.reserve_running(),
                    "station {} ended: {:?}",
                    i + 1,
                    a.message
                );
                a.bench
                    .recording
                    .live
                    .as_ref()
                    .map_or(0.0, |l| l.duration_s())
            })
            .unwrap()
        })
        .collect()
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

/// Draw frames as the window does until `done`, and give their times.
fn frames_until(
    shell: &mut crate::pump::Shell,
    ctx: &egui::Context,
    done: impl Fn(&crate::pump::Shell) -> bool,
) -> Vec<Duration> {
    let mut took = Vec::new();
    while !done(shell) {
        took.push(frame(shell, ctx, took.len()));
        std::thread::sleep(FRAME_EVERY.saturating_sub(took[took.len() - 1]));
    }
    took.sort();
    took
}

/// The audio files of corpus take `take` under `root`, in order.
fn parts(root: &Path, take: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(root.join(take))
        .unwrap_or_else(|e| panic!("{take}: {e}"))
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "flac"))
        .collect();
    files.sort();
    files
}

/// Three stations a day into a Power Reserve Test each: the window's frames
/// at every mark.
#[test]
#[ignore = "hours of real sound: see the head of this file"]
fn three_long_takes_and_the_window_still_answers() {
    let root = PathBuf::from(std::env::var_os("OTG_LONG_TAKES").expect("OTG_LONG_TAKES"));
    let marks_s: Vec<f64> = std::env::var("OTG_LONG_TAKE_HOURS")
        .unwrap_or(MARKS_H.into())
        .split(',')
        .map(|h| h.parse::<f64>().expect("hours") * 3600.0)
        .collect();
    let base = std::env::temp_dir().join(format!("otg-long-takes-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let (captures, mics): (Vec<_>, Vec<_>) = TAKES
        .iter()
        .map(|take| capture::take_as_microphone(&parts(&root, take), take, &marks_s).unwrap())
        .unzip();
    let mut shell = crate::pump::Shell::new(testing(&base, captures));
    let ctx = super::tests::themed();
    let mut slowest = Vec::new();
    for mark in marks_s {
        let began = Instant::now();
        // Until every station has taken in the mark: its sound comes at
        // its own speed from there.
        frames_until(&mut shell, &ctx, |s| heard(s).iter().all(|&h| h >= mark));
        let forward_s = began.elapsed().as_secs_f64();
        let timed = Instant::now();
        let took = frames_until(&mut shell, &ctx, |_| timed.elapsed().as_secs() >= TIMED_S);
        let ms = |share: usize| took[(took.len() - 1) * share / 100].as_secs_f64() * 1000.0;
        eprintln!(
            "{:.1} h (reached in {forward_s:.0} s): {} frames in {TIMED_S} s, median {:.0} ms, 95% {:.0} ms, longest {:.0} ms, memory {:.2} GB",
            mark / 3600.0,
            took.len(),
            ms(50),
            ms(95),
            ms(100),
            timegrapher_core::process_usage::usage().rss_bytes.unwrap_or(0) as f64 / 1e9,
        );
        slowest.push(ms(95));
        mics.iter().for_each(|m| m.go_on());
    }
    drop(shell);
    let _ = std::fs::remove_dir_all(&base);
    assert!(
        slowest.iter().all(|&ms| ms < LIMIT_MS),
        "95% of the frames at each mark within {LIMIT_MS} ms: {slowest:.0?}"
    );
}
