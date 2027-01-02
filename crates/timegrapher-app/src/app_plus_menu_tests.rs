//! The "+" menu (#3259): the microphones no station has, then Open a
//! Take › each watch's latest takes, then Open a Take From a Folder…; and
//! Watches' Open.

use super::tests::{painted_text, themed};
use super::*;
use crate::app::tabs::{TakePick, OPEN_A_TAKE, OPEN_TAKE, SHOW_ALL, TAKES_LISTED};

/// Three inputs, a, b and c; Station 1 on a, Station 2 on b, each with
/// its tab; a Watches folder under `base` with Alpha's twelve takes,
/// Bravo with none, and one unsorted take.
fn stocked(base: &Path) -> TimegrapherApp {
    let device = |id: &str, name: &str| InputDevice {
        id: id.into(),
        name: name.into(),
        manufacturer: None,
        is_default: false,
        default_config: None,
        supported: Vec::new(),
    };
    let mut app = TimegrapherApp::with_devices(
        vec![
            device("coreaudio:a", "A Mic"),
            device("coreaudio:b", "B Mic"),
            device("coreaudio:c", "C Mic"),
        ],
        None,
    );
    app.bench.recording.devices_listed = true;
    app.bench.recording.device = Some("coreaudio:a".into());
    app.add_station();
    app.stations[1].mic = Some("coreaudio:b".into());
    app.station_tabs_settled();
    let root = base.join("Watches");
    let mut lib = library::Library::create(&root).unwrap();
    lib.add(&library::Watch::new("Alpha")).unwrap();
    lib.add(&library::Watch::new("Bravo")).unwrap();
    let alpha = lib.find("Alpha").unwrap().dir.join(library::TAKES);
    for day in 1..=12 {
        a_take(&alpha.join(format!("2026-12-{day:02} 09.00 Dial Up")));
    }
    a_take(&lib.unsorted_dir().unwrap().join("2026-11-30 10.15 Dial Up"));
    drop(lib);
    app.use_library(Some(root));
    app
}

/// A take of one second of silence, dial up, in `dir`.
pub(crate) fn a_take(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let audio = timegrapher_core::audio::Audio {
        samples: vec![0.0; 48_000],
        sample_rate: 48_000,
    };
    timegrapher_core::audio::write_wav(&dir.join("du.wav"), &audio).unwrap();
    std::fs::write(
        dir.join("session.toml"),
        "bph = 28800\n\n[[recording]]\nfile = 'du.wav'\nposition = 'DU'\n",
    )
    .unwrap();
}

