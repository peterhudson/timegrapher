//! Where a set beat rate came from (#2224): one rule for every document
//! that gives `bph_set`.

use crate::analysis::AnalysisConfig;
use crate::take::{Calibre, SettingFrom};

/// Where a set beat rate came from (`bph_set_from`, Max on #2224): given
/// for this reading as one of [`crate::beats::STANDARD_BPH`] or typed as
/// any other, the calibre's table row, or the take's session file (or
/// the analysis kept in place of its sound, [`read_as_recorded`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BphFrom {
    Standard,
    Typed,
    Calibre,
    Session,
}

impl BphFrom {
    /// Where the set rate came from, by [`SettingFrom::of`]: `given` for
    /// this reading, else what a session file `kept`, else a calibre's
    /// `table` rate. `None` when none sets it, so the rate is heard (Auto).
    pub fn of(given: Option<u32>, kept: Option<u32>, table: Option<u32>) -> Option<Self> {
        match SettingFrom::of(given, kept, table) {
            SettingFrom::Given => Some(match given {
                Some(b) if crate::beats::STANDARD_BPH.contains(&b) => Self::Standard,
                _ => Self::Typed,
            }),
            SettingFrom::Take => Some(Self::Session),
            SettingFrom::Calibre => Some(Self::Calibre),
            SettingFrom::Default => None,
        }
    }
}

/// Whether `bph` lies in [`crate::input_domain::BPH_RANGE`].
pub fn in_range(bph: u32) -> bool {
    crate::input_domain::bph(u64::from(bph)).is_ok()
}

/// The beat rate `calibre` gives a reading: its row's, when in range. One
/// outside it (the table's IWC 9520 at 8,000 bph, or a custom calibre) is
/// set aside, so the reading hears the rate (Norm on #2321).
pub fn calibre_rate(calibre: &Calibre) -> Option<u32> {
    calibre.bph.filter(|b| in_range(*b))
}

/// Why `calibre`'s beat rate is not read at, when it is set aside.
pub fn set_aside_why(calibre: Option<&Calibre>) -> Option<String> {
    let c = calibre?;
    let b = c.bph.filter(|b| !in_range(*b))?;
    Some(crate::input_domain::bph_set_aside_text(
        &format!("the {}'s", c.name),
        b,
    ))
}

/// How a take is read, said after a rate set aside: on Auto with no
/// `bph`, else at the rate and where it came from (`from`).
pub fn read_at_text(bph: Option<u32>, from: Option<BphFrom>) -> String {
    match (bph, from) {
        (None, _) => "so this take is read on Auto".into(),
        (Some(b), Some(BphFrom::Calibre)) => {
            format!("so this take is read at the calibre's {b} bph")
        }
        (Some(b), Some(BphFrom::Session)) => {
            format!("so this take is read at the session file's {b} bph")
        }
        (Some(b), _) => format!("so this take is read at {b} bph"),
    }
}

/// How a reading on Auto came by its beat rate (#2432): the standard
/// rate its lock is on, found, or, where the lock was judged off every
/// standard rate ([`crate::measure::Caveat::OffStandardRate`]), the beat
/// rate heard ([`crate::timing::OffStandard::bph_measured`]). The one rule
/// for the session header ([`header_text`]) and the app's Calibre card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AutoRate {
    /// The standard rate the lock is on, bph.
    Found(u32),
    /// The beat rate heard off every standard rate, bph.
    Heard(f64),
}

impl AutoRate {
    /// A reading on Auto's beat rate, from its `caveats`, whether it
    /// heard a watch (`watch_heard`) and its lock's `bph`: heard where a
    /// caveat says the lock is off every standard rate, else found where a
    /// watch is heard; none with no watch heard.
    pub fn of(
        caveats: &[crate::measure::Caveat],
        watch_heard: bool,
        bph: Option<u32>,
    ) -> Option<Self> {
        if let Some(o) = crate::measure::off_standard(caveats) {
            return Some(Self::Heard(o.bph_measured));
        }
        bph.filter(|_| watch_heard).map(Self::Found)
    }

