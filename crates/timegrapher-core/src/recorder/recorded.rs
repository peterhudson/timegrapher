//! The watch a recording was heard with, read back from its own
//! `session.json` ([`take::RECORD`]): what a take whose sound was never
//! saved has instead of a `session.toml` (#2376).

use super::*;
use crate::escapement::Escapement;
use crate::input_domain;
use crate::session::{self, RecordingEntry};
use serde::Deserialize;

/// The start of the text of a note [`Recorder::note`] keeps for a move
/// of the watch, followed by the position's code ("position DD").
pub const MOVED_TO: &str = "position ";

/// The watch settings [`SessionInfo`] wrote into `session.json` as the
/// recording went, each left out when the file's value can't stand.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedSetup {
    /// The watch's name; empty for a Quick Listen.
    pub watch: String,
    /// The position code it was heard in last, as written (DU, CL, 1H30…).
    pub position: Option<String>,
    /// The lift angle it was read with, when it is in
    /// [`input_domain::LIFT_RANGE_DEG`].
    pub lift_deg: Option<f64>,
    /// The beat rate set by hand; `None` when it was guessed (Auto) or is
    /// outside [`input_domain::BPH_RANGE`].
    pub bph: Option<u32>,
    /// Recorded on Auto, and read so: its `bph` written null (a missing
    /// `bph` never says Auto), and no watch it was moved into set a beat
    /// rate since ([`crate::set_rate::WATCH_RATE_KEY`]).
    pub on_auto: bool,
    /// The calibre it was heard with; `None` for none, or a file older
    /// than #2396, which wrote none.
    pub calibre: Option<String>,
    /// The take's own escapement, as [`SessionInfo::escapement`] wrote it;
    /// `None` for none, or a value Timegrapher doesn't read for.
    pub escapement: Option<Escapement>,
    /// The position it started in, as written; `None` for a file older
    /// than #2397, which wrote none, and empty where nobody knew it
    /// (#3449).
    pub first_position: Option<String>,
    /// Each move of the watch noted as it recorded ([`MOVED_TO`]), oldest
    /// first: the second of sound it was moved at and the position's code
    /// as written, empty where nobody knew it from there on (#3658); any
    /// other code that names no position left out.
    pub moves: Vec<(f64, String)>,
}

/// A move of the watch as a take records: the session's own second it was
/// made at (pauses counted), the second of sound it was made at (pauses
/// left out), and the position it was moved to.
pub type Moved<P> = (f64, f64, P);

/// A saved take's stretch, in its sound's seconds: the start of what is
/// read, its end, and the position; neither time while there is one.
pub type SavedRange<P> = (Option<f64>, Option<f64>, P);

/// The stretches a take saves (#2397), started in `first` and moved by
/// `moves`, oldest first, the watch settling `settle_s` after each, in a
/// sound `length_s` long: the one rule for the app's live take and for
/// sound never saved, read back from its `session.json`. A move at or
/// before the second of sound of the one before replaces it, and a move to
/// where the watch already is, is none. The first stretch reads from the
/// start, as no move settles it, unless it is the watch being handled
/// ([`take::handled`]): then it starts where it ends. Each later one
/// starts at `settled(at_s, until_s)`, the second of sound its settling
/// ended (`until_s` the next move's session second, infinite for none),
/// and no later than its end, so one moved on before it settled reads
/// nothing.
pub fn saved_ranges<P: Clone + PartialEq>(
    first: P,
    moves: impl IntoIterator<Item = Moved<P>>,
    settle_s: f64,
    length_s: f64,
    mut settled: impl FnMut(f64, f64) -> f64,
) -> Vec<SavedRange<P>> {
    let mut kept: Vec<Moved<P>> = vec![(0.0, 0.0, first)];
    for (at, audio, p) in moves {
        if kept.last().is_some_and(|s| s.1 >= audio) {
            kept.pop();
        }
        if kept.last().is_none_or(|s| s.2 != p) {
            kept.push((at, audio, p));
        }
    }
    let one = kept.len() == 1;
    (0..kept.len())
        .map(|i| {
            let (at, audio, p) = &kept[i];
            let next = kept.get(i + 1);
            let end = next.map(|s| s.1);
            let start = match (i, next) {
                (0, Some(n)) if take::handled(true, n.0 - at, settle_s) => n.1,
                (0, _) => *audio,
                _ => settled(*at, next.map_or(f64::INFINITY, |s| s.0)),
            }
            .min(end.unwrap_or(length_s));
            ((!one).then_some(start), end, p.clone())
        })
        .collect()
}