fn base(name: &str) -> PathBuf {
    let b = std::env::temp_dir().join(format!("otg-plus-menu-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&b);
    b
}

/// A frame of the window with `events`.
fn frame(
    app: &mut TimegrapherApp,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    let input = egui::RawInput {
        events,
        ..super::tests::screen()
    };
    ctx.run(input, |ctx| {
        app.panels(ctx);
        theme::popups_above_dialogs(ctx);
    })
}

/// Where `words` are painted, each time, in paint order.
fn placed(out: &egui::FullOutput, words: &str) -> Vec<egui::Rect> {
    (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == words => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
        .collect()
}

/// A click at `at`, then a frame; the last frame's output.
fn click(app: &mut TimegrapherApp, ctx: &egui::Context, at: egui::Pos2) -> egui::FullOutput {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let _ = frame(app, ctx, vec![egui::Event::PointerMoved(at)]);
    let _ = frame(app, ctx, vec![press(true)]);
    let _ = frame(app, ctx, vec![press(false)]);
    frame(app, ctx, vec![])
}

/// The pointer resting on `at` for a few frames, as a submenu opens;
/// the last frame's output.
fn hover(app: &mut TimegrapherApp, ctx: &egui::Context, at: egui::Pos2) -> egui::FullOutput {
    let mut out = frame(app, ctx, vec![egui::Event::PointerMoved(at)]);
    for _ in 0..4 {
        std::thread::sleep(Duration::from_millis(60));
        out = frame(app, ctx, vec![]);
    }
    out
}

/// "+" opened: its groups top to bottom, a separator between each. The
/// microphones held by a station aren't listed; Open a Take lists the
/// watches in the Watches list's order, then Unsorted Takes; a watch
/// lists its ten latest takes, newest first, then Show All in Watches.
#[test]
fn plus_lists_free_microphones_then_takes_then_a_folder() {
    let b = base("groups");
    let mut app = stocked(&b);
    let ctx = themed();
    let mut out = frame(&mut app, &ctx, vec![]);
    for _ in 0..2 {
        out = frame(&mut app, &ctx, vec![]);
    }
    let plus = placed(&out, "+")[0];
    let out = click(&mut app, &ctx, plus.center());
    let text = painted_text(&out);
    for held in ["A Mic", "B Mic"] {
        assert!(placed(&out, held).is_empty(), "{held} listed: {text}");
    }
    let y = |w: &str| placed(&out, w).first().map(|r| r.center().y);
    let order =
        ["C Mic", OPEN_A_TAKE, OPEN_TAKE.0].map(|w| y(w).unwrap_or_else(|| panic!("{w}: {text}")));
    assert!(order.windows(2).all(|p| p[0] < p[1]), "{order:?}");
    // A separator between each group: a line between each pair.
    let lines: Vec<f32> = (out.shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::LineSegment { points, .. } if points[0].y == points[1].y => {
                Some(points[0].y)
            }
            _ => None,
        })
        .collect();
    for p in order.windows(2) {
        assert!(
            lines.iter().any(|&l| l > p[0] && l < p[1]),
            "{lines:?} {order:?}"
        );
    }

    let at = placed(&out, OPEN_A_TAKE)[0].center();
    let out = hover(&mut app, &ctx, at);
    let text = painted_text(&out);
    let watches = ["Alpha", "Bravo", tabs::UNSORTED_TAKES].map(|w| {
        placed(&out, w)
            .last()
            .map(|r| r.center().y)
            .unwrap_or_else(|| panic!("{w}: {text}"))
    });
    assert!(watches.windows(2).all(|p| p[0] < p[1]), "{watches:?}");

    let at = placed(&out, "Alpha").last().unwrap().center();
    let out = hover(&mut app, &ctx, at);
    let text = painted_text(&out);
    let listed: Vec<String> = (1..=12)
        .rev()
        .map(|d| format!("2026-12-{d:02} 09:00 · DU"))
        .filter(|w| !placed(&out, w).is_empty())
        .collect();
    let want: Vec<String> = (3..=12)
        .rev()
        .map(|d| format!("2026-12-{d:02} 09:00 · DU"))
        .collect();
    assert_eq!(listed.len(), TAKES_LISTED);
    assert_eq!(listed, want, "{text}");
    let first = placed(&out, &want[0])[0].center().y;
    let last = placed(&out, &want[9])[0].center().y;
    let all = placed(&out, SHOW_ALL)[0].center().y;
    assert!(first < last && last < all, "newest first, then {SHOW_ALL}");
    // Painted over "+" and Open a Take, so where a narrow window opens it
    // to the left over them, every row shows and can be picked (Walter
    // 245).
    let painted = |w: &str| {
        (out.shapes.iter())
            .position(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == w))
            .unwrap()
    };
    assert!(painted(&want[0]) > painted(OPEN_TAKE.0));
    assert!(painted(&want[0]) > painted("Unsorted Takes"));
    let _ = std::fs::remove_dir_all(&b);
}

/// Opened a second time, "+" › Open a Take › a watch still paints its
/// takes over the menus under it, from the first frame they show: where
/// "+" sits far right and they open to the left, none hides under "+"
/// (Walter 245).
#[test]
fn a_watchs_takes_stay_on_top_when_plus_opens_again() {
    let b = base("again");
    let mut app = stocked(&b);
    let ctx = themed();
    let mut out = frame(&mut app, &ctx, vec![]);
    for _ in 0..2 {
        out = frame(&mut app, &ctx, vec![]);
    }
    let plus = placed(&out, "+")[0].center();
    let newest = "2026-12-12 09:00 · DU";
    let at = |out: &egui::FullOutput, w: &str| {
        (out.shapes.iter())
            .position(|c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == w))
    };
    for time in ["first", "again"] {
        let out = click(&mut app, &ctx, plus);
        let take = placed(&out, OPEN_A_TAKE)[0].center();
        let out = hover(&mut app, &ctx, take);
        let alpha = placed(&out, "Alpha").last().unwrap().center();
        let mut shown = 0;
        let _ = frame(&mut app, &ctx, vec![egui::Event::PointerMoved(alpha)]);
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(60));
            let out = frame(&mut app, &ctx, vec![]);
            let Some(row) = at(&out, newest) else {
                continue;
            };
            shown += 1;
            for under in [OPEN_TAKE.0, OPEN_A_TAKE, "Unsorted Takes"] {
                assert!(row > at(&out, under).unwrap(), "{time}: under {under}");
            }
        }
        assert!(shown > 0, "{time}: {}", painted_text(&out));
        // "+" again closes it (Esc is the E-STOP alone, #3285).
        let _ = click(&mut app, &ctx, plus);
        let out = frame(&mut app, &ctx, vec![]);
        assert!(placed(&out, OPEN_A_TAKE).is_empty(), "{time}: closed");
    }
    let _ = std::fs::remove_dir_all(&b);
}

