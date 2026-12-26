//! What the app's tests share: a synthetic watch heard, a themed context
//! and a screen, frames, painted text, and takes saved, queued and opened.

use super::*;
/// The settling the tests of a move set the pane's Settle to.
pub(super) const SETTLE_S: f64 = 10.0;

use timegrapher_core::synth::{generate, SynthConfig};

/// `samples` heard by `live`, a pass at a time, and its figures read of
/// all of them, as at a stop: no test rests on when a read lands.
pub(super) fn hear_all(live: &mut LiveAnalyzer, samples: &[f32]) {
    live.hold_reads_as_file(true);
    for b in samples.chunks(960) {
        live.push(b);
    }
    live.hold_reads_as_file(false);
    live.read_as_file_now();
}

/// `seconds` of digital silence heard and stopped, its charts' readings
/// read: no watch, as the cards say "No Beats Heard".
pub(super) fn silent(seconds: usize) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "silence".into());
    let live = app.bench.recording.live.as_mut().expect("live");
    hear_all(live, &vec![0.0; seconds * 48_000]);
    app.refresh_trend();
    app
}

/// The signal figure and beats counted that live listening reads every
/// `step` seconds of `samples` from 10 s on, pushed a second at a time,
/// as the status bar shows them (#2545).
pub(super) fn signal_every(samples: &[f32], fs: u32, step: usize) -> Vec<(f32, usize)> {
    use timegrapher_core::live::{LiveAnalyzer, LiveConfig};
    let mut live = LiveAnalyzer::new(fs, LiveConfig::default());
    let mut read = Vec::new();
    for (i, second) in samples.chunks(fs as usize).enumerate() {
        live.push(second);
        if i >= 10 && i % step == 0 {
            let r = live.reading(timegrapher_core::live::DEFAULT_AVERAGE_S);
            read.push((r.snr.expect("a figure"), r.beats_used));
        }
    }
    read
}

pub(super) fn synthetic(seconds: f64, rate: f64) -> TimegrapherApp {
    synthetic_varying(seconds, rate, |_| 0.0)
}

/// [`synthetic`] with `extra(t)` s/d more rate at each time `t`.
pub(super) fn synthetic_varying(
    seconds: f64,
    rate: f64,
    extra: impl Fn(f64) -> f64,
) -> TimegrapherApp {
    synthetic_swinging(seconds, rate, |_| 280.0, extra)
}

/// [`synthetic_varying`] with the amplitude `amp(t)` degrees at each time
/// `t`.
pub(super) fn synthetic_swinging(
    seconds: f64,
    rate: f64,
    amp: impl Fn(f64) -> f64,
    extra: impl Fn(f64) -> f64,
) -> TimegrapherApp {
    synthetic_set(seconds, rate, None, amp, extra)
}

/// [`synthetic_swinging`] heard with the beat rate set to `bph`, or on
/// Auto with none: a set rate is read against however far the watch is
/// from it, where Auto past 1000 s/d gives no rate (#2223).
pub(super) fn synthetic_set(
    seconds: f64,
    rate: f64,
    bph: Option<u32>,
    amp: impl Fn(f64) -> f64,
    extra: impl Fn(f64) -> f64,
) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = bph;
    app.reset_session(48000, "syn".into());
    let cfg = SynthConfig {
        duration_s: seconds,
        rate_s_per_day: rate,
        ..Default::default()
    };
    let audio = generate(&cfg, amp, extra);
    let live = app.bench.recording.live.as_mut().unwrap();
    hear_all(live, &audio.samples);
    app.poll();
    // The charts read on what the take rests on now, as the frame reads
    // them: the engine's whole run of readings, read once (#2442).
    app.refresh_trend();
    assert_eq!(app.bench.results.trend_key, app.trend_now(), "read once");
    app
}

pub(super) fn screen() -> egui::RawInput {
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            Vec2::new(1280.0, 820.0),
        )),
        ..Default::default()
    }
}

