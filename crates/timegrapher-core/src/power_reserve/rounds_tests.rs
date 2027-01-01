//! Norm 263's acceptance for #3430: a watch whose amplitude and rate
//! differ by position but hold steady in time reads the mean of its
//! positions in every hour that holds a whole round, and nothing in the
//! others.

use super::*;
use crate::other_rate::OtherRate;
use crate::plan::run_down;
use crate::power_reserve::cycle::Cycle;
use crate::power_reserve::{hours, hours_of_run, Ending, Heard, LeftOut, Results};
use crate::scenarios::{beat_log, Scenario};
use crate::session::Position;
use crate::synth::Rng;
use crate::temperature::log::Log;

const H: f64 = 3600.0;
const SIX: [&str; 6] = ["DU", "DD", "CD", "CL", "CU", "CR"];

/// Each position's amplitude, degrees, and rate, s/d: means 260 and 0.
fn watch(p: &str) -> (f64, f64) {
    match p {
        "DU" | "DD" => (280.0, 6.0),
        "CD" => (250.0, -3.0),
        "CL" => (250.0, -9.0),
        "CU" => (250.0, 3.0),
        _ => (250.0, -3.0),
    }
}

/// A run turned through `list`: `settle_s`, `each_s`, then a turn of
/// `turn_s`, round and round for `end_s`.
#[derive(Clone)]
struct Run {
    log: BeatLog,
    cycle: Cycle,
    pauses: Vec<Pause>,
    end_s: f64,
}

type Figures = fn(&str) -> (f64, f64);

/// How the run is made: its timings, its end, its noise's seed, what the
/// watch does in each position, in the turns and Settles (as in the
/// position when none), and the fall in amplitude, degrees an hour.
struct Make {
    list: &'static [&'static str],
    times: (f64, f64, f64),
    end_s: f64,
    seed: u64,
    at: Figures,
    between: Option<(f64, f64)>,
    fall: f64,
}

/// The default timings, 20 s Settle and 1 min each, with turns of 4 s.
fn default_run() -> Make {
    Make {
        list: &SIX,
        times: (20.0, 60.0, 4.0),
        end_s: 3.05 * H,
        seed: 1,
        at: watch,
        between: None,
        fall: 0.0,
    }
}

fn slow_run(each_s: f64, end_s: f64) -> Make {
    Make {
        times: (60.0, each_s, 0.0),
        end_s,
        ..default_run()
    }
}

fn made(m: Make) -> Run {
    let (settle, each, turn) = m.times;
    let list: Vec<Position> = m.list.iter().map(|p| Position::parse(p).unwrap()).collect();
    let mut cycle = Cycle::start(&list, settle, each, 0.0).unwrap();
    while let Some(due) = (cycle.visits().last())
        .map(|v| v.measure_from_s + each)
        .filter(|due| due + turn < m.end_s)
    {
        cycle.turned(due, due + turn);
    }
    let visits = cycle.visits().to_vec();
    let (at, between, fall) = (m.at, m.between, m.fall);
    let truth = move |t: f64| -> (f64, f64) {
        let i = visits.partition_point(|v| v.from_s <= t).max(1) - 1;
        let v = &visits[i];
        let measured = t >= v.measure_from_s && v.to_s.is_none_or(|e| t < e);
        let (a, r) = between.filter(|_| !measured).unwrap_or(at(&v.position));
        (a - fall * t / H, r)
    };
    let amplitude = truth.clone();
    let mut log = beat_log(
        &Scenario {
            name: "cycled run",
            summary: "",
            expect: "",
            finds: &[],
            duration_s: m.end_s,
            rate: Box::new(move |t| truth(t).1),
            amplitude: Box::new(|_| 0.0),
            beat_error: Box::new(|_| 0.4),
        },
        m.seed,
    );
    // ±1.5° of noise on each window's own mean.
    let mut rng = Rng::new(m.seed ^ 0x3430);
    for w in &mut log.amplitude_windows {
        let a = amplitude(0.5 * (w.start_s + w.end_s)).0 + 1.5 * rng.normal();
        (w.even_deg, w.odd_deg) = (Some(a), Some(a));
    }
    Run {
        log,
        cycle,
        pauses: Vec::new(),
        end_s: m.end_s,
    }
}