/// A position's code as written, the same as another that names the same
/// position.
#[derive(Clone)]
struct Code<'a>(&'a str);

impl PartialEq for Code<'_> {
    fn eq(&self, other: &Self) -> bool {
        session::Position::parse(self.0) == session::Position::parse(other.0)
    }
}

impl RecordedSetup {
    /// Its moves counted from the first sound still there, the `gone_s`
    /// before it gone with its take (#4167): the last of those is where
    /// that sound starts. Where `gone_s` isn't known, a take that moved is
    /// one whose positions nobody knows.
    fn moved_back(&mut self, gone_s: Option<f64>) {
        let Some(gone_s) = gone_s else {
            if !self.moves.is_empty() {
                (self.position, self.first_position) = (None, Some(String::new()));
                self.moves.clear();
            }
            return;
        };
        let before = self.moves.iter().filter(|m| m.0 <= gone_s).count();
        if gone_s > 0.0 {
            if let Some((_, code)) = self.moves.drain(..before).next_back() {
                self.first_position = Some(code);
            }
            self.moves.iter_mut().for_each(|m| m.0 -= gone_s);
        }
    }

    /// Whether nobody ever knew the position it was heard in: written
    /// empty, and the watch never moved (#3449).
    pub fn unplaced(&self) -> bool {
        self.moves.is_empty() && self.first_position.as_deref() == Some("")
    }

    /// Where nobody knew its position, in a sound `length_s` long: from
    /// the start of one begun in none, and from each move to none, until
    /// the next move (#3658).
    pub fn not_known(&self, length_s: f64) -> Vec<(f64, f64)> {
        let first = self.first_position.as_deref().unwrap_or("?");
        let moves = self.moves.iter().map(|(at, code)| (*at, code.as_str()));
        let all: Vec<_> = std::iter::once((0.0, first)).chain(moves).collect();
        let until = |i: usize| all.get(i + 1).map_or(length_s, |m| m.0);
        (all.iter().enumerate())
            .filter(|(_, (_, code))| code.is_empty())
            .map(|(i, &(from, _))| (from, until(i)))
            .filter(|(from, to)| to > from)
            .collect()
    }

    /// The take's positions as the entries the app's saved session file
    /// would have listed (#2397): [`saved_ranges`], started in `first`,
    /// settling `settle_s` after each noted move, in a sound `length_s`
    /// long (infinite where not known), one entry per stretch (file `"."`)
    /// with `settle_s = 0` so that nothing is skipped twice. Empty while
    /// the watch stayed in one position. With `first` empty, the position
    /// it started in wasn't known, and only those after are given (#3449).
    pub fn stretches(&self, first: &str, settle_s: f64, length_s: f64) -> Vec<RecordingEntry> {
        if !first.is_empty() && session::Position::parse(first).is_none() {
            return Vec::new();
        }
        // No pause is noted, so a move's session second is its sound's.
        let moves = self.moves.iter().map(|(s, c)| (*s, *s, Code(c)));
        let ranges = saved_ranges(Code(first), moves, settle_s, length_s, |at, _| {
            at + settle_s
        });
        if ranges.len() < 2 {
            return Vec::new();
        }
        ranges
            .into_iter()
            .filter(|(_, _, code)| !code.0.is_empty())
            .map(|(start_s, end_s, code)| RecordingEntry {
                file: ".".into(),
                position: Some(code.0.to_string()),
                start_s,
                end_s,
                settle_s: Some(0.0),
                ..Default::default()
            })
            .collect()
    }
}