/// Every piece of text a frame painted.
pub(super) fn painted_text(out: &egui::FullOutput) -> String {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A context with the app's fonts and styles, as the window has.
pub(super) fn themed() -> egui::Context {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    ctx
}

/// Draw `n` frames of the whole window.
pub(super) fn frames(app: &mut TimegrapherApp, ctx: &egui::Context, n: usize) {
    for _ in 0..n {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1280.0, 820.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.panels(ctx));
    }
}

pub(super) fn save_failure_fixture(name: &str) -> (TimegrapherApp, PathBuf) {
    let base =
        std::env::temp_dir().join(format!("tg-app-save-failure-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    app.bench.session.recorder =
        Some(Recorder::start(&base.join("live"), app.info("test", 48000, 16)).unwrap());
    append_save_test_second(&mut app, 1);
    (app, base)
}

pub(super) fn append_save_test_second(app: &mut TimegrapherApp, at: u64) {
    let block = timegrapher_core::capture::Block {
        samples: vec![0.0; 48000],
        at: std::time::UNIX_EPOCH + std::time::Duration::from_secs(at),
    };
    app.bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .write(&block)
        .unwrap();
    for samples in block.samples.chunks(960) {
        app.bench.recording.live.as_mut().unwrap().push(samples);
    }
}

// Replay supplies a real Capture without opening hardware. Its tiny file
// has no samples; replace only its public receiver with a controlled queue.
pub(super) fn queued_capture(
    app: &mut TimegrapherApp,
    base: &Path,
) -> std::sync::mpsc::Sender<Event> {
    let (capture, tx) = quiet_input(base);
    app.bench.recording.capture = Some(capture);
    app.bench.recording.opened_at = Instant::now();
    tx
}

/// An input as a microphone's, from an empty file under `base`: what it
/// hears is what the test sends.
pub(super) fn quiet_input(base: &Path) -> (Capture, std::sync::mpsc::Sender<Event>) {
    std::fs::create_dir_all(base).unwrap();
    let path = base.join("empty-input.wav");
    hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap()
    .finalize()
    .unwrap();
    let mut capture = capture::replay_file(&path).unwrap();
    // End is sent after audio::stream closes the input. Wait before
    // replacing rx so Windows cleanup cannot race that reader thread.
    assert!(matches!(
        capture
            .rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap(),
        Event::End
    ));
    let (tx, rx) = std::sync::mpsc::channel();
    capture.rx = rx;
    capture.is_file = false;
    (capture, tx)
}

/// A recording of `seconds` written to `dir/name`, opened and analysed
/// whole in a new app.
pub(super) fn opened_recording(dir: &Path, name: &str, seconds: f64) -> TimegrapherApp {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    if !path.exists() {
        let cfg = SynthConfig {
            duration_s: seconds,
            ..Default::default()
        };
        let audio = generate(&cfg, |_| 280.0, |_| 0.0);
        timegrapher_core::audio::write_wav(&path, &audio).unwrap();
    }
    reopened(&path)
}

pub(super) fn reopened(path: &Path) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.start_batch(path);
    let t = Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
    app
}

/// The text drawn by `draw` with the pointer still on the middle of the
/// first text that reads `words`: what it says on hover is in it.
pub(super) fn painted_over(words: &str, mut draw: impl FnMut(&egui::Context)) -> String {
    let ctx = themed();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let mut at = None;
    let mut text = String::new();
    for _ in 0..6 {
        let input = egui::RawInput {
            events: at.map(egui::Event::PointerMoved).into_iter().collect(),
            ..screen()
        };
        let out = ctx.run(input, |ctx| draw(ctx));
        at = at.or_else(|| {
            out.shapes.iter().find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == words => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
        });
        text = painted_text(&out);
    }
    assert!(at.is_some(), "{words} not drawn: {text}");
    text
}
