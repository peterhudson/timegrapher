//! What an issue report keeps of the computer it was made on, for the app's
//! Report an Issue and `timegrapher report` alike: the home folder, user
//! name and host name taken out of every text it holds, the names of the
//! watches, the folders and files its logs name (#3645), the OS's version,
//! and the week's logs. One copy, so a privacy fix reaches both.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Removes the home folder, user name and host name from text, counting
/// what it removed.
pub struct Redactor {
    /// The home folder, as written and as JSON writes a Windows path.
    pub home: Vec<String>,
    pub user: Option<String>,
    pub host: Option<String>,
    /// Removed: home folders, user names, host names.
    pub counts: [usize; 3],
}

impl Redactor {
    /// For the computer this runs on, from its environment.
    pub fn from_env() -> Self {
        Self::from_vars(
            |k| std::env::var(k).ok(),
            || std::fs::read_to_string("/etc/hostname").ok(),
        )
    }

    /// From the environment variables `var` gives (an empty one counts as
    /// unset), on Linux and macOS or on Windows: the home folder from
    /// `HOME` or `USERPROFILE`, the user name from `USER` or `USERNAME`,
    /// and the host name from `HOSTNAME` or `COMPUTERNAME`, else from
    /// `hostname_file`, the text of `/etc/hostname`.
    fn from_vars(
        var: impl Fn(&str) -> Option<String>,
        hostname_file: impl FnOnce() -> Option<String>,
    ) -> Self {
        let var = |k: &str| var(k).filter(|v| !v.is_empty());
        let home = var("HOME").or_else(|| var("USERPROFILE"));
        let mut homes = Vec::new();
        if let Some(h) = home {
            let h = h.trim_end_matches(['/', '\\']).to_string();
            // As written, and as JSON writes a Windows path.
            if h.contains('\\') {
                homes.push(h.replace('\\', "\\\\"));
            }
            homes.push(h);
        }
        let host = var("HOSTNAME").or_else(|| var("COMPUTERNAME")).or_else(|| {
            hostname_file()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });
        Redactor {
            home: homes,
            user: var("USER").or_else(|| var("USERNAME")),
            host,
            counts: [0; 3],
        }
    }

    /// `text` with the home folder written `~`, the user name `<user>`
    /// and the host name `<host>` (each a whole word).
    pub fn apply(&mut self, text: &str) -> String {
        let mut s = text.to_string();
        for h in &self.home {
            if h.len() > 1 {
                self.counts[0] += s.matches(h.as_str()).count();
                s = s.replace(h.as_str(), "~");
            }
        }
        if let Some(u) = &self.user {
            let (t, n) = replace_word(&s, u, "<user>");
            s = t;
            self.counts[1] += n;
        }
        if let Some(h) = &self.host {
            let (t, n) = replace_word(&s, h, "<host>");
            s = t;
            self.counts[2] += n;
        }
        s
    }

    /// `text`, a log or a crash record, as [`Self::apply`] gives it, with
    /// the folders and files it names ([`without_paths`]) and the names of
    /// the watches ([`without_watches`]) taken out too: many workshops
    /// name them after their customers, and a report is public (#3645).
    pub fn apply_log(&mut self, text: &str) -> String {
        without_watches(&without_paths(&self.apply(text)))
    }

    /// What was removed, by kind, as the report lists it.
    pub fn summary(&self) -> Value {
        json!({
            "home_folder": self.counts[0],
            "user_name": self.counts[1],
            "host_name": self.counts[2],
        })
    }
}

