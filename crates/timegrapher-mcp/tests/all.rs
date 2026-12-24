//! Every test file of this folder in one program, so that a change links one
//! and not one for each file (#3774). A new file needs its line here:
//! `.github/ci/test_one_test_program.py` fails without it. One that sets an
//! environment variable is a `[[test]]` in Cargo.toml instead.

mod child_lifecycle;
mod child_outcome;
mod custom_session;
mod every_tool_no_watch;
mod retry_paths;
mod stdio;
