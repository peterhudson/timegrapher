//! Exchanges at save boundaries, with real files in a disposable watch.
use super::*;

fn exchange(path: &Path, aside: &Path) -> Vec<u8> {
    let mut data = fs::read(path).unwrap();
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    let index = 5000.min(data.len() - 1);
    data[index] ^= 127;
    fs::rename(path, aside).unwrap();
    fs::write(path, &data).unwrap();
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert_eq!(fs::metadata(path).unwrap().modified().unwrap(), modified);
    data
}

fn stream(cut: &Cut, r: &mut Recorder) -> io::Result<SavedCopy> {
    r.begin_stream_save(
        cut.take.parent().unwrap(),
        "",
        None,
        &[(take::MANIFEST, cut.manifest.as_bytes())],
    )?
    .write()
}

fn reopen_at(cut: &Cut, sec: u64, frames: u64) {
    let (r, _) = cut.reopen(&cut.library(), 99).unwrap();
    assert_eq!(r.last_block, Some((at(sec), frames)));
}

#[test]
fn queued_stream_refuses_unlisted_audio_on_both_sides_of_a_restart() {
    for resumed in [true, false] {
        let (mut cut, mut r) = Cut::streamed("extra");
        let sec = if resumed {
            drop(r);
            r = cut.resume(15);
            16
        } else {
            6
        };
        r.write(&block(sec, -0.5)).unwrap();
        let save = cut.pending(&mut r);
        let foreign = cut.take.join("audio-099.wav");
        fs::write(&foreign, b"another recording").unwrap();
        let old = cut.bytes();
        assert!(save.write().is_err());
        assert!(old == cut.bytes());
        fs::remove_file(foreign).unwrap();
        cut.save(&mut r);
        drop(r);
        reopen_at(&cut, sec, 48000);
    }
}

#[test]
fn a_growing_wav_with_the_same_length_and_mtime_still_needs_its_identity() {
    let (cut, mut r) = Cut::streamed("equal-mtime");
    r.write(&block(6, -0.5)).unwrap();
    let path = cut.take.join("audio-001.wav");
    let aside = cut.root.join("held");
    let foreign = exchange(&path, &aside);
    let before = cut.bytes();
    assert!(cut.pending(&mut r).write().is_err());
    assert!(cut.bytes() == before);
    assert!(fs::read(&path).unwrap() == foreign);
    fs::remove_file(&path).unwrap();
    fs::rename(aside, path).unwrap();
    cut.save(&mut r);
    drop(r);
    reopen_at(&cut, 6, 48000);
}

#[test]
fn a_live_writer_cannot_adopt_a_replacement_before_or_after_snapshot() {
    for queued in [false, true] {
        let (cut, mut r) = Cut::streamed("writer");
        r.write(&block(6, -0.5)).unwrap();
        r.flush().unwrap();
        let pending = queued.then(|| cut.pending(&mut r));
        let before = cut.bytes();
        let path = r.dir().join("audio-001.wav");
        let aside = cut.root.join("original");
        let foreign = exchange(&path, &aside);
        let result = match pending {
            Some(p) => p.write(),
            None => stream(&cut, &mut r),
        };
        assert!(result.is_err());
        assert!(fs::read(&path).unwrap() == foreign);
        assert!(cut.bytes() == before);
        fs::remove_file(&path).unwrap();
        fs::rename(aside, path).unwrap();
        cut.save(&mut r);
        drop(r);
        reopen_at(&cut, 6, 48000);
    }
}

fn exchanged_at_record(name: &str) {
    let (mut cut, mut r) = Cut::streamed("commit");
    let old = cut.bytes();
    let end = if name.ends_with(".flac") {
        r.pause().unwrap();
        r.reap(true);
        18
    } else {
        drop(r);
        r = cut.resume(15);
        16
    };
    r.write(&block(end, -0.5)).unwrap();
    let path = cut.take.join(name);
    let aside = cut.root.join("held");
    let mut foreign = None;
    let result = cut.pending(&mut r).write_using(|step, to| {
        if step == SaveStep::Install && to == cut.take.join(take::RECORD) {
            foreign = Some(exchange(&path, &aside));
        }
        Ok(())
    });
    assert!(foreign.is_some());
    assert!(result.is_err(), "{name}");
    assert!(fs::read(&path).unwrap() == foreign.unwrap());
    fs::remove_file(&path).unwrap();
    if name == "audio-001.wav" {
        fs::rename(aside, path).unwrap();
    }
    assert!(cut.bytes() == old);
    cut.save(&mut r);
    drop(r);
    reopen_at(&cut, end, 48000);
}

