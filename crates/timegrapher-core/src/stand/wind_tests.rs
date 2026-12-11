//! The follower's unwrap rule and the re-check (Norm 192 on #3099), on
//! their own: acceptance tests 1, 2, 5 and 6 of the ruling, and the rule's
//! edges.

use super::*;

const POLL: Duration = ARRIVAL_POLL;

/// The raw count `counts` counts from raw count `start`, round the turn.
fn raw_at(start: u16, counts: i64) -> u16 {
    (i64::from(start) + counts).rem_euclid(i64::from(COUNTS_PER_TURN)) as u16
}

/// Follow a hand turn of `deg` at `deg_per_s` from raw count `start`, read
/// every [`ARRIVAL_POLL`]; the follower and the counts it should have.
fn hand_turn(start: u16, deg: f64, deg_per_s: f64) -> (Follower, i64) {
    let mut f = Follower::start(start, Duration::ZERO);
    let total = whole_counts(deg) as i64;
    let per_read = deg_per_s * POLL.as_secs_f64();
    let reads = (deg.abs() / per_read).ceil() as u32;
    for n in 1..=reads {
        let done = (total as f64 * f64::from(n) / f64::from(reads)).round() as i64;
        let read = f.read(raw_at(start, done), POLL * n);
        assert!(matches!(read, Read::Followed(_)), "read {n}: {read:?}");
    }
    (f, i64::from(start) + total)
}

/// Acceptance 1: a hand turn of +540° at 700°/s, read every 20 ms and
/// crossing the seam, gives a cable wind of exactly +540°.
#[test]
fn a_hand_turn_of_540_degrees_across_the_seam_is_followed_to_the_count() {
    let (f, want) = hand_turn(3900, 540.0, 700.0);
    assert_eq!(f.counts(), want);
    assert_eq!(f.counts() - 3900, 6144, "540° is 6144 counts");
    assert_eq!(f.epoch(), 0, "followed throughout");
    // And back the other way, past the seam twice.
    let (f, want) = hand_turn(100, -540.0, 700.0);
    assert_eq!(f.counts(), want);
}

/// Acceptance 2: one bad reply implying more than the fastest turn is
/// dropped, and following goes on with no turn added.
#[test]
fn a_bad_reply_is_dropped_and_never_becomes_a_turn() {
    let mut f = Follower::start(2048, Duration::ZERO);
    assert_eq!(f.read(2058, POLL), Read::Followed(10));
    // 40° in 20 ms is 2000°/s: a garbled reply.
    let bad = raw_at(2058, whole_counts(40.0).into());
    assert_eq!(f.read(bad, POLL * 2), Read::Dropped);
    assert_eq!(f.counts(), 2058);
    assert_eq!(f.read(2070, POLL * 3), Read::Followed(12));
    assert_eq!(f.counts(), 2070);
    assert_eq!(f.epoch(), 0);
}

/// The bound grows with the time since the last good read, so a read after
/// a dropped one takes the whole way since.
#[test]
fn the_bound_is_from_the_last_good_read() {
    let mut f = Follower::start(0, Duration::ZERO);
    let step = whole_counts(20.0);
    // 20° in 20 ms: too fast (750°/s gives 15° and the 1° read-back).
    assert_eq!(f.read(step as u16, POLL), Read::Dropped);
    // The same 20° seen 40 ms after the last good read: 30° + 1° allowed.
    assert_eq!(f.read(step as u16, POLL * 2), Read::Followed(step));
}

/// A gap longer than [`FOLLOW_GAP_MAX`] starts following again, a new
/// epoch: the turns since say nothing of the counts before.
#[test]
fn a_gap_longer_than_the_most_starts_following_again() {
    let mut f = Follower::start(2048, Duration::ZERO);
    f.read(2100, POLL);
    let at = POLL + FOLLOW_GAP_MAX;
    assert_eq!(f.read(2110, at), Read::Followed(10), "just inside the gap");
    let later = at + FOLLOW_GAP_MAX + Duration::from_millis(1);
    assert!(f.lapsed(later));
    assert_eq!(f.read(2120, later), Read::Restarted);
    assert_eq!(f.epoch(), 1);
    assert_eq!(f.counts(), 2120, "counts start afresh");
    // Lost on purpose: lapsed at once.
    f.lose();
    assert!(f.lapsed(later));
    assert_eq!(f.read(2120, later), Read::Restarted);
    assert_eq!(f.epoch(), 2);
}

