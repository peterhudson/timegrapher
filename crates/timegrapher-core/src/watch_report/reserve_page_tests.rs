use super::*;
use crate::power_reserve::{Results, FILE, SCHEMA};
use crate::steadiness::SeriesKind;
use list_tests::{after, beside, edit, pages as all_pages};
use serde_json::{json, Value};

/// A Power Reserve Test's take whose results are `own` over those of a run of
/// `hours`, its last one a half.
fn reserve(name: &str, hours: &[Value], own: Value) -> (PathBuf, Results) {
    let test = take(name, &SIX[..1], "{}");
    let dir = beside(&test, "2026-12-14 08.00 Reserve", &SIX[..1], None);
    let run_s = 3600.0 * hours.len() as f64 - 1800.0;
    let mut kept = json!({
        "schema": SCHEMA, "started_utc": "2026-12-14T16:00:00Z", "position": "DU",
        "sound_kept": true, "ending": "stopped", "first_beat_s": 0.1,
        "last_beat_s": run_s + 0.1, "run_s": run_s, "hours": hours,
    });
    for (k, v) in own.as_object().unwrap() {
        kept[k] = v.clone();
    }
    // The session file's say on the wind is the one that counts.
    if let Some(h) = own["wind_h"].as_f64() {
        let wind = format!("settle_s = 0.0\nwind_h = {h:.1}");
        edit(&dir, |t| t.replace("settle_s = 0.0", &wind));
    }
    std::fs::write(dir.join(FILE), kept.to_string()).unwrap();
    let r = crate::power_reserve::read_whole(&dir).unwrap().unwrap();
    (dir, r)
}

/// Hour `i`, its amplitude falling from 280° by one each hour.
fn hour(i: usize, own: Value) -> Value {
    let mut h = json!({
        "hour": i, "span_s": 3600.0, "rate_s_per_day": 2.0 + 0.3 * (i % 3) as f64, "amplitude_deg": 280.0 - i as f64,
        "beat_error_ms": 0.1, "rate_se": 0.2, "amplitude_se": 1.0, "read_s": 3600.0,
    });
    for (k, v) in own.as_object().unwrap() {
        h[k] = v.clone();
    }
    h
}

fn hours(n: usize, own: impl Fn(usize) -> Value) -> Vec<Value> {
    let mut all: Vec<Value> = (0..n).map(|i| hour(i, own(i))).collect();
    all[n - 1]["span_s"] = json!(1800.0);
    all
}

/// The report on the take in `dir` with a page for it, and its texts.
fn report(dir: &Path) -> (Sheet<'static>, Vec<Vec<String>>) {
    let report = Template {
        take_pages: TakePages::Results,
        ..Template::new("Standard")
    };
    let shop = Shop::default();
    let about = about(None, &report, &shop);
    let takes = [dir.to_path_buf()];
    let (title, parts) = list::read(&takes, &about).unwrap();
    let sheet = draw(&title, &parts, &[], (&shop, None), about.paper, &[]);
    (sheet, all_pages(&takes, &about))
}

/// The texts of the page of `r`, a run of the take in `dir`, its readings as
/// `change` leaves them.
fn drawn(dir: &Path, r: &Results, change: impl Fn(&mut Vec<Reading>)) -> String {
    with_session(dir, PositionNames::Crown, |s| {
        let (report, shop) = (Template::new("Standard"), Shop::default());
        let about = about(None, &report, &shop);
        let title = title(s, dir, &about);
        let mut readings = s.readings.clone();
        change(&mut readings);
        let page = reserve_page::page(&title, r, &readings, about.names);
        let parts = [Part::Take(Box::new(page))];
        let sheet = draw(&title, &parts, &[], (&shop, None), about.paper, &[]);
        let texts = texts(&sheet).into_iter().flatten().map(|t| t.1);
        texts.collect::<Vec<_>>().join(" ")
    })
    .unwrap()
}