#[test]
fn a_new_wav_exchanged_at_checkpoint_commit_is_refused() {
    exchanged_at_record("audio-002.wav");
}
#[test]
fn a_retained_wav_exchanged_at_checkpoint_commit_is_refused() {
    exchanged_at_record("audio-001.wav");
}
#[test]
fn a_replaced_flac_cannot_retire_the_previous_wav() {
    exchanged_at_record("audio-001.flac");
}

#[test]
fn a_fresh_save_as_folder_is_held_before_install() {
    let (cut, mut r) = Cut::streamed("fresh-folder");
    let old = cut.bytes();
    let parent = cut.root.join("export");
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let pending = r.begin_save(&parent, "", None, &files).unwrap();
    let dir = pending.dest().to_owned();
    let foreign = b"another session";
    let result = pending.write_using(|step, to| {
        if step == SaveStep::Install && to == dir.join("audio-001.wav") {
            fs::rename(&dir, cut.root.join("moved"))?;
            fs::create_dir(&dir)?;
            fs::write(dir.join(take::RECORD), foreign)?;
        }
        Ok(())
    });
    assert!(result.is_err());
    assert_eq!(fs::read(dir.join(take::RECORD)).unwrap(), foreign);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    assert!(cut.bytes() == old);
    let copy = r
        .begin_save(&parent, "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    assert_ne!(copy.dir, dir);
    assert_eq!(fs::read(dir.join(take::RECORD)).unwrap(), foreign);
    drop(r);
    reopen_at(&cut, 5, 40000);
}

#[test]
fn a_foreign_record_after_backup_survives_install_and_rollback() {
    for fail in [true, false] {
        let (cut, mut r) = Cut::streamed("foreign-record");
        let old = cut.bytes();
        r.write(&block(6, -0.5)).unwrap();
        let path = cut.take.join(take::RECORD);
        let foreign = b"foreign session";
        let result = cut.pending(&mut r).write_using(|step, to| {
            if step == SaveStep::Install && to == path {
                assert!(!to.exists());
                fs::write(to, foreign)?;
                if fail {
                    return Err(io::Error::other("injected failure"));
                }
            }
            Ok(())
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&path).unwrap(), foreign);
        let backup = fs::read_dir(cut.take.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.path().join("backup").join(take::RECORD))
            .find(|p| p.is_file())
            .expect("prior record recoverable");
        fs::rename(&path, cut.root.join("foreign")).unwrap();
        fs::rename(backup, &path).unwrap();
        assert!(old == cut.bytes());
        drop(r);
        reopen_at(&cut, 5, 40000);
        let mut cut = cut;
        let mut retry = cut.resume(15);
        retry.write(&block(16, -0.5)).unwrap();
        cut.save(&mut retry);
        drop(retry);
        reopen_at(&cut, 16, 48000);
    }
}

#[test]
fn delayed_release_will_not_delete_a_replaced_live_flac() {
    let (cut, mut r) = Cut::streamed("reader");
    r.keep_saved_hours_in_copy();
    r.pause().unwrap();
    r.reap(true);
    let reader = std::sync::Arc::new(());
    r.hold_hours_for(&reader);
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let stopped = r
        .begin_save(cut.take.parent().unwrap(), "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&stopped);
    let old = cut.bytes();
    let path = r.dir().join("audio-001.flac");
    let foreign = exchange(&path, &cut.root.join("original"));
    drop(reader);
    r.tidy().unwrap();
    assert!(fs::read(path).unwrap() == foreign);
    assert!(cut.bytes() == old);
}

#[test]
fn no_links_partial_copy_rolls_back_then_two_interruptions_reopen() {
    let mut cut = Cut::new("partial-retry");
    let old = cut.bytes();
    let mut r = cut.resume(19);
    r.write(&block(20, -0.5)).unwrap();
    r.write(&block(21, 0.25)).unwrap();
    let mut partial = false;
    let result = cut.pending(&mut r).write_using(|step, to| {
        if step == SaveStep::Copy && to == cut.take.join("audio-002.wav") {
            assert_eq!(fs::metadata(to)?.len(), 4096);
            partial = true;
            return Err(io::Error::from(io::ErrorKind::StorageFull));
        }
        no_links(step, to)
    });
    assert!(partial && result.is_err());
    assert!(cut.bytes() == old);
    let saved = cut.pending(&mut r).write_using(no_links).unwrap();
    r.note_saved(&saved);
    drop(r);
    let first = cut.bytes();
    let mut r = cut.resume(49);
    r.write(&block(50, 0.5)).unwrap();
    cut.save(&mut r);
    drop(r);
    let (r, _) = cut.reopen(&cut.library(), 60).unwrap();
    assert_eq!(r.plan_cuts, [40000, 56000]);
    assert_eq!(r.last_block, Some((at(50), 64000)));
    assert_eq!((r.breaks()[0].gap_s, r.breaks()[1].gap_s), (14.0, 28.0));
    for n in ["audio-001.wav", "audio-002.wav"] {
        assert!(fs::read(cut.take.join(n)).unwrap() == first[std::ffi::OsStr::new(n)]);
    }
}

#[test]
fn delayed_release_needs_the_same_record_even_if_it_names_the_same_take() {
    let (cut, mut r) = Cut::streamed("metadata-after-stop");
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
    let path = cut.take.join(take::RECORD);
    let bytes = fs::read(&path).unwrap();
    fs::rename(&path, cut.root.join("original")).unwrap();
    fs::write(&path, &bytes).unwrap();
    drop(reader);
    r.tidy().unwrap();
    assert!(fs::read(live).unwrap() == original);
    assert!(fs::read(path).unwrap() == bytes);
}

#[test]
fn a_sync_exchange_undoes_wav_retirement_before_retry() {
    let (cut, mut r) = Cut::streamed("sync-swap");
    let old = cut.bytes();
    r.keep_saved_hours_in_copy();
    r.pause().unwrap();
    r.reap(true);
    r.write(&block(18, 0.5)).unwrap();
    let flac = cut.take.join("audio-001.flac");
    let mut foreign = None;
    let result = cut.pending(&mut r).write_using(|step, _| {
        if step == SaveStep::Sync {
            assert!(!cut.take.join("audio-001.wav").exists());
            foreign = Some(exchange(&flac, &cut.root.join("held")));
        }
        Ok(())
    });
    assert!(result.is_err());
    assert!(fs::read(&flac).unwrap() == foreign.unwrap());
    fs::rename(flac, cut.root.join("other")).unwrap();
    assert!(cut.bytes() == old);
    cut.save(&mut r);
    drop(r);
    reopen_at(&cut, 18, 48000);
}

#[test]
fn conversion_cannot_remove_an_exchanged_live_writer() {
    let (cut, mut r) = Cut::streamed("convert-exchange");
    let old = cut.bytes();
    let (send, recv) = std::sync::mpsc::channel();
    r.hold_flac = Some(recv);
    r.pause().unwrap();
    let wav = r.dir().join("audio-001.wav");
    let aside = cut.root.join("owned");
    let foreign = exchange(&wav, &aside);
    send.send(()).unwrap();
    r.reap(true);
    assert!(fs::read(&wav).unwrap() == foreign);
    assert!(stream(&cut, &mut r).is_err());
    assert!(cut.bytes() == old);
    fs::rename(&wav, cut.root.join("other")).unwrap();
    fs::rename(aside, &wav).unwrap();
    cut.save(&mut r);
    drop(r);
    reopen_at(&cut, 5, 40000);
}

#[test]
fn a_replaced_record_in_the_private_backup_survives_cleanup() {
    let (cut, mut r) = Cut::streamed("private-record");
    r.write(&block(6, 0.2)).unwrap();
    cut.save(&mut r);
    let record = fs::read_dir(cut.take.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|d| d.path().join("backup").join(take::RECORD))
        .find(|p| p.is_file())
        .unwrap();
    let foreign = exchange(&record, &cut.root.join("old-record"));
    drop(r);
    assert!(fs::read(record).unwrap() == foreign);
    reopen_at(&cut, 6, 48000);
}

#[test]
fn stop_retry_accepts_only_the_writers_own_conversion_during_snapshot() {
    for change in [
        "converted",
        "missing",
        "foreign WAV",
        "foreign FLAC",
        "foreign handle",
    ] {
        retry_during_conversion(change);
    }
}

fn retry_during_conversion(change: &str) {
    let (cut, mut r) = Cut::streamed("retry-conversion");
    let watch = cut.take.parent().unwrap();
    let files = [(take::MANIFEST, cut.manifest.as_bytes())];
    let other = r
        .begin_save(&cut.root.join("export"), "", None, &files)
        .unwrap()
        .write()
        .unwrap();
    r.note_saved(&other);
    r.write(&block(6, 0.1)).unwrap();
    let (send, recv) = std::sync::mpsc::channel();
    r.hold_flac = Some(recv);
    r.pause().unwrap();
    let old = cut.bytes();
    let mut injected = false;
    let failed = r
        .begin_save(watch, "", None, &files)
        .unwrap()
        .write_using(|step, to| {
            if step == SaveStep::Install && to == cut.take.join(take::RECORD) {
                injected = true;
                return Err(io::Error::other("failed stop"));
            }
            Ok(())
        });
    assert!(injected && failed.is_err() && old == cut.bytes());
    assert!(in_use(&cut.take) && in_use(&other.dir));
    let wav = r.dir().join("audio-001.wav");
    let flac = wav.with_extension("flac");
    let original = File::open(&wav).unwrap();
    let aside = cut.root.join("aside");
    let moved = cut.root.join("unrelated");
    let mut unrelated = None;
    if change == "foreign handle" {
        unrelated = Some(exchange(&wav, &aside));
    }
    let retry = r.begin_save_ending(watch, "", None, &files, SaveMode::Final, |rec| {
        match change {
            "missing" => fs::rename(&wav, &aside).unwrap(),
            "foreign WAV" => unrelated = Some(exchange(&wav, &aside)),
            "foreign handle" => {
                fs::rename(&wav, &moved).unwrap();
                fs::rename(&aside, &wav).unwrap();
            }
            _ => {}
        }
        send.send(()).unwrap();
        rec.reap(true);
        if change == "foreign FLAC" {
            unrelated = Some(exchange(&flac, &aside));
        }
    });
    let pending = if change == "converted" {
        assert!(flac.is_file() && !wav.exists());
        retry.unwrap()
    } else {
        assert!(retry.is_err(), "{change}");
        assert!(old == cut.bytes() && in_use(&cut.take) && in_use(&other.dir));
        let path = match change {
            "foreign FLAC" => &flac,
            "foreign handle" => &moved,
            _ => &wav,
        };
        if let Some(bytes) = unrelated {
            assert!(fs::read(path).unwrap() == bytes);
        }
        if change != "foreign handle" {
            if change != "missing" {
                fs::rename(path, &moved).unwrap();
            }
            fs::rename(&aside, path).unwrap();
        }
        r.begin_save(watch, "", None, &files).unwrap()
    };
    let done = pending.write().unwrap();
    assert!(in_use(&cut.take) && in_use(&other.dir));
    r.note_saved(&done);
    assert!(!in_use(&cut.take) && !in_use(&other.dir));
    let saved = cut.take.join("audio-001.flac");
    assert_eq!(crate::audio::info(&saved).unwrap().frames, Some(48000));
    assert!(crate::flac::same_samples_file(&original, &saved).unwrap());
}
