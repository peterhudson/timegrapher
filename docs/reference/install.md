# Installing Open Timegrapher

Ready-made downloads are on the
[Releases page](https://github.com/peterhudson/timegrapher/releases).
If it lists no version yet, none has been published: build from source as
[building.md](../developer/building.md) describes. Each release has one download for
each system, and `SHA256SUMS.txt` to check a download:

| System | Download |
|---|---|
| macOS 11 or later, Apple silicon and Intel | `timegrapher-<version>-macos.dmg` |
| Windows 10 or 11, 64-bit | `timegrapher-<version>-windows-x64.zip` |
| Linux, 64-bit Intel and AMD, distributions from 2022 on | `timegrapher-<version>-linux-x86_64.zip` |
| Linux, 64-bit ARM (Raspberry Pi 4 and 5, CM4 and other ARM boards), distributions from 2022 on | `timegrapher-<version>-linux-aarch64.zip` |

The Windows and Linux zips each hold one folder,
**Open Timegrapher &lt;version&gt;**, and the macOS disk image holds the same
things beside a shortcut to Applications: the desktop app, a **Command Line** folder (the `timegrapher` command line tool and
`timegrapher-mcp`, the [MCP server](mcp.md) for AI chat apps), a
**Claude Desktop** folder with the extension (macOS and Windows), the
**User Guide** and **Reference** pages that open in a browser, and **Start Here.html**,
which has the steps below for that system.

The builds are **not signed** with an Apple or Microsoft developer
certificate, so macOS and Windows warn the first time you open each new
version. The steps below get past that once; after that the app opens
normally.

## macOS

1. Open the `.dmg` and drag **Open Timegrapher.app** onto **Applications**.
2. Start Open Timegrapher from Applications. macOS says *"Open Timegrapher" Not Opened*
   (or, on older versions, *cannot be opened because Apple cannot check it
   for malicious software*). Click **Done**.
3. Open **System Settings**, then **Privacy & Security**. Scroll down to
   *"Open Timegrapher" was blocked to protect your Mac* and click **Open Anyway**.
   Enter your password if asked, then click **Open Anyway** again.
4. When Open Timegrapher asks to use the microphone, click **Allow**. If you
   clicked Don't Allow by mistake, turn it on in System Settings, Privacy &
   Security, Microphone.

On macOS 14 and earlier, right-clicking the app, choosing **Open** and then
**Open** in the dialog does the same as steps 2 and 3.

The command line tool is inside the app at
`/Applications/Open Timegrapher.app/Contents/MacOS/timegrapher`, and in the disk
image's **Command Line** folder. To run it from Terminal by name:

```sh
sudo ln -s "/Applications/Open Timegrapher.app/Contents/MacOS/timegrapher" /usr/local/bin/timegrapher
timegrapher --version
```

## Windows

Open Timegrapher for Windows is a standalone app: there is nothing to install.
It runs from its folder, and deleting the folder removes it.

1. Right-click the zip, choose **Extract All…**, and extract it to a
   folder you keep, such as `Documents`. That makes
   `Documents\Open Timegrapher <version>`.
2. In that folder, double-click **Open Timegrapher.exe**. Windows says *Windows
   protected your PC*. Click **More info**, then **Run anyway**.
3. If Windows asks whether Open Timegrapher may use the microphone, allow it. If
   no input is found later, check Settings, Privacy & security, Microphone,
   and turn on *Let desktop apps access your microphone*.

To pin it, right-click **Open Timegrapher.exe** and choose **Pin to Start**. The
command line tool is in the **Command Line** folder: open a terminal there
and run `.\timegrapher.exe --help`.

## Linux

For 64-bit Intel and AMD PCs with a distribution from 2022 or later
(Ubuntu 22.04, Debian 12, Fedora 36 or newer), take the `x86_64` zip. For
64-bit ARM (a Raspberry Pi 4 or 5 or another ARM board running a 64-bit
system: `uname -m` says `aarch64`), take the `aarch64` zip; a 32-bit
Raspberry Pi OS can't run it. The two are used the same way. Unpack the zip (most file
managers: right-click, **Extract Here**) and open the
**Open Timegrapher &lt;version&gt;** folder. **Open Timegrapher.AppImage** is the
desktop app in one file: double-click it, or from a terminal:

```sh
unzip timegrapher-*-linux-*.zip
cd "Open Timegrapher "*/
./"Open Timegrapher.AppImage"
"Command Line/timegrapher" --version
```

If the file manager does not run it, open its Properties, Permissions, tick
*Allow executing file as program*, then double-click. The command line tool
is inside the AppImage too: `./"Open Timegrapher.AppImage" cli --help`. If it says
FUSE is missing, install `libfuse2` (Ubuntu 22.04:
`sudo apt install libfuse2`; Ubuntu 24.04: `sudo apt install libfuse2t64`)
or run it with `--appimage-extract-and-run`.

