//! Restart must be supported by real samples, clock rows and file boundaries.
use super::*;
use serde_json::json;

fn checkpoint(cut: &Cut, frame: u64, end: SystemTime) {
    let c = &cut.read()["plan_checkpoint"];
    assert_eq!(c["frame"], frame);
    assert_eq!(c["at"], serde_json::to_value(end).unwrap());
}

#[test]
fn empty_blocks_do_not_move_the_checkpoint_or_consume_a_loss() {
    let mut cut = Cut::new("empty-clock");
    let mut r = cut.resume(15);
    r.write(&block(16, -0.5)).unwrap();
    let empty = |s| Block {
        at: at(s),
        samples: vec![],
    };
    r.write(&empty(30)).unwrap();
    cut.save(&mut r);
    checkpoint(&cut, 48000, at(16));
    r.sound_lost(1.0);
    r.write(&empty(17)).unwrap();
    r.write(&block(18, 0.25)).unwrap();
    cut.save(&mut r);
    checkpoint(&cut, 56000, at(18));
    drop(r);
    let (next, _) = cut.reopen(&cut.library(), 21).unwrap();
    assert_eq!(next.plan_cuts, [40000]);
    assert_eq!(next.breaks()[1].frame, 48000);
    assert_eq!(next.breaks()[1].gap_s, 1.0);
    assert_eq!(next.breaks()[1].segment, "audio-002.wav");
}

#[test]
fn a_block_predating_resume_or_going_backwards_never_advances_the_copy() {
    let mut cut = Cut::new("backwards");
    let mut r = cut.resume(15);
    let old = cut.bytes();
    for second in [8, 15] {
        assert!(r.write(&block(second, 0.1)).is_err());
        assert_eq!(r.last_block, Some((at(5), 40000)));
        assert!(r.breaks().is_empty());
        assert!(cut.bytes() == old);
    }
    r.write(&block(16, -0.5)).unwrap();
    cut.save(&mut r);
    let saved = cut.bytes();
    for second in [15, 16] {
        assert!(r.write(&block(second, 0.2)).is_err());
        assert_eq!(r.last_block, Some((at(16), 48000)));
        assert!(cut.bytes() == saved);
    }
    r.write(&block(17, 0.2)).unwrap();
    cut.save(&mut r);
    drop(r);
    checkpoint(&cut, 56000, at(17));
    assert_eq!(cut.reopen(&cut.library(), 30).unwrap().0.duration_s(), 7.0);
}

#[test]
fn two_interruptions_keep_the_actual_samples_and_count_leading_loss_once() {
    let mut cut = Cut::new("fractions");
    for (resume, ms, n, frame, level) in [
        (18, 19125, 6000, 46000, -0.5),
        (44, 44875, 1000, 47000, 0.25),
    ] {
        let mut r = cut.resume(resume);
        r.sound_lost(1.0);
        r.write(&Block {
            at: at(resume),
            samples: Vec::new(),
        })
        .unwrap();
        let end = at(0) + Duration::from_millis(ms);
        r.write(&Block {
            at: end,
            samples: vec![level; n],
        })
        .unwrap();
        cut.save(&mut r);
        checkpoint(&cut, frame, end);
    }
    let (r, _) = cut.reopen(&cut.library(), 60).unwrap();
    assert_eq!(r.plan_cuts, [40000, 46000]);
    assert_eq!(
        r.breaks()
            .iter()
            .map(|b| (b.frame, b.audio_s, b.gap_s))
            .collect::<Vec<_>>(),
        [(40000, 5.0, 13.375), (46000, 5.75, 25.625)]
    );
    let samples: Vec<i16> = r
        .segment_paths()
        .into_iter()
        .flat_map(|p| {
            hound::WavReader::open(p)
                .unwrap()
                .into_samples::<i16>()
                .map(Result::unwrap)
        })
        .collect();
    assert_eq!(samples.len(), 47000);
    assert!(samples[..40000].iter().all(|s| *s == 9830));
    assert!(samples[40000..46000].iter().all(|s| *s == -16384));
    assert!(samples[46000..].iter().all(|s| *s == 8192));
}

#[test]
fn late_delivery_changes_the_arrival_estimate_without_an_extra_loss() {
    let mut cut = Cut::new("delivery");
    let mut r = cut.resume(15);
    let mut b = block(16, -0.5);
    b.at += Duration::from_millis(125);
    r.write(&b).unwrap();
    r.write(&block(17, 0.25)).unwrap();
    cut.save(&mut r);
    drop(r);
    let (r, _) = cut.reopen(&cut.library(), 30).unwrap();
    assert_eq!(r.duration_s(), 7.0);
    assert_eq!(r.breaks().len(), 1);
    assert_eq!(r.breaks()[0].gap_s, 10.125);
}

