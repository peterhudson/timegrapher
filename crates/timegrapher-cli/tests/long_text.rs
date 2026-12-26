//! `long`'s text and report give its rates as signed figures, the slice
//! range included (#734).
use std::process::Command;

#[test]
fn the_slice_range_reads_as_signed_rates() {
    let dir = std::env::temp_dir().join(format!("tg-long-text-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| run_in(&dir, args);
    // The synthetic watch runs +5 s/d, so every slice reads fast.
    let wav = dir.join("watch.wav");
    let wav = wav.to_str().unwrap();
    run(&["synth", wav, "--duration", "40"]);
    let out = dir.join("long");
    let text = run(&["long", wav, "--out", out.to_str().unwrap()]);
    let line = text
        .lines()
        .find(|l| l.starts_with("Rate "))
        .unwrap_or_else(|| panic!("no rate line in {text}"));
    assert!(
        line.contains("s/d over the run (the time gained over the time heard); "),
        "{line}"
    );
    assert!(line.contains(" slices from +"), "{line}");
    assert!(line.contains(" to +"), "{line}");
    let html = std::fs::read_to_string(out.join("report.html")).unwrap();
    let row = html
        .lines()
        .find(|l| l.starts_with("<tr><th>Rate</th>"))
        .expect("the report's rate row");
    assert!(
        row.contains(" s/d over the run (the time gained over the time heard); "),
        "{row}"
    );
    assert!(row.contains(" slices from +"), "{row}");
    assert!(row.contains(" to +"), "{row}");
    // Each search says the shortest cycle it tried, in the text and the
    // report, and the dashed line is a rate over searches (#1897). On 40 s
    // the rate is searched and the amplitude is not, which is said, never
    // "none named" (#1880).
    use timegrapher_core::longterm::TOO_SHORT_TO_SEARCH;
    for (out, shortest) in [
        (&text, "  Shortest cycle searched: "),
        (&html, "Shortest cycle searched: "),
    ] {
        assert_eq!(out.matches(shortest).count(), 1, "{out}");
        assert_eq!(out.matches(TOO_SHORT_TO_SEARCH).count(), 1, "{out}");
    }
    assert_eq!(text.matches("none named").count(), 1, "{text}");
    assert_eq!(html.matches("No periodic change").count(), 1);
    assert!(
        html.contains(&timegrapher_core::steady_views::threshold_meaning(
            timegrapher_core::longterm::LongConfig::default().false_alarm
        ))
    );
    assert!(
        !html.contains("too short to search."),
        "one fact, one place"
    );
    assert!(!html.contains("chance of being noise"));
    // Each figure at its place, the degree written "°" (math standards
    // section 11, #2094): the run's rate to 0.1 s/d, the slice range to
    // 1 s/d, the amplitudes to 1°, in the text and the report alike.
    for (rate, amp) in [
        (
            line,
            text.lines().find(|l| l.starts_with("Amplitude ")).unwrap(),
        ),
        (
            row,
            html.lines()
                .find(|l| l.starts_with("<tr><th>Amplitude</th>"))
                .unwrap(),
        ),
    ] {
        // The figures, after the report's table cell opens.
        let (rate, amp) = (
            rate.rsplit("<td>").next().unwrap(),
            amp.rsplit("<td>").next().unwrap(),
        );
        let words: Vec<&str> = rate.split(' ').collect();
        let over = words.iter().position(|w| *w == "s/d").unwrap();
        assert_eq!(decimals(words[over - 1]), 1, "{rate}");
        let from = words.iter().position(|w| *w == "from").unwrap();
        assert_eq!(decimals(words[from + 1]), 0, "{rate}");
        assert_eq!(decimals(words[from + 3]), 0, "{rate}");
        assert!(!amp.contains("deg"), "{amp}");
        assert!(amp.contains("° median; slices from "), "{amp}");
        for w in amp.split(' ').filter(|w| w.ends_with('°')) {
            assert_eq!(decimals(w.trim_end_matches('°')), 0, "{amp}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The decimals a figure's text is written to.
fn decimals(figure: &str) -> usize {
    assert!(
        figure
            .trim_start_matches(['+', '-'])
            .starts_with(|c: char| c.is_ascii_digit()),
        "{figure}"
    );
    figure.split_once('.').map_or(0, |(_, d)| d.len())
}

/// A rate line in `long` gives no share of the variation, its size names
/// its quantity at the difference place, the reasons are said once, and the
/// wheel's match rule is said as its wider part (Norm on #2100; #2342
/// item 11). Amplitude lines keep their share.
#[test]
fn rate_lines_give_no_share_and_name_their_swing() {
    use timegrapher_core::session::{timing_swing_text, RATE_SHARE_NOTE, RATE_SHARE_WHY};
    let dir = std::env::temp_dir().join(format!("tg-long-share-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
            .env("TIMEGRAPHER_CONFIG_DIR", &dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    // A fault every 20 s moves both the timing and the amplitude.
    let wav = dir.join("watch.wav");
    let wav = wav.to_str().unwrap();
    run(&[
        "synth",
        wav,
        "--duration",
        "600",
        "--snr",
        "24",
        "--fault-period",
        "20",
        "--fault-length",
        "4",
    ]);
    let out = dir.join("long");
    let text = run(&[
        "long",
        wav,
        "--wheel",
        "a wheel=20",
        "--out",
        out.to_str().unwrap(),
    ]);
    let (rate, amplitude) = text
        .split_once("Periodic changes in amplitude:")
        .expect("both searches");
    let rate = rate
        .split_once("Periodic changes in rate")
        .expect("the rate search")
        .1;
    let rate_rows = rows(rate);
    let amplitude_rows = rows(amplitude);
    assert!(
        !rate_rows.is_empty() && !amplitude_rows.is_empty(),
        "{text}"
    );
    for row in &rate_rows {
        assert!(
            row.contains("timing swing ") && row.contains(" ms peak to peak"),
            "{row}"
        );
        assert!(row.contains("explains    –"), "{row}");
        assert!(!row.contains('%') || row.contains("% off"), "{row}");
    }
    assert!(
        rate_rows[0].contains("a match is within the search's resolution, ±"),
        "{}",
        rate_rows[0]
    );
    assert!(
        amplitude_rows[0].contains("explains 100%"),
        "{}",
        amplitude_rows[0]
    );
    assert!(
        amplitude_rows[0].contains("° peak to peak"),
        "{}",
        amplitude_rows[0]
    );
    assert_eq!(text.matches(RATE_SHARE_NOTE).count(), 1, "{text}");
    assert_eq!(text.matches(&timing_swing_text()).count(), 1, "{text}");
    assert!(!text.contains(" or 1%"), "{text}");
    // The report: only the amplitude cycle gives a share.
    let html = std::fs::read_to_string(out.join("report.html")).unwrap();
    let shares = html.matches("% of the detrended variation").count();
    assert_eq!(shares, amplitude_rows.len(), "{html}");
    assert!(html.contains(" ms peak to peak over each turn"));
    assert_eq!(html.matches(RATE_SHARE_WHY).count(), 1);
    assert_eq!(html.matches(&timing_swing_text()).count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Runs the CLI with its config in `dir`, and gives its stdout.
fn run_in(dir: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_timegrapher"))
        .env("TIMEGRAPHER_CONFIG_DIR", dir)
        .args(args)
        // `session` writes its report where it is run.
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The cycle lines of one part of `long`'s text.
fn rows(part: &str) -> Vec<String> {
    part.lines()
        .filter(|l| l.contains(" s ±"))
        .map(str::to_string)
        .collect()
}

/// With no rate line in ms, the ms note is not said, in the text or the
/// report (Trevor 78 on #2472).
#[test]
fn no_ms_rate_line_no_ms_note() {
    use timegrapher_core::session::{timing_swing_text, RATE_SHARE_NOTE};
    let dir = std::env::temp_dir().join(format!("tg-long-slow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| run_in(&dir, args);
    // A fault every 60 s gives a rate line in s/d and none in ms.
    let wav = dir.join("slow.wav");
    let wav = wav.to_str().unwrap();
    run(&[
        "synth",
        wav,
        "--duration",
        "600",
        "--snr",
        "24",
        "--fault-period",
        "60",
    ]);
    let out = dir.join("slow_long");
    let text = run(&[
        "long",
        wav,
        "--wheel",
        "fourth wheel=60",
        "--out",
        out.to_str().unwrap(),
    ]);
    let rate = text
        .split_once("Periodic changes in amplitude:")
        .expect("both searches")
        .0;
    let rate_rows = rows(rate);
    assert!(
        !rate_rows.is_empty() && rate_rows.iter().all(|r| r.contains(" s/d peak to peak")),
        "{text}"
    );
    assert_eq!(text.matches(RATE_SHARE_NOTE).count(), 1, "{text}");
    assert!(!text.contains(&timing_swing_text()), "{text}");
    let html = std::fs::read_to_string(out.join("report.html")).unwrap();
    assert!(!html.contains(&timing_swing_text()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `long`'s text and report, and `series`' text, give the take's length,
/// its sound, on their Recording line: 40 s of sound with a 30 s pause its
/// clock log shows reads 0:40, never its 1:10 on true time (Norm on #2351).
/// Both read paths: a bare file with `--clock`, and a take's folder.
#[test]
fn the_recording_line_gives_the_takes_sound_not_its_span_on_true_time() {
    let dir = std::env::temp_dir().join(format!("tg-long-length-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let take = dir.join("take");
    std::fs::create_dir_all(&take).unwrap();
    let run = |args: &[&str]| run_in(&dir, args);
    let wav = take.join("w.wav");
    run(&["synth", wav.to_str().unwrap(), "--duration", "40"]);
    // One entry a second, the system clock stepping 30 s on at 20 s.
    let log: String = (0..=40)
        .map(|k| {
            let t = 1_790_000_000 + k + if k > 20 { 30 } else { 0 };
            format!("{t}.000000,{}\n", k * 48_000)
        })
        .collect();
    let clock = take.join("clock.csv");
    std::fs::write(&clock, log).unwrap();
    std::fs::write(
        take.join("session.toml"),
        "[[recording]]\nfile = \"w.wav\"\nposition = \"DU\"\nclock = \"clock.csv\"\nsettle_s = 0.0\n",
    )
    .unwrap();
    let recording = |text: &str| {
        text.lines()
            .find(|l| l.starts_with("Recording "))
            .unwrap_or_else(|| panic!("no Recording line in {text}"))
            .to_string()
    };
    // The bare file sits outside the take's folder, so it is read as sound
    // files (`read_with`), not as the take's entries (#1573).
    let alone = dir.join("alone.wav");
    std::fs::copy(&wav, &alone).unwrap();
    let bare = [
        "long",
        alone.to_str().unwrap(),
        "--clock",
        clock.to_str().unwrap(),
    ];
    let whole = ["long", take.to_str().unwrap()];
    for (k, args) in [&bare[..], &whole[..]].into_iter().enumerate() {
        let out = dir.join(format!("long{k}"));
        let mut long = args.to_vec();
        long.extend(["--out", out.to_str().unwrap()]);
        let text = run(&long);
        assert!(
            recording(&text).starts_with("Recording    0:40 at 48000 Hz"),
            "{args:?}: {text}"
        );
        let html = std::fs::read_to_string(out.join("report.html")).unwrap();
        assert!(
            html.contains("<tr><th>Recording</th><td>0:40 at 48000 Hz"),
            "{args:?}: {html}"
        );
        let mut series = args.to_vec();
        series[0] = "series";
        let text = run(&series);
        assert!(
            recording(&text).starts_with("Recording    0:40 at 28800 bph"),
            "{args:?}: {text}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// That the 60 s rate cycle of `wav` may be the amplitude's is given in the
/// JSON of `long` (its `summary.json` in `out` is the same), `series` and
/// `session` where `said`, and nowhere on the amplitude's own (#4425).
fn say_it_in_json(dir: &std::path::Path, wav: &str, out: &std::path::Path, said: bool) {
    use serde_json::Value;
    const NOTE: &str = "The amplitude swings at the same period, and that moves the beats, so some or all of this may not be the rate.";
    let json = |command, wav: &str| -> Value {
        serde_json::from_str(&run_in(dir, &[command, wav, "--json"])).unwrap()
    };
    let noted = |cycles: &Value, amplitude: &Value| {
        let sixty = |c: &&Value| (c["period_s"].as_f64().unwrap() - 60.0).abs() < 2.0;
        let c = cycles.as_array().unwrap().iter().find(sixty).unwrap();
        assert_eq!(c.get("note").and_then(Value::as_str), said.then_some(NOTE));
        let amplitude = amplitude.as_array().unwrap();
        assert!(amplitude.iter().all(|c| c.get("note").is_none()));
    };
    let long = std::fs::read_to_string(out.join("summary.json")).unwrap();
    let long: Value = serde_json::from_str(&long).unwrap();
    noted(&long["rate_periods"], &long["amplitude_periods"]);

    let series = json("series", wav);
    let headline = |k: usize| series["series"][k]["headline"].as_str().unwrap();
    let own = " peak to peak.";
    let (_, after) = headline(0).split_once(own).unwrap();
    assert!(headline(0).starts_with("Rate repeats every 6"));
    assert_eq!(after.starts_with(&format!(" {NOTE}")), said, "{after}");
    assert_eq!(headline(0).contains(NOTE), said);
    assert!(!headline(1).contains(NOTE));

    // A session takes the position from the file's name.
    let placed = wav.replace(".wav", "_DU.wav");
    std::fs::copy(wav, &placed).unwrap();
    let session = json("session", &placed);
    let of = |series: &str| -> Value {
        let cycles = session["readings"][0]["cycles"].as_array().unwrap();
        cycles
            .iter()
            .filter(|c| c["series"] == series)
            .cloned()
            .collect()
    };
    noted(&of("rate"), &of("amplitude"));
    let mut evidence = session["report"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| {
            let e = f["evidence"].as_str().unwrap();
            f["code"]
                .as_str()
                .unwrap()
                .starts_with("cycle_")
                .then_some(e)
        });
    let rate = evidence
        .find(|e| e.starts_with("rate repeats every 60"))
        .unwrap();
    assert_eq!(rate.ends_with(&format!(". {NOTE}")), said, "{rate}");
    assert!(!evidence.any(|e| e.starts_with("amplitude") && e.contains(NOTE)));
}

/// `long`'s text and report say the rate read from the beats swings, never
/// "the rate itself", and where the amplitude swings at the same period
/// that some or all of it may not be the rate; not where it holds steady
/// (#4396).
#[test]
fn a_rate_cycle_at_the_amplitudes_period_is_said_to_be_maybe_not_the_rate() {
    let dir = std::env::temp_dir().join(format!("tg-long-swing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, amplitude, said) in [("both", "15", 1), ("rate", "0", 0)] {
        let wav = dir.join(format!("{name}.wav"));
        let wav = wav.to_str().unwrap();
        run_in(
            &dir,
            &[
                "synth",
                wav,
                "--duration",
                "600",
                "--snr",
                "24",
                "--fault-period",
                "60",
                "--fault-amplitude",
                amplitude,
            ],
        );
        let out = dir.join(name);
        let text = run_in(&dir, &["long", wav, "--out", out.to_str().unwrap()]);
        let html = std::fs::read_to_string(out.join("report.html")).unwrap();
        assert!(html.contains("The rate read from the beats swings "));
        assert!(text.contains("(the rate read from the beats, not 10 s readings)"));
        for page in [&text, &html] {
            assert!(!page.contains("rate itself"), "{name}");
            let notes = page.matches("some or all of this may not be the rate.");
            assert_eq!(notes.count(), said, "{name}: {text}");
        }
        say_it_in_json(&dir, wav, &out, said == 1);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