impl Run {
    fn sound(&self) -> Sound<'_> {
        Sound {
            log: &self.log,
            clock: None,
            breaks: &[],
            masked: &[],
            lost: &[],
            temperature: Log::NONE_LOGGED,
        }
    }

    fn hours(&self) -> Vec<Hour> {
        let rounds = self.cycle.rounds(&self.pauses);
        hours_of_run(
            &self.sound(),
            (0.0, self.end_s),
            0,
            self.cycle.visits(),
            rounds.as_ref(),
        )
    }

    /// Its results as the test keeps them, no hours read yet.
    fn results(&self) -> Results {
        let heard = Heard {
            first_s: Some(0.0),
            last_s: Some(self.end_s),
            one_side: false,
            pauses: self.pauses.clone(),
            lost: Vec::new(),
            covered: Vec::new(),
            clear_s: None,
            hidden: Vec::new(),
        };
        let mut r = Results::of(&heard, Ending::ByHand, "", "DU", false, |s| s).unwrap();
        self.cycle.keep(&mut r);
        r
    }
}

fn near(h: &Hour, amplitude: f64, tol: (f64, f64)) {
    let (a, r) = (h.amplitude_deg.unwrap(), h.rate_s_per_day.unwrap());
    assert!((a - amplitude).abs() <= tol.0, "hour {}: {a}°", h.hour);
    assert!(r.abs() <= tol.1, "hour {}: {r} s/d", h.hour);
    let b = h.beat_error_ms.unwrap();
    assert!((b - 0.4).abs() < 0.05, "hour {}: {b} ms", h.hour);
}

fn blank(h: &Hour) {
    let figures = [h.rate_s_per_day, h.amplitude_deg, h.beat_error_ms];
    let ses = [h.rate_se, h.amplitude_se, h.beat_error_se];
    assert_eq!((figures, ses), ([None; 3], [None; 3]), "hour {}", h.hour);
    assert_eq!(h.read_share(), None, "hour {}", h.hour);
}

/// Acceptance 1, the run reported: the part hour read 279.6°.
#[test]
fn a_part_round_has_no_figure() {
    let h = made(slow_run(600.0, 84.0 * 60.0)).hours();
    assert_eq!(h.len(), 2);
    near(&h[0], 260.0, (0.5, 0.2));
    // One round of six 10 min visits, over 66 min.
    assert!((h[0].read_share().unwrap() - 60.0 / 66.0).abs() < 0.001);
    blank(&h[1]);
    assert_eq!(labels(&h), ["0.0–1.1 h", "1.1–1.4 h · part round"]);
}

/// Acceptance 2, 5 and 9's other half: the default timings, and the same
/// with 200° and +60 s/d in every turn and Settle.
#[test]
fn the_default_cycle_reads_its_mean_and_never_its_turns() {
    for between in [None, Some((200.0, 60.0))] {
        let h = made(Make {
            between,
            ..default_run()
        })
        .hours();
        assert_eq!(h.len(), 4);
        for h in &h[..3] {
            near(h, 260.0, (0.5, 0.2));
            let share = h.read_share().unwrap();
            assert!((0.6..0.8).contains(&share), "read {share}");
        }
        blank(&h[3]);
    }
}

/// Each row's words.
fn labels(h: &[Hour]) -> Vec<String> {
    h.iter().map(|h| h.round_label().unwrap()).collect()
}

/// Each row starts where the one before ends, from the first beat to the
/// run's end at `end_s`, true seconds.
fn meet(h: &[Hour], end_s: f64) {
    let mut at = 0.0;
    for h in h {
        assert!(
            (h.start_s.unwrap() - at).abs() < 1e-9,
            "{:?} {at}",
            h.start_s
        );
        assert_eq!(h.hour, (at / H) as u32);
        at += h.span_s;
    }
    assert!((at - end_s).abs() < 1e-6, "{at} {end_s}");
}

/// Acceptance 3, as #4637 amends it: a round of 2 h 6 min is a row of its
/// own over the time it covers, never 250° or 280°, and the rows meet.
#[test]
fn a_round_longer_than_an_hour_is_a_row_of_its_own() {
    let h = made(slow_run(1200.0, 9.0 * H)).hours();
    let rounds = ["0.0–2.1 h", "2.1–4.2 h", "4.2–6.3 h", "6.3–8.4 h"];
    assert_eq!(labels(&h)[..4], rounds);
    assert_eq!(labels(&h)[4..], ["8.4–9.0 h · part round"]);
    meet(&h, 9.0 * H);
    for h in &h[..4] {
        near(h, 260.0, (0.5, 0.3));
        assert!((h.read_share().unwrap() - 20.0 / 21.0).abs() < 0.001);
    }
    blank(&h[4]);
    let said = h[4].no_mean_words().unwrap();
    assert_eq!(said, "Only part of a round, so no mean of 6 positions.");
}

