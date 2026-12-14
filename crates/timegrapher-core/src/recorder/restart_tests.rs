//! A Run Down streamed into its watch by an app that stops (#3062).

use super::*;
use crate::clockstore::InputId;
use crate::library::{Library, Watch, TAKES};
use crate::plan::{self, store, Plan, Run, RunDownPositions, Step};
use crate::session::{Manifest, RecordingEntry};
use std::time::Duration;

const RATE: u32 = 8000;

fn at(second: u64) -> SystemTime {
    UNIX_EPOCH + Duration::new(1_796_806_800 + second, 123_456_700)
}

fn block(second: u64, level: f32) -> Block {
    Block {
        at: at(second),
        samples: vec![level; RATE as usize],
    }
}

fn input() -> InputId {
    InputId {
        name: "test".into(),
        id: Some("bench one".into()),
    }
}

struct Cut {
    root: PathBuf,
    take: PathBuf,
    run: Run,
    path: PathBuf,
    manifest: String,
}

impl Cut {
    fn streamed(name: &str) -> (Self, Recorder) {
        let (cut, mut r) = Self::unsaved(name);
        cut.save(&mut r);
        (cut, r)
    }

    fn unsaved(name: &str) -> (Self, Recorder) {
        let root = std::env::temp_dir().join(format!("otg-restart-{name}-{}", store::new_run_id()));
        let mut lib = Library::create(&root.join("watches")).unwrap();
        let watch = Watch::new("Pocket");
        let dir = lib.add(&watch).unwrap();
        let plan = Plan {
            name: "Weekend".into(),
            steps: vec![Step::RunDown {
                positions: RunDownPositions::Current,
            }],
        };
        let start = utc(at(0));
        let mut run = Run::new(store::new_run_id(), &watch.id, &plan, &start, None).unwrap();
        run.begin(0, &start).unwrap();
        let path = store::create_run(&dir, &run).unwrap();
        let mut r = Recorder::start(
            &root.join("live"),
            SessionInfo {
                watch: watch.name,
                position: "DU".into(),
                lift_deg: 52.0,
                bph: None,
                device: input().name,
                sample_rate: RATE,
                bits: 16,
                software: "test".into(),
                calibre: String::new(),
                escapement: None,
            },
        )
        .unwrap();
        r.started_utc = start;
        r.on_endpoint(input().id, true).unwrap();
        r.note("at full wind").unwrap();
        for s in 1..=5 {
            r.write(&block(s, 0.3)).unwrap();
        }
        let manifest = toml::to_string_pretty(&Manifest {
            plan_run: Some(run.link(0)),
            recordings: vec![RecordingEntry {
                file: ".".into(),
                position: Some("DU".into()),
                clock: Some(take::CLOCK_LOG.into()),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
        let take = r.claim_first_copy(&dir.join(TAKES), "Weekend").unwrap();
        let cut = Self {
            root,
            take,
            run,
            path,
            manifest,
        };
        (cut, r)
    }

    fn save(&self, r: &mut Recorder) {
        let copy = r
            .begin_stream_save(
                self.take.parent().unwrap(),
                "",
                None,
                &[(take::MANIFEST, self.manifest.as_bytes())],
            )
            .unwrap()
            .write()
            .unwrap();
        assert_eq!(copy.dir, self.take);
        r.note_saved(&copy);
    }

    fn read(&self) -> serde_json::Value {
        serde_json::from_slice(&fs::read(self.take.join(take::RECORD)).unwrap()).unwrap()
    }
}

impl Drop for Cut {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_streamed_plan_keeps_the_last_block_between_clock_samples() {
    let (cut, r) = Cut::streamed("clock");
    let clock = fs::read_to_string(cut.take.join(take::CLOCK_LOG)).unwrap();
    assert!(clock.ends_with("1796806803.123456700,24000\n"), "{clock}");
    let c = &cut.read()["plan_checkpoint"];
    assert_eq!(c["frame"], 40000);
    assert_eq!(c["at"], serde_json::to_value(at(5)).unwrap());
    assert_eq!(c["link"], serde_json::to_value(cut.run.link(0)).unwrap());
    assert!(in_use(&cut.take));
    drop(r);
    assert!(!in_use(&cut.take));
}

impl Cut {
    fn new(name: &str) -> Self {
        let (cut, r) = Self::streamed(name);
        drop(r);
        cut
    }

    fn library(&self) -> Library {
        Library::open(&self.root.join("watches")).unwrap()
    }

    fn reopen(&self, l: &Library, t: u64) -> io::Result<(Recorder, String)> {
        Recorder::restart_run_down(l, &self.run, &self.root.join("live"), &input(), RATE, at(t))
    }

    fn resume(&mut self, second: u64) -> Recorder {
        let l = self.library();
        let (r, end) = self.reopen(&l, second).unwrap();
        self.run = store::update_run(&self.path, |run| run.resume(&end, &utc(at(second)))).unwrap();
        r
    }

    fn bytes(&self) -> std::collections::BTreeMap<std::ffi::OsString, Vec<u8>> {
        fs::read_dir(&self.take)
            .unwrap()
            .map(|e| {
                let entry = e.unwrap();
                (entry.file_name(), fs::read(entry.path()).unwrap())
            })
            .collect()
    }
}

#[test]
fn a_run_down_resumes_twice_in_one_take_with_real_sound_and_timed_breaks() {
    let mut cut = Cut::new("twice");
    let wav = cut.take.join("audio-001.wav");
    let audio = fs::read(&wav).unwrap();
    let old = cut.bytes();
    let mut r = cut.resume(80);
    assert_eq!(r.duration_s(), 5.0);
    assert_eq!(r.segment_paths(), std::slice::from_ref(&wav));
    assert_eq!(r.notes()[0].text, "at full wind");
    assert_eq!(r.first_position(), "DU");
    assert_eq!(r.started_utc(), utc(at(0)));
    assert_eq!(cut.bytes(), old, "no writes to the saved take on restart");
    r.write(&block(81, -0.4)).unwrap();
    r.write(&block(82, -0.1)).unwrap();
    assert_eq!(r.breaks()[0].gap_s, 75.0);
    cut.save(&mut r);
    drop(r);
    let second = cut.take.join("audio-002.wav");
    let second_before = fs::read(&second).unwrap();
    let mut r = cut.resume(112);
    assert_eq!(r.segment_paths(), [wav.clone(), second.clone()]);
    r.write(&block(113, 0.0)).unwrap();
    cut.save(&mut r);
    assert_eq!(r.duration_s(), 8.0);
    assert_eq!(r.breaks().len(), 2);
    assert_eq!(r.breaks()[0].frame, 40000);
    assert_eq!(r.breaks()[1].frame, 56000);
    assert_eq!(r.breaks()[1].gap_s, 30.0);
    assert_eq!(r.breaks()[1].utc, utc(at(112)));
    assert_eq!(r.breaks()[1].segment, "audio-003.wav");
    drop(r);
    assert_eq!(fs::read(&wav).unwrap(), audio);
    assert_eq!(fs::read(&second).unwrap(), second_before);
    assert_eq!(sound_on_disk_s(&cut.take), Some(8.0));
    verify_reopened(&cut, &wav, &second);
}

fn verify_reopened(cut: &Cut, wav: &Path, second: &Path) {
    let third = cut.take.join("audio-003.wav");
    let found = crate::breaks::of_files(&[wav, second, &third], None, RATE);
    assert!(found.unlisted.is_none());
    assert_eq!(crate::clean::true_time(None, &found.breaks, 8.0), 113.0);
    let clock = fs::read_to_string(cut.take.join(take::CLOCK_LOG)).unwrap();
    assert!(
        clock.ends_with(concat!(
            "1796806805.123456700,40000\n",
            "1796806881.123456700,48000\n",
            "1796806882.123456700,56000\n",
            "1796806913.123456700,64000\n"
        )),
        "{clock}"
    );
    let record = cut.read();
    assert_eq!(record["plan_cuts"], serde_json::json!([40000, 56000]));
    assert_eq!(record["duration_s"], 8.0);
    assert_eq!(record["device_id"], "bench one");
    assert_eq!(record["device_twin"], true);
    let l = cut.library();
    let watch = &l.watches[0];
    assert_eq!(watch.takes.len(), 1);
    assert_eq!(watch.takes[0].plan_run, Some(cut.run.link(0)));
    let cut_again = plan::interrupted(&cut.run, &watch.takes, 1_796_807_000.0).unwrap();
    assert_eq!(cut_again.take.as_deref(), Some("Weekend"));
}

#[test]
fn a_run_down_refuses_other_inputs_a_clock_behind_and_a_reader() {
    let cut = Cut::new("input");
    let before = cut.bytes();
    let l = cut.library();
    let mut twin = input();
    twin.id = Some("bench two".into());
    let no_id = InputId {
        id: None,
        ..input()
    };
    for (i, rate) in [(twin, RATE), (no_id, RATE), (input(), 48000)] {
        assert!(
            Recorder::restart_run_down(&l, &cut.run, &cut.root.join("live"), &i, rate, at(70))
                .is_err()
        );
    }
    assert!(cut.reopen(&l, 4).is_err());
    let read = Library::read(&l.root).unwrap();
    assert!(cut.reopen(&read, 80).is_err());
    assert_eq!(cut.bytes(), before);
}

#[test]
fn a_run_down_has_one_writer_even_through_a_pending_save() {
    let (cut, original) = Cut::streamed("busy");
    let l = cut.library();
    assert!(cut.reopen(&l, 80).is_err());
    drop(original);
    let (mut r, _) = cut.reopen(&l, 80).unwrap();
    assert!(cut.reopen(&l, 80).is_err());
    r.write(&block(81, 0.0)).unwrap();
    let save = r
        .begin_stream_save(
            cut.take.parent().unwrap(),
            "",
            None,
            &[(take::MANIFEST, cut.manifest.as_bytes())],
        )
        .unwrap();
    drop(r);
    assert!(cut.reopen(&l, 90).is_err());
    drop(save);
    assert!(cut.reopen(&l, 90).is_ok());
}

#[test]
fn a_run_down_refuses_a_changed_take_before_recording_anything() {
    let cut = Cut::new("changed");
    let l = cut.library();
    let before = cut.bytes();
    let extra = cut.take.join("audio-002.wav");
    fs::write(&extra, b"another recording").unwrap();
    assert!(cut.reopen(&l, 90).is_err());
    assert_eq!(fs::read(&extra).unwrap(), b"another recording");
    fs::remove_file(extra).unwrap();
    for name in [
        take::RECORD,
        take::MANIFEST,
        take::CLOCK_LOG,
        "audio-001.wav",
    ] {
        let p = cut.take.join(name);
        let data = &before[std::ffi::OsStr::new(name)];
        fs::remove_file(&p).unwrap();
        assert!(cut.reopen(&l, 90).is_err(), "missing {name}");
        fs::write(&p, &data[..data.len() / 2]).unwrap();
        assert!(cut.reopen(&l, 90).is_err(), "truncated {name}");
        assert_eq!(fs::read(&p).unwrap(), &data[..data.len() / 2]);
        fs::write(&p, data).unwrap();
    }
    assert_eq!(cut.bytes(), before);
    assert!(cut.reopen(&l, 90).is_ok());
}

#[test]
fn a_cut_before_the_next_save_preserves_the_previous_checkpoint() {
    let mut cut = Cut::new("cut-before-save");
    let before = cut.bytes();
    let mut r = cut.resume(80);
    r.write(&Block {
        samples: vec![],
        at: at(80),
    })
    .unwrap();
    assert!(r.breaks().is_empty());
    r.write(&block(81, 0.4)).unwrap();
    drop(r);
    assert_eq!(cut.bytes(), before);
    let l = cut.library();
    let (mut r, last) = cut.reopen(&l, 90).unwrap();
    assert_eq!(last, utc(at(80)));
    store::update_run(&cut.path, |run| run.resume(&last, &utc(at(90)))).unwrap();
    assert!(r.write(&block(5, 0.4)).is_err());
    r.sound_glitched();
    r.write(&block(91, 0.4)).unwrap();
    assert_eq!(r.breaks().len(), 1);
    assert_eq!(r.breaks()[0].gap_s, 85.0);
    cut.save(&mut r);
    assert_eq!(cut.read()["plan_cuts"], serde_json::json!([40000]));
}

#[test]
fn a_failed_first_save_rolls_back_the_new_segment_and_clock_together() {
    let mut cut = Cut::new("rollback");
    let before = cut.bytes();
    let mut r = cut.resume(80);
    r.write(&block(81, -0.3)).unwrap();
    let pending = r
        .begin_stream_save(
            cut.take.parent().unwrap(),
            "",
            None,
            &[(take::MANIFEST, cut.manifest.as_bytes())],
        )
        .unwrap();
    let result = pending.write_using(|step, to| {
        if step == SaveStep::Install && to == cut.take.join(take::RECORD) {
            return Err(io::Error::other("simulated install failure"));
        }
        Ok(())
    });
    assert!(result.is_err());
    assert_eq!(cut.bytes(), before);
    cut.save(&mut r);
    assert_eq!(sound_on_disk_s(&cut.take), Some(6.0));
}

#[test]
fn a_run_down_does_not_guess_between_matching_takes_or_resume_a_stopped_run() {
    let cut = Cut::new("duplicates");
    let duplicate = cut.take.with_file_name("other");
    fs::create_dir(&duplicate).unwrap();
    for (name, bytes) in cut.bytes() {
        fs::write(duplicate.join(name), bytes).unwrap();
    }
    let mut l = cut.library();
    assert!(cut.reopen(&l, 90).is_err());
    fs::remove_dir_all(duplicate).unwrap();
    l.scan();
    let current = cut.bytes();
    store::update_run(&cut.path, |run| run.stop(&utc(at(5)), Some("Weekend"))).unwrap();
    assert!(cut.reopen(&l, 90).is_err());
    assert_eq!(cut.bytes(), current);
}

#[test]
fn a_run_down_with_a_closed_hour_keeps_its_bytes_and_ordinary_break() {
    let (mut cut, mut r) = Cut::streamed("closed");
    r.pause().unwrap();
    r.write(&block(21, -0.3)).unwrap();
    cut.save(&mut r);
    drop(r);
    let flac = cut.take.join("audio-001.flac");
    let sound = fs::read(&flac).unwrap();
    let mut r = cut.resume(80);
    assert_eq!(r.segment_paths()[0], flac);
    r.write(&block(81, 0.4)).unwrap();
    cut.save(&mut r);
    assert_eq!(r.breaks().len(), 2);
    assert_eq!(r.breaks()[0].gap_s, 15.0);
    assert_eq!(r.breaks()[1].gap_s, 59.0);
    assert_eq!(cut.read()["plan_cuts"], serde_json::json!([48000]));
    assert_eq!(fs::read(&flac).unwrap(), sound);
    let log = fs::read_to_string(cut.take.join(take::CLOCK_LOG)).unwrap();
    assert_eq!(log.matches("1796806821.123456700,48000").count(), 1);
}

#[test]
fn a_new_recording_file_is_never_created_over_a_name_taken_since_restart() {
    let mut cut = Cut::new("collision");
    let mut r = cut.resume(80);
    let file = r.dir().join("audio-002.wav");
    fs::write(&file, b"another recording").unwrap();
    assert!(r.write(&block(81, 0.0)).is_err());
    assert_eq!(fs::read(file).unwrap(), b"another recording");
}

#[cfg(unix)]
#[test]
fn a_plan_restart_will_not_adopt_a_link_in_place_of_an_hour() {
    let cut = Cut::new("links");
    let l = cut.library();
    let original = cut.take.join("audio-001.wav");
    let elsewhere = cut.root.join("elsewhere.wav");
    fs::rename(&original, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &original).unwrap();
    assert!(cut.reopen(&l, 90).is_err());
    assert!(original.is_symlink());
}

#[test]
fn a_file_added_to_the_watch_after_restart_is_never_overwritten() {
    let mut cut = Cut::new("later-collision");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.5)).unwrap();
    let pending = r
        .begin_stream_save(
            cut.take.parent().unwrap(),
            "",
            None,
            &[(take::MANIFEST, cut.manifest.as_bytes())],
        )
        .unwrap();
    let file = cut.take.join("audio-002.wav");
    fs::write(&file, b"unrelated").unwrap();
    let before = cut.bytes();
    assert!(pending.write().is_err());
    assert_eq!(cut.bytes(), before);
}

#[test]
fn the_final_save_seals_the_run_down_and_leaves_the_take_free() {
    let mut cut = Cut::new("end");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.5)).unwrap();
    let kept = r
        .save_copy_with_files(
            cut.take.parent().unwrap(),
            "",
            None,
            &[(take::MANIFEST, cut.manifest.as_bytes())],
        )
        .unwrap();
    assert_eq!(kept, cut.take);
    assert!(!in_use(&cut.take));
    assert!(cut.read().get("plan_checkpoint").is_none());
    assert_eq!(cut.read()["plan_cuts"], serde_json::json!([40000]));
    let l = cut.library();
    assert!(cut.reopen(&l, 90).is_err());
}

#[test]
fn an_hour_that_lost_its_end_is_refused_even_with_a_whole_flac_header() {
    let (cut, mut r) = Cut::streamed("short-flac");
    r.pause().unwrap();
    r.write(&block(21, -0.3)).unwrap();
    cut.save(&mut r);
    drop(r);
    let l = cut.library();
    assert!(cut.reopen(&l, 90).is_ok());
    let old = cut.take.join("audio-001.flac");
    let before = fs::read(&old).unwrap();
    fs::write(&old, &before[..before.len() - 3]).unwrap();
    assert_eq!(crate::audio::info(&old).unwrap().frames, Some(40000));
    let truncated = cut.bytes();
    assert!(cut.reopen(&l, 90).is_err());
    assert_eq!(cut.bytes(), truncated);
}

#[test]
fn a_run_down_needs_a_known_last_block_and_the_original_plan_link() {
    let cut = Cut::new("identity");
    let l = cut.library();
    for field in ["plan_checkpoint", "device_id"] {
        let mut record = cut.read();
        let before = record[field].take();
        let write = |v: &serde_json::Value| {
            fs::write(cut.take.join(take::RECORD), serde_json::to_vec(v).unwrap()).unwrap();
        };
        write(&record);
        assert!(cut.reopen(&l, 80).is_err(), "{field}");
        record[field] = before;
        write(&record);
    }
    let mut m = toml::from_str::<Manifest>(&cut.manifest).unwrap();
    m.plan_run = Some(cut.run.link(1));
    fs::write(cut.take.join(take::MANIFEST), toml::to_string(&m).unwrap()).unwrap();
    let before = cut.bytes();
    assert!(cut.reopen(&l, 80).is_err());
    assert_eq!(cut.bytes(), before);
}

impl Cut {
    fn pending(&self, r: &mut Recorder) -> PendingSave {
        r.begin_stream_save(
            self.take.parent().unwrap(),
            "",
            None,
            &[(take::MANIFEST, self.manifest.as_bytes())],
        )
        .unwrap()
    }
}

#[test]
fn a_later_failed_save_leaves_the_whole_previous_checkpoint_recoverable() {
    for resumed in [false, true] {
        let (mut cut, mut r) = Cut::streamed("last-good");
        let end = if resumed {
            drop(r);
            r = cut.resume(80);
            81
        } else {
            6
        };
        r.write(&block(end, -0.3)).unwrap();
        cut.save(&mut r);
        let before = cut.bytes();
        r.write(&block(end + 1, -0.4)).unwrap();
        let failed = cut.pending(&mut r).write_using(|step, to| {
            if step == SaveStep::Install && to == cut.take.join(take::RECORD) {
                return Err(io::Error::other("simulated install failure"));
            }
            Ok(())
        });
        assert!(failed.is_err());
        drop(r);
        assert!(
            cut.bytes() == before,
            "an unsuccessful save changed the last good copy"
        );
        let (next, captured) = cut.reopen(&cut.library(), 99).unwrap();
        assert_eq!(captured, utc(at(end)));
        assert_eq!(next.duration_s(), 6.0);
        assert_eq!(sound_on_disk_s(&cut.take), Some(6.0));
    }
}

#[test]
fn the_saved_hour_stays_readable_while_new_sound_is_staged() {
    let (cut, mut r) = Cut::streamed("while-staging");
    r.write(&block(6, -0.3)).unwrap();
    cut.save(&mut r);
    let before = cut.bytes();
    r.write(&block(7, -0.4)).unwrap();
    let mut inspected = false;
    cut.pending(&mut r)
        .write_using(|step, to| {
            if step == SaveStep::Stage && to == cut.take.join(take::RECORD) {
                inspected = true;
                assert!(cut.bytes() == before, "staging advanced the original hour");
            }
            Ok(())
        })
        .unwrap();
    assert!(inspected);
    assert_eq!(sound_on_disk_s(&cut.take), Some(7.0));
}

#[test]
fn a_collision_during_staging_or_install_never_replaces_or_removes_the_other_file() {
    for point in [SaveStep::Stage, SaveStep::Install] {
        let mut cut = Cut::new("arrived-late");
        let mut r = cut.resume(80);
        r.write(&block(81, 0.2)).unwrap();
        let mut expected = cut.bytes();
        let name = "audio-002.wav";
        let foreign = b"someone else's recording";
        let file = cut.take.join(name);
        let failed = cut.pending(&mut r).write_using(|step, to| {
            if step == point && to == file {
                fs::write(&file, foreign)?;
            }
            Ok(())
        });
        assert!(failed.is_err(), "{point:?}");
        expected.insert(name.into(), foreign.to_vec());
        assert!(cut.bytes() == expected);
    }
}

#[test]
fn replacing_the_directory_during_staging_does_not_redirect_a_plan_save() {
    let mut cut = Cut::new("folder-exchange");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.1)).unwrap();
    let original = cut.take.with_file_name("earlier");
    let before = cut.bytes();
    let failed = cut.pending(&mut r).write_using(|step, to| {
        if step == SaveStep::Stage && to == cut.take.join(take::RECORD) {
            fs::rename(&cut.take, &original)?;
            fs::create_dir(&cut.take)?;
            for (name, bytes) in &before {
                fs::write(cut.take.join(name), bytes)?;
            }
        }
        Ok(())
    });
    assert!(failed.is_err());
    assert!(cut.bytes() == before);
    assert!(!original.join("audio-002.wav").exists());
}

