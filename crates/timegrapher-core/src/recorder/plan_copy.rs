//! A plan's last complete streamed copy is also its restart point (#3062).
//! Growing its WAV in place before installing the next checkpoint would
//! spoil the last good copy if the save failed. Instead, grow the previous
//! save's private backup of this hour and install it with the other files.
//! After the first two saves this writes only the last two increments.

use super::*;
use crate::plan::PlanLink;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::sync::atomic::{AtomicU64, Ordering};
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
    next: Arc<AtomicU64>,
    order: u64,
}

/// A successful Save As hands its lock to the recorder exactly once.
/// A SavedCopy the caller retains must not keep a finished take busy.
#[derive(Clone, Debug)]
pub(super) struct NewClaim(Arc<Mutex<Option<Claim>>>);

impl NewClaim {
    pub(super) fn new(claim: Claim) -> Self {
        Self(Arc::new(Mutex::new(Some(claim))))
    }

    pub(super) fn take(&self) -> Option<Claim> {
        self.0.lock().unwrap().take()
    }
}

#[derive(Default, Debug)]
pub(super) struct CopyState {
    folder: Option<Arc<File>>,
    files: BTreeMap<OsString, PinnedFile>,
    written: u64,
    spare: Option<Spare>,
}

/// The file the recorder actually installed or recovered. A name and
/// length alone would adopt a different WAV put at that name.
#[derive(Debug, Clone)]
struct PinnedFile {
    file: Arc<File>,
    len: u64,
    modified: SystemTime,
}

impl PinnedFile {
    fn hold(file: File) -> io::Result<Self> {
        let m = file.metadata()?;
        Ok(Self {
            file: Arc::new(file),
            len: m.len(),
            modified: m.modified()?,
        })
    }

    fn matches(&self, file: &File) -> io::Result<bool> {
        let m = file.metadata()?;
        Ok(self.len == m.len() && self.modified == m.modified()? && same(&self.file, file)?)
    }

    fn check(&self, path: &Path) -> io::Result<()> {
        regular_file(path)?;
        if self.matches(&File::open(path)?)? {
            return Ok(());
        }
        Err(io::Error::other("a saved recording file was replaced"))
    }
}

/// The copy that holds a released hour may be different from the one
/// this save updates. Keep its lock and the identities we saved with it.
#[derive(Debug, Clone)]
pub(super) struct Source {
    // A queued save holds the writer lock, a reader of a finished
    // recording keeps only the identity of the folder and its sound.
    lock: Option<Arc<File>>,
    folder: Arc<File>,
    sound: PinnedFile,
}

impl Source {
    /// A Save As made after Stop has no writer claim. A closed hour
    /// checked byte for byte there must remain the file we compared.
    pub(super) fn after_stop(dir: &Path, file: File) -> io::Result<Self> {
        Ok(Self {
            lock: None,
            folder: open_folder(dir)?,
            sound: PinnedFile::hold(file)?,
        })
    }

    pub(super) fn file(&self) -> io::Result<File> {
        self.sound.file.try_clone()
    }

    pub(super) fn check(&self, path: &Path, held: &File) -> io::Result<()> {
        if !self.sound.matches(held)? {
            return Err(io::Error::other(
                "the saved hour no longer belongs to this plan",
            ));
        }
        self.check_path(path)
    }

    pub(super) fn check_path(&self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .ok_or_else(|| io::Error::other("missing source folder"))?;
        check_folder(&self.folder, dir)?;
        self.sound.check(path)
    }
}

