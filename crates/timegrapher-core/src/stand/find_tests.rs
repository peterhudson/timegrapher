//! Find: the microphone that hears a stand's moves, the margin it sets
//! from each microphone's own quiet sound, and "Couldn't tell".
//!
//! The sound is simulated: a ticking watch on each microphone with its own
//! noise, and a servo's move (a gear whine with a rough, band-wide buzz,
//! started and stopped in a few ms) added at a level per microphone.

use super::*;
use crate::synth::{self, Rng, SynthConfig};

const FS: u32 = 48_000;

/// A wiggle schedule like `stand wiggle`'s: 4 s quiet, then `wiggles`
/// out-and-back wiggles (each move 0.15 s, 0.5 s apart), then 2 s quiet.
fn schedule(wiggles: usize) -> (Vec<Range<f64>>, f64) {
    let mut t = 4.0;
    let mut moves = Vec::new();
    for _ in 0..2 * wiggles {
        moves.push(t..t + 0.15);
        t += 0.15 + 0.5;
    }
    (moves, t + 2.0)
}

/// A microphone's sound: a watch ticking (its own seed and rate) with a
/// servo's moves added `servo_db` over the watch's noise floor (None: it
/// hears nothing of them).
pub(in crate::stand) fn mic(
    seed: u64,
    moves: &[Range<f64>],
    len_s: f64,
    servo_db: Option<f64>,
) -> Audio {
    let mut a = synth::generate(
        &SynthConfig {
            sample_rate: FS,
            duration_s: len_s,
            seed,
            rate_s_per_day: seed as f64,
            ..Default::default()
        },
        |_| 260.0,
        |_| 0.0,
    );
    if let Some(db) = servo_db {
        add_servo(&mut a, moves, db, seed);
    }
    a
}

/// The noise [`synth::generate`] adds, as a sample's RMS.
fn noise_rms() -> f64 {
    synth::noise_rms(SynthConfig::default().snr_db) * synth::SCALE
}

/// A servo's moves added to `a`, `db` over its noise RMS.
fn add_servo(a: &mut Audio, moves: &[Range<f64>], db: f64, seed: u64) {
    let fs = f64::from(a.sample_rate);
    let level = noise_rms() * 10f64.powf(db / 20.0);
    let mut rng = Rng::new(seed ^ 0x5E4F);
    for m in moves {
        let (i0, i1) = ((m.start * fs) as usize, (m.end * fs) as usize);
        for i in i0..i1.min(a.samples.len()) {
            let t = (i - i0) as f64 / fs;
            let ramp = (t / 0.005)
                .min((m.end - m.start - t) / 0.005)
                .clamp(0.0, 1.0);
            let whine = (2.0 * std::f64::consts::PI * 1850.0 * t).sin()
                + 0.6 * (2.0 * std::f64::consts::PI * 2775.0 * t).sin();
            let buzz = rng.normal();
            a.samples[i] += (level * ramp * (0.5 * whine + buzz)) as f32;
        }
    }
}

/// A steady tone of `hz` added to `a` over each of `moves`, `db` over the
/// noise RMS: a thump on the desk, say.
fn add_tone(a: &mut Audio, moves: &[Range<f64>], hz: f64, db: f64) {
    let fs = f64::from(a.sample_rate);
    let level = noise_rms() * 10f64.powf(db / 20.0);
    for m in moves {
        let (i0, i1) = ((m.start * fs) as usize, (m.end * fs) as usize);
        for i in i0..i1.min(a.samples.len()) {
            let t = (i - i0) as f64 / fs;
            a.samples[i] += (level * (2.0 * std::f64::consts::PI * hz * t).sin()) as f32;
        }
    }
}

/// A knock: a short, loud, band-wide click at `t` on `a`.
fn knock(a: &mut Audio, t: f64, db: f64) {
    noise_burst(a, t, db, 0.06, 0.02);
}

/// A band-wide noise `len_s` long from `t`, falling with time constant
/// `decay_s`.
fn noise_burst(a: &mut Audio, t: f64, db: f64, len_s: f64, decay_s: f64) {
    let fs = f64::from(a.sample_rate);
    let level = noise_rms() * 10f64.powf(db / 20.0);
    let mut rng = Rng::new(77);
    let i0 = (t * fs) as usize;
    for k in 0..(len_s * fs) as usize {
        let decay = (-(k as f64) / fs / decay_s).exp();
        a.samples[i0 + k] += (level * decay * rng.normal()) as f32;
    }
}