#[test]
fn a_later_cut_uses_the_last_capture_even_when_the_audio_duration_is_short() {
    let mut cut = Cut::new("cut-time");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.5)).unwrap();
    r.write(&block(82, 0.5)).unwrap();
    cut.save(&mut r);
    drop(r);
    let l = cut.library();
    let watch = &l.watches[0];
    let found = plan::interrupted_in(&cut.run, watch, 1_796_807_000.0).unwrap();
    assert_eq!(
        found.at_unix,
        at(82).duration_since(UNIX_EPOCH).unwrap().as_secs_f64()
    );
    assert_eq!(watch.takes[0].duration_s, Some(7.0));
    assert!(cut.reopen(&l, 81).is_err());
}

#[test]
fn a_fitted_clock_counts_the_gap_once_when_a_run_down_resumes() {
    let (mut cut, mut r) = Cut::streamed("fitted");
    for t in 6..=150 {
        r.write(&block(t, 0.2)).unwrap();
    }
    cut.save(&mut r);
    drop(r);
    let mut r = cut.resume(225);
    for t in 226..=375 {
        r.write(&block(t, 0.3)).unwrap();
    }
    cut.save(&mut r);
    let clock = fs::read_to_string(cut.take.join(take::CLOCK_LOG)).unwrap();
    let entries = crate::clock::parse_log(&clock, RATE, STORED_BITS as u32 / 8).unwrap();
    let mut fit = crate::clock::ClockFit::for_rates(&entries).unwrap();
    let sound = [
        cut.take.join("audio-001.wav"),
        cut.take.join("audio-002.wav"),
    ];
    let listed = crate::breaks::of_files(&[&sound[0], &sound[1]], None, RATE);
    fit.place_breaks(&listed.breaks);
    assert!(fit.corrects());
    let elapsed = crate::clean::true_time(Some(&fit), &listed.breaks, r.duration_s());
    assert!((elapsed - 375.0).abs() < 1e-5, "{elapsed}");
}