    /// The rate alone, "28800", or the rate heard to its place
    /// ([`crate::figure_text::base_digits::BEAT_RATE_HEARD`]), "17571".
    pub fn figure(&self) -> String {
        match *self {
            Self::Found(b) => b.to_string(),
            Self::Heard(h) => {
                crate::figure_text::fixed_text(h, crate::figure_text::base_digits::BEAT_RATE_HEARD)
            }
        }
    }

    /// How the rate was come by: "found" or "heard".
    pub fn word(&self) -> &'static str {
        match self {
            Self::Found(_) => "found",
            Self::Heard(_) => "heard",
        }
    }

    /// The rate with its unit and how it was come by: "28800 bph found",
    /// "17571 bph heard".
    pub fn text(&self) -> String {
        match *self {
            Self::Found(b) => format!("{b} bph found"),
            Self::Heard(h) => format!("{} heard", crate::figure_text::beat_rate_heard_text(h)),
        }
    }
}

/// The beat rate a session's header gives for reading `r` (#2432): the
/// rate set, "17280 bph"; on Auto, [`AutoRate`] after "Auto, ":
/// "Auto, 28800 bph found" or "Auto, 17571 bph heard"; "Auto" alone with
/// no watch heard, or a rate only guessed ([`crate::session::Reading::rate`],
/// #2566).
pub fn header_text(r: &crate::session::Reading) -> String {
    if let Some(b) = r.bph_set {
        return format!("{b} bph");
    }
    let m = &r.measurement;
    match AutoRate::of(&m.caveats, m.watch_heard, r.rate()) {
        Some(a) => format!("Auto, {}", a.text()),
        None => "Auto".into(),
    }
}

/// [`header_text`] of a reading on Auto whose lock was judged off every
/// standard rate, "Auto, 17571 bph heard" (#2554): a report whose Beat
/// Rate line would give the standard rate it was read against gives this.
/// `None` for a rate set, or found.
pub fn off_standard_text(r: &crate::session::Reading) -> Option<String> {
    let off = crate::measure::off_standard(&r.measurement.caveats).is_some();
    (r.bph_set.is_none() && off).then(|| header_text(r))
}

/// [`off_standard_text`] of a test's `readings`, for the Beat Rate line of
/// its text report and its CSV file (#3882): of the first with a watch in
/// it, since a first stop can be empty.
pub fn test_off_standard_text(readings: &[crate::session::Reading]) -> Option<String> {
    let first = readings.iter().find(|r| r.measurement.watch_heard)?;
    off_standard_text(first)
}

/// What a session file whose calibre's rate is set aside says
/// ([`set_aside_why`]): its takes are read on Auto, unless a rate is set.
pub fn session_set_aside_text(calibre: Option<&Calibre>, bph: Option<u32>) -> Option<String> {
    let why = set_aside_why(calibre).filter(|_| bph.is_none())?;
    Some(format!("{why}, so the session's takes are read on Auto"))
}

/// The top-level key in a take's `session.json` that says a watch the
/// take was moved into set its beat rate in `session.toml` (#1283), so
/// that rate stands although the take was recorded on Auto (Peter,
/// 26 Nov 2026, on #2357). Older builds ignore it.
pub const WATCH_RATE_KEY: &str = "bph_from_watch";

/// Whether the take in `dir` is read on Auto as it was recorded: the
/// recorder's `session.json` names no beat rate set by hand (its `bph`,
/// from [`crate::recorder::SessionInfo`], is null), and no watch it was
/// moved into set one since ([`WATCH_RATE_KEY`]). A take with no
/// `session.json`, one that can't be read, or one the recorder did not
/// write (no lift angle) is not, nor is one with no `bph` key: only a
/// `bph` written null says Auto. Read by
/// [`crate::recorder::recorded_setup`], the file's one reader.
pub fn recorded_on_auto(dir: &std::path::Path) -> bool {
    crate::recorder::recorded_setup(dir).is_some_and(|r| r.on_auto)
}

/// Mark the take in `dir` as one whose beat rate a watch set
/// ([`WATCH_RATE_KEY`]), as [`crate::recorder::put_key`] writes it.
/// Whether it was marked now.
pub fn mark_watch_rate(dir: &std::path::Path) -> Result<bool, String> {
    crate::recorder::put_key(dir, WATCH_RATE_KEY, true.into())
}