fn paired(f: &Finding) -> Option<usize> {
    f.input()
}

/// The own microphone hears a wiggle about as check 1 found on the
/// reference stand (the median frame some 5 to 10 dB up between the
/// ticks); its neighbours, a metre off, hear nothing. Find pairs it,
/// wherever it is in the list.
#[test]
fn the_microphone_that_hears_the_moves_is_paired_wherever_it_is_listed() {
    let (moves, len) = schedule(4);
    for own in 0..3 {
        let sounds: Vec<Audio> = (0..3)
            .map(|i| mic(i as u64 + 1, &moves, len, (i == own).then_some(6.0)))
            .collect();
        let refs: Vec<&Audio> = sounds.iter().collect();
        let heard = hear(&refs, &moves).unwrap();
        let rise = heard[own].rise_db;
        assert!((4.0..=12.0).contains(&rise), "own rise {rise:.1} dB");
        let f = decide(&heard);
        assert_eq!(paired(&f), Some(own), "{f:?}");
        assert_eq!(find(&refs, &moves), f);
        let Finding::Paired(p) = f else {
            unreachable!()
        };
        let next = p.next.unwrap();
        assert_ne!(next.input, own);
        assert!(p.rise_db - next.rise_db > next.margin_db);
    }
}

/// One microphone alone is paired when it hears the moves, with no next.
#[test]
fn a_lone_microphone_is_paired_when_it_hears_the_moves() {
    let (moves, len) = schedule(4);
    let a = mic(3, &moves, len, Some(6.0));
    let f = find(&[&a], &moves);
    let Finding::Paired(p) = f else {
        panic!("{f:?}")
    };
    assert_eq!((p.input, p.next), (0, None));
}

/// Nobody hears the stand (it is on no free microphone): "Couldn't
/// tell", even for a lone microphone, never the loudest by chance.
#[test]
fn moves_no_microphone_hears_couldnt_tell() {
    let (moves, len) = schedule(4);
    let a = mic(1, &moves, len, None);
    let b = mic(2, &moves, len, None);
    assert_eq!(paired(&find(&[&a, &b], &moves)), None);
    let lone = find(&[&a], &moves);
    assert!(
        matches!(lone, Finding::CouldntTell(Doubt::NotHeard { input: 0, .. })),
        "{lone:?}"
    );
}

/// Two microphones hear the moves alike (both stands' mics on one
/// cradle, say): "Couldn't tell", never the one a hair louder.
#[test]
fn two_microphones_hearing_the_moves_alike_couldnt_tell() {
    let (moves, len) = schedule(4);
    for (sa, sb) in [(6.0, 6.0), (6.0, 5.5), (8.0, 7.0)] {
        let a = mic(1, &moves, len, Some(sa));
        let b = mic(2, &moves, len, Some(sb));
        let f = find(&[&a, &b], &moves);
        assert_eq!(paired(&f), None, "{sa} vs {sb}: {f:?}");
    }
}

/// Below the margin "Couldn't tell", above it paired: as the neighbour
/// hears less of the moves, Find goes from one to the other, and once
/// paired it stays paired.
#[test]
fn a_neighbour_hearing_less_and_less_goes_from_couldnt_tell_to_paired() {
    let (moves, len) = schedule(4);
    let own = mic(1, &moves, len, Some(8.0));
    let results: Vec<Option<usize>> = [8.0, 6.0, 4.0, 2.0, 0.0, -4.0, -12.0]
        .iter()
        .map(|&db| {
            let n = mic(2, &moves, len, Some(db));
            paired(&find(&[&own, &n], &moves))
        })
        .collect();
    assert_eq!(results[0], None, "{results:?}");
    assert_eq!(*results.last().unwrap(), Some(0), "{results:?}");
    let first = results.iter().position(|r| r.is_some()).unwrap();
    assert!(
        results[first..].iter().all(|r| *r == Some(0)),
        "{results:?}"
    );
}