#[test]
fn rollback_leaves_a_file_put_in_place_of_the_new_segment() {
    let mut cut = Cut::new("rollback-collision");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.2)).unwrap();
    let file = cut.take.join("audio-002.wav");
    let before = cut.read();
    let failed = cut.pending(&mut r).write_using(|step, to| {
        if step == SaveStep::Install && to == cut.take.join(take::RECORD) {
            fs::rename(&file, cut.root.join("aside.wav"))?;
            fs::write(&file, b"some other take")?;
            return Err(io::Error::other("simulated install failure"));
        }
        Ok(())
    });
    assert!(failed.is_err());
    assert_eq!(fs::read(file).unwrap(), b"some other take");
    assert_eq!(cut.read(), before);
}

#[test]
fn a_launch_before_any_new_sound_keeps_the_later_resume_as_the_prompt_time() {
    let mut cut = Cut::new("no-new-sound");
    drop(cut.resume(80));
    let l = cut.library();
    let found = plan::interrupted_in(&cut.run, &l.watches[0], 1_796_807_000.0).unwrap();
    assert_eq!(
        Some(found.at_unix),
        crate::full_wind::unix_of_utc(&utc(at(80)))
    );
    assert_eq!(l.watches[0].takes[0].duration_s, Some(5.0));
}

