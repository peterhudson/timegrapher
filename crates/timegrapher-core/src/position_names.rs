//! How the positions are named on screen and in text: one choice of four
//! conventions (#1994). The [`Position`] underneath, its JSON and saved
//! files keep their stable codes; only what is shown follows the choice.
//!
//! | Choice | Flat | Crown up, left, down, right | 45° stops |
//! |---|---|---|---|
//! | Crown | DU, DD | CU, CL, CD, CR | 1H30 … |
//! | Hour up (Witschi's) | CH, CB | 3H, 6H, 9H, 12H | 1H30 … |
//! | Hour down | DU, DD | 9 Down, 12 Down, 3 Down, 6 Down | 7:30 Down … |
//! | Pendant | DU, DD | PU, PL, PD, PR | 1H30 … |
//!
//! Hour down names the hour at the bottom, the one opposite the hour at
//! the top: crown up (3H) is 9 Down, and 1H30 is 7:30 Down. It has no H,
//! which reads as "haut" (Peter's ruling on #1994), and no short code:
//! "3D" reads as the 3D model, so a position is "3 Down" in words, short
//! or long (Peter, 11 Dec 2026, #3137). "3D" is still taken as typed
//! input (`stand move 3D`), never shown.

use crate::session::Position;
use serde::{Deserialize, Serialize};

/// The naming convention chosen for positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PositionNames {
    /// Crown Up (CU): the names most hobby timegraphers use, as before.
    #[default]
    Crown,
    /// 3 Up (3H): Witschi's, the hour at the top.
    HourUp,
    /// 9 Down: the hour at the bottom.
    HourDown,
    /// Pendant Up (PU): the older American adjusting names.
    Pendant,
}

impl PositionNames {
    /// The four, in the order a choice lists them.
    pub const ALL: [PositionNames; 4] = [
        PositionNames::Crown,
        PositionNames::HourUp,
        PositionNames::HourDown,
        PositionNames::Pendant,
    ];

    /// Its name in a choice: "Crown", "Hour Up", "Hour Down", "Pendant".
    pub fn title(self) -> &'static str {
        match self {
            PositionNames::Crown => "Crown",
            PositionNames::HourUp => "Hour Up",
            PositionNames::HourDown => "Hour Down",
            PositionNames::Pendant => "Pendant",
        }
    }

    /// Its name on a command line: "crown", "hour-up", "hour-down",
    /// "pendant".
    pub fn flag(self) -> &'static str {
        match self {
            PositionNames::Crown => "crown",
            PositionNames::HourUp => "hour-up",
            PositionNames::HourDown => "hour-down",
            PositionNames::Pendant => "pendant",
        }
    }

    /// The choice named by [`PositionNames::flag`] or
    /// [`PositionNames::title`], ignoring case, spaces, hyphens and
    /// underscores.
    pub fn parse(s: &str) -> Option<PositionNames> {
        let key = |t: &str| -> String {
            t.chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_lowercase())
                .collect()
        };
        let k = key(s);
        PositionNames::ALL.into_iter().find(|n| key(n.flag()) == k)
    }

    /// One line on what it shows, for a choice's hover and a help text.
    pub fn example(self) -> String {
        let shown: Vec<String> = [Position::H3, Position::H1h30]
            .into_iter()
            .map(|p| p.short_in(self))
            .collect();
        format!("Crown up reads {}; 1:30 up reads {}", shown[0], shown[1])
    }
}

impl PositionNames {
    /// `text`, a line core wrote with Crown's labels ("Crown Down (CD,
    /// 9H), read from the drop, is left out"; a Dynamic Poise line's
    /// "Crown Down (9H)"), with each position's label in these names
    /// instead: "3 Down, read from the drop, is left out". As it is
    /// in Crown. For the lines under a table, as its rows are shown
    /// (Vernon on #1994).
    pub fn rename(self, text: &str) -> String {
        if self == PositionNames::Crown {
            return text.to_string();
        }
        let mut out = text.to_string();
        for p in Position::TEN {
            let shown = p.label_in(self);
            for crown in [p.display_label(), p.label()] {
                if crown != shown {
                    out = out.replace(&crown, &shown);
                }
            }
        }
        out
    }
}

/// The hour at the top of an upright position, in quarter hours from 12
/// (0 to 47); none lying flat.
pub(crate) fn top_quarters(p: Position) -> Option<usize> {
    p.top_deg().map(quarters_of)
}

