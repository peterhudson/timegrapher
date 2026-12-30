//! Opening the take `session` reads: its options, its session file and its
//! calibre.

use super::{Said, Say};
use crate::analysis::AnalysisConfig;
use crate::calibre_store::{self, UserCalibres};
use crate::periodicity::Wheel;
use crate::position_names::PositionNames;
use crate::session::{Manifest, Position, RecordingEntry};
use crate::take::MANIFEST;
use crate::{calibres, take};
use std::fs;
use std::path::{Path, PathBuf};

/// How a take is read: what the command's flags give, none of them set by
/// default.
#[derive(Debug, Clone, Default)]
pub struct Options {
    pub bph: Option<u32>,
    pub lift: Option<f64>,
    /// A calibre in the table (`calibres`): its beat rate, lift angle and
    /// wheels, where the flags and the session file give none.
    pub calibre: Option<String>,
    pub settle: Option<f64>,
    pub no_shape: bool,
    pub no_cycles: bool,
    /// The names the text and CSV reports give positions (#1994).
    pub position_names: PositionNames,
}

#[derive(Debug)]
pub struct SessionCalibre {
    /// The calibre the take is read with, if the table knows one.
    pub calibre: Option<take::Calibre>,
    escape_teeth: Option<u32>,
    manifest_name: Option<String>,
}

impl SessionCalibre {
    /// The wheels to name in a reading at `bph` ([`take::wheels`]).
    pub fn wheels(&self, bph: u32) -> Vec<Wheel> {
        take::wheels(self.calibre.as_ref(), self.escape_teeth, bph)
    }
}

impl Options {
    /// Resolve all names from one catalogue read. Unknown manifest names are labels.
    pub fn calibre(&self, m: &Manifest, say: Say) -> Result<SessionCalibre, String> {
        let user = if self.calibre.is_some() || m.calibre.is_some() {
            match calibre_store::default_path() {
                Some(path) => UserCalibres::load(&path)?,
                None => UserCalibres::default(),
            }
        } else {
            UserCalibres::default()
        };
        self.calibre_with(m, &user, say)
    }