#[cfg(unix)]
#[test]
fn after_two_saves_a_plan_extends_its_private_spare_hour() {
    use std::os::unix::fs::MetadataExt;
    let (cut, mut r) = Cut::streamed("alternating");
    let file = cut.take.join("audio-001.wav");
    let first = fs::metadata(&file).unwrap().ino();
    r.write(&block(6, -0.3)).unwrap();
    cut.save(&mut r);
    assert_ne!(fs::metadata(&file).unwrap().ino(), first);
    r.write(&block(7, -0.5)).unwrap();
    cut.save(&mut r);
    assert_eq!(fs::metadata(&file).unwrap().ino(), first);
    assert_eq!(
        fs::read(file).unwrap(),
        fs::read(&r.segment_paths()[0]).unwrap()
    );
    drop(r);
    let (r, _) = cut.reopen(&cut.library(), 90).unwrap();
    assert_eq!(r.duration_s(), 7.0);
}

fn no_links(step: SaveStep, _: &Path) -> io::Result<()> {
    if step == SaveStep::Link {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "no hard links"));
    }
    Ok(())
}

#[test]
fn a_plan_can_start_grow_and_resume_on_a_drive_without_hard_links() {
    let (mut cut, mut r) = Cut::unsaved("no-links");
    let save = |cut: &Cut, r: &mut Recorder| {
        let kept = cut.pending(r).write_using(no_links).unwrap();
        r.note_saved(&kept);
    };
    save(&cut, &mut r);
    for t in [6, 7] {
        r.write(&block(t, -0.2)).unwrap();
        save(&cut, &mut r);
    }
    drop(r);
    let old = cut.take.join("audio-001.wav");
    let bytes = fs::read(&old).unwrap();
    let mut r = cut.resume(80);
    r.write(&block(81, 0.5)).unwrap();
    save(&cut, &mut r);
    drop(r);
    assert_eq!(fs::read(old).unwrap(), bytes);
    let (r, _) = cut.reopen(&cut.library(), 90).unwrap();
    assert_eq!(r.duration_s(), 8.0);
    assert_eq!(r.breaks()[0].gap_s, 73.0);
}