/// Keep the previous hour only until the next save or recorder drop.
/// The private staging folder still belongs to that update.
#[derive(Debug)]
struct Spare {
    update: SaveUpdate,
    name: OsString,
    sound: PinnedFile,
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
        let mut files = BTreeMap::new();
        if resumed {
            for name in [take::MANIFEST, take::RECORD, take::CLOCK_LOG] {
                let path = dir.join(name);
                regular_file(&path)?;
                files.insert(name.into(), PinnedFile::hold(File::open(path)?)?);
            }
        }
        Ok(Self {
            dir: dir.into(),
            link,
            resumed,
            _lock: Arc::new(file),
            next: Arc::new(AtomicU64::new(1)),
            order: 0,
            state: Arc::new(Mutex::new(CopyState {
                folder,
                files,
                ..Default::default()
            })),
        })
    }

    /// Pin each validated name before decoding it. A long take may
    /// spend minutes decoding later hours before it can be reopened.
    pub(super) fn pin_segment(&self, name: &str) -> io::Result<(u64, Source)> {
        let at = self.dir.join(name);
        regular_file(&at)?;
        let sound = PinnedFile::hold(File::open(&at)?)?;
        let len = sound.len;
        let mut state = self.state.lock().unwrap();
        state.files.insert(name.into(), sound);
        Ok((len, state.pin(&at)?))
    }

    pub(super) fn check_pinned(&self) -> io::Result<()> {
        let state = self.state.lock().unwrap();
        check_folder(
            state
                .folder
                .as_ref()
                .ok_or_else(|| io::Error::other("missing plan folder"))?,
            &self.dir,
        )?;
        for (name, sound) in &state.files {
            sound.check(&self.dir.join(name))?;
        }
        Ok(())
    }

    pub(super) fn source(&self, path: &Path) -> io::Result<Source> {
        let state = self
            .state
            .try_lock()
            .map_err(|_| io::Error::other("this plan is already being saved"))?;
        let mut source = state.pin(path)?;
        source.lock = Some(self._lock.clone());
        Ok(source)
    }

    pub(super) fn queued(&self) -> Self {
        Self {
            order: self.next.fetch_add(1, Ordering::Relaxed),
            ..self.clone()
        }
    }

    /// Serialize this claim's writers through installation. A snapshot
    /// queued before one already written must never rewind the copy.
    pub(super) fn prepare(
        &self,
        update: &mut SaveUpdate,
        files: &[PendingFile],
    ) -> io::Result<std::sync::MutexGuard<'_, CopyState>> {
        let s = self
            .state
            .try_lock()
            .map_err(|_| io::Error::other("this plan is already being saved"))?;
        if self.order <= s.written {
            return Err(io::Error::other("a newer plan copy was saved"));
        }
        update.plan.order = self.order;
        update.plan.folder.clone_from(&s.folder);
        update.plan.check_folder(&self.dir)?;
        if self.resumed {
            let saved = restart::Saved::read(&self.dir, &self.link)?;
            saved.check_entries(&self.dir)?;
        }
        update.plan.old.clone_from(&s.files);
        update.plan.check_sound(&self.dir)?;
        update.plan.new = files
            .iter()
            .map(PendingFile::name)
            .filter(|n| is_sound(&n.to_string_lossy()) && !s.files.contains_key(n))
            .collect();
        Ok(s)
    }
}

impl CopyState {
    fn pin(&self, path: &Path) -> io::Result<Source> {
        let name = path.file_name().unwrap_or_default();
        Ok(Source {
            lock: None,
            folder: self
                .folder
                .clone()
                .ok_or_else(|| io::Error::other("missing plan folder"))?,
            sound: self
                .files
                .get(name)
                .cloned()
                .ok_or_else(|| io::Error::other("unknown plan recording segment"))?,
        })
    }

    /// Carry the installed files through the save reply. A reader can
    /// delay release until long after the writer has dropped its lock.
    pub(super) fn pin_hours(&self, hours: &mut [HeldWhole]) -> io::Result<()> {
        for hour in hours {
            hour.pin = Some(self.pin(&hour.at)?);
        }
        Ok(())
    }

    /// Only ever extend a file held from this take, through the same
    /// descriptor whose identity, modification time and length we checked.
    pub(super) fn stage_hour(&mut self, f: &PendingFile, staged: &Path) -> io::Result<bool> {
        let Some(from) = f.grow_from else {
            return Ok(false);
        };
        let Some(previous) = self.spare.take() else {
            return Ok(false);
        };
        if previous.name != f.name() || previous.sound.len > from {
            return Ok(false);
        }
        let old = previous.update.backup.join(&previous.name);
        let file = open_in_place(&old)?;
        if !previous.sound.matches(&file)? {
            return Err(io::Error::other("the plan's private backup changed"));
        }
        if !grow_open(f, previous.sound.len, file)? {
            return Err(io::Error::other("the plan's private backup changed length"));
        }
        if !same(&previous.sound.file, &File::open(&old)?)? {
            return Err(io::Error::other("the plan's private backup was replaced"));
        }
        fs::rename(old, staged)?;
        Ok(true)
    }

