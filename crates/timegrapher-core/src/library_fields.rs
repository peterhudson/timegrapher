//! The fields every watch has (#4833): one list for the whole library,
//! kept in `library.toml` as `fields`, with the names taken out of it as
//! `removed_fields`. What is filled in stays in each `watch.toml`, a
//! removed field's too, so adding the field again brings it back.
//!
//! The list is right without ever having been kept: a library from an
//! earlier version has [`FIRST_FIELDS`], then every other field filled in
//! on any of its watches. A filled-in field in neither list (written by
//! the command line, or by an earlier version) joins the end, so no value
//! is without a box.

use super::{same_name, write_atomic, Field, FieldKind, Library, LibraryFile, Watch, LIBRARY_FILE};
use std::fs;
use std::path::Path;

/// The fields a library starts with.
pub const FIRST_FIELDS: [&str; 3] = ["Customer", "Job Number", "Serial Number"];

/// Fields offered beside those in the list, before one of the user's own.
pub const SUGGESTED_FIELDS: [&str; 13] = [
    "Make",
    "Model",
    "Reference",
    "Serial Number",
    "Year",
    "Purchased",
    "Purchase Price",
    "Owner",
    "Customer",
    "Job Number",
    "Received",
    "Returned",
    "Service History",
];

/// Whether two names are one field's: case and spaces at either end aside.
pub fn same_field(a: &str, b: &str) -> bool {
    same_name(a, b)
}

/// The fields every watch has, and those taken out of the list.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Fields {
    listed: Vec<String>,
    removed: Vec<String>,
}

fn holds(names: &[String], name: &str) -> bool {
    names.iter().any(|n| same_field(n, name))
}

impl Fields {
    /// The lists the library at `root` keeps, then what is filled in on
    /// `watches` and in neither, the suggested ones first.
    pub(super) fn read<'a>(root: &Path, watches: impl Iterator<Item = &'a Watch>) -> Fields {
        let text = fs::read_to_string(root.join(LIBRARY_FILE)).unwrap_or_default();
        let kept: Option<LibraryFile> = toml::from_str(&text).ok();
        let (listed, removed) = kept.map_or((None, None), |f| (f.fields, f.removed_fields));
        // A list edited by hand into something else is as none kept.
        let names = |v: Option<toml::Value>| -> Option<Vec<String>> {
            let v = v?.as_array()?.clone();
            Some(
                v.iter()
                    .filter_map(|n| n.as_str().map(String::from))
                    .collect(),
            )
        };
        let mut all = Fields::default();
        let first = || FIRST_FIELDS.map(String::from).to_vec();
        for name in names(listed).unwrap_or_else(first) {
            all.join(&name);
        }
        for name in names(removed).unwrap_or_default() {
            if !holds(&all.listed, &name) && !holds(&all.removed, &name) {
                all.removed.push(name.trim().to_string());
            }
        }
        let filled = watches.flat_map(|w| w.fields.iter().filter(|f| f.is_filled()));
        let mut names: Vec<&str> = filled.map(|f| f.label.trim()).collect();
        let place = |n: &str| {
            let suggested = SUGGESTED_FIELDS.iter().position(|s| same_field(s, n));
            suggested.unwrap_or(SUGGESTED_FIELDS.len())
        };
        names.sort_by_cached_key(|n| (place(n), n.to_lowercase(), n.to_string()));
        for name in names {
            all.join(name);
        }
        all
    }

    /// `name` at the end of the list, unless it is there or was removed.
    fn join(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !holds(&self.listed, name) && !holds(&self.removed, name) {
            self.listed.push(name.to_string());
        }
    }
}

impl Library {
    /// The fields every watch has, in their order.
    pub fn fields(&self) -> &[String] {
        &self.fields.listed
    }

    /// The suggested fields that aren't in the list.
    pub fn fields_to_suggest(&self) -> impl Iterator<Item = &'static str> + '_ {
        let listed = self.fields();
        (SUGGESTED_FIELDS.into_iter()).filter(move |s| !holds(listed, s))
    }

    /// `w` with the fields in the list alone, in its order and called as
    /// they are there, for what is made to be given away: a removed one's
    /// value has no box to be seen or cleared in.
    pub fn with_listed_fields(&self, w: &Watch) -> Watch {
        let mut listed = Watch {
            fields: Vec::new(),
            ..w.clone()
        };
        for name in self.fields() {
            for f in w.fields.iter().filter(|f| same_field(&f.label, name)) {
                let label = name.clone();
                listed.fields.push(Field { label, ..f.clone() });
            }
        }
        listed
    }

