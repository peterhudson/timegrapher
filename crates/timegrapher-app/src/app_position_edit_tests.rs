//! Regression checks for editing the last measured position on reopened takes.

use super::*;
use crate::app::tests::{painted_text, themed};
use std::fs;

fn write_take(dir: &Path, entries: &str) -> TimegrapherApp {
    let text = format!("bph = 28800\nlift = 52.0\nsettle_s = 0.0\n{entries}");
    fs::write(dir.join(MANIFEST), text).unwrap();
    let mut app = reopened(dir);
    app.bench.take.brush = Some(Position::CrownDown);
    app
}

fn bounded(dir: &Path, end: f64) -> TimegrapherApp {
    write_take(
        dir,
        &format!("[[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 5.01\nend_s = {end}\n"),
    )
}

fn saved(app: &mut TimegrapherApp, dir: &Path) -> Manifest {
    assert!(app.marks_unsaved());
    app.save_marks();
    assert!(!app.marks_unsaved(), "{:?}", app.message);
    toml::from_str(&fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap()
}

fn tables(app: &TimegrapherApp, dir: &Path, m: &Manifest) -> guided::FreeTable {
    let table = app.free_table(&egui::Context::default()).unwrap();
    let other = compare_take::table_of_take(dir, m, app.entry_settings(m)).unwrap();
    assert_eq!(table.six, other.six);
    table
}

/// Send real horizontal drags through the Paper Strip. The rectangle and
/// moving line give the edge before release, independently of its caption.
fn drag(app: &mut TimegrapherApp, from: f64, to: f64, on_track: bool) -> (f64, String) {
    app.bench.panes_view.strip.horizontal = true;
    app.bench.panes_view.overlays = [false; 3];
    app.bench.panes_view.strip.still = false;
    app.fit_strip();
    let ctx = themed();
    let frame = |app: &mut TimegrapherApp, events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(1000.0, 400.0),
            )),
            events,
            ..Default::default()
        };
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.strip_pane(ui));
        })
    };
    frame(app, vec![]);
    let lane = frame(app, vec![])
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.rect == c.clip_rect && r.rect.width() > 500.0 && r.rect.height() < 30.0 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("position track");
    let (end, span) = (app.strip_end_s(), app.bench.panes_view.strip.span_s);
    let pos = |t| {
        egui::pos2(
            lane.right() - ((end - t) / span) as f32 * lane.width(),
            if on_track { lane.center().y } else { 200.0 },
        )
    };
    let (a, b) = (pos(from), pos(to));
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let moved = egui::Event::PointerMoved;
    frame(app, vec![moved(a)]);
    frame(app, vec![button(a, true)]);
    frame(app, vec![moved(a.lerp(b, 0.5))]);
    let out = frame(app, vec![moved(b)]);
    frame(app, vec![button(b, false)]);
    let x = out
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if !on_track
                    && (r.rect.left() - a.x.min(b.x)).abs() < 0.1
                    && r.rect.height() > 100.0 =>
            {
                Some(r.rect.right())
            }
            egui::Shape::LineSegment { points, .. }
                if on_track && c.clip_rect == lane && points[0].x == points[1].x =>
            {
                Some(points[0].x)
            }
            _ => None,
        })
        .min_by(|x, y| {
            (x - a.x.max(b.x))
                .abs()
                .total_cmp(&(y - a.x.max(b.x)).abs())
        })
        .expect("preview edge");
    (
        end - f64::from((lane.right() - x) / lane.width()) * span,
        painted_text(&out),
    )
}

