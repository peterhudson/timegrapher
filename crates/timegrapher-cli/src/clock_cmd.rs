//! `timegrapher clock`: each sound input's clock error, measured once and
//! kept, so rates read on it can be corrected (see
//! `timegrapher_core::clockstore`).

use crate::output;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use timegrapher_core::audio;
use timegrapher_core::breaks;
use timegrapher_core::clock::{self, ClockFit};
use timegrapher_core::clockstore::{self, ClockStore, DeviceClock};
use timegrapher_core::library::fixed_text;
use timegrapher_core::recorder::utc;
use timegrapher_core::take;

pub enum Action {
    List,
    Set {
        device: String,
        ppm: f64,
    },
    Forget {
        device: String,
    },
    FromLog {
        log: PathBuf,
        recording: PathBuf,
        device: String,
        save: bool,
    },
    Measure {
        device: Option<String>,
        minutes: f64,
        save: bool,
    },
}

pub fn run(a: Action, json: bool) -> Result<(), String> {
    match a {
        Action::List => list(json),
        Action::Set { device, ppm } => {
            let d = DeviceClock {
                device,
                id: None,
                port: None,
                ppm,
                ppm_sd: None,
                span_s: 0.0,
                measured_utc: utc(SystemTime::now()),
                source: "set".into(),
            };
            store(d, json)
        }
        Action::Forget { device } => {
            let ((), _, p) = ClockStore::update(|s| {
                if s.remove(&device)? {
                    Ok(())
                } else {
                    Err(format!("no clock correction stored for '{device}'"))
                }
            })?;
            if json {
                output::print("clock", json!({}), &json!({ "forgot": device, "store": p }))
            } else {
                println!(
                    "Forgot the clock correction for '{device}' ({})",
                    p.display()
                );
                Ok(())
            }
        }
        Action::FromLog {
            log,
            recording,
            device,
            save,
        } => {
            if save {
                ClockStore::load()?;
            }
            let fit = from_log(&log, &recording)?;
            let d = DeviceClock::from_fit(&device, &fit, utc(SystemTime::now()), "log");
            report(
                &d,
                &fit,
                save,
                json,
                json!({ "log": log, "recording": recording }),
            )
        }
        Action::Measure {
            device,
            minutes,
            save,
        } => {
            // --minutes is checked by its flag's parser (#2574).
            if save {
                ClockStore::load()?;
            }
            measure(device.as_deref(), minutes, save, json)
        }
    }
}

fn list(json: bool) -> Result<(), String> {
    let s = ClockStore::load()?;
    s.left_out.iter().for_each(|why| eprintln!("{why}"));
    if json {
        return output::print(
            "clock",
            json!({}),
            &json!({ "store": clockstore::path(), "devices": s.devices }),
        );
    }
    match clockstore::path() {
        Some(p) => println!("Store        {}", p.display()),
        None => println!("Store        none (set TIMEGRAPHER_CONFIG_DIR)"),
    }
    if s.devices.is_empty() {
        println!("No clock corrections stored. Measure one with `timegrapher clock measure`.");
    }
    for d in &s.devices {
        println!("{}", describe(d, &s.label(d)));
    }
    Ok(())
}

/// One line about a stored correction, its input named as `name`.
pub fn describe(d: &DeviceClock, name: &str) -> String {
    let span = if d.span_s > 0.0 {
        format!(" over {} min", fixed_text(d.span_s / 60.0, 0))
    } else {
        String::new()
    };
    format!(
        "{name}: {}; {}, {}{span}",
        d.error_text(),
        d.how_text(),
        d.measured_utc
    )
}

