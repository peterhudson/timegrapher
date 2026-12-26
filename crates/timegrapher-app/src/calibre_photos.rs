//! A calibre's photos in Settings > Calibres (#3240): fetched from the
//! calibre files repository the first time the calibre's detail opens,
//! kept in this computer's cache folder so the next open needs no
//! network, never all of them. Each folder's `source.json` comes with
//! them, for whose copyright a photo is.
//!
//! Fetching and reading run on a thread of their own, one file at a time,
//! never on the screen's.

use crate::photos;
use eframe::egui;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use timegrapher_core::calibres::{self, Asset};
use timegrapher_core::update::{self, FetchError};

/// The longest side a kept photo is made, in pixels: sharp at the large
/// photo's 420 pt on a high-density screen.
const PHOTO_PX: u32 = 840;

/// What a file's address gives: its bytes, or why not.
pub type Fetch = Arc<dyn Fn(&str) -> Result<Vec<u8>, FetchError> + Send + Sync>;

/// A photo as the screen has it.
pub enum Photo {
    Loading,
    Ready(egui::TextureHandle),
    /// No network, and no copy kept.
    Offline,
    /// It couldn't be fetched or read, and why.
    Failed(String),
}

enum Job {
    Photo(String),
    Source(String),
}

enum Done {
    Photo(String, Result<egui::ColorImage, FetchError>),
    /// A folder's `source.json` by its address; `None` when it couldn't be
    /// had.
    Source(String, Option<String>),
}

/// The photos asked for, by address, and their folders' sources.
pub struct CalibrePhotos {
    photos: HashMap<String, Photo>,
    sources: HashMap<String, Option<String>>,
    work: Option<(Sender<Job>, Receiver<Done>)>,
    fetch: Fetch,
    dir: Option<PathBuf>,
    /// The calibre last shown: another one shown lets a failed fetch try
    /// again.
    calibre: String,
}

impl Default for CalibrePhotos {
    /// From the network, kept in the app's cache folder. Tests never
    /// reach the network: they are offline unless they say otherwise.
    fn default() -> Self {
        if cfg!(test) {
            return Self::with(
                Arc::new(|_: &str| Err(FetchError::Offline("test".into()))),
                None,
            );
        }
        let agent = format!("timegrapher-app/{}", env!("CARGO_PKG_VERSION"));
        let fetch: Fetch = Arc::new(move |url: &str| {
            update::fetch_file(url, &agent, update::FETCH_TIMEOUT, update::FETCH_MAX_BYTES)
        });
        let dir = timegrapher_core::beat_cache::cache_base().map(|b| b.join("calibre-photos"));
        Self::with(fetch, dir)
    }
}

impl CalibrePhotos {
    /// Fetching with `fetch`, kept in `dir` (none: kept only while the
    /// app runs).
    pub fn with(fetch: Fetch, dir: Option<PathBuf>) -> Self {
        CalibrePhotos {
            photos: HashMap::new(),
            sources: HashMap::new(),
            work: None,
            fetch,
            dir,
            calibre: String::new(),
        }
    }

    /// Calibre `name` is shown: the photos of the one shown before are
    /// let go (their kept copies bring them back quickly), and a source
    /// that couldn't be had is asked for again.
    pub fn showing(&mut self, name: &str) {
        if self.calibre != name {
            self.calibre = name.to_string();
            self.photos.clear();
            self.sources.retain(|_, s| s.is_some());
        }
    }

    /// The photo `a`, asked for the first time it is wanted.
    pub fn photo(&mut self, ctx: &egui::Context, a: &Asset) -> &Photo {
        self.collect(ctx);
        let url = calibres::asset_url(a);
        if !self.photos.contains_key(&url) {
            let p = if self.send(ctx, Job::Photo(url.clone())) {
                Photo::Loading
            } else {
                Photo::Failed(STOPPED.into())
            };
            self.photos.insert(url.clone(), p);
        }
        &self.photos[&url]
    }

    /// Whose copyright `a` is, once its folder's source is had.
    pub fn copyright(&mut self, ctx: &egui::Context, a: &Asset) -> Option<String> {
        self.collect(ctx);
        let url = calibres::asset_source_url(a);
        match self.sources.get(&url) {
            Some(json) => json
                .as_deref()
                .and_then(|j| calibres::asset_copyright(j, a)),
            None => {
                self.send(ctx, Job::Source(url.clone()));
                // Asked for: not asked again while it comes, nor after it
                // fails until another calibre is shown.
                self.sources.insert(url, None);
                None
            }
        }
    }