/// #4637's own run, 7 h 46 min with turns of 7 s and the card 50 ppm fast:
/// its rows meet on true time, and each round's figures are those of the
/// hour that held its middle, to the bit.
#[test]
fn a_rounds_figures_are_those_its_hour_had() {
    let end_s = 7.0 * H + 46.0 * 60.0;
    let run = made(Make {
        times: (20.0, 1200.0, 7.0),
        end_s,
        ..default_run()
    });
    let clock = crate::clock::ClockFit::fixed(50.0, end_s);
    let sound = Sound {
        clock: Some(&clock),
        ..run.sound()
    };
    let by = |by_round| {
        let rounds = Rounds {
            by_round,
            ..run.cycle.rounds(&[]).unwrap()
        };
        super::hours(&sound, (0.0, end_s), 0, &rounds)
    };
    let (rows, was) = (by(true), by(false));
    meet(&rows, clock.map(end_s) - clock.map(0.0));
    assert_eq!((rows.len(), was.len()), (4, 8));
    let was: Vec<&Hour> = was.iter().filter(|h| !h.no_mean()).collect();
    assert_eq!(was.iter().map(|h| h.hour).collect::<Vec<_>>(), [1, 3, 5]);
    for (row, was) in rows.iter().zip(was) {
        let same = Hour {
            hour: was.hour,
            start_s: None,
            span_s: was.span_s,
            read_s: was.read_s,
            ..row.clone()
        };
        assert_eq!(&same, was);
        // Six visits of 20 min, no longer cut to the hour.
        assert!((row.read_s - 7200.0).abs() < 1.0, "{}", row.read_s);
    }
    blank(&rows[3]);
}

/// A pause in the second round makes a part round of what it spoilt, and
/// the next round starts with the turn after it.
#[test]
fn a_pause_in_a_long_round_is_a_part_round() {
    let mut run = made(slow_run(1200.0, 8.0 * H));
    let v = run.cycle.visits()[7].clone();
    run.pauses.push(Pause {
        from_s: v.measure_from_s + 10.0,
        to_s: v.measure_from_s + 50.0,
    });
    let h = run.hours();
    meet(&h, 8.0 * H);
    let part: Vec<bool> = h.iter().map(Hour::part_round).collect();
    assert_eq!(part, [false, true, false, false, true]);
    // Two of the second round's visits, then six after them.
    assert!((h[1].span_s - 2.0 * 1260.0).abs() < 1e-6);
    assert!((h[2].span_s - 6.0 * 1260.0).abs() < 1e-6);
    near(&h[2], 260.0, (0.5, 0.3));
    // The rows before the last round are settled, and only they.
    let rounds = run.cycle.rounds(&run.pauses).unwrap();
    assert_eq!(rounds.settled(&run.sound(), 0.0), 3);
    let rest = super::hours(&run.sound(), (0.0, run.end_s), 3, &rounds);
    assert_eq!(rest, h[3..]);
}

/// A run that ends in a turn or a Settle has no row for it; one that goes
/// on after a turn failed has one.
#[test]
fn a_turn_at_the_end_is_no_part_round() {
    let round = 6.0 * 1260.0;
    let run = made(slow_run(1200.0, round + 40.0));
    let h = run.hours();
    assert_eq!(h.len(), 1);
    meet(&h, round);
    // Two visits past the round, then a Settle.
    let end_s = round + 2.0 * 1260.0 + 40.0;
    let h = made(slow_run(1200.0, end_s)).hours();
    assert_eq!(
        h.iter().map(Hour::part_round).collect::<Vec<_>>(),
        [false, true]
    );
    meet(&h, end_s);
    let mut lost = made(slow_run(1200.0, round + 1800.0));
    let mut cycle = Cycle::start(&SIX.map(|p| Position::parse(p).unwrap()), 60.0, 1200.0, 0.0);
    let c = cycle.as_mut().unwrap();
    (1..6).for_each(|k| c.turned(1260.0 * f64::from(k), 1260.0 * f64::from(k)));
    c.lost(round);
    c.lost_at(round + 5.0);
    lost.cycle = cycle.unwrap();
    let h = lost.hours();
    assert_eq!(h.len(), 2);
    assert!(h[1].part_round());
    meet(&h, round + 1800.0);
    // Ended in the Settle after that turn: nothing more was measured.
    lost.end_s = round + 40.0;
    assert_eq!(lost.hours().len(), 1);
}

/// By round from a pass of an hour, as the list and its times say: a step
/// to the position held is no visit, and turns aren't counted.
#[test]
fn a_pass_of_an_hour_goes_by_round() {
    let six = &SIX[..];
    assert!(!by_round(six, 20.0, 579.8));
    assert!(by_round(six, 20.0, 580.0));
    // Three visits, as its end meets its start.
    let left = ["CL", "4H30", "DD", "CL"];
    assert!(!by_round(&left, 20.0, 1179.0));
    assert!(by_round(&left, 20.0, 1180.0));
    assert!(by_round(&["CL", "DU", "CL", "DD"], 20.0, 880.0));
    // Typed stops of one name are one position, running as kept.
    let named = [
        "DU",
        "Mine (tilt 30°, rotation 90°)",
        "Mine (tilt 40°, rotation 90°)",
    ]
    .map(|p| Position::parse(p).unwrap());
    assert_ne!(named[1], named[2]);
    let running = Cycle::start(&named, 20.0, 1180.0, 0.0).unwrap();
    let mut kept = made(default_run()).results();
    running.keep(&mut kept);
    assert!(!kept.cycle.unwrap().by_round());
    assert!(!running.rounds(&[]).unwrap().by_round);
}