/// The quarter hour nearest `deg`, degrees clockwise from 12H, counted
/// from 12 (0 to 47).
pub(crate) fn quarters_of(deg: f64) -> usize {
    (deg.rem_euclid(360.0) / (360.0 / QUARTERS as f64)).round() as usize % QUARTERS
}

/// The quarter hour at the bottom when `quarters` is at the top.
pub(crate) fn bottom_quarters(quarters: usize) -> usize {
    (quarters + QUARTERS / 2) % QUARTERS
}

/// The short name of the hour at the top, `quarters` from 12, in
/// `names`: Witschi's "1H30", "12H45"; in Hour Down its words, the hour
/// at the bottom, "7:30 Down", as Hour Down has no short code (#3137).
/// The one rule for an upright position's and a dial stop's hour name
/// (Vernon 248 on #3067).
pub(crate) fn hour_short(quarters: usize, names: PositionNames) -> String {
    match names {
        PositionNames::HourDown => hour_words(quarters, names),
        _ => quarter_code(quarters),
    }
}

/// Hour Down's typed code of the hour at the top, `quarters` from 12:
/// "6D", "7:30D". Taken as input (`stand move 6D`), never shown: "3D"
/// reads as the 3D model (#3137).
fn hour_down_code(quarters: usize) -> String {
    format!("{}D", clock_quarter(bottom_quarters(quarters)))
}

/// The hour at the top, `quarters` from 12, in words in `names`: "1:30
/// Up", "12:45 Up"; in Hour Down the hour at the bottom, "7:30 Down".
pub(crate) fn hour_words(quarters: usize, names: PositionNames) -> String {
    match names {
        PositionNames::HourDown => format!("{} Down", clock_quarter(bottom_quarters(quarters))),
        _ => format!("{} Up", clock_quarter(quarters)),
    }
}

/// Quarter hours on the dial (0 to 47, from 12): the one grid every stop
/// at the top is named on (Hugh 151 on #3062), 7.5° apart.
pub(crate) const QUARTERS: usize = 48;

/// An hour in quarter hours from 12 as the clock face reads it: "9",
/// "7:30", "12:45", "12".
pub(crate) fn clock_quarter(quarters: usize) -> String {
    let q = quarters % QUARTERS;
    let h = match q / 4 {
        0 => 12,
        h => h,
    };
    match q % 4 {
        0 => h.to_string(),
        m => format!("{h}:{:02}", m * 15),
    }
}

/// The hour at the top in quarter hours from 12 as Witschi's codes write
/// it: "12H", "1H30", "12H45". On the half hours, exactly
/// [`crate::session::HOUR_CODES`].
pub(crate) fn quarter_code(quarters: usize) -> String {
    let q = quarters % QUARTERS;
    let h = match q / 4 {
        0 => 12,
        h => h,
    };
    match q % 4 {
        0 => format!("{h}H"),
        m => format!("{h}H{:02}", m * 15),
    }
}

/// A [`Position::Dial`] stop's fixed texts, as a position's are fixed:
/// its code ([`quarter_code`], "12H45"), its name ("12:45 Up") and its
/// description ("12:45 up"). Made once, from the one naming rule.
pub(crate) struct DialTexts {
    pub(crate) code: &'static str,
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
}

/// [`DialTexts`] of the dial stop `q`.
pub(crate) fn dial_texts(q: crate::session::Quarters) -> &'static DialTexts {
    static TEXTS: std::sync::OnceLock<Vec<DialTexts>> = std::sync::OnceLock::new();
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    &TEXTS.get_or_init(|| {
        (0..QUARTERS)
            .map(|q| {
                let name = format!("{} Up", clock_quarter(q));
                DialTexts {
                    code: leak(quarter_code(q)),
                    description: leak(name.to_lowercase()),
                    name: leak(name),
                }
            })
            .collect()
    })[q.get()]
}

/// The pendant names of the four crown positions: the pendant is where
/// the crown is.
fn pendant(p: Position) -> Option<(&'static str, &'static str)> {
    match p {
        Position::H3 => Some(("PU", "Pendant Up")),
        Position::H6 => Some(("PL", "Pendant Left")),
        Position::H9 => Some(("PD", "Pendant Down")),
        Position::H12 => Some(("PR", "Pendant Right")),
        _ => None,
    }
}