/// The margin is set from each microphone's own quiet sound: the same
/// moves, heard alike on the own microphone, are paired past a steady
/// neighbour but not past one whose quiet sound keeps jumping (knocks on
/// its bench), because there a rise that size is chance.
#[test]
fn the_margin_grows_with_how_much_a_microphones_quiet_sound_wanders() {
    let (moves, len) = schedule(4);
    let own = mic(1, &moves, len, Some(3.0));
    let steady = mic(2, &moves, len, None);
    let f = find(&[&own, &steady], &moves);
    assert_eq!(paired(&f), Some(0), "{f:?}");

    let mut busy = steady.clone();
    let mut rng = Rng::new(9);
    let mut t = 0.3;
    while t < len - 0.5 {
        knock(&mut busy, t, 22.0);
        t += 0.08 + 0.25 * rng.next_f64();
    }
    let calm = hear(&[&own, &steady], &moves).unwrap();
    let wild = hear(&[&own, &busy], &moves).unwrap();
    assert!(wild[1].chance_db > calm[1].chance_db + 1.0, "{wild:?}");
    let f = decide(&wild);
    assert_eq!(paired(&f), None, "{f:?}");
}

/// A knock on a neighbour during one move never pairs the neighbour: a
/// short one is lost in the move's median, and a noise that fills the
/// whole move (a cough, a chair) makes the neighbour louder on that move,
/// so Find couldn't tell rather than pair on one move.
#[test]
fn a_knock_on_a_neighbour_during_one_move_never_pairs_it() {
    let (moves, len) = schedule(4);
    let own = mic(1, &moves, len, Some(6.0));
    let quiet = mic(2, &moves, len, None);
    let mut n = quiet.clone();
    knock(&mut n, moves[3].start + 0.02, 30.0);
    let f = find(&[&own, &n], &moves);
    assert_eq!(paired(&f), Some(0), "{f:?}");

    let mut n = quiet.clone();
    noise_burst(&mut n, moves[3].start - 0.05, 30.0, 0.3, 1.0);
    let f = find(&[&own, &n], &moves);
    assert_eq!(
        f,
        Finding::CouldntTell(Doubt::NotLoudestEveryMove {
            input: 0,
            other: 1,
            moves_lost: 1
        })
    );
}

/// A microphone's rise is the median of its moves': a noise filling one
/// move moves it hardly at all.
#[test]
fn a_microphones_rise_is_the_median_of_its_moves() {
    let (moves, len) = schedule(4);
    let own = mic(1, &moves, len, Some(6.0));
    let mut loud = own.clone();
    noise_burst(&mut loud, moves[3].start - 0.05, 30.0, 0.3, 1.0);
    let calm = hear(&[&own], &moves).unwrap();
    let one = hear(&[&loud], &moves).unwrap();
    assert!(one[0].rises_db[3] > calm[0].rises_db[3] + 10.0, "{one:?}");
    assert!(
        (one[0].rise_db - calm[0].rise_db).abs() < 0.5,
        "{one:?} {calm:?}"
    );
}

/// A quiet stretch that falls below the floor counts toward the chance as
/// much as one that rises above it (the chance is the largest rise in
/// size): a microphone whose sound dips for a while before the moves (a
/// fan stopping, or a capture dropout of digital zeros) can't be told
/// from, so Find couldn't tell rather than pair on it (Vernon 296).
#[test]
fn a_quiet_stretch_below_the_floor_counts_toward_the_chance() {
    let (moves, len) = schedule(4);
    let own = mic(1, &moves, len, Some(6.0));
    assert_eq!(paired(&find(&[&own], &moves)), Some(0));
    let dip = (f64::from(FS) as usize)..(f64::from(FS) * 1.5) as usize;
    for gain in [0.05f32, 0.0] {
        let mut dipped = own.clone();
        dipped.samples[dip.clone()]
            .iter_mut()
            .for_each(|v| *v *= gain);
        let calm = hear(&[&own], &moves).unwrap();
        let low = hear(&[&dipped], &moves).unwrap();
        assert!(
            low[0].chance_db > calm[0].chance_db + 20.0,
            "{gain}: {low:?}"
        );
        let f = find(&[&dipped], &moves);
        assert!(
            matches!(f, Finding::CouldntTell(Doubt::NotHeard { input: 0, .. })),
            "{gain}: {f:?}"
        );
    }
}

/// Only 1-4 kHz counts: a low thump the neighbour hears on every move,
/// far louder than the servo on the own microphone, never pairs the
/// neighbour (Vernon 296).
#[test]
fn a_low_thump_on_a_neighbour_is_out_of_the_band() {
    let (moves, len) = schedule(4);
    let own = mic(1, &moves, len, Some(6.0));
    let mut n = mic(2, &moves, len, None);
    add_tone(&mut n, &moves, 150.0, 20.0 * 30f64.log10());
    assert_eq!(paired(&find(&[&own, &n], &moves)), Some(0));
}