/// A whole round with a visit masked by hand keeps its row, with a dash for
/// Read and words of its own.
#[test]
fn a_whole_round_with_a_visit_unread_keeps_its_row() {
    let run = made(slow_run(1200.0, 5.0 * H));
    let v = &run.cycle.visits()[1];
    let masked = [(v.from_s, v.to_s.unwrap())];
    let sound = Sound {
        masked: &masked,
        ..run.sound()
    };
    let rounds = run.cycle.rounds(&[]).unwrap();
    let h = super::hours(&sound, (0.0, run.end_s), 0, &rounds);
    assert_eq!(labels(&h), labels(&run.hours()));
    blank(&h[0]);
    let said = h[0].no_mean_words().unwrap();
    assert_eq!(
        said,
        "A position couldn't be read, so no mean of 6 positions."
    );
    near(&h[1], 260.0, (0.5, 0.3));
}

/// A long round's run kept before #4637 has its rows cut by the hour: they
/// are left out and read again. One of short rounds keeps its hours, with a
/// dash for Read where it had none.
#[test]
fn a_run_kept_by_the_hour_is_read_again_by_round() {
    let old = |run: &Run| {
        let mut r = run.results();
        let rounds = Rounds {
            by_round: false,
            ..run.cycle.rounds(&[]).unwrap()
        };
        let hours = super::hours(&run.sound(), (0.0, run.end_s), 0, &rounds);
        r.keep_hours(hours);
        r.hours.iter_mut().for_each(|h| h.mean_of = None);
        r
    };
    let run = made(slow_run(1200.0, 5.0 * H));
    let mut read = Results::from_json(&old(&run).to_json()).unwrap();
    assert!(read.hours.is_empty() && read.hours_left_out());
    assert_eq!(read.hours_words().as_deref(), Some(OLD_ROUNDS));
    read.read_hours(&run.sound());
    assert_eq!(read.hours, run.hours());
    let words = "Each row is one whole round, the mean of 6 positions. A part round has no figure.";
    assert_eq!(read.hours_words().as_deref(), Some(words));
    let kept = Results::from_json(&read.to_json()).unwrap();
    assert_eq!(kept, read);
    // What Copy and Save as CSV write of them.
    let csv = crate::csv_report::power_reserve(&kept, "", ',');
    let starts: Vec<&str> = (csv.lines().skip_while(|l| !l.starts_with("Hour,")).skip(1))
        .map(|l| l.split(',').next().unwrap())
        .collect();
    assert_eq!(starts, ["0.00", "2.10", "4.20"]);
    assert!(csv.trim_end().ends_with("4.20,2880,,,,,,"), "{csv}");

    let short = made(default_run());
    let kept = Results::from_json(&old(&short).to_json()).unwrap();
    assert_eq!(kept.hours.len(), 4);
    assert!(kept.hours[2].read_share().is_some());
    blank(&kept.hours[3]);
    let said = kept.hours[3].no_mean_words().unwrap();
    assert_eq!(said, "No whole round falls in this hour.");
}

/// A Cycle step by round and one by hour of one plan are each at their true
/// hours since the wind.
#[test]
fn a_run_down_places_rounds_and_hours_alike() {
    let take = |step: usize, make: Make, wind_h: f64| {
        let run = made(make);
        run_down::Take {
            step,
            hours: run.hours(),
            log: run.log,
            breaks: Vec::new(),
            clock: None,
            visits: Vec::new(),
            wind_h: Some(wind_h),
            mean_over: Some(6),
            first_beat_h: 0.5,
            reserve_s: None,
        }
    };
    let takes = [
        take(0, slow_run(1200.0, 5.0 * H), 1.0),
        take(1, default_run(), 7.0),
    ];
    let said: Vec<String> = (run_down::placed_hours(&takes).iter())
        .map(|p| p.label(Default::default()))
        .collect();
    let rows = [
        "1.5–3.6 h",
        "3.6–5.7 h",
        "5.7–6.5 h · part round",
        "7.5–8.5 h",
    ];
    assert_eq!(said[..4], rows);
}