    /// Hand `job` to the thread, started at the first; false when it has
    /// gone.
    fn send(&mut self, ctx: &egui::Context, job: Job) -> bool {
        let (tx, _) = self.work.get_or_insert_with(|| {
            let (tx, jobs) = mpsc::channel::<Job>();
            let (done, rx) = mpsc::channel::<Done>();
            let ctx = ctx.clone();
            let (fetch, dir) = (self.fetch.clone(), self.dir.clone());
            std::thread::Builder::new()
                .name("calibre photos".into())
                .spawn(move || {
                    for job in jobs {
                        let d = run(&job, &*fetch, dir.as_deref());
                        if done.send(d).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                })
                .expect("a thread for calibre photos");
            (tx, rx)
        });
        if tx.send(job).is_err() {
            self.work = None;
            return false;
        }
        true
    }

    /// Take in what the thread has had since the last frame.
    fn collect(&mut self, ctx: &egui::Context) {
        let Some((_, rx)) = &self.work else {
            return;
        };
        let (answers, gone) = photos::drain(rx);
        if gone {
            self.work = None;
            for p in self.photos.values_mut() {
                if matches!(p, Photo::Loading) {
                    *p = Photo::Failed(STOPPED.into());
                }
            }
        }
        for a in answers {
            match a {
                Done::Photo(url, got) => {
                    let p = match got {
                        Ok(img) => Photo::Ready(ctx.load_texture(
                            format!("calibre photo {url}"),
                            img,
                            egui::TextureOptions::LINEAR,
                        )),
                        Err(FetchError::Offline(_)) => Photo::Offline,
                        Err(FetchError::Failed(e)) => Photo::Failed(e),
                    };
                    // Only while still wanted: another calibre shown since
                    // has let it go.
                    if let Some(slot) = self.photos.get_mut(&url) {
                        *slot = p;
                    }
                }
                Done::Source(url, json) => {
                    self.sources.insert(url, json);
                }
            }
        }
    }
}

/// Why a photo asked of a thread that has ended isn't shown.
const STOPPED: &str = "Its fetching stopped part way.";

/// Do `job` on the thread: from the copy kept when there is one, else
/// fetched and kept.
fn run(job: &Job, fetch: &dyn Fn(&str) -> Result<Vec<u8>, FetchError>, dir: Option<&Path>) -> Done {
    match job {
        Job::Photo(url) => {
            let small = |bytes: Vec<u8>| {
                // Kept made small, as a JPEG: a click opens the full one.
                let img = photos::decode_bytes(&bytes, PHOTO_PX)?;
                jpeg(&img)
            };
            let read = |kept: Vec<u8>| photos::decode_bytes(&kept, PHOTO_PX);
            let got = kept_or_fetched(url, "jpg", fetch, dir, small, read);
            Done::Photo(url.clone(), got)
        }
        Job::Source(url) => {
            let text = |b: Vec<u8>| String::from_utf8(b).map_err(|e| e.to_string());
            let got = kept_or_fetched(url, "json", fetch, dir, Ok, text).ok();
            Done::Source(url.clone(), got)
        }
    }
}

/// The bytes kept for `url`, or fetched, turned into what is kept by
/// `keep`, and written to the cache (a cache that can't be written is
/// left out).
fn kept_or_fetched<T>(
    url: &str,
    ext: &str,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, FetchError>,
    dir: Option<&Path>,
    keep: impl FnOnce(Vec<u8>) -> Result<Vec<u8>, String>,
    read: impl Fn(Vec<u8>) -> Result<T, String>,
) -> Result<T, FetchError> {
    let file = dir.map(|d| kept_file(d, url, ext));
    if let Some(f) = file.as_deref() {
        if let Ok(bytes) = std::fs::read(f) {
            match read(bytes) {
                Ok(got) => return Ok(got),
                // A damaged copy goes, so the fetch below can heal it.
                Err(_) => drop(std::fs::remove_file(f)),
            }
        }
    }
    let bytes = keep(fetch(url)?).map_err(FetchError::Failed)?;
    if let Some(f) = file {
        let _ = write_once(&f, &bytes);
    }
    read(bytes).map_err(FetchError::Failed)
}

/// Where the copy of `url` is kept: named by the address, the only thing
/// it is made from, and by `PHOTO_PX`, which a kept photo is made to.
fn kept_file(dir: &Path, url: &str, ext: &str) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (url, PHOTO_PX).hash(&mut h);
    dir.join(format!("{:016x}.{ext}", h.finish()))
}