#[test]
fn one_nanosecond_before_the_checkpoint_is_still_too_early() {
    let cut = Cut::new("future-ns");
    let l = cut.library();
    let earlier = at(5) - Duration::from_nanos(1);
    let unix = |time: SystemTime| time.duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    assert_eq!(unix(earlier), unix(at(5)));
    assert!(Recorder::restart_run_down(
        &l,
        &cut.run,
        &cut.root.join("live"),
        &input(),
        RATE,
        earlier
    )
    .is_err());
    assert!(cut.reopen(&l, 5).is_ok());
}

#[test]
fn restart_recounts_matching_takes_after_the_library_scan() {
    let cut = Cut::new("stale");
    let l = cut.library();
    let other = cut.take.with_file_name("duplicate");
    fs::create_dir(&other).unwrap();
    for (name, bytes) in cut.bytes() {
        fs::write(other.join(name), bytes).unwrap();
    }
    assert!(cut.reopen(&l, 10).is_err());
    fs::remove_dir_all(other).unwrap();
    assert!(cut.reopen(&l, 10).is_ok());
}

#[test]
fn stereo_eight_bit_frames_are_not_mono_sixteen_bit_samples() {
    let cut = Cut::new("stereo");
    let path = cut.take.join("audio-001.wav");
    let mut bytes = fs::read(&path).unwrap();
    bytes[22..24].copy_from_slice(&2u16.to_le_bytes());
    bytes[34..36].copy_from_slice(&8u16.to_le_bytes());
    fs::write(&path, &bytes).unwrap();
    assert_eq!(crate::audio::info(&path).unwrap().frames, Some(40000));
    assert!(cut.reopen(&cut.library(), 20).is_err());
    assert_eq!(fs::read(path).unwrap(), bytes);
}

#[test]
fn clean_flac_eof_cannot_hide_a_short_decode() {
    let (cut, mut r) = Cut::streamed("short-decode");
    r.pause().unwrap();
    r.reap(true);
    r.write(&block(8, 0.2)).unwrap();
    cut.save(&mut r);
    drop(r);
    let path = cut.take.join("audio-001.flac");
    let short = cut.root.join("short.wav");
    crate::audio::write_wav(
        &short,
        &crate::audio::Audio {
            sample_rate: RATE,
            samples: vec![0.3; 32000],
        },
    )
    .unwrap();
    crate::flac::encode_wav(&short, &path).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..4], b"fLaC");
    // Low 32 bits of STREAMINFO's 36-bit total sample count.
    bytes[22..26].copy_from_slice(&40000u32.to_be_bytes());
    fs::write(&path, bytes).unwrap();
    let mut decoded = 0;
    let info = crate::audio::stream(&path, 1024, |b| decoded += b.len()).unwrap();
    assert_eq!((info.frames, decoded), (Some(40000), 32000));
    assert!(cut.reopen(&cut.library(), 20).is_err());
}

fn damaged(cut: &Cut, field: &str, change: impl FnOnce(&mut serde_json::Value)) {
    let path = cut.take.join(take::RECORD);
    let old = fs::read(&path).unwrap();
    let mut record = cut.read();
    change(&mut record);
    fs::write(&path, serde_json::to_vec_pretty(&record).unwrap()).unwrap();
    let before = cut.bytes();
    assert!(cut.reopen(&cut.library(), 40).is_err(), "{field}");
    assert!(cut.bytes() == before);
    fs::write(path, old).unwrap();
}

#[test]
fn plan_cuts_must_be_unique_ordered_and_at_the_decoded_boundary() {
    let mut cut = Cut::new("displaced");
    for t in [15, 25] {
        let mut r = cut.resume(t);
        r.write(&block(t + 1, -0.5)).unwrap();
        cut.save(&mut r);
    }
    damaged(&cut, "inside first WAV", |m| {
        m["plan_cuts"][0] = json!(32000);
        m["breaks"][0]["frame"] = json!(32000);
        m["breaks"][0]["audio_s"] = json!(4.0);
    });
    damaged(&cut, "duplicate", |m| {
        m["plan_cuts"] = json!([40000, 40000, 48000])
    });
    damaged(&cut, "reversed", |m| m["plan_cuts"] = json!([48000, 40000]));
    damaged(&cut, "missing", |m| m["plan_cuts"] = json!([40000]));
    assert!(cut.reopen(&cut.library(), 40).is_ok());
}

#[test]
fn break_segment_time_and_gap_must_agree_with_the_clock() {
    let mut cut = Cut::new("bad-break");
    let mut r = cut.resume(15);
    r.write(&block(16, -0.5)).unwrap();
    cut.save(&mut r);
    drop(r);
    for (key, value) in [
        ("gap_s", json!(700.0)),
        ("gap_s", json!(9.0)),
        ("audio_s", json!(4.0)),
        ("segment", json!("audio-001.wav")),
        ("utc", json!(utc(at(12)))),
    ] {
        damaged(&cut, key, |m| m["breaks"][0][key] = value);
    }
    assert!(cut.reopen(&cut.library(), 30).is_ok());
}
