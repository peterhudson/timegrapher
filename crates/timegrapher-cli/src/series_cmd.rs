//! The `series` command: the structure each reading series of a take
//! shows in time order (a cycle, two levels, level changes, a trend,
//! correlation between readings), with the statistics behind it.

use crate::clock_cmd::AppliedClock;
use std::path::{Path, PathBuf};
use timegrapher_core::clock::ClockFit;
use timegrapher_core::library::{base_digits, fixed_text, length_text, signed_text};
use timegrapher_core::longrun;
use timegrapher_core::longterm::LongConfig;
use timegrapher_core::periodicity::Wheel;
use timegrapher_core::steadiness::{self, p_text, Config, CycleSource, Report, SeriesCheck};
use timegrapher_core::steady_views;
use timegrapher_core::stream::{BeatLog, StreamConfig};
use timegrapher_core::timefreq::size_number;

pub struct Options<'a> {
    pub files: &'a [PathBuf],
    pub clock_log: Option<&'a Path>,
    pub stream: StreamConfig,
    /// `--lift`; without it the calibre's lift angle, else the default.
    pub lift: Option<f64>,
    pub train: crate::long::Train<'a>,
    pub wheels: &'a [String],
    pub check: Config,
    pub json: bool,
    /// Add the Steadiness pane's views to each series in the JSON.
    pub views: bool,
    /// Add the time-frequency maps of each series to the JSON.
    pub maps: bool,
}

pub fn run(o: Options) -> Result<(), String> {
    let extra: Vec<Wheel> = o
        .wheels
        .iter()
        .map(|w| crate::long::parse_wheel(w))
        .collect::<Result<_, _>>()?;
    let read = crate::long::read_heard(
        o.files,
        crate::long::ClockArgs {
            log: o.clock_log,
            device: None,
            card_ppm: None,
        },
        &o.stream,
        o.lift,
        o.train,
        crate::long::HeardAt::series(o.check.rate_reading_s),
    )?;
    let lc = read.long_config(extra);
    let crate::long::Read {
        files,
        take: take_file,
        cfg: stream_cfg,
        train: resolved_train,
        calibre,
        escape_teeth,
        clock_log,
        log,
        length_s,
        clock: applied_clock,
        breaks,
        unlisted,
        positions,
        pauses_unseen,
        masked,
        stretches,
        wind_h,
        time_out,
        ..
    } = read;
    // `--wind-h`, else the take's own.
    let check = Config {
        wind_h: o.check.wind_h.or(wind_h),
        time_out,
        ..o.check
    };
    // Read only where a watch is heard, as the app's panes read it
    // (#2480): each stretch heard no watch in is in `masked`, its heard
    // flags from readings over `reading_s`.
    let meshes = resolved_train.meshes();
    let clock = applied_clock.as_ref().map(|c| &c.fit);
    let (on_clock, bph_set) = (stretches.is_some(), stream_cfg.analysis.bph);
    let mut long = longrun::read_take(&log, clock, &breaks, on_clock, bph_set, &lc);
    crate::long::add_caveats(
        &mut long.caveats,
        &stream_cfg,
        unlisted,
        positions,
        pauses_unseen,
    );
    // A take read in stretches is on its clock already.
    let clock = clock.filter(|_| stretches.is_none());
    let rep = steadiness::check(&log, clock, &long, &lc, &check);

    if o.json {
        let settings = serde_json::json!({
            "take": take_file.map(|p| p.display().to_string()),
            "clock_log": clock_log.map(|p| p.display().to_string()),
            "bph": stream_cfg.analysis.bph,
            "lift_deg": stream_cfg.analysis.amplitude.lift_deg,
            "masked": masked,
            "stretches": stretches,
            "notch_hz": stream_cfg.analysis.envelope.notch_hz,
            "highpass_hz": stream_cfg.analysis.envelope.highpass_hz,
            "calibre": calibre,
            "escape_teeth": escape_teeth,
            "named_wheels": lc.wheels,
            "named_meshes": meshes,
            "wheel_marks": timegrapher_core::steady_views::wheel_marks(&lc.wheels, &meshes),
            "mesh_marks": timegrapher_core::steady_views::mesh_marks(&meshes),
            "reference_lines": crate::long::reference_lines(&lc.wheels),
            "wheels": o.wheels,
            "reading_s": check.rate_reading_s,
            "wind_h": check.wind_h,
            "stretch_s": check.stretch_s,
        });
        let settings = crate::output::with_usb_whine(settings, stream_cfg.analysis.usb_whine);
        let mut doc = report_document(&rep, applied_clock.as_ref())?;
        // What only a chart draws, a few hundred kB on a long take, comes
        // with --views: the probability plots of the whole take's
        // distributions and the Steadiness pane's views.
        strip_points(&mut doc, o.views);
        // Each named wheel's line sizes against amplitude; every window
        // with --maps.
        let lines = timegrapher_core::wheel_lines::lines_for_take(&log, clock, &long, &lc, o.maps);
        doc["wheel_lines"] = serde_json::to_value(lines).map_err(|e| e.to_string())?;
        if o.views {
            let views = steady_views::views(&log, clock, &rep, &long, &lc, check.rate_reading_s);
            add_views(&mut doc, &views)?;
        }
        if o.maps {
            add_maps(&mut doc, &log, clock, &long, &lc, check.rate_reading_s)?;
        }
        crate::output::print("series", crate::output::input(&files, settings), &doc)
    } else {
        let filter = stream_cfg.analysis.usb_whine.said();
        print_text(&rep, length_s, (clock, filter), long.no_rate_text(bph_set));
        Ok(())
    }
}

