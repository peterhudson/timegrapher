//! The Power Reserve test, headless: where it runs, what it keeps and
//! how its take is filed.

use super::benches_tests::{closes, quit_answer};
use super::listen_tests::press_in;
use super::tests::{hear_all, painted_text, queued_capture, screen, synthetic};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// A 46 h run in a 1000 x 700 or 800 x 600 window, too short for its
/// three charts beside the table: they head the run, the Rate chart's
/// title row first, and scroll down with the table to the hours' axis
/// under the bottom one, naming 0 h once (#1729). The Rate chart's zero line reads
/// "0", never "-0", its unit over its axis, and its values under zero carry
/// a true minus (#991, #1402).
#[test]
fn a_long_runs_two_charts_show_whole_in_a_small_window() {
    for (w, h) in [(1000.0f32, 700.0f32), (800.0, 600.0)] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let mut r = reserve::finished_run(47).results.unwrap();
        r.run_s = 46.5 * 3600.0;
        for hr in &mut r.hours {
            let x = f64::from(hr.hour);
            hr.rate_s_per_day = Some(2.0 - 0.004 * x * x);
            hr.amplitude_deg = Some(295.0 - 2.1 * x);
        }
        let ctx = super::tests::themed();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h));
        // A pass, the wheel turned down over the pane's run if `wheel`.
        let pass = |app: &mut TimegrapherApp, wheel: bool| {
            // Over the charts, at the pane's right.
            let at = egui::pos2(w - 120.0, h - 70.0);
            let mut events = vec![egui::Event::PointerMoved(at)];
            if wheel {
                events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -600.0),
                    modifiers: Default::default(),
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| app.panels(ctx))
        };
        for _ in 0..3 {
            pass(&mut app, false);
        }
        // The run's take opened, as from the Watches view.
        let dir = std::env::temp_dir().join(format!("tg-app-small-{}-{w}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(power_reserve::FILE), r.to_json()).unwrap();
        app.load_reserve(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        // The text shown: inside its clip and the window.
        let shown_of = |out: egui::FullOutput| -> Vec<String> {
            out.shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(t) => {
                        let r = t.galley.rect.translate(t.pos.to_vec2());
                        let clip = c.clip_rect.intersect(screen);
                        (clip.contains_rect(r)).then(|| t.galley.text().to_string())
                    }
                    _ => None,
                })
                .collect()
        };
        let mut out = None;
        for _ in 0..4 {
            out = Some(pass(&mut app, false));
        }
        // Too short for the three at their least: beside the table, the
        // Rate chart's first, and their column scrolls (Hugh on #1761).
        let top = shown_of(out.unwrap());
        assert!(top.iter().any(|t| t == "Rate"), "{w}: {top:?}");
        assert!(top.iter().any(|t| t == "s/d"), "{w}: {top:?}");
        assert!(top.iter().any(|t| t == "0"), "{w}: {top:?}");
        assert!(!top.iter().any(|t| t.starts_with("-0")), "{w}: {top:?}");
        assert!(axis_labels(&top, "") >= 1, "{w}: {top:?}");
        assert!(
            !top.iter()
                .any(|t| t.starts_with('-') && t[1..].starts_with(|c: char| c.is_ascii_digit())),
            "{w}: {top:?}"
        );
        // Scrolled down: the bottom chart and its hours, 0 h once.
        let mut out = None;
        for i in 0..40 {
            out = Some(pass(&mut app, i == 0));
        }
        let shown = shown_of(out.unwrap());
        assert_eq!(
            shown.iter().filter(|t| *t == "0 h").count(),
            1,
            "{w}: {shown:?}"
        );
    }
}

/// The text drawn whole inside its clip and the window, below the Power
/// Reserve pane's run line: the pane's charts and what shows of its table.
fn under_run_line(out: &egui::FullOutput, screen: egui::Rect) -> Vec<String> {
    let shown: Vec<(String, egui::Rect)> = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                let clip = c.clip_rect.intersect(screen);
                clip.contains_rect(r)
                    .then(|| (t.galley.text().to_string(), r))
            }
            _ => None,
        })
        .collect();
    let line = shown
        .iter()
        .find(|t| t.0.starts_with("Ran "))
        .map_or(f32::INFINITY, |t| t.1.bottom());
    shown
        .into_iter()
        .filter(|t| t.1.top() >= line)
        .map(|t| t.0)
        .collect()
}

/// How many of `shown` are whole-number axis labels in `unit`.
fn axis_labels(shown: &[String], unit: &str) -> usize {
    shown
        .iter()
        .filter(|t| {
            // A screen's minus is the true one (#1402): a value under zero,
            // whole, as only an axis writes one.
            t.strip_suffix(unit)
                .and_then(|v| v.strip_prefix('\u{2212}'))
                .is_some_and(|v| v.parse::<i32>().is_ok())
        })
        .count()
}

/// No unit over a chart's axis, right of `table_right`, touches another
/// text, its top tick's label above all (Walter on #1761); the table's
/// units, stacked under their titles, aside.
fn units_clear(texts: &[(String, egui::Rect, egui::Rect)], table_right: f32, w: f32) {
    for unit in ["s/d", "°", "ms"] {
        for u in texts
            .iter()
            .filter(|t| t.0 == unit && t.1.left() > table_right)
        {
            let touching: Vec<_> = texts
                .iter()
                .filter(|t| t.0 != unit && t.1.intersects(u.1))
                .collect();
            assert!(touching.is_empty(), "{w}: {unit} {touching:?}");
        }
    }
}

/// A 46 h run's take opened with its sound, as from the command line, in
/// a 1000 x 700 window: the Paper Strip shows the sound's beats and keeps
/// its least, and the Power Reserve pane's charts, scrolled to, read
/// whole: the bottom one naming 0 h and 48 h once, and the Rate chart a
/// value under zero (#991, the #1043 walkthrough, #1729).
#[test]
fn a_long_runs_charts_read_with_its_take_open_in_a_small_window() {
    let dir = std::env::temp_dir().join(format!("tg-app-run-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("take.wav");
    let audio = generate(
        &SynthConfig {
            duration_s: 60.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    );
    timegrapher_core::audio::write_wav(&path, &audio).unwrap();
    let mut r = reserve::finished_run(47).results.unwrap();
    r.run_s = 46.5 * 3600.0;
    for hr in &mut r.hours {
        let x = f64::from(hr.hour);
        hr.rate_s_per_day = Some(2.0 - 0.004 * x * x);
        hr.amplitude_deg = Some(295.0 - 2.1 * x);
    }
    std::fs::write(dir.join(power_reserve::FILE), r.to_json()).unwrap();
    let ctx = super::tests::themed();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 700.0));
    // A pass, the wheel turned down over the pane's run if `wheel`.
    let pass = |app: &mut TimegrapherApp, wheel: bool| {
        let at = egui::pos2(screen.width() - 120.0, screen.height() - 70.0);
        let mut events = vec![egui::Event::PointerMoved(at)];
        if wheel {
            events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -600.0),
                modifiers: Default::default(),
            });
        }
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    for _ in 0..3 {
        pass(&mut app, false);
    }
    app.start_batch(&path);
    let t = std::time::Instant::now();
    while app.bench.recording.batch.is_some() && t.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
    assert!(app.bench.test.reserve.is_some(), "{:?}", app.message);
    let mut out = None;
    let mut top = Vec::new();
    for i in 0..40 {
        if i == 6 {
            // At the top first: the Rate chart, a value under zero.
            top = under_run_line(out.as_ref().unwrap(), screen);
        }
        // Then scrolled down to the bottom chart's hours.
        out = Some(pass(&mut app, i == 6));
    }
    // The pointer gone, so no hovered hour's words cover the hours.
    for _ in 0..3 {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerGone],
            ..Default::default()
        };
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let _ = std::fs::remove_dir_all(&dir);
    if let Ok(d) = std::env::var("SHOT_DIR") {
        let o = out.as_ref().unwrap();
        let svg = crate::export::svg(&o.shapes, screen, ctx.style().visuals.window_fill);
        std::fs::write(format!("{d}/open-1000.svg"), svg).unwrap();
    }
    assert!(axis_labels(&top, "") >= 1, "{top:?}");
    let shown = under_run_line(out.as_ref().unwrap(), screen);
    // Each chart's first and last hour drawn whole, the right one clear
    // of the pane's edge and its scroll bar. The 46.5 h run's axis ends
    // with it, so 36 h is its last hour and none past the run is drawn
    // (#1967).
    for h in ["0 h", "36 h"] {
        assert_eq!(shown.iter().filter(|t| *t == h).count(), 1, "{shown:?}");
    }
    assert!(!shown.iter().any(|t| t == "48 h"), "{shown:?}");
    let last_right = out
        .as_ref()
        .unwrap()
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == "36 h" => {
                Some(t.galley.rect.translate(t.pos.to_vec2()).right())
            }
            _ => None,
        })
        .fold(0.0f32, f32::max);
    // The pane's 12 pt edge and its scroll bar, with room to spare.
    assert!(last_right <= screen.right() - 36.0, "{last_right}");
    for unit in ["s/d", "°", "ms"] {
        assert!(
            shown.iter().chain(&top).any(|t| t == unit),
            "{unit}: {top:?} {shown:?}"
        );
    }
}

/// Each text drawn, its rect, and the part of it its clip shows.
fn clipped_texts(out: &egui::FullOutput) -> Vec<(String, egui::Rect, egui::Rect)> {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => {
                let r = t.galley.rect.translate(t.pos.to_vec2());
                Some((t.galley.text().to_string(), r, r.intersect(c.clip_rect)))
            }
            _ => None,
        })
        .collect()
}

/// The Power Reserve plots' frames: drawn in the plot's `fill` below the
/// run's line `ran`, at least 40 pt each way.
fn plot_frames(out: &egui::FullOutput, fill: egui::Color32, ran: egui::Rect) -> Vec<egui::Rect> {
    out.shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.fill == fill
                    && r.rect.top() > ran.bottom()
                    && r.rect.height() >= 40.0
                    && r.rect.width() >= 40.0
                    && r.rect.left() >= ran.left() =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

/// The hours' rows cut by the band under the table's pinned titles, drawn
/// in `fill`: a row half under it would show as a sliver of text.
fn rows_cut(out: &egui::FullOutput, fill: egui::Color32) -> Vec<String> {
    let texts = clipped_texts(out);
    // "Read" is the table's alone; the cards have a Rate.
    let Some(title) = texts.iter().find(|t| t.0 == "Read") else {
        return Vec::new();
    };
    let band = out.shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Rect(r)
            if r.fill == fill
                // From the pane's top: the titles, or the key over them.
                && r.rect.top() <= title.1.top() + 4.0
                && title.1.top() - r.rect.top() < 30.0
                && r.rect.bottom() >= title.1.bottom()
                && r.rect.width() > 100.0 =>
        {
            Some(r.rect)
        }
        _ => None,
    });
    let Some(band) = band else {
        return Vec::new();
    };
    texts
        .into_iter()
        .filter(|t| {
            t.0.ends_with(" h")
                && t.0.contains('–')
                && t.1.top() < band.bottom()
                && t.1.bottom() > band.bottom()
        })
        .map(|t| t.0)
        .collect()
}

/// Scrolled down the table, with every beat error dimmed: the titles are
/// pinned whole, the grey cells' key is not over them (it is in the Info
/// panel, #1528), and a pinned title shows its hover (Walter's walk of
/// #1084).
fn pinned_titles_and_hovers(
    ctx: &egui::Context,
    app: &mut TimegrapherApp,
    at: egui::Pos2,
    screen: egui::Rect,
) {
    let w = screen.width();
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.0;
        s.interaction.show_tooltips_only_when_still = false;
    });
    let run = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| app.panels(ctx))
    };
    let out = run(app, vec![egui::Event::PointerMoved(at)]);
    let texts = clipped_texts(&out);
    let whole = |name: &str| {
        texts
            .iter()
            .filter(|t| t.0 == name && t.2 == t.1)
            .map(|t| t.1)
            .min_by(|a, b| a.top().total_cmp(&b.top()))
            .unwrap_or_else(|| panic!("{w}: {name} not whole: {texts:?}"))
    };
    assert!(
        !texts.iter().any(|t| t.0 == reserve::DIM_KEY_TEXT),
        "{w}: the key over the table: {texts:?}"
    );
    let read = whole("Read");
    // The pinned titles sit tight over the first whole row, as in their
    // own place (Walter's walk of #1097).
    let unit = whole("%");
    let next_row = texts
        .iter()
        .filter(|t| t.2 == t.1 && t.0.ends_with(" h") && t.1.top() > unit.bottom())
        .map(|t| t.1.top())
        .fold(f32::INFINITY, f32::min);
    assert!(next_row - unit.bottom() < 10.0, "{w}: {unit:?} {next_row}");
    // The table has scrolled: its first hour is out of sight.
    assert!(!texts.iter().any(|t| t.0 == "0–1 h" && t.2 == t.1), "{w}");
    let mut out = run(app, vec![egui::Event::PointerMoved(read.center())]);
    for _ in 0..2 {
        out = run(app, Vec::new());
    }
    let hint = reserve::HOUR_COLUMNS[5].2;
    assert!(
        clipped_texts(&out).iter().any(|t| t.0 == hint),
        "{w}: no hover over the pinned title"
    );
}

/// A 46 h run's take opened in `app`, as from the Watches view, its rate
/// falling away and its amplitude with it; `tag` names its folder.
fn open_long_run(app: &mut TimegrapherApp, tag: &str) {
    let mut r = reserve::finished_run(47).results.unwrap();
    r.run_s = 46.5 * 3600.0;
    for hr in &mut r.hours {
        let x = f64::from(hr.hour);
        hr.rate_s_per_day = Some(2.0 - 0.04 * x * x);
        hr.amplitude_deg = Some(295.0 - 2.1 * x);
    }
    let dir = std::env::temp_dir().join(format!("tg-app-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(power_reserve::FILE), r.to_json()).unwrap();
    app.load_reserve(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A 67 h run whose last hours read wildly, opened in `app` (#4520): four
/// rates and three beat errors far off the rest, one hour among them with
/// no figure.
fn open_wild_run(app: &mut TimegrapherApp, tag: &str) {
    let mut r = reserve::finished_run(68).results.unwrap();
    r.run_s = 67.4 * 3600.0;
    for hr in &mut r.hours {
        let x = f64::from(hr.hour);
        hr.rate_s_per_day = Some(16.0 - 0.15 * x);
        hr.amplitude_deg = (x < 64.0).then_some(284.0 - 0.035 * x * x);
        hr.beat_error_ms = Some(0.1 + 0.006 * x);
        hr.beat_error_source = Some(timegrapher_core::session::BeatErrorSource::Unlock);
    }
    let last = &mut r.hours[63..];
    for (hr, rate) in last.iter_mut().zip([
        Some(-85.5),
        Some(-2590.3),
        None,
        Some(-1333.7),
        Some(-576.1),
    ]) {
        hr.rate_s_per_day = rate;
    }
    for (hr, be) in last[1..]
        .iter_mut()
        .zip([Some(4.79), None, Some(6.54), Some(6.91)])
    {
        hr.beat_error_ms = be;
    }
    last[4].span_s = 1440.0;
    last[4].read_s = 170.0;
    open_results(app, tag, &r);
}

/// A 67.4 h run opened in `app`, its last part hour alone read wildly
/// (#4578).
fn open_wild_part_hour(app: &mut TimegrapherApp, tag: &str) {
    let mut r = reserve::finished_run(68).results.unwrap();
    r.run_s = 67.4 * 3600.0;
    for hr in &mut r.hours {
        hr.rate_s_per_day = Some(16.0 - 0.15 * f64::from(hr.hour));
    }
    let last = r.hours.last_mut().unwrap();
    (last.rate_s_per_day, last.span_s, last.read_s) = (Some(-900.0), 1440.0, 1000.0);
    open_results(app, tag, &r);
}

/// `r` written to a folder and opened in `app`.
fn open_results(app: &mut TimegrapherApp, tag: &str, r: &power_reserve::Results) {
    let dir = std::env::temp_dir().join(format!("otg-app-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(power_reserve::FILE), r.to_json()).unwrap();
    app.load_reserve(&dir);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Hide Outliers on a run with a few wild last hours (#4520), at 2560,
/// 1000 and 800 wide: each chart's title row counts its hours off the
/// scale, clear of the hovered hour's figure, and each stretch has its
/// arrow. Off, neither count nor arrow. The switch has something to act on
/// only while a chart with such an hour shows.
#[test]
fn hide_outliers_counts_and_marks_the_hours_off_the_scale() {
    for (w, h) in [(2560.0f32, 1440.0f32), (1000.0, 900.0), (800.0, 900.0)] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let ctx = super::tests::themed();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h));
        let pass_with = |app: &mut TimegrapherApp, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            // The hour read −2590.3 s/d, as with the pointer on it.
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("reserve hover"), Some(64_usize)));
            ctx.run(input, |ctx| app.panels(ctx))
        };
        let pass = |app: &mut TimegrapherApp| pass_with(app, Vec::new());
        // A click on the switch, where the toolbar drew it.
        let click = |app: &mut TimegrapherApp| {
            let tools = theme::tools_drawn_at(&ctx);
            let at = tools.iter().find(|t| t.0 == "Power Reserve/Hide Outliers");
            let pos = at.unwrap_or_else(|| panic!("{w}: {tools:?}")).1.center();
            pass_with(app, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                let button = egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                };
                pass_with(app, vec![button]);
            }
        };
        for _ in 0..3 {
            pass(&mut app);
        }
        open_wild_run(&mut app, &format!("wild-{w}"));
        let arrows = |out: &egui::FullOutput| {
            let up = |c: &&egui::epaint::ClippedShape| {
                matches!(&c.shape, egui::Shape::Path(p) if p.closed && p.points.len() == 3
                    && (p.points[1].x - p.points[2].x).abs() == 12.0)
            };
            out.shapes.iter().filter(up).count()
        };
        let mut out = pass(&mut app);
        for _ in 0..4 {
            out = pass(&mut app);
        }
        if let Ok(d) = std::env::var("SHOT_DIR") {
            let svg = crate::export::svg(&out.shapes, screen, ctx.style().visuals.window_fill);
            std::fs::write(format!("{d}/wild-{w}.svg"), svg).unwrap();
        }
        let texts = clipped_texts(&out);
        for (count, figure) in [
            ("Off the scale: 4 h", "\u{2212}2590.3 s/d"),
            ("Off the scale: 3 h", "4.79 ms"),
        ] {
            let find = |what: &str| {
                let t = texts.iter().find(|t| t.0 == what);
                t.unwrap_or_else(|| panic!("{w}: no {what}: {texts:?}")).1
            };
            assert!(
                find(figure).right() + 4.0 < find(count).left(),
                "{w}: {figure} runs into {count}"
            );
        }
        // The toolbar with the switch fits, its last control folded into
        // "…" where it wouldn't be whole.
        assert_eq!(texts.iter().any(|t| t.0 == "Copy"), w > 800.0, "{w}");
        // Two stretches a chart, either side of the hour with no figure.
        assert_eq!(arrows(&out), 4, "{w}");
        click(&mut app);
        assert!(!app.bench.panes_view.reserve_hide_outliers, "{w}");
        let out = pass(&mut app);
        let texts = clipped_texts(&out);
        assert!(!texts.iter().any(|t| t.0.starts_with("Off the")), "{w}");
        assert_eq!(arrows(&out), 0, "{w}");
        // Every hour on the scale, down to the thousands.
        assert!(texts.iter().any(|t| t.0.ends_with("000")), "{w}");
        click(&mut app);
        assert!(app.bench.panes_view.reserve_hide_outliers, "{w}: on again");
        // The amplitude alone has no such hour: greyed, a click does nothing.
        app.bench.panes_view.reserve_series = [false, true, false];
        pass(&mut app);
        click(&mut app);
        assert!(app.bench.panes_view.reserve_hide_outliers, "{w}: greyed");
        // An ended run's one wild hour its last part hour, charted too:
        // the switch acts (#4578).
        app.bench.panes_view.reserve_series = [true; 3];
        open_wild_part_hour(&mut app, &format!("wild-part-{w}"));
        pass(&mut app);
        click(&mut app);
        assert!(!app.bench.panes_view.reserve_hide_outliers, "{w}: part");
    }
}

/// Hide Outliers is on to begin with and stays as it was left, through
/// the settings (#4520).
#[test]
fn hide_outliers_is_kept_in_the_settings() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(app.bench.panes_view.reserve_hide_outliers);
    assert!(PaneSettings::default().reserve_hide_outliers);
    app.bench.panes_view.reserve_hide_outliers = false;
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(app.settings());
    assert!(!back.bench.panes_view.reserve_hide_outliers);
}

/// A 46 h run's table sits at the left at its own width and its three
/// charts fill the rest, their plots on one left edge, at 2560 x 1440
/// and 1600 x 1000 (#1729); a smaller window stacks them. Only the
/// table scrolls: its titles stay in view and no row shows cut, and the
/// charts don't move. Its units are in its titles (Peter's macOS
/// screenshot, 11-04; Hugh's rules).
#[test]
fn a_runs_table_sits_left_of_its_charts() {
    for (w, h) in [(2560.0f32, 1440.0f32), (1600.0, 1000.0)] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        let ctx = super::tests::themed();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(w, h));
        let pass = |app: &mut TimegrapherApp, wheel: Option<egui::Pos2>| {
            let mut events = Vec::new();
            if let Some(at) = wheel {
                events.push(egui::Event::PointerMoved(at));
                events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -120.0),
                    modifiers: Default::default(),
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| app.panels(ctx))
        };
        for _ in 0..3 {
            pass(&mut app, None);
        }
        open_long_run(&mut app, &format!("table-{w}"));
        let mut out = pass(&mut app, None);
        for _ in 0..3 {
            out = pass(&mut app, None);
        }
        let ran = clipped_texts(&out)
            .iter()
            .find(|t| t.0.starts_with("Ran "))
            .map(|t| t.1)
            .unwrap_or_else(|| panic!("{w}: no run line"));
        let fill = ctx.style().visuals.extreme_bg_color;
        let frames = plot_frames(&out, fill, ran);
        assert_eq!(frames.len(), 3, "{w}: {frames:?}");
        let plot_left = frames[0].left();
        assert!(
            frames.iter().all(|r| (r.left() - plot_left).abs() < 1.0),
            "{w}: {frames:?}"
        );
        if let Ok(d) = std::env::var("SHOT_DIR") {
            let svg = crate::export::svg(&out.shapes, screen, ctx.style().visuals.window_fill);
            std::fs::write(format!("{d}/table-{w}.svg"), svg).unwrap();
        }
        let first = clipped_texts(&out);
        let head = |texts: &[(String, egui::Rect, egui::Rect)], name: &str| {
            texts
                .iter()
                .find(|t| t.0 == name)
                .map(|t| t.1)
                .unwrap_or_else(|| panic!("{w}: no {name}: {texts:?}"))
        };
        // The table at the left, wholly clear of the charts' value axis.
        let hours = head(&first, "Hours");
        let read = head(&first, "%");
        assert!(hours.left() < plot_left, "{w}: {hours:?} {plot_left}");
        assert!(read.right() < plot_left - 30.0, "{w}: {read:?} {plot_left}");
        for title in ["Rate", "s/d", "Amplitude", "°", "Beat Error", "ms"] {
            head(&first, title);
        }
        units_clear(&first, read.right(), w);
        // Scroll the table, a step at a time: rows that show have their
        // titles in view, none shows cut, and the charts stay put.
        let at = egui::pos2(hours.left() + 20.0, hours.bottom() + 60.0);
        let whole = |t: &(String, egui::Rect, egui::Rect)| t.2 == t.1;
        let mut moved = false;
        let mut last = None;
        for step in 0..14 {
            let o = pass(&mut app, Some(at));
            let cut = rows_cut(&o, fill);
            assert!(cut.is_empty(), "{w}, step {step}: {cut:?}");
            let now = clipped_texts(&o);
            let rows = now
                .iter()
                .any(|t| whole(t) && t.0.ends_with(" h") && t.0.contains('–'));
            let titled = now.iter().any(|t| whole(t) && t.0 == "Read");
            assert!(!rows || titled, "{w}, step {step}: {now:?}");
            assert_eq!(plot_frames(&o, fill, ran), frames, "{w}, step {step}");
            moved |= !now.iter().any(|t| t.0 == "0–1 h" && whole(t));
            last = Some(o);
        }
        assert!(moved, "{w}: the table never scrolled");
        // No hour label under the charts shows half hidden behind the
        // hovered hour's words.
        let now = last.as_ref().map(clipped_texts).unwrap_or_default();
        let words = now
            .iter()
            .find(|t| t.0.contains(" · read "))
            .map(|t| t.1)
            .unwrap_or_else(|| panic!("{w}: no hovered hour's words: {now:?}"));
        let crowded: Vec<_> = now
            .iter()
            .filter(|t| t.0.ends_with(" h") && !t.0.contains('–'))
            .filter(|t| t.1.intersects(words.expand(2.0)))
            .collect();
        assert!(crowded.is_empty(), "{w}: {crowded:?}");
        // The pointer on a row: the same hour in the charts.
        if let (Ok(d), Some(o)) = (std::env::var("SHOT_DIR"), last) {
            let svg = crate::export::svg(&o.shapes, screen, ctx.style().visuals.window_fill);
            std::fs::write(format!("{d}/table-{w}-hover.svg"), svg).unwrap();
        }
        pinned_titles_and_hovers(&ctx, &mut app, at, screen);
    }
}

/// Quick Listen asks before unsaved sound goes, then shows Unsorted
/// and listens with no watch picked; Stop keeps nothing, Save… saves
/// the take into Unsorted, which the list shows at its top, and File
/// Under a Watch moves it into a watch. Picking a watch ends it.
#[test]
fn a_power_reserve_test_holds_its_position_and_keeps_its_take_with_its_run() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    // 20 s of sound kept, as a run would keep it (no device is opened).
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    app.bench.take.position = Position::CrownLeft;
    let mut t = reserve::Test::new(
        Position::CrownLeft,
        true,
        "2026-10-22T16:15:00Z".into(),
        0.0,
    );
    let beats: Vec<timegrapher_core::beats::Beat> = (0..100)
        .map(|i| timegrapher_core::beats::Beat {
            index: i,
            time: 1.0 + i as f64 * 0.125,
            quality: 1.0,
        })
        .collect();
    t.update(&beats, 0.125, 20.0);
    app.bench.test.reserve = Some(t);
    assert!(app.reserve_running());
    assert!(!app.position_editable());
    assert!(app.position_lock_words().contains("Stop Test"));
    // One position for the whole run.
    app.change_position(Position::DialUp);
    assert_eq!(app.bench.take.position, Position::CrownLeft);

    // Stop ends the test and keeps the take in the watch's history.
    app.stop_listening();
    assert!(!app.reserve_running());
    assert!(app.bench.test.reserve.as_ref().unwrap().saving);
    app.wait_for_save();
    app.reserve_saved();
    let saved = app.bench.session.saved_to().unwrap().to_path_buf();
    assert_eq!(
        app.bench.test.reserve.as_ref().unwrap().saved.as_ref(),
        Some(&saved)
    );
    assert!(
        saved.starts_with(root.join("Pepsi").join(library::TAKES)),
        "{saved:?}"
    );
    assert!(file_name(&saved).ends_with(" Power Reserve"), "{saved:?}");
    let r = power_reserve::Results::from_json(
        &std::fs::read_to_string(saved.join(power_reserve::FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(r.ending, power_reserve::Ending::ByHand);
    assert_eq!(r.position, "CL");
    assert!((r.run_s - 99.0 * 0.125).abs() < 1e-6, "{}", r.run_s);
    let take = app.open_watch().unwrap().takes[0].clone();
    assert!(watches::take_line(
        &take,
        None,
        None,
        timegrapher_core::position_names::PositionNames::Crown
    )
    .starts_with("Power Reserve 12 s · Stopped by hand while the watch still ran"));
    // Opened again, the take brings its run back to the pane.
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&saved);
    let back = again.bench.test.reserve.as_ref().expect("its results");
    assert!(!again.reserve_running());
    assert_eq!(back.results.as_ref(), Some(&r));
    assert_eq!(back.position, Position::CrownLeft);
    let _ = std::fs::remove_dir_all(&base);
}

/// A test in Crown Left with 100 beats heard.
fn crown_left_test() -> reserve::Test {
    let mut t = reserve::Test::new(
        Position::CrownLeft,
        false,
        "2026-10-22T16:15:00Z".into(),
        0.0,
    );
    let beats: Vec<timegrapher_core::beats::Beat> = (0..100)
        .map(|i| timegrapher_core::beats::Beat {
            index: i,
            time: 1.0 + i as f64 * 0.125,
            quality: 1.0,
        })
        .collect();
    t.update(&beats, 0.125, 20.0);
    t
}

/// The save under way takes 300 ms longer to finish.
fn slow_save(app: &mut TimegrapherApp) {
    let mut s = app
        .bench
        .keeping
        .saving
        .take()
        .expect("a save into its folder");
    let copy = s.thread;
    s.thread = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        copy.join().unwrap()
    });
    app.bench.keeping.saving = Some(s);
}