    pub fn calibre_with(
        &self,
        m: &Manifest,
        user: &UserCalibres,
        say: Say,
    ) -> Result<SessionCalibre, String> {
        let inherited = m
            .calibre
            .as_deref()
            .and_then(|name| take::calibre_named(name, user));
        if let Some(note) = (m.calibre.as_deref())
            .zip(inherited.as_ref())
            .and_then(|(name, c)| take::also_named(name, &c.name))
        {
            say(Said::AlsoNamed(note));
        }
        let manifest_name = inherited.as_ref().map(|c| c.name.clone());
        let calibre = match self.calibre.as_deref() {
            Some(name) => Some(take::calibre_given(name, user).map_err(|e| {
                // A name several share is refused with those it names.
                if take::calibre_typed(name, user).is_err() {
                    return e;
                }
                // Retain the session command's existing actionable known-name list.
                format!(
                    "{e}; known: {}",
                    calibres::all()
                        .iter()
                        .map(|c| c.calibre.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?),
            None => inherited,
        };
        Ok(SessionCalibre {
            calibre,
            escape_teeth: m.escape_teeth,
            manifest_name,
        })
    }

    /// Where the calibre and the values that win over it disagree, with
    /// the value used: the beat rate as `read` with.
    pub(super) fn calibre_notes(
        &self,
        m: &Manifest,
        selection: &SessionCalibre,
        read: &AnalysisConfig,
    ) -> Vec<String> {
        let Some(c) = selection.calibre.as_ref() else {
            return Vec::new();
        };
        let mut notes = Vec::new();
        if self.calibre.is_some() {
            if let Some(other) = selection.manifest_name.as_deref() {
                if other != c.name {
                    notes.push(format!(
                        "the session file names the {}, --calibre the {}; using the {}",
                        other, c.name, c.name
                    ));
                }
            }
        }
        let from = |flag: bool| if flag { "the flag" } else { "the session file" };
        notes.extend(crate::set_rate::session_set_aside_text(Some(c), read.bph));
        if let Some((b, cb)) = (read.bph)
            .zip(c.bph)
            .filter(|&(b, cb)| b != cb && crate::set_rate::in_range(cb))
        {
            // A take kept without its sound is read at the rate it was
            // kept with, whatever is given (#4140).
            notes.push(match self.bph.or(m.bph) == Some(b) {
                true => format!(
                    "the {} beats at {cb} bph, {} says {b}; using {b}",
                    c.name,
                    from(self.bph.is_some())
                ),
                false => format!("the {} beats at {cb} bph; this is read at {b}", c.name),
            });
        }
        // The lift read by core's one rule (#2226): an assumed lift in the
        // session file gives way to the calibre's, so it is no conflict.
        let lift = take::lift_setting(self.lift, Some(m), Some(c));
        if let Some(cl) = c
            .lift_angle_deg
            .filter(|_| lift.from != take::SettingFrom::Calibre)
        {
            let l = lift.lift_deg;
            if (l - cl).abs() > 1e-9 {
                notes.push(format!(
                    "the {}'s lift angle is {cl}°, {} says {l}°; using {l}°",
                    c.name,
                    from(lift.from == take::SettingFrom::Given)
                ));
            }
        }
        if let (Some(t), Some(ct)) = (m.escape_teeth, c.escape_teeth) {
            if t != ct {
                notes.push(format!(
                    "the {}'s escape wheel has {ct} teeth, the session file says {t}; using {t}",
                    c.name
                ));
            }
        }
        notes
    }

    /// What the flags give before the session file.
    pub(super) fn given(&self) -> take::Given {
        take::Given {
            bph: self.bph,
            lift_deg: self.lift,
        }
    }

    /// Beat rate: the flag, else the session file, else the calibre's;
    /// none means it is measured ([`take::stream_settings`]). Before a
    /// take recorded on Auto is read so: [`stream_config`] gives the rate
    /// read at, which `summary.json` says.
    #[cfg(test)]
    pub(super) fn bph(&self, m: &Manifest, cal: Option<&take::Calibre>) -> Option<u32> {
        take::stream_settings(m, cal, self.given()).analysis.bph
    }

    /// Lift angle: the flag, else the session file, else the calibre's,
    /// else the default ([`take::stream_settings`]).
    pub(super) fn lift(&self, m: &Manifest, cal: Option<&take::Calibre>) -> f64 {
        take::stream_settings(m, cal, self.given())
            .analysis
            .amplitude
            .lift_deg
    }
}

/// Recordings named on the command line, or found in a folder: each
/// audio file is one recording, and so is each subfolder of segments.
pub fn scan(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for p in paths {
        if !p.is_dir() {
            // Not there: said so, not that its name gives no position (#3475).
            fs::metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
            out.push(p.clone());
            continue;
        }
        let mut inner: Vec<PathBuf> = fs::read_dir(p)
            .map_err(|e| format!("{}: {e}", p.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|q| take::is_sound(q) || (q.is_dir() && take::has_sound(q)))
            .collect();
        inner.sort();
        if inner.is_empty() {
            return Err(format!("{}: no recordings found", p.display()));
        }
        out.extend(inner);
    }
    Ok(out)
}

pub fn rel(p: &Path, base: &Path) -> String {
    p.strip_prefix(base)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/")
}

/// A session file, the folder holding it, and the folder it came from.
pub fn load_manifest(paths: &[PathBuf]) -> Result<(Manifest, PathBuf), String> {
    let single = match paths {
        [p] => Some(p),
        _ => None,
    };
    let file = single.and_then(|p| {
        if p.is_dir() && p.join(MANIFEST).is_file() {
            Some(p.join(MANIFEST))
        } else if p.extension().is_some_and(|e| e == "toml") {
            Some(p.clone())
        } else {
            None
        }
    });
    if let Some(f) = file {
        let (m, base, _) = load_manifest_file(&f)?;
        return Ok((m, base));
    }
    // No session file: every recording, with its position from its name.
    let base = match single {
        Some(p) if p.is_dir() => p.clone(),
        _ => PathBuf::from("."),
    };
    let files = scan(paths)?;
    let recordings = files
        .iter()
        .map(|f| RecordingEntry {
            file: rel(f, &base),
            ..Default::default()
        })
        .collect();
    Ok((
        Manifest {
            recordings,
            ..Default::default()
        },
        base,
    ))
}

/// Identity is computed from the exact UTF-8 bytes parsed, not a later reread.
pub fn load_manifest_file(f: &Path) -> Result<(Manifest, PathBuf, String), String> {
    let text = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
    let mut m: Manifest = toml::from_str(&text).map_err(|e| format!("{}: {e}", f.display()))?;
    m.validate_analysis_inputs()
        .map_err(|e| format!("{}: {e}", f.display()))?;
    check_times(&m).map_err(|e| format!("{}: {e}", f.display()))?;
    if m.recordings.is_empty() {
        return Err(format!("{}: no [[recording]] entries", f.display()));
    }
    let base = f
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    crate::recorder::keep_placed(&base, &text, &mut m);
    Ok((m, base, crate::archive::sha256_hex(text.as_bytes())))
}

/// Seconds that must be a finite number of at least `min` (or above it,
/// when `above`), checked before any audio is read.
fn check_seconds(name: &str, value: Option<f64>, min: f64, above: bool) -> Result<(), String> {
    match value {
        Some(v) if !v.is_finite() || v < min || (above && v <= min) => Err(format!(
            "{name} is {v}; it must be a number of seconds {} {min}",
            if above { "above" } else { "of at least" }
        )),
        _ => Ok(()),
    }
}

/// The session file's settling and measuring times, its own and each
/// reading's, and each reading's start and end.
fn check_times(m: &Manifest) -> Result<(), String> {
    check_seconds("settle_s", m.settle_s, 0.0, false)?;
    check_seconds("measure_s", m.measure_s, 0.0, true)?;
    for e in &m.recordings {
        let at = |name: &str| format!("{}: {name}", e.file);
        check_seconds(&at("settle_s"), e.settle_s, 0.0, false)?;
        check_seconds(&at("measure_s"), e.measure_s, 0.0, true)?;
        check_seconds(&at("start_s"), e.start_s, 0.0, false)?;
        check_seconds(&at("end_s"), e.end_s, 0.0, true)?;
    }
    Ok(())
}

pub fn position_of(e: &RecordingEntry) -> Result<Position, String> {
    match &e.position {
        Some(p) => Position::parse(p).ok_or_else(|| {
            format!(
                "{}: unknown position '{p}' (use {})",
                e.file,
                Position::accepted_names()
            )
        }),
        None => Position::from_file_name(&e.file).ok_or_else(|| {
            format!(
                "{}: no position in the file name; give one in {MANIFEST} (try `timegrapher session --init`)",
                e.file
            )
        }),
    }
}
