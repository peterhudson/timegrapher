//! The paper a watch report is made for: the one used in the region this
//! computer is set to (#1866).

use timegrapher_core::watch_report::Paper;

pub fn paper() -> Paper {
    Paper::of_region(region().as_deref())
}

/// The country this computer is set to, ISO 3166 ("CA"); none where it
/// can't be read.
#[cfg(windows)]
fn region() -> Option<String> {
    let mut name = [0u16; 16];
    // Its length with the closing 0; 0 where it fails.
    let n = unsafe {
        windows_sys::Win32::Globalization::GetUserDefaultGeoName(
            name.as_mut_ptr(),
            name.len() as i32,
        )
    };
    let n = usize::try_from(n).ok()?.checked_sub(1)?;
    String::from_utf16(name.get(..n)?).ok()
}

#[cfg(target_os = "macos")]
fn region() -> Option<String> {
    // Deprecated for one only the newest macOS has.
    #[allow(deprecated)]
    let code = objc2_foundation::NSLocale::currentLocale().countryCode();
    code.map(|c| c.to_string())
}

/// From the locale for paper, as every program there reads it.
#[cfg(not(any(windows, target_os = "macos")))]
fn region() -> Option<String> {
    let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    region_of(&["LC_ALL", "LC_PAPER", "LANG"].into_iter().find_map(set)?)
}

/// The country a locale names: "CA" of "en_CA.UTF-8".
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn region_of(locale: &str) -> Option<String> {
    let (_, rest) = locale.split_once('_')?;
    Some(rest.split(['.', '@']).next()?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report made in Canada comes out on Letter and in Germany on A4,
    /// and one made where no country is set is on A4, not an error.
    #[test]
    fn the_paper_follows_the_locales_country() {
        let paper = |l: &str| Paper::of_region(region_of(l).as_deref());
        assert_eq!(paper("en_CA.UTF-8"), Paper::Letter);
        assert_eq!(paper("es_MX"), Paper::Letter);
        assert_eq!(paper("de_DE@euro"), Paper::A4);
        assert_eq!(paper("C.UTF-8"), Paper::A4);
    }
}