impl Position {
    /// The label in the names `typed` is written in, for a line that
    /// answers a position the user typed (`stand move 6D`): "6 Down" for
    /// 6 Down, "12 Up (12H)" for 12H, "Crown Right (CR, 12H)" for CR.
    /// A name no convention's short name or words match, ignoring case,
    /// spaces and punctuation, nor Hour Down's typed code, gives
    /// [`Position::display_label`].
    pub fn label_as_typed(self, typed: &str) -> String {
        let key = |t: &str| -> String {
            t.chars()
                .filter(char::is_ascii_alphanumeric)
                .map(|c| c.to_ascii_lowercase())
                .collect()
        };
        let k = key(typed);
        PositionNames::ALL
            .into_iter()
            .find(|n| {
                key(&self.short_in(*n)) == k
                    || key(&self.words_in(*n)) == k
                    || (*n == PositionNames::HourDown
                        && !self.is_typed()
                        && top_quarters(self).is_some_and(|q| key(&hour_down_code(q)) == k))
            })
            .map_or_else(|| self.display_label(), |n| self.label_in(n))
    }

    /// The short name in `names`: "CU", "3H", "9 Down", "PU"; "1H30" or
    /// "7:30 Down" for a 45° stop; "DU" or (Hour Up) "CH" lying flat.
    /// Typed angles' own name in every choice.
    pub fn short_in(self, names: PositionNames) -> String {
        if self.is_typed() {
            return self.common().to_string();
        }
        match names {
            PositionNames::Crown => self.common().to_string(),
            PositionNames::HourUp => self.code().to_string(),
            PositionNames::HourDown => top_quarters(self).map_or_else(
                || self.common().to_string(),
                |q| hour_short(q, PositionNames::HourDown),
            ),
            PositionNames::Pendant => {
                pendant(self).map_or_else(|| self.common().to_string(), |(s, _)| s.to_string())
            }
        }
    }

    /// The name in words in `names`: "Crown Up", "3 Up", "9 Down",
    /// "Pendant Up"; "Dial Up" lying flat in all four.
    pub fn words_in(self, names: PositionNames) -> String {
        match names {
            PositionNames::Crown => self.name().to_string(),
            n @ (PositionNames::HourUp | PositionNames::HourDown) => {
                top_quarters(self).map_or_else(|| self.name().to_string(), |q| hour_words(q, n))
            }
            PositionNames::Pendant => {
                pendant(self).map_or_else(|| self.name().to_string(), |(_, w)| w.to_string())
            }
        }
    }

    /// The label as the app and the text report show it in `names`: the
    /// words with the short name, "3 Up (3H)"; the words alone where they
    /// are the short name, "9 Down" (#3137). Crown keeps
    /// [`Position::display_label`], "Crown Up (CU, 3H)", as before.
    /// Typed angles' own name in every choice.
    pub fn label_in(self, names: PositionNames) -> String {
        match names {
            _ if self.is_typed() => self.display_label(),
            PositionNames::Crown => self.display_label(),
            n => match self.short_beside_in(n) {
                Some(short) => format!("{} ({short})", self.words_in(n)),
                None => self.words_in(n),
            },
        }
    }

    /// The short name to show beside the words in `names`, where it is
    /// not the words themselves: "CU", "3H", "PU", "DU"; none in Hour Down
    /// upright, whose short name is its words, "9 Down" (#3137). The one
    /// rule for a label, a menu row, a hover and a card that pair the two.
    pub fn short_beside_in(self, names: PositionNames) -> Option<String> {
        let short = self.short_in(names);
        (short != self.words_in(names)).then_some(short)
    }

    /// The tag a stretch too narrow for its name shows in `names`: the
    /// hour alone in Hour Down upright, "9", "7:30", as a bare hour can't
    /// read as the 3D model and every Hour Down hour is "Down" (Hugh 197
    /// on #3254); the short name elsewhere, "CU", "3H", "DU".
    pub fn tag_in(self, names: PositionNames) -> String {
        match top_quarters(self) {
            Some(q) if names == PositionNames::HourDown => hour_alone(q),
            _ => self.short_in(names),
        }
    }

    /// The label the Dynamic Poise table and report give a stop in
    /// `names`: by the hour at the top in Crown, "Crown Down (9H)", as its
    /// stand is turned ([`Position::label`], Hugh on #2128); another
    /// choice's own label, "3 Down".
    pub fn poise_label_in(self, names: PositionNames) -> String {
        match names {
            PositionNames::Crown => self.label(),
            n => self.label_in(n),
        }
    }