    pub(super) fn saved(&mut self, update: SaveUpdate, files: &[PendingFile]) {
        self.written = update.plan.order;
        self.folder.clone_from(&update.plan.folder);
        let spare = files.iter().find_map(|f| {
            let name = f.name();
            let held = self.files.get(&name)?.clone();
            (f.grow_from == Some(held.len)).then_some((name, held))
        });
        self.files = update.plan.current();
        self.spare = spare.map(|(name, sound)| Spare {
            update,
            name,
            sound,
        });
    }
}

/// What the recorder can rely on when a save reply arrives or the
/// last reader lets go. Holds no writer lock.
#[derive(Debug, Clone)]
pub(super) struct Receipt {
    pub(super) dir: PathBuf,
    folder: Arc<File>,
    files: BTreeMap<OsString, PinnedFile>,
}

impl Receipt {
    pub(super) fn intact(&self) -> bool {
        check_folder(&self.folder, &self.dir).is_ok() && check_files(&self.dir, &self.files).is_ok()
    }
}

#[derive(Debug, Default)]
pub(super) struct Destination {
    order: u64,
    old: BTreeMap<OsString, PinnedFile>,
    folder: Option<Arc<File>>,
    new: Vec<OsString>,
    /// Keep handles open through rollback, so a replacement at the
    /// same name cannot be mistaken for the file we installed.
    installed: BTreeMap<OsString, PinnedFile>,
    staged: BTreeMap<OsString, PinnedFile>,
    partial: Option<(OsString, File)>,
    retired: Vec<OsString>,
}

impl Destination {
    pub(super) fn receipt(&self, dir: &Path) -> Receipt {
        Receipt {
            dir: dir.into(),
            folder: self.folder.clone().expect("installed plan folder"),
            files: self.current(),
        }
    }

    pub(super) fn active(&self) -> bool {
        self.order != 0
    }

    pub(super) fn created_folder(&mut self, dir: &Path) -> io::Result<()> {
        if self.active() {
            if self.folder.is_some() {
                return Err(io::Error::other("the saved folder disappeared"));
            }
            self.folder = Some(open_folder(dir)?);
        }
        Ok(())
    }

    fn current(&self) -> BTreeMap<OsString, PinnedFile> {
        let mut files = self.old.clone();
        files.extend(self.installed.clone());
        for name in &self.retired {
            files.remove(name);
        }
        files
    }

    /// Include unchanged hours and the metadata, even when only the
    /// growing WAV needed staging. A moved WAV remains recoverable.
    pub(super) fn verify(&self, dir: &Path, backup: &Path) -> io::Result<()> {
        self.check_folder(dir)?;
        let files = self.current();
        check_files(dir, &files)?;
        for name in self.installed.keys().chain(&self.retired) {
            self.check_old(name, &backup.join(name))?;
        }
        Ok(())
    }

    pub(super) fn retire(&mut self, name: OsString) {
        self.retired.push(name);
    }

    pub(super) fn check_sound(&self, dir: &Path) -> io::Result<()> {
        if self.folder.is_some() {
            check_files(dir, &self.old)?;
        }
        Ok(())
    }

    pub(super) fn replacing(&self, name: &OsStr) -> bool {
        self.old.contains_key(name)
    }

    pub(super) fn check_old(&self, name: &OsStr, path: &Path) -> io::Result<()> {
        if let Some(known) = self.old.get(name) {
            known.check(path)?;
        }
        Ok(())
    }

    pub(super) fn new_sound(&self, name: &OsStr) -> bool {
        self.new.iter().any(|n| n == name)
    }

    pub(super) fn check_folder(&self, dir: &Path) -> io::Result<()> {
        if let Some(expected) = &self.folder {
            check_folder(expected, dir)?;
        }
        Ok(())
    }

    /// Hold the completed output before staging the next file. A name
    /// added by another writer must never enter the transaction.
    pub(super) fn stage(
        &mut self,
        path: &Path,
        write: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        if !self.active() {
            return write();
        }
        if !matches!(fs::symlink_metadata(path),Err(e) if e.kind()==io::ErrorKind::NotFound) {
            return Err(io::Error::other("the staging name is occupied"));
        }
        let result = write();
        if result.is_ok() || regular_file(path).is_ok() {
            let file = PinnedFile::hold(File::open(path)?)?;
            self.staged
                .insert(path.file_name().unwrap().to_owned(), file);
        }
        result
    }

