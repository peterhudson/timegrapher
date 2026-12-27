//! Linux only: an entry in the applications menu, with the app's icon, so
//! the desktop can show the icon on the window and in the task bar. Under
//! Wayland a window names its app (its app id, "timegrapher") and the
//! desktop looks that name up among the menu's entries; with no entry it
//! draws a generic icon.

use std::path::{Path, PathBuf};

/// The icon's name in the menu entry, and its files' name. Not
/// "timegrapher", the name until 1.2: KDE's panel keeps the picture it drew
/// for a name until it restarts, so the old logo would stay.
const ICON_NAME: &str = "open-timegrapher";

/// The brand's icon for each `hicolor` folder; 16 and 32 px are its small
/// drawing (`brand/GUIDE.md`, section 2).
const ICONS: &[(&str, &[u8])] = &[
    (
        "16x16",
        include_bytes!("../../../brand/logo/png/app-icon-16.png"),
    ),
    (
        "32x32",
        include_bytes!("../../../brand/logo/png/app-icon-32.png"),
    ),
    (
        "64x64",
        include_bytes!("../../../brand/logo/png/app-icon-64.png"),
    ),
    (
        "128x128",
        include_bytes!("../../../brand/logo/png/app-icon-128.png"),
    ),
    (
        "256x256",
        include_bytes!("../../../brand/logo/png/app-icon-256.png"),
    ),
    ("512x512", crate::ICON),
];

/// Write `timegrapher.desktop` and the icon under the user's data folder
/// (`$XDG_DATA_HOME`, or `~/.local/share`), pointing at this executable,
/// or at the AppImage it runs from. Returns the entry's path.
pub fn install() -> std::io::Result<PathBuf> {
    let data = timegrapher_core::user_dirs::base(timegrapher_core::user_dirs::Kind::Data)
        .ok_or_else(|| std::io::Error::other("no home folder"))?;
    let running = std::env::current_exe()?;
    let exe = appimage(
        std::env::var_os("APPIMAGE"),
        std::env::var_os("APPDIR"),
        &running,
    )
    .unwrap_or(running);
    write_entry(&data, &exe)
}

/// Write the entry for `exe` and its icon under the data folder `data`,
/// each size in the `hicolor` theme so the desktop takes the one it needs.
/// KDE reads which theme folders exist only when it starts, so on a first
/// add its window title bar would find none of them and draw Wayland's
/// generic icon; it does find the copy straight under `icons`. The old
/// logo's file, `timegrapher.png`, is removed. The entry is moved into
/// place, never written over: KDE reads its menu's entries again only when
/// their folder's date changes, so an entry written over kept its old icon
/// in the menu, blank once that file was gone (#4665).
fn write_entry(data: &Path, exe: &Path) -> std::io::Result<PathBuf> {
    let icons = data.join("icons");
    let file = format!("{ICON_NAME}.png");
    for (size, png) in ICONS {
        let folder = icons.join(format!("hicolor/{size}/apps"));
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join(&file), png)?;
    }
    std::fs::write(icons.join(&file), crate::ICON)?;
    let apps = data.join("applications");
    std::fs::create_dir_all(&apps)?;
    let entry = apps.join("timegrapher.desktop");
    let text = entry_text(&exe.display().to_string(), ICON_NAME);
    timegrapher_core::library::write_atomic(&entry, text.as_bytes())
        .map_err(std::io::Error::other)?;
    let _ = std::fs::remove_file(icons.join("hicolor/512x512/apps/timegrapher.png"));
    Ok(entry)
}

/// The AppImage file this app runs from, if any. Inside an AppImage the
/// executable sits in a temporary mount that goes when the app quits, so
/// the menu entry must name the AppImage itself, which its runtime puts in
/// `$APPIMAGE`, and mounts at `$APPDIR`. Only when this executable is
/// under `$APPDIR`: an AppImage passes both on to programs it starts.
fn appimage(
    image: Option<std::ffi::OsString>,
    dir: Option<std::ffi::OsString>,
    exe: &std::path::Path,
) -> Option<PathBuf> {
    let dir = PathBuf::from(dir?);
    // current_exe() resolves links, so the mount point must be too.
    let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
    if !dir.is_absolute() || !exe.starts_with(&dir) {
        return None;
    }
    image
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_file())
}

