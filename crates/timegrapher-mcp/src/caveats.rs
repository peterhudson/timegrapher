//! What limits the readings, in words. `analyze` and each `session`
//! reading carry `caveats[]` (docs/reference/agent-interface.md); this turns them into
//! plain facts for the result's lead (summary.rs) and for the views, so both say the
//! same thing, with no grades or advice. A position's caveats are grouped across the positions that
//! share them, so a caveat every take has is said once.

use serde_json::{json, Value};

/// The `_meta` key the views read the sentences from.
pub const META_KEY: &str = "timegrapher/limits";

/// One caveat as a plain fact, with no judgement of the readings or advice
/// (that is the skill's), or `None` for a code this server does not know
/// yet (the model still reads it in the JSON).
pub fn fact(c: &Value, lift_deg: Option<f64>) -> Option<String> {
    if c["code"] == "no_watch" {
        return Some(no_regular_beat(&json!({ "caveats": [c] }), None));
    }
    // Core's words, the app's
    // ([`timegrapher_core::measure::Caveat::long`]).
    serde_json::from_value::<timegrapher_core::measure::Caveat>(c.clone())
        .ok()?
        .long(lift_deg)
}

/// The canonical sentence for a measurement with no regular beat: the
/// timing scatter of the beats, in ms and as a share of the beat period,
/// when the measurement gives it (`jitter_us`, with the beat rate).
pub fn no_regular_beat(m: &Value, bph: Option<f64>) -> String {
    let said = no_watch_said(m, bph);
    format!("{said}. {}", timegrapher_core::session::NO_READINGS)
}