#[test]
fn a_drive_without_links_refuses_an_occupied_name_and_rolls_back_a_partial_copy() {
    for collision in [Some(SaveStep::Link), None, Some(SaveStep::Restore)] {
        let mut cut = Cut::new("no-links-collision");
        let mut r = cut.resume(80);
        r.write(&block(81, 0.2)).unwrap();
        let name = "audio-002.wav";
        let file = cut.take.join(name);
        let foreign = b"unrelated recording";
        let mut expected = cut.bytes();
        let mut partial = false;
        let failed = cut.pending(&mut r).write_using(|step, to| {
            if to == file && Some(step) == collision {
                if step == SaveStep::Restore {
                    fs::rename(&file, cut.root.join("aside.wav"))?;
                }
                fs::write(&file, foreign)?;
            }
            if step == SaveStep::Copy {
                partial = true;
                assert_eq!(fs::metadata(to)?.len(), SNAPSHOT_HEAD);
                return Err(io::Error::other("simulated write failure"));
            }
            no_links(step, to)
        });
        assert!(failed.is_err());
        assert_eq!(partial, collision != Some(SaveStep::Link));
        if collision.is_some() {
            expected.insert(name.into(), foreign.to_vec());
        }
        assert!(cut.bytes() == expected);
    }
}

fn exchange_hour(path: &Path, elsewhere: &Path) -> Vec<u8> {
    let mut bytes = fs::read(path).unwrap();
    bytes[SNAPSHOT_HEAD as usize + 1] ^= 127;
    fs::rename(path, elsewhere).unwrap();
    fs::write(path, &bytes).unwrap();
    bytes
}

#[test]
fn a_same_size_replacement_is_never_adopted_or_grown_on_a_plan_save() {
    for resumed in [false, true] {
        let (mut cut, mut r) = Cut::streamed("exchanged");
        let (name, t) = if resumed {
            drop(r);
            r = cut.resume(80);
            r.write(&block(81, -0.4)).unwrap();
            cut.save(&mut r);
            ("audio-002.wav", 82)
        } else {
            ("audio-001.wav", 6)
        };
        let live = cut.take.join(name);
        let foreign = exchange_hour(&live, &cut.root.join("owned.wav"));
        let before = cut.read();
        for sec in [t, t + 1] {
            r.write(&block(sec, -0.5)).unwrap();
            assert!(cut.pending(&mut r).write().is_err());
            assert!(fs::read(&live).unwrap() == foreign);
            assert_eq!(cut.read(), before);
        }
    }
}

#[test]
fn a_private_backup_exchanged_for_another_file_is_not_grown_or_deleted() {
    let (cut, mut r) = Cut::streamed("private-exchange");
    r.write(&block(6, 0.2)).unwrap();
    cut.save(&mut r);
    let backup = fs::read_dir(cut.take.parent().unwrap())
        .unwrap()
        .filter_map(|d| d.ok().map(|d| d.path().join("backup/audio-001.wav")))
        .find(|p| p.is_file())
        .unwrap();
    let foreign = exchange_hour(&backup, &cut.root.join("other.wav"));
    let before = cut.bytes();
    r.write(&block(7, 0.5)).unwrap();
    let saved = cut.pending(&mut r).write();
    drop(r);
    assert!(saved.is_err());
    assert!(fs::read(backup).unwrap() == foreign);
    assert!(cut.bytes() == before);
}

#[test]
fn a_foreign_wav_beside_a_prior_flac_survives_a_resumed_save() {
    let (mut cut, mut r) = Cut::streamed("beside-flac");
    r.pause().unwrap();
    r.write(&block(21, -0.3)).unwrap();
    cut.save(&mut r);
    drop(r);
    let mut r = cut.resume(80);
    r.write(&block(81, -0.2)).unwrap();
    let wav = cut.take.join("audio-001.wav");
    let old = fs::read(cut.take.join("audio-001.flac")).unwrap();
    let _result = cut.pending(&mut r).write_using(|step, to| {
        if step == SaveStep::Install && to == cut.take.join(take::RECORD) {
            fs::write(&wav, b"someone else's WAV")?;
        }
        Ok(())
    });
    assert_eq!(fs::read(&wav).unwrap(), b"someone else's WAV");
    assert_eq!(fs::read(cut.take.join("audio-001.flac")).unwrap(), old);
}

#[test]
fn an_older_queued_plan_save_cannot_rewind_a_newer_success() {
    let (cut, mut r) = Cut::streamed("out-of-order");
    r.write(&block(6, 0.2)).unwrap();
    let old = cut.pending(&mut r);
    r.write(&block(7, -0.3)).unwrap();
    cut.save(&mut r);
    let latest = cut.bytes();
    assert!(old.write().is_err());
    assert!(cut.bytes() == latest);
    drop(r);
    let (r, _) = cut.reopen(&cut.library(), 90).unwrap();
    assert_eq!(r.duration_s(), 7.0);
}

#[test]
fn a_foreign_replacement_of_a_growing_hour_survives_install_and_rollback() {
    for point in [SaveStep::Install, SaveStep::Restore] {
        let (cut, mut r) = Cut::streamed("exchange-during-update");
        r.write(&block(6, 0.2)).unwrap();
        let wav = cut.take.join("audio-001.wav");
        let before = cut.read();
        let result = cut.pending(&mut r).write_using(|step, to| {
            if step == point && to == wav {
                if to.exists() {
                    fs::rename(to, cut.root.join("aside.wav"))?;
                }
                fs::write(to, b"another recording")?;
            }
            if point == SaveStep::Restore
                && step == SaveStep::Install
                && to == cut.take.join(take::RECORD)
            {
                return Err(io::Error::other("simulated install failure"));
            }
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&wav).unwrap(), b"another recording");
        assert_eq!(cut.read(), before);
    }
}

