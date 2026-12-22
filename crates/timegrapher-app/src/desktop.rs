//! Linux only: an entry in the applications menu, with the app's icon, so
//! the desktop can show the icon on the window and in the task bar. Under
//! Wayland a window names its app (its app id, "timegrapher") and the
//! desktop looks that name up among the menu's entries; with no entry it
//! draws a generic icon.

use std::path::{Path, PathBuf};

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

/// Write the entry for `exe` and its icon under the data folder `data`.
/// The icon's file is not `timegrapher.png`, its name until 1.2: KDE's
/// panel keeps the picture it drew for a path until it restarts, so the
/// old logo would stay. That old file is removed.
fn write_entry(data: &Path, exe: &Path) -> std::io::Result<PathBuf> {
    let icons = data.join("icons/hicolor/512x512/apps");
    std::fs::create_dir_all(&icons)?;
    let icon = icons.join("open-timegrapher.png");
    std::fs::write(&icon, crate::ICON)?;
    let apps = data.join("applications");
    std::fs::create_dir_all(&apps)?;
    let entry = apps.join("timegrapher.desktop");
    std::fs::write(
        &entry,
        entry_text(&exe.display().to_string(), &icon.display().to_string()),
    )?;
    let _ = std::fs::remove_file(icons.join("timegrapher.png"));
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

/// The menu entry for an executable at `exe`, with its icon at `icon`.
/// The icon is named by its full path rather than looked up by name: the
/// task bar found it by name, but KDE's window title bar didn't, and drew
/// Wayland's generic icon there.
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
    /// again: the entry names the brand's icon at a path no desktop has
    /// drawn the old one from, and the old file is gone.
    #[test]
    fn adding_again_replaces_the_old_logo() {
        let data = std::env::temp_dir().join(format!("otg-desktop-{}", std::process::id()));
        let icons = data.join("icons/hicolor/512x512/apps");
        std::fs::create_dir_all(&icons).unwrap();
        let old = icons.join("timegrapher.png");
        std::fs::write(&old, b"the old logo").unwrap();
        for _ in 0..2 {
            let entry = write_entry(&data, Path::new("/opt/timegrapher-app")).unwrap();
            let text = std::fs::read_to_string(entry).unwrap();
            let icon = text.lines().find_map(|l| l.strip_prefix("Icon=")).unwrap();
            assert_ne!(Path::new(icon), old);
            let brand = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../brand/logo/png/app-icon-512.png"
            );
            assert_eq!(std::fs::read(icon).unwrap(), std::fs::read(brand).unwrap());
            assert!(!old.exists());
        }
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
