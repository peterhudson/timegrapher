use super::*;
use crate::power_reserve::cycle::Cycle;
use crate::power_reserve::{read_in, write, Heard, Pause};
use crate::session::Position;

/// A take's folder of its own, gone with it.
struct Take(std::path::PathBuf);

impl Take {
    fn new(tag: &str) -> Take {
        let dir = std::env::temp_dir().join(format!("tg-run-times-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Take(dir)
    }

    /// Its record, `breaks` (audio second, gap) in a take of `length_s`.
    fn lists(&self, length_s: f64, breaks: &[(f64, f64)]) {
        let breaks: Vec<_> = (breaks.iter())
            .map(|(a, g)| serde_json::json!({ "frame": a * 1000.0, "audio_s": a, "gap_s": g }))
            .map(|mut b| {
                b["frame"] = (b["frame"].as_f64().unwrap() as u64).into();
                b
            })
            .collect();
        let json = serde_json::json!({
            "sample_rate": 1000, "duration_s": length_s, "breaks": breaks });
        self.says(&json.to_string());
    }

    fn says(&self, text: &str) {
        std::fs::write(self.0.join(RECORD), text).unwrap();
    }

    /// `r` kept in it and read back, the file left as it was.
    fn read(&self, r: &Results) -> Result<Results, String> {
        write(&self.0, r).unwrap();
        let read = read_in(&self.0).map(Option::unwrap);
        let file = std::fs::read_to_string(self.0.join(super::super::FILE)).unwrap();
        assert_eq!(file, r.to_json());
        read
    }
}

impl Drop for Take {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A run heard to `last_s` with `pauses`, turned as `c` was, as the app
/// kept one before its file named its clock.
fn old(c: Option<&Cycle>, last_s: f64, ending: Ending, pauses: &[(f64, f64)]) -> Results {
    let heard = Heard {
        first_s: Some(1.0),
        last_s: Some(last_s),
        one_side: false,
        pauses: (pauses.iter())
            .map(|&(from_s, to_s)| Pause { from_s, to_s })
            .collect(),
        lost: Vec::new(),
        covered: Vec::new(),
        clear_s: None,
        hidden: Vec::new(),
    };
    let mut r = Results::of(&heard, ending, "", "DU", true, |s| s).unwrap();
    if let Some(c) = c {
        c.keep(&mut r);
    }
    r
}

/// Dial Up from 1 s, Dial Down from 69 s, Dial Up from 797 s: the run on
/// #3735, 5 s of Settle and 20 s measured, its clock running on through
/// the 40 s lost at 15 s and the 700 s at 43 s of its sound.
fn turned() -> Cycle {
    let mut c = Cycle::start(&[Position::CH, Position::CB], 5.0, 20.0, 1.0).unwrap();
    c.turned(68.0, 69.0);
    c.turned(796.0, 797.0);
    c
}

/// Each visit's arrival, measured start and end.
fn visits(r: &Results) -> Vec<(f64, f64, Option<f64>)> {
    (r.cycle.as_ref().unwrap().visits.iter())
        .map(|v| (v.from_s, v.measure_from_s, v.to_s))
        .collect()
}

/// The known answer on #3735, the file left as it was; one that says its
/// clock is never moved, so a run kept again isn't moved twice.
#[test]
fn a_turned_run_kept_before_is_placed_in_its_sound() {
    let take = Take::new("placed");
    let kept = old(Some(&turned()), 811.0, Ending::ByHand, &[]);
    assert_eq!(take.read(&kept).unwrap(), kept, "no record of its breaks");
    take.lists(71.0, &[]);
    let same = take.read(&kept).unwrap();
    assert_eq!(visits(&same), visits(&kept), "nothing lost");
    take.lists(71.0, &[(15.0, 40.0), (43.0, 700.0)]);
    let r = take.read(&kept).unwrap();
    assert_eq!((r.first_beat_s, r.last_beat_s), (1.0, 71.0));
    assert_eq!((r.run_s, r.times), (kept.run_s, Some(Times::Sound)));
    assert_eq!(
        visits(&r),
        [
            (1.0, 6.0, Some(28.0)),
            (29.0, 34.0, Some(56.0)),
            (57.0, 62.0, None)
        ]
    );
    assert_eq!(take.read(&r).unwrap(), r);
}

/// Sound lost before a turn that failed, and in the Settle after it
/// (#3714, Felix 88): the turn is kept where its sound is, and a file that
/// names its clock is read as it stands.
#[test]
fn a_turn_that_failed_after_a_loss_is_placed_in_its_sound() {
    let take = Take::new("failed");
    let mut c = turned();
    c.lost(825.0);
    // The stand stopped at 828 s: with 5 s of Settle, to 833 s.
    c.lost_at(828.0);
    let kept = old(Some(&c), 900.0, Ending::ByHand, &[]);
    let lost_s = |r: &Results| r.cycle.as_ref().unwrap().lost_s;
    assert_eq!(lost_s(&kept), Some((825.0, 833.0)));
    // 40 s and 700 s before it, then 3 s in its Settle, from 829 s.
    let breaks = [(15.0, 40.0), (43.0, 700.0), (89.0, 3.0)];
    take.lists(160.0, &breaks);
    let r = take.read(&kept).unwrap();
    assert_eq!(lost_s(&r), Some((85.0, 90.0)));
    assert_eq!(visits(&r)[2], (57.0, 62.0, Some(85.0)));
    assert_eq!(take.read(&r).unwrap(), r);
}

/// Sound lost before the first visit, in a Settle, in a turn and in what
/// the E-STOP held, each time inside a gap taken as the break's.
#[test]
fn a_loss_is_taken_out_wherever_it_fell() {
    let take = Take::new("where");
    // 10 s lost at 5 s, before the run; 20 s at 32 s, in a Settle.
    let mut c = Cycle::start(&[Position::CH, Position::CB], 30.0, 60.0, 40.0).unwrap();
    // 50 s lost at 102 s, in the turn.
    c.turned(131.0, 184.0);
    // 100 s lost at 140 s, held.
    c.hold(218.0);
    c.unhold(330.0);
    let kept = old(Some(&c), 400.0, Ending::ByHand, &[]);
    take.lists(
        220.0,
        &[(5.0, 10.0), (32.0, 20.0), (102.0, 50.0), (140.0, 100.0)],
    );
    let r = take.read(&kept).unwrap();
    // The first Settle ran out 8 s after the sound came back.
    assert_eq!(visits(&r)[0], (30.0, 40.0, Some(101.0)));
    assert_eq!(visits(&r)[1], (104.0, 134.0, None));
    let held = &r.cycle.as_ref().unwrap().visits[1].held;
    assert_eq!(held[..], [(138.0, 150.0)]);
}

/// A pause that was under 30 s of sound was the loss: it goes, with its
/// position; one of the watch stays.
#[test]
fn a_pause_that_was_lost_sound_is_no_stop() {
    let take = Take::new("pauses");
    let pauses = [(14.0, 56.0), (90.0, 120.0), (781.0, 825.0)];
    let mut c = turned();
    c.lost(900.0);
    let kept = old(Some(&c), 890.0, Ending::ByHand, &pauses);
    take.lists(200.0, &[(15.0, 40.0), (90.0, 700.0)]);
    let r = take.read(&kept).unwrap();
    let left: Vec<_> = r.pauses.iter().map(|p| (p.from_s, p.to_s)).collect();
    assert_eq!(left, [(50.0, 80.0)]);
    let positions = &r.cycle.as_ref().unwrap().pause_positions;
    assert_eq!(positions[..], [Some("DD".to_string())]);
}

/// Where a turned run can't be placed it is refused in words: its record
/// can't be read, or lists a break with no place or no length, or so many
/// short ones that they come to more than its Settle.
#[test]
fn a_run_that_cant_be_placed_is_refused_in_words() {
    let take = Take::new("refused");
    let kept = old(Some(&turned()), 811.0, Ending::ByHand, &[]);
    let one = old(None, 811.0, Ending::Stopped, &[(100.0, 200.0)]);
    let no_place = r#"{"sample_rate": 1000, "breaks": [{"gap_s": 40.0}]}"#;
    let no_length = r#"{"sample_rate": 1000, "breaks": [{"frame": 40, "gap_s": null}]}"#;
    let said = "This take's Power Reserve results can't be read: \
                session.json, which says where sound was lost, ";
    for (text, why) in [
        ("{", "can't be read"),
        (no_place, "lists a break with no place or no length"),
        (no_length, "lists a break with no place or no length"),
    ] {
        take.says(text);
        assert_eq!(take.read(&kept).unwrap_err(), format!("{said}{why}"));
        // In one position nothing rests on it.
        assert_eq!(take.read(&one).unwrap(), one);
    }
    let glitches = |n: usize| -> Vec<(f64, f64)> { (0..n).map(|i| (i as f64, 0.25)).collect() };
    take.lists(811.0, &glitches(20));
    assert!(take.read(&kept).is_ok(), "5 s, its Settle");
    take.lists(811.0, &glitches(21));
    assert_eq!(
        take.read(&kept).unwrap_err(),
        format!("{said}lists too many short breaks to place its positions")
    );
    // One said to be shorter than none takes nothing off them.
    let mut less = glitches(21);
    less.push((30.0, -1.0));
    take.lists(811.0, &less);
    assert!(take.read(&kept).is_err());
    // Once the last visit is being measured, they move no visit.
    let late: Vec<_> = (0..21)
        .map(|i| (803.0 + 0.3 * f64::from(i), 0.25))
        .collect();
    take.lists(811.0, &late);
    let r = take.read(&kept).unwrap();
    assert_eq!(visits(&r), visits(&kept));
}

/// Ten minutes of sound lost ended a run as stopped: read again, it says
/// the stop isn't confirmed, in one position too. Ten minutes heard with
/// no beat stay a stop, whatever was lost before or in them.
#[test]
fn a_stop_that_was_lost_sound_is_not_confirmed() {
    let take = Take::new("stop");
    let runs = [
        old(Some(&turned()), 811.0, Ending::Stopped, &[]),
        old(None, 811.0, Ending::Stopped, &[]),
    ];
    assert!(runs[0].cycle.as_ref().unwrap().stopped_in.is_some());
    for kept in &runs {
        let ending = |length_s: f64, breaks: &[(f64, f64)]| {
            take.lists(length_s, breaks);
            let r = take.read(kept).unwrap();
            let named = r.cycle.as_ref().is_some_and(|c| c.stopped_in.is_some());
            assert_eq!(named, r.cycle.is_some() && r.ending == Ending::Stopped);
            r.ending
        };
        let lost = (812.0, 605.0);
        assert_eq!(ending(820.0, &[lost]), Ending::StopNotConfirmed);
        assert_eq!(ending(1415.0, &[lost]), Ending::Stopped, "heard silent");
        assert_eq!(ending(1411.0, &[(15.0, 40.0)]), Ending::Stopped);
        assert_eq!(ending(820.0, &[]), Ending::Stopped, "nothing lost");
    }
    // By hand is by hand.
    take.lists(820.0, &[(812.0, 605.0)]);
    let by_hand = old(Some(&turned()), 811.0, Ending::ByHand, &[]);
    assert_eq!(take.read(&by_hand).unwrap().ending, Ending::ByHand);
}

/// The masks its hours were read with are kept in the sound's seconds too, as
/// the take's session file has them, or a take with sound lost before a mask
/// would seem to have another one now (#4342).
#[test]
fn the_masks_its_hours_were_read_with_move_with_its_times() {
    let mut r = old(None, 200.0, Ending::ByHand, &[]);
    r.read_at = Some(super::super::ReadAt {
        lift_deg: 52.0,
        escapement: Default::default(),
        masked: vec![(20.0, 30.0), (100.0, 120.0)],
    });
    let lost_40 = |t: f64| if t > 60.0 { t - 40.0 } else { t };
    let moved = r.on_sound(lost_40).on_sound(lost_40);
    let at = moved.read_at.unwrap();
    assert_eq!(at.masked, [(20.0, 30.0), (60.0, 80.0)]);
    // So are the silences noise covers (#4777).
    let mut r = old(Some(&turned()), 811.0, Ending::ByHand, &[]);
    let hidden = |from_s, to_s| vec![Pause { from_s, to_s }];
    r.cycle.as_mut().unwrap().hidden = hidden(20.0, 100.0);
    let moved = r.on_sound(lost_40).cycle.unwrap();
    assert_eq!(moved.hidden, hidden(20.0, 60.0));
}

/// #4513: a run kept before its silence was is given it from its take where
/// nothing was lost; else its sentence says only how the test ended.
#[test]
fn a_run_kept_before_says_its_silence_only_where_its_take_gives_it() {
    let take = Take::new("silence");
    let kept = old(None, 70.0, Ending::ByHand, &[]);
    let says = || take.read(&kept).unwrap().ending_text();
    assert_eq!(says(), "Stopped by hand", "no record of its length");
    take.lists(75.0, &[]);
    assert_eq!(says(), "Stopped by hand while the watch still ran");
    take.lists(620.0, &[]);
    assert_eq!(
        says(),
        "Stopped by hand, with no beat heard for the last 9 min 10 s"
    );
    take.lists(620.0, &[(15.0, 40.0)]);
    assert_eq!(says(), "Stopped by hand", "sound lost");
    take.lists(620.0, &[]);
    let early = old(None, 70.0, Ending::StopNotConfirmed, &[]);
    assert_eq!(take.read(&early).unwrap().ending_text(), "Ended early");
}
