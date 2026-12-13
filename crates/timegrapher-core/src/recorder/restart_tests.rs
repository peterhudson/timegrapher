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
        cut.save(&mut r);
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