#[test]
fn save_as_keeps_the_watch_checkpoint_and_streams_into_the_new_copy() {
    let (cut, mut r) = Cut::streamed("save-as");
    let watch = cut.bytes();
    let parent = cut.root.join("another");
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let copy = r
        .begin_save(&parent, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&copy);
    let new = copy.dir.clone();
    drop(copy);
    r.write(&block(6, -0.4)).unwrap();
    let next = r
        .begin_stream_save(&parent, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(next.dir, new);
    r.note_saved(&next);
    assert!(cut.bytes() == watch);
    assert_eq!(sound_on_disk_s(&new), Some(6.0));
    let record: serde_json::Value =
        serde_json::from_slice(&fs::read(new.join(take::RECORD)).unwrap()).unwrap();
    assert_eq!(record["plan_checkpoint"]["frame"], 48000);
}

#[test]
fn editing_the_same_hour_in_place_is_not_a_plan_save() {
    let (cut, mut r) = Cut::streamed("in-place-edit");
    let wav = cut.take.join("audio-001.wav");
    let mut bytes = fs::read(&wav).unwrap();
    bytes[SNAPSHOT_HEAD as usize + 1] ^= 127;
    fs::write(&wav, &bytes).unwrap();
    // Make the timestamp different even on a coarse file system.
    File::options()
        .write(true)
        .open(&wav)
        .unwrap()
        .set_modified(at(1))
        .unwrap();
    r.write(&block(6, 0.2)).unwrap();
    assert!(cut.pending(&mut r).write().is_err());
    assert!(fs::read(wav).unwrap() == bytes);
}

#[test]
fn a_failed_save_as_leaves_the_watch_stream_in_charge() {
    let (cut, mut r) = Cut::streamed("failed-switch");
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let failed = r
        .begin_save(&cut.root.join("other"), "", None, &files)
        .unwrap()
        .write_using(|step, _| {
            if step == SaveStep::Install {
                return Err(io::Error::other("failed save as"));
            }
            Ok(())
        });
    assert!(failed.is_err());
    assert!(in_use(&cut.take));
    r.write(&block(6, -0.4)).unwrap();
    cut.save(&mut r);
    assert_eq!(cut.read()["plan_checkpoint"]["frame"], 48000);
}

#[test]
fn a_run_down_stopped_after_save_as_finishes_in_its_original_watch() {
    for already_closed in [false, true] {
        let (cut, mut r) = Cut::streamed("stop-after-save-as");
        if already_closed {
            r.pause().unwrap();
            r.write(&block(21, 0.5)).unwrap();
            cut.save(&mut r);
        }
        let watch = cut.take.parent().unwrap();
        let other = cut.root.join("extra-copy");
        let files = [(take::MANIFEST, cut.manifest.as_bytes())];
        let saved = r
            .begin_save(&other, "", None, &files)
            .unwrap()
            .write()
            .unwrap();
        r.note_saved(&saved);
        r.write(&block(22, -0.3)).unwrap();
        let streamed = r
            .begin_stream_save(&other, "", None, &files)
            .unwrap()
            .write()
            .unwrap();
        r.note_saved(&streamed);
        r.pause().unwrap();
        assert_eq!(r.claim_first_copy(watch, "Weekend").unwrap(), cut.take);
        let finished = r
            .begin_save(watch, "", None, &files)
            .unwrap()
            .write()
            .unwrap();
        r.note_saved(&finished);
        assert_eq!(finished.dir, cut.take);
        assert!(!cut.take.join("audio-001.wav").exists());
        assert!(cut.take.join("audio-001.flac").is_file());
        assert!(!cut.take.join("audio-002.wav").exists());
        assert_eq!(
            sound_on_disk_s(&cut.take),
            Some(if already_closed { 7.0 } else { 6.0 })
        );
        assert!(cut.read().get("plan_checkpoint").is_none());
        assert!(!in_use(&cut.take));
        assert!(!in_use(&saved.dir));
    }
}

#[test]
fn save_as_into_the_same_watch_keeps_the_open_hour_streaming() {
    let (cut, mut r) = Cut::streamed("same-place");
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let saved = r
        .begin_save(cut.take.parent().unwrap(), "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&saved);
    r.write(&block(6, -0.4)).unwrap();
    cut.save(&mut r);
    assert!(in_use(&cut.take));
    assert_eq!(cut.read()["plan_checkpoint"]["frame"], 48000);
}

#[test]
fn a_failed_stop_after_save_as_keeps_both_copies_claimed_for_retry() {
    let (cut, mut r) = Cut::streamed("failed-stop");
    let watch = cut.take.parent().unwrap();
    let other = cut.root.join("extra-copy");
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let saved = r
        .begin_save(&other, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&saved);
    assert!(in_use(&cut.take));
    assert!(in_use(&saved.dir));
    r.write(&block(6, 0.1)).unwrap();
    r.pause().unwrap();
    let before = cut.bytes();
    let failed = r
        .begin_save(watch, "", None, &files)
        .unwrap()
        .write_using(|step, to| {
            if step == SaveStep::Install && to == cut.take.join(take::RECORD) {
                return Err(io::Error::other("failed stop"));
            }
            Ok(())
        });
    assert!(failed.is_err());
    assert!(cut.bytes() == before);
    assert!(in_use(&cut.take));
    assert!(in_use(&saved.dir));
    let finished = r
        .begin_save(watch, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&finished);
    assert!(!in_use(&cut.take));
    assert!(!in_use(&saved.dir));
}

#[test]
fn a_restarted_run_down_keeps_the_original_bytes_when_stop_returns_from_save_as() {
    let mut cut = Cut::new("restarted-stop");
    let wav = cut.take.join("audio-001.wav");
    let before = fs::read(&wav).unwrap();
    let mut r = cut.resume(80);
    r.write(&block(81, -0.5)).unwrap();
    cut.save(&mut r);
    let parent = cut.take.parent().unwrap();
    let other = cut.root.join("extra-copy");
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let saved = r
        .begin_save(&other, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&saved);
    assert!(in_use(&cut.take));
    r.write(&block(82, 0.2)).unwrap();
    r.pause().unwrap();
    let finished = r
        .begin_save(parent, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&finished);
    assert_eq!(finished.dir, cut.take);
    assert!(fs::read(wav).unwrap() == before);
    assert!(cut.take.join("audio-002.flac").is_file());
    assert!(!cut.take.join("audio-002.wav").exists());
    assert_eq!(sound_on_disk_s(&cut.take), Some(7.0));
    assert_eq!(cut.read()["plan_cuts"], serde_json::json!([40000]));
    assert!(!in_use(&cut.take));
    assert!(!in_use(&saved.dir));
}

#[test]
fn save_as_refuses_a_replaced_hour_held_only_in_the_watch() {
    let mut cut = Cut::new("foreign-source");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.2)).unwrap();
    let wav = cut.take.join("audio-001.wav");
    let other = cut.root.join("extra-copy");
    let foreign = exchange_hour(&wav, &cut.root.join("aside.wav"));
    let saved = r
        .begin_save(
            &other,
            "",
            None,
            &[(take::MANIFEST, cut.manifest.as_bytes())],
        )
        .and_then(PendingSave::write);
    assert!(saved.is_err());
    assert!(fs::read(wav).unwrap() == foreign);
    assert!(!other.join("Weekend").exists());
}