/// Replace whole-word occurrences of `word` (at least two characters).
pub fn replace_word(s: &str, word: &str, with: &str) -> (String, usize) {
    if word.chars().count() < 2 {
        return (s.to_string(), 0);
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(s.len());
    let mut n = 0;
    let mut rest = s;
    while let Some(i) = rest.find(word) {
        let before = rest[..i].chars().next_back();
        let after = rest[i + word.len()..].chars().next();
        let whole = !before.is_some_and(is_word) && !after.is_some_and(is_word);
        out.push_str(&rest[..i]);
        if whole {
            out.push_str(with);
            n += 1;
        } else {
            out.push_str(word);
        }
        rest = &rest[i + word.len()..];
    }
    out.push_str(rest);
    (out, n)
}

/// The names of the watches this program has read or written, one since
/// renamed or deleted among them.
static WATCHES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Remember a watch's name, for [`without_watches`] to take out.
pub fn know_watch(name: &str) {
    let name = name.trim();
    let mut known = WATCHES.lock().unwrap_or_else(|e| e.into_inner());
    if !name.is_empty() && !known.iter().any(|k| k == name) {
        known.push(name.to_string());
        // The longest first, so "Kermit 2" isn't left as "<watch> 2".
        known.sort_by_key(|k| std::cmp::Reverse(k.len()));
    }
}

/// `text` with each watch's name known here ([`know_watch`]) written
/// `<watch>`, as a whole word.
pub fn without_watches(text: &str) -> String {
    let known = WATCHES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    known.iter().fold(text.to_string(), |s, name| {
        // As a session file or JSON writes a name with a quote in it, too.
        let quoted = name.replace('\\', r"\\").replace('"', "\\\"");
        let s = replace_word(&s, &quoted, "<watch>").0;
        replace_word(&s, name, "<watch>").0
    })
}

/// [`without_watches`] on every word of a JSON document, and on none of
/// its keys and figures.
pub fn without_watches_in(v: &mut Value) {
    match v {
        Value::String(s) => *s = without_watches(s),
        Value::Array(a) => a.iter_mut().for_each(without_watches_in),
        Value::Object(o) => o.values_mut().for_each(without_watches_in),
        _ => {}
    }
}

/// The endings of the files the app opens and writes, kept in a log so it
/// says what kind of file it was.
const ENDINGS: [&str; 26] = [
    "aif", "aiff", "bin", "csv", "db", "flac", "gz", "html", "jpeg", "jpg", "json", "lock", "log",
    "m4a", "md", "mp3", "ogg", "pdf", "png", "ron", "svg", "toml", "txt", "wav", "webp", "zip",
];

/// `text` with the folders and the file of each path written `…`, but for
/// where it starts and what kind of file it is: `~/Client/x.wav` as
/// `~/…/….wav`, and a name in quotes as `"…"`. A path can hold
/// spaces, so it is taken to reach the last separator on its line, and then
/// the last file's ending, else the last `: ` or quote, else the line's
/// end: more may go than was in it. A crash's own source lines (`at …/app.rs:12`)
/// name no folder of the user's and stay.
pub fn without_paths(text: &str) -> String {
    let lines: Vec<String> = text.split('\n').map(line_without_paths).collect();
    lines.join("\n")
}

fn line_without_paths(line: &str) -> String {
    let is_source = |l: &str| {
        let place = l.trim_end_matches(|c: char| c.is_ascii_digit() || c == ':');
        l.starts_with("at ") && place.len() < l.len() && place.ends_with(".rs")
    };
    if is_source(line.trim()) {
        return line.to_string();
    }
    let Some((start, end)) = path_in(line) else {
        return without_quoted(line);
    };
    // The last folder ends there; what follows is the file, or a folder.
    let last = line.rfind(['/', '\\']).unwrap_or(end).max(end - 1);
    let (name, tail) = named_file(&line[last + 1..]);
    let sep = &line[end - 1..end];
    let name = name.map_or(String::new(), |ending| format!("{sep}….{ending}"));
    let head = without_quoted(&line[..start]);
    format!("{head}{}…{name}{tail}", &line[start..end])
}

/// Where the first path of `line` starts, and where its root ends: `~/`,
/// `/`, `C:\`, `\\` or `file://`. A `/` starts one only after a space, a
/// quote, a bracket or a colon and with another after it, so `s/d` is none.
fn path_in(line: &str) -> Option<(usize, usize)> {
    let is_sep = |c: Option<char>| matches!(c, Some('/' | '\\'));
    let mut before = None;
    for (i, c) in line.char_indices() {
        let rest = &line[i + c.len_utf8()..];
        let mut next = rest.chars();
        let one = next.next();
        let apart = before.is_none_or(|b: char| b.is_whitespace() || "\"'(`[=:<".contains(b));
        if line[i..].starts_with("file://") {
            return Some((i, i + 7));
        }
        if c == '~' && is_sep(one) {
            return Some((i, i + 2));
        }
        if apart && c.is_ascii_alphabetic() && one == Some(':') && is_sep(next.next()) {
            return Some((i, i + 3));
        }
        let in_word = one.is_some_and(|n| !n.is_whitespace() && n != '/');
        // A stand's port, `/dev/ttyUSB0`, names nobody.
        if apart && c == '/' && in_word && rest.contains('/') && !rest.starts_with("dev/") {
            return Some((i, i + 1));
        }
        if apart && c == '\\' && one == Some('\\') {
            return Some((i, i + 2));
        }
        before = Some(c);
    }
    None
}

/// A path's last name taken off `rest`: its last known file's ending, or
/// none, and what follows it. A name can hold a quote or a `: ` too, so one
/// with no such ending is taken to reach the last of them.
fn named_file(rest: &str) -> (Option<&str>, &str) {
    for (i, _) in rest.rmatch_indices('.') {
        let after = &rest[i + 1..];
        let end = (after.find(|c: char| !c.is_alphanumeric())).unwrap_or(after.len());
        let (ending, tail) = after.split_at(end);
        if ENDINGS.iter().any(|e| ending.eq_ignore_ascii_case(e)) {
            return (Some(ending), tail);
        }
    }
    let end = [": ", "\""].iter().filter_map(|e| rest.rfind(e)).max();
    (None, &rest[end.unwrap_or(rest.len())..])
}

/// `line` with what its quotes hold written `…`, with a file's ending
/// kept: the app quotes the names of takes, files, folders, plans and
/// devices. A name can hold a quote too, so it is all from the first quote
/// to the last.
fn without_quoted(line: &str) -> String {
    let (Some(a), Some(b)) = (line.find('"'), line.rfind('"')) else {
        return line.to_string();
    };
    if b <= a + 1 {
        return line.to_string();
    }
    let ending = match named_file(&line[a + 1..b]) {
        (Some(ending), "") => format!(".{ending}"),
        _ => String::new(),
    };
    format!("{}…{ending}{}", &line[..=a], &line[b..])
}

/// The OS's own name for its version, where it is easy to ask.
pub fn os_version() -> Option<String> {
    if cfg!(target_os = "linux") {
        let t = std::fs::read_to_string("/etc/os-release").ok()?;
        t.lines()
            .find_map(|l| l.strip_prefix("PRETTY_NAME="))
            .map(|v| v.trim_matches('"').to_string())
    } else if cfg!(target_os = "macos") {
        let o = Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()?;
        Some(format!(
            "macOS {}",
            String::from_utf8_lossy(&o.stdout).trim()
        ))
    } else if cfg!(target_os = "windows") {
        let o = Command::new("cmd").args(["/C", "ver"]).output().ok()?;
        Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else {
        None
    }
}

/// Files modified in the last week in `dir` whose names pass `keep`.
pub fn recent_files(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let week = SystemTime::now() - Duration::from_secs(7 * 86400);
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| keep(&e.file_name().to_string_lossy()))
        .filter(|e| {
            e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t >= week)
        })
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redaction_takes_whole_words() {
        let mut r = Redactor {
            home: vec!["/home/ann".into()],
            user: Some("ann".into()),
            host: Some("bench".into()),
            counts: [0; 3],
        };
        let t = r.apply("/home/ann/takes/a.flac by ann on bench; annual benchmark");
        assert_eq!(t, "~/takes/a.flac by <user> on <host>; annual benchmark");
        assert_eq!(
            r.summary(),
            json!({"home_folder": 1, "user_name": 1, "host_name": 1})
        );
    }

    /// A log names no folder or file, whatever its path looks like, and
    /// keeps what went wrong and what kind of file it was (#3645). The
    /// first two are the lines the issue saw.
    #[test]
    fn a_log_names_no_folder_and_no_file() {
        for (line, want) in [
            (
                "Saved 0:58 of sound in ~/Timegrapher Data/Huber Chrono/takes/2026-12-23 10.15",
                "Saved 0:58 of sound in ~/…",
            ),
            (
                "Can't read /media/Client Müller/Été 2026/letter.wav: not a sound file",
                "Can't read /…/….wav: not a sound file",
            ),
            ("report saved: ~/Müller.zip", "report saved: ~/…/….zip"),
            (r"x D:\Client Müller\a.FLAC.", r"x D:\…\….FLAC."),
            (r"x \\nas\Müller\a.wav, y", r"x \\…\….wav, y"),
            (
                r#"Err value: "~\\Müller\\a.b.flac.json" here"#,
                r#"Err value: "~\…\….json" here"#,
            ),
            // Two paths on a line go as one.
            ("Moved ~/A/x.wav to ~/B/Müller: full", "Moved ~/…: full"),
            // A dot in a folder's name is no file's ending.
            ("in ~/takes/Dr.Huber 14.19", "in ~/…"),
            (
                r#"Added "Frau Müller.wav" to the watch's takes, "Dial Up""#,
                r#"Added "…""#,
            ),
            (r#"Added "Frau Müller.wav"."#, r#"Added "….wav"."#),
            // An ending not known, a folder, and a name with a quote in it.
            (
                r#""Frau Müller.opus" can't be added to a watch."#,
                r#""…" can't be added to a watch."#,
            ),
            (
                r#"Stopped adding "Client "Speedy" Müller": nothing was kept"#,
                r#"Stopped adding "…": nothing was kept"#,
            ),
            // A folder's name with a quote or a colon in it.
            (r#"/media/Client "Speedy" Müller: no"#, "/…: no"),
            ("/media/x/Huber: Rolex: no", "/…: no"),
            ("/media/x/Huber.wav copy.flac: no", "/…/….flac: no"),
            // Straight after a colon, and as an address.
            ("path:/media/Müller/a.wav", "path:/…/….wav"),
            ("at file:///media/Müller/a.wav", "at file://…/….wav"),
            // Not paths.
            (
                "Stand 1 (/dev/ttyUSB0, bus IDs 1 and 2): lost",
                "Stand 1 (/dev/ttyUSB0, bus IDs 1 and 2): lost",
            ),
            ("a // b/c, a / b/c, /s", "a // b/c, a / b/c, /s"),
            ("rate +3.1 s/d, 12 h / 24 h", "rate +3.1 s/d, 12 h / 24 h"),
            ("a \" alone.wav", "a \" alone.wav"),
            (
                "             at /rustc/ab12/library/std/src/panicking.rs:697:5",
                "             at /rustc/ab12/library/std/src/panicking.rs:697:5",
            ),
        ] {
            assert_eq!(without_paths(line), want, "{line}");
        }
        assert_eq!(without_paths("a\nb ~/c/d\n"), "a\nb ~/…\n");
        assert_eq!(without_paths("at ~/Müller/notes.rs"), "at ~/…");
    }

    /// A watch's name goes from every text and from a document's words,
    /// not its keys and figures; the longest name first.
    #[test]
    fn a_watchs_name_is_taken_out_wherever_it_is_a_word() {
        for name in ["Zx Huber", "Zx Huber 2", "Zx \"Speedy\"", "zx_bph", " "] {
            know_watch(name);
        }
        assert_eq!(
            without_watches("Moved Zx Huber's take to Zx Huber 2, not Zx Hubert"),
            "Moved <watch>'s take to <watch>, not Zx Hubert"
        );
        assert_eq!(
            without_watches(r#"watch = "Zx \"Speedy\"" and Zx "Speedy""#),
            r#"watch = "<watch>" and <watch>"#
        );
        let mut v = json!({"zx_bph": 1, "a": ["Zx Huber", 2.5], "b": {"c": "on zx_bph"}});
        without_watches_in(&mut v);
        assert_eq!(
            v,
            json!({"zx_bph": 1, "a": ["<watch>", 2.5], "b": {"c": "on <watch>"}})
        );
        let mut r = Redactor {
            home: vec!["/home/ann".into()],
            user: None,
            host: None,
            counts: [0; 3],
        };
        assert_eq!(
            r.apply_log("Zx Huber: /home/ann/Zx Huber/a.wav"),
            "<watch>: ~/…/….wav"
        );
    }

    #[test]
    fn windows_home_in_json() {
        let mut r = Redactor {
            home: vec!["C:\\\\Users\\\\Ann".into(), "C:\\Users\\Ann".into()],
            user: None,
            host: None,
            counts: [0; 3],
        };
        let j = serde_json::to_string(&json!({"path": "C:\\Users\\Ann\\x.wav"})).unwrap();
        assert_eq!(r.apply(&j), r#"{"path":"~\\x.wav"}"#);
    }

    #[test]
    fn a_name_inside_a_longer_word_stays() {
        assert_eq!(
            replace_word("ann's annex", "ann", "<user>"),
            ("<user>'s annex".to_string(), 1)
        );
        // A one-letter name is never taken out.
        assert_eq!(replace_word("a b", "a", "<user>").1, 0);
    }

    /// A lookup of these variables, as an environment would give them.
    fn vars(set: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let set: Vec<(String, String)> = set
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| set.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
    }

    #[test]
    fn linux_and_mac_names_come_from_their_variables() {
        let r = Redactor::from_vars(
            vars(&[
                ("HOME", "/home/ann/"),
                ("USERPROFILE", "/elsewhere"),
                ("USER", "ann"),
                ("USERNAME", "other"),
                ("HOSTNAME", "bench"),
            ]),
            || panic!("the host name is in HOSTNAME"),
        );
        // The trailing slash goes, so a path keeps its own after `~`.
        assert_eq!(r.home, ["/home/ann"]);
        assert_eq!(r.user.as_deref(), Some("ann"));
        assert_eq!(r.host.as_deref(), Some("bench"));
        assert_eq!(r.counts, [0; 3]);
    }

    #[test]
    fn windows_names_come_from_their_variables() {
        let mut r = Redactor::from_vars(
            vars(&[
                ("HOME", ""),
                ("USERPROFILE", "C:\\Users\\Ann\\"),
                ("USER", ""),
                ("USERNAME", "Ann"),
                ("COMPUTERNAME", "BENCH-PC"),
            ]),
            || None,
        );
        // As written, and with each backslash doubled as JSON writes it.
        assert_eq!(r.home, ["C:\\\\Users\\\\Ann", "C:\\Users\\Ann"]);
        assert_eq!(r.user.as_deref(), Some("Ann"));
        assert_eq!(r.host.as_deref(), Some("BENCH-PC"));
        let j = serde_json::to_string(&json!({"log": "C:\\Users\\Ann\\x.wav"})).unwrap();
        assert_eq!(
            r.apply(&format!("{j} C:\\Users\\Ann\\y.wav on BENCH-PC")),
            r#"{"log":"~\\x.wav"} ~\y.wav on <host>"#
        );
        assert_eq!(
            r.summary(),
            json!({"home_folder": 2, "user_name": 0, "host_name": 1})
        );
    }

    #[test]
    fn the_host_name_falls_back_to_its_file() {
        let host = |file: Option<&str>| {
            let file = file.map(str::to_string);
            Redactor::from_vars(vars(&[("HOSTNAME", "")]), || file).host
        };
        assert_eq!(host(Some("bench\n")).as_deref(), Some("bench"));
        assert_eq!(host(Some(" \n")), None);
        assert_eq!(host(None), None);
        // With nothing set, nothing is taken out.
        let mut r = Redactor::from_vars(vars(&[]), || None);
        assert!(r.home.is_empty() && r.user.is_none());
        assert_eq!(r.apply("/home/ann on bench"), "/home/ann on bench");
    }

    #[test]
    fn the_logs_kept_are_this_weeks_files_that_match() {
        let dir = std::env::temp_dir().join(format!("tg-redact-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("b.log")).unwrap();
        let write = |name: &str, age_days: u64| {
            let f = std::fs::File::create(dir.join(name)).unwrap();
            let t = SystemTime::now() - Duration::from_secs(age_days * 86400);
            f.set_modified(t).unwrap();
        };
        write("c.log", 0);
        write("a.log", 6);
        write("old.log", 8);
        write("notes.txt", 0);
        let kept = recent_files(&dir, |n| n.ends_with(".log"));
        // Sorted by name; not the folder named like a log, the week-old
        // file, or the one the filter turns away.
        assert_eq!(kept, [dir.join("a.log"), dir.join("c.log")]);
        std::fs::remove_dir_all(&dir).unwrap();
        // A folder that isn't there has no logs.
        assert!(recent_files(&dir, |_| true).is_empty());
    }
}
