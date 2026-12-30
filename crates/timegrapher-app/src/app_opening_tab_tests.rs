//! A take's own tab (#4758): the ring and hover while its take opens, the
//! watch's name on it, the bar once all the sound is read, and the Rate
//! card's line at the end of an opened take.

use super::readouts_tests::batch_of;
use super::tabs_tests::{fits, row_of};
use super::take_tab_tests::{a_take, read_whole, two};
use super::tests::{painted_text, themed};
use super::*;
use timegrapher_core::synth::{generate, SynthConfig};

/// A take of an hour, `done` seconds of it read in a minute.
fn an_hour_read(done: f64) -> Batch {
    let mut b = batch_of(3600.0);
    b.started = Instant::now() - std::time::Duration::from_secs(60);
    b.progress = std::sync::Arc::new(done.to_bits().into());
    b
}

/// The window at `wide` for a few frames with the pointer at `mouse`: the
/// last frame, and how soon it asks to be drawn again.
fn window(
    app: &mut TimegrapherApp,
    wide: f32,
    mouse: Option<egui::Pos2>,
) -> (egui::FullOutput, std::time::Duration) {
    let ctx = themed();
    let mut out = None;
    for _ in 0..4 {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(wide, 1000.0),
            )),
            ..Default::default()
        };
        input.events.extend(mouse.map(egui::Event::PointerMoved));
        out = Some(ctx.run(input, |ctx| app.panels(ctx)));
    }
    let out = out.unwrap();
    let again = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    (out, again)
}

/// The rings in a frame: each one's middle, the point its arc starts at and
/// the part of the circle it covers.
fn rings(out: &egui::FullOutput) -> Vec<(egui::Pos2, Vec2, f32)> {
    let mut found = Vec::new();
    for pair in out.shapes.windows(2) {
        let (egui::Shape::Circle(c), egui::Shape::Path(p)) = (&pair[0].shape, &pair[1].shape)
        else {
            continue;
        };
        // On the top row, or alone in a menu: never a strip's marks.
        if c.center.y > 40.0 || c.stroke.width != 2.0 {
            continue;
        }
        let turned: f32 = (p.points.windows(2))
            .map(|w| {
                let (a, b) = (w[0] - c.center, w[1] - c.center);
                (a.x * b.y - a.y * b.x).atan2(a.dot(b))
            })
            .sum();
        found.push((
            c.center,
            p.points[0] - c.center,
            turned / std::f32::consts::TAU,
        ));
    }
    found
}

/// While a take opens its tab shows a ring filled clockwise from the top by
/// the part read; with all of it read, a short piece turns. The tab on show
/// or not, drawn again by itself, nothing on the row moving as it comes and
/// goes; under the pointer the × shows in its place.
#[test]
fn a_takes_tab_shows_a_ring_while_it_opens() {
    let mut app = two();
    app.open_take_tab(a_take("ring", "2026-12-23 09.54"));
    read_whole(&mut app);
    for shown in [1, 0] {
        app.show_bench(shown);
        for wide in [2560.0, 1000.0] {
            let at = format!("tab {shown} on show at {wide}");
            app.with_bench(1, |a| a.bench.recording.batch = None);
            let (open, _) = window(&mut app, wide, None);
            assert!(rings(&open).is_empty(), "{at}");
            let row = row_of(&open.shapes);
            fits(&row, wide);
            for (done, part) in [(900.0, 0.25), (1800.0, 0.5), (3600.0, 0.24)] {
                let b = an_hour_read(done);
                app.with_bench(1, |a| a.bench.recording.batch = Some(b));
                let (out, again) = window(&mut app, wide, None);
                let ring = rings(&out);
                assert_eq!(ring.len(), 1, "{at}, {done}");
                assert!((ring[0].2 - part).abs() < 0.01, "{at}, {done}: {ring:?}");
                let top = ring[0].1.x.abs() < 0.01 && ring[0].1.y < 0.0;
                assert_eq!(top, done < 3600.0, "{at}, {done}: {ring:?}");
                assert_eq!(row_of(&out.shapes), row, "{at}, {done}: the row moved");
                assert!(again.as_millis() <= 250, "{at}, {done}: {again:?}");
                let (out, _) = window(&mut app, wide, Some(ring[0].0));
                assert!(rings(&out).is_empty(), "{at}, {done}: over the ×");
            }
        }
    }
}

