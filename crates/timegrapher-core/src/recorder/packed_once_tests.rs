//! An hour closed while its take records into its copy is encoded once
//! (#3575), and is whole in the copy at every moment.

use super::released_tests::{clean_up, fixture, hold_flac, sound_in, stream, tidy_all};
use super::tests::append_second;
use super::*;

/// What `dir`'s `session.json` lists, each file read: its samples.
fn listed(dir: &Path) -> Vec<(String, usize)> {
    let text = fs::read_to_string(dir.join(take::RECORD)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let names = v["segments"].as_array().unwrap().iter();
    let names = names.map(|n| n.as_str().unwrap().to_string());
    names
        .map(|n| {
            let sound = crate::audio::load(&dir.join(&n)).unwrap();
            (n, sound.samples.len())
        })
        .collect()
}

fn hours(v: &[(&str, usize)]) -> Vec<(String, usize)> {
    v.iter().map(|(n, s)| (n.to_string(), s * 8000)).collect()
}

/// A take recording into its copy whose first hour, 3 s, has closed with
/// its last second not yet in the copy, and is held from being kept as
/// FLAC; the next hour has its first second.
fn closing(name: &str) -> (Recorder, PathBuf, PathBuf, std::sync::mpsc::Sender<()>) {
    let (mut r, base) = fixture(name);
    append_second(&mut r, 2);
    let take = stream(&mut r, &base.join("unsorted"));
    append_second(&mut r, 3);
    let held = hold_flac(&mut r);
    r.pause().unwrap();
    r.resume("test");
    append_second(&mut r, 30);
    (r, base, take, held)
}

/// Wait for the held hour to be kept as FLAC here.
fn packed(r: &Recorder, held: std::sync::mpsc::Sender<()>) {
    drop(held);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !r.converting.iter().all(|(_, job)| job.is_finished()) {
        assert!(std::time::Instant::now() < until, "kept as FLAC in time");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// While the hour is being kept as FLAC here, each save leaves it a WAV
/// in the copy, whole, and encodes nothing; the first save after copies
/// the FLAC, and the hour here goes.
#[test]
fn an_hour_closed_while_streaming_is_encoded_once() {
    let (mut r, base, take, held) = closing("packed-once");
    let unsorted = base.join("unsorted");
    let live = fs::read(r.dir().join("audio-001.wav")).unwrap();
    for second in 1..=3 {
        let save = r.begin_stream_save(&unsorted, "", None, &[]).unwrap();
        assert!(save.files.iter().all(|f| !f.as_flac), "nothing to encode");
        r.note_saved(&save.write().unwrap());
        assert_eq!(sound_in(&take), ["audio-001.wav", "audio-002.wav"]);
        assert_eq!(fs::read(take.join("audio-001.wav")).unwrap(), live);
        let now = hours(&[("audio-001.wav", 3), ("audio-002.wav", second)]);
        assert_eq!(listed(&take), now);
        assert!(!r.releasing(), "not let go before its FLAC is there");
        r.look_at_saved_copy();
        assert!(!r.saved_copy_gone());
        append_second(&mut r, 30 + second as u64);
    }
    packed(&r, held);
    let save = r.begin_stream_save(&unsorted, "", None, &[]).unwrap();
    assert!(save.files.iter().all(|f| !f.as_flac), "copied, not encoded");
    let flac = fs::read(r.dir().join("audio-001.flac")).unwrap();
    r.note_saved(&save.write().unwrap());
    assert_eq!(sound_in(&take), ["audio-001.flac", "audio-002.wav"]);
    assert_eq!(fs::read(take.join("audio-001.flac")).unwrap(), flac);
    let now = hours(&[("audio-001.flac", 3), ("audio-002.wav", 4)]);
    assert_eq!(listed(&take), now);
    tidy_all(&mut r);
    assert_eq!(sound_in(r.dir()), ["audio-002.wav"]);
    clean_up(r, &base);
}

/// The hour kept as FLAC here, and its WAV here gone, after a save has
/// begun and before it writes: the save still adds to the copy only the
/// sound it lacks, never the whole hour again, and the hour is whole there;
/// the next save gives it its FLAC (Vernon 407 on #3842).
#[test]
fn an_hour_packed_during_a_save_is_whole_in_the_copy() {
    let (mut r, base, take, held) = closing("packed-during");
    let unsorted = base.join("unsorted");
    let save = r.begin_stream_save(&unsorted, "", None, &[]).unwrap();
    packed(&r, held);
    assert!(!r.dir().join("audio-001.wav").exists(), "gone here");
    let only_added = |_: SaveStep, at: &Path| match at.ends_with("audio-001.wav") {
        true => Err(io::Error::other("the whole hour written again")),
        false => Ok(()),
    };
    r.note_saved(&save.write_using(only_added).unwrap());
    let both = hours(&[("audio-001.wav", 3), ("audio-002.wav", 1)]);
    assert_eq!(listed(&take), both);
    stream(&mut r, &unsorted);
    let both = hours(&[("audio-001.flac", 3), ("audio-002.wav", 1)]);
    assert_eq!(listed(&take), both);
    clean_up(r, &base);
}

/// A stop of the program with the hour not yet kept as FLAC: the copy
/// lists both hours and holds each whole, and the next start keeps the
/// first as FLAC there.
#[test]
fn a_crash_while_an_hour_is_packed_leaves_the_copy_whole() {
    let (mut r, base, take, held) = closing("packed-crash");
    stream(&mut r, &base.join("unsorted"));
    let here = r.killed();
    let whole = hours(&[("audio-001.wav", 3), ("audio-002.wav", 1)]);
    assert_eq!(listed(&take), whole);
    let first = crate::audio::load(&here.join("audio-001.wav")).unwrap();
    assert_eq!(first.samples.len(), 3 * 8000);
    assert_eq!(holding_wav(&take), std::slice::from_ref(&take));
    keep_saved_as_flac(&take).unwrap();
    let whole = hours(&[("audio-001.flac", 3), ("audio-002.flac", 1)]);
    assert_eq!(listed(&take), whole);
    drop(held);
}

/// A streamed save that fails at its first `step`, as on a full disk.
fn fails_at(r: &mut Recorder, parent: &Path, step: SaveStep) {
    let save = r.begin_stream_save(parent, "", None, &[]).unwrap();
    let full = |at: SaveStep, _: &Path| match at == step {
        true => Err(io::Error::from(io::ErrorKind::StorageFull)),
        false => Ok(()),
    };
    assert!(save.write_using(full).is_err());
}

/// A save that fails part way, as on a full disk, while the hour is being
/// packed, or as its FLAC goes in: the copy still holds each hour it lists
/// whole, and the next save has everything.
#[test]
fn a_save_that_fails_while_an_hour_is_packed_loses_nothing() {
    for (i, step) in [SaveStep::Stage, SaveStep::Install].into_iter().enumerate() {
        let (mut r, base, take, held) = closing(&format!("packed-full-{i}"));
        let unsorted = base.join("unsorted");
        fails_at(&mut r, &unsorted, step);
        assert_eq!(listed(&take), hours(&[("audio-001.wav", 3)]));
        stream(&mut r, &unsorted);
        let both = hours(&[("audio-001.wav", 3), ("audio-002.wav", 1)]);
        assert_eq!(listed(&take), both);
        packed(&r, held);
        fails_at(&mut r, &unsorted, step);
        assert_eq!(listed(&take), both);
        assert!(r.dir().join("audio-001.flac").is_file(), "still here too");
        stream(&mut r, &unsorted);
        let both = hours(&[("audio-001.flac", 3), ("audio-002.wav", 1)]);
        assert_eq!(listed(&take), both);
        assert_eq!(sound_in(&take), ["audio-001.flac", "audio-002.wav"]);
        clean_up(r, &base);
    }
}

/// Stopped while the hour is being packed: no save is sure to follow, so
/// the Stop's writes every hour as FLAC, and so does one asked for by hand.
#[test]
fn a_stop_while_an_hour_is_packed_writes_everything() {
    for by_hand in [false, true] {
        let (mut r, base, take, held) = closing(&format!("packed-stop-{by_hand}"));
        let unsorted = base.join("unsorted");
        stream(&mut r, &unsorted);
        assert_eq!(sound_in(&take), ["audio-001.wav", "audio-002.wav"]);
        let second = match by_hand {
            true => {
                assert_eq!(r.save_copy(&unsorted, "", None).unwrap(), take);
                "audio-002.wav"
            }
            false => {
                r.pause().unwrap();
                stream(&mut r, &unsorted);
                "audio-002.flac"
            }
        };
        assert_eq!(sound_in(&take), ["audio-001.flac", second]);
        assert_eq!(listed(&take), hours(&[("audio-001.flac", 3), (second, 1)]));
        drop(held);
        clean_up(r, &base);
    }
}

/// The hour's last sound added to the copy but not the header that counts
/// it (a full disk between the two): the file has its full length, and is
/// still not taken for the whole hour.
#[test]
fn an_hour_with_its_old_header_is_written_again() {
    let (mut r, base, take, held) = closing("packed-header");
    let live = fs::read(r.dir().join("audio-001.wav")).unwrap();
    let there = take.join("audio-001.wav");
    let save = r
        .begin_stream_save(&base.join("unsorted"), "", None, &[])
        .unwrap();
    let mut torn = fs::read(&there).unwrap();
    torn.extend_from_slice(&live[torn.len()..]);
    assert!(torn.len() == live.len() && torn != live);
    fs::write(&there, torn).unwrap();
    r.note_saved(&save.write().unwrap());
    assert_eq!(fs::read(&there).unwrap(), live);
    drop(held);
    clean_up(r, &base);
}
