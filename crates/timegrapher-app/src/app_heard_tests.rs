//! The beat rate heard under the Rate figure (#2223, Hugh 124 and Norm
//! 149): where a rate is set, the line `Heard 17570 bph · −430 bph`, its
//! short form, or in the figure's hover, by the card's room.

use super::readouts_tests::cards_text;
use super::tests::themed;
use super::whole_tests::{opened_take, stopped_listened};
use super::*;
use timegrapher_core::figure_text::{heard_hover_text, heard_line_short, heard_line_text};
use timegrapher_core::synth::{generate, SynthConfig};

/// A balance beating `sound` bph, `seconds` long, heard with the beat
/// rate set to `set`, or on Auto with none, and `rate` s/d off `sound`.
pub(super) fn balance(sound: u32, rate: f64, set: Option<u32>, seconds: f64) -> TimegrapherApp {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = set;
    app.reset_session(48000, "syn".into());
    let cfg = SynthConfig {
        bph: sound,
        duration_s: seconds,
        rate_s_per_day: rate,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        live.push(b);
    }
    app.poll();
    app.refresh_trend();
    app
}

/// Each text drawn on the bench `w` wide, with where it is, after
/// `pointer` (if any) has rested on a spot.
pub(super) fn drawn(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    w: f32,
    pointer: Option<egui::Pos2>,
) -> Vec<(String, egui::Rect)> {
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    app.bench.panes_view.readings_pinned = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, 800.0));
    let mut out = None;
    for pass in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events: pointer
                .filter(|_| pass > 0)
                .map(egui::Event::PointerMoved)
                .into_iter()
                .collect(),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.expect("drawn");
    // For the PR's pictures: each window drawn with nothing hovered.
    if let (Ok(d), None) = (std::env::var("SHOT_DIR"), pointer) {
        let svg = crate::export::svg(&out.shapes, screen, ctx.style().visuals.window_fill);
        let name = app.bench.take.bph.map_or("auto".into(), |b| b.to_string());
        std::fs::write(format!("{d}/heard-{name}-{w}.svg"), svg).unwrap();
    }
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some((
                t.galley.text().to_string(),
                t.galley.rect.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// Whether `text` is drawn whole, as one shape.
fn shows(texts: &[(String, egui::Rect)], text: &str) -> bool {
    texts.iter().any(|t| t.0 == text)
}

/// Every text drawn, a line each.
fn all(texts: &[(String, egui::Rect)]) -> String {
    texts
        .iter()
        .map(|t| t.0.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The Rate figure's spot on the bench: where its figure is drawn.
fn rate_figure_at(texts: &[(String, egui::Rect)], r: &LiveReading) -> egui::Pos2 {
    let fig = readouts::rate_figure(r).expect("a rate");
    let fig = timegrapher_core::figure_text::true_minus(&fig);
    texts
        .iter()
        .find(|t| t.0 == fig)
        .unwrap_or_else(|| panic!("{fig} drawn in {}", all(texts)))
        .1
        .center()
}

/// A balance at 17,570 set to 18,000: at 2560 and 1920 the whole line,
/// at 1100 its short form, and at 1000 and 800 none, its hover in the
/// Rate figure's hover (Hugh 124 on #2223). Each string whole, and the hover whole: the ±
/// by the one ± rule, the percent from the unrounded heard rate.
#[test]
fn the_heard_line_shows_by_the_cards_room() {
    let mut app = balance(17_570, 0.0, Some(18_000), 60.0);
    let r = app.reading().expect("a reading");
    let m = r.measured().expect("a beat rate heard");
    assert_eq!(m.whole(), 17_570.0, "{m:?}");
    let hover = heard_hover_text(&m, 18_000);
    let pm = if r.rate_error_s_per_day.is_some() {
        " ± 1"
    } else {
        ""
    };
    assert_eq!(
        hover,
        format!(
            "Beat rate heard: 17570{pm} bph, from the same beats as the rate. \
             430 bph below the 18000 bph set (2.4%)."
        )
    );
    let ctx = themed();
    let whole = "Heard 17570 bph · \u{2212}430 bph";
    let short = "Heard 17570 bph";
    for w in [2560.0, 1920.0] {
        let texts = drawn(&mut app, &ctx, w, None);
        assert!(shows(&texts, whole), "{w}: {}", all(&texts));
        let at = texts.iter().find(|t| t.0 == whole).expect("drawn").1;
        // Under the figure, clear of it.
        let fig = timegrapher_core::figure_text::true_minus(&readouts::rate_figure(&r).unwrap());
        let fig = texts.iter().find(|t| t.0 == fig).expect("the figure").1;
        assert!(at.top() >= fig.bottom() - 2.0, "{w}: {at:?} under {fig:?}");
        assert!(!at.intersects(fig.shrink(2.0)), "{w}: {at:?} on {fig:?}");
        assert!(
            (at.left() - fig.left()).abs() < 1.0,
            "{w}: under it, {at:?} {fig:?}"
        );
        let shown = drawn(&mut app, &ctx, w, Some(at.center()));
        assert!(shows(&shown, &hover), "{w}: its hover: {}", all(&shown));
    }
    // Narrower, the short form, at the same 11 pt: a 1100 pt window's
    // card has 122 pt for it.
    let texts = drawn(&mut app, &ctx, 1100.0, None);
    assert!(shows(&texts, short), "1100: {}", all(&texts));
    assert!(!shows(&texts, whole), "1100: {}", all(&texts));
    // At 1000 (88.7 pt for a 93.5 pt short form) and 800 no form fits:
    // never a smaller font, so the hover takes it, first in the
    // figure's hover, its usual lines after it (Hugh 124's HOLD on #2941).
    for w in [1000.0, 800.0] {
        let texts = drawn(&mut app, &ctx, w, None);
        assert!(
            !texts.iter().any(|t| t.0.starts_with("Heard ")),
            "{w}: {}",
            all(&texts)
        );
        let at = rate_figure_at(&texts, &r);
        let shown = drawn(&mut app, &ctx, w, Some(at));
        let tip = shown
            .iter()
            .find(|t| t.0.starts_with(&hover))
            .unwrap_or_else(|| panic!("{w}: the figure's hover starts with it: {}", all(&shown)));
        let behind = app.rate_beats_behind(Some(&r));
        assert!(!behind.is_empty());
        assert!(
            tip.0.starts_with(&format!("{hover}\n\n")) && tip.0.contains(behind.trim_start()),
            "{w}: {}",
            tip.0
        );
    }
}

/// The heard line is drawn only at its one size, 11 pt, at every width:
/// never a smaller font to fit (Hugh 124 on #2941).
#[test]
fn the_heard_line_is_never_made_smaller() {
    let mut app = balance(17_570, 0.0, Some(18_000), 60.0);
    let ctx = themed();
    let mut drawn_at = 0;
    for w in [2560.0, 1920.0, 1400.0, 1200.0, 1100.0, 1000.0, 900.0, 800.0] {
        let sizes = heard_sizes(&mut app, &ctx, w);
        assert!(sizes.iter().all(|s| *s == 11.0), "{w}: {sizes:?}");
        drawn_at += usize::from(!sizes.is_empty());
    }
    assert!(drawn_at >= 4, "{drawn_at}");
}

/// The font sizes the heard line is drawn at, `w` wide.
fn heard_sizes(app: &mut TimegrapherApp, ctx: &egui::Context, w: f32) -> Vec<f32> {
    app.bench.panes_view.readings_pinned = true;
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, 800.0));
    let mut out = None;
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    out.expect("drawn")
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with("Heard ") => {
                t.galley.job.sections.first().map(|s| s.format.font_id.size)
            }
            _ => None,
        })
        .collect()
}