/// The menu entry for an executable at `exe`, with the icon `icon`.
fn entry_text(exe: &str, icon: &str) -> String {
    // Exec quotes the path, so spaces in it are kept.
    let quoted = format!("\"{}\"", exe.replace('\\', "\\\\").replace('"', "\\\""));
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Open Timegrapher\n\
         Comment=Measure a mechanical watch's rate, amplitude and beat error from a microphone\n\
         Exec={quoted} %f\n\
         Icon={icon}\n\
         StartupWMClass=timegrapher\n\
         Categories=Utility;Science;\n\
         Terminal=false\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_runs_this_executable_and_names_the_icon() {
        let e = entry_text(
            "/home/a b/timegrapher-app",
            "/home/a b/.local/share/icons/hicolor/512x512/apps/timegrapher.png",
        );
        assert!(e.contains("Exec=\"/home/a b/timegrapher-app\" %f"), "{e}");
        assert!(
            e.contains("Icon=/home/a b/.local/share/icons/hicolor/512x512/apps/timegrapher.png\n"),
            "{e}"
        );
        assert!(e.contains("StartupWMClass=timegrapher\n"));
    }

    /// Someone who added the app before the new logo (#3531) and does it
    /// again: the entry names the icon by a name no desktop has drawn the
    /// old logo for, every size is the brand's file, a copy sits where KDE
    /// finds it at once, and the old file is gone.
    #[test]
    fn adding_again_replaces_the_old_logo() {
        let data = std::env::temp_dir().join(format!("otg-desktop-{}", std::process::id()));
        let icons = data.join("icons");
        let old = icons.join("hicolor/512x512/apps/timegrapher.png");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, b"the old logo").unwrap();
        let brand = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../brand/logo/png");
        for _ in 0..2 {
            let entry = write_entry(&data, Path::new("/opt/timegrapher-app")).unwrap();
            let text = std::fs::read_to_string(entry).unwrap();
            assert!(text.contains("\nIcon=open-timegrapher\n"), "{text}");
            for size in [16, 32, 64, 128, 256, 512] {
                let png = std::fs::read(brand.join(format!("app-icon-{size}.png"))).unwrap();
                let at = format!("hicolor/{size}x{size}/apps/open-timegrapher.png");
                assert!(std::fs::read(icons.join(at)).unwrap() == png, "{size}");
                if size == 512 {
                    assert!(std::fs::read(icons.join("open-timegrapher.png")).unwrap() == png);
                }
            }
            assert!(!old.exists());
        }
        std::fs::remove_dir_all(&data).unwrap();
    }

    /// Adding again changes the date of the entries' folder, which is all
    /// KDE looks at before it reads an entry again (#4665).
    #[cfg(target_os = "linux")]
    #[test]
    fn adding_again_changes_the_folders_date() {
        let data = std::env::temp_dir().join(format!("otg-desktop-date-{}", std::process::id()));
        let exe = Path::new("/opt/timegrapher-app");
        let entry = write_entry(&data, exe).unwrap();
        let apps = entry.parent().unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        std::fs::File::open(apps)
            .and_then(|f| f.set_modified(old))
            .unwrap();
        write_entry(&data, exe).unwrap();
        assert!(std::fs::metadata(apps).unwrap().modified().unwrap() > old);
        // Nothing but the entry is left for a menu to list.
        assert_eq!(std::fs::read_dir(apps).unwrap().count(), 1);
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn an_appimage_is_used_only_when_it_is_a_file_and_runs_this() {
        let file = std::env::current_exe().unwrap();
        // Absolute on every system the tests run on.
        let mount = file.parent().unwrap().join(".mount_Timegr");
        let mount = mount.as_path();
        let exe = mount.join("usr").join("bin").join("timegrapher-app");
        let elsewhere = file.parent().unwrap().join("other").join("x");
        let some = |p: &std::path::Path| Some(p.as_os_str().to_owned());
        assert_eq!(appimage(some(&file), some(mount), &exe), Some(file.clone()));
        assert_eq!(appimage(None, some(mount), &exe), None);
        assert_eq!(appimage(some(&file), None, &exe), None);
        // Started by an AppImage, not run from one.
        assert_eq!(appimage(some(&file), some(mount), &elsewhere), None);
        // A file that is there, named relative to the tests' folder.
        assert!(std::path::Path::new("Cargo.toml").is_file());
        assert_eq!(appimage(Some("Cargo.toml".into()), some(mount), &exe), None);
        let missing = file.parent().unwrap().join("no-such.AppImage");
        assert_eq!(appimage(some(&missing), some(mount), &exe), None);
    }
}