/// The ring goes when the open fails and when it is called off, the tab's
/// take read before or not.
#[test]
fn the_ring_goes_when_the_open_fails_or_is_called_off() {
    for fails in [true, false] {
        let mut app = two();
        app.open_take_tab(a_take(&format!("ring-{fails}"), "Ends"));
        read_whole(&mut app);
        app.bench.recording.batch = Some(an_hour_read(900.0));
        let (out, _) = window(&mut app, 2560.0, None);
        assert_eq!(rings(&out).len(), 1);
        match fails {
            // Its sender is gone: the reading ended without an answer.
            true => app.poll_batch(),
            false => app.cancel_open(),
        }
        let (out, _) = window(&mut app, 2560.0, None);
        assert!(rings(&out).is_empty(), "fails: {fails}");
    }
}

/// A tab listed in "+" shows the ring before its name; a station's tab
/// never shows one.
#[test]
fn a_tab_listed_in_plus_shows_the_ring_and_a_stations_never() {
    let mut app = two();
    app.open_take_tab(a_take("ring-plus", "Listed"));
    read_whole(&mut app);
    for i in 0..2 {
        app.with_bench(i, |a| a.bench.recording.batch = Some(an_hour_read(900.0)));
    }
    let found = |i: usize| {
        let out = themed().run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.folded_tab(ui, i));
        });
        rings(&out).len()
    };
    assert_eq!((found(0), found(1)), (0, 1));
}

/// The hover of a take's tab as it opens, with the time to go once there is
/// a pace to go by, and once all its sound is read.
#[test]
fn an_opening_tabs_hover_says_how_far() {
    let mut app = two();
    app.open_take_tab(a_take("hover", "2026-12-23 09.54 Power Reserve"));
    read_whole(&mut app);
    let own = "Opening 2026-12-23 09.54 Power Reserve";
    let hint = |app: &mut TimegrapherApp, b: Batch| {
        app.bench.recording.batch = Some(b);
        app.tab_hint(1)
    };
    let mut just = an_hour_read(1800.0);
    just.started = Instant::now();
    assert_eq!(hint(&mut app, just), format!("{own}: 50%."));
    let far = hint(&mut app, an_hour_read(1800.0));
    assert_eq!(far, format!("{own}: 50%, about 1:00 to go."));
    let all = hint(&mut app, an_hour_read(3600.0));
    let still = "still checking the quiet parts for another watch";
    assert_eq!(all, format!("{own}: {still}."));
    let mut unknown = an_hour_read(1800.0);
    unknown.duration_s = None;
    assert_eq!(hint(&mut app, unknown), format!("{own}."));
}