/// No heard line on Auto, where the Beat Rate box gives the rate found
/// or heard, and none before a reading: nothing is filled in (Hugh 124
/// and Norm 149 on #2223).
#[test]
fn no_heard_line_on_auto_or_before_a_reading() {
    let ctx = themed();
    for (sound, set, seconds) in [
        (17_570, None, 60.0),
        (28_800, None, 60.0),
        (17_570, Some(18_000), 5.0),
    ] {
        let mut app = balance(sound, 0.0, set, seconds);
        for w in [2560.0, 1000.0] {
            let texts = drawn(&mut app, &ctx, w, None);
            assert!(
                !texts.iter().any(|t| t.0.starts_with("Heard ")),
                "{sound} at {set:?} over {seconds} s, {w}: {}",
                all(&texts)
            );
        }
    }
}

/// Norm 149's rows that give a rate (#2223), through the Rate card at
/// 2560: the line gives the whole heard rate and its offset, and where
/// the set rate disagrees, the chip names the same number.
#[test]
fn the_heard_line_and_the_chip_give_one_number() {
    let ctx = themed();
    for (sound, rate, set, heard, offset, chip) in [
        (17_570, 0.0, 18_000, 17_570, "\u{2212}430", true),
        (17_570, 0.0, 17_570, 17_570, "0", false),
        (17_570, 0.0, 17_571, 17_570, "\u{2212}1", false),
        (18_000, 0.0, 17_570, 18_000, "+430", true),
        (28_800, 2.0, 28_800, 28_801, "+1", false),
        (28_800, -2.0, 28_800, 28_799, "\u{2212}1", false),
        (28_800, -2174.0, 28_800, 28_075, "\u{2212}725", true),
    ] {
        let mut app = balance(sound, rate, Some(set), 60.0);
        let r = app.reading().expect("a reading");
        let texts = drawn(&mut app, &ctx, 2560.0, None);
        let line = format!("Heard {heard} bph · {offset} bph");
        assert!(
            shows(&texts, &line),
            "{sound} {rate:+} at {set}: {line} in {}",
            all(&texts)
        );
        let named = r.caveats.iter().find_map(|c| match c {
            Caveat::SetRateDisagrees { heard } => Some(*heard),
            _ => None,
        });
        assert_eq!(named, chip.then_some(heard), "{sound} at {set}: {r:?}");
        if chip {
            let words = format!("{heard} bph Heard");
            assert!(
                texts.iter().any(|t| t.0.contains(&words)),
                "{sound} at {set}: the chip {words} in {}",
                all(&texts)
            );
        }
    }
}

/// A typed 17,570 on a 17,570 balance reads 0.0 s/d and `· 0 bph`, and
/// set to 18,000 the same sound reads `· −430 bph` (Hugh 124, test 3).
#[test]
fn a_balance_at_its_own_rate_reads_none_off() {
    let ctx = themed();
    let mut app = balance(17_570, 0.0, Some(17_570), 60.0);
    let r = app.reading().expect("a reading");
    let rate = r.rate_s_per_day.expect("a rate");
    assert!(rate.abs() < 0.05, "{rate}");
    let texts = drawn(&mut app, &ctx, 2560.0, None);
    assert!(shows(&texts, "Heard 17570 bph · 0 bph"), "{}", all(&texts));
    let m = r.measured().expect("heard");
    assert_eq!(
        heard_hover_text(&m, 17_570),
        format!(
            "Beat rate heard: {}, from the same beats as the rate.",
            match r.rate_error_s_per_day {
                Some(_) => "17570 ± 1 bph",
                None => "17570 bph",
            }
        )
    );
}

/// With a clock correction, the heard rate is read from the corrected
/// rate the figure shows (Norm 149 on #2223, point 1: one clock), not
/// the rate on the card's clock.
#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "a test's clock fixture, not a take being opened"
)]
fn the_heard_line_is_on_the_figures_clock() {
    let ctx = themed();
    let mut app = balance(17_570, 0.0, Some(18_000), 60.0);
    let card = app.reading().and_then(|r| r.measured()).expect("heard");
    // 500 ppm: about 9 bph at 18,000.
    app.put_take_clock(
        Some(timegrapher_core::clock::ClockFit::fixed(500.0, 60.0)),
        Some("test".into()),
    );
    let r = app.reading().expect("a reading");
    let m = r.measured().expect("heard");
    assert!((m.whole() - card.whole()).abs() >= 5.0, "{m:?} {card:?}");
    let texts = drawn(&mut app, &ctx, 2560.0, None);
    let line = timegrapher_core::figure_text::true_minus(&heard_line_text(&m, 18_000));
    assert!(shows(&texts, &line), "{line}: {}", all(&texts));
    assert_eq!(heard_line_short(&m), format!("Heard {} bph", m.whole()));
}