    /// The labels the position is shown with in `names`: its label, and
    /// upright its Dynamic Poise label too.
    fn labels_in(self, names: PositionNames) -> Vec<String> {
        let mut labels = vec![self.label_in(names)];
        if self.top_deg().is_some() {
            labels.push(self.poise_label_in(names));
        }
        labels
    }

    /// The position's other names, once each, for a hover: "Also: 3 Up,
    /// 9 Down, Pendant Up, PU" for crown up in Crown; none where it
    /// has no other. A name its label in `names` already holds, "3H" in
    /// "Crown Up (CU, 3H)", is not given again (Hugh on #1994).
    pub fn also_in(self, names: PositionNames) -> Option<String> {
        also(
            &self.labels_in(names),
            PositionNames::ALL.map(|n| self.words_in(n)),
            PositionNames::ALL.map(|n| self.short_in(n)),
        )
    }
}

/// The hover's "Also: …": each of `words` then `shorts` (one per choice)
/// once, never one a label in `shown` already holds; none where nothing
/// is left. The one rule for a position's and a dial stop's hover.
pub(crate) fn also(shown: &[String], words: [String; 4], shorts: [String; 4]) -> Option<String> {
    let mut others: Vec<String> = Vec::new();
    for n in words.into_iter().chain(shorts) {
        if !shown.iter().any(|l| holds(l, &n)) && !others.contains(&n) {
            others.push(n);
        }
    }
    (!others.is_empty()).then(|| format!("Also: {}", others.join(", ")))
}

impl crate::session::Finding {
    /// The finding with the position of its recording named in `names`:
    /// "… in 1:30 Down (w_1H30.wav)"; Crown's as before, "… in
    /// Crown Down (9H) (…)". Other findings as they are.
    pub fn named_in(&self, readings: &[crate::session::Reading], names: PositionNames) -> Self {
        let mut f = self.clone();
        if let Some(p) = self
            .recording
            .and_then(|i| readings.get(i))
            .map(|r| r.position)
        {
            let (from, to) = (
                format!("{} (", p.label()),
                format!("{} (", p.poise_label_in(names)),
            );
            f.title = f.title.replace(&from, &to);
            f.evidence = f.evidence.replace(&from, &to);
        }
        f
    }
}

/// An hour at the top `deg` (degrees from 12H) to the nearest half hour,
/// in half hours from 12 (0 to 23): the one rounding
/// [`crate::poise::hour_code`] reads too.
pub(crate) fn top_half_hours(deg: f64) -> usize {
    ((deg.rem_euclid(360.0) / 15.0).round() as usize) % 24
}

/// The hour at the top `deg` names, short, as the Dynamic Poise picture
/// marks it in `names` (#2940): Witschi's "3H", or in Hour Down the hour
/// at the bottom in words, "9 Down", which has no H (#3137).
pub fn hour_short_in(deg: f64, names: PositionNames) -> String {
    hour_short(top_half_hours(deg) * 2, names)
}

/// The tag of the hour at the top `deg` where its short name won't fit:
/// in Hour Down the hour at the bottom alone, "9", "7:30" (Hugh 197 on
/// #3254); else the short name, which already fits, "3H".
pub fn hour_tag_in(deg: f64, names: PositionNames) -> String {
    match names {
        PositionNames::HourDown => hour_alone(top_half_hours(deg) * 2),
        _ => hour_short_in(deg, names),
    }
}

/// Hour Down's hour alone at the bottom when `quarters` is at the top:
/// "9", "7:30". The one rule for a tag (#3254).
fn hour_alone(quarters: usize) -> String {
    clock_quarter(bottom_quarters(quarters))
}

/// The hour at the top `deg` names, as the Dynamic Poise words say it in
/// `names` (#2940): "3H at the top"; in Hour Down the hour at the bottom,
/// "9 Down", and no "at the bottom" beside it, as "Down" says it (Hugh on
/// #2940).
pub fn hour_at_top_in(deg: f64, names: PositionNames) -> String {
    match names {
        PositionNames::HourDown => hour_short_in(deg, names),
        _ => format!("{} at the top", hour_short_in(deg, names)),
    }
}

