//! The plain-words lead of a result: the readings with their standard
//! errors, what limits them, and, for a multi-position test, the
//! characteristic values with what each one compares. It comes before the
//! JSON, so a model reads it first and does not have to find the caveats
//! in the document, or guess which amplitude difference is which. Facts
//! only: no grades or verdicts.

use serde_json::Value;

pub(crate) use timegrapher_core::reading_text::position_name;
use timegrapher_core::reading_text::{figures, values};

fn signed(v: f64, digits: usize) -> String {
    timegrapher_core::library::signed_text(v, digits)
}

/// The rate the CLI chose: corrected for the sound card's clock where the
/// document says which correction it applied (`clock`: one stored or
/// given, else the recording's USB lines), else as read on the card's
/// clock. The choice is the CLI's; this only reads it.
fn analyze_rate(doc: &Value) -> Option<(f64, String)> {
    if let Some(rate) = doc["clock"]["rate_s_per_day"].as_f64() {
        let source = doc["clock"]["from"]
            .as_str()
            .unwrap_or("correction supplied by the CLI");
        Some((
            rate,
            format!("corrected for the sound card's clock ({source})"),
        ))
    } else {
        doc["overall"]["rate_s_per_day"]
            .as_f64()
            .map(|rate| (rate, "on the sound card's clock".into()))
    }
}

/// The whole recording's beat error from the drop: its overall fit's.
fn analyze_drop(doc: &Value) -> Option<f64> {
    doc["overall"]["beat_error_ms"].as_f64()
}

fn count(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The folders the library scan couldn't read, as a sentence; empty when
/// there are none.
fn unreadable(doc: &Value) -> String {
    match doc["unreadable"].as_array().map_or(0, Vec::len) {
        0 => String::new(),
        n => format!(
            " {} in the library couldn't be read (`unreadable`).",
            count(n as u64, "folder", "folders")
        ),
    }
}

/// `watches list`: how many watches and takes, and what waits in Unsorted.
fn watches(doc: &Value) -> String {
    let list = doc["watches"].as_array().cloned().unwrap_or_default();
    let takes: u64 = list.iter().filter_map(|w| w["takes"].as_u64()).sum();
    let mut s = format!(
        "{}, {}.",
        count(list.len() as u64, "watch", "watches"),
        count(takes, "take", "takes")
    );
    match doc["unsorted"].as_u64().unwrap_or(0) {
        0 => {}
        n => {
            s += &format!(
                " {} in Unsorted, made with Quick Listen.",
                count(n, "take waits", "takes wait")
            )
        }
    }
    // The app's library may have been moved elsewhere (#3907).
    if let (true, Some(at)) = (list.is_empty(), doc["library"].as_str()) {
        s += &format!(
            " The folder read was {at}. A library moved elsewhere in the app's Settings \
             has to be named with `library`."
        );
    }
    s + &unreadable(doc)
}

/// `watches show`: the watch and how many takes it has, how many kept
/// only their analysis, and the newest.
fn watch(doc: &Value) -> String {
    let takes = doc["takes"].as_array().cloned().unwrap_or_default();
    let name = if doc["unsorted"] == true {
        "Unsorted (Quick Listen takes)".to_string()
    } else {
        doc["name"].as_str().unwrap_or("The watch").to_string()
    };
    let mut s = format!("{name}: {}", count(takes.len() as u64, "take", "takes"));
    let only = takes.iter().filter(|t| t["audio"] == false).count() as u64;
    if only > 0 {
        s += &format!(", {only} kept as their analysis only");
    }
    let newest = takes.first().unwrap_or(&Value::Null);
    if let Some(t) = newest["started_utc"].as_str() {
        s += &format!("; the newest started {t}");
    } else if let Some(t) = newest["named_start"].as_str() {
        s += &format!("; the newest started {t} by its folder's name");
    }
    s += ".";
    s + &unreadable(doc)
}

/// The lead for `analyze`, `session`, `record` and `series` documents;
/// `None` for others. Where a setting came from is the document's word,
/// never guessed from the tool call's arguments (#1648).
pub fn lead(doc: &Value) -> Option<String> {
    let schema = doc["schema"].as_str().unwrap_or("");
    let mut lines = Vec::new();
    if schema.starts_with("timegrapher.record/") {
        return Some(take(doc));
    }
    if schema.starts_with("timegrapher.series/") {
        return with_limits(series(doc).into_iter().collect(), doc);
    }
    // A long run's figures are the JSON's; the lead says only what limits them.
    if schema.starts_with("timegrapher.long/") {
        return with_limits(Vec::new(), doc);
    }
    if schema.starts_with("timegrapher.watches/") {
        return Some(watches(doc));
    }
    if schema.starts_with("timegrapher.watch/") {
        return Some(watch(doc));
    }
    if schema.starts_with("timegrapher.analyze/") {
        lines.extend(take_lines(&doc["take"]));
        if doc["take"]["readings"].is_array() {
            lines.push("The whole file read alone (no settling):".to_string());
        }
        if doc["watch_heard"] == false {
            lines.push(crate::caveats::no_regular_beat(
                doc,
                doc["bph_set"].as_f64(),
            ));
        } else {
            let selected = analyze_rate(doc);
            let found = values(doc, selected.as_ref().map(|r| r.0), analyze_drop(doc));
            if let Some(r) = figures(doc, found) {
                lines.push(format!("Readings: {r}."));
            }
            if let Some((_, basis)) = selected {
                lines.push(format!("Rate basis: {basis}."));
            }
        }
    } else if schema.starts_with("timegrapher.session/") {
        if let Some(l) = power_reserve(&doc["power_reserve"]) {
            lines.push(l);
        }
        lines.extend(doc["report"]["test_note"].as_str().map(String::from));
        lines.push("Readings by position:".to_string());
        lines.extend(position_lines(&doc["readings"]));
        // Core's line, where a temperature was given (#739).
        lines.extend(doc["report"]["temperature"].as_str().map(String::from));
        lines.extend(left_out_lines(&doc["left_out"]));
        let states = doc["report"]["states"].as_array();
        for s in states.into_iter().flatten() {
            lines.push(characteristic_values(s, &doc["report"]));
        }
        // Core's own words for what they leave out (#3153).
        lines.extend(doc["report"]["six_note"].as_str().map(String::from));
        lines.extend(poise_lines(&doc["poise"]));
        // The two-amplitude comparison, whole, in core's words (#2672).
        if let Some(text) = doc["poise_compare"]["text"].as_str() {
            lines.push(format!(
                "Dynamic Poise at two amplitudes (`poise_compare`): {text}"
            ));
        }
        // The trial correction, whole, in core's words, or why none (#2672).
        let trial = &doc["poise_trial"];
        if let Some(text) = trial["correction"]["text"]
            .as_str()
            .or(trial["error"].as_str())
        {
            lines.push(format!(
                "Dynamic Poise trial correction (`poise_trial`): {text}"
            ));
        }
    } else {
        return None;
    }
    with_limits(lines, doc)
}

/// One line for each state of wind's Dynamic Poise fit, in core's words
/// (`fit.text`), as the app's pane says it (#1474).
fn poise_lines(list: &Value) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let text = p["fit"]["text"].as_str()?;
            // `wind_h` null: the wind was not given (#1665).
            let when = timegrapher_core::reading_text::state_words(
                p.get("wind_h")?.as_f64(),
                p["run"].as_str(),
            );
            Some(format!("Dynamic Poise, {when} (`poise`): {text}"))
        })
        .collect()
}

/// One line for each of `session`'s readings: its position, and its
/// figures or that no regular beat was found.
fn position_lines(list: &Value) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let m = &r["measurement"];
            let mut name = position_name(r["position"].as_str().unwrap_or(""));
            if let Some(h) = r["wind_h"].as_f64().filter(|h| *h > 0.0) {
                name += &format!(" after {h} h");
            } else if let Some(run) = r["run"]["text"].as_str() {
                name += &format!(" {run}");
            }
            use timegrapher_core::complication::{named, Stretch};
            let stretch = Stretch::from_saved(r["complication"].as_str());
            let name = named(name, stretch);
            let said = timegrapher_core::reading_text::measurement(m);
            format!("- {name}: {said}")
        })
        .collect()
}

