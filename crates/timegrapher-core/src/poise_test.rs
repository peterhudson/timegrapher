//! A Dynamic Poise Test's take mark, [`POISE_TEST_FILE`] (#2002), and
//! what it keeps of how the test was run (#2672, Hugh 79's spec): the
//! Wind it was run at and the test it was set against in Compare With,
//! so a take opened again shows the comparison as it was run. Both are
//! optional: a mark without them, as every take kept before had, still
//! marks the test.

use crate::library::POISE_TEST_FILE;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The mark's format.
pub const FORMAT: &str = "timegrapher.poise-test/1";
/// The test it marks.
pub const KIND: &str = "Dynamic Poise Test";

/// The Wind a Dynamic Poise Test is run at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wind {
    /// Just after a full wind: Start sets the watch's wind to now.
    FullWind,
    /// Let down: the watch's wind is left as it is.
    LetDown,
}

impl Wind {
    /// The other Wind: the tests Compare With lists.
    pub fn other(self) -> Wind {
        match self {
            Wind::FullWind => Wind::LetDown,
            Wind::LetDown => Wind::FullWind,
        }
    }
}

/// What [`POISE_TEST_FILE`] holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub format: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wind: Option<Wind>,
    /// The take folder of the test this one was set against: its name
    /// where it sits beside this take's folder, else its whole path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare_with: Option<String>,
}

impl Mark {
    /// The mark of a test run at `wind`, set against the take folder
    /// `against` where it was, for a take kept in a folder inside
    /// `takes`.
    pub fn new(wind: Option<Wind>, against: Option<&Path>, takes: &Path) -> Mark {
        Mark {
            format: FORMAT.into(),
            kind: KIND.into(),
            wind,
            compare_with: against.map(|d| match d.strip_prefix(takes) {
                Ok(name) if name.components().count() == 1 => name.to_string_lossy().into_owned(),
                _ => d.to_string_lossy().into_owned(),
            }),
        }
    }

    /// The file's text: two-space JSON with a closing newline.
    pub fn text(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).unwrap_or_default();
        s.push('\n');
        s
    }

    /// The mark kept in `take_dir`: None where the take has none (not a
    /// Dynamic Poise Test's), an error where it can't be read.
    pub fn read(take_dir: &Path) -> Result<Option<Mark>, String> {
        let file = take_dir.join(POISE_TEST_FILE);
        if !file.is_file() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| format!("{}: {e}", file.display()))
    }

    /// The take folder this test was set against, for the take kept in
    /// `take_dir`: a bare name beside it, else the path as kept.
    pub fn compare_dir(&self, take_dir: &Path) -> Option<PathBuf> {
        let kept = Path::new(self.compare_with.as_deref()?);
        Some(match take_dir.parent() {
            Some(takes) if kept.components().count() == 1 && !kept.is_absolute() => {
                takes.join(kept)
            }
            _ => kept.to_path_buf(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With nothing kept of its run, the mark is the one every take kept
    /// before has, to the byte.
    #[test]
    fn a_bare_mark_is_the_old_mark() {
        let m = Mark::new(None, None, Path::new("/w/takes"));
        assert_eq!(
            m.text(),
            "{\n  \"format\": \"timegrapher.poise-test/1\",\n  \"kind\": \"Dynamic Poise Test\"\n}\n"
        );
    }

    /// The Wind and the test set against come back as kept; a test
    /// beside it is kept by its name, one elsewhere by its path.
    #[test]
    fn the_wind_and_the_test_set_against_come_back() {
        let dir = std::env::temp_dir().join(format!("otg-poise-mark-{}", std::process::id()));
        let takes = dir.join("takes");
        let take = takes.join("2026-11-30 10.02");
        std::fs::create_dir_all(&take).unwrap();
        assert_eq!(Mark::read(&take), Ok(None));
        let other = takes.join("2026-11-29 09.40");
        let m = Mark::new(Some(Wind::LetDown), Some(&other), &takes);
        assert_eq!(m.compare_with.as_deref(), Some("2026-11-29 09.40"));
        assert!(m.text().contains("\"wind\": \"let_down\""), "{}", m.text());
        std::fs::write(take.join(POISE_TEST_FILE), m.text()).unwrap();
        let back = Mark::read(&take).unwrap().unwrap();
        assert_eq!(back, m);
        assert_eq!(back.compare_dir(&take), Some(other));
        let far = dir.join("elsewhere").join("2026-01-01 08.00");
        let m = Mark::new(Some(Wind::FullWind), Some(&far), &takes);
        assert_eq!(m.compare_dir(&take), Some(far.clone()));
        assert_eq!(Wind::FullWind.other(), Wind::LetDown);
        assert_eq!(Wind::LetDown.other(), Wind::FullWind);
        // A take deeper under the takes folder is kept by its whole
        // path, and a kept path of more than a name is used as kept,
        // never joined to the takes folder (Trevor 165 on #2721).
        let deeper = takes.join("old").join("2026-01-02 08.00");
        let m = Mark::new(None, Some(&deeper), &takes);
        assert_eq!(m.compare_with.as_deref(), Some(&*deeper.to_string_lossy()));
        assert_eq!(m.compare_dir(&take), Some(deeper));
        let m = Mark::new(None, Some(Path::new("old/2026-01-02 08.00")), Path::new(""));
        assert_eq!(
            m.compare_dir(&take),
            Some(PathBuf::from("old/2026-01-02 08.00"))
        );
        std::fs::write(take.join(POISE_TEST_FILE), "{").unwrap();
        assert!(Mark::read(&take).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