/// A laptop that slept with the port open (Felix 50 on #3118): the steady
/// clock says 20 ms, the wall clock an hour, so the servo was not
/// followed, and a full turn made meanwhile is never taken as no move. A
/// wall clock set back starts again too.
#[test]
fn a_sleep_the_steady_clock_missed_starts_following_again() {
    let mut f = Follower::start(2048, Duration::ZERO);
    let slept = Stamp {
        mono: POLL,
        wall: POLL + Duration::from_secs(3600),
    };
    assert!(f.lapsed(slept));
    assert_eq!(f.read(2048, slept), Read::Restarted);
    let back = Stamp {
        mono: POLL * 2,
        wall: POLL,
    };
    assert!(f.lapsed(back));
    assert_eq!(f.read(2048, back), Read::Restarted);
    assert_eq!(f.epoch(), 2);
}

/// While driven, a read on the move's way is taken as it lies, however far
/// (a simulated servo arrives at once); off the way the rule holds.
#[test]
fn a_driven_read_on_the_moves_way_is_taken_as_it_lies() {
    let mut f = Follower::start(100, Duration::ZERO);
    assert_eq!(f.driven(3000, POLL, 100, 3000), Read::Followed(2900));
    assert_eq!(f.counts(), 3000, "up its counts, not the short way round");
    // Off the way: a bad reply is dropped as ever.
    assert_eq!(f.driven(1000, POLL * 2, 3000, 3100), Read::Dropped);
    // Norm 195: a move from 50 up to 4040, pushed back 14° across the seam
    // as the torque comes on, reads 3990: that is −156 counts, never +3940.
    let mut f = Follower::start(50, Duration::ZERO);
    assert_eq!(f.driven(3990, POLL, 50, 4040), Read::Followed(-156));
    assert_eq!(f.counts(), 50 - 156);
}

/// A recentre moves every count the servo reads; the counts followed stay.
#[test]
fn a_recentre_moves_the_reading_not_the_counts() {
    let mut f = Follower::start(4000, Duration::ZERO);
    f.shift(2048 - 4000);
    assert_eq!(f.counts(), 4000);
    assert_eq!(f.read(2058, POLL), Read::Followed(10));
    assert_eq!(f.counts(), 4010);
}

const REACH: Option<[f64; 2]> = Some([340.0, 340.0]);

fn kept(deg: f64) -> Result<Kept, NotKnownWhy> {
    Ok(Kept {
        counts: whole_counts(deg),
        moving: None,
    })
}

/// The counts from the zero a servo at `deg` reads, one turn only.
fn reading(deg: f64) -> i32 {
    whole_counts(deg).rem_euclid(TURN)
}

/// Acceptance 5: kept +200° with a reading that agrees and reach ±340°: the
/// person must confirm (+200 ± 360 is within reach). Kept 0° reading +2°:
/// known. Kept 0° with no reach recorded: confirm.
#[test]
fn the_recheck_asks_only_where_another_turn_is_within_reach() {
    assert_eq!(
        recheck(reading(200.0), kept(200.0), REACH, 1),
        Recheck::Confirm(whole_counts(200.0))
    );
    assert_eq!(
        recheck(reading(2.0), kept(0.0), REACH, 1),
        Recheck::Known(whole_counts(2.0))
    );
    assert_eq!(
        recheck(reading(2.0), kept(0.0), None, 1),
        Recheck::Confirm(whole_counts(2.0))
    );
    // The edge on the reference stand: within about ±10° of 6D.
    assert!(matches!(
        recheck(reading(-9.0), kept(-9.0), REACH, 1),
        Recheck::Known(_)
    ));
    assert!(matches!(
        recheck(reading(11.0), kept(11.0), REACH, 1),
        Recheck::Confirm(_)
    ));
    // A reversed servo: the same angles from the other counts.
    assert_eq!(
        recheck(reading(-2.0), kept(-2.0), REACH, -1),
        Recheck::Known(whole_counts(-2.0))
    );
}

