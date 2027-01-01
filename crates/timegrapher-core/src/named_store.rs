//! A list the user keeps by name in one JSON file of the settings folder:
//! test plans ([`crate::plan::store`]) and watch reports
//! ([`crate::watch_report::store`]). The file is read whole and replaced
//! whole. A change is read, made and written under the file's lock, and
//! written to a new file that then moves over the old one, so a reader
//! never sees half of it and two changes at once both keep.

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs;
use std::path::Path;

/// Something kept in a list by its name.
pub(crate) trait Named: Clone {
    /// What one is called in an error: "plan".
    const WHAT: &'static str;
    fn name(&self) -> &str;
    fn set_name(&mut self, name: String);
}

/// The same name, for two of one list: case and the spaces round it don't
/// make another.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

pub(crate) fn get<'a, T: Named>(list: &'a [T], name: &str) -> Option<&'a T> {
    list.iter().find(|x| same_name(x.name(), name))
}

pub(crate) fn get_mut<'a, T: Named>(list: &'a mut [T], name: &str) -> Option<&'a mut T> {
    list.iter_mut().find(|x| same_name(x.name(), name))
}

fn place<T: Named>(list: &[T], name: &str) -> Option<usize> {
    list.iter().position(|x| same_name(x.name(), name))
}

/// Whether each one of `list` has a name of its own.
pub(crate) fn check<T: Named>(list: &[T]) -> Result<(), String> {
    let what = T::WHAT;
    for (i, x) in list.iter().enumerate() {
        if x.name().trim().is_empty() {
            return Err(format!("a {what} needs a name"));
        }
        if get(&list[..i], x.name()).is_some() {
            return Err(format!("two {what}s are called \"{}\"", x.name().trim()));
        }
    }
    Ok(())
}

/// Keep `x` in place of the one called `was` (the name it had when its card
/// was last drawn; none for a new one), or at the end. Another of its name
/// is refused, never replaced.
pub(crate) fn save<T: Named>(list: &mut Vec<T>, x: T, was: Option<&str>) -> Result<(), String> {
    let at = was.and_then(|w| place(list, w));
    let clash =
        (list.iter().enumerate()).any(|(i, o)| Some(i) != at && same_name(o.name(), x.name()));
    if clash {
        return Err(format!(
            "A {} called \"{}\" is already kept",
            T::WHAT,
            x.name().trim()
        ));
    }
    match at {
        Some(i) => list[i] = x,
        None => list.push(x),
    }
    Ok(())
}

/// A name none kept has: `base`, else "`base` 2", "`base` 3"…
pub(crate) fn free_name<T: Named>(list: &[T], base: &str) -> String {
    let base = base.trim();
    (1..)
        .map(|n| match n {
            1 => base.to_string(),
            _ => format!("{base} {n}"),
        })
        .find(|c| get(list, c).is_none())
        .unwrap_or_default()
}

/// Duplicate: a copy of the one called `name`, called "Morning Check copy"
/// (then "Morning Check copy 2"…), kept just after it; the copy's name, or
/// none where there is no such one.
pub(crate) fn duplicate<T: Named>(list: &mut Vec<T>, name: &str) -> Option<String> {
    let at = place(list, name)?;
    let mut copy = list[at].clone();
    let named = free_name(list, &format!("{} copy", copy.name().trim()));
    copy.set_name(named.clone());
    list.insert(at + 1, copy);
    Some(named)
}

/// Forget the one called `name`; whether there was one.
pub(crate) fn remove<T: Named>(list: &mut Vec<T>, name: &str) -> bool {
    let before = list.len();
    list.retain(|x| !same_name(x.name(), name));
    list.len() != before
}

/// The store file `p` as `check` passes it; the default if it does not
/// exist.
pub(crate) fn load<S: DeserializeOwned + Default>(
    p: &Path,
    check: impl Fn(&S) -> Result<(), String>,
) -> Result<S, String> {
    let failed = |e: String| format!("{}: {e}", p.display());
    let text = match fs::read_to_string(p) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(S::default()),
        Err(e) => return Err(failed(e.to_string())),
    };
    let store: S = serde_json::from_str(&text).map_err(|e| failed(e.to_string()))?;
    check(&store).map_err(failed)?;
    Ok(store)
}

/// Change the store file `p` under its lock, `kind`'s: read, changed by
/// `change`, checked and written back whole. An error from `change` or the
/// check leaves the file as it was. Gives `change`'s result and the store
/// as written.
pub(crate) fn update<S: DeserializeOwned + Serialize + Default, T>(
    kind: &str,
    p: &Path,
    check: impl Fn(&S) -> Result<(), String>,
    change: impl FnOnce(&mut S) -> Result<T, String>,
) -> Result<(T, S), String> {
    let _lock = crate::temp_lock::file(kind, p)?;
    let mut s = load(p, &check)?;
    let t = change(&mut s)?;
    check(&s)?;
    crate::library::write_atomic(p, &json_bytes(&s)?)?;
    Ok((t, s))
}

pub(crate) fn json_bytes<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    Ok((serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n").into_bytes())
}