impl Recorder {
    /// What the `session.json` of a copy saved now says the take was
    /// recorded with ([`Recorder::copy_info`]), as [`recorded_setup`] reads
    /// it.
    pub fn copy_setup(&self) -> RecordedSetup {
        let (i, marked) = self.copy_info();
        RecordedSetup {
            watch: i.watch,
            position: Some(i.position).filter(|p| !p.trim().is_empty()),
            lift_deg: input_domain::lift_deg(i.lift_deg).ok(),
            bph: i.bph,
            on_auto: i.bph.is_none() && marked != Some(true),
            calibre: Some(i.calibre).filter(|c| !c.trim().is_empty()),
            escapement: i.escapement,
            first_position: Some(self.first_position.clone()),
            moves: Vec::new(),
        }
    }
}

/// A note as [`Recorder::note`] wrote it, read loosely.
#[derive(Deserialize)]
struct WrittenNote {
    audio_s: f64,
    text: String,
}

#[derive(Deserialize)]
struct Written {
    #[serde(default)]
    watch: String,
    position: Option<String>,
    lift_deg: Option<f64>,
    /// `None` when there is no `bph` key, `Some(None)` when it is null.
    #[serde(default, deserialize_with = "written")]
    bph: Option<Option<u64>>,
    /// [`crate::set_rate::WATCH_RATE_KEY`]; only `true` marks it.
    #[serde(default)]
    bph_from_watch: serde_json::Value,
    #[serde(default)]
    bph_heard_longest: serde_json::Value,
    /// Kept loose, so a value that can't stand is left out on its own
    /// rather than refusing the rest of the file.
    #[serde(default)]
    calibre: serde_json::Value,
    #[serde(default)]
    escapement: serde_json::Value,
    first_position: Option<String>,
    /// [`SETTLE_KEY`].
    #[serde(default)]
    settle_s: serde_json::Value,
    /// Kept loose, as `calibre` is: a note that can't stand is left out.
    #[serde(default)]
    notes: Vec<serde_json::Value>,
}

/// A key that is there, null or not.
fn written<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<u64>>, D::Error> {
    Option::<u64>::deserialize(d).map(Some)
}

/// What the `session.json` in `dir` says of the watch, or `None` when
/// there is none, it can't be read, or it holds no lift angle (so is not
/// one the recorder wrote). The one reader of the recorder's info in a
/// take's `session.json`.
pub fn recorded_setup(dir: &Path) -> Option<RecordedSetup> {
    let text = read_settled(&dir.join(take::RECORD)).ok()?;
    let w: Written = serde_json::from_str(&text).ok()?;
    let lift = w.lift_deg?;
    let marked = w.bph_from_watch == serde_json::Value::Bool(true);
    let mut r = RecordedSetup {
        watch: w.watch,
        position: w.position.filter(|p| !p.trim().is_empty()),
        lift_deg: input_domain::lift_deg(lift).ok(),
        bph: w.bph.flatten().and_then(|b| input_domain::bph(b).ok()),
        on_auto: w.bph == Some(None) && !marked,
        calibre: w
            .calibre
            .as_str()
            .filter(|c| !c.trim().is_empty())
            .map(String::from),
        escapement: serde_json::from_value(w.escapement).ok().flatten(),
        first_position: w.first_position.map(|p| p.trim().to_string()),
        moves: w
            .notes
            .into_iter()
            .filter_map(|n| serde_json::from_value::<WrittenNote>(n).ok())
            .filter(|n| n.audio_s.is_finite())
            .filter_map(|n| Some((n.audio_s, n.text.strip_prefix(MOVED_TO)?.to_string())))
            .filter(|(_, code)| code.is_empty() || session::Position::parse(code).is_some())
            .collect(),
    };
    r.moved_back(on_disk::gone_before_s(dir));
    Some(r)
}

/// The beat rate heard the longest, as [`Recorder::heard_longest`] kept it
/// in the `session.json` in `dir`; `None` for none, or one outside
/// [`input_domain::BPH_RANGE`].
pub(crate) fn heard_longest(dir: &Path) -> Option<u32> {
    let text = read_settled(&dir.join(take::RECORD)).ok()?;
    let w: Written = serde_json::from_str(&text).ok()?;
    input_domain::bph(w.bph_heard_longest.as_u64()?).ok()
}

