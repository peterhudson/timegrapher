# 25. The Command Line

**What it is:** `timegrapher`, a program run from a terminal, which
measures with the same engine as the app. It reads a recording, or
records one, and prints what it measured as text or JSON (JavaScript Object Notation, a
text format programs read).

**Why you'd use it:** to read many takes at once, to check a take
outside the app, to put figures in a script or a spreadsheet, or to let
an AI agent drive the timegrapher. Every figure the app shows comes from
the same code, so the two agree on the same sound and settings.

## Where It Is

Every download holds it, in a folder named **Command Line**, beside
`timegrapher-mcp` (chapter 26).

| System | How to run it |
| --- | --- |
| Mac | `"/Applications/Open Timegrapher.app/Contents/MacOS/timegrapher"`. [Installing](../reference/install.md#macos) shows how to make `timegrapher` run by name. |
| Windows | Open a terminal in the **Command Line** folder and run `.\timegrapher.exe --help`. |
| Linux | `"Command Line/timegrapher"` in the unpacked folder, or `./"Open Timegrapher.AppImage" cli` followed by the command. |

`timegrapher --help` lists the commands, and `timegrapher analyze --help`
gives one command's options. `timegrapher --version` gives the version.

## The Commands

**Reading a recording**

| Command | What it does | When you'd use it |
| --- | --- | --- |
| `analyze FILE` | Reads one WAV or FLAC whole: rate, amplitude, beat error, jitter, clipping, the three sounds, and periodic components. `--beats`, `--windows` and `--trend` write CSV files of each beat, each window and the readings over time. | The first look at any recording. |
| `session PATHS` | Reads a watch measured in several positions, from a take's `session.toml` or files with the position in their names, into one report per position, with the Positions Test figures (M8). `--init` writes a `session.toml` to edit. | A positions test made with `record`, or any take, read as the app's table reads it. |
| `long FILES` | Reads hours to days: rate and amplitude over time and the periodic changes that point at a wheel of the train, with a report folder. Several files, or a folder, are read as one recording. | A take of many hours, such as a power reserve run. |
| `series FILES` | The structure of each series of readings: autocorrelation, Ljung–Box, Allan deviation, CUSUM, change points, a trend, a period search and two levels, each with its statistics (M9, M10). | What Steadiness shows, as figures, for a script or a second look. |
| `shape FILE` | Times the three sounds of each side's beat. | When the amplitude or beat error looks wrong. |
| `profile FILE` | The Tick and the Tock over a stretch (`--at`, `--span`), with the unlock, drop and sound marks; `--svg` draws them. | The Tick Tock Profile pane (chapter 7), for one stretch. |

**Recording and the microphone**

| Command | What it does | When you'd use it |
| --- | --- | --- |
| `devices` | Lists the sound inputs and the rates and formats each takes. `--agc` reads a USB microphone's automatic gain; `--agc-off` turns it off (Mac and Windows). | To find a microphone's name for `--device`. |
| `doctor` | Records a few seconds and reports the level, clipping, the background between ticks, the signal above noise and whether a regular beat is found, with the mixer changes it would make. Nothing changes without `--apply` (Linux). | When the app hears nothing, or clips (chapter 3). |
| `clock measure` | Times a sound input against the computer's clock, kept by NTP. Twenty minutes gives its error to a fraction of a ppm; on Windows it takes 70 or more. `clock list`, `set` and `forget` manage what is stored. | Once per sound input, so every rate is corrected for the card's clock (M3). |
| `record FOLDER --position DU` | Records one position into a session folder, as the app saves a take, checks it and adds it to `session.toml`. `--power-reserve` records until the watch stops. `--stop-file PATH` ends it early once that file appears, as Stop does in the app. | A positions test from a script, or with no screen. |

**A motorised stand** (chapter 3c)

| Command | What it does | When you'd use it |
| --- | --- | --- |
| `stand list` | Lists the USB serial devices plugged in, any of which may be a stand controller, and the stands kept on each. A temperature sensor the app has found isn't listed. Opens none. | To find the name for `--controller`. |
| `stand read` | Each servo's count, voltage, temperature and faults, and its angle once the stand is set up. `--every 500 --for 60` reads every 500 ms for 60 s. | When a stand misbehaves, or to log it. |
| `stand move "6 down"` | Turns a stand already set up to a position, or to `--tilt` and `--rotation` angles. | To turn the watch from a script. |
| `stand jog --id 1 5` | Turns one servo by degrees; a minus sign goes the other way. At most 15° at a time on a stand not yet set up. | To move a stand not yet set up, or bring one back between its limits. |
| `stand wiggle --id 2` | Turns one servo 5° and back. | To see which stand or servo it is. |
| `stand release` | Switches the servos' torque off. | After a command was interrupted. |
| `stand set-bus-id 1 2` | Gives the servo on ID 1 the ID 2, kept through power off. | Once, when building a stand ([chapter 3d](03d-diy-reference-stand.md)): new servos all come as ID 1, so connect them one at a time. |

With another USB serial device plugged in,
these commands use the controller your stand is kept on, and ask you to
name one with `--controller` only when that isn't clear. `jog`,
`set-bus-id` and `wiggle --id` always ask.

Only `move`, `jog` and `wiggle` move anything, and each ends with the
torque off. On a stand set up, `move` refuses a target past a limit before
anything turns; `jog` turns as far as the limit and stops there.

**Watches, calibres and the rest**

| Command | What it does | When you'd use it |
| --- | --- | --- |
| `watches list`, `watches show NAME` | The watches in the app's Watches folder, and each one's takes with the folder to pass to `session`, `long` or `series`. It only reads. | To find a take's folder. |
| `watches new`, `edit`, `add-take`, `move-take`, `note`, `keep-analysis-only`, `delete-take`, `add-photos`, `delete-photo` | What the Watches view does: add or edit a watch, add a take folder to a watch, move one, write a note on one, keep its analysis only, delete one, add or delete photos. Close the app first; adding a take works while it is open. | To file takes from another program, such as a shop's records, or from a script. |
| `calibres` | The calibre table, with what the app added (chapter 24). `--search "dd 3235"` finds one; a name prints its entry. | To check a calibre's beat rate, lift angle and wheels. |
| `guide` | This guide, from the program itself: the contents, a chapter (`guide 7`) or one section (`guide 07-profile-and-scope#the-scope`). `--search "words"` lists the sections with those words, best first. | To let an AI agent look up what the app shows, in the guide of your version and with no internet. |
| `train` | Works out how long each wheel takes to turn from its teeth and pinion leaves, such as `--bph 28800 --escape 15/8 --fourth 80/8`. `--calibre` starts from the table's counts. Nothing is saved. | To check a count, or a movement the table lacks (chapter 24). |
| `report` | Makes a zip to attach to an issue (chapter 27). | When something looks wrong. |
| `excerpt RECORDING --out FILE.flac` | Writes a stretch of a recording or take (`--from`, `--to`, in seconds) as one FLAC file, its samples untouched, and never over a file already there. `--json` gives its size and SHA-256. | To keep the sound of a test beside its readings, in another program. |
| `update` | Asks GitHub whether a newer release is out. Nothing is downloaded. | To check by hand. |
| `regress ROOT` | Measures every reading of every take under a folder again (holdout takes are left out; `--holdout` reads only them, against tg, as counts) and compares it with the figures tg, another open-source timegrapher, gave for the same file, and with a stored baseline; exits 3 when one moved beyond its margin. `--fetch` downloads the public test recordings' sound first, each checked by its SHA-256 (Secure Hash Algorithm) fingerprint, and refuses the whole list if any name in it is a path. | To check that a new build still reads the test recordings as before ([Regression check](../developer/regress.md)). |
| `synth` | Writes a synthetic watch recording. | For the project's own testing. |

## Options Most Commands Share

| Option | What it does |
| --- | --- |
| `--calibre "Dandong 3235"` | Takes the beat rate, lift angle and wheels from the calibre table. For a name it doesn't know, `timegrapher calibres --search` finds the table's. |
| `--bph 28800` | The beat rate. Left out, a file in a take uses the take's; otherwise `analyze` takes the calibre's, and else it is found from the beats. |
| `--lift 52` | The lift angle in degrees. Left out, a file in a take uses the take's; otherwise the calibre's, else 52. The amplitude depends on it (M4). |
| `--device NAME` | Corrects the rate with the clock error stored for that input. |
| `--notch 5000,6000` | Takes out steady tones, such as a hum or whine near the stand. |
| `--highpass 1500` | The high-pass corner in Hz. |
| `--json` | Prints one JSON document instead of text. |

## An Example

```text
$ timegrapher analyze take_part01-001.flac --calibre "Dandong 3235"
Calibre      Dandong 3235: 28800 bph, lift 59°, unless a flag or the take's session file says otherwise
Take         …/session.toml lists this file; `timegrapher session` reads it:
             Dial Up (DU) from 20 to 600 s: rate -0.7 ± 0.4 s/d, amplitude 283 ± 9°, beat error 0.24 ± 0.05 ms
Whole file   read alone, with no settling:
Duration     600.0 s at 48000 Hz
Beat rate    28800 bph, 4711 beats found (98.1% of those expected)
Rate         -0.7 ± 0.4 s/d, corrected for the sound card's clock (18.9 ppm slow, …); +0.9 s/d on the card's clock
Beat error   0.24 ± 0.05 ms (from the unlock; 0.49 ms from the drop)
Jitter       258 us per beat (within 10 s windows)
Rate spread  -4.8 to 2.6 s/d (5th-95th percentile of 10 s windows), corrected for the sound card's clock; -3.2 to 4.2 s/d on the card's clock
Amplitude    283 ± 8 deg (Tick 272, Tock 296; lift angle 55 deg)
Clipping     on 0.0% of beats (0 of 4711, 210 samples), peak 0.0 dBFS
```

This is ten minutes of a Dandong 3235, dial up. The file is part of a
take, so the first lines give the take's own reading, as the app and
`session` read it, after its 20 s settle. The rest reads the file alone,
from its first beat with no settling, at the take's beat rate and lift
angle unless `--lift` or `--bph` sets them, so its figures can differ
from the take's; the take's are the ones the app shows. The rate is
corrected for the sound card's clock from the USB lines in the recording (M3), and
gives the uncorrected figure too.

On Auto, with no beat rate set, a watch more than 1000 s/d from every
standard rate over the first 10 s after Auto locked on gets no rate in
s/d. Its Beat rate line names no standard rate, and its Rate line gives
the beat rate heard instead:

```text
Beat rate    Auto, 195 beats found
Rate         No rate in s/d: over the first 10 s after Auto locked on to the beat, the watch was more than 1000 s/d from every standard rate. This reading: 17571 bph heard, +1455.1 s/d against 17280 bph, -2059.1 s/d against 18000 bph.
```

## For Scripts and Agents

- `--json` prints exactly one JSON document, starting with `schema`
  (such as `timegrapher.analyze/3`), the software's version and the
  input it read. Within a schema version, fields are only added.
- **Exit codes:** 0 when it worked, 1 for an error (the message goes to
  the error stream), 2 for a usage error (an unknown option, a
  missing argument, a value its option can't read or that is out of its
  range, or options that don't go together, before anything is read),
  3 from `regress` when a take moved beyond its
  margins, or from `regress --holdout` when a reading can't be measured
  or a declared holdout take has no session file. `record` and `doctor` exit 0 whatever they hear: no beat or
  clipping is reported, not refused.
- `doctor` and `record` open the microphone only while they run.
  `doctor` changes the computer's settings only with `--apply`, and
  `devices` only with `--agc-off` or `--agc-on`; nothing else changes
  them.
- No command grades a watch or gives advice; each reports what it
  measured.

[The agent interface](../reference/agent-interface.md) gives every JSON field.

## What It Can't Tell You

- **More than the sound holds.** It reads the same sound the app reads,
  with the same limits.
- **A setting you didn't give.** A recording with no `session.toml` is
  read at 52° and the beat rate found unless you pass `--calibre`,
  `--lift` or `--bph`.

---

Previous: [Settings and Calibres](24-settings-and-calibres.md) ·
Next: [Claude Desktop](26-claude-desktop.md)