    /// A spare keeps its whole backup directory across saves. Delete
    /// only files we still own, including the former session record.
    pub(super) fn cleanup(&self, update: &SaveUpdate) {
        for (dir, files) in [(&update.backup, &self.old), (&update.staged, &self.staged)] {
            for (name, held) in files {
                let path = dir.join(name);
                if held.check(&path).is_ok() {
                    let _ = fs::remove_file(path);
                }
            }
            let _ = fs::remove_dir(dir);
        }
        let _ = fs::remove_dir(&update.root);
    }

    pub(super) fn check_stage(&self, files: &[OsString]) -> io::Result<()> {
        if self.active() && !self.staged.keys().eq(files) {
            return Err(io::Error::other("the staged files changed"));
        }
        Ok(())
    }

    /// Install without replacement. FAT and exFAT have no hard links.
    /// On those volumes reserve the name with create_new under the take
    /// lock, write only through that handle and keep it for rollback
    /// even when the copy itself fails.
    pub(super) fn install_file(
        &mut self,
        name: &OsStr,
        staged: &Path,
        to: &Path,
        before: &mut impl FnMut(SaveStep, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut source = File::open(staged)?;
        let link = before(SaveStep::Link, to);
        self.check_folder(to.parent().unwrap())?;
        if let Some(held) = self.staged.get(name) {
            held.check(staged)?;
            if !held.matches(&source)? {
                return Err(io::Error::other("the staged recording was exchanged"));
            }
        }
        let linked = link.and_then(|()| fs::hard_link(staged, to));
        match linked {
            Ok(()) => {
                self.installed
                    .insert(name.to_owned(), PinnedFile::hold(source)?);
                self.installed[name].check(staged)?;
                fs::remove_file(staged)?;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(e),
            Err(_) => {
                let out = File::create_new(to)?;
                let (_, out) = self.partial.insert((name.to_owned(), out));
                let len = source.metadata()?.len();
                let head = io::copy(&mut (&mut source).take(SNAPSHOT_HEAD), out)?;
                before(SaveStep::Copy, to)?;
                if head + io::copy(&mut source, out)? != len {
                    return Err(io::Error::other("the staged hour changed during the save"));
                }
                out.sync_data()?;
                let pin = PinnedFile::hold(out.try_clone()?)?;
                self.installed.insert(name.to_owned(), pin);
                self.partial = None;
            }
        }
        if !self.owns(name, to)? {
            return Err(io::Error::other("the new recording segment was replaced"));
        }
        Ok(())
    }

    pub(super) fn created(&self, name: &OsStr) -> bool {
        self.installed.contains_key(name) || self.partial.as_ref().is_some_and(|(n, _)| n == name)
    }

    pub(super) fn owns(&self, name: &OsStr, to: &Path) -> io::Result<bool> {
        let held = self
            .installed
            .get(name)
            .map(|f| f.file.as_ref())
            .or_else(|| {
                self.partial
                    .as_ref()
                    .filter(|(n, _)| n == name)
                    .map(|(_, f)| f)
            });
        let Some(held) = held else {
            return Ok(false);
        };
        match fs::symlink_metadata(to) {
            Ok(m) if m.is_file() => same(held, &File::open(to)?),
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(false),
        }
    }
}

fn check_files(dir: &Path, files: &BTreeMap<OsString, PinnedFile>) -> io::Result<()> {
    for (name, held) in files {
        held.check(&dir.join(name))?;
    }
    for e in fs::read_dir(dir)? {
        let name = e?.file_name();
        if is_sound(&name.to_string_lossy()) && !files.contains_key(&name) {
            return Err(io::Error::other("unexpected sound in the saved recording"));
        }
    }
    Ok(())
}

pub(super) fn check_folder(expected: &File, dir: &Path) -> io::Result<()> {
    if !same(expected, open_folder(dir)?.as_ref())? {
        return Err(io::Error::other("the plan's take folder was replaced"));
    }
    Ok(())
}

pub(super) fn open_folder(dir: &Path) -> io::Result<Arc<File>> {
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
pub(super) fn same(a: &File, b: &File) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let (a, b) = (a.metadata()?, b.metadata()?);
    Ok((a.dev(), a.ino()) == (b.dev(), b.ino()))
}

#[cfg(windows)]
pub(super) fn same(a: &File, b: &File) -> io::Result<bool> {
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
