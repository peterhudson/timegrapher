//! A take's session file keeps what each stretch said, a stand's note
//! too (#3053), when its positions are saved again.

use super::*;
use crate::session::Session;

/// Positions saved over a take whose entry keeps a stand's note as
/// finished words, as takes did before #3191: a stretch painted across
/// its end is kept as two, so the note stays on its own sound, whatever
/// position is painted there (Felix 60), and goes on no other.
#[test]
fn a_stand_note_stays_on_its_stretch_when_positions_are_saved() {
    let text = saved_over(
        "stand-note",
        "[[recording]]\nfile = \"take.wav\"\nposition = \"DU\"\nend_s = 30.0\n\
         stand_note = \"DU moved\"\n\n\
         [[recording]]\nfile = \"take.wav\"\nposition = \"DD\"\nstart_s = 30.0\n",
        &[
            (None, Some(20.0), "DU"),
            (Some(20.0), Some(40.0), "CU"),
            (Some(40.0), None, "DD"),
        ],
    );
    let m: Manifest = toml::from_str(&text).unwrap();
    let kept: Vec<_> = (m.recordings.iter())
        .map(|e| (e.position.as_deref(), e.start_s, e.stand_note.as_deref()))
        .collect();
    assert_eq!(
        kept,
        [
            (Some("DU"), None, Some("DU moved")),
            (Some("CU"), Some(20.0), Some("DU moved")),
            (Some("CU"), Some(30.0), None),
            (Some("DD"), Some(40.0), None),
        ]
    );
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
            file: None,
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

/// Dragged over the end of an entry and back, a change and its settling are
/// as they were, though the entry's end parted the settling (#4378).
#[test]
fn a_change_dragged_over_a_join_and_back_is_as_it_was() {
    let entries = [
        ("DU", 0.0, Some(20.0), 0.0, 0.0),
        ("DD", 20.0, None, 10.0, 24.0),
    ];
    for to in [15.0, 5.0] {
        let (before, after, _) = changed_and_opened("over-and-back", &entries, 60.0, |s, now| {
            let as_it_was = (s.stretches(), s.settles());
            let now = s.move_change(20.0, to, now, 60.0);
            assert_ne!((s.stretches(), s.settles()), as_it_was);
            let now = s.move_change(to, 20.0, now, 60.0);
            assert_eq!((s.stretches(), s.settles()), as_it_was, "{to}");
            now
        });
        assert_eq!(before, after, "{to}");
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

/// Masks on a take of several files, listed as the WAVs they were before
/// they were kept as FLAC, open again as they were saved, each file's over
/// its own sound, from the folder and from one file named (#4504).
#[test]
fn masks_on_wavs_kept_as_flac_are_saved_and_opened() {
    let dir = std::env::temp_dir().join(format!("otg-kept-marks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["du", "dd"] {
        let wav = dir.join(name).with_extension("wav");
        let sound = timegrapher_core::audio::Audio {
            samples: vec![0.0; 80_000],
            sample_rate: 8_000,
        };
        timegrapher_core::audio::write_wav(&wav, &sound).unwrap();
        timegrapher_core::flac::encode_wav(&wav, &wav.with_extension("flac")).unwrap();
        std::fs::remove_file(&wav).unwrap();
    }
    let text = "[[recording]]\nfile = \"du.wav\"\nposition = \"DU\"\n\n\
                [[recording]]\nfile = \"dd.wav\"\nposition = \"DD\"\n";
    std::fs::write(dir.join(MANIFEST), text).unwrap();
    let masked = |path: &Path| marks_in(path).map(|m| m.masks);

    save_marks_to_take(&dir, &[[2.0, 3.0], [14.0, 15.0]], None, &[]).unwrap();
    assert_eq!(masked(&dir), Some(vec![(2.0, 3.0), (14.0, 15.0)]));
    let dd = dir.join("dd.flac");
    assert_eq!(masked(&dd), Some(vec![(4.0, 5.0)]), "in its own seconds");

    save_marks_to_take(&dd, &[[6.0, 7.0]], None, &[]).unwrap();
    assert_eq!(masked(&dir), Some(vec![(2.0, 3.0), (16.0, 17.0)]));
    let now = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    assert!(now.contains("file = \"du.wav\"") && now.contains("file = \"dd.wav\""));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A take of 10 s files, `listed` as WAVs in its session file, each in a
/// position of its own, the folder holding `there`.
fn folder_of(tag: &str, listed: &[(&str, &str)], there: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("otg-own-file-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in there {
        let (wav, flac) = (dir.join(name).with_extension("wav"), dir.join(name));
        let sound = timegrapher_core::audio::Audio {
            samples: vec![0.0; 80_000],
            sample_rate: 8_000,
        };
        let had = wav.is_file();
        timegrapher_core::audio::write_wav(&wav, &sound).unwrap();
        if flac != wav {
            timegrapher_core::flac::encode_wav(&wav, &flac).unwrap();
            if !had {
                std::fs::remove_file(&wav).unwrap();
            }
        }
    }
    let text: Vec<String> = (listed.iter())
        .map(|(f, p)| format!("[[recording]]\nfile = \"{f}\"\nposition = \"{p}\"\n"))
        .collect();
    std::fs::write(dir.join(MANIFEST), text.join("\n")).unwrap();
    dir
}

/// Each entry's own masks in the session file in `dir`.
fn own_masks(dir: &Path) -> Vec<Vec<[f64; 2]>> {
    let text = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
    let m: Manifest = toml::from_str(&text).unwrap();
    m.recordings.into_iter().map(|e| e.masked).collect()
}

/// A folder read from a FLAC beside the WAV its session file lists: marks
/// over that FLAC, which may be another recording, are refused with nothing
/// written, never put on the file after it; marks over that one are its
/// own, in its own seconds, a WAV or a FLAC (#4575).
#[test]
fn marks_over_a_flac_beside_its_listed_wav_go_on_no_other_file() {
    let listed = [("du.wav", "DU"), ("dd.wav", "DD")];
    for dd in ["dd.wav", "dd.flac"] {
        let dir = folder_of(dd, &listed, &["du.wav", "du.flac", dd]);
        let was = std::fs::read_to_string(dir.join(MANIFEST)).unwrap();
        let painted = [(None, Some(10.0), "CU"), (Some(10.0), None, "DD")]
            .map(|(a, b, p)| (a, b, p.to_string()));
        for (masks, painted) in [
            (vec![[2.0, 3.0], [14.0, 15.0]], None),
            (vec![[9.0, 11.0]], None),
            (vec![], Some(painted.to_vec())),
        ] {
            let why = save_marks_to_take(&dir, &masks, painted.as_ref(), &[]).unwrap_err();
            assert!(why.contains("doesn't list du.flac"), "{why}");
            assert!(why.contains("It lists du.wav, which is there too"), "{why}");
            assert_eq!(std::fs::read_to_string(dir.join(MANIFEST)).unwrap(), was);
        }
        save_marks_to_take(&dir, &[[14.0, 15.0]], None, &[]).unwrap();
        assert_eq!(own_masks(&dir), [vec![], vec![[4.0, 5.0]]], "{dd}");
        // Opened, it is over the same sound, as its file is.
        assert_eq!(marks_in(&dir).unwrap().masks, [(14.0, 15.0)]);
        let (m, e) = read_manifest(&dir).unwrap().unwrap();
        let layout = folder_layout(&dir, &m, &e).unwrap();
        assert_eq!(layout.1[0].offset_s, 10.0);
        // The FLAC gone, the listed WAV is read, and each file has its own.
        std::fs::remove_file(dir.join("du.flac")).unwrap();
        save_marks_to_take(&dir, &[[2.0, 3.0], [14.0, 15.0]], None, &[]).unwrap();
        assert_eq!(own_masks(&dir), [[[2.0, 3.0]], [[4.0, 5.0]]], "{dd}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A file in the folder that its session file doesn't list keeps no marks:
/// a mask over it is refused, not lost or put on another file, while masks
/// over the listed ones are saved, one ending where the next file begins
/// too (#4575).
#[test]
fn marks_over_a_file_not_listed_are_refused() {
    for listed in [&[("a.wav", "DU")][..], &[("a.wav", "DU"), ("b.wav", "DD")]] {
        let dir = folder_of("unlisted", listed, &["a.wav", "b.wav", "c.wav"]);
        let end = 10.0 * listed.len() as f64;
        let save = |masks: &[[f64; 2]]| save_marks_to_take(&dir, masks, None, &[]);
        let why = save(&[[1.0, 2.0], [end + 4.0, end + 5.0]]).unwrap_err();
        let first = ["b.wav", "c.wav"][listed.len() - 1];
        assert!(why.contains(&format!("doesn't list {first}")), "{why}");
        assert!(!why.contains("It lists"), "{why}");
        assert!(own_masks(&dir).iter().all(Vec::is_empty));
        save(&[[1.0, 2.0], [end - 1.0, end]]).unwrap();
        assert_eq!(own_masks(&dir)[0][0], [1.0, 2.0]);
        assert_eq!(own_masks(&dir).last().unwrap().last(), Some(&[9.0, 10.0]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A mask an entry already has past its file's end, over a file not listed,
/// as earlier versions saved it, blocks no save and is kept as it was, until
/// it is brought back (#4575).
#[test]
fn a_mask_already_past_its_files_end_is_kept_as_it_was() {
    let listed = [("a.wav", "DU"), ("b.wav", "DD")];
    for (n, there) in [
        (1, &["a.wav", "c.wav"][..]),
        (2, &["a.wav", "b.wav", "c.wav"]),
    ] {
        let dir = folder_of("past", &listed[..n], there);
        // On the last file listed: in it, over its end, and past it.
        let old = "masked = [[2.0, 3.5], [9.5, 11.7], [14.1, 15.2]]\n";
        let file = dir.join(MANIFEST);
        let was = std::fs::read_to_string(&file).unwrap() + old;
        std::fs::write(&file, &was).unwrap();
        let save = |masks: &[(f64, f64)]| {
            let masks: Vec<[f64; 2]> = masks.iter().map(|m| [m.0, m.1]).collect();
            save_marks_to_take(&dir, &masks, None, &[]).unwrap();
            own_masks(&dir).pop().unwrap()
        };
        let mut shown = marks_in(&dir).unwrap().masks;
        let kept = save(&shown);
        assert_eq!(kept, [[2.0, 3.5], [9.5, 11.7], [14.1, 15.2]]);
        assert_eq!(marks_in(&dir).unwrap().masks, shown);
        // Another added, and that one's last part brought back.
        let from = 10.0 * (n - 1) as f64;
        shown.pop();
        shown.insert(1, (from + 5.0, from + 6.0));
        assert_eq!(save(&shown), [[2.0, 3.5], [5.0, 6.0], [9.5, 11.7]]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A folder listed whole and by its files: the entry for the whole has every
/// mask in the strip's seconds, and a file's own only those over it, in its
/// own seconds, wherever it comes on the strip; opened, they are where they
/// were (#4587).
#[test]
fn masks_in_a_folder_listed_whole_and_by_file_go_to_each_entrys_own_sound() {
    let (whole, a, b) = ((".", "DU"), ("a.wav", "DU"), ("b.wav", "DD"));
    let masks = [[2.0, 3.0], [14.0, 15.0]];
    let (first, second) = (vec![[2.0, 3.0]], vec![[4.0, 5.0]]);
    for (listed, want) in [
        (&[whole, a, b][..], vec![&first, &second]),
        (&[a, b, whole], vec![&first, &second]),
        // The one listed is the first on the strip, the other after it.
        (&[whole, b], vec![&first]),
    ] {
        let dir = folder_of("whole", listed, &["a.wav", "b.wav"]);
        save_marks_to_take(&dir, &masks, None, &[]).unwrap();
        let (m, entries) = read_manifest(&dir).unwrap().unwrap();
        let (own, over): (Vec<_>, Vec<_>) = entries.iter().partition(|e| e.file != ".");
        assert_eq!(over[0].masked, masks, "{listed:?}");
        let own: Vec<_> = own.iter().map(|e| &e.masked).collect();
        assert_eq!(own, want, "{listed:?}");
        let shown = marks_in(&dir).unwrap().masks;
        assert_eq!(shown, [(2.0, 3.0), (14.0, 15.0)], "{listed:?}");
        // As core lays the take.
        assert_eq!(timegrapher_core::take_context::masks_of(&dir, &m), shown);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// What a session file says of a WAV whose FLAC is read is said not to be
/// used, naming each such WAV once, and of no other (#4588).
#[test]
fn a_listed_wav_left_out_for_its_flac_is_named() {
    let said = |listed: &[(&str, &str)], there: &[&str]| {
        let dir = folder_of("left-out", listed, there);
        let said = not_used(&dir, &recordings_in(&dir).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
        said
    };
    let (du, dd) = (("du.wav", "DU"), ("dd.wav", "DD"));
    let both = ["du.wav", "du.flac", "dd.wav", "dd.flac"];
    let one = said(&[du, dd], &both[..3]).unwrap();
    assert!(one.contains("has for du.wav aren't used"), "{one}");
    // Nothing the folder is read by listed, and one listed twice.
    assert_eq!(said(&[du], &both[..2]).as_ref(), Some(&one));
    let two = said(&[du, dd, du], &both).unwrap();
    assert!(two.contains("has for dd.wav, du.wav aren't used"), "{two}");
    // Its WAV read, its FLAC listed, the WAV gone, or the whole listed.
    assert_eq!(said(&[du, dd], &["du.wav", "dd.wav"]), None);
    assert_eq!(said(&[("du.flac", "DU"), dd], &both[..3]), None);
    assert_eq!(said(&[du, dd], &["du.flac", "dd.wav"]), None);
    assert_eq!(said(&[(".", "DU")], &both), None);
}
