//! A plan's last complete streamed copy is also its restart point (#3062).
//! Growing its WAV in place before installing the next checkpoint would
//! spoil the last good copy if the save failed. Instead, grow the previous
//! save's private backup of this hour and install it with the other files.
//! After the first two saves this writes only the last two increments.

use super::*;
use crate::plan::PlanLink;
use std::ffi::{OsStr, OsString};
use std::sync::{Arc, Mutex};

/// The lock stays beside the take through the last pending save, even if
/// its recorder goes first.
#[derive(Debug, Clone)]
pub(super) struct Claim {
    pub(super) dir: PathBuf,
    pub(super) link: PlanLink,
    _lock: Arc<File>,
    resumed: bool,
    state: Arc<Mutex<CopyState>>,
}

#[derive(Default, Debug)]
struct CopyState {
    folder: Option<fs::Metadata>,
    sound: Vec<OsString>,
    spare: Option<Spare>,
}

/// Keep the previous hour only until the next save or recorder drop.
/// The private staging folder still belongs to that update.
#[derive(Debug)]
struct Spare {
    update: SaveUpdate,
    name: OsString,
    len: u64,
}

impl Claim {
    pub(super) fn is_at(&self, dir: &Path) -> bool {
        self.dir == dir
    }

    pub(super) fn take(dir: &Path, link: PlanLink, resumed: bool) -> io::Result<Self> {
        let path = lock_path(dir);
        let file = match File::create_new(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                regular_file(&path)?;
                File::options().write(true).open(&path)?
            }
            Err(e) => return Err(e),
        };
        file.try_lock().map_err(io::Error::from)?;
        let folder = match fs::symlink_metadata(dir) {
            Ok(m) if m.is_dir() => Some(m),
            Err(e) if e.kind() == io::ErrorKind::NotFound && !resumed => None,
            _ => return Err(io::Error::other("the plan's take needs its own folder")),
        };
        Ok(Self {
            dir: dir.into(),
            link,
            resumed,
            _lock: Arc::new(file),
            state: Arc::new(Mutex::new(CopyState {
                folder,
                ..Default::default()
            })),
        })
    }

    pub(super) fn remember_segments(&self, segments: &[String]) {
        self.state.lock().unwrap().sound = segments.iter().map(OsString::from).collect();
    }

    /// A save queued on another thread can outlive the bench. Check the
    /// destination again before staging, and reserve new names exclusively
    /// at installation even if the folder changes during the save.
    pub(super) fn prepare(&self, update: &mut SaveUpdate, files: &[PendingFile]) -> io::Result<()> {
        let s = self.state.lock().unwrap();
        update.plan.folder.clone_from(&s.folder);
        update.plan.check_folder(&self.dir)?;
        if self.resumed {
            let saved = restart::Saved::read(&self.dir, &self.link)?;
            saved.check_entries(&self.dir)?;
        }
        update.plan.new = files
            .iter()
            .map(PendingFile::name)
            .filter(|n| is_sound(&n.to_string_lossy()) && !s.sound.contains(n))
            .collect();
        Ok(())
    }

    /// The old backup may have gone. In that case stage the whole hour
    /// from live storage, as for a first save.
    pub(super) fn stage_hour(&self, f: &PendingFile, staged: &Path) -> bool {
        let Some(from) = f.grow_from else {
            return false;
        };
        let Some(previous) = self.state.lock().unwrap().spare.take() else {
            return false;
        };
        let old = previous.update.backup.join(&previous.name);
        previous.name == f.name()
            && previous.len <= from
            && grow_in_place(f, previous.len, &old).unwrap_or(false)
            && fs::rename(old, staged).is_ok()
    }

    pub(super) fn saved(&self, update: SaveUpdate, files: &[PendingFile]) {
        let mut s = self.state.lock().unwrap();
        if s.folder.is_none() {
            s.folder = fs::symlink_metadata(&self.dir).ok();
        }
        s.sound = files
            .iter()
            .map(PendingFile::name)
            .filter(|n| is_sound(&n.to_string_lossy()))
            .collect();
        s.spare = files
            .iter()
            .find_map(|f| Some((f.name(), f.grow_from?)))
            .map(|(name, len)| Spare { update, name, len });
    }
}

#[derive(Debug, Default)]
pub(super) struct Destination {
    folder: Option<fs::Metadata>,
    new: Vec<OsString>,
}

impl Destination {
    pub(super) fn new_sound(&self, name: &OsStr) -> bool {
        self.new.iter().any(|n| n == name)
    }

    pub(super) fn check_folder(&self, dir: &Path) -> io::Result<()> {
        if let Some(expected) = &self.folder {
            let now = fs::symlink_metadata(dir)?;
            if !now.is_dir() || !same(expected, &now) {
                return Err(io::Error::other("the plan's take folder was replaced"));
            }
        }
        Ok(())
    }
}

pub(super) fn same_file(a: &Path, b: &Path) -> io::Result<bool> {
    Ok(same(&regular_file(a)?, &regular_file(b)?))
}

#[cfg(unix)]
fn same(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
fn same(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    a.created().is_ok_and(|t| Some(t) == b.created().ok())
}