/// Write `bytes` to `file` whole or not at all: into a file of this
/// writer's own, then renamed over, so a reader never sees half of one.
fn write_once(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = file.with_extension(format!(
        "part-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let wrote = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    match wrote.and_then(|()| timegrapher_core::recorder::rename_settled(&tmp, file)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// `img` as a JPEG.
fn jpeg(img: &egui::ColorImage) -> Result<Vec<u8>, String> {
    let [w, h] = img.size;
    let rgb: Vec<u8> = img
        .pixels
        .iter()
        .flat_map(|p| [p.r(), p.g(), p.b()])
        .collect();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut out)
        .encode(&rgb, w as u32, h as u32, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// A fetch for tests: an 8 × 6 photo for each address `answers` takes,
/// offline for the rest.
#[cfg(test)]
pub(super) fn answering(answers: impl Fn(&str) -> bool + Send + Sync + 'static) -> Fetch {
    let img = egui::ColorImage::new([8, 6], vec![egui::Color32::from_rgb(200, 30, 30); 48]);
    let bytes = jpeg(&img).unwrap();
    Arc::new(move |url: &str| {
        if answers(url) {
            Ok(bytes.clone())
        } else {
            Err(FetchError::Offline("test".into()))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A small photo as fetched, and a fetch that counts its calls.
    fn counting() -> (Fetch, Arc<AtomicUsize>) {
        let img = egui::ColorImage::new([8, 6], vec![egui::Color32::from_rgb(200, 30, 30); 48]);
        let bytes = jpeg(&img).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let n = calls.clone();
        let fetch: Fetch = Arc::new(move |url: &str| {
            n.fetch_add(1, Ordering::SeqCst);
            if url.ends_with("source.json") {
                Ok(br#"[{"file": "x.jpg", "copyright": "Maker"}]"#.to_vec())
            } else {
                Ok(bytes.clone())
            }
        });
        (fetch, calls)
    }

    /// Ask for `a` until it is no longer loading.
    fn settled(p: &mut CalibrePhotos, ctx: &egui::Context, a: &Asset) -> &'static str {
        for _ in 0..500 {
            match p.photo(ctx, a) {
                Photo::Loading => std::thread::sleep(std::time::Duration::from_millis(10)),
                Photo::Ready(_) => return "ready",
                Photo::Offline => return "offline",
                Photo::Failed(_) => return "failed",
            }
        }
        "loading"
    }

    fn asset() -> Asset {
        Asset {
            path: "maker/calibre/x.jpg".into(),
            kind: "photo".into(),
        }
    }

    /// A photo fetched once is kept: the next start shows it from the
    /// copy with no fetch, and the copy is a whole file of its own (#3240).
    #[test]
    fn a_second_open_makes_no_fetch() {
        let dir = std::env::temp_dir().join(format!("otg-calibre-photos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ctx = egui::Context::default();
        let (fetch, calls) = counting();
        let mut first = CalibrePhotos::with(fetch.clone(), Some(dir.clone()));
        assert_eq!(settled(&mut first, &ctx, &asset()), "ready");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        let mut again = CalibrePhotos::with(fetch, Some(dir.clone()));
        assert_eq!(settled(&mut again, &ctx, &asset()), "ready");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "fetched again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A kept photo that no longer reads is fetched once more and kept
    /// whole again.
    #[test]
    fn a_damaged_kept_photo_is_fetched_once_more() {
        let dir = std::env::temp_dir().join(format!("otg-calibre-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let url = calibres::asset_url(&asset());
        std::fs::write(kept_file(&dir, &url, "jpg"), b"not a picture").unwrap();
        let (fetch, calls) = counting();
        let mut p = CalibrePhotos::with(fetch, Some(dir.clone()));
        assert_eq!(settled(&mut p, &ctx, &asset()), "ready");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let kept = std::fs::read(kept_file(&dir, &url, "jpg")).unwrap();
        assert!(photos::decode_bytes(&kept, PHOTO_PX).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Offline, a photo says so; shown again for another calibre, it is
    /// asked for again, and comes once the network is back.
    #[test]
    fn offline_is_asked_again_when_another_calibre_shows() {
        let ctx = egui::Context::default();
        let up = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (good, _) = counting();
        let flag = up.clone();
        let fetch: Fetch = Arc::new(move |url: &str| {
            if flag.load(Ordering::SeqCst) {
                good(url)
            } else {
                Err(FetchError::Offline("no network".into()))
            }
        });
        let mut p = CalibrePhotos::with(fetch, None);
        p.showing("A");
        assert_eq!(settled(&mut p, &ctx, &asset()), "offline");
        up.store(true, Ordering::SeqCst);
        p.showing("A");
        assert_eq!(
            settled(&mut p, &ctx, &asset()),
            "offline",
            "same calibre: no new ask"
        );
        p.showing("B");
        assert_eq!(settled(&mut p, &ctx, &asset()), "ready");
    }

    /// Whose copyright a photo is comes from its folder's source.
    #[test]
    fn a_photos_copyright_comes_from_its_source() {
        let ctx = egui::Context::default();
        let (fetch, _) = counting();
        let mut p = CalibrePhotos::with(fetch, None);
        let mut got = None;
        for _ in 0..500 {
            got = p.copyright(&ctx, &asset());
            if got.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(got.as_deref(), Some("Maker"));
    }

    /// Another calibre shown lets the last one's photos go, so the photos
    /// held are only the calibre on screen's (Vernon on #3242).
    #[test]
    fn photos_of_a_calibre_no_longer_shown_are_let_go() {
        let ctx = egui::Context::default();
        let mut p = CalibrePhotos::with(answering(|_| true), None);
        p.showing("A");
        assert_eq!(settled(&mut p, &ctx, &asset()), "ready");
        p.showing("B");
        assert!(p.photos.is_empty());
    }

    /// A source that couldn't be fetched is asked for again once another
    /// calibre shows, so the copyright comes when the network is back.
    #[test]
    fn a_failed_source_is_asked_again_when_another_calibre_shows() {
        let ctx = egui::Context::default();
        let up = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (good, _) = counting();
        let flag = up.clone();
        let fetch: Fetch = Arc::new(move |url: &str| {
            if flag.load(Ordering::SeqCst) {
                good(url)
            } else {
                Err(FetchError::Failed("404".into()))
            }
        });
        let mut p = CalibrePhotos::with(fetch, None);
        let ask = |p: &mut CalibrePhotos| {
            for _ in 0..200 {
                if let Some(c) = p.copyright(&ctx, &asset()) {
                    return Some(c);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            None
        };
        p.showing("A");
        assert_eq!(ask(&mut p), None);
        up.store(true, Ordering::SeqCst);
        p.showing("B");
        assert_eq!(ask(&mut p).as_deref(), Some("Maker"));
    }

    /// A large photo is kept made small: at most 840 px on its longer side.
    #[test]
    fn a_photo_is_kept_at_most_840_px() {
        let dir = std::env::temp_dir().join(format!("otg-calibre-small-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let big = egui::ColorImage::new([2000, 1500], vec![egui::Color32::GRAY; 2000 * 1500]);
        let bytes = jpeg(&big).unwrap();
        let fetch = move |_: &str| Ok(bytes.clone());
        let url = calibres::asset_url(&asset());
        assert!(matches!(
            run(&Job::Photo(url.clone()), &fetch, Some(&dir)),
            Done::Photo(_, Ok(_))
        ));
        let kept = std::fs::read(kept_file(&dir, &url, "jpg")).unwrap();
        let img = image::load_from_memory(&kept).unwrap();
        assert_eq!((img.width(), img.height()), (840, 630));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A photo that comes after its calibre was left is not kept either.
    #[test]
    fn a_photo_that_comes_after_its_calibre_was_left_is_not_kept() {
        let ctx = egui::Context::default();
        let go = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (good, calls) = counting();
        let wait = go.clone();
        let fetch: Fetch = Arc::new(move |url: &str| {
            while !wait.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            good(url)
        });
        let mut p = CalibrePhotos::with(fetch, None);
        p.showing("A");
        assert!(matches!(p.photo(&ctx, &asset()), Photo::Loading));
        p.showing("B");
        go.store(true, Ordering::SeqCst);
        while calls.load(Ordering::SeqCst) == 0 {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        p.collect(&ctx);
        assert!(p.photos.is_empty());
    }
}
