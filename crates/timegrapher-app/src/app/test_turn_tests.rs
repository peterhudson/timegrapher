//! What a guided test reads, and names, while its stand turns the watch
//! (#3749), with a stand of the test's own in core's place.

use super::*;
use crate::app::card_turn::tests::idle;
use crate::app::not_known::tests::{waits, Heard};
use crate::app::stand_turn::tests::{open_fakes, Log};
use timegrapher_core::synth::{generate, SynthConfig};

/// The test's Settle and Each Position, and each turn, seconds.
const SETTLE: f64 = 5.0;
const EACH: f64 = 20.0;
const TURN: f64 = 12.0;

/// Each `s` seconds at a rate of its own, 280° throughout.
fn sound(parts: &[(f64, f64)]) -> Vec<f32> {
    let cfg = SynthConfig {
        duration_s: parts.iter().map(|p| p.0).sum(),
        rate_s_per_day: 0.0,
        ..Default::default()
    };
    let rate = |t: f64| {
        let mut end = 0.0;
        let part = parts.iter().find(|p| {
            end += p.0;
            t < end
        });
        part.or(parts.last()).unwrap().1
    };
    generate(&cfg, |_| 280.0, rate).samples
}

/// The bench of a test of two positions, Dial Up then Dial Down, and the
/// sound still to come: +60 s/d in the first, −60 in the second, +300
/// while the stand turns.
struct Bench {
    b: Heard,
    sound: Vec<f32>,
    /// Followed as it hears, as frames would; not while the stand turns.
    follows: bool,
}

impl Bench {
    fn new(tag: &str, average_s: f64) -> Bench {
        Bench::at(tag, average_s, Position::DialUp)
    }

    /// [`Self::new`], the card at `card` before the test.
    fn at(tag: &str, average_s: f64, card: Position) -> Bench {
        let log = Log::default();
        open_fakes(&log);
        let mut app = idle();
        app.list_stands();
        app.bench.take.average_s = average_s;
        app.bench.take.position = card;
        let mut b = Heard::from(app, tag);
        b.app.bench.session.set_settle_s(SETTLE);
        b.app.bench.test.guided_measure_s = EACH;
        b.app.begin_guided_test(guided::Kind::Positions, None, true);
        let each = SETTLE + EACH;
        let sound = sound(&[(TURN, 300.0), (each, 60.0), (TURN, 300.0), (each, -60.0)]);
        Bench {
            b,
            sound,
            follows: false,
        }
    }

    fn app(&mut self) -> &mut TimegrapherApp {
        &mut self.b.app
    }

    /// Hear on to `t`, looked at by `each` every few seconds.
    fn to(&mut self, t: f64, mut each: impl FnMut(&mut TimegrapherApp, f64)) {
        while self.b.now() < t - 0.01 {
            let some = ((t - self.b.now()).min(4.0) * 48_000.0).round() as usize;
            let rest = self.sound.split_off(some);
            let heard = std::mem::replace(&mut self.sound, rest);
            self.b.hears_sound(&heard);
            self.app().guided_follow();
            if self.follows {
                self.app().follow_stand();
            }
            let now = self.b.now();
            each(self.app(), now);
        }
    }