/// A `session` reading's figures as the lead gives them ([`values`]).
#[cfg(test)]
fn session_figures(m: &Value) -> [Option<f64>; 3] {
    values(m, m["rate_s_per_day"].as_f64(), m["beat_error_ms"].as_f64())
}

/// What `analyze`'s `take` block says `session` reads of the file: a line
/// for each entry naming it, and for each left out. Empty with no block.
fn take_lines(take: &Value) -> Vec<String> {
    if take.is_null() {
        return Vec::new();
    }
    if let Some(error) = take["error"].as_str() {
        return vec![format!(
            "The session file in this file's folder couldn't be read for it ({error}); \
             the readings below are the whole file's."
        )];
    }
    let mut lines =
        vec!["The take's session file lists this file; `session` reads it:".to_string()];
    lines.extend(position_lines(&take["readings"]));
    lines.extend(left_out_lines(&take["left_out"]));
    lines
}

/// A line for each position left out (`left_out[]`), with its reason.
fn left_out_lines(list: &Value) -> Vec<String> {
    let line = |l: &Value| {
        let name = position_name(l["position"].as_str().unwrap_or(""));
        format!("- {name}: left out, {}", l["why"].as_str().unwrap_or(""))
    };
    list.as_array().into_iter().flatten().map(line).collect()
}

/// The figures the lead gives for each reading of an `analyze`
/// document's `take` block ([`session_figures`]).
#[cfg(test)]
pub fn take_figures(doc: &Value) -> Vec<[Option<f64>; 3]> {
    doc["take"]["readings"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| session_figures(&r["measurement"]))
        .collect()
}

