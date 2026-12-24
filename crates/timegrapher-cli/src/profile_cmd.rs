//! `timegrapher profile`: the sound of the Tick and of the Tock (the JSON
//! keeps `a` for the Tick and `b` for the Tock), with the
//! unlock, drop and sound marks the engine measured on them.

use std::fmt::Write as _;
use std::path::Path;
use timegrapher_core::analysis::{analyze, AnalysisConfig};
use timegrapher_core::library::{base_digits, fixed_text, signed_text};
use timegrapher_core::load;
use timegrapher_core::palette::{BAND_FILL, LIGHT};
use timegrapher_core::profile::{self, Side, TickProfile};

/// The type a page or picture is set in: Inter where the reader has it,
/// else their system's (brand guide, section 5).
pub(crate) const FONT: &str = "Inter, system-ui, sans-serif";

pub struct Options<'a> {
    pub cfg: AnalysisConfig,
    /// Start of the stretch, seconds from the start of the recording.
    pub at_s: f64,
    pub span_s: f64,
    pub json: bool,
    pub svg: Option<&'a Path>,
}

pub fn run(file: &Path, o: &Options) -> Result<(), String> {
    let audio = load(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let fs = audio.sample_rate as f64;
    let dur = audio.samples.len() as f64 / fs;
    let a = analyze(&audio, &o.cfg);
    let bph = a.summary.bph;
    // The rate the stretch is said to be read at: the one set, or none on
    // Auto where no regular beat is heard (Norm on #2738), as `analyze`
    // gives it.
    let (_, given) = timegrapher_core::measure::watch_beats(
        a.summary.heard_as_watch(),
        a.summary.beats_found,
        bph,
        a.summary.bph_set,
    );
    let beat = timegrapher_core::timing::beat_period_s(a.summary.overall.as_ref(), bph);
    let from = o.at_s.clamp(0.0, dur);
    let to = (from + o.span_s).min(dur);
    if to - from < 1.0 {
        return Err(format!(
            "the stretch {}–{} s is too short",
            fixed_text(from, 1),
            fixed_text(to, 1)
        ));
    }
    // The sound the beats were read from (#3015).
    let heard = o.cfg.usb_whine.heard(&audio.samples, fs);
    let env = timegrapher_core::dsp::envelope(&heard, fs, &o.cfg.envelope);
    let amp = &o.cfg.amplitude;
    let w = timegrapher_core::amplitude::profile_window_at(&a.amplitude_windows, to, 2.0 * beat);
    // No Tick or Tock where no watch is heard, or none yet under the
    // 10 s its verdict waits for (`Summary::heard_as_watch`): the peaks
    // found are noise, as `analyze` counts no beats of a watch there
    // (#2944).
    let profiles = if a.summary.heard_as_watch() {
        profile::profiles(&env, fs, &a.beats, 2.0 * beat, from, to, amp, w)
    } else {
        [None, None]
    };
    if let Some(p) = o.svg {
        std::fs::write(p, svg(&profiles, file, from, to, o.cfg.amplitude.lift_deg))
            .map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if o.json {
        let mut settings = serde_json::json!({
            "bph": given,
            "lift_deg": o.cfg.amplitude.lift_deg,
            "notch_hz": o.cfg.envelope.notch_hz,
            "highpass_hz": o.cfg.envelope.highpass_hz,
            "from_s": from,
            "to_s": to,
        });
        if !o.cfg.usb_whine.is_off() {
            settings["usb_whine"] = serde_json::json!(o.cfg.usb_whine);
        }
        let body = serde_json::json!({ "a": profiles[0], "b": profiles[1] });
        crate::output::print(
            "profile",
            crate::output::input(&[file.to_path_buf()], settings),
            &body,
        )?;
    } else {
        println!(
            "Stretch      {}–{} s{}, lift angle {} deg; times in ms from the beat",
            fixed_text(from, 1),
            fixed_text(to, 1),
            crate::long::at_bph_words(given),
            o.cfg.amplitude.lift_deg
        );
        for p in profiles.iter().flatten() {
            print_side(p);
        }
        // Where no watch is heard, `analyze`'s own line for it: no regular
        // beat found, or no verdict yet under 10 s (as `shape`, #2371).
        let unheard = (!a.summary.heard_as_watch())
            .then(|| {
                crate::no_watch_line(&a.summary).or_else(|| crate::regularity_line(&a.summary))
            })
            .flatten();
        if let Some(line) = unheard {
            println!("{line}");
        } else if profiles.iter().all(Option::is_none) {
            println!("No beats clean enough for a profile in this stretch.");
        }
    }
    Ok(())
}

fn ms(v: Option<f64>) -> String {
    v.map_or("-".into(), |x| signed_text(x, 2))
}

fn print_side(p: &TickProfile) {
    let name = match p.side {
        Side::A => "Tick",
        Side::B => "Tock",
    };
    println!(
        "{name:<12} {} beats; unlock {}, drop {}, peak {}; sounds {} / {} / {}; amplitude {}",
        p.beats,
        ms(p.unlock_ms),
        ms(p.drop_ms),
        ms(p.peak_ms),
        ms(p.sound1_ms),
        ms(p.sound2_ms),
        ms(p.sound3_ms),
        p.amplitude_deg.map_or("- (out of range)".into(), |a| {
            format!("{} deg", fixed_text(a, base_digits::AMPLITUDE))
        }),
    );
}

/// Two stacked plots (tick above tock) on a log level scale, with the median, the
/// 10–90% band and the marks, in the light palette: each side in its own
/// colour, everything else grey (brand guide, sections 4 and 5).
fn svg(profiles: &[Option<TickProfile>; 2], file: &Path, from: f64, to: f64, lift: f64) -> String {
    let (w, h, ml, mr, mt, gap) = (900.0, 260.0, 60.0, 20.0, 40.0, 50.0);
    let total = mt + 2.0 * h + gap + 56.0;
    let mut s = String::new();
    let _ = write!(
        s,
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{total}" font-family="{FONT}" font-size="12" fill="{text}">
<rect width="100%" height="100%" fill="{card}"/>
<text x="{ml}" y="20" font-size="14">{} — {from:.1}–{to:.1} s, lift {lift}°</text>
"##,
        timegrapher_core::xml::escape(&file.file_name().map_or("".into(), |n| n.to_string_lossy())),
        text = LIGHT.text.css(),
        card = LIGHT.card.css(),
    );
    // A shared level scale so the two sides can be compared.
    let all = profiles.iter().flatten();
    let lo = all
        .clone()
        .map(|p| p.floor.max(1e-6))
        .fold(f32::INFINITY, f32::min)
        * 0.7;
    let hi = all
        .flat_map(|p| p.p90.iter().copied())
        .fold(lo * 2.0, f32::max)
        * 1.3;
    for (i, p) in profiles.iter().enumerate() {
        let y0 = mt + i as f64 * (h + gap);
        let label = if i == 0 { "Tick" } else { "Tock" };
        let _ = writeln!(
            s,
            r##"<rect x="{ml}" y="{y0}" width="{}" height="{h}" fill="none" stroke="{}"/><text x="{ml}" y="{}">{label}</text>"##,
            w - ml - mr,
            LIGHT.over_card(LIGHT.axis_opacity).css(),
            y0 - 6.0
        );
        let Some(p) = p else {
            let _ = writeln!(
                s,
                r##"<text x="{}" y="{}">no profile</text>"##,
                ml + 10.0,
                y0 + 20.0
            );
            continue;
        };
        side(&mut s, p, &Frame { w, h, ml, mr }, y0, (lo, hi));
    }
    let _ = writeln!(
        s,
        r##"<text x="{}" y="{}" text-anchor="middle" fill="{}">ms from the beat (drop); level on a log scale</text>
<text x="{}" y="{}" text-anchor="middle" fill="{}">line: mean of the middle half of beats; band: 10–90% of beats; dashed: the engine's unlock and drop; dotted: its sounds 1 to 3</text></svg>"##,
        w / 2.0,
        total - 22.0,
        LIGHT.text_secondary.css(),
        w / 2.0,
        total - 6.0,
        LIGHT.text_secondary.css()
    );
    s
}

/// Where a side's plot sits on the drawing: width, plot height, left and
/// right margins.
#[derive(Clone, Copy)]
struct Frame {
    w: f64,
    h: f64,
    ml: f64,
    mr: f64,
}

/// One side's sound drawn at `y0`: its band and line on the shared level
/// scale `lo..hi`, the time grid, the engine's marks and its amplitude.
fn side(s: &mut String, p: &TickProfile, f: &Frame, y0: f64, (lo, hi): (f32, f32)) {
    let Frame { w, h, ml, mr } = *f;
    let colour = match p.side {
        Side::A => LIGHT.tick,
        Side::B => LIGHT.tock,
    }
    .css();
    let (secondary, mark) = (LIGHT.text_secondary.css(), LIGHT.callout.css());
    let axis = LIGHT.over_card(LIGHT.axis_opacity).css();
    let n = p.median.len();
    let t1 = p.t0_ms + (n - 1) as f64 * p.step_ms;
    let xs = |t: f64| ml + (t - p.t0_ms) / (t1 - p.t0_ms) * (w - ml - mr);
    let ys = |v: f32| {
        let v = v.max(lo) as f64;
        y0 + h - (v.ln() - (lo as f64).ln()) / ((hi as f64).ln() - (lo as f64).ln()) * h
    };
    let t = |k: usize| p.t0_ms + k as f64 * p.step_ms;
    let mut band = String::new();
    for (k, &v) in p.p90.iter().enumerate().take(n) {
        let _ = write!(band, "{:.1},{:.1} ", xs(t(k)), ys(v));
    }
    for k in (0..n).rev() {
        let _ = write!(band, "{:.1},{:.1} ", xs(t(k)), ys(p.p10[k]));
    }
    let _ = writeln!(
        s,
        r##"<polygon points="{band}" fill="{colour}" fill-opacity="{BAND_FILL}" stroke="none"/>"##
    );
    let line: String = (0..n)
        .map(|k| format!("{:.1},{:.1} ", xs(t(k)), ys(p.median[k])))
        .collect();
    let _ = writeln!(
        s,
        r##"<polyline points="{line}" fill="none" stroke="{colour}" stroke-width="1.5"/>"##
    );
    // Time grid every 2 ms.
    let mut g = (p.t0_ms / 2.0).ceil() * 2.0;
    while g <= t1 {
        let x = xs(g);
        let _ = writeln!(
            s,
            r##"<line x1="{x:.1}" y1="{}" x2="{x:.1}" y2="{}" stroke="{axis}"/><text x="{x:.1}" y="{}" text-anchor="middle" fill="{secondary}">{}</text>"##,
            y0 + h,
            y0 + h + 4.0,
            y0 + h + 16.0,
            fixed_text(g, 0)
        );
        g += 2.0;
    }
    // The beat's own marks dashed, its three sounds dotted a row below.
    let marks = [
        (p.unlock_ms, "unlock", "4 3", 0.0),
        (p.drop_ms, "drop", "4 3", 0.0),
        (p.sound1_ms, "1", "1 3", 13.0),
        (p.sound2_ms, "2", "1 3", 13.0),
        (p.sound3_ms, "3", "1 3", 13.0),
    ];
    for (m, name, dash, down) in marks {
        if let Some(m) = m {
            let x = xs(m);
            let ty = y0 + 14.0 + down;
            let _ = writeln!(
                s,
                r##"<line x1="{x:.1}" y1="{y0}" x2="{x:.1}" y2="{}" stroke="{mark}" stroke-dasharray="{dash}"/><text x="{:.1}" y="{ty:.1}" fill="{mark}">{name}</text>"##,
                y0 + h,
                x + 3.0
            );
        }
    }
    let amp = p.amplitude_deg.map_or("out of range".into(), |a| {
        format!("{}°", fixed_text(a, base_digits::AMPLITUDE))
    });
    let _ = writeln!(
        s,
        r##"<text x="{}" y="{}" text-anchor="end">{} beats, amplitude {amp}</text>"##,
        w - mr - 4.0,
        y0 + 16.0,
        p.beats
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `doc` is well-formed as far as an SVG writer can break it:
    /// every tag closes in order, and every `&` starts an entity.
    fn well_formed(doc: &str) -> Result<(), String> {
        let mut open: Vec<&str> = Vec::new();
        let mut rest = doc;
        while let Some(i) = rest.find(['<', '&']) {
            let (text, at) = rest.split_at(i);
            if text.contains('>') {
                return Err(format!("a bare > in {text:?}"));
            }
            if let Some(after) = at.strip_prefix('&') {
                let end = after.find(';').ok_or("an & with no ;")?;
                let name = &after[..end];
                if !matches!(name, "amp" | "lt" | "gt" | "quot" | "apos") && !name.starts_with('#')
                {
                    return Err(format!("a bare & before {name:?}"));
                }
                rest = &after[end + 1..];
                continue;
            }
            let end = at.find('>').ok_or("a tag with no >")?;
            let tag = &at[1..end];
            if tag.matches('"').count() % 2 == 1 || tag[1..].contains('<') {
                return Err(format!("a broken tag {tag:?}"));
            }
            let name = tag
                .trim_start_matches('/')
                .split([' ', '/'])
                .next()
                .unwrap_or("");
            if tag.starts_with('/') {
                if open.pop() != Some(name) {
                    return Err(format!("</{name}> closes nothing open"));
                }
            } else if !tag.ends_with('/') {
                open.push(name);
            }
            rest = &at[end + 1..];
        }
        open.is_empty()
            .then_some(())
            .ok_or(format!("{open:?} left open"))
    }

    /// A file name with `&`, `<`, `>` and `"` in it is escaped in the
    /// exported SVG, which stays well-formed (#1649).
    #[test]
    fn a_file_name_with_markup_leaves_the_svg_well_formed() {
        let doc = svg(
            &[None, None],
            Path::new("watch & <\"test\">.wav"),
            0.0,
            2.0,
            52.0,
        );
        well_formed(&doc).unwrap();
        assert!(
            doc.contains("watch &amp; &lt;&quot;test&quot;&gt;.wav"),
            "{doc}"
        );
        // The checker catches what the escaper prevents.
        assert!(well_formed("<svg><text>watch & test</text></svg>").is_err());
        assert!(well_formed("<svg><text>a <b</text></svg>").is_err());
    }

    /// Each side is drawn in its own palette colour, everything else in
    /// greys (#3545).
    #[test]
    fn the_picture_draws_each_side_in_its_colour() {
        let side = |side| {
            Some(TickProfile {
                side,
                beats: 1,
                t0_ms: 0.0,
                step_ms: 1.0,
                median: vec![1.0; 3],
                p10: vec![0.5; 3],
                p90: vec![2.0; 3],
                floor: 0.1,
                unlock_ms: Some(0.5),
                drop_ms: Some(1.0),
                peak_ms: None,
                amplitude_deg: None,
                sound1_ms: Some(0.5),
                sound2_ms: None,
                sound3_ms: Some(1.0),
                drop_not_apart: false,
            })
        };
        let doc = svg(
            &[side(Side::A), side(Side::B)],
            Path::new("a.wav"),
            0.0,
            1.0,
            52.0,
        );
        well_formed(&doc).unwrap();
        let greys = [
            LIGHT.text,
            LIGHT.text_secondary,
            LIGHT.callout,
            LIGHT.card,
            LIGHT.over_card(LIGHT.axis_opacity),
        ];
        let known: Vec<String> = greys
            .iter()
            .chain([&LIGHT.tick, &LIGHT.tock])
            .map(|c| c.css())
            .collect();
        for (i, _) in doc.match_indices("=\"#") {
            let hex = &doc[i + 2..i + 9];
            assert!(known.iter().any(|k| k == hex), "{hex}");
        }
        for c in [LIGHT.tick, LIGHT.tock] {
            assert_eq!(doc.matches(&c.css()).count(), 2, "line and band");
        }
    }
}