/// [`no_regular_beat`]'s first sentence, with no full stop.
pub fn no_watch_said(m: &Value, bph: Option<f64>) -> String {
    use timegrapher_core::measure::Caveat;
    // The caveats as core reads them (scatter where no reason is given,
    // the beat rate heard where a set rate disagrees), in core's words.
    let caveats: Vec<Caveat> = m["caveats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| serde_json::from_value::<Caveat>(c.clone()).ok())
        .collect();
    timegrapher_core::measure::no_watch_said(
        &caveats,
        m["jitter_us"].as_f64(),
        bph.filter(|b| *b > 0.0).map(|b| b.round() as u32),
    )
}

/// A `record` document's `check` as [`no_watch_said`] reads a measurement:
/// the check gives its timing scatter in ms.
pub fn check_measured(c: &Value) -> Value {
    json!({
        "jitter_us": c["timing_scatter_ms"].as_f64().map(|ms| ms * 1000.0),
        "caveats": c["caveats"],
    })
}

/// The `_meta` key the views read each series' own caveats from.
pub const SERIES_KEY: &str = "timegrapher/series_limits";

/// A `series` result's caveats for each series, in core's words, in the
/// order of `series[]`, for the view to put on that series' plot: a
/// series' caveat is about it alone, so it is said there, not with the
/// take's. `None` when no series has one.
pub fn series_limits(doc: &Value) -> Option<Value> {
    if !doc["schema"].as_str()?.starts_with("timegrapher.series/") {
        return None;
    }
    let said: Vec<Vec<String>> = doc["series"]
        .as_array()?
        .iter()
        .map(|s| {
            s["caveats"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| fact(c, None))
                .collect()
        })
        .collect();
    said.iter().any(|t| !t.is_empty()).then(|| json!(said))
}

/// The `_meta` key the views read the no-regular-beat sentence from.
pub const NO_BEAT_KEY: &str = "timegrapher/no_beat";

/// The sentence ([`no_regular_beat`]) for a result whose recording has no
/// regular beat, so the views say core's words rather than their own:
/// `analyze`'s, or `record`'s quick check. `None` when the beat was found.
pub fn no_beat(doc: &Value) -> Option<String> {
    let schema = doc["schema"].as_str().unwrap_or("");
    if schema.starts_with("timegrapher.analyze/") && doc["watch_heard"] == false {
        return Some(no_regular_beat(doc, doc["bph_set"].as_f64()));
    }
    let c = &doc["check"];
    if schema.starts_with("timegrapher.record/") && c["watch_heard"] == false {
        return Some(no_regular_beat(&check_measured(c), c["bph_set"].as_f64()));
    }
    None
}

/// The `_meta` key the view reads the Beats tile's words from where no
/// beats are counted yet.
pub const NOT_COUNTED_KEY: &str = "timegrapher/beats_not_counted";

/// The seconds of sound in an `analyze` document whose verdict still waits
/// ([`timegrapher_core::measure::awaiting_verdict`], the rule `analyze`
/// itself asks). `None` once it doesn't, and for any other document.
fn waiting_s(doc: &Value) -> Option<f64> {
    doc["schema"]
        .as_str()
        .filter(|s| s.starts_with("timegrapher.analyze/"))?;
    doc["duration_s"]
        .as_f64()
        .filter(|&s| timegrapher_core::measure::awaiting_verdict(s))
}

/// Core's words for a recording whose beats are not counted yet, as
/// `analyze`'s text says them (#3011); `None` where they are counted.
pub fn beats_not_counted(doc: &Value) -> Option<String> {
    waiting_s(doc).map(|_| timegrapher_core::measure::beats_not_counted_text())
}

/// A session reading's name: its position as core names it
/// ([`crate::summary::position_name`]), and its state of wind when the
/// session has more than one.
fn reading_name(r: &Value) -> String {
    let name = crate::summary::position_name(r["position"].as_str().unwrap_or(""));
    match r["wind_h"].as_f64() {
        Some(h) if h > 0.0 => format!("{name} after {h} h"),
        _ => name,
    }
}

/// What limits the readings in an `analyze`, `record` or `session` document, as
/// `[{where, text}]`: `where` names the session positions a sentence is
/// about, or is null for a single recording (or every position). Empty for
/// any other document. A recording its take's session file lists is read as
/// that take reads it, so its limits are the take readings' own.
pub fn limits(doc: &Value) -> Vec<Value> {
    let schema = doc["schema"].as_str().unwrap_or("");
    let lift = doc["input"]["settings"]["lift_deg"]
        .as_f64()
        .or(doc["lift_deg"].as_f64());
    let bph = doc["bph_set"].as_f64();
    // No regular beat is said with the measurement's own timing scatter.
    let say = |c: &Value, m: &Value, bph: Option<f64>| match c["code"].as_str() {
        Some("no_watch") => Some(no_regular_beat(m, bph)),
        // While the verdict waits no beats of a watch are heard, so none
        // span anything: core's line for a recording too short to judge
        // instead, as `analyze`'s text has it (#3011).
        Some("short_span") => match waiting_s(m) {
            Some(s) => Some(format!(
                "{}.",
                timegrapher_core::measure::not_assessed_text(s)
            )),
            // A take's reading says neither its length nor that it waits
            // but by counting no beats of a watch not judged unheard.
            None if m["watch_heard"] == true && m["beats"] == 0 => {
                Some(timegrapher_core::measure::waiting_text())
            }
            None => fact(c, lift),
        },
        _ => fact(c, lift),
    };
    if schema.starts_with("timegrapher.analyze/") {
        if let Some(readings) = doc["take"]["readings"].as_array() {
            return by_reading(readings, say);
        }
    }
    // `long` and `series` carry theirs at the top, for the whole take.
    if [
        "timegrapher.analyze/",
        "timegrapher.long/",
        "timegrapher.series/",
    ]
    .iter()
    .any(|k| schema.starts_with(k))
    {
        return doc["caveats"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| say(c, doc, bph))
            .map(|text| json!({ "where": null, "text": text }))
            .collect();
    }
    // Current live readings carry core's caveats. Older feeds only supplied
    // clipping, so retain that fallback when the array is absent.
    if schema.starts_with("timegrapher.live/") {
        let reading = &doc["reading"];
        if let Some(caveats) = reading["caveats"].as_array() {
            return caveats
                .iter()
                .filter_map(|c| say(c, reading, reading["bph_set"].as_f64()))
                .map(|text| json!({ "where": null, "text": text }))
                .collect();
        }
        return doc["reading"]["clipped_fraction"]
            .as_f64()
            .filter(|&f| timegrapher_core::analysis::Clipping::noted_fraction(f))
            .and_then(|fraction| timegrapher_core::measure::Caveat::Clipped { fraction }.long(None))
            .map(|text| json!({ "where": null, "text": text }))
            .into_iter()
            .collect();
    }
    // `record`'s check with a watch heard says which other watch its beats
    // leave out (#4007); with none heard, its lead says why.
    let check = &doc["check"];
    if schema.starts_with("timegrapher.record/") && check["watch_heard"] == true {
        let caveats = check["caveats"].as_array().into_iter().flatten();
        return caveats
            .filter_map(|c| fact(c, lift))
            .map(|text| json!({ "where": null, "text": text }))
            .collect();
    }
    if !schema.starts_with("timegrapher.session/") {
        return Vec::new();
    }
    let readings = doc["readings"].as_array().cloned().unwrap_or_default();
    by_reading(&readings, say)
}

/// Each reading's caveats as sentences, with the readings each is about.
fn by_reading(
    readings: &[Value],
    say: impl Fn(&Value, &Value, Option<f64>) -> Option<String>,
) -> Vec<Value> {
    // Each sentence once, with the readings it applies to, in the order
    // first seen.
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for r in readings {
        for c in r["measurement"]["caveats"].as_array().into_iter().flatten() {
            let Some(text) = say(c, &r["measurement"], r["bph_set"].as_f64()) else {
                continue;
            };
            let name = reading_name(r);
            match out.iter_mut().find(|(t, _)| *t == text) {
                Some((_, names)) => {
                    if !names.contains(&name) {
                        names.push(name)
                    }
                }
                None => out.push((text, vec![name])),
            }
        }
    }
    // A sentence every reading shares is said without names, and the
    // sentences about the same positions are said together.
    let mut said: Vec<(Option<String>, String)> = Vec::new();
    for (text, names) in out {
        let every = names.len() == readings.len() && readings.len() > 1;
        let place = (!every).then(|| join(&names));
        match said.iter_mut().find(|(p, _)| *p == place) {
            Some((_, t)) => {
                t.push(' ');
                t.push_str(&text);
            }
            None => said.push((place, text)),
        }
    }
    // Positions read over a run the stand turned through them (#3440).
    let of_a_run = readings.iter().filter(|r| r["run"].is_object()).count();
    if let Some(note) = timegrapher_core::take::run_note_over(of_a_run) {
        said.push((None, note.to_string()));
    }
    said.into_iter()
        .map(|(place, text)| json!({ "where": place, "text": text }))
        .collect()
}

fn join(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The same facts as lines for the model's lead.
pub fn notes(doc: &Value) -> Vec<String> {
    limits(doc)
        .into_iter()
        .map(|l| match l["where"].as_str() {
            Some(w) => format!("{w}: {}", l["text"].as_str().unwrap_or("")),
            None => l["text"].as_str().unwrap_or("").to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn live_limits_use_the_readings_core_caveats_once() {
        let caveat = timegrapher_core::measure::Caveat::FROM_DROP;
        let doc = serde_json::json!({"schema": "timegrapher.live/1", "reading": {
            "beat_error_source": "drop", "clipped_fraction": 0.5,
            "caveats": [caveat]
        }});
        assert_eq!(
            super::limits(&doc),
            vec![serde_json::json!({
                "where": null, "text": caveat.long(None).unwrap()
            })]
        );
    }

    use super::*;

    #[test]
    fn a_recordings_caveats_become_sentences() {
        let doc = json!({
            "schema": "timegrapher.analyze/2",
            "input": { "settings": { "lift_deg": 52.0 } },
            "caveats": [
                { "code": "short_span", "span_s": 5.7 },
                { "code": "lift_unknown" },
                { "code": "something_new" },
            ],
        });
        let said = notes(&doc);
        assert_eq!(said.len(), 2, "{said:?}");
        assert_eq!(
            said[0], "The beats span 6 s, under the 10 s needed to judge whether they are regular.",
            "{said:?}"
        );
        assert!(said[1].contains("the default 52°"), "{said:?}");
        // The two clocks that disagree are said with both figures, in
        // core's words (#498).
        let c = json!({ "code": "clock_sources_disagree", "usb_ppm": 120.0, "log_ppm": 20.0, "log_ppm_sd": 2.0 });
        assert_eq!(
            fact(&c, None).unwrap(),
            "The USB lines measure the sound card at +120.0 ppm and the clock log at +20.0 ± 2.0 \
             ppm; the rates are corrected by the USB lines."
        );
    }

    #[test]
    fn a_sessions_caveats_name_their_positions_once() {
        let doc = json!({
            "schema": "timegrapher.session/1",
            "lift_deg": 52.0,
            "readings": [
                { "position": "CH", "measurement": { "caveats": [
                    { "code": "clock_unknown" } ] } },
                { "position": "CB", "measurement": { "caveats": [
                    { "code": "clipped", "fraction": 0.04 }, { "code": "clock_unknown" } ] } },
                { "position": "3H", "wind_h": 24.0, "measurement": { "caveats": [
                    { "code": "clipped", "fraction": 0.04 }, { "code": "clock_unknown" } ] } },
            ],
        });
        let l = limits(&doc);
        assert_eq!(l.len(), 2, "{l:?}");
        assert_eq!(l[0]["where"], Value::Null, "every position: said once");
        assert!(l[0]["text"].as_str().unwrap().contains("clock"));
        assert_eq!(
            l[1]["where"],
            "Dial Down (DD) and Crown Up (CU, 3H) after 24 h"
        );
        assert!(l[1]["text"]
            .as_str()
            .unwrap()
            .starts_with("4% of the beats"));
    }

    /// A reading named by any code core reads ("DU" or Witschi's "CH")
    /// is named in the limits as the lead names it (#691).
    #[test]
    fn a_readings_position_is_named_as_core_names_it() {
        for code in ["DU", "CH"] {
            let r = json!({ "position": code });
            assert_eq!(reading_name(&r), "Dial Up (DU)");
            assert_eq!(reading_name(&r), crate::summary::position_name(code));
        }
        let r = json!({ "position": "PU", "wind_h": 24.0 });
        assert_eq!(reading_name(&r), "Crown Up (CU, 3H) after 24 h");
    }

    /// Under 10 s no beats are counted, so nothing says how long they span
    /// (#3011); from 10 s on, a short run of beats still says its span.
    #[test]
    fn a_recording_too_short_to_judge_says_nothing_of_its_beats() {
        let doc = |duration_s: f64| {
            json!({ "schema": "timegrapher.analyze/3", "duration_s": duration_s,
                "watch_heard": true, "beats_found": 0,
                "caveats": [{ "code": "short_span", "span_s": 7.7 }, { "code": "lift_unknown" }] })
        };
        let said = notes(&doc(8.0));
        assert_eq!(
            said[0],
            "Beat regularity not assessed: 8.0 s of sound, 10 s needed."
        );
        assert_eq!(said.len(), 2, "{said:?}");
        assert_eq!(
            beats_not_counted(&doc(8.0)).as_deref(),
            Some("beats not counted under 10 s of sound")
        );
        assert!(notes(&doc(10.0))[0].starts_with("The beats span 8 s"));
        assert_eq!(beats_not_counted(&doc(10.0)), None);
    }

    /// A take's reading whose verdict still waits counts no beats, so no
    /// beats span anything there either (#3837).
    #[test]
    fn a_sessions_reading_too_short_to_judge_says_nothing_of_its_beats() {
        let doc = |beats: u32| {
            json!({ "schema": "timegrapher.session/1", "readings": [
                { "position": "DU", "measurement": { "watch_heard": true, "beats": beats,
                    "caveats": [{ "code": "short_span", "span_s": 7.7 }] } },
            ] })
        };
        let waits = timegrapher_core::measure::waiting_text();
        assert_eq!(notes(&doc(0)), [format!("Dial Up (DU): {waits}")]);
        assert!(notes(&doc(60))[0].contains("The beats span 8 s"));
    }

    #[test]
    fn a_positions_sentences_are_said_together() {
        let doc = json!({
            "schema": "timegrapher.session/1",
            "readings": [
                { "position": "CH", "measurement": { "caveats": [] } },
                { "position": "CB", "measurement": { "caveats": [
                    { "code": "no_watch" }, { "code": "short_span", "span_s": 3.0 } ] } },
            ],
        });
        let said = notes(&doc);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with("Dial Down (DD): No regular beat found")
                && said[0].contains("span 3 s"),
            "{said:?}"
        );
    }

    #[test]
    fn the_facts_carry_no_grades_or_advice() {
        let codes = json!([
            { "code": "no_watch" }, { "code": "set_rate_disagrees", "heard": 21600 },
            { "code": "short_span", "span_s": 4.0 }, { "code": "clipped", "fraction": 0.03 },
            { "code": "beats_missing", "fraction": 0.8 }, { "code": "lift_unknown" },
            { "code": "clock_unknown" }, { "code": "breaks", "count": 2 },
            { "code": "sides_by_count", "count": 1 }, { "code": "sides_by_count", "count": 2 },
            { "code": "beat_error_as_size" },
            { "code": "masked", "seconds": 12.0 },
        ]);
        for c in codes.as_array().unwrap() {
            for lift in [Some(52.0), None] {
                // "measured" holds "sure" and is a plain fact: it alone is
                // allowed, and every other form of each word is still caught.
                let s = fact(c, lift)
                    .unwrap()
                    .to_lowercase()
                    .replace("measured", "");
                for word in [
                    "sure",
                    "poor",
                    "fair",
                    "good",
                    "trust",
                    "check the",
                    "turn ",
                    "ask for",
                    "record longer",
                ] {
                    assert!(!s.contains(word), "{word}: {s}");
                }
            }
        }
    }

    #[test]
    fn masked_stretches_are_said_with_their_seconds() {
        assert_eq!(
            fact(&json!({ "code": "masked", "seconds": 12.4 }), None).unwrap(),
            "12 s of this stretch were masked out and left out of the readings."
        );
        assert_eq!(
            fact(&json!({ "code": "masked", "seconds": 0.3 }), None).unwrap(),
            "0.3 s of this stretch were masked out and left out of the readings."
        );
        // A sliver that would read 0.0 s goes unsaid, as in the app and
        // the CLI; so does a caveat whose figure the JSON leaves out.
        for c in [
            json!({ "code": "masked", "seconds": 0.02 }),
            json!({ "code": "masked" }),
        ] {
            assert_eq!(fact(&c, None), None);
        }
    }

    #[test]
    fn an_unknown_rate_never_becomes_a_percent_from_the_detected_bph() {
        for bph in [28800, 72000] {
            let analyze = json!({"schema": "timegrapher.analyze/2", "bph": bph, "bph_set": null, "jitter_us": 8600.0, "watch_heard": false, "caveats": [{"code": "no_watch"}]});
            let record = json!({"schema": "timegrapher.record/2", "check": {"bph": bph, "bph_set": null, "timing_scatter_ms": 8.6, "watch_heard": false}});
            let said = no_beat(&analyze).unwrap();
            assert!(said.contains("timing scatter 8.6 ms)"), "{said}");
            assert!(!said.contains("%"), "{said}");
            assert_eq!(no_beat(&record).unwrap(), said);
            assert_eq!(notes(&analyze), std::slice::from_ref(&said));
            let mut session = json!({"schema": "timegrapher.session/1", "bph_set": 28800, "readings": [{"position": "DU", "bph": bph, "bph_set": null, "measurement": analyze}]});
            let notes = notes(&session);
            assert_eq!(notes.len(), 1);
            assert!(!notes[0].contains("%"));
            session["readings"][0]["bph_set"] = json!(28800);
            assert!(super::notes(&session)[0].contains("6.9% of a beat"));
        }
    }

    #[test]
    fn no_regular_beat_gives_the_timing_scatter() {
        let doc = json!({ "schema": "timegrapher.analyze/2", "bph": 28800, "bph_set": 28800, "jitter_us": 8600.0,
            "watch_heard": false, "caveats": [{ "code": "no_watch" }] });
        assert_eq!(
            notes(&doc),
            [
                "No regular beat found (timing scatter 8.6 ms, 6.9% of a beat). There are no \
              rate, amplitude or beat error readings."
            ]
        );
        assert_eq!(
            no_regular_beat(&Value::Null, Some(28800.0)),
            "No regular beat found (too few beats to time). There are no rate, amplitude or \
             beat error readings."
        );
    }

    /// Each no-watch reason in core's words, read through serde: a run
    /// too short and beats with no unlock or drop are never given the
    /// timing scatter (Vernon on #2311).
    #[test]
    fn each_no_watch_reason_says_core_s_sentence() {
        let said = |reason: &str| {
            notes(
                &json!({ "schema": "timegrapher.analyze/2", "bph": 28800, "bph_set": 28800,
                "jitter_us": 8600.0, "watch_heard": false,
                "caveats": [{ "code": "no_watch", "reason": reason }] }),
            )
        };
        let tail = " There are no rate, amplitude or beat error readings.";
        assert_eq!(
            said("too_short"),
            [format!(
                "No regular beat found (the beats were regular, but no run of them lasted the \
                 10 s a reading needs).{tail}"
            )]
        );
        assert_eq!(
            said("no_beat_sound"),
            [format!(
                "No regular beat found (neither the Tick's nor the Tock's sound shows an \
                 unlock or a drop).{tail}"
            )]
        );
        assert_eq!(
            said("scatter"),
            [format!(
                "No regular beat found (timing scatter 8.6 ms, 6.9% of a beat).{tail}"
            )]
        );
    }

    /// A watch beating at another rate than the one set: MCP says the
    /// rate heard from the `analyze/3` document itself, as the CLI's text
    /// does (Max 121 on #2904).
    #[test]
    fn a_watch_at_another_rate_is_named_from_the_document() {
        use timegrapher_core::analysis::{analyze, AnalysisConfig};
        use timegrapher_core::synth::{generate, SynthConfig};
        let audio = generate(
            &SynthConfig {
                bph: 21_600,
                duration_s: 60.0,
                snr_db: 26.0,
                rate_s_per_day: 5.0,
                ..Default::default()
            },
            |_| 280.0,
            |_| 0.0,
        );
        let cfg = AnalysisConfig {
            bph: Some(28_800),
            ..Default::default()
        };
        let doc =
            timegrapher_core::analyze_doc::body(&analyze(&audio, &cfg).summary, None).unwrap();
        assert_eq!(
            no_regular_beat(&doc, doc["bph_set"].as_f64()),
            "Heard at 21600 bph, not at the beat rate set. There are no rate, amplitude or \
             beat error readings."
        );
    }

    #[test]
    fn the_views_get_the_no_regular_beat_sentence() {
        let said = "No regular beat found (timing scatter 8.6 ms, 6.9% of a beat). There are \
                    no rate, amplitude or beat error readings.";
        let analyze = json!({ "schema": "timegrapher.analyze/2", "bph": 28800, "bph_set": 28800,
            "jitter_us": 8600.0, "watch_heard": false });
        assert_eq!(no_beat(&analyze).as_deref(), Some(said));
        let record = json!({ "schema": "timegrapher.record/2",
            "check": { "bph": 28800, "bph_set": 28800, "timing_scatter_ms": 8.6, "watch_heard": false } });
        assert_eq!(no_beat(&record).as_deref(), Some(said));
        assert_eq!(
            no_beat(&json!({ "schema": "timegrapher.analyze/2", "watch_heard": true })),
            None
        );
        assert_eq!(
            no_beat(&json!({ "schema": "timegrapher.record/2", "check": { "watch_heard": true } })),
            None
        );
    }

    #[test]
    fn a_live_reading_says_its_clipping_when_core_counts_it() {
        let live = |f: f64| {
            limits(&json!({ "schema": "timegrapher.live/1", "reading": { "clipped_fraction": f } }))
        };
        assert!(live(0.01).is_empty());
        let said = live(0.3);
        assert_eq!(said.len(), 1);
        assert!(
            said[0]["text"]
                .as_str()
                .unwrap()
                .starts_with("30% of the beats have a clipped sample"),
            "{said:?}"
        );
    }

    #[test]
    fn other_documents_have_none() {
        assert!(limits(&json!({ "schema": "timegrapher.series/2" })).is_empty());
        assert!(limits(&json!({ "schema": "timegrapher.watch/1", "caveats": [{ "code": "breaks", "count": 2 }] })).is_empty());
    }

    #[test]
    fn a_series_caveat_is_said_on_its_own_series_only() {
        let caveat = timegrapher_core::measure::Caveat::PeriodMayBeNoise {
            rho: 0.74,
            span_s: 1800.0,
        };
        let doc = json!({
            "schema": "timegrapher.series/2",
            "caveats": [],
            "series": [
                { "series": "rate", "caveats": [] },
                { "series": "amplitude", "caveats": [caveat] },
                { "series": "beat_error" }]
        });
        let text = caveat.long(None).unwrap();
        assert_eq!(series_limits(&doc), Some(json!([[], [text], []])));
        // Not with the take's.
        assert!(limits(&doc).is_empty());
        let none = json!({ "schema": "timegrapher.series/2", "series": [{ "caveats": [] }] });
        assert_eq!(series_limits(&none), None);
        let other =
            json!({ "schema": "timegrapher.analyze/2", "series": [{ "caveats": [caveat] }] });
        assert_eq!(series_limits(&other), None);
    }

    #[test]
    fn a_long_run_and_a_series_say_their_caveats_for_the_whole_take() {
        let caveats = json!([
            { "code": "sides_by_count", "count": 1 },
            { "code": "beat_error_as_size" },
            { "code": "clock_sources_disagree", "usb_ppm": 120.0, "log_ppm": 20.0, "log_ppm_sd": 2.0 }]);
        // In core's words, each said once for the whole take.
        let said: Vec<Value> = caveats
            .as_array()
            .unwrap()
            .iter()
            .map(|c| json!({ "where": null, "text": fact(c, None).unwrap() }))
            .collect();
        assert_eq!(said.len(), 3);
        for schema in ["timegrapher.long/1", "timegrapher.series/2"] {
            let doc = json!({ "schema": schema, "caveats": caveats });
            assert_eq!(limits(&doc), said, "{schema}");
        }
    }
}
