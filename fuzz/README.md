# Fuzzing the file readers

Ten [`cargo fuzz`](https://rust-fuzz.github.io/book/cargo-fuzz.html)
targets feed made-up files to the readers that take files from outside, and made-up sound to the FLAC writer:

| Target | Reads |
| --- | --- |
| `analysis_take` | a take kept as its analysis alone (`analysis/`), then measures it |
| `session_toml` | a take's `session.toml`, its checks, times, masks and settings |
| `clock_log` | a clock log, then fits it |
| `report_zip` | a report bundle's ZIP file (`archive::read_zip`) |
| `flac_encode` | sound written as FLAC (`flac::encode`): it must decode to the same samples and be no bigger than them plain |
| `audio_file` | a WAV or FLAC file, loaded whole |
| `sound_analysis` | a WAV or FLAC file through to its figures, and made-up sound also heard live |
| `take_folder` | a take's `session.toml`, `session.json` and clock log together, over two short sound files |
| `parts` | the parts a recording cut short is read from (`checkpoint`) |
| `stores` | test plans and a plan under way, a poise trial, own calibres, clock corrections, a watch's details, the beats kept beside a take |

They need a nightly toolchain and `cargo install cargo-fuzz`. They are not
part of the workspace and do not run in CI: a run is long, and is meant to
go overnight. From this folder:

```sh
cargo +nightly run --release --bin seeds   # well-formed inputs to start from
cargo +nightly fuzz run analysis_take -- -max_total_time=3600 -rss_limit_mb=4096
```

`sound_analysis` and `take_folder` measure sound for each input, a few a
second, so they need a longer run and no address sanitizer (`-s none`), with
`-timeout=60` after the `--`. `take_folder` can stop on an input whose clock log
jumps far forward: that is #3583.

A crash is saved under `artifacts/<target>/`. Run it again with
`cargo +nightly fuzz run <target> artifacts/<target>/<file>`; each one is
fixed with a test in the crate that owns the reader, which is the test that
keeps it fixed.