/// Once all the sound is read the bars on the Paper Strip and in the status
/// bar are never full: a short piece moves along each.
#[test]
fn a_bar_with_all_the_sound_read_is_a_short_piece_that_moves() {
    let mut app = TimegrapherApp::with_devices(Vec::new(), None);
    app.bench.recording.batch = Some(an_hour_read(3600.0));
    let ctx = themed();
    let mut at = |time: f64| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1600.0, 1000.0),
            )),
            time: Some(time),
            ..Default::default()
        };
        // The first frame only finds the room each part takes.
        let _ = ctx.run(input.clone(), |ctx| app.panels(ctx));
        let out = ctx.run(input, |ctx| app.panels(ctx));
        let bars: Vec<egui::Rect> = (out.shapes.windows(2))
            .filter_map(|w| match (&w[0].shape, &w[1].shape) {
                (egui::Shape::Rect(track), egui::Shape::Rect(piece))
                    if piece.fill == theme::palette(true).accent
                        && track.rect.contains_rect(piece.rect)
                        && [14.0, 16.0].contains(&track.rect.height()) =>
                {
                    let share = piece.rect.width() / track.rect.width();
                    assert!((0.2..0.3).contains(&share), "{share}");
                    Some(piece.rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(bars.len(), 2, "the strip's and the status bar's");
        bars
    };
    let (a, b) = (at(1.0), at(2.0));
    assert!(a[0].left() < b[0].left() && a[1].left() < b[1].left());
}

/// A library of watches of these names under a take of test `test`, in
/// use, its scan's order that of the names given.
fn with_watches(test: &str, names: &[&str]) -> TimegrapherApp {
    let mut app = two();
    let root = a_take(test, "none").parent().unwrap().join("Watches");
    let mut lib = library::Library::create(&root).unwrap();
    for n in names {
        lib.add(&library::Watch::new(n)).unwrap();
    }
    drop(lib);
    app.use_library(Some(root));
    app
}

fn library_of(app: &mut TimegrapherApp) -> &mut library::Library {
    match &mut app.library {
        Ok(Some(l)) => l,
        _ => panic!("a library"),
    }
}

/// Open a new take called `take`, of the watch called `watch`.
fn open_of(app: &mut TimegrapherApp, watch: &str, take: &str) {
    let l = library_of(app);
    let takes = l.find(watch).unwrap().dir.join(library::TAKES);
    // A folder of its own for each, as tests run at once.
    static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let made = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let test = format!("of-{made}");
    std::fs::create_dir_all(&takes).unwrap();
    let to = takes.join(take);
    timegrapher_core::recorder::rename_settled(&a_take(&test, take), &to).unwrap();
    l.scan();
    app.open_take_tab(to);
    read_whole(app);
    app.take_tab_settled();
}

fn names(app: &TimegrapherApp) -> Vec<String> {
    (1..app.bench_count()).map(|i| app.tab_name(i)).collect()
}

/// A take's tab reads its watch's name; takes of one watch add their dates,
/// and those of one day their times, as they open and close. The name
/// follows a watch renamed, and another picked on the tab.
#[test]
fn a_takes_tab_is_named_for_its_watch() {
    let mut app = with_watches("names", &["Datejust", "Explorer"]);
    open_of(&mut app, "Datejust", "2026-12-23 09.54 Power Reserve");
    assert_eq!(names(&app), ["Datejust"]);
    assert_eq!(
        app.tab_hint(1),
        "2026-12-23 09.54 Power Reserve, a take of Datejust. This tab doesn't listen."
    );
    open_of(&mut app, "Explorer", "2026-12-23 11.23");
    assert_eq!(names(&app), ["Datejust", "Explorer"]);
    open_of(&mut app, "Datejust", "2026-11-18 11.51");
    let two_days = ["Datejust · 2026-12-23", "Explorer", "Datejust · 2026-11-18"];
    assert_eq!(names(&app), two_days);
    open_of(&mut app, "Datejust", "2026-12-23 14.20");
    let one_day = [
        "Datejust · 2026-12-23 09.54",
        "Explorer",
        "Datejust · 2026-11-18",
        "Datejust · 2026-12-23 14.20",
    ];
    assert_eq!(names(&app), one_day);
    // A message a tab said is still that tab's, by the name it has now.
    app.show_bench(1);
    app.info_msg("Saved.".into());
    app.show_bench(0);
    let here = |app: &TimegrapherApp| app.message_here().unwrap().0;
    assert_eq!(here(&app), "Datejust · 2026-12-23 09.54: Saved.");
    app.close_tab(4);
    app.close_tab(3);
    assert_eq!(names(&app), ["Datejust", "Explorer"]);
    assert_eq!(here(&app), "Datejust: Saved.");

    let l = library_of(&mut app);
    let i = (l.watches.iter().position(|w| w.watch.name == "Datejust")).unwrap();
    l.watches[i].watch.name = "Wimbledon".into();
    assert_eq!(names(&app), ["Wimbledon", "Explorer"]);
    // Another watch picked on a tab, not on show since.
    let id = l_id(&mut app, "Wimbledon");
    app.show_bench(2);
    app.watches_view.pick(watches_view::Picked::watch(id));
    app.show_bench(0);
    let picked = [
        "Wimbledon · 2026-12-23 09.54",
        "Wimbledon · 2026-12-23 11.23",
    ];
    assert_eq!(names(&app), picked);
}

/// Two takes of one name, of two watches: a message said on one's tab is
/// never the other's.
#[test]
fn a_message_is_its_tabs_with_two_takes_of_one_name() {
    let mut app = with_watches("one-name", &["Datejust", "Explorer 2"]);
    open_of(&mut app, "Datejust", "2026-12-23 09.54");
    open_of(&mut app, "Explorer 2", "2026-12-23 09.54");
    let here = |app: &TimegrapherApp| app.message_here().unwrap().0;
    app.info_msg("Saved.".into());
    assert_eq!(here(&app), "Saved.");
    for other in [0, 1] {
        app.show_bench(other);
        assert_eq!(here(&app), "Explorer 2: Saved.", "from tab {other}");
    }
    app.close_tab(2);
    assert_eq!(here(&app), "2026-12-23 09.54: Saved.", "its tab closed");
}

/// A plan's run keeps the plan's name with another take of its watch open,
/// which adds no date for it. A take from outside Watches keeps the watch
/// it names over one picked since, its tab on show or not.
#[test]
fn a_run_and_a_take_from_outside_keep_their_names() {
    use timegrapher_core::plan::{Plan, Run, RunDownPositions, Step, Until};
    let mut app = with_watches("run", &["Datejust"]);
    open_of(&mut app, "Datejust", "2026-12-23 09.54");
    let plan = Plan {
        name: "Morning Check".into(),
        steps: vec![Step::cycle(RunDownPositions::CycleSix, Until::Stops)],
    };
    let id = "0123456789abcdef".to_string();
    let run = Run::new(id, "w", &plan, "2026-12-23T14:20:00Z", None).unwrap();
    // By the folder of its watch, as Watches opens it.
    let dir = library_of(&mut app).find("Datejust").unwrap().dir.clone();
    app.open_run(dir, run);
    app.take_tab_settled();
    let of = app.named_watch().map(|w| w.0);
    assert_eq!(of.as_deref(), Some("Datejust"), "the run's own watch");
    assert_eq!(names(&app), ["Datejust", "Morning Check"]);

    app.open_in_tab(a_take("outside", "2026-12-24 08.00"), None);
    read_whole(&mut app);
    let id = l_id(&mut app, "Datejust");
    app.watches_view.pick(watches_view::Picked::watch(id));
    app.bench.take.watch = "YM42".into();
    for shown in [3, 0] {
        app.show_bench(shown);
        assert_eq!(names(&app), ["Datejust", "Morning Check", "YM42"]);
    }
}

fn l_id(app: &mut TimegrapherApp, name: &str) -> String {
    library_of(app).find(name).unwrap().watch.id.clone()
}

/// Takes of two watches of one name add their dates too, or their tabs
/// would read alike; a take whose folder gives no date where one is needed, and takes begun in
/// one minute, keep their own names; so does one with no watch.
#[test]
fn a_tab_keeps_the_takes_name_where_the_watch_doesnt_tell_it() {
    let mut app = with_watches("alike", &["Datejust", "Other"]);
    open_of(&mut app, "Datejust", "2026-12-23 09.54");
    open_of(&mut app, "Other", "2026-12-24 09.54");
    let l = library_of(&mut app);
    for w in &mut l.watches {
        w.watch.name = "Datejust".into();
    }
    assert_eq!(
        names(&app),
        ["Datejust · 2026-12-23", "Datejust · 2026-12-24"]
    );
    let mut app = with_watches("undated", &["Datejust"]);
    open_of(&mut app, "Datejust", "2026-12-23 09.54");
    open_of(&mut app, "Datejust", "After service");
    assert_eq!(names(&app), ["Datejust · 2026-12-23", "After service"]);
    open_of(&mut app, "Datejust", "2026-12-23 09.54 Dial Up");
    let own = [
        "2026-12-23 09.54",
        "After service",
        "2026-12-23 09.54 Dial Up",
    ];
    assert_eq!(names(&app), own);
    let bare = a_take("bare", "2026-12-25 10.00");
    app.open_in_tab(bare, None);
    read_whole(&mut app);
    assert_eq!(names(&app)[3], "2026-12-25 10.00");
}

/// The whole top row, its icons too, stays in the narrowest window with a
/// tab on show named for a watch, a date and a time.
#[test]
fn a_dated_tab_leaves_the_narrow_top_row_its_room() {
    for second in ["2026-12-23 18.20", "2026-11-18 11.51"] {
        let test = format!("narrow-{}", &second[5..7]);
        let mut app = with_watches(&test, &["41mm Datejust Wimbledon"]);
        open_of(&mut app, "41mm Datejust Wimbledon", "2026-12-23 09.54");
        open_of(&mut app, "41mm Datejust Wimbledon", second);
        let (out, _) = window(&mut app, 800.0, None);
        fits(&row_of(&out.shapes), 800.0);
    }
}

/// A name cut keeps a take's date and time together while they fit.
#[test]
fn a_cut_tab_name_keeps_the_date_and_time() {
    let w = |t: &str| t.chars().count() as f32;
    let cut = |name: &str, cap: f32| tabs::cut_name(name, cap, &w);
    let timed = "41mm Datejust · 2026-12-23 09.54";
    assert_eq!(cut(timed, 26.0), "41mm Dat… 2026-12-23 09.54");
    assert_eq!(cut(timed, 18.0), "… 2026-12-23 09.54");
    assert_eq!(cut(timed, 17.0), "… 09.54");
    assert_eq!(
        cut("41mm Datejust · 2026-12-23", 20.0),
        "41mm Dat… 2026-12-23"
    );
    assert_eq!(cut("41mm Datejust · 2026-12-23", 11.0), "… 12-23");
    assert_eq!(cut("Left · by the window", 12.0), "Left… window");
}

/// An opened take whose watch stops before the end: the Rate card says "At
/// the end of the take" under "No Regular Beat", alone of the cards; not
/// with the strip moved back, nor while listening.
#[test]
fn the_rate_card_says_it_reads_the_end_of_an_opened_take() {
    let cfg = SynthConfig {
        bph: 28_800,
        duration_s: 40.0,
        ..Default::default()
    };
    let mut audio = generate(&cfg, |_| 280.0, |_| 0.0);
    // Then ticks up to 15 ms off their beat, too uneven for a watch.
    let fs = audio.sample_rate as usize;
    let tick = audio.samples[..fs / 20].to_vec();
    audio.samples.resize(70 * fs, 0.0);
    let mut seed = 1u32;
    for beat in 8 * 40..8 * 69 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let late = seed as usize % (fs * 3 / 100);
        let at = beat * fs / 8 + late;
        for (s, k) in audio.samples[at..].iter_mut().zip(&tick) {
            *s += k;
        }
    }
    let take = a_take("at-end", "Stops");
    timegrapher_core::audio::write_wav(&take.join("du.wav"), &audio).unwrap();
    let mut app = two();
    app.open_take_tab(take);
    read_whole(&mut app);
    app.bench.panes_view.readings_pinned = true;
    let said = |app: &mut TimegrapherApp, wide: f32| {
        let (out, _) = window(app, wide, None);
        let text = painted_text(&out);
        assert!(!text.contains("Heard "), "{text}");
        ["At the end of the take", "Take's end"].map(|t| text.matches(t).count())
    };
    // Drawn, the app reads the whole take, then listens for another rate,
    // saying "Analysing": wait for both.
    let ctx = themed();
    let t = std::time::Instant::now();
    while app.whole_take_shown(&ctx).is_none() || app.other_rate_wanted().is_some() {
        assert!(t.elapsed().as_secs() < 60, "still reading");
        app.poll();
        said(&mut app, 2560.0);
    }
    let words = app.cards_unheard().map(|w| w.0);
    assert_eq!(words.as_deref(), Some("No Regular Beat"));
    for (wide, line) in [(2560.0, [1, 0]), (1000.0, [0, 1]), (800.0, [0, 1])] {
        assert_eq!(said(&mut app, wide), line, "at {wide}");
    }
    let status = ("No Regular Beat".to_string(), String::new());
    app.bench.panes_view.strip_fit = false;
    app.bench.panes_view.strip.set_span(15.0);
    app.bench.panes_view.strip_end = Some(65.0);
    let words = app.cards_unheard().map(|w| w.0);
    assert_eq!(words.as_deref(), Some("No Regular Beat"), "at 65 s too");
    assert_eq!(said(&mut app, 2560.0), [0, 0]);
    app.bench.panes_view.strip_end = None;
    assert!(app.at_end_texts(Some(&status)).is_some());
    let _tx = super::tests::queued_capture(&mut app, &std::env::temp_dir());
    assert!(app.running());
    assert_eq!(app.at_end_texts(Some(&status)), None);
}

/// The words on the Paper Strip's bar and on the status bar's read over the
/// filled part and past it, in both themes (#4768).
#[test]
fn the_words_on_a_bar_read_past_its_filled_part() {
    // The strip's few characters pass the filled part only near its start.
    for (dark, part) in [(true, 0.02), (true, 0.2), (false, 0.02), (false, 0.2)] {
        let mut app = TimegrapherApp::with_devices(Vec::new(), None);
        app.bench.recording.batch = Some(an_hour_read(part * 3600.0));
        let ctx = themed();
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1600.0, 1000.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input.clone(), |ctx| app.panels(ctx));
        let out = ctx.run(input, |ctx| app.panels(ctx));
        let percent = format!("{:.0}%", 100.0 * part);
        for words in [percent.clone(), format!("Analysing, {percent}")] {
            let what = format!("{words}, dark {dark}");
            let on =
                |s: &egui::Shape| matches!(s, egui::Shape::Text(t) if t.galley.text() == words);
            let first = out.shapes.iter().position(|c| on(&c.shape));
            let first = first.unwrap_or_else(|| panic!("no {what}"));
            let [egui::Shape::Rect(track), egui::Shape::Rect(piece)] =
                [&out.shapes[first - 2].shape, &out.shapes[first - 1].shape]
            else {
                panic!("{what}: no bar under it");
            };
            let mut seen = [false; 2];
            let egui::Shape::Text(t) = &out.shapes[first].shape else {
                unreachable!()
            };
            let across = t.galley.rect.translate(t.pos.to_vec2());
            for x in (across.left() as i32 + 1)..across.right() as i32 {
                let x = x as f32;
                let filled = piece.rect.x_range().contains(x);
                let ground = if filled { piece.fill } else { track.fill };
                let top = (out.shapes.iter().rev())
                    .find(|c| on(&c.shape) && c.clip_rect.x_range().contains(x));
                let Some(egui::Shape::Text(t)) = top.map(|c| &c.shape) else {
                    panic!("{what}: nothing at {x}");
                };
                let own = t.galley.job.sections[0].format.color;
                let colour = if own == egui::Color32::PLACEHOLDER {
                    t.fallback_color
                } else {
                    own
                };
                let stands_out = theme::contrast(colour, ground);
                assert!(stands_out > 3.0, "{what} at {x}: {stands_out}");
                seen[usize::from(filled)] = true;
            }
            assert!(seen[0] || part > 0.1, "{what}: past the filled part too");
            assert!(seen[1], "{what}: over the filled part too");
        }
    }
}