fn store(d: DeviceClock, json: bool) -> Result<(), String> {
    let ((d, new), _, p) = ClockStore::update(|s| {
        let new = d.id.is_none() && s.named(&d.device).is_err();
        Ok((s.set_named(d)?, new))
    })?;
    if let Some(why) = d.unlikely_text() {
        eprintln!("note: {why}");
    }
    // Not checked against the inputs plugged in now: the microphone may be
    // unplugged, and asking the sound system can block (#2683).
    if new {
        eprintln!(
            "note: no clock correction was stored for '{}' before; only an input of that name \
             uses it (`timegrapher devices` lists them)",
            d.device
        );
    }
    if json {
        output::print("clock", json!({}), &json!({ "stored": d, "store": p }))
    } else {
        println!("Stored       {}", describe(&d, &d.device));
        println!("             in {}", p.display());
        Ok(())
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "measures the sound card from its log; opens no take"
)]
fn from_log(log: &Path, recording: &Path) -> Result<ClockFit, String> {
    let info = audio::info(recording).map_err(|e| format!("{}: {e}", recording.display()))?;
    let text = fs::read_to_string(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let pairs = clock::parse_log(&text, info.sample_rate, info.bytes_per_frame)
        .map_err(|e| format!("{}: {e}", log.display()))?;
    let waited = timegrapher_core::waited::in_log(&text, info.sample_rate);
    let mut fit = ClockFit::of_take(&pairs)
        .and_then(|f| f.across(&waited))
        .map_err(|e| format!("{}: {e}", log.display()))?;
    // The take's own breaks, as `long` places them, or sound it lost reads
    // as a clock error (#3405).
    let take = breaks::whole_take(recording);
    let files: Vec<&Path> = take.iter().map(PathBuf::as_path).collect();
    match breaks::of_files_on_clock(&files, Some(&mut fit), info.sample_rate).unlisted {
        None => Ok(fit),
        Some(why) => Err(format!(
            "{}: {}, so sound it lost can't be told from a clock error",
            recording.display(),
            why.what()
        )),
    }
}

/// Whether, and as whose, a measured clock is stored.
#[derive(Clone, Copy, PartialEq)]
enum Keep {
    No,
    /// The input a person named.
    Named,
    /// The input listened to; whether another listed has its name.
    #[cfg_attr(not(feature = "live"), allow(dead_code))]
    Input {
        twin: bool,
    },
}

impl From<bool> for Keep {
    fn from(save: bool) -> Keep {
        match save {
            true => Keep::Named,
            false => Keep::No,
        }
    }
}

fn report(
    d: &DeviceClock,
    fit: &ClockFit,
    keep: impl Into<Keep>,
    json: bool,
    input: Value,
) -> Result<(), String> {
    let keep = keep.into();
    let path = if keep != Keep::No {
        // A correction too loose to correct a take's rates by is not stored
        // either, or it would correct every later take on the card.
        if let Some(w) = fit.unsure() {
            return Err(refusal(d, &w));
        }
        // Stored, it would lose its bound and pass for a measurement (#4769).
        if let Some(bound) = fit.bound_ppm() {
            return Err(too_rough(d, bound));
        }
        let ((), _, p) = ClockStore::update(|s| match keep {
            Keep::Input { twin } => {
                s.keep(d.clone(), twin);
                Ok(())
            }
            _ => s.set_named(d.clone()).map(drop),
        })?;
        Some(p)
    } else {
        None
    };
    if json {
        return output::print(
            "clock",
            input,
            &json!({ "measured": d, "fit": fit, "stored_in": path }),
        );
    }
    println!("Clock        {}", describe(d, &d.device));
    println!(
        "             {} entries ({} dropped as late), {} ms rms about the fit",
        fit.points,
        fit.rejected,
        fixed_text(fit.residual_ms, 1)
    );
    match path {
        Some(p) => println!("Stored       in {}", p.display()),
        None => println!("Not stored   (add --save to keep it)"),
    }
    Ok(())
}

/// Why a measurement is not stored: what it measured, and the rule.
fn refusal(d: &DeviceClock, w: &clock::Withheld) -> String {
    format!(
        "not stored: {} entries over {} s measure '{}' at {} ppm; a stored correction needs {} entries or more and a standard error of at most {} ppm (as a take's own log does to correct its rates)",
        w.points,
        fixed_text(w.span_s, 0),
        d.device,
        w.ppm_text(),
        clock::MIN_POINTS,
        fixed_text(clock::MAX_SD_PPM, 0)
    )
}

/// Why a clock that a log only bounds ([`ClockFit::bound_ppm`]) isn't
/// stored: `bound` is how far, in ppm, it can be from what was measured.
fn too_rough(d: &DeviceClock, bound: f64) -> String {
    let min = |s: f64| fixed_text(s / 60.0, 0);
    // The entries of a run that long span a little less, up to the time
    // between two of them.
    let then = if d.span_s < clock::PACED_MEASURE_S - 60.0 {
        format!(
            "{} min was too short to show how fast the microphone's clock runs; measure it for \
             {} min or more, without a break",
            min(d.span_s),
            min(clock::PACED_MEASURE_S)
        )
    } else {
        format!(
            "{} min shows only that the microphone's clock runs between {} and {} ppm fast; only a \
             longer time without a break can show more",
            min(d.span_s),
            fixed_text(d.ppm - bound, 1),
            fixed_text(d.ppm + bound, 1)
        )
    };
    format!(
        "not stored: the computer hands over the sound of '{}' in blocks at its own pace, and {then}",
        d.device
    )
}

/// Listen for `minutes`, comparing the audio that arrives against the
/// system clock.
#[cfg(feature = "live")]
fn measure(device: Option<&str>, minutes: f64, save: bool, json: bool) -> Result<(), String> {
    use timegrapher_core::capture::{self, Event};
    let (dev, info) = capture::find(device)?;
    let seconds = minutes * 60.0;
    let (cap, rec, _) = capture::open_for_duration(&dev, &info, None, seconds)?;
    let port = capture::usb_port(&info.id);
    let keep = match save {
        true => {
            let listed = capture::list().unwrap_or_default();
            let twin = capture::has_twin(&listed, Some(&info.id), &info.name);
            Keep::Input { twin }
        }
        false => Keep::No,
    };
    eprintln!(
        "timing '{}' against the system clock for {} min; the system clock must be kept by NTP. Nothing needs to be on the microphone.",
        info.name,
        fixed_text(minutes, 0)
    );
    let mut tr = clock::ClockTracker::new(rec.sample_rate).of_input(Some(&info.id));
    if tr.needed_s() > clock::MEASURE_S.max(seconds) {
        eprintln!(
            "note: Windows hands the sound over at the computer's pace, so this may be too short to show how fast the microphone's clock runs; use --minutes {} or more",
            fixed_text(tr.needed_s() / 60.0, 0)
        );
    }
    let mut next = 60.0;
    while tr.audio_s() < seconds {
        match cap.rx.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(Event::Audio(b)) => tr.push(b.samples.len(), b.at),
            Ok(Event::Error(e)) => return Err(format!("the input failed: {e}")),
            // The fit needs every frame's arrival.
            Ok(Event::Lost(_)) => return Err(timegrapher_core::capture::LOST_TEXT.into()),
            Ok(Event::Glitch) => return Err(timegrapher_core::capture::GLITCH_TEXT.into()),
            Ok(Event::End) => break,
            Err(_) => return Err("the input stopped delivering audio".into()),
        }
        if tr.audio_s() >= next {
            next += 60.0;
            if let Some(f) = tr.fit() {
                eprintln!(
                    "{:>5} min  {} ppm",
                    fixed_text(tr.audio_s() / 60.0, 1),
                    clock::ppm_pm_text(f.ppm, Some(f.ppm_sd))
                );
            }
        }
    }
    drop(cap);
    let fit = tr
        .fit()
        .ok_or("too little audio to measure the clock; listen for longer")?;
    let d = DeviceClock::from_fit(&info.name, &fit, utc(SystemTime::now()), "measure")
        .with_id(Some(info.id.clone()).filter(|i| !i.is_empty()))
        .with_port(port);
    let input =
        json!({ "source": serde_json::to_value(&rec).unwrap_or(Value::Null), "minutes": minutes });
    report(&d, &fit, keep, json, input)
}

