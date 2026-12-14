//! Names in the live directory can change while a snapshot is queued.
//! Only the recorder's converter may replace its writer's WAV with FLAC.
use super::plan_copy::{check_folder, open_folder, same};
use super::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

type Registry = BTreeMap<PathBuf, Arc<File>>;

#[derive(Clone, Debug)]
pub(super) struct LiveFiles {
    folder: Arc<File>,
    files: Arc<Mutex<Registry>>,
}

impl LiveFiles {
    pub(super) fn new(dir: &Path, clock: &File) -> io::Result<Self> {
        let live = Self {
            folder: open_folder(dir)?,
            files: Default::default(),
        };
        live.remember(dir.join(take::CLOCK_LOG), clock)?;
        Ok(live)
    }

    pub(super) fn remember(&self, path: PathBuf, file: &File) -> io::Result<()> {
        self.files
            .lock()
            .unwrap()
            .insert(path, Arc::new(file.try_clone()?));
        Ok(())
    }

    pub(super) fn writer(&self, path: &Path) -> Option<Arc<File>> {
        self.files.lock().unwrap().get(path).cloned()
    }

    fn check(&self, path: &Path, file: &File) -> io::Result<()> {
        self.check_locked(&self.files.lock().unwrap(), path, file)
    }

    fn check_locked(&self, files: &Registry, path: &Path, file: &File) -> io::Result<()> {
        let dir = path.parent().unwrap();
        check_folder(&self.folder, dir)?;
        let invalid = || io::Error::other("the live recording file changed");
        if let Some(writer) = files.get(path) {
            regular_file(path)?;
            if same(writer, file)? && same(writer, &File::open(path)?)? {
                return Ok(());
            }
        }
        Err(invalid())
    }

    pub(super) fn snapshot(&self, f: &PendingFile) -> io::Result<()> {
        if f.held_from.is_some() {
            return Ok(());
        }
        let file = f.held.as_ref().or(f.opened.as_ref()).unwrap();
        if is_sound(&f.source.file_name().unwrap_or_default().to_string_lossy())
            || f.source.ends_with(take::CLOCK_LOG)
        {
            let files = self.files.lock().unwrap();
            if crate::flac::is_wav(&f.source) && !files.contains_key(&f.source) {
                // Only our converter can register this FLAC, and only
                // after retiring the WAV. A missing name alone proves
                // nothing about the handle opened by the save.
                let writer = f
                    .writer
                    .as_ref()
                    .ok_or_else(|| io::Error::other("unknown live WAV"))?;
                if !same(writer, file)?
                    || !matches!(fs::symlink_metadata(&f.source),Err(e) if e.kind()==io::ErrorKind::NotFound)
                {
                    return Err(io::Error::other("the retired WAV was replaced"));
                }
                let flac = crate::flac::flac_path(&f.source);
                regular_file(&flac)?;
                return self.check_locked(&files, &flac, &File::open(&flac)?);
            }
            self.check_locked(&files, &f.source, file)?;
        } else {
            regular_file(&f.source)?;
            if !same(file, &File::open(&f.source)?)? {
                return Err(io::Error::other("a live companion file changed"));
            }
        }
        Ok(())
    }

    pub(super) fn remove(&self, path: &Path) -> io::Result<()> {
        let mut files = self.files.lock().unwrap();
        self.check_locked(&files, path, &File::open(path)?)?;
        fs::remove_file(path)?;
        files.remove(path);
        Ok(())
    }

    pub(super) fn convert(&self, wav: &Path) -> io::Result<PathBuf> {
        let source = File::open(wav)?;
        self.check(wav, &source)?;
        let dir = wav.parent().unwrap();
        let flac = crate::flac::flac_path(wav);
        let name = flac.file_name().unwrap();
        // An occupied partial name may be another conversion in
        // progress. Never write through it or supersede its output.
        let part = flac.with_extension("flac.part");
        fs::create_dir(&part)?;
        let mut update = SaveUpdate::in_folder(part, dir)?;
        let staged = update.staged.join(name);
        crate::flac::encode_wav_file(&source, &staged).map_err(io::Error::other)?;
        self.check(wav, &source)?;
        update
            .plan
            .install_file(name, &staged, &flac, &mut |_, _| Ok(()))?;
        sync_folder(dir)?;
        // Publish the conversion and retire its source in the same
        // critical section as snapshot validation. No encoding or
        // syncing takes place under this lock.
        let mut files = self.files.lock().unwrap();
        self.check_locked(&files, wav, &source)?;
        let out = File::open(&flac)?;
        if !update.plan.owns(name, &flac)? {
            return Err(io::Error::other("the converted FLAC was replaced"));
        }
        fs::remove_file(wav)?;
        files.remove(wav);
        files.insert(flac.clone(), Arc::new(out));
        Ok(flac)
    }
}