/// Whether Auto was picked for the take in `dir` once it was saved,
/// whatever it was recorded at: its `session.json` says so with
/// [`crate::set_rate::WATCH_RATE_KEY`] `false` (#4225).
pub fn auto_picked(dir: &Path) -> bool {
    auto_marked(dir, false)
}

/// Whether the take in `dir`, recorded on Auto, is read at a beat rate
/// set since: [`crate::set_rate::mark_watch_rate`]'s mark is on it.
pub(crate) fn rate_marked(dir: &Path) -> bool {
    auto_marked(dir, true)
}

/// Whether the `session.json` in `dir` has a null `bph`, and `mark` for
/// [`crate::set_rate::WATCH_RATE_KEY`].
fn auto_marked(dir: &Path, mark: bool) -> bool {
    let text = read_settled(&dir.join(take::RECORD)).ok();
    text.and_then(|t| serde_json::from_str::<Written>(&t).ok())
        .is_some_and(|w| w.bph == Some(None) && w.bph_from_watch == serde_json::Value::Bool(mark))
}

/// The key [`Recorder::set_settle_s`] is kept under.
const SETTLE_KEY: &str = "settle_s";

/// The Settle the take in `dir` was taken with, seconds, as its
/// `session.json` keeps it ([`Recorder::set_settle_s`]); `None` where it
/// says none that can stand, as in a take kept before #3889.
pub fn settle_kept(dir: &Path) -> Option<f64> {
    let text = read_settled(&dir.join(take::RECORD)).ok()?;
    let w: Written = serde_json::from_str(&text).ok()?;
    w.settle_s.as_f64().filter(|s| s.is_finite() && *s >= 0.0)
}

/// The take in `dir` given another Settle once saved, `s` seconds. A take
/// with no `session.json` is left without one.
pub fn keep_settle(dir: &Path, s: f64) -> Result<(), String> {
    put_key(dir, SETTLE_KEY, s.into()).map(|_| ())
}

