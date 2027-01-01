//! `timegrapher watches new|edit|add-take|move-take|note|keep-analysis-only|
//! delete-take|add-photos|delete-photo`: the changes the app's Watches
//! view makes, from the command line, each by the same function of core's
//! `library` (`analysis_take` for Keep Analysis Only, `take_note` for a
//! take's note) the app calls.
//!
//! Each takes the library's lock, as the app does, so it is refused while
//! a copy of the app has the library open: two programs never write the
//! same watch at once. `add-take` alone works while the app is open
//! ([`Library::open_to_add`]): the take is put together beside its place
//! and moved in whole, a new folder nothing else writes, and the app lists
//! it the next time it reads the library (at its start, when its window
//! comes back to the front, or after its own next save).

use crate::output;
use clap::Subcommand;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use timegrapher_core::analysis_take;
use timegrapher_core::calibre_store::{self, UserCalibres};
use timegrapher_core::library::{self, FromCalibre, Library, Watch, WatchEntry};
use timegrapher_core::take;

/// The changes, as subcommands of `watches`.
#[derive(Subcommand)]
pub enum Change {
    /// Add a watch: its folder in the library, with its details. Only the
    /// name is needed. The first watch makes the library, in a folder
    /// that is missing or empty, as in the app. A calibre from the table gives the lift angle and
    /// beat rate it has, as in the app.
    New {
        /// The watch's name.
        name: String,
        #[command(flatten)]
        details: Details,
    },
    /// Change a watch's details (found by its name, ignoring case). Only
    /// what is given changes; its folder keeps its name.
    Edit {
        /// The watch to change, by its name.
        name: String,
        /// A new name for the watch.
        #[arg(long)]
        rename: Option<String>,
        #[command(flatten)]
        details: Details,
        /// Remove a field the watch was given (repeatable).
        #[arg(long = "remove-field", value_name = "LABEL")]
        remove_field: Vec<String>,
    },
    /// Add a take folder from outside the library to a watch: copied (the
    /// original stays), or moved with --move. Put together beside its
    /// place and moved in whole, so a copy cut short is never a take.
    /// Works while the app is open; the app lists it the next time it
    /// reads the library.
    AddTake {
        /// The watch, by its name.
        watch: String,
        /// The take folder: a session.toml or session.json, with its sound.
        folder: PathBuf,
        /// Move the folder in rather than copying it.
        #[arg(long = "move")]
        move_it: bool,
    },
    /// Move a take of the library (its folder, as `watches show` gives it)
    /// to another watch; a take in Unsorted is filed under the watch so.
    /// The take is read from then on with the watch's name, calibre, lift
    /// angle and beat rate, as the app's move gives it. One begun with no
    /// watch, and no wind of its own, takes its hours since the watch's
    /// full wind.
    MoveTake {
        /// The take's folder, as `watches show` gives it.
        take: PathBuf,
        /// The watch it goes to, by its name.
        #[arg(long)]
        to: String,
    },
    /// Write a note of your own on a take of the library (its folder, as
    /// `watches show` gives it), kept in its session file, as Note… does
    /// in the app. Without TEXT, the take's note is removed.
    Note {
        /// The take's folder, as `watches show` gives it.
        take: PathBuf,
        /// The note, as typed; left out or empty, the note is removed.
        text: Option<String>,
    },
    /// Read a take's sound once more, keep its analysis, check it reads
    /// back, and only then delete the sound, keeping every other file in
    /// the take. Takes about as long as reading the take twice.
    KeepAnalysisOnly {
        /// The take's folder, as `watches show` gives it.
        take: PathBuf,
    },
    /// Delete a take of the library and everything in it. It can't be
    /// undone, so --yes is required.
    DeleteTake {
        /// The take's folder, as `watches show` gives it.
        take: PathBuf,
        #[arg(long)]
        yes: bool,
    },
    /// Copy photos (JPEG, PNG, HEIC or TIFF) into a watch's photos.
    AddPhotos {
        /// The watch, by its name.
        watch: String,
        /// The photos to copy.
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
    /// Delete one of a watch's photos (its file, as in the watch's
    /// photos folder). It can't be undone, so --yes is required.
    DeletePhoto {
        /// The photo's file, as in the watch's photos folder.
        photo: PathBuf,
        #[arg(long)]
        yes: bool,
    },
}

/// A watch's details, for `new` and `edit`.
#[derive(clap::Args)]
pub struct Details {
    /// The movement, from the calibre table (`timegrapher calibres
    /// --search`); for `edit`, "" removes it.
    #[arg(long)]
    calibre: Option<String>,
    /// Beat rate in beats per hour, where the calibre gives none.
    #[arg(long, value_parser = crate::parse_bph)]
    bph: Option<u32>,
    /// Lift angle in degrees, where the calibre gives none.
    #[arg(long, value_parser = crate::parse_lift)]
    lift: Option<f64>,
    /// Notes, as typed; for `edit`, "" removes them.
    #[arg(long)]
    notes: Option<String>,
    /// A field of the watch's, as LABEL=VALUE (repeatable). Every watch
    /// has the same fields: a label not among them yet (Settings > General
    /// in the app) joins them.
    #[arg(long = "field", value_name = "LABEL=VALUE", value_parser = parse_field)]
    fields: Vec<String>,
}

/// A `--field` LABEL=VALUE, checked as core's `Watch::set_field` takes
/// it, so a bad one exits 2 (#2574).
fn parse_field(text: &str) -> Result<String, String> {
    let (label, value) = text.split_once('=').ok_or("give it as LABEL=VALUE")?;
    Watch::new("").set_field(label, value)?;
    Ok(text.to_string())
}

/// The library's folder: `library`, or `~/Timegrapher Data`, absolute,
/// so every folder said is one to pass on.
fn root(library: Option<&Path>) -> Result<PathBuf, String> {
    let root = library
        .map(Path::to_path_buf)
        .or_else(library::default_location)
        .ok_or("there is no home folder: give the library with --library")?;
    Ok(std::path::absolute(&root).unwrap_or(root))
}

/// The library at [`root`], with its lock unless `to_add`.
fn open(library: Option<&Path>, to_add: bool) -> Result<Library, String> {
    let root = root(library)?;
    if !Library::is_library(&root) {
        return Err(format!(
            "{} is not an Open Timegrapher library (it has no {}); the app makes one with its \
             first watch, and --library names one elsewhere",
            root.display(),
            library::LIBRARY_FILE
        ));
    }
    let lib = if to_add {
        Library::open_to_add(&root)?
    } else {
        Library::open(&root)?
    };
    locked(lib, to_add)
}

/// `lib`, unless it couldn't be locked where a change needs the lock.
fn locked(lib: Library, to_add: bool) -> Result<Library, String> {
    match &lib.read_only {
        Some(why) if !to_add => Err(format!(
            "{why}. Close the app and run this again; `watches add-take` works while it is open"
        )),
        _ => Ok(lib),
    }
}

/// `p` absolute, as the library's own folders are, to find it among them.
fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

pub(crate) fn user_calibres() -> Result<UserCalibres, String> {
    match calibre_store::default_path() {
        Some(p) => UserCalibres::load(&p),
        None => Ok(UserCalibres::default()),
    }
}

/// What the calibre `name` gives, from the table and the user's calibres:
/// nothing for no calibre, or one not found.
fn given_by(name: Option<&str>) -> Result<FromCalibre, String> {
    Ok(match name {
        Some(n) => take::calibre_named(n, &user_calibres()?)
            .map(|c| FromCalibre::of(&c))
            .unwrap_or_default(),
        None => FromCalibre::default(),
    })
}

/// `d` applied to `w`: the calibre first, as the app's form takes it, its
/// lift angle and beat rate then the calibre's where it gives them.
fn apply(w: &mut Watch, d: &Details) -> Result<(), String> {
    if let Some(name) = d.calibre.as_deref() {
        // What the calibre being replaced gave, to go with it (#1877).
        let was = given_by(w.calibre.as_deref())?;
        if name.trim().is_empty() {
            w.pick_calibre("", FromCalibre::default(), was);
        } else {
            let c = take::calibre_typed(name, &user_calibres()?)?.ok_or_else(|| {
                format!(
                    "\"{}\" is not in the calibre table: `timegrapher calibres --search` finds \
                     its name there",
                    name.trim()
                )
            })?;
            w.pick_calibre(&c.name, FromCalibre::of(&c), was);
        }
    }
    let given = given_by(w.calibre.as_deref())?;
    // Core says why; the flag to leave out is the command line's.
    if let Some(b) = d.bph {
        w.set_bph(Some(b), given)
            .map_err(|e| format!("{e}, or leave out --bph"))?;
    }
    if let Some(l) = d.lift {
        w.set_lift(l, given)
            .map_err(|e| format!("{e}, or leave out --lift"))?;
    }
    if let Some(n) = &d.notes {
        w.notes = (!n.is_empty()).then(|| n.clone());
    }
    for f in &d.fields {
        let (label, value) = f
            .split_once('=')
            .ok_or_else(|| format!("--field {f}: give it as LABEL=VALUE"))?;
        w.set_field(label, value)?;
    }
    Ok(())
}

/// What a change did, printed as text or as `timegrapher.watches-change/1`.
struct Done {
    action: &'static str,
    /// The watch changed or added to, after the change.
    watch: Option<Value>,
    /// The take's folder after the change (gone, for `delete-take`).
    take: Option<PathBuf>,
    photos: Vec<PathBuf>,
    /// Said where the change is made but something was left behind.
    left: Option<String>,
    /// For `move-take`: whether what the take is read with changed, the
    /// watch's settings written into it (core `library::file_take_under`);
    /// `None` for the other changes, and where they couldn't be written.
    settings_changed: Option<bool>,
    text: String,
}

fn watch_json(e: &WatchEntry) -> Value {
    json!({
        "id": e.watch.id,
        "name": e.watch.name,
        "folder": e.dir.display().to_string(),
    })
}

/// The watch of id `id` as the library now reads it.
fn watch_now(lib: &Library, id: &str) -> Option<Value> {
    lib.watches
        .iter()
        .find(|w| w.watch.id == id)
        .map(watch_json)
}

pub fn run(c: &Change, library: Option<&Path>, json: bool) -> Result<(), String> {
    let done = change(c, library)?;
    if let Some(why) = &done.left {
        eprintln!("{why}");
    }
    if !json {
        println!("{}", done.text);
        return Ok(());
    }
    let input = json!({ "library": library.map(|l| l.display().to_string()) });
    let body = json!({
        "action": done.action,
        "watch": done.watch,
        "take": done.take.map(|t| t.display().to_string()),
        "photos": done.photos.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
        "left": done.left,
        "settings_changed": done.settings_changed,
        "caveats": [],
    });
    output::print("watches-change", input, &body)
}

fn change(c: &Change, library: Option<&Path>) -> Result<Done, String> {
    match c {
        Change::New { name, details } => new(library, name, details),
        Change::Edit {
            name,
            rename,
            details,
            remove_field,
        } => edit(library, name, rename.as_deref(), details, remove_field),
        Change::AddTake {
            watch,
            folder,
            move_it,
        } => add_take(library, watch, folder, *move_it),
        Change::MoveTake { take, to } => move_take(library, take, to),
        Change::Note { take, text } => note(library, take, text.as_deref()),
        Change::KeepAnalysisOnly { take } => keep_analysis_only(library, take),
        Change::DeleteTake { take, yes } => delete_take(library, take, *yes),
        Change::AddPhotos { watch, files } => add_photos(library, watch, files),
        Change::DeletePhoto { photo, yes } => delete_photo(library, photo, *yes),
    }
}

fn done(action: &'static str, text: String) -> Done {
    Done {
        action,
        watch: None,
        take: None,
        photos: Vec::new(),
        left: None,
        settings_changed: None,
        text,
    }
}

/// Each `--field` of `d` in the fields every watch has: one filled in
/// joined them as the watch was written, unless it had been removed.
fn list_fields(lib: &mut Library, d: &Details) -> Result<(), String> {
    for (label, value) in d.fields.iter().filter_map(|f| f.split_once('=')) {
        if !value.trim().is_empty() && !lib.fields().iter().any(|f| library::same_field(f, label)) {
            lib.add_field(label)?;
        }
    }
    Ok(())
}

fn new(library: Option<&Path>, name: &str, d: &Details) -> Result<Done, String> {
    let mut lib = locked(Library::open_or_create(&root(library)?)?, false)?;
    let mut w = Watch::new(name);
    apply(&mut w, d)?;
    let dir = lib.add(&w)?;
    list_fields(&mut lib, d)?;
    Ok(Done {
        watch: watch_now(&lib, &w.id),
        ..done("new", format!("added \"{}\" in {}", w.name, dir.display()))
    })
}

fn edit(
    library: Option<&Path>,
    name: &str,
    rename: Option<&str>,
    d: &Details,
    remove: &[String],
) -> Result<Done, String> {
    let mut lib = open(library, false)?;
    let mut w = lib.named(name)?.watch.clone();
    if let Some(n) = rename {
        w.name = n.trim().to_string();
    }
    for label in remove {
        w.remove_field(label)?;
    }
    apply(&mut w, d)?;
    lib.update(&w)?;
    list_fields(&mut lib, d)?;
    Ok(Done {
        watch: watch_now(&lib, &w.id),
        ..done("edit", format!("saved \"{}\"", w.name))
    })
}

fn add_take(
    library: Option<&Path>,
    name: &str,
    from: &Path,
    move_it: bool,
) -> Result<Done, String> {
    let mut lib = open(library, true)?;
    let w = lib.named(name)?.watch.clone();
    let id = w.id.clone();
    // Read before the take goes in, so a calibre file that can't be read
    // refuses it.
    let user = user_calibres()?;
    let (to, mut left) = lib.add_take(&absolute(from), &id, !move_it)?;
    // What is said of a move whose original stayed, whole or in part (#4536).
    let how = if move_it && left.is_none() {
        "moved"
    } else {
        "copied"
    };
    // As the app's add (#4398, #4647).
    if library::added_takes_settings(&to, &w, &user) {
        if let Err(e) = library::file_take_under(&to, None, &w, &user) {
            left.get_or_insert(format!(
                "{} is in {name} now, but its session file couldn't be written: {e}",
                to.display()
            ));
        }
    }
    Ok(Done {
        watch: watch_now(&lib, &id),
        take: Some(to.clone()),
        left,
        ..done("add-take", format!("{how} into {}", to.display()))
    })
}

fn move_take(library: Option<&Path>, take: &Path, to: &str) -> Result<Done, String> {
    let mut lib = open(library, false)?;
    let w = lib.named(to)?.watch.clone();
    // Read before the move, so a calibre file that can't be read refuses it.
    let user = user_calibres()?;
    let take = absolute(take);
    let from = lib.watch_left(&take).map(|f| f.watch.clone());
    let moved = lib.move_take(&take, &w.id)?;
    // What it is read with from now on, as the app's move writes it (#2453).
    let (settings_changed, left) = match library::file_take_under(&moved, from.as_ref(), &w, &user)
    {
        Ok(changed) => (Some(changed), None),
        Err(e) => (
            None,
            Some(format!(
                "{} is in {} now, but its session file still says what it was recorded \
                 with: {e}",
                moved.display(),
                w.name
            )),
        ),
    };
    let text = match settings_changed {
        Some(true) => format!(
            "moved to {}, read now with {}'s settings",
            moved.display(),
            w.name
        ),
        _ => format!("moved to {}", moved.display()),
    };
    Ok(Done {
        watch: watch_now(&lib, &w.id),
        take: Some(moved.clone()),
        left,
        settings_changed,
        ..done("move-take", text)
    })
}

/// A take of the library, where this copy may change it and nothing is
/// recording into it (core [`Library::take_in_library`]): `Err` naming it
/// otherwise, before anything is read. `None` for a take in Unsorted.
fn take_of(lib: &Library, take: &Path) -> Result<Option<Value>, String> {
    lib.take_in_library(take)?;
    Ok(lib.watch_of(take).map(watch_json))
}

/// `note`: the take's note written, or removed, through core
/// ([`timegrapher_core::take_note::set_take_notes`]), as the app's Note…
/// writes it.
fn note(library: Option<&Path>, take: &Path, text: Option<&str>) -> Result<Done, String> {
    let lib = open(library, false)?;
    let take = absolute(take);
    let watch = take_of(&lib, &take)?;
    let text = text.unwrap_or_default();
    timegrapher_core::take_note::set_take_notes(&take, text)?;
    let said = if text.trim().is_empty() {
        format!("removed the note on {}", take.display())
    } else {
        format!("saved the note on {}", take.display())
    };
    Ok(Done {
        watch,
        take: Some(take),
        ..done("note", said)
    })
}

fn keep_analysis_only(library: Option<&Path>, take: &Path) -> Result<Done, String> {
    let mut lib = open(library, false)?;
    let take = absolute(take);
    let watch = take_of(&lib, &take)?;
    let unchanged = |e| format!("the sound couldn't be removed, so nothing was changed: {e}");
    let plan = analysis_take::plan_keep(&take, &user_calibres()?).map_err(unchanged)?;
    let before = library::folder_bytes(&take);
    eprintln!(
        "reading {} ({:.0} s of sound, read twice)",
        take.display(),
        plan.total_s
    );
    let kept =
        analysis_take::write_kept(&take, &plan, output::software(), |_| {}).map_err(unchanged)?;
    let left = lib.put_kept(&take, &kept, &plan.stamp)?;
    let after = library::folder_bytes(&take);
    Ok(Done {
        watch,
        take: Some(take.clone()),
        left,
        ..done(
            "keep-analysis-only",
            format!(
                "kept the analysis of {}: {} (was {})",
                take.display(),
                library::size_text(after),
                library::size_text(before)
            ),
        )
    })
}

fn delete_take(library: Option<&Path>, take: &Path, yes: bool) -> Result<Done, String> {
    if !yes {
        return Err("deleting a take can't be undone: add --yes to delete it".into());
    }
    let mut lib = open(library, false)?;
    let take = absolute(take);
    let watch = take_of(&lib, &take)?;
    lib.delete_take(&take)?;
    Ok(Done {
        watch,
        take: Some(take.clone()),
        ..done("delete-take", format!("deleted {}", take.display()))
    })
}

fn add_photos(library: Option<&Path>, name: &str, files: &[PathBuf]) -> Result<Done, String> {
    let mut lib = open(library, false)?;
    let id = lib.named(name)?.watch.id.clone();
    let files: Vec<PathBuf> = files.iter().map(|f| absolute(f)).collect();
    let added = lib.add_photos(&id, &files)?;
    Ok(Done {
        watch: watch_now(&lib, &id),
        photos: added.clone(),
        ..done(
            "add-photos",
            added
                .iter()
                .map(|p| format!("added {}", p.display()))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    })
}

fn delete_photo(library: Option<&Path>, photo: &Path, yes: bool) -> Result<Done, String> {
    if !yes {
        return Err("deleting a photo can't be undone: add --yes to delete it".into());
    }
    let mut lib = open(library, false)?;
    let photo = absolute(photo);
    let watch = lib
        .watches
        .iter()
        .find(|w| w.photos.contains(&photo))
        .map(watch_json);
    lib.delete_photo(&photo)?;
    Ok(Done {
        watch,
        photos: vec![photo.clone()],
        ..done("delete-photo", format!("deleted {}", photo.display()))
    })
}