/// A reading that disagrees with the kept cable wind, or none kept, is not
/// known.
#[test]
fn the_recheck_finds_a_disagreeing_reading_not_known() {
    // 30° off: more than WIND_WRITE_DEG and WIND_AGREE_DEG.
    assert_eq!(
        recheck(reading(30.0), kept(0.0), REACH, 1),
        Recheck::NotKnown(NotKnownWhy::Disagrees)
    );
    // 20° off is the edge of agreeing (and −340° is then within reach).
    assert_eq!(
        recheck(reading(19.9), kept(0.0), REACH, 1),
        Recheck::Confirm(whole_counts(19.9))
    );
    // The kept cable wind is +370°, the reading +10° (370° round the
    // turn): the turn nearest the kept one, not the reading's.
    assert_eq!(
        recheck(reading(10.0), kept(370.0), REACH, 1),
        Recheck::Confirm(whole_counts(370.0))
    );
    for why in [
        NotKnownWhy::NeverSet,
        NotKnownWhy::LostRead,
        NotKnownWhy::UnfollowedMove,
    ] {
        assert_eq!(
            recheck(reading(0.0), Err(why), REACH, 1),
            Recheck::NotKnown(why)
        );
    }
}

/// Acceptance 6: a crash mid-move, its start and goal kept; a reading
/// inside the move's span is kept, one outside it isn't known.
#[test]
fn a_move_cut_short_is_rechecked_against_its_span() {
    let moving = |from: f64, to: f64| {
        Ok(Kept {
            counts: whole_counts(from),
            moving: Some([whole_counts(from), whole_counts(to)]),
        })
    };
    assert_eq!(
        recheck(reading(120.0), moving(0.0, 180.0), REACH, 1),
        Recheck::Confirm(whole_counts(120.0))
    );
    assert_eq!(
        recheck(reading(-60.0), moving(0.0, 180.0), REACH, 1),
        Recheck::NotKnown(NotKnownWhy::Disagrees)
    );
    // From +300° toward +100°: a reading of −60° is +300° round the turn,
    // inside the span; one of +60° is outside it.
    assert_eq!(
        recheck(reading(-60.0), moving(300.0, 100.0), REACH, 1),
        Recheck::Confirm(whole_counts(300.0))
    );
    assert_eq!(
        recheck(reading(60.0), moving(300.0, 100.0), REACH, 1),
        Recheck::NotKnown(NotKnownWhy::Disagrees)
    );
    // Near 6D within the reach, inside the span: known.
    assert_eq!(
        recheck(reading(3.0), moving(90.0, 0.0), REACH, 1),
        Recheck::Known(whole_counts(3.0))
    );
}

/// Match keeps 6D as 0: refused nearer any whole turn but 0 (acceptance
/// 7's rule).
#[test]
fn match_is_refused_nearer_a_whole_turn() {
    assert_eq!(turns_off(355.0), 1);
    assert_eq!(turns_off(3.0), 0);
    assert_eq!(turns_off(-181.0), -1);
    assert_eq!(turns_off(179.0), 0);
    assert_eq!(turns_off(-725.0), -2);
}

#[test]
fn the_cable_wind_is_worded_with_its_full_turns() {
    // Hugh 169 on #3118: "as seen from the front", the turns in brackets.
    assert_eq!(
        wind_words(370.0, "6D"),
        "370° clockwise from 6D, as seen from the front (1 full turn and 10°)"
    );
    assert_eq!(
        wind_words(-90.0, "6D"),
        "90° anticlockwise from 6D, as seen from the front"
    );
    assert_eq!(
        wind_words(-725.0, "12H"),
        "725° anticlockwise from 12H, as seen from the front (2 full turns and 5°)"
    );
    assert_eq!(
        wind_words(360.0, "6D"),
        "360° clockwise from 6D, as seen from the front (1 full turn)"
    );
    // Rounded first (Norm 195): the turns and the way are what is shown.
    assert_eq!(
        wind_words(359.6, "6D"),
        "360° clockwise from 6D, as seen from the front (1 full turn)"
    );
    assert_eq!(wind_words(-0.3, "6D"), "0° from 6D");
}