#[test]
fn stop_cannot_copy_a_replaced_flac_home_or_retire_the_watch_wav() {
    let (cut, mut r) = Cut::streamed("foreign-on-return");
    r.keep_saved_hours_in_copy();
    r.pause().unwrap();
    r.write(&block(21, 0.5)).unwrap();
    r.reap(true);
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let other = cut.root.join("extra-copy");
    let saved = r
        .begin_save(&other, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&saved);
    let flac = saved.dir.join("audio-001.flac");
    assert_eq!(r.segment_paths()[0], flac);
    let mut bytes = fs::read(&flac).unwrap();
    bytes[8] ^= 1;
    fs::rename(&flac, cut.root.join("original.flac")).unwrap();
    fs::write(&flac, &bytes).unwrap();
    r.pause().unwrap();
    let before = cut.bytes();
    let stopped = r
        .begin_save(cut.take.parent().unwrap(), "", None, &files)
        .and_then(PendingSave::write);
    assert!(stopped.is_err());
    assert!(cut.bytes() == before);
    assert_eq!(fs::read(flac).unwrap(), bytes);
}

#[cfg(unix)]
#[test]
fn save_as_refuses_a_replaced_source_folder_even_with_the_same_open_hour() {
    let mut cut = Cut::new("source-folder");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.2)).unwrap();
    let other = cut.root.join("extra-copy");
    let pending = r
        .begin_save(
            &other,
            "",
            None,
            &[(take::MANIFEST, cut.manifest.as_bytes())],
        )
        .unwrap();
    let old = cut.root.join("old");
    fs::rename(&cut.take, &old).unwrap();
    fs::create_dir(&cut.take).unwrap();
    for f in fs::read_dir(&old).unwrap() {
        let f = f.unwrap();
        fs::hard_link(f.path(), cut.take.join(f.file_name())).unwrap();
    }
    assert!(pending.write().is_err());
    assert!(!other.join("Weekend").exists());
}

#[test]
fn a_live_input_gap_keeps_save_as_streaming_until_an_actual_stop() {
    let (cut, mut r) = Cut::streamed("gap-save-as");
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let watch = cut.take.parent().unwrap();
    r.pause_here().unwrap();
    r.resume("test");
    let kept = r
        .begin_save(watch, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&kept);
    assert!(in_use(&cut.take));
    assert!(cut.read().get("plan_checkpoint").is_some());
    r.write(&block(10, 0.2)).unwrap();
    cut.save(&mut r);
    r.pause_here().unwrap();
    r.resume("test");
    r.pause().unwrap();
    let stopped = r
        .begin_save(watch, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&stopped);
    assert!(!in_use(&cut.take));
    assert!(cut.read().get("plan_checkpoint").is_none());
}

#[test]
fn restart_refuses_an_hour_replaced_while_a_later_hour_decodes() {
    let (cut, mut r) = Cut::streamed("decode-race");
    r.pause().unwrap();
    r.write(&block(21, -0.3)).unwrap();
    cut.save(&mut r);
    drop(r);
    let link = cut.run.link(0);
    let saved = restart::Saved::read(&cut.take, &link).unwrap();
    let claim = plan_copy::Claim::take(&cut.take, link, true).unwrap();
    let first = cut.take.join("audio-001.flac");
    let bytes = fs::read(&first).unwrap();
    let aside = cut.root.join("original.flac");
    let hours = saved.hours(&claim, |at| {
        if at.ends_with("audio-002.wav") {
            fs::rename(&first, &aside)?;
            fs::write(&first, &bytes)?;
        }
        Ok(())
    });
    assert!(aside.is_file());
    assert!(hours.is_err());
    assert_eq!(fs::read(first).unwrap(), bytes);
}

#[test]
fn putting_back_the_original_does_not_make_an_opened_foreign_hour_ours() {
    let mut cut = Cut::new("source-identity");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.2)).unwrap();
    let wav = cut.take.join("audio-001.wav");
    let aside = cut.root.join("aside.wav");
    let original = fs::read(&wav).unwrap();
    let other = cut.root.join("extra-copy");
    exchange_hour(&wav, &aside);
    let pending = r
        .begin_save(
            &other,
            "",
            None,
            &[(take::MANIFEST, cut.manifest.as_bytes())],
        )
        .unwrap();
    fs::rename(&wav, cut.root.join("away.wav")).unwrap();
    fs::rename(aside, &wav).unwrap();
    assert!(pending.write().is_err());
    assert!(fs::read(wav).unwrap() == original);
    assert!(!other.join("Weekend").exists());
}

#[test]
fn save_as_rechecks_the_source_after_staging() {
    let mut cut = Cut::new("while-staging");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.2)).unwrap();
    let wav = cut.take.join("audio-001.wav");
    let aside = cut.root.join("aside.wav");
    let other = cut.root.join("extra-copy");
    let mut foreign = Vec::new();
    let result = r
        .begin_save(
            &other,
            "",
            None,
            &[(take::MANIFEST, cut.manifest.as_bytes())],
        )
        .unwrap()
        .write_using(|step, to| {
            if step == SaveStep::Stage && to.ends_with(take::RECORD) {
                foreign = exchange_hour(&wav, &aside);
            }
            Ok(())
        });
    assert!(aside.is_file());
    assert!(result.is_err());
    assert!(fs::read(wav).unwrap() == foreign);
    assert!(!other.join("Weekend").exists());
}

// A closed FLAC of constant samples can be shorter than SNAPSHOT_HEAD.
fn exchange_closed_flac(path: &Path, aside: &Path) -> Vec<u8> {
    let mut bytes = fs::read(path).unwrap();
    bytes[8] ^= 1;
    fs::rename(path, aside).unwrap();
    fs::write(path, &bytes).unwrap();
    bytes
}