/// With every microphone held by a station, "+" says so in one line.
#[test]
fn plus_says_when_every_microphone_has_a_station() {
    let b = base("every");
    let mut app = stocked(&b);
    app.plus_picked(app.plus_pick("coreaudio:c"));
    app.tab_pressed(tabs::TabPress::Bench(0));
    let ctx = themed();
    let mut out = frame(&mut app, &ctx, vec![]);
    for _ in 0..2 {
        out = frame(&mut app, &ctx, vec![]);
    }
    let plus = placed(&out, "+")[0];
    let out = click(&mut app, &ctx, plus.center());
    assert_eq!(
        placed(&out, "Every microphone has a station").len(),
        1,
        "{}",
        painted_text(&out)
    );
    assert!(placed(&out, "C Mic").is_empty());
    let _ = std::fs::remove_dir_all(&b);
}

/// A take picked in Open a Take opens in a tab of its own; one a tab
/// records into shows that tab, and Show All in Watches shows the watch
/// in Watches.
#[test]
fn a_take_picked_opens_or_shows_its_tab() {
    let b = base("pick");
    let mut app = stocked(&b);
    let (alpha, newest) = match &app.library {
        Ok(Some(l)) => {
            let e = l.find("Alpha").unwrap();
            (e.watch.id.clone(), e.take_dir(&e.takes[0]))
        }
        _ => unreachable!(),
    };
    app.take_picked(TakePick::Take(newest.clone()));
    assert_eq!((app.bench_count(), app.shown_at), (3, 2));
    assert!(app.bench.take_only);
    assert_eq!(app.take_on_show(), Some(newest.clone()));

    // Station 2 recording into a take: picking it shows Station 2's tab.
    let recording = b.join("recording");
    app.with_bench(1, |a| {
        a.reset_session(48000, "test".into());
        a.bench.session.listen();
        a.bench.session.recorder =
            Some(Recorder::start(&b.join("live"), a.info("test", 48000, 16)).unwrap());
        let (capture, _tx) = super::tests::quiet_input(&b);
        a.bench.recording.capture = Some(capture);
        let m = a.bench.session.metadata_snapshot(a.save_metadata());
        a.bench.session.mark_saved(1.0, recording.clone(), m);
    });
    assert_eq!(app.take_recorded_on(&recording), Some(1));
    assert_eq!(app.take_recorded_on(&newest), None);
    app.take_picked(TakePick::Take(recording));
    assert_eq!((app.bench_count(), app.shown_at), (3, 1));

    // Station 2, on show, listens: only the page shows, and its watch,
    // its take and the Watches folder stay as they were (#3489).
    let bench = |app: &TimegrapherApp| {
        let (v, s) = (&app.watches_view, &app.bench.session);
        let filed = match &app.library {
            Ok(Some(l)) => l.watches.iter().map(|w| w.takes.len()).sum::<usize>(),
            _ => unreachable!(),
        };
        (
            (v.watch_open.clone(), v.unsorted_open, app.shown_at, filed),
            (s.saved_to().map(Path::to_path_buf), app.running()),
            app.save_metadata().watch,
        )
    };
    let was = bench(&app);
    app.take_picked(TakePick::Watch(alpha.clone()));
    assert_eq!(app.watches_view.view, View::Watches);
    let page = |app: &TimegrapherApp| app.watches_view.shown();
    assert_eq!(page(&app), watches_view::Picked::watch(alpha));
    app.take_picked(TakePick::Watch(String::new()));
    assert_eq!(page(&app), watches_view::Picked::UNSORTED);
    assert_eq!(bench(&app), was);
    drop(app);
    let _ = std::fs::remove_dir_all(&b);
}

/// Watches' Open opens the take in a tab of its own, beside the stations'
/// tabs, and Station 1's tab keeps what it had (#4685).
#[test]
fn open_in_watches_opens_a_take_tab() {
    let b = base("newtab");
    let mut app = stocked(&b);
    let take = match &app.library {
        Ok(Some(l)) => {
            let e = l.find("Alpha").unwrap();
            e.take_dir(&e.takes[3])
        }
        _ => unreachable!(),
    };
    app.watches_view.view = View::Watches;
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    assert_eq!((app.bench_count(), app.shown_at), (3, 2));
    assert!(app.bench.take_only);
    assert_eq!(app.watches_view.view, View::Bench);
    assert_eq!(app.take_on_show(), Some(take.clone()));
    assert!(app.bench_at(0).take_on_show().is_none());
    // Back in Watches its row is the one picked, opened or open already.
    assert_eq!(app.bench.keeping.take_picked, Some(take.clone()));
    app.bench.keeping.take_picked = None;
    app.take_action(Some(watches::TakeAction::Open(take.clone())));
    assert_eq!(app.bench.keeping.take_picked, Some(take));
    let _ = std::fs::remove_dir_all(&b);
}