impl PositionNames {
    /// `text`, a Dynamic Poise line core wrote with Crown's names (the
    /// fit's words, a comparison's, a correction's), in these names: each
    /// position's label as [`PositionNames::rename`] gives it, and in Hour
    /// Down each hour at the top by its hour at the bottom, with no H
    /// (#2940, Hugh's ruling there). "Heavy spot hangs lowest with 6H at
    /// the top" reads "Heavy spot hangs lowest in 12 Down"; "At 6H the
    /// amplitude" reads "At 12 Down the amplitude"; "Fastest 3H" reads
    /// "Fastest 9 Down". As it is in the other three.
    pub fn poise_text(self, text: &str) -> String {
        let text = self.rename(text);
        if self != PositionNames::HourDown {
            return text;
        }
        const AT_TOP: &str = " at the top";
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some((before, deg, after)) = next_hour_code(rest) {
            out.push_str(before);
            let (full, after) = match after.strip_prefix(AT_TOP) {
                Some(a) => (true, a),
                None => (out.ends_with("At ") || out.ends_with(" at "), after),
            };
            if full {
                if let Some(head) = out.strip_suffix(" with ") {
                    out.truncate(head.len());
                    out.push_str(" in ");
                }
            }
            out.push_str(&hour_at_top_in(deg, self));
            rest = after;
        }
        out.push_str(rest);
        out
    }
}

/// The first of Witschi's hour codes in `text` standing alone ("3H",
/// "10H30", not the "2H" in "12H" nor an "H" in a word): the text before
/// it, its hour at the top in degrees, and the text after it.
fn next_hour_code(text: &str) -> Option<(&str, f64, &str)> {
    let part = in_a_name;
    let mut from = 0;
    while let Some(i) = text[from..].find('H').map(|i| i + from) {
        from = i + 1;
        let start = text[..i]
            .rfind(|c: char| !c.is_ascii_digit())
            .map_or(0, |j| j + 1);
        let end = if text[i + 1..].starts_with("30") {
            i + 3
        } else {
            i + 1
        };
        let hour: usize = match text[start..i].parse() {
            Ok(h) if (1..=12).contains(&h) && i - start <= 2 => h,
            _ => continue,
        };
        if part(text[..start].chars().next_back()) || part(text[end..].chars().next()) {
            continue;
        }
        let half = (hour % 12) * 2 + usize::from(end == i + 3);
        return Some((&text[..start], half as f64 * 15.0, &text[end..]));
    }
    None
}

/// Whether `c`, beside a name, would make it part of a longer one: a
/// letter, a figure or the ':' of "7:30". What [`holds`] and
/// [`next_hour_code`] take as a name's edge.
fn in_a_name(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_alphanumeric() || c == ':')
}

/// Whether `label` holds `name` whole, not as part of a longer name:
/// "Crown Up (CU, 3H)" holds "3H" and "Crown Up", not "U".
fn holds(label: &str, name: &str) -> bool {
    let part = in_a_name;
    label.match_indices(name).any(|(i, _)| {
        !part(label[..i].chars().next_back()) && !part(label[i + name.len()..].chars().next())
    })
}

/// The hour at the top an hour name gives, in quarter hours from 12, as
/// [`Position::parse`] has reduced it (letters and digits, lower case):
/// "9d", "730down", "3up", "645d", "1245up", or Witschi's code "12h45".
/// The one grammar for an hour name, the positions' and the dial stops'
/// (Vernon 248 on #3067).
pub(crate) fn parse_quarters(k: &str) -> Option<usize> {
    let bare = |q: usize| clock_quarter(q).replace(':', "");
    if let Some(h) = k.strip_suffix("down").or_else(|| k.strip_suffix('d')) {
        return (0..QUARTERS).find(|&q| bare(bottom_quarters(q)) == h);
    }
    if let Some(h) = k.strip_suffix("up") {
        return (0..QUARTERS).find(|&q| bare(q) == h);
    }
    (0..QUARTERS).find(|&q| quarter_code(q).to_ascii_lowercase() == k)
}

/// The position an hour name gives ([`parse_quarters`]), "9D", "7:30
/// down", "3 up", or a dial stop's (#3062, Hugh 151), "12H45", "1 up",
/// "6:45d" ([`Position::at_quarters`]).
pub(crate) fn parse_hour(k: &str) -> Option<Position> {
    parse_quarters(k).map(Position::at_quarters)
}

#[cfg(test)]
#[path = "position_names_tests.rs"]
mod tests;