/// The Steadiness pane's views: each series' own, and the period spans
/// its Periods and FFT plots share.
fn add_views(doc: &mut serde_json::Value, views: &steady_views::Views) -> Result<(), String> {
    if let Some(series) = doc["series"].as_array_mut() {
        for (s, v) in series.iter_mut().zip(&views.series) {
            s["views"] = serde_json::to_value(v).map_err(|e| e.to_string())?;
        }
    }
    doc["period_span"] = serde_json::to_value(views.period_span).map_err(|e| e.to_string())?;
    doc["spectrum_span"] = serde_json::to_value(views.spectrum_span).map_err(|e| e.to_string())?;
    Ok(())
}

/// The time-frequency maps, coherences, Lomb-Scargle periodograms,
/// kurtograms and wheel turns of each series, as --maps adds them.
fn add_maps(
    doc: &mut serde_json::Value,
    log: &BeatLog,
    clock: Option<&ClockFit>,
    long: &longrun::LongReport,
    lc: &LongConfig,
    reading_s: f64,
) -> Result<(), String> {
    let tf = timegrapher_core::timefreq::for_take(log, clock, long, lc);
    doc["time_frequency"] = serde_json::to_value(&tf).map_err(|e| e.to_string())?;
    add_scales(&mut doc["time_frequency"], &tf);
    let coh = timegrapher_core::timefreq::coherences_for_take(log, clock, long, reading_s);
    doc["coherence"] = serde_json::to_value(coh).map_err(|e| e.to_string())?;
    let ls = timegrapher_core::gappy::for_take(log, clock, long, lc, reading_s);
    doc["lomb_scargle"] = serde_json::to_value(ls).map_err(|e| e.to_string())?;
    let kurt = timegrapher_core::timefreq::kurtograms_for_take(log, clock, long, lc);
    doc["kurtograms"] = serde_json::to_value(kurt).map_err(|e| e.to_string())?;
    let turns = timegrapher_core::wheel_lines::turns_for_take(long, lc);
    doc["wheel_turns"] = serde_json::to_value(turns).map_err(|e| e.to_string())?;
    Ok(())
}

fn report_document(
    rep: &Report,
    clock: Option<&AppliedClock>,
) -> Result<serde_json::Value, String> {
    let mut doc = serde_json::to_value(rep).map_err(|e| e.to_string())?;
    doc["clock"] = clock.map_or(serde_json::Value::Null, |c| {
        let mut j = serde_json::json!({
            "ppm": c.fit.ppm,
            "rate_error_s_per_day": c.fit.rate_error_s_per_day,
            "from": c.from,
            "tracks_drift": c.fit.tracks_drift,
        });
        // A log too short or noisy to correct by: what it measured.
        if let Some(w) = c.fit.withheld {
            j["withheld"] = serde_json::json!(w);
        }
        j
    });
    Ok(doc)
}

/// Drops the distributions' probability-plot points: every one, or with
/// `keep_overall` all but the whole take's.
fn strip_points(doc: &mut serde_json::Value, keep_overall: bool) {
    let d = &mut doc["distributions"];
    let mut lists: Vec<&mut serde_json::Value> = Vec::new();
    if let Some(stretches) = d["stretches"].as_array_mut() {
        lists.extend(stretches.iter_mut().map(|s| &mut s["distributions"]));
    }
    for list in lists {
        for e in list.as_array_mut().into_iter().flatten() {
            e.as_object_mut().map(|o| o.remove("points"));
        }
    }
    if !keep_overall {
        for e in d["overall"].as_array_mut().into_iter().flatten() {
            e.as_object_mut().map(|o| o.remove("points"));
        }
    }
}