    /// The stand gets there.
    fn arrives(&mut self) {
        let began = std::time::Instant::now();
        while self.app().bench.test.guided.as_ref().unwrap().stand_moving {
            assert!(began.elapsed().as_secs() < 60, "never arrived");
            self.app().follow_stand();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

fn rate(app: &TimegrapherApp) -> Option<f64> {
    let (r, _, unheard) = app.cards_state(app.card_reading());
    r.filter(|_| unheard.is_none())?.rate_s_per_day
}

/// Norm 262's known answers on #3749, at Average Over 10 s and 60 s.
#[test]
fn nothing_heard_while_a_tests_stand_turns_is_read() {
    for average_s in [10.0, 60.0] {
        let mut b = Bench::new(&format!("turns-{average_s}"), average_s);
        // The question open, the first turn.
        b.to(TURN, |app, t| {
            assert_eq!(rate(app), None, "{t}");
            assert_eq!(waits(app).as_deref(), Some("Position Not Known"), "{t}");
            assert_eq!(app.not_known_span(Some(t)), Some((0.0, t)));
        });
        b.arrives();
        b.follows = true;
        let (mut first, mut last) = (Vec::new(), None);
        b.to(TURN + SETTLE + EACH, |app, t| {
            last = app
                .card_reading()
                .filter(|r| r.rate_s_per_day.is_some())
                .or(last.take());
            first.extend(rate(app).map(|r| (t, r)));
        });
        b.follows = false;
        let asked = b.b.now();
        let test = b.app().bench.test.guided.as_ref().unwrap();
        assert_eq!(test.turning_from, Some(asked), "on to the second");
        // From the ask itself: the last reading before it, still the newest
        // until the engine has heard more, shows no figure.
        assert!(last.is_some());
        assert!(b.app().shown_on_cards().is_none());
        let word = b.app().cards_state(last).2;
        assert_eq!(word.unwrap().0, "Masked");
        assert!(!first.is_empty());
        for (t, r) in first {
            assert!(t > TURN + SETTLE && (r - 60.0).abs() < 3.0, "{t}: {r}");
        }
        b.to(asked + TURN, |app, t| {
            assert_eq!(rate(app), None, "{t}");
            assert_eq!(waits(app).as_deref(), Some("Masked"), "{t}");
            assert_eq!(app.masked_drawn(), [(0.0, TURN), (asked, t)]);
            let live = app.bench.recording.live.as_ref().unwrap();
            assert_eq!(live.masked(), [(0.0, TURN + SETTLE), (asked, f64::MAX)]);
        });
        b.arrives();
        assert_eq!(b.app().settle_count(), Some(SETTLE));
        b.follows = true;
        let mut second = Vec::new();
        b.to(asked + TURN + SETTLE + EACH - 1.0, |app, t| {
            second.extend(rate(app).map(|r| (t, r)));
        });
        assert!(!second.is_empty());
        for (t, r) in second {
            assert!(
                t > asked + TURN + SETTLE && (r + 60.0).abs() < 3.0,
                "{t}: {r}"
            );
        }
        let app = b.app();
        assert_eq!(app.bench.take.masked, [(0.0, TURN), (asked, asked + TURN)]);
        let trend = &app.bench.results.trend;
        assert!(!trend.is_empty());
        for p in trend {
            let r = p.rate_s_per_day.unwrap_or(0.0);
            assert!(r.abs() < 63.0, "{}: {r}", p.t);
        }
        // Cut at the second ask and where each Settle ends.
        let breaks = app.bench.recording.live.as_ref().unwrap().breaks();
        for cut in [TURN + SETTLE, asked, asked + TURN + SETTLE] {
            assert!(breaks.contains(&cut), "{cut} in {breaks:?}");
        }
        // Its Settling is the test's own, from each arrival.
        let settling: Vec<_> = (app.bench.test.guided_unused.iter())
            .filter(|s| s.2 == guided::SETTLING)
            .map(|s| (s.0, s.1))
            .collect();
        let at = |a: f64| (a, a + SETTLE);
        assert_eq!(settling, [at(TURN), at(asked + TURN)]);
    }
}

/// A test begun with the card in another position settles once, from the
/// arrival, not from its start too.
#[test]
fn a_test_begun_from_another_position_settles_from_the_arrival_alone() {
    let mut b = Bench::at("elsewhere", 10.0, Position::CrownLeft);
    b.to(TURN, |app, t| {
        assert_eq!(app.settlings(t), [], "{t}");
    });
    b.arrives();
    b.follows = true;
    b.to(TURN + SETTLE + 1.0, |_, _| {});
    let settled = TURN + SETTLE;
    assert_eq!(b.app().settlings(settled), [(TURN, settled)]);
}

/// While a position settles, held by the E-STOP or not, the readings are
/// cut at no moment more: only where the Settle ends (Norm 262 on #3782).
#[test]
fn a_settle_the_e_stop_holds_is_not_cut_at_every_look() {
    let mut b = Bench::new("held-settle", 10.0);
    b.to(TURN, |_, _| {});
    b.arrives();
    b.follows = true;
    let breaks = |app: &TimegrapherApp| app.bench.recording.live.as_ref().unwrap().breaks().len();
    let before = breaks(b.app());
    for s in [0.5, 1.0] {
        b.to(TURN + s, |app, t| assert_eq!(breaks(app), before, "{t}"));
    }
    b.follows = false;
    b.app().e_stop();
    for i in 1..=6 {
        b.to(TURN + 1.0 + f64::from(i), |app, t| {
            assert_eq!(breaks(app), before, "{t}");
        });
    }
}

/// The take of a test whose stand turned the watch, saved and opened
/// again, leaves out the same turns. Unmasking one by hand puts its sound
/// back in the take's readings and leaves the test's rows as they were
/// (Norm 262 on #3749).
#[test]
fn an_opened_test_leaves_its_turns_out_and_unmasking_one_moves_no_row() {
    let mut b = Bench::new("opened", 10.0);
    b.to(TURN, |_, _| {});
    b.arrives();
    b.follows = true;
    b.to(TURN + SETTLE + EACH, |_, _| {});
    b.follows = false;
    let asked = b.b.now();
    b.to(asked + TURN, |_, _| {});
    b.arrives();
    b.follows = true;
    b.to(asked + TURN + SETTLE + EACH, |_, _| {});
    b.app().stop_test();
    // Read whole after Stop, which puts the rows on the take's clock.
    let began = std::time::Instant::now();
    while b.app().stop_read_waits().is_some() {
        assert!(began.elapsed().as_secs() < 120, "the Stop read");
        b.app().poll_stop_read();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(b.app().stopped_take().is_some(), "read whole");
    let turns = [(0.0, TURN), (asked, asked + TURN)];
    let rows = |app: &TimegrapherApp| -> Vec<String> {
        let done = app.bench.test.guided.as_ref().unwrap().readings_so_far();
        done.iter()
            .map(|r| format!("{:?}", r.measurement))
            .collect()
    };
    let (at, _) = b.b.saved("kept");
    let opened = crate::app::not_known::tests::opened(&at);
    let masked = &opened.bench.take.masked;
    assert_eq!(masked.len(), 2, "{masked:?}");
    for (m, t) in masked.iter().zip(turns) {
        assert!(
            (m.0 - t.0).abs() < 0.1 && (m.1 - t.1).abs() < 0.1,
            "{masked:?}"
        );
    }
    let before = rows(b.app());
    assert_eq!(before.len(), 2);
    b.app().unmask_at(asked + 1.0);
    assert_eq!(b.app().bench.take.masked, turns[..1]);
    assert_eq!(rows(b.app()), before);
}

/// Norm 262 on #3749: a turn the E-STOP stopped is left out whole, from the
/// ask to where it arrives after All Clear, then a whole Settle.
#[test]
fn a_turn_the_e_stop_stopped_is_left_out_whole() {
    let mut b = Bench::new("e-stop", 10.0);
    b.to(TURN, |_, _| {});
    b.arrives();
    b.follows = true;
    b.to(TURN + SETTLE + EACH, |_, _| {});
    b.follows = false;
    let asked = b.b.now();
    b.to(asked + 3.0, |_, _| {});
    b.app().e_stop();
    let nothing = |app: &mut TimegrapherApp, t: f64| {
        app.held_span();
        assert_eq!(rate(app), None, "{t}");
        assert_eq!(app.masked_drawn(), [(0.0, TURN), (asked, t)]);
    };
    b.to(asked + 6.0, nothing);
    b.app().release_bench();
    b.app().resume_bench(true);
    b.to(asked + TURN, |app, t| {
        assert_eq!(rate(app), None, "{t}");
    });
    b.arrives();
    assert_eq!(b.app().settle_count(), Some(SETTLE));
    let masked = &b.app().bench.take.masked;
    assert_eq!(*masked, [(0.0, TURN), (asked, asked + TURN)]);
}

/// A test stopped part way through a turn: what the turn heard is masked
/// to the take's end, as a pick's failed turn's is (#3515).
#[test]
fn a_test_stopped_in_a_turn_leaves_the_turn_out() {
    let mut b = Bench::new("stopped", 10.0);
    b.to(TURN, |_, _| {});
    b.arrives();
    b.follows = true;
    b.to(TURN + SETTLE + EACH, |_, _| {});
    b.follows = false;
    let asked = b.b.now();
    b.to(asked + 4.0, |_, _| {});
    b.app().stand_failed("The stand didn't get there.".into());
    assert!(!b.app().running());
    let masked = &b.app().bench.take.masked;
    assert_eq!(*masked, [(0.0, TURN), (asked, asked + 4.0)]);
}

/// A test turned by hand reads what it did: nothing is masked, or cut
/// where its Settle ends.
#[test]
fn a_test_turned_by_hand_masks_nothing() {
    let mut app = idle();
    app.station_mut().stand = None;
    let mut b = Heard::from(app, "by-hand");
    b.app.bench.session.set_settle_s(SETTLE);
    b.app.begin_guided_test(guided::Kind::Positions, None, true);
    for _ in 0..4 {
        b.hears(2.0);
        b.app.guided_follow();
    }
    let unused = &b.app.bench.test.guided_unused;
    assert!(unused.iter().any(|s| s.2 == guided::SETTLING), "{unused:?}");
    let live = b.app.bench.recording.live.as_ref().unwrap();
    assert!(live.breaks().is_empty(), "{:?}", live.breaks());
    assert_eq!(b.app.test_turning(), None);
    assert!(b.app.masked_drawn().is_empty());
}