/// Take [`mark_watch_rate`]'s mark off the take in `dir`: the watch that
/// set its beat rate is no longer its own, so it is read on Auto again, as
/// recorded (#4268). Whether it was taken off now.
pub(crate) fn unmark_watch_rate(dir: &std::path::Path) -> Result<bool, String> {
    crate::recorder::put_key(dir, WATCH_RATE_KEY, serde_json::Value::Null)
}

/// The beat rate `bph` picked for the take in `dir` once it was opened,
/// none for Auto, as its `session.json` says it (#4225): a rate stands
/// although the take was recorded on Auto ([`mark_watch_rate`]), and Auto
/// although it was recorded at a rate. A take with no `session.json` is
/// left without one.
pub(crate) fn keep_picked_rate(dir: &std::path::Path, bph: Option<u32>) -> Result<(), String> {
    use crate::recorder::put_key;
    match bph {
        Some(_) if recorded_on_auto(dir) => mark_watch_rate(dir).map(|_| ()),
        None if !recorded_on_auto(dir) && crate::recorder::recorded_setup(dir).is_some() => {
            put_key(dir, WATCH_RATE_KEY, false.into())?;
            put_key(dir, "bph", serde_json::Value::Null).map(|_| ())
        }
        _ => Ok(()),
    }
}

/// The take in `dir` read as it was recorded (Peter, 26 Nov 2026, on
/// #2357): where `a`'s beat rate is the session file's or the calibre's,
/// not given for this reading, and the take was recorded on Auto
/// ([`recorded_on_auto`]), on Auto. Its session file's `bph` was then the
/// rate Auto guessed, never one set, and the calibre's rate was not the
/// one chosen. A take two watches were heard in is read, still on Auto, at
/// the rate of the one heard the longest, where the recorder kept it
/// ([`AnalysisConfig::bph_heard_longest`], Norm on #3450). A rate given for
/// the reading stands, but on a take kept without its sound: its beats
/// can't be found again, so any rate set is the one they were read at
/// (#4140). The one rule for
/// every reader of a take's entries ([`crate::take::open_entry`]) and
/// for what a reading says it was read at.
pub fn read_as_recorded(dir: &std::path::Path, a: &mut AnalysisConfig) {
    let kept = matches!(a.bph_from, Some(BphFrom::Session | BphFrom::Calibre));
    if (kept || a.bph.is_none()) && recorded_on_auto(dir) {
        (a.bph, a.bph_from) = (None, None);
        a.bph_heard_longest = crate::recorder::heard_longest(dir);
    } else if let Some(read) = a.bph.and_then(|_| rate_kept(dir)) {
        if a.bph != Some(read) {
            (a.bph, a.bph_from) = (Some(read), Some(BphFrom::Session));
        }
    }
}

/// The beat rate the beats of the take in `dir` were read at, where it is
/// kept without its sound and has any.
fn rate_kept(dir: &std::path::Path) -> Option<u32> {
    if !crate::analysis_take::is_analysis_only(dir) {
        return None;
    }
    let header = crate::analysis_take::read_header(dir).ok()?;
    (header.beats > 0).then_some(header.bph)
}

/// [`read_as_recorded`] for an entry's settings `s`.
pub fn as_recorded(
    dir: &std::path::Path,
    s: &crate::take::EntrySettings,
) -> crate::take::EntrySettings {
    let mut stream = s.stream.clone();
    read_as_recorded(dir, &mut stream.analysis);
    crate::take::EntrySettings { stream, ..*s }
}

/// Set `a`'s beat rate and where it came from: `given` for this reading,
/// else what the session file `kept`, else the calibre's
/// ([`calibre_rate`]); none means it is heard.
pub fn set(a: &mut AnalysisConfig, given: Option<u32>, kept: Option<u32>, cal: Option<&Calibre>) {
    let table = cal.and_then(calibre_rate);
    a.bph = given.or(kept).or(table);
    a.bph_from = BphFrom::of(given, kept, table);
}

/// The standard rates either side of a set rate `bph` (Norm on #2326):
/// the largest of [`crate::beats::STANDARD_BPH`] at or below it and the
/// smallest at or above it. A standard rate is its own neighbours.
pub fn neighbours(bph: u32) -> (Option<u32>, Option<u32>) {
    let standard = crate::beats::STANDARD_BPH;
    (
        standard.iter().rev().find(|&&b| b <= bph).copied(),
        standard.iter().find(|&&b| b >= bph).copied(),
    )
}