/// The isochronism walk in one line: what it is, its points at the
/// default width, where it starts and ends, and how far the rate and the
/// amplitude range between; every 5 min point is in the JSON's `walk`.
fn walk_line(w: &timegrapher_core::walk::IsochronismWalk) -> String {
    use timegrapher_core::figure_text::{base_digits, fixed_text, signed_text};
    use timegrapher_core::walk::{default_merge, merged, WalkPoint};
    let m = merged(w, default_merge(w));
    let (Some(a), Some(b)) = (m.points.first(), m.points.last()) else {
        return String::new();
    };
    let deg = |x: f64| format!("{}°", fixed_text(x, base_digits::AMPLITUDE));
    let sd = |x: f64| format!("{} s/d", signed_text(x, base_digits::RATE));
    let at = |p: &WalkPoint| {
        format!(
            "{} and {} at {}",
            deg(p.amplitude_deg),
            sd(p.rate_s_per_day),
            length_text(p.t_s)
        )
    };
    let span = |f: fn(&WalkPoint) -> f64| {
        let v = m.points.iter().map(f);
        (
            v.clone().fold(f64::INFINITY, f64::min),
            v.fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let (r0, r1) = span(|p| p.rate_s_per_day);
    let (a0, a1) = span(|p| p.amplitude_deg);
    let finer = if m.points.len() < w.points.len() {
        format!("; one per {} in the JSON's walk", length_text(w.bin_s))
    } else {
        String::new()
    };
    format!(
        "Walk         The rate against the amplitude in time order, one point per {} ({} points{finer}). \
         It starts at {} and ends at {}; between, the rate runs {} to {} and the amplitude {} to {}.",
        length_text(m.bin_s),
        m.points.len(),
        at(a),
        at(b),
        sd(r0),
        sd(r1),
        deg(a0),
        deg(a1)
    )
}

/// `length_s`: the take's length (`long::Read::length_s`, #2351). `no_rate`:
/// what the take's long-run report says in its rate's place where it gives
/// no rate in s/d (`LongReport::no_rate_text`), said under the recording,
/// as `long` says it. `filter`: the USB whine filter's words where the
/// take was read through it (`UsbWhine::said`).
fn print_text(
    r: &Report,
    length_s: f64,
    (clock, filter): (Option<&ClockFit>, Option<&str>),
    no_rate: Option<String>,
) {
    let calibrated = clock.is_some_and(ClockFit::corrects);
    println!(
        "Recording    {}{}{}",
        timegrapher_core::take_length::length_text(length_s),
        crate::long::at_bph_words(r.bph),
        if calibrated {
            ", clock corrected (tg, and a session's reference rates, read on the sound card's clock)"
        } else {
            ""
        }
    );
    if let Some(said) = filter {
        println!("Filter       {said}");
    }
    if let Some(line) = no_rate {
        println!("{line}");
    }
    for (label, line) in crate::long::caveat_lines(&r.caveats) {
        println!("{label:<13}{line}");
    }
    for s in &r.series {
        print_series(s, &r.config);
    }
    println!();
    if let Err(s) = r.isochronism {
        println!("{}", timegrapher_core::steady_views::iso_missing(s));
    }
    if let Ok(c) = &r.isochronism {
        println!("{}", c.headline);
        for b in &c.bins {
            println!(
                "  {:>5}°  {:>7} s/d  (quartiles {} to {}, {} readings, {})",
                fixed_text(b.amplitude_deg, base_digits::AMPLITUDE),
                signed_text(b.rate_s_per_day, base_digits::RATE),
                signed_text(b.rate_q25, base_digits::RATE),
                signed_text(b.rate_q75, base_digits::RATE),
                b.readings,
                timegrapher_core::steadiness::hours_words(b.from_h, b.to_h, r.config.wind_h)
            );
        }
    }
    if let Some(w) = &r.walk {
        println!();
        println!("{}", walk_line(w));
    }
    if let Some(w) = &r.wind_down {
        println!();
        println!("{}", w.headline);
    }
    if let Some(x) = &r.rate_amplitude {
        println!();
        println!("{}", x.headline);
        println!("{}", rate_amplitude_line(x));
    }
    let d = &r.distributions;
    if !d.overall.is_empty() {
        println!();
        println!("Distributions");
        for x in d.overall.iter().filter(|x| x.values == "readings") {
            println!("  {:<12} {}", x.series.replace('_', " "), x.summary);
        }
        if !d.stretches.is_empty() {
            println!("  and over each {} (in the JSON)", length_text(d.stretch_s));
        }
    }
    if let Some(line) = closing_line(r) {
        println!("\n{line}");
    }
}

/// The last line when nothing was found. It says nothing of cycles where a
/// series names one, a short one's period search too (#4383), and no cycle
/// "the readings can show" where the only ones named are too fast for them.
/// It speaks only for the series with readings enough to test; the others
/// say so in their own headline, so with no other there is no line.
fn closing_line(r: &Report) -> Option<String> {
    if !r.findings.is_empty() || r.series.iter().all(SeriesCheck::too_short) {
        return None;
    }
    let named = |s: &SeriesCheck| s.cycle.is_some() || s.period.is_some();
    let too_fast = |s: &SeriesCheck| s.cycle.is_none() && s.faster_than_readings().is_some();
    let (no_cycle, and_none_shown) = if !r.series.iter().any(named) {
        ("cycle, ", "")
    } else if r.series.iter().filter(|s| named(s)).all(too_fast) {
        ("", ", and no cycle the readings can show")
    } else {
        ("", "")
    };
    let any = if r.series.iter().any(SeriesCheck::too_short) {
        "any series with enough readings to test"
    } else {
        "any series"
    };
    Some(format!(
        "No {no_cycle}two levels, level change, trend or correlation between readings detected in {any}{and_none_shown}."
    ))
}

fn opt(v: Option<f64>, d: usize) -> String {
    v.map_or("-".into(), |x| fixed_text(x, d))
}

/// Series' text line under the rate-against-amplitude headline, every
/// signed figure as core gives it (#734).
fn rate_amplitude_line(x: &timegrapher_core::amplitude_slope::CrossCorrelation) -> String {
    format!(
        "  {:<14} r {} over {} pairs (worth about {} independent); {}; p {}",
        "rate vs amp.",
        signed_text(x.r, 2),
        x.readings,
        fixed_text(x.effective_readings, 0),
        match (x.s_per_day_per_deg, x.s_per_day_per_deg_se) {
            (Some(b), Some(se)) => timegrapher_core::amplitude_slope::slope_pm_text(b, se),
            _ => "no slope".into(),
        },
        p_text(x.p_value)
    )
}

/// Series' text line for a series' readings' independence, its r as
/// core gives a signed figure (#734). None where no lag could be tested,
/// as when every reading is the same (#4382).
fn independence_line(a: &timegrapher_core::steadiness::Autocorrelation) -> Option<String> {
    (a.ljung_box_lags > 0).then(|| {
        format!(
            "  {:<14} {}largest of {} lags {} (band ±{}); Ljung–Box p {}{}",
            "independence",
            a.lag_one_r.map_or(String::new(), |r| format!(
                "lag-1 r {}, ",
                signed_text(r, 2)
            )),
            a.ljung_box_lags,
            signed_text(a.max_short_lag_r, 2),
            fixed_text(a.band, 2),
            p_text(a.p_value),
            a.memory_s.map_or(String::new(), |m| format!(
                "; memory {} s",
                fixed_text(m, 0)
            ))
        )
    })
}

fn print_series(s: &SeriesCheck, cfg: &Config) {
    let outlier_sigma = cfg.outlier_sigma;
    let name = s.series.name();
    println!();
    println!("{}", s.headline);
    println!(
        "  {:<14} {} readings of {} s ({} left out as more than {} σ from their 5-minute level); median {}, sd {}, reading to reading {} {}",
        name,
        s.readings,
        fixed_text(s.step_s, 0),
        s.outliers,
        fixed_text(outlier_sigma, 0),
        opt(s.median, 2),
        opt(s.sd, 2),
        opt(s.short_term_sd, 2),
        s.unit
    );
    if let Some(a) = &s.autocorrelation {
        if let Some(line) = independence_line(a) {
            println!("{line}");
        }
    }
    print_steadiness(s, cfg);
    if let Some(t) = &s.trend {
        println!(
            "  {:<14} {} {}/h ({}% explained){}",
            "trend",
            signed_text(t.per_hour, 3),
            s.unit,
            fixed_text(percent(t.explained, t.explained < cfg.min_explained), 0),
            note(&t.note)
        );
    }
    print_cycles(s);
}

/// A share as a whole percent, rounded down when it falls short of a bar
/// so that 19.6% short of 20% does not print as 20%.
fn percent(x: f64, short: bool) -> f64 {
    if short {
        (x * 100.0).floor()
    } else {
        x * 100.0
    }
}

/// A detail row's note on why the headline leaves its finding out.
fn note(n: &Option<String>) -> String {
    n.as_ref().map_or(String::new(), |n| format!("; {n}"))
}

/// The Allan slope, the CUSUM and the stretches of one level.
fn print_steadiness(s: &SeriesCheck, cfg: &Config) {
    if let Some(a) = &s.allan {
        println!(
            "  {:<14} slope {} (−0.5 independent); up to {}× the independent line; steadiest averaging {} s ({} {})",
            "Allan",
            opt(a.slope_short, 2),
            fixed_text(a.max_excess, 1),
            opt(a.best_tau_s, 0),
            opt(a.best_deviation, 2),
            s.unit
        );
    }
    if let Some(c) = &s.cusum {
        println!(
            "  {:<14} max {} (p {} with no change of level){}",
            "CUSUM",
            fixed_text(c.max, 2),
            p_text(c.p_value),
            if c.shift {
                format!("; level changes near {} s", fixed_text(c.at_s, 0))
            } else {
                String::new()
            }
        );
    }
    if let Some(c) = s.changes.as_ref().filter(|c| c.segments.len() > 1) {
        let small = c.explained < cfg.min_explained;
        println!(
            "  {:<14} {} stretches of one level, {}% explained{}:",
            "levels",
            c.segments.len(),
            fixed_text(percent(c.explained, small), 0),
            note(&c.note)
        );
        for g in &c.segments {
            println!(
                "  {:<14}   {:>9} to {:>9}  {:>8} {}",
                "",
                length_text(g.start_s),
                length_text(g.end_s),
                fixed_text(g.mean, 2),
                s.unit
            );
        }
    }
}

/// The cycle named and the period search's strongest period.
fn print_cycles(s: &SeriesCheck) {
    if let Some(c) = &s.cycle {
        println!(
            "  {:<14} {} s{}{}, {} {} p-p, explains {}% (found by {})",
            "cycle",
            fixed_text(c.period_s, 1),
            c.wheel
                .as_ref()
                .map_or(String::new(), |w| format!(" ({w})")),
            match (c.inner_period_s, c.inner_explained, c.turns) {
                (Some(p), Some(e), Some(n)) => format!(
                    " = {n} × {} s (which alone explains {}%)",
                    fixed_text(p, 2),
                    fixed_text(e * 100.0, 0)
                ),
                _ => String::new(),
            },
            size_number(c.peak_to_peak),
            s.unit,
            fixed_text(c.explained * 100.0, 0),
            match c.source {
                CycleSource::TwoState => "the two-state finder",
                CycleSource::Autocorrelation => "the autocorrelation",
                CycleSource::PeriodSearch => "the period search",
            }
        );
    }
    if let Some(p) = &s.period {
        println!(
            "  {:<14} {} s{}, {} {} sine p-p, explains {}%, false alarm {}",
            "period search",
            fixed_text(p.period_s, 1),
            p.wheel
                .as_ref()
                .map_or(String::new(), |w| format!(" ({w})")),
            size_number(p.size),
            p.size_unit,
            fixed_text(p.explained * 100.0, 0),
            timegrapher_core::longterm::false_alarm_text(p.significance, p.beyond_simulated, |s| {
                p_text(10f64.powf(-s))
            })
        );
    }
}

/// Each map's `scale`: the colour scale the app draws it in, linear and
/// log, so every drawing of it agrees.
fn add_scales(maps: &mut serde_json::Value, tf: &[timegrapher_core::timefreq::TimeFrequency]) {
    for (j, m) in maps.as_array_mut().into_iter().flatten().zip(tf) {
        let scale = |log| timegrapher_core::timefreq::Scale::of(&m.values, log);
        j["scale"] = serde_json::json!({ "linear": scale(false), "log": scale(true) });
    }
}

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build the clock they expect by hand"
)]
mod tests {
    use super::*;

