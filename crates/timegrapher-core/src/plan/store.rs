//! Where plans and their runs are kept.
//!
//! **Plans** are app-wide: one file, `plans.json` in the settings folder
//! (beside `stands.json` and `clocks.json`), read whole and replaced
//! whole. A change is read, made and written under the store's lock, and
//! written to a new file that then moves over the old one, so a reader
//! never sees half of it and two changes at once both keep.
//!
//! **Runs** belong to the watch they ran on: one file per run in the
//! watch's folder, `plan-runs/<id>.json`, made new (never over another
//! run's file) when the run starts, then changed as each step begins and
//! ends, under its own lock and written whole the same way.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Plan, Run};
use crate::session::Position;

/// The plan store's schema name.
pub(crate) const SCHEMA: &str = "timegrapher.plans/1";

/// The plan store's file name in the settings folder.
pub(crate) const STORE_FILE: &str = "plans.json";

/// A run file's schema name.
pub(crate) const RUN_SCHEMA: &str = "timegrapher.plan-run/1";

/// The folder in a watch's folder that holds its runs.
pub const RUNS: &str = "plan-runs";

/// Every plan kept, in the order the Plan menu lists them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanStore {
    pub(crate) schema: String,
    #[serde(default)]
    pub plans: Vec<Plan>,
}

impl Default for PlanStore {
    fn default() -> Self {
        PlanStore {
            schema: SCHEMA.to_string(),
            plans: Vec::new(),
        }
    }
}

/// Where the user's plans live: the settings folder core's clock store
/// uses ([`crate::clockstore::config_dir`]).
pub fn path() -> Option<PathBuf> {
    crate::clockstore::config_dir().map(|d| d.join(STORE_FILE))
}

/// The same name, for two plan names: case and the spaces round it
/// don't make another plan.
pub fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl PlanStore {
    /// The store file `p`; empty if it does not exist.
    pub fn load_from(p: &Path) -> Result<PlanStore, String> {
        let text = match fs::read_to_string(p) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(PlanStore::default()),
            Err(e) => return Err(format!("{}: {e}", p.display())),
        };
        let store: PlanStore =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        store.check().map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(store)
    }

    /// The store file `p` as the app opens it: a step kept before #3705
    /// is given `list`, the positions the Positions Test holds, and
    /// written so, once ([`Plan::fill_positions`]). Where it can't be
    /// written the plans still open with them, and the next change made
    /// through [`PlanStore::update_filled`] writes them.
    pub fn open_at(p: &Path, list: &[Position]) -> Result<PlanStore, String> {
        let mut s = PlanStore::load_from(p)?;
        if !s.fill_positions(list) {
            return Ok(s);
        }
        let written = PlanStore::update_filled(p, list, |_| Ok(()));
        Ok(written.map_or(s, |(_, written)| written))
    }

    /// [`Plan::fill_positions`] on every plan; whether any step took them.
    fn fill_positions(&mut self, list: &[Position]) -> bool {
        let mut any = false;
        for plan in &mut self.plans {
            any |= plan.fill_positions(list);
        }
        any
    }

    /// [`PlanStore::update_at`] of plans opened with `list`
    /// ([`PlanStore::open_at`]): a step the opening couldn't write takes
    /// its positions first, so none is put back without them (Felix 89 on
    /// #3765).
    pub fn update_filled<T>(
        p: &Path,
        list: &[Position],
        change: impl FnOnce(&mut PlanStore) -> Result<T, String>,
    ) -> Result<(T, PlanStore), String> {
        PlanStore::update_at(p, |s| {
            s.fill_positions(list);
            change(s)
        })
    }

    /// Change the store file `p` under its lock: read, changed by
    /// `change`, checked and written back whole. An error from `change` or
    /// the check leaves the file as it was. Gives `change`'s result and the
    /// store as written.
    pub fn update_at<T>(
        p: &Path,
        change: impl FnOnce(&mut PlanStore) -> Result<T, String>,
    ) -> Result<(T, PlanStore), String> {
        let _lock = crate::temp_lock::file("plans", p)?;
        let mut s = PlanStore::load_from(p)?;
        let t = change(&mut s)?;
        s.check()?;
        crate::library::write_atomic(p, &json_bytes(&s)?)?;
        Ok((t, s))
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!("schema \"{}\", expected \"{SCHEMA}\"", self.schema));
        }
        for (i, plan) in self.plans.iter().enumerate() {
            plan.check()?;
            if self.plans[..i]
                .iter()
                .any(|o| same_name(&o.name, &plan.name))
            {
                return Err(format!("two plans are called \"{}\"", plan.name.trim()));
            }
        }
        Ok(())
    }

    /// The plan called `name`, if any.
    pub fn get(&self, name: &str) -> Option<&Plan> {
        self.plans.iter().find(|p| same_name(&p.name, name))
    }

    /// Keep `plan` in place of the plan called `was` (the name
    /// it had when its card was last drawn; none for a new plan), or at the end.
    /// Another plan of its name is refused, never replaced.
    pub fn save(&mut self, plan: Plan, was: Option<&str>) -> Result<(), String> {
        let at = was.and_then(|w| self.plans.iter().position(|p| same_name(&p.name, w)));
        let clash = self
            .plans
            .iter()
            .enumerate()
            .any(|(i, p)| Some(i) != at && same_name(&p.name, &plan.name));
        if clash {
            return Err(format!(
                "A plan called \"{}\" is already kept",
                plan.name.trim()
            ));
        }
        match at {
            Some(i) => self.plans[i] = plan,
            None => self.plans.push(plan),
        }
        Ok(())
    }

    /// A name no plan kept has: `base`, else "`base` 2", "`base` 3"…
    pub fn free_name(&self, base: &str) -> String {
        let base = base.trim();
        (1..)
            .map(|n| match n {
                1 => base.to_string(),
                _ => format!("{base} {n}"),
            })
            .find(|c| self.get(c).is_none())
            .unwrap_or_default()
    }

    /// Duplicate: a copy of the plan called `name`, named as
    /// [`super::words::copy_name`] names it, kept just after it; the
    /// copy's name, or none where there is no such plan.
    pub fn duplicate(&mut self, name: &str) -> Option<String> {
        let at = self.plans.iter().position(|p| same_name(&p.name, name))?;
        let mut copy = self.plans[at].clone();
        copy.name = self.free_name(&super::words::copy_name(&copy.name));
        let named = copy.name.clone();
        self.plans.insert(at + 1, copy);
        Some(named)
    }

    /// Forget the plan called `name`; whether there was one. Its runs stay
    /// with their watches, each with its own copy of the plan.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.plans.len();
        self.plans.retain(|p| !same_name(&p.name, name));
        self.plans.len() != before
    }
}