/// Whether a reading's set rate is judged against the watch
/// ([`disagrees_with`]): where a watch is heard (`watch_heard`), or where the
/// reason none is, `no_watch`, is that its beats skip places of the set
/// rate's ([`crate::measure::NoWatchReason::SkipsPlaces`]): a watch
/// beating at another rate, whose rate heard is named while its figures
/// are withheld (Hugh 120 on #2904, Norm's other option on #2656). A take
/// read alone names one for any reason, once its sound read at that rate
/// hears a watch ([`crate::take::heard_at_other_rate`], #3472).
pub fn judged(watch_heard: bool, no_watch: Option<crate::measure::NoWatchReason>) -> bool {
    watch_heard || no_watch == Some(crate::measure::NoWatchReason::SkipsPlaces)
}

/// The beat rate heard that a set rate disagrees with, bph, the one rule
/// for `bph_heard` and the caveat `set_rate_disagrees` on every surface
/// (Norm 73 and Norm 84 on #2326): none on Auto (`set` none), and none
/// unless the set rate is [`judged`]: `(watch_heard, awaiting)` is the
/// reading's verdict, as [`judged`] gives it, or none yet under 10 s of
/// sound ([`crate::measure::awaiting_verdict`]). The set rate disagrees
/// (a) where the rate `guessed` from the sound, read without the set
/// rate, is neither of its [`neighbours`], and then the guess is named,
/// since a fit at the set rate can echo it; or (b) where the rate read at
/// the set rate over the lock, `lock_rate` s/d, is out of
/// [`crate::timing::in_standard_reach`], and then the beat rate heard,
/// `measured_bph`, is named to a whole bph. The s/d read at the set rate
/// stays: only the caveat is added. A reader that keeps no guess, as a
/// take's beat log keeps none (#2338), passes `guessed` none: only test
/// (b) is judged then.
///
/// Test (b) is judged first, naming the rate measured, where the beats
/// are known to fall on every place of the set rate's (`every_place`,
/// [`crate::measure::skipped_places::holds_every_beat`]): the fit at the
/// set rate is the watch's own beats then. Where they skip places, or are
/// too few yet to tell, the fit may be an alias's and its rate means
/// nothing, so only the guess, under (a), names the rate (Norm 142 on
/// #2904, amending Norm 73 on #2326; #2918). Where a guess is kept, the
/// rate measured is named only where the guess is one of its own
/// [`neighbours`]: the guess, read without the set rate, is never an
/// alias of it, while a fit at the set rate over live's beats can be one
/// (Norm 142 on #2904 at 5cc5fdd: a 14,400 watch at a set 18,000 fits
/// 18,288, whose neighbours are 18,000 and 19,800). A watch at 17,571 set
/// to 18,000, guessed 17,280, is named 17,571 on every surface, never the
/// guess it would read +1,370 s/d at.
///
/// The guess is not named where the beats themselves rule it out: they
/// fall on every place of the set rate's, their rate over the lock is in
/// reach, and a watch at the guess could not fall so. One that beats a
/// whole number of times to each oscillation of the set rate could
/// ([`beats_whole_an_oscillation`]): 28,800 or 21,600 set to 14,400, and
/// 14,400 set to 28,800 once noise fills the side it leaves empty. Such a
/// guess stands (Norm 262 on #3464). The guess is made once a lock, live
/// from its first few seconds, which a stand's turn or a hand can fill: a
/// 28,800 watch read right was named 21,600 for the whole take (#3438).
///
/// A guess [`from_one_side`] is passed as none.
pub fn disagrees_with(
    set: Option<u32>,
    (watch_heard, awaiting): (bool, bool),
    every_place: bool,
    guessed: Option<u32>,
    lock_rate: Option<f64>,
    measured_bph: Option<f64>,
) -> Option<u32> {
    let set = set.filter(|_| watch_heard && !awaiting)?;
    let in_reach = lock_rate
        .filter(|r| r.is_finite())
        .map(crate::timing::in_standard_reach);
    let off = in_reach == Some(false);
    let beside = |m: u32| {
        guessed.is_none_or(|g| {
            let (low, high) = neighbours(m);
            Some(g) == low || Some(g) == high
        })
    };
    let measured = measured_bph
        .filter(|b| every_place && off && b.is_finite() && *b > 0.0)
        .map(|b| b.round_ties_even() as u32)
        .filter(|&m| beside(m));
    let (below, above) = neighbours(set);
    let held = every_place && in_reach == Some(true);
    measured.or_else(|| {
        guessed
            .filter(|&g| Some(g) != below && Some(g) != above)
            .filter(|&g| !held || beats_whole_an_oscillation(g, set))
    })
}