/// A pop where the capture opens is left out with the sound's first
/// frames: it moves neither a microphone's chance nor the finding
/// (Vernon 296).
#[test]
fn a_pop_as_the_sound_starts_changes_nothing() {
    let (moves, len) = schedule(4);
    let own = mic(1, &moves, len, Some(6.0));
    let n = mic(2, &moves, len, None);
    let mut popped = n.clone();
    knock(&mut popped, 0.0, 40.0);
    let calm = hear(&[&own, &n], &moves).unwrap();
    let pop = hear(&[&own, &popped], &moves).unwrap();
    assert!(
        (pop[1].chance_db - calm[1].chance_db).abs() < 0.1,
        "{pop:?} {calm:?}"
    );
    assert_eq!(decide(&pop), decide(&calm));
}

/// The quiet sound is cut into windows as long as a move, end to end, not
/// slid along it: `schedule(4)`'s sound gives 28 (moves of 3 frames; 3.55
/// s of quiet before them and 1.65 s after, less the guard and edges).
#[test]
fn the_quiet_sound_is_cut_into_windows_not_slid() {
    let (moves, len) = schedule(4);
    let own = mic(1, &moves, len, Some(6.0));
    assert_eq!(hear(&[&own], &moves).unwrap()[0].quiet_windows, 28);
}

/// The floor comes from the quiet frames only: with long moves filling
/// most of the sound, it stays where the same microphone's is with no
/// servo at all (Vernon 296).
#[test]
fn the_floor_comes_from_the_quiet_frames_only() {
    let mut t = 3.6;
    let moves: Vec<Range<f64>> = (0..16)
        .map(|_| {
            let m = t..t + 0.6;
            t += 0.6 + 0.4;
            m
        })
        .collect();
    let len = t + 3.6;
    let loud = mic(1, &moves, len, Some(6.0));
    let none = mic(1, &moves, len, None);
    let with = hear(&[&loud], &moves).unwrap();
    let without = hear(&[&none], &moves).unwrap();
    assert!(with[0].quiet_windows >= MIN_QUIET_WINDOWS, "{with:?}");
    assert!(
        (with[0].floor_db - without[0].floor_db).abs() < 0.5,
        "{with:?} {without:?}"
    );
}

/// Too little to decide on: no microphone, too few moves inside the
/// sound, too little quiet sound to set a chance.
#[test]
fn too_little_to_decide_on_couldnt_tell_and_says_what_was_short() {
    let (moves, len) = schedule(4);
    let a = mic(1, &moves, len, Some(6.0));
    assert_eq!(find(&[], &moves), Finding::CouldntTell(Doubt::NoMicrophone));
    assert_eq!(
        find(&[&a], &moves[..5]),
        Finding::CouldntTell(Doubt::TooFewMoves { moves: 5 })
    );
    // Moves past the end of the sound don't count.
    let late: Vec<Range<f64>> = moves.iter().map(|m| m.start + 20.0..m.end + 20.0).collect();
    let mut some = moves[..5].to_vec();
    some.extend(late);
    assert_eq!(
        find(&[&a], &some),
        Finding::CouldntTell(Doubt::TooFewMoves { moves: 5 })
    );
    // Moves from the very start leave no quiet before them, and a short
    // tail gives too few windows.
    let early: Vec<Range<f64>> = moves.iter().map(|m| m.start - 3.8..m.end - 3.8).collect();
    let short = Audio {
        samples: a.samples[..((early.last().unwrap().end + 0.9) * f64::from(FS)) as usize].to_vec(),
        sample_rate: FS,
    };
    let f = find(&[&short], &early);
    assert!(
        matches!(
            f,
            Finding::CouldntTell(Doubt::TooLittleQuiet { input: 0, .. })
        ),
        "{f:?}"
    );
}

fn h(rises: &[f64], chance: f64) -> Heard {
    let mut r = rises.to_vec();
    Heard {
        floor_db: -60.0,
        rise_db: median(&mut r),
        rises_db: rises.to_vec(),
        chance_db: chance,
        quiet_windows: 20,
    }
}