fn json_bytes<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    Ok((serde_json::to_string_pretty(v).map_err(|e| e.to_string())? + "\n").into_bytes())
}

/// Whether `id` is a run's id as [`new_run_id`] makes them: 16 hex
/// digits. A take's `plan_run` comes from a file a user can edit, so an
/// id is checked before it is made into a path (Felix 41 on #3068).
pub(crate) fn is_run_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The file of the run `id` in the watch folder `watch_dir`; refused for
/// an id that isn't one ([`is_run_id`]), so no path leaves `plan-runs/`.
pub fn run_path(watch_dir: &Path, id: &str) -> Result<PathBuf, String> {
    if !is_run_id(id) {
        return Err(format!("\"{id}\" is not a plan run's id"));
    }
    Ok(watch_dir.join(RUNS).join(format!("{id}.json")))
}

/// A new id for a run: random, as a watch's.
pub fn new_run_id() -> String {
    crate::library::new_id()
}

/// Keep the new run `run` in the watch folder `watch_dir`, as a file
/// made new: a run file already there of its id is refused, never
/// written over. It is written whole to a part file of its own first,
/// then, under the run file's lock, moved in under its name only if none
/// is there, so a power cut part way never leaves a part file under the
/// run's name (Felix 41 on #3068). A rename, not a link, so a Watches
/// folder on a drive without hard links (FAT, exFAT) takes it too (Felix
/// 46 on #3095). Gives the file's path.
pub fn create_run(watch_dir: &Path, run: &Run) -> Result<PathBuf, String> {
    run.check()?;
    let p = run_path(watch_dir, &run.id)?;
    let failed = |e: std::io::Error| format!("{}: {e}", p.display());
    crate::library::make_dir_in_place(&watch_dir.join(RUNS)).map_err(failed)?;
    let part = watch_dir.join(RUNS).join(format!(".{}.json.part", run.id));
    let bytes = json_bytes(run)?;
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .and_then(|mut f| f.write_all(&bytes).and_then(|()| f.sync_all()));
    let moved = written.map_err(failed).and_then(|()| {
        let _lock = crate::temp_lock::file("plan-run", &p)?;
        if fs::symlink_metadata(&p).is_ok() {
            return Err(format!("{}: a run of this id is kept already", p.display()));
        }
        crate::recorder::rename_settled(&part, &p).map_err(failed)
    });
    // The part file goes whichever way it went.
    let _ = fs::remove_file(&part);
    moved?;
    Ok(p)
}

/// The run file `p`.
pub fn load_run(p: &Path) -> Result<Run, String> {
    let text = fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let run: Run = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
    run.check().map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(run)
}

/// The runs kept in the watch folder `watch_dir`, by id. A run file that
/// can't be read is left out, never an error: its takes are then listed
/// on their own (Felix 41 on #3068), as a take that names a run this
/// folder lacks is. Part files (named with a leading dot) are skipped.
pub fn load_runs(watch_dir: &Path) -> Vec<Run> {
    let mut runs: Vec<Run> = fs::read_dir(watch_dir.join(RUNS))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(".json")?;
            // Only a file named for its run: a copy under another name
            // would group the same takes twice.
            let p = run_path(watch_dir, id).ok()?;
            load_run(&p).ok().filter(|r| r.id == id)
        })
        .collect();
    runs.sort_by(|a, b| a.id.cmp(&b.id));
    runs
}

/// Change the run file `p` under its lock: read, changed by `change`,
/// checked and written back whole; an error leaves it as it was. Gives
/// the run as written.
pub fn update_run(
    p: &Path,
    change: impl FnOnce(&mut Run) -> Result<(), String>,
) -> Result<Run, String> {
    // Its lock would make its folder again, gone with its watch (#3989).
    load_run(p)?;
    let _lock = crate::temp_lock::file("plan-run", p)?;
    let mut run = load_run(p)?;
    let id = run.id.clone();
    change(&mut run)?;
    if run.id != id {
        return Err("a run keeps its id".into());
    }
    run.check()?;
    crate::library::write_atomic(p, &json_bytes(&run)?)?;
    Ok(run)
}