#[test]
fn a_plan_save_as_cannot_release_an_hour_exchanged_before_the_reply() {
    let (cut, mut r) = Cut::streamed("exchange-before-reply");
    r.keep_saved_hours_in_copy();
    r.pause().unwrap();
    r.write(&block(21, 0.5)).unwrap();
    r.reap(true);
    let live = r.dir().join("audio-001.flac");
    let original = fs::read(&live).unwrap();
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let saved = r
        .begin_save(&cut.root.join("extra-copy"), "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(saved.held_whole.len(), 1);
    let flac = saved.dir.join("audio-001.flac");
    let foreign = exchange_closed_flac(&flac, &cut.root.join("aside.flac"));
    r.note_saved(&saved);
    r.tidy().unwrap();
    assert!(live.is_file(), "lost the live hour before noting Save As");
    assert_eq!(r.segment_paths()[0], live);
    assert!(fs::read(live).unwrap() == original);
    assert!(fs::read(flac).unwrap() == foreign);
}

#[test]
fn stop_rechecks_the_saved_hour_when_the_last_reader_finishes() {
    let (cut, mut r) = Cut::streamed("exchange-during-reader");
    r.keep_saved_hours_in_copy();
    r.pause().unwrap();
    r.reap(true);
    let reader = std::sync::Arc::new(());
    r.hold_hours_for(&reader);
    let live = r.dir().join("audio-001.flac");
    let original = fs::read(&live).unwrap();
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let stopped = r
        .begin_save(cut.take.parent().unwrap(), "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(stopped.held_whole.len(), 1);
    r.note_saved(&stopped);
    drop(stopped);
    assert!(live.is_file());
    let flac = cut.take.join("audio-001.flac");
    let foreign = exchange_closed_flac(&flac, &cut.root.join("aside.flac"));
    drop(reader);
    r.tidy().unwrap();
    assert!(live.is_file(), "lost the live hour after the last reader");
    assert_eq!(r.segment_paths()[0], live);
    assert!(fs::read(live).unwrap() == original);
    assert!(fs::read(flac).unwrap() == foreign);
}

#[test]
fn a_restarted_hour_stays_in_the_watch_if_save_as_changed_before_the_reply() {
    let mut cut = Cut::new("retarget-before-reply");
    let mut r = cut.resume(80);
    r.write(&block(81, 0.2)).unwrap();
    let watch = cut.take.join("audio-001.wav");
    let original = fs::read(&watch).unwrap();
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let saved = r
        .begin_save(&cut.root.join("extra-copy"), "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    assert_eq!(saved.held_whole.len(), 1);
    let wav = saved.dir.join("audio-001.wav");
    let foreign = exchange_hour(&wav, &cut.root.join("aside.wav"));
    r.note_saved(&saved);
    assert_eq!(r.segment_paths()[0], watch);
    assert!(fs::read(watch).unwrap() == original);
    assert!(fs::read(wav).unwrap() == foreign);
}

#[test]
fn restart_cannot_validate_a_truncated_hour_by_decoding_a_temporary_copy() {
    let (cut, mut r) = Cut::streamed("temporary-decoder-input");
    r.pause().unwrap();
    r.write(&block(21, -0.3)).unwrap();
    cut.save(&mut r);
    drop(r);
    let link = cut.run.link(0);
    let saved = restart::Saved::read(&cut.take, &link).unwrap();
    let claim = plan_copy::Claim::take(&cut.take, link, true).unwrap();
    let first = cut.take.join("audio-001.flac");
    let bytes = fs::read(&first).unwrap();
    let short = &bytes[..bytes.len() / 2];
    fs::write(&first, short).unwrap();
    let aside = cut.root.join("truncated.flac");
    let mut exchanged = false;
    let hours = saved.hours(&claim, |at| {
        if at == first {
            fs::rename(&first, &aside)?;
            fs::write(&first, &bytes)?;
            exchanged = true;
        } else if at.ends_with("audio-002.wav") {
            fs::remove_file(&first)?;
            fs::rename(&aside, &first)?;
        }
        Ok(())
    });
    assert!(exchanged);
    assert!(hours.is_err(), "decoded a different file than the one kept");
    // A decoder of the held file can refuse the first hour immediately.
    let original = if aside.exists() { aside } else { first };
    assert!(fs::read(original).unwrap() == short);
}

#[test]
fn save_as_after_stop_refuses_a_replaced_hour_even_after_unlocking_the_watch() {
    let (cut, mut r) = Cut::streamed("exchange-after-stop");
    r.keep_saved_hours_in_copy();
    r.pause().unwrap();
    r.reap(true);
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let stopped = r
        .begin_save(cut.take.parent().unwrap(), "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&stopped);
    drop(stopped);
    assert!(!in_use(&cut.take));
    let flac = cut.take.join("audio-001.flac");
    assert_eq!(r.segment_paths()[0], flac);
    let foreign = exchange_closed_flac(&flac, &cut.root.join("aside.flac"));
    let other = cut.root.join("after-stop");
    let result = r
        .begin_save(&other, "", None, &files)
        .and_then(PendingSave::write);
    assert!(result.is_err(), "copied the exchanged hour after Stop");
    assert!(!r.hours_reachable());
    assert_ne!(r.segment_paths()[0], flac);
    assert!(fs::read(flac).unwrap() == foreign);
}

#[test]
fn save_as_after_stop_keeps_the_checked_recording_through_later_copies() {
    for swapped in [true, false] {
        let (cut, mut r) = Cut::streamed(if swapped {
            "exchange-saved-reply"
        } else {
            "exchange-saved-later"
        });
        r.keep_saved_hours_in_copy();
        r.pause().unwrap();
        r.reap(true);
        let files = [(take::MANIFEST, cut.manifest.as_bytes())];
        let stopped = r
            .begin_save(cut.take.parent().unwrap(), "", None, &files)
            .unwrap()
            .write()
            .unwrap();
        r.note_saved(&stopped);
        drop(stopped);
        assert!(!in_use(&cut.take));
        let watch = cut.take.join("audio-001.flac");
        let original = fs::read(&watch).unwrap();
        let saved = r
            .begin_save(&cut.root.join("extra-copy"), "", None, &files)
            .unwrap()
            .write()
            .unwrap();
        let flac = saved.dir.join("audio-001.flac");
        let aside = cut.root.join("aside.flac");
        if !swapped {
            r.note_saved(&saved);
            assert_eq!(r.segment_paths()[0], flac);
        }
        let foreign = exchange_closed_flac(&flac, &aside);
        let again = cut.root.join("save-once-more");
        if swapped {
            // The copy was exchanged before the app received its reply.
            r.note_saved(&saved);
            assert_eq!(r.segment_paths()[0], watch);
            let saved = r
                .begin_save(&again, "", None, &files)
                .unwrap()
                .write()
                .unwrap();
            assert!(fs::read(saved.dir.join("audio-001.flac")).unwrap() == original);
        } else {
            // The recorder had already adopted the verified copy.
            assert!(!r.hours_reachable());
            assert!(r
                .begin_save(&again, "", None, &files)
                .and_then(PendingSave::write)
                .is_err());
        }
        assert!(fs::read(watch).unwrap() == original);
        assert!(fs::read(flac).unwrap() == foreign);
    }
}

#[path = "restart_exchange_tests.rs"]
mod exchanges;
#[path = "restart_history_tests.rs"]
mod history;