/// The outliers of a run shown by round are counted in rounds.
#[test]
fn rounds_off_the_scale_are_counted_as_rounds() {
    let h = made(slow_run(1200.0, 9.0 * H)).hours();
    let mut many: Vec<Hour> = h[..4].iter().cycle().take(12).cloned().collect();
    many[11].rate_s_per_day = Some(-2590.3);
    let scale = crate::power_reserve::chart_scale(&many, super::super::SeriesKind::Rate, true);
    assert_eq!(
        scale.unwrap().off_words().unwrap(),
        "Off the scale: 1 round"
    );
}

/// Acceptance 4: a real fall of 3° an hour shows as one.
#[test]
fn a_falling_amplitude_still_falls() {
    let h = made(Make {
        fall: 3.0,
        ..default_run()
    })
    .hours();
    for w in h[..3].windows(2) {
        let d = w[0].amplitude_deg.unwrap() - w[1].amplitude_deg.unwrap();
        assert!((d - 3.0).abs() <= 0.5, "{d}");
    }
}

/// Acceptance 6: a position listed twice weighs as one, and a list whose
/// end meets its start skips that turn.
#[test]
fn a_position_listed_twice_weighs_once() {
    fn low_left(p: &str) -> (f64, f64) {
        (if p == "CL" { 240.0 } else { 280.0 }, 0.0)
    }
    let run = made(Make {
        list: &["CL", "4H30", "DD", "CL"],
        at: low_left,
        ..default_run()
    });
    assert_eq!(run.cycle.several(), Some(3));
    for h in &run.hours()[..3] {
        near(h, (240.0 + 280.0 + 280.0) / 3.0, (0.5, 0.3));
    }
    // Two visits of one position in a round are averaged first.
    let twice = made(Make {
        list: &["CL", "DU", "CL", "DD"],
        at: low_left,
        ..default_run()
    });
    for h in &twice.hours()[..3] {
        near(h, (240.0 + 280.0 + 280.0) / 3.0, (0.5, 0.3));
    }
}

/// Acceptance 7: a pause drops the round it falls in, whole visits and
/// all, and the next round starts at the next whole visit.
#[test]
fn a_pause_drops_its_round_and_the_next_visit_starts_one() {
    let mut run = made(default_run());
    let third = run.cycle.visits()[2].clone();
    let from_s = third.measure_from_s + 10.0;
    let pause = Pause {
        from_s,
        to_s: from_s + 40.0,
    };
    (run.log.beats).retain(|b| b.time <= pause.from_s || b.time >= pause.to_s);
    run.pauses.push(pause);
    let rounds = run.cycle.rounds(&run.pauses).unwrap().closed();
    let first: Vec<&str> = rounds[0].iter().map(|s| s.position.as_str()).collect();
    assert_eq!(first, ["CL", "CU", "CR", "DU", "DD", "CD"]);
    assert_eq!(rounds[0][0].from_s, run.cycle.visits()[3].measure_from_s);
    near(&run.hours()[0], 260.0, (0.5, 0.2));
    // So does a silence noise covers, told as no pause, in the file too,
    // which has it on the take's sound (Norm 268 on #4777).
    let mut kept = made(default_run()).results();
    kept.cycle.as_mut().unwrap().hidden = std::mem::take(&mut run.pauses);
    let kept = Results::from_json(&kept.on_sound(|s| s).to_json()).unwrap();
    let c = kept.cycle.as_ref().unwrap();
    assert_eq!(c.rounds(&kept.pauses).unwrap().closed(), rounds);
}

/// A visit masked by hand has no figure, so its round has none, and the
/// hour is the mean of its other rounds, never of five positions.
#[test]
fn a_masked_visit_leaves_its_round_out() {
    let run = made(default_run());
    let v = &run.cycle.visits()[1];
    let masked = [(v.from_s, v.to_s.unwrap())];
    let sound = Sound {
        masked: &masked,
        ..run.sound()
    };
    let rounds = run.cycle.rounds(&[]).unwrap();
    let h = hours_of_run(
        &sound,
        (0.0, run.end_s),
        0,
        run.cycle.visits(),
        Some(&rounds),
    );
    let whole = &run.hours()[0];
    near(&h[0], 260.0, (0.5, 0.2));
    assert!((whole.read_s - h[0].read_s - 360.0).abs() < 1.0);
}