    /// Give every watch the field `name`, at the end of the list. One
    /// removed before comes back with what was filled in.
    pub fn add_field(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A field needs a name".into());
        }
        if let Some(n) = self.fields().iter().find(|n| same_field(n, name)) {
            return Err(format!("There is already a field called \"{n}\""));
        }
        let mut fields = self.fields.clone();
        fields.removed.retain(|n| !same_field(n, name));
        fields.listed.push(name.to_string());
        self.keep_fields(fields)
    }

    /// Take the field `name` out of the list. What is filled in for it
    /// stays in each watch's file.
    pub fn remove_field(&mut self, name: &str) -> Result<(), String> {
        let mut fields = self.fields.clone();
        let at = fields.listed.iter().position(|n| same_field(n, name));
        let at = at.ok_or_else(|| format!("There is no field called \"{}\"", name.trim()))?;
        let gone = fields.listed.remove(at);
        fields.removed.push(gone);
        self.keep_fields(fields)
    }

    /// Write `fields` into `library.toml`, what else is in it kept, and
    /// have them from here on.
    pub(super) fn keep_fields(&mut self, fields: Fields) -> Result<(), String> {
        self.writable()?;
        let p = self.root.join(LIBRARY_FILE);
        let said = |e: String| format!("{}: {e}", p.display());
        let text = fs::read_to_string(&p).map_err(|e| said(e.to_string()))?;
        let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| said(format!("{e}")))?;
        let array = |names: &[String]| toml_edit::value(names.iter().collect::<toml_edit::Array>());
        doc["fields"] = array(&fields.listed);
        doc["removed_fields"] = array(&fields.removed);
        let now = doc.to_string();
        if now != text {
            write_atomic(&p, now.as_bytes())?;
        }
        self.fields = fields;
        Ok(())
    }
}

impl Field {
    /// Whether anything is written in it.
    pub fn is_filled(&self) -> bool {
        !self.value.trim().is_empty()
    }
}