#[test]
fn crossing_the_stop_keeps_a_short_visit_out_of_both_tables_and_export() {
    let dir = one_position_take("contact", 40.0);
    let du = Position::DialUp.core();
    let cd = Position::CrownDown.core();
    for (a, b) in [(15.0, 25.34), (25.34, 15.0)] {
        let mut app = bounded(&dir, 25.325);
        let (edge, caption) = drag(&mut app, a, b, false);
        assert!((edge - 25.325).abs() < 0.0001, "{edge}");
        assert!(caption.contains("CD 0:15 to 0:25"), "{caption}");
        let m = saved(&mut app, &dir);
        assert_eq!(m.recordings.len(), 2, "{:?}", m.recordings);
        assert_eq!(m.recordings[1].end_s, Some(25.325));
        assert_eq!(m.recorded.len(), 1);
        assert_eq!(
            (m.recorded[0].start_s, m.recorded[0].end_s),
            (Some(5.01), Some(25.325))
        );
        let mut app = reopened(&dir);
        assert_eq!(
            app.heard_as_read().0,
            [(du, 5.01, 15.0), (cd, 15.0, 25.325)]
        );
        let table = tables(&app, &dir, &m);
        assert_eq!(table.six.0.len(), 1);
        let row = &table.six.0[0];
        assert_eq!(row.position, cd);
        assert!((row.duration_s - 10.325).abs() < 1e-9);
        let csv = app.positions_csv_file(&egui::Context::default()).unwrap();
        assert!(
            !csv.contains("Dial Up (DU)") && csv.contains("Crown Down (CD"),
            "{csv}"
        );
        app.remove_painting(20.0);
        let restored = saved(&mut app, &dir);
        assert!(restored.recorded.is_empty());
        assert_eq!(reopened(&dir).heard_as_read().0, [(du, 5.01, 25.325)]);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_change_line_and_the_saved_change_agree_at_the_stop() {
    let dir = one_position_take("move-contact", 40.0);
    let mut app = write_take(
        &dir,
        "[[recording]]\nfile = '.'\nposition = 'DU'\nend_s = 15.0\n\
        [[recording]]\nfile = '.'\nposition = 'DD'\nstart_s = 15.0\nend_s = 25.325\n",
    );
    app.bench.take.brush = None;
    let (edge, _) = drag(&mut app, 15.0, 25.34, true);
    assert!((edge - 25.325).abs() < 0.0001, "{edge}");
    let m = saved(&mut app, &dir);
    assert_eq!(m.recordings[0].end_s, Some(25.325));
    assert_eq!(m.recordings[1].start_s, Some(25.325));
    assert_eq!(m.recordings[1].end_s, Some(25.325));
    assert_eq!(
        reopened(&dir).heard_as_read().0,
        [(Position::DialUp.core(), 0.0, 25.325)]
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_snapped_preview_has_the_saved_extent_and_caption() {
    let dir = one_position_take("preview-snap", 40.0);
    for (limit, raw, expected, caption) in [
        (25.5, 25.49, 25.5, "CD 0:15 to 0:26"),
        (25.5, 25.51, 25.5, "CD 0:15 to 0:26"),
        (25.375, 25.36, 25.375, "CD 0:15 to 0:25"),
        (25.325, 25.32, 25.3, "CD 0:15 to 0:25"),
    ] {
        let mut app = bounded(&dir, limit);
        let (edge, words) = drag(&mut app, 15.0, raw, false);
        assert!((edge - expected).abs() < 0.0001, "{raw}: {edge}");
        assert!(words.contains(caption), "{words}");
        assert_eq!(saved(&mut app, &dir).recordings[1].end_s, Some(expected));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn exact_contact_is_not_rounded_short_and_tail_paint_is_ignored() {
    let dir = one_position_take("touch-end", 40.0);
    let mut app = bounded(&dir, 25.325);
    app.paint_position(25.325, 35.0);
    assert!(!app.marks_unsaved());
    app.paint_position(25.325, 15.0);
    assert_eq!(saved(&mut app, &dir).recordings[1].end_s, Some(25.325));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_open_end_keeps_its_settled_start_under_paint_and_after_removal() {
    let dir = one_position_take("open-start", 40.0);
    for (settle, start) in [(0.0, 2.0), (2.5, 4.5)] {
        let mut app = write_take(
            &dir,
            &format!(
                "[[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 2.0\nsettle_s = {settle}\n"
            ),
        );
        app.paint_position(15.0, 20.0);
        let m = saved(&mut app, &dir);
        assert_eq!(m.recordings[0].start_s, Some(start));
        assert_eq!(m.recordings.last().unwrap().end_s, None);
        assert_eq!(
            (m.recorded[0].start_s, m.recorded[0].end_s),
            (Some(start), None)
        );
        let mut app = reopened(&dir);
        app.remove_painting(17.5);
        let m = saved(&mut app, &dir);
        assert_eq!(m.recordings.len(), 1);
        let e = &m.recordings[0];
        assert_eq!(
            (e.start_s, e.end_s, e.settle_s),
            (Some(start), None, Some(0.0))
        );
        let app = reopened(&dir);
        assert_eq!(
            app.heard_as_read().0,
            [(Position::DialUp.core(), start, 40.0)]
        );
        assert_eq!(tables(&app, &dir, &m).six.0[0].duration_s, 40.0 - start);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn editing_a_later_visit_keeps_the_gap_between_two_visits() {
    let dir = one_position_take("two-visits", 40.0);
    let du = Position::DialUp.core();
    let cd = Position::CrownDown.core();
    let mut app = write_take(
        &dir,
        "[[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 2.0\nend_s = 12.0\n\
        [[recording]]\nfile = '.'\nposition = 'DU'\nstart_s = 17.0\nend_s = 35.325\n",
    );
    app.paint_position(22.0, 24.0);
    let m = saved(&mut app, &dir);
    assert_eq!(m.recorded.len(), 2);
    assert_eq!(
        (m.recorded[0].end_s, m.recorded[1].start_s),
        (Some(12.0), Some(17.0))
    );
    for (painted, seconds) in [(true, 26.325), (false, 28.325)] {
        let m: Manifest = toml::from_str(&fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap();
        assert_eq!(
            (m.recordings[0].end_s, m.recordings[1].start_s),
            (Some(12.0), Some(17.0))
        );
        let mut app = reopened(&dir);
        let expected = if painted {
            vec![
                (du, 2.0, 12.0),
                (du, 17.0, 22.0),
                (cd, 22.0, 24.0),
                (du, 24.0, 35.325),
            ]
        } else {
            vec![(du, 2.0, 12.0), (du, 17.0, 35.325)]
        };
        assert_eq!(app.heard_as_read().0, expected);
        let row = &tables(&app, &dir, &m).six.0[0];
        assert_eq!(row.position, du);
        assert!((row.duration_s - seconds).abs() < 1e-9);
        if painted {
            app.remove_painting(23.0);
            assert!(saved(&mut app, &dir).recorded.is_empty());
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_second_files_limit_is_in_take_time() {
    let dir = one_position_take("file-offset", 20.0);
    fs::copy(dir.join("audio-001.wav"), dir.join("audio-002.wav")).unwrap();
    for (code, expected) in [("DD", 12.325), ("DU", 32.325)] {
        let app = write_take(
            &dir,
            &format!(
                "[[recording]]\nfile = 'audio-001.wav'\nposition = 'DU'\n\
             [[recording]]\nfile = 'audio-002.wav'\nposition = '{code}'\nmeasure_s = 12.325\n"
            ),
        );
        let m: Manifest = toml::from_str(&fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap();
        let t = tables(&app, &dir, &m);
        let row = t.six.0.last().unwrap();
        assert_eq!(row.measurement.end_s, 32.325);
        assert!((row.duration_s - expected).abs() < 1e-9);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn new_session_clears_the_previous_limit_on_the_same_bench() {
    let dir = one_position_take("reset-bound", 40.0);
    let mut app = bounded(&dir, 32.325);
    assert_eq!(app.bench.session.position_end.through(40.0), 32.325);
    app.new_session();
    assert_eq!(app.bench.session.position_end.through(40.0), 40.0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_duration_override_reaches_the_exact_listed_end() {
    let dir = one_position_take("exact-duration", 40.0);
    let mut app = write_take(
        &dir,
        "measure_s = 1.0\n[[recording]]\nfile = '.'\nposition = 'DU'\n\
        start_s = 0.0\nend_s = 12.1\nmeasure_s = 12.1\n",
    );
    app.paint_position(2.2, 15.0);
    let m = saved(&mut app, &dir);
    let last = m.recordings.last().unwrap();
    assert_eq!(
        (last.start_s, last.end_s, last.measure_s),
        (Some(2.2), Some(12.1), Some(9.9))
    );
    let (_, entries) = timegrapher_core::take_context::entry_layout(&dir, &m, None).unwrap();
    assert_eq!(entries.last().unwrap().window.as_ref().unwrap().to_s, 12.1);
    assert_eq!(reopened(&dir).heard_as_read().0.last().unwrap().2, 12.1);
    fs::remove_dir_all(dir).unwrap();
}