/// Acceptance 8: the hours of rounds closed just before the end are the
/// ended run's to the bit, and an hour is settled only once a round has
/// closed past it.
#[test]
fn the_hours_shown_while_it_runs_are_the_ended_runs() {
    let ended = made(default_run());
    // The run as it stood when the hour 2 ended: its last round open.
    let now = 2.0 * H + 60.0;
    let mut live = ended.clone();
    live.end_s = now;
    live.log.duration_s = now;
    live.log.beats.retain(|b| b.time < now);
    live.log.amplitude_windows.retain(|w| w.end_s <= now);
    let list = SIX.map(|p| Position::parse(p).unwrap());
    let mut cycle = Cycle::start(&list, 20.0, 60.0, 0.0).unwrap();
    for w in ended.cycle.visits().windows(2) {
        if w[1].from_s < now {
            cycle.turned(w[0].to_s.unwrap(), w[1].from_s);
        }
    }
    live.cycle = cycle;
    let (a, b) = (live.hours(), ended.hours());
    let rounds = live.cycle.rounds(&[]).unwrap();
    assert_eq!(rounds.settled(&live.sound(), 0.0), 1, "hour 1 waits");
    assert_eq!(a[0], b[0]);
    // Just before the end every closed round reads as the ended run's.
    let all = ended.cycle.rounds(&[]).unwrap();
    assert_eq!(all.settled(&ended.sound(), 0.0), 2);
    let mut last = ended.clone();
    last.end_s -= 30.0;
    last.log.duration_s = last.end_s;
    last.log.beats.retain(|b| b.time < last.end_s);
    last.log.amplitude_windows.retain(|w| w.end_s <= last.end_s);
    assert_eq!(last.hours()[..3], b[..3]);
}

/// Acceptance 9: a run in one position reads as it always has, a cycle
/// that lists one position twice included.
#[test]
fn a_run_in_one_position_reads_as_before() {
    let run = made(Make {
        list: &["DU", "DU"],
        end_s: 1.5 * H,
        ..default_run()
    });
    assert!(run.cycle.rounds(&[]).is_none());
    let before = hours(&run.log, None, &[], &[], 0.0, run.end_s);
    assert_eq!(run.hours(), before);
    let mut r = run.results();
    r.read_hours(&run.sound());
    assert_eq!((&r.hours, r.hours_read), (&before, None));
    let kept = Results::from_json(&r.to_json()).unwrap();
    assert_eq!((kept.hours.len(), kept.hours_left_out()), (2, false));
}

/// A run in one position reads nothing of a visit left out (Norm 262 on
/// #3415): here the first half of its hour.
#[test]
fn a_run_in_one_position_leaves_out_a_visit() {
    let mut run = made(Make {
        list: &["DU"],
        end_s: H,
        ..slow_run(H, H)
    });
    run.cycle.leave_out(LeftOut::Moved);
    run.cycle.turned(0.5 * H, 0.5 * H);
    let mut r = run.results();
    r.read_hours(&run.sound());
    assert_eq!(r.hours, run.hours());
    let read = r.hours[0].read_s;
    assert!((read - 0.5 * H).abs() < 10.0, "{read} s read");
}

/// A visit left out, and a turn that missed, drop their round, so an hour
/// with no other has no figure.
#[test]
fn a_visit_left_out_drops_its_round() {
    let run = made(slow_run(600.0, 84.0 * 60.0));
    let read = |change: fn(&mut Vec<Visit>)| {
        let mut r = run.results();
        change(&mut r.cycle.as_mut().unwrap().visits);
        r.read_hours(&run.sound());
        r.hours.remove(0)
    };
    near(&read(|_| ()), 260.0, (0.5, 0.2));
    blank(&read(|v| v[3].left_out = Some(LeftOut::NotRead)));
    blank(&read(|v| {
        let at = v[3].from_s;
        let missed = Visit {
            measure_from_s: at + 60.0,
            to_s: Some(at),
            left_out: Some(LeftOut::Moved),
            ..v[3].clone()
        };
        v.insert(3, missed);
    }));
}

/// A visit the E-STOP held, then run on for its time, keeps its round; one
/// ended early drops it (Norm 263 on #3408).
#[test]
fn a_held_visit_that_ended_early_drops_its_round() {
    let run = made(slow_run(600.0, 84.0 * 60.0));
    let read = |held_s: f64, each_s: f64| {
        let mut r = run.results();
        let c = r.cycle.as_mut().unwrap();
        c.each_s = each_s;
        let at = c.visits[3].measure_from_s + 100.0;
        c.visits[3].held = vec![(at, at + held_s)];
        r.read_hours(&run.sound());
        r.hours.remove(0)
    };
    // Each visit here was measured for 600 s, less what was held.
    near(&read(100.0, 500.0), 260.0, (0.5, 0.2));
    blank(&read(101.0, 500.0));
}