impl Watch {
    /// What is filled in for the field `name`: more than one value where
    /// an earlier version gave the watch the field twice.
    pub fn field_values<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        (self.fields.iter())
            .filter(move |f| f.is_filled() && same_field(&f.label, name))
            .map(|f| f.value.as_str())
    }

    /// Put `value` in the field `name` in place of `was`, one of its
    /// [`Watch::field_values`], or empty where it had none. A value of
    /// nothing takes the field off the watch.
    pub fn fill_field(&mut self, name: &str, was: &str, value: &str) -> Result<(), String> {
        let named = |f: &Field| same_field(&f.label, name);
        let at = (self.fields.iter()).position(|f| named(f) && f.value == was);
        let at = at.or_else(|| self.fields.iter().position(named));
        match at {
            Some(i) if value.trim().is_empty() => {
                self.fields.remove(i);
            }
            Some(i) => self.fields[i].value = value.to_string(),
            None if value.trim().is_empty() => {}
            None if name.trim().is_empty() => return Err("a field needs a label".into()),
            None => self.fields.push(Field {
                label: name.trim().to_string(),
                kind: FieldKind::Text,
                value: value.to_string(),
            }),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::scratch;
    use super::*;

    fn filled(name: &str, fields: &[(&str, &str)]) -> Watch {
        let mut w = Watch::new(name);
        w.fields = (fields.iter())
            .map(|(label, value)| Field {
                label: label.to_string(),
                kind: FieldKind::Text,
                value: value.to_string(),
            })
            .collect();
        w
    }

    /// A library of an earlier version, which keeps only its format: every
    /// value filled in has its field in the list, once whatever its
    /// capitals, and an empty one has none. Opening it writes nothing.
    #[test]
    fn a_library_with_no_list_has_every_field_filled_in() {
        let root = scratch("fields-none-kept");
        let mut lib = Library::create(&root).unwrap();
        let a = [
            ("customer ", "R. Hughes"),
            ("Strap", "Oyster"),
            ("Year", " "),
        ];
        lib.add(&filled("A", &a)).unwrap();
        let b = [
            ("Work Done", "Oiled"),
            ("Owner", "Me"),
            ("strap", "Jubilee"),
        ];
        lib.add(&filled("B", &b)).unwrap();
        let want = [
            "Customer",
            "Job Number",
            "Serial Number",
            "Owner",
            "Strap",
            "Work Done",
        ];
        for lib in [lib, Library::read(&root).unwrap()] {
            assert_eq!(lib.fields(), want);
        }
        let file = fs::read_to_string(root.join(LIBRARY_FILE)).unwrap();
        assert_eq!(file, "format = 1\n");
        let _ = fs::remove_dir_all(&root);
    }

    /// A field removed goes from the list and nothing from any watch; it
    /// stays out when read again, and is back with its values once added.
    #[test]
    fn a_removed_fields_values_are_kept_and_come_back() {
        let root = scratch("fields-removed");
        let mut lib = Library::create(&root).unwrap();
        let dir = lib.add(&filled("A", &[("Customer", "R. Hughes")])).unwrap();
        lib.remove_field("customer").unwrap();
        drop(lib);
        let mut lib = Library::open(&root).unwrap();
        assert_eq!(lib.fields(), ["Job Number", "Serial Number"]);
        assert!(lib.fields_to_suggest().any(|s| s == "Customer"));
        let kept = Watch::read(&dir).unwrap();
        assert_eq!(
            kept.field_values("Customer").collect::<Vec<_>>(),
            ["R. Hughes"]
        );
        assert!(lib.add_field("JOB number ").is_err());
        lib.add_field("Customer").unwrap();
        let lib = Library::read(&root).unwrap();
        assert_eq!(lib.fields(), ["Job Number", "Serial Number", "Customer"]);
        assert!(!lib.fields_to_suggest().any(|s| s == "Customer"));
        let _ = fs::remove_dir_all(&root);
    }

    /// The last value of a field emptied: the field keeps its box, also
    /// where the list had never been kept.
    #[test]
    fn a_field_emptied_stays_in_the_list() {
        let root = scratch("fields-emptied");
        let mut lib = Library::create(&root).unwrap();
        lib.add(&filled("A", &[("Owner", "Me")])).unwrap();
        let mut w = lib.watches[0].watch.clone();
        w.fill_field("Owner", "Me", " ").unwrap();
        lib.update(&w).unwrap();
        assert!(lib.watches[0].watch.fields.is_empty());
        let lib = Library::read(&root).unwrap();
        assert!(lib.fields().iter().any(|f| f == "Owner"));
        let _ = fs::remove_dir_all(&root);
    }

    /// The list is written beside whatever else `library.toml` holds, and
    /// one edited into something that isn't a list stops nothing.
    #[test]
    fn the_file_keeps_what_else_it_holds() {
        let root = scratch("fields-file");
        drop(Library::create(&root).unwrap());
        let p = root.join(LIBRARY_FILE);
        fs::write(&p, "# mine\nformat = 1\nlater = 'x'\nfields = 7\n").unwrap();
        let mut lib = Library::open(&root).unwrap();
        assert_eq!(lib.fields(), FIRST_FIELDS);
        lib.add_field("Strap").unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(
            text.starts_with("# mine\nformat = 1\nlater = 'x'\n"),
            "{text}"
        );
        assert_eq!(Library::read(&root).unwrap().fields()[3], "Strap");
        let _ = fs::remove_dir_all(&root);
    }

    /// An earlier version could give a watch one field twice, and one with
    /// no label: each value is changed or taken off by itself, its kind kept.
    #[test]
    fn each_of_two_values_is_changed_alone() {
        let mut w = filled(
            "A",
            &[("Customer", "One"), ("customer", "Two"), ("", "Three")],
        );
        w.fields[1].kind = FieldKind::Number;
        w.fill_field("Customer", "Two", "2").unwrap();
        assert_eq!(w.field_values("Customer").collect::<Vec<_>>(), ["One", "2"]);
        assert_eq!(w.fields[1].kind, FieldKind::Number);
        w.fill_field("Customer", "One", "").unwrap();
        w.fill_field("", "Three", "").unwrap();
        assert_eq!(w.fields.len(), 1);
        w.fill_field("Owner", "", "Me").unwrap();
        assert_eq!(w.field_values("owner").collect::<Vec<_>>(), ["Me"]);
        assert!(w.fill_field(" ", "", "x").is_err());
    }
}