/// Put `key` as `value` in the `session.json` in `dir`: as the first key,
/// the rest of the file as it was, or in place of the value it had, every
/// other value kept and the keys then in alphabetical order. A take
/// with no `session.json`, or one that says so already, is left as it is;
/// one that isn't a JSON object is refused. Whether it was written now.
pub(crate) fn put_key(dir: &Path, key: &str, value: serde_json::Value) -> Result<bool, String> {
    use serde_json::Value;
    let file = dir.join(take::RECORD);
    let text = match read_settled(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let bad = || {
        format!(
            "{} is not a session file this build can read",
            file.display()
        )
    };
    let v: Value = serde_json::from_str(&text).map_err(|_| bad())?;
    let o = v.as_object().ok_or_else(bad)?;
    if o.get(key) == Some(&value) {
        return Ok(false);
    }
    let line = format!("\"{key}\": {value}");
    let open = text.find('{').ok_or_else(bad)?;
    let (head, rest) = text.split_at(open + 1);
    let put = if o.contains_key(key) {
        let mut o = o.clone();
        o.insert(key.into(), value);
        serde_json::to_string_pretty(&o).map_err(|e| e.to_string())?
    } else if o.is_empty() {
        format!("{{{line}}}\n")
    } else {
        format!("{head}\n  {line},{rest}")
    };
    crate::library::write_atomic(&file, put.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tg-recorded-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// The Settle is kept, given another in place, and left out on its own
    /// where it can't stand; a take that never had one gains it (#3889).
    #[test]
    fn a_take_keeps_its_settle() {
        let d = dir("settle");
        let file = d.join(take::RECORD);
        assert!(keep_settle(&d, 5.0).is_ok() && !file.exists(), "no file");
        fs::write(&file, "{\n  \"lift_deg\": 52.0\n}").unwrap();
        assert_eq!(settle_kept(&d), None);
        for s in [20.0, 7.5] {
            keep_settle(&d, s).unwrap();
            assert_eq!(settle_kept(&d), Some(s));
            assert_eq!(recorded_setup(&d).unwrap().lift_deg, Some(52.0));
        }
        for bad in ["-1", "null", "\"20 s\""] {
            let text = format!("{{\"lift_deg\": 52.0, \"settle_s\": {bad}}}");
            fs::write(&file, text).unwrap();
            assert_eq!(settle_kept(&d), None, "{bad}");
            assert!(recorded_setup(&d).is_some(), "{bad}");
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// What a recorder writes reads back as it was written.
    #[test]
    fn a_recorders_session_file_reads_back_its_watch() {
        let parent = dir("round-trip");
        let info = SessionInfo {
            watch: String::new(),
            position: "CL".into(),
            lift_deg: 55.0,
            bph: Some(28800),
            device: "test".into(),
            sample_rate: 8000,
            bits: 16,
            software: "test".into(),
            calibre: "Omega 8500".into(),
            escapement: Some(Escapement::SwissLever),
        };
        let r = Recorder::start(&parent, info).unwrap();
        let got = recorded_setup(r.dir()).unwrap();
        assert_eq!(
            got,
            RecordedSetup {
                watch: String::new(),
                position: Some("CL".into()),
                lift_deg: Some(55.0),
                bph: Some(28800),
                on_auto: false,
                calibre: Some("Omega 8500".into()),
                escapement: Some(Escapement::SwissLever),
                first_position: Some("CL".into()),
                moves: Vec::new(),
            }
        );
        drop(r);
        let _ = fs::remove_dir_all(&parent);
    }

    /// Only a `bph` written null says Auto, and a watch's mark
    /// ([`crate::set_rate::WATCH_RATE_KEY`] `true`) undoes it (#2465).
    #[test]
    fn only_a_bph_written_null_and_unmarked_is_on_auto() {
        let d = dir("on-auto");
        let on_auto = |s: &str| {
            fs::write(d.join(take::RECORD), s).unwrap();
            recorded_setup(&d).map(|r| r.on_auto)
        };
        assert_eq!(on_auto(r#"{"lift_deg":52.0,"bph":null}"#), Some(true));
        assert_eq!(on_auto(r#"{"lift_deg":52.0}"#), Some(false));
        assert_eq!(on_auto(r#"{"lift_deg":52.0,"bph":18000}"#), Some(false));
        assert_eq!(on_auto(r#"{"lift_deg":52.0,"bph":5}"#), Some(false));
        // The serde field is named for the key mark_watch_rate writes.
        let key = crate::set_rate::WATCH_RATE_KEY;
        let marked = format!(r#"{{"{key}":true,"lift_deg":52.0,"bph":null}}"#);
        assert_eq!(on_auto(&marked), Some(false));
        for not_marked in ["false", "null", "1", "\"true\""] {
            let s = format!(r#"{{"{key}":{not_marked},"lift_deg":52.0,"bph":null}}"#);
            assert_eq!(on_auto(&s), Some(true), "{s}");
        }
        assert_eq!(on_auto(r#"{"bph":null}"#), None);
        let _ = fs::remove_dir_all(&d);
    }

    /// A guessed beat rate is written `null` and reads as Auto; a value
    /// that can't stand is left out, not used.
    #[test]
    fn a_value_that_cant_stand_is_left_out() {
        let d = dir("bad");
        let write = |s: &str| fs::write(d.join(take::RECORD), s).unwrap();
        write(r#"{"position":"DU","lift_deg":55.0,"bph":null}"#);
        assert_eq!(recorded_setup(&d).unwrap().bph, None);
        write(r#"{"position":"","lift_deg":300.0,"bph":5}"#);
        let got = recorded_setup(&d).unwrap();
        assert_eq!((got.position, got.lift_deg, got.bph), (None, None, None));
        // Not the recorder's: no lift angle, or not JSON.
        write(r#"{"started_utc":"2026-11-26T10:00:00Z"}"#);
        assert_eq!(recorded_setup(&d), None);
        write("not json");
        assert_eq!(recorded_setup(&d), None);
        fs::remove_file(d.join(take::RECORD)).unwrap();
        assert_eq!(recorded_setup(&d), None);
        let _ = fs::remove_dir_all(&d);
    }

    /// A calibre or escapement that can't stand is left out on its own,
    /// the rest read as written; a file older than #2396 has neither
    /// (#2396).
    #[test]
    fn a_calibre_or_escapement_that_cant_stand_is_left_out_alone() {
        let d = dir("calibre");
        let read = |s: &str| {
            fs::write(d.join(take::RECORD), s).unwrap();
            let r = recorded_setup(&d).unwrap();
            (r.calibre, r.escapement, r.position)
        };
        let both =
            r#"{"position":"DU","lift_deg":52.0,"calibre":"Omega 3861","escapement":"co-axial"}"#;
        let co_axial = Some(Escapement::CoAxial);
        assert_eq!(
            read(both),
            (Some("Omega 3861".into()), co_axial, Some("DU".into()))
        );
        let older = r#"{"position":"DU","lift_deg":52.0}"#;
        assert_eq!(read(older), (None, None, Some("DU".into())));
        for bad in [
            r#""calibre":5,"escapement":"detent""#,
            r#""calibre":"  ","escapement":1"#,
        ] {
            let s = format!(r#"{{"position":"DU","lift_deg":52.0,{bad}}}"#);
            assert_eq!(read(&s), (None, None, Some("DU".into())), "{s}");
        }
        let _ = fs::remove_dir_all(&d);
    }

    fn second(r: &mut Recorder) {
        let block = crate::capture::Block {
            samples: vec![0.0; 8000],
            at: std::time::SystemTime::now(),
        };
        r.write(&block).unwrap();
    }

    /// Each move noted as it recorded reads back at its second, and the
    /// position it started in with it; other notes, and a move to a code
    /// that names no position, are left out (#2397).
    #[test]
    fn a_recorders_moves_read_back_with_where_it_started() {
        let parent = dir("moves");
        let info = SessionInfo {
            watch: String::new(),
            position: "DU".into(),
            lift_deg: 52.0,
            bph: None,
            device: "test".into(),
            sample_rate: 8000,
            bits: 16,
            software: "test".into(),
            calibre: String::new(),
            escapement: None,
        };
        let mut r = Recorder::start(&parent, info.clone()).unwrap();
        for _ in 0..30 {
            second(&mut r);
        }
        r.note(&format!("{MOVED_TO}DD")).unwrap();
        r.set_info(SessionInfo {
            position: "DD".into(),
            ..info
        })
        .unwrap();
        for _ in 0..30 {
            second(&mut r);
        }
        r.note("turned to CU").unwrap();
        r.note(&format!("{MOVED_TO}XX")).unwrap();
        r.note(&format!("{MOVED_TO}1H30")).unwrap();
        let got = recorded_setup(r.dir()).unwrap();
        assert_eq!(got.position.as_deref(), Some("DD"));
        assert_eq!(got.first_position.as_deref(), Some("DU"));
        assert_eq!(
            got.moves,
            [(30.0, "DD".to_string()), (60.0, "1H30".to_string())]
        );
        drop(r);
        let _ = fs::remove_dir_all(&parent);
        // A file older than #2397 names no first position; a note that
        // can't stand is left out on its own.
        let d = dir("old-notes");
        let notes = r#"[{"audio_s":"x","text":"position DD"},{"audio_s":5.0,"text":7},
            {"audio_s":9.0,"text":"position CU"}]"#;
        let s = format!(r#"{{"position":"CU","lift_deg":52.0,"notes":{notes}}}"#);
        fs::write(d.join(take::RECORD), s).unwrap();
        let got = recorded_setup(&d).unwrap();
        assert_eq!(got.first_position, None);
        assert_eq!(got.moves, [(9.0, "CU".to_string())]);
        // Written empty, nobody knew it: only the move after is read.
        let notes = r#"[{"audio_s":9.0,"text":"position CU"}]"#;
        let s = format!(r#"{{"first_position":"","lift_deg":52.0,"notes":{notes}}}"#);
        fs::write(d.join(take::RECORD), s).unwrap();
        let got = recorded_setup(&d).unwrap();
        assert_eq!(got.first_position.as_deref(), Some(""));
        let read = got.stretches("", 20.0, 200.0);
        let named: Vec<_> = (read.iter())
            .map(|e| (e.position.as_deref(), e.start_s))
            .collect();
        assert_eq!(named, [(Some("CU"), Some(29.0))]);
        assert!(!got.unplaced(), "moved somewhere known");
        let of = |first: Option<&str>| RecordedSetup {
            first_position: first.map(String::from),
            moves: Vec::new(),
            ..got.clone()
        };
        assert!(of(Some("")).unplaced());
        assert!(!of(Some("DU")).unplaced());
        assert!(!of(None).unplaced(), "an older file, which never says");
        // Not known from the 60th second on: read in DU to there, and in
        // the next position once it has settled.
        let lost = |moves: &[(f64, &str)]| {
            let r = RecordedSetup {
                first_position: Some("DU".into()),
                moves: moves.iter().map(|&(s, c)| (s, c.to_string())).collect(),
                ..got.clone()
            };
            let read = r.stretches("DU", 20.0, 200.0).into_iter();
            let read = read.map(|e| (e.position.unwrap(), e.start_s, e.end_s));
            (read.collect::<Vec<_>>(), r.not_known(200.0))
        };
        let du = ("DU".to_string(), Some(0.0), Some(60.0));
        let to_end = (vec![du.clone()], vec![(60.0, 200.0)]);
        assert_eq!(lost(&[(60.0, "")]), to_end);
        let back = ("DU".to_string(), Some(120.0), None);
        let known = (vec![du, back], vec![(60.0, 100.0)]);
        assert_eq!(lost(&[(60.0, ""), (100.0, "DU")]), known);
        // Not known from the start until the first move.
        let begun = RecordedSetup {
            first_position: Some(String::new()),
            moves: vec![(63.0, "DD".into())],
            ..got.clone()
        };
        assert_eq!(begun.not_known(200.0), [(0.0, 63.0)]);
        let _ = fs::remove_dir_all(&d);
    }

    /// A move before any sound is the position the take begins in, with
    /// no move noted; once sound is written a move is noted at its second
    /// and the first position stays (#3122).
    #[test]
    fn a_move_before_any_sound_is_where_the_take_begins() {
        let parent = dir("begins");
        let info = SessionInfo {
            watch: String::new(),
            position: "CU".into(),
            lift_deg: 52.0,
            bph: None,
            device: "test".into(),
            sample_rate: 8000,
            bits: 16,
            software: "test".into(),
            calibre: String::new(),
            escapement: None,
        };
        let mut r = Recorder::start(&parent, info).unwrap();
        r.moved_to("DU").unwrap();
        assert_eq!(r.first_position(), "DU");
        assert!(r.notes().is_empty());
        let got = recorded_setup(r.dir()).unwrap();
        assert_eq!(got.first_position.as_deref(), Some("DU"));
        assert!(got.moves.is_empty());
        for _ in 0..5 {
            second(&mut r);
        }
        r.moved_to("DD").unwrap();
        assert_eq!(r.first_position(), "DU");
        let got = recorded_setup(r.dir()).unwrap();
        assert_eq!(got.first_position.as_deref(), Some("DU"));
        assert_eq!(got.moves, [(5.0, "DD".to_string())]);
        // A stand that never got to one takes it out again, and only it
        // (#3515).
        for _ in 0..3 {
            second(&mut r);
        }
        r.note("paused").unwrap();
        r.moved_to("CL").unwrap();
        r.never_moved(8.0, "DD").unwrap();
        assert_eq!(r.first_position(), "DU");
        let got = recorded_setup(r.dir()).unwrap();
        assert_eq!(got.moves, [(5.0, "DD".to_string())]);
        assert_eq!(r.notes().len(), 2, "the pause noted stays");
        r.not_known_from(7.5).unwrap();
        let got = recorded_setup(r.dir()).unwrap();
        assert_eq!(got.moves, [(5.0, "DD".to_string()), (7.5, String::new())]);
        r.never_moved(0.0, "CU").unwrap();
        let got = recorded_setup(r.dir()).unwrap();
        assert_eq!(got.first_position.as_deref(), Some("CU"), "from the start");
        r.not_known_from(0.0).unwrap();
        assert!(recorded_setup(r.dir()).unwrap().unplaced(), "never in one");
        assert!(got.moves.is_empty());
        drop(r);
        let _ = fs::remove_dir_all(&parent);
    }

    fn moved(moves: &[(f64, &str)]) -> RecordedSetup {
        RecordedSetup {
            watch: String::new(),
            position: None,
            lift_deg: None,
            bph: None,
            on_auto: false,
            calibre: None,
            escapement: None,
            first_position: None,
            moves: moves.iter().map(|&(s, c)| (s, c.to_string())).collect(),
        }
    }

    /// What `stretches` lists: (position, start, end), every entry file
    /// "." with `settle_s = 0`, as the app saves a take.
    fn listed(r: &RecordedSetup, first: &str, length_s: f64) -> Vec<(String, f64, Option<f64>)> {
        r.stretches(first, 20.0, length_s)
            .into_iter()
            .map(|e| {
                assert_eq!((e.file.as_str(), e.settle_s), (".", Some(0.0)));
                (e.position.unwrap(), e.start_s.unwrap(), e.end_s)
            })
            .collect()
    }

    /// The stretches of a take moved as it recorded are the entries the
    /// app's saved session file lists: the first from the start, each
    /// later one once it settled, to the next move; a move back at the
    /// same second undoes one, and a move to where it is is none (#2397).
    #[test]
    fn a_moved_takes_stretches_are_its_saved_entries() {
        let s = |p: &str| p.to_string();
        let r = moved(&[(30.0, "DD"), (60.0, "CU"), (60.0, "DD"), (90.0, "CL")]);
        assert_eq!(
            listed(&r, "DU", 200.0),
            [
                (s("DU"), 0.0, Some(30.0)),
                (s("DD"), 50.0, Some(90.0)),
                (s("CL"), 110.0, None)
            ]
        );
        let r = moved(&[(30.0, "DD"), (60.0, "DD"), (90.0, "CU")]);
        assert_eq!(
            listed(&r, "DU", 200.0),
            [
                (s("DU"), 0.0, Some(30.0)),
                (s("DD"), 50.0, Some(90.0)),
                (s("CU"), 110.0, None)
            ]
        );
        // Moved on before it settled: it reads nothing. The last settling
        // past the sound's end reads nothing too.
        let r = moved(&[(30.0, "DD"), (45.0, "CU")]);
        assert_eq!(
            listed(&r, "DU", 50.0),
            [
                (s("DU"), 0.0, Some(30.0)),
                (s("DD"), 45.0, Some(45.0)),
                (s("CU"), 50.0, None)
            ]
        );
        // An opening stretch no longer than the settle is the watch being
        // handled (take::handled): it reads nothing.
        for (at, opening) in [(20.0, 20.0), (21.0, 0.0)] {
            let r = moved(&[(at, "DD")]);
            assert_eq!(listed(&r, "DU", 200.0)[0], (s("DU"), opening, Some(at)));
        }
        // Never moved, or moved only to where it was: one stretch, the
        // take read whole as before.
        assert!(moved(&[]).stretches("DU", 20.0, 200.0).is_empty());
        assert!(moved(&[(30.0, "DU")])
            .stretches("DU", 20.0, 200.0)
            .is_empty());
        assert!(moved(&[(30.0, "DD")])
            .stretches("XX", 20.0, 200.0)
            .is_empty());
    }

    /// Read as a saved take's entries are, the stretches give the changes
    /// of position and the settling after each (#2397).
    #[test]
    fn a_moved_takes_stretches_read_as_a_saved_takes() {
        use crate::session::{Manifest, Position};
        let r = moved(&[(30.0, "DD"), (90.0, "CU")]);
        let entries = r.stretches("DU", 20.0, 200.0);
        let listed = take::listed_positions(&Manifest::default(), &entries, 200.0);
        let (changes, settles) = take::positions_of(listed.into_iter());
        let du = Position::parse("DU").unwrap();
        let dd = Position::parse("DD").unwrap();
        let cu = Position::parse("CU").unwrap();
        assert_eq!(changes, [(0.0, du), (30.0, dd), (90.0, cu)]);
        assert_eq!(settles, [(30.0, 50.0), (90.0, 110.0)]);
    }
}