    fn walk_of(points: &[(f64, f64, f64)]) -> timegrapher_core::walk::IsochronismWalk {
        timegrapher_core::walk::IsochronismWalk {
            bin_s: 300.0,
            points: points
                .iter()
                .map(|&(t_s, rate, amp)| timegrapher_core::walk::WalkPoint {
                    t_s,
                    wind_h: Some(t_s / 3600.0),
                    rate_s_per_day: rate,
                    amplitude_deg: amp,
                    readings: 30,
                    amp_windows: 150,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The walk line says what the walk is, gives each end's time from the
    /// start, the range between, and the 5 min points' width only when
    /// it merged them (#741).
    #[test]
    fn the_walk_line_says_what_it_is_its_ends_and_its_range() {
        let w = walk_of(&[
            (150.0, 43.2, 240.0),
            (450.0, 17.0, 235.0),
            (750.0, 50.8, 243.0),
            (1050.0, 30.0, 238.0),
            (1350.0, 35.0, 239.0),
            (1645.0, 40.8, 240.0),
        ]);
        assert_eq!(
            walk_line(&w),
            "Walk         The rate against the amplitude in time order, one point per 5:00 (6 points). \
             It starts at 240° and +43.2 s/d at 2:30 and ends at 240° and +40.8 s/d at 27:25; \
             between, the rate runs +17.0 s/d to +50.8 s/d and the amplitude 235° to 243°."
        );
        let long: Vec<(f64, f64, f64)> = (0..300)
            .map(|i| {
                (
                    150.0 + 300.0 * i as f64,
                    0.2 * i as f64,
                    300.0 - 0.2 * i as f64,
                )
            })
            .collect();
        assert_eq!(
            walk_line(&walk_of(&long)),
            "Walk         The rate against the amplitude in time order, one point per 10:00 (150 points; \
             one per 5:00 in the JSON's walk). It starts at 300° and +0.1 s/d at 5:00 and ends at 240° \
             and +59.7 s/d at 24:55:00; between, the rate runs +0.1 s/d to +59.7 s/d and the amplitude \
             240° to 300°."
        );
    }
    use crate::clock_cmd::AppliedClock;
    use std::path::Path;
    use timegrapher_core::take;

    /// The clock core reads (`take::read_clock`) from the clock `log`, the
    /// USB lines and the correction, as `series` applies it.
    fn resolve_clock(
        log: Option<&Path>,
        info: &audio::AudioInfo,
        total_s: f64,
        usb: impl FnOnce() -> Result<Option<timegrapher_core::usbclock::UsbClock>, String>,
        correction: impl FnOnce() -> Result<Option<(f64, String)>, String>,
    ) -> Result<Option<AppliedClock>, String> {
        let text = log.map(fs::read_to_string).transpose().unwrap();
        let c = take::read_clock(
            (text.as_deref(), log),
            (info.sample_rate, info.bytes_per_frame),
            total_s,
            usb,
            correction,
            |_| {},
        )?;
        Ok(AppliedClock::of(c.fit, c.ppm, c.source))
    }
    use std::fs;
    use timegrapher_core::audio;
    use timegrapher_core::clock::{self, ClockFit};

    /// Series' text says r as core gives a signed figure: no sign at
    /// zero, a sign otherwise (Walter's walkthrough of #746).
    #[test]
    fn series_text_gives_each_r_as_a_signed_figure() {
        let x = timegrapher_core::amplitude_slope::CrossCorrelation {
            step_s: 10.0,
            readings: 719,
            r: -0.001,
            effective_readings: 700.0,
            p_value: 0.9,
            s_per_day_per_deg: Some(-0.0004),
            s_per_day_per_deg_se: Some(0.002),
            reliability: Some(0.9),
            take_r: 0.0,
            take_s_per_day_per_deg: 0.0,
            headline: String::new(),
        };
        let line = rate_amplitude_line(&x);
        assert!(line.contains(" r 0.00 over 719 pairs"), "{line}");
        assert!(line.contains("0.00 ± 0.01 s/d per degree"), "{line}");
        let line = rate_amplitude_line(&timegrapher_core::amplitude_slope::CrossCorrelation {
            r: 0.92,
            ..x
        });
        assert!(line.contains(" r +0.92 over"), "{line}");
        let a = timegrapher_core::steadiness::Autocorrelation {
            lag_s: vec![0.0, 10.0],
            r: vec![1.0, -0.001],
            lag_one_r: Some(-0.001),
            band: 0.07,
            band_by_lag: vec![0.07, 0.07],
            ljung_box_q: 3.0,
            ljung_box_lags: 10,
            p_value: 0.9,
            max_short_lag_r: 0.04,
            repeat_lag_s: None,
            repeat_r: None,
            memory_s: None,
        };
        let line = independence_line(&a).unwrap();
        assert!(
            line.contains("lag-1 r 0.00, largest of 10 lags +0.04"),
            "{line}"
        );
    }

    #[test]
    fn each_map_carries_the_scale_the_app_draws_it_in() {
        use timegrapher_core::timefreq::{Scale, TimeFrequency};
        let tf = vec![TimeFrequency {
            series: "amplitude",
            method: "sst",
            unit: "deg",
            step_s: 2.0,
            window_s: None,
            hop_s: None,
            period_s: vec![100.0, 10.0],
            t_s: vec![5.0, 15.0],
            values: vec![vec![1.0, f64::NAN], vec![4.0, 0.002]],
        }];
        let mut maps = serde_json::to_value(&tf).unwrap();
        add_scales(&mut maps, &tf);
        let at = |log| serde_json::to_value(Scale::of(&tf[0].values, log)).unwrap();
        assert_eq!(maps[0]["scale"]["linear"], at(false));
        assert_eq!(maps[0]["scale"]["log"], at(true));
        // The top is core's 99.5th percentile of 0.002, 1 and 4,
        // interpolated (#512): 0.99 of the way from 1 to 4.
        let hi = 1.0 + 3.0 * (0.995 * 2.0 - 1.0);
        assert_eq!(
            maps[0]["scale"]["log"],
            serde_json::json!({ "lo": hi / 300.0, "hi": hi })
        );
    }
    use serde_json::json;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn info() -> audio::AudioInfo {
        audio::AudioInfo {
            sample_rate: 48000,
            frames: Some(48000 * 600),
            bytes_per_frame: 2,
        }
    }

    fn report() -> Report {
        Report {
            beat_error_source: None,
            beat_error_sources: Default::default(),
            duration_s: 600.0,
            bph: Some(28800),
            breaks: vec![],
            caveats: vec![],
            config: Config::default(),
            series: vec![],
            rate_amplitude: None,
            isochronism: Err(timegrapher_core::steadiness::IsoShort::Short {
                readings: 0,
                full_steps: 0,
            }),
            walk: None,
            wind_down: None,
            distributions: timegrapher_core::distribution::Distributions {
                overall: vec![],
                stretch_s: 0.0,
                stretches: vec![],
            },
            spectra: vec![],
            findings: vec![],
            named_lines: vec![],
        }
    }

    #[test]
    fn the_closing_line_leaves_out_no_cycle_only_beside_a_fast_line() {
        use timegrapher_core::longterm::Grid;
        use timegrapher_core::steadiness::{check_series, Period, SeriesKind};
        // White noise: no cycle, level change or trend.
        let steady = |period: Option<Period>| {
            let mut seed = 7u64;
            let mut z = || {
                (0..12)
                    .map(|_| {
                        seed = seed
                            .wrapping_mul(6364136223846793005)
                            .wrapping_add(1442695040888963407);
                        (seed >> 11) as f64 / (1u64 << 53) as f64
                    })
                    .sum::<f64>()
                    - 6.0
            };
            let y = (0..360).map(|_| 5.0 + 2.0 * z()).collect();
            check_series(
                SeriesKind::Rate,
                Grid {
                    t0: 0.0,
                    step: 10.0,
                    y,
                },
                None,
                period,
                None,
                &[],
                &Config::default(),
            )
        };
        let line = Period {
            period_s: 5.0,
            significance: 10.0,
            beyond_simulated: false,
            explained: 0.5,
            peak_to_peak: 0.04,
            timing_peak_to_peak_ms: Some(0.04),
            size: 0.04,
            size_unit: "ms",
            wheel: Some("escape wheel".into()),
            other_periods_s: vec![],
            harmonic_of: None,
            other_harmonic_of: vec![],
            rate_s_per_day: 0.0,
        };
        let mut r = report();
        r.series = vec![steady(None)];
        assert_eq!(
            closing_line(&r).as_deref(),
            Some("No cycle, two levels, level change, trend or correlation between readings detected in any series.")
        );
        r.series = vec![steady(Some(line))];
        assert!(
            r.series[0].faster_than_readings().is_some(),
            "{}",
            r.series[0].headline
        );
        assert_eq!(
            closing_line(&r).as_deref(),
            Some("No two levels, level change, trend or correlation between readings detected in any series, and no cycle the readings can show.")
        );
    }

    /// A series of `n` steady 10 s readings, with the period search's line
    /// of `period_s` where it found one.
    fn steady_series(n: usize, period_s: Option<f64>) -> SeriesCheck {
        use timegrapher_core::longterm::Grid;
        use timegrapher_core::steadiness::{check_series, Period, SeriesKind};
        let mut seed = 7u64;
        let y = (0..n)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                250.0 + (seed >> 11) as f64 / (1u64 << 53) as f64
            })
            .collect();
        let line = |period_s| Period {
            period_s,
            significance: 10.0,
            beyond_simulated: false,
            explained: 0.5,
            peak_to_peak: 7.1,
            timing_peak_to_peak_ms: None,
            size: 7.1,
            size_unit: "deg",
            wheel: None,
            other_periods_s: vec![],
            harmonic_of: None,
            other_harmonic_of: vec![],
            rate_s_per_day: 0.0,
        };
        check_series(
            SeriesKind::Amplitude,
            Grid {
                t0: 0.0,
                step: 10.0,
                y,
            },
            None,
            period_s.map(line),
            None,
            &[],
            &Config::default(),
        )
    }

    /// The closing line never denies a cycle a series names, and says
    /// nothing of a series with too few readings to test (#4383).
    #[test]
    fn the_closing_line_denies_no_cycle_named_and_speaks_for_no_short_series() {
        let mut r = report();
        let mut says = |series: Vec<SeriesCheck>| {
            r.series = series;
            closing_line(&r)
        };
        let short = |p| steady_series(9, p);
        let long = |p| steady_series(60, p);
        assert!(short(Some(23.2)).too_short() && !long(None).too_short());
        assert_eq!(says(vec![short(None), short(Some(23.2))]), None);
        let tests = "two levels, level change, trend or correlation between readings detected";
        let some = "any series with enough readings to test";
        assert_eq!(
            says(vec![long(None), short(None)]),
            Some(format!("No cycle, {tests} in {some}."))
        );
        assert_eq!(
            says(vec![long(None), short(Some(40.0))]),
            Some(format!("No {tests} in {some}."))
        );
        // A slow cycle beside a line too fast for the readings.
        assert_eq!(
            says(vec![long(Some(5.0)), long(Some(120.0))]),
            Some(format!("No {tests} in any series."))
        );
    }

    /// With every reading the same there is no correlation to give: no
    /// line, where it read "lag-1 r NaN" (#4382).
    #[test]
    fn readings_all_the_same_give_no_independence_line() {
        use timegrapher_core::longterm::Grid;
        use timegrapher_core::steadiness::{check_series, SeriesKind};
        let s = check_series(
            SeriesKind::Amplitude,
            Grid {
                t0: 0.0,
                step: 10.0,
                y: vec![249.0; 60],
            },
            None,
            None,
            None,
            &[],
            &Config::default(),
        );
        let mut a = s.autocorrelation.unwrap();
        assert_eq!(independence_line(&a), None);
        // Lags to test, but no two neighbours read: lag 1 alone is left out.
        a.ljung_box_lags = 5;
        let line = independence_line(&a).unwrap();
        assert!(line.contains("independence   largest of 5 lags"), "{line}");
    }

    struct Log(PathBuf);
    impl Log {
        fn new(text: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "timegrapher-series-clock-{}-{}.csv",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::write(&path, text).unwrap();
            Self(path)
        }
    }
    impl Drop for Log {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    #[test]
    fn series_clock_context_retains_selected_fallback_and_all_report_fields() {
        let rep = report();
        // This is the pre-change production JSON conversion: no clock context.
        let original = serde_json::to_value(&rep).unwrap();
        assert!(original.get("clock").is_none());
        for (ppm, from) in [
            (12.5, "stored for 'input', 2026-10-15"),
            (-12.5, "from 3 USB lines in the recording, 0.2 ppm apart"),
            (0.0, "stored for 'zero input', 2026-10-15"),
        ] {
            let mut calls = 0;
            let applied = resolve_clock(
                None,
                &info(),
                600.0,
                || Ok(None),
                || {
                    calls += 1;
                    Ok(Some((ppm, from.into())))
                },
            )
            .unwrap()
            .unwrap();
            assert_eq!(calls, 1);
            let expected_fit = timegrapher_core::session::fixed_clock(ppm, 600.0).unwrap();
            assert_eq!(
                serde_json::to_value(&applied.fit).unwrap(),
                serde_json::to_value(&expected_fit).unwrap()
            );
            assert_eq!(applied.fit.map(300.0), expected_fit.map(300.0));
            let mut doc = report_document(&rep, Some(&applied)).unwrap();
            assert_eq!(
                doc.as_object_mut().unwrap().remove("clock").unwrap(),
                json!({
                    "ppm": ppm,
                    "rate_error_s_per_day": -ppm * 1e-6 * 86400.0,
                    "from": from,
                    "tracks_drift": false,
                })
            );
            assert_eq!(doc, original, "every previous report field is unchanged");
        }
        let none = resolve_clock(None, &info(), 600.0, || Ok(None), || Ok(None)).unwrap();
        let mut doc = report_document(&rep, none.as_ref()).unwrap();
        assert_eq!(
            doc.as_object_mut().unwrap().remove("clock"),
            Some(serde_json::Value::Null)
        );
        assert_eq!(doc, original);
        assert!(resolve_clock(
            None,
            &info(),
            600.0,
            || Ok(None),
            || Err("store unreadable".into())
        )
        .err()
        .unwrap()
        .contains("store unreadable"));
    }

    #[test]
    fn series_clock_log_wins_and_serializes_the_fit_actually_applied() {
        // Supplied clock entries only; no acoustic analysis or local clock store.
        // Eleven entries a minute apart, enough to correct by.
        let text: String = std::iter::once("audio_s,unix_s\n".to_string())
            .chain((0..=10).map(|i| {
                let a = i as f64 * 60.0;
                format!("{a},{}\n", 1000.0 + a * 1.0000125)
            }))
            .collect();
        let text = text.as_str();
        let log = Log::new(text);
        let applied = resolve_clock(
            Some(&log.0),
            &info(),
            600.0,
            || Ok(None),
            || panic!("explicit log must bypass stored/USB fallback"),
        )
        .unwrap()
        .unwrap();
        let pairs = clock::parse_log(text, 48000, 2).unwrap();
        let expected = ClockFit::for_rates(&pairs).unwrap();
        assert!(expected.corrects());
        assert_eq!(
            serde_json::to_value(&applied.fit).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        assert_eq!(applied.fit.map(150.0), expected.map(150.0));
        assert!((applied.fit.ppm + 12.5).abs() < 1e-6);
        let doc = report_document(&report(), Some(&applied)).unwrap();
        assert_eq!(
            doc["clock"],
            json!({
                "ppm": expected.ppm,
                "rate_error_s_per_day": expected.rate_error_s_per_day,
                "from": format!("from clock log {}", log.0.file_name().unwrap().to_string_lossy()),
                "tracks_drift": expected.tracks_drift,
            })
        );
    }

    #[test]
    fn series_clock_from_a_short_log_says_why_it_corrects_nothing() {
        let text = "audio_s,unix_s\n0,1000\n300,1300.00375\n600,1600.0075\n";
        let log = Log::new(text);
        let applied = resolve_clock(Some(&log.0), &info(), 600.0, || Ok(None), || Ok(None))
            .unwrap()
            .unwrap();
        assert!(!applied.fit.corrects());
        let clock = &report_document(&report(), Some(&applied)).unwrap()["clock"];
        assert_eq!(clock["ppm"], 0.0);
        assert_eq!(clock["withheld"]["reason"], "few_entries");
        assert_eq!(clock["withheld"]["points"], 3);
    }

    #[test]
    fn series_clock_takes_the_usb_lines_over_a_log() {
        let text = "audio_s,unix_s\n0,1000\n300,1300.00375\n600,1600.0075\n";
        let log = Log::new(text);
        let applied = resolve_clock(
            Some(&log.0),
            &info(),
            600.0,
            || {
                Ok(Some(timegrapher_core::usbclock::UsbClock {
                    ppm: 19.5,
                    lines: 12,
                    spread_ppm: 0.1,
                }))
            },
            || panic!("fallback"),
        )
        .unwrap()
        .unwrap();
        assert!(applied.fit.corrects());
        assert_eq!(
            applied.from,
            format!(
                "from 12 USB lines in the recording, 0.1 ppm apart; clock log {} for its breaks",
                log.0.file_name().unwrap().to_string_lossy()
            )
        );
        let clock = &report_document(&report(), Some(&applied)).unwrap()["clock"];
        assert_eq!(clock["ppm"], 19.5);
        assert_eq!(clock["withheld"]["reason"], "usb_lines");
        assert_eq!(clock["withheld"]["points"], 3);
    }

    #[test]
    fn series_clock_drifting_log_and_invalid_log_do_not_use_fallback() {
        let mut text = String::from("audio_s,unix_s\n");
        for i in 0..=60 {
            let audio_s = i as f64 * 600.0;
            text.push_str(&format!("{audio_s},{}\n", 1000.0 + audio_s * 1.0000125));
        }
        let log = Log::new(&text);
        let applied = resolve_clock(
            Some(&log.0),
            &info(),
            36000.0,
            || Ok(None),
            || panic!("fallback"),
        )
        .unwrap()
        .unwrap();
        assert!(applied.fit.tracks_drift);
        assert_eq!(
            report_document(&report(), Some(&applied)).unwrap()["clock"]["tracks_drift"],
            true
        );
        let bad = Log::new("audio_s,unix_s\n0,1000\n");
        let error = resolve_clock(
            Some(&bad.0),
            &info(),
            600.0,
            || Ok(None),
            || panic!("invalid log must fail rather than change clock source"),
        )
        .err()
        .unwrap();
        assert!(error.contains(&bad.0.display().to_string()));
    }
}
