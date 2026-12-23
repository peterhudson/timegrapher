//! A take's session file keeps the stand's note on the stretch it was
//! on when its positions are saved again (#3053).

use super::*;
use crate::session::Session;

/// Positions saved over a take whose first entry a motorised stand
/// flagged: the note stays with every stretch that overlaps its sound,
/// whatever position is painted there (Felix 60), and is never copied to
/// the others with the rest of the first entry.
#[test]
fn a_stand_note_stays_on_its_stretch_when_positions_are_saved() {
    let dir = std::env::temp_dir().join(format!("otg-stand-note-paint-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    std::fs::write(&take, b"").unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\
         stand_note = \"DU moved\"\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n",
    )
    .unwrap();
    let painted: Entries = vec![
        (None, Some(20.0), "DU".into()),
        (Some(20.0), Some(40.0), "CU".into()),
        (Some(40.0), None, "DD".into()),
    ];
    save_marks_to_take(&take, &[], Some(&painted), &[]).unwrap();
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap();
    let kept: Vec<(String, Option<String>)> = (m.recordings.iter())
        .map(|e| (e.position.clone().unwrap(), e.stand_note.clone()))
        .collect();
    assert_eq!(
        kept,
        [
            ("DU".into(), Some("DU moved".into())),
            ("CU".into(), Some("DU moved".into())),
            ("DD".into(), None),
        ]
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// One flagged reading painted over in several stretches sits on each
/// of them, but every reader shows its note once (Vernon 310); a stretch
/// painted over two flagged readings keeps both notes, one to a line, and
/// each reads back on its own.
#[test]
fn a_painted_flagged_reading_shows_its_note_once() {
    let dir = std::env::temp_dir().join(format!("otg-stand-note-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    std::fs::write(&take, b"").unwrap();
    let saved = |manifest: &str, painted: Entries| -> Manifest {
        std::fs::write(dir.join(MANIFEST), manifest).unwrap();
        save_marks_to_take(&take, &[], Some(&painted), &[]).unwrap();
        toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap()
    };
    let m = saved(
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\
         stand_note = \"DU moved\"\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n",
        vec![
            (None, Some(10.0), "DU".into()),
            (Some(10.0), Some(20.0), "CU".into()),
            (Some(20.0), Some(40.0), "DU".into()),
            (Some(40.0), None, "DD".into()),
        ],
    );
    let on: Vec<Option<&str>> = (m.recordings.iter())
        .map(|e| e.stand_note.as_deref())
        .collect();
    assert_eq!(
        on,
        [Some("DU moved"), Some("DU moved"), Some("DU moved"), None]
    );
    assert_eq!(m.stand_notes(), ["DU moved"]);
    // Opened again, This Take has it once.
    let mut app = crate::app::tests::synthetic(5.0, 0.0);
    app.apply_manifest(&m, &m.recordings, None);
    assert_eq!(app.bench.take.stand_notes, ["DU moved"]);
    // One stretch over two flagged readings: both notes, each once.
    let m = saved(
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\
         stand_note = \"DU moved\"\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n\
         stand_note = \"DD moved\"\n",
        vec![(None, None, "CU".into())],
    );
    assert_eq!(
        m.recordings[0].stand_note.as_deref(),
        Some("DU moved\nDD moved")
    );
    assert_eq!(m.stand_notes(), ["DU moved", "DD moved"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A flagged reading's stretch that starts inside the take and runs to
/// its end notes only the stretches it overlaps: DU before it keeps none
/// (Vernon 310, M3).
#[test]
fn a_stand_note_starting_late_stays_off_the_stretch_before_it() {
    let dir = std::env::temp_dir().join(format!("otg-stand-note-late-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    std::fs::write(&take, b"").unwrap();
    std::fs::write(
        dir.join(MANIFEST),
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n\
         stand_note = \"DD moved\"\n",
    )
    .unwrap();
    let painted: Entries = vec![
        (None, Some(10.0), "DU".into()),
        (Some(10.0), None, "DD".into()),
    ];
    save_marks_to_take(&take, &[], Some(&painted), &[]).unwrap();
    let m: Manifest =
        toml::from_str(&std::fs::read_to_string(dir.join(MANIFEST)).unwrap()).unwrap();
    let on: Vec<Option<&str>> = (m.recordings.iter())
        .map(|e| e.stand_note.as_deref())
        .collect();
    assert_eq!(on, [None, Some("DD moved")]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Save `painted` over a take whose session file says `text`, and the
/// file it leaves.
fn saved_over(tag: &str, text: &str, painted: &[(Option<f64>, Option<f64>, &str)]) -> String {
    let dir = std::env::temp_dir().join(format!("otg-own-fields-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    std::fs::write(&take, b"").unwrap();
    std::fs::write(dir.join(MANIFEST), text).unwrap();
    let painted: Entries = (painted.iter())
        .map(|&(a, b, p)| (a, b, p.to_string()))
        .collect();
    save_marks_to_take(&take, &[], Some(&painted), &[]).unwrap();
    let out = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// Each stretch keeps what the entry it came from says, its wind, notes,
/// clock, reference and complication, and an entry not painted is written
/// as it was, comments and settling too (#3425): in both forms of the
/// file.
#[test]
fn each_stretch_keeps_what_its_own_entry_says() {
    let first = "wind_h = 0.0\nnotes = \"first\"\nclock = \"clock.tsv\"\ncomplication = \"off\"";
    let second =
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DD\" # by hand\nstart_s = 40.0\n\
                  settle_s = 5.0\nwind_h = 24.0\nnotes = \"second\"\nclock = \"clock.tsv\"\n\
                  complication = \"on\"\n";
    let reference = |r: &str| format!("\n[recording.reference]\nrate = {r}\n");
    let tables = format!(
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 40.0\nsettle_s = 0.0\n\
         {first}\n{}\n{second}{}",
        reference("1.0"),
        reference("2.0")
    );
    let painted = [
        (Some(0.0), Some(10.0), "DU"),
        (Some(10.0), Some(20.0), "CU"),
        (Some(20.0), Some(40.0), "DU"),
        (Some(45.0), None, "DD"),
    ];
    let own = |text: &str| -> Vec<_> {
        let m: Manifest = toml::from_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        (m.recordings.into_iter())
            .map(|e| {
                (
                    (e.position.unwrap(), e.start_s, e.end_s, e.settle_s),
                    (e.wind_h, e.notes.unwrap(), e.clock.unwrap()),
                    (
                        e.complication.unwrap(),
                        e.reference.unwrap().rate_s_per_day.unwrap(),
                    ),
                )
            })
            .collect()
    };
    let out = saved_over("tables", &tables, &painted);
    let one = |p: &str, a: f64, b: f64| {
        (
            (p.to_string(), Some(a), Some(b), Some(0.0)),
            (Some(0.0), "first".to_string(), "clock.tsv".to_string()),
            ("off".to_string(), 1.0),
        )
    };
    let want = vec![
        one("DU", 0.0, 10.0),
        one("CU", 10.0, 20.0),
        one("DU", 20.0, 40.0),
        (
            ("DD".to_string(), Some(40.0), None, Some(5.0)),
            (Some(24.0), "second".to_string(), "clock.tsv".to_string()),
            ("on".to_string(), 2.0),
        ),
    ];
    assert_eq!(own(&out), want);
    let as_it_was = format!("{second}{}", reference("2.0"));
    assert!(out.ends_with(&as_it_was), "{out}");
    // The same take in inline tables.
    let inline = |text: &str| {
        text.trim()
            .replace(" # by hand", "")
            .replace("\n\n[recording.reference]\nrate = ", "\nreference.rate = ")
            .replace("[[recording]]\n", "")
            .replace('\n', ", ")
    };
    let (a, b) = tables.split_once(second).unwrap();
    let second = format!("{{ {} }}", inline(&format!("{second}{b}")));
    let text = format!("recording = [{{ {} }}, {second}]\n", inline(a));
    let out = saved_over("inline", &text, &painted);
    assert_eq!(own(&out), want);
    assert!(out.contains(&second), "{out}");
}

/// Painted over where one entry ends and the next begins, the paint is
/// written as a stretch from each, so neither one's notes go; and over
/// the whole of an entry, that one's too. Entries that say the same are
/// one stretch, as before.
#[test]
fn paint_over_two_entries_keeps_what_both_say() {
    let text = |note: &str| {
        format!(
            "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 40.0\nsettle_s = 0.0\n\
             notes = \"first\"\n\n[[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\n\
             start_s = 40.0\nsettle_s = 0.0\nnotes = \"{note}\"\n"
        )
    };
    let own = |text: &str| -> Vec<_> {
        let m: Manifest = toml::from_str(text).unwrap();
        (m.recordings.into_iter())
            .map(|e| (e.position.unwrap(), e.start_s, e.end_s, e.notes.unwrap()))
            .collect()
    };
    let e = |p: &str, a, b, n: &str| (p.to_string(), a, b, n.to_string());
    let across = [
        (Some(0.0), Some(30.0), "DU"),
        (Some(30.0), Some(50.0), "CU"),
        (Some(50.0), None, "DD"),
    ];
    assert_eq!(
        own(&saved_over("across", &text("second"), &across)),
        [
            e("DU", Some(0.0), Some(30.0), "first"),
            e("CU", Some(30.0), Some(40.0), "first"),
            e("CU", Some(40.0), Some(50.0), "second"),
            e("DD", Some(50.0), None, "second"),
        ]
    );
    assert_eq!(
        own(&saved_over("whole", &text("second"), &[(None, None, "CU")])),
        [
            e("CU", None, Some(40.0), "first"),
            e("CU", Some(40.0), None, "second"),
        ]
    );
    assert_eq!(
        own(&saved_over("alike", &text("first"), &across)),
        [
            e("DU", Some(0.0), Some(30.0), "first"),
            e("CU", Some(30.0), Some(50.0), "first"),
            e("DD", Some(50.0), None, "first"),
        ]
    );
}

/// What a take shows: each stretch, and the settling.
type Shown = (Vec<(f64, f64, Position)>, Vec<(f64, f64)>);

/// Each entry saved: position, start, end, settling and wind.
type Saved = Vec<(String, f64, Option<f64>, f64, f64)>;

/// Change by `edit` the positions of the take of `end` seconds whose
/// session file lists `entries` (position, start, end, settling, wind), and
/// save it: what it showed before Save, what it shows opened again, and
/// each entry saved.
fn changed_and_opened(
    tag: &str,
    entries: &[(&str, f64, Option<f64>, f64, f64)],
    end: f64,
    edit: impl FnOnce(&mut Session, Position) -> Position,
) -> (Shown, Shown, Saved) {
    let dir = std::env::temp_dir().join(format!("otg-shown-saved-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let take = dir.join("take.wav");
    std::fs::write(&take, b"").unwrap();
    let text: String = (entries.iter())
        .map(|(p, a, b, settle, wind)| {
            let b = b.map_or(String::new(), |b| format!("end_s = {b:?}\n"));
            format!(
                "[[recording]]\nfile = \"take.wav\"\nposition = \"{p}\"\nstart_s = {a:?}\n{b}\
                 settle_s = {settle:?}\nwind_h = {wind:?}\n\n"
            )
        })
        .collect();
    std::fs::write(dir.join(MANIFEST), text).unwrap();
    let open = || {
        let (m, e) = read_manifest(&take).unwrap().unwrap();
        let (changes, settles) = manifest_positions(&m, &e, Some(end), None);
        let mut s = Session::default();
        let first = changes[0].1;
        let ends = super::take_io::ends_of(listed_in(&m, &e, Some(end), None), &m);
        let recorded = (super::take_io::recorded_of(&m), ends);
        let now = super::take_io::load_positions(&mut s, &changes, &settles, recorded, end, first);
        s.set_joins(joins(&m, &e, None));
        (s, now, e)
    };
    let shown = |s: &Session, now: Position| (s.position_spans(now), s.settles());
    let (mut s, now, _) = open();
    let now = edit(&mut s, now);
    let before = shown(&s, now);
    let recorded: Vec<RecordedPosition> = (s.recorded().iter())
        .flat_map(|r| entries_in(r, s.ends().0))
        .map(|(start_s, end_s, position)| RecordedPosition {
            position,
            start_s,
            end_s,
        })
        .collect();
    let painted = entries_of(&before.0, &before.1);
    save_marks_to_take(&take, &[], Some(&painted), &recorded).unwrap();
    let (s, now, e) = open();
    let _ = std::fs::remove_dir_all(&dir);
    let saved = (e.into_iter())
        .map(|e| {
            let start = e.start_s.unwrap_or(0.0);
            let position = e.position.unwrap();
            (
                position,
                start,
                e.end_s,
                e.settle_s.unwrap(),
                e.wind_h.unwrap(),
            )
        })
        .collect();
    (before, shown(&s, now), saved)
}

/// What shows after painting is what shows once saved and opened again,
/// the settling too, where entries that say different things meet (Walter
/// 297, Vernon 411 and Max 100 on #3526): the settling after a change
/// painted over goes, on show and in the file.
#[test]
fn what_is_painted_opens_again_as_it_showed() {
    use Position::{CrownUp, DialDown, DialUp};
    // The entries, the paint (from, to, position), and the settling left.
    type Case<'a> = (
        &'a [(&'a str, f64, Option<f64>, f64, f64)],
        &'a [(f64, f64, Position)],
        &'a [(f64, f64)],
    );
    let two = |a, b, settle| {
        [
            (a, 0.0, Some(20.0), settle, 0.0),
            (b, 20.0, None, 5.0, 24.0),
        ]
    };
    let cases: [Case; 10] = [
        // Across the join, then up to it, then from before it.
        (&two("DU", "CU", 0.0), &[(10.0, 30.0, DialDown)], &[]),
        (
            &two("DU", "DD", 5.0),
            &[(15.0, 30.0, DialDown)],
            &[(0.0, 5.0)],
        ),
        (
            &two("DU", "DD", 5.0),
            &[(15.0, 20.0, DialDown)],
            &[(0.0, 5.0)],
        ),
        (&two("DD", "DU", 0.0), &[(2.5, 21.5, DialUp)], &[]),
        // A stretch that starts just where the settling ended.
        (
            &two("DD", "DU", 0.0),
            &[(12.5, 27.5, DialUp), (22.0, 25.0, CrownUp)],
            &[],
        ),
        // Over a settling saved as a gap: the second sound starts at 20.
        (
            &[
                ("DU", 0.0, Some(20.0), 0.0, 0.0),
                ("DD", 25.0, None, 0.0, 24.0),
            ],
            &[(10.0, 22.0, CrownUp)],
            &[],
        ),
        // Listed out of the order of the sound.
        (
            &[
                ("DD", 20.0, None, 5.0, 24.0),
                ("DU", 0.0, Some(20.0), 0.0, 0.0),
            ],
            &[(5.0, 10.0, CrownUp)],
            &[(20.0, 25.0)],
        ),
        // The watch put again in the position it was in.
        (
            &[
                ("DU", 0.0, Some(20.0), 0.0, 0.0),
                ("DU", 20.0, None, 5.0, 0.0),
            ],
            &[(5.0, 10.0, CrownUp)],
            &[(20.0, 25.0)],
        ),
        // That change painted over: one stretch.
        (
            &[
                ("DU", 0.0, Some(20.0), 0.0, 0.0),
                ("DU", 20.0, None, 5.0, 0.0),
            ],
            &[(10.0, 30.0, CrownUp)],
            &[],
        ),
        // One stretch, its settling with it.
        (
            &[
                ("DU", 0.0, Some(20.0), 5.0, 0.0),
                ("DD", 20.0, None, 0.0, 0.0),
            ],
            &[(15.0, 40.0, DialUp)],
            &[(0.0, 5.0)],
        ),
    ];
    for (i, (entries, paint, settles)) in cases.into_iter().enumerate() {
        let (before, after, saved) =
            changed_and_opened(&format!("paint-{i}"), entries, 40.0, |s, now| {
                (paint.iter()).fold(now, |now, &(a, b, p)| s.paint(a, b, p, now, 40.0))
            });
        assert_eq!(before, after, "{i}: {saved:?}");
        assert_eq!(before.1, settles, "{i}");
        // One reading, but where entries say different things.
        let alike = entries.windows(2).all(|w| w[0].4 == w[1].4);
        let painted = before.0.iter().filter(|s| s.2 == paint[0].2).count();
        assert!(!alike || painted == 1, "{i}: {before:?}");
        // The sound's end is still in the last stretch.
        let last = saved.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(last.unwrap().2, None, "{i}: {saved:?}");
        // Each stretch says the wind of the entry it came from.
        for (p, start, _, _, wind) in &saved {
            let from = (entries.iter())
                .filter(|e| e.1.min(20.0) <= *start)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            assert_eq!(from.map(|e| e.4), Some(*wind), "{i}: {p} from {start}");
        }
    }
    // One not painted is written as it was, its settling with it.
    let (_, _, saved) = changed_and_opened("as-it-was", &two("DU", "DD", 0.0), 40.0, |s, now| {
        s.paint(5.0, 10.0, CrownUp, now, 40.0)
    });
    let second = ("DD".to_string(), 20.0, None, 5.0, 24.0);
    assert_eq!(saved.last(), Some(&second));
}

/// A change of position dragged over the end of an entry takes its
/// settling with it, a part in each entry's stretch, as it is saved; one
/// dragged up to where the watch settled again ends there.
#[test]
fn a_settling_dragged_over_a_join_opens_again_as_it_showed() {
    let entries = [
        ("DU", 0.0, Some(20.0), 0.0, 0.0),
        ("DD", 20.0, Some(40.0), 10.0, 24.0),
        ("DD", 40.0, None, 5.0, 24.0),
    ];
    for (to, settles) in [
        (15.0, [(15.0, 20.0), (20.0, 25.0), (40.0, 45.0)].as_slice()),
        (39.0, &[(39.0, 40.0), (40.0, 45.0)]),
    ] {
        let (before, after, saved) = changed_and_opened("move", &entries, 60.0, |s, now| {
            s.move_change(20.0, to, now, 60.0)
        });
        assert_eq!(before, after, "{to}: {saved:?}");
        assert_eq!(before.1, settles, "{to}");
    }
}

/// Entries listed out of the order of the sound, one dragged until it is
/// all settling: saved in the order of the sound, as what starts where it
/// ends would else come before it (Vernon 411 on #3526).
#[test]
fn entries_out_of_order_are_saved_in_the_order_of_the_sound() {
    let entries = [
        ("DU", 18.0, None, 0.0, 0.0),
        ("CU", 2.0, Some(18.0), 4.0, 24.0),
        ("CL", 0.0, Some(2.0), 0.0, 48.0),
    ];
    let (before, after, saved) = changed_and_opened("out-of-order", &entries, 40.0, |s, now| {
        s.move_change(2.0, 25.5, now, 40.0)
    });
    assert_eq!(before, after, "{saved:?}");
    let codes: Vec<&str> = saved.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(codes, ["CL", "CL", "CU", "DU"]);
}

/// An entry that names no position still keeps its own words, painted
/// over with the one before it.
#[test]
fn paint_over_an_entry_with_no_position_keeps_what_it_says() {
    let text = "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 40.0\n\
                notes = \"first\"\n\n[[recording]]\nfile = \"take.wav\"\nstart_s = 40.0\n\
                notes = \"second\"\n";
    let painted = [(None, Some(30.0), "DU"), (Some(30.0), None, "CU")];
    let m: Manifest = toml::from_str(&saved_over("no-position", text, &painted)).unwrap();
    let own: Vec<_> = (m.recordings.iter())
        .map(|e| (e.position.as_deref(), e.start_s, e.notes.as_deref()))
        .collect();
    assert_eq!(
        own,
        [
            (Some("DU"), None, Some("first")),
            (Some("CU"), Some(30.0), Some("first")),
            (Some("CU"), Some(40.0), Some("second")),
        ]
    );
}

/// A new session has none of the last take's joins: painted across one,
/// the paint is one stretch.
#[test]
fn a_new_session_forgets_where_the_last_takes_entries_met() {
    let paint = |s: &mut Session| {
        s.paint(30.0, 50.0, Position::CrownUp, Position::DialUp, 80.0);
        s.stretches()
            .iter()
            .filter(|c| c.1 == Position::CrownUp)
            .count()
    };
    let mut s = Session::default();
    s.set_joins(vec![40.0]);
    assert_eq!(paint(&mut s), 2);
    s.clear();
    assert_eq!(paint(&mut s), 1);
}

/// A take whose last entry ends before the sound does, painted on past
/// that end: read to where the paint ends, before Save and after, in the
/// last entry's words; the entry itself, not painted, stays as it was.
#[test]
fn paint_past_where_a_take_stops_being_read_opens_again_as_it_showed() {
    let entries = [
        ("DU", 0.0, Some(20.0), 0.0, 0.0),
        ("DD", 20.0, Some(34.0), 5.0, 24.0),
    ];
    let cu = Position::CrownUp;
    let (before, after, saved) = changed_and_opened("past-end", &entries, 60.0, |s, now| {
        s.paint(30.0, 38.0, cu, now, 60.0)
    });
    assert_eq!(before, after, "{saved:?}");
    assert_eq!(before.0.last(), Some(&(30.0, 38.0, cu)));
    let last = ("CU".to_string(), 30.0, Some(38.0), 0.0, 24.0);
    assert_eq!(saved.last(), Some(&last));
    let (_, _, saved) = changed_and_opened("short-of-end", &entries, 60.0, |s, now| {
        s.paint(5.0, 10.0, cu, now, 60.0)
    });
    let second = ("DD".to_string(), 20.0, Some(34.0), 5.0, 24.0);
    assert_eq!(saved.last(), Some(&second));
}