Sound input goes through ALSA (`libasound2`), which every desktop
distribution installs; PipeWire and PulseAudio systems reach the
microphone through their ALSA plugin.

## Updating

To update, download the new version and install it the same way as the
first (macOS: replace the app in Applications; Windows and Linux: use the
new version's folder and delete the old one).
Settings and saved recordings are kept, since they live elsewhere.

To ask whether a newer version is published:

```sh
timegrapher update           # "Open Timegrapher 0.2.0 is available ..." or "up to date"
timegrapher update --json    # the same as JSON (schema timegrapher.update/1)
```

This makes one request to GitHub's public releases API
(`api.github.com/repos/peterhudson/timegrapher/releases/latest`). It sends
no account, token or identifier; GitHub sees the address it comes from, as
with any download. Nothing is downloaded or installed: it only names the
newer version and the page to get it from. Drafts and pre-releases are
never offered.

## Checking a download

```sh
sha256sum -c SHA256SUMS.txt --ignore-missing        # Linux
shasum -a 256 -c SHA256SUMS.txt --ignore-missing    # macOS
```

On Windows, in PowerShell: `Get-FileHash timegrapher-*.zip` and compare
with the line in `SHA256SUMS.txt`.

## Building from source

Use Rust 1.90.0 or later and the checked-in lockfile. See
[building from source](../developer/building.md) for per-package features, Linux system
requirements and the scope of the compiler/packaging checks. For the desktop
app, start with `cargo run --release --locked -p timegrapher-app`.

## Making a release

For maintainers. Releases are built by
[.github/workflows/release.yml](../../.github/workflows/release.yml), never on
a personal computer.

1. A draft can be made from main at any time, with no version bump. The
   root `Cargo.toml` (`[workspace.package]`, `version`) holds the base
   version X.Y.Z, and each draft takes one more than the highest patch
   number any release (drafts included) or tag has used for that X.Y, never
   less than the base: with 0.4.0 and 0.4.1 made, the next draft is 0.4.2.
   Only the numbers still held count: a draft started from the Actions tab
   has no tag until it is published, so deleting it frees its number
   whenever no higher number is left (delete 0.4.3, then 0.4.2, and the
   next run takes 0.4.2 again). A draft from a tag build keeps its tag, so
   its number stays taken until the tag is deleted too. Runs that can draft
   take turns, so two never pick the same number. For new features raise X
   or Y in a pull request, following
   [semantic versioning](https://semver.org), and change the four workspace
   crates' `version` lines in `Cargo.lock` with it (CI builds with
   `--locked`); nobody raises Z by hand.
2. Release notes, for watchmakers rather than developers, go in
   `packaging/release-notes/X.Y.Z.md` for the version the draft will take.
   They become the draft's text; without them the draft lists the pull
   requests merged since the last release.
3. Run **CI** on main's newest commit by hand: **Actions**, **CI**, **Run
   workflow**, branch `main`, **Run workflow**. Most merges skip macOS's
   tests on main, and the build stops without a green CI run on its exact
   commit that ran them. When that run passes, start the build, either way.
   A merge in the meantime makes a new newest commit, which needs its own run.
   - On GitHub: **Actions**, **Release**, **Run workflow**, branch `main`,
     tick **Draft a release**, **Run workflow**.
   - Or from a clone: `git fetch origin && git tag v0.1.0 origin/main && git push origin v0.1.0`
     (the tag must be `v` plus the Cargo.toml version, or the build stops;
     a tag build takes the tag's version as it is).
4. When the run is green, **Releases** shows a draft with every file. Try
   the download for your platform, edit the notes if needed, and click
   **Publish release**. Until then nobody sees it and the app's update check
   does not offer it.
   Publishing makes the tag, and the run that tag starts builds nothing:
   a published release already holds it.
5. Update the website. Nobody edits it for a release: its Download links
   and What's new page come from the latest published release. In the
   [site repository](https://github.com/peterhudson/opentimegrapher-site),
   open **Actions**, **Rebuild on new release**, **Run workflow** (it also
   runs every hour by itself). When the run is green, open
   [the Download page](https://opentimegrapher.org/download/) and check that
   it names the new version. A red run means the site is still behind: its
   log says which version the site links.

Before any tag or **Draft a release** build, the release workflow checks the
newest CI run for that exact commit from this repository's main push or manual
CI dispatch. All eight required checks must be completed successfully: the four `test`
checks (Ubuntu and macOS, each of which reports its own three parts, and Windows as two halves, `test (windows-latest 1/2)`
and `2/2`), `mcp-renderer`, and the three corpus checks `regress (engine)`,
`regress (app)` and `regress (mcp)`. `regress (engine)` must also contain the
successful **Required real-recording analyze/session equivalence** step; an older
same-name regression job alone does not establish that coverage. The accepted
run URL, SHA, attempt and job results appear in the release gate's log and summary.

The gate waits up to 40 minutes for pending CI, so the build can be started
while the run by hand is still going; a failed, missing, cancelled or incomplete latest run stops the build rather than reusing an older green result.
All eight jobs must belong to the latest attempt: use **Re-run all jobs** after a
partial rerun. Every push to main runs CI, Markdown-only commits included,
and in full but for macOS's tests: those skip when a pass on main, or on the
merged pull request at the same files, still stands
(`.github/ci/tested_at.py`). Do not tag an untested branch or substitute
PR-head results for the candidate's main CI.

Only a **Draft a release** run on main gets a token that can write before
the release itself: the job listing the used version numbers, which checks
out nothing. Every other job up to the release, and every pull-request run,
reads only.

Pull-request packaging and manual runs without **Draft a release** remain
nonpublishing checks and explicitly report **gate not required**. Pull-request
packaging runs only once the pull request is marked ready, not on a draft. Manual runs on
a tag also remain nonpublishing with either checkbox value; manual drafting
requires main.
If CI job names or the required equivalence step change, update the centralized
contract in `.github/scripts/release_ci_gate.py` and its offline tests in the same
review. Those tests run in all three existing platform jobs, without network or
release operations.

Before files are uploaded, release packaging also runs a synthetic operability
check against each binary pair in the unzipped download: Linux **Command
Line** folder and AppImage; macOS app, **Command Line** folder and MCP bundle
on the mounted disk image; Windows **Command Line** folder and MCP bundle. A
missing required binary or bundle fails the build, as does a zip whose top
level is not one folder (hidden entries aside), a disk image without its
Applications shortcut, or a download whose documentation pages link to a file
it lacks. Existing help/version, signature and archive checks remain in
place.

Each platform's packaged desktop app then opens the 80-second Quick Listen
take (`guide-figures/data/quick-listen/`) with a settings folder of its own
and within 90 seconds must draw its window and log that it analysed the
whole take, then keep running for 5 more seconds, with no error in its log
and no crash record (`packaging/first_frame.py`). Linux draws on Xvfb with software OpenGL. A
screenshot of each is kept with the run for 7 days.

The documentation pages come from the Release workflow's `docs` job:
`packaging/docs_html.py` renders the User Guide (`docs/user-guide/`), three
reference pages (installing, the MCP server and the agent interface) and each
platform's **Start Here** page (`packaging/PLATFORM/start-here.md`) with
pandoc. Nothing else from `docs/` goes in the download. Links between the
files it carries point at the pages beside them; links to any other page or
repository file go to GitHub at the commit built. A link to a file the
repository lacks fails `docs_html.py check`.

Each pair generates the existing deterministic 40-second synthetic-watch recipe
(48 kHz, seed 1, 28,800 bph, rate +6 s/d, amplitude 280°, beat error 0.4 ms,
SNR 30 dB). Its CLI analysis must hear a watch, retain the explicit 52° lift and
beat rate, provide finite readings, and meet the existing MCP test's rate margin
of less than 1 s/d from +6. The packaged MCP server must initialize over stdio,
list `analyze_recording`, execute it through its shipped CLI sibling, return the
same raw rate/amplitude/beat error, and include nonempty finite Tick/Tock profile
data with matching settings. A fresh settings directory and removal of CLI test
overrides keep developer installations out of this check.

Commands and protocol responses have bounded waits. Abnormal cleanup terminates
the smoke runner's own process group on Unix, or requests a bounded Windows
`taskkill /T /F` before a direct-child kill/reap fallback. Offline tests check
that Windows command contract; descendant disappearance on Windows has not been
proved locally. A pipe that stays open fails cleanup without blocking the job
indefinitely.

Job logs and summaries record each binary's SHA-256, the recipe, WAV SHA-256 and
results. These checks establish synthetic operability of delivered programs;
they do not establish real-recording accuracy, clock-correction parity, microphone
access, GUI first launch or chart mounting in an MCP host. No recordings are
downloaded and no hardware is opened. `packaging/test_artifact_smoke.py` tests the
smoke script's failure handling with offline process doubles in normal CI;
actual extracted binaries are exercised by the nonpublishing release PR builds
and release-capable builds.

### The calibre-data release

The **Calibre data** pre-release is not an app release. After each push to
main that touches core, the CLI or the Cargo files,
[.github/workflows/calibre-data.yml](../../.github/workflows/calibre-data.yml)
runs the calibre export. When the export differs from the published one
(build details aside), it replaces the release's one file,
`calibres-export.json.gz`, and moves its `calibre-data` tag to that commit,
for opentimegrapher.org's calibre pages. Leave it a pre-release and never mark it latest: the
app's update check reads the latest release, and the workflow fails if that
stops being a `v*` release. The app release notes skip it when they list
what merged since the last release.