/// A Power Reserve Test kept as its analysis only, recording into its
/// folder as it goes and stopped by hand, has its sound removed once its
/// take is written, with no input: the window draws again while the keep
/// runs, so it is collected (#1221, Walter's find).
#[test]
fn a_power_reserve_test_kept_as_analysis_only_lets_its_sound_go() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-ao-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    let start = std::time::SystemTime::now();
    // A watch ticking, so its analysis has beats to keep.
    let cfg = SynthConfig {
        duration_s: 28.0,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let block = |s: u64, at: u64| timegrapher_core::capture::Block {
        samples: ticks[48000 * at as usize..48000 * (at + s) as usize].to_vec(),
        at: start + std::time::Duration::from_secs(at),
    };
    r.write(&block(20, 0)).unwrap();
    app.bench.session.recorder = Some(r);
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.bench.take.position = Position::CrownLeft;
    app.bench.test.reserve = Some(crown_left_test());
    assert!(app.streams(), "a test of a watch picked records as it goes");
    app.stream_tick();
    app.wait_for_save();
    let take = app
        .bench
        .session
        .saved_to()
        .expect("recording into its folder")
        .to_path_buf();
    app.bench
        .session
        .recorder
        .as_mut()
        .unwrap()
        .write(&block(6, 20))
        .unwrap();
    // The next save into its folder still being written at the Stop.
    app.stream_tick();
    slow_save(&mut app);
    let rec = app.bench.session.recorder.as_mut().unwrap();
    rec.write(&block(2, 26)).unwrap();
    app.stop_listening();
    // As the frames run: the end save written, then the sound let go.
    let t = std::time::Instant::now();
    while app.bench.keeping.take_keep.is_none() && t.elapsed().as_secs() < 120 {
        app.poll_saving();
        app.reserve_saved();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        app.bench.keeping.take_keep.is_some(),
        "keeping its analysis only, {:?}",
        app.message
    );
    assert_eq!(app.bench.session.saved_to(), Some(take.as_path()));
    assert!(!app.running());
    assert!(
        app.repaint_every().is_some(),
        "an idle window draws again to collect the keep"
    );
    // The keep reads the whole take again: over 10 s in a debug build.
    let t = std::time::Instant::now();
    while app.bench.keeping.take_keep.is_some() && t.elapsed().as_secs() < 120 {
        app.poll_take_keep();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.bench.keeping.take_keep.is_none(), "the keep finished");
    let left: Vec<_> = std::fs::read_dir(&take)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(
        !left
            .iter()
            .any(|n| n.to_string_lossy().starts_with("audio-")),
        "{left:?} {:?}",
        app.message
    );
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test started with a take open runs in the position
/// the card and the pane named, not the one listening had before the
/// take was opened; and the status bar names the watch the Calibre
/// card names.
#[test]
fn a_power_reserve_test_over_an_opened_take_keeps_the_cards_position_and_watch() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-pos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Daytona")).unwrap();
    let id = lib.find("Daytona").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&id);
    // A take opened in Dial Down over listening's Dial Up.
    app.reset_session(48000, "take".into());
    app.bench.recording.input = Input::File;
    app.bench.keeping.opened_path = "/x/take.wav".into();
    app.bench.take.mic_setup = Some(WatchSetup::default());
    app.bench.take.position = Position::DialDown;
    // The test's own session, short of opening a real input.
    app.reserve_session();
    assert_eq!(app.bench.take.position, Position::DialDown);
    assert_eq!(app.bench.recording.input, Input::Microphone);
    // The take's own watch name gone, as after a test's Stop.
    app.bench.take.watch.clear();
    let words = app.status_words();
    assert!(words.contains("Daytona"), "{words}");
    assert!(!words.contains("No watch"), "{words}");
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve run longer than the beats the Bench keeps (about a
/// day) still starts at its first beat: the engine keeps every beat of
/// the run, so its run time and hours aren't read from its last day.
#[test]
fn a_power_reserve_run_keeps_its_first_beat_past_the_benchs_limit() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.reset_session(48000, "syn".into());
    // The Bench's limit made small, as a day's beats are to a long run.
    app.bench
        .recording
        .live
        .as_mut()
        .unwrap()
        .set_max_beats(100);
    app.begin_reserve();
    let cfg = SynthConfig {
        duration_s: 40.0,
        ..Default::default()
    };
    let audio = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    hear_all(live, &audio.samples);
    let beats = live.beats().to_vec();
    let now = live.duration_s();
    assert!(beats.len() > 200, "{}", beats.len());
    let t = app.bench.test.reserve.as_mut().unwrap();
    assert!(t.update(&beats, 0.125, now).is_none());
    let first = t.heard.first_s.unwrap();
    assert!(first < 3.0, "{first}");
    assert!(t.run_so_far_s() > 35.0, "{}", t.run_so_far_s());
}

#[test]
fn a_power_reserve_test_runs_in_the_cards_position() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.change_position(Position::CrownUp);
    app.begin_reserve();
    assert_eq!(
        app.bench.test.reserve.as_ref().unwrap().position,
        Position::CrownUp
    );
    assert_eq!(app.bench.take.position, Position::CrownUp);
    // The pane names that position and has no picker of its own.
    let mut texts = Vec::new();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    app.bench.test.reserve = None;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| app.reserve_settings(ui));
        });
    });
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| app.reserve_settings(ui));
        });
    });
    for c in &out.shapes {
        if let egui::Shape::Text(t) = &c.shape {
            texts.push(t.galley.text().to_string());
        }
    }
    assert!(
        texts
            .iter()
            .any(|t| t == "Runs in Crown Up (CU), set on the Current Position card"),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|t| t == "Position"), "{texts:?}");
    // A compact card is titled Position: the words name it so.
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.position_card(ui, true));
    });
    assert!(painted_text(&out).contains("Position"));
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| app.reserve_settings(ui));
        });
    });
    assert!(
        painted_text(&out).contains("Runs in Crown Up (CU), set on the Position card"),
        "{}",
        painted_text(&out)
    );
    // And the steps before a run.
    let out = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            reserve::pane(
                ui,
                None,
                None,
                (app.bench.test.position_card_title, ""),
                true,
                (false, [true; 4]),
            );
        });
    });
    assert!(
        painted_text(&out)
            .contains("set the position on the Position card, then press Start Test."),
        "{}",
        painted_text(&out)
    );
}

/// The chart measured again as the run goes on keeps its whole hours and
/// measures the rest on core's grid of true hours, so after several
/// refreshes it holds the hours a fresh read of the run gives, across a
/// pause ending on an hour or inside one (#642; the outside review of
/// #876 found 30 min left out).
#[test]
fn the_live_hours_match_a_fresh_read_after_each_refresh() {
    use timegrapher_core::{beats::Beat, breaks::Break, stream::BeatLog};
    let log = |duration_s: f64| BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48_000,
        duration_s,
        bph: 28_800,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..(duration_s * 8.0) as i64)
            .map(|index| Beat {
                index,
                time: index as f64 * 0.125,
                quality: 1.0,
            })
            .collect(),
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: vec![],
        by_count: vec![],
        snippets: vec![],
        sound_answers: Vec::new(),
    };
    for gap_s in [1800.0, 2700.0] {
        let breaks = vec![Break {
            audio_s: 1800.0,
            gap_s,
        }];
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.test.reserve = Some(reserve::Test::new(
            Position::DialUp,
            true,
            String::new(),
            0.0,
        ));
        app.bench.test.reserve_read_s = 0.0;
        app.bench.test.reserve_hours_s = f64::NEG_INFINITY;
        app.put_take_clock(None, None);
        app.put_take_breaks(Some(breaks.clone()), None);
        let ctx = egui::Context::default();
        let mut last = 0.0;
        for duration_s in [5000.0, 5060.0, 5400.0, 6800.0, 6860.0] {
            app.bench.recording.live = Some(LiveAnalyzer::from_log(
                log(duration_s),
                LiveConfig::default(),
            ));
            app.reserve_tick(&ctx);
            last = duration_s;
        }
        let t = app.bench.test.reserve.as_ref().unwrap();
        let fresh = power_reserve::hours(
            &log(last),
            None,
            &breaks,
            &[],
            t.heard.first_s.unwrap(),
            t.heard.last_s.unwrap(),
        );
        let live: Vec<_> = t.so_far.iter().map(|h| (h.hour, h.span_s)).collect();
        let want: Vec<_> = fresh.iter().map(|h| (h.hour, h.span_s)).collect();
        assert_eq!(live.len(), want.len(), "gap {gap_s}: {live:?} vs {want:?}");
        for (a, b) in live.iter().zip(&want) {
            assert!(
                a.0 == b.0 && (a.1 - b.1).abs() < 1e-3,
                "gap {gap_s}: {live:?} vs {want:?}"
            );
        }
    }
}

/// A take of `run_s` of beats at 3,600 bph (few, so the test is quick),
/// then a minute of silence.
pub(super) fn long_log(run_s: f64) -> BeatLog {
    let n = run_s as i64;
    BeatLog {
        lock_template_kept: false,
        rate_guessed: false,
        other_rates: Vec::new(),
        sample_rate: 48000,
        duration_s: run_s + 60.0,
        bph: 3600,
        lift_deg: 52.0,
        escapement: Default::default(),
        beats: (0..n)
            .map(|index| timegrapher_core::beats::Beat {
                index,
                time: index as f64,
                quality: 1.0,
            })
            .collect(),
        amplitude_windows: vec![],
        clipped_beats: vec![],
        clipped_samples: 0,
        jumps: vec![],
        sided: Vec::new(),
        by_count: Vec::new(),
        snippets: Vec::new(),
        sound_answers: Vec::new(),
    }
}

/// A long take that isn't a test fills the Power Reserve pane with its
/// run, hour by hour, saying where it came from and keeping nothing; a
/// short one leaves the pane as before a test.
#[test]
fn a_long_take_shows_its_run_in_the_power_reserve_pane() {
    let run = power_reserve::LONG_TAKE_S + 1800.0;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.show_log(long_log(run), "long".into(), vec![], vec![]);
    let t = app
        .bench
        .test
        .reserve
        .as_ref()
        .expect("the run of a long take");
    assert!(!app.reserve_running());
    assert!(t.saved.is_none(), "nothing kept");
    let r = t.results.as_ref().unwrap();
    assert_eq!(r.source, power_reserve::Source::LongTake);
    assert_eq!(r.ending, power_reserve::Ending::TakeEnded);
    assert_eq!(r.hours.len(), 7);
    let text = reserve::results_text(r, "", ',');
    assert!(text.contains("Read from,\"Read from a long take, not a Power Reserve Test\""));
    assert!(!text.contains("Started (UTC)"), "no start known");
    // A run from the take's start, never a power reserve.
    assert!(text.contains("Ran from the take's start,at least 6 h 29 min"));
    assert!(!text.contains("Power reserve,"));
    assert_eq!(r.ran(), "Ran at least 6 h 29 min from the take's start");
    // Its pane, shown later, grows to show the charts and table, as an
    // opened run's take does: never a sliver.
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1000.0, 700.0));
    let pass = |app: &mut TimegrapherApp| {
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.panels(ctx));
        }
    };
    pass(&mut app);
    app.reveal_pane(Pane::PowerReserve);
    pass(&mut app);
    let id = app
        .bench
        .panes_view
        .panes
        .tiles
        .find_pane(&Pane::PowerReserve)
        .unwrap();
    let tabs = app.bench.panes_view.panes.tiles.parent_of(id).unwrap();
    let tall = app
        .bench
        .panes_view
        .panes
        .tiles
        .rect(tabs)
        .unwrap()
        .height();
    assert!(tall > MIN_PANE_H + 40.0, "{tall}");

    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.show_log(
        long_log(power_reserve::LONG_TAKE_S - 600.0),
        "short".into(),
        vec![],
        vec![],
    );
    assert!(app.bench.test.reserve.is_none());
}

/// A long take lands without its charts or its run read on the window's
/// thread: the landing reads neither; the window's next frames read
/// both in the background, and what comes is what reading them on the
/// spot gives (#1014).
#[test]
fn a_long_take_lands_with_its_run_and_charts_read_in_the_background() {
    let run = power_reserve::LONG_TAKE_S + 1800.0;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.land_log(long_log(run), "long".into(), vec![], vec![]);
    assert!(
        app.bench.test.reserve.is_none(),
        "the run isn't read as the take lands"
    );
    assert!(app.bench.results.trend.is_empty(), "nor are the charts");
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let start = Instant::now();
    while app.bench.test.reserve.is_none()
        || app.bench.results.bg.trend.is_some()
        || app.bench.results.trend.is_empty()
    {
        app.take_reads_shown(&ctx);
        assert!(start.elapsed() < Duration::from_secs(60), "never came");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.bench.results.bg.reserve.is_none());
    let mut here = TimegrapherApp::with_devices(Vec::new(), None);
    here.show_log(long_log(run), "long".into(), vec![], vec![]);
    assert_eq!(app.bench.results.trend, here.bench.results.trend);
    let text = |a: &TimegrapherApp| {
        let r = a
            .bench
            .test
            .reserve
            .as_ref()
            .and_then(|t| t.results.as_ref())
            .unwrap();
        reserve::results_text(r, "", ',')
    };
    assert_eq!(text(&app), text(&here));
}

