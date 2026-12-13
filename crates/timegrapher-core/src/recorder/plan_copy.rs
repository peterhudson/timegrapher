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
    folder: Option<Arc<File>>,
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
            Ok(m) if m.is_dir() => Some(open_folder(dir)?),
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
            s.folder = open_folder(&self.dir).ok();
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
    folder: Option<Arc<File>>,
    new: Vec<OsString>,
    /// Keep handles open through rollback, so a replacement at the
    /// same name cannot be mistaken for the file we installed.
    installed: std::collections::BTreeMap<OsString, File>,
}

impl Destination {
    pub(super) fn new_sound(&self, name: &OsStr) -> bool {
        self.new.iter().any(|n| n == name)
    }

    pub(super) fn check_folder(&self, dir: &Path) -> io::Result<()> {
        if let Some(expected) = &self.folder {
            if !same(expected, open_folder(dir)?.as_ref())? {
                return Err(io::Error::other("the plan's take folder was replaced"));
            }
        }
        Ok(())
    }

    /// Install without replacement. FAT and exFAT have no hard links.
    /// On those volumes reserve the name with create_new under the take
    /// lock, write only through that handle and keep it for rollback
    /// even when the copy itself fails.
    pub(super) fn install_sound(
        &mut self,
        name: &OsStr,
        staged: &Path,
        to: &Path,
        before: &mut impl FnMut(SaveStep, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut source = File::open(staged)?;
        let linked = before(SaveStep::Link, to).and_then(|()| fs::hard_link(staged, to));
        match linked {
            Ok(()) => {
                self.installed.insert(name.to_owned(), source);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
            Err(_) => {
                let out = File::create_new(to)?;
                let out = self.installed.entry(name.to_owned()).or_insert(out);
                let len = source.metadata()?.len();
                let head = io::copy(&mut (&mut source).take(SNAPSHOT_HEAD), out)?;
                before(SaveStep::Copy, to)?;
                if head + io::copy(&mut source, out)? != len {
                    return Err(io::Error::other("the staged hour changed during the save"));
                }
                out.sync_data()?;
            }
        }
        if !self.owns(name, to)? {
            return Err(io::Error::other("the new recording segment was replaced"));
        }
        Ok(())
    }

    pub(super) fn created(&self, name: &OsStr) -> bool {
        self.installed.contains_key(name)
    }

    pub(super) fn owns(&self, name: &OsStr, to: &Path) -> io::Result<bool> {
        let Some(held) = self.installed.get(name) else {
            return Ok(false);
        };
        match fs::symlink_metadata(to) {
            Ok(m) if m.is_file() => same(held, &File::open(to)?),
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(false),
        }
    }
}

fn open_folder(dir: &Path) -> io::Result<Arc<File>> {
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::other("the plan's take needs its own folder"));
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(dir).map(Arc::new)
}

#[cfg(unix)]
fn same(a: &File, b: &File) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let (a, b) = (a.metadata()?, b.metadata()?);
    Ok((a.dev(), a.ino()) == (b.dev(), b.ino()))
}

#[cfg(windows)]
fn same(a: &File, b: &File) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    // A file replacing another can inherit its creation time on Windows.
    let identity = |f: &File| {
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: the file keeps its handle open for the call and info is
        // a writable structure of the type required by this API.
        if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((
            info.dwVolumeSerialNumber,
            info.nFileIndexHigh,
            info.nFileIndexLow,
        ))
    };
    Ok(identity(a)? == identity(b)?)
}