/// Whether a watch at `bph` beats a whole number of times, 1 or more, to
/// each oscillation (2 beats) of the rate `set`, to within
/// [`crate::timing::in_standard_reach`]: then every oscillation holds its
/// beats alike, and [`crate::measure::skipped_places::holds_every_beat`],
/// which judges each side by its oscillations, can't tell it from a watch
/// at `set`.
fn beats_whole_an_oscillation(bph: u32, set: u32) -> bool {
    whole_beats_an_oscillation(bph, set).is_some()
}

/// How many times, for [`beats_whole_an_oscillation`].
fn whole_beats_an_oscillation(bph: u32, set: u32) -> Option<f64> {
    let times = 2.0 * f64::from(bph) / f64::from(set);
    let whole = times.round();
    let near = |whole: f64| crate::timing::in_standard_reach((times / whole - 1.0) * 86_400.0);
    Some(whole).filter(|&w| w >= 1.0 && near(w))
}

/// Whether the rate `guessed` was made from one side of a watch at the rate
/// `set`, its other side not heard then: the guess is half the rate set, and
/// both sides are heard since ([`crate::measure::one_side::both_heard`]) in
/// `beats` from `from_s` on. It is then no rate the watch beats at, and is
/// dropped for the rest of the lock, a side silent again included. Only
/// where the beats are read at the rate set (`read_at`): a lock at half of
/// it hears both sides of a watch that beats so (Norm 263 on #4424).
pub(crate) fn from_one_side(
    guessed: Option<u32>,
    (set, read_at): (Option<u32>, u32),
    (beats, from_s): (&[crate::beats::Beat], f64),
    judged: &mut u32,
) -> bool {
    let half = |g| whole_beats_an_oscillation(g, read_at) == Some(1.0);
    set == Some(read_at)
        && guessed.is_some_and(half)
        && crate::measure::one_side::both_heard(beats, from_s, read_at, judged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Manifest;
    use crate::take::{stream_settings, Given};

    /// Where a set rate came from: given (a standard rate or a typed
    /// one), the session file, the calibre, or none on Auto (#2224).
    #[test]
    fn a_set_rate_says_where_it_came_from() {
        use BphFrom::{Session, Standard, Typed};
        assert_eq!(BphFrom::of(Some(28_800), None, None), Some(Standard));
        assert_eq!(BphFrom::of(Some(17_570), None, None), Some(Typed));
        assert_eq!(
            BphFrom::of(Some(17_570), Some(18_000), Some(21_600)),
            Some(Typed)
        );
        assert_eq!(
            BphFrom::of(Some(18_000), Some(18_000), None),
            Some(Standard)
        );
        assert_eq!(BphFrom::of(None, Some(17_570), Some(21_600)), Some(Session));
        assert_eq!(
            BphFrom::of(None, None, Some(21_600)),
            Some(BphFrom::Calibre)
        );
        assert_eq!(BphFrom::of(None, None, None), None);
        for b in crate::beats::STANDARD_BPH {
            assert_eq!(BphFrom::of(Some(b), None, None), Some(Standard), "{b}");
        }
        let m: Manifest = toml::from_str("bph = 17570").unwrap();
        let cal = |bph| Calibre {
            name: "X".into(),
            bph,
            lift_angle_deg: None,
            lift_set_aside_deg: None,
            escape_teeth: None,
            escapement: None,
            wheels: Vec::new(),
            meshes: Vec::new(),
        };
        let set = |m: &Manifest, c: Option<&Calibre>, bph| {
            let a = stream_settings(
                m,
                c,
                Given {
                    bph,
                    lift_deg: None,
                },
            )
            .analysis;
            (a.bph, a.bph_from)
        };
        assert_eq!(set(&m, None, None), (Some(17_570), Some(Session)));
        assert_eq!(set(&m, None, Some(28_800)), (Some(28_800), Some(Standard)));
        let none = Manifest::default();
        assert_eq!(
            set(&none, Some(&cal(Some(21_600))), None),
            (Some(21_600), Some(BphFrom::Calibre))
        );
        assert_eq!(set(&none, Some(&cal(None)), None), (None, None));
    }

    /// A reading on Auto's beat rate (#2432, Hugh 65): heard where the
    /// lock is off every standard rate, to 0 decimals, else found where a
    /// watch is heard, else none. The session header's words are held by
    /// the CLI's `session_auto_header` tests.
    #[test]
    fn a_rate_on_auto_is_found_or_heard() {
        use crate::measure::Caveat;
        use crate::timing::OffStandard;
        let off = Caveat::OffStandardRate(OffStandard {
            bph_measured: 17_571.4,
            bph_measured_se: Some(0.2),
            below: None,
            above: None,
        });
        let heard = AutoRate::of(std::slice::from_ref(&off), true, Some(17_280)).unwrap();
        assert_eq!(heard, AutoRate::Heard(17_571.4));
        assert_eq!(
            (heard.figure(), heard.word(), heard.text()),
            ("17571".to_string(), "heard", "17571 bph heard".to_string())
        );
        let found = AutoRate::of(&[], true, Some(18_000)).unwrap();
        assert_eq!(
            (found.figure(), found.word(), found.text()),
            ("18000".to_string(), "found", "18000 bph found".to_string())
        );
        assert_eq!(AutoRate::of(&[], false, Some(18_000)), None);
        assert_eq!(AutoRate::of(&[], true, None), None);
    }

    /// A calibre whose rate is outside the range, the table's IWC 9520 at
    /// 8,000 bph or a custom one at 10,800, gives no rate: the reading
    /// hears it, and says why (Norm on #2321).
    #[test]
    fn a_calibre_rate_outside_the_range_is_set_aside() {
        use crate::calibre_store::{CustomCalibre, UserCalibres};
        let mut user = UserCalibres::default();
        user.put_custom(CustomCalibre {
            name: "Old clock".into(),
            maker: None,
            aliases: Vec::new(),
            bph: Some(10_800),
            lift_angle_deg: None,
            escape_teeth: None,
            escapement: None,
            wheels: Vec::new(),
            notes: None,
        });
        for (name, b) in [("IWC 9520", 8_000), ("Old clock", 10_800)] {
            let c = crate::take::calibre_named(name, &user).unwrap();
            assert_eq!(c.bph, Some(b), "{name}: the row keeps its rate");
            assert_eq!(calibre_rate(&c), None, "{name}");
            assert_eq!(
                set_aside_why(Some(&c)).unwrap(),
                format!(
                    "the {name}'s beat rate of {b} bph is set aside, outside 12000 to 72000 bph"
                )
            );
            let a = stream_settings(&Manifest::default(), Some(&c), Given::default()).analysis;
            assert_eq!((a.bph, a.bph_from), (None, None), "{name}");
            assert_eq!(
                session_set_aside_text(Some(&c), None).unwrap(),
                format!(
                    "the {name}'s beat rate of {b} bph is set aside, outside 12000 to 72000 bph, \
                     so the session's takes are read on Auto"
                )
            );
            assert_eq!(session_set_aside_text(Some(&c), Some(18_000)), None);
        }
        let c = crate::take::calibre_named("IWC 9520 (18,000 bph, 40°)", &user).unwrap();
        assert_eq!(
            (calibre_rate(&c), set_aside_why(Some(&c))),
            (Some(18_000), None)
        );
        assert_eq!(read_at_text(None, None), "so this take is read on Auto");
        assert_eq!(
            read_at_text(Some(21_600), Some(BphFrom::Calibre)),
            "so this take is read at the calibre's 21600 bph"
        );
        assert_eq!(
            read_at_text(Some(18_000), Some(BphFrom::Session)),
            "so this take is read at the session file's 18000 bph"
        );
    }
}