#[cfg(not(feature = "live"))]
fn measure(_: Option<&str>, _: f64, _: bool, _: bool) -> Result<(), String> {
    Err("this build has no sound input support; use `clock from-log`, or build with --features live".into())
}

/// A take's clock as every command reads it ([`take::clock`]), with where
/// it came from in words.
pub struct AppliedClock {
    pub fit: ClockFit,
    /// The USB lines' or the correction's ppm, when they give the rate.
    pub ppm: Option<f64>,
    pub from: String,
}

impl AppliedClock {
    /// The clock core read (`take::open_entry`, `take::read_clock`): its
    /// `fit`, the USB lines' or correction's `ppm`, and its `source` in
    /// words; none on the sound card's clock.
    pub fn of(fit: Option<ClockFit>, ppm: Option<f64>, source: Option<String>) -> Option<Self> {
        fit.map(|fit| AppliedClock {
            fit,
            ppm,
            from: source.unwrap_or_default(),
        })
    }
}

/// The correction to apply to a recording, and the sound card's error
/// read from its USB lines, each with its source text, as core reads
/// them for every surface.
pub use take::correction;

#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "tests build the clock they expect by hand"
)]
mod tests {
    use super::*;

    #[test]
    fn saved_report_merges_latest_store_and_refuses_late_invalid_store() {
        const MARKER: &str = "TIMEGRAPHER_CLOCK_REPORT_TEST_CHILD";
        if std::env::var_os(MARKER).is_none() {
            let root = std::env::temp_dir().join(format!("tg-clock-report-{}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "clock_cmd::tests::saved_report_merges_latest_store_and_refuses_late_invalid_store", "--nocapture"])
                .env(MARKER, "1").env("TIMEGRAPHER_CONFIG_DIR", &root).output().unwrap();
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "child must execute report test"
            );
            fs::remove_dir_all(root).unwrap();
            return;
        }
        // Model the real preflight -> potentially long measurement -> report sequence.
        ClockStore::load().unwrap();
        let fit = ClockFit::fixed(20.0, 1200.0);
        let measured = DeviceClock::from_fit("measured", &fit, "now".into(), "measure");
        let late = DeviceClock::from_fit(
            "added during measurement",
            &ClockFit::fixed(3.0, 60.0),
            "later".into(),
            "set",
        );
        let mut changed = ClockStore::default();
        changed.set(late.clone());
        let path = changed.save().unwrap();
        report(&measured, &fit, true, true, json!({})).unwrap();
        let saved = ClockStore::load().unwrap();
        assert_eq!(saved.get(&late.device), Some(&late));
        assert_eq!(saved.get(&measured.device), Some(&measured));
        // A store that becomes invalid after preflight must not be overwritten.
        ClockStore::load().unwrap();
        let invalid = r#"{"schema":"timegrapher.clocks/2","devices":[{"device":"late invalid","ppm":1000000,"span_s":0,"measured_utc":"later","source":"set"}]}"#;
        fs::write(&path, invalid).unwrap();
        assert!(report(&measured, &fit, true, true, json!({}))
            .unwrap_err()
            .contains("ppm"));
        assert_eq!(fs::read_to_string(path).unwrap(), invalid);
    }

    #[test]
    fn a_log_too_short_to_correct_by_is_not_stored() {
        // Six entries over 42 s, as a short take's log: measured, but loose.
        let pairs: Vec<(f64, f64)> = [0.0, 0.029, -0.031, 0.012, 0.004, -0.018]
            .iter()
            .enumerate()
            .map(|(i, j)| (i as f64 * 8.4, 1.7e9 + i as f64 * 8.4 * (1.0 + 6e-6) + j))
            .collect();
        let fit = ClockFit::new(&pairs).unwrap();
        let d = DeviceClock::from_fit("card", &fit, "now".into(), "log");
        let e = report(&d, &fit, true, true, json!({})).unwrap_err();
        assert!(
            e.starts_with("not stored: 6 entries over 42 s measure 'card' at "),
            "{e}"
        );
        assert!(
            e.contains("10 entries or more and a standard error of at most 20 ppm"),
            "{e}"
        );
        // Without --save it is still reported.
        report(&d, &fit, false, true, json!({})).unwrap();
    }

    /// The first ten minutes of the log of a microphone on Windows, with
    /// one 10 ms block that had waited: its ± is that block over the log
    /// (#4754).
    #[test]
    fn a_log_with_one_block_that_waited_says_how_little_it_knows() {
        let dir = std::env::temp_dir().join(format!("tg-clock-waited-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (log, wav) = (dir.join("clock.csv"), dir.join("take.wav"));
        let all = include_str!("../../timegrapher-core/tests/fixtures/waited-4754.csv");
        let first: Vec<&str> = all.lines().take(67).collect();
        fs::write(&log, first.join("\n")).unwrap();
        let (samples, sample_rate) = (vec![0.0; 48_000], 48_000);
        let audio = audio::Audio {
            samples,
            sample_rate,
        };
        audio::write_wav(&wav, &audio).unwrap();
        let fit = from_log(&log, &wav).unwrap();
        fs::remove_dir_all(&dir).ok();
        assert!((fit.span_s - 580.0).abs() < 11.0, "{fit:?}");
        assert!(
            fit.ppm.abs() < 1.0 && (fit.ppm_sd - 17.2).abs() < 0.5,
            "{fit:?}"
        );
    }
}