fn done(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

/// The figures a run is known by are its length, its first hour's amplitude
/// and the amplitude of the hour a day on, each with its ±; then a chart of
/// each of rate, amplitude and temperature, and what the app says of the run.
#[test]
fn a_power_reserve_test_has_a_page_of_its_own() {
    let warm = |i| match i {
        3 => json!({}),
        _ => json!({ "temperature_c": 20.0 + i as f64 / 10.0 }),
    };
    let (dir, r) = reserve("reserve", &hours(30, warm), json!({}));
    let (_, pages) = report(&dir);
    assert_eq!(pages.len(), 2, "{pages:#?}");
    let page = &pages[1];
    let all = page.join("\n");
    assert!(all.contains("Power Reserve · 14 December 2026, 8:00 am"));
    assert_eq!(after(page, "Ran", 1), ["29 h 30 min"]);
    assert_eq!(after(page, "Amplitude, first hour", 2), ["280°", "± 1°"]);
    assert_eq!(
        after(page, "Amplitude 24 h after winding", 2),
        ["256°", "± 1°"]
    );
    let headings = ["Rate (s/d)", "Amplitude (°)", "Temperature (°C)"];
    let headings = headings.map(|h| h.replace(" (", ", each hour ("));
    let at = headings.map(|h| page.iter().position(|t| *t == h).expect("a chart"));
    assert!(at.is_sorted(), "{all}");
    // Every sixth hour is marked under each.
    assert_eq!(page.iter().filter(|t| *t == "18").count(), 3, "{all}");
    assert!(!page.contains(&"2".into()), "{all}");
    assert!(
        page.contains(&"+2.0".into()) || page.contains(&"+2".into()),
        "{all}"
    );
    let said = all.replace('\n', " ");
    assert!(said.contains(&r.sentence("Dial Up")), "{said}");
    assert!(said.contains(r.measured()), "{said}");
    let steps = "Each step is one hour. A gap is an hour with no figure. Hours are counted \
                 from the first beat heard. The band along the steps is their ±.";
    assert!(said.contains(steps), "{said}");
    assert!(
        !said.contains("grey") && !said.contains("bar") && !said.contains("came back"),
        "{said}"
    );
    done(&dir);
}

/// What is drawn: each hour across its own time and at its own height, a gap
/// where one has no figure, one far off the rest at the edge and counted, one
/// read from little of its hour in grey.
#[test]
fn each_hour_is_drawn_as_the_pane_has_it() {
    let thin = json!([{ "code": "reading_windows", "reading": "amplitude",
        "windows_used": 40, "windows_in_span": 1800 }]);
    let own = |i| match i {
        0 => json!({ "caveats": thin }),
        5 => json!({ "rate_s_per_day": null, "amplitude_deg": null }),
        11 => json!({ "rate_s_per_day": -900.0 }),
        _ => json!({}),
    };
    let (dir, r) = reserve("reserve-steps", &hours(12, own), json!({}));
    let scale = chart_scale(&r, SeriesKind::Rate);
    assert_eq!(scale.off[11], Some(crate::power_reserve::OffSide::Below));
    let (sheet, pages) = report(&dir);
    let said = pages[1].join(" ");
    assert!(said.contains(&scale.off_words().unwrap()), "{said}");
    assert!(said.contains("A thick bar at a chart's edge is an hour off its scale."));
    assert!(said.contains("A grey step was read from only part of its hour."));
    let why = r.hours[0].thin(crate::confidence::Figure::Amplitude);
    let why = why.unwrap().long(None).unwrap();
    assert!(said.contains(&format!("Amplitude, first hour: {why}")));
    assert!(said.contains("Amplitude 24 h after winding – it ran for less"));

    let marks = &sheet.marks()[1];
    // The level steps, in the order drawn: from, to, height and colour.
    let steps: Vec<(f32, f32, f32, u32)> = (marks.iter())
        .filter_map(|m| match *m {
            Mark::Line {
                from,
                to,
                width,
                colour,
            } if width > 1.1 && from.1 == to.1 => Some((from.0, to.0, from.1, colour)),
            _ => None,
        })
        .collect();
    assert_eq!(steps.len(), 22, "eleven hours of each");
    let (rate, amplitude) = steps.split_at(11);
    let hour_w = rate[0].1 - rate[0].0;
    for chart in [rate, amplitude] {
        // The sixth has none, and the last is half as long.
        assert!((chart[5].0 - chart[4].1 - hour_w).abs() < 0.01, "{chart:?}");
        let last = chart[10];
        assert!((last.1 - last.0 - hour_w / 2.0).abs() < 0.01, "{chart:?}");
        assert!(chart[..5]
            .windows(2)
            .all(|p| (p[1].0 - p[0].1).abs() < 0.01));
    }
    // Each is joined to the next: of eleven, all but the last and the one
    // before the gap.
    let joins = |m: &&Mark| matches!(**m, Mark::Line { from, to, width, .. } if width > 1.1 && from.0 == to.0);
    assert_eq!(marks.iter().filter(joins).count(), 2 * 9);
    // Nothing joins the two sides of the gap.
    let over = |m: &&Mark| {
        matches!(**m, Mark::Line { from, to, width, .. }
        if width > 1.1 && from.0 == to.0 && (from.0 - rate[5].0).abs() < 0.01)
    };
    assert_eq!(marks.iter().filter(over).count(), 0);
    let bands = marks.iter().filter_map(|m| match *m {
        Mark::Block { place, colour } if colour == colour::LIGHT_RULE => Some(place),
        _ => None,
    });
    let bands: Vec<[f32; 4]> = bands.collect();
    assert_eq!(bands.len(), 22);
    let middle = bands[12][1] + bands[12][3] / 2.0;
    assert!(
        (middle - amplitude[1].2).abs() < 0.01,
        "its ± is either side"
    );
    assert!(amplitude.windows(2).all(|p| p[1].2 > p[0].2), "it falls");
    let down = amplitude[1].2 - amplitude[0].2;
    assert!((amplitude[10].2 - amplitude[0].2 - 11.0 * down).abs() < 0.01);
    assert_eq!(amplitude[0].3, colour::EARLIER);
    assert!(amplitude[1..]
        .iter()
        .chain(rate)
        .all(|s| s.3 == colour::INK));
    let bars = marks.iter().filter_map(|m| match *m {
        Mark::Block { place, colour } if colour == colour::INK => Some(place),
        _ => None,
    });
    let bars: Vec<[f32; 4]> = bars.collect();
    assert_eq!(bars.len(), 1, "{bars:?}");
    assert!((bars[0][0] - rate[10].0).abs() < 0.01);
    assert!((bars[0][1] + bars[0][3] - rate[10].2).abs() < 0.01);
    done(&dir);
}

fn chart_scale(r: &Results, kind: SeriesKind) -> crate::power_reserve::ChartScale {
    crate::power_reserve::chart_scale(&r.hours, kind, true).unwrap()
}

/// What limits a run is said on its page: an end before the watch stopped, a
/// start not at full wind, the beats' pauses, a rate on the sound card's own
/// clock, no rate at all, and hours left out or too short to draw.
#[test]
fn what_limits_the_run_is_said_on_its_page() {
    let says = |name: &str, hours: &[Value], own: Value| {
        let (dir, r) = reserve(name, hours, own);
        let (_, pages) = report(&dir);
        done(&dir);
        (r, pages[1].clone())
    };
    let clock = |_| json!({ "caveats": [{ "code": "clock_unknown" }] });
    let (r, page) = says(
        "reserve-cut",
        &hours(3, clock),
        json!({ "ending": "recording_failed", "wind_h": 24.0,
            "pauses": [{ "from_s": 4000.0, "to_s": 4100.0 }] }),
    );
    assert_eq!(after(&page, "Ran at least", 1), ["2 h 30 min"]);
    let all = page.join(" ");
    assert!(all.contains(&r.ending_text()), "{all}");
    assert!(all.contains("from 24 h after winding") && !all.contains("Power reserve "));
    assert!(all.contains("Beats stopped and came back 1 time on the way."));
    assert!(all.contains(UNCORRECTED), "{all}");

    let none = |_| json!({ "rate_s_per_day": null });
    let all = says("reserve-none", &hours(3, none), json!({})).1.join(" ");
    assert!(all.contains("No rate could be read in any hour."), "{all}");
    assert!(!all.contains("Rate, each hour") && !all.contains(UNCORRECTED));

    let all = says("reserve-short", &hours(1, |_| json!({})), json!({})).1;
    assert_eq!(after(&all, "Amplitude, first hour", 1), ["280°"]);
    let all = all.join(" ");
    assert!(all.contains("The run has no whole hour, so no hours are drawn."));
    assert!(!all.contains("each hour ("), "{all}");
}

/// A run turned through several positions names them, and its page says what
/// its hours are; rows of a round each are called so.
#[test]
fn a_turned_run_says_what_its_hours_are() {
    let cycle = |each_s: f64| {
        json!({ "positions": ["DU", "CD"], "settle_s": 20.0, "each_s": each_s, "visits": [],
            "pause_positions": [], "stopped_in": "CD" })
    };
    let own = |each_s| json!({ "position": "DU CD", "cycle": cycle(each_s), "hours_read": "whole_rounds" });
    let mean = |_| json!({ "mean_of": { "positions": 2, "rounds": 5 } });
    let (dir, r) = reserve("reserve-turned", &hours(3, mean), own(60.0));
    let all = report(&dir).1[1].join(" ");
    done(&dir);
    assert!(all.contains("in Dial Up, Crown Down."), "{all}");
    assert!(all.contains(&r.cycle.as_ref().unwrap().text(PositionNames::Crown)));
    assert!(all.contains(&r.hours_words().unwrap()), "{all}");

    let round = |i: usize| {
        json!({ "start_s": 5400.0 * i as f64, "span_s": 5400.0, "hour": 3 * i / 2,
            "mean_of": { "positions": 2, "rounds": 1 } })
    };
    let rows: Vec<Value> = (0..20).map(|i| hour(i, round(i))).collect();
    let (dir, _) = reserve("reserve-rounds", &rows, own(2680.0));
    let page = report(&dir).1.remove(1);
    done(&dir);
    assert_eq!(after(&page, "Amplitude, first round", 1), ["280°"]);
    // The round from 24 h on, the seventeenth.
    assert_eq!(after(&page, "Amplitude 24 h after winding", 1), ["264°"]);
    assert!(page.contains(&"Rate, each round (s/d)".into()), "{page:#?}");
    assert!(page
        .join(" ")
        .contains("Each step is one whole round, the mean of 2 positions."));
}

/// A run of less than a round has nothing drawn, and its page says so and not
/// what a step is; one whose kept hours don't follow its rounds says that.
#[test]
fn a_turned_run_with_nothing_drawn_says_why() {
    let cycle = json!({ "positions": ["DU", "CD"], "settle_s": 20.0, "each_s": 2680.0,
        "visits": [], "pause_positions": [], "stopped_in": "CD" });
    let part = json!({ "start_s": 0.0, "span_s": 1800.0, "rate_s_per_day": null,
        "amplitude_deg": null, "beat_error_ms": null, "mean_of": { "positions": 2, "rounds": 0 } });
    let own = json!({ "position": "DU CD", "cycle": cycle, "hours_read": "whole_rounds" });
    let (dir, mut r) = reserve("reserve-part", &[hour(0, part)], own);
    let all = report(&dir).1[1].join(" ");
    assert!(
        all.contains("The run has no whole round, so no rounds are drawn."),
        "{all}"
    );
    assert!(!all.contains("Each step"), "{all}");

    // Left out for good, as where some of the take's sound is gone.
    let was = crate::power_reserve::ReadAt {
        lift_deg: 52.0,
        escapement: Default::default(),
        masked: Vec::new(),
    };
    r.leave_out(was);
    let all = drawn(&dir, &r, |_| {});
    done(&dir);
    assert!(all.contains(r.left_out_words().unwrap()), "{all}");
    assert!(!all.contains("Each step"), "{all}");
}

/// What is said of hours is said of rounds where the rows are rounds.
#[test]
fn rows_of_rounds_are_called_rounds() {
    let cycle = json!({ "positions": ["DU", "CD"], "settle_s": 20.0, "each_s": 2680.0,
        "visits": [], "pause_positions": [], "stopped_in": "CD" });
    let own = json!({ "position": "DU CD", "cycle": cycle, "hours_read": "whole_rounds" });
    let thin = json!([{ "code": "reading_windows", "reading": "amplitude",
        "windows_used": 40, "windows_in_span": 1800 }]);
    let round = |i: usize| {
        json!({ "start_s": 5400.0 * i as f64, "span_s": 5400.0, "hour": 3 * i / 2,
            "rate_s_per_day": null, "caveats": thin,
            "amplitude_deg": if i == 8 { 60.0 } else { 280.0 - i as f64 },
            "mean_of": { "positions": 2, "rounds": 1 } })
    };
    let rows: Vec<Value> = (0..12).map(|i| hour(i, round(i))).collect();
    let (dir, _) = reserve("reserve-called", &rows, own);
    let all = report(&dir).1[1].join(" ");
    done(&dir);
    for said in [
        "read from only part of its round.",
        "edge is a round off its scale.",
        "No rate could be read in any round.",
    ] {
        assert!(all.contains(said), "{said}: {all}");
    }
}

/// What limits single figures is said too: an hour a day on that was not
/// read, or read from little; why no hour has a rate; estimates; and with no
/// ± there is no word of a band.
#[test]
fn what_limits_an_hours_figures_is_said() {
    let says = |name: &str, own: &dyn Fn(usize) -> Value| {
        let (dir, r) = reserve(name, &hours(30, own), json!({}));
        let page = report(&dir).1.remove(1);
        done(&dir);
        (r, page)
    };
    let few = |reading: &str, used: u32| {
        json!([{ "code": "reading_windows", "reading": reading,
            "windows_used": used, "windows_in_span": 1800 }, { "code": "coaxial_estimate" }])
    };
    let (r, page) = says("reserve-thin", &|i| match i {
        24 => json!({ "caveats": few("amplitude", 40) }),
        _ => json!({}),
    });
    let why = r.hours[24].thin(crate::confidence::Figure::Amplitude);
    let why = why.unwrap().long(None).unwrap();
    let all = page.join(" ");
    assert!(
        all.contains(&format!("Amplitude 24 h after winding: {why}")),
        "{all}"
    );
    let estimate = crate::power_reserve::estimate_note(&r.hours).unwrap();
    assert!(all.contains(estimate), "{all}");

    let none = json!({ "amplitude_deg": null, "amplitude_se": null, "rate_se": null,
        "rate_s_per_day": null, "caveats": few("rate", 1) });
    let (r, page) = says("reserve-unread", &|_| none.clone());
    assert_eq!(
        after(&page, "Amplitude 24 h after winding", 2),
        ["–", "not read"]
    );
    let why = crate::measure::no_rate(&r.hours[0].caveats).unwrap();
    let why = format!(
        "No rate could be read in any hour. {}",
        why.long(None).unwrap()
    );
    let all = page.join(" ");
    assert!(all.contains(&why) && !all.contains("The band"), "{all}");
}

/// The hours' rates are corrected as the take's readings are, each position
/// named as in the rest of the report where they differ.
#[test]
fn the_clocks_correction_is_said_by_position_where_it_differs() {
    let (dir, r) = reserve("reserve-clock", &hours(3, |_| json!({})), json!({}));
    let said = |second: f64| {
        drawn(&dir, &r, |readings| {
            readings.push(readings[0].clone());
            readings[1].position = Position::parse("CD").unwrap();
            for (r, ppm) in readings.iter_mut().zip([20.0, second]) {
                let (from, sd) = (ClockFrom::Usb, None);
                r.measurement.clock_applied = Some(ClockApplied { from, ppm, sd });
            }
        })
    };
    let (same, other) = (said(20.0), said(-20.0));
    done(&dir);
    assert!(same.contains("The rate is corrected by +1.7 s/d"), "{same}");
    assert!(!same.contains("Dial Up: "), "{same}");
    assert!(
        other.contains("Dial Up: The rate is corrected by +1.7"),
        "{other}"
    );
    assert!(
        other.contains("Crown Down: The rate is corrected by"),
        "{other}"
    );
}

/// With no pages for takes there is its line alone.
#[test]
fn a_report_without_pages_for_takes_has_none_for_it() {
    let (dir, _) = reserve("reserve-off", &hours(3, |_| json!({})), json!({}));
    let (report, shop) = (Template::new("Summary"), Shop::default());
    let pages = all_pages(std::slice::from_ref(&dir), &about(None, &report, &shop));
    assert_eq!(pages.len(), 1, "{pages:#?}");
    done(&dir);
}

/// The figure a day on is counted from the full wind, and never from the first
/// beat where the two are apart; a long take, whose wind isn't known, counts
/// from its first beat and says so.
#[test]
fn a_day_on_is_counted_from_the_wind() {
    let says = |n: usize, own: Value, name: &str| {
        let (dir, _) = reserve("reserve-day", &hours(n, |_| json!({})), own);
        let page = report(&dir).1.remove(1);
        done(&dir);
        after(&page, name, 2).to_vec()
    };
    let wound = "Amplitude 24 h after winding";
    let plan = || json!({ "wind_s": 10_800.0 });
    assert_eq!(says(23, plan(), wound), ["259°", "± 1°"]);
    assert_eq!(says(30, plan(), wound), ["259°", "± 1°"]);
    for (h, want) in [
        (5.0, ["261°", "± 1°"]),
        (24.0, ["280°", "± 1°"]),
        (30.0, ["–", "it began later"]),
    ] {
        assert_eq!(says(30, json!({ "wind_h": h }), wound), want, "{h}");
    }
    let short = json!({ "wind_h": 5.0 });
    assert_eq!(says(12, short, wound), ["–", "it ran for less"]);
    let long = says(
        30,
        json!({ "source": "long_take" }),
        "Amplitude, 24 h into the run",
    );
    assert_eq!(long, ["256°", "± 1°"]);
}

/// A correction that isn't of the take's own sound is said without its size,
/// as the hours may have been read with another.
#[test]
fn a_stored_correction_is_said_without_its_size() {
    let (dir, _) = reserve("reserve-stored", &hours(3, |_| json!({})), json!({}));
    edit(&dir, |t| format!("card_ppm_fast = 100.0\n{t}"));
    let said = report(&dir).1[1].join(" ");
    done(&dir);
    assert!(said.contains("The rate is corrected for the sound card's clock, measured or entered"));
    assert!(!said.contains("corrected by"), "{said}");
}

/// An hour written with a number far too large is a few marks on the hours'
/// axis, not one each two days until memory runs out.
#[test]
fn an_hour_far_out_ends_the_page() {
    for far in [
        json!({ "hour": 4_000_000_000_u32 }),
        json!({ "span_s": 1e300 }),
    ] {
        let own = |i| if i == 1 { far.clone() } else { json!({}) };
        let (dir, _) = reserve("reserve-far", &hours(3, own), json!({}));
        let marks = report(&dir).0.marks()[1].len();
        done(&dir);
        assert!(marks < 200, "{marks}");
    }
}