/// Acceptance 10: two Cycle takes, each ending part way through a round,
/// join with no step.
#[test]
fn two_cycles_join_with_no_step() {
    let take = |step: usize, wind_h: f64| {
        let run = made(Make {
            seed: 7 + step as u64,
            ..slow_run(600.0, 2.0 * H + 900.0)
        });
        let mut r = run.results();
        r.read_hours(&run.sound());
        run_down::Take {
            step,
            log: run.log,
            breaks: Vec::new(),
            clock: None,
            visits: Vec::new(),
            wind_h: Some(wind_h),
            mean_over: r.mean_over(),
            hours: r.hours,
            first_beat_h: 0.0,
            reserve_s: None,
        }
    };
    let takes = [take(0, 0.0), take(1, 2.5)];
    let placed = run_down::placed_hours(&takes);
    assert_eq!(placed.len(), 6);
    let said = run_down::hours_caption("Run-down of Morning", &takes);
    assert_eq!(said, "Run-down of Morning \u{b7} Mean of 6 positions");
    let read: Vec<f64> = (placed.iter().filter_map(|p| p.hour.amplitude_deg)).collect();
    assert_eq!(read.len(), 4);
    assert!(read.iter().all(|a| (a - 260.0).abs() <= 0.5), "{read:?}");
}

/// Acceptance 11 at its root: hours kept before the ruling are dropped as
/// the file is read, a run in one position keeps its own, and the hours
/// read again come back from their file.
#[test]
fn hours_kept_before_the_ruling_are_left_out() {
    let run = made(slow_run(600.0, 84.0 * 60.0));
    let mut old = run.results();
    old.hours = hours(&run.log, None, &[], &[], 0.0, run.end_s);
    assert!(old.hours[1].amplitude_deg.unwrap() > 279.0);
    let mut read = Results::from_json(&old.to_json()).unwrap();
    assert!(read.hours_left_out() && read.hours.is_empty());
    read.read_hours(&run.sound());
    assert!(!read.hours_left_out());
    near(&read.hours[0], 260.0, (0.5, 0.2));
    let kept = Results::from_json(&read.to_json()).unwrap();
    assert!(!kept.hours_left_out());
    near(&kept.hours[0], 260.0, (0.5, 0.2));
}

/// A visit read over a minute, its beat error `ms` from `source`.
fn visit(position: &str, ms: f64, source: BeatErrorSource) -> Read {
    Read {
        position: position.into(),
        rate: Some(1.0),
        amplitude: Some(250.0),
        beat_error: Some((ms, source)),
        ses: FigureSes {
            rate: Some(0.3),
            amplitude: Some(0.4),
            beat_error: Some(0.04),
        },
        caveats: Vec::new(),
        read_s: 60.0,
    }
}

/// A round's beat error is of one source, and an hour's never mixes two.
/// A round that mixes them has no say in the hour's source.
#[test]
fn an_hours_beat_error_never_mixes_its_sources() {
    use BeatErrorSource::{Drop, Unlock};
    let mixed = vec![visit("DU", 0.9, Unlock), visit("DD", 0.5, Drop)];
    let unlock = vec![visit("DU", 0.3, Unlock), visit("DD", -0.1, Unlock)];
    let drop = vec![visit("DU", 0.8, Drop), visit("DD", 0.6, Drop)];
    let h = hour_from(&[mixed.clone(), unlock, drop.clone()], 0, H, 28_800);
    assert!((h.beat_error_ms.unwrap() - 0.1).abs() < 1e-12);
    assert_eq!(h.beat_error_source, Some(Unlock));
    // √(0.04² + 0.04²) / 2 for its one round; the rate's has three.
    assert!((h.beat_error_se.unwrap() - 0.04 / 2f64.sqrt()).abs() < 1e-12);
    assert!((h.rate_se.unwrap() - 0.3 / 6f64.sqrt()).abs() < 1e-12);
    let h = hour_from(&[mixed, drop], 0, H, 28_800);
    assert_eq!(h.beat_error_source, Some(Drop));
    assert!((h.beat_error_ms.unwrap() - 0.7).abs() < 1e-12);
}

/// A last part hour shorter than the round whose middle it holds is read
/// whole, never more than its own length.
#[test]
fn an_hour_is_never_read_for_longer_than_it_lasts() {
    let round = ["DU", "DD"].map(|p| visit(p, 0.4, BeatErrorSource::Unlock));
    let h = hour_from(&[round.to_vec()], 3, 90.0, 28_800);
    assert_eq!((h.read_s, h.read_share()), (90.0, Some(1.0)));
}

