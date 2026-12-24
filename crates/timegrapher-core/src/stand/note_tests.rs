use super::*;
use serde_json::json;

/// Every fault written and read back is the same fault, in the same
/// words.
#[test]
fn each_fault_reads_back_as_it_was_kept() {
    let kept = |fault| StandNote {
        position: Some("DD".into()),
        start_s: Some(80.0),
        end_s: Some(140.5),
        fault,
    };
    let notes = [
        Fault::Moved {
            deg: 2.46,
            allowed_deg: 1.0,
        },
        Fault::OffPosition {
            deg: 3.0,
            allowed_deg: 2.0,
        },
        Fault::LeftLimits,
        Fault::NotReadBack {
            why: "no reply".into(),
        },
        Fault::Words {
            words: "DD moved".into(),
        },
    ]
    .map(kept);
    let text = json!({ "stand_notes": notes }).to_string();
    let back = in_record(&serde_json::from_str(&text).unwrap());
    assert_eq!(back, notes);
    assert_eq!(
        words(&back, |p| p.label_in(Default::default())),
        [
            "Dial Down (DD): the stand moved 2.5° while this position was measured, more than \
             the 1° a reading allows.",
            "Dial Down (DD): the stand was 3.0° from this position as it was measured, more \
             than the 2° a reading allows.",
            "Dial Down (DD): the stand left its limits while this position was measured.",
            "Dial Down (DD): the stand couldn't be read back after this position was measured \
             (no reply), so it may have moved.",
            "DD moved",
        ]
    );
}

/// A note this build can't read, from a newer version or damaged, still
/// flags its reading, and the notes beside it are read.
#[test]
fn a_note_not_understood_still_flags_its_reading() {
    let about = json!({ "stand_notes": [
        { "position": "DU", "start_s": 1.0, "end_s": 2.0, "fault": "hummed", "db": 3 },
        { "position": "DD", "fault": "moved" },
        { "position": "CU", "fault": "left_limits" },
    ]});
    let notes = in_record(&about);
    let faults: Vec<&Fault> = notes.iter().map(|n| &n.fault).collect();
    assert_eq!(
        faults,
        [&Fault::Unknown, &Fault::Unknown, &Fault::LeftLimits]
    );
    assert_eq!(
        words(&notes[..2], |p| p.common().into()),
        [
            "DU: the stand flagged this reading.",
            "DD: the stand flagged this reading."
        ]
    );
    assert!(in_record(&json!({})).is_empty());
}

/// The finished words older takes keep on their entries: each line a note
/// on its entry's stretch, and one on two entries said once.
#[test]
fn finished_words_on_the_entries_are_read_as_notes() {
    let m: crate::session::Manifest = toml::from_str(
        "[[recording]]\nfile = \".\"\nposition = \"DU\"\nend_s = 20.0\n\
         stand_note = \"DU moved\\nDD moved\"\n\n\
         [[recording]]\nfile = \".\"\nposition = \"CU\"\nstart_s = 20.0\n\
         stand_note = \"DU moved\"\n",
    )
    .unwrap();
    let notes = in_entries(&m.recordings);
    assert_eq!(notes.len(), 3);
    assert_eq!(notes[2].at(), Some(Position::H3));
    assert_eq!((notes[1].start_s, notes[1].end_s), (None, Some(20.0)));
    assert_eq!(words(&notes, |_| String::new()), ["DU moved", "DD moved"]);
}

/// Stretches that only meet share no sound; one left open runs past it.
#[test]
fn a_note_overlaps_only_stretches_sharing_its_sound() {
    let n = StandNote {
        start_s: Some(10.0),
        end_s: Some(20.0),
        ..StandNote::from("moved")
    };
    assert!(n.overlaps(Some(19.0), None) && n.overlaps(None, None));
    assert!(!n.overlaps(Some(20.0), None) && !n.overlaps(None, Some(10.0)));
}