/// The rule's edges on given figures: heard means above its chance,
/// clear means more than both chances together, and loudest means on
/// every move. Equal is never enough.
#[test]
fn the_rules_edges_equal_is_never_enough() {
    let six = [6.0; 6];
    // Heard: rise 6 over chance 6 is not heard; over 5.9 it is.
    assert!(matches!(
        decide(&[h(&six, 6.0)]),
        Finding::CouldntTell(Doubt::NotHeard { input: 0, .. })
    ));
    assert_eq!(decide(&[h(&six, 5.9)]).input(), Some(0));
    // Clear: 6 against 3 with chances 1.5 + 1.5 is not clear; 1.4 is.
    let three = [3.0; 6];
    assert_eq!(
        decide(&[h(&three, 1.5), h(&six, 1.5)]),
        Finding::CouldntTell(Doubt::NoClearMargin {
            input: 1,
            next: 0,
            rise_db: 6.0,
            next_db: 3.0,
            margin_db: 3.0
        })
    );
    let f = decide(&[h(&three, 1.5), h(&six, 1.4)]);
    assert_eq!(
        f,
        Finding::Paired(Pairing {
            input: 1,
            rise_db: 6.0,
            chance_db: 1.4,
            next: Some(Next {
                input: 0,
                rise_db: 3.0,
                margin_db: 2.9
            })
        })
    );
    // Loudest on every move: one move tied is lost.
    let tied = [6.0, 3.0, 3.0, 3.0, 3.0, 3.0];
    assert_eq!(
        decide(&[h(&six, 0.1), h(&tied, 0.1)]),
        Finding::CouldntTell(Doubt::NotLoudestEveryMove {
            input: 0,
            other: 1,
            moves_lost: 1
        })
    );
    let mut lost = six;
    lost[2] = 3.0;
    assert_eq!(
        decide(&[h(&lost, 0.1), h(&three, 0.1)]),
        Finding::CouldntTell(Doubt::NotLoudestEveryMove {
            input: 0,
            other: 1,
            moves_lost: 1
        })
    );
    // One loud move can't carry the margin: the median of the moves.
    let one_loud = [6.0, 6.0, 6.0, 40.0, 6.0, 6.0];
    assert!(matches!(
        decide(&[h(&three, 1.5), h(&one_loud, 1.5)]),
        Finding::CouldntTell(Doubt::NoClearMargin { input: 1, .. })
    ));
    // The margin holds against every other microphone, not only the next
    // loudest: a quieter one whose quiet sound wanders more (Norm 206's
    // probe: 10/1, 5/1, 4.5/6 dB) can come within it.
    let wide = decide(&[h(&[10.0; 6], 1.0), h(&[5.0; 6], 1.0), h(&[4.5; 6], 6.0)]);
    assert_eq!(
        wide,
        Finding::CouldntTell(Doubt::NoClearMargin {
            input: 0,
            next: 2,
            rise_db: 10.0,
            next_db: 4.5,
            margin_db: 7.0
        })
    );
    // Paired, the next is the one that came nearest, not the loudest.
    let near = decide(&[h(&[10.0; 6], 1.0), h(&[5.0; 6], 1.0), h(&[4.5; 6], 3.0)]);
    let Finding::Paired(p) = near else {
        panic!("{near:?}")
    };
    assert_eq!(
        p.next,
        Some(Next {
            input: 2,
            rise_db: 4.5,
            margin_db: 4.0
        })
    );
    // The next is the loudest of the rest, not the first of them.
    let f = decide(&[h(&[1.0; 6], 0.5), h(&six, 0.5), h(&[5.5; 6], 0.5)]);
    assert!(
        matches!(
            f,
            Finding::CouldntTell(Doubt::NoClearMargin {
                input: 1,
                next: 2,
                ..
            })
        ),
        "{f:?}"
    );
}

/// The words: #3030's line when Find couldn't tell, and the log line.
#[test]
fn the_words_say_which_stand_and_the_log_line_gives_the_figures() {
    assert_eq!(
        couldnt_tell_text("Stand B"),
        "Couldn't tell which microphone hears Stand B. Use Wiggle."
    );
    let names = ["Mic 1", "Mic 2"];
    let f = decide(&[h(&[0.04; 6], 0.62), h(&[7.56; 6], 1.04)]);
    assert_eq!(
        Detail { finding: &f, names: &names }.to_string(),
        "Mic 2 hears it: the moves rose 7.6 dB over its floor (chance 1.0 dB); next Mic 1 0.0 dB, margin 1.7 dB"
    );
    let f = decide(&[h(&[3.0; 6], 1.5), h(&[6.0; 6], 1.5)]);
    assert_eq!(
        Detail {
            finding: &f,
            names: &names
        }
        .to_string(),
        "Mic 2 6.0 dB and Mic 1 3.0 dB are within the margin of 3.0 dB"
    );
}