/// A round's visits, each too short for its own ±, read the same from the
/// sound near the round as from the whole run's: the first round, which
/// borrows from the sound after it, and the last, from before.
#[test]
fn a_round_reads_as_it_does_in_the_whole_run() {
    // Rounds of 2 min measured, under the 5 min a rate's noise takes.
    let mut run = made(Make {
        list: &["DU", "CL"],
        end_s: H,
        ..default_run()
    });
    // Another watch heard for a while in the first visit (#3450).
    let other = OtherRate {
        bph: 21_600,
        from_s: 30.0,
        to_s: 45.0,
    };
    crate::other_rate::leave_out(&mut run.log, vec![other]);
    let sound = run.sound();
    let masked = left_out(run.cycle.visits(), run.end_s);
    let stops = measured(run.cycle.visits(), run.end_s);
    let closed = run.cycle.rounds(&[]).unwrap().closed();
    for round in [&closed[0], closed.last().unwrap()] {
        let read = round_read(&sound, &masked, &stops, round);
        for (s, r) in round.iter().zip(read) {
            let span = (s.from_s, s.to_s);
            let m = session::measure_reading(&run.log, None, &[], &masked, span, &stops);
            assert_eq!((r.rate, r.amplitude), (m.rate_s_per_day, m.amplitude_deg));
            assert_eq!(r.caveats, m.caveats);
            let (near, whole) = (r.ses, FigureSes::of(&m));
            assert!(whole.rate.is_some() && whole.amplitude.is_some());
            assert_eq!(near.rate, whole.rate, "{} at {span:?}", s.position);
            assert_eq!(
                near.amplitude, whole.amplitude,
                "{} at {span:?}",
                s.position
            );
            assert_eq!(
                near.beat_error, whole.beat_error,
                "{} at {span:?}",
                s.position
            );
        }
    }
}

/// Acceptance 12: the ± holds the true mean at ±1.96 SE in 90% to 99% of
/// hours, on 200 seeds of noise independent from window to window: 1.5°
/// on each amplitude window, 2 s/d on each 10 s of rate and 0.05 ms on
/// each beat error. Two rounds of the default minute, each visit's ±
/// borrowed.
#[test]
fn an_hours_plus_minus_covers_the_true_mean() {
    const SEEDS: u64 = 200;
    let steady = made(Make {
        times: (20.0, 60.0, 0.0),
        end_s: 970.0,
        ..default_run()
    });
    let held_on = |seed: u64| -> [bool; 3] {
        let mut run = steady.clone();
        let mut rng = Rng::new(seed ^ 0x3430_0012);
        let rates: Vec<f64> = (0..97).map(|_| 2.0 * rng.normal()).collect();
        for b in &mut run.log.beats {
            // A watch that gains beats early.
            let k = (b.time / 10.0) as usize;
            let part = rates[k.min(96)] * (b.time - 10.0 * k as f64);
            b.time -= (10.0 * rates[..k.min(96)].iter().sum::<f64>() + part) / 86_400.0;
        }
        for w in &mut run.log.amplitude_windows {
            let position = run.cycle.position_at(w.start_s).unwrap();
            let a = watch(position).0 + 1.5 * rng.normal();
            (w.even_deg, w.odd_deg) = (Some(a), Some(a));
            w.beat_error_unlock_ms = Some(0.4 + 0.05 * rng.normal());
        }
        let of = |v: Option<f64>, se: Option<f64>, truth: f64| {
            (v.unwrap() - truth).abs() <= 1.96 * se.unwrap()
        };
        let h = &run.hours()[0];
        [
            of(h.amplitude_deg, h.amplitude_se, 260.0),
            of(h.rate_s_per_day, h.rate_se, 0.0),
            of(h.beat_error_ms, h.beat_error_se, 0.4),
        ]
    };
    // Four threads, as a debug build reads the 2,400 visits slowly.
    let held_on = &held_on;
    let held: Vec<[bool; 3]> = std::thread::scope(|s| {
        let parts: Vec<_> = (0..4)
            .map(|p| s.spawn(move || (p..SEEDS).step_by(4).map(held_on).collect::<Vec<_>>()))
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    let shares = [0, 1, 2].map(|q| held.iter().filter(|h| h[q]).count() as f64 / SEEDS as f64);
    println!("amplitude, rate, beat error: {shares:?}");
    assert!(
        shares.iter().all(|s| (0.90..=0.99).contains(s)),
        "amplitude, rate, beat error: {shares:?}"
    );
}

/// A row by round has the mean of what was logged in it, from its own
/// start, as an hour does.
#[test]
fn a_round_has_its_own_temperature() {
    let run = made(slow_run(900.0, 4.0 * H));
    let rows = run.hours();
    assert!(rows.len() >= 2 && rows[1].start_s.is_some());
    let turn_s = rows[1].start_s.unwrap();
    let c = Log::of_rows((0..1440).map(|i| {
        let middle = f64::from(10 * i + 5);
        if middle < turn_s {
            22.0
        } else {
            24.0
        }
    }));
    let rounds = run.cycle.rounds(&run.pauses).unwrap();
    let sound = Sound {
        temperature: &c,
        ..run.sound()
    };
    let visits = run.cycle.visits();
    let with = hours_of_run(&sound, (0.0, run.end_s), 0, visits, Some(&rounds));
    let t: Vec<_> = with.iter().map(|h| h.temperature_c).collect();
    assert_eq!(t[..2], [Some(22.0), Some(24.0)]);
    assert_eq!(rows[0].temperature_c, None);
}