/// A long take's run, once it has come, is read again when what it
/// rests on changes: every beat masked, it goes, as a fresh reading
/// gives none; unmasked, it comes back (#1644, from an external audit).
#[test]
fn a_long_takes_run_is_read_again_when_its_masks_change() {
    let run = power_reserve::LONG_TAKE_S + 1800.0;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.land_log(long_log(run), "long".into(), vec![], vec![]);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let settle = |app: &mut TimegrapherApp, shown: bool| {
        let start = Instant::now();
        loop {
            app.take_reads_shown(&ctx);
            if app.bench.results.bg.reserve.is_none() && app.bench.test.reserve.is_some() == shown {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(60), "never came");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let text = |a: &TimegrapherApp| {
        let r = a
            .bench
            .test
            .reserve
            .as_ref()
            .and_then(|t| t.results.as_ref())
            .unwrap();
        reserve::results_text(r, "", ',')
    };
    settle(&mut app, true);
    let before = text(&app);
    app.mask(0.0, run + 60.0);
    assert!(app.long_take_reader().map(|read| read()).unwrap().is_none());
    settle(&mut app, false);
    app.set_masked(Vec::new());
    settle(&mut app, true);
    assert_eq!(text(&app), before);
}

/// A steadiness run under way that never answers.
fn steady_job_waiting() -> results::SteadyJob {
    results::SteadyJob {
        rev: Revision::default(),
        rx: std::sync::mpsc::channel().1,
    }
}

/// An idle window draws only when asked; one listening or reading a
/// batch draws every 100 ms; work on a thread of its own, each kind on its
/// own, every 100 ms, so what it gives shows with no input (Trevor's HOLD
/// on #1232); and once more on the frame it ended (Walter's). A window
/// not in use waits at least 500 ms between draws.
#[test]
fn the_window_draws_again_only_while_work_is_under_way() {
    use std::sync::mpsc::channel;
    use std::time::Duration;
    let idle = || TimegrapherApp::with_devices(Vec::new(), None);
    assert_eq!(idle().repaint_every(), None, "idle");
    // Once more at once on the frame work ended, then no more.
    assert_eq!(idle().draw_next(true, true), Some(Duration::ZERO));
    assert_eq!(idle().draw_next(false, true), None);
    // Behind another window, or minimised: no sooner than 500 ms.
    assert_eq!(
        idle().draw_next(true, false),
        Some(Duration::from_millis(500))
    );
    assert_eq!(idle().draw_next(false, false), None);
    let analysis = || AnalysisSave {
        rx: channel().1,
        progress: Default::default(),
        cancel: Default::default(),
        total_s: 1.0,
    };
    let kept = move || (PathBuf::new(), String::new(), analysis());
    type Set = Box<dyn Fn(&mut TimegrapherApp)>;
    let at = SoundKey::now(0.0, Revision::default());
    let slow: [(&str, Set); 6] = [
        (
            "sound",
            Box::new(move |a| a.bench.results.sound_job = Some((at, channel().1))),
        ),
        (
            "scope",
            Box::new(|a| a.bench.results.scope_job = Some(channel().1)),
        ),
        (
            "steady",
            Box::new(|a| a.bench.results.steady_job = Some(steady_job_waiting())),
        ),
        (
            "save",
            Box::new(|a| {
                a.bench.keeping.saving = Some(Saving {
                    thread: std::thread::spawn(|| Err(std::io::Error::other("held"))),
                    dest: PathBuf::new(),
                    parent: PathBuf::new(),
                    secs: 0.0,
                    metadata: a.bench.session.metadata_snapshot(a.save_metadata()),
                    rescan: false,
                    streamed: Streamed::No,
                })
            }),
        ),
        (
            "keep",
            Box::new(move |a| a.bench.keeping.take_keep = Some(kept())),
        ),
        (
            "analysis",
            Box::new(move |a| a.bench.keeping.analysis_save = Some(analysis())),
        ),
    ];
    for (name, set) in slow {
        let mut a = idle();
        set(&mut a);
        assert_eq!(
            a.repaint_every(),
            Some(Duration::from_millis(100)),
            "{name}"
        );
        assert_eq!(a.draw_next(true, true), Some(Duration::from_millis(100)));
        assert_eq!(a.draw_next(true, false), Some(Duration::from_millis(500)));
    }
    let mut a = idle();
    a.bench.recording.batch = Some(Batch {
        rx: channel().1,
        progress: Default::default(),
        cancel: Default::default(),
        duration_s: None,
        label: String::new(),
        started: Instant::now(),
        files: 1,
        first: String::new(),
        last: String::new(),
        stretches: Vec::new(),
        settles: Vec::new(),
        order_note: None,
    });
    assert_eq!(a.repaint_every(), Some(Duration::from_millis(100)), "batch");
    let base = std::env::temp_dir().join(format!("tg-app-repaint-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let mut a = idle();
    let _tx = super::tests::queued_capture(&mut a, &base);
    assert!(a.running());
    assert_eq!(
        a.repaint_every(),
        Some(Duration::from_millis(100)),
        "listening"
    );
    assert_eq!(
        a.draw_next(false, false),
        Some(Duration::from_millis(500)),
        "listening behind another window"
    );
    drop(a);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test whose recording fails (a full disk) ends there:
/// the pane no longer says it runs, its results are written into the take
/// it was recording into with that ending, no failed save is promised
/// again, and the take's row in Watches reads all its sound (#1380,
/// Walter's find).
#[test]
fn a_power_reserve_test_whose_recording_fails_keeps_its_run_so_far() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-fail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Reverso")).unwrap();
    let reverso = lib.find("Reverso").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&reverso);
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    let block = |s: usize| timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * s],
        at: std::time::SystemTime::now(),
    };
    r.write(&block(20)).unwrap();
    app.bench.session.recorder = Some(r);
    let _tx = super::tests::queued_capture(&mut app, &base);
    app.bench.take.position = Position::CrownLeft;
    app.bench.test.reserve = Some(crown_left_test());
    // Recording into its folder: a first save, then a second.
    app.stream_tick();
    app.wait_for_save();
    let take = app
        .bench
        .session
        .saved_to()
        .expect("recording into its folder")
        .to_path_buf();
    let rec = app.bench.session.recorder.as_mut().unwrap();
    rec.write(&block(6)).unwrap();
    app.stream_tick();
    app.wait_for_save();
    // The third fails, as on a full disk, and is promised again.
    let rec = app.bench.session.recorder.as_mut().unwrap();
    rec.write(&block(6)).unwrap();
    app.stream_tick();
    let mut s = app
        .bench
        .keeping
        .saving
        .take()
        .expect("a save into its folder");
    let copy = s.thread;
    s.thread = std::thread::spawn(move || {
        let _ = copy.join();
        Err(std::io::Error::other(
            "No space left on device (os error 28)",
        ))
    });
    app.bench.keeping.saving = Some(s);
    app.wait_for_save();
    assert!(app.bench.keeping.stream_wait.is_some());
    assert!(app.reserve_running());

    // Then the recording fails.
    app.recording_failed("No space left on device (os error 28)".into());
    assert!(!app.reserve_running(), "the pane no longer says Running");
    assert!(
        app.bench.keeping.stream_wait.is_none(),
        "nothing is tried again"
    );
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.ending, Some(power_reserve::Ending::RecordingFailed));
    assert_eq!(t.saved.as_ref(), Some(&take));
    let kept = power_reserve::Results::from_json(
        &std::fs::read_to_string(take.join(power_reserve::FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(in_the_sound(&app, t.results.clone()), Some(kept.clone()));
    assert_eq!(kept.ending, power_reserve::Ending::RecordingFailed);
    assert!(kept.sound_kept, "no keep as its analysis alone follows");
    assert!(kept
        .sentence("CL")
        .starts_with("Power reserve at least 12 s in CL."));
    // Its row reads the take as its folder holds it, not as first saved.
    let row = app.open_watch().unwrap().takes[0].clone();
    let length = row.duration_s.expect("a length");
    // The failing save's thread wrote its copy before failing here.
    assert!(length >= 26.0 - 0.01, "{length}");
    assert!(watches::take_line(
        &row,
        None,
        None,
        timegrapher_core::position_names::PositionNames::Crown
    )
    .starts_with(
        "Power Reserve at least 12 s · The recording was cut off while the watch still ran"
    ));

    // Opened again, the take brings its run back to the pane.
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&take);
    let back = again.bench.test.reserve.as_ref().expect("its results");
    assert!(!again.reserve_running());
    assert_eq!(back.results.as_ref(), Some(&kept));
    let _ = std::fs::remove_dir_all(&base);
}

/// A failed save into the take, once its recording has failed, promises
/// nothing more (#1380).
#[test]
fn a_save_failing_after_the_recording_failed_promises_no_retry() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-noretry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let r = Recorder::start(&base.join("unsaved"), info).unwrap();
    app.bench.session.recorder = Some(r);
    app.bench
        .session
        .recording_failed(0.0, "No space left on device (os error 28)".into());
    app.save_failed(Streamed::Yes, &base.join("take"), "No space left".into());
    assert!(app.bench.keeping.stream_wait.is_none());
    let said = app.message.clone().unwrap().0;
    assert!(said.contains("recovery folder"), "{said}");
    assert!(!said.contains("tried again"), "{said}");
    let _ = std::fs::remove_dir_all(&base);
}

/// Results the full disk kept out of the take are written a minute
/// later, and until then tried again each minute (#1380).
#[test]
fn a_failed_runs_results_are_written_again_a_minute_later() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let take = base.join("take");
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut t = crown_left_test();
    t.ending = Some(power_reserve::Ending::RecordingFailed);
    t.finish(|s| s);
    let long_ago = Instant::now() - STREAM_RETRY;
    t.unwritten = Some((take.clone(), long_ago));
    app.bench.test.reserve = Some(t);
    let ctx = egui::Context::default();
    // Still no room (here, no folder): tried again a minute on.
    app.reserve_tick(&ctx);
    let t = app.bench.test.reserve.as_ref().unwrap();
    let (_, at) = t.unwritten.clone().expect("still to write");
    assert!(at > long_ago);
    assert!(t.saved.is_none());
    // An idle window draws for the next try on its own (#1405).
    let next = app.repaint_every().expect("a draw for the next try");
    assert!(next > STREAM_RETRY / 2 && next <= STREAM_RETRY, "{next:?}");
    // Not tried again before the minute is up.
    app.reserve_tick(&ctx);
    let (_, again) = app
        .bench
        .test
        .reserve
        .as_ref()
        .unwrap()
        .unwritten
        .clone()
        .unwrap();
    assert_eq!(again, at, "no try before the minute");
    // Three quarters of the minute gone: the draw comes at the time left.
    app.bench.test.reserve.as_mut().unwrap().unwritten =
        Some((take.clone(), Instant::now() - STREAM_RETRY * 3 / 4));
    let left = app.repaint_every().expect("a draw for the next try");
    assert!(left <= STREAM_RETRY / 4, "{left:?}");
    // Room again: written.
    std::fs::create_dir_all(&take).unwrap();
    app.bench.test.reserve.as_mut().unwrap().unwritten = Some((take.clone(), long_ago));
    app.reserve_tick(&ctx);
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert!(t.unwritten.is_none());
    assert_eq!(t.saved.as_ref(), Some(&take));
    assert_eq!(app.repaint_every(), None, "nothing left to try");
    let kept = power_reserve::Results::from_json(
        &std::fs::read_to_string(take.join(power_reserve::FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(kept.ending, power_reserve::Ending::RecordingFailed);
    let _ = std::fs::remove_dir_all(&base);
}

/// A run on an automatic rate that reaches the watch's stop keeps its
/// hour table: the silence before the stop lets the rate go, and the
/// hours are read at the rate the run ran at (#1394, Walter's find).
#[test]
fn a_run_on_an_automatic_rate_keeps_its_hours_at_the_stop() {
    let cfg = SynthConfig {
        duration_s: 90.0,
        bph: 21_600,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let auto = LiveConfig::default();
    assert!(auto.analysis.bph.is_none(), "the rate on Auto");
    app.bench.recording.live = Some(LiveAnalyzer::new(48_000, auto));
    app.bench.test.reserve = Some(reserve::Test::new(
        Position::DialUp,
        true,
        String::new(),
        0.0,
    ));
    app.bench.test.reserve_read_s = 0.0;
    let ctx = egui::Context::default();
    // Then silence, in a few long blocks so the test is quick.
    let silence = vec![0.0f32; 48_000 * 20];
    let sound = ticks.chunks(48_000).chain(std::iter::repeat_n(
        silence.as_slice(),
        (power_reserve::STOP_AFTER_S / 20.0) as usize + 3,
    ));
    for s in sound {
        app.bench.recording.live.as_mut().unwrap().push(s);
        app.reserve_tick(&ctx);
        if !app.reserve_running() {
            break;
        }
    }
    assert_eq!(
        app.bench.recording.live.as_ref().unwrap().bph(),
        None,
        "the rate let go"
    );
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.ending, Some(power_reserve::Ending::Stopped));
    assert_eq!(t.bph, Some(21_600));
    let r = t.results.as_ref().expect("its results");
    assert!(!r.hours.is_empty(), "its hour table");
}

/// With the window not drawing (minimised, a locked screen), the
/// listening thread alone ends a Power Reserve Test at the watch's stop:
/// no frame is drawn, and the test still ends there (#1647, from an
/// external audit).
#[test]
fn the_listening_thread_ends_a_power_reserve_test_without_frames() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-pump-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let cfg = SynthConfig {
        duration_s: 90.0,
        bph: 21_600,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.live = Some(LiveAnalyzer::new(48_000, LiveConfig::default()));
    let tx = queued_capture(&mut app, &base);
    app.bench.test.reserve = Some(reserve::Test::new(
        Position::DialUp,
        true,
        String::new(),
        0.0,
    ));
    app.bench.test.reserve_read_s = 0.0;
    let silence = vec![0.0f32; 48_000 * 20];
    let sound = ticks.chunks(48_000).chain(std::iter::repeat_n(
        silence.as_slice(),
        (power_reserve::STOP_AFTER_S / 20.0) as usize + 3,
    ));
    for s in sound {
        app.bench.recording.live.as_mut().unwrap().push(s);
        // Pushed straight in, so mark it as arrived: otherwise a slow run
        // finds the input silent for 3 s and stops listening first.
        app.bench.recording.audio_at = Some(Instant::now());
        // The listening thread's turn; never a frame's.
        app.pump();
        if !app.reserve_running() {
            break;
        }
    }
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.ending, Some(power_reserve::Ending::Stopped));
    assert!(t.results.is_some(), "its results");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// Let the frames come until a long take's run is read for the Power
/// Reserve pane.
fn reserve_read(app: &mut TimegrapherApp, ctx: &egui::Context) {
    let start = Instant::now();
    app.take_reads_shown(ctx);
    let reading = |app: &TimegrapherApp| {
        let bg = &app.bench.results.bg;
        bg.reserve_live.is_some() || !app.running() && bg.reserve.is_some()
    };
    while reading(app) {
        assert!(start.elapsed() < Duration::from_secs(60), "never came");
        std::thread::sleep(Duration::from_millis(5));
        app.take_reads_shown(ctx);
    }
}

/// Ten minutes masked while listening, in an hour of a long take read
/// before: that hour is not kept from the reading before, but reads as the
/// opened take's does (#3494).
#[test]
fn a_mask_drawn_on_a_long_quick_listen_reaches_the_hours_read_before() {
    let base = std::env::temp_dir().join(format!("tg-live-reserve-mask-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let log = || long_log(power_reserve::LONG_TAKE_S + 1800.0);
    let hours = |a: &TimegrapherApp| {
        let t = a.bench.test.reserve.as_ref();
        t.and_then(|t| t.results.as_ref()).unwrap().hours.clone()
    };
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.land_log(log(), "long".into(), vec![], vec![]);
    let _tx = queued_capture(&mut app, &base);
    app.show_pane(Pane::PowerReserve, true);
    reserve_read(&mut app, &ctx);
    let heard = hours(&app)[1].read_s;
    let mask = vec![(5000.0, 5600.0)];
    app.set_masked(mask.clone());
    app.bench.results.bg.reserve_live_s -= power_reserve::READ_AGAIN_S;
    reserve_read(&mut app, &ctx);
    let mut here = TimegrapherApp::with_devices(Vec::new(), None);
    here.show_log(log(), "long".into(), vec![], vec![]);
    here.set_masked(mask);
    reserve_read(&mut here, &ctx);
    assert!(hours(&app)[1].read_s < heard - 500.0);
    assert_eq!(hours(&app), hours(&here));
    app.bench.recording.capture = None;
    let _ = std::fs::remove_dir_all(&base);
}

/// Good beats masked by hand, in the middle and at the end of an opened
/// long take, are no pause and no stop. A silence with a settling in it
/// is a pause still (#4379).
#[test]
fn a_long_takes_run_counts_a_settlings_silence_and_not_a_masks() {
    let run = power_reserve::LONG_TAKE_S + 1800.0;
    let mut log = long_log(run);
    log.beats
        .retain(|b| !(10_000.5..10_040.0).contains(&b.time));
    let restarted = vec![(0.0, Position::DialUp), (10_005.0, Position::DialUp)];
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let settles = vec![(10_005.0, 10_025.0)];
    app.show_log(log, "long".into(), restarted, settles);
    let settling = app.settlings(f64::MAX);
    assert!(settling.contains(&(10_005.0, 10_025.0)), "{settling:?}");
    app.set_masked(vec![(1200.5, 1920.5), (run - 660.5, run + 60.0)]);
    app.bench.test.reserve = None;
    app.reserve_from_long_take();
    let t = app.bench.test.reserve.as_ref();
    let r = t.and_then(|t| t.results.as_ref()).unwrap();
    let pauses: Vec<_> = r.pauses.iter().map(|p| (p.from_s, p.to_s)).collect();
    assert_eq!(pauses, [(10_000.0, 10_040.0)]);
    assert_eq!(r.ending, power_reserve::Ending::TakeEnded);
    assert_eq!(r.last_beat_s, run - 661.0);
}

/// An opened run says that its beats stopped and came back, in its title and
/// in the Info panel: a Power Reserve Test's take, and a long take read as a
/// run (#4429).
#[test]
fn an_opened_run_says_its_beats_stopped_and_came_back() {
    let names = timegrapher_core::position_names::PositionNames::Crown;
    let says = |app: &TimegrapherApp, pauses: usize| {
        let t = app.bench.test.reserve.as_ref().expect("a run opened");
        assert_eq!(t.results.as_ref().unwrap().pauses.len(), pauses);
        let title = reserve::run_title(t);
        let lines = reserve::info_lines_in(t, "", &[], names);
        let line = lines.iter().find(|l| l.starts_with("Beats stopped"));
        (title, line.cloned())
    };
    // The test's take opened from its folder, without a pause and with two.
    let dir = std::env::temp_dir().join(format!("tg-app-restarts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut r = reserve::finished_run(3).results.unwrap();
    for n in [0, 2] {
        r.pauses = [(5.0, 40.0), (50.0, 90.0)][..n]
            .iter()
            .map(|&(from_s, to_s)| power_reserve::Pause { from_s, to_s })
            .collect();
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        open_with_results(&mut app, &dir, Some(&r.to_json()));
        assert!(app.reserve_is_test());
        let (title, line) = says(&app, n);
        assert_eq!(
            title.ends_with(" \u{b7} Restarted 2 times"),
            n == 2,
            "{title}"
        );
        assert_eq!(title.contains("Restarted"), n == 2, "{title}");
        let said = line.map(|l| l.starts_with("Beats stopped and came back 2 times on the way."));
        assert_eq!(said, (n == 2).then_some(true));
    }
    let _ = std::fs::remove_dir_all(&dir);

    // A long take whose beats stop for 40 s.
    let mut log = long_log(power_reserve::LONG_TAKE_S + 1800.0);
    log.beats
        .retain(|b| !(10_000.5..10_040.0).contains(&b.time));
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.show_log(log, "long".into(), vec![], vec![]);
    assert!(!app.reserve_is_test());
    let (title, line) = says(&app, 1);
    assert!(
        title.ends_with("Take ended \u{b7} Restarted once"),
        "{title}"
    );
    let line = line.expect("said in the Info panel");
    assert!(
        line.starts_with("Beats stopped and came back 1 time on the way."),
        "{line}"
    );
}

/// An opened test given a wind a day before it began says at once what was
/// heard and from when, never a power reserve, and one given full wind
/// says it as before (#4516).
#[test]
fn an_opened_run_follows_the_wind_set_on_its_take() {
    let dir = std::env::temp_dir().join(format!("tg-app-run-wind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let r = reserve::finished_run(3).results.unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    open_with_results(&mut app, &dir, Some(&r.to_json()));
    let run = |app: &TimegrapherApp| {
        let t = app.bench.test.reserve.as_ref().expect("a run opened");
        t.results.as_ref().unwrap().sentence("DU")
    };
    for (wind_h, says) in [
        (Some(24.0), "Ran "),
        (Some(0.0), "Power reserve "),
        (Some(24.0), "Ran "),
        (None, "Power reserve "),
    ] {
        app.set_take_wind(&dir, wind_h);
        let said = run(&app);
        assert!(said.starts_with(says), "{wind_h:?}: {said}");
        assert_eq!(
            said.contains(", from 24 h after winding. "),
            says == "Ran ",
            "{said}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A run on show, its take filed under a watch that gives it its wind, says
/// so as its card and file do, and no longer once it is moved out again,
/// with its hours being read again meanwhile or not (#4633).
#[test]
fn an_opened_run_follows_the_wind_a_move_gives_its_take() {
    let base = std::env::temp_dir().join(format!("otg-app-run-moved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    let mut w = library::Watch::new("Pepsi");
    w.full_wind = Some("2026-10-27T10:48:00Z".into());
    lib.add(&w).unwrap();
    let takes = lib.unsorted_dir().unwrap();
    drop(lib);
    let ctx = egui::Context::default();
    let r = reserve::finished_run(3).results.unwrap();
    for reading in [false, true] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(root.clone()));
        let take = takes.join(format!("run {reading}"));
        std::fs::create_dir_all(&take).unwrap();
        let about = r#"{"watch": "", "started_utc": "2026-10-27T14:00:00Z"}"#;
        std::fs::write(take.join("session.json"), about).unwrap();
        open_with_results(&mut app, &take, Some(&r.to_json()));
        let mut at = take;
        for (id, says, card) in [
            (w.id.as_str(), "from 3.2 h after winding", Some(3.2)),
            ("", "Power reserve ", None),
        ] {
            if reading {
                app.old_hours_shown(&ctx);
                app.set_lift(app.bench.take.lift_deg - 4.0);
                app.old_hours_shown(&ctx);
                assert!(app.bench.results.bg.old_hours.is_some());
            }
            app.move_take(&at, id);
            at = PathBuf::from(&app.bench.keeping.opened_path);
            assert_eq!(app.shown_wind(), Some(card), "{:?}", app.message);
            let t = Instant::now();
            while app.old_hours_reader().is_some() {
                assert!(t.elapsed().as_secs() < 60, "still reading");
                app.old_hours_shown(&ctx);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let said = run_shown(&app).sentence("DU");
            assert!(said.contains(says), "{reading}: {said}");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The same for a run just ended, its take the session's own, saved with no
/// wind and never opened (Vernon 412 on #4663).
#[test]
fn a_run_just_ended_follows_the_wind_a_move_gives_its_take() {
    let (mut app, base, _tx) = reserve_listening("moved-held", |a| {
        a.watches_view.watch_open = None;
        a.watches_view.unsorted_open = true;
        a.bench.take.watch.clear();
    });
    app.stop_listening();
    app.save_again();
    app.wait_for_save();
    frames_until(&mut app, |a| a.stop_read_waits().is_none());
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    let wound = std::time::SystemTime::now() - std::time::Duration::from_secs(11_520);
    let Ok(Some(lib)) = &mut app.library else {
        panic!("no library")
    };
    let mut w = lib.find("Reverso").unwrap().watch.clone();
    w.full_wind = Some(timegrapher_core::recorder::utc(wound));
    lib.update(&w).unwrap();
    assert!(run_shown(&app).sentence("DU").starts_with("Power reserve "));
    app.move_take(&take, &w.id);
    let began = std::time::Instant::now();
    while app.bench.session.saved_to() == Some(&take) {
        assert!(began.elapsed().as_secs() < 60, "{:?}", app.message);
        app.poll();
        app.move_when_read();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(app.take_on_show(), None, "the session's own, not opened");
    let said = run_shown(&app).sentence("DU");
    assert!(said.contains("from 3.2 h after winding"), "{said}");
    app.bench.session.discard_recording();
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// While listening, a long take that isn't a test fills the Power Reserve
/// pane as an opened one does, read in the background and again a
/// minute of take later, never written into the take or naming it as a
/// test; a short one leaves the pane as before a test. Where listening
/// stops, it is read once more.
#[test]
fn a_long_quick_listen_shows_its_run_so_far_in_the_power_reserve_pane() {
    let base = std::env::temp_dir().join(format!("tg-live-reserve-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let settle = |app: &mut TimegrapherApp| reserve_read(app, &ctx);

    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.land_log(
        long_log(power_reserve::LONG_TAKE_S - 600.0),
        "short".into(),
        vec![],
        vec![],
    );
    let _tx = queued_capture(&mut app, &base);
    assert!(app.running());
    app.show_pane(Pane::PowerReserve, true);
    settle(&mut app);
    assert!(
        app.bench.test.reserve.is_none(),
        "a short take leaves the pane"
    );

    let run = power_reserve::LONG_TAKE_S + 1800.0;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.land_log(long_log(run), "long".into(), vec![], vec![]);
    let _tx = queued_capture(&mut app, &base);
    // Its pane hidden, no reading of it is made (#3494).
    app.take_reads_shown(&ctx);
    assert!(app.bench.results.bg.reserve_live.is_none());
    app.show_pane(Pane::PowerReserve, true);
    // While it is first read, that is said, never the words for no run.
    app.take_reads_shown(&ctx);
    let words = |app: &mut TimegrapherApp| {
        painted_text(&ctx.run(screen(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.reserve_pane(ui));
        }))
    };
    assert_eq!(words(&mut app), "Reading the run so far…");
    settle(&mut app);
    assert!(!words(&mut app).contains("Reading the run"));
    assert!(!app.reserve_running());
    assert!(!app.reserve_is_test());
    let r = app
        .bench
        .test
        .reserve
        .as_ref()
        .and_then(|t| t.results.as_ref())
        .unwrap();
    assert_eq!(r.source, power_reserve::Source::LongTake);
    assert_eq!(r.hours.len(), 7);
    // A run so far: the take hasn't ended (Walter's HOLD on #1475).
    assert_eq!(r.ending, power_reserve::Ending::Listening);
    assert_eq!(
        app.bench.test.reserve.as_ref().unwrap().ending,
        Some(power_reserve::Ending::Listening)
    );
    assert!(!r.sentence("DU").contains("The take ended"));
    let mut here = TimegrapherApp::with_devices(Vec::new(), None);
    here.show_log(long_log(run), "long".into(), vec![], vec![]);
    let run = |a: &TimegrapherApp| {
        let t = a.bench.test.reserve.as_ref();
        t.and_then(|t| t.results.clone()).unwrap()
    };
    let text = |a: &TimegrapherApp| reserve::results_text(&run(a), "", ',');
    let so_far = |a: &TimegrapherApp| reserve::results_text(&run(a).still_listening(), "", ',');
    assert_eq!(text(&app), so_far(&here), "as the opened take reads it");
    // Nothing of it goes into the take.
    assert!(app.results_files().unwrap().is_empty());
    // Not read again until a minute of take has come.
    app.take_reads_shown(&ctx);
    assert!(app.bench.results.bg.reserve_live.is_none());
    app.bench.results.bg.reserve_live_s -= power_reserve::READ_AGAIN_S;
    app.take_reads_shown(&ctx);
    assert!(
        app.bench.results.bg.reserve_live.is_some(),
        "read again a minute on"
    );
    settle(&mut app);
    assert_eq!(text(&app), so_far(&here));
    // Stopped: read once more, and kept.
    app.bench.recording.capture = None;
    assert!(app.bench.results.bg.reserve.is_some());
    settle(&mut app);
    assert_eq!(text(&app), text(&here));
    let _ = std::fs::remove_dir_all(&base);
}

/// The Power Reserve pane's Info stays as it was left, through the
/// settings, as the Steadiness panes' does (Trevor's review of #1538).
#[test]
fn the_reserve_info_is_kept_in_the_settings() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(!app.bench.panes_view.reserve_info);
    app.bench.panes_view.reserve_info = true;
    let mut back = TimegrapherApp::with_devices(Vec::new(), None);
    back.apply_settings(app.settings());
    assert!(back.bench.panes_view.reserve_info);
    app.bench.panes_view.reserve_info = false;
    back.apply_settings(app.settings());
    assert!(!back.bench.panes_view.reserve_info);
    // The Positions Test pane's Info, the same way (#1528).
    assert!(!back.bench.panes_view.positions_info);
    app.bench.panes_view.positions_info = true;
    back.apply_settings(app.settings());
    assert!(back.bench.panes_view.positions_info && !back.bench.panes_view.reserve_info);
}

/// A Power Reserve Test with Analysis Only picked, its 28 s of a ticking
/// watch sent from the microphone, then `end` (Stop, or the recording
/// failing): the take it keeps in the watch's takes.
fn analysis_only_run(tag: &str, end: fn(&mut TimegrapherApp)) -> (PathBuf, PathBuf, PathBuf) {
    let (mut app, base, recording, tx) = analysis_only_heard(tag);
    end(&mut app);
    let take = kept_take(&mut app);
    assert_eq!(app.bench.session.saved_to(), Some(take.as_path()));
    assert_eq!(app.unsaved_s(), 0.0);
    // A quit that can't ask leaves no recording behind (Walter's find): it
    // has no sound to offer back. A failed one stays for recovery.
    let failed = app.bench.session.recording_fault().is_some();
    app.bench.session.keep_recording();
    assert_eq!(recording.exists(), failed);
    drop(tx);
    (base, recording, take)
}

/// A Power Reserve Test with Analysis Only picked in a new library, and
/// 28 s of a ticking watch heard from the microphone: the app, its
/// folder, the recording's folder and the microphone.
fn analysis_only_heard(
    tag: &str,
) -> (
    TimegrapherApp,
    PathBuf,
    PathBuf,
    std::sync::mpsc::Sender<Event>,
) {
    analysis_only_heard_with(tag, 28.0, |_| {})
}

/// [`analysis_only_heard`], `secs` of sound, with `before` done to the
/// recording's folder before the test starts.
fn analysis_only_heard_with(
    tag: &str,
    secs: f64,
    before: fn(&Path),
) -> (
    TimegrapherApp,
    PathBuf,
    PathBuf,
    std::sync::mpsc::Sender<Event>,
) {
    let (mut app, base, recording, tx) = analysis_only_ready(tag, before);
    let cfg = SynthConfig {
        duration_s: secs,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    hear(&mut app, &tx, &ticks, None);
    (app, base, recording, tx)
}

/// A Power Reserve Test with Analysis Only picked in a new library, begun
/// with nothing heard yet: the app, its folder, the recording's folder
/// (`before` done to it first) and the microphone.
fn analysis_only_ready(
    tag: &str,
    before: fn(&Path),
) -> (
    TimegrapherApp,
    PathBuf,
    PathBuf,
    std::sync::mpsc::Sender<Event>,
) {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&pepsi);
    app.reset_session(48000, "test".into());
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let r = Recorder::start(&base.join("unsaved"), info).unwrap();
    let recording = r.dir().to_path_buf();
    app.bench.session.recorder = Some(r);
    before(&recording);
    let tx = queued_capture(&mut app, &base);
    app.bench.take.position = Position::CrownLeft;
    app.bench.test.reserve_keep_sound = false;
    app.begin_reserve();
    assert!(app.kept_running(), "{:?}", app.message);
    assert!(!app.bench.test.reserve.as_ref().unwrap().keep_sound);
    assert!(!app.streams(), "no sound goes into the take's folder");
    (app, base, recording, tx)
}

/// A Power Reserve Test's hours have the temperature logged while it runs,
/// and in the results made at Stop (#739).
#[test]
fn a_power_reserve_tests_hours_have_the_temperature_logged() {
    let (mut app, base, _recording, tx) = analysis_only_ready("warm", |_| {});
    let sensor = &app.probe.sensor;
    sensor.set(|now| now.status = timegrapher_core::temperature::sensor::Status::Connected);
    for i in 0..30 {
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_millis(2500 + 1000 * i);
        sensor.take(at, 22.5);
    }
    app.note_settings();
    let cfg = SynthConfig {
        duration_s: 28.0,
        ..Default::default()
    };
    hear(
        &mut app,
        &tx,
        &generate(&cfg, |_| 280.0, |_| 0.0).samples,
        None,
    );
    let (hours, _) = app.reserve_hours_reader((1.0, 27.0), 0).unwrap()();
    assert_eq!(hours[0].temperature_c, Some(22.5), "running");
    app.stop_listening();
    let take = kept_take(&mut app);
    let results = power_reserve::read_in(&take).unwrap().unwrap();
    assert_eq!(results.hours[0].temperature_c, Some(22.5), "at Stop");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// `heard` sent to `app` from the microphone `tx`, in the 20 ms blocks a
/// microphone sends, with `lost` frames dropped before block `at` when
/// `stall` is `Some((at, lost))`; and read.
fn hear(
    app: &mut TimegrapherApp,
    tx: &std::sync::mpsc::Sender<Event>,
    heard: &[f32],
    stall: Option<(usize, u64)>,
) {
    let secs = heard.len() as f64 / 48000.0;
    for (k, s) in heard.chunks(960).enumerate() {
        if let Some((_, lost)) = stall.filter(|(at, _)| *at == k) {
            tx.send(Event::Lost(lost)).unwrap();
        }
        tx.send(Event::Audio(timegrapher_core::capture::Block {
            samples: s.to_vec(),
            at: std::time::UNIX_EPOCH + std::time::Duration::from_millis(2000 + 20 * k as u64),
        }))
        .unwrap();
    }
    for _ in 0..3000 {
        app.poll_for(std::time::Duration::from_millis(200));
        // The test reads its beats as the window's frames would.
        app.reserve_follow();
        if app.heard_s() >= secs - 0.1 {
            break;
        }
    }
    assert!(
        app.heard_s() >= secs - 0.1,
        "{} {:?}",
        app.heard_s(),
        app.message
    );
}

/// The ended test's take, once written.
fn kept_take(app: &mut TimegrapherApp) -> PathBuf {
    assert!(
        app.repaint_every().is_some(),
        "an idle window draws again to collect the write (Walter's find)"
    );
    for _ in 0..3000 {
        app.reserve_follow();
        if app
            .bench
            .test
            .reserve
            .as_ref()
            .is_some_and(|t| t.saved.is_some())
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let take = app
        .bench
        .test
        .reserve
        .as_ref()
        .and_then(|t| t.saved.clone())
        .unwrap_or_else(|| panic!("its take kept, {:?}", app.message));
    assert!(!app.kept_running());
    take
}

/// Every file under `dir` that is sound.
fn sound_files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            found.extend(sound_files(&p));
        } else if timegrapher_core::take::is_sound(&p)
            || p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("audio-")
        {
            found.push(p);
        }
    }
    found
}

/// A Power Reserve Test kept as its analysis only reads its sound as it
/// comes and never writes it: stopped, its take holds its analysis, its
/// results and a session file saying it keeps no sound, and no sound is
/// written anywhere; opened again, it brings its run back (#1514).
#[test]
fn a_power_reserve_test_kept_as_analysis_only_never_writes_its_sound() {
    let (base, recording, take) = analysis_only_run("ao-live", TimegrapherApp::stop_listening);
    assert!(take
        .join(analysis_take::DIR)
        .join(analysis_take::HEADER)
        .is_file());
    assert!(take.join(power_reserve::FILE).is_file());
    let manifest = std::fs::read_to_string(take.join(MANIFEST)).unwrap();
    assert!(manifest.contains("audio = false"), "{manifest}");
    assert_eq!(sound_files(&take), Vec::<PathBuf>::new());
    assert!(!recording.exists(), "its recording let go once quit");
    assert!(!timegrapher_core::checkpoint::exists(&recording));
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.start_batch(&take);
    let back = again.bench.test.reserve.as_ref().expect("its results");
    assert!(!back.results.as_ref().unwrap().sound_kept);
    let _ = std::fs::remove_dir_all(&base);
}

/// #3742: one its stand couldn't turn back, kept as its analysis only,
/// still says why it stopped, over where it is kept.
#[test]
fn an_analysis_only_test_its_stand_stopped_still_says_why() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-stand");
    app.not_turned_back("unplugged".into());
    let why = app.message.clone().unwrap().0;
    kept_take(&mut app);
    let (all, error) = app.message.clone().unwrap();
    let kept = all.strip_prefix(&format!("{why}\n"));
    assert!(
        error && kept.is_some_and(|k| k.starts_with("Kept ")),
        "{all}"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// #3896, Felix 89: Remove Station ends an Analysis Only run started by
/// hand as Stop Test does. Its analysis is kept in the watch, or in Unsorted
/// Takes with none picked, and the question says so, promising no sound.
#[test]
fn remove_station_keeps_an_analysis_only_runs_analysis() {
    for picked in [true, false] {
        let (mut app, base, recording, _tx) = analysis_only_heard(&format!("ao-remove-{picked}"));
        if !picked {
            app.watches_view.pick(watches_view::Picked::UNSORTED);
        }
        let place = if picked { "Pepsi" } else { "Unsorted Takes" };
        let takes = app.reserve_takes_dir().unwrap();
        app.add_station();
        app.station_tabs_settled();
        app.remove_station_asked(0);
        assert_eq!(app.confirm.take(), Some(Confirm::CloseBench), "asked");
        assert_eq!(
            app.close_bench_text(),
            format!(
                "Station 1 is listening. Removing it stops it and closes its tab. Its Power \
                 Reserve Test ends, and its analysis is kept in {place}."
            )
        );
        app.close_bench_now(false);
        assert_eq!(app.stations.len(), 1, "{:?}", app.message);
        let take = the_take_in(&takes);
        assert!(take.join(analysis_take::DIR).is_dir());
        assert!(take.join(power_reserve::FILE).is_file());
        assert!(!recording.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// The one take in `takes`.
fn the_take_in(takes: &Path) -> PathBuf {
    let mut all: Vec<_> = std::fs::read_dir(takes)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.join(MANIFEST).is_file())
        .collect();
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0)
}

/// #3896: an analysis that can't be written is held by the app alone, so
/// its station stays until it is.
#[test]
fn a_station_stays_until_its_analysis_is_written() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-remove-fails");
    let takes = app.reserve_takes_dir().unwrap();
    let _ = std::fs::remove_dir_all(&takes);
    std::fs::write(&takes, "in its place").unwrap();
    app.add_station();
    app.station_tabs_settled();
    app.remove_station_asked(0);
    app.confirm = None;
    app.close_bench_now(false);
    assert_eq!(app.stations.len(), 2, "stays");
    let said = app.message.clone().unwrap().0;
    assert!(said.contains("written again in a minute"), "{said}");
    std::fs::remove_file(&takes).unwrap();
    app.kept_write_now();
    kept_take(&mut app);
    app.remove_station_asked(0);
    assert_eq!((app.confirm.clone(), app.stations.len()), (None, 1));
    the_take_in(&takes);
    let _ = std::fs::remove_dir_all(&base);
}

/// Save in the question a failed write asks tries that write again, never
/// a copy of sound the run doesn't keep, whose folder would stand in the
/// analysis's place (Felix 88 on #3985). So it does where the write was
/// refused before it began.
#[test]
fn save_in_the_question_writes_the_analysis_of_a_run_that_keeps_no_sound() {
    for refused in [false, true] {
        let (mut app, base, _, _tx) = analysis_only_heard(&format!("ao-remove-save-{refused}"));
        let takes = app.reserve_takes_dir().unwrap();
        let _ = std::fs::remove_dir_all(&takes);
        match (refused, app.library.as_mut()) {
            (true, Ok(Some(l))) => l.read_only = Some("it can only be read".into()),
            _ => std::fs::write(&takes, "in its place").unwrap(),
        }
        app.add_station();
        app.station_tabs_settled();
        app.remove_station_asked(0);
        app.confirm = None;
        app.close_bench_now(false);
        app.remove_station_asked(0);
        assert_eq!(app.confirm, Some(Confirm::CloseBench), "asked again");
        let said = app.confirm_text(None, false, false);
        let want = "This test's 0:28 of analysis hasn't been saved and will be thrown away.";
        assert_eq!(said, want);
        press_in(&mut app, "Save", |a, ctx| a.confirm_dialog(ctx));
        assert_eq!(app.stations.len(), 2, "{refused}: still can't be written");
        assert_eq!(app.confirm, Some(Confirm::CloseBench), "still asks");
        match (refused, app.library.as_mut()) {
            (true, Ok(Some(l))) => l.read_only = None,
            _ => std::fs::remove_file(&takes).unwrap(),
        }
        press_in(&mut app, "Save", |a, ctx| a.confirm_dialog(ctx));
        assert_eq!(
            (app.confirm.clone(), app.stations.len()),
            (None, 1),
            "{refused}: {:?}",
            app.message
        );
        assert!(the_take_in(&takes).join(analysis_take::DIR).is_dir());
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Save on a run that keeps no sound leaves it running, writes it once it
/// has ended, answering where to keep it, and waits for a write under way.
#[test]
fn save_leaves_a_run_that_keeps_no_sound_going_and_answers_where_it_goes() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-save");
    app.save_again();
    assert!(app.running() && app.kept_running(), "still going");
    app.watches_view.pick(watches_view::Picked::UNSORTED);
    app.end_reserve();
    assert!(app.bench.test.test_keep.is_some(), "asked where it goes");
    app.save_again();
    assert!(
        app.bench.test.test_keep.is_none(),
        "answered: Unsorted Takes"
    );
    app.save_again();
    let said = app.message.as_ref().unwrap().0.clone();
    assert!(said.starts_with("Writing the test's take"), "{said}");
    app.wait_for_kept();
    assert!(!app.kept_waits());
    let _ = std::fs::remove_dir_all(&base);
}

/// Quit asks about an Analysis Only run on any tab. Save ends it and keeps
/// its take; Quit Without Saving lets it go (#4091).
#[test]
fn quit_asks_about_a_run_that_keeps_no_sound_on_any_tab() {
    for (hidden, ended, press) in [
        (true, false, "Save"),
        (true, true, "Save"),
        (true, false, "Quit Without Saving"),
        (false, false, "Save"),
    ] {
        let (mut app, base, recording, _tx) = analysis_only_heard("ao-quit");
        if ended {
            app.watches_view.pick(watches_view::Picked::UNSORTED);
            app.stop_listening();
            assert!(app.bench.test.test_keep.is_some(), "asked where it goes");
        }
        let takes = app.reserve_takes_dir().unwrap();
        app.add_station();
        app.station_tabs_settled();
        app.show_bench(usize::from(hidden));
        assert!(!closes(&mut app), "{hidden}: asked");
        assert_eq!(app.shown_at, 0, "the run's tab shows");
        let said = app.confirm_text(None, false, false);
        assert!(
            said.contains(" 0:28 of analysis hasn't been saved"),
            "{said}"
        );
        assert!(quit_answer(&mut app, press), "{press}: closes");
        eframe::App::on_exit(&mut app, None);
        if press == "Save" {
            let take = the_take_in(&takes);
            assert!(take.join(analysis_take::DIR).is_dir());
            assert!(take.join(power_reserve::FILE).is_file());
        } else {
            assert_eq!(takes.read_dir().map_or(0, Iterator::count), 0, "let go");
        }
        assert!(!recording.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #4091, Vernon 418: an Analysis Only run that has ended but couldn't be
/// written is asked about on another tab too, until Save writes it.
#[test]
fn quit_asks_about_an_analysis_that_could_not_be_written() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-quit-fails");
    let takes = app.reserve_takes_dir().unwrap();
    let _ = std::fs::remove_dir_all(&takes);
    std::fs::write(&takes, "in its place").unwrap();
    app.stop_listening();
    app.wait_for_kept();
    assert!(app.kept_waits() && !app.kept_running(), "its write failed");
    app.add_station();
    app.station_tabs_settled();
    app.show_bench(1);
    assert!(!closes(&mut app));
    assert_eq!(app.shown_at, 0);
    assert!(!quit_answer(&mut app, "Save"), "still can't be written");
    std::fs::remove_file(&takes).unwrap();
    assert!(quit_answer(&mut app, "Save"), "{:?}", app.message);
    the_take_in(&takes);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Mac Dock's Quit and a logout can't be asked about: an Analysis Only
/// run on any tab is kept as Stop Test keeps it (#4091).
#[test]
fn a_quit_that_cannot_ask_keeps_a_run_that_keeps_no_sound() {
    for (hidden, picked, ended) in [
        (true, true, false),
        (false, true, false),
        (false, false, false),
        (true, false, true),
    ] {
        let (mut app, base, _, _tx) = analysis_only_heard("ao-dock");
        if !picked {
            app.watches_view.pick(watches_view::Picked::UNSORTED);
        }
        if ended {
            app.stop_listening();
        }
        let takes = app.reserve_takes_dir().unwrap();
        app.add_station();
        app.station_tabs_settled();
        app.show_bench(usize::from(hidden));
        eframe::App::on_exit(&mut app, None);
        let take = the_take_in(&takes);
        assert!(take.join(analysis_take::DIR).is_dir());
        assert!(take.join(power_reserve::FILE).is_file());
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Remove Without Saving takes the station, its analysis written or not
/// (Vernon 416 on #3985).
#[test]
fn a_station_removed_without_saving_goes_with_its_analysis_unwritten() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-remove-answered");
    let takes = app.reserve_takes_dir().unwrap();
    let _ = std::fs::remove_dir_all(&takes);
    std::fs::write(&takes, "in its place").unwrap();
    app.add_station();
    app.station_tabs_settled();
    app.remove_station_asked(0);
    app.confirm = None;
    app.close_bench_now(true);
    assert_eq!(app.stations.len(), 1, "{:?}", app.message);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test kept as its analysis only cuts its USB lines at a
/// stall, as its saved take would be cut there (#2991): 7.3 ms of sound
/// dropped 13 s in, before the 30 s the lines need, and the kept analysis
/// still holds all 8 lines at the card's error. Read across the stall,
/// the lines move.
#[test]
fn an_analysis_only_test_cuts_its_usb_lines_at_a_stall() {
    let (mut app, base, _, tx) = analysis_only_ready("ao-usb", |_| {});
    // A watch on a card 11.574 ppm slow, which hears the bus's lines high.
    let mut w = generate(
        &SynthConfig {
            duration_s: 36.0,
            ..Default::default()
        },
        |_| 280.0,
        |_| 0.0,
    )
    .samples;
    for k in 3..=10 {
        let f = 1000.0 * f64::from(k) * (1.0 + 11.574e-6);
        for (i, v) in w.iter_mut().enumerate() {
            *v += (0.004 * (2.0 * std::f64::consts::PI * f * i as f64 / 48000.0).sin()) as f32;
        }
    }
    let (stall, lost) = (650 * 960, 350);
    let heard = [&w[..stall], &w[stall + lost..]].concat();
    hear(&mut app, &tx, &heard, Some((stall / 960, lost as u64)));
    app.stop_listening();
    let take = kept_take(&mut app);
    let usb = analysis_take::read_header(&take)
        .unwrap()
        .usb_clock
        .expect("its USB lines");
    assert_eq!(usb.lines, 8, "{usb:?}");
    assert!((usb.ppm + 11.574).abs() < 0.2, "{usb:?}");
    let across = timegrapher_core::usbclock::measure(&heard, 48000);
    assert!(
        across.is_none_or(|a| a.lines < 8 || (a.ppm + 11.574).abs() >= 0.2),
        "{across:?}"
    );
    drop(tx);
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test kept as its analysis only whose recording fails
/// still keeps its take as its analysis, read to the failure, not its
/// sound (#1514).
#[test]
fn a_failed_analysis_only_test_still_keeps_its_analysis() {
    let (base, _, take) = analysis_only_run("ao-fail", |a| {
        a.recording_failed("No space left on device (os error 28)".into());
    });
    assert!(take
        .join(analysis_take::DIR)
        .join(analysis_take::HEADER)
        .is_file());
    let kept = power_reserve::Results::from_json(
        &std::fs::read_to_string(take.join(power_reserve::FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(kept.ending, power_reserve::Ending::RecordingFailed);
    assert!(!kept.sound_kept);
    assert_eq!(sound_files(&take), Vec::<PathBuf>::new());
    let _ = std::fs::remove_dir_all(&base);
}

/// An Analysis Only test has no sound, so nothing says its sound is kept
/// or will be thrown away: not while it runs, nor after a write that
/// failed (#3996).
#[test]
fn an_analysis_only_test_never_speaks_of_its_sound() {
    let (mut app, base, _, tx) = analysis_only_heard("ao-words");
    let says = |app: &TimegrapherApp| {
        let r = app.bench.session.recorder.as_ref().unwrap();
        let (text, _, hover) = app.recording_state(r, &theme::LIGHT);
        assert_eq!(text, "Not saved");
        hover
    };
    assert_eq!(
        says(&app),
        "The test's analysis is kept as it goes, without its sound, and becomes a take when \
         the test ends."
    );
    let asked = app.confirm_text(None, false, false);
    assert!(asked.contains("0:28 of analysis"), "{asked}");
    let takes = app.open_watch().unwrap().dir.join(library::TAKES);
    let _ = std::fs::remove_dir_all(&takes);
    std::fs::write(&takes, b"").unwrap();
    app.stop_listening();
    for _ in 0..1000 {
        app.reserve_follow();
        if app.kept_retry_in().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.kept_retry_in().is_some(), "{:?}", app.message);
    assert_eq!(
        says(&app),
        "The test's analysis, kept without its sound, is being written as a take. Keep the app \
         open until it's saved."
    );
    for metadata in [false, true] {
        let asked = app.confirm_text(None, false, metadata);
        assert!(asked.contains("0:28 of analysis"), "{asked}");
        assert!(!asked.contains("sound"), "{asked}");
    }
    // A new session's sound is its own, the last one's still to write.
    app.new_session();
    let info = app.info("", 48000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("next"), info).unwrap());
    assert!(app.kept_retry_in().is_some());
    assert_eq!((app.kept_hover(), app.holds_word()), (None, "sound"));
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test kept as its analysis only whose take can't be
/// written holds it in the app and writes it again; written once a new
/// session has begun, it leaves the new session's recording alone and
/// lets its own recording's folder go (#1514, Felix's HOLD).
#[test]
fn an_analysis_only_take_written_again_leaves_a_new_session_alone() {
    let (mut app, base, recording, tx) = analysis_only_heard("ao-again");
    // Its watch's takes can't be written into.
    let takes = app.open_watch().unwrap().dir.join(library::TAKES);
    let _ = std::fs::remove_dir_all(&takes);
    std::fs::write(&takes, b"").unwrap();
    app.stop_listening();
    for _ in 0..3000 {
        app.reserve_follow();
        if app.kept_retry_in().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(app.kept_retry_in().is_some(), "{:?}", app.message);
    assert!(
        app.message
            .as_ref()
            .is_some_and(|(m, _)| m.ends_with("keep the app open until it's kept.")),
        "{:?}",
        app.message
    );
    assert!(app.bench.session.saved_to().is_none());
    // Its recording holds its analysis kept as it went, so New Session
    // leaves it, and the write lets it go once the take is in place.
    let parts = recording.join(timegrapher_core::checkpoint::DIR);
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::write(parts.join(timegrapher_core::checkpoint::HEADER), b"{}").unwrap();
    // A new session, recording into a folder of its own.
    app.new_session();
    assert!(recording.is_dir(), "kept for its parts");
    let info = app.info("", 48000, 16);
    let r = Recorder::start(&base.join("next"), info).unwrap();
    let next = r.dir().to_path_buf();
    app.bench.session.recorder = Some(r);
    std::fs::remove_file(&takes).unwrap();
    std::fs::create_dir(&takes).unwrap();
    app.kept_write_now();
    for _ in 0..3000 {
        app.reserve_follow();
        if app.kept_retry_in().is_none() && !app.kept_writing() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let written: Vec<_> = std::fs::read_dir(&takes)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(written.len(), 1, "{:?}", app.message);
    assert!(written[0]
        .join(analysis_take::DIR)
        .join(analysis_take::HEADER)
        .is_file());
    assert!(
        app.bench.session.saved_to().is_none(),
        "the new session isn't saved"
    );
    assert!(next.is_dir(), "the new session's recording stays");
    assert!(!recording.exists(), "the test's own recording goes");
    drop(tx);
    app.bench.session.discard_recording();
    let _ = std::fs::remove_dir_all(&base);
}

/// A recording whose folder holds its analysis kept as it went is never
/// deleted with the session: its take isn't written yet (#1514, Felix).
#[test]
fn a_recording_holding_its_analysis_parts_is_never_discarded() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-parts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let info = app.info("", 48000, 16);
    let r = Recorder::start(&base.join("unsaved"), info).unwrap();
    let recording = r.dir().to_path_buf();
    app.bench.session.recorder = Some(r);
    let parts = recording.join(timegrapher_core::checkpoint::DIR);
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::write(parts.join(timegrapher_core::checkpoint::HEADER), b"{}").unwrap();
    app.bench.session.discard_recording();
    assert!(timegrapher_core::checkpoint::exists(&recording));
    // Without its parts, it goes as before.
    let info = app.info("", 48000, 16);
    let r = Recorder::start(&base.join("other"), info).unwrap();
    let other = r.dir().to_path_buf();
    app.bench.session.recorder = Some(r);
    app.bench.session.discard_recording();
    assert!(!other.exists());
    let _ = std::fs::remove_dir_all(&base);
}

/// New Session waits while an Analysis Only test's take is being written,
/// and says so (#1514, Trevor's mutant).
#[test]
fn new_session_waits_while_an_analysis_only_take_is_written() {
    let (mut app, base, recording, tx) = analysis_only_heard("ao-busy");
    app.stop_listening();
    // Not yet collected: the write is under way.
    assert!(app.kept_writing());
    app.new_session();
    assert_eq!(
        app.bench
            .session
            .recorder
            .as_ref()
            .map(|r| r.dir().to_path_buf()),
        Some(recording.clone()),
        "the session is still the test's"
    );
    assert_eq!(
        app.message.as_ref().map(|(m, _)| m.as_str()),
        Some("Writing the test's take: wait until it is kept.")
    );
    let take = kept_take(&mut app);
    assert!(take.join(power_reserve::FILE).is_file());
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// An Analysis Only test whose analysis can't be kept on the disk as it
/// goes says so once and carries on to keep its take (#1514, Trevor's
/// mutant).
#[test]
fn a_failed_checkpoint_is_said_once_and_the_test_carries_on() {
    // Its analysis kept every 20 s, over 2 min: kept as each of the
    // reading's chunks ends.
    super::kept_analysis::EVERY_S.with(|e| e.set(Some(20.0)));
    let (mut app, base, recording, tx) = analysis_only_heard_with("ao-cp", 120.0, |recording| {
        // Where its parts go is taken by a file.
        std::fs::write(recording.join(timegrapher_core::checkpoint::DIR), b"").unwrap();
    });
    super::kept_analysis::EVERY_S.with(|e| e.set(None));
    let said = |m: &Option<(String, bool)>| {
        m.as_ref()
            .is_some_and(|(m, _)| m.starts_with("The test's analysis couldn't be kept on the disk"))
    };
    // Its parts are written on a thread of their own.
    for _ in 0..1000 {
        app.reserve_follow();
        if said(&app.message) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(said(&app.message), "{:?}", app.message);
    // Said once: following on doesn't say it again.
    app.message = None;
    for _ in 0..20 {
        app.reserve_follow();
    }
    assert!(!said(&app.message), "{:?}", app.message);
    app.stop_listening();
    let take = kept_take(&mut app);
    assert!(take
        .join(analysis_take::DIR)
        .join(analysis_take::HEADER)
        .is_file());
    drop(tx);
    let _ = recording;
    let _ = std::fs::remove_dir_all(&base);
}

/// Waits until the take `app` is opening is read through.
fn read_through(app: &mut TimegrapherApp) {
    let began = Instant::now();
    while app.bench.recording.batch.is_some() && began.elapsed().as_secs() < 120 {
        app.poll();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A Power Reserve Test kept as its analysis alone whose save never
/// finished (the app stopped as it recorded): its recording's folder,
/// holding its session file and its parts, is offered back at the next
/// start, and opens as the test to its last part, at least as long as
/// heard, the recording, not the watch, ending there (2c of #1514, in
/// Hugh's and Norm's words). Moved into a folder of its own, it opens to
/// the same part (Felix).
#[test]
fn a_test_whose_save_never_finished_opens_to_its_last_part() {
    super::kept_analysis::EVERY_S.with(|e| e.set(Some(20.0)));
    let (mut app, base, recording, tx) = analysis_only_heard_with("ao-crash", 120.0, |_| {});
    super::kept_analysis::EVERY_S.with(|e| e.set(None));
    let kept_s = || timegrapher_core::checkpoint::length_s(&recording).unwrap_or(0.0);
    for _ in 0..1000 {
        app.reserve_follow();
        if kept_s() >= 40.0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let to_s = kept_s();
    assert!(to_s >= 40.0, "{to_s} {:?}", app.message);
    // What the folder holds now is what the app stopping leaves.
    let left = base.join("left");
    let crashed = left.join("2026-11-15 10.00");
    super::unsaved::copy_tree(&recording, &crashed).unwrap();
    let manifest = std::fs::read_to_string(crashed.join(MANIFEST)).unwrap();
    assert!(manifest.contains("audio = false"), "{manifest}");
    let offered = kept_sounds(&left);
    assert_eq!(offered.len(), 1);
    let k = &offered[0];
    assert!(k.parts && k.what() == "analysis");
    assert_eq!(k.duration_s, Some(to_s));
    assert!(k.bytes > 1000, "its parts counted: {}", k.bytes);
    let open = |dir: &Path| {
        let mut again = TimegrapherApp::with_devices(Vec::new(), None);
        again.start_batch(dir);
        read_through(&mut again);
        assert!(again.bench.recording.live.is_some(), "{:?}", again.message);
        again.reserve_from_long_take();
        // Its Info panel says what is kept, and where (#3617).
        let run = again.bench.test.reserve.as_ref();
        assert_eq!(run.and_then(|t| t.saved.as_deref()), Some(dir));
        again
    };
    let mut again = open(&crashed);
    let note = |a: &TimegrapherApp| a.message.clone().map(|(m, _)| m).unwrap_or_default();
    // The notice and Open say how much it recorded in one string, never
    // its run, which the pane gives (Hugh and Norm on #1806).
    let recorded = super::unsaved::recorded_text(to_s);
    assert_eq!(
        recorded,
        format!("recorded {}", power_reserve::run_text(to_s))
    );
    assert!(
        k.notice().contains(&format!(", {recorded}, ")),
        "{}",
        k.notice()
    );
    let want = format!(
        "This take wasn't saved: the app stopped while recording. It {recorded}. The watch \
         may have run on after that."
    );
    assert!(note(&again).starts_with(&want), "{}", note(&again));
    let r = again
        .bench
        .test
        .reserve
        .as_ref()
        .and_then(|t| t.results.clone())
        .expect("read as the test");
    assert!(r.source.is_test(), "a test, though under six hours");
    assert_eq!(r.ending, power_reserve::Ending::RecordingFailed);
    assert!(r.run_words().starts_with("at least"), "{}", r.run_words());
    assert!(r.last_beat_s <= to_s, "{} past {to_s}", r.last_beat_s);
    assert!(!r.sound_kept);
    // Named by its start, not its folder, where the status line names it
    // too (Walter on #1806 and #1807).
    assert!(
        again
            .bench
            .recording
            .source_label
            .starts_with("Unsaved Power Reserve Test"),
        "{}",
        again.bench.recording.source_label
    );
    again.bench.recording.input = Input::File;
    let status = again.status_words();
    assert!(status.starts_with("Unsaved Power Reserve Test"), "{status}");
    // Moved into a folder of its own, its parts go with it.
    let mine = base.join("mine");
    std::fs::create_dir_all(&mine).unwrap();
    let moved = move_kept(&crashed, &mine).unwrap();
    assert!(kept_sounds(&left).is_empty());
    let back = open(&moved);
    assert!(note(&back).starts_with(&want), "{}", note(&back));
    assert_eq!(back.bench.test.reserve.and_then(|t| t.results), Some(r));
    // Added to a watch, it is one of its takes, saved (#3617).
    let watch = app.open_watch().unwrap().dir.clone();
    let added = move_kept(&moved, &watch.join(library::TAKES)).unwrap();
    app.stop_listening();
    let _ = kept_take(&mut app);
    app.bench.recording.input = Input::File;
    app.open_recording(&added, true);
    read_through(&mut app);
    let said = note(&app);
    let cut = format!("The app stopped while recording this take. It {recorded}.");
    assert!(said.starts_with(&cut), "{said}");
    let label = &app.bench.recording.source_label;
    assert_eq!(label, "2026-11-15 10.00 (analysis only)");
    let status = app.status_words();
    assert!(status.starts_with("2026-11-15 10.00 "), "{status}");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// The cursor shared by the strip and the charts draws again at once when
/// the pointer moves or leaves, and when a pan or zoom moves it on a take
/// not listening; but not when the live strip only moves under a still
/// pointer: that drew every frame twice while listening (Trevor on #1826).
#[test]
fn a_still_pointer_over_the_live_strip_draws_nothing_extra() {
    use super::redraw::cursor_redraw;
    // Listening.
    assert!(
        !cursor_redraw(Some(1.0), Some(1.2), false, true),
        "strip moved"
    );
    assert!(
        cursor_redraw(Some(1.0), Some(1.2), true, true),
        "pointer moved"
    );
    assert!(cursor_redraw(Some(1.0), None, false, true), "pointer left");
    assert!(
        !cursor_redraw(Some(1.0), Some(1.0), true, true),
        "no change"
    );
    assert!(!cursor_redraw(None, None, false, true));
    // Not listening: a scroll pan or zoom under a still pointer.
    assert!(cursor_redraw(Some(1.0), Some(1.2), false, false), "panned");
    assert!(
        !cursor_redraw(Some(1.0), Some(1.0), false, false),
        "no change"
    );
}

/// A Power Reserve Test whose sound input fails partway (the microphone
/// unplugged) ends there with its own ending, at least as long as heard
/// and never a stop of the watch, and its take is kept with its results,
/// as Stop keeps it: no test left running with no result (#1882).
#[test]
fn a_power_reserve_test_whose_input_fails_ends_and_keeps_its_take() {
    let (mut app, base, tx) = reserve_heard("input");

    // Partway through, the microphone is unplugged.
    tx.send(timegrapher_core::capture::Event::Error(
        "device unplugged".into(),
    ))
    .unwrap();
    app.poll_for(std::time::Duration::from_millis(200));
    assert!(!app.reserve_running(), "the pane no longer says Running");
    assert!(app.bench.recording.capture.is_none(), "the input is let go");
    assert!(app
        .bench
        .recording
        .input_fault
        .as_deref()
        .is_some_and(|f| f.starts_with("Input stopped.")));
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.ending, Some(power_reserve::Ending::InputFailed));
    let results = t.results.clone().expect("its run so far");
    let said = results.sentence("CL");
    assert!(said.starts_with("Power reserve at least "), "{said}");
    assert!(
        said.ends_with("The sound input failed while the watch still ran."),
        "{said}"
    );
    assert!(results.run_s > 20.0, "{}", results.run_s);

    // Kept in the watch's history with its results, as Stop keeps it.
    for _ in 0..500 {
        app.poll_saving();
        app.reserve_saved();
        if app.bench.keeping.saving.is_none()
            && app
                .bench
                .test
                .reserve
                .as_ref()
                .is_some_and(|t| t.saved.is_some())
        {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let take = app
        .bench
        .test
        .reserve
        .as_ref()
        .and_then(|t| t.saved.clone());
    let take = take.unwrap_or_else(|| panic!("kept: {:?}", app.message));
    let kept = power_reserve::Results::from_json(
        &std::fs::read_to_string(take.join(power_reserve::FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(Some(kept.clone()), in_the_sound(&app, Some(results)));
    assert_eq!(kept.ending, power_reserve::Ending::InputFailed);
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test running into a take of Reverso's, nothing heard yet:
/// the app, its folder and the input's queue.
fn reserve_begun(
    name: &str,
) -> (
    TimegrapherApp,
    PathBuf,
    std::sync::mpsc::Sender<timegrapher_core::capture::Event>,
) {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Reverso")).unwrap();
    let reverso = lib.find("Reverso").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root.clone()));
    app.pick_watch(&reverso);
    app.bench.session.listen();
    let info = app.info("", 48000, 16);
    let mut r = Recorder::start(&base.join("unsaved"), info).unwrap();
    r.write(&timegrapher_core::capture::Block {
        samples: vec![0.0; 48000 * 20],
        at: std::time::SystemTime::now(),
    })
    .unwrap();
    app.bench.session.recorder = Some(r);
    let tx = queued_capture(&mut app, &base);
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::new(
        48_000,
        timegrapher_core::live::LiveConfig::default(),
    ));
    app.bench.take.position = Position::CrownLeft;
    app.bench.test.reserve = Some(reserve::Test::new(
        Position::CrownLeft,
        true,
        String::new(),
        0.0,
    ));
    app.bench.test.reserve_read_s = 0.0;
    (app, base, tx)
}

/// [`reserve_begun`], the watch heard for 30 s as the listening thread
/// takes it.
fn reserve_heard(
    name: &str,
) -> (
    TimegrapherApp,
    PathBuf,
    std::sync::mpsc::Sender<timegrapher_core::capture::Event>,
) {
    let (mut app, base, tx) = reserve_begun(name);
    let cfg = SynthConfig {
        duration_s: 30.0,
        bph: 21_600,
        ..Default::default()
    };
    for s in generate(&cfg, |_| 280.0, |_| 0.0).samples.chunks(48_000) {
        app.bench.recording.live.as_mut().unwrap().push(s);
        app.bench.recording.audio_at = Some(Instant::now());
        app.pump();
    }
    assert!(app.reserve_running());
    (app, base, tx)
}

/// Silence for `s` seconds, as the listening thread takes it.
fn hear_silence(app: &mut TimegrapherApp, s: usize) {
    for _ in 0..s {
        let live = app.bench.recording.live.as_mut().unwrap();
        live.push(&[0.0; 48_000]);
        app.bench.recording.audio_at = Some(Instant::now());
        app.pump();
    }
}

/// What Stop Test's question says.
fn stop_question(app: &mut TimegrapherApp) -> String {
    let ctx = super::tests::themed();
    app.bench.test.stop_test_ask = true;
    let mut said = String::new();
    for _ in 0..2 {
        let out = ctx.run(egui::RawInput::default(), |ctx| app.stop_test_dialog(ctx));
        said = painted_text(&out);
    }
    said
}

/// Stop Test's question gives the run it keeps, to the last beat heard, not
/// to now, over three minutes of silence later (#4561).
#[test]
fn stop_tests_question_gives_the_run_that_is_kept() {
    let (mut app, base, tx) = reserve_heard("stop-question");
    hear_silence(&mut app, 200);
    let said = stop_question(&mut app);
    app.stop_test();
    app.wait_for_save();
    app.reserve_saved();
    let t = app.bench.test.reserve.as_ref().unwrap();
    let run_s = t.results.as_ref().unwrap().run_s;
    assert!((25.0..31.0).contains(&run_s), "{run_s}");
    let kept = format!(
        "The run so far, {} from the first beat heard to the last, is kept in Reverso.",
        power_reserve::run_text(run_s)
    );
    assert!(said.contains(&kept), "{kept}: {said}");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A watch heard at another beat rate than its test's has no run, and its
/// title and Info panel don't say that no beat was heard, nor count from a
/// plan's wind (Walter 305 and Vernon 412 on #4569).
#[test]
fn a_test_at_a_wrong_beat_rate_gives_no_run_and_denies_no_beat() {
    let (mut app, base, _) = reserve_kept("wrong-rate", |a| a.put_bph(Some(21_600)));
    let live = app.bench.recording.live.as_ref().unwrap();
    assert!(!live.beats().is_empty());
    let t = app.bench.test.reserve.as_mut().unwrap();
    assert!(t.results.is_none());
    t.wind_s = 7_200.0;
    assert_eq!(reserve::run_title(t), "No run \u{b7} Stopped by hand");
    let names = timegrapher_core::position_names::PositionNames::Crown;
    let info = reserve::info_lines_in(t, "", &[], names);
    assert!(!info[0].contains("no beat was heard"), "{info:?}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// With no beat heard there is no run: Stop Test's question promises none,
/// and the ended test's title and Info panel give none (#4561).
#[test]
fn a_test_with_no_beat_heard_gives_no_run() {
    let (mut app, base, tx) = reserve_begun("no-beat");
    hear_silence(&mut app, 60);
    let said = stop_question(&mut app);
    assert!(
        said.contains("The take so far is kept in Reverso. It has no run yet."),
        "{said}"
    );
    assert!(!said.contains("0 s"), "{said}");
    app.stop_test();
    app.wait_for_save();
    app.reserve_saved();
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert!(t.results.is_none());
    let take = t.saved.as_ref().expect("its take");
    assert!(!take.join(power_reserve::FILE).exists());
    assert_eq!(reserve::run_title(t), "No run \u{b7} Stopped by hand");
    let names = timegrapher_core::position_names::PositionNames::Crown;
    let info = reserve::info_lines_in(t, "Reverso", &[], names);
    assert_eq!(
        info[0],
        "No power reserve run: the sound couldn't be read as a watch's. Stopped by hand."
    );
    assert!(info[1].starts_with("Kept in Reverso."), "{info:?}");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// Stop pressed over three minutes after the watch stopped, before the ten
/// that end a test: the pane's results, its take and the Watches list say
/// how long no beat was heard, not that the watch still ran (#4513).
#[test]
fn a_power_reserve_test_stopped_in_silence_says_how_long_it_was() {
    let (mut app, base, tx) = reserve_heard("silent-end");
    for _ in 0..200 {
        let live = app.bench.recording.live.as_mut().unwrap();
        live.push(&[0.0; 48_000]);
        app.bench.recording.audio_at = Some(Instant::now());
        app.pump();
    }
    assert!(app.reserve_running());
    app.stop_listening();
    app.wait_for_save();
    app.reserve_saved();
    let t = app.bench.test.reserve.as_ref().unwrap();
    let said = "Stopped by hand, with no beat heard for the last 3 min 20 s";
    assert_eq!(t.results.as_ref().unwrap().ending_text(), said);
    let kept = t
        .saved
        .as_ref()
        .expect("its take")
        .join(power_reserve::FILE);
    let kept = std::fs::read_to_string(kept).unwrap();
    let kept = power_reserve::Results::from_json(&kept).unwrap();
    assert_eq!(kept.ending_text(), said);
    let row = &app.open_watch().unwrap().takes[0];
    let names = timegrapher_core::position_names::PositionNames::Crown;
    let line = watches::take_line(row, None, None, names);
    assert!(line.contains(said), "{line}");
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test whose input sends nothing for a while, a stall
/// (the computer busy, a USB hiccup), waits it out and says so, for as
/// long as a watch is given without a beat; only past that does it end as
/// Input failed. One stall never ends a run of days (#2004).
#[test]
fn a_power_reserve_test_waits_out_an_input_stall() {
    use std::time::Duration;
    let (mut app, base, tx) = reserve_heard("stall");
    let stream = capture::Stream::start(|| Ok(Box::new(()) as capture::OpenStream));
    app.bench.recording.capture.as_mut().unwrap().stream = Some(stream.unwrap());
    app.bench.recording.audio_at = Some(Instant::now() - Duration::from_secs(30));
    app.poll_for(Duration::from_millis(200));
    assert!(app.reserve_running(), "{:?}", app.message);
    assert!(app.bench.recording.capture.is_some() && app.bench.recording.input_fault.is_none());
    let (m, error) = app.message.clone().unwrap();
    assert!(!error && m.starts_with("No sound is arriving"), "{m}");
    // Its input is opened again meanwhile (#4530).
    assert!(app.bench.recording.again.is_some());
    let stall = m.clone();
    assert!(m.ends_with("if none comes for 10 min."), "{m}");
    // Sound arriving again, a late backlog with nothing lost, takes the
    // message away (Felix on #2018).
    app.bench.recording.audio_at = Some(Instant::now());
    app.poll_for(Duration::from_millis(200));
    assert!(app.reserve_running());
    assert!(
        app.message.as_ref().is_none_or(|m| m.0 != stall),
        "{:?}",
        app.message
    );
    // Past a watch's own wait, the input has failed.
    let past = power_reserve::STOP_AFTER_S + 1.0;
    app.bench.recording.audio_at = Some(Instant::now() - Duration::from_secs_f64(past));
    app.poll_for(Duration::from_millis(200));
    assert!(!app.reserve_running());
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert_eq!(t.ending, Some(power_reserve::Ending::InputFailed));
    drop(tx);
    let _ = std::fs::remove_dir_all(&base);
}

/// #3738: a watch that ran down before its stand couldn't turn it back,
/// its silence not yet read by the test, stopped by itself, and the run
/// says so; one still ticking then was ended by the stand.
#[test]
fn a_watch_that_ran_down_before_its_stand_failed_stopped_by_itself() {
    use power_reserve::Ending;
    let silence = power_reserve::STOP_AFTER_S as usize + 5;
    for (silent_s, ending) in [(0, Ending::TurnBackFailed), (silence, Ending::Stopped)] {
        let (mut app, base, _tx) = reserve_heard(&format!("ran-down-{silent_s}"));
        for _ in 0..silent_s {
            let live = app.bench.recording.live.as_mut().unwrap();
            live.push(&[0.0; 48_000]);
        }
        app.not_turned_back("unplugged".into());
        let t = app.bench.test.reserve.as_ref().unwrap();
        assert_eq!(t.ending, Some(ending));
        assert_eq!(t.results.as_ref().unwrap().ending, ending);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// An ordinary live take, no Power Reserve Test running, waits out a
/// microphone gone silent as long as a test does, then fails; one whose
/// microphone never sent any sound fails after 3 s (#4530). Neither says a
/// test carries on (Trevor on #2018).
#[test]
fn an_ordinary_take_fails_when_its_input_stays_silent() {
    use std::time::Duration;
    for never in [false, true] {
        let (mut app, base, tx) = reserve_heard(&format!("stall-ordinary-{never}"));
        app.bench.test.reserve = None;
        assert!(!app.reserve_running() && app.running());
        let past = |s: f64| Instant::now() - Duration::from_secs_f64(s);
        app.bench.recording.audio_at = Some(past(power_reserve::STOP_AFTER_S - 5.0));
        app.poll_for(Duration::from_millis(200));
        assert!(app.running(), "{:?}", app.message);
        if never {
            app.bench.recording.audio_at = None;
            app.bench.recording.opened_at = past(5.0);
        } else {
            app.bench.recording.audio_at = Some(past(power_reserve::STOP_AFTER_S + 1.0));
        }
        app.poll_for(Duration::from_millis(200));
        assert!(!app.running(), "{:?}", app.message);
        let fault = app.bench.recording.input_fault.clone().unwrap_or_default();
        assert!(
            fault.contains("No sound is arriving from this input."),
            "{fault}"
        );
        assert!(
            app.message
                .as_ref()
                .is_none_or(|m| !m.0.contains("The test carries on")),
            "{:?}",
            app.message
        );
        drop(tx);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A running test's hours are read at the rate it holds, not at a live
/// lock that differs from it (a relock on noise, #2496; Trevor 101 on
/// #2527).
#[test]
fn a_running_tests_hours_are_read_at_the_rate_it_holds() {
    let cfg = SynthConfig {
        duration_s: 30.0,
        bph: 21_600,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let mut live = LiveAnalyzer::new(48_000, LiveConfig::default());
    for s in ticks.chunks(48_000) {
        live.push(s);
    }
    assert_eq!(live.bph(), Some(21_600), "the live lock");
    app.bench.recording.live = Some(live);
    let mut t = reserve::Test::new(Position::DialUp, true, String::new(), 0.0);
    t.bph = Some(28_800);
    app.bench.test.reserve = Some(t);
    let (hours, _) = app.reserve_hours_reader((1.0, 29.0), 0).unwrap()();
    assert!(!hours.is_empty(), "the hour so far");
    assert!(hours.iter().all(|h| h.bph == Some(28_800)), "{hours:?}");
}

/// Stop With No Beat at the 10 min it starts at (#1934), on a take
/// listening to the microphone, read as the listening thread reads it
/// (at 8 kHz, to keep the test quick): switched off, 610 s of silence
/// after the watch's last beat keep it listening; switched on during the
/// take, it stops at once, as Stop does (a Quick Listen not yet kept is
/// paused, unsaved), and the status bar says why, as information.
#[test]
fn a_take_with_no_beat_for_ten_minutes_stops_by_itself() {
    const RATE: u32 = 8_000;
    let base = std::env::temp_dir().join(format!("tg-app-nobeat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(app.no_beat_stop, "on to begin with");
    app.no_beat_stop = false;
    app.bench.session.listen();
    let info = app.info("", RATE, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("unsaved"), info).unwrap());
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::new(
        RATE,
        timegrapher_core::live::LiveConfig::default(),
    ));
    let push = |app: &mut TimegrapherApp, s: &[f32]| {
        app.bench.recording.live.as_mut().unwrap().push(s);
        app.bench.recording.audio_at = Some(Instant::now());
        app.pump();
    };
    let cfg = SynthConfig {
        sample_rate: RATE,
        duration_s: 30.0,
        bph: 21_600,
        ..Default::default()
    };
    let chunk = RATE as usize;
    for s in generate(&cfg, |_| 280.0, |_| 0.0).samples.chunks(chunk) {
        push(&mut app, s);
    }
    let heard_s = |app: &TimegrapherApp| app.bench.recording.live.as_ref().unwrap().duration_s();
    let last = app
        .bench
        .recording
        .live
        .as_ref()
        .unwrap()
        .beats()
        .last()
        .map(|b| b.time);
    let last = last.expect("the watch heard");
    let quiet = vec![0.0f32; chunk];
    while heard_s(&app) < last + 610.0 {
        push(&mut app, &quiet);
    }
    assert_eq!(app.bench.session.state(), session::State::Listening, "off");
    assert_eq!(app.message, None);
    app.no_beat_stop = true;
    let wall = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
    };
    let before = wall();
    push(&mut app, &quiet);
    let after = wall();
    assert!(
        app.bench.session.paused(),
        "{:?}",
        app.bench.session.state()
    );
    let (said, error) = app.message.clone().expect("the status bar says why");
    assert!(!error, "information, not an error");
    // The last beat's own minute, over 600 s before the stop, never the stop's:
    // either side of the push, so a minute turning over can't flake it.
    // The last beat as read at the stop, as the app reads it: the one read
    // straight after the ticks is a beat early (the analyzer times the
    // take's final beat once more sound has come in), and a minute turning
    // over in that 0.7 s named another minute (macOS CI, 4 Dec, #2947).
    use timegrapher_core::power_reserve::{ago_words, no_beat_stop_text};
    let last = app.bench.recording.live.as_ref().unwrap().beats().last();
    let last = last.expect("the watch heard").time;
    let silent = heard_s(&app) - last;
    let line = |at: f64| no_beat_stop_text(ago_words(at, silent).as_deref(), 10);
    assert!(said == line(before) || said == line(after), "{said}");
    assert_ne!(
        said,
        no_beat_stop_text(ago_words(after, 0.0).as_deref(), 10)
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// Stop With No Beat counts only sound listened to (Norm 145 on #2942):
/// a pause longer than the setting, the audio clock moved on by it at
/// Resume as the app does, doesn't stop the take at Resume; it stops
/// once `after_s` of listened sound has passed since the Resume with no
/// beat, naming the last beat from before the pause.
#[test]
fn a_pause_is_not_counted_as_silence() {
    const RATE: u32 = 8_000;
    let base = std::env::temp_dir().join(format!("tg-app-nobeat-pause-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    assert!(app.no_beat_stop && app.no_beat_stop_min == 10);
    app.bench.session.listen();
    let info = app.info("", RATE, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("unsaved"), info).unwrap());
    let _tx = queued_capture(&mut app, &base);
    app.bench.recording.live = Some(timegrapher_core::live::LiveAnalyzer::new(
        RATE,
        timegrapher_core::live::LiveConfig::default(),
    ));
    let push = |app: &mut TimegrapherApp, s: &[f32]| {
        app.bench.recording.live.as_mut().unwrap().push(s);
        app.bench.recording.audio_at = Some(Instant::now());
        app.pump();
    };
    let cfg = SynthConfig {
        sample_rate: RATE,
        duration_s: 30.0,
        bph: 21_600,
        ..Default::default()
    };
    let chunk = RATE as usize;
    for s in generate(&cfg, |_| 280.0, |_| 0.0).samples.chunks(chunk) {
        push(&mut app, s);
    }
    let quiet = vec![0.0f32; chunk];
    for _ in 0..60 {
        push(&mut app, &quiet);
    }
    assert_eq!(app.bench.session.state(), session::State::Listening);
    // Paused, then Resume after 15 min, as `resumed` carries it on.
    app.pause();
    assert!(app.bench.session.paused());
    app.bench.session.resume("").unwrap();
    let resumed = {
        let l = app.bench.recording.live.as_mut().unwrap();
        l.skip(900.0);
        l.duration_s()
    };
    app.bench.session.resumed_at(resumed);
    let _tx = queued_capture(&mut app, &base);
    push(&mut app, &quiet);
    assert_eq!(
        app.bench.session.state(),
        session::State::Listening,
        "not stopped at Resume"
    );
    let heard_s = |app: &TimegrapherApp| app.bench.recording.live.as_ref().unwrap().duration_s();
    while heard_s(&app) < resumed + 598.0 {
        push(&mut app, &quiet);
    }
    assert_eq!(
        app.bench.session.state(),
        session::State::Listening,
        "{}",
        heard_s(&app)
    );
    while app.bench.session.state() == session::State::Listening && heard_s(&app) < resumed + 605.0
    {
        push(&mut app, &quiet);
    }
    assert!(app.bench.session.paused(), "stopped 10 min after Resume");
    assert!(heard_s(&app) >= resumed + 600.0, "{}", heard_s(&app));
    let (said, error) = app.message.clone().expect("the status bar says why");
    assert!(!error);
    assert!(
        said.starts_with("Stopped listening. No beat heard since "),
        "{said}"
    );
    // Why stays through the stop's own save, till the next take (#4372).
    let second = timegrapher_core::capture::Block {
        samples: vec![0.0; chunk],
        at: std::time::SystemTime::now(),
    };
    let r = app.bench.session.recorder.as_mut().unwrap();
    r.write(&second).unwrap();
    app.save_into(&base.join("saved"));
    app.wait_for_save();
    let (now, error) = app.message_here().unwrap();
    assert!(now.starts_with(&format!("{said} Saved 0:01 of ")), "{now}");
    assert!(!error);
    app.info_msg("Another's.".into());
    app.bench.stopped_why = Some((said, false));
    app.reset_session(RATE, "next".into());
    assert_eq!(app.message_here(), None);
    let _ = std::fs::remove_dir_all(&base);
}

/// The Power Reserve pane's Positions are kept in the settings (#3062,
/// pick 2A): Current Position Only as nothing at all, a cycle or chosen
/// positions as they are; a choice this build can't read is Current
/// Position Only, never the loss of the rest of the settings.
#[test]
fn the_reserve_positions_are_kept_in_the_settings() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let json = serde_json::to_value(app.settings()).unwrap();
    assert!(
        json.get("reserve_positions").is_none(),
        "Current kept as none"
    );
    let chosen = timegrapher_core::plan::RunDownPositions::Chosen(vec!["6H".into(), "CH".into()]);
    app.bench.test.reserve_positions = chosen.clone();
    let mut again = TimegrapherApp::with_devices(Vec::new(), None);
    again.apply_settings(app.settings());
    assert_eq!(again.bench.test.reserve_positions, chosen);
    let mut json = serde_json::to_value(app.settings()).unwrap();
    json["reserve_positions"] = serde_json::json!({"from-a-later-build": 3});
    json["ten_positions"] = serde_json::json!(true);
    let read: crate::settings::Settings = serde_json::from_value(json).unwrap();
    assert!(read.ten_positions, "the rest kept");
    again.apply_settings(read);
    assert_eq!(
        again.bench.test.reserve_positions,
        timegrapher_core::plan::RunDownPositions::Current
    );
}

/// The run goes through the positions picked, in the order kept: the card's
/// alone for Current Position Only.
#[test]
fn the_reserve_positions_give_the_run_its_positions_in_order() {
    use timegrapher_core::plan::picks;
    use timegrapher_core::session::Position as Core;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.position = Position::CrownLeft;
    let of = |p| app.reserve_cycle_positions(&p);
    assert_eq!(of(RunDownPositions::Current), [Core::H6]);
    assert_eq!(of(RunDownPositions::CycleSix), Core::ALL);
    let own = [Core::H3, Core::CH, Core::H3];
    assert_eq!(of(picks::kept(&own)), own);
}

/// A cycled run's take opened: its pane shows the run in the first
/// visit's position, not the card's, as `position` names several (Felix
/// 48 on #3114).
#[test]
fn an_opened_cycled_run_begins_in_its_first_visits_position() {
    use timegrapher_core::power_reserve::cycle::Cycle;
    use timegrapher_core::session::Position as Core;
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.take.position = Position::DialDown;
    let mut r = reserve::finished_run(3).results.unwrap();
    let mut c = Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, 0.0).unwrap();
    c.turned(80.0, 83.0);
    c.keep(&mut r);
    assert_eq!(r.position, "CL DU");
    let dir = std::env::temp_dir().join(format!("tg-app-cycled-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(power_reserve::FILE), r.to_json()).unwrap();
    app.load_reserve(&dir);
    let t = app.bench.test.reserve.as_ref().expect("the run opened");
    assert_eq!(t.position, Position::CrownLeft);
    // The card, its toolbar line and a New Test name where it stopped,
    // its last visit (Walter 203).
    assert_eq!(app.bench.take.position, Position::DialUp);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The app tells core what sound a long take heard here lost: six hours
/// of it are no stop of the watch on the way (#3753).
#[test]
fn a_long_take_heard_here_lists_no_lost_sound_as_a_stop() {
    let mut app = synthetic(30.0, 0.0);
    let cfg = SynthConfig {
        duration_s: 30.0,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0);
    let live = app.bench.recording.live.as_mut().unwrap();
    live.skip(power_reserve::LONG_TAKE_S);
    for block in ticks.samples.chunks(4800) {
        live.push(block);
    }
    assert_eq!(live.lost().len(), 1);
    app.reserve_from_long_take();
    let run = app.bench.test.reserve.and_then(|t| t.results).unwrap();
    assert!(run.run_s > power_reserve::LONG_TAKE_S, "{}", run.run_s);
    assert!(run.pauses.is_empty(), "{:?}", run.pauses);
}

/// Opens in `app` a take of 30 s kept at `dir` as Dial Up's, with
/// `results` as its Power Reserve file.
fn open_with_results(app: &mut TimegrapherApp, dir: &Path, results: Option<&str>) {
    let cfg = SynthConfig {
        duration_s: 30.0,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0);
    std::fs::create_dir_all(dir).unwrap();
    timegrapher_core::audio::write_wav(&dir.join("audio-001.wav"), &ticks).unwrap();
    let entry = "[[recording]]\nfile = \".\"\nposition = \"DU\"\n";
    std::fs::write(dir.join(MANIFEST), entry).unwrap();
    if let Some(r) = results {
        std::fs::write(dir.join(power_reserve::FILE), r).unwrap();
    }
    app.start_batch(dir);
    read_through(app);
    assert!(app.bench.recording.live.is_some(), "{:?}", app.message);
}

/// A run opened whose results can't be read was in positions nobody can
/// say: its session file names only the first of a turned run's. The card
/// and the strip name none, and This Take, the Distributions and the
/// steadiness tests read nothing as one position's (#3757). The next take
/// opened is read in its own.
#[test]
fn a_run_whose_results_cant_be_read_is_read_in_no_position() {
    let base = std::env::temp_dir().join(format!("tg-app-unread-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    for (name, results, known) in [("cut", Some("{"), false), ("whole", None, true)] {
        open_with_results(&mut app, &base.join(name), results);
        assert_eq!(!app.names_no_position(), known, "{name}: the card");
        assert_eq!(!app.strip_tracks().0.is_empty(), known, "{name}: the strip");
        let timed = |t: guided::FreeTable| t.rows.iter().any(|r| r.1 > 0.0);
        let table = app.free_table(&egui::Context::default());
        assert_eq!(table.is_some_and(timed), known, "{name}: This Take");
        let counted = app.counted_position();
        assert_eq!(counted.is_some(), known, "{name}: what the panes count");
        let read = &app.current_runs().read;
        assert_eq!(!read.is_empty(), known, "{name}: {read:?}");
        assert_eq!(app.whole_take().is_some(), known, "{name}: whole");
        // The card's figure stands, of the moment and under no position.
        let rate = app.card_reading().and_then(|r| r.rate_s_per_day);
        assert!(
            rate.is_some_and(|r| (r - 5.0).abs() < 1.0),
            "{name}: {rate:?}"
        );
        // Nor as a long take's run in the position its session file names.
        assert_eq!(app.long_take_reader().is_some(), known, "{name}: a run");
        // Nor does the next run's line name it.
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.reserve_settings(ui));
        });
        let line = painted_text(&out);
        assert_eq!(line.contains("Runs in Dial Up (DU)"), known, "{line}");
        assert!(line.contains("set on the"), "{line}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// Such a run takes no Position Brush, as nothing would read what it
/// paints, a problem report names no position for it, and with a stand
/// the Positions picker names none (Norm 268 and Walter 297 on #3886).
/// The next take opened has all three.
#[test]
fn a_run_whose_results_cant_be_read_is_not_painted_or_reported_in_one() {
    let base = std::env::temp_dir().join(format!("tg-app-unpainted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    let stand: timegrapher_core::stand::pairing::StandId =
        serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(stand);
    let ctx = egui::Context::default();
    theme::install(&ctx);
    for (name, results, known) in [("cut", Some("{"), false), ("whole", None, true)] {
        open_with_results(&mut app, &base.join(name), results);
        app.bench.take.brush = Some(Position::DialDown);
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.brush_control(ui, true);
                app.reserve_settings(ui);
            });
        });
        assert_eq!(app.bench.take.brush.is_some(), known, "{name}: the brush");
        let words = painted_text(&out);
        assert!(words.contains("Current Position Only"), "{name}: {words}");
        let named = words.contains("Current Position Only (DU)");
        assert_eq!(named, known, "{name}: {words}");
        app.open_report();
        let position = if known { "DU" } else { "" };
        assert_eq!(app.report.told()["position"], position, "{name}: a report");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test kept before #3705 at the Positions Test's list
/// opens with the positions that list held: the six, the ten, or My List's
/// named ones in its order. The Positions Test opens with them too; both
/// are written as their own from then on.
#[test]
fn settings_kept_before_open_with_the_positions_of_their_list() {
    use timegrapher_core::plan::picks;
    use timegrapher_core::session::Position as Core;
    let plain = serde_json::to_value(TimegrapherApp::with_devices(Vec::new(), None).settings());
    let mut json = plain.unwrap();
    json.as_object_mut().unwrap().remove("test_positions");
    json["reserve_positions"] = serde_json::json!("cycle-list");
    // Main's own form of My List: two named positions and typed angles.
    json["my_list"] = serde_json::json!([
        "6H",
        {"name": "Wrist Out", "tilt_deg": 30.0, "rotation_deg": 90.0},
        "CH"
    ]);
    for (list, held) in [
        ("six", Core::ALL.to_vec()),
        ("ten", picks::ORDER.to_vec()),
        ("my_list", vec![Core::H6, Core::CH]),
    ] {
        json["positions_list"] = serde_json::json!(list);
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.apply_settings(serde_json::from_value(json.clone()).unwrap());
        for again in [false, true] {
            assert_eq!(app.test_positions(), held, "{list}, again {again}");
            let reserve = &app.bench.test.reserve_positions;
            assert_eq!(*reserve, picks::kept(&held), "{list}, again {again}");
            let written = serde_json::to_value(app.settings()).unwrap();
            assert!(written.get("my_list").is_none() && written.get("positions_list").is_none());
            app = TimegrapherApp::with_devices(Vec::new(), None);
            app.apply_settings(serde_json::from_value(written).unwrap());
        }
    }
}

/// The line before a run names the position the stand turns the watch to
/// first, with a stand and a cycle picked; otherwise it asks for the card
/// (Walter 203, Vernon 274 on #3114).
#[test]
fn the_line_before_a_cycled_run_names_the_stands_first_position() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.test.reserve_positions = RunDownPositions::CycleSix;
    assert_eq!(app.reserve_first_turn(), None, "no stand");
    let stand: timegrapher_core::stand::pairing::StandId =
        serde_json::from_str(r#"{"controller":{"sim":1},"bus_ids":[1,2]}"#).unwrap();
    app.station_mut().stand = Some(stand);
    app.bench.test.reserve_positions = RunDownPositions::Current;
    assert_eq!(app.reserve_first_turn(), None, "Current Position Only");
    app.bench.test.reserve_positions = RunDownPositions::Chosen(vec!["CL".into(), "DU".into()]);
    let first = app.reserve_first_turn();
    assert_eq!(
        first,
        Some(Position::CrownLeft.label_in(app.position_names))
    );
    assert_eq!(
        reserve::set_up_words("Current Position", first),
        format!(
            "Wind fully, then press Start Test: the stand turns the watch to {} first, and the \
             run begins there.",
            Position::CrownLeft.label_in(app.position_names)
        )
    );
    assert_eq!(
        reserve::set_up_words("Current Position", None),
        "Wind fully, set the position on the Current Position card, then press Start Test."
    );
}

/// The pane's results as their take's file keeps them, in the seconds of
/// its sound (#3735).
fn in_the_sound(
    app: &TimegrapherApp,
    results: Option<power_reserve::Results>,
) -> Option<power_reserve::Results> {
    results.map(|r| r.on_sound(|s| app.bench.session.sound_of(s)))
}

/// Results waiting to be written follow their take into the watch it is
/// moved to, and are written there: at the move, or, with no room yet, a
/// minute later (#3508).
#[test]
fn results_waiting_to_be_written_follow_their_take_to_its_watch() {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-moved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut lib = library::Library::create(&base.join("Timegrapher Data")).unwrap();
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    let takes = lib.unsorted_dir().unwrap();
    drop(lib);
    for room in [true, false] {
        let take = takes.join(format!("room {room}"));
        crate::take_readings::clock_take(&take, 8000);
        // No room: the results' name is taken by a folder.
        if !room {
            std::fs::create_dir(take.join(power_reserve::FILE)).unwrap();
        }
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.use_library(Some(base.join("Timegrapher Data")));
        let mut t = crown_left_test();
        t.ending = Some(power_reserve::Ending::RecordingFailed);
        t.finish(|s| s);
        t.unwritten = Some((take.clone(), Instant::now()));
        app.bench.test.reserve = Some(t);
        app.move_take(&take, &pepsi);
        assert!(!take.exists(), "{:?}", app.message);
        if !room {
            let t = app.bench.test.reserve.as_mut().unwrap();
            let (at, tried) = t.unwritten.as_mut().expect("still to write");
            std::fs::remove_dir(at.join(power_reserve::FILE)).unwrap();
            *tried -= STREAM_RETRY;
            app.reserve_tick(&egui::Context::default());
        }
        let t = app.bench.test.reserve.as_ref().unwrap();
        assert!(t.unwritten.is_none(), "{room}");
        let now = t.saved.clone().expect("where it is now");
        assert_eq!(now.file_name(), take.file_name());
        let kept = power_reserve::read_in(&now).unwrap().expect("its results");
        assert_eq!(Some(kept), in_the_sound(&app, t.results.clone()), "{room}");
        // Written, and moved again: the pane still says where they are.
        app.move_take(&now, "");
        let t = app.bench.test.reserve.as_ref().unwrap();
        assert_eq!(
            t.saved.as_ref(),
            Some(&takes.join(now.file_name().unwrap()))
        );
        drop(app);
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// #4021: an Analysis Only test's take is read as its sound comes, at the
/// beat rate it started with, so another isn't taken while it runs: the
/// take opens at the rate the Bench showed. The rate Auto found can
/// be set. No field takes a rate meanwhile, and neither the
/// strip nor the calibre's chip asks for one: they say what to do. Ended,
/// its rate stays, with no sound to read again (#4079).
#[test]
fn an_analysis_only_test_keeps_the_beat_rate_it_started_with() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-rate");
    // The menu names the rate the background read found: read it first.
    let live = app.bench.recording.live.as_mut().unwrap();
    live.read_as_file_now();
    let bph = |a: &TimegrapherApp| a.bench.recording.live.as_ref().unwrap().bph();
    assert_eq!((app.bench.take.bph, bph(&app)), (None, Some(28_800)));
    app.change_bph(Some(21_600));
    assert_eq!((app.bench.take.bph, bph(&app)), (None, Some(28_800)));
    assert_eq!(app.message.take().unwrap().0, RATE_KEPT);
    super::typed_rate_tests::type_rate(&mut app, &super::tests::themed(), "21600");
    assert_eq!((app.bench.take.bph, bph(&app)), (None, Some(28_800)));
    assert!(app.message.is_none(), "no field took it: {:?}", app.message);
    let menu = super::watch_line_tests::line_menu(&mut app, true);
    assert_eq!(
        menu[0], "Beat Rate: Auto 28800",
        "nor does the narrow card's menu"
    );
    let mut other = app.card_reading().unwrap();
    other.watch_heard = false;
    other.caveats = vec![Caveat::SetRateDisagrees { heard: 21_600 }];
    assert_eq!(app.no_watch_words(Some(&other)).1, RATE_KEPT);
    // The chip is a Quick Listen's: a watch's calibre sets its own rate.
    let watch = app.watches_view.watch_open.take();
    app.bench.take.calibre = "Hangzhou HZ2B00A".into();
    let chip = app.calibre_chips().remove(0).1;
    assert!(chip.ends_with(RATE_KEPT), "{chip}");
    app.bench.take.calibre.clear();
    app.watches_view.watch_open = watch;
    app.change_bph(Some(28_800));
    assert_eq!(app.bench.take.bph, Some(28_800));
    assert!(app.message.is_none(), "{:?}", app.message);
    // Nor back to Auto, which would find it afresh.
    app.change_bph(None);
    assert_eq!(app.bench.take.bph, Some(28_800));
    assert_eq!(app.message.take().unwrap().0, RATE_KEPT);
    app.stop_listening();
    let take = kept_take(&mut app);
    let again = super::tests::reopened(&take);
    assert_eq!(bph(&again), Some(28_800));
    assert!(again.card_reading().is_some_and(|r| r.watch_heard));
    // Ended, there is still no sound to read again.
    app.change_bph(Some(21_600));
    assert_eq!(app.bench.take.bph, Some(28_800));
    assert_eq!(app.message.take().unwrap().0, RATE_READ);
    drop((app, again));
    let _ = std::fs::remove_dir_all(&base);
}

/// #4047: what is changed once an Analysis Only test is stopped goes into
/// its take at Save Again, as a take's own sound isn't needed for it, and
/// nothing asks for a save after. Its analysis stays as it was kept.
#[test]
fn an_analysis_only_tests_take_keeps_a_change_made_after_stop() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-after");
    app.stop_listening();
    let take = kept_take(&mut app);
    let analysis = |f| std::fs::read(take.join("analysis").join(f)).unwrap();
    let before = ["analysis.json", "beats.csv.gz"].map(analysis);
    assert!(!app.needs_save_confirmation());
    app.mask(10.0, 14.0);
    assert!(app.needs_save_confirmation(), "the mask isn't saved");
    // A note written on it in Watches since stays (Felix 89 on #4065).
    timegrapher_core::take_note::set_take_notes(&take, "New mainspring").unwrap();
    app.scan_library();
    app.save_again();
    assert!(!app.needs_save_confirmation(), "{:?}", app.message);
    let said = app.message.take().unwrap();
    assert!(
        !said.1 && said.0.starts_with("Saved the changes in"),
        "{said:?}"
    );
    let again = super::tests::reopened(&take);
    assert_eq!(again.bench.take.masked, [(10.0, 14.0)]);
    let note = || read_manifest(&take).unwrap().unwrap().0.notes;
    assert_eq!(note().as_deref(), Some("New mainspring"));
    assert!(again.card_reading().unwrap().watch_heard);
    app.set_lift(44.0);
    assert!(app.needs_save_confirmation(), "nor the lift");
    app.save_again();
    assert!(!app.needs_save_confirmation(), "{:?}", app.message);
    let again = super::tests::reopened(&take);
    assert_eq!(again.bench.take.lift_deg, 44.0);
    assert_eq!(["analysis.json", "beats.csv.gz"].map(analysis), before);
    drop((app, again));
    let _ = std::fs::remove_dir_all(&base);
}

/// Without its sound a take's beats can't be read at another beat rate,
/// once its test is stopped as while it runs, and on the take opened: it
/// is refused, with nothing changed and nothing to save. The rate its
/// beats were read at is taken, and the lift angle scales the amplitude
/// (Norm 262 on #4079).
#[test]
fn a_take_without_its_sound_keeps_its_beat_rate() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-fixed");
    app.stop_listening();
    let take = kept_take(&mut app);
    let figures = |app: &TimegrapherApp| {
        let r = app.card_reading().unwrap();
        assert!(r.watch_heard);
        (r.rate_s_per_day, r.amplitude_deg.unwrap())
    };
    let opened = super::tests::reopened(&take);
    for (mut app, what) in [(app, "stopped"), (opened, "opened")] {
        assert_eq!(app.bench.take.bph, None, "{what}: on Auto");
        let before = figures(&app);
        app.message = None;
        app.change_bph(Some(21_600));
        assert_eq!(app.message.take().unwrap().0, RATE_READ, "{what}");
        assert_eq!(app.bench.take.bph, None, "{what}");
        assert_eq!(figures(&app), before, "{what}: 21600 refused");
        assert!(!app.needs_save_confirmation(), "{what}: nothing to save");
        app.change_bph(Some(28_800));
        assert_eq!(app.message.take(), None, "{what}");
        assert_eq!(app.bench.take.bph, Some(28_800), "{what}");
        assert!(app.bench.recording.batch.is_none(), "{what}: read again");
        assert_eq!(figures(&app), before, "{what}: 28800 set");
        app.change_bph(None);
        assert_eq!(app.message.take().unwrap().0, RATE_READ, "{what}");
        assert_eq!(app.bench.take.bph, Some(28_800), "{what}: not on Auto");
        // A calibre at another rate brings its name and lift, not its rate.
        app.watches_view.watch_open = None;
        app.set_calibre("Hangzhou HZ2B00A".into());
        assert_eq!(app.bench.take.bph, Some(28_800), "{what}");
        assert_eq!(app.bench.take.lift_deg, 53.2, "{what}");
        assert_eq!(app.bench.take.calibre, "Hangzhou HZ2B00A", "{what}");
        app.set_lift(44.0);
        let (rate, amplitude) = figures(&app);
        assert_eq!(rate, before.0, "{what}");
        let by_lift = before.1 * 44.0 / 52.0;
        assert!(
            (amplitude - by_lift).abs() < 1e-6,
            "{what}: {amplitude} for {by_lift}"
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A beat rate picked and refused on a take of the Watches folder kept
/// without its sound writes nothing to it (#4225, Vernon 420).
#[test]
fn a_rate_refused_on_a_take_without_its_sound_is_not_written_to_it() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-refused");
    app.stop_listening();
    let take = kept_take(&mut app);
    drop(app);
    let mut app = super::tests::reopened(&take);
    app.use_library(Some(base.join("Timegrapher Data")));
    let files = || {
        let of = |f: &str| std::fs::read(take.join(f)).unwrap();
        (of(MANIFEST), of(timegrapher_core::take::RECORD))
    };
    let was = files();
    app.message = None;
    app.pick_bph(Some(21_600));
    assert_eq!(app.message.take().unwrap().0, RATE_READ);
    assert_eq!(files(), was);
    // The one its beats were read at can be set, and is kept.
    app.pick_bph(Some(28_800));
    assert_ne!(files(), was);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A take without its sound saved with a beat rate its beats were never
/// read at, as before #4079, opens at the one they were. Its file is left
/// as it is.
#[test]
fn a_take_without_its_sound_opens_at_the_rate_its_beats_were_read_at() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-fixed-was");
    app.stop_listening();
    let take = kept_take(&mut app);
    drop(app);
    let rate = |app: &TimegrapherApp| app.card_reading().unwrap().rate_s_per_day;
    let before = rate(&super::tests::reopened(&take));
    let file = take.join(MANIFEST);
    let mut m = read_manifest(&take).unwrap().unwrap().0;
    m.bph = Some(21_600);
    std::fs::write(&file, toml::to_string_pretty(&m).unwrap()).unwrap();
    // Nor does session.json say it was recorded on Auto.
    let _ = std::fs::remove_file(take.join(timegrapher_core::take::RECORD));
    let written = std::fs::read(&file).unwrap();
    let app = super::tests::reopened(&take);
    assert_eq!(app.bench.take.bph, Some(28_800));
    assert!(app.card_reading().unwrap().watch_heard);
    assert_eq!(rate(&app), before);
    assert_eq!(std::fs::read(&file).unwrap(), written);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Moved to a watch at another beat rate whose settings can't be written
/// in it, a take without its sound stays at the rate it was read at; and a
/// take opened after it has its own watch's rate (#4079).
#[test]
fn a_take_without_its_sound_moved_to_a_watch_keeps_its_rate() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-moved");
    app.stop_listening();
    let take = kept_take(&mut app);
    let mut second = library::Watch::new("Second");
    second.calibre = Some("Hangzhou HZ2B00A".into());
    second.bph = Some(21_600);
    app.read_moved_again(&take, &second, false);
    assert_eq!(app.bench.take.calibre, "Hangzhou HZ2B00A");
    assert_eq!(app.bench.take.bph, None);
    app.bench.take.calibre.clear();
    let lib = app.library.as_mut().unwrap().as_mut().unwrap();
    lib.add(&second).unwrap();
    let theirs = lib.root.join("Second").join(library::TAKES).join("bare");
    crate::take_readings::clock_take(&theirs, 8000);
    app.watches_view.watch_open = None;
    app.scan_library();
    assert!(app.start_batch(&theirs), "{:?}", app.message);
    assert_eq!(app.bench.take.bph, Some(21_600), "{:?}", app.message);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// #4058: Save Again right after a lift angle is put right writes an
/// Analysis Only test's table at that lift too.
#[test]
fn an_analysis_only_tests_table_follows_a_lift_angle_saved_at_once() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-lift");
    app.stop_listening();
    let take = kept_take(&mut app);
    let first = run_kept(&take);
    app.set_lift(app.bench.take.lift_deg - 8.0);
    app.save_again();
    assert!(!app.needs_save_confirmation(), "{:?}", app.message);
    let right = run_shown(&app);
    assert_ne!(right.hours, first.hours);
    assert_eq!(in_the_sound(&app, Some(right)), Some(run_kept(&take)));
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Save Again writes nothing into an Analysis Only take in a Watches
/// folder this copy can only read, or one being moved: it says so, and
/// the change stays unsaved (Vernon 412 on #4065).
#[test]
fn an_analysis_only_tests_take_is_left_alone_where_it_cant_be_written() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-left");
    app.stop_listening();
    let take = kept_take(&mut app);
    let files = || {
        let files = ["session.toml", "session.json", "analysis/analysis.json"];
        files.map(|f| std::fs::read(take.join(f)).unwrap())
    };
    let before = files();
    app.mask(10.0, 14.0);
    let refused = |app: &mut TimegrapherApp, says: &str| {
        app.message = None;
        app.save_again();
        let said = app.message.take().unwrap().0;
        assert!(said.contains(says), "{said}");
        assert!(files() == before, "{says}: written");
        assert!(app.needs_save_confirmation(), "{says}: called saved");
    };
    let only_read = |app: &mut TimegrapherApp, why: Option<&str>| {
        let library = app.library.as_mut().unwrap().as_mut().unwrap();
        library.read_only = why.map(String::from);
    };
    only_read(&mut app, Some("Another copy has it."));
    refused(&mut app, "Another copy has it.");
    only_read(&mut app, None);
    let (_moving, rx) = std::sync::mpsc::channel();
    app.library_moving = Some((base.join("moved"), rx));
    refused(&mut app, "being moved");
    app.library_moving = None;
    app.save_again();
    assert!(!app.needs_save_confirmation(), "{:?}", app.message);
    assert!(files() != before);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Listened on after its test is stopped, an Analysis Only take holds
/// nothing of the sound since: no save says it does, as it goes, or by
/// hand (Felix 89 on #4065).
#[test]
fn sound_heard_after_an_analysis_only_test_is_never_called_saved() {
    let (mut app, base, _, _tx) = analysis_only_heard("ao-on");
    app.stop_listening();
    kept_take(&mut app);
    app.bench.session.resume("test").unwrap();
    let tx = queued_capture(&mut app, &base);
    hear(&mut app, &tx, &vec![0.001; 12 * 48_000], None);
    for _ in 0..200 {
        app.poll_for(std::time::Duration::from_millis(200));
        if app.unsaved_s() >= 11.9 {
            break;
        }
    }
    let unsaved = app.unsaved_s();
    assert!(unsaved >= 11.9, "{unsaved} s heard since");
    app.stream_tick();
    let failed = |a: &TimegrapherApp| a.message.as_ref().is_some_and(|m| m.1);
    assert!(failed(&app), "{:?}", app.message);
    assert_eq!(app.unsaved_s(), unsaved);
    app.stop_listening();
    app.save_again();
    assert!(failed(&app) && app.unsaved_s() >= unsaved);
    assert!(app.needs_save_confirmation());
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// `lead_s` seconds of quiet noise, with `knocks` in it at random places,
/// then 80 s of a watch at `bph` and +5 s/d, `snr_db` over the same noise.
fn watch_after(lead_s: f64, knocks: usize, (bph, snr_db, seed): (u32, f64, u64)) -> Vec<f32> {
    let cfg = SynthConfig {
        bph,
        rate_s_per_day: 5.0,
        snr_db,
        beat_error_ms: 0.4,
        duration_s: 80.0,
        seed,
        ..Default::default()
    };
    let watch = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    let mut r = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut random = move || {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        (r >> 11) as f64 / (1u64 << 53) as f64
    };
    // Twelve evenly spread numbers add up to nearly a normal one.
    let noise =
        |random: &mut dyn FnMut() -> f64| 0.003 * ((0..12).map(|_| random()).sum::<f64>() - 6.0);
    let n = (lead_s * 48_000.0) as usize;
    let mut heard: Vec<f32> = (0..n).map(|_| noise(&mut random) as f32).collect();
    for _ in 0..knocks {
        let (at, gain) = (random() * (n - 1500) as f64, 0.05 + 0.4 * random());
        for (i, v) in heard[at as usize..][..1500].iter_mut().enumerate() {
            *v += (gain * (2.0 * random() - 1.0) * (-(i as f64) / 300.0).exp()) as f32;
        }
    }
    let rms = |x: &[f32]| (x.iter().map(|v| f64::from(v * v)).sum::<f64>() / 960.0).sqrt();
    let quiet = watch.chunks_exact(960).map(rms).fold(f64::MAX, f64::min);
    heard.extend(watch.iter().map(|v| v * (0.003 / quiet) as f32));
    heard
}

/// #4048: an Analysis Only test's take opens at the beat rate the Bench
/// showed, its watch heard and read right, though knocks or a quiet minute
/// came before it. Guessed from them, the first four were kept at another
/// rate, or with a whole take's rate thousands of s/d off.
#[test]
fn an_analysis_only_tests_take_opens_at_the_rate_the_bench_showed() {
    let heard = [
        (20.0, 80, (28_800, 18.0, 1)),
        (20.0, 80, (28_800, 18.0, 2)),
        (20.0, 80, (28_800, 18.0, 3)),
        (60.0, 0, (21_600, 18.0, 4)),
        (60.0, 240, (28_800, 18.0, 1)),
    ];
    let one = |(lead_s, knocks, watch): (f64, usize, (u32, f64, u64))| {
        let case = format!("{lead_s}-{knocks}-{}-{}", watch.0, watch.2);
        let (mut app, base, _, tx) = analysis_only_ready(&format!("ao-{case}"), |_| {});
        hear(&mut app, &tx, &watch_after(lead_s, knocks, watch), None);
        app.stop_listening();
        let take = kept_take(&mut app);
        let again = super::tests::reopened(&take);
        for a in [&app, &again] {
            let bph = a.bench.recording.live.as_ref().unwrap().bph();
            assert_eq!(bph, Some(watch.0), "{case}");
            let r = a.card_reading().unwrap();
            assert!(r.watch_heard, "{case}");
            let whole = a.whole_take().unwrap().m;
            assert!(whole.watch_heard, "{case}");
            for rate in [r.rate_s_per_day, whole.rate_s_per_day] {
                assert!((rate.unwrap() - 5.0).abs() < 0.5, "{case}: {rate:?}");
            }
        }
        drop((app, again));
        let _ = std::fs::remove_dir_all(&base);
    };
    std::thread::scope(|s| {
        for h in heard {
            s.spawn(move || one(h));
        }
    });
}

/// #4074: the hours of a test on Auto are read at the watch's own rate
/// though knocks came before it. Held at the rate guessed from them, each
/// of these was thousands of s/d off, in the pane and in the take.
#[test]
fn a_test_begun_with_knocks_reads_its_hours_at_the_watchs_rate() {
    let heard = [(28_800, 18.0, 1), (28_800, 30.0, 3), (18_000, 30.0, 2)];
    let one = |watch: (u32, f64, u64)| {
        let case = format!("{}-{}", watch.0, watch.2);
        let (mut app, base, _, tx) = analysis_only_ready(&format!("knocks-{case}"), |_| {});
        hear(&mut app, &tx, &watch_after(20.0, 80, watch), None);
        app.stop_listening();
        let take = kept_take(&mut app);
        let test = app.bench.test.reserve.as_ref().unwrap();
        assert_eq!(test.bph, Some(watch.0), "{case}");
        let saved = power_reserve::read_whole(&take).unwrap().unwrap();
        for hours in [&test.results.as_ref().unwrap().hours, &saved.hours] {
            assert_eq!(hours.len(), 1, "{case}");
            assert_eq!(hours[0].bph, Some(watch.0), "{case}");
            let rate = hours[0].rate_s_per_day.unwrap();
            let card = app.card_reading().unwrap().rate_s_per_day.unwrap();
            for right in [5.0, card] {
                assert!((rate - right).abs() < 0.5, "{case}: {rate}, not {right}");
            }
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    };
    std::thread::scope(|s| {
        for h in heard {
            s.spawn(move || one(h));
        }
    });
}

/// While the test runs, nothing is read over what was heard with half the
/// watch's rate locked on to, one of its sides lost (#4081).
#[test]
fn a_running_tests_hours_leave_out_what_was_heard_at_another_rate() {
    let (mut app, base, _, tx) = analysis_only_ready("side-lost-running", |_| {});
    let mut heard = Vec::new();
    for (duration_s, odd_gains) in [(180.0, None), (120.0, Some([0.0; 3]))] {
        let cfg = SynthConfig {
            duration_s,
            odd_gains,
            ..Default::default()
        };
        heard.extend(generate(&cfg, |_| 280.0, |_| 0.0).samples);
    }
    hear(&mut app, &tx, &heard, None);
    let rate = |run| app.reserve_hours_reader(run, 0).unwrap()().0[0].rate_s_per_day;
    assert_eq!(rate((200.0, 295.0)), None);
    let whole = rate((0.0, 295.0)).unwrap();
    assert!((whole - 5.0).abs() < 0.5, "{whole}");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// #4081: a watch that loses one side keeps its test's hours at its own
/// rate, in the pane and in the take, though Auto locks at half of it; and
/// when it stops, the test ends at its last beat.
#[test]
fn a_test_whose_watch_loses_a_side_keeps_its_rate_and_its_stop() {
    let (mut app, base, _, tx) = analysis_only_ready("side-lost", |_| {});
    let part = |duration_s: f64, odd_gains| {
        let cfg = SynthConfig {
            duration_s,
            odd_gains,
            ..Default::default()
        };
        generate(&cfg, |_| 280.0, |_| 0.0).samples
    };
    let mut heard = part(180.0, None);
    heard.extend(part(120.0, Some([0.0; 3])));
    // The same noise with no watch in it.
    heard.extend(
        watch_after(625.0, 0, (28_800, 30.0, 1))
            .iter()
            .take(625 * 48_000),
    );
    hear(&mut app, &tx, &heard, None);
    let take = kept_take(&mut app);
    let test = app.bench.test.reserve.as_ref().unwrap();
    let saved = power_reserve::read_whole(&take).unwrap().unwrap();
    for r in [test.results.as_ref().unwrap(), &saved] {
        assert_eq!(r.ending, power_reserve::Ending::Stopped);
        assert!((r.last_beat_s - 300.0).abs() < 1.0, "{}", r.last_beat_s);
        assert_eq!(r.hours[0].bph, Some(28_800));
        let rate = r.hours[0].rate_s_per_day.unwrap();
        assert!((rate - 5.0).abs() < 0.5, "{rate}");
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test of Reverso's with 60 s of a 28,800 watch at 280°
/// heard, its sound kept, set up by `prep` and stopped: the app, its folder
/// and its take, the stopped take read whole.
fn reserve_kept(name: &str, prep: fn(&mut TimegrapherApp)) -> (TimegrapherApp, PathBuf, PathBuf) {
    let (mut app, base, _tx) = reserve_listening(name, prep);
    app.stop_listening();
    app.wait_for_save();
    app.reserve_saved();
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    frames_until(&mut app, |a| a.stop_read_waits().is_none());
    (app, base, take)
}

/// The same, still listening.
fn reserve_listening(
    name: &str,
    prep: fn(&mut TimegrapherApp),
) -> (TimegrapherApp, PathBuf, std::sync::mpsc::Sender<Event>) {
    let base = std::env::temp_dir().join(format!("tg-app-reserve-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let root = base.join("Timegrapher Data");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Reverso")).unwrap();
    let reverso = lib.find("Reverso").unwrap().watch.id.clone();
    drop(lib);
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.use_library(Some(root));
    app.pick_watch(&reverso);
    prep(&mut app);
    app.reset_session(48_000, "a run".into());
    app.bench.session.listen();
    let info = app.info("", 48_000, 16);
    app.bench.session.recorder = Some(Recorder::start(&base.join("unsaved"), info).unwrap());
    let tx = queued_capture(&mut app, &base);
    let at = app.bench.take.position;
    app.bench.test.reserve = Some(reserve::Test::new(at, true, String::new(), 0.0));
    app.bench.test.reserve_read_s = 0.0;
    let cfg = SynthConfig {
        duration_s: 60.0,
        ..Default::default()
    };
    let ticks = generate(&cfg, |_| 280.0, |_| 0.0).samples;
    hear(&mut app, &tx, &ticks, None);
    (app, base, tx)
}

/// The window's frames, as they read the pane's run again, until `done`.
#[track_caller]
fn frames_until(app: &mut TimegrapherApp, done: impl Fn(&TimegrapherApp) -> bool) {
    let ctx = egui::Context::default();
    let t = Instant::now();
    loop {
        app.poll_stop_read();
        app.old_hours_shown(&ctx);
        if done(app) {
            return;
        }
        assert!(t.elapsed().as_secs() < 120, "never came");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A clock 100 ppm fast, timed while listening and left there.
fn clock_left(app: &mut TimegrapherApp) {
    let fit = timegrapher_core::take::clock(None, 0, 0, None, Some(100.0), 60.0);
    app.bench.recording.clock_track = Some(ClockTrack {
        device: "Mic A".into(),
        id: None,
        port: None,
        shown: "Mic A".into(),
        tracker: timegrapher_core::clock::ClockTracker::new(48_000),
        next_s: CLOCK_MEASURE_S,
        fit: fit.unwrap(),
    });
    let left = app.bench.recording.clock_track.as_ref().unwrap();
    assert!(left.fit.is_some(), "a clock left");
}

/// The run the pane shows.
fn run_shown(app: &TimegrapherApp) -> power_reserve::Results {
    let t = app.bench.test.reserve.as_ref().unwrap();
    t.results.clone().expect("its results")
}

/// The run kept in the take's folder.
fn run_kept(take: &Path) -> power_reserve::Results {
    power_reserve::read_in(take).unwrap().expect("its results")
}

/// #4058: a lift angle put right after a Power Reserve Test stops reaches
/// its hour table, and its take once saved; so does a mask. The rate and
/// the run stay as they were, and the old lift gives the old table. Opened
/// again, the table follows the lift too, and the file stays.
#[test]
fn an_ended_runs_table_follows_a_lift_angle_put_right() {
    let (mut app, base, take) = reserve_kept("lift", |a| a.set_lift(44.0));
    let first = run_shown(&app);
    let amplitude = |r: &power_reserve::Results| r.hours[0].amplitude_deg.expect("an amplitude");
    assert!((amplitude(&first) - 237.0).abs() < 4.0, "{first:?}");
    assert_eq!(
        in_the_sound(&app, Some(first.clone())),
        Some(run_kept(&take))
    );
    let written = std::fs::read_to_string(take.join(power_reserve::FILE)).unwrap();

    clock_left(&mut app);
    app.set_lift(52.0);
    frames_until(&mut app, |a| run_shown(a) != first);
    let right = run_shown(&app);
    assert!((amplitude(&right) - 280.0).abs() < 4.0, "{right:?}");
    // On the clock of the take read whole, as the cards are.
    let rate = |r: &power_reserve::Results| r.hours[0].rate_s_per_day.expect("a rate");
    assert!((rate(&right) - rate(&first)).abs() < 1e-6, "{right:?}");
    assert_eq!((right.run_s, right.ending), (first.run_s, first.ending));
    let now = std::fs::read_to_string(take.join(power_reserve::FILE)).unwrap();
    assert_eq!(now, written, "nothing written until it is saved");
    app.set_lift(44.0);
    frames_until(&mut app, |a| run_shown(a) != right);
    let back = run_shown(&app);
    assert!(
        (amplitude(&back) - amplitude(&first)).abs() < 1e-3,
        "{back:?}"
    );

    // Saved at once, before a frame has read it again.
    app.set_lift(52.0);
    app.save_again();
    app.wait_for_save();
    assert_eq!(run_shown(&app), right);
    assert_eq!(
        in_the_sound(&app, Some(right.clone())),
        Some(run_kept(&take))
    );

    app.set_masked(vec![(20.0, 40.0)]);
    frames_until(&mut app, |a| run_shown(a) != right);
    let masked = run_shown(&app).hours[0].read_s;
    assert!(masked < right.hours[0].read_s - 15.0, "{masked}");

    let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
    opened.start_batch(&take);
    read_through(&mut opened);
    frames_until(&mut opened, |a| a.bench.recording.live.is_some());
    let shown = run_shown(&opened);
    assert_eq!(shown, run_kept(&take), "as it was kept");
    clock_left(&mut opened);
    opened.set_lift(60.0);
    frames_until(&mut opened, |a| run_shown(a) != shown);
    let high = run_shown(&opened);
    opened.set_lift(44.0);
    frames_until(&mut opened, |a| run_shown(a) != high);
    let low = run_shown(&opened);
    assert!((amplitude(&low) - 237.0).abs() < 4.0, "{low:?}");
    assert!((rate(&low) - rate(&shown)).abs() < 0.01, "{low:?}");
    assert_eq!(low.hours[0].read_s, high.hours[0].read_s, "one Read");
    // Another beat rate set, its run stays its file's, before its beats are
    // read again at it and after.
    let marked = |o: &mut TimegrapherApp, run_s: f64| {
        let t = o.bench.test.reserve.as_mut().unwrap();
        t.results.as_mut().unwrap().run_s = run_s;
    };
    marked(&mut opened, 1234.0);
    opened.put_bph(Some(18_000));
    opened.reserve_read_now();
    assert_eq!(run_shown(&opened).run_s, 1234.0);
    opened.change_bph(Some(21_600));
    read_through(&mut opened);
    frames_until(&mut opened, |a| a.bench.recording.live.is_some());
    opened.old_hours_shown(&egui::Context::default());
    let other = run_shown(&opened);
    assert_eq!((other.run_s, other.ending), (shown.run_s, shown.ending));
    assert_eq!(run_kept(&take), shown, "the file stays");
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test's take moved to a watch with another lift angle
/// opens with its hours at that one, the old amplitudes never shown; moved
/// back to one with its own, with the first figures. Its file stays, also
/// one kept before it said the lift its hours were read at (#4289).
#[test]
fn a_moved_tests_table_reads_at_its_new_watchs_lift() {
    let (mut app, base, take) = reserve_kept("moved-lift", |a| a.set_lift(52.0));
    let ids = [("Pepsi", 44.0), ("Kermit", 52.0)].map(|(name, lift)| {
        let mut w = library::Watch::new(name);
        w.lift = Some(lift);
        let Ok(Some(lib)) = &mut app.library else {
            panic!("no library")
        };
        lib.add(&w).unwrap();
        lib.find(name).unwrap().watch.id.clone()
    });
    let mut first = run_kept(&take);
    let amplitude = |r: &power_reserve::Results| r.hours.first().and_then(|h| h.amplitude_deg);
    assert!((amplitude(&first).unwrap() - 280.0).abs() < 4.0);
    let mut at = take;
    for says in [true, false] {
        if !says {
            let said = first.read_at.take();
            power_reserve::write(&at, &first).unwrap();
            first.read_at = said;
        }
        let written = std::fs::read_to_string(at.join(power_reserve::FILE)).unwrap();
        assert_eq!(written.contains("read_at"), says);
        for (id, right) in ids.iter().zip([237.0, 280.0]) {
            app.move_take(&at, id);
            let Ok(Some(lib)) = &app.library else {
                panic!("no library")
            };
            let e = lib.watches.iter().find(|w| w.watch.id == *id).unwrap();
            at = e.take_dir(&e.takes[0]);
            app.open_recording(&at, false);
            let opening = run_shown(&app);
            let moved = right < 250.0;
            assert_eq!(amplitude(&opening).is_none(), moved, "{opening:?}");
            read_through(&mut app);
            frames_until(&mut app, |a| {
                a.bench.recording.live.is_some() && amplitude(&run_shown(a)).is_some()
            });
            let now = run_shown(&app);
            assert!((amplitude(&now).unwrap() - right).abs() < 4.0, "{now:?}");
            assert_eq!((now.run_s, now.ending), (first.run_s, first.ending));
            assert_eq!(now == first, !moved, "{now:?}");
            let kept = std::fs::read_to_string(at.join(power_reserve::FILE)).unwrap();
            assert_eq!(kept, written, "its file stays");
        }
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The lift angle its hours were read at set again before those left out on
/// opening are in, while the take still opens or just after: they are read
/// at that one, never left out for good (#4289). One
/// not moved follows a lift angle set while it opens.
#[test]
fn a_moved_tests_table_comes_back_at_its_old_lift_too() {
    let (mut app, base, take) = reserve_kept("moved-back", |a| a.set_lift(52.0));
    let mut w = library::Watch::new("Pepsi");
    w.lift = Some(44.0);
    let id = {
        let Ok(Some(lib)) = &mut app.library else {
            panic!("no library")
        };
        lib.add(&w).unwrap();
        lib.find("Pepsi").unwrap().watch.id.clone()
    };
    app.open_recording(&take, false);
    assert!(app.bench.recording.batch.is_some());
    app.set_lift(44.0);
    read_through(&mut app);
    frames_until(&mut app, |a| {
        let r = run_shown(a);
        (r.hours[0].amplitude_deg).is_some_and(|d| (d - 237.0).abs() < 4.0)
    });
    app.move_take(&take, &id);
    let Ok(Some(lib)) = &app.library else {
        panic!("no library")
    };
    let e = lib.watches.iter().find(|w| w.watch.id == id).unwrap();
    let at = e.take_dir(&e.takes[0]);
    for still_opening in [true, false] {
        app.open_recording(&at, false);
        assert!(run_shown(&app).hours.is_empty(), "left out on opening");
        if still_opening {
            assert!(app.bench.recording.batch.is_some());
            app.set_lift(52.0);
        }
        read_through(&mut app);
        assert!(run_shown(&app).hours.is_empty());
        app.set_lift(52.0);
        frames_until(&mut app, |a| !run_shown(a).hours.is_empty());
        let amplitude = run_shown(&app).hours[0].amplitude_deg.unwrap();
        assert!((amplitude - 280.0).abs() < 4.0, "{amplitude}");
        assert!(app.old_hours_reader().is_none(), "read once");
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// #4058: a run heard at a beat rate set by mistake, which found no run of
/// the watch, is read again once the right one is set, its length and its
/// table too; saved before that is done, its take has them once it is,
/// whether the save ends before the read or after it (Vernon 412).
#[test]
fn an_ended_run_is_read_again_at_the_beat_rate_put_right() {
    for save_first in [true, false] {
        let name = format!("rate-{save_first}");
        let (mut app, base, take) = reserve_kept(&name, |a| a.put_bph(Some(21_600)));
        let wrong = app.bench.test.reserve.as_ref().unwrap().results.clone();
        assert!(wrong.as_ref().is_none_or(|r| r.run_s < 50.0), "{wrong:?}");
        clock_left(&mut app);
        app.change_bph(Some(28_800));
        app.save_again();
        if save_first {
            app.wait_for_save();
        }
        let ran = |a: &TimegrapherApp| {
            let t = a.bench.test.reserve.as_ref().unwrap();
            t.results.as_ref().is_some_and(|r| r.run_s > 55.0)
        };
        frames_until(&mut app, ran);
        if !save_first {
            assert!(app.bench.keeping.saving.is_some(), "still being written");
        }
        app.wait_for_save();
        let right = run_shown(&app);
        assert_eq!(right.ending, power_reserve::Ending::ByHand);
        let hour = &right.hours[0];
        assert!(
            (hour.amplitude_deg.unwrap() - 280.0).abs() < 4.0,
            "{hour:?}"
        );
        assert_eq!(hour.bph, Some(28_800));
        assert!((hour.rate_s_per_day.unwrap() - 5.0).abs() < 1.0, "{hour:?}");
        assert_eq!(in_the_sound(&app, Some(right)), Some(run_kept(&take)));
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #4058: Save Analysis Only right after a lift angle is put right keeps
/// the table at that lift, and so does the run beside the sound of one
/// turned through positions, which a crash would open (Vernon 412). An
/// escapement picked reaches the table too, once the beats are read for it.
#[test]
fn an_ended_runs_other_copies_follow_the_settings_too() {
    let (mut app, base, _) = reserve_kept("copies", |a| a.set_lift(44.0));
    let first = run_shown(&app);
    app.set_lift(52.0);
    app.start_analysis_save(&base.join("analysis"));
    let t = Instant::now();
    while app.bench.keeping.analysis_save.is_some() {
        app.poll_analysis_save();
        assert!(t.elapsed().as_secs() < 120, "never kept");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let (kept, _) = app.bench.keeping.analysis_kept_to.clone().expect("kept");
    let right = run_shown(&app);
    assert_ne!(right.hours, first.hours);
    assert_eq!(
        in_the_sound(&app, Some(right.clone())),
        Some(run_kept(&kept))
    );

    use timegrapher_core::session::Position as Core;
    let cycle = power_reserve::cycle::Cycle::start(&[Core::H6, Core::CH], 20.0, 60.0, 0.0);
    app.bench.test.reserve.as_mut().unwrap().cycle = cycle;
    app.set_lift(44.0);
    frames_until(&mut app, |a| run_shown(a) != right);
    let beside = app
        .bench
        .session
        .recorder
        .as_ref()
        .unwrap()
        .dir()
        .to_path_buf();
    let low = run_shown(&app);
    assert_eq!(
        in_the_sound(&app, Some(low.clone())),
        Some(run_kept(&beside))
    );

    app.bench.take.escapement_set = Some(timegrapher_core::escapement::Escapement::CoAxial);
    app.reserve_read_now();
    assert_eq!(run_shown(&app), low, "not before the engine follows");
    app.keep_escapement();
    frames_until(&mut app, |a| run_shown(a) != low);
    let _ = std::fs::remove_dir_all(&base);
}

/// #4087: a beat rate put right after Stop and saved at once: nothing lets
/// the take go before its run is in it. The question waits for the read,
/// then carries on by itself; Don't Wait goes on at once, and Save Analysis
/// Only is put off.
#[test]
fn letting_a_take_go_waits_for_its_run_to_be_read_again() {
    let (mut app, base, take) = reserve_kept("quit", |a| a.put_bph(Some(21_600)));
    assert!(!app.needs_save_confirmation(), "all saved");
    app.change_bph(Some(28_800));
    app.confirm = Some(Confirm::Quit);
    let ctx = super::tests::themed();
    let ask = |app: &mut TimegrapherApp| {
        let out = ctx.run(screen(), |ctx| app.confirm_dialog(ctx));
        painted_text(&out)
    };
    ask(&mut app);
    let text = ask(&mut app);
    assert!(!text.contains("read again"), "a change to save: {text}");
    app.confirm = None;
    app.save_again();
    app.wait_for_save();
    assert!(app.needs_save_confirmation() && !app.metadata_unsaved());
    app.start_analysis_save(&base.join("analysis"));
    assert!(app.bench.keeping.analysis_save.is_none());

    app.confirm = Some(Confirm::Quit);
    ask(&mut app);
    let text = ask(&mut app);
    assert!(text.contains("read again at its new beat rate"), "{text}");
    assert!(!app.may_close && app.confirm.is_some());
    // Its beats are in before its run is read from them.
    let t = Instant::now();
    while app.stop_read_to_come() {
        assert!(t.elapsed().as_secs() < 120, "never read");
        app.poll_stop_read();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(app.needs_save_confirmation());
    frames_until(&mut app, |a| !a.needs_save_confirmation());
    ask(&mut app);
    assert!(app.may_close && app.confirm.is_none());
    assert!(run_kept(&take).run_s > 55.0);
    // A rate that hears no watch leaves nothing to wait for.
    app.may_close = false;
    app.change_bph(Some(18_000));
    app.save_again();
    app.wait_for_save();
    assert!(app.needs_save_confirmation());
    frames_until(&mut app, |a| !a.needs_save_confirmation());
    // Don't Wait goes on at once.
    app.change_bph(Some(28_800));
    app.save_again();
    app.wait_for_save();
    app.confirm = Some(Confirm::Quit);
    ask(&mut app);
    press_in(&mut app, "Don't Wait", |app, ctx| app.confirm_dialog(ctx));
    ask(&mut app);
    assert!(app.may_close && app.confirm.is_none());
    let _ = std::fs::remove_dir_all(&base);
}

/// #4087: a quit that can't ask, as Cmd+Q on a Mac, waits for that run too;
/// not at a beat rate that isn't saved, nor once Don't Wait was pressed.
#[test]
fn a_quit_that_cant_ask_waits_for_the_run_too() {
    for (saved, answered) in [(true, false), (false, false), (true, true)] {
        let name = format!("exit-{saved}-{answered}");
        let (mut app, base, take) = reserve_kept(&name, |a| a.put_bph(Some(21_600)));
        app.change_bph(Some(28_800));
        if saved {
            app.save_again();
            app.wait_for_save();
        }
        app.bench_exit(answered);
        let run = power_reserve::read_in(&take).unwrap();
        let right = run.is_some_and(|r| r.run_s > 55.0);
        assert_eq!(right, saved && !answered, "{name}");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Another setting changed since the right beat rate was saved, and not
/// saved itself, keeps no run out of its take: it is written on the
/// settings the take has, whether the quit asks or can't, and Quit asks
/// about the change once the run is in (Felix 88 on #4114).
#[test]
fn a_change_not_saved_keeps_no_run_out_of_its_take() {
    let saved = |name: &str| {
        let (mut app, base, take) = reserve_kept(name, |a| a.put_bph(Some(21_600)));
        app.change_bph(Some(28_800));
        app.save_again();
        app.wait_for_save();
        (app, base, take)
    };
    let (mut app, base, take) = saved("as-saved");
    frames_until(&mut app, |a| !a.saved_run_waits());
    let right = run_kept(&take);
    assert!(right.run_s > 55.0);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);

    // As shown: a lift angle set and set back leaves dust in the last digits.
    let hour = |r: &power_reserve::Results| {
        let h = &r.hours[0];
        let amplitude = h.amplitude_deg.map(|a| (a * 100.0).round());
        (r.run_s, amplitude, h.rate_s_per_day, h.read_s, h.bph)
    };
    let ctx = super::tests::themed();
    let ask = |app: &mut TimegrapherApp| {
        let out = ctx.run(screen(), |ctx| app.confirm_dialog(ctx));
        painted_text(&out)
    };
    for exit in [true, false] {
        let (mut app, base, take) = saved(&format!("changed-{exit}"));
        app.set_lift(44.0);
        app.set_masked(vec![(20.0, 40.0)]);
        if exit {
            app.bench_exit(false);
            assert_eq!(hour(&run_kept(&take)), hour(&right));
        } else {
            app.confirm = Some(Confirm::Quit);
            ask(&mut app);
            assert!(ask(&mut app).contains("read again"));
            press_in(&mut app, "Don't Wait", |app, ctx| app.confirm_dialog(ctx));
            ask(&mut app);
            let text = ask(&mut app);
            assert!(text.contains("Quit Without Saving"), "{text}");
            app.confirm = None;
            ask(&mut app);
            app.confirm = Some(Confirm::Quit);
            assert!(app.saved_run_waits(), "asked anew");
            frames_until(&mut app, |a| !a.saved_run_waits());
            assert_eq!(hour(&run_kept(&take)), hour(&right));
            assert_ne!(hour(&run_shown(&app)), hour(&right));
            ask(&mut app);
            let text = ask(&mut app);
            assert!(text.contains("Quit Without Saving"), "{text}");
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #4586: such a run found while the take is copied to another folder, the
/// lift angle changed meanwhile and not saved, goes into the take and the
/// copy, both on the settings they were saved with (Vernon 420 on #4601).
#[test]
fn a_run_found_while_its_take_is_copied_goes_into_both() {
    let (mut app, base, take) = reserve_kept("both", |a| a.put_bph(Some(21_600)));
    app.change_bph(Some(28_800));
    app.save_again();
    app.wait_for_save();
    app.save_into(&base.join("elsewhere"));
    app.set_lift(44.0);
    frames_until(&mut app, |a| {
        let t = a.bench.test.reserve.as_ref().unwrap();
        t.results.as_ref().is_some_and(|r| r.run_s > 55.0)
    });
    assert!(app.bench.keeping.saving.is_some(), "still being written");
    app.wait_for_save();
    let copy = app.bench.session.saved_to().expect("saved").to_path_buf();
    assert_ne!(copy, take);
    assert!(app.metadata_unsaved(), "the lift angle");
    for dir in [&take, &copy] {
        let run = run_kept(dir);
        assert!(run.run_s > 55.0, "{}: {run:?}", dir.display());
        assert_eq!(run.hours[0].bph, Some(28_800));
        let amplitude = run.hours[0].amplitude_deg.expect("an amplitude");
        assert!((amplitude - 280.0).abs() < 4.0, "{amplitude}");
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// #4498: another beat rate picked before the run of the one just saved is
/// read keeps no run out of the take, picked once the save is written or
/// before it is, that run read already or not, with a lift angle set too.
/// The question waits for the run and carries on by itself, and a quit that
/// can't ask waits as well. The take called back has the rate picked.
#[test]
fn a_second_beat_rate_keeps_no_run_out_of_its_take() {
    let ctx = super::tests::themed();
    let ask = |app: &mut TimegrapherApp| {
        let out = ctx.run(screen(), |ctx| app.confirm_dialog(ctx));
        painted_text(&out)
    };
    let run_s = |a: &TimegrapherApp| {
        let t = a.bench.test.reserve.as_ref().unwrap();
        t.results.as_ref().map_or(0.0, |r| r.run_s)
    };
    // Whether the save ends before the pick, and whether the quit asks.
    for (written, asks) in [(true, true), (true, false), (false, true), (false, false)] {
        let name = format!("second-{written}-{asks}");
        let (mut app, base, take) = reserve_kept(&name, |a| a.put_bph(Some(21_600)));
        app.change_bph(Some(28_800));
        app.save_again();
        if written {
            app.wait_for_save();
        } else {
            frames_until(&mut app, |a| run_s(a) > 55.0);
            assert!(app.bench.keeping.saving.is_some(), "still being written");
        }
        app.change_bph(Some(21_600));
        if !written {
            app.set_lift(44.0);
            app.wait_for_save();
        }
        // One quit is at once, the take not read at the rate picked yet.
        if written || asks {
            frames_until(&mut app, |a| !a.run_waits() && !a.stop_read_to_come());
            assert!(run_s(&app) < 50.0, "{name}: at the rate picked");
        }
        let lacks = power_reserve::read_in(&take).unwrap();
        assert!(lacks.is_none_or(|r| r.run_s < 50.0), "{name}");
        if asks {
            app.confirm = Some(Confirm::Quit);
            ask(&mut app);
            // Called off while it waits: as picked, and asked anew.
            press_in(&mut app, "Quit Without Saving", |a, ctx| {
                a.confirm_dialog(ctx)
            });
            ask(&mut app);
            let text = ask(&mut app);
            assert!(text.contains("the beat rate it was saved with"), "{text}");
            press_in(&mut app, "Cancel", |a, ctx| a.confirm_dialog(ctx));
            ask(&mut app);
            assert_eq!(app.bench.take.bph, Some(21_600), "{name}");
            frames_until(&mut app, |a| !a.run_waits() && !a.stop_read_to_come());
            assert!(run_s(&app) < 50.0 && !app.may_close, "{name}");

            app.confirm = Some(Confirm::Quit);
            ask(&mut app);
            press_in(&mut app, "Quit Without Saving", |a, ctx| {
                a.confirm_dialog(ctx)
            });
            assert!(!app.may_close, "{name}");
            frames_until(&mut app, |a| !a.saved_run_waits());
            ask(&mut app);
            assert!(app.may_close && app.confirm.is_none(), "{name}");
            assert_eq!(app.bench.take.bph, Some(21_600), "{name}");
        }
        app.bench_exit(asks);
        assert_eq!(library::manifest_of(&take).unwrap().bph, Some(28_800));
        let run = run_kept(&take);
        assert!(run.run_s > 55.0, "{name}: {run:?}");
        let hour = &run.hours[0];
        let amplitude = hour.amplitude_deg.expect("an amplitude");
        assert!((amplitude - 280.0).abs() < 4.0, "{name}: {hour:?}");
        assert_eq!(hour.bph, Some(28_800), "{name}");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #4498: the run found while the save is written, another rate picked
/// before it ends, and the saved one picked back: its run is waited for and
/// goes into its take (Vernon 412).
#[test]
fn a_saved_beat_rate_picked_back_still_has_its_run_written() {
    let (mut app, base, take) = reserve_kept("picked-back", |a| a.put_bph(Some(21_600)));
    app.change_bph(Some(28_800));
    app.save_again();
    frames_until(&mut app, |a| {
        let t = a.bench.test.reserve.as_ref().unwrap();
        t.results.as_ref().is_some_and(|r| r.run_s > 55.0)
    });
    assert!(app.bench.keeping.saving.is_some(), "still being written");
    app.change_bph(Some(21_600));
    app.wait_for_save();
    app.change_bph(Some(28_800));
    assert!(app.needs_save_confirmation());
    frames_until(&mut app, |a| !a.needs_save_confirmation());
    let run = run_kept(&take);
    assert!(run.run_s > 55.0, "{run:?}");
    assert_eq!(run.hours[0].bph, Some(28_800));
    let amplitude = run.hours[0].amplitude_deg.expect("an amplitude");
    assert!((amplitude - 280.0).abs() < 4.0, "{amplitude}");
    let _ = std::fs::remove_dir_all(&base);
}

/// #4498: a run its take has at the rate saved, or a rate saved that finds
/// none, leaves nothing to wait for when another rate, tried since, is let go.
#[test]
fn a_rate_tried_and_let_go_waits_for_no_run_its_take_has() {
    for (saved, tried) in [(28_800, 21_600), (18_000, 28_800)] {
        let name = format!("tried-{saved}");
        let (mut app, base, take) = reserve_kept(&name, |a| a.put_bph(Some(21_600)));
        app.change_bph(Some(saved));
        app.save_again();
        app.wait_for_save();
        frames_until(&mut app, |a| !a.saved_run_waits());
        let kept = power_reserve::read_in(&take).unwrap();
        let found = kept.as_ref().is_some_and(|r| r.run_s > 55.0);
        assert_eq!(found, saved == 28_800, "{name}");
        app.change_bph(Some(tried));
        app.confirm = Some(Confirm::Quit);
        let ctx = super::tests::themed();
        let _ = ctx.run(screen(), |ctx| app.confirm_dialog(ctx));
        press_in(&mut app, "Quit Without Saving", |a, ctx| {
            a.confirm_dialog(ctx)
        });
        assert!(app.may_close, "{name}");
        assert_eq!(power_reserve::read_in(&take).unwrap(), kept, "{name}");
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A stopped run whose beat rate is as it was is let go at once, its take
/// still being read (Vernon 407 on #4114); and one read again at a rate not
/// saved stays out of its take.
#[test]
fn only_a_beat_rate_saved_since_makes_a_quit_wait() {
    let (mut app, base, _tx) = reserve_listening("at-once", |a| a.put_bph(Some(21_600)));
    app.stop_listening();
    app.wait_for_save();
    app.reserve_saved();
    let take = app.bench.session.saved_to().expect("kept").to_path_buf();
    assert!(app.stop_read_to_come() && !app.needs_save_confirmation());
    app.change_bph(Some(28_800));
    let ran = |a: &TimegrapherApp| {
        let t = a.bench.test.reserve.as_ref().unwrap();
        t.results.as_ref().is_some_and(|r| r.run_s > 55.0)
    };
    frames_until(&mut app, ran);
    let run = power_reserve::read_in(&take).unwrap();
    assert!(run.is_none_or(|r| r.run_s < 50.0), "at the rate saved");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// #4124: a quit while a Power Reserve Test runs, from another tab or by
/// Cmd+Q on a Mac, ends the test: its take has the run, or, with no watch
/// picked, the sound the next start offers back does.
#[test]
fn a_quit_while_a_test_runs_keeps_its_run() {
    for (picked, answered) in [(true, false), (true, true), (false, false)] {
        let prep: fn(&mut TimegrapherApp) = match picked {
            true => |_| {},
            false => |a| a.watches_view.watch_open = None,
        };
        let (mut app, base, _tx) = reserve_listening(&format!("runs-{picked}-{answered}"), prep);
        assert!(app.reserve_running());
        assert_eq!(app.streams(), picked);
        let takes = app.watch_takes_dir();
        app.bench_exit(answered);
        let take = match takes {
            Some(d) if picked => std::fs::read_dir(d)
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path(),
            _ => unsaved::kept_sounds(&base.join("unsaved"))[0].dir.clone(),
        };
        let run = run_kept(&take);
        assert!(run.run_s > 55.0, "{run:?}");
        assert_eq!(run.ending, power_reserve::Ending::ByHand);
        drop(app);
        let mut opened = TimegrapherApp::with_devices(Vec::new(), None);
        opened.start_batch(&take);
        read_through(&mut opened);
        frames_until(&mut opened, |a| a.bench.recording.live.is_some());
        assert_eq!(run_shown(&opened).run_s, run.run_s);
        drop(opened);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// #4131: a test with no watch picked, saved in a folder of the user's while
/// it runs, as Save… at the quit question does, has its run in that take
/// once the app has quit. A quit without saving what was heard since, more
/// than 5 s of it or a lift angle changed too, leaves the take as it was
/// saved, its run so far in it (#4191). A lift angle set since and not saved leaves
/// the run read on the one saved (Vernon 407 on #4147).
#[test]
fn a_test_saved_at_the_quit_question_keeps_its_run() {
    let mut saved_deg = None;
    for (since, lift) in [
        (0, None),
        (2, None),
        (12, None),
        (0, Some(44.0)),
        (2, Some(44.0)),
    ] {
        let (mut app, base, tx) = reserve_listening(&format!("asked-{since}-{lift:?}"), |a| {
            a.watches_view.watch_open = None;
        });
        // All its sound is in the save: a busy machine has some still to take
        // in, which the quit would find not saved.
        let t = Instant::now();
        while app.unsaved_s() < 59.99 {
            assert!(t.elapsed().as_secs() < 60, "{} s", app.unsaved_s());
            app.poll_for(std::time::Duration::from_millis(200));
        }
        let folder = base.join("mine");
        std::fs::create_dir_all(&folder).unwrap();
        app.save_into(&folder);
        app.wait_for_save();
        let take = app.bench.session.saved_to().expect("saved").to_path_buf();
        assert!(app.reserve_running() && !app.needs_save_confirmation());
        // Its run so far goes with the sound: at least as long as heard.
        let saved = power_reserve::read_in(&take).unwrap().expect("a run");
        assert_eq!(saved.ending, power_reserve::Ending::RecordingFailed);
        assert!(saved.run_s > 55.0, "{}", saved.run_s);
        if since > 0 {
            hear(&mut app, &tx, &vec![0.001; since * 48_000], None);
            let t = Instant::now();
            while app.unsaved_s() < since as f64 - 0.1 {
                assert!(t.elapsed().as_secs() < 60, "{} s", app.unsaved_s());
                app.poll_for(std::time::Duration::from_millis(200));
            }
        }
        if let Some(deg) = lift {
            app.set_lift(deg);
        }
        assert_eq!(app.needs_save_confirmation(), since > 5 || lift.is_some());
        app.bench_exit(true);
        let run = power_reserve::read_in(&take).unwrap().unwrap();
        if since > 5 || since > 0 && lift.is_some() {
            assert_eq!(run, saved, "{since}");
        } else {
            assert_eq!(run.ending, power_reserve::Ending::ByHand, "{since}");
            assert!(run.run_s > 55.0, "{since}");
        }
        if since == 0 {
            let deg = run.hours[0].amplitude_deg.expect("an amplitude");
            assert!((deg - *saved_deg.get_or_insert(deg)).abs() < 0.01, "{deg}");
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// A test running as its Quick Listen is kept in the wrong watch, its take
/// saved while it runs and the app then gone: the hours say what they were
/// read at, before the watch's lift angle and after, so they are read at
/// the take's own there and at the next watch's once it is moved (#4344).
#[test]
fn a_running_tests_hours_follow_a_take_kept_in_the_wrong_watch() {
    for read_since in [false, true] {
        let (mut app, base, _tx) = reserve_listening(&format!("wrong-{read_since}"), |a| {
            a.watches_view.watch_open = None;
            a.set_lift(52.0);
        });
        app.bench.recording.quick_listen = true;
        let [wrong, right] = [("Pepsi", 44.0), ("Kermit", 52.0)].map(|(name, lift)| {
            let mut w = library::Watch::new(name);
            w.lift = Some(lift);
            let Ok(Some(lib)) = &mut app.library else {
                panic!("no library")
            };
            lib.add(&w).unwrap();
            lib.find(name).unwrap().watch.clone()
        });
        let ctx = egui::Context::default();
        let read = |app: &mut TimegrapherApp| {
            app.bench.test.reserve_read_s = f64::NEG_INFINITY;
            app.bench.test.reserve_hours_s = f64::NEG_INFINITY;
            app.reserve_tick(&ctx);
            all_hours_read(app);
            let hours = &app.bench.test.reserve.as_ref().unwrap().so_far;
            hours[0].amplitude_deg.expect("an amplitude")
        };
        assert!((read(&mut app) - 280.0).abs() < 4.0);
        app.keep_in_watch(&wrong.id);
        if read_since {
            // Whole by then, as a longer run's hours are.
            app.bench.test.reserve.as_mut().unwrap().so_far[0].span_s = 3600.0;
            assert!((read(&mut app) - 237.0).abs() < 4.0);
            // A mask set since is out of them too, and they say so (#4342).
            app.bench.test.reserve.as_mut().unwrap().so_far[0].span_s = 3600.0;
            app.set_masked(vec![(20.0, 40.0)]);
            read(&mut app);
        }
        app.save_again();
        app.wait_for_save();
        assert!(app.reserve_running());
        let take = app.bench.session.saved_to().expect("saved");
        let kept = run_kept(take);
        let masked = kept.read_at.expect("what they were read at").masked;
        assert_eq!(masked.len(), usize::from(read_since), "{masked:?}");
        let read_s = kept.hours[0].read_s;
        assert_eq!(read_s < 45.0, read_since, "{read_s} s read");
        let moved = base.join("moved");
        std::fs::create_dir(&moved).unwrap();
        for f in std::fs::read_dir(take).unwrap().map(Result::unwrap) {
            std::fs::copy(f.path(), moved.join(f.file_name())).unwrap();
        }
        library::file_take_under(&moved, Some(&wrong), &right, &app.cal.user).unwrap();
        for (dir, want) in [(take, 237.0), (&moved, 280.0)] {
            let run = power_reserve::read_whole(dir).unwrap().expect("a run");
            let deg = run.hours[0].amplitude_deg.expect("an amplitude");
            assert!((deg - want).abs() < 4.0, "{read_since}: {deg} for {want}");
        }
        app.bench.session.discard_recording();
        drop(app);
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Follow the running test until its hours being read in the background are in.
fn all_hours_read(app: &mut TimegrapherApp) {
    let began = Instant::now();
    while app.bench.test.reserve_reading.is_some() {
        assert!(began.elapsed().as_secs() < 60, "never came");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.bench.test.reserve_read_s = f64::NEG_INFINITY;
        app.reserve_follow();
    }
}

/// A lift angle changed in a running test has its settled hours read again
/// in the background, those before on show until then, as read here they held
/// the window for seconds (#4681). Changed again meanwhile, it shows only the
/// last, and as they are read at once.
#[test]
fn a_running_tests_settled_hours_are_read_again_in_the_background() {
    let (mut app, base, _tx) = reserve_listening("settled-again", |a| {
        a.watches_view.watch_open = None;
        a.set_lift(52.0);
    });
    let follow = |app: &mut TimegrapherApp| {
        app.bench.test.reserve_read_s = f64::NEG_INFINITY;
        app.reserve_follow();
    };
    let shown = |app: &TimegrapherApp| {
        let t = app.bench.test.reserve.as_ref().unwrap();
        (t.so_far.clone(), t.so_far_at.as_ref().unwrap().lift_deg)
    };
    app.bench.test.reserve_hours_s = f64::NEG_INFINITY;
    follow(&mut app);
    assert!(app.bench.test.reserve_reading.is_none(), "none settled yet");
    // Whole by then, as a longer run's hours are.
    app.bench.test.reserve.as_mut().unwrap().so_far[0].span_s = 3600.0;
    let before = shown(&app);
    assert_eq!(before.1, 52.0);

    app.set_lift(44.0);
    app.bench.test.reserve_hours_s = f64::NEG_INFINITY;
    follow(&mut app);
    assert!(app.bench.test.reserve_reading.is_some(), "read here");
    assert_eq!(shown(&app), before);

    app.set_lift(48.0);
    while (app.bench.test.reserve_reading.as_ref()).is_some_and(|(_, r)| !r.is_finished()) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    follow(&mut app);
    assert_eq!(shown(&app), before, "read at 44, never shown");
    all_hours_read(&mut app);
    let heard = &app.bench.test.reserve.as_ref().unwrap().heard;
    let run = (heard.first_s.unwrap(), heard.last_s.unwrap());
    let here = app.reserve_hours_reader(run, 0).unwrap()().0;
    assert_eq!(shown(&app), (here, 48.0));
    app.bench.session.discard_recording();
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// Hours still being read as a test ends are let go with it: a new test
/// never shows them (#4681).
#[test]
fn a_new_test_never_shows_the_last_ones_hours() {
    let (mut app, base, _tx) = reserve_listening("last-ones", |a| a.set_lift(52.0));
    let follow = |app: &mut TimegrapherApp| {
        app.bench.test.reserve_read_s = f64::NEG_INFINITY;
        app.reserve_follow();
    };
    app.bench.test.reserve_hours_s = f64::NEG_INFINITY;
    follow(&mut app);
    // Whole by then, as a longer run's hours are.
    app.bench.test.reserve.as_mut().unwrap().so_far[0].span_s = 3600.0;
    app.set_lift(44.0);
    app.bench.test.reserve_hours_s = f64::NEG_INFINITY;
    follow(&mut app);
    let began = Instant::now();
    while !(app.bench.test.reserve_reading.as_ref())
        .expect("being read")
        .1
        .is_finished()
    {
        assert!(began.elapsed().as_secs() < 60, "never came");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    app.begin_reserve();
    follow(&mut app);
    let t = app.bench.test.reserve.as_ref().unwrap();
    assert!(
        t.so_far.is_empty(),
        "{} hours of the last test",
        t.so_far.len()
    );
    app.bench.session.discard_recording();
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// The run a long take shows, never a Power Reserve Test's, isn't kept beside
/// its sound at a quit (Vernon 407 on #4114).
#[test]
fn a_quit_keeps_no_long_takes_run_as_a_tests() {
    let (mut app, base, _tx) = reserve_listening("quit-long", |a| {
        a.watches_view.watch_open = None;
    });
    app.stop_listening();
    let run = app.bench.test.reserve.as_mut().unwrap().results.as_mut();
    run.expect("a run").source = power_reserve::Source::LongTake;
    app.bench_exit(false);
    let kept = unsaved::kept_sounds(&base.join("unsaved"));
    assert_eq!(power_reserve::read_in(&kept[0].dir).unwrap(), None);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// #4087: Save Analysis Only waits for the run of a take never saved too,
/// here a test with no watch picked.
#[test]
fn an_analysis_of_a_take_never_saved_waits_for_its_run() {
    let (mut app, base, _tx) = reserve_listening("never-saved", |a| {
        a.put_bph(Some(21_600));
        a.watches_view.watch_open = None;
    });
    app.stop_listening();
    frames_until(&mut app, |a| a.stop_read_waits().is_none());
    app.change_bph(Some(28_800));
    assert_eq!(app.bench.session.saved_to(), None);
    app.start_analysis_save(&base.join("analysis"));
    assert!(app.bench.keeping.analysis_save.is_none());
    frames_until(&mut app, |a| !a.run_waits());
    app.start_analysis_save(&base.join("analysis"));
    assert!(app.bench.keeping.analysis_save.is_some());
    assert!(run_shown(&app).run_s > 55.0);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// A Power Reserve Test's take with an hour's sound gone from its start or
/// its middle: its hours stand as its file keeps them while nothing they
/// rest on has changed. At another lift angle or with a mask they are left
/// out and it is said why, never read on another hour's sound; the change
/// undone, they show again. With its last hour gone they are read again.
/// Nothing is written into the take (#4254).
#[test]
fn hours_with_sound_gone_are_never_read_on_another_hours() {
    let base = std::env::temp_dir().join(format!("tg-app-hours-gone-{}", std::process::id()));
    for gone in 0..3 {
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let files = [0, 1, 2].map(|i| format!("audio-00{}.wav", i + 1));
        for (i, amplitude) in [300.0, 250.0, 200.0].into_iter().enumerate() {
            let cfg = SynthConfig {
                duration_s: 20.0,
                seed: i as u64,
                ..Default::default()
            };
            let sound = generate(&cfg, |_| amplitude, |_| 0.0);
            timegrapher_core::audio::write_wav(&base.join(&files[i]), &sound).unwrap();
        }
        let paused = [1, 2].map(|i| serde_json::json!({"segment": files[i], "frame": 960_000 * i}));
        let about = serde_json::json!({"sample_rate": 48_000, "segments": files,
            "breaks": paused, "lift_deg": 52.0});
        std::fs::write(base.join("session.json"), about.to_string()).unwrap();
        let listed = |lift: f64| {
            let text = format!(
                "bph = 28800\nlift = {lift}\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n"
            );
            std::fs::write(base.join(MANIFEST), text).unwrap();
        };
        let mut kept = reserve::finished_run(2).results.unwrap();
        (kept.first_beat_s, kept.last_beat_s) = (0.1, 59.0);
        kept.read_at = Some(power_reserve::ReadAt {
            lift_deg: 52.0,
            escapement: Default::default(),
            masked: Vec::new(),
        });
        power_reserve::write(&base, &kept).unwrap();
        let written = std::fs::read_to_string(base.join(power_reserve::FILE)).unwrap();
        let kept = run_kept(&base);
        assert_eq!(kept.hours.len(), 2);
        std::fs::remove_file(base.join(&files[gone])).unwrap();
        let settled = |app: &mut TimegrapherApp| {
            frames_until(app, |a| {
                a.bench.recording.live.is_some() && !a.reserve_outdated()
            });
            run_shown(app)
        };
        let right = |r: &power_reserve::Results, what: &str| match gone {
            2 => assert!(
                r.hours != kept.hours && !r.hours.is_empty(),
                "{what}: {r:?}"
            ),
            _ => {
                assert_eq!(r.hours, [], "{gone} gone, {what}");
                let said = r.hours_words();
                assert_eq!(said.as_deref(), Some(power_reserve::HOURS_OFF_SOUND));
            }
        };
        for lift in [52.0, 44.0] {
            listed(lift);
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            app.start_batch(&base);
            read_through(&mut app);
            let opened = settled(&mut app);
            match lift == 52.0 {
                true => assert_eq!(opened, kept, "{gone} gone, as it was kept"),
                false => right(&opened, "moved"),
            }
            app.set_lift(60.0);
            right(&settled(&mut app), "another lift angle");
            app.set_lift(52.0);
            let back = settled(&mut app);
            if gone < 2 {
                assert_eq!(back, kept, "{gone} gone, at its own lift again");
            }
            app.set_masked(vec![(2.0, 12.0)]);
            right(&settled(&mut app), "a mask");
            app.set_masked(Vec::new());
            if gone < 2 {
                assert_eq!(settled(&mut app), kept, "{gone} gone, the mask off");
            }
            let now = std::fs::read_to_string(base.join(power_reserve::FILE)).unwrap();
            assert_eq!(now, written, "its file stays");
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A mask saved on an opened Power Reserve Test's take is out of its hours
/// when it is opened again, as `session` gives them: the file's, read before
/// it, are never shown. Taken off again, the file's stand, also in one kept
/// before it said what its hours were read at. A mask the test was kept with
/// is in the file's hours, so they show at once (#4342).
#[test]
fn a_mask_saved_on_an_opened_test_stays_out_of_its_hours() {
    let (mut app, base, take) = reserve_kept("saved-mask", |a| a.set_lift(52.0));
    let first = run_kept(&take);
    let opened = || {
        let mut a = TimegrapherApp::with_devices(Vec::new(), None);
        a.start_batch(&take);
        a
    };
    let read = |a: &mut TimegrapherApp| {
        read_through(a);
        frames_until(a, |a| {
            a.bench.recording.live.is_some() && !a.reserve_outdated()
        });
        run_shown(a)
    };
    let saved = |a: &mut TimegrapherApp, masked: Vec<(f64, f64)>| {
        a.set_masked(masked);
        a.save_marks();
        assert!(!a.masks_changed(), "saved");
    };
    for says in [true, false] {
        if !says {
            let old = power_reserve::Results {
                read_at: None,
                ..first.clone()
            };
            power_reserve::write(&take, &old).unwrap();
        }
        let written = std::fs::read_to_string(take.join(power_reserve::FILE)).unwrap();
        let mut a = opened();
        assert_eq!(run_shown(&a), first, "not masked, as it was kept");
        read(&mut a);
        saved(&mut a, vec![(20.0, 40.0)]);
        let masked = read(&mut a);
        assert!(masked.hours[0].read_s < first.hours[0].read_s - 15.0);

        let mut a = opened();
        assert!(run_shown(&a).hours.is_empty(), "never the file's");
        assert_eq!(read(&mut a), masked, "{says}");
        assert!(a.old_hours_reader().is_none(), "read once");
        let session = power_reserve::read_whole(&take).unwrap().unwrap();
        // The window's also names a mask among its breaks, which nothing shows.
        let figures = |r: &power_reserve::Results| {
            let mut hours = r.hours.clone();
            hours.iter_mut().for_each(|h| h.caveats.clear());
            hours
        };
        assert_eq!(figures(&session), figures(&masked), "session's");
        // Changed while it opens, it is read with the mask it has then.
        let mut a = opened();
        a.set_masked(Vec::new());
        assert_eq!(read(&mut a).hours[0].read_s, first.hours[0].read_s);
        saved(&mut a, Vec::new());
        assert_eq!(run_shown(&opened()), first, "the file's again");
        // Put on while it opens, before its beats are in.
        let mut a = opened();
        a.set_masked(vec![(20.0, 40.0)]);
        assert_eq!(read(&mut a), masked, "put on while it opens");
        let now = std::fs::read_to_string(take.join(power_reserve::FILE)).unwrap();
        assert_eq!(now, written, "its file stays");
    }

    // Nor does `session.json` say what they were read at: read again for a
    // mask, by `session` too.
    let record = take.join("session.json");
    let about = std::fs::read_to_string(&record).unwrap();
    let mut unsaid: serde_json::Value = serde_json::from_str(&about).unwrap();
    unsaid.as_object_mut().unwrap().remove("lift_deg").unwrap();
    std::fs::write(&record, unsaid.to_string()).unwrap();
    assert_eq!(run_kept(&take).read_at, None);
    let mut a = opened();
    read(&mut a);
    saved(&mut a, vec![(20.0, 40.0)]);
    let mut a = opened();
    assert!(run_shown(&a).hours.is_empty(), "nothing says, and a mask");
    let hour = read(&mut a).hours[0].read_s;
    assert!(hour < first.hours[0].read_s - 15.0, "{hour}");
    let session = power_reserve::read_whole(&take).unwrap().unwrap();
    assert_eq!(session.hours[0].read_s, hour, "session's");
    saved(&mut a, Vec::new());
    std::fs::write(&record, about).unwrap();

    app.set_masked(vec![(20.0, 40.0)]);
    app.save_again();
    app.wait_for_save();
    let kept = run_kept(&take);
    assert_eq!(
        kept.read_at.as_ref().map(|r| &r.masked[..]),
        Some(&[(20.0, 40.0)][..])
    );
    let mut a = opened();
    assert_eq!(run_shown(&a), kept, "at once");
    assert_eq!(read(&mut a), kept);
    saved(&mut a, Vec::new());
    let mut a = opened();
    assert!(run_shown(&a).hours.is_empty());
    assert_eq!(read(&mut a).hours[0].read_s, first.hours[0].read_s);
    drop((app, a));
    let _ = std::fs::remove_dir_all(&base);
}

/// With an hour's sound gone from its middle, a run's hours show only with
/// the masks its file's were read with: with others saved since they are left
/// out on opening too, and show once the masks are as they were (#4342).
#[test]
fn hours_with_sound_gone_stand_only_with_their_own_masks() {
    let base = std::env::temp_dir().join(format!("tg-app-masks-gone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let files = [1, 2, 3].map(|i| format!("audio-00{i}.wav"));
    for i in [0, 2] {
        let cfg = SynthConfig {
            duration_s: 20.0,
            ..Default::default()
        };
        let sound = generate(&cfg, |_| 280.0, |_| 0.0);
        timegrapher_core::audio::write_wav(&base.join(&files[i]), &sound).unwrap();
    }
    let paused = [1, 2].map(|i| serde_json::json!({"segment": files[i], "frame": 960_000 * i}));
    let about = serde_json::json!({"sample_rate": 48_000, "segments": files,
        "breaks": paused, "lift_deg": 52.0});
    std::fs::write(base.join("session.json"), about.to_string()).unwrap();
    let mask = (2.0, 12.0);
    for read_with in [vec![], vec![mask]] {
        let mut kept = reserve::finished_run(2).results.unwrap();
        (kept.first_beat_s, kept.last_beat_s) = (0.1, 59.0);
        kept.read_at = Some(power_reserve::ReadAt {
            lift_deg: 52.0,
            escapement: Default::default(),
            masked: read_with.clone(),
        });
        power_reserve::write(&base, &kept).unwrap();
        let kept = run_kept(&base);
        for saved in [vec![], vec![mask]] {
            let list: Vec<_> = saved.iter().map(|&(a, b)| [a, b]).collect();
            let text = format!(
                "bph = 28800\nlift = 52.0\n[[recording]]\nfile = \".\"\nposition = \"DU\"\n\
                 masked = {list:?}\n"
            );
            std::fs::write(base.join(MANIFEST), text).unwrap();
            let mut app = TimegrapherApp::with_devices(Vec::new(), None);
            app.start_batch(&base);
            let show = |app: &TimegrapherApp, right: bool| {
                let r = run_shown(app);
                let said = r.hours_words();
                match right {
                    true => assert_eq!(r, kept, "{read_with:?} {saved:?}"),
                    false => assert_eq!(said.as_deref(), Some(power_reserve::HOURS_OFF_SOUND)),
                }
                assert_eq!(r.hours.is_empty(), !right);
            };
            show(&app, saved == read_with);
            read_through(&mut app);
            for masked in [&saved, &vec![(3.0, 9.0)], &read_with] {
                app.set_masked(masked.clone());
                frames_until(&mut app, |a| {
                    a.bench.recording.live.is_some() && !a.reserve_outdated()
                });
                show(&app, *masked == read_with);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// The app's own frames from `events` on, a close it asks for passed back to
/// it as the window does: what the last one drew, or none once it closed.
fn quit_frames(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    mut events: Vec<egui::Event>,
) -> Option<egui::FullOutput> {
    let mut close = false;
    let mut quiet = 0;
    loop {
        let mut input = egui::RawInput {
            events: std::mem::take(&mut events),
            ..screen()
        };
        if close {
            let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            root.events.push(egui::ViewportEvent::Close);
        }
        let mut frame = eframe::Frame::_new_kittest();
        let out = ctx.run(input, |ctx| eframe::App::update(app, ctx, &mut frame));
        let told = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        if close && !told.contains(&egui::ViewportCommand::CancelClose) {
            return None;
        }
        close = told.contains(&egui::ViewportCommand::Close);
        quiet = match close || app.bench.keeping.saving.is_some() {
            true => 0,
            false => quiet + 1,
        };
        if quiet > 4 {
            return Some(out);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The press of `button` in the frame `out`.
pub(super) fn press_on(out: &egui::FullOutput, button: &str) -> Vec<egui::Event> {
    let label = |s: &egui::epaint::ClippedShape| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == button => {
            Some(t.visual_bounding_rect().center())
        }
        _ => None,
    };
    let pos = out.shapes.iter().rev().find_map(label).expect(button);
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    vec![egui::Event::PointerMoved(pos), press(true), press(false)]
}

fn ctrl_q() -> Vec<egui::Event> {
    vec![egui::Event::Key {
        key: egui::Key::Q,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::COMMAND,
    }]
}

/// #4457: Ctrl+Q while guided tests run asks Stop Test…'s question of each,
/// on its station. Keep Measuring calls the quit off with the test going on;
/// Stop Test ends that one and keeps its take, and the app closes once none
/// runs.
#[test]
fn quitting_asks_before_it_ends_a_guided_test() {
    let (mut app, base, _tx) = reserve_listening("quit-asks", |_| {});
    // A Positions Test of another watch on a second station, on show.
    app.add_station();
    assert_eq!(app.add_bench(1), Some(1));
    app.show_bench(1);
    let Ok(Some(lib)) = &mut app.library else {
        panic!("a library");
    };
    lib.add(&library::Watch::new("Pepsi")).unwrap();
    let pepsi = lib.find("Pepsi").unwrap().watch.id.clone();
    app.pick_watch(&pepsi);
    app.reset_session(48_000, "a test".into());
    app.bench.session.listen();
    let info = app.info("", 48_000, 16);
    let second = base.join("second");
    app.bench.session.recorder = Some(Recorder::start(&second, info).unwrap());
    let _tx2 = queued_capture(&mut app, &second);
    app.bench.test.positions_take = true;
    app.bench.test.guided = Some(guided::Test::of_positions(&app.test_positions()));
    let ticks = generate(&SynthConfig::default(), |_| 280.0, |_| 0.0).samples;
    hear(&mut app, &_tx2, &ticks, None);
    app.watches_view.view = View::Watches;
    let running = |a: &TimegrapherApp| {
        [0, 1].map(|i| {
            let t = &a.bench_at(i).test;
            let guided = t.guided.as_ref().is_some_and(|t| t.readings.is_none());
            guided || t.reserve.as_ref().is_some_and(|t| t.running())
        })
    };
    assert_eq!(running(&app), [true, true]);

    let ctx = super::tests::themed();
    // Kept: nothing stops, and nothing closes later.
    let out = quit_frames(&mut app, &ctx, ctrl_q()).expect("asks");
    let said = painted_text(&out);
    assert!(said.contains("Stop the Power Reserve Test?"), "{said}");
    assert_eq!((app.shown_at, app.watches_view.view), (0, View::Bench));
    assert_eq!(running(&app), [true, true], "nothing ends unanswered");
    let keep = press_on(&out, "Keep Measuring");
    let out = quit_frames(&mut app, &ctx, keep).expect("called off");
    assert!(!painted_text(&out).contains("Stop the Power"));
    assert_eq!(running(&app), [true, true]);

    // Stopped one by one, each take kept.
    let out = quit_frames(&mut app, &ctx, ctrl_q()).expect("asks again");
    let stop = press_on(&out, "Stop Test");
    let out = quit_frames(&mut app, &ctx, stop).expect("the other asks");
    let said = painted_text(&out);
    assert!(said.contains("Stop the Positions Test?"), "{said}");
    assert_eq!((app.shown_at, running(&app)), (1, [false, true]));
    let stop = press_on(&out, "Stop Test");
    assert!(quit_frames(&mut app, &ctx, stop).is_none(), "closes");
    assert_eq!(running(&app), [false, false]);
    assert!([0, 1]
        .iter()
        .all(|&i| app.bench_at(i).session.saved_to().is_some()));
    let take = app.bench_at(0).session.saved_to().unwrap();
    assert_eq!(run_kept(take).ending, power_reserve::Ending::ByHand);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}

/// #4457: a test Quit asks about already, its sound in no take, is asked
/// about once; and Stop Test leaves the app open where its take can't be
/// saved, Quit's question then asking about its sound.
#[test]
fn a_test_with_sound_to_lose_is_asked_about_once_at_quit() {
    let none: fn(&mut TimegrapherApp) = |a| a.watches_view.watch_open = None;
    let (mut app, base, _tx) = reserve_listening("quit-once", none);
    assert!(!closes(&mut app));
    assert!(!quit_answer(&mut app, "Cancel"));
    assert!(app.reserve_running() && !app.bench.test.stop_test_ask);
    assert!(!closes(&mut app));
    assert!(quit_answer(&mut app, "Quit Without Saving"));
    assert!(closes(&mut app), "not asked again");
    drop(app);
    let _ = std::fs::remove_dir_all(&base);

    let (mut app, base, _tx) = reserve_listening("quit-unsaved", |_| {});
    let takes = app.watch_takes_dir().unwrap();
    let ctx = super::tests::themed();
    let out = quit_frames(&mut app, &ctx, ctrl_q()).expect("asks");
    let _ = std::fs::remove_dir_all(&takes);
    std::fs::write(&takes, "in its place").unwrap();
    let stop = press_on(&out, "Stop Test");
    let out = quit_frames(&mut app, &ctx, stop).expect("its take can't be saved");
    let said = painted_text(&out);
    assert!(said.contains("Quit Without Saving"), "{said}");
    assert!(!app.reserve_running() && !app.may_close);
    drop(app);
    let _ = std::fs::remove_dir_all(&base);
}