/// A take of a 17,570 balance opened set to 18,000: the Rate figure's
/// hover gives the beat rate heard once, in the heard line's words, not
/// again as the whole take's "differs from the … heard"; the status bar
/// chip keeps it (Walter 162 and Hugh 124 on #2941).
#[test]
fn the_rate_hover_gives_the_heard_rate_once() {
    let base = std::env::temp_dir().join(format!("tg-heard-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 17_570,
        duration_s: 60.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    timegrapher_core::audio::write_wav(&base.join("off.wav"), &audio).unwrap();
    std::fs::write(
        base.join("session.toml"),
        "bph = 18000\n\n[[recording]]\nfile = 'off.wav'\nposition = 'DU'\n",
    )
    .unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.open_recording(&base, false);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
    }
    assert!(app.bench.recording.batch.is_none(), "{:?}", app.message);
    let w = app.whole_take().expect("the whole take");
    let heard =
        w.m.caveats
            .iter()
            .find_map(|c| match c {
                Caveat::SetRateDisagrees { heard } => Some(*heard),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the whole take hears another rate: {:?}", w.m.caveats));
    let differs = Caveat::SetRateDisagrees { heard }
        .long(None)
        .expect("its words");
    assert!(differs.contains("differs"), "{differs}");
    let r = app.card_reading().expect("a reading");
    let behind = app.rate_beats_behind(Some(&r));
    assert!(!behind.is_empty());
    let ctx = themed();
    for w in [1920.0, 800.0] {
        let texts = drawn(&mut app, &ctx, w, None);
        let at = rate_figure_at(&texts, &r);
        let shown = drawn(&mut app, &ctx, w, Some(at));
        let tip = shown
            .iter()
            .find(|t| t.0.contains(behind.trim_start()))
            .unwrap_or_else(|| panic!("{w}: a hover: {}", all(&shown)));
        assert!(!tip.0.contains(&differs), "{w}: {}", tip.0);
        assert!(
            shown
                .iter()
                .any(|t| t.0.contains(&format!("{heard} bph Heard"))),
            "{w}: the chip stays: {}",
            all(&shown)
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch running down at a set rate: the line and the chip give one
/// beat rate heard at each Average Over, though it moves from the lock's
/// (Norm 149 and Vernon 190 on #2941).
#[test]
fn a_drifting_watchs_line_and_chip_give_one_number() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.bph = Some(28_800);
    app.reset_session(48000, "syn".into());
    let cfg = SynthConfig {
        duration_s: 90.0,
        rate_s_per_day: -2174.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |t| -10.0 * t);
    let live = app.bench.recording.live.as_mut().unwrap();
    for b in audio.samples.chunks(960) {
        live.push(b);
    }
    app.poll();
    app.refresh_trend();
    let base = std::env::temp_dir().join(format!("tg-drifting-line-{}", std::process::id()));
    let _tx = super::tests::queued_capture(&mut app, &base);
    let ctx = themed();
    for average in [10.0, 60.0] {
        app.bench.take.average_s = average;
        let r = app.reading().expect("a reading");
        let m = r.measured().expect("heard");
        let named = r.caveats.iter().find_map(|c| match c {
            Caveat::SetRateDisagrees { heard } => Some(f64::from(*heard)),
            _ => None,
        });
        assert_eq!(named, Some(m.whole()), "{average} s: {r:?}");
        // Listening, its rate is read, so its figures stay (Vernon 412 on
        // #4069).
        assert!(app.running() && r.rate_s_per_day.is_some());
        assert_eq!(app.cards_unheard(), None, "{average} s: its figures stay");
        let texts = drawn(&mut app, &ctx, 2560.0, None);
        let line = timegrapher_core::figure_text::true_minus(&heard_line_text(&m, 28_800));
        assert!(
            shows(&texts, &line),
            "{average} s: {line} in {}",
            all(&texts)
        );
        let chip = format!("{} bph Heard", m.whole());
        assert!(
            texts.iter().any(|t| t.0.contains(&chip)),
            "{average} s: {chip} in {}",
            all(&texts)
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The hover's advice, followed in the take `app`, reads it: its
/// beat rate set to the one heard (Norm 263 on #3725), or to Auto, which
/// hears it (#3741). Returns the cards' figures.
fn reads_once_set_to(app: &mut TimegrapherApp, bph: Option<u32>) -> [Option<f64>; 3] {
    app.put_masked(Vec::new());
    app.change_bph(bph);
    app.poll_stop_read();
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() || app.stop_read_waits().is_some() {
        app.poll();
        app.poll_stop_read();
        assert!(t.elapsed().as_secs() < 120, "still being read");
    }
    assert!(app.whole_take().is_some_and(|w| w.m.watch_heard));
    let r = app.card_reading().expect("a reading");
    let rate = r.rate_s_per_day.expect("a rate");
    assert!((rate - 5.0).abs() < 0.1, "{r:?}");
    assert_eq!(app.cards_unheard(), None);
    assert_eq!((app.bench.take.bph, r.bph), (bph, Some(28_800)));
    [r.rate_s_per_day, r.amplitude_deg, r.beat_error_ms]
}

/// Auto picked on one take of a watch is no pick for its next one opened:
/// with a calibre and no beat rate in its session file, that is read at the
/// calibre's (Vernon 407 on #3741). `take` keeps 18,000.
fn auto_ends_with_its_take(base: &Path, take: &Path) {
    let mut lib = library::Library::create(&base.join("Timegrapher Data")).unwrap();
    let dir = lib.add(&library::Watch::new("Two Takes")).unwrap();
    let id = lib.find("Two Takes").unwrap().watch.id.clone();
    drop(lib);
    let (first, next) = (dir.join("takes/first"), dir.join("takes/next"));
    std::fs::create_dir_all(&next).unwrap();
    for f in std::fs::read_dir(take).unwrap().flatten() {
        if f.path().is_file() {
            std::fs::copy(f.path(), next.join(f.file_name())).unwrap();
        }
    }
    timegrapher_core::recorder::rename_settled(take, &first).unwrap();
    let kept = "calibre = 'Test 18'\n\n[[recording]]\nfile = '.'\nposition = 'DU'\nsettle_s = 0\n";
    std::fs::write(next.join("session.toml"), kept).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.cal
        .user
        .custom
        .push(timegrapher_core::calibre_store::CustomCalibre {
            name: "Test 18".into(),
            maker: None,
            aliases: Vec::new(),
            bph: Some(18_000),
            lift_angle_deg: None,
            escape_teeth: None,
            escapement: None,
            wheels: Vec::new(),
            notes: None,
        });
    app.use_library(Some(base.join("Timegrapher Data")));
    app.pick_watch(&id);
    let opened = |app: &mut TimegrapherApp, take: &Path| {
        app.open_recording(take, false);
        let t = std::time::Instant::now();
        while app.bench.recording.batch.is_some() {
            app.poll();
            assert!(t.elapsed().as_secs() < 120, "still opening");
        }
        assert!(app.whole_take().is_some(), "{:?}", app.message);
        assert!(app.card_watch().is_some());
        app.card_reading().and_then(|r| r.bph)
    };
    assert_eq!(opened(&mut app, &first), Some(18_000));
    reads_once_set_to(&mut app, None);
    assert_eq!(opened(&mut app, &next), Some(18_000));
    assert_eq!(app.bench.take.calibre, "Test 18");
}

/// A 28,800 watch listened to at 18,000 set, then stopped, then opened:
/// at every average the status bar names 28800 bph as listening did, and
/// where the cards and the strip have no figure they say what was heard, not
/// that no beats were heard nor any regular one. Set to
/// its own rate, the same take says none of it (#3566).
#[test]
fn a_take_set_to_another_rate_names_the_watchs_once_stopped_and_opened() {
    use timegrapher_core::measure::Wait;
    use timegrapher_core::synth::{generate, SynthConfig};
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-other-rate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 60.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let stopped = stopped_listened(&base, &audio, |a| a.put_bph(Some(18_000)));
    // Saved, its session file keeps the rate set (#3741).
    let kept = "bph = 18000\n\n[[recording]]\nfile = '.'\nposition = 'DU'\nsettle_s = 0\n";
    let recorder = stopped.bench.session.recorder.as_ref();
    let take = recorder.unwrap().dir().to_path_buf();
    std::fs::write(take.join("session.toml"), kept).unwrap();
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.put_bph(Some(18_000));
    opened.bench.recording.input = Input::File;
    opened.bench.recording.file_path = base.join("live").display().to_string();
    opened.open_recording(&base.join("live"), false);
    let t = std::time::Instant::now();
    while opened.bench.recording.batch.is_some() {
        opened.poll();
        assert!(t.elapsed().as_secs() < 120, "still opening");
    }
    let other = Wait::OtherRate {
        heard: 28_800,
        read_at: 18_000,
    };
    let words = (other.title(), other.text());
    for (what, mut app) in [("stopped", stopped), ("opened", opened)] {
        let mut without = 0;
        for average in timegrapher_core::live::AVERAGES {
            app.bench.take.average_s = average;
            assert!(app.whole_take().is_some(), "{what}");
            let at = format!("{what} at {average} s");
            let limits = app.status_limits();
            assert!(
                limits.iter().any(|(short, _)| short == "28800 bph heard"),
                "{at}: {limits:?}"
            );
            let r = app.card_reading().expect("a reading");
            let text = cards_text(&app, &ctx);
            assert!(!text.contains("No Beats"), "{at}: {text}");
            assert!(!text.contains("No Regular"), "{at}: {text}");
            if r.watch_heard {
                continue;
            }
            without += 1;
            assert_eq!(app.cards_unheard(), Some(words.clone()), "{at}: {r:?}");
            // On two lines where the card is too narrow for one.
            let title = text.replace('\n', " ").matches(&*words.0).count();
            assert_eq!(title, 3, "{at}: {text}");
            let strip = app.no_watch_words(Some(&r));
            assert_eq!(strip, (words.0.clone(), words.1.clone(), None), "{at}");
        }
        assert!(without > 0, "{what}: figures at every average");
        // Its last seconds masked, no card says no regular beat either.
        let end = app.strip_end_s();
        app.put_masked(vec![(end - 5.0, end + 1.0)]);
        assert!(app.whole_take().is_some(), "{what}");
        let said = app.cards_unheard().map(|w| w.0);
        let fine = [Wait::Masked.title(), words.0.clone()];
        assert!(said.iter().all(|s| fine.contains(s)), "{what}: {said:?}");
        if what == "opened" {
            // On Auto, set to the rate heard, and on Auto again: one reading.
            let auto = reads_once_set_to(&mut app, None);
            assert_eq!(reads_once_set_to(&mut app, Some(28_800)), auto);
            assert_eq!(reads_once_set_to(&mut app, None), auto);
            auto_ends_with_its_take(&base, &take);
        } else {
            reads_once_set_to(&mut app, Some(28_800));
        }
    }
    // At 19,800, two thirds of its rate, the whole take is no watch at that
    // rate either, and the cards name its own (#4345).
    let near = stopped_listened(&base.join("near"), &audio, |a| a.put_bph(Some(19_800)));
    assert!(!near.whole_take().unwrap().m.watch_heard);
    let said = near.cards_unheard().map(|w| w.0);
    assert_eq!(said.as_deref(), Some("28800 bph Heard"));
    let right = stopped_listened(&base.join("right"), &audio, |a| a.put_bph(Some(28_800)));
    assert!(right.whole_take().is_some());
    assert_eq!(right.cards_unheard(), None);
    assert!(!(right.status_limits().iter()).any(|(short, _)| short.contains("heard")));
    let _ = std::fs::remove_dir_all(base);
}

/// In the window, the rate heard is listened for in the background: the
/// cards say Analysing meanwhile, then the rate heard, and a lift angle
/// typed doesn't listen again. A take whose sound is gone, or with no
/// watch at any rate, says no beats were heard or none regular (#3566).
#[test]
fn the_window_says_analysing_until_the_other_rate_is_heard() {
    use timegrapher_core::measure::Wait;
    let ctx = themed();
    let base = std::env::temp_dir().join(format!("tg-other-shown-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 60.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = stopped_listened(&base, &audio, |a| a.put_bph(Some(18_000)));
    let words = |a: &TimegrapherApp| a.cards_unheard().map(|w| w.0);
    // An average over which the cards have no figures.
    let unheard = timegrapher_core::live::AVERAGES.into_iter().find(|&s| {
        app.bench.take.average_s = s;
        words(&app).is_some()
    });
    assert!(unheard.is_some());
    // The whole reading first, then the listening.
    let until = |a: &TimegrapherApp| {
        let t = std::time::Instant::now();
        while a.whole_take_shown(&ctx).is_none() || a.other_rate_wanted().is_some() {
            if a.other_rate_wanted().is_some() {
                assert_eq!(words(a), Some(Wait::Analysing.title()));
            }
            assert!(t.elapsed().as_secs() < 120, "still listening");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    until(&app);
    assert!(!app.whole_take().unwrap().m.watch_heard);
    let set = Some("28800 bph Heard".to_string());
    assert_eq!(words(&app), set);
    app.put_lift(app.bench.take.lift_deg + 2.0);
    app.poll_stop_read();
    assert!(app.whole_take_shown(&ctx).is_none(), "read again");
    let t = std::time::Instant::now();
    while app.whole_take_shown(&ctx).is_none() {
        assert!(t.elapsed().as_secs() < 120, "still reading");
    }
    assert!(app.other_rate_wanted().is_none(), "not listened to again");
    assert_eq!(words(&app), set);

    let fine = ["No Beats Heard", "No Regular Beat"];
    let gone = base.join("gone");
    let mut app = stopped_listened(&gone, &audio, |a| a.put_bph(Some(18_000)));
    app.bench.take.average_s = unheard.unwrap();
    let files = app.bench.session.recorder.as_ref().unwrap().segment_paths();
    // The sound is kept as FLAC in the background, its WAV deleted last: a
    // folder can't be deleted while a file lands in it (#4521).
    let (wav, t) = (files[0].with_extension("wav"), std::time::Instant::now());
    while wav.exists() {
        assert!(t.elapsed().as_secs() < 120, "still kept as FLAC");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    std::fs::remove_dir_all(files[0].parent().unwrap()).unwrap();
    until(&app);
    assert!(words(&app).is_some_and(|w| fine.contains(&w.as_str())));

    let mut at = 1u32;
    for x in &mut audio.samples {
        at = at.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *x = (f64::from(at) / f64::from(u32::MAX) - 0.5) as f32 * 0.02;
    }
    let app = stopped_listened(&base.join("noise"), &audio, |a| a.put_bph(Some(18_000)));
    until(&app);
    let said = words(&app);
    assert!(
        said.as_deref().is_some_and(|w| fine.contains(&w)),
        "{said:?}"
    );
    let _ = std::fs::remove_dir_all(base);
}

/// Noise with no watch in it, its beat rate left on Auto, has no limits
/// said of its readings: the cards show none, and no share of a watch's
/// beats is found in it (#2968).
#[test]
fn noise_with_no_watch_says_nothing_of_beats_found() {
    let base = folder("noise-no-share");
    let mut audio = a_minute_at_28_800();
    let mut at = 1u32;
    for x in &mut audio.samples {
        at = at.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *x = (f64::from(at) / f64::from(u32::MAX) - 0.5) as f32 * 0.02;
    }
    let mut app = stopped_listened(&base, &audio, |_| ());
    let mut short = 0;
    for average_s in timegrapher_core::live::AVERAGES {
        app.bench.take.average_s = average_s;
        let r = app.shown_on_cards().expect("a reading");
        assert!(!r.watch_heard && r.bph.is_none(), "{average_s}: {r:?}");
        short += usize::from((r.caveats.iter()).any(|c| matches!(c, Caveat::BeatsMissing { .. })));
        assert_eq!(app.status_limits(), [], "{average_s}");
    }
    assert!(short > 0, "no reading counts its beats");
    let _ = std::fs::remove_dir_all(base);
}

/// Another watch heard in a stretch masked, or between the take's own
/// stretches (another position), is not the one named (#3566).
#[test]
fn the_other_rate_is_not_heard_in_what_the_take_leaves_out() {
    use timegrapher_core::audio::write_wav;
    let file = std::env::temp_dir().join(format!("tg-left-out-{}.wav", std::process::id()));
    let of = |bph, duration_s| {
        let cfg = SynthConfig {
            bph,
            duration_s,
            ..Default::default()
        };
        generate(&cfg, |_| 280.0, |_| 0.0)
    };
    let mut audio = of(28_800, 15.0);
    audio.samples.extend(of(21_600, 35.0).samples);
    audio.samples.extend(of(28_800, 10.0).samples);
    write_wav(&file, &audio).unwrap();
    let heard = |spans: &[(f64, f64)], masked: &[(f64, f64)]| {
        super::take_reads::listen_for_rate(OtherRateKey {
            files: vec![file.clone()],
            spans: spans.to_vec(),
            masked: masked.to_vec(),
            bph: 18_000,
            usb_whine: Default::default(),
        })
    };
    let whole = heard(&[(0.0, 60.0)], &[]);
    assert_ne!(whole, Some(28_800), "the other watch is heard longest");
    assert_eq!(heard(&[(0.0, 60.0)], &[(15.0, 50.0)]), Some(28_800));
    assert_eq!(heard(&[(0.0, 15.0), (50.0, 60.0)], &[]), Some(28_800));
    let _ = std::fs::remove_file(file);
}

/// 60 s of a 28,800 watch.
fn a_minute_at_28_800() -> timegrapher_core::audio::Audio {
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 60.0,
        ..Default::default()
    };
    generate(&cfg, |_| 280.0, |_| 0.0)
}

/// An empty folder for the test `name`.
fn folder(name: &str) -> std::path::PathBuf {
    let base = std::env::temp_dir().join(format!("tg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

/// What is listened for another rate is the take on show's: its stretches,
/// its masks and its USB whine filter, not the time between or under them
/// (Vernon 407 on #3725).
#[test]
fn the_other_rate_is_listened_for_as_the_take_is_read() {
    use timegrapher_core::whine::UsbWhine;
    let base = folder("listened-as-read");
    let mut app = stopped_listened(&base, &a_minute_at_28_800(), |a| {
        a.put_bph(Some(18_000));
        a.bench.take.usb_whine = UsbWhine::V2;
    });
    app.mask(5.0, 8.0);
    app.bench.take.brush = Some(Position::DialDown);
    app.paint_position(35.0, 45.0);
    app.poll_stop_read();
    app.whole_take();
    // Not yet listened to.
    *app.bench.results.other_rate.borrow_mut() = None;
    let (key, _) = app.other_rate_wanted().expect("a rate to listen for");
    assert_eq!((key.bph, key.usb_whine), (18_000, UsbWhine::V2));
    let near = |got: &[(f64, f64)], want: &[(f64, f64)]| {
        let close =
            |(g, w): (&(f64, f64), &(f64, f64))| (g.0 - w.0).abs() < 1.5 && (g.1 - w.1).abs() < 1.5;
        assert_eq!(got.len(), want.len(), "{got:?}");
        assert!(got.iter().zip(want).all(close), "{got:?}");
    };
    near(&key.masked, &[(5.0, 8.0)]);
    near(&key.spans, &[(0.0, 35.0), (45.0, 60.0)]);
    let _ = std::fs::remove_dir_all(base);
}

/// A take whose whole reading names another watch's part already (#3450)
/// and hears none at the rate set, that one's own watch masked, isn't
/// listened to for a rate again, and its cards name the other's part
/// (Vernon 407 on #3725).
#[test]
fn a_take_naming_another_watchs_part_is_not_listened_to_again() {
    use timegrapher_core::measure::Wait;
    let ctx = themed();
    let base = folder("part-named");
    let watch = |bph, duration_s, gain: f64| {
        let mut cfg = SynthConfig {
            bph,
            duration_s,
            snr_db: 20.0,
            ..Default::default()
        };
        cfg.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&cfg, |_| 270.0, |_| 0.0)
    };
    let mut audio = watch(28_800, 30.0, 1.0);
    audio.samples.extend(watch(21_600, 20.0, 0.0).samples);
    audio.samples.extend(watch(21_600, 40.0, 1.0).samples);
    let mut app = stopped_listened(&base, &audio, |a| a.put_bph(Some(21_600)));
    app.mask(48.0, 90.0);
    app.poll_stop_read();
    app.whole_take();
    *app.bench.results.other_rate.borrow_mut() = None;
    let m = app.whole_take_shown(&ctx).expect("the whole take").m;
    let named = |c: &Caveat| matches!(c, Caveat::OtherRateHeard { heard: 28_800, .. });
    assert!(!m.watch_heard && m.caveats.iter().any(named), "{m:?}");
    assert!(app.other_rate_wanted().is_none());
    assert!(app.bench.results.other_rate_job.borrow().is_none());
    let part = Wait::OtherRate {
        heard: 28_800,
        read_at: 21_600,
    };
    for end in [10.0, 25.0] {
        app.bench.panes_view.strip_end = Some(end);
        assert_eq!(app.cards_unheard(), Some((part.title(), part.text())));
    }
    let _ = std::fs::remove_dir_all(base);
}

/// A take that hears a watch at the rate set, though far from it and named
/// at its own, says no beats were heard in a silence in it, not to set the
/// other (Vernon 407 on #3725).
#[test]
fn a_silence_in_a_take_that_hears_a_watch_names_no_rate() {
    let base = folder("silence-in-heard");
    let cfg = SynthConfig {
        bph: 18_000,
        rate_s_per_day: -2_059.0,
        duration_s: 60.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    audio.samples[..15 * 48_000].fill(0.0);
    let mut app = stopped_listened(&base, &audio, |a| a.put_bph(Some(18_000)));
    app.bench.take.average_s = 2.0;
    let m = app.whole_take().expect("the whole take").m;
    let named = |c: &Caveat| matches!(c, Caveat::SetRateDisagrees { .. });
    assert!(m.watch_heard && m.caveats.iter().any(named), "{m:?}");
    // Among its beats too the cards tell nobody to set the other.
    let said = app.cards_unheard().map(|w| w.0);
    assert!(!said.is_some_and(|w| w.ends_with("bph Heard")));
    app.bench.panes_view.strip_end = Some(12.0);
    let said = app.cards_unheard().map(|w| w.0);
    assert_eq!(said.as_deref(), Some("No Beats Heard"));
    let _ = std::fs::remove_dir_all(base);
}

/// Listening at a set 25,200 to a 28,800 watch, the cards name the rate
/// heard for as long as the status bar does, never a beat still being
/// found: the wait it says ends never (#4354).
#[test]
fn a_rate_named_while_listening_is_never_said_to_be_found() {
    use timegrapher_core::capture::{Block, Event};
    let base = std::env::temp_dir().join(format!("tg-rate-finding-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 60.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.put_bph(Some(25_200));
    app.reset_session(48000, "listening".into());
    app.bench.session.listen();
    let tx = super::tests::queued_capture(&mut app, &base);
    let mut finding = 0;
    let mut seen = std::collections::BTreeSet::new();
    for (k, samples) in audio.samples.chunks(48_000).enumerate() {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(3 + k as u64);
        let samples = samples.to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
        // Read here, not when a busy machine's background read ends.
        (app.bench.recording.live.as_mut().unwrap()).read_as_file_now();
        let named = app.status_limits();
        if named.iter().any(|(short, _)| short == "28800 bph heard") {
            finding += usize::from(app.card_reading().is_some_and(|r| r.finding_beat));
            seen.insert(app.cards_unheard().map(|w| w.0));
        }
    }
    assert!(finding > 0, "no beat said to be found");
    assert_eq!(Vec::from_iter(seen), [Some("28800 bph Heard".to_string())]);
    let _ = std::fs::remove_dir_all(base);
}

/// Listening to a watch whose Tock falls silent, the cards and the strip,
/// which goes on drawing the Tick's beats, say one side is heard, never to
/// wait for beats (#4355).
#[test]
fn one_side_alone_is_said_on_the_cards_and_the_strip() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.put_bph(Some(21_600));
    app.reset_session(48000, "listening".into());
    app.bench.session.listen();
    let heard = |gain: f64| {
        let mut watch = SynthConfig {
            bph: 21_600,
            duration_s: 70.0,
            ..Default::default()
        };
        watch.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&watch, |_| 280.0, |_| 0.0).samples
    };
    let (mut samples, hush) = (heard(1.0), heard(0.0));
    for i in 30 * 48_000..samples.len() {
        // The first beat falls at 0.05 s.
        if ((i as f64 / 48_000.0 - 0.05) * 6.0).round() % 2.0 != 0.0 {
            samples[i] = hush[i];
        }
    }
    let live = app.bench.recording.live.as_mut().unwrap();
    for block in samples.chunks(4_800) {
        live.push(block);
    }
    app.poll();
    let (title, hover) = app.cards_unheard().expect("no figures");
    assert_eq!(title, "Every 2nd Beat Heard");
    assert!(hover.contains("one side is too quiet to hear"), "{hover}");
    assert!(!app.no_watch_yet());
    let end = app.strip_end_s();
    let note = app.strip_note_shown(false, &[], false, end);
    assert_eq!(note.as_deref(), Some("Every 2nd Beat Heard."));
}

/// A take of a watch at the rate set, one side of it silent from start to
/// end, says that every second beat is heard, as listening does, on the
/// cards, the strip and the status bar, stopped and opened, never that the
/// watch beats at half the rate (#4472).
#[test]
fn a_take_with_one_side_silent_says_so_once_stopped_and_opened() {
    let base = folder("one-side-take");
    let watch = SynthConfig {
        bph: 28_800,
        duration_s: 60.0,
        odd_gains: Some([0.0; 3]),
        ..Default::default()
    };
    let audio = generate(&watch, |_| 280.0, |_| 0.0);
    let stopped = stopped_listened(&base, &audio, |a| a.put_bph(Some(28_800)));
    let kept = "bph = 28800\n\n[[recording]]\nfile = '.'\nposition = 'DU'\nsettle_s = 0\n";
    let take = stopped.bench.session.recorder.as_ref().unwrap().dir();
    std::fs::write(take.join("session.toml"), kept).unwrap();
    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.open_recording(&base.join("live"), false);
    let t = std::time::Instant::now();
    while opened.bench.recording.batch.is_some() {
        opened.poll();
        assert!(t.elapsed().as_secs() < 120, "still opening");
    }
    assert_eq!(opened.bench.take.bph, Some(28_800));
    for (what, app) in [("stopped", stopped), ("opened", opened)] {
        // As the window reads it.
        assert!(app.whole_take().is_some(), "{what}");
        let (title, hover) = app.cards_unheard().expect("no figures");
        assert_eq!(title, "Every 2nd Beat Heard", "{what}");
        assert!(hover.contains("one side is too quiet to hear"), "{hover}");
        let note = app.strip_note_shown(false, &[], false, app.strip_end_s());
        assert_eq!(note.as_deref(), Some("Every 2nd Beat Heard."), "{what}");
        let limits = app.status_limits();
        assert!(!limits.iter().any(|l| l.0.contains("bph")), "{limits:?}");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Listening with one side silent from the start, the rate guessed from the
/// other alone is not named beside the figures once both are heard: not in
/// the status bar, nor on the cards when a side falls silent again (#4424).
#[test]
fn a_side_back_leaves_no_other_rate_in_the_status_bar() {
    use timegrapher_core::capture::{Block, Event};
    let base = std::env::temp_dir().join(format!("tg-side-back-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let heard = |gain: f64| {
        let mut watch = SynthConfig {
            bph: 28_800,
            duration_s: 130.0,
            snr_db: 25.0,
            seed: 7,
            ..Default::default()
        };
        watch.sounds.iter_mut().for_each(|s| s.gain *= gain);
        generate(&watch, |_| 280.0, |_| 0.0).samples
    };
    let (mut samples, hush) = (heard(1.0), heard(0.0));
    for i in (0..60 * 48_000).chain(100 * 48_000..samples.len()) {
        // The first beat falls at 0.05 s.
        if ((i as f64 / 48_000.0 - 0.05) * 8.0).round() % 2.0 != 0.0 {
            samples[i] = hush[i];
        }
    }
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.put_bph(Some(28_800));
    app.reset_session(48000, "listening".into());
    app.bench.session.listen();
    let tx = super::tests::queued_capture(&mut app, &base);
    let mut figures = 0;
    for (k, samples) in samples.chunks(48_000).enumerate() {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(3 + k as u64);
        let samples = samples.to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
        // Read here, not when a busy machine's background read ends.
        (app.bench.recording.live.as_mut().unwrap()).read_as_file_now();
        if k + 1 < 80 {
            continue;
        }
        let limits = app.status_limits();
        assert!(
            limits.iter().all(|(short, _)| !short.contains("bph heard")),
            "at {} s: {limits:?}",
            k + 1
        );
        figures += usize::from(
            app.card_reading()
                .is_some_and(|r| r.rate_s_per_day.is_some()),
        );
    }
    assert!(figures >= 20, "{figures}");
    let title = app.cards_unheard().map(|w| w.0);
    assert_eq!(title.as_deref(), Some("Every 2nd Beat Heard"));
    let _ = std::fs::remove_dir_all(base);
}

/// A watch at half the rate set gives every second beat of it: listening,
/// the cards say that or its own rate, and the strip's note says the same;
/// stopped, both say every second beat, as one side alone sounds the same
/// (Norm 263 and Walter 305 on #4413; #4472).
#[test]
fn a_watch_at_half_the_rate_set_is_said_alike_on_the_cards_and_the_strip() {
    use timegrapher_core::capture::{Block, Event};
    let base = std::env::temp_dir().join(format!("tg-half-rate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let watch = SynthConfig {
        bph: 21_600,
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&watch, |_| 280.0, |_| 0.0);
    let mut listening = TimegrapherApp::with_devices(Vec::new(), None);
    listening.put_bph(Some(43_200));
    listening.reset_session(48000, "listening".into());
    listening.bench.session.listen();
    let capture = base.join("capture");
    std::fs::create_dir_all(&capture).unwrap();
    let tx = super::tests::queued_capture(&mut listening, &capture);
    for (k, samples) in audio.samples.chunks(48_000).enumerate() {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(3 + k as u64);
        let samples = samples.to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
        while listening.poll_for(std::time::Duration::from_secs(60)) > 0 {}
    }
    // Read here, not when a busy machine's background read ends.
    (listening.bench.recording.live.as_mut().unwrap()).read_as_file_now();
    let stopped = stopped_listened(&base, &audio, |a| a.put_bph(Some(43_200)));
    // As the window reads it.
    assert!(stopped.whole_take().is_some());
    for (what, app) in [("listening", listening), ("stopped", stopped)] {
        let title = app.cards_unheard().expect("no figures").0;
        let named = title == "21600 bph Heard";
        let every_2nd = title == "Every 2nd Beat Heard";
        assert!(
            every_2nd || (named && what == "listening"),
            "{what}: {title}"
        );
        let note = app.strip_note_shown(false, &[], false, app.strip_end_s());
        assert_eq!(note, Some(format!("{title}.")), "{what}");
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Stopped under 10 s in, a watch at half the rate set, whose beats no fit
/// reads, was heard: the cards say how long, and the strip never says no
/// beats over its dots (#4439). A silence still has none.
#[test]
fn a_short_stop_over_every_second_beat_says_under_10_s() {
    use timegrapher_core::measure::{HeardSince, Wait};
    let base = folder("short-half-rate");
    let short = Wait::ShortHeard {
        since: HeardSince::Start,
    };
    for (bph, set) in [(21_600, 43_200), (14_400, 28_800)] {
        let watch = SynthConfig {
            bph,
            duration_s: 7.0,
            ..Default::default()
        };
        let mut audio = generate(&watch, |_| 280.0, |_| 0.0);
        for (what, wait) in [("beats", short), ("silence", Wait::NoBeatsHeard)] {
            let base = base.join(format!("{bph}-{what}"));
            std::fs::create_dir_all(&base).unwrap();
            let stopped = stopped_listened(&base, &audio, |a| a.put_bph(Some(set)));
            let opened = opened_take(&base.join("live"));
            for (how, app) in [("stopped", stopped), ("opened", opened)] {
                // Read whole, as the window reads it in the background.
                assert!(app.whole_take().is_some(), "{bph}: {what}, {how}");
                let said = app.cards_unheard();
                let want = Some((wait.title(), wait.text()));
                assert_eq!(said, want, "{bph}: {what}, {how}");
                let note = app.strip_note_shown(false, &[], false, app.strip_end_s());
                let none = (what == "silence").then(|| "No Beats Heard.".to_string());
                assert_eq!(note, none, "{bph}: {what}, {how}");
                let behind = app.rate_beats_behind(app.card_reading().as_ref());
                assert_eq!(behind, "", "{bph}: {what}, {how}");
            }
            audio.samples.fill(0.0);
        }
    }
    let _ = std::fs::remove_dir_all(base);
}

/// Listening at another beat rate than the watch's, once that rate is named
/// the strip and the cards say so with what to do, never that no beats are
/// heard yet; a masked moment still says Masked (#4059).
#[test]
fn a_rate_named_while_listening_is_never_said_unheard() {
    use super::readouts::card_wait;
    use timegrapher_core::capture::{Block, Event};
    use timegrapher_core::measure::Wait;
    let base = std::env::temp_dir().join(format!("tg-rate-named-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 45.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.put_bph(Some(21_600));
    app.reset_session(48000, "listening".into());
    app.bench.session.listen();
    let tx = super::tests::queued_capture(&mut app, &base);
    let (mut named, mut beatless) = (0, 0);
    let mut seen = std::collections::BTreeSet::new();
    for (k, samples) in audio.samples.chunks(48_000).enumerate() {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(3 + k as u64);
        let samples = samples.to_vec();
        tx.send(Event::Audio(Block { samples, at })).unwrap();
        while app.poll_for(std::time::Duration::from_secs(60)) > 0 {}
        // Read here, not when a busy machine's background read ends.
        (app.bench.recording.live.as_mut().unwrap()).read_as_file_now();
        let limits = app.status_limits();
        let Some(r) = app.card_reading() else {
            continue;
        };
        if !limits.iter().any(|(short, _)| short == "28800 bph heard") {
            continue;
        }
        // On every card with no figure, whether its beats are none, too few
        // or not regular (Walter 297 on #4069).
        let unheard = app.cards_unheard();
        let figure = r.watch_heard && r.rate_s_per_day.is_some();
        if let Some((title, _)) = card_wait(unheard.as_ref(), Some(&r), figure, false) {
            seen.insert(title);
        }
        if r.watch_heard {
            continue;
        }
        named += 1;
        let (line, to_do, _) = app.no_watch_words(Some(&r));
        assert_eq!(
            line, "Heard at 28800 bph, not at the beat rate set",
            "{k} s"
        );
        assert!(to_do.starts_with("To read it, set the beat rate to 28800"));
        beatless += usize::from(r.no_beat());
    }
    assert!(
        named > 5 && beatless > 0,
        "{named} named, {beatless} beatless"
    );
    let seen: Vec<_> = seen.into_iter().collect();
    assert_eq!(seen, ["28800 bph Heard"]);
    let end = app.strip_end_s();
    app.put_masked(vec![(end - 1.0, end + 1.0)]);
    let mut r = app.card_reading().unwrap_or_else(|| panic!("a reading"));
    (r.beats_used, r.finding_beat) = (0, false);
    r.caveats = vec![Caveat::SetRateDisagrees { heard: 28_800 }];
    assert_eq!(app.no_watch_words(Some(&r)).0, Wait::Masked.title());
    // Nor while the stand's position isn't known (Vernon 412 on #4069).
    app.put_masked(Vec::new());
    app.bench.take.not_known = Some(not_known::NotKnown {
        from: 0.0,
        to: end + 1.0,
        open: true,
        named: false,
    });
    let title = Wait::PositionNotKnown.title();
    assert_eq!(app.no_watch_words(Some(&r)).0, title);
    // Beats there, but not regular at the rate set: the rate heard and what
    // to do, on the cards too (Walter 297 on #4069).
    app.bench.take.not_known = None;
    (r.beats_used, r.watch_heard, r.bph) = (40, false, Some(21_600));
    let (title, to_do) = app.cards_state(Some(r)).2.expect("words");
    assert_eq!(title, "28800 bph Heard");
    assert!(to_do.starts_with("To read it, set the beat rate to 28800"));
    let _ = std::fs::remove_dir_all(base);
}