/// The lead `lines` with what limits the readings after them, or `None`
/// when both are empty.
fn with_limits(mut lines: Vec<String>, doc: &Value) -> Option<String> {
    // A sentence the lead already says (no regular beat found) is not repeated.
    let limits: Vec<String> = crate::caveats::notes(doc)
        .into_iter()
        .filter(|l| !lines.contains(l))
        .collect();
    if !limits.is_empty() {
        lines.push(if doc["take"]["readings"].is_array() {
            "What limits the take's readings:".to_string()
        } else {
            "What limits these readings:".to_string()
        });
        lines.extend(limits.into_iter().map(|l| format!("- {l}")));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// A Power Reserve take's run, as the CLI's text gives it, with the stops
/// on the way and the hours read.
fn power_reserve(p: &Value) -> Option<String> {
    // Read as core reads the file, so the run counts as core counts it:
    // a plan Cycle's from the plan's full wind (#3272). As core words it,
    // a long take's run is never a power reserve, and a run no beat ended
    // names when its last beat was heard (#1895).
    let r = timegrapher_core::power_reserve::Results::from_json(&p.to_string()).ok()?;
    let mut s = r.sentence(&position_name(&r.position));
    let pauses = r.pauses.len() as u64;
    if pauses > 0 {
        s += &format!(
            " The beats stopped for 30 s or more and came back {} on the way.",
            if pauses == 1 {
                "once".to_string()
            } else {
                format!("{pauses} times")
            }
        );
    }
    let hours = r.hours.len() as u64;
    if hours > 0 {
        s += &match r.hours[0].start_s {
            Some(_) => format!(
                " Measured round by round: {} in `hours`.",
                count(hours, "row", "rows")
            ),
            None => format!(
                " Measured hour by hour: {} in `hours`.",
                count(hours, "hour", "hours")
            ),
        };
    }
    if let Some(w) = r.hours_words() {
        s += &format!(" {w}");
    }
    Some(s)
}

/// A recorded take: what was recorded, what its quick check measured, the
/// lift angle and where it came from, the beats found and clipped, and the
/// test it joined. Facts only: no grades.
fn take(doc: &Value) -> String {
    let c = &doc["check"];
    let pos = position_name(doc["position"].as_str().unwrap_or(""));
    let mut lines = vec![match doc["seconds"].as_f64() {
        Some(s) => format!("Recorded {pos} for {s:.0} s."),
        None => format!("Recorded {pos}."),
    }];
    // In the words of `record`'s own report (#4755).
    if let Some(why) = c["input_failed"].as_str() {
        let why = why.trim_end_matches('.');
        lines.push(format!("The input failed, which ended the take: {why}."));
    }
    let window = match (c["from_s"].as_f64(), c["to_s"].as_f64()) {
        (Some(a), Some(b)) => format!(" from {a:.0} to {b:.0} s"),
        _ => String::new(),
    };
    if c["watch_heard"] == false {
        let m = crate::caveats::check_measured(c);
        let said = crate::caveats::no_watch_said(&m, c["bph_set"].as_f64());
        // The beat rate heard, where one is named, is not the whole take's.
        let named = |c: &Value| c["code"] == "set_rate_disagrees";
        let over = match c["caveats"].as_array() {
            Some(a) if a.iter().any(named) => "",
            _ => " over the whole take",
        };
        lines.push(format!("{said}{over}."));
    } else if let Some(reading) = figures(
        c,
        values(c, c["rate_s_per_day"].as_f64(), c["beat_error_ms"].as_f64()),
    ) {
        lines.push(format!("The check{window} measured {reading}."));
    }
    let settings = &doc["input"]["settings"];
    if let Some(l) = settings["lift_deg"].as_f64() {
        // Where `record` says the lift came from, not what this call
        // passed: a take's session file may give it (#1648).
        let assumed = "the amplitude depends on it";
        let from = match settings["lift_from"].as_str() {
            Some("given") => "as given".to_string(),
            Some("take") if settings["lift_known"] == true => {
                "the take's, from its session file".to_string()
            }
            Some("take") if l == timegrapher_core::take::DEFAULT_LIFT_DEG => format!(
                "the take's, the default it was first recorded with, not one set for \
                 the watch; {assumed}"
            ),
            // Any other unchecked value is the session file's own
            // assumption, never the default (#2476).
            Some("take") => format!(
                "the take's, assumed in its session file, not one set for the watch; \
                 {assumed}"
            ),
            Some("calibre") => match settings["calibre"].as_str() {
                Some(cal) => format!("the {cal}'s"),
                None => "the calibre's".to_string(),
            },
            _ => format!("the default, since no calibre or lift angle was given; {assumed}"),
        };
        lines.push(format!("Lift angle {l}°: {from}."));
    }
    // The beats only where they are counted: none where no watch is heard
    // or its verdict still waits (`beats_expected` null, Norm 148 on #2943).
    if let (Some(f), Some(e)) = (c["beats_found"].as_u64(), c["beats_expected"].as_u64()) {
        lines.push(format!("{f} of {e} expected beats were found."));
    }
    lines.extend(crate::caveats::notes(doc));
    if let Some(n) = c["clipping"]["beats"].as_u64() {
        let pct = c["clipping"]["beat_fraction"].as_f64().unwrap_or(0.0) * 100.0;
        lines.push(if n == 0 {
            "No beats were clipped.".to_string()
        } else {
            let beats = if n == 1 { "beat" } else { "beats" };
            let were = if n == 1 { "was" } else { "were" };
            format!("{n} {beats} ({pct:.1}%) {were} clipped.")
        });
    }
    // Every take joins the test, whatever its sound: the clipping and
    // no-regular-beat facts above go with it.
    if let Some(file) = doc["session_file"].as_str() {
        lines.push("The take was added to the test.".to_string());
        // Without a folder the test's folder is new: the next position
        // goes into it.
        if let (Some(w), Some(dir)) = (
            doc["library_watch"].as_str(),
            std::path::Path::new(file).parent(),
        ) {
            lines.push(format!(
                "The test's folder, made among {w}'s takes, is {}.",
                dir.display()
            ));
        }
    }
    lines.retain(|l| !l.is_empty());
    lines.join(" ")
}

/// A long take's series: each one's headline as `series` words it, with
/// the readings behind it, then the findings' titles. Facts only: no word
/// or colour stands beside a headline.
fn series(doc: &Value) -> Option<String> {
    let mut lines = Vec::new();
    for s in doc["series"].as_array().into_iter().flatten() {
        let Some(h) = s["headline"].as_str() else {
            continue;
        };
        let (gap, unit) =
            timegrapher_core::steadiness::unit_after(s["unit"].as_str().unwrap_or(""));
        let mut facts = Vec::new();
        if let (Some(n), Some(step)) = (s["readings"].as_u64(), s["step_s"].as_f64()) {
            facts.push(format!("{n} readings of {step:.0} s"));
        }
        let mut say = |key: &str, what: &str| {
            if let Some(v) = s[key].as_f64() {
                facts.push(format!("{what} {v:.2}{gap}{unit}"));
            }
        };
        say("median", "median");
        say("sd", "SD");
        say("short_term_sd", "reading to reading");
        let h = h.trim_end_matches('.');
        // The steady headline already gives the readings, their median and
        // their scatter ("Rate: 360 10 s readings, median ..."), and the
        // too-short one says there are too few. Other headlines may name
        // readings too ("10 s readings are too coarse to show it") without
        // giving these figures, so the word alone is not the key.
        let stated = h.contains(" readings, median ") || h.contains("too few");
        // The first sentence is the series' own; any after it ("The rate
        // also repeats ...", "The beat timing repeats every 5.0 s ...")
        // says something more, so the figures go after the first. A later
        // sentence starts with a capital ("The", "Tick", "Tock"); a ". "
        // inside one, as in a user's wheel named "sec. wheel", does not.
        let end = h
            .match_indices(". ")
            .map(|(i, _)| i)
            .find(|&i| h[i + 2..].starts_with(|c: char| c.is_uppercase()));
        let (first, rest) = end.map_or((h, ""), |i| (&h[..i], &h[i + 2..]));
        let rest = if rest.is_empty() {
            String::new()
        } else {
            format!(" {rest}.")
        };
        lines.push(if facts.is_empty() || stated {
            format!("- {h}.")
        } else {
            format!("- {first} ({}).{rest}", facts.join("; "))
        });
    }
    if lines.is_empty() {
        return None;
    }
    lines.insert(0, "Series:".to_string());
    if let Some(clock) = doc.get("clock") {
        if clock.is_null() {
            lines.insert(
                1,
                "Readings are on the sound card's clock; no correction applied.".into(),
            );
        } else if let Some(ppm) = clock["ppm"].as_f64() {
            let from = clock["from"].as_str().unwrap_or("source unspecified");
            let drift = if clock["tracks_drift"].as_bool() == Some(true) {
                "; mapping follows drift"
            } else {
                ""
            };
            lines.insert(
                1,
                format!("Readings use clock correction {ppm:+.3} ppm ({from}{drift})."),
            );
        }
    }
    if let Some(supports) = doc["spectrum_support"].as_array() {
        for s in supports {
            let series = s["series"].as_str().unwrap_or("series");
            // Core's own words for what the FFT read.
            lines.push(match s["support"]["description"].as_str() {
                Some(d) => format!("{series}: {d}"),
                None => format!("FFT {series} input support was not recorded."),
            });
        }
    }
    let found: Vec<&str> = doc["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["title"].as_str())
        .collect();
    if !found.is_empty() {
        lines.push("Detected:".to_string());
        lines.extend(found.iter().map(|t| format!("- {t}")));
    }
    Some(lines.join("\n"))
}

/// Witschi's characteristic values for one state of wind, each named by
/// what it compares, with its field in the JSON.
fn characteristic_values(s: &Value, report: &Value) -> String {
    let at = match s["wind_h"].as_f64() {
        Some(h) if h > 0.0 => format!(" after {h} h"),
        Some(_) => String::new(),
        None => {
            let run = s["run"].as_str();
            format!(
                ", {}",
                timegrapher_core::reading_text::state_words(None, run)
            )
        }
    };
    // A test not of the six names what its largest difference is over.
    let read = s["positions"].as_array().into_iter().flatten();
    let read = read.filter(|p| p["rate_s_per_day"].is_number()).count();
    let difference = if report["test_positions"].is_array() {
        format!("largest rate difference over {read} stops")
    } else {
        "largest rate difference between any two positions".into()
    };
    let mut parts = Vec::new();
    let mut say = |key: &str, what: &str, unit: &str, digits: usize, sign: bool| {
        if let Some(v) = s[key].as_f64() {
            let v = if sign {
                signed(v, digits)
            } else {
                format!("{v:.digits$}")
            };
            parts.push(format!("- {what}: {v}{unit} ({key})"));
        }
    };
    say("x", "mean rate over the positions", " s/d", 1, true);
    say("d_rate", &difference, " s/d", 1, false);
    say(
        "dvh_rate",
        "vertical minus horizontal rate (mean of the crown positions minus mean of dial up and dial down)",
        " s/d",
        1,
        true,
    );
    say(
        "amplitude_mean",
        "mean amplitude over the positions",
        "°",
        0,
        false,
    );
    say(
        "d_amplitude",
        "largest amplitude difference between any two positions (not vertical against horizontal)",
        "°",
        1,
        false,
    );
    say(
        "dvh_amplitude",
        "vertical minus horizontal amplitude (mean of the crown positions minus mean of dial up and dial down)",
        "°",
        1,
        true,
    );
    let largest = &s["beat_error_max"];
    let position = largest["position"]
        .as_str()
        .and_then(timegrapher_core::session::Position::parse);
    if let (Some(position), Some(beat_error_ms)) = (position, largest["beat_error_ms"].as_f64()) {
        let m = timegrapher_core::session::LargestBeatError {
            position,
            beat_error_ms,
        };
        // With its ± (`beat_error_max_se_ms`, its position's, #2893),
        // written as core writes it under a table.
        let se = s["beat_error_max_se_ms"].as_f64();
        parts.push(format!(
            "- largest unsigned beat error over the positions: {} (beat_error_max{})",
            m.words_pm_in(se, timegrapher_core::position_names::PositionNames::Crown),
            if se.is_some() {
                ", beat_error_max_se_ms"
            } else {
                ""
            }
        ));
    }
    format!("Characteristic values{at}:\n{}", parts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn analyze_lead_honors_the_clis_selected_clock_basis() {
        let cases: Value =
            serde_json::from_str(include_str!("../tests/fixtures/analysis_rates.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let doc = case["doc"].clone();
            let before = doc.clone();
            let lead = lead(&doc).unwrap();
            assert!(
                lead.starts_with(case["expected_lead"].as_str().unwrap()),
                "{}: {lead}",
                case["name"]
            );
            assert!(
                lead.contains(case["expected_basis"].as_str().unwrap()),
                "{}: {lead}",
                case["name"]
            );
            assert_eq!(doc, before, "summary must not replace raw or USB readings");
        }
    }

    #[test]
    fn take_lines_use_the_shared_reading_words() {
        let cases: Value = serde_json::from_str(include_str!(
            "../../timegrapher-core/tests/fixtures/reading_text.json"
        ))
        .unwrap();
        for c in cases.as_array().unwrap() {
            let doc = json!({"schema": "timegrapher.session/1", "readings": [c]});
            let line = format!(
                "- {}: {}",
                c["position_text"].as_str().unwrap(),
                c["text"].as_str().unwrap()
            );
            let text = lead(&doc).unwrap();
            assert!(text.lines().any(|s| s == line), "{text}");
        }
    }

    #[test]
    fn a_recording_leads_with_its_readings() {
        let doc = json!({
            "schema": "timegrapher.analyze/2",
            "watch_heard": true,
            "overall": { "rate_s_per_day": 6.01, "beat_error_ms": -0.39 },
            "amplitude_deg": 269.6,
            "beat_error_unlock_ms": -0.4,
            "input": { "settings": { "lift_deg": 52.0 } },
            "confidence": { "rate": { "se": null },
                            "amplitude": { "se": 0.042 },
                            "beat_error": { "se": 0.004 } },
            "caveats": [{ "code": "lift_unknown" }],
        });
        let s = lead(&doc).unwrap();
        // Each figure at its place, its ± rounded up there; the rate has
        // no ± (#1470).
        assert!(
            s.starts_with(
                "Readings: rate +6.0 s/d, amplitude 270 ± 1°, beat error 0.40 ± 0.01 ms."
            ),
            "{s}"
        );
        for word in ["confidence", "poor", "fair", "good", "sure"] {
            assert!(!s.contains(word), "{word}: {s}");
        }
        assert!(
            s.contains("What limits these readings:\n- The lift angle is the default 52°"),
            "{s}"
        );
    }

    /// Positions are named as core names them, whichever of its codes
    /// or aliases the document gives (#691).
    #[test]
    fn positions_are_named_as_core_names_them() {
        assert_eq!(position_name("DU"), "Dial Up (DU)");
        assert_eq!(position_name("CB"), "Dial Down (DD)");
        assert_eq!(position_name("3H"), "Crown Up (CU, 3H)");
        assert_eq!(position_name("PU"), "Crown Up (CU, 3H)");
        assert_eq!(position_name("12H"), "Crown Right (CR, 12H)");
        assert_eq!(position_name("XX"), "XX");
    }

    /// A file its take lists leads with what `session` reads of it, entry
    /// by entry, before the whole file read alone.
    #[test]
    fn a_takes_file_leads_with_what_session_reads_of_it() {
        let doc = json!({
            "schema": "timegrapher.analyze/2",
            "watch_heard": true,
            "overall": { "rate_s_per_day": 6.01, "beat_error_ms": -0.39 },
            "amplitude_deg": 269.6,
            "take": {
                "session_file": "take/session.toml",
                "readings": [{ "position": "DU", "measurement": {
                    "rate_s_per_day": 5.2, "amplitude_deg": 281.0,
                    "beat_error_unlock_ms": null, "beat_error_ms": -0.3 } }],
                "left_out": [{ "position": "CU", "why": "nothing after settling" }],
            },
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.starts_with(
                "The take's session file lists this file; `session` reads it:\n\
                 - Dial Up (DU): rate +5.2 s/d, amplitude 281°, beat error 0.30 ms\n\
                 - Crown Up (CU, 3H): left out, nothing after settling\n\
                 The whole file read alone (no settling):\n\
                 Readings: rate +6.0 s/d, amplitude 270°, beat error 0.39 ms."
            ),
            "{s}"
        );
        assert_eq!(take_figures(&doc), [[Some(5.2), Some(281.0), Some(0.3)]]);
        let unread = json!({
            "schema": "timegrapher.analyze/2",
            "watch_heard": true,
            "overall": { "rate_s_per_day": 6.01 },
            "take": { "session_file": "take/session.toml", "error": "bad toml" },
        });
        let s = lead(&unread).unwrap();
        assert!(
            s.starts_with(
                "The session file in this file's folder couldn't be read for it (bad toml); \
                 the readings below are the whole file's.\nReadings: rate +6.0 s/d"
            ),
            "{s}"
        );
    }

    /// A session leads with each stop left out and why, after those read
    /// (Max 102 on #3606).
    #[test]
    fn a_session_leads_with_the_stops_left_out() {
        let why = "5 s measured after settling, 10 s needed";
        let doc = json!({
            "schema": "timegrapher.session/1",
            "readings": [{ "position": "DU", "measurement": {
                "rate_s_per_day": 5.2, "amplitude_deg": 281.0,
                "beat_error_unlock_ms": null, "beat_error_ms": -0.3 } }],
            "left_out": [{ "position": "6H", "why": why }],
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.starts_with(&format!(
                "Readings by position:\n\
                 - Dial Up (DU): rate +5.2 s/d, amplitude 281°, beat error 0.30 ms\n\
                 - Crown Left (CL, 6H): left out, {why}"
            )),
            "{s}"
        );
    }

    /// The limits of a file its take lists are the take readings' own, not
    /// the whole file's: a take read on a measured clock has no clock caveat.
    #[test]
    fn a_takes_file_is_limited_by_the_takes_readings() {
        let doc = json!({
            "schema": "timegrapher.analyze/2",
            "watch_heard": true,
            "overall": { "rate_s_per_day": 5.0 },
            "caveats": [{ "code": "clock_unknown" }],
            "take": {
                "session_file": "take/session.toml",
                "readings": [{ "position": "DU", "measurement": {
                    "rate_s_per_day": 3.3, "caveats": [{ "code": "lift_unknown" }] } }],
            },
        });
        let limits = crate::caveats::limits(&doc);
        assert_eq!(limits.len(), 1, "{limits:?}");
        assert_eq!(limits[0]["where"], "Dial Up (DU)");
        assert!(
            limits[0]["text"].as_str().unwrap().contains("lift angle"),
            "{limits:?}"
        );
        let s = lead(&doc).unwrap();
        assert!(
            s.contains("What limits the take's readings:\n- Dial Up (DU): The lift angle"),
            "{s}"
        );
        assert!(!s.contains("clock hasn't been measured"), "{s}");
    }

    /// The largest beat error is told with its position, in core's words
    /// (`LargestBeatError::words`, #2364), and left out when core gives none.
    #[test]
    fn the_largest_beat_error_names_its_position() {
        let doc = |max: Value| {
            json!({
                "schema": "timegrapher.session/1",
                "readings": [{ "position": "CH", "measurement": { "rate_s_per_day": 6.0 } }],
                "report": { "states": [{ "wind_h": 0.0, "x": 2.7, "beat_error_max": max }] },
            })
        };
        let s = lead(&doc(json!({ "position": "6H", "beat_error_ms": 0.7 }))).unwrap();
        assert!(
            s.contains("- largest unsigned beat error over the positions: 0.70 ms in Crown Left (CL, 6H) (beat_error_max)"),
            "{s}"
        );
        let s = lead(&doc(Value::Null)).unwrap();
        assert!(!s.contains("beat_error_max"), "{s}");
    }

    /// The largest beat error carries its ± as core writes it, rounded
    /// up (`beat_error_max_se_ms`, its position's, #2893), and names the
    /// field it is read from.
    #[test]
    fn the_largest_beat_error_carries_its_pm() {
        let doc = json!({
            "schema": "timegrapher.session/1",
            "readings": [],
            "report": { "states": [{ "wind_h": 0.0,
                "beat_error_max": { "position": "6H", "beat_error_ms": 0.7 },
                "beat_error_max_se_ms": 0.031 }] },
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.contains("- largest unsigned beat error over the positions: 0.70 ± 0.04 ms in Crown Left (CL, 6H) (beat_error_max, beat_error_max_se_ms)"),
            "{s}"
        );
    }

    #[test]
    fn the_two_amplitude_differences_are_told_apart() {
        let doc = json!({
            "schema": "timegrapher.session/1",
            "readings": [{ "position": "CH", "measurement": { "rate_s_per_day": 6.0,
                "amplitude_deg": 270.0, "beat_error_unlock_ms": 0.4 } }],
            "report": { "states": [{ "wind_h": 0.0, "d_amplitude": 28.4,
                "dvh_amplitude": -15.6, "x": 2.7, "d_rate": 4.2, "dvh_rate": -1.5 }] },
        });
        let s = lead(&doc).unwrap();
        assert!(s.contains("- Dial Up (DU): rate +6.0 s/d"), "{s}");
        for rate in ["+2.7 s/d (x)", "4.2 s/d (d_rate)", "-1.5 s/d (dvh_rate)"] {
            assert!(s.contains(rate), "{s}");
        }
        assert!(s.contains("largest amplitude difference between any two positions (not vertical against horizontal): 28.4° (d_amplitude)"), "{s}");
        assert!(s.contains("vertical minus horizontal amplitude (mean of the crown positions minus mean of dial up and dial down): -15.6° (dvh_amplitude)"), "{s}");
    }

    /// A test not of the six names how many stops its largest rate
    /// difference is over (#3727).
    #[test]
    fn a_chosen_sets_difference_names_its_stops() {
        let row = |p: &str, rate: f64| json!({ "position": p, "rate_s_per_day": rate });
        let state = json!({ "wind_h": 0.0, "x": 1.0, "d_rate": 4.0,
            "positions": [row("CB", 3.0), row("10H30", -1.0)] });
        let doc = |report: Value| json!({ "schema": "timegrapher.session/1", "readings": [], "report": report });
        let of_two = json!({ "test_positions": ["CB", "10H30"], "states": [state.clone()] });
        let s = lead(&doc(of_two)).unwrap();
        assert!(
            s.contains("- largest rate difference over 2 stops: 4.0 s/d (d_rate)"),
            "{s}"
        );
        let s = lead(&doc(json!({ "states": [state] }))).unwrap();
        assert!(
            s.contains("- largest rate difference between any two positions: 4.0"),
            "{s}"
        );
    }

    #[test]
    fn a_poise_fit_is_said_in_core_s_words() {
        let doc = json!({
            "schema": "timegrapher.session/2",
            "readings": [],
            "poise": [{ "wind_h": 0.0, "fit": { "text": "Fastest at 3H." } },
                      { "wind_h": 24.0, "fit": { "text": "Fastest at 6H." } },
                      { "wind_h": 24.5, "fit": { "text": "Fastest at 9H." } },
                      { "fit": { "text": "No state given." } }],
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.contains("Dynamic Poise, full wind (`poise`): Fastest at 3H."),
            "{s}"
        );
        assert!(
            s.contains("Dynamic Poise, 24 h after winding (`poise`): Fastest at 6H."),
            "{s}"
        );
        // Hours given to a half read as given (#1715).
        assert!(
            s.contains("Dynamic Poise, 24.5 h after winding (`poise`): Fastest at 9H."),
            "{s}"
        );
        assert!(!s.contains("No state given"), "{s}");
    }

    /// The two-amplitude comparison is said whole, in core's words, after
    /// the fits it compares (#2672); without one, nothing.
    #[test]
    fn the_two_amplitude_comparison_is_said_in_core_s_words() {
        let words = "Full wind at 290° against 24 h after winding at 170°. One heavy spot.";
        let doc = json!({
            "schema": "timegrapher.session/4",
            "readings": [],
            "poise": [{ "wind_h": 0.0, "fit": { "text": "Fastest at 3H." } }],
            "poise_compare": { "outcome": { "outcome": "agree" }, "text": words },
        });
        let s = lead(&doc).unwrap();
        let line = format!("Dynamic Poise at two amplitudes (`poise_compare`): {words}");
        assert!(s.contains(&line), "{s}");
        assert!(s.find("Fastest at 3H.") < s.find(&line), "{s}");
        let mut none = doc.clone();
        none.as_object_mut().unwrap().remove("poise_compare");
        assert!(!lead(&none).unwrap().contains("poise_compare"));
    }

    /// The trial correction is said whole, in core's words, or why it
    /// can't be given (#2672); without one, nothing.
    #[test]
    fn the_trial_correction_is_said_in_core_s_words() {
        let words = "Still needed: 0.4 to 0.9 times the trial.";
        let doc = json!({
            "schema": "timegrapher.session/4",
            "readings": [],
            "poise_trial": { "before": "a", "after": null, "correction": { "text": words } },
        });
        let line = format!("Dynamic Poise trial correction (`poise_trial`): {words}");
        assert!(lead(&doc).unwrap().contains(&line));
        let why = "The trial kept with a can't be read: bad";
        let unread = json!({
            "schema": "timegrapher.session/4",
            "readings": [],
            "poise_trial": { "error": why },
        });
        let line = format!("Dynamic Poise trial correction (`poise_trial`): {why}");
        assert!(lead(&unread).unwrap().contains(&line));
        let mut none = doc.clone();
        none.as_object_mut().unwrap().remove("poise_trial");
        assert!(!lead(&none).unwrap().contains("poise_trial"));
    }

    /// Core's line on the temperature typed in, whole, and nothing where
    /// none was given (#739).
    #[test]
    fn a_typed_temperature_is_given_in_cores_words() {
        let line = "Temperature: 22.5 °C, typed in.";
        let mut doc = json!({
            "schema": "timegrapher.session/5",
            "readings": [{ "position": "DU", "measurement": { "rate_s_per_day": 4.0 } }],
            "report": { "states": [], "temperature": line },
        });
        assert!(lead(&doc).unwrap().contains(line));
        doc["report"].as_object_mut().unwrap().remove("temperature");
        assert!(!lead(&doc).unwrap().contains("Temperature"));
    }

    /// A state whose wind was not given is said so, never as full wind
    /// (#1665).
    #[test]
    fn a_state_with_no_wind_given_is_said_so() {
        let doc = json!({
            "schema": "timegrapher.session/3",
            "readings": [],
            "poise": [{ "wind_h": null, "fit": { "text": "Fastest at 3H." } }],
            "report": { "states": [{ "wind_h": null, "x": 15.0 }] },
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.contains("Dynamic Poise, wind not given (`poise`): Fastest at 3H."),
            "{s}"
        );
        assert!(s.contains("Characteristic values, wind not given:"), "{s}");
        assert!(!s.contains("full wind"), "{s}");
    }

    /// The report's note that the characteristic values are over the six
    /// (core `SIX_ONLY_NOTE`, #3153) is said once, after the values; a
    /// report without it says nothing.
    #[test]
    fn figures_that_leave_out_a_position_read_say_so() {
        use timegrapher_core::session::SIX_ONLY_NOTE;
        let mut doc = json!({
            "schema": "timegrapher.session/4",
            "readings": [],
            "report": { "states": [{ "wind_h": null, "x": 4.0 }, { "wind_h": 24.0, "x": 5.0 }] },
        });
        assert!(!lead(&doc).unwrap().contains(SIX_ONLY_NOTE));
        doc["report"]["six_note"] = json!(SIX_ONLY_NOTE);
        let s = lead(&doc).unwrap();
        assert_eq!(s.matches(SIX_ONLY_NOTE).count(), 1, "{s}");
        let after = s.find("Characteristic values after 24 h").unwrap();
        assert!(s.find(SIX_ONLY_NOTE).unwrap() > after, "{s}");
    }

    /// Positions read over a run the stand turned through them are said to
    /// be over the run, never at full wind, with core's note once (#3440),
    /// and without it for a run read in one position (#3627).
    #[test]
    fn a_cycled_runs_readings_are_said_to_be_over_the_run() {
        let run = "over a 24 h run from full wind";
        let reading = |p: &str| {
            json!({ "position": p, "wind_h": null, "run": { "text": run },
                "measurement": { "watch_heard": true, "rate_s_per_day": 4.0 } })
        };
        let mut doc = json!({
            "schema": "timegrapher.session/4",
            "readings": [reading("CH"), reading("CB")],
            "poise": [{ "wind_h": null, "run": run, "fit": { "text": "Fastest at 3H." } }],
            "report": { "states": [{ "wind_h": null, "run": run, "x": 4.0 }] },
        });
        let s = lead(&doc).unwrap();
        for said in [
            "- Dial Up (DU) over a 24 h run from full wind: ",
            "Dynamic Poise, over a 24 h run from full wind (`poise`)",
            "Characteristic values, over a 24 h run from full wind:",
        ] {
            assert!(s.contains(said), "{said}: {s}");
        }
        assert!(!s.contains("not given"), "{s}");
        assert_eq!(
            s.matches(timegrapher_core::take::RUN_NOTE).count(),
            1,
            "{s}"
        );
        let mut one = doc.clone();
        one["readings"].as_array_mut().unwrap().truncate(1);
        let s = lead(&one).unwrap();
        assert!(s.contains(&format!("- Dial Up (DU) {run}: ")), "{s}");
        assert!(!s.contains(timegrapher_core::take::RUN_NOTE), "{s}");
        for r in doc["readings"].as_array_mut().unwrap() {
            r.as_object_mut().unwrap().remove("run");
        }
        assert!(!lead(&doc)
            .unwrap()
            .contains(timegrapher_core::take::RUN_NOTE));
    }

    #[test]
    fn a_power_reserve_take_leads_with_its_run() {
        let hour = |h: u32| {
            json!({ "hour": h, "span_s": 3600.0, "read_s": 3600.0, "rate_s_per_day": null,
                "amplitude_deg": null, "beat_error_ms": null })
        };
        let doc = json!({
            "schema": "timegrapher.session/1",
            "power_reserve": { "schema": "power-reserve/1", "position": "DU",
                "started_utc": "", "sound_kept": false, "first_beat_s": 0.0,
                "last_beat_s": 151_380.0,
                "ending": "stopped", "run_s": 151_380.0,
                "pauses": [{ "from_s": 100.0, "to_s": 140.0 }],
                "hours": [hour(0), hour(1), hour(2)] },
            "readings": [],
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.starts_with(
                "Power reserve 42 h 03 min in Dial Up (DU). No beat heard for 10 min. The \
                 beats stopped for 30 s or more and came back once on the way. Measured \
                 hour by hour: 3 hours in `hours`.\nReadings by position:"
            ),
            "{s}"
        );
        // With the take's start, the run names when its last beat was heard.
        let mut timed = doc.clone();
        timed["power_reserve"]["started_utc"] = json!("2026-11-15T07:30:00Z");
        timed["power_reserve"]["first_beat_s"] = json!(12.0);
        let last = timegrapher_core::power_reserve::last_beat_words(
            "2026-11-15T07:30:00Z",
            12.0,
            151_380.0,
        )
        .unwrap();
        assert!(lead(&timed).unwrap().starts_with(&format!(
            "Power reserve 42 h 03 min in Dial Up (DU). No beat heard since {last}. The"
        )));
        let mut by_hand = doc.clone();
        by_hand["power_reserve"]["ending"] = json!("by_hand");
        by_hand["power_reserve"]["silent_s"] = json!(0.1);
        by_hand["power_reserve"]["pauses"] = json!([]);
        by_hand["power_reserve"]["hours"] = json!([]);
        assert!(lead(&by_hand).unwrap().starts_with(
            "Power reserve 42 h 03 min in Dial Up (DU). Stopped by hand while the watch \
             still ran.\nReadings"
        ));
        // Silent at its end, it says so and not that the watch ran (#4513).
        let mut silent = by_hand.clone();
        silent["power_reserve"]["silent_s"] = json!(550.0);
        assert!(lead(&silent).unwrap().contains(
            "in Dial Up (DU). Stopped by hand, with no beat heard for the last 9 min 10 s.\n"
        ));
        // A long take's run, read as one, says so.
        let mut long = by_hand.clone();
        long["power_reserve"]["ending"] = json!("take_ended");
        long["power_reserve"]["source"] = json!("long_take");
        assert!(lead(&long).unwrap().starts_with(
            "Ran at least 42 h 03 min in Dial Up (DU) from the take's start. The take \
             ended while the watch still ran. Read from a long take, not a Power Reserve \
             Test.\nReadings"
        ));
        // A plan Cycle's run counts from the plan's full wind, as core
        // counts it (#3272): 18 h begun 23.2 h after the wind is 41 h 12 min.
        let mut cycled = by_hand.clone();
        cycled["power_reserve"]["run_s"] = json!(64_800.0);
        cycled["power_reserve"]["wind_s"] = json!(83_520.0);
        assert!(lead(&cycled)
            .unwrap()
            .starts_with("Power reserve 41 h 12 min in Dial Up (DU). Stopped by hand"));
        // Through two positions, its hours are the mean of them; those
        // kept before they were are left out, and that is said (#3430).
        let mut turned = doc.clone();
        turned["power_reserve"]["cycle"] = json!({
            "positions": ["DU", "DD"], "settle_s": 20.0, "each_s": 60.0,
            "visits": [], "pause_positions": [null], "stopped_in": null,
        });
        let s = lead(&turned).unwrap();
        assert!(s.contains(timegrapher_core::power_reserve::rounds::OLD_HOURS));
        assert!(!s.contains("Measured hour by hour"), "{s}");
        turned["power_reserve"]["hours_read"] = json!("whole_rounds");
        let s = lead(&turned).unwrap();
        assert!(s.contains("3 hours in `hours`. Each hour is the mean of 2 positions"));
        // Rounds of an hour or more, a row each (#4637).
        turned["power_reserve"]["cycle"]["each_s"] = json!(3580.0);
        for h in turned["power_reserve"]["hours"].as_array_mut().unwrap() {
            h["start_s"] = json!(3600.0 * h["hour"].as_f64().unwrap());
        }
        let s = lead(&turned).unwrap();
        let said = "Measured round by round: 3 rows in `hours`. Each row is one whole round";
        assert!(s.contains(said), "{s}");
        let mut plain = doc.clone();
        plain.as_object_mut().unwrap().remove("power_reserve");
        assert!(lead(&plain).unwrap().starts_with("Readings by position:"));
    }

    /// What core says of a test that measured nothing comes before its
    /// take's readings (#3756).
    #[test]
    fn a_test_that_measured_nothing_is_said_before_the_readings() {
        let note = timegrapher_core::test_marks::TEST_NOTE;
        let doc = json!({
            "schema": "timegrapher.session/5", "readings": [],
            "report": { "states": [], "test_note": note },
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.starts_with(&format!("{note}\nReadings by position:")),
            "{s}"
        );
    }

    /// A Complication Test's take: its results first, then each reading by
    /// its stretch, and no averages (#3945).
    #[test]
    fn a_complication_tests_readings_are_named_off_and_on() {
        let r = |of: &str| json!({ "position": "DU", "complication": of, "measurement": {} });
        let doc = json!({
            "schema": "timegrapher.session/6", "readings": [r("off"), r("on"), r("off")],
            "report": { "states": [], "test_note": "Complication Test, On less Off: x." },
        });
        let s = lead(&doc).unwrap();
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines[0], "Complication Test, On less Off: x.", "{s}");
        assert_eq!(lines.len(), 5, "{s}");
        for (line, name) in lines[2..].iter().zip(["Off", "On", "Off"]) {
            assert!(
                line.starts_with(&format!("- Dial Up (DU), {name}: ")),
                "{s}"
            );
        }
    }

    #[test]
    fn a_take_states_its_facts_and_its_lift_angle() {
        let doc = json!({
            "schema": "timegrapher.record/2",
            "input": { "settings": { "calibre": null, "lift_deg": 52.0, "lift_known": false,
                "lift_from": "default" } },
            "position": "DU", "seconds": 30.0,
            "check": { "from_s": 15.0, "to_s": 30.0, "watch_heard": true,
                "beats_found": 118, "beats_expected": 120, "rate_s_per_day": 3.0,
                "amplitude_deg": 269.4, "beat_error_ms": -0.4,
                "clipping": { "beats": 0, "beat_fraction": 0.0 } },
            "session_file": "/tests/ym42/session.toml",
        });
        let s = lead(&doc).unwrap();
        assert_eq!(
            s,
            "Recorded Dial Up (DU) for 30 s. The check from 15 to 30 s measured rate +3.0 \
             s/d, amplitude 269°, beat error 0.40 ms. Lift angle 52°: the default, since \
             no calibre or lift angle was given; the amplitude depends on it. 118 of 120 \
             expected beats were found. No beats were clipped. The take was added to the test."
        );
        let mut unlock = doc.clone();
        unlock["check"]["beat_error_unlock_ms"] = json!(-0.2);
        assert!(lead(&unlock).unwrap().contains("beat error 0.20 ms"));
        assert!(!s.contains("confidence"));
        // Where the lift came from is `record`'s word, not this call's
        // arguments: a take's own lift, extended without `lift_deg`, is
        // the take's (#1648).
        let from = |lift_from: &str, known: bool, calibre: Value| {
            let mut d = doc.clone();
            d["input"]["settings"]["lift_from"] = json!(lift_from);
            d["input"]["settings"]["lift_known"] = json!(known);
            d["input"]["settings"]["calibre"] = calibre;
            lead(&d).unwrap()
        };
        assert!(from("given", true, Value::Null).contains("Lift angle 52°: as given."));
        let take = from("take", true, Value::Null);
        assert!(
            take.contains("Lift angle 52°: the take's, from its session file."),
            "{take}"
        );
        assert!(!take.contains("default"), "{take}");
        assert!(from("take", false, Value::Null).contains(
            "Lift angle 52°: the take's, the default it was first recorded with, not one set \
             for the watch; the amplitude depends on it."
        ));
        let mut d = doc.clone();
        d["input"]["settings"]["lift_from"] = json!("take");
        d["input"]["settings"]["lift_known"] = json!(false);
        d["input"]["settings"]["lift_deg"] = json!(36.0);
        let assumed = lead(&d).unwrap();
        assert!(
            assumed.contains(
                "Lift angle 36°: the take's, assumed in its session file, not one set for \
                 the watch; the amplitude depends on it."
            ),
            "{assumed}"
        );
        assert!(!assumed.contains("default"), "{assumed}");
        assert!(from("calibre", true, json!("ETA 2824-2"))
            .contains("Lift angle 52°: the ETA 2824-2's."));
    }

    #[test]
    fn a_take_with_no_regular_beat_is_still_added() {
        let doc = json!({
            "schema": "timegrapher.record/2",
            "position": "CU", "seconds": 30.0,
            "session_file": "/tests/ym42/session.toml",
            "check": { "from_s": 15.0, "to_s": 30.0, "watch_heard": false,
                "timing_scatter_ms": 8.6, "timing_scatter_fraction": 0.0688, "bph": 28800, "bph_set": 28800,
                "beats_found": 40, "beats_expected": 120,
                "clipping": { "beats": 3, "beat_fraction": 0.025 } },
        });
        let s = lead(&doc).unwrap();
        assert_eq!(
            s,
            "Recorded Crown Up (CU, 3H) for 30 s. No regular beat found (timing scatter 8.6 ms, \
             6.9% of a beat) over the whole take. 40 of 120 expected beats were found. 3 \
             beats (2.5%) were clipped. The take was added to the test."
        );
        assert!(!s.contains("not added"));
    }

    /// A take its input's failure ended is kept, and `record` exits 0: the
    /// summary says why it is short (#4755).
    #[test]
    fn a_take_whose_input_failed_says_so() {
        let doc = json!({
            "schema": "timegrapher.record/3",
            "position": "DU", "seconds": 12.0,
            "session_file": "/tests/ym42/session.toml",
            "check": { "from_s": 6.0, "to_s": 12.0, "watch_heard": true,
                "input_failed": "I/O error (5)" },
        });
        assert_eq!(
            lead(&doc).unwrap(),
            "Recorded Dial Up (DU) for 12 s. The input failed, which ended the take: \
             I/O error (5). The take was added to the test."
        );
    }

    /// A take recorded at a wrong beat rate names the rate heard, never a
    /// timing scatter of 0.0% as no regular beat (#3472).
    #[test]
    fn a_take_at_a_wrong_beat_rate_names_the_rate_heard() {
        let doc = json!({
            "schema": "timegrapher.record/3",
            "position": "DU", "seconds": 40.0,
            "check": { "from_s": 20.0, "to_s": 40.0, "watch_heard": false,
                "timing_scatter_ms": 0.06, "bph": 28800, "bph_set": 28800,
                "beats_found": 0, "beats_expected": null,
                "caveats": [{ "code": "no_watch", "reason": "scatter" },
                    { "code": "set_rate_disagrees", "heard": 21600 }] },
        });
        assert_eq!(
            lead(&doc).unwrap(),
            "Recorded Dial Up (DU) for 40 s. Heard at 21600 bph, not at the beat rate set."
        );
    }

    /// Another watch heard in the take is named beside the beats, which
    /// leave it out (#4007).
    #[test]
    fn a_check_names_another_watch_left_out() {
        let doc = json!({
            "schema": "timegrapher.record/3",
            "position": "DU", "seconds": 300.0,
            "check": { "from_s": 20.0, "to_s": 300.0, "watch_heard": true,
                "bph": 28800, "beats_found": 801, "beats_expected": 883,
                "caveats": [{ "code": "other_rate_heard", "heard": 21600,
                    "from_s": 130.0, "to_s": 300.0 }] },
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.contains("801 of 883 expected beats were found. From 2:10 to 5 min beats were heard at 21600 bph"),
            "{s}"
        );
    }

    /// A check that counts no beats of a watch gives no beats expected
    /// (`record/3`, #2738, Norm 148 on #2943): the summary leaves the
    /// beats out, never "0 of N expected", which reads as every beat missed.
    #[test]
    fn a_check_with_no_rate_names_no_beats_expected() {
        let doc = json!({
            "schema": "timegrapher.record/3",
            "position": "DU", "seconds": 30.0,
            "check": { "from_s": 15.0, "to_s": 30.0, "watch_heard": false,
                "bph": null, "beats_found": 0, "beats_expected": null },
        });
        let s = lead(&doc).unwrap();
        assert!(!s.contains("beats were found"), "{s}");
        assert!(!s.contains("expected"), "{s}");
    }

    #[test]
    fn a_take_in_a_library_watch_names_its_new_folder() {
        let doc = json!({
            "schema": "timegrapher.record/2",
            "position": "DU", "seconds": 30.0,
            "library_watch": "Pepsi",
            "session_file": "/lib/Pepsi/takes/2026-10-22 09.15/session.toml",
            "check": { "from_s": 15.0, "to_s": 30.0, "watch_heard": false,
                "beats_found": 0, "beats_expected": 120 },
        });
        let s = lead(&doc).unwrap();
        assert!(
            s.ends_with(
                "The take was added to the test. The test's folder, made among Pepsi's \
                 takes, is /lib/Pepsi/takes/2026-10-22 09.15."
            ),
            "{s}"
        );
    }

    #[test]
    fn a_series_leads_with_each_headline_and_its_readings() {
        let doc = json!({
            "schema": "timegrapher.series/2",
            "series": [
                { "series": "rate", "unit": "s/d", "readings": 360, "step_s": 10.0,
                  "median": 3.1, "sd": 1.24, "short_term_sd": 0.9,
                  "headline": "Rate repeats every 60 min (third wheel), 2.4 s/d peak to peak." },
                { "series": "amplitude", "unit": "deg", "readings": 3, "step_s": 10.0,
                  "headline": "Amplitude: too few readings for the tests" },
            ],
            "findings": [{ "code": "periodic", "series": "rate",
                "title": "Rate repeats every 60 min", "evidence": "p < 0.001" }],
        });
        let s = lead(&doc).unwrap();
        assert_eq!(
            s,
            "Series:\n\
             - Rate repeats every 60 min (third wheel), 2.4 s/d peak to peak (360 readings of \
             10 s; median 3.10 s/d; SD 1.24 s/d; reading to reading 0.90 s/d).\n\
             - Amplitude: too few readings for the tests.\n\
             Detected:\n\
             - Rate repeats every 60 min"
        );
    }

    #[test]
    fn a_headline_naming_readings_still_gets_the_figures_unless_it_gives_them() {
        let one = |step: f64, headline: &str| {
            let doc = json!({
                "schema": "timegrapher.series/2",
                "series": [{ "series": "rate", "unit": "s/d", "readings": 360, "step_s": step,
                    "median": 3.1, "sd": 1.24, "short_term_sd": 0.9, "headline": headline }],
            });
            lead(&doc).unwrap()
        };
        let figures = "(360 readings of 10 s; median 3.10 s/d; SD 1.24 s/d; reading to \
                       reading 0.90 s/d)";
        // A level change with the period search's fast line, and correlated
        // readings, as the engine words them: the word "readings" is there,
        // the figures are not.
        for h in [
            "Rate shifts level 1 time: +2.0 s/d, then +4.0 s/d. The beat timing repeats \
             every 5.0 s, the escape wheel's period, 0.24 ms peak to peak; 10 s readings \
             are too coarse to show it.",
            "Successive 10 s rate readings are correlated (lag-1 correlation 0.40, \
             Ljung–Box p 0.002); no cycle, level change or trend detected.",
        ] {
            assert!(one(10.0, h).contains(figures), "{}", one(10.0, h));
        }
        // The figures are the series' own, so they follow its first
        // sentence, not a later one about the beat timing or a cycle.
        let text = one(
            10.0,
            "Rate shifts level 1 time: +2.0 s/d, then +4.0 s/d. The beat timing repeats \
             every 5.0 s, the escape wheel's period, 0.24 ms peak to peak; 10 s readings \
             are too coarse to show it.",
        );
        assert!(
            text.contains(&format!(
                "- Rate shifts level 1 time: +2.0 s/d, then +4.0 s/d {figures}. The beat \
                 timing repeats every 5.0 s, the escape wheel's period, 0.24 ms peak to peak; \
                 10 s readings are too coarse to show it."
            )),
            "{text}"
        );
        let text = one(
            10.0,
            "Rate slides from +1.0 s/d to +5.0 s/d (+0.5 s/d per hour). The rate also \
             repeats every 300 s (the third wheel), 1.2 s/d peak to peak.",
        );
        assert!(
            text.contains(&format!(
                "(+0.5 s/d per hour) {figures}. The rate also repeats every 300 s"
            )),
            "{text}"
        );
        // A user's wheel name may hold ". ": the figures still follow the
        // whole first sentence.
        let text = one(
            10.0,
            "Rate repeats every 60 s (the sec. wheel), 1.2 s/d peak to peak. The rate's \
             level also moves over the take, between +1.0 s/d and +3.0 s/d.",
        );
        assert!(
            text.contains(&format!(
                "(the sec. wheel), 1.2 s/d peak to peak {figures}. The rate's level"
            )),
            "{text}"
        );
        // After correlated readings the period search's other lines are a
        // sentence of their own; the figures stay with the first.
        let text = one(
            10.0,
            "Successive 10 s rate readings are correlated (lag-1 correlation 0.40, \
             Ljung–Box p 0.002); no level change or trend detected. The rate's period \
             search also finds 60 s (1.20 s/d peak to peak, the fourth wheel's period).",
        );
        assert!(
            text.contains(&format!(
                "no level change or trend detected {figures}. The rate's period search"
            )),
            "{text}"
        );
        // The steady and too-short headlines give them, or say there are too
        // few, themselves, whatever the reading length.
        for (step, h) in [
            (
                10.0,
                "Rate: 360 10 s readings, median +3.1 s/d, ±0.9 s/d from one reading to the \
                 next; no cycle, level change, trend or correlation between readings detected.",
            ),
            (
                10.0,
                "Rate: 360 10 s readings, median +3.1 s/d, ±0.9 s/d from one reading to the \
                 next; no level change, trend or correlation between readings detected. The \
                 rate's period search also finds 60 s (1.20 s/d peak to peak, the fourth \
                 wheel's period).",
            ),
            (
                120.0,
                "Rate: 360 2 min readings, median +3.1 s/d, ±0.9 s/d from one reading to the \
                 next; no cycle, level change, trend or correlation between readings detected.",
            ),
            (
                10.0,
                "12 10 s rate readings over 120 s: too few to search for structure, which \
                 needs at least 30 readings.",
            ),
        ] {
            let text = one(step, h);
            assert!(!text.contains("readings of"), "{text}");
        }
    }

    #[test]
    fn a_long_run_and_a_series_end_with_what_limits_their_readings() {
        let caveats = json!([{ "code": "beat_error_as_size" }]);
        let said = "What limits these readings:\n- The beat error's sign differs either side of \
                    a cut in the stretch, so it is given as a size.";
        let long = json!({ "schema": "timegrapher.long/1", "caveats": caveats });
        assert_eq!(lead(&long).unwrap(), said);
        assert!(lead(&json!({ "schema": "timegrapher.long/1", "caveats": [] })).is_none());
        let series = json!({ "schema": "timegrapher.series/2", "caveats": caveats,
            "series": [{ "headline": "Rate: too few readings for the tests" }] });
        let text = lead(&series).unwrap();
        assert!(
            text.starts_with("Series:") && text.ends_with(said),
            "{text}"
        );
    }

    #[test]
    fn fft_support_qualifies_text_without_changing_legacy_series_leads() {
        let mut doc = json!({"schema":"timegrapher.series/2", "series":[{"headline":"Rate: too few readings for the tests"}]});
        let legacy = lead(&doc).unwrap();
        assert!(!legacy.contains("FFT"));
        for (support, expected) in [
            (
                json!({"finite_bins":256,"total_bins":256,"description":"FFT input: 256 of 256 grid samples available."}),
                "rate: FFT input: 256 of 256 grid samples available.",
            ),
            (
                json!({"finite_bins":128,"total_bins":256,"description":"Core's words."}),
                "rate: Core's words.",
            ),
            (Value::Null, "FFT rate input support was not recorded."),
            (
                json!({"finite_bins":true,"total_bins":256}),
                "FFT rate input support was not recorded.",
            ),
        ] {
            doc["spectrum_support"] = json!([{"series":"rate","support":support}]);
            let text = lead(&doc).unwrap();
            assert!(text.contains(expected), "{text}");
            assert!(text.starts_with(&legacy));
        }
    }

    #[test]
    fn series_lead_reports_applied_clock_without_changing_legacy_documents() {
        let mut doc = json!({
            "schema": "timegrapher.series/2",
            "series": [{ "headline": "Rate: too few readings for the tests" }],
        });
        let legacy = lead(&doc).unwrap();
        assert_eq!(legacy, "Series:\n- Rate: too few readings for the tests.");
        doc["clock"] = Value::Null;
        assert_eq!(lead(&doc).unwrap(), "Series:\nReadings are on the sound card's clock; no correction applied.\n- Rate: too few readings for the tests.");
        for (ppm, from, drift) in [
            (12.5, "stored for 'input', 2026-10-15", false),
            (
                -12.5,
                "from 3 USB lines in the recording, 0.2 ppm apart",
                false,
            ),
            (0.0, "stored for 'zero input', 2026-10-15", false),
            (12.5, "from clock log /take/clock.csv", true),
        ] {
            doc["clock"] = json!({ "ppm": ppm, "rate_error_s_per_day": ppm * 0.0864, "from": from, "tracks_drift": drift });
            let suffix = if drift { "; mapping follows drift" } else { "" };
            assert_eq!(lead(&doc).unwrap(), format!("Series:\nReadings use clock correction {ppm:+.3} ppm ({from}{suffix}).\n- Rate: too few readings for the tests."));
        }
    }

    #[test]
    fn no_watch_heard_has_no_readings() {
        let doc = json!({ "schema": "timegrapher.analyze/2", "watch_heard": false,
            "caveats": [{ "code": "no_watch" }] });
        assert!(lead(&doc).unwrap().starts_with("No regular beat found"));
        assert!(lead(&json!({ "schema": "timegrapher.doctor/2" })).is_none());
    }

    #[test]
    fn the_watches_leads_count_takes_and_say_what_is_missing() {
        let list = json!({"schema": "timegrapher.watches/1",
            "library": "/home/me/Timegrapher Data",
            "watches": [{"takes": 3}, {"takes": 1}], "unsorted": 1, "unreadable": ["x"]});
        assert_eq!(
            lead(&list).unwrap(),
            "2 watches, 4 takes. 1 take waits in Unsorted, made with Quick Listen. \
             1 folder in the library couldn't be read (`unreadable`)."
        );
        let empty = json!({"schema": "timegrapher.watches/1", "watches": [], "unsorted": 0});
        assert_eq!(lead(&empty).unwrap(), "0 watches, 0 takes.");
        let moved = json!({"schema": "timegrapher.watches/1", "watches": [], "unsorted": 0,
            "library": "/home/me/Timegrapher Data"});
        assert_eq!(
            lead(&moved).unwrap(),
            "0 watches, 0 takes. The folder read was /home/me/Timegrapher Data. A library \
             moved elsewhere in the app's Settings has to be named with `library`."
        );
        let one = json!({"schema": "timegrapher.watch/1", "name": "Pepsi", "unsorted": false,
            "archived": true, "takes": [
                {"audio": true, "started_utc": "2026-10-20T21:32:00Z"},
                {"audio": false, "started_utc": "2026-10-19T08:00:00Z"}]});
        assert_eq!(
            lead(&one).unwrap(),
            "Pepsi: 2 takes, 1 kept as their analysis only; the newest started \
             2026-10-20T21:32:00Z.",
            "an older app's archived mark is not stated"
        );
        let copied = json!({"schema": "timegrapher.watch/1", "name": "Pepsi", "unsorted": false,
            "takes": [{"audio": true, "started_utc": null, "named_start": "2026-12-20T09:00"},
                {"audio": true, "started_utc": "2026-10-20T21:32:00Z"}]});
        assert_eq!(
            lead(&copied).unwrap(),
            "Pepsi: 2 takes; the newest started 2026-12-20T09:00 by its folder's name."
        );
        let unsorted = json!({"schema": "timegrapher.watch/1", "name": "Unsorted",
            "unsorted": true, "takes": []});
        assert_eq!(
            lead(&unsorted).unwrap(),
            "Unsorted (Quick Listen takes): 0 takes."
        );
    }
}
