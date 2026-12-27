//! The settings folder the app's tests run on: one in the temporary
//! folder, never that of whoever runs them, where the installed app keeps
//! their clocks, calibres, plans and takes' readings (#4559).

use timegrapher_core::{clockstore, user_dirs};

/// Run by the system as the test program starts, before any test and
/// before there is a second thread, so no test has to ask for it and none
/// reads the environment while it changes.
#[used]
#[cfg_attr(windows, link_section = ".CRT$XCU")]
#[cfg_attr(target_os = "macos", link_section = "__DATA,__mod_init_func")]
#[cfg_attr(target_os = "linux", link_section = ".init_array")]
static AT_START: extern "C" fn() = use_a_test_folder;

/// A folder already named is kept: a test that runs itself again in a
/// process of its own names one.
extern "C" fn use_a_test_folder() {
    const VAR: &str = "TIMEGRAPHER_CONFIG_DIR";
    if std::env::var_os(VAR).is_none_or(|d| d.is_empty()) {
        std::env::set_var(VAR, std::env::temp_dir().join("timegrapher-settings-test"));
    }
}

/// On a thread that has started nothing of the app's, as any test may be.
#[test]
fn a_test_never_uses_the_owners_settings_folder() {
    let owners = user_dirs::app_dir(user_dirs::Kind::Config);
    assert_ne!(clockstore::config_dir(), owners);
}
